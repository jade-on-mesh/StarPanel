//! Career logbook: the places you've been (visits counted per year), year totals from the flight
//! recordings, the instructor and the sessions, and achievements the data supports. All of it
//! stays in career.json and the other files on this PC.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{Datelike, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

/// How long you stay somewhere before it counts as a visit.
const SETTLE: Duration = Duration::from_secs(20);
/// A moon is within this distance of a planet at least twice its size (StarMap doesn't say which
/// planet a moon belongs to). 300,000 km keeps Pyro IV a planet and every Stanton and Pyro V moon
/// with its planet.
const MOON_WITHIN_M: f64 = 3.0e8;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PlaceRec {
    pub name: String,
    pub system: String,
    /// Visits by year.
    pub visits: BTreeMap<i32, u32>,
    pub first_ms: i64,
    pub last_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Book {
    pub places: Vec<PlaceRec>,
    /// Filled once from the nav track and the flight recordings already on this PC.
    #[serde(default)]
    pub seeded: bool,
}

impl Book {
    fn add(&mut self, name: &str, system: &str, ms: i64) {
        let year = year_of(ms);
        let key = name.to_lowercase();
        let p = match self.places.iter_mut().position(|p| p.name.to_lowercase() == key) {
            Some(i) => &mut self.places[i],
            None => {
                self.places.push(PlaceRec { name: name.to_owned(), system: system.to_owned(), first_ms: ms, last_ms: ms, ..Default::default() });
                self.places.last_mut().expect("just pushed")
            }
        };
        if p.system.is_empty() {
            p.system = system.to_owned();
        }
        *p.visits.entry(year).or_default() += 1;
        p.first_ms = p.first_ms.min(ms);
        p.last_ms = p.last_ms.max(ms);
    }
}

pub fn year_of(ms: i64) -> i32 {
    chrono::Local.timestamp_millis_opt(ms).single().map_or(1970, |d| d.year())
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn file_in(data_dir: &Path) -> PathBuf {
    data_dir.join("career.json")
}

pub fn load(data_dir: &Path) -> Book {
    std::fs::read(file_in(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(data_dir: &Path, b: &Book) {
    if let Ok(t) = serde_json::to_string_pretty(b) {
        let _ = std::fs::write(file_in(data_dir), t);
    }
}

/// The places already on this PC: bodies in the nav track (once a day each) and where flights
/// started and ended.
fn seed(data_dir: &Path, b: &mut Book) {
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    if let Ok(rd) = std::fs::read_dir(data_dir.join("nav")) {
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("track-"))).collect();
        files.sort();
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            for line in text.lines().skip(1) {
                let c: Vec<&str> = line.split(',').collect();
                if c.len() < 3 || c[2].trim().is_empty() {
                    continue;
                }
                let Ok(t) = chrono::DateTime::parse_from_rfc3339(c[0]) else { continue };
                let day = c[0].get(..10).unwrap_or("").to_owned();
                if seen.insert((day, c[2].to_lowercase())) {
                    b.add(c[2].trim(), c[1].trim(), t.timestamp_millis());
                }
            }
        }
    }
    for f in flights(&crate::recorder::default_dir()) {
        for p in [&f.start_place, &f.end_place] {
            let day = chrono::Utc.timestamp_millis_opt(f.start_ms).single().map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
            if !p.is_empty() && seen.insert((day, p.to_lowercase())) {
                b.add(p, "", f.start_ms);
            }
        }
    }
    b.seeded = true;
}

pub struct Career {
    dir: PathBuf,
    book: Book,
    cur: String,
    since: Option<Instant>,
    counted: String,
}

impl Career {
    pub fn new(data_dir: &Path) -> Career {
        let mut book = load(data_dir);
        if !book.seeded {
            seed(data_dir, &mut book);
            save(data_dir, &book);
        }
        Career { dir: data_dir.to_owned(), book, cur: String::new(), since: None, counted: String::new() }
    }

    /// Counts a visit once you've stayed somewhere for a little while.
    pub fn note(&mut self, s: &Snapshot, now: Instant) {
        let text = |f| match s.get(f) {
            Value::Str(v) => v.trim().to_owned(),
            _ => String::new(),
        };
        let place = Some(text(id::LOC_PLACE)).filter(|p| !p.is_empty()).unwrap_or_else(|| text(id::LOC_BODY));
        if place.is_empty() {
            return;
        }
        if place != self.cur {
            self.cur = place;
            self.since = Some(now);
            return;
        }
        if self.counted != self.cur && self.since.is_some_and(|t| now.duration_since(t) >= SETTLE) {
            self.counted = self.cur.clone();
            let system = text(id::LOC_SYSTEM);
            self.book.add(&self.cur, &system, now_ms());
            save(&self.dir, &self.book);
        }
    }
}

/// What a flight recording's summary says.
#[derive(Clone, Debug, Default)]
pub struct Flight {
    pub ship: String,
    pub start_ms: i64,
    pub dur_s: f64,
    pub qt_jumps: u64,
    pub qt_dist_m: f64,
    pub dist_m: f64,
    pub landings: u64,
    pub kills: i64,
    pub deaths: i64,
    pub combat_s: f64,
    pub top_speed: f64,
    pub start_place: String,
    pub end_place: String,
}

pub fn flights(dir: &Path) -> Vec<Flight> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice::<J>(&std::fs::read(e.path()).ok()?).ok())
        .map(|j| {
            let n = |k: &str| j[k].as_f64().unwrap_or(0.0);
            let s = |k: &str| j[k].as_str().unwrap_or("").to_owned();
            Flight {
                ship: s("ship"),
                start_ms: j["start_utc_ms"].as_i64().unwrap_or(0),
                dur_s: n("dur_s"),
                qt_jumps: j["qt_jumps"].as_u64().unwrap_or(0),
                qt_dist_m: n("qt_dist_m"),
                dist_m: n("dist_m"),
                landings: j["landings"].as_u64().unwrap_or(0),
                kills: j["kills"].as_i64().unwrap_or(0),
                deaths: j["deaths"].as_i64().unwrap_or(0),
                combat_s: n("combat_s"),
                top_speed: n("top_speed"),
                start_place: s("start_place"),
                end_place: s("end_place"),
            }
        })
        .collect()
}

