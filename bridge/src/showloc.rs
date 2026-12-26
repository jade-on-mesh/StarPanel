//! Positions from the game's /showlocation chat command: the game copies
//! "Coordinates: x:… y:… z:…" to the clipboard, and the bridge picks it up.
//!
//! Only that text is read from the clipboard; anything else on it is ignored and never logged.
//! The Locate button can type /showlocation into the game for you (one press, one command, the
//! same keys you'd press yourself); it never runs on its own.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fix {
    /// Metres, in the star system's frame.
    pub pos: [f64; 3],
    /// Unix seconds when it was copied.
    pub at: f64,
    pub seq: u64,
}

/// x, y and z (metres) from the clipboard text, if it's a /showlocation result.
pub fn parse(text: &str) -> Option<[f64; 3]> {
    if text.len() > 600 || !text.to_ascii_lowercase().contains("coordinates") {
        return None;
    }
    let mut out = [0.0; 3];
    for (i, axis) in ['x', 'y', 'z'].iter().enumerate() {
        let lower = text.to_ascii_lowercase();
        let mut found = None;
        let bytes = lower.as_bytes();
        for (k, _) in lower.match_indices(*axis) {
            // The axis letter as its own word, then ':' or '='.
            if k > 0 && bytes[k - 1].is_ascii_alphanumeric() {
                continue;
            }
            let rest = lower[k + 1..].trim_start();
            let Some(rest) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) else { continue };
            let rest = rest.trim_start();
            let n: String = rest.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '-' | '.' | ',' | '+' | 'e' | 'E')).filter(|c| *c != ',').collect();
            if let Ok(v) = n.parse::<f64>() {
                found = Some(v);
                break;
            }
        }
        out[i] = found?;
    }
    if out.iter().all(|v| v.is_finite()) {
        Some(out)
    } else {
        None
    }
}

pub fn now_unix() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// 0 not available here, 1 ready, 2 typing.
pub static LOCATE: AtomicU8 = AtomicU8::new(0);

/// Starts watching the clipboard; the newest position lands in the returned slot.
/// (The app restarts the bridge in the same process: one watcher serves them all.)
pub fn start() -> Arc<Mutex<Option<Fix>>> {
    static SLOT: std::sync::OnceLock<Arc<Mutex<Option<Fix>>>> = std::sync::OnceLock::new();
    if cfg!(windows) || which("xdotool") {
        LOCATE.store(1, Ordering::Relaxed);
    }
    SLOT.get_or_init(|| {
        let slot = Arc::new(Mutex::new(None));
        watch(Arc::clone(&slot));
        slot
    })
    .clone()
}

fn watch(out: Arc<Mutex<Option<Fix>>>) {
    std::thread::spawn(move || {
        let mut last_mark: Option<u64> = None;
        let mut last_text = String::new();
        let mut seq = 0u64;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let Some((mark, text)) = clip::read(last_mark) else { continue };
            last_mark = Some(mark);
            if text == last_text {
                continue;
            }
            last_text = text;
            if let Some(pos) = parse(&last_text) {
                seq += 1;
                tracing::info!("position from /showlocation");
                *out.lock().expect("fix") = Some(Fix { pos, at: now_unix(), seq });
            }
        }
    });
}

fn which(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// The chat command for an emote's action ("emote_dance": "/dance"). Combat signals have none.
pub fn emote_command(action: &str) -> Option<&'static str> {
    const ALL: [&str; 34] = [
        "/agree", "/angry", "/atease", "/attention", "/blah", "/bored", "/bow", "/burp", "/cheer", "/chicken", "/clap", "/come", "/cry", "/dance", "/disagree", "/failure", "/flex", "/flirt", "/gasp",
        "/gloat", "/greet", "/laugh", "/launch", "/point", "/rude", "/salute", "/sit", "/sleep", "/smell", "/taunt", "/threaten", "/wait", "/wave", "/whistle",
    ];
    let e = action.strip_prefix("emote_")?;
    ALL.into_iter().find(|c| &c[1..] == e)
}

/// Types a chat command into the game, one at a time. False when that can't be done here, or one
/// is being typed already.
pub fn type_command(cmd: &'static str) -> bool {
    if LOCATE.compare_exchange(1, 2, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return false;
    }
    std::thread::spawn(move || {
        if let Err(e) = keys::type_chat(cmd) {
            tracing::warn!("couldn't type {cmd}: {e:#}");
        }
        std::thread::sleep(Duration::from_millis(400));
        LOCATE.store(1, Ordering::Relaxed);
    });
    true
}

/// Types /showlocation into the game (Enter, the command, Enter, Esc), then gives the focus back.
pub fn locate() {
    if LOCATE.load(Ordering::Relaxed) != 1 {
        return;
    }
    LOCATE.store(2, Ordering::Relaxed);
    std::thread::spawn(|| {
        if let Err(e) = keys::type_chat("/showlocation") {
            tracing::warn!("couldn't type /showlocation: {e:#}");
        }
        std::thread::sleep(Duration::from_millis(400));
        LOCATE.store(1, Ordering::Relaxed);
    });
}

#[cfg(windows)]
mod clip {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;

