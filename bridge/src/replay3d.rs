//! The 3D flight replay: a recorded flight (recorder.rs) turned into a track the app draws in 3D,
//! with what the panels showed at each moment. The game doesn't send a position, so the track is
//! rebuilt from what it does send: speed and heading give the way over the ground, altitude (or
//! radar altitude, or the climb rate when neither is known) the height. Quantum jumps aren't drawn
//! as distance: the track breaks there and picks up where you arrive.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use serde::Serialize;

use crate::fields_gen::id;
use crate::recorder::Playback;
use crate::snapshot::Snapshot;
use crate::wire::Value;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Sample {
    /// Seconds from the start.
    pub t: f32,
    /// East, north, up in metres (rebuilt).
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub speed: f32,
    pub heading: f32,
    pub shield: Option<f32>,
    pub hull: Option<f32>,
    pub g: f32,
    /// Quantum travel under way.
    pub quantum: bool,
    pub landed: bool,
    pub missile: bool,
    /// The track starts again here (after a jump).
    pub gap: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub t: f32,
    /// "takeoff", "landing", "quantum", "combat", "death".
    pub kind: &'static str,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Replay {
    pub ship: String,
    pub len_s: f32,
    pub samples: Vec<Sample>,
    pub events: Vec<Event>,
    /// Where it was, for the maps.
    pub geo: crate::flightmap::Geo,
}

#[derive(Clone, Debug, Serialize)]
pub struct Listed {
    pub file: String,
    pub ship: String,
    pub when: String,
    pub len_s: f32,
}

/// The recorded flights, newest first.
pub fn list(dir: &Path) -> Vec<Listed> {
    let mut v: Vec<(std::time::SystemTime, Listed)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "vmfr"))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stem = name.trim_end_matches(".vmfr");
            let (stamp, ship) = stem.split_once(' ').unwrap_or((stem, ""));
            let when = chrono::NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S").map(|d| d.format("%b %-d, %H:%M").to_string()).unwrap_or_else(|_| stamp.to_owned());
            let stats: Option<serde_json::Value> = std::fs::read(e.path().with_extension("json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
            // Sitting parked (or lying in a bunk, before those stopped counting) isn't a flight to watch.
            if stats.as_ref().is_some_and(|s| s["dist_m"].as_f64().is_some_and(|d| d < 50.0) && s["qt_jumps"].as_u64() == Some(0)) {
                return None;
            }
            let len_s = stats.as_ref().and_then(|s| s["dur_s"].as_f64()).unwrap_or(0.0) as f32;
            Some((e.metadata().ok()?.modified().ok()?, Listed { file: name.clone(), ship: ship.replace('_', " "), when, len_s }))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|(_, l)| l).take(50).collect()
}

/// A flight file by name, only from the flights folder.
pub fn path_of(dir: &Path, file: &str) -> Result<PathBuf> {
    if file.is_empty() || file.contains(['/', '\\']) || file.contains("..") || !file.ends_with(".vmfr") {
        bail!("not a flight");
    }
    let p = dir.join(file);
    if !p.is_file() {
        bail!("that flight isn't there any more");
    }
    Ok(p)
}

fn f(s: &Snapshot, i: u16) -> Option<f32> {
    match s.get(i) {
        // The game marks "no value" with a huge number (f32::MAX); nothing in a flight is that big.
        Value::F32(v) if v.is_finite() && v.abs() < 1.0e9 => Some(*v),
        _ => None,
    }
}

fn u8v(s: &Snapshot, i: u16) -> Option<u8> {
    match s.get(i) {
        Value::U8(v) => Some(*v),
        _ => None,
    }
}

fn i32v(s: &Snapshot, i: u16) -> Option<i32> {
    match s.get(i) {
        Value::I32(v) => Some(*v),
        _ => None,
    }
}

fn text(s: &Snapshot, i: u16) -> String {
    match s.get(i) {
        Value::Str(v) => v.clone(),
        _ => String::new(),
    }
}

