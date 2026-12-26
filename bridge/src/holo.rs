//! The ship hologram as light: the FleetYards model sampled into points for the panels to draw.
//!
//! Worked out here once per ship (it takes a few seconds, so it's kept next to the model):
//! - Only the outside: the model is drawn from 112 directions and only triangles that show from at
//!   least one stay. How many directions see a triangle is how exposed it is: recesses, seams and
//!   the inner sides of intakes come out dim, open hull bright. That's the shading.
//! - Fold lines: where two visible faces meet at a sharp angle (canopy frames, hatches, panel
//!   edges, wing edges). These carry the detail, as bright points along each line.
//! - Points: fold-line points, then surface points spread by area, each with its position, which
//!   way it faces and its brightness.
//!
//! The panel only moves the points and adds their light, every frame, so the ship banks, climbs
//! and turns smoothly; warning areas glow in their colour with the same detail.
//!
//! Sent as picture kind 4 (see planet.rs): w = points, h = 5 rows of u16: x, y, z (i16, model
//! units × 64, the outline's −127..127 cube), the facing (octahedral, two i8: low byte, high
//! byte), and brightness (low byte) with flags (high byte: bit 0, a fold line).

use std::collections::HashMap;
use std::sync::Arc;

use crate::planet::PlanetTex;
use crate::shipmodel::Mesh;

/// Bumped when the sampling changes, so cached point sets are made again.
pub const VERSION: u32 = 2;
/// Points and lines (hololines.rs) together fit the 480,000 bytes a panel keeps for a hologram.
pub const SURFACE_POINTS: usize = 15000;
pub const FOLD_POINTS: usize = 7000;
const DIRS_AZ: usize = 16;
const DIRS_EL: i32 = 3; // −3..3: 7 heights
const RES: usize = 1024;
/// Points each visible moving part gets before the even spread.
const PART_MIN_POINTS: usize = 24;
const FOLD_DEG: f32 = 55.0;

type V3 = [f32; 3];
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}

/// A small deterministic generator, so the same ship always gives the same points.
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Centred and scaled like the outline: the longest side spans −127..127.
fn normalised(m: &Mesh) -> (Vec<V3>, Vec<[u32; 3]>) {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &m.pos {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max).max(1e-6);
    let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    // Weld the seams glTF splits, so fold lines are found across them.
    let mut weld: HashMap<[i32; 3], u32> = HashMap::new();
    let mut pos: Vec<V3> = Vec::new();
    let remap: Vec<u32> = m
        .pos
        .iter()
        .map(|p| {
            let q = [0, 1, 2].map(|k| (p[k] - c[k]) / size * 254.0);
            let key = q.map(|v| (v / 0.05).round() as i32);
            *weld.entry(key).or_insert_with(|| {
                pos.push(q);
                (pos.len() - 1) as u32
            })
        })
        .collect();
    let tri = m
        .tri
        .iter()
        .map(|t| [remap[t[0] as usize], remap[t[1] as usize], remap[t[2] as usize]])
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
        .collect();
    (pos, tri)
}

