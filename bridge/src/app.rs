//! StarScreen.exe: the bridge as a Windows app. Started with no options, it runs the bridge with the
//! options saved in its window, and serves that window on 127.0.0.1 (opened as an app window in
//! Edge, else the default browser). The window shows the game link and the panels, flashes new
//! panels over USB (no Python or esptool needed), updates everything from GitHub, and edits the
//! options.
//!
//! The page and its API answer only this PC: the server listens on 127.0.0.1, checks the Host
//! header (no DNS rebinding), refuses other origins, and every API call carries a random key that
//! only the window this process opened knows.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};

use crate::flasher;
use crate::panels::{self, HELD, PANELS};
use crate::update::{flash, Updater};

pub const PORT: u16 = 2960;
const PAGE: &str = include_str!("../assets/app.html");
/// Web panel dictionaries, embedded into the page as one JSON object keyed by language code.
/// To add a language, create `assets/i18n/<code>.json`, include it here and register it in
/// `LANGS` in `app.html` (see docs/LOCALIZATION.md).
const I18N: &str = concat!(
    "{\"en\":",
    include_str!("../assets/i18n/en.json"),
    ",\"ru\":",
    include_str!("../assets/i18n/ru.json"),
    "}"
);
const LOGO: &str = include_str!("../../assets/brand/starscreen-logo-dark.svg");
const MBTC: &[u8] = include_bytes!("../../assets/community/MadeByTheCommunity_White.png");
/// The app icon: the window's title bar and taskbar take it from the page.
const ICON: &[u8] = include_bytes!("../../assets/brand/starscreen-icon-256.png");

/// What the app saves: every bridge option a player would set, as switches and boxes.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // Game
    pub demo: bool,
    pub demo_ship: String,
    pub passphrase: String,
    pub game_dir: String,
    pub addr: String,
    // Panels
    pub ports: String,
    pub scan_all: bool,
    pub roles: String,
    pub mirrors: String,
    pub swap: bool,
    /// The panel (its port) voice page changes go to; empty: the panel touched last.
    #[serde(default)]
    pub voice_panel: String,
    pub baud: String,
    // Features
    pub ship_models: bool,
    /// Ships from the game's own files (moving gear, wings...), when Game.log is on.
    #[serde(default = "yes")]
    pub game_models: bool,
    pub model_cache: String,
    pub trade: bool,
    pub game_log: bool,
    pub record: bool,
    pub flights: String,
    // Voice
    pub voice: bool,
    pub speech: bool,
    pub wake: String,
    pub tts_voice: String,
    #[serde(default)]
    pub mic: String,
    /// "windows" or "vosk"; empty: Windows' own on Windows, Vosk elsewhere.
    #[serde(default)]
    pub voice_engine: String,
    /// The on-foot body: "" (the character you made), "female" or "male".
    #[serde(default)]
    pub body: String,
    /// The Windows (or Linux) voice's loudness, 0-100.
    #[serde(default = "full_volume")]
    pub tts_volume: u8,
    /// Microphone sensitivity, percent (absent: 100).
    pub mic_gain: Option<u16>,
    /// The quantum tunnel in each panel's theme colours.
    pub qt_theme_colors: bool,
    #[serde(default = "yes")]
    pub situation: bool,
    /// The approach and landing card on Flight and Navigation, and the grade at touchdown.
    /// Off unless the player turns it on.
    #[serde(default)]
    pub landing_guide: bool,
    // VerseGuide's card, through VerseMFD's StarScreen module
    #[serde(default)]
    pub versemfd: bool,
    #[serde(default)]
    pub versemfd_port: String,
    // Where the player's own PlanetFab exports are (empty: Documents\PlanetFab)
    #[serde(default)]
    pub planetfab_dir: String,
    // StarScreen's own navigation
    #[serde(default = "yes")]
    pub nav_showlocation: bool,
    #[serde(default = "yes")]
    pub nav_locate_keys: bool,
    /// Distances over 10,000 km in astronomical units (no Mm or Gm).
    #[serde(default)]
    pub distance_au: bool,
    /// Panel buttons the game won't take over telemetry press their keyboard key instead.
    #[serde(default = "yes")]
    pub action_keys: bool,
    // Starglance
    pub starglance: bool,
    pub starglance_show: String,
    pub starglance_hub: String,
    pub starglance_port: String,
    // Wing relay
    pub wing: bool,
    pub wing_host: String,
    pub wing_key: String,
    pub wing_handle: String,
    pub wing_name: String,
    #[serde(default)]
    pub mqtt: String,
    #[serde(default)]
    pub udp_json: String,
    #[serde(default)]
    pub crew_seat: String,
    pub wing_relay: String,
    #[serde(default)]
    pub wifi: bool,
    #[serde(default = "default_wifi_port")]
    pub wifi_port: u16,
    // App
    pub update_check: bool,
    pub start_with_windows: bool,
    /// The "Before you start" card was read.
    pub seen_intro: bool,
    /// Any other options, as typed on a command line.
    pub extra: String,
    /// Language of the web panel ("en", "ru", ...). Empty: follow the browser.
    #[serde(default)]
    pub ui_lang: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            demo: false,
            demo_ship: String::new(),
            passphrase: String::new(),
            game_dir: String::new(),
            addr: String::new(),
            ports: String::new(),
            scan_all: false,
            roles: String::new(),
            mirrors: String::new(),
            swap: false,
            voice_panel: String::new(),
            baud: String::new(),
            ship_models: false,
            game_models: true,
            model_cache: String::new(),
            trade: false,
            game_log: false,
            record: true,
            flights: String::new(),
            voice: false,
            speech: false,
            wake: String::new(),
            tts_voice: String::new(),
            mic: String::new(),
            voice_engine: String::new(),
            body: String::new(),
            tts_volume: 100,
            mic_gain: None,
            qt_theme_colors: false,
            situation: true,
            landing_guide: false,
            versemfd: false,
            versemfd_port: String::new(),
            planetfab_dir: String::new(),
            nav_showlocation: true,
            nav_locate_keys: true,
            distance_au: false,
            action_keys: true,
            starglance: false,
            starglance_show: "wing".into(),
            starglance_hub: String::new(),
            starglance_port: String::new(),
            wing: false,
            wing_host: String::new(),
            wing_key: String::new(),
            wing_handle: String::new(),
            wing_name: String::new(),
            mqtt: String::new(),
            udp_json: String::new(),
            crew_seat: String::new(),
            wing_relay: String::new(),
            wifi: false,
            wifi_port: crate::wifi::DEFAULT_PORT,
            update_check: true,
            start_with_windows: false,
            seen_intro: false,
            extra: String::new(),
            ui_lang: String::new(),
        }
    }
}

fn yes() -> bool {
    true
}

fn default_wifi_port() -> u16 {
    crate::wifi::DEFAULT_PORT
}

pub fn data_dir() -> PathBuf {
    crate::paths::data_dir()
}

fn settings_file() -> PathBuf {
    data_dir().join("app.json")
}

