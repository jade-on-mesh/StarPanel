//! A run through a location map: what you hold (cards, fuses), where you come in, and where you
//! want to go, one place or several. The shortest way that opens every door it passes, with a stop
//! at a card printer or for a fuse where you'll need one.
//!
//! The ways between the things on a map are known (roommap.rs), each with the locked doors on it.
//! From those, this looks for the shortest run over (where you are, what you hold, which stops are
//! done). The files don't say which relay opens which relay door, so a fuse is taken to open any.
//!
//! What's chosen is kept while StarScreen runs, for one map at a time.

use crate::roommap::{self, Map, Spot};
use std::collections::BinaryHeap;
use std::path::Path;
use std::sync::Mutex;

/// The most stops in one run.
const MOST: usize = 5;
/// A person at a run (m/s), as the app's own times have it.
const RUN: f32 = 4.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kit {
    pub map: usize,
    /// Bit 0: fuses; bit n: a level n card.
    pub have: u16,
    /// Where you come in: a spot, or None for where you are (or, not known, the first lift).
    pub from: Option<usize>,
    pub stops: Vec<usize>,
}
static KIT: Mutex<Option<Kit>> = Mutex::new(None);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// What to do, and how far it is from the step before.
    pub steps: Vec<(String, f32)>,
    pub m: f32,
    pub path: Vec<[f32; 3]>,
    /// The spots it goes to (stops, printers, fuses).
    pub goes: Vec<usize>,
    /// What's in the way that nothing here gets you past.
    pub lacking: Vec<String>,
    /// Stops there's no way to on foot.
    pub cut_off: Vec<usize>,
}

fn needs(s: &Spot) -> u16 {
    match s.kind.as_str() {
        "relaydoor" => 1,
        "carddoor" => 1 << s.level.min(15),
        _ => 0,
    }
}
fn gives(s: &Spot) -> u16 {
    match s.kind.as_str() {
        "fuse" => 1,
        "card" if s.level > 0 => 1 << s.level.min(15),
        _ => 0,
    }
}
fn thing(bit: u16) -> String {
    match bit.trailing_zeros() {
        0 => "a fuse".into(),
        n if n > u32::from(roommap::VAULT) => format!("the vault {} card", n - u32::from(roommap::VAULT)),
        n => format!("a level {n} card"),
    }
}

struct Leg<'a> {
    to: usize,
    m: f32,
    need: u16,
    path: &'a [[f32; 3]],
    gates: &'a [usize],
    back: bool,
}

