//! Evening planner: tonight's stops (places, the tracked contract, trade runs) joined into one
//! route, with the time and quantum fuel each leg takes, a refuel warning when the fuel won't last,
//! and the route handed to Navigation one stop at a time.
//!
//! Times and fuel come from your own jumps: while you're in quantum, the game says how far is left,
//! how long until arrival and how much fuel you have, so each finished jump teaches StarScreen that
//! ship's drive (time = a fixed part for spool-up and slowing + distance ÷ speed; fuel per Gm), kept
//! in `qt_jumps.json`. Until a ship has jumped once, times are a rough guess and fuel isn't shown.
//! The plan itself is yours (`plan.json`) and stays in the app.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

/// A rough drive before StarScreen has timed one of yours: m/s and seconds of spool and slowing.
const GUESS_SPEED: f64 = 1.5e8;
const GUESS_FIXED_S: f64 = 30.0;
const KEEP_JUMPS: usize = 20;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Stop {
    /// A Navigation place ("poi:12", "body:3"), or empty for a stop with no place (refuel at any station).
    #[serde(default)]
    pub key: String,
    pub name: String,
    /// What you do there ("Pick up cargo", the contract's title, "Sell Laranite").
    #[serde(default)]
    pub what: String,
    /// Minutes spent there.
    #[serde(default)]
    pub stay_min: f64,
    /// aUEC expected there (a trade run's profit from UEX), 0 if none.
    #[serde(default)]
    pub profit: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Plan {
    pub stops: Vec<Stop>,
    /// The stop Navigation is taking you to, while the route is running.
    #[serde(default)]
    pub active: Option<usize>,
}

/// One finished jump: metres, seconds, fuel used (0..1 of the tank).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Jump {
    pub m: f64,
    pub s: f64,
    #[serde(default)]
    pub fuel: f64,
}

/// A ship's drive, as learned: seconds = fixed + metres ÷ speed; fuel per Gm (None until known).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    pub speed: f64,
    pub fixed_s: f64,
    pub fuel_per_gm: Option<f64>,
    pub jumps: usize,
}

impl Drive {
    pub fn guess() -> Drive {
        Drive { speed: GUESS_SPEED, fixed_s: GUESS_FIXED_S, fuel_per_gm: None, jumps: 0 }
    }
    pub fn seconds(&self, m: f64) -> f64 {
        self.fixed_s + m / self.speed
    }
}

/// The drive from a ship's jumps: a straight-line fit of time against distance when the jumps
/// differ enough in length, else the fixed part guessed and the speed from them.
pub fn drive_from(jumps: &[Jump]) -> Drive {
    let js: Vec<&Jump> = jumps.iter().filter(|j| j.m > 1e6 && j.s > 1.0).collect();
    if js.is_empty() {
        return Drive::guess();
    }
    let n = js.len() as f64;
    let mx = js.iter().map(|j| j.m).sum::<f64>() / n;
    let my = js.iter().map(|j| j.s).sum::<f64>() / n;
    let sxx: f64 = js.iter().map(|j| (j.m - mx).powi(2)).sum();
    let sxy: f64 = js.iter().map(|j| (j.m - mx) * (j.s - my)).sum();
    let (mut fixed, mut speed) = (GUESS_FIXED_S.min(my * 0.5), 0.0);
    // Lengths at least 30% apart (relative spread) make a fit worth trusting.
    if js.len() >= 2 && sxx.sqrt() / mx > 0.3 && sxy > 0.0 {
        let slope = sxy / sxx;
        let a = my - slope * mx;
        if slope > 0.0 && (0.0..=180.0).contains(&a) {
            fixed = a;
            speed = 1.0 / slope;
        }
    }
    if speed <= 0.0 {
        let moving: f64 = js.iter().map(|j| (j.s - fixed).max(1.0)).sum();
        speed = js.iter().map(|j| j.m).sum::<f64>() / moving;
    }
    let fuel: Vec<f64> = js.iter().filter(|j| j.fuel > 0.0005).map(|j| j.fuel / (j.m / 1e9)).collect();
    let fuel_per_gm = (!fuel.is_empty()).then(|| fuel.iter().sum::<f64>() / fuel.len() as f64);
    Drive { speed, fixed_s: fixed, fuel_per_gm, jumps: js.len() }
}

