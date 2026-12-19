//! Situational pages: the bridge works out what the player is doing and puts the pages that help
//! on the panels, spread across them (one page per panel, most useful first).
//!
//! | Situation | Pages, most useful first |
//! |---|---|
//! | Combat (hits, missiles, shield hits, or a target close while in a weapons seat mode) | CMBT, SHIP, WPN, SYS, FLT |
//! | Quantum travel (aligning, travelling, QT seat mode) | QT, MAP, MSN, NAV, SYS |
//! | EVA | VIT, MAP, MSN |
//! | On foot | VIT, then TRADE when a terminal here has prices and your ship has cargo room, MSN with a contract, MAP |
//! | Mining, salvage, scanning, refuelling | OPS, SHIP, FLT, SYS |
//! | Landed at a trade terminal with a cargo ship | TRADE, MSN with a contract, FLT, SHIP |
//! | Flying or parked in a seat | FLT, NAV, then MSN with a contract, SYS, SHIP, MAP |
//!
//! More panels than pages: the rest get the next most useful pages; no two panels ever show the
//! same page (the coordinator makes sure, whatever the number of panels).
//!
//! Events go on top for a while: a newly accepted contract shows MSN for 30 s.
//!
//! It only acts when the situation changes, never re-asserting: a page the player picks stays until
//! something new happens, and a panel touched in the last few seconds is left alone (the
//! coordinator does that). A situation has to hold for a moment before panels move (so climbing
//! out of a seat doesn't flip them back and forth), except combat and quantum, which are urgent.
//! Combat lingers 20 s after the last hit.

use std::time::{Duration, Instant};

use crate::coord::Coord;
use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Situ {
    None,
    Combat,
    Quantum,
    Eva,
    OnFoot,
    Operations(u8),
    Trading,
    Flight,
}

/// What the situation needs from the snapshot, read once.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub vehicle: bool,
    pub loco: u8,
    pub op: u8,
    pub qt: u8,
    pub landed: bool,
    pub armistice: bool,
    pub hit: u8,
    pub missile: u8,
    pub shield: u8,
    pub target: bool,
    pub target_dist: f32,
    pub contract: bool,
    pub contract_id: String,
    pub trade_here: bool,
    pub cargo: i32,
}

fn u8_of(v: &Value) -> u8 {
    match v {
        Value::U8(x) => *x,
        Value::I32(x) => (*x).clamp(0, 255) as u8,
        _ => 0,
    }
}

impl Facts {
    pub fn read(s: &Snapshot) -> Facts {
        let b = |f| matches!(s.get(f), Value::Bool(true));
        Facts {
            vehicle: b(id::VEH_PRESENT),
            loco: u8_of(s.get(id::LOCOMOTION)),
            op: u8_of(s.get(id::OP_MODE)),
            qt: u8_of(s.get(id::QT_STATE)),
            landed: b(id::LANDED),
            armistice: b(id::ARMISTICE),
            hit: u8_of(s.get(id::ANN_HIT)),
            missile: u8_of(s.get(id::ANN_MISL)),
            shield: u8_of(s.get(id::ANN_SHLD)),
            target: b(id::TGT_PRESENT),
            target_dist: match s.get(id::TGT_DIST) {
                Value::F32(d) => *d,
                _ => f32::INFINITY,
            },
            contract: b(id::HAS_CONTRACT),
            contract_id: match s.get(id::CONTRACT_ID) {
                Value::Str(x) => x.clone(),
                _ => String::new(),
            },
            trade_here: u8_of(s.get(id::TRADE_STATE)) == 2,
            cargo: match s.get(id::CARGO_SCU) {
                Value::I32(c) => *c,
                _ => 0,
            },
        }
    }

    /// Something is shooting at us, or we're squared up to a target in a weapons seat mode.
    fn combat_now(&self) -> bool {
        let alarm = |v: u8| v >= 3;
        alarm(self.hit) || alarm(self.missile) || self.shield >= 5 || (matches!(self.op, 3..=5) && self.target && self.target_dist < 5000.0 && !self.armistice)
    }
}

/// The situation, without combat's linger (the director adds that).
pub fn base_situation(f: &Facts) -> Situ {
    match f.loco {
        2 => return Situ::Eva,
        1 => return Situ::OnFoot,
        _ => {}
    }
    if !f.vehicle {
        return Situ::None;
    }
    if matches!(f.qt, 3 | 4) || f.op == 8 {
        return Situ::Quantum;
    }
    if matches!(f.op, 6 | 7 | 9 | 11) {
        return Situ::Operations(f.op);
    }
    if f.landed && f.trade_here && f.cargo > 0 {
        return Situ::Trading;
    }
    Situ::Flight
}

