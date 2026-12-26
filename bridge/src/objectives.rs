//! What the tracked contract asks for, line by line.
//!
//! The telemetry sends only the objective at the top of the HUD's list ("Collect and deliver one of
//! the following:") and how many there are. The rest, the things to collect and where they go, is
//! in Game.log: a notice for each objective as it appears, a marker with the drop-off's position,
//! and a line when one is done. This keeps them per mission and finds the one being tracked.

use std::collections::HashMap;

use crate::fields_gen::id;
use crate::gamelog::LogEvent;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const FIELDS: [u16; 8] = [id::OBJ_ITEM0, id::OBJ_ITEM1, id::OBJ_ITEM2, id::OBJ_ITEM3, id::OBJ_ITEM4, id::OBJ_ITEM5, id::OBJ_ITEM6, id::OBJ_ITEM7];

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Open,
    Done,
    Gone,
}

#[derive(Clone, Debug)]
struct Item {
    id: String,
    text: String,
    state: State,
}

#[derive(Default, Debug)]
struct Mission {
    seq: u32,
    title: String,
    def: String,
    items: Vec<Item>,
    /// Objectives finished before their text was seen.
    states: HashMap<String, State>,
    /// Where the markers are: (objective, metres in the body's turning frame).
    markers: Vec<(String, [f64; 3])>,
}

#[derive(Default)]
pub struct Tracker {
    missions: HashMap<String, Mission>,
    seq: u32,
}

/// "0/3 of Pouchweed" -> (0, 3, "Pouchweed").
fn counted(t: &str) -> Option<(u32, u32, &str)> {
    let (n, name) = t.split_once(" of ")?;
    let (have, need) = n.trim().rsplit_once(' ').map_or(n.trim(), |x| x.1).split_once('/')?;
    Some((have.parse().ok()?, need.parse().ok()?, name.trim()))
}

fn text(s: &Snapshot, i: u16) -> String {
    match s.get(i) {
        Value::Str(v) => v.clone(),
        _ => String::new(),
    }
}

fn bare(t: &str) -> String {
    t.trim().trim_end_matches([':', '.', ' ']).to_lowercase()
}

impl Tracker {
    fn mission(&mut self, id: &str) -> &mut Mission {
        if !self.missions.contains_key(id) {
            self.seq += 1;
            let seq = self.seq;
            self.missions.insert(id.to_owned(), Mission { seq, ..Default::default() });
        }
        self.missions.get_mut(id).expect("just added")
    }

    pub fn note_log(&mut self, e: &LogEvent) {
        match e {
            LogEvent::Notice { title, text, mission, objective, .. } if !mission.is_empty() => match title.as_str() {
                "Contract Accepted" => self.mission(mission).title = text.trim().to_owned(),
                "New Objective" if !objective.is_empty() => {
                    let m = self.mission(mission);
                    let text = text.trim().trim_end_matches(':').trim().to_owned();
                    let state = m.states.get(objective).copied().unwrap_or(State::Open);
                    match m.items.iter_mut().find(|i| i.id == *objective) {
                        Some(i) => {
                            i.text = text;
                            i.state = state;
                        }
                        None => m.items.push(Item { id: objective.clone(), text, state }),
                    }
                }
                t if t.starts_with("Objective ") && !objective.is_empty() => {
                    let s = if t.contains("Complete") { State::Done } else { State::Gone };
                    self.set(mission, objective, s);
                }
                _ => {}
            },
            LogEvent::Objective { mission, objective, state, .. } => {
                let s = match state.as_str() {
                    "COMPLETED" | "SUCCEEDED" => State::Done,
                    "FAILED" | "WITHDRAWN" | "ABANDONED" | "CANCELLED" => State::Gone,
                    _ => State::Open,
                };
                self.set(mission, objective, s);
            }
            LogEvent::ContractKind { mission, def, objective, at, .. } => {
                let m = self.mission(mission);
                m.def = crate::gamedata::contract_key(def);
                if let Some(at) = at {
                    if !m.markers.iter().any(|x| x.0 == *objective && x.1 == *at) && m.markers.len() < 32 {
                        m.markers.push((objective.clone(), *at));
                    }
                }
            }
            LogEvent::MissionEnd { mission, .. } => {
                self.missions.remove(mission);
            }
            LogEvent::JoinPu { .. } if self.missions.len() > 60 => {
                // Missions whose end was never logged: only the newest are kept.
                let floor = self.seq.saturating_sub(40);
                self.missions.retain(|_, m| m.seq > floor);
            }
            _ => {}
        }
    }

    fn set(&mut self, mission: &str, objective: &str, s: State) {
        let m = self.mission(mission);
        m.states.insert(objective.to_owned(), s);
        if let Some(i) = m.items.iter_mut().find(|i| i.id == objective) {
            i.state = s;
        }
    }

