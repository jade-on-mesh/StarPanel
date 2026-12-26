//! Vosk (alphacephei.com/vosk, Apache-2.0): offline speech recognition for voice commands, as an
//! option to Windows' own recogniser, and the recogniser on Linux.
//!
//! Nothing of Vosk ships with StarScreen. **Options › Voice commands › Download Vosk** fetches, onto
//! this PC only:
//! - the Vosk library 0.3.45 from Vosk's GitHub releases (checked against the SHA-256 below);
//! - the small English model (vosk-model-small-en-us-0.15, about 40 MB) from alphacephei.com.
//! Both go to `data_dir/vosk`. Sound never leaves the PC: the microphone is read here and turned
//! into text here.
//!
//! Recognition uses a grammar of the wake word plus each command (and the ways you've taught it to
//! hear them), so only those can come out. **Teach** listens with no grammar while you say one
//! command three times and keeps what Vosk heard as more ways to say it (`voice_aliases.json`).

use std::collections::HashMap;
use std::ffi::{c_char, c_float, c_int, c_short, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value as J;

use crate::voice::Heard;

const LIB_VERSION: &str = "0.3.45";
#[cfg(windows)]
const LIB_ZIP: (&str, &str) = (
    "vosk-win64-0.3.45.zip",
    "f1dcc9cca460630f81ea8f71794f69c80bed6556d2a4e6237b5785e1d2dff34b",
);
#[cfg(not(windows))]
const LIB_ZIP: (&str, &str) = (
    "vosk-linux-x86_64-0.3.45.zip",
    "bbdc8ed85c43979f6443142889770ea95cbfbc56cffb5c5dcd73afa875c5fbb2",
);
#[cfg(windows)]
const LIB_FILES: &[&str] = &["libvosk.dll", "libstdc++-6.dll", "libwinpthread-1.dll", "libgcc_s_seh-1.dll"];
#[cfg(not(windows))]
const LIB_FILES: &[&str] = &["libvosk.so"];
#[cfg(windows)]
const LIB_MAIN: &str = "libvosk.dll";
#[cfg(not(windows))]
const LIB_MAIN: &str = "libvosk.so";
const MODEL: &str = "vosk-model-small-en-us-0.15";
const RATE: u32 = 16000;

/// What the app shows about the download.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Install {
    pub installed: bool,
    pub busy: bool,
    pub step: String,
    pub error: String,
}

pub static INSTALL: LazyLock<Mutex<Install>> = LazyLock::new(|| Mutex::new(Install::default()));
/// The command to teach, set by the app; the recogniser picks it up.
/// Whether Vosk is the engine listening right now (teaching needs it).
pub static LISTENING: AtomicBool = AtomicBool::new(false);
pub static TEACH: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));
/// What teaching has heard so far, for the app ("gear down": ["gear down", "here down"]).
pub static TEACH_HEARD: LazyLock<Mutex<(String, Vec<String>)>> = LazyLock::new(|| Mutex::new((String::new(), Vec::new())));
/// Taught ways of saying a command: what Vosk hears → the command.
pub static ALIASES: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("vosk")
}

pub fn installed(data_dir: &Path) -> bool {
    let d = dir(data_dir);
    LIB_FILES.iter().all(|f| d.join("lib").join(f).is_file()) && d.join(MODEL).join("am").is_dir()
}

fn aliases_path(data_dir: &Path) -> PathBuf {
    data_dir.join("voice_aliases.json")
}

