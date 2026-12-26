//! Where a recorded flight was (for the replay's maps). The game doesn't send a position, so each
//! leg of the flight (the flying between two quantum jumps) is pinned to what the recording does
//! say, best first:
//!   1. a named place it landed at, or a /showlocation taken during it (or while parked);
//!   2. arriving at a planet: a jump there ends above the side facing where it came from;
//!   3. a jump to or from a leg already placed: the distance and heading of the jump.
//! Between pins the way is dead-reckoned over the ground from speed and heading, and when a leg has
//! two sure pins the drift is shared out along it. A leg with nothing to pin it stays unplaced.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::navcore::{self as nc, Body, V3};
use crate::planet::{self, Surface};
use crate::replay3d::Sample;
use crate::starmap::Data;

/// What the recording says at each sample.
#[derive(Clone, Debug, Default)]
pub struct Clue {
    pub utc: f64,
    pub system: String,
    pub body: String,
    pub place: String,
    pub dest: String,
    pub alt: Option<f32>,
    pub vsi: f32,
    /// Metres left to the target of the jump.
    pub remaining: Option<f32>,
}

/// A position StarScreen or VerseGuide had (nav/track-*.csv).
#[derive(Clone, Debug)]
pub struct Fix {
    pub utc: f64,
    pub body: String,
    pub pos: V3,
}

