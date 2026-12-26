//! What StarScreen reads from the game's own files on your PC (Data.p4k: the database Game2.dcb and
//! the English texts global.ini), matched to the build you have installed. Nothing is downloaded,
//! and nothing from the game is shipped with StarScreen: it's read on your PC, once per game build,
//! and kept in StarScreen's folder (gamedata/).
//!
//! - **Contracts and their blueprints**: every contract's title and the blueprint pools it can
//!   reward (with the chance and each blueprint's weight), so the panels can say what the tracked
//!   contract can give you that you don't have yet. The walk through ContractGenerator records
//!   follows sc-cockpit-relay's missions plugin (MIT).
//! - **Blueprints**: the item each makes, by its in-game name (as "Received Blueprint" names it).
//! - **Rocks**: each deposit's minerals, their share and how likely each is (MineableComposition),
//!   and the mining constants (MiningGlobalParams).
//! - **Item names**: the game's own name for an item class (shop purchases in the log).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::datacore::{ref_id, DataCore};

const VERSION: u32 = 21;
const CONTRACT_TYPES: [&str; 3] = ["CareerContract", "Contract", "ContractLegacy"];

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Pool {
    /// The chance this reward is given at all when the contract is completed.
    pub chance: f32,
    /// Blueprint item names and their weights.
    pub items: Vec<(String, f32)>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Contract {
    /// The title as the game writes it, with ~mission(Location) placeholders.
    pub title: String,
    /// Titles of its steps, which the log can show too.
    #[serde(default)]
    pub alt: Vec<String>,
    pub pools: Vec<Pool>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Part {
    pub mineral: String,
    pub min: f32,
    pub max: f32,
    pub chance: f32,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Deposit {
    /// The class, e.g. "Asteroid_PType", and the HUD's name, e.g. "Asteroid (P-Type)".
    pub class: String,
    pub name: String,
    pub parts: Vec<Part>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct GameData {
    pub version: u32,
    /// Data.p4k's size and modification time when read: a new build changes them.
    pub key: String,
    pub contracts: Vec<Contract>,
    pub blueprints: Vec<String>,
    pub deposits: Vec<Deposit>,
    /// MiningGlobalParams for ships, by field name.
    pub mining: BTreeMap<String, f64>,
    /// Item class (lowercase) -> the game's name for it.
    pub names: HashMap<String, String>,
    /// Vehicle class (lowercase) -> its model and animation files, for the hologram.
    #[serde(default)]
    pub vehicles: HashMap<String, VehicleFiles>,
    /// Star map record id (lowercase) -> (its record name, its name in the game).
    #[serde(default)]
    pub places: HashMap<String, (String, String)>,
    /// Ship components (power plants, coolers, shields, quantum drives, radars, guns, missile racks):
    /// class (lowercase) -> what the game's files say about each, for the loadout lab.
    #[serde(default)]
    pub parts: HashMap<String, PartStats>,
    /// Landing gear models (lowercase path) -> their animation lists.
    #[serde(default)]
    pub gear_adb: HashMap<String, String>,
    /// Armour and clothing class (lowercase) -> (where it's worn, its female model, its male model),
    /// for the on-foot body.
    #[serde(default)]
    pub wearables: HashMap<String, (String, String, String)>,
    /// Contract id (32 hex digits, lowercase) -> what the game's data says about it.
    #[serde(default)]
    pub contract_info: HashMap<String, ContractInfo>,
    /// The game's code for a body, lowercase ("stanton4" is microTech) -> what can be harvested
    /// there, from its HarvestableProviderPreset.
    #[serde(default)]
    pub harvest: HashMap<String, Vec<Harvest>>,
    /// Wikelo's trades (the game's "TheCollector" contracts): what he wants, what he gives.
    #[serde(default)]
    pub wikelo: Vec<WikeloTrade>,
    /// Crafting recipes: what each blueprint takes, and what its materials' quality does.
    #[serde(default)]
    pub recipes: Vec<Recipe>,
    /// Seat class (lowercase, no trailing number) -> (vehicle class, its name): in ground vehicles
    /// and the ATLS the game sends no vehicle, only your seat.
    #[serde(default)]
    pub rides: HashMap<String, (String, String)>,
    /// Material (the game's name) -> its quality bands and the spread you usually find it at.
    #[serde(default)]
    pub materials: HashMap<String, Material>,
    /// Ship classes (lowercase) that carry thrusters only active in VTOL (fixed VTOL thrusters).
    /// With engines that tilt (the ship's VTOL animation), these are the ships with a VTOL mode.
    #[serde(default)]
    pub vtol_thrusters: HashSet<String>,
    /// Loot: what each kind of location's crates, lockers and racks can hold (see loot.rs).
    #[serde(default)]
    pub loot: Vec<crate::loot::Kind>,
}

fn vtol_ships(rd: &mut Reader) -> HashSet<String> {
    // The thrusters marked onlyActiveInVTOL.
    let mut thr = HashSet::new();
    let mut ships = Vec::new();
    for i in rd.dc.records_of("EntityClassDefinition") {
        let file = rd.dc.record_file(i).to_lowercase();
        if file.contains("/thruster") {
            let rec = rd.dc.record(i, 4);
            let mut t = Vec::new();
            objects_of(&rec, "SCItemThrusterParams", &mut t);
            if t.iter().any(|x| x["onlyActiveInVTOL"] == true) {
                thr.insert(rd.dc.record_name(i).split_once('.').map_or(String::new(), |x| x.1.to_lowercase()));
            }
        } else if file.contains("entities/spaceships/") {
            ships.push(i);
        }
    }
    let mut out = HashSet::new();
    if thr.is_empty() {
        return out;
    }
    for i in ships {
        let rec = rd.dc.record(i, 14);
        let (mut names, mut refs) = (Vec::new(), Vec::new());
        class_names(&rec, &mut names, &mut refs);
        let mut has = names.iter().any(|n| thr.contains(&n.to_lowercase()));
        if !has {
            for r in refs {
                if let Some(n) = rd.dc.find(&Value::String(r), 0).and_then(|x| x["_record"].as_str().map(str::to_owned)) {
                    if thr.contains(&n.split_once('.').map_or(n.clone(), |x| x.1.to_owned()).to_lowercase()) {
                        has = true;
                        break;
                    }
                }
            }
        }
        if has {
            out.insert(rd.dc.record_name(i).split_once('.').map_or(String::new(), |x| x.1.to_lowercase()));
        }
    }
    out
}

/// How a material's quality counts in crafting: a quality first snaps to its band's value
/// ([start, end, value]; Iron 758 counts as 710); and the quality it's usually found at.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Material {
    pub bands: Vec<[u16; 3]>,
    /// min, max, mean, standard deviation.
    pub spread: Option<[f32; 4]>,
}

fn materials(rd: &mut Reader) -> HashMap<String, Material> {
    let mut out = HashMap::new();
    let recs: Vec<usize> = rd.dc.records_of("ResourceType");
    let mut raw: HashMap<String, Material> = HashMap::new();
    for i in recs {
        let rec = rd.dc.record(i, 4);
        let cls = rd.dc.record_name(i).rsplit('.').next().unwrap_or("").to_owned();
        let mut q = Vec::new();
        objects_of(&rec, "CraftingQualityQuantization_RecordRef", &mut q);
        let Some(qr) = q.first().map(|x| x["qualityQuantizationRecord"].clone()) else { continue };
        let mut m = Material::default();
        if let Some(qq) = rd.dc.find(&qr, 3) {
            for b in qq["qualityQuantization"]["bands"].as_array().into_iter().flatten() {
                let g = |k: &str| b[k].as_u64().unwrap_or(0).min(1000) as u16;
                m.bands.push([g("start"), g("end"), g("mappedValue")]);
            }
        }
        let mut d = Vec::new();
        objects_of(&rec, "CraftingQualityDistribution_RecordRef", &mut d);
        if let Some(dr) = d.first().and_then(|x| rd.dc.find(&x["qualityDistributionRecord"], 2)) {
            let n = &dr["qualityDistribution"];
            let f = |k: &str| n[k].as_f64().unwrap_or(0.0) as f32;
            if n.is_object() && f("max") > 0.0 {
                m.spread = Some([f("min"), f("max"), f("mean"), f("stddev")]);
            }
        }
        if m.bands.is_empty() {
            continue;
        }
        let mut name = rd.text(&rec["displayName"]);
        if name.is_empty() {
            name = cls.clone();
        }
        raw.insert(cls.to_lowercase(), m.clone());
        out.insert(name, m);
    }
    // Refined materials with no quality data of their own keep the raw ore's (refining keeps quality).
    for i in rd.dc.records_of("ResourceType") {
        let cls = rd.dc.record_name(i).rsplit('.').next().unwrap_or("").to_lowercase();
        let rec = rd.dc.record(i, 1);
        let name = rd.text(&rec["displayName"]);
        if name.is_empty() || out.contains_key(&name) {
            continue;
        }
        if let Some(m) = raw.get(&format!("raw{cls}")) {
            out.insert(name, m.clone());
        }
    }
    out
}

/// Every string under an "entityClassName" key and every record a "_ref" points to, inside `v`.
fn class_names(v: &Value, names: &mut Vec<String>, refs: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if k == "entityClassName" {
                    if let Some(t) = x.as_str().filter(|t| !t.is_empty()) {
                        names.push(t.to_owned());
                    }
                } else if k == "_ref" {
                    if let Some(t) = x.as_str() {
                        refs.push(t.to_owned());
                    }
                } else {
                    class_names(x, names, refs);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| class_names(x, names, refs)),
        _ => {}
    }
}

fn rides(rd: &mut Reader) -> HashMap<String, (String, String)> {
    let mut seats: HashMap<String, Vec<String>> = HashMap::new();
    let mut vname: HashMap<String, String> = HashMap::new();
    let mut all_seats = Vec::new();
    for i in rd.dc.records_of("EntityClassDefinition") {
        let file = rd.dc.record_file(i).to_lowercase();
        let cls = rd.dc.record_name(i).split_once('.').map_or(String::new(), |x| x.1.to_lowercase());
        if cls.contains("seat") && cls.contains("_scitem_") && file.contains("/scitem/") {
            all_seats.push(cls.clone());
        }
        if !file.contains("entities/groundvehicles/") {
            continue;
        }
        let f = file.rsplit('/').next().unwrap_or("");
        if ["_ai_", "_ea_", "_pu_", "indestructible", "nocrimesagainst"].iter().any(|x| f.contains(x)) {
            continue;
        }
        let rec = rd.dc.record(i, 14);
        let (mut names, mut refs) = (Vec::new(), Vec::new());
        class_names(&rec, &mut names, &mut refs);
        for r in refs {
            if let Some(n) = rd.dc.find(&Value::String(r), 0).and_then(|x| x["_record"].as_str().map(str::to_owned)) {
                names.push(n.split_once('.').map_or(n.clone(), |x| x.1.to_owned()));
            }
        }
        let name = rd.labels.get(&format!("vehicle_name{cls}")).filter(|t| !is_empty_text(t)).cloned().unwrap_or_default();
        vname.insert(cls.clone(), name);
        for n in names {
            let n = n.to_lowercase();
            if n.contains("seat") && n.matches('_').count() >= 2 && !n.starts_with("seat_") {
                let v = seats.entry(n).or_default();
                if !v.contains(&cls) {
                    v.push(cls.clone());
                }
            }
        }
    }
    let label = |c: &str, vname: &HashMap<String, String>| vname.get(c).filter(|n| !n.is_empty()).cloned()
        .unwrap_or_else(|| { let (m, r) = c.split_once('_').unwrap_or((c, "")); format!("{} {}", m.to_uppercase(), spaced(&r.replace('_', " "))) });
    let mut out = HashMap::new();
    for (seat, mut v) in seats {
        // The vehicle the seat is named after, else the shortest of those sharing it (variants).
        let own: Vec<&String> = v.iter().filter(|x| seat.starts_with(&format!("{x}_"))).collect();
        let pick = match own.iter().max_by_key(|x| x.len()) {
            Some(x) => (*x).clone(),
            None => {
                v.sort_by_key(|x| x.len());
                v[0].clone()
            }
        };
        let name = label(&pick, &vname);
        out.insert(seat, (pick, name));
    }
    // Power suits aren't ground vehicles in the files: their driver seats, by name.
    for s in all_seats {
        if s.contains("atls") && s.ends_with("_seat_driver") {
            let veh = s.trim_end_matches("_scitem_seat_driver").trim_end_matches("_powersuit").to_owned();
            let name = rd.labels.get(&format!("vehicle_name{veh}")).filter(|t| !is_empty_text(t)).cloned()
                .unwrap_or_else(|| spaced(&veh.replace("argo_", "Argo ").replace('_', " ").to_uppercase().replace("ARGO ", "Argo ")));
            out.entry(s).or_insert((veh, name));
        }
    }
    out
}

/// A crafting blueprint's recipe.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Recipe {
    /// What it makes, by the game's name.
    pub name: String,
    pub minutes: f32,
    pub slots: Vec<Slot>,
}

/// One slot of a recipe (frame, conduit, case...) and the material it takes.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Slot {
    pub slot: String,
    pub material: String,
    /// SCU of a resource; 0 for an item.
    pub scu: f32,
    /// How many of an item; 0 for a resource.
    pub count: u32,
    pub min_quality: u32,
    pub effects: Vec<Effect>,
}

