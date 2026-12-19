//! Ship outlines for the panels' hologram: a wireframe of the ship, drawn as the cockpit's own
//! SELF STATUS and SHIELDS screens draw it.
//!
//! A triangle mesh becomes an outline in three steps: its crease edges (where two faces meet at
//! more than 38 degrees, plus open borders), a fixed view from behind and above, and a budget of
//! the longest segments, quantised to signed bytes. The panel only draws lines.
//!
//! Meshes come from two places:
//! - a generic ship built here, ours, used by the demo and whenever no model is to be had;
//! - with `--ship-models`, FleetYards.net's public 3D models (the community ship database). The
//!   bridge asks FleetYards only after that opt-in, keeps the files in a cache folder on this PC
//!   and sends only the outline to the panels. Nothing is re-hosted.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use anyhow::{anyhow, bail, Context, Result};

/// The crease angle, as Starglance uses for the same models.
const CREASE_DEG: f32 = 38.0;
/// Segments sent to a panel. 4 bytes each, 120 to a message.
pub const BUDGET: usize = 720;
pub const SEGS_PER_CHUNK: usize = 120;

#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// Changes whenever the outline does; the panel compares it with the `shape_rev` field.
    pub rev: i32,
    /// x1, y1, x2, y2 in -127..=127, y down, nose up the screen.
    pub segs: Vec<[i8; 4]>,
}

// ---------------------------------------------------------------- mesh to outline

pub struct Mesh {
    pub pos: Vec<[f32; 3]>,
    pub tri: Vec<[u32; 3]>,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: [f32; 3]) -> Option<[f32; 3]> {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    (l > 1e-12).then(|| [a[0] / l, a[1] / l, a[2] / l])
}

/// The crease and border edges of a mesh, as pairs of points. Vertices at the same place are
/// welded first, since models split them along seams.
pub fn crease_edges(m: &Mesh) -> Vec<([f32; 3], [f32; 3])> {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &m.pos {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max).max(1e-6);
    let q = size / 20000.0;
    let mut weld: HashMap<[i32; 3], u32> = HashMap::new();
    let mut remap = Vec::with_capacity(m.pos.len());
    let mut wpos: Vec<[f32; 3]> = Vec::new();
    for p in &m.pos {
        let key = [(p[0] / q).round() as i32, (p[1] / q).round() as i32, (p[2] / q).round() as i32];
        let id = *weld.entry(key).or_insert_with(|| {
            wpos.push(*p);
            (wpos.len() - 1) as u32
        });
        remap.push(id);
    }
    let cos_lim = CREASE_DEG.to_radians().cos();
    // edge (lo, hi) -> first face normal, and whether a second face agreed with it
    let mut edges: HashMap<(u32, u32), ([f32; 3], u8, bool)> = HashMap::new();
    for t in &m.tri {
        let v = [remap[t[0] as usize], remap[t[1] as usize], remap[t[2] as usize]];
        if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
            continue;
        }
        let Some(n) = norm(cross(sub(wpos[v[1] as usize], wpos[v[0] as usize]), sub(wpos[v[2] as usize], wpos[v[0] as usize]))) else {
            continue;
        };
        for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
            let key = (a.min(b), a.max(b));
            match edges.get_mut(&key) {
                None => {
                    edges.insert(key, (n, 1, false));
                }
                Some(e) => {
                    let d = e.0[0] * n[0] + e.0[1] * n[1] + e.0[2] * n[2];
                    e.1 = e.1.saturating_add(1);
                    if d < cos_lim {
                        e.2 = true;
                    }
                }
            }
        }
    }
    edges
        .into_iter()
        .filter(|(_, (_, count, crease))| *count == 1 || *crease)
        .map(|((a, b), _)| (wpos[a as usize], wpos[b as usize]))
        .collect()
}

/// The hologram view: from behind and above, looking forward and down, as the cockpit shows it.
/// Models are glTF's way round: Y up, nose towards -Z.
fn project(p: [f32; 3], centre: [f32; 3]) -> [f32; 2] {
    let (x, y, z) = (p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]);
    let pitch = 52f32.to_radians(); // how far above the ship the camera sits
    let (s, c) = pitch.sin_cos();
    // Rotate about X so that "down the screen" is toward the tail and up.
    let sy = y * c - z * s; // up on screen  (y up, -z forward)
    let sz = y * s + z * c; // depth, toward the viewer
    // Mild perspective, so the nose reads as further away.
    let k = 1.0 / (1.0 + sz * 0.18);
    [x * k, -sy * k]
}

