//! The on-foot body: your character as a hologram, from the game's own models. Female or male from
//! the character you made (the newest file in the game's customcharacters folder, unless set in
//! Options), wearing what Game.log says you put on (body, head, undersuit, helmet, armour), each
//! point tagged with the part of the body it's on so a panel lights injuries where they are.
//! Sent as picture kind 5: rows of x, y, z (model units ×64, z up, the front facing −y), facing,
//! light, part (1 head, 2 torso, 3 left arm, 4 right arm, 5 left leg, 6 right leg).
//! The models stay on this PC: only the points go to the panels, on the local network.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::gamelog::LogEvent;
use crate::planet::PlanetTex;

/// The character's sex as the game files have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sex {
    Female,
    Male,
}

impl Sex {
    pub fn word(self) -> &'static str {
        match self {
            Sex::Female => "female",
            Sex::Male => "male",
        }
    }
}

// The GUIDs in a character file (bytes 8..24 of its contents) that say which body it's built on.
const FEMALE: [u8; 16] = [0xad, 0x4c, 0xb0, 0xef, 0x94, 0x4a, 0x79, 0xd0, 0x53, 0xc2, 0xd3, 0xb4, 0x58, 0x25, 0x38, 0xad];
const MALE: [u8; 16] = [0x61, 0x4a, 0x6b, 0x14, 0xd5, 0x39, 0xf4, 0x25, 0x49, 0x8a, 0xb6, 0xdf, 0x86, 0xa4, 0x99, 0xa9];

/// From the newest character file (.chf: 16 bytes, then zstd) in the channels' customcharacters.
pub fn sex_from_files(channel_dirs: &[PathBuf]) -> Option<Sex> {
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
    for d in channel_dirs {
        let dir = d.join("user").join("client").join("0").join("customcharacters");
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("chf")) {
                if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                    if newest.as_ref().is_none_or(|(n, _)| t > *n) {
                        newest = Some((t, p));
                    }
                }
            }
        }
    }
    sex_of_chf(&std::fs::read(newest?.1).ok()?)
}

pub fn sex_of_chf(b: &[u8]) -> Option<Sex> {
    use std::io::Read;
    let mut out = Vec::new();
    let mut dec = ruzstd::decoding::StreamingDecoder::new(b.get(16..)?).ok()?;
    let mut buf = [0u8; 64];
    let n = dec.read(&mut buf).ok()?;
    out.extend_from_slice(&buf[..n]);
    let g: [u8; 16] = out.get(8..24)?.try_into().ok()?;
    if g == FEMALE {
        Some(Sex::Female)
    } else if g == MALE {
        Some(Sex::Male)
    } else {
        None
    }
}

/// What's worn, port -> item class, from Game.log.
#[derive(Default)]
pub struct Worn {
    pub ports: BTreeMap<String, String>,
    pub rev: u32,
}

impl Worn {
    pub fn note_log(&mut self, e: &LogEvent, handle: &str) {
        match e {
            LogEvent::Attached { actor, class, port, .. } if !handle.is_empty() && actor.eq_ignore_ascii_case(handle) => {
                // On the body: armour, clothes (shirt, jacket, trousers, shoes, gloves, hat) and
                // the backpack. Not a helmet clipped to the hip (helmethook) or held in a hand.
                let worn = port == "Body_ItemPort"
                    || port == "Head_ItemPort"
                    || port == "Hat_ItemPort"
                    || port.eq_ignore_ascii_case("backpack")
                    || port.starts_with("Armor_")
                    || port.starts_with("Clothing_");
                if !worn {
                    return;
                }
                // "Default" is the game emptying the slot (taking it off).
                let class = class.to_lowercase();
                if class == "default" {
                    if self.ports.remove(port).is_some() {
                        self.rev += 1;
                    }
                } else if self.ports.get(port) != Some(&class) {
                    self.ports.insert(port.clone(), class);
                    self.rev += 1;
                }
            }
            LogEvent::JoinPu { .. } => {
                if !self.ports.is_empty() {
                    self.ports.clear();
                    self.rev += 1;
                }
            }
            _ => {}
        }
    }
}

/// The part of the body a point at (x, z) is on, in a body `h` tall from `z0` (A-pose, x to the
/// character's left).
fn region(x: f32, z: f32, z0: f32, h: f32) -> u8 {
    let t = (z - z0) / h;
    if t > 0.86 {
        1
    } else if t < 0.47 {
        if x > 0.0 { 5 } else { 6 }
    } else if x.abs() > 0.115 * h {
        if x > 0.0 { 3 } else { 4 }
    } else {
        2
    }
}

