//! Your own page (2.0): made in the app's page designer from any of the telemetry fields, kept
//! in mypage.json in StarScreen's folder, and sent to every panel as up to 16 widgets on a grid.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::fields_gen::{id, FIELDS};
use crate::snapshot::Snapshot;
use crate::wire::Value;

pub const MAX_WIDGETS: usize = 16;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Widget {
    /// "readout", "dial", "bar", "chip" or "button".
    pub kind: String,
    /// The field's name, as fields.def has it ("qt_fuel"); empty for a button with no light.
    pub field: String,
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
    pub lo: f32,
    pub hi: f32,
    /// Warning colour at or above this (none when absent).
    pub warn: Option<f32>,
    pub label: String,
    /// For a button: the game action it presses ("v_toggle_landing_system").
    pub action: String,
    /// Show a 0..1 value as a percentage.
    pub pct: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Page {
    /// Shown on the panels (CUSTOM in their page list) only when turned on in the app.
    pub enabled: bool,
    pub name: String,
    pub cols: u8,
    pub rows: u8,
    pub widgets: Vec<Widget>,
    /// Changes on every save, so the panels build it again.
    pub rev: i32,
}

impl Default for Page {
    fn default() -> Self {
        Page { enabled: false, name: String::new(), cols: 3, rows: 3, widgets: Vec::new(), rev: 0 }
    }
}

static PAGE: Mutex<Option<Page>> = Mutex::new(None);

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("mypage.json")
}

pub fn load(data_dir: &Path) -> Page {
    let p: Page = std::fs::read_to_string(file(data_dir)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    *PAGE.lock().expect("my page") = Some(p.clone());
    p
}

pub fn current(data_dir: &Path) -> Page {
    if let Some(p) = PAGE.lock().expect("my page").clone() {
        return p;
    }
    load(data_dir)
}

/// Tidies a page from the app (sizes in range, widgets on the grid, known fields only) and
/// saves it with a new revision.
pub fn save(data_dir: &Path, mut p: Page) -> anyhow::Result<Page> {
    p.name = crate::wire::truncate_utf8(p.name.trim(), 40).to_owned();
    p.cols = p.cols.clamp(1, 6);
    p.rows = p.rows.clamp(1, 6);
    let (cols, rows) = (p.cols, p.rows);
    p.widgets.retain(|w| matches!(w.kind.as_str(), "readout" | "dial" | "bar" | "chip" | "button"));
    for w in &mut p.widgets {
        w.x = w.x.min(cols - 1);
        w.y = w.y.min(rows - 1);
        w.w = w.w.clamp(1, cols - w.x);
        w.h = w.h.clamp(1, rows - w.y);
        // Commas separate the parts on the wire.
        w.label = crate::wire::truncate_utf8(&w.label.replace(',', " "), 20).to_owned();
        w.action = w.action.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(38).collect();
        if !(w.hi > w.lo) {
            w.hi = w.lo + 1.0;
        }
    }
    p.widgets.retain(|w| if w.kind == "button" { !w.action.is_empty() } else { field_id(&w.field).is_some() });
    p.widgets.truncate(MAX_WIDGETS);
    p.rev = p.rev.wrapping_add(1).max(1);
    std::fs::write(file(data_dir), serde_json::to_string_pretty(&p)?)?;
    *PAGE.lock().expect("my page") = Some(p.clone());
    Ok(p)
}

pub fn field_id(name: &str) -> Option<u16> {
    FIELDS.iter().find(|(_, n, _)| *n == name).map(|(i, _, _)| *i)
}

fn num(v: f32) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".into() } else { s.to_owned() }
}

/// One widget as the panels read it: "kind,field,x,y,w,h,lo,hi,warn,label,action,fmt".
pub fn wire_widget(w: &Widget) -> Option<String> {
    let k = match w.kind.as_str() {
        "readout" => 'R',
        "dial" => 'D',
        "bar" => 'B',
        "chip" => 'C',
        "button" => 'K',
        _ => return None,
    };
    let f = field_id(&w.field).unwrap_or(0);
    let warn = w.warn.map(num).unwrap_or_default();
    let mut s = format!("{k},{f:04X},{},{},{},{},{},{},{warn},{},{},{}", w.x, w.y, w.w, w.h, num(w.lo), num(w.hi), w.label, w.action, if w.pct { "%" } else { "" });
    // The panels take 63 bytes a field: the label gives way first.
    while s.len() > 63 && !w.label.is_empty() {
        let keep = w.label.chars().count().saturating_sub(s.len() - 63);
        let label: String = w.label.chars().take(keep).collect();
        s = format!("{k},{f:04X},{},{},{},{},{},{},{warn},{label},{},{}", w.x, w.y, w.w, w.h, num(w.lo), num(w.hi), w.action, if w.pct { "%" } else { "" });
        if keep == 0 {
            break;
        }
    }
    Some(s)
}

