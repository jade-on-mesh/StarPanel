//! Navigation maths: where a /showlocation position is on a planet or moon, and the way from there
//! to anywhere else.
//!
//! The game gives positions in metres in the star system's frame. Bodies sit still in that frame
//! and turn about their own +Z axis: one turn every `rot_hours`, starting from `rot_adj` degrees at
//! 2020-01-01 00:00 UTC (the convention StarMap's data and the community tools use). Positions on a
//! body (StarMap's locations) are in kilometres in the body's turning frame. Latitude is up from the
//! equator toward +Z; longitude is atan2(y, x), −180..180, as VerseGuide, PlanetFab's maps and
//! VerseTime count it. StarMap's own longitudes start on the other side of the body (180° away):
//! `from_starmap_lon` turns them into ours.

use std::f64::consts::PI;

pub const EPOCH_UNIX: f64 = 1_577_836_800.0; // 2020-01-01T00:00:00Z

pub type V3 = [f64; 3];

/// What navigation needs to know about a body (or a station, Lagrange point, star…).
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub name: String,
    pub system: String,
    pub kind: String,
    /// Centre, metres, in the system frame.
    pub pos: V3,
    /// Hours for one turn (0: doesn't turn).
    pub rot_hours: f64,
    /// Degrees turned at the epoch.
    pub rot_adj: f64,
    pub radius_m: f64,
    pub om_radius_m: f64,
    pub grid_radius_m: f64,
}

impl Body {
    /// How close counts as being at this body.
    pub fn reach_m(&self) -> f64 {
        self.grid_radius_m.max(self.om_radius_m).max(self.radius_m * 1.5)
    }
    pub fn is_surface(&self) -> bool {
        self.radius_m > 1000.0 && !self.kind.eq_ignore_ascii_case("star")
    }
}

pub fn rad(d: f64) -> f64 {
    d * PI / 180.0
}
pub fn deg(r: f64) -> f64 {
    r * 180.0 / PI
}

/// How far the body has turned at `t` (unix seconds), degrees 0..360.
pub fn turned_deg(b: &Body, t: f64) -> f64 {
    if b.rot_hours == 0.0 {
        return b.rot_adj.rem_euclid(360.0);
    }
    let turns = (t - EPOCH_UNIX) / 3600.0 / b.rot_hours;
    (turns * 360.0 + b.rot_adj).rem_euclid(360.0)
}

