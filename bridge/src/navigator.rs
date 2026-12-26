//! StarScreen's own navigation: where you are from /showlocation, where you're going from StarMap's
//! places, and the way there, shown on the NAV page and the star map.
//!
//! It fills the same panel fields VerseGuide's card did (vg_*), so the NAV page and the globe work
//! with either; VerseGuide (through VerseMFD) is an option in Settings and wins when it's on and
//! sends a position. Between two /showlocation positions on a planet the bridge carries your
//! position on from the game's speed and heading (shown as estimated).

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::{Arc, LazyLock, Mutex};

use serde_json::{json, Value as J};

use crate::fields_gen::id;
use crate::navcore as nc;
use crate::planet::PlanetTex;
use crate::showloc::{self, Fix};
use crate::snapshot::Snapshot;
use crate::starmap::{self, Data, Mine, Poi, CATEGORIES, DATA};
use crate::verseguide::{self, Vg};
use crate::wire::{truncate_utf8, Value};

/// Where you're going.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Poi(i64),
    Body(i64),
}

impl Target {
    pub fn parse(s: &str) -> Option<Target> {
        let (k, v) = s.split_once(':')?;
        let n = v.parse().ok()?;
        match k {
            "poi" => Some(Target::Poi(n)),
            "body" => Some(Target::Body(n)),
            _ => None,
        }
    }
    pub fn key(&self) -> String {
        match self {
            Target::Poi(n) => format!("poi:{n}"),
            Target::Body(n) => format!("body:{n}"),
        }
    }
}

/// Commands from the panels and the app.
#[derive(Debug, Clone)]
pub enum Cmd {
    Locate,
    Pick(usize),
    Category(u8),
    /// The list moved by this many rows (a finger on it).
    Scroll(i32),
    Page(i32),
    Clear,
    Favourite,
    OpenList,
    Layer,
    TogglePois,
    Set(Target),
    FavouriteOf(Target),
}

impl Cmd {
    /// From a panel's NAV command (op, arg).
    pub fn from_panel(op: u8, arg: i16) -> Option<Cmd> {
        Some(match op {
            1 => Cmd::Locate,
            2 => Cmd::Pick(arg.max(0) as usize),
            3 => Cmd::Category(arg.clamp(0, 11) as u8),
            4 => Cmd::Page(arg as i32),
            10 => Cmd::Scroll(arg as i32),
            5 => Cmd::Clear,
            6 => Cmd::Favourite,
            7 => Cmd::OpenList,
            8 => Cmd::Layer,
            9 => Cmd::TogglePois,
            _ => return None,
        })
    }
}

/// Commands from the app, picked up on the next tick.
pub static APP_CMDS: LazyLock<Mutex<Vec<Cmd>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// What the app shows about navigation.
#[derive(Default, Clone, serde::Serialize)]
pub struct View {
    pub source: String,
    pub here: String,
    pub dest: String,
    pub dest_key: String,
    pub step: String,
    pub distance: String,
    pub eta: String,
    pub fix_age_s: Option<i64>,
    pub data: String,
    pub locate: u8,
    /// Where you are, for distances in the app's search.
    #[serde(skip)]
    pub pos: Option<[f64; 3]>,
    #[serde(skip)]
    pub at: f64,
    #[serde(skip)]
    pub system: String,
    /// The body you're on or near, for the mining helper.
    #[serde(skip)]
    pub body: String,
    /// The local time where you stand on a planet or moon, spoken: "14:20 local time on Daymar, sunset in 40 minutes".
    #[serde(skip)]
    pub local_time: String,
    /// "Sunset in 3 h 05 min", for the panels.
    pub sun_next: String,
}

pub static VIEW: LazyLock<Mutex<View>> = LazyLock::new(|| Mutex::new(View::default()));

/// Where you are now.
#[derive(Debug, Clone)]
struct Here {
    /// System metres at `at`.
    pos: [f64; 3],
    at: f64,
    body: Option<String>,
    system: String,
    lat: f64,
    lon: f64,
    alt_m: f64,
    radius_m: f64,
    estimated: bool,
    /// Placed at a named place the game says you're at, not from /showlocation.
    placed: Option<String>,
}

const LIST_ROWS: usize = 8;
/// Closer than this to a place counts as having been there.
const VISIT_M: f64 = 1500.0;
const ARRIVE_M: f64 = 1000.0;

pub struct Navigator {
    /// Recent positions on a body (lat, lon, radius m, unix s), for the compass on foot.
    trail: std::collections::VecDeque<(f64, f64, f64, f64)>,
    trail_body: Option<String>,
    fixes: Arc<Mutex<Option<Fix>>>,
    last: Option<Fix>,
    prev: Option<(Fix, Option<String>)>,
    here: Option<Here>,
    est_from: Option<(Here, f64)>,
    dest: Option<Target>,
    dest_dist: Option<(f64, f64)>,
    closing: Option<f64>,
    speed: Option<f64>,
    arrived: bool,
    mine: Mine,
    cat: u8,
    /// The first row shown.
    top: usize,
    rows: Vec<Target>,
    total: usize,
    list_dirty: bool,
    /// The destination list as the panels show it (kept between ticks: it's rebuilt every 5 s).
    list_title: String,
    list_rows: String,
    list_hint: String,
    pub layer: u8,
    pub pois_on: bool,
    pts: Option<Arc<PlanetTex>>,
    pts_for: Option<(String, usize, usize)>,
    pts_rev: i32,
    /// Their names, a line each, in the same order.
    pts_names: Option<Arc<PlanetTex>>,
    values: HashMap<&'static str, Value>,
    /// Your track on this body this flight (lat, lon), and which body it's on.
    track: Vec<(f64, f64)>,
    track_body: String,
    vg: Vg,
    /// The game's place name last used to place you (so each arrival places you once).
    placed_for: String,
}

impl Navigator {
    pub fn start(watch_clipboard: bool) -> Self {
        starmap::start();
        let fixes = if watch_clipboard { showloc::start() } else { Arc::new(Mutex::new(None)) };
        Navigator {
            trail: Default::default(),
            trail_body: None,
            fixes,
            last: None,
            prev: None,
            here: None,
            est_from: None,
            dest: None,
            dest_dist: None,
            closing: None,
            speed: None,
            arrived: false,
            mine: Mine::load(),
            cat: 0,
            top: 0,
            rows: Vec::new(),
            total: 0,
            list_dirty: true,
            list_title: String::new(),
            list_rows: String::new(),
            list_hint: String::new(),
            layer: 1,   // biomes when the body has them, else the surface
            pois_on: true,
            pts: None,
            pts_for: None,
            pts_rev: 0,
            pts_names: None,
            values: HashMap::new(),
            track: Vec::new(),
            track_body: String::new(),
            vg: Vg::default(),
            placed_for: String::new(),
        }
    }

    /// The locations on the current body for the globe (PLANET message of kind 3), if any.
    pub fn names(&self) -> Option<Arc<PlanetTex>> {
        self.pts.as_ref().and(self.pts_names.clone())
    }
    pub fn points(&self) -> Option<Arc<PlanetTex>> {
        if self.pois_on { self.pts.clone() } else { None }
    }

    /// (planet, StarMap item) of the destination, for its screenshot.
    pub fn dest_picture(&self) -> Option<(String, i64)> {
        let Some(Target::Poi(n)) = self.dest else { return None };
        DATA.lock().expect("starmap").poi(n).map(|p| (p.planet.clone(), n))
    }

    /// StarMap's screenshot of the place the game says you're at, if StarMap knows it.
    pub fn here_picture(place: &str, body: &str, system: &str) -> Option<(String, i64)> {
        let data = DATA.lock().expect("starmap");
        let body = (!body.is_empty()).then_some(body);
        let system = (!system.is_empty()).then_some(system);
        match_place(&data, place, body, system).or_else(|| match_place(&data, body?, None, system)).map(|p| (p.planet.clone(), p.id))
    }

    pub fn body(&self) -> Option<String> {
        self.here.as_ref().and_then(|h| h.body.clone())
    }

