//! Space stations in lines, from the game's own files: the outside of the station you're at or
//! heading for, with its landing pads marked by size.
//!
//! Data.p4k keeps the 'verse as object containers (.socpak, small zips): a star system lists its
//! stations, a station the pieces it's put together from, and each piece the models placed in it
//! and where (its .soc). A child container that is a place in the star map carries that place's
//! record id, which says which station it is. Interiors, shops and lifts are left out.
//!
//! Built once per station and game build on the player's PC (up to a minute, on its own thread),
//! kept in StarScreen's folder (stations/) and never sent anywhere but to your own panels, as the
//! lines of hololines.rs: picture kind 9. w = lines, h = `hololines::REC` u16 each; the header's
//! floats: metres per model unit, the longest side in metres, the number of pads, `LAYOUT`. Then
//! `PAD` u16 per pad: x y z (i16 × 64), number (low byte) and size class (high), 0.

use crate::hololines::{REC, V3};
use crate::p4k::{Entry, Pak};
use crate::planet::PlanetTex;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const VERSION: u32 = 2;
pub const PAD: usize = 5;
pub const LAYOUT: f32 = 1.0;
/// Triangles a station may have before its smaller pieces are left out.
const MAX_TRIS: usize = 700_000;
/// Lines for the rock a station is built into.
const ROCK_LINES: usize = 700;

/// Rotation and scale (rows), then the position.
pub(crate) type M34 = [f64; 12];
pub(crate) const ID: M34 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

pub(crate) fn mul(a: &M34, b: &M34) -> M34 {
    let mut o = [0.0; 12];
    for r in 0..3 {
        for c in 0..4 {
            o[r * 4 + c] = (0..3).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum::<f64>() + if c == 3 { a[r * 4 + 3] } else { 0.0 };
        }
    }
    o
}
pub(crate) fn at(m: &M34, p: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|r| m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3])
}
/// A quaternion (w x y z) and a position.
pub(crate) fn placed(q: [f64; 4], p: [f64; 3]) -> M34 {
    let n = q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
    let [w, x, y, z] = q.map(|v| v / n);
    [
        1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y), p[0],
        2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x), p[1],
        2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y), p[2],
    ]
}
pub(crate) fn numbers<const N: usize>(s: &str) -> Option<[f64; N]> {
    let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    v.try_into().ok()
}

// ---------------------------------------------------------------- the files

pub struct Files {
    p4k: PathBuf,
    index: HashMap<String, Entry>,
}

impl Files {
    pub fn open(p4k: &Path) -> Result<Files> {
        let index = crate::p4k::index(p4k, |n| {
            (n.starts_with("data/objectcontainers/pu/") || n.starts_with("data/objectcontainers/setup/")) && n.ends_with(".socpak") || n.starts_with("data/objects/") && (n[13..].starts_with("spaceships/derelicts/") || !["spaceships/", "characters/", "vehicles/", "animals/", "fps_weapons/", "planet/"].iter().any(|w| n[13..].starts_with(w))) && (n.ends_with(".cgf") || n.ends_with(".cgfm") || n.ends_with(".cga") || n.ends_with(".cgam"))
        })?;
        Ok(Files { p4k: p4k.to_path_buf(), index })
    }
    fn get(&self, path: &str) -> Option<Vec<u8>> {
        crate::p4k::read(&self.p4k, self.index.get(path)?).ok()
    }
    pub(crate) fn paths(&self) -> impl Iterator<Item = &String> {
        self.index.keys()
    }
    pub(crate) fn pak(&self, path: &str) -> Option<Pak> {
        Pak::open(self.get(path)?).ok()
    }
}

/// "Data\Objects\x.cgf" and "objects/x.cgf" to the archive's own spelling.
pub(crate) fn norm(p: &str) -> String {
    let p = p.replace('\\', "/").replace("//", "/").to_lowercase();
    if p.starts_with("data/") { p } else { format!("data/{p}") }
}
/// "data/…/rs_ext_x.socpak" -> "rs_ext_x".
pub(crate) fn stem(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path).trim_end_matches(".socpak")
}

pub(crate) struct Child {
    pub path: String,
    record: String,
    pub xf: M34,
}

/// The containers a container is put together from.
pub(crate) fn children(pak: &Pak, path: &str) -> Vec<Child> {
    let Some(x) = pak.get(&format!("{}.xml", stem(path))) else { return Vec::new() };
    let x = String::from_utf8_lossy(&x);
    x.split("<Child ")
        .skip(1)
        .filter_map(|c| {
            let tag = &c[..c.find('>')?];
            let a = |k: &str| {
                let i = tag.find(&format!(" {k}=\"")).map(|i| i + 1).or_else(|| tag.starts_with(&format!("{k}=\"")).then_some(0))?;
                let v = &tag[i + k.len() + 2..];
                Some(&v[..v.find('"')?])
            };
            let path = norm(a("name")?);
            path.ends_with(".socpak").then(|| Child {
                path,
                record: a("starMapRecord").unwrap_or("").to_lowercase(),
                xf: placed(a("rot").and_then(numbers).unwrap_or([1.0, 0.0, 0.0, 0.0]), a("pos").and_then(numbers).unwrap_or([0.0; 3])),
            })
        })
        .collect()
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes(x.try_into().unwrap()))
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()))
}
fn f64_at(b: &[u8], o: usize) -> f64 {
    b.get(o..o + 8).map_or(0.0, |x| f64::from_le_bytes(x.try_into().unwrap()))
}

