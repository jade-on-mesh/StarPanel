//! Your key bindings, from the game's actionmaps.xml (beside Game.log: user/client/0/Profiles/
//! default). It lists only the bindings you changed; an action not in it keeps the game's default.
//! Read again whenever the game rewrites it.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

struct State {
    dirs: Vec<PathBuf>,
    file: Option<(PathBuf, SystemTime)>,
    text: String,
}

static STATE: Mutex<State> = Mutex::new(State { dirs: Vec::new(), file: None, text: String::new() });

/// The game folders (LIVE, PTU...) to look in.
pub fn set_dirs(dirs: Vec<PathBuf>) {
    STATE.lock().expect("keybinds").dirs = dirs;
}

fn refresh(st: &mut State) {
    // The newest actionmaps.xml of the folders: the one the game played last.
    let newest = st.dirs.iter()
        .map(|d| d.join("user/client/0/Profiles/default/actionmaps.xml"))
        .filter_map(|f| std::fs::metadata(&f).and_then(|m| m.modified()).ok().map(|t| (f, t)))
        .max_by_key(|(_, t)| *t);
    if newest.as_ref().map(|(f, t)| (f, t)) == st.file.as_ref().map(|(f, t)| (f, t)) {
        return;
    }
    st.text = newest.as_ref().and_then(|(f, _)| std::fs::read_to_string(f).ok()).unwrap_or_default();
    st.file = newest;
}

/// The keyboard input an action is bound to, as the game writes it ("kb1_lalt+k"): your binding
/// if you changed it ("" when you unbound it), else `default`.
pub fn keyboard(action: &str, default: &str) -> String {
    let mut st = STATE.lock().expect("keybinds");
    refresh(&mut st);
    keyboard_in(&st.text, action).unwrap_or_else(|| default.to_owned())
}

fn keyboard_in(xml: &str, action: &str) -> Option<String> {
    let at = xml.find(&format!("<action name=\"{action}\""))?;
    let block = &xml[at..];
    let end = block.find("</action>").unwrap_or(block.len());
    let block = &block[..end];
    let mut rest = block;
    while let Some(i) = rest.find("input=\"") {
        let v = &rest[i + 7..];
        let j = v.find('"')?;
        let input = &v[..j];
        if let Some(k) = input.strip_prefix("kb1_") {
            return Some(k.trim().to_owned());
        }
        rest = &v[j..];
    }
    None
}

