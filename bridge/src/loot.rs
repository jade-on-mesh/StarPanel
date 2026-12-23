//! Loot: what can turn up where, from the game's own files.
//!
//! The game fills a location's crates, lockers and weapon racks from a "slot preset" (a
//! SubHarvestableMultiConfigRecord): each kind of spawn point there (a weapons rack, a small
//! medical box, a rare armour crate…) gets a config that spawns either named items or a container
//! filled from a loot table. A table picks archetypes, and an archetype takes the items whose tags
//! match. So: preset → configs (with their rarity) → tables → archetypes → items.
//!
//! The location files (socpaks) say which preset each location module uses; reading them all
//! takes minutes, so the presets are matched to StarMap's kinds of place by their names, which
//! name the kind of location they're built for (checked against the socpaks: the cave presets are
//! used in caves, the distribution-centre ones in distribution centres, and so on).

use crate::datacore::{ref_id, DataCore};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// One kind of location's loot.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Kind {
    /// The preset's name, e.g. "V3SlotPreset_DistributionCentres_HighSecurtiy".
    pub preset: String,
    /// What it's for, in words: "Distribution centres (high security)".
    pub label: String,
    /// StarMap place types it applies to ("Cave", "Distribution Center"…), or `name:` and part of a
    /// place's name ("name:kareah").
    pub places: Vec<String>,
    /// (item class lowercase, rarity 0 common 1 uncommon 2 rare 3 epic 4 legendary, category)
    pub items: Vec<(String, u8, String)>,
}

/// Rarity in words, by its number.
pub const RARITY: [&str; 5] = ["common", "uncommon", "rare", "epic", "legendary"];

/// What a config's name says about rarity.
fn rarity_of(name: &str) -> u8 {
    let n = name.to_lowercase();
    if n.contains("rare") && !n.contains("unrare") {
        2
    } else if n.contains("uncommon") {
        1
    } else {
        0
    }
}

/// The category of an archetype or a config, in words: "Weapons", "Armour", "Medical"…
fn category_of(name: &str) -> String {
    let n = name.to_lowercase();
    let pick = [
        ("ship weapon", "Ship weapons"), ("missile", "Missiles"), ("component", "Ship components"),
        ("ammo", "Ammo"), ("attachment", "Weapon attachments"), ("weapon", "Weapons"), ("grenade", "Weapons"),
        ("pistol", "Weapons"), ("melee", "Weapons"), ("backpack", "Backpacks"), ("undersuit", "Undersuits"),
        ("armour", "Armour"), ("armor", "Armour"), ("fullsuit", "Armour"), ("helmet", "Armour"), ("clothing", "Clothing"),
        ("medpen", "Medical"), ("medical", "Medical"), ("radiation", "Medical"), ("food", "Food and drink"),
        ("drink", "Food and drink"), ("sustenance", "Food and drink"), ("multitool", "Tools"), ("gadget", "Tools"),
        ("mining", "Mining"), ("repair", "Tools"), ("binocular", "Tools"), ("glowstick", "Tools"), ("hacking", "Keys and chips"),
        ("keycard", "Keys and chips"), ("crypto", "Keys and chips"), ("antique", "Valuables"), ("toy", "Valuables"),
        ("harvestable", "Harvestables"),
    ];
    pick.iter().find(|(k, _)| n.contains(k)).map_or("Other", |(_, v)| v).to_owned()
}