/// How many of the directions each triangle can be seen from (orthographic ID buffers).
pub(crate) fn exposure(pos: &[V3], tri: &[[u32; 3]]) -> (Vec<u16>, u16) {
    let n = tri.len();
    let mut seen = vec![0u16; n];
    let mut stamp = vec![u32::MAX; n];
    let mut zb = vec![f32::MIN; RES * RES];
    let mut id = vec![u32::MAX; RES * RES];
    let mut dirs = 0u16;
    let half = RES as f32 / 2.0;
    let scale = RES as f32 / 280.0;
    for a in 0..DIRS_AZ {
        for b in -DIRS_EL..=DIRS_EL {
            let az = a as f32 * std::f32::consts::TAU / DIRS_AZ as f32;
            let el = b as f32 * std::f32::consts::PI / 7.0;
            let d = [el.cos() * az.cos(), el.sin(), el.cos() * az.sin()];
            let up = if d[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
            let r = cross(up, d);
            let rl = len(r);
            let r = [r[0] / rl, r[1] / rl, r[2] / rl];
            let v = cross(d, r);
            zb.fill(f32::MIN);
            id.fill(u32::MAX);
            for (i, t) in tri.iter().enumerate() {
                let p = t.map(|k| pos[k as usize]);
                let sx = p.map(|q| dot(q, r) * scale + half);
                let sy = p.map(|q| dot(q, v) * scale + half);
                let sd = p.map(|q| dot(q, d));
                let area = (sx[1] - sx[0]) * (sy[2] - sy[0]) - (sx[2] - sx[0]) * (sy[1] - sy[0]);
                let x0 = sx[0].min(sx[1]).min(sx[2]).floor().max(0.0) as usize;
                let x1 = (sx[0].max(sx[1]).max(sx[2]).ceil() as usize).min(RES - 1);
                let y0 = sy[0].min(sy[1]).min(sy[2]).floor().max(0.0) as usize;
                let y1 = (sy[0].max(sy[1]).max(sy[2]).ceil() as usize).min(RES - 1);
                let mut any = false;
                if area.abs() > 1e-9 && x1 >= x0 && y1 >= y0 {
                    for y in y0..=y1 {
                        let py = y as f32 + 0.5;
                        for x in x0..=x1 {
                            let px = x as f32 + 0.5;
                            let w0 = ((sx[1] - px) * (sy[2] - py) - (sx[2] - px) * (sy[1] - py)) / area;
                            let w1 = ((sx[2] - px) * (sy[0] - py) - (sx[0] - px) * (sy[2] - py)) / area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                                continue;
                            }
                            any = true;
                            let z = w0 * sd[0] + w1 * sd[1] + w2 * sd[2];
                            let k = y * RES + x;
                            if z > zb[k] {
                                zb[k] = z;
                                id[k] = i as u32;
                            }
                        }
                    }
                }
                if !any {
                    // Smaller than a pixel: its middle stands for it.
                    let (cx, cy) = ((sx[0] + sx[1] + sx[2]) / 3.0, (sy[0] + sy[1] + sy[2]) / 3.0);
                    if cx >= 0.0 && cy >= 0.0 && (cx as usize) < RES && (cy as usize) < RES {
                        let k = cy as usize * RES + cx as usize;
                        let z = (sd[0] + sd[1] + sd[2]) / 3.0;
                        if z > zb[k] {
                            zb[k] = z;
                            id[k] = i as u32;
                        }
                    }
                }
            }
            for &i in &id {
                if i != u32::MAX && stamp[i as usize] != dirs as u32 {
                    stamp[i as usize] = dirs as u32;
                    seen[i as usize] += 1;
                }
            }
            dirs += 1;
        }
    }
    (seen, dirs)
}

/// Octahedral encoding of a unit vector in two signed bytes.
fn oct(n: V3) -> u16 {
    let s = n[0].abs() + n[1].abs() + n[2].abs();
    let (mut x, mut y) = (n[0] / s, n[1] / s);
    if n[2] < 0.0 {
        let (ox, oy) = (x, y);
        x = (1.0 - oy.abs()) * ox.signum();
        y = (1.0 - ox.abs()) * oy.signum();
    }
    let qx = (x * 127.0).round().clamp(-127.0, 127.0) as i8 as u8 as u16;
    let qy = (y * 127.0).round().clamp(-127.0, 127.0) as i8 as u8 as u16;
    qx | qy << 8
}

pub fn unoct(v: u16) -> V3 {
    let (x, y) = ((v & 0xFF) as u8 as i8 as f32 / 127.0, (v >> 8) as u8 as i8 as f32 / 127.0);
    let z = 1.0 - x.abs() - y.abs();
    let (x, y) = if z < 0.0 { ((1.0 - y.abs()) * x.signum(), (1.0 - x.abs()) * y.signum()) } else { (x, y) };
    let l = (x * x + y * y + z * z).sqrt();
    [x / l, y / l, z / l]
}

