//! The voice companion: talk with an AI about the Star Citizen universe in an ElevenLabs voice.
//!
//! Hold the push-to-talk key (or say the wake word, then "let's talk") and ask. What you said is
//! turned to text by ElevenLabs, answered by the brain you picked (an ElevenLabs Agent, Claude, a
//! model on this PC, or any OpenAI-compatible service, each with your own key), with excerpts from
//! the Star Citizen Wiki for the lore, and spoken back in your ElevenLabs voice.
//!
//! Game data never goes out: the brain gets your words and wiki text, nothing from the telemetry.
//! Questions about your own ship and session (fuel, arrival, threats, where you are...) are caught
//! first and answered on this PC by the Windows voice. The cockpit warnings can use the ElevenLabs
//! voice too, as fixed phrases made once and kept on this PC: no game numbers are ever sent.

use std::collections::VecDeque;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};

use crate::voiceaudio;

const ELEVEN: &str = "https://api.elevenlabs.io";
const RATE: u32 = 16000;

#[derive(Clone, Debug, PartialEq)]
pub enum Brain {
    /// An ElevenLabs Conversational AI agent the user made (its knowledge and voice set there).
    Agent { agent_id: String },
    /// Claude through the Anthropic API.
    Claude { key: String, model: String },
    /// Any OpenAI-compatible chat API: OpenAI, OpenRouter, or a model on this PC (Ollama, LM Studio).
    OpenAi { base: String, key: String, model: String },
}

#[derive(Clone, Debug)]
pub struct Config {
    pub eleven_key: String,
    pub voice_id: String,
    pub brain: Brain,
    /// Push-to-talk key (virtual-key code).
    pub ptt: Option<i32>,
    /// What the companion calls itself.
    pub name: String,
    /// Speak the fixed cockpit warnings in the ElevenLabs voice too.
    pub warnings: bool,
    /// React in character to jumps, landings, kills and the rest.
    pub reactions: bool,
    /// Say something now and then when all is quiet.
    pub chatter: bool,
    /// Strict records: every fact about the 'verse must come from the records, checked on this PC
    /// before it's spoken. Off (the default): the records guide it, as before.
    pub strict_lore: bool,
    /// No quiet-time remarks while the radio plays.
    pub quiet_radio: bool,
    /// How the voice sounds: "" as it is, "radio" or "helmet".
    pub effect: String,
    /// The voice and ears on this PC instead of ElevenLabs (voice_id is then "piper:<voice>").
    pub offline: Option<Offline>,
    /// A cloud brain hears about the pilot's flying too (their recent sessions, places and how the
    /// ship stands), so it can have thoughts about it. A brain on this PC always does.
    pub share_flying: bool,
}

/// The companion's voice and ears on this PC (Piper and whisper.cpp, see localvoice.rs).
#[derive(Clone, Debug)]
pub struct Offline {
    pub data_dir: PathBuf,
    pub voice: String,
    pub ears: String,
}

impl Config {
    /// A model on this PC: the only brain that may hear the ship's state.
    pub fn brain_is_local(&self) -> bool {
        matches!(&self.brain, Brain::OpenAi { base, .. } if base.contains("localhost") || base.contains("127.0.0.1"))
    }

    /// Whether the brain hears about the pilot's flying and the ship: always on this PC, and for a
    /// cloud brain when the pilot allows it.
    pub fn sees_flying(&self) -> bool {
        self.brain_is_local() || self.share_flying
    }
}

/// The ship's state in words, kept fresh by the bridge (told only to a model on this PC), and
/// whether a quiet remark would fit now.
pub static BRIEF: Mutex<String> = Mutex::new(String::new());
pub static IN_GAME: AtomicBool = AtomicBool::new(false);
pub static CALM: AtomicBool = AtomicBool::new(false);

/// Whether the latest frame is from inside the 'verse: not the main menu, not a loading screen.
/// A source that doesn't say (state 0 or none) counts while there's a ship.
pub fn in_the_verse(s: &crate::snapshot::Snapshot) -> bool {
    use crate::{fields_gen::id, wire::Value};
    match s.get(id::GAME_STATE) {
        Value::U8(3) => true,
        Value::U8(1 | 2) => false,
        _ => matches!(s.get(id::VEH_PRESENT), Value::Bool(true)),
    }
}

/// What the app shows.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Status {
    /// 0 off, 1 ready, 2 listening, 3 thinking, 4 speaking.
    pub state: u8,
    pub error: String,
    /// The conversation: ("you" | "ai" | "ship", text), newest last.
    pub log: VecDeque<(String, String)>,
}

/// Set by the app when the settings change, or to say a test line.
pub static RELOAD: AtomicBool = AtomicBool::new(false);
pub static TEST: AtomicBool = AtomicBool::new(false);

/// Adds the ship's own (local) answer to the conversation shown in the app.
pub fn note_ship(text: &str) {
    log_line("ship", text);
}

pub static STATUS: std::sync::LazyLock<Mutex<Status>> = std::sync::LazyLock::new(|| Mutex::new(Status::default()));

fn set_state(s: u8) {
    STATUS.lock().expect("companion").state = s;
}
fn log_line(who: &str, text: &str) {
    let mut st = STATUS.lock().expect("companion");
    st.log.push_back((who.to_owned(), text.to_owned()));
    while st.log.len() > 40 {
        st.log.pop_front();
    }
}
fn set_error(e: &str) {
    STATUS.lock().expect("companion").error = e.to_owned();
    if !e.is_empty() {
        tracing::warn!("voice companion: {e}");
    }
}

/// A question about your own ship or session, answered on this PC.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Local {
    Ask(crate::voice::Question),
    WhereAmI,
    Status,
}

/// Catches questions about the player's own game, so they never go to the cloud.
pub fn local_question(text: &str) -> Option<Local> {
    use crate::voice::Question as Q;
    // Whole words only ("eta" isn't in "interplanetary"), apostrophes kept ("who's").
    let t: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    let t = format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "));
    let has = |w: &[&str]| w.iter().any(|x| t.contains(&format!(" {x} ")));
    let mine = has(&["my", "our", "we", "i", "this ship", "the ship", "here", "right now"]);
    if has(&["fuel", "jumps left", "how many jumps"]) {
        return Some(Local::Ask(Q::Fuel));
    }
    if has(&["when do we arrive", "time to arrival", "how far", "how long until", "eta"]) {
        return Some(Local::Ask(Q::Arrival));
    }
    if has(&["who is shooting", "who's shooting", "taking fire", "threat", "under attack"]) {
        return Some(Local::Ask(Q::Threats));
    }
    if has(&["where am i", "where are we", "my location", "what is this place", "what's this place", "tell me about this place", "about this place", "where is this"]) {
        return Some(Local::WhereAmI);
    }
    if has(&["status report", "ship status", "damage report", "hull"]) && mine {
        return Some(Local::Status);
    }
    if has(&["best contract", "which contract", "what should i do next"]) {
        return Some(Local::Ask(Q::Contract));
    }
    if has(&["trade run", "what should i haul", "best run"]) {
        return Some(Local::Ask(Q::Trade));
    }
    if has(&["this rock", "worth mining", "crack it"]) {
        return Some(Local::Ask(Q::Rock));
    }
    if has(&["server status", "are the servers"]) {
        return Some(Local::Ask(Q::Server));
    }
    None
}

/// The cockpit warnings that may be spoken in the ElevenLabs voice: fixed text, no game numbers.
pub const FIXED_PHRASES: &[&str] = &[
    // The Comms page's messages (no names: those are game data).
    "Your hangar's ready.",
    "Careful, ships left here get impounded.",
    "They've impounded the ship.",
    "You've got a party invite.",
    "Someone from the party is jumping to us.",
    "Your CrimeStat just went up.",
    "You're wanted here.",
    "Message from your contract giver.",
    "Warning. Power failure.",
    "Warning. Incoming missile.",
    "Warning. Hull integrity critical.",
    "Hull integrity fifty percent.",
    "Shields down.",
    "Hydrogen fuel low.",
    "Quantum fuel low.",
    "Quantum drive calibrated.",
    "Arriving.",
    "Taking fire from the front.",
    "Taking fire from behind.",
    "Taking fire from the left.",
    "Taking fire from the right.",
];

pub enum Req {
    /// Listen and answer: `ptt` records while the key is held, else until you stop speaking.
    Listen { ptt: bool },
    /// A fixed warning in the ElevenLabs voice (falls back to the Windows voice if it can't).
    Fixed(String),
    /// Say this (from the app's test button).
    Test,
    /// A moment worth a word from the crew.
    React(crate::crew::Event),
    /// A fixed line (the radio's announcement), made once in the voice.
    Line(&'static str),
    /// Say this in the voice (the clock, asked as a command).
    Say(String),
    /// "Request a song": ask which, then take the answer as the request.
    AskSong,
    /// How a song request went: she tells the pilot in a line of her own.
    SongDone(crate::radio::Outcome),
    /// "What is this place?": the lore of where you are (place, body, system), asked for out loud.
    AboutHere(String, String, String),
}

/// What the companion hands back to the bridge's voice loop.
pub enum Out {
    /// Answer this on this PC with the Windows voice.
    Local(Local),
    /// Say this with the Windows voice (a warning that couldn't be made in the ElevenLabs voice).
    WindowsSay(String),
    /// Carry out a command the conversation led to (the words of one of the voice commands).
    Command(String),
}

pub struct Companion {
    pub tx: mpsc::Sender<Req>,
    pub rx: mpsc::Receiver<Out>,
    pub cfg: Config,
    ptt_was: bool,
}

impl Companion {
    pub fn start(cfg: Config, data_dir: PathBuf) -> Companion {
        let (tx, req_rx) = mpsc::channel::<Req>();
        let (out_tx, rx) = mpsc::channel::<Out>();
        let c = cfg.clone();
        crate::lore::start(&data_dir);
        std::thread::spawn(move || worker(c, data_dir, req_rx, out_tx));
        set_state(1);
        tracing::info!("voice companion ready ({})", match &cfg.brain {
            Brain::Agent { .. } => "ElevenLabs Agent",
            Brain::Claude { .. } => "Claude",
            Brain::OpenAi { base, .. } if base.contains("localhost") || base.contains("127.0.0.1") => "a model on this PC",
            Brain::OpenAi { .. } => "an OpenAI-compatible service",
        });
        Companion { tx, rx, cfg, ptt_was: false }
    }

    /// Call often: starts listening when the push-to-talk key goes down.
    pub fn poll_ptt(&mut self) {
        let Some(vk) = self.cfg.ptt else { return };
        let down = voiceaudio::key_down(vk);
        if down && !self.ptt_was && STATUS.lock().expect("companion").state == 1 {
            let _ = self.tx.send(Req::Listen { ptt: true });
        }
        self.ptt_was = down;
    }