    pub fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Locate => showloc::locate(),
            Cmd::Pick(i) => {
                if let Some(t) = self.rows.get(i).copied() {
                    self.set_dest(Some(t));
                }
            }
            Cmd::Category(k) => {
                self.cat = k.min(11);
                self.top = 0;
                self.list_dirty = true;
            }
            Cmd::Page(d) => {
                // A page on or back; past either end, round to the other.
                let (last, step) = (self.total.saturating_sub(LIST_ROWS) as i64, d as i64 * LIST_ROWS as i64);
                let at = self.top as i64;
                self.top = if step > 0 && at >= last { 0 } else if step < 0 && at == 0 { last } else { (at + step).clamp(0, last) } as usize;
                self.list_dirty = true;
            }
            Cmd::Scroll(d) => {
                self.top = (self.top as i64 + d as i64).clamp(0, self.total.saturating_sub(LIST_ROWS) as i64) as usize;
                self.list_dirty = true;
            }
            Cmd::Clear => self.set_dest(None),
            Cmd::Favourite => {
                if let Some(Target::Poi(n)) = self.dest {
                    self.toggle_fav(n);
                }
            }
            Cmd::FavouriteOf(Target::Poi(n)) => self.toggle_fav(n),
            Cmd::FavouriteOf(_) => {}
            Cmd::OpenList => self.list_dirty = true,
            Cmd::Layer => self.layer = (self.layer + 1) % 2,
            Cmd::TogglePois => self.pois_on = !self.pois_on,
            Cmd::Set(t) => self.set_dest(Some(t)),
        }
    }

    fn toggle_fav(&mut self, n: i64) {
        if let Some(i) = self.mine.favourites.iter().position(|&f| f == n) {
            self.mine.favourites.remove(i);
        } else {
            self.mine.favourites.push(n);
        }
        self.mine.save();
        self.list_dirty = true;
    }

    fn set_dest(&mut self, t: Option<Target>) {
        if self.dest != t {
            self.dest = t;
            self.dest_dist = None;
            self.closing = None;
            self.arrived = false;
            self.list_dirty = true;
            tracing::info!("destination: {}", t.map(|t| t.key()).unwrap_or_else(|| "none".into()));
        }
    }

    /// The destination you've arrived at, if any (its key).
    pub fn arrived_at(&self) -> Option<String> {
        self.dest.filter(|_| self.arrived).map(|t| t.key())
    }

    /// Takes in a new /showlocation position, carries an older one on with the game's speed and
    /// heading, and works out everything the panels show. `live` is the game's telemetry.
    pub fn tick(&mut self, live: &Snapshot) {
        for c in std::mem::take(&mut *APP_CMDS.lock().expect("nav cmds")) {
            self.command(c);
        }
        let now = showloc::now_unix();
        let data = DATA.lock().expect("starmap");
        let new_fix = *self.fixes.lock().expect("fix");
        if let Some(f) = new_fix.filter(|f| Some(f.seq) != self.last.map(|l| l.seq)) {
            let sys = s(live, id::LOC_SYSTEM).filter(|x| !x.is_empty());
            self.take_fix(f, &data, sys.as_deref());
        }
        self.place_by_name(live, now, &data);
        self.estimate(live, now, &data);
        self.values.clear();
        self.vg = Vg::default();
        self.note_trail();
        self.work(live, now, &data);
        if self.list_dirty || (now as i64) % 5 == 0 {
            self.make_list(live, now, &data);
        }
        self.make_points(&data);
        self.publish_view(now, &data);
    }

    /// `system` is the star system the game says you're in. Every system's coordinates start at
    /// its own star, so a position is only looked up among that system's bodies: otherwise a
    /// spot in Nyx could land on Hurston, which sits there in Stanton's frame.
    fn take_fix(&mut self, f: Fix, data: &Data, system: Option<&str>) {
        let all = data.bodies();
        let in_system: Vec<_> = match system {
            Some(sys) if all.iter().any(|b| b.system.eq_ignore_ascii_case(sys)) => {
                all.iter().filter(|b| b.system.eq_ignore_ascii_case(sys)).cloned().collect()
            }
            _ => all,
        };
        let body = nc::body_at(&in_system, f.pos).cloned();
        let mut h = Here { pos: f.pos, at: f.at, body: body.as_ref().map(|b| b.name.clone()), system: String::new(), lat: 0.0, lon: 0.0, alt_m: 0.0, radius_m: 0.0, estimated: false, placed: None };
        if let Some(b) = &body {
            h.system = b.system.clone();
            if b.is_surface() {
                let (la, lo, r) = nc::latlon(nc::to_local_km(b, f.pos, f.at));
                h.lat = la;
                h.lon = lo;
                h.alt_m = r * 1000.0 - b.radius_m;
                h.radius_m = b.radius_m;
            }
        } else if let Some(sys) = system.filter(|sys| in_system.iter().any(|b| b.system.eq_ignore_ascii_case(sys))) {
            // In open space, in the system the game names.
            h.system = in_system.first().map(|b| b.system.clone()).unwrap_or_else(|| sys.to_owned());
        } else {
            // In open space, and the game hasn't said where: the system whose star is nearest.
            h.system = data
                .containers
                .iter()
                .filter(|c| c.body.kind.eq_ignore_ascii_case("star"))
                .min_by(|a, b| nc::dist(a.body.pos, f.pos).total_cmp(&nc::dist(b.body.pos, f.pos)))
                .map(|c| c.body.system.clone())
                .unwrap_or_default();
        }
        // Speed over the ground (or through space) since the last position.
        if let Some((p, pb)) = &self.prev {
            let dt = f.at - p.at;
            if dt > 0.5 && dt < 1800.0 {
                let same = pb == &h.body;
                let d = match (&body, same) {
                    (Some(b), true) if b.is_surface() => nc::dist(nc::to_local_km(b, p.pos, p.at), nc::to_local_km(b, f.pos, f.at)) * 1000.0,
                    _ => nc::dist(p.pos, f.pos),
                };
                self.speed = Some(d / dt);
            }
        }
        // How fast the distance to the destination shrinks.
        if let (Some((d0, t0)), Some(d1)) = (self.dest_dist, self.dest_distance_at(&h, data)) {
            let dt = f.at - t0;
            if dt > 0.5 {
                self.closing = Some((d0 - d1) / dt);
            }
        }
        self.write_track(&h);
        self.visit(&h, data);
        self.prev = Some((f, h.body.clone()));
        self.last = Some(f);
        self.est_from = None;
        self.here = Some(h);
        self.list_dirty = true;
    }

    /// When the game says you've arrived at a place StarMap knows, put you there (accurate to the
    /// place's size, shown as placed by name). A /showlocation newer than the arrival wins.
    fn place_by_name(&mut self, live: &Snapshot, now: f64, data: &Data) {
        let Some(place) = s(live, id::LOC_PLACE) else {
            self.placed_for.clear();
            return;
        };
        let key = place.to_lowercase();
        if key == self.placed_for {
            return;
        }
        self.placed_for = key;
        let body = s(live, id::LOC_BODY);
        let system = s(live, id::LOC_SYSTEM).filter(|x| !x.is_empty());
        let Some(p) = match_place(data, &place, body.as_deref(), system.as_deref()) else { return };
        // A fresh /showlocation already says where you are.
        if self.last.is_some_and(|l| now - l.at < 30.0) {
            return;
        }
        let Some(c) = data.container(&p.planet) else { return };
        // On a planet or moon: from latitude, longitude and height. A station in a belt or at a
        // Lagrange point: StarMap gives its place in the segment's frame, in km.
        let surface = c.body.is_surface();
        let local = if surface { nc::local_km(p.lat, p.lon, c.body.radius_m / 1000.0 + p.height_m / 1000.0) } else { p.local_km };
        let pos = nc::to_system_m(&c.body, local, now);
        let h = Here {
            pos,
            at: now,
            body: surface.then(|| c.body.name.clone()),
            system: c.body.system.clone(),
            lat: p.lat,
            lon: p.lon,
            alt_m: p.height_m,
            radius_m: if surface { c.body.radius_m } else { 0.0 },
            estimated: true,
            placed: Some(p.name.clone()),
        };
        tracing::info!("placed at {} from the game's location (no /showlocation)", p.name);
        self.visit(&h, data);
        self.est_from = None;
        self.here = Some(h);
        self.list_dirty = true;
    }

    /// VerseGuide's live position (its spot on a planet or moon), so StarScreen's own directions
    /// to a destination picked here start from where you really are.
    pub fn vg_position(&mut self, body: &str, lat: f64, lon: f64, alt_m: f64) {
        let now = showloc::now_unix();
        let data = DATA.lock().expect("starmap");
        let Some(c) = data.container(body) else { return };
        if !c.body.is_surface() {
            return;
        }
        let local = nc::local_km(lat, lon, c.body.radius_m / 1000.0 + alt_m / 1000.0);
        let h = Here {
            pos: nc::to_system_m(&c.body, local, now),
            at: now,
            body: Some(c.body.name.clone()),
            system: c.body.system.clone(),
            lat,
            lon,
            alt_m,
            radius_m: c.body.radius_m,
            estimated: false,
            placed: None,
        };
        self.est_from = None;
        self.here = Some(h);
    }

    /// On a planet, between /showlocation positions: carried on from the game's speed and heading.
    fn estimate(&mut self, live: &Snapshot, now: f64, data: &Data) {
        let Some(h) = self.here.clone() else { return };
        let Some(bn) = h.body.clone() else { return };
        // Quantum travel or the game naming another body: the old position is no longer where
        // you are (arriving at Hurston still showed microTech, from Ghost Hollow onwards).
        let game_body = s(live, id::LOC_BODY);
        let quantum = matches!(live.get(id::QT_STATE), crate::wire::Value::U8(4) | crate::wire::Value::I32(4));
        if quantum || game_body.as_deref().is_some_and(|g| !g.is_empty() && !g.eq_ignore_ascii_case(&bn)) {
            if self.last.is_none_or(|l| now - l.at > 30.0) {
                self.here = None;
                self.est_from = None;
                self.list_dirty = true;
            }
            return;
        }
        let Some(c) = data.container(&bn) else { return };
        if !c.body.is_surface() {
            return;
        }
        let (speed, hdg, alt) = (f(live, id::SPEED), f(live, id::HEADING), f(live, id::ALTITUDE));
        let since_fix = now - self.last.map(|l| l.at).unwrap_or(now);
        if since_fix > 900.0 {
            return; // too long ago to trust
        }
        let (base, t0) = match &self.est_from {
            Some((b, t)) => (b.clone(), *t),
            None => (h.clone(), h.at),
        };
        let dt = (now - t0).max(0.0);
        let mut e = base.clone();
        if let (Some(s), Some(hd)) = (speed, hdg) {
            if s > 0.5 && s < 3000.0 && dt > 0.0 {
                let (la, lo) = nc::travel(base.lat, base.lon, hd, s * dt, c.body.radius_m + base.alt_m.max(0.0));
                e.lat = la;
                e.lon = lo;
                e.estimated = true;
            }
        }
        if let Some(a) = alt {
            if (a - e.alt_m).abs() > 1.0 {
                e.alt_m = a;
                e.estimated = true;
            }
        }
        if e.estimated {
            e.pos = nc::to_system_m(&c.body, nc::local_km(e.lat, e.lon, (c.body.radius_m + e.alt_m) / 1000.0), now);
            e.at = now;
            self.est_from = Some((e.clone(), now));
            self.here = Some(e);
        }
    }

    /// System position of a target at time t.
    fn target_pos(&self, t: Target, data: &Data, at: f64) -> Option<([f64; 3], Option<String>)> {
        match t {
            Target::Poi(n) => {
                let p = data.poi(n)?;
                let c = data.container(&p.planet)?;
                Some((nc::to_system_m(&c.body, p.local_km, at), Some(c.body.name.clone())))
            }
            Target::Body(n) => {
                let c = data.container_by_id(n)?;
                Some((c.body.pos, None))
            }
        }
    }

    fn dest_distance_at(&self, h: &Here, data: &Data) -> Option<f64> {
        self.dest.and_then(|t| self.distance_to(h, t, data).map(|d| d.0))
    }

    /// (distance m, heading over the ground when on the same body).
    fn distance_to(&self, h: &Here, t: Target, data: &Data) -> Option<(f64, Option<f64>)> {
        if let (Target::Poi(n), Some(b)) = (t, &h.body) {
            if let Some(p) = data.poi(n) {
                if p.planet.eq_ignore_ascii_case(b) && h.radius_m > 0.0 {
                    let (d, hd) = nc::great_circle(h.lat, h.lon, p.lat, p.lon, h.radius_m);
                    let dz = h.alt_m - p.height_m;
                    return Some(((d * d + dz * dz).sqrt(), Some(hd)));
                }
            }
        }
        let (pos, _) = self.target_pos(t, data, h.at)?;
        let d = match t {
            Target::Body(n) => {
                let r = data.container_by_id(n).map(|c| c.body.radius_m).unwrap_or(0.0);
                (nc::dist(h.pos, pos) - r).max(0.0)
            }
            _ => nc::dist(h.pos, pos),
        };
        Some((d, None))
    }

    fn name_of(t: Target, data: &Data) -> String {
        match t {
            Target::Poi(n) => data.poi(n).map(|p| p.name.clone()).unwrap_or_default(),
            Target::Body(n) => data.container_by_id(n).map(|c| c.body.name.clone()).unwrap_or_default(),
        }
    }

    fn put(&mut self, k: &'static str, v: J) {
        self.vg.values.insert(k.to_owned(), v);
    }

    fn work(&mut self, live: &Snapshot, now: f64, data: &Data) {
        self.vg.state = 3;
        let Some(h) = self.here.clone() else {
            self.vg.msg = "Press Locate, or type /showlocation in chat, to place yourself.".into();
            self.put("link.connected", json!(true));
            return;
        };
        self.put("link.connected", json!(true));
        let container = h.body.as_deref().and_then(|b| data.container(b)).cloned();
        let surface = container.as_ref().is_some_and(|c| c.body.is_surface());
        // Where you are.
        if surface {
            let c = container.as_ref().unwrap();
            self.put("spot.active", json!(true));
            self.put("spot.body_name", json!(c.body.name));
            self.put("spot.lat_deg", json!(h.lat));
            self.put("spot.lon_deg", json!(h.lon));
            self.put("spot.alt_m", json!(h.alt_m));
            self.put("spot.source", json!(if h.estimated { "estimate" } else { "fix" }));
            if let Some(star) = data.star_of(&c.body.system) {
                // Where the star is overhead: the globe's day side is around it.
                if c.body.rot_hours > 0.0 {
                    let (la, lo, _) = nc::latlon(nc::to_local_km(&c.body, star.body.pos, now));
                    self.values.insert("sun_lat", Value::F32(la as f32));
                    self.values.insert("sun_lon", Value::F32(lo as f32));
                }
                if let Some(s) = nc::sun(&c.body, star.body.pos, h.lat, h.lon, now) {
                    self.put("sun.known", json!(true));
                    self.put("sun.is_day", json!(s.day));
                    self.put("sun.line", json!(sun_line(&s)));
                    if let Some(r) = s.rise_in_s {
                        self.put("sun.rise_in_s", json!(r));
                    }
                    if let Some(st) = s.set_in_s {
                        self.put("sun.set_in_s", json!(st));
                    }
                }
            }
            // Your track on this body: a point each time you've moved on a fair way (it starts
            // again on another body).
            if self.track_body != c.body.name {
                self.track_body = c.body.name.clone();
                self.track.clear();
            }
            let far = self.track.last().is_none_or(|&(la, lo)| nc::great_circle(la, lo, h.lat, h.lon, c.body.radius_m).0 > (c.body.radius_m * 0.004).max(500.0));
            if far {
                self.track.push((h.lat, h.lon));
                if self.track.len() > 40 {
                    self.track.remove(0);
                }
            }
            let local = nc::local_km(h.lat, h.lon, (c.body.radius_m + h.alt_m) / 1000.0);
            if let Some((om, d)) = nc::nearest_om(&c.body, local) {
                self.values.insert("om", Value::Str(format!("{om}, {}", nc::fmt_dist(d))));
            }
            if let Some(q) = c.qt_min_alt_m {
                self.values.insert("qt_low", Value::Bool(h.alt_m < q));
            }
            self.values.insert("body_env", Value::Str(env_line(c.temp_min, c.temp_max, c.gravity_g, c.breathable)));
            let on: Vec<&Poi> = data.pois_on(&c.body.name).collect();
            let visited = self.mine.visited_set();
            let seen = on.iter().filter(|p| visited.contains(&p.id)).count();
            self.values.insert("count", Value::Str(format!("{}: {} places, {} visited", c.body.name, on.len(), seen)));
            // The nearest named place, if it's near: not a raw file name ("location_org_a_meteorite_
            // xs_003_closehub-029") nor one hundreds of kilometres off.
            let near = on
                .iter()
                .filter(|p| !raw_name(&p.name))
                .map(|p| (p, nc::great_circle(h.lat, h.lon, p.lat, p.lon, h.radius_m).0))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|(_, d)| *d <= 50_000.0);
            if let Some((p, d)) = near {
                self.values.insert("near", Value::Str(format!("{}, {}", p.name, nc::fmt_dist(d))));
            } else {
                self.values.remove("near");
            }
            let qt = on
                .iter()
                .filter(|p| p.qt_marker == 1 || p.quantum_target)
                .map(|p| (p, nc::great_circle(h.lat, h.lon, p.lat, p.lon, h.radius_m).0))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((p, d)) = qt {
                self.values.insert("qt", Value::Str(format!("{}, {}", p.name, nc::fmt_dist(d))));
            }
        } else {
            self.put("spot.active", json!(false));
            if let Some(c) = &container {
                self.values.insert("near", Value::Str(format!("{}, {}", c.body.name, nc::fmt_dist((nc::dist(h.pos, c.body.pos) - c.body.radius_m).max(0.0)))));
            }
        }
        // Where you're going.
        let Some(t) = self.dest else {
            self.vg.msg = "Pick a destination: press Destination, or use the app.".into();
            return;
        };
        let name = Self::name_of(t, data);
        if name.is_empty() {
            return;
        }
        let Some((d, hdg)) = self.distance_to(&h, t, data) else { return };
        if self.dest_dist.is_none_or(|(_, t0)| h.at - t0 > 0.5) && !h.estimated {
            self.dest_dist = Some((d, h.at));
        }
        self.put("route.active", json!(true));
        self.put("route.to.name", json!(name));
        self.put("route.distance_text", json!(nc::fmt_dist(d)));
        self.arrived = d < ARRIVE_M;
        self.put("route.arrived", json!(self.arrived));
        if self.arrived {
            if let Target::Poi(n) = t {
                if !self.mine.visited.contains(&n) {
                    self.mine.visited.push(n);
                    self.mine.save();
                }
            }
        }
        let poi = if let Target::Poi(n) = t { data.poi(n).cloned() } else { None };
        if let Some(p) = &poi {
            self.put("route.to.lat_deg", json!(p.lat));
            self.put("route.to.lon_deg", json!(p.lon));
            self.card(p, data, now);
        } else if let Target::Body(n) = t {
            if let Some(c) = data.container_by_id(n) {
                self.values.insert("dest_kind", Value::Str(c.body.kind.clone()));
                self.values.insert("dest_env", Value::Str(env_line(c.temp_min, c.temp_max, c.gravity_g, c.breathable)));
            }
        }
        let speed = f(live, id::SPEED).unwrap_or(0.0);
        let heading = f(live, id::HEADING);
        if let Some(hd) = hdg {
            // Same body: steer over the ground.
            self.put("route.heading_deg", json!(hd));
            let far = d > 100_000.0;
            if let Some(cur) = heading.filter(|_| speed > 1.0) {
                let tr = nc::turn(cur, hd);
                let instr = if tr.abs() < 3.0 { "ON COURSE".to_owned() } else { format!("{:.0}° {}", tr.abs(), if tr > 0.0 { "RIGHT" } else { "LEFT" }) };
                self.put("guide.state", json!("steer"));
                self.put("guide.instruction", json!(instr));
                self.put("guide.turn_deg", json!(tr));
                self.put("guide.distance_text", json!(nc::fmt_dist(d)));
                let toward = speed * nc::rad(tr).cos();
                let rate = self.closing.filter(|c| *c > 1.0).unwrap_or(toward);
                if rate > 1.0 {
                    self.put("guide.eta_text", json!(nc::fmt_time(d / rate)));
                }
            } else {
                self.put("guide.state", json!("note"));
                self.put("guide.note", json!(format!("Fly {:03.0}°", hd)));
            }
            if far {
                self.values.insert("step", Value::Str(space_step(&poi, t, data, &h)));
            }
        } else {
            // Another body, or in space.
            let step = space_step(&poi, t, data, &h);
            self.put("guide.state", json!("note"));
            self.put("guide.note", json!(step.clone()));
            self.values.insert("step", Value::Str(step));
            if let Some(rate) = self.closing.filter(|c| *c > 1.0) {
                self.put("guide.eta_text", json!(nc::fmt_time(d / rate)));
            }
        }
    }

    fn card(&mut self, p: &Poi, data: &Data, now: f64) {
        let kind = if p.subtype.is_empty() || p.kind.to_lowercase().contains(&p.subtype.to_lowercase()) { p.kind.clone() } else { format!("{}, {}", p.kind, p.subtype) };
        self.values.insert("dest_kind", Value::Str(kind));
        let mut access = Vec::new();
        let by: Vec<&str> = [(p.foot, "on foot"), (p.vehicle, "vehicle"), (p.ship, "ship")].iter().filter(|(v, _)| *v == Some(true)).map(|(_, s)| *s).collect();
        if !by.is_empty() {
            access.push(format!("Reach {}", by.join(", ")));
        }
        for (v, label) in [(&p.pads, "pads"), (&p.medbay, "med bay"), (&p.terminals, "terminals"), (&p.entries, ""), (&p.defenses, "defences")] {
            if v.is_empty() || v == "0" {
                continue;
            }
            access.push(match (v.as_str(), label) {
                ("1", l) if !l.is_empty() => l.to_owned(),
                (v, "") => v.to_owned(),
                (v, l) => format!("{l}: {v}"),
            });
        }
        if !p.faction.is_empty() {
            access.push(p.faction.clone());
        }
        self.values.insert("info1", Value::Str(access.join(", ")));
        let finds = p.finds();
        self.values.insert("info2", Value::Str(if finds.is_empty() { p.comment.clone() } else { finds }));
        let c = data.container(&p.planet);
        let env = env_line(
            p.temp_min.or(c.and_then(|c| c.temp_min)),
            p.temp_max.or(c.and_then(|c| c.temp_max)),
            p.gravity_g.or(c.and_then(|c| c.gravity_g)),
            c.and_then(|c| c.breathable),
        );
        self.values.insert("dest_env", Value::Str(env));
        let zones: Vec<&str> = [(p.armistice, "Armistice"), (p.no_fly, "No-fly zone"), (p.trespass, "Trespassing")].iter().filter(|z| z.0).map(|z| z.1).collect();
        self.values.insert("zone", Value::Str(zones.join(", ")));
        if let (Some(c), Some(star)) = (c, c.and_then(|c| data.star_of(&c.body.system))) {
            if let Some(s) = nc::sun(&c.body, star.body.pos, p.lat, p.lon, now) {
                self.values.insert("dest_sun", Value::Str(sun_line(&s)));
            }
            if let Some((h, m)) = nc::local_clock(&c.body, star.body.pos, p.lat, p.lon, now) {
                self.values.insert("dest_local", Value::Str(format!("{h:02}:{m:02}")));
            }
        }
    }

    fn visit(&mut self, h: &Here, data: &Data) {
        let Some(b) = &h.body else { return };
        if h.radius_m <= 0.0 {
            return;
        }
        let mut changed = false;
        for p in data.pois_on(b) {
            if !self.mine.visited.contains(&p.id) && nc::great_circle(h.lat, h.lon, p.lat, p.lon, h.radius_m).0 < VISIT_M && (h.alt_m - p.height_m).abs() < 3000.0 {
                self.mine.visited.push(p.id);
                changed = true;
            }
        }
        if changed {
            self.mine.save();
        }
    }

    fn write_track(&self, h: &Here) {
        let dir = crate::paths::data_dir().join("nav");
        let _ = std::fs::create_dir_all(&dir);
        let day = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let path = dir.join(format!("track-{day}.csv"));
        let new = !path.exists();
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            if new {
                let _ = writeln!(f, "utc,system,body,lat,lon,alt_m,x,y,z");
            }
            let _ = writeln!(
                f,
                "{},{},{},{:.6},{:.6},{:.0},{:.3},{:.3},{:.3}",
                chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ"),
                h.system,
                h.body.clone().unwrap_or_default(),
                h.lat,
                h.lon,
                h.alt_m,
                h.pos[0],
                h.pos[1],
                h.pos[2]
            );
        }
    }

    /// The picker's list for the current category and page.
    fn make_list(&mut self, live: &Snapshot, _now: f64, data: &Data) {
        self.list_dirty = false;
        let h = self.here.clone();
        // Without a position, the game still names the system and the place: list what's there,
        // the place's neighbours first.
        let system = h.as_ref().map(|h| h.system.clone()).filter(|s| !s.is_empty()).or_else(|| s(live, id::LOC_SYSTEM).filter(|s| !s.is_empty()));
        let body = h.as_ref().and_then(|h| h.body.clone());
        let anchor: Option<Poi> = if h.is_none() {
            s(live, id::LOC_PLACE).and_then(|pl| match_place(data, &pl, s(live, id::LOC_BODY).as_deref(), system.as_deref()).cloned())
        } else {
            None
        };
        let group = |planet: &str| planet.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_').to_lowercase();
        let fav: std::collections::HashSet<i64> = self.mine.favourites.iter().copied().collect();
        let mut cands: Vec<Target> = Vec::new();
        let mut offers: HashMap<i64, u8> = HashMap::new();
        let on_body = |p: &&Poi| match (&body, &system) {
            (Some(b), _) if data.container(b).is_some_and(|c| c.body.is_surface()) => p.planet.eq_ignore_ascii_case(b),
            (_, Some(s)) => p.system.eq_ignore_ascii_case(s),
            _ => true,
        };
        match self.cat {
            0 => cands.extend(data.pois.iter().filter(on_body).map(|p| Target::Poi(p.id))),
            1 => {
                let wants: Vec<String> = [id::MSN_PLACE, id::QT_DEST].iter().filter_map(|&i| s(live, i)).map(|v| v.to_lowercase()).filter(|v| v.len() > 2).collect();
                for w in &wants {
                    cands.extend(data.pois.iter().filter(|p| { let n = p.name.to_lowercase(); n.contains(w) || w.contains(&n) }).map(|p| Target::Poi(p.id)));
                    cands.extend(data.containers.iter().filter(|c| { let n = c.body.name.to_lowercase(); n == *w || w.contains(&n) }).map(|c| Target::Body(c.id)));
                }
                // The objective names a place StarMap doesn't have (mission sites spawn for the
                // contract): the known places that share its words, in this system.
                if cands.is_empty() {
                    let text = [id::CONTRACT_OBJECTIVE, id::CONTRACT_TITLE].iter().filter_map(|&i| s(live, i)).collect::<Vec<_>>().join(" ");
                    let words = mission_words(&text);
                    let in_sys = |sys: &str| system.as_ref().is_none_or(|s| sys.eq_ignore_ascii_case(s));
                    let mut hits: Vec<(usize, Target)> = Vec::new();
                    for p in data.pois.iter().filter(|p| in_sys(&p.system)) {
                        let hay = format!("{} {}", p.name, p.planet).to_lowercase();
                        let n = words.iter().filter(|w| hay.contains(w.as_str())).count();
                        if n > 0 {
                            hits.push((n, Target::Poi(p.id)));
                        }
                    }
                    hits.sort_by(|a, b| b.0.cmp(&a.0));
                    if let Some(best) = hits.first().map(|h| h.0) {
                        cands.extend(hits.iter().filter(|h| h.0 == best).map(|h| h.1));
                        self.list_hint = format!("\"{}\" isn't on StarMap: places like it", mission_place(&text));
                    }
                }
            }
            2..=5 => cands.extend(data.pois.iter().filter(on_body).filter(|p| p.category() == self.cat).map(|p| Target::Poi(p.id))),
            // Services: anywhere in the system, nearest first.
            8..=11 => {
                let want = crate::services::of_category(self.cat).unwrap_or(0);
                match crate::services::sites() {
                    Some(sites) => {
                        for p in data.pois.iter().filter(|p| system.as_ref().is_none_or(|s| p.system.eq_ignore_ascii_case(s))) {
                            let has = crate::services::at(p, &sites);
                            if has & want != 0 {
                                offers.insert(p.id, has);
                                cands.push(Target::Poi(p.id));
                            }
                        }
                    }
                    None => self.list_hint = "Getting UEX's list of services".into(),
                }
            }
            6 => cands.extend(self.mine.favourites.iter().map(|&n| Target::Poi(n))),
            _ => cands.extend(
                data.containers
                    .iter()
                    .filter(|c| system.as_ref().is_none_or(|s| c.body.system.eq_ignore_ascii_case(s)) && !c.body.kind.eq_ignore_ascii_case("star"))
                    .map(|c| Target::Body(c.id)),
            ),
        }
        let mut seen = std::collections::HashSet::new();
        cands.retain(|t| seen.insert(*t));
        let mut scored: Vec<(Target, Option<f64>)> = cands.into_iter().map(|t| (t, h.as_ref().and_then(|h| self.distance_to(h, t, data).map(|d| d.0)))).collect();
        // Closeness without a position: the same spot as where you are, then the same group of
        // places (People's Service Stations share one), then the rest by name.
        let rank = |t: &Target| -> u8 {
            let (Some(a), Target::Poi(n)) = (&anchor, t) else { return 2 };
            match data.poi(*n) {
                Some(p) if p.id == a.id => 0,
                Some(p) if p.planet.eq_ignore_ascii_case(&a.planet) || group(&p.planet) == group(&a.planet) => 1,
                _ => 2,
            }
        };
        scored.sort_by(|a, b| match (a.1, b.1) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            _ => rank(&a.0).cmp(&rank(&b.0)).then_with(|| Self::name_of(a.0, data).cmp(&Self::name_of(b.0, data))),
        });
        self.total = scored.len();
        self.top = self.top.min(self.total.saturating_sub(LIST_ROWS));
        let shown: Vec<(Target, Option<f64>)> = scored.into_iter().skip(self.top).take(LIST_ROWS).collect();
        self.rows = shown.iter().map(|r| r.0).collect();
        let mut rows = Vec::new();
        for (t, d) in &shown {
            let (name, kind, is_fav) = match t {
                Target::Poi(n) => match data.poi(*n) {
                    Some(p) if offers.contains_key(n) => (p.name.clone(), crate::services::words(offers[n]), fav.contains(n)),
                    Some(p) => (p.name.clone(), if self.cat == 0 || self.cat >= 6 { short_kind(p) } else { p.planet.clone() }, fav.contains(n)),
                    None => (format!("Place {n}"), String::new(), true),
                },
                Target::Body(n) => match data.container_by_id(*n) {
                    Some(c) => (c.body.name.clone(), c.body.kind.clone(), false),
                    None => continue,
                },
            };
            let mut name = name.replace('|', "/");
            name = truncate_utf8(&name, 34).to_owned();
            let dist = d.map(nc::fmt_dist).unwrap_or_else(|| "--".into());
            rows.push(truncate_utf8(&format!("{name}|{dist}|{}|{}", truncate_utf8(&kind.replace('|', "/"), if self.cat >= 8 { 22 } else { 14 }), if is_fav { 1 } else { 0 }), 62).to_owned());
        }
        let title = if self.total == 0 {
            if data.pois.is_empty() { "Getting StarMap's places".to_owned() } else { format!("{}: nothing here", CATEGORIES[self.cat as usize]) }
        } else {
            let a = self.top + 1;
            let head = match (&h, &anchor, &system) {
                (None, Some(p), _) if self.cat == 0 => format!("Near {}", p.name),
                (None, None, Some(sys)) if self.cat == 0 => format!("In {sys}"),
                _ => CATEGORIES[self.cat as usize].to_owned(),
            };
            format!("{} {}-{} of {}", head, a, a + rows.len() - 1, self.total)
        };
        self.list_title = if (self.cat == 1 || (self.cat >= 8 && self.total == 0)) && !self.list_hint.is_empty() { std::mem::take(&mut self.list_hint) } else { self.list_hint.clear(); title };
        self.list_rows = rows.join("\n");
    }

    /// The places on the body you're on, for the globe: per place its latitude and longitude
    /// (hundredths of a degree) and its kind (category, +8 when you've been there).
    fn make_points(&mut self, data: &Data) {
        let Some(b) = self.body() else {
            self.pts = None;
            self.pts_for = None;
            return;
        };
        // In order of note: a panel names the first ones first, and has room for 1000.
        let mut on: Vec<&Poi> = data.pois_on(&b).collect();
        on.sort_by_key(|p| p.note());
        let key = (b.to_lowercase(), on.len(), self.mine.visited.len());
        if self.pts_for.as_ref() == Some(&key) {
            return;
        }
        self.pts_for = Some(key);
        if on.is_empty() {
            self.pts = None;
            return;
        }
        let visited = self.mine.visited_set();
        let n = on.len().min(1000);
        let mut px = vec![0u16; n * 3];
        for (i, p) in on.iter().take(n).enumerate() {
            px[i] = ((p.lat * 100.0).round() as i16) as u16;
            px[n + i] = ((p.lon * 100.0).round() as i16) as u16;
            px[2 * n + i] = p.category() as u16 | if visited.contains(&p.id) { 8 } else { 0 };
        }
        self.pts_rev = self.pts_rev.wrapping_add(1).max(1);
        let mut names: Vec<u8> = on.iter().take(n).flat_map(|p| truncate_utf8(&p.name.replace('\n', " "), 34).bytes().chain([b'\n']).collect::<Vec<u8>>()).collect();
        names.truncate(32_000);
        if names.len() % 2 == 1 {
            names.push(0);
        }
        let words: Vec<u16> = names.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        self.pts_names = Some(Arc::new(PlanetTex { kind: 11, rev: self.pts_rev, w: words.len() as u16, h: 1, lat0: 0.0, lon0: 0.0, dlat: 0.0, dlon: 0.0, px: Arc::new(words) }));
        self.pts = Some(Arc::new(PlanetTex { kind: 3, rev: self.pts_rev, w: n as u16, h: 3, lat0: 0.0, lon0: 0.0, dlat: 0.0, dlon: 0.0, px: Arc::new(px) }));
    }

    fn publish_view(&self, now: f64, data: &Data) {
        let mut v = VIEW.lock().expect("nav view");
        v.data = data.status.clone();
        v.locate = showloc::LOCATE.load(std::sync::atomic::Ordering::Relaxed);
        v.fix_age_s = self.last.map(|l| (now - l.at) as i64);
        v.pos = self.here.as_ref().map(|h| h.pos);
        v.at = self.here.as_ref().map(|h| h.at).unwrap_or(now);
        v.system = self.here.as_ref().map(|h| h.system.clone()).unwrap_or_default();
        v.body = self.here.as_ref().and_then(|h| h.body.clone()).unwrap_or_default();
        v.here = match &self.here {
            Some(h) if h.radius_m > 0.0 => format!("{} {:.3}°, {:.3}°, {}{}", h.body.clone().unwrap_or_default(), h.lat, h.lon, nc::fmt_dist(h.alt_m), if h.estimated { " (estimated)" } else { "" }),
            Some(h) => format!("{} (in space)", h.body.clone().unwrap_or_else(|| h.system.clone())),
            None => String::new(),
        };
        v.sun_next.clear();
        v.local_time = self
            .here
            .as_ref()
            .filter(|h| h.radius_m > 0.0)
            .and_then(|h| {
                let c = data.container(h.body.as_deref()?)?;
                let star = data.star_of(&c.body.system)?;
                let (hh, mm) = nc::local_clock(&c.body, star.body.pos, h.lat, h.lon, now)?;
                let sun = nc::sun(&c.body, star.body.pos, h.lat, h.lon, now);
                let next = match sun {
                    Some(nc::Sun { day: true, set_in_s: Some(t), .. }) => format!(", and the sun sets in {}", spoken_span(t)),
                    Some(nc::Sun { day: false, rise_in_s: Some(t), .. }) => format!(", and the sun rises in {}", spoken_span(t)),
                    _ => String::new(),
                };
                v.sun_next = match nc::sun(&c.body, star.body.pos, h.lat, h.lon, now) {
                    Some(nc::Sun { day: true, set_in_s: Some(t), .. }) => format!("Sunset in {}", nc::fmt_time(t)),
                    Some(nc::Sun { day: false, rise_in_s: Some(t), .. }) => format!("Sunrise in {}", nc::fmt_time(t)),
                    _ => String::new(),
                };
                Some(format!("{hh:02}:{mm:02} local time on {}{next}", c.body.name))
            })
            .unwrap_or_default();
        v.dest_key = self.dest.map(|t| t.key()).unwrap_or_default();
        v.dest = self.dest.map(|t| Self::name_of(t, data)).unwrap_or_default();
        v.distance = self.vg.values.get("route.distance_text").and_then(J::as_str).unwrap_or("").to_owned();
        v.eta = self.vg.values.get("guide.eta_text").and_then(J::as_str).unwrap_or("").to_owned();
        v.step = match self.values.get("step") {
            Some(Value::Str(s)) => s.clone(),
            _ => String::new(),
        };
    }

    /// Fills the panel fields. `verseguide` is true when VerseGuide (through VerseMFD) already
    /// gave the position and directions: then only StarScreen's own extras are added.
    /// Keeps the last positions on a body (only real ones, not estimates).
    fn note_trail(&mut self) {
        let Some(h) = self.here.as_ref().filter(|h| !h.estimated && h.body.is_some()) else { return };
        if self.trail_body != h.body {
            self.trail.clear();
            self.trail_body = h.body.clone();
        }
        let s = (h.lat, h.lon, h.radius_m + h.alt_m, h.at);
        if self.trail.back().is_some_and(|b| b.3 >= s.3) {
            return;
        }
        self.trail.push_back(s);
        while self.trail.len() > 40 || self.trail.front().is_some_and(|f| s.3 - f.3 > 30.0) {
            self.trail.pop_front();
        }
    }

    /// The compass on foot: the way you're walking, from your positions over the last few seconds
    /// (2, deg), or standing still (3) when the position is fresh but you haven't moved; 0 with no
    /// fresh position. The game sends no facing on foot, so a still player gets north up.
    pub fn foot_course(&self, now: f64) -> (u8, Option<f64>) {
        let Some(last) = self.trail.back().copied() else { return (0, None) };
        if now - last.3 > 30.0 {
            return (0, None);
        }
        if now - last.3 < 8.0 {
            for &p in self.trail.iter() {
                if last.3 - p.3 > 12.0 || p.3 >= last.3 {
                    continue;
                }
                let d = great_circle_m(p.0, p.1, last.0, last.1, last.2);
                if d >= 3.0 {
                    return (2, Some(initial_bearing(p.0, p.1, last.0, last.1)));
                }
            }
        }
        (3, None)
    }

    pub fn publish(&self, snap: &mut Snapshot, verseguide: bool, maps: &crate::planet::Maps) {
        // The compass: in a seat the ship's heading, on foot the way you walk.
        {
            let seated = matches!(snap.get(id::LOCOMOTION), Value::U8(3));
            let heading = match snap.get(id::HEADING) { Value::F32(v) => Some(f64::from(*v)), _ => None };
            let (src, deg) = match (seated, heading) {
                (true, Some(h)) => (1u8, Some(h)),
                _ => self.foot_course(showloc::now_unix()),
            };
            snap.put(id::NAV_COURSE_SRC, Value::U8(src));
            snap.put(id::NAV_COURSE, deg.map_or(Value::Absent, |d| Value::F32(d.rem_euclid(360.0) as f32)));
        }
        if verseguide {
            snap.put(id::NAV_SRC, Value::U8(2));
            // VerseGuide gives the position, but a destination picked on a panel or in the app is
            // StarScreen's: with no route of VerseGuide's own, the directions are ours.
            if self.dest.is_some() && matches!(snap.get(id::VG_ROUTE_TO), Value::Absent) {
                let mut own = Snapshot::empty();
                verseguide::publish(&self.vg, &mut own);
                for f in [
                    id::VG_ROUTE_TO, id::VG_ROUTE_DIST, id::VG_ROUTE_HDG, id::VG_GUIDE_STATE, id::VG_GUIDE_INSTR, id::VG_GUIDE_TURN,
                    id::VG_GUIDE_DIST, id::VG_GUIDE_ETA, id::VG_ARRIVED, id::VG_DEST_LAT, id::VG_DEST_LON,
                ] {
                    snap.put(f, own.get(f).clone());
                }
            }
        } else {
            verseguide::publish(&self.vg, snap);
            let src = match &self.here {
                Some(h) if h.placed.is_some() => 3,
                Some(_) => 1,
                None => 0,
            };
            snap.put(id::NAV_SRC, Value::U8(src));
        }
        let now = showloc::now_unix();
        snap.put(id::NAV_FIX_AGE, self.last.map_or(Value::Absent, |l| Value::I32((now - l.at).max(0.0) as i32)));
        let sv = |k: &str| match self.values.get(k) {
            Some(Value::Str(s)) if !s.is_empty() => Value::Str(truncate_utf8(s, 62).to_owned()),
            _ => Value::Absent,
        };
        for (fid, k) in [
            (id::NAV_NEAR, "near"),
            (id::NAV_QT, "qt"),
            (id::NAV_OM, "om"),
            (id::NAV_ZONE, "zone"),
            (id::NAV_DEST_KIND, "dest_kind"),
            (id::NAV_DEST_INFO1, "info1"),
            (id::NAV_DEST_INFO2, "info2"),
            (id::NAV_DEST_ENV, "dest_env"),
            (id::NAV_DEST_SUN, "dest_sun"),
            (id::NAV_DEST_LOCAL, "dest_local"),
            (id::NAV_COUNT, "count"),
            (id::NAV_BODY_ENV, "body_env"),
            (id::NAV_STEP, "step"),
        ] {
            snap.put(fid, sv(k));
        }
        // The local time where you stand: only on a planet or moon (the spoken line starts "HH:MM").
        let lt = VIEW.lock().expect("nav view").local_time.clone();
        let sn = VIEW.lock().expect("nav view").sun_next.clone();
        snap.put(id::NAV_SUN_NEXT, if sn.is_empty() || lt.len() < 5 { Value::Absent } else { Value::Str(sn) });
        snap.put(id::NAV_LOCAL_TIME, if lt.len() >= 5 { Value::Str(lt[..5].to_owned()) } else { Value::Absent });
        for (fid, k) in [(id::NAV_SUN_LAT, "sun_lat"), (id::NAV_SUN_LON, "sun_lon")] {
            snap.put(fid, match self.values.get(k) { Some(Value::F32(v)) => Value::F32(*v), _ => Value::Absent });
        }
        snap.put(
            id::NAV_TRACK,
            if self.track.len() >= 2 {
                Value::Str(self.track.iter().map(|(a, b)| format!("{a:.2},{b:.2}")).collect::<Vec<_>>().join(";"))
            } else {
                Value::Absent
            },
        );
        snap.put(id::NAV_QT_LOW, match self.values.get("qt_low") { Some(Value::Bool(b)) => Value::Bool(*b), _ => Value::Absent });
        snap.put(id::NAV_LOCATE, Value::U8(showloc::LOCATE.load(std::sync::atomic::Ordering::Relaxed)));
        snap.put(id::NAV_LIST_CAT, Value::U8(self.cat));
        snap.put(id::NAV_LIST_TITLE, if self.list_title.is_empty() { Value::Absent } else { Value::Str(truncate_utf8(&self.list_title, 62).to_owned()) });
        snap.put(id::NAV_SPEED, self.speed.map_or(Value::Absent, |v| Value::F32(v as f32)));
        snap.put(id::NAV_FAV, Value::Bool(matches!(self.dest, Some(Target::Poi(n)) if self.mine.favourites.contains(&n))));
        let rows: Vec<String> = self.list_rows.lines().map(str::to_owned).collect();
        snap.put(id::NAV_LIST_N, Value::U8(rows.len() as u8));
        for i in 0..LIST_ROWS {
            snap.put(id::NAV_LIST0 + i as u16, rows.get(i).map_or(Value::Absent, |r| Value::Str(r.clone())));
        }
        // The globe's layers.
        let mut have = 0u8;
        if maps.has_surface {
            have |= 1;
        }
        if maps.has_biomes {
            have |= 2;
        }
        if self.pts.is_some() {
            have |= 4;
        }
        snap.put(id::NAV_LAYERS, Value::U8(have));
        snap.put(id::NAV_LAYER, Value::U8(self.layer));
        snap.put(id::NAV_POIS_ON, Value::Bool(self.pois_on));
        snap.put(id::NAV_PTS_REV, self.points().map_or(Value::Absent, |p| Value::I32(p.rev)));
        snap.put(id::NAV_BIOME, maps.biome_here.clone().map_or(Value::Absent, |b| Value::Str(truncate_utf8(&b, 62).to_owned())));
    }
}

