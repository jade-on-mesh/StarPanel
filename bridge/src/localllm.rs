//! A model for the voice companion that StarScreen downloads and runs on this PC: no account, no
//! key, nothing leaves the PC. The model (a GGUF file) comes from Hugging Face, and the server that
//! runs it is llama.cpp's llama-server (MIT licence, github.com/ggml-org/llama.cpp), from its own
//! releases. Both go in StarScreen's data folder under llm/. The server is started with the
//! companion and stopped with StarScreen; it speaks the OpenAI chat API on 127.0.0.1 only.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value as J};

/// Where the server listens (this PC only).
pub const PORT: u16 = 8792;
/// The conversation window in tokens: the companion's prompt (its character, the archive records,
/// what it remembers, the recent conversation) runs to several thousand.
pub const CTX: u32 = 16384;
pub fn base_url() -> String {
    format!("http://127.0.0.1:{PORT}/v1")
}

/// The models offered: id, name, what it's like, file, address, bytes, licence.
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub licence: &'static str,
}

pub const MODELS: &[Model] = &[
    Model {
        id: "small",
        name: "Qwen2.5 1.5B",
        about: "Small and quick, fine on the processor alone; shorter, simpler answers.",
        file: "Qwen2.5-1.5B-Instruct-Q4_K_M.gguf",
        url: "https://huggingface.co/bartowski/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/Qwen2.5-1.5B-Instruct-Q4_K_M.gguf",
        bytes: 986_048_768,
        licence: "Apache 2.0",
    },
    Model {
        id: "medium",
        name: "Phi-3.5 mini",
        about: "A good middle: better answers, still all right on the processor.",
        file: "Phi-3.5-mini-instruct-Q4_K_M.gguf",
        url: "https://huggingface.co/bartowski/Phi-3.5-mini-instruct-GGUF/resolve/main/Phi-3.5-mini-instruct-Q4_K_M.gguf",
        bytes: 2_393_232_672,
        licence: "MIT",
    },
    Model {
        id: "large",
        name: "Qwen2.5 7B",
        about: "The best answers; wants the graphics card (about 5 GB of its memory) to be quick.",
        file: "Qwen2.5-7B-Instruct-Q4_K_M.gguf",
        url: "https://huggingface.co/bartowski/Qwen2.5-7B-Instruct-GGUF/resolve/main/Qwen2.5-7B-Instruct-Q4_K_M.gguf",
        bytes: 4_683_074_240,
        licence: "Apache 2.0",
    },
];

