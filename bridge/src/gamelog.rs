//! Reads what the game writes about you in its own log (Game.log in the channel folder): deaths and
//! crashes, ships destroyed and who by, the server you're on, contracts and objectives, blueprints,
//! injuries, purchases, fines, insurance claims, where you are (monitored space, private property)
//! and who's in your party or aboard. The telemetry SDK reports none of these. Only lines written
//! after the bridge starts are read live; `history` reads older logs for the blueprints you own.
//!
//! The line shapes were checked against Star Citizen 5.0 logs. `<Actor Death>` and `<Vehicle
//! Destruction>` (the 3.x/4.x combat lines) no longer appear, but are still read for old logs.
//! Several patterns follow SC Bridge Companion (MIT) and QuantumWake's log notes (Apache-2.0); see
//! THIRD_PARTY_NOTICES.md.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// Something the log said happened.
#[derive(Debug, Clone, PartialEq)]
pub enum LogEvent {
    /// An actor died: victim, killer, weapon, damage type (logs before 4.9).
    ActorDeath { utc_ms: i64, victim: String, killer: String, weapon: String, damage: String },
    /// A vehicle reached destruction level `level` (1 disabled, 2 destroyed). `owner` is the owner's
    /// player id (0 unknown), `reason` the game's word for it (Combat, Collision, SelfDestruct...).
    VehicleDestroyed { utc_ms: i64, vehicle: String, driver: String, cause: String, level: u8, owner: u64, reason: String },
    /// A line saying a refinery order finished (the whole line, to match the station).
    RefineryDone(String),
    /// Your character died (`<[ActorState] Dead>`): the actor and the zone it was in.
    ActorDead { utc_ms: i64, actor: String, zone: String },
    /// A vehicle you were piloting hit something hard enough to end it.
    FatalCollision { utc_ms: i64, vehicle: String, part: String, zone: String, speed: f32, pilot: bool },
    /// A HUD notification, once per queue entry: "Received Blueprint: Corbel Core: " -> title
    /// "Received Blueprint", text "Corbel Core". `mission` is its mission id, empty if none.
    Notice { utc_ms: i64, id: u32, title: String, text: String, mission: String, objective: String },
    /// Placed on a server: its shard id, e.g. "pub_use1b_13468618_040".
    JoinPu { utc_ms: i64, shard: String },
    /// Left a server; the line names you (handle, player id) and how long you were there.
    Disconnected { utc_ms: i64, reason: String, handle: String, geid: u64, uptime_s: f32 },
    /// Something was put on a character: who, the item's class, and the port (Armor_Helmet...).
    /// Something put on you (worn, holstered, in your hand): its class, its own number, where.
    Attached { actor: String, class: String, id: u64, port: String },
    /// An inventory was opened: "Lootable_Container_Small_1030709519844", a backpack's, and its number.
    InvOpen { utc_ms: i64, name: String, id: u64 },
    /// A mission ended for you: id and how ("Complete", "Fail", "Abandon"...).
    MissionEnd { utc_ms: i64, mission: String, how: String },
    /// An objective changed: mission id, objective id ("pickup_<id>_1"...), state (COMPLETED...).
    Objective { utc_ms: i64, mission: String, objective: String, state: String },
    /// The archetype behind a mission id, e.g. "Covalex_Stanton_VeryHard_RecoverCargo".
    /// With its definition's id, the objective the marker is for and where it is (metres, in the
    /// turning frame of the body it's on).
    ContractKind { mission: String, contract: String, def: String, objective: String, at: Option<[f64; 3]> },
    /// You asked a shop to sell you something: shop, item class, price and quantity.
    ShopBuy { utc_ms: i64, shop: String, item: String, price: f64, quantity: u32 },
    /// A shop's answer: success or not, and buying or selling.
    ShopResult { utc_ms: i64, shop: String, ok: bool, kind: String },
    /// The location whose inventory you can reach changed: its number.
    InvHere { utc_ms: i64, loc: u64 },
    /// You opened a location's inventory: the game's name for it.
    InvName { utc_ms: i64, name: String },
    /// Something of yours put in, moved, taken out or dropped ("Store", "Move", "Interaction",
    /// "Drop"): from and to which inventory, its class and its own number.
    InvMove { utc_ms: i64, kind: String, from: String, to: String, class: String, entity: u64 },
    /// An insurance claim was sent, or answered (`ok`).
    Claim { utc_ms: i64, sent: bool, ok: bool },
    /// The quantum drive arrived.
    QtArrived { utc_ms: i64 },
    /// Someone joined or left your party (`channel` empty) or a ship's channel ("Ship : Owner").
    Crew { utc_ms: i64, who: String, joined: bool, channel: String },
    /// A mission contact speaking to you: "Agnor Kent" of "Bounty Hunter Guild", at a stage
    /// ("accept", "intro", "update").
    MissionComms { utc_ms: i64, org: String, contact: String, stage: String },
}

fn quoted_after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    let i = line.find(marker)? + marker.len();
    let rest = &line[i..];
    let a = rest.find('\'')? + 1;
    let z = rest[a..].find('\'')? + a;
    Some(&rest[a..z])
}

