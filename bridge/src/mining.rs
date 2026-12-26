//! Mining helper: what a scan signature is, what a rock is made of and where it spawns, whether
//! your lasers can break it, and what it is worth raw and refined.
//!
//! Sources, all fetched on the player's PC and kept in data_dir/mining (nothing CIG-owned ships
//! with StarScreen):
//! - Built in: per-mineral scan signatures and each element's mining values (instability,
//!   resistance, optimal charge window), from Mallachi's SC_Signature_Scanner (MIT licence),
//!   checked unchanged in game version 4.10.3. See mining_table.rs.
//! - Star Citizen Wiki API (api.star-citizen.wiki, no key, non-commercial use, credit it):
//!   every mineable material (density, instability, resistance, tier), where it spawns with the
//!   game's probabilities and the composition of each rock, quality ranges; mining laser heads,
//!   modules and gadgets with their modifiers. Refreshed every three days.
//! - UEX (api.uexcorp.uk, free for any project): raw ore sell prices, refined prices and each
//!   refinery's yield bonus per material. Refreshed daily.
//!
//! The fracture maths is the community model (CIG never published theirs): a laser breaks a rock
//! when its power reaches mass / (5 × (1 − resistance)), resistance after every modifier.

use serde::{Deserialize, Serialize};
use serde_json::Value as J;
use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::mining_table::{ELEMENTS, SIGNATURES};

const WIKI: &str = "https://api.star-citizen.wiki/api";
const UEX: &str = "https://api.uexcorp.uk/2.0";
const WIKI_EVERY: u64 = 3 * 86400;
const UEX_EVERY: u64 = 86400;

/// A modifier set, in percent (e.g. resistance -30 means ×0.70).
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Mods {
    pub resistance: f64,
    pub instability: f64,
    pub window_size: f64,
    pub window_rate: f64,
    pub inert: f64,
    pub overcharge: f64,
    pub shatter: f64,
    pub cluster: f64,
}