    /// The clipboard's text when it changed since `last` (Windows counts every change).
    pub fn read(last: Option<u64>) -> Option<(u64, String)> {
        unsafe {
            let n = GetClipboardSequenceNumber() as u64;
            if Some(n) == last {
                return None;
            }
            if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
                return Some((n, String::new()));
            }
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None; // busy: try again next time
            }
            let mut text = String::new();
            let h: HANDLE = GetClipboardData(CF_UNICODETEXT);
            if !h.is_null() {
                let p = GlobalLock(h) as *const u16;
                if !p.is_null() {
                    let max = (GlobalSize(h) / 2).min(2048);
                    let mut len = 0;
                    while len < max && *p.add(len) != 0 {
                        len += 1;
                    }
                    text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                    GlobalUnlock(h);
                }
            }
            CloseClipboard();
            Some((n, text))
        }
    }
}

#[cfg(not(windows))]
mod clip {
    use std::process::Command;

    /// The clipboard's text (through wl-paste or xclip; the game runs under Wine or Proton).
    pub fn read(last: Option<u64>) -> Option<(u64, String)> {
        let tries: [(&str, &[&str]); 3] = [("wl-paste", &["-n", "-t", "text"]), ("xclip", &["-selection", "clipboard", "-o"]), ("xsel", &["-b", "-o"])];
        for (cmd, args) in tries {
            if let Ok(o) = Command::new(cmd).args(args).output() {
                if o.status.success() {
                    let t = String::from_utf8_lossy(&o.stdout[..o.stdout.len().min(2048)]).into_owned();
                    let mark = last.unwrap_or(0) + 1;
                    return Some((mark, t));
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        None
    }
}

#[cfg(windows)]
mod keys {
    use anyhow::{bail, Result};
    use std::time::Duration;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, SendInput, VkKeyScanW, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetForegroundWindow, SetForegroundWindow};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn scan(sc: u16, up: bool) {
        let ki = KEYBDINPUT { wVk: 0, wScan: sc, dwFlags: KEYEVENTF_SCANCODE | if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
        let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
        unsafe {
            SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    fn press(sc: u16) {
        scan(sc, false);
        scan(sc, true);
    }

    /// One character, with Shift when this keyboard layout needs it (games read scan codes).
    fn char_key(c: char) {
        unsafe {
            let vk = VkKeyScanW(c as u16);
            if vk == -1 {
                return;
            }
            let shift = (vk >> 8) & 1 != 0;
            let sc = MapVirtualKeyW((vk & 0xFF) as u32, MAPVK_VK_TO_VSC) as u16;
            if shift {
                scan(0x2A, false);
            }
            press(sc);
            if shift {
                scan(0x2A, true);
            }
        }
    }

    pub fn type_chat(cmd: &str) -> Result<()> {
        unsafe {
            let title = wide("Star Citizen");
            let game = FindWindowW(std::ptr::null(), title.as_ptr());
            if game.is_null() {
                bail!("the game's window isn't open");
            }
            let before = GetForegroundWindow();
            if before != game {
                SetForegroundWindow(game);
                std::thread::sleep(Duration::from_millis(250));
            }
            const ENTER: u16 = 0x1C;
            const ESC: u16 = 0x01;
            press(ENTER);
            std::thread::sleep(Duration::from_millis(400));
            for c in cmd.chars() {
                char_key(c);
            }
            std::thread::sleep(Duration::from_millis(100));
            press(ENTER);
            std::thread::sleep(Duration::from_millis(300));
            press(ESC);
            if before != game && !before.is_null() {
                std::thread::sleep(Duration::from_millis(200));
                SetForegroundWindow(before);
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod keys {
    use anyhow::{bail, Result};
    use std::process::Command;

    pub fn type_chat(cmd: &str) -> Result<()> {
        let ok = Command::new("xdotool")
            .args(["search", "--name", "^Star Citizen$", "windowactivate", "--sync", "key", "Return", "sleep", "0.4", "type", "--delay", "25", cmd])
            .status()?
            .success()
            && Command::new("xdotool").args(["key", "Return", "sleep", "0.3", "key", "Escape"]).status()?.success();
        if !ok {
            bail!("xdotool couldn't find the game's window");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emotes_have_their_command() {
        assert_eq!(emote_command("emote_atease"), Some("/atease"));
        assert_eq!(emote_command("emote_cs_left"), None);
        assert_eq!(emote_command("v_eject"), None);
        // Every one on the panels' sheet.
        let ui = include_str!("../../firmware/lib/vmfd_core/src/vmfd_ui_pages.c");
        let list = ui.split("EMOTES[] = {").nth(1).unwrap().split('}').next().unwrap();
        for e in list.split(',').map(|x| x.trim().trim_matches('"')).filter(|x| !x.is_empty()) {
            assert!(emote_command(&format!("emote_{e}")).is_some(), "{e}");
        }
    }

    #[test]
    fn reads_showlocation() {
        let p = parse("Coordinates: x:-18930539540.392 y:-2610158765.392 z:0.0").unwrap();
        assert_eq!(p, [-18930539540.392, -2610158765.392, 0.0]);
        // Other layouts seen over the patches: commas in numbers, '=', other order, a line before.
        let p = parse("Location\nCoordinates: z = 12.5, x = 1,234.5, y=-3").unwrap();
        assert_eq!(p, [1234.5, -3.0, 12.5]);
        assert!(parse("just some text with x: 1 y: 2 z: 3").is_none());
        assert!(parse("Coordinates: x:1 y:2").is_none());
    }
}