/// The text inside `name[...]`, e.g. bracket(line, "shard") for "shard[pub_use1b_1]".
fn bracket<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}[");
    let i = line.find(&key)? + key.len();
    let z = line[i..].find(']')? + i;
    Some(&line[i..z])
}

/// The word after `key ` up to the next space or the end, e.g. after("state ", ...).
fn word_after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let i = line.find(key)? + key.len();
    line[i..].split_whitespace().next()
}

fn timestamp(line: &str) -> i64 {
    line.strip_prefix('<')
        .and_then(|r| r.split('>').next())
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map_or(0, |t| t.timestamp_millis())
}

/// The text after the timestamp of a continuation line ("<ts>    Bob has joined the party."), or
/// None for a line with a severity tag.
fn continuation(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('<')?.split_once('>')?.1;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let t = rest.trim();
    (!t.starts_with('[') && !t.starts_with('<') && !t.starts_with('"')).then_some(t)
}

/// Splits "Received Blueprint: Corbel Core: " into ("Received Blueprint", "Corbel Core"); a bare
/// "Put a Stop to Hiroyuki Cutler: " gives (that, "").
fn split_notice(n: &str) -> (String, String) {
    let n = n.trim().trim_end_matches(':').trim();
    match n.split_once(':') {
        Some((a, b)) => (a.trim().to_owned(), b.trim().trim_end_matches(':').trim().to_owned()),
        None => (n.to_owned(), String::new()),
    }
}

/// Parses one log line.
/// A notice over two lines: "Friend Added\nLorelai" gives ("Friend Added", "Lorelai"); "Lorelai\n
/// Party Invite Received: Accept Invitation?" gives ("Party Invite Received", "Lorelai").
fn split_multi(n: &str) -> (String, String) {
    let Some((a, b)) = n.split_once('\n') else { return split_notice(n) };
    let (b1, b2) = split_notice(&b.replace('\n', " "));
    if b2.is_empty() || a.contains(' ') {
        (a.trim().to_owned(), b1)
    } else {
        (b1, a.trim().to_owned())
    }
}

/// Joins a notification that the game wrote over several lines (its text has line breaks) back
/// into one line. Feed it every line; it gives back the lines to parse.
#[derive(Default)]
pub struct Joiner {
    pending: Option<(String, u8)>,
}

impl Joiner {
    pub fn feed(&mut self, line: &str) -> Vec<String> {
        let mut out = Vec::new();
        if let Some((mut p, n)) = self.pending.take() {
            match continuation(line).or_else(|| bare_continuation(line)) {
                Some(t) => {
                    p.push('\n');
                    p.push_str(t);
                    if t.contains('"') || n >= 4 {
                        out.push(p);
                    } else {
                        self.pending = Some((p, n + 1));
                    }
                    // The line on its own too ("Bob has joined the channel …" is a crew event).
                    out.push(line.to_owned());
                    return out;
                }
                None => out.push(p),
            }
        }
        if let Some(i) = line.find("Added notification \"") {
            if !line[i + 20..].contains('"') {
                self.pending = Some((line.to_owned(), 1));
                return out;
            }
        }
        out.push(line.to_owned());
        out
    }
}

/// A continuation line with a single space after the timestamp ("<ts> Lorelai: \" [29] to queue").
fn bare_continuation(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('<')?.split_once('>')?.1;
    let t = rest.strip_prefix(' ')?;
    (!t.starts_with('[') && !t.starts_with('<')).then_some(t.trim_end())
}

/// "AgnorKent" → "Agnor Kent", "BountyHunterGuild" → "Bounty Hunter Guild".
fn spaced(s: &str) -> String {
    let mut o = String::new();
    let mut prev_lower = false;
    for c in s.chars() {
        if c.is_uppercase() && prev_lower {
            o.push(' ');
        }
        prev_lower = c.is_lowercase() || c.is_ascii_digit();
        o.push(c);
    }
    o
}

