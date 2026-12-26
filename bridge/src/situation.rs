//! Situational pages: the bridge works out what the player is doing and puts the pages that help
//! on the panels, spread across them (one page per panel, most useful first).
//!
//! | Situation | Pages, most useful first |
//! |---|---|
//! | Combat (hits, missiles, shield hits, or a target close while in a weapons seat mode) | CMBT, SHIP, WPN, SYS, FLT |
//! | Quantum travel (aligning, travelling, QT seat mode) | QT, MAP, MSN, NAV, SYS |
//! | Firefight on foot (health dropping fast, or you killed someone, outside armistice) | VIT, NAV, MAP, MSN |
//! | EVA | VIT, NAV, MAP, MSN |
//! | On foot | VIT, MSN, TRADE, MAP, NAV |
//! | Mining, salvage, scanning, refuelling | OPS, SHIP, FLT, SYS |
//! | Landed at a trade terminal with a cargo ship | TRADE, MSN with a contract, FLT, SHIP |
//! | Flying or parked in a seat | FLT, NAV, then MSN with a contract, SYS, SHIP, MAP |
//!
//! More panels than pages: the rest get the next most useful pages; no two panels ever show the
//! same page (the coordinator makes sure, whatever the number of panels).
//!
//! Events go on top for a while: a newly accepted contract shows MSN for 30 s.
//!
//! On foot only pages that make sense on foot go up (VIT, MSN, TRADE, MAP, NAV, WING, PERF), on
//! every panel.
//!
//! It only acts when the situation changes, never re-asserting. A page the player picks stays
//! until the context changes entirely: on foot, a firefight on foot, a ship (by name), combat in
//! it. Within a context (quantum, mining, a trade terminal, a contract), only panels the player
//! hasn't picked a page on move (the coordinator does that). A situation has to hold for a moment before panels move (so climbing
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
    FootFight,
    Operations(u8),
    Trading,
    Flight,
}

/// What the situation needs from the snapshot, read once.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub vehicle: bool,
    pub ship: String,
    pub hp: Option<f32>,
    pub loco: u8,
    pub op: u8,
    pub qt: u8,
    pub landed: bool,
    /// In a ship whose power plants the game says are off.
    pub unpowered: bool,
    pub armistice: bool,
    pub hit: u8,
    pub missile: u8,
    pub shield: u8,
    pub target: bool,
    pub target_dist: f32,
    pub contract: bool,
    pub contract_id: String,
    /// The contract's objective names a place the map knows.
    pub msn_place: bool,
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
            ship: match s.get(id::VEH_NAME) {
                Value::Str(x) => x.clone(),
                _ => String::new(),
            },
            hp: match s.get(id::HP) {
                Value::F32(h) => Some(*h),
                _ => None,
            },
            loco: u8_of(s.get(id::LOCOMOTION)),
            op: u8_of(s.get(id::OP_MODE)),
            qt: u8_of(s.get(id::QT_STATE)),
            landed: b(id::LANDED),
            // Off only when the game says the power plants are off (not when it says nothing).
            unpowered: matches!(s.get(id::PWR_PLANTS), Value::Bool(false)),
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
            msn_place: matches!(s.get(id::MSN_PLACE), Value::Str(p) if !p.is_empty()),
            trade_here: u8_of(s.get(id::TRADE_STATE)) == 2,
            cargo: match s.get(id::CARGO_SCU) {
                Value::I32(c) => *c,
                _ => 0,
            },
        }
    }

    /// Walking or on EVA (inside a ship's corridors too).
    pub fn on_foot(&self) -> bool {
        matches!(self.loco, 1 | 2)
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
        Situ::Eva | Situ::FootFight => vec!["VIT", "NAV", "MAP", "MSN"],
        Situ::OnFoot => vec!["VIT", "MSN", "TRADE", "MAP", "NAV"],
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
    // In a ship the mission page waits for a contract; on foot it's always there (the board).
    if !f.contract && !matches!(s, Situ::OnFoot | Situ::Eva | Situ::FootFight) {
        v.retain(|p| *p != "MSN");
    }
    let why = match s {
        Situ::None => "",
        Situ::Combat => "Combat",
        Situ::Quantum => "Quantum travel",
        Situ::Eva => "EVA",
        Situ::OnFoot => "On foot",
        Situ::FootFight => "Firefight",
        Situ::Operations(7) => "Mining",
        Situ::Operations(11) => "Salvage",
        Situ::Operations(9) => "Refuelling",
        Situ::Operations(_) => "Scanning",
        Situ::Trading => "Trade terminal here",
        Situ::Flight => "Flight",
    };
    (v, why)
}

