//! Your own theme (2.0): made in the app's Theme designer, kept in mytheme.json in StarScreen's
//! folder and sent to every panel, where it is "Your theme" in the theme lists (the last entry of
//! the firmware's table, so saved choices keep their place). Text has to stay readable: a theme
//! is saved only when it passes the same contrast check as the built-in themes.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

/// The firmware's VT_FRAME_*, VT_GAUGE_*, VT_FONT_*, VT_CHROME_* and VT_SHAPE_* values.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    // Colours as "#RRGGBB".
    pub bg: String,
    pub bg2: String,
    pub panel: String,
    pub panel2: String,
    pub line: String,
    pub text: String,
    pub dim: String,
    pub accent: String,
    pub on_accent: String,
    pub accent2: String,
    pub ok: String,
    pub caution: String,
    pub on_caution: String,
    pub warning: String,
    pub on_warning: String,
    pub lamp_off: String,
    pub lamp_off_text: String,
    pub frame: u8,
    pub gauge: u8,
    pub radius: u8,
    pub border: u8,
    pub font: u8,
    pub chrome: u8,
    pub shape: u8,
    pub upper: bool,
    pub scan: bool,
    pub segments: bool,
    pub light: bool,
    pub big: bool,
    pub shapes: bool,
    pub outline: bool,
    /// Changes on every save, so the panels take it in again.
    pub rev: i32,
}

impl Default for Theme {
    fn default() -> Self {
        let c = |s: &str| s.to_owned();
        Theme {
            name: c("My theme"),
            bg: c("#0A0F14"),
            bg2: c("#000000"),
            panel: c("#121A22"),
            panel2: c("#1C2733"),
            line: c("#3A5068"),
            text: c("#EEF2F6"),
            dim: c("#A8B8C8"),
            accent: c("#7CC4FF"),
            on_accent: c("#06121E"),
            accent2: c("#B8E0FF"),
            ok: c("#6FE3A0"),
            caution: c("#F2D04A"),
            on_caution: c("#1A1404"),
            warning: c("#FF6A6A"),
            on_warning: c("#1E0606"),
            lamp_off: c("#121A22"),
            lamp_off_text: c("#C8D4E0"),
            frame: 1,
            gauge: 0,
            radius: 6,
            border: 1,
            font: 0,
            chrome: 0,
            shape: 0,
            upper: true,
            scan: false,
            segments: false,
            light: false,
            big: false,
            shapes: true,
            outline: false,
            rev: 0,
        }
    }
}

/// The frames, type and shapes a theme of your own may use: none of a maker's own layouts.
pub const FRAMES: &[(u8, &str)] = &[
    (0, "Thin border"), (1, "Rounded"), (2, "Angled corners"), (3, "Corner brackets"), (5, "Thick bezel"),
    (6, "Striped headers"), (7, "Double frame"), (8, "Glass (no boxes)"),
];
pub const GAUGES: &[(u8, &str)] = &[(0, "Arcs"), (1, "Needles"), (2, "Bars")];
/// Every typeface is converted from an open (OFL) font; named by look, never by a maker.
pub const FONTS: &[(u8, &str)] = &[
    (0, "Plain sans"), (1, "Condensed italic"), (2, "Squared"), (3, "Condensed"), (4, "Wide"), (5, "Terminal mono"),
    (6, "Rounded techno"), (7, "Rounded geometric"), (8, "Forward italic"), (9, "Squared techy"), (10, "Tall condensed"),
    (11, "Light italic"), (12, "Wide rounded"), (13, "Narrow italic"), (14, "Blocky mono"),
];
pub const CHROMES: &[(u8, &str)] = &[(0, "Page rail and lamp strip"), (2, "Lamp tabs on top, toggles at the side")];
pub const SHAPES: &[(u8, &str)] = &[(0, "Square"), (1, "Slanted"), (2, "Pointed"), (5, "Pill")];

static THEME: Mutex<Option<Option<Theme>>> = Mutex::new(None);

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("mytheme.json")
}

/// The saved theme, if one was made.
pub fn current(data_dir: &Path) -> Option<Theme> {
    let mut g = THEME.lock().expect("my theme");
    if g.is_none() {
        *g = Some(std::fs::read_to_string(file(data_dir)).ok().and_then(|t| serde_json::from_str(&t).ok()));
    }
    g.clone().flatten()
}

pub fn rgb(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    u32::from_str_radix(h, 16).ok()
}

