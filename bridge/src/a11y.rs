//! Accessibility, set in the app and sent to every panel: colour-blind safe lamps, bigger text,
//! read aloud (hold a readout to hear it, in this PC's own voice) and single-switch scanning.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};

use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Config {
    #[serde(default)]
    pub shapes: bool,
    #[serde(default)]
    pub big: bool,
    #[serde(default)]
    pub speak: bool,
    #[serde(default)]
    pub scan: bool,
    /// Scanning step, tenths of a second (5..=50).
    #[serde(default = "default_step")]
    pub scan_tenths: u8,
}

fn default_step() -> u8 {
    15
}

impl Default for Config {
    fn default() -> Self {
        Config { shapes: false, big: false, speak: false, scan: false, scan_tenths: default_step() }
    }
}

impl Config {
    /// The panels' bits (A11Y_* in the firmware).
    pub fn bits(&self) -> u8 {
        u8::from(self.shapes) | u8::from(self.big) << 1 | u8::from(self.speak) << 2 | u8::from(self.scan) << 3
    }
}

fn file(d: &Path) -> PathBuf {
    d.join("accessibility.json")
}

pub fn init(d: &Path) {
    *CONFIG.lock().expect("a11y") = std::fs::read(file(d)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
}

pub fn save(d: &Path, c: &Config) -> Result<()> {
    std::fs::write(file(d), serde_json::to_vec_pretty(c)?)?;
    *CONFIG.lock().expect("a11y") = c.clone();
    GEN.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

pub static CONFIG: LazyLock<Mutex<Config>> = LazyLock::new(|| Mutex::new(Config::default()));
/// Bumped on each change: every panel session sends the settings again.
pub static GEN: AtomicU32 = AtomicU32::new(1);

/// A readout's text as the panel sent it, made easier to hear: "11M/S" → "11 metres a second".
pub fn spoken(text: &str) -> String {
    let mut s = String::new();
    for word in text.split_whitespace() {
        let lower = word.to_lowercase();
        let (num, unit) = lower.split_at(lower.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == ',')).unwrap_or(lower.len()));
        let unit_words = match unit.trim_end_matches(',') {
            "m/s" => Some("metres a second"),
            "km/h" => Some("kilometres an hour"),
            "g" if !num.is_empty() => Some("G"),
            "%" => Some("percent"),
            "km" if !num.is_empty() => Some("kilometres"),
            "m" if !num.is_empty() => Some("metres"),
            "s" if !num.is_empty() => Some("seconds"),
            "°" => Some("degrees"),
            _ => None,
        };
        if !s.is_empty() {
            s.push(' ');
        }
        match unit_words {
            Some(u) if !num.is_empty() => {
                s.push_str(num);
                s.push(' ');
                s.push_str(u);
                if unit.ends_with(',') {
                    s.push(',');
                }
            }
            Some(u) if word.len() == unit.len() => s.push_str(u),
            _ => s.push_str(word),
        }
    }
    s.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readouts_read_well() {
        assert_eq!(spoken("11M/S, 1.4 G"), "11 metres a second, 1.4 G");
        assert_eq!(spoken("Hydrogen Fuel, 93%, 92%, Quantum Fuel"), "Hydrogen Fuel, 93 percent, 92 percent, Quantum Fuel");
        assert_eq!(spoken("SHIELD, 100 %"), "SHIELD, 100 percent");
        assert_eq!(spoken("GEAR"), "GEAR");
    }

    #[test]
    fn bits_match_the_firmware() {
        let c = Config { shapes: true, big: false, speak: true, scan: true, scan_tenths: 15 };
        assert_eq!(c.bits(), 1 | 4 | 8);
    }
}
