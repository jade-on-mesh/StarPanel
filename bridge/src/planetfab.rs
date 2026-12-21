//! Sets up PlanetFab (gitlab.com/LordSkippy/PlanetFab, by LordSkippy) on this PC when the player
//! asks, and runs its exporter with the settings StarScreen reads: equirectangular, color_shaded (the surface) and biome_classes (the biomes, with their legend).
//!
//! StarScreen doesn't include PlanetFab or any map. PlanetFab is downloaded from LordSkippy's GitLab
//! into StarScreen's data folder, its libraries come from PyPI, and it reads the player's own
//! Data.p4k. The maps are CIG's data: they're written to the player's Documents\PlanetFab and read
//! from there by the bridge, never uploaded.

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// PlanetFab's repository through GitLab's API (its archive links refuse programs).
const API: &str = "https://gitlab.com/api/v4/projects/LordSkippy%2FPlanetFab/repository";
pub const SOURCE: &str = "https://gitlab.com/LordSkippy/PlanetFab";
const LOG_LINES: usize = 200;

#[derive(Serialize, Clone, Default)]
pub struct Status {
    /// "", "setup", "exporting", "done", "failed", "stopped"
    pub state: String,
    pub msg: String,
    /// PlanetFab is set up in StarScreen's data folder.
    pub ready: bool,
    pub version: String,
    /// A Python 3.10–3.12 was found (only looked for when setting up).
    pub python: Option<bool>,
    pub out: String,
    /// Bodies with a map StarScreen can use, in the output folder.
    pub maps: usize,
    /// Maps written by the export running now.
    pub written: usize,
    pub log: Vec<String>,
}

struct Job {
    st: Status,
    child: Option<Child>,
    stop: bool,
    counted: Option<Instant>,
}

static JOB: LazyLock<Mutex<Job>> =
    LazyLock::new(|| Mutex::new(Job { st: Status::default(), child: None, stop: false, counted: None }));

