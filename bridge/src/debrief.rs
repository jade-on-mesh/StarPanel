//! Crash forensics: the last 20 seconds before a crash, for the panel's debrief card.
//!
//! The bridge keeps a short trail of altitude, speed, vertical speed, shields and its own ground
//! warning. When Game.log says you crashed (a fatal collision as pilot, or your ship destroyed by a
//! collision), the trail becomes a debrief: the descent as a line, the last moment a pull-up would
//! still have worked (the last sample with no ground warning), and what went wrong in words.

use std::collections::VecDeque;
use std::time::Instant;

use crate::fields_gen::id;
use crate::gamelog::{self, LogEvent};
use crate::snapshot::Snapshot;
use crate::wire::{truncate_utf8, Value};

const SPAN_S: f32 = 20.0;
const N: usize = 30;

#[derive(Clone, Copy)]
struct S {
    at: Instant,
    alt: f32,
    spd: f32,
    vsi: f32,
    shield: f32,
    warn: u8,
    brake: f32,
    grav: f32,
}

#[derive(Default)]
pub struct Debrief {
    trail: VecDeque<S>,
    seq: i32,
    alt: String,
    spd: String,
    alt_max: f32,
    spd_max: f32,
    safe: u8,
    cause: String,
    cause2: String,
    at: String,
    safe_row: String,
    last_at: Option<Instant>,
}

fn num(snap: &Snapshot, field: u16) -> f32 {
    match snap.get(field) {
        Value::F32(v) => *v,
        _ => f32::NAN,
    }
}

impl Debrief {
    pub fn new() -> Debrief {
        Debrief { safe: 255, ..Default::default() }
    }

    /// Every frame, after the flight calculations (so the ground warning is this frame's).
    pub fn sample(&mut self, snap: &Snapshot, now: Instant) {
        if !matches!(snap.get(id::VEH_PRESENT), Value::Bool(true)) {
            return;
        }
        if self.trail.back().is_some_and(|s| now.duration_since(s.at).as_millis() < 150) {
            return;
        }
        let ra = num(snap, id::RADAR_ALT);
        let alt = if ra.is_finite() { ra } else { num(snap, id::ALTITUDE) };
        self.trail.push_back(S {
            at: now,
            alt,
            spd: num(snap, id::SPEED),
            vsi: num(snap, id::VSI),
            shield: num(snap, id::SHIELD_LEVEL),
            warn: match snap.get(id::GND_WARN) {
                Value::U8(v) => *v,
                _ => 0,
            },
            brake: num(snap, id::GND_BRAKE_G),
            grav: num(snap, id::GRAVITY),
        });
        while self.trail.front().is_some_and(|s| now.duration_since(s.at).as_secs_f32() > SPAN_S + 2.0) {
            self.trail.pop_front();
        }
    }

    /// A Game.log event; true when it made a new debrief.
    pub fn note_log(&mut self, e: &LogEvent, geid: u64, clock: &str, now: Instant) -> bool {
        let (crash, ship) = match e {
            LogEvent::FatalCollision { pilot: true, vehicle, .. } => (true, gamelog::tidy_name(vehicle)),
            LogEvent::VehicleDestroyed { owner, reason, vehicle, .. } if geid != 0 && *owner == geid && reason == "Collision" => {
                (true, gamelog::tidy_name(vehicle))
            }
            _ => (false, String::new()),
        };
        // One debrief per crash: the collision and the destruction lines come together.
        if !crash || self.last_at.is_some_and(|t| now.duration_since(t).as_secs() < 15) {
            return false;
        }
        self.build(&ship, clock, now)
    }