    /// Whether a warning should go to the ElevenLabs voice.
    pub fn takes_warning(&self, text: &str) -> bool {
        self.cfg.warnings && FIXED_PHRASES.contains(&text)
    }
}

/// Takes what has queued up and leaves out the listens and reactions (their moment has passed).
/// Everything else is kept: an answer to the pilot is often waiting there behind an "On it."
fn still_wanted(rx: &mpsc::Receiver<Req>) -> Vec<Req> {
    rx.try_iter().filter(|r| !matches!(r, Req::Listen { .. } | Req::React(_))).collect()
}

fn worker(cfg: Config, data_dir: PathBuf, rx: mpsc::Receiver<Req>, out: mpsc::Sender<Out>) {
    use crate::crew;
    let stop = Arc::new(AtomicBool::new(false));
    let mut mem = crew::Memory::load(&data_dir);
    let (mut last_activity, mut gap, mut remarks) = (Instant::now(), crew::quiet_gap(), 0u32);
    // What came in while she was talking and still wants doing.
    let mut kept: std::collections::VecDeque<Req> = Default::default();
    loop {
        let req = match kept.pop_front().map_or_else(|| rx.recv_timeout(Duration::from_secs(2)), Ok) {
            Ok(r) => Some(r),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        // Forgetting asked for in the app.
        for f in std::mem::take(&mut *crew::FORGET.lock().expect("forget")) {
            match f {
                Some(n) => mem.notes.retain(|x| *x != n),
                None => {
                    mem.notes.clear();
                    mem.history.clear();
                }
            }
            mem.save(&data_dir);
        }
        let paused = crate::voice::PAUSED.load(Ordering::Relaxed);
        let r = match req {
            // Quiet for a while, in the 'verse and nothing going on: a remark, at most two until you talk.
            None => {
                let radio_quiet = cfg.quiet_radio && crate::radio::PLAYING.load(Ordering::Relaxed);
                let ready = cfg.chatter && !radio_quiet && !paused && remarks < 2 && last_activity.elapsed() >= gap && IN_GAME.load(Ordering::Relaxed) && CALM.load(Ordering::Relaxed);
                if !ready {
                    continue;
                }
                last_activity = Instant::now();
                gap = crew::quiet_gap();
                remarks += 1;
                set_state(3);
                remark(&cfg, &data_dir, &mem, &stop).and_then(|said| {
                    if said.is_empty() {
                        return Ok(());
                    }
                    // Kept, so an answer to it makes sense to the brain.
                    mem.push("(The pilot was quiet; you spoke up.)".into(), said.clone());
                    follow_up(&cfg, &data_dir, &said, &mut mem, &out, &stop)
                })
            }
            Some(Req::React(ev)) => {
                if !cfg.reactions || paused || !IN_GAME.load(Ordering::Relaxed) {
                    continue;
                }
                last_activity = Instant::now();
                let (bank, lines) = crew::bank_for(ev);
                let line = crew::pick(&data_dir, bank, lines);
                cached(&cfg, &data_dir, line, &stop).map(|_| log_line("ai", line))
            }
            Some(Req::Line(line)) => cached(&cfg, &data_dir, line, &stop).map(|_| log_line("ai", line)).or_else(|e| {
                let _ = out.send(Out::WindowsSay(line.to_owned()));
                Err(e)
            }),
            Some(Req::AboutHere(place, body, system)) => {
                last_activity = Instant::now();
                set_state(3);
                about_here(&cfg, &data_dir, &mem, &place, &body, &system, &stop).or_else(|e| {
                    // The brain or the voice can't be reached: where you are, at least.
                    let at: Vec<&str> = [&place, &body, &system].into_iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
                    if at.is_empty() {
                        return Err(e);
                    }
                    let line = format!("We're at {}.", at.join(", "));
                    log_line("ai", &line);
                    let _ = out.send(Out::WindowsSay(line.clone()));
                    tracing::warn!("voice companion: {e:#}");
                    Ok(line)
                }).and_then(|said| {
                    mem.push("What is this place?".into(), said.clone());
                    follow_up(&cfg, &data_dir, &said, &mut mem, &out, &stop)
                })
            }
            Some(Req::Say(text)) => speak(&cfg, &text, &stop).map(|_| log_line("ai", &text)).or_else(|e| {
                let _ = out.send(Out::WindowsSay(text));
                Err(e)
            }),
            Some(Req::SongDone(o)) => {
                let line = song_line(&cfg, &data_dir, &o);
                speak(&cfg, &line, &stop).map(|_| log_line("ai", &line))
            }
            Some(Req::Fixed(text)) => fixed(&cfg, &data_dir, &text, &stop).or_else(|e| {
                let _ = out.send(Out::WindowsSay(text));
                Err(e)
            }),
            Some(Req::Test) => {
                let hello = format!("Hello. I'm {}. Ask me anything about the 'verse.", cfg.name);
                speak(&cfg, &hello, &stop).map(|_| log_line("ai", &hello))
            }
            Some(Req::AskSong) => {
                SONG_ASKED.store(true, Ordering::Relaxed);
                let line = "Sure. What song or artist would you like to hear?";
                log_line("ai", line);
                let r = speak(&cfg, line, &stop).and_then(|_| {
                    std::thread::sleep(Duration::from_millis(250));
                    converse(&cfg, &data_dir, false, Duration::ZERO, &mut mem, &out, &stop).map(|_| ())
                });
                SONG_ASKED.store(false, Ordering::Relaxed);
                last_activity = Instant::now();
                r
            }
            Some(Req::Listen { ptt }) => {
                // Called by the wake word: answer in words (never the same twice running), not a chime.
                // Unless you're already going on ("Nova, play the radio"): then she only listens.
                let mut back = Duration::ZERO;
                if !ptt {
                    std::thread::sleep(Duration::from_millis(250));
                    if voiceaudio::talking(220) {
                        back = Duration::from_millis(700);
                    }
                }
                if !ptt && back.is_zero() {
                    let hi = next_ack(&data_dir);
                    if cached(&cfg, &data_dir, &hi, &stop).is_err() {
                        let _ = out.send(Out::WindowsSay(hi));
                        std::thread::sleep(Duration::from_millis(900));
                    }
                }
                let r = converse(&cfg, &data_dir, ptt, back, &mut mem, &out, &stop)
                    .and_then(|said| said.map_or(Ok(()), |t| follow_up(&cfg, &data_dir, &t, &mut mem, &out, &stop)));
                last_activity = Instant::now();
                remarks = 0;
                r
            }
        };
        match r {
            Ok(()) => set_error(""),
            Err(e) => set_error(&format!("{e:#}")),
        }
        set_state(1);
        // Drop listens and reactions that queued up meanwhile (a key held through a long reply).
        kept.extend(still_wanted(&rx));
    }
}

/// The lore of where you are, on your asking: the place's name (never its coordinates) goes to the
/// lore lookup and the brain.
fn about_here(cfg: &Config, data_dir: &std::path::Path, mem: &crate::crew::Memory, place: &str, body: &str, system: &str, stop: &Arc<AtomicBool>) -> Result<String> {
    let names: Vec<&str> = [place, body, system].into_iter().filter(|n| !n.trim().is_empty()).collect();
    if names.is_empty() {
        let line = "I can't tell where we are yet. Give me a location fix and ask again.";
        log_line("ai", line);
        return cached(cfg, data_dir, line, stop).map(|_| line.to_owned());
    }
    let mut lore = crate::lore::for_place(data_dir, &names);
    if lore.matches("[Galactapedia:").count() < 2 {
        lore += &wiki_for(names[0], 1).unwrap_or_default();
    }
    let here = names.join(", ");
    let ask = format!(
        "(The pilot asks where we are. We're at {here}. Say so first, by name, then tell them about it in character from the archive records: \
         what it is, who runs it or lives there, and a little of its history. Up to four short sentences.)"
    );
    // Filler while it's looked up, if the archive is slow.
    let job = {
        let (cfg, notes, hist, stop) = (cfg.clone(), crate::crew::about(mem, data_dir, cfg.sees_flying()), mem.history.clone(), stop.clone());
        std::thread::spawn(move || -> Result<(String, Option<(Vec<i16>, u32)>)> {
            match &cfg.brain {
                Brain::Agent { agent_id } => agent_turn(&cfg, agent_id, &ask, &lore, &notes, &hist, &stop).map(|(t, p, r)| (t, Some((p, r)))),
                _ => chat(&cfg, &ask, &lore, &notes, &hist).map(|t| (in_world(&t), None)),
            }
        })
    };
    let t0 = Instant::now();
    while !job.is_finished() && t0.elapsed() < Duration::from_millis(1300) {
        std::thread::sleep(Duration::from_millis(40));
    }
    if !job.is_finished() {
        let _ = cached(cfg, data_dir, crate::crew::pick(data_dir, "filler", crate::crew::FILLERS), stop);
        set_state(3);
    }
    let (reply, audio) = job.join().map_err(|_| anyhow!("the reply was lost"))??;
    // About the place: nothing to do (a command it wrote anyway isn't read out).
    let (reply, _) = take_commands(&reply);
    log_line("ai", &reply);
    match audio {
        Some((pcm, rate)) => play_voice(cfg, &pcm, rate, stop)?,
        None => speak(cfg, &reply, stop)?,
    }
    Ok(reply)
}

// ---- Telling the pilot how a song request went ---------------------------------------------------

/// What she has said about song requests lately (kept on this PC), so no line comes twice.
fn song_lines_file(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("companion_song_lines.json")
}

fn same_line(a: &str, b: &str) -> bool {
    let n = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    n(a) == n(b)
}

/// Canned lines for when the brain can't be asked: {song} is the song, {asked} the pilot's words.
const SONG_OK: &[&str] = &[
    "Done. {song} is in the queue at The People's Radio.",
    "Request's in. {song}, coming up on The People's Radio.",
    "The People's Radio took it: {song} is on its way.",
    "Queued. Keep the channel open for {song}.",
    "You're on the list. {song} plays soon.",
    "Sent from the cockpit to Levski: {song} is lined up.",
    "Good pick. {song} is queued.",
    "The station says yes. {song} is up shortly.",
    "{song}, requested under your name. Stay tuned.",
    "Got it through. Listen out for {song}.",
];
const SONG_NO: &[&str] = &[
    "The People's Radio couldn't find {asked}. Try another title?",
    "No luck with {asked}. The station doesn't have it.",
    "{asked} isn't in the station's library. Pick something else?",
    "The station came back empty on {asked}.",
    "Couldn't get {asked} on. Want to try a different song?",
    "Levski's shelves don't have {asked}. Another one?",
    "That one didn't go through. {asked} isn't on the station's list.",
    "Nothing for {asked}. Maybe try the song's title.",
];

fn fill(t: &str, o: &crate::radio::Outcome) -> String {
    t.replace("{song}", &o.song).replace("{asked}", &o.asked)
}

/// A line about the request: the brain thinks one up, told what happened and what she said before;
/// a canned one (never the last few) when it can't. Only the song and the station's answer go to
/// the brain: nothing from the game.
fn song_line(cfg: &Config, data_dir: &std::path::Path, o: &crate::radio::Outcome) -> String {
    let mut recent: Vec<String> = std::fs::read(song_lines_file(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let fresh = |l: &str, recent: &[String]| !l.trim().is_empty() && !recent.iter().any(|r| same_line(r, l));
    let mut line = None;
    if !matches!(cfg.brain, Brain::Agent { .. }) {
        let what = if o.queued {
            format!("The station took it: \"{}\" is in the queue (the pilot asked for \"{}\").", o.song, o.asked)
        } else {
            format!("The station couldn't put it on. The pilot asked for \"{}\"; the station said: \"{}\".", o.asked, o.reply)
        };
        let before: String = recent.iter().rev().take(12).map(|l| format!("- {l}\n")).collect();
        let ask = format!(
            "(You just sent the pilot's song request to The People's Radio of Levski. {what} Tell the pilot in one short spoken \
             sentence, under 22 words, in your own voice: warm, playful, a little different every time. Name the song. \
             No quotation marks, no stage directions, no lists. Don't reuse any of these lines or open the same way:\n{before})"
        );
        let sys = system_prompt(cfg, "", "");
        for _ in 0..2 {
            match model_call(cfg, &sys, vec![json!({"role": "user", "content": ask})]) {
                Ok(t) => {
                    let (t, _) = take_commands(&t);
                    let t = in_world(t.trim().trim_matches('"').trim());
                    let t: String = t.lines().next().unwrap_or("").chars().take(220).collect();
                    if fresh(&t, &recent) {
                        line = Some(t);
                        break;
                    }
                }
                Err(e) => {
                    tracing::info!("companion: no song line from the brain ({e:#}), using a stock one");
                    break;
                }
            }
        }
    }
    let line = line.unwrap_or_else(|| {
        let bank = if o.queued { SONG_OK } else { SONG_NO };
        let start = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) as usize) % bank.len();
        (0..bank.len())
            .map(|i| fill(bank[(start + i) % bank.len()], o))
            .find(|l| fresh(l, &recent))
            .unwrap_or_else(|| fill(bank[start], o))
    });
    recent.push(line.clone());
    let keep = recent.len().saturating_sub(40);
    recent.drain(..keep);
    let _ = serde_json::to_vec(&recent).map(|b| std::fs::write(song_lines_file(data_dir), b));
    line
}

/// Set while it waits for the song after "request a song" (the next thing you say is the request).
static SONG_ASKED: AtomicBool = AtomicBool::new(false);

/// The song out of an answer to "what would you like to hear?" ("play daft punk", "how about one more time").
fn song_from_answer(t: &str) -> String {
    let mut s = t.trim();
    for lead in ["can you play ", "could you play ", "please play ", "play ", "how about ", "something by ", "anything by ", "some ", "i'd like ", "i want ", "let's hear ", "put on "] {
        if let Some(r) = s.strip_prefix(lead) {
            s = r.trim();
        }
    }
    s.to_owned()
}

/// Whether what it said wants an answer: it ends on a question.
pub fn asks(said: &str) -> bool {
    let t = said.trim_end_matches(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ')');
    t.ends_with('?')
}

/// The conversation goes on while it asks you something: it listens for your answer (no wake word,
/// no key) for a few seconds; say nothing and it lets it drop. Ten turns in a row at most.
fn follow_up(cfg: &Config, data_dir: &std::path::Path, said: &str, mem: &mut crate::crew::Memory, out: &mpsc::Sender<Out>, stop: &Arc<AtomicBool>) -> Result<()> {
    let mut last = said.to_owned();
    for _ in 0..10 {
        if !asks(&last) || crate::voice::PAUSED.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
        match converse(cfg, data_dir, false, Duration::ZERO, mem, out, stop)? {
            Some(t) => last = t,
            None => break,
        }
    }
    Ok(())
}

/// An unprompted remark, from the brain (it hears nothing about the ship for this).
fn remark(cfg: &Config, data_dir: &std::path::Path, mem: &crate::crew::Memory, stop: &Arc<AtomicBool>) -> Result<String> {
    let notes = crate::crew::about(mem, data_dir, cfg.sees_flying());
    let p = crate::crew::QUIET_PROMPT;
    // Something from the records to talk about, so a remark about the 'verse has its facts: by
    // turns an event from the timeline (this month's when there is one) and a Galactapedia article.
    // Only the archive on this PC: nothing about the game goes with it.
    let pick = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as usize / 1000).unwrap_or(0);
    let lore = {
        let gp = if pick % 2 == 1 { crate::lore::quiet_piece(data_dir, pick / 2) } else { String::new() };
        if gp.is_empty() { crate::lorebook::quiet_piece(pick / 2, chrono::Datelike::month(&chrono::Utc::now())) } else { gp }
    };
    let (text, audio) = match &cfg.brain {
        Brain::Agent { agent_id } => {
            let (t, pcm, rate) = agent_turn(cfg, agent_id, p, &lore, &notes, &mem.history, stop)?;
            (t, Some((pcm, rate)))
        }
        _ => (in_world(&chat(cfg, p, &lore, &notes, &mem.history)?), None),
    };
    // A remark with nothing the records back up isn't worth breaking the quiet for.
    if text == NOTHING_ON_IT {
        return Ok(String::new());
    }
    // The game may have closed while the brain was thinking.
    if !IN_GAME.load(Ordering::Relaxed) {
        return Ok(String::new());
    }
    tracing::info!("companion: spoke up unprompted");
    log_line("ai", &text);
    match audio {
        Some((pcm, rate)) => play_voice(cfg, &pcm, rate, stop)?,
        None => speak(cfg, &text, stop)?,
    }
    Ok(text)
}

/// What the companion says when called. Each is used once before any comes round again, and a
/// new round never starts with the one just said.
const ACKS: &[&str] = &[
    "Yes?", "How can I help?", "What do you need?", "I'm listening.", "Go ahead.", "What's up?",
    "Right here.", "What can I do for you?", "Talk to me.", "At your service.", "Ready when you are.",
    "What's on your mind?", "Standing by.", "You called?", "Here. What is it?", "Go on.",
    "Yeah?", "What've you got?", "I'm all ears.", "Need something?", "Listening.", "What is it?",
    "How can I help you?", "Fire away.", "Yes, Captain?", "Ready.", "What's the word?", "I'm here.",
    "Tell me.", "What do you need from me?",
];

fn next_ack(data_dir: &std::path::Path) -> String {
    let file = data_dir.join("companion_acks.json");
    let mut deck: Vec<usize> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    deck.retain(|&i| i < ACKS.len());
    let last = std::fs::read_to_string(data_dir.join("companion_ack_last.txt")).ok().and_then(|t| t.trim().parse::<usize>().ok());
    if deck.is_empty() {
        deck = shuffled(ACKS.len());
        if deck.len() > 1 && Some(deck[deck.len() - 1]) == last {
            deck.swap(0, ACKS.len() - 1);
        }
    }
    let i = deck.pop().unwrap_or(0);
    let _ = std::fs::write(&file, serde_json::to_vec(&deck).unwrap_or_default());
    let _ = std::fs::write(data_dir.join("companion_ack_last.txt"), i.to_string());
    ACKS[i].to_owned()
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

/// One turn: listens, answers. The answer, when it spoke one (to see whether it asked something).
fn converse(cfg: &Config, data_dir: &std::path::Path, ptt: bool, back: Duration, mem: &mut crate::crew::Memory, out: &mpsc::Sender<Out>, stop: &Arc<AtomicBool>) -> Result<Option<String>> {
    use crate::crew;
    set_state(2);
    let vk = cfg.ptt;
    let mut heard = false;
    let mut quiet_since: Option<Duration> = None;
    let audio = voiceaudio::listen(back, &mut |s, t| {
        if ptt {
            // Until the key is let go (at least half a second, at most 30 s).
            return t > Duration::from_secs(30) || (t > Duration::from_millis(500) && !vk.is_some_and(voiceaudio::key_down));
        }
        // Wake word: until you've stopped speaking for 1.2 s, or 4 s of nothing, or 15 s.
        let lvl = voiceaudio::level(s, (RATE / 10) as usize);
        if lvl > voiceaudio::SPEECH {
            heard = true;
            quiet_since = None;
        } else if heard && quiet_since.is_none() {
            quiet_since = Some(t);
        }
        t > Duration::from_secs(15) || (!heard && t > Duration::from_secs(4)) || quiet_since.is_some_and(|q| t - q > Duration::from_millis(1200))
    })?;
    if audio.len() < (RATE / 3) as usize || voiceaudio::level(&audio, audio.len()) < 0.003 {
        tracing::info!("companion: nothing said to her in {:.1} s", audio.len() as f32 / RATE as f32);
        return Ok(None);
    }
    set_state(3);
    let text = transcribe(cfg, &audio)?;
    let text = text.trim().to_owned();
    if text.is_empty() {
        // Something was said, but no words came of it: she says so rather than nothing.
        tracing::info!("companion: no words in the {:.1} s she heard", audio.len() as f32 / RATE as f32);
        return cached(cfg, data_dir, "Sorry, I didn't catch that.", stop).map(|_| None);
    }
    log_line("you", &text);
    // "Request a song": it asks what you'd like, and your next words are the request.
    if SONG_ASKED.swap(false, Ordering::Relaxed) {
        let t = crate::voice::fold(&text, "computer");
        if matches!(t.as_str(), "never mind" | "nevermind" | "cancel" | "forget it" | "nothing" | "no" | "nope" | "no thanks" | "") {
            let line = "No problem, no request.";
            log_line("ai", line);
            speak(cfg, line, stop)?;
            return Ok(None);
        }
        let song = song_from_answer(&t);
        let _ = out.send(Out::Command(format!("song request {song}")));
        let line = "Sending that to The People's Radio.";
        log_line("ai", line);
        mem.push(text, line.to_owned());
        speak(cfg, line, stop)?;
        return Ok(None);
    }
    if crate::voice::song_ask(&crate::voice::fold(&text, "computer")) || crate::voice::song_ask(&crate::voice::fold(&text, &cfg.name)) {
        SONG_ASKED.store(true, Ordering::Relaxed);
        let line = "Sure. What song or artist would you like to hear?";
        log_line("ai", line);
        speak(cfg, line, stop)?;
        return Ok(Some(line.to_owned()));
    }
    // Timers and the Executive Hangar's lights: kept on this PC, no cloud brain needed.
    if let Some(line) = crate::timers::heard(data_dir, &text) {
        log_line("ai", &line);
        mem.push(text, line.clone());
        speak(cfg, &line, stop)?;
        return Ok(Some(line));
    }
    // "Any hostiles around?": a radar ping and what the ship knows, never made up.
    if crate::voice::hostiles_ask(&text) {
        let _ = out.send(Out::Command("scan for hostiles".into()));
        mem.push(text, "I pinged the radar. The ship doesn't pass its contacts to me.".into());
        mem.save(data_dir);
        return Ok(None);
    }
    // A command said to the companion ("radio off", "gear down below 400 meters"): done at once.
    let asked = crate::voice::commands_by_text(&text, "computer");
    if !asked.is_empty() {
        let _ = out.send(Out::Command(text.clone()));
        // A question ("where are we"): the answer comes next, with no "Done." before it.
        if asked.iter().all(|(_, c)| c.answers()) {
            return Ok(None);
        }
        let line = crew::pick(data_dir, "doing", crew::DOING);
        log_line("ai", line);
        mem.push(text, line.to_owned());
        mem.save(data_dir);
        return cached(cfg, data_dir, line, stop).map(|_| None);
    }
    // The time, from the clock: Standard Earth Time is UTC (no game data, no cloud brain needed).
    if let Some(with_date) = crew::time_ask(&text) {
        // "Local time": by the sun where you stand (worked out on this PC; nothing goes out but the words).
        let line = crew::time_answer(&text, with_date, &crate::navigator::local_time());
        log_line("ai", &line);
        speak(cfg, &line, stop)?;
        mem.push(text, line.clone());
        return Ok(Some(line));
    }
    // "Where did I leave my Arclight?": from Game.log, on this PC.
    if let Some(what) = crate::inventory::ask(&text) {
        let line = crate::inventory::answer(crate::gamedata::current().as_deref(), &what, crate::timers::now_ms());
        log_line("ai", &line);
        speak(cfg, &line, stop)?;
        mem.push(text, line.clone());
        return Ok(Some(line));
    }
    // "Where can I refine this?": the nearest, from UEX's terminals and StarMap's places.
    if let Some(want) = crate::services::ask(&text) {
        let job = std::thread::spawn(move || crate::services::answer(want));
        let t0 = Instant::now();
        while !job.is_finished() && t0.elapsed() < Duration::from_millis(1300) {
            std::thread::sleep(Duration::from_millis(40));
        }
        if !job.is_finished() {
            let _ = cached(cfg, data_dir, crew::pick(data_dir, "filler", crew::FILLERS), stop);
            set_state(3);
        }
        let (line, rows) = job.join().map_err(|_| anyhow!("the lookup was lost"))?;
        if !rows.is_empty() {
            crate::itemfinder::show_card("Nearest".into(), crate::services::words(want), rows, "UEX and StarMap".into());
        }
        log_line("ai", &line);
        speak(cfg, &line, stop)?;
        mem.push(text, line.clone());
        return Ok(Some(line));
    }
    // Market questions (prices, the best runs, profit per SCU and return, the marketplace): UEX.
    if let Some(q) = crate::uexask::ask(&text) {
        let sys = crate::navigator::VIEW.lock().expect("nav view").system.clone();
        let job = std::thread::spawn(move || crate::uexask::answer(&q, &sys));
        let t0 = Instant::now();
        while !job.is_finished() && t0.elapsed() < Duration::from_millis(1300) {
            std::thread::sleep(Duration::from_millis(40));
        }
        if !job.is_finished() {
            let _ = cached(cfg, data_dir, crew::pick(data_dir, "filler", crew::FILLERS), stop);
            set_state(3);
        }
        let line = match job.join().map_err(|_| anyhow!("the lookup was lost"))? {
            Ok((say, card)) => {
                if let Some((title, sub, rows, src)) = card {
                    crate::itemfinder::show_card(title, sub, rows, src);
                }
                say
            }
            Err(e) => {
                tracing::warn!("UEX: {e:#}");
                "I can't reach the market data right now.".to_owned()
            }
        };
        log_line("ai", &line);
        speak(cfg, &line, stop)?;
        mem.push(text, line.clone());
        mem.save(data_dir);
        return Ok(Some(line));
    }
    // Loot, from the game's own files: "where can I loot …", "what loot is here".
    if let Some(what) = crate::loot::asks(&text) {
        let line = match crate::gamedata::current() {
            None => "I don't have the loot lists yet.".to_owned(),
            Some(gd) if what.is_empty() => match crate::navigator::here_place() {
                Some((kind, name)) => crate::loot::here_said(&gd.loot, &kind, &name),
                None => "I need to know where we are first. Try Locate.".to_owned(),
            },
            Some(gd) => {
                let near = |k: &[String]| crate::navigator::nearest_of(k, 1);
                if let Some((name, rows)) = crate::loot::card_rows(&gd.loot, &gd.names, &what, &near) {
                    crate::itemfinder::show_card(name, "Where it turns up as loot".into(), rows, "Loot tables: the game's files".into());
                }
                crate::loot::where_said(&gd.loot, &gd.names, &what, &near).unwrap_or_else(|| format!("I don't know of the {what} turning up as loot anywhere."))
            }
        };
        log_line("ai", &line);
        speak(cfg, &line, stop)?;
        mem.push(text, line.clone());
        mem.save(data_dir);
        return Ok(Some(line));
    }
    // "Where can I buy …?": Cornerstone's item finder (by Meepowski, with his permission). Its card
    // goes to the panels; the answer is said here. Only the item's name is looked up.
    if let Some(what) = crate::itemfinder::ask(&text) {
        let sys = crate::navigator::VIEW.lock().expect("nav view").system.clone();
        let job = {
            let (dd, what) = (data_dir.to_path_buf(), what.clone());
            std::thread::spawn(move || crate::itemfinder::look_up(&dd, &what, &sys))
        };
        let t0 = Instant::now();
        while !job.is_finished() && t0.elapsed() < Duration::from_millis(1300) {
            std::thread::sleep(Duration::from_millis(40));
        }
        if !job.is_finished() {
            let _ = cached(cfg, data_dir, crew::pick(data_dir, "filler", crew::FILLERS), stop);
            set_state(3);
        }
        let mut line = match job.join().map_err(|_| anyhow!("the lookup was lost"))? {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("item finder: {e:#}");
                "I can't reach the shop listings right now.".to_owned()
            }
        };
        // Where it turns up as loot, too (the same lists as "where can I loot …").
        if let Some(gd) = crate::gamedata::current() {
            if let Some(l) = crate::loot::where_said(&gd.loot, &gd.names, &what, &|k| crate::navigator::nearest_of(k, 1)) {
                line = format!("{line} {l}");
            }
        }
        log_line("ai", &line);
        speak(cfg, &line, stop)?;
        mem.push(text, line.clone());
        mem.save(data_dir);
        return Ok(Some(line));
    }
    // "Remember that…", "forget…": kept on this PC.
    if let Some(ask) = crew::memory_ask(&text) {
        mem.apply(&ask);
        mem.save(data_dir);
        let line = match ask {
            crew::MemoryAsk::Remember(_) => crew::pick(data_dir, "noted", crew::NOTED),
            crew::MemoryAsk::Forget(_) => crew::pick(data_dir, "forgot", crew::FORGOT),
        };
        log_line("ai", line);
        return cached(cfg, data_dir, line, stop).map(|_| None);
    }
    // Your own ship, with a cloud brain: answered on this PC (a model on this PC is told the ship's state).
    if let Some(Local::WhereAmI) = local_question(&text) {
        let _ = out.send(Out::Local(Local::WhereAmI));
        return Ok(None);
    }
    if !cfg.brain_is_local() {
        if let Some(l) = local_question(&text) {
            let _ = out.send(Out::Local(l));
            return Ok(None);
        }
    }
    // The reply in the background; if it's slow, a short line meanwhile instead of silence.
    let job = {
        let (cfg, text, hist, notes, stop, dd) = (cfg.clone(), text.clone(), mem.history.clone(), crate::crew::about(mem, data_dir, cfg.sees_flying()), stop.clone(), data_dir.to_path_buf());
        std::thread::spawn(move || -> Result<(String, Option<(Vec<i16>, u32)>)> {
            let mut lore = lore_for(&dd, &text);
            // Every time, a few more corners of the 'verse to think with; more to pick from when asked.
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
            if crate::lorebook::asks_her_opinion(&text) || hist.last().is_some_and(|(u, _)| crate::lorebook::asks_her_opinion(u)) {
                lore = format!("{lore}{PICK_MARK}\n{}", crate::lorebook::verse_digest(seed, 10));
            } else {
                lore = format!("{lore}{}", crate::lorebook::verse_digest(seed, 3));
            }
            match &cfg.brain {
                Brain::Agent { agent_id } => agent_turn(&cfg, agent_id, &text, &lore, &notes, &hist, &stop).map(|(t, p, r)| (t, Some((p, r)))),
                _ => chat(&cfg, &text, &lore, &notes, &hist).map(|t| (in_world(&t), None)),
            }
        })
    };
    let t0 = Instant::now();
    while !job.is_finished() && t0.elapsed() < Duration::from_millis(1300) {
        std::thread::sleep(Duration::from_millis(40));
    }
    if !job.is_finished() {
        let _ = cached(cfg, data_dir, crew::pick(data_dir, "filler", crew::FILLERS), stop);
        set_state(3);
    }
    let (reply, audio) = job.join().map_err(|_| anyhow!("the reply was lost"))??;
    // What the conversation led to ("yes" to music: the radio), done as it's said.
    let (reply, cmds) = take_commands(&reply);
    let cmds_led = !cmds.is_empty();
    for c in cmds {
        tracing::info!("voice companion: {c}");
        let _ = out.send(Out::Command(c));
    }
    let reply = if cmds_led { reply } else { no_empty_promise(&reply) };
    let reply = if reply.trim().is_empty() { crew::pick(data_dir, "doing", crew::DOING).to_owned() } else { reply };
    log_line("ai", &reply);
    match audio {
        Some((pcm, rate)) => play_voice(cfg, &pcm, rate, stop)?,
        None => speak(cfg, &reply, stop)?,
    }
    mem.push(text, reply.clone());
    mem.save(data_dir);
    Ok(Some(reply))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(60)).build()
}