#[cfg(windows)]
fn hidden(c: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn hidden(c: &mut Command) -> &mut Command {
    c
}

/// Where PlanetFab is kept: StarScreen's data folder\PlanetFab.
pub fn home() -> PathBuf {
    crate::paths::data_dir().join("PlanetFab")
}

fn venv_python(home: &Path) -> PathBuf {
    if cfg!(windows) {
        home.join(".venv").join("Scripts").join("python.exe")
    } else {
        home.join(".venv").join("bin").join("python")
    }
}

pub fn is_ready() -> bool {
    let h = home();
    venv_python(&h).is_file() && h.join("planetfab").is_dir()
}

fn version_of(home: &Path) -> String {
    for f in ["planetfab/__init__.py", "planetfab/version.py", "pyproject.toml"] {
        let Ok(s) = std::fs::read_to_string(home.join(f)) else { continue };
        for line in s.lines() {
            let l = line.trim();
            if l.starts_with("__version__") || l.starts_with("version") {
                if let Some(v) = l.split(['"', '\'']).nth(1) {
                    return v.to_owned();
                }
            }
        }
    }
    String::new()
}

/// Windows' own Documents folder (it may be moved, or in OneDrive). Looked up once.
pub fn documents() -> PathBuf {
    static DOCS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DOCS.get_or_init(find_documents).clone()
}

fn find_documents() -> PathBuf {
    #[cfg(windows)]
    {
        let out = hidden(Command::new("powershell").args(["-NoProfile", "-Command", "[Environment]::GetFolderPath('MyDocuments')"])).output();
        if let Ok(o) = out {
            let p = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            if !p.is_empty() && Path::new(&p).is_dir() {
                return PathBuf::from(p);
            }
        }
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
    let od = home.join("OneDrive").join("Documents");
    if !home.join("Documents").is_dir() && od.is_dir() {
        od
    } else {
        home.join("Documents")
    }
}

/// The maps folder: the one set in Options, else Documents\PlanetFab (PlanetFab's own default).
pub fn out_dir(setting: &str) -> PathBuf {
    let s = setting.trim();
    if s.is_empty() {
        documents().join("PlanetFab")
    } else {
        PathBuf::from(s)
    }
}

/// How many bodies under `dir` have a map StarScreen can use.
pub fn count_maps(dir: &Path) -> usize {
    count_since(dir, None)
}

fn count_since(dir: &Path, since: Option<SystemTime>) -> usize {
    let mut bodies = std::collections::HashSet::new();
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 3 {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            if !(name.ends_with("_color_shaded.png") || name.ends_with("_color.png")) || name.contains("eckert") || name.contains("equalearth") || name.contains("_disc_") {
                continue;
            }
            if let Some(t) = since {
                if e.metadata().and_then(|m| m.modified()).map_or(true, |m| m < t) {
                    continue;
                }
            }
            let body = name.trim_end_matches(".png").trim_end_matches("_shaded").trim_end_matches("_color").split('_').take(2).collect::<Vec<_>>().join("_");
            bodies.insert(body);
        }
    }
    bodies.len()
}

/// The app's view of the job, with the map count refreshed now and then.
pub fn status(out_setting: &str) -> Status {
    let mut j = JOB.lock().expect("planetfab");
    let stale = j.counted.is_none_or(|t| t.elapsed() > Duration::from_secs(8));
    let out = out_dir(out_setting);
    if stale && j.child.is_none() {
        j.st.maps = count_maps(&out);
        j.counted = Some(Instant::now());
    }
    j.st.ready = is_ready();
    if j.st.ready && j.st.version.is_empty() {
        j.st.version = version_of(&home());
    }
    j.st.out = out.display().to_string();
    j.st.clone()
}

fn set(f: impl FnOnce(&mut Status)) {
    f(&mut JOB.lock().expect("planetfab").st);
}

fn log(line: &str) {
    let line = line.trim_end();
    if line.is_empty() {
        return;
    }
    let mut j = JOB.lock().expect("planetfab");
    j.st.log.push(line.chars().take(300).collect());
    let n = j.st.log.len();
    if n > LOG_LINES {
        j.st.log.drain(..n - LOG_LINES);
    }
}

pub fn stop() {
    let mut j = JOB.lock().expect("planetfab");
    j.stop = true;
    if let Some(c) = j.child.as_mut() {
        let _ = c.kill();
    }
}

/// A Python that PlanetFab supports (3.10 to 3.12), as the command to start it.
fn find_python() -> Option<Vec<String>> {
    let mut tries: Vec<Vec<String>> = Vec::new();
    if cfg!(windows) {
        for v in ["3.11", "3.12", "3.10"] {
            tries.push(vec!["py".into(), format!("-{v}")]);
        }
        tries.push(vec!["python".into()]);
        for v in ["3.11", "3.12", "3.10"] {
            tries.push(vec![format!("python{v}")]);
        }
    } else {
        for v in ["3.11", "3.12", "3.10"] {
            tries.push(vec![format!("python{v}")]);
        }
        tries.push(vec!["python3".into()]);
    }
    tries.into_iter().find(|t| {
        let mut c = Command::new(&t[0]);
        c.args(&t[1..]).args(["-c", "import sys; print('%d.%d' % sys.version_info[:2])"]);
        let Ok(o) = hidden(&mut c).output() else { return false };
        let v = String::from_utf8_lossy(&o.stdout).trim().to_owned();
        o.status.success() && matches!(v.as_str(), "3.10" | "3.11" | "3.12")
    })
}

/// Opens a window that installs Python 3.11 with winget, for the player to follow.
pub fn install_python() -> Result<()> {
    #[cfg(windows)]
    {
        Command::new("cmd")
            .args(["/C", "start", "Install Python 3.11", "cmd", "/K", "winget install -e --id Python.Python.3.11 --scope user && echo. && echo Python is installed. Close this window and click Set up PlanetFab again in StarScreen."])
            .spawn()
            .context("couldn't start winget")?;
        Ok(())
    }
    #[cfg(not(windows))]
    bail!("install Python 3.11 with your package manager")
}

/// Runs `cmd`, putting its output in the log line by line, until it ends or the player stops it.
fn run_logged(mut cmd: Command, what: &str, mut on_line: impl FnMut(&str)) -> Result<()> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null()).env("PYTHONUNBUFFERED", "1").env("PYTHONIOENCODING", "utf-8");
    let mut child = hidden(&mut cmd).spawn().with_context(|| format!("couldn't start {what}"))?;
    let out = child.stdout.take();
    let err = child.stderr.take();
    {
        let mut j = JOB.lock().expect("planetfab");
        if j.stop {
            let _ = child.kill();
            bail!("stopped");
        }
        j.child = Some(child);
    }
    // stderr on its own thread (Python's progress and warnings go there), stdout here.
    let et = err.map(|e| {
        std::thread::spawn(move || {
            for l in split_lines(e) {
                log(&l);
            }
        })
    });
    if let Some(o) = out {
        for l in split_lines(o) {
            log(&l);
            on_line(&l);
        }
    }
    if let Some(t) = et {
        let _ = t.join();
    }
    let status = {
        let mut j = JOB.lock().expect("planetfab");
        let st = j.child.as_mut().map(|c| c.wait());
        j.child = None;
        if j.stop {
            bail!("stopped");
        }
        st
    };
    match status {
        Some(Ok(s)) if s.success() => Ok(()),
        Some(Ok(s)) => Err(anyhow!("{what} stopped with an error ({s}); see the lines above")),
        Some(Err(e)) => Err(anyhow!("{what}: {e}")),
        None => Err(anyhow!("{what} ended")),
    }
}