/// The pages for a situation, most useful first, and a short reason for the panel to show.
pub fn pages(s: Situ, f: &Facts) -> (Vec<&'static str>, &'static str) {
    let mut v: Vec<&'static str> = match s {
        Situ::None => vec![],
        Situ::Combat => vec!["CMBT", "SHIP", "WPN", "SYS", "FLT"],
        Situ::Quantum => vec!["QT", "MAP", "MSN", "NAV", "SYS"],
        Situ::Eva => vec!["VIT", "MAP", "MSN"],
        Situ::OnFoot => {
            let mut p = vec!["VIT"];
            if f.trade_here && f.cargo > 0 {
                p.push("TRADE");
            }
            if f.contract {
                p.push("MSN");
            }
            p.push("MAP");
            p
        }
        Situ::Operations(_) => vec!["OPS", "SHIP", "FLT", "SYS"],
        Situ::Trading => vec!["TRADE", "MSN", "FLT", "SHIP"],
        Situ::Flight => {
            let mut p = vec!["FLT", "NAV"];
            if f.contract {
                p.push("MSN");
            }
            p.extend(["SYS", "SHIP", "MAP"]);
            p
        }
    };
    if !f.contract {
        v.retain(|p| *p != "MSN");
    }
    let why = match s {
        Situ::None => "",
        Situ::Combat => "Combat",
        Situ::Quantum => "Quantum travel",
        Situ::Eva => "EVA",
        Situ::OnFoot => "On foot",
        Situ::Operations(7) => "Mining",
        Situ::Operations(11) => "Salvage",
        Situ::Operations(9) => "Refuelling",
        Situ::Operations(_) => "Scanning",
        Situ::Trading => "Trade terminal here",
        Situ::Flight => "Flight",
    };
    (v, why)
}

const SETTLE: Duration = Duration::from_millis(1500);
const COMBAT_LINGER: Duration = Duration::from_secs(20);
const MISSION_SHOW: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Director {
    applied: Option<(Situ, bool)>,      // the situation (and whether the mission card was on top) last put on the panels
    candidate: Option<(Situ, Instant)>, // a new situation waiting to settle
    combat_until: Option<Instant>,
    contract_seen: Option<String>,      // None until the first look (a contract already tracked at start isn't news)
    mission_until: Option<Instant>,
    mission_situ: Option<Situ>,         // what the player was doing when the contract came in
}

impl Director {
    pub fn new() -> Director {
        Director::default()
    }

    /// Looks at the snapshot and moves pages on the panels when the situation changed.
    pub fn tick(&mut self, snap: &Snapshot, coord: &mut Coord) {
        self.tick_at(&Facts::read(snap), coord, Instant::now());
    }

