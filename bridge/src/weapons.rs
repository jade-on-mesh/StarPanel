//! Weapon names as the game shows them. The telemetry's weapon name is meant to be the display
//! name ("CF-227 Badger Repeater"), but the game sends the class ("KLWE_LaserRepeater_S2") for now.

use std::collections::HashMap;
use std::sync::LazyLock;

static NAMES: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    include_str!("weapon_names.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).collect()
});

/// The in-game name for a weapon name from the telemetry: a display name is kept as it is; a class
/// is looked up (also without suffixes like "_123" or "_Turret"); otherwise it's made readable:
/// "XYZW_PlasmaCannon_S4" -> "Plasma Cannon S4".
pub fn display(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() || raw.contains(' ') || !raw.contains('_') {
        return raw.to_owned();
    }
    let lower = raw.to_ascii_lowercase();
    let mut key = lower.as_str();
    loop {
        if let Some(n) = NAMES.get(key) {
            return (*n).to_owned();
        }
        match key.rsplit_once('_') {
            // Keep at least "maker_kind_size".
            Some((head, _)) if head.matches('_').count() >= 2 => key = head,
            _ => break,
        }
    }
    readable(raw)
}

fn readable(raw: &str) -> String {
    let mut parts: Vec<&str> = raw.split('_').filter(|p| !p.is_empty()).collect();
    // The maker's four-letter code goes; so do trailing numbers.
    if parts.len() > 1 && parts[0].len() == 4 && parts[0].chars().all(|c| c.is_ascii_uppercase()) {
        parts.remove(0);
    }
    while parts.len() > 1 && parts.last().is_some_and(|p| p.chars().all(|c| c.is_ascii_digit())) {
        parts.pop();
    }
    let mut words = Vec::new();
    for p in parts {
        // "LaserRepeater" -> "Laser Repeater"; "S2" stays.
        let mut w = String::new();
        let cs: Vec<char> = p.chars().collect();
        for (i, &c) in cs.iter().enumerate() {
            if i > 0 && c.is_ascii_uppercase() && cs[i - 1].is_ascii_lowercase() {
                words.push(std::mem::take(&mut w));
            }
            w.push(c);
        }
        words.push(w);
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_names_become_the_games_names() {
        assert_eq!(display("KLWE_LaserRepeater_S2"), "CF-227 Badger Repeater");
        assert_eq!(display("klwe_laserrepeater_s3_123"), "CF-337 Panther Repeater");
        assert_eq!(display("AMRS_LaserCannon_S2"), "Omnisky VI Cannon");
        assert_eq!(display("CF-227 Badger Repeater"), "CF-227 Badger Repeater");
        assert_eq!(display("XYZW_PlasmaCannon_S4"), "Plasma Cannon S4");
        assert_eq!(display("XYZW_PlasmaCannon_S4_77"), "Plasma Cannon S4");
        assert_eq!(display(""), "");
    }
}
