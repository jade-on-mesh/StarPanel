//! More voice commands (2.0), on top of voice.rs's own: a catalog of ways to say things, in
//! assets/voice_catalog.txt, and every action in the game's own key bindings by the name the
//! game's options show for it (read from the installed game's files, kept on this PC).
//!
//! Catalog lines are `target | pattern ; pattern ; ...`. A pattern has choices in (a|b),
//! optional words in [x] and, in watches, a number as <n>: "(raise|retract) [the] gear above <n>
//! meters". Targets:
//!   v_some_action         press the game action
//!   hold:v_action:ms      hold it
//!   seq:v_a,v_b@1500,...  press several, each @ms after the one before (the first at once)
//!   page:FLT              show a page
//!   watch:name            arm an automatic command (watches.rs)
//!   unwatch:name|all      end one (or every one)
//!   watches               say what's being watched
//!   say:text              say something back

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::voice::Cmd;
use crate::watches::Watch;

const CATALOG: &str = include_str!("../assets/voice_catalog.txt");

/// Expands one pattern: (a|b) choices, [x] optional. At most `cap` results.
pub fn expand(p: &str, cap: usize) -> Vec<String> {
    fn alts(s: &str) -> Vec<String> {
        // Split on top-level '|'.
        let mut out = Vec::new();
        let (mut depth, mut start) = (0i32, 0usize);
        for (i, c) in s.char_indices() {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                '|' if depth == 0 => {
                    out.push(s[start..i].to_owned());
                    start = i + 1;
                }
                _ => {}
            }
        }
        out.push(s[start..].to_owned());
        out
    }
    fn go(s: &str, cap: usize) -> Vec<String> {
        // The first group, if any; its choices times the rest.
        let Some(open) = s.find(['(', '[']) else { return vec![s.to_owned()] };
        let close_ch = if s.as_bytes()[open] == b'(' { b')' } else { b']' };
        let mut depth = 0i32;
        let mut close = None;
        for (i, &c) in s.as_bytes().iter().enumerate().skip(open) {
            if c == b'(' || c == b'[' {
                depth += 1;
            } else if c == b')' || c == b']' {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
        }
        let Some(close) = close else { return vec![s.to_owned()] };
        let _ = close_ch;
        let inner = &s[open + 1..close];
        let mut choices: Vec<String> = alts(inner).iter().flat_map(|a| go(a, cap)).collect();
        if s.as_bytes()[open] == b'[' {
            choices.push(String::new());
        }
        let rest = go(&s[close + 1..], cap);
        let mut out = Vec::new();
        'o: for c in &choices {
            for r in &rest {
                out.push(format!("{}{c}{r}", &s[..open]));
                if out.len() >= cap {
                    break 'o;
                }
            }
        }
        out
    }
    go(p, cap).into_iter().map(|x| x.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|x| !x.is_empty()).collect()
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

pub fn watch_by_name(n: &str) -> Option<Watch> {
    use Watch::*;
    Some(match n {
        "gear_up_above" => GearUpAbove,
        "gear_on_approach" => GearOnApproach,
        "vtol_below" => VtolBelow,
        "lights_after_dark" => LightsAfterDark,
        "shields_if_hit" => ShieldsIfHit,
        "countermeasures_on_lock" => CountermeasuresOnLock,
        "weapons_hot_outside" => WeaponsHotOutside,
        "weapons_cold_inside" => WeaponsColdInside,
        "doors_on_takeoff" => DoorsOnTakeoff,
        "lock_on_leaving" => LockOnLeaving,
        "flight_ready_on_seat" => FlightReadyOnSeat,
        "power_down_after_landing" => PowerDownAfterLanding,
        "jump_when_spooled" => JumpWhenSpooled,
        "radio_off_in_combat" => RadioOffInCombat,
        "record_fights" => RecordFights,
        "wake_on_arrival" => WakeOnArrival,
        "fuel_warning" => FuelWarning,
        "target_within" => TargetWithin,
        "contract_reminder" => ContractReminder,
        "oxygen_warning" => OxygenWarning,
        _ => return None,
    })
}

