//! Cockpit sound packs: which maker's clicks, page sounds, power-up and (if wanted) alarm the panels
//! use, and previews of them played on the panels. The sounds are the panels' own synthesizer
//! (firmware vmfd_audio.c): no game audio.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// The packs in the panels' order (vmfd_audio.h): code, name, what it sounds like.
pub const PACKS: &[(&str, &str, &str)] = &[
    ("DEFAULT", "StarScreen", "Clean sine clicks, a plain triple-beep alarm"),
    ("DRAK", "Drake", "Heavy relay clacks, a grinding klaxon"),
    ("ORIG", "Origin", "Soft glass taps, a falling chime"),
    ("AEGS", "Aegis", "Crisp military double ticks, a two-tone alarm"),
    ("ANVL", "Anvil", "Firm two-tone detents, a siren sweep"),
    ("RSI", "RSI", "Classic clicks, a rising tone"),
    ("MISC", "MISC", "Woodblock knocks, utility beeps"),
    ("ARGO", "Argo", "Industrial clunks, a work horn"),
    ("CRUS", "Crusader", "Smooth pings, a bright triple ping"),
    ("BANU", "Banu", "Warbling FM, a wavering alarm"),
    ("VNCL", "Vanduul", "Harsh saw growls, a snarling alarm"),
    ("ESPR", "Esperia", "Rising sweeps, sweeping up three times"),
    ("XNAA", "Aopoa", "Bell chimes, a ringing alarm"),
    ("GREY", "Greycat", "Crackly static clicks, a crackling alarm"),
    ("TRIP", "StarTrip", "Two-note chirps, a rising whoop"),
    ("RETRO", "Retro", "Dry CRT ticks, a ticking alarm"),
];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Config {
    /// A pack code from PACKS; empty: each theme's own.
    #[serde(default)]
    pub pack: String,
    /// The pack's own alarm instead of the shared warning.
    #[serde(default)]
    pub pack_alarm: bool,
}

fn file(d: &Path) -> PathBuf {
    d.join("sounds.json")
}

pub fn load(d: &Path) -> Config {
    std::fs::read(file(d)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(d: &Path, c: &Config) -> Result<()> {
    std::fs::write(file(d), serde_json::to_vec_pretty(c)?)?;
    *CONFIG.lock().expect("sounds") = c.clone();
    GEN.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

pub static CONFIG: LazyLock<Mutex<Config>> = LazyLock::new(|| Mutex::new(Config::default()));
/// Bumped on each change: every panel session sends the settings again.
pub static GEN: AtomicU32 = AtomicU32::new(1);
/// The latest preview asked for: (number, the panels' value: pack * 4 + which).
pub static PREVIEW: Mutex<(u32, u8)> = Mutex::new((0, 0));

pub fn init(d: &Path) {
    *CONFIG.lock().expect("sounds") = load(d);
}

/// The panels' setting value for the pack: 0 the theme's own, else index + 1.
pub fn pack_value(c: &Config) -> u8 {
    PACKS.iter().position(|(code, _, _)| *code == c.pack).map(|i| i as u8 + 1).unwrap_or(0)
}

/// Plays a pack's sound on every panel (which: 0 click, 1 page change, 2 power-up, 3 alarm).
pub fn preview(pack: &str, which: u8) -> bool {
    let Some(i) = PACKS.iter().position(|(code, _, _)| *code == pack) else { return false };
    let mut p = PREVIEW.lock().expect("sounds preview");
    *p = (p.0.wrapping_add(1), i as u8 * 4 + which.min(3));
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn values_for_the_panels() {
        let mut c = super::Config::default();
        assert_eq!(super::pack_value(&c), 0);
        c.pack = "AEGS".into();
        assert_eq!(super::pack_value(&c), 4);
        assert!(super::preview("DRAK", 3));
        assert_eq!(super::PREVIEW.lock().unwrap().1, 7);
        assert!(!super::preview("NOPE", 0));
        assert_eq!(super::PACKS.len(), 16);
    }
}
