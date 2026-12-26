//! Maps of the insides of places: contested zones, the Executive Hangar, Pyro's and Nyx's stations,
//! the ASD facilities, Levski. Nothing is drawn by hand: the game's own files say what's where.
//!
//! - A place's rooms are containers inside containers (see station.rs), each with its walls and
//!   floors. A slice through them 1.2 m above a deck is that deck's floor plan.
//! - The game's own interior map has names for rooms (EntityComponentInteriorMapLabel) and lifts
//!   (SCTransitDestination), which are used as they are.
//! - The things that matter on the way (card readers, card printers, fuses, relays, reward
//!   terminals) are entities, known by their class: Door_ChipReader_Level_2 is a door that wants a
//!   level 2 card.
//!
//! Which places have a map is found by looking for the game's own map sections, so new ones come
//! by themselves. A map is worked out once (seconds) and kept with the other game models.

use crate::scfiles::{cryxml, V3};
use crate::station::{at, brushes, children, chunks, is_clutter, mul, norm, numbers, stem, Files, Models, ID, M34};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

const VERSION: u32 = 2;
/// The list's own: it also holds where each map is.
const INDEX: u32 = 2;
/// How far above a deck its walls are cut.
const CUT: f32 = 1.2;
/// Floors this near to each other (m) are one deck: ramps and sunken rooms belong to it.
const SAME_DECK: f32 = 2.6;
const MAX_PX: f32 = 1400.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Spot {
    /// "room", "lift", or what it is (see `kind_of`).
    pub kind: String,
    /// For cards and the doors that want them: 1 to 9 the level, VAULT and up a vault's own.
    #[serde(default)]
    pub level: u8,
    /// The game's own name, where it has one.
    #[serde(default)]
    pub name: String,
    pub pos: [f32; 3],
    pub deck: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Deck {
    pub z: f32,
    /// The picture's corner (least x, least y) and metres per pixel. Its rows run from the top (+y).
    pub x0: f32,
    pub y0: f32,
    pub mpp: f32,
    pub w: u32,
    pub h: u32,
    /// A grey PNG (a data address): 0 nothing, 90 floor, 255 wall.
    pub png: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Map {
    pub version: u32,
    pub key: String,
    pub decks: Vec<Deck>,
    pub spots: Vec<Spot>,
    /// The way on foot between two spots, by their places in the list.
    #[serde(default)]
    pub routes: Vec<Route>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Route {
    pub a: usize,
    pub b: usize,
    pub m: f32,
    pub path: Vec<[f32; 3]>,
    /// The doors on the way that want a card or a fuse (places in the list), in order.
    pub gates: Vec<usize>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    /// The container's name: the map's id.
    pub id: String,
    pub path: String,
    /// The place it's in, and which part of it.
    pub place: String,
    pub part: String,
    pub group: String,
    /// Where it is in its star system, each time it's there (see `poses`).
    #[serde(default)]
    pub at: Vec<M34>,
    /// The game's own box round it: least x, y, z, then most.
    #[serde(default)]
    pub bounds: [f64; 6],
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    key: String,
    maps: Vec<Entry>,
}

/// Ruin Station's vaults have a card and a door of their own: VAULT + 1, 2, 3.
pub(crate) const VAULT: u8 = 10;

/// What an entity of this class is on a map: its kind and level.
fn kind_of(class: &str) -> Option<(&'static str, u8)> {
    let c = class.to_lowercase();
    let level = || c.rsplit(|x: char| !x.is_ascii_digit()).find(|s| !s.is_empty()).and_then(|s| s.parse().ok()).unwrap_or(0);
    Some(match () {
        () if c.starts_with("door_chipreader_level") => ("carddoor", level()),
        () if c.starts_with("door_chipreader_vault") => ("carddoor", VAULT + level()),
        () if c.starts_with("gpi_itemspawner_printcooldown_keycard_vault") => ("card", VAULT + level()),
        () if c.starts_with("gpi_itemspawner_printcooldown_keycard") => ("card", level()),
        () if c.starts_with("gpi_itemspawner_printcooldown") => ("printer", 0),
        () if c.starts_with("gpi_itemspawner_fuse") => ("fuse", 0),
        () if c.starts_with("door_relay") => ("relaydoor", 0),
        () if c.starts_with("gpi_relay") || c.starts_with("surfacerelay_") => ("relay", 0),
        () if c.starts_with("cz_rewardterminal") => ("reward", 0),
        () if c == "chipset_exechangarcontrol" => ("control", 0),
        () if c == "chipset_multipleunlockinterface" => ("boards", 0),
        () if c.starts_with("safe_") => ("safe", 0),
        () if c.contains("shoppingkiosk") => ("shop", 0),
        () if c.starts_with("ladder") => ("ladder", 0),
        () => return None,
    })
}

/// Closets the game keeps people in until they're wanted, and trim.
fn skipped(path: &str) -> bool {
    ["spawncloset", "emptycloset", "rs_spawnc_", "lightgroup", "visarea", "vent_cap", "/flair"].iter().any(|w| path.contains(w))
}

#[derive(Default)]
struct Found {
    tris: Vec<[[f32; 3]; 3]>,
    spots: Vec<Spot>,
}

fn add_spot(out: &mut Found, kind: &str, level: u8, name: String, p: [f64; 3]) {
    let pos = p.map(|v| v as f32);
    // Said twice, once by the room and once by the place it's in.
    if out.spots.iter().any(|s| s.kind == kind && s.name == name && (0..3).all(|k| (s.pos[k] - pos[k]).abs() < 1.0)) {
        return;
    }
    out.spots.push(Spot { kind: kind.into(), level, name, pos, deck: 0 });
}

fn gather(models: &mut Models, path: &str, xf: &M34, depth: u32, text: &HashMap<String, String>, out: &mut Found) {
    let f = models.f;
    let Some(pak) = f.pak(path) else { return };
    let s = stem(path).to_owned();
    let say = |k: Option<&str>| k.and_then(|k| text.get(&k.trim_start_matches('@').to_lowercase())).cloned().unwrap_or_default();
    let meta = |m: &str| pak.get(&format!("{s}/metadata/{m}.xml")).and_then(|b| cryxml(&b).ok()).map(|x| x.kids).unwrap_or_default();
    for e in meta("entitycomponentinteriormaplabel") {
        let p = e.attr("transform_ls").and_then(|t| t.split("T :").nth(1)).and_then(numbers);
        if let (Some(p), n) = (p, say(e.attr("name"))) {
            if !n.is_empty() {
                add_spot(out, "room", 0, n, at(xf, p));
            }
        }
    }
    for e in meta("sctransitdestination") {
        if let Some(p) = e.attr("PivotRelativePos").and_then(numbers) {
            add_spot(out, "lift", 0, say(e.attr("nameIdentifier")), at(xf, p));
        }
    }
    if let Some(soc) = pak.get(&format!("{s}.soc")) {
        for x in chunks(&soc, 0x4).iter().filter_map(|b| cryxml(b).ok()) {
            let mut all = Vec::new();
            x.walk(&mut all);
            for n in all {
                if let (Some((kind, level)), Some(p)) = (n.attr("EntityClass").and_then(kind_of), n.attr("Pos").and_then(numbers)) {
                    add_spot(out, kind, level, String::new(), at(xf, p));
                }
            }
        }
        let list = brushes(&soc);
        for b in list {
            if b.size < 1.5 || is_clutter(&b.model) {
                continue;
            }
            let m = mul(xf, &b.xf);
            for t in models.get(&b.model, 3).iter() {
                out.tris.push(t.map(|v: V3| at(&m, v.map(f64::from)).map(|c| c as f32)));
            }
        }
    }
    if depth < 8 {
        for c in children(&pak, path) {
            if !skipped(&c.path) {
                gather(models, &c.path, &mul(xf, &c.xf), depth + 1, text, out);
            }
        }
    }
}

fn normal_and_area(t: &[[f32; 3]; 3]) -> (f32, f32) {
    let e = |a: usize, b: usize| -> [f32; 3] { std::array::from_fn(|k| t[b][k] - t[a][k]) };
    let (u, v) = (e(0, 1), e(0, 2));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    (if l > 0.0 { n[2] / l } else { 0.0 }, l / 2.0)
}

/// Leaves out what isn't part of the place itself: a lift's shaft can be there hundreds of metres
/// away, where its other end is.
fn keep_together(found: &mut Found) {
    let mid = |k: usize| {
        let mut v: Vec<f32> = found.spots.iter().filter(|s| s.kind == "room").map(|s| s.pos[k]).collect();
        if v.is_empty() {
            v = found.spots.iter().map(|s| s.pos[k]).collect();
        }
        v.sort_by(f32::total_cmp);
        v.get(v.len() / 2).copied()
    };
    let (Some(x), Some(y), Some(z)) = (mid(0), mid(1), mid(2)) else { return };
    let near = |p: &[f32; 3]| (p[2] - z).abs() < 90.0 && (p[0] - x).abs() < 700.0 && (p[1] - y).abs() < 700.0;
    found.spots.retain(|s| near(&s.pos));
    found.tris.retain(|t| near(&t[0]));
}

/// The decks' heights: where the floors under the named rooms, lifts and things are.
fn decks(found: &Found) -> Vec<f32> {
    let mut floor: BTreeMap<i32, f32> = BTreeMap::new();
    for t in &found.tris {
        let (n, a) = normal_and_area(t);
        if n > 0.95 {
            *floor.entry((t[0][2] * 2.0).round() as i32).or_default() += a;
        }
    }
    // Everything on the map stands on some floor: the one with the most area within 3 m below it.
    let mut want: BTreeMap<i32, f32> = BTreeMap::new();
    for s in found.spots.iter().filter(|s| s.kind != "ladder") {
        let z = (s.pos[2] * 2.0).round() as i32;
        if let Some((k, a)) = floor.range(z - 6..=z + 1).max_by(|a, b| a.1.total_cmp(b.1)) {
            want.insert(*k, *a);
        }
    }
    let mut out: Vec<f32> = Vec::new();
    let mut by: Vec<(i32, f32)> = want.into_iter().collect();
    by.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (k, _) in by {
        let z = k as f32 / 2.0;
        // (A floor well above the cut of the deck below it wouldn't be drawn there.)
        if out.iter().all(|o| z - o > 1.0 || o - z > SAME_DECK) {
            out.push(z);
        }
    }
    if out.is_empty() {
        out.extend(floor.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|x| *x.0 as f32 / 2.0));
    }
    out.sort_by(|a, b| b.total_cmp(a));
    out
}

fn draw(tris: &[[[f32; 3]; 3]], z: f32) -> Option<Deck> {
    let cut = z + CUT;
    let mut walls: Vec<[f32; 4]> = Vec::new();
    let mut floors: Vec<&[[f32; 3]; 3]> = Vec::new();
    for t in tris {
        let (lo, hi) = (t.iter().map(|v| v[2]).fold(f32::MAX, f32::min), t.iter().map(|v| v[2]).fold(f32::MIN, f32::max));
        let (n, _) = normal_and_area(t);
        if n > 0.7 && lo > z - SAME_DECK && hi < z + 1.0 {
            floors.push(t);
        }
        if lo < cut && hi > cut && n.abs() < 0.8 {
            let mut p: Vec<[f32; 2]> = Vec::with_capacity(2);
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                if (a[2] < cut) != (b[2] < cut) {
                    let k = (cut - a[2]) / (b[2] - a[2]);
                    p.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]);
                }
            }
            if let [a, b] = p[..] {
                walls.push([a[0], a[1], b[0], b[1]]);
            }
        }
    }
    if floors.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for v in floors.iter().flat_map(|t| t.iter()) {
        for k in 0..2 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    let (lo, hi) = (lo.map(|v| v - 3.0), hi.map(|v| v + 3.0));
    let mpp = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / MAX_PX).max(0.1);
    let (w, h) = ((((hi[0] - lo[0]) / mpp).ceil() as usize).max(1), (((hi[1] - lo[1]) / mpp).ceil() as usize).max(1));
    let px = |x: f32, y: f32| ((x - lo[0]) / mpp, (hi[1] - y) / mpp);
    let mut img = vec![0u8; w * h];
    for t in floors {
        let p = t.map(|v| px(v[0], v[1]));
        let (y0, y1) = (p.iter().map(|q| q.1).fold(f32::MAX, f32::min), p.iter().map(|q| q.1).fold(f32::MIN, f32::max));
        for y in y0.floor().max(0.0) as usize..=(y1.ceil().max(0.0) as usize).min(h - 1) {
            let c = (y as f32 + 0.5).clamp(y0, y1);
            let (mut a, mut b) = (f32::MAX, f32::MIN);
            for i in 0..3 {
                let (q, r) = (p[i], p[(i + 1) % 3]);
                if (q.1 <= c && r.1 >= c || r.1 <= c && q.1 >= c) && (q.1 - r.1).abs() > 1e-6 {
                    let x = q.0 + (r.0 - q.0) * (c - q.1) / (r.1 - q.1);
                    a = a.min(x);
                    b = b.max(x);
                }
            }
            if a <= b {
                for x in a.floor().max(0.0) as usize..(b.ceil().max(0.0) as usize).min(w) {
                    img[y * w + x] = 90;
                }
            }
        }
    }
    for s in walls {
        let (a, b) = (px(s[0], s[1]), px(s[2], s[3]));
        let n = ((a.0 - b.0).abs().max((a.1 - b.1).abs()) * 1.5).ceil().max(1.0) as usize;
        for i in 0..=n {
            let k = i as f32 / n as f32;
            let (x, y) = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
            if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h {
                img[y as usize * w + x as usize] = 255;
            }
        }
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
    e.set_color(png::ColorType::Grayscale);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().ok()?.write_image_data(&img).ok()?;
    Some(Deck { z, x0: lo[0], y0: hi[1] - h as f32 * mpp, mpp, w: w as u32, h: h as u32, png: crate::app::png_uri(&out) })
}