/// Lines, also split at carriage returns (progress bars redraw one line).
fn split_lines(r: impl Read) -> impl Iterator<Item = String> {
    let mut rd = BufReader::new(r);
    std::iter::from_fn(move || {
        let mut buf = Vec::new();
        loop {
            let mut b = [0u8; 1];
            match rd.read(&mut b) {
                Ok(1) if b[0] == b'\n' || b[0] == b'\r' => {
                    if buf.is_empty() {
                        continue;
                    }
                    return Some(String::from_utf8_lossy(&buf).into_owned());
                }
                Ok(1) => buf.push(b[0]),
                _ => return if buf.is_empty() { None } else { Some(String::from_utf8_lossy(&std::mem::take(&mut buf)).into_owned()) },
            }
        }
    })
    .fuse()
}

fn begin(state: &str, msg: &str) -> bool {
    let mut j = JOB.lock().expect("planetfab");
    if matches!(j.st.state.as_str(), "setup" | "exporting") {
        return false;
    }
    j.stop = false;
    j.st.state = state.into();
    j.st.msg = msg.into();
    j.st.written = 0;
    j.st.python = None;
    j.st.log.clear();
    true
}

fn finish(r: Result<String>) {
    let mut j = JOB.lock().expect("planetfab");
    j.counted = None;
    match r {
        Ok(m) => {
            j.st.state = "done".into();
            j.st.msg = m;
        }
        Err(e) if j.stop => {
            j.st.state = "stopped".into();
            let _ = e;
            j.st.msg = "Stopped.".into();
        }
        Err(e) => {
            j.st.state = "failed".into();
            j.st.msg = format!("{e:#}");
        }
    }
}

/// Downloads PlanetFab from LordSkippy's GitLab (or updates it) and installs its libraries.
pub fn start_setup() {
    if !begin("setup", "Looking for Python 3.10 to 3.12") {
        return;
    }
    std::thread::spawn(|| finish(setup()));
}

