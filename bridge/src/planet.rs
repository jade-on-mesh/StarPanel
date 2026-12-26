//! Planets and moons for the NAV page and the star map: where VerseGuide's destination is, and the
//! body's real surface from PlanetFab (gitlab.com/LordSkippy/PlanetFab, by LordSkippy).
//!
//! PlanetFab exports a body's maps from the player's own game files, on their own PC. StarScreen
//! never ships or shares those maps: the bridge reads the player's exports from their PlanetFab
//! folder and sends their panels two small pictures made from them. Without PlanetFab the panels
//! draw each body themselves.
//!
//! - the globe: the whole body, equirectangular, 256 × 128;
//! - the close-up: the ground around the player, 160 × 160, wide enough to show the way to
//!   VerseGuide's destination.
//!
//! Only equirectangular exports wrap onto a globe: `--projection equirectangular`, or Projection:
//! Equirectangular in PlanetFab's window.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, Context, Result};

/// A picture for the panels: RGB565 pixels over a lat/lon box (equirectangular).
#[derive(Clone, Debug)]
pub struct PlanetTex {
    /// 0 the globe, 1 the close-up.
    pub kind: u8,
    pub rev: i32,
    pub w: u16,
    pub h: u16,
    /// Top edge (deg, north positive) and left edge (deg, east positive).
    pub lat0: f32,
    pub lon0: f32,
    /// Height and width of the box in degrees.
    pub dlat: f32,
    pub dlon: f32,
    pub px: Arc<Vec<u16>>,
}

pub const GLOBE_W: usize = 256;
pub const GLOBE_H: usize = 128;
pub const CLOSE: usize = 160;
/// A panel's closer view: with its header, within what the panels take (256 × 160).
const VIEW: usize = 200;
const CHUNK: usize = 480;

/// PLANET messages: `kind:u8 ‖ rev:i32 ‖ chunk:u16 ‖ chunks:u16 ‖ data`, where the data of all
/// chunks together is a 20-byte header (w:u16 h:u16 lat0 lon0 dlat dlon as f32) then the pixels.
pub fn payloads(t: &PlanetTex) -> Vec<Vec<u8>> {
    let mut data = Vec::with_capacity(20 + t.px.len() * 2);
    data.extend_from_slice(&t.w.to_le_bytes());
    data.extend_from_slice(&t.h.to_le_bytes());
    for f in [t.lat0, t.lon0, t.dlat, t.dlon] {
        data.extend_from_slice(&f.to_le_bytes());
    }
    for p in t.px.iter() {
        data.extend_from_slice(&p.to_le_bytes());
    }
    let chunks: Vec<&[u8]> = data.chunks(CHUNK).collect();
    let n = chunks.len() as u16;
    chunks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut p = Vec::with_capacity(10 + c.len());
            p.push(crate::wire::msg::PLANET);
            p.push(t.kind);
            p.extend_from_slice(&t.rev.to_le_bytes());
            p.extend_from_slice(&(i as u16).to_le_bytes());
            p.extend_from_slice(&n.to_le_bytes());
            p.extend_from_slice(c);
            p
        })
        .collect()
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// Mean radius in km of the bodies people land on, for working out where VerseGuide's destination
/// is when PlanetFab's metadata isn't there to say.
pub fn known_radius_km(body: &str) -> Option<f64> {
    let r = match norm(body).as_str() {
        "hurston" => 1000.0,
        "arial" => 344.5,
        "aberdeen" => 274.0,
        "magda" => 340.8,
        "ita" => 325.0,
        "cellin" => 260.0,
        "daymar" => 295.0,
        "yela" => 313.0,
        "arccorp" => 800.0,
        "lyria" => 223.0,
        "wala" => 283.0,
        "microtech" => 1000.0,
        "calliope" => 240.0,
        "clio" => 337.0,
        "euterpe" => 213.0,
        _ => return None,
    };
    Some(r)
}

/// VerseGuide's distance text ("42.1 km", "830 m", "1.2 Mm") in metres.
pub fn parse_distance_m(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', "");
    let split = t.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))?;
    let (num, unit) = t.split_at(split);
    let v: f64 = num.trim().parse().ok()?;
    let mult = match unit.trim().to_ascii_lowercase().as_str() {
        "m" => 1.0,
        "km" => 1e3,
        "mm" => 1e6,
        "gm" => 1e9,
        _ => return None,
    };
    Some(v * mult)
}