/// A .soc's chunks of one kind.
pub(crate) fn chunks(soc: &[u8], kind: u16) -> Vec<&[u8]> {
    if soc.get(..4) != Some(b"CrCh") {
        return Vec::new();
    }
    let (n, tbl) = (u32_at(soc, 8) as usize, u32_at(soc, 12) as usize);
    (0..n.min(64))
        .filter(|i| u16_at(soc, tbl + i * 16) == kind)
        .filter_map(|i| {
            let (size, off) = (u32_at(soc, tbl + i * 16 + 8) as usize, u32_at(soc, tbl + i * 16 + 12) as usize);
            soc.get(off..off.checked_add(size)?)
        })
        .collect()
}

/// A model placed in a container: which, where, and the longest side of the box it fills.
pub(crate) struct Brush {
    pub model: String,
    pub xf: M34,
    /// The middle of that box, and half its sides.
    mid: [f64; 3],
    half: [f64; 3],
    pub size: f64,
}

/// The models placed in a .soc: a table of names (256 bytes each), then an entry per object. Only
/// the brushes (type 1) are wanted; other kinds have lengths of their own and are stepped over.
pub(crate) fn brushes(soc: &[u8]) -> Vec<Brush> {
    let mut out = Vec::new();
    for b in chunks(soc, 0x10) {
        let n = u32_at(b, 4) as usize;
        if n > 100_000 || 8 + n * 256 > b.len() {
            continue;
        }
        let mut p = 8 + n * 256;
        p += 4 + 256 * (u16_at(b, p) as usize + u16_at(b, p + 2) as usize) + 32;
        let is_brush = |p: usize| {
            u32_at(b, p) == 1 && (u16_at(b, p + 60) as usize) < n && (0..3).all(|k| {
                let (lo, hi) = (f64_at(b, p + 4 + k * 8), f64_at(b, p + 28 + k * 8));
                lo <= hi && lo.abs() < 1e7 && hi.abs() < 1e7 && (0..12).all(|i| f64_at(b, p + 64 + i * 8).abs() < 1e7)
            })
        };
        while p + 208 <= b.len() {
            if !is_brush(p) {
                p += if u32_at(b, p) == 16 { 136 } else { 4 };
                continue;
            }
            let k = u16_at(b, p + 60) as usize;
            if k < n {
                let name = &b[8 + k * 256..8 + (k + 1) * 256];
                let end = name.iter().position(|c| *c == 0).unwrap_or(256);
                out.push(Brush {
                    model: norm(&String::from_utf8_lossy(&name[..end])),
                    xf: std::array::from_fn(|i| f64_at(b, p + 64 + i * 8)),
                    mid: std::array::from_fn(|k| (f64_at(b, p + 4 + k * 8) + f64_at(b, p + 28 + k * 8)) / 2.0),
                    half: std::array::from_fn(|k| (f64_at(b, p + 28 + k * 8) - f64_at(b, p + 4 + k * 8)) / 2.0),
                    size: (0..3).map(|k| f64_at(b, p + 28 + k * 8) - f64_at(b, p + 4 + k * 8)).fold(0.0, f64::max),
                });
            }
            p += 208;
        }
    }
    out
}

/// A landing pad: where, its number (0: it has none) and the game's size class.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pad {
    pub pos: [f64; 3],
    pub number: u8,
    pub class: u8,
}