/// What a preset is for, and the StarMap kinds of place it fits (from its name).
pub fn places_for(preset: &str) -> (String, Vec<String>) {
    let p = preset.to_lowercase();
    let v = |l: &str, ps: &[&str]| (l.to_owned(), ps.iter().map(|s| (*s).to_owned()).collect());
    if p.contains("cave_prison") || p.contains("prison") {
        v("Prison caves", &["Prison"])
    } else if p.contains("cave") {
        let what = if p.contains("acidic") { "acidic " } else if p.contains("sand") { "sand " } else if p.contains("rock") { "rock " } else { "" };
        let who = if p.contains("unoccupied") { ", empty" } else if p.contains("occupied") { ", occupied" } else { "" };
        (format!("Caves ({what}{who})").replace("( ", "(").replace(" ,", ",").replace("()", "").replace("(, ", "(").trim().to_owned(), vec!["Cave".into()])
    } else if p.contains("distributioncentre") {
        let sec = if p.contains("high") { " (high security)" } else if p.contains("medium") { " (medium security)" } else if p.contains("low") { " (low security)" } else { "" };
        (format!("Distribution centres{sec}"), vec!["Distribution Center".into()])
    } else if p.contains("asddelving") {
        v("ASD research facilities", &["Onyx Facility"])
    } else if p.contains("derelictoutposts") {
        v("Derelict outposts", &["Derelict Outpost", "Abandoned Outpost", "Colonial Outpost"])
    } else if p.contains("derelict") {
        v("Derelicts and wrecks", &["Wreck", "Derelict Outpost", "Derelict Settlement", "Abandoned Outpost"])
    } else if p.contains("asteroidbase") {
        v("Asteroid bases", &["AsteroidBase"])
    } else if p.contains("junksite") {
        v("Scrapyards", &["Scrapyard"])
    } else if p.contains("kareah") {
        v("Security Post Kareah", &["name:kareah"])
    } else if p.contains("stations") {
        v("Rest stops and stations", &["RestStop", "Orbital Station"])
    } else if p.contains("orbageddon") || p.contains("orb_") {
        v("Forward operating bases", &["Forward Operating Base"])
    } else if p.contains("loot_security") {
        v("Underground facilities", &["Underground Facility"])
    } else if p.contains("levski") {
        v("Levski", &["name:levski"])
    } else {
        (String::new(), Vec::new())
    }
}

struct Ctx<'a> {
    dc: &'a mut DataCore,
    /// Item class (lowercase) → its tags (ids).
    tags: Vec<(String, HashSet<String>)>,
    /// Archetype id → (category, matching classes).
    arch: HashMap<String, (String, Vec<String>)>,
    /// Table id → (category, class) pairs.
    tables: HashMap<String, Vec<(String, String)>>,
    /// Entity id → its class (lowercase).
    classes: HashMap<String, String>,
    /// Item class → its rarity (from its rarity tag).
    rarity: HashMap<String, u8>,
}

impl Ctx<'_> {
    fn archetype(&mut self, id: &str) -> (String, Vec<String>) {
        if let Some(a) = self.arch.get(id) {
            return a.clone();
        }
        let rec = self.dc.find(&Value::String(id.to_owned()), 6).unwrap_or(Value::Null);
        let cat = category_of(rec["_record"].as_str().unwrap_or(""));
        let ids = |v: &Value| v.as_array().into_iter().flatten().filter_map(|x| ref_id(x).map(str::to_owned)).collect::<Vec<_>>();
        // Each entry: tags an item must all have, tags it mustn't, and groups it needs one of each of.
        let mut rules: Vec<(Vec<String>, Vec<String>, Vec<Vec<String>>)> = Vec::new();
        if rec["lootArchetype"].is_object() {
            // Version 3.
            for e in rec["lootArchetype"]["entries"].as_array().into_iter().flatten() {
                let t = &e["selector"]["tags"];
                rules.push((ids(&t["positiveTags"]), ids(&t["negativeTags"]), Vec::new()));
            }
        } else {
            // Version 2: a primary tag per entry, tags to leave out, and "one of" groups (rarity).
            let excl = ids(&rec["excludedTags"]["tags"]);
            let groups: Vec<Vec<String>> = rec["secondaryOrGroups"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|g| g["entries"].as_array().into_iter().flatten().filter_map(|e| ref_id(&e["tag"]).map(str::to_owned)).collect::<Vec<_>>())
                .filter(|g| !g.is_empty())
                .collect();
            for e in rec["primaryOrGroup"]["entries"].as_array().into_iter().flatten() {
                let Some(t) = ref_id(&e["tag"]) else { continue };
                let mut pos = vec![t.to_owned()];
                pos.extend(ids(&e["additionalTags"]["positiveTags"]));
                let mut neg = ids(&e["additionalTags"]["negativeTags"]);
                neg.extend(excl.iter().cloned());
                rules.push((pos, neg, groups.clone()));
            }
        }
        let mut out = Vec::new();
        for (pos, neg, groups) in rules {
            if pos.is_empty() {
                continue;
            }
            for (cls, have) in &self.tags {
                if pos.iter().all(|p| have.contains(p)) && !neg.iter().any(|n| have.contains(n)) && groups.iter().all(|g| g.iter().any(|t| have.contains(t))) {
                    out.push(cls.clone());
                }
            }
        }
        out.sort();
        out.dedup();
        self.arch.insert(id.to_owned(), (cat.clone(), out.clone()));
        (cat, out)
    }

    fn table(&mut self, id: &str) -> Vec<(String, String)> {
        if let Some(t) = self.tables.get(id) {
            return t.clone();
        }
        let rec = self.dc.find(&Value::String(id.to_owned()), 5).unwrap_or(Value::Null);
        let mut out = Vec::new();
        // Version 3 ("lootTable"."lootArchetypes"[]."archetype"."lootArchetypeRecord") or 2
        // ("lootArchetypes"[]."archetype").
        let v3 = rec["lootTable"]["lootArchetypes"].is_array();
        let list = if v3 { &rec["lootTable"]["lootArchetypes"] } else { &rec["lootArchetypes"] };
        let archs: Vec<String> = list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| ref_id(if v3 { &e["archetype"]["lootArchetypeRecord"] } else { &e["archetype"] }).map(str::to_owned))
            .collect();
        for a in archs {
            let (cat, items) = self.archetype(&a);
            out.extend(items.into_iter().map(|c| (cat.clone(), c)));
        }
        self.tables.insert(id.to_owned(), out.clone());
        out
    }

    /// The items a config's slots can hold.
    fn config(&mut self, cfg: &Value, cfg_name: &str, out: &mut Vec<(String, u8, String)>) {
        let fallback = rarity_of(cfg_name);
        for slot in cfg["subHarvestables"].as_array().into_iter().flatten() {
            let lc = &slot["lootConfig"];
            if let Some(t) = ref_id(&lc["lootTableV3"]).or_else(|| ref_id(&lc["lootTable"])) {
                for (cat, c) in self.table(&t.to_owned()) {
                    let r = self.rarity.get(&c).copied().unwrap_or(fallback);
                    out.push((c, r, cat));
                }
            } else if let Some(e) = ref_id(&slot["harvestableEntityClass"]) {
                // Named items (a weapons rack's guns).
                if let Some(c) = self.classes.get(e).cloned() {
                    let r = self.rarity.get(&c).copied().unwrap_or(fallback);
                    out.push((c, r, category_of(cfg_name)));
                }
            }
        }
    }
}

