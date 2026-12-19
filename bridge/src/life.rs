//! Whether the player is dead (the panels' KIA screen). The game says so with ACTOR_DEAD, but its
//! spawn/respawn event doesn't always come through, so the bridge also watches the telemetry for
//! signs of a new life, and sends the panels a respawn event of its own when it sees one.

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const SPAWN: u8 = 1;
const DEAD: u8 = 2;
const ENTER_SEAT: u8 = 3;
const LEAVE_SEAT: u8 = 4;
pub const RESPAWN: u8 = 5;

#[derive(Default)]
pub struct Life {
    dead: bool,
    /// What the telemetry looked like when the death came in, and what's been seen since.
    place_at_death: String,
    gone: bool,
    hp_zero: bool,
    pulse_zero: bool,
}

fn num(v: &Value) -> Option<f32> {
    match v {
        Value::F32(f) => Some(*f),
        Value::I32(i) => Some(*i as f32),
        Value::U8(u) => Some(f32::from(*u)),
        _ => None,
    }
}

impl Life {
    pub fn dead(&self) -> bool {
        self.dead
    }

    /// Takes one frame's game events and snapshot. Returns true when the player has come back to
    /// life without the game saying so: the caller then sends the panels a RESPAWN event.
    pub fn update(&mut self, events: &[u8], snap: &Snapshot) -> bool {
        let mut said_alive = false;
        for &e in events {
            match e {
                DEAD => {
                    *self = Life { dead: true, place_at_death: place(snap), ..Life::default() };
                    said_alive = false;
                }
                SPAWN | RESPAWN => {
                    self.dead = false;
                    said_alive = true;
                }
                ENTER_SEAT | LEAVE_SEAT => {
                    // Only a living player gets in or out of a seat; the panels don't count these.
                    if self.dead {
                        self.dead = false;
                        return true;
                    }
                }
                _ => {}
            }
        }
        if !self.dead || said_alive {
            return false;
        }
        let present = matches!(snap.get(id::ACTOR_PRESENT), Value::Bool(true));
        let hp = num(snap.get(id::HP));
        let pulse = num(snap.get(id::HEART_RATE));
        // Signs of the body after death: it leaves the world, or health or heart rate reads 0.
        if matches!(snap.get(id::ACTOR_PRESENT), Value::Bool(false)) {
            self.gone = true;
        }
        if hp.is_some_and(|h| h <= 0.0) {
            self.hp_zero = true;
        }
        if pulse.is_some_and(|p| p <= 0.0) {
            self.pulse_zero = true;
        }
        let here = place(snap);
        let alive = (self.gone && present)
            || (self.hp_zero && hp.is_some_and(|h| h > 0.0))
            || (self.pulse_zero && pulse.is_some_and(|p| p > 0.0))
            || (!here.is_empty() && !self.place_at_death.is_empty() && here != self.place_at_death);
        if alive {
            self.dead = false;
        }
        alive
    }
}

fn place(snap: &Snapshot) -> String {
    match snap.get(id::LOC_PLACE) {
        Value::Str(s) => s.clone(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(present: bool, hp: f32, pulse: f32, place: &str) -> Snapshot {
        let mut s = Snapshot::empty();
        s.put(id::ACTOR_PRESENT, Value::Bool(present));
        s.put(id::HP, Value::F32(hp));
        s.put(id::HEART_RATE, Value::F32(pulse));
        s.put(id::LOC_PLACE, Value::Str(place.into()));
        s
    }

    #[test]
    fn respawn_without_the_event_ends_kia() {
        let mut l = Life::default();
        assert!(!l.update(&[DEAD], &snap(true, 100.0, 60.0, "Delta")));
        assert!(l.dead());
        // The old values linger a moment: still dead.
        assert!(!l.update(&[], &snap(true, 100.0, 60.0, "Delta")));
        assert!(!l.update(&[], &snap(true, 0.0, 0.0, "Delta")));
        assert!(l.dead());
        // Back in the med bay at the same station.
        assert!(l.update(&[], &snap(true, 100.0, 60.0, "Delta")));
        assert!(!l.dead());
    }

    #[test]
    fn leaving_the_world_and_coming_back() {
        let mut l = Life::default();
        l.update(&[DEAD], &snap(true, 100.0, 60.0, "Delta"));
        assert!(!l.update(&[], &snap(false, 100.0, 60.0, "Delta")));
        assert!(l.update(&[], &snap(true, 100.0, 60.0, "Delta")));
    }

    #[test]
    fn waking_up_somewhere_else() {
        let mut l = Life::default();
        l.update(&[DEAD], &snap(true, 100.0, 60.0, "Delta"));
        assert!(l.update(&[], &snap(true, 100.0, 60.0, "Levski")));
    }

    #[test]
    fn the_game_saying_so_needs_nothing_extra() {
        let mut l = Life::default();
        l.update(&[DEAD], &snap(true, 0.0, 0.0, "Delta"));
        assert!(!l.update(&[RESPAWN], &snap(true, 100.0, 60.0, "Delta")));
        assert!(!l.dead());
    }

    #[test]
    fn getting_in_a_seat() {
        let mut l = Life::default();
        l.update(&[DEAD], &snap(true, 0.0, 0.0, "Delta"));
        assert!(l.update(&[ENTER_SEAT], &snap(true, 0.0, 0.0, "Delta")));
    }
}
