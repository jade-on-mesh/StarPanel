//! Updates from GitHub: the bridge checks the project's newest release when it starts (and every
//! six hours), panels show what it found in Settings, and a person can update the bridge or a
//! panel from there.
//!
//! - **The bridge** downloads its own file (`starscreen-bridge.exe`, `StarScreen.exe`, or on Linux
//!   `starscreen-bridge-linux-x86_64`, `StarScreen-linux-x86_64`) from the release, checks it against the
//!   release's `SHA256SUMS`, puts it in place of the running copy (Windows lets a running exe be
//!   renamed, not overwritten) and starts it again with the same options.
//! - **A panel** is flashed over its USB cable: the bridge closes the panel's session, downloads
//!   `StarScreen-<board>.bin`, checks it, and writes its partition table and app with espflash (the same way
//!   esptool does). Settings (nvs) and the bootloader are left alone, so the panel keeps its settings.
//!
//! Nothing is ever installed without a person pressing the button on a panel (or passing
//! `--update` on the command line). Turn the automatic check off with `--no-update-check`.

use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

pub const DEFAULT_REPO: &str = "jade-on-mesh/StarScreen";
const EVERY: Duration = Duration::from_secs(6 * 3600);
const STALE: Duration = Duration::from_secs(3600);
const MIN_GAP: Duration = Duration::from_secs(20);
// The release files each build updates itself from.
#[cfg(windows)]
const BRIDGE_ASSET: &str = "starscreen-bridge.exe";
#[cfg(windows)]
const APP_ASSET: &str = "StarScreen.exe";
#[cfg(not(windows))]
const BRIDGE_ASSET: &str = "starscreen-bridge-linux-x86_64";
#[cfg(not(windows))]
const APP_ASSET: &str = "StarScreen-linux-x86_64";
const SUMS_ASSET: &str = "SHA256SUMS";
/// Where every supported board keeps its app (default_8MB.csv and huge_app.csv alike).
pub const APP_OFFSET: u32 = 0x10000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    NotChecked = 0,
    Checking = 1,
    Current = 2,
    Available = 3,
    Downloading = 4,
    Installing = 5,
    Failed = 6,
}

#[derive(Clone, Debug, Default)]
pub struct Release {
    pub version: String,
    pub title: String,
    /// Asset name -> download URL.
    pub assets: HashMap<String, String>,
}

impl Release {
    pub fn boards(&self) -> Vec<String> {
        let mut b: Vec<String> = self
            .assets
            .keys()
            .filter_map(|n| n.strip_prefix("StarScreen-")?.strip_suffix("-ota.bin").map(str::to_owned))
            .collect();
        b.sort();
        b
    }
}

struct Inner {
    state: State,
    msg: String,
    pct: f32,
    latest: Option<Release>,
    checked: Option<Instant>,
}

#[derive(Clone)]
pub struct Updater {
    inner: Arc<Mutex<Inner>>,
    pub repo: String,
    pub current: String,
    /// Only one download or install at a time.
    busy: Arc<Mutex<()>>,
}

/// Parses "v1.2.3", "1.2", "1.2.3-beta" into comparable numbers (a pre-release sorts before the
/// release it leads to).
pub fn parse_version(v: &str) -> Option<(u32, u32, u32, u32)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match v.split_once('-') {
        Some((c, _)) => (c, 0),
        None => (v, 1),
    };
    let mut it = core.split('.').map(|p| p.parse::<u32>());
    let a = it.next()?.ok()?;
    let b = it.next().unwrap_or(Ok(0)).ok()?;
    let c = it.next().unwrap_or(Ok(0)).ok()?;
    Some((a, b, c, pre))
}

/// Whether `latest` is newer than `have`. An unreadable version is never "newer".
pub fn is_newer(latest: &str, have: &str) -> bool {
    match (parse_version(latest), parse_version(have)) {
        (Some(l), Some(h)) => l > h,
        (Some(_), None) => true, // a panel from before versions: anything is newer
        _ => false,
    }
}