/// The nodes gone through, the last one last: (node, the leg's place among the legs of the one before).
fn search(legs: &[Vec<Leg>], spots: &[Spot], start: usize, have: u16, stops: &[usize]) -> Option<Vec<(usize, usize)>> {
    // Only what matters here: the cards and fuses there are or that are wanted.
    let mut bits: Vec<u16> = Vec::new();
    for s in spots {
        for b in [needs(s), gives(s)] {
            if b != 0 && !bits.contains(&b) {
                bits.push(b);
            }
        }
    }
    let small = |m: u16| bits.iter().enumerate().filter(|(_, b)| m & **b != 0).fold(0usize, |a, (i, _)| a | 1 << i);
    let (n, nm) = (legs.len(), 1usize << bits.len().min(8));
    let ns = 1usize << stops.len();
    let on_stop = |v: usize| stops.iter().position(|s| *s == v).map_or(0, |i| 1 << i);
    let gift: Vec<usize> = (0..n).map(|v| spots.get(v).map_or(0, |s| small(gives(s)))).collect();
    // Going on from a door is going through it.
    let gate: Vec<usize> = (0..n).map(|v| if v == start { 0 } else { spots.get(v).map_or(0, |s| small(needs(s))) }).collect();
    let need: Vec<Vec<usize>> = legs.iter().map(|l| l.iter().map(|x| small(x.need)).collect()).collect();
    let id = |v: usize, m: usize, s: usize| v + n * (m % nm + nm * s);
    let mut dist = vec![f32::MAX; n * nm * ns];
    let mut prev = vec![(u32::MAX, 0u16); dist.len()];
    let first = id(start, small(have) | gift[start], on_stop(start));
    dist[first] = 0.0;
    let mut heap = BinaryHeap::from([(std::cmp::Reverse(0u32), first)]);
    while let Some((std::cmp::Reverse(d), i)) = heap.pop() {
        if d as f32 / 100.0 > dist[i] + 0.02 {
            continue;
        }
        let (v, m, s) = (i % n, i / n % nm, i / n / nm);
        if s == ns - 1 {
            let mut out = Vec::new();
            let mut at = i;
            while prev[at].0 != u32::MAX {
                out.push((at % n, prev[at].1 as usize));
                at = prev[at].0 as usize;
            }
            out.reverse();
            return Some(out);
        }
        if gate[v] & !m != 0 {
            continue;
        }
        for (k, l) in legs[v].iter().enumerate() {
            if need[v][k] & !m != 0 {
                continue;
            }
            let j = id(l.to, m | gift[l.to], s | on_stop(l.to));
            // (A little for each place gone by, so a straight way isn't told in pieces.)
            let nd = dist[i] + l.m + 1.0;
            if nd + 1e-3 < dist[j] {
                dist[j] = nd;
                prev[j] = (i as u32, k as u16);
                heap.push((std::cmp::Reverse((nd * 100.0) as u32), j));
            }
        }
    }
    None
}

