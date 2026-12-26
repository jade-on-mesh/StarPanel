//! The shopping list: several things to buy, and the fewest stops that sell them all. Shops and
//! prices come from Cornerstone's item finder (see itemfinder.rs); only the items' names go out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use crate::itemfinder::{Item, Shop};

/// Most things on a list: each is a page fetched from the finder.
pub const MOST: usize = 24;

#[derive(Clone, Debug, Serialize, serde::Deserialize, PartialEq)]
pub struct Buy {
    pub item: String,
    pub shop: String,
    pub price: u64,
}

#[derive(Clone, Debug, Serialize, serde::Deserialize, PartialEq)]
pub struct Stop {
    pub system: String,
    pub place: String,
    pub buys: Vec<Buy>,
    pub total: u64,
}

#[derive(Clone, Debug, Default, Serialize, serde::Deserialize)]
pub struct Trip {
    pub stops: Vec<Stop>,
    pub total: u64,
    /// Not sold anywhere the finder knows, or not found.
    pub missing: Vec<String>,
}

const WORLDS: [&str; 6] = ["hurston", "crusader", "arccorp", "microtech", "delamar", "levski"];

/// "Stanton - HUR-L1 - Galleria - FPS Armor" -> (Stanton, HUR-L1, Galleria). A city's shops come
/// with their planet first ("Stanton - Hurston - Lorville - Tammany and Sons"): the city is the stop.
pub fn place_of(p: &str) -> (String, String, String) {
    let parts: Vec<&str> = p.split(" - ").map(str::trim).filter(|x| !x.is_empty()).collect();
    let system = parts.first().map_or("", |s| s.split('>').next().unwrap_or("").trim()).to_owned();
    let planet = parts.len() >= 3 && WORLDS[..5].contains(&parts[1].to_lowercase().as_str());
    let at = if planet { 2 } else { 1 };
    let place = parts.get(at).or_else(|| parts.last()).copied().unwrap_or("").to_owned();
    let shop = parts.get(at + 1).copied().unwrap_or("").to_owned();
    (system, place, shop)
}

type Spot = (String, String);

/// The fewest stops that sell everything that's sold at all; among those, the lowest bill, and
/// stops in `here` (the system you're in) before others when both are equal.
pub fn plan(items: &[Item], here: &str) -> Trip {
    let mut trip = Trip::default();
    let mut wanted: Vec<&Item> = Vec::new();
    for it in items {
        if it.shops.is_empty() { trip.missing.push(it.name.clone()) } else { wanted.push(it) }
    }
    if wanted.is_empty() {
        return trip;
    }
    // Each stop, and the cheapest shop there for each thing it sells.
    let mut spots: BTreeMap<Spot, BTreeMap<usize, &Shop>> = BTreeMap::new();
    for (i, it) in wanted.iter().enumerate() {
        for s in &it.shops {
            let (sys, place, _) = place_of(&s.place);
            let e = spots.entry((sys, place)).or_default();
            if e.get(&i).is_none_or(|b| s.price < b.price) {
                e.insert(i, s);
            }
        }
    }
    let all: Vec<(&Spot, &BTreeMap<usize, &Shop>)> = spots.iter().collect();
    // What a set of stops costs: everything at its cheapest among them (None: something's missing).
    let cost = |set: &[usize]| -> Option<(u64, u64)> {
        let mut sum = 0;
        for i in 0..wanted.len() {
            sum += set.iter().filter_map(|&k| all[k].1.get(&i)).map(|s| s.price).min()?;
        }
        let away = set.iter().filter(|&&k| !here.is_empty() && !all[k].0.0.eq_ignore_ascii_case(here)).count() as u64;
        Some((away, sum))
    };
    // One stop, two, three...: every set of the smallest size that covers the list. Beyond what
    // can be tried in full, the stop that sells the most of what's left, again and again.
    let mut best: Option<((u64, u64), Vec<usize>)> = None;
    let mut tried = 0usize;
    'size: for size in 1..=wanted.len().min(5) {
        let mut ix: Vec<usize> = (0..size).collect();
        if size > all.len() {
            break;
        }
        loop {
            tried += 1;
            if tried > 2_000_000 {
                best = None;
                break 'size;
            }
            if let Some(c) = cost(&ix) {
                if best.as_ref().is_none_or(|b| c < b.0) {
                    best = Some((c, ix.clone()));
                }
            }
            // The next set in order.
            let mut k = size;
            loop {
                if k == 0 {
                    break;
                }
                k -= 1;
                if ix[k] < all.len() - size + k {
                    ix[k] += 1;
                    for j in k + 1..size {
                        ix[j] = ix[j - 1] + 1;
                    }
                    break;
                }
                if k == 0 {
                    k = usize::MAX;
                    break;
                }
            }
            if k == usize::MAX {
                break;
            }
        }
        if best.is_some() {
            break;
        }
    }
    let set = best.map(|b| b.1).unwrap_or_else(|| {
        let mut left: BTreeSet<usize> = (0..wanted.len()).collect();
        let mut set = Vec::new();
        while !left.is_empty() {
            let Some(k) = (0..all.len()).max_by_key(|&k| all[k].1.keys().filter(|i| left.contains(i)).count()) else { break };
            left.retain(|i| !all[k].1.contains_key(i));
            set.push(k);
        }
        set
    });
    let mut stops: BTreeMap<usize, Stop> = BTreeMap::new();
    for (i, it) in wanted.iter().enumerate() {
        let Some((k, s)) = set.iter().filter_map(|&k| all[k].1.get(&i).map(|s| (k, *s))).min_by_key(|(_, s)| s.price) else { continue };
        let e = stops.entry(k).or_insert_with(|| Stop { system: all[k].0.0.clone(), place: all[k].0.1.clone(), buys: Vec::new(), total: 0 });
        e.buys.push(Buy { item: it.name.clone(), shop: place_of(&s.place).2, price: s.price });
        e.total += s.price;
        trip.total += s.price;
    }
    trip.stops = stops.into_values().collect();
    // Your own system first, then the stops with the most to buy.
    trip.stops.sort_by_key(|s| (!s.system.eq_ignore_ascii_case(here), std::cmp::Reverse(s.buys.len())));
    trip
}