impl Mods {
    fn from_map(m: &J) -> Mods {
        let mut o = Mods::default();
        let Some(map) = m.as_object() else { return o };
        for (k, v) in map {
            let Some(x) = v.as_f64() else { continue };
            let k = k.to_lowercase();
            if k.contains("resist") {
                o.resistance = x;
            } else if k.contains("instab") {
                o.instability = x;
            } else if k.contains("window") && k.contains("size") {
                o.window_size = x;
            } else if k.contains("window") || (k.contains("optimal") && k.contains("rate")) {
                o.window_rate = x;
            } else if k.contains("inert") {
                o.inert = x;
            } else if k.contains("catastroph") || k.contains("overcharge") {
                o.overcharge = x;
            } else if k.contains("shatter") {
                o.shatter = x;
            } else if k.contains("cluster") {
                o.cluster = x;
            }
        }
        o
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Part {
    pub name: String,
    pub min: f64,
    pub max: f64,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Place {
    pub body: String,
    pub system: String,
    pub kind: String,
    /// Chance (%) that a rock group of this kind (ship, ROC, hand) spawns here...
    pub group_pct: f64,
    /// ...and the share (%) of that group that is this rock.
    pub rel_pct: f64,
    pub q_min: f64,
    pub q_max: f64,
    pub parts: Vec<Part>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Mineral {
    pub name: String,
    pub tier: String,
    pub density: f64,
    pub instability: f64,
    pub resistance: f64,
    pub methods: Vec<String>,
    pub places: Vec<Place>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Laser {
    pub name: String,
    pub size: u32,
    pub power_min: f64,
    pub power_max: f64,
    pub extract: f64,
    pub slots: u32,
    pub mods: Mods,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Modifier {
    pub name: String,
    pub gadget: bool,
    pub active: bool,
    /// Laser power change as a fraction (0.35: +35 %).
    pub power: f64,
    pub mods: Mods,
    pub charges: f64,
    pub duration: f64,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Wiki {
    pub version: String,
    pub fetched: u64,
    pub minerals: Vec<Mineral>,
    pub lasers: Vec<Laser>,
    pub modifiers: Vec<Modifier>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Price {
    pub commodity: String,
    pub terminal: String,
    pub sell: f64,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Yield {
    pub commodity: String,
    pub terminal: String,
    pub system: String,
    pub pct: f64,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Uex {
    pub fetched: u64,
    pub raw: Vec<Price>,
    pub refined: Vec<Price>,
    pub yields: Vec<Yield>,
}

#[derive(Default)]
pub struct Data {
    pub wiki: Wiki,
    pub uex: Uex,
    pub status: String,
}

pub static DATA: LazyLock<RwLock<Data>> = LazyLock::new(|| RwLock::new(Data::default()));

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn dir() -> PathBuf {
    crate::paths::data_dir().join("mining")
}

/// One name for a material whatever the source calls it: "Gold (Ore)", "GOLD", "Quantanium".
pub fn norm(s: &str) -> String {
    let base = s.split('(').next().unwrap_or(s);
    let n: String = base.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    match n.as_str() {
        "quantanium" | "quantainium" => "quantainium".into(),
        "aluminium" => "aluminum".into(),
        "sileron" | "stileron" => "stileron".into(),
        "inertmaterials" | "inertmaterial" | "inert" => "inert".into(),
        _ => n,
    }
}

fn num(v: &J) -> f64 {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).unwrap_or(0.0)
}
fn text(v: &J) -> String {
    v.as_str().unwrap_or("").to_owned()
}

// ---------------------------------------------------------------- parsing (pure, tested)

pub fn parse_minerals(list: &[J]) -> Vec<Mineral> {
    let mut out = Vec::new();
    for c in list {
        if c["is_mineable"].as_bool() != Some(true) {
            continue;
        }
        let name = text(&c["name"]);
        if name.is_empty() {
            continue;
        }
        let me = norm(&name);
        let mut places = Vec::new();
        for l in c["locations"].as_array().into_iter().flatten() {
            for r in l["resources"].as_array().into_iter().flatten() {
                let parts: Vec<Part> = r["materials"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|m| Part { name: text(&m["name"]), min: num(&m["min_percentage"]), max: num(&m["max_percentage"]) })
                    .collect();
                // Only rocks where this material is the main one (the first part).
                if parts.first().is_none_or(|p| norm(&p.name) != me) {
                    continue;
                }
                places.push(Place {
                    body: text(&l["name"]),
                    system: text(&l["system"]).trim_end_matches(" System").to_owned(),
                    kind: text(&r["group_name"]),
                    group_pct: num(&l["group_probability_percent"]),
                    rel_pct: num(&r["relative_probability_max_percent"]).max(num(&l["relative_probability_percent"])),
                    q_min: num(&r["quality_min"]),
                    q_max: num(&r["quality_max"]),
                    parts,
                });
            }
        }
        out.push(Mineral {
            name,
            tier: text(&c["tier"]),
            density: num(&c["density_g_per_cc"]),
            instability: num(&c["instability"]),
            resistance: num(&c["resistance"]),
            methods: c["methods"].as_array().into_iter().flatten().map(text).collect(),
            places,
        });
    }
    out
}

pub fn parse_lasers(list: &[J]) -> Vec<Laser> {
    let mut out: Vec<Laser> = Vec::new();
    for it in list {
        let cls = text(&it["class_name"]).to_lowercase();
        let name = text(&it["name"]).replace(" Mining Laser", "");
        if cls.contains("test") || name.contains('_') || name.is_empty() {
            continue;
        }
        let ml = &it["mining_laser"];
        let l = Laser {
            name,
            size: num(&it["size"]) as u32,
            power_min: num(&ml["laser_power"]["min"]),
            power_max: num(&ml["laser_power"]["max"]),
            extract: num(&ml["extraction_laser_power"]).max(num(&ml["extraction_power"])),
            slots: num(&ml["module_slots"]) as u32,
            mods: Mods::from_map(&ml["modifier_map"]),
        };
        if l.power_max <= 0.0 {
            continue;
        }
        // The same head twice (a ship's built-in copy): keep the one with modifiers and more slots.
        if let Some(old) = out.iter_mut().find(|o| o.name == l.name) {
            if (l.mods != Mods::default(), l.slots) > (old.mods != Mods::default(), old.slots) {
                *old = l;
            }
        } else {
            out.push(l);
        }
    }
    out.sort_by(|a, b| (a.size, &a.name).cmp(&(b.size, &b.name)));
    out
}

pub fn parse_modifiers(list: &[J]) -> Vec<Modifier> {
    let mut out: Vec<Modifier> = Vec::new();
    for it in list {
        let mm = &it["mining_modifier"];
        let name = text(&it["name"]);
        if mm.is_null() || name.is_empty() || name.contains('_') || out.iter().any(|o| o.name == name) {
            continue;
        }
        let p = num(&mm["power_modifier"]);
        out.push(Modifier {
            gadget: text(&mm["item_type"]).eq_ignore_ascii_case("gadget"),
            active: text(&mm["type"]).eq_ignore_ascii_case("active"),
            // Some sources give a multiplier (1.35), others the change (0.35).
            power: if p > 1.0 && p < 3.0 { p - 1.0 } else { p },
            mods: Mods::from_map(&mm["modifier_map"]),
            charges: num(&mm["charges"]),
            duration: num(&mm["duration"]),
            name,
        });
    }
    out.sort_by(|a, b| (a.gadget, &a.name).cmp(&(b.gadget, &b.name)));
    out
}

pub fn parse_prices(list: &[J]) -> Vec<Price> {
    list.iter()
        .filter(|p| num(&p["price_sell"]) > 1.0)
        .map(|p| Price { commodity: text(&p["commodity_name"]), terminal: text(&p["terminal_name"]), sell: num(&p["price_sell"]) })
        .collect()
}

pub fn parse_yields(list: &[J]) -> Vec<Yield> {
    list.iter()
        .map(|y| Yield {
            commodity: text(&y["commodity_name"]),
            terminal: text(&y["terminal_name"]),
            system: text(&y["star_system_name"]),
            pct: num(&y["value"]),
        })
        .filter(|y| !y.terminal.is_empty())
        .collect()
}

// ---------------------------------------------------------------- fetching

fn get(url: &str) -> anyhow::Result<J> {
    let resp = ureq::get(url).set("User-Agent", &crate::starmap::user_agent()).timeout(Duration::from_secs(90)).call()?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(resp.into_reader(), 96 << 20), &mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Every page of a Wiki API list (at most ten pages of 200).
fn wiki_all(path_and_query: &str) -> anyhow::Result<(Vec<J>, String)> {
    let mut out = Vec::new();
    let mut version = String::new();
    for page in 1..=10 {
        let sep = if path_and_query.contains('?') { '&' } else { '?' };
        let v = get(&format!("{WIKI}/{path_and_query}{sep}page%5Bsize%5D=200&page%5Bnumber%5D={page}"))?;
        let data = v["data"].as_array().cloned().unwrap_or_default();
        if version.is_empty() {
            version = data.iter().find_map(|d| d["version"].as_str().map(str::to_owned)).unwrap_or_default();
        }
        out.extend(data);
        let last = v["meta"]["last_page"].as_u64().unwrap_or(1);
        std::thread::sleep(Duration::from_millis(300));
        if page as u64 >= last {
            break;
        }
    }
    Ok((out, version))
}

fn fetch_wiki() -> anyhow::Result<Wiki> {
    let (comms, mut version) = wiki_all("commodities")?;
    let mut minerals = parse_minerals(&comms);
    // The list may leave out where things spawn; ask for those one by one.
    for m in minerals.iter_mut().filter(|m| m.places.is_empty()) {
        if let Some(c) = comms.iter().find(|c| text(&c["name"]) == m.name) {
            if let Ok(v) = get(&text(&c["link"])) {
                if let Some(full) = parse_minerals(&[v["data"].clone()]).pop() {
                    *m = full;
                }
                if version.is_empty() {
                    version = text(&v["data"]["version"]);
                }
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    let (lasers, v2) = wiki_all("items?filter%5Btype%5D=WeaponMining")?;
    let (mods, _) = wiki_all("items?filter%5Bcategory%5D=mining-modifiers")?;
    if version.is_empty() {
        version = v2;
    }
    Ok(Wiki { version, fetched: now(), minerals, lasers: parse_lasers(&lasers), modifiers: parse_modifiers(&mods) })
}

fn fetch_uex() -> anyhow::Result<Uex> {
    let data = |p: &str| -> anyhow::Result<Vec<J>> { Ok(get(&format!("{UEX}/{p}"))?["data"].as_array().cloned().unwrap_or_default()) };
    Ok(Uex {
        fetched: now(),
        raw: parse_prices(&data("commodities_raw_prices_all")?),
        refined: parse_prices(&data("commodities_prices_all")?),
        yields: parse_yields(&data("refineries_yields")?),
    })
}

fn set_status(d: &mut Data) {
    d.status = format!(
        "{} materials, {} laser heads, {} modules and gadgets (game {}); {} ore prices, {} refinery yields",
        d.wiki.minerals.len(),
        d.wiki.lasers.len(),
        d.wiki.modifiers.len(),
        if d.wiki.version.is_empty() { "?" } else { &d.wiki.version },
        d.uex.raw.len(),
        d.uex.yields.len()
    );
}

/// Loads the saved copies, then keeps them fresh in the background.
pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| {
            let wf = dir().join("wiki.json");
            let uf = dir().join("uex.json");
            {
                let mut d = DATA.write().expect("mining");
                if let Some(w) = std::fs::read(&wf).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
                    d.wiki = w;
                }
                if let Some(u) = std::fs::read(&uf).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
                    d.uex = u;
                }
                set_status(&mut d);
            }
            let mut wiki_retry = 0u64;
            let mut uex_retry = 0u64;
            loop {
                let (wf_at, uf_at) = {
                    let d = DATA.read().expect("mining");
                    (d.wiki.fetched, d.uex.fetched)
                };
                let t = now();
                if t >= wiki_retry && t.saturating_sub(wf_at) > WIKI_EVERY {
                    match fetch_wiki() {
                        Ok(w) if !w.minerals.is_empty() => {
                            let _ = std::fs::create_dir_all(dir());
                            let _ = std::fs::write(&wf, serde_json::to_vec(&w).unwrap_or_default());
                            let mut d = DATA.write().expect("mining");
                            d.wiki = w;
                            set_status(&mut d);
                            tracing::info!("mining: {}", d.status);
                        }
                        Ok(_) => wiki_retry = t + 3600,
                        Err(e) => {
                            tracing::warn!("mining: Star Citizen Wiki API: {e:#}");
                            wiki_retry = t + 3600;
                        }
                    }
                }
                if t >= uex_retry && t.saturating_sub(uf_at) > UEX_EVERY {
                    match fetch_uex() {
                        Ok(u) if !u.raw.is_empty() => {
                            let _ = std::fs::create_dir_all(dir());
                            let _ = std::fs::write(&uf, serde_json::to_vec(&u).unwrap_or_default());
                            let mut d = DATA.write().expect("mining");
                            d.uex = u;
                            set_status(&mut d);
                        }
                        Ok(_) => uex_retry = t + 3600,
                        Err(e) => {
                            tracing::warn!("mining: UEX: {e:#}");
                            uex_retry = t + 3600;
                        }
                    }
                }
                std::thread::sleep(Duration::from_secs(60));
            }
        });
    });
}

// ---------------------------------------------------------------- signatures

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Guess {
    pub what: String,
    pub count: u32,
    pub each: u32,
    pub tier: String,
    /// How far off a whole number of rocks, as a fraction of the signature.
    pub off: f64,
}

/// What a scan signature could be: a whole number of rocks of one kind. Best fits first, and
/// fewer rocks first when two fit as well (one big rock is likelier than many identical ones).
pub fn identify(rs: u32, extra: &[(String, u32)]) -> Vec<Guess> {
    let mut out: Vec<Guess> = Vec::new();
    let all = SIGNATURES.iter().map(|&(n, s, t)| (n.to_owned(), s, t.to_owned())).chain(extra.iter().map(|(n, s)| (n.clone(), *s, "yours".to_owned())));
    for (name, each, tier) in all {
        if each == 0 || rs < each / 2 {
            continue;
        }
        let n = (rs as f64 / each as f64).round();
        if !(1.0..=60.0).contains(&n) {
            continue;
        }
        let off = (rs as f64 - n * each as f64).abs() / rs as f64;
        // Signatures are exact in the game; allow a little for misreading.
        if off <= 0.002 {
            out.push(Guess { what: name, count: n as u32, each, tier, off });
        }
    }
    out.sort_by(|a, b| a.off.total_cmp(&b.off).then(a.count.cmp(&b.count)));
    out
}

// ---------------------------------------------------------------- materials

#[derive(Serialize, Clone, Debug, Default)]
pub struct MaterialInfo {
    pub name: String,
    pub tier: String,
    pub signature: u32,
    pub density: f64,
    pub instability: f64,
    pub resistance: f64,
    pub window_mid: f64,
    pub window_random: f64,
    pub window_thin: f64,
    pub explosion: f64,
    pub cluster: f64,
    pub raw_best: Option<(String, f64)>,
    pub refined_best: Option<(String, f64)>,
    pub refinery_best: Option<(String, f64)>,
    /// (body, system, kind, chance %) best first.
    pub places: Vec<(String, String, String, f64)>,
    pub composition: Vec<Part>,
    /// From your game's own files: (deposit, share min %, max %, chance it's in one) best first.
    pub found_in: Vec<(String, f32, f32, f32)>,
}

fn element(name: &str) -> Option<&'static (&'static str, f64, f64, f64, f64, f64, f64, f64)> {
    let n = norm(name);
    ELEMENTS.iter().find(|e| norm(e.0) == n)
}

fn best<'a>(list: &'a [Price], name: &str) -> Option<&'a Price> {
    let n = norm(name);
    list.iter().filter(|p| norm(&p.commodity) == n).max_by(|a, b| a.sell.total_cmp(&b.sell))
}

/// The refined commodity's best price. UEX names it without "(Ore)" / "(Raw)".
fn refined_best<'a>(d: &'a Data, ore: &str) -> Option<&'a Price> {
    let n = norm(ore);
    d.uex.refined.iter().filter(|p| norm(&p.commodity) == n && !p.commodity.contains('(')).max_by(|a, b| a.sell.total_cmp(&b.sell))
}

pub fn material(d: &Data, name: &str) -> Option<MaterialInfo> {
    let n = norm(name);
    let m = d.wiki.minerals.iter().find(|m| norm(&m.name) == n);
    let e = element(name);
    let sig = SIGNATURES.iter().find(|s| norm(s.0) == n);
    if m.is_none() && e.is_none() && sig.is_none() {
        return None;
    }
    let mut info = MaterialInfo {
        name: m.map(|m| m.name.clone()).or_else(|| e.map(|e| e.0.to_owned())).unwrap_or_else(|| name.to_owned()),
        tier: m.map(|m| m.tier.clone()).filter(|t| !t.is_empty()).or_else(|| sig.map(|s| s.2.to_owned())).unwrap_or_default(),
        signature: sig.map_or(0, |s| s.1),
        density: m.map_or(0.0, |m| m.density),
        instability: m.map(|m| m.instability).filter(|v| *v > 0.0).or(e.map(|e| e.1)).unwrap_or(0.0),
        resistance: m.map(|m| m.resistance).filter(|v| *v != 0.0).or(e.map(|e| e.2)).unwrap_or(0.0),
        ..Default::default()
    };
    if let Some(e) = e {
        (info.window_mid, info.window_random, info.window_thin, info.explosion, info.cluster) = (e.3, e.4, e.5, e.6, e.7);
    }
    info.raw_best = best(&d.uex.raw, name).map(|p| (p.terminal.clone(), p.sell));
    info.refined_best = refined_best(d, name).map(|p| (p.terminal.clone(), p.sell));
    info.refinery_best = d.uex.yields.iter().filter(|y| norm(&y.commodity) == n).max_by(|a, b| a.pct.total_cmp(&b.pct)).map(|y| (y.terminal.clone(), y.pct));
    if let Some(m) = m {
        let mut p: Vec<(String, String, String, f64)> =
            m.places.iter().map(|p| (p.body.clone(), p.system.clone(), kind_label(&p.kind).to_owned(), p.group_pct * p.rel_pct / 100.0)).collect();
        p.sort_by(|a, b| b.3.total_cmp(&a.3));
        p.dedup_by(|a, b| a.0 == b.0 && a.2 == b.2);
        info.places = p;
        info.composition = m.places.first().map(|p| p.parts.clone()).unwrap_or_default();
    }
    if let Some(gd) = crate::gamedata::current() {
        info.found_in = gd.found_in(&info.name);
    }
    Some(info)
}

pub fn kind_label(group: &str) -> &'static str {
    let g = group.to_lowercase();
    if g.contains("fps") || g.contains("hand") {
        "hand"
    } else if g.contains("vehicle") || g.contains("ground") {
        "ROC"
    } else {
        "ship"
    }
}

/// What spawns on or around a body, best chances first: (rock, kind, chance %).
pub fn spawns_at(d: &Data, body: &str) -> Vec<(String, String, f64)> {
    let b = norm(body);
    let mut v: Vec<(String, String, f64)> = Vec::new();
    for m in &d.wiki.minerals {
        for p in m.places.iter().filter(|p| norm(&p.body) == b) {
            v.push((m.name.split(" (").next().unwrap_or(&m.name).to_owned(), kind_label(&p.kind).to_owned(), p.group_pct * p.rel_pct / 100.0));
        }
    }
    v.sort_by(|a, b| b.2.total_cmp(&a.2));
    v.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    v
}

// ---------------------------------------------------------------- one rock

#[derive(Deserialize, Clone, Debug, Default)]
pub struct RockIn {
    pub mass: f64,
    /// As the scanner shows it: 0..1 or a percentage.
    pub resistance: f64,
    pub instability: f64,
    /// (material, % of the rock)
    #[serde(default)]
    pub parts: Vec<(String, f64)>,
    /// Ore quality the scanner shows, if any (0..1000).
    #[serde(default)]
    pub quality: Option<f64>,
    /// The rock's volume if you know it; otherwise estimated from earlier rocks.
    #[serde(default)]
    pub scu: Option<f64>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct GearIn {
    #[serde(default)]
    pub laser: String,
    #[serde(default)]
    pub modules: Vec<String>,
    #[serde(default)]
    pub gadget: String,
    /// Lasers on the rock (same head on each).
    #[serde(default)]
    pub lasers: u32,
    #[serde(default)]
    pub system: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PartOut {
    pub name: String,
    pub pct: f64,
    pub scu: Option<f64>,
    pub raw_each: f64,
    pub raw_where: String,
    pub refined_each: f64,
    pub refined_where: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Assessment {
    pub resistance: f64,
    pub resistance_eff: f64,
    pub instability_eff: f64,
    pub power_one: f64,
    pub power_total: f64,
    pub min_power: f64,
    pub ratio: f64,
    pub mass_max: f64,
    pub lasers_needed: u32,
    pub verdict: String,
    pub best_gadget: String,
    pub window_mid: f64,
    pub window_random: f64,
    pub window_size_change: f64,
    pub overcharge_change: f64,
    pub inert_pct: f64,
    pub inert_change: f64,
    pub scu: Option<f64>,
    pub scu_estimated: bool,
    pub parts: Vec<PartOut>,
    pub raw_total: f64,
    pub refinery: String,
    pub refinery_bonus_pct: f64,
    pub refined_total: f64,
    pub notes: Vec<String>,
    /// The three best refineries for this rock: name, refined value, average yield bonus %.
    pub refineries: Vec<(String, f64, f64)>,
}

/// The mining advisor's call on the last rock checked in the app, for the panels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Advice {
    pub verdict: u8, // 1 skip it, 2 marginal, 3 crack it
    pub value: f64,
    pub why: String,
    pub refineries: Vec<(String, f64, f64)>,
    pub decay: bool,
}

pub static ADVICE: std::sync::LazyLock<std::sync::Mutex<Option<Advice>>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

/// Crack it, or not: does the gear break it, and is what's inside worth the trip to a refinery.
pub fn advise(a: &Assessment) -> Advice {
    let value = if a.refined_total > 0.0 { a.refined_total } else { a.raw_total };
    let breaks = a.ratio >= 1.0;
    let decay = a.parts.iter().any(|p| norm(&p.name).contains("quantanium"));
    let mut why = Vec::new();
    if a.ratio > 0.0 {
        why.push(if a.ratio >= 1.15 { "breaks easily".to_owned() } else if breaks { "just breaks".to_owned() } else if a.ratio >= 0.7 { "needs a gadget".to_owned() } else { format!("needs {} lasers", a.lasers_needed) });
    }
    if a.instability_eff >= 500.0 {
        why.push("very unstable".into());
    }
    if a.inert_pct >= 60.0 {
        why.push(format!("{:.0}% inert", a.inert_pct));
    }
    if decay {
        why.push("quantanium decays".into());
    }
    let verdict = if a.ratio > 0.0 && a.ratio < 0.7 {
        1
    } else if value > 0.0 && value < 5000.0 {
        1
    } else if breaks && (value >= 15000.0 || value == 0.0) && a.inert_pct < 70.0 {
        3
    } else {
        2
    };
    Advice { verdict, value, why: why.join(", "), refineries: a.refineries.clone(), decay }
}

/// The rock typed on a panel: its mass and resistance (%), what came of it, and for which laser.
#[derive(Clone, Debug, Default, PartialEq)]
struct Calc {
    mass: f64,
    res: f64,
    line: String,
    gear: String,
}
static CALC: std::sync::Mutex<Option<Calc>> = std::sync::Mutex::new(None);

/// A mining ship's laser size, and the head it's sold with.
fn stock_head(ship: &str) -> Option<(u32, &'static str)> {
    let s = ship.to_lowercase();
    [("prospector", 1, "arbor mh1"), ("golem", 1, "pitman"), ("mole", 2, "arbor mh2"), ("roc", 0, "arbor mhv")].iter().find(|x| s.contains(x.0)).map(|x| (x.1, x.2))
}
/// The gear a panel's rock is worked out with: what you set up in the app or on a panel when it
/// fits this ship, else the ship's own laser.
fn gear_for(d: &Data, ship: &str, saved: Option<&SavedGear>) -> Option<GearIn> {
    let stock = stock_head(ship);
    let size = |n: &str| d.wiki.lasers.iter().find(|l| l.name == n).map(|l| l.size);
    if let Some(g) = saved.filter(|g| size(&g.laser).is_some_and(|s| stock.is_none_or(|x| x.0 == s))) {
        return Some(GearIn { laser: g.laser.clone(), modules: g.modules.clone(), gadget: g.gadget.clone(), lasers: g.lasers, system: String::new() });
    }
    let l = d.wiki.lasers.iter().find(|l| stock.is_some_and(|s| l.name.to_lowercase().contains(s.1)))?;
    Some(GearIn { laser: l.name.clone(), lasers: 1, ..Default::default() })
}
fn calc(d: &Data, mass: f64, res: f64, gear: Option<&GearIn>) -> Calc {
    let Some(g) = gear else { return Calc { mass, res, ..Default::default() } };
    let mods = g.modules.iter().filter(|m| !m.is_empty()).count();
    let mut name = g.laser.clone();
    if g.lasers > 1 {
        name = format!("{} x {name}", g.lasers);
    }
    if mods > 0 {
        name += &format!(", {mods} module{}", if mods == 1 { "" } else { "s" });
    }
    if !g.gadget.is_empty() {
        name += &format!(", {}", g.gadget);
    }
    let mut c = Calc { mass, res, gear: name, line: String::new() };
    if mass > 0.0 {
        let rock = RockIn { mass, resistance: res.clamp(0.0, 100.0) / 100.0, ..Default::default() };
        let a = assess(d, &rock, g, None);
        // (Its name is before the bracket.)
        let gadget = a.best_gadget.split(" (").next().unwrap_or("").to_owned();
        let with = if gadget.is_empty() { a.ratio } else { assess(d, &rock, &GearIn { gadget: gadget.clone(), ..g.clone() }, None).ratio };
        // Never rounded up to enough.
        let pct = |r: f64| (r * 100.0).floor().min(999.0);
        c.line = format!("{:.0}|{}|{}|{:.0}", pct(a.ratio), a.lasers_needed.min(99), gadget.replace('|', "/"), pct(with));
    }
    c
}

/// A panel's rock. Mass 0: cleared.
pub fn rock_typed(mass: f64, res: f64, ship: &str) {
    let d = DATA.read().expect("mining");
    let g = gear_for(&d, ship, saved().gear.as_ref());
    *CALC.lock().expect("calc") = Some(calc(&d, if mass.is_finite() { mass.max(0.0) } else { 0.0 }, if res.is_finite() { res } else { 0.0 }, g.as_ref()));
}

/// The lasers to choose from on a panel: (its place in the data, name, chosen), those that fit the
/// ship when it's one we know.
pub fn heads(ship: &str) -> Vec<(usize, String, bool)> {
    let d = DATA.read().expect("mining");
    let now = gear_for(&d, ship, saved().gear.as_ref()).map(|g| g.laser).unwrap_or_default();
    let size = stock_head(ship).map(|s| s.0);
    let mut v: Vec<(usize, String, bool)> = d.wiki.lasers.iter().enumerate().filter(|(_, l)| l.power_max > 0.0 && size.is_none_or(|s| s == l.size)).map(|(i, l)| (i, l.name.clone(), l.name == now)).collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}
/// One of them picked: another laser's modules may not fit it, so it starts without any.
pub fn pick_head(i: usize, ship: &str) {
    let name = DATA.read().expect("mining").wiki.lasers.get(i).map(|l| l.name.clone());
    if let Some(laser) = name {
        let mut s = saved();
        if s.gear.as_ref().is_none_or(|g| g.laser != laser) {
            let lasers = s.gear.as_ref().map_or(1, |g| g.lasers.max(1));
            s.gear = Some(SavedGear { laser, lasers, ..Default::default() });
            save(&s);
        }
        let (m, r) = CALC.lock().expect("calc").as_ref().map_or((0.0, 0.0), |c| (c.mass, c.res));
        rock_typed(m, r, ship);
    }
}

pub fn publish_advice(snap: &mut crate::snapshot::Snapshot) {
    use crate::fields_gen::id;
    use crate::wire::Value;
    let text = |s: &str| if s.is_empty() { Value::Absent } else { Value::Str(crate::wire::truncate_utf8(s, 63).to_owned()) };
    let c = CALC.lock().expect("calc").clone().unwrap_or_default();
    snap.put(id::MINE_CALC, text(&c.line));
    snap.put(id::MINE_GEAR, text(&c.gear));
    let adv = ADVICE.lock().expect("advice").clone();
    let Some(a) = adv else {
        snap.put(id::MINE_VERDICT, Value::U8(0));
        return;
    };
    snap.put(id::MINE_VERDICT, Value::U8(a.verdict));
    snap.put(id::MINE_VALUE, Value::F32(a.value as f32));
    snap.put(id::MINE_WHY, Value::Str(crate::wire::truncate_utf8(&a.why, 63).to_owned()));
    for (i, f) in [id::MINE_REF0, id::MINE_REF1, id::MINE_REF2].into_iter().enumerate() {
        snap.put(f, match a.refineries.get(i) {
            Some((n, v, b)) => Value::Str(crate::wire::truncate_utf8(&format!("{}|{:.0}|{:.0}", n.replace('|', "/"), v, b), 63).to_owned()),
            None => Value::Absent,
        });
    }
    snap.put(id::MINE_DECAY, Value::Bool(a.decay));
}

fn mul(pcts: impl Iterator<Item = f64>) -> f64 {
    pcts.fold(1.0, |acc, p| acc * (1.0 + p / 100.0))
}

/// Mass a set of lasers can break: 5 × power × (1 − resistance).
pub fn breakable_mass(power: f64, resistance: f64) -> f64 {
    5.0 * power * (1.0 - resistance.clamp(0.0, 0.99))
}

pub fn assess(d: &Data, rock: &RockIn, gear: &GearIn, scu_per_mass: Option<f64>) -> Assessment {
    let mut a = Assessment::default();
    let laser = d.wiki.lasers.iter().find(|l| l.name == gear.laser);
    let mods: Vec<&Modifier> = gear.modules.iter().filter_map(|n| d.wiki.modifiers.iter().find(|m| &m.name == n && !m.gadget)).collect();
    let gadget = d.wiki.modifiers.iter().find(|m| m.name == gear.gadget && m.gadget);
    let lasers_n = gear.lasers.max(1);

    a.resistance = if rock.resistance > 1.0 { rock.resistance / 100.0 } else { rock.resistance }.clamp(0.0, 1.0);
    let r_mul = mul(laser.map(|l| l.mods.resistance).into_iter().chain(mods.iter().map(|m| m.mods.resistance)).chain(gadget.map(|g| g.mods.resistance)));
    a.resistance_eff = (a.resistance * r_mul).min(0.99);
    let i_mul = mul(laser.map(|l| l.mods.instability).into_iter().chain(mods.iter().map(|m| m.mods.instability)).chain(gadget.map(|g| g.mods.instability)));
    a.instability_eff = rock.instability * i_mul;
    a.window_size_change = (mul(laser.map(|l| l.mods.window_size).into_iter().chain(mods.iter().map(|m| m.mods.window_size)).chain(gadget.map(|g| g.mods.window_size))) - 1.0) * 100.0;
    a.overcharge_change = (mul(laser.map(|l| l.mods.overcharge).into_iter().chain(mods.iter().map(|m| m.mods.overcharge)).chain(gadget.map(|g| g.mods.overcharge))) - 1.0) * 100.0;
    a.inert_change = (mul(laser.map(|l| l.mods.inert).into_iter().chain(mods.iter().map(|m| m.mods.inert))) - 1.0) * 100.0;

    a.power_one = laser.map_or(0.0, |l| l.power_max) * mods.iter().fold(1.0, |acc, m| acc * (1.0 + m.power));
    a.power_total = a.power_one * lasers_n as f64;
    if rock.mass > 0.0 {
        a.min_power = rock.mass / (5.0 * (1.0 - a.resistance_eff));
    }
    if a.power_total > 0.0 && a.min_power > 0.0 {
        a.ratio = a.power_total / a.min_power;
        a.mass_max = breakable_mass(a.power_total, a.resistance_eff);
        a.lasers_needed = (a.min_power / a.power_one).ceil().max(1.0) as u32;
        a.verdict = if a.ratio >= 1.15 {
            "Breaks it".into()
        } else if a.ratio >= 1.0 {
            "Just breaks it: hold the charge steady".into()
        } else if a.ratio >= 0.7 {
            "Needs a gadget or a stronger module".into()
        } else {
            format!("Needs {} lasers like this one", a.lasers_needed)
        };
        // The gadget that would help most, if one isn't on already.
        if gadget.is_none() {
            let mut bestg: Option<(&Modifier, f64)> = None;
            for g in d.wiki.modifiers.iter().filter(|m| m.gadget) {
                let r = (a.resistance * r_mul * (1.0 + g.mods.resistance / 100.0)).min(0.99);
                let need = rock.mass / (5.0 * (1.0 - r));
                let ratio = a.power_total / need;
                if bestg.is_none_or(|b| ratio > b.1) {
                    bestg = Some((g, ratio));
                }
            }
            if let Some((g, r)) = bestg.filter(|b| b.1 > a.ratio + 0.01) {
                a.best_gadget = format!("{} ({:.0} % of what it needs)", g.name, r * 100.0);
            }
        }
    } else if laser.is_none() {
        a.notes.push("Pick your laser head to see whether it breaks.".into());
    }

    // The optimal charge window of the main material, from the game's values.
    let main = rock.parts.iter().filter(|p| norm(&p.0) != "inert").max_by(|x, y| x.1.total_cmp(&y.1));
    if let Some(e) = main.and_then(|m| element(&m.0)) {
        a.window_mid = e.3 * 100.0;
        a.window_random = e.4 * 100.0;
    }
    let listed: f64 = rock.parts.iter().filter(|p| norm(&p.0) != "inert").map(|p| p.1).sum();
    a.inert_pct = rock.parts.iter().find(|p| norm(&p.0) == "inert").map_or((100.0 - listed).max(0.0), |p| p.1);

    a.scu = rock.scu.filter(|s| *s > 0.0);
    if a.scu.is_none() {
        if let Some(k) = scu_per_mass.filter(|k| *k > 0.0 && rock.mass > 0.0) {
            a.scu = Some(rock.mass * k);
            a.scu_estimated = true;
        }
    }

    // What each material is worth raw (sold as ore) and refined, at the best place UEX knows.
    let mut raw_total = 0.0;
    for (name, pct) in rock.parts.iter().filter(|p| norm(&p.0) != "inert") {
        let scu = a.scu.map(|s| s * pct / 100.0);
        let raw = best(&d.uex.raw, name);
        let refd = refined_best(d, name);
        let p = PartOut {
            name: name.clone(),
            pct: *pct,
            scu,
            raw_each: raw.map_or(0.0, |p| p.sell),
            raw_where: raw.map(|p| p.terminal.clone()).unwrap_or_default(),
            refined_each: refd.map_or(0.0, |p| p.sell),
            refined_where: refd.map(|p| p.terminal.clone()).unwrap_or_default(),
        };
        raw_total += scu.unwrap_or(0.0) * p.raw_each;
        a.parts.push(p);
    }
    a.raw_total = raw_total;
    // Best refinery: the one whose yield bonuses give the most for this rock's mix.
    let mut terminals: Vec<(&str, &str)> = d.uex.yields.iter().map(|y| (y.terminal.as_str(), y.system.as_str())).collect();
    terminals.sort();
    terminals.dedup();
    let want_sys = gear.system.to_lowercase();
    let mut bestr: Option<(String, f64, f64)> = None;
    let mut all: Vec<(String, f64, f64)> = Vec::new();
    for (t, sys) in terminals {
        if !want_sys.is_empty() && sys.to_lowercase() != want_sys {
            continue;
        }
        let mut total = 0.0;
        let mut bonus_w = 0.0;
        let mut w = 0.0;
        for p in &a.parts {
            let bonus = d.uex.yields.iter().find(|y| y.terminal == t && norm(&y.commodity) == norm(&p.name)).map_or(0.0, |y| y.pct);
            total += p.scu.unwrap_or(p.pct) * p.refined_each * (1.0 + bonus / 100.0);
            bonus_w += bonus * p.pct;
            w += p.pct;
        }
        let avg = if w > 0.0 { bonus_w / w } else { 0.0 };
        all.push((t.to_owned(), total, avg));
        if bestr.as_ref().is_none_or(|b| total > b.1) {
            bestr = Some((t.to_owned(), total, avg));
        }
    }
    all.sort_by(|x, y| y.1.total_cmp(&x.1));
    if a.scu.is_some() {
        a.refineries = all.into_iter().take(3).collect();
    }
    if let Some((t, total, bonus)) = bestr {
        a.refinery = t;
        a.refinery_bonus_pct = bonus;
        a.refined_total = if a.scu.is_some() { total } else { 0.0 };
    }
    if a.scu.is_none() && !a.parts.is_empty() {
        a.notes.push("Type the rock's SCU once (from the scan or after you've extracted it) and StarScreen estimates it for later rocks from their mass.".into());
    }
    if a.instability_eff > 0.0 && a.instability_eff >= 500.0 {
        a.notes.push("Very unstable: charge slowly and keep in the window.".into());
    }
    if let Some(q) = rock.quality {
        if q >= 700.0 {
            a.notes.push(format!("High quality ore ({q:.0})."));
        }
    }
    a
}

// ---------------------------------------------------------------- calibration and loadout

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Saved {
    /// SCU per unit of scan mass, learnt from rocks where both were typed.
    pub scu_per_mass: Option<f64>,
    pub samples: u32,
    pub gear: Option<SavedGear>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct SavedGear {
    pub laser: String,
    pub modules: Vec<String>,
    pub gadget: String,
    pub lasers: u32,
}

fn saved_file() -> PathBuf {
    dir().join("mine.json")
}

pub fn saved() -> Saved {
    std::fs::read(saved_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(s: &Saved) {
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(saved_file(), serde_json::to_vec_pretty(s).unwrap_or_default());
}

/// Learns SCU per mass from a rock where both are known (a running average).
pub fn learn(s: &mut Saved, mass: f64, scu: f64) {
    if mass <= 0.0 || scu <= 0.0 {
        return;
    }
    let k = scu / mass;
    let n = s.samples.min(19) as f64;
    s.scu_per_mass = Some(s.scu_per_mass.map_or(k, |old| (old * n + k) / (n + 1.0)));
    s.samples = s.samples.saturating_add(1);
}

/// For the panel keypad: "what|how many|note".
pub fn panel_lines(rs: u32, extra: &[(String, u32)]) -> Vec<String> {
    let d = DATA.read().expect("mining");
    let g = identify(rs, extra);
    if g.is_empty() {
        return vec!["Not a known kind|-|add it in mining.json".into()];
    }
    g.into_iter()
        .take(4)
        .map(|g| {
            let mut note = format!("{} each", g.each);
            if !matches!(g.tier.as_str(), "salvage" | "ground" | "yours") {
                note = format!("{}, {note}", g.tier);
                if let Some(m) = material(&d, &g.what) {
                    note += &format!(", inst {:.0}, res {:.0}%", m.instability, m.resistance * 100.0);
                    if let Some((_, p)) = m.raw_best {
                        note += &format!(", {p:.0}/SCU");
                    }
                }
            }
            format!("{}|{}|{}", g.what, g.count, note)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn signatures_name_the_mineral_and_count() {
        let g = identify(3585 * 3, &[]);
        assert_eq!((g[0].what.as_str(), g[0].count), ("Gold", 3));
        let g = identify(4000, &[]);
        assert_eq!(g[0].what, "ROC deposit");
        let g = identify(12000, &[]);
        assert!(g.iter().any(|x| x.what == "Hand-mining deposit" && x.count == 4), "{g:?}");
        assert!(g.iter().any(|x| x.what == "ROC deposit" && x.count == 3), "{g:?}");
        assert!(identify(4321, &[]).is_empty());
        let mine = vec![("My rock".to_owned(), 4321)];
        assert_eq!(identify(8642, &mine)[0].what, "My rock");
    }

    #[test]
    fn names_match_across_sources() {
        assert_eq!(norm("Gold (Ore)"), "gold");
        assert_eq!(norm("Quantanium"), norm("Quantainium (Raw)"));
        assert_eq!(norm("Aluminium (Ore)"), "aluminum");
        assert_eq!(norm("Inert Materials"), "inert");
    }

    fn data() -> Data {
        let comm = json!({"name": "Gold (Ore)", "is_mineable": true, "tier": "rare", "density_g_per_cc": 19.32, "instability": 550, "resistance": 0.5,
            "methods": ["Ship"], "locations": [{"name": "Daymar", "system": "Stanton System", "group_probability_percent": 15, "relative_probability_percent": 18,
            "resources": [{"group_name": "SpaceShip_Mineables", "quality_min": 245, "quality_max": 1000, "relative_probability_max_percent": 18,
            "materials": [{"name": "Gold (Ore)", "min_percentage": 28.3, "max_percentage": 78.3}, {"name": "Borase (Ore)", "min_percentage": 2, "max_percentage": 5}]},
            {"group_name": "SpaceShip_Mineables", "materials": [{"name": "Borase (Ore)", "min_percentage": 24, "max_percentage": 74}]}]}]});
        let laser = json!({"class_name": "Mining_Laser_GRIN_Arbor_S1", "name": "Arbor MH1 Mining Laser", "size": 1,
            "mining_laser": {"laser_power": {"min": 189, "max": 1890}, "module_slots": 1, "modifier_map": {"resistance": 25, "laser_instability": -35}}});
        let test = json!({"class_name": "Mining_Laser_TEST_Best", "name": "Best", "size": 1, "mining_laser": {"laser_power": {"max": 99999}}});
        let rieger = json!({"name": "Rieger-C3 Module", "mining_modifier": {"item_type": "Module", "type": "Passive", "power_modifier": 0.25, "modifier_map": {"optimal_charge_window_size": -1}}});
        let boremax = json!({"name": "BoreMax", "mining_modifier": {"item_type": "Gadget", "type": "Active", "power_modifier": null, "modifier_map": {"resistance": -30, "laser_instability": -70}}});
        let mut d = Data::default();
        d.wiki.minerals = parse_minerals(&[comm, json!({"name": "Helmet", "is_mineable": false})]);
        d.wiki.lasers = parse_lasers(&[laser, test]);
        d.wiki.modifiers = parse_modifiers(&[rieger, boremax]);
        d.uex.raw = parse_prices(&[json!({"commodity_name": "Gold (Ore)", "terminal_name": "ARC-L1", "price_sell": 2672}), json!({"commodity_name": "Gold (Ore)", "terminal_name": "CRU-L1", "price_sell": 1938})]);
        d.uex.refined = parse_prices(&[json!({"commodity_name": "Gold", "terminal_name": "Area18", "price_sell": 6000})]);
        d.uex.yields = parse_yields(&[
            json!({"commodity_name": "Gold (Ore)", "terminal_name": "Refinement Processing - MIC-L2", "star_system_name": "Stanton", "value": 9}),
            json!({"commodity_name": "Gold (Ore)", "terminal_name": "Refinement Center - Orbituary", "star_system_name": "Pyro", "value": -3}),
        ]);
        d
    }

    #[test]
    fn wiki_and_uex_answers_parse() {
        let d = data();
        assert_eq!(d.wiki.minerals.len(), 1);
        let g = &d.wiki.minerals[0];
        assert_eq!(g.places.len(), 1, "only rocks where gold is the main part");
        assert_eq!(g.places[0].system, "Stanton");
        assert_eq!(d.wiki.lasers.len(), 1, "test heads left out");
        assert_eq!(d.wiki.lasers[0].name, "Arbor MH1");
        assert_eq!(d.wiki.lasers[0].mods.resistance, 25.0);
        assert_eq!(d.wiki.lasers[0].mods.instability, -35.0);
        assert!(d.wiki.modifiers.iter().any(|m| m.gadget && m.name == "BoreMax"));
        let m = material(&d, "gold").unwrap();
        assert_eq!(m.signature, 3585);
        assert_eq!(m.raw_best.as_ref().unwrap().0, "ARC-L1");
        assert_eq!(m.refinery_best.as_ref().unwrap().1, 9.0);
        assert!(m.window_mid > 0.0, "window from the built-in table");
        assert_eq!(spawns_at(&d, "daymar")[0].0, "Gold");
    }

    #[test]
    fn fracture_follows_the_community_model() {
        let d = data();
        let rock = RockIn { mass: 4000.0, resistance: 40.0, instability: 300.0, parts: vec![("Gold".into(), 30.0), ("Borase".into(), 4.0)], scu: Some(10.0), ..Default::default() };
        let gear = GearIn { laser: "Arbor MH1".into(), modules: vec!["Rieger-C3 Module".into()], lasers: 1, ..Default::default() };
        let a = assess(&d, &rock, &gear, None);
        // Resistance 0.40 × 1.25 (Arbor) = 0.50; power 1890 × 1.25 = 2362.5; need 4000 / (5 × 0.5) = 1600.
        assert!((a.resistance_eff - 0.5).abs() < 1e-9);
        assert!((a.power_one - 2362.5).abs() < 1e-9);
        assert!((a.min_power - 1600.0).abs() < 1e-9);
        assert!(a.verdict.starts_with("Breaks"));
        assert!((a.inert_pct - 66.0).abs() < 1e-9);
        // 3 SCU of gold at 2672 raw.
        assert!((a.raw_total - 3.0 * 2672.0).abs() < 1e-6, "{}", a.raw_total);
        assert_eq!(a.refinery, "Refinement Processing - MIC-L2");
        let heavy = RockIn { mass: 20000.0, ..rock.clone() };
        let b = assess(&d, &heavy, &gear, None);
        assert!(b.ratio < 0.7 && b.verdict.contains("lasers"), "{b:?}");
        assert_eq!(b.lasers_needed, 4);
        let pyro = GearIn { system: "Pyro".into(), ..gear.clone() };
        assert_eq!(assess(&d, &rock, &pyro, None).refinery, "Refinement Center - Orbituary");
    }

    #[test]
    fn a_rock_typed_on_a_panel() {
        let l = |name: &str, size, power_max| Laser { name: name.into(), size, power_max, ..Default::default() };
        let gadget = Modifier { name: "Sabir".into(), gadget: true, mods: Mods { resistance: -50.0, ..Default::default() }, ..Default::default() };
        let mut d = Data::default();
        d.wiki.lasers = vec![l("Arbor MH1 Mining Laser", 1, 1890.0), l("Helix I", 1, 3150.0), l("Arbor MH2 Mining Laser", 2, 2400.0)];
        d.wiki.modifiers = vec![gadget];
        // Nothing set up: the ship's own.
        let g = gear_for(&d, "MISC Prospector", None).unwrap();
        assert_eq!(g.laser, "Arbor MH1 Mining Laser");
        assert_eq!(calc(&d, 6400.0, 20.0, Some(&g)).line, "118|1|Sabir|132");
        assert_eq!(calc(&d, 8000.0, 40.0, Some(&g)).line, "70|2|Sabir|94");
        assert_eq!(calc(&d, 0.0, 40.0, Some(&g)), Calc { res: 40.0, gear: "Arbor MH1 Mining Laser".into(), ..Default::default() });
        // What you set up, on a ship it fits; on another, that one's own.
        let mine = SavedGear { laser: "Helix I".into(), modules: vec!["Focus II".into()], lasers: 1, ..Default::default() };
        let g = gear_for(&d, "Prospector", Some(&mine)).unwrap();
        assert_eq!(calc(&d, 0.0, 0.0, Some(&g)).gear, "Helix I, 1 module");
        assert_eq!(gear_for(&d, "ARGO MOLE", Some(&mine)).unwrap().laser, "Arbor MH2 Mining Laser");
        assert!(gear_for(&d, "Gladius", None).is_none());
    }

    #[test]
    fn scu_is_learnt_from_rocks() {
        let mut s = Saved::default();
        learn(&mut s, 10000.0, 20.0);
        learn(&mut s, 5000.0, 10.0);
        assert!((s.scu_per_mass.unwrap() - 0.002).abs() < 1e-12);
        let d = data();
        let rock = RockIn { mass: 15000.0, resistance: 0.2, parts: vec![("Gold".into(), 50.0)], ..Default::default() };
        let a = assess(&d, &rock, &GearIn::default(), s.scu_per_mass);
        assert!(a.scu_estimated && (a.scu.unwrap() - 30.0).abs() < 1e-9);
    }
}