/// A rigid model's triangles in the model's own frame: each part's vertices moved to where its node
/// sits (the node tree is in the .cga; the triangles say which node they belong to).
fn place_parts(cga: &[u8], m: crate::scfiles::IvoMesh) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    use crate::scfiles as sc;
    let nodes = sc::nodes(cga).unwrap_or_default();
    // Each node's place in the whole model: its parents' places, then its own.
    let mut world: Vec<Option<(sc::Q, sc::V3)>> = vec![None; nodes.len()];
    fn get(i: usize, nodes: &[sc::Node], w: &mut Vec<Option<(sc::Q, sc::V3)>>, depth: u32) -> (sc::Q, sc::V3) {
        if let Some(x) = w[i] {
            return x;
        }
        let n = &nodes[i];
        let local = (n.q, n.p);
        let x = if n.parent < 0 || n.parent as usize >= nodes.len() || n.parent as usize == i || depth > 100 {
            local
        } else {
            let pa = get(n.parent as usize, nodes, w, depth + 1);
            let r = sc::qrot(pa.0, local.1);
            (sc::qnorm(sc::qmul(pa.0, local.0)), [pa.1[0] + r[0], pa.1[1] + r[1], pa.1[2] + r[2]])
        };
        w[i] = Some(x);
        x
    }
    let by_obj: std::collections::HashMap<i32, (sc::Q, sc::V3)> =
        (0..nodes.len()).map(|i| (nodes[i].obj, get(i, &nodes, &mut world, 0))).collect();
    let mut out = m.pos.clone();
    let mut moved = vec![false; out.len()];
    for (t, obj) in &m.tri {
        let Some(x) = by_obj.get(obj) else { continue };
        for &i in t {
            let i = i as usize;
            if !moved[i] {
                moved[i] = true;
                let r = sc::qrot(x.0, m.pos[i]);
                out[i] = [r[0] + x.1[0], r[1] + x.1[1], r[2] + x.1[2]];
            }
        }
    }
    (out, m.tri.into_iter().map(|(t, _)| t).collect())
}