/// The points for a ship, as picture kind 4.
pub fn points(m: &Mesh, rev: i32, surface: usize, folds: usize) -> PlanetTex {
    let (pos, tri) = normalised(m);
    let tri = tri.into_iter().map(|t| (t, 0u8)).collect();
    let (px, n, lines) = points_in(pos, tri, rev, surface, folds, false, crate::hololines::BUDGET);
    picture(rev, px, n, 5, &lines)
}

/// Picture kind 4: the points, then the lines, which only panels that know them read.
pub fn picture(rev: i32, mut px: Vec<u16>, n: usize, rows: u16, lines: &[u16]) -> PlanetTex {
    px.truncate(n * rows as usize);
    let (l1, l2) = crate::hololines::levels(lines);
    px.extend_from_slice(lines);
    PlanetTex { kind: 4, rev, w: n as u16, h: rows, lat0: l1 as f32, lon0: l2 as f32, dlat: (lines.len() / crate::hololines::REC) as f32, dlon: crate::hololines::LAYOUT, px: Arc::new(px) }
}

/// Points from triangles already in the outline's −127..127 cube, each with its moving part.
/// With `parts`, a sixth row says which part each point moves with (rows of `n`, see the top).
pub fn points_in(pos: Vec<V3>, tri: Vec<([u32; 3], u8)>, rev: i32, surface: usize, folds: usize, parts: bool, lines: usize) -> (Vec<u16>, usize, Vec<u16>) {
    // Weld, so fold lines are found across split seams.
    let mut weld: HashMap<[i32; 3], u32> = HashMap::new();
    let mut wpos: Vec<V3> = Vec::new();
    let remap: Vec<u32> = pos
        .iter()
        .map(|q| {
            let key = q.map(|v| (v / 0.05).round() as i32);
            *weld.entry(key).or_insert_with(|| {
                wpos.push(*q);
                (wpos.len() - 1) as u32
            })
        })
        .collect();
    let mut part_of = Vec::with_capacity(tri.len());
    let tri: Vec<[u32; 3]> = tri
        .into_iter()
        .filter_map(|(t, p)| {
            let t = t.map(|k| remap[k as usize]);
            (t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).then(|| {
                part_of.push(p);
                t
            })
        })
        .collect();
    let pos = wpos;
    let (seen, dirs) = exposure(&pos, &tri);
    let vis: Vec<usize> = (0..tri.len()).filter(|&i| seen[i] > 0).collect();
    let expo: Vec<f32> = seen.iter().map(|&s| s as f32 / dirs.max(1) as f32).collect();
    let lines = if lines > 0 { crate::hololines::build(&pos, &tri, &part_of, &expo, lines, crate::hololines::MIN_LEN) } else { Vec::new() };
    let normal: Vec<V3> = tri
        .iter()
        .map(|t| {
            let n = cross(sub(pos[t[1] as usize], pos[t[0] as usize]), sub(pos[t[2] as usize], pos[t[0] as usize]));
            let l = len(n).max(1e-12);
            [n[0] / l, n[1] / l, n[2] / l]
        })
        .collect();
    let area: Vec<f32> = tri
        .iter()
        .map(|t| len(cross(sub(pos[t[1] as usize], pos[t[0] as usize]), sub(pos[t[2] as usize], pos[t[0] as usize]))) / 2.0)
        .collect();
    // Fold lines between visible faces.
    let mut edges: HashMap<(u32, u32), (usize, Option<usize>)> = HashMap::new();
    for &i in &vis {
        let t = tri[i];
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let e = edges.entry((a.min(b), a.max(b))).or_insert((i, None));
            if e.0 != i && e.1.is_none() {
                e.1 = Some(i);
            }
        }
    }
    let cos_fold = FOLD_DEG.to_radians().cos();
    let mut fold: Vec<(V3, V3, usize)> = edges
        .iter()
        .filter_map(|(&(a, b), &(f, g))| {
            let g = g?;
            (dot(normal[f], normal[g]).abs() < cos_fold && expo[f].min(expo[g]) > 0.08).then(|| (pos[a as usize], pos[b as usize], f))
        })
        .collect();
    fold.sort_by(|x, y| (x.0, x.1).partial_cmp(&(y.0, y.1)).unwrap_or(std::cmp::Ordering::Equal));
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ rev as u64);
    let mut out: Vec<(V3, V3, f32, bool, u8)> = Vec::with_capacity(surface + folds);
    // Picks by weight from a running total.
    let pick = |cum: &[f32], r: f32| -> usize { cum.partition_point(|&c| c < r * cum[cum.len() - 1]).min(cum.len() - 1) };
    if !fold.is_empty() {
        let mut cum = Vec::with_capacity(fold.len());
        let mut acc = 0.0;
        for f in &fold {
            acc += len(sub(f.1, f.0));
            cum.push(acc);
        }
        for _ in 0..folds {
            let (a, b, f) = fold[pick(&cum, rng.f())];
            let t = rng.f();
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
            out.push((p, normal[f], 0.3 + expo[f].sqrt() * 0.9, true, part_of[f]));
        }
    }
    // Every moving part that can be seen gets a few points of its own first, however small
    // (a hinge, strut or fin would otherwise get none from an even spread and vanish); from the
    // same total, so the panel's budget holds.
    let mut surface = surface;
    if parts {
        let mut by_part: HashMap<u8, Vec<usize>> = HashMap::new();
        for &i in &vis {
            if part_of[i] != 0 {
                by_part.entry(part_of[i]).or_default().push(i);
            }
        }
        let mut keys: Vec<u8> = by_part.keys().copied().collect();
        keys.sort_unstable();
        for k in keys {
            let tris = &by_part[&k];
            let mut cum = Vec::with_capacity(tris.len());
            let mut acc = 0.0;
            for &i in tris {
                acc += area[i].max(1e-6);
                cum.push(acc);
            }
            for _ in 0..PART_MIN_POINTS.min(surface) {
                let i = tris[pick(&cum, rng.f())];
                let (mut u, mut v) = (rng.f(), rng.f());
                if u + v > 1.0 {
                    u = 1.0 - u;
                    v = 1.0 - v;
                }
                let t = tri[i].map(|k| pos[k as usize]);
                let p = [0, 1, 2].map(|k| t[0][k] * (1.0 - u - v) + t[1][k] * u + t[2][k] * v);
                out.push((p, normal[i], expo[i].sqrt() * 0.55, false, k));
                surface -= 1;
            }
        }
    }
    if !vis.is_empty() {
        let mut cum = Vec::with_capacity(vis.len());
        let mut acc = 0.0;
        for &i in &vis {
            acc += area[i];
            cum.push(acc);
        }
        for _ in 0..surface {
            let i = vis[pick(&cum, rng.f())];
            let (mut u, mut v) = (rng.f(), rng.f());
            if u + v > 1.0 {
                u = 1.0 - u;
                v = 1.0 - v;
            }
            let t = tri[i].map(|k| pos[k as usize]);
            let p = [0, 1, 2].map(|k| t[0][k] * (1.0 - u - v) + t[1][k] * u + t[2][k] * v);
            out.push((p, normal[i], expo[i].sqrt() * 0.55, false, part_of[i]));
        }
    }
    let n = out.len();
    let rows = if parts { 6 } else { 5 };
    let mut px = vec![0u16; n * rows];
    for (i, (p, nr, shade, edge, part)) in out.iter().enumerate() {
        if parts {
            px[5 * n + i] = *part as u16;
        }
        for k in 0..3 {
            px[k * n + i] = ((p[k] * 64.0).round().clamp(-32767.0, 32767.0) as i16) as u16;
        }
        px[3 * n + i] = oct(*nr);
        px[4 * n + i] = ((shade / 1.25 * 255.0).round().clamp(0.0, 255.0) as u16) | if *edge { 1 << 8 } else { 0 };
    }
    (px, n, lines)
}