/// The run, or None when no stop can be reached at all. `me`: where you are on this map.
pub fn plan(m: &Map, kit: &Kit, me: Option<[f32; 3]>) -> Option<Plan> {
    let n = m.spots.len();
    let start = match kit.from {
        Some(f) if f < n => f,
        _ if me.is_some() => n,
        _ => entrance(m)?,
    };
    let mut legs: Vec<Vec<Leg>> = (0..=n).map(|_| Vec::new()).collect();
    let need = |g: &[usize]| g.iter().fold(0, |a, &k| a | needs(&m.spots[k]));
    for r in m.routes.iter().filter(|r| r.a < n && r.b < n) {
        for (a, b, back) in [(r.a, r.b, false), (r.b, r.a, true)] {
            legs[a].push(Leg { to: b, m: r.m, need: need(&r.gates), path: &r.path, gates: &r.gates, back });
        }
    }
    let mine: Vec<roommap::Route> = me.filter(|_| start == n).map_or(Vec::new(), |p| (0..n).filter(|&b| m.spots[b].kind != "ladder").filter_map(|b| roommap::way_from(m, p, b)).collect());
    legs[n].extend(mine.iter().map(|r| Leg { to: r.b, m: r.m, need: need(&r.gates), path: &r.path, gates: &r.gates, back: false }));
    // What can be walked to at all, every door open.
    let mut seen = vec![false; n + 1];
    let mut todo = vec![start];
    seen[start] = true;
    while let Some(v) = todo.pop() {
        for l in &legs[v] {
            if !std::mem::replace(&mut seen[l.to], true) {
                todo.push(l.to);
            }
        }
    }
    let (stops, cut_off): (Vec<usize>, Vec<usize>) = kit.stops.iter().copied().filter(|s| *s < n && *s != start).partition(|s| seen[*s]);
    let mut out = Plan { cut_off, ..Default::default() };
    if stops.is_empty() {
        return (!out.cut_off.is_empty()).then_some(out);
    }
    let mut held = kit.have;
    let way = match search(&legs, &m.spots, start, held, &stops) {
        Some(w) => w,
        None => {
            // Not with what there is here: the way as if it were, and what's missing.
            let w = search(&legs, &m.spots, start, u16::MAX, &stops)?;
            let mut got = held;
            let mut v = start;
            for &(to, k) in &w {
                let l = &legs[v][k];
                let door = if v != start && v < n { needs(&m.spots[v]) } else { 0 };
                let mut miss = (l.need | door) & !got;
                got |= miss;
                while miss != 0 {
                    let b = miss & miss.wrapping_neg();
                    miss ^= b;
                    out.lacking.push(thing(b));
                }
                got |= gives(&m.spots[to]);
                v = to;
            }
            w
        }
    };
    // What each place on the way will be wanted for further on.
    let wanted_after: Vec<u16> = {
        let mut from = vec![start];
        from.extend(way.iter().map(|w| w.0));
        let mut acc = 0;
        let mut v: Vec<u16> = (0..way.len()).rev().map(|i| {
            let was = acc;
            acc |= legs[from[i]][way[i].1].need | if i > 0 { needs(&m.spots[from[i]]) } else { 0 };
            was
        }).collect();
        v.reverse();
        // (Going on from a door that's a place on the way.)
        for i in 0..v.len() {
            if i + 1 < v.len() {
                v[i] |= needs(&m.spots[way[i].0]);
            }
        }
        v
    };
    // The relay doors gone through from there on: each keeps its fuse.
    let relays_after = |i: usize| {
        let mut doors: Vec<usize> = Vec::new();
        let mut v = way[i].0;
        for &(to, k) in &way[i + 1..] {
            let through = if v < n { Some(v) } else { None };
            for g in legs[v][k].gates.iter().copied().chain(through) {
                if m.spots[g].kind == "relaydoor" && !doors.contains(&g) {
                    doors.push(g);
                }
            }
            v = to;
        }
        doors.len()
    };
    let (mut v, mut since) = (start, 0.0);
    for (i, &(to, k)) in way.iter().enumerate() {
        let l = &legs[v][k];
        let mut gates: Vec<usize> = l.gates.to_vec();
        if l.back {
            gates.reverse();
        }
        if v != start && v < n && needs(&m.spots[v]) != 0 {
            gates.insert(0, v);
        }
        for g in gates {
            let s = &m.spots[g];
            let t = roommap::full_name(&m.spots, s);
            let t = if s.kind == "relaydoor" { format!("{t}: put a fuse in its relay") } else { format!("Through: {t}") };
            if out.steps.last().is_none_or(|x| x.0 != t) {
                out.steps.push((t, 0.0));
            }
        }
        let part: Vec<[f32; 3]> = if l.back { l.path.iter().rev().copied().collect() } else { l.path.to_vec() };
        out.path.extend(part.iter().skip(usize::from(!out.path.is_empty())));
        out.m += l.m;
        since += l.m;
        let s = &m.spots[to];
        let new = gives(s) & !held & wanted_after[i];
        let stop = stops.contains(&to) && !out.goes.contains(&to);
        if new != 0 || stop {
            let name = roommap::full_name(&m.spots, s);
            out.steps.push((match (new, stop) {
                (0, _) => name,
                (1, _) => {
                    let n = relays_after(i);
                    format!("Take {}{}", if n > 1 { format!("{n} fuses") } else { "a fuse".into() }, name.strip_prefix("Fuse").unwrap_or(""))
                }
                _ => format!("Print {}{}", thing(new), name.split_once(" - ").map_or(String::new(), |x| format!(" - {}", x.1))),
            }, since));
            since = 0.0;
            out.goes.push(to);
        }
        held |= gives(s);
        v = to;
    }
    out.m = out.m.round();
    // As many points as a panel takes.
    let mut off = 0.8;
    while out.path.len() > 200 {
        out.path = roommap::thin(&out.path, off);
        off *= 1.6;
    }
    Some(out)
}

/// Where people come in, when nothing says: the lift with the most to walk to.
fn entrance(m: &Map) -> Option<usize> {
    let ways = |i: usize| m.routes.iter().filter(|r| r.a == i || r.b == i).count();
    (0..m.spots.len()).filter(|&i| m.spots[i].kind == "lift").max_by_key(|&i| (ways(i), std::cmp::Reverse(i))).or_else(|| (0..m.spots.len()).filter(|&i| m.spots[i].kind == "room").max_by_key(|&i| ways(i)))
}

