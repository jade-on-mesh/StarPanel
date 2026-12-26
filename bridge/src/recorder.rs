//! Flight recorder: records every flight (what the panels were shown) to a file, plays flights
//! back to the panels with pause and seek, and keeps debrief statistics for each.
//!
//! A flight starts when the player takes a vehicle and ends when they've been out of it for a few
//! seconds. Files go in StarScreen's data folder (`paths::data_dir()`), under `flights`: `<start> <ship>.vmfr` (the recording)
//! and `.json` (the debrief).
//!
//! Recording format: `VMFR1\n`, one JSON header line, then frames
//! `t_ms:u32 ‖ n:u16 ‖ n × (field id:u16 ‖ value)`. Bit 15 of n marks a keyframe (every field);
//! there's one every 10 s so seeking never replays more than that.

use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::fields_gen::{id, FIELDS};
use crate::snapshot::{index_of, Snapshot};
use crate::wire::{Reader, Value};

const KEYFRAME_EVERY: u32 = 200;
const END_AFTER_ABSENT: Duration = Duration::from_secs(5);
const MAX_LIST: usize = 6;

/// Fields that are recorded: everything the game sends and the combat values; not the recorder's
/// own, trade, wing or voice fields.
fn recorded(field: u16) -> bool {
    field < 0x1000
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub ship: String,
    pub class: String,
    pub start_utc_ms: i64,
    pub dur_s: f32,
    pub dist_m: f64,
    pub top_speed: f32,
    pub peak_g: f32,
    pub qt_jumps: u32,
    pub qt_dist_m: f64,
    pub combat_s: f32,
    pub hits: i32,
    pub hull_lost: f32,
    pub kills: i32,
    pub deaths: i32,
    pub landings: u32,
    pub start_place: String,
    pub end_place: String,
    /// (seconds into the flight, kind): Q quantum, C combat, L landing, D death.
    pub marks: Vec<(f32, char)>,
    // Running state.
    last_qt: u8,
    last_landed: Option<bool>,
    last_hull: Option<f32>,
    first_hit_seq: Option<i32>,
    last_hit_seq: i32,
    first_kills: Option<(i32, i32)>,
    in_combat_until: f32,
    last_combat_mark: f32,
}

