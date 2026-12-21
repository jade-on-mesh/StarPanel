//! One threat level for everything you're facing (calm, alert, danger), with what makes it so, and
//! how long your air and body temperature last while they run down.
//!
//! Danger: a missile locked on or incoming, shields down while you're being hit, hull or health
//! critical, or air or body temperature about to run out. Alert: a radar lock, hits, low shields or
//! hull, health falling, fuel, food or water at 15% or less, or air or temperature heading the wrong
//! way. The panels draw a hazard stripe and sound a tone only when the level rises.

use std::collections::VecDeque;
use std::time::Instant;

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::{truncate_utf8, Value};

/// Body temperature limits for the time-left countdown, °C: past these the game starts to hurt you.
pub const TOO_COLD: f32 = 35.0;
pub const TOO_HOT: f32 = 39.5;
/// The slope is taken over this long.
const WINDOW_S: f32 = 30.0;

#[derive(Default)]
pub struct Threat {
    o2: VecDeque<(Instant, f32)>,
    temp: VecDeque<(Instant, f32)>,
    /// Danger holds this long after its cause goes, so a flickering lock doesn't flap the level.
    hold_danger: Option<Instant>,
    hold_alert: Option<Instant>,
}

fn f(s: &Snapshot, k: u16) -> Option<f32> {
    match s.get(k) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn u(s: &Snapshot, k: u16) -> u8 {
    match s.get(k) {
        Value::U8(v) => *v,
        _ => 0,
    }
}
fn b(s: &Snapshot, k: u16) -> bool {
    matches!(s.get(k), Value::Bool(true))
}

/// Seconds until a value falling (or rising) at its recent rate reaches `limit`, if it's heading there.
fn time_to(h: &VecDeque<(Instant, f32)>, limit: f32) -> Option<f32> {
    let (t0, v0) = *h.front()?;
    let (t1, v1) = *h.back()?;
    let dt = t1.duration_since(t0).as_secs_f32();
    if dt < 8.0 {
        return None;
    }
    let rate = (v1 - v0) / dt;
    if rate.abs() < 1e-6 || (limit - v1) / rate <= 0.0 {
        return None;
    }
    Some(((limit - v1) / rate).max(0.0))
}

fn push(h: &mut VecDeque<(Instant, f32)>, now: Instant, v: Option<f32>) {
    match v {
        Some(v) => {
            h.push_back((now, v));
            while h.front().is_some_and(|(t, _)| now.duration_since(*t).as_secs_f32() > WINDOW_S) {
                h.pop_front();
            }
        }
        None => h.clear(),
    }
}

impl Threat {
    pub fn apply(&mut self, snap: &mut Snapshot, now: Instant) {
        let actor = b(snap, id::ACTOR_PRESENT);
        let in_ship = b(snap, id::VEH_PRESENT);
        let dead = f(snap, id::HP).is_some_and(|h| h <= 0.0);

        // Time left on air and body temperature.
        push(&mut self.o2, now, f(snap, id::O2).filter(|_| actor && !dead));
        push(&mut self.temp, now, f(snap, id::BODY_TEMP).filter(|_| actor && !dead));
        let o2_left = time_to(&self.o2, 0.0).filter(|_| self.o2.back().is_some_and(|(_, v)| *v < 0.999));
        let (temp_left, heading) = match (time_to(&self.temp, TOO_COLD), time_to(&self.temp, TOO_HOT)) {
            (Some(c), _) => (Some(c), 1u8),
            (_, Some(h)) => (Some(h), 2u8),
            _ => (None, 0u8),
        };
        snap.put(id::O2_LEFT_S, o2_left.map_or(Value::Absent, Value::F32));
        snap.put(id::TEMP_LEFT_S, temp_left.map_or(Value::Absent, Value::F32));
        snap.put(id::TEMP_HEADING, if temp_left.is_some() { Value::U8(heading) } else { Value::Absent });

        if !actor || dead {
            self.hold_danger = None;
            self.hold_alert = None;
            snap.put(id::THREAT_LEVEL, Value::U8(0));
            snap.put(id::THREAT_WHY, Value::Str(String::new()));
            return;
        }

        let mut danger: Vec<String> = Vec::new();
        let mut alert: Vec<String> = Vec::new();
        let ann = |k| u(snap, k);
        // Annunciators: 3/4 minor, 5/6 major.
        if in_ship {
            if matches!(ann(id::ANN_MISL), 3..=6) {
                danger.push("Missile lock".into());
            }
            if matches!(ann(id::ANN_RADR), 3..=6) {
                alert.push("Radar lock".into());
            }
            let hits = matches!(s_i(snap, id::THR_HITS), Some(n) if n > 0) && f(snap, id::THR_RATE).is_some_and(|r| r > 0.1);
            if hits {
                alert.push("Under fire".into());
            }
            let shield = f(snap, id::SHIELD_LEVEL).filter(|_| b(snap, id::PWR_SHIELD_GEN));
            if let Some(sh) = shield {
                if sh < 0.05 && hits {
                    danger.push("Shields down".into());
                } else if sh < 0.3 {
                    alert.push(format!("Shields {:.0}%", sh * 100.0));
                }
            }
            if let Some(h) = f(snap, id::HULL) {
                if h < 0.25 {
                    danger.push(format!("Hull {:.0}%", h * 100.0));
                } else if h < 0.6 {
                    alert.push(format!("Hull {:.0}%", h * 100.0));
                }
            }
            let powered = !matches!(snap.get(id::PWR_PLANTS), Value::Bool(false));
            if powered && !matches!(snap.get(id::PWR_ENGINES), Value::Bool(false)) {
                if let Some(h2) = f(snap, id::H2_FUEL).filter(|v| *v <= 0.15) {
                    alert.push(format!("Hydrogen {:.0}%", h2 * 100.0));
                }
            }
        }
        if let Some(hp) = f(snap, id::HP) {
            if hp < 0.3 {
                danger.push(format!("Health {:.0}%", hp * 100.0));
            } else if hp < 0.6 {
                alert.push(format!("Health {:.0}%", hp * 100.0));
            }
        }
        if let Some(s) = o2_left {
            if s < 60.0 {
                danger.push(format!("Air for {:.0} s", s));
            } else if s < 600.0 {
                alert.push(format!("Air for {} min", (s / 60.0).round()));
            }
        }
        if let Some(s) = temp_left {
            let what = if heading == 1 { "Too cold" } else { "Too hot" };
            if s < 60.0 {
                danger.push(format!("{what} in {:.0} s", s));
            } else if s < 600.0 {
                alert.push(format!("{what} in {} min", (s / 60.0).round()));
            }
        }
        for (k, name) in [(id::HUNGER, "Food"), (id::THIRST, "Water")] {
            if let Some(v) = f(snap, k).filter(|v| *v <= 0.15) {
                alert.push(format!("{name} {:.0}%", v * 100.0));
            }
        }

        // Hold a level a few seconds after its cause goes.
        if !danger.is_empty() {
            self.hold_danger = Some(now);
        }
        if !alert.is_empty() {
            self.hold_alert = Some(now);
        }
        let held = |t: Option<Instant>, s: f32| t.is_some_and(|t| now.duration_since(t).as_secs_f32() < s);
        let level = if !danger.is_empty() || held(self.hold_danger, 4.0) {
            2
        } else if !alert.is_empty() || held(self.hold_alert, 3.0) {
            1
        } else {
            0
        };
        let mut why: Vec<String> = danger;
        why.extend(alert);
        snap.put(id::THREAT_LEVEL, Value::U8(level));
        snap.put(id::THREAT_WHY, Value::Str(truncate_utf8(&why.join(" · "), 63).to_owned()));
    }
}

fn s_i(s: &Snapshot, k: u16) -> Option<i32> {
    match s.get(k) {
        Value::I32(v) => Some(*v),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn base() -> Snapshot {
        let mut s = Snapshot::empty();
        s.put(id::ACTOR_PRESENT, Value::Bool(true));
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::HP, Value::F32(1.0));
        s
    }

    #[test]
    fn calm_alert_danger() {
        let mut t = Threat::default();
        let t0 = Instant::now();
        let mut s = base();
        t.apply(&mut s, t0);
        assert_eq!(s.get(id::THREAT_LEVEL), &Value::U8(0));
        s.put(id::ANN_RADR, Value::U8(4));
        t.apply(&mut s, t0 + Duration::from_secs(1));
        assert_eq!(s.get(id::THREAT_LEVEL), &Value::U8(1));
        s.put(id::ANN_MISL, Value::U8(6));
        s.put(id::HULL, Value::F32(0.55));
        t.apply(&mut s, t0 + Duration::from_secs(2));
        assert_eq!(s.get(id::THREAT_LEVEL), &Value::U8(2));
        assert_eq!(s.get(id::THREAT_WHY), &Value::Str("Missile lock · Radar lock · Hull 55%".into()));
        // The lock breaks: danger holds 4 s, then alert (radar, hull) remains.
        s.put(id::ANN_MISL, Value::U8(1));
        t.apply(&mut s, t0 + Duration::from_secs(3));
        assert_eq!(s.get(id::THREAT_LEVEL), &Value::U8(2));
        t.apply(&mut s, t0 + Duration::from_secs(8));
        assert_eq!(s.get(id::THREAT_LEVEL), &Value::U8(1));
    }

    #[test]
    fn air_running_out() {
        let mut t = Threat::default();
        let t0 = Instant::now();
        let mut s = base();
        s.put(id::VEH_PRESENT, Value::Bool(false));
        for k in 0..=20 {
            s.put(id::O2, Value::F32(0.5 - k as f32 * 0.01));
            t.apply(&mut s, t0 + Duration::from_secs(k));
        }
        // 0.30 left, falling 0.01 a second: 30 s.
        let Value::F32(left) = s.get(id::O2_LEFT_S).clone() else { panic!() };
        assert!((left - 30.0).abs() < 0.5, "{left}");
        assert_eq!(s.get(id::THREAT_LEVEL), &Value::U8(2));
    }

    #[test]
    fn getting_cold() {
        let mut t = Threat::default();
        let t0 = Instant::now();
        let mut s = base();
        for k in 0..=20 {
            s.put(id::BODY_TEMP, Value::F32(37.0 - k as f32 * 0.01));
            t.apply(&mut s, t0 + Duration::from_secs(k));
        }
        assert_eq!(s.get(id::TEMP_HEADING), &Value::U8(1));
        let Value::F32(left) = s.get(id::TEMP_LEFT_S).clone() else { panic!() };
        assert!((left - 180.0).abs() < 2.0, "{left}");
    }
}