/// How a slot's material quality changes a stat of the result: the factor goes in a straight line
/// from `f0` at quality `q0` to `f1` at `q1`.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Effect {
    pub stat: String,
    /// How the game shows it: "pct" a % change, "neg" a % change the other way round (lower is
    /// better, like recoil), "x" the factor itself, "add" whole steps added (power pips).
    pub show: String,
    pub q0: f32,
    pub f0: f32,
    pub q1: f32,
    pub f1: f32,
}

fn recipe_effects(rd: &mut Reader, ctx: &Value) -> Vec<Effect> {
    let mut mods = Vec::new();
    objects_of(ctx, "CraftingGameplayPropertyModifierCommon", &mut mods);
    let mut out = Vec::new();
    for m in mods {
        let Some(def) = rd.dc.find(&m["gameplayPropertyRecord"], 1) else { continue };
        let mut stat = rd.text(&def["propertyName"]);
        if stat.is_empty() {
            stat = spaced(def["_record"].as_str().unwrap_or("").rsplit('.').next().unwrap_or("").trim_start_matches("GPP_")).replace('_', " ");
        }
        let t = def["displayTransformation"]["_type"].as_str().unwrap_or("");
        let show = if t.contains("Negated") { "neg" } else if t.contains("Percent") { "pct" } else { "x" };
        for r in m["valueRanges"].as_array().into_iter().flatten() {
            let f = |k: &str| r[k].as_f64().unwrap_or(0.0) as f32;
            // Most ranges scale the stat; "Additive" ones add whole steps (power pips: -1 / 0 / +1).
            let show = if r["_type"].as_str().unwrap_or("").contains("Additive") { "add" } else { show };
            out.push(Effect { stat: stat.clone(), show: show.to_owned(), q0: f("startQuality"), f0: f("modifierAtStart"), q1: f("endQuality"), f1: f("modifierAtEnd") });
        }
    }
    out
}

/// The slots under a recipe's cost: each Select with a name holds one material (resource or item).
fn recipe_slots(rd: &mut Reader, cost: &Value, inherited: &[Effect], out: &mut Vec<Slot>) {
    let ty = cost["_type"].as_str().unwrap_or("");
    let mut effects = inherited.to_vec();
    effects.extend(recipe_effects(rd, &cost["context"]));
    match ty {
        "CraftingCost_Select" => {
            let slot = rd.text(&cost["nameInfo"]["displayName"]);
            for o in cost["options"].as_array().cloned().unwrap_or_default() {
                let before = out.len();
                recipe_slots(rd, &o, &effects, out);
                for s in &mut out[before..] {
                    if s.slot.is_empty() {
                        s.slot = slot.clone();
                    }
                }
                // A choice of materials for one slot: keep the first (the others are alternatives).
                if o["_type"] != "CraftingCost_Select" && out.len() > before {
                    break;
                }
            }
        }
        "CraftingCost_Resource" => {
            let rt = rd.dc.find(&cost["resource"], 0).unwrap_or(Value::Null);
            let mut material = rd.text(&rt["displayName"]);
            if material.is_empty() {
                material = rt["_record"].as_str().unwrap_or("").rsplit('.').next().unwrap_or("").replace('_', " ");
            }
            out.push(Slot { slot: String::new(), material, scu: cost["quantity"]["standardCargoUnits"].as_f64().unwrap_or(0.0) as f32, count: 0,
                min_quality: cost["minQuality"].as_u64().unwrap_or(0) as u32, effects });
        }
        "CraftingCost_Item" => {
            let material = rd.item(&cost["entityClass"]).unwrap_or_default();
            out.push(Slot { slot: String::new(), material, scu: 0.0, count: cost["quantity"].as_u64().or_else(|| cost["count"].as_u64()).unwrap_or(1) as u32,
                min_quality: cost["minQuality"].as_u64().unwrap_or(0) as u32, effects });
        }
        _ => {}
    }
}

fn recipes(rd: &mut Reader) -> Vec<Recipe> {
    let mut out: Vec<Recipe> = Vec::new();
    for i in rd.dc.records_of("CraftingBlueprintRecord") {
        let rec = rd.dc.record(i, 16);
        let bp = &rec["blueprint"];
        if bp["processSpecificData"]["_type"] != "CraftingProcess_Creation" {
            continue;
        }
        let Some(name) = rd.item(&bp["processSpecificData"]["entityClass"]) else { continue };
        if name.contains('_') || out.iter().any(|r| r.name == name) {
            continue;
        }
        let Some(tier) = bp["tiers"].as_array().and_then(|t| t.first()).cloned() else { continue };
        let costs = &tier["recipe"]["costs"];
        let t = &costs["craftTime"];
        let minutes = (t["days"].as_f64().unwrap_or(0.0) * 1440.0 + t["hours"].as_f64().unwrap_or(0.0) * 60.0 + t["minutes"].as_f64().unwrap_or(0.0) + t["seconds"].as_f64().unwrap_or(0.0) / 60.0) as f32;
        let mut slots = Vec::new();
        recipe_slots(rd, &costs["mandatoryCost"], &[], &mut slots);
        if slots.is_empty() {
            continue;
        }
        out.push(Recipe { name, minutes, slots });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// One of Wikelo's trades.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct WikeloTrade {
    /// contract_key of its contract id, to match the contract you track.
    pub key: String,
    pub title: String,
    /// "Small items", "Vehicles"... (the generator it comes from).
    pub group: String,
    /// What to bring: (item, how many).
    pub wants: Vec<(String, u32)>,
    /// What you get (one of them when there are several).
    pub gives: Vec<String>,
}

/// Every object of `_type` `ty` inside `v`, depth first.
fn objects_of<'a>(v: &'a Value, ty: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(m) => {
            if m.get("_type").and_then(Value::as_str) == Some(ty) {
                out.push(v);
            }
            for x in m.values() {
                objects_of(x, ty, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| objects_of(x, ty, out)),
        _ => {}
    }
}

fn wikelo_trades(rd: &mut Reader) -> Vec<WikeloTrade> {
    let mut out = Vec::new();
    for g in rd.dc.records_of("ContractGenerator") {
        if !rd.dc.record_name(g).to_lowercase().contains("collector") {
            continue;
        }
        let rec = rd.dc.record(g, 12);
        for h in rec["generators"].as_array().cloned().unwrap_or_default() {
            if !released(&h) {
                continue;
            }
            let group = h["debugName"].as_str().unwrap_or("").trim_start_matches("TheCollector_").replace('_', " ");
            for c in h["contracts"].as_array().cloned().unwrap_or_default() {
                if !released(&c) {
                    continue;
                }
                let title = Reader::title_in(&c["paramOverrides"]).map(|t| rd.text(&Value::String(t.to_owned()))).unwrap_or_default();
                // The items: the contract's own list (its HaulingOverride) replaces its template's.
                let mut orders = Vec::new();
                objects_of(&c, "HaulingOrder_EntityClass", &mut orders);
                let tpl;
                if orders.is_empty() {
                    let Some(t) = rd.dc.find(&c["template"], 10) else { continue };
                    tpl = t;
                    objects_of(&tpl, "HaulingOrder_EntityClass", &mut orders);
                }
                let mut wants: Vec<(String, u32)> = Vec::new();
                for o in orders {
                    let n = o["minAmount"].as_u64().unwrap_or(1).max(1) as u32;
                    if let Some(name) = rd.item(&o["entityClass"]) {
                        match wants.iter_mut().find(|w| w.0 == name) {
                            Some(w) => w.1 += n,
                            None => wants.push((name, n)),
                        }
                    }
                }
                let mut awards = Vec::new();
                objects_of(&c["contractResults"], "ItemAwardEntityClass", &mut awards);
                objects_of(&c["contractResults"], "ContractResult_Item", &mut awards);
                let mut gives = Vec::new();
                for a in awards {
                    if let Some(mut name) = rd.item(&a["entityClass"]) {
                        // Ships have no item name: the game's vehicle name, else the class spaced out.
                        if name.contains('_') {
                            let low = name.to_lowercase();
                            name = rd.labels.get(&format!("vehicle_name{low}")).filter(|t| !is_empty_text(t)).cloned().unwrap_or_else(|| name.replace('_', " "));
                        }
                        if !gives.contains(&name) {
                            gives.push(name);
                        }
                    }
                }
                let id = c["id"].as_str().unwrap_or("");
                if title.is_empty() || wants.is_empty() || id.is_empty() {
                    continue;
                }
                out.push(WikeloTrade { key: contract_key(id), title, group: group.clone(), wants, gives });
            }
        }
    }
    out.sort_by(|a, b| (a.group.as_str(), a.title.as_str()).cmp(&(b.group.as_str(), b.title.as_str())));
    out
}


/// One thing that can be harvested on a body.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Harvest {
    /// 'S' ship mining, 'G' ground vehicle mining, 'F' mining by hand, 'W' salvage, 'P' plants and the rest.
    pub kind: char,
    pub name: String,
    /// 0 common, 1 uncommon, 2 rare, 3 epic, 4 legendary (from the preset's name; 0 when it doesn't say).
    pub rarity: u8,
    /// Its share of its group, in % (the game's relative probabilities).
    pub share: f32,
}

/// "HeartoftheWoods" -> "Heart of the Woods", "SunsetBerry" -> "Sunset Berry".
fn spaced(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && c.is_uppercase() {
            out.push(' ');
        }
        out.push(c);
    }
    out.replace("ofthe ", " of the ").replace("andthe ", " and the ")
}

