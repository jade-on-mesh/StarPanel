//! Patch-day check: after a game patch, does everything StarScreen reads still work?
//!
//! Three sources can change with a patch: the telemetry's fields, the lines in Game.log, and the
//! game files (Data.p4k). For each patch (told apart by Data.p4k's size and date) the bridge
//! remembers which Game.log line kinds it has seen; once you've played a while on a new patch, a
//! kind that showed up on the last patch but not on this one is reported, as are telemetry fields
//! that never arrive while you fly and game files that couldn't be read. Kept in
//! `patch_check.json` in StarScreen's data folder.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::fields_gen::id;
use crate::gamelog::LogEvent;
use crate::snapshot::Snapshot;
use crate::wire::{truncate_utf8, Value};

/// Game.log line kinds worth checking, with the words for the report.
const KINDS: &[(&str, &str)] = &[
    ("notice", "HUD notices (contracts, blueprints, money)"),
    ("join", "server joins"),
    ("objective", "contract objectives"),
    ("mission_end", "contract endings"),
    ("vehicle_destroyed", "ship destruction"),
    ("qt_arrived", "quantum arrivals"),
    ("shop", "shop purchases"),
];

/// Telemetry fields every flight should bring.
const FLIGHT_FIELDS: &[(u16, &str)] = &[(id::SPEED, "speed"), (id::HULL, "hull"), (id::QT_STATE, "quantum drive"), (id::H2_FUEL, "fuel"), (id::LOC_PLACE, "location")];

/// Play this long on a patch before missing log lines count.
const PLAY_BEFORE_JUDGING: Duration = Duration::from_secs(45 * 60);

#[derive(Default, Serialize, Deserialize)]
struct Book {
    /// Patch key -> line kinds seen on it.
    seen: BTreeMap<String, BTreeSet<String>>,
    /// Patch keys in the order they were first met.
    order: Vec<String>,
}

pub struct PatchCheck {
    file: PathBuf,
    book: Book,
    patch: String,
    played: Duration,
    last_tick: Option<Instant>,
    flown: Duration,
    fields_seen: BTreeSet<u16>,
    pub ok: u8,
    pub text: String,
}

fn kind_of(e: &LogEvent) -> Option<&'static str> {
    Some(match e {
        LogEvent::Notice { .. } => "notice",
        LogEvent::JoinPu { .. } => "join",
        LogEvent::Objective { .. } => "objective",
        LogEvent::MissionEnd { .. } => "mission_end",
        LogEvent::VehicleDestroyed { .. } => "vehicle_destroyed",
        LogEvent::QtArrived { .. } => "qt_arrived",
        LogEvent::ShopBuy { .. } | LogEvent::ShopResult { .. } => "shop",
        _ => return None,
    })
}

impl PatchCheck {
    pub fn new(data_dir: &Path) -> PatchCheck {
        let file = data_dir.join("patch_check.json");
        let book = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        PatchCheck { file, book, patch: String::new(), played: Duration::ZERO, last_tick: None, flown: Duration::ZERO, fields_seen: BTreeSet::new(), ok: 0, text: String::new() }
    }

    fn save(&self) {
        if let Some(d) = self.file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(j) = serde_json::to_vec_pretty(&self.book) {
            let _ = std::fs::write(&self.file, j);
        }
    }

    /// The patch in use (Data.p4k's key), once the game files are found.
    pub fn set_patch(&mut self, key: &str) {
        if key.is_empty() || key == self.patch {
            return;
        }
        self.patch = key.to_owned();
        if !self.book.order.iter().any(|k| k == key) {
            self.book.order.push(key.to_owned());
            if self.book.order.len() > 6 {
                let old = self.book.order.remove(0);
                self.book.seen.remove(&old);
            }
            self.save();
        }
    }

    pub fn note_log(&mut self, e: &LogEvent) {
        let (Some(k), false) = (kind_of(e), self.patch.is_empty()) else { return };
        if self.book.seen.entry(self.patch.clone()).or_default().insert(k.to_owned()) {
            self.save();
        }
    }

