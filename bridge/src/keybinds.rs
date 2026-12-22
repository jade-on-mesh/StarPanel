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
    }
}
