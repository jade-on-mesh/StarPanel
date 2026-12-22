//! A scripted demo flight for testing panels without the game. It runs through the SDK's mock
//! game server, so the bridge uses the same gRPC path as with the real game.
//!
//! One lap (100 s): on foot → board and power up → take off → climb out → quantum jump → combat →
//! mining → land. Each lap flies a different manufacturer's ship, so panels on AUTO theme cycle
//! through manufacturer themes.

use sc_telemetry_proto::v1 as pb;

pub const FRAME_MS: u64 = 50;
pub const LAP_S: f32 = 100.0;

pub struct DemoShip {
    pub name: &'static str,
    pub class: &'static str,
    pub maker: &'static str,
    pub shield_faces: usize,
}

pub const SHIPS: &[DemoShip] = &[
    DemoShip { name: "Drake Cutlass Black", class: "DRAK_Cutlass_Black", maker: "Drake Interplanetary", shield_faces: 4 },
    DemoShip { name: "Origin 325a", class: "ORIG_325a", maker: "Origin Jumpworks", shield_faces: 2 },
    DemoShip { name: "Aegis Gladius", class: "AEGS_Gladius", maker: "Aegis Dynamics", shield_faces: 4 },
    DemoShip { name: "MISC Prospector", class: "MISC_Prospector", maker: "Musashi Industrial & Starflight Concern", shield_faces: 1 },
    DemoShip { name: "RSI Constellation Andromeda", class: "RSI_Constellation_Andromeda", maker: "Roberts Space Industries", shield_faces: 4 },
    DemoShip { name: "Anvil Arrow", class: "ANVL_Arrow", maker: "Anvil Aerospace", shield_faces: 2 },
    DemoShip { name: "Argo MOLE", class: "ARGO_MOLE", maker: "Argo Astronautics", shield_faces: 4 },
];

/// The demo's start time: frame `seq` carries `START_MS + seq * FRAME_MS` as its game time.
pub const START_MS: i64 = 1_797_000_000_000;

/// Lap number and time into the lap for a demo frame's game time.
pub fn lap_time(game_time_ms: i64) -> (usize, f32) {
    let per_lap = (LAP_S * 1000.0) as i64 / FRAME_MS as i64;
    let i = ((game_time_ms - START_MS) / FRAME_MS as i64 - 1).max(0);
    ((i / per_lap) as usize, (i % per_lap) as f32 * FRAME_MS as f32 / 1000.0)
}

pub fn ship_by_code(code: &str) -> Option<&'static DemoShip> {
    let code = code.to_ascii_uppercase();
    SHIPS.iter().find(|s| s.class.split('_').next().unwrap_or("") == code)
}

fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
/// 0 before `a`, 1 after `b`, smooth in between.
fn ramp(t: f32, a: f32, b: f32) -> f32 {
    let x = clamp01((t - a) / (b - a));
    x * x * (3.0 - 2.0 * x)
}
fn lerp(a: f32, b: f32, x: f32) -> f32 {
    a + (b - a) * x
}
fn within(t: f32, a: f32, b: f32) -> bool {
    t >= a && t < b
}

fn avail(enabled: bool, active: bool) -> Option<pb::Availability> {
    Some(pb::Availability { enabled, active })
}

fn loc(id: &str, name: &str) -> pb::LocationName {
    pb::LocationName { id: id.to_owned(), display_name: name.to_owned() }
}

