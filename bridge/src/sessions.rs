//! The personal logbook: one summary per play session, kept on this PC for the app's Logbook page.
//!
//! A session starts when Game.log says you joined a server (or when the bridge first sees you
//! playing) and ends when you leave it. It records how long, what you earned (your aUEC balance
//! then and now), kills, deaths, crashes, contracts finished, the ships you flew and the server
//! region. Saved in StarScreen's data folder as `sessions.json`, the newest 300 sessions.

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::fields_gen::id;
use crate::gamelog::LogEvent;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const KEEP: usize = 300;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Session {
    pub start: i64,
    pub secs: u64,
    pub earned: i64,
    pub kills: i32,
    pub deaths: i32,
    pub crashes: i32,
    pub contracts: i32,
    pub ships: String,
    pub what: String,
    pub server: String,
}

pub struct Sessions {
    file: PathBuf,
    list: Vec<Session>,
    cur: Option<(Session, Instant, Option<i64>)>, // session, when it began here, aUEC at its start
    ships: Vec<String>,
    k0: Option<(i32, i32)>,
    saved_at: Option<Instant>,
    /// The session that just ended, for the panels' summary card, and a count that changes with it.
    pub ended: Option<Session>,
    pub ended_seq: i32,
    dbf_prev: Option<i32>,
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn load(file: &Path) -> Vec<Session> {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn file_in(data_dir: &Path) -> PathBuf {
    data_dir.join("sessions.json")
}

impl Sessions {
    pub fn new(data_dir: &Path) -> Sessions {
        let file = file_in(data_dir);
        Sessions { list: load(&file), file, cur: None, ships: Vec::new(), k0: None, saved_at: None, dbf_prev: None, ended: None, ended_seq: 0 }
    }

    fn begin(&mut self, server: &str, now: Instant) {
        self.end(now);
        self.cur = Some((Session { start: unix_now(), server: server.to_owned(), ..Default::default() }, now, None));
        self.ships.clear();
        self.k0 = None;
    }

    fn end(&mut self, now: Instant) {
        if let Some((mut s, t0, _)) = self.cur.take() {
            s.secs = now.duration_since(t0).as_secs();
            // Under two minutes with nothing in it isn't worth a line.
            if s.secs >= 120 || s.earned != 0 || s.kills > 0 {
                self.list.retain(|x| x.start != s.start);
                self.list.push(s.clone());
                self.save();
                self.ended = Some(s);
                self.ended_seq += 1;
            } else {
                self.list.retain(|x| x.start != s.start);
                self.save();
            }
        }
    }

    fn save(&mut self) {
        if self.list.len() > KEEP {
            let cut = self.list.len() - KEEP;
            self.list.drain(..cut);
        }
        if let Some(d) = self.file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(j) = serde_json::to_vec(&self.list) {
            let _ = std::fs::write(&self.file, j);
        }
    }

    /// The session being played, up to now (for the stream overlays).
    pub fn current(&self, now: Instant) -> Option<Session> {
        self.cur.as_ref().map(|(s, t0, _)| Session { secs: now.duration_since(*t0).as_secs(), ..s.clone() })
    }

    /// The game closed (no telemetry for a while): the session ends, as leaving the server does.
    pub fn game_closed(&mut self, now: Instant) {
        self.end(now);
    }

    /// The summary card's line: "seconds|aUEC earned|contracts|kills|deaths|crashes|ships".
    pub fn publish(&self, snap: &mut Snapshot) {
        snap.put(id::SESSION_SEQ, Value::I32(self.ended_seq));
        snap.put(
            id::SESSION_SUMMARY,
            self.ended.as_ref().map_or(Value::Absent, |s| {
                Value::Str(crate::wire::truncate_utf8(&format!("{}|{}|{}|{}|{}|{}|{}", s.secs, s.earned, s.contracts, s.kills, s.deaths, s.crashes, s.ships.replace('|', "/")), 63).to_owned())
            }),
        );
    }

    pub fn note_log(&mut self, e: &LogEvent, region: impl Fn(&str) -> String, now: Instant) {
        match e {
            LogEvent::JoinPu { shard, .. } => self.begin(&region(shard), now),
            LogEvent::Disconnected { .. } => self.end(now),
            LogEvent::MissionEnd { how, .. } if how.eq_ignore_ascii_case("Complete") => {
                if let Some((s, _, _)) = self.cur.as_mut() {
                    s.contracts += 1;
                }
            }
            _ => {}
        }
    }

    /// Every frame: the running totals. Starts a session if you're playing without a join line.
    pub fn sample(&mut self, snap: &Snapshot, now: Instant) {
        let uec = match snap.get(id::UEC) {
            Value::I64(v) => Some(*v),
            _ => None,
        };
        if self.cur.is_none() {
            if uec.is_none() {
                return;
            }
            self.begin("", now);
        }
        let ship = match snap.get(id::VEH_NAME) {
            Value::Str(s) if !s.is_empty() => Some(s.clone()),
            _ => None,
        };
        if let Some(sh) = ship {
            if !self.ships.contains(&sh) {
                self.ships.push(sh);
            }
        }
        let num = |f| match snap.get(f) {
            Value::I32(v) => *v,
            _ => 0,
        };
        let (k, d) = (num(id::KILLS), num(id::DEATHS));
        let dbf = num(id::DBF_SEQ);
        let crashed = self.dbf_prev.is_some_and(|p| p != dbf);
        self.dbf_prev = Some(dbf);
        let ships = self.ships.join(", ");
        let Some((s, t0, u0)) = self.cur.as_mut() else { return };
        if u0.is_none() {
            *u0 = uec;
        }
        if let (Some(a), Some(b)) = (*u0, uec) {
            s.earned = b - a;
        }
        let k0 = *self.k0.get_or_insert((k, d));
        s.kills = (k - k0.0).max(0);
        s.deaths = (d - k0.1).max(0);
        if crashed {
            s.crashes += 1;
        }
        s.secs = now.duration_since(*t0).as_secs();
        s.ships = crate::wire::truncate_utf8(&ships, 80).to_owned();
        let mut what = Vec::new();
        if s.contracts > 0 {
            what.push(format!("{} contract{}", s.contracts, if s.contracts == 1 { "" } else { "s" }));
        }
        if s.kills > 0 {
            what.push(format!("{} kill{}", s.kills, if s.kills == 1 { "" } else { "s" }));
        }
        if s.crashes > 0 {
            what.push(format!("{} crash{}", s.crashes, if s.crashes == 1 { "" } else { "es" }));
        }
        s.what = what.join(", ");
        // Saved every minute, so the app sees the session in progress and a crash loses little.
        if self.saved_at.is_none_or(|t| now.duration_since(t).as_secs() >= 60) {
            self.saved_at = Some(now);
            let cur = s.clone();
            self.list.retain(|x| x.start != cur.start);
            if cur.secs >= 60 {
                self.list.push(cur);
            }
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_session_from_join_to_leave() {
        let dir = std::env::temp_dir().join(format!("ss-sessions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Sessions::new(&dir);
        let t = Instant::now();
        s.note_log(&LogEvent::JoinPu { utc_ms: 0, shard: "pub_use1b_1".into() }, |_| "US East".into(), t);
        let mut snap = Snapshot::empty();
        snap.put(id::UEC, Value::I64(1000));
        snap.put(id::VEH_NAME, Value::Str("Cutlass Black".into()));
        s.sample(&snap, t);
        snap.put(id::UEC, Value::I64(51000));
        snap.put(id::KILLS, Value::I32(2));
        s.note_log(&LogEvent::MissionEnd { utc_ms: 0, mission: "m".into(), how: "Complete".into() }, |_| String::new(), t);
        s.sample(&snap, t + Duration::from_secs(600));
        s.note_log(&LogEvent::Disconnected { utc_ms: 0, reason: String::new(), handle: String::new(), geid: 0, uptime_s: 0.0 }, |_| String::new(), t + Duration::from_secs(601));
        let l = load(&file_in(&dir));
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].earned, l[0].kills, l[0].contracts, l[0].server.as_str()), (50000, 2, 1, "US East"));
        assert!(l[0].what.contains("1 contract") && l[0].ships == "Cutlass Black", "{:?}", l[0]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