fn channel(c: u32) -> f64 {
    let v = c as f64 / 255.0;
    if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn luminance(c: u32) -> f64 {
    0.2126 * channel((c >> 16) & 0xFF) + 0.7152 * channel((c >> 8) & 0xFF) + 0.0722 * channel(c & 0xFF)
}

/// WCAG contrast ratio, as the firmware's vmfd_contrast.
pub fn contrast(a: u32, b: u32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// What can't be read: the firmware's vmfd_theme_check, pair for pair (4.5:1 each), worded
/// for the designer. Empty: every text is readable.
pub fn problems(t: &Theme) -> Vec<String> {
    let mut out = Vec::new();
    let c = |s: &str| rgb(s);
    let pairs: &[(&str, &str, &str, &str, &str)] = &[
        ("Text", "the background", &t.text, &t.bg, "text"),
        ("Text", "boxes", &t.text, &t.panel, "text"),
        ("Text", "raised boxes", &t.text, &t.panel2, "text"),
        ("Dim text", "the background", &t.dim, &t.bg, "dim"),
        ("Dim text", "boxes", &t.dim, &t.panel, "dim"),
        ("Dim text", "raised boxes", &t.dim, &t.panel2, "dim"),
        ("The accent", "boxes", &t.accent, &t.panel, "accent"),
        ("The accent", "raised boxes", &t.accent, &t.panel2, "accent"),
        ("The second accent", "boxes", &t.accent2, &t.panel, "accent2"),
        ("Text on the accent", "the accent", &t.on_accent, &t.accent, "on_accent"),
        ("OK", "boxes", &t.ok, &t.panel, "ok"),
        ("Caution", "boxes", &t.caution, &t.panel, "caution"),
        ("Warning", "boxes", &t.warning, &t.panel, "warning"),
        ("Text on caution", "caution", &t.on_caution, &t.caution, "on_caution"),
        ("Text on warning", "warning", &t.on_warning, &t.warning, "on_warning"),
        ("Lamp text", "an unlit lamp", &t.lamp_off_text, &t.lamp_off, "lamp_off_text"),
    ];
    for (what, on, fg, bg, key) in pairs {
        match (c(fg), c(bg)) {
            (Some(f), Some(b)) => {
                let r = contrast(f, b);
                if r + 1e-9 < 4.5 {
                    out.push(format!("{key}|{what} on {on} is hard to read ({r:.1}:1, needs 4.5:1)"));
                }
            }
            _ => out.push(format!("{key}|{what}: not a colour")),
        }
    }
    if c(&t.line).is_none() || c(&t.bg2).is_none() {
        out.push("line|A colour isn't one".into());
    }
    out
}

fn flags(t: &Theme) -> u16 {
    let mut f = 0u16;
    for (on, bit) in [(t.upper, 0), (t.outline, 1), (t.big, 3), (t.scan, 4), (t.shapes, 5), (t.light, 6), (t.segments, 7)] {
        if on {
            f |= 1 << bit;
        }
    }
    f
}

/// Tidies a theme from the app and saves it, unless some text wouldn't be readable: then the
/// problems come back and nothing changes.
pub fn save(data_dir: &Path, mut t: Theme) -> anyhow::Result<Result<Theme, Vec<String>>> {
    let bad = problems(&t);
    if !bad.is_empty() {
        return Ok(Err(bad));
    }
    t.name = crate::wire::truncate_utf8(t.name.trim(), 24).to_owned();
    if t.name.is_empty() {
        t.name = "My theme".into();
    }
    let pick = |v: u8, list: &[(u8, &str)], d: u8| if list.iter().any(|(k, _)| *k == v) { v } else { d };
    t.frame = pick(t.frame, FRAMES, 1);
    t.gauge = pick(t.gauge, GAUGES, 0);
    t.font = pick(t.font, FONTS, 0);
    t.chrome = pick(t.chrome, CHROMES, 0);
    t.shape = pick(t.shape, SHAPES, 0);
    t.radius = t.radius.min(24);
    t.border = t.border.clamp(1, 4);
    // From the clock, so a panel still holding an older theme takes this one after a restart.
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(1);
    t.rev = ((secs & 0x3FFF_FFFF) as i32).max(t.rev.wrapping_add(1)).max(1);
    std::fs::write(file(data_dir), serde_json::to_string_pretty(&t)?)?;
    *THEME.lock().expect("my theme") = Some(Some(t.clone()));
    Ok(Ok(t))
}

pub fn delete(data_dir: &Path) {
    let _ = std::fs::remove_file(file(data_dir));
    *THEME.lock().expect("my theme") = Some(None);
}

fn hex(s: &str) -> String {
    format!("{:06X}", rgb(s).unwrap_or(0))
}

/// The four fields the panels read.
pub fn wire(t: &Theme) -> (String, String, String) {
    let c1 = [&t.bg, &t.panel, &t.panel2, &t.line, &t.text, &t.dim, &t.accent, &t.on_accent].map(|c| hex(c)).join(",");
    let c2 = [&t.accent2, &t.ok, &t.caution, &t.on_caution, &t.warning, &t.on_warning, &t.lamp_off, &t.lamp_off_text, &t.bg2].map(|c| hex(c)).join(",");
    let style = format!("{},{},{},{},{},{},{},{}", t.frame, t.gauge, t.radius, t.border, flags(t), t.font, t.chrome, t.shape);
    (c1, c2, style)
}

pub fn publish(data_dir: &Path, snap: &mut Snapshot) {
    // None (or deleted): revision 0 tells the panels to drop the one they hold.
    let Some(t) = current(data_dir) else {
        snap.put(id::UTHEME_REV, Value::I32(0));
        return;
    };
    let (c1, c2, style) = wire(&t);
    snap.put(id::UTHEME_NAME, Value::Str(t.name.clone()));
    snap.put(id::UTHEME_C1, Value::Str(c1));
    snap.put(id::UTHEME_C2, Value::Str(c2));
    snap.put(id::UTHEME_STYLE, Value::Str(style));
    snap.put(id::UTHEME_REV, Value::I32(t.rev));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_readable_and_fits_the_wire() {
        let t = Theme::default();
        assert!(problems(&t).is_empty(), "{:?}", problems(&t));
        let (c1, c2, style) = wire(&t);
        assert!(c1.len() <= 63 && c2.len() <= 63 && style.len() <= 63);
        assert_eq!(c2.split(',').count(), 9);
    }

    #[test]
    fn unreadable_text_is_refused() {
        let t = Theme { text: "#202830".into(), ..Theme::default() };
        let p = problems(&t);
        assert!(p.iter().any(|s| s.starts_with("text|")), "{p:?}");
    }

    #[test]
    fn contrast_matches_wcag() {
        assert!((contrast(0xFFFFFF, 0x000000) - 21.0).abs() < 1e-9);
        assert!((contrast(0x777777, 0xFFFFFF) - 4.48).abs() < 0.01);
    }
}