    /// The mission being tracked: by its contract's id, else the newest with its title.
    fn tracked(&self, cid: &str, title: &str) -> Option<&Mission> {
        let newest = |f: &dyn Fn(&Mission) -> bool| self.missions.values().filter(|m| f(m)).max_by_key(|m| m.seq);
        let t = bare(title);
        newest(&|m| !cid.is_empty() && m.def == cid && (t.is_empty() || bare(&m.title) == t)).or_else(|| newest(&|m| !t.is_empty() && bare(&m.title) == t))
    }

    /// Puts the lines on the snapshot. `place` names a position, `grows` says where a thing is found.
    pub fn publish(&self, snap: &mut Snapshot, place: &dyn Fn([f64; 3]) -> Option<String>, grows: &dyn Fn(&str) -> Option<String>) -> Places {
        let (cid, title, top) = (crate::gamedata::contract_key(&text(snap, id::CONTRACT_ID)), text(snap, id::CONTRACT_TITLE), bare(&text(snap, id::CONTRACT_OBJECTIVE)));
        let has = matches!(snap.get(id::HAS_CONTRACT), Value::Bool(true));
        let m = has.then(|| self.tracked(&cid, &title)).flatten();
        let mut rows: Vec<&Item> = m.map(|m| m.items.iter().filter(|i| bare(&i.text) != top && i.state != State::Gone).collect()).unwrap_or_default();
        // More than fit: what's left to do first, in its order, and the newest of what's done.
        if rows.len() > FIELDS.len() {
            let done = rows.iter().filter(|i| i.state == State::Done).count();
            let drop = (rows.len() - FIELDS.len()).min(done);
            let mut n = 0;
            rows.retain(|i| i.state != State::Done || { n += 1; n > drop });
        }
        let lines: Vec<String> = rows
            .iter()
            .map(|i| {
                let st = if i.state == State::Done { 'x' } else { 'o' };
                let (count, name) = match counted(&i.text) {
                    // "0/3" would go on saying 0 while you gather (the log doesn't say how you're
                    // doing until it's done), so it's how many are wanted.
                    Some((0, need, name)) => (format!("{need}x"), name.to_owned()),
                    Some((have, need, name)) => (format!("{have}/{need}"), name.to_owned()),
                    None => (String::new(), i.text.clone()),
                };
                let clean = |s: &str| s.replace('|', "/");
                let name = clean(&name);
                let name = crate::wire::truncate_utf8(&name, 40);
                let mut l = format!("{st}|{count}|{name}|");
                if !count.is_empty() && st == 'o' {
                    let note = clean(&grows(&bare(name)).unwrap_or_default());
                    l.push_str(crate::wire::truncate_utf8(&note, 62usize.saturating_sub(l.len())));
                }
                l
            })
            .collect();
        for (n, f) in FIELDS.iter().enumerate() {
            snap.put(*f, lines.get(n).map_or(Value::Absent, |l| Value::Str(l.clone())));
        }
        let at = |kind: &str| m.and_then(|m| m.markers.iter().find(|x| x.0.starts_with(kind)).and_then(|x| place(x.1)));
        let p = Places { pickup: at("pickup"), dropoff: at("dropoff") };
        // The place on the page: what the objective named already, else the next stop.
        if text(snap, id::MSN_PLACE).is_empty() {
            let waiting = m.is_some_and(|m| m.items.iter().any(|i| i.id.starts_with("pickup") && i.state == State::Open));
            if let Some(n) = (if waiting { p.pickup.clone() } else { None }).or_else(|| p.dropoff.clone()) {
                snap.put(id::MSN_PLACE, Value::Str(crate::wire::truncate_utf8(&n, 62).to_owned()));
            }
        }
        p
    }
}

/// The places a contract's markers are at.
#[derive(Default, Debug, PartialEq)]
pub struct Places {
    pub pickup: Option<String>,
    pub dropoff: Option<String>,
}

