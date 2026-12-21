//! Combat picture for 1.0: lasting damage per side for the living hologram, the incoming-fire
//! board, names from Game.log, the ship's wreck state, and the hit that sweeps across a panel wall.
//!
//! Everything here comes from this player's own telemetry and Game.log on this PC. The telemetry
//! has no contacts or targets, so the threat board shows where fire comes from and how hard, and
//! names only what Game.log names (who destroyed what).

use std::collections::VecDeque;
use std::time::Instant;

use crate::fields_gen::id;
use crate::gamelog::{self, LogEvent};
use crate::snapshot::Snapshot;
use crate::wire::{truncate_utf8, Value};

fn f(snap: &Snapshot, field: u16) -> Option<f32> {
    match snap.get(field) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn f4(snap: &Snapshot, field: u16) -> Vec<f32> {
    match snap.get(field) {
        Value::F32x4(v) => v.clone(),
        _ => Vec::new(),
    }
}
fn i(snap: &Snapshot, field: u16) -> Option<i32> {
    match snap.get(field) {
        Value::I32(v) => Some(*v),
        _ => None,
    }
}
fn b(snap: &Snapshot, field: u16) -> bool {
    matches!(snap.get(field), Value::Bool(true))
}

/// The app's "test sweep" button: the side (+1) of a pretend hit to sweep across the panel wall.
pub static WALL_TEST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// How long a fight lasts after the last hit.
const FIGHT_GAP_S: f32 = 45.0;
const WINDOW_S: f32 = 30.0;

#[derive(Default)]
pub struct Combat {
    scars: [f32; 4],
    hull_prev: Option<f32>,
    hit_seq_prev: Option<i32>,
    hits: VecDeque<(Instant, usize, f32)>, // when, side, strength
    fight_start: Option<Instant>,
    last_hit: Option<Instant>,
    fight_hits: i32,
    rate_prev: f32,
    trend: u8,
    trend_at: Option<Instant>,
    named: VecDeque<String>,
    wreck: u8,
    wall_seq: i32,
    wall_side: u8,
    ship_prev: String,
    pub mark: String,
}

/// The side a hit came from: the face that lost clearly more than any other. 4 when it can't be
/// told (hull hits with no shield, a bubble shield, or several faces falling alike), so nothing
/// names a side the shots didn't come from.
fn hit_side(faces: &[f32]) -> (usize, f32) {
    let mut v: Vec<(usize, f32)> = faces.iter().take(4).copied().enumerate().collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    match v.as_slice() {
        [(k, top), (_, second), ..] if *top >= 0.15 && *top >= second * 1.5 + 0.02 => (*k, *top),
        [(_, top), ..] => (4, *top),
        [] => (4, 0.0),
    }
}

impl Combat {
    pub fn new() -> Combat {
        Combat::default()
    }

    /// A Game.log event: names for the board, and whether your ship is disabled or destroyed.
    pub fn note_log(&mut self, e: &LogEvent, handle: &str, geid: u64, unix_s: i64) {
        let me = |n: &str| !n.is_empty() && !handle.is_empty() && n.eq_ignore_ascii_case(handle);
        match e {
            LogEvent::VehicleDestroyed { vehicle, cause, level, owner, reason, .. } => {
                let mine = geid != 0 && *owner == geid;
                let ship = gamelog::tidy_name(vehicle);
                if mine {
                    self.wreck = self.wreck.max((*level).min(2));
                    if !cause.is_empty() && !me(cause) && reason == "Combat" {
                        self.push_name(cause, &ship, if *level >= 2 { "destroyed you" } else { "disabled you" }, unix_s);
                    }
                } else if me(cause) {
                    self.push_name("You", &ship, if *level >= 2 { "destroyed" } else { "disabled" }, unix_s);
                } else if reason == "Combat" && !cause.is_empty() {
                    self.push_name(cause, &ship, if *level >= 2 { "destroyed a ship" } else { "disabled a ship" }, unix_s);
                }
            }
            LogEvent::ActorDeath { victim, killer, weapon, .. } => {
                if me(victim) && !killer.is_empty() && !me(killer) {
                    self.push_name(killer, &gamelog::tidy_weapon(weapon), "killed you", unix_s);
                } else if me(killer) && !me(victim) {
                    self.push_name(victim, "", "killed by you", unix_s);
                }
            }
            _ => {}
        }
    }

    fn push_name(&mut self, who: &str, ship: &str, what: &str, unix_s: i64) {
        let who = gamelog::tidy_name(who);
        self.named.retain(|l| !l.starts_with(&format!("{who}|")));
        self.named.push_front(format!("{who}|{ship}|{what}|{unix_s}"));
        self.named.truncate(4);
        if self.fight_start.is_none() {
            self.fight_start = Some(Instant::now());
        }
        self.last_hit = Some(Instant::now());
    }

    pub fn apply(&mut self, snap: &mut Snapshot, now: Instant) {
        let in_ship = b(snap, id::VEH_PRESENT);
        let ship = match snap.get(id::VEH_NAME) {
            Value::Str(s) => s.clone(),
            _ => String::new(),
        };
        if ship != self.ship_prev {
            // Another ship (or a claim of the same one): a whole, clean model.
            self.scars = [0.0; 4];
            self.wreck = 0;
            self.hull_prev = None;
            self.ship_prev = ship;
        }
        let faces = f4(snap, id::HIT_FACES);
        let hull = if in_ship { f(snap, id::HULL) } else { None };

        // Scars: hull lost goes to the sides that were being hit; repairs heal them all.
        if let (Some(h), Some(was)) = (hull, self.hull_prev) {
            let drop = was - h;
            if drop > 0.0005 {
                let sum: f32 = faces.iter().take(4).sum();
                for k in 0..4 {
                    let share = if sum > 0.05 { faces.get(k).copied().unwrap_or(0.0) / sum } else { 0.25 };
                    self.scars[k] = (self.scars[k] + drop * share * 4.0).min(1.0);
                }
            } else if drop < -0.002 {
                let heal = if h >= 0.995 { 1.0 } else { (-drop / (1.0 - was).max(0.01)).min(1.0) };
                for s in self.scars.iter_mut() {
                    *s *= 1.0 - heal;
                }
                if h >= 0.995 {
                    self.wreck = 0;
                }
            }
        }
        if hull.is_some() {
            self.hull_prev = hull;
        }

        // Incoming fire: every new hit, from the strongest side.
        let seq = i(snap, id::HIT_SEQ);
        if let (Some(s), Some(p)) = (seq, self.hit_seq_prev) {
            if s != p && in_ship {
                let (side, strength) = hit_side(&faces);
                self.hits.push_back((now, side, strength.max(0.2)));
                self.fight_hits += 1;
                if self.fight_start.is_none() {
                    self.fight_start = Some(now);
                }
                self.last_hit = Some(now);
                if side < 4 {
                    self.wall_seq = self.wall_seq.wrapping_add(1);
                    self.wall_side = side as u8;
                }
            }
        }
        self.hit_seq_prev = seq;
        while self.hits.front().is_some_and(|(t, _, _)| now.duration_since(*t).as_secs_f32() > WINDOW_S) {
            self.hits.pop_front();
        }
        if self.last_hit.is_some_and(|t| now.duration_since(t).as_secs_f32() > FIGHT_GAP_S) {
            self.fight_start = None;
            self.last_hit = None;
            self.fight_hits = 0;
            self.named.clear();
            self.mark.clear();
        }
        let test = WALL_TEST.swap(0, std::sync::atomic::Ordering::Relaxed);
        if test > 0 {
            self.wall_seq = self.wall_seq.wrapping_add(1);
            self.wall_side = test - 1;
        }
        let mut dir = [0f32; 4];
        for (t, side, st) in self.hits.iter().filter(|h| h.1 < 4) {
            let age = now.duration_since(*t).as_secs_f32() / WINDOW_S;
            dir[*side] += st * (1.0 - age);
        }
        let top = dir.iter().cloned().fold(0.0, f32::max).max(1.0);
        let dir: Vec<f32> = dir.iter().map(|v| v / top).collect();
        let rate = self.hits.len() as f32 * 60.0 / WINDOW_S;
        // The trend: compared every 5 s.
        if self.trend_at.is_none_or(|t| now.duration_since(t).as_secs_f32() >= 5.0) {
            self.trend = if self.hits.is_empty() {
                0
            } else if rate > self.rate_prev * 1.25 + 0.5 {
                3
            } else if rate < self.rate_prev * 0.75 - 0.5 {
                1
            } else {
                2
            };
            self.rate_prev = rate;
            self.trend_at = Some(now);
        }

        snap.put(id::HOLO_SCARS, if in_ship { Value::F32x4(self.scars.to_vec()) } else { Value::Absent });
        snap.put(id::HOLO_WRECK, Value::U8(self.wreck));
        snap.put(id::THR_DIR, Value::F32x4(dir));
        snap.put(id::THR_RATE, Value::F32(rate));
        snap.put(id::THR_TREND, Value::U8(self.trend));
        snap.put(id::THR_FIGHT_S, match self.fight_start {
            Some(t) => Value::F32(now.duration_since(t).as_secs_f32()),
            None => Value::Absent,
        });
        snap.put(id::THR_HITS, Value::I32(self.fight_hits));
        for (k, field) in [id::THR0, id::THR1, id::THR2, id::THR3].into_iter().enumerate() {
            snap.put(field, match self.named.get(k) {
                Some(l) => Value::Str(truncate_utf8(l, 63).to_owned()),
                None => Value::Absent,
            });
        }
        snap.put(id::THR_MARK, if self.mark.is_empty() { Value::Absent } else { Value::Str(truncate_utf8(&self.mark, 63).to_owned()) });
        snap.put(id::WALL_HIT_SEQ, Value::I32(self.wall_seq));
        snap.put(id::WALL_HIT_SIDE, Value::U8(self.wall_side));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ship(s: &mut Snapshot, hull: f32, faces: [f32; 4], seq: i32) {
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::VEH_NAME, Value::Str("Gladius".into()));
        s.put(id::HULL, Value::F32(hull));
        s.put(id::HIT_FACES, Value::F32x4(faces.to_vec()));
        s.put(id::HIT_SEQ, Value::I32(seq));
    }

    #[test]
    fn scars_go_where_the_hits_came_from_and_heal() {
        let mut c = Combat::new();
        let mut s = Snapshot::empty();
        let t = Instant::now();
        ship(&mut s, 1.0, [0.0; 4], 0);
        c.apply(&mut s, t);
        ship(&mut s, 0.8, [0.0, 0.0, 1.0, 0.0], 1);
        c.apply(&mut s, t);
        let Value::F32x4(sc) = s.get(id::HOLO_SCARS).clone() else { panic!() };
        assert!(sc[2] > 0.7 && sc[0] < 0.01, "{sc:?}");
        assert_eq!(s.get(id::THR_HITS), &Value::I32(1));
        assert_eq!(s.get(id::WALL_HIT_SIDE), &Value::U8(2));
        ship(&mut s, 1.0, [0.0; 4], 1);
        c.apply(&mut s, t);
        let Value::F32x4(sc) = s.get(id::HOLO_SCARS).clone() else { panic!() };
        assert!(sc[2] < 0.01, "{sc:?}");
    }

    #[test]
    fn names_from_the_log() {
        let mut c = Combat::new();
        let e = LogEvent::VehicleDestroyed { utc_ms: 0, vehicle: "AEGS_Gladius_123".into(), driver: String::new(), cause: "VoidKestrel".into(), level: 1, owner: 9, reason: "Combat".into() };
        c.note_log(&e, "Jade", 9, 100);
        let mut s = Snapshot::empty();
        c.apply(&mut s, Instant::now());
        assert_eq!(s.get(id::HOLO_WRECK), &Value::U8(1));
        let Value::Str(l) = s.get(id::THR0).clone() else { panic!() };
        assert!(l.starts_with("VoidKestrel|") && l.contains("disabled you"), "{l}");
    }
}
