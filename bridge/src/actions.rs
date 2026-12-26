//! The game's action names: what they're called now, the ones that set something on or off (not just
//! flip it), what to try when one has no key, and why the game turned one down.

/// Names the game has changed. Panels with older firmware still send the old ones.
pub fn current(action: &str) -> &str {
    match action {
        "v_exit" => "pl_exit",
        "v_ifcs_vtol_on" => "v_vtol_on",
        "v_ifcs_vtol_off" => "v_vtol_off",
        "v_weapon_launch_decoy" => "v_weapon_countermeasure_decoy_launch",
        "v_weapon_launch_noise" => "v_weapon_countermeasure_noise_launch",
        a => a,
    }
}

/// The action that sets a toggle one way: gear down, doors open, doors locked, gimbals locked,
/// coupled, lead pips and staggered fire are `true`. None: the game can only flip it.
pub fn set_to(toggle: &str, on: bool) -> Option<&'static str> {
    let (yes, no) = match toggle {
        "v_toggle_landing_system" => ("v_deploy_landing_system", "v_retract_landing_system"),
        "v_power_toggle" => ("v_power_set_on", "v_power_set_off"),
        "v_power_toggle_shields" => ("v_power_set_shields_on", "v_power_set_shields_off"),
        "v_power_toggle_weapons" => ("v_power_set_weapons_on", "v_power_set_weapons_off"),
        "v_power_toggle_thrusters" => ("v_power_set_thrusters_on", "v_power_set_thrusters_off"),
        "v_lights" => ("v_lights_on", "v_lights_off"),
        "v_light_amplification_toggle" => ("v_light_amplification_on", "v_light_amplification_off"),
        "v_toggle_all_doors" => ("v_open_all_doors", "v_close_all_doors"),
        "v_toggle_all_doorlocks" => ("v_lock_all_doors", "v_unlock_all_doors"),
        "v_vtol_toggle" => ("v_vtol_on", "v_vtol_off"),
        "v_ifcs_vector_decoupling_toggle" => ("v_ifcs_vector_decoupling_off", "v_ifcs_vector_decoupling_on"),
        "v_ifcs_toggle_gforce_safety" => ("v_ifcs_gsafe_on", "v_ifcs_gsafe_off"),
        "v_ifcs_proximity_assist_toggle" => ("v_ifcs_proximity_assist_on", "v_ifcs_proximity_assist_off"),
        "v_ifcs_gravity_compensation_toggle" => ("v_ifcs_gravity_compensation_on", "v_ifcs_gravity_compensation_off"),
        "v_ifcs_wind_compensation_toggle" => ("v_ifcs_wind_compensation_on", "v_ifcs_wind_compensation_off"),
        "v_ifcs_stability_toggle" => ("v_ifcs_stability_on", "v_ifcs_stability_off"),
        "v_ifcs_core_toggle" => ("v_ifcs_core_on", "v_ifcs_core_off"),
        "v_ifcs_command_toggle" => ("v_ifcs_command_on", "v_ifcs_command_off"),
        "v_ifcs_speed_limiter_toggle" => ("v_ifcs_speed_limiter_on", "v_ifcs_speed_limiter_off"),
        "v_flight_advanced_hud_toggle" => ("v_flight_advanced_hud_on", "v_flight_advanced_hud_off"),
        "v_weapon_gimbals_state_toggle" => ("v_weapon_gimbals_state_set_locked", "v_weapon_gimbals_state_set_unlocked"),
        "v_weapon_staggered_fire_toggle" => ("v_weapon_staggered_fire_on", "v_weapon_staggered_fire_off"),
        "v_weapon_pip_toggle_lead_lag" => ("v_weapon_pip_set_lead", "v_weapon_pip_set_lag"),
        "v_weapon_pip_fade_toggle" => ("v_weapon_pip_fade_on", "v_weapon_pip_fade_off"),
        "v_weapon_pip_prec_line_toggle" => ("v_weapon_pip_prec_line_on", "v_weapon_pip_prec_line_off"),
        _ => return None,
    };
    Some(if on { yes } else { no })
}

/// Which way a sentence wants a toggle, by its words ("gear out": down, `true`). None: flip it.
pub fn direction(toggle: &str, said: &str) -> Option<bool> {
    let w: Vec<&str> = said.split_whitespace().collect();
    let any = |l: &[&str]| w.iter().any(|x| l.contains(x));
    if any(&["toggle", "cycle"]) {
        return None;
    }
    let pick = |yes: &[&str], no: &[&str]| match (any(yes), any(no)) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    };
    match toggle {
        "v_toggle_landing_system" => {
            if any(&["raise", "retract", "stow", "pull"]) {
                return Some(false);
            }
            pick(&["deploy", "lower", "drop", "extend", "down", "out"], &["up", "in"])
        }
        "v_toggle_all_doors" => {
            // "Open her up" is open; "ramp up" is shut.
            if any(&["open", "close", "closed", "shut"]) {
                return Some(any(&["open"]));
            }
            pick(&["down"], &["up"])
        }
        "v_toggle_all_doorlocks" => pick(&["lock", "secure", "seal", "batten"], &["unlock"]).filter(|_| !said.ends_with(" lock")),
        "v_weapon_gimbals_state_toggle" => pick(&["lock", "locked", "fix", "fixed", "off"], &["unlock", "unlocked", "free", "release", "gimbaled", "gimballed", "on"]),
        "v_ifcs_vector_decoupling_toggle" => {
            if said.contains("flight assist") {
                return pick(&["on"], &["off"]);
            }
            let coupled = if said.contains("decoupl") || said.contains("uncouple") { false } else if said.contains("coupl") { true } else { return None };
            Some(if any(&["off"]) { !coupled } else { coupled })
        }
        "v_weapon_pip_toggle_lead_lag" => pick(&["lead"], &["lag"]),
        "v_weapon_staggered_fire_toggle" => pick(&["staggered", "alternating", "stagger"], &["combined", "linked", "link"]),
        "v_lights" => {
            if any(&["dark", "off", "out"]) {
                return Some(false);
            }
            any(&["on", "up", "light"]).then_some(true)
        }
        _ => {
            if any(&["off", "offline", "disable", "disengage", "deactivate", "cut", "kill", "shut", "lower", "drop", "disarm", "cold", "safe", "dark", "down"]) {
                return Some(false);
            }
            any(&["on", "online", "enable", "engage", "activate", "start", "light", "raise", "up", "arm", "hot", "free"]).then_some(true)
        }
    }
}