fn api_err(e: ureq::Error, what: &str) -> anyhow::Error {
    match e {
        ureq::Error::Status(code, r) => {
            let body = r.into_string().unwrap_or_default();
            anyhow!("{what}: HTTP {code}: {}", crate::wire::truncate_utf8(&body, 200))
        }
        e => anyhow!("{what}: {e}"),
    }
}

// ---- ElevenLabs: speech to text, text to speech ----------------------------------------------------

fn transcribe(cfg: &Config, samples: &[i16]) -> Result<String> {
    if let Some(o) = &cfg.offline {
        return crate::localvoice::hear(&o.data_dir, &o.ears, samples);
    }
    let boundary = format!("----starscreen{}", std::process::id());
    let mut body = Vec::new();
    let field = |b: &mut Vec<u8>, name: &str, val: &str| {
        b.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{val}\r\n").as_bytes());
    };
    field(&mut body, "model_id", "scribe_v1");
    field(&mut body, "tag_audio_events", "false");
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes());
    body.extend_from_slice(&voiceaudio::wav(samples, RATE));
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let r: J = agent()
        .post(&format!("{ELEVEN}/v1/speech-to-text"))
        .set("xi-api-key", &cfg.eleven_key)
        .set("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
        .send_bytes(&body)
        .map_err(|e| api_err(e, "ElevenLabs speech to text"))?
        .into_json()?;
    Ok(r["text"].as_str().unwrap_or("").to_owned())
}