/// What the app needs from the game, refreshed every tick.
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub ship: String,
    /// Quantum fuel left, 0..1.
    pub qt_fuel: Option<f64>,
    pub contract_title: String,
    pub contract_place: String,
    pub contract_minutes: Option<f64>,
    /// "Commodity|destination|margin per SCU|profit full hold|distance Gm"
    pub routes: Vec<String>,
    pub here: String,
}

pub static LIVE: Mutex<Option<Live>> = Mutex::new(None);
static STATE: Mutex<Option<State>> = Mutex::new(None);

struct State {
    dir: PathBuf,
    plan: Plan,
    jumps: HashMap<String, Vec<Jump>>,
    /// The jump under way: (ship, metres at the start, fuel at the start, when).
    jumping: Option<(String, f64, Option<f64>, Instant)>,
    last_remaining: f64,
}

fn plan_file(dir: &Path) -> PathBuf {
    dir.join("plan.json")
}
fn jumps_file(dir: &Path) -> PathBuf {
    dir.join("qt_jumps.json")
}

fn with<R>(dir: &Path, f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().expect("plan");
    if g.is_none() {
        let plan = std::fs::read(plan_file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let jumps = std::fs::read(jumps_file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        *g = Some(State { dir: dir.to_path_buf(), plan, jumps, jumping: None, last_remaining: 0.0 });
    }
    f(g.as_mut().expect("plan state"))
}

fn save_plan(s: &State) {
    if let Ok(b) = serde_json::to_vec_pretty(&s.plan) {
        let _ = std::fs::write(plan_file(&s.dir), b);
    }
}

fn str_of(snap: &Snapshot, i: u16) -> String {
    match snap.get(i) {
        Value::Str(s) => s.clone(),
        _ => String::new(),
    }
}
fn f_of(snap: &Snapshot, i: u16) -> Option<f64> {
    match snap.get(i) {
        Value::F32(v) if v.is_finite() => Some(*v as f64),
        _ => None,
    }
}

/// Every tick: learns from jumps, keeps what the app shows up to date, and moves a running route
/// on when Navigation says you've arrived. `arrived_at` is the destination you're at, if any.
/// Returns a destination for Navigation when the route moves on.
pub fn tick(dir: &Path, live: &Snapshot, snap: &Snapshot, arrived_at: Option<&str>) -> Option<String> {
    let ship = str_of(live, id::VEH_NAME);
    let qt_fuel = f_of(live, id::QT_FUEL).or_else(|| f_of(snap, id::QT_FUEL));
    let state = match live.get(id::QT_STATE) {
        Value::U8(v) => *v,
        _ => 0,
    };
    let remaining = f_of(live, id::QT_REMAINING);
    let minutes = match snap.get(id::CONTRACT_INFO) {
        Value::Str(s) => s.split('|').nth(2).and_then(|m| m.trim().parse::<f64>().ok()).filter(|m| *m > 0.0),
        _ => None,
    };
    let routes: Vec<String> = (0..6u16).map(|k| str_of(snap, id::ROUTE0 + k)).filter(|r| !r.is_empty()).collect();
    *LIVE.lock().expect("plan live") = Some(Live {
        ship: ship.clone(),
        qt_fuel,
        contract_title: str_of(snap, id::CONTRACT_TITLE),
        contract_place: str_of(snap, id::MSN_PLACE),
        contract_minutes: minutes,
        routes,
        here: crate::navigator::here_place().map(|(_, name)| name).unwrap_or_default(),
    });
    with(dir, |s| {
        // A jump: from the moment quantum travel starts until it stops.
        match (state, &s.jumping) {
            (4, None) => {
                if let (Some(m), false) = (remaining, ship.is_empty()) {
                    if m > 1e6 {
                        s.jumping = Some((ship.clone(), m, qt_fuel, Instant::now()));
                    }
                }
            }
            (4, Some(_)) => {}
            (_, Some((who, m0, f0, t0))) => {
                // Counted only when it ran to the end (not cut short far from the destination).
                if s.last_remaining < m0 * 0.05 + 50_000.0 {
                    let secs = t0.elapsed().as_secs_f64();
                    let fuel = match (f0, qt_fuel) {
                        (Some(a), Some(b)) if *a > b => *a - b,
                        _ => 0.0,
                    };
                    let list = s.jumps.entry(who.clone()).or_default();
                    list.push(Jump { m: *m0, s: secs, fuel });
                    if list.len() > KEEP_JUMPS {
                        list.remove(0);
                    }
                    tracing::info!("quantum jump learned for {who}: {:.1} Gm in {secs:.0} s, fuel {:.1}%", m0 / 1e9, fuel * 100.0);
                    if let Ok(b) = serde_json::to_vec(&s.jumps) {
                        let _ = std::fs::write(jumps_file(&s.dir), b);
                    }
                }
                s.jumping = None;
            }
            _ => {}
        }
        if let Some(m) = remaining {
            s.last_remaining = m;
        }
        // The running route: at the stop Navigation was taking you to, on to the next.
        let i = s.plan.active?;
        let here = s.plan.stops.get(i)?;
        if here.key.is_empty() || arrived_at != Some(here.key.as_str()) {
            return None;
        }
        let next = (i + 1..s.plan.stops.len()).find(|&k| !s.plan.stops[k].key.is_empty());
        s.plan.active = next;
        save_plan(s);
        next.map(|k| s.plan.stops[k].key.clone())
    })
}

pub fn drive_for(dir: &Path, ship: &str) -> Drive {
    let learned = with(dir, |s| s.jumps.get(ship).map(|j| drive_from(j)));
    match learned {
        Some(d) if d.jumps > 0 => d,
        _ => from_game_files(ship).unwrap_or_else(Drive::guess),
    }
}

/// Before any jump is timed: the ship's fitted quantum drive from the game's files (its top speed
/// and spool-up; the time to speed up and slow down is guessed). `jumps` stays 0.
fn from_game_files(ship: &str) -> Option<Drive> {
    let gd = crate::gamedata::current()?;
    let v = gd.vehicles.values().find(|v| !ship.is_empty() && v.name.eq_ignore_ascii_case(ship))?;
    let qd = v.slots.iter().filter_map(|(_, c)| gd.parts.get(c)).find(|p| p.kind == "QuantumDrive" && p.qd_speed > 0.0)?;
    // Most of a short jump is speeding up and slowing down: a rough 0.7 of top speed on average.
    Some(Drive { speed: qd.qd_speed * 0.7, fixed_s: qd.qd_spool + 15.0, fuel_per_gm: None, jumps: 0 })
}

/// Whether a ship's drive figures come from the game's files (no jump of yours timed yet).
pub fn from_files(dir: &Path, ship: &str) -> bool {
    let learned = with(dir, |s| s.jumps.get(ship).is_some_and(|j| !j.is_empty()));
    !learned && from_game_files(ship).is_some()
}

pub fn set_stops(dir: &Path, stops: Vec<Stop>) {
    with(dir, |s| {
        s.plan.stops = stops.into_iter().take(30).collect();
        if s.plan.active.is_some_and(|a| a >= s.plan.stops.len()) {
            s.plan.active = None;
        }
        save_plan(s);
    })
}

/// Starts the route at stop `from` (the first one with a place from there): its key, for Navigation.
pub fn start(dir: &Path, from: usize) -> Option<String> {
    with(dir, |s| {
        let k = (from..s.plan.stops.len()).find(|&k| !s.plan.stops[k].key.is_empty())?;
        s.plan.active = Some(k);
        save_plan(s);
        Some(s.plan.stops[k].key.clone())
    })
}

pub fn stop_route(dir: &Path) {
    with(dir, |s| {
        s.plan.active = None;
        save_plan(s);
    })
}

/// The plan worked out: each stop, the leg to it (distance, time, fuel), the whole trip, and a
/// refuel warning. `pos` gives a place's (system, position in metres).
pub fn worked(dir: &Path, pos: &dyn Fn(&str) -> Option<(String, [f64; 3])>) -> J {
    let live = LIVE.lock().expect("plan live").clone().unwrap_or_default();
    let drive = drive_for(dir, &live.ship);
    let plan = with(dir, |s| s.plan.clone());
    let mut rows = Vec::new();
    let mut prev: Option<(String, [f64; 3])> = None;
    let (mut total_s, mut total_fuel, mut profit) = (0.0, 0.0, 0.0);
    let mut fuel_known = drive.fuel_per_gm.is_some();
    let mut short_at: Option<usize> = None;
    for (i, st) in plan.stops.iter().enumerate() {
        let here = if st.key.is_empty() { None } else { pos(&st.key) };
        let mut leg = json!(null);
        if let (Some((sys0, p0)), Some((sys1, p1))) = (&prev, &here) {
            if sys0.eq_ignore_ascii_case(sys1) {
                let d = crate::navcore::dist(*p0, *p1);
                // Close by (same planet's surface, a short hop): flown, not jumped.
                let (secs, fuel) = if d < 2e6 { (d / 600.0 + 60.0, Some(0.0)) } else { (drive.seconds(d), drive.fuel_per_gm.map(|f| f * d / 1e9)) };
                total_s += secs;
                if let Some(f) = fuel {
                    total_fuel += f;
                }
                if short_at.is_none() && live.qt_fuel.is_some_and(|q| fuel_known && total_fuel > q) {
                    short_at = Some(i);
                }
                leg = json!({"m": d, "dist": crate::navcore::fmt_dist(d), "s": secs, "fuel": fuel, "jump": d >= 2e6});
            } else {
                // Another system: through a jump point, which StarScreen can't time.
                leg = json!({"other_system": true, "to": sys1});
                fuel_known = false;
            }
        }
        total_s += st.stay_min.max(0.0) * 60.0;
        profit += st.profit;
        rows.push(json!({"stop": st, "leg": leg, "found": here.is_some() || st.key.is_empty(), "active": plan.active == Some(i)}));
        if here.is_some() {
            prev = here;
        }
    }
    json!({
        "rows": rows,
        "total_s": total_s,
        "fuel_used": if fuel_known { Some(total_fuel) } else { None },
        "fuel_now": live.qt_fuel,
        "refuel_before": short_at,
        "profit": profit,
        "ship": live.ship,
        "drive": {"jumps": drive.jumps, "speed": drive.speed, "fixed_s": drive.fixed_s, "fuel_per_gm": drive.fuel_per_gm, "files": from_files(dir, &live.ship)},
        "running": plan.active.is_some(),
        "suggest": {
            "contract": if live.contract_title.is_empty() { J::Null } else { json!({"title": live.contract_title, "place": live.contract_place, "minutes": live.contract_minutes}) },
            "routes": live.routes,
            "here": live.here,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_a_drive_from_jumps() {
        // 30 s fixed, 2e8 m/s: 10 Gm in 80 s, 40 Gm in 230 s.
        let js = [Jump { m: 10e9, s: 80.0, fuel: 0.02 }, Jump { m: 40e9, s: 230.0, fuel: 0.08 }];
        let d = drive_from(&js);
        assert!((d.speed - 2e8).abs() / 2e8 < 0.01, "{d:?}");
        assert!((d.fixed_s - 30.0).abs() < 1.0);
        assert!((d.fuel_per_gm.unwrap() - 0.002).abs() < 1e-6);
        // One jump: the fixed part is guessed, the speed comes from it.
        let one = drive_from(&js[..1]);
        assert!(one.speed > 1e8 && one.jumps == 1);
        assert_eq!(drive_from(&[]).jumps, 0);
    }

    #[test]
    fn works_out_legs_and_refuel() {
        let dir = std::env::temp_dir().join(format!("ss-plan-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        *STATE.lock().unwrap() = None;
        let _ = std::fs::remove_file(plan_file(&dir));
        let _ = std::fs::remove_file(jumps_file(&dir));
        set_stops(&dir, vec![
            Stop { key: "body:1".into(), name: "A".into(), stay_min: 10.0, ..Default::default() },
            Stop { key: "body:2".into(), name: "B".into(), stay_min: 5.0, profit: 1000.0, ..Default::default() },
        ]);
        let pos = |k: &str| match k {
            "body:1" => Some(("Stanton".to_owned(), [0.0, 0.0, 0.0])),
            "body:2" => Some(("Stanton".to_owned(), [15e9, 0.0, 0.0])),
            _ => None,
        };
        let w = worked(&dir, &pos);
        assert_eq!(w["rows"].as_array().unwrap().len(), 2);
        // 15 min of stops + 30 s + 15e9 / 1.5e8 = 100 s.
        let t = w["total_s"].as_f64().unwrap();
        assert!((t - (900.0 + 130.0)).abs() < 1.0, "{t}");
        assert!(w["fuel_used"].is_null(), "no fuel figure before a jump has been timed");
        assert_eq!(w["profit"].as_f64(), Some(1000.0));
        assert_eq!(start(&dir, 0).as_deref(), Some("body:1"));
        *STATE.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