fn sf(s: &Snapshot, f: u16) -> Option<f32> {
    match s.get(f) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn si(s: &Snapshot, f: u16) -> Option<i32> {
    match s.get(f) {
        Value::I32(v) => Some(*v),
        Value::U8(v) => Some(i32::from(*v)),
        _ => None,
    }
}
fn sb(s: &Snapshot, f: u16) -> bool {
    matches!(s.get(f), Value::Bool(true))
}
fn ss(s: &Snapshot, f: u16) -> String {
    match s.get(f) {
        Value::Str(v) => v.clone(),
        _ => String::new(),
    }
}

impl Stats {
    fn place(s: &Snapshot) -> String {
        let p = ss(s, id::LOC_PLACE);
        if p.is_empty() { ss(s, id::LOC_BODY) } else { p }
    }

    pub fn update(&mut self, s: &Snapshot, t: f32, dt: f32) {
        self.dur_s = self.dur_s.max(t);
        let speed = sf(s, id::SPEED).unwrap_or(0.0);
        let qt = si(s, id::QT_STATE).unwrap_or(0) as u8;
        // Distance and top speed under your own engines: quantum travel is counted on its own.
        if qt != 4 {
            self.dist_m += f64::from(speed) * f64::from(dt);
            self.top_speed = self.top_speed.max(speed);
        }
        self.peak_g = self.peak_g.max(sf(s, id::G_CUR).unwrap_or(0.0));
        if qt == 4 && self.last_qt != 4 {
            self.qt_jumps += 1;
            self.qt_dist_m += f64::from(sf(s, id::QT_REMAINING).unwrap_or(0.0));
            self.marks.push((t, 'Q'));
        }
        self.last_qt = qt;
        let landed = sb(s, id::LANDED);
        if self.last_landed == Some(false) && landed {
            self.landings += 1;
            self.marks.push((t, 'L'));
        }
        self.last_landed = Some(landed);
        if let Some(h) = sf(s, id::HULL) {
            if let Some(was) = self.last_hull {
                self.hull_lost += (was - h).max(0.0);
            }
            self.last_hull = Some(h);
        }
        let hs = si(s, id::HIT_SEQ).unwrap_or(0);
        let first = *self.first_hit_seq.get_or_insert(hs);
        self.hits = hs - first;
        let combat_now = hs != self.last_hit_seq
            || matches!(si(s, id::ANN_MISL), Some(3..=6))
            || matches!(si(s, id::ANN_HIT), Some(3..=6));
        self.last_hit_seq = hs;
        if combat_now {
            if t > self.in_combat_until + 5.0 && t - self.last_combat_mark > 20.0 {
                self.marks.push((t, 'C'));
                self.last_combat_mark = t;
            }
            self.in_combat_until = t + 4.0;
        }
        if t < self.in_combat_until {
            self.combat_s += dt;
        }
        let (k, d) = (si(s, id::KILLS).unwrap_or(0), si(s, id::DEATHS).unwrap_or(0));
        let (k0, d0) = *self.first_kills.get_or_insert((k, d));
        if d - d0 > self.deaths {
            self.marks.push((t, 'D'));
        }
        self.kills = k - k0;
        self.deaths = d - d0;
        let p = Self::place(s);
        if !p.is_empty() {
            if self.start_place.is_empty() {
                self.start_place = p.clone();
            }
            self.end_place = p;
        }
    }

    fn to_json(&self) -> serde_json::Value {
        json!({
            "ship": self.ship, "class": self.class, "start_utc_ms": self.start_utc_ms, "dur_s": self.dur_s,
            "dist_m": self.dist_m, "top_speed": self.top_speed, "peak_g": self.peak_g, "qt_jumps": self.qt_jumps,
            "qt_dist_m": self.qt_dist_m, "combat_s": self.combat_s, "hits": self.hits, "hull_lost": self.hull_lost,
            "kills": self.kills, "deaths": self.deaths, "landings": self.landings, "start_place": self.start_place,
            "end_place": self.end_place,
            "marks": self.marks.iter().map(|(t, k)| json!([t, k.to_string()])).collect::<Vec<_>>(),
        })
    }

    fn from_json(v: &serde_json::Value) -> Stats {
        let f = |k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_owned();
        Stats {
            ship: s("ship"),
            class: s("class"),
            start_utc_ms: f("start_utc_ms") as i64,
            dur_s: f("dur_s") as f32,
            dist_m: f("dist_m"),
            top_speed: f("top_speed") as f32,
            peak_g: f("peak_g") as f32,
            qt_jumps: f("qt_jumps") as u32,
            qt_dist_m: f("qt_dist_m"),
            combat_s: f("combat_s") as f32,
            hits: f("hits") as i32,
            hull_lost: f("hull_lost") as f32,
            kills: f("kills") as i32,
            deaths: f("deaths") as i32,
            landings: f("landings") as u32,
            start_place: s("start_place"),
            end_place: s("end_place"),
            marks: v
                .get("marks")
                .and_then(|m| m.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|m| Some((m.get(0)?.as_f64()? as f32, m.get(1)?.as_str()?.chars().next()?)))
                        .collect()
                })
                .unwrap_or_default(),
            ..Default::default()
        }
    }

    /// The debrief lines shown on the panels: "Label|value".
    pub fn lines(&self) -> Vec<String> {
        let dur = |s: f32| {
            let s = s.max(0.0) as u32;
            if s >= 3600 { format!("{}h {:02}m", s / 3600, s / 60 % 60) } else { format!("{}m {:02}s", s / 60, s % 60) }
        };
        let dist = |m: f64| {
            if crate::navcore::au() { crate::navcore::fmt_dist(m) } else if m >= 1e9 { format!("{:.2} Gm", m / 1e9) } else if m >= 1e6 { format!("{:.1} Mm", m / 1e6) } else { format!("{:.1} km", m / 1e3) }
        };
        let route = match (self.start_place.as_str(), self.end_place.as_str()) {
            ("", "") => "--".to_owned(),
            (a, b) if a == b || b.is_empty() => a.to_owned(),
            (a, b) => format!("{a} > {b}"),
        };
        vec![
            format!("Flight time|{}", dur(self.dur_s)),
            format!("Distance|{}", dist(self.dist_m)),
            format!("Top speed|{:.0} m/s   peak {:.1} G", self.top_speed, self.peak_g),
            format!("Quantum|{} jump{}  {}", self.qt_jumps, if self.qt_jumps == 1 { "" } else { "s" }, dist(self.qt_dist_m)),
            format!("Combat|{}  {} hits taken", dur(self.combat_s), self.hits),
            format!("Hull lost|{:.0}%", self.hull_lost * 100.0),
            format!("Kills / deaths|{} / {}   landings {}", self.kills, self.deaths, self.landings),
            format!("Route|{route}"),
        ]
    }

    /// Timeline marks as "pos:kind,..." with pos in 0..999.
    pub fn marks_field(&self) -> String {
        let len = self.dur_s.max(1.0);
        self.marks
            .iter()
            .map(|(t, k)| format!("{}:{}", ((t / len) * 999.0).clamp(0.0, 999.0) as u32, k))
            .collect::<Vec<_>>()
            .join(",")
    }
}

