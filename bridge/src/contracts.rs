//! Contract planner: your accepted contracts, ranked by what they pay for your time.
//!
//! The game doesn't say what a contract pays until it's done, so the planner learns it: when a
//! contract completes, the aUEC that arrives in the next minute is its pay, and the time since you
//! accepted it is how long it took. Both are kept per contract title (`contract_pay.json` in
//! StarScreen's data folder) and averaged over the times you've done it. Contracts you haven't done
//! before still show their blueprint odds (from your game files) and time left.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::{truncate_utf8, Value};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Learned {
    pub pay: f64,
    pub minutes: f64,
    pub n: u32,
}

pub struct Planner {
    file: PathBuf,
    learned: HashMap<String, Learned>,
    since: HashMap<String, Instant>,
    msn_prev: Option<i32>,
    pending: Option<(String, i64, Instant, f64)>, // title, aUEC before, when completed, minutes taken
    uec_prev: Option<i64>,
    seq: i32,
    last: Vec<String>,
}

fn key(title: &str) -> String {
    title.trim().to_lowercase()
}

impl Planner {
    pub fn new(data_dir: &Path) -> Planner {
        let file = data_dir.join("contract_pay.json");
        let learned = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Planner { file, learned, since: HashMap::new(), msn_prev: None, pending: None, uec_prev: None, seq: 0, last: Vec::new() }
    }

    fn save(&self) {
        if let Some(d) = self.file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(j) = serde_json::to_vec_pretty(&self.learned) {
            let _ = std::fs::write(&self.file, j);
        }
    }

    fn learn(&mut self, title: &str, pay: f64, minutes: f64) {
        let e = self.learned.entry(key(title)).or_default();
        let n = e.n as f64;
        e.pay = (e.pay * n + pay) / (n + 1.0);
        if minutes > 0.5 {
            e.minutes = if e.minutes > 0.0 { (e.minutes * n + minutes) / (n + 1.0) } else { minutes };
        }
        e.n += 1;
        self.save();
    }

    pub fn learned(&self, title: &str) -> Option<Learned> {
        self.learned.get(&key(title)).copied()
    }