pub fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// What the download is doing, for the app.
#[derive(Clone, Default)]
pub(crate) struct Job {
    pub busy: bool,
    pub what: String,
    pub done: u64,
    pub total: u64,
    pub error: String,
    /// "model" or "voice": which download this is (the app shows its bar under that).
    pub kind: String,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static SERVER: Mutex<Option<(Child, String, bool, String)>> = Mutex::new(None);
/// The graphics cards llama-server sees ("Vulkan0", "NVIDIA GeForce RTX 4070"), asked once.
static DEVICES: Mutex<Option<Vec<(String, String)>>> = Mutex::new(None);

/// Reads `llama-server --list-devices`: lines like "  Vulkan0: NVIDIA GeForce RTX 4070 (12282 MiB,
/// 11000 MiB free)" give ("Vulkan0", "NVIDIA GeForce RTX 4070 (12282 MiB, 11000 MiB free)").
fn parse_devices(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter_map(|l| {
            let (id, name) = l.trim().split_once(": ")?;
            (!id.is_empty() && !id.contains(' ') && id.chars().any(|c| c.is_ascii_digit())).then(|| (id.to_owned(), name.trim().to_owned()))
        })
        .collect()
}

/// The graphics cards the model could run on (empty before llama-server is downloaded).
pub fn devices(data_dir: &Path) -> Vec<(String, String)> {
    let mut g = DEVICES.lock().expect("llm devices");
    if let Some(d) = g.as_ref() {
        return d.clone();
    }
    let Some(exe) = server_exe(data_dir) else { return Vec::new() };
    let mut cmd = Command::new(&exe);
    cmd.arg("--list-devices");
    if let Some(p) = exe.parent() {
        cmd.current_dir(p);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let d = match cmd.output() {
        Ok(o) => parse_devices(&format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
        Err(e) => {
            tracing::warn!("local model: listing graphics cards: {e}");
            Vec::new()
        }
    };
    *g = Some(d.clone());
    d
}

pub(crate) fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("llm")
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

/// llama-server, wherever its archive put it under llm/server/.
fn server_exe(data_dir: &Path) -> Option<PathBuf> {
    fn find(d: &Path, depth: u32) -> Option<PathBuf> {
        for e in std::fs::read_dir(d).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() && depth < 3 {
                if let Some(f) = find(&p, depth + 1) {
                    return Some(f);
                }
            } else if p.file_name().is_some_and(|n| n == exe_name()) {
                return Some(p);
            }
        }
        None
    }
    find(&dir(data_dir).join("server"), 0)
}

pub fn have_model(data_dir: &Path, id: &str) -> bool {
    model(id).is_some_and(|m| std::fs::metadata(dir(data_dir).join(m.file)).is_ok_and(|md| md.len() == m.bytes))
}

/// For the app: each model (downloaded or not), whether the server is here, what's happening.
pub fn status(data_dir: &Path) -> J {
    let job = JOB.lock().expect("llm job").clone().unwrap_or_default();
    let running = SERVER.lock().expect("llm server").as_ref().map(|(_, m, g, d)| json!({"model": m, "gpu": g, "device": d}));
    let devices: Vec<J> = devices(data_dir).into_iter().map(|(id, name)| json!({"id": id, "name": name})).collect();
    json!({
        "models": MODELS.iter().map(|m| json!({"id": m.id, "name": m.name, "about": m.about, "gb": (m.bytes as f64 / 1e9 * 10.0).round() / 10.0, "licence": m.licence, "have": have_model(data_dir, m.id)})).collect::<Vec<_>>(),
        "server": server_exe(data_dir).is_some(),
        "busy": job.busy, "kind": job.kind, "what": job.what, "done": job.done, "total": job.total, "error": job.error,
        "running": running,
        "devices": devices,
    })
}

pub(crate) fn set(f: impl FnOnce(&mut Job)) {
    let mut g = JOB.lock().expect("llm job");
    f(g.get_or_insert_with(Job::default));
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(60)).redirects(8).build()
}

pub(crate) const UA: &str = "StarScreen (github.com/jade-on-mesh/StarScreen)";

/// Fetches `url` into `to`, carrying on from a part-file left by an earlier try, with progress.
pub(crate) fn fetch(url: &str, to: &Path, expect: Option<u64>) -> Result<()> {
    let part = to.with_extension("part");
    let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let mut req = agent().get(url).set("User-Agent", UA);
    if have > 0 {
        req = req.set("Range", &format!("bytes={have}-"));
    }
    let resp = req.call().map_err(|e| anyhow!("{e}"))?;
    let resumed = resp.status() == 206;
    let len: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let start = if resumed { have } else { 0 };
    let total = expect.unwrap_or(start + len);
    set(|j| {
        j.done = start;
        j.total = total;
    });
    let mut f = std::fs::OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(&part)?;
    let mut r = resp.into_reader();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = start;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n])?;
        done += n as u64;
        if done % (1 << 22) < n as u64 {
            set(|j| j.done = done);
        }
    }
    f.flush()?;
    drop(f);
    if let Some(e) = expect {
        if done != e {
            bail!("the download stopped at {done} of {e} bytes: try again to carry on");
        }
    }
    std::fs::rename(&part, to)?;
    set(|j| j.done = done);
    Ok(())
}

/// llama.cpp's archive for this PC: Vulkan (any graphics card) first.
fn server_asset() -> Result<(String, String)> {
    let wants: &[&str] = if cfg!(windows) { &["-bin-win-vulkan-x64.zip", "-bin-win-cpu-x64.zip"] } else { &["-bin-ubuntu-vulkan-x64.zip", "-bin-ubuntu-x64.zip", "-bin-ubuntu-vulkan-x64.tar.gz", "-bin-ubuntu-x64.tar.gz"] };
    release_asset("ggml-org/llama.cpp", wants)
}

/// Unpacks an archive with the system's tar (Windows 10 and later have it; it reads zip too).
pub(crate) fn unpack(archive: &Path, into: &Path) -> Result<()> {
    std::fs::create_dir_all(into)?;
    let mut cmd = Command::new("tar");
    cmd.arg("-xf").arg(archive).arg("-C").arg(into);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let st = cmd.status().context("running tar")?;
    if !st.success() {
        bail!("couldn't unpack {}", archive.display());
    }
    Ok(())
}

