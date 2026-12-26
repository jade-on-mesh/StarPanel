//! What you've stored and where, from Game.log: the game writes a line for each thing you put into
//! an inventory, move between two, take out or drop, and for each shop purchase. It never writes a
//! whole list, so this is what was seen moving, not a full stocktake: something put away before the
//! oldest log on this PC, or by a contract or a friend, isn't here.
//!
//! An inventory is a location's ("204821711757:Location:1123010922") or a container's. A location's
//! number gets its name from the line the game writes when you open it. Kept in inventory.json.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};

use crate::gamedata::GameData;
use crate::gamelog::{self, LogEvent};

/// Newest this many things are kept.
const MOST: usize = 4000;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Thing {
    /// The item's class ("klwe_pistol_energy_01").
    pub class: String,
    /// The location's number, 0 when it's in a container or not known.
    #[serde(default)]
    pub loc: u64,
    /// 0 stored at a location, 1 in a container opened there, 2 bought there, 3 dropped there.
    pub how: u8,
    pub at: i64,
    /// How many, when bought together (0: one).
    #[serde(default)]
    pub n: u32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    /// By the item's own number.
    pub things: HashMap<u64, Thing>,
    /// A location's number -> the game's name for it.
    pub places: BTreeMap<u64, String>,
    logs_read: BTreeSet<String>,
    /// What you took from crates and bodies, oldest first.
    pub looted: Vec<Got>,
    /// The numbers of armour and packs that were on you once: taking your things out isn't looting.
    mine: BTreeSet<u64>,
    /// 0 before loot was kept: the older logs are then read once more.
    version: u32,
    /// What's on you: port -> item class.
    #[serde(skip)]
    on: BTreeMap<String, String>,
    #[serde(skip)]
    opened: HashMap<u64, String>,
    #[serde(skip)]
    here: u64,
    #[serde(skip)]
    dirty: bool,
}

/// The book the app and the companion read.
pub static BOOK: Mutex<Option<Arc<Mutex<Book>>>> = Mutex::new(None);

/// Something taken from a crate or a body.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Got {
    pub class: String,
    pub at: i64,
    /// What it was in, an index in FROM.
    pub from: u8,
    /// The location's number, 0 not known.
    #[serde(default)]
    pub loc: u64,
}
pub const FROM: [&str; 8] = ["crate", "weapons crate", "armour crate", "medical crate", "food crate", "tool crate", "body", "ammo crate"];
const BODY: u8 = 6;
/// The newest this many are kept.
const MOST_GOT: usize = 1500;

/// Armour and clothes with pockets, by their class.
fn has_pockets(class: &str) -> bool {
    let c = class.to_lowercase();
    ["_core_", "_legs_", "_arms_", "backpack", "jacket", "pants", "jumpsuit", "undersuit", "_shirt"].iter().any(|p| c.contains(p))
}
/// What an opened inventory is to loot from: an index in FROM; None for a ship's locker and the like.
fn loot_from(name: &str) -> Option<u8> {
    let n = name.to_lowercase();
    if !n.starts_with("lootable") {
        return has_pockets(&n).then_some(BODY);
    }
    Some([("weapon", 1), ("armo", 2), ("medical", 3), ("food", 4), ("tool", 5), ("ammo", 7)].iter().find(|(w, _)| n.contains(w)).map_or(0, |x| x.1))
}

/// The things on you: (worn, name, how many). What's in your hand for a
/// moment is left out.
pub fn on_you(gd: Option<&GameData>) -> Vec<(bool, String, u32)> {
    let Some(book) = BOOK.lock().expect("inventory").clone() else { return Vec::new() };
    let b = book.lock().expect("inventory");
    let mut by: BTreeMap<(bool, String), u32> = BTreeMap::new();
    for (port, class) in &b.on {
        let p = port.to_lowercase();
        // Gear only: the same list names your eyebrows, your mobiGlas and the parts of your guns.
        let gear = ["armor_", "clothing_", "hat_", "backpack", "helmet", "wep_", "utility_attach", "gadget_attach", "grenade_attach", "pen_attach", "magazine_attach_"].iter().any(|g| p.contains(g));
        if !gear || is_body(class) {
            continue;
        }
        let worn = p.starts_with("armor_") || p.starts_with("clothing_") || p.starts_with("hat_") || p.contains("backpack") || p.contains("helmet");
        *by.entry((!worn, item_name(gd, class))).or_default() += 1;
    }
    by.into_iter().map(|((carried, n), c)| (!carried, n, c)).collect()
}