// ---------------------------------------------------------------- the way there

/// The floor as a grid: each cell's floors with room above them to walk.
struct Walk {
    lo: [f32; 2],
    w: usize,
    h: usize,
    /// Where each cell's floors start in `z` (one more at the end).
    at: Vec<u32>,
    z: Vec<f32>,
    /// More for a floor beside a wall or an edge, so a way keeps to the middle.
    cost: Vec<f32>,
}
const CELL: f32 = 0.4;
/// A step or a kerb a person walks over (m).
const STEP: f32 = 0.55;
const SLAB: f32 = 0.25;

/// Calls `f` for points all over a triangle, closer together than a cell.
fn sample(t: &[[f32; 3]; 3], gap: f32, mut f: impl FnMut([f32; 3])) {
    let d = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
    let n = ((d(t[0], t[1]).max(d(t[0], t[2])).max(d(t[1], t[2])) / gap).ceil() as usize).clamp(1, 1500);
    for i in 0..=n {
        for j in 0..=n - i {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            f(std::array::from_fn(|k| t[0][k] + (t[1][k] - t[0][k]) * u + (t[2][k] - t[0][k]) * v));
        }
    }
}

impl Walk {
    fn new(tris: &[[[f32; 3]; 3]]) -> Option<Walk> {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in tris.iter().flatten() {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        let (w, h) = (((hi[0] - lo[0]) / CELL) as usize + 1, ((hi[1] - lo[1]) / CELL) as usize + 1);
        let slabs = ((hi[2] - lo[2]) / SLAB) as usize + 1;
        let words = slabs.div_ceil(64);
        if w.checked_mul(h)?.checked_mul(words)? > 60_000_000 {
            return None;
        }
        let mut solid = vec![0u64; w * h * words];
        let mut floors: Vec<(u32, f32)> = Vec::new();
        for t in tris {
            let (n, _) = normal_and_area(t);
            let mut last = (u32::MAX, f32::MIN);
            sample(t, CELL * 0.6, |p| {
                let c = ((p[1] - lo[1]) / CELL) as usize * w + ((p[0] - lo[0]) / CELL) as usize;
                let s = ((p[2] - lo[2]) / SLAB) as usize;
                solid[c * words + s / 64] |= 1 << (s % 64);
                if n > 0.7 && (last.0 != c as u32 || (last.1 - p[2]).abs() > 0.1) {
                    last = (c as u32, p[2]);
                    floors.push(last);
                }
            });
        }
        floors.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let (mut at, mut z) = (Vec::with_capacity(w * h + 1), Vec::new());
        let mut i = 0;
        for c in 0..w * h {
            at.push(z.len() as u32);
            while i < floors.len() && floors[i].0 as usize == c {
                // The top of each stack of floors within a step of each other.
                let mut top = floors[i].1;
                i += 1;
                while i < floors.len() && floors[i].0 as usize == c && floors[i].1 - top < 0.3 {
                    top = floors[i].1;
                    i += 1;
                }
                let s0 = ((top + 0.65 - lo[2]) / SLAB) as usize;
                let s1 = (((top + 1.6 - lo[2]) / SLAB) as usize).min(slabs - 1);
                if (s0..=s1).all(|s| solid[c * words + s / 64] >> (s % 64) & 1 == 0) {
                    z.push(top);
                }
            }
        }
        at.push(z.len() as u32);
        let mut me = Walk { lo: [lo[0], lo[1]], w, h, at, cost: vec![0.0; z.len()], z };
        for c in 0..w * h {
            for i in me.at[c]..me.at[c + 1] {
                let mut n = 0;
                me.around(c, i as usize, |_, _, _| n += 1);
                me.cost[i as usize] = (8 - n) as f32 * 0.25;
            }
        }
        Some(me)
    }

    /// The floors a step away: (cell, floor, how far).
    fn around(&self, c: usize, i: usize, mut f: impl FnMut(usize, usize, f32)) {
        let (x, y) = ((c % self.w) as i32, (c / self.w) as i32);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= self.w as i32 || ny >= self.h as i32 {
                continue;
            }
            let n = ny as usize * self.w + nx as usize;
            for j in self.at[n] as usize..self.at[n + 1] as usize {
                if (self.z[j] - self.z[i]).abs() <= STEP {
                    f(n, j, CELL * if dx != 0 && dy != 0 { 1.414 } else { 1.0 });
                    break;
                }
            }
        }
    }

