//! Makes several panels work as one cockpit.
//!
//! - Roles: each multifunction panel starts on its own page. Give pages per port with
//!   `--role COM5=FLT,NAV`; without roles, panels take FLT, SYS, CMBT, NAV, ... in the order they
//!   connect.
//! - Swap: when you put a page on one panel that another is already showing, the other takes your
//!   old page, so two screens never show the same thing (turn off with --no-swap).
//! - Mirror: `--mirror COM5,COM7` makes those panels follow each other.
//! - Voice and "battle stations" go to the panel touched last.

use std::collections::HashMap;
use std::time::Instant;

const AUTO_ORDER: &[&str] = &["FLT", "SYS", "CMBT", "NAV", "WPN", "MAP", "SHIP", "QT"];

#[derive(Debug)]
struct Panel {
    id: u64,
    port: String,
    page: String,
    pending: Option<String>,
    touched: Instant,
}

#[derive(Default)]
pub struct Coord {
    panels: Vec<Panel>,
    next_id: u64,
    pub roles: HashMap<String, Vec<String>>,
    pub mirrors: Vec<Vec<String>>,
    pub swap: bool,
}

impl Coord {
    pub fn new(roles: HashMap<String, Vec<String>>, mirrors: Vec<Vec<String>>, swap: bool) -> Coord {
        Coord { roles, mirrors, swap, ..Default::default() }
    }

    fn role_for(&self, port: &str) -> Option<&Vec<String>> {
        self.roles.iter().find(|(k, _)| k.eq_ignore_ascii_case(port)).map(|(_, v)| v)
    }

    /// A multifunction panel connected. Returns its id; its first page is queued.
    pub fn join(&mut self, port: &str) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let page = match self.role_for(port).and_then(|r| r.first()) {
            Some(p) => p.clone(),
            None => {
                let used: Vec<&str> = self.panels.iter().map(|p| p.page.as_str()).collect();
                AUTO_ORDER.iter().find(|p| !used.contains(p)).unwrap_or(&"FLT").to_string()
            }
        };
        self.panels.push(Panel { id, port: port.to_owned(), page: page.clone(), pending: Some(page), touched: Instant::now() });
        id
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
        let old = std::mem::replace(&mut self.panels[i].page, page.to_owned());
        if old == page {
            return;
        }
        self.panels[i].touched = Instant::now();
        let port = self.panels[i].port.clone();
        let group: Vec<String> = self.mirror_group(&port).cloned().unwrap_or_default();
        for p in self.panels.iter_mut() {
            if p.id == id {
                continue;
            }
            if group.iter().any(|g| g.eq_ignore_ascii_case(&p.port)) {
                p.page = page.to_owned();
                p.pending = Some(page.to_owned());
            } else if self.swap && p.page == page && page != "SET" && !old.is_empty() && old != "SET" {
                p.page = old.clone();
                p.pending = Some(old.clone());
            }
        }
    }

    /// The page change waiting for a panel, if any (taken once).
    pub fn take_pending(&mut self, id: u64) -> Option<String> {
        self.panels.iter_mut().find(|p| p.id == id).and_then(|p| p.pending.take())
    }

    /// Puts a page on the panel touched last (voice commands).
    pub fn show_on_primary(&mut self, page: &str) {
        if let Some(id) = self.panels.iter().max_by_key(|p| p.touched).map(|p| p.id) {
            self.force(id, page);
        }
    }

    /// Battle stations: combat on the main panel, systems on the next, flight on the third.
    pub fn battle_stations(&mut self) {
        let mut order: Vec<u64> = {
            let mut v: Vec<&Panel> = self.panels.iter().collect();
            v.sort_by(|a, b| b.touched.cmp(&a.touched));
            v.iter().map(|p| p.id).collect()
        };
        for (id, page) in order.drain(..).zip(["CMBT", "SYS", "FLT", "WPN"]) {
            self.force(id, page);
        }
    }

    fn force(&mut self, id: u64, page: &str) {
        if let Some(p) = self.panels.iter_mut().find(|p| p.id == id) {
            p.page = page.to_owned();
            p.pending = Some(page.to_owned());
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
}