/// Turns each arm down about its shoulder until it hangs about 12° out from the body, from whatever
/// pose the model is in (T or A). Blended in over the shoulder, so it bends there instead of tearing.
fn lower_arms(pos: &mut [[f32; 3]], cx: f32, z0: f32, h: f32) {
    let sx = 0.10 * h; // shoulder joint, out from the middle
    let sz = z0 + 0.80 * h;
    let smooth = |e0: f32, e1: f32, x: f32| {
        let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Points that are arm: out past the shoulder, above the hips.
    let w = |v: &[f32; 3]| smooth(0.085 * h, 0.125 * h, (v[0] - cx).abs()) * smooth(0.56 * h, 0.62 * h, v[2] - z0);
    for side in [1.0f32, -1.0] {
        // Where the arm points now: from the shoulder to its farthest point.
        let tip = pos
            .iter()
            .filter(|v| (v[0] - cx) * side > 0.0 && w(v) > 0.99)
            .max_by(|a, b| ((a[0] - cx) * side).total_cmp(&((b[0] - cx) * side)));
        let Some(tip) = tip.copied() else { continue };
        let now = (tip[2] - sz).atan2((tip[0] - cx) * side - sx); // 0 straight out, negative down
        let want = -(90f32 - 12.0).to_radians();
        let turn = want - now;
        if turn.abs() < 0.05 {
            continue;
        }
        for v in pos.iter_mut() {
            if (v[0] - cx) * side <= 0.0 {
                continue;
            }
            let a = turn * w(v);
            if a == 0.0 {
                continue;
            }
            let (s, c) = a.sin_cos();
            let x = (v[0] - cx) * side - sx;
            let z = v[2] - sz;
            v[0] = cx + side * (sx + x * c - z * s);
            v[2] = sz + x * s + z * c;
        }
    }
}

pub const BODY_SURFACE: usize = 18000;
pub const BODY_FOLDS: usize = 4000;

/// Builds the body's points from the worn models (`paths`: .skin paths as the game writes them).
pub fn build(files: &crate::rig::Files, paths: &[String], rev: i32) -> anyhow::Result<PlanetTex> {
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut tri: Vec<[u32; 3]> = Vec::new();
    // Rigid pieces (a backpack: .cga), hung on a bone in the game; placed on the back below.
    let mut rigid: Vec<(Vec<[f32; 3]>, Vec<[u32; 3]>)> = Vec::new();
    for p in paths {
        let file = format!("{p}m");
        let lp = p.to_lowercase();
        if lp.ends_with(".cga") || lp.ends_with(".cgf") {
            let Some(cga) = files.get(p) else { continue };
            let Some(b) = files.get(&file).or_else(|| files.get(p)) else { continue };
            match crate::scfiles::mesh(&b) {
                Ok(m) => rigid.push(place_parts(&cga, m)),
                Err(e) => tracing::debug!("body: {file}: {e:#}"),
            }
            continue;
        }
        let Some(b) = files.get(&file).or_else(|| files.get(p)) else {
            tracing::debug!("body: no {file}");
            continue;
        };
        match crate::scfiles::skin_mesh(&b) {
            Ok((v, t)) => {
                let base = pos.len() as u32;
                pos.extend(v);
                tri.extend(t.into_iter().map(|t| t.map(|i| i + base)));
            }
            Err(e) => tracing::debug!("body: {file}: {e:#}"),
        }
    }
    if tri.is_empty() {
        anyhow::bail!("none of the body's models could be read");
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &pos {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    let h = (hi[2] - lo[2]).max(0.1);
    // A backpack against the back (the body faces −y, so its back is towards +y): centred across,
    // its top at the shoulder blades, its front touching the furthest-back point of the torso.
    for (rp, rt) in rigid {
        let (mut rlo, mut rhi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in &rp {
            for k in 0..3 {
                rlo[k] = rlo[k].min(v[k]);
                rhi[k] = rhi[k].max(v[k]);
            }
        }
        let biggest = (0..3).map(|k| rhi[k] - rlo[k]).fold(0.0f32, f32::max);
        if rp.is_empty() || rhi[2] - rlo[2] > h || biggest < 0.11 * h {
            continue; // not a sensible size (only a strap or buckle of it was read)
        }
        let back = pos
            .iter()
            .filter(|v| (v[2] - lo[2]) / h > 0.55 && (v[2] - lo[2]) / h < 0.8 && v[0].abs() < 0.12 * h)
            .map(|v| v[1])
            .fold(f32::MIN, f32::max);
        let back = if back > f32::MIN { back } else { (lo[1] + hi[1]) / 2.0 };
        let cx = (lo[0] + hi[0]) / 2.0;
        let off = [cx - (rlo[0] + rhi[0]) / 2.0, back - rlo[1], lo[2] + 0.80 * h - rhi[2]];

        let base = pos.len() as u32;
        pos.extend(rp.iter().map(|v| [v[0] + off[0], v[1] + off[1], v[2] + off[2]]));
        tri.extend(rt.into_iter().map(|t| t.map(|i| i + base)));
    }
    let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let k = 254.0 / h;
    let tagged: Vec<([u32; 3], u8)> = tri
        .iter()
        .map(|t| {
            let c = t.iter().fold([0.0f32; 3], |a, &i| [a[0] + pos[i as usize][0] / 3.0, a[1] + pos[i as usize][1] / 3.0, a[2] + pos[i as usize][2] / 3.0]);
            (*t, region(c[0] - centre[0], c[2], lo[2], h))
        })
        .collect();
    // The models are in the pose they're made in, arms out: lower the arms to the sides (parts were
    // tagged above, in that pose).
    lower_arms(&mut pos, centre[0], lo[2], h);
    let upos: Vec<[f32; 3]> = pos.iter().map(|v| [0, 1, 2].map(|i| (v[i] - centre[i]) * k)).collect();
    let (px, n, _) = crate::holo::points_in(upos, tagged, rev, BODY_SURFACE, BODY_FOLDS, true, 0);
    Ok(PlanetTex { kind: 5, rev, w: n as u16, h: 6, lat0: 0.0, lon0: 0.0, dlat: 0.0, dlon: 0.0, px: Arc::new(px) })
}

/// The bridge's body: what's worn, the character's sex, and the points once built (on a thread of
/// its own: reading the models takes a few seconds).
pub struct Body {
    pub worn: Worn,
    built_for: Option<(Sex, u32)>,
    pub points: Arc<Mutex<Option<Arc<PlanetTex>>>>,
    busy: Arc<Mutex<bool>>,
    rev: i32,
}

impl Body {
    pub fn new() -> Self {
        Body { worn: Worn::default(), built_for: None, points: Arc::new(Mutex::new(None)), busy: Arc::new(Mutex::new(false)), rev: 0x5000 }
    }

    /// Rebuilds when what's worn or the sex changed (and the game's data is at hand).
    pub fn tick(&mut self, sex: Sex, p4k: Option<&Path>) {
        if self.built_for == Some((sex, self.worn.rev)) || *self.busy.lock().expect("body") {
            return;
        }
        let (Some(p4k), Some(gd)) = (p4k, crate::gamedata::current()) else { return };
        self.built_for = Some((sex, self.worn.rev));
        self.rev += 1;
        // The worn models, the body and head first; without a Game.log list yet, the bare body.
        let order = [
            "Body_ItemPort", "Head_ItemPort", "Armor_Undersuit", "Clothing_Legs", "Clothing_Feet", "Clothing_Torso_0",
            "Clothing_Torso_1", "Clothing_Hands", "Armor_Legs", "Armor_Torso", "Armor_Arms", "Armor_Helmet", "Hat_ItemPort",
            "Armor_Backpack", "backpack",
        ];
        let mut paths: Vec<String> = Vec::new();
        for port in order {
            if let Some(class) = self.worn.ports.get(port) {
                if let Some((_, f, m)) = gd.wearables.get(class) {
                    let p = if sex == Sex::Female { f } else { m };
                    if !p.is_empty() {
                        paths.push(p.clone());
                    }
                }
            }
        }
        // Game.log doesn't list the head the character customiser gives you: the game's own head
        // for this sex, unless a helmet hides it.
        let has_head = paths.iter().any(|p| p.to_lowercase().contains("/heads/") || p.to_lowercase().contains("_head"));
        if !has_head && !self.worn.ports.contains_key("Armor_Helmet") {
            if let Some((_, f, m)) = gd.wearables.get("pu_protos_head") {
                let p = if sex == Sex::Female { f } else { m };
                if !p.is_empty() {
                    paths.push(p.clone());
                }
            }
        }
        if !paths.iter().any(|p| p.contains("/body/")) {
            let bare = gd.wearables.get("body_01_nomagicpocket").map(|(_, f, m)| if sex == Sex::Female { f.clone() } else { m.clone() });
            paths.insert(0, bare.filter(|p| !p.is_empty()).unwrap_or_else(|| default_body(sex).to_owned()));
        }
        let (out, busy, rev, p4k) = (Arc::clone(&self.points), Arc::clone(&self.busy), self.rev, p4k.to_path_buf());
        *busy.lock().expect("body") = true;
        std::thread::spawn(move || {
            let t = std::time::Instant::now();
            match crate::rig::Files::open(&p4k).and_then(|f| build(&f, &paths, rev)) {
                Ok(pt) => {
                    tracing::info!("body hologram ready in {:.1} s ({} models, {} points)", t.elapsed().as_secs_f32(), paths.len(), pt.w);
                    *out.lock().expect("body") = Some(Arc::new(pt));
                }
                Err(e) => tracing::warn!("body hologram: {e:#}"),
            }
            *busy.lock().expect("body") = false;
        });
    }
}

fn default_body(sex: Sex) -> &'static str {
    match sex {
        Sex::Female => "objects/characters/human/female_v2/body/f_body_01.skin",
        Sex::Male => "objects/characters/human/male_v7/body/m_body_01.skin",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_follow_an_a_pose() {
        // A 1.8 m body from z 0: head, torso, the left arm (x > 0) out to the side, the right leg.
        assert_eq!(region(0.0, 1.7, 0.0, 1.8), 1);
        assert_eq!(region(0.0, 1.2, 0.0, 1.8), 2);
        assert_eq!(region(0.4, 1.2, 0.0, 1.8), 3);
        assert_eq!(region(-0.4, 1.2, 0.0, 1.8), 4);
        assert_eq!(region(-0.1, 0.4, 0.0, 1.8), 6);
    }

    #[test]
    fn the_worn_list_follows_the_log() {
        let mut w = Worn::default();
        let at = |port: &str, class: &str| LogEvent::Attached { actor: "JadeStarwatcher".into(), class: class.into(), id: 0, port: port.into() };
        w.note_log(&at("Armor_Helmet", "rsi_odyssey_undersuit_helmet_01_01_01"), "JadeStarwatcher");
        w.note_log(&at("wep_sidearm", "behr_pistol"), "JadeStarwatcher");
        w.note_log(&at("Armor_Torso", "x"), "SomeoneElse");
        assert_eq!(w.ports.len(), 1);
        assert_eq!(w.rev, 1);
        // Clothes and the backpack count; the helmet taken off (slot emptied, then on the hip) goes.
        w.note_log(&at("Clothing_Torso_1", "slaver_jacket_01"), "JadeStarwatcher");
        w.note_log(&at("backpack", "cds_backpack_01"), "JadeStarwatcher");
        w.note_log(&at("Armor_Helmet", "Default"), "JadeStarwatcher");
        w.note_log(&at("helmethook_attach", "rsi_odyssey_undersuit_helmet_01_01_01"), "JadeStarwatcher");
        assert!(w.ports.contains_key("Clothing_Torso_1") && w.ports.contains_key("backpack"));
        assert!(!w.ports.contains_key("Armor_Helmet") && !w.ports.contains_key("helmethook_attach"));
    }
}