/// Every preset that fits a kind of place, with its items. `named` says whether an item class has
/// a name in the game's texts (the rest are templates and parts, left out).
pub fn build(dc: &mut DataCore, named: &dyn Fn(&str) -> bool) -> Vec<Kind> {
    let ids = |v: &Value| v.as_array().into_iter().flatten().filter_map(|x| ref_id(x).map(str::to_owned)).collect::<Vec<_>>();
    // The rarity tags, by the game's rarity theme ("Common", "Uncommon", "Rare", "Epic", "Legendary").
    let mut rank: HashMap<String, u8> = HashMap::new();
    for i in dc.records_of("LootThemeRecord") {
        if !dc.record_name(i).to_lowercase().contains("rarity") {
            continue;
        }
        let rec = dc.record(i, 8);
        for layer in rec["theme"]["secondaryChoices"].as_array().into_iter().flatten() {
            for c in layer["choices"].as_array().into_iter().flatten() {
                let r = match c["name"].as_str().unwrap_or("").to_lowercase().as_str() {
                    "common" => 0,
                    "uncommon" => 1,
                    "rare" => 2,
                    "epic" => 3,
                    "legendary" => 4,
                    _ => continue,
                };
                for t in ids(&c["selector"]["tags"]["positiveTags"]) {
                    rank.insert(t, r);
                }
            }
        }
    }
    // Event items (the loot filters' "no event") are left out.
    let mut event: HashSet<String> = HashSet::new();
    for i in dc.records_of("PoolFilterRecord") {
        if dc.record_name(i).to_lowercase().contains("noevent") {
            event.extend(ids(&dc.record(i, 5)["filter"]["tagFilter"]["negativeTags"]));
        }
    }
    // The items and their tags.
    let mut rarity = HashMap::new();
    let mut tags = Vec::new();
    let mut classes = HashMap::new();
    for i in dc.records_of("EntityClassDefinition") {
        let file = dc.record_file(i).to_lowercase();
        if !(file.contains("/scitem/") || file.contains("/characters/") || file.contains("/weapon") || file.contains("/ammo")) || file.contains("template") {
            continue;
        }
        let Some(cls) = dc.record_name(i).split_once('.').map(|x| x.1.to_lowercase()) else { continue };
        if !named(&cls) {
            continue;
        }
        classes.insert(dc.record_id(i), cls.clone());
        let rec = dc.record(i, 1);
        let t: HashSet<String> = rec["tags"].as_array().into_iter().flatten().filter_map(|x| ref_id(x).map(str::to_owned)).collect();
        if t.iter().any(|x| event.contains(x)) {
            continue;
        }
        if let Some(r) = t.iter().filter_map(|x| rank.get(x)).max() {
            rarity.insert(cls.clone(), *r);
        }
        if !t.is_empty() {
            tags.push((cls, t));
        }
    }
    let presets = dc.records_of("SubHarvestableMultiConfigRecord");
    let mut cx = Ctx { dc, tags, arch: HashMap::new(), tables: HashMap::new(), classes, rarity };
    let mut kinds = Vec::new();
    for i in presets {
        let name = cx.dc.record_name(i).split_once('.').map_or(String::new(), |x| x.1.to_owned());
        let (label, places) = places_for(&name);
        if places.is_empty() {
            continue;
        }
        let rec = cx.dc.record(i, 9);
        let mc = &rec["multiConfig"];
        let mut items = Vec::new();
        let mut cfgs: Vec<(String, Value)> = Vec::new();
        if mc["defaultConfig"].is_object() {
            cfgs.push(("Default".into(), mc["defaultConfig"].clone()));
        }
        for t in mc["taggedConfigs"].as_array().into_iter().flatten() {
            cfgs.push((t["name"].as_str().unwrap_or("").to_owned(), t["subConfig"].clone()));
        }
        for (cname, sc) in cfgs {
            let cfg = if let Some(r) = ref_id(&sc["subConfigRef"]) {
                cx.dc.find(&Value::String(r.to_owned()), 7).map(|v| v["subConfig"].clone()).unwrap_or(Value::Null)
            } else if sc["subConfigManual"].is_object() {
                sc["subConfigManual"].clone()
            } else {
                sc.clone()
            };
            cx.config(&cfg, &cname, &mut items);
        }
        // One entry per item, at its best rarity here.
        let mut best: HashMap<String, (u8, String)> = HashMap::new();
        for (c, r, cat) in items {
            let e = best.entry(c).or_insert((r, cat.clone()));
            if r > e.0 {
                *e = (r, cat);
            }
        }
        let mut items: Vec<(String, u8, String)> = best.into_iter().map(|(c, (r, cat))| (c, r, cat)).collect();
        items.sort();
        if !items.is_empty() {
            kinds.push(Kind { preset: name, label, places, items });
        }
    }
    kinds.sort_by(|a, b| a.preset.cmp(&b.preset));
    kinds
}