struct Recording {
    out: BufWriter<fs::File>,
    path: PathBuf,
    start_ms: i64,
    last_t: f32,
    last: Vec<Option<Value>>,
    frames: u32,
    stats: Stats,
}

struct Frame {
    t_ms: u32,
    entries: Vec<(u16, Value)>,
}

pub struct Playback {
    name: String,
    frames: Vec<Frame>,
    keyframes: Vec<usize>,
    cursor: usize,
    snap: Snapshot,
    pub pos_s: f32,
    pub len_s: f32,
    pub paused: bool,
    stats: Stats,
}

impl Playback {
    pub fn load(path: &Path) -> anyhow::Result<Playback> {
        let bytes = fs::read(path)?;
        let rest = bytes.strip_prefix(b"VMFR1\n").ok_or_else(|| anyhow::anyhow!("not a StarScreen flight"))?;
        let nl = rest.iter().position(|&b| b == b'\n').ok_or_else(|| anyhow::anyhow!("no header"))?;
        let header: serde_json::Value = serde_json::from_slice(&rest[..nl])?;
        let mut r = Reader::new(&rest[nl + 1..]);
        let mut frames = Vec::new();
        let mut keyframes = Vec::new();
        // Recordings from before frames were timed by the PC's clock can have their times jump
        // back and stick at 0 (the game's clock jumped). Those frames are spaced at the flight's
        // own average rate so the whole flight still plays.
        let (mut raw_prev, mut fixed, mut stuck) = (0u32, 0u32, false);
        while !r.at_end() {
            let Some(raw) = r.u32() else { break };
            if raw < raw_prev {
                stuck = true;
            }
            let step = if raw >= raw_prev && !(stuck && raw == raw_prev) {
                raw - raw_prev
            } else {
                let avg = if frames.is_empty() { 50 } else { fixed / frames.len().max(1) as u32 };
                avg.clamp(20, 1000)
            };
            raw_prev = raw;
            fixed = fixed.saturating_add(step);
            let t_ms = fixed;
            let Some(n) = r.u16() else { break };
            let mut entries = Vec::with_capacity((n & 0x7fff) as usize);
            let mut ok = true;
            for _ in 0..(n & 0x7fff) {
                match (r.u16(), None.or_else(|| Value::decode(&mut r))) {
                    (Some(f), Some(v)) => entries.push((f, v)),
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                break; // a flight cut short by a crash: keep what's whole
            }
            // Marked only once the frame is whole, so a keyframe never points past the end.
            if n & 0x8000 != 0 {
                keyframes.push(frames.len());
            }
            frames.push(Frame { t_ms, entries });
        }
        let len_s = frames.last().map_or(0.0, |f| f.t_ms as f32 / 1000.0);
        let stats_path = path.with_extension("json");
        let stats = fs::read(&stats_path)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .map(|v| Stats::from_json(&v))
            .unwrap_or_default();
        let name = header.get("ship").and_then(|s| s.as_str()).unwrap_or("flight").to_owned();
        let mut p = Playback { name, frames, keyframes, cursor: 0, snap: Snapshot::empty(), pos_s: 0.0, len_s, paused: false, stats };
        p.seek(0.0);
        Ok(p)
    }

    fn apply(&mut self, i: usize) {
        for (f, v) in &self.frames[i].entries {
            self.snap.put(*f, v.clone());
        }
    }

    pub fn seek(&mut self, pos_s: f32) {
        let pos_s = pos_s.clamp(0.0, self.len_s);
        let t = (pos_s * 1000.0) as u32;
        let key = self.keyframes.iter().rev().find(|&&k| self.frames[k].t_ms <= t).copied().unwrap_or(0);
        self.snap = Snapshot::empty();
        self.cursor = key;
        while self.cursor < self.frames.len() && self.frames[self.cursor].t_ms <= t {
            self.apply(self.cursor);
            self.cursor += 1;
        }
        self.pos_s = pos_s;
    }

    /// Advances by `dt` (unless paused) and returns the snapshot to show.
    pub fn advance(&mut self, dt: f32) -> &Snapshot {
        if !self.paused {
            self.pos_s = (self.pos_s + dt).min(self.len_s);
            let t = (self.pos_s * 1000.0) as u32;
            while self.cursor < self.frames.len() && self.frames[self.cursor].t_ms <= t {
                self.apply(self.cursor);
                self.cursor += 1;
            }
            if self.pos_s >= self.len_s {
                self.paused = true;
            }
        }
        &self.snap
    }
}

#[derive(Clone)]
struct Listed {
    path: PathBuf,
    stats: Stats,
}

pub struct Recorder {
    dir: Option<PathBuf>,
    rec: Option<Recording>,
    absent_since: Option<i64>,
    /// Set when the player stopped recording by hand: no new flight starts until they leave the seat.
    held: bool,
    pub play: Option<Playback>,
    list: Vec<Listed>,
    /// The flight whose debrief is shown (index in the list); None = the one being recorded, or
    /// the newest.
    shown: Option<usize>,
    last: Option<Instant>,
    epoch: Option<Instant>,
}

pub fn default_dir() -> PathBuf {
    crate::paths::data_dir()
        .join("flights")
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == ' ' { c } else { '_' }).collect::<String>().trim().to_owned()
}

