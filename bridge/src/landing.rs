//! Approach and landing guide (2.0): from the game's radar altitude, vertical speed, gear and
//! "landed" readings only (the game says nothing of where the pad is, so there's no glide slope
//! to a pad). On the way down it gives the sink rate to aim for at this height and the time to
//! the ground; at each touchdown it grades the landing by how fast it came down and keeps the
//! last few, with where, in landings.json in StarScreen's folder.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

/// Below this the approach is on.
const APPROACH_M: f32 = 300.0;
const KEEP: usize = 20;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Landing {
    pub at: u64,
    pub ship: String,
    pub place: String,
    pub sink: f32,
    pub grade: String,
    pub note: String,
}

pub struct Guide {
    file: PathBuf,
    /// Vertical speed of the last second and a half, to read the sink rate at touchdown (the
    /// game reports 0 once landed).
    recent: VecDeque<(Instant, f32, f32)>,
    was_landed: Option<bool>,
    gear_down: bool,
    in_approach: bool,
    seq: i32,
    last: Option<Landing>,
    pub log: Vec<Landing>,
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

fn text(s: &Snapshot, i: u16) -> String {
    match s.get(i) {
        Value::Str(v) => v.clone(),
        _ => String::new(),
    }
}

/// The sink rate to aim for at a height: about a tenth of the height a second, between 1 m/s
/// near the ground and 15 m/s higher up.
pub fn target_sink(alt: f32) -> f32 {
    (alt / 10.0).clamp(1.0, 15.0)
}

/// A touchdown's grade from its sink rate (m/s) and whether the gear was down.
pub fn grade(sink: f32, gear_down: bool) -> (&'static str, &'static str) {
    if !gear_down {
        return ("D", "gear up");
    }
    match sink {
        s if s < 1.5 => ("A", "smooth"),
        s if s < 3.0 => ("B", "firm"),
        s if s < 5.0 => ("C", "hard"),
        _ => ("D", "very hard"),
    }
}

impl Guide {
    pub fn new(data_dir: &Path) -> Guide {
        let file = data_dir.join("landings.json");
        let log: Vec<Landing> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Guide { file, recent: VecDeque::new(), was_landed: None, gear_down: false, in_approach: false, seq: 0, last: None, log }
    }

    pub fn tick(&mut self, live: &Snapshot, now: Instant) {
        let in_ship = b(live, id::VEH_PRESENT) == Some(true) && matches!(live.get(id::LOCOMOTION), Value::U8(3));
        if !in_ship {
            self.was_landed = None;
            self.recent.clear();
            self.in_approach = false;
            return;
        }
        let alt = f(live, id::RADAR_ALT);
        let vsi = f(live, id::VSI);
        let landed = b(live, id::LANDED);
        // Deployed (3), or still coming down (2) when it touches.
        self.gear_down = matches!(live.get(id::GEAR), Value::U8(2 | 3));
        if let (Some(v), Some(a)) = (vsi, alt) {
            self.recent.push_back((now, v, a));
        }
        while self.recent.front().is_some_and(|(t, _, _)| now.duration_since(*t) > Duration::from_millis(1500)) {
            self.recent.pop_front();
        }
        self.in_approach = landed == Some(false) && alt.is_some_and(|a| a > 0.0 && a < APPROACH_M) && vsi.is_some_and(|v| v < -0.3);
        if let Some(l) = landed {
            // Touchdown: the fastest it was coming down in its last moments in the air, close to
            // the ground (from the last 1.5 s, below 15 m).
            if self.was_landed == Some(false) && l {
                let sink = self.recent.iter().filter(|(_, _, a)| *a < 15.0).map(|(_, v, _)| -*v).fold(0.0f32, f32::max);
                let (g, note) = grade(sink, self.gear_down);
                let place = [id::LOC_PLACE, id::LOC_L4, id::LOC_L3, id::LOC_BODY].iter().map(|i| text(live, *i)).find(|s| !s.is_empty()).unwrap_or_default();
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let e = Landing { at, ship: text(live, id::VEH_NAME), place, sink, grade: g.into(), note: note.into() };
                tracing::info!(grade = g, sink = format!("{sink:.1}"), "landing");
                self.seq = self.seq.wrapping_add(1).max(1);
                self.log.insert(0, e.clone());
                self.log.truncate(KEEP);
                if let Ok(t) = serde_json::to_string_pretty(&self.log) {
                    let _ = std::fs::write(&self.file, t);
                }
                self.last = Some(e);
                self.recent.clear();
            }
            self.was_landed = Some(l);
        }
    }