pub fn parse_release(json: &serde_json::Value) -> Result<Release> {
    let tag = json["tag_name"].as_str().ok_or_else(|| anyhow!("the release has no tag"))?;
    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    let title = json["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(tag).to_owned();
    let mut assets = HashMap::new();
    for a in json["assets"].as_array().into_iter().flatten() {
        if let (Some(n), Some(u)) = (a["name"].as_str(), a["browser_download_url"].as_str()) {
            if u.starts_with("https://github.com/") || u.starts_with("https://objects.githubusercontent.com/") {
                assets.insert(n.to_owned(), u.to_owned());
            }
        }
    }
    Ok(Release { version, title, assets })
}

/// `SHA256SUMS` in the usual `<hex>  <name>` form.
pub fn parse_sums(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let hash = it.next()?.to_ascii_lowercase();
            let name = it.next()?.trim_start_matches('*').to_owned();
            (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some((name, hash))
        })
        .collect()
}

fn sha256_hex(data: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, data).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(60)).redirects(5).build()
}

impl Updater {
    pub fn new(repo: &str, current: &str) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner { state: State::NotChecked, msg: String::new(), pct: 0.0, latest: None, checked: None })),
            repo: repo.to_owned(),
            current: current.to_owned(),
            busy: Arc::new(Mutex::new(())),
        }
    }

    fn set(&self, state: State, msg: impl Into<String>, pct: f32) {
        let mut i = self.inner.lock().expect("update");
        i.state = state;
        i.msg = msg.into();
        i.pct = pct;
    }

    pub fn latest(&self) -> Option<Release> {
        self.inner.lock().expect("update").latest.clone()
    }

    /// Asks GitHub for the newest release. `force`: even if asked a moment ago.
    pub fn check(&self, force: bool) -> Result<()> {
        {
            let i = self.inner.lock().expect("update");
            if matches!(i.state, State::Downloading | State::Installing) {
                return Ok(());
            }
            let gap = if force { MIN_GAP } else { STALE };
            if i.checked.is_some_and(|t| t.elapsed() < gap) {
                return Ok(());
            }
        }
        self.set(State::Checking, "Checking GitHub for updates", 0.0);
        let url = format!("https://api.github.com/repos/{}/releases/latest", self.repo);
        let result = agent()
            .get(&url)
            .set("User-Agent", &format!("starscreen-bridge/{}", self.current))
            .set("Accept", "application/vnd.github+json")
            .call();
        let mut i = self.inner.lock().expect("update");
        i.checked = Some(Instant::now());
        match result {
            Ok(resp) => {
                let json: serde_json::Value = resp.into_json().context("reading GitHub's answer")?;
                let rel = parse_release(&json)?;
                let newer = is_newer(&rel.version, &self.current);
                i.state = if newer { State::Available } else { State::Current };
                i.msg = if newer {
                    format!("Version {} is out (this bridge: {})", rel.version, self.current)
                } else {
                    format!("Up to date ({})", rel.version)
                };
                tracing::info!("updates: newest release {} ({}), bridge {}", rel.version, rel.title, self.current);
                i.latest = Some(rel);
                Ok(())
            }
            Err(ureq::Error::Status(404, _)) => {
                i.state = State::Current;
                i.msg = "No releases on GitHub yet".into();
                Ok(())
            }
            Err(e) => {
                i.state = State::Failed;
                i.msg = "Couldn't reach GitHub".into();
                Err(anyhow!("checking for updates: {e}"))
            }
        }
    }

    /// Downloads one asset of the newest release and checks it against SHA256SUMS.
    /// As `download`, for Flash a panel: the updater's state (which panels show) is put back as it
    /// was afterwards, so a freshly flashed panel isn't told a download is still running.
    pub fn download_aside(&self, name: &str) -> Result<Vec<u8>> {
        let (state, msg, pct) = {
            let i = self.inner.lock().expect("update");
            (i.state, i.msg.clone(), i.pct)
        };
        let r = self.download(name);
        self.set(state, msg, pct);
        r
    }

    pub fn download(&self, name: &str) -> Result<Vec<u8>> {
        let rel = self.latest().ok_or_else(|| anyhow!("check for updates first"))?;
        let url = rel.assets.get(name).ok_or_else(|| anyhow!("release {} has no {name}", rel.version))?;
        let sums_url = rel.assets.get(SUMS_ASSET).ok_or_else(|| anyhow!("release {} has no {SUMS_ASSET}", rel.version))?;
        let ua = format!("starscreen-bridge/{}", self.current);
        let sums = agent().get(sums_url).set("User-Agent", &ua).call().map_err(|e| anyhow!("downloading {SUMS_ASSET}: {e}"))?.into_string()?;
        let want = parse_sums(&sums).remove(name).ok_or_else(|| anyhow!("{SUMS_ASSET} doesn't list {name}"))?;
        let resp = agent().get(url).set("User-Agent", &ua).call().map_err(|e| anyhow!("downloading {name}: {e}"))?;
        let total: usize = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
        if total > 64 << 20 {
            bail!("{name} is too large");
        }
        let mut data = Vec::with_capacity(total);
        let mut reader = resp.into_reader().take(64 << 20);
        let mut buf = [0u8; 32 * 1024];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
            if total > 0 {
                self.set(State::Downloading, format!("Downloading {name}"), 100.0 * data.len() as f32 / total as f32);
            }
        }
        let got = sha256_hex(&data);
        if got != want {
            bail!("{name} doesn't match its checksum (got {got})");
        }
        Ok(data)
    }

    /// Replaces this bridge with the newest release and starts it again. Returns only on failure.
    pub fn update_bridge(&self) -> Result<()> {
        let _busy = self.busy.try_lock().map_err(|_| anyhow!("an update is already running"))?;
        let r = self.update_bridge_inner();
        if let Err(e) = &r {
            self.set(State::Failed, format!("Bridge update failed: {e}"), 0.0);
        }
        r
    }

    fn update_bridge_inner(&self) -> Result<()> {
        if !(cfg!(windows) || (cfg!(target_os = "linux") && cfg!(target_arch = "x86_64"))) {
            bail!("there are no bridge downloads for this computer: build it from source");
        }
        if cfg!(feature = "verseguide-dev") {
            bail!("this is a VerseGuide development build: get the next one by hand");
        }
        let rel = self.latest().ok_or_else(|| anyhow!("check for updates first"))?;
        if !is_newer(&rel.version, &self.current) {
            bail!("this bridge is already {}", self.current);
        }
        let exe = std::env::current_exe().context("finding this program")?;
        // The app (StarScreen) updates from the app's file, the command-line bridge from its own.
        let asset = if cfg!(feature = "app") { APP_ASSET } else { BRIDGE_ASSET };
        self.set(State::Downloading, "Downloading the bridge", 0.0);
        let data = self.download(asset)?;
        self.set(State::Installing, "Installing the bridge", 100.0);
        install_over(&exe, &data)?;
        // StarScreen Panel (desktop panel windows) beside it, if it's there and the release has it.
        #[cfg(windows)]
        if let Some(dir) = exe.parent() {
            let panel = dir.join("StarScreen-Panel.exe");
            if panel.exists() {
                if let Ok(d) = self.download("StarScreen-Panel.exe") {
                    if let Err(e) = install_over(&panel, &d) {
                        tracing::warn!("couldn't update StarScreen Panel (close its windows and update again): {e:#}");
                    }
                }
            }
        }
        let mut args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--update" && a != "--app-restart").collect();
        if cfg!(feature = "app") && args.is_empty() {
            // The app: the new copy waits for this one to let go of the window's port.
            args.push("--app-restart".into());
        }
        tracing::info!("updated the bridge to {}; starting it again", rel.version);
        std::process::Command::new(&exe).args(&args).spawn().context("starting the new bridge")?;
        crate::localllm::stop();
        std::process::exit(0);
    }

    /// Flashes the newest firmware for `board` to the panel on `port`. The panel's session must
    /// already be closed. Blocks until done (a minute or so).
    pub fn flash_panel(&self, port: &str, board: &str) -> Result<()> {
        let _busy = self.busy.lock().expect("busy");
        let r = self.flash_panel_inner(port, board);
        match &r {
            Ok(()) => self.set(State::Current, format!("Panel on {port} updated"), 100.0),
            Err(e) => self.set(State::Failed, format!("Panel update failed: {e}"), 0.0),
        }
        r
    }

    fn flash_panel_inner(&self, port: &str, board: &str) -> Result<()> {
        if board.is_empty() {
            bail!("this panel's firmware is too old to say which board it is: flash it once with esptool");
        }
        // The full image: its partition table comes along, so a panel moves to the current layout
        // (0.3.2 made the app slots bigger) without losing its settings.
        let name = format!("StarScreen-{board}.bin");
        self.set(State::Downloading, format!("Downloading {name}"), 0.0);
        let data = self.download(&name)?;
        if data.len() <= crate::update::APP_OFFSET as usize || data[crate::update::APP_OFFSET as usize] != 0xE9 || data[0x8000] != 0xAA {
            bail!("{name} isn't a full ESP32 image");
        }
        self.set(State::Installing, format!("Flashing the panel on {port}"), 0.0);
        tracing::info!(port, board, bytes = data.len(), "flashing panel firmware");
        flash::write_update(port, &data, |done, total| {
            self.set(State::Installing, format!("Flashing the panel on {port}"), 100.0 * done as f32 / total.max(1) as f32);
        })
    }

    pub fn publish(&self, snap: &mut Snapshot) {
        let i = self.inner.lock().expect("update");
        snap.put(id::UPD_STATE, Value::U8(i.state as u8));
        snap.put(id::UPD_BRIDGE, Value::Str(self.current.clone()));
        snap.put(id::UPD_MSG, Value::Str(i.msg.chars().take(63).collect()));
        snap.put(id::UPD_PCT, Value::F32(i.pct));
        if let Some(r) = &i.latest {
            snap.put(id::UPD_LATEST, Value::Str(r.version.clone()));
            snap.put(id::UPD_TITLE, Value::Str(r.title.chars().take(63).collect()));
            let all = r.boards().join(",");
            // Panels get only their own board (see panels.rs): the whole list is too long for a field.
            *BOARDS.lock().expect("boards") = all.clone();
            snap.put(id::UPD_BOARDS, Value::Str(all.chars().take(63).collect()));
        }
    }
}