/// Windows virtual-key codes for a game keyboard input ("lalt+k" -> [0xA4, 0x4B]); None for a
/// key StarScreen can't watch, and for none at all.
pub fn vk_codes(input: &str) -> Option<Vec<i32>> {
    let input = input.trim().trim_start_matches("kb1_");
    if input.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for t in input.split('+') {
        let t = t.trim().to_ascii_lowercase();
        let vk = match t.as_str() {
            "lalt" => 0xA4, "ralt" => 0xA5, "lshift" => 0xA0, "rshift" => 0xA1, "lctrl" => 0xA2, "rctrl" => 0xA3,
            "space" => 0x20, "tab" => 0x09, "enter" => 0x0D, "backspace" => 0x08, "capslock" => 0x14,
            "insert" => 0x2D, "delete" => 0x2E, "home" => 0x24, "end" => 0x23, "pgup" => 0x21, "pgdn" => 0x22,
            "up" => 0x26, "down" => 0x28, "left" => 0x25, "right" => 0x27,
            "minus" => 0xBD, "equals" => 0xBB, "comma" => 0xBC, "period" => 0xBE, "slash" => 0xBF,
            "semicolon" => 0xBA, "apostrophe" => 0xDE, "lbracket" => 0xDB, "rbracket" => 0xDD, "backslash" => 0xDC, "grave" => 0xC0,
            s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic() => s.as_bytes()[0].to_ascii_uppercase() as i32,
            s if s.len() == 1 && s.as_bytes()[0].is_ascii_digit() => s.as_bytes()[0] as i32,
            s if s.starts_with("np_") && s.len() == 4 && s.as_bytes()[3].is_ascii_digit() => 0x60 + (s.as_bytes()[3] - b'0') as i32,
            s if s.starts_with('f') && s[1..].parse::<i32>().is_ok_and(|n| (1..=24).contains(&n)) => 0x6F + s[1..].parse::<i32>().unwrap_or(1),
            _ => return None,
        };
        out.push(vk);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<actionmap name="spaceship_movement">
   <action name="v_vtol_toggle">
    <rebind input="kb1_v"/>
   </action>
   <action name="v_transform_cycle">
    <rebind input="js1_button5"/>
    <rebind input="kb1_lshift+t"/>
   </action>
   <action name="v_transform_deploy">
    <rebind input="kb1_ "/>
   </action>
  </actionmap>"#;
    #[test]
    fn reads_your_bindings_and_keeps_defaults() {
        assert_eq!(keyboard_in(XML, "v_vtol_toggle").as_deref(), Some("v"));
        assert_eq!(keyboard_in(XML, "v_transform_cycle").as_deref(), Some("lshift+t"));
        assert_eq!(keyboard_in(XML, "v_transform_deploy").as_deref(), Some(""));
        assert_eq!(keyboard_in(XML, "v_lights"), None);
        assert_eq!(vk_codes("lalt+k"), Some(vec![0xA4, 0x4B]));
        assert_eq!(vk_codes("f5"), Some(vec![0x74]));
        assert_eq!(vk_codes(""), None);
        assert_eq!(vk_codes("mouse1"), None);
        assert_eq!(press_codes("f6+lalt"), Some(vec![0xA4, 0x75]));
        assert_eq!(press_codes("mouse1"), Some(vec![0x01]));
        assert_eq!(press_codes(" "), None);
    }
}

// ---- The game's default bindings (Data.p4k: Data/Libs/Config/defaultProfile.xml) ------------------

static DEFAULTS: Mutex<Option<(PathBuf, std::collections::HashMap<String, String>)>> = Mutex::new(None);

/// Every action's default keyboard input ("lalt+k"), from a defaultProfile.xml tree.
pub fn defaults_from(root: &crate::scfiles::XNode) -> std::collections::HashMap<String, String> {
    let mut nodes = Vec::new();
    root.walk(&mut nodes);
    let mut out = std::collections::HashMap::new();
    for n in nodes {
        if !n.tag.eq_ignore_ascii_case("action") {
            continue;
        }
        let Some(name) = n.attr("name") else { continue };
        // keyboard="lalt+k", or a <keyboard input="..."/> (or <keyboard><inputdata input/>) inside.
        let mut kb = n.attr("keyboard").map(str::to_owned);
        if kb.as_deref().is_none_or(|k| k.trim().is_empty()) {
            if let Some(k) = n.kid("keyboard") {
                kb = k.attr("input").map(str::to_owned).or_else(|| k.kids.iter().find_map(|d| d.attr("input").map(str::to_owned)));
            }
        }
        if let Some(k) = kb.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty()) {
            out.entry(name.to_owned()).or_insert(k);
        }
    }
    out
}

/// The game's default keyboard input for an action, read once per Data.p4k.
pub fn default_key(action: &str) -> Option<String> {
    let p4k = crate::gamedata::p4k_path()?;
    let mut d = DEFAULTS.lock().expect("defaults");
    if d.as_ref().is_none_or(|(p, _)| *p != p4k) {
        let map = (|| -> anyhow::Result<_> {
            let e = crate::p4k::find(&p4k, &["libs/config/defaultprofile.xml"])?.into_iter().next().flatten().ok_or_else(|| anyhow::anyhow!("no defaultProfile.xml"))?;
            Ok(defaults_from(&crate::scfiles::cryxml(&crate::p4k::read(&p4k, &e)?)?))
        })()
        .unwrap_or_else(|e| {
            tracing::warn!("game's default key bindings: {e}");
            Default::default()
        });
        tracing::info!(actions = map.len(), "game's default key bindings read");
        *d = Some((p4k, map));
    }
    d.as_ref().and_then(|(_, m)| m.get(action).cloned())
}

