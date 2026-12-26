//! Timers: your own ("set a timer for ten minutes for the refinery") and the Executive Hangar's.
//!
//! The hangar at PYAM-EXHANG-0-1 runs on a fixed cycle everyone sees at the same moment: its five
//! lights turn green one by one, 24 minutes apart (closed); then go out one by one, 12 minutes
//! apart (open); then stay dark five minutes and start over. The game doesn't send where it is in
//! that cycle, and a patch or restart moves it, so you set it once by the lights you see and
//! StarScreen counts from there.
//!
//! Kept in timers.json in StarScreen's folder, so they survive a restart.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const MIN: i64 = 60_000;
const CHARGE: i64 = 120 * MIN;
const OPEN: i64 = 60 * MIN;
/// The whole cycle as players have timed it: 185 minutes and 0.7 seconds.
const CYCLE: i64 = 185 * MIN + 699;
/// Most timers at once.
const MOST: usize = 12;
const LONGEST_S: i64 = 24 * 3600;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Timer {
    pub id: u32,
    pub name: String,
    pub end_ms: i64,
    pub secs: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Book {
    pub timers: Vec<Timer>,
    /// When a cycle began (all five lights red), Unix ms.
    pub exec: Option<i64>,
    /// Say when the hangar opens.
    pub exec_tell: bool,
}

struct State {
    file: PathBuf,
    book: Book,
    exec_was: u8,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<T>(dir: &Path, f: impl FnOnce(&mut State) -> T) -> T {
    let mut g = STATE.lock().expect("timers");
    let file = dir.join("timers.json");
    if g.as_ref().is_none_or(|s| s.file != file) {
        let book = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        *g = Some(State { file, book, exec_was: 0 });
    }
    f(g.as_mut().expect("just set"))
}

impl State {
    fn save(&self) {
        let _ = std::fs::write(&self.file, serde_json::to_vec_pretty(&self.book).unwrap_or_default());
    }
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exec {
    /// 1 charging (closed), 2 open, 3 dark.
    pub state: u8,
    pub green: u8,
    /// Until this phase ends, and until the next light changes.
    pub left_s: i64,
    pub light_s: i64,
    /// Until it opens (0 while it's open).
    pub opens_s: i64,
}

/// The hangar at `now`, for a cycle that began at `start`.
pub fn exec_at(start: i64, now: i64) -> Exec {
    let t = (now - start).rem_euclid(CYCLE);
    let s = |ms: i64| (ms + 999) / 1000;
    if t < CHARGE {
        let light = 24 * MIN;
        Exec { state: 1, green: (t / light) as u8, left_s: s(CHARGE - t), light_s: s(light - t % light), opens_s: s(CHARGE - t) }
    } else if t < CHARGE + OPEN {
        let (u, light) = (t - CHARGE, 12 * MIN);
        Exec { state: 2, green: 5 - (u / light) as u8, left_s: s(OPEN - u), light_s: s(light - u % light), opens_s: 0 }
    } else {
        Exec { state: 3, green: 0, left_s: s(CYCLE - t), light_s: s(CYCLE - t), opens_s: s(CYCLE - t + CHARGE) }
    }
}

/// The next three times it opens and closes, by the clock of `tz`: "19:15-20:15|Sun 01:25-02:25".
fn next_openings<Z: chrono::TimeZone>(start: i64, now: i64, tz: &Z) -> String
where
    Z::Offset: std::fmt::Display,
{
    let at = |ms: i64| tz.timestamp_millis_opt(ms).single();
    let today = at(now).map(|t| t.date_naive());
    let first = start + (now - start).div_euclid(CYCLE) * CYCLE + CHARGE;
    (0..4)
        .map(|k| first + k * CYCLE)
        .filter(|o| *o > now)
        .take(3)
        .filter_map(|o| {
            let (a, b) = (at(o)?, at(o + OPEN)?);
            let day = if Some(a.date_naive()) == today { String::new() } else { a.format("%a ").to_string() };
            Some(format!("{day}{}-{}", a.format("%H:%M"), b.format("%H:%M")))
        })
        .collect::<Vec<_>>()
        .join("|")
}

/// What a panel asked for (PANEL command 18).
pub fn from_panel(dir: &Path, op: u8, arg: i16) {
    let n = i64::from(arg);
    match op {
        1 => set_exec(dir, exec_start("red", 0, now_ms())),
        2 => set_exec(dir, exec_start("green", n, now_ms())),
        3 => set_exec(dir, exec_start("out", n, now_ms())),
        4 => set_exec(dir, None),
        5 => {
            add(dir, "", n * 60);
        }
        6 => {
            let id = with(dir, |st| usize::try_from(n).ok().and_then(|k| st.book.timers.get(k)).map(|t| t.id));
            if let Some(id) = id {
                cancel(dir, id);
            }
        }
        _ => {}
    }
}

/// When the cycle began, from what just happened at the lights: "red" (all five turned red),
/// "green" (the nth has just turned green), "out" (n have gone out, the nth just now).
pub fn exec_start(what: &str, n: i64, now: i64) -> Option<i64> {
    let n = n.clamp(1, 5);
    match what {
        "red" => Some(now),
        "green" => Some(now - n * 24 * MIN),
        "out" => Some(now - CHARGE - n * 12 * MIN),
        _ => None,
    }
}

/// "1:02:03", "4:05".
pub fn clock(s: i64) -> String {
    let s = s.max(0);
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// "one hour and 5 minutes", for speaking.
pub fn spoken_time(s: i64) -> String {
    let s = s.max(0);
    let part = |n: i64, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
    let (h, m, sec) = (s / 3600, s / 60 % 60, s % 60);
    match (h, m) {
        (0, 0) => part(sec, "second"),
        (0, m) if m < 5 && sec > 0 => format!("{} and {}", part(m, "minute"), part(sec, "second")),
        (0, m) => part(m, "minute"),
        (h, 0) => part(h, "hour"),
        (h, m) => format!("{} and {}", part(h, "hour"), part(m, "minute")),
    }
}

pub fn add(dir: &Path, name: &str, secs: i64) -> Option<Timer> {
    if !(1..=LONGEST_S).contains(&secs) {
        return None;
    }
    with(dir, |st| {
        if st.book.timers.len() >= MOST {
            return None;
        }
        let id = st.book.timers.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
        let t = Timer { id, name: if name.is_empty() { "Timer".into() } else { name }, end_ms: now_ms() + secs * 1000, secs };
        st.book.timers.push(t.clone());
        st.book.timers.sort_by_key(|t| t.end_ms);
        st.save();
        Some(t)
    })
}

/// Ends one timer (0: all of them). How many went.
pub fn cancel(dir: &Path, id: u32) -> usize {
    with(dir, |st| {
        let n = st.book.timers.len();
        st.book.timers.retain(|t| id != 0 && t.id != id);
        st.save();
        n - st.book.timers.len()
    })
}

pub fn set_exec(dir: &Path, start: Option<i64>) {
    with(dir, |st| {
        st.book.exec = start;
        if start.is_some() {
            st.book.exec_tell = true;
        }
        st.exec_was = start.map_or(0, |s| exec_at(s, now_ms()).state);
        st.save();
    });
}

pub fn set_tell(dir: &Path, on: bool) {
    with(dir, |st| {
        st.book.exec_tell = on;
        st.save();
    });
}

/// For the app.
pub fn status(dir: &Path) -> J {
    with(dir, |st| {
        let now = now_ms();
        let e = st.book.exec.map(|s| exec_at(s, now));
        json!({
            "ok": true,
            "timers": st.book.timers.iter().map(|t| json!({"id": t.id, "name": t.name, "secs": t.secs, "left": ((t.end_ms - now).max(0) + 999) / 1000})).collect::<Vec<_>>(),
            "exec": e.map(|e| json!({"state": e.state, "green": e.green, "left": e.left_s, "light": e.light_s, "opens": e.opens_s})),
            "tell": st.book.exec_tell,
        })
    })
}

/// Something to show and say: a timer ran out, or the hangar opened.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub title: String,
    pub sub: String,
    pub say: String,
}

/// Every tick: the panels' lines, and what rang.
pub fn tick(dir: &Path, snap: &mut Snapshot) -> Vec<Ring> {
    tick_at(dir, snap, now_ms())
}

fn tick_at(dir: &Path, snap: &mut Snapshot, now: i64) -> Vec<Ring> {
    with(dir, |st| {
        let mut out = Vec::new();
        let (done, left): (Vec<Timer>, Vec<Timer>) = std::mem::take(&mut st.book.timers).into_iter().partition(|t| t.end_ms <= now);
        st.book.timers = left;
        for t in &done {
            // One that ran out while StarScreen was closed says so, and only for a day.
            let late = (now - t.end_ms) / 1000;
            if late > LONGEST_S {
                continue;
            }
            let ago = if late > 90 { format!("Ended {} ago", spoken_time(late)) } else { format!("{} are up", spoken_time(t.secs)) };
            let say = if t.name == "Timer" { format!("Your {} timer is done.", spoken_time(t.secs)) } else { format!("Timer done: {}.", t.name) };
            out.push(Ring { title: t.name.clone(), sub: ago, say });
        }
        if !done.is_empty() {
            st.save();
        }
        let e = st.book.exec.map(|s| exec_at(s, now));
        let state = e.map_or(0, |e| e.state);
        if state == 2 && st.exec_was == 1 && st.book.exec_tell {
            out.push(Ring { title: "Executive Hangar".into(), sub: "Open for an hour".into(), say: "The Executive Hangar should be open now.".into() });
        }
        st.exec_was = state;
        for (k, f) in [id::TMR_1, id::TMR_2, id::TMR_3].into_iter().enumerate() {
            snap.put(f, st.book.timers.get(k).map_or(Value::Absent, |t| {
                let mut c = clock((t.end_ms - now + 999) / 1000);
                c.insert(0, ' ');
                Value::Str(format!("{}{c}", crate::wire::truncate_utf8(&t.name, 62 - c.len())))
            }));
        }
        snap.put(id::TMR_MORE, Value::U8(st.book.timers.len().saturating_sub(3) as u8));
        snap.put(id::TMR_EXEC_STATE, Value::U8(state));
        snap.put(id::TMR_EXEC_GREEN, e.map_or(Value::Absent, |e| Value::U8(e.green)));
        snap.put(id::TMR_EXEC_LEFT, e.map_or(Value::Absent, |e| Value::I32(if e.state == 2 { e.left_s } else { e.opens_s } as i32)));
        snap.put(id::TMR_EXEC_LIGHT, e.map_or(Value::Absent, |e| Value::I32(e.light_s as i32)));
        snap.put(id::TMR_EXEC_NEXT, st.book.exec.map_or(Value::Absent, |s| Value::Str(next_openings(s, now, &chrono::Local))));
        snap.put(id::TMR_EXEC, e.map_or(Value::Absent, |e| Value::Str(match e.state {
            1 => format!("{} of 5 green, opens in {}", e.green, clock(e.opens_s)),
            2 => format!("open, {} left", clock(e.left_s)),
            _ => format!("dark, opens in {}", clock(e.opens_s)),
        })));
        out
    })
}

// ---------------------------------------------------------------- said aloud

fn number(w: &str) -> Option<f64> {
    if let Ok(n) = w.parse::<f64>() {
        return Some(n);
    }
    const ONES: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    ONES.iter().position(|x| *x == w).map(|i| i as f64).or_else(|| TENS.iter().position(|x| *x == w).map(|i| (i * 10 + 20) as f64)).or_else(|| matches!(w, "a" | "an").then_some(1.0))
}

/// The length in "two hours and thirty minutes", "half an hour", "an hour and a half",
/// "25 min": seconds, and the words that were it.
fn length(words: &[&str]) -> Option<(i64, usize, usize)> {
    let unit = |w: &str| match w {
        "second" | "seconds" | "sec" | "secs" => Some(1.0),
        "minute" | "minutes" | "min" | "mins" => Some(60.0),
        "hour" | "hours" | "hr" | "hrs" => Some(3600.0),
        _ => None,
    };
    let (mut total, mut from, mut to) = (0.0, usize::MAX, 0);
    let mut i = 0;
    while i < words.len() {
        let start = i;
        let (mut n, mut k) = (None, i);
        if words[i] == "half" {
            n = Some(0.5);
            k += 1;
            if words.get(k).is_some_and(|w| matches!(*w, "an" | "a")) {
                k += 1;
            }
        } else if let Some(v) = number(words[i]) {
            n = Some(v);
            k += 1;
            if let Some(v2) = words.get(k).and_then(|w| number(w)).filter(|v2| v >= 20.0 && v % 10.0 == 0.0 && *v2 >= 1.0 && *v2 < 10.0 && words[k] != "a" && words[k] != "an") {
                n = Some(v + v2);
                k += 1;
            }
            if words.get(k) == Some(&"and") && words.get(k + 1) == Some(&"a") && words.get(k + 2) == Some(&"half") {
                n = n.map(|v| v + 0.5);
                k += 3;
            }
        }
        if let (Some(n), Some(u)) = (n, words.get(k).and_then(|w| unit(w))) {
            total += n * u;
            k += 1;
            // "an hour and a half"
            if words.get(k) == Some(&"and") && words.get(k + 1) == Some(&"a") && words.get(k + 2) == Some(&"half") {
                total += 0.5 * u;
                k += 3;
            }
            from = from.min(start);
            to = k;
            i = k;
            if words.get(i) == Some(&"and") {
                i += 1;
            }
        } else {
            if from != usize::MAX {
                break;
            }
            i += 1;
        }
    }
    (total >= 1.0).then_some((total.round() as i64, from, to))
}

/// Whether folded words are for `heard`, without doing anything.
pub fn about(t: &str) -> bool {
    let w: Vec<&str> = t.split_whitespace().collect();
    let has = |l: &[&str]| w.iter().any(|x| l.contains(x));
    let hangar = has(&["executive", "exec"]) && has(&["hangar", "hanger", "hangars", "timer"]) && has(&["when", "is", "open", "opens", "how", "long", "timer", "status", "time"]);
    let timer = has(&["timer", "timers"]) && (length(&w).is_some() || has(&["cancel", "stop", "clear", "delete", "end", "how", "left", "what", "which", "check", "status", "any"]));
    hangar || timer || (t.starts_with("remind me ") && length(&w).is_some())
}

/// Whatever is about timers or the hangar's lights, done, and what to say back.
pub fn heard(dir: &Path, text: &str) -> Option<String> {
    let t = crate::voice::fold(text, "computer").replace('-', " ");
    let w: Vec<&str> = t.split_whitespace().collect();
    let has = |x: &str| w.contains(&x);
    if (has("executive") || has("exec")) && (has("hangar") || has("hanger") || has("hangars") || has("timer")) {
        let asks = ["when", "is", "open", "opens", "how", "long", "timer", "status", "time"].iter().any(|x| has(x));
        return asks.then(|| spoken_exec(dir));
    }
    let timer = has("timer") || has("timers");
    let remind = t.starts_with("remind me in ") || (t.starts_with("remind me to ") && has("in"));
    if !timer && !remind {
        return None;
    }
    if timer && ["cancel", "stop", "clear", "delete", "end"].iter().any(|x| has(x)) {
        let n = cancel_said(dir, &t);
        return Some(match n {
            0 => "There's no timer like that running.".into(),
            1 => "Timer cancelled.".into(),
            n => format!("{n} timers cancelled."),
        });
    }
    if let Some((secs, a, b)) = length(&w) {
        // What it's for: "for the refinery", "called …", "to check the ore".
        let rest: Vec<&str> = w[b..].iter().copied().filter(|x| !matches!(*x, "timer" | "from" | "now")).collect();
        let mut name = rest.join(" ");
        if name.is_empty() && remind {
            let head = w[..a].join(" ");
            name = head.trim_start_matches("remind me to ").trim_end_matches(" in").to_owned();
            if name.starts_with("remind me") {
                name.clear();
            }
        }
        for lead in ["for ", "called ", "named ", "to ", "about ", "that ", "the ", "my "] {
            name = name.strip_prefix(lead).unwrap_or(&name).to_owned();
        }
        let mut c = name.chars();
        let name = c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str());
        return Some(match add(dir, &name, secs) {
            Some(t) if t.name == "Timer" => format!("Timer set for {}.", spoken_time(secs)),
            Some(t) => format!("{} from now: {}.", capital(&spoken_time(secs)), t.name),
            None => "I can run up to twelve timers, each up to a day long.".into(),
        });
    }
    if ["how", "left", "what", "which", "check", "status", "any"].iter().any(|x| has(x)) {
        return Some(with(dir, |st| {
            let now = now_ms();
            let l: Vec<String> = st.book.timers.iter().take(4).map(|t| {
                let left = spoken_time((t.end_ms - now) / 1000);
                if t.name == "Timer" { format!("{left} left") } else { format!("{left} left on {}", t.name) }
            }).collect();
            if l.is_empty() { "No timers are running.".into() } else { format!("{}.", capital(&l.join(", "))) }
        }));
    }
    None
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// "Cancel the refinery timer": that one; "cancel the timer": the next; "cancel all timers": all.
fn cancel_said(dir: &Path, t: &str) -> usize {
    if t.contains("all") || t.contains("timers") {
        return cancel(dir, 0);
    }
    let pick = with(dir, |st| {
        let named = st.book.timers.iter().find(|x| x.name != "Timer" && x.name.to_lowercase().split_whitespace().any(|w| w.len() > 3 && t.split_whitespace().any(|q| q == w))).map(|x| x.id);
        let plain: Vec<&str> = t.split_whitespace().filter(|w| !matches!(*w, "cancel" | "stop" | "clear" | "delete" | "end" | "the" | "my" | "that" | "timer" | "a")).collect();
        named.or_else(|| if plain.is_empty() { st.book.timers.first().map(|x| x.id) } else { None })
    });
    pick.map_or(0, |id| cancel(dir, id))
}

pub fn spoken_exec(dir: &Path) -> String {
    let Some(start) = with(dir, |st| st.book.exec) else {
        return "I don't know yet: set the Executive Hangar timer by its lights in the app, under Navigation, and I'll count from there.".into();
    };
    let e = exec_at(start, now_ms());
    match e.state {
        1 => format!("The Executive Hangar opens in {}: {} of its five lights are green.", spoken_time(e.opens_s), e.green),
        2 => format!("The Executive Hangar should be open for another {}.", spoken_time(e.left_s)),
        _ => format!("The Executive Hangar has just closed. It opens again in {}.", spoken_time(e.opens_s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ss-timers-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    // The state is one per program: these take turns.
    static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn the_hangars_cycle() {
        let at = |m: i64| exec_at(0, m * MIN);
        assert_eq!((at(0).state, at(0).green, at(0).opens_s), (1, 0, 7200));
        assert_eq!((at(25).state, at(25).green, at(25).light_s), (1, 1, 23 * 60));
        assert_eq!((at(120).state, at(120).green, at(120).left_s), (2, 5, 3600));
        assert_eq!((at(133).state, at(133).green), (2, 4));
        assert_eq!((at(181).state, at(181).green), (3, 0));
        assert_eq!(at(186).state, 1);
        // Set by the lights: each gives the state you're looking at.
        for (what, n, state, green) in [("red", 1, 1, 0), ("green", 3, 1, 3), ("green", 5, 2, 5), ("out", 2, 2, 3), ("out", 5, 3, 0)] {
            let now = 1_800_000_000_000;
            let e = exec_at(exec_start(what, n, now).unwrap(), now);
            assert_eq!((e.state, e.green), (state, green), "{what} {n}");
        }
    }

    #[test]
    fn lengths_as_people_say_them() {
        let l = |t: &str| length(&t.split_whitespace().collect::<Vec<_>>()).map(|x| x.0);
        assert_eq!(l("ten minutes"), Some(600));
        assert_eq!(l("twenty five minutes"), Some(1500));
        assert_eq!(l("an hour and a half"), Some(5400));
        assert_eq!(l("two and a half hours"), Some(9000));
        assert_eq!(l("half an hour"), Some(1800));
        assert_eq!(l("1 hour and 15 min"), Some(4500));
        assert_eq!(l("ninety seconds"), Some(90));
        assert_eq!(l("set a timer"), None);
    }

    #[test]
    fn said_and_done() {
        let _t = TURN.lock().unwrap();
        let d = dir("said");
        assert_eq!(heard(&d, "Set a timer for ten minutes.").unwrap(), "Timer set for 10 minutes.");
        assert_eq!(heard(&d, "Computer, set a twenty five minute timer for the refinery").unwrap(), "25 minutes from now: Refinery.");
        assert_eq!(heard(&d, "Remind me to check the ore in an hour").unwrap(), "1 hour from now: Check the ore.");
        assert!(heard(&d, "How long is left on my timers?").unwrap().contains("left on Refinery"));
        assert_eq!(heard(&d, "cancel the refinery timer").unwrap(), "Timer cancelled.");
        assert_eq!(heard(&d, "cancel all timers").unwrap(), "2 timers cancelled.");
        assert_eq!(heard(&d, "lower the landing gear"), None);
        assert_eq!(heard(&d, "gear down in ten minutes"), None);
        assert!(heard(&d, "when does the executive hangar open").unwrap().starts_with("I don't know yet"));
        set_exec(&d, Some(now_ms() - 60 * MIN));
        assert!(heard(&d, "is the exec hangar open").unwrap().starts_with("The Executive Hangar opens in 1 hour"), "{}", spoken_exec(&d));
    }

    #[test]
    fn the_next_openings_by_the_clock() {
        // 2026-12-26 20:00 UTC, a Saturday; the lights turned red an hour before.
        let now = 1_798_315_200_000;
        let t = next_openings(now - 60 * MIN, now, &chrono::Utc);
        assert_eq!(t, "21:00-22:00|Sun 00:05-01:05|Sun 03:10-04:10");
        // While it's open, the next one is a cycle on.
        assert!(next_openings(now - 130 * MIN, now, &chrono::Utc).starts_with("22:55-23:55|"));
    }

    #[test]
    fn they_ring_once() {
        let _t = TURN.lock().unwrap();
        let d = dir("ring");
        add(&d, "Refinery", 60).unwrap();
        let mut s = Snapshot::empty();
        assert!(tick_at(&d, &mut s, now_ms()).is_empty());
        assert!(matches!(s.get(id::TMR_1), Value::Str(x) if x.starts_with("Refinery 1:0") || x.starts_with("Refinery 0:59")));
        let r = tick_at(&d, &mut s, now_ms() + 61_000);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].say, "Timer done: Refinery.");
        assert!(tick_at(&d, &mut s, now_ms() + 62_000).is_empty());
        assert_eq!(s.get(id::TMR_1), &Value::Absent);
        // The hangar opening is said once, as it opens.
        set_exec(&d, Some(now_ms() - 119 * MIN));
        assert!(tick_at(&d, &mut s, now_ms()).is_empty());
        assert_eq!(tick_at(&d, &mut s, now_ms() + 2 * MIN).len(), 1);
        assert!(tick_at(&d, &mut s, now_ms() + 3 * MIN).is_empty());
    }
}