/// The point `dist_m` away along `bearing_deg` from (lat, lon), on a sphere of `radius_km`.
pub fn destination(lat: f64, lon: f64, bearing_deg: f64, dist_m: f64, radius_km: f64) -> (f64, f64) {
    let (p1, l1, th) = (lat.to_radians(), lon.to_radians(), bearing_deg.to_radians());
    let d = dist_m / (radius_km * 1000.0);
    let p2 = (p1.sin() * d.cos() + p1.cos() * d.sin() * th.cos()).asin();
    let l2 = l1 + (th.sin() * d.sin() * p1.cos()).atan2(d.cos() - p1.sin() * p2.sin());
    let mut lon2 = l2.to_degrees();
    while lon2 > 180.0 {
        lon2 -= 360.0;
    }
    while lon2 < -180.0 {
        lon2 += 360.0;
    }
    (p2.to_degrees(), lon2)
}

/// PlanetFab's output folder: the one set in Options, else Documents\PlanetFab (and the OneDrive
/// Documents folder Windows often uses instead).
pub fn default_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from) {
        v.push(home.join("Documents").join("PlanetFab"));
        v.push(home.join("OneDrive").join("Documents").join("PlanetFab"));
        v.push(home.join("PlanetFab").join("exports"));
    }
    v
}

/// An equirectangular colour export of `body` under `dir`, the shaded one first, largest first.
pub fn find_export(dir: &Path, body: &str) -> Option<PathBuf> {
    find_layer(dir, body, 0)
}

/// The same for a layer: 0 the surface (colour), 1 the biome classes, 2 the flat biome classes
/// (to tell which biome a point is in).
pub fn find_layer(dir: &Path, body: &str, layer: u8) -> Option<PathBuf> {
    let suffixes: &[(&str, u8)] = match layer {
        0 => &[("_color_shaded.png", 2), ("_color.png", 1)],
        1 => &[("_biome_classes_shaded.png", 2), ("_biome_classes.png", 1)],
        _ => &[("_biome_classes.png", 1)],
    };
    let want = norm(body);
    if want.len() < 3 {
        return None;
    }
    let mut best: Option<(u8, u64, PathBuf)> = None;
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 3 {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            if !name.ends_with(".png") || name.contains("eckert") || name.contains("equalearth") || name.contains("_disc_") {
                continue;
            }
            let Some(rank) = suffixes.iter().find(|(sfx, _)| name.ends_with(sfx)).map(|x| x.1) else { continue };
            // The body's name as its own part of the file name: "stanton2b_daymar_..." or
            // "stanton_crusader_daymar_...", never "daymar" inside another word.
            // PlanetFab's folders: "<code>_<name>", the name with hyphens ("nyx1_nyx-i", "pyro4_pyro-iv").
            let stem_parts: Vec<String> = name.trim_end_matches(".png").split(['_', ' ']).map(norm).collect();
            if !stem_parts.iter().any(|s| *s == want) {
                continue;
            }
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            if best.as_ref().is_none_or(|(r, s, _)| (rank, size) > (*r, *s)) {
                best = Some((rank, size, p));
            }
        }
    }
    best.map(|b| b.2)
}