#[derive(Clone, Debug, Serialize)]
pub struct Place {
    pub n: String,
    pub lat: f64,
    pub lon: f64,
    /// StarMap's category: 2 outposts, 3 caves, 4 wrecks, 5 other.
    pub c: u8,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Leg {
    pub from: usize,
    pub to: usize,
    pub system: String,
    /// The planet or moon it was at.
    pub body: Option<String>,
    pub radius_km: f64,
    /// The station or place it was at when that isn't on a planet.
    pub near: Option<String>,
    /// How it was placed: "place", "fix", "jump", "arrival", or "" when it couldn't be.
    pub how: &'static str,
    pub how_name: String,
    /// Latitude, longitude, altitude (m) for each sample of the leg.
    pub pts: Vec<[f64; 3]>,
    pub center: [f64; 2],
    pub span_km: f64,
    /// The ground's altitude where it landed.
    pub floor: f64,
    pub places: Vec<Place>,
    /// Where the star was overhead.
    pub sun: Option<[f64; 2]>,
    /// Where it was in its system, metres.
    pub at: Option<[f64; 2]>,
    pub at_name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Jump {
    pub from_leg: usize,
    pub to_leg: usize,
    pub dist_m: Option<f64>,
    pub dest: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SysBody {
    pub n: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub on: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Sys {
    pub name: String,
    pub bodies: Vec<SysBody>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Geo {
    pub legs: Vec<Leg>,
    pub jumps: Vec<Jump>,
    pub systems: Vec<Sys>,
    /// StarMap's data was there to place it with.
    pub starmap: bool,
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// The fixes in StarScreen's nav folder. A position read again later (the clipboard still held it)
/// only counts the first time: the player may have been anywhere by then.
pub fn fixes(dir: &Path) -> Vec<Fix> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("track-"))).collect();
    files.sort();
    let mut seen = BTreeSet::new();
    let mut v = Vec::new();
    for f in files {
        for line in std::fs::read_to_string(f).unwrap_or_default().lines().skip(1) {
            // The body's name could hold a comma, never the numbers after it.
            let c: Vec<&str> = line.split(',').collect();
            if c.len() < 9 {
                continue;
            }
            let n = c.len();
            let xyz = &c[n - 3..];
            if !seen.insert(xyz.join(",")) {
                continue;
            }
            let (Ok(t), Ok(x), Ok(y), Ok(z)) = (chrono::DateTime::parse_from_rfc3339(c[0]), xyz[0].parse(), xyz[1].parse(), xyz[2].parse()) else { continue };
            v.push(Fix { utc: t.timestamp() as f64, body: c[2..n - 6].join(","), pos: [x, y, z] });
        }
    }
    v
}

fn surface_body<'a>(data: &'a Data, name: &str) -> Option<&'a Body> {
    let n = norm(name);
    if n.is_empty() {
        return None;
    }
    data.containers.iter().map(|c| &c.body).find(|b| norm(&b.name) == n && b.radius_m >= 50_000.0 && b.is_surface())
}

/// A named place: the body it's on (or near) and its latitude, longitude and height, and where it
/// is in the system.
struct Known {
    body: Option<(String, f64, f64, f64)>,
    system: String,
    pos: V3,
}

fn known(data: &Data, name: &str, system: &str, t: f64) -> Option<Known> {
    let n = norm(name);
    if n.is_empty() {
        return None;
    }
    if let Some(c) = data.containers.iter().find(|c| norm(&c.body.name) == n) {
        return Some(Known { body: None, system: c.body.system.clone(), pos: c.body.pos });
    }
    let same = |s: &str| system.is_empty() || s.eq_ignore_ascii_case(system);
    data.pois.iter().filter(|p| norm(&p.name) == n && same(&p.system)).find_map(|p| {
        let b = &data.container(&p.planet)?.body;
        let pos = nc::to_system_m(b, p.local_km, t);
        let body = (b.radius_m >= 50_000.0).then(|| {
            let (lat, lon, r) = nc::latlon(p.local_km);
            (b.name.clone(), lat, lon, r * 1000.0 - b.radius_m)
        });
        Some(Known { body, system: b.system.clone(), pos })
    })
}

/// The angle a straight jump of `d` metres turns round the body's centre, between two heights.
fn jump_angle(r1: f64, r2: f64, d: f64) -> f64 {
    ((r1 * r1 + r2 * r2 - d * d) / (2.0 * r1 * r2)).clamp(-1.0, 1.0).acos()
}

/// Where a jump along `hdg` from here ends.
fn jump_to(lat: f64, lon: f64, hdg: f64, angle: f64) -> (f64, f64) {
    nc::travel(lat, lon, hdg, angle, 1.0)
}

/// Where a jump that ended here began, when it left along `hdg`.
fn jump_from(lat: f64, lon: f64, hdg: f64, angle: f64) -> (f64, f64) {
    let mut o = nc::travel(lat, lon, hdg + 180.0, angle, 1.0);
    for _ in 0..12 {
        let e = nc::travel(o.0, o.1, hdg, angle, 1.0);
        let (d, b) = nc::great_circle(e.0, e.1, lat, lon, 1.0);
        if d < 1e-7 {
            break;
        }
        o = nc::travel(o.0, o.1, b, d, 1.0);
    }
    o
}

/// The leg flown from sample `i0` outwards both ways over a ball of radius `r`, with `i0` at
/// (lat, lon).
fn reckon(ss: &[Sample], alts: &[f64], i0: usize, lat: f64, lon: f64, r: f64) -> Vec<[f64; 3]> {
    let step = |a: &Sample, b: &Sample, h: f64| -> (f64, f64) {
        // The same way over the ground the shape view draws.
        let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
        (dx.atan2(dy).to_degrees(), dx.hypot(dy) * r / (r + h))
    };
    let mut out = vec![[lat, lon, 0.0]; ss.len()];
    for i in i0 + 1..ss.len() {
        let (hdg, d) = step(&ss[i - 1], &ss[i], alts[i]);
        let p = out[i - 1];
        let q = if d > 0.0 { nc::travel(p[0], p[1], hdg, d, r) } else { (p[0], p[1]) };
        out[i] = [q.0, q.1, 0.0];
    }
    for i in (0..i0).rev() {
        let (hdg, d) = step(&ss[i], &ss[i + 1], alts[i]);
        let p = out[i + 1];
        let q = if d > 0.0 { nc::travel(p[0], p[1], hdg + 180.0, d, r) } else { (p[0], p[1]) };
        out[i] = [q.0, q.1, 0.0];
    }
    for (o, a) in out.iter_mut().zip(alts) {
        o[2] = *a;
        o[1] = nc::wrap_lon(o[1]);
    }
    out
}

struct Pin {
    i: usize,
    lat: f64,
    lon: f64,
    how: &'static str,
    name: String,
}

/// The leg's way through its pins (one or more, in order): reckoned from the first, with the miss
/// at each later one shared out over the distance flown to it.
fn through(ss: &[Sample], alts: &[f64], pins: &[Pin], r: f64) -> Vec<[f64; 3]> {
    let mut out = reckon(ss, alts, pins[0].i, pins[0].lat, pins[0].lon, r);
    for w in pins.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let (miss, brg) = nc::great_circle(out[b.i][0], out[b.i][1], b.lat, b.lon, r);
        let flown = |i: usize| -> f64 { (a.i + 1..=i).map(|k| f64::from((ss[k].x - ss[k - 1].x).hypot(ss[k].y - ss[k - 1].y))).sum() };
        let total = flown(b.i);
        // Two pins far apart with nothing flown between them can't both be right.
        if total < 1.0 || miss > total.max(20_000.0) {
            continue;
        }
        let mut done = 0.0;
        for i in a.i + 1..out.len() {
            if i <= b.i {
                done += f64::from((ss[i].x - ss[i - 1].x).hypot(ss[i].y - ss[i - 1].y));
            }
            let q = nc::travel(out[i][0], out[i][1], brg, miss * (done / total).min(1.0), r);
            out[i][0] = q.0;
            out[i][1] = nc::wrap_lon(q.1);
        }
    }
    out
}