    fn pos(&self, c: usize, i: usize) -> [f32; 3] {
        [self.lo[0] + ((c % self.w) as f32 + 0.5) * CELL, self.lo[1] + ((c / self.w) as f32 + 0.5) * CELL, self.z[i]]
    }

    /// The floors within `r` m of a place, from 3.5 m below it to 1 m above.
    fn near(&self, p: [f32; 3], r: f32, up: f32, down: f32) -> Vec<(usize, usize, f32)> {
        let mut out = Vec::new();
        let n = (r / CELL).ceil() as i32;
        let (x, y) = (((p[0] - self.lo[0]) / CELL).floor() as i32, ((p[1] - self.lo[1]) / CELL).floor() as i32);
        for (nx, ny) in (y - n..=y + n).flat_map(|b| (x - n..=x + n).map(move |a| (a, b))) {
            if nx < 0 || ny < 0 || nx >= self.w as i32 || ny >= self.h as i32 {
                continue;
            }
            let c = ny as usize * self.w + nx as usize;
            for i in self.at[c] as usize..self.at[c + 1] as usize {
                let q = self.pos(c, i);
                let d = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
                if d <= r && q[2] - p[2] <= up && p[2] - q[2] <= down {
                    out.push((c, i, d + (q[2] - p[2]).abs() * 0.3));
                }
            }
        }
        out.sort_by(|a, b| a.2.total_cmp(&b.2));
        out
    }
}

/// Fewer points for the same way (nothing moves by more than `off` m).
pub(crate) fn thin(p: &[[f32; 3]], off: f32) -> Vec<[f32; 3]> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let (a, b) = (p[0], p[p.len() - 1]);
    let ab: [f32; 3] = std::array::from_fn(|k| b[k] - a[k]);
    let l2 = ab.iter().map(|v| v * v).sum::<f32>().max(1e-6);
    let far = |q: &[f32; 3]| {
        let t = ((0..3).map(|k| (q[k] - a[k]) * ab[k]).sum::<f32>() / l2).clamp(0.0, 1.0);
        (0..3).map(|k| (q[k] - a[k] - ab[k] * t).powi(2)).sum::<f32>().sqrt()
    };
    let (i, d) = p.iter().enumerate().map(|(i, q)| (i, far(q))).max_by(|x, y| x.1.total_cmp(&y.1)).unwrap();
    if d <= off {
        return vec![a, b];
    }
    let mut o = thin(&p[..=i], off);
    o.pop();
    o.extend(thin(&p[i..], off));
    o
}

/// The ways on foot between everything on the map (ladders count, lifts don't: they leave it).
fn routes(tris: &[[[f32; 3]; 3]], spots: &[Spot]) -> Vec<Route> {
    // Only as far as people go: round the things on the map.
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for s in spots {
        for k in 0..3 {
            lo[k] = lo[k].min(s.pos[k] - if k == 2 { 12.0 } else { 60.0 });
            hi[k] = hi[k].max(s.pos[k] + if k == 2 { 12.0 } else { 60.0 });
        }
    }
    let tris: Vec<[[f32; 3]; 3]> = tris.iter().filter(|t| t.iter().all(|v| (0..3).all(|k| v[k] > lo[k] && v[k] < hi[k]))).copied().collect();
    let Some(g) = Walk::new(&tris) else { return Vec::new() };
    let mut cell = vec![0u32; g.z.len()];
    for c in 0..g.w * g.h {
        cell[g.at[c] as usize..g.at[c + 1] as usize].fill(c as u32);
    }
    // A ladder joins the floors at its foot and its head.
    let mut jump: HashMap<usize, Vec<usize>> = HashMap::new();
    for l in spots.iter().filter(|s| s.kind == "ladder") {
        let mut by: Vec<(f32, usize)> = Vec::new();
        for (_, i, _) in g.near(l.pos, 1.6, 14.0, 14.0) {
            if by.iter().all(|b| (b.0 - g.z[i]).abs() > 1.5) {
                by.push((g.z[i], i));
            }
        }
        by.sort_by(|a, b| a.0.total_cmp(&b.0));
        for p in by.windows(2) {
            jump.entry(p[0].1).or_default().push(p[1].1);
            jump.entry(p[1].1).or_default().push(p[0].1);
        }
    }
    let asked: Vec<usize> = (0..spots.len()).filter(|&i| spots[i].kind != "ladder").collect();
    let stand: Vec<Option<usize>> = spots.iter().map(|s| g.near(s.pos, 3.0, 1.0, 4.0).first().map(|n| n.1)).collect();
    let mut out = Vec::new();
    for (n, &a) in asked.iter().enumerate() {
        let Some(from) = stand[a] else { continue };
        let mut dist = vec![f32::MAX; g.z.len()];
        let mut prev = vec![u32::MAX; g.z.len()];
        let mut heap = std::collections::BinaryHeap::new();
        dist[from] = 0.0;
        heap.push((std::cmp::Reverse(0u32), from));
        while let Some((std::cmp::Reverse(d), i)) = heap.pop() {
            if d as f32 / 1000.0 > dist[i] + 0.01 {
                continue;
            }
            let mut go = |j: usize, l: f32| {
                let nd = dist[i] + l;
                if nd + 1e-4 < dist[j] {
                    dist[j] = nd;
                    prev[j] = i as u32;
                    heap.push((std::cmp::Reverse((nd * 1000.0) as u32), j));
                }
            };
            g.around(cell[i] as usize, i, |_, j, l| go(j, l * (1.0 + g.cost[j])));
            for &j in jump.get(&i).into_iter().flatten() {
                go(j, 2.0 + (g.z[i] - g.z[j]).abs() * 1.5);
            }
        }
        for &b in &asked[n + 1..] {
            let Some(to) = stand[b].filter(|t| dist[*t] < f32::MAX) else { continue };
            let mut p = Vec::new();
            let mut i = to;
            loop {
                p.push(g.pos(cell[i] as usize, i));
                if prev[i] == u32::MAX {
                    break;
                }
                i = prev[i] as usize;
            }
            p.reverse();
            let mut gates: Vec<(usize, usize)> = asked
                .iter()
                .filter(|&&k| k != a && k != b && matches!(spots[k].kind.as_str(), "carddoor" | "relaydoor"))
                .filter_map(|&k| {
                    let q = spots[k].pos;
                    p.iter().position(|v| (v[0] - q[0]).hypot(v[1] - q[1]) < 2.5 && (v[2] - q[2]).abs() < 3.0).map(|i| (i, k))
                })
                .collect();
            gates.sort();
            let m = p.windows(2).map(|w| (0..3).map(|k| (w[0][k] - w[1][k]).powi(2)).sum::<f32>().sqrt()).sum::<f32>();
            let path = thin(&p, 0.8).into_iter().map(|v| v.map(|c| (c * 10.0).round() / 10.0)).collect();
            out.push(Route { a, b, m: m.round(), path, gates: gates.into_iter().map(|x| x.1).collect() });
        }
    }
    out
}

fn build(f: &Files, path: &str, text: &HashMap<String, String>, key: &str) -> Result<Map> {
    let mut found = Found::default();
    gather(&mut Models::new(f), path, &ID, 0, text, &mut found);
    if found.tris.is_empty() {
        return Err(anyhow!("nothing in {path}"));
    }
    keep_together(&mut found);
    let made: Vec<Deck> = decks(&found).into_iter().filter_map(|z| draw(&found.tris, z)).collect();
    let mut spots = found.spots;
    for s in &mut spots {
        // The deck it stands on: the nearest one below it, or just above its feet.
        s.deck = made.iter().enumerate().min_by(|a, b| {
            let d = |k: &Deck| { let up = s.pos[2] - k.z; if up < -SAME_DECK { 50.0 - up } else { (up - 1.0).abs() } };
            d(a.1).total_cmp(&d(b.1))
        }).map_or(0, |x| x.0);
    }
    spots.sort_by(|a, b| (&a.kind, a.level, &a.name).cmp(&(&b.kind, b.level, &b.name)));
    let routes = routes(&found.tris, &spots);
    Ok(Map { version: VERSION, key: key.to_owned(), decks: made, spots, routes })
}

