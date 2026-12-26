//! Automatic voice commands (2.0): "gear up above fifty meters", "shields up if we're hit",
//! "radio off in combat"... Each arms a watch that the main loop checks every tick against what
//! the game reports, then presses an action or speaks. One-off watches end when they fire;
//! standing ones keep going until "cancel <it>" or "cancel all watches".

use std::time::{Duration, Instant};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Watch {
    /// Gear up once climbing past this height (one-off).
    GearUpAbove,
    /// Gear down when coming in low, every approach (standing).
    GearOnApproach,
    /// VTOL on below this height, off again climbing out (standing).
    VtolBelow,
    /// Lights on when it's night where you are and you're low (standing).
    LightsAfterDark,
    /// Shield generator on at the first hit if it's off (standing).
    ShieldsIfHit,
    /// A decoy and noise when a missile comes in (standing).
    CountermeasuresOnLock,
    /// Weapons powered on leaving an armistice zone (standing).
    WeaponsHotOutside,
    /// Weapons off on entering one (standing).
    WeaponsColdInside,
    /// Doors closed once off the ground (standing).
    DoorsOnTakeoff,
    /// Doors locked when you get out (standing).
    LockOnLeaving,
    /// Flight ready when you take the pilot's seat of a ship that's off (standing).
    FlightReadyOnSeat,
    /// Engines off after this many seconds landed and still (standing).
    PowerDownAfterLanding,
    /// The jump engaged the moment the drive has spooled (one-off).
    JumpWhenSpooled,
    /// The radio paused while there's a fight, back on when it's over (standing).
    RadioOffInCombat,
    /// The flight recorder started when a fight starts (standing).
    RecordFights,
    /// Spoken (and stay alive stopped) when the jump ends (one-off).
    WakeOnArrival,
    /// Spoken when hydrogen or quantum fuel drops to this percent (standing, once each).
    FuelWarning,
    /// Spoken when the target is within this many metres (one-off).
    TargetWithin,
    /// Spoken this many minutes before the contract ends (one-off).
    ContractReminder,
    /// Spoken at two minutes of blood oxygen (standing).
    OxygenWarning,
}

impl Watch {
    pub fn name(self) -> &'static str {
        use Watch::*;
        match self {
            GearUpAbove => "gear up above a height",
            GearOnApproach => "gear down on approach",
            VtolBelow => "VTOL below a height",
            LightsAfterDark => "lights after dark",
            ShieldsIfHit => "shields up if hit",
            CountermeasuresOnLock => "countermeasures on missile lock",
            WeaponsHotOutside => "weapons hot outside the armistice",
            WeaponsColdInside => "weapons cold in the armistice",
            DoorsOnTakeoff => "doors closed on takeoff",
            LockOnLeaving => "lock up when I leave",
            FlightReadyOnSeat => "flight ready when I sit down",
            PowerDownAfterLanding => "power down after landing",
            JumpWhenSpooled => "jump when spooled",
            RadioOffInCombat => "radio off in combat",
            RecordFights => "record fights",
            WakeOnArrival => "wake me on arrival",
            FuelWarning => "fuel warning",
            TargetWithin => "target range callout",
            ContractReminder => "contract reminder",
            OxygenWarning => "oxygen warning",
        }
    }

    /// One-off watches end when they fire.
    pub fn one_off(self) -> bool {
        matches!(self, Watch::GearUpAbove | Watch::JumpWhenSpooled | Watch::WakeOnArrival | Watch::TargetWithin | Watch::ContractReminder)
    }

    /// The value it uses when none is said.
    pub fn default_value(self) -> u32 {
        use Watch::*;
        match self {
            GearUpAbove => 50,
            GearOnApproach => 100,
            VtolBelow => 200,
            LightsAfterDark => 2000,
            PowerDownAfterLanding => 10,
            FuelWarning => 20,
            TargetWithin => 2000,
            ContractReminder => 5,
            OxygenWarning => 120,
            _ => 0,
        }
    }

    /// Acts in a fight for you: these say so when armed.
    pub fn combat(self) -> bool {
        matches!(self, Watch::ShieldsIfHit | Watch::CountermeasuresOnLock | Watch::WeaponsHotOutside)
    }
}

