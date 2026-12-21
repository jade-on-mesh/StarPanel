//! Values the bridge works out itself from what the game sends: where hits come from, recent
//! damage, whole-ship power cuts, the objectives a contract has shown, a combat log, and the place
//! a mission objective names.
//!
//! The SDK doesn't report hits, damage per part or targets, so these are inferences:
//! - a hit's side is the shield face that dropped (front/back/left/right on quadrant shields);
//! - recent damage is the drop in overall hull health;
//! - an EMP is every power group switching off in the same frame.

use std::collections::VecDeque;
use std::time::Instant;

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const POWER: [u16; 9] = [
    id::PWR_PLANTS,
    id::PWR_ENGINES,
    id::PWR_WEAPONS,
    id::PWR_COOLERS,
    id::PWR_LIFE,
    id::PWR_GRAVITY,
    id::PWR_SENSORS,
    id::PWR_SHIELD_GEN,
    id::PWR_SHIELD_EMIT,
];

/// Places a mission objective may name, besides the ones the player has been to. Major landing
/// zones, stations and bodies in Stanton and Pyro.
const KNOWN_PLACES: &[&str] = &[
    "Area18", "Lorville", "New Babbage", "Orison", "Everus Harbor", "Baijini Point", "Seraphim Station", "Port Tressler",
    "Grim HEX", "Hurston", "Crusader", "ArcCorp", "microTech", "Arial", "Aberdeen", "Magda", "Ita", "Cellin", "Daymar",
    "Yela", "Lyria", "Wala", "Calliope", "Clio", "Euterpe", "ARC-L1", "ARC-L2", "ARC-L3", "ARC-L4", "ARC-L5", "CRU-L1",
    "CRU-L4", "CRU-L5", "HUR-L1", "HUR-L2", "HUR-L3", "HUR-L4", "HUR-L5", "MIC-L1", "MIC-L2", "MIC-L3", "MIC-L4",
    "MIC-L5", "Ruin Station", "Checkmate", "Orbituary", "Starlight Service Station", "Pyro I", "Pyro II", "Pyro III",
    "Pyro IV", "Pyro V", "Pyro VI", "Monox", "Bloom", "Terminus", "Ignis", "Vatra", "Adir", "Fairo", "Fuego", "Vuur",
    "Stanton", "Pyro", "Nyx", "Levski", "Delamar",
];

/// One line of the combat log: local time, kind letter, text.
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    pub hhmm: String,
    pub kind: char,
    pub text: String,
}

#[derive(Default)]
pub struct Extras {
    // Combat.
    prev_faces: Vec<f32>,
    prev_hull: Option<f32>,
    prev_power: Option<[bool; 9]>,
    prev_misl: bool,
    /// Shield readings change for reasons other than fire for a moment after the flight mode,
    /// power or shield generator changes (SCM/NAV switch, power reallocation): no hits until then.
    prev_state: Option<(u8, u8, bool, bool, bool)>,
    quiet_until: Option<Instant>,
    hit: [f32; 4],
    hit_seq: i32,
    dmg: f32,
    emp: bool,
    last: Option<Instant>,
    // Contract.
    contract_key: String,
    contract_since_ms: i64,
    last_objective: String,
    prev_objectives: VecDeque<String>,
    // Places seen this session, for matching objectives.
    places: Vec<String>,
    // Combat log.
    pub log: VecDeque<LogLine>,
    log_seq: i32,
    pub kills: i32,
    pub deaths: i32,
}

