//! The ship hologram's lines: every edge worth drawing on the full model (panel seams, doors, gun
//! barrels, thruster rings, canopy frames), with the angles each can be seen from.
//!
//! A panel can't sort tens of thousands of triangles to hide the far side of a ship, so it's worked
//! out here, once per ship, on the full model:
//! - An edge is worth drawing where the two surfaces beside it fold, or where a surface ends.
//! - Edges that carry on from each other are joined and straightened, so a curved intake is a few
//!   clean lines and not hundreds of slivers. The longest and sharpest go first, and a line running
//!   alongside one already drawn is left out: it would only fill in the gap between them.
//! - Each line is tested against the model from `DIRS` directions. The panel looks at the few
//!   nearest to its view and fades the line in or out.
//!
//! They travel after the points in picture kind 4 (holo.rs): the header's third float is the number
//! of lines and its fourth `LAYOUT`; its first and second say how many belong to the first level of
//! detail, and to the first two. A panel with older firmware reads the points and stops there.
//! A line is `REC` u16: x y z, x y z (i16, model units × 64), brightness (low byte) and part (high),
//! then a bit per direction.

use std::collections::HashMap;

pub const DIRS: usize = 128;
pub const REC: usize = 7 + DIRS / 16;
pub const LAYOUT: f32 = 1.0;
/// Lines a ship may have. With the points they must fit the panel's 480,000 bytes.
pub const BUDGET: usize = 7000;
const FOLD_DEG: f32 = 28.0;
/// Shorter than this (model units, the ship is 254 long) is a speck on a panel.
pub const MIN_LEN: f32 = 1.6;
/// Lines nearer than this and running the same way are one line. Three helpings: the ship's main
/// lines, well apart, then what fits between them, then the finest. A small picture draws only the
/// first, so its lines stay lines; a bigger one, or zooming in, brings out the rest.
const APART: [f32; 3] = [3.4, 1.9, 1.0];
/// Long lines are cut, so one that goes behind something is only hidden where it does.
const PIECE: f32 = 9.0;
const RES: usize = 1024;