/// The pages that make sense on foot: the only ones any panel gets there.
pub const FOOT_PAGES: &[&str] = &["VIT", "MSN", "RES", "TRADE", "MAP", "NAV", "WING", "PERF", "LOOT", "TIMERS"];

/// What the player is doing, broadly: a page picked in one context stays until the next.
pub fn context(s: Situ, f: &Facts) -> String {
    match s {
        Situ::FootFight => "foot-fight".into(),
        Situ::OnFoot | Situ::Eva => "foot".into(),
        Situ::None => "none".into(),
        Situ::Combat => format!("combat:{}", f.ship),
        _ => format!("ship:{}", f.ship),
    }
}

const SETTLE: Duration = Duration::from_millis(1500);
const FIGHT_LINGER: Duration = Duration::from_secs(30);
/// Health lost this fast on foot is a fight, not hunger or the cold.
const HURT: f32 = 0.05;
const HURT_WINDOW: Duration = Duration::from_secs(2);
const COMBAT_LINGER: Duration = Duration::from_secs(20);
// The Mission page stays on one panel after accepting a contract until you move on (in a ship,
// quantum travel), or for 15 minutes at most.
const MISSION_SHOW: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct Director {
    applied: Option<(Situ, bool, String, bool)>,      // the situation (and whether the mission card was on top) last put on the panels
    candidate: Option<(Situ, Instant)>, // a new situation waiting to settle
    combat_until: Option<Instant>,
    contract_seen: Option<String>,      // None until the first look (a contract already tracked at start isn't news)
    mission_until: Option<Instant>,
    mission_situ: Option<Situ>,         // what the player was doing when the contract came in
    fight_until: Option<Instant>,       // a firefight on foot, until then
    hp_mark: Option<(f32, Instant)>,    // health a moment ago, to see it drop
    foot: bool,
}

impl Director {
    pub fn new() -> Director {
        Director::default()
    }

