//! Where things live on this computer. On Windows: StarPanel's own files go in
//! %LOCALAPPDATA%\StarPanel, and the game is under C:\Program Files. On Linux: StarPanel's files go
//! in ~/.local/share/StarPanel, and the game (and Starglance) run in a Wine prefix such as the LUG
//! helper's ~/Games/star-citizen, so the game's files are searched for in the usual prefixes.

use std::path::{Path, PathBuf};

/// StarPanel's own folder: settings, logs, flights, ship models, tokens.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("STARPANEL_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("StarPanel")
    }
    #[cfg(not(windows))]
    {
        xdg_data_home().unwrap_or_else(std::env::temp_dir).join("StarPanel")
    }
}

#[cfg(not(windows))]
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
}

#[cfg(not(windows))]
fn xdg_data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".local").join("share")))
}

/// ~/.config on Linux.
#[cfg(not(windows))]
pub fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| home().map(|h| h.join(".config")))
}

/// Wine prefixes that exist on this computer, most likely first. Empty on Windows.
pub fn wine_prefixes() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        prefixes_from(std::env::var_os("WINEPREFIX").filter(|p| !p.is_empty()).map(PathBuf::from), home())
    }
}

#[cfg(not(windows))]
fn prefixes_from(wineprefix: Option<PathBuf>, home: Option<PathBuf>) -> Vec<PathBuf> {
    {
        let mut out: Vec<PathBuf> = Vec::new();
        let mut add = |p: PathBuf| {
            if p.join("drive_c").is_dir() && !out.contains(&p) {
                out.push(p);
            }
        };
        if let Some(p) = wineprefix {
            add(p);
        }
        let Some(h) = home else { return out };
        // The LUG helper and Lutris install to ~/Games/star-citizen by default.
        add(h.join("Games").join("star-citizen"));
        let mut parents = vec![
            h.join("Games"),
            h.join(".local/share/wineprefixes"),
            h.join(".local/share/bottles/bottles"),
            h.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
        ];
        // Added to Steam as a non-Steam game: <steam>/steamapps/compatdata/<id>/pfx.
        for steam in [h.join(".steam/steam"), h.join(".local/share/Steam"), h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam")] {
            parents.push(steam.join("steamapps/compatdata"));
        }
        for parent in parents {
            let Ok(rd) = std::fs::read_dir(&parent) else { continue };
            let mut kids: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            kids.sort();
            for k in kids {
                add(k.join("pfx"));
                add(k);
            }
        }
        add(h.join(".wine"));
        out
    }
}

/// The Star Citizen folders (the ones holding LIVE, PTU, ...) under a Wine prefix.
pub fn game_in_prefix(prefix: &Path) -> PathBuf {
    prefix.join("drive_c").join("Program Files").join("Roberts Space Industries").join("StarCitizen")
}

/// Every StarCitizen folder that exists, for when no install folder was given.
pub fn game_roots() -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from(r"C:\Program Files\Roberts Space Industries\StarCitizen")];
    v.extend(wine_prefixes().iter().map(|p| game_in_prefix(p)));
    v.into_iter().filter(|p| p.is_dir()).collect()
}

/// Windows' per-user app data folders where Windows apps (such as Starglance) keep their files:
/// %LOCALAPPDATA% on Windows; on Linux, each Wine prefix's users/<name>/AppData/Local.
pub fn windows_local_app_data() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).into_iter().collect();
    for p in wine_prefixes() {
        let Ok(users) = std::fs::read_dir(p.join("drive_c").join("users")) else { continue };
        for u in users.flatten() {
            let d = u.path().join("AppData").join("Local");
            if d.is_dir() {
                v.push(d);
            }
        }
    }
    v
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn finds_the_game_and_app_data_in_a_prefix() {
        let t = std::env::temp_dir().join(format!("sp-paths-{}", std::process::id()));
        let prefix = t.join("Games").join("star-citizen");
        std::fs::create_dir_all(game_in_prefix(&prefix).join("LIVE")).unwrap();
        std::fs::create_dir_all(prefix.join("drive_c/users/jade/AppData/Local/Starglance")).unwrap();
        std::fs::create_dir_all(t.join(".local/share/bottles/bottles/sc/drive_c")).unwrap();
        let found = prefixes_from(None, Some(t.clone()));
        assert_eq!(found, vec![prefix.clone(), t.join(".local/share/bottles/bottles/sc")]);
        assert!(game_in_prefix(&found[0]).join("LIVE").is_dir());
        let _ = std::fs::remove_dir_all(&t);
    }
}