/// Runs a download on a thread as the one job (the app shows its progress); refuses a second.
pub(crate) fn run_job(kind: &str, done_text: String, f: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    {
        let g = JOB.lock().expect("llm job");
        if g.as_ref().is_some_and(|j| j.busy) {
            bail!("a download is already going");
        }
    }
    set(|j| *j = Job { busy: true, what: "Starting".into(), kind: kind.to_owned(), ..Default::default() });
    std::thread::spawn(move || {
        let r = f();
        set(|j| {
            j.busy = false;
            match r {
                Ok(()) => {
                    j.what = done_text;
                    j.error.clear();
                }
                Err(e) => {
                    j.what.clear();
                    j.error = format!("{e:#}");
                }
            }
        });
    });
    Ok(())
}

/// A GitHub project's newest release that has a build for this PC: the first file whose name ends
/// with one of `wants` (in that order), looking through the recent releases, nightly builds too
/// (whisper.cpp puts its builds only on those; its tagged releases carry no files).
pub(crate) fn release_asset(repo: &str, wants: &[&str]) -> Result<(String, String)> {
    let list: J = agent().get(&format!("https://api.github.com/repos/{repo}/releases?per_page=20")).set("User-Agent", UA).call().map_err(|e| anyhow!("{e}"))?.into_json()?;
    for rel in list.as_array().into_iter().flatten() {
        let Some(assets) = rel["assets"].as_array() else { continue };
        for w in wants {
            if let Some(a) = assets.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(w))) {
                return Ok((a["name"].as_str().unwrap_or("").to_owned(), a["browser_download_url"].as_str().unwrap_or("").to_owned()));
            }
        }
    }
    bail!("none of {repo}'s recent releases has a build for this PC")
}

/// Downloads the server (if it isn't here) and the model, on a thread; the app watches status().
pub fn download(data_dir: &Path, id: &str) -> Result<()> {
    let m = model(id).ok_or_else(|| anyhow!("no such model"))?;
    {
        let g = JOB.lock().expect("llm job");
        if g.as_ref().is_some_and(|j| j.busy) {
            bail!("a download is already going");
        }
    }
    set(|j| *j = Job { busy: true, what: "Starting".into(), kind: "model".into(), ..Default::default() });
    let d = dir(data_dir);
    let dd = data_dir.to_path_buf();
    std::thread::spawn(move || {
        let r = (|| -> Result<()> {
            std::fs::create_dir_all(&d)?;
            if server_exe(&dd).is_none() {
                set(|j| j.what = "Finding llama.cpp's newest release".into());
                let (name, url) = server_asset()?;
                set(|j| j.what = format!("Downloading llama.cpp ({name})"));
                let archive = d.join(&name);
                fetch(&url, &archive, None)?;
                set(|j| j.what = "Unpacking llama.cpp".into());
                unpack(&archive, &d.join("server"))?;
                let _ = std::fs::remove_file(&archive);
                if server_exe(&dd).is_none() {
                    bail!("llama-server wasn't in the release archive");
                }
            }
            if !have_model(&dd, m.id) {
                set(|j| j.what = format!("Downloading {} ({:.1} GB)", m.name, m.bytes as f64 / 1e9));
                fetch(m.url, &d.join(m.file), Some(m.bytes))?;
            }
            Ok(())
        })();
        set(|j| {
            j.busy = false;
            match r {
                Ok(()) => {
                    j.what = format!("{} is ready", m.name);
                    j.error.clear();
                }
                Err(e) => {
                    j.what.clear();
                    j.error = format!("{e:#}");
                }
            }
        });
    });
    Ok(())
}