/// The body's radius in km from the .json PlanetFab writes next to its maps, if one says.
pub fn radius_from_metadata(image: &Path) -> Option<f64> {
    let dir = image.parent()?;
    let stem = image.file_name()?.to_str()?;
    let base = stem
        .trim_end_matches(".png")
        .trim_end_matches("_color_shaded")
        .trim_end_matches("_color")
        .trim_end_matches("_biome_classes_shaded")
        .trim_end_matches("_biome_classes");
    let mut candidates = vec![dir.join(format!("{base}.json"))];
    if let Ok(rd) = std::fs::read_dir(dir) {
        candidates.extend(rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")));
    }
    for c in candidates {
        let Ok(bytes) = std::fs::read(&c) else { continue };
        let Ok(j) = serde_json::from_slice::<serde_json::Value>(&bytes) else { continue };
        if let Some(r) = find_radius(&j) {
            return Some(r);
        }
    }
    None
}

fn find_radius(j: &serde_json::Value) -> Option<f64> {
    match j {
        serde_json::Value::Object(m) => {
            for (k, v) in m {
                let k = k.to_lowercase();
                if let Some(x) = v.as_f64() {
                    if k == "radius_km" || k == "radius_kilometers" {
                        return Some(x);
                    }
                    if k == "radius_m" || k == "radius_meters" {
                        return Some(x / 1000.0);
                    }
                    if k == "radius" {
                        // Metres when it's that large: no landable body is over 10,000 km.
                        return Some(if x > 10_000.0 { x / 1000.0 } else { x });
                    }
                }
            }
            m.values().find_map(find_radius)
        }
        serde_json::Value::Array(a) => a.iter().find_map(find_radius),
        _ => None,
    }
}

fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | (b as u16 >> 3)
}

/// A body's surface in memory, in RGB565, up to 8192 wide.
pub struct Surface {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u16>,
    pub radius_km: Option<f64>,
}

impl Surface {
    /// Reads a PlanetFab colour export. Rows are taken one at a time, and a map over 8192 wide is
    /// thinned as it's read.
    pub fn load(path: &Path) -> Result<Surface> {
        let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let mut dec = png::Decoder::new(std::io::BufReader::new(file));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().map_err(|e| anyhow!("{}: {e}", path.display()))?;
        let info = reader.info();
        let (iw, ih) = (info.width as usize, info.height as usize);
        if iw < 64 || ih < 32 || iw > 65_536 || ih > 32_768 {
            return Err(anyhow!("{} is {iw} × {ih}: not a planet map", path.display()));
        }
        let step = iw.div_ceil(8192).max(1);
        let (w, h) = (iw / step, ih / step);
        let mut px = vec![0u16; w * h];
        let mut y = 0usize;
        while let Some(row) = reader.next_row().map_err(|e| anyhow!("{}: {e}", path.display()))? {
            let data = row.data();
            let chans = data.len() / iw;
            if y % step == 0 && y / step < h && chans >= 3 {
                let oy = y / step;
                for ox in 0..w {
                    let i = ox * step * chans;
                    px[oy * w + ox] = rgb565(data[i], data[i + 1], data[i + 2]);
                }
            }
            y += 1;
        }
        Ok(Surface { w, h, px, radius_km: radius_from_metadata(path) })
    }

    fn rgb(&self, x: usize, y: usize) -> (u32, u32, u32) {
        let p = self.px[y.min(self.h - 1) * self.w + x % self.w] as u32;
        (((p >> 11) & 31) << 3, ((p >> 5) & 63) << 2, (p & 31) << 3)
    }

