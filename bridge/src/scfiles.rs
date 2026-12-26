//! Readers for the game's own model and animation files, read from Data.p4k on the player's PC
//! (never shipped, never sent anywhere: the panels get only outlines, faces and points made from
//! them). Written from the files themselves:
//!
//! - **CryXmlB**: the game's binary XML (adb animation lists, chrparams).
//! - **#ivo** models: `.cga` holds the node tree (names, parents, each node's place); `.cgam` (or
//!   the `.cga` itself for small parts) holds the triangles, each submesh tied to a node. Positions
//!   are 16-bit, scaled to the mesh's box, in the node's own space.
//! - **#dba** animation databases: per animation, per node (CRC-32 of its name), rotation keys
//!   (48-bit "smallest three" quaternions) and position keys (floats, or 16-bit scaled to a box,
//!   all three axes or only the ones that move), with key times as bytes, words or a bit set.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};

pub type Q = [f32; 4]; // x, y, z, w
pub type V3 = [f32; 3];

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn i16_at(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([b[o], b[o + 1]])
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn f3(b: &[u8], o: usize) -> V3 {
    [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)]
}
fn need(b: &[u8], end: usize) -> Result<()> {
    if end > b.len() {
        bail!("file ends early ({} of {end} bytes)", b.len());
    }
    Ok(())
}

// ---------------------------------------------------------------- CryXmlB

#[derive(Clone, Debug, Default)]
pub struct XNode {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<XNode>,
}

impl XNode {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    pub fn kid(&self, tag: &str) -> Option<&XNode> {
        self.kids.iter().find(|k| k.tag == tag)
    }
    /// Every node below this one (depth first), this one included.
    pub fn walk<'a>(&'a self, out: &mut Vec<&'a XNode>) {
        out.push(self);
        for k in &self.kids {
            k.walk(out);
        }
    }
}