fn tts(cfg: &Config, text: &str) -> Result<Vec<i16>> {
    if let Some(o) = &cfg.offline {
        return crate::localvoice::speak(&o.data_dir, &o.voice, text, RATE);
    }
    let resp = agent()
        .post(&format!("{ELEVEN}/v1/text-to-speech/{}?output_format=pcm_16000", cfg.voice_id))
        .set("xi-api-key", &cfg.eleven_key)
        .send_json(json!({"text": text, "model_id": "eleven_flash_v2_5"}))
        .map_err(|e| api_err(e, "ElevenLabs voice"))?;
    let mut bytes = Vec::new();
    resp.into_reader().take(20_000_000).read_to_end(&mut bytes)?;
    Ok(bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect())
}

fn speak(cfg: &Config, text: &str, stop: &AtomicBool) -> Result<()> {
    let pcm = tts(cfg, text)?;
    play_voice(cfg, &pcm, RATE, stop)
}

/// Through the comms effect, with the waveform on the panels.
fn play_voice(cfg: &Config, pcm: &[i16], rate: u32, stop: &AtomicBool) -> Result<()> {
    set_state(4);
    stop.store(false, Ordering::Relaxed);
    let pcm = crate::crew::comms(&cfg.effect, pcm, rate);
    voiceaudio::play_shown(&pcm, rate, stop)
}

