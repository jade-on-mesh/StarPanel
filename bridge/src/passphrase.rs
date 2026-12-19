//! Finds the telemetry passphrase that the game saved in the player's profile, so the player
//! doesn't have to paste it. Profiles live at
//! `<install>\StarCitizen\<LIVE|PTU|...>\USER\Client\<n>\Profiles\default\attributes.xml`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const DEFAULT_ROOTS: &[&str] = &[
    r"C:\Program Files\Roberts Space Industries\StarCitizen\LIVE",
    r"C:\Program Files\Roberts Space Industries\StarCitizen\PTU",
    r"C:\Program Files\Roberts Space Industries\StarCitizen\EPTU",
    r"C:\Program Files\Roberts Space Industries\StarCitizen\TECH-PREVIEW",
];

fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|e| e.path())
}

/// Every attributes.xml under a channel root, newest first.
fn profiles(root: &Path) -> Vec<PathBuf> {
    let Some(clients) = child(root, "USER").and_then(|u| child(&u, "Client")) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(clients) else {
        return Vec::new();
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|c| {
            let f = child(&child(&child(&c.path(), "Profiles")?, "default")?, "attributes.xml")?;
            let t = fs::metadata(&f).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            Some((t, f))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().map(|(_, f)| f).collect()
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// The `GameTelemetryPassphrase` attribute value in one profile XML, if set and valid.
pub fn passphrase_in(xml: &str) -> Option<String> {
    for tag in xml.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        if !tag.starts_with("Attr") || !tag.contains("\"GameTelemetryPassphrase\"") {
            continue;
        }
        let value = tag.split("value=\"").nth(1)?.split('"').next()?;
        let value = unescape(value).trim().to_owned();
        let ok = !value.is_empty() && value.len() <= 128 && value.chars().all(|c| c.is_ascii_graphic() || c == ' ');
        return ok.then_some(value);
    }
    None
}

/// The game's channel folders (LIVE, PTU, ...) that exist, for the given install folder or the
/// default installs.
pub fn channel_dirs(game_dir: Option<&Path>) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = match game_dir {
        Some(dir) => {
            let mut v = vec![dir.to_path_buf()];
            for ch in ["LIVE", "PTU", "EPTU", "TECH-PREVIEW"] {
                v.push(dir.join(ch));
            }
            v
        }
        None => DEFAULT_ROOTS.iter().map(PathBuf::from).collect(),
    };
    roots.into_iter().filter(|r| r.is_dir()).collect()
}

/// Searches the given install folder (or the default installs) for a saved passphrase.
pub fn lookup(game_dir: Option<&Path>) -> Option<(String, PathBuf)> {
    let roots: Vec<PathBuf> = match game_dir {
        Some(dir) => {
            // Accept the StarCitizen folder or one channel folder.
            let mut v = vec![dir.to_path_buf()];
            for ch in ["LIVE", "PTU", "EPTU", "TECH-PREVIEW"] {
                v.push(dir.join(ch));
            }
            v
        }
        None => DEFAULT_ROOTS.iter().map(PathBuf::from).collect(),
    };
    let mut files: Vec<PathBuf> = roots.iter().filter(|r| r.is_dir()).flat_map(|r| profiles(r)).collect();
    files.sort_by_key(|f| std::cmp::Reverse(fs::metadata(f).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)));
    files.into_iter().find_map(|f| {
        let xml = fs::read_to_string(&f).ok()?;
        passphrase_in(&xml).map(|p| (p, f))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_unescapes_the_attribute() {
        let xml = r#"<Attributes><Attr name="Other" value="1"/><Attr name="GameTelemetryPassphrase" value="a&amp;b"/></Attributes>"#;
        assert_eq!(passphrase_in(xml).as_deref(), Some("a&b"));
    }

    #[test]
    fn empty_or_missing_is_none() {
        assert_eq!(passphrase_in(r#"<Attr name="GameTelemetryPassphrase" value="  "/>"#), None);
        assert_eq!(passphrase_in(r#"<Attr name="X" value="y"/>"#), None);
    }
}