/// Moons by planet, worked out from size and distance (see MOON_WITHIN_M).
pub fn moons(bodies: &[crate::navcore::Body]) -> BTreeMap<String, Vec<String>> {
    let planets: Vec<&crate::navcore::Body> = bodies.iter().filter(|b| b.kind.eq_ignore_ascii_case("planet") && b.radius_m > 0.0).collect();
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for m in &planets {
        let parent = planets
            .iter()
            .filter(|p| p.system == m.system && p.radius_m >= 2.0 * m.radius_m && p.name != m.name)
            .map(|p| (crate::navcore::dist(p.pos, m.pos), p))
            .filter(|(d, _)| *d < MOON_WITHIN_M)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, p)) = parent {
            out.entry(p.name.clone()).or_default().push(m.name.clone());
        }
    }
    for v in out.values_mut() {
        v.sort();
    }
    out
}

/// StarMap's "Pyro5" or "Nyx2" as people write it: "Pyro V", "Nyx II".
pub fn pretty(name: &str) -> String {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (stem, num) = name.split_at(name.len() - digits);
    match (num.parse::<usize>(), !stem.is_empty() && stem.chars().all(char::is_alphabetic)) {
        (Ok(n @ 1..=12), true) => {
            const R: [&str; 12] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"];
            format!("{stem} {}", R[n - 1])
        }
        _ => name.to_owned(),
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// Each ship's service record, all time, the most flown first.
pub fn ships(fl: &[Flight]) -> Vec<J> {
    #[derive(Default)]
    struct Rec {
        flights: u32,
        secs: f64,
        dist_m: f64,
        jumps: u64,
        qt_m: f64,
        landings: u64,
        kills: i64,
        deaths: i64,
        combat_s: f64,
        top: f64,
        first: i64,
        last: i64,
        last_place: String,
        places: HashMap<String, u32>,
    }
    let mut by: BTreeMap<&str, Rec> = BTreeMap::new();
    for f in fl.iter().filter(|f| !f.ship.is_empty()) {
        let r = by.entry(f.ship.as_str()).or_default();
        r.flights += 1;
        r.secs += f.dur_s;
        r.dist_m += f.dist_m;
        r.jumps += f.qt_jumps;
        r.qt_m += f.qt_dist_m;
        r.landings += f.landings;
        r.kills += f.kills.max(0);
        r.deaths += f.deaths.max(0);
        r.combat_s += f.combat_s;
        r.top = r.top.max(f.top_speed);
        if r.first == 0 || f.start_ms < r.first {
            r.first = f.start_ms;
        }
        if f.start_ms >= r.last {
            r.last = f.start_ms;
            r.last_place = f.end_place.clone();
        }
        for p in [&f.start_place, &f.end_place] {
            if !p.is_empty() {
                *r.places.entry(p.clone()).or_default() += 1;
            }
        }
    }
    let mut v: Vec<(&str, Rec)> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.secs.total_cmp(&a.1.secs));
    v.into_iter()
        .map(|(ship, r)| {
            let home = r.places.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0))).map(|(p, _)| p.clone()).unwrap_or_default();
            json!({"ship": ship, "flights": r.flights, "hours": r.secs / 3600.0, "dist_m": r.dist_m, "jumps": r.jumps, "qt_m": r.qt_m, "landings": r.landings, "kills": r.kills, "deaths": r.deaths,
                   "combat_min": r.combat_s / 60.0, "top_speed": r.top, "first": r.first, "last": r.last, "last_place": r.last_place, "home": home})
        })
        .collect()
}