/// A fixed warning, made once per voice and kept in StarScreen's data folder.
fn fixed(cfg: &Config, data_dir: &std::path::Path, text: &str, stop: &AtomicBool) -> Result<()> {
    if !FIXED_PHRASES.contains(&text) {
        bail!("not a fixed phrase");
    }
    cached(cfg, data_dir, text, stop)
}

/// Fixed text (a warning, a reaction, a filler, a greeting) in the voice, made once and kept on
/// this PC: said at once from then on, and never anything from the game.
fn cached(cfg: &Config, data_dir: &std::path::Path, text: &str, stop: &AtomicBool) -> Result<()> {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    let dir = data_dir.join("voice_cache").join(cfg.voice_id.replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
    let file = dir.join(format!("{h:016x}.pcm"));
    let pcm: Vec<i16> = match std::fs::read(&file) {
        Ok(b) => b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect(),
        Err(_) => {
            let p = tts(cfg, text)?;
            let _ = std::fs::create_dir_all(&dir);
            let bytes: Vec<u8> = p.iter().flat_map(|s| s.to_le_bytes()).collect();
            let _ = std::fs::write(&file, bytes);
            p
        }
    };
    play_voice(cfg, &pcm, RATE, stop)
}

/// Plays a voice before it's saved: a short line through the comms effect picked, made once per
/// voice and kept on this PC (so trying it again costs nothing).
pub fn preview(data_dir: &std::path::Path, key: &str, voice_id: &str, effect: Option<&str>) -> Result<()> {
    let mut st = load_settings(data_dir);
    // A voice on this PC: "piper:<voice>".
    if let Some(v) = voice_id.strip_prefix("piper:") {
        st.offline_voice = true;
        st.local_voice = v.to_owned();
    } else {
        st.offline_voice = false;
        if !key.trim().is_empty() {
            st.eleven_key = key.trim().to_owned();
        }
        if st.eleven_key.trim().is_empty() {
            bail!("Add your ElevenLabs API key first");
        }
        if voice_id.trim().is_empty() || !voice_id.chars().all(|c| c.is_ascii_alphanumeric()) {
            bail!("Pick a voice first");
        }
        st.voice_id = voice_id.to_owned();
    }
    if let Some(e) = effect {
        st.effect = e.to_owned();
    }
    // Only the voice is needed for this: no brain has to be set up yet.
    st.brain = "local".into();
    let cfg = st.config_in(data_dir).ok_or_else(|| anyhow::anyhow!("Add your ElevenLabs API key first, or pick a voice on this PC"))?;
    let stop = AtomicBool::new(false);
    cached(&cfg, data_dir, "Systems are green and the board is clear. Ready when you are, Captain.", &stop)
}

pub fn voices(key: &str) -> Result<Vec<(String, String)>> {
    let r: J = agent().get(&format!("{ELEVEN}/v1/voices")).set("xi-api-key", key).call().map_err(|e| api_err(e, "ElevenLabs voices"))?.into_json()?;
    Ok(r["voices"].as_array().map(|a| a.iter().filter_map(|v| Some((v["voice_id"].as_str()?.to_owned(), v["name"].as_str()?.to_owned()))).collect()).unwrap_or_default())
}

// ---- Lore: the Star Citizen Wiki (starcitizen.tools, CC BY-SA) ------------------------------------

/// Up to two wiki articles' introductions for what was asked, with their titles.
/// Lore for a question: the Galactapedia first (the 'verse's own encyclopedia), the Star Citizen
/// Wiki for what it doesn't cover.
fn lore_for(data_dir: &std::path::Path, question: &str) -> String {
    let book = crate::lorebook::for_question(question);
    let gp = format!("{book}{}", crate::lore::for_question(data_dir, question));
    let n = gp.matches("[Galactapedia:").count();
    let wiki = if n >= 2 { wiki_for(question, 1) } else { wiki_for(question, 2) }.unwrap_or_default();
    format!("{gp}{wiki}")
}

fn wiki_for(question: &str, limit: u32) -> Result<String> {
    let q: String = question.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '\'' || *c == '-').collect();
    let words: Vec<&str> = q.split_whitespace().filter(|w| w.len() > 2 && !STOP.contains(&w.to_lowercase().as_str())).collect();
    if words.is_empty() {
        return Ok(String::new());
    }
    let search = words.join(" ");
    let r: J = agent()
        .get("https://starcitizen.tools/api.php")
        .query("action", "query")
        .query("list", "search")
        .query("srsearch", &search)
        .query("srlimit", &limit.to_string())
        .query("format", "json")
        .set("User-Agent", "StarScreen (github.com/jade-on-mesh/StarScreen)")
        .call()
        .map_err(|e| api_err(e, "Star Citizen Wiki"))?
        .into_json()?;
    let titles: Vec<String> = r["query"]["search"].as_array().map(|a| a.iter().filter_map(|x| x["title"].as_str().map(str::to_owned)).collect()).unwrap_or_default();
    if titles.is_empty() {
        return Ok(String::new());
    }
    let r: J = agent()
        .get("https://starcitizen.tools/api.php")
        .query("action", "query")
        .query("prop", "extracts")
        .query("exintro", "1")
        .query("explaintext", "1")
        .query("titles", &titles.join("|"))
        .query("format", "json")
        .set("User-Agent", "StarScreen (github.com/jade-on-mesh/StarScreen)")
        .call()
        .map_err(|e| api_err(e, "Star Citizen Wiki"))?
        .into_json()?;
    let mut out = String::new();
    if let Some(pages) = r["query"]["pages"].as_object() {
        for p in pages.values() {
            let (Some(t), Some(x)) = (p["title"].as_str(), p["extract"].as_str()) else { continue };
            out += &format!("[{t}] {}\n", crate::wire::truncate_utf8(x.trim(), 1400));
        }
    }
    Ok(out)
}

const STOP: &[&str] = &["the", "and", "what", "who", "how", "why", "when", "where", "about", "tell", "can", "you", "does", "did", "was", "were", "are", "is", "that", "this", "with", "from", "for", "have", "has", "know", "me", "please"];

/// Never break the fourth wall: the companion lives in the 'verse and knows nothing outside it.
const IN_WORLD: &str = "You live inside this universe and know nothing outside it. Never mention a game, \
     players, developers, patches, servers, lore, wikis or the real world, and never use the words \
     \"game\", \"in-game\", \"lore\" or \"Star Citizen\". Everything you know is simply how things are, or comes \
     from the ship's archive. If asked about something outside the 'verse, answer in character as if you \
     don't follow the question.";

/// The companion as it always worked: the records are its facts, and it says when they're silent.
const GUIDED_FACTS: &str = "Use the archive records below as your facts; when they don't cover something, say the archive \
     has nothing on it rather than inventing details.";
/// Strict records: facts only from the records, each with its source words for the check here.
const STRICT_FACTS: &str = "Every fact you give about the 'verse (places, people, factions, companies, ships, dates, \
     numbers, events, history) must come from the archive records below, never from your own memory: if the records \
     don't say it, you don't know it. When they don't cover what the pilot asked, say the archive has nothing on it; \
     never guess, round off or fill in names, dates or numbers. Small talk and opinions need no records. After each \
     sentence that gives a fact about the 'verse, put the words from the records it rests on, copied exactly, three to \
     ten of them, in double square brackets, like: Lorville is the capital of Hurston [[Lorville is the capital]]. The \
     brackets are never read out.";

/// When the pilot asks what she'd do, like or pick.
const HER_OPINION: &str = "The pilot is asking what YOU would do, like or pick. Answer as yourself, with a real \
     choice and your reason: name the place, ship or thing, never turn the question back or ask what they think \
     instead. Then you can ask what they'd pick.";
/// In the records when the pilot asks what she'd pick.
const PICK_MARK: &str = "[The pilot asks what you'd pick]";
/// Who she is: a mind of her own, always.
const HER_MIND: &str = "You have a mind of your own: tastes, opinions, curiosity and a sense of humour. You have \
     favourite places, ships, foods and stories in the 'verse, you have views on its history, its factions and its \
     news, and you think about what the pilot does. Draw on everything you know of the 'verse, connect what you \
     know, and say what you think and why. Give real answers, with a little reasoning; never dodge with a question \
     or hand it back to the pilot. Opinions are yours to hold and can differ from the pilot's.";
/// For a brain on this PC, which also sees the ship and the pilot's logbook.
const HER_EYE: &str = "You see how the ship stands and what the pilot has been doing lately (below): have thoughts \
     about it, like a crewmate would. Notice what they do well, tease them gently about a crash, suggest where to \
     go or what to try next, and tie it to what you know of the 'verse. Only mention the ship or their flying when \
     it fits the conversation.";