/// `nav_dir` holds StarScreen's position log, for placing the flight.
pub fn load(path: &Path, nav_dir: &Path) -> Result<Replay> {
    let mut p = Playback::load(path)?;
    let len = p.len_s;
    // At most about 3000 samples, at least two a second.
    let step = (len / 3000.0).max(0.5);
    let ship = path.file_stem().map(|s| s.to_string_lossy().split_once(' ').map(|(_, n)| n.replace('_', " ")).unwrap_or_default()).unwrap_or_default();
    let mut samples = Vec::new();
    let mut clues: Vec<crate::flightmap::Clue> = Vec::new();
    let mut events = Vec::new();
    let (mut x, mut y, mut z) = (0.0f32, 0.0f32, 0.0f32);
    let mut heading = 0.0f32;
    let mut prev: Option<(bool, bool, i32, i32)> = None; // landed, quantum, hits, deaths
    let mut last_hit_t = -1000.0f32;
    let mut gap = false;
    let mut t = 0.0f32;
    p.paused = false;
    p.seek(0.0);
    loop {
        // In small steps, so a hop of under half a second isn't missed.
        let (mut hop, mut remaining, mut dest) = (false, None, String::new());
        let parts = (step / 0.1).ceil().max(1.0);
        let mut s = Snapshot::empty();
        for _ in 0..parts as u32 {
            s = p.advance(if t == 0.0 { 0.0 } else { step / parts }).clone();
            if u8v(&s, id::QT_STATE) == Some(4) {
                hop = true;
                remaining = remaining.or(f(&s, id::QT_REMAINING));
            }
            let d = text(&s, id::QT_DEST);
            if !d.is_empty() {
                dest = d;
            }
        }
        let speed = f(&s, id::SPEED).unwrap_or(0.0).abs();
        if let Some(h) = f(&s, id::HEADING) {
            heading = h;
        }
        let vsi = f(&s, id::VSI).unwrap_or(0.0);
        let quantum = hop;
        let landed = matches!(s.get(id::LANDED), Value::Bool(true));
        if quantum {
            gap = true;
        } else if t > 0.0 {
            let horiz = (speed * speed - vsi * vsi).max(0.0).sqrt();
            let a = heading.to_radians();
            x += horiz * a.sin() * step;
            y += horiz * a.cos() * step;
            // Radar altitude isn't used: it sticks at a few tens of metres in space.
            z = f(&s, id::ALTITUDE).unwrap_or(z + vsi * step);
        }
        let hits = i32v(&s, id::HIT_SEQ).unwrap_or(0);
        let deaths = i32v(&s, id::DEATHS).unwrap_or(0);
        if let Some((pl, pq, ph, pd)) = prev {
            if pl && !landed {
                events.push(Event { t, kind: "takeoff", text: "Take-off".into() });
            }
            if !pl && landed {
                events.push(Event { t, kind: "landing", text: "Landed".into() });
            }
            if !pq && quantum {
                events.push(Event { t, kind: "quantum", text: "Quantum jump".into() });
            }
            if hits > ph {
                if t - last_hit_t > 60.0 {
                    events.push(Event { t, kind: "combat", text: "Under fire".into() });
                }
                last_hit_t = t;
            }
            if deaths > pd {
                events.push(Event { t, kind: "death", text: "Killed".into() });
            }
        }
        prev = Some((landed, quantum, hits, deaths));
        clues.push(crate::flightmap::Clue {
            utc: match s.get(id::GAME_TIME_MS) {
                Value::I64(v) => *v as f64 / 1000.0,
                _ => 0.0,
            },
            system: text(&s, id::LOC_SYSTEM),
            body: text(&s, id::LOC_BODY),
            place: text(&s, id::LOC_PLACE),
            dest,
            alt: f(&s, id::ALTITUDE),
            vsi,
            remaining,
        });
        samples.push(Sample {
            t,
            x,
            y,
            z,
            speed,
            heading,
            shield: f(&s, id::SHIELD_LEVEL),
            hull: f(&s, id::HULL),
            g: f(&s, id::G_CUR).unwrap_or(0.0),
            quantum,
            landed,
            missile: matches!(u8v(&s, id::ANN_MISL), Some(3..=6)),
            gap: !quantum && std::mem::take(&mut gap),
        });
        if t >= len {
            break;
        }
        t = (t + step).min(len);
    }
    let fixes = crate::flightmap::fixes(nav_dir);
    let geo = crate::flightmap::place(&samples, &clues, &fixes, &crate::starmap::DATA.lock().expect("starmap"));
    separate_legs(&mut samples);
    // A flight that ended with the hull gone.
    if samples.last().and_then(|s| s.hull).is_some_and(|h| h <= 0.001) && !events.iter().any(|e| e.kind == "death") {
        events.push(Event { t: len, kind: "death", text: "Ship lost".into() });
    }
    Ok(Replay { ship, len_s: len, samples, events, geo })
}

