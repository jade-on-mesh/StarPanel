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

/// Each pack's click, page change, power-up and alarm, rendered by the panels' own synthesizer
/// (tools/render_sounds.sh) so the app can play them on this PC, in PACKS' order.
const WAVS: [[&[u8]; 4]; 16] = [
    [include_bytes!("../assets/sounds/DEFAULT-click.wav"), include_bytes!("../assets/sounds/DEFAULT-page.wav"), include_bytes!("../assets/sounds/DEFAULT-powerup.wav"), include_bytes!("../assets/sounds/DEFAULT-alarm.wav")],
    [include_bytes!("../assets/sounds/DRAK-click.wav"), include_bytes!("../assets/sounds/DRAK-page.wav"), include_bytes!("../assets/sounds/DRAK-powerup.wav"), include_bytes!("../assets/sounds/DRAK-alarm.wav")],
    [include_bytes!("../assets/sounds/ORIG-click.wav"), include_bytes!("../assets/sounds/ORIG-page.wav"), include_bytes!("../assets/sounds/ORIG-powerup.wav"), include_bytes!("../assets/sounds/ORIG-alarm.wav")],
    [include_bytes!("../assets/sounds/AEGS-click.wav"), include_bytes!("../assets/sounds/AEGS-page.wav"), include_bytes!("../assets/sounds/AEGS-powerup.wav"), include_bytes!("../assets/sounds/AEGS-alarm.wav")],
    [include_bytes!("../assets/sounds/ANVL-click.wav"), include_bytes!("../assets/sounds/ANVL-page.wav"), include_bytes!("../assets/sounds/ANVL-powerup.wav"), include_bytes!("../assets/sounds/ANVL-alarm.wav")],
    [include_bytes!("../assets/sounds/RSI-click.wav"), include_bytes!("../assets/sounds/RSI-page.wav"), include_bytes!("../assets/sounds/RSI-powerup.wav"), include_bytes!("../assets/sounds/RSI-alarm.wav")],
    [include_bytes!("../assets/sounds/MISC-click.wav"), include_bytes!("../assets/sounds/MISC-page.wav"), include_bytes!("../assets/sounds/MISC-powerup.wav"), include_bytes!("../assets/sounds/MISC-alarm.wav")],
    [include_bytes!("../assets/sounds/ARGO-click.wav"), include_bytes!("../assets/sounds/ARGO-page.wav"), include_bytes!("../assets/sounds/ARGO-powerup.wav"), include_bytes!("../assets/sounds/ARGO-alarm.wav")],
    [include_bytes!("../assets/sounds/CRUS-click.wav"), include_bytes!("../assets/sounds/CRUS-page.wav"), include_bytes!("../assets/sounds/CRUS-powerup.wav"), include_bytes!("../assets/sounds/CRUS-alarm.wav")],
    [include_bytes!("../assets/sounds/BANU-click.wav"), include_bytes!("../assets/sounds/BANU-page.wav"), include_bytes!("../assets/sounds/BANU-powerup.wav"), include_bytes!("../assets/sounds/BANU-alarm.wav")],
    [include_bytes!("../assets/sounds/VNCL-click.wav"), include_bytes!("../assets/sounds/VNCL-page.wav"), include_bytes!("../assets/sounds/VNCL-powerup.wav"), include_bytes!("../assets/sounds/VNCL-alarm.wav")],
    [include_bytes!("../assets/sounds/ESPR-click.wav"), include_bytes!("../assets/sounds/ESPR-page.wav"), include_bytes!("../assets/sounds/ESPR-powerup.wav"), include_bytes!("../assets/sounds/ESPR-alarm.wav")],
    [include_bytes!("../assets/sounds/XNAA-click.wav"), include_bytes!("../assets/sounds/XNAA-page.wav"), include_bytes!("../assets/sounds/XNAA-powerup.wav"), include_bytes!("../assets/sounds/XNAA-alarm.wav")],
    [include_bytes!("../assets/sounds/GREY-click.wav"), include_bytes!("../assets/sounds/GREY-page.wav"), include_bytes!("../assets/sounds/GREY-powerup.wav"), include_bytes!("../assets/sounds/GREY-alarm.wav")],
    [include_bytes!("../assets/sounds/TRIP-click.wav"), include_bytes!("../assets/sounds/TRIP-page.wav"), include_bytes!("../assets/sounds/TRIP-powerup.wav"), include_bytes!("../assets/sounds/TRIP-alarm.wav")],
    [include_bytes!("../assets/sounds/RETRO-click.wav"), include_bytes!("../assets/sounds/RETRO-page.wav"), include_bytes!("../assets/sounds/RETRO-powerup.wav"), include_bytes!("../assets/sounds/RETRO-alarm.wav")],
];
/// The StarScreen jingle the panels play with the splash animation.
const STARTUP: &[u8] = include_bytes!("../assets/sounds/startup.wav");

/// The 16-bit mono samples of one of our WAV files (header skipped), and its rate.
fn pcm(wav: &[u8]) -> (Vec<i16>, u32) {
    let rate = wav.get(24..28).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).unwrap_or(16000);
    (wav.get(44..).unwrap_or(&[]).chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect(), rate)
}

/// The samples of a pack's sound (which: 0 click, 1 page change, 2 power-up, 3 alarm, 4 the startup
/// jingle, any pack).
pub fn samples(pack: &str, which: u8) -> Option<(Vec<i16>, u32)> {
    if which == 4 {
        return Some(pcm(STARTUP));
    }
    let i = PACKS.iter().position(|(code, _, _)| *code == pack)?;
    WAVS.get(i).and_then(|w| w.get(which as usize)).map(|w| pcm(w))
}

/// Plays a pack's sound on this PC (on the companion's speakers), without waiting for it.
pub fn play_here(pack: &str, which: u8) -> bool {
    let Some((s, rate)) = samples(pack, which) else { return false };
    std::thread::spawn(move || {
        let _ = crate::voiceaudio::play(&s, rate, &std::sync::atomic::AtomicBool::new(false));
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn previews_on_this_pc() {
        for (code, _, _) in PACKS {
            for w in 0..4u8 {
                let (s, rate) = samples(code, w).unwrap();
                assert_eq!(rate, 16000);
                assert!(!s.is_empty() && s.iter().any(|x| x.abs() > 500), "{code} {w} is silent");
            }
        }
        let (s, _) = samples("", 4).unwrap();
        assert!(s.len() > 16000 * 3, "the startup jingle runs over three seconds");
        assert!(samples("NOPE", 0).is_none());
    }
}
