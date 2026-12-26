//! "Take off": flight ready, up thirty metres on the ship's own thrusters, gear up.
//!
//! The game has no such command, so the strafe-up key is held and let go by what the telemetry says:
//! the climb is added up from the vertical speed (the radar altitude jumps as the gear leaves the
//! ground, and there's none over a landing pad in space). It lets go early, for the metres she
//! coasts. Anything unexpected lets go at once: no climb, a hit, the seat left, no fresh telemetry.
//!
//! A hangar's doors are shut until traffic control opens them, and the game doesn't say whether
//! you're in one. Where you might be, the first "take off" asks for clearance and the second goes.

use std::time::{Duration, Instant};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

pub const CLIMB_M: f32 = 30.0;
/// About how hard ships slow when the key is let go, m/s².
const SLOWS: f32 = 10.0;

#[derive(Debug, PartialEq)]
pub enum Do {
    Press(&'static str),
    /// Hold the strafe-up key (true), or let it go.
    Up(bool),
    Say(&'static str),
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Phase {
    Idle,
    /// Asked traffic control; "take off" again goes.
    Cleared,
    /// Engines coming on.
    Starting,
    Climbing,
}

pub struct Takeoff {
    phase: Phase,
    since: Instant,
    last: Instant,
    climbed: f32,
    gear_done: bool,
    hits: i32,
}

fn b(s: &Snapshot, i: u16) -> Option<bool> {
    match s.get(i) {
        Value::Bool(v) => Some(*v),
        _ => None,
    }
}
fn f(s: &Snapshot, i: u16) -> Option<f32> {
    match s.get(i) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn u(s: &Snapshot, i: u16) -> i32 {
    match s.get(i) {
        Value::U8(v) => *v as i32,
        Value::I32(v) => *v,
        _ => 0,
    }
}

/// Somewhere with hangars, or somewhere the game doesn't name (inside one it often doesn't).
fn maybe_hangar(s: &Snapshot) -> bool {
    let t = |i: u16| match s.get(i) {
        Value::Str(v) => v.to_lowercase(),
        _ => String::new(),
    };
    let (place, body) = (t(id::LOC_PLACE), t(id::LOC_BODY));
    if place.is_empty() && body.is_empty() {
        return true;
    }
    const HANGARS: &[&str] = &[
        "hangar", "station", "gateway", "harbor", "harbour", "new babbage", "area18", "area 18", "lorville", "orison", "levski", "port tressler", "baijini", "seraphim", "grim hex", "grimhex",
        "checkmate", "orbituary", "starlight", "patch city", "megumi", "rat's nest", "endgame", "dudley", "rod's fuel", "gaslight", "ruin", "-l1", "-l2", "-l3", "-l4", "-l5",
    ];
    HANGARS.iter().any(|h| place.contains(h) || body.contains(h))
}

impl Takeoff {
    pub fn new(now: Instant) -> Takeoff {
        Takeoff { phase: Phase::Idle, since: now, last: now, climbed: 0.0, gear_done: false, hits: 0 }
    }

    /// "Take off" was said.
    pub fn ask(&mut self, s: &Snapshot, now: Instant) -> Vec<Do> {
        let pilot = b(s, id::VEH_PRESENT) == Some(true) && u(s, id::LOCOMOTION) == 3 && u(s, id::CREW_ROLE) == 1;
        if !pilot {
            return vec![Do::Say("You need to be in the pilot's seat.")];
        }
        if matches!(self.phase, Phase::Starting | Phase::Climbing) {
            return Vec::new();
        }
        if b(s, id::LANDED) != Some(true) {
            return vec![Do::Say("We're already off the ground.")];
        }
        let cleared = self.phase == Phase::Cleared && now.duration_since(self.since) < Duration::from_secs(300);
        let engines = b(s, id::PWR_ENGINES) == Some(true);
        let mut out = Vec::new();
        if !engines {
            out.push(Do::Press("v_flightready"));
        }
        self.since = now;
        self.last = now;
        if maybe_hangar(s) && !cleared {
            self.phase = Phase::Cleared;
            out.push(Do::Press("v_atc_request"));
            out.push(Do::Say("Asking for clearance. Say take off again when the doors are open."));
            return out;
        }
        self.climbed = 0.0;
        self.gear_done = false;
        self.hits = u(s, id::HIT_SEQ);
        if engines {
            self.phase = Phase::Climbing;
            out.push(Do::Up(true));
        } else {
            self.phase = Phase::Starting;
        }
        out
    }

    /// Whatever it was doing, stop.
    pub fn stop(&mut self) -> Vec<Do> {
        let up = self.phase == Phase::Climbing;
        self.phase = Phase::Idle;
        if up { vec![Do::Up(false)] } else { Vec::new() }
    }

    /// `fresh`: the telemetry is coming in.
    pub fn tick(&mut self, s: &Snapshot, now: Instant, fresh: bool) -> Vec<Do> {
        let dt = now.duration_since(self.last).as_secs_f32().min(0.5);
        self.last = now;
        let running = now.duration_since(self.since);
        if !matches!(self.phase, Phase::Starting | Phase::Climbing) {
            return Vec::new();
        }
        if !fresh || b(s, id::VEH_PRESENT) != Some(true) || u(s, id::LOCOMOTION) != 3 || u(s, id::HIT_SEQ) != self.hits {
            return self.stop();
        }
        if self.phase == Phase::Starting {
            // A moment after the engines light, for the thrusters to spool.
            if b(s, id::PWR_ENGINES) == Some(true) && running > Duration::from_millis(2500) {
                self.phase = Phase::Climbing;
                self.since = now;
                return vec![Do::Up(true)];
            }
            if running > Duration::from_secs(15) {
                self.phase = Phase::Idle;
                return vec![Do::Say("The engines aren't coming on.")];
            }
            return Vec::new();
        }
        let up = b(s, id::LANDED) == Some(false);
        let v = f(s, id::VSI).unwrap_or(0.0);
        if up {
            self.climbed += v * dt;
        }
        let mut out = Vec::new();
        if self.climbed > 5.0 && !self.gear_done {
            self.gear_done = true;
            if matches!(u(s, id::GEAR), 2 | 3) {
                out.push(Do::Press("v_retract_landing_system"));
            }
        }
        if self.climbed + v.max(0.0).powi(2) / (2.0 * SLOWS) >= CLIMB_M {
            self.phase = Phase::Idle;
            out.push(Do::Up(false));
        } else if (self.climbed < 1.5 && running > Duration::from_secs(7)) || running > Duration::from_secs(14) {
            self.phase = Phase::Idle;
            out.push(Do::Up(false));
            if self.climbed < 5.0 {
                out.push(Do::Say("She's not lifting. Check the thrusters and what's above us."));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ship(place: &str, engines: bool) -> Snapshot {
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::LOCOMOTION, Value::U8(3));
        s.put(id::CREW_ROLE, Value::U8(1));
        s.put(id::LANDED, Value::Bool(true));
        s.put(id::GEAR, Value::U8(3));
        s.put(id::PWR_ENGINES, Value::Bool(engines));
        s.put(id::LOC_BODY, Value::Str("Nyx I".into()));
        s.put(id::LOC_PLACE, Value::Str(place.into()));
        s
    }

    /// Flown as a Zeus climbs: up at 7 m/s² while held, slowing at 10 when let go.
    #[test]
    fn up_thirty_metres_and_gear_up() {
        let t0 = Instant::now();
        let mut t = Takeoff::new(t0);
        let mut s = ship("Shubin Hub EBN-082", true);
        assert_eq!(t.ask(&s, t0), [Do::Up(true)]);
        let (mut h, mut v, mut held, mut gear) = (0.0f32, 0.0f32, true, false);
        for i in 1..400 {
            v = if held { v + 7.0 * 0.05 } else { (v - 10.0 * 0.05).max(0.0) };
            h += v * 0.05;
            s.put(id::LANDED, Value::Bool(false));
            s.put(id::VSI, Value::F32(v));
            for d in t.tick(&s, t0 + Duration::from_millis(50 * i), true) {
                match d {
                    Do::Up(on) => held = on,
                    Do::Press("v_retract_landing_system") => gear = true,
                    d => panic!("{d:?}"),
                }
            }
        }
        assert!(!held && gear, "let go, gear up");
        assert!((26.0..36.0).contains(&h), "{h} m");
    }

    #[test]
    fn a_hangar_waits_for_the_doors() {
        let t0 = Instant::now();
        let mut t = Takeoff::new(t0);
        let s = ship("Levski", true);
        assert!(matches!(t.ask(&s, t0)[..], [Do::Press("v_atc_request"), Do::Say(_)]));
        assert!(t.tick(&s, t0 + Duration::from_secs(2), true).is_empty());
        assert_eq!(t.ask(&s, t0 + Duration::from_secs(20)), [Do::Up(true)]);
    }

    #[test]
    fn it_lets_go_when_something_is_wrong() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        // Engines off: they come on first.
        let mut t = Takeoff::new(t0);
        let mut s = ship("Campsite", false);
        assert_eq!(t.ask(&s, t0), [Do::Press("v_flightready")]);
        s.put(id::PWR_ENGINES, Value::Bool(true));
        assert_eq!(t.tick(&s, at(3000), true), [Do::Up(true)]);
        // Nothing lifts: seven seconds, no more.
        assert!(matches!(t.tick(&s, at(10_100), true)[..], [Do::Up(false), Do::Say(_)]));
        // The telemetry stops.
        t.ask(&s, at(11_000));
        assert_eq!(t.tick(&s, at(11_100), false), [Do::Up(false)]);
        // A knock on the way up.
        t.ask(&s, at(12_000));
        s.put(id::HIT_SEQ, Value::I32(1));
        assert_eq!(t.tick(&s, at(12_100), true), [Do::Up(false)]);
        // Not the pilot.
        s.put(id::CREW_ROLE, Value::U8(3));
        assert!(matches!(t.ask(&s, at(13_000))[..], [Do::Say(_)]));
    }
}
