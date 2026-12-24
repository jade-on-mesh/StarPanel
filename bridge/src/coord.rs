//! Makes several panels work as one cockpit.
//!
//! - Roles: each multifunction panel starts on its own page. Give pages per port with
//!   `--role COM5=FLT,NAV`; without roles, panels take FLT, SYS, CMBT, NAV, ... in the order they
//!   connect.
//! - A page you pick stays: other panels don't change because of it, and the situation leaves
//!   that panel alone until what you're doing changes entirely (the context: on foot, a firefight
//!   on foot, a ship, combat in a ship, another ship). Smaller changes (quantum, mining, a trade
//!   terminal) only move the panels you haven't picked a page on.
//! - Swap (--swap): when you put a page on one panel that another is already showing, the other
//!   takes your old page.
//! - Mirror: `--mirror COM5,COM7` makes those panels follow each other.
//! - Voice and "battle stations" go to the panel touched last.
//! - Situations (see situation.rs) spread their pages across the panels, skipping panels whose
//!   page the player picked in the current context.

use std::collections::HashMap;
use std::time::Instant;


/// Start pages set while running (a monitor wall's panels), by port, alongside --role.
pub static EXTRA_ROLES: std::sync::Mutex<Vec<(String, Vec<String>)>> = std::sync::Mutex::new(Vec::new());

/// A monitor wall: panel windows filling a monitor, each starting on its own page.
/// (name, page, left %, top %, width %, height %).
pub fn wall_preset(name: &str) -> Option<&'static [(&'static str, &'static str, u8, u8, u8, u8)]> {
    Some(match name {
        "cockpit" => &[("Wall NAV", "NAV", 0, 0, 50, 100), ("Wall VITALS", "VIT", 50, 0, 25, 50), ("Wall POWER", "SYS", 75, 0, 25, 50), ("Wall COMBAT", "CMBT", 50, 50, 50, 50)],
        "two" => &[("Wall FLIGHT", "FLT", 0, 0, 50, 100), ("Wall NAV", "NAV", 50, 0, 50, 100)],
        "nav" => &[("Wall NAV", "NAV", 0, 0, 100, 100)],
        "four" => &[("Wall FLIGHT", "FLT", 0, 0, 50, 50), ("Wall NAV", "NAV", 50, 0, 50, 50), ("Wall POWER", "SYS", 0, 50, 50, 50), ("Wall SHIP", "SHIP", 50, 50, 50, 50)],
        _ => return None,
    })
}

/// The port a desktop panel of this name connects as (as the bridge names it).
pub fn desk_port(name: &str) -> String {
    format!("desk:{}", name.replace(char::is_whitespace, "-"))
}

const AUTO_ORDER: &[&str] = &["FLT", "SYS", "CMBT", "NAV", "WPN", "MAP", "SHIP", "QT"];

/// After a situation's own pages, the rest in a generally useful order, so any number of panels
/// each gets a page of its own.
const FALLBACK: &[&str] = &["FLT", "NAV", "SYS", "SHIP", "MSN", "RES", "MAP", "CMBT", "WPN", "QT", "IFCS", "OPS", "VIT", "TRADE", "PERF", "WING", "LOG"];

#[derive(Debug)]
struct Panel {
    id: u64,
    port: String,
    page: String,
    pending: Option<String>,
    /// Why the pending page was picked by the situation (None: the player, voice or a role).
    pending_why: Option<String>,
    /// The page the bridge asked for and the panel hasn't confirmed yet: its confirmation isn't a touch.
    requested: Option<String>,
    touched: Instant,
    /// When the player last picked a page on this panel.
    user_at: Option<Instant>,
    /// The context the player picked this panel's page in: it stays until the context changes.
    pin: Option<String>,
    /// Its screen's diagonal in tenths of an inch (from its board), for "the largest panel".
    size: u16,
}

/// A board's screen diagonal in tenths of an inch (0 when not known).
pub fn screen_size(board: &str) -> u16 {
    match board {
        "crow70" | "waveshare7" | "sunton70" | "ws7b" | "guitionp4" => 70,
        "tab5" => 50,
        "tdisplayp4" => 41,
        "crow50" | "sunton50" | "guition50" => 50,
        "waveshare43" | "guition43" => 43,
        "cyd40" => 40,
        "crow35" => 35,
        "cyd28" | "t4s3" => 28,
        "wsamoled241" => 24,
        "round21" => 21,
        "desktop" => 150,
        "android" => 100,
        _ => 0,
    }
}