/// "LandingArea_006" -> 6: the number painted on it. Stanton's pads have names, not numbers.
fn pad_number(name: &str) -> u8 {
    name.strip_prefix("LandingArea_").and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// The pads of a container that a player can be given (not the ones kept for traffic and security).
fn pads(pak: &Pak, path: &str, soc: &[u8]) -> Vec<Pad> {
    let s = stem(path);
    let Some(meta) = pak.get(&format!("{s}/metadata/landingarea.xml")).and_then(|b| crate::scfiles::cryxml(&b).ok()) else { return Vec::new() };
    let mut placed_at: HashMap<String, [f64; 3]> = HashMap::new();
    for x in chunks(soc, 0x4).iter().filter_map(|b| crate::scfiles::cryxml(b).ok()) {
        let mut all = Vec::new();
        x.walk(&mut all);
        for n in all {
            if let (Some(id), Some(p)) = (n.attr("EntityCryGUID").or_else(|| n.attr("CryGUID")).or_else(|| n.attr("Guid")), n.attr("Pos").and_then(numbers)) {
                placed_at.insert(id.to_owned(), p);
            }
        }
    }
    meta.kids
        .iter()
        .filter(|n| n.attr("AIOnly") != Some("1") && n.attr("enabled") != Some("0") && n.attr("allowSpaceships") != Some("0"))
        .filter_map(|n| {
            Some(Pad {
                pos: *placed_at.get(n.attr("CryGUID")?)?,
                number: pad_number(n.attr("Name")?),
                class: n.attr("shipDockingClass").and_then(|c| c.parse().ok()).unwrap_or(0),
            })
        })
        .collect()
}

// ---------------------------------------------------------------- which stations there are

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Place {
    /// The star map record's id.
    pub record: String,
    pub path: String,
}

fn is_station(path: &str) -> bool {
    (path.contains("/station/") || path.contains("/asteroid_base/") || path.ends_with("/levski_all.socpak")) && !path.contains("/int/")
}

/// Every station of the star systems, by star map record.
pub fn list(f: &Files) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    let mut seen = HashSet::new();
    let mut todo: Vec<(String, u32)> = f
        .index
        .keys()
        .filter(|k| k.starts_with("data/objectcontainers/pu/system/") && k.ends_with("system.socpak"))
        .map(|k| (k.clone(), 0))
        .collect();
    todo.sort();
    while let Some((path, depth)) = todo.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some(pak) = f.pak(&path) else { continue };
        for c in children(&pak, &path) {
            if is_station(&c.path) {
                if !c.record.is_empty() && f.index.contains_key(&c.path) {
                    // (Written byte-swapped here, as contract ids are in the log.)
                    out.push(Place { record: crate::gamedata::contract_key(&c.record), path: c.path });
                }
            } else if depth < 4 && c.path.contains("/pu/system/") && !["/outpost/", "/derelict/", "gascloud", "childcloud", "/cave"].iter().any(|w| c.path.contains(w)) {
                todo.push((c.path, depth + 1));
            }
        }
    }
    out.sort_by(|a, b| a.record.cmp(&b.record));
    out.dedup_by(|a, b| a.record == b.record);
    out
}

// ---------------------------------------------------------------- building one

/// Pieces of a station you don't see from outside, or that aren't part of it.
fn inside(path: &str) -> bool {
    let p = path.split("objectcontainers/").nth(1).unwrap_or(path);
    ["/int/", "_int_", "/reststop_entry/", "/reststop_habs/", "/reststop_comm/", "/reststop_refin/", "/reststop_cargo/", "/reststop_opendungeon/", "/reststop_int/", "/rooms/", "interior", "/shop", "/setup/", "elev", "/hab/", "visarea", "/props/", "lightgroup", "/medical", "transit", "/flair", "wpn_pltfrm", "secdock", "gascloud", "spawncloset"].iter().any(|w| p.contains(w))
}
fn is_rock(model: &str) -> bool {
    model.contains("/asteroid") || model.contains("rockcover")
}
pub(crate) fn is_clutter(model: &str) -> bool {
    ["/light/", "_light_", "decal", "/signage/", "/debris/", "railing", "fog", "nebula", "volume", "_proxy"].iter().any(|w| model.contains(w))
}

#[derive(Default)]
struct Parts {
    brushes: Vec<(Brush, bool)>,
    pads: Vec<Pad>,
}