fn f(s: &Snapshot, i: u16) -> Option<f64> {
    match s.get(i) {
        Value::F32(v) if v.is_finite() => Some(*v as f64),
        _ => None,
    }
}

fn s(snap: &Snapshot, i: u16) -> Option<String> {
    match snap.get(i) {
        Value::Str(v) if !v.is_empty() => Some(v.clone()),
        _ => None,
    }
}

fn short_kind(p: &Poi) -> String {
    let k = if p.kind.is_empty() { p.subtype.clone() } else { p.kind.clone() };
    k
}

fn sun_line(s: &nc::Sun) -> String {
    match (s.day, s.set_in_s, s.rise_in_s) {
        (true, Some(t), _) => format!("Day, sunset in {}", nc::fmt_time(t)),
        (false, _, Some(t)) => format!("Night, sunrise in {}", nc::fmt_time(t)),
        (true, None, _) => "Day".into(),
        (false, _, None) => "Night".into(),
    }
}

pub fn env_line(tmin: Option<f64>, tmax: Option<f64>, g: Option<f64>, air: Option<bool>) -> String {
    let mut v = Vec::new();
    match (tmin, tmax) {
        (Some(a), Some(b)) if a != b => v.push(format!("{a:.0} to {b:.0} °C")),
        (Some(a), _) | (_, Some(a)) => v.push(format!("{a:.0} °C")),
        _ => {}
    }
    if let Some(g) = g {
        v.push(format!("{g:.2} g"));
    }
    match air {
        Some(true) => v.push("breathable air".into()),
        Some(false) => v.push("no breathable air".into()),
        None => {}
    }
    v.join(", ")
}

