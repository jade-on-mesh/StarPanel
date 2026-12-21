//! Reads kills, deaths and destroyed vehicles from the game's own log (Game.log in the channel
//! folder), for the combat log and the session's kill count. The telemetry SDK doesn't report
//! these. Only lines written after the bridge starts are read.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// Something the log said happened.
#[derive(Debug, Clone, PartialEq)]
pub enum LogEvent {
    /// An actor died: victim, killer, weapon, damage type.
    ActorDeath { utc_ms: i64, victim: String, killer: String, weapon: String, damage: String },
    /// A vehicle reached destruction level `level` (1 disabled, 2 destroyed).
    VehicleDestroyed { utc_ms: i64, vehicle: String, driver: String, cause: String, level: u8 },
    /// A line saying a refinery order finished (the whole line, to match the station).
    RefineryDone(String),
}

fn quoted_after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    let i = line.find(marker)? + marker.len();
    let rest = &line[i..];
    let a = rest.find('\'')? + 1;
    let z = rest[a..].find('\'')? + a;
    Some(&rest[a..z])
}

fn timestamp(line: &str) -> i64 {
    line.strip_prefix('<')
        .and_then(|r| r.split('>').next())
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map_or(0, |t| t.timestamp_millis())
}

/// Parses one log line.
pub fn parse_line(line: &str) -> Option<LogEvent> {
    if line.contains("<Actor Death>") {
        Some(LogEvent::ActorDeath {
            utc_ms: timestamp(line),
            victim: quoted_after(line, "CActor::Kill:")?.to_owned(),
            killer: quoted_after(line, "killed by")?.to_owned(),
            weapon: quoted_after(line, "using").unwrap_or("").to_owned(),
            damage: quoted_after(line, "damage type").unwrap_or("").to_owned(),
        })
    } else if line.contains("<Vehicle Destruction>") {
        let level = line
            .split("destroy level ")
            .nth(1)
            .and_then(|r| r.split(" to ").nth(1))
            .and_then(|r| r.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        Some(LogEvent::VehicleDestroyed {
            utc_ms: timestamp(line),
            vehicle: quoted_after(line, "Vehicle")?.to_owned(),
            driver: quoted_after(line, "driven by").unwrap_or("").to_owned(),
            cause: quoted_after(line, "caused by").unwrap_or("").to_owned(),
            level,
        })
    } else if crate::refinery::is_done_line(line) {
        Some(LogEvent::RefineryDone(line.chars().take(400).collect()))
    } else {
        None
    }
}

/// "ANVL_Hornet_F7A_Mk2_8912345" -> "ANVL Hornet F7A Mk2"; NPC actor names -> "NPC".
pub fn tidy_name(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("pu_") || lower.contains("_npc_") || lower.starts_with("npc_") || lower.contains("_ai_") {
        return "NPC".to_owned();
    }
    let mut parts: Vec<&str> = s.split('_').collect();
    while parts.len() > 1 && parts.last().is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        parts.pop();
    }
    parts.join(" ")
}

/// Weapon name as the game shows it: "KLWE_LaserRepeater_S3_123" -> "CF-337 Panther Repeater".
pub fn tidy_weapon(s: &str) -> String {
    crate::weapons::display(s)
}

/// Turns an event into a combat log entry (kind, text) from the player's point of view.
pub fn describe(e: &LogEvent, player: &str) -> Option<(char, String)> {
    let me = |n: &str| !player.is_empty() && n.eq_ignore_ascii_case(player);
    match e {
        LogEvent::ActorDeath { victim, killer, weapon, damage, .. } => {
            let how = if weapon.is_empty() || weapon == "unknown" { damage.clone() } else { tidy_weapon(weapon) };
            if me(victim) {
                if me(killer) || killer.is_empty() || killer == "unknown" {
                    Some(('D', format!("You died ({})", if damage.is_empty() { "unknown" } else { damage })))
                } else {
                    Some(('D', format!("Killed by {} ({how})", tidy_name(killer))))
                }
            } else if me(killer) {
                Some(('K', format!("Killed {} ({how})", tidy_name(victim))))
            } else {
                None
            }
        }
        LogEvent::RefineryDone(_) => None,
        LogEvent::VehicleDestroyed { vehicle, driver, cause, level, .. } => {
            let v = tidy_name(vehicle);
            let what = if *level >= 2 { "destroyed" } else { "disabled" };
            if me(cause) && !me(driver) {
                Some(('V', format!("{v} {what}")))
            } else if me(driver) && *level >= 1 {
                let by = if cause.is_empty() || me(cause) || cause == "unknown" { String::new() } else { format!(" by {}", tidy_name(cause)) };
                Some(('V', format!("Your {v} {what}{by}")))
            } else {
                None
            }
        }
    }
}