/// A catalog target as a command (None: not one we know).
fn target(t: &str) -> Option<Cmd> {
    let t = t.trim();
    if let Some(r) = t.strip_prefix("page:") {
        return Some(Cmd::Page(leak(r.to_owned())));
    }
    if let Some(r) = t.strip_prefix("hold:") {
        let (a, ms) = r.split_once(':')?;
        return Some(Cmd::Hold { action: leak(a.to_owned()), ms: ms.parse().ok()? });
    }
    if let Some(r) = t.strip_prefix("seq:") {
        let steps: Option<Vec<(&'static str, u16, u16)>> = r
            .split(',')
            .map(|s| {
                // "action[/hold][@ms]" or "action[@ms][/hold]".
                let (mut a, mut at, mut hold) = (s, "0", "0");
                if let Some((x, y)) = a.split_once('@') {
                    a = x;
                    at = y;
                    if let Some((m, h)) = y.split_once('/') {
                        at = m;
                        hold = h;
                    }
                }
                if let Some((x, h)) = a.split_once('/') {
                    a = x;
                    hold = h;
                }
                Some((leak(a.trim().to_owned()), at.trim().parse().ok()?, hold.trim().parse().ok()?))
            })
            .collect();
        return Some(Cmd::Seq(Box::leak(steps?.into_boxed_slice())));
    }
    if let Some(r) = t.strip_prefix("watch:") {
        return Some(Cmd::Watch(watch_by_name(r)?, 0));
    }
    if let Some(r) = t.strip_prefix("unwatch:") {
        return Some(Cmd::Unwatch(if r == "all" { None } else { Some(watch_by_name(r)?) }));
    }
    if t == "watches" {
        return Some(Cmd::ListWatches);
    }
    if t == "jump" {
        return Some(Cmd::Jump);
    }
    if t == "takeoff" {
        return Some(Cmd::Takeoff);
    }
    if t == "songask" {
        return Some(Cmd::SongAsk);
    }
    if let Some(r) = t.strip_prefix("say:") {
        return Some(Cmd::Say(leak(r.trim().to_owned())));
    }
    if t.starts_with("v_") || t.starts_with("pc_") || t.starts_with("foip_") || t.starts_with("mobiglas_") {
        return Some(Cmd::Action { action: leak(t.to_owned()), field: 0, want: None });
    }
    None
}

/// The catalog, expanded: phrases without a number, and number patterns (prefix, suffix, watch).
pub struct Catalog {
    /// Every way to say each command (for what's said to the companion or typed).
    pub phrases: Vec<(&'static str, Cmd)>,
    /// The shortest few of each pattern: what the recognisers listen for (a grammar of every
    /// combination would be too big for them to hear well).
    pub grammar: Vec<(&'static str, Cmd)>,
    pub numbered: Vec<(String, String, Watch)>,
    pub numbered_grammar: Vec<(String, String, Watch)>,
}

/// Ways of saying each catalog pattern the recognisers listen for.
const GRAMMAR_PER_PATTERN: usize = 12;
const GRAMMAR_PER_NUMBERED: usize = 4;

pub fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| parse_catalog(CATALOG))
}

pub fn parse_catalog(text: &str) -> Catalog {
    let mut phrases = Vec::new();
    let mut grammar = Vec::new();
    let mut numbered = Vec::new();
    let mut numbered_grammar = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((t, pats)) = line.split_once('|') else { continue };
        let Some(cmd) = target(t) else {
            tracing::warn!("voice catalog: unknown target {t}");
            continue;
        };
        for pat in pats.split(';') {
            let mut all = expand(&pat.trim().to_lowercase(), 400);
            // Shortest first: the plainest ways of saying it are the ones the recognisers get.
            // (Stable: within the same length, the order the choices are written in, first = usual.)
            all.sort_by_key(|p| p.split_whitespace().count());
            let (mut g, mut gn) = (0, 0);
            for p in all {
                if let Some((pre, post)) = p.split_once("<n>") {
                    if let Cmd::Watch(w, _) = cmd {
                        let e = (pre.trim().to_owned(), post.trim().to_owned(), w);
                        let written = matches!(e.1.as_str(), "m" | "km" | "k" | "%") || e.1.split_whitespace().next().is_some_and(|u| u == "meter" || u == "kilometer" || u == "click");
                        if gn < GRAMMAR_PER_NUMBERED && !written {
                            numbered_grammar.push(e.clone());
                            gn += 1;
                        }
                        numbered.push(e);
                    }
                    continue;
                }
                if seen.insert(p.clone()) {
                    let p = leak(p);
                    // "Gear out" is down, not whatever it isn't now.
                    let cmd = match &cmd {
                        Cmd::Action { action, want: None, .. } => Cmd::Action { action, field: 0, want: crate::actions::direction(action, p) },
                        c => c.clone(),
                    };
                    if g < GRAMMAR_PER_PATTERN {
                        grammar.push((p, cmd.clone()));
                        g += 1;
                    }
                    phrases.push((p, cmd.clone()));
                }
            }
        }
    }
    Catalog { phrases, grammar, numbered, numbered_grammar }
}

