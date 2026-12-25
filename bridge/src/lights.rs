//! Room lighting: lights on your own network follow the game. WLED strips (its JSON API), Philips
//! Hue (the bridge's local API, paired with its link button) and Nanoleaf panels (their local API,
//! paired by holding the power button). Red flashes for an alarm, a slow blue pulse in quantum, amber
//! for low fuel, the ship maker's colour when landed or flying. Nothing goes beyond the local
//! network: game telemetry stays on your own devices.

use std::collections::HashMap;
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Device {
    /// "wled", "hue" or "nanoleaf".
    pub kind: String,
    /// IP address or name on your network ("192.168.1.40").
    pub addr: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub on: bool,
    /// Hue: the bridge user name; Nanoleaf: the auth token. Got by pairing.
    #[serde(default)]
    pub token: String,
    /// Hue: which lights (ids on the bridge); empty: every colour light.
    #[serde(default)]
    pub lights: Vec<String>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    #[serde(default = "yes")]
    pub on: bool,
    /// "#RRGGBB", or "theme" for the ship maker's colour.
    pub color: String,
    /// "steady", "pulse" or "flash".
    pub effect: String,
}

fn rule(color: &str, effect: &str) -> Rule {
    Rule { on: true, color: color.into(), effect: effect.into() }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Config {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub devices: Vec<Device>,
    /// 10..100 %.
    #[serde(default = "bright")]
    pub brightness: u8,
    #[serde(default = "r_alarm")]
    pub alarm: Rule,
    #[serde(default = "r_quantum")]
    pub quantum: Rule,
    #[serde(default = "r_fuel")]
    pub fuel: Rule,
    #[serde(default = "r_landed")]
    pub landed: Rule,
    #[serde(default = "r_flying")]
    pub flying: Rule,
}

fn bright() -> u8 {
    80
}
fn r_alarm() -> Rule {
    rule("#FF2A1F", "flash")
}
fn r_quantum() -> Rule {
    rule("#2F6BFF", "pulse")
}
fn r_fuel() -> Rule {
    rule("#F2A33A", "steady")
}
fn r_landed() -> Rule {
    rule("theme", "steady")
}
fn r_flying() -> Rule {
    rule("theme", "steady")
}

impl Default for Config {
    fn default() -> Self {
        Config { enabled: false, devices: Vec::new(), brightness: bright(), alarm: r_alarm(), quantum: r_quantum(), fuel: r_fuel(), landed: r_landed(), flying: r_flying() }
    }
}

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("lights.json")
}

