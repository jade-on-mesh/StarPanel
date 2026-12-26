//! The Comms page: the messages the game writes to Game.log (party and friend notices, the hangar
//! queue, mission contacts, the law, medical alerts), newest first. The game doesn't log hails or
//! chat, so neither shows here.

use crate::fields_gen::id;
use crate::gamelog::LogEvent;
use crate::snapshot::Snapshot;
use crate::wire::{truncate_utf8, Value};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const ROWS: [u16; 6] = [id::COMMS_1, id::COMMS_2, id::COMMS_3, id::COMMS_4, id::COMMS_5, id::COMMS_6];

#[derive(Clone, Debug, PartialEq)]
pub struct Msg {
    /// A hangar/ATC, P party, F friend, C contract giver, L law, M medical.
    pub kind: char,
    pub text: String,
    pub at: Instant,
}

#[derive(Default)]
pub struct Comms {
    list: VecDeque<Msg>,
    count: i32,
    /// When you last entered a jurisdiction (the log's time).
    entered_ms: i64,
    /// What the companion could say about the newest message (canned, no names).
    pub spoken: Option<&'static str>,
}

/// What a notice means on the Comms page, and what the companion might say about it. None for
/// notices that belong elsewhere (jurisdictions, objectives, transactions, channels).
pub fn classify(title: &str, text: &str) -> Option<(char, String, Option<&'static str>)> {
    let t = title.trim();
    let both = |a: &str| if text.is_empty() { a.to_owned() } else { format!("{a}: {text}") };
    Some(match t {
        "Hangar Request Completed" => ('A', "Hangar ready".into(), Some("Your hangar's ready.")),
        _ if t.starts_with("Joined hangar queue") => ('A', "In the hangar queue".into(), None),
        _ if t.starts_with("Restricted Area - Vehicles Will Be Impounded") => ('A', "Restricted area: vehicles will be impounded".into(), Some("Careful, ships left here get impounded.")),
        _ if t.starts_with("Vehicle Impounded") => ('L', both("Ship impounded"), Some("They've impounded the ship.")),
        "Party Invite Received" => ('P', if text.is_empty() { "Party invite".into() } else { format!("{text} invited you to a party") }, Some("You've got a party invite.")),
        "New Party Leader" => ('P', if text.is_empty() { "New party leader".into() } else { text.trim_end_matches('.').to_owned() }, None),
        "New Member Joined" => ('P', text.split(" has joined").next().map(|w| format!("{w} joined")).unwrap_or_else(|| "Someone joined".into()), None),
        _ if t.starts_with("You have joined") && text.is_empty() && t.ends_with("party") => ('P', "You joined the party".into(), None),
        _ if t.contains("has started to QT to your current location") => {
            let who = t.split(" has started").next().unwrap_or("");
            ('P', format!("{who} is jumping to you"), Some("Someone from the party is jumping to us."))
        }
        "Friend Added" => ('F', if text.is_empty() { "New friend".into() } else { format!("{text} is now a friend") }, None),
        _ if t.starts_with("CrimeStat Rating Increased") => ('L', "CrimeStat up".into(), Some("Your CrimeStat just went up.")),
        _ if t.starts_with("Crime Committed") => ('L', both("Crime"), None),
        _ if t.starts_with("Standby, Local Emergency Services Are En Route") => ('M', "Emergency services on the way".into(), None),
        _ if t.contains("Injury Detected") => ('M', t.replace(" - Tier", ", tier").replace(" Treatment Required", " treatment"), None),
        _ => return None,
    })
}

fn age(d: Duration) -> String {
    let s = d.as_secs();
    if s < 60 {
        "now".into()
    } else if s < 3600 {
        format!("{}m", s / 60)
    } else {
        format!("{}h", s / 3600)
    }
}

impl Comms {
    fn push(&mut self, kind: char, text: String, now: Instant) {
        // The same message again within a minute is the game repeating itself.
        if self.list.iter().any(|m| m.kind == kind && m.text == text && now.duration_since(m.at) < Duration::from_secs(60)) {
            return;
        }
        self.list.push_front(Msg { kind, text, at: now });
        self.list.truncate(ROWS.len());
        self.count += 1;
    }