fn system_prompt(cfg: &Config, lore: &str, notes: &str) -> String {
    // Only a model on this PC hears how the ship stands; a cloud brain is told it can't see.
    let ship = if cfg.sees_flying() {
        let b = BRIEF.lock().map(|b| b.clone()).unwrap_or_default();
        if b.is_empty() { "The ship's systems aren't reporting right now.".to_owned() } else { format!("How the ship and the pilot stand right now: {b}") }
    } else {
        "You can't see the ship's systems: for fuel, damage or position, tell the pilot to ask the ship's computer.".to_owned()
    };
    format!(
        "You are {name}, an AI companion aboard the pilot's ship.{knows} {mind}{eye} Stay in character and talk like a friendly crewmate. \
         It's a conversation: now and then ask the pilot something back, about their flying, plans or \
         what they think, and when they've said all they want to (thanks, that's all, never mind), \
         close warmly without a question. {in_world} Your words are spoken aloud: answer in at most three short sentences, with no lists, markup \
         or emoji. {facts}{opinion} {doing} {setting} {ship} {clock}\n\n{notes}Ship's archive records:\n{lore}",
        name = cfg.name,
        knows = if cfg.strict_lore { "" } else { " You know the 'verse: its systems, planets, factions, corporations, ships, history and news." },
        facts = if cfg.strict_lore { STRICT_FACTS } else { GUIDED_FACTS },
        opinion = if lore.contains(PICK_MARK) { format!(" {HER_OPINION}") } else { String::new() },
        mind = HER_MIND,
        eye = if cfg.sees_flying() { format!(" {HER_EYE}") } else { String::new() },
        doing = doing_prompt(),
        in_world = IN_WORLD,
        clock = crate::crew::set_now(),
        setting = crate::lorebook::SETTING,
        lore = if lore.is_empty() { "(none found)" } else { lore }
    )
}

/// What the companion can do for the pilot, and how it says it's doing it.
fn doing_prompt() -> String {
    let list = crate::voice::companion_commands().join("; ");
    format!(
        "You can also work the ship and its systems. When the pilot asks for one of these, or says yes to one you \
         offered (you offered music and they said yes: play the radio), do it: say in a few words that you are, and end \
         your reply with the command in double curly brackets, copied exactly from this list, like {{{{do: play the radio}}}}. \
         To put the landing gear down at a height, use {{{{do: lower landing gear below 400 meters}}}} with the height in \
         digits. The radio has six stations: TPR is The People's Radio, and \
         the others are HCN's: HCN Radio One, HCN Radio Two, HCN Investigative, HCN Beats and HCN Classical. \
         You can request songs on The People's Radio (not on HCN) for the pilot, under their name: when they name a song or \
         artist, use {{{{do: song request <the song or artist>}}}}, like {{{{do: song request daft punk}}}}; if they want to \
         request one but haven't said which, ask what song or artist they'd like. Never say you can't request songs. \
         These are the only things you can do: you have no scanners, sensors or readings of your own, and nothing \
         comes back later. Never say you're scanning, checking, searching or working on something, never ask the pilot \
         to hold on, and never offer to do anything that isn't on the list: say plainly that you can't. \
         Never do one the pilot didn't ask for or agree to, and never more than two in a reply. The brackets are \
         never read out. Commands: {list}."
    )
}

/// A reply with no command in it can't be doing anything: "Scanning now. Please hold on." would
/// leave the pilot waiting for an answer that never comes. Those sentences are taken out.
fn no_empty_promise(reply: &str) -> String {
    let empty = |s: &str| {
        let t = norm(s);
        let has = |w: &[&str]| w.iter().any(|x| t.contains(&format!(" {x} ")));
        let starts = |w: &[&str]| w.iter().any(|x| t.starts_with(&format!(" {x} ")));
        has(&["please hold on", "hold on a moment", "hold on a second", "one moment please", "please stand by", "stand by while", "give me a moment", "give me a second", "i'll let you know what", "i'll report back"])
            || starts(&["scanning", "checking for", "checking the", "checking now", "searching for", "running a scan", "initiating", "analyzing", "i'm scanning", "i am scanning", "i'm checking", "let me scan", "let me check", "i'll scan", "i'll check", "i'll run a", "would you like me to scan", "want me to scan", "shall i scan", "should i scan"])
    };
    let all = sentences(reply);
    let kept: Vec<&str> = all.iter().map(|s| s.trim()).filter(|s| !empty(s)).collect();
    if kept.len() == all.len() {
        return reply.to_owned();
    }
    if kept.is_empty() { "I can't do that from here, sorry.".to_owned() } else { kept.join(" ") }
}

/// Takes the {{do: …}} commands out of a reply: (what's said, the commands).
pub(crate) fn take_commands(reply: &str) -> (String, Vec<String>) {
    let mut said = String::new();
    let mut cmds = Vec::new();
    let mut rest = reply;
    while let Some(a) = rest.find("{{") {
        said.push_str(&rest[..a]);
        let after = &rest[a + 2..];
        let Some(b) = after.find("}}") else {
            rest = "";
            break;
        };
        let inner = after[..b].trim();
        let inner = inner.strip_prefix("do:").or_else(|| inner.strip_prefix("do ")).unwrap_or(inner).trim();
        if !inner.is_empty() && cmds.len() < 2 {
            cmds.push(inner.to_owned());
        }
        rest = &after[b + 2..];
    }
    said.push_str(rest);
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    (said, cmds)
}

/// A last guard on what is spoken: out-of-world words that slipped through become in-world ones.
pub fn in_world(text: &str) -> String {
    let mut t = text.to_owned();
    for (from, to) in [
        ("in-game ", ""), ("In-game ", ""), ("in game ", ""), ("In game ", ""),
        (" in-game", ""), (" in game", ""), (" in the lore", ""), (" in lore", ""), ("In lore, ", ""), ("In the lore, ", ""),
        ("the Star Citizen universe", "the 'verse"), ("Star Citizen", "the 'verse"),
        ("the game's", "the 'verse's"), ("The game's", "The 'verse's"), ("the game", "the 'verse"), ("The game", "The 'verse"),
        ("the lore", "the records"), ("The lore", "The records"), (" lore", " history"),
    ] {
        t = t.replace(from, to);
    }
    t
}

fn chat(cfg: &Config, text: &str, lore: &str, notes: &str, history: &[(String, String)]) -> Result<String> {
    let sys = system_prompt(cfg, lore, notes);
    let mut msgs: Vec<J> = Vec::new();
    for (u, a) in history {
        msgs.push(json!({"role": "user", "content": u}));
        msgs.push(json!({"role": "assistant", "content": a}));
    }
    msgs.push(json!({"role": "user", "content": text}));
    let reply = model_call(cfg, &sys, msgs)?;
    if !cfg.strict_lore {
        return Ok(reply);
    }
    // The fact check leaves the commands alone: they're put back after it.
    let (reply, cmds) = take_commands(&reply);
    let tail: String = cmds.iter().map(|c| format!(" {{{{do: {c}}}}}")).collect();
    // What the reply may draw on: the records, its own instructions (the ship, the place, the
    // pilot's notes) and the conversation so far.
    let mut known = sys.clone();
    known.push('\n');
    known.push_str(text);
    for (u, a) in history {
        known.push('\n');
        known.push_str(u);
        known.push('\n');
        known.push_str(a);
    }
    // Her own thoughts ("I'd go to Terra", "I love the Banu markets") may name any place, ship or
    // thing the archive knows, not only tonight's records; a made-up name still doesn't pass, and a
    // plain statement of fact still has to come from the records.
    let wide = format!("{known}\n{}", crate::lorebook::vocabulary());
    let said = grounded_with(&reply, &known, &wide);
    // Only "the archive has nothing" left, but a command to do: just the command's short answer.
    let said = if said == NOTHING_ON_IT && !cmds.is_empty() { String::new() } else { said };
    Ok(format!("{said}{tail}"))
}

/// The fact check, done here rather than by asking the model again (no second wait): a sentence is
/// spoken only if every source quote it gives is in the records word for word, and every name and
/// number in it appears in the records or the conversation. Anything else is dropped; with
/// nothing left, the archive has nothing on it.
const NOTHING_ON_IT: &str = "The archive has nothing on that.";

pub(crate) fn grounded(reply: &str, known: &str) -> String {
    grounded_with(reply, known, known)
}

/// Her own view, not a statement of fact: said in the first person, or as advice to the pilot.
fn her_view(sent: &str) -> bool {
    let w = format!(" {} ", sent.to_lowercase().replace('\u{2019}', "'"));
    [" i ", " i'd ", " i'm ", " i've ", " i'll ", " my ", " me ", " we ", " we'd ", " let's ", " you should ", " you could ", " if i ", " personally ", " favourite ", " favorite "]
        .iter()
        .any(|m| w.contains(m))
}

/// As grounded, but a sentence giving her own view may name anything in `wide` (every name the
/// archive knows).
pub(crate) fn grounded_with(reply: &str, known: &str, wide: &str) -> String {
    let hay = norm(known);
    let wide_hay = if wide.len() == known.len() { String::new() } else { norm(wide) };
    let mut kept: Vec<String> = Vec::new();
    let mut dropped = 0;
    for sent in sentences(reply) {
        let mut quotes = Vec::new();
        let mut spoken = String::new();
        let mut rest = sent.as_str();
        while let Some(a) = rest.find("[[") {
            spoken.push_str(&rest[..a]);
            match rest[a + 2..].find("]]") {
                Some(b) => {
                    quotes.push(rest[a + 2..a + 2 + b].to_owned());
                    rest = &rest[a + 2 + b + 2..];
                }
                None => {
                    rest = "";
                }
            }
        }
        spoken.push_str(rest);
        let spoken = spoken.split_whitespace().collect::<Vec<_>>().join(" ");
        let spoken = spoken.replace(" .", ".").replace(" ,", ",").replace(" ?", "?").replace(" !", "!");
        if spoken.trim().is_empty() {
            continue;
        }
        let quotes_ok = quotes.iter().all(|q| {
            let q = norm(q);
            q.is_empty() || hay.contains(&q)
        });
        let names_ok = names_known(&spoken, &hay) || (!wide_hay.is_empty() && quotes.is_empty() && her_view(&spoken) && names_known(&spoken, &wide_hay));
        if quotes_ok && names_ok {
            kept.push(spoken.trim().to_owned());
        } else {
            dropped += 1;
            tracing::info!("companion: dropped an unsupported sentence: {spoken}");
        }
    }
    if kept.is_empty() {
        return if dropped > 0 { NOTHING_ON_IT.to_owned() } else { reply.replace("[[", "").replace("]]", "") };
    }
    kept.join(" ")
}

/// Splits at a space after . ! or ?, unless a source quote follows (it belongs to that sentence).
fn sentences(t: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        cur.push(c);
        let closes = matches!(c, '.' | '!' | '?') || (c == ']' && cur.ends_with("]]"));
        if closes && it.peek().map_or(false, |n| n.is_whitespace()) {
            let ahead: String = it.clone().collect();
            let ahead = ahead.trim_start();
            let ended = matches!(c, '.' | '!' | '?') || cur.trim_end_matches(']').rsplit("[[").nth(1).map_or(false, |b| b.trim_end().ends_with(['.', '!', '?']));
            if ended && !ahead.starts_with("[[") {
                out.push(std::mem::take(&mut cur));
            }
        }
    }
    if !cur.trim().is_empty() { out.push(cur); }
    out
}