/// Starts the server with this model (stopping one running another), unless it's already running it.
/// `device` picks the graphics card ("Vulkan1"; empty: llama.cpp's choice).
pub fn ensure_running(data_dir: &Path, id: &str, gpu: bool, device: &str) -> Result<()> {
    let m = model(id).ok_or_else(|| anyhow!("no such model"))?;
    // Only a card llama-server still lists (a card taken out falls back to its own choice).
    let device = if gpu && !device.is_empty() && devices(data_dir).iter().any(|(d, _)| d == device) { device } else { "" };
    let mut g = SERVER.lock().expect("llm server");
    if let Some((c, mid, gg, dd)) = g.as_mut() {
        if mid == id && *gg == gpu && dd == device && c.try_wait().ok().flatten().is_none() {
            return Ok(());
        }
    }
    if let Some((mut c, _, _, _)) = g.take() {
        let _ = c.kill();
    }
    if !have_model(data_dir, id) {
        bail!("{} isn't downloaded yet", m.name);
    }
    // One left from an earlier run of StarScreen still answering on the port: used if it has the
    // conversation window this needs, else replaced (an older StarScreen started it smaller).
    if std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], PORT)), Duration::from_millis(300)).is_ok() {
        let ctx = served_ctx();
        if ctx.is_some_and(|c| c >= CTX) {
            tracing::info!("local model: a server is already answering on 127.0.0.1:{PORT}; using it");
            return Ok(());
        }
        tracing::info!("local model: replacing the server on 127.0.0.1:{PORT} (its window is {ctx:?} tokens)");
        kill_stale();
        std::thread::sleep(Duration::from_millis(800));
    }
    let exe = server_exe(data_dir).ok_or_else(|| anyhow!("llama-server isn't downloaded yet"))?;
    let mut cmd = Command::new(&exe);
    cmd.arg("-m").arg(dir(data_dir).join(m.file)).args(["--host", "127.0.0.1", "--port", &PORT.to_string(), "-c", &CTX.to_string(), "--alias", "local"]);
    // On the graphics card: much quicker, but it takes memory from the game.
    cmd.args(["-ngl", if gpu { "99" } else { "0" }]);
    if !device.is_empty() {
        // All of it on that one card.
        cmd.args(["--device", device, "-sm", "none"]);
    }
    if let Some(p) = exe.parent() {
        cmd.current_dir(p);
    }
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000 | 0x0000_4000); // no window; below-normal priority, so the game comes first
    }
    let child = cmd.spawn().with_context(|| format!("starting {}", exe.display()))?;
    tracing::info!("local model: {} running on 127.0.0.1:{PORT}{}", m.name, if !gpu { String::new() } else if device.is_empty() { " (graphics card)".into() } else { format!(" (graphics card {device})") });
    *g = Some((child, id.to_owned(), gpu, device.to_owned()));
    Ok(())
}

/// The conversation window of the server answering on the port (llama-server's /props).
fn served_ctx() -> Option<u32> {
    let r: J = ureq::AgentBuilder::new().timeout(Duration::from_secs(3)).build().get(&format!("http://127.0.0.1:{PORT}/props")).call().ok()?.into_json().ok()?;
    r["default_generation_settings"]["n_ctx"].as_u64().or_else(|| r["n_ctx"].as_u64()).map(|c| c as u32)
}

/// Stops a llama-server left running by an earlier StarScreen.
fn kill_stale() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill").args(["/F", "/IM", "llama-server.exe"]).creation_flags(0x0800_0000).status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("pkill").args(["-f", "llama-server"]).status();
    }
}

pub fn stop() {
    if let Some((mut c, _, _, _)) = SERVER.lock().expect("llm server").take() {
        let _ = c.kill();
    }
}

/// Takes a model off this PC.
pub fn remove(data_dir: &Path, id: &str) -> Result<()> {
    let m = model(id).ok_or_else(|| anyhow!("no such model"))?;
    if SERVER.lock().expect("llm server").as_ref().is_some_and(|(_, mid, _, _)| mid == id) {
        stop();
    }
    let f = dir(data_dir).join(m.file);
    let _ = std::fs::remove_file(f.with_extension("part"));
    if f.exists() {
        std::fs::remove_file(f)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_card_list() {
        let out = "ggml_vulkan: Found 2 Vulkan devices:\nAvailable devices:\n  Vulkan0: NVIDIA GeForce RTX 4070 (12282 MiB, 11000 MiB free)\n  Vulkan1: AMD Radeon(TM) Graphics (2048 MiB, 1900 MiB free)\n";
        let d = super::parse_devices(out);
        assert_eq!(d.len(), 2);
        assert_eq!(d[1].0, "Vulkan1");
        assert!(d[1].1.starts_with("AMD Radeon"));
    }
}