pub fn parse_line(line: &str) -> Option<LogEvent> {
    let utc_ms = || timestamp(line);
    if line.contains("<CommsNotifications> SendCommsNotification") {
        let tags = line.split("SendCommsNotification +").nth(1)?.split(" - ").next()?;
        let (mut org, mut contact, mut stage) = (String::new(), String::new(), String::new());
        for t in tags.split(',') {
            let t = t.trim().trim_start_matches("Missions.");
            if let Some(o) = t.strip_prefix("Organization.") {
                let mut parts = o.split('.');
                let a = parts.next().unwrap_or("");
                if org.is_empty() {
                    org = spaced(a);
                }
                if let Some(c) = parts.next() {
                    contact = spaced(c);
                }
            } else if t.ends_with("MissionAccept") {
                stage = "accept".into();
            } else if t.ends_with("MissionIntro") && stage.is_empty() {
                stage = "intro".into();
            } else if t.starts_with("MissionPhase.") && stage.is_empty() {
                stage = "update".into();
            }
        }
        if org.is_empty() && contact.is_empty() {
            return None;
        }
        return Some(LogEvent::MissionComms { utc_ms: utc_ms(), org, contact, stage: if stage.is_empty() { "update".into() } else { stage } });
    }
    if line.contains("<SHUDEvent_OnNotification>") {
        let i = line.find("Added notification \"")? + 20;
        let z = line[i..].find('"')? + i;
        let id = line[z..].split('[').nth(1)?.split(']').next()?.trim().parse().ok()?;
        let (title, text) = split_multi(&line[i..z]);
        let mission = bracket(line, "MissionId: ").unwrap_or("").to_owned();
        let mission = if mission.starts_with("00000000-0000-0000-0000") { String::new() } else { mission };
        let objective = bracket(line, "ObjectiveId: ").unwrap_or("").to_owned();
        return Some(LogEvent::Notice { utc_ms: utc_ms(), id, title, text, mission, objective });
    }
    if line.contains("<AttachmentReceived>") {
        let actor = line.split("Player[").nth(1)?.split(']').next()?.to_owned();
        let mut thing = line.split("Attachment[").nth(1)?.split(']').next()?.split(',').skip(1);
        let class = thing.next()?.trim().to_owned();
        let id = thing.next().and_then(|n| n.trim().parse().ok()).unwrap_or(0);
        let port = line.split("Port[").nth(1)?.split(']').next()?.to_owned();
        return Some(LogEvent::Attached { actor, class, id, port });
    }
    if line.contains("<Inventory Token Flow> Requesting") {
        let (name, id) = bracket(line, "Inventory")?.rsplit_once(',')?;
        return Some(LogEvent::InvOpen { utc_ms: utc_ms(), name: name.trim().to_owned(), id: id.trim().parse().ok()? });
    }
    if line.contains("<Update Inventory Location>") {
        let loc = line.split("Location [").last()?.split("-> [").nth(1)?.split(']').next()?.parse().ok()?;
        return Some(LogEvent::InvHere { utc_ms: utc_ms(), loc });
    }
    if line.contains("<RequestLocationInventory>") {
        return Some(LogEvent::InvName { utc_ms: utc_ms(), name: bracket(line, "Location")?.to_owned() });
    }
    if line.contains("<Add Inventory Management Move>") {
        let kind = bracket(line, "Type")?.to_owned();
        if !matches!(kind.as_str(), "Store" | "Move" | "Stack" | "Interaction" | "Drop") {
            return None;
        }
        let entity = bracket(line, "StoredEntity").unwrap_or("");
        return Some(LogEvent::InvMove {
            utc_ms: utc_ms(),
            kind,
            from: bracket(line, "SourceInventory")?.to_owned(),
            to: bracket(line, "TargetInventory")?.to_owned(),
            class: bracket(line, "ItemClass").unwrap_or("").to_owned(),
            entity: entity.rsplit('_').next().and_then(|n| n.parse().ok()).unwrap_or(0),
        });
    }
    if line.contains("<[ActorState] Dead>") {
        return Some(LogEvent::ActorDead { utc_ms: utc_ms(), actor: quoted_after(line, "Actor")?.to_owned(), zone: quoted_after(line, "from zone").unwrap_or("").to_owned() });
    }
    if line.contains("<FatalCollision>") {
        let vehicle = line.split("occured for vehicle ").nth(1)?.split_whitespace().next()?.to_owned();
        let part = line.split("Part: ").nth(1).and_then(|r| r.split(',').next()).unwrap_or("").to_owned();
        let zone = line.split("Zone: ").nth(1).and_then(|r| r.split([',', ']']).next()).unwrap_or("").trim().to_owned();
        let v: Vec<f32> = line
            .split("Relative Vel: ")
            .nth(1)
            .map(|r| r.split(", C").next().unwrap_or(r).split(',').filter_map(|p| p.split(':').nth(1)?.trim().parse().ok()).collect())
            .unwrap_or_default();
        let speed = if v.len() == 3 { (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() } else { 0.0 };
        return Some(LogEvent::FatalCollision { utc_ms: utc_ms(), vehicle, part, zone, speed, pilot: line.contains("PlayerPilot: 1") });
    }
    if line.contains("<Vehicle Destroyed>") {
        let n = |s: &str| s.parse().unwrap_or(0);
        let lv = line.split("level [").nth(1).and_then(|r| r.split("-> [").nth(1)).and_then(|r| r.split(']').next()).map_or(0, n) as u8;
        return Some(LogEvent::VehicleDestroyed {
            utc_ms: utc_ms(),
            vehicle: quoted_after(line, "Vehicle")?.to_owned(),
            driver: String::new(),
            cause: quoted_after(line, "killer").unwrap_or("").to_owned(),
            level: lv,
            owner: bracket(line, "owner player ").map_or(0, |s| s.parse().unwrap_or(0)),
            reason: bracket(line, "reason ").unwrap_or("").to_owned(),
        });
    }
    if line.contains("<Join PU>") {
        return Some(LogEvent::JoinPu { utc_ms: utc_ms(), shard: bracket(line, "shard")?.to_owned() });
    }
    if line.contains("<Channel Disconnected>") {
        let q = |k: &str| line.split(&format!("{k}=\"")).nth(1).and_then(|r| r.split('"').next()).unwrap_or("").to_owned();
        let geid = word_after(line, "playerGEID=").and_then(|w| w.parse().ok()).unwrap_or(0);
        let up = word_after(line, "uptime_secs=").and_then(|w| w.parse().ok()).unwrap_or(0.0);
        return Some(LogEvent::Disconnected { utc_ms: utc_ms(), reason: q("reason"), handle: q("nickname"), geid, uptime_s: up });
    }
    if line.contains("<EndMission>") {
        return Some(LogEvent::MissionEnd { utc_ms: utc_ms(), mission: bracket(line, "MissionId")?.to_owned(), how: bracket(line, "CompletionType").unwrap_or("").to_owned() });
    }
    if line.contains("<MissionEnded>") {
        let state = word_after(line, "mission_state ")?.trim_start_matches("MISSION_STATE_");
        let how = match state {
            "COMPLETED" | "SUCCEEDED" => "Complete",
            "FAILED" => "Fail",
            "ABANDONED" | "WITHDRAWN" => "Abandon",
            other => other,
        };
        return Some(LogEvent::MissionEnd { utc_ms: utc_ms(), mission: word_after(line, "mission_id ")?.to_owned(), how: how.to_owned() });
    }
    if line.contains("<ObjectiveUpserted>") {
        return Some(LogEvent::Objective {
            utc_ms: utc_ms(),
            mission: word_after(line, "mission_id ")?.to_owned(),
            objective: word_after(line, "objective_id ")?.to_owned(),
            state: word_after(line, "state ")?.trim_start_matches("MISSION_OBJECTIVE_STATE_").to_owned(),
        });
    }
    if line.contains("Creating objective marker: missionId") {
        let at = bracket(line, "position ").and_then(|p| {
            let v: Vec<f64> = p.split(',').filter_map(|x| x.split_once(':')?.1.trim().parse().ok()).collect();
            v.try_into().ok()
        });
        return Some(LogEvent::ContractKind {
            mission: bracket(line, "missionId ")?.to_owned(),
            contract: bracket(line, "contract ")?.to_owned(),
            def: bracket(line, "contractDefinitionId").unwrap_or("").to_owned(),
            objective: bracket(line, "objectiveId ").unwrap_or("").to_owned(),
            at,
        });
    }
    if line.contains("SShopBuyRequest") {
        return Some(LogEvent::ShopBuy {
            utc_ms: utc_ms(),
            shop: bracket(line, "shopName")?.to_owned(),
            item: bracket(line, "itemName").unwrap_or("").to_owned(),
            price: bracket(line, "client_price").and_then(|p| p.parse().ok()).unwrap_or(0.0),
            quantity: bracket(line, "quantity").and_then(|p| p.parse().ok()).unwrap_or(1),
        });
    }
    if line.contains("ShopFlowResponse") && line.contains("result[") {
        return Some(LogEvent::ShopResult {
            utc_ms: utc_ms(),
            shop: bracket(line, "shopName").unwrap_or("").to_owned(),
            ok: bracket(line, "result") == Some("Success"),
            kind: bracket(line, "type").unwrap_or("").to_owned(),
        });
    }
    if line.contains("<Claim request sent>") {
        return Some(LogEvent::Claim { utc_ms: utc_ms(), sent: true, ok: true });
    }
    if line.contains("<RmTokenResponseClaim>") {
        return Some(LogEvent::Claim { utc_ms: utc_ms(), sent: false, ok: line.contains("result: Success") });
    }
    if line.contains("OnQuantumDriveArrived") {
        return Some(LogEvent::QtArrived { utc_ms: utc_ms() });
    }
    if line.contains("<Actor Death>") {
        return Some(LogEvent::ActorDeath {
            utc_ms: utc_ms(),
            victim: quoted_after(line, "CActor::Kill:")?.to_owned(),
            killer: quoted_after(line, "killed by")?.to_owned(),
            weapon: quoted_after(line, "using").unwrap_or("").to_owned(),
            damage: quoted_after(line, "damage type").unwrap_or("").to_owned(),
        });
    }
    if line.contains("<Vehicle Destruction>") {
        let level = line
            .split("destroy level ")
            .nth(1)
            .and_then(|r| r.split(" to ").nth(1))
            .and_then(|r| r.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        return Some(LogEvent::VehicleDestroyed {
            utc_ms: utc_ms(),
            vehicle: quoted_after(line, "Vehicle")?.to_owned(),
            driver: quoted_after(line, "driven by").unwrap_or("").to_owned(),
            cause: quoted_after(line, "caused by").unwrap_or("").to_owned(),
            level,
            owner: 0,
            reason: quoted_after(line, " with ").unwrap_or("").to_owned(),
        });
    }
    if let Some(t) = continuation(line) {
        // "Bob has joined the party." / "Bob has left the channel 'RSI Ursa Medivac : Ann'."
        for (verb, joined) in [(" has joined the ", true), (" has left the ", false)] {
            if let Some((who, rest)) = t.split_once(verb) {
                if who.contains(' ') || who.is_empty() {
                    continue;
                }
                let channel = if rest.starts_with("party") { String::new() } else { rest.split('\'').nth(1).unwrap_or("").to_owned() };
                if rest.starts_with("party") || rest.starts_with("channel") {
                    return Some(LogEvent::Crew { utc_ms: utc_ms(), who: who.to_owned(), joined, channel });
                }
            }
        }
        return None;
    }
    if crate::refinery::is_done_line(line) {
        return Some(LogEvent::RefineryDone(line.chars().take(400).collect()));
    }
    None
}

/// When an event happened, UTC ms, if the line said.
pub fn utc_of(e: &LogEvent) -> Option<i64> {
    let t = match e {
        LogEvent::ActorDeath { utc_ms, .. }
        | LogEvent::VehicleDestroyed { utc_ms, .. }
        | LogEvent::ActorDead { utc_ms, .. }
        | LogEvent::FatalCollision { utc_ms, .. }
        | LogEvent::Notice { utc_ms, .. }
        | LogEvent::JoinPu { utc_ms, .. }
        | LogEvent::Disconnected { utc_ms, .. }
        | LogEvent::MissionEnd { utc_ms, .. }
        | LogEvent::Objective { utc_ms, .. }
        | LogEvent::ShopBuy { utc_ms, .. }
        | LogEvent::ShopResult { utc_ms, .. }
        | LogEvent::Claim { utc_ms, .. }
        | LogEvent::InvHere { utc_ms, .. }
        | LogEvent::InvName { utc_ms, .. }
        | LogEvent::InvMove { utc_ms, .. }
        | LogEvent::InvOpen { utc_ms, .. }
        | LogEvent::QtArrived { utc_ms }
        | LogEvent::Crew { utc_ms, .. }
        | LogEvent::MissionComms { utc_ms, .. } => *utc_ms,
        LogEvent::RefineryDone(_) | LogEvent::ContractKind { .. } | LogEvent::Attached { .. } => 0,
    };
    (t > 0).then_some(t)
}

/// "ANVL_Hornet_F7A_Mk2_8912345" -> "ANVL Hornet F7A Mk2"; NPC actor names -> "NPC".
pub fn tidy_name(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("pu_") || lower.contains("_npc_") || lower.starts_with("npc_") || lower.contains("_ai_") {
        return "NPC".to_owned();
    }
    let mut parts: Vec<&str> = s.split('_').collect();
    while parts.len() > 1 && parts.last().is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        parts.pop();
    }
    parts.join(" ")
}

/// Weapon name as the game shows it: "KLWE_LaserRepeater_S3_123" -> "CF-337 Panther Repeater".
pub fn tidy_weapon(s: &str) -> String {
    crate::weapons::display(s)
}

/// Turns an event into a combat log entry (kind, text) from the player's point of view: `player`
/// is your handle, `geid` your player id (0 if not known yet).
pub fn describe(e: &LogEvent, player: &str, geid: u64) -> Option<(char, String)> {
    let me = |n: &str| !player.is_empty() && n.eq_ignore_ascii_case(player);
    match e {
        LogEvent::ActorDeath { victim, killer, weapon, damage, .. } => {
            let how = if weapon.is_empty() || weapon == "unknown" { damage.clone() } else { tidy_weapon(weapon) };
            if me(victim) {
                if me(killer) || killer.is_empty() || killer == "unknown" {
                    Some(('D', format!("You died ({})", if damage.is_empty() { "unknown" } else { damage })))
                } else {
                    Some(('D', format!("Killed by {} ({how})", tidy_name(killer))))
                }
            } else if me(killer) {
                Some(('K', format!("Killed {} ({how})", tidy_name(victim))))
            } else {
                None
            }
        }
        LogEvent::ActorDead { actor, .. } if me(actor) => Some(('D', "You died".to_owned())),
        LogEvent::FatalCollision { vehicle, part, speed, pilot: true, .. } => {
            let at = if *speed > 0.5 { format!(", {:.0} m/s", speed) } else { String::new() };
            let part = if part.is_empty() { String::new() } else { format!("{}{at}", part.to_lowercase()) };
            Some(('V', format!("Crashed the {}{}", tidy_name(vehicle), if part.is_empty() { String::new() } else { format!(" ({part})") })))
        }
        LogEvent::VehicleDestroyed { vehicle, driver, cause, level, owner, reason, .. } => {
            let v = tidy_name(vehicle);
            let what = if *level >= 2 { "destroyed" } else { "disabled" };
            let mine = (geid != 0 && *owner == geid) || me(driver);
            let why = if reason.is_empty() || reason == "Combat" { String::new() } else { format!(" ({})", reason_words(reason)) };
            if mine && *level >= 1 {
                let by = if cause.is_empty() || me(cause) || cause.eq_ignore_ascii_case("unknown") { String::new() } else { format!(" by {}", tidy_name(cause)) };
                Some(('V', format!("Your {v} {what}{by}{why}")))
            } else if me(cause) && reason != "SelfDestruct" && reason != "BoundaryViolation" {
                Some(('V', format!("{v} {what}{why}")))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The game's reason word in plain English.
pub fn reason_words(r: &str) -> String {
    match r {
        "SelfDestruct" => "self-destruct".into(),
        "BoundaryViolation" => "left the area".into(),
        "ShipItemCritical" => "critical component failure".into(),
        "GameRules" => "game rules".into(),
        other => other.to_lowercase(),
    }
}

fn newest_log(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .map(|d| d.join("Game.log"))
        .filter(|p| p.is_file())
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

/// Follows Game.log on a thread and sends what it finds. Starts at the end of the current file;
/// when the game starts a new log (the file shrinks or is replaced), reads the new one from the top.
/// What's in the log the game is writing now: contracts taken before StarScreen started.
pub fn so_far(game_dir: Option<&Path>) -> Vec<LogEvent> {
    let Some(bytes) = newest_log(&crate::passphrase::channel_dirs(game_dir)).and_then(|p| std::fs::read(p).ok()) else { return Vec::new() };
    let mut j = Joiner::default();
    String::from_utf8_lossy(&bytes).lines().flat_map(|l| j.feed(l.trim_end())).filter_map(|l| parse_line(&l)).collect()
}

pub fn follow(game_dir: Option<PathBuf>, tx: mpsc::Sender<LogEvent>) {
    std::thread::spawn(move || {
        let dirs = crate::passphrase::channel_dirs(game_dir.as_deref());
        let mut path: Option<PathBuf> = None;
        let mut pos: u64 = 0;
        let mut partial = String::new();
        let mut joiner = Joiner::default();
        let mut first = true;
        loop {
            if let Some(p) = newest_log(&dirs) {
                let len = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                if path.as_deref() != Some(p.as_path()) || len < pos {
                    pos = if first { len } else { 0 };
                    partial.clear();
                    if path.is_none() {
                        tracing::info!("reading the combat log from {}", p.display());
                    }
                    path = Some(p.clone());
                }
                first = false;
                if len > pos {
                    if let Ok(chunk) = read_from(&p, pos, len) {
                        pos = len;
                        partial.push_str(&String::from_utf8_lossy(&chunk));
                        while let Some(i) = partial.find('\n') {
                            let raw: String = partial.drain(..=i).collect();
                            for line in joiner.feed(raw.trim_end()) {
                                if let Some(e) = parse_line(&line) {
                                    if tx.send(e).is_err() {
                                        return;
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                first = false;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

fn read_from(p: &Path, from: u64, to: u64) -> std::io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(p)?;
    f.seek(SeekFrom::Start(from))?;
    let mut buf = Vec::with_capacity((to - from).min(4 << 20) as usize);
    f.take((to - from).min(4 << 20)).read_to_end(&mut buf)?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEATH: &str = "<2026-12-19T09:41:20.123Z> [Notice] <Actor Death> CActor::Kill: 'PU_Human_Enemy_GroundCombat_NPC_Pirate_123' [200000000001] in zone 'AEGS_Gladius_42' killed by 'Jade' [200000000002] using 'KLWE_LaserRepeater_S3_123' [Class KLWE_LaserRepeater_S3] with damage type 'Combat' from direction x: 0.1, y: 0.2, z: 0.3 [Team_ActorTech][Actor]";
    const VEH: &str = "<2026-12-19T09:41:22.000Z> [Notice] <Vehicle Destruction> CVehicle::OnAdvanceDestroyLevel: Vehicle 'ANVL_Hornet_F7A_Mk2_8912345' [8912345] in zone 'Stanton2' [pos x: 1, y: 2, z: 3 vel x: 0, y: 0, z: 0] driven by 'PU_Pilot_NPC_7' [111] advanced from destroy level 1 to 2 caused by 'Jade' [222] with 'Combat' [Team_VehicleFeatures][Vehicle]";

    #[test]
    fn a_kill_by_the_player() {
        let e = parse_line(DEATH).unwrap();
        assert_eq!(describe(&e, "Jade", 0), Some(('K', "Killed NPC (CF-337 Panther Repeater)".to_owned())));
        assert_eq!(describe(&e, "Someone", 0), None);
        assert!(matches!(e, LogEvent::ActorDeath { utc_ms, .. } if utc_ms > 1_700_000_000_000));
    }

    #[test]
    fn a_vehicle_the_player_destroyed() {
        let e = parse_line(VEH).unwrap();
        assert_eq!(describe(&e, "jade", 0), Some(('V', "ANVL Hornet F7A Mk2 destroyed".to_owned())));
    }

    #[test]
    fn other_lines_are_ignored() {
        assert_eq!(parse_line("<2026-12-19T09:41:22.000Z> [Notice] <Join PU> joined"), None);
        assert_eq!(parse_line("<2026-12-19T09:41:22.000Z> [Notice] <Query Inventory> Request[1]"), None);
    }

    // Lines from a Star Citizen 5.0 log, with names and ids changed.
    const V5_DEAD: &str = "<2026-11-15T22:15:19.543Z> [Notice] <[ActorState] Dead> [ACTOR STATE][CSCActorControlStateDead::PrePhysicsUpdate] Actor 'Jade' [200000000002] ejected from zone 'DRAK_Dragonfly_Pink_875857537752' [875857537752] to zone 'nyx1' [1] due to previous zone being in a destroyed vehicle with detached interior. [Team_ActorFeatures][Actor]";
    const V5_CRASH: &str = "<2026-11-15T22:15:19.291Z> [Notice] <FatalCollision> Fatal Collision occured for vehicle DRAK_Dragonfly_Pink_875857537752 [Part: Nose, Pos: x: 335543.809477, y: 831172.852842, z: -443713.747945, Zone: nyx1, PlayerPilot: 1] after hitting entity: UNKNOWN [Zone: UNKNOWN State: ]. Hit Pos: x: 0.000000, y: 0.000000, z: 0.000000, Distance: 6.092858, Relative Vel: x: -42.538548, y: -1.190282, z: -79.717201, Collider [Id: -1";
    const V5_VEH: &str = "<2026-11-15T20:58:59.622Z> [Notice] <Vehicle Destroyed> Vehicle 'RSI_Constellation_Taurus_GS_875834662350' [875834662350] class 'RSI_Constellation_Taurus_GS' (owner player [200000000002], driver [0]) destroyed: reason [Combat] level [0] -> [2] flags [4066] killer 'Bandit42' [200000000077] authority [0] [Team_CGP4][Vehicle]";
    const V5_KILL: &str = "<2026-11-15T21:52:37.562Z> [Notice] <Vehicle Destroyed> Vehicle 'ORIG_m80_875800922516' [875800922516] class 'ORIG_m80' (owner player [200000000077], driver [0]) destroyed: reason [Combat] level [0] -> [2] flags [4066] killer 'Jade' [200000000002] authority [0] [Team_CGP4][Vehicle]";
    fn joined(lines: &[&str]) -> Vec<LogEvent> {
        let mut j = Joiner::default();
        lines.iter().flat_map(|l| j.feed(l)).filter_map(|l| parse_line(&l)).collect()
    }

    #[test]
    fn notices_over_two_lines() {
        let tail = "\" [29] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]";
        let ev = joined(&[
            "<2026-12-05T20:04:28.628Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Friend Added",
            &format!("<2026-12-05T20:04:28.628Z> Lorelai: {tail}"),
            "<2026-12-05T20:04:28.628Z>    \"Friend Added",
        ]);
        assert!(matches!(&ev[0], LogEvent::Notice { title, text, .. } if title == "Friend Added" && text == "Lorelai"), "{ev:?}");
        let ev = joined(&[
            "<2026-12-05T20:04:49.763Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Lorelai",
            &format!("<2026-12-05T20:04:49.763Z> Party Invite Received: Accept Invitation?: {tail}"),
        ]);
        assert!(matches!(&ev[0], LogEvent::Notice { title, text, .. } if title == "Party Invite Received" && text == "Lorelai"), "{ev:?}");
        let ev = joined(&[
            "<2026-12-05T21:59:44.800Z> [Notice] <SHUDEvent_OnNotification> Added notification \"New Member Joined",
            &format!("<2026-12-05T21:59:44.800Z> Aspasia has joined the channel 'RSI Lynx : JadeStarwatcher'.: {tail}"),
        ]);
        assert!(matches!(&ev[0], LogEvent::Notice { title, text, .. } if title == "New Member Joined" && text.starts_with("Aspasia has joined")), "{ev:?}");
        assert!(ev.iter().any(|e| matches!(e, LogEvent::Crew { who, joined: true, .. } if who == "Aspasia")), "{ev:?}");
        // A one-line notice after a pending one still comes through.
        let ev = joined(&[
            "<2026-12-05T20:04:28.628Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Hangar Request Completed: \" [10] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [x]",
        ]);
        assert!(matches!(&ev[0], LogEvent::Notice { title, .. } if title == "Hangar Request Completed"));
    }

    #[test]
    fn mission_comms() {
        let l = "<2026-12-10T06:47:06.478Z> [Notice] <CommsNotifications> SendCommsNotification +Missions.Organization.BountyHunterGuild.AgnorKent,Missions.Organization.BountyHunterGuild,Missions.MissionType.Bounty,Missions.CommsNotifications.MissionAccept - [36772b07-2e11-41ba-b40f-02e71ba2b7b2] - Mission: [cc934], Player: X [x]";
        assert!(matches!(parse_line(l), Some(LogEvent::MissionComms { ref org, ref contact, ref stage, .. }) if org == "Bounty Hunter Guild" && contact == "Agnor Kent" && stage == "accept"));
        let l = "<2026-12-10T06:47:06.478Z> [Notice] <CommsNotifications> SendCommsNotification +Missions.Organization.NorthRock,Missions.Organization.NorthRock.Dubuisson,Missions.MissionSetup.SOO2,Missions.MissionPhase.Phase1 - [a] - Mission: [b], Player: X [x]";
        assert!(matches!(parse_line(l), Some(LogEvent::MissionComms { ref org, ref contact, ref stage, .. }) if org == "North Rock" && contact == "Dubuisson" && stage == "update"));
    }

    const V5_NOTE: &str = "<2026-12-17T06:47:06.478Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: LifeGuard Refill: \" [47] to queue. New queue size: 2, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]";
    const V5_INJ: &str = "<2026-12-10T06:47:06.478Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Minor Injury Detected - Left arm - Tier 3 Treatment Required : \" [12] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]";
    const V5_JOIN: &str = "<2026-11-15T20:52:28.586Z> [Notice] <Join PU> address[10.0.0.1] port[64315] shard[pub_use1b_13189690_040] locationId[562954248454145] [Team_GameServices][GIM][Matchmaking]";
    const V5_DISC: &str = "<2026-11-15T21:45:19.387Z> [Notice] <Channel Disconnected> cause=30016 reason=\"DisconnectCmd: disconnect light ExitToMenu\" frame=254888 isRemote=0 viewState=eCVS_InGame map=\"megamap\" gamerules=\"SC_Default\" hostType=\"Replicant\" nickname=\"Jade\" playerGEID=200000000002 uptime_secs=3170.778076 [Team_Network]";
    const V5_END: &str = "<2026-12-03T05:09:16.157Z> [Notice] <EndMission> Ending mission for player. MissionId[8bbc6d2a-0000-4000-8000-000000000001] Player[Jade] PlayerId[200000000002] CompletionType[Complete] Reason[Mission Ended] [Team_MissionFeatures][Missions]";
    const V5_BUY: &str = "<2026-12-02T23:38:11.202Z> [Notice] <CEntityComponentShoppingProvider::SendStandardItemBuyRequest> Sending SShopBuyRequest - playerId[200000000002] shopId[1] shopName[SCShop_ConscientiousObjects_Levski-001] kioskId[0] client_price[450.000000] itemClassGUID[x] itemName[arma_barrel_comp_s2] quantity[1] currencyType[UEC] [Team_CoreGameplayFeatures][Shops][UI]";
    const V5_MARK: &str = "<2026-12-03T04:58:00.000Z> [Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [8bbc6d2a-0000-4000-8000-000000000001], generator name [EckhartSecurity_CareerBoard], contract [CB_MG_R_Eckhart_KillHVT_M], contractDefinitionId[x]";
    const V5_OBJ: &str = "<2026-12-03T04:58:12.000Z> [Notice] <ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id 8bbc6d2a-0000-4000-8000-000000000001 - objective_id pickup_a812d48d_0 - state MISSION_OBJECTIVE_STATE_COMPLETED - created 0 - flags=ShowInLog|";

    #[test]
    fn reads_star_citizen_5_lines() {
        assert!(matches!(parse_line(V5_DEAD), Some(LogEvent::ActorDead { ref actor, .. }) if actor == "Jade"));
        assert_eq!(describe(&parse_line(V5_DEAD).unwrap(), "jade", 0), Some(('D', "You died".to_owned())));
        match parse_line(V5_CRASH) {
            Some(LogEvent::FatalCollision { part, zone, speed, pilot, .. }) => {
                assert_eq!((part.as_str(), zone.as_str(), pilot), ("Nose", "nyx1", true));
                assert!((speed - 90.4).abs() < 0.5, "{speed}");
            }
            e => panic!("{e:?}"),
        }
        assert_eq!(describe(&parse_line(V5_CRASH).unwrap(), "Jade", 0), Some(('V', "Crashed the DRAK Dragonfly Pink (nose, 90 m/s)".to_owned())));
        let me = 200000000002;
        assert_eq!(describe(&parse_line(V5_VEH).unwrap(), "Jade", me), Some(('V', "Your RSI Constellation Taurus GS destroyed by Bandit42".to_owned())));
        assert_eq!(describe(&parse_line(V5_KILL).unwrap(), "Jade", me), Some(('V', "ORIG m80 destroyed".to_owned())));
        assert_eq!(describe(&parse_line(V5_KILL).unwrap(), "Bob", 5), None);
        assert_eq!(
            parse_line(V5_NOTE),
            Some(LogEvent::Notice { utc_ms: 1797490026478, id: 47, title: "Received Blueprint".into(), text: "LifeGuard Refill".into(), mission: String::new(), objective: String::new() })
        );
        assert!(matches!(parse_line(V5_INJ), Some(LogEvent::Notice { ref title, .. }) if title == "Minor Injury Detected - Left arm - Tier 3 Treatment Required"));
        assert!(matches!(parse_line(V5_JOIN), Some(LogEvent::JoinPu { ref shard, .. }) if shard == "pub_use1b_13189690_040"));
        assert!(matches!(parse_line(V5_DISC), Some(LogEvent::Disconnected { ref handle, geid: 200000000002, .. }) if handle == "Jade"));
        assert!(matches!(parse_line(V5_END), Some(LogEvent::MissionEnd { ref how, .. }) if how == "Complete"));
        assert!(matches!(parse_line(V5_BUY), Some(LogEvent::ShopBuy { ref item, price, .. }) if item == "arma_barrel_comp_s2" && price == 450.0));
        assert!(matches!(parse_line(V5_MARK), Some(LogEvent::ContractKind { ref contract, .. }) if contract == "CB_MG_R_Eckhart_KillHVT_M"));
        assert!(matches!(parse_line(V5_OBJ), Some(LogEvent::Objective { ref objective, ref state, .. }) if objective == "pickup_a812d48d_0" && state == "COMPLETED"));
        assert!(matches!(parse_line("<2026-12-05T20:09:55.277Z>    Bob has left the channel 'RSI Ursa Medivac : Ann'."), Some(LogEvent::Crew { ref who, joined: false, ref channel, .. }) if who == "Bob" && channel == "RSI Ursa Medivac : Ann"));
        assert!(matches!(parse_line("<2026-12-05T20:09:55.277Z>    Bob has joined the party."), Some(LogEvent::Crew { joined: true, ref channel, .. }) if channel.is_empty()));
    }
}