/// An outline from crease edges: projected, fitted to -127..127 keeping its aspect, shortest
/// segments dropped to the budget.
pub fn outline_from_edges(edges: &[([f32; 3], [f32; 3])], rev: i32) -> Outline {
    if edges.is_empty() {
        return Outline { rev, segs: Vec::new() };
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (a, b) in edges {
        for p in [a, b] {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max).max(1e-6);
    let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let unit = |p: [f32; 3]| [(p[0] - centre[0]) / size * 2.0, (p[1] - centre[1]) / size * 2.0, (p[2] - centre[2]) / size * 2.0];
    let mut flat: Vec<([f32; 2], [f32; 2], f32)> = edges
        .iter()
        .map(|(a, b)| {
            let pa = project(unit(*a), [0.0; 3]);
            let pb = project(unit(*b), [0.0; 3]);
            let len = ((pa[0] - pb[0]).powi(2) + (pa[1] - pb[1]).powi(2)).sqrt();
            (pa, pb, len)
        })
        .collect();
    let (mut fx0, mut fy0, mut fx1, mut fy1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (a, b, _) in &flat {
        for p in [a, b] {
            fx0 = fx0.min(p[0]);
            fy0 = fy0.min(p[1]);
            fx1 = fx1.max(p[0]);
            fy1 = fy1.max(p[1]);
        }
    }
    let span = (fx1 - fx0).max(fy1 - fy0).max(1e-6);
    let (cx, cy) = ((fx0 + fx1) / 2.0, (fy0 + fy1) / 2.0);
    let qz = |v: f32, c: f32| ((v - c) / span * 254.0).round().clamp(-127.0, 127.0) as i8;
    flat.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut seen = std::collections::HashSet::new();
    let mut segs = Vec::with_capacity(BUDGET);
    for (a, b, _) in flat {
        let s = [qz(a[0], cx), qz(a[1], cy), qz(b[0], cx), qz(b[1], cy)];
        if s[0] == s[2] && s[1] == s[3] {
            continue;
        }
        let key = if (s[0], s[1]) <= (s[2], s[3]) { s } else { [s[2], s[3], s[0], s[1]] };
        if !seen.insert(key) {
            continue;
        }
        segs.push(s);
        if segs.len() >= BUDGET {
            break;
        }
    }
    Outline { rev, segs }
}

pub fn outline_from_mesh(m: &Mesh, rev: i32) -> Outline {
    outline_from_edges(&crease_edges(m), rev)
}

/// A stable revision for a ship class (never 0, which means "no outline").
pub fn rev_for(key: &str) -> i32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in key.bytes() {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    ((h & 0x7fff_ffff) | 1) as i32
}

// ---------------------------------------------------------------- the generic ship (ours)

/// A small fighter of our own design: a faceted fuselage, a canopy, swept wings with tip pods
/// and twin fins. Faceted on purpose, so its creases read as panel lines.
pub fn generic_ship() -> Mesh {
    let mut m = Mesh { pos: Vec::new(), tri: Vec::new() };
    // Fuselage: octagonal sections along Z (nose at -Z).
    let sections: [(f32, f32, f32, f32); 9] = [
        // z, half width, half height, centre y
        (-5.2, 0.05, 0.05, 0.0),
        (-4.4, 0.35, 0.28, 0.02),
        (-3.2, 0.70, 0.48, 0.06),
        (-1.8, 0.95, 0.62, 0.10),
        (-0.2, 1.05, 0.66, 0.10),
        (1.4, 1.00, 0.60, 0.08),
        (2.8, 0.90, 0.52, 0.06),
        (3.8, 0.80, 0.46, 0.04),
        (4.2, 0.62, 0.36, 0.04),
    ];
    let ring = |z: f32, w: f32, h: f32, cy: f32| -> Vec<[f32; 3]> {
        (0..8)
            .map(|i| {
                let a = (i as f32 + 0.5) * std::f32::consts::TAU / 8.0;
                [w * a.cos(), cy + h * a.sin(), z]
            })
            .collect()
    };
    let mut rings: Vec<u32> = Vec::new();
    for (z, w, h, cy) in sections {
        rings.push(m.pos.len() as u32);
        m.pos.extend(ring(z, w, h, cy));
    }
    for r in 0..rings.len() - 1 {
        for i in 0..8u32 {
            let (a, b) = (rings[r] + i, rings[r] + (i + 1) % 8);
            let (c, d) = (rings[r + 1] + i, rings[r + 1] + (i + 1) % 8);
            m.tri.push([a, c, b]);
            m.tri.push([b, c, d]);
        }
    }
    // Tail cap.
    let last = *rings.last().unwrap();
    let cap = m.pos.len() as u32;
    m.pos.push([0.0, 0.04, 4.3]);
    for i in 0..8u32 {
        m.tri.push([last + i, cap, last + (i + 1) % 8]);
    }
    // A box with its top face narrowed: wings, fins, pods and the canopy are all made of these.
    let slab = |m: &mut Mesh, c: [[f32; 3]; 8]| {
        let o = m.pos.len() as u32;
        m.pos.extend(c);
        for f in [[0, 1, 2, 3], [7, 6, 5, 4], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]] {
            m.tri.push([o + f[0], o + f[1], o + f[2]]);
            m.tri.push([o + f[0], o + f[2], o + f[3]]);
        }
    };
    for s in [-1.0f32, 1.0] {
        // Swept wing: root chord along the fuselage, tip further back.
        let (rx, tx) = (0.9 * s, 4.1 * s);
        slab(&mut m, [
            [rx, 0.06, -1.6], [tx, 0.02, 1.2], [tx, 0.02, 2.4], [rx, 0.06, 2.6],
            [rx, -0.10, -1.6], [tx, -0.06, 1.2], [tx, -0.06, 2.4], [rx, -0.10, 2.6],
        ]);
        // Wing-tip gun pod.
        let x = 4.15 * s;
        slab(&mut m, [
            [x - 0.14, 0.12, -0.6], [x + 0.14, 0.12, -0.6], [x + 0.16, 0.14, 2.6], [x - 0.16, 0.14, 2.6],
            [x - 0.14, -0.12, -0.6], [x + 0.14, -0.12, -0.6], [x + 0.16, -0.14, 2.6], [x - 0.16, -0.14, 2.6],
        ]);
        // Canted tail fin.
        let (bx, ux) = (0.55 * s, 1.15 * s);
        slab(&mut m, [
            [bx - 0.05, 0.55, 2.2], [bx + 0.05, 0.55, 2.2], [ux + 0.03, 1.55, 3.9], [ux - 0.03, 1.55, 3.9],
            [bx - 0.05, 0.55, 4.0], [bx + 0.05, 0.55, 4.0], [ux + 0.03, 1.55, 4.3], [ux - 0.03, 1.55, 4.3],
        ]);
        // Engine nacelle beside the tail.
        let nx = 0.75 * s;
        slab(&mut m, [
            [nx - 0.32, 0.30, 1.6], [nx + 0.32, 0.30, 1.6], [nx + 0.36, 0.34, 4.6], [nx - 0.36, 0.34, 4.6],
            [nx - 0.32, -0.30, 1.6], [nx + 0.32, -0.30, 1.6], [nx + 0.36, -0.34, 4.6], [nx - 0.36, -0.34, 4.6],
        ]);
    }
    // Canopy.
    slab(&mut m, [
        [-0.42, 0.62, -3.0], [0.42, 0.62, -3.0], [0.36, 0.95, -1.2], [-0.36, 0.95, -1.2],
        [-0.50, 0.55, -3.1], [0.50, 0.55, -3.1], [0.52, 0.62, -0.6], [-0.52, 0.62, -0.6],
    ]);
    m
}

pub fn generic_outline() -> Outline {
    outline_from_mesh(&generic_ship(), rev_for("generic"))
}

// ---------------------------------------------------------------- glb files

/// Every triangle of every mesh in a GLB file (Draco-compressed or not), in world space.
pub fn mesh_from_glb(bytes: &[u8]) -> Result<Mesh> {
    use draco_gltf::{ComponentType, MeshIndex, PrimitiveIndex};
    let scene = draco_gltf::import_slice(bytes, None).map_err(|e| anyhow!("{e}"))?;
    let doc = scene.document();
    let mut out = Mesh { pos: Vec::new(), tri: Vec::new() };

    let read_f = |a: &draco_gltf::PackedAttribute, i: usize, k: usize| -> f32 {
        let n = a.components() as usize;
        let b = a.bytes();
        let j = i * n + k;
        let norm = a.normalized();
        match a.component_type() {
            ComponentType::F32 => f32::from_le_bytes(b[j * 4..j * 4 + 4].try_into().unwrap()),
            ComponentType::I16 => {
                let v = i16::from_le_bytes([b[j * 2], b[j * 2 + 1]]) as f32;
                if norm { (v / 32767.0).max(-1.0) } else { v }
            }
            ComponentType::U16 => {
                let v = u16::from_le_bytes([b[j * 2], b[j * 2 + 1]]) as f32;
                if norm { v / 65535.0 } else { v }
            }
            ComponentType::I8 => {
                let v = b[j] as i8 as f32;
                if norm { (v / 127.0).max(-1.0) } else { v }
            }
            ComponentType::U8 => {
                let v = b[j] as f32;
                if norm { v / 255.0 } else { v }
            }
            _ => 0.0,
        }
    };

    // Walk the default scene (or every root) with each node's transform.
    let num = |v: draco_gltf::JsonRef<'_>| v.as_f64().unwrap_or(0.0) as f32;
    fn mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
        let mut r = [0.0; 16];
        for c in 0..4 {
            for rr in 0..4 {
                r[c * 4 + rr] = (0..4).map(|k| a[k * 4 + rr] * b[c * 4 + k]).sum();
            }
        }
        r
    }
    let local = |node: draco_gltf::Node<'_>| -> [f32; 16] {
        let v = node.value();
        if let Some(m) = v.get("matrix").and_then(|m| m.as_array()) {
            let vals: Vec<f32> = m.iter().map(num).collect();
            if vals.len() == 16 {
                let mut r = [0.0; 16];
                r.copy_from_slice(&vals);
                return r;
            }
        }
        let arr = |key: &str, n: usize, def: &[f32]| -> Vec<f32> {
            let vals: Vec<f32> = v.get(key).and_then(|a| a.as_array()).map(|a| a.iter().map(num).collect()).unwrap_or_default();
            if vals.len() == n { vals } else { def.to_vec() }
        };
        let t = arr("translation", 3, &[0.0, 0.0, 0.0]);
        let q = arr("rotation", 4, &[0.0, 0.0, 0.0, 1.0]);
        let s = arr("scale", 3, &[1.0, 1.0, 1.0]);
        let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
        let rot = [
            1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w), 0.0,
            2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w), 0.0,
            2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y), 0.0,
            0.0, 0.0, 0.0, 1.0,
        ];
        let mut m = rot;
        for c in 0..3 {
            for r in 0..3 {
                m[c * 4 + r] *= s[c];
            }
        }
        m[12] = t[0];
        m[13] = t[1];
        m[14] = t[2];
        m
    };
    let ident = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let mut stack: Vec<(draco_gltf::NodeIndex, [f32; 16], u32)> = Vec::new();
    let roots: Vec<draco_gltf::NodeIndex> = match doc.default_scene().and_then(|s| doc.scene(s)) {
        Some(s) => s.nodes().collect(),
        None => (0..doc.nodes().len()).map(draco_gltf::NodeIndex).collect(),
    };
    for r in roots {
        stack.push((r, ident, 0));
    }
    let mut meshes_done = 0usize;
    while let Some((ni, parent, depth)) = stack.pop() {
        if depth > 32 {
            continue;
        }
        let Some(node) = doc.node(ni) else { continue };
        let world = mul(&parent, &local(node));
        if let Some(mi) = node.mesh() {
            let count = doc.mesh(mi).map_or(0, |m| m.primitive_count());
            for p in 0..count {
                let Ok(g) = scene.read_primitive(PrimitiveIndex::new(MeshIndex(mi.0), p)) else { continue };
                let Some(pa) = g.attributes().iter().find(|a| a.semantic() == "POSITION") else { continue };
                if pa.components() != 3 {
                    continue;
                }
                let base = out.pos.len() as u32;
                for i in 0..pa.count() {
                    let v = [read_f(pa, i, 0), read_f(pa, i, 1), read_f(pa, i, 2)];
                    out.pos.push([
                        world[0] * v[0] + world[4] * v[1] + world[8] * v[2] + world[12],
                        world[1] * v[0] + world[5] * v[1] + world[9] * v[2] + world[13],
                        world[2] * v[0] + world[6] * v[1] + world[10] * v[2] + world[14],
                    ]);
                }
                let idx: Vec<u32> = match g.indices() {
                    Some(ix) => {
                        let b = ix.bytes();
                        match ix.component_type() {
                            ComponentType::U8 => b.iter().map(|&x| x as u32).collect(),
                            ComponentType::U16 => b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as u32).collect(),
                            _ => b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
                        }
                    }
                    None => (0..pa.count() as u32).collect(),
                };
                for t in idx.chunks_exact(3) {
                    out.tri.push([base + t[0], base + t[1], base + t[2]]);
                }
                meshes_done += 1;
            }
        }
        for c in node.children() {
            stack.push((c, world, depth + 1));
        }
    }
    if meshes_done == 0 || out.tri.is_empty() {
        bail!("the model has no triangles");
    }
    Ok(out)
}