pub type V3 = [f32; 3];
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
fn unit(a: V3) -> V3 {
    let l = len(a).max(1e-9);
    a.map(|x| x / l)
}
fn mix(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// Direction `i` (towards the viewer), spread evenly over the sphere. The panel has the same formula.
pub fn direction(i: usize) -> V3 {
    let y = 1.0 - 2.0 * (i as f32 + 0.5) / DIRS as f32;
    let r = (1.0 - y * y).max(0.0).sqrt();
    let a = i as f32 * 2.399_963_2;
    [r * a.cos(), y, r * a.sin()]
}

struct Edge {
    a: u32,
    b: u32,
    part: u8,
    sharp: f32,
    expo: f32,
}

/// The edges worth drawing, from welded triangles; `expo` is how exposed each triangle is (0..1).
fn edges(pos: &[V3], tri: &[[u32; 3]], part: &[u8], expo: &[f32]) -> Vec<Edge> {
    let mut by: HashMap<(u32, u32), Vec<(u32, u32)>> = HashMap::new();
    for (i, t) in tri.iter().enumerate() {
        for (a, b, c) in [(t[0], t[1], t[2]), (t[1], t[2], t[0]), (t[2], t[0], t[1])] {
            by.entry((a.min(b), a.max(b))).or_default().push((i as u32, c));
        }
    }
    let flat = FOLD_DEG.to_radians();
    let mut out: Vec<Edge> = by
        .into_iter()
        .filter_map(|((a, b), f)| {
            let e = f.iter().map(|x| expo[x.0 as usize]).fold(0.0, f32::max);
            if e <= 0.02 {
                return None;
            }
            let (pa, d) = (pos[a as usize], unit(sub(pos[b as usize], pos[a as usize])));
            // Which way each surface leaves the edge: opposite ways is flat, whatever the winding.
            let away = |c: u32| {
                let v = sub(pos[c as usize], pa);
                let along = dot(v, d);
                unit([0, 1, 2].map(|k| v[k] - d[k] * along))
            };
            let sharp = if f.len() == 1 {
                0.55
            } else {
                let mut fold = 0.0f32;
                for i in 1..f.len() {
                    fold = fold.max(std::f32::consts::PI - dot(away(f[0].1), away(f[i].1)).clamp(-1.0, 1.0).acos());
                }
                if fold < flat {
                    return None;
                }
                0.45 + 0.55 * ((fold - flat) / 1.0).min(1.0)
            };
            Some(Edge { a, b, part: part[f[0].0 as usize], sharp, expo: e })
        })
        .collect();
    out.sort_by_key(|e| (e.a, e.b));
    out
}

struct Chain {
    pts: Vec<V3>,
    part: u8,
    sharp: f32,
    expo: f32,
    len: f32,
}

/// Joins edges that carry on from each other.
fn chains(pos: &[V3], edges: &[Edge]) -> Vec<Chain> {
    let mut at: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        at.entry(e.a).or_default().push(i);
        at.entry(e.b).or_default().push(i);
    }
    let elen = |i: usize| len(sub(pos[edges[i].b as usize], pos[edges[i].a as usize]));
    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_by(|&x, &y| elen(y).total_cmp(&elen(x)).then(x.cmp(&y)));
    let mut used = vec![false; edges.len()];
    let mut out = Vec::new();
    for s in order {
        if used[s] {
            continue;
        }
        used[s] = true;
        let part = edges[s].part;
        let mut ids = std::collections::VecDeque::from([edges[s].a, edges[s].b]);
        let (mut sharp, mut expo, mut total) = (edges[s].sharp * elen(s), edges[s].expo * elen(s), elen(s));
        for front in [false, true] {
            loop {
                let (end, prev) = if front { (ids[0], ids[1]) } else { (ids[ids.len() - 1], ids[ids.len() - 2]) };
                let dir = unit(sub(pos[end as usize], pos[prev as usize]));
                let next = at[&end]
                    .iter()
                    .filter(|&&i| !used[i] && edges[i].part == part)
                    .map(|&i| {
                        let o = if edges[i].a == end { edges[i].b } else { edges[i].a };
                        (i, o, dot(dir, unit(sub(pos[o as usize], pos[end as usize]))))
                    })
                    .filter(|n| n.2 > 0.76)
                    .max_by(|x, y| x.2.total_cmp(&y.2));
                let Some((i, o, _)) = next else { break };
                used[i] = true;
                sharp += edges[i].sharp * elen(i);
                expo += edges[i].expo * elen(i);
                total += elen(i);
                if front {
                    ids.push_front(o);
                } else {
                    ids.push_back(o);
                }
            }
        }
        let l = total.max(1e-6);
        let pts: Vec<V3> = ids.iter().map(|&i| pos[i as usize]).collect();
        out.push(Chain { pts: straighten(&pts, 0.22), part, sharp: sharp / l, expo: expo / l, len: total });
    }
    out
}

/// Fewer corners, none moved by more than `tol` (Douglas-Peucker).
fn straighten(p: &[V3], tol: f32) -> Vec<V3> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let (a, b) = (p[0], p[p.len() - 1]);
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let off = |q: V3| {
        let t = if l2 < 1e-9 { 0.0 } else { (dot(sub(q, a), ab) / l2).clamp(0.0, 1.0) };
        len(sub(q, mix(a, b, t)))
    };
    let (i, d) = (1..p.len() - 1).map(|i| (i, off(p[i]))).fold((0, 0.0), |m, x| if x.1 > m.1 { x } else { m });
    if d <= tol {
        return vec![a, b];
    }
    let mut l = straighten(&p[..=i], tol);
    l.pop();
    l.extend(straighten(&p[i..], tol));
    l
}

