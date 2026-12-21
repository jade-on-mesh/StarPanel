//! Voice on the PC: say "<wake word> <command>" to change pages or press game actions, and hear
//! spoken warnings. Uses Windows' built-in speech engine through a small PowerShell helper
//! (assets/voice.ps1), so nothing extra is installed. On Linux a shell helper (assets/voice.sh)
//! speaks warnings with speech-dispatcher or espeak-ng; voice commands are Windows-only for now. Panels have no microphone or speaker for
//! this; the PC's are used.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

#[cfg(windows)]
const SCRIPT: &str = include_str!("../assets/voice.ps1");
#[cfg(not(windows))]
const SCRIPT: &str = include_str!("../assets/voice.sh");

/// What a recognised phrase does.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// Show a page on the panel you used last.
    Page(&'static str),
    /// Press a game action; `want` skips the press when the ship is already in that state.
    Action { action: &'static str, field: u16, want: Option<bool> },
    /// Say hull, shields, fuel and location.
    Status,
    /// Combat page on the main panel, systems on the next.
    BattleStations,
    /// Type /showlocation in the game (the Locate button).
    Locate,
    /// Say where you are and the way to the destination.
    WhereAmI,
}

/// The audio inputs voice commands can listen to (Windows; empty elsewhere).
pub fn list_mics() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let path = std::env::temp_dir().join("starscreen-voice.ps1");
        if std::fs::write(&path, SCRIPT).is_err() {
            return Vec::new();
        }
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&path)
            .arg("-ListMics")
            .creation_flags(0x0800_0000)
            .output();
        return match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.strip_prefix("MIC ")).map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect(),
            Err(_) => Vec::new(),
        };
    }
    #[cfg(not(windows))]
    Vec::new()
}

/// Every phrase the recogniser listens for (after the wake word).
pub fn phrases() -> Vec<(&'static str, Cmd)> {
    use Cmd::*;
    let mut v: Vec<(&'static str, Cmd)> = vec![
        ("locate", Locate),
        ("where am i", WhereAmI),
        ("directions", WhereAmI),
        ("show flight", Page("FLT")),
        ("show ship", Page("SHIP")),
        ("show power", Page("SYS")),
        ("show systems", Page("SYS")),
        ("show quantum", Page("QT")),
        ("show weapons", Page("WPN")),
        ("show flight control", Page("IFCS")),
        ("show operations", Page("OPS")),
        ("show vitals", Page("VIT")),
        ("show navigation", Page("NAV")),
        ("show map", Page("MAP")),
        ("show star map", Page("MAP")),
        ("show performance", Page("PERF")),
        ("show combat", Page("CMBT")),
        ("show target", Page("CMBT")),
        ("show mission", Page("MSN")),
        ("show contract", Page("MSN")),
        ("show trade", Page("TRADE")),
        ("show recorder", Page("LOG")),
        ("show debrief", Page("LOG")),
        ("show wing", Page("WING")),
        ("show settings", Page("SET")),
        ("status report", Status),
        ("battle stations", BattleStations),
        ("red alert", BattleStations),
    ];
    let a = |action, field, want| Action { action, field, want };
    v.extend([
        ("gear down", a("v_toggle_landing_system", id::GEAR, Some(true))),
        ("gear up", a("v_toggle_landing_system", id::GEAR, Some(false))),
        ("lights on", a("v_lights", id::LIGHTS, Some(true))),
        ("lights off", a("v_lights", id::LIGHTS, Some(false))),
        ("open doors", a("v_toggle_all_doors", id::DOOR_OPEN, Some(true))),
        ("close doors", a("v_toggle_all_doors", id::DOOR_OPEN, Some(false))),
        ("lock doors", a("v_toggle_all_doorlocks", id::DOOR_LOCK, Some(true))),
        ("unlock doors", a("v_toggle_all_doorlocks", id::DOOR_LOCK, Some(false))),
        ("power on", a("v_power_toggle", id::PWR_PLANTS, Some(true))),
        ("power off", a("v_power_toggle", id::PWR_PLANTS, Some(false))),
        ("shields on", a("v_power_toggle_shields", id::PWR_SHIELD_GEN, Some(true))),
        ("shields off", a("v_power_toggle_shields", id::PWR_SHIELD_GEN, Some(false))),
        ("engines on", a("v_power_toggle_thrusters", id::PWR_ENGINES, Some(true))),
        ("engines off", a("v_power_toggle_thrusters", id::PWR_ENGINES, Some(false))),
        ("weapons on", a("v_power_toggle_weapons", id::PWR_WEAPONS, Some(true))),
        ("weapons off", a("v_power_toggle_weapons", id::PWR_WEAPONS, Some(false))),
        ("nav mode", a("v_master_mode_set_nav", 0, None)),
        ("combat mode", a("v_master_mode_set_scm", 0, None)),
        ("quantum mode", a("v_set_quantum_mode", 0, None)),
        ("decouple", a("v_ifcs_vector_decoupling_toggle", id::IFCS_COUPLED, Some(false))),
        ("couple", a("v_ifcs_vector_decoupling_toggle", id::IFCS_COUPLED, Some(true))),
        ("night vision", a("v_light_amplification_toggle", 0, None)),
        ("request landing", a("v_atc_request", 0, None)),
        ("flight ready", a("v_flightready", 0, None)),
        ("ping", a("v_invoke_ping", 0, None)),
    ]);
    v
}

