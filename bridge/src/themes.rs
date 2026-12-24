//! Themes picked in the app: one for every panel, and one per panel (by its name), kept in
//! themes.json. A panel keeps its own choice when the app picks none.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

/// The panels' themes by code, in the firmware's order (vmfd_theme.c); a panel's setting is the
/// index + 1, 0 = AUTO (by the ship's maker).
pub const CODES: &[(&str, &str)] = &[
    ("DRAK", "Drake"), ("ORIG", "Origin"), ("AEGS", "Aegis"), ("ANVL", "Anvil"), ("RSI", "RSI"),
    ("RSIZ", "RSI (Zeus)"), ("MISC", "MISC"), ("CRUS", "Crusader"), ("ARGO", "Argo"),
    ("CNOU", "Consolidated Outland"), ("BANU", "Banu"), ("XIAN", "Aopoa"), ("GAMA", "Gatac"),
    ("GRIN", "Greycat"), ("GREY", "Grey's Market"), ("KRIG", "Kruger"), ("VNCL", "Vanduul"),
    ("ESPR", "Esperia"), ("TMBL", "Tumbril"), ("RACE", "Mirai"), ("TRIP", "StarTrip"),
    ("GLASS", "Glass cockpit"), ("STEAM", "Steam gauges"), ("PHOS", "Phosphor CRT"),
    ("VECT", "Vector wireframe"), ("NIGHT", "Night red"), ("HIVIS", "High visibility"),
    // Your own theme from the Theme designer (usertheme.rs): always last.
    ("USER", "Your theme"),
];

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Choices {
    /// For every panel: "" = each panel's own choice, "AUTO" = by the ship's maker, else a code.
    #[serde(default)]
    pub global: String,
    /// Per panel name: "" (or missing) = as `global`, "AUTO" or a code.
    #[serde(default)]
    pub panels: BTreeMap<String, String>,
}

fn file() -> PathBuf {
    crate::paths::data_dir().join("themes.json")
}

pub static CHOICES: LazyLock<Mutex<Choices>> =
    LazyLock::new(|| Mutex::new(std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()));

pub fn save(c: &Choices) -> std::io::Result<()> {
    *CHOICES.lock().expect("themes") = c.clone();
    let _ = std::fs::create_dir_all(crate::paths::data_dir());
    std::fs::write(file(), serde_json::to_string_pretty(c).unwrap_or_default())
}

/// A code ("AUTO" or a theme's) as a panel's setting value.
pub fn value_of(code: &str) -> Option<u8> {
    if code.eq_ignore_ascii_case("AUTO") {
        return Some(0);
    }
    CODES.iter().position(|(c, _)| c.eq_ignore_ascii_case(code)).map(|i| i as u8 + 1)
}

/// The setting the app wants on the panel with this name, if any.
pub fn wanted(c: &Choices, name: &str) -> Option<u8> {
    let own = c.panels.get(name).map(|s| s.trim()).filter(|s| !s.is_empty());
    let g = c.global.trim();
    value_of(own.unwrap_or(g)).filter(|_| own.is_some() || !g.is_empty())
}

pub fn wanted_now(name: &str) -> Option<u8> {
    wanted(&CHOICES.lock().expect("themes"), name)
}

/// A picture of the same screen (flight, a Drake Cutlass) in each theme, from the simulator.
pub fn picture(code: &str) -> Option<&'static [u8]> {
    Some(match code {
        "DRAK" => include_bytes!("../assets/themes/DRAK.jpg"),
        "ORIG" => include_bytes!("../assets/themes/ORIG.jpg"),
        "AEGS" => include_bytes!("../assets/themes/AEGS.jpg"),
        "ANVL" => include_bytes!("../assets/themes/ANVL.jpg"),
        "RSI" => include_bytes!("../assets/themes/RSI.jpg"),
        "RSIZ" => include_bytes!("../assets/themes/RSIZ.jpg"),
        "MISC" => include_bytes!("../assets/themes/MISC.jpg"),
        "CRUS" => include_bytes!("../assets/themes/CRUS.jpg"),
        "ARGO" => include_bytes!("../assets/themes/ARGO.jpg"),
        "CNOU" => include_bytes!("../assets/themes/CNOU.jpg"),
        "BANU" => include_bytes!("../assets/themes/BANU.jpg"),
        "XIAN" => include_bytes!("../assets/themes/XIAN.jpg"),
        "GAMA" => include_bytes!("../assets/themes/GAMA.jpg"),
        "GRIN" => include_bytes!("../assets/themes/GRIN.jpg"),
        "GREY" => include_bytes!("../assets/themes/GREY.jpg"),
        "KRIG" => include_bytes!("../assets/themes/KRIG.jpg"),
        "VNCL" => include_bytes!("../assets/themes/VNCL.jpg"),
        "ESPR" => include_bytes!("../assets/themes/ESPR.jpg"),
        "TMBL" => include_bytes!("../assets/themes/TMBL.jpg"),
        "RACE" => include_bytes!("../assets/themes/RACE.jpg"),
        "TRIP" => include_bytes!("../assets/themes/TRIP.jpg"),
        "GLASS" => include_bytes!("../assets/themes/GLASS.jpg"),
        "STEAM" => include_bytes!("../assets/themes/STEAM.jpg"),
        "PHOS" => include_bytes!("../assets/themes/PHOS.jpg"),
        "USER" => include_bytes!("../assets/themes/USER.jpg"),
        "VECT" => include_bytes!("../assets/themes/VECT.jpg"),
        "NIGHT" => include_bytes!("../assets/themes/NIGHT.jpg"),
        "HIVIS" => include_bytes!("../assets/themes/HIVIS.jpg"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_the_firmware() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../firmware/lib/vmfd_core/src/vmfd_theme.c")).unwrap();
        let fw: Vec<&str> = src.match_indices(".code = \"").map(|(i, m)| src[i + m.len()..].split('"').next().unwrap()).collect();
        let ours: Vec<&str> = CODES.iter().map(|(c, _)| *c).collect();
        assert_eq!(fw, ours);
    }

    #[test]
    fn every_theme_has_a_picture() {
        assert!(CODES.iter().all(|(c, _)| picture(c).is_some_and(|p| p.starts_with(&[0xFF, 0xD8]))));
    }

    #[test]
    fn per_panel_beats_global() {
        let mut c = Choices::default();
        assert_eq!(wanted(&c, "LEFT"), None);
        c.global = "TRIP".into();
        assert_eq!(wanted(&c, "LEFT"), Some(21));
        c.panels.insert("LEFT".into(), "AUTO".into());
        assert_eq!(wanted(&c, "LEFT"), Some(0));
        assert_eq!(wanted(&c, "RIGHT"), Some(21));
        c.panels.insert("RIGHT".into(), String::new());
        assert_eq!(wanted(&c, "RIGHT"), Some(21));
    }
}
