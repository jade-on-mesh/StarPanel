//! Flight numbers the bridge works out from the telemetry:
//!
//! - **Hydrogen endurance**: how long the tank lasts at the current burn (its fall over the last
//!   half minute), and **quantum jumps left**: how many jumps like the last one the quantum fuel
//!   still allows.
//! - **Contract clock against quantum arrival**: the tracked contract's deadline minus the jump's
//!   arrival, and a nudge a minute before the jump ends (the panels buzz).
//! - **Crash warnings** that know your ship: the distance it needs to stop a descent, from how hard
//!   it can push up against gravity. That's learned from your own flying (the hardest descent you've
//!   braked, per ship, kept between sessions) and starts from a careful 2 G.
//! - **Arrivals**: a new place you've stopped in long enough to count gets a title on the panels.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const G: f32 = 9.81;
/// Upward thrust a ship is assumed to have until it shows more, in G.
const START_BRAKE_G: f32 = 2.0;

fn f(snap: &Snapshot, field: u16) -> Option<f32> {
    match snap.get(field) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn u(snap: &Snapshot, field: u16) -> Option<u8> {
    match snap.get(field) {
        Value::U8(v) => Some(*v),
        _ => None,
    }
}
fn s(snap: &Snapshot, field: u16) -> String {
    match snap.get(field) {
        Value::Str(v) => v.clone(),
        _ => String::new(),
    }
}
fn b(snap: &Snapshot, field: u16) -> bool {
    matches!(snap.get(field), Value::Bool(true))
}

/// The ground warning for a descent: 0 none, 1 too low, 2 sink rate, 3 pull up.
/// `alt` is the radar altitude (m), `vsi` the vertical speed (m/s, negative down), `brake_g` the
/// ship's upward thrust in G and `grav` the local gravity in G.
pub fn ground_warning(alt: f32, vsi: f32, speed: f32, gear_down: bool, brake_g: f32, grav: f32) -> (u8, f32) {
    if !(0.0..3000.0).contains(&alt) {
        return (0, f32::NAN);
    }
    let down = -vsi;
    let tti = if down > 0.5 { alt / down } else { f32::INFINITY };
    // A landing: no faster than a ship touches down gently (gear down a little more), nothing to
    // warn about however close the ground is. ("Landed" is said when it meets it.)
    let touchdown = if gear_down { 4.0 } else { 3.0 };
    if down > touchdown {
        // The net deceleration upward: thrust minus gravity, at least a little.
        let a = ((brake_g - grav.max(0.0)) * G).max(0.3 * G);
        let stop = down * down / (2.0 * a);
        // A second for the pilot to react, at this speed.
        let need = stop + down * 1.0;
        // Under 3 s to the ground counts only when coming down fast, not on a slow final descent.
        if need >= alt * 0.95 || (tti < 3.0 && down > 6.0) {
            return (3, tti);
        }
        if need >= alt * 0.6 && down > 8.0 {
            return (2, tti);
        }
    }
    if !gear_down && alt < 25.0 && speed < 40.0 && down > 0.5 {
        return (1, tti);
    }
    (0, tti)
}

#[derive(Default)]
pub struct FlightCalc {
    file: PathBuf,
    /// Ship class -> the strongest upward push measured, in G.
    brake: BTreeMap<String, f32>,
    brake_dirty: bool,
    h2: VecDeque<(Instant, f32)>,
    qt_state_was: u8,
    /// This travel is a jump point's wormhole, not a quantum jump.
    jumping: bool,
    qt_fuel_at_spool: Option<f32>,
    last_jump_use: Option<f32>,
    soon_seq: i32,
    soon_told: bool,
    vsi_was: Option<(Instant, f32)>,
    push: VecDeque<(Instant, f32)>,
    place_seen: Option<(String, Instant)>,
    arrived: VecDeque<(String, Instant)>,
    arrive_seq: i32,
    arrive_title: String,
    arrive_sub: String,
    arrive_env: String,
    arrive_sun: String,
    arrive_zone: String,
    arrive_body: String,
    saved_at: Option<Instant>,
}

impl FlightCalc {
    pub fn new(data_dir: &Path) -> Self {
        let file = data_dir.join("braking.json");
        let brake = std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Self { file, brake, ..Default::default() }
    }

    pub fn brake_g(&self, class: &str) -> f32 {
        self.brake.get(class).copied().unwrap_or(START_BRAKE_G).max(START_BRAKE_G)
    }

    /// Works out the fields from this frame's telemetry and writes them into `snap`.
    pub fn apply(&mut self, snap: &mut Snapshot, now: Instant) {
        let in_ship = b(snap, id::VEH_PRESENT) && u(snap, id::VEH_TYPE).unwrap_or(1) == 1;
        let class = s(snap, id::VEH_CLASS);
        let landed = b(snap, id::LANDED);

        // Hydrogen: the fall over the last 30 s.
        let mut endure = Value::Absent;
        if let (true, Some(h2)) = (in_ship, f(snap, id::H2_FUEL)) {
            if self.h2.back().is_some_and(|(_, v)| h2 > v + 0.02) {
                self.h2.clear(); // refuelled
            }
            self.h2.push_back((now, h2));
            while self.h2.front().is_some_and(|(t, _)| now.duration_since(*t).as_secs_f32() > 30.0) {
                self.h2.pop_front();
            }
            if let (Some((t0, v0)), Some((t1, v1))) = (self.h2.front(), self.h2.back()) {
                let dt = t1.duration_since(*t0).as_secs_f32();
                let rate = (v0 - v1) / dt.max(0.001);
                if dt > 8.0 && rate > 1e-6 && !landed {
                    endure = Value::F32(v1 / rate);
                }
            }
        } else {
            self.h2.clear();
        }
        snap.put(id::H2_ENDURE_S, endure);

        // Quantum: what the last jump took, and how many more like it.
        let qt = u(snap, id::QT_STATE).unwrap_or(0);
        let qf = f(snap, id::QT_FUEL);
        if qt == 4 && self.qt_state_was != 4 {
            self.qt_fuel_at_spool = qf;
            self.soon_told = false;
            // A jump point: travel starts with no aligning first and no destination, from the
            // jump point's own space, where the game names only the system.
            let depth = u(snap, id::LOC_DEPTH).unwrap_or(9);
            self.jumping = self.qt_state_was != 3 && depth <= 1 && s(snap, id::QT_DEST).is_empty();
        }
        if qt != 4 {
            self.jumping = false;
        }
        snap.put(id::QT_JUMP, if qt == 4 { Value::Bool(self.jumping) } else { Value::Absent });
        if qt != 4 && self.qt_state_was == 4 {
            if let (Some(a), Some(b)) = (self.qt_fuel_at_spool.take(), qf) {
                if a - b > 0.001 {
                    self.last_jump_use = Some(a - b);
                }
            }
        }
        self.qt_state_was = qt;
        snap.put(
            id::QT_JUMPS_LEFT,
            match (in_ship, self.last_jump_use, qf) {
                (true, Some(use_), Some(q)) => Value::F32(q / use_),
                _ => Value::Absent,
            },
        );
        let eta = if qt == 4 { f(snap, id::QT_ETA) } else { None };
        let ends = match snap.get(id::CONTRACT_ENDS_MS) {
            Value::I64(v) if *v > 0 => Some(*v),
            _ => None,
        };
        let game_ms = match snap.get(id::GAME_TIME_MS) {
            Value::I64(v) => *v,
            _ => 0,
        };
        snap.put(
            id::QT_SPARE_S,
            match (eta, ends, game_ms > 0 && b(snap, id::HAS_CONTRACT)) {
                (Some(eta), Some(ends), true) => Value::F32((ends - game_ms) as f32 / 1000.0 - eta),
                _ => Value::Absent,
            },
        );
        if let Some(eta) = eta {
            if eta <= 60.0 && eta > 1.0 && !self.soon_told {
                self.soon_told = true;
                // Only for a jump long enough to look away during.
                if self.qt_fuel_at_spool.is_some() {
                    self.soon_seq += 1;
                }
            }
        }
        snap.put(id::QT_SOON_SEQ, Value::I32(self.soon_seq));

        // Crash warnings, and learning the ship's braking.
        let vsi = f(snap, id::VSI);
        let mut warn = (0u8, f32::NAN);
        if in_ship && !landed {
            if let (Some(alt), Some(v)) = (f(snap, id::RADAR_ALT), vsi) {
                let grav = f(snap, id::GRAVITY).unwrap_or(1.0);
                let gear_down = u(snap, id::GEAR).is_some_and(|g| g == 2 || g == 3);
                warn = ground_warning(alt, v, f(snap, id::SPEED).unwrap_or(0.0), gear_down, self.brake_g(&class), grav);
                self.learn(&class, v, grav, now);
            }
        } else {
            self.vsi_was = None;
            self.push.clear();
        }
        snap.put(id::GND_WARN, Value::U8(warn.0));
        snap.put(id::GND_TTI_S, if warn.1.is_finite() { Value::F32(warn.1) } else { Value::Absent });
        snap.put(id::GND_BRAKE_G, if in_ship { Value::F32(self.brake_g(&class)) } else { Value::Absent });
        if self.brake_dirty && self.saved_at.is_none_or(|t| now.duration_since(t).as_secs() > 30) {
            self.save();
            self.saved_at = Some(now);
        }

        self.arrival(snap, now);
    }

    /// The upward push while braking a descent: the rise in vertical speed per second plus
    /// gravity. The strongest push held for a second counts.
    fn learn(&mut self, class: &str, vsi: f32, grav: f32, now: Instant) {
        if let Some((t, v)) = self.vsi_was {
            let dt = now.duration_since(t).as_secs_f32();
            if dt >= 0.1 {
                if v < -3.0 && vsi > v {
                    let push_g = ((vsi - v) / dt) / G + grav.max(0.0);
                    self.push.push_back((now, push_g));
                } else {
                    self.push.clear();
                }
                self.vsi_was = Some((now, vsi));
            }
        } else {
            self.vsi_was = Some((now, vsi));
        }
        while self.push.front().is_some_and(|(t, _)| now.duration_since(*t).as_secs_f32() > 1.2) {
            self.push.pop_front();
        }
        if self.push.len() >= 4 && !class.is_empty() {
            let held = self.push.iter().map(|(_, g)| *g).fold(f32::INFINITY, f32::min);
            if held.is_finite() && held < 15.0 && held > self.brake.get(class).copied().unwrap_or(0.0) + 0.05 {
                self.brake.insert(class.to_owned(), held);
                self.brake_dirty = true;
            }
        }
    }

    fn save(&mut self) {
        if let Some(d) = self.file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(j) = serde_json::to_string_pretty(&self.brake) {
            let _ = std::fs::write(&self.file, j);
        }
        self.brake_dirty = false;
    }

    /// A place you're in for 4 s that you weren't in during the last 10 minutes gets a title.
    fn arrival(&mut self, snap: &mut Snapshot, now: Instant) {
        let body = s(snap, id::LOC_BODY);
        // In a planet's orbit the game names only the body: arriving there is arriving too.
        let place = match s(snap, id::LOC_PLACE) {
            p if p.is_empty() => body.clone(),
            p => p,
        };
        let system = s(snap, id::LOC_SYSTEM);
        let quantum = u(snap, id::QT_STATE) == Some(4);
        if place.is_empty() || quantum || place == system {
            self.place_seen = None;
        } else if self.place_seen.as_ref().is_none_or(|(p, _)| *p != place) {
            self.place_seen = Some((place.clone(), now));
        } else if let Some((p, since)) = &self.place_seen {
            if now.duration_since(*since).as_secs_f32() >= 4.0 {
                self.arrived.retain(|(_, t)| now.duration_since(*t).as_secs() < 600);
                if !self.arrived.iter().any(|(q, _)| q == p) {
                    self.arrive_seq += 1;
                    self.arrive_title = p.clone();
                    let mut sub: Vec<&str> = Vec::new();
                    for x in [&body, &system] {
                        if !x.is_empty() && *x != *p && !sub.contains(&x.as_str()) {
                            sub.push(x);
                        }
                    }
                    self.arrive_sub = sub.join(", ");
                    // The card's facts: the body's own, from StarMap (what your suit reads in a ship's
                    // cabin is the cabin's), else what your suit reads on arrival.
                    let known = {
                        let sm = crate::starmap::DATA.lock().expect("starmap");
                        sm.container(p).or_else(|| sm.container(&body)).map(|c| (c.gravity_g, c.breathable, c.temp_min, c.temp_max))
                    };
                    if let Some((g, b, tmin, tmax)) = known.filter(|k| k.0.is_some() || k.1.is_some()) {
                        let mut env = Vec::new();
                        if let Some(g) = g.filter(|g| *g > 0.005) {
                            env.push(format!("{g:.2} G"));
                        }
                        if let Some(b) = b {
                            env.push(if b { "breathable".to_owned() } else { "not breathable".to_owned() });
                        }
                        if let (Some(a), Some(z)) = (tmin, tmax) {
                            env.push(format!("{a:.0} to {z:.0} \u{b0}C"));
                        }
                        self.arrive_env = env.join(", ");
                    } else {
                    let grav = f(snap, id::GRAVITY);
                    let press = f(snap, id::PRESSURE);
                    let breath = matches!(snap.get(id::BREATHABLE), Value::Bool(true));
                    let mut env = Vec::new();
                    if let Some(g) = grav.filter(|g| *g > 0.005) {
                        env.push(format!("{g:.2} G"));
                    }
                    match press {
                        Some(a) if a < 0.02 => env.push("no air".to_owned()),
                        Some(a) if a < 0.5 => env.push(if breath { "thin air, breathable".to_owned() } else { "thin air, not breathable".to_owned() }),
                        Some(_) => env.push(if breath { "breathable".to_owned() } else { "not breathable".to_owned() }),
                        None => {}
                    }
                    self.arrive_env = env.join(", ");
                    }
                    let dest = s(snap, id::VG_ROUTE_TO);
                    self.arrive_sun = if !dest.is_empty() && (dest == *p || p.contains(&dest) || dest.contains(p.as_str())) { s(snap, id::NAV_DEST_SUN) } else { String::new() };
                    let zone = s(snap, id::NAV_ZONE);
                    self.arrive_zone = if !zone.is_empty() && !self.arrive_sun.is_empty() {
                        zone
                    } else if matches!(snap.get(id::ARMISTICE), Value::Bool(true)) {
                        "Armistice".to_owned()
                    } else {
                        String::new()
                    };
                    self.arrive_body = if matches!(snap.get(id::NAV_NO_BODY), Value::Bool(true)) { String::new() } else { body.clone() };
                }
                let p = p.clone();
                self.arrived.retain(|(q, _)| *q != p && *q != body);
                self.arrived.push_back((p, now));
                // Arriving at Lorville is arriving at Hurston too: walking out of the city later
                // doesn't title Hurston again.
                if !body.is_empty() {
                    self.arrived.push_back((body.clone(), now));
                }
            }
        }
        snap.put(id::ARRIVE_SEQ, Value::I32(self.arrive_seq));
        snap.put(id::ARRIVE_TITLE, if self.arrive_title.is_empty() { Value::Absent } else { Value::Str(crate::wire::truncate_utf8(&self.arrive_title, 62).to_owned()) });
        let st = |v: &str| if v.is_empty() { Value::Absent } else { Value::Str(crate::wire::truncate_utf8(v, 62).to_owned()) };
        snap.put(id::ARRIVE_ENV, st(&self.arrive_env));
        snap.put(id::ARRIVE_SUN, st(&self.arrive_sun));
        snap.put(id::ARRIVE_ZONE, st(&self.arrive_zone));
        snap.put(id::ARRIVE_BODY, st(&self.arrive_body));
        snap.put(id::ARRIVE_SUB, if self.arrive_sub.is_empty() { Value::Absent } else { Value::Str(crate::wire::truncate_utf8(&self.arrive_sub, 62).to_owned()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_jump_point_is_told_from_a_quantum_jump() {
        // As in a real Reliant flight: quantum travel aligns first and has a destination; the jump
        // point's wormhole starts straight from idle, located only in the system.
        let run = |steps: &[(u8, u8, &str)]| -> Value {
            let mut fc = FlightCalc::default();
            let mut snap = Snapshot::empty();
            let t = Instant::now();
            for (i, (qt, depth, dest)) in steps.iter().enumerate() {
                snap.put(id::QT_STATE, Value::U8(*qt));
                snap.put(id::LOC_DEPTH, Value::U8(*depth));
                snap.put(id::QT_DEST, if dest.is_empty() { Value::Absent } else { Value::Str(dest.to_string()) });
                fc.apply(&mut snap, t + Duration::from_millis(100 * i as u64));
            }
            snap.get(id::QT_JUMP).clone()
        };
        assert_eq!(run(&[(2, 1, ""), (4, 1, "")]), Value::Bool(true));
        assert_eq!(run(&[(2, 3, ""), (3, 3, "Stanton Gateway"), (4, 3, "Stanton Gateway")]), Value::Bool(false));
        assert_eq!(run(&[(2, 1, ""), (4, 1, ""), (2, 3, "")]), Value::Absent);
    }

    #[test]
    fn ground_warnings_follow_the_ships_braking() {
        // 40 m/s down at 300 m: a 2 G ship in 1 G needs 82 m + 40 m: fine. At 120 m: pull up.
        assert_eq!(ground_warning(300.0, -40.0, 60.0, false, 2.0, 1.0).0, 0);
        assert_eq!(ground_warning(120.0, -40.0, 60.0, false, 2.0, 1.0).0, 3);
        // A ship that can push 6 G stops in a quarter of the distance: only a sink-rate note.
        assert_eq!(ground_warning(120.0, -40.0, 60.0, false, 6.0, 1.0).0, 0);
        assert_eq!(ground_warning(200.0, -40.0, 60.0, false, 2.0, 1.0).0, 2);
        // Gear up, slow and low: too low.
        assert_eq!(ground_warning(12.0, -1.0, 10.0, false, 2.0, 1.0).0, 1);
        assert_eq!(ground_warning(12.0, -1.0, 10.0, true, 2.0, 1.0).0, 0);
        // Out of radar range or climbing: nothing.
        assert_eq!(ground_warning(5000.0, -80.0, 90.0, false, 2.0, 1.0).0, 0);
        assert_eq!(ground_warning(50.0, 5.0, 90.0, true, 2.0, 1.0).0, 0);
        // A slow final descent, gear down, a few metres up: no warning however close the ground.
        assert_eq!(ground_warning(5.0, -2.5, 3.0, true, 2.0, 1.0).0, 0);
        assert_eq!(ground_warning(2.0, -3.5, 1.0, true, 2.0, 1.0).0, 0);
        // Fast at the ground: still pull up.
        assert_eq!(ground_warning(20.0, -12.0, 20.0, true, 2.0, 1.0).0, 3);
    }

    fn snap(h2: f32, qf: f32, qt: u8, eta: f32) -> Snapshot {
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::VEH_TYPE, Value::U8(1));
        s.put(id::VEH_CLASS, Value::Str("DRAK_Cutlass_Black".into()));
        s.put(id::H2_FUEL, Value::F32(h2));
        s.put(id::QT_FUEL, Value::F32(qf));
        s.put(id::QT_STATE, Value::U8(qt));
        s.put(id::QT_ETA, Value::F32(eta));
        s
    }

    #[test]
    fn endurance_and_jumps_left() {
        let d = std::env::temp_dir().join(format!("ss-fc-{}", std::process::id()));
        let mut c = FlightCalc::new(&d);
        let t0 = Instant::now();
        // 1 % of the tank per 10 s: 0.5 lasts 500 s.
        let mut s = snap(0.6, 0.8, 2, 0.0);
        for i in 0..=20 {
            s = snap(0.6 - i as f32 * 0.0005, 0.8, 2, 0.0);
            c.apply(&mut s, t0 + Duration::from_millis(500 * i));
        }
        match s.get(id::H2_ENDURE_S) {
            Value::F32(v) => assert!((v - 590.0).abs() < 5.0, "{v}"),
            v => panic!("{v:?}"),
        }
        // A jump from 0.8 to 0.6 quantum fuel: 3 more like it.
        let t1 = t0 + Duration::from_secs(20);
        c.apply(&mut snap(0.59, 0.8, 4, 120.0), t1);
        c.apply(&mut snap(0.59, 0.7, 4, 50.0), t1 + Duration::from_secs(70));
        let mut s = snap(0.59, 0.6, 2, 0.0);
        c.apply(&mut s, t1 + Duration::from_secs(121));
        match s.get(id::QT_JUMPS_LEFT) {
            Value::F32(v) => assert!((v - 3.0).abs() < 0.01, "{v}"),
            v => panic!("{v:?}"),
        }
        assert_eq!(s.get(id::QT_SOON_SEQ), &Value::I32(1));
    }

    #[test]
    fn contract_clock_against_the_jump() {
        let d = std::env::temp_dir().join(format!("ss-fc2-{}", std::process::id()));
        let mut c = FlightCalc::new(&d);
        let mut s = snap(0.5, 0.5, 4, 120.0);
        s.put(id::HAS_CONTRACT, Value::Bool(true));
        s.put(id::GAME_TIME_MS, Value::I64(1_000_000));
        s.put(id::CONTRACT_ENDS_MS, Value::I64(1_000_000 + 360_000));
        c.apply(&mut s, Instant::now());
        assert_eq!(s.get(id::QT_SPARE_S), &Value::F32(240.0));
    }

    #[test]
    fn learns_how_hard_a_ship_brakes() {
        let d = std::env::temp_dir().join(format!("ss-fc3-{}", std::process::id()));
        let mut c = FlightCalc::new(&d);
        let t0 = Instant::now();
        // Descending at 60 m/s, braking 3 G net of 1 G gravity (4 G of push) for 1.5 s.
        for i in 0..16 {
            let mut s = snap(0.5, 0.5, 2, 0.0);
            s.put(id::RADAR_ALT, Value::F32(1500.0));
            s.put(id::GRAVITY, Value::F32(1.0));
            s.put(id::VSI, Value::F32(-60.0 + i as f32 * 0.1 * 3.0 * G));
            c.apply(&mut s, t0 + Duration::from_millis(100 * i));
        }
        let g = c.brake_g("DRAK_Cutlass_Black");
        assert!((g - 4.0).abs() < 0.1, "{g}");
    }

    #[test]
    fn arrivals_get_a_title_once() {
        let d = std::env::temp_dir().join(format!("ss-fc4-{}", std::process::id()));
        let mut c = FlightCalc::new(&d);
        let t0 = Instant::now();
        let at = |p: &str| {
            let mut s = Snapshot::empty();
            s.put(id::LOC_SYSTEM, Value::Str("Nyx".into()));
            s.put(id::LOC_BODY, Value::Str("Delamar".into()));
            s.put(id::LOC_PLACE, Value::Str(p.into()));
            s
        };
        let mut s = at("Levski");
        c.apply(&mut s, t0);
        c.apply(&mut s, t0 + Duration::from_secs(5));
        assert_eq!((s.get(id::ARRIVE_SEQ), s.get(id::ARRIVE_SUB)), (&Value::I32(1), &Value::Str("Delamar, Nyx".into())));
        // A short trip out and back doesn't title it again.
        c.apply(&mut at("Delamar"), t0 + Duration::from_secs(10));
        let mut s = at("Levski");
        c.apply(&mut s, t0 + Duration::from_secs(20));
        c.apply(&mut s, t0 + Duration::from_secs(30));
        assert_eq!(s.get(id::ARRIVE_SEQ), &Value::I32(1));
    }
}