/// The year's figures, the places on the map and the achievements, for the app.
pub fn report(data_dir: &Path, year: i32) -> J {
    let book = load(data_dir);
    let fl = flights(&crate::recorder::default_dir());
    let ins = crate::instructor::load(data_dir);
    let sessions = crate::sessions::load(&crate::sessions::file_in(data_dir));
    let in_year = |ms: i64| year_of(ms) == year;

    let yf: Vec<&Flight> = fl.iter().filter(|f| in_year(f.start_ms)).collect();
    let sum = |v: &[&Flight], f: fn(&Flight) -> f64| v.iter().map(|x| f(x)).sum::<f64>();
    let mut ship_secs: HashMap<&str, f64> = HashMap::new();
    for f in &yf {
        *ship_secs.entry(f.ship.as_str()).or_default() += f.dur_s;
    }
    let top_ship = ship_secs.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|(s, t)| json!({"ship": s, "hours": t / 3600.0}));
    let graded = |d: &crate::instructor::Drill| d.year_count(year);
    let landing_scores: Vec<u32> = ins.landing.recent.iter().filter(|a| in_year(a.at as i64 * 1000)).map(|a| a.score).collect();
    let year_places: Vec<&PlaceRec> = book.places.iter().filter(|p| p.visits.get(&year).is_some_and(|n| *n > 0)).collect();
    let fav_place = year_places.iter().max_by_key(|p| p.visits[&year]).map(|p| json!({"name": p.name, "visits": p.visits[&year]}));
    let earned: i64 = sessions.iter().filter(|s| in_year(s.start * 1000)).map(|s| s.earned).sum();

    // Places on the map: each body (or station) with the visits to it and to places on it.
    let data = crate::starmap::DATA.lock().expect("starmap");
    let bodies = data.bodies();
    let body_of = |name: &str| -> Option<&crate::navcore::Body> {
        let n = norm(name);
        if let Some(b) = bodies.iter().find(|b| norm(&b.name) == n) {
            return Some(b);
        }
        let p = data.pois.iter().find(|p| norm(&p.name) == n)?;
        let pn = norm(&p.planet);
        let b = bodies.iter().find(|b| norm(&b.name) == pn)?;
        // A belt segment StarMap puts at a body (Levski's, at Delamar) shows as that body.
        if b.kind.to_lowercase().contains("belt") {
            if let Some(o) = bodies.iter().find(|o| !o.kind.to_lowercase().contains("belt") && o.system == b.system && crate::navcore::dist(o.pos, b.pos) < 1.0e6) {
                return Some(o);
            }
        }
        Some(b)
    };
    let mut at_body: BTreeMap<String, (u32, Vec<String>)> = BTreeMap::new();
    let mut unplaced = Vec::new();
    for p in &year_places {
        match body_of(&p.name) {
            Some(b) => {
                let e = at_body.entry(b.name.clone()).or_default();
                e.0 += p.visits[&year];
                e.1.push(p.name.clone());
            }
            None => unplaced.push(p.name.clone()),
        }
    }
    let systems: BTreeSet<String> = at_body.keys().filter_map(|n| bodies.iter().find(|b| &b.name == n)).map(|b| b.system.clone()).collect();
    let map: Vec<J> = systems
        .iter()
        .map(|sys| {
            let list: Vec<J> = bodies
                .iter()
                .filter(|b| &b.system == sys && matches!(b.kind.to_lowercase().as_str(), "planet" | "star" | "naval station" | "jumppoint" | "lagrange point") || at_body.contains_key(&b.name) && &b.system == sys)
                .map(|b| {
                    let v = at_body.get(&b.name);
                    json!({"name": pretty(&b.name), "kind": b.kind, "x": b.pos[0], "y": b.pos[1], "visits": v.map_or(0, |v| v.0), "places": v.map(|v| v.1.clone()).unwrap_or_default()})
                })
                .collect();
            json!({"system": sys, "bodies": list})
        })
        .collect();

    // Achievements, all time.
    let mut ach = Vec::new();
    let mut push = |key: &str, done: bool, have: f64, need: f64, extra: Option<String>| {
        ach.push(json!({"key": key, "done": done, "have": have, "need": need, "extra": extra}));
    };
    let all_jumps: u64 = fl.iter().map(|f| f.qt_jumps).sum();
    let all_hours: f64 = fl.iter().map(|f| f.dur_s).sum::<f64>() / 3600.0;
    let all_km: f64 = fl.iter().map(|f| f.dist_m).sum::<f64>() / 1000.0;
    let best_landing = ins.landing.best.unwrap_or(0);
    push("first_a", best_landing >= 90, f64::from(best_landing), 90.0, None);
    push("perfect", best_landing >= 100, f64::from(best_landing), 100.0, None);
    push("jumps100", all_jumps >= 100, all_jumps as f64, 100.0, None);
    push("hours100", all_hours >= 100.0, all_hours, 100.0, None);
    push("km10k", all_km >= 10_000.0, all_km, 10_000.0, None);
    let visited: BTreeSet<String> = book.places.iter().map(|p| norm(&p.name)).collect();
    let moon_best = moons(&bodies)
        .into_iter()
        .map(|(planet, ms)| {
            let n = ms.iter().filter(|m| visited.contains(&norm(m))).count();
            (n as f64 / ms.len() as f64, n, ms.len(), planet)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    match moon_best {
        Some((_, n, total, planet)) => push("moons", n == total, n as f64, total as f64, Some(pretty(&planet))),
        None => push("moons", false, 0.0, 1.0, None),
    }
    let all_systems: BTreeSet<String> = book.places.iter().filter_map(|p| body_of(&p.name).map(|b| b.system.clone()).or_else(|| (!p.system.is_empty()).then(|| p.system.clone()))).collect();
    push("systems3", all_systems.len() >= 3, all_systems.len() as f64, 3.0, None);
    let survived = fl.iter().any(|f| f.combat_s > 0.0 && f.deaths == 0 && f.landings > 0);
    push("survived", survived, if survived { 1.0 } else { 0.0 }, 1.0, None);
    let best_session = sessions.iter().map(|s| s.earned).max().unwrap_or(0);
    push("million", best_session >= 1_000_000, best_session as f64, 1_000_000.0, None);

    let mut years: BTreeSet<i32> = fl.iter().map(|f| year_of(f.start_ms)).collect();
    years.extend(book.places.iter().flat_map(|p| p.visits.keys().copied()));
    years.extend(sessions.iter().map(|s| year_of(s.start * 1000)));
    years.insert(year_of(now_ms()));

    json!({
        "ok": true,
        "year": year,
        "years": years.into_iter().rev().collect::<Vec<_>>(),
        "hours": sum(&yf, |f| f.dur_s) / 3600.0,
        "flights": yf.len(),
        "jumps": yf.iter().map(|f| f.qt_jumps).sum::<u64>(),
        "qt_dist_m": sum(&yf, |f| f.qt_dist_m),
        "dist_m": sum(&yf, |f| f.dist_m),
        "landings": yf.iter().map(|f| f.landings).sum::<u64>(),
        "kills": yf.iter().map(|f| f.kills).sum::<i64>(),
        "top_speed": yf.iter().map(|f| f.top_speed).fold(0.0, f64::max),
        "places": year_places.len(),
        "graded": graded(&ins.landing) + graded(&ins.quantum) + graded(&ins.evasion),
        "landings_graded": graded(&ins.landing),
        "best_landing": landing_scores.iter().max(),
        "earned": earned,
        "top_ship": top_ship,
        "fav_place": fav_place,
        "map": map,
        "unplaced": unplaced,
        "achievements": ach,
        "ships": ships(&fl),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navcore::Body;

    fn body(name: &str, sys: &str, r: f64, x: f64) -> Body {
        Body { name: name.into(), system: sys.into(), kind: "Planet".into(), pos: [x, 0.0, 0.0], rot_hours: 0.0, rot_adj: 0.0, radius_m: r, om_radius_m: 0.0, grid_radius_m: 0.0 }
    }

    #[test]
    fn moons_go_with_their_planet() {
        let b = vec![
            body("Crusader", "Stanton", 7.45e6, 0.0),
            body("Daymar", "Stanton", 2.95e5, 6.3e7),
            body("Yela", "Stanton", 3.13e5, -7.9e7),
            body("Pyro5", "Pyro", 7.8e6, 1e12),
            body("Pyro4", "Pyro", 3.2e5, 1e12 + 3.76e8),
        ];
        let m = moons(&b);
        assert_eq!(m["Crusader"], vec!["Daymar".to_string(), "Yela".to_string()]);
        assert!(!m.contains_key("Pyro5"));
    }

    #[test]
    fn each_ship_has_its_record() {
        let f = |ship: &str, s: f64, at: i64, end: &str| Flight { ship: ship.into(), dur_s: s, start_ms: at, end_place: end.into(), landings: 1, top_speed: s, ..Default::default() };
        let v = ships(&[f("Zeus", 100.0, 5, "Levski"), f("Nomad", 500.0, 9, "Grim HEX"), f("Zeus", 200.0, 7, "Levski"), f("", 1.0, 1, "")]);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0]["ship"], "Nomad");
        assert_eq!((v[1]["flights"].as_u64(), v[1]["last"].as_i64(), v[1]["home"].as_str(), v[1]["top_speed"].as_f64()), (Some(2), Some(7), Some("Levski"), Some(200.0)));
    }

    #[test]
    fn names_people_use() {
        assert_eq!(pretty("Pyro5"), "Pyro V");
        assert_eq!(pretty("Nyx I"), "Nyx I");
        assert_eq!(pretty("ARC-L1"), "ARC-L1");
        assert_eq!(pretty("Microtech"), "Microtech");
    }

    #[test]
    fn visits_count_by_year() {
        let mut b = Book::default();
        let ms = chrono::Local.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap().timestamp_millis();
        b.add("Levski", "Nyx", ms);
        b.add("levski", "", ms + 1000);
        b.add("Levski", "Nyx", chrono::Local.with_ymd_and_hms(2027, 1, 2, 12, 0, 0).unwrap().timestamp_millis());
        assert_eq!(b.places.len(), 1);
        assert_eq!(b.places[0].visits[&2026], 2);
        assert_eq!(b.places[0].visits[&2027], 1);
    }

    /// Prints the report for the data folder in $SSDATA (with its StarMap copy).
    #[test]
    #[ignore]
    fn real_report() {
        let Ok(dir) = std::env::var("SSDATA") else { return };
        std::env::set_var("STARSCREEN_DATA_DIR", &dir);
        let rd = |f: &str| serde_json::from_slice::<J>(&std::fs::read(Path::new(&dir).join("starmap").join(f)).unwrap()).unwrap();
        {
            let mut d = crate::starmap::DATA.lock().unwrap();
            d.containers = crate::starmap::parse_containers(&rd("containers.json"));
            d.pois = crate::starmap::parse_pois(&rd("pois.json"));
            d.index();
        }
        let _ = Career::new(Path::new(&dir));
        let r = report(Path::new(&dir), 2026);
        let mut r2 = r.clone();
        for m in r2["map"].as_array_mut().unwrap() {
            let b = m["bodies"].as_array_mut().unwrap();
            b.retain(|x| x["visits"].as_u64().unwrap_or(0) > 0);
        }
        println!("{}", serde_json::to_string_pretty(&r2).unwrap());
        if let Ok(out) = std::env::var("CAREER_OUT") {
            std::fs::write(out, r.to_string()).unwrap();
        }
    }
}
