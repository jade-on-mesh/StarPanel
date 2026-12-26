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
    #[serde(skip)]
    here: u64,
    #[serde(skip)]
    dirty: bool,
}

/// The book the app and the companion read.
pub static BOOK: Mutex<Option<Arc<Mutex<Book>>>> = Mutex::new(None);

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
        std::fs::read(file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&mut self, dir: &Path) {
        if self.things.len() > MOST {
            let mut ages: Vec<i64> = self.things.values().map(|t| t.at).collect();
            ages.sort_unstable();
            let cut = ages[ages.len() - MOST];
            self.things.retain(|_, t| t.at >= cut);
        }
        if std::fs::write(file(dir), serde_json::to_vec(self).unwrap_or_default()).is_ok() {
            self.dirty = false;
        }
    }

    pub fn note(&mut self, e: &LogEvent) {
        match e {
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
    json!({"ok": true, "places": places.into_iter().map(|(p, (at, items))| {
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
    }
}
