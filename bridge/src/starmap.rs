//! StarMap (starmap.space, by Graupunkt and its community): the bodies of each system and the
//! known places on and around them, for StarScreen's own navigation.
//!
//! StarMap's API is free and needs no key; please be gentle with it (docs: starmap.space/api/docs.php).
//! So the bridge asks for all bodies and all places at most once a day, with its own User-Agent,
//! keeps them on this PC and works from that copy. Screenshots are fetched one at a time, only for
//! the place you're going to, and credited to whoever uploaded them (see placepics.rs).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use serde_json::Value as J;

use crate::navcore::{self, Body};

pub const API: &str = "https://starmap.space/api/v4";
const REFRESH: Duration = Duration::from_secs(24 * 3600);

pub fn user_agent() -> String {
    format!("StarScreen/{} (+https://github.com/jade-on-mesh/StarScreen)", env!("CARGO_PKG_VERSION"))
}

/// A body with what StarMap knows about its conditions.
#[derive(Debug, Clone)]
pub struct Container {
    pub id: i64,
    /// The game's own code for it, lowercase: "stanton4" (microTech), "pyro5c" (Adir).
    pub code: String,
    pub body: Body,
    pub temp_min: Option<f64>,
    pub temp_max: Option<f64>,
    pub breathable: Option<bool>,
    #[allow(dead_code)]
    pub atmo_height_m: Option<f64>,
    pub qt_min_alt_m: Option<f64>,
    pub gravity_g: Option<f64>,
}

/// A known place.
#[derive(Debug, Clone, Default)]
pub struct Poi {
    pub id: i64,
    pub system: String,
    pub planet: String,
    pub name: String,
    pub kind: String,
    pub subtype: String,
    pub lat: f64,
    pub lon: f64,
    pub height_m: f64,
    /// In the body's turning frame, km.
    pub local_km: [f64; 3],
    /// Has its own quantum beacon (1), hasn't (0), unknown (−1).
    pub qt_marker: i8,
    pub quantum_target: bool,
    #[allow(dead_code)]
    pub next_poi: String,
    pub next_qt: String,
    pub comment: String,
    pub faction: String,
    pub entries: String,
    pub foot: Option<bool>,
    pub vehicle: Option<bool>,
    pub ship: Option<bool>,
    pub pads: String,
    pub medbay: String,
    pub terminals: String,
    pub services: String,
    pub defenses: String,
    pub armistice: bool,
    pub no_fly: bool,
    pub trespass: bool,
    pub temp_min: Option<f64>,
    pub temp_max: Option<f64>,
    pub gravity_g: Option<f64>,
    pub minerals: String,
    pub harvestables: String,
    pub animals: String,
    pub loot: String,
    pub missions: String,
}

/// Picker categories (the panel's tabs).
/// The last four are services (services.rs).
pub const CATEGORIES: [&str; 12] = ["Near you", "Mission", "Outposts", "Caves", "Wrecks", "Other", "Favourites", "Bodies", "Buy and sell", "Refineries", "Medical", "Refuel"];

impl Poi {
    /// 2 outposts and settlements, 3 caves, 4 wrecks, 5 anything else.
    pub fn category(&self) -> u8 {
        let k = format!("{} {} {}", self.kind, self.subtype, self.name).to_lowercase();
        if k.contains("wreck") || k.contains("derelict") || k.contains("crash") {
            4
        } else if k.contains("cave") || k.contains("cavern") {
            3
        } else if ["outpost", "settlement", "mining", "facility", "station", "city", "hub", "landing", "farm", "bunker", "research", "refinery", "base", "depot", "colony", "post"]
            .iter()
            .any(|w| k.contains(w))
        {
            2
        } else {
            5
        }
    }
    /// How notable it is on a map of its body, 0 the most: cities, then places with a name of their
    /// own, then the ones that come in hundreds.
    pub fn note(&self) -> u8 {
        let k = self.kind.to_lowercase();
        let numbered = self.name.contains('#') || self.name.eq_ignore_ascii_case(&self.kind) || self.name.contains('_');
        let n = match k.as_str() {
            "landing zone" | "orbital station" | "prison" => 0,
            "reststop" | "distribution center" | "derelict settlement" | "scrapyard" => 1,
            "underground facility" | "onyx facility" | "racetrack" | "forward operating base" | "drug lab" | "druglab" | "event" => 2,
            "outpost" | "mining base" | "colonial outpost" | "planetary alignment facility" | "orbital laser platform" => 3,
            "security outpost" | "comm array" | "colonial bunker" => 4,
            "wreck" | "derelict outpost" | "abandoned outpost" | "outlaw supply cache" => 5,
            "cave" | "animal area" | "river" | "misc" | "easteregg" => 6,
            "survey site" | "asteroidbase" | "mission area" => 7,
            _ => 8,
        };
        if numbered && n > 0 { n + 9 } else { n }
    }
    /// The finds, for search and the card.
    pub fn finds(&self) -> String {
        [("", &self.minerals), ("", &self.harvestables), ("", &self.animals), ("", &self.loot)]
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Default)]
pub struct Data {
    pub containers: Vec<Container>,
    pub pois: Vec<Poi>,
    /// Places by body (lower case), as indexes into `pois`.
    pub by_body: HashMap<String, Vec<usize>>,
    pub fetched: Option<SystemTime>,
    /// What the last download did, for the app.
    pub status: String,
}