/// Actions that do the same job, for when the first has no key ("Lock target" has none until you
/// give it one; T picks the target in view).
pub fn or_else(action: &str) -> &'static [&'static str] {
    match action {
        "v_target_under_reticle" => &["v_target_lock_selected", "v_target_cycle_in_view_fwd"],
        "v_weapon_launch_missile" => &["v_weapon_toggle_launch_missile"],
        "v_set_missile_mode" => &["v_toggle_missile_mode"],
        _ => &[],
    }
}

/// What to say when a spoken command didn't work, by the game's answer. None: say nothing.
pub fn why_not(code: u8) -> Option<&'static str> {
    match code {
        3 => Some("That doesn't work from here."),
        7 => Some("The game isn't taking commands right now."),
        2 | crate::wire::status::NOT_ALLOWED => Some("That has no key in your game settings."),
        crate::wire::status::ACTIONS_OFF => Some("Commands are turned off in the game's telemetry settings."),
        5 => Some("The game didn't take that."),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::{command_by_text, Cmd};

    /// Every action the 4.10 game takes over telemetry that StarScreen uses, and those with a key.
    const GAME: &str = include_str!("../assets/game_actions_used.txt");

    fn known(a: &str) -> bool {
        GAME.lines().any(|l| l.split('|').next() == Some(a))
    }

    #[test]
    fn every_command_names_an_action_the_game_has() {
        let mut bad = Vec::new();
        let mut check = |phrase: &str, a: &str| {
            if !known(current(a)) {
                bad.push(format!("{phrase}: {a}"));
            }
        };
        for (p, c) in crate::voice::phrases().into_iter().chain(crate::voicecat::parse_catalog(include_str!("../assets/voice_catalog.txt")).phrases) {
            match c {
                Cmd::Action { action, want, .. } => check(p, want.and_then(|w| set_to(action, w)).unwrap_or(action)),
                Cmd::Hold { action, .. } => check(p, action),
                Cmd::Seq(s) => s.iter().for_each(|x| check(p, x.0)),
                _ => {}
            }
        }
        for a in ["v_set_quantum_mode", "v_toggle_qdrive_engagement", "v_strafe_up", "v_flightready", "v_atc_request", "v_set_missile_mode", "v_weapon_launch_missile", "v_weapon_launch_decoy", "v_weapon_launch_noise"] {
            check("built in", a);
        }
        for t in GAME.lines().filter_map(|l| l.split('|').next()) {
            for on in [true, false] {
                if let Some(a) = set_to(t, on) {
                    check("set", a);
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn said_one_way_it_goes_that_way() {
        let does = |t: &str| match command_by_text(t, "computer").map(|c| c.1) {
            Some(Cmd::Action { action, want, .. }) => want.and_then(|w| set_to(action, w)).unwrap_or(action).to_owned(),
            c => format!("{c:?}"),
        };
        for (said, want) in [
            ("gear out", "v_deploy_landing_system"),
            ("retract the gear", "v_retract_landing_system"),
            ("gear up", "v_retract_landing_system"),
            ("lower the gear", "v_deploy_landing_system"),
            ("landing gear", "v_toggle_landing_system"),
            ("engines on", "v_power_set_thrusters_on"),
            ("cut the engines", "v_power_set_thrusters_off"),
            ("engines online", "v_power_set_thrusters_on"),
            ("shields offline", "v_power_set_shields_off"),
            ("weapons free", "v_power_set_weapons_on"),
            ("shut down everything", "v_power_set_off"),
            ("power down the ship", "v_power_set_off"),
            ("lights out", "v_lights_off"),
            ("turn on the headlights", "v_lights_on"),
            ("shut all the doors", "None"),
            ("shut the doors", "v_close_all_doors"),
            ("open her up", "v_open_all_doors"),
            ("ramp down", "v_open_all_doors"),
            ("unlock the hatches", "v_unlock_all_doors"),
            ("lock her up", "v_lock_all_doors"),
            ("decouple", "v_ifcs_vector_decoupling_on"),
            ("coupled mode off", "v_ifcs_vector_decoupling_on"),
            ("flight assist off", "v_ifcs_vector_decoupling_on"),
            ("recouple", "v_ifcs_vector_decoupling_off"),
            ("free the gimbals", "v_weapon_gimbals_state_set_unlocked"),
            ("fixed guns", "v_weapon_gimbals_state_set_locked"),
            ("combined fire", "v_weapon_staggered_fire_off"),
            ("lag pips", "v_weapon_pip_set_lag"),
            ("disable g safety", "v_ifcs_gsafe_off"),
            ("vtol on", "v_vtol_on"),
            ("toggle the shields", "v_power_toggle_shields"),
        ] {
            let got = does(said);
            if want != "None" {
                assert_eq!(current(&got), want, "\"{said}\"");
            }
        }
    }
}