    /// One event from Game.log. Returns true when it added a message.
    pub fn note_log(&mut self, e: &LogEvent, now: Instant) -> bool {
        let before = self.count;
        match e {
            LogEvent::Notice { title, text, utc_ms, .. } => {
                if crate::logbook::entered_jurisdiction(title).is_some() {
                    self.entered_ms = *utc_ms;
                }
                // Coming back to where you're wanted gives the same notice as a new crime.
                let back = title.starts_with("CrimeStat Rating Increased") && (0..=2000).contains(&(utc_ms - self.entered_ms));
                if back {
                    self.push('L', "You're wanted here".into(), now);
                    if self.count != before {
                        self.spoken = Some("You're wanted here.");
                    }
                } else if let Some((k, t, say)) = classify(title, text) {
                    self.push(k, t, now);
                    if self.count != before {
                        self.spoken = say;
                    }
                }
            }
            LogEvent::MissionComms { org, contact, stage, .. } => {
                let who = match (contact.is_empty(), org.is_empty()) {
                    (false, false) => format!("{contact}, {org}"),
                    (false, true) => contact.clone(),
                    _ => org.clone(),
                };
                let what = match stage.as_str() {
                    "accept" => "contract accepted",
                    "intro" => "briefing",
                    _ => "update",
                };
                self.push('C', format!("{who}: {what}"), now);
                if self.count != before {
                    self.spoken = Some("Message from your contract giver.");
                }
            }
            _ => {}
        }
        self.count != before
    }

    pub fn list(&self) -> impl Iterator<Item = &Msg> {
        self.list.iter()
    }

    pub fn apply(&self, snap: &mut Snapshot, now: Instant) {
        for (i, f) in ROWS.iter().enumerate() {
            snap.put(
                *f,
                match self.list.get(i) {
                    Some(m) => {
                        let s = format!("{}{}|{}", m.kind, age(now.duration_since(m.at)), m.text);
                        Value::Str(truncate_utf8(&s, 63).to_owned())
                    }
                    None => Value::Absent,
                },
            );
        }
        snap.put(id::COMMS_NEW, Value::I32(self.count));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(title: &str, text: &str) -> LogEvent {
        LogEvent::Notice { utc_ms: 0, id: 1, title: title.into(), text: text.into(), mission: String::new(), objective: String::new() }
    }

    #[test]
    fn sorts_the_log_into_messages() {
        let t = Instant::now();
        let mut c = Comms::default();
        assert!(!c.note_log(&notice("Entered Monitored Space", ""), t));
        assert!(c.note_log(&notice("Party Invite Received", "Lorelai"), t));
        assert_eq!(c.spoken, Some("You've got a party invite."));
        assert!(c.note_log(&notice("Hangar Request Completed", ""), t));
        assert!(!c.note_log(&notice("Hangar Request Completed", ""), t + Duration::from_secs(5)));
        assert!(c.note_log(&LogEvent::MissionComms { utc_ms: 0, org: "Bounty Hunter Guild".into(), contact: "Agnor Kent".into(), stage: "accept".into() }, t));
        assert!(c.note_log(&notice("Draal_Iskaldur has started to QT to your current location.", ""), t));
        let mut s = Snapshot::empty();
        c.apply(&mut s, t + Duration::from_secs(130));
        assert_eq!(s.get(id::COMMS_1), &Value::Str("P2m|Draal_Iskaldur is jumping to you".into()));
        assert_eq!(s.get(id::COMMS_2), &Value::Str("C2m|Agnor Kent, Bounty Hunter Guild: contract accepted".into()));
        assert_eq!(s.get(id::COMMS_3), &Value::Str("A2m|Hangar ready".into()));
        assert_eq!(s.get(id::COMMS_4), &Value::Str("P2m|Lorelai invited you to a party".into()));
        assert_eq!(s.get(id::COMMS_5), &Value::Absent);
        assert_eq!(s.get(id::COMMS_NEW), &Value::I32(4));
    }

    #[test]
    fn keeps_six() {
        let t = Instant::now();
        let mut c = Comms::default();
        for i in 0..9 {
            c.note_log(&notice("Friend Added", &format!("P{i}")), t);
        }
        assert_eq!(c.list().count(), 6);
        assert_eq!(c.list().next().unwrap().text, "P8 is now a friend");
    }
}
