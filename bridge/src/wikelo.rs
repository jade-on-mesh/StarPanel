//! Wikelo checklists: how many of each item you've gathered for his trades, ticked in the app,
//! kept on this PC in wikelo.json.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::gamedata::WikeloTrade;

/// Trade key -> item -> how many you have.
type Haves = BTreeMap<String, BTreeMap<String, u32>>;

static HAVES: Mutex<Option<Haves>> = Mutex::new(None);

fn file() -> std::path::PathBuf {
    crate::paths::data_dir().join("wikelo.json")
}

fn with<R>(f: impl FnOnce(&mut Haves) -> R) -> R {
    let mut g = HAVES.lock().expect("wikelo");
    let h = g.get_or_insert_with(|| std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
    f(h)
}

/// How many of `item` you have for trade `key`.
pub fn have(key: &str, item: &str) -> u32 {
    with(|h| h.get(key).and_then(|m| m.get(item)).copied().unwrap_or(0))
}

/// Sets how many you have; 0 clears it. Saved straight away.
pub fn set(key: &str, item: &str, n: u32) {
    with(|h| {
        let m = h.entry(key.to_owned()).or_default();
        if n == 0 {
            m.remove(item);
        } else {
            m.insert(item.to_owned(), n);
        }
        if m.is_empty() {
            h.remove(key);
        }
        if let Ok(b) = serde_json::to_vec_pretty(h) {
            let _ = std::fs::create_dir_all(crate::paths::data_dir());
            let _ = std::fs::write(file(), b);
        }
    });
}

/// What a trade still needs, for a panel: "18 Tundra Kopion Horn, 15 Saldynium (Ore)", cut to
/// 63 bytes; "All gathered" when nothing is missing.
pub fn missing_line(t: &WikeloTrade) -> String {
    missing_line_with(t, &|item| have(&t.key, item))
}

fn missing_line_with(t: &WikeloTrade, have: &dyn Fn(&str) -> u32) -> String {
    let mut s = String::new();
    let mut any = false;
    for (name, n) in &t.wants {
        let left = n.saturating_sub(have(name));
        if left == 0 {
            continue;
        }
        any = true;
        let item = format!("{}{left} {name}", if s.is_empty() { "" } else { ", " });
        if s.len() + item.len() > 63 {
            break;
        }
        s.push_str(&item);
    }
    if any { s } else { "All gathered".to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_counts_what_you_have() {
        let t = WikeloTrade { key: "k".into(), title: "T".into(), group: "G".into(), wants: vec![("Horn".into(), 20), ("Ore".into(), 15)], gives: vec![] };
        assert_eq!(missing_line_with(&t, &|i| if i == "Horn" { 2 } else { 0 }), "18 Horn, 15 Ore");
        assert_eq!(missing_line_with(&t, &|_| 99), "All gathered");
    }
}