// ---- Spoken numbers ---------------------------------------------------------------------------

/// "fifty", "two hundred", "fifteen hundred", "one thousand five hundred", "2", "2.5" (km).
pub fn spoken_number(s: &str) -> Option<f32> {
    let s = s.trim().replace('-', " ");
    if let Ok(v) = s.replace(',', "").parse::<f32>() {
        return Some(v);
    }
    let unit = |w: &str| -> Option<u32> {
        Some(match w {
            "zero" => 0, "a" | "one" => 1, "two" => 2, "three" => 3, "four" => 4, "five" => 5, "six" => 6, "seven" => 7, "eight" => 8, "nine" => 9,
            "ten" => 10, "eleven" => 11, "twelve" => 12, "thirteen" => 13, "fourteen" => 14, "fifteen" => 15, "sixteen" => 16, "seventeen" => 17,
            "eighteen" => 18, "nineteen" => 19, "twenty" => 20, "thirty" => 30, "forty" => 40, "fifty" => 50, "sixty" => 60, "seventy" => 70,
            "eighty" => 80, "ninety" => 90, "half" => 0,
            _ => return None,
        })
    };
    let (mut total, mut cur, mut any) = (0u32, 0u32, false);
    for w in s.split_whitespace() {
        match w {
            "and" => continue,
            "hundred" => {
                cur = cur.max(1) * 100;
            }
            "thousand" => {
                total += cur.max(1) * 1000;
                cur = 0;
            }
            _ => {
                let v = unit(w).or_else(|| w.parse().ok())?;
                cur += v;
            }
        }
        any = true;
    }
    any.then_some((total + cur) as f32)
}

/// A sentence that is a numbered watch ("gear up above two hundred meters"), with the number in
/// the watch's own unit (metres, seconds, minutes, percent).
pub fn numbered(text: &str) -> Option<Cmd> {
    for (pre, post, w) in &catalog().numbered {
        let Some(rest) = text.strip_prefix(pre.as_str()) else { continue };
        let Some(mid) = rest.strip_suffix(post.as_str()) else { continue };
        if !pre.is_empty() && !rest.starts_with(' ') && !rest.is_empty() {
            continue;
        }
        let Some(mut n) = spoken_number(mid) else { continue };
        // Kilometres to metres for ranges and heights said in km.
        if post.starts_with("kilometer") || post.starts_with("km") || post.starts_with("k ") || post == "k" || post.starts_with("click") {
            n *= 1000.0;
        }
        if n <= 0.0 || n > 1_000_000.0 {
            continue;
        }
        return Some(Cmd::Watch(*w, n.round() as u32));
    }
    None
}

/// A number as said: 2 "two", 25 "twenty five", 200 "two hundred", 1500 "fifteen hundred".
pub fn number_words(n: u32) -> String {
    const ONES: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    fn under100(n: u32) -> String {
        if n < 20 {
            ONES[n as usize].to_owned()
        } else if n % 10 == 0 {
            TENS[(n / 10) as usize].to_owned()
        } else {
            format!("{} {}", TENS[(n / 10) as usize], ONES[(n % 10) as usize])
        }
    }
    match n {
        0..=99 => under100(n),
        100..=999 => {
            let h = format!("{} hundred", ONES[(n / 100) as usize]);
            if n % 100 == 0 { h } else { format!("{h} {}", under100(n % 100)) }
        }
        1000..=9999 if n % 1000 == 0 => format!("{} thousand", ONES[(n / 1000) as usize]),
        1100..=1999 if n % 100 == 0 => format!("{} hundred", under100(n / 100)),
        _ => n.to_string(),
    }
}

/// The numbers a watch is said with (in the grammar: the recognisers hear only listed phrases).
fn numbers_for(w: Watch, km: bool) -> &'static [u32] {
    use Watch::*;
    match (w, km) {
        (TargetWithin, true) => &[1, 2, 3, 5, 10],
        (TargetWithin, false) => &[200, 500, 1000, 1500, 2000],
        (_, true) => &[1, 2],
        (GearUpAbove | GearOnApproach | VtolBelow, false) => &[50, 100, 200, 300, 500, 1000],
        (FuelWarning, _) => &[10, 15, 20, 25, 30],
        (ContractReminder, _) => &[2, 5, 10, 15],
        (PowerDownAfterLanding, _) => &[5, 10, 30],
        _ => &[],
    }
}