/// The kinds of loot at a StarMap place (its type and name).
pub fn at<'a>(kinds: &'a [Kind], place_type: &str, place_name: &str) -> Vec<&'a Kind> {
    let t = place_type.to_lowercase();
    let n = place_name.to_lowercase();
    kinds
        .iter()
        .filter(|k| {
            k.places.iter().any(|p| match p.strip_prefix("name:") {
                Some(part) => n.contains(part),
                None => !t.is_empty() && p.to_lowercase() == t,
            })
        })
        .collect()
}

/// "Weapons, Armour, Medical (rare)": the categories of loot at a place, most items first, those
/// with rare finds marked.
pub fn summary(kinds: &[&Kind]) -> String {
    let mut by: HashMap<&str, (usize, u8)> = HashMap::new();
    for k in kinds {
        for (_, r, cat) in &k.items {
            let e = by.entry(cat.as_str()).or_insert((0, 0));
            e.0 += 1;
            e.1 = e.1.max(*r);
        }
    }
    let mut v: Vec<_> = by.into_iter().filter(|(c, _)| *c != "Other").collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    v.iter().map(|(c, (_, r))| if *r >= 2 { format!("{c} ({})", RARITY[(*r as usize).min(4)]) } else { (*c).to_owned() }).collect::<Vec<_>>().join(", ")
}

