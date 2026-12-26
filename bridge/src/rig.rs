//! Ships that change shape, from the game's own files: the model, which parts move, and how they
//! move when the landing gear, VTOL or transformation (wings, nacelles, spindles...) changes.
//!
//! Built once per ship and game build on the player's PC from Data.p4k (see scfiles.rs), kept in
//! StarScreen's folder (gamemodels/), never sent anywhere. The panels get the ship as they always
//! do (outline, faces, points), each piece tagged with the part it belongs to, plus a few bytes
//! per moving part while it moves: a rotation and an offset. The panel moves the pieces; the
//! bridge says where the parts are, following the game's own animations.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::gamedata::VehicleFiles;
use crate::p4k::Entry;
use crate::scfiles::{self as sc, Q, V3};

pub const VERSION: u32 = 10;
/// Samples kept per animation track, across its length.
const SAMPLES: usize = 33;
/// The most moving parts a panel is told about (part 0 is the ship itself).
pub const MAX_PARTS: usize = 60;
/// The states that move parts, in the order of `Rig::states`.
pub const GEAR: usize = 0;
pub const VTOL: usize = 1;
pub const TRANSFORM: usize = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RNode {
    pub parent: i32,
    pub q: Q,
    pub p: V3,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct STrack {
    pub node: u32,
    /// SAMPLES rotations / positions across the state's move (empty: not animated).
    pub rot: Vec<Q>,
    pub pos: Vec<V3>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StateAnim {
    /// How long the move takes.
    pub secs: f32,
    pub tracks: Vec<STrack>,
    /// What moves it: "group/animation", " reversed" when played backwards (for --check-rig).
    #[serde(default)]
    pub from: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rig {
    pub version: u32,
    pub key: String,
    pub nodes: Vec<RNode>,
    pub states: Vec<StateAnim>,
    /// The node each moving part follows (part id = index + 1).
    pub parts: Vec<u32>,
    /// The panel's frame: model space (x right, y up, nose towards −z) centre and longest side.
    pub centre: V3,
    pub size: f32,
    pub segs: Vec<[i8; 6]>,
    pub seg_part: Vec<u8>,
    pub faces: Vec<[i8; 9]>,
    pub face_part: Vec<u8>,
    /// The hologram's points, 6 rows (see holo.rs; the sixth is the part).
    pub points: Vec<u16>,
    pub npoints: usize,
    /// Its lines, after the points (see hololines.rs).
    pub lines: Vec<u16>,
    /// Triangles, for the record and tests.
    pub tris: usize,
    /// Each part's triangles in the game's model, before anything is left out (for checks).
    #[serde(default)]
    pub part_tris: Vec<u32>,
    /// And how many of them are left once only what's seen from outside is kept.
    #[serde(default)]
    pub part_vis: Vec<u32>,
    /// Animation groups in the ship's list that move nothing here (none of gear, VTOL or
    /// transform): where a ship's change of shape could be missed. For --check-rig.
    #[serde(default)]
    pub unused_groups: Vec<String>,
    /// The ship's hardpoints by name (lowercase), in the panel's units: where each slot is.
    #[serde(default)]
    pub ports: Vec<(String, V3)>,
}

/// Game space (x right, y forward, z up) to the panel's (x right, y up, nose towards −z).
fn to_panel(v: V3) -> V3 {
    [v[0], v[2], -v[1]]
}
fn q_to_panel(q: Q) -> Q {
    [q[0], q[2], -q[1], q[3]]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

type Xf = (Q, V3);
fn compose(a: Xf, b: Xf) -> Xf {
    (sc::qnorm(sc::qmul(a.0, b.0)), add(a.1, sc::qrot(a.0, b.1)))
}
fn apply(x: Xf, v: V3) -> V3 {
    add(sc::qrot(x.0, v), x.1)
}
fn inverse(x: Xf) -> Xf {
    let qi = sc::qinv(x.0);
    (qi, sc::qrot(qi, [-x.1[0], -x.1[1], -x.1[2]]))
}

fn worlds(nodes: &[RNode], over: &HashMap<u32, (Option<Q>, Option<V3>)>) -> Vec<Xf> {
    let mut w: Vec<Option<Xf>> = vec![None; nodes.len()];
    fn get(i: usize, nodes: &[RNode], over: &HashMap<u32, (Option<Q>, Option<V3>)>, w: &mut Vec<Option<Xf>>, depth: u32) -> Xf {
        if let Some(x) = w[i] {
            return x;
        }
        let n = &nodes[i];
        let (oq, op) = over.get(&(i as u32)).copied().unwrap_or((None, None));
        let local = (oq.unwrap_or(n.q), op.unwrap_or(n.p));
        let x = if n.parent < 0 || n.parent as usize >= nodes.len() || n.parent as usize == i || depth > 200 {
            local
        } else {
            compose(get(n.parent as usize, nodes, over, w, depth + 1), local)
        };
        w[i] = Some(x);
        x
    }
    (0..nodes.len()).map(|i| get(i, nodes, over, &mut w, 0)).collect()
}

impl Rig {
    fn overrides(&self, prog: [f32; 3]) -> HashMap<u32, (Option<Q>, Option<V3>)> {
        let mut over: HashMap<u32, (Option<Q>, Option<V3>)> = HashMap::new();
        for (s, st) in self.states.iter().enumerate() {
            let f = prog.get(s).copied().unwrap_or(0.0).clamp(0.0, 1.0) * (SAMPLES - 1) as f32;
            let (i0, t) = ((f.floor() as usize).min(SAMPLES - 2), f - f.floor());
            for tr in &st.tracks {
                let e = over.entry(tr.node).or_insert((None, None));
                if tr.rot.len() == SAMPLES {
                    let (a, b) = (tr.rot[i0], tr.rot[(i0 + 1).min(SAMPLES - 1)]);
                    e.0 = Some(sc::slerp(a, b, if f >= (SAMPLES - 1) as f32 { 1.0 } else { t }));
                }
                if tr.pos.len() == SAMPLES {
                    let (a, b) = (tr.pos[i0], tr.pos[(i0 + 1).min(SAMPLES - 1)]);
                    let t = if f >= (SAMPLES - 1) as f32 { 1.0 } else { t };
                    e.1 = Some([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t));
                }
            }
        }
        over
    }

    /// Each moving part's rotation and offset in the panel's units, for these progress values
    /// (0 retracted/stowed, 1 deployed): `[qx, qy, qz, qw] × 32767` and `[tx, ty, tz] × 64`.
    pub fn transforms(&self, prog: [f32; 3]) -> Vec<[i16; 7]> {
        let wb = worlds(&self.nodes, &HashMap::new());
        let wa = worlds(&self.nodes, &self.overrides(prog));
        let k = 254.0 / self.size.max(1e-6);
        self.parts
            .iter()
            .map(|&m| {
                let d = compose(wa[m as usize], inverse(wb[m as usize]));
                let q = q_to_panel(d.0);
                let t = to_panel(d.1);
                // u' = R u + k (R c + T − c)
                let rc = sc::qrot(q, self.centre);
                let tu = [0, 1, 2].map(|i| k * (rc[i] + t[i] - self.centre[i]));
                [
                    (q[0] * 32767.0).round() as i16,
                    (q[1] * 32767.0).round() as i16,
                    (q[2] * 32767.0).round() as i16,
                    (q[3] * 32767.0).round() as i16,
                    (tu[0] * 64.0).round().clamp(-32767.0, 32767.0) as i16,
                    (tu[1] * 64.0).round().clamp(-32767.0, 32767.0) as i16,
                    (tu[2] * 64.0).round().clamp(-32767.0, 32767.0) as i16,
                ]
            })
            .collect()
    }

}

// ---------------------------------------------------------------- building

/// Files from Data.p4k, by lowercase path.
pub struct Files {
    pub p4k: PathBuf,
    pub index: HashMap<String, Entry>,
}

impl Files {
    pub fn open(p4k: &Path) -> Result<Files> {
        let index = crate::p4k::index(p4k, |n| n.starts_with("data/objects/") || n.starts_with("data/animations/"))?;
        Ok(Files { p4k: p4k.to_path_buf(), index })
    }
    pub(crate) fn get(&self, path: &str) -> Option<Vec<u8>> {
        let mut k = path.replace('\\', "/").to_lowercase();
        if !k.starts_with("data/") {
            k = format!("data/{k}");
        }
        let e = self.index.get(&k)?;
        crate::p4k::read(&self.p4k, e).ok()
    }
}

/// One model with its animations: the ship, or a landing gear part.
struct Piece {
    nodes: Vec<sc::Node>,
    mesh: sc::IvoMesh,
    anims: HashMap<String, sc::Anim>,
    alias: HashMap<String, String>,
    adb: Option<sc::XNode>,
}

fn stem(path: &str) -> String {
    path.rsplit_once('.').map_or(path, |x| x.0).to_owned()
}

fn load_piece(f: &Files, cga_path: &str, adb_path: &str, prefer_lod: &[&str]) -> Result<Piece> {
    let cga = f.get(cga_path).ok_or_else(|| anyhow!("{cga_path} isn't in Data.p4k"))?;
    let nodes = sc::nodes(&cga)?;
    let st = stem(cga_path);
    let mut mesh = None;
    for l in prefer_lod {
        if let Some(b) = f.get(&format!("{st}{l}.cgam")) {
            if let Ok(m) = sc::mesh(&b) {
                if !m.tri.is_empty() {
                    mesh = Some(m);
                    break;
                }
            }
        }
    }
    let mesh = match mesh {
        Some(m) => m,
        None => sc::mesh(&cga).context("no mesh for the model")?,
    };
    let (mut anims, mut alias) = (HashMap::new(), HashMap::new());
    // name -> the .caf's full path, for animations kept as loose files.
    let mut loose: HashMap<String, String> = HashMap::new();
    let mut folder = String::new();
    if let Some(cp) = f.get(&format!("{st}.chrparams")).and_then(|b| sc::cryxml(&b).ok()) {
        let mut all = Vec::new();
        cp.walk(&mut all);
        for n in all.iter().filter(|n| n.tag == "Animation") {
            let (Some(name), Some(path)) = (n.attr("name"), n.attr("path")) else { continue };
            if name == "$TracksDatabase" {
                if let Some(b) = f.get(path) {
                    for a in sc::dba(&b).unwrap_or_default() {
                        anims.insert(a.name.clone(), a);
                    }
                }
            } else if name == "#filepath" {
                folder = path.trim_end_matches('/').to_owned();
            } else if !name.starts_with('#') && !name.starts_with('$') && !name.contains('*') && path.to_lowercase().ends_with(".caf") {
                let s = stem(path.rsplit('/').next().unwrap_or(path)).to_lowercase();
                alias.insert(name.to_lowercase(), s.clone());
                let full = if folder.is_empty() { path.to_owned() } else { format!("{folder}/{path}") };
                loose.insert(s, full);
            }
        }
    }
    // A wildcard entry ("*") takes every animation in the folder: the ones that change a ship's shape
    // without being in its animation list (the Hull B's cargo_deploy) are looked for there by name.
    if !folder.is_empty() {
        for k in SHAPE_ANIMS {
            if alias.contains_key(*k) || anims.contains_key(*k) {
                continue;
            }
            let path = format!("{folder}/{k}.caf");
            if f.get(&path).is_some() {
                alias.insert((*k).to_owned(), (*k).to_owned());
                loose.insert((*k).to_owned(), path);
            }
        }
    }
    let adb = if adb_path.is_empty() { None } else { f.get(&format!("Animations/Mannequin/ADB/{adb_path}")).and_then(|b| sc::cryxml(&b).ok()) };
    // Loose animation files: only the ones a state could use.
    let mut wanted: Vec<String> = adb.as_ref().map(fragments).unwrap_or_default().into_iter().map(|x| x.1).collect();
    wanted.extend(alias.keys().filter(|n| n.contains("deploy") || n.contains("extend") || n.contains("retract")).cloned());
    for w in wanted {
        let caf_name = alias.get(&w).cloned().unwrap_or_else(|| w.clone());
        if anims.contains_key(&caf_name) {
            continue;
        }
        if let Some(path) = loose.get(&caf_name) {
            if let Some(a) = f.get(path).and_then(|b| sc::caf(&b, &caf_name).ok()) {
                anims.insert(caf_name, a);
            }
        }
    }
    Ok(Piece { nodes, mesh, anims, alias, adb })
}

/// The grid the outline is simplified on, in the panel's −127..127 units.
const OUTLINE_CELL: f32 = 12.0;
/// Outline lines for a game model: fewer than a FleetYards model gets, as a game model has more
/// small creases that read as clutter.
const OUTLINE_BUDGET: usize = 450;

/// Animations that change a ship's shape when its animation list doesn't name them.
const SHAPE_ANIMS: &[&str] = &["cargo_deploy", "wings_deploy", "nacelles_deploy", "transform_deploy", "spindle_deploy"];

/// The state a Mannequin fragment group moves with, if any.
fn state_of(group: &str) -> Option<usize> {
    let g = group.to_lowercase();
    if g.contains("landing_gear") || g.contains("landinggear") || g == "lower_wings" {
        Some(GEAR)
    } else if g.contains("vtol") {
        Some(VTOL)
    } else if ["wings", "wing", "nacelles", "nacelle", "blade", "blades", "body", "transform", "transformation"].contains(&g.as_str()) {
        Some(TRANSFORM)
    } else {
        None
    }
}

/// (state, animation name, reversed) for every fragment that deploys something.
fn fragments(adb: &sc::XNode) -> Vec<(usize, String, bool)> {
    fragments_from(adb).into_iter().map(|(s, n, r, _)| (s, n, r)).collect()
}

/// The animation list's groups that no state uses (see `Rig::unused_groups`).
fn unused_groups(adb: &sc::XNode) -> Vec<String> {
    let Some(list) = adb.kid("FragmentList") else { return Vec::new() };
    list.kids.iter().filter(|g| state_of(&g.tag).is_none()).map(|g| g.tag.clone()).collect()
}

/// As `fragments`, with the group each came from.
fn fragments_from(adb: &sc::XNode) -> Vec<(usize, String, bool, String)> {
    let mut out = Vec::new();
    let Some(list) = adb.kid("FragmentList") else { return out };
    for group in &list.kids {
        let Some(state) = state_of(&group.tag) else { continue };
        let frags: Vec<&sc::XNode> = group.kids.iter().filter(|k| k.tag == "Fragment").collect();
        let tag = |f: &sc::XNode| f.attr("FragTags").unwrap_or("").to_lowercase();
        let deploys: Vec<&&sc::XNode> = frags.iter().filter(|f| ["deploy", "extend", "open"].contains(&tag(f).as_str())).collect();
        let (chosen, flip): (Vec<&&sc::XNode>, bool) = if !deploys.is_empty() {
            (deploys, false)
        } else {
            let back: Vec<&&sc::XNode> = frags.iter().filter(|f| ["retract", "close"].contains(&tag(f).as_str())).collect();
            if !back.is_empty() {
                (back, true)
            } else if state == VTOL {
                (frags.iter().filter(|f| tag(f).is_empty() || tag(f) == "on").collect(), false)
            } else {
                (Vec::new(), false)
            }
        };
        for f in chosen {
            let mut all = Vec::new();
            f.walk(&mut all);
            for a in all.iter().filter(|n| n.tag == "Animation") {
                let Some(name) = a.attr("name").filter(|n| !n.is_empty()) else { continue };
                let speed: f32 = a.attr("speed").and_then(|s| s.parse().ok()).unwrap_or(1.0);
                out.push((state, name.to_lowercase(), (speed < 0.0) != flip, group.tag.clone()));
            }
        }
    }
    out
}

fn skip_node(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("dmg") || n.contains("_dmg") || n.contains("physics") || n.contains("proxy") || n.contains("visarea") || n.contains("shadow") || n.contains("_lod") || n.contains("debris") || n.contains("interior") || n.starts_with("int_")
}

/// Landing gear models kept beside the ship's (…/LandingGear/<ship>/ or …/Landing_Gear/<maker_ship>/),
/// each matched to the ship's gear hardpoint whose name shares its words (left/right, front/rear,
/// body/wing...). Only rigid models (.cga); bent (skinned) gear isn't drawn.
fn gear_beside(f: &Files, cga: &str, hardpoints: &[String]) -> Vec<(String, String)> {
    let low = cga.replace('\\', "/").to_lowercase();
    let parts: Vec<&str> = low.split('/').collect();
    let Some(ships_at) = parts.iter().position(|p| *p == "ships") else { return Vec::new() };
    let (Some(maker), Some(ship)) = (parts.get(ships_at + 1), parts.get(ships_at + 2)) else { return Vec::new() };
    let base = parts[..ships_at + 2].join("/");
    let words = |s: &str| -> HashSet<String> {
        s.to_lowercase().replace("landinggear", "").replace("landing_gear", "").split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(|w| match w {
            "l" => "left".to_owned(),
            "r" => "right".to_owned(),
            "fwd" | "nose" => "front".to_owned(),
            "back" | "aft" => "rear".to_owned(),
            w => w.to_owned(),
        }).collect()
    };
    let mut out = Vec::new();
    let mut models: Vec<&String> = f
        .index
        .keys()
        .filter(|k| {
            k.ends_with(".cga")
                && !k.contains("_lod")
                && k.starts_with(&format!("data/{base}/"))
                && (k.contains("/landinggear/") || k.contains("/landing_gear/"))
                && (k.contains(&format!("/{ship}/")) || k.contains(&format!("/{maker}_{ship}/")))
        })
        .collect();
    models.sort();
    const KEY: [&str; 10] = ["left", "right", "front", "rear", "body", "wing", "main", "centre", "center", "mid"];
    let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
    for (mi, m) in models.iter().enumerate() {
        let mw = words(m.rsplit('/').next().unwrap_or(m));
        for (hi, h) in hardpoints.iter().enumerate() {
            let n = words(h).intersection(&mw).filter(|w| KEY.contains(&w.as_str())).count();
            if n > 0 || (hardpoints.len() == 1 && models.len() == 1) {
                pairs.push((n, mi, hi));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (mut mused, mut hused) = (HashSet::new(), HashSet::new());
    for (_, mi, hi) in pairs {
        if mused.contains(&mi) || hused.contains(&hi) {
            continue;
        }
        mused.insert(mi);
        hused.insert(hi);
        out.push((hardpoints[hi].clone(), models[mi].trim_start_matches("data/").to_owned()));
    }
    out
}

pub fn build_with(f: &Files, class: &str, v: &VehicleFiles, key: &str, gear_adb: &HashMap<String, String>) -> Result<Rig> {
    let ship = load_piece(f, &v.cga, &v.adb, &["_lod2", "_lod1", "_lod3", ""])?;
    let mut nodes: Vec<RNode> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    // Triangles in each node's own space: (node index, three positions).
    let mut tris: Vec<(u32, [V3; 3])> = Vec::new();
    let mut states: Vec<StateAnim> = vec![StateAnim::default(), StateAnim::default(), StateAnim::default()];

    let add_piece = |piece: &Piece, attach: i32, nodes: &mut Vec<RNode>, names: &mut Vec<String>, tris: &mut Vec<(u32, [V3; 3])>, states: &mut Vec<StateAnim>, only: Option<usize>| {
        let base = nodes.len() as u32;
        let mut by_hash: HashMap<u32, u32> = HashMap::new();
        let mut by_obj: HashMap<i32, u32> = HashMap::new();
        for (i, n) in piece.nodes.iter().enumerate() {
            let parent = if n.parent < 0 || n.parent as usize >= piece.nodes.len() { attach } else { base as i32 + n.parent };
            nodes.push(RNode { parent, q: n.q, p: n.p });
            names.push(n.name.clone());
            by_hash.insert(sc::crc32(&n.name), base + i as u32);
            by_obj.entry(n.obj).or_insert(base + i as u32);
        }
        for (t, obj) in &piece.mesh.tri {
            let Some(&ni) = by_obj.get(obj) else { continue };
            if skip_node(&names[ni as usize]) {
                continue;
            }
            tris.push((ni, t.map(|k| piece.mesh.pos[k as usize])));
        }
        let mut used: HashSet<(usize, String)> = HashSet::new();
        let mut frags: Vec<(usize, String, bool, String)> = piece.adb.as_ref().map(fragments_from).unwrap_or_default();
        if only.is_none() && !frags.iter().any(|f| f.0 == TRANSFORM) {
            // A change of shape the animation list doesn't name (the Hull B's spindle).
            let mut names: Vec<&String> = piece.anims.keys().chain(piece.alias.keys()).collect();
            names.sort();
            names.dedup();
            for n in names {
                if SHAPE_ANIMS.iter().any(|k| n.ends_with(k)) {
                    frags.push((TRANSFORM, n.clone(), false, "(by name)".into()));
                }
            }
        }
        if frags.is_empty() {
            if let Some(state) = only {
                // A gear part without an animation list: its own deploy (or extend) animation, else
                // its retract played backwards.
                let mut names: Vec<&String> = piece.anims.keys().chain(piece.alias.keys()).collect();
                names.sort();
                names.dedup();
                let out: Vec<(usize, String, bool, String)> = names.iter().filter(|n| n.contains("deploy") || n.contains("extend")).map(|n| (state, (*n).clone(), false, "(gear part)".into())).collect();
                frags = if out.is_empty() { names.iter().filter(|n| n.contains("retract")).map(|n| (state, (*n).clone(), true, "(gear part)".into())).collect() } else { out };
            }
        }
        for (state, name, rev, group) in frags {
            if only.is_some_and(|o| o != state) {
                continue;
            }
            let caf = piece.alias.get(&name).cloned().unwrap_or_else(|| name.clone());
            let Some(anim) = piece.anims.get(&caf).or_else(|| piece.anims.get(&name)) else { continue };
            if !used.insert((state, anim.name.clone())) || anim.frames <= 0.0 {
                continue;
            }
            let st = &mut states[state];
            st.from.push(format!("{group}/{name}{}", if rev { " reversed" } else { "" }));
            st.secs = st.secs.max(anim.frames / 30.0);
            for (h, tr) in &anim.tracks {
                let Some(&ni) = by_hash.get(h) else { continue };
                let at = |i: usize| -> f32 {
                    let p = i as f32 / (SAMPLES - 1) as f32;
                    (if rev { 1.0 - p } else { p }) * anim.frames
                };
                let rot: Vec<Q> = if tr.rot.is_empty() { Vec::new() } else { (0..SAMPLES).filter_map(|i| tr.rot_at(at(i))).collect() };
                let pos: Vec<V3> = if tr.pos.is_empty() { Vec::new() } else { (0..SAMPLES).filter_map(|i| tr.pos_at(at(i))).collect() };
                if let Some(old) = st.tracks.iter_mut().find(|t| t.node == ni) {
                    if !rot.is_empty() {
                        old.rot = rot;
                    }
                    if !pos.is_empty() {
                        old.pos = pos;
                    }
                } else {
                    st.tracks.push(STrack { node: ni, rot, pos });
                }
            }
        }
    };
    add_piece(&ship, -1, &mut nodes, &mut names, &mut tris, &mut states, None);
    let ship_tris = tris.len();
    // Landing gear fitted as separate parts, at their ports.
    let mut gear: Vec<(String, String, String)> = v.gear.clone();
    if gear.is_empty() {
        let hps: Vec<String> = names.iter().filter(|n| { let l = n.to_lowercase(); l.contains("hardpoint") && (l.contains("landing_gear") || l.contains("landinggear") || l.contains("_lg_") || l.ends_with("_lg")) }).cloned().collect();
        for (hp, m) in gear_beside(f, &v.cga, &hps) {
            let adb = gear_adb.get(&m.to_lowercase()).cloned().unwrap_or_default();
            gear.push((hp, m, adb));
        }
    }
    for (port, cga, adb) in &gear {
        let Some(at) = names.iter().position(|n| n.eq_ignore_ascii_case(port)) else { continue };
        match load_piece(f, cga, adb, &["_lod1", "", "_lod2"]) {
            Ok(p) => {
                let (n0, t0) = (nodes.len(), tris.len());
                add_piece(&p, at as i32, &mut nodes, &mut names, &mut tris, &mut states, Some(GEAR));
                // A gear part that lands away from the ship is misplaced: leave it out.
                let rn: Vec<RNode> = nodes.clone();
                let w = worlds(&rn, &HashMap::new());
                let box_of = |ts: &[(u32, [V3; 3])]| {
                    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                    for (ni, t) in ts {
                        for v in t {
                            let x = apply(w[*ni as usize], *v);
                            for k in 0..3 {
                                lo[k] = lo[k].min(x[k]);
                                hi[k] = hi[k].max(x[k]);
                            }
                        }
                    }
                    (lo, hi)
                };
                let (slo, shi) = box_of(&tris[..ship_tris]);
                let (glo, ghi) = box_of(&tris[t0..]);
                let margin = (0..3).map(|k| shi[k] - slo[k]).fold(0.0f32, f32::max) * 0.05;
                let inside = tris.len() > t0 && (0..3).all(|k| glo[k] >= slo[k] - margin && ghi[k] <= shi[k] + margin);
                if !inside {
                    tris.truncate(t0);
                    for st in states.iter_mut() {
                        st.tracks.retain(|t| (t.node as usize) < n0);
                    }
                }
            }
            Err(e) => tracing::debug!(class, port, "landing gear: {e:#}"),
        }
    }
    if tris.is_empty() {
        bail!("no triangles in the model");
    }

    // Moving nodes, and which part each triangle goes with.
    let moving: HashSet<u32> = states.iter().flat_map(|s| s.tracks.iter().map(|t| t.node)).collect();
    let parents: Vec<i32> = nodes.iter().map(|n| n.parent).collect();
    let mover_of = |mut i: u32| -> Option<u32> {
        for _ in 0..256 {
            if moving.contains(&i) {
                return Some(i);
            }
            let p = parents[i as usize];
            if p < 0 {
                return None;
            }
            i = p as u32;
        }
        None
    };
    let mut count: HashMap<u32, usize> = HashMap::new();
    for (ni, _) in &tris {
        if let Some(m) = mover_of(*ni) {
            *count.entry(m).or_default() += 1;
        }
    }
    let mut ranked: Vec<(u32, usize)> = count.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let kept: Vec<u32> = ranked.iter().take(MAX_PARTS).map(|x| x.0).collect();
    let part_of_node: HashMap<u32, u8> = kept.iter().enumerate().map(|(i, &n)| (n, (i + 1) as u8)).collect();
    let part_for = |ni: u32| -> u8 {
        // The nearest kept mover above (or at) this node.
        let mut i = ni;
        for _ in 0..256 {
            if let Some(&p) = part_of_node.get(&i) {
                return p;
            }
            let p = parents[i as usize];
            if p < 0 {
                return 0;
            }
            i = p as u32;
        }
        0
    };

    let rig0 = Rig {
        version: VERSION,
        key: key.to_owned(),
        nodes,
        states,
        parts: kept,
        centre: [0.0; 3],
        size: 1.0,
        segs: Vec::new(),
        seg_part: Vec::new(),
        faces: Vec::new(),
        face_part: Vec::new(),
        points: Vec::new(),
        npoints: 0,
        lines: Vec::new(),
        tris: tris.len(),
        part_tris: Vec::new(),
        part_vis: Vec::new(),
        unused_groups: ship.adb.as_ref().map(unused_groups).unwrap_or_default(),
        ports: Vec::new(),
    };
    let mut rig = rig0;

    // Triangles in model space (as built), in the panel's axes.
    let wb = worlds(&rig.nodes, &HashMap::new());
    let mut model: Vec<([V3; 3], u8)> = tris.iter().map(|(ni, t)| (t.map(|v| to_panel(apply(wb[*ni as usize], v))), part_for(*ni))).collect();

    // The frame: every pose the states can reach (each fully in or out) fits.
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut grow = |v: V3| {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    };
    for (t, _) in &model {
        for v in t {
            grow(*v);
        }
    }
    let combos: Vec<[f32; 3]> = (0..8).map(|b| [(b & 1) as f32, ((b >> 1) & 1) as f32, ((b >> 2) & 1) as f32]).filter(|c| *c != [0.0; 3]).collect();
    let tri_part: Vec<u8> = tris.iter().map(|(ni, _)| part_for(*ni)).collect();
    rig.part_tris = vec![0; rig.parts.len() + 1];
    for &p in &tri_part {
        if let Some(c) = rig.part_tris.get_mut(p as usize) {
            *c += 1;
        }
    }
    for c in &combos {
        let wa = worlds(&rig.nodes, &rig.overrides(*c));
        let d: Vec<Xf> = rig.parts.iter().map(|&m| compose(wa[m as usize], inverse(wb[m as usize]))).collect();
        for ((ni, t), &p) in tris.iter().zip(tri_part.iter()) {
            if p == 0 {
                continue;
            }
            for v in t {
                grow(to_panel(apply(d[p as usize - 1], apply(wb[*ni as usize], *v))));
            }
        }
    }
    let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max).max(1e-3);
    let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    rig.centre = centre;
    rig.size = size;
    let k = 254.0 / size;
    let u = |v: V3| -> V3 { [0, 1, 2].map(|i| (v[i] - centre[i]) * k) };
    rig.ports = names.iter().enumerate().filter(|(_, n)| n.to_lowercase().contains("hardpoint")).map(|(i, n)| (n.to_lowercase(), u(to_panel(wb[i].1)))).collect();

    // Only what can be seen from outside: a game model has its rooms, corridors and layered panels
    // inside, and drawn in the hologram they pile up into a white mass. A triangle stays if it's
    // seen from at least two of the directions the hologram can be turned to.
    {
        let pos: Vec<V3> = model.iter().flat_map(|(t, _)| t.iter().map(|v| u(*v))).collect();
        let tri: Vec<[u32; 3]> = (0..model.len() as u32).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
        let (mut seen, _) = crate::holo::exposure(&pos, &tri);
        // A moving part (a wing, fin, leg) is judged on its own too: in the pose the model is
        // stored in it may be folded against the hull, and hidden there, but it's outside the
        // ship once it moves (the Reliant lost a fin that way).
        let moving: HashSet<u8> = model.iter().map(|(_, p)| *p).filter(|p| *p != 0).collect();
        for part in moving {
            let idx: Vec<usize> = (0..model.len()).filter(|&i| model[i].1 == part).collect();
            let ppos: Vec<V3> = idx.iter().flat_map(|&i| model[i].0.iter().map(|v| u(*v))).collect();
            let ptri: Vec<[u32; 3]> = (0..idx.len() as u32).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
            let (own, _) = crate::holo::exposure(&ppos, &ptri);
            for (j, &i) in idx.iter().enumerate() {
                seen[i] = seen[i].max(own[j]);
            }
        }
        let before = model.len();
        let mut i = 0;
        model.retain(|_| {
            let keep = seen[i] >= 2;
            i += 1;
            keep
        });
        tracing::debug!("{class}: {} of {before} triangles seen from outside", model.len());
        rig.part_vis = vec![0; rig.parts.len() + 1];
        for (_, p) in &model {
            if let Some(c) = rig.part_vis.get_mut(*p as usize) {
                *c += 1;
            }
        }
    }

    // Outline: crease edges within each part, the longest kept, found on a simplified copy of the
    // part: every corner moved to the middle of the corners near it (a 12-unit grid on the panel's
    // −127..127 scale). A game model is far finer than the panel can show, and its longest creases
    // are struts and panel seams; simplified, they're the ship's own lines, as on a FleetYards model.
    let outline_cell: f32 = std::env::var("STARSCREEN_OUTLINE_CELL").ok().and_then(|v| v.parse().ok()).unwrap_or(OUTLINE_CELL);
    let cell_of = |p: u8, v: V3| -> (u8, [i32; 3]) { (p, u(v).map(|x| (x / outline_cell).floor() as i32)) };
    let mut sums: HashMap<(u8, [i32; 3]), (V3, f32)> = HashMap::new();
    for (t, p) in &model {
        for v in t {
            let e = sums.entry(cell_of(*p, *v)).or_insert(([0.0; 3], 0.0));
            e.0 = add(e.0, *v);
            e.1 += 1.0;
        }
    }
    let mut by_part: HashMap<u8, crate::shipmodel::Mesh> = HashMap::new();
    let mut raw_parts: HashSet<u8> = HashSet::new();
    let mut seen_tri = HashSet::new();
    for (t, p) in &model {
        let c = t.map(|v| cell_of(*p, v));
        if c[0] == c[1] || c[1] == c[2] || c[0] == c[2] {
            continue;
        }
        let mut key = [c[0].1, c[1].1, c[2].1];
        key.sort_unstable();
        if !seen_tri.insert((*p, key)) {
            continue;
        }
        let snapped = c.map(|k| {
            let (sum, n) = sums[&k];
            sum.map(|x| x / n)
        });
        let m = by_part.entry(*p).or_insert_with(|| crate::shipmodel::Mesh { pos: Vec::new(), tri: Vec::new() });
        let b = m.pos.len() as u32;
        m.pos.extend_from_slice(&snapped);
        m.tri.push([b, b + 1, b + 2]);
    }
    // A small moving part can vanish on that grid: it's outlined from its own mesh instead.
    for (t, p) in &model {
        if *p == 0 || by_part.get(p).is_some_and(|m| !m.tri.is_empty() && !raw_parts.contains(p)) {
            continue;
        }
        raw_parts.insert(*p);
        let m = by_part.entry(*p).or_insert_with(|| crate::shipmodel::Mesh { pos: Vec::new(), tri: Vec::new() });
        let b = m.pos.len() as u32;
        m.pos.extend_from_slice(t);
        m.tri.push([b, b + 1, b + 2]);
    }
    let mut edges: Vec<(V3, V3, f32, u8)> = Vec::new();
    for (p, m) in &by_part {
        for (a, b) in crate::shipmodel::crease_edges(m) {
            let (ua, ub) = (u(a), u(b));
            let l = ((ua[0] - ub[0]).powi(2) + (ua[1] - ub[1]).powi(2) + (ua[2] - ub[2]).powi(2)).sqrt();
            edges.push((ua, ub, l, *p));
        }
    }
    edges.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.3.cmp(&b.3)));
    // Each moving part's three longest lines go first, so none is left without an outline.
    let mut per: HashMap<u8, usize> = HashMap::new();
    let (first, rest): (Vec<_>, Vec<_>) = edges.into_iter().partition(|e| {
        e.3 != 0 && {
            let c = per.entry(e.3).or_default();
            *c += 1;
            *c <= 3
        }
    });
    let edges: Vec<_> = first.into_iter().chain(rest).collect();
    let q = |v: V3| v.map(|x| x.round().clamp(-127.0, 127.0) as i8);
    let mut seen = HashSet::new();
    for (a, b, _, p) in edges {
        let (qa, qb) = (q(a), q(b));
        if qa == qb {
            continue;
        }
        let s = [qa[0], qa[1], qa[2], qb[0], qb[1], qb[2]];
        let key = if qa <= qb { s } else { [qb[0], qb[1], qb[2], qa[0], qa[1], qa[2]] };
        if !seen.insert((key, p)) {
            continue;
        }
        rig.segs.push(s);
        rig.seg_part.push(p);
        if rig.segs.len() >= OUTLINE_BUDGET.min(crate::shipmodel::BUDGET) {
            break;
        }
    }

    // Solid faces: vertex clustering, never across parts.
    let mut uverts: Vec<(V3, u8)> = Vec::new();
    for (t, p) in &model {
        for v in t {
            uverts.push((u(*v), *p));
        }
    }
    for cells in [40usize, 32, 26, 22, 18, 15, 13, 11, 9, 8, 7, 6, 5] {
        let cell = 254.0 / cells as f32;
        let mut clusters: HashMap<(u8, [i32; 3]), (usize, V3, u32)> = HashMap::new();
        let mut of_vertex = Vec::with_capacity(uverts.len());
        for (v, p) in &uverts {
            let key = (*p, v.map(|x| (x / cell).floor() as i32));
            let n = clusters.len();
            let e = clusters.entry(key).or_insert((n, [0.0; 3], 0));
            e.1 = add(e.1, *v);
            e.2 += 1;
            of_vertex.push(e.0);
        }
        let mut centres = vec![[0i8; 3]; clusters.len()];
        for (_, (i, s, n)) in clusters.iter() {
            centres[*i] = s.map(|x| (x / *n as f32).round().clamp(-127.0, 127.0) as i8);
        }
        let mut seenf = HashSet::new();
        let mut list: Vec<([i8; 9], u8, f32)> = Vec::new();
        for (ti, (_, p)) in model.iter().enumerate() {
            let c = [of_vertex[ti * 3], of_vertex[ti * 3 + 1], of_vertex[ti * 3 + 2]];
            if c[0] == c[1] || c[1] == c[2] || c[0] == c[2] {
                continue;
            }
            let mut key = c;
            key.sort_unstable();
            if !seenf.insert(key) {
                continue;
            }
            let (a, b, d) = (centres[c[0]], centres[c[1]], centres[c[2]]);
            let fv = |x: [i8; 3]| x.map(|v| v as f32);
            let e1 = sub(fv(b), fv(a));
            let e2 = sub(fv(d), fv(a));
            let cr = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            let area = (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
            if area < 0.5 {
                continue;
            }
            list.push(([a[0], a[1], a[2], b[0], b[1], b[2], d[0], d[1], d[2]], *p, area));
        }
        if list.len() <= crate::shipmodel::FACE_BUDGET || cells == 5 {
            list.sort_by(|a, b| b.2.total_cmp(&a.2));
            for (t, p, _) in list.into_iter().take(crate::shipmodel::FACE_BUDGET) {
                rig.faces.push(t);
                rig.face_part.push(p);
            }
            break;
        }
    }

    // The hologram's points, tagged with their parts.
    let pos: Vec<V3> = model.iter().flat_map(|(t, _)| t.iter().map(|v| u(*v))).collect();
    let tri: Vec<([u32; 3], u8)> = model.iter().enumerate().map(|(i, (_, p))| ([i as u32 * 3, i as u32 * 3 + 1, i as u32 * 3 + 2], *p)).collect();
    let (px, n, lines) = crate::holo::points_in(pos, tri, crate::shipmodel::rev_for(class), crate::holo::SURFACE_POINTS, crate::holo::FOLD_POINTS, true, crate::hololines::BUDGET);
    rig.points = px;
    rig.lines = lines;
    rig.npoints = n;
    Ok(rig)
}

// ---------------------------------------------------------------- the cache and the ship model

fn cache_file(data_dir: &Path, class: &str) -> PathBuf {
    let safe: String = class.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    data_dir.join("gamemodels").join(format!("{safe}.json"))
}

pub(crate) fn p4k_key(p4k: &Path) -> String {
    std::fs::metadata(p4k)
        .ok()
        .and_then(|m| Some(format!("{}:{}", m.len(), m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())))
        .unwrap_or_default()
}

/// The vehicle files for a class as the telemetry names it, trying shorter names when the exact one
/// isn't listed (variants and instance numbers).
pub fn lookup<'a>(vehicles: &'a HashMap<String, VehicleFiles>, class: &str) -> Option<(String, &'a VehicleFiles)> {
    let mut c = class.to_lowercase();
    loop {
        if let Some(v) = vehicles.get(&c) {
            return Some((c, v));
        }
        let (head, _) = c.rsplit_once('_')?;
        c = head.to_owned();
    }
}

/// A ship for the app's Loadout lab: its lines and where its hardpoints are.
pub fn for_app(data_dir: &Path, class: &str) -> Result<serde_json::Value> {
    static FILES: std::sync::Mutex<Option<Files>> = std::sync::Mutex::new(None);
    let gd = crate::gamedata::current().ok_or_else(|| anyhow!("the game's files haven't been read yet"))?;
    let p4k = crate::gamedata::p4k_path().ok_or_else(|| anyhow!("the game folder isn't known"))?;
    let (key, v) = lookup(&gd.vehicles, class).ok_or_else(|| anyhow!("no model for this ship"))?;
    // One at a time: building a ship takes seconds and a lot of memory.
    let mut files = FILES.lock().expect("ship files");
    let r = get(&mut files, data_dir, &p4k, &key, v, &gd.gear_adb)?;
    Ok(serde_json::json!({"ok": true, "lines": r.lines, "rec": crate::hololines::REC, "ports": r.ports}))
}

/// The rig for a class: from the cache when it's from this game build, else built (seconds).
pub fn get(files: &mut Option<Files>, data_dir: &Path, p4k: &Path, class: &str, v: &VehicleFiles, gear_adb: &HashMap<String, String>) -> Result<Arc<Rig>> {
    let key = format!("{}:{class}:{VERSION}", p4k_key(p4k));
    let path = cache_file(data_dir, class);
    if let Some(r) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Rig>(&b).ok()).filter(|r| r.key == key && r.version == VERSION) {
        return Ok(Arc::new(r));
    }
    if files.is_none() {
        *files = Some(Files::open(p4k)?);
    }
    let rig = build_with(files.as_ref().expect("files"), class, v, &key, gear_adb)?;
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&path, serde_json::to_vec(&rig)?);
    Ok(Arc::new(rig))
}

/// The ship model the panels get for a rig: outline, faces and points tagged with parts.
pub fn ship_model(rig: &Arc<Rig>, class: &str) -> crate::shipmodel::ShipModel {
    let rev = crate::shipmodel::rev_for(&format!("rig:{class}:{}:{VERSION}", rig.key));
    let outline = crate::shipmodel::Outline { rev, segs: rig.segs.clone() };
    let faces = crate::shipmodel::Faces { rev, tris: rig.faces.clone() };
    let points = (rig.npoints > 0).then(|| {
        Arc::new(crate::holo::picture(rev, rig.points.clone(), rig.npoints, 6, &rig.lines))
    });
    crate::shipmodel::ShipModel {
        outline: Arc::new(outline),
        faces: Arc::new(faces),
        cargo_scu: None,
        points,
        rig: Some(Arc::new(crate::shipmodel::RigParts { rev, seg_part: rig.seg_part.clone(), face_part: rig.face_part.clone(), rig: Arc::clone(rig) })),
    }
}

/// Follows the telemetry: how far each state's move has gone, moving at the game's own speed.
#[derive(Default)]
pub struct Motion {
    pub prog: [f32; 3],
    /// Per state: the game has said where it is at least once. Until then the part is put
    /// straight where the game says, not moved there: right after spawning the game can take a
    /// moment to send the gear or the transformation, and a ship that started landed (or
    /// transformed) then played the whole move instead of starting in place.
    started: [bool; 3],
    last: Option<std::time::Instant>,
}

impl Motion {
    /// `states`: the telemetry values (1 retracted, 2 deploying, 3 deployed, 4 retracting).
    /// True while something is still moving.
    pub fn step(&mut self, rig: &Rig, states: [Option<u8>; 3], now: std::time::Instant) -> bool {
        let dt = self.last.map_or(0.0, |l| now.duration_since(l).as_secs_f32()).min(0.5);
        self.last = Some(now);
        let mut moving = false;
        for s in 0..3 {
            let target = match states[s] {
                Some(2) | Some(3) => 1.0,
                Some(1) | Some(4) => 0.0,
                _ => self.prog[s],
            };
            if !self.started[s] {
                self.prog[s] = target;
                self.started[s] = matches!(states[s], Some(1..=4));
                continue;
            }
            let secs = rig.states.get(s).map_or(1.0, |a| a.secs).max(0.3);
            let step = dt / secs;
            let p = &mut self.prog[s];
            if (*p - target).abs() > 1e-4 {
                *p = if *p < target { (*p + step).min(target) } else { (*p - step).max(target) };
                moving = true;
            }
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Rig {
        // A root and one wing hinged at x = 1, turning 90° about z over the transform state.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let rot: Vec<Q> = (0..SAMPLES).map(|i| sc::slerp([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, s, s], i as f32 / (SAMPLES - 1) as f32)).collect();
        Rig {
            version: VERSION,
            key: String::new(),
            nodes: vec![RNode { parent: -1, q: [0.0, 0.0, 0.0, 1.0], p: [0.0; 3] }, RNode { parent: 0, q: [0.0, 0.0, 0.0, 1.0], p: [1.0, 0.0, 0.0] }],
            states: vec![StateAnim::default(), StateAnim::default(), StateAnim { secs: 2.0, tracks: vec![STrack { node: 1, rot, pos: Vec::new() }], from: Vec::new() }],
            parts: vec![1],
            centre: [0.0; 3],
            size: 2.54,
            segs: Vec::new(),
            seg_part: Vec::new(),
            faces: Vec::new(),
            face_part: Vec::new(),
            points: Vec::new(),
            npoints: 0,
            lines: Vec::new(),
            tris: 0,
            part_tris: Vec::new(),
            part_vis: Vec::new(),
            unused_groups: Vec::new(),
            ports: Vec::new(),
        }
    }

    #[test]
    fn a_hinged_part_turns_about_its_hinge() {
        let r = tiny();
        let x0 = r.transforms([0.0, 0.0, 0.0]);
        assert_eq!(x0[0], [0, 0, 0, 32767, 0, 0, 0]);
        let x1 = r.transforms([0.0, 0.0, 1.0]);
        // 90° about game z = panel y.
        let q = [x1[0][0], x1[0][1], x1[0][2], x1[0][3]].map(|v| v as f32 / 32767.0);
        assert!((q[1] - 0.7071).abs() < 0.01 && (q[3] - 0.7071).abs() < 0.01, "{q:?}");
        // The hinge (game (1,0,0) = 100 units here) stays put: R·h + t = h.
        let t = [x1[0][4], x1[0][5], x1[0][6]].map(|v| v as f32 / 64.0);
        let h = sc::qrot(q, [100.0, 0.0, 0.0]);
        assert!((h[0] + t[0] - 100.0).abs() < 1.0 && (h[2] + t[2]).abs() < 1.0, "{h:?} {t:?}");
    }

    #[test]
    fn a_state_the_game_sends_late_starts_in_place() {
        let r = tiny();
        let mut m = Motion::default();
        let t0 = std::time::Instant::now();
        // Spawned: nothing from the game yet, then "deployed": straight there, not played.
        m.step(&r, [None, None, None], t0);
        m.step(&r, [None, None, None], t0 + std::time::Duration::from_millis(300));
        assert!(!m.step(&r, [None, None, Some(3)], t0 + std::time::Duration::from_millis(600)));
        assert_eq!(m.prog[2], 1.0);
        // After that, a change is played at the animation's speed.
        assert!(m.step(&r, [None, None, Some(4)], t0 + std::time::Duration::from_millis(1100)));
        assert!((m.prog[2] - 0.75).abs() < 0.01, "{}", m.prog[2]);
    }

    #[test]
    fn motion_follows_the_states_at_the_animations_speed() {
        let r = tiny();
        let mut m = Motion::default();
        let t0 = std::time::Instant::now();
        assert!(!m.step(&r, [None, None, Some(1)], t0));
        assert_eq!(m.prog[2], 0.0);
        assert!(m.step(&r, [None, None, Some(2)], t0 + std::time::Duration::from_millis(500)));
        assert!((m.prog[2] - 0.25).abs() < 0.01, "{}", m.prog[2]);
        for i in 1..10 {
            m.step(&r, [None, None, Some(3)], t0 + std::time::Duration::from_millis(500 + i * 400));
        }
        assert_eq!(m.prog[2], 1.0);
    }

    #[test]
    fn fragments_pick_deploys_and_flip_retracts() {
        let x = |tag: &str, attrs: &[(&str, &str)], kids: Vec<sc::XNode>| sc::XNode { tag: tag.into(), attrs: attrs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), kids };
        let anim = |n: &str, speed: Option<&str>| {
            let mut a = vec![("name", n)];
            if let Some(s) = speed {
                a.push(("speed", s));
            }
            x("AnimLayer", &[], vec![x("Animation", &a, vec![])])
        };
        let adb = x(
            "AnimDB",
            &[],
            vec![x(
                "FragmentList",
                &[],
                vec![
                    x("Wings", &[], vec![x("Fragment", &[("FragTags", "Retract")], vec![anim("wings_deploy", Some("-1"))])]),
                    x("Landing_Gear", &[], vec![x("Fragment", &[("FragTags", "Deploy")], vec![anim("gear_out", None)]), x("Fragment", &[("FragTags", "Compress")], vec![anim("squash", None)])]),
                    x("Seat", &[], vec![x("Fragment", &[("FragTags", "Deploy")], vec![anim("sit", None)])]),
                ],
            )],
        );
        let f = fragments(&adb);
        assert!(f.contains(&(TRANSFORM, "wings_deploy".into(), false)), "{f:?}");
        assert!(f.contains(&(GEAR, "gear_out".into(), false)));
        assert_eq!(f.len(), 2);
    }

    /// Development: a ship's hardpoints against its loadout's slots. P4K, GD=gamedata.json, SHIP=class [OUT=file]
    #[test]
    #[ignore]
    fn real_ports() {
        let gd: crate::gamedata::GameData = serde_json::from_slice(&std::fs::read(std::env::var("GD").unwrap()).unwrap()).unwrap();
        let mut files = None;
        let d = std::env::temp_dir().join("ss-ports");
        for class in std::env::var("SHIP").unwrap().split(',') {
            let Some((key, v)) = lookup(&gd.vehicles, class) else { println!("{class}: not listed"); continue };
            let r = get(&mut files, &d, Path::new(&std::env::var("P4K").unwrap()), &key, v, &gd.gear_adb).unwrap();
            let have = |p: &str| r.ports.iter().find(|(n, _)| n.eq_ignore_ascii_case(p.split('/').next().unwrap()));
            let (hit, miss): (Vec<_>, Vec<_>) = v.slots.iter().partition(|(p, _)| have(p).is_some());
            println!("{class}: {:.1} m long, off centre {:.2} m", r.size, r.centre[0]);
            println!("{class}: {} ports, slots placed {} not {} {:?}", r.ports.len(), hit.len(), miss.len(), miss.iter().map(|m| m.0.as_str()).take(8).collect::<Vec<_>>());
            for (p, _) in hit.iter().take(12) {
                println!("   {p} {:?}", have(p).unwrap().1.map(|x| x.round()));
            }
        }
    }
}

// ---------------------------------------------------------------- the transform the game doesn't report

/// Ships whose transformation is a button press the game doesn't report (the Hull series): the
/// bridge follows it itself, from the transform actions a panel or voice sends and, on Windows,
/// from your transform keys (from the game's keybindings; Left Alt+K by default) pressed while the
/// game is in front.
pub fn transform_by_button(class: &str) -> bool {
    let c = class.to_ascii_lowercase();
    c.starts_with("misc_hull") || c.starts_with("misc_reliant")
}

/// Ships that start transformed: the Reliant's wings are flat until you press Transform (Left
/// Alt+K by default), then upright.
pub fn starts_transformed(class: &str) -> bool {
    class.to_ascii_lowercase().starts_with("misc_reliant")
}

/// The last transform action sent to the game: 1 cycle, 2 deploy, 3 retract (taken by `Toggle`).
pub static XFORM_ACTION: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn note_action(action: &str) {
    let v = match action {
        "v_transform_cycle" => 1,
        "v_transform_deploy" => 2,
        "v_transform_retract" => 3,
        _ => return,
    };
    XFORM_ACTION.store(v, std::sync::atomic::Ordering::Relaxed);
}

/// The followed state, as the telemetry would give it (1 retracted, 3 deployed).
#[derive(Default)]
pub struct Toggle {
    deployed: bool,
    key_was: [bool; 3],
    keys: [Option<Vec<i32>>; 3],
    keys_at: Option<std::time::Instant>,
}

impl Toggle {
    pub fn reset(&mut self) {
        self.deployed = false;
        XFORM_ACTION.store(0, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn step(&mut self) -> u8 {
        match XFORM_ACTION.swap(0, std::sync::atomic::Ordering::Relaxed) {
            1 => self.deployed = !self.deployed,
            2 => self.deployed = true,
            3 => self.deployed = false,
            _ => {}
        }
        // Your transform keys (the game's defaults unless you changed them in its keybindings),
        // pressed (not held) while the game is in front. Checked a few times a second.
        if self.keys_at.is_none_or(|t| t.elapsed().as_secs() >= 5) {
            self.keys_at = Some(std::time::Instant::now());
            self.keys = ["v_transform_cycle", "v_transform_deploy", "v_transform_retract"]
                .map(|a| crate::keybinds::vk_codes(&crate::keybinds::keyboard(a, if a == "v_transform_cycle" { "lalt+k" } else { "" })));
        }
        let front = game_in_front();
        for (i, k) in self.keys.iter().enumerate() {
            let down = front && k.as_ref().is_some_and(|ks| ks.iter().all(|&vk| crate::voiceaudio::key_down(vk)));
            if down && !self.key_was[i] {
                self.deployed = match i { 0 => !self.deployed, 1 => true, _ => false };
            }
            self.key_was[i] = down;
        }
        if self.deployed { 3 } else { 1 }
    }
}

#[cfg(windows)]
fn game_in_front() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() {
            return false;
        }
        let mut buf = [0u16; 128];
        let n = GetWindowTextW(w, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..n]).starts_with("Star Citizen")
    }
}

#[cfg(not(windows))]
fn game_in_front() -> bool {
    false
}