// ---------------------------------------------------------------- FleetYards (opt-in)

const FY: &str = "https://api.fleetyards.net/v1";
const INDEX_DAYS: u64 = 7;

pub struct FleetYards {
    dir: PathBuf,
    agent: ureq::Agent,
}

impl FleetYards {
    pub fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("versemfd-bridge/", env!("CARGO_PKG_VERSION")))
            .build();
        Ok(Self { dir, agent })
    }

    /// Where the cache lives by default: %LOCALAPPDATA%\VerseMFD\models.
    pub fn default_dir() -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir())
            .join("VerseMFD")
            .join("models")
    }

    fn get(&self, url: &str) -> Result<ureq::Response> {
        match self.agent.get(url).call() {
            Ok(r) => Ok(r),
            Err(ureq::Error::Status(429, _)) => bail!("FleetYards asked us to wait (rate limit)"),
            Err(e) => Err(anyhow!("{url}: {e}")),
        }
    }

    fn fresh(path: &std::path::Path, days: u64) -> bool {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < Duration::from_secs(days * 86400))
    }

    /// Class name ("AEGS_Gladius") to FleetYards slug, from its model list (cached a week).
    fn slug_for(&self, class: &str) -> Result<Option<String>> {
        let key = class_key(class);
        let idx_path = self.dir.join("index.json");
        if !Self::fresh(&idx_path, INDEX_DAYS) {
            let mut map = serde_json::Map::new();
            for page in 1..=5 {
                let body: serde_json::Value = self.get(&format!("{FY}/models?perPage=240&page={page}"))?.into_json()?;
                let items = body.get("items").and_then(|v| v.as_array()).cloned().or_else(|| body.as_array().cloned()).unwrap_or_default();
                for m in &items {
                    if let (Some(id), Some(slug)) = (m.get("scIdentifier").and_then(|v| v.as_str()), m.get("slug").and_then(|v| v.as_str())) {
                        map.entry(id.to_lowercase()).or_insert(serde_json::Value::String(slug.to_owned()));
                    }
                }
                if items.len() < 240 {
                    break;
                }
            }
            std::fs::write(&idx_path, serde_json::to_vec(&map)?)?;
        }
        let map: serde_json::Value = serde_json::from_slice(&std::fs::read(&idx_path)?)?;
        Ok(map.get(&key).and_then(|v| v.as_str()).map(str::to_owned))
    }

    /// The outline of a ship class, or None when FleetYards has no model of it.
    pub fn outline(&self, class: &str) -> Result<Option<Outline>> {
        let key = class_key(class);
        if key.is_empty() {
            return Ok(None);
        }
        let Some(slug) = self.slug_for(class)? else { return Ok(None) };
        let glb_path = self.dir.join(format!("{}.glb", sanitize(&slug)));
        if !glb_path.exists() {
            let model: serde_json::Value = self.get(&format!("{FY}/models/{slug}/"))?.into_json()?;
            let media = model.get("media").cloned().unwrap_or_default();
            let url = ["holoLite", "holo"]
                .iter()
                .find_map(|k| media.get(*k).and_then(|m| m.get("url")).and_then(|u| u.as_str()).map(str::to_owned));
            let Some(url) = url else { return Ok(None) };
            let mut buf = Vec::new();
            std::io::Read::take(self.get(&url)?.into_reader(), 64 << 20).read_to_end_compat(&mut buf)?;
            std::fs::write(&glb_path, &buf)?;
        }
        let bytes = std::fs::read(&glb_path)?;
        let mesh = mesh_from_glb(&bytes)?;
        Ok(Some(outline_from_mesh(&mesh, rev_for(&key))))
    }
}