impl Data {
    pub fn bodies(&self) -> Vec<Body> {
        self.containers.iter().map(|c| c.body.clone()).collect()
    }
    pub fn container(&self, name: &str) -> Option<&Container> {
        let n = name.to_lowercase();
        self.containers.iter().find(|c| c.body.name.to_lowercase() == n)
    }
    /// Whether a name the game gives as the "body" you're at is really somewhere else: a station,
    /// rest stop or other place StarMap lists, or a belt or Lagrange point (no surface to draw).
    /// Unknown names count as bodies, so a planet StarMap spells differently keeps its globe.
    pub fn is_not_a_body(&self, name: &str) -> bool {
        let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let n = norm(name);
        if n.is_empty() {
            return false;
        }
        if let Some(c) = self.containers.iter().find(|c| norm(&c.body.name) == n) {
            return c.body.radius_m < 50_000.0;
        }
        self.pois.iter().any(|p| norm(&p.name) == n)
    }
    /// Whether the place the game names (`now`) is somewhere other than on `body`: a station or
    /// belt, or another planet or moon. False when StarMap doesn't know the place, or when any
    /// place of that name is on `body` (names repeat).
    pub fn has_left(&self, body: &str, now: &str) -> bool {
        let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let (b, n) = (norm(body), norm(now));
        if n.is_empty() || n == b {
            return false;
        }
        let mut known = self.containers.iter().any(|c| norm(&c.body.name) == n);
        for p in self.pois.iter().filter(|p| norm(&p.name) == n) {
            if norm(&p.planet) == b {
                return false;
            }
            known = true;
        }
        known
    }
    /// The planet or moon a place is on or is: "Yela" for Yela, "Daymar" for Shubin Mining
    /// Facility SCD-1. None for stations and open space, and for names StarMap doesn't know.
    pub fn body_of_place(&self, name: &str) -> Option<String> {
        let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let n = norm(name);
        if n.is_empty() {
            return None;
        }
        if let Some(c) = self.containers.iter().find(|c| norm(&c.body.name) == n) {
            return (c.body.radius_m >= 50_000.0).then(|| c.body.name.clone());
        }
        let p = self.pois.iter().find(|p| norm(&p.name) == n)?;
        let c = self.container(&p.planet)?;
        (c.body.radius_m >= 50_000.0).then(|| c.body.name.clone())
    }
    pub fn container_by_id(&self, id: i64) -> Option<&Container> {
        self.containers.iter().find(|c| c.id == id)
    }
    pub fn poi(&self, id: i64) -> Option<&Poi> {
        self.pois.iter().find(|p| p.id == id)
    }
    pub fn pois_on(&self, body: &str) -> impl Iterator<Item = &Poi> {
        self.by_body.get(&body.to_lowercase()).into_iter().flatten().map(|&i| &self.pois[i])
    }
    /// The system's star.
    pub fn star_of(&self, system: &str) -> Option<&Container> {
        self.containers.iter().find(|c| c.body.system.eq_ignore_ascii_case(system) && c.body.kind.eq_ignore_ascii_case("star"))
    }
    pub(crate) fn index(&mut self) {
        self.by_body.clear();
        for (i, p) in self.pois.iter().enumerate() {
            self.by_body.entry(p.planet.to_lowercase()).or_default().push(i);
        }
    }
}

pub static DATA: LazyLock<Arc<Mutex<Data>>> = LazyLock::new(|| Arc::new(Mutex::new(Data::default())));