/// Every board with firmware in the newest release, comma separated.
pub static BOARDS: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// What a panel of `board` is told: its own board if the newest release has firmware for it.
pub fn boards_for(board: &str) -> String {
    let all = BOARDS.lock().expect("boards");
    if !board.is_empty() && all.split(',').any(|b| b == board) {
        board.to_owned()
    } else {
        String::new()
    }
}

/// Checks now and every six hours, and does what panels ask. Runs on its own thread.
pub fn worker(up: Updater, auto: bool, requests: std::sync::mpsc::Receiver<u8>) {
    if auto {
        if let Err(e) = up.check(true) {
            tracing::warn!("{e:#}");
        }
    }
    let mut last = Instant::now();
    loop {
        match requests.recv_timeout(Duration::from_secs(60)) {
            Ok(1) => {
                if let Err(e) = up.check(true) {
                    tracing::warn!("{e:#}");
                }
            }
            Ok(4) => {
                if let Err(e) = up.check(false) {
                    tracing::warn!("{e:#}");
                }
            }
            Ok(2) => {
                if up.latest().is_none() {
                    let _ = up.check(true);
                }
                if let Err(e) = up.update_bridge() {
                    tracing::warn!("bridge update: {e:#}");
                }
            }
            Ok(_) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if auto && last.elapsed() >= EVERY {
                    last = Instant::now();
                    if let Err(e) = up.check(false) {
                        tracing::warn!("{e:#}");
                    }
                }
            }
            Err(_) => return,
        }
    }
}

