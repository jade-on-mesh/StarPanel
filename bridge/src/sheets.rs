//! Lists for the panels: your shopping list, your things, each ship's service record. The app has
//! them too; here they go as lines of text (picture kind 14) to the one panel that asked, which
//! shows them as a list over its page (vmfd_ui_lists.c).
//!
//! The lines, tab-separated: `S list arg`, `T title`, `H heading right`, `I id state text right`
//! (state 0 plain, 1 ticked, 2 to tick, 3 opens), `N note`.

use serde::{Deserialize, Serialize};
use serde_json::Value as J;
use std::path::{Path, PathBuf};

pub const SHOPPING: u8 = 1;
pub const THINGS: u8 = 2;
pub const RECORD: u8 = 3;
/// The mining laser a panel's rock is worked out for.
pub const LASERS: u8 = 4;
/// A run through a location map (roomplan.rs).
pub const ROUTE: u8 = 5;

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
/// Looted: ticked off the list, if it's on it and wasn't yet.
pub fn looted(dir: &Path, item: &str) -> bool {
    let mut s = shopping(dir);
    let Some(i) = s.trip.stops.iter().flat_map(|t| &t.buys).map(|b| b.item.clone()).find(|b| b.eq_ignore_ascii_case(item)) else { return false };
    if s.got.contains(&i) {
        return false;
    }
    s.got.push(i);
    save(dir, &s);
    true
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

/// A place's own number on the page: it stays the same as others come and go.
fn place_id(name: &str) -> i16 {
    let h = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16_777_619));
    (h % 32_000) as i16 + 100
}
const ON_YOU: i16 = 1;
const NEWEST: i16 = 2;
const HAUL: i16 = 3;
const FINDS: i16 = 4;

/// What can turn up where you are: the place's name, and (category, item, rarity 0..4).
#[derive(Default)]
struct Here {
    place: String,
    finds: Vec<(String, String, u8)>,
}
fn here(gd: Option<&crate::gamedata::GameData>) -> Option<Here> {
    let gd = gd?;
    let (kind, place) = crate::navigator::here_place()?;
    let mut best: std::collections::BTreeMap<(String, String), u8> = Default::default();
    for (class, r, cat) in crate::loot::at(&gd.loot, &kind, &place).into_iter().flat_map(|k| &k.items) {
        let e = best.entry((cat.clone(), crate::inventory::item_name(Some(gd), class))).or_default();
        *e = (*e).max(*r);
    }
    Some(Here { place, finds: best.into_iter().map(|((c, n), r)| (c, n, r)).collect() })
}
/// The rarest first, each category by its rarest; what's on your shopping list has a tick box.
fn finds_lines(h: Option<&Here>, wanted: &[String]) -> String {
    let Some(h) = h else {
        return "T\tLoot here\nN\tI don't know where you are. Press Locate on NAV, at a place with loot, and look again.\n".into();
    };
    let mut o = format!("T\tLoot at {}\n", plain(&h.place));
    if h.finds.is_empty() {
        return o + "N\tThe game's files don't show any loot for this place.\n";
    }
    let mut by: std::collections::BTreeMap<&str, Vec<(&str, u8)>> = Default::default();
    for (c, n, r) in &h.finds {
        by.entry(c).or_default().push((n, *r));
    }
    let want = |n: &str| wanted.iter().any(|w| w.eq_ignore_ascii_case(n));
    let list: Vec<&(String, String, u8)> = h.finds.iter().filter(|f| want(&f.1)).collect();
    if !list.is_empty() {
        o += "H\tOn your shopping list\t\n";
        for f in list {
            o += &format!("I\t-1\t2\t{}\t{}\n", plain(&f.1), crate::loot::RARITY[f.2.min(4) as usize]);
        }
    }
    let mut cats: Vec<_> = by.into_iter().collect();
    for c in &mut cats {
        c.1.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    }
    cats.sort_by_key(|c| (c.0 == "Other", std::cmp::Reverse(c.1[0].1)));
    for (c, v) in cats {
        o += &format!("H\t{}\t{}\n", plain(c), v.len());
        for (n, r) in v.iter().take(10) {
            o += &format!("I\t-1\t0\t{}\t{}\n", plain(n), crate::loot::RARITY[(*r).min(4) as usize]);
        }
        if v.len() > 10 {
            o += &format!("N\tAnd {} more.\n", v.len() - 10);
        }
    }
    o + "N\tWhat can turn up here, from the game's files. What's in a crate shows once you take it.\n"
}
/// What you took from crates and bodies, by day and place.
fn haul_lines(r: &J) -> String {
    let rows = r["loot"].as_array().cloned().unwrap_or_default();
    let mut o = "T\tLooted\n".to_owned();
    if rows.is_empty() {
        return o + "N\tNothing yet. What you take from crates and bodies is noted here as you take it.\n";
    }
    let today = r["today"].as_i64().unwrap_or(0);
    let mut last = String::new();
    for i in rows.iter().take(90) {
        let day = match today - i["day"].as_i64().unwrap_or(0) { 0 => "Today".to_owned(), 1 => "Yesterday".to_owned(), d => format!("{d} days ago") };
        let head = match i["place"].as_str().unwrap_or("") { "" => day, p => format!("{day}, {}", plain(p)) };
        if head != last {
            o += &format!("H\t{head}\t\n");
            last = head;
        }
        let n = i["n"].as_u64().unwrap_or(1);
        let from = crate::inventory::FROM.get(i["from"].as_u64().unwrap_or(0) as usize).unwrap_or(&"crate");
        o += &format!("I\t-1\t0\t{}{}\t{from}\n", if n > 1 { format!("{n} x ") } else { String::new() }, plain(i["name"].as_str().unwrap_or("")));
    }
    o
}