fn setup() -> Result<String> {
    let Some(py) = find_python() else {
        set(|s| s.python = Some(false));
        bail!("PlanetFab needs Python 3.10, 3.11 or 3.12, and none was found. Install Python 3.11 (the button below, or python.org), then click Set up PlanetFab again.");
    };
    set(|s| s.python = Some(true));
    log(&format!("Python: {}", py.join(" ")));

    let home = home();
    let tmp = crate::paths::data_dir().join("PlanetFab-download");
    let _ = std::fs::remove_dir_all(&tmp);
    let src = tmp.join("PlanetFab");
    std::fs::create_dir_all(&src)?;
    set(|s| s.msg = "Downloading PlanetFab from LordSkippy's GitLab".into());
    log(&format!("Downloading PlanetFab from {SOURCE}"));
    fetch_repo(&src)?;
    // Replace the code, keep the Python environment (it only needs its libraries refreshed).
    std::fs::create_dir_all(&home)?;
    if let Ok(rd) = std::fs::read_dir(&home) {
        for e in rd.flatten() {
            if e.file_name() == ".venv" {
                continue;
            }
            let p = e.path();
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
    }
    for e in std::fs::read_dir(&src)?.flatten() {
        std::fs::rename(e.path(), home.join(e.file_name())).with_context(|| format!("couldn't move {}", e.path().display()))?;
    }
    let _ = std::fs::remove_dir_all(&tmp);

    if !venv_python(&home).is_file() {
        set(|s| s.msg = "Making PlanetFab's Python environment".into());
        let mut c = Command::new(&py[0]);
        c.args(&py[1..]).args(["-m", "venv", ".venv"]).current_dir(&home);
        run_logged(c, "Python", |_| {})?;
    }
    set(|s| s.msg = "Installing PlanetFab's libraries (a few minutes the first time)".into());
    let vp = venv_python(&home);
    let mut c = Command::new(&vp);
    c.args(["-m", "pip", "install", "--disable-pip-version-check", "-r", "requirements.txt"]).current_dir(&home);
    run_logged(c, "pip", |_| {})?;

    let v = version_of(&home);
    set(|s| s.version = v.clone());
    Ok(format!("PlanetFab{} is set up. Click Export maps to make the maps.", if v.is_empty() { String::new() } else { format!(" {v}") }))
}

/// The files PlanetFab needs to run, with its licence and notices (not its docs or tools).
fn wanted(path: &str) -> bool {
    let safe = !path.starts_with('/') && !path.contains('\\') && !path.split('/').any(|p| p == ".." || p.is_empty());
    safe && (path.starts_with("planetfab/") || matches!(path, "requirements.txt" | "LICENSE" | "README.md" | "THIRD-PARTY-NOTICES.md" | "CHANGELOG.md"))
}

/// Copies PlanetFab's files from GitLab into `to`.
fn fetch_repo(to: &Path) -> Result<()> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(60)).user_agent(concat!("StarScreen/", env!("CARGO_PKG_VERSION"))).build();
    let mut files = Vec::new();
    let mut url = Some(format!("{API}/tree?ref=main&recursive=true&per_page=100&pagination=keyset"));
    while let Some(u) = url.take() {
        let r = agent.get(&u).call().context("couldn't reach GitLab")?;
        let next = r.header("link").and_then(|l| l.split(',').find(|p| p.contains("rel=\"next\"")).and_then(|p| p.split(['<', '>']).nth(1)).map(str::to_owned));
        let items: serde_json::Value = r.into_json()?;
        for it in items.as_array().into_iter().flatten() {
            if it["type"] == "blob" {
                if let Some(p) = it["path"].as_str().filter(|p| wanted(p)) {
                    files.push(p.to_owned());
                }
            }
        }
        url = next;
        if files.len() > 2000 {
            bail!("PlanetFab's file list is longer than expected");
        }
    }
    if !files.iter().any(|f| f == "requirements.txt") || !files.iter().any(|f| f.starts_with("planetfab/")) {
        bail!("GitLab's file list doesn't look like PlanetFab");
    }
    let mut bytes = 0u64;
    for (i, f) in files.iter().enumerate() {
        set(|s| s.msg = format!("Downloading PlanetFab ({}/{})", i + 1, files.len()));
        let enc: String = f.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        let r = agent.get(&format!("{API}/files/{enc}/raw?ref=main")).call().with_context(|| format!("couldn't download {f}"))?;
        let dest = to.join(f);
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut out = std::fs::File::create(&dest)?;
        bytes += std::io::copy(&mut r.into_reader().take(200 << 20), &mut out)?;
    }
    log(&format!("{} files, {:.1} MB downloaded", files.len(), bytes as f64 / 1e6));
    Ok(())
}

/// The game's Data.p4k in the install folder set in Options, if there is one.
fn p4k(game_dir: &str) -> Option<PathBuf> {
    if game_dir.trim().is_empty() {
        return None;
    }
    let g = PathBuf::from(game_dir.trim());
    [g.join("Data.p4k"), g.join("LIVE").join("Data.p4k")].into_iter().find(|p| p.is_file()).or_else(|| crate::passphrase::channel_dirs(Some(&g)).into_iter().map(|d| d.join("Data.p4k")).find(|p| p.is_file()))
}

/// The PlanetFab command for StarScreen's maps: every body, equirectangular, the hill-shaded colour map.
pub fn export_args(out: &Path, width: u32, p4k: Option<&Path>) -> Vec<String> {
    let mut a = vec!["-m".to_owned(), "planetfab".to_owned()];
    if let Some(p) = p4k {
        a.push("--p4k".into());
        a.push(p.display().to_string());
    }
    a.extend(["export", "all", "--projection", "equirectangular", "--layers", "color_shaded,biome_classes", "--width"].map(String::from));
    a.push(width.to_string());
    a.push("--out".into());
    a.push(out.display().to_string());
    a
}

/// Exports every planet and moon in the game files for StarScreen.
pub fn start_export(out_setting: String, game_dir: String, width: u32) {
    if !is_ready() {
        set(|s| {
            s.state = "failed".into();
            s.msg = "Set up PlanetFab first.".into();
        });
        return;
    }
    if !begin("exporting", "Exporting the planets and moons (a few seconds each)") {
        return;
    }
    std::thread::spawn(move || finish(export(&out_setting, &game_dir, width)));
}

