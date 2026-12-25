//! The voice companion as crew: it reacts in character to what happens, fills a pause while it
//! thinks, says something now and then when all is quiet, remembers the pilot, and can sound like
//! it's on comms.
//!
//! Nothing from the game reaches the cloud: reactions and filler lines are fixed text, voiced once
//! by ElevenLabs and kept on this PC, and only a model running on this PC is told the ship's state.

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// Something worth a word from the crew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    PowerUp,
    JumpStart,
    JumpEnd,
    Landed,
    TookOff,
    Kill,
    Died,
    NewContract,
    /// Quantum fuel down to a sixth or less in a powered ship.
    FuelLow,
}

impl Event {
    fn key(self) -> &'static str {
        match self {
            Event::PowerUp => "power_up",
            Event::JumpStart => "jump_start",
            Event::JumpEnd => "jump_end",
            Event::Landed => "landed",
            Event::TookOff => "took_off",
            Event::Kill => "kill",
            Event::Died => "died",
            Event::NewContract => "new_contract",
            Event::FuelLow => "fuel_low",
        }
    }
    /// The same reaction again only after this long.
    fn cooldown(self) -> Duration {
        Duration::from_secs(match self {
            Event::PowerUp => 300,
            Event::JumpStart | Event::JumpEnd => 120,
            Event::Landed | Event::TookOff => 120,
            Event::Kill => 40,
            Event::Died => 30,
            Event::NewContract => 60,
            Event::FuelLow => 1200,
        })
    }
    pub fn lines(self) -> &'static [&'static str] {
        match self {
            Event::PowerUp => &[
                "Systems are coming up. Good to be flying with you again.",
                "Power's on. I'm with you.",
                "All right, she's waking up. Where are we headed?",
                "Board's lighting up. Ready when you are.",
                "Reactor's warm. Let's see what the day brings.",
                "Systems online. Try not to scratch the paint this time.",
                "Here we go again. I've got the boards.",
                "Powering up. I missed this.",
            ],
            Event::JumpStart => &[
                "Spooling up. Hold on.",
                "And we're off.",
                "Here comes the stretch. I never get used to it.",
                "Quantum. Enjoy the light show.",
                "Jumping. See you on the other side.",
                "Off we go. Nice and smooth.",
                "Drive's engaged. Sit back for a bit.",
                "There's the tunnel. Beautiful, every time.",
            ],
            Event::JumpEnd => &[
                "Dropping out. Eyes open.",
                "And we're through.",
                "Welcome back to normal space.",
                "Made it. Have a look around before we go anywhere.",
                "That's us out. All quiet so far.",
                "Out of quantum. Let's see who's around.",
                "Back in real space. Nice jump.",
                "We're here. Mind the traffic.",
            ],
            Event::Landed => &[
                "Touchdown. Nicely done.",
                "Down and safe.",
                "Soft as anything. I'm impressed.",
                "And we're on the ground.",
                "Landed. Stretch your legs if you like.",
                "Wheels down. Good flying.",
                "That'll do. We're down.",
                "Safe on the ground. Thank you for that.",
            ],
            Event::TookOff => &[
                "Wheels up.",
                "And we're airborne.",
                "Clear of the ground. Where to?",
                "Up we go.",
                "Off the deck. Nice and easy.",
                "Lifting off. I like this part.",
                "We're flying.",
                "Up and away.",
            ],
            Event::Kill => &[
                "Got them.",
                "That's one down.",
                "Splash one. Nice shooting.",
                "Target's gone.",
                "Good hit. They won't be back.",
                "That's taken care of.",
                "Down they go.",
                "Clean kill. Watch for more.",
            ],
            Event::Died => &[
                "Pilot? Pilot, talk to me.",
                "No, no, no. Stay with me.",
                "I've lost your vitals. Come back to me.",
                "Medical alert. Please be all right.",
                "That was bad. I'm right here.",
                "I can't see you anymore. Hang on.",
            ],
            Event::NewContract => &[
                "New contract on the board. Let's get it done.",
                "Contract accepted. I'll keep an eye on the clock.",
                "Work's work. Let's go earn it.",
                "Got the contract. Let me know if you want to talk it through.",
                "Another job. I'm in.",
                "Contract's in. Careful out there.",
                "That's the job, then. Let's do it right.",
                "New work. I've logged it.",
            ],
            Event::FuelLow => &[
                "Quantum fuel's getting low. Worth topping up at the next stop.",
                "Heads up, the quantum tank's running thin.",
                "We're short on quantum fuel. I'd refuel before any long jumps.",
                "Fuel check: quantum's low. Let's not get stranded out here.",
                "Quantum fuel is down near the bottom of the tank.",
                "I'd find a refuel soon. The quantum tank won't take us far.",
            ],
        }
    }
}