/// Which places have a map: containers with a section of the game's own interior map, big enough to
/// get lost in, by the station they belong to.
fn list(f: &Files, names: &HashMap<String, (String, String)>, text: &HashMap<String, String>) -> Vec<Entry> {
    let mut wanted: BTreeMap<String, String> = BTreeMap::new();
    let mut holds: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    let mut boxes: HashMap<String, [f64; 6]> = HashMap::new();
    let records: HashMap<String, String> = crate::station::list(f).into_iter().map(|p| (p.path, p.record)).collect();
    for path in f.paths().filter(|p| p.contains("/pu/loc/") && p.ends_with(".socpak") && !p.contains("/outpost/")) {
        let Some(pak) = f.pak(path) else { continue };
        let kids: HashSet<String> = children(&pak, path).into_iter().map(|c| c.path).collect();
        if !kids.is_empty() {
            holds.insert(path.clone(), kids);
        }
        let Some(x) = pak.get(&format!("{}/metadata/entitycomponentinteriormapsection.xml", stem(path))).and_then(|b| cryxml(&b).ok()) else { continue };
        let area = |e: &crate::scfiles::XNode| e.attr("size").and_then(numbers::<3>).map_or(0.0, |s| s[0] * s[1]);
        if let Some(e) = x.kids.iter().max_by(|a, b| area(a).total_cmp(&area(b))) {
            let n = e.attr("name").and_then(|k| text.get(&k.trim_start_matches('@').to_lowercase())).cloned().unwrap_or_default();
            wanted.insert(path.clone(), n);
            let mid = e.attr("transform_ls").and_then(|t| t.split("T :").nth(1)).and_then(numbers::<3>);
            if let (Some(c), Some(s)) = (mid, e.attr("size").and_then(numbers::<3>)) {
                boxes.insert(path.clone(), std::array::from_fn(|k| c[k % 3] + s[k % 3] / if k < 3 { -2.0 } else { 2.0 }));
            }
        }
    }
    // Which place each is in: the container that holds it also holds that place's concourse, whose
    // map section has the place's name (Orbituary's contested zone is called p5l2 in the files).
    let mut home: HashMap<String, String> = HashMap::new();
    for (path, kids) in &holds {
        let mine: Vec<&String> = kids.iter().filter(|k| wanted.contains_key(*k)).collect();
        let concourse = mine.iter().find(|k| k.contains("/reststop_int/") && !wanted[**k].is_empty()).map(|k| wanted[*k].clone());
        let recorded = || records.get(path).and_then(|r| names.get(r)).map(|n| n.1.clone());
        if let Some(n) = concourse.or_else(recorded) {
            for k in mine.iter().filter(|k| wanted[**k] != n) {
                home.entry((*k).clone()).or_insert_with(|| n.clone());
            }
        }
    }
    let mut put = poses(f, &wanted.keys().map(String::as_str).collect());
    wanted
        .into_iter()
        // (Outsides, and pieces every station has.)
        .filter(|(p, _)| !["levski_all", "levski_v2_ext", "/docking_int", "docking_int_", "clinic"].iter().any(|w| p.contains(w)))
        .map(|(path, part)| {
            let part = if part.is_empty() { "Asteroid Base".to_owned() } else { part };
            let group = match () {
                () if path.contains("dung_exec") || path.contains("dungeon_exec") => "exec",
                () if path.contains("opendungeon") => "cz",
                () if path.contains("/ugf/") => "asd",
                () if path.contains("levski") => "levski",
                () if path.contains("/nyx/") => "nyx",
                () => "pyro",
            };
            Entry { id: stem(&path).to_owned(), place: home.get(&path).cloned().unwrap_or_else(|| if path.contains("keeger") { "Keeger".into() } else { String::new() }), part, group: group.into(), at: put.remove(&path).unwrap_or_default().into_iter().map(|p| p.1).collect(), bounds: boxes.get(&path).copied().unwrap_or_default(), path }
        })
        .collect()
}

/// A place in a container's own frame (its parent's `xf` undone: turns only, so its transpose).
fn local(xf: &M34, p: [f64; 3]) -> [f64; 3] {
    let o = at(xf, [0.0; 3]);
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|e| at(xf, e));
    let d: [f64; 3] = std::array::from_fn(|k| p[k] - o[k]);
    std::array::from_fn(|a| (0..3).map(|k| (axes[a][k] - o[k]) * d[k]).sum())
}

/// Where a map is in its star system: every place its container is put, by going down from the
/// system's own container. The same metres and axes as /showlocation's.
fn poses(f: &Files, wanted: &HashSet<&str>) -> HashMap<String, Vec<(String, M34)>> {
    let mut out: HashMap<String, Vec<(String, M34)>> = HashMap::new();
    let mut kids: HashMap<String, std::rc::Rc<Vec<crate::station::Child>>> = HashMap::new();
    let mut todo: Vec<(String, String, M34, u32)> = f
        .paths()
        .filter(|k| k.starts_with("data/objectcontainers/pu/system/") && k.ends_with("system.socpak"))
        .map(|k| (stem(k).trim_end_matches("system").to_owned(), k.clone(), ID, 0))
        .collect();
    while let Some((sys, path, xf, depth)) = todo.pop() {
        let list = kids.entry(path.clone()).or_insert_with(|| std::rc::Rc::new(f.pak(&path).map(|p| children(&p, &path)).unwrap_or_default())).clone();
        for c in list.iter() {
            let m = mul(&xf, &c.xf);
            if wanted.contains(c.path.as_str()) {
                out.entry(c.path.clone()).or_default().push((sys.clone(), m));
            } else if depth < 7 && c.path.contains("/pu/") && !["/outpost/", "/derelict/", "gascloud", "childcloud", "/cave", "/int/", "/setup/", "/props/", "/rooms/"].iter().any(|w| c.path.contains(w)) {
                todo.push((sys.clone(), c.path.clone(), m, depth + 1));
            }
        }
    }
    out
}

pub(crate) static WORK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn read<T: serde::de::DeserializeOwned>(p: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}
fn write<T: Serialize>(p: &Path, v: &T) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(b) = serde_json::to_vec(v) {
        let _ = std::fs::write(p, b);
    }
}

fn texts(p4k: &Path) -> Result<HashMap<String, String>> {
    let found = crate::p4k::find(p4k, &["data/localization/english/global.ini"])?;
    let e = found[0].clone().ok_or_else(|| anyhow!("no global.ini"))?;
    Ok(crate::gamedata::parse_ini(&String::from_utf8_lossy(&crate::p4k::read(p4k, &e)?)))
}

/// The list of maps, found the first time and after a game update.
fn index(dir: &Path, p4k: &Path, names: &HashMap<String, (String, String)>) -> Result<Vec<Entry>> {
    let key = format!("{}:{INDEX}", crate::rig::p4k_key(p4k));
    let file = dir.join("index.json");
    if let Some(i) = read::<Index>(&file).filter(|i| i.version == INDEX && i.key == key) {
        return Ok(i.maps);
    }
    let t = std::time::Instant::now();
    let maps = list(&Files::open(p4k)?, names, &texts(p4k)?);
    tracing::info!("{} places have a map of their insides, found in {:.1} s", maps.len(), t.elapsed().as_secs_f32());
    let i = Index { version: INDEX, key, maps };
    write(&file, &i);
    Ok(i.maps)
}

/// The maps there are.
pub(crate) fn listed(data_dir: &Path) -> Result<(std::path::PathBuf, Vec<Entry>)> {
    let p4k = crate::gamedata::p4k_path().ok_or_else(|| anyhow!("the game folder isn't known"))?;
    let gd = crate::gamedata::current().filter(|g| !g.places.is_empty()).ok_or_else(|| anyhow!("the game's files are still being read"))?;
    let maps = index(&data_dir.join("roommaps"), &p4k, &gd.places)?;
    Ok((p4k, maps))
}

/// One of them: kept from before, or worked out now (seconds).
pub(crate) fn one(data_dir: &Path, p4k: &Path, e: &Entry) -> Result<Map> {
    let key = format!("{}:{VERSION}", crate::rig::p4k_key(p4k));
    let file = data_dir.join("roommaps").join(format!("{}.json", e.id));
    if let Some(m) = read::<Map>(&file).filter(|m| m.version == VERSION && m.key == key) {
        return Ok(m);
    }
    let m = build(&Files::open(p4k)?, &norm(&e.path), &texts(p4k)?, &key).with_context(|| format!("mapping {}", e.id))?;
    write(&file, &m);
    Ok(m)
}

// ---------------------------------------------------------------- you, on it