// ---------------------------------------------------------------- on the panels

/// Rows of the list (sheets.rs, list 5): what's pressed.
const HAVE: i16 = 10;
const FROM_ME: i16 = 40;
const SHOW: i16 = 41;
const CLEAR: i16 = 42;
const STOP: i16 = 1000;
const FROM: i16 = 2000;

fn kit_for(map: usize) -> Kit {
    let mut g = KIT.lock().expect("kit");
    if g.as_ref().is_none_or(|k| k.map != map) {
        *g = Some(Kit { map, ..Default::default() });
    }
    g.clone().expect("just set")
}

fn press(kit: &mut Kit, id: i16) {
    match id {
        FROM_ME => kit.from = None,
        CLEAR => *kit = Kit { map: kit.map, ..Default::default() },
        _ if id >= FROM => kit.from = Some((id - FROM) as usize),
        _ if id >= STOP => {
            let s = (id - STOP) as usize;
            match kit.stops.iter().position(|x| *x == s) {
                Some(i) => {
                    kit.stops.remove(i);
                }
                None if kit.stops.len() < MOST => kit.stops.push(s),
                None => {}
            }
        }
        _ if (HAVE..HAVE + 16).contains(&id) => kit.have ^= 1 << (id - HAVE),
        _ => {}
    }
}

fn lines(m: &Map, kit: &Kit, me: Option<[f32; 3]>) -> String {
    let p = roommap::plain;
    let mut o = "T\tPlan a route\n".to_owned();
    let run = plan(m, kit, me);
    if let Some(r) = &run {
        if !r.steps.is_empty() {
            o += &format!("H\tThe way\t{:.0} m, about {} min at a run\n", r.m, ((r.m / RUN / 60.0).round() as i32).max(1));
            if !r.lacking.is_empty() {
                o += &format!("N\tYou'd still need {}, and there's no way here to one from where you start.\n", r.lacking.join(" and "));
            }
            for (i, (t, d)) in r.steps.iter().enumerate() {
                o += &format!("I\t-1\t0\t{}. {}\t{}\n", i + 1, p(t), if *d > 0.0 { format!("{d:.0} m") } else { String::new() });
            }
            o += &format!("I\t{SHOW}\t3\tShow it on the map\t\n");
        }
        for s in &r.cut_off {
            o += &format!("N\tNo way on foot found to {}: a lift or a vent may lead there.\n", p(&roommap::full_name(&m.spots, &m.spots[*s])));
        }
    } else if kit.stops.is_empty() {
        o += "N\tTick where you want to go, and what you already have. StarScreen finds the shortest way that opens every door on it.\n";
    } else {
        o += "N\tNo way found.\n";
    }
    let tick = |on: bool| if on { 1 } else { 2 };
    let want = m.spots.iter().fold(0, |a, s| a | needs(s));
    if want != 0 {
        o += "H\tI already have\t\n";
        for b in (1..16).chain([0]) {
            if want >> b & 1 != 0 {
                o += &format!("I\t{}\t{}\t{}\t\n", HAVE + b, tick(kit.have >> b & 1 != 0), match b as u32 { 0 => "Fuses, one for each relay door".into(), n if n > u32::from(roommap::VAULT) => format!("Vault {} card", n - u32::from(roommap::VAULT)), n => format!("Level {n} card") });
            }
        }
    }
    o += "H\tStart from\t\n";
    let start = kit.from.or(if me.is_some() { None } else { entrance(m) });
    if me.is_some() {
        o += &format!("I\t{FROM_ME}\t{}\tWhere I am\t\n", tick(start.is_none()));
    }
    let of = |kinds: &[&str]| -> Vec<usize> { kinds.iter().flat_map(|k| (0..m.spots.len()).filter(move |&i| m.spots[i].kind == *k)).collect() };
    let mut starts = of(&["lift"]);
    if let Some(s) = start.filter(|s| !starts.contains(s)) {
        starts.push(s);
    }
    for i in starts {
        o += &format!("I\t{}\t{}\t{}\t\n", FROM + i as i16, tick(start == Some(i)), p(&roommap::full_name(&m.spots, &m.spots[i])));
    }
    o += &format!("H\tWhere to\t{} of {MOST}\n", kit.stops.len());
    // (A vault's door is where you're going, not just something in the way.)
    let vaults = (0..m.spots.len()).filter(|&i| m.spots[i].kind == "carddoor" && m.spots[i].level > roommap::VAULT);
    for i in vaults.chain(of(&["reward", "boards", "control", "safe", "printer", "card", "shop", "relay", "room", "lift"])) {
        o += &format!("I\t{}\t{}\t{}\t\n", STOP + i as i16, tick(kit.stops.contains(&i)), p(&roommap::full_name(&m.spots, &m.spots[i])));
    }
    if !kit.stops.is_empty() || kit.have != 0 || kit.from.is_some() {
        o += &format!("I\t{CLEAR}\t2\tStart over\t\n");
    }
    if m.spots.iter().any(|s| s.kind == "card" && s.level == 0) {
        o += "N\tThe files don't say which card this map's printers make, so a route here can't count on them.\n";
    }
    o + "N\tWorked out from the game's files: which relay opens which door isn't in them.\n"
}