/// Puts `data` in place of the running program `exe`.
fn install_over(exe: &std::path::Path, data: &[u8]) -> Result<()> {
    let dir = exe.parent().ok_or_else(|| anyhow!("no folder for this program"))?;
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or("starscreen");
    #[cfg(windows)]
    {
        // A running exe can't be overwritten, but it can be renamed.
        let stem = name.trim_end_matches(".exe");
        let new = dir.join(format!("{stem}.new.exe"));
        let old = dir.join(format!("{stem}.old.exe"));
        match std::fs::write(&new, data) {
            Ok(()) => {
                let _ = std::fs::remove_file(&old);
                std::fs::rename(exe, &old).context("moving the running bridge aside")?;
                if let Err(e) = std::fs::rename(&new, exe) {
                    let _ = std::fs::rename(&old, exe);
                    return Err(e).context("putting the new bridge in place");
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                // Installed where only an administrator may write (C:\Program Files): stage the new
                // exe in StarScreen's own folder and let Windows ask for permission just to swap the
                // files. StarScreen itself restarts as you, not as administrator.
                elevated_swap(exe, &old, data)?;
            }
            Err(e) => return Err(e).with_context(|| format!("writing {}", new.display())),
        }
    }
    #[cfg(not(windows))]
    {
        // Linux keeps the running program's file open until it exits, so the new one can simply
        // replace its name.
        use std::os::unix::fs::PermissionsExt;
        let new = dir.join(format!(".{name}.new"));
        std::fs::write(&new, data).with_context(|| format!("writing {} (is StarScreen's folder writable?)", new.display()))?;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).context("making the new bridge runnable")?;
        if let Err(e) = std::fs::rename(&new, exe) {
            let _ = std::fs::remove_file(&new);
            return Err(e).context("putting the new bridge in place");
        }
    }
    Ok(())
}

