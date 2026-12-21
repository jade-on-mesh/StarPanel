//! The game's telemetry settings in USER.cfg: which game channels (LIVE, PTU…) have them, and
//! switching them on with one click (the old file is kept next to it first).
//!
//! The three settings StarScreen needs: telemetry itself, actions from the panels' buttons, and the
//! performance numbers for the PERF page. The game reads USER.cfg when it starts.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

pub const KEYS: [(&str, &str); 3] = [
    ("server.game.telemetry.enabled", "telemetry"),
    ("server.game.telemetry.trigger.actions.enabled", "panel buttons"),
    ("server.game.telemetry.debug.displayinfo", "the PERF page"),
];

#[derive(Serialize, Clone, Debug)]
pub struct Channel {
    pub name: String,
    pub dir: String,
    /// What's still off (the descriptions in KEYS).
    pub missing: Vec<String>,
}

fn file_in(dir: &Path) -> PathBuf {
    // The game reads user.cfg in any case; keep the name the folder already uses.
    for n in ["USER.cfg", "user.cfg", "User.cfg"] {
        let p = dir.join(n);
        if p.is_file() {
            return p;
        }
    }
    dir.join("USER.cfg")
}

/// The value a key has in the file's text (the last one wins, as in the game).
fn value_of(text: &str, key: &str) -> Option<String> {
    let mut out = None;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with(';') || l.starts_with("--") || l.starts_with("//") || l.starts_with('#') {
            continue;
        }
        let (k, v) = match l.split_once('=') {
            Some((k, v)) => (k.trim(), v.trim()),
            None => match l.split_once(char::is_whitespace) {
                Some((k, v)) => (k.trim(), v.trim()),
                None => continue,
            },
        };
        if k.eq_ignore_ascii_case(key) {
            out = Some(v.trim_matches('"').to_owned());
        }
    }
    out
}

pub fn missing_in(text: &str) -> Vec<String> {
    KEYS.iter().filter(|(k, _)| value_of(text, k).as_deref() != Some("1")).map(|(_, d)| (*d).to_owned()).collect()
}

/// The text with every key set to 1: lines already there are changed, the rest added at the end.
pub fn switched_on(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for (key, _) in KEYS {
        let mut found = false;
        for l in lines.iter_mut() {
            let t = l.trim();
            let k = t.split(['=', ' ', '\t']).next().unwrap_or("");
            if !t.starts_with(';') && k.eq_ignore_ascii_case(key) {
                *l = format!("{key} = 1");
                found = true;
            }
        }
        if !found {
            lines.push(format!("{key} = 1"));
        }
    }
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

/// Every game channel found, with what it's missing.
pub fn status(game_dir: Option<&Path>) -> Vec<Channel> {
    crate::passphrase::channel_dirs(game_dir)
        .into_iter()
        .map(|d| {
            let text = std::fs::read_to_string(file_in(&d)).unwrap_or_default();
            Channel {
                name: d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                dir: d.display().to_string(),
                missing: missing_in(&text),
            }
        })
        .collect()
}

/// Switches telemetry on in one channel's USER.cfg, keeping the old file as USER.cfg.starscreen.bak.
pub fn switch_on(dir: &Path) -> Result<()> {
    let file = file_in(dir);
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    if !old.is_empty() {
        let bak = file.with_extension("cfg.starscreen.bak");
        std::fs::write(&bak, &old).with_context(|| format!("couldn't keep a copy as {}", bak.display()))?;
    }
    std::fs::write(&file, switched_on(&old)).with_context(|| {
        format!("couldn't write {} (if Windows refuses, run StarScreen as administrator once, or add the lines by hand)", file.display())
    })?;
    tracing::info!("telemetry switched on in {}", file.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_sets_the_keys() {
        let text = "r_DisplayInfo = 0\nserver.game.telemetry.enabled = 0\n; server.game.telemetry.debug.displayinfo = 1\nsys_maxfps=144";
        assert_eq!(missing_in(text), vec!["telemetry", "panel buttons", "the PERF page"]);
        let on = switched_on(text);
        assert!(missing_in(&on).is_empty(), "{on}");
        assert!(on.contains("sys_maxfps=144") && on.contains("r_DisplayInfo = 0"), "other settings stay");
        assert_eq!(on.matches("server.game.telemetry.enabled").count(), 1, "changed in place");
        assert!(on.contains("; server.game.telemetry.debug.displayinfo = 1"), "comments stay");
        assert!(missing_in("SERVER.GAME.TELEMETRY.ENABLED 1\nserver.game.telemetry.trigger.actions.enabled=\"1\"\nserver.game.telemetry.debug.displayinfo = 1").is_empty());
    }

    #[test]
    fn writes_with_a_backup() {
        let d = std::env::temp_dir().join(format!("sp-usercfg-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("user.cfg"), "g_language = english\n").unwrap();
        switch_on(&d).unwrap();
        let now = std::fs::read_to_string(d.join("user.cfg")).unwrap();
        assert!(missing_in(&now).is_empty() && now.contains("g_language = english"));
        assert_eq!(std::fs::read_to_string(d.join("user.cfg.starscreen.bak")).unwrap(), "g_language = english\n");
        let _ = std::fs::remove_dir_all(&d);
    }
}