pub fn cryxml(b: &[u8]) -> Result<XNode> {
    if b.len() < 44 || &b[..8] != b"CryXmlB\0" {
        bail!("not a CryXmlB file");
    }
    let h: Vec<usize> = (0..9).map(|i| u32_at(b, 8 + i * 4) as usize).collect();
    let (nto, nc, ato, ac, cto, cc, sdo) = (h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
    need(b, nto + nc * 28)?;
    need(b, ato + ac * 8)?;
    need(b, cto + cc * 4)?;
    let s = |o: usize| -> String {
        let st = sdo + o;
        if st >= b.len() {
            return String::new();
        }
        let e = b[st..].iter().position(|&c| c == 0).map_or(b.len(), |p| st + p);
        String::from_utf8_lossy(&b[st..e]).into_owned()
    };
    fn build(b: &[u8], i: usize, nto: usize, ato: usize, cto: usize, s: &dyn Fn(usize) -> String, depth: u32) -> XNode {
        let p = nto + i * 28;
        let (tag, na, nk, fa, fk) = (u32_at(b, p) as usize, u16_at(b, p + 8) as usize, u16_at(b, p + 10) as usize, u32_at(b, p + 16) as usize, u32_at(b, p + 20) as usize);
        let attrs = (0..na)
            .filter(|j| ato + (fa + j) * 8 + 8 <= b.len())
            .map(|j| (s(u32_at(b, ato + (fa + j) * 8) as usize), s(u32_at(b, ato + (fa + j) * 8 + 4) as usize)))
            .collect();
        let kids = if depth > 64 {
            Vec::new()
        } else {
            (0..nk).filter(|j| cto + (fk + j) * 4 + 4 <= b.len()).map(|j| build(b, u32_at(b, cto + (fk + j) * 4) as usize, nto, ato, cto, s, depth + 1)).collect()
        };
        XNode { tag: s(tag), attrs, kids }
    }
    if nc == 0 {
        bail!("empty CryXmlB");
    }
    Ok(build(b, 0, nto, ato, cto, &s, 0))
}

// ---------------------------------------------------------------- #ivo models

pub const CH_NODES: u32 = 0xC201_973C;
pub const CH_MESH: u32 = 0xB875_7777;
const ST_INDEX: u32 = 0xEECD_C168;
const ST_VERTS: u32 = 0xB3A7_0D5E;

fn ivo_chunks(b: &[u8]) -> Result<HashMap<u32, usize>> {
    if b.len() < 16 || &b[..4] != b"#ivo" {
        bail!("not an #ivo file");
    }
    let (n, tbl) = (u32_at(b, 8) as usize, u32_at(b, 12) as usize);
    need(b, tbl + n * 16)?;
    Ok((0..n).map(|i| (u32_at(b, tbl + i * 16), u32::from_le_bytes(b[tbl + i * 16 + 8..tbl + i * 16 + 12].try_into().unwrap()) as usize)).collect())
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub parent: i32,
    /// The id submeshes use to say which node they belong to.
    pub obj: i32,
    /// Rotation and position relative to the parent, as built.
    pub q: Q,
    pub p: V3,
}

/// Where the node table's entries and its transforms start (for checks).
pub fn node_table(cga: &[u8]) -> Result<(usize, usize)> {
    let ch = ivo_chunks(cga)?;
    let o = *ch.get(&CH_NODES).ok_or_else(|| anyhow!("no node table"))?;
    let n = u32_at(cga, o) as usize;
    let mut q = o + 48 + n * 16;
    for _ in 0..n {
        let e = cga[q..].iter().position(|&c| c == 0).ok_or_else(|| anyhow!("names"))? + q;
        q = e + 1;
    }
    Ok((o, q))
}

pub fn nodes(cga: &[u8]) -> Result<Vec<Node>> {
    let ch = ivo_chunks(cga)?;
    let o = *ch.get(&CH_NODES).ok_or_else(|| anyhow!("no node table"))?;
    need(cga, o + 48)?;
    let n = u32_at(cga, o) as usize;
    need(cga, o + 48 + n * 16)?;
    let mut q = o + 48 + n * 16;
    let mut names = Vec::with_capacity(n);
    for _ in 0..n {
        let e = cga[q..].iter().position(|&c| c == 0).ok_or_else(|| anyhow!("node names run off the end"))? + q;
        names.push(String::from_utf8_lossy(&cga[q..e]).into_owned());
        q = e + 1;
    }
    need(cga, q + n * 28)?;
    Ok((0..n)
        .map(|k| {
            let e = o + 48 + k * 16;
            let t = q + k * 28;
            Node {
                name: std::mem::take(&mut names[k]),
                parent: i16_at(cga, e + 8) as i32,
                obj: i16_at(cga, e + 14) as i32,
                q: [f32_at(cga, t), f32_at(cga, t + 4), f32_at(cga, t + 8), f32_at(cga, t + 12)],
                p: f3(cga, t + 16),
            }
        })
        .collect())
}

/// Triangles of a model in its nodes' own spaces: `pos` per vertex, `tri` per triangle with the
/// node id (`obj`) it belongs to.
#[derive(Clone, Debug, Default)]
pub struct IvoMesh {
    pub pos: Vec<V3>,
    pub tri: Vec<([u32; 3], i32)>,
}

pub fn mesh(file: &[u8]) -> Result<IvoMesh> {
    let ch = ivo_chunks(file)?;
    let o = *ch.get(&CH_MESH).ok_or_else(|| anyhow!("no mesh"))?;
    need(file, o + 48 + 120)?;
    let (nv, ni, ns) = (u32_at(file, o + 8) as usize, u32_at(file, o + 12) as usize, u32_at(file, o + 16) as usize);
    // Two boxes: the model's own, all its nodes in place, then the one the vertices are scaled to,
    // in their nodes' spaces. Scaled to the first, a ship of several nodes comes out stretched, and
    // away from its hardpoints (the Zeus by 3.4 m).
    let (mut mn, mut mx) = (f3(file, o + 48), f3(file, o + 60));
    if !(0..3).all(|k| mn[k].is_finite() && mx[k].is_finite() && mn[k] <= mx[k]) || mn == mx {
        (mn, mx) = (f3(file, o + 24), f3(file, o + 36));
    }
    let t = o + 48 + 120;
    need(file, t + ns * 48)?;
    let mut p = t + ns * 48;
    let (mut idx, mut verts) = (None, None);
    while p + 8 <= file.len() {
        let (sid, es) = (u32_at(file, p), u32_at(file, p + 4) as usize);
        if es == 0 || es > 64 {
            break;
        }
        let count = if sid == ST_INDEX { ni } else { nv };
        if sid == ST_INDEX {
            idx = Some((p + 8, es));
        } else if sid == ST_VERTS {
            verts = Some((p + 8, es));
        }
        p = (p + 8 + count * es + 7) & !7;
    }
    let (io, ies) = idx.ok_or_else(|| anyhow!("no index stream"))?;
    let (vo, ves) = verts.ok_or_else(|| anyhow!("no vertex stream"))?;
    need(file, io + ni * ies)?;
    need(file, vo + nv * ves)?;
    let c = [(mn[0] + mx[0]) / 2.0, (mn[1] + mx[1]) / 2.0, (mn[2] + mx[2]) / 2.0];
    let h = [(mx[0] - mn[0]) / 2.0, (mx[1] - mn[1]) / 2.0, (mx[2] - mn[2]) / 2.0];
    let pos: Vec<V3> = (0..nv)
        .map(|i| {
            let b = vo + i * ves;
            [0, 1, 2].map(|k| c[k] + i16_at(file, b + k * 2) as f32 / 32767.0 * h[k])
        })
        .collect();
    let index = |i: usize| -> u32 { if ies == 2 { u16_at(file, io + i * 2) as u32 } else { u32_at(file, io + i * 4) } };
    let mut tri = Vec::with_capacity(ni / 3);
    for s in 0..ns {
        let r = t + s * 48;
        let obj = u16_at(file, r + 2) as i32;
        let (first, count, base) = (u32_at(file, r + 4) as usize, u32_at(file, r + 8) as usize, u32_at(file, r + 16));
        if first + count > ni {
            continue;
        }
        for k in (first..first + count).step_by(3) {
            if k + 2 >= first + count {
                break;
            }
            let v = [index(k) + base, index(k + 1) + base, index(k + 2) + base];
            if v.iter().all(|&x| (x as usize) < nv) {
                tri.push((v, obj));
            }
        }
    }
    Ok(IvoMesh { pos, tri })
}

/// Positions of a skinned (character) mesh: plain floats in model space, the first 12 bytes of
/// each entry of this stream.
const ST_SKIN_POS: u32 = 0x9132_9AE9;

/// A character's mesh (.skinm: a body, a head, an armour piece) in model space: z up, the front
/// facing −y, standing in the A-pose.
pub fn skin_mesh(file: &[u8]) -> Result<(Vec<V3>, Vec<[u32; 3]>)> {
    let ch = ivo_chunks(file)?;
    let o = *ch.get(&CH_MESH).ok_or_else(|| anyhow!("no mesh"))?;
    need(file, o + 48 + 120)?;
    let (nv, ni, ns) = (u32_at(file, o + 8) as usize, u32_at(file, o + 12) as usize, u32_at(file, o + 16) as usize);
    let t = o + 48 + 120;
    need(file, t + ns * 48)?;
    // A skin has more after the submeshes (128 bytes on the bodies) before its streams: they
    // start at the index stream's id, followed by its entry size (2 or 4).
    let mut p = (t + ns * 48..file.len().saturating_sub(8))
        .find(|&q| u32_at(file, q) == ST_INDEX && matches!(u32_at(file, q + 4), 2 | 4))
        .ok_or_else(|| anyhow!("no index stream"))?;
    let (mut idx, mut verts) = (None, None);
    while p + 8 <= file.len() {
        let (sid, es) = (u32_at(file, p), u32_at(file, p + 4) as usize);
        if es == 0 || es > 128 {
            break;
        }
        let count = if sid == ST_INDEX { ni } else { nv };
        if sid == ST_INDEX {
            idx = Some((p + 8, es));
        } else if sid == ST_SKIN_POS && es >= 12 {
            verts = Some((p + 8, es));
        }
        p = (p + 8 + count * es + 7) & !7;
    }
    let (io, ies) = idx.ok_or_else(|| anyhow!("no index stream"))?;
    let (vo, ves) = verts.ok_or_else(|| anyhow!("no position stream"))?;
    need(file, io + ni * ies)?;
    need(file, vo + nv * ves)?;
    let f = |at: usize| f32::from_le_bytes([file[at], file[at + 1], file[at + 2], file[at + 3]]);
    let pos: Vec<V3> = (0..nv).map(|i| [0, 1, 2].map(|k| f(vo + i * ves + k * 4))).collect();
    if pos.iter().any(|v| v.iter().any(|x| !x.is_finite() || x.abs() > 100.0)) {
        bail!("positions aren't a character's");
    }
    let index = |i: usize| -> u32 { if ies == 2 { u16_at(file, io + i * 2) as u32 } else { u32_at(file, io + i * 4) } };
    let mut tri = Vec::with_capacity(ni / 3);
    for s in 0..ns {
        let r = t + s * 48;
        let (first, count, base) = (u32_at(file, r + 4) as usize, u32_at(file, r + 8) as usize, u32_at(file, r + 16));
        if first + count > ni {
            continue;
        }
        for k in (first..first + count).step_by(3) {
            if k + 2 >= first + count {
                break;
            }
            let v = [index(k) + base, index(k + 1) + base, index(k + 2) + base];
            if v.iter().all(|&x| (x as usize) < nv) {
                tri.push(v);
            }
        }
    }
    Ok((pos, tri))
}

// ---------------------------------------------------------------- #dba animations

#[derive(Clone, Debug, Default)]
pub struct Track {
    /// Key times in frames (30 a second).
    pub rt: Vec<f32>,
    pub rot: Vec<Q>,
    pub pt: Vec<f32>,
    pub pos: Vec<V3>,
}

#[derive(Clone, Debug, Default)]
pub struct Anim {
    pub name: String,
    /// By the CRC-32 of the node's name.
    pub tracks: HashMap<u32, Track>,
    /// Last key time, in frames.
    pub frames: f32,
}

fn q48(k: &[u8]) -> Q {
    let v = u64::from_le_bytes([k[0], k[1], k[2], k[3], k[4], k[5], 0, 0]);
    let r = std::f32::consts::FRAC_1_SQRT_2;
    let f: [f32; 3] = [0, 1, 2].map(|i| (((v >> (15 * i)) & 0x7fff) as f32 - 16383.5) / 16383.5 * r);
    let w = (1.0 - f[0] * f[0] - f[1] * f[1] - f[2] * f[2]).max(0.0).sqrt();
    let idx = ((v >> 46) & 3) as usize;
    let mut q = [0.0f32; 4];
    let mut j = 0;
    for (i, slot) in q.iter_mut().enumerate() {
        if i == idx {
            *slot = w;
        } else {
            *slot = f[j];
            j += 1;
        }
    }
    q
}

fn key_times(b: &[u8], at: usize, n: usize, fmt: u16) -> Result<Vec<f32>> {
    match fmt & 0xff {
        0x40 => {
            need(b, at + n)?;
            Ok(b[at..at + n].iter().map(|&x| x as f32).collect())
        }
        0x41 => {
            need(b, at + n * 2)?;
            Ok((0..n).map(|i| u16_at(b, at + i * 2) as f32).collect())
        }
        0x42 => {
            need(b, at + 4)?;
            let start = u16_at(b, at) as usize;
            let mut out = Vec::with_capacity(n);
            let mut k = 0usize;
            while out.len() < n {
                let byte = at + 4 + (k >> 3);
                if byte >= b.len() {
                    bail!("key bits run off the end");
                }
                if (b[byte] >> (k & 7)) & 1 == 1 {
                    out.push((start + k) as f32);
                }
                k += 1;
            }
            Ok(out)
        }
        f => bail!("key time format {f:#x}"),
    }
}

/// Every animation in a .dba, with its name from the database's own list of .caf files.
pub fn dba(b: &[u8]) -> Result<Vec<Anim>> {
    // Names: the .caf paths, in order.
    let mut names = Vec::new();
    let pat = b"animations/";
    let mut i = 0;
    let low: Vec<u8> = b.iter().map(|c| c.to_ascii_lowercase()).collect();
    while i + pat.len() < low.len() {
        if &low[i..i + pat.len()] == pat {
            let mut e = i;
            while e < low.len() && (low[e].is_ascii_alphanumeric() || b"_/.-".contains(&low[e])) {
                e += 1;
            }
            let s = String::from_utf8_lossy(&low[i..e]).into_owned();
            if let Some(stem) = s.strip_suffix(".caf") {
                names.push(stem.rsplit('/').next().unwrap_or(stem).to_owned());
            }
            i = e;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    let mut p = 0;
    let mut ai = 0;
    while p + 12 <= b.len() {
        if !((&b[p..p + 4] == b"#dba" && u16_at(b, p + 6) == 0xAA55) || (&b[p..p + 4] == b"#caf" && (u16_at(b, p + 6) == 0xFFFF || u16_at(b, p + 6) == 0xAA55))) {
            p += 1;
            continue;
        }
        let nb = u16_at(b, p + 4) as usize;
        let e0 = p + 12 + nb * 4;
        if need(b, e0 + nb * 24).is_err() {
            break;
        }
        let mut a = Anim { name: names.get(ai).cloned().unwrap_or_else(|| format!("anim{ai}")), ..Default::default() };
        for j in 0..nb {
            let hash = u32_at(b, p + 12 + j * 4);
            let e = e0 + j * 24;
            let mut t = Track::default();
            // Rotation keys.
            let (rn, rf, rto, rdo) = (u16_at(b, e) as usize, u16_at(b, e + 2), u32_at(b, e + 4) as usize, u32_at(b, e + 8) as usize);
            if rn > 0 {
                if let Ok(times) = key_times(b, e + rto, rn, rf) {
                    let d = e + rdo;
                    match rf >> 8 {
                        0x82 if need(b, d + rn * 6).is_ok() => {
                            t.rot = (0..rn).map(|i| q48(&b[d + i * 6..d + i * 6 + 6])).collect();
                            t.rt = times;
                        }
                        0x80 if need(b, d + rn * 16).is_ok() => {
                            t.rot = (0..rn).map(|i| [0, 1, 2, 3].map(|k| f32_at(b, d + i * 16 + k * 4))).collect();
                            t.rt = times;
                        }
                        _ => {}
                    }
                }
            }
            // Position keys (offsets from the same record start).
            let (pn, pf, pto, pdo) = (u16_at(b, e + 12) as usize, u16_at(b, e + 14), u32_at(b, e + 16) as usize, u32_at(b, e + 20) as usize);
            if pn > 0 {
                if let Ok(times) = key_times(b, e + pto, pn, pf) {
                    let d = e + pdo;
                    let keys: Option<Vec<V3>> = match pf >> 8 {
                        0xC0 if need(b, d + pn * 12).is_ok() => Some((0..pn).map(|i| f3(b, d + i * 12)).collect()),
                        0xC1 if need(b, d + 24 + pn * 6).is_ok() => {
                            let (sc, mn) = (f3(b, d), f3(b, d + 12));
                            Some((0..pn).map(|i| [0, 1, 2].map(|k| mn[k] + sc[k] * u16_at(b, d + 24 + i * 6 + k * 2) as f32)).collect())
                        }
                        0xC2 => {
                            let (sc, mn) = (f3(b, d), f3(b, d + 12));
                            let active: Vec<usize> = (0..3).filter(|&k| sc[k] < 3.0e38).collect();
                            if need(b, d + 24 + active.len() * pn * 2).is_ok() {
                                Some(
                                    (0..pn)
                                        .map(|i| {
                                            let mut v = mn;
                                            for (ci, &k) in active.iter().enumerate() {
                                                v[k] += sc[k] * u16_at(b, d + 24 + ci * pn * 2 + i * 2) as f32;
                                            }
                                            v
                                        })
                                        .collect(),
                                )
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                    if let Some(k) = keys {
                        t.pos = k;
                        t.pt = times;
                    }
                }
            }
            for &x in t.rt.iter().chain(t.pt.iter()) {
                a.frames = a.frames.max(x);
            }
            if !t.rot.is_empty() || !t.pos.is_empty() {
                a.tracks.insert(hash, t);
            }
        }
        out.push(a);
        ai += 1;
        p = e0 + nb * 24;
    }
    Ok(out)
}

/// One loose animation file (.caf): the same blocks as a database, one animation.
pub fn caf(b: &[u8], name: &str) -> Result<Anim> {
    let mut a = dba(b)?.into_iter().next().ok_or_else(|| anyhow!("no animation in {name}"))?;
    a.name = name.to_owned();
    Ok(a)
}

pub fn crc32(s: &str) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in s.as_bytes() {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

// ---------------------------------------------------------------- maths

pub fn qmul(a: Q, b: Q) -> Q {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}
pub fn qrot(q: Q, v: V3) -> V3 {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let c = [y * v[2] - z * v[1], z * v[0] - x * v[2], x * v[1] - y * v[0]];
    let c2 = [y * c[2] - z * c[1], z * c[0] - x * c[2], x * c[1] - y * c[0]];
    [v[0] + 2.0 * (w * c[0] + c2[0]), v[1] + 2.0 * (w * c[1] + c2[1]), v[2] + 2.0 * (w * c[2] + c2[2])]
}
pub fn qinv(q: Q) -> Q {
    [-q[0], -q[1], -q[2], q[3]]
}
pub fn qnorm(q: Q) -> Q {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt().max(1e-12);
    [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
}
pub fn slerp(a: Q, mut b: Q, t: f32) -> Q {
    let mut d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if d < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        d = -d;
    }
    if d > 0.9995 {
        return qnorm([0, 1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * t));
    }
    let th = d.acos();
    let s = th.sin();
    let (wa, wb) = (((1.0 - t) * th).sin() / s, (t * th).sin() / s);
    qnorm([0, 1, 2, 3].map(|k| a[k] * wa + b[k] * wb))
}

impl Track {
    pub fn rot_at(&self, f: f32) -> Option<Q> {
        sample(&self.rt, &self.rot, f, |a, b, t| slerp(*a, *b, t))
    }
    pub fn pos_at(&self, f: f32) -> Option<V3> {
        sample(&self.pt, &self.pos, f, |a, b, t| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t))
    }
}

fn sample<T: Copy>(times: &[f32], keys: &[T], f: f32, lerp: impl Fn(&T, &T, f32) -> T) -> Option<T> {
    if keys.is_empty() || times.len() != keys.len() {
        return None;
    }
    if f <= times[0] {
        return Some(keys[0]);
    }
    for i in 1..keys.len() {
        if times[i] >= f {
            let span = (times[i] - times[i - 1]).max(1e-6);
            return Some(lerp(&keys[i - 1], &keys[i], ((f - times[i - 1]) / span).clamp(0.0, 1.0)));
        }
    }
    keys.last().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_and_quats() {
        assert_eq!(crc32("The quick brown fox jumps over the lazy dog"), 0x414F_A339);
        // Identity: comps at the middle (0x3fff/0x4000 ≈ 0), the largest (w) at index 3.
        let v: u64 = 0x4000 | (0x4000 << 15) | (0x4000 << 30) | (3u64 << 46);
        let b = v.to_le_bytes();
        let q = q48(&b[..6]);
        assert!(q[3] > 0.999 && q[0].abs() < 0.001, "{q:?}");
        let h = slerp([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2], 0.5);
        assert!((h[2] - 0.3827).abs() < 0.001, "{h:?}");
        let r = qrot([0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2], [1.0, 0.0, 0.0]);
        assert!((r[1] - 1.0).abs() < 1e-5, "{r:?}");
    }

    #[test]
    fn bitset_times() {
        // start 0, end 9, bits 0b1000_0101 then 0b10: frames 0, 2, 7, 9.
        let b = [0u8, 0, 9, 0, 0b1000_0101, 0b10];
        assert_eq!(key_times(&b, 0, 4, 0x42).unwrap(), vec![0.0, 2.0, 7.0, 9.0]);
    }

    #[test]
    fn small_cryxml() {
        // One node "a" with attribute k=v and no children.
        let strings = b"a\0k\0v\0";
        let mut f = b"CryXmlB\0".to_vec();
        let nto = 44u32;
        let ato = nto + 28;
        let cto = ato + 8;
        let sdo = cto;
        for v in [0u32, nto, 1, ato, 1, cto, 0, sdo, strings.len() as u32] {
            f.extend_from_slice(&v.to_le_bytes());
        }
        // node: tag 0, content 0, 1 attr, 0 kids, parent -1, first attr 0, first kid 0, pad
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(&1u16.to_le_bytes());
        f.extend_from_slice(&0u16.to_le_bytes());
        f.extend_from_slice(&u32::MAX.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(&2u32.to_le_bytes());
        f.extend_from_slice(&4u32.to_le_bytes());
        f.extend_from_slice(strings);
        let x = cryxml(&f).unwrap();
        assert_eq!(x.tag, "a");
        assert_eq!(x.attr("k"), Some("v"));
    }
}