#[derive(Default)]
pub struct Coord {
    panels: Vec<Panel>,
    next_id: u64,
    pub roles: HashMap<String, Vec<String>>,
    pub mirrors: Vec<Vec<String>>,
    pub swap: bool,
    /// The panel voice page changes go to, by port (empty: the panel touched last).
    pub voice_panel: String,
    /// What the player is doing, broadly (see situation.rs): "foot", "foot-fight", "ship:<name>"...
    context: String,
}

impl Coord {
    pub fn new(roles: HashMap<String, Vec<String>>, mirrors: Vec<Vec<String>>, swap: bool) -> Coord {
        Coord { roles, mirrors, swap, ..Default::default() }
    }

    fn role_for(&self, port: &str) -> Option<Vec<String>> {
        self.roles.iter().find(|(k, _)| k.eq_ignore_ascii_case(port)).map(|(_, v)| v.clone()).or_else(|| {
            EXTRA_ROLES.lock().expect("extra roles").iter().find(|(k, _)| k.eq_ignore_ascii_case(port)).map(|(_, v)| v.clone())
        })
    }

    /// A multifunction panel connected. Returns its id; its first page is queued.
    pub fn join(&mut self, port: &str) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let page = match self.role_for(port).and_then(|r| r.first().cloned()) {
            Some(p) => p.clone(),
            None => {
                let used: Vec<&str> = self.panels.iter().map(|p| p.page.as_str()).collect();
                AUTO_ORDER.iter().find(|p| !used.contains(p)).unwrap_or(&"FLT").to_string()
            }
        };
        self.panels.push(Panel {
            id,
            port: port.to_owned(),
            page: page.clone(),
            pending: Some(page.clone()),
            pending_why: None,
            requested: Some(page),
            touched: Instant::now(),
            user_at: None,
            pin: None,
            size: 0,
        });
        id
    }

    /// Its board, once it says: the screen's size decides which panel is "the largest".
    pub fn set_board(&mut self, id: u64, board: &str) {
        if let Some(p) = self.panels.iter_mut().find(|p| p.id == id) {
            p.size = screen_size(board);
        }
    }

    /// A panel told us where it sits in a panel wall (1 left, 2 centre, 3 right, 4 overhead,
    /// 5 low). Without a role and before the player picks a page, it starts on the page that suits
    /// the place, unless another panel shows it already.
    pub fn place(&mut self, id: u64, place: u8) {
        let pick: &[&str] = match place {
            1 => &["SHIP", "SYS"],
            2 => &["FLT", "NAV"],
            3 => &["CMBT", "WPN"],
            4 => &["SYS", "QT"],
            5 => &["NAV", "MAP"],
            _ => return,
        };
        let Some(i) = self.panels.iter().position(|p| p.id == id) else { return };
        if self.role_for(&self.panels[i].port).is_some() || self.panels[i].user_at.is_some() {
            return;
        }
        let used: Vec<String> = self.panels.iter().filter(|p| p.id != id).map(|p| p.page.clone()).collect();
        if let Some(page) = pick.iter().find(|p| !used.iter().any(|u| u == *p)) {
            let page = page.to_string();
            let pn = &mut self.panels[i];
            if pn.page != page {
                pn.page = page.clone();
                pn.pending = Some(page.clone());
                pn.pending_why = None;
                pn.requested = Some(page);
            }
        }
    }

    pub fn leave(&mut self, id: u64) {
        self.panels.retain(|p| p.id != id);
    }

    fn mirror_group(&self, port: &str) -> Option<&Vec<String>> {
        self.mirrors.iter().find(|g| g.iter().any(|p| p.eq_ignore_ascii_case(port)))
    }

    /// A panel reports the page it now shows (the player picked it, or the panel followed the seat).
    pub fn shown(&mut self, id: u64, page: &str) {
        let Some(i) = self.panels.iter().position(|p| p.id == id) else { return };
        if self.panels[i].pending.as_deref() == Some(page) {
            self.panels[i].pending = None;
        }
        if self.panels[i].requested.take().as_deref() == Some(page) {
            // The page the bridge asked for: not the player's doing.
            self.panels[i].page = page.to_owned();
            return;
        }
        let old = std::mem::replace(&mut self.panels[i].page, page.to_owned());
        if old == page {
            return;
        }
        self.panels[i].touched = Instant::now();
        self.panels[i].user_at = Some(Instant::now());
        self.panels[i].pin = Some(self.context.clone());
        let port = self.panels[i].port.clone();
        let group: Vec<String> = self.mirror_group(&port).cloned().unwrap_or_default();
        for p in self.panels.iter_mut() {
            if p.id == id {
                continue;
            }
            if group.iter().any(|g| g.eq_ignore_ascii_case(&p.port)) {
                p.page = page.to_owned();
                p.pending = Some(page.to_owned());
                p.requested = Some(page.to_owned());
            } else if self.swap && p.page == page && page != "SET" && !old.is_empty() && old != "SET" {
                p.page = old.clone();
                p.pending = Some(old.clone());
                p.requested = Some(old.clone());
            }
        }
    }

    /// The context changed: pages picked in another context are free again.
    pub fn set_context(&mut self, ctx: &str) {
        if self.context == ctx {
            return;
        }
        self.context = ctx.to_owned();
        for p in self.panels.iter_mut() {
            if p.pin.as_deref().is_some_and(|c| c != ctx) {
                p.pin = None;
            }
        }
    }

    /// The page change waiting for a panel, if any (taken once).
    #[allow(dead_code)]
    pub fn take_pending(&mut self, id: u64) -> Option<String> {
        self.take_pending_auto(id).map(|p| p.0)
    }

    /// The page change waiting for a panel and, when the situation picked it, why.
    pub fn take_pending_auto(&mut self, id: u64) -> Option<(String, Option<String>)> {
        let p = self.panels.iter_mut().find(|p| p.id == id)?;
        let page = p.pending.take()?;
        Some((page, p.pending_why.take()))
    }

    /// Spreads a situation's pages across the panels, most useful page on the first panel, in the
    /// order they connected. Panels the player picked a page on in this context keep it
    /// (and nobody else is given it); panels in a mirror group get the same page. Afterwards no
    /// two panels show the same page: spare panels keep theirs if nobody else has it, else they
    /// take the next most useful one.
    ///
    /// `allowed`: the only pages that make sense now (on foot), spare panels included; None: any.
    pub fn apply_situation(&mut self, pages: &[&str], why: &str, allowed: Option<&[&str]>) {
        self.apply_situation_as(pages, why, allowed, false);
    }

    /// With `largest_first`, the first page goes to the biggest screen (a contract accepted: the
    /// Mission page on the largest panel), else panels go in the order they connected.
    pub fn apply_situation_as(&mut self, pages: &[&str], why: &str, allowed: Option<&[&str]>, largest_first: bool) {
        let ctx = self.context.clone();
        // A page the player picked in this context stays; one picked in another context (seconds
        // ago, climbing out of the seat) doesn't fit what they're doing now.
        let busy = |p: &Panel| p.pin.as_deref() == Some(ctx.as_str());
        let fits = |pg: &str| allowed.is_none_or(|a| a.contains(&pg));
        let mut ranked: Vec<&str> = pages.to_vec();
        for f in allowed.unwrap_or(&[]).iter().chain(FALLBACK) {
            if !ranked.contains(f) && fits(f) {
                ranked.push(f);
            }
        }
        // More panels than pages that fit: any free page, rather than two the same.
        for f in FALLBACK {
            if !ranked.contains(f) {
                ranked.push(f);
            }
        }
        let mut taken: Vec<String> = self.panels.iter().filter(|p| busy(p)).map(|p| p.page.clone()).collect();
        let mut order: Vec<usize> = (0..self.panels.len()).filter(|&i| !busy(&self.panels[i])).collect();
        if largest_first {
            order.sort_by_key(|&i| (std::cmp::Reverse(self.panels[i].size), self.panels[i].id));
        } else {
            order.sort_by_key(|&i| self.panels[i].id);
        }
        let mut group_page: Vec<(Vec<String>, String)> = Vec::new();
        let mut assigned: Vec<(usize, String)> = Vec::new();
        let mut spare: Vec<usize> = Vec::new();
        // The situation's own pages first, one per panel.
        let mut own = pages.iter();
        for &i in &order {
            let group = self.mirror_group(&self.panels[i].port).cloned();
            if let Some(g) = &group {
                if let Some((_, pg)) = group_page.iter().find(|(k, _)| k == g) {
                    assigned.push((i, pg.clone()));
                    continue;
                }
            }
            match own.by_ref().find(|p| !taken.iter().any(|t| t == *p)) {
                Some(pg) => {
                    taken.push(pg.to_string());
                    if let Some(g) = group {
                        group_page.push((g, pg.to_string()));
                    }
                    assigned.push((i, pg.to_string()));
                }
                None => spare.push(i),
            }
        }
        // Spare panels: keep a page nobody else shows, else the next most useful free one.
        for i in spare {
            let cur = self.panels[i].page.clone();
            let pg = if !cur.is_empty() && cur != "SET" && !taken.contains(&cur) && fits(&cur) {
                cur
            } else {
                ranked.iter().find(|p| !taken.iter().any(|t| t == *p)).map(|p| p.to_string()).unwrap_or(cur)
            };
            taken.push(pg.clone());
            assigned.push((i, pg));
        }
        for (i, page) in assigned {
            let p = &mut self.panels[i];
            if p.page != page {
                p.page = page.clone();
                p.requested = Some(page.clone());
                p.pending = Some(page);
                p.pending_why = Some(why.to_owned());
            }
        }
    }

    /// Whether two panels share a page that they shouldn't (mirrored panels may).
    #[cfg(test)]
    pub fn duplicates(&self) -> Vec<String> {
        let mut seen: Vec<(&str, &str)> = Vec::new();
        let mut dup = Vec::new();
        for p in &self.panels {
            let mirrored = |a: &str, b: &str| self.mirror_group(a).is_some_and(|g| g.iter().any(|x| x.eq_ignore_ascii_case(b)));
            if seen.iter().any(|(pg, port)| *pg == p.page && !mirrored(port, &p.port)) {
                dup.push(p.page.clone());
            }
            seen.push((&p.page, &p.port));
        }
        dup
    }

    /// After an automatic change on `keep`, moves any other panel showing the same page to a free one.
    fn dedupe_after(&mut self, keep: &[u64]) {
        let pages: Vec<String> = self.panels.iter().map(|p| p.page.clone()).collect();
        let mut taken: Vec<String> = self.panels.iter().filter(|p| keep.contains(&p.id)).map(|p| p.page.clone()).collect();
        let ids: Vec<u64> = {
            let mut v: Vec<&Panel> = self.panels.iter().filter(|p| !keep.contains(&p.id)).collect();
            v.sort_by_key(|p| p.id);
            v.iter().map(|p| p.id).collect()
        };
        for id in ids {
            let i = self.panels.iter().position(|p| p.id == id).expect("panel");
            let cur = self.panels[i].page.clone();
            let mirrored_with_kept = keep.iter().any(|k| {
                self.panels.iter().find(|p| p.id == *k).is_some_and(|kp| self.mirror_group(&kp.port).is_some_and(|g| g.iter().any(|x| x.eq_ignore_ascii_case(&self.panels[i].port))))
            });
            if !taken.contains(&cur) || mirrored_with_kept {
                taken.push(cur);
                continue;
            }
            let free = FALLBACK.iter().find(|f| !taken.iter().any(|t| t == *f) && !pages.iter().any(|p| p == *f)).or_else(|| FALLBACK.iter().find(|f| !taken.iter().any(|t| t == *f)));
            if let Some(f) = free {
                let f = f.to_string();
                taken.push(f.clone());
                let p = &mut self.panels[i];
                p.page = f.clone();
                p.requested = Some(f.clone());
                p.pending = Some(f);
                p.pending_why = None;
            }
        }
    }

    /// Puts a page on the voice panel when one is set and connected, else the panel touched last
    /// (voice commands).
    pub fn show_on_primary(&mut self, page: &str) {
        let chosen = (!self.voice_panel.is_empty()).then(|| self.panels.iter().find(|p| p.port.eq_ignore_ascii_case(&self.voice_panel)).map(|p| p.id)).flatten();
        if let Some(id) = chosen.or_else(|| self.panels.iter().max_by_key(|p| p.touched).map(|p| p.id)) {
            // The panel that had this page takes the primary's old one.
            let old = self.panels.iter().find(|p| p.id == id).map(|p| p.page.clone()).unwrap_or_default();
            let other = self.panels.iter().find(|p| p.id != id && p.page == page).map(|p| p.id);
            self.force(id, page);
            if let Some(o) = other {
                if !old.is_empty() && old != "SET" {
                    self.force(o, &old);
                }
            }
            self.dedupe_after(&[id]);
        }
    }

    /// Battle stations: combat on the main panel, systems on the next, flight on the third.
    pub fn battle_stations(&mut self) {
        let mut order: Vec<u64> = {
            let mut v: Vec<&Panel> = self.panels.iter().collect();
            v.sort_by(|a, b| b.touched.cmp(&a.touched));
            v.iter().map(|p| p.id).collect()
        };
        let kept: Vec<u64> = order.iter().take(4).copied().collect();
        for (id, page) in order.drain(..).zip(["CMBT", "SYS", "FLT", "WPN"]) {
            self.force(id, page);
        }
        self.dedupe_after(&kept);
    }

    fn force(&mut self, id: u64, page: &str) {
        if let Some(p) = self.panels.iter_mut().find(|p| p.id == id) {
            p.page = page.to_owned();
            p.pending = Some(page.to_owned());
            p.pending_why = None;
            p.requested = Some(page.to_owned());
        }
    }
}