/// The taught ways of saying each command, as saved (command → what was heard).
pub fn load_aliases(data_dir: &Path) -> HashMap<String, Vec<String>> {
    let m: HashMap<String, Vec<String>> = std::fs::read(aliases_path(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut flat = ALIASES.lock().expect("aliases");
    flat.clear();
    for (cmd, said) in &m {
        for s in said {
            flat.insert(s.clone(), cmd.clone());
        }
    }
    m
}

pub fn forget_aliases(data_dir: &Path, command: &str) {
    let mut m = load_aliases(data_dir);
    m.remove(command);
    let _ = std::fs::write(aliases_path(data_dir), serde_json::to_vec_pretty(&m).unwrap_or_default());
    load_aliases(data_dir);
}

fn add_aliases(data_dir: &Path, command: &str, heard: &[String]) {
    let mut m = load_aliases(data_dir);
    let e = m.entry(command.to_owned()).or_default();
    for h in heard {
        if h != command && !e.contains(h) {
            e.push(h.clone());
        }
    }
    let _ = std::fs::write(aliases_path(data_dir), serde_json::to_vec_pretty(&m).unwrap_or_default());
    load_aliases(data_dir);
}

// ---- Download -------------------------------------------------------------------------------------

/// Downloads the library and model (in a thread of its own; INSTALL says how it's going).
pub fn install(data_dir: PathBuf) {
    {
        let mut i = INSTALL.lock().expect("vosk install");
        if i.busy {
            return;
        }
        *i = Install { busy: true, step: "Starting".into(), ..Default::default() };
    }
    std::thread::spawn(move || {
        let r = install_now(&data_dir);
        let mut i = INSTALL.lock().expect("vosk install");
        i.busy = false;
        i.installed = installed(&data_dir);
        match r {
            Ok(()) => i.step = "Ready".into(),
            Err(e) => {
                i.error = format!("{e:#}");
                i.step = String::new();
                tracing::warn!("Vosk download failed: {e:#}");
            }
        }
    });
}

fn step(s: &str) {
    INSTALL.lock().expect("vosk install").step = s.to_owned();
}

fn fetch(url: &str) -> Result<Vec<u8>> {
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(120)).redirects(8).build();
    let resp = agent.get(url).set("User-Agent", concat!("StarScreen/", env!("CARGO_PKG_VERSION"))).call().with_context(|| format!("downloading {url}"))?;
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut resp.into_reader().take(400 << 20), &mut out)?;
    Ok(out)
}

use std::io::Read as _;

fn install_now(data_dir: &Path) -> Result<()> {
    let d = dir(data_dir);
    std::fs::create_dir_all(d.join("lib"))?;
    if !LIB_FILES.iter().all(|f| d.join("lib").join(f).is_file()) {
        step("Downloading the Vosk library (GitHub)");
        let url = format!("https://github.com/alphacep/vosk-api/releases/download/v{LIB_VERSION}/{}", LIB_ZIP.0);
        let zip = fetch(&url)?;
        let got = hex(ring::digest::digest(&ring::digest::SHA256, &zip).as_ref());
        if got != LIB_ZIP.1 {
            bail!("the Vosk library download didn't match its checksum");
        }
        step("Unpacking the library");
        for (name, data) in unzip(&zip)? {
            let base = name.rsplit('/').next().unwrap_or("");
            if LIB_FILES.contains(&base) {
                std::fs::write(d.join("lib").join(base), data)?;
            }
        }
    }
    if !d.join(MODEL).join("am").is_dir() {
        step("Downloading the English model (alphacephei.com, about 40 MB)");
        let zip = fetch(&format!("https://alphacephei.com/vosk/models/{MODEL}.zip"))?;
        step("Unpacking the model");
        let tmp = d.join(format!("{MODEL}.part"));
        let _ = std::fs::remove_dir_all(&tmp);
        for (name, data) in unzip(&zip)? {
            let Some(rel) = name.strip_prefix(&format!("{MODEL}/")) else { continue };
            if rel.is_empty() || rel.ends_with('/') || rel.split('/').any(|p| p == ".." || p.is_empty()) {
                continue;
            }
            let out = tmp.join(rel);
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::write(out, data)?;
        }
        if !tmp.join("am").is_dir() {
            bail!("the model download wasn't a Vosk model");
        }
        let _ = std::fs::remove_dir_all(d.join(MODEL));
        std::fs::rename(&tmp, d.join(MODEL))?;
    }
    Ok(())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The files in a zip (stored or deflated), from its central directory.
pub fn unzip(z: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let u16_at = |o: usize| -> Result<usize> { z.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or_else(|| anyhow!("zip cut short")) };
    let u32_at = |o: usize| -> Result<usize> { z.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or_else(|| anyhow!("zip cut short")) };
    let eocd = (0..z.len().saturating_sub(21)).rev().find(|&i| z[i..].starts_with(&[0x50, 0x4b, 5, 6])).ok_or_else(|| anyhow!("not a zip"))?;
    let count = u16_at(eocd + 10)?;
    let mut at = u32_at(eocd + 16)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(at)? != 0x0201_4b50 {
            bail!("bad zip directory");
        }
        let method = u16_at(at + 10)?;
        let csize = u32_at(at + 20)?;
        let usize_ = u32_at(at + 24)?;
        let (nlen, xlen, clen) = (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
        let local = u32_at(at + 42)?;
        let name = String::from_utf8_lossy(z.get(at + 46..at + 46 + nlen).ok_or_else(|| anyhow!("zip cut short"))?).into_owned();
        at += 46 + nlen + xlen + clen;
        if name.ends_with('/') {
            continue;
        }
        let data_at = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let raw = z.get(data_at..data_at + csize).ok_or_else(|| anyhow!("zip cut short"))?;
        let data = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, usize_.max(1) + 16).map_err(|e| anyhow!("unzip {name}: {e:?}"))?,
            m => bail!("zip method {m} in {name}"),
        };
        out.push((name, data));
    }
    Ok(out)
}