/// The kinds of place where an item class turns up as loot, with its best rarity there.
pub fn where_found<'a>(kinds: &'a [Kind], class: &str) -> Vec<(&'a Kind, u8)> {
    let c = class.to_lowercase();
    kinds.iter().filter_map(|k| k.items.iter().find(|(x, _, _)| *x == c).map(|(_, r, _)| (k, *r))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_find_their_places() {
        assert_eq!(places_for("V3SlotPreset_DistributionCentres_HighSecurtiy").0, "Distribution centres (high security)");
        assert_eq!(places_for("Loot_Caves_Unoccupied_Acidic").1, vec!["Cave".to_owned()]);
        assert_eq!(places_for("Loot_Caves_Unoccupied_Acidic").0, "Caves (acidic, empty)");
        assert_eq!(places_for("LootGeneration_MultiSlotpreset_Kareah").1, vec!["name:kareah".to_owned()]);
        assert!(places_for("GhostArena_01").1.is_empty());
        assert_eq!(rarity_of("Weapons Rack Popular Weapons Uncommon"), 1);
        assert_eq!(category_of("V3LootArchetype_Armour_Backpack_Light"), "Backpacks");
        assert_eq!(category_of("V3LootArchetype_Medpen_Healing"), "Medical");
    }

    #[test]
    fn places_and_summaries() {
        let k = vec![
            Kind { preset: "a".into(), label: "Caves".into(), places: vec!["Cave".into()], items: vec![("gun".into(), 2, "Weapons".into()), ("pen".into(), 0, "Medical".into()), ("pen2".into(), 0, "Medical".into())] },
            Kind { preset: "b".into(), label: "Kareah".into(), places: vec!["name:kareah".into()], items: vec![("gun".into(), 0, "Weapons".into())] },
        ];
        assert_eq!(at(&k, "Cave", "Some cave").len(), 1);
        assert_eq!(at(&k, "", "Security Post Kareah").len(), 1);
        assert_eq!(summary(&at(&k, "Cave", "x")), "Medical, Weapons (rare)");
        assert_eq!(where_found(&k, "GUN").len(), 2);
        let names: HashMap<String, String> = [("gun".to_owned(), "FS-9 LMG".to_owned()), ("pen".to_owned(), "MedPen (Hemozal)".to_owned())].into();
        let near = |_: &[String]| vec![("Cave 1".to_owned(), "Daymar".to_owned(), Some("3.1 km".to_owned()))];
        assert_eq!(
            where_said(&k, &names, "fs-9 lmg", &near).unwrap(),
            "The FS-9 LMG turns up as loot in caves and Kareah, rare at best. The nearest is Cave 1 on Daymar, 3.1 km away."
        );
        assert!(where_said(&k, &names, "nothing like it", &near).is_none());
        assert_eq!(here_said(&k, "Cave", "Cave 1"), "At Cave 1 you can find medical, weapons (rare).");
    }

    #[test]
    fn loot_questions() {
        assert_eq!(asks("Where can I loot an FS-9 LMG?").as_deref(), Some("fs-9 lmg"));
        assert_eq!(asks("where does the Arrowhead drop").as_deref(), Some("arrowhead"));
        assert_eq!(asks("what loot is here?").as_deref(), Some(""));
        assert_eq!(asks("where can I buy a medpen"), None);
        assert_eq!(asks("where do pirates hang out"), None);
    }
}

/// A question about loot: Some(the item) for "where can I loot X", "where does X drop"; Some("")
/// for "what loot is here", "is there any loot here".
pub fn asks(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches(['?', '.', '!']).to_lowercase();
    if (t.contains("loot") || t.contains("salvage here") || t.contains("find here")) && (t.contains(" here") || t.contains("this place")) && !t.contains("where can") {
        return Some(String::new());
    }
    for p in ["where can i loot ", "where do i loot ", "where can i find loot ", "where does the ", "where do ", "where does ", "where can i find a looted ", "where can i scavenge "] {
        if let Some(i) = t.find(p) {
            let rest = t[i + p.len()..].trim();
            let is_drop = p.starts_with("where can i loot") || p.starts_with("where do i loot") || p.contains("scavenge") || p.contains("looted") || p.contains("find loot");
            let rest = rest
                .trim_end_matches(" drop")
                .trim_end_matches(" drops")
                .trim_end_matches(" spawn")
                .trim_end_matches(" spawns")
                .trim_end_matches(" turn up")
                .trim_end_matches(" as loot")
                .trim();
            if !rest.is_empty() && (is_drop || t.ends_with(" drop") || t.ends_with(" drops") || t.ends_with(" spawn") || t.ends_with(" spawns") || t.ends_with("turn up") || t.contains(" as loot")) {
                return Some(rest.trim_start_matches("a ").trim_start_matches("an ").trim_start_matches("the ").to_owned());
            }
        }
    }
    None
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The item classes a name means: those whose name is it, else those whose name has all its words.
pub fn classes_named<'a>(names: &'a HashMap<String, String>, what: &str) -> Vec<(&'a str, &'a str)> {
    let w = norm(what);
    if w.is_empty() {
        return Vec::new();
    }
    let exact: Vec<_> = names.iter().filter(|(_, n)| norm(n) == w).map(|(c, n)| (c.as_str(), n.as_str())).collect();
    if !exact.is_empty() {
        return exact;
    }
    let words: Vec<&str> = w.split(' ').collect();
    let mut v: Vec<_> = names.iter().filter(|(_, n)| { let n = norm(n); words.iter().all(|x| n.split(' ').any(|y| y == *x || y.starts_with(x))) }).map(|(c, n)| (c.as_str(), n.as_str())).collect();
    v.sort_by_key(|(_, n)| n.len());
    v.truncate(40);
    v
}

fn list(v: &[String]) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        2 => format!("{} and {}", v[0], v[1]),
        _ => format!("{} and {}", v[..v.len() - 1].join(", "), v[v.len() - 1]),
    }
}