/// Where your last /showlocation puts you.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct You {
    /// Which map, by its place in the list.
    pub map: usize,
    /// In the map's own metres.
    pub pos: [f32; 3],
    pub age_s: i64,
}

/// Which map a /showlocation is in, and where on it. `floor` says how far above a floor of a map a
/// place is: for places where one map's box reaches over another's.
fn place_you(maps: &[Entry], pos: [f64; 3], floor: impl Fn(usize, [f32; 3]) -> Option<f32>) -> Option<(usize, [f32; 3])> {
    let mut found: Vec<(f64, usize, [f32; 3])> = Vec::new();
    for (i, e) in maps.iter().enumerate() {
        for xf in &e.at {
            let l = local(xf, pos);
            let b = &e.bounds;
            if (0..3).all(|k| l[k] > b[k] - 6.0 && l[k] < b[k + 3] + 6.0) {
                found.push(((0..3).map(|k| b[k + 3] - b[k]).product(), i, l.map(|v| v as f32)));
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    if found.len() > 1 {
        if let Some(f) = found.iter().find(|f| floor(f.1, f.2).is_some()) {
            return Some((f.1, f.2));
        }
    }
    found.first().map(|f| (f.1, f.2))
}

/// How far above its nearest deck's floor a place is, if there's floor there.
fn floor_under(m: &Map, p: [f32; 3]) -> Option<f32> {
    m.decks.iter().filter(|d| p[2] - d.z > -SAME_DECK && p[2] - d.z < 4.0).find_map(|d| {
        let (w, h, img) = pixels(d)?;
        let (x, y) = (((p[0] - d.x0) / d.mpp) as i64, ((d.y0 + d.h as f32 * d.mpp - p[1]) / d.mpp) as i64);
        // (Half a metre round it: you may be on a bed or a stair.)
        let r = (0.5 / d.mpp).ceil() as i64;
        let on = (y - r..=y + r).flat_map(|b| (x - r..=x + r).map(move |a| (a, b))).any(|(a, b)| a >= 0 && b >= 0 && (a as usize) < w && (b as usize) < h && img[b as usize * w + a as usize] > 40);
        on.then_some(p[2] - d.z)
    })
}

pub(crate) fn you(data_dir: &Path, p4k: &Path, maps: &[Entry]) -> Option<You> {
    let fix = crate::showloc::start().lock().ok()?.clone()?;
    let age_s = (chrono::Utc::now().timestamp() as f64 - fix.at).max(0.0) as i64;
    let (map, pos) = place_you(maps, fix.pos, |i, p| floor_under(&one(data_dir, p4k, &maps[i]).ok()?, p))?;
    Some(You { map, pos, age_s })
}

/// The deck a height belongs to.
pub(crate) fn deck_at(m: &Map, z: f32) -> usize {
    m.decks.iter().enumerate().min_by(|x, y| (x.1.z - z).abs().total_cmp(&(y.1.z - z).abs())).map_or(0, |x| x.0)
}

/// The way from where you are to a spot: straight to the nearest of the ways that lead there, then
/// along it. None when no way comes within a room's width of you.
pub(crate) fn way_from(m: &Map, p: [f32; 3], b: usize) -> Option<Route> {
    let gap = |a: [f32; 3], c: [f32; 3]| (0..3).map(|k| (a[k] - c[k]).powi(2)).sum::<f32>().sqrt();
    // The nearest point of a stretch, and how far off it is.
    let near = |a: [f32; 3], c: [f32; 3], q: [f32; 3]| {
        let d: [f32; 3] = std::array::from_fn(|k| c[k] - a[k]);
        let t = ((0..3).map(|k| (q[k] - a[k]) * d[k]).sum::<f32>() / d.iter().map(|v| v * v).sum::<f32>().max(1e-6)).clamp(0.0, 1.0);
        let n: [f32; 3] = std::array::from_fn(|k| a[k] + d[k] * t);
        (n, gap(n, q))
    };
    let mut best: Option<(f32, Vec<[f32; 3]>)> = None;
    for r in m.routes.iter().filter(|r| (r.a == b || r.b == b) && r.path.len() > 1) {
        let mut path = r.path.clone();
        if r.a == b {
            path.reverse();
        }
        for i in 0..path.len() - 1 {
            let (n, off) = near(path[i], path[i + 1], p);
            if off > 12.0 || (n[2] - p[2]).abs() > 2.5 {
                continue;
            }
            let mut rest = vec![p, n];
            rest.extend(&path[i + 1..]);
            let score = off * 4.0 + rest.windows(2).map(|w| gap(w[0], w[1])).sum::<f32>();
            if best.as_ref().is_none_or(|x| score < x.0) {
                best = Some((score, rest));
            }
        }
    }
    let path = best?.1;
    let mut gates: Vec<(usize, usize)> = (0..m.spots.len())
        .filter(|&k| k != b && matches!(m.spots[k].kind.as_str(), "carddoor" | "relaydoor"))
        .filter_map(|k| path.windows(2).position(|w| {
            let (n, _) = near(w[0], w[1], m.spots[k].pos);
            (n[0] - m.spots[k].pos[0]).hypot(n[1] - m.spots[k].pos[1]) < 2.5 && (n[2] - m.spots[k].pos[2]).abs() < 3.0
        }).map(|i| (i, k)))
        .collect();
    gates.sort();
    Some(Route { a: usize::MAX, b, m: path.windows(2).map(|w| gap(w[0], w[1])).sum::<f32>().round(), path, gates: gates.into_iter().map(|g| g.1).collect() })
}

/// For the app: the list, or one map.
pub fn for_app(data_dir: &Path, id: Option<&str>) -> Result<serde_json::Value> {
    let _one = WORK.lock().unwrap_or_else(|e| e.into_inner());
    let (p4k, maps) = listed(data_dir)?;
    let me = you(data_dir, &p4k, &maps);
    let Some(id) = id else {
        let maps: Vec<_> = maps.iter().map(|m| json!({"id": m.id, "place": m.place, "part": m.part, "group": m.group})).collect();
        return Ok(json!({"ok": true, "here": me.map(|y| maps[y.map]["id"].clone()), "maps": maps}));
    };
    let e = maps.iter().find(|m| m.id == id).ok_or_else(|| anyhow!("no such map"))?;
    let map = one(data_dir, &p4k, e)?;
    let me = me.filter(|y| maps[y.map].id == id).map(|y| {
        let ways: Vec<Route> = (0..map.spots.len()).filter(|&b| map.spots[b].kind != "ladder").filter_map(|b| way_from(&map, y.pos, b)).map(|mut r| { r.a = 9999; r }).collect();
        json!({"pos": y.pos, "deck": deck_at(&map, y.pos[2]), "age": y.age_s, "routes": ways})
    });
    Ok(json!({"ok": true, "map": {"id": e.id, "place": e.place, "part": e.part}, "decks": map.decks, "spots": map.spots, "routes": map.routes, "you": me}))
}

// ---------------------------------------------------------------- for the panels

/// What a panel wants to see (PANEL command 16). -1 throughout: nothing chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ask {
    /// Its place in the list.
    pub map: i16,
    pub deck: i8,
    /// The way from one spot to another (a = -2: from where you are; a = -3: the run planned, roomplan.rs).
    pub a: i16,
    pub b: i16,
    /// The revision of the deck the panel has: it isn't sent twice.
    pub have: i32,
}

/// The most a deck's picture may take on its way to a panel (bytes).
const DECK_MAX: usize = 120_000;

fn rev_of(b: &[u8]) -> i32 {
    let h = b.iter().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(*b)).wrapping_mul(16_777_619));
    ((h & 0x7fff_ffff) as i32).max(1)
}

/// Lines of text for a panel, as a picture of this kind.
pub fn words_for_panel(kind: u8, t: String) -> crate::planet::PlanetTex {
    words(kind, rev_of(t.as_bytes()), t.into_bytes())
}

fn words(kind: u8, rev: i32, mut b: Vec<u8>) -> crate::planet::PlanetTex {
    if b.len() % 2 == 1 {
        b.push(0);
    }
    let px: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    crate::planet::PlanetTex { kind, rev, w: px.len() as u16, h: 1, lat0: 0.0, lon0: 0.0, dlat: 0.0, dlon: 0.0, px: px.into() }
}

/// A deck's picture: its width, height and greys.
fn pixels(d: &Deck) -> Option<(usize, usize, Vec<u8>)> {
    let raw = crate::companion::b64(d.png.split(',').nth(1)?).ok()?;
    let mut r = png::Decoder::new(std::io::Cursor::new(raw)).read_info().ok()?;
    let mut img = vec![0u8; r.output_buffer_size()];
    r.next_frame(&mut img).ok()?;
    Some((d.w as usize, d.h as usize, img))
}