    /// The colour at a point, blended from the four pixels round it.
    pub fn sample(&self, lat: f64, lon: f64) -> [u8; 3] {
        let fy = ((90.0 - lat) / 180.0 * self.h as f64 - 0.5).clamp(0.0, (self.h - 1) as f64);
        let fx = ((lon + 180.0).rem_euclid(360.0) / 360.0 * self.w as f64 - 0.5).rem_euclid(self.w as f64);
        let (x0, y0, tx, ty) = (fx.floor() as usize, fy.floor() as usize, fx.fract(), fy.fract());
        let (a, b, c, d) = (self.rgb(x0, y0), self.rgb(x0 + 1, y0), self.rgb(x0, y0 + 1), self.rgb(x0 + 1, y0 + 1));
        let mix = |p: u32, q: u32, r: u32, s: u32| ((f64::from(p) * (1.0 - tx) + f64::from(q) * tx) * (1.0 - ty) + (f64::from(r) * (1.0 - tx) + f64::from(s) * tx) * ty) as u8;
        [mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1), mix(a.2, b.2, c.2, d.2)]
    }

    /// The whole body, box-averaged to 256 × 128.
    pub fn globe(&self, rev: i32) -> PlanetTex {
        let mut out = vec![0u16; GLOBE_W * GLOBE_H];
        let (sx, sy) = (self.w as f64 / GLOBE_W as f64, self.h as f64 / GLOBE_H as f64);
        let step = ((sx / 4.0).max(1.0)) as usize;
        for gy in 0..GLOBE_H {
            for gx in 0..GLOBE_W {
                let (x0, x1) = ((gx as f64 * sx) as usize, (((gx + 1) as f64 * sx) as usize).max((gx as f64 * sx) as usize + 1));
                let (y0, y1) = ((gy as f64 * sy) as usize, (((gy + 1) as f64 * sy) as usize).max((gy as f64 * sy) as usize + 1));
                let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                for y in (y0..y1.min(self.h)).step_by(step) {
                    for x in (x0..x1.min(self.w)).step_by(step) {
                        let (pr, pg, pb) = self.rgb(x, y);
                        r += pr;
                        g += pg;
                        b += pb;
                        n += 1;
                    }
                }
                let n = n.max(1);
                out[gy * GLOBE_W + gx] = rgb565((r / n) as u8, (g / n) as u8, (b / n) as u8);
            }
        }
        PlanetTex { kind: 0, rev, w: GLOBE_W as u16, h: GLOBE_H as u16, lat0: 90.0, lon0: -180.0, dlat: 180.0, dlon: 360.0, px: Arc::new(out) }
    }

    /// The ground around (lat, lon), `span_km` across, 160 × 160.
    pub fn close_up(&self, rev: i32, lat: f64, lon: f64, span_km: f64, radius_km: f64) -> PlanetTex {
        self.ground(1, CLOSE, rev, lat, lon, span_km, radius_km)
    }

    /// The same, `n` × `n`, sampled bilinearly.
    fn ground(&self, kind: u8, n: usize, rev: i32, lat: f64, lon: f64, span_km: f64, radius_km: f64) -> PlanetTex {
        let dlat = (span_km / (radius_km * std::f64::consts::PI / 180.0)).min(170.0);
        let dlon = (dlat / lat.to_radians().cos().max(0.15)).min(360.0);
        let (lat0, lon0) = (lat + dlat / 2.0, lon - dlon / 2.0);
        let mut out = vec![0u16; n * n];
        for oy in 0..n {
            let la = lat0 - dlat * (oy as f64 + 0.5) / n as f64;
            let fy = ((90.0 - la) / 180.0 * self.h as f64 - 0.5).clamp(0.0, (self.h - 1) as f64);
            let (y0, ty) = (fy.floor() as usize, fy - fy.floor());
            for ox in 0..n {
                let lo = lon0 + dlon * (ox as f64 + 0.5) / n as f64;
                let fx = ((lo + 180.0).rem_euclid(360.0)) / 360.0 * self.w as f64 - 0.5;
                let fx = fx.rem_euclid(self.w as f64);
                let (x0, tx) = (fx.floor() as usize, fx - fx.floor());
                let (a, b, c, d) = (self.rgb(x0, y0), self.rgb(x0 + 1, y0), self.rgb(x0, y0 + 1), self.rgb(x0 + 1, y0 + 1));
                let mix = |p: u32, q: u32, r: u32, s: u32| {
                    let top = p as f64 * (1.0 - tx) + q as f64 * tx;
                    let bot = r as f64 * (1.0 - tx) + s as f64 * tx;
                    (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u8
                };
                out[oy * n + ox] = rgb565(mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1), mix(a.2, b.2, c.2, d.2));
            }
        }
        PlanetTex { kind, rev, w: n as u16, h: n as u16, lat0: lat0 as f32, lon0: lon0 as f32, dlat: dlat as f32, dlon: dlon as f32, px: Arc::new(out) }
    }
}

/// PlanetFab's flat biome classes of a body, as class numbers on a 2048 × 1024 grid, with the
/// legend (_biome_classes.txt: "#rrggbb  share%  snowy%  name" per class).
pub struct BiomeMap {
    w: usize,
    h: usize,
    idx: Vec<u8>,
    names: Vec<String>,
}

