//! Voice on the PC: say "<wake word> <command>" to change pages or press game actions, and hear
//! spoken warnings. Uses Windows' built-in speech engine through a small PowerShell helper
//! (assets/voice.ps1), so nothing extra is installed. On Linux a shell helper (assets/voice.sh)
//! speaks warnings with speech-dispatcher or espeak-ng; voice commands are Windows-only for now. Panels have no microphone or speaker for
//! this; the PC's are used.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

#[cfg(windows)]
const SCRIPT: &str = include_str!("../assets/voice.ps1");
#[cfg(not(windows))]
const SCRIPT: &str = include_str!("../assets/voice.sh");

/// What a recognised phrase does.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// Show a page on the panel you used last.
    Page(&'static str),
    /// Press a game action; `want` skips the press when the ship is already in that state.
    Action { action: &'static str, field: u16, want: Option<bool> },
    /// Say hull, shields, fuel and location.
    Status,
    /// Combat page on the main panel, systems on the next.
    BattleStations,
    /// Type /showlocation in the game (the Locate button).
    Locate,
    /// Say where you are and the way to the destination.
    WhereAmI,
    /// Start a conversation with the voice companion.
    Talk,
    /// Copilot questions, answered from what the bridge knows (see `answer`).
    Ask(Question),
    /// Ignore every command (after saying "Voice recognition off.") until "voice control on".
    StopListening,
    /// Back to listening after "stop listening".
    Resume,
    /// The radio: 0 play, 1 stop, 2 louder, 3 quieter.
    Radio(u8),
    /// A station by its place in stations.rs's list.
    Station(u8),
    /// Gear down once the ground is less than this many metres below.
    GearBelow(u32),
    /// Missile mode, then launch at what's locked.
    LaunchMissile,
    /// Keep the character from being logged out for idling (timelapses): a tiny mouse nudge
    /// every few minutes while on.
    StayAlive(bool),
    /// Under attack: three decoys and three noise, one after the other.
    Panic,
    /// Hold a game action's key (engaging the quantum drive takes a held press).
    Hold { action: &'static str, ms: u16 },
    /// Abort a jump: engines and ship off, a second, then flight ready.
    AbortJump,
    /// The whole jump: quantum mode if it isn't on, the drive spooled, then engage held (B).
    Jump,
    /// Arm an automatic command (watches.rs) with its number (0: the usual one).
    Watch(crate::watches::Watch, u32),
    /// End an automatic command (None: all of them).
    Unwatch(Option<crate::watches::Watch>),
    /// Say what's being watched.
    ListWatches,
    /// Set, ask about or cancel a timer, or ask about the Executive Hangar: the words said.
    Timers(&'static str),
    /// Press several actions: (action, ms after the one before, hold ms).
    Seq(&'static [(&'static str, u16, u16)]),
    /// Flight ready, up thirty metres, gear up (takeoff.rs).
    Takeoff,
    /// Say something back.
    Say(&'static str),
    /// "Request a song": the companion asks which song or artist.
    SongAsk,
    /// Ask The People's Radio to play this (an artist or a song).
    RadioRequest(&'static str),
}

impl Cmd {
    /// Whether it's a question, whose answer is said out loud.
    pub fn answers(&self) -> bool {
        matches!(self, Cmd::Status | Cmd::WhereAmI | Cmd::Ask(_) | Cmd::ListWatches | Cmd::Timers(_))
    }
}

/// A line to say once it's ready (an answer that came back on another thread), with the
/// Windows voice when there's no companion.
pub static SAY_LATER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The acknowledgement sound when a command or the wake word is heard (22,050 Hz mono WAV).
pub const ACK_WAV: &[u8] = include_bytes!("../assets/ack.wav");

/// The acknowledgement sound's samples, from its WAV.
pub fn ack_samples() -> (Vec<i16>, u32) {
    let b = ACK_WAV;
    let rate = u32::from_le_bytes([b[24], b[25], b[26], b[27]]);
    // The "data" chunk, wherever it starts.
    let mut at = 12;
    while at + 8 <= b.len() {
        let len = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        if &b[at..at + 4] == b"data" {
            let d = &b[at + 8..(at + 8 + len).min(b.len())];
            return (d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect(), rate);
        }
        at += 8 + len + (len & 1);
    }
    (Vec::new(), rate)
}

/// "Stop listening" is in force: only `Resume` is acted on, and nothing chimes.
pub static PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub const RESUME_PHRASE: &str = "voice control on";
/// Every phrase that ends "stop listening" or "voice control off" (the helper chimes for these alone while paused).
pub const RESUME_PHRASES: [&str; 2] = [RESUME_PHRASE, "start listening"];
/// The wake word has been heard this play session: commands alone count until the game closes.
pub static AWAKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// "Any hostiles around?": with a radar ping, when you're in the ship.
    Hostiles,
    /// "Scan area": the radar ping, and what it's for.
    AreaScan,
    Fuel,
    Arrival,
    Threats,
    Contract,
    Trade,
    Rock,
    Server,
    /// The clock, in Standard Earth Time (UTC), and with the 'verse's date.
    Time,
    Date,
    /// By the sun where you stand on a planet or moon.
    LocalTime,
}

/// The audio inputs voice commands can listen to (Windows; empty elsewhere).
pub fn list_mics() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let path = std::env::temp_dir().join("starscreen-voice.ps1");
        if std::fs::write(&path, SCRIPT).is_err() {
            return Vec::new();
        }
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&path)
            .arg("-ListMics")
            .creation_flags(0x0800_0000)
            .output();
        return match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.strip_prefix("MIC ")).map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect(),
            Err(_) => Vec::new(),
        };
    }
    #[cfg(not(windows))]
    {
        // PulseAudio/PipeWire sources (not the monitors of outputs).
        let out = Command::new("pactl").args(["list", "short", "sources"]).output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.split('\t').nth(1)).filter(|n| !n.ends_with(".monitor")).map(str::to_owned).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// Every phrase the recogniser listens for (after the wake word).
/// What the recognisers listen for: every built-in phrase, the plainest ways of saying each
/// catalog command and the game's actions (every catalog phrase still works said to the
/// companion or typed).
/// The companion's name, said on its own ("Nova", "hey Nova"): it answers "Yes?" instead of the
/// chime, with or without the wake word. Set before the voice starts.
pub static CALL_NAME: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The ways of calling the companion by name (none without a usable name).
pub fn call_phrases() -> Vec<&'static str> {
    static MADE: std::sync::Mutex<Option<(String, Vec<&'static str>)>> = std::sync::Mutex::new(None);
    let name: String = CALL_NAME.lock().expect("call name").to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' || c == ' ' { c } else { ' ' }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.len() < 2 {
        return Vec::new();
    }
    let mut m = MADE.lock().expect("call phrases");
    if let Some((n, v)) = &*m {
        if *n == name {
            return v.clone();
        }
    }
    let v: Vec<&'static str> = [name.clone(), format!("hey {name}"), format!("ok {name}"), format!("okay {name}"), format!("{name} are you there")]
        .into_iter()
        .map(|p| &*Box::leak(p.into_boxed_str()))
        .collect();
    *m = Some((name, v.clone()));
    v
}

/// Whether this is the companion being called by name.
/// How sure the recogniser must be of the companion's name said on its own.
pub const CALL_MIN_CONF: f32 = 0.3;

pub fn is_call(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    call_phrases().iter().any(|p| *p == t)
}

pub fn grammar_phrases() -> Vec<(&'static str, Cmd)> {
    phrases_with(true)
}

pub fn phrases() -> Vec<(&'static str, Cmd)> {
    phrases_with(false)
}