fn cache_path(glb: &std::path::Path) -> std::path::PathBuf {
    glb.with_extension(format!("holo{VERSION}.bin"))
}

/// The points kept next to a model file, if they're there and current.
pub fn load(glb: &std::path::Path, rev: i32) -> Option<PlanetTex> {
    let b = std::fs::read(cache_path(glb)).ok()?;
    if b.len() < 4 || b.len() % 2 != 0 {
        return None;
    }
    let w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
    let px: Vec<u16> = b[4..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    (w > 0 && w <= u16::MAX as usize && px.len() >= w * 5 && (px.len() - w * 5) % crate::hololines::REC == 0).then(|| {
        let lines = px[w * 5..].to_vec();
        picture(rev, px, w, 5, &lines)
    })
}

/// The points for a model file, from the cache next to it when it's there and current.
pub fn cached(glb: &std::path::Path, m: &Mesh, rev: i32) -> PlanetTex {
    let path = cache_path(glb);
    if let Some(t) = load(glb, rev) {
        return t;
    }
    let t = points(m, rev, SURFACE_POINTS, FOLD_POINTS);
    let mut b = (t.w as u32).to_le_bytes().to_vec();
    for p in t.px.iter() {
        b.extend_from_slice(&p.to_le_bytes());
    }
    let _ = std::fs::write(&path, b);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_survives_the_two_bytes() {
        for n in [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.6, -0.48, 0.64], [-0.3, 0.9, -0.31]] {
            let l = len(n);
            let n = [n[0] / l, n[1] / l, n[2] / l];
            let back = unoct(oct(n));
            assert!(dot(n, back) > 0.995, "{n:?} -> {back:?}");
        }
    }

    #[test]
    fn a_box_gives_points_on_its_outside_with_folds_on_its_edges() {
        // A closed box: every face is outside, its 12 edges are folds.
        let p = [[0., 0., 0.], [2., 0., 0.], [2., 1., 0.], [0., 1., 0.], [0., 0., 1.], [2., 0., 1.], [2., 1., 1.], [0., 1., 1.]];
        let f = [[0, 1, 2, 3], [7, 6, 5, 4], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]];
        let mut tri = Vec::new();
        for q in f {
            tri.push([q[0], q[1], q[2]]);
            tri.push([q[0], q[2], q[3]]);
        }
        let m = Mesh { pos: p.to_vec(), tri };
        let t = points(&m, 7, 600, 300);
        assert_eq!((t.kind, t.h, t.w), (4, 5, 900));
        let n = t.w as usize;
        let mut folds = 0;
        for i in 0..n {
            let x = t.px[i] as i16 as f32 / 64.0;
            let y = t.px[n + i] as i16 as f32 / 64.0;
            let z = t.px[2 * n + i] as i16 as f32 / 64.0;
            // On the box's surface: x spans the longest side (−127..127), y and z ±63.5.
            let on = (x.abs() - 127.0).abs() < 1.0 || (y.abs() - 63.5).abs() < 1.0 || (z.abs() - 63.5).abs() < 1.0;
            assert!(on, "{x} {y} {z}");
            if t.px[4 * n + i] >> 8 & 1 == 1 {
                folds += 1;
                // On an edge: two of the three at their limit.
                let at = [(x.abs() - 127.0).abs() < 1.0, (y.abs() - 63.5).abs() < 1.0, (z.abs() - 63.5).abs() < 1.0];
                assert!(at.iter().filter(|b| **b).count() >= 2, "{x} {y} {z}");
            }
        }
        assert_eq!(folds, 300);
        // The same ship gives the same points.
        assert_eq!(points(&m, 7, 600, 300).px, t.px);
    }
}

#[cfg(test)]
mod dump {
    /// Makes a ship's point file for the simulator: STARSCREEN_GLB=ship.glb (writes ship.holoN.bin).
    #[test]
    #[ignore]
    fn holo_points_file() {
        let Ok(i) = std::env::var("STARSCREEN_GLB") else { return };
        let m = crate::shipmodel::mesh_from_glb(&std::fs::read(&i).unwrap()).unwrap();
        let t0 = std::time::Instant::now();
        let t = super::cached(std::path::Path::new(&i), &m, 1);
        eprintln!("lines {} ({} then {})", t.dlat, t.lat0, t.lon0);
        eprintln!("{} points in {:?}", t.w, t0.elapsed());
    }
}