impl Recorder {
    /// `dir` None: recording off (playback of nothing either).
    pub fn new(dir: Option<PathBuf>) -> Recorder {
        if let Some(d) = &dir {
            if let Err(e) = fs::create_dir_all(d) {
                tracing::warn!("can't create the flights folder {}: {e}", d.display());
            }
        }
        let mut r = Recorder { dir, rec: None, absent_since: None, held: false, play: None, list: Vec::new(), shown: None, last: None, epoch: None };
        r.refresh_list();
        r
    }

    fn refresh_list(&mut self) {
        let Some(dir) = &self.dir else { return };
        let mut v: Vec<Listed> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json") && p.with_extension("vmfr").is_file())
            .filter_map(|p| {
                let v: serde_json::Value = serde_json::from_slice(&fs::read(&p).ok()?).ok()?;
                Some(Listed { path: p.with_extension("vmfr"), stats: Stats::from_json(&v) })
            })
            .collect();
        v.sort_by(|a, b| b.stats.start_utc_ms.cmp(&a.stats.start_utc_ms));
        v.truncate(50);
        self.list = v;
    }

    pub fn playing(&self) -> bool {
        self.play.is_some()
    }

    fn start(&mut self, s: &Snapshot, now_ms: i64) {
        let Some(dir) = &self.dir else { return };
        let start_utc_ms = match s.get(id::GAME_TIME_MS) {
            Value::I64(v) => *v,
            _ => 0,
        };
        let ship = ss(s, id::VEH_NAME);
        let stamp = chrono::DateTime::from_timestamp_millis(start_utc_ms)
            .map(|t| t.with_timezone(&chrono::Local).format("%Y%m%d-%H%M%S").to_string())
            .unwrap_or_else(|| "flight".into());
        let mut path = dir.join(format!("{stamp} {}.vmfr", sanitize(&ship)));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{stamp} {} ({n}).vmfr", sanitize(&ship)));
            n += 1;
        }
        let file = match fs::File::create(&path) {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!("can't record to {}: {e}", path.display());
                return;
            }
        };
        let mut out = BufWriter::new(file);
        let header = json!({"ship": ship, "class": ss(s, id::VEH_CLASS), "start_utc_ms": start_utc_ms, "fields": FIELDS.len()});
        let _ = out.write_all(b"VMFR1\n");
        let _ = out.write_all(header.to_string().as_bytes());
        let _ = out.write_all(b"\n");
        tracing::info!("recording the flight to {}", path.display());
        let stats = Stats { ship, class: ss(s, id::VEH_CLASS), start_utc_ms, ..Default::default() };
        self.rec = Some(Recording { out, path, start_ms: now_ms, last_t: 0.0, last: vec![None; FIELDS.len()], frames: 0, stats });
        self.shown = None;
    }

    fn stop(&mut self) {
        if let Some(mut r) = self.rec.take() {
            let _ = r.out.flush();
            if r.stats.dur_s < 10.0 {
                // A seat change, not a flight.
                let _ = fs::remove_file(&r.path);
            } else {
                let _ = fs::write(r.path.with_extension("json"), r.stats.to_json().to_string());
                tracing::info!("flight saved: {} ({:.0} s)", r.path.display(), r.stats.dur_s);
            }
            self.refresh_list();
        }
    }

    fn write(&mut self, s: &Snapshot, now_ms: i64) {
        let Some(r) = self.rec.as_mut() else { return };
        let t = (now_ms - r.start_ms).max(0) as f32 / 1000.0;
        let dt = (t - r.last_t).clamp(0.0, 1.0);
        r.last_t = t;
        r.stats.update(s, t, dt);
        let key = r.frames % KEYFRAME_EVERY == 0;
        r.frames += 1;
        let mut body = Vec::new();
        let mut n: u16 = 0;
        for (i, (fid, _, _)) in FIELDS.iter().enumerate() {
            if !recorded(*fid) {
                continue;
            }
            let v = &s.values[i];
            if key || r.last[i].as_ref().is_none_or(|old| !old.same(v)) {
                body.extend_from_slice(&fid.to_le_bytes());
                v.encode(&mut body);
                r.last[i] = Some(v.clone());
                n += 1;
            }
        }
        if n == 0 {
            return;
        }
        let mut head = ((t * 1000.0) as u32).to_le_bytes().to_vec();
        head.extend_from_slice(&(n | if key { 0x8000 } else { 0 }).to_le_bytes());
        if r.out.write_all(&head).and_then(|_| r.out.write_all(&body)).is_err() {
            tracing::warn!("flight recording failed; stopping it");
            self.rec = None;
        }
    }

    /// Feeds the live snapshot: starts, writes and ends recordings. Time is the game's clock (so
    /// a sped-up demo records at game speed), or this PC's when the game sends none.
    pub fn record(&mut self, s: &Snapshot, now: Instant) {
        if self.dir.is_none() {
            return;
        }
        // Frames are timed by this PC's own clock: the game's can jump back (a server change),
        // which once left every later frame of a flight at 0 s. The game's time still dates the
        // flight (start()).
        let epoch = *self.epoch.get_or_insert(now);
        let now = now.duration_since(epoch).as_millis() as i64;
        let flying = sb(s, id::VEH_PRESENT) && matches!(s.get(id::GAME_STATE), Value::U8(3));
        if flying {
            self.absent_since = None;
            // A flight begins in a seat: not in a bunk, or walking about the ship.
            let afoot = matches!(s.get(id::LOCOMOTION), Value::U8(1 | 2));
            if self.rec.is_none() && !self.held && !afoot {
                self.start(s, now);
            }
            self.write(s, now);
        } else {
            let since = *self.absent_since.get_or_insert(now);
            self.held = false;
            if self.rec.is_some() && now - since >= END_AFTER_ABSENT.as_millis() as i64 {
                self.stop();
            } else if self.rec.is_some() {
                self.write(s, now);
            }
        }
    }

    /// A panel command (see `wire::PanelCmd::Recorder`).
    pub fn command(&mut self, op: u8, arg: u8, pos: f32) {
        match op {
            1 => {
                if let Some(l) = self.list.get(arg as usize) {
                    match Playback::load(&l.path) {
                        Ok(p) => {
                            tracing::info!("playing back {}", l.path.display());
                            self.play = Some(p);
                            self.shown = Some(arg as usize);
                        }
                        Err(e) => tracing::warn!("can't play {}: {e}", l.path.display()),
                    }
                }
            }
            2 => {
                if let Some(p) = &mut self.play {
                    p.paused = true;
                }
            }
            3 => {
                if let Some(p) = &mut self.play {
                    if p.pos_s >= p.len_s {
                        p.seek(0.0);
                    }
                    p.paused = false;
                }
            }
            4 => self.play = None,
            5 => {
                if let Some(p) = &mut self.play {
                    p.seek(pos);
                }
            }
            6 => {
                if self.rec.is_some() {
                    self.stop();
                    self.held = true;
                } else {
                    self.held = false; // starts with the next live frame if flying
                }
            }
            7 => self.shown = Some(arg as usize).filter(|&i| i < self.list.len()),
            _ => {}
        }
    }

    /// The snapshot to publish while playing back (advanced by wall time).
    pub fn playback_frame(&mut self, now: Instant) -> Option<Snapshot> {
        let dt = self.last.map_or(0.0, |l| now.duration_since(l).as_secs_f32().min(1.0));
        self.last = Some(now);
        self.play.as_mut().map(|p| p.advance(dt).clone())
    }

    /// Writes the recorder's own fields.
    pub fn publish(&self, snap: &mut Snapshot) {
        if self.dir.is_none() {
            return;
        }
        let (state, pos, len, name) = match (&self.play, &self.rec) {
            (Some(p), _) => (if p.paused { 3 } else { 2 }, p.pos_s, p.len_s, p.name.clone()),
            (None, Some(r)) => (1, r.stats.dur_s, 0.0, r.stats.ship.clone()),
            (None, None) => (0, 0.0, 0.0, String::new()),
        };
        snap.put(id::REC_STATE, Value::U8(state));
        snap.put(id::REC_POS_S, Value::F32(pos));
        snap.put(id::REC_LEN_S, Value::F32(len));
        snap.put(id::REC_NAME, Value::Str(name));
        let slots = [id::FLIGHT0, id::FLIGHT1, id::FLIGHT2, id::FLIGHT3, id::FLIGHT4, id::FLIGHT5];
        for (i, f) in slots.iter().enumerate() {
            let v = self.list.get(i).map_or(Value::Absent, |l| {
                let when = chrono::DateTime::from_timestamp_millis(l.stats.start_utc_ms)
                    .map(|t| t.with_timezone(&chrono::Local).format("%a %H:%M").to_string())
                    .unwrap_or_default();
                Value::Str(format!("{}|{}|{}|{:.0}", i, l.stats.ship, when, (l.stats.dur_s / 60.0).ceil()))
            });
            snap.put(*f, v);
        }
        let _ = MAX_LIST;
        // Debrief: the flight picked, else the one playing, else the one recording, else the newest.
        let stats: Option<&Stats> = match (self.shown, &self.play, &self.rec) {
            (Some(i), None, _) | (Some(i), Some(_), _) => self.list.get(i).map(|l| &l.stats),
            (None, Some(p), _) => Some(&p.stats),
            (None, None, Some(r)) => Some(&r.stats),
            (None, None, None) => self.list.first().map(|l| &l.stats),
        };
        let lines = stats.map(Stats::lines).unwrap_or_default();
        let dbf = [id::DBF0, id::DBF1, id::DBF2, id::DBF3, id::DBF4, id::DBF5, id::DBF6, id::DBF7];
        for (i, f) in dbf.iter().enumerate() {
            snap.put(*f, lines.get(i).cloned().map_or(Value::Absent, Value::Str));
        }
        snap.put(id::REC_MARKS, stats.map_or(Value::Absent, |s| Value::Str(s.marks_field())));
    }
}