/// Where lines already run, and which way, so no two run side by side.
struct Taken {
    apart: f32,
    at: HashMap<(u8, [i32; 3]), Vec<V3>>,
}
impl Taken {
    fn cell(&self, p: V3) -> [i32; 3] {
        p.map(|x| (x / self.apart).floor() as i32)
    }
    fn has(&self, part: u8, p: V3, d: V3) -> bool {
        let c = self.cell(p);
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let k = [c[0] + x, c[1] + y, c[2] + z];
                    // Only the half of the next cell that's within reach.
                    let near = (0..3).all(|i| {
                        let mid = (k[i] as f32 + 0.5) * self.apart;
                        (p[i] - mid).abs() <= self.apart
                    });
                    if near && self.at.get(&(part, k)).is_some_and(|v| v.iter().any(|o| dot(*o, d).abs() > 0.88)) {
                        return true;
                    }
                }
            }
        }
        false
    }
    fn run(&mut self, part: u8, a: V3, b: V3) {
        let (l, d) = (len(sub(b, a)), unit(sub(b, a)));
        let m = (l / 0.5).ceil().max(1.0) as usize;
        for j in 0..=m {
            self.add(part, mix(a, b, j as f32 / m as f32), d);
        }
    }
    fn add(&mut self, part: u8, p: V3, d: V3) {
        let c = self.cell(p);
        let v = self.at.entry((part, c)).or_default();
        if !v.iter().any(|o| dot(*o, d).abs() > 0.97) {
            v.push(d);
        }
    }
}

struct Line {
    a: V3,
    b: V3,
    part: u8,
    light: f32,
    level: u8,
}

fn choose(mut ch: Vec<Chain>, budget: usize, min_len: f32) -> Vec<Line> {
    ch.retain(|c| c.len >= min_len || c.part != 0);
    // A moving part (a wing, a leg) must never be left as a blank.
    let score = |c: &Chain| c.len.min(60.0) * c.sharp * (0.35 + c.expo) * if c.part != 0 { 2.0 } else { 1.0 };
    ch.sort_by(|x, y| score(y).total_cmp(&score(x)));
    // Cut into pieces first: a long line can be partly beside another.
    let mut pieces: Vec<(usize, V3, V3, f32)> = Vec::new();
    for (ci, c) in ch.iter().enumerate() {
        let light = (0.35 + 0.4 * c.sharp + 0.25 * (c.len / 20.0).min(1.0)) * (0.55 + 0.45 * (c.expo * 2.2).min(1.0));
        for w in c.pts.windows(2) {
            let l = len(sub(w[1], w[0]));
            if l < 1e-4 {
                continue;
            }
            let n = (l / PIECE).ceil().max(1.0) as usize;
            pieces.extend((0..n).map(|i| (ci, mix(w[0], w[1], i as f32 / n as f32), mix(w[0], w[1], (i + 1) as f32 / n as f32), light)));
        }
    }
    let mut out: Vec<Line> = Vec::new();
    let mut used = vec![false; pieces.len()];
    for (level, &apart) in APART.iter().enumerate() {
        let mut taken = Taken { apart, at: HashMap::new() };
        for l in &out {
            taken.run(l.part, l.a, l.b);
        }
        let mut i = 0;
        while i < pieces.len() {
            let c = &ch[pieces[i].0];
            let end = i + pieces[i..].iter().take_while(|p| p.0 == pieces[i].0).count();
            let mine: Vec<usize> = (i..end)
                .filter(|&j| {
                    let (_, a, b, _) = pieces[j];
                    let (l, d) = (len(sub(b, a)), unit(sub(b, a)));
                    let m = (l / 0.6).ceil().max(1.0) as usize;
                    !used[j] && (0..m).filter(|&q| taken.has(c.part, mix(a, b, (q as f32 + 0.5) / m as f32), d)).count() * 2 <= m
                })
                .collect();
            for j in mine {
                let (_, a, b, light) = pieces[j];
                used[j] = true;
                taken.run(c.part, a, b);
                out.push(Line { a, b, part: c.part, light, level: level as u8 });
                if out.len() >= budget {
                    return out;
                }
            }
            i = end;
        }
    }
    out
}