// ---- The library ----------------------------------------------------------------------------------

type ModelNew = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type RecNew = unsafe extern "C" fn(*mut c_void, c_float) -> *mut c_void;
type RecNewGrm = unsafe extern "C" fn(*mut c_void, c_float, *const c_char) -> *mut c_void;
type RecSetWords = unsafe extern "C" fn(*mut c_void, c_int);
type RecAccept = unsafe extern "C" fn(*mut c_void, *const c_short, c_int) -> c_int;
type RecResult = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type RecFree = unsafe extern "C" fn(*mut c_void);
type SetLog = unsafe extern "C" fn(c_int);

struct Lib {
    model_new: ModelNew,
    rec_new: RecNew,
    rec_new_grm: RecNewGrm,
    set_words: RecSetWords,
    accept: RecAccept,
    result: RecResult,
    final_result: RecResult,
    rec_free: RecFree,
}

#[cfg(windows)]
unsafe fn open(path: &Path) -> Result<*mut c_void> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // LOAD_WITH_ALTERED_SEARCH_PATH: its own DLLs (libstdc++ and the rest) are found beside it.
    let h = windows_sys::Win32::System::LibraryLoader::LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), 0x8);
    if h.is_null() {
        bail!("can't load {}", path.display());
    }
    Ok(h as *mut c_void)
}

#[cfg(windows)]
unsafe fn sym(h: *mut c_void, name: &str) -> Result<*const c_void> {
    let c = CString::new(name)?;
    windows_sys::Win32::System::LibraryLoader::GetProcAddress(h as _, c.as_ptr() as *const u8).map(|f| f as *const c_void).ok_or_else(|| anyhow!("Vosk has no {name}"))
}

#[cfg(not(windows))]
#[link(name = "dl")]
extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[cfg(not(windows))]
unsafe fn open(path: &Path) -> Result<*mut c_void> {
    let c = CString::new(path.to_string_lossy().as_bytes())?;
    let h = dlopen(c.as_ptr(), 2 /* RTLD_NOW */);
    if h.is_null() {
        bail!("can't load {}", path.display());
    }
    Ok(h)
}

