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
use crate::station::{at, brushes, children, chunks, is_clutter, mul, norm, numbers, placed, stem, Files, Models, ID, M34};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

const VERSION: u32 = 1;
/// How far above a deck its walls are cut.
const CUT: f32 = 1.2;
/// Floors this near to each other (m) are one deck: ramps and sunken rooms belong to it.
const SAME_DECK: f32 = 2.6;
const MAX_PX: f32 = 1400.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Spot {
    /// "room", "lift", or what it is (see `kind_of`).
    pub kind: String,
    /// For cards and the doors that want them.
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
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    key: String,
    maps: Vec<Entry>,
}

/// What an entity of this class is on a map: its kind and level.
fn kind_of(class: &str) -> Option<(&'static str, u8)> {
    let c = class.to_lowercase();
    let level = || c.rsplit(|x: char| !x.is_ascii_digit()).find(|s| !s.is_empty()).and_then(|s| s.parse().ok()).unwrap_or(0);
    Some(match () {
        () if c.starts_with("door_chipreader_level") => ("carddoor", level()),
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
fn thin(p: &[[f32; 3]], off: f32) -> Vec<[f32; 3]> {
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
            Entry { id: stem(&path).to_owned(), place: home.get(&path).cloned().unwrap_or_else(|| if path.contains("keeger") { "Keeger".into() } else { String::new() }), part, group: group.into(), path }
        })
        .collect()
}

static WORK: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
    let key = format!("{}:{VERSION}", crate::rig::p4k_key(p4k));
    let file = dir.join("index.json");
    if let Some(i) = read::<Index>(&file).filter(|i| i.version == VERSION && i.key == key) {
        return Ok(i.maps);
    }
    let t = std::time::Instant::now();
    let maps = list(&Files::open(p4k)?, names, &texts(p4k)?);
    tracing::info!("{} places have a map of their insides, found in {:.1} s", maps.len(), t.elapsed().as_secs_f32());
    let i = Index { version: VERSION, key, maps };
    write(&file, &i);
    Ok(i.maps)
}

/// For the app: the list, or one map.
pub fn for_app(data_dir: &Path, id: Option<&str>) -> Result<serde_json::Value> {
    let p4k = crate::gamedata::p4k_path().ok_or_else(|| anyhow!("the game folder isn't known"))?;
    let gd = crate::gamedata::current().filter(|g| !g.places.is_empty()).ok_or_else(|| anyhow!("the game's files are still being read"))?;
    let dir = data_dir.join("roommaps");
    let _one = WORK.lock().unwrap_or_else(|e| e.into_inner());
    let maps = index(&dir, &p4k, &gd.places)?;
    let Some(id) = id else { return Ok(json!({"ok": true, "maps": maps})) };
    let e = maps.iter().find(|m| m.id == id).ok_or_else(|| anyhow!("no such map"))?;
    let key = format!("{}:{VERSION}", crate::rig::p4k_key(&p4k));
    let file = dir.join(format!("{}.json", e.id));
    let map = match read::<Map>(&file).filter(|m| m.version == VERSION && m.key == key) {
        Some(m) => m,
        None => {
            let m = build(&Files::open(&p4k)?, &norm(&e.path), &texts(&p4k)?, &key).with_context(|| format!("mapping {}", e.id))?;
            write(&file, &m);
            m
        }
    };
    Ok(json!({"ok": true, "map": e, "decks": map.decks, "spots": map.spots, "routes": map.routes}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_are_known_by_their_class() {
        assert_eq!(kind_of("Door_ChipReader_Level_2"), Some(("carddoor", 2)));
        assert_eq!(kind_of("GPI_ItemSpawner_PrintCooldown_Keycard_Level01"), Some(("card", 1)));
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
            write(Path::new(&format!("{id}.map.json")), &m);
        }
    }
}