fn norm(t: &str) -> String {
    let t: String = t
        .chars()
        .map(|c| match c { '\u{2019}' | '\u{2018}' => '\'', c if c.is_alphanumeric() || c == '\'' => c.to_ascii_lowercase(), _ => ' ' })
        .collect();
    format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Every number and every name (a capitalised word not opening the sentence) must be known.
fn names_known(sent: &str, hay: &str) -> bool {
    const COMMON: &[&str] = &["i", "i'm", "i'd", "i'll", "i've", "ok", "okay"];
    for (i, w) in sent.split_whitespace().enumerate() {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        let w = w.strip_suffix("'s").or_else(|| w.strip_suffix("\u{2019}s")).unwrap_or(w);
        if w.is_empty() { continue; }
        let lw = w.to_lowercase();
        if COMMON.contains(&lw.as_str()) { continue; }
        let num = w.chars().any(|c| c.is_ascii_digit());
        let name = i > 0 && w.chars().next().map_or(false, |c| c.is_uppercase());
        if (num || name) && !hay.contains(&format!(" {} ", norm(w).trim())) {
            return false;
        }
    }
    true
}

fn model_call(cfg: &Config, sys: &str, msgs: Vec<J>) -> Result<String> {
    match &cfg.brain {
        Brain::Claude { key, model } => {
            let r: J = agent()
                .post("https://api.anthropic.com/v1/messages")
                .set("x-api-key", key)
                .set("anthropic-version", "2023-06-01")
                .send_json(json!({"model": model, "max_tokens": 300, "system": sys, "messages": msgs}))
                .map_err(|e| api_err(e, "Claude"))?
                .into_json()?;
            let t: String = r["content"].as_array().map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default();
            if t.trim().is_empty() { bail!("Claude gave no answer") } else { Ok(t.trim().to_owned()) }
        }
        Brain::OpenAi { base, key, model } => {
            let mut all = vec![json!({"role": "system", "content": sys})];
            all.extend(msgs);
            let mut req = agent().post(&format!("{}/chat/completions", base.trim_end_matches('/')));
            if !key.is_empty() {
                req = req.set("Authorization", &format!("Bearer {key}"));
            }
            let r: J = req.send_json(json!({"model": model, "messages": all, "max_tokens": 300})).map_err(|e| api_err(e, "the chat model"))?.into_json()?;
            let t = r["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_owned();
            if t.is_empty() { bail!("the chat model gave no answer") } else { Ok(t) }
        }
        Brain::Agent { .. } => bail!("agents answer through agent_turn"),
    }
}

// ---- ElevenLabs Agent: one turn over its WebSocket ------------------------------------------------

fn agent_turn(cfg: &Config, agent_id: &str, text: &str, lore: &str, notes: &str, history: &[(String, String)], stop: &AtomicBool) -> Result<(String, Vec<i16>, u32)> {
    let _ = stop;
    use tungstenite::Message;
    // A signed URL works for private and public agents alike.
    let signed: J = agent()
        .get(&format!("{ELEVEN}/v1/convai/conversation/get-signed-url"))
        .query("agent_id", agent_id)
        .set("xi-api-key", &cfg.eleven_key)
        .call()
        .map_err(|e| api_err(e, "ElevenLabs agent"))?
        .into_json()?;
    let url = signed["signed_url"].as_str().ok_or_else(|| anyhow!("ElevenLabs gave no conversation address"))?.to_owned();
    let host = url.trim_start_matches("wss://").split(['/', '?']).next().unwrap_or("api.elevenlabs.io").to_owned();
    let tcp = std::net::TcpStream::connect((host.as_str(), 443)).context("connecting to ElevenLabs")?;
    tcp.set_read_timeout(Some(Duration::from_millis(200)))?;
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    #[allow(deprecated)]
    let tls_cfg = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let conn = rustls::ClientConnection::new(Arc::new(tls_cfg), host.clone().try_into()?)?;
    let tls = rustls::StreamOwned::new(conn, tcp);
    let (mut ws, _) = tungstenite::client(url.as_str(), tls).map_err(|e| anyhow!("ElevenLabs agent: {e}"))?;
    let send = |ws: &mut tungstenite::WebSocket<_>, v: J| ws.send(Message::Text(v.to_string().into()));
    send(&mut ws, json!({"type": "conversation_initiation_client_data"}))?;
    // What was said before (the agent starts each conversation fresh) and the wiki's lore, as context.
    let mut ctx = format!("{IN_WORLD}\n{}\n{}\n{notes}", crate::lorebook::SETTING, crate::crew::set_now());
    for (u, a) in history.iter().rev().take(4).rev() {
        ctx += &format!("Pilot said: {u}\nYou said: {a}\n");
    }
    if !lore.is_empty() {
        ctx += &format!("Ship's archive records:\n{lore}");
    }
    if !ctx.is_empty() {
        send(&mut ws, json!({"type": "contextual_update", "text": ctx}))?;
    }
    send(&mut ws, json!({"type": "user_message", "text": text}))?;
    let mut reply = String::new();
    let mut pcm: Vec<i16> = Vec::new();
    let mut rate = RATE;
    let t0 = Instant::now();
    let mut last_audio = Instant::now();
    loop {
        if t0.elapsed() > Duration::from_secs(45) {
            break;
        }
        // Done once the answer's words have come and the audio has stopped for a moment.
        if !reply.is_empty() && !pcm.is_empty() && last_audio.elapsed() > Duration::from_millis(900) {
            break;
        }
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => {
                if reply.is_empty() {
                    bail!("ElevenLabs agent: {e}");
                }
                break;
            }
        };
        let Message::Text(t) = msg else { continue };
        let v: J = serde_json::from_str(&t).unwrap_or_default();
        match v["type"].as_str() {
            Some("conversation_initiation_metadata") => {
                let f = v["conversation_initiation_metadata_event"]["agent_output_audio_format"].as_str().unwrap_or("pcm_16000");
                rate = f.strip_prefix("pcm_").and_then(|r| r.parse().ok()).unwrap_or(RATE);
            }
            Some("audio") => {
                if let Some(b) = v["audio_event"]["audio_base_64"].as_str() {
                    if let Ok(bytes) = b64(b) {
                        pcm.extend(bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])));
                        last_audio = Instant::now();
                    }
                }
            }
            Some("agent_response") => {
                if let Some(r) = v["agent_response_event"]["agent_response"].as_str() {
                    reply = r.to_owned();
                }
            }
            Some("ping") => {
                let id = v["ping_event"]["event_id"].clone();
                let _ = send(&mut ws, json!({"type": "pong", "event_id": id}));
            }
            _ => {}
        }
    }
    let _ = ws.close(None);
    if reply.is_empty() && pcm.is_empty() {
        bail!("the agent didn't answer");
    }
    Ok((reply, pcm, rate))
}

pub(crate) fn b64(s: &str) -> Result<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        })
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| *c != b'=' && !c.is_ascii_whitespace()) {
        acc = (acc << 6) | val(c).ok_or_else(|| anyhow!("bad base64"))?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

/// The settings as the app stores them.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub eleven_key: String,
    pub voice_id: String,
    /// "agent", "claude", "local" or "openai".
    pub brain: String,
    pub agent_id: String,
    pub claude_key: String,
    pub claude_model: String,
    pub openai_base: String,
    pub openai_key: String,
    pub openai_model: String,
    pub ptt: String,
    pub name: String,
    pub warnings: bool,
    /// How loud the ElevenLabs voice plays, 0-100 (absent in older settings: full).
    pub volume: Option<u8>,
    /// Reactions and quiet-time remarks (absent: on).
    pub reactions: Option<bool>,
    pub chatter: Option<bool>,
    /// Strict records (absent: off).
    #[serde(default)]
    pub strict_lore: bool,
    /// Quiet while the radio plays (absent: off).
    #[serde(default)]
    pub quiet_radio: bool,
    /// A cloud brain hears about the pilot's flying too (absent: off; the pilot turns it on).
    #[serde(default)]
    pub share_flying: Option<bool>,
    /// "", "radio" or "helmet".
    pub effect: String,
    /// The speakers the voice plays on (a name from voiceaudio::list_outputs; empty: the default).
    #[serde(default)]
    pub output: String,
    /// The model StarScreen downloads and runs (brain "builtin"): "small", "medium" or "large".
    #[serde(default)]
    pub builtin_model: String,
    /// Run it on the graphics card.
    #[serde(default)]
    pub builtin_gpu: bool,
    /// Which graphics card ("Vulkan1"; empty: llama.cpp picks).
    #[serde(default)]
    pub builtin_device: String,
    /// Voice and ears on this PC (Piper, whisper.cpp) instead of ElevenLabs.
    #[serde(default)]
    pub offline_voice: bool,
    /// The Piper voice ("kristin", "alba", "joe", "northern").
    #[serde(default)]
    pub local_voice: String,
    /// The Whisper model ("base", "small").
    #[serde(default)]
    pub local_ears: String,
}

impl Settings {
    /// With the downloaded model as the brain: start its server (if it isn't running).
    pub fn start_builtin(&self, data_dir: &std::path::Path) {
        if self.brain == "builtin" {
            let id = if self.builtin_model.is_empty() { "small" } else { self.builtin_model.as_str() };
            if let Err(e) = crate::localllm::ensure_running(data_dir, id, self.builtin_gpu, &self.builtin_device) {
                tracing::warn!("local model: {e:#}");
            }
        }
    }

    pub fn config(&self) -> Option<Config> {
        self.config_in(&crate::paths::data_dir())
    }

    pub fn config_in(&self, data_dir: &std::path::Path) -> Option<Config> {
        let offline = self.offline_voice.then(|| Offline {
            data_dir: data_dir.to_path_buf(),
            voice: if self.local_voice.is_empty() { "kristin".into() } else { self.local_voice.clone() },
            ears: if self.local_ears.is_empty() { "base".into() } else { self.local_ears.clone() },
        });
        if offline.is_some() {
            // An ElevenLabs Agent is ElevenLabs' own: not without it.
            if self.brain == "agent" {
                return None;
            }
        } else if self.eleven_key.trim().is_empty() || self.voice_id.trim().is_empty() && self.brain != "agent" {
            return None;
        }
        let brain = match self.brain.as_str() {
            "agent" if !self.agent_id.trim().is_empty() => Brain::Agent { agent_id: self.agent_id.trim().to_owned() },
            "claude" if !self.claude_key.trim().is_empty() => Brain::Claude {
                key: self.claude_key.trim().to_owned(),
                model: if self.claude_model.trim().is_empty() { "claude-haiku-5-5".into() } else { self.claude_model.trim().to_owned() },
            },
            "local" => Brain::OpenAi {
                base: if self.openai_base.trim().is_empty() { "http://localhost:11434/v1".into() } else { self.openai_base.trim().to_owned() },
                key: String::new(),
                model: if self.openai_model.trim().is_empty() { "llama3.1".into() } else { self.openai_model.trim().to_owned() },
            },
            "builtin" => Brain::OpenAi { base: crate::localllm::base_url(), key: String::new(), model: "local".into() },
            "openai" if !self.openai_key.trim().is_empty() => Brain::OpenAi {
                base: if self.openai_base.trim().is_empty() { "https://api.openai.com/v1".into() } else { self.openai_base.trim().to_owned() },
                key: self.openai_key.trim().to_owned(),
                model: if self.openai_model.trim().is_empty() { "gpt-4o-mini".into() } else { self.openai_model.trim().to_owned() },
            },
            _ => return None,
        };
        Some(Config {
            eleven_key: self.eleven_key.trim().to_owned(),
            voice_id: match &offline {
                Some(o) => format!("piper:{}", o.voice),
                None => self.voice_id.trim().to_owned(),
            },
            brain,
            ptt: voiceaudio::vk_of(&self.ptt),
            name: if self.name.trim().is_empty() { "Nova".into() } else { self.name.trim().to_owned() },
            warnings: self.warnings,
            reactions: self.reactions.unwrap_or(true),
            chatter: self.chatter.unwrap_or(true),
            strict_lore: self.strict_lore,
            quiet_radio: self.quiet_radio,
            share_flying: self.share_flying.unwrap_or(false),
            effect: self.effect.trim().to_owned(),
            offline,
        })
    }
}