/// The numbered watches written out with each usual number, for the recognisers' grammar.
pub fn numbered_phrases() -> &'static [(&'static str, Cmd)] {
    static P: OnceLock<Vec<(&'static str, Cmd)>> = OnceLock::new();
    P.get_or_init(|| {
        let mut v = Vec::new();
        let mut seen = HashSet::new();
        for (pre, post, w) in &catalog().numbered_grammar {
            let km = post.starts_with("kilometer") || post.starts_with("km") || post == "k" || post.starts_with("click");
            if post == "m" || post == "km" || post == "k" || post == "%" {
                continue; // written forms, not said ones
            }
            for &n in numbers_for(*w, km) {
                let words = number_words(n);
                let post2 = if n == 1 { post.trim_end_matches('s').to_owned() } else { post.clone() };
                let p = format!("{pre} {words} {post2}").split_whitespace().collect::<Vec<_>>().join(" ");
                if seen.insert(p.clone()) {
                    v.push((leak(p), Cmd::Watch(*w, if km { n * 1000 } else { n })));
                }
            }
        }
        v
    })
}

// ---- The game's own actions -------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GameAction {
    pub name: String,
    pub label: String,
    pub map: String,
}

#[derive(Default, Serialize, Deserialize)]
struct ActionsFile {
    key: String,
    actions: Vec<GameAction>,
}

static GAME: Mutex<Option<Vec<(&'static str, Cmd)>>> = Mutex::new(None);

fn actions_file(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("gamedata").join("voice_actions.json")
}

/// Action maps whose actions can be said: flying, on foot, vehicles, mining, salvage, turrets...
fn sayable_map(m: &str) -> bool {
    let m = m.to_lowercase();
    !(m.contains("debug") || m.contains("spectator") || m.contains("camera_free") || m.contains("zero_gravity_traversal") || m.contains("ui_textfield") || m.contains("server_renderer") || m.contains("flycam") || m.contains("character_customizer") || m.contains("ui_notification") || m.contains("prone") && m.contains("debug"))
}

/// Axis, mouse and analogue actions can't be pressed by a voice.
fn sayable_action(n: &str) -> bool {
    let n = n.to_lowercase();
    !(n.ends_with("_rel") || n.ends_with("_abs") || n.contains("_axis") || n.contains("mouse") || n.ends_with("_rot") || n.contains("_analog") || n.contains("look_") && n.contains("_rate") || n.starts_with("ui_") || n.contains("debug"))
}

/// The ways to say a game action's label: "Landing System (Toggle)" -> "landing system",
/// "toggle landing system".
pub fn label_phrases(label: &str) -> Vec<String> {
    let l = label.to_lowercase();
    let l: String = l.chars().map(|c| if c.is_alphanumeric() || c == '\'' || c == ' ' || c == '(' || c == ')' || c == '-' || c == '/' { c } else { ' ' }).collect();
    let mut base = l.clone();
    let mut toggle = false;
    for tag in ["(toggle)", "(hold)", "(tap)", "(short press)", "(long press)", "(double tap)", "(press)"] {
        if base.contains(tag) {
            toggle |= tag == "(toggle)";
            base = base.replace(tag, " ");
        }
    }
    let base: String = base.chars().filter(|c| *c != '(' && *c != ')').collect::<String>().replace(['-', '/'], " ");
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ");
    if base.is_empty() || base.split_whitespace().count() > 7 {
        return Vec::new();
    }
    let mut out = vec![base.clone()];
    if let Some(r) = base.strip_prefix("toggle ") {
        out.push(r.to_owned());
    } else if toggle {
        out.push(format!("toggle {base}"));
    }
    out
}

/// Reads every action and its label from the game's files (once per game build) and keeps them
/// in StarScreen's folder; then they can be said.
pub fn load_game_actions(data_dir: &Path, p4k: &Path, key: &str) {
    let file = actions_file(data_dir);
    let cached: Option<ActionsFile> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok());
    let actions = match cached.filter(|c| c.key == key) {
        Some(c) => c.actions,
        None => match read_actions(p4k) {
            Ok(a) => {
                let _ = std::fs::create_dir_all(file.parent().unwrap_or(data_dir));
                let _ = std::fs::write(&file, serde_json::to_string(&ActionsFile { key: key.to_owned(), actions: a.clone() }).unwrap_or_default());
                a
            }
            Err(e) => {
                tracing::warn!("voice: the game's actions couldn't be read: {e:#}");
                return;
            }
        },
    };
    set_game_actions(&actions);
    tracing::info!(actions = actions.len(), phrases = GAME.lock().expect("voice actions").as_ref().map_or(0, Vec::len), "voice: the game's actions can be said");
}

