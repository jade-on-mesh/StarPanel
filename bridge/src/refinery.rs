//! Refinery orders and the rock signature helper.
//!
//! Orders: the game's log doesn't say when you place one, so you add them in the app (station,
//! ores, time left); StarScreen counts down, shows them on the OPS page and says when each is ready.
//! When Game.log mentions a finished refinery order, the soonest one there (or anywhere) is marked
//! ready too.
//!
//! Rock signatures: the number your scan shows is the rock's base signature times how many rocks
//! there are. Hand-mining deposits (3000) and ROC rocks (4000) come from the game's data as the
//! Star Citizen Wiki publishes it (scunpacked-data); other kinds can be added in
//! `<data folder>\mining.json` as [{"name": "...", "rs": 1234}].

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::{truncate_utf8, Value};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Order {
    pub id: u64,
    pub station: String,
    pub ores: String,
    #[serde(default)]
    pub note: String,
    /// Unix seconds when it's done.
    pub done_at: i64,
    /// Marked ready by Game.log before its time.
    #[serde(default)]
    pub ready: bool,
}

impl Order {
    pub fn left(&self, now: i64) -> i64 {
        if self.ready {
            0
        } else {
            (self.done_at - now).max(0)
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Book {
    pub orders: Vec<Order>,
    #[serde(skip)]
    told: Vec<u64>,
}

pub static BOOK: LazyLock<Mutex<Book>> = LazyLock::new(|| Mutex::new(Book::load()));

fn file() -> PathBuf {
    crate::paths::data_dir().join("refinery.json")
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

impl Book {
    fn load() -> Self {
        let mut b: Book = std::fs::read(file()).ok().and_then(|x| serde_json::from_slice(&x).ok()).unwrap_or_default();
        // Orders already done when StarScreen starts aren't announced again.
        let n = now();
        b.told = b.orders.iter().filter(|o| o.left(n) == 0).map(|o| o.id).collect();
        b
    }
    fn save(&self) {
        let _ = std::fs::create_dir_all(crate::paths::data_dir());
        let _ = std::fs::write(file(), serde_json::to_vec_pretty(self).unwrap_or_default());
    }
    pub fn add(&mut self, station: &str, ores: &str, minutes: i64, note: &str) {
        let id = self.orders.iter().map(|o| o.id).max().unwrap_or(0) + 1;
        self.orders.push(Order { id, station: station.trim().to_owned(), ores: ores.trim().to_owned(), note: note.trim().to_owned(), done_at: now() + minutes.max(0) * 60, ready: false });
        self.save();
    }
    pub fn edit(&mut self, id: u64, station: &str, ores: &str, minutes: i64, note: &str) {
        if let Some(o) = self.orders.iter_mut().find(|o| o.id == id) {
            o.station = station.trim().to_owned();
            o.ores = ores.trim().to_owned();
            o.note = note.trim().to_owned();
            o.done_at = now() + minutes.max(0) * 60;
            o.ready = false;
        }
        self.told.retain(|&t| t != id);
        self.save();
    }
    pub fn remove(&mut self, id: u64) {
        self.orders.retain(|o| o.id != id);
        self.save();
    }
    /// Takes away the orders that are ready (collected).
    pub fn clear_ready(&mut self) {
        let n = now();
        self.orders.retain(|o| o.left(n) > 0);
        self.save();
    }
    /// Game.log said an order finished, maybe naming where: the soonest unfinished one there (or
    /// anywhere, if no station matches) is marked ready.
    pub fn log_says_done(&mut self, line: &str) {
        let n = now();
        let l = line.to_lowercase();
        let pick = self
            .orders
            .iter()
            .enumerate()
            .filter(|(_, o)| o.left(n) > 0)
            .filter(|(_, o)| !o.station.is_empty() && l.contains(&o.station.to_lowercase()))
            .min_by_key(|(_, o)| o.done_at)
            .map(|(i, _)| i)
            .or_else(|| self.orders.iter().enumerate().filter(|(_, o)| o.left(n) > 0).min_by_key(|(_, o)| o.done_at).map(|(i, _)| i));
        if let Some(i) = pick {
            self.orders[i].ready = true;
            self.save();
        }
    }
    /// Orders that just became ready (once each).
    pub fn newly_ready(&mut self) -> Vec<Order> {
        let n = now();
        let fresh: Vec<Order> = self.orders.iter().filter(|o| o.left(n) == 0 && !self.told.contains(&o.id)).cloned().collect();
        self.told.extend(fresh.iter().map(|o| o.id));
        fresh
    }
}

/// Game.log lines that say a refinery order finished.
pub fn is_done_line(line: &str) -> bool {
    let l = line.to_lowercase();
    l.contains("refin") && ["complete", "finished", "ready"].iter().any(|w| l.contains(w)) && !l.contains("incomplete")
}

#[derive(Default)]
pub struct Refinery {
    seq: i32,
    last: String,
    mine_rs: i32,
    mine: Vec<String>,
    /// Your aUEC and where you were, last tick: a drop at a refinery station may be a job started.
    uec_was: Option<(i64, String)>,
    /// The question on the panels: the station, how much went, when it was asked.
    asking: Option<(String, i64, std::time::Instant)>,
}

/// A station with a refinery: the Lagrange stations (ARC-L1 Wide Forest Station...) or anything
/// the game calls a refinery.
pub fn refinery_station(place: &str) -> bool {
    let up = place.to_uppercase();
    up.contains("REFINERY")
        || up.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').any(|w| {
            let b = w.as_bytes();
            b.len() == 6 && b[..3].iter().all(u8::is_ascii_alphabetic) && b[3] == b'-' && b[4] == b'L' && b[5].is_ascii_digit()
        })
}

impl Refinery {
    /// Called every tick; returns what to say out loud when an order became ready.
    pub fn tick(&mut self) -> Option<String> {
        let fresh = BOOK.lock().expect("refinery").newly_ready();
        let o = fresh.first()?;
        self.seq = self.seq.wrapping_add(1);
        self.last = format!("{}: {}", o.station, o.ores);
        Some(format!("Refinery order ready at {}.", if o.station.is_empty() { "the refinery" } else { &o.station }))
    }

    /// Every live frame: your wallet dropping by 100 aUEC or more at a refinery station, on foot,
    /// asks the panels whether that was a refinery job (the game doesn't log one starting).
    pub fn watch(&mut self, snap: &Snapshot) {
        let uec = match snap.get(id::UEC) {
            Value::I64(v) => *v,
            _ => return,
        };
        let txt = |f| match snap.get(f) {
            Value::Str(v) => v.clone(),
            _ => String::new(),
        };
        let place = [id::LOC_PLACE, id::LOC_L3, id::LOC_L2].iter().map(|f| txt(*f)).find(|p| refinery_station(p)).unwrap_or_default();
        let on_foot = matches!(snap.get(id::LOCOMOTION), Value::U8(1));
        if let Some((was, at)) = &self.uec_was {
            if !place.is_empty() && *at == place && on_foot && was - uec >= 100 {
                self.asking = Some((place.clone(), was - uec, std::time::Instant::now()));
            }
        }
        self.uec_was = Some((uec, place));
        if self.asking.as_ref().is_some_and(|a| a.2.elapsed().as_secs() > 180) {
            self.asking = None;
        }
    }

    /// The panel's answer: 10 no; 11-14 yes, done in 1, 2, 4 or 8 hours.
    pub fn answer(&mut self, op: u8) {
        let Some((station, _, _)) = self.asking.take() else { return };
        let minutes = match op {
            11 => 60,
            12 => 120,
            13 => 240,
            14 => 480,
            _ => return,
        };
        BOOK.lock().expect("refinery").add(&station, "", minutes, "from a panel");
    }

    pub fn ask_rs(&mut self, rs: i32) {
        self.mine_rs = rs.max(0);
        self.mine = if rs > 0 { lookup(rs as u32).into_iter().take(4).collect() } else { Vec::new() };
    }

    pub fn publish(&self, snap: &mut Snapshot) {
        let n = now();
        let book = BOOK.lock().expect("refinery");
        let mut orders: Vec<&Order> = book.orders.iter().collect();
        orders.sort_by_key(|o| (o.left(n), o.done_at));
        let ready = orders.iter().filter(|o| o.left(n) == 0).count();
        snap.put(id::REF_N, Value::U8(orders.len().min(4) as u8));
        for i in 0..4 {
            snap.put(
                id::REF0 + i as u16,
                orders.get(i).map_or(Value::Absent, |o| {
                    let left = if o.left(n) == 0 { -1 } else { o.left(n) };
                    Value::Str(truncate_utf8(&format!("{}|{}|{}", o.station.replace('|', "/"), truncate_utf8(&o.ores.replace('|', "/"), 30), left), 62).to_owned())
                }),
            );
        }
        snap.put(id::REF_READY, Value::U8(ready.min(255) as u8));
        snap.put(id::REF_SEQ, Value::I32(self.seq));
        snap.put(id::REF_LAST, if self.last.is_empty() { Value::Absent } else { Value::Str(truncate_utf8(&self.last, 62).to_owned()) });
        snap.put(id::REF_ASK, self.asking.as_ref().map_or(Value::Absent, |a| Value::Str(truncate_utf8(&format!("{}|{}", a.0.replace('|', "/"), a.1), 62).to_owned())));
        snap.put(id::MINE_RS, Value::I32(self.mine_rs));
        for i in 0..4 {
            snap.put(id::MINE_ANS0 + i as u16, self.mine.get(i).map_or(Value::Absent, |s| Value::Str(truncate_utf8(s, 62).to_owned())));
        }
    }
}

/// Kinds the player added in mining.json: [{"name": "...", "rs": 1234}]. The game's own kinds
/// are built in (see mining.rs).
pub fn extra_kinds() -> Vec<(String, u32)> {
    #[derive(Deserialize)]
    struct Extra {
        name: String,
        rs: u32,
    }
    std::fs::read(crate::paths::data_dir().join("mining.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Extra>>(&b).ok())
        .map(|v| v.into_iter().filter(|e| e.rs > 0).map(|e| (e.name, e.rs)).collect())
        .unwrap_or_default()
}

/// What a scan signature could be: "what|how many|note", best fits first.
pub fn lookup(rs: u32) -> Vec<String> {
    crate::mining::panel_lines(rs, &extra_kinds())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_payment_at_a_refinery_station_asks_about_a_job() {
        assert!(refinery_station("ARC-L1 Wide Forest Station"));
        assert!(refinery_station("CRU-L1 Ambitious Dream Station"));
        assert!(!refinery_station("Area18"));
        assert!(!refinery_station("People's Service Station Delta"));
        let mut r = Refinery::default();
        let mut s = Snapshot::empty();
        s.put(id::LOC_PLACE, Value::Str("ARC-L1 Wide Forest Station".into()));
        s.put(id::LOCOMOTION, Value::U8(1));
        s.put(id::UEC, Value::I64(100_000));
        r.watch(&s);
        s.put(id::UEC, Value::I64(98_500));
        r.watch(&s);
        let mut out = Snapshot::empty();
        r.publish(&mut out);
        assert_eq!(out.get(id::REF_ASK), &Value::Str("ARC-L1 Wide Forest Station|1500".into()));
        // "No": the question goes, nothing is added.
        r.answer(10);
        assert!(r.asking.is_none());
    }

    #[test]
    fn signatures() {
        let a = lookup(12000);
        assert!(a.iter().any(|s| s == "Hand-mining deposit|4|3000 each"), "{a:?}");
        assert!(a.iter().any(|s| s == "ROC deposit|3|4000 each"), "{a:?}");
        assert_eq!(lookup(4000)[0], "ROC deposit|1|4000 each");
        assert!(lookup(3585 * 2)[0].starts_with("Gold|2|rare"), "{:?}", lookup(7170));
        assert!(lookup(4321)[0].starts_with("Not a known kind"));
    }

    #[test]
    fn orders_count_down_and_log_lines_finish_them() {
        std::env::set_var("STARSCREEN_DATA_DIR", std::env::temp_dir().join("starscreen-refinery-test"));
        let mut b = Book::default();
        b.orders.push(Order { id: 1, station: "CRU-L1".into(), ores: "Quantanium".into(), note: String::new(), done_at: now() + 3600, ready: false });
        b.orders.push(Order { id: 2, station: "ARC-L1".into(), ores: "Gold".into(), note: String::new(), done_at: now() + 60, ready: false });
        assert!(b.newly_ready().is_empty());
        b.log_says_done("<2026-12-20T10:00:00Z> Refinery job complete at CRU-L1 Ambitious Dream Station");
        let r = b.newly_ready();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].id, 1, "the order at the station the log names");
        assert!(b.newly_ready().is_empty(), "told once");
        assert!(is_done_line("[Notice] Refinery Work Order Completed"));
        assert!(!is_done_line("refinery work order incomplete"));
        assert!(!is_done_line("Quantum travel completed"));
    }
}