/// Codes to press for a game input, mouse buttons too, the modifiers first: "f6+lalt" pressed in
/// that order would be F6 on its own.
fn press_codes(input: &str) -> Option<Vec<i32>> {
    let parts: Vec<String> = input.trim().split('+').map(|t| t.trim().to_ascii_lowercase()).collect();
    let mut out = Vec::new();
    for t in &parts {
        out.push(match t.as_str() {
            "mouse1" => 0x01,
            "mouse2" => 0x02,
            "mouse3" => 0x04,
            k => *vk_codes(k)?.first()?,
        });
    }
    out.sort_by_key(|v| !(0xA0..=0xA5).contains(v));
    Some(out)
}

/// The keys for an action, or for one that does the same job: (that action, its input, codes).
fn keys_for(action: &str) -> Option<(String, String, Vec<i32>)> {
    std::iter::once(action).chain(crate::actions::or_else(action).iter().copied()).find_map(|a| {
        let input = keyboard(a, &default_key(a).unwrap_or_default());
        press_codes(&input).map(|v| (a.to_owned(), input, v))
    })
}

pub fn has_key(action: &str) -> bool {
    keys_for(action).is_some()
}

/// Presses an action's key in the game, for actions the game won't take over telemetry: your
/// binding, else the game's default. Brings the game's window to the front for it and puts the
/// one you had back, as Locate does. Err when it has no keyboard key or the game isn't open.
pub fn press_action(action: &str, hold_ms: u32) -> anyhow::Result<String> {
    let (action, input, vks) = keys_for(action).ok_or_else(|| anyhow::anyhow!("{action} has no keyboard key"))?;
    // The power split's max and min share the increase and decrease keys, held (F5 held: weapons
    // to max).
    let hold = if hold_ms > 0 {
        hold_ms
    } else if action.starts_with("v_engineering_assignment_") && (action.ends_with("_max") || action.ends_with("_min")) {
        900
    } else {
        0
    };
    send::combo(&vks, hold)?;
    Ok(input)
}

/// When the held key was last wanted; None: let go.
static HELD: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Holds an action's key until `let_go`, or until nobody has called `keep_holding` for 0.7 s, the
/// game is no longer the window in front, or 16 s have passed.
pub fn hold(action: &str) -> anyhow::Result<()> {
    let (_, input, vks) = keys_for(action).ok_or_else(|| anyhow::anyhow!("{action} has no keyboard key"))?;
    let mut h = HELD.lock().expect("held");
    if h.is_some() {
        return Ok(());
    }
    *h = Some(std::time::Instant::now());
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let r = send::hold_while(&vks, &mut || {
            started.elapsed().as_secs() < 16 && HELD.lock().expect("held").is_some_and(|t| t.elapsed().as_millis() < 700)
        });
        *HELD.lock().expect("held") = None;
        match r {
            Ok(()) => tracing::info!("held {input} for {:.1} s", started.elapsed().as_secs_f32()),
            Err(e) => tracing::warn!("holding {input}: {e:#}"),
        }
    });
    Ok(())
}
pub fn keep_holding() {
    if let Some(t) = HELD.lock().expect("held").as_mut() {
        *t = std::time::Instant::now();
    }
}
pub fn let_go() {
    *HELD.lock().expect("held") = None;
}

/// A one-pixel mouse move and back, for the game (only while it's the window in front, so
/// nothing else is touched). Ok(false) when the game isn't in front.
pub fn nudge_mouse() -> anyhow::Result<bool> {
    send::nudge()
}

