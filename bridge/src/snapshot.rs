//! Turns one telemetry frame (plus the latched contract) into StarScreen field values.

use std::collections::HashMap;

use sc_telemetry_client::TrackedContract;
use sc_telemetry_proto::v1::{Availability, TelemetryStreamResponse};

use crate::fields_gen::{id, FIELDS};
use crate::wire::Value;

/// Every field's current value, in `FIELDS` order.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub values: Vec<Value>,
}

impl Snapshot {
    pub fn empty() -> Self {
        Self { values: vec![Value::Absent; FIELDS.len()] }
    }

    /// Sets a field the bridge adds itself (not from the game's frame).
    pub fn put(&mut self, field: u16, value: Value) {
        if let Some(i) = index_of(field) {
            self.values[i] = value;
        }
    }

    #[allow(dead_code)]
    pub fn get(&self, field: u16) -> &Value {
        &self.values[index_of(field).expect("known field")]
    }
}

fn index_map() -> &'static HashMap<u16, usize> {
    use std::sync::OnceLock;
    static MAP: OnceLock<HashMap<u16, usize>> = OnceLock::new();
    MAP.get_or_init(|| FIELDS.iter().enumerate().map(|(i, f)| (f.0, i)).collect())
}

pub fn index_of(field: u16) -> Option<usize> {
    index_map().get(&field).copied()
}

struct Builder {
    snap: Snapshot,
}

impl Builder {
    fn set(&mut self, field: u16, value: Value) {
        let i = index_of(field).unwrap_or_else(|| panic!("field 0x{field:04X} is not in fields.def"));
        self.snap.values[i] = value;
    }
    fn f(&mut self, field: u16, v: f32) {
        self.set(field, Value::F32(v));
    }
    fn of(&mut self, field: u16, v: Option<f32>) {
        self.set(field, v.map_or(Value::Absent, Value::F32));
    }
    fn b(&mut self, field: u16, v: bool) {
        self.set(field, Value::Bool(v));
    }
    fn e(&mut self, field: u16, v: i32) {
        self.set(field, Value::U8(v.clamp(0, 255) as u8));
    }
    fn i(&mut self, field: u16, v: i32) {
        self.set(field, Value::I32(v));
    }
    fn s(&mut self, field: u16, v: &str) {
        self.set(field, if v.is_empty() { Value::Absent } else { Value::Str(plain_text(v)) });
    }
    /// IFCS tri-state: 1 not installed, 2 off, 3 on.
    fn tri(&mut self, field: u16, a: Option<&Availability>) {
        let v = match a {
            None => Value::Absent,
            Some(a) if !a.enabled => Value::U8(1),
            Some(a) => Value::U8(if a.active { 3 } else { 2 }),
        };
        self.set(field, v);
    }
}

/// Known ship-maker codes, as the game prefixes its vehicle class names.
const MAKER_CODES: &[&str] = &[
    "AEGS", "ANVL", "XNAA", "ARGO", "BANU", "CNOU", "CRUS", "DRAK", "ESPR", "GAMA", "GLSN", "GREY", "GRIN", "KRIG",
    "MRAI", "MISC", "ORIG", "RSI", "TMBL", "VNCL",
];

/// Maker words to codes, for when the class prefix is unknown.
const MAKER_WORDS: &[(&str, &str)] = &[
    ("AEGIS", "AEGS"),
    ("ANVIL", "ANVL"),
    ("AOPOA", "XNAA"),
    ("ARGO", "ARGO"),
    ("BANU", "BANU"),
    ("CONSOLIDATED", "CNOU"),
    ("CRUSADER", "CRUS"),
    ("DRAKE", "DRAK"),
    ("ESPERIA", "ESPR"),
    ("GATAC", "GAMA"),
    ("GREYCAT", "GRIN"),
    ("GREY'S", "GLSN"),
    ("GREYS", "GLSN"),
    ("KRUGER", "KRIG"),
    ("MIRAI", "MRAI"),
    ("MISC", "MISC"),
    ("MUSASHI", "MISC"),
    ("ORIGIN", "ORIG"),
    ("ROBERTS", "RSI"),
    ("RSI", "RSI"),
    ("TUMBRIL", "TMBL"),
    ("VANDUUL", "VNCL"),
];