/// How to get to a place that's on another body or far away: quantum to its own beacon, to the
/// beacon StarMap names nearest it (then fly the heading StarMap gives), or to the body's orbital
/// marker nearest it, then down.
fn space_step(poi: &Option<Poi>, t: Target, data: &Data, h: &Here) -> String {
    if let Some(p) = poi {
        if p.qt_marker == 1 || p.quantum_target {
            return format!("Quantum to {}", p.name);
        }
        if let Some((name, rest)) = split_next(&p.next_qt) {
            return format!("Quantum to {name}, then fly {rest}");
        }
        if let Some(c) = data.container(&p.planet) {
            let same = h.body.as_deref().is_some_and(|b| b.eq_ignore_ascii_case(&p.planet));
            if let Some((om, _)) = nc::nearest_om(&c.body, p.local_km) {
                return if same {
                    format!("Fly to {:.1}°{}, {:.1}°{}", p.lat.abs(), if p.lat >= 0.0 { "N" } else { "S" }, p.lon.abs(), if p.lon >= 0.0 { "E" } else { "W" })
                } else {
                    format!("Quantum to {} {om}, then down to {:.1}°, {:.1}°", c.body.name, p.lat, p.lon)
                };
            }
        }
        return format!("Fly to {}", p.name);
    }
    format!("Quantum to {}", Navigator::name_of(t, data))
}