impl BiomeMap {
    pub fn parse_legend(text: &str) -> Vec<((u8, u8, u8), String)> {
        text.lines()
            .filter_map(|l| {
                let l = l.trim();
                let hex = l.strip_prefix('#')?;
                if hex.len() < 6 {
                    return None;
                }
                let c = u32::from_str_radix(&hex[..6], 16).ok()?;
                // Then the share and the snowy share (each ends with %), then the name.
                let rest = &hex[6..];
                let mut parts = rest.split_whitespace().peekable();
                while parts.peek().is_some_and(|p| p.ends_with('%')) {
                    parts.next();
                }
                let name: Vec<&str> = parts.collect();
                if name.is_empty() {
                    return None;
                }
                Some((((c >> 16) as u8, (c >> 8) as u8, c as u8), name.join(" ")))
            })
            .collect()
    }

    pub fn load(png_path: &Path) -> Result<BiomeMap> {
        let legend_path = png_path.with_extension("txt");
        let legend = BiomeMap::parse_legend(&std::fs::read_to_string(&legend_path).with_context(|| format!("reading {}", legend_path.display()))?);
        if legend.is_empty() {
            return Err(anyhow!("{} has no classes", legend_path.display()));
        }
        let file = std::fs::File::open(png_path)?;
        let mut dec = png::Decoder::new(std::io::BufReader::new(file));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().map_err(|e| anyhow!("{}: {e}", png_path.display()))?;
        let (iw, ih) = (reader.info().width as usize, reader.info().height as usize);
        let step = iw.div_ceil(2048).max(1);
        let (w, h) = (iw / step, ih / step);
        let mut idx = vec![255u8; w * h];
        let mut cache: HashMap<(u8, u8, u8), u8> = HashMap::new();
        let mut y = 0;
        while let Some(row) = reader.next_row().map_err(|e| anyhow!("{}: {e}", png_path.display()))? {
            let data = row.data();
            let ch = data.len() / iw;
            if y % step == 0 && y / step < h && ch >= 3 {
                for ox in 0..w {
                    let i = ox * step * ch;
                    if ch == 4 && data[i + 3] < 128 {
                        continue;
                    }
                    let c = (data[i], data[i + 1], data[i + 2]);
                    let k = *cache.entry(c).or_insert_with(|| {
                        legend
                            .iter()
                            .enumerate()
                            .min_by_key(|(_, (l, _))| {
                                let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
                                d(l.0, c.0) + d(l.1, c.1) + d(l.2, c.2)
                            })
                            .map(|(i, _)| i as u8)
                            .unwrap_or(255)
                    });
                    idx[(y / step) * w + ox] = k;
                }
            }
            y += 1;
        }
        Ok(BiomeMap { w, h, idx, names: legend.into_iter().map(|l| l.1).collect() })
    }

    pub fn at(&self, lat: f64, lon: f64) -> Option<String> {
        let x = (((lon + 180.0).rem_euclid(360.0)) / 360.0 * self.w as f64) as usize;
        let y = ((90.0 - lat.clamp(-90.0, 90.0)) / 180.0 * self.h as f64) as usize;
        let k = *self.idx.get(y.min(self.h - 1) * self.w + x.min(self.w - 1))?;
        self.names.get(k as usize).cloned()
    }
}

/// What the planet worker is asked for: the body, where the player is and where they're going.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub body: String,
    pub lat: f64,
    pub lon: f64,
    pub dest: Option<(f64, f64)>,
    /// The player's position is known. Without it only the globe is made.
    pub located: bool,
    /// 0 the surface, 1 the biomes (the surface when there's no biome map).
    pub layer: u8,
}

/// The planet worker's results, read by the main loop each tick.
#[derive(Default)]
pub struct Maps {
    pub globe: Option<Arc<PlanetTex>>,
    pub close: Option<Arc<PlanetTex>>,
    /// The radius PlanetFab's metadata gives for the current body.
    pub radius_km: Option<f64>,
    /// What PlanetFab exported of this body: its surface, its biome classes.
    pub has_surface: bool,
    pub has_biomes: bool,
    /// The biome you're in, from the biome classes and their legend.
    pub biome_here: Option<String>,
}

/// The map in use and its body's radius, for the closer views panels ask for.
static SURFACE: std::sync::Mutex<Option<(Arc<Surface>, f64)>> = std::sync::Mutex::new(None);