    fn build(&mut self, ship: &str, clock: &str, now: Instant) -> bool {
        let pts: Vec<S> = self.trail.iter().copied().filter(|s| now.duration_since(s.at).as_secs_f32() <= SPAN_S && s.alt.is_finite()).collect();
        if pts.len() < 4 {
            return false;
        }
        // Resample to N points evenly over the time covered.
        let t0 = pts[0].at;
        let span = now.duration_since(t0).as_secs_f32().max(1.0);
        let mut out = Vec::with_capacity(N);
        for k in 0..N {
            let want = span * k as f32 / (N - 1) as f32;
            let s = pts.iter().min_by(|a, b| {
                let da = (a.at.duration_since(t0).as_secs_f32() - want).abs();
                let db = (b.at.duration_since(t0).as_secs_f32() - want).abs();
                da.total_cmp(&db)
            });
            out.push(*s.expect("points"));
        }
        let alt_max = out.iter().map(|s| s.alt).fold(1.0, f32::max);
        let spd_max = out.iter().map(|s| if s.spd.is_finite() { s.spd } else { 0.0 }).fold(1.0, f32::max);
        let hex = |v: f32, m: f32| format!("{:02X}", ((v / m).clamp(0.0, 1.0) * 255.0).round() as u8);
        self.alt = out.iter().map(|s| hex(s.alt.max(0.0), alt_max)).collect();
        self.spd = out.iter().map(|s| hex(if s.spd.is_finite() { s.spd } else { 0.0 }, spd_max)).collect();
        self.alt_max = alt_max;
        self.spd_max = spd_max;
        // The last safe pull-up: the last sample before the crash with no ground warning, after
        // which the warnings never cleared.
        let mut safe = 255u8;
        for k in (0..N).rev() {
            if out[k].warn == 0 {
                if k + 1 < N {
                    safe = k as u8;
                }
                break;
            }
        }
        self.safe = safe;
        // Why: the worst descent, and what stopping it needed against what the ship could give.
        let worst = out.iter().filter(|s| s.vsi.is_finite() && s.alt > 1.0).min_by(|a, b| a.vsi.total_cmp(&b.vsi));
        let impact = out.last().map(|s| s.spd).filter(|v| v.is_finite()).unwrap_or(0.0);
        let (c1, c2) = match worst {
            Some(w) if w.vsi < -8.0 => {
                let grav = if w.grav.is_finite() { w.grav } else { 1.0 };
                let need = w.vsi * w.vsi / (2.0 * w.alt.max(1.0)) / 9.81 + grav;
                let c1 = format!("Sink rate hit {:.0} m/s at {:.0} m", -w.vsi, w.alt);
                let c2 = if w.brake.is_finite() && w.brake > 0.1 {
                    format!("Stopping needed {:.1} G; this ship gives about {:.1} G", need, w.brake)
                } else {
                    format!("Stopping needed {:.1} G", need)
                };
                (c1, c2)
            }
            _ => (format!("Hit at {:.0} m/s", impact), "No steep descent first: something in the way?".to_owned()),
        };
        self.cause = c1;
        self.cause2 = c2;
        self.at = if ship.is_empty() { format!("Crashed at {clock}") } else { format!("Crashed the {ship} at {clock}") };
        self.safe_row = match out.get(safe as usize) {
            Some(s) if safe != 255 => format!(
                "{:.0} m/s|{:.0} m|{}|{}",
                s.spd,
                s.alt,
                if s.shield.is_finite() { format!("{:.0}%", s.shield * 100.0) } else { "-".into() },
                ["None", "Too low", "Sink rate", "Pull up"][out[(safe as usize + 1).min(N - 1)].warn.min(3) as usize]
            ),
            _ => String::new(),
        };
        self.seq = self.seq.wrapping_add(1);
        self.last_at = Some(now);
        true
    }

    pub fn publish(&self, snap: &mut Snapshot) {
        if self.seq == 0 {
            return;
        }
        let st = |s: &str| if s.is_empty() { Value::Absent } else { Value::Str(truncate_utf8(s, 63).to_owned()) };
        snap.put(id::DBF_SEQ, Value::I32(self.seq));
        snap.put(id::DBF_ALT, st(&self.alt));
        snap.put(id::DBF_SPD, st(&self.spd));
        snap.put(id::DBF_ALT_MAX, Value::F32(self.alt_max));
        snap.put(id::DBF_SPD_MAX, Value::F32(self.spd_max));
        snap.put(id::DBF_SAFE, Value::U8(self.safe));
        snap.put(id::DBF_CAUSE, st(&self.cause));
        snap.put(id::DBF_CAUSE2, st(&self.cause2));
        snap.put(id::DBF_AT, st(&self.at));
        snap.put(id::DBF_SAFE_ROW, st(&self.safe_row));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_crash_after_a_steep_descent() {
        let mut d = Debrief::new();
        let t0 = Instant::now();
        for k in 0..100 {
            let t = t0 + Duration::from_millis(k * 200);
            let mut s = Snapshot::empty();
            let alt = 800.0 - k as f32 * 8.0;
            s.put(id::VEH_PRESENT, Value::Bool(true));
            s.put(id::RADAR_ALT, Value::F32(alt));
            s.put(id::SPEED, Value::F32(130.0));
            s.put(id::VSI, Value::F32(-40.0));
            s.put(id::GND_WARN, Value::U8(if alt < 250.0 { 3 } else if alt < 400.0 { 2 } else { 0 }));
            s.put(id::GND_BRAKE_G, Value::F32(1.8));
            s.put(id::GRAVITY, Value::F32(1.0));
            d.sample(&s, t);
        }
        let now = t0 + Duration::from_millis(100 * 200);
        let e = LogEvent::FatalCollision { utc_ms: 0, vehicle: "AEGS_Gladius_1".into(), part: String::new(), zone: String::new(), speed: 94.0, pilot: true };
        assert!(d.note_log(&e, 0, "21:47:03", now));
        let mut s = Snapshot::empty();
        d.publish(&mut s);
        let Value::Str(a) = s.get(id::DBF_ALT).clone() else { panic!() };
        assert_eq!(a.len(), 60);
        let Value::U8(safe) = s.get(id::DBF_SAFE).clone() else { panic!() };
        assert!(safe < 30, "{safe}");
        let Value::Str(c) = s.get(id::DBF_CAUSE).clone() else { panic!() };
        assert!(c.starts_with("Sink rate hit 40 m/s"), "{c}");
        // The destruction line that follows doesn't make a second one.
        assert!(!d.note_log(&e, 0, "21:47:04", now + Duration::from_secs(1)));
    }
}