trait ReadAll {
    fn read_to_end_compat(&mut self, buf: &mut Vec<u8>) -> std::io::Result<usize>;
}
impl<R: std::io::Read> ReadAll for R {
    fn read_to_end_compat(&mut self, buf: &mut Vec<u8>) -> std::io::Result<usize> {
        std::io::Read::read_to_end(self, buf)
    }
}

/// The game's class name as FleetYards' scIdentifier: lower case, without an instance number.
pub fn class_key(class: &str) -> String {
    let c = class.trim();
    let c = match c.rfind('_') {
        Some(i) if c[i + 1..].len() >= 6 && c[i + 1..].bytes().all(|b| b.is_ascii_digit()) => &c[..i],
        _ => c,
    };
    c.to_lowercase()
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

// ---------------------------------------------------------------- wire

/// The SHAPE messages for an outline: `rev:i32 ‖ chunk:u8 ‖ chunks:u8 ‖ count:u8 ‖ segs`.
pub fn shape_payloads(o: &Outline) -> Vec<Vec<u8>> {
    let chunks: Vec<&[[i8; 4]]> = if o.segs.is_empty() { vec![&[][..]] } else { o.segs.chunks(SEGS_PER_CHUNK).collect() };
    let n = chunks.len() as u8;
    chunks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut p = Vec::with_capacity(8 + c.len() * 4);
            p.push(crate::wire::msg::SHAPE);
            p.extend_from_slice(&o.rev.to_le_bytes());
            p.push(i as u8);
            p.push(n);
            p.push(c.len() as u8);
            for s in *c {
                p.extend(s.iter().map(|&v| v as u8));
            }
            p
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_ship_has_an_outline() {
        let o = generic_outline();
        assert!(o.segs.len() > 80, "only {} segments", o.segs.len());
        assert!(o.segs.len() <= BUDGET);
        let (mut x0, mut x1) = (127, -127);
        for s in &o.segs {
            x0 = x0.min(s[0].min(s[2]));
            x1 = x1.max(s[0].max(s[2]));
        }
        assert!(x0 < -100 && x1 > 100, "fits the box: {x0}..{x1}");
    }

    #[test]
    fn a_cube_has_twelve_edges() {
        let p = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]];
        let f = [[0, 1, 2, 3], [7, 6, 5, 4], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]];
        let mut tri = Vec::new();
        for q in f {
            tri.push([q[0], q[1], q[2]]);
            tri.push([q[0], q[2], q[3]]);
        }
        let m = Mesh { pos: p.to_vec(), tri };
        assert_eq!(crease_edges(&m).len(), 12);
    }

    #[test]
    fn glb_plain_and_draco_agree() {
        for f in ["box.glb", "box_draco.glb"] {
            let bytes = std::fs::read(format!("{}/tests/data/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            let m = mesh_from_glb(&bytes).unwrap_or_else(|e| panic!("{f}: {e}"));
            assert_eq!(m.tri.len(), 12, "{f}");
            // Node transforms: scale 2 about the root, then up 1 inside it: y spans 1..3.
            let (y0, y1) = m.pos.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
            assert!((y0 - 1.0).abs() < 0.01 && (y1 - 3.0).abs() < 0.01, "{f}: y {y0}..{y1}");
            assert_eq!(crease_edges(&m).len(), 12, "{f}");
        }
    }

    #[test]
    fn class_keys() {
        assert_eq!(class_key("AEGS_Gladius_944712252115"), "aegs_gladius");
        assert_eq!(class_key("ORIG_m80"), "orig_m80");
    }

    #[test]
    fn shape_chunks() {
        let o = generic_outline();
        let p = shape_payloads(&o);
        assert_eq!(p.len(), o.segs.len().div_ceil(SEGS_PER_CHUNK));
        assert!(p.iter().all(|m| m.len() <= 8 + SEGS_PER_CHUNK * 4));
    }
}