/// How far a container's boxes are from its pieces. The boxes were written where the artist had the
/// container open, which can be 100 km from where its pieces are placed: measured on the biggest few.
pub(crate) fn box_shift(list: &[Brush], models: &mut Models) -> [f64; 3] {
    let mut by_size: Vec<&Brush> = list.iter().filter(|b| !is_clutter(&b.model)).collect();
    by_size.sort_by(|a, b| b.size.total_cmp(&a.size));
    let mut off: Vec<[f64; 3]> = Vec::new();
    for b in by_size.into_iter().take(12) {
        let m = models.get(&b.model, 4);
        if m.is_empty() {
            continue;
        }
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for v in m.iter().flatten() {
            let q = at(&b.xf, v.map(f64::from));
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        off.push(std::array::from_fn(|k| b.mid[k] - (lo[k] + hi[k]) / 2.0));
        if off.len() == 5 {
            break;
        }
    }
    if off.is_empty() {
        return [0.0; 3];
    }
    std::array::from_fn(|k| {
        let mut v: Vec<f64> = off.iter().map(|o| o[k]).collect();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    })
}

fn gather(models: &mut Models, path: &str, xf: &M34, depth: u32, out: &mut Parts) {
    let f = models.f;
    let Some(pak) = f.pak(path) else { return };
    if let Some(soc) = pak.get(&format!("{}.soc", stem(path))) {
        let mut list = brushes(&soc);
        let shift = box_shift(&list, models);
        for b in &mut list {
            b.mid = std::array::from_fn(|k| b.mid[k] - shift[k]);
        }
        for b in list {
            if b.size < 3.0 || is_clutter(&b.model) {
                continue;
            }
            let rock = is_rock(&b.model);
            out.brushes.push((Brush { xf: mul(xf, &b.xf), mid: at(xf, b.mid), half: std::array::from_fn(|r| (0..3).map(|k| (xf[r * 4 + k] * b.half[k]).abs()).sum()), ..b }, rock));
        }
        for p in pads(&pak, path, &soc) {
            out.pads.push(Pad { pos: at(xf, p.pos), ..p });
        }
    }
    if depth < 8 {
        for c in children(&pak, path) {
            if !inside(&c.path) {
                gather(models, &c.path, &mul(xf, &c.xf), depth + 1, out);
            }
        }
    }
}

/// A model's triangles in its own space, from the level of detail wanted (0 the finest).
pub(crate) struct Models<'a> {
    pub f: &'a Files,
    got: HashMap<(String, u8), Arc<Vec<[V3; 3]>>>,
}
impl<'a> Models<'a> {
    pub fn new(f: &'a Files) -> Models<'a> {
        Models { f, got: HashMap::new() }
    }
    pub fn get(&mut self, model: &str, lod: u8) -> Arc<Vec<[V3; 3]>> {
        if let Some(m) = self.got.get(&(model.to_owned(), lod)) {
            return Arc::clone(m);
        }
        let m = Arc::new(self.read(model, lod).unwrap_or_default());
        self.got.insert((model.to_owned(), lod), Arc::clone(&m));
        m
    }
    fn read(&self, model: &str, lod: u8) -> Option<Vec<[V3; 3]>> {
        let (st, ext) = model.rsplit_once('.')?;
        let base = self.f.get(model)?;
        // The level asked for, else the nearest coarser one's finer neighbour, down to the model.
        let mesh = (0..=lod)
            .rev()
            .map(|l| if l == 0 { format!("{st}.{ext}m") } else { format!("{st}_lod{l}.{ext}m") })
            .find_map(|p| crate::scfiles::mesh(&self.f.get(&p)?).ok().filter(|m| !m.tri.is_empty()))
            .or_else(|| crate::scfiles::mesh(&base).ok())?;
        let nodes = crate::scfiles::nodes(&base).unwrap_or_default();
        let world = |mut i: usize, v: V3| {
            let mut v = v;
            for _ in 0..32 {
                let n = &nodes[i];
                let r = crate::scfiles::qrot(n.q, v);
                v = [r[0] + n.p[0], r[1] + n.p[1], r[2] + n.p[2]];
                match usize::try_from(n.parent) {
                    Ok(p) if p < nodes.len() && p != i => i = p,
                    _ => break,
                }
            }
            v
        };
        let of: HashMap<i32, usize> = nodes.iter().enumerate().map(|(i, n)| (n.obj, i)).collect();
        Some(
            mesh.tri
                .iter()
                .map(|(t, o)| {
                    let n = of.get(o).copied();
                    t.map(|k| {
                        let v = mesh.pos[k as usize];
                        n.map_or(v, |i| world(i, v))
                    })
                })
                .collect(),
        )
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Station {
    pub version: u32,
    pub key: String,
    pub path: String,
    /// `hololines::REC` u16 each.
    pub lines: Vec<u16>,
    pub pads: Vec<Pad>,
    /// Metres per model unit, and the longest side in metres.
    pub unit_m: f32,
    pub size_m: f32,
}

/// The trim that means "just round the pads".
const CLOSE: f64 = 0.3;

/// The box round the station itself: where nearly all that's built is, near its pads. A mast can be
/// several times as long as the station is wide (it runs off the picture), and asteroids, buoys and
/// gun platforms can lie many km off.
fn extent(p: &Parts, trim: f64) -> Option<([f64; 3], [f64; 3])> {
    // Built things, else (a base in a rock) everything.
    let mut all: Vec<&Brush> = p.brushes.iter().filter(|b| !b.1).map(|b| &b.0).collect();
    if all.len() < 8 {
        all = p.brushes.iter().map(|b| &b.0).collect();
    }
    if !p.pads.is_empty() {
        let home: [f64; 3] = std::array::from_fn(|k| p.pads.iter().map(|q| q.pos[k]).sum::<f64>() / p.pads.len() as f64);
        let near: Vec<&Brush> = all.iter().filter(|b| (0..3).all(|k| (b.mid[k] - home[k]).abs() < 4000.0)).copied().collect();
        if !near.is_empty() {
            all = near;
        }
    }
    if all.is_empty() {
        return None;
    }
    // The biggest body of pieces that touch (nearly), and whatever holds a pad.
    let touch = |a: &Brush, b: &Brush| (0..3).all(|k| (a.mid[k] - b.mid[k]).abs() - a.half[k] - b.half[k] < 40.0);
    let mut body = vec![usize::MAX; all.len()];
    let mut weight: Vec<f64> = Vec::new();
    for s in 0..all.len() {
        if body[s] != usize::MAX {
            continue;
        }
        let id = weight.len();
        weight.push(0.0);
        body[s] = id;
        let mut todo = vec![s];
        while let Some(i) = todo.pop() {
            weight[id] += all[i].size.min(200.0);
            for j in 0..all.len() {
                if body[j] == usize::MAX && touch(all[i], all[j]) {
                    body[j] = id;
                    todo.push(j);
                }
            }
        }
    }
    let main = (0..weight.len()).max_by(|&a, &b| weight[a].total_cmp(&weight[b]))?;
    let holds: HashSet<usize> = (0..all.len()).filter(|&i| p.pads.iter().any(|q| (0..3).all(|k| (q.pos[k] - all[i].mid[k]).abs() < all[i].half[k] + 40.0))).map(|i| body[i]).collect();
    let all: Vec<&Brush> = all.iter().zip(&body).filter(|(_, b)| **b == main || holds.contains(b)).map(|x| *x.0).collect();
    let (mut lo, mut hi) = ([0.0; 3], [0.0; 3]);
    for k in 0..3 {
        // By size: a ring counts for more than the pipes round its door.
        let mut v: Vec<(f64, f64)> = all.iter().map(|b| (b.mid[k], b.size.min(200.0))).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let total: f64 = v.iter().map(|x| x.1).sum();
        let at = |share: f64| {
            let mut sum = 0.0;
            v.iter().find(|x| { sum += x.1; sum >= total * share }).unwrap_or(&v[v.len() - 1]).0
        };
        lo[k] = at(trim);
        hi[k] = at(1.0 - trim);
    }
    // The closest look of all: the kilometre or so round the pads (else round the middle).
    if trim >= CLOSE {
        let mid: [f64; 3] = std::array::from_fn(|k| if p.pads.is_empty() { (lo[k] + hi[k]) / 2.0 } else { p.pads.iter().map(|q| q.pos[k]).sum::<f64>() / p.pads.len() as f64 });
        (lo, hi) = (mid.map(|x| x - 900.0), mid.map(|x| x + 900.0));
    }
    let room = (0..3).map(|k| hi[k] - lo[k]).fold(80.0, f64::max);
    for k in 0..3 {
        lo[k] -= room * 0.08;
        hi[k] += room * 0.08;
    }
    // (Pads kilometres off belong to something else.)
    let (l0, h0, reach) = (lo, hi, room.max(1500.0));
    for q in p.pads.iter().filter(|q| (0..3).all(|k| q.pos[k] > l0[k] - reach && q.pos[k] < h0[k] + reach)) {
        for k in 0..3 {
            lo[k] = lo[k].min(q.pos[k] - 40.0);
            hi[k] = hi[k].max(q.pos[k] + 40.0);
        }
    }
    Some((lo, hi))
}

pub fn build(f: &Files, path: &str, key: &str) -> Result<Station> {
    let mut parts = Parts::default();
    let mut models = Models { f, got: HashMap::new() };
    gather(&mut models, path, &ID, 0, &mut parts);
    let mut best: Option<Station> = None;
    // Some stations trail long bare arms and arcs: with too little to see, a closer look.
    for trim in [0.05, 0.13, 0.22, CLOSE] {
        let Ok(s) = frame(&parts, &mut models, trim, path, key) else { continue };
        let enough = s.lines.len() / REC >= 2500;
        if best.as_ref().is_none_or(|b| s.lines.len() > b.lines.len()) {
            best = Some(s);
        }
        if enough {
            break;
        }
    }
    best.ok_or_else(|| anyhow!("nothing to draw in {path}"))
}

fn frame(parts: &Parts, models: &mut Models, trim: f64, path: &str, key: &str) -> Result<Station> {
    let (lo, hi) = extent(parts, trim).ok_or_else(|| anyhow!("nothing to draw in {path}"))?;
    let room = (0..3).map(|k| hi[k] - lo[k]).fold(1.0, f64::max);
    // Rocks the station sits in stay, cut off a little way round it; others drift out of the picture.
    let (lo, hi) = (lo.map(|x| x - room * 0.04), hi.map(|x| x + room * 0.04));
    let mut brushes: Vec<&(Brush, bool)> = parts.brushes.iter().filter(|(b, rock)| {
        let within = (0..3).all(|k| b.mid[k] + b.half[k] >= lo[k] && b.mid[k] - b.half[k] <= hi[k]);
        // Under a pixel or so on a panel: 1.2 units of 254.
        within && b.size > room * if *rock { 0.05 } else { 0.003 }
    }).collect();
    brushes.sort_by(|a, b| b.0.size.total_cmp(&a.0.size));
    let mut metres: Vec<([[f64; 3]; 3], bool)> = Vec::new();
    for (b, rock) in brushes.iter().copied() {
        let share = b.size / room;
        let lod = if *rock { 4 } else if share > 0.3 { 1 } else if share > 0.06 { 2 } else if share > 0.02 { 3 } else { 4 };
        let m = models.get(&b.model, lod);
        #[cfg(test)]
        if m.is_empty() && std::env::var("WHY").is_ok() {
            let raw = models.f.get(&b.model);
            let (st, ext) = b.model.rsplit_once('.').unwrap_or_default();
            let m = models.f.get(&format!("{st}.{ext}m"));
            println!("EMPTY {:.0} m {} in index {} raw {:?} m {:?} mesh {:?}", b.size, b.model, models.f.index.contains_key(&b.model), raw.as_ref().map(Vec::len), m.as_ref().map(Vec::len), m.or(raw).map(|x| crate::scfiles::mesh(&x).map(|m| m.tri.len()).map_err(|e| e.to_string())));
        }
        if metres.len() + m.len() > MAX_TRIS {
            continue;
        }
        for t in m.iter() {
            let q = t.map(|v| at(&b.xf, v.map(f64::from)));
            // Rock is cut off a little way round the station; the rest runs on to the picture's edge.
            let in_box = |v: &[f64; 3]| (0..3).all(|k| v[k] >= lo[k] && v[k] <= hi[k]);
            if if *rock { q.iter().all(in_box) } else { (0..3).all(|k| q.iter().any(|v| v[k] >= lo[k]) && q.iter().any(|v| v[k] <= hi[k])) } {
                metres.push((q, *rock));
            }
        }
    }
    tracing::debug!("{path}: {} pieces, {} triangles, {room:.0} m", brushes.len(), metres.len());
    #[cfg(test)]
    println!("{} pieces, {} triangles ({} rock), {room:.0} m", brushes.len(), metres.len(), metres.iter().filter(|t| t.1).count());
    if metres.is_empty() {
        bail!("no models for {path}");
    }
    let room = (0..3).map(|k| hi[k] - lo[k]).fold(1.0, f64::max);
    let c: [f64; 3] = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
    let scale = 254.0 / room;
    let to_panel = |p: [f64; 3]| {
        let q: [f64; 3] = std::array::from_fn(|k| (p[k] - c[k]) * scale);
        [q[0] as f32, q[2] as f32, -q[1] as f32]
    };
    let tris: Vec<([V3; 3], bool)> = metres.into_iter().map(|(t, r)| (t.map(to_panel), r)).collect();
    // Weld, then the lines, as for a ship. Rock counts for less than what's built on it.
    let mut weld: HashMap<[i32; 3], u32> = HashMap::new();
    let mut pos: Vec<V3> = Vec::new();
    let (mut tri, mut rock) = (Vec::with_capacity(tris.len()), Vec::with_capacity(tris.len()));
    for (t, r) in &tris {
        let k = t.map(|v| {
            *weld.entry(v.map(|x| (x / 0.03).round() as i32)).or_insert_with(|| {
                pos.push(v);
                pos.len() as u32 - 1
            })
        });
        if k[0] != k[1] && k[1] != k[2] && k[0] != k[2] {
            tri.push(k);
            rock.push(*r);
        }
    }
    let (seen, dirs) = crate::holo::exposure(&pos, &tri);
    #[cfg(test)]
    println!("{} seen of {}", seen.iter().filter(|s| **s > 0).count(), tri.len());
    // Everything hides what's behind it, but rock gets only a few faint lines: it would scribble
    // over the station it holds.
    let expo = |of_rock: bool| -> Vec<f32> { seen.iter().zip(&rock).map(|(&s, &r)| if r == of_rock { s as f32 / dirs.max(1) as f32 } else { 0.0 }).collect() };
    let part = vec![0; tri.len()];
    let mut lines = crate::hololines::build(&pos, &tri, &part, &expo(false), crate::hololines::BUDGET, 0.9);
    // What runs past the edge is left out, piece by piece.
    let on = |l: &[u16]| l[..6].iter().all(|v| (*v as i16).unsigned_abs() <= 150 * 64);
    lines = lines.chunks_exact(REC).filter(|l| on(l)).flatten().copied().collect();
    let mut stone = crate::hololines::build(&pos, &tri, &part, &expo(true), ROCK_LINES, 3.0);
    for l in stone.chunks_exact_mut(REC) {
        l[6] = l[6] / 3 & 0xFC | 1;
    }
    lines.truncate((crate::hololines::BUDGET * REC).saturating_sub(stone.len()));
    lines.extend(stone);
    let mut pads: Vec<Pad> = parts.pads.iter().map(|p| Pad { pos: to_panel(p.pos).map(f64::from), ..*p }).filter(|p| p.pos.iter().all(|x| x.abs() < 150.0)).collect();
    number(&mut pads);
    Ok(Station { version: VERSION, key: key.to_owned(), path: path.to_owned(), lines, pads, unit_m: (1.0 / scale) as f32, size_m: room as f32 })
}

/// Pads without a painted number are counted round the station within their size, so two of a size
/// can be told apart; the ones with a number keep it.
fn number(pads: &mut [Pad]) {
    pads.sort_by(|a, b| (a.number, a.class).cmp(&(b.number, b.class)).then(a.pos[2].atan2(a.pos[0]).total_cmp(&b.pos[2].atan2(b.pos[0]))));
}

/// The size a pad takes, as the game's size classes run ("Pad_SmlB" is class 3, "Pad_MedB" 4).
pub fn size_letter(class: u8) -> &'static str {
    match class {
        0..=1 => "XXS",
        2 => "XS",
        3 => "S",
        4 => "M",
        5 => "L",
        _ => "XL",
    }
}

pub fn picture(s: &Station, rev: i32) -> PlanetTex {
    let n = s.lines.len() / REC;
    let mut px = s.lines[..n * REC].to_vec();
    let pads = &s.pads[..s.pads.len().min(40)];
    for p in pads {
        px.extend(p.pos.map(|x| ((x * 64.0).round().clamp(-32767.0, 32767.0) as i16) as u16));
        px.push(u16::from(p.number) | u16::from(p.class) << 8);
        px.push(0);
    }
    PlanetTex { kind: 9, rev, w: n as u16, h: REC as u16, lat0: s.unit_m, lon0: s.size_m, dlat: pads.len() as f32, dlon: LAYOUT, px: Arc::new(px) }
}

// ---------------------------------------------------------------- the one to show

/// Where the player is or is going, as the game names it: record names and display names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub ids: Vec<String>,
    pub names: Vec<String>,
}

/// The station's name and its picture.
type Shown = Arc<Mutex<Option<(String, Arc<PlanetTex>)>>>;

pub struct Service {
    tx: std::sync::mpsc::Sender<Ask>,
    pub shown: Shown,
    asked: Ask,
}

/// "StarMapObject.Stanton4_Tressler" -> "stanton4tressler".
fn plain(s: &str) -> String {
    s.rsplit('.').next().unwrap_or(s).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Which of the stations is meant, and what the game calls it.
fn pick<'a>(ask: &Ask, all: &'a [Place], names: &HashMap<String, (String, String)>) -> Option<(&'a Place, String)> {
    let ids: Vec<String> = ask.ids.iter().map(|i| plain(i)).filter(|i| !i.is_empty()).collect();
    let said: Vec<String> = ask.names.iter().map(|n| plain(n)).filter(|n| !n.is_empty()).collect();
    let find = |by: &dyn Fn(&(String, String)) -> bool| all.iter().find_map(|p| names.get(&p.record).filter(|n| by(n)).map(|n| (p, n.1.clone())));
    find(&|n| ids.contains(&plain(&n.0))).or_else(|| find(&|n| said.contains(&plain(&n.1))))
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    key: String,
    places: Vec<Place>,
}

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

/// Finds and, the first time, builds the station asked for. None: it isn't one.
fn fetch(dir: &Path, p4k: &Path, names: &HashMap<String, (String, String)>, ask: &Ask) -> Result<Option<(String, Station)>> {
    let key = format!("{}:{VERSION}", crate::rig::p4k_key(p4k));
    let mut files: Option<Files> = None;
    let list_file = dir.join("index.json");
    let index = match read::<Index>(&list_file).filter(|i| i.key == key && i.version == VERSION) {
        Some(i) => i,
        None => {
            let f = Files::open(p4k)?;
            let i = Index { version: VERSION, key: key.clone(), places: list(&f) };
            tracing::info!("{} stations in the game's files", i.places.len());
            write(&list_file, &i);
            files = Some(f);
            i
        }
    };
    let Some((place, label)) = pick(ask, &index.places, names) else { return Ok(None) };
    let file = dir.join(format!("{}.json", stem(&place.path)));
    if let Some(s) = read::<Station>(&file).filter(|s| s.key == key && s.version == VERSION && s.path == place.path) {
        return Ok(Some((label, s)));
    }
    let t = std::time::Instant::now();
    let f = match files {
        Some(f) => f,
        None => Files::open(p4k)?,
    };
    let s = build(&f, &place.path, &key).with_context(|| format!("drawing {label}"))?;
    tracing::info!("station ready in {:.1} s: {label}, {} lines, {} pads", t.elapsed().as_secs_f32(), s.lines.len() / REC, s.pads.len());
    write(&file, &s);
    Ok(Some((label, s)))
}

impl Service {
    pub fn start(data_dir: &Path) -> Service {
        let (tx, rx) = std::sync::mpsc::channel::<Ask>();
        let shown: Shown = Arc::default();
        let (out, dir) = (Arc::clone(&shown), data_dir.join("stations"));
        std::thread::spawn(move || {
            let mut rev = 0i32;
            while let Ok(mut ask) = rx.recv() {
                loop {
                    // Only where you are now matters.
                    while let Ok(a) = rx.try_recv() {
                        ask = a;
                    }
                    let (Some(gd), Some(p4k)) = (crate::gamedata::current().filter(|g| !g.places.is_empty()), crate::gamedata::p4k_path()) else {
                        // The game's data is still being read: again in a while.
                        match rx.recv_timeout(std::time::Duration::from_secs(5)) {
                            Ok(a) => ask = a,
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                            Err(_) => {}
                        }
                        continue;
                    };
                    let got = fetch(&dir, &p4k, &gd.places, &ask).unwrap_or_else(|e| {
                        tracing::warn!("stations: {e:#}");
                        None
                    });
                    rev = rev.wrapping_add(1).max(1);
                    *out.lock().expect("station") = got.map(|(label, s)| (label, Arc::new(picture(&s, rev))));
                    break;
                }
            }
        });
        Service { tx, shown, asked: Ask::default() }
    }