/// StarMap's place for a name the game shows, on the body the game names (if it does).
/// The place an objective names: "Go to Keeger Belt Wreck Site" -> "Keeger Belt Wreck Site".
fn mission_place(text: &str) -> String {
    let t = text.lines().next().unwrap_or(text).trim();
    for lead in ["go to ", "travel to ", "head to ", "return to ", "deliver to ", "deliver ", "investigate ", "visit ", "reach "] {
        if t.to_lowercase().starts_with(lead) {
            return t[lead.len()..].trim().to_owned();
        }
    }
    t.to_owned()
}

/// The words of an objective that can name a place (long, not "the", "site", "go"...).
fn mission_words(text: &str) -> Vec<String> {
    const SKIP: &[&str] = &["travel", "deliver", "collect", "return", "contract", "mission", "location", "inside", "around", "within", "items", "cargo", "package", "packages", "site", "sites", "area"];
    let place = mission_place(text).to_lowercase();
    let mut v: Vec<String> = place
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 5 && !SKIP.contains(w))
        .map(str::to_owned)
        .collect();
    v.dedup();
    v
}

/// `system` is the star system the game says you're in: a place in another system never matches
/// (a room at a Nyx station once "placed" you on Hurston by a shared name).
fn match_place<'a>(data: &'a Data, place: &str, body: Option<&str>, system: Option<&str>) -> Option<&'a Poi> {
    let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let want = norm(place);
    if want.len() < 4 {
        return None;
    }
    // Only when StarMap knows places in that system, so a system it spells differently still works.
    let system = system.filter(|sys| data.pois.iter().any(|p| p.system.eq_ignore_ascii_case(sys)));
    let in_system = |p: &&Poi| system.is_none_or(|sys| p.system.eq_ignore_ascii_case(sys));
    // The game's "body" is sometimes the place itself (a station in a belt): then look all over
    // the system.
    let body = body.filter(|b| !data.is_not_a_body(b));
    let on_body = |p: &&Poi| body.is_none_or(|b| p.planet.eq_ignore_ascii_case(b)) && in_system(p);
    let pool: Vec<&Poi> = match body {
        Some(b) if data.by_body.contains_key(&b.to_lowercase()) => data.pois_on(b).filter(in_system).collect(),
        _ => data.pois.iter().filter(on_body).collect(),
    };
    if let Some(p) = pool.iter().find(|p| norm(&p.name) == want) {
        return Some(p);
    }
    // One name inside the other ("Shubin SCD-1" / "Shubin Mining Facility SCD-1"): only when
    // exactly one place fits, so a vague name never places you at the wrong one.
    let close: Vec<&&Poi> = pool
        .iter()
        .filter(|p| {
            let n = norm(&p.name);
            want.len() >= 8 && n.len() >= 8 && (n.contains(&want) || want.contains(&n))
        })
        .collect();
    if close.len() == 1 {
        Some(close[0])
    } else {
        None
    }
}

