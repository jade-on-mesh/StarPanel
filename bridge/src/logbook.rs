//! The logbook: what Game.log says about you, kept as state for the panels. Blueprints you own
//! (kept between sessions, and caught up from the game's older logs), contracts and how they ended,
//! hauling progress, injuries, monitored space and private property, purchases and fines, your
//! party and who's aboard, the server you're on, and a recap of the last seconds before a death.
//!
//! gamelog.rs turns lines into events; this keeps what they mean. Notifications are written once
//! per queue entry but a queue id comes back within minutes, so a repeat of the same id and title
//! within 10 s is dropped.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::extras::Extras;
use crate::fields_gen::id;
use crate::gamelog::{self, LogEvent};
use crate::snapshot::Snapshot;
use crate::wire::Value;

/// Body parts in the order of the inj_* fields, with the words the game uses for them.
const PARTS: [&str; 6] = ["head", "torso", "left arm", "right arm", "left leg", "right leg"];

#[derive(Default, Serialize, Deserialize)]
struct Owned {
    /// Blueprint name -> when it arrived (UTC ms) and the contract it came from.
    owned: BTreeMap<String, (i64, String)>,
    /// Backed-up logs already read for blueprints (file names).
    logs_read: BTreeSet<String>,
}

/// The names of the blueprints in the saved book (for the app's crafting card).
pub fn owned_names(data_dir: &Path) -> Vec<String> {
    std::fs::read_to_string(data_dir.join("blueprints.json")).ok().and_then(|s| serde_json::from_str::<Owned>(&s).ok()).map_or_else(Vec::new, |o| o.owned.into_keys().collect())
}

/// How many blueprints the saved book holds (for the app's Logbook page).
pub fn owned_count(data_dir: &Path) -> usize {
    std::fs::read_to_string(data_dir.join("blueprints.json")).ok().and_then(|s| serde_json::from_str::<Owned>(&s).ok()).map_or(0, |o| o.owned.len())
}

#[derive(Default, Clone)]
struct Mission {
    title: String,
    contract: String,
    /// Objective id -> state ("COMPLETED", "INPROGRESS"...).
    objectives: BTreeMap<String, String>,
}

/// One set of readings for the death recap.
#[derive(Clone, Copy)]
pub struct Sample {
    pub at: Instant,
    pub hull: f32,
    pub shield: f32,
    pub speed: f32,
    pub alt: f32,
    pub hp: f32,
    pub g: f32,
}

#[derive(Default)]
pub struct Logbook {
    file: PathBuf,
    book: Owned,
    /// Your handle and player id, once the log names them.
    pub handle: String,
    pub geid: u64,
    notes: VecDeque<(u32, String, i64)>,
    bp_seq: i32,
    bp_last: String,
    missions: HashMap<String, Mission>,
    last_done: (i64, String),
    msn_seq: i32,
    msn_last: String,
    inj: [u8; 6],
    /// CrimeStat by jurisdiction, counted from the game's notices this session ("CrimeStat Rating
    /// Increased", one level each), for when telemetry gives none: cleared by death or a clearing
    /// notice. The game gives the same notice each time you come back to a jurisdiction that wants
    /// you, in the same moment as "Entered ... Jurisdiction": that isn't another level.
    crimes: HashMap<String, i32>,
    juris: String,
    entered_ms: i64,
    flags: u8,
    money_seq: i32,
    money_last: String,
    buys: VecDeque<(String, String, f64, u32)>,
    claim_open: bool,
    uec_start: Option<i64>,
    shard: String,
    since_ms: i64,
    joins: i32,
    party: BTreeSet<String>,
    channel: String,
    aboard: BTreeSet<String>,
    samples: VecDeque<Sample>,
    death_seq: i32,
    death_cause: String,
    death_where: String,
    death_at_ms: i64,
    recap: Vec<String>,
    last_death: Option<Instant>,
    /// The last crash or loss of your ship, for the death's cause: when and what.
    last_blow: Option<(Instant, String)>,
    hp_was: f32,
}

/// Reads `p`'s file name for the logs_read set.
fn file_name(p: &Path) -> String {
    p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_owned()
}

/// "pub_use1b_13468618_040" -> "US East".
pub fn region_of(shard: &str) -> String {
    let code = shard.split('_').nth(1).unwrap_or("");
    let base = code.trim_end_matches(|c: char| c.is_ascii_lowercase() && code.len() > 4 && c != 'e' && c != 'w');
    let named = [
        ("use1", "US East"),
        ("use2", "US East (Ohio)"),
        ("usw1", "US West"),
        ("usw2", "US West"),
        ("euw1", "EU West"),
        ("euw2", "EU West (London)"),
        ("euc1", "EU Central"),
        ("eun1", "EU North"),
        ("apse1", "Asia Pacific (Singapore)"),
        ("apse2", "Australia"),
        ("apne1", "Asia Pacific (Tokyo)"),
        ("ape1", "Asia Pacific (Hong Kong)"),
        ("sae1", "South America"),
    ];
    named
        .iter()
        .find(|(k, _)| code.starts_with(k) || base.starts_with(k))
        .map(|(_, v)| (*v).to_owned())
        .unwrap_or_else(|| code.to_uppercase())
}