/// Sets a bit per line for each direction it can be seen from. `who` limits what can be in the way.
fn look(pos: &[V3], tri: &[[u32; 3]], lines: &[Line]) -> Vec<[u16; DIRS / 16]> {
    let rad = pos.iter().map(|p| len(*p)).fold(1.0f32, f32::max);
    let half = RES as f32 / 2.0;
    let scale = (half - 3.0) / rad;
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out = vec![[0u16; DIRS / 16]; lines.len()];
    let found: Vec<(usize, Vec<bool>)> = std::thread::scope(|s| {
        let work: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut zb = vec![f32::MIN; RES * RES];
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= DIRS {
                            return mine;
                        }
                        let d = direction(i);
                        let up = if d[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
                        let r = unit(cross(up, d));
                        let v = cross(d, r);
                        zb.fill(f32::MIN);
                        let to = |q: V3| [dot(q, r) * scale + half, dot(q, v) * scale + half, dot(q, d)];
                        for t in tri {
                            fill(&mut zb, t.map(|k| to(pos[k as usize])));
                        }
                        mine.push((
                            i,
                            lines
                                .iter()
                                .map(|l| {
                                    [0.2, 0.5, 0.8].iter().filter(|&&t| {
                                        let q = to(mix(l.a, l.b, t));
                                        let (x, y) = (q[0] as usize, q[1] as usize);
                                        // The line lies on the surface: it's hidden only when everything
                                        // around that pixel is in front of it.
                                        let mut back = f32::MAX;
                                        for yy in y.max(1) - 1..=(y + 1).min(RES - 1) {
                                            for xx in x.max(1) - 1..=(x + 1).min(RES - 1) {
                                                back = back.min(zb[yy * RES + xx]);
                                            }
                                        }
                                        q[2] + 0.45 >= back
                                    }).count() >= 2
                                })
                                .collect(),
                        ));
                    }
                })
            })
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    for (i, seen) in found {
        for (o, s) in out.iter_mut().zip(seen) {
            if s {
                o[i / 16] |= 1 << (i % 16);
            }
        }
    }
    out
}