/// "Shubin Mining Facility SCD-1 at 126.6° for 1.8 km" → ("Shubin Mining Facility SCD-1", "127° for 1.8 km").
fn split_next(s: &str) -> Option<(String, String)> {
    let (name, rest) = s.rsplit_once(" at ")?;
    let (ang, dist) = rest.split_once(" for ")?;
    let a: f64 = ang.trim().trim_end_matches('°').trim().parse().ok()?;
    Some((name.trim().to_owned(), format!("{:03.0}° for {}", a, dist.trim())))
}

/// Where you are and the way on, to be said out loud.
pub fn spoken() -> String {
    let v = VIEW.lock().expect("nav view").clone();
    if v.here.is_empty() {
        return "Position unknown. Say locate, or type slash show location.".into();
    }
    let mut out = String::new();
    if v.dest.is_empty() {
        out.push_str("No destination.");
    } else {
        out.push_str(&format!("{}, {}.", v.dest, v.distance.replace("km", "kilometres").replace(" m", " metres")));
        if !v.step.is_empty() {
            out.push_str(&format!(" {}.", v.step.replace('°', " degrees")));
        }
        if !v.eta.is_empty() {
            out.push_str(&format!(" Arriving in {}.", v.eta.replace("min", "minutes").replace(" s", " seconds")));
        }
    }
    out
}

/// The nearest places of these StarMap kinds (or with these parts in their names, "name:…"), in
/// your system: (name, body, distance text), nearest first; with no position yet, the first few.
pub fn nearest_of(kinds: &[String], limit: usize) -> Vec<(String, String, Option<String>)> {
    let data = DATA.lock().expect("starmap");
    let view = VIEW.lock().expect("nav view").clone();
    let sys = view.system.to_lowercase();
    let mut out: Vec<(Option<f64>, (String, String, Option<String>))> = Vec::new();
    for p in &data.pois {
        if !sys.is_empty() && p.system.to_lowercase() != sys {
            continue;
        }
        let (t, n) = (p.kind.to_lowercase(), p.name.to_lowercase());
        let fits = kinds.iter().any(|k| match k.strip_prefix("name:") {
            Some(part) => n.contains(part),
            None => k.to_lowercase() == t,
        });
        if !fits {
            continue;
        }
        let d = data.container(&p.planet).and_then(|c| view.pos.map(|pos| nc::dist(pos, nc::to_system_m(&c.body, p.local_km, view.at))));
        out.push((d, (p.name.clone(), p.planet.clone(), d.map(nc::fmt_dist))));
    }
    out.sort_by(|a, b| match (a.0, b.0) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    });
    out.into_iter().take(limit).map(|x| x.1).collect()
}