pub fn load_settings() -> Settings {
    std::fs::read_to_string(settings_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_settings(s: &Settings) -> Result<()> {
    std::fs::create_dir_all(data_dir())?;
    std::fs::write(settings_file(), serde_json::to_string_pretty(s)?)?;
    Ok(())
}

/// The command line the bridge runs with, from the saved settings.
fn full_volume() -> u8 {
    100
}

pub fn args_for(s: &Settings) -> Vec<String> {
    let mut a = vec!["starscreen".to_owned()];
    let mut flag = |on: bool, f: &str| {
        if on {
            a.push(f.to_owned());
        }
    };
    flag(s.demo, "--demo");
    flag(s.scan_all, "--scan-all");
    flag(s.swap, "--swap");
    flag(!s.situation, "--no-situation");
    flag(s.landing_guide, "--landing-guide");
    flag(s.ship_models, "--ship-models");
    flag(!s.game_models, "--no-game-models");
    flag(s.trade, "--trade");
    flag(s.qt_theme_colors, "--qt-theme-colors");
    flag(s.game_log, "--game-log");
    flag(!s.record, "--no-record");
    flag(s.voice, "--voice");
    flag(s.speech && !s.voice, "--speech");
    flag(s.starglance, "--starglance");
    flag(s.versemfd, "--versemfd");
    flag(!s.nav_showlocation, "--no-showlocation");
    flag(s.distance_au, "--distance-au");
    flag(!s.action_keys, "--no-action-keys");
    flag(!s.nav_locate_keys, "--no-locate-keys");
    flag(!s.update_check, "--no-update-check");
    let mut opt = |f: &str, v: &str| {
        let v = v.trim();
        if !v.is_empty() {
            a.push(f.to_owned());
            a.push(v.to_owned());
        }
    };
    if s.demo {
        opt("--demo-ship", &s.demo_ship);
    }
    opt("--passphrase", &s.passphrase);
    opt("--game-dir", &s.game_dir);
    opt("--addr", &s.addr);
    opt("--baud", &s.baud);
    if s.ship_models {
        opt("--model-cache", &s.model_cache);
    }
    if s.record {
        opt("--flights", &s.flights);
    }
    if s.voice || s.speech {
        opt("--wake", &s.wake);
        opt("--voice-panel", &s.voice_panel);
        opt("--tts-voice", &s.tts_voice);
        if s.tts_volume < 100 {
            opt("--tts-volume", &s.tts_volume.to_string());
        }
        if let Some(g) = s.mic_gain.filter(|g| *g != 100) {
            opt("--mic-gain", &g.clamp(25, 400).to_string());
        }
        if s.voice {
            opt("--mic", &s.mic);
            let engine = if s.voice_engine.is_empty() { if cfg!(windows) { "windows" } else { "vosk" } } else { s.voice_engine.as_str() };
            opt("--voice-engine", engine);
        }
    }
    if !s.body.is_empty() {
        opt("--body", &s.body);
    }
    if s.versemfd {
        opt("--versemfd-port", &s.versemfd_port);
    }
    // Always the real folder: Windows' Documents may be moved or in OneDrive.
    let pf = crate::planetfab::out_dir(&s.planetfab_dir).display().to_string();
    opt("--planetfab-dir", &pf);
    if s.starglance {
        opt("--starglance-show", &s.starglance_show);
        opt("--starglance-hub", &s.starglance_hub);
        opt("--starglance-port", &s.starglance_port);
    }
    if s.wing {
        opt("--wing", &s.wing_host);
        opt("--wing-key", &s.wing_key);
        opt("--wing-handle", &s.wing_handle);
        opt("--wing-name", &s.wing_name);
        opt("--mqtt", &s.mqtt);
        opt("--udp-json", &s.udp_json);
        opt("--crew-seat", &s.crew_seat);
    }
    opt("--wing-relay", &s.wing_relay);
    if s.wifi {
        a.push("--wifi".into());
        if s.wifi_port != crate::wifi::DEFAULT_PORT {
            a.push("--wifi-port".into());
            a.push(s.wifi_port.to_string());
        }
    }
    for p in s.ports.split([',', ' ', '\n']).map(str::trim).filter(|p| !p.is_empty()) {
        a.push("--port".into());
        a.push(crate::flasher::normalize(p));
    }
    for r in s.roles.lines().map(str::trim).filter(|r| !r.is_empty()) {
        a.push("--role".into());
        a.push(r.to_owned());
    }
    for m in s.mirrors.lines().map(str::trim).filter(|m| !m.is_empty()) {
        a.push("--mirror".into());
        a.push(m.to_owned());
    }
    a.extend(split_args(&s.extra));
    a
}

/// The same command line with secrets hidden, for the log.
pub fn shown_args(s: &Settings) -> String {
    let mut out = Vec::new();
    let mut hide = false;
    for a in args_for(s).into_iter().skip(1) {
        if hide {
            out.push("****".to_owned());
            hide = false;
            continue;
        }
        hide = a == "--passphrase" || a == "--wing-key";
        out.push(a);
    }
    out.join(" ")
}

/// Splits a typed command line, honouring "double quotes".
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

// ---- the log, kept for the window ---------------------------------------------------------------

pub static LOG: LazyLock<Mutex<VecDeque<String>>> = LazyLock::new(|| Mutex::new(VecDeque::new()));

/// A tracing writer that keeps the last 400 lines for the window and appends to bridge.log.
#[derive(Clone)]
pub struct LogWriter {
    file: Arc<Mutex<Option<std::fs::File>>>,
}

impl LogWriter {
    pub fn new() -> Self {
        let _ = std::fs::create_dir_all(data_dir());
        let path = data_dir().join("bridge.log");
        // Start fresh past 2 MB.
        if std::fs::metadata(&path).map(|m| m.len() > 2 << 20).unwrap_or(false) {
            let _ = std::fs::rename(&path, data_dir().join("bridge.old.log"));
        }
        let file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok();
        Self { file: Arc::new(Mutex::new(file)) }
    }
}

impl Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if let Some(f) = self.file.lock().expect("log").as_mut() {
            let _ = f.write_all(buf);
        }
        let text = String::from_utf8_lossy(buf);
        let mut l = LOG.lock().expect("log");
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            if l.len() >= 400 {
                l.pop_front();
            }
            l.push_back(strip_ansi(line));
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogWriter {
    type Writer = LogWriter;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut esc = false;
    for c in s.chars() {
        if esc {
            if c.is_ascii_alphabetic() {
                esc = false;
            }
        } else if c == '\u{1b}' {
            esc = true;
        } else {
            out.push(c);
        }
    }
    out
}

// ---- status the bridge's loop keeps up to date --------------------------------------------------

#[derive(Clone, Debug, Default, Serialize)]
pub struct GameStatus {
    pub link: String,
    pub ship: String,
    pub place: String,
}

pub static GAME: LazyLock<Mutex<GameStatus>> = LazyLock::new(|| Mutex::new(GameStatus::default()));

#[derive(Clone, Debug, Default, Serialize)]
struct FlashJob {
    state: String, // "", "detecting", "flashing", "done", "failed"
    port: String,
    msg: String,
    pct: f32,
    chip: String,
}

#[derive(Clone, Debug, Default, Serialize)]
struct ModelsJob {
    state: String, // "", "running", "done", "failed"
    done: usize,
    total: usize,
    msg: String,
}

static MODELS: LazyLock<Mutex<ModelsJob>> = LazyLock::new(|| Mutex::new(ModelsJob::default()));

static JOB: LazyLock<Mutex<FlashJob>> = LazyLock::new(|| Mutex::new(FlashJob::default()));

// ---- the window ---------------------------------------------------------------------------------

pub struct Ctx {
    pub updater: Updater,
    pub upd: std::sync::mpsc::Sender<u8>,
    pub key: String,
}

/// If StarScreen is already running, shows its window and returns true.
pub fn already_running() -> bool {
    if TcpStream::connect_timeout(&([127, 0, 0, 1], PORT).into(), Duration::from_millis(300)).is_err() {
        return false;
    }
    // Ask the running one to open its window (it knows the key; we don't).
    if let Ok(mut s) = TcpStream::connect(("127.0.0.1", PORT)) {
        let _ = s.write_all(format!("POST /show HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nContent-Length: 0\r\n\r\n").as_bytes());
        let mut b = [0u8; 64];
        let _ = s.read(&mut b);
    }
    true
}

pub fn new_key() -> String {
    if let Ok(k) = std::env::var("STARSCREEN_TEST_KEY") {
        if k.len() >= 16 {
            return k;
        }
    }
    use ring::rand::SecureRandom;
    let mut b = [0u8; 18];
    ring::rand::SystemRandom::new().fill(&mut b).expect("random");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn open_window(key: &str) {
    let url = format!("http://127.0.0.1:{PORT}/?k={key}");
    #[cfg(all(windows, feature = "app"))]
    if crate::window::show(&url) {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let edge_paths = [
            std::env::var("ProgramFiles(x86)").unwrap_or_default() + r"\Microsoft\Edge\Application\msedge.exe",
            std::env::var("ProgramFiles").unwrap_or_default() + r"\Microsoft\Edge\Application\msedge.exe",
        ];
        for e in edge_paths {
            if std::path::Path::new(&e).exists() {
                let profile = data_dir().join("window");
                if std::process::Command::new(&e)
                    .arg(format!("--app={url}"))
                    .arg("--window-size=1180,800")
                    .arg(format!("--user-data-dir={}", profile.display()))
                    .arg("--no-first-run")
                    .spawn()
                    .is_ok()
                {
                    return;
                }
            }
        }
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", &url]).creation_flags(NO_WINDOW).spawn();
    }
    #[cfg(not(windows))]
    {
        // A Chromium-family browser in app mode looks like a window of its own; else the default browser.
        let profile = data_dir().join("window");
        for b in ["chromium", "chromium-browser", "google-chrome-stable", "google-chrome", "brave-browser", "microsoft-edge-stable", "microsoft-edge", "vivaldi-stable"] {
            if on_path(b)
                && std::process::Command::new(b)
                    .arg(format!("--app={url}"))
                    .arg("--window-size=1180,800")
                    .arg(format!("--user-data-dir={}", profile.display()))
                    .arg("--no-first-run")
                    .arg("--class=StarScreen")
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .is_ok()
            {
                return;
            }
        }
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }
}

#[cfg(not(windows))]
fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

pub fn serve(ctx: Ctx) -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", PORT)).map_err(|e| anyhow!("StarScreen's window port {PORT} is taken: {e}"))?;
    let ctx = Arc::new(ctx);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let ctx = Arc::clone(&ctx);
            std::thread::spawn(move || {
                let _ = handle(stream, &ctx);
            });
        }
    });
    Ok(())
}

struct Req {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Req {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    fn param(&self, name: &str) -> Option<String> {
        self.query.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| v.to_owned()))
    }
}

/// "%C3%A9+x" → "é x".
fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[test]
fn decodes_queries() {
    assert_eq!(url_decode("shubin+scd%2D1"), "shubin scd-1");
    assert_eq!(url_decode("caf%C3%A9"), "café");
    assert_eq!(url_decode("50%"), "50%");
}

fn read_req(stream: &TcpStream) -> Result<Req> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut r = BufReader::new(stream);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let target = parts.next().unwrap_or("/").to_owned();
    let (path, query) = target.split_once('?').map(|(a, b)| (a.to_owned(), b.to_owned())).unwrap_or((target, String::new()));
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
        if headers.len() > 64 {
            break;
        }
    }
    let len: usize = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse().ok()).unwrap_or(0);
    let mut body = vec![0u8; len.min(1 << 20)];
    r.read_exact(&mut body)?;
    Ok(Req { method, path, query, headers, body })
}

fn respond(mut stream: &TcpStream, status: &str, ctype: &str, body: &[u8]) -> Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    Ok(())
}

fn json_ok(stream: &TcpStream, v: &J) -> Result<()> {
    respond(stream, "200 OK", "application/json", v.to_string().as_bytes())
}