    /// Every frame. `open` are the titles of the contracts you have (from Game.log); `bp` gives a
    /// contract's chance of a new blueprint, in percent.
    pub fn apply(&mut self, snap: &mut Snapshot, open: &[String], bp: &dyn Fn(&str) -> Option<u32>, now: Instant) {
        let uec = match snap.get(id::UEC) {
            Value::I64(v) => Some(*v),
            _ => None,
        };
        for t in open {
            self.since.entry(key(t)).or_insert(now);
        }
        // A completion: wait for the pay to arrive.
        let seq = match snap.get(id::MSN_SEQ) {
            Value::I32(v) => Some(*v),
            _ => None,
        };
        if let (Some(s), Some(p)) = (seq, self.msn_prev) {
            if s != p {
                if let Value::Str(last) = snap.get(id::MSN_LAST) {
                    if let Some(title) = last.strip_prefix("Complete|") {
                        let mins = self.since.remove(&key(title)).map_or(0.0, |t| now.duration_since(t).as_secs_f64() / 60.0);
                        if let Some(u) = self.uec_prev.or(uec) {
                            self.pending = Some((title.to_owned(), u, now, mins));
                        }
                    } else if let Some((_, title)) = last.split_once('|') {
                        self.since.remove(&key(title));
                    }
                }
            }
        }
        self.msn_prev = seq.or(self.msn_prev);
        if let Some((title, u0, at, mins)) = self.pending.clone() {
            let waited = now.duration_since(at).as_secs();
            match uec {
                Some(u) if u > u0 && waited >= 3 => {
                    self.learn(&title, (u - u0) as f64, mins);
                    self.pending = None;
                }
                _ if waited > 90 => self.pending = None,
                _ => {}
            }
        }
        self.uec_prev = uec;

        // The ranking.
        let tracked = match snap.get(id::CONTRACT_TITLE) {
            Value::Str(s) => s.clone(),
            _ => String::new(),
        };
        let ends = match snap.get(id::CONTRACT_ENDS_MS) {
            Value::I64(v) => Some(*v),
            _ => None,
        };
        let game_ms = match snap.get(id::GAME_TIME_MS) {
            Value::I64(v) => Some(*v),
            _ => None,
        };
        let mut rows: Vec<(f64, String)> = open
            .iter()
            .map(|t| {
                let l = self.learned(t);
                let pct = bp(t);
                let per_min = l.filter(|l| l.minutes > 0.5).map(|l| l.pay / l.minutes);
                let mut note = Vec::new();
                if key(t) == key(&tracked) {
                    if let (Some(e), Some(g)) = (ends, game_ms) {
                        let left = (e - g) / 60_000;
                        note.push(if left >= 0 { format!("{left} min left") } else { "late".into() });
                    } else {
                        note.push("tracked".into());
                    }
                }
                if l.is_none() {
                    note.push("new to you".into());
                } else if let Some(l) = l {
                    note.push(format!("done {}x", l.n));
                }
                let score = per_min.unwrap_or(0.0) + pct.unwrap_or(0) as f64 * 8.0;
                let line = format!(
                    "{}|{}|{}|{}|{}|{}",
                    truncate_utf8(&t.replace('|', "/"), 28),
                    l.map_or(String::new(), |l| format!("{:.0}", l.pay)),
                    l.filter(|l| l.minutes > 0.5).map_or(String::new(), |l| format!("{:.0}", l.minutes)),
                    per_min.map_or(String::new(), |v| format!("{v:.0}")),
                    pct.map_or(String::new(), |p| p.to_string()),
                    note.join(", ")
                );
                (score, truncate_utf8(&line, 63).to_owned())
            })
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        let lines: Vec<String> = rows.into_iter().take(4).map(|r| r.1).collect();
        if lines != self.last {
            self.seq = self.seq.wrapping_add(1);
            self.last = lines;
        }
        snap.put(id::CON_SEQ, Value::I32(self.seq));
        for (i, f) in [id::CON0, id::CON1, id::CON2, id::CON3].into_iter().enumerate() {
            snap.put(f, self.last.get(i).cloned().map_or(Value::Absent, Value::Str));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn learns_pay_and_time_then_ranks() {
        let dir = std::env::temp_dir().join(format!("ss-contracts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = Planner::new(&dir);
        let t0 = Instant::now();
        let open = vec!["Bounty: ERT".to_owned(), "Haul: Medical Supplies".to_owned()];
        let mut s = Snapshot::empty();
        s.put(id::UEC, Value::I64(1000));
        s.put(id::MSN_SEQ, Value::I32(0));
        p.apply(&mut s, &open, &|_| None, t0);
        // The bounty completes 14 minutes later, and 48,500 arrives.
        s.put(id::MSN_SEQ, Value::I32(1));
        s.put(id::MSN_LAST, Value::Str("Complete|Bounty: ERT".into()));
        p.apply(&mut s, &open[1..], &|_| None, t0 + Duration::from_secs(14 * 60));
        s.put(id::UEC, Value::I64(49500));
        p.apply(&mut s, &open[1..], &|_| None, t0 + Duration::from_secs(14 * 60 + 5));
        let l = p.learned("bounty: ert").unwrap();
        assert_eq!((l.pay, l.minutes.round(), l.n), (48500.0, 14.0, 1));
        // Offered again: it ranks first, with its pay per minute.
        p.apply(&mut s, &open, &|t| (t.starts_with("Haul")).then_some(5), t0 + Duration::from_secs(900));
        let Value::Str(c0) = s.get(id::CON0).clone() else { panic!() };
        assert!(c0.starts_with("Bounty: ERT|48500|14|3464|"), "{c0}");
        let Value::Str(c1) = s.get(id::CON1).clone() else { panic!() };
        assert!(c1.contains("|5|new to you"), "{c1}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