/// What a body's HarvestableProviderPreset record holds, by group.
fn harvest_of(rd: &mut Reader, rec: &Value) -> Vec<Harvest> {
    let mut out: Vec<Harvest> = Vec::new();
    for g in rec["harvestableGroups"].as_array().cloned().unwrap_or_default() {
        let gn = g["groupName"].as_str().unwrap_or("").to_lowercase();
        let kind = if gn.contains("salvage") || gn.contains("derelict") || gn.contains("wreck") {
            'W'
        } else if gn.contains("spaceship") || gn.contains("ship_mine") {
            'S'
        } else if gn.contains("groundvehicle") {
            'G'
        } else if gn.contains("fps") {
            'F'
        } else {
            'P'
        };
        let mut items: Vec<Harvest> = Vec::new();
        for h in g["harvestables"].as_array().cloned().unwrap_or_default() {
            let p = h["relativeProbability"].as_f64().unwrap_or(0.0) as f32;
            if p <= 0.0 {
                continue;
            }
            let Some(hp) = rd.dc.find(&h["harvestable"], 1) else { continue };
            let pname = hp["_record"].as_str().unwrap_or("").split_once('.').map_or("", |x| x.1).to_owned();
            let low = pname.to_lowercase();
            if low.contains("test") || low.contains("debug") {
                continue;
            }
            let rarity = ["_common_", "_uncommon_", "_rare_", "_epic_", "_legendary_"].iter().position(|r| low.contains(r)).unwrap_or(0) as u8;
            // The game's name for what it gives, else the preset's last word, spaced out.
            let mut name = String::new();
            if kind == 'P' || kind == 'W' {
                name = rd.item(&hp["entityClass"]).unwrap_or_default();
                if name.contains('_') {
                    name.clear();
                }
            }
            if name.is_empty() {
                name = spaced(pname.rsplit('_').next().unwrap_or(&pname));
            }
            match items.iter_mut().find(|x| x.name == name) {
                Some(x) => x.share += p,
                None => items.push(Harvest { kind, name, rarity, share: p }),
            }
        }
        let total: f32 = items.iter().map(|x| x.share).sum();
        if total > 0.0 {
            for x in &mut items {
                x.share = x.share * 100.0 / total;
            }
        }
        items.sort_by(|a, b| b.share.partial_cmp(&a.share).unwrap_or(std::cmp::Ordering::Equal));
        // A body can have two groups of the same kind: merge them.
        for x in items {
            match out.iter_mut().find(|y| y.kind == x.kind && y.name == x.name) {
                Some(y) => y.share = y.share.max(x.share),
                None => out.push(x),
            }
        }
    }
    out
}

/// One line per kind for a panel: "Iron 33 Ice 33 Quantainium 2*" (share in %, * rare or
/// better), cut to fit in 63 bytes. Plants are a plain list ("Pitambu, Prota, Degnous*", * for
/// the scarce ones); 'P' falls back to salvage, which starts with '!': "!Wreckage, derelict ships".
pub fn harvest_line(list: &[Harvest], kind: char) -> String {
    let mut s = String::new();
    let plants = kind == 'P';
    if plants && !list.iter().any(|h| h.kind == 'P') {
        if list.iter().any(|h| h.kind == 'W') {
            let ships = list.iter().any(|h| h.kind == 'W' && h.name != "Wreckage");
            return if ships { "!Wreckage, derelict ships".to_owned() } else { "!Wreckage".to_owned() };
        }
        return s;
    }
    for h in list.iter().filter(|h| h.kind == kind) {
        let item = if plants {
            format!("{}{}{}", if s.is_empty() { "" } else { ", " }, h.name, if h.share < 5.0 { "*" } else { "" })
        } else {
            let pct = if h.share >= 1.0 { format!("{:.0}", h.share) } else { "<1".to_owned() };
            format!("{}{} {pct}{}", if s.is_empty() { "" } else { " " }, h.name, if h.rarity >= 2 { "*" } else { "" })
        };
        if s.len() + item.len() > 63 {
            break;
        }
        s.push_str(&item);
    }
    s
}

/// A contract's difficulty and terms, from its definition.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct ContractInfo {
    /// 1-5: the average of the game's four difficulty scales (knowledge, skill, load, risk).
    pub stars: u8,
    pub buy_in: i64,
    /// The game's own estimate of the time it takes, minutes.
    pub minutes: f32,
    /// Reputation gained on completing it (0 if none or not known).
    pub rep: i32,
    /// The contract's description as the game writes it, places as [Location] and the like.
    #[serde(default)]
    pub brief: String,
    /// Who you'll meet: "Juggernaut (Target)|1", "Target ship, criminal, rating 5|1", "Defenders,
    /// criminal, rating 4|1-2".
    #[serde(default)]
    pub enemies: Vec<String>,
    /// Marked illegal (the game's Illegal flag, else its template's).
    #[serde(default)]
    pub illegal: bool,
    /// Can be shared with your party (its template's setting).
    #[serde(default)]
    pub shareable: bool,
    /// The contracts completing it opens (they need a tag it gives), by title.
    #[serde(default)]
    pub opens: Vec<String>,
}

/// "~mission(Location|Address)" and "~mission(Location)" -> "[Location]".
pub fn brief_text(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("~mission(") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 9..];
        let Some(j) = after.find(')') else {
            rest = after;
            break;
        };
        let name = after[..j].split('|').next().unwrap_or("").trim();
        out.push('[');
        out.push_str(if name.is_empty() { "place" } else { name });
        out.push(']');
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    // The game's markup (<EM4>…</EM4>), line breaks, and the bounty notices' rows of dashes.
    let mut plain = String::new();
    let mut in_tag = false;
    for ch in out.replace("\\n", " ").replace("\n", " ").chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => plain.push(ch),
            _ => {}
        }
    }
    plain.split_whitespace().filter(|w| !(w.len() >= 3 && w.chars().all(|c| c == '-'))).collect::<Vec<_>>().join(" ")
}
/// A spawn group's tags, read the way a player would say them: role, faction, combat rating.
fn ship_label(names: &[String]) -> String {
    const ROLES: [&str; 8] = ["Target", "Defenders", "Reinforcement", "Reinforcements", "Escort", "Ambush", "Attackers", "Wave"];
    const FACTIONS: [&str; 6] = ["Criminal", "Pirate", "Vanduul", "Lawful", "Security", "Outlaw"];
    let mut parts: Vec<String> = Vec::new();
    if let Some(r) = names.iter().find(|n| ROLES.iter().any(|r| r.eq_ignore_ascii_case(n))) {
        parts.push(if r == "Target" { "Target ship".to_owned() } else { r.clone() });
    }
    if let Some(f) = names.iter().find(|n| FACTIONS.iter().any(|f| f.eq_ignore_ascii_case(n))) {
        parts.push(f.to_lowercase());
    }
    // The game spells it "CombatRaiting".
    if let Some(n) = names.iter().find_map(|n| n.strip_prefix("CombatRaiting").or_else(|| n.strip_prefix("CombatRating")).and_then(|d| d.parse::<u8>().ok())) {
        parts.push(format!("rating {n}"));
    }
    if parts.is_empty() {
        // Nothing that says who they are (a salvage contract's wrecks): not enemies.
        return String::new();
    }
    if !names.iter().any(|n| ROLES.iter().any(|r| r.eq_ignore_ascii_case(n))) {
        parts.insert(0, "Ships".to_owned());
    }
    parts.join(", ")
}

fn count_text(lo: i64, hi: i64) -> String {
    if hi > lo { format!("{lo}-{hi}") } else { format!("{lo}") }
}

/// "Routine_light_work_3" -> 3.
fn scale_of(v: &Value) -> Option<u8> {
    v.as_str()?.rsplit('_').next()?.parse().ok().filter(|n: &u8| (1..=5).contains(n))
}

/// A contract id as 32 lowercase hex digits, as the game's data file has it. The telemetry and
/// Game.log write the same id the usual way, with dashes: there each half's bytes run backwards
/// ("f128a86a-5667-4c7b-aab0-c6d982037eb1" is "7b4c67566aa828f1b17e0382d9c6b0aa").
pub fn contract_key(id: &str) -> String {
    let hex: String = id.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>().to_lowercase();
    if !id.contains('-') || hex.len() != 32 {
        return hex;
    }
    [&hex[..16], &hex[16..]].iter().flat_map(|half| (0..8).rev().map(move |i| &half[i * 2..i * 2 + 2])).collect()
}

#[cfg(test)]
#[test]
fn a_contract_id_from_the_game_finds_its_data() {
    // Rayari_Intro, as Game.log and as Data.p4k have it.
    assert_eq!(contract_key("f128a86a-5667-4c7b-aab0-c6d982037eb1"), "7b4c67566aa828f1b17e0382d9c6b0aa");
    assert_eq!(contract_key("7b4c67566aa828f1b17e0382d9c6b0aa"), "7b4c67566aa828f1b17e0382d9c6b0aa");
    assert_eq!(contract_key("{F128A86A-5667-4C7B-AAB0-C6D982037EB1}"), "7b4c67566aa828f1b17e0382d9c6b0aa");
}

/// Where a vehicle's model and animations are in Data.p4k (paths as the game writes them).
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct VehicleFiles {
    pub cga: String,
    /// The Mannequin animation list, relative to Animations/Mannequin/ADB/.
    pub adb: String,
    /// Landing gear fitted as separate parts: (the port on the ship, its model, its animation list).
    pub gear: Vec<(String, String, String)>,
    /// Power segments: the plants' output and each column's share (from the default loadout).
    #[serde(default)]
    pub power: Option<PowerSum>,
    /// The ship's own power columns, as its power screen lays them out: "W4|E4|S2|C2|…" (power_columns).
    #[serde(default)]
    pub power_cols: String,
    /// The game's name for the ship.
    #[serde(default)]
    pub name: String,
    /// Its fitted components, from the default loadout: (port, part class), nested ports as
    /// "parent/child" (a gun on a mount, missiles on a rack). Only the kinds in `parts`.
    #[serde(default)]
    pub slots: Vec<(String, String)>,
}

/// The component kinds the loadout lab knows.
pub const PART_KINDS: &[&str] = &["PowerPlant", "Cooler", "Shield", "QuantumDrive", "Radar", "WeaponGun", "MissileLauncher", "Missile", "LifeSupportGenerator"];

/// One ship component, from its record: size and grade, and what it makes, draws and gives off.
/// Power is in the ship's power segments; coolant in the game's units per second; signatures are
/// the game's nominal EM and IR figures.
#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PartStats {
    pub kind: String,
    pub name: String,
    pub maker: String,
    pub size: u8,
    pub grade: u8,
    #[serde(default)]
    pub power_gen: f64,
    #[serde(default)]
    pub power_draw: f64,
    #[serde(default)]
    pub coolant: f64,
    #[serde(default)]
    pub em: f64,
    #[serde(default)]
    pub ir: f64,
    #[serde(default)]
    pub shield_hp: f64,
    #[serde(default)]
    pub shield_regen: f64,
    /// Quantum drive: m/s, spool seconds, and the game's fuel requirement figure.
    #[serde(default)]
    pub qd_speed: f64,
    #[serde(default)]
    pub qd_spool: f64,
    #[serde(default)]
    pub qd_fuel: f64,
}