/// The nearest places in your system that offer a service (services.rs): name, distance.
pub fn nearest_service(want: u8, sites: &[crate::services::Site], limit: usize) -> Vec<(String, Option<String>)> {
    let data = DATA.lock().expect("starmap");
    let view = VIEW.lock().expect("nav view").clone();
    let mut out: Vec<(Option<f64>, String)> = data
        .pois
        .iter()
        .filter(|p| view.system.is_empty() || p.system.eq_ignore_ascii_case(&view.system))
        .filter(|p| crate::services::at(p, sites) & want != 0)
        .map(|p| (data.container(&p.planet).and_then(|c| view.pos.map(|pos| nc::dist(pos, nc::to_system_m(&c.body, p.local_km, view.at)))), p.name.clone()))
        .collect();
    out.sort_by(|a, b| a.0.unwrap_or(f64::MAX).total_cmp(&b.0.unwrap_or(f64::MAX)));
    out.into_iter().take(limit).map(|(d, n)| (n, d.map(nc::fmt_dist))).collect()
}

/// The StarMap kind and name of the place you're at (or nearest to, within 2 km), if known.
pub fn here_place() -> Option<(String, String)> {
    let data = DATA.lock().expect("starmap");
    let view = VIEW.lock().expect("nav view").clone();
    let pos = view.pos?;
    let mut best: Option<(f64, &starmap::Poi)> = None;
    for p in &data.pois {
        let Some(c) = data.container(&p.planet) else { continue };
        let d = nc::dist(pos, nc::to_system_m(&c.body, p.local_km, view.at));
        if d < 2_000.0 && best.is_none_or(|b| d < b.0) {
            best = Some((d, p));
        }
    }
    best.map(|(_, p)| (p.kind.clone(), p.name.clone()))
}

/// A place's (name, system, position in metres) by its key ("poi:12", "body:3"), for the planner.
pub fn place_pos(key: &str) -> Option<(String, String, [f64; 3])> {
    let t = Target::parse(key)?;
    let data = DATA.lock().expect("starmap");
    let at = VIEW.lock().expect("nav view").at;
    match t {
        Target::Poi(n) => {
            let p = data.poi(n)?;
            let c = data.container(&p.planet)?;
            Some((p.name.clone(), c.body.system.clone(), nc::to_system_m(&c.body, p.local_km, at)))
        }
        Target::Body(n) => {
            let c = data.container_by_id(n)?;
            Some((c.body.name.clone(), c.body.system.clone(), c.body.pos))
        }
    }
}