/// Parses `COM5=FLT,NAV`.
pub fn parse_role(s: &str) -> Option<(String, Vec<String>)> {
    let (port, pages) = s.split_once('=')?;
    let pages: Vec<String> = pages.split(',').map(|p| p.trim().to_ascii_uppercase()).filter(|p| !p.is_empty()).collect();
    (!port.trim().is_empty() && !pages.is_empty()).then(|| (port.trim().to_owned(), pages))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_take_different_pages_and_swap_instead_of_duplicating() {
        let mut c = Coord::new(HashMap::new(), Vec::new(), true);
        let a = c.join("COM5");
        let b = c.join("COM7");
        assert_eq!(c.take_pending(a).as_deref(), Some("FLT"));
        assert_eq!(c.take_pending(b).as_deref(), Some("SYS"));
        // The player puts SYS on panel A: panel B takes A's old page.
        c.shown(a, "SYS");
        assert_eq!(c.take_pending(b).as_deref(), Some("FLT"));
        assert_eq!(c.take_pending(a), None);
    }

    #[test]
    fn roles_and_mirrors() {
        let roles = [parse_role("COM9=MAP,NAV").unwrap()].into_iter().collect();
        let mut c = Coord::new(roles, vec![vec!["COM5".into(), "COM9".into()]], true);
        let a = c.join("COM5");
        let b = c.join("COM9");
        assert_eq!(c.take_pending(b).as_deref(), Some("MAP"));
        let _ = c.take_pending(a);
        c.shown(a, "WPN");
        assert_eq!(c.take_pending(b).as_deref(), Some("WPN"));
    }

    #[test]
    fn voice_goes_to_the_panel_touched_last() {
        let mut c = Coord::new(HashMap::new(), Vec::new(), false);
        let a = c.join("A");
        let b = c.join("B");
        let _ = (c.take_pending(a), c.take_pending(b));
        std::thread::sleep(std::time::Duration::from_millis(5));
        c.shown(b, "NAV");
        c.show_on_primary("MAP");
        assert_eq!(c.take_pending(b).as_deref(), Some("MAP"));
        assert_eq!(c.take_pending(a), None);
    }

    #[test]
    fn automatic_pages_never_repeat() {
        use crate::situation::{pages, Facts, Situ};
        for n in 1..=6 {
            let mut c = Coord::new(HashMap::new(), vec![], true);
            let ids: Vec<u64> = (0..n).map(|k| c.join(&format!("COM{}", k + 3))).collect();
            for &id in &ids {
                c.take_pending(id);
            }
            // The player had two panels on the same page (swaps off), then situations come and go.
            let f = Facts { contract: true, trade_here: true, cargo: 46, ..Default::default() };
            for s in [Situ::Flight, Situ::OnFoot, Situ::Combat, Situ::Quantum, Situ::Eva, Situ::Trading, Situ::Operations(7), Situ::Flight] {
                let (list, why) = pages(s, &f);
                c.apply_situation(&list, why, None);
                assert!(c.duplicates().is_empty(), "{n} panels, {s:?}: {:?}", c.duplicates());
                for &id in &ids {
                    if let Some(p) = c.take_pending(id) {
                        c.shown(id, &p);
                    }
                }
            }
            c.show_on_primary("MAP");
            assert!(c.duplicates().is_empty(), "{n} panels after voice: {:?}", c.duplicates());
            c.battle_stations();
            assert!(c.duplicates().is_empty(), "{n} panels after battle stations: {:?}", c.duplicates());
        }
    }
}

#[cfg(test)]
mod largest_tests {
    use super::*;
    #[test]
    fn the_contract_card_goes_to_the_biggest_screen() {
        let mut c = Coord::new(HashMap::new(), vec![], false);
        let small = c.join("COM5");
        let big = c.join("COM23");
        c.set_board(small, "crow35");
        c.set_board(big, "crow70");
        let _ = (c.take_pending_auto(small), c.take_pending_auto(big));
        c.set_context("foot");
        c.apply_situation_as(&["MSN", "VIT"], "Contract accepted", None, true);
        assert_eq!(c.take_pending_auto(big).map(|p| p.0), Some("MSN".into()));
        assert_eq!(c.take_pending_auto(small).map(|p| p.0), Some("VIT".into()));
    }
}