pub fn file(dir: &Path) -> PathBuf {
    dir.join("inventory.json")
}

/// "204821711757:Location:1123010922" -> 1123010922.
fn loc_of(inv: &str) -> Option<u64> {
    inv.split(":Location:").nth(1)?.parse().ok()
}

/// What you wear on your body from birth isn't luggage.
fn is_body(class: &str) -> bool {
    let c = class.to_lowercase();
    ["head_", "hair_", "eyes_", "body_", "eyelash", "teeth", "beard", "f_", "m_body", "universal_necksock", "eyebrow", "makeup"].iter().any(|p| c.starts_with(p)) || c.is_empty()
}

impl Book {
    pub fn load(dir: &Path) -> Book {
        let mut b: Book = std::fs::read(file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if b.version < 1 {
            b.version = 1;
            b.logs_read.clear();
        }
        b
    }

    pub fn save(&mut self, dir: &Path) {
        if self.things.len() > MOST {
            let mut ages: Vec<i64> = self.things.values().map(|t| t.at).collect();
            ages.sort_unstable();
            let cut = ages[ages.len() - MOST];
            self.things.retain(|_, t| t.at >= cut);
        }
        if self.looted.len() > MOST_GOT {
            self.looted.drain(..self.looted.len() - MOST_GOT);
        }
        while self.mine.len() > MOST {
            self.mine.pop_first();   // the numbers go up: the oldest
        }
        if std::fs::write(file(dir), serde_json::to_vec(self).unwrap_or_default()).is_ok() {
            self.dirty = false;
        }
    }

    /// The container a move takes from (or puts into), when it's one to loot: its index in FROM.
    fn foreign(&self, inv: &str) -> Option<u8> {
        let id: u64 = inv.split_once(":Container:")?.0.parse().ok()?;
        if self.mine.contains(&id) { None } else { loot_from(self.opened.get(&id)?) }
    }

    /// Something taken from a crate or a body, or put back.
    fn loot(&mut self, e: &LogEvent) -> Option<String> {
        let LogEvent::InvMove { utc_ms, kind, from, to, class, .. } = e else { return None };
        if is_body(class) {
            return None;
        }
        // "Store" names the inventory it goes into first.
        let (src, dst) = if kind == "Store" && !to.contains(":Container:") { ("", from.as_str()) } else { (from.as_str(), to.as_str()) };
        match (self.foreign(src), self.foreign(dst)) {
            (Some(f), None) if kind != "Drop" => {
                // The same log read again (this session's, after a restart) adds nothing.
                let seen = self.looted.iter().rev().take_while(|g| g.at >= *utc_ms).any(|g| g.at == *utc_ms && g.class == *class) || self.looted.last().is_some_and(|g| g.at > *utc_ms);
                if seen {
                    return None;
                }
                self.looted.push(Got { class: class.clone(), at: *utc_ms, from: f, loc: self.here });
                self.dirty = true;
                Some(class.clone())
            }
            (None, Some(_)) => {
                // Put back within ten minutes: not looted after all.
                if let Some(i) = self.looted.iter().rposition(|g| g.class == *class && (0..600_000).contains(&(*utc_ms - g.at))) {
                    self.looted.remove(i);
                    self.dirty = true;
                }
                None
            }
            _ => None,
        }
    }

    /// Notes an event; the item's class when it was looted just now.
    pub fn note(&mut self, e: &LogEvent) -> Option<String> {
        let got = self.loot(e);
        self.keep(e);
        got
    }

    fn keep(&mut self, e: &LogEvent) {
        match e {
            LogEvent::InvOpen { name, id, .. } => {
                self.opened.insert(*id, name.clone());
            }
            LogEvent::Attached { class, id, port, .. } => {
                if port == "Body_ItemPort" {
                    self.on.clear();   // a new body: nothing on it yet
                }
                if class.eq_ignore_ascii_case("default") {
                    self.on.remove(port);
                } else {
                    // Moved from one place on you to another: it isn't in both.
                    self.on.insert(port.clone(), class.clone());
                }
                if *id != 0 && has_pockets(class) {
                    self.mine.insert(*id);
                }
            }
            LogEvent::InvHere { loc, .. } => self.here = *loc,
            LogEvent::InvName { name, .. } => {
                if self.here != 0 && !name.is_empty() && self.places.insert(self.here, name.clone()).as_deref() != Some(name) {
                    self.dirty = true;
                }
            }
            LogEvent::InvMove { utc_ms, kind, from, to, class, entity } => {
                if *entity == 0 || is_body(class) {
                    return;
                }
                let valid = |s: &str| !s.is_empty() && s != "INVALID" && !s.contains("ClientOnly");
                let put = |b: &mut Book, inv: &str| {
                    let loc = loc_of(inv);
                    b.things.insert(*entity, Thing { class: class.clone(), loc: loc.unwrap_or(b.here), how: u8::from(loc.is_none()), at: *utc_ms, n: 1 });
                };
                match kind.as_str() {
                    "Store" if valid(to) => put(self, to),
                    "Store" if valid(from) => put(self, from),
                    "Move" if valid(to) => put(self, to),
                    // Taken out to wear, hold or use.
                    "Interaction" => {
                        self.things.remove(entity);
                    }
                    "Drop" => {
                        let here = loc_of(from).unwrap_or(self.here);
                        self.things.insert(*entity, Thing { class: class.clone(), loc: here, how: 3, at: *utc_ms, n: 1 });
                    }
                    _ => return,
                }
                self.dirty = true;
            }
            // Bought: it goes to that place's inventory (or straight on you, when it's then taken out).
            LogEvent::ShopBuy { utc_ms, item, quantity, .. } if self.here != 0 => {
                // No number of its own is given: one that can't be a real item's.
                let fake = u64::MAX - *utc_ms as u64;
                self.things.insert(fake, Thing { class: item.clone(), loc: self.here, how: 2, at: *utc_ms, n: (*quantity).max(1) });
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn read(&mut self, text: &str) {
        self.here = 0;
        self.on.clear();
        self.opened.clear();
        for l in text.lines() {
            // Only the lines that can matter are taken apart: these logs run to millions of lines.
            if l.contains("Inventory") || l.contains("SendStandardItemBuyRequest") || l.contains("SShopBuyRequest") {
                if let Some(e) = gamelog::parse_line(l) {
                    self.note(&e);
                }
            }
        }
    }

    /// The game's older logs, each once. How many were new.
    pub fn read_history(&mut self, dirs: &[PathBuf]) -> usize {
        let mut n = 0;
        for d in dirs {
            let mut logs: Vec<PathBuf> = std::fs::read_dir(d.join("logbackups")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "log")).collect();
            // In the order they were played, so the last move of a thing wins.
            logs.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
            for p in logs {
                let name = p.file_name().and_then(|x| x.to_str()).unwrap_or("").to_owned();
                if name.is_empty() || self.logs_read.contains(&name) {
                    continue;
                }
                if let Ok(b) = std::fs::read(&p) {
                    self.read(&String::from_utf8_lossy(&b));
                    n += 1;
                }
                self.logs_read.insert(name);
            }
        }
        n
    }
}

/// Reads the older logs and this session's, then hands the book over for the live lines.
pub fn start(dir: PathBuf, channels: Vec<PathBuf>) -> Arc<Mutex<Book>> {
    let book = Arc::new(Mutex::new(Book::default()));
    *BOOK.lock().expect("inventory") = Some(Arc::clone(&book));
    let out = Arc::clone(&book);
    std::thread::spawn(move || {
        let mut b = Book::load(&dir);
        let n = b.read_history(&channels);
        for d in &channels {
            if let Ok(t) = std::fs::read(d.join("Game.log")) {
                b.read(&String::from_utf8_lossy(&t));
            }
        }
        b.save(&dir);
        tracing::info!("inventory: {} things seen, {} places ({n} older logs read)", b.things.len(), b.places.len());
        {
            let mut live = out.lock().expect("inventory");
            // What was noted live meanwhile is newer.
            let (things, places, here) = (std::mem::take(&mut live.things), std::mem::take(&mut live.places), live.here);
            b.things.extend(things);
            let last = b.looted.last().map_or(0, |g| g.at);
            b.looted.extend(std::mem::take(&mut live.looted).into_iter().filter(|g| g.at > last));
            b.on.extend(std::mem::take(&mut live.on));
            b.mine.append(&mut live.mine);
            b.opened.extend(std::mem::take(&mut live.opened));
            b.places.extend(places);
            if here != 0 {
                b.here = here;
            }
            *live = b;
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(20));
            let mut g = out.lock().expect("inventory");
            if g.dirty {
                g.save(&dir);
            }
        }
    });
    book
}

/// "klwe_pistol_energy_01" -> the game's name for it, or a tidied class.
pub fn item_name(gd: Option<&GameData>, class: &str) -> String {
    if let Some(n) = gd.and_then(|g| g.names.get(&class.to_lowercase())).filter(|n| !n.trim().is_empty() && !n.contains("PLACEHOLDER")) {
        return n.trim().to_owned();
    }
    gamelog::tidy_name(class)
}

/// "cluster_ht_a_habitation_l_009_remote (New Haven)" -> "New Haven"; "Nyx_Levski" -> "Levski".
pub fn place_name(gd: Option<&GameData>, raw: &str) -> String {
    if let (Some(a), true) = (raw.rfind('('), raw.ends_with(')')) {
        return raw[a + 1..raw.len() - 1].trim().to_owned();
    }
    let rec = format!("starmapobject.{}", raw.to_lowercase());
    if let Some((_, label)) = gd.and_then(|g| g.places.values().find(|(n, _)| n.to_lowercase() == rec)) {
        return label.clone();
    }
    raw.split_once('_').map_or(raw, |x| x.1).replace('_', " ")
}

/// For the app: everything, newest first, grouped by place.
pub fn report(gd: Option<&GameData>) -> J {
    let Some(book) = BOOK.lock().expect("inventory").clone() else { return json!({"ok": true, "places": [], "off": true}) };
    let b = book.lock().expect("inventory");
    let mut names: HashMap<u64, String> = HashMap::new();
    let mut by: HashMap<String, (i64, BTreeMap<(String, u8), (u32, i64)>)> = HashMap::new();
    for t in b.things.values() {
        let place = names.entry(t.loc).or_insert_with(|| b.places.get(&t.loc).map_or_else(String::new, |r| place_name(gd, r))).clone();
        let e = by.entry(place).or_default();
        e.0 = e.0.max(t.at);
        let i = e.1.entry((item_name(gd, &t.class), t.how)).or_default();
        i.0 += t.n.max(1);
        i.1 = i.1.max(t.at);
    }
    let mut places: Vec<(String, (i64, BTreeMap<(String, u8), (u32, i64)>))> = by.into_iter().collect();
    places.sort_by_key(|p| (p.0.is_empty(), std::cmp::Reverse(p.1.0)));
    // The haul, newest first: the same thing from the same kind of crate at a place that day is one row.
    let day = |ms: i64| {
        use chrono::TimeZone;
        chrono::Local.timestamp_millis_opt(ms).single().map_or(0, |t| i64::from(chrono::Datelike::num_days_from_ce(&t)))
    };
    let mut haul: Vec<(i64, String, String, u8, u32, i64)> = Vec::new();
    for g in b.looted.iter().rev() {
        let (d, n) = (day(g.at), item_name(gd, &g.class));
        let place = b.places.get(&g.loc).map_or_else(String::new, |r| place_name(gd, r));
        match haul.iter_mut().rev().take_while(|h| h.0 == d).find(|h| h.1 == place && h.2 == n && h.3 == g.from) {
            Some(h) => h.4 += 1,
            None => haul.push((d, place, n, g.from, 1, g.at)),
        }
    }
    json!({"ok": true, "loot": haul.into_iter().map(|(d, p, n, f, c, at)| json!({"day": d, "place": p, "name": n, "from": f, "n": c, "at": at})).collect::<Vec<_>>(), "today": day(crate::timers::now_ms()), "places": places.into_iter().map(|(p, (at, items))| {
        let mut v: Vec<_> = items.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1.1));
        json!({"place": p, "at": at, "items": v.into_iter().map(|((n, how), (c, at))| json!({"name": n, "how": how, "n": c, "at": at})).collect::<Vec<_>>()})
    }).collect::<Vec<_>>()})
}