/// The panel's list 5: op 0 shows it for map `arg`, op 1 presses row `arg`.
pub fn for_panel(dir: &Path, op: u8, arg: i16) -> String {
    let busy = "N\tThe map is still being drawn. Try again in a moment.\n".to_owned();
    let Ok(_work) = roommap::WORK.try_lock() else { return busy };
    let map = match usize::try_from(arg) {
        Ok(a) if op == 0 => a,
        _ => match KIT.lock().expect("kit").as_ref() {
            Some(k) => k.map,
            None => return "N\tChoose a map first, with Places.\n".into(),
        },
    };
    let look = || -> anyhow::Result<String> {
        let (p4k, maps) = roommap::listed(dir)?;
        let e = maps.get(map).ok_or_else(|| anyhow::anyhow!("no map {map}"))?;
        let m = roommap::one(dir, &p4k, e)?;
        let me = roommap::you(dir, &p4k, &maps).filter(|y| y.map == map && y.age_s < 1800).map(|y| y.pos);
        let mut kit = kit_for(map);
        if op == 1 {
            press(&mut kit, arg);
            *KIT.lock().expect("kit") = Some(kit.clone());
        }
        Ok(lines(&m, &kit, me))
    };
    look().unwrap_or_else(|e| format!("N\t{}\n", roommap::plain(&e.to_string())))
}