/// Looks each name up (a few at once) and plans the trip.
pub fn look_up(dir: &Path, names: &[String], here: &str) -> Trip {
    let names: Vec<String> = names.iter().map(|n| n.trim().chars().take(80).collect::<String>()).filter(|n| !n.is_empty()).take(MOST).collect();
    let mut items: Vec<Item> = Vec::new();
    let mut missing = Vec::new();
    for group in names.chunks(4) {
        let got: Vec<_> = std::thread::scope(|sc| {
            let jobs: Vec<_> = group.iter().map(|n| sc.spawn(move || crate::itemfinder::shops_for(dir, n))).collect();
            jobs.into_iter().map(|j| j.join()).collect()
        });
        for (n, r) in group.iter().zip(got) {
            match r {
                Ok(Ok(it)) => items.push(it),
                Ok(Err(e)) => missing.push(format!("{n} ({e})")),
                Err(_) => missing.push(n.clone()),
            }
        }
    }
    let mut t = plan(&items, here);
    t.missing.extend(missing);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, shops: &[(&str, u64)]) -> Item {
        Item { name: name.into(), shops: shops.iter().map(|(p, c)| Shop { place: (*p).into(), price: *c, verified: String::new() }).collect(), ..Default::default() }
    }

    #[test]
    fn places_are_read() {
        assert_eq!(place_of("Stanton - HUR-L1 - Galleria - FPS Armor"), ("Stanton".into(), "HUR-L1".into(), "Galleria".into()));
        assert_eq!(place_of("Stanton - Hurston - Lorville - Tammany and Sons"), ("Stanton".into(), "Lorville".into(), "Tammany and Sons".into()));
        assert_eq!(place_of("Pyro > Stanton Jump Point - Stanton Gateway - Galleria - FPS Armor").0, "Pyro");
    }

    #[test]
    fn one_stop_beats_two_cheaper_ones() {
        let t = plan(&[
            item("A", &[("Stanton - HUR-L1 - X", 10), ("Stanton - ArcCorp - Area18 - Y", 50)]),
            item("B", &[("Stanton - CRU-L1 - X", 10), ("Stanton - ArcCorp - Area18 - Y", 60), ("Stanton - ArcCorp - Area18 - Z", 40)]),
            item("C", &[]),
        ], "Stanton");
        assert_eq!(t.stops.len(), 1);
        assert_eq!(t.stops[0].place, "Area18");
        assert_eq!(t.total, 90);
        assert_eq!(t.stops[0].buys[1].shop, "Z");
        assert_eq!(t.missing, vec!["C".to_string()]);
    }

    #[test]
    fn your_own_system_wins_a_tie_then_the_price() {
        let a = item("A", &[("Pyro - Checkmate - X", 5), ("Stanton - HUR-L1 - X", 10), ("Stanton - HUR-L2 - X", 9)]);
        assert_eq!(plan(std::slice::from_ref(&a), "Stanton").stops[0].place, "HUR-L2");
        assert_eq!(plan(&[a], "Pyro").stops[0].place, "Checkmate");
    }

    #[test]
    fn a_long_list_still_comes_out() {
        let items: Vec<Item> = (0..20).map(|i| {
            let shops: Vec<(String, u64)> = (0..12).filter(|k| (i * 7 + k * 5) % 3 == 0).map(|k| (format!("Stanton - S{k} - X"), 100 + k as u64)).collect();
            item(&format!("I{i}"), &shops.iter().map(|(a, b)| (a.as_str(), *b)).collect::<Vec<_>>())
        }).collect();
        let t = plan(&items, "");
        assert_eq!(t.stops.iter().map(|s| s.buys.len()).sum::<usize>() + t.missing.len(), 20);
    }
}