impl Places {
    /// The brief with its blanks filled in: "[Destination]" is where it's delivered.
    pub fn fill(&self, brief: &str) -> String {
        let mut b = brief.to_owned();
        if let Some(d) = &self.dropoff {
            b = b.replace("[Destination]", d);
        }
        if let Some(p) = &self.pickup {
            b = b.replace("[Location]", p);
        }
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: &str = "352951c2-16a6-4bf8-98f3-3161ba5ab1dd";
    fn notice(text: &str, obj: &str) -> String {
        format!("<2026-12-26T09:32:18.243Z> [Notice] <SHUDEvent_OnNotification> Added notification \"{text}: \" [6] to queue. New queue size: 2, MissionId: [{M}], ObjectiveId: [{obj}] [Team_CoreGameplayFeatures][Missions][Comms]")
    }
    fn feed(t: &mut Tracker, line: &str) {
        t.note_log(&crate::gamelog::parse_line(line).unwrap_or_else(|| panic!("not read: {line}")));
    }

    /// A real Rayari contract, as Game.log had it.
    #[test]
    fn the_things_to_collect_and_where_they_go() {
        let mut t = Tracker::default();
        feed(&mut t, &format!("<2026-12-26T09:32:18.239Z> [Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{M}], generator name [Rayari_CareerBoard], contract [Rayari_Intro], contractDefinitionId[f128a86a-5667-4c7b-aab0-c6d982037eb1], objectiveId [dropoff_eacd0014-8c17-4950-b0bc-c483ef44a459_0], markerEntityId [5625], zoneHostId [990905163017], position [x: -882519.440444, y: 193372.592075, z: 440378.745074] [Team_MissionFeatures][Missions]"));
        feed(&mut t, &notice("Contract Accepted:  Interested in Building a Better Future?", ""));
        for (i, x) in ["0/3 of Pouchweed", "0/3 of Sunset Berries", "0/3 of Heart of the Woods", "0/1 of Gatala Fungi"].iter().enumerate() {
            feed(&mut t, &notice(&format!("New Objective: {x}"), &format!("dropoff_eacd0014-8c17-4950-b0bc-c483ef44a459_{i}")));
        }
        feed(&mut t, &notice("New Objective: Collect and deliver one of the following:", "or_eacd0014-8c17-4950-b0bc-c483ef44a459_0_0"));
        let snap = || {
            let mut s = Snapshot::empty();
            s.put(id::HAS_CONTRACT, Value::Bool(true));
            s.put(id::CONTRACT_TITLE, Value::Str("Interested in Building a Better Future?".into()));
            s.put(id::CONTRACT_OBJECTIVE, Value::Str("Collect and deliver one of the following:".into()));
            s
        };
        let place = |p: [f64; 3]| (p[0] < -882_000.0).then(|| "Shubin Hub EBN-082".to_owned());
        let grows = |n: &str| (n == "sunset berries").then(|| "microTech".to_owned());
        let mut s = snap();
        let p = t.publish(&mut s, &place, &grows);
        let row = |s: &Snapshot, i: usize| match s.get(FIELDS[i]) { Value::Str(v) => v.clone(), _ => String::new() };
        assert_eq!([0, 1, 2, 3, 4].map(|i| row(&s, i)), ["o|3x|Pouchweed|", "o|3x|Sunset Berries|microTech", "o|3x|Heart of the Woods|", "o|1x|Gatala Fungi|", ""]);
        assert_eq!(s.get(id::MSN_PLACE), &Value::Str("Shubin Hub EBN-082".into()));
        assert_eq!(p.fill("An initiative at [Destination] needs help"), "An initiative at Shubin Hub EBN-082 needs help");
        // One's delivered.
        feed(&mut t, &format!("<2026-12-26T10:07:00.722Z> [Notice] <ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id {M} - objective_id dropoff_eacd0014-8c17-4950-b0bc-c483ef44a459_1 - state MISSION_OBJECTIVE_STATE_COMPLETED - created 0 - flags=ShowInLog| [Team_GameServices][Missions]"));
        let mut s = snap();
        t.publish(&mut s, &place, &grows);
        assert_eq!(row(&s, 1), "x|3x|Sunset Berries|");
        // Another contract tracked: none of these.
        let mut s = snap();
        s.put(id::CONTRACT_TITLE, Value::Str("Lost Shipment Recovery".into()));
        t.publish(&mut s, &place, &grows);
        assert_eq!(row(&s, 0), "");
        feed(&mut t, &format!("<2026-12-26T10:27:04.873Z> [Notice] <MissionEnded> Received MissionEnded push message for: mission_id {M} - mission_state MISSION_STATE_COMPLETED [Team_GameServices][Missions]"));
        assert!(t.missions.is_empty());
    }

    #[test]
    fn long_lists_drop_what_is_done_first() {
        let mut t = Tracker::default();
        t.mission("m").title = "Haul".into();
        for i in 0..11 {
            t.mission("m").items.push(Item { id: format!("dropoff_{i}"), text: format!("Step {i}"), state: if i < 4 { State::Done } else { State::Open } });
        }
        let mut s = Snapshot::empty();
        s.put(id::HAS_CONTRACT, Value::Bool(true));
        s.put(id::CONTRACT_TITLE, Value::Str("Haul".into()));
        t.publish(&mut s, &|_| None, &|_| None);
        assert_eq!(s.get(FIELDS[0]), &Value::Str("x||Step 3|".into()));
        assert_eq!(s.get(FIELDS[7]), &Value::Str("o||Step 10|".into()));
    }
}