/// Places a flight. `ss` are the replay's samples as reckoned (before its legs are set side by
/// side) and `clues` what the recording says at each.
pub fn place(ss: &[Sample], clues: &[Clue], fixes: &[Fix], data: &Data) -> Geo {
    let mut geo = Geo { starmap: !data.containers.is_empty(), ..Default::default() };
    if ss.is_empty() || ss.len() != clues.len() {
        return geo;
    }
    // The legs: runs of samples outside quantum.
    let mut i = 0;
    while i < ss.len() {
        if ss[i].quantum {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < ss.len() && !ss[j + 1].quantum {
            j += 1;
        }
        geo.legs.push(Leg { from: i, to: j, ..Default::default() });
        i = j + 1;
    }
    let mut alts: Vec<Vec<f64>> = Vec::new();
    for k in 0..geo.legs.len() {
        let (a, b) = (geo.legs[k].from, geo.legs[k].to);
        let c = &clues[a..=b];
        geo.legs[k].system = c.iter().map(|c| c.system.as_str()).find(|s| !s.is_empty()).unwrap_or("").to_owned();
        // The body it was at for longest.
        let mut names: Vec<(&str, usize)> = Vec::new();
        for x in c.iter().filter(|x| !x.body.is_empty()) {
            match names.iter_mut().find(|n| n.0 == x.body) {
                Some(n) => n.1 += 1,
                None => names.push((&x.body, 1)),
            }
        }
        names.sort_by_key(|n| std::cmp::Reverse(n.1));
        let body = names.iter().find_map(|n| surface_body(data, n.0));
        let t = c[0].utc;
        let dest = (a > 0).then(|| clues[..a].iter().rev().take_while(|x| x.body == clues[a - 1].body || !x.dest.is_empty()).map(|x| x.dest.as_str()).find(|d| !d.is_empty())).flatten().unwrap_or("");
        if let Some(b) = body {
            geo.legs[k].body = Some(b.name.clone());
            geo.legs[k].radius_km = b.radius_m / 1000.0;
            geo.legs[k].at = Some([b.pos[0], b.pos[1]]);
            geo.legs[k].at_name = b.name.clone();
        } else {
            // A station: where the game says it was, landed, or where the jump went.
            let name = names.first().map(|n| n.0).filter(|n| known(data, n, "", t).is_some()).unwrap_or(dest);
            if let Some(kn) = known(data, name, "", t) {
                geo.legs[k].near = Some(name.to_owned());
                geo.legs[k].at = Some([kn.pos[0], kn.pos[1]]);
                geo.legs[k].at_name = name.to_owned();
                if geo.legs[k].system.is_empty() {
                    geo.legs[k].system = kn.system;
                }
            }
        }
        // Heights: the game's, else carried on with the climb rate.
        let mut h = c.iter().find_map(|x| x.alt).map_or(0.0, f64::from);
        let mut v = Vec::with_capacity(c.len());
        for (n, x) in c.iter().enumerate() {
            h = x.alt.map_or_else(|| h + if n > 0 { f64::from(x.vsi) * f64::from(ss[a + n].t - ss[a + n - 1].t) } else { 0.0 }, f64::from);
            v.push(h);
        }
        alts.push(v);
    }
    // The jumps between them.
    for k in 1..geo.legs.len() {
        let (a, b) = (geo.legs[k - 1].to, geo.legs[k].from);
        let q = &clues[a..b.max(a + 1)];
        let rem: Vec<f64> = q.iter().filter_map(|c| c.remaining).map(f64::from).filter(|r| *r > 0.0).collect();
        // The dest is shown while it calibrates, before the jump.
        let dest = q.iter().rev().chain(clues[..a].iter().rev().take(4)).map(|c| c.dest.clone()).find(|d| !d.is_empty()).unwrap_or_default();
        geo.jumps.push(Jump { from_leg: k - 1, to_leg: k, dist_m: rem.first().copied(), dest });
    }

    let mut placed: Vec<Option<Vec<[f64; 3]>>> = vec![None; geo.legs.len()];
    // 1. Sure pins: landed at a named place, or a fix.
    for k in 0..geo.legs.len() {
        let Some(b) = geo.legs[k].body.as_deref().and_then(|n| surface_body(data, n)) else { continue };
        let (a, z) = (geo.legs[k].from, geo.legs[k].to);
        let (s, c) = (&ss[a..=z], &clues[a..=z]);
        let mut pins: Vec<Pin> = Vec::new();
        let mut n = 0;
        while n < s.len() {
            if !s[n].landed {
                n += 1;
                continue;
            }
            let mut m = n;
            while m + 1 < s.len() && s[m + 1].landed {
                m += 1;
            }
            if let Some(x) = c[n..=m].iter().find(|x| !x.place.is_empty()) {
                if let Some((bn, lat, lon, _)) = known(data, &x.place, &geo.legs[k].system, x.utc).and_then(|w| w.body) {
                    if norm(&bn) == norm(&b.name) {
                        pins.push(Pin { i: (n + m) / 2, lat, lon, how: "place", name: x.place.clone() });
                    }
                }
            }
            n = m + 1;
        }
        let (t0, t1) = (c[0].utc, c[c.len() - 1].utc);
        for f in fixes.iter().filter(|f| norm(&f.body) == norm(&b.name)) {
            // During the leg, or within ten minutes of it while it was parked at that end.
            let i = if f.utc >= t0 && f.utc <= t1 {
                c.iter().position(|x| x.utc >= f.utc).unwrap_or(0)
            } else if k == 0 && s[0].landed && f.utc < t0 && t0 - f.utc < 600.0 {
                0
            } else if k + 1 == geo.legs.len() && f.utc > t1 && f.utc - t1 < 600.0 && s.iter().rev().take(40).any(|x| x.landed) {
                c.len() - 1
            } else {
                continue;
            };
            let (lat, lon, _) = nc::latlon(nc::to_local_km(b, f.pos, f.utc));
            pins.push(Pin { i, lat, lon, how: "fix", name: String::new() });
        }
        pins.sort_by_key(|p| p.i);
        pins.dedup_by(|b, a| a.i == b.i || (b.i - a.i < 20 && nc::great_circle(a.lat, a.lon, b.lat, b.lon, 1.0).0 < 0.002));
        if pins.is_empty() {
            continue;
        }
        placed[k] = Some(through(s, &alts[k], &pins, b.radius_m));
        geo.legs[k].how = pins[0].how;
        geo.legs[k].how_name = pins.iter().find(|p| !p.name.is_empty()).map(|p| p.name.clone()).unwrap_or_default();
    }
    // 2 and 3. Arrivals at a planet or a named target, then along the jumps from what's placed.
    let along = |geo: &mut Geo, placed: &mut Vec<Option<Vec<[f64; 3]>>>, alts: &[Vec<f64>]| {
        let mut again = true;
        while again {
            again = false;
            for k in 0..geo.legs.len() {
                if placed[k].is_some() {
                    continue;
                }
                let Some(b) = geo.legs[k].body.as_deref().and_then(|n| surface_body(data, n)) else { continue };
                let r = b.radius_m;
                let hop = |j: usize| -> Option<(f64, f64)> {
                    // The way it left (the nose is on the target) and how far it went.
                    let (e, f) = (geo.legs[j].to, geo.legs[j + 1].from);
                    let same = geo.legs[j].body == geo.legs[j + 1].body;
                    let rem: Vec<f64> = clues[e..f].iter().filter_map(|c| c.remaining).map(f64::from).filter(|r| *r > 0.0).collect();
                    let first = *rem.first()?;
                    let (h1, h2) = (*alts[j].last()?, *alts[j + 1].first()?);
                    let hdg = f64::from(ss[(e + 1).min(f)].heading);
                    // It drops out about 10 km short of the target.
                    let d = (first - 10_000.0).max(first * 0.5);
                    (same && first < 2.5 * r).then(|| (hdg, jump_angle(r + h1, r + h2, d)))
                };
                let (a, z) = (geo.legs[k].from, geo.legs[k].to);
                let pin = if k > 0 && placed[k - 1].is_some() && hop(k - 1).is_some() {
                    let (hdg, ang) = hop(k - 1).unwrap();
                    let p = placed[k - 1].as_ref().unwrap().last().copied().unwrap();
                    Some((0usize, jump_to(p[0], p[1], hdg, ang)))
                } else if k + 1 < placed.len() && placed[k + 1].is_some() && hop(k).is_some() {
                    let (hdg, ang) = hop(k).unwrap();
                    let p = placed[k + 1].as_ref().unwrap()[0];
                    Some((z - a, jump_from(p[0], p[1], hdg, ang)))
                } else {
                    None
                };
                if let Some((i, (lat, lon))) = pin {
                    placed[k] = Some(reckon(&ss[a..=z], &alts[k], i, lat, lon, r));
                    geo.legs[k].how = "jump";
                    again = true;
                }
            }
        }
    };
    for k in 1..geo.legs.len() {
        if placed[k].is_some() {
            continue;
        }
        let Some(b) = geo.legs[k].body.as_deref().and_then(|n| surface_body(data, n)) else { continue };
        let (a, z) = (geo.legs[k].from, geo.legs[k].to);
        let t = clues[a].utc;
        let dest = geo.jumps[k - 1].dest.clone();
        // A named target by this body: a station in orbit, an outpost.
        let named = known(data, &dest, &geo.legs[k].system, t).and_then(|w| w.body).filter(|w| norm(&w.0) == norm(&b.name));
        let from = &geo.legs[k - 1];
        let (lat, lon) = if let Some((_, lat, lon, h)) = named {
            if clues[a..=z].iter().all(|c| c.alt.is_none()) {
                alts[k].iter_mut().for_each(|x| *x += h);
            }
            geo.legs[k].how_name = dest;
            (lat, lon)
        } else if from.body.as_deref() != Some(b.name.as_str()) && from.at.is_some() && (norm(&dest) == norm(&b.name) || dest.is_empty()) {
            // Above the side facing where it came from.
            let o = known(data, &from.at_name, &from.system, t).map(|w| w.pos);
            let Some(o) = o.filter(|_| from.system.eq_ignore_ascii_case(&b.system)) else { continue };
            let (lat, lon, _) = nc::latlon(nc::to_local_km(b, o, t));
            (lat, lon)
        } else {
            continue;
        };
        placed[k] = Some(reckon(&ss[a..=z], &alts[k], 0, lat, lon, b.radius_m));
        geo.legs[k].how = "arrival";
    }
    along(&mut geo, &mut placed, &alts);

    for k in 0..geo.legs.len() {
        let Some(pts) = placed[k].take() else { continue };
        let Some(b) = geo.legs[k].body.clone().and_then(|n| surface_body(data, &n).cloned()) else { continue };
        let (a, z) = (geo.legs[k].from, geo.legs[k].to);
        finish(&mut geo.legs[k], pts, &ss[a..=z], clues[a].utc, &b, data);
    }
    systems(&mut geo, data);
    geo
}

/// The middle, size, ground, sun and known places of a placed leg.
fn finish(leg: &mut Leg, pts: Vec<[f64; 3]>, ss: &[Sample], t: f64, b: &Body, data: &Data) {
    let r = b.radius_m;
    let m = pts.iter().fold([0.0; 3], |m, p| {
        let v = nc::local_km(p[0], p[1], 1.0);
        [m[0] + v[0], m[1] + v[1], m[2] + v[2]]
    });
    let (lat, lon, _) = nc::latlon(m);
    let far = pts.iter().map(|p| nc::great_circle(lat, lon, p[0], p[1], r).0).fold(0.0, f64::max) / 1000.0;
    leg.center = [lat, lon];
    let ground: Vec<f64> = ss.iter().zip(&pts).filter(|(s, _)| s.landed).map(|(_, p)| p[2]).collect();
    leg.floor = ground.iter().copied().reduce(f64::min).unwrap_or_else(|| pts.iter().map(|p| p[2]).fold(f64::MAX, f64::min).min(0.0));
    // Wide enough for the way flown, and for how high it was over it.
    let high = (pts.iter().map(|p| p[2]).fold(leg.floor, f64::max) - leg.floor) / 1000.0;
    leg.span_km = (far * 2.0 * 1.35).max(high * 1.6).clamp(6.0, r / 1000.0 * 1.6);
    if let Some(star) = data.star_of(&b.system) {
        let (la, lo, _) = nc::latlon(nc::to_local_km(b, star.body.pos, t));
        leg.sun = Some([la, lo]);
    }
    // Named places round about: outposts and cities first, then the nearest to the way flown.
    let mut v: Vec<(bool, f64, Place)> = data
        .pois_on(&b.name)
        .filter_map(|p| {
            // StarMap keeps the game's own name for some places nobody has named.
            if p.name.contains('_') {
                return None;
            }
            let (la, lo, d) = nc::latlon(p.local_km);
            if (d * 1000.0 - r).abs() > 60_000.0 || nc::great_circle(lat, lon, la, lo, r).0 / 1000.0 > leg.span_km * 0.5 {
                return None;
            }
            let near = pts.iter().step_by((pts.len() / 60).max(1)).map(|q| nc::great_circle(la, lo, q[0], q[1], r).0).fold(f64::MAX, f64::min);
            let c = p.category();
            let here = norm(&p.name) == norm(&leg.how_name);
            Some((here, if c == 2 { near * 0.2 } else { near }, Place { n: p.name.clone(), lat: la, lon: lo, c }))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
    let mut names = BTreeSet::new();
    leg.places = v.into_iter().map(|x| x.2).filter(|p| names.insert(p.n.clone())).take(40).collect();
    leg.pts = pts;
}

/// The star maps of the systems it went through.
fn systems(geo: &mut Geo, data: &Data) {
    let mut names: Vec<String> = Vec::new();
    for l in &geo.legs {
        if !l.system.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(&l.system)) {
            names.push(l.system.clone());
        }
    }
    for n in names {
        let here: Vec<&Leg> = geo.legs.iter().filter(|l| l.system.eq_ignore_ascii_case(&n)).collect();
        let mut bodies: Vec<SysBody> = data
            .containers
            .iter()
            .filter(|c| c.body.system.eq_ignore_ascii_case(&n))
            .filter_map(|c| {
                let b = &c.body;
                // A moon ("stanton2b") sits on its planet at this size: only when it was there.
                let mut code = c.code.chars().rev();
                let moon = code.next().is_some_and(|x| x.is_ascii_lowercase()) && code.next().is_some_and(|x| x.is_ascii_digit());
                let on = here.iter().any(|l| l.at_name == b.name);
                let kind = b.kind.to_lowercase();
                (on || !moon && matches!(kind.as_str(), "planet" | "star" | "jumppoint")).then(|| SysBody { n: crate::career::pretty(&b.name), kind, x: b.pos[0], y: b.pos[1], on })
            })
            .collect();
        for l in &here {
            if let (Some(name), Some(at)) = (&l.near, l.at) {
                let shown = crate::career::pretty(name);
                if !bodies.iter().any(|b| b.n == shown) {
                    bodies.push(SysBody { n: shown, kind: "station".into(), x: at[0], y: at[1], on: true });
                }
            }
        }
        geo.systems.push(Sys { name: n, bodies });
    }
}

type Cached = (PathBuf, std::time::Instant, Arc<Surface>);
static SURFACE: Mutex<Option<Cached>> = Mutex::new(None);

/// PlanetFab's folders to look in: the one set in the app, then the usual ones.
fn map_file(setting: &str, body: &str, layer: u8) -> Option<PathBuf> {
    let mut dirs = vec![crate::planetfab::out_dir(setting)];
    dirs.extend(planet::default_dirs());
    dirs.iter().find_map(|d| planet::find_layer(d, body, layer)).or_else(|| (layer != 0).then(|| dirs.iter().find_map(|d| planet::find_layer(d, body, 0))).flatten())
}

fn surface(setting: &str, body: &str, layer: u8) -> Result<Arc<Surface>> {
    let file = map_file(setting, body, layer).context("no PlanetFab map of that body")?;
    let mut c = SURFACE.lock().expect("surface");
    if let Some((f, at, s)) = c.as_mut() {
        if *f == file {
            *at = std::time::Instant::now();
            return Ok(s.clone());
        }
    }
    let s = Arc::new(Surface::load(&file)?);
    *c = Some((file, std::time::Instant::now(), s.clone()));
    drop(c);
    // A map is tens of megabytes: let go a minute after the last look at it.
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(20));
        let mut c = SURFACE.lock().expect("surface");
        match c.as_ref() {
            Some((_, at, _)) if at.elapsed().as_secs() < 60 => {}
            _ => {
                *c = None;
                break;
            }
        }
    });
    Ok(s)
}