/// A deck for a panel (picture kind 12): w, h, where its top left corner is, metres a pixel, then
/// where each row starts, then the rows as runs: two bits what (0 nothing, 1 floor, 2 wall), six
/// bits how many. Made smaller until it fits.
fn deck_bytes(d: &Deck) -> Option<Vec<u8>> {
    let (w, h, img) = pixels(d)?;
    for n in 1..=6usize {
        let (nw, nh) = (w.div_ceil(n), h.div_ceil(n));
        let mut out = Vec::new();
        out.extend((nw as u16).to_le_bytes());
        out.extend((nh as u16).to_le_bytes());
        for f in [d.x0, d.y0 + d.h as f32 * d.mpp, d.mpp * n as f32] {
            out.extend(f.to_le_bytes());
        }
        let mut rows: Vec<u8> = Vec::new();
        for y in 0..nh {
            out.extend((rows.len() as u32).to_le_bytes());
            let start = rows.len();
            let mut run = (0u8, 0u8);
            for x in 0..nw {
                let mut v = 0;
                for yy in y * n..((y + 1) * n).min(h) {
                    for xx in x * n..((x + 1) * n).min(w) {
                        v = v.max(img[yy * w + xx]);
                    }
                }
                let v = if v > 200 { 2 } else { u8::from(v > 40) };
                if run.1 == 63 || (run.1 > 0 && run.0 != v) {
                    rows.push(run.0 << 6 | run.1);
                    run.1 = 0;
                }
                run = (v, run.1 + 1);
            }
            rows.push(run.0 << 6 | run.1);
            // (A row's end needs no runs of nothing.)
            while rows.len() > start && rows[rows.len() - 1] >> 6 == 0 {
                rows.pop();
            }
        }
        out.extend((rows.len() as u32).to_le_bytes());
        out.extend(rows);
        if out.len() <= DECK_MAX {
            return Some(out);
        }
    }
    None
}

pub(crate) fn kind_name(s: &Spot) -> String {
    match s.kind.as_str() {
        "room" => s.name.clone(),
        "lift" => if s.name.is_empty() { "Lift".into() } else { format!("Lift: {}", s.name) },
        "carddoor" if s.level > VAULT => format!("Vault {} door", s.level - VAULT),
        "carddoor" => format!("Card door, level {}", s.level),
        "card" if s.level > VAULT => format!("Vault {} card printer", s.level - VAULT),
        "card" if s.level == 0 => "Card printer".into(),
        "card" => format!("Card printer, level {}", s.level),
        "printer" => "Blade printer".into(),
        "fuse" => "Fuse".into(),
        "relaydoor" => "Relay door".into(),
        "relay" => "Relay".into(),
        "reward" => "Reward terminal".into(),
        "control" => "Hangar control".into(),
        "boards" => "Compboard slots".into(),
        "safe" => "Safe".into(),
        "shop" => "Shop".into(),
        _ => String::new(),
    }
}
fn mark(kind: &str) -> char {
    match kind {
        "carddoor" => 'D',
        "card" => 'C',
        "relaydoor" => 'P',
        "relay" => 'R',
        "fuse" => 'F',
        "lift" => 'L',
        "printer" | "boards" => 'B',
        "reward" => '$',
        "control" => 'H',
        "safe" => 'S',
        "shop" => 'K',
        _ => '-',
    }
}
/// The named room a thing is in or by.
pub(crate) fn room_by(spots: &[Spot], s: &Spot) -> String {
    let far = |r: &Spot| (r.pos[0] - s.pos[0]).hypot(r.pos[1] - s.pos[1]).hypot(2.0 * (r.pos[2] - s.pos[2]));
    spots.iter().filter(|r| r.kind == "room").min_by(|a, b| far(a).total_cmp(&far(b))).filter(|r| far(r) < 70.0).map(|r| r.name.clone()).unwrap_or_default()
}
pub(crate) fn full_name(spots: &[Spot], s: &Spot) -> String {
    let by = if s.kind == "room" { String::new() } else { room_by(spots, s) };
    if by.is_empty() { kind_name(s) } else { format!("{} - {by}", kind_name(s)) }
}
/// Only what the panels' fonts can draw, and no more than fits.
pub(crate) fn plain(s: &str) -> String {
    s.chars().map(|c| match c { '\t' | '\n' => ' ', '\u{2019}' => '\'', c if c.is_ascii() => c, _ => '?' }).take(60).collect()
}
pub(crate) fn title(e: &Entry) -> String {
    [e.place.as_str(), e.part.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" - ")
}

/// The list as lines for a panel, the ones where you are first.
fn list_lines(maps: &[Entry], here: &[String], me: Option<usize>) -> (String, Vec<usize>) {
    let is_here = |e: &Entry| here.iter().any(|h| !h.is_empty() && (h.eq_ignore_ascii_case(&e.place) || h.eq_ignore_ascii_case(&e.part)));
    let mut near: Vec<usize> = (0..maps.len()).filter(|&i| Some(i) == me || is_here(&maps[i])).collect();
    near.sort_by_key(|&i| Some(i) != me);
    let mut seen: HashMap<String, u32> = HashMap::new();
    let mut out = String::new();
    let order = |g: &str| ["cz", "exec", "pyro", "nyx", "levski", "asd"].iter().position(|x| *x == g).unwrap_or(9);
    let mut all: Vec<usize> = (0..maps.len()).collect();
    all.sort_by_key(|&i| (Some(i) != me, !near.contains(&i), order(&maps[i].group), i));
    for i in all {
        let group = match maps[i].group.as_str() { "cz" => "Contested zones", "exec" => "Executive Hangar", "pyro" => "Pyro", "nyx" => "Nyx", "levski" => "Levski", _ => "ASD facilities" };
        let t = title(&maps[i]);
        let n = seen.entry(format!("{group}{t}")).or_default();
        *n += 1;
        let t = if *n > 1 { format!("{t} ({n})") } else { t };
        out += &format!("L\t{i}\t{}\t{}\t{}\n", u8::from(near.contains(&i)), if near.contains(&i) { "Where you are" } else { group }, plain(&t));
    }
    (out, near)
}

/// A map's lines for a panel (picture kind 13): see vmfd_ui_plan.c, which reads them.
fn map_lines(i: usize, e: &Entry, m: &Map, deck: usize, a: i16, b: i16, me: Option<You>) -> String {
    let mut o = format!("T\t{i}\t{deck}\t{}\n", plain(&title(e)));
    for d in &m.decks {
        o += &format!("Z\t{:.0}\n", d.z);
    }
    let s = &m.spots;
    for (k, x) in s.iter().enumerate().filter(|(_, x)| x.kind != "ladder") {
        o += &format!("S\t{k}\t{}\t{}\t{:.0}\t{:.0}\t{}\t{}\n", mark(&x.kind), x.level, x.pos[0], x.pos[1], x.deck, plain(&if x.kind == "room" { x.name.clone() } else { full_name(s, x) }));
    }
    let way = |a: usize, b: usize| m.routes.iter().find(|r| (r.a, r.b) == (a, b) || (r.a, r.b) == (b, a));
    for (k, d) in s.iter().enumerate().filter(|(_, x)| x.kind == "carddoor") {
        let cards: Vec<usize> = (0..s.len()).filter(|&c| s[c].kind == "card" && s[c].level == d.level).collect();
        let best = cards.iter().filter_map(|&c| way(c, k).map(|r| (c, r))).min_by(|x, y| x.1.m.total_cmp(&y.1.m));
        let (c, t) = match best {
            Some((c, r)) => (c as i32, format!("Nearest card: {}, {:.0} m", room_by(s, &s[c]), r.m)),
            None if cards.is_empty() => (-1, if d.level > VAULT { "No printer for its card here".into() } else { format!("No level {} card printer here", d.level) }),
            None => (-1, "No way on foot found from a card".to_owned()),
        };
        o += &format!("K\t{k}\t{c}\t{}\t{}\n", plain(&full_name(s, d)), plain(&t));
    }
    let me = me.filter(|y| y.map == i);
    if let Some(y) = me {
        o += &format!("Y\t{:.1}\t{:.1}\t{}\t{}\n", y.pos[0], y.pos[1], deck_at(m, y.pos[2]), y.age_s);
    }
    let points = |path: &[[f32; 3]]| path.iter().map(|p| format!("P\t{:.1}\t{:.1}\t{}\n", p[0], p[1], deck_at(m, p[2]))).collect::<String>();
    if let (-2, Ok(b), Some(y)) = (a, usize::try_from(b), me) {
        if b < s.len() {
            let to = plain(&full_name(s, &s[b]));
            match way_from(m, y.pos, b) {
                Some(r) => {
                    let gates: Vec<String> = r.gates.iter().map(|&g| kind_name(&s[g])).collect();
                    o += &format!("R\t-2\t{b}\tYou\t{to}\t{:.0} m on foot{}\n", r.m, if gates.is_empty() { String::new() } else { format!(", past: {}", gates.join("; ")) });
                    o += &points(&r.path);
                }
                None => o += &format!("R\t-2\t{b}\tYou\t{to}\tNo way on foot found: a lift or a vent may join them\n"),
            }
        }
    }
    if a == -3 {
        o += &crate::roomplan::on_map(m, i, me.filter(|y| y.age_s < 1800).map(|y| y.pos));
    }
    if let (Ok(a), Ok(b)) = (usize::try_from(a), usize::try_from(b)) {
        if a < s.len() && b < s.len() && a != b {
            let (from, to) = (plain(&full_name(s, &s[a])), plain(&full_name(s, &s[b])));
            match way(a, b) {
                Some(r) => {
                    let mut gates: Vec<String> = r.gates.iter().map(|&g| kind_name(&s[g])).collect();
                    let mut path = r.path.clone();
                    if r.a != a {
                        gates.reverse();
                        path.reverse();
                    }
                    o += &format!("R\t{a}\t{b}\t{from}\t{to}\t{:.0} m on foot{}\n", r.m, if gates.is_empty() { String::new() } else { format!(", past: {}", gates.join("; ")) });
                    o += &points(&path);
                }
                None => o += &format!("R\t{a}\t{b}\t{from}\t{to}\tNo way on foot found: a lift or a vent may join them\n"),
            }
        }
    }
    o
}

