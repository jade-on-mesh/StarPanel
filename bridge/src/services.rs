//! Where you can trade, refine, heal or refuel: from UEX's list of terminals (uexcorp.space),
//! matched to StarMap's places by name so each has a position. Fetched whole when you first ask
//! for it (nothing about you goes out) and kept a day; StarMap's own notes on med bays are added.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value as J;

use crate::starmap::Poi;

pub const TRADE: u8 = 1;
pub const REFINE: u8 = 2;
pub const HEAL: u8 = 4;
pub const FUEL: u8 = 8;

/// The panel's list categories after StarMap's own eight: 8 trade, 9 refine, 10 heal, 11 refuel.
pub fn of_category(cat: u8) -> Option<u8> {
    match cat {
        8 => Some(TRADE),
        9 => Some(REFINE),
        10 => Some(HEAL),
        11 => Some(FUEL),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Site {
    /// The station, city or outpost, folded ("hurl1greengladestation").
    pub key: String,
    pub system: String,
    pub has: u8,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    fetched: u64,
    sites: Vec<Site>,
}

static SITES: Mutex<Option<Arc<Vec<Site>>>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// UEX's terminals to the places they're at, with what each place offers.
pub fn from_terminals(list: &[J]) -> Vec<Site> {
    let mut by: std::collections::BTreeMap<(String, String), u8> = Default::default();
    for t in list {
        let s = |k: &str| t[k].as_str().unwrap_or("").trim().to_owned();
        let on = |k: &str| t[k].as_i64() == Some(1) || t[k].as_bool() == Some(true) || t[k].as_str() == Some("1");
        let place = ["space_station_name", "city_name", "outpost_name", "poi_name"].iter().map(|k| s(k)).find(|v| !v.is_empty());
        let Some(place) = place else { continue };
        let (kind, name) = (s("type").to_lowercase(), format!("{} {}", s("name"), s("displayname")).to_lowercase());
        let mut has = 0;
        if kind == "commodity" {
            has |= TRADE;
        }
        if on("is_refinery") || kind.contains("refinery") || name.contains("refinery") {
            has |= REFINE;
        }
        if on("is_medical") || ["hospital", "clinic", "medical"].iter().any(|w| name.contains(w)) {
            has |= HEAL;
        }
        if on("is_refuel") || kind == "fuel" {
            has |= FUEL;
        }
        if has != 0 {
            *by.entry((norm(&place), s("star_system_name").to_lowercase())).or_default() |= has;
        }
    }
    by.into_iter().map(|((key, system), has)| Site { key, system, has }).collect()
}

fn file(dir: &Path) -> PathBuf {
    dir.join("services.json")
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The sites, if they're here; asked for in the background when they aren't.
pub fn sites() -> Option<Arc<Vec<Site>>> {
    if let Some(s) = SITES.lock().expect("services").clone() {
        return Some(s);
    }
    if !BUSY.swap(true, Ordering::Relaxed) {
        std::thread::spawn(|| {
            let dir = crate::paths::data_dir();
            let kept: Kept = std::fs::read(file(&dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let fresh = now_s().saturating_sub(kept.fetched) < 86400 && !kept.sites.is_empty();
            let list = if fresh {
                kept.sites
            } else {
                match crate::trade::get("https://api.uexcorp.uk/2.0/terminals") {
                    Ok(v) if !v.is_empty() => {
                        let sites = from_terminals(&v);
                        tracing::info!(terminals = v.len(), places = sites.len(), "services: from UEX");
                        let _ = std::fs::write(file(&dir), serde_json::to_vec(&Kept { fetched: now_s(), sites: sites.clone() }).unwrap_or_default());
                        sites
                    }
                    r => {
                        tracing::warn!("services: UEX can't be reached ({:?}), using what's kept", r.err().map(|e| e.to_string()));
                        kept.sites
                    }
                }
            };
            let got = !list.is_empty();
            if got {
                *SITES.lock().expect("services") = Some(Arc::new(list));
            } else {
                // Try again in a minute, not at every look.
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
            BUSY.store(false, Ordering::Relaxed);
        });
    }
    None
}

/// What a StarMap place offers. UEX and StarMap name rest stops a little differently: "HUR-L1
/// Green Glade Station" is "HUR-L1-A Green Glade Station" there.
pub fn at(p: &Poi, sites: &[Site]) -> u8 {
    let bay = p.medbay.trim();
    let mut has = if !bay.is_empty() && bay != "0" && !bay.eq_ignore_ascii_case("no") && !bay.eq_ignore_ascii_case("none") { HEAL } else { 0 };
    let n = norm(&p.name);
    if n.len() < 4 {
        return has;
    }
    let sys = p.system.to_lowercase();
    // "hurl1agreengladestation" -> "hurl1greengladestation"
    let b = n.as_bytes();
    let plain = (b.len() > 7 && b[3] == b'l' && b[4].is_ascii_digit() && b[5] == b'a').then(|| format!("{}{}", &n[..5], &n[6..]));
    for s in sites.iter().filter(|s| s.system.is_empty() || sys.is_empty() || s.system == sys) {
        if s.key == n || plain.as_deref() == Some(s.key.as_str()) || (plain.is_some() && s.key.len() >= 5 && s.key.len() <= 6 && n.starts_with(&s.key[..5])) {
            has |= s.has;
        }
    }
    has
}

/// "Where can I refine this?", "nearest med bay", "where's the closest place to refuel": which.
pub fn ask(text: &str) -> Option<u8> {
    let t: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let w: Vec<&str> = t.split_whitespace().collect();
    let has = |l: &[&str]| w.iter().any(|x| l.contains(x));
    let t = w.join(" ");
    if !(has(&["nearest", "closest"]) || t.contains("where can") || t.contains("where do i") || t.contains("where to") || t.contains("where s the") || t.contains("where is the")) {
        return None;
    }
    if has(&["refine", "refinery", "refineries", "refined"]) {
        Some(REFINE)
    } else if has(&["heal", "healed", "hospital", "clinic", "medbay", "doctor", "treated", "patched"]) || t.contains("med bay") || t.contains("medical bay") {
        Some(HEAL)
    } else if has(&["refuel", "fuel"]) && !has(&["buy", "price", "sell"]) {
        Some(FUEL)
    } else if t.contains("trade terminal") || t.contains("sell my cargo") || t.contains("sell cargo") || t.contains("sell this cargo") || t.contains("commodity terminal") {
        Some(TRADE)
    } else {
        None
    }
}

/// The answer, spoken, and its card's lines.
pub fn answer(want: u8) -> (String, Vec<String>) {
    let t0 = std::time::Instant::now();
    let list = loop {
        if let Some(s) = sites() {
            break s;
        }
        if t0.elapsed().as_secs() >= 12 {
            return ("I can't get the list of services right now. Try me again in a minute.".into(), Vec::new());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    let near = crate::navigator::nearest_service(want, &list, 4);
    let what = match want {
        REFINE => "refinery",
        HEAL => "place to get patched up",
        FUEL => "place to refuel",
        _ => "trade terminal",
    };
    let Some((name, dist)) = near.first() else { return (format!("I don't know of a {what} in this system."), Vec::new()) };
    let mut say = match dist {
        Some(d) => format!("The nearest {what} I know of is {name}, {d} away."),
        None => format!("I don't know where we are exactly, but there's a {what} at {name}."),
    };
    if let Some((n2, d2)) = near.get(1) {
        say += &match d2 {
            Some(d) => format!(" After that, {n2} at {d}."),
            None => format!(" There's one at {n2} too."),
        };
    }
    (say, near.into_iter().map(|(n, d)| format!("{n}|{}", d.unwrap_or_default())).collect())
}

/// "Trade, refine" for the list's right-hand column.
pub fn words(has: u8) -> String {
    [(TRADE, "trade"), (REFINE, "refine"), (HEAL, "heal"), (FUEL, "fuel")].iter().filter(|(b, _)| has & b != 0).map(|(_, w)| *w).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn asked_about() {
        assert_eq!(ask("Where can I refine this ore?"), Some(REFINE));
        assert_eq!(ask("nova, where's the nearest med bay"), Some(HEAL));
        assert_eq!(ask("where can I refuel"), Some(FUEL));
        assert_eq!(ask("where can I sell my cargo"), Some(TRADE));
        assert_eq!(ask("where can I sell gold"), None);
        assert_eq!(ask("refuel the ship"), None);
    }

    #[test]
    fn terminals_become_places() {
        let v = from_terminals(&[
            json!({"type": "commodity", "space_station_name": "HUR-L1 Green Glade Station", "star_system_name": "Stanton", "name": "Admin - HUR-L1"}),
            json!({"type": "refinery_audit", "space_station_name": "HUR-L1 Green Glade Station", "star_system_name": "Stanton", "name": "Refinement Center"}),
            json!({"type": "item", "city_name": "Lorville", "star_system_name": "Stanton", "name": "Maria Pure of Heart Hospital", "is_medical": 1, "is_refuel": 1}),
            json!({"type": "item", "city_name": "", "name": "Nowhere", "is_medical": 1}),
        ]);
        assert_eq!(v.len(), 2);
        let poi = |n: &str, bay: &str| Poi { name: n.into(), system: "Stanton".into(), medbay: bay.into(), ..Default::default() };
        assert_eq!(at(&poi("HUR-L1-A Green Glade Station", "0"), &v), TRADE | REFINE);
        assert_eq!(at(&poi("Lorville", ""), &v), HEAL | FUEL);
        assert_eq!(at(&poi("Shubin Mining Facility", "1x T3"), &v), HEAL);
        assert_eq!(at(&poi("HUR-L2-A Faithful Dream Station", ""), &v), 0);
        assert_eq!(words(TRADE | HEAL), "trade heal");
    }
}