pub fn set_game_actions(actions: &[GameAction]) {
    let mut v: Vec<(&'static str, Cmd)> = Vec::new();
    let mut seen = HashSet::new();
    // Labels several actions share ("Increase", "Next") would be ambiguous: left out.
    let mut count = std::collections::HashMap::<String, usize>::new();
    for a in actions {
        for p in label_phrases(&a.label) {
            *count.entry(p).or_default() += 1;
        }
    }
    for a in actions.iter().filter(|a| sayable_map(&a.map) && sayable_action(&a.name)) {
        for p in label_phrases(&a.label) {
            if p.split_whitespace().count() < 2 || count.get(&p).copied().unwrap_or(0) > 1 || !seen.insert(p.clone()) {
                continue;
            }
            v.push((leak(p), Cmd::Action { action: leak(a.name.clone()), field: 0, want: None }));
        }
    }
    *GAME.lock().expect("voice actions") = Some(v);
}

pub fn game_phrases_len() -> usize {
    GAME.lock().expect("voice actions").as_ref().map_or(0, Vec::len)
}

pub fn game_phrases() -> Vec<(&'static str, Cmd)> {
    GAME.lock().expect("voice actions").clone().unwrap_or_default()
}

fn read_actions(p4k: &Path) -> anyhow::Result<Vec<GameAction>> {
    let found = crate::p4k::find(p4k, &["libs/config/defaultprofile.xml", "data/localization/english/global.ini"])?;
    let xml_e = found[0].clone().ok_or_else(|| anyhow::anyhow!("no defaultProfile.xml"))?;
    let ini_e = found[1].clone().ok_or_else(|| anyhow::anyhow!("no global.ini"))?;
    let root = crate::scfiles::cryxml(&crate::p4k::read(p4k, &xml_e)?)?;
    let ini = crate::gamedata::parse_ini(&String::from_utf8_lossy(&crate::p4k::read(p4k, &ini_e)?));
    Ok(actions_from(&root, &ini))
}

pub fn actions_from(root: &crate::scfiles::XNode, ini: &std::collections::HashMap<String, String>) -> Vec<GameAction> {
    let mut out = Vec::new();
    let text = |k: &str| -> Option<String> {
        let k = k.trim().trim_start_matches('@').to_lowercase();
        ini.get(&k).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
    };
    fn maps<'a>(n: &'a crate::scfiles::XNode, out: &mut Vec<&'a crate::scfiles::XNode>) {
        if n.tag.eq_ignore_ascii_case("actionmap") {
            out.push(n);
        }
        for k in &n.kids {
            maps(k, out);
        }
    }
    let mut ms = Vec::new();
    maps(root, &mut ms);
    for m in ms {
        let map = m.attr("name").unwrap_or("").to_owned();
        for a in m.kids.iter().filter(|k| k.tag.eq_ignore_ascii_case("action")) {
            let Some(name) = a.attr("name") else { continue };
            let Some(label) = a.attr("UILabel").or_else(|| a.attr("uiLabel")).and_then(text) else { continue };
            out.push(GameAction { name: name.to_owned(), label, map: map.clone() });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_expand() {
        let mut v = expand("(raise|retract) [the] gear", 50);
        v.sort();
        assert_eq!(v, vec!["raise gear", "raise the gear", "retract gear", "retract the gear"]);
        assert_eq!(expand("a ((b|c) d|e)", 10), vec!["a b d", "a c d", "a e"]);
    }

    #[test]
    fn the_catalog_parses_and_every_target_is_known() {
        let c = parse_catalog(CATALOG);
        assert!(c.phrases.len() > 2000, "{} phrases", c.phrases.len());
        for line in CATALOG.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (t, _) = line.split_once('|').unwrap_or_else(|| panic!("no | in: {line}"));
            assert!(target(t).is_some(), "unknown target: {t}");
        }
    }

    #[test]
    fn numbers_said_and_written() {
        assert_eq!(spoken_number("fifty"), Some(50.0));
        assert_eq!(spoken_number("two hundred"), Some(200.0));
        assert_eq!(spoken_number("fifteen hundred"), Some(1500.0));
        assert_eq!(spoken_number("one thousand five hundred"), Some(1500.0));
        assert_eq!(spoken_number("twenty five"), Some(25.0));
        assert_eq!(spoken_number("400"), Some(400.0));
        assert_eq!(spoken_number("banana"), None);
    }

    #[test]
    fn numbered_watches() {
        assert_eq!(numbered("gear up above two hundred meters"), Some(Cmd::Watch(Watch::GearUpAbove, 200)));
        assert_eq!(numbered("tell me when the target is inside two kilometers"), Some(Cmd::Watch(Watch::TargetWithin, 2000)));
        assert_eq!(numbered("warn me at fifteen percent fuel"), Some(Cmd::Watch(Watch::FuelWarning, 15)));
        assert_eq!(numbered("remind me ten minutes before the contract ends"), Some(Cmd::Watch(Watch::ContractReminder, 10)));
    }

    #[test]
    fn radio_requests() {
        use crate::voice::{command_by_text, Cmd};
        let song = |t: &str| match command_by_text(t, "computer").map(|c| c.1) {
            Some(Cmd::RadioRequest(s)) => Some(s.to_owned()),
            _ => None,
        };
        assert_eq!(song("Tell The People's Radio to play Extra Terra").as_deref(), Some("extra terra"));
        assert_eq!(song("computer, play neural link on the radio").as_deref(), Some("neural link"));
        assert_eq!(song("ask the radio to play some daft punk please").as_deref(), Some("daft punk"));
        assert_eq!(song("radio on"), None);
        assert_eq!(song("play some music"), None);
    }

    #[test]
    fn compound_sentences() {
        let c = crate::voice::commands_by_text("take off and raise the gear at 100 meters", "computer");
        assert_eq!(c.len(), 2, "{c:?}");
        assert_eq!(c[0].1, Cmd::Takeoff);
        assert_eq!(c[1].1, Cmd::Watch(Watch::GearUpAbove, 100));
        // A sentence that only mentions a command isn't one.
        assert!(crate::voice::commands_by_text("i love the gear down sound and the lights", "computer").is_empty());
    }

    #[test]
    fn numbered_watches_in_the_grammar() {
        assert_eq!(number_words(1500), "fifteen hundred");
        assert_eq!(number_words(25), "twenty five");
        assert_eq!(number_words(200), "two hundred");
        assert_eq!(number_words(2000), "two thousand");
        let p = numbered_phrases();
        assert!(p.iter().any(|(s, c)| *s == "gear up above two hundred meters" && *c == Cmd::Watch(Watch::GearUpAbove, 200)));
        assert!(p.iter().any(|(s, c)| *s == "tell me when the target is inside two kilometers" && *c == Cmd::Watch(Watch::TargetWithin, 2000)));
        assert!(p.iter().all(|(s, _)| !s.contains('<')));
    }

    #[test]
    fn labels_to_phrases() {
        assert_eq!(label_phrases("Landing System (Toggle)"), vec!["landing system", "toggle landing system"]);
        assert_eq!(label_phrases("Toggle Lights"), vec!["toggle lights", "lights"]);
        assert!(label_phrases("A very long label that nobody would ever say aloud in a cockpit").is_empty());
    }
}

#[cfg(test)]
mod count {
    #[test]
    #[ignore]
    fn print_actions() {
        // Development: the game's actions with a word in their name. P4K=path WORD=emote
        let w = std::env::var("WORD").unwrap();
        for a in super::read_actions(std::path::Path::new(&std::env::var("P4K").unwrap())).unwrap().iter().filter(|a| a.name.contains(&w) || a.map.contains(&w)) {
            println!("{}|{}|{}|{:?}", a.map, a.name, a.label, crate::keybinds::default_key(&a.name));
        }
    }

    #[test]
    #[ignore]
    fn print_counts() {
        let c = super::catalog();
        let cmds: std::collections::HashSet<String> = c.phrases.iter().map(|(_, c)| format!("{c:?}")).collect();
        println!("catalog phrases {} for {} commands; grammar {}; numbered grammar {}; all phrases {}; recognisers hear {}", c.phrases.len(), cmds.len(), c.grammar.len(), super::numbered_phrases().len(), crate::voice::phrases().len(), crate::voice::grammar_phrases().len());
    }
}