/// The run on the map (roommap.rs's lines, asked for with a = -3).
pub fn on_map(m: &Map, map: usize, me: Option<[f32; 3]>) -> String {
    let kit = kit_for(map);
    let Some(r) = plan(m, &kit, me).filter(|r| r.path.len() > 1) else { return String::new() };
    let last = r.goes.last().map_or(String::new(), |g| roommap::plain(&roommap::full_name(&m.spots, &m.spots[*g])));
    let what = if r.lacking.is_empty() { format!("{} step{}", r.steps.len(), if r.steps.len() == 1 { "" } else { "s" }) } else { format!("still needs {}", r.lacking.join(" and ")) };
    let mut o = format!("R\t-3\t-3\tYour route\t{last}\t{:.0} m on foot, {what}\n", r.m);
    for g in &r.goes {
        o += &format!("G\t{g}\n");
    }
    for p in &r.path {
        o += &format!("P\t{:.1}\t{:.1}\t{}\n", p[0], p[1], roommap::deck_at(m, p[2]));
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roommap::Route;

    fn spot(kind: &str, level: u8, name: &str, x: f32) -> Spot {
        Spot { kind: kind.into(), level, name: name.into(), pos: [x, 0.0, 0.0], deck: 0 }
    }
    /// A corridor: lift 0 m, card printer 10 m the other way, a level 1 door at 20, the safe at 30;
    /// a fuse at 25 behind the door, a relay door at 40 and the reward at 50.
    fn corridor() -> Map {
        let spots = vec![spot("lift", 0, "In", 0.0), spot("card", 1, "", -10.0), spot("carddoor", 1, "", 20.0), spot("safe", 0, "", 30.0), spot("fuse", 0, "", 25.0), spot("relaydoor", 0, "", 40.0), spot("reward", 0, "", 50.0), spot("room", 0, "Far off", 500.0)];
        let mut routes = Vec::new();
        for a in 0..7 {
            for b in a + 1..7 {
                let (x, y) = (spots[a].pos[0], spots[b].pos[0]);
                let mut gates: Vec<usize> = [2usize, 5].into_iter().filter(|&g| g != a && g != b && spots[g].pos[0] > x.min(y) && spots[g].pos[0] < x.max(y)).collect();
                if x > y {
                    gates.reverse();
                }
                routes.push(Route { a, b, m: (x - y).abs(), path: vec![spots[a].pos, spots[b].pos], gates });
            }
        }
        Map { version: 1, spots, routes, ..Default::default() }
    }
    fn told(p: &Plan) -> Vec<String> {
        p.steps.iter().map(|s| s.0.replace(" - Far off", "")).collect()
    }

    #[test]
    fn it_fetches_what_the_doors_want() {
        let m = corridor();
        let kit = |have, stops: &[usize]| Kit { have, stops: stops.to_vec(), ..Default::default() };
        let p = plan(&m, &kit(0, &[3]), None).unwrap();
        assert_eq!(told(&p), ["Print a level 1 card", "Through: Card door, level 1", "Safe"]);
        assert_eq!((p.m, p.goes.clone()), (50.0, vec![1, 3]));
        // With the card in hand it goes straight there.
        let p = plan(&m, &kit(2, &[3]), None).unwrap();
        assert_eq!((told(&p), p.m), (vec!["Through: Card door, level 1".to_owned(), "Safe".into()], 30.0));
        // Two stops, asked for in the wrong order, with a fuse on the way.
        let p = plan(&m, &kit(2, &[6, 3]), None).unwrap();
        assert_eq!(told(&p), ["Through: Card door, level 1", "Take a fuse", "Safe", "Relay door: put a fuse in its relay", "Reward terminal"]);
        assert_eq!((p.m, p.path.first().unwrap()[0], p.path.last().unwrap()[0]), (50.0, 0.0, 50.0));
        // From where you stand, past the door already.
        let p = plan(&m, &kit(0, &[3]), Some([27.0, 1.0, 0.0])).unwrap();
        assert_eq!((told(&p), p.steps.len()), (vec!["Safe".to_owned()], 1));
    }

    #[test]
    fn a_fuse_for_each_relay_door() {
        let mut m = corridor();
        m.spots[2] = spot("relaydoor", 0, "", 20.0);   // two of them now, the fuse at the far end
        m.spots[4].pos[0] = -20.0;
        for r in &mut m.routes {
            r.m = if r.a == 4 || r.b == 4 { (m.spots[r.a].pos[0] - m.spots[r.b].pos[0]).abs() } else { r.m };
            let (x, y) = (m.spots[r.a].pos[0], m.spots[r.b].pos[0]);
            r.gates = [2usize, 5].into_iter().filter(|&g| g != r.a && g != r.b && m.spots[g].pos[0] > x.min(y) && m.spots[g].pos[0] < x.max(y)).collect();
        }
        let p = plan(&m, &Kit { stops: vec![6], ..Default::default() }, None).unwrap();
        assert_eq!(p.steps[0].0.replace(" - Far off", ""), "Take 2 fuses");
        m.spots[1].level = 12;
        assert_eq!(thing(gives(&m.spots[1])), "the vault 2 card");
    }

    #[test]
    fn it_says_what_it_cannot_do() {
        let mut m = corridor();
        let kit = Kit { stops: vec![3, 7], ..Default::default() };
        m.spots[1].kind = "shop".into();
        let p = plan(&m, &kit, None).unwrap();
        assert_eq!((p.lacking.clone(), p.cut_off.clone()), (vec!["a level 1 card".to_owned()], vec![7]));
        assert_eq!(p.m, 30.0);
        let t = lines(&m, &kit, None);
        assert!(t.starts_with("T\tPlan a route\nH\tThe way\t30 m, about 1 min at a run\nN\tYou'd still need a level 1 card"), "{t}");
        assert!(t.contains("No way on foot found to Far off") && t.contains("I\t11\t2\tLevel 1 card\t\nI\t10\t2\tFuses, one for each relay door\t\nH\tStart from\t\nI\t2000\t1\tLift: In"), "{t}");
        assert!(plan(&m, &Kit::default(), None).is_none());
    }

    #[test]
    fn rows_are_pressed() {
        let mut k = Kit { map: 2, ..Default::default() };
        for id in [HAVE, HAVE + 2, STOP + 3, STOP + 4, STOP + 3, FROM + 1] {
            press(&mut k, id);
        }
        assert_eq!(k, Kit { map: 2, have: 5, from: Some(1), stops: vec![4] });
        press(&mut k, FROM_ME);
        assert_eq!(k.from, None);
        press(&mut k, CLEAR);
        assert_eq!(k, Kit { map: 2, ..Default::default() });
    }

    /// Development: MAPS=folder of map files: a run to everything on each, and how long it takes to find.
    #[test]
    #[ignore]
    fn real_runs() {
        for f in std::fs::read_dir(std::env::var("MAPS").unwrap()).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "json")) {
            let m: Map = serde_json::from_slice(&std::fs::read(f.path()).unwrap()).unwrap();
            println!("## {:?}, in by {:?}", f.file_name(), entrance(&m).map(|e| roommap::full_name(&m.spots, &m.spots[e])));
            let (mut ok, mut short, mut no) = (0, 0, 0);
            let t = std::time::Instant::now();
            let all: Vec<usize> = (0..m.spots.len()).filter(|&i| !["ladder", "fuse", "carddoor", "relaydoor"].contains(&m.spots[i].kind.as_str())).collect();
            for &s in &all {
                match plan(&m, &Kit { stops: vec![s], ..Default::default() }, None) {
                    Some(p) if !p.steps.is_empty() && p.lacking.is_empty() => {
                        ok += 1;
                        if p.steps.len() > 2 {
                            println!("  {:.0} m: {}", p.m, told(&p).join(" > "));
                        }
                    }
                    Some(p) if !p.steps.is_empty() => {
                        short += 1;
                        println!("  LACKS {:?} for {}", p.lacking, roommap::full_name(&m.spots, &m.spots[s]));
                    }
                    _ => no += 1,
                }
            }
            println!("  {ok} reached, {short} lacking, {no} cut off, {:?} each", t.elapsed() / all.len().max(1) as u32);
            let five: Vec<usize> = all.iter().copied().filter(|&s| plan(&m, &Kit { stops: vec![s], ..Default::default() }, None).is_some_and(|p| p.cut_off.is_empty())).step_by(3).take(5).collect();
            let t = std::time::Instant::now();
            if let Some(p) = plan(&m, &Kit { stops: five, ..Default::default() }, None) {
                println!("  five stops in {:?}: {:.0} m, {} points: {}", t.elapsed(), p.m, p.path.len(), told(&p).join(" > "));
            }
        }
    }
}