fn rot_z(v: V3, d: f64) -> V3 {
    let (s, c) = rad(d).sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn len(v: V3) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
pub fn dist(a: V3, b: V3) -> f64 {
    len(sub(a, b))
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// System metres → the body's turning frame, kilometres.
pub fn to_local_km(b: &Body, pos_m: V3, t: f64) -> V3 {
    let r = rot_z(sub(pos_m, b.pos), -turned_deg(b, t));
    [r[0] / 1000.0, r[1] / 1000.0, r[2] / 1000.0]
}

/// The body's turning frame, kilometres → system metres.
pub fn to_system_m(b: &Body, local_km: V3, t: f64) -> V3 {
    let r = rot_z([local_km[0] * 1000.0, local_km[1] * 1000.0, local_km[2] * 1000.0], turned_deg(b, t));
    [r[0] + b.pos[0], r[1] + b.pos[1], r[2] + b.pos[2]]
}

/// (latitude, longitude −180..180, distance from the centre in km).
pub fn latlon(local_km: V3) -> (f64, f64, f64) {
    let r = len(local_km);
    if r == 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let lat = deg((local_km[2] / r).clamp(-1.0, 1.0).asin());
    (lat, wrap_lon(deg(local_km[1].atan2(local_km[0]))), r)
}

/// A longitude brought into −180..180.
pub fn wrap_lon(lon: f64) -> f64 {
    (lon + 180.0).rem_euclid(360.0) - 180.0
}

/// StarMap's longitude for a place as ours (and VerseGuide's and PlanetFab's): half a turn away.
pub fn from_starmap_lon(lon: f64) -> f64 {
    wrap_lon(lon + 180.0)
}

/// A point `r_km` from the centre at (lat, lon), in the turning frame.
pub fn local_km(lat: f64, lon: f64, r_km: f64) -> V3 {
    let l = rad(lon);
    let p = rad(lat);
    [r_km * p.cos() * l.cos(), r_km * p.cos() * l.sin(), r_km * p.sin()]
}

/// Over the ground: (distance in metres along the surface at radius `r_m`, first heading 0..360,
/// 0 north, 90 east).
pub fn great_circle(lat1: f64, lon1: f64, lat2: f64, lon2: f64, r_m: f64) -> (f64, f64) {
    let (p1, p2, dl) = (rad(lat1), rad(lat2), rad(lon2 - lon1));
    let c = (p1.sin() * p2.sin() + p1.cos() * p2.cos() * dl.cos()).clamp(-1.0, 1.0).acos();
    let h = deg((dl.sin() * p2.cos()).atan2(p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos())).rem_euclid(360.0);
    (c * r_m, h)
}

/// Where you get to from (lat, lon) going `d_m` over the ground on heading `hdg`.
pub fn travel(lat: f64, lon: f64, hdg: f64, d_m: f64, r_m: f64) -> (f64, f64) {
    if r_m <= 0.0 {
        return (lat, lon);
    }
    let a = d_m / r_m;
    let (p1, l1, h) = (rad(lat), rad(lon), rad(hdg));
    let p2 = (p1.sin() * a.cos() + p1.cos() * a.sin() * h.cos()).clamp(-1.0, 1.0).asin();
    let l2 = l1 + (h.sin() * a.sin() * p1.cos()).atan2(a.cos() - p1.sin() * p2.sin());
    (deg(p2), (deg(l2) + 540.0).rem_euclid(360.0) - 180.0)
}

/// The body whose reach covers the position, the nearest of them if several do.
pub fn body_at<'a>(bodies: &'a [Body], pos_m: V3) -> Option<&'a Body> {
    bodies
        .iter()
        .filter(|b| b.reach_m() > 0.0)
        .map(|b| (b, dist(pos_m, b.pos)))
        .filter(|(b, d)| *d <= b.reach_m())
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(b, _)| b)
}