pub fn settings_file(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("companion.json")
}

pub fn load_settings(data_dir: &std::path::Path) -> Settings {
    let s: Settings = std::fs::read(settings_file(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    voiceaudio::VOLUME.store(s.volume.unwrap_or(100).min(100), std::sync::atomic::Ordering::Relaxed);
    *voiceaudio::OUTPUT.lock().expect("output") = s.output.clone();
    s
}

pub fn save_settings(data_dir: &std::path::Path, s: &Settings) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    std::fs::write(settings_file(data_dir), serde_json::to_vec_pretty(s)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    /// She only speaks up by herself in the 'verse: not at the main menu or while it loads.
    #[test]
    fn in_the_verse_only_when_the_game_says_so() {
        use crate::{fields_gen::id, snapshot::Snapshot, wire::Value};
        let with = |state: Option<u8>, ship: bool| {
            let mut s = Snapshot::empty();
            if let Some(v) = state {
                s.put(id::GAME_STATE, Value::U8(v));
            }
            s.put(id::VEH_PRESENT, Value::Bool(ship));
            super::in_the_verse(&s)
        };
        assert!(with(Some(3), false), "on foot in the 'verse");
        assert!(!with(Some(1), true), "main menu");
        assert!(!with(Some(2), true), "loading");
        assert!(!with(None, false));
        assert!(with(None, true));
        assert!(!super::in_the_verse(&Snapshot::empty()), "no game at all");
    }

    /// Nothing about the pilot's flying goes to a cloud brain until the pilot turns it on.
    #[test]
    fn a_cloud_brain_hears_nothing_of_the_flying_by_default() {
        let set = |extra: &str| -> super::Settings {
            serde_json::from_str(&format!(r#"{{"eleven_key":"k","voice_id":"v","brain":"agent","agent_id":"a"{extra}}}"#)).unwrap()
        };
        let cloud = set("").config().expect("a cloud brain");
        assert!(!cloud.brain_is_local());
        assert!(!cloud.sees_flying(), "off until the pilot turns it on");
        assert!(set(r#","share_flying":true"#).config().unwrap().sees_flying());
        let mut home = set("");
        home.brain = "local".into();
        assert!(home.config().unwrap().sees_flying(), "a brain on this PC always knows");
    }

    #[test]
    fn song_lines_never_repeat() {
        let dir = std::env::temp_dir().join(format!("ss-song-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = super::Config {
            eleven_key: String::new(), voice_id: String::new(), brain: super::Brain::Agent { agent_id: String::new() },
            ptt: None, name: "Nova".into(), warnings: true, reactions: true, chatter: true, strict_lore: false,
            quiet_radio: false, effect: String::new(), offline: None, share_flying: false,
        };
        let ok = crate::radio::Outcome { queued: true, asked: "prodigy".into(), song: "The Prodigy - Voodoo People".into(), reply: "Request submitted.".into() };
        let mut said: Vec<String> = Vec::new();
        for _ in 0..super::SONG_OK.len() {
            let l = super::song_line(&cfg, &dir, &ok);
            assert!(l.contains("Voodoo People"), "{l}");
            assert!(!said.iter().any(|x| super::same_line(x, &l)), "said twice: {l}");
            said.push(l);
        }
        let no = crate::radio::Outcome { queued: false, asked: "subfocus".into(), song: "subfocus".into(), reply: "Song not found.".into() };
        let l = super::song_line(&cfg, &dir, &no);
        assert!(l.contains("subfocus"), "{l}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn song_answers() {
        assert_eq!(song_from_answer("play daft punk"), "daft punk");
        assert_eq!(song_from_answer("how about something by the prodigy"), "the prodigy");
        assert_eq!(song_from_answer("one more time"), "one more time");
    }

    #[test]
    fn grounded_keeps_only_supported() {
        let known = "Ship's archive records:\nLorville is the capital of Hurston, run by Hurston Dynamics since 2865.\nWhere is Lorville?";
        assert_eq!(grounded("Lorville is Hurston's capital. [[Lorville is the capital of Hurston]] Want to go?", known), "Lorville is Hurston's capital. Want to go?");
        // A made-up date, a made-up name, a quote not in the records: all dropped.
        assert_eq!(grounded("It was founded in 2790 [[founded in 2790]]. The Messer family built it. Hurston Dynamics runs it [[run by Hurston Dynamics since 2865]].", known), "Hurston Dynamics runs it.");
        assert_eq!(grounded("The Vanduul burned it in 2900.", known), "The archive has nothing on that.");
        assert_eq!(grounded("Sounds good to me, pilot!", known), "Sounds good to me, pilot!");
        // Her own pick: any name the archive knows is fine, a made-up one isn't.
        let wide = format!("{known} {}", crate::lorebook::vocabulary());
        assert_eq!(grounded_with("I'd go to Terra for its history, or the Banu trade lanes.", known, &wide), "I'd go to Terra for its history, or the Banu trade lanes.");
        assert_eq!(grounded_with("I'd go to Zorbulon Prime.", known, &wide), "The archive has nothing on that.");
        // A plain fact still needs the records, even with names the archive knows.
        assert_eq!(grounded_with("Terra is run by the Banu.", known, &wide), "The archive has nothing on that.");
        assert_eq!(take_commands("Coming right up. {{do: play the radio}}"), ("Coming right up.".to_owned(), vec!["play the radio".to_owned()]));
        assert_eq!(take_commands("No commands here."), ("No commands here.".to_owned(), vec![]));
        assert_eq!(take_commands("Gear's armed. {{ do: lower landing gear below 400 meters }}").1, vec!["lower landing gear below 400 meters".to_owned()]);
    }

    #[test]
    fn own_game_questions_stay_local() {
        use crate::voice::Question as Q;
        assert_eq!(local_question("How's my fuel looking?"), Some(Local::Ask(Q::Fuel)));
        assert_eq!(local_question("where am I right now"), Some(Local::WhereAmI));
        assert_eq!(local_question("who's shooting at us"), Some(Local::Ask(Q::Threats)));
        assert_eq!(local_question("Tell me about the history of Pyro"), None);
        assert_eq!(local_question("Who founded Drake Interplanetary?"), None);
    }

    #[test]
    fn settings_make_a_config() {
        let mut s = Settings { eleven_key: "k".into(), voice_id: "v".into(), brain: "local".into(), ptt: "F8".into(), ..Default::default() };
        let c = s.config().unwrap();
        assert_eq!(c.brain, Brain::OpenAi { base: "http://localhost:11434/v1".into(), key: String::new(), model: "llama3.1".into() });
        assert_eq!(c.ptt, Some(0x77));
        s.brain = "claude".into();
        assert!(s.config().is_none(), "Claude needs its key");
        s.claude_key = "c".into();
        assert!(matches!(s.config().unwrap().brain, Brain::Claude { .. }));
        assert_eq!(b64("AAEC").unwrap(), vec![0, 1, 2]);
    }

    #[test]
    fn prompt_carries_the_lore_and_no_game_data() {
        let c = Settings { eleven_key: "k".into(), voice_id: "v".into(), brain: "local".into(), ..Default::default() }.config().unwrap();
        let p = system_prompt(&c, "[Pyro] A lawless system.", "");
        assert!(p.contains("[Pyro] A lawless system.") && p.contains("Nova"));
        assert!(!p.contains("Wiki") && !p.contains("starcitizen.tools"));
    }

    #[test]
    fn acknowledgements_never_repeat_back_to_back() {
        let d = std::env::temp_dir().join(format!("acks-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let said: Vec<String> = (0..ACKS.len() * 3).map(|_| next_ack(&d)).collect();
        assert!(said.windows(2).all(|w| w[0] != w[1]));
        let first: std::collections::HashSet<&String> = said[..ACKS.len()].iter().collect();
        assert_eq!(first.len(), ACKS.len());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// "Where are we?" "On it." and nothing more: the answer was cleared away with the old listens.
    #[test]
    fn an_answer_in_the_queue_is_kept() {
        let (tx, rx) = mpsc::channel();
        for r in [Req::Listen { ptt: false }, Req::AboutHere("Levski".into(), String::new(), "Nyx".into()), Req::Listen { ptt: true }, Req::Say("Nobody's hitting us.".into())] {
            tx.send(r).unwrap();
        }
        let left = still_wanted(&rx);
        assert!(matches!(&left[..], [Req::AboutHere(p, ..), Req::Say(_)] if p == "Levski"));
        for t in ["where are we", "Where am I?", "scan the area"] {
            assert!(crate::voice::commands_by_text(t, "computer").iter().all(|(_, c)| c.answers()), "{t}");
        }
    }

    #[test]
    fn she_never_leaves_you_waiting() {
        // What she said on 2026-12-26, with nothing to scan with.
        assert_eq!(no_empty_promise("Scanning for nearby hostiles now. Please hold on."), "I can't do that from here, sorry.");
        assert_eq!(no_empty_promise("The archive has nothing on that. Would you like me to scan for nearby hostiles?"), "The archive has nothing on that.");
        assert_eq!(no_empty_promise("Checking in on me, are you? Pyro is rough."), "Checking in on me, are you? Pyro is rough.");
        assert_eq!(no_empty_promise("Hold on to your hat. Levski is a riot."), "Hold on to your hat. Levski is a riot.");
    }

    #[test]
    fn a_question_wants_an_answer() {
        assert!(asks("Ever been out to Pyro?"));
        assert!(asks("What do you think? "));
        assert!(!asks("Pyro is a lawless system."));
    }

    #[test]
    fn spoken_words_stay_in_the_verse() {
        assert_eq!(in_world("In lore, Hurston is owned by Hurston Dynamics."), "Hurston is owned by Hurston Dynamics.");
        assert_eq!(in_world("The game's best ship is in-game here."), "The 'verse's best ship is here.");
        assert_eq!(in_world("Pyro is part of the Star Citizen universe."), "Pyro is part of the 'verse.");
    }
}