/// The maker code for a vehicle: the class-name prefix when it's a known code, else the maker's
/// first word, else empty.
pub fn maker_code(class_name: &str, manufacturer: &str) -> String {
    let prefix = class_name.split('_').next().unwrap_or("").to_ascii_uppercase();
    if MAKER_CODES.contains(&prefix.as_str()) {
        return prefix;
    }
    let word = manufacturer.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
    MAKER_WORDS
        .iter()
        .find(|(w, _)| *w == word)
        .map(|(_, c)| (*c).to_owned())
        .unwrap_or_default()
}

/// A ship's bed is a seat to the game ("RSI_Zeus_SCItem_Seat_Bed_Upper_Right"): seated, in the
/// vehicle, crew. Nobody works the ship from there, so the panels are told you're on foot.
pub fn out_of_bed(s: &mut Snapshot) {
    let bed = matches!(s.get(id::SEAT), Value::Str(v) if v.to_lowercase().split(['_', ' ', '-']).any(|p| matches!(p, "bed" | "beds" | "medbed" | "bunk" | "bunkbed" | "hammock")));
    if bed {
        s.put(id::LOCOMOTION, Value::U8(1));
        s.put(id::CREW_ROLE, Value::Absent);
    }
}

/// The game's own record names (the same in every language) of where you are, innermost first, and
/// of where a jump goes. The panels get the names; these find a place in the game's files.
pub static PLACE_IDS: std::sync::Mutex<(Vec<String>, String)> = std::sync::Mutex::new((Vec::new(), String::new()));