/// Answers a panel: `send` gets the pictures (13 the lines, 12 the deck). It can take seconds the
/// first time, so it's called on a thread of its own, and says so first.
pub fn for_panel(data_dir: &Path, ask: Ask, here: &[String], send: impl Fn(crate::planet::PlanetTex)) {
    let say = |t: &str| send(words(13, rev_of(t.as_bytes()), t.as_bytes().to_vec()));
    let guard = match WORK.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            say("W\tDrawing the map from the game's files...\n");
            WORK.lock().unwrap_or_else(|e| e.into_inner())
        }
    };
    let _guard = guard;
    let done = || -> Result<()> {
        if !data_dir.join("roommaps").join("index.json").exists() {
            say("W\tLooking through the game's files for maps...\n");
        }
        let (p4k, maps) = listed(data_dir)?;
        let me = you(data_dir, &p4k, &maps);
        // (A fix from an hour ago doesn't say where you are now, but the station's name does.)
        let (list, near) = list_lines(&maps, here, me.filter(|y| y.age_s < 1800).map(|y| y.map));
        let i = match usize::try_from(ask.map) {
            Ok(i) if i < maps.len() => i,
            _ if me.is_some_and(|y| y.age_s < 1800) => near[0],
            _ if near.len() == 1 => near[0],
            _ => {
                say(&list);
                return Ok(());
            }
        };
        let e = &maps[i];
        if !data_dir.join("roommaps").join(format!("{}.json", e.id)).exists() {
            say(&format!("W\tDrawing the map from the game's files...\n{list}"));
        }
        let m = one(data_dir, &p4k, e)?;
        // The deck asked for, yours, or the one with the most on it.
        let deck = usize::try_from(ask.deck).ok().filter(|d| *d < m.decks.len()).or(me.filter(|y| y.map == i).map(|y| deck_at(&m, y.pos[2]))).unwrap_or_else(|| {
            (0..m.decks.len()).max_by_key(|&d| (m.spots.iter().filter(|s| s.deck == d && s.kind != "ladder").count(), std::cmp::Reverse(d))).unwrap_or(0)
        });
        let pic = m.decks.get(deck).and_then(deck_bytes).ok_or_else(|| anyhow!("no deck {deck}"))?;
        let rev = rev_of(&pic);
        say(&format!("D\t{rev}\n{}{list}", map_lines(i, e, &m, deck, ask.a, ask.b, me)));
        if rev != ask.have {
            send(words(12, rev, pic));
        }
        Ok(())
    };
    if let Err(e) = done() {
        tracing::warn!("a location map for a panel: {e:#}");
        say(&format!("W\tNo map: {}\n", plain(&e.to_string())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_are_known_by_their_class() {
        assert_eq!(kind_of("Door_ChipReader_Level_2"), Some(("carddoor", 2)));
        assert_eq!(kind_of("GPI_ItemSpawner_PrintCooldown_Keycard_Level01"), Some(("card", 1)));
        assert_eq!(kind_of("Door_ChipReader_Vault_002"), Some(("carddoor", 12)));
        assert_eq!(kind_of("GPI_ItemSpawner_PrintCooldown_Keycard_Vault02"), Some(("card", 12)));
        assert_eq!(kind_of("GPI_ItemSpawner_PrintCooldown_Keycard_TEMPLATE"), Some(("card", 0)));
        assert_eq!(kind_of("GPI_ItemSpawner_PrintCooldown_Blade_01"), Some(("printer", 0)));
        assert_eq!(kind_of("Door_Relay_ContestedZone"), Some(("relaydoor", 0)));
        assert_eq!(kind_of("Light"), None);
    }

    /// A 10 m square room with one wall down the middle, floor at 4 m.
    #[test]
    fn a_room_is_a_floor_and_its_walls() {
        let q = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| [[a, b, c], [a, c, d]];
        let mut tris = q([0.0, 0.0, 4.0], [10.0, 0.0, 4.0], [10.0, 10.0, 4.0], [0.0, 10.0, 4.0]).to_vec();
        tris.extend(q([5.0, 0.0, 4.0], [5.0, 10.0, 4.0], [5.0, 10.0, 7.0], [5.0, 0.0, 7.0]));
        let found = Found { tris: tris.clone(), spots: vec![Spot { kind: "room".into(), level: 0, name: "Hub".into(), pos: [2.0, 2.0, 5.5], deck: 0 }] };
        assert_eq!(decks(&found), vec![4.0]);
        let d = draw(&tris, 4.0).unwrap();
        assert_eq!((d.x0, d.mpp, d.w, d.h), (-3.0, 0.1, 160, 160));
        assert!(draw(&tris, 20.0).is_none());
        // Round the end of the wall, not through it; and no way to a floor that isn't joined.
        let q2 = q([12.0, 0.0, 9.0], [16.0, 0.0, 9.0], [16.0, 4.0, 9.0], [12.0, 4.0, 9.0]);
        tris.truncate(2);
        tris.extend(q([5.0, 0.0, 4.0], [5.0, 8.0, 4.0], [5.0, 8.0, 7.0], [5.0, 0.0, 7.0]));
        tris.extend(q2);
        let spot = |kind: &str, pos| Spot { kind: kind.into(), level: 1, name: String::new(), pos, deck: 0 };
        let r = routes(&tris, &[spot("card", [2.0, 1.0, 5.0]), spot("carddoor", [8.0, 1.0, 5.0]), spot("relaydoor", [5.0, 9.0, 5.0]), spot("safe", [14.0, 2.0, 10.0])]);
        let r = r.iter().find(|r| (r.a, r.b) == (0, 1)).unwrap();
        assert!(r.m > 14.0 && r.m < 22.0 && r.path.iter().any(|p| p[1] > 8.0), "{r:?}");
        assert_eq!(r.gates, vec![2]);
    }

    #[test]
    fn a_deck_and_its_lines_reach_a_panel() {
        let q = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| [[a, b, c], [a, c, d]];
        let mut tris = q([0.0, 0.0, 4.0], [10.0, 0.0, 4.0], [10.0, 10.0, 4.0], [0.0, 10.0, 4.0]).to_vec();
        tris.extend(q([5.0, 0.0, 4.0], [5.0, 10.0, 4.0], [5.0, 10.0, 7.0], [5.0, 0.0, 7.0]));
        let d = draw(&tris, 4.0).unwrap();
        let b = deck_bytes(&d).unwrap();
        let (w, h) = (u16::from_le_bytes([b[0], b[1]]) as usize, u16::from_le_bytes([b[2], b[3]]) as usize);
        assert_eq!((w, h), (160, 160));
        let at = |y: usize| u32::from_le_bytes(b[16 + y * 4..20 + y * 4].try_into().unwrap()) as usize;
        let row = |y: usize| b[16 + (h + 1) * 4..][at(y)..at(y + 1)].iter().flat_map(|r| std::iter::repeat_n(r >> 6, (r & 63) as usize)).collect::<Vec<u8>>();
        assert!(row(0).is_empty());
        assert_eq!((row(80)[20], row(80)[40], row(80).iter().filter(|v| **v == 2).count()), (0, 1, 1));
        let spot = |kind: &str, level, name: &str, x| Spot { kind: kind.into(), level, name: name.into(), pos: [x, 1.0, 4.0], deck: 0 };
        let m = Map { version: 1, key: String::new(), decks: vec![d], spots: vec![spot("card", 1, "", 1.0), spot("carddoor", 1, "", 9.0), spot("room", 0, "Hub", 2.0)], routes: vec![Route { a: 0, b: 1, m: 8.0, path: vec![[1.0, 1.0, 4.0], [9.0, 1.0, 4.0]], gates: vec![] }] };
        let e = Entry { place: "Checkmate".into(), part: "Contested Zone".into(), group: "cz".into(), ..Default::default() };
        let t = map_lines(3, &e, &m, 0, 1, 0, None);
        // From where you stand, a step off the way.
        let u = map_lines(3, &e, &m, 0, -2, 1, Some(You { map: 3, pos: [5.0, 3.0, 4.0], age_s: 70 }));
        assert!(u.ends_with("Y\t5.0\t3.0\t0\t70\nR\t-2\t1\tYou\tCard door, level 1 - Hub\t6 m on foot\nP\t5.0\t3.0\t0\nP\t5.0\t1.0\t0\nP\t9.0\t1.0\t0\n"), "{u}");
        assert!(way_from(&m, [5.0, 30.0, 4.0], 1).is_none());
        assert!(t.starts_with("T\t3\t0\tCheckmate - Contested Zone\nZ\t4\nS\t0\tC\t1\t1\t1\t0\tCard printer, level 1 - Hub\n"), "{t}");
        assert!(t.contains("K\t1\t0\tCard door, level 1 - Hub\tNearest card: Hub, 8 m\n"), "{t}");
        assert!(t.ends_with("8 m on foot\nP\t9.0\t1.0\t0\nP\t1.0\t1.0\t0\n"), "{t}");
        let (l, near) = list_lines(&[Entry { place: "Orbituary".into(), group: "cz".into(), ..Default::default() }, e], &["checkmate".into()], None);
        assert_eq!(near, vec![1]);
        assert!(l.starts_with("L\t1\t1\tWhere you are\tCheckmate"), "{l}");
    }

    /// Development: MAPJSON=a map, OUT=folder [A=, B=]: the two pictures a panel gets, for the simulator's --pic.
    #[test]
    #[ignore]
    fn panel_pictures() {
        let env = |k: &str| std::env::var(k).ok();
        let m: Map = read(Path::new(&env("MAPJSON").unwrap())).unwrap();
        let n = |k| env(k).and_then(|v| v.parse().ok()).unwrap_or(-1i16);
        let deck = usize::try_from(n("DECK")).unwrap_or(0);
        let e = |place: &str, part: &str, group: &str| Entry { place: place.into(), part: part.into(), group: group.into(), ..Default::default() };
        let maps = [e("Checkmate", "Contested Zone", "cz"), e("Orbituary", "Contested Zone", "cz"), e("Ruin Station", "Ghost Arena", "cz"), e("", "Executive Hangar", "exec"), e("", "Checkmate", "pyro"), e("", "Starlight Service Station", "pyro"), e("", "QV Breaker Station", "nyx"), e("", "Sub-Level 02", "levski")];
        let pic = deck_bytes(&m.decks[deck]).unwrap();
        let t = format!("D\t1\n{}{}", map_lines(0, &maps[0], &m, deck, n("A"), n("B"), Some(You { map: 0, pos: [-36.0, 262.0, 0.0], age_s: 95 })), list_lines(&maps, &["Checkmate".into()], Some(0)).0);
        println!("deck {} bytes, lines {}", pic.len(), t.len());
        for (k, b) in [(12, pic), (13, t.into_bytes())] {
            let rev = rev_of(&b);
            let x: Vec<u8> = crate::planet::payloads(&words(k, rev, b)).iter().flat_map(|p| p[10..].to_vec()).collect();
            std::fs::write(Path::new(&env("OUT").unwrap()).join(format!("plan{k}.bin")), x).unwrap();
        }
    }

    /// A map turned a quarter and far out in space: a place in it comes back in its own metres.
    #[test]
    fn a_fix_lands_on_its_map() {
        let xf: M34 = [0.0, -1.0, 0.0, 6_448_258_165.0, 1.0, 0.0, 0.0, -3_813_503_915.0, 0.0, 0.0, 1.0, 5_883.0];
        let e = |b: f64, x: M34| Entry { at: vec![x], bounds: [-b, -b, -10.0, b, b, 10.0], ..Default::default() };
        let maps = [e(200.0, xf), e(50.0, xf), e(50.0, ID)];
        let fix = at(&xf, [12.0, -30.0, 1.5]);
        let (i, p) = place_you(&maps, fix, |_, _| None).unwrap();
        assert_eq!(i, 1);
        assert!((p[0] - 12.0).abs() < 0.01 && (p[1] + 30.0).abs() < 0.01 && (p[2] - 1.5).abs() < 0.01, "{p:?}");
        assert_eq!(place_you(&maps, fix, |i, _| (i == 0).then_some(0.0)).unwrap().0, 0, "the one with a floor there");
        assert!(place_you(&maps, at(&xf, [500.0, 0.0, 0.0]), |_, _| None).is_none());
    }

    /// Development: P4K=, GD=, FIXES="x y z;x y z", OUT=folder: which map each fix is in, and how far above its floor.
    #[test]
    #[ignore]
    fn real_fixes() {
        let p4k = std::path::PathBuf::from(std::env::var("P4K").unwrap());
        let gd: crate::gamedata::GameData = serde_json::from_slice(&std::fs::read(std::env::var("GD").unwrap()).unwrap()).unwrap();
        let dir = std::path::PathBuf::from(std::env::var("OUT").unwrap());
        let maps = index(&dir.join("roommaps"), &p4k, &gd.places).unwrap();
        println!("list {} bytes", std::fs::metadata(dir.join("roommaps/index.json")).unwrap().len());
        for q in std::env::var("FIXES").unwrap().split(';').filter_map(|l| numbers::<3>(&l.replace(' ', ","))) {
            let Some((i, p)) = place_you(&maps, q, |i, p| floor_under(&one(&dir, &p4k, &maps[i]).ok()?, p)) else { continue };
            let m = one(&dir, &p4k, &maps[i]).unwrap();
            println!("{} at {p:.1?}: {:?} above a floor, deck {:.1}", maps[i].id, floor_under(&m, p), m.decks[deck_at(&m, p[2])].z);
            let ways: Vec<String> = (0..m.spots.len()).filter(|&b| m.spots[b].kind != "ladder").map(|b| format!("{} {:?}", full_name(&m.spots, &m.spots[b]), way_from(&m, p, b).map(|r| r.m))).collect();
            println!("   {}", ways.join("; "));
        }
    }

    /// Development: P4K=path GD=gamedata.json MAP=id|list
    #[test]
    #[ignore]
    fn real_map() {
        let p4k = std::path::PathBuf::from(std::env::var("P4K").unwrap());
        let text = texts(&p4k).unwrap();
        let f = Files::open(&p4k).unwrap();
        let want = std::env::var("MAP").unwrap();
        let t = std::time::Instant::now();
        if want == "list" {
            let gd: crate::gamedata::GameData = serde_json::from_slice(&std::fs::read(std::env::var("GD").unwrap()).unwrap()).unwrap();
            for e in list(&f, &gd.places, &text) {
                println!("{} | {} | {} | {}", e.group, e.id, e.place, e.part);
            }
            println!("{:?}", t.elapsed());
            return;
        }
        for id in want.split(',') {
            let path = f.paths().find(|p| p.ends_with(&format!("/{id}.socpak"))).unwrap().clone();
            let t = std::time::Instant::now();
            let m = build(&f, &path, &text, "k").unwrap();
            println!("## {id} {:?}: {:?}", t.elapsed(), m.decks.iter().map(|d| (d.z, d.w, d.h, d.mpp, d.png.len())).collect::<Vec<_>>());
            println!("  {} routes, {} points", m.routes.len(), m.routes.iter().map(|r| r.path.len()).sum::<usize>());
            for r in &m.routes {
                let (a, b) = (&m.spots[r.a], &m.spots[r.b]);
                if a.kind == "card" && b.kind == "carddoor" {
                    println!("  card {:?} to door {}: {} m past {:?}", a.pos, b.level, r.m, r.gates);
                }
            }
            for s in &m.spots {
                if s.kind != "ladder" {
                    println!("  {}{} {:?} {:.0?} deck {}", s.kind, s.level, s.name, s.pos, s.deck);
                }
            }
            let size = serde_json::to_vec(&m).unwrap().len();
            println!("  {size} bytes");
            for (i, d) in m.decks.iter().enumerate() {
                let b = deck_bytes(d).unwrap();
                println!("  deck {i} for a panel: {} bytes, {} x {}", b.len(), u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
            }
            println!("  lines for a panel: {} bytes", map_lines(0, &Entry::default(), &m, 0, -1, -1, None).len());
            write(Path::new(&format!("{id}.map.json")), &m);
        }
    }
}