#[cfg(windows)]
mod send {
    use std::time::Duration;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetForegroundWindow, SetForegroundWindow};

    fn key(vk: i32, up: bool) {
        if let Some((down, release)) = match vk {
            0x01 => Some((0x0002, 0x0004)),
            0x02 => Some((0x0008, 0x0010)),
            0x04 => Some((0x0020, 0x0040)),
            _ => None,
        } {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT_MOUSE, MOUSEINPUT};
            let mi = MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: if up { release } else { down }, time: 0, dwExtraInfo: 0 };
            let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
            unsafe {
                SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
            }
            std::thread::sleep(Duration::from_millis(30));
            return;
        }
        // Games read scan codes; these keys need the extended flag.
        let ext = matches!(vk, 0xA3 | 0xA5 | 0x21..=0x28 | 0x2D | 0x2E);
        let sc = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
        let flags = KEYEVENTF_SCANCODE | if up { KEYEVENTF_KEYUP } else { 0 } | if ext { KEYEVENTF_EXTENDEDKEY } else { 0 };
        let ki = KEYBDINPUT { wVk: 0, wScan: sc, dwFlags: flags, time: 0, dwExtraInfo: 0 };
        let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
        unsafe {
            SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
        }
        std::thread::sleep(Duration::from_millis(30));
    }

    pub fn nudge() -> anyhow::Result<bool> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT};
        let title: Vec<u16> = "Star Citizen".encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let game = FindWindowW(std::ptr::null(), title.as_ptr());
            if game.is_null() {
                anyhow::bail!("the game's window isn't open");
            }
            if GetForegroundWindow() != game {
                return Ok(false);
            }
            for dx in [1i32, -1] {
                let mi = MOUSEINPUT { dx, dy: 0, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 };
                let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
                SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        Ok(true)
    }

    pub fn hold_while(vks: &[i32], more: &mut dyn FnMut() -> bool) -> anyhow::Result<()> {
        let title: Vec<u16> = "Star Citizen".encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let game = FindWindowW(std::ptr::null(), title.as_ptr());
            if game.is_null() {
                anyhow::bail!("the game's window isn't open");
            }
            if GetForegroundWindow() != game {
                SetForegroundWindow(game);
                std::thread::sleep(Duration::from_millis(250));
            }
            if GetForegroundWindow() != game {
                anyhow::bail!("the game isn't the window in front");
            }
            for &v in vks {
                key(v, false);
            }
            while more() && GetForegroundWindow() == game {
                std::thread::sleep(Duration::from_millis(15));
            }
            for &v in vks.iter().rev() {
                key(v, true);
            }
        }
        Ok(())
    }

    pub fn combo(vks: &[i32], hold_ms: u32) -> anyhow::Result<()> {
        let title: Vec<u16> = "Star Citizen".encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let game = FindWindowW(std::ptr::null(), title.as_ptr());
            if game.is_null() {
                anyhow::bail!("the game's window isn't open");
            }
            let before = GetForegroundWindow();
            if before != game {
                SetForegroundWindow(game);
                std::thread::sleep(Duration::from_millis(250));
            }
            for &v in vks {
                key(v, false);
            }
            std::thread::sleep(Duration::from_millis(40.max(u64::from(hold_ms))));
            for &v in vks.iter().rev() {
                key(v, true);
            }
            if before != game && !before.is_null() {
                std::thread::sleep(Duration::from_millis(150));
                SetForegroundWindow(before);
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod send {
    pub fn nudge() -> anyhow::Result<bool> {
        anyhow::bail!("moving the mouse for the game works on Windows only")
    }
    pub fn hold_while(_vks: &[i32], _more: &mut dyn FnMut() -> bool) -> anyhow::Result<()> {
        anyhow::bail!("pressing the game's keys works on Windows only")
    }
    pub fn combo(_vks: &[i32], _hold_ms: u32) -> anyhow::Result<()> {
        anyhow::bail!("pressing the game's keys works on Windows only")
    }
}