pub fn publish(data_dir: &Path, snap: &mut Snapshot) {
    let p = current(data_dir);
    if !p.enabled || p.name.is_empty() {
        snap.put(id::CPAGE_NAME, Value::Absent);
        return;
    }
    snap.put(id::CPAGE_NAME, Value::Str(p.name.clone()));
    snap.put(id::CPAGE_GRID, Value::U8((p.cols & 15) | ((p.rows & 15) << 4)));
    snap.put(id::CPAGE_REV, Value::I32(p.rev));
    for k in 0..MAX_WIDGETS {
        let v = p.widgets.get(k).and_then(wire_widget).map_or(Value::Absent, Value::Str);
        snap.put(id::CPAGE_W0 + k as u16, v);
    }
}

/// Every field a widget can show, for the app's designer: (name, type, what it is).
pub fn field_list() -> Vec<(String, String, String)> {
    let docs = include_str!("../../protocol/fields.def");
    let mut out = Vec::new();
    for line in docs.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let mut it = t.split_whitespace();
        let (Some(_), Some(name), Some(ty)) = (it.next(), it.next(), it.next()) else { continue };
        if name.starts_with("cpage_") || ty == "f32x4" {
            continue;
        }
        let doc: String = it.collect::<Vec<_>>().join(" ");
        out.push((name.to_owned(), ty.to_owned(), doc));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_on_the_wire() {
        let w = Widget { kind: "dial".into(), field: "qt_fuel".into(), x: 0, y: 0, w: 1, h: 1, lo: 0.0, hi: 1.0, warn: None, label: "QT fuel".into(), action: String::new(), pct: true };
        assert_eq!(wire_widget(&w).unwrap(), "D,0202,0,0,1,1,0,1,,QT fuel,,%");
        let b = Widget { kind: "button".into(), field: String::new(), x: 1, y: 2, w: 1, h: 1, lo: 0.0, hi: 1.0, warn: None, label: "GEAR".into(), action: "v_toggle_landing_system".into(), pct: false };
        assert_eq!(wire_widget(&b).unwrap(), "K,0000,1,2,1,1,0,1,,GEAR,v_toggle_landing_system,");
        let long = Widget { label: "A very long label that will not fit at all".into(), ..b.clone() };
        assert!(wire_widget(&long).unwrap().len() <= 63);
    }

    #[test]
    fn saving_tidies() {
        let dd = std::env::temp_dir().join(format!("mypage{}", std::process::id()));
        std::fs::create_dir_all(&dd).unwrap();
        let p = Page {
            enabled: true,
            name: "Deck".into(),
            cols: 9,
            rows: 0,
            widgets: vec![
                Widget { kind: "readout".into(), field: "speed".into(), x: 7, y: 3, w: 4, h: 1, label: "a,b".into(), ..Default::default() },
                Widget { kind: "readout".into(), field: "no_such_field".into(), ..Default::default() },
            ],
            rev: 0,
        };
        let s = save(&dd, p).unwrap();
        assert_eq!((s.cols, s.rows), (6, 1));
        assert_eq!(s.widgets.len(), 1);
        assert_eq!((s.widgets[0].x, s.widgets[0].y, s.widgets[0].w), (5, 0, 1));
        assert_eq!(s.widgets[0].label, "a b");
        assert_eq!(s.rev, 1);
        // Off, nothing goes to the panels.
        let mut snap = Snapshot::empty();
        save(&dd, Page { enabled: false, ..s.clone() }).unwrap();
        publish(&dd, &mut snap);
        assert!(matches!(snap.get(id::CPAGE_NAME), Value::Absent));
        save(&dd, Page { enabled: true, ..s.clone() }).unwrap();
        publish(&dd, &mut snap);
        assert!(matches!(snap.get(id::CPAGE_NAME), Value::Str(n) if n == "Deck"));
        assert!(field_list().iter().any(|(n, _, _)| n == "qt_fuel"));
    }
}