/// Said while a reply is on its way.
pub const FILLERS: &[&str] = &[
    "One moment.",
    "Let me check the archive.",
    "Hmm, give me a second.",
    "Pulling that up.",
    "Good question. Hang on.",
    "Let me think.",
    "Searching the records.",
    "Bear with me.",
    "Just a moment.",
    "Let me look into that.",
];

/// Said after "remember that…" and "forget…".
pub const DOING: &[&str] = &["On it.", "Right away.", "Done.", "You got it."];
pub const NOTED: &[&str] = &["Noted.", "I'll remember that.", "Got it. Logged.", "Filed away.", "I won't forget."];
pub const FORGOT: &[&str] = &["Forgotten.", "It's gone.", "Cleared from my memory.", "Done. I don't remember a thing."];

/// Every line once before any comes round again, never the same twice running; kept across restarts.
pub fn pick(data_dir: &Path, bank: &str, lines: &[&'static str]) -> &'static str {
    let file = data_dir.join("companion_decks.json");
    let mut all: HashMap<String, (Vec<usize>, Option<usize>)> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let (deck, last) = all.entry(bank.to_owned()).or_default();
    deck.retain(|&i| i < lines.len());
    if deck.is_empty() {
        *deck = shuffled(lines.len());
        if deck.len() > 1 && deck.last().copied() == *last {
            let n = deck.len() - 1;
            deck.swap(0, n);
        }
    }
    let i = deck.pop().unwrap_or(0).min(lines.len().saturating_sub(1));
    *last = Some(i);
    let _ = std::fs::write(&file, serde_json::to_vec(&all).unwrap_or_default());
    lines[i]
}

fn shuffled(n: usize) -> Vec<usize> {
    let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
    let mut v: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
    v
}

// ---- Watching the ship for moments worth a word ------------------------------------------------

#[derive(Default)]
pub struct Watch {
    seen: bool,
    powered: bool,
    jumping_since: Option<Instant>,
    landed: Option<bool>,
    landed_change: Option<(bool, Instant)>,
    kills: i32,
    deaths: i32,
    contract: String,
    /// Quantum fuel was above the low mark last look (so crossing it is a moment).
    fuel_ok: bool,
    said: HashMap<Event, Instant>,
    last_any: Option<Instant>,
}

fn b(s: &Snapshot, f: u16) -> Option<bool> {
    match s.get(f) {
        Value::Bool(v) => Some(*v),
        _ => None,
    }
}
fn n(s: &Snapshot, f: u16) -> i32 {
    match s.get(f) {
        Value::I32(v) => *v,
        Value::U8(v) => *v as i32,
        _ => 0,
    }
}

impl Watch {
    /// The moment to react to now, if any. The first look only learns how things stand.
    pub fn tick(&mut self, s: &Snapshot, now: Instant) -> Option<Event> {
        let veh = b(s, id::VEH_PRESENT) == Some(true);
        let powered = veh && b(s, id::PWR_PLANTS) == Some(true);
        let qt = n(s, id::QT_STATE);
        let landed = if veh { b(s, id::LANDED) } else { None };
        let kills = n(s, id::KILLS);
        let deaths = n(s, id::DEATHS);
        let contract = match s.get(id::CONTRACT_TITLE) {
            Value::Str(t) => t.clone(),
            _ => String::new(),
        };
        let qt_fuel = match s.get(id::QT_FUEL) {
            Value::F32(v) if v.is_finite() => Some(*v),
            _ => None,
        };
        let mut ev = None;
        if self.seen {
            if powered && !self.powered {
                ev = Some(Event::PowerUp);
            }
            if qt == 4 {
                if self.jumping_since.is_none() {
                    self.jumping_since = Some(now);
                    ev = ev.or(Some(Event::JumpStart));
                }
            } else if let Some(t) = self.jumping_since.take() {
                if now.duration_since(t) >= Duration::from_secs(5) {
                    ev = ev.or(Some(Event::JumpEnd));
                }
            }
            // Landed or airborne, held for 3 s (skids touching and lifting don't count).
            if let (Some(was), Some(is)) = (self.landed, landed) {
                if is != was {
                    match self.landed_change {
                        Some((v, t)) if v == is => {
                            if now.duration_since(t) >= Duration::from_secs(3) {
                                self.landed = Some(is);
                                self.landed_change = None;
                                ev = ev.or(Some(if is { Event::Landed } else { Event::TookOff }));
                            }
                        }
                        _ => self.landed_change = Some((is, now)),
                    }
                } else {
                    self.landed_change = None;
                }
            } else {
                self.landed = landed;
            }
            if deaths > self.deaths {
                ev = Some(Event::Died);
            } else if kills > self.kills {
                ev = ev.or(Some(Event::Kill));
            }
            if !contract.is_empty() && contract != self.contract {
                ev = ev.or(Some(Event::NewContract));
            }
            // Quantum fuel falling to a sixth or less, in a powered ship.
            if let (true, Some(q)) = (powered, qt_fuel) {
                if q <= 1.0 / 6.0 && q > 0.0 && self.fuel_ok {
                    ev = ev.or(Some(Event::FuelLow));
                }
            }
        } else {
            self.seen = true;
            self.landed = landed;
            if qt == 4 {
                self.jumping_since = Some(now);
            }
        }
        self.powered = powered;
        self.kills = kills;
        self.deaths = deaths;
        self.contract = contract;
        if let (true, Some(q)) = (powered, qt_fuel) {
            // Back above a fifth before it can warn again (no flicker at the line).
            if q > 0.2 {
                self.fuel_ok = true;
            } else if q <= 1.0 / 6.0 {
                self.fuel_ok = false;
            }
        }
        let ev = ev?;
        // Not the same reaction too soon, and a breath between any two (a death always gets one).
        if self.said.get(&ev).is_some_and(|t| now.duration_since(*t) < ev.cooldown()) {
            return None;
        }
        if ev != Event::Died && self.last_any.is_some_and(|t| now.duration_since(t) < Duration::from_secs(20)) {
            return None;
        }
        self.said.insert(ev, now);
        self.last_any = Some(now);
        Some(ev)
    }
}

pub fn bank_for(ev: Event) -> (&'static str, &'static [&'static str]) {
    (ev.key(), ev.lines())
}

// ---- Memory: the conversation and what the pilot asked it to remember, kept on this PC ------------

/// Forgetting asked for in the app, for the companion's own copy: a note, or None for everything.
pub static FORGET: std::sync::Mutex<Vec<Option<String>>> = std::sync::Mutex::new(Vec::new());

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Memory {
    pub notes: Vec<String>,
    pub history: Vec<(String, String)>,
}

fn memory_file(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("companion_memory.json")
}

impl Memory {
    pub fn load(data_dir: &Path) -> Memory {
        std::fs::read(memory_file(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self, data_dir: &Path) {
        let _ = std::fs::write(memory_file(data_dir), serde_json::to_vec_pretty(self).unwrap_or_default());
    }
    pub fn push(&mut self, user: String, reply: String) {
        self.history.push((user, reply));
        while self.history.len() > 12 {
            self.history.remove(0);
        }
    }
    /// The prompt's part about the pilot.
    pub fn about_pilot(&self) -> String {
        if self.notes.is_empty() {
            return String::new();
        }
        format!("What the pilot has asked you to remember:\n- {}\n", self.notes.join("\n- "))
    }
}

/// What the companion knows about the pilot without being told: their org (from their RSI page,
/// if they gave their handle for the boot logo), and, for a model on this PC only, when they last
/// flew (from the logbook). Joined to what they asked it to remember.
pub fn about(mem: &Memory, data_dir: &Path, local: bool) -> String {
    let mut out = mem.about_pilot();
    let mut facts = facts(data_dir, local);
    if !facts.is_empty() {
        facts.insert(0, String::new());
        out += &format!("What you know about the pilot:{}\n", facts.join("\n- "));
    }
    out
}

/// The facts, one line each (for the app too).
pub fn facts(data_dir: &Path, local: bool) -> Vec<String> {
    let mut v = Vec::new();
    let boot = crate::orglogo::boot(data_dir);
    if !boot.text.trim().is_empty() && !boot.rsi_handle.is_empty() {
        v.push(format!("Flies for {}", boot.text.trim()));
    }
    if local {
        let list = crate::sessions::load(&crate::sessions::file_in(data_dir));
        if let Some(last) = list.iter().max_by_key(|s| s.start) {
            let end = last.start + last.secs as i64;
            let days = (chrono::Utc::now().timestamp() - end).max(0) / 86400;
            v.push(match days {
                0 => "Last flight: earlier today".to_owned(),
                1 => "Last flight: yesterday".to_owned(),
                d => format!("Last flight: {d} days ago"),
            });
        }
        if !list.is_empty() {
            v.push(format!("Flights logged: {}", list.len()));
        }
        // How their recent sessions went, so she can have thoughts about their flying.
        let mut recent: Vec<&crate::sessions::Session> = list.iter().collect();
        recent.sort_by_key(|s| -s.start);
        let now = chrono::Utc::now().timestamp();
        for s in recent.iter().take(3) {
            let days = (now - s.start - s.secs as i64).max(0) / 86400;
            let when = match days { 0 => "today".to_owned(), 1 => "yesterday".to_owned(), d => format!("{d} days ago") };
            let mut bits = vec![format!("{} min", s.secs / 60)];
            if !s.ships.trim().is_empty() {
                bits.push(format!("in {}", s.ships.trim()));
            }
            if !s.what.trim().is_empty() {
                bits.push(s.what.trim().to_owned());
            }
            if s.earned != 0 {
                bits.push(format!("{} {} aUEC", if s.earned > 0 { "earned" } else { "spent" }, s.earned.abs()));
            }
            for (n, one, many) in [(s.kills, "kill", "kills"), (s.deaths, "death", "deaths"), (s.crashes, "crash", "crashes"), (s.contracts, "contract done", "contracts done")] {
                if n > 0 {
                    bits.push(format!("{n} {}", if n == 1 { one } else { many }));
                }
            }
            v.push(format!("A session {when}: {}", bits.join(", ")));
        }
        // Where they go.
        let book = crate::career::load(data_dir);
        let mut places: Vec<(u32, &crate::career::PlaceRec)> = book.places.iter().map(|p| (p.visits.values().sum::<u32>(), p)).collect();
        places.sort_by(|a, b| b.0.cmp(&a.0));
        let most: Vec<String> = places.iter().take(5).map(|(n, p)| format!("{} ({n})", crate::career::pretty(&p.name))).collect();
        if !most.is_empty() {
            v.push(format!("Places visited most: {}", most.join(", ")));
        }
        let mut last: Vec<&crate::career::PlaceRec> = book.places.iter().collect();
        last.sort_by_key(|p| -p.last_ms);
        let latest: Vec<String> = last.iter().take(3).map(|p| crate::career::pretty(&p.name)).collect();
        if !latest.is_empty() {
            v.push(format!("Places visited lately: {}", latest.join(", ")));
        }
    }
    v
}

/// "Remember that…" / "forget…", handled here: what to say back.
pub enum MemoryAsk {
    Remember(String),
    Forget(Option<String>),
}

pub fn memory_ask(text: &str) -> Option<MemoryAsk> {
    let t = text.trim().trim_end_matches(['.', '!', '?']).trim();
    let low = t.to_lowercase();
    for p in ["please remember that ", "remember that ", "please remember ", "remember ", "make a note that ", "note that "] {
        if low.starts_with(p) && t.len() > p.len() + 2 {
            let what = t[p.len()..].trim();
            return Some(MemoryAsk::Remember(format!("{}{}", what[..1].to_uppercase(), &what[1..])));
        }
    }
    if ["forget everything", "forget all of it", "forget all that", "wipe your memory"].iter().any(|p| low.starts_with(p)) {
        return Some(MemoryAsk::Forget(None));
    }
    for p in ["forget that ", "forget about ", "forget "] {
        if low.starts_with(p) && t.len() > p.len() + 2 {
            return Some(MemoryAsk::Forget(Some(low[p.len()..].trim().to_owned())));
        }
    }
    None
}

impl Memory {
    pub fn apply(&mut self, ask: &MemoryAsk) -> bool {
        match ask {
            MemoryAsk::Remember(n) => {
                if !self.notes.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                    self.notes.push(n.clone());
                    while self.notes.len() > 30 {
                        self.notes.remove(0);
                    }
                }
                true
            }
            MemoryAsk::Forget(None) => {
                let had = !self.notes.is_empty() || !self.history.is_empty();
                self.notes.clear();
                self.history.clear();
                had
            }
            MemoryAsk::Forget(Some(what)) => {
                let words: Vec<&str> = what.split_whitespace().filter(|w| w.len() > 3).collect();
                let before = self.notes.len();
                self.notes.retain(|n| {
                    let l = n.to_lowercase();
                    !(l.contains(what.as_str()) || (!words.is_empty() && words.iter().all(|w| l.contains(w))))
                });
                self.notes.len() != before
            }
        }
    }
}

// ---- Comms: how its voice sounds -----------------------------------------------------------------

/// A two-pole filter (RBJ biquad).
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn new(kind: char, f: f32, q: f32, rate: f32) -> Biquad {
        let w = 2.0 * std::f32::consts::PI * f / rate;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        let (b0, b1, b2) = if kind == 'h' { ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0) } else { ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0) };
        let a0 = 1.0 + al;
        Biquad { b: [b0 / a0, b1 / a0, b2 / a0], a: [-2.0 * c / a0, (1.0 - al) / a0], z: [0.0; 2] }
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// "radio": a narrow, slightly driven comms channel with a squelch tail; "helmet": a close, small
/// space; anything else: the voice as it is.
pub fn comms(effect: &str, pcm: &[i16], rate: u32) -> Vec<i16> {
    let r = rate as f32;
    match effect {
        "radio" => {
            let (mut hp, mut hp2, mut lp, mut lp2) = (Biquad::new('h', 320.0, 0.7, r), Biquad::new('h', 320.0, 0.7, r), Biquad::new('l', 3200.0, 0.7, r), Biquad::new('l', 3200.0, 0.7, r));
            let mut seed: u32 = 0x9e37_79b9;
            let mut noise = || {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
            };
            let mut out: Vec<i16> = Vec::with_capacity(pcm.len() + rate as usize / 5);
            // A short key-up click, the voice, then the squelch tail.
            for i in 0..(rate as usize / 50) {
                out.push((noise() * 2500.0 * (1.0 - i as f32 / (r / 50.0))) as i16);
            }
            for &v in pcm {
                let x = v as f32 / 32768.0;
                let y = lp2.run(lp.run(hp2.run(hp.run(x))));
                let y = (y * 2.2).tanh() * 0.8 + noise() * 0.006;
                out.push((y * 32767.0) as i16);
            }
            for i in 0..(rate as usize / 7) {
                let fade = 1.0 - i as f32 / (r / 7.0);
                out.push((noise() * 3000.0 * fade * fade) as i16);
            }
            out
        }
        "helmet" => {
            let (mut hp, mut lp) = (Biquad::new('h', 140.0, 0.7, r), Biquad::new('l', 6500.0, 0.7, r));
            let d1 = (r * 0.011) as usize;
            let d2 = (r * 0.017) as usize;
            let mut buf: Vec<f32> = Vec::with_capacity(pcm.len());
            for &v in pcm {
                buf.push(lp.run(hp.run(v as f32 / 32768.0)));
            }
            let mut out = vec![0f32; buf.len()];
            for i in 0..buf.len() {
                let mut y = buf[i];
                if i >= d1 {
                    y += out[i - d1] * 0.22;
                }
                if i >= d2 {
                    y += buf[i - d2] * 0.15;
                }
                out[i] = y;
            }
            out.iter().map(|y| ((y * 0.85).clamp(-1.0, 1.0) * 32767.0) as i16).collect()
        }
        _ => pcm.to_vec(),
    }
}

// ---- The time: Standard Earth Time is UTC, and the year is 930 on ---------------------------------

/// The 'verse's year for this one (2026 is 2956).
pub const YEAR_OFFSET: i32 = 930;

fn ordinal(d: u32) -> String {
    let suf = match (d % 10, d % 100) {
        (1, x) if x != 11 => "st",
        (2, x) if x != 12 => "nd",
        (3, x) if x != 13 => "rd",
        _ => "th",
    };
    format!("{d}{suf}")
}

/// "It's 11:11 Standard Earth Time." (and the date when asked for it).
pub fn set_time(now: chrono::DateTime<chrono::Utc>, with_date: bool) -> String {
    use chrono::Datelike;
    let t = now.format("%H:%M").to_string();
    if with_date {
        format!("It's {t} Standard Earth Time, on {} {}, {}.", now.format("%B"), ordinal(now.day()), now.year() + YEAR_OFFSET)
    } else {
        format!("It's {t} Standard Earth Time.")
    }
}

/// For the prompt: the time and date as the 'verse counts them.
pub fn set_now() -> String {
    use chrono::Datelike;
    let n = chrono::Utc::now();
    format!("It is now {} Standard Earth Time (SET) on {} {}, {}.", n.format("%H:%M"), n.format("%B"), ordinal(n.day()), n.year() + YEAR_OFFSET)
}

/// "Local time" asked for: the time by the sun where you stand, on a planet or moon.
pub fn wants_local(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("local time") || t.contains("time here") || t.contains("time is it here") || t.contains("local")  && t.contains("time")
}

/// The answer to a time question: local time on the body when asked for it and known, else SET.
pub fn time_answer(text: &str, with_date: bool, local: &str) -> String {
    if wants_local(text) {
        if local.is_empty() {
            return format!("I can't read the local time without a position on a planet or moon. {}", set_time(chrono::Utc::now(), with_date));
        }
        return format!("It's {local}.");
    }
    set_time(chrono::Utc::now(), with_date)
}

/// A question about the time ("what time is it?") or the date ("what's the date?").
pub fn time_ask(text: &str) -> Option<bool> {
    let t = text.to_lowercase();
    let date = ["what's the date", "what is the date", "what day is it", "today's date", "what's today", "what year is it", "what year"].iter().any(|p| t.contains(p));
    let time = ["what time is it", "what's the time", "what is the time", "time is it", "current time", "got the time", "tell me the time", "local time"].iter().any(|p| t.contains(p));
    if date {
        Some(true)
    } else if time {
        Some(false)
    } else {
        None
    }
}

// ---- Quiet-time remarks --------------------------------------------------------------------------

/// The prompt for an unprompted remark: nothing about the ship, so it can go to any brain.
pub const QUIET_PROMPT: &str = "(The pilot hasn't spoken for a while and things are calm. Say one short, natural, unprompted \
     remark to them, as a crewmate would on a long flight: something from the archive record below that you find \
     interesting, a thought about it, or a light question. One or two sentences. Don't greet them and don't ask if they \
     need anything.)";

/// When to make the next remark, minutes of quiet: somewhere in 6-14.
pub fn quiet_gap() -> Duration {
    let x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    Duration::from_secs(360 + (x % 480) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_earth_time() {
        use chrono::TimeZone;
        let t = chrono::Utc.with_ymd_and_hms(2026, 12, 23, 11, 11, 0).unwrap();
        assert_eq!(set_time(t, false), "It's 11:11 Standard Earth Time.");
        assert_eq!(set_time(t, true), "It's 11:11 Standard Earth Time, on December 23rd, 2956.");
        assert_eq!(time_ask("Hey, what time is it?"), Some(false));
        assert_eq!(time_ask("what's the date today"), Some(true));
        assert_eq!(time_ask("tell me about Pyro"), None);
        assert_eq!(time_ask("what's the local time?"), Some(false));
        assert_eq!(time_answer("what's the local time", false, "14:20 local time on Daymar"), "It's 14:20 local time on Daymar.");
        assert!(time_answer("what's the local time", false, "").starts_with("I can't read the local time"));
    }

    #[test]
    fn decks_never_repeat_back_to_back() {
        let d = std::env::temp_dir().join(format!("crew-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let lines = Event::Landed.lines();
        let said: Vec<&str> = (0..lines.len() * 3).map(|_| pick(&d, "landed", lines)).collect();
        assert!(said.windows(2).all(|w| w[0] != w[1]));
        assert_eq!(said[..lines.len()].iter().collect::<std::collections::HashSet<_>>().len(), lines.len());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_game_words_in_the_banks() {
        let banks = [Event::PowerUp, Event::JumpStart, Event::JumpEnd, Event::Landed, Event::TookOff, Event::Kill, Event::Died, Event::NewContract];
        for l in banks.iter().flat_map(|e| e.lines().iter()).chain(FILLERS).chain(NOTED).chain(FORGOT) {
            let low = l.to_lowercase();
            assert!(!low.contains("game") && !low.contains("lore") && !low.contains("star citizen") && !l.chars().any(|c| c.is_ascii_digit()), "{l}");
        }
    }

    #[test]
    fn remember_and_forget() {
        let mut m = Memory::default();
        let Some(a) = memory_ask("Remember that my favourite ship is the Cutlass.") else { panic!() };
        assert!(m.apply(&a));
        assert_eq!(m.notes, vec!["My favourite ship is the Cutlass".to_string()]);
        assert!(m.about_pilot().contains("Cutlass"));
        assert!(m.apply(&memory_ask("forget my favourite ship").unwrap()));
        assert!(m.notes.is_empty());
        assert!(memory_ask("what do you remember about Pyro").is_none());
    }

    #[test]
    fn low_quantum_fuel_once() {
        let mut w = Watch::default();
        let t = Instant::now();
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::PWR_PLANTS, Value::Bool(true));
        s.put(id::QT_FUEL, Value::F32(0.5));
        assert_eq!(w.tick(&s, t), None);
        s.put(id::QT_FUEL, Value::F32(0.4));
        let _ = w.tick(&s, t + Duration::from_secs(30));
        s.put(id::QT_FUEL, Value::F32(0.15));
        assert_eq!(w.tick(&s, t + Duration::from_secs(60)), Some(Event::FuelLow));
        s.put(id::QT_FUEL, Value::F32(0.14));
        assert_eq!(w.tick(&s, t + Duration::from_secs(90)), None);
    }

    #[test]
    fn reactions_from_the_ship() {
        let mut w = Watch::default();
        let t0 = Instant::now();
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::PWR_PLANTS, Value::Bool(false));
        s.put(id::LANDED, Value::Bool(true));
        assert_eq!(w.tick(&s, t0), None);
        s.put(id::PWR_PLANTS, Value::Bool(true));
        assert_eq!(w.tick(&s, t0 + Duration::from_secs(1)), Some(Event::PowerUp));
        s.put(id::LANDED, Value::Bool(false));
        assert_eq!(w.tick(&s, t0 + Duration::from_secs(30)), None);
        assert_eq!(w.tick(&s, t0 + Duration::from_secs(34)), Some(Event::TookOff));
        s.put(id::QT_STATE, Value::U8(4));
        assert_eq!(w.tick(&s, t0 + Duration::from_secs(40)), None, "too soon after the last");
        s.put(id::QT_STATE, Value::U8(0));
        assert_eq!(w.tick(&s, t0 + Duration::from_secs(80)), Some(Event::JumpEnd));
    }

    #[test]
    fn comms_effects_keep_the_voice() {
        let pcm: Vec<i16> = (0..16000).map(|i| ((i as f32 * 0.12).sin() * 9000.0) as i16).collect();
        let radio = comms("radio", &pcm, 16000);
        assert!(radio.len() > pcm.len());
        assert!(radio.iter().any(|v| v.unsigned_abs() > 3000));
        assert_eq!(comms("helmet", &pcm, 16000).len(), pcm.len());
        assert_eq!(comms("", &pcm, 16000), pcm);
    }
}