#[cfg(not(windows))]
unsafe fn sym(h: *mut c_void, name: &str) -> Result<*const c_void> {
    let c = CString::new(name)?;
    let p = dlsym(h, c.as_ptr());
    if p.is_null() {
        bail!("Vosk has no {name}");
    }
    Ok(p as *const c_void)
}

impl Lib {
    fn load(lib_dir: &Path) -> Result<Lib> {
        unsafe {
            let h = open(&lib_dir.join(LIB_MAIN))?;
            macro_rules! f {
                ($n:expr, $t:ty) => {
                    std::mem::transmute::<*const c_void, $t>(sym(h, $n)?)
                };
            }
            let set_log: SetLog = f!("vosk_set_log_level", SetLog);
            set_log(-1);
            Ok(Lib {
                model_new: f!("vosk_model_new", ModelNew),
                rec_new: f!("vosk_recognizer_new", RecNew),
                rec_new_grm: f!("vosk_recognizer_new_grm", RecNewGrm),
                set_words: f!("vosk_recognizer_set_words", RecSetWords),
                accept: f!("vosk_recognizer_accept_waveform_s", RecAccept),
                result: f!("vosk_recognizer_result", RecResult),
                final_result: f!("vosk_recognizer_final_result", RecResult),
                rec_free: f!("vosk_recognizer_free", RecFree),
            })
        }
    }
}

/// The text and the average word confidence of a Vosk result.
pub fn parse_result(json: &str) -> (String, f32) {
    let v: J = serde_json::from_str(json).unwrap_or(J::Null);
    let text = v["text"].as_str().unwrap_or("").trim().to_owned();
    let words = v["result"].as_array().map(|a| a.iter().filter_map(|w| w["conf"].as_f64()).collect::<Vec<_>>()).unwrap_or_default();
    let conf = if words.is_empty() { if text.is_empty() { 0.0 } else { 1.0 } } else { (words.iter().sum::<f64>() / words.len() as f64) as f32 };
    (text, conf)
}

/// How long after the wake word alone a command counts.
const WAKE_WINDOW: Duration = Duration::from_secs(6);

/// Two short rising notes, as the Windows helper plays, to say the wake word was heard.
fn chime() {
    std::thread::spawn(|| {
        // Only once the speaker has stopped talking.
        crate::voiceaudio::wait_for_quiet(Duration::from_millis(400), Duration::from_secs(3));
        let (v, rate) = crate::voice::ack_samples();
        let _ = crate::voiceaudio::play(&v, rate, &AtomicBool::new(false));
    });
}

/// The grammar: the wake word with each command and each taught way of saying one, and "[unk]" so
/// other speech comes out as unknown rather than as the nearest command.
pub fn grammar(wake: &str, phrases: &[&str]) -> String {
    let wake = wake.trim().to_lowercase();
    let aliases: Vec<String> = ALIASES.lock().expect("aliases").keys().cloned().collect();
    let mut all: Vec<String> = phrases.iter().map(|p| format!("{wake} {p}").trim().to_owned()).collect();
    all.extend(aliases.iter().map(|a| format!("{wake} {a}").trim().to_owned()));
    // The wake word alone (a tone, then the command) and the commands alone, which count only
    // in the few seconds after it.
    if !wake.is_empty() {
        all.push(wake.clone());
        all.extend(phrases.iter().map(|p| p.to_string()));
        all.extend(aliases);
    }
    // The companion's name on its own: always heard, no chime (it answers in words).
    all.extend(crate::voice::call_phrases().iter().map(|p| p.to_string()));
    all.push("[unk]".into());
    serde_json::to_string(&all).unwrap_or_default()
}