/// The full list every call would rebuild otherwise: kept once built (the game's actions can
/// arrive later, so rebuilt when their count changes).
fn phrases_with(grammar: bool) -> Vec<(&'static str, Cmd)> {
    static CACHE: std::sync::Mutex<[Option<(usize, Vec<(&'static str, Cmd)>)>; 2]> = std::sync::Mutex::new([None, None]);
    let n = crate::voicecat::game_phrases_len();
    let k = usize::from(grammar);
    if let Some((m, v)) = &CACHE.lock().expect("phrases")[k] {
        if *m == n {
            return v.clone();
        }
    }
    let v = build_phrases(grammar);
    CACHE.lock().expect("phrases")[k] = Some((n, v.clone()));
    v
}

fn build_phrases(grammar: bool) -> Vec<(&'static str, Cmd)> {
    use Cmd::*;
    let mut v: Vec<(&'static str, Cmd)> = vec![
        ("locate", Locate),
        ("where am i", WhereAmI),
        ("where are we", WhereAmI),
        ("where are we now", WhereAmI),
        ("where are we right now", WhereAmI),
        ("where is this", WhereAmI),
        ("what's our location", WhereAmI),
        ("what's our position", WhereAmI),
        ("what is our location", WhereAmI),
        ("what is our position", WhereAmI),
        ("our location", WhereAmI),
        ("current location", WhereAmI),
        ("what is this place", WhereAmI),
        ("tell me about this place", WhereAmI),
        ("let's talk", Talk),
        ("i have a question", Talk),
        ("directions", WhereAmI),
        ("show flight", Page("FLT")),
        ("show ship", Page("SHIP")),
        ("show power", Page("SYS")),
        ("show systems", Page("SYS")),
        ("show quantum", Page("QT")),
        ("show weapons", Page("WPN")),
        ("show flight control", Page("IFCS")),
        ("show operations", Page("OPS")),
        ("show vitals", Page("VIT")),
        ("show navigation", Page("NAV")),
        ("show map", Page("MAP")),
        ("show star map", Page("MAP")),
        ("show location map", Page("PLAN")),
        ("show location maps", Page("PLAN")),
        ("show floor plan", Page("PLAN")),
        ("show station map", Page("PLAN")),
        ("show contested zone map", Page("PLAN")),
        ("show timers", Page("TIMERS")),
        ("timers page", Page("TIMERS")),
        ("show my timers", Page("TIMERS")),
        ("show loot", Page("LOOT")),
        ("loot page", Page("LOOT")),
        ("show my loot", Page("LOOT")),
        ("show my things", Page("LOOT")),
        ("show performance", Page("PERF")),
        ("show combat", Page("CMBT")),
        ("show target", Page("CMBT")),
        ("show mission", Page("MSN")),
        ("show contract", Page("MSN")),
        ("show trade", Page("TRADE")),
        ("show resources", Page("RES")),
        ("show recorder", Page("LOG")),
        ("show debrief", Page("LOG")),
        ("show comms", Page("COMMS")),
        ("show messages", Page("COMMS")),
        ("show wing", Page("WING")),
        ("show settings", Page("SET")),
        ("status report", Status),
        ("what time is it", Ask(Question::Time)),
        ("what's the date", Ask(Question::Date)),
        ("what's the local time", Ask(Question::LocalTime)),
        ("what is the local time", Ask(Question::LocalTime)),
        ("how is my fuel", Ask(Question::Fuel)),
        ("fuel report", Ask(Question::Fuel)),
        ("how many jumps", Ask(Question::Fuel)),
        ("when do we arrive", Ask(Question::Arrival)),
        ("how far", Ask(Question::Arrival)),
        ("time to arrival", Ask(Question::Arrival)),
        ("who is shooting", Ask(Question::Threats)),
        ("who is shooting at us", Ask(Question::Threats)),
        ("who's shooting at us", Ask(Question::Threats)),
        ("who's shooting at me", Ask(Question::Threats)),
        ("threat report", Ask(Question::Threats)),
        ("scan for hostiles", Ask(Question::Hostiles)),
        ("scan area", Ask(Question::AreaScan)),
        ("scan the area", Ask(Question::AreaScan)),
        ("area scan", Ask(Question::AreaScan)),
        ("scan this area", Ask(Question::AreaScan)),
        ("scan our surroundings", Ask(Question::AreaScan)),
        ("sweep the area", Ask(Question::AreaScan)),
        ("scan for nearby hostiles", Ask(Question::Hostiles)),
        ("scan for enemies", Ask(Question::Hostiles)),
        ("scan for contacts", Ask(Question::Hostiles)),
        ("set a timer for five minutes", Timers("set a timer for five minutes")),
        ("set a timer for ten minutes", Timers("set a timer for ten minutes")),
        ("set a timer for fifteen minutes", Timers("set a timer for fifteen minutes")),
        ("set a timer for twenty minutes", Timers("set a timer for twenty minutes")),
        ("set a timer for thirty minutes", Timers("set a timer for thirty minutes")),
        ("set a timer for forty five minutes", Timers("set a timer for forty five minutes")),
        ("set a timer for one hour", Timers("set a timer for one hour")),
        ("set a timer for two hours", Timers("set a timer for two hours")),
        ("how long is left on the timer", Timers("how long is left on the timer")),
        ("cancel the timer", Timers("cancel the timer")),
        ("cancel all timers", Timers("cancel all timers")),
        ("when does the executive hangar open", Timers("when does the executive hangar open")),
        ("is the executive hangar open", Timers("is the executive hangar open")),
        ("any hostiles", Ask(Question::Hostiles)),
        ("any hostiles nearby", Ask(Question::Hostiles)),
        ("any enemies nearby", Ask(Question::Hostiles)),
        ("are there any hostiles", Ask(Question::Hostiles)),
        ("where is the fire", Ask(Question::Threats)),
        ("best contract", Ask(Question::Contract)),
        ("what should i do next", Ask(Question::Contract)),
        ("best trade run", Ask(Question::Trade)),
        ("what should i haul", Ask(Question::Trade)),
        ("is this rock worth it", Ask(Question::Rock)),
        ("server status", Ask(Question::Server)),
        ("battle stations", BattleStations),
        ("stop listening", StopListening),
        ("voice control off", StopListening),
        ("play the radio", Radio(0)),
        ("radio on", Radio(0)),
        ("turn the radio on", Radio(0)),
        ("turn on the radio", Radio(0)),
        ("stop the radio", Radio(1)),
        ("radio off", Radio(1)),
        ("turn the radio off", Radio(1)),
        ("turn off the radio", Radio(1)),
        ("shut off the radio", Radio(1)),
        ("shut the radio off", Radio(1)),
        ("launch missile", LaunchMissile),
        ("launch missiles", LaunchMissile),
        ("fire missile", LaunchMissile),
        ("turn the radio up", Radio(2)),
        ("turn it up", Radio(2)),
        ("turn the radio down", Radio(3)),
        ("turn it down", Radio(3)),
        (RESUME_PHRASE, Resume),
        ("start listening", Resume),
        ("red alert", BattleStations),
    ];
    let a = |action, field, want| Action { action, field, want };
    // Each ship command with the ways people say it. No phrase means two things: "lock" alone is
    // the target, the gimbals are always named, the doors always named.
    let gear = |w| a("v_toggle_landing_system", id::GEAR, Some(w));
    let gimbals = |w| a("v_weapon_gimbals_state_toggle", id::GIMBALS_LOCKED, Some(w));
    let groups: Vec<(&[&'static str], Cmd)> = vec![
        (&["gear down", "landing gear down", "lower landing gear", "lower the landing gear", "lower the gear", "deploy landing gear", "deploy the landing gear", "drop the gear"], gear(true)),
        (&["gear up", "landing gear up", "raise landing gear", "raise the landing gear", "raise the gear", "retract landing gear", "retract the landing gear", "stow the gear"], gear(false)),
        (&["lock", "target lock", "lock target", "lock the target", "lock on", "lock on target"], a("v_target_under_reticle", 0, None)),
        (&["unlock", "unlock target", "unlock the target", "release target", "drop target", "clear target"], a("v_target_unlock", 0, None)),
        (&["gimbal", "gimbal lock", "lock gimbals", "lock the gimbals", "gimbals locked", "fix gimbals"], gimbals(true)),
        (&["gimbal unlock", "unlock gimbals", "unlock the gimbals", "gimbals unlocked", "free gimbals", "release gimbals"], gimbals(false)),
        (&["lights on", "turn the lights on", "turn on the lights", "headlights on"], a("v_lights", id::LIGHTS, Some(true))),
        (&["lights off", "turn the lights off", "turn off the lights", "headlights off"], a("v_lights", id::LIGHTS, Some(false))),
        (&["open doors", "open the doors", "doors open"], a("v_toggle_all_doors", id::DOOR_OPEN, Some(true))),
        (&["close doors", "close the doors", "doors closed", "shut the doors"], a("v_toggle_all_doors", id::DOOR_OPEN, Some(false))),
        (&["lock doors", "lock the doors", "lock the ship", "doors locked"], a("v_toggle_all_doorlocks", id::DOOR_LOCK, Some(true))),
        (&["unlock doors", "unlock the doors", "unlock the ship", "doors unlocked"], a("v_toggle_all_doorlocks", id::DOOR_LOCK, Some(false))),
        (&["power on", "power up", "power up the ship", "turn the ship on", "turn on the ship", "wake up the ship"], a("v_power_toggle", id::PWR_PLANTS, Some(true))),
        (&["power off", "power down", "power down the ship", "turn the ship off", "turn off the ship", "shut down the ship"], a("v_power_toggle", id::PWR_PLANTS, Some(false))),
        (&["shields on", "shields up", "raise shields", "raise the shields"], a("v_power_toggle_shields", id::PWR_SHIELD_GEN, Some(true))),
        (&["shields off", "drop shields", "drop the shields", "lower shields", "lower the shields"], a("v_power_toggle_shields", id::PWR_SHIELD_GEN, Some(false))),
        (&["engines on", "start engines", "start the engines", "thrusters on"], a("v_power_toggle_thrusters", id::PWR_ENGINES, Some(true))),
        (&["engines off", "kill engines", "kill the engines", "thrusters off"], a("v_power_toggle_thrusters", id::PWR_ENGINES, Some(false))),
        (&["weapons on", "weapons hot", "arm weapons", "arm the weapons", "guns hot"], a("v_power_toggle_weapons", id::PWR_WEAPONS, Some(true))),
        (&["weapons off", "weapons cold", "disarm weapons", "safe the weapons", "guns cold"], a("v_power_toggle_weapons", id::PWR_WEAPONS, Some(false))),
        (&["nav mode", "navigation mode", "switch to nav", "switch to nav mode"], a("v_master_mode_set_nav", 0, None)),
        (&["combat mode", "s c m mode", "switch to combat", "switch to combat mode"], a("v_master_mode_set_scm", 0, None)),
        (&["quantum mode", "quantum drive mode", "prepare for quantum", "ready the quantum drive", "spool quantum", "prepare to jump", "get ready to jump"], a("v_set_quantum_mode", 0, None)),
        (&["jump", "engage", "engage jump", "engage quantum", "engage quantum drive", "punch it", "jump now", "make the jump"], Jump),
        (&["exit seat", "exit the seat", "leave the seat", "get up", "get out of the seat", "stand up"], Hold { action: "pl_exit", ms: 900 }),
        (&["abort jump", "abort quantum", "abort the jump", "cancel jump", "cancel the jump"], AbortJump),
        (&["missile mode", "missiles ready", "ready missiles", "arm missiles"], a("v_set_missile_mode", 0, None)),
        (&["guns mode", "gun mode", "switch to guns"], a("v_set_guns_mode", 0, None)),
        (&["scan mode", "scanning mode", "switch to scanning"], a("v_set_scan_mode", 0, None)),
        (&["mining mode", "switch to mining"], a("v_set_mining_mode", 0, None)),
        (&["salvage mode", "switch to salvage"], a("v_set_salvage_mode", 0, None)),
        (&["launch decoy", "launch decoys", "deploy decoys", "flares", "countermeasures"], a("v_weapon_countermeasure_decoy_launch", 0, None)),
        (&["launch noise", "deploy noise", "chaff"], a("v_weapon_countermeasure_noise_launch", 0, None)),
        (&["decouple", "decoupled mode", "go decoupled"], a("v_ifcs_vector_decoupling_toggle", id::IFCS_COUPLED, Some(false))),
        (&["couple", "coupled mode", "go coupled", "recouple"], a("v_ifcs_vector_decoupling_toggle", id::IFCS_COUPLED, Some(true))),
        (&["vtol on", "vtol mode", "hover mode"], a("v_vtol_on", 0, None)),
        (&["vtol off", "hover mode off"], a("v_vtol_off", 0, None)),
        (&["cruise control on", "cruise control", "cruise mode on"], a("v_ifcs_throttle_set_sticky", 0, None)),
        (&["cruise control off", "cruise mode off"], a("v_ifcs_throttle_set_normal", 0, None)),
        (&["speed limiter on", "limiter on"], a("v_ifcs_speed_limiter_on", 0, None)),
        (&["speed limiter off", "limiter off"], a("v_ifcs_speed_limiter_off", 0, None)),
        (&["night vision", "night vision on"], a("v_light_amplification_on", 0, None)),
        (&["night vision off"], a("v_light_amplification_off", 0, None)),
        (&["request landing", "request takeoff", "request docking", "call atc", "contact atc", "call air traffic control", "call the tower"], a("v_atc_request", 0, None)),
        (&["hail", "hail target", "hail them", "hail the target", "open a channel"], a("v_target_hail", 0, None)),
        (&["flight ready", "get us ready to fly", "prepare for flight", "prep the ship"], a("v_flightready", 0, None)),
        (&["ping", "radar ping"], a("v_invoke_ping", 0, None)),
        (&["fox two", "missile away"], LaunchMissile),
        (&["stay alive", "keep me alive", "stay alive on", "keep alive", "don't log me out", "anti idle on"], StayAlive(true)),
        (&["cancel stay alive", "stay alive off", "stop staying alive", "keep alive off", "anti idle off", "i'm back"], StayAlive(false)),
        (&["panic mode", "panic", "dump countermeasures", "dump everything", "break lock"], Panic),
        (&["play some music", "put some music on", "music on", "play radio", "put the radio on", "put on the radio", "start the radio", "radio please"], Radio(0)),
        (&["stop the music", "music off"], Radio(1)),
        (&["radio louder", "music louder"], Radio(2)),
        (&["radio quieter", "radio softer", "music quieter"], Radio(3)),
    ];
    for (ps, c) in groups {
        for p in ps {
            if !v.iter().any(|(q, _)| q == p) {
                v.push((p, c.clone()));
            }
        }
    }
    // "Lower landing gear below four hundred meters": the gear comes down on the way down.
    for (p, h) in GEAR_BELOW.iter() {
        v.push((p.as_str(), GearBelow(*h)));
    }
    // "Play TPR", "play HCN 1".
    for (p, i) in crate::stations::PHRASES.iter() {
        if !v.iter().any(|(q, _)| q == p) {
            v.push((p.as_str(), Station(*i)));
        }
    }
    // The catalog (assets/voice_catalog.txt), its numbered watches, then the game's own actions
    // by the names its options show: each phrase only once, the built-in meaning first.
    {
        let mut have: std::collections::HashSet<&'static str> = v.iter().map(|(p, _)| *p).collect();
        let cat = crate::voicecat::catalog();
        let from = if grammar { &cat.grammar } else { &cat.phrases };
        for (p, c) in from.iter().chain(crate::voicecat::numbered_phrases().iter()) {
            if have.insert(p) {
                v.push((p, c.clone()));
            }
        }
        for (p, c) in crate::voicecat::game_phrases() {
            if have.insert(p) {
                v.push((p, c));
            }
        }
    }
    // "Computer, vitals" works as well as "computer, show vitals".
    let short: Vec<(&'static str, Cmd)> = v.iter().filter_map(|(p, c)| p.strip_prefix("show ").map(|s| (s, c.clone()))).collect();
    for (p, c) in short {
        if !v.iter().any(|(q, _)| *q == p) {
            v.push((p, c));
        }
    }
    v
}

/// The heights "gear down below …" can be said with, and how they're said.
const GEAR_HEIGHTS: [(u32, &str); 13] = [
    (50, "fifty"), (100, "one hundred"), (200, "two hundred"), (300, "three hundred"), (400, "four hundred"),
    (500, "five hundred"), (600, "six hundred"), (700, "seven hundred"), (800, "eight hundred"), (900, "nine hundred"),
    (1000, "one thousand"), (1500, "fifteen hundred"), (2000, "two thousand"),
];

static GEAR_BELOW: std::sync::LazyLock<Vec<(String, u32)>> = std::sync::LazyLock::new(|| {
    let mut v = Vec::new();
    for (h, w) in GEAR_HEIGHTS {
        // (Said the same either way, so "meters" stands for "metres" too.)
        for lead in ["lower landing gear", "lower the landing gear", "gear down"] {
            v.push((format!("{lead} below {w} meters"), h));
        }
    }
    v
});

/// A height in words as the list above says it, for the spoken answer.
pub fn height_words(h: u32) -> String {
    GEAR_HEIGHTS.iter().find(|(x, _)| *x == h).map_or_else(|| h.to_string(), |(_, w)| (*w).to_owned())
}

/// Folds what was said or written to how the phrases are written: lower case, no punctuation,
/// no wake word ("Computer, radio off." -> "radio off").
pub fn fold(text: &str, wake: &str) -> String {
    let t: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ").replace("metres", "meters");
    let w = wake.to_lowercase();
    let mut t = t.strip_prefix(&format!("{w} ")).map(str::to_owned).unwrap_or(t);
    // Said politely, or to the companion: "could you put the gear down for me please".
    loop {
        let before = t.clone();
        for lead in ["please ", "can you ", "could you ", "would you ", "will you ", "go ahead and ", "let's ", "ok ", "okay ", "and ", "now "] {
            if let Some(r) = t.strip_prefix(lead) {
                t = r.to_owned();
            }
        }
        for tail in [" please", " for me", " now", " thanks", " thank you", " right now"] {
            if let Some(r) = t.strip_suffix(tail) {
                t = r.to_owned();
            }
        }
        if t == before {
            break t;
        }
    }
}

/// The command a sentence is, said to the companion or written by it: one of the phrases, or
/// "gear down below <height> meters" with the height in digits ("below 400 m") too.
pub fn command_by_text(text: &str, wake: &str) -> Option<(&'static str, Cmd)> {
    let t = fold(text, wake);
    if let Some(hit) = phrases().into_iter().find(|(p, _)| *p == t) {
        return Some(hit);
    }
    // A station, however its name was written down: "play H.C.N. one", "tune in to 319.7".
    if let Some(i) = crate::stations::asked(&t) {
        return Some(("a radio station", Cmd::Station(i)));
    }
    // A song request: "tell the people's radio to play daft punk", "play neural link on the radio".
    if let Some(song) = radio_request_text(&t) {
        return Some(("a request to The People's Radio", Cmd::RadioRequest(Box::leak(song.into_boxed_str()))));
    }
    if crate::timers::about(&t) {
        return Some(("a timer", Cmd::Timers(Box::leak(t.into_boxed_str()))));
    }
    // A numbered watch said with any number ("gear up above 250 meters").
    if let Some(c) = crate::voicecat::numbered(&t) {
        return Some(("an automatic command", c));
    }
    // Digits: "lower the landing gear below 400 meters", "gear down below 250 m".
    let gear = ["lower landing gear", "lower the landing gear", "gear down", "landing gear down", "lower gear", "drop the gear", "drop gear"];
    let rest = gear.iter().find_map(|g| t.strip_prefix(g))?.trim().strip_prefix("below ")?.trim_start_matches("at ");
    let mut it = rest.split_whitespace();
    let n: u32 = it.next()?.parse().ok()?;
    let unit = it.next().unwrap_or("meters");
    if !matches!(unit, "m" | "meters" | "metres" | "meter" | "metre") || !(10..=5000).contains(&n) {
        return None;
    }
    Some(("lower landing gear below a height", Cmd::GearBelow(n)))
}

/// "Request a song" with no song named: the companion asks which.
pub fn song_ask(t: &str) -> bool {
    let t = t.trim_start_matches("can you ").trim_start_matches("could you ").trim_start_matches("i'd like to ").trim_start_matches("i want to ").trim_start_matches("let's ");
    let base = ["request a song", "request a track", "make a request", "make a song request", "song request", "radio request", "request something", "put in a request", "send a request", "request a song from the radio", "request a song on the radio"];
    let st = ["", " from the people's radio", " on the people's radio", " to the people's radio", " from the radio", " on the radio", " to the radio", " from people's radio"];
    if base.iter().any(|b| st.iter().any(|x| t == format!("{b}{x}"))) {
        return true;
    }
    // Asked in other words, with no song named: "are you able to request songs", "do you take song requests".
    let w: Vec<&str> = t.split_whitespace().collect();
    let asks_request = w.iter().any(|x| x.starts_with("request"));
    let about_music = w.iter().any(|x| matches!(*x, "song" | "songs" | "track" | "tracks" | "music" | "tune" | "tunes"));
    asks_request && about_music && w.len() <= 12 && radio_request_text(t).is_none()
}

/// The song in a request sentence, if it is one.
pub fn radio_request_text(t: &str) -> Option<String> {
    let station = ["the people's radio", "the peoples radio", "people's radio", "peoples radio", "the radio", "the station", "radio"];
    let mut song: Option<&str> = None;
    for st in station {
        for lead in ["tell", "ask", "get"] {
            if let Some(r) = t.strip_prefix(&format!("{lead} {st} to play ")) {
                song = Some(r);
            }
        }
        for tail in [format!(" on {st}"), format!(" from {st}")] {
            for lead in ["play ", "request ", "put on ", "queue ", "queue up "] {
                if let Some(r) = t.strip_prefix(lead).and_then(|r| r.strip_suffix(tail.as_str())) {
                    song = song.or(Some(r));
                }
            }
        }
        if let Some(r) = t.strip_prefix(&format!("{st} play ")).or_else(|| t.strip_prefix(&format!("{st} request "))) {
            song = song.or(Some(r));
        }
    }
    for lead in ["song request ", "radio request ", "request the song ", "make a request for "] {
        if let Some(r) = t.strip_prefix(lead) {
            song = song.or(Some(r));
        }
    }
    let s = song?.trim().trim_start_matches("some ").trim();
    (s.len() >= 2 && !matches!(s, "music" | "something" | "a song" | "the radio")).then(|| s.to_owned())
}

/// One or more commands in a sentence: the whole of it, or its parts joined by "and" / "then"
/// ("prepare for launch and gear up at one hundred meters"). Every part has to be a command,
/// so a sentence that only mentions one isn't acted on.
pub fn commands_by_text(text: &str, wake: &str) -> Vec<(&'static str, Cmd)> {
    if let Some(c) = command_by_text(text, wake) {
        return vec![c];
    }
    let t = fold(text, wake);
    let mut s = t.clone();
    for sep in [" and then ", " then ", " and also ", " and ", " also ", " after that "] {
        s = s.replace(sep, "|");
    }
    let parts: Vec<&str> = s.split('|').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 || parts.len() > 4 {
        return Vec::new();
    }
    let found: Vec<(&'static str, Cmd)> = parts.iter().filter_map(|p| command_by_text(p, wake)).collect();
    if found.len() == parts.len() { found } else { Vec::new() }
}

/// The commands the companion may carry out when a conversation leads to one, one phrase per
/// kind (no page shortcuts or listening controls).
pub fn companion_commands() -> Vec<&'static str> {
    let mut seen: Vec<Cmd> = Vec::new();
    let mut out = Vec::new();
    for (p, c) in phrases() {
        let ok = matches!(c, Cmd::Radio(_) | Cmd::Station(_) | Cmd::RadioRequest(_) | Cmd::Action { .. } | Cmd::Page(_) | Cmd::BattleStations | Cmd::Locate | Cmd::LaunchMissile | Cmd::StayAlive(_) | Cmd::Panic | Cmd::Hold { .. } | Cmd::AbortJump | Cmd::Jump | Cmd::Takeoff);
        if ok && !seen.contains(&c) {
            seen.push(c);
            out.push(p);
        }
    }
    out
}

/// Whether the ship is powered, as the pilot sees it: the game's "power off" keeps the plants,
/// coolers and life support running, so the ship is off when everything you fly with is.
pub fn ship_powered(snap: &Snapshot) -> Option<bool> {
    let b = |f| match snap.get(f) {
        Value::Bool(v) => Some(*v),
        _ => None,
    };
    let plants = b(id::PWR_PLANTS)?;
    if !plants {
        return Some(false);
    }
    let flying = [id::PWR_ENGINES, id::PWR_WEAPONS, id::PWR_SENSORS, id::PWR_GRAVITY, id::PWR_SHIELD_GEN];
    let states: Option<Vec<bool>> = flying.iter().map(|f| b(*f)).collect();
    Some(states.map_or(true, |v| v.iter().any(|x| *x)))
}

/// Whether the ship is already in the wanted state for an action's field.
pub fn already(snap: &Snapshot, field: u16, want: bool) -> bool {
    if field == id::PWR_PLANTS {
        return ship_powered(snap).is_some_and(|p| p == want);
    }
    match (field, snap.get(field)) {
        (_, Value::Bool(b)) => *b == want,
        (f, Value::U8(g)) if f == id::GEAR => (*g == 3 || *g == 2) == want,
        (f, Value::U8(d)) if f == id::DOOR_OPEN => (*d == 1) == want,
        (f, Value::U8(l)) if f == id::DOOR_LOCK => (*l == 2) == want,
        (f, Value::U8(c)) if f == id::IFCS_COUPLED => (*c == 3) == want,
        _ => false,
    }
}

/// Watches the snapshot for things worth saying out loud. Each warning speaks once, then waits
/// for its condition to clear.
#[derive(Default)]
pub struct Announcer {
    active: std::collections::HashSet<&'static str>,
    last_said: Option<Instant>,
    /// When the ship's power came on (gauges read 0 until then, and for a moment after).
    powered_since: Option<Instant>,
    /// Shields have been up since the generator came on: only then can they go "down".
    shields_were_up: bool,
    /// When the engines came on: hydrogen reads 0 or jumps while they're off or starting.
    engines_since: Option<Instant>,
    /// Fuel has read low continuously since then (one odd reading isn't "low").
    h2_low_since: Option<Instant>,
    qf_low_since: Option<Instant>,
    /// Radar altitude callouts on a gear-down descent: the lowest said since last above 120 m.
    alt_said: Option<u32>,
    /// Low over the ground, not landed: "Landed" when the ship then meets it.
    low_air: bool,
}

/// The heights called out on the way down to land, metres.
const CALLOUTS: [(u32, &str); 5] = [(100, "One hundred."), (50, "Fifty."), (30, "Thirty."), (20, "Twenty."), (10, "Ten.")];

/// A fuel gauge must read low this long before it's announced.
const LOW_FOR: Duration = Duration::from_secs(3);

fn fv(s: &Snapshot, f: u16) -> Option<f32> {
    match s.get(f) {
        Value::F32(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
fn uv(s: &Snapshot, f: u16) -> u8 {
    match s.get(f) {
        Value::U8(v) => *v,
        _ => 0,
    }
}

/// Gauges settle this long after the ship powers up before they can raise a warning.
const SETTLE: Duration = Duration::from_secs(3);

impl Announcer {
    /// The warning to say now, if any. Each says what is actually happening: nothing is announced
    /// about an unpowered ship (its gauges read 0), shields charging after the generator comes on
    /// aren't "down", and a warning repeats only after its condition clears.
    pub fn check(&mut self, s: &Snapshot, now: Instant) -> Option<String> {
        if !matches!(s.get(id::VEH_PRESENT), Value::Bool(true)) {
            self.active.clear();
            self.powered_since = None;
            self.shields_were_up = false;
            self.engines_since = None;
            self.h2_low_since = None;
            self.qf_low_since = None;
            return None;
        }
        let b = |f| matches!(s.get(f), Value::Bool(true));
        // Power: unknown counts as on (older game builds don't say), off silences everything.
        let powered = ship_powered(s) != Some(false);
        if !powered {
            self.active.clear();
            self.powered_since = None;
            self.shields_were_up = false;
            self.engines_since = None;
            self.h2_low_since = None;
            self.qf_low_since = None;
            return None;
        }
        let since = *self.powered_since.get_or_insert(now);
        let settled = now.duration_since(since) >= SETTLE;

        let hull = fv(s, id::HULL).unwrap_or(1.0);
        let shield = fv(s, id::SHIELD_LEVEL);
        let gen_on = b(id::PWR_SHIELD_GEN);
        if !gen_on {
            self.shields_were_up = false;
            self.active.remove("shields");
        } else if shield.is_some_and(|v| v > 0.3) {
            self.shields_were_up = true;
        }
        let shields_down = gen_on && self.shields_were_up && shield.is_some_and(|v| v < 0.05);
        // Engines: unknown counts as on (older game builds). Hydrogen is only judged with them
        // running for a while; switching them off (before powering down, or sitting in a ship
        // that's on with engines off) silences it.
        let engines = !matches!(s.get(id::PWR_ENGINES), Value::Bool(false));
        if engines {
            self.engines_since.get_or_insert(now);
        } else {
            self.engines_since = None;
            self.active.remove("h2");
        }
        let engines_ready = self.engines_since.is_some_and(|t| now.duration_since(t) >= Duration::from_secs(5));
        let low_for = |since: &mut Option<Instant>, low: bool| {
            if low {
                now.duration_since(*since.get_or_insert(now)) >= LOW_FOR
            } else {
                *since = None;
                false
            }
        };
        let h2 = fv(s, id::H2_FUEL).filter(|_| settled && engines_ready);
        let qf = fv(s, id::QT_FUEL).filter(|_| settled);
        let h2_low = low_for(&mut self.h2_low_since, h2.is_some_and(|v| v < 0.15));
        let qf_low = low_for(&mut self.qf_low_since, qf.is_some_and(|v| v < 0.1));
        // Threat callouts: fire rising from one side.
        let dir = match s.get(id::THR_DIR) {
            Value::F32x4(v) => v.clone(),
            _ => Vec::new(),
        };
        let rising = uv(s, id::THR_TREND) == 3;
        let top = dir.iter().enumerate().fold((0usize, 0f32), |a, (k, v)| if *v > a.1 { (k, *v) } else { a });
        let second = dir.iter().enumerate().filter(|(k, _)| *k != top.0).map(|(_, v)| *v).fold(0f32, f32::max);
        // A side is named only when the hits clearly came from it; otherwise just "taking fire".
        let side = if top.1 > 0.5 && top.1 >= second * 1.5 { top.0.min(3) } else { 4 };
        let side_txt: [&'static str; 5] =
            ["Taking fire from the front.", "Taking fire from behind.", "Taking fire from the left.", "Taking fire from the right.", "Taking fire."];
        // Only when the game itself says you're hit (its HIT warning light): bumps, scrapes, the shield
        // re-powering or hull wear never sound like fire.
        let hit_light = matches!(uv(s, id::ANN_HIT), 3..=6);
        let fire = hit_light && rising && (top.1 > 0.5 || matches!(s.get(id::THR_HITS), Value::I32(n) if *n >= 2));
        let conds: [(&'static str, bool, bool, &'static str); 10] = [
            ("fire", fire, !rising && !hit_light, side_txt[side]),
            ("emp", b(id::EMP), false, "Warning. Power failure."),
            ("missile", matches!(uv(s, id::ANN_MISL), 3..=6), false, "Warning. Incoming missile."),
            ("hull25", settled && hull < 0.25, hull > 0.35, "Warning. Hull integrity critical."),
            ("hull50", settled && hull < 0.5, hull > 0.6, "Hull integrity fifty percent."),
            ("shields", shields_down, shield.is_some_and(|v| v > 0.3), "Shields down."),
            ("h2", h2_low, h2.is_some_and(|v| v > 0.25), "Hydrogen fuel low."),
            ("qtfuel", qf_low, qf.is_some_and(|v| v > 0.2), "Quantum fuel low."),
            ("qtready", uv(s, id::QT_STATE) == 3 && fv(s, id::QT_CALIB).is_some_and(|v| v >= 0.999), uv(s, id::QT_STATE) != 3, "Quantum drive calibrated."),
            ("arrive", uv(s, id::QT_STATE) == 4 && fv(s, id::QT_ETA).is_some_and(|v| v < 5.0 && v > 0.0), uv(s, id::QT_STATE) != 4, "Arriving."),
        ];
        // The ground: the bridge's own warning (flightcalc), and the heights on a landing.
        let gnd = uv(s, id::GND_WARN);
        let landed = b(id::LANDED);
        let mut say = None;
        let ground: [(&'static str, bool, bool, &'static str); 2] = [
            ("pullup", gnd == 3, gnd == 0, "Terrain. Pull up."),
            ("sinkrate", gnd == 2, gnd == 0, "Sink rate."),
        ];
        for (key, on, clear, text) in ground {
            if on && !self.active.contains(key) {
                self.active.insert(key);
                say.get_or_insert_with(|| text.to_owned());
            } else if clear {
                self.active.remove(key);
            }
        }
        let alt = fv(s, id::RADAR_ALT).filter(|a| *a >= 0.0);
        let down = fv(s, id::VSI).is_some_and(|v| v < -0.5);
        if landed {
            if self.low_air && gnd < 2 {
                say.get_or_insert_with(|| "Landed.".to_owned());
            }
            self.low_air = false;
        } else if b(id::VEH_PRESENT) && alt.is_some_and(|a| a < 30.0) {
            self.low_air = true;
        } else if alt.is_some_and(|a| a > 60.0) {
            self.low_air = false;
        }
        if alt.is_none_or(|a| a > 120.0) || landed {
            self.alt_said = None;
        } else if let (Some(a), true, 3) = (alt, down, uv(s, id::GEAR)) {
            for (h, text) in CALLOUTS {
                if a <= h as f32 && self.alt_said.is_none_or(|was| h < was) {
                    self.alt_said = Some(h);
                    // only the lowest crossed (a fast drop doesn't read out every height)
                    if !CALLOUTS.iter().any(|(h2, _)| *h2 < h && a <= *h2 as f32) {
                        say.get_or_insert_with(|| text.to_owned());
                    }
                }
            }
        }
        for (key, on, clear, text) in conds {
            let was = self.active.contains(key);
            // Hysteresis: a warning re-arms only once its clear condition holds (or it simply stops for flags).
            if on && !was {
                self.active.insert(key);
                if say.is_none() {
                    say = Some(text.to_owned());
                }
            } else if was && (clear || (!on && !matches!(key, "hull25" | "hull50" | "shields" | "h2" | "qtfuel" | "fire"))) {
                self.active.remove(key);
            }
        }
        if say.is_some() {
            if self.last_said.is_some_and(|t| now.duration_since(t) < Duration::from_millis(1500)) && !say.as_deref().unwrap_or("").starts_with("Warning") {
                return None;
            }
            self.last_said = Some(now);
        }
        say
    }
}

/// An answer to a copilot question, from the bridge's own fields. Plain sentences, no guessing:
/// what isn't known is said to be unknown.
pub fn answer(q: Question, s: &Snapshot) -> String {
    let st = |f| match s.get(f) {
        Value::Str(v) => v.clone(),
        _ => String::new(),
    };
    let field = |line: &str, i: usize| line.split('|').nth(i).unwrap_or("").to_owned();
    match q {
        Question::Time => crate::crew::set_time(chrono::Utc::now(), false),
        Question::Date => crate::crew::set_time(chrono::Utc::now(), true),
        Question::LocalTime => crate::crew::time_answer("local time", false, &crate::navigator::local_time()),
        Question::Fuel => {
            let mut out = Vec::new();
            if let Some(h) = fv(s, id::H2_FUEL) {
                let mut t = format!("Hydrogen {:.0} percent", h * 100.0);
                if let Some(e) = fv(s, id::H2_ENDURE_S) {
                    t += &format!(", about {:.0} minutes at this rate", e / 60.0);
                }
                out.push(t);
            }
            if let Some(q) = fv(s, id::QT_FUEL) {
                let mut t = format!("Quantum fuel {:.0} percent", q * 100.0);
                if let Some(j) = fv(s, id::QT_JUMPS_LEFT) {
                    t += &format!(", {:.0} jumps like the last one", j.floor());
                }
                out.push(t);
            }
            if out.is_empty() { "No fuel readings yet.".into() } else { out.join(". ") + "." }
        }
        Question::Arrival => {
            if uv(s, id::QT_STATE) == 4 {
                let eta = fv(s, id::QT_ETA).map(|e| if e >= 90.0 { format!("{:.0} minutes", e / 60.0) } else { format!("{e:.0} seconds") });
                let dest = st(id::QT_DEST);
                format!("Arriving{} in {}.", if dest.is_empty() { String::new() } else { format!(" at {dest}") }, eta.unwrap_or_else(|| "a moment".into()))
            } else {
                let to = st(id::VG_ROUTE_TO);
                let d = st(id::VG_ROUTE_DIST);
                if to.is_empty() { "No destination set.".into() } else { format!("{to}, {d}.") }
            }
        }
        Question::AreaScan => {
            if pings(s) {
                let hit = answer(Question::Threats, s);
                format!("Area scanned. Anything out there is on your radar now.{}", if hit == "No incoming fire." { String::new() } else { format!(" {hit}") })
            } else {
                "The scanner's in the ship: take a seat first.".into()
            }
        }
        Question::Hostiles => {
            // The game sends no list of contacts: say what's known, and where to look for the rest.
            let hit = answer(Question::Threats, s);
            let hit = if hit == "No incoming fire." { "Nobody's hitting us right now.".to_owned() } else { hit };
            if pings(s) {
                format!("Radar pinged, so look for contacts there: the ship doesn't pass them to me, and I can't count them. {hit} Say next hostile to lock one.")
            } else {
                format!("I can't tell. I only get what hits us, not who's nearby. {hit}")
            }
        }
        Question::Threats => {
            let rate = fv(s, id::THR_RATE).unwrap_or(0.0);
            if rate < 0.1 {
                return "No incoming fire.".into();
            }
            let dir = match s.get(id::THR_DIR) {
                Value::F32x4(v) => v.clone(),
                _ => Vec::new(),
            };
            let top = dir.iter().enumerate().fold((0usize, 0f32), |a, (k, v)| if *v > a.1 { (k, *v) } else { a }).0;
            let side = ["the front", "behind", "the left", "the right"][top.min(3)];
            let named = field(&st(id::THR0), 0);
            let trend = match uv(s, id::THR_TREND) { 3 => ", and rising", 1 => ", easing", _ => "" };
            format!("Fire from {side}, {rate:.0} hits a minute{trend}.{}", if named.is_empty() { String::new() } else { format!(" Last named: {named}.") })
        }
        Question::Contract => {
            let c = st(id::CON0);
            if c.is_empty() {
                return "No contracts I know of.".into();
            }
            let (title, pay, per) = (field(&c, 0), field(&c, 1), field(&c, 3));
            if pay.is_empty() { format!("{title}. I don't know its pay yet.") } else { format!("{title}, about {pay} credits, {per} a minute.") }
        }
        Question::Trade => {
            let r = st(id::TRD_BEST);
            if r.is_empty() {
                return "No trade runs from here.".into();
            }
            format!("{} to {}, {} credits in about {} minutes.", field(&r, 1), field(&r, 0).split('→').nth(1).unwrap_or("").trim(), field(&r, 2), field(&r, 3))
        }
        Question::Rock => match uv(s, id::MINE_VERDICT) {
            0 => "Check a rock in StarScreen's mining page first.".into(),
            v => format!("{}. {}.", ["", "Skip it", "Marginal", "Crack it"][v.min(3) as usize], st(id::MINE_WHY)),
        },
        Question::Server => {
            let t = st(id::CIG_STATUS_TEXT);
            let region = st(id::SRV_REGION);
            format!("{}{}", if t.is_empty() { "Server status unknown".into() } else { format!("The comm network is {}", t.to_lowercase()) }, if region.is_empty() { ".".into() } else { format!(". You're on {region}.") })
        }
    }
}

/// Whether a radar ping can go out: you're in a seat of a ship with power.
pub fn pings(s: &Snapshot) -> bool {
    uv(s, id::LOCOMOTION) == 3 && ship_powered(s) != Some(false)
}

/// Whether the words ask who's out there: "have any hostiles around?", "scan for nearby enemies".
/// Not "next hostile" or "target the enemy", which are commands.
pub fn hostiles_ask(text: &str) -> bool {
    let t: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let w: Vec<&str> = t.split_whitespace().collect();
    let has = |l: &[&str]| w.iter().any(|x| l.contains(x));
    has(&["hostile", "hostiles", "enemy", "enemies", "bandit", "bandits", "contacts", "bogeys", "bogey"])
        && has(&["scan", "scanning", "ping", "around", "nearby", "near", "any", "detect", "area", "close", "radar", "there"])
        && !has(&["next", "target", "lock", "select", "cycle", "who", "what", "why", "tell", "about", "history", "when"])
}

/// A spoken summary for "status report".
pub fn status_report(s: &Snapshot) -> String {
    let pct = |f| fv(s, f).map(|v| format!("{:.0} percent", v * 100.0));
    let place = match (s.get(id::LOC_PLACE), s.get(id::LOC_BODY)) {
        (Value::Str(p), _) if !p.is_empty() => p.clone(),
        (_, Value::Str(b)) if !b.is_empty() => b.clone(),
        _ => "unknown location".to_owned(),
    };
    let mut parts = Vec::new();
    if let Some(h) = pct(id::HULL) {
        parts.push(format!("Hull {h}"));
    }
    if let Some(sh) = pct(id::SHIELD_LEVEL) {
        parts.push(format!("shields {sh}"));
    }
    if let Some(f) = pct(id::H2_FUEL) {
        parts.push(format!("hydrogen {f}"));
    }
    if let Some(q) = pct(id::QT_FUEL) {
        parts.push(format!("quantum fuel {q}"));
    }
    parts.push(format!("location {place}"));
    parts.join(", ") + "."
}

pub enum Heard {
    Ready,
    Info(String),
    NoRecognizer(String),
    Phrase(String, f32),
    /// Speech the recogniser couldn't match to a command: its best guess.
    Missed(String, f32),
    /// No sound, or too quiet.
    Problem(String),
    /// The loudest the microphone got in the last 5 s, 0..100.
    Level(u8),
    /// The wake word was heard (the tone has played).
    Wake,
}

/// What the app shows about voice commands, to find out why they don't work.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Diag {
    pub running: bool,
    /// Listening for commands; false when the helper only speaks (warnings, the companion).
    pub listening: bool,
    /// "Stop listening" is in force.
    pub paused: bool,
    /// The wake word was heard this session: commands alone count.
    pub awake: bool,
    pub ready: bool,
    pub level: u8,
    pub recogniser: String,
    pub input: String,
    pub error: String,
    pub last: String,
    /// Counts up each time the wake word is heard, and each time a command is acted on, so the app
    /// can flash them; with the command itself.
    pub wake_seq: u32,
    pub cmd_seq: u32,
    pub cmd: String,
}

pub static DIAG: std::sync::LazyLock<std::sync::Mutex<Diag>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(Diag::default()));

pub struct Voice {
    child: Child,
    stdin: ChildStdin,
    /// Stops the Vosk listener, when Vosk is the recogniser.
    vosk_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub rx: mpsc::Receiver<Heard>,
    pub wake: String,
    pub list: Vec<(&'static str, Cmd)>,
}

impl Voice {
    /// Starts the helper. `listen` false: speech only (no microphone).
    /// `engine` "vosk": Vosk listens (Windows and Linux) and the helper only speaks.
    pub fn start(wake: &str, listen: bool, voice_name: Option<&str>, mic: Option<&str>, engine: &str, data_dir: &std::path::Path, volume: u8) -> anyhow::Result<Voice> {
        let vosk = listen && (engine == "vosk" || cfg!(not(windows)));
        #[cfg(windows)]
        let mut cmd = {
            let path = std::env::temp_dir().join("starscreen-voice.ps1");
            std::fs::write(&path, SCRIPT)?;
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"]).arg(&path);
            c
        };
        #[cfg(not(windows))]
        let mut cmd = {
            let mut c = Command::new("sh");
            c.arg("-c").arg(SCRIPT).arg("starscreen-voice");
            c
        };
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console pops up from StarScreen.exe
        }
        let mut child = cmd.spawn()?;
        *DIAG.lock().expect("voice diag") = Diag { running: true, listening: listen, ..Default::default() };
        let mut stdin = child.stdin.take().ok_or_else(|| anyhow::anyhow!("no stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow::anyhow!("no stdout"))?;
        // What the helper complains about (a script that won't start says why here), into the log.
        if let Some(err) = child.stderr.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok).take(60) {
                    let line = line.trim();
                    if !line.is_empty() {
                        tracing::warn!("voice helper: {line}");
                    }
                }
            });
        }
        let (tx, rx) = mpsc::channel();
        let vosk_tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let msg = if line == "READY" {
                    Heard::Ready
                } else if let Some(i) = line.strip_prefix("INFO ") {
                    Heard::Info(i.to_owned())
                } else if let Some(r) = line.strip_prefix("NOREC ") {
                    Heard::NoRecognizer(r.to_owned())
                } else if let Some(h) = line.strip_prefix("HEARD ") {
                    let (text, conf) = h.rsplit_once('|').unwrap_or((h, "1"));
                    Heard::Phrase(text.to_owned(), conf.replace(',', ".").parse().unwrap_or(0.0))
                } else if let Some(h) = line.strip_prefix("MISSED ") {
                    let (text, conf) = h.rsplit_once('|').unwrap_or((h, "0"));
                    let conf: f32 = conf.replace(',', ".").parse().unwrap_or(0.0);
                    // A name on its own is short, so Windows often turns it down while fairly sure:
                    // fairly sure is enough for the companion's name.
                    if is_call(text) && conf >= CALL_MIN_CONF {
                        Heard::Phrase(text.to_owned(), conf)
                    } else {
                        Heard::Missed(text.to_owned(), conf)
                    }
                } else if line == "WAKE" {
                    Heard::Wake
                } else if let Some(p) = line.strip_prefix("PROBLEM ") {
                    Heard::Problem(p.to_owned())
                } else if let Some(l) = line.strip_prefix("LEVEL ") {
                    Heard::Level(l.trim().parse().unwrap_or(0))
                } else {
                    continue;
                };
                if tx.send(msg).is_err() {
                    break;
                }
            }
        });
        let list = grammar_phrases();
        if let Some(v) = voice_name {
            writeln!(stdin, "VOICE {v}")?;
        }
        writeln!(stdin, "VOLUME {}", volume.min(100))?;
        if let Some(m) = mic.filter(|m| !m.trim().is_empty()) {
            writeln!(stdin, "MIC {}", m.trim())?;
        }
        let mut vosk_stop = None;
        if vosk {
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let all: Vec<&'static str> = list.iter().map(|(p, _)| *p).collect();
            crate::vosk::run(data_dir.to_path_buf(), wake.to_owned(), all, mic.map(str::to_owned), vosk_tx, stop.clone());
            vosk_stop = Some(stop);
        } else if listen {
            // Windows speech hears the sound StarScreen captures itself (as Vosk does), sent over
            // 127.0.0.1: the helper's own capture gave some headsets' microphones only silence.
            if cfg!(windows) {
                if let Ok(l) = std::net::TcpListener::bind(("127.0.0.1", 0)) {
                    if let Ok(port) = l.local_addr().map(|a| a.port()) {
                        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                        feed_recogniser(l, mic.map(str::to_owned), stop.clone());
                        vosk_stop = Some(stop);
                        writeln!(stdin, "AUDIO {port}")?;
                    }
                }
            }
            // The acknowledgement sound, for the helper to play.
            let ack = std::env::temp_dir().join("starscreen-ack.wav");
            if std::fs::write(&ack, ACK_WAV).is_ok() {
                writeln!(stdin, "CHIME {}", ack.display())?;
            }
            let all: Vec<&str> = list.iter().map(|(p, _)| *p).collect();
            let quiet: Vec<&str> = list.iter().filter(|(_, c)| matches!(c, Cmd::Talk | Cmd::StopListening | Cmd::SongAsk)).map(|(p, _)| *p).collect();
            writeln!(stdin, "QUIET {}", quiet.join("|"))?;
            let calls = call_phrases();
            if !calls.is_empty() {
                writeln!(stdin, "CALL {}", calls.join("|"))?;
            }
            writeln!(stdin, "PHRASES {}|{}", wake, all.join("|"))?;
        }
        stdin.flush()?;
        Ok(Voice { child, stdin, vosk_stop, rx, wake: wake.to_owned(), list })
    }

    /// Tell the helper to stay silent (no chime) for everything but the resume phrase, or not.
    pub fn set_paused(&mut self, on: bool) {
        PAUSED.store(on, std::sync::atomic::Ordering::Relaxed);
        DIAG.lock().expect("voice diag").paused = on;
        let _ = writeln!(self.stdin, "PAUSE {}", if on { RESUME_PHRASES.join("|") } else { String::new() });
        let _ = self.stdin.flush();
    }

    /// Commands without the wake word, for the rest of the play session (or not).
    pub fn set_awake(&mut self, on: bool) {
        if AWAKE.swap(on, std::sync::atomic::Ordering::Relaxed) == on {
            return;
        }
        DIAG.lock().expect("voice diag").awake = on;
        let _ = writeln!(self.stdin, "AWAKE {}", if on { 1 } else { 0 });
        let _ = self.stdin.flush();
    }

    pub fn say(&mut self, text: &str) {
        let clean: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
        let _ = writeln!(self.stdin, "SAY {clean}");
        let _ = self.stdin.flush();
    }

    /// The command for a recognised sentence ("computer gear down").
    pub fn command_for(&self, sentence: &str) -> Option<(&'static str, Cmd)> {
        let s = sentence.to_lowercase();
        let rest = s.strip_prefix(&self.wake.to_lowercase()).unwrap_or(&s).trim().to_owned();
        if let Some(p) = call_phrases().into_iter().find(|p| *p == rest) {
            return Some((p, Cmd::Talk));
        }
        // Her name and the command in one breath: "nova, play the radio".
        let rest = call_phrases().iter().filter_map(|p| rest.strip_prefix(p)?.strip_prefix(' ')).min_by_key(|r| r.len()).unwrap_or(&rest).to_owned();
        self.list.iter().find(|(p, _)| *p == rest).cloned()
    }
}

/// Captures the microphone and sends it, 16 kHz 16-bit mono, to the speech helper once it connects.
/// A microphone that goes away is opened again every few seconds.
fn feed_recogniser(l: std::net::TcpListener, mic: Option<String>, stop: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    use std::sync::atomic::Ordering;
    std::thread::spawn(move || {
        let Ok((mut sock, _)) = l.accept() else { return };
        let _ = sock.set_nodelay(true);
        let mut bytes: Vec<u8> = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            let mut gone = false;
            let r = crate::voiceaudio::stream_shared(mic.as_deref(), &mut |samples| {
                if stop.load(Ordering::Relaxed) {
                    return false;
                }
                bytes.clear();
                for v in samples {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
                if sock.write_all(&bytes).is_err() {
                    gone = true;
                    return false;
                }
                true
            });
            if gone {
                return; // the helper ended
            }
            if let Err(e) = r {
                tracing::warn!("voice: couldn't capture the microphone for Windows speech: {e:#}");
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

impl Drop for Voice {
    fn drop(&mut self) {
        if let Some(s) = &self.vosk_stop {
            s.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let _ = self.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calling_by_name() {
        *CALL_NAME.lock().unwrap() = "Nova".into();
        assert!(is_call("nova") && is_call("hey nova") && !is_call("nova gear down"));
        *CALL_NAME.lock().unwrap() = String::new();
        assert!(call_phrases().is_empty());
    }

    #[test]
    fn song_asks() {
        for t in ["can you request a song", "could you request a song for me please", "are you able to request songs", "do you take song requests", "request a song on the people's radio", "make a request"] {
            assert!(song_ask(&fold(t, "computer")), "{t}");
        }
        for t in ["play daft punk on the radio", "radio off", "request landing"] {
            assert!(!song_ask(&fold(t, "computer")), "{t}");
        }
    }

    #[test]
    fn the_games_power_off() {
        let mut s = Snapshot::empty();
        for (f, v) in [(id::PWR_PLANTS, true), (id::PWR_COOLERS, true), (id::PWR_LIFE, true), (id::PWR_ENGINES, false), (id::PWR_WEAPONS, false), (id::PWR_SENSORS, false), (id::PWR_GRAVITY, false), (id::PWR_SHIELD_GEN, false)] {
            s.put(f, Value::Bool(v));
        }
        assert_eq!(ship_powered(&s), Some(false));
        assert!(!already(&s, id::PWR_PLANTS, true), "power on must press the key");
        s.put(id::PWR_ENGINES, Value::Bool(true));
        assert_eq!(ship_powered(&s), Some(true));
    }

    #[test]
    fn commands_said_or_written() {
        assert_eq!(command_by_text("Computer, radio off.", "computer").map(|c| c.1), Some(Cmd::Radio(1)));
        assert_eq!(command_by_text("Turn the radio on", "computer").map(|c| c.1), Some(Cmd::Radio(0)));
        assert_eq!(command_by_text("shut off the radio", "computer").map(|c| c.1), Some(Cmd::Radio(1)));
        assert_eq!(command_by_text("lower landing gear below four hundred meters", "computer").map(|c| c.1), Some(Cmd::GearBelow(400)));
        assert_eq!(command_by_text("Lower the landing gear below 400 metres.", "computer").map(|c| c.1), Some(Cmd::GearBelow(400)));
        assert_eq!(command_by_text("gear down below 250 m", "computer").map(|c| c.1), Some(Cmd::GearBelow(250)));
        assert_eq!(command_by_text("launch missile", "computer").map(|c| c.1), Some(Cmd::LaunchMissile));
        assert!(matches!(command_by_text("lock", "computer").map(|c| c.1), Some(Cmd::Action { action: "v_target_under_reticle", .. })));
        assert!(matches!(command_by_text("target lock", "computer").map(|c| c.1), Some(Cmd::Action { action: "v_target_under_reticle", .. })));
        assert!(matches!(command_by_text("gimbal lock", "computer").map(|c| c.1), Some(Cmd::Action { action: "v_weapon_gimbals_state_toggle", want: Some(true), .. })));
        assert!(matches!(command_by_text("gimbal", "computer").map(|c| c.1), Some(Cmd::Action { action: "v_weapon_gimbals_state_toggle", want: Some(true), .. })));
        assert!(matches!(command_by_text("Could you raise the shields for me, please?", "computer").map(|c| c.1), Some(Cmd::Action { action: "v_power_toggle_shields", want: Some(true), .. })));
        for t in ["please play some music", "Play radio.", "Put on the radio"] {
            assert_eq!(command_by_text(t, "computer").map(|c| c.1), Some(Cmd::Radio(0)), "{t}");
        }
        assert_eq!(command_by_text("Stay alive.", "computer").map(|c| c.1), Some(Cmd::StayAlive(true)));
        assert_eq!(command_by_text("cancel stay alive", "computer").map(|c| c.1), Some(Cmd::StayAlive(false)));
        assert_eq!(command_by_text("I'm back", "computer").map(|c| c.1), Some(Cmd::StayAlive(false)));
        assert_eq!(command_by_text("panic mode", "computer").map(|c| c.1), Some(Cmd::Panic));
        for p in ["jump", "engage", "Engage jump"] {
            assert_eq!(command_by_text(p, "computer").map(|c| c.1), Some(Cmd::Jump), "{p}");
        }
        assert!(matches!(command_by_text("prepare to jump", "computer").map(|c| c.1), Some(Cmd::Action { action: "v_set_quantum_mode", .. })));
        assert!(matches!(command_by_text("exit seat", "computer").map(|c| c.1), Some(Cmd::Hold { action: "pl_exit", .. })));
        assert_eq!(command_by_text("abort jump", "computer").map(|c| c.1), Some(Cmd::AbortJump));
        for (t, i) in [("Play TPR.", 0), ("Play T.P.R.", 0), ("Play The People's Radio", 0), ("Play HCN 1", 1), ("Could you play H.C.N. One please?", 1), ("Computer, play HCN Radio Two", 2), ("Tune to 319.7", 3), ("play HCN Beats", 4), ("Play HCN Classical.", 5)] {
            assert_eq!(command_by_text(t, "computer").map(|c| c.1), Some(Cmd::Station(i)), "{t}");
        }
        assert!(matches!(command_by_text("play daft punk on the radio", "computer").map(|c| c.1), Some(Cmd::RadioRequest(_))));
        assert!(companion_commands().contains(&"play tpr") && companion_commands().contains(&"play hcn 1"));
        assert_eq!(command_by_text("tell me about the people's radio", "computer"), None);
        assert!(companion_commands().contains(&"play the radio"));
        assert!(!companion_commands().contains(&"stop listening"));
        // Every phrase once.
        let p = phrases();
        for (i, (a, _)) in p.iter().enumerate() {
            assert!(!p[..i].iter().any(|(b, _)| b == a), "{a} twice");
        }
    }

    #[test]
    fn the_acknowledgement_sound() {
        let (v, rate) = ack_samples();
        assert_eq!(rate, 22050);
        assert!(v.len() > 10000 && v.iter().any(|x| x.unsigned_abs() > 3000));
    }

    #[test]
    fn copilot_answers() {
        let mut s = Snapshot::empty();
        s.put(id::H2_FUEL, Value::F32(0.62));
        s.put(id::H2_ENDURE_S, Value::F32(1800.0));
        s.put(id::QT_FUEL, Value::F32(0.4));
        s.put(id::QT_JUMPS_LEFT, Value::F32(2.6));
        assert_eq!(answer(Question::Fuel, &s), "Hydrogen 62 percent, about 30 minutes at this rate. Quantum fuel 40 percent, 2 jumps like the last one.");
        s.put(id::THR_RATE, Value::F32(14.0));
        s.put(id::THR_DIR, Value::F32x4(vec![0.1, 0.0, 1.0, 0.0]));
        s.put(id::THR_TREND, Value::U8(3));
        s.put(id::THR0, Value::Str("VoidKestrel|Hornet|disabled you|0".into()));
        assert_eq!(answer(Question::Threats, &s), "Fire from the left, 14 hits a minute, and rising. Last named: VoidKestrel.");
        s.put(id::TRD_BEST, Value::Str("Area18 → Everus Harbor|Medical Supplies|16330|22|44536|46".into()));
        assert_eq!(answer(Question::Trade, &s), "Medical Supplies to Everus Harbor, 16330 credits in about 22 minutes.");
    }

    #[test]
    fn phrases_are_unique() {
        let p = phrases();
        let mut seen = std::collections::HashSet::new();
        for (ph, _) in &p {
            assert!(seen.insert(*ph), "duplicate phrase {ph}");
        }
    }

    #[test]
    fn a_warning_speaks_once_until_it_clears() {
        let mut a = Announcer::default();
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::ANN_MISL, Value::U8(5));
        let t = Instant::now();
        assert_eq!(a.check(&s, t).as_deref(), Some("Warning. Incoming missile."));
        assert_eq!(a.check(&s, t + Duration::from_secs(1)), None);
        s.put(id::ANN_MISL, Value::U8(1));
        assert_eq!(a.check(&s, t + Duration::from_secs(2)), None);
        s.put(id::ANN_MISL, Value::U8(5));
        assert!(a.check(&s, t + Duration::from_secs(3)).is_some());
    }

    #[test]
    fn no_false_warnings_from_power_or_charging_shields() {
        let mut a = Announcer::default();
        let mut s = Snapshot::empty();
        let t = Instant::now();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        // Ship off: the gauges read 0, nothing is said.
        s.put(id::PWR_PLANTS, Value::Bool(false));
        s.put(id::H2_FUEL, Value::F32(0.0));
        s.put(id::QT_FUEL, Value::F32(0.0));
        assert_eq!(a.check(&s, t), None);
        // Power on: the gauges come up; still nothing while they settle, then nothing (they're full).
        s.put(id::PWR_PLANTS, Value::Bool(true));
        assert_eq!(a.check(&s, t + Duration::from_secs(1)), None);
        s.put(id::H2_FUEL, Value::F32(0.9));
        s.put(id::QT_FUEL, Value::F32(0.8));
        assert_eq!(a.check(&s, t + Duration::from_secs(5)), None);
        // Shields switched on: they charge from 0. Not "down".
        s.put(id::PWR_SHIELD_GEN, Value::Bool(true));
        s.put(id::SHIELD_LEVEL, Value::F32(0.0));
        assert_eq!(a.check(&s, t + Duration::from_secs(6)), None);
        s.put(id::SHIELD_LEVEL, Value::F32(0.8));
        assert_eq!(a.check(&s, t + Duration::from_secs(9)), None);
        // Knocked down by fire: now it is.
        s.put(id::SHIELD_LEVEL, Value::F32(0.02));
        assert_eq!(a.check(&s, t + Duration::from_secs(12)).as_deref(), Some("Shields down."));
        // Ship off again with low readings: silence.
        s.put(id::PWR_PLANTS, Value::Bool(false));
        s.put(id::H2_FUEL, Value::F32(0.0));
        assert_eq!(a.check(&s, t + Duration::from_secs(20)), None);
        // Really low on fuel while flying: said once, after the settle.
        s.put(id::PWR_PLANTS, Value::Bool(true));
        s.put(id::H2_FUEL, Value::F32(0.1));
        assert_eq!(a.check(&s, t + Duration::from_secs(21)), None);
        assert_eq!(a.check(&s, t + Duration::from_secs(25)), None);
        assert_eq!(a.check(&s, t + Duration::from_secs(27)), None);
        assert_eq!(a.check(&s, t + Duration::from_secs(29)), None);
        assert_eq!(a.check(&s, t + Duration::from_secs(30)).as_deref(), Some("Hydrogen fuel low."));
    }

    #[test]
    fn heights_are_called_on_a_gear_down_descent() {
        let mut a = Announcer::default();
        let mut s = Snapshot::empty();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::GEAR, Value::U8(3));
        s.put(id::VSI, Value::F32(-3.0));
        let t = Instant::now();
        let mut heard = Vec::new();
        for (i, h) in [150.0f32, 110.0, 95.0, 70.0, 45.0, 28.0, 18.0, 9.0, 5.0].iter().enumerate() {
            s.put(id::RADAR_ALT, Value::F32(*h));
            if let Some(w) = a.check(&s, t + Duration::from_secs(4 + 3 * i as u64)) {
                heard.push(w);
            }
        }
        assert_eq!(heard, ["One hundred.", "Fifty.", "Thirty.", "Twenty.", "Ten."]);
        // Gear up: no callouts.
        let mut b = Announcer::default();
        s.put(id::GEAR, Value::U8(1));
        s.put(id::RADAR_ALT, Value::F32(40.0));
        assert_eq!(b.check(&s, t + Duration::from_secs(10)), None);
    }

    #[test]
    fn no_hydrogen_warning_with_the_engines_off() {
        let mut a = Announcer::default();
        let mut s = Snapshot::empty();
        let t = Instant::now();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::PWR_PLANTS, Value::Bool(true));
        // Sat in a ship that's on, engines off: the gauge reads 0.
        s.put(id::PWR_ENGINES, Value::Bool(false));
        s.put(id::H2_FUEL, Value::F32(0.0));
        for k in 0..30 {
            assert_eq!(a.check(&s, t + Duration::from_secs(k)), None);
        }
        // Engines on, full tank, then engines off before powering down: the gauge drops.
        s.put(id::PWR_ENGINES, Value::Bool(true));
        s.put(id::H2_FUEL, Value::F32(0.9));
        for k in 30..40 {
            assert_eq!(a.check(&s, t + Duration::from_secs(k)), None);
        }
        s.put(id::H2_FUEL, Value::F32(0.0));
        assert_eq!(a.check(&s, t + Duration::from_millis(40_200)), None);
        s.put(id::PWR_ENGINES, Value::Bool(false));
        for k in 41..60 {
            assert_eq!(a.check(&s, t + Duration::from_secs(k)), None);
        }
    }

    #[test]
    fn fire_names_a_side_only_when_it_is_clear() {
        let mut a = Announcer::default();
        let mut s = Snapshot::empty();
        let t = Instant::now();
        s.put(id::VEH_PRESENT, Value::Bool(true));
        s.put(id::THR_TREND, Value::U8(3));
        s.put(id::THR_HITS, Value::I32(4));
        s.put(id::THR_DIR, Value::F32x4(vec![1.0, 0.9, 0.0, 0.0]));
        // Without the game's HIT light: nothing.
        assert_eq!(a.check(&s, t), None);
        let mut a = Announcer::default();
        s.put(id::ANN_HIT, Value::U8(6));
        assert_eq!(a.check(&s, t).as_deref(), Some("Taking fire."));
        let mut a = Announcer::default();
        s.put(id::THR_DIR, Value::F32x4(vec![0.1, 1.0, 0.0, 0.0]));
        assert_eq!(a.check(&s, t).as_deref(), Some("Taking fire from behind."));
    }

    #[test]
    fn asking_for_hostiles_gets_a_real_answer() {
        for t in ["Have any hostiles around?", "Scan for nearby hostiles.", "Are there any enemies near us?", "scan the area for contacts"] {
            assert!(hostiles_ask(t), "{t}");
        }
        for t in ["next hostile", "target the nearest enemy", "Who are the enemies of the Nine Tails?", "scan that rock"] {
            assert!(!hostiles_ask(t), "{t}");
        }
        assert!(matches!(commands_by_text("scan for nearby hostiles", "computer")[..], [(_, Cmd::Ask(Question::Hostiles))]));
        let mut s = Snapshot::empty();
        assert!(answer(Question::Hostiles, &s).starts_with("I can't tell."), "on foot");
        s.put(id::LOCOMOTION, Value::U8(3));
        s.put(id::THR_RATE, Value::F32(14.0));
        s.put(id::THR_DIR, Value::F32x4(vec![0.1, 1.0, 0.0, 0.0]));
        let a = answer(Question::Hostiles, &s);
        assert!(a.starts_with("Radar pinged") && a.contains("Fire from behind"), "{a}");
    }

    #[test]
    fn gear_down_is_skipped_when_the_gear_is_already_down() {
        let mut s = Snapshot::empty();
        s.put(id::GEAR, Value::U8(3));
        assert!(already(&s, id::GEAR, true));
        assert!(!already(&s, id::GEAR, false));
    }
}