fn handle(stream: TcpStream, ctx: &Ctx) -> Result<()> {
    let req = read_req(&stream)?;
    // Only this PC's own page: the right Host (stops DNS rebinding) and no foreign Origin.
    let host_ok = matches!(req.header("host"), Some(h) if h == format!("127.0.0.1:{PORT}") || h == format!("localhost:{PORT}"));
    if !host_ok {
        return respond(&stream, "403 Forbidden", "text/plain", b"local only");
    }
    if let Some(o) = req.header("origin") {
        if o != format!("http://127.0.0.1:{PORT}") && o != format!("http://localhost:{PORT}") {
            return respond(&stream, "403 Forbidden", "text/plain", b"other origins refused");
        }
    }
    if req.method == "POST" && req.path == "/show" {
        // A second StarScreen.exe asks this one to open its window: nothing else is done.
        open_window(&ctx.key);
        return respond(&stream, "204 No Content", "text/plain", b"");
    }
    if req.method == "GET" && req.path == "/" {
        if req.param("k").as_deref() != Some(ctx.key.as_str()) {
            return respond(&stream, "403 Forbidden", "text/html", b"<p>Open StarScreen from its shortcut.</p>");
        }
        let page = PAGE.replace("{{KEY}}", &ctx.key).replace("{{VERSION}}", env!("CARGO_PKG_VERSION")).replace("{{LOGO}}", LOGO).replace("{{MBTC}}", &png_uri(MBTC)).replace("{{ICON}}", &png_uri(ICON)).replace("{{I18N}}", I18N);
        return respond(&stream, "200 OK", "text/html; charset=utf-8", page.as_bytes());
    }
    if req.method == "GET" && req.path.starts_with("/theme/") {
        let code = req.path.trim_start_matches("/theme/").trim_end_matches(".jpg");
        return match crate::themes::picture(code) {
            Some(p) => respond(&stream, "200 OK", "image/jpeg", p),
            None => respond(&stream, "404 Not Found", "text/plain", b""),
        };
    }
    // A radio station's logo.
    if req.method == "GET" && req.path.starts_with("/station/") {
        return match crate::stations::by_key(req.path.trim_start_matches("/station/").trim_end_matches(".jpg")) {
            Some(s) => respond(&stream, "200 OK", "image/jpeg", s.logo),
            None => respond(&stream, "404 Not Found", "text/plain", b""),
        };
    }
    // Stream overlays: their own key, which only opens these.
    if let Some(kind) = req.path.strip_prefix("/overlay/").filter(|_| req.method == "GET") {
        if req.param("k").as_deref() != Some(crate::overlay::key(&data_dir()).as_str()) {
            return respond(&stream, "403 Forbidden", "text/plain", b"This overlay's address is out of date: copy it again from StarScreen, Options, Stream overlays.");
        }
        return match kind {
            "data" => json_ok(&stream, &crate::overlay::data(req.param("place").as_deref() == Some("1"))),
            k if crate::overlay::KINDS.contains(&k) => respond(&stream, "200 OK", "text/html; charset=utf-8", crate::overlay::PAGE.as_bytes()),
            _ => respond(&stream, "404 Not Found", "text/plain", b""),
        };
    }
    if !req.path.starts_with("/api/") {
        return respond(&stream, "404 Not Found", "text/plain", b"");
    }
    if req.header("x-key") != Some(ctx.key.as_str()) {
        return respond(&stream, "403 Forbidden", "text/plain", b"no key");
    }
    let body: J = serde_json::from_slice(&req.body).unwrap_or(J::Null);
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/status") => {
            let gd = load_settings().game_dir;
            let tcfg = crate::usercfg::status((!gd.trim().is_empty()).then(|| std::path::Path::new(gd.trim())));
            let mut v = json!({
                "version": env!("CARGO_PKG_VERSION"),
                "os": if cfg!(windows) { "windows" } else { "linux" },
                "data_dir": data_dir().display().to_string(),
                "wifi": {
                    "code": crate::wifi::load_store().code,
                    "devices": crate::wifi::load_store().devices.iter().map(|d| json!({"id": d.id, "name": d.name})).collect::<Vec<_>>(),
                    "addr": crate::wifi::local_addr().map(|a| a.to_string()),
                },
                "game": *GAME.lock().expect("game"),
                "panels": PANELS.lock().expect("panels").values().cloned().collect::<Vec<_>>(),
                "flash": *JOB.lock().expect("job"),
                "models": *MODELS.lock().expect("models"),
                "planetfab": crate::planetfab::status(&load_settings().planetfab_dir),
                "telemetry_cfg": tcfg,
                "patch": crate::patchcheck::STATUS.lock().expect("patch").clone(),
                "voice": crate::voice::DIAG.lock().expect("voice diag").clone(),
                "settings": load_settings(),
                "log": LOG.lock().expect("log").iter().rev().take(150).rev().cloned().collect::<Vec<_>>(),
            });
            let mut snap = crate::snapshot::Snapshot::empty();
            ctx.updater.publish(&mut snap);
            use crate::fields_gen::id;
            let s = |f| match snap.get(f) {
                crate::wire::Value::Str(x) => x.clone(),
                _ => String::new(),
            };
            v["update"] = json!({
                "state": match snap.get(id::UPD_STATE) { crate::wire::Value::U8(x) => *x, _ => 0 },
                "latest": s(id::UPD_LATEST), "bridge": s(id::UPD_BRIDGE), "msg": s(id::UPD_MSG),
                "boards": crate::update::BOARDS.lock().expect("boards").clone(), "title": s(id::UPD_TITLE),
                "pct": match snap.get(id::UPD_PCT) { crate::wire::Value::F32(x) => *x, _ => 0.0 },
            });
            json_ok(&stream, &v)
        }
        ("GET", "/api/ports") => {
            let mut ports = serialport::available_ports().unwrap_or_default();
            ports.sort_by_key(|p| crate::flasher::port_sort_key(&p.port_name));
            let connected = PANELS.lock().expect("panels").clone();
            let list: Vec<J> = ports
                .iter()
                .map(|p| {
                    let (what, likely) = flasher::describe(p);
                    let panel = connected.get(&p.port_name);
                    json!({"port": p.port_name, "what": what, "likely": likely,
                           "panel": panel.map(|x| x.name.clone()), "board": panel.map(|x| x.board.clone()), "fw": panel.map(|x| x.fw.clone())})
                })
                .collect();
            json_ok(&stream, &json!({ "ports": list, "boards": flasher::boards_json() }))
        }
        ("POST", "/api/detect") => {
            let port = flasher::normalize(body["port"].as_str().unwrap_or(""));
            start_job(port, None, false, ctx.updater.clone());
            json_ok(&stream, &json!({"ok": true}))
        }
        ("POST", "/api/flash") => {
            let port = flasher::normalize(body["port"].as_str().unwrap_or(""));
            let board = body["board"].as_str().unwrap_or("").to_owned();
            if flasher::board(&board).is_none() {
                return json_ok(&stream, &json!({"ok": false, "error": "pick a board"}));
            }
            let reset = body["reset"].as_bool().unwrap_or(false);
            start_job(port, Some(board), reset, ctx.updater.clone());
            json_ok(&stream, &json!({"ok": true}))
        }
        ("POST", "/api/update") => {
            let op = body["op"].as_u64().unwrap_or(0) as u8;
            if matches!(op, 1 | 2) {
                let _ = ctx.upd.send(op);
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("POST", "/api/settings") => {
            let s: Settings = serde_json::from_value(body).unwrap_or_default();
            save_settings(&s)?;
            set_start_with_windows(s.start_with_windows);
            json_ok(&stream, &json!({"ok": true}))?;
            restart();
            Ok(())
        }
        // The web panel's language: remembered for this PC without restarting the bridge or
        // touching any other setting (the browser also keeps its own choice in localStorage).
        ("POST", "/api/lang") => {
            let mut s = load_settings();
            let lang = body["lang"].as_str().unwrap_or("");
            s.ui_lang = if !lang.is_empty() && lang.len() <= 16 && lang.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                lang.to_owned()
            } else {
                String::new()
            };
            save_settings(&s)?;
            json_ok(&stream, &json!({ "ok": true }))?;
            Ok(())
        }
        ("POST", "/api/models") => {
            let running = MODELS.lock().expect("models").state == "running";
            if !running {
                *MODELS.lock().expect("models") = ModelsJob { state: "running".into(), msg: "Getting the list of ships".into(), ..Default::default() };
                std::thread::spawn(|| {
                    let r = crate::shipmodel::FleetYards::new(crate::shipmodel::FleetYards::default_dir()).and_then(|fy| {
                        fy.fetch_with("all", |i, n, line| {
                            let mut m = MODELS.lock().expect("models");
                            m.done = i;
                            m.total = n;
                            m.msg = line.to_owned();
                        })
                    });
                    let mut m = MODELS.lock().expect("models");
                    match r {
                        Ok(n) => {
                            m.state = "done".into();
                            m.msg = format!("{n} ship models saved. Turn on Ship models and save.");
                        }
                        Err(e) => {
                            m.state = "failed".into();
                            m.msg = format!("{e:#}");
                        }
                    }
                });
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("POST", "/api/intro") => {
            let mut s = load_settings();
            s.seen_intro = true;
            save_settings(&s)?;
            json_ok(&stream, &json!({"ok": true}))
        }
        ("POST", "/api/restart") => {
            json_ok(&stream, &json!({"ok": true}))?;
            restart();
            Ok(())
        }
        ("POST", "/api/quit") => {
            json_ok(&stream, &json!({"ok": true}))?;
            std::thread::sleep(Duration::from_millis(200));
            crate::localllm::stop();
            std::process::exit(0);
        }
        ("GET", "/api/instructor") => {
            let book = crate::instructor::load(&data_dir());
            let drills: Vec<_> = crate::instructor::DRILLS.iter().map(|(k, name)| {
                let d = book.get(k);
                json!({"key": k, "name": name, "best": d.best, "recent": d.recent})
            }).collect();
            json_ok(&stream, &json!({"on": crate::instructor::ON.load(std::sync::atomic::Ordering::Relaxed), "drills": drills}))
        }
        ("POST", "/api/instructor") => {
            if let Some(on) = body["on"].as_bool() {
                crate::instructor::ON.store(on, std::sync::atomic::Ordering::Relaxed);
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/logbook") => {
            let list = crate::sessions::load(&crate::sessions::file_in(&data_dir()));
            let bp = crate::logbook::owned_count(&data_dir());
            json_ok(&stream, &json!({"sessions": list, "blueprints": bp}))
        }
        ("POST", "/api/desktop_panel") => {
            // Opens a StarScreen Panel window (desktop panel) on this PC.
            let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(if cfg!(windows) { "StarScreen-Panel.exe" } else { "starscreen-panel" })));
            let Some(exe) = exe.filter(|e| e.exists()) else {
                return json_ok(&stream, &json!({"ok": false, "msg": "StarScreen-Panel.exe isn't beside StarScreen: get it from the latest release"}));
            };
            let mut cmd = std::process::Command::new(exe);
            let name = body["name"].as_str().unwrap_or("Desktop MFD").chars().filter(|c| !c.is_control()).take(40).collect::<String>();
            cmd.arg("--name").arg(if name.trim().is_empty() { "Desktop MFD".to_owned() } else { name });
            if let Some(size) = body["size"].as_str().filter(|s| s.len() < 12 && s.contains('x')) {
                cmd.arg("--size").arg(size);
            }
            if let Some(m) = body["monitor"].as_u64().filter(|m| *m > 0 && *m < 16) {
                cmd.arg("--monitor").arg(m.to_string());
            }
            if body["fullscreen"].as_bool() == Some(true) {
                cmd.arg("--fullscreen");
            }
            if let Some(l) = body["layout"].as_str().filter(|l| ["mfd", "panel", "gauge"].contains(l)) {
                cmd.arg("--layout").arg(l);
            }
            match cmd.spawn() {
                Ok(_) => json_ok(&stream, &json!({"ok": true})),
                Err(e) => json_ok(&stream, &json!({"ok": false, "msg": e.to_string()})),
            }
        }
        ("POST", "/api/monitor_wall") => {
            // A monitor wall: panel windows filling a monitor, each starting on its own page.
            // Opening one closes the wall opened before; "close" just closes it.
            static WALL: std::sync::Mutex<Vec<std::process::Child>> = std::sync::Mutex::new(Vec::new());
            for mut c in WALL.lock().expect("wall").drain(..) {
                let _ = c.kill();
            }
            let preset = body["preset"].as_str().unwrap_or("");
            if preset == "close" {
                return json_ok(&stream, &json!({"ok": true}));
            }
            let Some(cells) = crate::coord::wall_preset(preset) else {
                return json_ok(&stream, &json!({"ok": false, "msg": "unknown layout"}));
            };
            let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(if cfg!(windows) { "StarScreen-Panel.exe" } else { "starscreen-panel" })));
            let Some(exe) = exe.filter(|e| e.exists()) else {
                return json_ok(&stream, &json!({"ok": false, "msg": "StarScreen-Panel.exe isn't beside StarScreen: get it from the latest release"}));
            };
            let monitor = body["monitor"].as_u64().filter(|m| *m > 0 && *m < 16).unwrap_or(0);
            let mut opened = Vec::new();
            for (name, page, l, t, w, h) in cells {
                {
                    let mut roles = crate::coord::EXTRA_ROLES.lock().expect("extra roles");
                    let port = crate::coord::desk_port(name);
                    roles.retain(|(p, _)| *p != port);
                    roles.push((port, vec![(*page).to_owned()]));
                }
                let mut cmd = std::process::Command::new(&exe);
                cmd.arg("--name").arg(name).arg("--cell").arg(format!("{l},{t},{w},{h}"));
                if monitor > 0 {
                    cmd.arg("--monitor").arg(monitor.to_string());
                }
                match cmd.spawn() {
                    Ok(c) => opened.push(c),
                    Err(e) => return json_ok(&stream, &json!({"ok": false, "msg": e.to_string()})),
                }
            }
            *WALL.lock().expect("wall") = opened;
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/sounds") => {
            let c = crate::sounds::CONFIG.lock().expect("sounds").clone();
            let packs: Vec<J> = crate::sounds::PACKS.iter().map(|(code, name, about)| json!({"code": code, "name": name, "about": about})).collect();
            json_ok(&stream, &json!({"ok": true, "config": c, "packs": packs}))
        }
        ("POST", "/api/sounds") => {
            if body["op"].as_str() == Some("preview_pc") {
                let ok = crate::sounds::play_here(body["pack"].as_str().unwrap_or(""), body["which"].as_u64().unwrap_or(0).min(4) as u8);
                return json_ok(&stream, &json!({"ok": ok}));
            }
            if body["op"].as_str() == Some("preview") {
                let ok = crate::sounds::preview(body["pack"].as_str().unwrap_or(""), body["which"].as_u64().unwrap_or(0) as u8);
                return json_ok(&stream, &json!({"ok": ok}));
            }
            if body["op"].as_str() == Some("on_pc") {
                // Straight away, without the card's Save (which keeps what else is on file).
                let mut c = crate::sounds::CONFIG.lock().expect("sounds").clone();
                if let Some(on) = body["on"].as_bool() {
                    c.on_pc = on;
                }
                if let Some(v) = body["volume"].as_u64() {
                    c.pc_volume = v.min(100) as u8;
                }
                let r = crate::sounds::save(&crate::paths::data_dir(), &c);
                if r.is_ok() && c.on_pc {
                    crate::sounds::on_pc(0, crate::sounds::pack_value(&c).saturating_sub(1));
                }
                return json_ok(&stream, &json!({"ok": r.is_ok(), "msg": r.err().map(|e| format!("{e:#}"))}));
            }
            match serde_json::from_value::<crate::sounds::Config>(body["config"].clone()) {
                Ok(mut c) => {
                    if !crate::sounds::PACKS.iter().any(|(code, _, _)| *code == c.pack) {
                        c.pack.clear();
                    }
                    match crate::sounds::save(&crate::paths::data_dir(), &c) {
                        Ok(()) => json_ok(&stream, &json!({"ok": true})),
                        Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
                    }
                }
                Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e}")})),
            }
        }
        ("GET", "/api/shaker") => {
            let c = crate::shaker::CONFIG.lock().expect("shaker").clone();
            json_ok(&stream, &json!({"ok": true, "config": c, "devices": crate::shaker::output::devices(), "windows": cfg!(windows)}))
        }
        ("POST", "/api/shaker") => {
            if body["op"].as_str() == Some("test") {
                crate::shaker::test_hit();
                return json_ok(&stream, &json!({"ok": true}));
            }
            match serde_json::from_value::<crate::shaker::Config>(body["config"].clone()) {
                Ok(mut c) => {
                    for v in [&mut c.master, &mut c.thrust, &mut c.hits, &mut c.gear, &mut c.quantum, &mut c.touchdown] {
                        *v = (*v).min(100);
                    }
                    c.device = c.device.chars().take(80).collect();
                    let moved = crate::shaker::CONFIG.lock().expect("shaker").device != c.device;
                    match crate::shaker::save(&crate::paths::data_dir(), &c) {
                        Ok(()) => {
                            if moved {
                                crate::shaker::output::GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            }
                            if c.enabled {
                                crate::shaker::output::start();
                            }
                            json_ok(&stream, &json!({"ok": true}))
                        }
                        Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
                    }
                }
                Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e}")})),
            }
        }
        ("GET", "/api/a11y") => {
            json_ok(&stream, &json!({"ok": true, "config": crate::a11y::CONFIG.lock().expect("a11y").clone()}))
        }
        ("POST", "/api/a11y") => match serde_json::from_value::<crate::a11y::Config>(body["config"].clone()) {
            Ok(mut c) => {
                c.scan_tenths = c.scan_tenths.clamp(5, 50);
                match crate::a11y::save(&data_dir(), &c) {
                    Ok(()) => json_ok(&stream, &json!({"ok": true})),
                    Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
                }
            }
            Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e}")})),
        },
        ("GET", "/api/career") => {
            let year = req.param("year").and_then(|y| y.parse::<i32>().ok()).filter(|y| (2000..3000).contains(y)).unwrap_or_else(|| crate::career::year_of(chrono::Utc::now().timestamp_millis()));
            json_ok(&stream, &crate::career::report(&data_dir(), year))
        }
        ("GET", "/api/replay/list") => {
            json_ok(&stream, &json!({"ok": true, "flights": crate::replay3d::list(&crate::recorder::default_dir())}))
        }
        ("GET", "/api/replay") => {
            let file = url_decode(&req.param("f").unwrap_or_default());
            match crate::replay3d::path_of(&crate::recorder::default_dir(), &file).and_then(|p| crate::replay3d::load(&p, &data_dir().join("nav"))) {
                Ok(r) => json_ok(&stream, &json!({"ok": true, "replay": r})),
                Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
            }
        }
        // The replay's maps, from PlanetFab's exports on this PC: the ground under a leg, or the globe.
        ("GET", "/api/replay/ground" | "/api/replay/globe") => {
            let n = |k: &str| req.param(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
            let body = url_decode(&req.param("b").unwrap_or_default());
            let layer = u8::from(req.param("layer").as_deref() == Some("1"));
            let set = load_settings().planetfab_dir;
            let r = if req.path.ends_with("globe") {
                crate::flightmap::globe_png(&set, &body, layer)
            } else {
                let (lat, lon) = (n("lat").unwrap_or(0.0).clamp(-90.0, 90.0), n("lon").unwrap_or(0.0));
                crate::flightmap::ground_png(&set, &body, layer, lat, lon, n("km").unwrap_or(50.0).clamp(1.0, 5000.0), n("r").unwrap_or(1000.0).clamp(10.0, 100_000.0))
            };
            match r {
                Ok(p) => respond(&stream, "200 OK", "image/png", &p),
                Err(e) => respond(&stream, "404 Not Found", "text/plain", format!("{e:#}").as_bytes()),
            }
        }
        ("GET", "/api/ticker") => {
            let c = crate::ticker::CONFIG.lock().expect("ticker").clone();
            let m = crate::ticker::MARKET.lock().expect("market").as_ref().map(|(t, l)| (t.elapsed().as_secs() / 60, l.clone()));
            let connected = crate::panels::PANELS.lock().expect("panels").values().any(|p| p.kind == crate::ticker::KIND);
            json_ok(&stream, &json!({"ok": true, "config": c, "connected": connected, "age_min": m.as_ref().map(|x| x.0), "commodities": m.map(|x| x.1).unwrap_or_default()}))
        }
        ("POST", "/api/ticker") => {
            match serde_json::from_value::<crate::ticker::Config>(body["config"].clone()) {
                Ok(mut c) => {
                    c.codes.retain(|x| !x.is_empty() && x.len() <= 8 && x.chars().all(|ch| ch.is_ascii_alphanumeric()));
                    c.codes.truncate(10);
                    c.panels = c.panels.clamp(1, 4);
                    c.speed = c.speed.clamp(1, 5);
                    c.brightness = c.brightness.clamp(5, 100);
                    if c.style != "flip" {
                        c.style = "scroll".into();
                    }
                    match crate::ticker::save(&crate::paths::data_dir(), &c) {
                        Ok(()) => json_ok(&stream, &json!({"ok": true})),
                        Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
                    }
                }
                Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e}")})),
            }
        }
        ("GET", "/api/lights") => {
            let c = crate::lights::CONFIG.lock().expect("lights").clone();
            let st = crate::lights::STATUS.lock().expect("lights status").clone();
            json_ok(&stream, &json!({"ok": true, "config": c, "status": st}))
        }
        ("POST", "/api/lights") => {
            use crate::lights;
            let dir = crate::paths::data_dir();
            match body["op"].as_str() {
                Some("save") => match serde_json::from_value::<lights::Config>(body["config"].clone()) {
                    Ok(mut c) => {
                        c.brightness = c.brightness.clamp(10, 100);
                        c.devices.truncate(12);
                        for d in &mut c.devices {
                            d.addr = d.addr.trim().chars().take(64).collect();
                            d.name = d.name.chars().take(40).collect();
                        }
                        match lights::save(&dir, &c) {
                            Ok(()) => json_ok(&stream, &json!({"ok": true})),
                            Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
                        }
                    }
                    Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e}")})),
                },
                Some("pair") => match lights::pair(body["kind"].as_str().unwrap_or(""), body["addr"].as_str().unwrap_or("")) {
                    Ok(t) => json_ok(&stream, &json!({"ok": true, "token": t})),
                    Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
                },
                Some("probe") => match serde_json::from_value::<lights::Device>(body["device"].clone()).map_err(anyhow::Error::from).and_then(|d| lights::probe(&d)) {
                    Ok(j) => json_ok(&stream, &json!({"ok": true, "info": j})),
                    Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
                },
                Some("test") => {
                    *lights::TEST_UNTIL.lock().expect("lights test") = Some(std::time::Instant::now() + std::time::Duration::from_secs(6));
                    json_ok(&stream, &json!({"ok": true}))
                }
                _ => json_ok(&stream, &json!({"ok": false, "msg": "unknown op"})),
            }
        }
        ("POST", "/api/vr_panels") => {
            // SteamVR overlays: a panel in each chosen place, each starting on its page. Opening
            // again replaces the set; an empty list closes them.
            static VR: std::sync::Mutex<Vec<std::process::Child>> = std::sync::Mutex::new(Vec::new());
            for mut c in VR.lock().expect("vr").drain(..) {
                let _ = c.kill();
            }
            let empty = Vec::new();
            let slots = body["slots"].as_array().unwrap_or(&empty);
            if slots.is_empty() {
                return json_ok(&stream, &json!({"ok": true}));
            }
            let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(if cfg!(windows) { "StarScreen-Panel.exe" } else { "starscreen-panel" })));
            let Some(exe) = exe.filter(|e| e.exists()) else {
                return json_ok(&stream, &json!({"ok": false, "msg": "StarScreen-Panel.exe isn't beside StarScreen: get it from the latest release"}));
            };
            let places = [("left", "VR Left"), ("right", "VR Right"), ("low", "VR Low"), ("wrist-left", "VR Left wrist"), ("wrist-right", "VR Right wrist")];
            let mut opened = Vec::new();
            for slot in slots.iter().take(5) {
                let (Some(place), Some(page)) = (slot["place"].as_str(), slot["page"].as_str()) else { continue };
                let Some((place, name)) = places.iter().find(|(p, _)| *p == place) else { continue };
                let page = page.to_ascii_uppercase();
                if page.is_empty() || page.len() > 6 || !page.chars().all(|c| c.is_ascii_alphanumeric()) {
                    continue;
                }
                {
                    let mut roles = crate::coord::EXTRA_ROLES.lock().expect("extra roles");
                    let port = crate::coord::desk_port(name);
                    roles.retain(|(p, _)| *p != port);
                    roles.push((port, vec![page]));
                }
                let wrist = place.starts_with("wrist");
                let size = slot["size"].as_f64().filter(|m| (0.08..=2.0).contains(m)).unwrap_or(if wrist { 0.16 } else { 0.32 });
                let mut cmd = std::process::Command::new(&exe);
                cmd.arg("--name").arg(name).arg("--vr").arg(place).arg("--vr-size").arg(format!("{size:.2}"));
                // A wrist panel is small: drawn at a size that stays readable there.
                cmd.arg("--size").arg(if wrist { "480x320" } else { "800x480" });
                match cmd.spawn() {
                    Ok(c) => opened.push(c),
                    Err(e) => return json_ok(&stream, &json!({"ok": false, "msg": e.to_string()})),
                }
            }
            *VR.lock().expect("vr") = opened;
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/loadout/ships") => {
            // Every ship with components in its default loadout, and the one you're in (by name).
            let Some(gd) = crate::gamedata::current() else {
                return json_ok(&stream, &json!({"ships": [], "msg": "The game's files haven't been read yet (Settings, game folder)."}));
            };
            let mut ships: Vec<(String, String)> = gd.vehicles.iter().filter(|(_, v)| !v.slots.is_empty() && !v.name.is_empty()).map(|(c, v)| (v.name.clone(), c.clone())).collect();
            ships.sort();
            ships.dedup_by(|a, b| a.0 == b.0);
            let here = crate::plan::LIVE.lock().expect("plan live").as_ref().map(|l| l.ship.clone()).unwrap_or_default();
            let current = ships.iter().find(|(n, _)| !here.is_empty() && n.eq_ignore_ascii_case(&here)).map(|(_, c)| c.clone());
            json_ok(&stream, &json!({"ships": ships.iter().map(|(n, c)| json!({"name": n, "class": c})).collect::<Vec<_>>(), "current": current}))
        }
        ("GET", "/api/loadout") => {
            // A ship's fitted components with their stats, and what else fits each (same kind and size).
            let Some(gd) = crate::gamedata::current() else { return json_ok(&stream, &json!({"slots": []})) };
            let class = url_decode(&req.param("ship").unwrap_or_default()).to_lowercase();
            let Some(v) = gd.vehicles.get(&class) else { return json_ok(&stream, &json!({"slots": []})) };
            let mut slots = Vec::new();
            let mut wanted: std::collections::BTreeSet<(String, u8)> = Default::default();
            for (port, part) in &v.slots {
                let Some(p) = gd.parts.get(part) else { continue };
                wanted.insert((p.kind.clone(), p.size));
                slots.push(json!({"port": port, "part": part}));
            }
            let mut parts = serde_json::Map::new();
            let mut options = serde_json::Map::new();
            for (kind, size) in &wanted {
                let mut list: Vec<(&String, &crate::gamedata::PartStats)> = gd.parts.iter().filter(|(_, p)| &p.kind == kind && p.size == *size).collect();
                list.sort_by(|a, b| a.1.name.cmp(&b.1.name));
                list.dedup_by(|a, b| a.1.name == b.1.name);
                options.insert(format!("{kind}|{size}"), json!(list.iter().map(|(c, _)| c).collect::<Vec<_>>()));
                for (c, p) in list {
                    parts.insert(c.clone(), json!(p));
                }
            }
            for (_, part) in &v.slots {
                if let Some(p) = gd.parts.get(part) {
                    parts.insert(part.clone(), json!(p));
                }
            }
            json_ok(&stream, &json!({"name": v.name, "class": class, "slots": slots, "parts": parts, "options": options}))
        }
        ("GET", "/api/loadout/ship") => match crate::rig::for_app(&data_dir(), &url_decode(&req.param("ship").unwrap_or_default())) {
            Ok(v) => json_ok(&stream, &v),
            Err(e) => json_ok(&stream, &json!({"ok": false, "msg": e.to_string()})),
        },
        ("GET", "/api/maps") => match crate::roommap::for_app(&data_dir(), req.param("id").map(|i| url_decode(&i)).as_deref()) {
            Ok(v) => json_ok(&stream, &v),
            Err(e) => json_ok(&stream, &json!({"ok": false, "msg": e.to_string()})),
        },
        ("GET", "/api/loadout/buy") => {
            // Where a component is sold: Cornerstone's item finder (only its name is sent).
            let name = url_decode(&req.param("name").unwrap_or_default());
            match crate::itemfinder::shops_for(&data_dir(), &name) {
                Ok(it) => json_ok(&stream, &json!({"ok": true, "name": it.name, "url": it.url, "shops": it.shops.iter().take(8).map(|s| json!({"place": crate::itemfinder::short_place(&s.place), "price": s.price})).collect::<Vec<_>>()})),
                Err(e) => json_ok(&stream, &json!({"ok": false, "msg": e.to_string()})),
            }
        }
        ("GET", "/api/shopping") => json_ok(&stream, &json!(crate::sheets::shopping(&data_dir()))),
        ("POST", "/api/shopping") => {
            // {clear: true} forgets it; {tick: item} ticks something off, or back on.
            if body["clear"].as_bool() == Some(true) {
                crate::sheets::clear(&data_dir());
                return json_ok(&stream, &json!({"ok": true}));
            }
            if let Some(i) = body["tick"].as_str() {
                return json_ok(&stream, &json!(crate::sheets::tick(&data_dir(), i)));
            }
            // Several things to buy, and the fewest stops that sell them all.
            let names: Vec<String> = body["items"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
            let here = crate::navigator::VIEW.lock().expect("nav view").system.clone();
            let trip = crate::shoplist::look_up(&data_dir(), &names, &here);
            json_ok(&stream, &json!(crate::sheets::set_trip(&data_dir(), trip)))
        }
        ("GET", "/api/inventory") => json_ok(&stream, &crate::inventory::report(crate::gamedata::current().as_deref())),
        ("GET", "/api/timers") => json_ok(&stream, &crate::timers::status(&data_dir())),
        ("POST", "/api/timers") => {
            let dir = data_dir();
            match body["do"].as_str() {
                Some("add") => {
                    if crate::timers::add(&dir, body["name"].as_str().unwrap_or(""), body["secs"].as_i64().unwrap_or(0)).is_none() {
                        return json_ok(&stream, &json!({"ok": false}));
                    }
                }
                Some("cancel") => {
                    if let Some(i) = body["id"].as_u64().filter(|i| *i > 0) {
                        crate::timers::cancel(&dir, i as u32);
                    }
                }
                Some("exec") => {
                    let start = crate::timers::exec_start(body["what"].as_str().unwrap_or(""), body["n"].as_i64().unwrap_or(1), crate::timers::now_ms());
                    crate::timers::set_exec(&dir, start);
                }
                Some("tell") => crate::timers::set_tell(&dir, body["on"].as_bool().unwrap_or(false)),
                _ => {}
            }
            json_ok(&stream, &crate::timers::status(&dir))
        }
        ("GET", "/api/overlays") => json_ok(&stream, &json!({"base": format!("http://127.0.0.1:{PORT}/overlay/"), "key": crate::overlay::key(&data_dir()), "kinds": crate::overlay::KINDS})),
        ("POST", "/api/overlays") => {
            crate::overlay::renew(&data_dir());
            json_ok(&stream, &json!({"base": format!("http://127.0.0.1:{PORT}/overlay/"), "key": crate::overlay::key(&data_dir()), "kinds": crate::overlay::KINDS}))
        }
        ("GET", "/api/plan") => {
            let pos = |k: &str| crate::navigator::place_pos(k).map(|(_, sys, p)| (sys, p));
            json_ok(&stream, &crate::plan::worked(&data_dir(), &pos))
        }
        ("POST", "/api/plan") => {
            // The stops (replaced whole), then what to do: "go" from a stop, "stop" the route.
            let dir = data_dir();
            if let Some(list) = body["stops"].as_array() {
                let stops: Vec<crate::plan::Stop> = list.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect();
                crate::plan::set_stops(&dir, stops);
            }
            match body["do"].as_str() {
                Some("go") => {
                    let from = body["from"].as_u64().unwrap_or(0) as usize;
                    if let Some(t) = crate::plan::start(&dir, from).and_then(|k| crate::navigator::Target::parse(&k)) {
                        crate::navigator::APP_CMDS.lock().expect("nav cmds").push(crate::navigator::Cmd::Set(t));
                    }
                }
                Some("stop") => crate::plan::stop_route(&dir),
                _ => {}
            }
            let pos = |k: &str| crate::navigator::place_pos(k).map(|(_, sys, p)| (sys, p));
            json_ok(&stream, &crate::plan::worked(&dir, &pos))
        }
        ("POST", "/api/place") => {
            // Wall layout: where a panel sits. The panel saves it and reports it back.
            if let (Some(port), Some(place)) = (body["port"].as_str(), body["place"].as_u64()) {
                if place <= 5 {
                    crate::panels::PLACE_SET.lock().expect("places").insert(port.to_owned(), place as u8);
                }
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("POST", "/api/wall_test") => {
            let side = body["side"].as_u64().unwrap_or(2).min(3) as u8;
            crate::combat::WALL_TEST.store(side + 1, std::sync::atomic::Ordering::Relaxed);
            json_ok(&stream, &json!({"ok": true}))
        }
        ("POST", "/api/crew") => {
            if let Some(note) = body["note"].as_str() {
                *crate::wing::CREW_NOTE.lock().expect("crew note") = Some(crate::wire::truncate_utf8(note.trim(), 63).to_owned());
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/companion") => {
            // Keys are never sent back to the page: only whether each one is set.
            let c = crate::companion::load_settings(&data_dir());
            let st = crate::companion::STATUS.lock().expect("companion").clone();
            json_ok(&stream, &json!({
                "windows": cfg!(windows),
                "has_eleven_key": !c.eleven_key.is_empty(), "has_claude_key": !c.claude_key.is_empty(), "has_openai_key": !c.openai_key.is_empty(),
                "voice_id": c.voice_id, "brain": c.brain, "agent_id": c.agent_id, "claude_model": c.claude_model,
                "openai_base": c.openai_base, "openai_model": c.openai_model, "ptt": c.ptt, "name": c.name, "warnings": c.warnings, "volume": c.volume.unwrap_or(100), "output": c.output,
                "reactions": c.reactions.unwrap_or(true), "chatter": c.chatter.unwrap_or(true), "strict_lore": c.strict_lore, "quiet_radio": c.quiet_radio, "share_flying": c.share_flying.unwrap_or(false), "effect": c.effect,
                "builtin_model": c.builtin_model, "builtin_gpu": c.builtin_gpu, "builtin_device": c.builtin_device, "offline_voice": c.offline_voice, "local_voice": c.local_voice, "local_ears": c.local_ears,
                "ready": c.config().is_some(), "state": st.state, "error": st.error, "log": st.log,
            }))
        }
        ("POST", "/api/companion") => {
            let mut c = crate::companion::load_settings(&data_dir());
            let txt = |k: &str, max: usize| body[k].as_str().map(|v| crate::wire::truncate_utf8(v.trim(), max).to_owned());
            // A key left empty keeps the saved one; "clear" removes them all.
            if body["clear"].as_bool() == Some(true) {
                c = crate::companion::Settings::default();
            } else {
                for (k, slot) in [("eleven_key", &mut c.eleven_key), ("claude_key", &mut c.claude_key), ("openai_key", &mut c.openai_key)] {
                    if let Some(v) = txt(k, 300).filter(|v| !v.is_empty()) {
                        *slot = v;
                    }
                }
                for (k, slot) in [("voice_id", &mut c.voice_id), ("brain", &mut c.brain), ("agent_id", &mut c.agent_id), ("claude_model", &mut c.claude_model),
                                  ("openai_base", &mut c.openai_base), ("openai_model", &mut c.openai_model), ("ptt", &mut c.ptt), ("name", &mut c.name),
                                  ("builtin_model", &mut c.builtin_model), ("local_voice", &mut c.local_voice), ("local_ears", &mut c.local_ears)] {
                    if let Some(v) = txt(k, 200) {
                        *slot = v;
                    }
                }
                if let Some(w) = body["warnings"].as_bool() {
                    c.warnings = w;
                }
                if let Some(w) = body["reactions"].as_bool() {
                    c.reactions = Some(w);
                }
                if let Some(w) = body["chatter"].as_bool() {
                    c.chatter = Some(w);
                }
                if let Some(w) = body["strict_lore"].as_bool() {
                    c.strict_lore = w;
                }
                if let Some(w) = body["quiet_radio"].as_bool() {
                    c.quiet_radio = w;
                }
                if let Some(w) = body["builtin_gpu"].as_bool() {
                    c.builtin_gpu = w;
                }
                if let Some(w) = body["builtin_device"].as_str() {
                    c.builtin_device = w.chars().filter(|c| c.is_ascii_alphanumeric()).take(24).collect();
                }
                if let Some(w) = body["offline_voice"].as_bool() {
                    c.offline_voice = w;
                }
                if let Some(v) = txt("effect", 20) {
                    c.effect = if ["radio", "helmet"].contains(&v.as_str()) { v } else { String::new() };
                }
                if let Some(v) = body["volume"].as_u64() {
                    c.volume = Some(v.min(100) as u8);
                }
                if let Some(w) = body["share_flying"].as_bool() {
                    c.share_flying = Some(w);
                }
                if let Some(v) = body["output"].as_str() {
                    c.output = v.chars().filter(|c| !c.is_control()).take(120).collect::<String>().trim().to_owned();
                }
            }
            crate::companion::save_settings(&data_dir(), &c)?;
            // The volume at once (the reload below takes a moment, and only when the voice is set up).
            crate::voiceaudio::VOLUME.store(c.volume.unwrap_or(100).min(100), std::sync::atomic::Ordering::Relaxed);
            *crate::voiceaudio::OUTPUT.lock().expect("output") = c.output.clone();
            crate::companion::RELOAD.store(true, std::sync::atomic::Ordering::Relaxed);
            json_ok(&stream, &json!({"ok": true, "ready": c.config().is_some()}))
        }
        // The sensitivity slider: at once, and kept (no restart).
        ("POST", "/api/micgain") => {
            let g = body["gain"].as_u64().unwrap_or(100).clamp(25, 400) as u16;
            crate::voiceaudio::MIC_GAIN.store(g, std::sync::atomic::Ordering::Relaxed);
            let mut s = load_settings();
            s.mic_gain = Some(g);
            save_settings(&s)?;
            json_ok(&stream, &json!({"ok": true}))
        }
        // Your own page (2.0): the page designer.
        ("GET", "/api/mypage") => {
            let p = crate::custompage::current(&data_dir());
            let fields: Vec<J> = crate::custompage::field_list().into_iter().map(|(n, t, d)| json!({"name": n, "type": t, "doc": d})).collect();
            json_ok(&stream, &json!({"page": p, "fields": fields}))
        }
        ("POST", "/api/mypage") => {
            let page: crate::custompage::Page = match serde_json::from_value(body["page"].clone()) {
                Ok(p) => p,
                Err(e) => return json_ok(&stream, &json!({"ok": false, "error": format!("{e}")})),
            };
            let saved = crate::custompage::save(&data_dir(), page)?;
            json_ok(&stream, &json!({"ok": true, "page": saved}))
        }
        // Your own theme (2.0): the theme designer.
        ("GET", "/api/mytheme") => {
            let t = crate::usertheme::current(&data_dir());
            let list = |l: &[(u8, &str)]| l.iter().map(|(v, n)| json!({"v": v, "name": n})).collect::<Vec<_>>();
            use crate::usertheme as u;
            let logo = crate::orglogo::current(&data_dir()).map(|l| png_uri(&crate::orglogo::png(&l)));
            json_ok(&stream, &json!({
                "theme": t, "saved": t.is_some(), "blank": u::Theme::default(), "logo": logo, "boot": crate::orglogo::boot(&data_dir()),
                "frames": list(u::FRAMES), "gauges": list(u::GAUGES), "fonts": list(u::FONTS), "chromes": list(u::CHROMES), "shapes": list(u::SHAPES),
            }))
        }
        // The boot logo: a picture's bytes as they are (empty: remove it).
        ("POST", "/api/mytheme/logo") => {
            if req.body.is_empty() {
                crate::orglogo::delete(&data_dir());
                return json_ok(&stream, &json!({"ok": true}));
            }
            match crate::orglogo::save(&data_dir(), &req.body) {
                Ok(l) => json_ok(&stream, &json!({"ok": true, "logo": png_uri(&crate::orglogo::png(&l)), "w": l.w, "h": l.h})),
                Err(e) => json_ok(&stream, &json!({"ok": false, "error": format!("{e:#}")})),
            }
        }
        // When the logo shows: on your theme's power-up, on every theme's, and the words under it.
        ("POST", "/api/mytheme/boot") => {
            let b: crate::orglogo::Boot = serde_json::from_value(body.clone()).unwrap_or_default();
            let b = crate::orglogo::save_boot(&data_dir(), b)?;
            json_ok(&stream, &json!({"ok": true, "boot": b}))
        }
        // The main organization's logo from an RSI citizen page.
        ("POST", "/api/mytheme/rsi") => {
            let handle = body["handle"].as_str().unwrap_or("").trim().to_owned();
            match crate::orglogo::from_rsi(&data_dir(), &handle) {
                Ok((o, l)) => {
                    // The org's name under the logo, unless something else was written there.
                    let mut b = crate::orglogo::boot(&data_dir());
                    b.rsi_handle = handle.clone();
                    if b.text.is_empty() {
                        b.text = o.name.clone();
                    }
                    let b = crate::orglogo::save_boot(&data_dir(), b)?;
                    json_ok(&stream, &json!({"ok": true, "name": o.name, "sid": o.sid, "logo": png_uri(&crate::orglogo::png(&l)), "boot": b}))
                }
                Err(e) => json_ok(&stream, &json!({"ok": false, "error": format!("{e:#}")})),
            }
        }
        ("POST", "/api/mytheme") => {
            if body["delete"].as_bool() == Some(true) {
                crate::usertheme::delete(&data_dir());
                return json_ok(&stream, &json!({"ok": true}));
            }
            let t: crate::usertheme::Theme = match serde_json::from_value(body["theme"].clone()) {
                Ok(t) => t,
                Err(e) => return json_ok(&stream, &json!({"ok": false, "problems": [format!("|{e}")]})),
            };
            match crate::usertheme::save(&data_dir(), t)? {
                Ok(t) => json_ok(&stream, &json!({"ok": true, "theme": t})),
                Err(p) => json_ok(&stream, &json!({"ok": false, "problems": p})),
            }
        }
        // A song request to The People's Radio from the app, under your RSI handle.
        ("POST", "/api/radio/request") => {
            let song = body["song"].as_str().unwrap_or("").to_owned();
            let user = body["user"].as_str().map(str::to_owned).filter(|u| !u.trim().is_empty()).unwrap_or_else(|| crate::orglogo::boot(&data_dir()).rsi_handle);
            match crate::radio::request(&song, &user) {
                Ok(r) => json_ok(&stream, &json!({"ok": true, "reply": r})),
                Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
            }
        }
        ("GET", "/api/radio") => {
            let r = crate::radio::load(&data_dir());
            let playing = crate::radio::PLAYING.load(std::sync::atomic::Ordering::Relaxed);
            json_ok(&stream, &json!({
                "url": r.url, "name": crate::radio::STATION.lock().expect("radio").clone(), "station": r.current(), "own": r.has_own(),
                "stations": crate::stations::STATIONS.iter().map(|s| json!({"key": s.key, "short": s.short, "name": s.name, "freq": s.freq})).collect::<Vec<_>>(), "output": r.output, "volume": r.volume, "wave": r.wave, "playing": playing,
                "title": crate::radio::TITLE.lock().expect("radio").clone(), "error": crate::radio::ERROR.lock().expect("radio").clone(),
            }))
        }
        ("POST", "/api/radio") => {
            let mut r = crate::radio::load(&data_dir());
            let (was, mut retune) = (r.output.clone(), false);
            if let Some(v) = body["url"].as_str() {
                let v = v.trim();
                let v = if v.is_empty() { crate::radio::DEFAULT_URL } else { v };
                // An address of your own typed in: that's the station now. Taken out: back to The People's Radio.
                if r.url != v {
                    r.url = v.to_owned();
                    r.station = if r.has_own() { crate::stations::OWN.into() } else { String::new() };
                    retune = true;
                }
            }
            if let Some(v) = body["output"].as_str() {
                r.output = if v == "panel" { "panel".into() } else { "windows".into() };
            }
            if let Some(v) = body["volume"].as_u64() {
                r.volume = v.min(100) as u8;
            }
            if let Some(v) = body["wave"].as_str() {
                r.wave = match v { "fine" | "eq" => v.into(), _ => "bars".into() };
            }
            retune |= r.output != was;
            crate::radio::save(&data_dir(), &r)?;
            crate::radio::VOLUME.store(r.volume, std::sync::atomic::Ordering::Relaxed);
            let playing = crate::radio::PLAYING.load(std::sync::atomic::Ordering::Relaxed);
            match body["op"].as_str() {
                Some("play") if body["station"].is_string() => crate::radio::play_station(&data_dir(), body["station"].as_str().unwrap_or("")),
                Some("play") => crate::radio::play(&data_dir()),
                Some("stop") => crate::radio::stop(),
                // A new station or output takes effect at once if it's playing.
                _ if playing && retune => crate::radio::play(&data_dir()),
                _ => {}
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/llm") => {
            let dir = data_dir();
            let mut st = crate::localllm::status(&dir);
            st["voice"] = crate::localvoice::status(&dir);
            json_ok(&stream, &st)
        }
        ("POST", "/api/llm") => {
            // Download or remove a model for the companion, or start it now.
            let dir = data_dir();
            let id = body["model"].as_str().unwrap_or("small");
            let r = match body["op"].as_str() {
                Some("download") => crate::localllm::download(&dir, id),
                Some("remove") => crate::localllm::remove(&dir, id),
                Some("start") => crate::localllm::ensure_running(&dir, id, body["gpu"].as_bool() == Some(true), body["device"].as_str().unwrap_or("")),
                Some("voice_download") => crate::localvoice::download(&dir, body["voice"].as_str(), body["ears"].as_str()),
                Some("voice_remove") => crate::localvoice::remove(&dir, body["voice"].as_str(), body["ears"].as_str()),
                _ => Err(anyhow::anyhow!("unknown request")),
            };
            match r {
                Ok(()) => {
                    let mut st = crate::localllm::status(&dir);
                    st["voice"] = crate::localvoice::status(&dir);
                    json_ok(&stream, &st)
                }
                Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
            }
        }
        ("GET", "/api/companion/memory") => {
            let dir = data_dir();
            let mem = crate::crew::Memory::load(&dir);
            let local = crate::companion::load_settings(&dir).config().is_some_and(|c| c.sees_flying());
            json_ok(&stream, &json!({"notes": mem.notes, "facts": crate::crew::facts(&dir, local)}))
        }
        ("POST", "/api/companion/memory") => {
            // Forget one note, or everything; the running companion is told too.
            let dir = data_dir();
            let mut mem = crate::crew::Memory::load(&dir);
            if body["clear"].as_bool() == Some(true) {
                mem.notes.clear();
                mem.history.clear();
                crate::crew::FORGET.lock().expect("forget").push(None);
            } else if let Some(n) = body["forget"].as_str() {
                mem.notes.retain(|x| x != n);
                crate::crew::FORGET.lock().expect("forget").push(Some(n.to_owned()));
            }
            mem.save(&dir);
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/companion/voices") => {
            let c = crate::companion::load_settings(&data_dir());
            if c.eleven_key.is_empty() {
                return json_ok(&stream, &json!({"ok": false, "msg": "Add your ElevenLabs API key first"}));
            }
            match crate::companion::voices(&c.eleven_key) {
                Ok(v) => json_ok(&stream, &json!({"ok": true, "voices": v.iter().map(|(id, n)| json!({"id": id, "name": n})).collect::<Vec<_>>()})),
                Err(e) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
            }
        }
        // A voice tried before it's saved (the key and voice as they are in the form).
        ("POST", "/api/companion/preview") => {
            let key = body["eleven_key"].as_str().unwrap_or("").to_owned();
            let voice = body["voice_id"].as_str().unwrap_or("").to_owned();
            let effect = body["effect"].as_str().map(str::to_owned);
            let dd = data_dir();
            match std::thread::spawn(move || crate::companion::preview(&dd, &key, &voice, effect.as_deref())).join() {
                Ok(Ok(())) => json_ok(&stream, &json!({"ok": true})),
                Ok(Err(e)) => json_ok(&stream, &json!({"ok": false, "msg": format!("{e:#}")})),
                Err(_) => json_ok(&stream, &json!({"ok": false, "msg": "the preview stopped"})),
            }
        }
        ("POST", "/api/companion/test") => {
            crate::companion::TEST.store(true, std::sync::atomic::Ordering::Relaxed);
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/vosk") => {
            let dd = crate::paths::data_dir();
            let mut i = crate::vosk::INSTALL.lock().expect("vosk").clone();
            if !i.busy {
                i.installed = crate::vosk::installed(&dd);
            }
            let taught = crate::vosk::load_aliases(&dd);
            let (teaching, heard) = crate::vosk::TEACH_HEARD.lock().expect("teach").clone();
            let commands: Vec<&str> = crate::voice::phrases().iter().map(|(p, _)| *p).collect();
            json_ok(&stream, &json!({"install": i, "taught": taught, "teaching": teaching, "heard": heard, "commands": commands, "listening": crate::vosk::LISTENING.load(std::sync::atomic::Ordering::Relaxed)}))
        }
        ("POST", "/api/vosk") => {
            let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let dd = crate::paths::data_dir();
            match v["op"].as_str() {
                Some("install") => crate::vosk::install(dd),
                Some("teach") => {
                    let c = v["command"].as_str().unwrap_or("").trim().to_lowercase();
                    if !crate::vosk::LISTENING.load(std::sync::atomic::Ordering::Relaxed) {
                        *crate::vosk::TEACH_HEARD.lock().expect("teach") = (String::new(), Vec::new());
                        return json_ok(&stream, &json!({"ok": false, "error": "Vosk isn't listening yet. Pick Vosk as the speech engine (StarScreen restarts to switch), then teach."}));
                    }
                    if crate::voice::phrases().iter().any(|(p, _)| *p == c) {
                        *crate::vosk::TEACH_HEARD.lock().expect("teach") = (c.clone(), Vec::new());
                        *crate::vosk::TEACH.lock().expect("teach") = Some(c);
                    }
                }
                Some("forget") => crate::vosk::forget_aliases(&dd, v["command"].as_str().unwrap_or("")),
                _ => {}
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("POST", "/api/mictest") => {
            // Three seconds from the chosen microphone through StarScreen's own capture: whether any
            // sound arrives at all, apart from any speech engine.
            let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let mic = v["mic"].as_str().unwrap_or("").to_owned();
            let (mut samples, mut peak) = (0usize, 0i32);
            let t0 = std::time::Instant::now();
            let r = crate::voiceaudio::stream(16000, Some(mic.as_str()).filter(|m| !m.is_empty()), &mut |s| {
                samples += s.len();
                for x in s {
                    peak = peak.max((*x as i32).abs());
                }
                t0.elapsed() < std::time::Duration::from_secs(3)
            });
            let level = ((peak as f32 / 32767.0).sqrt() * 100.0).round() as i32;
            json_ok(&stream, &json!({"ok": r.is_ok(), "error": r.err().map(|e| format!("{e:#}")), "samples": samples, "peak": peak, "level": level}))
        }
        ("GET", "/api/outputs") => json_ok(&stream, &json!({"outputs": crate::voiceaudio::list_outputs()})),
        ("POST", "/api/outputtest") => {
            // A short tone on the chosen speakers, so you can hear which they are.
            let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let want = v["output"].as_str().unwrap_or("").trim().to_owned();
            let before = std::mem::replace(&mut *crate::voiceaudio::OUTPUT.lock().expect("output"), want);
            let tone: Vec<i16> = (0..9600).map(|i| {
                let t = i as f32 / 16000.0;
                let fade = (i.min(9600 - i) as f32 / 800.0).min(1.0);
                ((t * 660.0 * std::f32::consts::TAU).sin() * 9000.0 * fade) as i16
            }).collect();
            let r = crate::voiceaudio::play(&tone, 16000, &std::sync::atomic::AtomicBool::new(false));
            *crate::voiceaudio::OUTPUT.lock().expect("output") = before;
            json_ok(&stream, &json!({"ok": r.is_ok(), "error": r.err().map(|e| format!("{e:#}"))}))
        }
        ("GET", "/api/mics") => {
            // Listing starts PowerShell (a second or two): only when the Options page asks.
            json_ok(&stream, &json!({"mics": crate::voice::list_mics(), "windows": cfg!(windows)}))
        }
        ("POST", "/api/wifi") => {
            let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            match v["op"].as_str() {
                Some("new_code") => {
                    crate::wifi::renew_code();
                }
                Some("forget") => {
                    if let Some(id) = v["id"].as_str() {
                        crate::wifi::forget(id);
                    }
                }
                _ => {}
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/nav") => {
            let v = crate::navigator::VIEW.lock().expect("nav view").clone();
            json_ok(&stream, &json!(v))
        }
        ("GET", "/api/storage") => json_ok(&stream, &json!(crate::storage::all())),
        ("POST", "/api/storage") => {
            // {material, quality, amount}: adds (negative takes away). {take: [[material, quality, amount]...]} after crafting.
            if let Some(m) = body["material"].as_str().filter(|m| !m.trim().is_empty()) {
                crate::storage::add(m, body["quality"].as_u64().unwrap_or(0) as u32, body["amount"].as_f64().unwrap_or(0.0) as f32);
            }
            for t in body["take"].as_array().into_iter().flatten() {
                if let (Some(m), Some(q), Some(a)) = (t[0].as_str(), t[1].as_u64(), t[2].as_f64()) {
                    crate::storage::add(m, q as u32, -(a as f32));
                }
            }
            json_ok(&stream, &json!(crate::storage::all()))
        }
        ("GET", "/api/recipes") => {
            // Recipes by what they make; ones whose blueprint you have first.
            let q = url_decode(&req.param("q").unwrap_or_default()).trim().to_lowercase();
            let owned = crate::logbook::owned_names(&crate::paths::data_dir());
            let mut out = Vec::new();
            if let (Some(gd), false) = (crate::gamedata::current(), q.len() < 2) {
                for r in gd.recipes.iter().filter(|r| r.name.to_lowercase().contains(&q)) {
                    let mine = owned.iter().any(|o| o.eq_ignore_ascii_case(&r.name));
                    let mats: serde_json::Map<String, serde_json::Value> = r.slots.iter()
                        .filter_map(|s| gd.materials.get(&s.material).map(|m| (s.material.clone(), json!(m)))).collect();
                    out.push(json!({"name": r.name, "minutes": r.minutes, "owned": mine, "slots": r.slots, "materials": mats}));
                }
            }
            out.sort_by_key(|r| !r["owned"].as_bool().unwrap_or(false));
            out.truncate(40);
            json_ok(&stream, &json!(out))
        }
        ("GET", "/api/themes") => {
            let c = crate::themes::CHOICES.lock().expect("themes").clone();
            let panels: Vec<_> = crate::panels::PANELS.lock().expect("panels").values().map(|p| json!({
                "port": p.port, "name": p.name, "board": p.board,
                "theme": match p.theme { 0 => "AUTO".to_owned(), t => crate::themes::CODES.get(t as usize - 1).map(|(c, _)| c.to_string()).unwrap_or_default() },
            })).collect();
            // Your own theme is listed once it's made, under its own name.
            let mine = crate::usertheme::current(&data_dir());
            json_ok(&stream, &json!({
                "themes": crate::themes::CODES.iter().filter_map(|(c, n)| match (*c, &mine) {
                    ("USER", None) => None,
                    ("USER", Some(t)) => Some(json!({"code": c, "name": format!("{} (yours)", t.name)})),
                    _ => Some(json!({"code": c, "name": n})),
                }).collect::<Vec<_>>(),
                "global": c.global, "per": c.panels, "panels": panels,
            }))
        }
        ("POST", "/api/themes") => {
            let mut c = crate::themes::CHOICES.lock().expect("themes").clone();
            let ok = |v: &str| v.is_empty() || crate::themes::value_of(v).is_some();
            if let Some(g) = body["global"].as_str().filter(|g| ok(g)) {
                c.global = g.to_owned();
            }
            if let (Some(name), Some(t)) = (body["panel"].as_str(), body["theme"].as_str().filter(|t| ok(t))) {
                if t.is_empty() {
                    c.panels.remove(name);
                } else {
                    c.panels.insert(name.to_owned(), t.to_owned());
                }
            }
            crate::themes::save(&c)?;
            crate::panels::apply_themes();
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/credits") => json_ok(&stream, &json!(crate::placepics::credits())),
        ("GET", "/api/wikelo") => {
            let gd = crate::gamedata::current();
            let trades: Vec<_> = gd.as_ref().map(|g| g.wikelo.iter().map(|t| json!({
                "key": t.key, "title": t.title, "group": t.group, "gives": t.gives,
                "wants": t.wants.iter().map(|(n, c)| json!({"item": n, "need": c, "have": crate::wikelo::have(&t.key, n)})).collect::<Vec<_>>(),
            })).collect()).unwrap_or_default();
            json_ok(&stream, &json!({"trades": trades, "loaded": gd.is_some()}))
        }
        ("POST", "/api/wikelo") => {
            if let (Some(k), Some(i)) = (body["key"].as_str(), body["item"].as_str()) {
                crate::wikelo::set(k, i, body["have"].as_u64().unwrap_or(0).min(9999) as u32);
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/gather") => {
            // A Wikelo trade's shopping list: for each thing wanted, how you get it and where.
            // Mined, salvaged and harvested things come from the game's harvest data (bodies nearest
            // you first); anything else is bought or looted, looked up on request.
            let key = url_decode(&req.param("trade").unwrap_or_default());
            let Some(gd) = crate::gamedata::current() else { return json_ok(&stream, &json!({"items": []})) };
            let Some(t) = gd.wikelo.iter().find(|t| t.key == key) else { return json_ok(&stream, &json!({"items": []})) };
            let sm = crate::starmap::DATA.lock().expect("starmap");
            let here = crate::navigator::VIEW.lock().expect("nav view").pos;
            let kinds = |k: char| match k { 'S' => "Mine (ship)", 'G' => "Mine (ROC)", 'F' => "Mine (by hand)", 'W' => "Salvage", _ => "Harvest" };
            let mut items = Vec::new();
            for (item, need) in &t.wants {
                let base = item.to_lowercase().replace(" (ore)", "").replace(" (raw)", "").trim().to_owned();
                let mut found: Vec<J> = Vec::new();
                let mut how = String::new();
                for (code, list) in &gd.harvest {
                    for h in list.iter().filter(|h| {
                        let n = h.name.to_lowercase();
                        n == base || (base.len() > 4 && (n.contains(&base) || base.contains(&n) && n.len() > 4))
                    }) {
                        let Some(c) = sm.containers.iter().find(|c| &c.code == code) else { continue };
                        if how.is_empty() {
                            how = kinds(h.kind).to_owned();
                        }
                        let d = here.map(|p| crate::navcore::dist(p, c.body.pos));
                        found.push(json!({"body": c.body.name, "system": c.body.system, "key": format!("body:{}", c.id), "share": (h.share * 10.0).round() / 10.0, "dist_m": d, "dist": d.map(crate::navcore::fmt_dist)}));
                    }
                }
                // Nearest first when StarScreen knows where you are, else the most common.
                found.sort_by(|a, b| match (a["dist_m"].as_f64(), b["dist_m"].as_f64()) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    _ => b["share"].as_f64().unwrap_or(0.0).total_cmp(&a["share"].as_f64().unwrap_or(0.0)),
                });
                found.dedup_by(|a, b| a["body"] == b["body"]);
                found.truncate(4);
                items.push(json!({"item": item, "need": need, "have": crate::wikelo::have(&t.key, item), "how": if how.is_empty() { "Buy or loot".to_owned() } else { how }, "where": found}));
            }
            json_ok(&stream, &json!({"title": t.title, "gives": t.gives, "items": items, "placed": here.is_some()}))
        }
        ("GET", "/api/harvest/search") => {
            // Where something can be mined, salvaged or picked: bodies first by how common it is there.
            let q = url_decode(&req.param("q").unwrap_or_default()).trim().to_lowercase();
            let mut out = Vec::new();
            if let (Some(gd), false) = (crate::gamedata::current(), q.len() < 2) {
                let sm = crate::starmap::DATA.lock().expect("starmap");
                let kinds = |k: char| match k { 'S' => "ship mining", 'G' => "ROC", 'F' => "by hand", 'W' => "salvage", _ => "harvest" };
                for (code, list) in &gd.harvest {
                    for h in list.iter().filter(|h| h.name.to_lowercase().contains(&q)) {
                        let c = sm.containers.iter().find(|c| &c.code == code);
                        let (name, system, key) = match c {
                            Some(c) => (c.body.name.clone(), c.body.system.clone(), format!("body:{}", c.id)),
                            None => (code.replace('_', " "), String::new(), String::new()),
                        };
                        out.push(json!({"name": h.name, "body": name, "system": system, "key": key, "how": kinds(h.kind),
                            "share": (h.share * 10.0).round() / 10.0, "rarity": h.rarity}));
                    }
                }
            }
            out.sort_by(|a, b| b["share"].as_f64().partial_cmp(&a["share"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
            out.truncate(60);
            json_ok(&stream, &json!(out))
        }
        ("GET", "/api/nav/search") => {
            let q = url_decode(&req.param("q").unwrap_or_default());
            json_ok(&stream, &json!(crate::navigator::search(&q, 60)))
        }
        ("POST", "/api/nav") => {
            use crate::navigator::{Cmd, Target, APP_CMDS};
            let target = body["target"].as_str().and_then(Target::parse);
            let cmd = match (body["op"].as_str(), target) {
                (Some("set"), Some(t)) => Some(Cmd::Set(t)),
                (Some("fav"), Some(t)) => Some(Cmd::FavouriteOf(t)),
                (Some("clear"), _) => Some(Cmd::Clear),
                (Some("locate"), _) => Some(Cmd::Locate),
                _ => None,
            };
            if let Some(c) = cmd {
                APP_CMDS.lock().expect("nav cmds").push(c);
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/refinery") => {
            let now = chrono::Utc::now().timestamp();
            let b = crate::refinery::BOOK.lock().expect("refinery");
            let list: Vec<J> = b.orders.iter().map(|o| json!({"id": o.id, "station": o.station, "ores": o.ores, "note": o.note, "left_s": o.left(now)})).collect();
            let bases: Vec<J> = crate::refinery::extra_kinds().into_iter().map(|(n, r)| json!({"name": n, "rs": r})).collect();
            json_ok(&stream, &json!({"orders": list, "bases": bases, "mining_json": data_dir().join("mining.json").display().to_string()}))
        }
        ("POST", "/api/refinery") => {
            let mut b = crate::refinery::BOOK.lock().expect("refinery");
            let st = body["station"].as_str().unwrap_or("");
            let ores = body["ores"].as_str().unwrap_or("");
            let note = body["note"].as_str().unwrap_or("");
            let minutes = body["minutes"].as_i64().unwrap_or(0);
            match body["op"].as_str() {
                Some("add") => b.add(st, ores, minutes, note),
                Some("edit") => b.edit(body["id"].as_u64().unwrap_or(0), st, ores, minutes, note),
                Some("delete") => b.remove(body["id"].as_u64().unwrap_or(0)),
                Some("clear") => b.clear_ready(),
                _ => {}
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("GET", "/api/mining") => {
            crate::mining::start();
            let d = crate::mining::DATA.read().expect("mining");
            let sv = crate::mining::saved();
            let mut names: Vec<String> = d.wiki.minerals.iter().filter(|m| !m.places.is_empty()).map(|m| m.name.clone()).collect();
            if names.is_empty() {
                names = crate::mining_table::ELEMENTS.iter().map(|e| e.0.to_owned()).collect();
            }
            names.sort();
            names.dedup();
            let mut systems: Vec<&str> = d.uex.yields.iter().map(|y| y.system.as_str()).collect();
            systems.sort();
            systems.dedup();
            let (here, here_sys) = {
                let v = crate::navigator::VIEW.lock().expect("nav view");
                ((!v.body.is_empty()).then(|| v.body.clone()), v.system.clone())
            };
            let spawns: Vec<J> = here.as_deref().map(|b| crate::mining::spawns_at(&d, b)).unwrap_or_default().into_iter().take(12).map(|(n, k, p)| json!({"name": n, "kind": k, "pct": p})).collect();
            json_ok(
                &stream,
                &json!({
                    "status": d.status,
                    "version": d.wiki.version,
                    "wiki_fetched": d.wiki.fetched,
                    "uex_fetched": d.uex.fetched,
                    "lasers": d.wiki.lasers,
                    "modifiers": d.wiki.modifiers,
                    "materials": names,
                    "systems": systems,
                    "saved": { "gear": sv.gear.as_ref().map(|g| json!({"laser": g.laser, "modules": g.modules, "gadget": g.gadget, "lasers": g.lasers})), "scu_per_mass": sv.scu_per_mass, "samples": sv.samples },
                    "here": here,
                    "here_system": here_sys,
                    "spawns": spawns,
                }),
            )
        }
        ("GET", "/api/mining/material") => {
            let name = req.param("name").map(|v| url_decode(&v)).unwrap_or_default();
            let d = crate::mining::DATA.read().expect("mining");
            json_ok(&stream, &json!(crate::mining::material(&d, &name)))
        }
        ("POST", "/api/mining/assess") => {
            let rock: crate::mining::RockIn = serde_json::from_value(body["rock"].clone()).unwrap_or_default();
            let gear: crate::mining::GearIn = serde_json::from_value(body["gear"].clone()).unwrap_or_default();
            let mut sv = crate::mining::saved();
            if let Some(scu) = rock.scu.filter(|s| *s > 0.0) {
                if body["learn"].as_bool().unwrap_or(false) {
                    crate::mining::learn(&mut sv, rock.mass, scu);
                }
            }
            sv.gear = Some(crate::mining::SavedGear { laser: gear.laser.clone(), modules: gear.modules.clone(), gadget: gear.gadget.clone(), lasers: gear.lasers });
            crate::mining::save(&sv);
            let d = crate::mining::DATA.read().expect("mining");
            let a = crate::mining::assess(&d, &rock, &gear, sv.scu_per_mass);
            // The panels show the advisor's call on the rock checked last.
            *crate::mining::ADVICE.lock().expect("advice") = if rock.mass > 0.0 || !rock.parts.is_empty() { Some(crate::mining::advise(&a)) } else { None };
            json_ok(&stream, &json!(a))
        }
        ("GET", "/api/rs") => {
            let rs: u32 = req.param("rs").and_then(|v| v.parse().ok()).unwrap_or(0);
            json_ok(&stream, &json!(crate::refinery::lookup(rs)))
        }
        ("POST", "/api/telemetry") => {
            // Only one of the game's own channel folders, as listed in the status.
            let gd = load_settings().game_dir;
            let known = crate::usercfg::status((!gd.trim().is_empty()).then(|| std::path::Path::new(gd.trim())));
            let want = body["dir"].as_str().unwrap_or("");
            match known.iter().find(|c| c.dir == want) {
                Some(c) => match crate::usercfg::switch_on(std::path::Path::new(&c.dir)) {
                    Ok(()) => json_ok(&stream, &json!({"ok": true})),
                    Err(e) => json_ok(&stream, &json!({"ok": false, "error": format!("{e:#}")})),
                },
                None => json_ok(&stream, &json!({"ok": false, "error": "That isn't one of the game's folders."})),
            }
        }
        ("POST", "/api/planetfab") => {
            let s = load_settings();
            match body["op"].as_str() {
                Some("setup") => crate::planetfab::start_setup(),
                Some("export") => crate::planetfab::start_export(s.planetfab_dir.clone(), s.game_dir.clone(), body["width"].as_u64().unwrap_or(8192) as u32),
                Some("stop") => crate::planetfab::stop(),
                Some("python") => {
                    if let Err(e) = crate::planetfab::install_python() {
                        return json_ok(&stream, &json!({"ok": false, "error": format!("{e:#}")}));
                    }
                }
                Some("open") => crate::planetfab::open_out(&s.planetfab_dir),
                _ => {}
            }
            json_ok(&stream, &json!({"ok": true}))
        }
        ("POST", "/api/folder") => {
            let _ = std::fs::create_dir_all(data_dir());
            #[cfg(windows)]
            let _ = std::process::Command::new("explorer").arg(data_dir()).spawn();
            #[cfg(not(windows))]
            let _ = std::process::Command::new("xdg-open").arg(data_dir()).spawn();
            json_ok(&stream, &json!({"ok": true}))
        }
        _ => respond(&stream, "404 Not Found", "text/plain", b""),
    }
}

pub(crate) fn png_uri(png: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("data:image/png;base64,");
    for c in png.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn restart() {
    std::thread::sleep(Duration::from_millis(300));
    if let Ok(exe) = std::env::current_exe() {
        // The new copy waits for this one's port; this one leaves at once.
        let _ = std::process::Command::new(exe).arg("--app-restart").spawn();
    }
    crate::localllm::stop();
    std::process::exit(0);
}

fn set_start_with_windows(on: bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new("reg")
                    .args(["add", key, "/v", "StarScreen", "/t", "REG_SZ", "/f", "/d", &format!("\"{}\" --background", exe.display())])
                    .creation_flags(NO_WINDOW)
                    .status();
            }
        } else {
            let _ = std::process::Command::new("reg").args(["delete", key, "/v", "StarScreen", "/f"]).creation_flags(NO_WINDOW).status();
        }
    }
    #[cfg(not(windows))]
    {
        // The freedesktop autostart folder: most desktops (GNOME, KDE, XFCE...) start these at sign-in.
        let Some(dir) = crate::paths::config_home().map(|c| c.join("autostart")) else { return };
        let file = dir.join("starscreen.desktop");
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::fs::create_dir_all(&dir);
                let exec = exe.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
                let _ = std::fs::write(
                    &file,
                    format!("[Desktop Entry]\nType=Application\nName=StarScreen\nComment=Physical cockpit displays for Star Citizen\nExec=\"{exec}\" --background\nIcon=starscreen\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"),
                );
            }
        } else {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn set_job(f: impl FnOnce(&mut FlashJob)) {
    f(&mut JOB.lock().expect("job"));
}

/// Detects the chip on `port` (board None), or flashes `board`'s image there. Runs on its own thread.
fn start_job(port: String, board: Option<String>, reset: bool, updater: Updater) {
    {
        let j = JOB.lock().expect("job");
        if j.state == "detecting" || j.state == "flashing" {
            return;
        }
    }
    std::thread::spawn(move || {
        set_job(|j| *j = FlashJob { state: if board.is_some() { "flashing" } else { "detecting" }.into(), port: port.clone(), msg: "Releasing the port".into(), ..Default::default() });
        HELD.lock().expect("held").insert(port.clone());
        std::thread::sleep(Duration::from_millis(900)); // the session notices and closes the port
        let r = job(&port, board.as_deref(), reset, &updater);
        HELD.lock().expect("held").remove(&port);
        match r {
            Ok(msg) => set_job(|j| {
                j.state = if board.is_some() { "done".into() } else { "detected".into() };
                j.msg = msg;
                j.pct = 100.0;
            }),
            Err(e) => set_job(|j| {
                j.state = "failed".into();
                j.msg = friendly(&port, &format!("{e:#}"));
            }),
        }
    });
}

fn friendly(port: &str, e: &str) -> String {
    if e.contains("denied") || e.contains("busy") || e.contains("in use") {
        format!("{port} is in use by another program (a serial monitor, Arduino, another flasher). Close it and try again.")
    } else if e.contains("bootloader") || e.contains("Timeout") || e.contains("timed out") {
        format!("The board on {port} didn't answer. Hold BOOT, tap RESET, let go of BOOT, then try again. ({e})")
    } else {
        e.to_owned()
    }
}

fn job(port: &str, board: Option<&str>, reset: bool, updater: &Updater) -> Result<String> {
    set_job(|j| j.msg = "Connecting to the board's bootloader".into());
    let Some(board) = board else {
        let chip = flash::detect(port)?;
        let name = flasher::chip_name(chip).to_owned();
        set_job(|j| j.chip = name.clone());
        return Ok(format!("Found {name} on {port}"));
    };
    let b = flasher::board(board).ok_or_else(|| anyhow!("unknown board"))?;
    let image = flasher::image_for(board, updater, |m| set_job(|j| j.msg = m.to_owned()))?;
    set_job(|j| j.msg = "Connecting to the board's bootloader".into());
    let f = flash::connect(port)?;
    let chip = f.chip();
    set_job(|j| j.chip = flasher::chip_name(chip).to_owned());
    if chip != b.chip {
        // The wrong board picked (often one left over from an earlier flash): when only one board
        // StarScreen supports has this chip, it's that one.
        let fits: Vec<&flasher::Board> = flasher::BOARDS.iter().filter(|x| x.chip == chip).collect();
        if let [only] = fits[..] {
            drop(f);
            set_job(|j| j.msg = format!("This board is an {}: flashing it as the {}", flasher::chip_name(chip), only.name));
            std::thread::sleep(std::time::Duration::from_millis(1500));
            return job(port, Some(only.id), reset, updater);
        }
        return Err(anyhow!("{} needs an {}, but the board on {port} is an {}: pick an {} board", b.name, flasher::chip_name(b.chip), flasher::chip_name(chip), flasher::chip_name(chip)));
    }
    set_job(|j| j.msg = format!("Writing StarScreen to the {}", b.name));
    let pct = |done: usize, total: usize| set_job(|j| j.pct = 100.0 * done as f32 / total.max(1) as f32);
    // A full image keeps the board's settings (Wi-Fi, theme, pages); a bare app is written as it is.
    if !reset && image.len() > flash::OTADATA_OFFSET && image[flash::TABLE_OFFSET] == 0xAA {
        flash::write_keeping_settings(f, &image, pct)?;
    } else {
        flash::write(f, 0x0, &image, pct)?;
    }
    let _ = panels::PANELS.lock().map(|mut p| p.remove(port));
    Ok(format!("{} flashed. It restarts and connects by itself.", b.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_make_a_command_line() {
        let s = Settings {
            trade: true,
            starglance: true,
            update_check: false,
            roles: "COM5=FLT,NAV\n".into(),
            ports: "5, COM7".into(),
            passphrase: "secret".into(),
            extra: "--wake \"hey ship\"".into(),
            ..Default::default()
        };
        let a = args_for(&s);
        assert!(a.windows(2).any(|w| w == ["--role", "COM5=FLT,NAV"]));
        assert!(a.windows(2).any(|w| w == ["--wake", "hey ship"]));
        assert!(a.windows(2).any(|w| w == ["--starglance-show", "wing"]));
        assert!(a.contains(&"--trade".to_owned()) && a.contains(&"--no-update-check".to_owned()));
        if cfg!(windows) {
            assert!(a.windows(2).any(|w| w == ["--port", "COM5"]));
        }
        assert!(shown_args(&s).contains("--passphrase ****"));
        assert!(!shown_args(&s).contains("secret"));
    }
}