pub fn load(data_dir: &Path) -> Config {
    std::fs::read(file(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(data_dir: &Path, c: &Config) -> Result<()> {
    std::fs::write(file(data_dir), serde_json::to_vec_pretty(c)?)?;
    *CONFIG.lock().expect("lights") = c.clone();
    Ok(())
}

pub static CONFIG: LazyLock<Mutex<Config>> = LazyLock::new(|| Mutex::new(Config::default()));
/// Each device's last trouble, by address ("" when it answered).
pub static STATUS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// The alarm plays until then (the app's Test alarm).
pub static TEST_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

/// Each maker's panel accent, from the firmware themes (vmfd_theme.c).
const MAKER_COLOURS: &[(&str, u32)] = &[
    ("DRAK", 0xF2A65E), ("ORIG", 0xA9D4F5), ("AEGS", 0x9BE7EA), ("ANVL", 0x8FF5C3), ("RSI", 0xE8ECEF),
    ("MISC", 0xD9B866), ("CRUS", 0x5A96FF), ("ARGO", 0xFF7A3D), ("CNOU", 0x6FE8D8), ("BANU", 0xFF6A4A),
    ("XNAA", 0x5AB0FF), ("GAMA", 0xA984FF), ("GRIN", 0xF29A3A), ("GLSN", 0x8CF07A), ("GREY", 0x8CF07A),
    ("KRIG", 0x5FE0A0), ("VNCL", 0xA88EFF), ("ESPR", 0xB28CFF), ("TMBL", 0xFF7A58), ("MRAI", 0x5CC8FF),
];
const DEFAULT_THEME: u32 = 0x7FE3F2;

fn maker_colour(code: &str) -> u32 {
    MAKER_COLOURS.iter().find(|(c, _)| *c == code).map(|(_, v)| *v).unwrap_or(DEFAULT_THEME)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Steady,
    Pulse,
    Flash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scene {
    pub rgb: [u8; 3],
    pub effect: Effect,
}

fn parse_rgb(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn scene_of(r: &Rule, maker: &str) -> Option<Scene> {
    if !r.on {
        return None;
    }
    let rgb = if r.color == "theme" {
        let v = maker_colour(maker);
        [(v >> 16) as u8, (v >> 8) as u8, v as u8]
    } else {
        parse_rgb(&r.color)?
    };
    let effect = match r.effect.as_str() {
        "flash" => Effect::Flash,
        "pulse" => Effect::Pulse,
        _ => Effect::Steady,
    };
    Some(Scene { rgb, effect })
}

/// What the lights should show for this moment in the game (None: leave them as they are).
pub fn pick(c: &Config, snap: &Snapshot) -> Option<Scene> {
    let maker = match snap.get(id::VEH_MAKER_CODE) {
        Value::Str(s) => s.clone(),
        _ => String::new(),
    };
    let f = |i: u16| match snap.get(i) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    };
    let in_veh = matches!(snap.get(id::VEH_PRESENT), Value::Bool(true));
    let danger = matches!(snap.get(id::THREAT_LEVEL), Value::U8(2));
    let jumping = matches!(snap.get(id::QT_STATE), Value::U8(4));
    let landed = matches!(snap.get(id::LANDED), Value::Bool(true));
    let low_fuel = in_veh && (f(id::H2_FUEL).is_some_and(|v| v > 0.0 && v <= 0.15) || f(id::QT_FUEL).is_some_and(|v| v > 0.0 && v <= 1.0 / 6.0));
    let order: [(bool, &Rule); 5] = [
        (danger, &c.alarm),
        (jumping, &c.quantum),
        (low_fuel, &c.fuel),
        (in_veh && landed, &c.landed),
        (in_veh && !landed, &c.flying),
    ];
    order.iter().filter(|(when, r)| *when && r.on).find_map(|(_, r)| scene_of(r, &maker))
}

// ---- Talking to the lights -----------------------------------------------------------------------

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_millis(1500)).build()
}

/// "192.168.1.40" or "wled-desk.local", with a port when it has none; only on this network.
fn base(addr: &str, port: u16) -> Result<String> {
    let a = addr.trim().trim_start_matches("http://").trim_end_matches('/');
    if a.is_empty() {
        bail!("no address");
    }
    let hp = if a.contains(':') { a.to_owned() } else { format!("{a}:{port}") };
    let sa = hp.to_socket_addrs()?.next().ok_or_else(|| anyhow!("can't find {a}"))?;
    if !crate::wifi::is_local(sa.ip()) {
        bail!("{a} isn't on your local network: game telemetry stays on your own devices");
    }
    Ok(format!("http://{hp}"))
}

/// Hue's colour space (CIE xy, Wide gamut) from sRGB.
fn hue_xy(rgb: [u8; 3]) -> [f64; 2] {
    let g = |c: u8| {
        let v = c as f64 / 255.0;
        if v > 0.04045 { ((v + 0.055) / 1.055).powf(2.4) } else { v / 12.92 }
    };
    let (r, gg, b) = (g(rgb[0]), g(rgb[1]), g(rgb[2]));
    let x = r * 0.664511 + gg * 0.154324 + b * 0.162028;
    let y = r * 0.283881 + gg * 0.668433 + b * 0.047685;
    let z = r * 0.000088 + gg * 0.072310 + b * 0.986039;
    let s = x + y + z;
    if s <= 0.0 {
        return [0.3127, 0.3290];
    }
    [(x / s * 10000.0).round() / 10000.0, (y / s * 10000.0).round() / 10000.0]
}

/// Hue (0..360), saturation (0..100), value (0..100).
fn hsv(rgb: [u8; 3]) -> (u16, u8, u8) {
    let (r, g, b) = (rgb[0] as f64 / 255.0, rgb[1] as f64 / 255.0, rgb[2] as f64 / 255.0);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let h = if d == 0.0 {
        0.0
    } else if mx == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if mx == 0.0 { 0.0 } else { d / mx };
    (h.round() as u16 % 360, (s * 100.0).round() as u8, (mx * 100.0).round() as u8)
}

/// One step of a scene: the colour at a level (0..1 of the brightness setting), fading over `fade_ms`.
fn send(d: &Device, rgb: [u8; 3], level: f32, fade_ms: u32, wled_fx: Option<(u8, u8)>, bright_pct: u8) -> Result<()> {
    let level = level.clamp(0.0, 1.0) * bright_pct.clamp(10, 100) as f32 / 100.0;
    match d.kind.as_str() {
        "wled" => {
            let url = format!("{}/json/state", base(&d.addr, 80)?);
            let (fx, sx) = wled_fx.unwrap_or((0, 128));
            let body = json!({
                "on": level > 0.0, "bri": (level * 255.0).round().max(1.0) as u8, "transition": fade_ms / 100,
                "seg": [{"id": 0, "col": [[rgb[0], rgb[1], rgb[2]]], "fx": fx, "sx": sx, "ix": 128}],
            });
            agent().post(&url).send_json(body)?;
        }
        "hue" => {
            if d.token.is_empty() {
                bail!("not paired yet");
            }
            let b = base(&d.addr, 80)?;
            let ids = if d.lights.is_empty() { hue_colour_lights(&b, &d.token)? } else { d.lights.clone() };
            let xy = hue_xy(rgb);
            for l in ids.iter().take(8) {
                let body = if level > 0.0 {
                    json!({"on": true, "xy": xy, "bri": (level * 254.0).round().max(1.0) as u8, "transitiontime": fade_ms / 100})
                } else {
                    json!({"on": false, "transitiontime": fade_ms / 100})
                };
                agent().put(&format!("{b}/api/{}/lights/{l}/state", d.token)).send_json(body)?;
            }
        }
        "nanoleaf" => {
            if d.token.is_empty() {
                bail!("not paired yet");
            }
            let (h, s, _) = hsv(rgb);
            let url = format!("{}/api/v1/{}/state", base(&d.addr, 16021)?, d.token);
            let body = json!({
                "on": {"value": level > 0.0},
                "hue": {"value": h}, "sat": {"value": s},
                "brightness": {"value": (level * 100.0).round().max(1.0) as u8, "duration": (fade_ms / 1000).max(0)},
            });
            agent().put(&url).send_json(body)?;
        }
        k => bail!("unknown kind of light {k}"),
    }
    Ok(())
}

static HUE_LIGHTS: LazyLock<Mutex<HashMap<String, (Instant, Vec<String>)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The colour lights on a Hue bridge (kept for ten minutes).
fn hue_colour_lights(base: &str, token: &str) -> Result<Vec<String>> {
    if let Some((at, v)) = HUE_LIGHTS.lock().expect("hue").get(base) {
        if at.elapsed() < Duration::from_secs(600) {
            return Ok(v.clone());
        }
    }
    let v: Vec<String> = hue_list(base, token)?.into_iter().filter(|(_, _, colour)| *colour).map(|(i, _, _)| i).collect();
    HUE_LIGHTS.lock().expect("hue").insert(base.to_owned(), (Instant::now(), v.clone()));
    Ok(v)
}

/// (id, name, takes colour) for every light on the bridge.
fn hue_list(base: &str, token: &str) -> Result<Vec<(String, String, bool)>> {
    let r: J = agent().get(&format!("{base}/api/{token}/lights")).call()?.into_json()?;
    if let Some(e) = r.get(0).and_then(|x| x.get("error")) {
        bail!("{}", e["description"].as_str().unwrap_or("the bridge said no"));
    }
    let mut v: Vec<(String, String, bool)> = r
        .as_object()
        .map(|m| m.iter().map(|(k, l)| (k.clone(), l["name"].as_str().unwrap_or("").to_owned(), l["state"].get("xy").is_some())).collect())
        .unwrap_or_default();
    v.sort_by_key(|(k, _, _)| k.parse::<u32>().unwrap_or(0));
    Ok(v)
}

/// Pairs with a Hue bridge (just after its link button was pressed) or a Nanoleaf (just after its
/// power button was held 5–7 s). Gives the token.
pub fn pair(kind: &str, addr: &str) -> Result<String> {
    match kind {
        "hue" => {
            let r: J = agent().post(&format!("{}/api", base(addr, 80)?)).send_json(json!({"devicetype": "starscreen#pc"}))?.into_json()?;
            if let Some(u) = r[0]["success"]["username"].as_str() {
                return Ok(u.to_owned());
            }
            if r[0]["error"]["type"].as_u64() == Some(101) {
                bail!("Press the round link button on the Hue bridge, then Pair within 30 seconds");
            }
            bail!("{}", r[0]["error"]["description"].as_str().unwrap_or("the bridge didn't answer as expected"))
        }
        "nanoleaf" => match agent().post(&format!("{}/api/v1/new", base(addr, 16021)?)).call() {
            Ok(r) => {
                let j: J = r.into_json()?;
                j["auth_token"].as_str().map(str::to_owned).ok_or_else(|| anyhow!("no token in the answer"))
            }
            Err(ureq::Error::Status(403, _)) => bail!("Hold the Nanoleaf's power button 5 to 7 seconds until its lights flash, then Pair within 30 seconds"),
            Err(e) => Err(e.into()),
        },
        _ => bail!("only Hue and Nanoleaf pair; WLED needs no pairing"),
    }
}

/// What the app shows for a device: its name, and Hue's lights.
pub fn probe(d: &Device) -> Result<J> {
    match d.kind.as_str() {
        "wled" => {
            let r: J = agent().get(&format!("{}/json/info", base(&d.addr, 80)?)).call()?.into_json()?;
            Ok(json!({"name": r["name"], "leds": r["leds"]["count"]}))
        }
        "hue" => {
            let b = base(&d.addr, 80)?;
            if d.token.is_empty() {
                let r: J = agent().get(&format!("{b}/api/config")).call()?.into_json()?;
                return Ok(json!({"name": r["name"], "paired": false}));
            }
            let lights: Vec<J> = hue_list(&b, &d.token)?.into_iter().map(|(i, n, c)| json!({"id": i, "name": n, "colour": c})).collect();
            Ok(json!({"paired": true, "lights": lights}))
        }
        "nanoleaf" => {
            if d.token.is_empty() {
                return Ok(json!({"paired": false}));
            }
            let r: J = agent().get(&format!("{}/api/v1/{}", base(&d.addr, 16021)?, d.token)).call()?.into_json()?;
            Ok(json!({"paired": true, "name": r["name"]}))
        }
        k => bail!("unknown kind {k}"),
    }
}

// ---- The worker: animates the scene on each device ------------------------------------------------

pub struct Lights {
    tx: mpsc::Sender<Option<Scene>>,
    last: Option<Scene>,
    /// The landed colour for the last ship (what the lights go back to).
    calm: Option<Scene>,
    was_on: bool,
}

impl Lights {
    pub fn start(data_dir: &Path) -> Lights {
        *CONFIG.lock().expect("lights") = load(data_dir);
        let (tx, rx) = mpsc::channel::<Option<Scene>>();
        std::thread::Builder::new().name("lights".into()).spawn(move || worker(rx)).ok();
        Lights { tx, last: None, calm: None, was_on: false }
    }

    /// Each tick: the scene for this moment, sent on when it changes.
    pub fn tick(&mut self, snap: &Snapshot, now: Instant) {
        let c = CONFIG.lock().expect("lights").clone();
        if !c.enabled || c.devices.iter().all(|d| !d.on) {
            if self.was_on {
                self.was_on = false;
                self.last = None;
                let _ = self.tx.send(None);
            }
            return;
        }
        self.was_on = true;
        if let Value::Str(m) = snap.get(id::VEH_MAKER_CODE) {
            if !m.is_empty() {
                self.calm = scene_of(&c.landed, m);
            }
        }
        let testing = TEST_UNTIL.lock().expect("lights test").is_some_and(|t| now < t);
        let want = if testing { scene_of(&c.alarm, "") } else { pick(&c, snap) };
        // Nothing to show (on foot, the game closed, the test ended): an alarm, pulse or warning
        // colour doesn't stay; the lights go back to the calm colour.
        let want = want.or_else(|| {
            let calm = self.calm.or_else(|| scene_of(&c.landed, ""));
            self.last.filter(|l| Some(*l) != calm).and(calm)
        });
        if want.is_some() && want != self.last {
            self.last = want;
            let _ = self.tx.send(want);
        }
    }
}

fn worker(rx: mpsc::Receiver<Option<Scene>>) {
    let mut scene: Option<Scene> = None;
    let mut phase = false;
    let mut next = Instant::now();
    loop {
        let wait = next.saturating_duration_since(Instant::now()).max(Duration::from_millis(20));
        match rx.recv_timeout(if scene.is_some_and(|s| s.effect != Effect::Steady) { wait } else { Duration::from_secs(3600) }) {
            Ok(s) => {
                scene = s;
                phase = true;
                next = Instant::now();
                if let Some(s) = scene {
                    step(s, phase, true);
                    next = Instant::now() + period(s.effect);
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(s) = scene {
            if Instant::now() >= next {
                phase = !phase;
                step(s, phase, false);
                next = Instant::now() + period(s.effect);
            }
        }
    }
}

fn period(e: Effect) -> Duration {
    match e {
        Effect::Flash => Duration::from_millis(500),
        Effect::Pulse => Duration::from_millis(1500),
        Effect::Steady => Duration::from_secs(3600),
    }
}

/// One step on every device: WLED gets its own effect once (Blink, Breathe); Hue and Nanoleaf are
/// stepped from here (bright and dim).
fn step(s: Scene, bright_phase: bool, first: bool) {
    let c = CONFIG.lock().expect("lights").clone();
    for d in c.devices.iter().filter(|d| d.on) {
        let r = if d.kind == "wled" {
            if !first {
                continue;
            }
            let fx = match s.effect {
                Effect::Steady => (0, 128),
                Effect::Pulse => (2, 60),   // Breathe
                Effect::Flash => (1, 200),  // Blink
            };
            send(d, s.rgb, 1.0, if s.effect == Effect::Steady { 700 } else { 0 }, Some(fx), c.brightness)
        } else {
            let (level, fade) = match s.effect {
                Effect::Steady => (1.0, if first { 700 } else { continue }),
                Effect::Flash => (if bright_phase { 1.0 } else { 0.05 }, 0),
                Effect::Pulse => (if bright_phase { 1.0 } else { 0.25 }, 1400),
            };
            send(d, s.rgb, level, fade, None, c.brightness)
        };
        let mut st = STATUS.lock().expect("lights status");
        match r {
            Ok(()) => {
                st.insert(d.addr.clone(), String::new());
            }
            Err(e) => {
                if st.get(&d.addr).map(String::as_str) != Some(&format!("{e:#}")) {
                    tracing::warn!("room lighting: {} ({}): {e:#}", d.name, d.addr);
                }
                st.insert(d.addr.clone(), format!("{e:#}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(kv: &[(u16, Value)]) -> Snapshot {
        let mut s = Snapshot::empty();
        for (k, v) in kv {
            s.put(*k, v.clone());
        }
        s
    }

    #[test]
    fn picks_by_priority() {
        let c = Config::default();
        let s = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::VEH_MAKER_CODE, Value::Str("DRAK".into())), (id::LANDED, Value::Bool(true))]);
        assert_eq!(pick(&c, &s), Some(Scene { rgb: [0xF2, 0xA6, 0x5E], effect: Effect::Steady }));
        let s = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::QT_STATE, Value::U8(4)), (id::QT_FUEL, Value::F32(0.1))]);
        assert_eq!(pick(&c, &s).unwrap().effect, Effect::Pulse);
        let s = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::QT_STATE, Value::U8(4)), (id::THREAT_LEVEL, Value::U8(2))]);
        assert_eq!(pick(&c, &s), Some(Scene { rgb: [0xFF, 0x2A, 0x1F], effect: Effect::Flash }));
        let s = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::H2_FUEL, Value::F32(0.1))]);
        assert_eq!(pick(&c, &s).unwrap().rgb, [0xF2, 0xA3, 0x3A]);
        // On foot and calm: the lights are left alone.
        assert_eq!(pick(&c, &snap(&[])), None);
        let mut off = Config::default();
        off.alarm.on = false;
        let s = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::THREAT_LEVEL, Value::U8(2)), (id::LANDED, Value::Bool(true))]);
        assert_eq!(pick(&off, &s).unwrap().effect, Effect::Steady);
    }

    #[test]
    fn colours() {
        let [x, y] = hue_xy([255, 0, 0]);
        assert!((x - 0.7006).abs() < 0.01 && (y - 0.2993).abs() < 0.01, "{x} {y}");
        assert_eq!(hsv([0, 0, 255]), (240, 100, 100));
        assert_eq!(hsv([242, 163, 58]).0, 34);
    }

    #[test]
    fn local_only() {
        assert!(base("192.168.1.40", 80).is_ok());
        assert!(base("8.8.8.8", 80).is_err());
    }
}
