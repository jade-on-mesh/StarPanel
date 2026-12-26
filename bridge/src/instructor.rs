//! Flight instructor: drills graded from telemetry, scored out of 100, with your best and recent
//! scores kept in instructor.json on this PC. Each graded attempt comes up as a card on the panels.
//!
//! - Landing: how fast you came down at touchdown (the most), whether the gear was down by 60 m,
//!   and how long the approach took from 300 m. (The game says nothing of where the pad is, so
//!   lining up with it can't be graded.)
//! - Quantum alignment: how quickly you went from aligning to travelling.
//! - Evasion: in a fight that lasts, how few hits you took a minute and how much hull you kept.
//!   A death scores 0.

use std::sync::atomic::Ordering::Relaxed;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const KEEP: usize = 20;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Attempt {
    pub at: u64,
    pub score: u32,
    pub ship: String,
    /// What it was graded on: ("Sink rate at touchdown", "1.2 m/s", part score 0..1).
    pub parts: Vec<(String, String, f32)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Drill {
    pub best: Option<u32>,
    pub recent: Vec<Attempt>,
    /// Attempts graded, by year ("2026"): `recent` keeps only the last few.
    #[serde(default)]
    pub by_year: std::collections::BTreeMap<String, u32>,
}

impl Drill {
    /// Attempts graded in `year`, counting the recent ones for files from before `by_year`.
    pub fn year_count(&self, year: i32) -> u32 {
        let recent = self.recent.iter().filter(|a| crate::career::year_of(a.at as i64 * 1000) == year).count() as u32;
        self.by_year.get(&year.to_string()).copied().unwrap_or(0).max(recent)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Book {
    /// The switch in the app (Logbook): off until you turn it on.
    #[serde(default)]
    pub on: bool,
    pub landing: Drill,
    pub quantum: Drill,
    pub evasion: Drill,
}

pub const DRILLS: &[(&str, &str)] = &[("landing", "Landings"), ("quantum", "Quantum alignment"), ("evasion", "Evasion under fire")];

impl Book {
    fn drill(&mut self, k: &str) -> &mut Drill {
        match k {
            "landing" => &mut self.landing,
            "quantum" => &mut self.quantum,
            _ => &mut self.evasion,
        }
    }
    pub fn get(&self, k: &str) -> &Drill {
        match k {
            "landing" => &self.landing,
            "quantum" => &self.quantum,
            _ => &self.evasion,
        }
    }
}

pub fn file_in(data_dir: &Path) -> PathBuf {
    data_dir.join("instructor.json")
}

pub fn load(data_dir: &Path) -> Book {
    std::fs::read(file_in(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// 1 at `good` or better, 0 at `bad` or worse, straight between.
fn scale(v: f32, good: f32, bad: f32) -> f32 {
    ((bad - v) / (bad - good)).clamp(0.0, 1.0)
}

/// A landing's score: sink rate 60, gear 25, approach time 15.
pub fn score_landing(sink: f32, gear_alt: Option<f32>, approach_s: f32) -> (u32, Vec<(String, String, f32)>) {
    let s_sink = scale(sink, 1.0, 5.0);
    let (s_gear, gear_txt) = match gear_alt {
        Some(a) if a >= 60.0 => (1.0, "down in time".to_owned()),
        Some(a) => (0.4, format!("late, at {a:.0} m")),
        None => (0.0, "up at touchdown".to_owned()),
    };
    let s_time = scale(approach_s, 40.0, 120.0);
    let score = (s_sink * 60.0 + s_gear * 25.0 + s_time * 15.0).round() as u32;
    (score, vec![("Sink rate at touchdown".into(), format!("{sink:.1} m/s"), s_sink), ("Gear".into(), gear_txt, s_gear), ("Approach from 300 m".into(), format!("{approach_s:.0} s"), s_time)])
}

/// Aligning to travelling: full marks at 4 s or less, none at 25 s.
pub fn score_quantum(secs: f32) -> (u32, Vec<(String, String, f32)>) {
    let s = scale(secs, 4.0, 25.0);
    ((s * 100.0).round() as u32, vec![("Aligned and away in".into(), format!("{secs:.1} s"), s)])
}

/// A fight: hits a minute (60) and hull kept (40); a death is 0.
pub fn score_evasion(hits_per_min: f32, hull_lost: f32, died: bool) -> (u32, Vec<(String, String, f32)>) {
    if died {
        return (0, vec![("Outcome".into(), "shot down".into(), 0.0)]);
    }
    let s_hits = scale(hits_per_min, 2.0, 30.0);
    let s_hull = scale(hull_lost * 100.0, 0.0, 60.0);
    let score = (s_hits * 60.0 + s_hull * 40.0).round() as u32;
    (score, vec![("Hits taken".into(), format!("{hits_per_min:.0} a minute"), s_hits), ("Hull lost".into(), format!("{:.0}%", hull_lost * 100.0), s_hull)])
}

/// Whether drills are graded now. The app sets it; `tick` keeps it in instructor.json.
pub static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub struct Instructor {
    file: PathBuf,
    book: Book,
    // Landing
    recent: VecDeque<(Instant, f32, f32)>,
    was_landed: Option<bool>,
    approach_from: Option<Instant>,
    gear_alt: Option<f32>,
    // Quantum
    aligning_from: Option<Instant>,
    // Evasion: (when, hull then, hits then, deaths then)
    fight: Option<(Instant, f32, i32, i32)>,
}

fn f(s: &Snapshot, i: u16) -> Option<f32> {
    match s.get(i) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn b(s: &Snapshot, i: u16) -> Option<bool> {
    match s.get(i) {
        Value::Bool(v) => Some(*v),
        _ => None,
    }
}
fn n(s: &Snapshot, i: u16) -> i32 {
    match s.get(i) {
        Value::I32(v) => *v,
        Value::U8(v) => *v as i32,
        _ => 0,
    }
}
fn text(s: &Snapshot, i: u16) -> String {
    match s.get(i) {
        Value::Str(v) => v.clone(),
        _ => String::new(),
    }
}

impl Instructor {
    pub fn new(data_dir: &Path) -> Instructor {
        let book = load(data_dir);
        ON.store(book.on, Relaxed);
        Instructor { file: file_in(data_dir), book, recent: VecDeque::new(), was_landed: None, approach_from: None, gear_alt: None, aligning_from: None, fight: None }
    }

    fn save(&self) {
        if let Ok(t) = serde_json::to_string_pretty(&self.book) {
            let _ = std::fs::write(&self.file, t);
        }
    }

    fn keep(&mut self, drill: &str, name: &str, ship: String, (score, parts): (u32, Vec<(String, String, f32)>)) {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let d = self.book.drill(drill);
        let best = d.best.map_or(score, |b| b.max(score));
        let new_best = d.best.is_some_and(|b| score > b);
        d.best = Some(best);
        d.recent.insert(0, Attempt { at, score, ship, parts: parts.clone() });
        d.recent.truncate(KEEP);
        let year = crate::career::year_of(at as i64 * 1000).to_string();
        if !d.by_year.contains_key(&year) {
            // Start from the attempts this year that are already kept.
            let had = d.recent.iter().skip(1).filter(|a| crate::career::year_of(a.at as i64 * 1000).to_string() == year).count() as u32;
            d.by_year.insert(year.clone(), had);
        }
        *d.by_year.entry(year).or_default() += 1;
        self.save();
        tracing::info!("instructor: {name} {score}");
        let sub = if new_best { format!("Score {score} · a new best") } else { format!("Score {score} · best {best}") };
        let rows = parts.iter().map(|(k, v, _)| format!("{k}|{v}")).collect();
        crate::itemfinder::show_card(format!("{name} drill"), sub, rows, "Flight instructor, from telemetry".into());
    }

    pub fn tick(&mut self, live: &Snapshot, now: Instant) {
        let on = ON.load(Relaxed);
        if on != self.book.on {
            self.book.on = on;
            self.save();
        }
        if !on {
            // Nothing half-flown is left to be graded when it's turned on again.
            self.recent.clear();
            self.was_landed = None;
            self.approach_from = None;
            self.gear_alt = None;
            self.aligning_from = None;
            self.fight = None;
            return;
        }
        let in_ship = b(live, id::VEH_PRESENT) == Some(true);
        let ship = text(live, id::VEH_NAME);
        // ---- Landing
        if in_ship && matches!(live.get(id::LOCOMOTION), Value::U8(3)) {
            let alt = f(live, id::RADAR_ALT);
            let vsi = f(live, id::VSI);
            let landed = b(live, id::LANDED);
            let gear = matches!(live.get(id::GEAR), Value::U8(2 | 3));
            if let (Some(v), Some(a)) = (vsi, alt) {
                self.recent.push_back((now, v, a));
            }
            while self.recent.front().is_some_and(|(t, _, _)| now.duration_since(*t) > Duration::from_millis(1500)) {
                self.recent.pop_front();
            }
            if landed == Some(false) {
                if let (Some(a), Some(v)) = (alt, vsi) {
                    if a < 300.0 && v < -0.3 && self.approach_from.is_none() {
                        self.approach_from = Some(now);
                        self.gear_alt = gear.then_some(a.max(300.0));
                    }
                    if a > 400.0 {
                        self.approach_from = None;
                        self.gear_alt = None;
                    }
                    if gear && self.gear_alt.is_none() && self.approach_from.is_some() {
                        self.gear_alt = Some(a);
                    }
                }
            }
            if let Some(l) = landed {
                if self.was_landed == Some(false) && l {
                    if let Some(t0) = self.approach_from.take() {
                        let sink = self.recent.iter().filter(|(_, _, a)| *a < 15.0).map(|(_, v, _)| -*v).fold(0.0f32, f32::max);
                        let gear_alt = if gear { self.gear_alt.or(Some(0.0)) } else { None };
                        let secs = now.duration_since(t0).as_secs_f32();
                        self.keep("landing", "Landing", ship.clone(), score_landing(sink, gear_alt, secs));
                    }
                    self.gear_alt = None;
                    self.recent.clear();
                }
                self.was_landed = Some(l);
            }
        } else {
            self.was_landed = None;
            self.approach_from = None;
        }
        // ---- Quantum alignment
        let qt = n(live, id::QT_STATE);
        match (qt, self.aligning_from) {
            (3, None) => self.aligning_from = Some(now),
            (4, Some(t0)) => {
                self.aligning_from = None;
                let secs = now.duration_since(t0).as_secs_f32();
                if secs < 120.0 {
                    self.keep("quantum", "Quantum alignment", ship.clone(), score_quantum(secs));
                }
            }
            (3, Some(_)) => {}
            (_, Some(_)) => self.aligning_from = None,
            _ => {}
        }
        // ---- Evasion: a fight is on while the threat board times one.
        let fighting = f(live, id::THR_FIGHT_S).is_some();
        let hull = f(live, id::HULL).unwrap_or(1.0);
        let hits = n(live, id::THR_HITS);
        let deaths = n(live, id::DEATHS);
        match (&self.fight, fighting && in_ship) {
            (None, true) => self.fight = Some((now, hull, 0, deaths)),
            (Some((t0, h0, _, d0)), false) => {
                let (t0, h0, d0) = (*t0, *h0, *d0);
                let last_hits = self.fight.map_or(0, |x| x.2);
                self.fight = None;
                let mins = now.duration_since(t0).as_secs_f32() / 60.0;
                if mins >= 20.0 / 60.0 {
                    let died = deaths > d0;
                    self.keep("evasion", "Evasion", ship, score_evasion(last_hits as f32 / mins, (h0 - hull).max(0.0), died));
                }
            }
            (Some(_), true) => {
                if let Some(x) = self.fight.as_mut() {
                    x.2 = x.2.max(hits);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores() {
        assert_eq!(score_landing(1.0, Some(120.0), 30.0).0, 100);
        assert_eq!(score_landing(5.0, None, 200.0).0, 0);
        let (s, _) = score_landing(1.2, Some(80.0), 48.0);
        assert!((90..=100).contains(&s), "{s}");
        assert_eq!(score_quantum(3.0).0, 100);
        assert_eq!(score_quantum(30.0).0, 0);
        assert_eq!(score_evasion(1.0, 0.0, false).0, 100);
        assert_eq!(score_evasion(10.0, 0.1, true).0, 0);
    }

    #[test]
    fn a_quantum_drill_is_kept() {
        let dir = std::env::temp_dir().join(format!("ss-instr-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::remove_file(file_in(&dir));
        let mut ins = Instructor::new(&dir);
        let t = Instant::now();
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        // It starts turned off: nothing is graded, and nothing begun while off counts later.
        s.put(id::QT_STATE, Value::U8(3));
        ins.tick(&s, t);
        ON.store(true, Relaxed);
        s.put(id::QT_STATE, Value::U8(4));
        ins.tick(&s, t);
        assert!(load(&dir).quantum.recent.is_empty() && load(&dir).on, "the switch is kept");
        s.put(id::QT_STATE, Value::U8(3));
        ins.tick(&s, t);
        s.put(id::QT_STATE, Value::U8(4));
        ins.tick(&s, t + Duration::from_secs(5));
        let book = load(&dir);
        assert_eq!(book.quantum.recent.len(), 1);
        assert!(book.quantum.best.unwrap() > 90);
        ON.store(false, Relaxed);
        ins.tick(&s, t);
        assert!(!load(&dir).on && load(&dir).quantum.recent.len() == 1, "off, with the scores kept");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