fn num(v: &J) -> Option<f64> {
    match v {
        J::Number(n) => n.as_f64(),
        J::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn text(v: &J) -> String {
    match v {
        J::String(s) => {
            let s = s.trim();
            if s == "-" || s.eq_ignore_ascii_case("null") {
                String::new()
            } else {
                s.to_owned()
            }
        }
        J::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn flag(v: &J) -> Option<bool> {
    match num(v) {
        Some(x) if x > 0.0 => Some(true),
        Some(x) if x == 0.0 => Some(false),
        _ => None,
    }
}

pub fn parse_containers(j: &J) -> Vec<Container> {
    let Some(a) = j.as_array() else { return Vec::new() };
    a.iter()
        .filter_map(|o| {
            let name = text(&o["ObjectContainer"]);
            if name.is_empty() {
                return None;
            }
            Some(Container {
                id: num(&o["item_id"]).unwrap_or(0.0) as i64,
                code: text(&o["InternalName"]).to_lowercase(),
                body: Body {
                    name,
                    system: text(&o["System"]),
                    kind: text(&o["Type"]),
                    pos: [num(&o["XCoord"])?, num(&o["YCoord"])?, num(&o["ZCoord"]).unwrap_or(0.0)],
                    rot_hours: num(&o["RotationSpeedX"]).unwrap_or(0.0),
                    rot_adj: num(&o["RotationAdjustmentX"]).unwrap_or(0.0),
                    radius_m: num(&o["BodyRadius"]).unwrap_or(0.0),
                    om_radius_m: num(&o["OrbitalMarkerRadius"]).unwrap_or(0.0),
                    grid_radius_m: num(&o["GRIDRadius"]).unwrap_or(0.0),
                },
                temp_min: num(&o["SurfaceMinTemp"]),
                temp_max: num(&o["SurfaceMaxTemp"]),
                breathable: flag(&o["AtmosphereBreathable"]),
                atmo_height_m: num(&o["AtmosphereHeight"]),
                qt_min_alt_m: num(&o["QTMinAltitude"]),
                gravity_g: num(&o["Gravitation"]),
            })
        })
        .collect()
}

pub fn parse_pois(j: &J) -> Vec<Poi> {
    let Some(a) = j.as_array() else { return Vec::new() };
    a.iter()
        .filter_map(|o| {
            let name = text(&o["PoiName"]);
            let planet = text(&o["Planet"]);
            if name.is_empty() || planet.is_empty() {
                return None;
            }
            let life = text(&o["Lifecycle"]);
            if !life.is_empty() && !life.eq_ignore_ascii_case("active") {
                return None;
            }
            let local = [num(&o["XCoord"]), num(&o["YCoord"]), num(&o["ZCoord"])];
            let local_km = match local {
                [Some(x), Some(y), Some(z)] => [x, y, z],
                _ => return None,
            };
            let (la, lo, _) = navcore::latlon(local_km);
            let loot = [text(&o["Lootboxes"]), text(&o["SpecialLoot"]), text(&o["Collectables"]), text(&o["Weapons"]), text(&o["Armor"])]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
            Some(Poi {
                id: num(&o["item_id"]).unwrap_or(0.0) as i64,
                system: text(&o["System"]),
                planet,
                name,
                kind: text(&o["Type"]),
                subtype: text(&o["POI_Subtype"]),
                lat: num(&o["Latitude"]).unwrap_or(la),
                lon: num(&o["Longitude"]).map(navcore::from_starmap_lon).unwrap_or(lo),
                height_m: num(&o["Height"]).unwrap_or(0.0),
                local_km,
                qt_marker: num(&o["QTMarker"]).map(|x| x as i8).unwrap_or(-1),
                quantum_target: flag(&o["QuantumTarget"]) == Some(true),
                next_poi: text(&o["NextPOI"]),
                next_qt: text(&o["NextQTMarker"]),
                comment: text(&o["Comment"]),
                faction: text(&o["POI_Faction"]),
                entries: text(&o["POI_Entries"]),
                foot: flag(&o["POI_Accessable_Foot"]),
                vehicle: flag(&o["POI_Accessable_Vehicle"]),
                ship: flag(&o["POI_Accessable_Ship"]),
                pads: text(&o["POI_LandingPads"]),
                medbay: text(&o["POI_MedBay"]),
                terminals: text(&o["POI_Terminals"]),
                services: text(&o["POI_Services"]),
                defenses: text(&o["POI_Defenses"]),
                armistice: flag(&o["Zone_Armistice"]) == Some(true),
                no_fly: flag(&o["Zone_NoFly"]) == Some(true),
                trespass: flag(&o["Zone_Trespassing"]) == Some(true),
                temp_min: num(&o["Zone_Temperature_Min"]),
                temp_max: num(&o["Zone_Temperature_Max"]),
                gravity_g: num(&o["Zone_Gravitation"]),
                minerals: text(&o["Minerals"]),
                harvestables: text(&o["Harvestables"]),
                animals: text(&o["Animals"]),
                loot,
                missions: text(&o["Missions"]),
            })
        })
        .collect()
}

fn cache_dir() -> PathBuf {
    crate::paths::data_dir().join("starmap")
}

fn get_json(path: &str) -> Result<J> {
    let url = format!("{API}/{path}");
    let resp = ureq::get(&url).set("User-Agent", &user_agent()).timeout(Duration::from_secs(60)).call().with_context(|| format!("asking StarMap for {path}"))?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(resp.into_reader(), 64 << 20), &mut bytes)?;
    Ok(serde_json::from_slice(&bytes).context("StarMap's answer isn't JSON")?)
}

/// Loads the saved copy, then keeps it fresh (at most one download a day).
pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(start_worker);
}

fn start_worker() {
    std::thread::spawn(|| {
        let dir = cache_dir();
        let oc_file = dir.join("containers.json");
        let poi_file = dir.join("pois.json");
        let load = |f: &PathBuf| std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<J>(&b).ok());
        if let (Some(oc), Some(pois)) = (load(&oc_file), load(&poi_file)) {
            let mut d = DATA.lock().expect("starmap");
            d.containers = parse_containers(&oc);
            d.pois = parse_pois(&pois);
            d.index();
            d.fetched = std::fs::metadata(&poi_file).and_then(|m| m.modified()).ok();
            d.status = format!("{} bodies and {} places from StarMap", d.containers.len(), d.pois.len());
            tracing::info!("{}", d.status);
        }
        loop {
            let due = DATA.lock().expect("starmap").fetched.is_none_or(|t| t.elapsed().map_or(true, |e| e > REFRESH));
            if due {
                match (get_json("oc/index.php"), get_json("pois/index.php")) {
                    (Ok(oc), Ok(pois)) => {
                        let (c, p) = (parse_containers(&oc), parse_pois(&pois));
                        if c.is_empty() || p.is_empty() {
                            tracing::warn!("StarMap sent no bodies or places; keeping the saved copy");
                            DATA.lock().expect("starmap").fetched = Some(SystemTime::now() - REFRESH + Duration::from_secs(3600));
                        } else {
                            let _ = std::fs::create_dir_all(&dir);
                            let _ = std::fs::write(&oc_file, serde_json::to_vec(&oc).unwrap_or_default());
                            let _ = std::fs::write(&poi_file, serde_json::to_vec(&pois).unwrap_or_default());
                            let mut d = DATA.lock().expect("starmap");
                            d.containers = c;
                            d.pois = p;
                            d.index();
                            d.fetched = Some(SystemTime::now());
                            d.status = format!("{} bodies and {} places from StarMap", d.containers.len(), d.pois.len());
                            tracing::info!("{}", d.status);
                        }
                    }
                    (Err(e), _) | (_, Err(e)) => {
                        tracing::warn!("couldn't get StarMap's data: {e:#}");
                        let mut d = DATA.lock().expect("starmap");
                        d.status = format!("Couldn't reach StarMap: {e}");
                        // Try again in an hour.
                        d.fetched = Some(SystemTime::now().checked_sub(REFRESH - Duration::from_secs(3600)).unwrap_or(SystemTime::UNIX_EPOCH));
                        if d.containers.is_empty() {
                            d.fetched = Some(SystemTime::now().checked_sub(REFRESH - Duration::from_secs(600)).unwrap_or(SystemTime::UNIX_EPOCH));
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(300));
        }
    });
}

/// Words that match a place: name, kind, body, finds, services.
pub fn matches(p: &Poi, words: &[String]) -> bool {
    let hay = format!(
        "{} {} {} {} {} {} {} {} {}",
        p.name, p.kind, p.subtype, p.planet, p.system, p.finds(), p.services, p.medbay, p.missions
    )
    .to_lowercase();
    words.iter().all(|w| hay.contains(w.as_str()))
}

/// Saved places: favourites and the ones you've been to.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Mine {
    #[serde(default)]
    pub favourites: Vec<i64>,
    #[serde(default)]
    pub visited: Vec<i64>,
}

impl Mine {
    fn file() -> PathBuf {
        crate::paths::data_dir().join("nav").join("places.json")
    }
    pub fn load() -> Self {
        std::fs::read(Self::file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let f = Self::file();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, serde_json::to_vec_pretty(self).unwrap_or_default());
    }
    pub fn visited_set(&self) -> HashSet<i64> {
        self.visited.iter().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_starmaps_answers() {
        // As StarMap's API v4 sends them (trimmed).
        let oc = json!([{"item_id":2,"System":"Stanton","ObjectContainer":"Daymar","InternalName":"Stanton2b","Type":"Planet","XCoord":-18930539540i64,"YCoord":-2610158765i64,"ZCoord":0,"RotationSpeedX":2.48000002,"RotationAdjustmentX":117.48224842,"RotQuatW":"1","BodyRadius":295000,"OrbitalMarkerRadius":432850,"GRIDRadius":590000,"SurfaceMinTemp":3,"SurfaceMaxTemp":151,"AtmosphereBreathable":0,"AtmosphereHeight":29500,"QTMinAltitude":2000,"Gravitation":1}]);
        let c = parse_containers(&oc);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].body.name, "Daymar");
        assert_eq!(c[0].breathable, Some(false));
        assert_eq!(c[0].qt_min_alt_m, Some(2000.0));
        let pois = json!([{"item_id":107,"System":"Stanton","Planet":"Daymar","PoiName":"Derelict Outpost #001","Type":"Derelict Outpost","Latitude":48.86847844,"Longitude":130.05305861,"Height":214,"XCoord":124.959683383,"YCoord":-148.641389276,"ZCoord":222.355427661,"QTMarker":0,"NextQTMarker":"Shubin Mining Facility SCD-1 at 126.6\u{b0} for 1.8 km","Comment":"-","POI_Accessable_Foot":"1","Zone_NoFly":null,"Minerals":null,"Lifecycle":"active","QuantumTarget":0},
                         {"item_id":9,"Planet":"Daymar","PoiName":"Gone","XCoord":1,"YCoord":1,"ZCoord":1,"Lifecycle":"retired"}]);
        let p = parse_pois(&pois);
        assert_eq!(p.len(), 1, "retired places are left out");
        assert_eq!(p[0].category(), 4);
        assert_eq!(p[0].foot, Some(true));
        assert_eq!(p[0].comment, "");
        assert!(p[0].next_qt.starts_with("Shubin"));
        // StarMap's latitude and longitude agree with the maths.
        let (la, lo, _) = navcore::latlon(p[0].local_km);
        assert!((la - p[0].lat).abs() < 1e-4 && (lo - p[0].lon).abs() < 1e-4);
        assert!(matches(&p[0], &["derelict".into(), "daymar".into()]));
        assert!(!matches(&p[0], &["cave".into()]));
    }

    #[test]
    fn a_station_in_the_belt_is_not_on_the_planet_you_left() {
        let oc = json!([{"item_id":1,"System":"Nyx","ObjectContainer":"Nyx I","Type":"Planet","XCoord":1,"YCoord":1,"ZCoord":0,"BodyRadius":300000},
                        {"item_id":2,"System":"Nyx","ObjectContainer":"Delamar","Type":"Planet","XCoord":9,"YCoord":1,"ZCoord":0,"BodyRadius":65000}]);
        let pois = json!([{"item_id":3,"System":"Nyx","Planet":"keeger_segment_social_002","PoiName":"People's Service Station Delta","Type":"RestStop","XCoord":1,"YCoord":1,"ZCoord":1},
                          {"item_id":4,"System":"Nyx","Planet":"Delamar","PoiName":"Cave","Type":"Cave","XCoord":1,"YCoord":1,"ZCoord":1},
                          {"item_id":5,"System":"Nyx","Planet":"Nyx I","PoiName":"Cave","Type":"Cave","XCoord":1,"YCoord":1,"ZCoord":1}]);
        let d = Data { containers: parse_containers(&oc), pois: parse_pois(&pois), ..Default::default() };
        assert!(d.has_left("Nyx I", "People's Service Station Delta"));
        assert!(d.has_left("Nyx I", "Delamar"));
        assert!(!d.has_left("Nyx I", "Nyx I"));
        assert!(!d.has_left("Nyx I", "Cave"), "there's one here too");
        assert!(!d.has_left("Nyx I", "Somewhere new"), "unknown to StarMap");
        assert!(!d.has_left("Nyx I", ""));
    }
}