#[allow(dead_code)]
fn _index(f: u16) -> Option<usize> {
    index_of(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn dump_power() {
        let path = std::env::var("VMFR").unwrap();
        let mut p = Playback::load(std::path::Path::new(&path)).unwrap();
        use crate::fields_gen::id;
        for k in 0..400 {
            let s = p.advance(0.5).clone();
            let f = |i| format!("{:?}", s.get(i));
            if k % 10 == 0 {
                println!("t{k} plants {} eng {} wpn {} cool {} life {} grav {} sens {} sgen {} semit {} veh {} loco {}", f(id::PWR_PLANTS), f(id::PWR_ENGINES), f(id::PWR_WEAPONS), f(id::PWR_COOLERS), f(id::PWR_LIFE), f(id::PWR_GRAVITY), f(id::PWR_SENSORS), f(id::PWR_SHIELD_GEN), f(id::PWR_SHIELD_EMIT), f(id::VEH_PRESENT), f(id::LOCOMOTION));
            }
        }
    }

    #[test]
    fn clock_jumping_back_still_plays() {
        // Frames at 0, 100, 200 ms, then the game's clock jumped back and stuck at 0.
        let mut b = b"VMFR1\n{\"ship\":\"X\"}\n".to_vec();
        for t in [0u32, 100, 200, 0, 0, 0] {
            b.extend(t.to_le_bytes());
            b.extend(0u16.to_le_bytes());
        }
        let dir = std::env::temp_dir().join(format!("ss-clock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.vmfr");
        std::fs::write(&path, b).unwrap();
        let p = Playback::load(&path).unwrap();
        assert!((0.3..0.6).contains(&p.len_s), "{}", p.len_s);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn flying(speed: f32, t_ms: i64) -> Snapshot {
        let mut s = Snapshot::empty();
        s.put(id::GAME_STATE, Value::U8(3));
        s.put(id::GAME_TIME_MS, Value::I64(1_797_000_000_000 + t_ms));
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::VEH_NAME, Value::Str("Drake Cutlass Black".into()));
        s.put(id::SPEED, Value::F32(speed));
        s.put(id::LOC_PLACE, Value::Str("Area18".into()));
        s
    }

    #[test]
    fn a_flight_is_recorded_listed_and_played_back_with_seek() {
        let dir = std::env::temp_dir().join(format!("vmfd-rec-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut r = Recorder::new(Some(dir.clone()));
        let t0 = Instant::now();
        for i in 0..400u64 {
            // 20 s of flight at 20 Hz, speed = i.
            r.record(&flying(i as f32, i as i64 * 50), t0 + Duration::from_millis(i * 50));
        }
        let mut out = Snapshot::empty();
        r.publish(&mut out);
        assert_eq!(out.get(id::REC_STATE), &Value::U8(1));
        // Leave the ship for longer than the end delay.
        let mut gone = Snapshot::empty();
        gone.put(id::GAME_STATE, Value::U8(3));
        for i in 400..520u64 {
            gone.put(id::GAME_TIME_MS, Value::I64(1_797_000_000_000 + i as i64 * 50));
            r.record(&gone, t0 + Duration::from_millis(i * 50));
        }
        r.publish(&mut out);
        assert_eq!(out.get(id::REC_STATE), &Value::U8(0));
        let Value::Str(f0) = out.get(id::FLIGHT0).clone() else { panic!("no flight listed") };
        assert!(f0.contains("Drake Cutlass Black"), "{f0}");
        let Value::Str(d0) = out.get(id::DBF0).clone() else { panic!() };
        assert!(d0.starts_with("Flight time|"), "{d0}");

        r.command(1, 0, 0.0);
        assert!(r.playing());
        r.command(5, 0, 10.0);
        let s = r.play.as_ref().unwrap().snap.clone();
        let Value::F32(v) = s.get(id::SPEED) else { panic!() };
        assert!((v - 200.0).abs() <= 2.0, "speed at 10 s was {v}");
        r.command(5, 0, 2.0);
        let Value::F32(v) = r.play.as_ref().unwrap().snap.get(id::SPEED).clone() else { panic!() };
        assert!((v - 40.0).abs() <= 2.0, "speed at 2 s was {v}");
        r.command(4, 0, 0.0);
        assert!(!r.playing());
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod dump_states {
    /// Prints when gear, VTOL and transformation changed in the flight in $VMFR.
    #[test]
    #[ignore]
    fn dump() {
        let Ok(p) = std::env::var("VMFR") else { return };
        let pb = super::Playback::load(std::path::Path::new(&p)).unwrap();
        let mut last = std::collections::HashMap::new();
        for f in &pb.frames {
            for (id, v) in &f.entries {
                let want = [0x020Fu16, 0x0210, 0x0211, 0x0101, 0x0500, 0x0501, 0x0502, 0x0503, 0x0504, 0x0505, 0x0506, 0x0507, 0x0508, 0x0509].contains(id)
                    || (std::env::var("VMFR_LOC").is_ok() && matches!(id >> 8, 0x07 | 0x09) && !matches!(v, super::Value::F32(_) | super::Value::I32(_)));
                if want && last.get(id) != Some(v) {
                    println!("{:>8.1}s {:#06x} {:?}", f.t_ms as f32 / 1000.0, id, v);
                    last.insert(*id, v.clone());
                }
            }
        }
    }
}