/// A component's stats from its record (depth enough for its components' values).
fn part_stats(rd: &mut Reader, rec: &Value) -> Option<PartStats> {
    let mut p = PartStats::default();
    for c in rec["Components"].as_array().into_iter().flatten() {
        match c["_type"].as_str() {
            Some("SAttachableComponentParams") => {
                let a = &c["AttachDef"];
                p.kind = a["Type"].as_str().unwrap_or("").to_owned();
                p.size = a["Size"].as_u64().unwrap_or(0).min(20) as u8;
                p.grade = a["Grade"].as_u64().unwrap_or(0).min(9) as u8;
                p.name = rd.text(&a["Localization"]["Name"]);
                if let Some(m) = rd.dc.find(&a["Manufacturer"], 3) {
                    p.maker = rd.text(&m["Localization"]["Name"]);
                    if p.maker.is_empty() {
                        p.maker = m["Code"].as_str().unwrap_or("").to_owned();
                    }
                }
            }
            Some("ItemResourceComponentParams") => {
                // The busiest state (usually "Online"): the most it makes, draws and gives off.
                for st in c["states"].as_array().into_iter().flatten() {
                    let (mut gen, mut draw, mut cool) = (0.0f64, 0.0f64, 0.0f64);
                    for d in st["deltas"].as_array().into_iter().flatten() {
                        let amount = |a: &Value| a["resourceAmountPerSecond"]["units"].as_f64().or_else(|| a["resourceAmountPerSecond"]["standardResourceUnits"].as_f64()).unwrap_or(0.0);
                        for (key, side) in [("generation", true), ("consumption", false)] {
                            let a = &d[key];
                            match (a["resource"].as_str(), side) {
                                (Some("Power"), true) => gen += amount(a),
                                (Some("Power"), false) => draw += amount(a),
                                (Some("Coolant"), true) => cool += amount(a),
                                _ => {}
                            }
                        }
                    }
                    p.power_gen = p.power_gen.max(gen);
                    p.power_draw = p.power_draw.max(draw);
                    p.coolant = p.coolant.max(cool);
                    let sig = &st["signatureParams"];
                    p.em = p.em.max(sig["EMSignature"]["nominalSignature"].as_f64().unwrap_or(0.0));
                    p.ir = p.ir.max(sig["IRSignature"]["nominalSignature"].as_f64().unwrap_or(0.0));
                }
            }
            Some("SCItemShieldGeneratorParams") => {
                p.shield_hp = c["MaxShieldHealth"].as_f64().unwrap_or(0.0);
                p.shield_regen = c["MaxShieldRegen"].as_f64().unwrap_or(0.0);
            }
            Some("SCItemQuantumDriveParams") => {
                p.qd_fuel = c["quantumFuelRequirement"].as_f64().unwrap_or(0.0);
                p.qd_speed = c["params"]["driveSpeed"].as_f64().unwrap_or(0.0);
                p.qd_spool = c["params"]["spoolUpTime"].as_f64().unwrap_or(0.0);
            }
            _ => {}
        }
    }
    (PART_KINDS.contains(&p.kind.as_str()) && !p.name.is_empty() && p.size > 0).then_some(p)
}

/// A ship's fitted components (of the lab's kinds), walking nested ports: (port path, class).
fn ship_slots(rd: &mut Reader, ship: &Value, parts: &HashMap<String, PartStats>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack: Vec<(String, Value)> = Vec::new();
    for c in ship["Components"].as_array().into_iter().flatten() {
        if c["_type"] == "SEntityComponentDefaultLoadoutParams" {
            for e in c["loadout"]["entries"].as_array().into_iter().flatten() {
                stack.push((String::new(), e.clone()));
            }
        }
    }
    let mut seen = 0;
    while let Some((parent, e)) = stack.pop() {
        seen += 1;
        if seen > 600 {
            break;
        }
        let port = e["itemPortName"].as_str().unwrap_or("").to_owned();
        let path = if parent.is_empty() { port } else { format!("{parent}/{port}") };
        for k in e["loadout"]["entries"].as_array().into_iter().flatten() {
            stack.push((path.clone(), k.clone()));
        }
        let class = match rd.dc.find(&e["entityClassReference"], 0) {
            Some(r) => r["_record"].as_str().unwrap_or("").trim_start_matches("EntityClassDefinition.").to_lowercase(),
            None => e["entityClassName"].as_str().unwrap_or("").to_lowercase(),
        };
        if parts.contains_key(&class) {
            out.push((path, class));
        }
    }
    out.sort();
    out
}

/// The model (.cga) and animation list of an entity record, from its components.
fn geometry_of(rec: &Value) -> (String, String) {
    let mut cga = String::new();
    let mut adb = String::new();
    for c in rec["Components"].as_array().into_iter().flatten() {
        match c["_type"].as_str() {
            Some("SGeometryResourceParams") => {
                if let Some(p) = c["Geometry"]["Geometry"]["Geometry"]["path"].as_str() {
                    cga = p.replace('\\', "/");
                }
            }
            Some("SAnimationControllerParams") => {
                if let Some(p) = c["AnimationDatabase"].as_str() {
                    adb = p.replace('\\', "/");
                }
            }
            _ => {}
        }
    }
    (cga, adb)
}

/// global.ini: "key=value" lines; keys lowercase, without a ",P" suffix.
pub fn parse_ini(text: &str) -> HashMap<String, String> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            let k = k.split(',').next()?.trim().to_lowercase();
            (!k.is_empty()).then(|| (k, v.trim().to_owned()))
        })
        .collect()
}

struct Reader<'a> {
    dc: &'a mut DataCore,
    labels: &'a HashMap<String, String>,
    items: HashMap<String, Option<String>>,
    pools: HashMap<String, Vec<(String, f32)>>,
    names: HashMap<String, String>,
}

/// "~mission(Location)" placeholders kept; empty or placeholder texts are "".
fn is_empty_text(s: &str) -> bool {
    let t = s.trim();
    t.is_empty() || (t.starts_with("<=") && t.ends_with("=>")) || t.to_lowercase().starts_with("@loc_") || t.to_lowercase().starts_with("loc_")
}

impl Reader<'_> {
    fn text(&self, key: &Value) -> String {
        let Some(k) = key.as_str().map(str::trim).filter(|k| !k.is_empty()) else { return String::new() };
        let s = match self.labels.get(&k.trim_start_matches('@').to_lowercase()) {
            Some(v) => v.clone(),
            None if k.starts_with('@') => String::new(),
            None => k.to_owned(),
        };
        if is_empty_text(&s) {
            String::new()
        } else {
            s
        }
    }

    /// An item's in-game name: SAttachableComponentParams.AttachDef.Localization.Name, else the
    /// item_Name<class> text, else the class.
    fn item(&mut self, r: &Value) -> Option<String> {
        let id = ref_id(r)?.to_owned();
        if let Some(v) = self.items.get(&id) {
            return v.clone();
        }
        let rec = self.dc.find(r, 0);
        let out = rec.map(|rec| {
            let cls = rec["_record"].as_str().unwrap_or("").split_once('.').map_or("", |x| x.1).to_owned();
            let mut name = String::new();
            if let (Some(comps), Some(&si)) = (rec["Components"].as_array(), self.dc.struct_index.get("SAttachableComponentParams")) {
                if let Some(inst) = comps.iter().find(|c| c["_ptr"] == "SAttachableComponentParams").and_then(|c| c["_inst"].as_u64()) {
                    let a = self.dc.instance(si, inst as usize, 3);
                    name = self.text(&a["AttachDef"]["Localization"]["Name"]);
                }
            }
            if name.is_empty() {
                name = self.labels.get(&format!("item_name{}", cls.to_lowercase())).or_else(|| self.labels.get(&format!("item_name_{}", cls.to_lowercase()))).cloned().unwrap_or_default();
            }
            if !name.is_empty() {
                self.names.insert(cls.to_lowercase(), name.clone());
            }
            if name.is_empty() {
                cls
            } else {
                name
            }
        });
        self.items.insert(id, out.clone());
        out
    }

    /// The item a blueprint makes, by name.
    fn blueprint(&mut self, r: &Value) -> Option<String> {
        let rec = self.dc.find(r, 3)?;
        let p = &rec["blueprint"]["processSpecificData"];
        (p["_type"] == "CraftingProcess_Creation").then(|| self.item(&p["entityClass"])).flatten()
    }

    fn pool(&mut self, r: &Value) -> Vec<(String, f32)> {
        let Some(id) = ref_id(r).map(str::to_owned) else { return Vec::new() };
        if let Some(p) = self.pools.get(&id) {
            return p.clone();
        }
        let rec = self.dc.find(r, 2).unwrap_or(Value::Null);
        let mut out = Vec::new();
        for e in rec["blueprintRewards"].as_array().into_iter().flatten() {
            if let Some(name) = self.blueprint(&e["blueprintRecord"]) {
                out.push((name, e["weight"].as_f64().unwrap_or(1.0) as f32));
            }
        }
        self.pools.insert(id, out.clone());
        out
    }

    fn tag_name(&mut self, r: &Value, cache: &mut HashMap<String, String>) -> String {
        let Some(id) = ref_id(r).map(str::to_owned) else { return String::new() };
        if let Some(n) = cache.get(&id) {
            return n.clone();
        }
        let n = self.dc.find(r, 1).and_then(|t| t["tagName"].as_str().map(str::to_owned)).unwrap_or_default();
        cache.insert(id, n.clone());
        n
    }

    /// The enemies a contract spawns: its NPC groups by their names, its ship groups by their tags.
    fn enemies_in(&mut self, c: &Value, cache: &mut HashMap<String, String>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut stack = vec![c];
        while let Some(v) = stack.pop() {
            match v {
                Value::Object(m) => {
                    match m.get("_type").and_then(Value::as_str) {
                        Some("SpawnDescription_NPC_Group") => {
                            let name = m.get("Name").and_then(Value::as_str).unwrap_or("").trim();
                            // "Juggernaut (Target) x 1": the count from the name, else the group size.
                            let (label, count) = match name.rsplit_once(" x ") {
                                Some((l, n)) if n.trim().parse::<u32>().is_ok() => (l.trim().to_owned(), n.trim().to_owned()),
                                _ => {
                                    let a = &m.get("options").and_then(|o| o.get(0)).map(|o| &o["autoSpawnSettings"]).cloned().unwrap_or(Value::Null);
                                    let lo = a["minGroupSize"].as_i64().unwrap_or(1).max(1) * a["maxSpawns"].as_i64().unwrap_or(1).max(1);
                                    let hi = a["maxGroupSize"].as_i64().unwrap_or(1).max(1) * a["maxSpawns"].as_i64().unwrap_or(1).max(1);
                                    (name.to_owned(), count_text(lo, hi))
                                }
                            };
                            if !label.is_empty() {
                                out.push(format!("{label}|{count}"));
                            }
                            continue;
                        }
                        Some("SpawnDescription_ShipOptions") => {
                            let opts = m.get("options").and_then(Value::as_array).cloned().unwrap_or_default();
                            let (mut lo, mut hi) = (i64::MAX, 0i64);
                            let mut names: Vec<String> = Vec::new();
                            for o in &opts {
                                let n = o["concurrentAmount"].as_i64().unwrap_or(1).max(1);
                                lo = lo.min(n);
                                hi = hi.max(n);
                                if names.is_empty() {
                                    for t in o["tags"]["tags"].as_array().into_iter().flatten() {
                                        let tn = self.tag_name(t, cache);
                                        if !tn.is_empty() {
                                            names.push(tn);
                                        }
                                    }
                                }
                            }
                            let label = ship_label(&names);
                            if !opts.is_empty() && !label.is_empty() {
                                out.push(format!("{label}|{}", count_text(lo, hi)));
                            }
                            continue;
                        }
                        _ => {}
                    }
                    stack.extend(m.values());
                }
                Value::Array(a) => stack.extend(a.iter()),
                _ => {}
            }
        }
        // One line per kind of enemy, its counts across waves as a range ("Target ship, criminal|1-3").
        let mut merged: Vec<(String, i64, i64)> = Vec::new();
        for l in out {
            let (label, count) = l.rsplit_once('|').unwrap_or((l.as_str(), "1"));
            let (a, b) = count.split_once('-').unwrap_or((count, count));
            let (a, b) = (a.parse::<i64>().unwrap_or(1), b.parse::<i64>().unwrap_or(1));
            match merged.iter_mut().find(|m| m.0 == label) {
                Some(m) => {
                    m.1 = m.1.min(a);
                    m.2 = m.2.max(b);
                }
                None => merged.push((label.to_owned(), a, b)),
            }
        }
        merged.truncate(6);
        merged.into_iter().map(|(l, a, b)| format!("{l}|{}", count_text(a, b))).collect()
    }

    fn param_in<'a>(params: &'a Value, name: &str) -> Option<&'a str> {
        params["stringParamOverrides"].as_array()?.iter().find(|p| p["param"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(name))).and_then(|p| p["value"].as_str())
    }

    fn title_in(params: &Value) -> Option<&str> {
        params["stringParamOverrides"].as_array()?.iter().find(|p| p["param"].as_str().is_some_and(|x| x.eq_ignore_ascii_case("title"))).and_then(|p| p["value"].as_str())
    }

    fn display_title(&mut self, template: &Value) -> String {
        let Some(t) = self.dc.find(template, 2) else { return String::new() };
        for x in t["contractDisplayInfo"]["displayString"].as_array().into_iter().flatten() {
            let s = self.text(x);
            if !s.is_empty() {
                return s;
            }
        }
        String::new()
    }
}