/// Every frame of one demo run: one lap per ship in `ships`.
pub fn frames(ships: &[&'static DemoShip]) -> Vec<pb::TelemetryStreamResponse> {
    let per_lap = (LAP_S * 1000.0 / FRAME_MS as f32) as usize;
    let mut out = Vec::with_capacity(per_lap * ships.len());
    let start_ms: i64 = START_MS;
    let mut seq: u64 = 1;
    for (lap, ship) in ships.iter().enumerate() {
        for i in 0..per_lap {
            let t = i as f32 * FRAME_MS as f32 / 1000.0;
            let time_ms = start_ms + (seq as i64) * FRAME_MS as i64;
            out.push(frame_at(ship, lap, t, seq, time_ms));
            seq += 1;
        }
    }
    out
}

#[allow(clippy::too_many_lines)]
pub fn frame_at(ship: &DemoShip, lap: usize, t: f32, seq: u64, time_ms: i64) -> pb::TelemetryStreamResponse {
    let seated = within(t, 10.0, 100.0);
    let mut events = Vec::new();
    let tick = |at: f32| t >= at && t < at + FRAME_MS as f32 / 1000.0;
    if tick(0.0) {
        events.push(pb::GameEvent { r#type: pb::game_event::GameEventType::ActorSpawn as i32 });
    }
    if tick(10.0) {
        events.push(pb::GameEvent { r#type: pb::game_event::GameEventType::ActorEnterSeat as i32 });
    }
    if tick(99.9) {
        events.push(pb::GameEvent { r#type: pb::game_event::GameEventType::ActorLeaveSeat as i32 });
    }

    // Debug statistics, refreshed every frame here for simplicity.
    let wobble = (t * 1.7).sin();
    let debug = pb::GameDebugInfo {
        fps: 58.0 + 6.0 * wobble,
        frame_time_ms: 1000.0 / (58.0 + 6.0 * wobble),
        main_thread_ms: 9.5 + wobble,
        render_thread_ms: 7.8 + 0.5 * wobble,
        gpu_ms: Some(12.4 + wobble),
        vram: Some(pb::VideoMemory { used_mb: 9800, budget_mb: 12000 }),
        network: Some(pb::NetworkStats { ping_ms: 42.0 + 6.0 * (t * 0.4).sin(), packet_loss_percent: 0.1, bits_per_second_in: 800_000, bits_per_second_out: 120_000 }),
        server: Some(pb::ServerPerformance { fps: 28.0 + 3.0 * (t * 0.2).sin(), min_frame_time_ms: 30.0, max_frame_time_ms: 48.0, hitch_count: 2 }),
        universe_time_unix_ms: time_ms * 6,
        shard_id: Some("demo-shard".to_owned()),
        shard_name: Some("USE1-DEMO-042".to_owned()),
    };
    let game = pb::GameFrame {
        state: pb::GameState::InGame as i32,
        menu_open: false,
        game_mode: "SC_Default".to_owned(),
        debug: Some(debug),
    };

    // Flight profile.
    let takeoff = ramp(t, 15.0, 24.0);
    let climb = ramp(t, 24.0, 38.0);
    let landing = ramp(t, 90.0, 99.0);
    let in_qt = within(t, 44.0, 56.0);
    let combat = within(t, 60.0, 80.0);
    let mining = within(t, 80.0, 90.0);
    let radar_alt = if t < 15.0 {
        0.0
    } else if t < 38.0 {
        lerp(0.0, 900.0, takeoff) + 60_000.0 * climb * climb
    } else if t < 90.0 {
        if mining { 120.0 + 15.0 * (t * 0.8).sin() } else { 80_000.0 }
    } else {
        lerp(420.0, 0.0, landing)
    };
    let speed = if t < 15.0 {
        0.0
    } else if t < 38.0 {
        lerp(0.0, 180.0, takeoff) + 1050.0 * climb
    } else if t < 44.0 {
        lerp(1230.0, 0.0, ramp(t, 38.0, 41.0))
    } else if in_qt {
        let x = (t - 44.0) / 12.0;
        let profile = (std::f32::consts::PI * x).sin();
        0.2 * 299_792_458.0 * profile.max(0.02)
    } else if t < 60.0 {
        lerp(8000.0, 0.0, ramp(t, 56.0, 59.0))
    } else if combat {
        210.0 + 90.0 * (t * 0.9).sin()
    } else if mining {
        4.0 + 2.0 * (t * 0.6).sin()
    } else {
        lerp(90.0, 0.0, landing)
    };
    let vsi = if t < 15.0 || t >= 99.0 {
        0.0
    } else if t < 24.0 {
        lerp(0.0, 95.0, ramp(t, 15.0, 18.0)) * (1.0 - ramp(t, 22.0, 24.0) * 0.4)
    } else if t < 38.0 {
        420.0 * (1.0 - climb)
    } else if t >= 90.0 {
        -lerp(18.0, 1.5, landing)
    } else {
        0.0
    };
    let near_planet = t < 38.0 || t >= 80.0;
    let atmo = if near_planet { 1.18 * (1.0 - climb).max(0.0) * if t >= 80.0 { 1.0 } else { 1.0 } } else { 0.0 };
    let altitude = if near_planet { Some(radar_alt + 310.0) } else { None };
    let heading = if combat { (92.0 + 140.0 * (t * 0.35).sin() + 360.0) % 360.0 } else if t >= 80.0 { 247.0 } else { 92.0 };
    let gear_state = if t < 18.0 {
        3
    } else if t < 20.0 {
        4
    } else if t < 92.0 {
        1
    } else if t < 94.0 {
        2
    } else {
        3
    };
    let g_cur = if combat { 1.0 + 4.6 * ((t * 1.3).sin().abs()) } else if t < 38.0 && t > 15.0 { 1.4 } else { 1.0 };
    let g_peak = if t >= 60.0 { 5.6 } else { 1.6 };

    // Power-up between 11 s and 14 s; an EMP knocks everything out for two seconds at 76 s.
    let emp = within(t, 76.0, 78.0);
    let power_on = |at: f32| seated && t >= at && !emp;
    let power = pb::VehiclePowerState {
        powerplants: power_on(11.0),
        engines: power_on(12.6),
        weapons: power_on(13.6) && t < 90.0,
        coolers: power_on(11.6),
        life_support: power_on(11.2),
        gravity_generators: power_on(11.4),
        sensors: power_on(12.0),
        shield_generators: power_on(12.3),
        shield_emitters: power_on(12.4),
    };

    use pb::vehicle_annunciator::AnnunciatorState as A;
    let lamp = |on: bool, s: A| if !power.powerplants { A::Off as i32 } else if on { s as i32 } else { A::Nominal as i32 };
    let hit = combat && ((t * 2.0) as i32 % 5 == 0);
    let missile = within(t, 66.0, 69.5);
    let annunciators = pb::VehicleAnnunciator {
        pwr: lamp(false, A::Nominal),
        wpn: if power.weapons { A::Nominal as i32 } else if power.powerplants { A::Off as i32 } else { A::Off as i32 },
        thr: lamp(combat && t > 74.0, A::MinorOn),
        shld: lamp(combat && t > 70.0, A::MinorFlashing),
        cool: lamp(in_qt, A::MinorOn),
        qdrv: lamp(within(t, 56.0, 60.0), A::MinorOn),
        radr: lamp(false, A::Nominal),
        prox: lamp(mining || (t > 96.0 && t < 99.0), A::MinorFlashing),
        hit: lamp(hit, A::MajorFlashing),
        misl: lamp(missile, A::MajorFlashing),
    };

    // Shields: the front face takes hits in combat.
    let shield_base = if power.shield_emitters { 1.0 } else { 0.0 };
    let dmg = if combat { ramp(t, 60.0, 74.0) } else if t >= 80.0 { 0.15 * (1.0 - ramp(t, 80.0, 95.0)) } else { 0.0 };
    let faces_all = [
        clamp01(shield_base - 0.75 * dmg + 0.05 * (t * 3.0).sin() * dmg),
        clamp01(shield_base - 0.10 * dmg),
        clamp01(shield_base - 0.45 * dmg),
        clamp01(shield_base - 0.25 * dmg),
    ];
    let faces: Vec<f32> = match ship.shield_faces {
        1 => vec![faces_all.iter().sum::<f32>() / 4.0],
        2 => vec![faces_all[0], faces_all[1]],
        _ => faces_all.to_vec(),
    };
    let shield_level = faces.iter().sum::<f32>() / faces.len() as f32;

    // Quantum drive.
    use pb::QuantumTravelState as Q;
    let (qt_state, spool, calib) = if !power.powerplants {
        (Q::Off, 0.0, 0.0)
    } else if within(t, 38.0, 44.0) {
        (Q::Aligning, ramp(t, 38.0, 42.0), ramp(t, 39.0, 44.0))
    } else if in_qt {
        (Q::Traveling, 1.0, 1.0)
    } else if within(t, 56.0, 60.0) {
        (Q::Cooldown, 1.0 - ramp(t, 56.0, 60.0), 0.0)
    } else {
        (Q::Idle, 0.0, 0.0)
    };
    let qt_total_m = 5.84e9_f64;
    let qt_x = clamp01((t - 44.0) / 12.0) as f64;
    let traveling = qt_state == Q::Traveling;
    let dest = matches!(qt_state, Q::Aligning | Q::Traveling).then(|| loc("hurston", "Hurston"));
    let quantum_travel = pb::VehicleQuantumTravel {
        state: qt_state as i32,
        spool_ratio: spool,
        calibration_ratio: calib,
        destination: dest,
        eta_seconds: traveling.then(|| 56.0 - t),
        remaining_distance_m: traveling.then(|| qt_total_m * (1.0 - (qt_x - (2.0 * std::f64::consts::PI * qt_x).sin() / (2.0 * std::f64::consts::PI)))),
    };

    let qt_fuel = 0.92 - 0.2 * ramp(t, 44.0, 56.0);
    let h2 = 0.97 - 0.25 * (t / LAP_S);
    let boost_engaged = combat && (t * 0.5).sin() > 0.6;
    let boost_reserve = if combat { 0.35 + 0.6 * (1.0 - ((t * 0.5).sin() + 1.0) / 2.0) } else { 1.0 };
    let master = if within(t, 30.0, 60.0) { pb::VehicleMasterMode::Navigation } else { pb::VehicleMasterMode::Scm };
    let spooled = !(within(t, 30.0, 32.0) || within(t, 60.0, 62.0));

    let flight = pb::VehicleFlight {
        state: Some(pb::VehicleFlightState {
            is_landed: t < 15.0 || t >= 99.0,
            gear: Some(gear_state),
            vtol: None,
            transformation: None,
        }),
        settings: Some(pb::VehicleFlightSettings {
            ifcs_coupled: avail(true, !within(t, 70.0, 73.0)),
            ifcs_esp: avail(true, combat),
            ifcs_gravity_compensation: avail(true, true),
            ifcs_g_safe: avail(true, true),
            ifcs_cruise_mode: avail(true, within(t, 26.0, 38.0)),
            ifcs_spacebreak_enables_boost: false,
            ifcs_speed_limiter: avail(true, !within(t, 60.0, 80.0)),
            ifcs_proximity_assist: avail(true, true),
            ifcs_proximity_assist_landing: avail(true, true),
            ifcs_stability: avail(true, true),
            ifcs_core: avail(true, power.engines),
            advanced_hud_enabled_scm: true,
            advanced_hud_enabled_nav: true,
            advanced_hud_labels: true,
            course_prediction: false,
            ifcs_wind_compensation: avail(ship.shield_faces != 1, true),
            ifcs_g_safe_disabled_by_boost: false,
            ifcs_command_behaviour: avail(false, false),
            flight_light_amplification: false,
        }),
        instruments: Some(pb::VehicleFlightInstruments {
            speed,
            hydrogen_fuel: h2,
            quantum_fuel: Some(qt_fuel),
            g_meter: Some(pb::Gauge { current: g_cur, max: g_peak }),
            boost: Some(pb::VehicleThrusterBoost {
                engaged: boost_engaged,
                output: if boost_engaged { 0.9 } else { 0.0 },
                reserves: boost_reserve,
                critical: boost_reserve < 0.2,
            }),
            altitude,
            radar_altitude: radar_alt,
            vertical_speed_indicator: vsi,
            atmospheric_density: atmo,
            heading,
        }),
    };

    let vehicle = seated.then(|| pb::VehicleFrame {
        state: Some(pb::VehicleState {
            name: ship.name.to_owned(),
            class_name: ship.class.to_owned(),
            manufacturer: ship.maker.to_owned(),
            r#type: pb::VehicleType::Spaceship as i32,
            lights_enabled: t > 88.0 || t < 20.0,
            doors: Some(pb::VehicleDoorState {
                open_state: if t < 11.0 { 1 } else { 2 },
                lock_state: if t < 11.0 { 1 } else { 2 },
            }),
            annunciators: Some(annunciators),
            flight: Some(flight),
            power: Some(power),
            shields: power.shield_generators.then(|| pb::VehicleShields { level: shield_level, faces }),
            health: Some(1.0 - 0.18 * ramp(t, 64.0, 78.0)),
            master_mode: Some(pb::VehicleMasterModeState { mode: master as i32, spooled }),
            quantum_travel: Some(quantum_travel),
        }),
    });

    let weapons = (seated && power.weapons).then(|| {
        let ready = !in_qt && master == pb::VehicleMasterMode::Scm;
        let names = ["CF-337 Panther Repeater", "CF-337 Panther Repeater", "M5A Cannon", "M5A Cannon"];
        pb::WeaponsFrame {
            settings: Some(pb::WeaponsSettings {
                fallback_convergence_distance: true,
                magnified_ui: false,
                precision_lines: true,
                staggered_fire: false,
                use_lag_pips: false,
                use_single_pips: false,
                use_fading_pips: true,
                gimbals_locked: combat && t > 72.0,
            }),
            preset_index: 0,
            preset_name: "All Weapons".to_owned(),
            weapons: names
                .iter()
                .enumerate()
                .map(|(i, n)| pb::WeaponState {
                    name: (*n).to_owned(),
                    is_powered: true,
                    ready_to_fire: ready && !(combat && i == 3 && t > 75.0),
                    contained_in_preset: true,
                })
                .collect(),
            countermeasures: vec![
                pb::Countermeasures { r#type: 1, amount: if t > 67.0 { 20 } else { 24 } },
                pb::Countermeasures { r#type: 2, amount: if t > 68.0 { 6 } else { 8 } },
            ],
        }
    });

    // Player character.
    use pb::ActorOperatorMode as Op;
    let op = if !seated {
        None
    } else if mining {
        Some(Op::Mining)
    } else if within(t, 38.0, 44.0) {
        Some(Op::QuantumNavigation)
    } else if combat {
        Some(Op::Combat)
    } else {
        Some(Op::Flight)
    };
    let (hier, juris, armistice): (Vec<pb::LocationName>, Option<pb::LocationName>, bool) = if t < 24.0 || t >= 90.0 {
        (
            vec![loc("StantonSolarSystem", "Stanton System"), loc("StantonStar", "Stanton"), loc("Stanton1", "Hurston"), loc("lorville", "Lorville"), loc("tdd", "Teasa Spaceport")],
            Some(loc("hurston_dyn", "Hurston Dynamics")),
            t < 20.0 || t >= 97.0,
        )
    } else if t < 44.0 {
        (vec![loc("StantonSolarSystem", "Stanton System"), loc("StantonStar", "Stanton"), loc("Stanton1", "Hurston")], Some(loc("hurston_dyn", "Hurston Dynamics")), false)
    } else if t < 60.0 {
        (vec![loc("StantonSolarSystem", "Stanton System")], Some(loc("ue", "United Empire of Earth")), false)
    } else {
        (vec![loc("StantonSolarSystem", "Stanton System"), loc("StantonStar", "Stanton"), loc("Stanton1", "Hurston"), loc("Stanton1b", "Aberdeen")], Some(loc("hurston_dyn", "Hurston Dynamics")), false)
    };

    let phase: u32 = if t < 38.0 { 1 } else if t < 60.0 { 2 } else if t < 80.0 { 3 } else { 4 };
    let revision = phase + lap as u32 * 10;
    let new_revision = tick(0.0) || tick(38.0) || tick(60.0) || tick(80.0) || (seq % 40 == 1);
    let objective = match revision % 10 {
        1 => "Travel to Hurston orbit",
        2 => "Quantum travel to the target area",
        3 => "Eliminate the hostile fighter",
        _ => "Collect 3/5 ore samples on Aberdeen",
    };
    let tracked_contract = Some(pb::ActorContract {
        revision,
        details: new_revision.then(|| pb::ContractDetails {
            contract_id: "demo_contract".to_owned(),
            title: "Demo Run: Hurston Survey".to_owned(),
            giver_name: "Demo Contractor".to_owned(),
            current_objective: Some(pb::ContractObjective { text: objective.to_owned() }),
            objectives_completed: (revision % 10).saturating_sub(1),
            objectives_total: 4,
            ends_at_unix_ms: Some(time_ms - (t * 1000.0) as i64 + 3_600_000),
        }),
    });

    let on_foot_breath = if seated { 0.0 } else { 1.0 };
    let actor = pb::ActorFrame {
        vitals: Some(pb::ActorVitals {
            health: Some(pb::Gauge { current: 100.0 - 6.0 * ramp(t, 62.0, 70.0), max: 100.0 }),
            oxygen: Some(pb::Gauge { current: 98.0, max: 100.0 }),
            hunger: Some(pb::Gauge { current: 72.0, max: 100.0 }),
            thirst: Some(pb::Gauge { current: 54.0 - 4.0 * (t / LAP_S), max: 100.0 }),
            body_temperature: Some(pb::Gauge { current: 36.9 + 0.3 * (if combat { 1.0 } else { 0.0 }), max: 42.0 }),
            heart_rate: 72.0 + 8.0 * on_foot_breath + if combat { 48.0 } else { 0.0 } + 3.0 * (t * 0.9).sin(),
            gravity: if seated && !near_planet { 1.0 } else { 0.98 },
            pressure: if near_planet { 0.97 } else { 1.0 },
            intoxication_level: 0,
        }),
        state: Some(pb::ActorState {
            locomotion: if seated { 3 } else { 1 },
            crew_role: if seated { 1 } else { 0 },
            seat_name: if seated { "Pilot".to_owned() } else { String::new() },
            uec_balance: 1_284_350 + if t > 99.0 { 24_000 } else { 0 },
            operator_mode: op.map(|o| o as i32),
            location: Some(pb::ActorLocation { hierarchy: hier, jurisdiction: juris, armistice_zone: armistice }),
            tracked_contract,
            crime_stat: 0,
            player_name: "DemoPilot".to_owned(),
        }),
        environment: Some(pb::ActorEnvironment {
            external_temperature: if near_planet { 31.0 } else { -270.0 },
            ambient_radiation_rate: if near_planet { 0.02 } else { 0.4 },
            breathable_atmosphere: near_planet && !seated,
        }),
    };

    pb::TelemetryStreamResponse {
        header: Some(pb::FrameHeader { sequence: seq, game_time_unix_ms: time_ms }),
        vehicle,
        weapons,
        events: (!events.is_empty()).then(|| pb::EventsFrame { events }),
        actor: Some(actor),
        force_feedback: Some(pb::ForceFeedbackFrame {
            angular: None,
            linear: None,
            gunfire: if combat && (t * 4.0).sin() > 0.7 { 0.8 } else { 0.0 },
            stick_shaker: if within(t, 22.0, 23.0) { 0.6 } else { 0.0 },
        }),
        turret: None,
        game: Some(game),
    }
}

/// The actions the demo server accepts: the ones StarScreen panels use.
pub const DEMO_ACTIONS: &[(&str, &str)] = &[
    ("v_toggle_landing_system", "spaceship_movement"),
    ("v_lights", "lights_controller"),
    ("v_vtol_toggle", "spaceship_movement"),
    ("v_transform_cycle", "spaceship_movement"),
    ("v_master_mode_cycle", "spaceship_movement"),
    ("v_master_mode_set_nav", "spaceship_movement"),
    ("v_master_mode_set_scm", "spaceship_movement"),
    ("v_ifcs_vector_decoupling_toggle", "spaceship_movement"),
    ("v_ifcs_toggle_esp", "spaceship_movement"),
    ("v_ifcs_gravity_compensation_toggle", "spaceship_movement"),
    ("v_ifcs_toggle_gforce_safety", "spaceship_movement"),
    ("v_ifcs_speed_limiter_toggle", "spaceship_movement"),
    ("v_ifcs_proximity_assist_toggle", "spaceship_movement"),
    ("v_ifcs_stability_toggle", "spaceship_movement"),
    ("v_ifcs_core_toggle", "spaceship_movement"),
    ("v_ifcs_wind_compensation_toggle", "spaceship_movement"),
    ("v_ifcs_command_toggle", "spaceship_movement"),
    ("v_ifcs_reset_gmeter_max", "spaceship_movement"),
    ("v_power_toggle", "spaceship_power"),
    ("v_power_toggle_shields", "spaceship_power"),
    ("v_power_toggle_thrusters", "spaceship_power"),
    ("v_power_toggle_weapons", "spaceship_power"),
    ("v_toggle_qdrive_engagement", "spaceship_quantum"),
    ("v_set_quantum_mode", "seat_general"),
    ("v_toggle_all_doors", "seat_general"),
    ("v_toggle_all_doorlocks", "seat_general"),
    ("v_weapon_gimbals_state_toggle", "spaceship_weapons"),
    ("v_weapon_staggered_fire_toggle", "spaceship_weapons"),
    ("v_weapon_pip_toggle_lead_lag", "spaceship_weapons"),
    ("v_weapon_pip_fade_toggle", "spaceship_weapons"),
    ("v_weapon_pip_prec_line_toggle", "spaceship_weapons"),
    ("v_invoke_ping", "spaceship_radar"),
    ("v_scanning_trigger_scan", "spaceship_scanning"),
    ("v_atc_request", "spaceship_movement"),
    ("v_toggle_docking_request", "spaceship_docking"),
    ("v_flightready", "spaceship_general"),
    ("v_toggle_mining_laser_type", "spaceship_mining"),
    ("v_mining_use_consumable1", "spaceship_mining"),
    ("v_mining_use_consumable2", "spaceship_mining"),
    ("v_mining_use_consumable3", "spaceship_mining"),
    ("v_jettison_volatile_cargo", "spaceship_mining"),
    ("v_salvage_toggle_gimbal_mode", "spaceship_salvage"),
    ("v_salvage_focus_all_heads", "spaceship_salvage"),
    ("v_salvage_cycle_modifiers_focused", "spaceship_salvage"),
    ("v_inc_scan_focus_level", "spaceship_scanning"),
    ("v_dec_scan_focus_level", "spaceship_scanning"),
    ("v_light_amplification_toggle", "seat_general"),
    ("visor_wipe", "player"),
    ("toggle_flashlight", "player"),
    ("toggleEquipHelmet", "player"),
];

/// The demo's target during the combat section (the SDK has no targets; the demo makes one up).
pub fn target_fields(t: f32, snap: &mut crate::snapshot::Snapshot) -> bool {
    use crate::fields_gen::id;
    use crate::wire::Value;
    let on = within(t, 61.0, 79.0);
    snap.put(id::TGT_PRESENT, Value::Bool(on));
    if !on {
        for f in [id::TGT_NAME, id::TGT_CLASS, id::TGT_MAKER_CODE, id::TGT_DIST, id::TGT_CLOSURE, id::TGT_HULL, id::TGT_SHIELD_FACES, id::TGT_SUBSYS, id::TGT_SOURCE, id::TGT_ASPECT, id::TGT_CREW] {
            snap.put(f, Value::Absent);
        }
        return false;
    }
    let x = (t - 61.0) / 18.0;
    // Two passes: range closes, opens, closes again.
    let range = 600.0 + 2600.0 * (0.5 + 0.5 * (x * std::f32::consts::TAU * 1.0 + 0.3).cos()) * (1.0 - 0.6 * x);
    let closure = 2600.0 * (1.0 - 0.6 * x) * 0.5 * std::f32::consts::TAU / 18.0 * (x * std::f32::consts::TAU + 0.3).sin()
        + 2600.0 * 0.6 / 18.0 * (0.5 + 0.5 * (x * std::f32::consts::TAU + 0.3).cos());
    let hull = 1.0 - 0.75 * ramp(t, 66.0, 78.5);
    let sh = |k: f32| clamp01(1.0 - k * ramp(t, 62.0, 72.0));
    snap.put(id::TGT_NAME, Value::Str("Vanduul Scythe".into()));
    snap.put(id::TGT_CLASS, Value::Str("VNCL_Scythe".into()));
    snap.put(id::TGT_MAKER_CODE, Value::Str("VNCL".into()));
    snap.put(id::TGT_DIST, Value::F32(range));
    snap.put(id::TGT_CLOSURE, Value::F32(closure));
    snap.put(id::TGT_HULL, Value::F32(hull));
    snap.put(id::TGT_SHIELD_FACES, Value::F32x4(vec![sh(1.0), sh(0.3), sh(0.7), sh(0.5)]));
    let pwr = 1.0 - 0.5 * ramp(t, 70.0, 77.0);
    let wpn = 1.0 - 0.9 * ramp(t, 68.0, 75.0);
    let thr = 1.0 - 0.4 * ramp(t, 72.0, 78.0);
    let shd = sh(1.0);
    snap.put(id::TGT_SUBSYS, Value::Str(format!("PWR:{pwr:.2}|WPN:{wpn:.2}|THR:{thr:.2}|SHD:{shd:.2}|QDR:1.00|CLR:{:.2}", 1.0 - 0.3 * ramp(t, 70.0, 78.0))));
    snap.put(id::TGT_SOURCE, Value::U8(1));
    snap.put(id::TGT_ASPECT, Value::F32((x * 540.0 + 20.0) % 360.0 - 180.0));
    snap.put(id::TGT_CREW, Value::Str("Vanduul raider".into()));
    true
}

/// Combat log lines the demo adds at fixed times: (time into the lap, kind, text).
pub const LOG_SCRIPT: &[(f32, char, &str)] = &[
    (78.6, 'K', "Killed Vanduul raider (Laser Repeater S3)"),
    (78.7, 'V', "VNCL Scythe destroyed"),
];