    /// Game.log says the player killed someone: on foot, that's a firefight.
    pub fn note_kill(&mut self, now: Instant) {
        if self.foot {
            self.fight_until = Some(now + FIGHT_LINGER);
        }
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
        // On foot, health falling fast (outside armistice) is a firefight.
        self.foot = f.on_foot();
        match (f.hp, self.hp_mark) {
            (Some(hp), Some((mark, at))) if self.foot => {
                if mark - hp >= HURT && !f.armistice {
                    self.fight_until = Some(now + FIGHT_LINGER);
                    self.hp_mark = Some((hp, now));
                } else if hp > mark || now.duration_since(at) > HURT_WINDOW {
                    self.hp_mark = Some((hp, now));
                }
            }
            (Some(hp), _) => self.hp_mark = Some((hp, now)),
            (None, _) => self.hp_mark = None,
        }
        if !self.foot || f.armistice {
            self.fight_until = None;
        }
        let in_combat = self.combat_until.is_some_and(|t| now < t) && f.vehicle && !f.on_foot();
        let in_fight = self.fight_until.is_some_and(|t| now < t);
        let situ = if in_combat {
            Situ::Combat
        } else if in_fight {
            Situ::FootFight
        } else {
            base_situation(f)
        };
        let ctx = context(situ, f);
        coord.set_context(&ctx);
        // The contract card stays until the player moves on to something else (or MISSION_SHOW passes).
        if self.mission_until.is_some() && self.mission_situ.is_none() {
            self.mission_situ = Some(situ);
        }
        if self.mission_situ.is_some_and(|m| m != situ) || self.mission_until.is_some_and(|t| now >= t) {
            self.mission_until = None;
            self.mission_situ = None;
        }
        let mission = self.mission_until.is_some();

        // Settle, except for what can't wait.
        let urgent = matches!(situ, Situ::Combat | Situ::Quantum | Situ::FootFight);
        let card_on = mission && !matches!(situ, Situ::Combat | Situ::FootFight);
        // The objective's place can come a moment after the contract: the map joins in then.
        let want = (situ, card_on, ctx, card_on && f.msn_place);
        if self.applied.as_ref() == Some(&want) {
            self.candidate = None;
            return;
        }
        if !urgent && self.applied.as_ref().map(|a| a.1) == Some(want.1) {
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
        let card = want.1;
        self.applied = Some(want);
        if first || situ == Situ::None {
            return; // the panels keep their pages when the bridge starts or nothing applies
        }
        let (mut list, mut why) = pages(situ, f);
        if card {
            // The Mission page on the largest panel, and the map with the contract's place on the
            // next one, when the objective names a place it knows.
            list.retain(|p| *p != "MSN");
            list.insert(0, "MSN");
            if f.msn_place {
                list.retain(|p| *p != "MAP");
                list.insert(1, "MAP");
            }
            why = "Contract accepted";
        }
        tracing::info!("situation: {why} -> {}", list.join(", "));
        let allowed = matches!(situ, Situ::OnFoot | Situ::Eva | Situ::FootFight).then_some(FOOT_PAGES);
        coord.apply_situation_as(&list, why, allowed, card);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flying() -> Facts {
        Facts { vehicle: true, ship: "Drake Cutlass Black".into(), loco: 3, op: 2, qt: 2, target_dist: f32::INFINITY, hp: Some(1.0), ..Default::default() }
    }

    fn walking() -> Facts {
        Facts { loco: 1, hp: Some(1.0), target_dist: f32::INFINITY, ..Default::default() }
    }

    /// Two panels, settled on FLT and SYS, the director having had its first look.
    fn two_panels(f: &Facts, t0: Instant) -> (Coord, u64, u64, Director) {
        let mut c = Coord::new(Default::default(), vec![], false);
        let a = c.join("COM5");
        let b = c.join("COM7");
        c.take_pending(a);
        c.take_pending(b);
        c.shown(a, "FLT");
        c.shown(b, "SYS");
        let mut d = Director::new();
        d.tick_at(f, &mut c, t0);
        (c, a, b, d)
    }

    #[test]
    fn situations_and_pages() {
        let mut f = flying();
        assert_eq!(base_situation(&f), Situ::Flight);
        f.qt = 4;
        assert_eq!(base_situation(&f), Situ::Quantum);
        let foot = walking();
        assert_eq!(pages(base_situation(&foot), &foot).0, vec!["VIT", "MSN", "TRADE", "MAP", "NAV"], "on foot, whatever the cargo or contract");
        let landed = Facts { vehicle: true, loco: 3, landed: true, trade_here: true, cargo: 46, ..Default::default() };
        assert_eq!(base_situation(&landed), Situ::Trading);
        assert_eq!(pages(Situ::Trading, &landed).0, vec!["TRADE", "FLT", "SHIP"]);
        assert_eq!(context(Situ::Quantum, &flying()), context(Situ::Flight, &flying()), "quantum is the same context as flying");
        assert_ne!(context(Situ::Combat, &flying()), context(Situ::Flight, &flying()));
    }

    #[test]
    fn on_foot_every_panel_gets_an_on_foot_page() {
        let t0 = Instant::now();
        let mut c = Coord::new(Default::default(), vec![], false);
        let ids: Vec<u64> = (0..7).map(|i| c.join(&format!("COM{i}"))).collect();
        for &i in &ids {
            c.take_pending(i);
        }
        let mut d = Director::new();
        let f = flying();
        d.tick_at(&f, &mut c, t0);
        let foot = walking();
        d.tick_at(&foot, &mut c, t0 + Duration::from_millis(100));
        d.tick_at(&foot, &mut c, t0 + Duration::from_millis(1800));
        let mut got: Vec<String> = ids.iter().filter_map(|&i| c.take_pending_auto(i).map(|p| p.0)).collect();
        got.sort();
        // As many on-foot pages as panels, in their order of preference.
        let mut want: Vec<String> = FOOT_PAGES.iter().take(ids.len()).map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(got, want, "seven panels, seven on-foot pages, none twice");
        assert!(c.duplicates().is_empty());
    }

    #[test]
    fn a_picked_page_stays_until_the_context_changes() {
        let t0 = Instant::now();
        let mut f = flying();
        let (mut c, a, b, mut d) = two_panels(&f, t0);
        c.shown(a, "MAP"); // the player picks MAP on the first panel
        assert_eq!(c.take_pending(b), None, "the other panel isn't changed by it");
        // Quantum a minute later: same ship, same context. MAP stays; the other panel goes to QT.
        f.qt = 4;
        let t1 = t0 + Duration::from_secs(60);
        d.tick_at(&f, &mut c, t1);
        assert_eq!(c.take_pending(a), None, "picked in this context: left alone");
        assert_eq!(c.take_pending_auto(b).map(|p| p.0), Some("QT".into()));
        c.shown(b, "QT");
        // Out and walking: a new context, so every panel follows.
        let foot = walking();
        d.tick_at(&foot, &mut c, t1 + Duration::from_secs(10));
        d.tick_at(&foot, &mut c, t1 + Duration::from_secs(12));
        assert_eq!(c.take_pending_auto(a).map(|p| p.0), Some("VIT".into()));
        assert_eq!(c.take_pending_auto(b).map(|p| p.0), Some("MSN".into()));
        c.shown(a, "VIT");
        c.shown(b, "MSN");
        // Picks TRADE on the second panel; health then falls fast outside armistice: a firefight.
        c.shown(b, "TRADE");
        let t2 = t1 + Duration::from_secs(40);
        let mut hurt = walking();
        d.tick_at(&hurt, &mut c, t2);
        hurt.hp = Some(0.8);
        d.tick_at(&hurt, &mut c, t2 + Duration::from_millis(500));
        let firefight = [c.take_pending_auto(a).map(|p| p.0), c.take_pending_auto(b).map(|p| p.0)];
        assert_eq!(firefight[1], Some("NAV".into()), "a new context takes back the picked page");
        assert_eq!(firefight[0], None, "VIT already up");
    }

    #[test]
    fn moves_panels_on_changes_only() {
        let t0 = Instant::now();
        let mut f = walking();
        let mut c = Coord::new(Default::default(), vec![], false);
        let a = c.join("COM5");
        let b = c.join("COM7");
        c.take_pending(a);
        c.take_pending(b);
        let mut d = Director::new();
        d.tick_at(&flying(), &mut c, t0); // first look: nothing moves
        assert_eq!(c.take_pending(a), None);
        d.tick_at(&f, &mut c, t0 + Duration::from_millis(100));
        assert_eq!(c.take_pending(a), None, "waits to settle");
        d.tick_at(&f, &mut c, t0 + Duration::from_millis(1800));
        assert_eq!(c.take_pending_auto(a).map(|p| p.0), Some("VIT".into()));
        assert_eq!(c.take_pending_auto(b).map(|p| p.0), Some("MSN".into()));
        c.shown(a, "VIT");
        c.shown(b, "MSN");
        d.tick_at(&f, &mut c, t0 + Duration::from_secs(5));
        assert_eq!(c.take_pending(a), None);
        // Back in the ship and shot at: combat at once.
        f = flying();
        f.hit = 5;
        d.tick_at(&f, &mut c, t0 + Duration::from_secs(7));
        assert_eq!(c.take_pending_auto(a).map(|p| p.0), Some("CMBT".into()));
    }

    #[test]
    fn a_kill_on_foot_is_a_firefight() {
        let t0 = Instant::now();
        let mut c = Coord::new(Default::default(), vec![], false);
        let a = c.join("COM5");
        c.take_pending(a);
        let mut d = Director::new();
        let f = walking();
        d.tick_at(&f, &mut c, t0);
        d.note_kill(t0 + Duration::from_secs(1));
        d.tick_at(&f, &mut c, t0 + Duration::from_secs(1));
        assert_eq!(d.applied.as_ref().map(|a| a.2.as_str()), Some("foot-fight"));
        // In armistice it never is.
        let safe = Facts { armistice: true, ..walking() };
        d.tick_at(&safe, &mut c, t0 + Duration::from_secs(2));
        d.tick_at(&safe, &mut c, t0 + Duration::from_secs(4));
        assert_eq!(d.applied.as_ref().map(|a| a.2.as_str()), Some("foot"));
    }
}