/// "arma_barrel_comp_s2" -> "Arma barrel comp S2" (until the game's own names are read).
fn tidy_item(s: &str) -> String {
    let words: Vec<String> = s
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| if w.len() <= 3 && w.chars().any(|c| c.is_ascii_digit()) { w.to_uppercase() } else { w.to_owned() })
        .collect();
    let mut t = words.join(" ");
    if let Some(c) = t.get(..1) {
        t = c.to_uppercase() + &t[1..];
    }
    t
}

/// "Junior | Stellar Small Haul | to Stanton Gateway <EM4>[50/200 Rep]</EM4>" -> without the tags.
fn clean_title(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        // Drop a tag and, for <EMn>...</EMn>, what's inside.
        let after = &rest[i..];
        if after.starts_with("<EM") {
            rest = after.find("</EM").and_then(|j| after[j..].find('>').map(|k| &after[j + k + 1..])).unwrap_or("");
        } else {
            rest = after.find('>').map_or("", |k| &after[k + 1..]);
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Logbook {
    pub fn new(data_dir: &Path) -> Self {
        let file = data_dir.join("blueprints.json");
        let book = std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Self { file, book, ..Default::default() }
    }

    fn save(&self) {
        if let Some(d) = self.file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(s) = serde_json::to_string_pretty(&self.book) {
            let _ = std::fs::write(&self.file, s);
        }
    }

    /// Takes in what the history reader found (it saved the same file).
    pub fn reload(&mut self) {
        if let Some(b) = std::fs::read_to_string(&self.file).ok().and_then(|s| serde_json::from_str::<Owned>(&s).ok()) {
            for (k, v) in b.owned {
                self.book.owned.entry(k).or_insert(v);
            }
            self.book.logs_read.extend(b.logs_read);
        }
    }

    /// Titles of the contracts you have now (accepted and not ended), from Game.log.
    pub fn open_titles(&self) -> Vec<String> {
        let mut v: Vec<String> = self.missions.values().filter(|m| !m.title.is_empty()).map(|m| m.title.clone()).collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn owns(&self, blueprint: &str) -> bool {
        self.book.owned.keys().any(|k| k.eq_ignore_ascii_case(blueprint))
    }

    pub fn owned_count(&self) -> usize {
        self.book.owned.len()
    }

    /// Catches up on blueprints from the game's older logs (logbackups) not read before. Returns
    /// how many it found that weren't known.
    pub fn read_history(&mut self, channel_dirs: &[PathBuf]) -> usize {
        let mut found = 0;
        for dir in channel_dirs {
            let mut logs: Vec<PathBuf> = std::fs::read_dir(dir.join("logbackups"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| file_name(p).starts_with("Game") && file_name(p).ends_with(".log"))
                .collect();
            logs.sort();
            for p in logs {
                let name = file_name(&p);
                if self.book.logs_read.contains(&name) {
                    continue;
                }
                if let Ok(bytes) = std::fs::read(&p) {
                    found += self.blueprints_in(&String::from_utf8_lossy(&bytes));
                }
                self.book.logs_read.insert(name);
            }
        }
        self.save();
        found
    }

    /// Blueprints in one log's text, with the contract that gave each (the last one completed).
    fn blueprints_in(&mut self, text: &str) -> usize {
        let mut found = 0;
        let mut accepted: HashMap<String, String> = HashMap::new();
        let mut done = (0i64, String::new());
        for line in text.lines() {
            match gamelog::parse_line(line) {
                Some(LogEvent::Notice { title, text, mission, utc_ms, .. }) => {
                    if title == "Contract Accepted" && !mission.is_empty() {
                        accepted.insert(mission, clean_title(&text));
                    } else if title == "Received Blueprint" && !text.is_empty() {
                        let from = if utc_ms - done.0 < 120_000 { done.1.clone() } else { String::new() };
                        if !self.owns(&text) {
                            self.book.owned.insert(text, (utc_ms, from));
                            found += 1;
                        }
                    } else if title == "Contract Complete" || (text.is_empty() && accepted.values().any(|t| *t == clean_title(&title))) {
                        done = (utc_ms, clean_title(if text.is_empty() { &title } else { &text }));
                    }
                }
                Some(LogEvent::MissionEnd { mission, how, utc_ms }) if how == "Complete" => {
                    if let Some(t) = accepted.get(&mission) {
                        done = (utc_ms, t.clone());
                    }
                }
                _ => {}
            }
        }
        found
    }

    fn me(&self, name: &str) -> bool {
        !self.handle.is_empty() && name.eq_ignore_ascii_case(&self.handle)
    }

    /// Readings for the death recap, every half second or so.
    pub fn sample(&mut self, s: Sample) {
        if self.samples.back().is_some_and(|b| s.at.duration_since(b.at).as_millis() < 400) {
            return;
        }
        self.samples.push_back(s);
        while self.samples.front().is_some_and(|f| s.at.duration_since(f.at).as_secs() > 20) {
            self.samples.pop_front();
        }
    }

    /// Health from the telemetry: a drop to nothing is a death even if the log says nothing.
    pub fn watch_health(&mut self, hp: Option<f32>, where_: &str, utc_ms: i64, now: Instant) {
        if let Some(hp) = hp {
            if hp <= 0.001 && self.hp_was > 0.05 {
                self.died("", where_, utc_ms, now);
            }
            self.hp_was = hp;
        }
    }

    fn died(&mut self, cause: &str, where_: &str, utc_ms: i64, now: Instant) {
        self.crimes.clear();
        if self.last_death.is_some_and(|t| now.duration_since(t).as_secs() < 20) {
            // Already recorded: a cause the log gives a moment later is better than none.
            if self.death_cause.is_empty() && !cause.is_empty() {
                self.death_cause = cause.to_owned();
            }
            return;
        }
        self.last_death = Some(now);
        self.death_seq += 1;
        let blow = self.last_blow.as_ref().filter(|(t, _)| now.duration_since(*t).as_secs() < 8).map(|(_, c)| c.clone());
        self.death_cause = if !cause.is_empty() { cause.to_owned() } else { blow.unwrap_or_default() };
        self.death_where = where_.to_owned();
        self.death_at_ms = utc_ms;
        let at = self.samples.back().map_or(now, |s| s.at.max(now - std::time::Duration::from_secs(1)));
        self.recap = [10u64, 5, 2, 0]
            .iter()
            .map(|&back| {
                let want = at.checked_sub(std::time::Duration::from_secs(back)).unwrap_or(at);
                let s = self.samples.iter().min_by_key(|s| if s.at > want { s.at - want } else { want - s.at });
                match s {
                    Some(s) if (if s.at > want { s.at - want } else { want - s.at }).as_millis() < 1500 => {
                        let n = |v: f32, k: f32| if v.is_finite() && v >= 0.0 { format!("{:.0}", v * k) } else { "-1".into() };
                        format!("{back}|{}|{}|{}|{}|{}|{:.1}", n(s.hull, 100.0), n(s.shield, 100.0), n(s.speed, 1.0), n(s.alt, 1.0), n(s.hp, 100.0), if s.g.is_finite() { s.g } else { -1.0 })
                    }
                    _ => format!("{back}|-1|-1|-1|-1|-1|-1"),
                }
            })
            .collect();
        self.inj = [0; 6];
    }

    /// One event from the live log. Returns true when it means you're in a fight (you destroyed a
    /// ship, or yours was destroyed in combat).
    pub fn handle(&mut self, e: &LogEvent, extras: &mut Extras, where_: &str, game_ms: i64, now: Instant) -> bool {
        let at = |t: i64| if t > 0 { t } else { game_ms };
        let mut fight = false;
        match e {
            LogEvent::Notice { utc_ms, id, title, text, mission, .. } => {
                let key = format!("{title}:{text}");
                if self.notes.iter().any(|(i, k, t)| i == id && *k == key && (utc_ms - t).abs() < 10_000) {
                    return false;
                }
                self.notes.push_back((*id, key, *utc_ms));
                if self.notes.len() > 64 {
                    self.notes.pop_front();
                }
                self.notice(*utc_ms, title, text, mission, extras, at(*utc_ms));
            }
            LogEvent::ActorDead { actor, utc_ms, .. } if self.me(actor) => {
                self.died("", where_, at(*utc_ms), now);
            }
            LogEvent::FatalCollision { pilot: true, .. } => {
                if let Some((_, text)) = gamelog::describe(e, &self.handle, self.geid) {
                    self.last_blow = Some((now, text));
                }
            }
            LogEvent::VehicleDestroyed { owner, cause, reason, level, .. } => {
                let mine = self.geid != 0 && *owner == self.geid;
                if mine && *level >= 2 {
                    if let Some((_, text)) = gamelog::describe(e, &self.handle, self.geid) {
                        self.last_blow = Some((now, text));
                    }
                }
                fight = reason == "Combat" && ((mine && !self.me(cause)) || (!mine && self.me(cause)));
            }
            LogEvent::ActorDeath { victim, killer, .. } => {
                fight = self.me(killer) && !self.me(victim);
                if self.me(victim) {
                    let cause = gamelog::describe(e, &self.handle, self.geid).map(|(_, t)| t).unwrap_or_default();
                    self.died(&cause, where_, game_ms, now);
                }
            }
            LogEvent::JoinPu { utc_ms, shard } => {
                self.shard = shard.clone();
                self.since_ms = at(*utc_ms);
                self.joins += 1;
                self.flags = 0;
                self.uec_start = None;
                self.inj = [0; 6];
                extras.push_log(at(*utc_ms), 'S', format!("Joined {} ({})", shard, region_of(shard)));
            }
            LogEvent::Disconnected { handle, geid, .. } => {
                if !handle.is_empty() {
                    self.handle = handle.clone();
                }
                if *geid != 0 {
                    self.geid = *geid;
                }
            }
            LogEvent::MissionEnd { utc_ms, mission, how } => {
                if let Some(m) = self.missions.remove(mission) {
                    if !m.title.is_empty() {
                        self.ended(how, &m.title, extras, at(*utc_ms));
                    }
                }
            }
            LogEvent::Objective { mission, objective, state, .. } => {
                self.missions.entry(mission.clone()).or_default().objectives.insert(objective.clone(), state.clone());
            }
            LogEvent::ContractKind { mission, contract, .. } => {
                self.missions.entry(mission.clone()).or_default().contract = contract.clone();
            }
            LogEvent::ShopBuy { shop, item, price, quantity, .. } => {
                self.buys.push_back((shop.clone(), item.clone(), *price, *quantity));
                if self.buys.len() > 8 {
                    self.buys.pop_front();
                }
            }
            LogEvent::ShopResult { utc_ms, shop, ok, kind } => {
                if let Some(i) = self.buys.iter().position(|b| b.0 == *shop) {
                    let (_, item, price, q) = self.buys.remove(i).unwrap_or_default();
                    if *ok && kind == "Buying" {
                        let n = if q > 1 { format!("{q}× ") } else { String::new() };
                        let what = crate::gamedata::current().and_then(|gd| gd.item_name(&item).map(str::to_owned)).unwrap_or_else(|| tidy_item(&item));
                        self.money(at(*utc_ms), 'B', format!("Bought {n}{what} for {} aUEC", group(price.round() as i64)), extras);
                    }
                }
            }
            LogEvent::Claim { utc_ms, sent, ok } => {
                if *sent {
                    self.claim_open = true;
                    self.money(at(*utc_ms), 'Q', "Insurance claim filed".into(), extras);
                } else if self.claim_open {
                    self.claim_open = false;
                    self.money(at(*utc_ms), 'Q', if *ok { "Insurance claim accepted".into() } else { "Insurance claim refused".into() }, extras);
                }
            }
            LogEvent::Crew { who, joined, channel, .. } => {
                if channel.is_empty() {
                    if *joined {
                        self.party.insert(who.clone());
                    } else {
                        self.party.remove(who);
                    }
                } else if self.me(who) {
                    if *joined {
                        self.channel = channel.clone();
                        self.aboard.clear();
                    } else if *channel == self.channel {
                        self.channel.clear();
                        self.aboard.clear();
                    }
                } else if *channel == self.channel || (self.channel.is_empty() && *joined) {
                    if self.channel.is_empty() {
                        self.channel = channel.clone();
                    }
                    if *joined {
                        self.aboard.insert(who.clone());
                    } else {
                        self.aboard.remove(who);
                    }
                }
            }
            _ => {}
        }
        fight
    }

    fn ended(&mut self, how: &str, title: &str, extras: &mut Extras, at: i64) {
        let word = match how {
            "Complete" => "Contract complete",
            "Fail" => "Contract failed",
            _ => "Contract ended",
        };
        self.msn_seq += 1;
        self.msn_last = format!("{}|{}", if word == "Contract ended" { "Abandon" } else { how }, title);
        extras.push_log(at, 'M', format!("{word}: {title}"));
        if how == "Complete" {
            self.last_done = (at, title.to_owned());
        }
    }

    fn money(&mut self, at: i64, kind: char, text: String, extras: &mut Extras) {
        self.money_seq += 1;
        self.money_last = format!("{kind}|{text}");
        extras.push_log(at, '$', text);
    }

    fn notice(&mut self, utc_ms: i64, title: &str, text: &str, mission: &str, extras: &mut Extras, at: i64) {
        let t = title.to_lowercase();
        if t.starts_with("crimestat") {
            let c = self.crimes.entry(self.juris.clone()).or_default();
            if t.contains("increase") {
                let again = (0..=2000).contains(&(utc_ms - self.entered_ms));
                *c = if again { (*c).max(1) } else { (*c + 1).min(5) };
            } else if t.contains("decrease") || t.contains("reduced") || t.contains("lowered") {
                *c = (*c - 1).max(0);
            } else if t.contains("clear") || t.contains("removed") || t.contains("expunged") || t.contains("pardon") {
                *c = 0;
            }
        } else if let Some(j) = entered_jurisdiction(title) {
            self.juris = j.to_owned();
            self.entered_ms = utc_ms;
        }
        match title {
            "Received Blueprint" | "Bauplan erhalten" if !text.is_empty() => {
                let from = if at - self.last_done.0 < 120_000 { self.last_done.1.clone() } else { String::new() };
                if !self.owns(text) {
                    self.book.owned.insert(text.to_owned(), (utc_ms, from));
                    self.save();
                }
                self.bp_seq += 1;
                self.bp_last = text.to_owned();
                extras.push_log(at, 'B', format!("Blueprint: {text}"));
            }
            "Contract Accepted" => {
                let t = clean_title(text);
                if !mission.is_empty() {
                    self.missions.entry(mission.to_owned()).or_default().title = t.clone();
                }
                extras.push_log(at, 'M', format!("Accepted: {t}"));
            }
            "Contract Complete" | "Contract Failed" => {
                let t = clean_title(text);
                let how = if title == "Contract Complete" { "Complete" } else { "Fail" };
                // The EndMission line that follows would say it again.
                self.missions.retain(|_, m| m.title != t);
                self.ended(how, &t, extras, at);
            }
            "Objective Withdrawn" => extras.push_log(at, 'M', format!("Objective withdrawn: {text}")),
            "Entered Monitored Space" | "Monitored Space Restored" => self.flags = (self.flags | 1) & !8,
            "Exited Monitored Space" => self.flags &= !1,
            "Monitored Space Down" => self.flags |= 8,
            "Entering Private Property" => self.flags |= 2,
            "Leaving Private Property" => self.flags &= !2,
            "Restricted Area - Vehicles Will Be Impounded" => self.flags |= 4,
            "Leaving Restricted Area" => self.flags &= !4,
            "Crime Committed" => self.money(at, 'C', format!("Crime: {text}"), extras),
            "Vehicle Impounded" => self.money(at, 'I', format!("Ship impounded: {text}"), extras),
            t if t.starts_with("Fined ") => {
                let amount: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
                self.money(at, 'F', format!("Fined {} aUEC", group(amount.parse().unwrap_or(0))), extras);
            }
            t if t.starts_with("You sent ") => self.money(at, 'S', t.replace("You sent", "Sent aUEC to"), extras),
            t if t.contains("Injury Detected - ") => {
                let low = t.to_lowercase();
                let part = low.split(" - ").nth(1).unwrap_or("").trim().to_owned();
                if let Some(i) = PARTS.iter().position(|p| *p == part) {
                    self.inj[i] = if low.starts_with("no injury") {
                        0
                    } else if low.starts_with("severe") || low.starts_with("major") {
                        3
                    } else if low.starts_with("moderate") {
                        2
                    } else {
                        1
                    };
                }
                if !low.starts_with("no injury") {
                    extras.push_log(at, 'I', t.split(" - Tier").next().unwrap_or(t).to_owned());
                }
            }
            t if t.starts_with("A Refinery Work Order has been Completed") => {
                crate::refinery::BOOK.lock().expect("refinery").log_says_done(&format!("{t}: {text}"));
            }
            _ => {
                // A bare contract title ("Put a Stop to Hiroyuki Cutler: ") marks it done in 5.0.
                if text.is_empty() {
                    let t = clean_title(title);
                    if let Some(key) = self.missions.iter().find(|(_, m)| m.title == t).map(|(k, _)| k.clone()) {
                        self.missions.remove(&key);
                        self.ended("Complete", &t, extras, at);
                    }
                }
            }
        }
    }

    /// The tracked contract (by its title in the telemetry), if the log knows it.
    fn tracked(&self, title: &str) -> Option<&Mission> {
        let t = clean_title(title);
        if t.is_empty() {
            return None;
        }
        self.missions.values().find(|m| !m.title.is_empty() && (m.title == t || m.title.contains(&t) || t.contains(&m.title)))
    }

    pub fn publish(&mut self, snap: &mut Snapshot) {
        // CrimeStat: the game's own figure when telemetry has one, else the count for where you are.
        let crime = self.crimes.get(&self.juris).copied().unwrap_or(0);
        if crime > 0 && !matches!(snap.get(id::CRIMESTAT), Value::I32(v) if *v > 0) {
            snap.put(id::CRIMESTAT, Value::I32(crime));
        }
        let s = |v: &str| if v.is_empty() { Value::Absent } else { Value::Str(crate::wire::truncate_utf8(v, 62).to_owned()) };
        snap.put(id::BP_SEQ, Value::I32(self.bp_seq));
        snap.put(id::BP_LAST, s(&self.bp_last));
        snap.put(id::BP_OWNED, Value::I32(self.book.owned.len() as i32));
        snap.put(id::MSN_SEQ, Value::I32(self.msn_seq));
        snap.put(id::MSN_LAST, s(&self.msn_last));
        let title = match snap.get(id::CONTRACT_TITLE) {
            Value::Str(t) => t.clone(),
            _ => String::new(),
        };
        let haul = self.tracked(&title).and_then(|m| {
            let count = |pre: &str| {
                let all: Vec<&String> = m.objectives.iter().filter(|(k, _)| k.starts_with(pre)).map(|(_, v)| v).collect();
                (all.iter().filter(|v| v.as_str() == "COMPLETED").count(), all.len())
            };
            let (pd, pt) = count("pickup_");
            let (dd, dt) = count("dropoff_");
            (pt + dt > 0).then(|| format!("{pd}|{pt}|{dd}|{dt}"))
        });
        snap.put(id::HAUL, haul.map_or(Value::Absent, Value::Str));
        // What the tracked contract can give you, from the game's own data.
        let bp = (!title.is_empty())
            .then(crate::gamedata::current)
            .flatten()
            .and_then(|gd| gd.contract_blueprints(&title, &|n| self.owns(n)))
            .map(|(miss, tot, pct, names)| crate::wire::truncate_utf8(&format!("{miss}|{tot}|{pct}|{}", names.join(", ")), 62).to_owned());
        snap.put(id::BP_CONTRACT, bp.map_or(Value::Absent, Value::Str));
        for (i, v) in self.inj.iter().enumerate() {
            snap.put(id::INJ_HEAD + i as u16, Value::U8(*v));
        }
        snap.put(id::PLACE_FLAGS, Value::U8(self.flags));
        snap.put(id::MONEY_SEQ, Value::I32(self.money_seq));
        snap.put(id::MONEY_LAST, s(&self.money_last));
        if let Value::I64(uec) = snap.get(id::UEC) {
            let uec = *uec;
            let start = *self.uec_start.get_or_insert(uec);
            snap.put(id::UEC_SESSION, Value::I64(uec - start));
        }
        snap.put(id::SRV_SHARD, s(&self.shard));
        snap.put(id::SRV_REGION, if self.shard.is_empty() { Value::Absent } else { Value::Str(region_of(&self.shard)) });
        snap.put(id::SRV_SINCE_MS, if self.since_ms > 0 { Value::I64(self.since_ms) } else { Value::Absent });
        snap.put(id::SRV_JOINS, Value::I32(self.joins));
        let party: Vec<&str> = self.party.iter().map(String::as_str).collect();
        snap.put(id::CREW_PARTY, s(&party.join(", ")));
        let aboard: Vec<&str> = self.aboard.iter().map(String::as_str).collect();
        snap.put(id::CREW_ABOARD, if self.channel.is_empty() { Value::Absent } else { Value::Str(crate::wire::truncate_utf8(&format!("{}|{}", self.channel, aboard.join(", ")), 62).to_owned()) });
        snap.put(id::DEATH_SEQ, Value::I32(self.death_seq));
        snap.put(id::DEATH_CAUSE, s(&self.death_cause));
        snap.put(id::DEATH_WHERE, s(&self.death_where));
        snap.put(id::DEATH_AT_MS, if self.death_at_ms > 0 { Value::I64(self.death_at_ms) } else { Value::Absent });
        for i in 0..4 {
            snap.put(id::RECAP0 + i as u16, self.recap.get(i).map_or(Value::Absent, |r| Value::Str(r.clone())));
        }
    }
}

/// 12345 -> "12,345".
/// "Entered People's Alliance Jurisdiction" -> "People's Alliance".
pub fn entered_jurisdiction(title: &str) -> Option<&str> {
    title.trim().strip_prefix("Entered ")?.strip_suffix(" Jurisdiction")
}

pub fn group(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(t: &str, id: u32, title: &str, text: &str, mission: &str) -> LogEvent {
        let ms = chrono::DateTime::parse_from_rfc3339(t).unwrap().timestamp_millis();
        LogEvent::Notice { utc_ms: ms, id, title: title.into(), text: text.into(), mission: mission.into(), objective: String::new() }
    }

    fn book() -> (Logbook, Extras) {
        let d = std::env::temp_dir().join(format!("ss-logbook-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut b = Logbook::new(&d);
        b.handle = "Jade".into();
        b.geid = 2;
        (b, Extras::default())
    }

    #[test]
    fn crimestat_from_the_notices_when_telemetry_has_none() {
        let (mut b, mut x) = book();
        let now = Instant::now();
        // As the game writes it (the number in brackets is the notice's id, not the level).
        b.handle(&note("2026-12-24T01:13:47Z", 2, "CrimeStat Rating Increased", "", ""), &mut x, "", 0, now);
        let mut snap = Snapshot::empty();
        snap.put(id::CRIMESTAT, Value::I32(0));
        b.publish(&mut snap);
        assert_eq!(snap.get(id::CRIMESTAT), &Value::I32(1));
        b.handle(&note("2026-12-24T01:40:44Z", 10, "CrimeStat Rating Increased", "", ""), &mut x, "", 0, now);
        snap.put(id::CRIMESTAT, Value::I32(0));
        b.publish(&mut snap);
        assert_eq!(snap.get(id::CRIMESTAT), &Value::I32(2));
        // Telemetry's own figure wins, higher or lower.
        snap.put(id::CRIMESTAT, Value::I32(1));
        b.publish(&mut snap);
        assert_eq!(snap.get(id::CRIMESTAT), &Value::I32(1));
        snap.put(id::CRIMESTAT, Value::I32(4));
        b.publish(&mut snap);
        assert_eq!(snap.get(id::CRIMESTAT), &Value::I32(4));
        // Death clears it.
        b.handle(&LogEvent::ActorDead { utc_ms: 0, actor: "Jade".into(), zone: String::new() }, &mut x, "", 0, now);
        let mut s2 = Snapshot::empty();
        b.publish(&mut s2);
        assert_eq!(s2.get(id::CRIMESTAT), &Value::Absent);
    }

    /// As Game.log had it on 2026-12-26: one crime, two visits.
    #[test]
    fn coming_back_wanted_is_not_another_crime() {
        let (mut b, mut x) = book();
        let now = Instant::now();
        let mut see = |b: &mut Logbook, at: &str, title: &str| {
            b.handle(&note(at, 2, title, "", ""), &mut x, "", 0, now);
            let mut s = Snapshot::empty();
            s.put(id::CRIMESTAT, Value::I32(0));
            b.publish(&mut s);
            match s.get(id::CRIMESTAT) { Value::I32(v) => *v, _ => -1 }
        };
        see(&mut b, "2026-12-26T10:18:29Z", "Entered People's Alliance Jurisdiction");
        assert_eq!(see(&mut b, "2026-12-26T10:18:29Z", "CrimeStat Rating Increased"), 1);
        assert_eq!(see(&mut b, "2026-12-26T10:20:48Z", "Entered Ungoverned Jurisdiction"), 0, "nobody wants you here");
        assert_eq!(see(&mut b, "2026-12-26T10:32:55Z", "Entered People's Alliance Jurisdiction"), 1);
        assert_eq!(see(&mut b, "2026-12-26T10:32:55Z", "CrimeStat Rating Increased"), 1, "the same one");
        assert_eq!(see(&mut b, "2026-12-26T10:40:00Z", "CrimeStat Rating Increased"), 2, "a new one");
    }

    #[test]
    fn regions_from_shard_ids() {
        assert_eq!(region_of("pub_use1b_13468618_040"), "US East");
        assert_eq!(region_of("pub_euw1b_1_010"), "EU West");
        assert_eq!(region_of("pub_apse2a_1_010"), "Australia");
        assert_eq!(region_of("ptu_use1b_13189690_040"), "US East");
    }

    #[test]
    fn titles_lose_their_markup() {
        assert_eq!(clean_title("Junior | Stellar Small Haul | to Stanton Gateway <EM4>[50/200/250 Rep]</EM4>"), "Junior | Stellar Small Haul | to Stanton Gateway");
        assert_eq!(clean_title(" Put a Stop to Hiroyuki Cutler"), "Put a Stop to Hiroyuki Cutler");
    }

    #[test]
    fn a_contract_from_accept_to_blueprint() {
        let (mut b, mut x) = book();
        let now = Instant::now();
        b.handle(&note("2026-12-03T04:50:00Z", 3, "Contract Accepted", "Put a Stop to Hiroyuki Cutler", "m1"), &mut x, "", 0, now);
        b.handle(&LogEvent::Objective { utc_ms: 0, mission: "m1".into(), objective: "pickup_a_0".into(), state: "COMPLETED".into() }, &mut x, "", 0, now);
        b.handle(&LogEvent::Objective { utc_ms: 0, mission: "m1".into(), objective: "dropoff_a_0".into(), state: "INPROGRESS".into() }, &mut x, "", 0, now);
        let mut snap = Snapshot::empty();
        snap.put(id::CONTRACT_TITLE, Value::Str("Put a Stop to Hiroyuki Cutler".into()));
        b.publish(&mut snap);
        assert_eq!(snap.get(id::HAUL), &Value::Str("1|1|0|1".into()));
        // The bare title toast ends it, then the blueprint names it as the source.
        b.handle(&note("2026-12-03T05:09:16Z", 9, "Put a Stop to Hiroyuki Cutler", "", ""), &mut x, "", 0, now);
        b.handle(&note("2026-12-03T05:09:17Z", 10, "Received Blueprint", "Corbel Core", ""), &mut x, "", 0, now);
        // The same notification written again doesn't count twice.
        b.handle(&note("2026-12-03T05:09:17Z", 10, "Received Blueprint", "Corbel Core", ""), &mut x, "", 0, now);
        b.publish(&mut snap);
        assert_eq!(snap.get(id::MSN_LAST), &Value::Str("Complete|Put a Stop to Hiroyuki Cutler".into()));
        assert_eq!(snap.get(id::BP_SEQ), &Value::I32(1));
        assert_eq!(snap.get(id::BP_LAST), &Value::Str("Corbel Core".into()));
        assert_eq!(b.book.owned["Corbel Core"].1, "Put a Stop to Hiroyuki Cutler");
        // It's kept for the next session.
        let again = Logbook::new(b.file.parent().unwrap());
        assert!(again.owns("corbel core"));
    }

    #[test]
    fn injuries_place_and_money() {
        let (mut b, mut x) = book();
        let now = Instant::now();
        b.handle(&note("2026-12-10T06:47:06Z", 12, "Minor Injury Detected - Left arm - Tier 3 Treatment Required", "", ""), &mut x, "", 0, now);
        b.handle(&note("2026-12-10T06:47:30Z", 13, "Severe Injury Detected - Torso - Tier 1 Treatment Required", "", ""), &mut x, "", 0, now);
        b.handle(&note("2026-12-10T06:48:00Z", 14, "Entered Monitored Space", "", ""), &mut x, "", 0, now);
        b.handle(&note("2026-12-10T06:48:10Z", 15, "Entering Private Property", "", ""), &mut x, "", 0, now);
        b.handle(&note("2026-12-10T06:49:00Z", 16, "Fined 2000 UEC", "", ""), &mut x, "", 0, now);
        b.handle(&LogEvent::ShopBuy { utc_ms: 0, shop: "SCShop_X".into(), item: "arma_barrel_comp_s2".into(), price: 450.0, quantity: 1 }, &mut x, "", 0, now);
        b.handle(&LogEvent::ShopResult { utc_ms: 0, shop: "SCShop_X".into(), ok: true, kind: "Buying".into() }, &mut x, "", 0, now);
        let mut snap = Snapshot::empty();
        snap.put(id::UEC, Value::I64(10_000));
        b.publish(&mut snap);
        snap.put(id::UEC, Value::I64(7_550));
        b.publish(&mut snap);
        assert_eq!((snap.get(id::INJ_TORSO), snap.get(id::INJ_LARM), snap.get(id::INJ_HEAD)), (&Value::U8(3), &Value::U8(1), &Value::U8(0)));
        assert_eq!(snap.get(id::PLACE_FLAGS), &Value::U8(3));
        assert_eq!(snap.get(id::MONEY_LAST), &Value::Str("B|Bought Arma barrel comp S2 for 450 aUEC".into()));
        assert_eq!(snap.get(id::UEC_SESSION), &Value::I64(-2_450));
        b.handle(&note("2026-12-10T06:50:00Z", 17, "No Injury Detected - Left arm", "", ""), &mut x, "", 0, now);
        b.handle(&note("2026-12-10T06:50:10Z", 18, "Leaving Private Property", "", ""), &mut x, "", 0, now);
        b.publish(&mut snap);
        assert_eq!((snap.get(id::INJ_LARM), snap.get(id::PLACE_FLAGS)), (&Value::U8(0), &Value::U8(1)));
    }

    #[test]
    fn a_crash_and_the_death_recap() {
        let (mut b, mut x) = book();
        let t0 = Instant::now();
        for i in 0..24 {
            let at = t0 + std::time::Duration::from_millis(500 * i);
            b.sample(Sample { at, hull: 1.0 - i as f32 * 0.04, shield: 0.5, speed: 120.0 - i as f32, alt: 400.0 - i as f32 * 16.0, hp: 1.0, g: 1.0 });
        }
        let end = t0 + std::time::Duration::from_millis(500 * 23);
        let crash = LogEvent::FatalCollision { utc_ms: 0, vehicle: "DRAK_Cutlass_Black_1".into(), part: "Nose".into(), zone: "nyx1".into(), speed: 90.4, pilot: true };
        b.handle(&crash, &mut x, "Levski", 0, end);
        b.handle(&LogEvent::ActorDead { utc_ms: 1_000, actor: "jade".into(), zone: "x".into() }, &mut x, "Levski", 0, end);
        let mut snap = Snapshot::empty();
        b.publish(&mut snap);
        assert_eq!(snap.get(id::DEATH_SEQ), &Value::I32(1));
        assert_eq!(snap.get(id::DEATH_CAUSE), &Value::Str("Crashed the DRAK Cutlass Black (nose, 90 m/s)".into()));
        assert_eq!(snap.get(id::DEATH_WHERE), &Value::Str("Levski".into()));
        assert_eq!(snap.get(id::RECAP3), &Value::Str("0|8|50|97|32|100|1.0".into()));
        assert_eq!(snap.get(id::RECAP0), &Value::Str("10|88|50|117|352|100|1.0".into()));
        // The health falling to nothing a moment later is the same death.
        b.watch_health(Some(1.0), "", 0, end);
        b.watch_health(Some(0.0), "", 0, end);
        b.publish(&mut snap);
        assert_eq!(snap.get(id::DEATH_SEQ), &Value::I32(1));
    }

    #[test]
    fn fights_party_and_crew() {
        let (mut b, mut x) = book();
        let now = Instant::now();
        let kill = LogEvent::VehicleDestroyed { utc_ms: 0, vehicle: "ORIG_m80_1".into(), driver: String::new(), cause: "Jade".into(), level: 2, owner: 77, reason: "Combat".into() };
        assert!(b.handle(&kill, &mut x, "", 0, now));
        let crash = LogEvent::VehicleDestroyed { utc_ms: 0, vehicle: "ORIG_m80_1".into(), driver: String::new(), cause: "Bob".into(), level: 2, owner: 77, reason: "Collision".into() };
        assert!(!b.handle(&crash, &mut x, "", 0, now));
        b.handle(&LogEvent::Crew { utc_ms: 0, who: "Bob".into(), joined: true, channel: String::new() }, &mut x, "", 0, now);
        b.handle(&LogEvent::Crew { utc_ms: 0, who: "Ann".into(), joined: true, channel: String::new() }, &mut x, "", 0, now);
        b.handle(&LogEvent::Crew { utc_ms: 0, who: "Bob".into(), joined: true, channel: "RSI Ursa Medivac : Ann".into() }, &mut x, "", 0, now);
        let mut snap = Snapshot::empty();
        b.publish(&mut snap);
        assert_eq!(snap.get(id::CREW_PARTY), &Value::Str("Ann, Bob".into()));
        assert_eq!(snap.get(id::CREW_ABOARD), &Value::Str("RSI Ursa Medivac : Ann|Bob".into()));
    }

    #[test]
    fn blueprints_from_old_logs() {
        let d = std::env::temp_dir().join(format!("ss-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("LIVE/logbackups")).unwrap();
        std::fs::write(
            d.join("LIVE/logbackups/Game Build(1) 19 Dec 26 (09 50 37).log"),
            "<2026-12-17T06:40:00.000Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted:  Find the Medic: \" [4] to queue. New queue size: 1, MissionId: [m9], ObjectiveId: [] [x]\n\
             <2026-12-17T06:47:05.000Z> [Notice] <EndMission> Ending mission for player. MissionId[m9] Player[Jade] PlayerId[2] CompletionType[Complete] Reason[Mission Ended] [x]\n\
             <2026-12-17T06:47:06.478Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: LifeGuard Refill: \" [47] to queue. New queue size: 2, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [x]\n",
        )
        .unwrap();
        let mut b = Logbook::new(&d.join("data"));
        assert_eq!(b.read_history(&[d.join("LIVE")]), 1);
        assert_eq!(b.book.owned["LifeGuard Refill"].1, "Find the Medic");
        // Read once.
        assert_eq!(b.read_history(&[d.join("LIVE")]), 0);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