/// Swaps `exe` for `data` with administrator permission (a Windows prompt), for installs in a
/// protected folder. Checks the result: the prompt can be declined.
#[cfg(windows)]
fn elevated_swap(exe: &std::path::Path, old: &std::path::Path, data: &[u8]) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let staged_dir = crate::paths::data_dir().join("update");
    std::fs::create_dir_all(&staged_dir).context("making the update folder")?;
    let staged = staged_dir.join(exe.file_name().unwrap_or_default());
    std::fs::write(&staged, data).with_context(|| format!("writing {}", staged.display()))?;
    // cmd: remove the old aside copy, move the running exe aside, copy the new one in.
    let q = |p: &std::path::Path| format!("\"{}\"", p.display());
    let cmd = format!("del /f /q {old} 2>nul & move /y {exe} {old} >nul && copy /y {new} {exe} >nul || move /y {old} {exe} >nul", old = q(old), exe = q(exe), new = q(&staged));
    // PowerShell single quotes: double any quote in the paths.
    let ps = format!("Start-Process -FilePath 'cmd.exe' -ArgumentList '/c {}' -Verb RunAs -Wait -WindowStyle Hidden", cmd.replace('\'', "''"));
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps])
        .creation_flags(0x0800_0000)
        .status()
        .context("asking Windows for permission")?;
    let _ = std::fs::remove_file(&staged);
    let now = std::fs::read(exe).unwrap_or_default();
    if !status.success() || now != data {
        bail!("Windows didn't give permission to replace StarScreen in {} (the prompt was declined)", exe.parent().map(|p| p.display().to_string()).unwrap_or_default());
    }
    Ok(())
}

pub mod flash {
    use anyhow::{anyhow, Result};
    use espflash::connection::{Connection, ResetAfterOperation, ResetBeforeOperation};
    pub use espflash::flasher::Flasher;
    pub use espflash::target::Chip;
    use espflash::image_format::Segment;
    use espflash::target::ProgressCallbacks;
    use serialport::{SerialPortType, UsbPortInfo};