/// Whether the ship is already in the wanted state for an action's field.
pub fn already(snap: &Snapshot, field: u16, want: bool) -> bool {
    match (field, snap.get(field)) {
        (_, Value::Bool(b)) => *b == want,
        (f, Value::U8(g)) if f == id::GEAR => (*g == 3 || *g == 2) == want,
        (f, Value::U8(d)) if f == id::DOOR_OPEN => (*d == 1) == want,
        (f, Value::U8(l)) if f == id::DOOR_LOCK => (*l == 2) == want,
        (f, Value::U8(c)) if f == id::IFCS_COUPLED => (*c == 3) == want,
        _ => false,
    }
}

/// Watches the snapshot for things worth saying out loud. Each warning speaks once, then waits
/// for its condition to clear.
#[derive(Default)]
pub struct Announcer {
    active: std::collections::HashSet<&'static str>,
    last_said: Option<Instant>,
    /// When the ship's power came on (gauges read 0 until then, and for a moment after).
    powered_since: Option<Instant>,
    /// Shields have been up since the generator came on: only then can they go "down".
    shields_were_up: bool,
}

fn fv(s: &Snapshot, f: u16) -> Option<f32> {
    match s.get(f) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn uv(s: &Snapshot, f: u16) -> u8 {
    match s.get(f) {
        Value::U8(v) => *v,
        _ => 0,
    }
}

/// Gauges settle this long after the ship powers up before they can raise a warning.
const SETTLE: Duration = Duration::from_secs(3);

impl Announcer {
    /// The warning to say now, if any. Each says what is actually happening: nothing is announced
    /// about an unpowered ship (its gauges read 0), shields charging after the generator comes on
    /// aren't "down", and a warning repeats only after its condition clears.
    pub fn check(&mut self, s: &Snapshot, now: Instant) -> Option<String> {
        if !matches!(s.get(id::VEH_PRESENT), Value::Bool(true)) {
            self.active.clear();
            self.powered_since = None;
            self.shields_were_up = false;
            return None;
        }
        let b = |f| matches!(s.get(f), Value::Bool(true));
        // Power: unknown counts as on (older game builds don't say), off silences everything.
        let powered = !matches!(s.get(id::PWR_PLANTS), Value::Bool(false));
        if !powered {
            self.active.clear();
            self.powered_since = None;
            self.shields_were_up = false;
            return None;
        }
        let since = *self.powered_since.get_or_insert(now);
        let settled = now.duration_since(since) >= SETTLE;

        let hull = fv(s, id::HULL).unwrap_or(1.0);
        let shield = fv(s, id::SHIELD_LEVEL);
        let gen_on = b(id::PWR_SHIELD_GEN);
        if !gen_on {
            self.shields_were_up = false;
            self.active.remove("shields");
        } else if shield.is_some_and(|v| v > 0.3) {
            self.shields_were_up = true;
        }
        let shields_down = gen_on && self.shields_were_up && shield.is_some_and(|v| v < 0.05);
        let h2 = fv(s, id::H2_FUEL).filter(|_| settled);
        let qf = fv(s, id::QT_FUEL).filter(|_| settled);
        let conds: [(&'static str, bool, bool, &'static str); 9] = [
            ("emp", b(id::EMP), false, "Warning. Power failure."),
            ("missile", matches!(uv(s, id::ANN_MISL), 3..=6), false, "Warning. Incoming missile."),
            ("hull25", settled && hull < 0.25, hull > 0.35, "Warning. Hull integrity critical."),
            ("hull50", settled && hull < 0.5, hull > 0.6, "Hull integrity fifty percent."),
            ("shields", shields_down, shield.is_some_and(|v| v > 0.3), "Shields down."),
            ("h2", h2.is_some_and(|v| v < 0.15), h2.is_some_and(|v| v > 0.25), "Hydrogen fuel low."),
            ("qtfuel", qf.is_some_and(|v| v < 0.1), qf.is_some_and(|v| v > 0.2), "Quantum fuel low."),
            ("qtready", uv(s, id::QT_STATE) == 3 && fv(s, id::QT_CALIB).is_some_and(|v| v >= 0.999), uv(s, id::QT_STATE) != 3, "Quantum drive calibrated."),
            ("arrive", uv(s, id::QT_STATE) == 4 && fv(s, id::QT_ETA).is_some_and(|v| v < 5.0 && v > 0.0), uv(s, id::QT_STATE) != 4, "Arriving."),
        ];
        let mut say = None;
        for (key, on, clear, text) in conds {
            let was = self.active.contains(key);
            // Hysteresis: a warning re-arms only once its clear condition holds (or it simply stops for flags).
            if on && !was {
                self.active.insert(key);
                if say.is_none() {
                    say = Some(text.to_owned());
                }
            } else if was && (clear || (!on && !matches!(key, "hull25" | "hull50" | "shields" | "h2" | "qtfuel"))) {
                self.active.remove(key);
            }
        }
        if say.is_some() {
            if self.last_said.is_some_and(|t| now.duration_since(t) < Duration::from_millis(1500)) && !say.as_deref().unwrap_or("").starts_with("Warning") {
                return None;
            }
            self.last_said = Some(now);
        }
        say
    }
}

/// A spoken summary for "status report".
pub fn status_report(s: &Snapshot) -> String {
    let pct = |f| fv(s, f).map(|v| format!("{:.0} percent", v * 100.0));
    let place = match (s.get(id::LOC_PLACE), s.get(id::LOC_BODY)) {
        (Value::Str(p), _) if !p.is_empty() => p.clone(),
        (_, Value::Str(b)) if !b.is_empty() => b.clone(),
        _ => "unknown location".to_owned(),
    };
    let mut parts = Vec::new();
    if let Some(h) = pct(id::HULL) {
        parts.push(format!("Hull {h}"));
    }
    if let Some(sh) = pct(id::SHIELD_LEVEL) {
        parts.push(format!("shields {sh}"));
    }
    if let Some(f) = pct(id::H2_FUEL) {
        parts.push(format!("hydrogen {f}"));
    }
    if let Some(q) = pct(id::QT_FUEL) {
        parts.push(format!("quantum fuel {q}"));
    }
    parts.push(format!("location {place}"));
    parts.join(", ") + "."
}

pub enum Heard {
    Ready,
    Info(String),
    NoRecognizer(String),
    Phrase(String, f32),
}

pub struct Voice {
    child: Child,
    stdin: ChildStdin,
    pub rx: mpsc::Receiver<Heard>,
    pub wake: String,
    pub list: Vec<(&'static str, Cmd)>,
}

impl Voice {
    /// Starts the helper. `listen` false: speech only (no microphone).
    pub fn start(wake: &str, listen: bool, voice_name: Option<&str>, mic: Option<&str>) -> anyhow::Result<Voice> {
        #[cfg(windows)]
        let mut cmd = {
            let path = std::env::temp_dir().join("starscreen-voice.ps1");
            std::fs::write(&path, SCRIPT)?;
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"]).arg(&path);
            c
        };
        #[cfg(not(windows))]
        let mut cmd = {
            let mut c = Command::new("sh");
            c.arg("-c").arg(SCRIPT).arg("starscreen-voice");
            c
        };
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console pops up from StarScreen.exe
        }
        let mut child = cmd.spawn()?;
        let mut stdin = child.stdin.take().ok_or_else(|| anyhow::anyhow!("no stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow::anyhow!("no stdout"))?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let msg = if line == "READY" {
                    Heard::Ready
                } else if let Some(i) = line.strip_prefix("INFO ") {
                    Heard::Info(i.to_owned())
                } else if let Some(r) = line.strip_prefix("NOREC ") {
                    Heard::NoRecognizer(r.to_owned())
                } else if let Some(h) = line.strip_prefix("HEARD ") {
                    let (text, conf) = h.rsplit_once('|').unwrap_or((h, "1"));
                    Heard::Phrase(text.to_owned(), conf.replace(',', ".").parse().unwrap_or(0.0))
                } else {
                    continue;
                };
                if tx.send(msg).is_err() {
                    break;
                }
            }
        });
        let list = phrases();
        if let Some(v) = voice_name {
            writeln!(stdin, "VOICE {v}")?;
        }
        if let Some(m) = mic.filter(|m| !m.trim().is_empty()) {
            writeln!(stdin, "MIC {}", m.trim())?;
        }
        if listen {
            let all: Vec<&str> = list.iter().map(|(p, _)| *p).collect();
            writeln!(stdin, "PHRASES {}|{}", wake, all.join("|"))?;
        }
        stdin.flush()?;
        Ok(Voice { child, stdin, rx, wake: wake.to_owned(), list })
    }

    pub fn say(&mut self, text: &str) {
        let clean: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
        let _ = writeln!(self.stdin, "SAY {clean}");
        let _ = self.stdin.flush();
    }

    /// The command for a recognised sentence ("computer gear down").
    pub fn command_for(&self, sentence: &str) -> Option<(&'static str, Cmd)> {
        let s = sentence.to_lowercase();
        let rest = s.strip_prefix(&self.wake.to_lowercase()).unwrap_or(&s).trim().to_owned();
        self.list.iter().find(|(p, _)| *p == rest).cloned()
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_are_unique() {
        let p = phrases();
        let mut seen = std::collections::HashSet::new();
        for (ph, _) in &p {
            assert!(seen.insert(*ph), "duplicate phrase {ph}");
        }
    }

    #[test]
    fn a_warning_speaks_once_until_it_clears() {
        let mut a = Announcer::default();
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::ANN_MISL, Value::U8(5));
        let t = Instant::now();
        assert_eq!(a.check(&s, t).as_deref(), Some("Warning. Incoming missile."));
        assert_eq!(a.check(&s, t + Duration::from_secs(1)), None);
        s.put(id::ANN_MISL, Value::U8(1));
        assert_eq!(a.check(&s, t + Duration::from_secs(2)), None);
        s.put(id::ANN_MISL, Value::U8(5));
        assert!(a.check(&s, t + Duration::from_secs(3)).is_some());
    }

    #[test]
    fn no_false_warnings_from_power_or_charging_shields() {
        let mut a = Announcer::default();
        let mut s = Snapshot::empty();
        let t = Instant::now();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        // Ship off: the gauges read 0, nothing is said.
        s.put(id::PWR_PLANTS, Value::Bool(false));
        s.put(id::H2_FUEL, Value::F32(0.0));
        s.put(id::QT_FUEL, Value::F32(0.0));
        assert_eq!(a.check(&s, t), None);
        // Power on: the gauges come up; still nothing while they settle, then nothing (they're full).
        s.put(id::PWR_PLANTS, Value::Bool(true));
        assert_eq!(a.check(&s, t + Duration::from_secs(1)), None);
        s.put(id::H2_FUEL, Value::F32(0.9));
        s.put(id::QT_FUEL, Value::F32(0.8));
        assert_eq!(a.check(&s, t + Duration::from_secs(5)), None);
        // Shields switched on: they charge from 0. Not "down".
        s.put(id::PWR_SHIELD_GEN, Value::Bool(true));
        s.put(id::SHIELD_LEVEL, Value::F32(0.0));
        assert_eq!(a.check(&s, t + Duration::from_secs(6)), None);
        s.put(id::SHIELD_LEVEL, Value::F32(0.8));
        assert_eq!(a.check(&s, t + Duration::from_secs(9)), None);
        // Knocked down by fire: now it is.
        s.put(id::SHIELD_LEVEL, Value::F32(0.02));
        assert_eq!(a.check(&s, t + Duration::from_secs(12)).as_deref(), Some("Shields down."));
        // Ship off again with low readings: silence.
        s.put(id::PWR_PLANTS, Value::Bool(false));
        s.put(id::H2_FUEL, Value::F32(0.0));
        assert_eq!(a.check(&s, t + Duration::from_secs(20)), None);
        // Really low on fuel while flying: said once, after the settle.
        s.put(id::PWR_PLANTS, Value::Bool(true));
        s.put(id::H2_FUEL, Value::F32(0.1));
        assert_eq!(a.check(&s, t + Duration::from_secs(21)), None);
        assert_eq!(a.check(&s, t + Duration::from_secs(25)).as_deref(), Some("Hydrogen fuel low."));
    }

    #[test]
    fn gear_down_is_skipped_when_the_gear_is_already_down() {
        let mut s = Snapshot::empty();
        s.put(id::GEAR, Value::U8(3));
        assert!(already(&s, id::GEAR, true));
        assert!(!already(&s, id::GEAR, false));
    }
}