fn newest_log(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .map(|d| d.join("Game.log"))
        .filter(|p| p.is_file())
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

/// Follows Game.log on a thread and sends what it finds. Starts at the end of the current file;
/// when the game starts a new log (the file shrinks or is replaced), reads the new one from the top.
pub fn follow(game_dir: Option<PathBuf>, tx: mpsc::Sender<LogEvent>) {
    std::thread::spawn(move || {
        let dirs = crate::passphrase::channel_dirs(game_dir.as_deref());
        let mut path: Option<PathBuf> = None;
        let mut pos: u64 = 0;
        let mut partial = String::new();
        let mut first = true;
        loop {
            if let Some(p) = newest_log(&dirs) {
                let len = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                if path.as_deref() != Some(p.as_path()) || len < pos {
                    pos = if first { len } else { 0 };
                    partial.clear();
                    if path.is_none() {
                        tracing::info!("reading the combat log from {}", p.display());
                    }
                    path = Some(p.clone());
                }
                first = false;
                if len > pos {
                    if let Ok(chunk) = read_from(&p, pos, len) {
                        pos = len;
                        partial.push_str(&String::from_utf8_lossy(&chunk));
                        while let Some(i) = partial.find('\n') {
                            let line: String = partial.drain(..=i).collect();
                            if let Some(e) = parse_line(line.trim_end()) {
                                if tx.send(e).is_err() {
                                    return;
                                }
                            }
                        }
                    }
                }
            } else {
                first = false;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

fn read_from(p: &Path, from: u64, to: u64) -> std::io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(p)?;
    f.seek(SeekFrom::Start(from))?;
    let mut buf = Vec::with_capacity((to - from).min(4 << 20) as usize);
    f.take((to - from).min(4 << 20)).read_to_end(&mut buf)?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEATH: &str = "<2026-12-19T09:41:20.123Z> [Notice] <Actor Death> CActor::Kill: 'PU_Human_Enemy_GroundCombat_NPC_Pirate_123' [200000000001] in zone 'AEGS_Gladius_42' killed by 'Jade' [200000000002] using 'KLWE_LaserRepeater_S3_123' [Class KLWE_LaserRepeater_S3] with damage type 'Combat' from direction x: 0.1, y: 0.2, z: 0.3 [Team_ActorTech][Actor]";
    const VEH: &str = "<2026-12-19T09:41:22.000Z> [Notice] <Vehicle Destruction> CVehicle::OnAdvanceDestroyLevel: Vehicle 'ANVL_Hornet_F7A_Mk2_8912345' [8912345] in zone 'Stanton2' [pos x: 1, y: 2, z: 3 vel x: 0, y: 0, z: 0] driven by 'PU_Pilot_NPC_7' [111] advanced from destroy level 1 to 2 caused by 'Jade' [222] with 'Combat' [Team_VehicleFeatures][Vehicle]";

    #[test]
    fn a_kill_by_the_player() {
        let e = parse_line(DEATH).unwrap();
        assert_eq!(describe(&e, "Jade"), Some(('K', "Killed NPC (CF-337 Panther Repeater)".to_owned())));
        assert_eq!(describe(&e, "Someone"), None);
        assert!(matches!(e, LogEvent::ActorDeath { utc_ms, .. } if utc_ms > 1_700_000_000_000));
    }

    #[test]
    fn a_vehicle_the_player_destroyed() {
        let e = parse_line(VEH).unwrap();
        assert_eq!(describe(&e, "jade"), Some(('V', "ANVL Hornet F7A Mk2 destroyed".to_owned())));
    }

    #[test]
    fn other_lines_are_ignored() {
        assert_eq!(parse_line("<2026-12-19T09:41:22.000Z> [Notice] <Join PU> joined"), None);
    }
}