    struct Progress<F: FnMut(usize, usize)> {
        total: usize,
        f: F,
    }

    impl<F: FnMut(usize, usize)> ProgressCallbacks for Progress<F> {
        fn init(&mut self, _addr: u32, total: usize) {
            self.total = total;
            (self.f)(0, total);
        }
        fn update(&mut self, current: usize) {
            (self.f)(current, self.total);
        }
        fn verifying(&mut self) {}
        fn finish(&mut self, _skipped: bool) {
            (self.f)(self.total, self.total);
        }
    }

    /// Resets the board on `port` into its bootloader and connects to it.
    pub fn connect(port: &str) -> Result<Flasher> {
        let info = serialport::available_ports()
            .ok()
            .and_then(|ps| ps.into_iter().find(|p| p.port_name.eq_ignore_ascii_case(port)))
            .and_then(|p| match p.port_type {
                SerialPortType::UsbPort(u) => Some(u),
                _ => None,
            })
            .unwrap_or(UsbPortInfo { vid: 0, pid: 0, serial_number: None, manufacturer: None, product: None });
        let serial = serialport::new(port, 115_200)
            .flow_control(serialport::FlowControl::None)
            .open_native()
            .map_err(|e| anyhow!(crate::flasher::open_error(port, &e)))?;
        let conn = Connection::new(serial, info, ResetAfterOperation::HardReset, ResetBeforeOperation::DefaultReset, 115_200);
        Flasher::connect(conn, true, true, false, None, Some(460_800)).map_err(|e| anyhow!("no answer from the board's bootloader: {e}"))
    }

    /// Finds which chip is on `port`, then restarts the board.
    pub fn detect(port: &str) -> Result<Chip> {
        let mut f = connect(port)?;
        let chip = f.chip();
        let _ = f.connection().reset_after(true, chip);
        Ok(chip)
    }

    /// Writes `data` at `offset`, then restarts the board.
    pub fn write(mut flasher: Flasher, offset: u32, data: &[u8], progress: impl FnMut(usize, usize)) -> Result<()> {
        let chip = flasher.chip();
        let mut p = Progress { total: data.len(), f: progress };
        flasher.write_bin_to_flash(offset, data, &mut p).map_err(|e| anyhow!("writing the firmware: {e}"))?;
        flasher.connection().reset_after(true, chip).map_err(|e| anyhow!("restarting the board: {e}"))?;
        Ok(())
    }

    /// Progress over several pieces written in one go, as one bar in bytes (espflash counts each
    /// piece's compressed chunks, known only as the piece starts).
    struct Pieces<F: FnMut(usize, usize)> {
        sizes: Vec<usize>,
        piece: usize,
        chunks: usize,
        f: F,
    }

    impl<F: FnMut(usize, usize)> Pieces<F> {
        fn report(&mut self, cur: usize) {
            let total: usize = self.sizes.iter().sum();
            let before: usize = self.sizes.iter().take(self.piece).sum();
            let this = self.sizes.get(self.piece).copied().unwrap_or(0);
            let done = before + if self.chunks > 0 { this * cur.min(self.chunks) / self.chunks } else { 0 };
            (self.f)(done.min(total), total.max(1));
        }
    }

    impl<F: FnMut(usize, usize)> ProgressCallbacks for Pieces<F> {
        fn init(&mut self, _addr: u32, chunks: usize) {
            self.chunks = chunks;
            self.report(0);
        }
        fn update(&mut self, current: usize) {
            self.report(current);
        }
        fn verifying(&mut self) {}
        fn finish(&mut self, _skipped: bool) {
            let c = self.chunks;
            self.report(c);
            self.piece += 1;
            self.chunks = 0;
        }
    }