/// Your things, for their page: the places (arg -1), or what's at one of them.
fn things_lines(r: &J, on_you: &[(bool, String, u32)], place: &str, at: i16, now: i64) -> String {
    let mut o = String::new();
    let places = r["places"].as_array().cloned().unwrap_or_default();
    let name = |p: &J| match p["place"].as_str().unwrap_or("") {
        "" => "Somewhere without a name".to_owned(),
        n => plain(n),
    };
    let many = |n: u64| if n > 1 { format!("{n} x ") } else { String::new() };
    let how = |i: &J| match i["how"].as_u64() { Some(1) => "In a container", Some(2) => "Bought", Some(3) => "Dropped", _ => "Stored" };
    if at < 0 {
        if r["off"].as_bool() == Some(true) {
            return "N\tTurn on the combat log from Game.log (Options in the app): that's where this comes from.\n".into();
        }
        let today: u64 = r["loot"].as_array().into_iter().flatten().filter(|i| i["day"] == r["today"]).map(|i| i["n"].as_u64().unwrap_or(1)).sum();
        o += &format!("H\tLoot\t\nI\t{HAUL}\t3\tLooted\t{}\nI\t{FINDS}\t3\tLoot here\t{}\n", if today > 0 { format!("{today} today") } else { String::new() }, plain(place));
        if places.is_empty() && on_you.is_empty() {
            return o + "N\tStarScreen notes what you store, move, buy and drop as the game logs it. Nothing yet.\n";
        }
        o += "H\tYour things\t\n";
        if !on_you.is_empty() {
            o += &format!("I\t{ON_YOU}\t3\tOn you\t{}\n", on_you.iter().map(|t| u64::from(t.2)).sum::<u64>());
        }
        if !places.is_empty() {
            o += &format!("I\t{NEWEST}\t3\tNewest first\t\n");
        }
        for p in places.iter().take(90) {
            let n: u64 = p["items"].as_array().into_iter().flatten().map(|x| x["n"].as_u64().unwrap_or(1)).sum();
            let n_ = name(p);
            o += &format!("I\t{}\t3\t{n_}\t{n}\n", place_id(&n_));
        }
        return o + "N\tOnly what Game.log has shown moving: the game never lists what you own.\n";
    }
    if at == ON_YOU {
        o += "T\tOn you\n";
        for (head, worn) in [("Wearing", true), ("Carrying", false)] {
            let list: Vec<_> = on_you.iter().filter(|t| t.0 == worn).collect();
            if !list.is_empty() {
                o += &format!("H\t{head}\t\n");
            }
            for t in list {
                o += &format!("I\t-1\t0\t{}{}\t\n", many(u64::from(t.2)), plain(&t.1));
            }
        }
        return o;
    }
    // (name, how, when, where): a place's things under its heading, or everything by date.
    let row = |i: &J, right: String| format!("I\t-1\t0\t{}{}\t{right}\n", many(i["n"].as_u64().unwrap_or(1)), plain(i["name"].as_str().unwrap_or("")));
    if at == NEWEST {
        let mut all: Vec<(&J, String)> = places.iter().flat_map(|p| p["items"].as_array().into_iter().flatten().map(|i| (i, name(p)))).collect();
        all.sort_by_key(|x| std::cmp::Reverse(x.0["at"].as_i64().unwrap_or(0)));
        o += "T\tNewest first\n";
        let mut day = String::new();
        for (i, p) in all.into_iter().take(70) {
            let d = ago(i["at"].as_i64().unwrap_or(0), now);
            if d != day {
                let mut head = d.clone();
                if let Some(c) = head.get_mut(0..1) {
                    c.make_ascii_uppercase();
                }
                o += &format!("H\t{head}\t\n");
                day = d;
            }
            o += &row(i, p);
        }
        return o;
    }
    let Some(p) = places.iter().find(|p| place_id(&name(p)) == at) else { return "N\tNothing there now.\n".into() };
    o += &format!("T\t{}\n", name(p));
    let items = p["items"].as_array().cloned().unwrap_or_default();
    for kind in ["Stored", "In a container", "Bought", "Dropped"] {
        let list: Vec<&J> = items.iter().filter(|i| how(i) == kind).collect();
        if list.is_empty() {
            continue;
        }
        o += &format!("H\t{kind}\t{}\n", list.len());
        for i in list.iter().take(60) {
            o += &row(i, ago(i["at"].as_i64().unwrap_or(0), now));
        }
        if list.len() > 60 {
            o += &format!("N\tAnd {} more: the app's Logbook has them all.\n", list.len() - 60);
        }
    }
    o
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
        THINGS => {
            let gd = crate::gamedata::current();
            if arg == FINDS {
                let s = shopping(dir);
                let wanted: Vec<String> = s.trip.stops.iter().flat_map(|t| &t.buys).map(|b| b.item.clone()).filter(|i| !s.got.contains(i)).collect();
                finds_lines(here(gd.as_deref()).as_ref(), &wanted)
            } else {
                let r = crate::inventory::report(gd.as_deref());
                if arg == HAUL {
                    haul_lines(&r)
                } else {
                    let place = crate::navigator::here_place().map_or(String::new(), |p| p.1);
                    things_lines(&r, &crate::inventory::on_you(gd.as_deref()), &place, arg, now)
                }
            }
        },
        RECORD => record_lines(&crate::career::ships(&crate::career::flights(&dir.join("flights"))), ship, now),
        LASERS => {
            if op == 1 {
                crate::mining::pick_head(arg.max(0) as usize, ship);
            }
            let v = crate::mining::heads(ship);
            let mut o = "T\tMining laser\n".to_owned();
            for (i, n, on) in &v {
                o += &format!("I\t{i}\t{}\t{}\t\n", if *on { 1 } else { 2 }, plain(n));
            }
            o + if v.is_empty() { "N\tStarScreen hasn't fetched the lasers yet. Open Resources in the app once.\n" } else { "N\tModules and gadgets are set in the app, under Resources.\n" }
        }
        ROUTE => crate::roomplan::for_panel(dir, op, arg),
        _ => "T\tNot here\nN\tUpdate the StarScreen app: it doesn't know this list.\n".into(),
    };
    crate::roommap::words_for_panel(14, format!("S\t{list}\t{arg}\n{body}"))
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
        assert!(looted(&dir, "medpen") && !looted(&dir, "Medpen") && !looted(&dir, "Water"));
        clear(&dir);
        assert!(!looted(&dir, "Medpen"), "no list");
        assert!(shopping_lines(&shopping(&dir)).contains("Nothing planned"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loot_by_day_and_what_a_place_has() {
        let g = |day: i64, place: &str, name: &str, from: u8, n: u32| json!({"day": day, "place": place, "name": name, "from": from, "n": n, "at": 0});
        let r = json!({"today": 9, "loot": [g(9, "Checkmate", "Fuse", 0, 3), g(9, "Checkmate", "MedPen", 3, 1), g(8, "", "Water", 4, 1)]});
        assert_eq!(haul_lines(&r), "T\tLooted\nH\tToday, Checkmate\t\nI\t-1\t0\t3 x Fuse\tcrate\nI\t-1\t0\tMedPen\tmedical crate\nH\tYesterday\t\nI\t-1\t0\tWater\tfood crate\n");
        let f = |c: &str, n: &str, r| (c.to_owned(), n.to_owned(), r);
        let h = Here { place: "Checkmate".into(), finds: vec![f("Food", "Water", 0), f("Weapons", "Arclight", 1), f("Weapons", "P6-LR", 3)] };
        let t = finds_lines(Some(&h), &["arclight".into()]);
        assert!(t.starts_with("T\tLoot at Checkmate\nH\tOn your shopping list\t\nI\t-1\t2\tArclight\tuncommon\nH\tWeapons\t2\nI\t-1\t0\tP6-LR\tepic\nI\t-1\t0\tArclight\tuncommon\nH\tFood\t1\n"), "{t}");
        assert!(finds_lines(None, &[]).contains("Locate"));
    }

    #[test]
    fn things_and_records_read_plainly() {
        let day = 86_400_000;
        let r = json!({"places": [{"place": "Grim HEX", "at": 9 * day, "items": [{"name": "Medpen", "how": 0, "n": 3, "at": 9 * day}, {"name": "P4-AR", "how": 3, "n": 1, "at": 8 * day}]}]});
        let you = [(true, "Odyssey Undersuit".to_owned(), 1), (false, "MedPen".to_owned(), 2)];
        let g = place_id("Grim HEX");
        assert!(things_lines(&r, &you, "Checkmate", -1, 10 * day).starts_with(&format!("H\tLoot\t\nI\t3\t3\tLooted\t\nI\t4\t3\tLoot here\tCheckmate\nH\tYour things\t\nI\t1\t3\tOn you\t3\nI\t2\t3\tNewest first\t\nI\t{g}\t3\tGrim HEX\t4\nN\t")));
        assert_eq!(things_lines(&r, &you, "", g, 10 * day), "T\tGrim HEX\nH\tStored\t1\nI\t-1\t0\t3 x Medpen\tyesterday\nH\tDropped\t1\nI\t-1\t0\tP4-AR\t2 days ago\n");
        assert_eq!(things_lines(&r, &you, "", ON_YOU, 0), "T\tOn you\nH\tWearing\t\nI\t-1\t0\tOdyssey Undersuit\t\nH\tCarrying\t\nI\t-1\t0\t2 x MedPen\t\n");
        assert!(things_lines(&r, &you, "", NEWEST, 10 * day).starts_with("T\tNewest first\nH\tYesterday\t\nI\t-1\t0\t3 x Medpen\tGrim HEX\nH\t2 days ago"));
        assert!(g > 99 && things_lines(&r, &[], "", 5, 0).starts_with("N\t"));
        let ship = |n: &str, h: f64| json!({"ship": n, "hours": h, "flights": 1, "landings": 2, "dist_m": 12_345_000.0, "jumps": 0, "top_speed": 1100.4, "last": 10 * day, "last_place": "Area18"});
        let t = record_lines(&[ship("Zeus", 9.0), ship("Gladius", 1.25)], "gladius", 10 * day);
        assert!(t.starts_with("T\tService record\nH\tGladius\t1.2 h\nI\t-1\t0\t1 flight\t2 landings\nI\t-1\t0\tFlown\t12 Mm\nI\t-1\t0\tTop speed\t1100 m/s\nI\t-1\t0\tLast flown today\tArea18\nH\tZeus"), "{t}");
    }
}