    /// Every frame: counts play and flight time, notes the fields seen, and makes the verdict.
    pub fn apply(&mut self, snap: &mut Snapshot, game_live: bool, game_files_ok: Option<bool>, now: Instant) {
        let dt = self.last_tick.map_or(Duration::ZERO, |t| now.duration_since(t).min(Duration::from_secs(2)));
        self.last_tick = Some(now);
        if game_live {
            self.played += dt;
            if matches!(snap.get(id::VEH_PRESENT), Value::Bool(true)) {
                self.flown += dt;
                for (f, _) in FLIGHT_FIELDS {
                    if !matches!(snap.get(*f), Value::Absent) {
                        self.fields_seen.insert(*f);
                    }
                }
            }
        }
        let mut problems: Vec<String> = Vec::new();
        if game_files_ok == Some(false) {
            problems.push("Game files: this patch's Data.p4k couldn't be read".into());
        }
        if self.flown >= Duration::from_secs(120) {
            let missing: Vec<&str> = FLIGHT_FIELDS.iter().filter(|(f, _)| !self.fields_seen.contains(f)).map(|(_, n)| *n).collect();
            if !missing.is_empty() {
                problems.push(format!("Telemetry: no {} while flying", missing.join(", ")));
            }
        }
        if self.played >= PLAY_BEFORE_JUDGING && !self.patch.is_empty() {
            let pos = self.book.order.iter().position(|k| *k == self.patch);
            let prev = pos.and_then(|p| p.checked_sub(1)).and_then(|p| self.book.order.get(p)).and_then(|k| self.book.seen.get(k));
            let now_seen = self.book.seen.get(&self.patch);
            if let Some(prev) = prev {
                let gone: Vec<&str> = KINDS.iter().filter(|(k, _)| prev.contains(*k) && !now_seen.is_some_and(|s| s.contains(*k))).map(|(_, w)| *w).collect();
                if !gone.is_empty() {
                    problems.push(format!("Game.log: no {} since the patch", gone.join(", ")));
                }
            }
        }
        let judged = self.played >= Duration::from_secs(10 * 60) || !problems.is_empty();
        self.ok = if !problems.is_empty() { 2 } else if judged { 1 } else { 0 };
        self.text = if problems.is_empty() {
            if judged { "Everything StarScreen reads works on this patch".into() } else { "Checking this patch while you play".into() }
        } else {
            problems.join("; ")
        };
        snap.put(id::PATCH_OK, Value::U8(self.ok));
        snap.put(id::PATCH_TEXT, Value::Str(truncate_utf8(&self.text, 63).to_owned()));
    }
}

/// What the app shows.
pub static STATUS: std::sync::LazyLock<std::sync::Mutex<(u8, String)>> = std::sync::LazyLock::new(|| std::sync::Mutex::new((0, String::new())));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_line_kind_gone_after_a_patch() {
        let dir = std::env::temp_dir().join(format!("ss-patch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut c = PatchCheck::new(&dir);
        c.set_patch("100:1");
        c.note_log(&LogEvent::QtArrived { utc_ms: 0 });
        c.note_log(&LogEvent::JoinPu { utc_ms: 0, shard: "x".into() });
        // A new patch: joins still come, quantum arrivals don't.
        let mut c = PatchCheck::new(&dir);
        c.set_patch("200:2");
        c.note_log(&LogEvent::JoinPu { utc_ms: 0, shard: "x".into() });
        let mut s = Snapshot::empty();
        let t0 = Instant::now();
        c.apply(&mut s, true, Some(true), t0);
        assert_eq!(c.ok, 0);
        let mut t = t0;
        for _ in 0..(46 * 60 / 2) {
            t += Duration::from_secs(2);
            c.apply(&mut s, true, Some(true), t);
        }
        assert_eq!(c.ok, 2);
        assert!(c.text.contains("no quantum arrivals since the patch"), "{}", c.text);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