/// For the app: places and bodies matching the words, nearest first.
pub fn search(q: &str, limit: usize) -> Vec<J> {
    let words: Vec<String> = q.split_whitespace().map(|w| w.to_lowercase()).filter(|w| !w.is_empty()).collect();
    let data = DATA.lock().expect("starmap");
    let view = VIEW.lock().expect("nav view").clone();
    let mine = Mine::load();
    let dist = |pos: [f64; 3]| view.pos.map(|p| nc::dist(p, pos));
    let mut out: Vec<(Option<f64>, J)> = Vec::new();
    for c in &data.containers {
        let hay = format!("{} {} {}", c.body.name, c.body.kind, c.body.system).to_lowercase();
        if !words.is_empty() && words.iter().all(|w| hay.contains(w.as_str())) {
            let d = dist(c.body.pos).map(|d| (d - c.body.radius_m).max(0.0));
            out.push((d, json!({"key": Target::Body(c.id).key(), "name": c.body.name, "where": c.body.system, "what": c.body.kind, "dist": d.map(nc::fmt_dist), "fav": false})));
        }
    }
    for p in &data.pois {
        if !words.is_empty() && !starmap::matches(p, &words) {
            continue;
        }
        if words.is_empty() && view.pos.is_none() {
            continue;
        }
        let d = data.container(&p.planet).and_then(|c| dist(nc::to_system_m(&c.body, p.local_km, view.at)));
        if words.is_empty() && d.is_none_or(|d| d > 200_000.0) {
            continue;
        }
        let finds = p.finds();
        out.push((
            d,
            json!({"key": Target::Poi(p.id).key(), "name": p.name, "where": format!("{}, {}", p.planet, p.system), "what": if finds.is_empty() { p.kind.clone() } else { format!("{} · {}", p.kind, truncate_utf8(&finds, 80)) }, "dist": d.map(nc::fmt_dist), "fav": mine.favourites.contains(&p.id), "visited": mine.visited.contains(&p.id)}),
        ));
    }
    out.sort_by(|a, b| match (a.0, b.0) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    });
    out.into_iter().take(limit).map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_you_by_the_games_place_name() {
        let data = sample();
        assert_eq!(match_place(&data, "Derelict Outpost #001", Some("Daymar"), None).map(|p| p.id), Some(107));
        assert_eq!(match_place(&data, "derelict outpost 001", None, None).map(|p| p.id), Some(107));
        assert_eq!(match_place(&data, "Derelict Outpost #001", Some("Daymar"), Some("Stanton")).map(|p| p.id), Some(107));
        assert!(match_place(&data, "Derelict Outpost #001", Some("Hurston"), None).is_none());
        assert!(match_place(&data, "Cave", Some("Daymar"), None).is_none(), "too vague");
        let mut n = nav();
        let mut live = Snapshot::empty();
        live.put(id::LOC_PLACE, Value::Str("Derelict Outpost #001".into()));
        live.put(id::LOC_BODY, Value::Str("Daymar".into()));
        n.place_by_name(&live, 1_766_000_000.0, &data);
        let h = n.here.clone().unwrap();
        assert_eq!(h.placed.as_deref(), Some("Derelict Outpost #001"));
        assert!((h.lat - 48.86847844).abs() < 1e-6 && h.estimated);
        assert!(n.mine.visited.contains(&107));
    }

    #[test]
    fn next_beacon_text() {
        assert_eq!(split_next("Shubin Mining Facility SCD-1 at 126.6° for 1.8 km"), Some(("Shubin Mining Facility SCD-1".into(), "127° for 1.8 km".into())));
        assert_eq!(split_next("nothing useful"), None);
    }

    #[test]
    fn conditions() {
        assert_eq!(env_line(Some(3.0), Some(151.0), Some(1.0), Some(false)), "3 to 151 °C, 1.00 g, no breathable air");
        assert_eq!(env_line(None, None, None, None), "");
    }

    fn sample() -> Data {
        let oc = json!([
            {"item_id":1,"System":"Stanton","ObjectContainer":"Stanton","Type":"Star","XCoord":0,"YCoord":0,"ZCoord":0,"BodyRadius":696000000},
            {"item_id":2,"System":"Stanton","ObjectContainer":"Daymar","Type":"Planet","XCoord":-18930539540i64,"YCoord":-2610158765i64,"ZCoord":0,"RotationSpeedX":2.48000002,"RotationAdjustmentX":117.48224842,"BodyRadius":295000,"OrbitalMarkerRadius":432850,"GRIDRadius":590000,"SurfaceMinTemp":3,"SurfaceMaxTemp":151,"AtmosphereBreathable":0,"QTMinAltitude":2000,"Gravitation":1}
        ]);
        let pois = json!([
            {"item_id":107,"System":"Stanton","Planet":"Daymar","PoiName":"Derelict Outpost #001","Type":"Derelict Outpost","Latitude":48.86847844,"Longitude":130.05305861,"Height":214,"XCoord":124.959683383,"YCoord":-148.641389276,"ZCoord":222.355427661,"QTMarker":0,"NextQTMarker":"Shubin Mining Facility SCD-1 at 126.6° for 1.8 km","Zone_NoFly":1,"Minerals":"Hadanite"},
            {"item_id":4,"System":"Stanton","Planet":"Daymar","PoiName":"Sand Cave #001 [F]","Type":"Cave","Latitude":68.84554752,"Longitude":152.68308162,"Height":360,"XCoord":94.703698105,"YCoord":-48.91564279,"ZCoord":275.455950373,"QTMarker":0}
        ]);
        let mut d = Data { containers: starmap::parse_containers(&oc), pois: starmap::parse_pois(&pois), ..Default::default() };
        d.by_body.insert("daymar".into(), vec![0, 1]);
        d
    }

    fn nav() -> Navigator {
        let mut n = Navigator::start_quiet();
        n.mine = Mine::default();
        n
    }

    impl Navigator {
        fn start_quiet() -> Self {
            Navigator {
                trail: Default::default(),
                trail_body: None,
                fixes: Arc::new(Mutex::new(None)),
                last: None,
                prev: None,
                here: None,
                est_from: None,
                dest: None,
                dest_dist: None,
                closing: None,
                speed: None,
                arrived: false,
                mine: Mine::default(),
                cat: 0,
                top: 0,
                rows: Vec::new(),
                total: 0,
                list_dirty: true,
            list_title: String::new(),
            list_rows: String::new(),
            list_hint: String::new(),
                layer: 1,   // biomes when the body has them, else the surface
                pois_on: true,
                pts: None,
                pts_for: None,
                pts_rev: 0,
            pts_names: None,
                values: HashMap::new(),
                track: Vec::new(),
                track_body: String::new(),
                vg: Vg::default(),
                placed_for: String::new(),
            }
        }
    }

    fn nyx() -> Data {
        let oc = json!([
            {"item_id":10,"System":"Nyx","ObjectContainer":"keeger_segment_social_002","Type":"AsteroidBelt","XCoord":1.0e10,"YCoord":2.0e10,"ZCoord":0,"BodyRadius":0},
            {"item_id":11,"System":"Nyx","ObjectContainer":"keeger_segment_outlaw_001","Type":"AsteroidBelt","XCoord":1.0e10,"YCoord":2.0e10,"ZCoord":5.0e7,"BodyRadius":0}
        ]);
        let pois = json!([
            {"item_id":808,"System":"Nyx","Planet":"keeger_segment_social_002","PoiName":"People's Service Station Delta","Type":"RestStop","XCoord":14.4,"YCoord":-20.0,"ZCoord":7.1},
            {"item_id":900,"System":"Nyx","Planet":"keeger_segment_outlaw_001","PoiName":"Moraine Base #001","Type":"RestStop","XCoord":1.0,"YCoord":2.0,"ZCoord":3.0},
            {"item_id":4,"System":"Stanton","Planet":"Daymar","PoiName":"Sand Cave #001 [F]","Type":"Cave","Latitude":68.8,"Longitude":152.6,"Height":360,"XCoord":94.7,"YCoord":-48.9,"ZCoord":275.4}
        ]);
        Data { containers: starmap::parse_containers(&oc), pois: starmap::parse_pois(&pois), ..Default::default() }
    }

    #[test]
    fn at_a_belt_station_by_name_with_real_distances_and_the_mission_site() {
        let data = nyx();
        let mut n = nav();
        let mut live = Snapshot::empty();
        live.put(id::LOC_SYSTEM, Value::Str("Nyx".into()));
        live.put(id::LOC_BODY, Value::Str("People's Service Station Delta".into()));
        live.put(id::LOC_PLACE, Value::Str("People's Service Station Delta".into()));
        let t = 1_766_000_000.0;
        n.place_by_name(&live, t, &data);
        let h = n.here.clone().expect("placed at the station");
        assert_eq!(h.body, None, "a belt segment isn't a planet");
        assert_eq!(h.system, "Nyx");
        n.make_list(&live, t, &data);
        assert_eq!(n.rows.first(), Some(&Target::Poi(808)), "nearest first: where you are");
        assert_eq!(n.total, 2, "only Nyx");
        assert!(n.list_rows.lines().nth(1).is_some_and(|r| r.contains("50.0 Mm")), "{}", n.list_rows);
        // The contract's site isn't on StarMap: the Keeger places stand in for it.
        n.cat = 1;
        live.put(id::CONTRACT_OBJECTIVE, Value::Str("Go to Keeger Belt Wreck Site".into()));
        n.make_list(&live, t, &data);
        assert_eq!(n.total, 2, "{}", n.list_rows);
        assert!(n.list_title.contains("Keeger Belt Wreck Site"), "{}", n.list_title);
        assert_eq!(mission_words("Go to Keeger Belt Wreck Site"), vec!["keeger".to_string(), "wreck".to_string()]);
    }

    #[test]
    fn a_station_named_as_the_body_is_not_a_planet() {
        let mut d = sample();
        let extra = json!([{"item_id":900,"System":"Nyx","Planet":"keeger_segment_social_002","PoiName":"People's Service Station Delta","Type":"RestStop","XCoord":14.4,"YCoord":-20.0,"ZCoord":7.1}]);
        d.pois.extend(starmap::parse_pois(&extra));
        assert!(d.is_not_a_body("People's Service Station Delta"));
        assert!(!d.is_not_a_body("Daymar"));
        assert!(!d.is_not_a_body("Nyx I"), "a name StarMap doesn't know stays a body");
        let p = match_place(&d, "People's Service Station Delta", Some("People's Service Station Delta"), Some("Nyx")).expect("found anyway");
        assert_eq!(p.id, 900);
    }

    #[test]
    fn another_systems_places_and_bodies_never_place_you() {
        // StarScreen once showed "Hurston" at People's Service Station Delta in Nyx: a name and a
        // position were matched against every system, not the one the game said.
        let mut d = sample();
        let extra = json!([
            {"item_id":900,"System":"Nyx","Planet":"keeger_segment_social_002","PoiName":"People's Service Station Delta","Type":"RestStop","XCoord":14.4,"YCoord":-20.0,"ZCoord":7.1},
            {"item_id":901,"System":"Nyx","Planet":"keeger_segment_social_002","PoiName":"Moraine Base #001","Type":"RestStop","XCoord":1.0,"YCoord":2.0,"ZCoord":3.0}
        ]);
        d.pois.extend(starmap::parse_pois(&extra));
        d.containers.extend(starmap::parse_containers(&json!([
            {"item_id":20,"System":"Nyx","ObjectContainer":"Nyx","Type":"Star","XCoord":0,"YCoord":0,"ZCoord":0,"BodyRadius":696000000}
        ])));
        let station = Some("People's Service Station Delta");
        // A place name only Stanton has: found when the game says nothing of the system, never in Nyx.
        assert_eq!(match_place(&d, "Derelict Outpost #001", station, None).map(|p| p.id), Some(107));
        assert!(match_place(&d, "Derelict Outpost #001", station, Some("Nyx")).is_none());
        assert_eq!(match_place(&d, "Moraine Base #001", station, Some("Nyx")).map(|p| p.id), Some(901));
        // A system StarMap has no places for is no filter at all.
        assert_eq!(match_place(&d, "Derelict Outpost #001", Some("Daymar"), Some("Pyro")).map(|p| p.id), Some(107));

        // A /showlocation in Nyx at the spot where Daymar sits in Stanton's frame: not on Daymar.
        std::env::set_var("STARSCREEN_DATA_DIR", std::env::temp_dir().join("starscreen-nav-test"));
        let daymar = d.container("Daymar").unwrap().body.clone();
        let t = 1_766_000_000.0;
        let pos = nc::to_system_m(&daymar, nc::local_km(10.0, 20.0, 296.0), t);
        let mut n = nav();
        n.take_fix(Fix { pos, at: t, seq: 1 }, &d, Some("Nyx"));
        let h = n.here.clone().expect("a position");
        assert_eq!(h.body, None, "Daymar is in Stanton");
        assert_eq!(h.system, "Nyx");
        // The same fix in Stanton is on Daymar.
        let mut n = nav();
        n.take_fix(Fix { pos, at: t, seq: 1 }, &d, Some("Stanton"));
        assert_eq!(n.here.clone().and_then(|h| h.body).as_deref(), Some("Daymar"));
    }

    #[test]
    fn a_position_on_daymar_steers_to_a_place() {
        let data = sample();
        let mut n = nav();
        n.mine = Mine::default();
        let daymar = data.container("Daymar").unwrap().body.clone();
        let t = 1_766_000_000.0;
        // 300 m up, about 4 km south-west of the derelict outpost (a degree is 5.1 km on Daymar).
        let pos = nc::to_system_m(&daymar, nc::local_km(48.4, nc::from_starmap_lon(129.5), 295.3), t);
        // take_fix writes the track; keep that out of the user's folder in tests.
        std::env::set_var("STARSCREEN_DATA_DIR", std::env::temp_dir().join("starscreen-nav-test"));
        n.take_fix(Fix { pos, at: t, seq: 1 }, &data, None);
        let h = n.here.clone().unwrap();
        assert_eq!(h.body.as_deref(), Some("Daymar"));
        assert!((h.lat - 48.4).abs() < 1e-6 && (h.lon - nc::from_starmap_lon(129.5)).abs() < 1e-6, "{} {}", h.lat, h.lon);
        assert!((h.alt_m - 300.0).abs() < 0.5, "{}", h.alt_m);
        n.dest = Some(Target::Poi(107));
        let live = Snapshot::empty();
        n.work(&live, t, &data);
        let d = n.vg.values["route.distance_text"].as_str().unwrap().to_owned();
        assert!(d.ends_with("km"), "{d}");
        let hd = n.vg.values["route.heading_deg"].as_f64().unwrap();
        assert!(hd > 20.0 && hd < 90.0, "north-east: {hd}");
        assert!(matches!(n.values.get("zone"), Some(Value::Str(z)) if z == "No-fly zone"));
        assert!(matches!(n.values.get("info2"), Some(Value::Str(z)) if z == "Hadanite"));
        assert!(matches!(n.values.get("count"), Some(Value::Str(z)) if z.starts_with("Daymar: 2 places")));
        // The picker: nearest first.
        n.make_list(&live, t, &data);
        assert_eq!(n.rows.first(), Some(&Target::Poi(107)));
        assert_eq!(n.total, 2);
        // The globe's markers.
        n.make_points(&data);
        let p = n.points().unwrap();
        assert_eq!((p.kind, p.w, p.h), (3, 2, 3));
        assert_eq!(p.px[0] as i16, 4887);
        // From space: quantum, then fly StarMap's heading.
        let mut far = h.clone();
        far.body = None;
        far.radius_m = 0.0;
        far.pos = [0.0, 1.0e9, 0.0];
        let step = space_step(&data.poi(107).cloned(), Target::Poi(107), &data, &far);
        assert_eq!(step, "Quantum to Shubin Mining Facility SCD-1, then fly 127° for 1.8 km");
    }
}

/// "an hour and 10 minutes", "25 minutes", "under a minute".
fn spoken_span(s: f64) -> String {
    let m = (s / 60.0).round() as i64;
    match (m / 60, m % 60) {
        (0, 0) => "under a minute".into(),
        (0, 1) => "a minute".into(),
        (0, m) => format!("{m} minutes"),
        (1, 0) => "an hour".into(),
        (1, m) => format!("an hour and {m} minutes"),
        (h, 0) => format!("{h} hours"),
        (h, m) => format!("{h} hours and {m} minutes"),
    }
}

/// The local time where you stand, if you're on a planet or moon with a known position.
pub fn local_time() -> String {
    VIEW.lock().expect("nav view").local_time.clone()
}

/// Distance along the surface between two points, m (radius `r`).
/// A name straight from the game's files, not one for people ("location_org_a_meteorite_xs_003").
pub(crate) fn raw_name(n: &str) -> bool {
    n.contains('_') && !n.contains(' ')
}

fn great_circle_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64, r: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let (dp, dl) = (p2 - p1, (lon2 - lon1).to_radians());
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * r * a.sqrt().min(1.0).asin()
}

/// The direction from the first point to the second, degrees from north.
fn initial_bearing(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dl = (lon2 - lon1).to_radians();
    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

#[cfg(test)]
mod compass_tests {
    use super::*;
    #[test]
    fn bearings() {
        assert!((initial_bearing(0.0, 0.0, 1.0, 0.0) - 0.0).abs() < 0.01);
        assert!((initial_bearing(0.0, 0.0, 0.0, 1.0) - 90.0).abs() < 0.01);
        assert!((initial_bearing(0.0, 0.0, -1.0, 0.0) - 180.0).abs() < 0.01);
        assert!((great_circle_m(0.0, 0.0, 0.0, 1.0, 1000.0) - 17.4533).abs() < 0.01);
    }
}
