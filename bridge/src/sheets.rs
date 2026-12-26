//! Lists for the panels: your shopping list, your things, each ship's service record. The app has
//! them too; here they go as lines of text (picture kind 14) to the one panel that asked, which
//! shows them as a list over its page (vmfd_ui_lists.c).
//!
//! The lines, tab-separated: `S list`, `T title`, `H heading right`, `I id state text right`
//! (state 0 plain, 1 ticked, 2 to tick, 3 opens), `N note`.

use serde::{Deserialize, Serialize};
use serde_json::Value as J;
use std::path::{Path, PathBuf};

pub const SHOPPING: u8 = 1;
pub const THINGS: u8 = 2;
pub const RECORD: u8 = 3;

/// The shopping list as last planned in the app, and what you've ticked off.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Shopping {
    #[serde(default)]
    pub trip: crate::shoplist::Trip,
    #[serde(default)]
    pub got: Vec<String>,
}

fn file(dir: &Path) -> PathBuf {
    dir.join("shopping.json")
}
pub fn shopping(dir: &Path) -> Shopping {
    std::fs::read(file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
/// A new trip: what was already ticked and is still on it stays ticked.
pub fn set_trip(dir: &Path, trip: crate::shoplist::Trip) -> Shopping {
    let mut s = shopping(dir);
    s.got.retain(|g| trip.stops.iter().any(|t| t.buys.iter().any(|b| b.item == *g)));
    s.trip = trip;
    save(dir, &s);
    s
}
pub fn clear(dir: &Path) {
    let _ = std::fs::remove_file(file(dir));
}
pub fn tick(dir: &Path, item: &str) -> Shopping {
    let mut s = shopping(dir);
    match s.got.iter().position(|g| g == item) {
        Some(i) => {
            s.got.remove(i);
        }
        None => s.got.push(item.to_owned()),
    }
    save(dir, &s);
    s
}
fn save(dir: &Path, s: &Shopping) {
    if let Ok(b) = serde_json::to_vec(s) {
        let _ = std::fs::write(file(dir), b);
    }
}

/// Only what the panels' fonts draw.
fn plain(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            c if c.is_ascii() && !c.is_control() => c,
            _ => ' ',
        })
        .take(70)
        .collect();
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// 1234567 -> "1,234,567".
fn thousands(n: u64) -> String {
    let d = n.to_string();
    d.bytes().enumerate().fold(String::new(), |mut o, (i, c)| {
        if i > 0 && (d.len() - i) % 3 == 0 {
            o.push(',');
        }
        o.push(c as char);
        o
    })
}
fn ago(ms: i64, now: i64) -> String {
    match (now - ms) / 86_400_000 {
        _ if ms <= 0 => String::new(),
        0 => "today".into(),
        1 => "yesterday".into(),
        d => format!("{d} days ago"),
    }
}

fn shopping_lines(s: &Shopping) -> String {
    let mut o = "T\tShopping list\n".to_owned();
    if s.trip.stops.is_empty() {
        return o + "N\tNothing planned. Make the list in the app, under Loadout lab: it finds the fewest stops that sell it all.\n";
    }
    let mut id = 0;
    let left: u64 = s.trip.stops.iter().flat_map(|t| &t.buys).filter(|b| !s.got.contains(&b.item)).map(|b| b.price).sum();
    o += &if left > 0 { format!("H\tStill to spend\t{} aUEC\n", thousands(left)) } else { "H\tAll bought\t\n".into() };
    for (i, t) in s.trip.stops.iter().enumerate() {
        o += &format!("H\t{}. {}\t{}\n", i + 1, plain(&t.place), plain(&t.system));
        for b in &t.buys {
            let shop = if b.shop.is_empty() { String::new() } else { format!(" - {}", b.shop) };
            o += &format!("I\t{id}\t{}\t{}\t{}\n", if s.got.contains(&b.item) { 1 } else { 2 }, plain(&format!("{}{shop}", b.item)), thousands(b.price));
            id += 1;
        }
    }
    if !s.trip.missing.is_empty() {
        o += &format!("N\tNot sold anywhere known: {}\n", plain(&s.trip.missing.join(", ")));
    }
    o
}

/// Everything you've put away, by place; or what's at one of them.
fn things_lines(r: &J, at: i16, now: i64) -> String {
    let mut o = "T\tYour things\n".to_owned();
    let places = r["places"].as_array().cloned().unwrap_or_default();
    let name = |p: &J| match p["place"].as_str().unwrap_or("") {
        "" => "Somewhere without a name".to_owned(),
        n => plain(n),
    };
    if r["off"].as_bool() == Some(true) || places.is_empty() {
        return o + "N\tNothing yet. StarScreen notes what you store, buy and drop as the game logs it.\n";
    }
    if let Some(p) = usize::try_from(at).ok().and_then(|i| places.get(i)) {
        o += "I\t-1\t3\tAll places\t\n";
        o += &format!("H\t{}\t{}\n", name(p), ago(p["at"].as_i64().unwrap_or(0), now));
        let items = p["items"].as_array().cloned().unwrap_or_default();
        for i in items.iter().take(70) {
            let how = match i["how"].as_u64() { Some(1) => "in a container", Some(2) => "bought", Some(3) => "dropped", _ => "stored" };
            let n = i["n"].as_u64().unwrap_or(1);
            o += &format!("I\t-1\t0\t{}{}\t{how}, {}\n", if n > 1 { format!("{n} x ") } else { String::new() }, plain(i["name"].as_str().unwrap_or("")), ago(i["at"].as_i64().unwrap_or(0), now));
        }
        if items.len() > 70 {
            o += &format!("N\tAnd {} more: the app's Logbook has them all.\n", items.len() - 70);
        }
        return o;
    }
    for (i, p) in places.iter().enumerate().take(60) {
        let n: u64 = p["items"].as_array().into_iter().flatten().map(|x| x["n"].as_u64().unwrap_or(1)).sum();
        o += &format!("I\t{i}\t3\t{}\t{n}, {}\n", name(p), ago(p["at"].as_i64().unwrap_or(0), now));
    }
    o + "N\tThe game never lists what you own: this is what it logged you storing, buying and dropping.\n"
}

/// The ship you're in first, then the rest, most flown first.
fn record_lines(ships: &[J], now_in: &str, now: i64) -> String {
    let mut o = "T\tService record\n".to_owned();
    if ships.is_empty() {
        return o + "N\tNo recorded flights yet.\n";
    }
    let here = |s: &J| !now_in.is_empty() && s["ship"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(now_in));
    let mut list: Vec<&J> = ships.iter().collect();
    list.sort_by_key(|s| !here(s));
    let f = |s: &J, k: &str| s[k].as_f64().unwrap_or(0.0);
    let dist = |m: f64| if m >= 1e9 { format!("{} Gm", thousands((m / 1e9).round() as u64)) } else if m >= 1e6 { format!("{} Mm", thousands((m / 1e6).round() as u64)) } else { format!("{} km", thousands((m / 1e3).round() as u64)) };
    let some = |n: f64, one: &str, many: &str| format!("{} {}", thousands(n as u64), if n as u64 == 1 { one } else { many });
    for s in list.into_iter().take(16) {
        o += &format!("H\t{}\t{:.1} h\n", plain(s["ship"].as_str().unwrap_or("")), f(s, "hours"));
        o += &format!("I\t-1\t0\t{}\t{}\n", some(f(s, "flights"), "flight", "flights"), some(f(s, "landings"), "landing", "landings"));
        o += &format!("I\t-1\t0\tFlown\t{}\n", dist(f(s, "dist_m")));
        if f(s, "jumps") > 0.0 {
            o += &format!("I\t-1\t0\t{}\t{}\n", some(f(s, "jumps"), "quantum jump", "quantum jumps"), dist(f(s, "qt_m")));
        }
        if f(s, "combat_min") >= 1.0 || f(s, "kills") > 0.0 || f(s, "deaths") > 0.0 {
            o += &format!("I\t-1\t0\tIn combat {:.0} min\t{}, {}\n", f(s, "combat_min"), some(f(s, "kills"), "kill", "kills"), some(f(s, "deaths"), "death", "deaths"));
        }
        o += &format!("I\t-1\t0\tTop speed\t{:.0} m/s\n", f(s, "top_speed"));
        let last = s["last_place"].as_str().unwrap_or("");
        o += &format!("I\t-1\t0\tLast flown {}\t{}\n", ago(s["last"].as_i64().unwrap_or(0), now), plain(last));
    }
    o
}

/// A panel's ask (PANEL command 17): op 0 show, 1 a tick on row `arg`. What to send back.
pub fn for_panel(dir: &Path, list: u8, op: u8, arg: i16, ship: &str) -> crate::planet::PlanetTex {
    let now = crate::timers::now_ms();
    let body = match list {
        SHOPPING => {
            let mut s = shopping(dir);
            if op == 1 {
                let item = s.trip.stops.iter().flat_map(|t| &t.buys).nth(arg.max(0) as usize).map(|b| b.item.clone());
                if let Some(i) = item {
                    s = tick(dir, &i);
                }
            }
            shopping_lines(&s)
        }
        THINGS => things_lines(&crate::inventory::report(crate::gamedata::current().as_deref()), arg, now),
        RECORD => record_lines(&crate::career::ships(&crate::career::flights(&dir.join("flights"))), ship, now),
        _ => "T\tNot here\nN\tUpdate the StarScreen app: it doesn't know this list.\n".into(),
    };
    crate::roommap::words_for_panel(14, format!("S\t{list}\n{body}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shoplist::{Buy, Stop, Trip};
    use serde_json::json;

    #[test]
    fn a_shopping_list_ticks_off() {
        let dir = std::env::temp_dir().join(format!("ss-sheets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let buy = |item: &str, price| Buy { item: item.into(), shop: "Center\u{2019}s Mass".into(), price };
        let trip = Trip { stops: vec![Stop { system: "Stanton".into(), place: "Area18".into(), buys: vec![buy("P4-AR", 1500), buy("Medpen", 90)], total: 1590 }], total: 1590, missing: vec![] };
        set_trip(&dir, trip.clone());
        let t = shopping_lines(&tick(&dir, "P4-AR"));
        assert_eq!(t, "T\tShopping list\nH\tStill to spend\t90 aUEC\nH\t1. Area18\tStanton\nI\t0\t1\tP4-AR - Center's Mass\t1,500\nI\t1\t2\tMedpen - Center's Mass\t90\n");
        assert_eq!(set_trip(&dir, trip).got, vec!["P4-AR"], "planned again: still ticked");
        assert!(tick(&dir, "P4-AR").got.is_empty());
        clear(&dir);
        assert!(shopping_lines(&shopping(&dir)).contains("Nothing planned"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn things_and_records_read_plainly() {
        let day = 86_400_000;
        let r = json!({"places": [{"place": "Grim HEX", "at": 9 * day, "items": [{"name": "Medpen", "how": 0, "n": 3, "at": 9 * day}, {"name": "P4-AR", "how": 3, "n": 1, "at": 8 * day}]}]});
        assert!(things_lines(&r, -1, 10 * day).starts_with("T\tYour things\nI\t0\t3\tGrim HEX\t4, yesterday\nN\t"));
        assert_eq!(things_lines(&r, 0, 10 * day), "T\tYour things\nI\t-1\t3\tAll places\t\nH\tGrim HEX\tyesterday\nI\t-1\t0\t3 x Medpen\tstored, yesterday\nI\t-1\t0\tP4-AR\tdropped, 2 days ago\n");
        let ship = |n: &str, h: f64| json!({"ship": n, "hours": h, "flights": 1, "landings": 2, "dist_m": 12_345_000.0, "jumps": 0, "top_speed": 1100.4, "last": 10 * day, "last_place": "Area18"});
        let t = record_lines(&[ship("Zeus", 9.0), ship("Gladius", 1.25)], "gladius", 10 * day);
        assert!(t.starts_with("T\tService record\nH\tGladius\t1.2 h\nI\t-1\t0\t1 flight\t2 landings\nI\t-1\t0\tFlown\t12 Mm\nI\t-1\t0\tTop speed\t1100 m/s\nI\t-1\t0\tLast flown today\tArea18\nH\tZeus"), "{t}");
    }
}
