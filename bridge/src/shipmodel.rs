//! Ship outlines for the panels' hologram: a wireframe of the ship, drawn as the cockpit's own
//! SELF STATUS and SHIELDS screens draw it.
//!
//! A triangle mesh becomes an outline in three steps: its crease edges (where two faces meet at
//! more than 38 degrees, plus open borders), fitted into a cube and quantised to signed bytes, and
//! a budget of the longest segments. The outline stays 3D: the panel turns, tilts and zooms it.
//!
//! Meshes come from two places:
//! - a generic ship built here, ours, used by the demo and whenever no model is to be had;
//! - with `--ship-models`, FleetYards.net's public 3D models (the community ship database). The
//!   bridge asks FleetYards only after that opt-in, keeps the files in a cache folder on this PC
//!   and sends only the outline to the panels. Nothing is re-hosted.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};

/// The crease angle, as Starglance uses for the same models.
const CREASE_DEG: f32 = 38.0;
/// Segments sent to a panel. 4 bytes each, 120 to a message.
pub const BUDGET: usize = 720;
pub const SEGS_PER_CHUNK: usize = 80;

#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// Changes whenever the outline does; the panel compares it with the `shape_rev` field.
    pub rev: i32,
    /// x1, y1, z1, x2, y2, z2 in -127..=127: glTF's axes, Y up, nose towards -Z.
    pub segs: Vec<[i8; 6]>,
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

/// An outline from crease edges: centred, scaled uniformly into -127..127, the shortest segments
/// dropped to the budget.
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
    let q = |p: [f32; 3], k: usize| ((p[k] - centre[k]) / size * 254.0).round().clamp(-127.0, 127.0) as i8;
    let mut list: Vec<([f32; 3], [f32; 3], f32)> = edges
        .iter()
        .map(|(a, b)| (*a, *b, ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()))
        .collect();
    list.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut seen = std::collections::HashSet::new();
    let mut segs = Vec::with_capacity(BUDGET);
    for (a, b, _) in list {
        let s = [q(a, 0), q(a, 1), q(a, 2), q(b, 0), q(b, 1), q(b, 2)];
        if s[..3] == s[3..] {
            continue;
        }
        let key = if s[..3] <= s[3..] { s } else { [s[3], s[4], s[5], s[0], s[1], s[2]] };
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

/// Triangles sent for the solid hologram. 9 bytes each, 50 to a message.
pub const FACE_BUDGET: usize = 360;
pub const FACES_PER_CHUNK: usize = 50;

/// A coarse solid version of the ship for the shaded hologram, in the outline's coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Faces {
    pub rev: i32,
    pub tris: Vec<[i8; 9]>,
}