/// The ground a panel's globe has been flown down to (picture kind 10); None without a map of it.
pub fn view(lat: f64, lon: f64, span_km: f64) -> Option<PlanetTex> {
    static REV: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);
    if ![lat, lon, span_km].iter().all(|v| v.is_finite()) || lat.abs() > 90.0 || span_km <= 0.0 {
        return None;
    }
    let (s, radius) = SURFACE.lock().expect("surface").clone()?;
    let rev = REV.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Some(s.ground(10, VIEW, rev, lat, lon.rem_euclid(360.0) - if lon.rem_euclid(360.0) > 180.0 { 360.0 } else { 0.0 }, span_km.min(radius * 2.5), radius))
}

/// Starts the worker that loads the current body's PlanetFab map and makes the panels' pictures
/// from it. `dir` overrides where PlanetFab's exports are looked for.
pub fn start(dir: Option<PathBuf>) -> (std::sync::mpsc::Sender<Want>, Arc<std::sync::Mutex<Maps>>) {
    let (tx, rx) = std::sync::mpsc::channel::<Want>();
    let maps = Arc::new(std::sync::Mutex::new(Maps::default()));
    let out = Arc::clone(&maps);
    std::thread::spawn(move || {
        let dirs: Vec<PathBuf> = match dir {
            Some(d) => vec![d],
            None => default_dirs(),
        };
        let mut body = String::new();
        let mut layer = 0u8;
        let mut surface: Option<Arc<Surface>> = None;
        let mut biomes: Option<BiomeMap> = None;
        let mut biome_at: Option<(f64, f64)> = None;
        let mut rev = 0i32;
        let mut last_close: Option<(f64, f64, f64, Option<(f64, f64)>)> = None; // lat, lon, span, dest
        let mut told_missing = std::collections::HashSet::new();
        while let Ok(mut want) = rx.recv() {
            // Only the newest request matters.
            while let Ok(w) = rx.try_recv() {
                want = w;
            }
            let new_body = norm(&want.body) != norm(&body);
            if new_body || want.layer != layer {
                if new_body {
                    // Which layers PlanetFab exported, and the biome legend.
                    biomes = dirs.iter().find_map(|d| find_layer(d, &want.body, 2)).and_then(|p| match BiomeMap::load(&p) {
                        Ok(b) => Some(b),
                        Err(e) => {
                            tracing::warn!("couldn't read the biome map of {}: {e:#}", want.body);
                            None
                        }
                    });
                    biome_at = None;
                }
                body = want.body.clone();
                layer = want.layer;
                surface = None;
                *SURFACE.lock().expect("surface") = None;
                last_close = None;
                let has_surface = dirs.iter().any(|d| find_layer(d, &body, 0).is_some());
                let has_biomes = dirs.iter().any(|d| find_layer(d, &body, 1).is_some());
                *out.lock().expect("maps") = Maps { has_surface, has_biomes, ..Maps::default() };
                let found = if layer == 1 { dirs.iter().find_map(|d| find_layer(d, &body, 1)) } else { None }.or_else(|| dirs.iter().find_map(|d| find_export(d, &body)));
                match found {
                    Some(path) => match Surface::load(&path) {
                        Ok(s) => {
                            rev = rev.wrapping_add(1);
                            tracing::info!(body = %body, file = %path.display(), width = s.w, "PlanetFab map loaded");
                            let mut m = out.lock().expect("maps");
                            m.globe = Some(Arc::new(s.globe(rev)));
                            m.radius_km = s.radius_km;
                            let s = Arc::new(s);
                            if let Some(km) = s.radius_km.or_else(|| known_radius_km(&body)) {
                                *SURFACE.lock().expect("surface") = Some((Arc::clone(&s), km));
                            }
                            surface = Some(s);
                        }
                        Err(e) => tracing::warn!("couldn't read the PlanetFab map for {body}: {e:#}"),
                    },
                    None => {
                        if told_missing.insert(norm(&body)) {
                            tracing::info!(
                                "no PlanetFab map of {body} (an equirectangular colour export in {}): the panels draw it themselves",
                                dirs.first().map(|d| d.display().to_string()).unwrap_or_default()
                            );
                        }
                    }
                }
            }
            if want.located {
                if let Some(b) = &biomes {
                    if biome_at.is_none_or(|(la, lo)| (la - want.lat).abs() > 0.05 || (lo - want.lon).abs() > 0.05) {
                        biome_at = Some((want.lat, want.lon));
                        out.lock().expect("maps").biome_here = b.at(want.lat, want.lon);
                    }
                }
            }
            let Some(s) = &surface else { continue };
            if !want.located {
                // Where on the body is unknown: no close-up.
                if last_close.take().is_some() {
                    out.lock().expect("maps").close = None;
                }
                continue;
            }
            let Some(radius) = s.radius_km.or_else(|| known_radius_km(&body)) else { continue };
            // The close-up: wide enough for the way to the destination, at least 12 km; made again
            // when the player leaves its middle third or the destination changes.
            let km_per_deg = radius * std::f64::consts::PI / 180.0;
            let dest_km = want.dest.map(|(la, lo)| {
                let dla = (la - want.lat) * km_per_deg;
                let dlo = (lo - want.lon) * km_per_deg * want.lat.to_radians().cos();
                (dla * dla + dlo * dlo).sqrt()
            });
            let span = (dest_km.unwrap_or(0.0) * 2.4).clamp(12.0, 600.0);
            let stale = match last_close {
                None => true,
                Some((la, lo, sp, d)) => {
                    let moved = ((want.lat - la).powi(2) + ((want.lon - lo) * want.lat.to_radians().cos()).powi(2)).sqrt() * km_per_deg;
                    moved > sp / 6.0 || (span - sp).abs() > sp * 0.4 || d != want.dest
                }
            };
            if stale {
                // Centred between the player and the destination, so both are on it.
                let (cla, clo) = match want.dest {
                    Some((la, lo)) => ((want.lat + la) / 2.0, want.lon + ((lo - want.lon + 540.0) % 360.0 - 180.0) / 2.0),
                    None => (want.lat, want.lon),
                };
                rev = rev.wrapping_add(1);
                let t = s.close_up(rev, cla, clo, span, radius);
                out.lock().expect("maps").close = Some(Arc::new(t));
                last_close = Some((want.lat, want.lon, span, want.dest));
            }
        }
    });
    (tx, maps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_parse() {
        assert_eq!(parse_distance_m("42.1 km"), Some(42_100.0));
        assert_eq!(parse_distance_m("830 m"), Some(830.0));
        assert_eq!(parse_distance_m("1,204 m"), Some(1204.0));
        assert_eq!(parse_distance_m("1.5 Mm"), Some(1_500_000.0));
        assert_eq!(parse_distance_m("far"), None);
    }

    #[test]
    fn destination_is_where_the_bearing_leads() {
        // Due north along a meridian: latitude grows by the arc, longitude stays.
        let r = 295.0;
        let quarter = std::f64::consts::PI * r * 1000.0 / 2.0;
        let (la, lo) = destination(0.0, 10.0, 0.0, quarter, r);
        assert!((la - 90.0).abs() < 1e-6 && (lo - 10.0).abs() < 1e-6, "{la} {lo}");
        // Due east on the equator: longitude grows.
        let (la, lo) = destination(0.0, 0.0, 90.0, quarter / 9.0, r);
        assert!(la.abs() < 1e-6 && (lo - 10.0).abs() < 1e-6, "{la} {lo}");
    }

    /// A real export: `PF_REAL=<folder> cargo test -- --ignored real_export`.
    #[test]
    #[ignore]
    fn real_export() {
        let dir = PathBuf::from(std::env::var("PF_REAL").expect("PF_REAL"));
        let f = find_export(&dir, "Nyx I").expect("found");
        println!("{} radius {:?}", f.display(), radius_from_metadata(&f));
        let t = std::time::Instant::now();
        let s = Surface::load(&f).expect("loads");
        println!("loaded {}x{} in {:?}", s.w, s.h, t.elapsed());
        let g = s.globe(1);
        println!("globe {}x{} first px {:04x} mid px {:04x}", g.w, g.h, g.px[0], g.px[g.px.len() / 2]);
        let c = s.close_up(2, 4.03, 45.26, 40.0, 1000.0);
        println!("close {}x{} mid px {:04x}", c.w, c.h, c.px[c.px.len() / 2]);
        let png = |name: &str, w: usize, h: usize, px: &[u16]| {
            let mut out = Vec::new();
            for p in px { let p = *p as u32; out.extend([((p >> 11) << 3) as u8, (((p >> 5) & 63) << 2) as u8, ((p & 31) << 3) as u8]); }
            let file = std::fs::File::create(format!("/tmp/{name}.png")).unwrap();
            let mut e = png::Encoder::new(file, w as u32, h as u32);
            e.set_color(png::ColorType::Rgb);
            e.write_header().unwrap().write_image_data(&out).unwrap();
        };
        png("pf_globe", g.w as usize, g.h as usize, &g.px);
        png("pf_close", c.w as usize, c.h as usize, &c.px);
    }

    #[test]
    fn exports_are_found_by_body_and_projection() {
        let dir = std::env::temp_dir().join(format!("pf-test-{}", std::process::id()));
        let d = dir.join("stanton2b_daymar");
        std::fs::create_dir_all(&d).unwrap();
        for n in ["stanton2b_daymar_8192x4096_eckert4_color_shaded.png", "stanton2b_daymar_4096x2048_color.png", "stanton2b_daymar_8192x4096_color_shaded.png"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        std::fs::write(d.join("stanton2b_daymar_8192x4096.json"), br#"{"planet": {"name": "Daymar", "radius_km": 295.0}}"#).unwrap();
        // Names with hyphens, as PlanetFab writes them (seen on a real export).
        for (folder, body) in [("nyx1_nyx-i", "Nyx I"), ("pyro4_pyro-iv", "Pyro IV")] {
            let nd = dir.join(folder);
            std::fs::create_dir_all(&nd).unwrap();
            std::fs::write(nd.join(format!("{folder}_8192x4096_color_shaded.png")), b"x").unwrap();
            assert!(find_export(&dir, body).is_some_and(|p| p.to_string_lossy().contains(folder)), "{body}");
        }
        std::fs::write(dir.join("nyx1_nyx-i").join("nyx1_nyx-i_8192x4096.json"), br#"{"planet": {"name": "Nyx I", "radius_m": 1000000.0}}"#).unwrap();
        assert_eq!(radius_from_metadata(&dir.join("nyx1_nyx-i").join("nyx1_nyx-i_8192x4096_color_shaded.png")), Some(1000.0));
        assert!(find_export(&dir, "Nyx").is_none(), "Nyx alone isn't Nyx I");
        let f = find_export(&dir, "Daymar").unwrap();
        assert!(f.ends_with("stanton2b_daymar_8192x4096_color_shaded.png"), "{f:?}");
        assert_eq!(find_export(&dir, "Yela"), None);
        assert_eq!(radius_from_metadata(&f), Some(295.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_map_becomes_a_globe_and_a_close_up() {
        // A map whose west half is red and east half blue.
        let (w, h) = (512usize, 256usize);
        let mut px = vec![0u16; w * h];
        for y in 0..h {
            for x in 0..w {
                px[y * w + x] = if x < w / 2 { rgb565(255, 0, 0) } else { rgb565(0, 0, 255) };
            }
        }
        let s = Surface { w, h, px, radius_km: Some(295.0) };
        let g = s.globe(1);
        assert_eq!((g.w, g.h, g.px.len()), (256, 128, 256 * 128));
        assert_eq!(g.px[10], rgb565(255, 0, 0));
        assert_eq!(g.px[250], rgb565(0, 0, 255));
        let c = s.close_up(2, 10.0, 90.0, 40.0, 295.0);
        assert_eq!(c.px.len(), CLOSE * CLOSE);
        assert!(c.px.iter().all(|p| *p == rgb565(0, 0, 255)));
        let p = payloads(&c);
        let total: usize = p.iter().map(|x| x.len() - 10).sum();
        assert_eq!(total, 20 + CLOSE * CLOSE * 2);
        assert!(p.iter().all(|x| x.len() + 2 <= crate::wire::MAX_FRAME));
    }
}