/// The six orbital markers, in the turning frame (km): OM-1 above the north pole, OM-2 the south,
/// OM-3/4 on ±Y, OM-5/6 on ±X.
pub fn orbital_markers(b: &Body) -> [(&'static str, V3); 6] {
    let r = b.om_radius_m / 1000.0;
    [("OM-1", [0.0, 0.0, r]), ("OM-2", [0.0, 0.0, -r]), ("OM-3", [0.0, r, 0.0]), ("OM-4", [0.0, -r, 0.0]), ("OM-5", [r, 0.0, 0.0]), ("OM-6", [-r, 0.0, 0.0])]
}

/// The orbital marker nearest a point in the turning frame (km), and how far it is (m).
pub fn nearest_om(b: &Body, local: V3) -> Option<(&'static str, f64)> {
    if b.om_radius_m <= 0.0 {
        return None;
    }
    orbital_markers(b).into_iter().map(|(n, p)| (n, dist(local, p) * 1000.0)).min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Daylight at a point on a body: whether the star is above the horizon, and in how many seconds
/// it rises and sets next (found by stepping through one turn). The star stays put in the system
/// frame, as bodies don't orbit in the game.
pub struct Sun {
    pub day: bool,
    pub rise_in_s: Option<f64>,
    pub set_in_s: Option<f64>,
}

pub fn sun(b: &Body, star: V3, lat: f64, lon: f64, t: f64) -> Option<Sun> {
    if b.rot_hours <= 0.0 || !b.is_surface() {
        return None;
    }
    let up_local = local_km(lat, lon, 1.0);
    let to_star = sub(star, b.pos);
    let elev = |tt: f64| dot(rot_z(up_local, turned_deg(b, tt)), to_star);
    let day = elev(t) > 0.0;
    let period = b.rot_hours * 3600.0;
    let step = (period / 720.0).max(10.0);
    let (mut rise, mut set) = (None, None);
    let mut prev = elev(t);
    let mut s = step;
    while s <= period + step && (rise.is_none() || set.is_none()) {
        let e = elev(t + s);
        if prev <= 0.0 && e > 0.0 && rise.is_none() {
            rise = Some(s - step * e / (e - prev));
        }
        if prev > 0.0 && e <= 0.0 && set.is_none() {
            set = Some(s - step * e / (e - prev));
        }
        prev = e;
        s += step;
    }
    Some(Sun { day, rise_in_s: rise, set_in_s: set })
}

/// The local solar time at a point on a body, on a 24-hour clock stretched over the body's own day:
/// 12:00 when the star is highest, 00:00 when it's lowest (so 06:00 is about sunrise on the equator).
pub fn local_clock(b: &Body, star: V3, lat: f64, lon: f64, t: f64) -> Option<(u32, u32)> {
    if b.rot_hours <= 0.0 || !b.is_surface() {
        return None;
    }
    let up_local = local_km(lat, lon, 1.0);
    let to_star = sub(star, b.pos);
    let elev = |tt: f64| dot(rot_z(up_local, turned_deg(b, tt)), to_star);
    let period = b.rot_hours * 3600.0;
    // When the star is next highest: the brightest of 1440 steps over one turn.
    let n = 1440;
    let (mut best, mut at) = (f64::MIN, 0.0);
    for i in 0..n {
        let s = period * i as f64 / n as f64;
        let e = elev(t + s);
        if e > best {
            best = e;
            at = s;
        }
    }
    // Noon is `at` seconds away: we're that far before it.
    let since_noon = (period - at).rem_euclid(period);
    let hours = (12.0 + 24.0 * since_noon / period).rem_euclid(24.0);
    let mins = (hours * 60.0).round() as u32 % (24 * 60);
    Some((mins / 60, mins % 60))
}

static AU_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub const AU_M: f64 = 149_597_870_700.0;

/// Distances over 10,000 km in astronomical units (the app's Navigation setting).
pub fn set_au(on: bool) {
    AU_ON.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn au() -> bool {
    AU_ON.load(std::sync::atomic::Ordering::Relaxed)
}

/// Star Citizen's systems are built at a tenth of the lore's size: microTech orbits 43.4 Gm
/// (0.29 AU) from Stanton in the game, 2.9 AU on the ARK star map. AU is the lore's unit, so a
/// game distance in AU is scaled up to the lore's.
pub const LORE_SCALE: f64 = 10.0;

/// "0.213 AU", "1.42 AU" in the lore's scale: three significant figures under 1 AU, two
/// decimals over it.
pub fn fmt_au(m: f64) -> String {
    let v = m * LORE_SCALE / AU_M;
    if v.abs() >= 1.0 {
        return format!("{v:.2} AU");
    }
    let mag = v.abs().log10().floor() as i32;   // -5 for 0.0000668
    let dec = (2 - mag).clamp(3, 8) as usize;
    format!("{v:.dec$} AU")
}

/// "12.4 km", "850 m", "1.2 Gm" … (or "0.0213 AU" with that setting)
pub fn fmt_dist(m: f64) -> String {
    let a = m.abs();
    if au() {
        // From 10 million km in AU; below that plain km ("9,500,000 km"): no Mm or Gm.
        if a >= 1.0e10 {
            return fmt_au(m);
        }
        if a >= 1.0e6 {
            let km = (m / 1000.0).round() as i64;
            let d = km.abs().to_string();
            let mut s = String::new();
            for (i, c) in d.chars().enumerate() {
                if i > 0 && (d.len() - i) % 3 == 0 {
                    s.push(',');
                }
                s.push(c);
            }
            return format!("{}{s} km", if km < 0 { "-" } else { "" });
        }
    }
    if a < 1000.0 {
        format!("{:.0} m", m)
    } else if a < 100_000.0 {
        format!("{:.1} km", m / 1000.0)
    } else if a < 1.0e7 {
        format!("{:.0} km", m / 1000.0)
    } else if a < 1.0e9 {
        format!("{:.1} Mm", m / 1.0e6)
    } else {
        format!("{:.2} Gm", m / 1.0e9)
    }
}

/// "45 s", "12 min", "2 h 05 min".
pub fn fmt_time(s: f64) -> String {
    let s = s.max(0.0).round() as i64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", (s + 30) / 60)
    } else {
        format!("{} h {:02} min", s / 3600, (s % 3600) / 60)
    }
}

/// −180..180: how far to turn from heading `from` to `to` (positive right).
pub fn turn(from: f64, to: f64) -> f64 {
    (to - from + 540.0).rem_euclid(360.0) - 180.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daymar() -> Body {
        // StarMap API v4, ObjectContainer=Daymar.
        Body {
            name: "Daymar".into(),
            system: "Stanton".into(),
            kind: "Planet".into(),
            pos: [-18930539540.0, -2610158765.0, 0.0],
            rot_hours: 2.48000002,
            rot_adj: 117.48224842,
            radius_m: 295000.0,
            om_radius_m: 432850.0,
            grid_radius_m: 590000.0,
        }
    }

    #[test]
    fn starmaps_own_example_place() {
        // Sand Cave #001 on Daymar: (94.70, −48.92, 275.46) km is 68.85°N 152.68° on StarMap, 295.36 km out.
        let (lat, lon, r) = latlon([94.703698105, -48.91564279, 275.455950373]);
        assert!((lat - 68.84554752).abs() < 1e-4, "{lat}");
        assert!((lon - from_starmap_lon(152.68308162)).abs() < 1e-4, "{lon}");
        assert!((r - 295.36).abs() < 0.01, "{r}");
        let back = local_km(lat, lon, r);
        assert!(dist(back, [94.703698105, -48.91564279, 275.455950373]) < 1e-6);
    }

    /// A /showlocation on Nyx I on 2026-12-25 that VerseGuide read as 47.43°, −101.55°, day, sunset
    /// in 23 min. With longitudes counted from the other side the panel showed 02:28, at night.
    #[test]
    fn agrees_with_verseguide_on_nyx_i() {
        let b = Body {
            name: "Nyx I".into(),
            system: "Nyx".into(),
            kind: "Planet".into(),
            pos: [6469339219.763, -3794425469.167, 0.0],
            rot_hours: 2.48,
            rot_adj: 117.37874734,
            radius_m: 1_000_000.0,
            om_radius_m: 1_439_593.0,
            grid_radius_m: 2_000_000.0,
        };
        let star = [0.0, 0.0, 0.0];
        let t = 1_798_228_641.0; // 19:57:21 UTC
        let (lat, lon, _) = latlon(to_local_km(&b, [6468664030.662, -3794467925.878, 736433.135], t));
        assert!((lat - 47.43).abs() < 0.01, "{lat}");
        assert!((lon + 101.55).abs() < 0.1, "{lon}");
        // From VerseGuide's own latitude and longitude, as when it gives the position.
        let s = sun(&b, star, 47.4279, -101.5519, t).unwrap();
        assert!(s.day);
        assert!((s.set_in_s.unwrap() / 60.0 - 23.0).abs() < 1.5, "{:?}", s.set_in_s);
        let (h, _) = local_clock(&b, star, 47.4279, -101.5519, t).unwrap();
        assert_eq!(h, 14);
    }

    #[test]
    fn system_and_local_frames_round_trip() {
        let b = daymar();
        let t = 1_766_000_000.0;
        let local = [124.959683383, -148.641389276, 222.355427661];
        let sys = to_system_m(&b, local, t);
        let again = to_local_km(&b, sys, t);
        assert!(dist(local, again) < 1e-6);
        // The same system position is somewhere else on the body an hour later (it turned).
        let later = to_local_km(&b, sys, t + 3600.0);
        assert!(dist(local, later) > 10.0);
        // One full turn later it's back.
        let turn = to_local_km(&b, sys, t + b.rot_hours * 3600.0);
        assert!(dist(local, turn) < 1e-3);
    }

    #[test]
    fn finds_the_body() {
        let b = daymar();
        let pos = to_system_m(&b, local_km(10.0, 20.0, 296.0), 1.7e9);
        let bodies = vec![b.clone()];
        assert_eq!(body_at(&bodies, pos).map(|b| b.name.as_str()), Some("Daymar"));
        assert!(body_at(&bodies, [0.0, 0.0, 0.0]).is_none());
    }

    #[test]
    fn over_the_ground() {
        // A quarter of the way round the equator, eastward.
        let (d, h) = great_circle(0.0, 0.0, 0.0, 90.0, 1000.0);
        assert!((d - PI / 2.0 * 1000.0).abs() < 1e-6);
        assert!((h - 90.0).abs() < 1e-6);
        let (d, h) = great_circle(0.0, 0.0, 10.0, 0.0, 295000.0);
        assert!((h - 0.0).abs() < 1e-6 && (d - rad(10.0) * 295000.0).abs() < 1e-3);
        let (la, lo) = travel(0.0, 0.0, 90.0, PI / 2.0 * 1000.0, 1000.0);
        assert!(la.abs() < 1e-9 && (lo - 90.0).abs() < 1e-6);
        assert!((turn(350.0, 10.0) - 20.0).abs() < 1e-9 && (turn(10.0, 350.0) + 20.0).abs() < 1e-9);
    }

    #[test]
    fn orbital_markers_and_sun() {
        let b = daymar();
        let (om, d) = nearest_om(&b, [0.0, 0.0, 296.0]).unwrap();
        assert_eq!(om, "OM-1");
        assert!((d - (432.85 - 296.0) * 1000.0).abs() < 1.0);
        let s = sun(&b, [0.0, 0.0, 0.0], 0.0, 0.0, 1.7e9).unwrap();
        assert!(s.rise_in_s.is_some() && s.set_in_s.is_some());
        // On the equator day and night take half a turn each.
        let (r, st) = (s.rise_in_s.unwrap(), s.set_in_s.unwrap());
        assert!(((r - st).abs() - b.rot_hours * 1800.0).abs() < 60.0, "{r} {st}");
        // Halfway between sunrise and sunset is local noon, near enough, and a turn later the clock is back.
        let star = [0.0, 0.0, 0.0];
        let (h1, m1) = local_clock(&b, star, 0.0, 0.0, 1.7e9).unwrap();
        let (h2, m2) = local_clock(&b, star, 0.0, 0.0, 1.7e9 + b.rot_hours * 3600.0).unwrap();
        assert!((h1 * 60 + m1).abs_diff(h2 * 60 + m2) <= 2, "{h1}:{m1} {h2}:{m2}");
        let (h3, _) = local_clock(&b, star, 0.0, 0.0, 1.7e9 + b.rot_hours * 900.0).unwrap();
        assert_eq!((h3 + 24 - h1) % 24, 6, "a quarter turn is six local hours");
    }

    #[test]
    fn formats() {
        assert_eq!(fmt_dist(850.0), "850 m");
        assert_eq!(fmt_dist(12_400.0), "12.4 km");
        assert_eq!(fmt_dist(432_850.0), "433 km");
        assert_eq!(fmt_dist(19.1e9), "19.10 Gm");
        assert_eq!(fmt_time(45.0), "45 s");
        assert_eq!(fmt_time(7500.0), "2 h 05 min");
    }
}

#[cfg(test)]
mod au_tests {
    #[test]
    fn au_text() {
        assert_eq!(super::fmt_au(1.0e7), "0.000668 AU");
        assert_eq!(super::fmt_au(3.19e9), "0.213 AU");
        assert_eq!(super::fmt_au(0.025 * super::AU_M), "0.250 AU");
        assert_eq!(super::fmt_au(0.142 * super::AU_M), "1.42 AU");
        // microTech from Stanton: 43.4 Gm in the game, 2.9 AU in the lore.
        assert_eq!(super::fmt_au(43.44e9), "2.90 AU");
        super::set_au(true);
        assert_eq!(super::fmt_dist(9.5e9), "9,500,000 km");
        assert_eq!(super::fmt_dist(1.2e10), "0.802 AU");
        assert_eq!(super::fmt_dist(4500.0), "4.5 km");
        super::set_au(false);
    }
}