/// Contracts inside a handler: its contract lists and the subContracts in those.
fn contracts_in<'v>(v: &'v Value, out: &mut Vec<&'v Value>) {
    match v {
        Value::Object(m) => {
            if m.get("_type").and_then(Value::as_str).is_some_and(|t| CONTRACT_TYPES.contains(&t)) {
                out.push(v);
                for s in m.get("subContracts").and_then(Value::as_array).into_iter().flatten() {
                    contracts_in(s, out);
                }
                return;
            }
            for (k, x) in m {
                if k != "defaultAvailability" && k != "contractParams" && (x.is_object() || x.is_array()) {
                    contracts_in(x, out);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| contracts_in(x, out)),
        _ => {}
    }
}

fn released(v: &Value) -> bool {
    !(v["notForRelease"].as_bool().unwrap_or(false) || v["workInProgress"].as_bool().unwrap_or(false))
}

/// Reads everything StarScreen uses from the database and the texts.
pub fn extract(dcb: Vec<u8>, ini: &str, key: &str) -> Result<GameData> {
    let labels = parse_ini(ini);
    let mut dc = DataCore::new(dcb)?;
    let mut rd = Reader { dc: &mut dc, labels: &labels, items: HashMap::new(), pools: HashMap::new(), names: HashMap::new() };
    let mut gd = GameData { version: VERSION, key: key.to_owned(), ..Default::default() };

    // The star map's places, by record.
    for i in rd.dc.records_of("StarMapObject") {
        let rec = rd.dc.record(i, 1);
        let label = rd.text(&rec["name"]);
        if !label.is_empty() {
            gd.places.insert(rd.dc.record_id(i).to_lowercase(), (rd.dc.record_name(i), label));
        }
    }

    // Contracts and the blueprints they pay.
    let mut seen = HashSet::new();
    let mut tags: HashMap<String, String> = HashMap::new();
    // (contract, title, tags completing it gives, tags it needs), for chains.
    let mut links: Vec<(String, String, Vec<String>, Vec<String>)> = Vec::new();
    for g in rd.dc.records_of("ContractGenerator") {
        let rec = rd.dc.record(g, 14);
        for h in rec["generators"].as_array().into_iter().flatten() {
            if !h.is_object() || !released(h) {
                continue;
            }
            let inherited = Reader::title_in(&h["contractParams"]).map(str::to_owned).unwrap_or_default();
            let mut found = Vec::new();
            contracts_in(h, &mut found);
            for c in found {
                if !released(c) {
                    continue;
                }
                let id = c["id"].as_str().map(str::to_owned).unwrap_or_else(|| format!("{g}/{}", c["debugName"]));
                if !seen.insert(id.clone()) {
                    continue;
                }
                {
                    // Its difficulty and terms, for the mission page.
                    let res = &c["contractResults"];
                    let d = &res["difficulty"];
                    let scales: Vec<u8> = ["gameKnowledge", "mechanicalSkill", "mentalLoad", "riskOfLoss"].iter().filter_map(|k| scale_of(&d[*k])).collect();
                    let stars = if scales.is_empty() { 0 } else { ((scales.iter().map(|&x| x as f32).sum::<f32>() / scales.len() as f32).round()) as u8 };
                    let mut rep = 0;
                    for r in res["contractResults"].as_array().into_iter().flatten() {
                        if r["_type"] == "ContractResult_LegacyReputation" && r["missionResults"].as_array().and_then(|a| a.first()).is_some_and(|x| x == true) {
                            if let Some(v) = rd.dc.find(&r["contractResultReputationAmounts"]["reward"], 2) {
                                rep = v["reputationAmount"].as_i64().unwrap_or(0) as i32;
                                break;
                            }
                        }
                    }
                    // Its brief: the contract's own description, else the one its generator gives.
                    let desc = Reader::param_in(&c["paramOverrides"], "Description").or_else(|| Reader::param_in(&h["contractParams"], "Description")).map(str::to_owned);
                    let brief = desc.map(|d| brief_text(&rd.text(&Value::String(d)))).unwrap_or_default();
                    let enemies = rd.enemies_in(c, &mut tags);
                    // Legal or not, and shareable: the contract's own flag, its generator's, its template's.
                    let bool_in = |v: &Value, name: &str| v["boolParamOverrides"].as_array().and_then(|a| a.iter().find(|p| p["param"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(name)))).and_then(|p| p["value"].as_bool());
                    let tpl = rd.dc.find(&c["template"], 4);
                    let illegal = bool_in(&c["paramOverrides"], "Illegal")
                        .or_else(|| bool_in(&h["contractParams"], "Illegal"))
                        .or_else(|| tpl.as_ref().and_then(|t| t["contractDisplayInfo"]["illegal"].as_bool()))
                        .unwrap_or(false);
                    let shareable = tpl.as_ref().and_then(|t| t["contractClass"]["additionalParams"]["canBeShared"].as_bool()).unwrap_or(false);
                    // For "opens up": the tags completing it gives, the tags it needs, and its title.
                    let mut gives: Vec<String> = Vec::new();
                    for r in res["contractResults"].as_array().into_iter().flatten() {
                        if r["_type"] == "ContractResult_CompletionTags" && r["missionResults"].as_array().and_then(|a| a.first()).is_none_or(|x| x == true) {
                            for t in r["completionTags"].as_array().into_iter().flatten() {
                                if let Some(id) = ref_id(&t["tag"]) {
                                    gives.push(id.to_owned());
                                }
                            }
                        }
                    }
                    let mut needs: Vec<String> = Vec::new();
                    let mut pst = vec![&c["additionalPrerequisites"]];
                    while let Some(v) = pst.pop() {
                        match v {
                            Value::Object(m) => {
                                if m.get("_type").and_then(Value::as_str) == Some("ContractPrerequisite_CompletedContractTags") {
                                    for t in m.get("requiredCompletedContractTags").map(|x| &x["tags"]).and_then(Value::as_array).into_iter().flatten() {
                                        if let Some(id) = ref_id(t) {
                                            needs.push(id.to_owned());
                                        }
                                    }
                                } else {
                                    pst.extend(m.values());
                                }
                            }
                            Value::Array(a) => pst.extend(a.iter()),
                            _ => {}
                        }
                    }
                    let own_t = Reader::title_in(&c["paramOverrides"]).map(|t| rd.text(&Value::String(t.to_owned()))).unwrap_or_default();
                    let mut ctitle = if own_t.is_empty() { rd.text(&Value::String(inherited.clone())) } else { own_t };
                    if ctitle.is_empty() {
                        ctitle = rd.display_title(&c["template"]);
                    }
                    links.push((contract_key(&id), brief_text(&ctitle), gives, needs));
                    let info = ContractInfo { stars, buy_in: res["contractBuyInAmount"].as_i64().unwrap_or(0), minutes: res["timeToComplete"].as_f64().unwrap_or(0.0) as f32, rep, brief, enemies, illegal, shareable, opens: Vec::new() };
                    if info.stars > 0 || info.buy_in > 0 || info.rep != 0 || !info.brief.is_empty() || !info.enemies.is_empty() || info.illegal || info.shareable {
                        gd.contract_info.insert(contract_key(&id), info);
                    }
                }
                let mut pools = Vec::new();
                for r in c["contractResults"]["contractResults"].as_array().into_iter().flatten() {
                    // Paid when it fails or is abandoned, not when completed.
                    if r["missionResults"].as_array().and_then(|a| a.first()).is_some_and(|x| x == false) {
                        continue;
                    }
                    if r["_type"] == "BlueprintRewards" {
                        let items = rd.pool(&r["blueprintPool"]);
                        if !items.is_empty() {
                            pools.push(Pool { chance: r["chance"].as_f64().unwrap_or(1.0) as f32, items });
                        }
                    }
                }
                if pools.is_empty() {
                    continue;
                }
                let own = Reader::title_in(&c["paramOverrides"]).map(|t| rd.text(&Value::String(t.to_owned()))).unwrap_or_default();
                let mut title = if own.is_empty() { rd.text(&Value::String(inherited.clone())) } else { own };
                if title.is_empty() {
                    title = rd.display_title(&c["template"]);
                }
                let alt: Vec<String> = c["subContracts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|s| !s["_type"].as_str().is_some_and(|t| CONTRACT_TYPES.contains(&t)))
                    .filter_map(|s| Reader::title_in(s).map(|t| rd.text(&Value::String(t.to_owned()))))
                    .filter(|t| !t.is_empty() && *t != title)
                    .collect();
                if !title.is_empty() || !alt.is_empty() {
                    gd.contracts.push(Contract { title, alt, pools });
                }
            }
        }
    }

    // Every blueprint that makes an item.
    let mut bps = std::collections::BTreeSet::new();
    for i in rd.dc.records_of("CraftingBlueprintRecord") {
        let rec = rd.dc.record(i, 3);
        let p = &rec["blueprint"]["processSpecificData"];
        if p["_type"] == "CraftingProcess_Creation" {
            if let Some(n) = rd.item(&p["entityClass"]) {
                bps.insert(n);
            }
        }
    }
    gd.blueprints = bps.into_iter().collect();

    // Rocks: deposits, their minerals and odds.
    let mut minerals: HashMap<String, String> = HashMap::new();
    for i in rd.dc.records_of("MineableComposition") {
        let rec = rd.dc.record(i, 3);
        let class = rec["_record"].as_str().unwrap_or("").split_once('.').map_or("", |x| x.1).to_owned();
        let low = class.to_lowercase();
        if low.contains("test") || low.contains("template") || low.contains("debug") {
            continue;
        }
        let mut parts = Vec::new();
        for p in rec["compositionArray"].as_array().into_iter().flatten() {
            let Some(eid) = ref_id(&p["mineableElement"]).map(str::to_owned) else { continue };
            let name = match minerals.get(&eid) {
                Some(n) => n.clone(),
                None => {
                    let el = rd.dc.find(&p["mineableElement"], 1).unwrap_or(Value::Null);
                    let rt = rd.dc.find(&el["resourceType"], 0).unwrap_or(Value::Null);
                    let mut n = rd.text(&rt["displayName"]);
                    if n.is_empty() {
                        n = el["_record"].as_str().unwrap_or("").split_once('.').map_or("", |x| x.1).replace('_', " ");
                    }
                    minerals.insert(eid, n.clone());
                    n
                }
            };
            let f = |k: &str| p[k].as_f64().unwrap_or(0.0) as f32;
            parts.push(Part { mineral: name, min: f("minPercentage"), max: f("maxPercentage"), chance: f("probability") });
        }
        if !parts.is_empty() {
            let name = rd.text(&rec["depositName"]);
            gd.deposits.push(Deposit { class, name, parts });
        }
    }
    // What can be harvested on each body ("HPP_Stanton4" is microTech's).
    for i in rd.dc.records_of("HarvestableProviderPreset") {
        let nm = rd.dc.record_name(i);
        let Some(code) = nm.split_once(".HPP_").map(|x| x.1.to_lowercase()) else { continue };
        let rec = rd.dc.record(i, 3);
        let list = harvest_of(&mut rd, &rec);
        if !list.is_empty() {
            gd.harvest.insert(code, list);
        }
    }
    gd.wikelo = wikelo_trades(&mut rd);
    gd.recipes = recipes(&mut rd);
    gd.rides = rides(&mut rd);
    gd.materials = materials(&mut rd);
    gd.vtol_thrusters = vtol_ships(&mut rd);
    // The ships' mining constants (the newest "Ship" set, else the plain one).
    let globals: Vec<(String, usize)> = rd.dc.records_of("MiningGlobalParams").into_iter().map(|i| (rd.dc.record_name(i), i)).collect();
    let pick = globals
        .iter()
        .filter(|(n, _)| n.contains("Ship"))
        .max_by_key(|(n, _)| n.clone())
        .or_else(|| globals.iter().find(|(n, _)| n.ends_with(".MiningGlobalParams")));
    if let Some((_, i)) = pick {
        if let Value::Object(m) = rd.dc.record(*i, 1) {
            gd.mining = m.into_iter().filter_map(|(k, v)| v.as_f64().map(|x| (k, (x * 1e6).round() / 1e6))).collect();
        }
    }
    // Item names from the texts, for item classes the steps above didn't meet (shop purchases).
    for (k, v) in &labels {
        if let Some(cls) = k.strip_prefix("item_name") {
            let cls = cls.trim_start_matches('_');
            if !cls.is_empty() && !is_empty_text(v) {
                rd.names.entry(cls.to_owned()).or_insert_with(|| v.clone());
            }
        }
    }
    gd.names = std::mem::take(&mut rd.names);
    {
        let names = &gd.names;
        let named = |c: &str| names.get(c).is_some_and(|n| !n.trim().is_empty() && !n.contains("PLACEHOLDER"));
        gd.loot = crate::loot::build(rd.dc, &named);
    }

    // Chains: completing a contract opens the ones that need a tag it gives.
    for (key, _, gives, _) in &links {
        if gives.is_empty() {
            continue;
        }
        let mut opens: Vec<String> = Vec::new();
        for (k2, t2, _, needs) in &links {
            if k2 != key && !t2.is_empty() && needs.iter().any(|n| gives.contains(n)) && !opens.contains(t2) {
                opens.push(t2.clone());
            }
        }
        if !opens.is_empty() {
            opens.truncate(2);
            gd.contract_info.entry(key.clone()).or_default().opens = opens;
        }
    }

    // Vehicles: their model, animations and separate landing gear, for the moving hologram, and
    // their power as the ship's screen shows it.
    let classes = class_index(&rd.dc);
    // Ship components, for the loadout lab: everything under scitem/ships of the lab's kinds.
    for i in rd.dc.records_of("EntityClassDefinition") {
        let file = rd.dc.record_file(i).to_lowercase();
        if !file.contains("entities/scitem/ships/") || file.contains("/test") || file.contains("template") {
            continue;
        }
        let rec = rd.dc.record(i, 7);
        if let Some(p) = part_stats(&mut rd, &rec) {
            let class = rd.dc.record_name(i).trim_start_matches("EntityClassDefinition.").to_lowercase();
            gd.parts.insert(class, p);
        }
    }
    for i in rd.dc.records_of("EntityClassDefinition") {
        let file = rd.dc.record_file(i);
        if file.contains("landinggear") || file.contains("landing_gear") || rd.dc.record_name(i).to_lowercase().contains("landing") {
            let rec = rd.dc.record(i, 7);
            let (g, a) = geometry_of(&rec);
            let gl = g.to_lowercase();
            if (gl.contains("landinggear") || gl.contains("landing_gear")) && !a.is_empty() {
                gd.gear_adb.insert(gl, a);
            }
            continue;
        }
        if !(file.contains("entities/spaceships/") || file.contains("entities/groundvehicles/")) {
            continue;
        }
        let rec = rd.dc.record(i, 7);
        if !rec["Components"].as_array().is_some_and(|a| a.iter().any(|c| c["_type"] == "VehicleComponentParams")) {
            continue;
        }
        let (cga, adb) = geometry_of(&rec);
        if !cga.to_lowercase().ends_with(".cga") {
            continue;
        }
        let mut gear = Vec::new();
        for c in rec["Components"].as_array().into_iter().flatten() {
            if c["_type"] != "SEntityComponentDefaultLoadoutParams" {
                continue;
            }
            for e in c["loadout"]["entries"].as_array().into_iter().flatten() {
                let port = e["itemPortName"].as_str().unwrap_or("");
                let low = port.to_lowercase().replace('_', "");
                if !low.contains("landinggear") {
                    continue;
                }
                if let Some(item) = rd.dc.find(&e["entityClassReference"], 5) {
                    let (g, a) = geometry_of(&item);
                    if g.to_lowercase().ends_with(".cga") {
                        gear.push((port.to_owned(), g, a));
                    }
                }
            }
        }
        let class = rd.dc.record_name(i).trim_start_matches("EntityClassDefinition.").to_lowercase();
        let items = power_items(&mut rd.dc, &rec, &classes);
        let power = (!items.is_empty()).then(|| power_sum(&items));
        let power_cols = power_columns(&items);
        let slots = ship_slots(&mut rd, &rec, &gd.parts);
        let mut name = String::new();
        for c in rec["Components"].as_array().into_iter().flatten() {
            if c["_type"] == "VehicleComponentParams" {
                name = rd.text(&c["vehicleName"]);
            }
        }
        gd.vehicles.insert(class, VehicleFiles { cga, adb, gear, power, power_cols, name, slots });
    }

    // What a character wears: each piece's female and male models (tagged in its SubGeometry).
    for i in rd.dc.records_of("EntityClassDefinition") {
        let file = rd.dc.record_file(i).to_lowercase();
        if !file.contains("/characters/") {
            continue;
        }
        let rec = rd.dc.record(i, 8);
        let mut slot = String::new();
        let (mut f, mut m) = (String::new(), String::new());
        let mut any = String::new();   // a model with no Female/Male tag: one for both (backpacks)
        for c in rec["Components"].as_array().into_iter().flatten() {
            match c["_type"].as_str() {
                Some("SAttachableComponentParams") => {
                    slot = c["AttachDef"]["Type"].as_str().unwrap_or("").to_owned();
                }
                Some("SGeometryResourceParams") => {
                    let top = c["Geometry"]["Geometry"]["Geometry"]["path"].as_str().unwrap_or("").replace('\\', "/");
                    let tl = top.to_lowercase();
                    if any.is_empty() && (tl.ends_with(".skin") || tl.ends_with(".cga") || tl.ends_with(".cgf")) {
                        any = top;
                    }
                    let mut stack = vec![&c["Geometry"]];
                    while let Some(v) = stack.pop() {
                        if let Some(subs) = v["SubGeometry"].as_array() {
                            for g in subs {
                                let path = g["Geometry"]["Geometry"]["path"].as_str().unwrap_or("").replace('\\', "/");
                                if path.to_lowercase().ends_with(".skin") {
                                    match g["Tags"].as_str() {
                                        Some("Female") if f.is_empty() => f = path.clone(),
                                        Some("Male") if m.is_empty() => m = path.clone(),
                                        _ if any.is_empty() => any = path.clone(),
                                        _ => {}
                                    }
                                }
                                stack.push(g);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if f.is_empty() && m.is_empty() && !any.is_empty() {
            f = any.clone();
            m = any;
        }
        if slot.starts_with("Char_") && (!f.is_empty() || !m.is_empty()) {
            let class = rd.dc.record_name(i).trim_start_matches("EntityClassDefinition.").to_lowercase();
            gd.wearables.insert(class, (slot, f, m));
        }
    }
    Ok(gd)
}

/// Words of a title for matching: lowercase, single spaces.
fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Does `title` (as the game shows it) fit `pattern` (a title with ~mission(X) placeholders)?
/// Returns the letters of the pattern's own words when it does, to prefer the most specific.
pub fn title_fits(pattern: &str, title: &str) -> Option<usize> {
    let p = norm(pattern);
    let t = norm(title);
    if !p.contains('~') {
        return (p == t).then_some(usize::MAX);
    }
    // Literal pieces between placeholders, matched in order.
    let mut pieces = Vec::new();
    let mut rest = p.as_str();
    while let Some(i) = rest.find('~') {
        pieces.push(rest[..i].trim().to_owned());
        rest = rest[i..].find(')').map_or("", |j| &rest[i + j + 1..]);
    }
    pieces.push(rest.trim().to_owned());
    let letters: usize = pieces.iter().map(|x| x.chars().filter(|c| c.is_alphanumeric()).count()).sum();
    if letters < 6 {
        return None;
    }
    let mut at = 0;
    for (i, piece) in pieces.iter().enumerate() {
        if piece.is_empty() {
            continue;
        }
        if i == 0 {
            if !t.starts_with(piece.as_str()) {
                return None;
            }
            at = piece.len();
        } else if i == pieces.len() - 1 {
            if !t[at..].ends_with(piece.as_str()) {
                return None;
            }
        } else {
            at += t[at..].find(piece.as_str())? + piece.len();
        }
    }
    Some(letters)
}

impl GameData {
    /// The contracts a title from the game can be.
    pub fn contracts_for(&self, title: &str) -> Vec<&Contract> {
        let mut best = 0;
        let mut hits = Vec::new();
        for c in &self.contracts {
            let fit = std::iter::once(&c.title).chain(c.alt.iter()).filter_map(|t| title_fits(t, title)).max();
            if let Some(n) = fit {
                if n > best {
                    best = n;
                    hits.clear();
                }
                if n == best {
                    hits.push(c);
                }
            }
        }
        hits
    }

    /// The tracked contract's blueprints: how many of the ones it can give you aren't yours, how
    /// many it can give, the chance (%) that completing it gives one you don't have, and their names.
    pub fn contract_blueprints(&self, title: &str, owns: &dyn Fn(&str) -> bool) -> Option<(usize, usize, u32, Vec<String>)> {
        let hits = self.contracts_for(title);
        let c = hits.first()?;
        let mut all: Vec<&str> = Vec::new();
        let mut none_new = 1.0f32;
        for p in &c.pools {
            let total: f32 = p.items.iter().map(|(_, w)| w).sum();
            let missing: f32 = p.items.iter().filter(|(n, _)| !owns(n)).map(|(_, w)| w).sum();
            if total > 0.0 {
                none_new *= 1.0 - p.chance.clamp(0.0, 1.0) * missing / total;
            }
            for (n, _) in &p.items {
                if !all.contains(&n.as_str()) {
                    all.push(n);
                }
            }
        }
        let missing: Vec<String> = all.iter().filter(|n| !owns(n)).map(|n| n.to_string()).collect();
        Some((missing.len(), all.len(), ((1.0 - none_new) * 100.0).round() as u32, missing))
    }

    /// The game's name for an item class, e.g. "arma_barrel_comp_s2".
    pub fn item_name(&self, class: &str) -> Option<&str> {
        self.names.get(&class.to_lowercase()).map(String::as_str)
    }

    /// Where a mineral is found: deposit name, share range and chance, most likely first.
    pub fn found_in(&self, mineral: &str) -> Vec<(String, f32, f32, f32)> {
        let m = mineral.to_lowercase();
        let mut out: Vec<(String, f32, f32, f32)> = Vec::new();
        for d in &self.deposits {
            for p in &d.parts {
                let pm = p.mineral.to_lowercase();
                if pm == m || pm.trim_end_matches(" (ore)").trim_end_matches(" (raw)") == m || pm.starts_with(&format!("{m} ")) {
                    let name = if d.name.is_empty() { d.class.replace('_', " ") } else { d.name.clone() };
                    if let Some(x) = out.iter_mut().find(|x| x.0 == name) {
                        // Several presets share a HUD name: keep the most likely.
                        if p.chance > x.3 {
                            *x = (name, p.min, p.max, p.chance);
                        }
                    } else {
                        out.push((name, p.min, p.max, p.chance));
                    }
                }
            }
        }
        out.sort_by(|a, b| b.3.total_cmp(&a.3));
        out
    }
}

/// Where the extracted data is kept.
fn cache_file(data_dir: &Path) -> PathBuf {
    data_dir.join("gamedata").join("gamedata.json")
}

/// The cached game data if it was read from this Data.p4k (same size and time), else None.
pub fn cached(data_dir: &Path, p4k: &Path) -> Option<GameData> {
    let key = p4k_key(p4k)?;
    let gd: GameData = serde_json::from_str(&std::fs::read_to_string(cache_file(data_dir)).ok()?).ok()?;
    (gd.version == VERSION && gd.key == key).then_some(gd)
}

/// Any cached game data, even from an older build (better than none while reading the new one).
pub fn any_cached(data_dir: &Path) -> Option<GameData> {
    let gd: GameData = serde_json::from_str(&std::fs::read_to_string(cache_file(data_dir)).ok()?).ok()?;
    (gd.version == VERSION).then_some(gd)
}

fn p4k_key(p4k: &Path) -> Option<String> {
    let m = std::fs::metadata(p4k).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{}:{t}", m.len()))
}

/// Reads the game data from `p4k` and keeps it in StarScreen's folder.
pub fn read_and_cache(data_dir: &Path, p4k: &Path) -> Result<GameData> {
    let key = p4k_key(p4k).ok_or_else(|| anyhow!("can't read {}", p4k.display()))?;
    let found = crate::p4k::find(p4k, &["data/game2.dcb", "data/localization/english/global.ini"])?;
    let dcb_e = found[0].clone().ok_or_else(|| anyhow!("Game2.dcb isn't in {}", p4k.display()))?;
    let ini_e = found[1].clone().ok_or_else(|| anyhow!("global.ini isn't in {}", p4k.display()))?;
    let dcb = crate::p4k::read(p4k, &dcb_e).context("reading Game2.dcb")?;
    let ini = String::from_utf8_lossy(&crate::p4k::read(p4k, &ini_e).context("reading global.ini")?).into_owned();
    let gd = extract(dcb, &ini, &key)?;
    let f = cache_file(data_dir);
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(&f, serde_json::to_string(&gd)?)?;
    Ok(gd)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Development: a ship's record and its default loadout's items, as JSON, from a real Data.p4k.
    /// P4K=path DUMP_SHIP=class DUMP_OUT=file cargo test dump_ship -- --ignored
    #[test]
    #[ignore]
    fn dump_ship() {
        let p4k = std::path::PathBuf::from(std::env::var("P4K").expect("P4K"));
        let ship = std::env::var("DUMP_SHIP").unwrap_or_else(|_| "drak_cutlass_black".into()).to_lowercase();
        let found = crate::p4k::find(&p4k, &["data/game2.dcb"]).unwrap();
        let dcb = crate::p4k::read(&p4k, found[0].as_ref().unwrap()).unwrap();
        let mut dc = DataCore::new(dcb).unwrap();
        let by_name = class_index(&dc);
        let i = *by_name.get(&ship).expect("no such ship");
        let rec = dc.record(i, 7);
        let mut items = serde_json::Map::new();
        let mut stack: Vec<Value> = Vec::new();
        for c in rec["Components"].as_array().into_iter().flatten() {
            if c["_type"] == "SEntityComponentDefaultLoadoutParams" {
                stack.extend(c["loadout"]["entries"].as_array().into_iter().flatten().cloned());
            }
        }
        let mut fitted = Vec::new();
        while let Some(e) = stack.pop() {
            stack.extend(e["loadout"]["entries"].as_array().into_iter().flatten().cloned());
            let name = e["entityClassName"].as_str().unwrap_or("").to_lowercase();
            let item = dc.find(&e["entityClassReference"], 6).or_else(|| by_name.get(&name).map(|&k| dc.record(k, 6)));
            let Some(v) = item else { continue };
            let key = v["_record"].as_str().map(|r| r.trim_start_matches("EntityClassDefinition.").to_lowercase()).unwrap_or(name.clone());
            fitted.push(serde_json::json!([e["itemPortName"], key]));
            if !items.contains_key(&key) && items.len() < 80 {
                items.insert(key, v);
            }
        }
        // The hardpoints (sizes and kinds) are in the vehicle's definition XML.
        let mut def = String::new();
        for c in rec["Components"].as_array().into_iter().flatten() {
            if c["_type"] == "VehicleComponentParams" {
                def = c["vehicleDefinition"].as_str().unwrap_or("").replace('\\', "/").to_lowercase();
            }
        }
        let mut xml_ports = Vec::new();
        if !def.is_empty() {
            let f = crate::p4k::find(&p4k, &[def.as_str()]).unwrap();
            if let Some(e) = &f[0] {
                if let Some(x) = crate::p4k::read(&p4k, e).ok().and_then(|b| crate::scfiles::cryxml(&b).ok()) {
                    let mut all = Vec::new();
                    x.walk(&mut all);
                    for n in all {
                        if n.tag == "ItemPort" {
                            let types: Vec<String> = n.kids.iter().filter(|k| k.tag == "Types").flat_map(|t| t.kids.iter()).map(|t| format!("{}.{}", t.attr("type").unwrap_or(""), t.attr("subtypes").unwrap_or(""))).collect();
                            xml_ports.push(serde_json::json!({"attrs": n.attrs, "types": types}));
                        }
                    }
                }
            }
        }
        // Every component kind there is, with how many items of each (to see the catalogue's shape).
        let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
        for (_, &k) in by_name.iter().take(200000) {
            let v = dc.record(k, 2);
            for c in v["Components"].as_array().into_iter().flatten() {
                if c["_type"] == "SAttachableComponentParams" {
                    let t = c["AttachDef"]["Type"].as_str().unwrap_or("").to_owned();
                    *kinds.entry(t).or_default() += 1;
                }
            }
        }
        let out = serde_json::json!({"ship": rec, "items": items, "kinds": kinds, "fitted": fitted, "def": def, "xml_ports": xml_ports});
        std::fs::write(std::env::var("DUMP_OUT").unwrap_or_else(|_| "dump.json".into()), serde_json::to_string(&out).unwrap()).unwrap();
    }

    /// Development: the loadout lab's data from a real Data.p4k, summed up.
    /// P4K=path DUMP_OUT=file cargo test dump_loadout -- --ignored
    #[test]
    #[ignore]
    fn dump_loadout() {
        let p4k = std::path::PathBuf::from(std::env::var("P4K").expect("P4K"));
        let found = crate::p4k::find(&p4k, &["data/game2.dcb", "data/localization/english/global.ini"]).unwrap();
        let dcb = crate::p4k::read(&p4k, found[0].as_ref().unwrap()).unwrap();
        let ini = String::from_utf8_lossy(&crate::p4k::read(&p4k, found[1].as_ref().unwrap()).unwrap()).into_owned();
        let gd = extract(dcb, &ini, "test").unwrap();
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for p in gd.parts.values() {
            *kinds.entry(p.kind.clone()).or_default() += 1;
        }
        let cut = gd.vehicles.get("drak_cutlass_black").cloned();
        let slots: Vec<serde_json::Value> = cut.as_ref().map(|v| v.slots.iter().map(|(port, c)| serde_json::json!([port, c, gd.parts.get(c)])).collect()).unwrap_or_default();
        let with_slots = gd.vehicles.values().filter(|v| !v.slots.is_empty()).count();
        let out = serde_json::json!({"kinds": kinds, "parts": gd.parts.len(), "ships_with_slots": with_slots, "ships": gd.vehicles.len(), "cutlass_name": cut.map(|v| v.name), "cutlass": slots});
        std::fs::write(std::env::var("DUMP_OUT").unwrap_or_else(|_| "loadout.json".into()), serde_json::to_string_pretty(&out).unwrap()).unwrap();
    }

    #[test]
    fn titles_with_placeholders() {
        assert_eq!(title_fits("Put a Stop to Hiroyuki Cutler", "put a stop to  Hiroyuki Cutler"), Some(usize::MAX));
        assert!(title_fits("Bounty: ~mission(TargetName) at ~mission(Location)", "Bounty: Bob Smith at Port Tressler").is_some());
        assert!(title_fits("Bounty: ~mission(TargetName) at ~mission(Location)", "Salvage: wreck at Port Tressler").is_none());
        // A title that's little more than a placeholder fits anything, so it doesn't count.
        assert!(title_fits("~mission(Title)", "Anything").is_none());
    }

    #[test]
    fn the_chance_of_a_new_blueprint() {
        let gd = GameData {
            contracts: vec![Contract {
                title: "Find the Medic".into(),
                alt: vec![],
                pools: vec![Pool { chance: 0.5, items: vec![("A".into(), 1.0), ("B".into(), 1.0), ("C".into(), 2.0)] }],
            }],
            ..Default::default()
        };
        let owns = |n: &str| n == "C";
        let (missing, total, pct, names) = gd.contract_blueprints("Find the Medic", &owns).unwrap();
        // Half the time a blueprint, and then half the weight is ones you don't have: 25 %.
        assert_eq!((missing, total, pct, names), (2, 3, 25, vec!["A".to_owned(), "B".to_owned()]));
        assert!(gd.contract_blueprints("Something else", &owns).is_none());
    }

    /// Reads the real database when STARSCREEN_DCB and STARSCREEN_INI name the files.
    #[test]
    #[ignore]
    fn extracts_from_the_games_files() {
        let dcb = std::fs::read(std::env::var("STARSCREEN_DCB").unwrap()).unwrap();
        let ini = std::fs::read_to_string(std::env::var("STARSCREEN_INI").unwrap()).unwrap();
        let t = std::time::Instant::now();
        let gd = extract(dcb, &ini, "test").unwrap();
        eprintln!(
            "{:.1} s: {} contracts with blueprints, {} blueprints, {} deposits, {} mining constants, {} names",
            t.elapsed().as_secs_f32(),
            gd.contracts.len(),
            gd.blueprints.len(),
            gd.deposits.len(),
            gd.mining.len(),
            gd.names.len()
        );
        for c in gd.contracts.iter().take(5) {
            eprintln!("  {:?}: {} pools, e.g. {:?}", c.title, c.pools.len(), c.pools[0].items.iter().take(3).collect::<Vec<_>>());
        }
        for d in gd.deposits.iter().take(3) {
            eprintln!("  {} ({}): {:?}", d.name, d.class, d.parts.iter().map(|p| format!("{} {:.0}-{:.0}% p{:.2}", p.mineral, p.min, p.max, p.chance)).collect::<Vec<_>>());
        }
        eprintln!("  quantainium: {:?}", gd.found_in("Quantainium").iter().take(4).collect::<Vec<_>>());
        eprintln!("  LifeGuard Refill is a blueprint: {}", gd.blueprints.iter().any(|b| b == "LifeGuard Refill"));
        eprintln!("  arma_barrel_comp_s2 -> {:?}", gd.item_name("arma_barrel_comp_s2"));
        eprintln!("  mining: {:?}", gd.mining.iter().take(6).collect::<Vec<_>>());
        std::fs::write("/tmp/gd/gamedata.json", serde_json::to_string(&gd).unwrap()).unwrap();
        assert!(gd.contracts.len() > 20 && gd.blueprints.len() > 200 && gd.deposits.len() > 50);
    }
}

/// The Data.p4k the game data comes from (None until found).
pub static P4K: std::sync::LazyLock<std::sync::Mutex<Option<PathBuf>>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

pub fn p4k_path() -> Option<PathBuf> {
    P4K.lock().expect("p4k").clone()
}

/// The game data in use (None until read).
pub static GAME: std::sync::LazyLock<std::sync::Mutex<Option<std::sync::Arc<GameData>>>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

pub fn current() -> Option<std::sync::Arc<GameData>> {
    GAME.lock().expect("game data").clone()
}

/// Loads the game data on a thread: the cached copy at once, then the installed build's if that
/// changed (a minute at most, once per patch).
pub fn start(channel_dirs: Vec<PathBuf>, data_dir: PathBuf) {
    std::thread::spawn(move || {
        // The channel whose game ran last (its Game.log is newest).
        let p4k = channel_dirs
            .iter()
            .filter(|d| d.join("Data.p4k").is_file())
            .max_by_key(|d| std::fs::metadata(d.join("Game.log")).and_then(|m| m.modified()).ok())
            .map(|d| d.join("Data.p4k"));
        let Some(p4k) = p4k else {
            tracing::info!("game data: no Data.p4k found");
            return;
        };
        *P4K.lock().expect("p4k") = Some(p4k.clone());
        // Every action in the game's key bindings, sayable by its name in the options (once per build).
        if let Some(key) = p4k_key(&p4k) {
            crate::voicecat::load_game_actions(&data_dir, &p4k, &key);
        }
        if let Some(gd) = cached(&data_dir, &p4k) {
            tracing::info!("game data: {} contracts with blueprints, {} rock types (cached)", gd.contracts.len(), gd.deposits.len());
            *GAME.lock().expect("game data") = Some(std::sync::Arc::new(gd));
            return;
        }
        if let Some(old) = any_cached(&data_dir) {
            *GAME.lock().expect("game data") = Some(std::sync::Arc::new(old));
        }
        tracing::info!("game data: reading {} (new game build)", p4k.display());
        let t = std::time::Instant::now();
        match read_and_cache(&data_dir, &p4k) {
            Ok(gd) => {
                tracing::info!("game data: {} contracts with blueprints, {} blueprints, {} rock types in {:.1} s", gd.contracts.len(), gd.blueprints.len(), gd.deposits.len(), t.elapsed().as_secs_f32());
                *GAME.lock().expect("game data") = Some(std::sync::Arc::new(gd));
            }
            Err(e) => tracing::warn!("game data: couldn't read {}: {e:#}", p4k.display()),
        }
    });
}

#[cfg(test)]
mod harvest_tests {
    use super::*;
    #[test]
    fn harvest_names_and_lines() {
        assert_eq!(spaced("HeartoftheWoods"), "Heart of the Woods");
        assert_eq!(spaced("SunsetBerry"), "Sunset Berry");
        let l = vec![
            Harvest { kind: 'S', name: "Iron".into(), rarity: 0, share: 32.6 },
            Harvest { kind: 'S', name: "Quantainium".into(), rarity: 4, share: 2.0 },
            Harvest { kind: 'F', name: "Aphorite".into(), rarity: 0, share: 61.1 },
        ];
        assert_eq!(harvest_line(&l, 'S'), "Iron 33 Quantainium 2*");
        assert_eq!(harvest_line(&l, 'G'), "");
        assert_eq!(harvest_line(&l, 'P'), "");
        let p = vec![
            Harvest { kind: 'P', name: "Pitambu".into(), rarity: 0, share: 50.0 },
            Harvest { kind: 'P', name: "Degnous".into(), rarity: 0, share: 1.0 },
        ];
        assert_eq!(harvest_line(&p, 'P'), "Pitambu, Degnous*");
        let w = vec![Harvest { kind: 'W', name: "Wreckage".into(), rarity: 0, share: 99.0 }, Harvest { kind: 'W', name: "Origin 890 Jump".into(), rarity: 0, share: 1.0 }];
        assert_eq!(harvest_line(&w, 'P'), "!Wreckage, derelict ships");
        let many: Vec<Harvest> = (0..20).map(|i| Harvest { kind: 'P', name: format!("Plant number {i}"), rarity: 0, share: 5.0 }).collect();
        assert!(harvest_line(&many, 'P').len() <= 63);
    }
}

/// One fitted item's power: what it is, its port, and the most power segments it makes or draws
/// (its states' largest figures).
#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PowerItem {
    pub port: String,
    pub class: String,
    /// AttachDef.Type: PowerPlant, WeaponGun, Shield, Cooler, MainThruster, QuantumDrive …
    pub kind: String,
    pub makes: f64,
    pub draws: f64,
}

/// The power of every item in a ship's default loadout, nested ports included.
pub fn power_items(dc: &mut DataCore, ship: &Value, by_name: &HashMap<String, usize>) -> Vec<PowerItem> {
    let mut out = Vec::new();
    let mut stack: Vec<Value> = Vec::new();
    for c in ship["Components"].as_array().into_iter().flatten() {
        if c["_type"] == "SEntityComponentDefaultLoadoutParams" {
            stack.extend(c["loadout"]["entries"].as_array().into_iter().flatten().cloned());
        }
    }
    let mut seen = 0;
    while let Some(e) = stack.pop() {
        seen += 1;
        if seen > 400 {
            break;
        }
        stack.extend(e["loadout"]["entries"].as_array().into_iter().flatten().cloned());
        let name = e["entityClassName"].as_str().unwrap_or("").to_lowercase();
        let item = match dc.find(&e["entityClassReference"], 9) {
            Some(v) => v,
            None => match by_name.get(&name) {
                Some(&i) => dc.record(i, 9),
                None => continue,
            },
        };
        let mut p = PowerItem {
            port: e["itemPortName"].as_str().unwrap_or("").to_owned(),
            class: if name.is_empty() { item["_name"].as_str().unwrap_or("").to_owned() } else { name.clone() },
            ..Default::default()
        };
        for c in item["Components"].as_array().into_iter().flatten() {
            match c["_type"].as_str() {
                Some("SAttachableComponentParams") => {
                    p.kind = c["AttachDef"]["Type"].as_str().unwrap_or("").to_owned();
                }
                Some("ItemResourceComponentParams") => {
                    for st in c["states"].as_array().into_iter().flatten() {
                        for d in st["deltas"].as_array().into_iter().flatten() {
                            let (key, amount) = match d["_type"].as_str() {
                                Some("ItemResourceDeltaGeneration") => ("g", &d["generation"]),
                                Some("ItemResourceDeltaConsumption") | Some("ItemResourceDeltaConversion") => ("c", &d["consumption"]),
                                _ => continue,
                            };
                            if amount["resource"] != "Power" {
                                continue;
                            }
                            let u = &amount["resourceAmountPerSecond"];
                            let n = u["units"].as_f64().or_else(|| u["standardResourceUnits"].as_f64()).unwrap_or(0.0);
                            if key == "g" {
                                p.makes = p.makes.max(n);
                            } else {
                                p.draws = p.draws.max(n);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if p.makes > 0.0 || p.draws > 0.0 {
            out.push(p);
        }
    }
    out
}

/// The entity records by lowercase class name, for loadout entries that name their item without
/// a reference.
pub fn class_index(dc: &DataCore) -> HashMap<String, usize> {
    dc.records_of("EntityClassDefinition")
        .into_iter()
        .map(|i| (dc.record_name(i).trim_start_matches("EntityClassDefinition.").to_lowercase(), i))
        .collect()
}

/// A ship's power as its screen shows it: the plants' output in segments, and how many segments
/// each column takes (a gun counts its draw rounded up, at least 1; the others their total).
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct PowerSum {
    pub output: u8,
    pub weapons: u8,
    pub engines: u8,
    pub shields: u8,
    pub coolers: u8,
    pub other: u8,
}

pub fn power_sum(items: &[PowerItem]) -> PowerSum {
    let up = |v: f64| v.ceil().clamp(0.0, 99.0) as u8;
    let sum = |k: &[&str]| items.iter().filter(|p| k.contains(&p.kind.as_str())).map(|p| p.draws).sum::<f64>();
    let guns: f64 = items.iter().filter(|p| p.kind == "WeaponGun").map(|p| p.draws.ceil().max(1.0)).sum();
    let mut engines = sum(&["FlightController"]);
    if engines <= 0.0 {
        engines = sum(&["MainThruster", "ManneuverThruster"]);
    }
    let named = ["WeaponGun", "FlightController", "MainThruster", "ManneuverThruster", "Shield", "Cooler", "PowerPlant"];
    let other: f64 = items.iter().filter(|p| !named.contains(&p.kind.as_str())).map(|p| p.draws).sum();
    PowerSum {
        output: up(items.iter().map(|p| p.makes).sum()),
        weapons: up(guns),
        engines: up(engines),
        shields: up(sum(&["Shield"])),
        coolers: up(sum(&["Cooler"])),
        other: up(other),
    }
}

/// The ship's own power columns (an idea from BlackXparrow's Xparrow): weapons, engines and shields
/// as groups, then a column for each other powered item it carries (every cooler, the quantum
/// drive, radar, life support, tractor beam, mining or salvage head…), in the order the game's
/// power screen shows them, each as many segments as it draws.
pub fn power_columns(items: &[PowerItem]) -> String {
    let s = power_sum(items);
    let mut cols: Vec<(String, u8)> = Vec::new();
    // One letter each (a panel's text field holds 63 bytes): W weapons, E engines, S shields,
    // C cooler, L life support, R radar, Q quantum drive, I QED, P EMP, T tractor, M mining,
    // V salvage, N scanner.
    for (code, n) in [("W", s.weapons), ("E", s.engines), ("S", s.shields)] {
        if n > 0 {
            cols.push((code.into(), n));
        }
    }
    const EACH: &[(&str, &str)] = &[
        ("Cooler", "C"), ("LifeSupportGenerator", "L"), ("Radar", "R"), ("QuantumDrive", "Q"),
        ("QuantumInterdictionGenerator", "I"), ("EMP", "P"), ("TractorBeam", "T"), ("TowingBeam", "T"),
        ("WeaponMining", "M"), ("SalvageHead", "V"), ("SalvageModifier", "V"), ("Scanner", "N"),
    ];
    for (kind, code) in EACH {
        for it in items.iter().filter(|p| p.kind == *kind && p.draws > 0.0) {
            cols.push(((*code).into(), it.draws.ceil().clamp(1.0, 40.0) as u8));
        }
    }
    cols.truncate(12);
    cols.iter().map(|(c, n)| format!("{c}{n}")).collect::<Vec<_>>().join("|")
}

#[cfg(test)]
mod power_tests {
    use super::*;
    fn it(kind: &str, makes: f64, draws: f64) -> PowerItem {
        PowerItem { kind: kind.into(), makes, draws, ..Default::default() }
    }
    #[test]
    fn the_85x_as_its_screen_shows_it() {
        // Origin 85X's default loadout, as read from the game's files.
        let items = vec![
            it("LifeSupportGenerator", 0.0, 1.0),
            it("WeaponGun", 0.0, 0.6),
            it("WeaponGun", 0.0, 0.6),
            it("WeaponGun", 0.0, 0.45),
            it("WeaponGun", 0.0, 0.45),
            it("FlightController", 0.0, 4.0),
            it("Shield", 0.0, 2.0),
            it("QuantumDrive", 0.0, 3.0),
            it("Cooler", 0.0, 2.0),
            it("Cooler", 0.0, 2.0),
            it("PowerPlant", 14.0, 0.0),
            it("Radar", 0.0, 2.0),
        ];
        let p = power_sum(&items);
        assert_eq!((p.output, p.weapons, p.engines, p.shields, p.coolers, p.other), (14, 4, 4, 2, 4, 6));
        assert_eq!(power_columns(&items), "W4|E4|S2|C2|C2|L1|R2|Q3");
    }
}

#[cfg(test)]
mod brief_tests {
    use super::*;
    #[test]
    fn brief_and_ship_labels() {
        assert_eq!(brief_text("A group at ~mission(Location|Address) took ~mission(Item).\\nGo."), "A group at [Location] took [Item]. Go.");
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(ship_label(&n(&["Target", "Criminal", "CombatRaiting5", "ArriveViaQT"])), "Target ship, criminal, rating 5");
        assert_eq!(ship_label(&n(&["Defenders", "Criminal", "CombatRaiting4"])), "Defenders, criminal, rating 4");
        assert_eq!(count_text(1, 2), "1-2");
    }
}

#[cfg(test)]
mod brief_tidy_tests {
    use super::*;
    #[test]
    fn markup_dashes_and_wrecks() {
        assert_eq!(brief_text("---------- BOUNTY ---------- at <EM4>~mission(Location)</EM4> now"), "BOUNTY at [Location] now");
        assert_eq!(ship_label(&["Criminal".to_string(), "CombatRaiting2".to_string()]), "Ships, criminal, rating 2");
        assert_eq!(ship_label(&["Salvage".to_string()]), "");
    }
}