fn fill(zb: &mut [f32], p: [V3; 3]) {
    let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
    if area.abs() < 1e-6 {
        return;
    }
    let lo = |k: usize| p[0][k].min(p[1][k]).min(p[2][k]).floor().max(0.0) as usize;
    let hi = |k: usize| (p[0][k].max(p[1][k]).max(p[2][k]).ceil() as usize).min(RES - 1);
    for y in lo(1)..=hi(1) {
        let py = y as f32 + 0.5;
        for x in lo(0)..=hi(0) {
            let px = x as f32 + 0.5;
            let w0 = ((p[1][0] - px) * (p[2][1] - py) - (p[2][0] - px) * (p[1][1] - py)) / area;
            let w1 = ((p[2][0] - px) * (p[0][1] - py) - (p[0][0] - px) * (p[2][1] - py)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let z = w0 * p[0][2] + w1 * p[1][2] + w2 * p[2][2];
            let q = &mut zb[y * RES + x];
            if z > *q {
                *q = z;
            }
        }
    }
}

/// How many of a ship's lines are in the first level of detail, and in the first two.
pub fn levels(rec: &[u16]) -> (usize, usize) {
    let upto = |k: u16| rec.chunks_exact(REC).filter(|r| r[6] & 3 <= k).count();
    (upto(0), upto(1))
}

/// The lines of a ship, `REC` u16 each, from welded triangles in the −127..127 cube; none that
/// belong to an edge shorter than `min_len`.
pub fn build(pos: &[V3], tri: &[[u32; 3]], part: &[u8], expo: &[f32], budget: usize, min_len: f32) -> Vec<u16> {
    let e = edges(pos, tri, part, expo);
    let lines = choose(chains(pos, &e), budget, min_len);
    let mut seen = look(pos, tri, &lines);
    // A moving part may be stowed in the pose the model is stored in, and hidden there: then it's
    // judged on its own, for when it comes out.
    let moving: std::collections::BTreeSet<u8> = lines.iter().map(|l| l.part).filter(|p| *p != 0).collect();
    for p in moving {
        let count = |b: &[u16]| b.iter().map(|w| w.count_ones()).sum::<u32>();
        let idx: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].part == p).collect();
        let own_tri: Vec<[u32; 3]> = tri.iter().zip(part).filter(|(_, q)| **q == p).map(|(t, _)| *t).collect();
        let own_lines: Vec<Line> = idx.iter().map(|&i| Line { a: lines[i].a, b: lines[i].b, part: p, light: lines[i].light, level: 0 }).collect();
        let own = look(pos, &own_tri, &own_lines);
        let (all, alone): (u32, u32) = (idx.iter().map(|&i| count(&seen[i])).sum(), own.iter().map(|o| count(o)).sum());
        if all * 2 < alone {
            for (&i, o) in idx.iter().zip(own) {
                seen[i] = o;
            }
        }
    }
    let mut out = Vec::with_capacity(lines.len() * REC);
    for (l, s) in lines.iter().zip(&seen) {
        if s.iter().all(|w| *w == 0) {
            continue;
        }
        for v in [l.a, l.b] {
            for x in v {
                out.push(((x * 64.0).round().clamp(-32767.0, 32767.0) as i16) as u16);
            }
        }
        // The level rides in the brightness's lowest two bits.
        out.push((l.light * 255.0).round().clamp(0.0, 255.0) as u16 & 0xFC | l.level as u16 | (l.part as u16) << 8);
        out.extend_from_slice(s);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box, its sides two triangles each.
    fn cube(h: f32) -> (Vec<V3>, Vec<[u32; 3]>) {
        let pos = (0..8).map(|i| [if i & 1 == 0 { -h } else { h }, if i & 2 == 0 { -h } else { h }, if i & 4 == 0 { -h } else { h }]).collect();
        let quad = |a, b, c, d| [[a, b, c], [a, c, d]];
        let tri = [quad(0, 1, 3, 2), quad(4, 5, 7, 6), quad(0, 1, 5, 4), quad(2, 3, 7, 6), quad(0, 2, 6, 4), quad(1, 3, 7, 5)].concat();
        (pos, tri)
    }

    #[test]
    fn a_box_is_its_twelve_edges_and_the_far_ones_are_hidden() {
        let (pos, tri) = cube(50.0);
        let e = edges(&pos, &tri, &[0; 12], &[1.0; 12]);
        assert_eq!(e.len(), 12, "the diagonals across flat sides aren't edges");
        let px = build(&pos, &tri, &[0; 12], &[1.0; 12], 1000, MIN_LEN);
        let n = px.len() / REC;
        assert_eq!(n, 12 * (100.0f32 / PIECE).ceil() as usize);
        // From a corner, nine edges show and three are behind the box.
        let to = unit([1.0, 1.0, 1.0]);
        let near = (0..DIRS).max_by(|&a, &b| dot(direction(a), to).total_cmp(&dot(direction(b), to))).unwrap();
        let shown = px.chunks(REC).filter(|r| r[7 + near / 16] >> (near % 16) & 1 == 1).count();
        assert!((n * 9 / 12 - 2..=n * 9 / 12 + 2).contains(&shown), "{shown} of {n}");
    }

    #[test]
    fn a_line_beside_another_is_left_out() {
        let c = |y: f32, l: f32| Chain { pts: vec![[0.0, y, 0.0], [l, y, 0.0]], part: 0, sharp: 1.0, expo: 1.0, len: l };
        assert_eq!(choose(vec![c(0.1, 8.0), c(0.5, 7.0)], 100, MIN_LEN).len(), 1);
        assert_eq!(choose(vec![c(0.1, 8.0), c(4.5, 7.0)], 100, MIN_LEN).len(), 2);
        // Near enough to wait for a bigger picture, in order.
        let l = choose(vec![c(0.1, 8.0), c(3.0, 7.0)], 100, MIN_LEN);
        assert_eq!(l.iter().map(|l| l.level).collect::<Vec<_>>(), [0, 1]);
    }
}