/// What a watch does when it fires.
#[derive(Clone, Debug, PartialEq)]
pub enum Fx {
    Press(&'static str, u32),
    Say(String),
    /// The radio: 0 play, 1 stop.
    Radio(u8),
    StayAliveOff,
    RecordStart,
}

struct Active {
    watch: Watch,
    value: u32,
    /// Per-watch memory: an edge seen, a time, a flag.
    seen: Option<i64>,
    since: Option<Instant>,
    flag: bool,
}

#[derive(Default)]
pub struct Watches {
    list: Vec<Active>,
    prev: Option<Prev>,
}

#[derive(Clone, Copy, Default)]
struct Prev {
    landed: Option<bool>,
    armistice: Option<bool>,
    in_veh: bool,
    hits: Option<i32>,
    qt_state: u8,
    arrive: Option<i32>,
}

fn b(s: &Snapshot, f: u16) -> Option<bool> {
    match s.get(f) {
        Value::Bool(v) => Some(*v),
        _ => None,
    }
}
fn f32v(s: &Snapshot, f: u16) -> Option<f32> {
    match s.get(f) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn u8v(s: &Snapshot, f: u16) -> Option<u8> {
    match s.get(f) {
        Value::U8(v) => Some(*v),
        _ => None,
    }
}
fn i32v(s: &Snapshot, f: u16) -> Option<i32> {
    match s.get(f) {
        Value::I32(v) => Some(*v),
        _ => None,
    }
}
fn i64v(s: &Snapshot, f: u16) -> Option<i64> {
    match s.get(f) {
        Value::I64(v) => Some(*v),
        Value::I32(v) => Some(i64::from(*v)),
        _ => None,
    }
}

/// Says a number of metres the way people do ("two kilometers", "fifty meters").
pub fn metres_words(m: u32) -> String {
    if m >= 1000 && m % 1000 == 0 {
        let k = m / 1000;
        format!("{k} kilometer{}", if k == 1 { "" } else { "s" })
    } else {
        format!("{m} meters")
    }
}

impl Watches {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(&self) -> Vec<(Watch, u32)> {
        self.list.iter().map(|a| (a.watch, a.value)).collect()
    }

    /// Arms a watch (again, with a new value, if it was on). Returns what to say.
    pub fn arm(&mut self, w: Watch, value: u32) -> String {
        let value = if value == 0 { w.default_value() } else { value };
        self.list.retain(|a| a.watch != w);
        self.list.push(Active { watch: w, value, seen: None, since: None, flag: false });
        use Watch::*;
        match w {
            GearUpAbove => format!("Gear comes up above {}.", metres_words(value)),
            GearOnApproach => "Gear comes down on every approach.".into(),
            VtolBelow => format!("VTOL on below {}, off above.", metres_words(value)),
            LightsAfterDark => "Lights come on after dark when we're low.".into(),
            ShieldsIfHit => "Shields come up if we're hit.".into(),
            CountermeasuresOnLock => "Countermeasures go out on a missile lock.".into(),
            WeaponsHotOutside => "Weapons power up when we leave the armistice zone.".into(),
            WeaponsColdInside => "Weapons power down in armistice zones.".into(),
            DoorsOnTakeoff => "Doors close when we lift off.".into(),
            LockOnLeaving => "I'll lock up when you leave.".into(),
            FlightReadyOnSeat => "Flight ready when you take the seat.".into(),
            PowerDownAfterLanding => format!("Engines off {value} seconds after we land."),
            JumpWhenSpooled => "Jumping the moment the drive spools.".into(),
            RadioOffInCombat => "Radio pauses in a fight.".into(),
            RecordFights => "Recording every fight.".into(),
            WakeOnArrival => "I'll tell you when we arrive.".into(),
            FuelWarning => format!("Warning at {value} percent fuel."),
            TargetWithin => format!("I'll call it when the target's inside {}.", metres_words(value)),
            ContractReminder => format!("Reminder {value} minutes before the contract ends."),
            OxygenWarning => "Warning at two minutes of oxygen.".into(),
        }
    }

    /// Ends one watch (None: all). Returns what to say.
    pub fn cancel(&mut self, w: Option<Watch>) -> String {
        match w {
            None => {
                let n = self.list.len();
                self.list.clear();
                if n == 0 { "Nothing was being watched.".into() } else { format!("All {n} watches off.") }
            }
            Some(w) => {
                let had = self.list.iter().any(|a| a.watch == w);
                self.list.retain(|a| a.watch != w);
                if had { format!("{} off.", capital(w.name())) } else { format!("{} wasn't on.", capital(w.name())) }
            }
        }
    }

    /// What's being watched, said aloud.
    pub fn describe(&self) -> String {
        if self.list.is_empty() {
            return "Nothing's being watched.".into();
        }
        let names: Vec<&str> = self.list.iter().map(|a| a.watch.name()).collect();
        format!("Watching: {}.", names.join(", "))
    }

    /// Checks every watch against the game; returns what to do.
    pub fn tick(&mut self, s: &Snapshot, now: Instant, now_ms: i64) -> Vec<Fx> {
        let mut out = Vec::new();
        let in_veh = b(s, id::VEH_PRESENT) == Some(true);
        let seated = u8v(s, id::LOCOMOTION) == Some(3);
        let landed = b(s, id::LANDED);
        let alt = f32v(s, id::RADAR_ALT).filter(|a| *a >= 0.0);
        let vsi = f32v(s, id::VSI).unwrap_or(0.0);
        let gear_down = matches!(u8v(s, id::GEAR), Some(2 | 3));
        let armistice = b(s, id::ARMISTICE);
        let hits = i32v(s, id::HIT_SEQ);
        let qt = u8v(s, id::QT_STATE).unwrap_or(0);
        let arrive = i32v(s, id::ARRIVE_SEQ);
        let threat = u8v(s, id::THREAT_LEVEL).unwrap_or(0);
        let fight = f32v(s, id::THR_FIGHT_S).is_some() || threat >= 2;
        let p = self.prev.unwrap_or(Prev { landed, armistice, in_veh, hits, qt_state: qt, arrive });
        let mut done: Vec<usize> = Vec::new();
        for (i, a) in self.list.iter_mut().enumerate() {
            use Watch::*;
            match a.watch {
                GearUpAbove => {
                    if in_veh && gear_down && landed == Some(false) && vsi > 0.5 && alt.is_some_and(|h| h > a.value as f32) {
                        out.push(Fx::Press("v_retract_landing_system", 0));
                        out.push(Fx::Say("Gear up.".into()));
                        done.push(i);
                    }
                }
                GearOnApproach => {
                    // Once per approach: armed again after climbing above twice the height.
                    let low = in_veh && landed == Some(false) && vsi < -0.3 && alt.is_some_and(|h| h < a.value as f32);
                    if alt.is_some_and(|h| h > 2.0 * a.value as f32) {
                        a.flag = false;
                    }
                    if low && !gear_down && !a.flag {
                        a.flag = true;
                        out.push(Fx::Press("v_deploy_landing_system", 0));
                        out.push(Fx::Say("Gear down.".into()));
                    }
                }
                VtolBelow => {
                    // Only on ships that report VTOL at all.
                    if let (true, Some(v), Some(h)) = (in_veh, u8v(s, id::VTOL), alt) {
                        let on = matches!(v, 2 | 3);
                        if !on && h < a.value as f32 && landed == Some(false) {
                            out.push(Fx::Press("v_vtol_on", 0));
                        } else if on && h > a.value as f32 + 50.0 {
                            out.push(Fx::Press("v_vtol_off", 0));
                        }
                    }
                }
                LightsAfterDark => {
                    let night = b(s, id::VG_SUN_DAY) == Some(false);
                    let lights = b(s, id::LIGHTS);
                    if in_veh && night && alt.is_some_and(|h| h < a.value as f32) && lights == Some(false) && !a.flag {
                        a.flag = true;
                        out.push(Fx::Press("v_lights", 0));
                    }
                    if !night || alt.is_some_and(|h| h > a.value as f32 * 1.5) {
                        a.flag = false;
                    }
                }
                ShieldsIfHit => {
                    if in_veh && hits.is_some() && p.hits.is_some() && hits > p.hits && b(s, id::PWR_SHIELD_GEN) == Some(false) {
                        out.push(Fx::Press("v_power_toggle_shields", 0));
                        out.push(Fx::Say("Shields up.".into()));
                    }
                }
                CountermeasuresOnLock => {
                    let incoming = matches!(u8v(s, id::ANN_MISL), Some(3..=6));
                    let ready = a.since.is_none_or(|t| now.duration_since(t) > Duration::from_secs(4));
                    if in_veh && incoming && ready {
                        a.since = Some(now);
                        out.push(Fx::Press("v_weapon_countermeasure_decoy_launch", 0));
                        out.push(Fx::Press("v_weapon_countermeasure_noise_launch", 0));
                    }
                }
                WeaponsHotOutside => {
                    if in_veh && p.armistice == Some(true) && armistice == Some(false) && b(s, id::PWR_WEAPONS) == Some(false) {
                        out.push(Fx::Press("v_power_toggle_weapons", 0));
                        out.push(Fx::Say("Leaving the armistice zone. Weapons hot.".into()));
                    }
                }
                WeaponsColdInside => {
                    if in_veh && p.armistice == Some(false) && armistice == Some(true) && b(s, id::PWR_WEAPONS) == Some(true) {
                        out.push(Fx::Press("v_power_toggle_weapons", 0));
                        out.push(Fx::Say("Armistice zone. Weapons cold.".into()));
                    }
                }
                DoorsOnTakeoff => {
                    if in_veh && p.landed == Some(true) && landed == Some(false) && u8v(s, id::DOOR_OPEN) == Some(1) {
                        out.push(Fx::Press("v_toggle_all_doors", 0));
                    }
                }
                LockOnLeaving => {
                    if p.in_veh && !in_veh && u8v(s, id::DOOR_LOCK) == Some(1) {
                        out.push(Fx::Press("v_toggle_all_doorlocks", 0));
                    }
                }
                FlightReadyOnSeat => {
                    let pilot = u8v(s, id::CREW_ROLE) == Some(1);
                    if !p.in_veh && in_veh && seated && pilot && b(s, id::PWR_ENGINES) == Some(false) {
                        out.push(Fx::Press("v_flightready", 0));
                    }
                }
                PowerDownAfterLanding => {
                    let still = landed == Some(true) && f32v(s, id::SPEED).is_some_and(|v| v < 0.5);
                    if in_veh && still && b(s, id::PWR_ENGINES) == Some(true) {
                        let t = *a.since.get_or_insert(now);
                        if !a.flag && now.duration_since(t) >= Duration::from_secs(u64::from(a.value)) {
                            a.flag = true;
                            out.push(Fx::Press("v_power_toggle_thrusters", 0));
                            out.push(Fx::Say("Engines off.".into()));
                        }
                    } else {
                        a.since = None;
                        if landed != Some(true) {
                            a.flag = false;
                        }
                    }
                }
                JumpWhenSpooled => {
                    if f32v(s, id::QT_SPOOL).is_some_and(|v| v >= 0.99) {
                        out.push(Fx::Press("v_toggle_qdrive_engagement", 0));
                        done.push(i);
                    }
                }
                RadioOffInCombat => {
                    if fight && !a.flag {
                        a.flag = true;
                        a.since = None;
                        out.push(Fx::Radio(1));
                    } else if !fight && a.flag {
                        // Back on after half a minute of calm.
                        let t = *a.since.get_or_insert(now);
                        if now.duration_since(t) >= Duration::from_secs(30) {
                            a.flag = false;
                            a.since = None;
                            out.push(Fx::Radio(0));
                        }
                    } else if fight {
                        a.since = None;
                    }
                }
                RecordFights => {
                    if fight && !a.flag {
                        a.flag = true;
                        if u8v(s, id::REC_STATE) == Some(0) {
                            out.push(Fx::RecordStart);
                        }
                    } else if !fight {
                        a.flag = false;
                    }
                }
                WakeOnArrival => {
                    let jumped = p.qt_state == 4 && qt != 4 && qt != 0;
                    let moved = arrive.is_some() && p.arrive.is_some() && arrive != p.arrive;
                    if jumped || moved {
                        out.push(Fx::StayAliveOff);
                        out.push(Fx::Say("We've arrived.".into()));
                        done.push(i);
                    }
                }
                FuelWarning => {
                    let lim = a.value as f32 / 100.0;
                    let h2 = f32v(s, id::H2_FUEL);
                    let qtf = f32v(s, id::QT_FUEL);
                    // flag: hydrogen told; seen 1: quantum told. Each told again once refuelled.
                    if in_veh {
                        if h2.is_some_and(|v| v <= lim) && !a.flag {
                            a.flag = true;
                            out.push(Fx::Say(format!("Hydrogen at {} percent.", (h2.unwrap_or(0.0) * 100.0).round())));
                        } else if h2.is_some_and(|v| v > lim + 0.05) {
                            a.flag = false;
                        }
                        if qtf.is_some_and(|v| v <= lim) && a.seen != Some(1) {
                            a.seen = Some(1);
                            out.push(Fx::Say(format!("Quantum fuel at {} percent.", (qtf.unwrap_or(0.0) * 100.0).round())));
                        } else if qtf.is_some_and(|v| v > lim + 0.05) {
                            a.seen = None;
                        }
                    }
                }
                TargetWithin => {
                    if b(s, id::TGT_PRESENT) == Some(true) && f32v(s, id::TGT_DIST).is_some_and(|d| d > 0.0 && d <= a.value as f32) {
                        out.push(Fx::Say(format!("Target inside {}.", metres_words(a.value))));
                        done.push(i);
                    }
                }
                ContractReminder => {
                    if let Some(end) = i64v(s, id::CONTRACT_ENDS_MS) {
                        let left = end - now_ms;
                        if left > 0 && left <= i64::from(a.value) * 60_000 {
                            out.push(Fx::Say(format!("{} minutes left on the contract.", (left as f64 / 60_000.0).ceil())));
                            done.push(i);
                        }
                    }
                }
                OxygenWarning => {
                    let left = f32v(s, id::O2_LEFT_S);
                    if left.is_some_and(|t| t <= a.value as f32) && !a.flag {
                        a.flag = true;
                        out.push(Fx::Say("Two minutes of oxygen left.".into()));
                    } else if left.is_none() {
                        a.flag = false;
                    }
                }
            }
        }
        for i in done.into_iter().rev() {
            self.list.remove(i);
        }
        self.prev = Some(Prev { landed, armistice, in_veh, hits, qt_state: qt, arrive });
        out
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(vals: &[(u16, Value)]) -> Snapshot {
        let mut s = Snapshot::empty();
        for (f, v) in vals {
            s.put(*f, v.clone());
        }
        s
    }

    #[test]
    fn gear_up_above_fires_once_when_climbing_past() {
        let mut w = Watches::new();
        w.arm(Watch::GearUpAbove, 50);
        let t = Instant::now();
        let low = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::GEAR, Value::U8(3)), (id::LANDED, Value::Bool(false)), (id::VSI, Value::F32(3.0)), (id::RADAR_ALT, Value::F32(30.0))]);
        assert!(w.tick(&low, t, 0).is_empty());
        let high = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::GEAR, Value::U8(3)), (id::LANDED, Value::Bool(false)), (id::VSI, Value::F32(3.0)), (id::RADAR_ALT, Value::F32(60.0))]);
        assert!(w.tick(&high, t, 0).contains(&Fx::Press("v_retract_landing_system", 0)));
        assert!(w.active().is_empty(), "one-off");
    }

    #[test]
    fn shields_come_up_on_a_new_hit_only() {
        let mut w = Watches::new();
        w.arm(Watch::ShieldsIfHit, 0);
        let t = Instant::now();
        let a = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::HIT_SEQ, Value::I32(3)), (id::PWR_SHIELD_GEN, Value::Bool(false))]);
        assert!(w.tick(&a, t, 0).is_empty());
        let b2 = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::HIT_SEQ, Value::I32(4)), (id::PWR_SHIELD_GEN, Value::Bool(false))]);
        assert!(w.tick(&b2, t, 0).contains(&Fx::Press("v_power_toggle_shields", 0)));
        assert_eq!(w.active().len(), 1, "standing");
    }

    #[test]
    fn radio_pauses_in_a_fight_and_comes_back_after_calm() {
        let mut w = Watches::new();
        w.arm(Watch::RadioOffInCombat, 0);
        let t = Instant::now();
        let fight = snap(&[(id::THREAT_LEVEL, Value::U8(2))]);
        assert_eq!(w.tick(&fight, t, 0), vec![Fx::Radio(1)]);
        let calm = snap(&[(id::THREAT_LEVEL, Value::U8(0))]);
        assert!(w.tick(&calm, t + Duration::from_secs(1), 0).is_empty());
        assert_eq!(w.tick(&calm, t + Duration::from_secs(32), 0), vec![Fx::Radio(0)]);
    }

    #[test]
    fn armistice_edges() {
        let mut w = Watches::new();
        w.arm(Watch::WeaponsHotOutside, 0);
        w.arm(Watch::WeaponsColdInside, 0);
        let t = Instant::now();
        let inside = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::ARMISTICE, Value::Bool(true)), (id::PWR_WEAPONS, Value::Bool(false))]);
        assert!(w.tick(&inside, t, 0).is_empty());
        let out = snap(&[(id::VEH_PRESENT, Value::Bool(true)), (id::ARMISTICE, Value::Bool(false)), (id::PWR_WEAPONS, Value::Bool(false))]);
        assert!(w.tick(&out, t, 0).contains(&Fx::Press("v_power_toggle_weapons", 0)));
    }

    #[test]
    fn contract_reminder() {
        let mut w = Watches::new();
        w.arm(Watch::ContractReminder, 5);
        let s = snap(&[(id::CONTRACT_ENDS_MS, Value::I64(1_000_000 + 4 * 60_000))]);
        let fx = w.tick(&s, Instant::now(), 1_000_000);
        assert_eq!(fx, vec![Fx::Say("4 minutes left on the contract.".into())]);
    }
}