/// "Where did I leave my Arclight?", "where's my helmet": the thing asked about.
pub fn ask(text: &str) -> Option<String> {
    let t: String = text.to_lowercase().replace('’', "'").chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '\'' { c } else { ' ' }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    for p in ["where did i leave my ", "where did i leave the ", "where did i put my ", "where did i put the ", "where did i store my ", "where did i store the ", "where have i got my ", "where are my ", "where is my ", "where's my "] {
        if let Some(i) = t.find(p) {
            let what = t[i + p.len()..].trim_end_matches(" again").trim_end_matches(" stored").trim();
            // Your ship, your friends and your contract aren't in a locker.
            if what.is_empty() || ["ship", "party", "destination", "contract", "mission", "wing", "friends", "landing pad", "hangar", "target"].iter().any(|w| what.split_whitespace().any(|x| x == *w || x == format!("{w}s"))) {
                return None;
            }
            return Some(what.to_owned());
        }
    }
    None
}

/// The answer: where the newest things whose names have all those words were last seen.
pub fn answer(gd: Option<&GameData>, what: &str, now_ms: i64) -> String {
    let Some(book) = BOOK.lock().expect("inventory").clone() else {
        return "I need the combat log from Game.log switched on to keep track of your things.".into();
    };
    let b = book.lock().expect("inventory");
    let one = |w: &str| w.trim_end_matches("'s").trim_end_matches('s').to_owned();
    let words: Vec<String> = what.split_whitespace().map(one).filter(|w| w.len() > 1).collect();
    let mut hits: Vec<(&Thing, String)> = b
        .things
        .values()
        .map(|t| (t, item_name(gd, &t.class)))
        .filter(|(_, n)| {
            let n = n.to_lowercase();
            !words.is_empty() && words.iter().all(|w| n.contains(w.as_str()))
        })
        .collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.0.at));
    let Some((t, name)) = hits.first() else {
        return format!("I haven't seen you put away anything called {what}.");
    };
    let place = b.places.get(&t.loc).map_or_else(|| "a place I don't have a name for".to_owned(), |r| place_name(gd, r));
    let days = (now_ms - t.at) / 86_400_000;
    let when = match days {
        0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        d => format!("{d} days ago"),
    };
    let mut say = match t.how {
        0 => format!("Your {name} went into storage at {place}, {when}."),
        1 => format!("You put your {name} in a container, at {place}, {when}."),
        2 => format!("You bought the {name} at {place}, {when}. I haven't seen it move since."),
        _ => format!("You dropped the {name} at {place}, {when}. It may not still be there."),
    };
    let other = hits.iter().skip(1).filter_map(|(x, _)| b.places.get(&x.loc)).map(|r| place_name(gd, r)).find(|p| *p != place);
    if let Some(o) = other {
        say += &format!(" There's one at {o} too.");
    }
    say
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: &str = "<2026-12-24T02:30:00.000Z> [Notice] <Update Inventory Location> Player [Jade] is changing location. Landing [0] -> [1123010922]. Location [0] -> [1123010922]. Pending [0] [Team_CoreGameplayFeatures][Inventory]";
    const NAME: &str = "<2026-12-24T02:30:01.000Z> [Notice] <RequestLocationInventory> Player[Jade] requested inventory for Location[cluster_ht_a_habitation_l_009 (New Haven)] [Team_CoreGameplayFeatures][Inventory]";
    const STORE: &str = "<2026-12-24T02:30:45.000Z> [Notice] <Add Inventory Management Move> New Request[8] Player[Jade] Type[Store] SourceInventory[204821711757:Location:1123010922] TargetInventory[INVALID] ItemClass[klwe_pistol_energy_01] StoredEntity[klwe_pistol_energy_01_990988094765] LocallyDetached[Yes] LocalAttached[NULL, ] PendingMoves[2,  7] Caller[X] [Team_CoreGameplayFeatures][Inventory]";
    const MOVE: &str = "<2026-12-25T02:30:45.000Z> [Notice] <Add Inventory Management Move> New Request[9] Player[Jade] Type[Move] SourceInventory[204821711757:Location:1123010922] TargetInventory[899838715041:Container:0] ItemClass[klwe_pistol_energy_01] StoredEntity[klwe_pistol_energy_01_990988094765] LocallyDetached[No] LocalAttached[NULL, ] PendingMoves[1, ] Caller[X] [Team_CoreGameplayFeatures][Inventory]";
    const TAKE: &str = "<2026-12-25T03:30:45.000Z> [Notice] <Add Inventory Management Move> New Request[10] Player[Jade] Type[Interaction] SourceInventory[899838715041:Container:0] TargetInventory[INVALID] ItemClass[klwe_pistol_energy_01] StoredEntity[klwe_pistol_energy_01_990988094765] LocallyDetached[No] LocalAttached[NULL, ] PendingMoves[1, ] Caller[X] [Team_CoreGameplayFeatures][Inventory]";

    #[test]
    fn a_pistol_is_put_away_moved_and_taken() {
        let mut b = Book::default();
        b.read(&[HERE, NAME, STORE].join("\n"));
        let t = b.things.get(&990988094765).unwrap();
        assert_eq!((t.loc, t.how, t.class.as_str()), (1123010922, 0, "klwe_pistol_energy_01"));
        assert_eq!(place_name(None, &b.places[&1123010922]), "New Haven");
        b.read(&[HERE, MOVE].join("\n"));
        assert_eq!(b.things[&990988094765].how, 1);
        b.read(TAKE);
        assert!(b.things.is_empty());
    }

    #[test]
    fn taken_from_a_crate_and_a_body_but_not_from_your_own_pack() {
        let on = |id: u64, class: &str, port: &str| format!("<2026-12-26T09:13:58.860Z> [Notice] <AttachmentReceived> Player[Jade] Attachment[{class}_{id}, {class}, {id}] Status[persistent] Port[{port}] Elapsed[0.000025] [Team_CoreGameplayFeatures][Inventory]");
        let open = |id: u64, class: &str| format!("<2026-12-26T11:33:53.040Z> [Notice] <Inventory Token Flow> Requesting access token for User[Jade, 204821711757] on Inventory[{class}_{id}, {id}] [Team_CoreGameplayFeatures][Inventory]");
        let mv = |s: u32, kind: &str, from: &str, to: &str, class: &str| format!("<2026-12-26T11:38:{s:02}.674Z> [Notice] <Add Inventory Management Move> New Request[78] Player[Jade] Type[{kind}] SourceInventory[{from}] TargetInventory[{to}] ItemClass[{class}] StoredEntity[NULL] LocallyDetached[No] LocalAttached[NULL, ] PendingMoves[1, ] Caller[X] [Team_CoreGameplayFeatures][Inventory]");
        let (pack, crate_, corpse) = ("12:Container:0", "30:Container:0", "40:Container:0");
        let log = [
            on(12, "grin_utility_medium_backpack_02_02_10", "backpack"),
            open(30, "Lootable_Container_Small_Medical_Cabinet_01"),
            open(12, "grin_utility_medium_backpack_02_02_10"),
            open(40, "thp_light_core_01_01_12"),
            mv(10, "Stack", crate_, pack, "Fuse_subItem_standard"),
            mv(11, "Move", crate_, pack, "crlf_consumable_healing_01"),
            mv(12, "Interaction", corpse, "INVALID", "ksar_smg_energy_01_mag"),
            mv(13, "Interaction", pack, "INVALID", "Drink_bottle_smoothie_02_a"),   // yours
            mv(14, "Move", crate_, crate_, "crlf_medgun_vial_01"),                   // tidied up in it
            mv(15, "Store", crate_, "INVALID", "crlf_consumable_healing_01"),        // put back
        ]
        .join("\n");
        let mut b = Book::default();
        b.read(&log);
        let got = |b: &Book| b.looted.iter().map(|g| (g.class.clone(), FROM[g.from as usize])).collect::<Vec<_>>();
        let want = vec![("Fuse_subItem_standard".to_owned(), "medical crate"), ("ksar_smg_energy_01_mag".to_owned(), "body")];
        assert_eq!(got(&b), want);
        assert_eq!(b.on.get("backpack").map(String::as_str), Some("grin_utility_medium_backpack_02_02_10"));
        assert_eq!(loot_from("PersonalStorage_ANVL_C8R_5"), None);
    }

    #[test]
    fn asked_about() {
        assert_eq!(ask("Where did I leave my Arclight pistol?").as_deref(), Some("arclight pistol"));
        assert_eq!(ask("where's my helmet").as_deref(), Some("helmet"));
        assert_eq!(ask("where is my ship"), None);
        assert_eq!(ask("where are we"), None);
        assert_eq!(place_name(None, "Nyx_Levski"), "Levski");
    }

    /// Development: your own logs. GAME=channel folder, [ASK=thing]
    #[test]
    #[ignore]
    fn real_logs() {
        let d = std::path::PathBuf::from(std::env::var("GAME").unwrap());
        let mut b = Book::default();
        let n = b.read_history(&[d.clone()]);
        b.read(&String::from_utf8_lossy(&std::fs::read(d.join("Game.log")).unwrap()));
        println!("{n} logs, {} things, {} places", b.things.len(), b.places.len());
        let mut how = [0; 4];
        let mut at: BTreeMap<String, usize> = BTreeMap::new();
        for t in b.things.values() {
            how[t.how as usize] += 1;
            *at.entry(b.places.get(&t.loc).map_or("?".into(), |p| place_name(None, p))).or_default() += 1;
        }
        println!("{how:?} {at:?}");
        for g in &b.looted {
            println!("{} {} from {} at {}", g.at, item_name(None, &g.class), FROM[g.from as usize], b.places.get(&g.loc).map_or("?".into(), |p| place_name(None, p)));
        }
        println!("{} looted; on you: {:?}", b.looted.len(), b.on);
    }
}