    pub fn tick_at(&mut self, f: &Facts, coord: &mut Coord, now: Instant) {
        // A newly accepted contract.
        let cid = if f.contract { f.contract_id.clone() } else { String::new() };
        match &self.contract_seen {
            None => self.contract_seen = Some(cid),
            Some(prev) if *prev != cid => {
                if f.contract && !cid.is_empty() {
                    self.mission_until = Some(now + MISSION_SHOW);
                }
                self.contract_seen = Some(cid);
            }
            _ => {}
        }
        if f.combat_now() {
            self.combat_until = Some(now + COMBAT_LINGER);
        }
        let in_combat = self.combat_until.is_some_and(|t| now < t) && f.vehicle && f.loco != 1 && f.loco != 2;
        let situ = if in_combat { Situ::Combat } else { base_situation(f) };
        // The contract card stays until 30 s pass or the player moves on to something else.
        if self.mission_until.is_some() && self.mission_situ.is_none() {
            self.mission_situ = Some(situ);
        }
        if self.mission_situ.is_some_and(|m| m != situ) || self.mission_until.is_some_and(|t| now >= t) {
            self.mission_until = None;
            self.mission_situ = None;
        }
        let mission = self.mission_until.is_some();

        // Settle, except for what can't wait.
        let urgent = matches!(situ, Situ::Combat | Situ::Quantum);
        let want = (situ, mission && situ != Situ::Combat);
        if self.applied == Some(want) {
            self.candidate = None;
            return;
        }
        if !urgent && self.applied.map(|a| a.1) == Some(want.1) {
            match self.candidate {
                Some((c, since)) if c == situ => {
                    if now.duration_since(since) < SETTLE {
                        return;
                    }
                }
                _ => {
                    self.candidate = Some((situ, now));
                    return;
                }
            }
        }
        self.candidate = None;
        let first = self.applied.is_none();
        self.applied = Some(want);
        if first || situ == Situ::None {
            return; // the panels keep their pages when the bridge starts or nothing applies
        }
        let (mut list, mut why) = pages(situ, f);
        if want.1 {
            list.retain(|p| *p != "MSN");
            list.insert(0, "MSN");
            why = "Contract accepted";
        }
        tracing::info!("situation: {why} -> {}", list.join(", "));
        coord.apply_situation(&list, why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flying() -> Facts {
        Facts { vehicle: true, loco: 3, op: 2, qt: 2, target_dist: f32::INFINITY, ..Default::default() }
    }

    #[test]
    fn situations_and_pages() {
        let mut f = flying();
        assert_eq!(base_situation(&f), Situ::Flight);
        f.qt = 4;
        assert_eq!(base_situation(&f), Situ::Quantum);
        let mut foot = Facts { loco: 1, trade_here: true, cargo: 96, contract: true, ..Default::default() };
        assert_eq!(pages(base_situation(&foot), &foot).0, vec!["VIT", "TRADE", "MSN", "MAP"]);
        foot.cargo = 0;
        assert_eq!(pages(Situ::OnFoot, &foot).0, vec!["VIT", "MSN", "MAP"]);
        let landed = Facts { vehicle: true, loco: 3, landed: true, trade_here: true, cargo: 46, ..Default::default() };
        assert_eq!(base_situation(&landed), Situ::Trading);
        assert_eq!(pages(Situ::Trading, &landed).0, vec!["TRADE", "FLT", "SHIP"]);
    }

    #[test]
    fn moves_panels_on_changes_only() {
        let mut c = Coord::new(Default::default(), vec![], true);
        let a = c.join("COM5");
        let b = c.join("COM7");
        c.take_pending(a);
        c.take_pending(b);
        let t0 = Instant::now();
        let mut d = Director::new();
        let mut f = flying();
        d.tick_at(&f, &mut c, t0); // first look: nothing moves
        assert_eq!(c.take_pending(a), None);
        // Out of the seat: waits to settle, then VIT on the first panel and MAP on the second.
        f.loco = 1;
        f.vehicle = false;
        d.tick_at(&f, &mut c, t0 + Duration::from_millis(100));
        assert_eq!(c.take_pending(a), None);
        d.tick_at(&f, &mut c, t0 + Duration::from_millis(1800));
        assert_eq!(c.take_pending_auto(a).map(|p| p.0), Some("VIT".into()));
        assert_eq!(c.take_pending_auto(b).map(|p| p.0), Some("MAP".into()));
        // The panels report what they show; nothing more while the situation holds.
        c.shown(a, "VIT");
        c.shown(b, "MAP");
        d.tick_at(&f, &mut c, t0 + Duration::from_secs(5));
        assert_eq!(c.take_pending(a), None);
        // A contract accepted: MSN on top for a while.
        f.contract = true;
        f.contract_id = "bounty-1".into();
        d.tick_at(&f, &mut c, t0 + Duration::from_secs(6));
        assert_eq!(c.take_pending_auto(a).map(|p| p.0), Some("MSN".into()));
        assert_eq!(c.take_pending_auto(b).map(|p| p.0), Some("VIT".into()));
        c.shown(a, "MSN");
        c.shown(b, "VIT");
        // Back in the ship and shot at: combat at once.
        f = flying();
        f.contract = true;
        f.contract_id = "bounty-1".into();
        f.hit = 5;
        d.tick_at(&f, &mut c, t0 + Duration::from_secs(7));
        assert_eq!(c.take_pending_auto(a).map(|p| p.0), Some("CMBT".into()));
    }

    #[test]
    fn leaves_a_panel_the_player_is_using() {
        let mut c = Coord::new(Default::default(), vec![], true);
        let a = c.join("COM5");
        let b = c.join("COM7");
        c.take_pending(a);
        c.take_pending(b);
        c.shown(a, "FLT");
        c.shown(b, "SYS");
        c.shown(b, "TRADE"); // the player just picked TRADE on the second panel
        let t0 = Instant::now();
        let mut d = Director::new();
        let mut f = flying();
        d.tick_at(&f, &mut c, t0);
        f.hit = 5;
        d.tick_at(&f, &mut c, t0 + Duration::from_millis(50));
        assert_eq!(c.take_pending_auto(a).map(|p| p.0), Some("CMBT".into()));
        assert_eq!(c.take_pending(b), None, "a panel touched seconds ago keeps its page");
    }
}