/// A quantum jump ends somewhere else entirely, so the leg after it is set beside the one before
/// (joined by a dashed line on the page) rather than drawn over it.
fn separate_legs(samples: &mut [Sample]) {
    fn xspan(s: &[Sample]) -> (f32, f32) {
        s.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.x), hi.max(p.x)))
    }
    let mut edges: Vec<usize> = vec![0];
    edges.extend((1..samples.len()).filter(|&i| samples[i].gap));
    if edges.len() == 1 {
        return;
    }
    edges.push(samples.len());
    let (lo, hi) = xspan(&samples[..edges[1]]);
    let mut right = hi;
    let mut widest = hi - lo;
    let mut end_y = samples[edges[1] - 1].y;
    for w in edges.windows(2).skip(1) {
        let (a, b) = (w[0], w[1]);
        let (x0, x1) = xspan(&samples[a..b]);
        widest = widest.max(x1 - x0).max(2000.0);
        let dx = right + widest * 0.25 - x0;
        let dy = end_y - samples[a].y;
        for p in &mut samples[a..b] {
            p.x += dx;
            p.y += dy;
        }
        right = x1 + dx;
        end_y = samples[b - 1].y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, gap: bool) -> Sample {
        Sample { t: 0.0, x, y, z: 0.0, speed: 0.0, heading: 0.0, shield: None, hull: None, g: 0.0, quantum: false, landed: false, missile: false, gap }
    }

    #[test]
    fn legs_after_a_jump_sit_beside() {
        let mut v = vec![at(0.0, 0.0, false), at(0.0, 5000.0, false), at(0.0, 0.0, true), at(0.0, 5000.0, false)];
        separate_legs(&mut v);
        assert!(v[2].x > v[1].x + 100.0, "{:?}", v[2]);
        assert_eq!(v[2].y, v[1].y);
        assert_eq!(v[3].y - v[2].y, 5000.0);
    }

    #[test]
    #[ignore]
    fn real_flight() {
        let p = std::path::PathBuf::from(std::env::var("FLIGHT").unwrap());
        let u = std::path::PathBuf::from(std::env::var("NAV_DATA").unwrap());
        let j = |n: &str| -> serde_json::Value { serde_json::from_slice(&std::fs::read(u.join("starmap").join(n)).unwrap()).unwrap() };
        {
            let mut d = crate::starmap::DATA.lock().unwrap();
            d.containers = crate::starmap::parse_containers(&j("containers.json"));
            d.pois = crate::starmap::parse_pois(&j("pois.json"));
            d.index();
        }
        let r = load(&p, &u.join("nav")).unwrap();
        for l in &r.geo.legs {
            println!("leg {:.0}-{:.0}s {} {:?} near {:?} how {}({}) span {:.0} km, start {:.3?} end {:.3?} places {:?}", r.samples[l.from].t, r.samples[l.to].t, l.system, l.body, l.near, l.how, l.how_name, l.span_km, l.pts.first(), l.pts.last(), l.places.iter().take(4).map(|p| &p.n).collect::<Vec<_>>());
        }
        for x in &r.geo.jumps {
            println!("jump {}->{} {:?} {}", x.from_leg, x.to_leg, x.dist_m, x.dest);
        }
        if let Ok(out) = std::env::var("REPLAY_OUT") {
            std::fs::write(out, serde_json::to_string(&r).unwrap()).unwrap();
        }
        let (mut mx, mut my, mut mz) = (0f32, 0f32, 0f32);
        for s in &r.samples {
            mx = mx.max(s.x.abs());
            my = my.max(s.y.abs());
            mz = mz.max(s.z.abs());
        }
        println!("{} {:.0}s {} samples, extent {mx:.0} {my:.0} {mz:.0} m", r.ship, r.len_s, r.samples.len());
        for e in &r.events {
            println!("  {:.0}s {} {}", e.t, e.kind, e.text);
        }
        let top = r.samples.iter().map(|s| s.speed).fold(0f32, f32::max);
        println!("top speed {top:.0}, gaps {}", r.samples.iter().filter(|s| s.gap).count());
    }

    /// What a recording says about where it was, line by line as it changes (FLIGHT=file).
    #[test]
    #[ignore]
    fn clues() {
        let mut p = Playback::load(&std::path::PathBuf::from(std::env::var("FLIGHT").unwrap())).unwrap();
        let st = |s: &Snapshot, i: u16| match s.get(i) { Value::Str(v) => v.clone(), _ => String::new() };
        let mut last = String::new();
        let mut t = 0.0f32;
        p.seek(0.0);
        p.paused = false;
        while t <= p.len_s {
            let s = p.advance(if t == 0.0 { 0.0 } else { 0.5 }).clone();
            let k = format!("sys={} body={} place={} l2={} l3={} | qt={:?} dest={} | landed={:?}", st(&s, id::LOC_SYSTEM), st(&s, id::LOC_BODY), st(&s, id::LOC_PLACE), st(&s, id::LOC_L2), st(&s, id::LOC_L3), u8v(&s, id::QT_STATE), st(&s, id::QT_DEST), s.get(id::LANDED));
            if k != last {
                println!("{t:7.1} {k} rem={:?} alt={:?} spd={:?} hdg={:?} utc={:?}", f(&s, id::QT_REMAINING), f(&s, id::ALTITUDE), f(&s, id::SPEED), f(&s, id::HEADING), s.get(id::GAME_TIME_MS));
                last = k;
            }
            t += 0.5;
        }
        println!("len {}", p.len_s);
    }

    /// Which seats a recording was made in (FLIGHT=file).
    #[test]
    #[ignore]
    fn seats() {
        let mut p = Playback::load(&std::path::PathBuf::from(std::env::var("FLIGHT").unwrap())).unwrap();
        let mut last = String::new();
        let mut t = 0.0f32;
        p.seek(0.0);
        p.paused = false;
        while t <= p.len_s {
            let s = p.advance(if t == 0.0 { 0.0 } else { 0.2 }).clone();
            let k = format!("seat={:?} loco={:?} role={:?} veh={:?} name={:?} landed={:?} power={:?}", s.get(id::SEAT), s.get(id::LOCOMOTION), s.get(id::CREW_ROLE), s.get(id::VEH_PRESENT), s.get(id::VEH_NAME), s.get(id::LANDED), s.get(id::PWR_PLANTS));
            if k != last {
                println!("{t:7.1} {k}");
                last = k;
            }
            t += 0.2;
        }
    }

    /// Where the ship was each time it left the ground (FLIGHT=file).
    #[test]
    #[ignore]
    fn liftoffs() {
        let mut p = Playback::load(&std::path::PathBuf::from(std::env::var("FLIGHT").unwrap())).unwrap();
        p.seek(0.0);
        p.paused = false;
        let (mut t, mut was) = (0.0f32, None);
        while t <= p.len_s {
            let s = p.advance(if t == 0.0 { 0.0 } else { 0.5 }).clone();
            let l = s.get(id::LANDED).clone();
            if was == Some(Value::Bool(true)) && l == Value::Bool(false) {
                println!("LIFT {t:.0} alt={:?} place={:?} l2={:?} l3={:?} l4={:?} body={:?} arm={:?} grav={:?} atmo={:?}", s.get(id::RADAR_ALT), s.get(id::LOC_PLACE), s.get(id::LOC_L2), s.get(id::LOC_L3), s.get(id::LOC_L4), s.get(id::LOC_BODY), s.get(id::ARMISTICE), s.get(id::GRAVITY), s.get(id::PRESSURE));
            }
            was = Some(l);
            t += 0.5;
        }
    }

    /// How a take-off looks in a recording, twice a second (FLIGHT=file FROM=s TO=s).
    #[test]
    #[ignore]
    fn takeoff_numbers() {
        let env = |k: &str| std::env::var(k).unwrap().parse::<f32>().unwrap();
        let mut p = Playback::load(&std::path::PathBuf::from(std::env::var("FLIGHT").unwrap())).unwrap();
        p.seek(0.0);
        p.paused = false;
        let mut t = 0.0f32;
        while t <= p.len_s.min(env("TO")) {
            let s = p.advance(if t == 0.0 { 0.0 } else { 0.5 }).clone();
            if t >= env("FROM") {
                println!("{t:6.1} alt={:?} vsi={:?} spd={:?} landed={:?} gear={:?} eng={:?} thr={:?} place={:?} arm={:?}", s.get(id::RADAR_ALT), s.get(id::VSI), s.get(id::SPEED), s.get(id::LANDED), s.get(id::GEAR), s.get(id::PWR_ENGINES), s.get(id::ANN_THR), s.get(id::LOC_PLACE), s.get(id::ARMISTICE));
            }
            t += 0.5;
        }
    }

    #[test]
    fn only_flight_files() {
        let d = std::env::temp_dir();
        assert!(path_of(&d, "../x.vmfr").is_err());
        assert!(path_of(&d, "a/b.vmfr").is_err());
        assert!(path_of(&d, "notes.txt").is_err());
    }
}