    pub fn publish(&self, live: &Snapshot, snap: &mut Snapshot) {
        snap.put(id::APPR_ON, Value::Bool(self.in_approach));
        if self.in_approach {
            let alt = f(live, id::RADAR_ALT).unwrap_or(0.0);
            let sink = -f(live, id::VSI).unwrap_or(0.0);
            snap.put(id::APPR_TARGET_SINK, Value::F32(target_sink(alt)));
            snap.put(id::APPR_TTI, if sink > 0.1 { Value::F32(alt / sink) } else { Value::Absent });
        } else {
            snap.put(id::APPR_TARGET_SINK, Value::Absent);
            snap.put(id::APPR_TTI, Value::Absent);
        }
        if let Some(l) = &self.last {
            snap.put(id::LAND_SEQ, Value::I32(self.seq));
            snap.put(id::LAND_GRADE, Value::Str(l.grade.clone()));
            snap.put(id::LAND_SINK, Value::F32(l.sink));
            snap.put(id::LAND_NOTE, Value::Str(l.note.clone()));
        }
        for (k, fid) in [id::LAND_LAST0, id::LAND_LAST1, id::LAND_LAST2].into_iter().enumerate() {
            let v = self.log.get(k).map_or(Value::Absent, |l| {
                let where_ = if l.place.is_empty() { "Somewhere" } else { &l.place };
                Value::Str(crate::wire::truncate_utf8(&format!("{}|{:.1}|{}", where_.replace('|', " "), l.sink, l.grade), 63).to_owned())
            });
            snap.put(fid, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(alt: f32, vsi: f32, landed: bool, gear: bool) -> Snapshot {
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::LOCOMOTION, Value::U8(3));
        s.put(id::RADAR_ALT, Value::F32(alt));
        s.put(id::VSI, Value::F32(vsi));
        s.put(id::LANDED, Value::Bool(landed));
        s.put(id::GEAR, Value::U8(if gear { 3 } else { 1 }));
        s.put(id::LOC_PLACE, Value::Str("Pad 04".into()));
        s
    }

    #[test]
    fn grades() {
        assert_eq!(grade(1.0, true).0, "A");
        assert_eq!(grade(2.0, true).0, "B");
        assert_eq!(grade(4.0, true).0, "C");
        assert_eq!(grade(8.0, true).0, "D");
        assert_eq!(grade(0.5, false), ("D", "gear up"));
        assert_eq!(target_sink(500.0), 15.0);
        assert_eq!(target_sink(5.0), 1.0);
    }

    #[test]
    fn a_landing_is_graded_and_kept() {
        let dd = std::env::temp_dir().join(format!("land{}", std::process::id()));
        std::fs::create_dir_all(&dd).unwrap();
        let mut g = Guide::new(&dd);
        let t0 = Instant::now();
        let mut out = Snapshot::empty();
        // Coming down: 120 m at 6 m/s, slowing to 2.2 m/s at 3 m, then on the ground (0 m/s).
        for (k, (alt, vsi)) in [(120.0, -6.0), (60.0, -5.0), (20.0, -3.0), (8.0, -2.5), (3.0, -2.2)].iter().enumerate() {
            g.tick(&snap(*alt, *vsi, false, true), t0 + Duration::from_millis(300 * k as u64));
        }
        g.publish(&snap(3.0, -2.2, false, true), &mut out);
        assert!(matches!(out.get(id::APPR_ON), Value::Bool(true)));
        g.tick(&snap(0.5, 0.0, true, true), t0 + Duration::from_millis(1600));
        g.publish(&snap(0.5, 0.0, true, true), &mut out);
        assert!(matches!(out.get(id::APPR_ON), Value::Bool(false)));
        assert!(matches!(out.get(id::LAND_GRADE), Value::Str(s) if s == "B"), "{:?}", out.get(id::LAND_GRADE));
        assert!(matches!(out.get(id::LAND_LAST0), Value::Str(s) if s.starts_with("Pad 04|2.5|B")), "{:?}", out.get(id::LAND_LAST0));
        // Kept on disk.
        let again = Guide::new(&dd);
        assert_eq!(again.log.len(), 1);
    }
}