/// Builds the snapshot. `contract` is the latched tracked contract (details arrive once per revision).
pub fn build(frame: &TelemetryStreamResponse, contract: Option<&TrackedContract>) -> Snapshot {
    let mut b = Builder { snap: Snapshot::empty() };

    // Game session and debug.
    if let Some(game) = &frame.game {
        b.e(id::GAME_STATE, game.state);
        b.b(id::MENU_OPEN, game.menu_open);
        b.s(id::GAME_MODE, &game.game_mode);
        if let Some(d) = &game.debug {
            b.f(id::DBG_FPS, d.fps);
            b.f(id::DBG_FRAME_MS, d.frame_time_ms);
            b.of(id::DBG_GPU_MS, d.gpu_ms);
            b.f(id::DBG_MAIN_MS, d.main_thread_ms);
            b.f(id::DBG_RENDER_MS, d.render_thread_ms);
            if let Some(n) = &d.network {
                b.f(id::DBG_PING_MS, n.ping_ms);
                b.f(id::DBG_LOSS_PCT, n.packet_loss_percent);
            }
            if let Some(s) = &d.server {
                b.f(id::DBG_SERVER_FPS, s.fps);
            }
            if let Some(v) = &d.vram {
                b.i(id::DBG_VRAM_USED, v.used_mb as i32);
                b.i(id::DBG_VRAM_BUDGET, v.budget_mb as i32);
            }
            b.s(id::DBG_SHARD, d.shard_name.as_deref().unwrap_or(""));
            b.set(id::DBG_UNIVERSE_MS, Value::I64(d.universe_time_unix_ms));
        }
    }
    if let Some(h) = &frame.header {
        b.set(id::GAME_TIME_MS, Value::I64(h.game_time_unix_ms));
    }

    // Vehicle.
    let vehicle = frame.vehicle.as_ref().and_then(|v| v.state.as_ref());
    b.b(id::VEH_PRESENT, vehicle.is_some());
    if let Some(v) = vehicle {
        b.s(id::VEH_NAME, &v.name);
        b.s(id::VEH_CLASS, &v.class_name);
        b.s(id::VEH_MAKER, &v.manufacturer);
        b.s(id::VEH_MAKER_CODE, &maker_code(&v.class_name, &v.manufacturer));
        b.e(id::VEH_TYPE, v.r#type);
        b.b(id::LIGHTS, v.lights_enabled);
        if let Some(d) = &v.doors {
            b.e(id::DOOR_OPEN, d.open_state);
            b.e(id::DOOR_LOCK, d.lock_state);
        }
        b.of(id::HULL, v.health);
        if let Some(m) = &v.master_mode {
            b.e(id::MASTER_MODE, m.mode);
            b.b(id::MM_SPOOLED, m.spooled);
        }
        if let Some(f) = &v.flight {
            if let Some(s) = &f.state {
                b.b(id::LANDED, s.is_landed);
                if let Some(g) = s.gear {
                    b.e(id::GEAR, g);
                }
                if let Some(g) = s.vtol {
                    b.e(id::VTOL, g);
                }
                if let Some(g) = s.transformation {
                    b.e(id::TRANSFORM, g);
                }
            }
            if let Some(i) = &f.instruments {
                b.f(id::SPEED, i.speed);
                b.f(id::H2_FUEL, i.hydrogen_fuel);
                b.of(id::QT_FUEL, i.quantum_fuel);
                if let Some(g) = &i.g_meter {
                    b.f(id::G_CUR, g.current);
                    b.f(id::G_PEAK, g.max);
                }
                if let Some(boost) = &i.boost {
                    b.b(id::BOOST_ENGAGED, boost.engaged);
                    b.f(id::BOOST_OUTPUT, boost.output);
                    b.f(id::BOOST_RESERVE, boost.reserves);
                    b.b(id::BOOST_CRITICAL, boost.critical);
                }
                b.of(id::ALTITUDE, i.altitude);
                b.f(id::RADAR_ALT, i.radar_altitude);
                b.f(id::VSI, i.vertical_speed_indicator);
                b.f(id::ATMO, i.atmospheric_density);
                b.f(id::HEADING, i.heading);
            }
            if let Some(s) = &f.settings {
                b.tri(id::IFCS_COUPLED, s.ifcs_coupled.as_ref());
                b.tri(id::IFCS_ESP, s.ifcs_esp.as_ref());
                b.tri(id::IFCS_GRAVCOMP, s.ifcs_gravity_compensation.as_ref());
                b.tri(id::IFCS_GSAFE, s.ifcs_g_safe.as_ref());
                b.tri(id::IFCS_CRUISE, s.ifcs_cruise_mode.as_ref());
                b.tri(id::IFCS_LIMITER, s.ifcs_speed_limiter.as_ref());
                b.tri(id::IFCS_PROX, s.ifcs_proximity_assist.as_ref());
                b.tri(id::IFCS_PROX_LAND, s.ifcs_proximity_assist_landing.as_ref());
                b.tri(id::IFCS_STABILITY, s.ifcs_stability.as_ref());
                b.tri(id::IFCS_CORE, s.ifcs_core.as_ref());
                b.tri(id::IFCS_WIND, s.ifcs_wind_compensation.as_ref());
                b.tri(id::IFCS_COMMAND, s.ifcs_command_behaviour.as_ref());
                b.b(id::LIGHT_AMP, s.flight_light_amplification);
                b.b(id::ADV_HUD_SCM, s.advanced_hud_enabled_scm);
                b.b(id::ADV_HUD_NAV, s.advanced_hud_enabled_nav);
            }
        }
        if let Some(p) = &v.power {
            b.b(id::PWR_PLANTS, p.powerplants);
            b.b(id::PWR_ENGINES, p.engines);
            b.b(id::PWR_WEAPONS, p.weapons);
            b.b(id::PWR_COOLERS, p.coolers);
            b.b(id::PWR_LIFE, p.life_support);
            b.b(id::PWR_GRAVITY, p.gravity_generators);
            b.b(id::PWR_SENSORS, p.sensors);
            b.b(id::PWR_SHIELD_GEN, p.shield_generators);
            b.b(id::PWR_SHIELD_EMIT, p.shield_emitters);
        }
        if let Some(a) = &v.annunciators {
            b.e(id::ANN_PWR, a.pwr);
            b.e(id::ANN_WPN, a.wpn);
            b.e(id::ANN_THR, a.thr);
            b.e(id::ANN_SHLD, a.shld);
            b.e(id::ANN_COOL, a.cool);
            b.e(id::ANN_QDRV, a.qdrv);
            b.e(id::ANN_RADR, a.radr);
            b.e(id::ANN_PROX, a.prox);
            b.e(id::ANN_HIT, a.hit);
            b.e(id::ANN_MISL, a.misl);
        }
        if let Some(s) = &v.shields {
            b.f(id::SHIELD_LEVEL, s.level);
            b.set(id::SHIELD_FACES, Value::F32x4(s.faces.iter().take(4).copied().collect()));
        }
        if let Some(q) = &v.quantum_travel {
            b.e(id::QT_STATE, q.state);
            b.f(id::QT_SPOOL, q.spool_ratio);
            b.f(id::QT_CALIB, q.calibration_ratio);
            PLACE_IDS.lock().expect("place ids").1 = q.destination.as_ref().map_or(String::new(), |d| d.id.clone());
            b.s(id::QT_DEST, q.destination.as_ref().map_or("", |d| d.display_name.as_str()));
            b.of(id::QT_ETA, q.eta_seconds);
            b.of(id::QT_REMAINING, q.remaining_distance_m.map(|m| m as f32));
        }
    }

    // Weapons.
    b.b(id::WPN_PRESENT, frame.weapons.is_some());
    if let Some(w) = &frame.weapons {
        b.i(id::WPN_PRESET_IDX, w.preset_index as i32);
        b.s(id::WPN_PRESET, &w.preset_name);
        let count = |f: fn(&sc_telemetry_proto::v1::WeaponState) -> bool| w.weapons.iter().filter(|x| f(x)).count() as i32;
        b.i(id::WPN_COUNT, w.weapons.len() as i32);
        b.i(id::WPN_READY, count(|x| x.ready_to_fire));
        b.i(id::WPN_POWERED, count(|x| x.is_powered));
        b.i(id::WPN_IN_PRESET, count(|x| x.contained_in_preset));
        let cm = |t: i32| {
            let pods: Vec<_> = w.countermeasures.iter().filter(|c| c.r#type == t).collect();
            if pods.is_empty() { -1 } else { pods.iter().map(|c| c.amount as i32).sum() }
        };
        b.i(id::CM_DECOY, cm(1));
        b.i(id::CM_NOISE, cm(2));
        if let Some(s) = &w.settings {
            b.b(id::GIMBALS_LOCKED, s.gimbals_locked);
            b.b(id::STAGGERED, s.staggered_fire);
            b.b(id::LAG_PIPS, s.use_lag_pips);
            b.b(id::SINGLE_PIP, s.use_single_pips);
            b.b(id::FADING_PIPS, s.use_fading_pips);
            b.b(id::PRECISION_LINES, s.precision_lines);
            b.b(id::MAGNIFIED_UI, s.magnified_ui);
        }
        for (i, weapon) in w.weapons.iter().take(8).enumerate() {
            let i = i as u16;
            b.s(id::WPN0_NAME + i, &crate::weapons::display(&weapon.name));
            let flags = u8::from(weapon.is_powered) | (u8::from(weapon.ready_to_fire) << 1) | (u8::from(weapon.contained_in_preset) << 2);
            b.set(id::WPN0_FLAGS + i, Value::U8(flags));
        }
    }

    // Player character.
    let actor = frame.actor.as_ref();
    b.b(id::ACTOR_PRESENT, actor.is_some());
    if let Some(a) = actor {
        if let Some(s) = &a.state {
            b.e(id::LOCOMOTION, s.locomotion);
            b.e(id::CREW_ROLE, s.crew_role);
            b.s(id::SEAT, &s.seat_name);
            b.set(id::UEC, Value::I64(s.uec_balance));
            if let Some(m) = s.operator_mode {
                b.e(id::OP_MODE, m);
            }
            b.i(id::CRIMESTAT, s.crime_stat as i32);
            b.s(id::PLAYER, &s.player_name);
            if let Some(loc) = &s.location {
                let h = &loc.hierarchy;
                // From the place outwards; not the system or star.
                PLACE_IDS.lock().expect("place ids").0 = h.iter().skip(2).rev().map(|l| l.id.clone()).collect();
                // Outermost first: system, its star, planet, moon, place (CIG's SDK comment, and
                // the star level seen in 5.0 captures). Deep space has the system alone.
                if let Some(first) = h.first() {
                    let sys = first.display_name.trim_end_matches(" System");
                    b.s(id::LOC_SYSTEM, sys);
                }
                b.set(id::LOC_DEPTH, Value::U8(h.len().min(255) as u8));
                let lvl = |i: usize| h.get(i).map_or("", |l| l.display_name.as_str());
                b.s(id::LOC_L2, lvl(2));
                b.s(id::LOC_L3, lvl(3));
                b.s(id::LOC_L4, lvl(4));
                b.s(id::LOC_L5, lvl(5));
                // The body is the level above the place; with only a planet level, that level.
                let body = match h.len() { 0..=2 => "", 3 => lvl(2), n => lvl(n - 2) };
                let place = if h.len() >= 4 { lvl(h.len() - 1) } else { "" };
                b.s(id::LOC_BODY, body);
                b.s(id::LOC_PLACE, place);
                b.s(id::JURISDICTION, loc.jurisdiction.as_ref().map_or("", |j| j.display_name.as_str()));
                b.b(id::ARMISTICE, loc.armistice_zone);
            }
        }
        if let Some(v) = &a.vitals {
            let ratio = |g: &Option<sc_telemetry_proto::v1::Gauge>| {
                g.as_ref().filter(|g| g.max > 0.0).map(|g| (g.current / g.max).clamp(0.0, 1.0))
            };
            b.of(id::HP, ratio(&v.health));
            b.of(id::O2, ratio(&v.oxygen));
            b.of(id::HUNGER, ratio(&v.hunger));
            b.of(id::THIRST, ratio(&v.thirst));
            b.of(id::BODY_TEMP, v.body_temperature.as_ref().map(|g| g.current));
            b.f(id::HEART_RATE, v.heart_rate);
            b.f(id::GRAVITY, v.gravity);
            b.f(id::PRESSURE, v.pressure);
            b.i(id::INTOX, v.intoxication_level);
        }
        if let Some(e) = &a.environment {
            b.f(id::EXT_TEMP, e.external_temperature);
            b.f(id::RADIATION, e.ambient_radiation_rate);
            b.b(id::BREATHABLE, e.breathable_atmosphere);
        }
    }

    // Tracked contract, from the latch: details arrive once per revision.
    let details = contract.and_then(|c| c.details.as_deref());
    b.b(id::HAS_CONTRACT, contract.is_some());
    if let Some(d) = details {
        b.s(id::CONTRACT_TITLE, &d.title);
        b.s(id::CONTRACT_ID, &d.contract_id);
        b.s(id::CONTRACT_GIVER, &d.giver_name);
        b.s(id::CONTRACT_OBJECTIVE, d.current_objective.as_ref().map_or("", |o| o.text.as_str()));
        b.i(id::OBJ_DONE, d.objectives_completed as i32);
        b.i(id::OBJ_TOTAL, d.objectives_total as i32);
        b.set(id::CONTRACT_ENDS_MS, d.ends_at_unix_ms.map_or(Value::Absent, Value::I64));
    }

    if let Some(ff) = &frame.force_feedback {
        b.f(id::STICK_SHAKER, ff.stick_shaker);
        b.f(id::GUNFIRE, ff.gunfire);
    }
    b.b(id::TURRET_PRESENT, frame.turret.is_some());

    b.snap
}

/// Game text with typographic quotes and dashes made plain, which every panel font has
/// ("People’s Service Station" draws as People's, not People□s).
pub fn plain_text(v: &str) -> String {
    if v.is_ascii() {
        return v.to_owned();
    }
    v.chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{2032}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{2033}' => '"',
            '\u{2013}' | '\u{2014}' | '\u{2212}' => '-',
            '\u{00A0}' => ' ',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bunk_is_not_a_pilots_seat() {
        let ride = |seat: &str, role: u8| {
            let mut s = Snapshot::empty();
            s.put(id::SEAT, Value::Str(seat.into()));
            s.put(id::LOCOMOTION, Value::U8(3));
            s.put(id::CREW_ROLE, Value::U8(role));
            s.put(id::VEH_PRESENT, Value::Bool(true));
            out_of_bed(&mut s);
            (matches!(s.get(id::LOCOMOTION), Value::U8(1)), matches!(s.get(id::CREW_ROLE), Value::Absent))
        };
        assert_eq!(ride("RSI_Zeus_SCItem_Seat_Bed_Upper_Right_123", 3), (true, true));
        assert_eq!(ride("RSI_Zeus_SCItem_SeatDashboard_Pilot_123", 1), (false, false));
        assert_eq!(ride("RSI_Zeus_SCItem_Seat_CoPilot_Embedded", 3), (false, false));
    }

    #[test]
    fn typographic_quotes_become_plain() {
        assert_eq!(plain_text("People\u{2019}s Service Station Delta"), "People's Service Station Delta");
        assert_eq!(plain_text("A \u{2014} B"), "A - B");
    }

    #[test]
    fn maker_code_prefers_the_class_prefix() {
        assert_eq!(maker_code("DRAK_Cutlass_Black", "whatever"), "DRAK");
        assert_eq!(maker_code("Unknown_Thing", "Origin Jumpworks"), "ORIG");
        assert_eq!(maker_code("", "Roberts Space Industries"), "RSI");
        assert_eq!(maker_code("", ""), "");
        assert_eq!(maker_code("GLSN_Basher", "whatever"), "GLSN");
        assert_eq!(maker_code("", "Grey's Market"), "GLSN");
    }

    #[test]
    fn an_empty_frame_builds_without_panicking() {
        let snap = build(&TelemetryStreamResponse::default(), None);
        assert_eq!(snap.get(id::VEH_PRESENT), &Value::Bool(false));
        assert_eq!(snap.get(id::SPEED), &Value::Absent);
    }
}