    /// Call each time round with where you are (or are travelling to).
    pub fn ask(&mut self, ask: Ask) {
        if ask == self.asked {
            return;
        }
        // Another place: the old station goes at once, not when the new one's ready.
        *self.shown.lock().expect("station") = None;
        self.asked = ask.clone();
        if !(ask.ids.is_empty() && ask.names.is_empty()) {
            let _ = self.tx.send(ask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_station_you_are_at_is_found_by_record_or_name() {
        let all = [Place { record: "aa".into(), path: "data/x/rs_ext_mic-leo1.socpak".into() }, Place { record: "bb".into(), path: "data/x/rs_asmbl_keeger_02.socpak".into() }];
        let names = HashMap::from([("aa".to_owned(), ("StarMapObject.RR_MIC_LEO".to_owned(), "Port Tressler".to_owned())), ("bb".to_owned(), ("StarMapObject.PSS_Delta".to_owned(), "People's Service Station Delta".to_owned()))]);
        let by = |id: &str, name: &str| pick(&Ask { ids: vec![id.into()], names: vec![name.into()] }, &all, &names).map(|x| x.1);
        assert_eq!(by("RR_MIC_LEO", "Hafen Tressler").as_deref(), Some("Port Tressler"), "any language");
        assert_eq!(by("", "People's Service Station Delta").as_deref(), Some("People's Service Station Delta"));
        assert_eq!(by("Stanton4", "microTech"), None);
        assert_eq!(by("", ""), None);
    }

    #[test]
    fn placing_pieces() {
        // A quarter turn about the vertical, then moved.
        let m = placed([std::f64::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f64::consts::FRAC_1_SQRT_2], [10.0, 0.0, 5.0]);
        let p = at(&m, [1.0, 0.0, 0.0]);
        assert!((p[0] - 10.0).abs() < 1e-9 && (p[1] - 1.0).abs() < 1e-9 && (p[2] - 5.0).abs() < 1e-9, "{p:?}");
        let q = at(&mul(&m, &m), [1.0, 0.0, 0.0]);
        assert!(q.iter().zip(at(&m, p)).all(|(a, b)| (a - b).abs() < 1e-9));
        assert_eq!((pad_number("LandingArea_006"), pad_number("[PROC]LandingArea_Pad_MedB-001"), size_letter(3), size_letter(5)), (6, 0, "S", "L"));
    }

    #[test]
    fn a_picture_carries_the_pads_after_the_lines() {
        let s = Station { lines: vec![7; REC * 3], pads: vec![Pad { pos: [1.0, -2.0, 3.0], number: 4, class: 5 }], unit_m: 15.0, size_m: 3997.0, ..Default::default() };
        let t = picture(&s, 9);
        assert_eq!((t.kind, t.w as usize, t.h as usize, t.dlat, t.px.len()), (9, 3, REC, 1.0, REC * 3 + PAD));
        assert_eq!(&t.px[REC * 3..], &[64, (-128i16) as u16, 192, 4 | 5 << 8, 0]);
    }

    /// Development: a real station. P4K=path STATION=part of its container's name OUT=file
    #[test]
    #[ignore]
    fn real_station() {
        let t = std::time::Instant::now();
        let f = Files::open(Path::new(&std::env::var("P4K").unwrap())).unwrap();
        println!("index {:?}", t.elapsed());
        let want = std::env::var("STATION").unwrap();
        if want == "names" {
            // Which stations have a name in the game's data (about a minute).
            let p4k = std::path::PathBuf::from(std::env::var("P4K").unwrap());
            let gd = crate::gamedata::read_and_cache(&std::env::temp_dir(), &p4k).unwrap();
            println!("{} places", gd.places.len());
            for p in list(&f) {
                println!("  {:?} {}", gd.places.get(&p.record), stem(&p.path));
            }
            return;
        }
        if want == "list" {
            let l = list(&f);
            println!("{} stations {:?}", l.len(), t.elapsed());
            for p in l {
                println!("  {} {}", p.record, stem(&p.path));
            }
            return;
        }
        let mut paths: Vec<&String> = f.index.keys().filter(|k| k.ends_with(&format!("/{want}.socpak"))).collect();
        paths.sort();
        println!("{paths:?}");
        let s = build(&f, paths[0], "k").unwrap();
        let (l1, l2) = crate::hololines::levels(&s.lines);
        println!("{} lines ({l1}, {l2}) {} pads {:.0} m {:?}", s.lines.len() / REC, s.pads.len(), s.size_m, t.elapsed());
        for p in &s.pads {
            println!("  pad {} {} {:?}", p.number, size_letter(p.class), p.pos.map(|x| x.round()));
        }
        std::fs::write(std::env::var("OUT").unwrap(), serde_json::to_vec(&s).unwrap()).unwrap();
    }
}