/// Where an item turns up as loot, and the nearest such places, in words; None if it doesn't.
/// `nearest` gives the nearest places of some StarMap kinds: (name, body, distance).
pub fn where_said(kinds: &[Kind], names: &HashMap<String, String>, what: &str, nearest: &dyn Fn(&[String]) -> Vec<(String, String, Option<String>)>) -> Option<String> {
    let found = classes_named(names, what);
    let name = found.first().map(|(_, n)| (*n).to_owned())?;
    // By kind of place (its label), the best rarity; and the StarMap kinds to look for.
    let mut by: Vec<(String, u8)> = Vec::new();
    let mut places: Vec<String> = Vec::new();
    for (c, _) in &found {
        for (k, r) in where_found(kinds, c) {
            let base = k.label.split(" (").next().unwrap_or(&k.label).to_owned();
            match by.iter_mut().find(|(l, _)| *l == base) {
                Some(e) => e.1 = e.1.max(r),
                None => by.push((base, r)),
            }
            for p in &k.places {
                if !places.contains(p) {
                    places.push(p.clone());
                }
            }
        }
    }
    if by.is_empty() {
        return None;
    }
    by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let best = by.iter().map(|x| x.1).max().unwrap_or(0);
    let labels: Vec<String> = by.iter().take(4).map(|(l, _)| lower_start(l)).collect();
    let mut s = format!("The {name} turns up as loot in {}, {} at best.", list(&labels), RARITY[best.min(4) as usize]);
    let near = nearest(&places);
    if let Some((n, body, d)) = near.first() {
        s.push_str(&match d {
            Some(d) => format!(" The nearest is {n} on {body}, {d} away."),
            None => format!(" One is {n} on {body}."),
        });
    }
    Some(s)
}

/// A label mid-sentence: "Caves" → "caves", but names stay ("ASD research facilities", "Levski").
fn lower_start(l: &str) -> String {
    if ["ASD", "Security Post", "Levski", "Kareah"].iter().any(|p| l.starts_with(p)) {
        return l.to_owned();
    }
    let mut c = l.chars();
    c.next().map(|f| f.to_lowercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// What loot a place has, in words.
pub fn here_said(kinds: &[Kind], place_type: &str, place_name: &str) -> String {
    let ks = at(kinds, place_type, place_name);
    if ks.is_empty() {
        return format!("I don't know of any loot at {place_name}.");
    }
    format!("At {place_name} you can find {}.", summary(&ks).to_lowercase())
}

/// For the panels' card: the item's name and a row per kind of place, "label|best rarity",
/// with the nearest such place first when known.
pub fn card_rows(kinds: &[Kind], names: &HashMap<String, String>, what: &str, nearest: &dyn Fn(&[String]) -> Vec<(String, String, Option<String>)>) -> Option<(String, Vec<String>)> {
    let found = classes_named(names, what);
    let name = found.first().map(|(_, n)| (*n).to_owned())?;
    let mut by: Vec<(String, u8, Vec<String>)> = Vec::new();
    for (c, _) in &found {
        for (k, r) in where_found(kinds, c) {
            let base = k.label.split(" (").next().unwrap_or(&k.label).to_owned();
            match by.iter_mut().find(|(l, _, _)| *l == base) {
                Some(e) => e.1 = e.1.max(r),
                None => by.push((base, r, k.places.clone())),
            }
        }
    }
    if by.is_empty() {
        return None;
    }
    by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut rows = Vec::new();
    for (l, r, places) in by.iter().take(6) {
        let near = nearest(places);
        let right = match near.first() {
            Some((n, _, Some(d))) => format!("{} · {n} {d}", RARITY[(*r as usize).min(4)]),
            _ => RARITY[(*r as usize).min(4)].to_owned(),
        };
        rows.push(format!("{l}|{right}"));
    }
    Some((name, rows))
}