/// Listens until `stop`, sending what it hears as the Windows helper does (READY, HEARD, MISSED,
/// LEVEL), and teaches a command when TEACH is set.
pub fn run(data_dir: PathBuf, wake: String, phrases: Vec<&'static str>, mic: Option<String>, tx: mpsc::Sender<Heard>, stop: std::sync::Arc<AtomicBool>) {
    std::thread::spawn(move || {
        if let Err(e) = listen(&data_dir, &wake, &phrases, mic.as_deref(), &tx, &stop) {
            let _ = tx.send(Heard::NoRecognizer(format!("{e:#}")));
        }
    });
}

fn listen(data_dir: &Path, wake: &str, phrases: &[&'static str], mic: Option<&str>, tx: &mpsc::Sender<Heard>, stop: &AtomicBool) -> Result<()> {
    if !installed(data_dir) {
        bail!("Vosk isn't downloaded yet (Options › Voice commands › Download Vosk)");
    }
    let d = dir(data_dir);
    let lib = Lib::load(&d.join("lib"))?;
    let model_path = CString::new(d.join(MODEL).to_string_lossy().as_bytes())?;
    let model = unsafe { (lib.model_new)(model_path.as_ptr()) };
    if model.is_null() {
        bail!("Vosk couldn't read its model in {}", d.join(MODEL).display());
    }
    load_aliases(data_dir);
    let new_rec = |teach: bool| -> *mut c_void {
        unsafe {
            let r = if teach {
                (lib.rec_new)(model, RATE as c_float)
            } else {
                let g = CString::new(grammar(wake, phrases)).unwrap_or_default();
                (lib.rec_new_grm)(model, RATE as c_float, g.as_ptr())
            };
            if !r.is_null() {
                (lib.set_words)(r, 1);
            }
            r
        }
    };
    let mut rec = new_rec(false);
    if rec.is_null() {
        bail!("Vosk couldn't start a recogniser");
    }
    let _ = tx.send(Heard::Info("using Vosk (small English model, offline)".into()));
    let _ = tx.send(Heard::Info(match mic {
        Some(m) if !m.trim().is_empty() => format!("listening to {m}"),
        _ => "listening to the default microphone".into(),
    }));
    let _ = tx.send(Heard::Ready);
    LISTENING.store(true, Ordering::Relaxed);
    struct Off;
    impl Drop for Off {
        fn drop(&mut self) {
            LISTENING.store(false, Ordering::Relaxed);
        }
    }
    let _off = Off;

    let mut awake_until: Option<Instant> = None;
    let mut teaching: Option<String> = None;
    let mut taught: Vec<String> = Vec::new();
    let mut peak = 0i32;
    let mut level_at = Instant::now();
    let result_of = |f: RecResult, r: *mut c_void| -> String { unsafe { CStr::from_ptr(f(r)).to_string_lossy().into_owned() } };
    crate::voiceaudio::stream_shared(mic, &mut |samples| {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        for s in samples {
            peak = peak.max((*s as i32).abs());
        }
        if level_at.elapsed() >= Duration::from_secs(5) {
            // As System.Speech reports it: 0..100.
            let _ = tx.send(Heard::Level(((peak as f32 / 32767.0).sqrt() * 100.0).min(100.0) as u8));
            peak = 0;
            level_at = Instant::now();
        }
        // A command to teach: listen freely until it's been said three times.
        if teaching.is_none() {
            if let Some(cmd) = TEACH.lock().expect("teach").take() {
                unsafe { (lib.rec_free)(rec) };
                rec = new_rec(true);
                *TEACH_HEARD.lock().expect("teach") = (cmd.clone(), Vec::new());
                let _ = tx.send(Heard::Info(format!("teaching \"{cmd}\": say it three times, without the wake word")));
                teaching = Some(cmd);
                taught.clear();
            }
        }
        let done = unsafe { (lib.accept)(rec, samples.as_ptr(), samples.len() as c_int) } == 1;
        if !done {
            return true;
        }
        let (text, conf) = parse_result(&result_of(lib.result, rec));
        if text.is_empty() || text == "[unk]" {
            return true;
        }
        if let Some(cmd) = teaching.clone() {
            let said = text.strip_prefix(&format!("{} ", wake.to_lowercase())).unwrap_or(&text).to_owned();
            taught.push(said.clone());
            TEACH_HEARD.lock().expect("teach").1 = taught.clone();
            let _ = tx.send(Heard::Info(format!("teaching \"{cmd}\": heard \"{said}\" ({} of 3)", taught.len())));
            if taught.len() >= 3 {
                add_aliases(data_dir, &cmd, &taught);
                let _ = tx.send(Heard::Info(format!("learned how you say \"{cmd}\"")));
                teaching = None;
                unsafe { (lib.rec_free)(rec) };
                rec = new_rec(false);
            }
            return true;
        }
        if text.split_whitespace().any(|w| w == "[unk]") {
            let _ = tx.send(Heard::Missed(text.replace("[unk]", "…"), conf));
            return true;
        }
        // The companion called by name: no chime, it says "Yes?" (with or without the wake word first).
        let wl = wake.trim().to_lowercase();
        let called = text.strip_prefix(&format!("{wl} ")).unwrap_or(&text);
        if crate::voice::is_call(called) {
            let _ = tx.send(Heard::Phrase(called.to_owned(), conf.max(0.5)));
            return true;
        }
        // The wake word alone: the tone, then a few seconds to say the command.
        if !wl.is_empty() && text == wl {
            if !crate::voice::PAUSED.load(std::sync::atomic::Ordering::Relaxed) {
                chime();
            }
            let _ = tx.send(Heard::Wake);
            awake_until = Some(Instant::now() + WAKE_WINDOW);
            return true;
        }
        // Her name and a command in one breath: "nova, play the radio".
        let named = crate::voice::call_phrases().iter().filter_map(|p| called.strip_prefix(p)?.strip_prefix(' ')).min_by_key(|r| r.len());
        let rest = match named.or_else(|| text.strip_prefix(&format!("{wl} "))) {
            Some(r) => {
                let _ = tx.send(Heard::Wake);
                r
            }
            // A command alone counts only just after the wake word.
            None if wl.is_empty() || crate::voice::AWAKE.load(std::sync::atomic::Ordering::Relaxed) || awake_until.is_some_and(|t| Instant::now() < t) => text.as_str(),
            None => return true,
        };
        awake_until = None;
        // A taught way of saying a command comes back as the command itself.
        let cmd = ALIASES.lock().expect("aliases").get(rest).cloned();
        let text = format!("{wl} {}", cmd.as_deref().unwrap_or(rest)).trim().to_owned();
        let _ = tx.send(Heard::Phrase(text, conf));
        true
    })?;
    unsafe {
        let _ = result_of(lib.final_result, rec);
        (lib.rec_free)(rec);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_and_grammar() {
        let (t, c) = parse_result(r#"{"result":[{"conf":1.0,"word":"computer"},{"conf":0.5,"word":"gear"}],"text":"computer gear"}"#);
        assert_eq!(t, "computer gear");
        assert!((c - 0.75).abs() < 1e-6);
        assert_eq!(parse_result(r#"{"text":""}"#), (String::new(), 0.0));
        let g = grammar("Computer", &["gear down", "show map"]);
        let v: Vec<String> = serde_json::from_str(&g).unwrap();
        assert!(v.contains(&"computer gear down".to_string()) && v.last().unwrap() == "[unk]");
    }

    #[test]
    fn unzips_stored_and_deflated() {
        // A zip made by Python's zipfile with one stored and one deflated file.
        let z = include_bytes!("../tests/data/two.zip");
        let files = unzip(z).unwrap();
        let m: HashMap<_, _> = files.into_iter().collect();
        assert_eq!(m["a/stored.txt"], b"stored text\n");
        assert_eq!(m["a/deflated.txt"], "deflated ".repeat(50).into_bytes());
    }
}