fn export(out_setting: &str, game_dir: &str, width: u32) -> Result<String> {
    let out = out_dir(out_setting);
    std::fs::create_dir_all(&out).with_context(|| format!("couldn't make {}", out.display()))?;
    let width = if width >= 8192 { 8192 } else { 4096 };
    let p4k = p4k(game_dir);
    let home = home();
    let args = export_args(&out, width, p4k.as_deref());
    log(&format!("planetfab {}", args[2..].join(" ")));
    let started = SystemTime::now() - Duration::from_secs(2);
    let mut c = Command::new(venv_python(&home));
    c.args(&args).current_dir(&home);
    let out2 = out.clone();
    let mut last = Instant::now() - Duration::from_secs(10);
    run_logged(c, "PlanetFab", move |line| {
        set(|s| s.msg = line.chars().take(120).collect());
        if last.elapsed() > Duration::from_secs(2) {
            last = Instant::now();
            let n = count_since(&out2, Some(started));
            set(|s| s.written = n);
        }
    })?;
    let n = count_since(&out, Some(started));
    let total = count_maps(&out);
    set(|s| {
        s.written = n;
        s.maps = total;
    });
    if n == 0 {
        bail!("PlanetFab finished but wrote no maps StarScreen can use; see the lines above");
    }
    Ok(format!("{n} planets and moons exported to {}. StarScreen uses them the next time you're on one (VerseGuide through VerseMFD on).", out.display()))
}

/// Opens the maps folder.
pub fn open_out(out_setting: &str) {
    let out = out_dir(out_setting);
    let _ = std::fs::create_dir_all(&out);
    #[cfg(windows)]
    let _ = Command::new("explorer").arg(&out).spawn();
    #[cfg(not(windows))]
    let _ = Command::new("xdg-open").arg(&out).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_command_is_equirectangular_shaded_colour() {
        let a = export_args(Path::new("/maps"), 8192, None);
        assert_eq!(&a[..4], &["-m", "planetfab", "export", "all"]);
        assert!(a.windows(2).any(|w| w == ["--projection", "equirectangular"]));
        assert!(a.windows(2).any(|w| w == ["--layers", "color_shaded,biome_classes"]));
        assert!(a.windows(2).any(|w| w == ["--width", "8192"]));
        let b = export_args(Path::new("/maps"), 4096, Some(Path::new("/g/Data.p4k")));
        assert_eq!(&b[2..4], &["--p4k", "/g/Data.p4k"]);
        assert_eq!(b[4], "export");
    }

    /// Downloads PlanetFab and installs its libraries for real: `cargo test -- --ignored setup_for_real`.
    #[test]
    #[ignore]
    fn setup_for_real() {
        let d = std::env::temp_dir().join("pf-setup-test");
        std::env::set_var("XDG_DATA_HOME", &d);
        let r = setup();
        for l in JOB.lock().unwrap().st.log.iter().rev().take(15).rev() {
            println!("{l}");
        }
        println!("{:?} home={}", r.as_ref().map_err(|e| format!("{e:#}")), home().display());
        r.unwrap();
        assert!(is_ready());
    }

    /// The environment and library steps, with a stand-in for PlanetFab's files.
    #[test]
    #[ignore]
    fn venv_and_pip_for_real() {
        let home = std::env::temp_dir().join("pf-venv-test");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("requirements.txt"), "zstandard>=0.22\n").unwrap();
        let py = find_python().expect("a Python 3.10-3.12");
        let mut c = Command::new(&py[0]);
        c.args(&py[1..]).args(["-m", "venv", ".venv"]).current_dir(&home);
        run_logged(c, "Python", |_| {}).unwrap();
        let mut c = Command::new(venv_python(&home));
        c.args(["-m", "pip", "install", "--disable-pip-version-check", "-r", "requirements.txt"]).current_dir(&home);
        let mut lines = 0;
        run_logged(c, "pip", |_| lines += 1).unwrap();
        for l in JOB.lock().unwrap().st.log.iter().rev().take(4).rev() {
            println!("{l}");
        }
        assert!(lines > 0);
        let o = Command::new(venv_python(&home)).args(["-c", "import zstandard; print('ok')"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "ok");
    }

    #[test]
    fn takes_only_planetfabs_own_files() {
        assert!(wanted("planetfab/cli.py") && wanted("planetfab/shaders/relief.hlsl") && wanted("requirements.txt") && wanted("LICENSE"));
        assert!(!wanted("docs/images/banner.jpg") && !wanted("tools/make_icon.py") && !wanted("planetfab/../x.py") && !wanted("/etc/x") && !wanted("planetfab\\x.py"));
    }

    #[test]
    fn counts_bodies_with_usable_maps() {
        let d = std::env::temp_dir().join(format!("pf-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("stanton2b_daymar")).unwrap();
        std::fs::create_dir_all(d.join("stanton1_hurston")).unwrap();
        for f in ["stanton2b_daymar/stanton2b_daymar_8192x4096_color_shaded.png", "stanton2b_daymar/stanton2b_daymar_8192x4096_color.png", "stanton1_hurston/stanton1_hurston_8192x4096_eckert4_color.png"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        assert_eq!(count_maps(&d), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