/// Simplifies a mesh by vertex clustering: vertices snap to a grid and merge, collapsed triangles
/// drop out, and the grid coarsens until the result fits the budget. Crude, but it keeps the
/// silhouette and never makes holes bigger than a grid cell.
pub fn faces_from_mesh(m: &Mesh, rev: i32) -> Faces {
    if m.pos.is_empty() || m.tri.is_empty() {
        return Faces { rev, tris: Vec::new() };
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &m.pos {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max).max(1e-6);
    let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let norm: Vec<[f32; 3]> = m.pos.iter().map(|p| [0, 1, 2].map(|k| (p[k] - centre[k]) / size * 254.0)).collect();
    let mut best: Vec<[i8; 9]> = Vec::new();
    for cells in [40usize, 32, 26, 22, 18, 15, 13, 11, 9, 8, 7, 6, 5] {
        let cell = 254.0 / cells as f32;
        let mut clusters: std::collections::HashMap<[i32; 3], (usize, [f32; 3], u32)> = Default::default();
        let mut of_vertex = Vec::with_capacity(norm.len());
        for p in &norm {
            let key = [0, 1, 2].map(|k| (p[k] / cell).floor() as i32);
            let n = clusters.len();
            let e = clusters.entry(key).or_insert((n, [0.0; 3], 0));
            for k in 0..3 {
                e.1[k] += p[k];
            }
            e.2 += 1;
            of_vertex.push(e.0);
        }
        let mut centres = vec![[0i8; 3]; clusters.len()];
        for (_, (i, sum, n)) in clusters.iter() {
            centres[*i] = [0, 1, 2].map(|k| (sum[k] / *n as f32).round().clamp(-127.0, 127.0) as i8);
        }
        let mut seen = std::collections::HashSet::new();
        let mut tris: Vec<([i8; 9], f32)> = Vec::new();
        for t in &m.tri {
            let c = [of_vertex[t[0] as usize], of_vertex[t[1] as usize], of_vertex[t[2] as usize]];
            if c[0] == c[1] || c[1] == c[2] || c[0] == c[2] {
                continue;
            }
            let mut key = c;
            key.sort_unstable();
            if !seen.insert(key) {
                continue;
            }
            let (a, b, d) = (centres[c[0]], centres[c[1]], centres[c[2]]);
            let f = |v: [i8; 3]| [v[0] as f32, v[1] as f32, v[2] as f32];
            let area = norm3(cross(sub(f(b), f(a)), sub(f(d), f(a))));
            if area < 0.5 {
                continue;
            }
            tris.push(([a[0], a[1], a[2], b[0], b[1], b[2], d[0], d[1], d[2]], area));
        }
        if tris.len() <= FACE_BUDGET {
            best = tris.into_iter().map(|t| t.0).collect();
            break;
        }
        if cells == 5 {
            tris.sort_by(|a, b| b.1.total_cmp(&a.1));
            best = tris.into_iter().take(FACE_BUDGET).map(|t| t.0).collect();
        }
    }
    Faces { rev, tris: best }
}

fn norm3(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Everything the panels get about one ship model.
#[derive(Clone, Debug)]
pub struct ShipModel {
    pub outline: Arc<Outline>,
    pub faces: Arc<Faces>,
    /// Cargo capacity in SCU, when the model data has it.
    pub cargo_scu: Option<i32>,
    /// The hologram's points (see holo.rs), for panels with room for them.
    pub points: Option<Arc<crate::planet::PlanetTex>>,
    /// For ships built from the game's own files: the moving part of each segment and face.
    pub rig: Option<Arc<RigParts>>,
}

/// Which moving part each outline segment and face belongs to (0: the ship itself), and the rig
/// that says where the parts are.
#[derive(Clone, Debug)]
pub struct RigParts {
    pub rev: i32,
    pub seg_part: Vec<u8>,
    pub face_part: Vec<u8>,
    pub rig: Arc<crate::rig::Rig>,
}

pub fn generic_model() -> ShipModel {
    let m = generic_ship();
    let rev = rev_for("generic");
    ShipModel { outline: Arc::new(outline_from_mesh(&m, rev)), faces: Arc::new(faces_from_mesh(&m, rev)), cargo_scu: None, points: Some(Arc::new(crate::holo::points(&m, rev, 6000, 3000))), rig: None }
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

#[cfg(test)]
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
            .user_agent(concat!("starscreen-bridge/", env!("CARGO_PKG_VERSION")))
            .build();
        Ok(Self { dir, agent })
    }

    /// Where the cache lives by default: StarScreen's data folder, under `models`.
    pub fn default_dir() -> PathBuf {
        crate::paths::data_dir()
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

    /// Downloads FleetYards' model list (every ship, cached a week). Network.
    fn refresh_index(&self) -> Result<()> {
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
        Ok(())
    }

    fn index(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(self.dir.join("index.json")).ok()?).ok()?;
        v.as_object().cloned()
    }

    /// Downloads ships' models into the cache: "all", or names separated by commas ("Cutlass Black,
    /// Gladius"), matched against FleetYards' ship ids. Run by the player, separately from flying,
    /// so which ship they fly never leaves their PC. Returns how many models are cached.
    pub fn fetch(&self, which: &str) -> Result<usize> {
        self.fetch_with(which, |i, n, line| println!("[{i}/{n}] {line}"))
    }

    /// As `fetch`, telling `progress` (done, total, what) after each ship.
    pub fn fetch_with(&self, which: &str, progress: impl Fn(usize, usize, &str)) -> Result<usize> {
        self.refresh_index()?;
        let index = self.index().unwrap_or_default();
        let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let wanted: Vec<String> = which.split(',').map(norm).filter(|w| !w.is_empty()).collect();
        let all = wanted.iter().any(|w| w == "all");
        let mut slugs: Vec<String> = index
            .iter()
            .filter(|(id, slug)| all || wanted.iter().any(|w| norm(id).contains(w) || slug.as_str().is_some_and(|s| norm(s).contains(w))))
            .filter_map(|(_, slug)| slug.as_str().map(str::to_owned))
            .collect();
        slugs.sort();
        slugs.dedup();
        if slugs.is_empty() {
            bail!("no FleetYards ship matches \"{which}\"");
        }
        let mut ok = 0;
        for (i, slug) in slugs.iter().enumerate() {
            match self.download(slug) {
                Ok(true) => {
                    ok += 1;
                    progress(i + 1, slugs.len(), slug);
                }
                Ok(false) => progress(i + 1, slugs.len(), &format!("{slug}: no hologram model")),
                Err(e) => progress(i + 1, slugs.len(), &format!("{slug}: {e:#}")),
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Ok(ok)
    }

    /// Downloads one model (its data and hologram) unless it's cached. Network.
    fn download(&self, slug: &str) -> Result<bool> {
        let glb_path = self.dir.join(format!("{}.glb", sanitize(slug)));
        let json_path = self.dir.join(format!("{}.json", sanitize(slug)));
        let model: serde_json::Value = if Self::fresh(&json_path, 30) {
            serde_json::from_slice(&std::fs::read(&json_path)?)?
        } else {
            let v: serde_json::Value = self.get(&format!("{FY}/models/{slug}/"))?.into_json()?;
            std::fs::write(&json_path, serde_json::to_vec(&v)?)?;
            v
        };
        if glb_path.exists() {
            return Ok(true);
        }
        let media = model.get("media").cloned().unwrap_or_default();
        let url = ["holoLite", "holo"]
            .iter()
            .find_map(|k| media.get(*k).and_then(|m| m.get("url")).and_then(|u| u.as_str()).map(str::to_owned));
        let Some(url) = url else { return Ok(false) };
        let mut buf = Vec::new();
        std::io::Read::take(self.get(&url)?.into_reader(), 64 << 20).read_to_end_compat(&mut buf)?;
        std::fs::write(&glb_path, &buf)?;
        Ok(true)
    }

    /// The model of a ship class from the cache, or None when it hasn't been downloaded (see
    /// `fetch`). Never touches the network.
    pub fn model(&self, class: &str) -> Result<Option<ShipModel>> {
        let key = class_key(class);
        if key.is_empty() {
            return Ok(None);
        }
        let Some(slug) = self.index().and_then(|m| m.get(&key).and_then(|v| v.as_str()).map(str::to_owned)) else { return Ok(None) };
        let glb_path = self.dir.join(format!("{}.glb", sanitize(&slug)));
        let json_path = self.dir.join(format!("{}.json", sanitize(&slug)));
        if !glb_path.exists() {
            return Ok(None);
        }
        let model: serde_json::Value = std::fs::read(&json_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let cargo_scu = model.get("cargo").and_then(|c| c.as_f64()).map(|c| c.round() as i32);
        let bytes = std::fs::read(&glb_path)?;
        let mesh = mesh_from_glb(&bytes)?;
        let rev = rev_for(&key);
        // The hologram's points when they're already worked out; else `holo_points` makes them.
        let points = crate::holo::load(&glb_path, rev).map(Arc::new);
        Ok(Some(ShipModel { outline: Arc::new(outline_from_mesh(&mesh, rev)), faces: Arc::new(faces_from_mesh(&mesh, rev)), cargo_scu, points, rig: None }))
    }
}

impl FleetYards {
    /// Works out a ship's hologram points (seconds for a big ship) and keeps them by its model.
    pub fn holo_points(&self, class: &str) -> Result<Option<crate::planet::PlanetTex>> {
        let key = class_key(class);
        let Some(slug) = self.index().and_then(|m| m.get(&key).and_then(|v| v.as_str()).map(str::to_owned)) else { return Ok(None) };
        let glb_path = self.dir.join(format!("{}.glb", sanitize(&slug)));
        if !glb_path.exists() {
            return Ok(None);
        }
        let mesh = mesh_from_glb(&std::fs::read(&glb_path)?)?;
        Ok(Some(crate::holo::cached(&glb_path, &mesh, rev_for(&key))))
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

/// The SHAPE messages for an outline: `rev:i32 ‖ chunk:u8 ‖ chunks:u8 ‖ count:u8 ‖ segs[count][6]`.
pub fn shape_payloads(o: &Outline) -> Vec<Vec<u8>> {
    let chunks: Vec<&[[i8; 6]]> = if o.segs.is_empty() { vec![&[][..]] } else { o.segs.chunks(SEGS_PER_CHUNK).collect() };
    let n = chunks.len() as u8;
    chunks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut p = Vec::with_capacity(8 + c.len() * 6);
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

/// MODEL messages: `kind:u8 ‖ rev:i32 ‖ chunk:u8 ‖ chunks:u8 ‖ count:u8 ‖ items[count][stride]`.
/// Kind 1: solid faces (9 bytes each); kind 2: the target's outline (6 bytes each).
pub fn model_payloads(kind: u8, rev: i32, items: &[&[i8]], per_chunk: usize) -> Vec<Vec<u8>> {
    let chunks: Vec<&[&[i8]]> = if items.is_empty() { vec![&[][..]] } else { items.chunks(per_chunk).collect() };
    let n = chunks.len() as u8;
    chunks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut p = vec![crate::wire::msg::MODEL, kind];
            p.extend_from_slice(&rev.to_le_bytes());
            p.push(i as u8);
            p.push(n);
            p.push(c.len() as u8);
            for item in *c {
                p.extend(item.iter().map(|&v| v as u8));
            }
            p
        })
        .collect()
}

pub fn faces_payloads(f: &Faces) -> Vec<Vec<u8>> {
    let items: Vec<&[i8]> = f.tris.iter().map(|t| &t[..]).collect();
    model_payloads(1, f.rev, &items, FACES_PER_CHUNK)
}

pub fn target_payloads(o: &Outline) -> Vec<Vec<u8>> {
    let items: Vec<&[i8]> = o.segs.iter().map(|t| &t[..]).collect();
    model_payloads(2, o.rev, &items, SEGS_PER_CHUNK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_ship_has_an_outline() {
        let o = generic_outline();
        assert!(o.segs.len() > 80, "only {} segments", o.segs.len());
        assert!(o.segs.len() <= BUDGET);
        // The longest axis (the fuselage, along Z) fills the cube.
        let (mut z0, mut z1) = (127, -127);
        for s in &o.segs {
            z0 = z0.min(s[2].min(s[5]));
            z1 = z1.max(s[2].max(s[5]));
        }
        assert!(z0 < -120 && z1 > 120, "fits the cube: {z0}..{z1}");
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
    fn generic_faces_fit_the_budget_and_the_frame() {
        let f = faces_from_mesh(&generic_ship(), 7);
        assert!(f.tris.len() > 40 && f.tris.len() <= FACE_BUDGET, "{} faces", f.tris.len());
        for p in faces_payloads(&f) {
            assert!(p.len() + 4 <= crate::wire::MAX_FRAME);
        }
    }

    #[test]
    fn a_dense_mesh_is_simplified_to_the_budget() {
        // A finely tessellated sphere: thousands of triangles.
        let mut m = Mesh { pos: Vec::new(), tri: Vec::new() };
        let (nu, nv) = (90u32, 60u32);
        for j in 0..=nv {
            for i in 0..nu {
                let (th, ph) = (i as f32 / nu as f32 * 6.2832, j as f32 / nv as f32 * 3.1416);
                m.pos.push([ph.sin() * th.cos(), ph.cos(), ph.sin() * th.sin()]);
            }
        }
        for j in 0..nv {
            for i in 0..nu {
                let (a, b) = (j * nu + i, j * nu + (i + 1) % nu);
                m.tri.push([a, b, a + nu]);
                m.tri.push([b, b + nu, a + nu]);
            }
        }
        let f = faces_from_mesh(&m, 1);
        assert!(f.tris.len() > 100 && f.tris.len() <= FACE_BUDGET, "{} faces", f.tris.len());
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
        assert!(p.iter().all(|m| m.len() <= 8 + SEGS_PER_CHUNK * 6));
        assert!(p.iter().all(|m| m.len() + 2 <= 512), "fits a frame");
    }
}

#[cfg(test)]
mod dump {
    /// Writes a GLB's mesh as JSON for offline experiments: STARSCREEN_GLB=in.glb STARSCREEN_MESH_OUT=out.json
    #[test]
    #[ignore]
    fn dump_mesh() {
        let (Ok(i), Ok(o)) = (std::env::var("STARSCREEN_GLB"), std::env::var("STARSCREEN_MESH_OUT")) else { return };
        let m = super::mesh_from_glb(&std::fs::read(i).unwrap()).unwrap();
        let f = super::faces_from_mesh(&m, 1);
        let ol = super::outline_from_mesh(&m, 1);
        let j = serde_json::json!({"pos": m.pos, "tri": m.tri, "faces": f.tris.iter().map(|t| t.to_vec()).collect::<Vec<_>>(), "segs": ol.segs.iter().map(|s| s.to_vec()).collect::<Vec<_>>()});
        std::fs::write(o, j.to_string()).unwrap();
    }
}