fn png(w: usize, h: usize, rgb: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    e.write_header()?.write_image_data(rgb)?;
    Ok(out)
}

/// The ground around (lat, lon) as seen from above, `km` across, north up: the replay's floor.
pub fn ground_png(setting: &str, body: &str, layer: u8, lat: f64, lon: f64, km: f64, radius_km: f64) -> Result<Vec<u8>> {
    const N: usize = 768;
    let s = surface(setting, body, layer)?;
    let mut rgb = Vec::with_capacity(N * N * 3);
    for y in 0..N {
        let n = (0.5 - (y as f64 + 0.5) / N as f64) * km;
        for x in 0..N {
            let e = ((x as f64 + 0.5) / N as f64 - 0.5) * km;
            let (la, lo) = nc::travel(lat, lon, e.atan2(n).to_degrees(), e.hypot(n), radius_km);
            rgb.extend(s.sample(la, lo));
        }
    }
    png(N, N, &rgb)
}

/// The whole body, for the globe: 1024 × 512, longitude −180 at the left edge.
pub fn globe_png(setting: &str, body: &str, layer: u8) -> Result<Vec<u8>> {
    const W: usize = 1024;
    const H: usize = 512;
    let s = surface(setting, body, layer)?;
    let mut rgb = Vec::with_capacity(W * H * 3);
    for y in 0..H {
        for x in 0..W {
            let mut c = [0u32; 3];
            for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let p = s.sample(90.0 - (y as f64 + dy) / H as f64 * 180.0, (x as f64 + dx) / W as f64 * 360.0 - 180.0);
                for i in 0..3 {
                    c[i] += u32::from(p[i]);
                }
            }
            rgb.extend(c.map(|v| (v / 4) as u8));
        }
    }
    png(W, H, &rgb)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn data() -> Data {
        let oc = json!([
            {"item_id":1,"System":"Stanton","ObjectContainer":"Microtech","InternalName":"Stanton4","Type":"Planet","XCoord":22462085252.0,"YCoord":37185744964.0,"ZCoord":0,"BodyRadius":1000000,"RotationSpeedX":4.12,"RotationAdjustmentX":217.0},
            {"item_id":2,"System":"Stanton","ObjectContainer":"Hurston","InternalName":"Stanton1","Type":"Planet","XCoord":12850457093.0,"YCoord":0,"ZCoord":0,"BodyRadius":1000000,"RotationSpeedX":2.48000002,"RotationAdjustmentX":117.48148217},
            {"item_id":3,"System":"Stanton","ObjectContainer":"Stanton Star","Type":"Star","XCoord":0,"YCoord":0,"ZCoord":0,"BodyRadius":696000000}
        ]);
        let pois = json!([{"item_id":9,"System":"Stanton","Planet":"Hurston","PoiName":"Sakura Sun Magnolia Workcenter","Type":"Distribution Center","Latitude":-26.54520347,"Longitude":75.14520684,"Height":126,"XCoord":-229.37310877,"YCoord":-864.792873355,"ZCoord":-446.960041887}]);
        let mut d = Data { containers: crate::starmap::parse_containers(&oc), pois: crate::starmap::parse_pois(&pois), ..Default::default() };
        d.index();
        d
    }

    fn s(t: f32, quantum: bool, heading: f32, landed: bool) -> Sample {
        Sample { t, heading, quantum, landed, ..Default::default() }
    }
    fn c(utc: f64, body: &str, alt: Option<f32>) -> Clue {
        Clue { utc, system: "Stanton".into(), body: body.into(), alt, ..Default::default() }
    }

    /// A real trip (2026-12-22): microTech to Hurston, then a jump of 492 km on heading 188.6 to the
    /// Sakura Sun workcenter. With no landing to go by, the arrival and the jump alone put the
    /// ship within 40 km of it.
    #[test]
    fn an_arrival_and_a_jump_lead_to_the_right_place() {
        let t = 1_798_002_732.9;
        let ss = vec![s(0.0, false, 0.0, false), s(1.0, true, 0.0, false), s(2.0, false, 0.0, false), s(3.0, true, 188.58, false), s(4.0, false, 0.0, false)];
        let mut cl = vec![c(t - 217.0, "microTech", None), c(t - 100.0, "", None), c(t, "Hurston", Some(50_000.0)), c(t + 1.0, "Hurston", Some(49_806.0)), c(t + 2.0, "Hurston", Some(12_410.0))];
        cl[1].dest = "Hurston".into();
        cl[3].remaining = Some(491_914.0);
        let g = place(&ss, &cl, &[], &data());
        assert_eq!(g.legs.len(), 3);
        assert_eq!((g.legs[1].how, g.legs[2].how), ("arrival", "jump"));
        let p = g.legs[2].pts[0];
        let (d, _) = nc::great_circle(p[0], p[1], -26.545, -104.855, 1000.0);
        assert!(d < 40.0, "{d} km out: {p:?}");
        // The first leg was at microTech but nothing says where: it isn't guessed.
        assert!(g.legs[0].pts.is_empty());
        assert!(g.legs[0].at.is_some());
    }

    #[test]
    fn a_leg_is_pinned_at_both_ends() {
        let d = data();
        let mut ss: Vec<Sample> = (0..11).map(|i| s(i as f32, false, 0.0, i == 10)).collect();
        for (i, x) in ss.iter_mut().enumerate() {
            x.y = i as f32 * 1000.0; // reckoned: 10 km north
        }
        let mut cl: Vec<Clue> = (0..11).map(|i| c(1000.0 + f64::from(i), "Hurston", Some(100.0))).collect();
        cl[10].place = "Sakura Sun Magnolia Workcenter".into();
        // A fix at the start, 12 km south of where it landed: 2 km of drift to share out.
        let b = &d.container("Hurston").unwrap().body;
        let end = nc::latlon([-229.37310877, -864.792873355, -446.960041887]);
        let start = nc::travel(end.0, end.1, 180.0, 12.0, 1000.0);
        let pos = nc::to_system_m(b, nc::local_km(start.0, start.1, 1000.1), 1000.0);
        let g = place(&ss, &cl, &[Fix { utc: 1000.0, body: "Hurston".into(), pos }], &d);
        let l = &g.legs[0];
        let km = |a: [f64; 3], la: f64, lo: f64| nc::great_circle(a[0], a[1], la, lo, 1000.0).0;
        assert!(km(l.pts[0], start.0, start.1) < 0.05);
        assert!(km(l.pts[10], end.0, end.1) < 0.05);
        assert!((km(l.pts[5], end.0, end.1) - 6.0).abs() < 0.1, "half way in the middle");
        assert_eq!(l.how_name, "Sakura Sun Magnolia Workcenter");
    }

    #[test]
    fn a_jump_worked_backwards_starts_where_it_did() {
        let e = jump_to(48.0, 39.0, 139.0, 1.1);
        let o = jump_from(e.0, e.1, 139.0, 1.1);
        assert!(nc::great_circle(o.0, o.1, 48.0, 39.0, 1000.0).0 < 0.2, "{o:?}");
    }

    #[test]
    fn a_fix_read_again_later_counts_once() {
        let d = std::env::temp_dir().join(format!("ss-fixes-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("track-2026-12-23.csv"), "utc,system,body,lat,lon,alt_m,x,y,z\n2026-12-23T20:29:32Z,Nyx,Nyx I,-53.4,-102.5,10,1.0,2.0,3.0\n2026-12-24T00:56:24Z,Nyx,Nyx I,-53.4,-28.2,10,1.0,2.0,3.0\n").unwrap();
        let v = fixes(&d);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].body.as_str(), v[0].pos), ("Nyx I", [1.0, 2.0, 3.0]));
    }
}