    /// Writes pieces of a full image (merged from 0x0), each at its own offset, in one session, and
    /// restarts the board.
    fn write_pieces(mut flasher: Flasher, image: &[u8], ranges: &[(usize, usize)], progress: impl FnMut(usize, usize)) -> Result<()> {
        let chip = flasher.chip();
        let segments: Vec<Segment> = ranges
            .iter()
            .map(|&(a, b)| {
                let mut d = image[a..b].to_vec();
                while d.len() % 4 != 0 {
                    d.push(0xFF);
                }
                Segment { addr: a as u32, data: std::borrow::Cow::Owned(d) }
            })
            .collect();
        let mut p = Pieces { sizes: ranges.iter().map(|&(a, b)| b - a).collect(), piece: 0, chunks: 0, f: progress };
        flasher.write_bins_to_flash(&segments, &mut p).map_err(|e| anyhow!("writing the firmware: {e}"))?;
        flasher.connection().reset_after(true, chip).map_err(|e| anyhow!("restarting the board: {e}"))?;
        Ok(())
    }

    /// Writes a full image (merged from 0x0) but leaves the settings (nvs, 0x9000-0xDFFF) as they
    /// are: bootloader and partition table, then otadata and the app, in one session.
    pub fn write_keeping_settings(flasher: Flasher, image: &[u8], progress: impl FnMut(usize, usize)) -> Result<()> {
        write_pieces(flasher, image, &[(0, NVS_OFFSET), (OTADATA_OFFSET, image.len())], progress)
    }

    /// Where the settings start, the same on every supported board.
    pub const NVS_OFFSET: usize = 0x9000;

    /// Partition table and boot slot choice (otadata), the same on every supported board.
    pub const TABLE_OFFSET: usize = 0x8000;
    pub const OTADATA_OFFSET: usize = 0xE000;

    /// Updates a panel from a full image (as merged from 0x0) without touching its settings
    /// (nvs, 0x9000-0xDFFF) or bootloader: writes the partition table, then otadata and the app
    /// in one run. Clearing otadata makes the board start this app even if a Wi-Fi update last
    /// put it on the other slot.
    pub fn write_update(port: &str, image: &[u8], progress: impl FnMut(usize, usize)) -> Result<()> {
        let f = connect(port)?;
        write_pieces(f, image, &[(TABLE_OFFSET, TABLE_OFFSET + 0x1000), (OTADATA_OFFSET, image.len())], progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert!(is_newer("0.2.1", "0.2.0"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.0-beta", "0.2.0"));
        assert!(is_newer("0.2.0", "0.2.0-beta"));
        assert!(is_newer("0.2.0", ""));
        assert!(!is_newer("junk", "0.1.0"));
    }

    #[test]
    fn release_and_sums_parse() {
        let json = serde_json::json!({
            "tag_name": "v0.3.0", "name": "Wings",
            "assets": [
                {"name": "starscreen-bridge.exe", "browser_download_url": "https://github.com/jade-on-mesh/StarScreen/releases/download/v0.3.0/starscreen-bridge.exe"},
                {"name": "StarScreen-cyd40-ota.bin", "browser_download_url": "https://github.com/jade-on-mesh/StarScreen/releases/download/v0.3.0/StarScreen-cyd40-ota.bin"},
                {"name": "StarScreen-waveshare7-ota.bin", "browser_download_url": "https://github.com/jade-on-mesh/StarScreen/releases/download/v0.3.0/StarScreen-waveshare7-ota.bin"},
                {"name": "evil.bin", "browser_download_url": "https://example.com/evil.bin"}
            ]
        });
        let r = parse_release(&json).unwrap();
        assert_eq!(r.version, "0.3.0");
        assert_eq!(r.title, "Wings");
        assert_eq!(r.boards(), vec!["cyd40".to_owned(), "waveshare7".to_owned()]);
        assert!(!r.assets.contains_key("evil.bin"));
        let h = sha256_hex(b"abc");
        assert_eq!(h, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let sums = parse_sums(&format!("{h}  StarScreen-cyd40-ota.bin\n{h} *starscreen-bridge.exe\nnot a line\n"));
        assert_eq!(sums.get("starscreen-bridge.exe"), Some(&h));
        assert_eq!(sums.len(), 2);
    }
}