fn f(s: &Snapshot, field: u16) -> Option<f32> {
    match s.get(field) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn b(s: &Snapshot, field: u16) -> Option<bool> {
    match s.get(field) {
        Value::Bool(v) => Some(*v),
        _ => None,
    }
}
fn u(s: &Snapshot, field: u16) -> Option<u8> {
    match s.get(field) {
        Value::U8(v) => Some(*v),
        _ => None,
    }
}
fn st(s: &Snapshot, field: u16) -> &str {
    match s.get(field) {
        Value::Str(v) => v.as_str(),
        _ => "",
    }
}

/// Local wall-clock "hh:mm" for a UTC millisecond time (the PC's time zone).
pub fn hhmm(utc_ms: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_millis_opt(utc_ms) {
        chrono::LocalResult::Single(t) => t.format("%H:%M").to_string(),
        _ => "--:--".to_owned(),
    }
}

impl Extras {
    /// Adds a combat log line (newest first, eight kept).
    pub fn push_log(&mut self, utc_ms: i64, kind: char, text: impl Into<String>) {
        self.log.push_front(LogLine { hhmm: hhmm(utc_ms), kind, text: text.into() });
        self.log.truncate(8);
        self.log_seq += 1;
        match kind {
            'K' => self.kills += 1,
            'D' => self.deaths += 1,
            _ => {}
        }
    }

    /// Works out the derived fields and writes them into `snap`.
    pub fn apply(&mut self, snap: &mut Snapshot, now: Instant) {
        let dt = self.last.map_or(0.05, |l| now.duration_since(l).as_secs_f32().clamp(0.0, 1.0));
        self.last = Some(now);
        let game_ms = match snap.get(id::GAME_TIME_MS) {
            Value::I64(v) => *v,
            _ => 0,
        };
        let vehicle = b(snap, id::VEH_PRESENT).unwrap_or(false);

        // --- hits and damage
        let decay = (-dt / 0.8).exp();
        for h in &mut self.hit {
            *h *= decay;
        }
        self.dmg *= (-dt / 1.6).exp();
        let faces: Vec<f32> = match snap.get(id::SHIELD_FACES) {
            Value::F32x4(v) if vehicle => v.clone(),
            _ => Vec::new(),
        };
        let mut hit_now = false;
        let state = (
            u(snap, id::MASTER_MODE).unwrap_or(0),
            u(snap, id::OP_MODE).unwrap_or(0),
            b(snap, id::PWR_PLANTS).unwrap_or(true),
            b(snap, id::PWR_SHIELD_GEN).unwrap_or(true),
            b(snap, id::PWR_SHIELD_EMIT).unwrap_or(true),
        );
        if vehicle && self.prev_state.is_some_and(|p| p != state) {
            self.quiet_until = Some(now + std::time::Duration::from_secs(4));
        }
        self.prev_state = if vehicle { Some(state) } else { None };
        let quiet = self.quiet_until.is_some_and(|t| now < t);
        if faces.len() == self.prev_faces.len() && !faces.is_empty() && !quiet {
            let drops: Vec<f32> = faces.iter().zip(&self.prev_faces).map(|(n, w)| (w - n).max(0.0)).collect();
            // Every face falling together is the shield being drained or re-powered, not fire from
            // one side: only what one face lost beyond the others counts for 2 and 4 faces.
            let common = if faces.len() > 1 { drops.iter().cloned().fold(f32::MAX, f32::min) } else { 0.0 };
            let mut total = 0.0;
            for (k, d) in drops.iter().enumerate() {
                let drop = d - common;
                if drop < 0.002 {
                    continue;
                }
                total += drop;
                let strength = (drop * 12.0).min(1.0);
                match faces.len() {
                    4 => self.hit[k] = (self.hit[k] + strength).min(1.0),
                    2 => self.hit[k] = (self.hit[k] + strength).min(1.0), // front or back
                    _ => self.hit.iter_mut().for_each(|h| *h = (*h + strength * 0.5).min(1.0)),
                }
            }
            if total > 0.01 {
                hit_now = true;
            }
        }
        if vehicle {
            self.prev_faces = faces;
        } else {
            self.prev_faces.clear();
        }
        let hull = if vehicle { f(snap, id::HULL) } else { None };
        if let (Some(h), Some(was)) = (hull, self.prev_hull) {
            let drop = (was - h).max(0.0);
            if drop > 0.0005 {
                self.dmg = (self.dmg + drop * 10.0).min(1.0);
                if self.hit.iter().all(|v| *v < 0.05) {
                    // Hull damage with no shield to tell the side: show it all round.
                    self.hit.iter_mut().for_each(|v| *v = (*v + drop * 6.0).min(1.0));
                }
                hit_now = true;
                if drop > 0.05 {
                    self.push_log(game_ms, 'H', format!("Hull hit -{:.0}%", drop * 100.0));
                }
            }
        }
        self.prev_hull = hull;
        if matches!(u(snap, id::ANN_HIT), Some(3..=6)) {
            self.dmg = self.dmg.max(0.12);
        }
        if hit_now {
            self.hit_seq = self.hit_seq.wrapping_add(1);
        }
        let misl = matches!(u(snap, id::ANN_MISL), Some(3..=6));
        if misl && !self.prev_misl {
            self.push_log(game_ms, 'M', "Incoming missile");
        }
        self.prev_misl = misl;

        // --- EMP: every group that was on went off in one frame.
        let power: Option<[bool; 9]> =
            if vehicle { POWER.iter().map(|p| b(snap, *p)).collect::<Option<Vec<_>>>().and_then(|v| v.try_into().ok()) } else { None };
        if let (Some(p), Some(was)) = (power, self.prev_power) {
            let dropped = (0..9).filter(|&i| was[i] && !p[i]).count();
            let was_on = was.iter().filter(|v| **v).count();
            if was_on >= 5 && dropped == was_on && !p.iter().any(|v| *v) && b(snap, id::LANDED) != Some(true) {
                self.emp = true;
                self.push_log(game_ms, 'E', "Power lost: EMP?");
            }
            if p.iter().any(|v| *v) {
                self.emp = false;
            }
        }
        if !vehicle {
            self.emp = false;
        }
        self.prev_power = power;

        snap.put(id::HIT_FACES, Value::F32x4(self.hit.to_vec()));
        snap.put(id::HIT_SEQ, Value::I32(self.hit_seq));
        snap.put(id::DMG_PULSE, Value::F32(self.dmg));
        snap.put(id::EMP, Value::Bool(self.emp));

        // --- places seen, for matching mission objectives
        for field in [id::LOC_PLACE, id::LOC_BODY, id::LOC_L3, id::QT_DEST] {
            let p = st(snap, field).trim();
            if p.len() >= 3 && !self.places.iter().any(|x| x == p) {
                self.places.push(p.to_owned());
                if self.places.len() > 200 {
                    self.places.remove(0);
                }
            }
        }

        // --- contract: when it started, the objectives it has shown, the place it names
        let has = b(snap, id::HAS_CONTRACT).unwrap_or(false);
        let key = if has { format!("{}\u{1}{}", st(snap, id::CONTRACT_ID), st(snap, id::CONTRACT_TITLE)) } else { String::new() };
        if key != self.contract_key {
            self.contract_key = key;
            self.contract_since_ms = game_ms;
            self.prev_objectives.clear();
            self.last_objective.clear();
        }
        let objective = st(snap, id::CONTRACT_OBJECTIVE).to_owned();
        if has && objective != self.last_objective {
            if !self.last_objective.is_empty() {
                self.prev_objectives.push_front(std::mem::take(&mut self.last_objective));
                self.prev_objectives.truncate(4);
            }
            self.last_objective = objective.clone();
        }
        let prev = [id::OBJ_PREV0, id::OBJ_PREV1, id::OBJ_PREV2, id::OBJ_PREV3];
        for (i, field) in prev.iter().enumerate() {
            let v = if has { self.prev_objectives.get(i).cloned().map_or(Value::Absent, Value::Str) } else { Value::Absent };
            snap.put(*field, v);
        }
        if has {
            snap.put(id::CONTRACT_SINCE_MS, Value::I64(self.contract_since_ms));
            snap.put(id::MSN_PLACE, Value::Str(self.place_in(&objective).unwrap_or_default()));
        }

        // --- combat log
        snap.put(id::CLOG_SEQ, Value::I32(self.log_seq));
        snap.put(id::KILLS, Value::I32(self.kills));
        snap.put(id::DEATHS, Value::I32(self.deaths));
        let lines = [id::CLOG0, id::CLOG1, id::CLOG2, id::CLOG3, id::CLOG4, id::CLOG5, id::CLOG6, id::CLOG7];
        for (i, field) in lines.iter().enumerate() {
            let v = self.log.get(i).map_or(Value::Absent, |l| Value::Str(format!("{}|{}|{}", l.hhmm, l.kind, l.text)));
            snap.put(*field, v);
        }
    }

    /// The longest known place named in `text`, matched case-insensitively on word boundaries.
    pub fn place_in(&self, text: &str) -> Option<String> {
        let lower = text.to_lowercase();
        let mut best: Option<&str> = None;
        for p in self.places.iter().map(String::as_str).chain(KNOWN_PLACES.iter().copied()) {
            let pl = p.to_lowercase();
            if pl.len() < 3 {
                continue;
            }
            let mut start = 0;
            while let Some(i) = lower[start..].find(&pl) {
                let a = start + i;
                let z = a + pl.len();
                let before_ok = a == 0 || !lower.as_bytes()[a - 1].is_ascii_alphanumeric();
                let after_ok = z >= lower.len() || !lower.as_bytes()[z].is_ascii_alphanumeric();
                if before_ok && after_ok {
                    if best.is_none_or(|b| p.len() > b.len()) {
                        best = Some(p);
                    }
                    break;
                }
                start = a + 1;
            }
        }
        best.map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ship(faces: Vec<f32>, hull: f32, power: bool) -> Snapshot {
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::SHIELD_FACES, Value::F32x4(faces));
        s.put(id::HULL, Value::F32(hull));
        for p in POWER {
            s.put(p, Value::Bool(power));
        }
        s
    }

    #[test]
    fn a_left_face_drop_is_a_hit_from_the_left_and_fades() {
        let mut x = Extras::default();
        let t0 = Instant::now();
        x.apply(&mut ship(vec![1.0, 1.0, 1.0, 1.0], 1.0, true), t0);
        let mut s = ship(vec![1.0, 1.0, 0.9, 1.0], 1.0, true);
        x.apply(&mut s, t0 + Duration::from_millis(50));
        let Value::F32x4(h) = s.get(id::HIT_FACES).clone() else { panic!() };
        assert!(h[2] > 0.9 && h[0] < 0.01 && h[1] < 0.01 && h[3] < 0.01, "{h:?}");
        let mut s = ship(vec![1.0, 1.0, 0.9, 1.0], 1.0, true);
        for i in 2..=51 {
            s = ship(vec![1.0, 1.0, 0.9, 1.0], 1.0, true);
            x.apply(&mut s, t0 + Duration::from_millis(50 * i));
        }
        let Value::F32x4(h) = s.get(id::HIT_FACES).clone() else { panic!() };
        assert!(h[2] < 0.1, "{h:?}");
    }

    #[test]
    fn a_mode_switch_or_an_even_drain_is_not_a_hit() {
        let mut x = Extras::default();
        let t0 = Instant::now();
        let mut s = ship(vec![1.0, 1.0, 1.0, 1.0], 1.0, true);
        s.put(id::MASTER_MODE, Value::U8(1));
        x.apply(&mut s, t0);
        // All faces drain together: no hit.
        let mut s = ship(vec![0.8, 0.8, 0.8, 0.8], 1.0, true);
        s.put(id::MASTER_MODE, Value::U8(1));
        x.apply(&mut s, t0 + Duration::from_millis(50));
        let Value::F32x4(h) = s.get(id::HIT_FACES).clone() else { panic!() };
        assert!(h.iter().all(|v| *v < 0.01), "{h:?}");
        // SCM to NAV: the front face falls as power moves. No hit while it settles.
        let mut s = ship(vec![0.5, 0.8, 0.8, 0.8], 1.0, true);
        s.put(id::MASTER_MODE, Value::U8(2));
        x.apply(&mut s, t0 + Duration::from_millis(100));
        let Value::F32x4(h) = s.get(id::HIT_FACES).clone() else { panic!() };
        assert!(h.iter().all(|v| *v < 0.01), "{h:?}");
        // Later, a real hit on the back counts as the back.
        let mut s = ship(vec![0.5, 0.8, 0.8, 0.8], 1.0, true);
        s.put(id::MASTER_MODE, Value::U8(2));
        x.apply(&mut s, t0 + Duration::from_secs(5));
        let mut s = ship(vec![0.5, 0.6, 0.8, 0.8], 1.0, true);
        s.put(id::MASTER_MODE, Value::U8(2));
        x.apply(&mut s, t0 + Duration::from_millis(5050));
        let Value::F32x4(h) = s.get(id::HIT_FACES).clone() else { panic!() };
        assert!(h[1] > 0.9 && h[0] < 0.01, "{h:?}");
    }

    #[test]
    fn everything_off_at_once_is_an_emp_and_power_back_clears_it() {
        let mut x = Extras::default();
        let t0 = Instant::now();
        x.apply(&mut ship(vec![1.0], 1.0, true), t0);
        let mut s = ship(vec![1.0], 1.0, false);
        x.apply(&mut s, t0 + Duration::from_millis(50));
        assert_eq!(s.get(id::EMP), &Value::Bool(true));
        let mut s = ship(vec![1.0], 1.0, true);
        x.apply(&mut s, t0 + Duration::from_millis(100));
        assert_eq!(s.get(id::EMP), &Value::Bool(false));
    }

    #[test]
    fn objectives_are_kept_newest_first_and_a_place_is_found() {
        let mut x = Extras::default();
        let t0 = Instant::now();
        for (i, o) in ["Go to Daymar", "Collect 3 boxes", "Deliver 3/3 boxes to Port Tressler"].iter().enumerate() {
            let mut s = Snapshot::empty();
            s.put(id::HAS_CONTRACT, Value::Bool(true));
            s.put(id::CONTRACT_TITLE, Value::Str("Haul".into()));
            s.put(id::CONTRACT_OBJECTIVE, Value::Str((*o).into()));
            x.apply(&mut s, t0 + Duration::from_millis(50 * i as u64));
            if i == 2 {
                assert_eq!(s.get(id::OBJ_PREV0), &Value::Str("Collect 3 boxes".into()));
                assert_eq!(s.get(id::OBJ_PREV1), &Value::Str("Go to Daymar".into()));
                assert_eq!(s.get(id::MSN_PLACE), &Value::Str("Port Tressler".into()));
            }
        }
        assert_eq!(x.place_in("Visit the Itamar outpost"), None, "no match inside a word");
    }
}
