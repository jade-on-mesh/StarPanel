#![cfg_attr(all(windows, feature = "app"), windows_subsystem = "windows")]
//! StarScreen bridge: connects to the Star Citizen telemetry service on this PC and feeds
//! ESP32 touchscreen panels over USB serial.
//!
//! Unofficial and independent. Not endorsed or supported by Cloud Imperium Games or Roberts
//! Space Industries. Uses the Star Citizen SDK crates under the Star Citizen Developer Terms.

mod body;
mod coord;
mod custompage;
mod usertheme;
mod voicecat;
mod watches;
mod orglogo;
mod landing;
mod demo;
mod extras;
mod fields_gen;
mod gamelog;
mod logbook;
mod datacore;
mod p4k;
mod scfiles;
mod rig;
mod roommap;
mod roomplan;
mod station;
mod gamedata;
mod flightcalc;
mod flightmap;
mod threat;
mod comms;
mod lights;
mod ticker;
mod shaker;
mod sounds;
mod replay3d;
mod career;
mod a11y;
mod actions;
mod combat;
mod debrief;
mod sessions;
mod contracts;
mod patchcheck;
mod outputs;
mod overlay;
mod cigstatus;
mod panels;
mod planet;
mod passphrase;
mod plan;
mod paths;
mod recorder;
mod shipmodel;
mod keybinds;
mod life;
mod situation;
#[cfg(windows)]
mod tray;
#[cfg(all(windows, feature = "app"))]
mod window;
mod snapshot;
mod trade;
mod voice;
mod voiceaudio;
mod vosk;
mod companion;
mod crew;
mod instructor;
mod inventory;
mod itemfinder;
mod uexask;
mod localllm;
mod localvoice;
mod lore;
mod lorebook;
mod loot;
mod radio;
mod stations;
mod themes;
mod wifi;
mod wing;
mod update;
mod app;
mod planetfab;
mod placepics;
mod navcore;
mod navigator;
mod showloc;
mod starmap;
mod storage;
mod usercfg;
mod refinery;
mod holo;
mod hololines;
mod objectives;
mod takeoff;
mod mining;
mod mining_table;
mod weapons;
mod flasher;
mod services;
mod sheets;
mod shoplist;
mod starglance;
// VerseGuide's card on the MSN page. Its data reaches StarScreen through VerseMFD's reviewed
// "StarScreen touchscreens" module (VerseGuide's terms); reading VerseGuide Desktop directly is
// development-only.
#[cfg_attr(not(feature = "verseguide-dev"), allow(dead_code))]
mod timers;
mod verseguide;
mod versemfd_link;
mod wikelo;
mod wire;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::Parser;
use sc_telemetry_client::{stream, trigger_game_action, ConnectionStatus, ContractLatch, Passphrase};
use sc_telemetry_mock::{AfterFrames, MockServer};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use panels::{ActionRequest, Published};
use wire::{status, LinkState};

#[cfg(not(feature = "verseguide-dev"))]
const VERSION: &str = concat!("starscreen-bridge ", env!("CARGO_PKG_VERSION"));
#[cfg(feature = "verseguide-dev")]
const VERSION: &str = concat!("starscreen-bridge ", env!("CARGO_PKG_VERSION"), " (VerseGuide development build)");

#[derive(Parser, Debug)]
#[command(name = "starscreen-bridge", version, about = "Feeds StarScreen touchscreen panels from the Star Citizen telemetry service on this PC.")]
struct Args {
    /// Run a scripted demo flight instead of connecting to the game.
    #[arg(long)]
    demo: bool,
    /// With --demo: fly only this maker's ship (DRAK, ORIG, AEGS, MISC, RSI, ANVL).
    #[arg(long, value_name = "CODE")]
    demo_ship: Option<String>,
    /// With --demo: run the flight this many times faster (for recording test data).
    #[arg(long, default_value_t = 1, value_name = "N")]
    demo_speed: u64,
    /// Replay a capture file recorded with the StarDeck/SDK capture tool instead of the game.
    #[arg(long, value_name = "FILE")]
    replay: Option<PathBuf>,
    /// Address of the game's telemetry service.
    #[arg(long, default_value = "127.0.0.1:2942")]
    addr: String,
    /// Telemetry passphrase. If omitted: $VMFD_PASSPHRASE, then the game profile.
    #[arg(long)]
    passphrase: Option<String>,
    /// Star Citizen install folder, if not in C:\Program Files\Roberts Space Industries (on Linux: the
    /// StarCitizen folder or the Wine prefix, if not found in the usual prefixes).
    #[arg(long, value_name = "DIR")]
    game_dir: Option<PathBuf>,
    /// Only use these serial ports (e.g. --port COM5 --port COM7, or /dev/ttyACM0 on Linux). Default: scan USB serial ports.
    #[arg(long = "port", value_name = "PORT")]
    ports: Vec<String>,
    /// Scan every serial port, not only ESP32-style USB serial chips.
    #[arg(long)]
    scan_all: bool,
    /// Draw your actual ship (and a target's) on the panels' hologram, from FleetYards.net's public
    /// 3D models downloaded beforehand with --fetch-models. Uses the cache only: the bridge never
    /// tells FleetYards which ship you're flying. Without it the panels show a generic ship.
    #[arg(long)]
    ship_models: bool,
    /// Download ship models from FleetYards.net into the cache and exit: "all" (every ship; a few
    /// hundred MB) or names separated by commas, e.g. --fetch-models "Cutlass Black,Gladius".
    #[arg(long, value_name = "SHIPS")]
    fetch_models: Option<String>,
    /// Where --ship-models keeps its files. Default: the models folder in StarScreen's data folder.
    #[arg(long, value_name = "DIR")]
    model_cache: Option<PathBuf>,
    /// Don't look for panels at all (useful with --record-wire).
    #[arg(long)]
    no_scan: bool,
    /// Serial speed for panels behind a USB-serial chip. Native-USB panels ignore it.
    #[arg(long, default_value_t = 921_600)]
    baud: u32,
    /// Record the byte stream a full panel would receive, for the desktop simulator.
    #[arg(long, value_name = "FILE")]
    record_wire: Option<PathBuf>,
    /// Let phones and tablets running the StarScreen Android app join as panels over Wi-Fi (local
    /// network only; pair them with the code in StarScreen's Options or `--wifi-code`).
    #[arg(long)]
    wifi: bool,
    /// The TCP port Wi-Fi panels connect to.
    #[arg(long, default_value_t = wifi::DEFAULT_PORT, value_name = "PORT")]
    wifi_port: u16,
    /// Print the Wi-Fi pairing code and paired devices, then exit.
    #[arg(long)]
    wifi_code: bool,
    /// Don't move pages to fit the situation (on foot, combat, quantum, trading, a new contract...).
    #[arg(long)]
    no_situation: bool,
    /// The approach and landing card on Flight and Navigation, and landing grades (off unless set).
    #[arg(long)]
    landing_guide: bool,
    /// Stop after this many seconds (handy with --record-wire).
    #[arg(long, value_name = "SECS")]
    seconds: Option<u64>,
    /// List serial ports and exit.
    #[arg(long)]
    list_ports: bool,

    /// Give a panel its pages, first one shown at start: --role COM5=FLT,NAV (repeatable).
    #[arg(long = "role", value_name = "PORT=PAGES")]
    roles: Vec<String>,
    /// Make panels follow each other's page: --mirror COM5,COM7 (repeatable).
    #[arg(long = "mirror", value_name = "PORTS")]
    mirrors: Vec<String>,
    /// Picking a page another panel shows gives that panel your old page (by default the other
    /// panel keeps its page).
    #[arg(long)]
    swap: bool,
    /// No longer needed (panels don't swap unless --swap); kept so old shortcuts still start.
    #[arg(long, hide = true)]
    no_swap: bool,
    /// The panel voice page changes go to, by port ("COM12"); otherwise the panel touched last.
    #[arg(long, value_name = "PORT")]
    voice_panel: Option<String>,

    /// Don't record flights.
    #[arg(long)]
    no_record: bool,
    /// Where flights are recorded. Default: the flights folder in StarScreen's data folder.
    #[arg(long, value_name = "DIR")]
    flights: Option<PathBuf>,
    /// Read kills, deaths and destroyed ships from the game's own Game.log for the combat log.
    /// Off by default: Game.log isn't one of the SDK's interfaces.
    #[arg(long)]
    game_log: bool,

    /// Trade prices from UEX (uexcorp.space) for the TRADE page. Contacts api.uexcorp.uk when you
    /// arrive somewhere new.
    #[arg(long)]
    trade: bool,

    /// See who in your wing is online and ping them, through a relay: --wing HOST:7741 (needs
    /// --wing-key and --wing-handle). Only your handle and pings are sent: no game data.
    #[arg(long, value_name = "HOST:PORT")]
    wing: Option<String>,
    /// The wing's shared phrase. Only bridges with the same phrase can read each other.
    #[arg(long, value_name = "PHRASE")]
    wing_key: Option<String>,
    /// A name for the wing shown on the panels.
    #[arg(long, value_name = "NAME", default_value = "Wing")]
    wing_name: String,
    /// The name your wing sees (typed here: nothing from the game is shared with your wing).
    #[arg(long, value_name = "NAME", default_value = "")]
    wing_handle: String,
    /// Send every field to an MQTT broker on this PC or your network (Home Assistant, Node-RED,
    /// SimHub's MQTT plugin): HOST or HOST:PORT. Topics are <prefix>/<field name>, retained.
    #[arg(long, value_name = "HOST[:PORT]")]
    mqtt: Option<String>,
    /// The MQTT topic prefix.
    #[arg(long, value_name = "PREFIX", default_value = "starscreen")]
    mqtt_prefix: String,
    /// MQTT user name, if the broker needs one (the password comes from STARSCREEN_MQTT_PASSWORD).
    #[arg(long, value_name = "NAME")]
    mqtt_user: Option<String>,
    /// Send the whole state as JSON over UDP ten times a second, to HOST:PORT on this PC or your
    /// network (for SimHub dashboards and other tools).
    #[arg(long, value_name = "HOST:PORT")]
    udp_json: Option<String>,
    /// Crew mode: your seat ("Pilot", "Gunner", "Engineer"...). Your crew sees your seat and the
    /// calls you press; nothing from the game is shared.
    #[arg(long, value_name = "SEAT", default_value = "")]
    crew_seat: String,
    /// Also run a wing relay here, e.g. --wing-relay 0.0.0.0:7741 (others need to reach this PC).
    #[arg(long, value_name = "ADDR")]
    wing_relay: Option<String>,

    /// Voice commands and spoken warnings on this PC ("computer, show map").
    #[arg(long)]
    voice: bool,
    /// Spoken warnings only (no microphone).
    #[arg(long)]
    speech: bool,
    /// The wake word for voice commands.
    #[arg(long, value_name = "WORD", default_value = "computer")]
    wake: String,
    /// Part of the name of the Windows voice to speak with, e.g. "Zira".
    #[arg(long, value_name = "NAME")]
    tts_voice: Option<String>,
    /// The microphone for voice commands (its name, as in the app's list or --list-mics); default:
    /// the Windows default input.
    #[arg(long, value_name = "NAME")]
    mic: Option<String>,
    /// The speech recogniser for voice commands: "windows" (Windows' own) or "vosk" (offline,
    /// downloaded from the app; the only one on Linux).
    #[arg(long, value_name = "ENGINE", default_value = "windows")]
    voice_engine: String,
    /// The on-foot body: "auto" (the character you made), "female" or "male".
    #[arg(long, value_name = "BODY", default_value = "auto")]
    body: String,
    /// Draw the quantum tunnel on the panels in their theme's colours.
    #[arg(long)]
    qt_theme_colors: bool,
    /// Microphone sensitivity, percent (25-400; 100 as the microphone gives it).
    #[arg(long, value_name = "PERCENT", default_value_t = 100)]
    mic_gain: u16,
    /// How loud the Windows (or Linux) voice speaks, 0-100.
    #[arg(long, value_name = "PERCENT", default_value_t = 100)]
    tts_volume: u8,
    /// Build the moving hologram for a ship class from this Data.p4k, print what moves, then exit
    /// (for checking new ships; e.g. --check-rig MISC_Reliant --p4k "C:\...\LIVE\Data.p4k").
    #[arg(long, value_name = "CLASS", hide = true)]
    check_rig: Option<String>,
    #[arg(long, value_name = "FILE", hide = true)]
    p4k: Option<PathBuf>,
    /// Don't use the game's own ship models (moving gear, wings...) for the hologram.
    #[arg(long)]
    no_game_models: bool,
    /// List the audio inputs voice commands can use, then exit (Windows).
    #[arg(long)]
    list_mics: bool,

    /// Flash a panel over USB: lists the ports, finds the chip and writes the image from the
    /// firmware folder next to the exe. Give a file to flash that one instead.
    #[arg(long, value_name = "FILE", num_args = 0..=1, default_missing_value = "")]
    flash: Option<String>,
    /// With --flash: the port (COM23 or just 23; on Linux /dev/ttyACM0 or ttyACM0).
    #[arg(long, value_name = "PORT")]
    flash_port: Option<String>,
    /// With --flash: the board (waveshare7, crow35, cyd40), when it can't be told from the chip.
    #[arg(long, value_name = "BOARD")]
    flash_board: Option<String>,
    /// With --flash: don't ask before writing.
    #[arg(long)]
    yes: bool,

    /// Don't check GitHub for a new release when the bridge starts (and every six hours).
    #[arg(long)]
    no_update_check: bool,
    /// Update this bridge to the newest release on GitHub now, then carry on with it.
    #[arg(long)]
    update: bool,
    /// The GitHub repository releases come from.
    #[arg(long, value_name = "OWNER/REPO", default_value = update::DEFAULT_REPO)]
    update_repo: String,

    /// Show your Starglance fleet's wingmates (ship, place, hull, shields) on the WING page and the
    /// map, read from the Starglance app running on this PC.
    #[arg(long)]
    starglance: bool,
    /// The port Starglance's cockpit listens on.
    #[arg(long, value_name = "PORT", default_value_t = 8740)]
    starglance_port: u16,
    /// Which of your Starglance fleets, by its hub address (default: the first one this PC sends to).
    #[arg(long, value_name = "HUB")]
    starglance_hub: Option<String>,
    /// Whom to show: your own wing (default) or everyone online in the fleet.
    #[arg(long, value_name = "WHO", default_value = "wing", value_parser = ["wing", "fleet"])]
    starglance_show: String,

    /// Take VerseGuide's location card, directions, heading guide and sun from VerseMFD, through
    /// its "StarScreen touchscreens" module (integrations/versemfd-module), instead of StarScreen's own
    /// navigation (which stays on for the destination picker and the rest).
    #[arg(long)]
    versemfd: bool,
    /// Don't press a button's keyboard key when the game won't take its action over telemetry.
    #[arg(long)]
    no_action_keys: bool,
    /// Distances from 10 million km in astronomical units (AU), plain km below: no Mm or Gm.
    #[arg(long)]
    distance_au: bool,
    /// Don't watch the clipboard for /showlocation positions (StarScreen's own navigation).
    #[arg(long)]
    no_showlocation: bool,
    /// The panels' Locate button doesn't type /showlocation into the game.
    #[arg(long)]
    no_locate_keys: bool,
    /// The port the VerseMFD module connects to (127.0.0.1 only).
    #[arg(long, value_name = "PORT", default_value_t = 2955)]
    versemfd_port: u16,
    /// Where PlanetFab (gitlab.com/LordSkippy/PlanetFab) saves its maps, for the real surface of the
    /// body you're on. Default: Documents\PlanetFab. Only equirectangular exports are used.
    #[arg(long, value_name = "DIR")]
    planetfab_dir: Option<PathBuf>,

    /// Development build: show VerseGuide Desktop's location card, directions, heading guide and
    /// sun on the panels (needs a VerseGuide Desktop developer build with its Local API on).
    #[cfg(feature = "verseguide-dev")]
    #[arg(long)]
    verseguide: bool,
    /// The port of VerseGuide Desktop's Local API.
    #[cfg(feature = "verseguide-dev")]
    #[arg(long, value_name = "PORT", default_value_t = 2950)]
    verseguide_port: u16,
}

enum Source {
    Game,
    Demo(#[allow(dead_code)] MockServer),
    Replay(#[allow(dead_code)] MockServer),
}

/// A line in two panel fields: the first up to 63 bytes, cut after a space; the rest in the second.
fn split_field(s: &str) -> (String, String) {
    if s.len() <= 63 {
        return (s.to_owned(), String::new());
    }
    let head = wire::truncate_utf8(s, 63);
    let cut = head.rfind(' ').filter(|&i| i > 20).map_or(head.len(), |i| i + 1);
    (s[..cut].to_owned(), wire::truncate_utf8(&s[cut..], 63).to_owned())
}

#[tokio::main]
async fn main() -> Result<()> {
    // StarScreen.exe (the app build) started with no options, from Windows' Run key (--background)
    // or after saving its settings (--app-restart): run with the options saved in its window.
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let app_flags = ["--app", "--background", "--app-restart"];
    let app_mode = (cfg!(feature = "app") && raw.is_empty()) || (!raw.is_empty() && raw.iter().all(|a| app_flags.contains(&a.as_str())));
    let background = raw.iter().any(|a| a == "--background");
    let filter = || tracing_subscriber::EnvFilter::try_from_env("VMFD_LOG").unwrap_or_else(|_| "info,h2=warn,tower=warn,hyper=warn".into());
    if app_mode {
        tracing_subscriber::fmt().with_env_filter(filter()).with_target(false).with_ansi(false).with_writer(app::LogWriter::new()).init();
        if raw.iter().any(|a| a == "--app-restart") {
            // Wait for the copy that's restarting to let go of the window's port.
            for _ in 0..50 {
                if std::net::TcpListener::bind(("127.0.0.1", app::PORT)).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        } else if app::already_running() {
            return Ok(());
        }
    } else {
        tracing_subscriber::fmt().with_env_filter(filter()).with_target(false).init();
    }

    let args = if app_mode { Args::parse_from(app::args_for(&app::load_settings())) } else { Args::parse() };
    let updater = update::Updater::new(&args.update_repo, env!("CARGO_PKG_VERSION"));
    if args.update {
        updater.check(true)?;
        match updater.latest() {
            Some(r) if update::is_newer(&r.version, &updater.current) => {
                println!("Updating the bridge from {} to {}…", updater.current, r.version);
                updater.update_bridge()?;
            }
            Some(r) => println!("This bridge is up to date ({}).", r.version),
            None => println!("No releases on GitHub yet."),
        }
    }
    if let Some(f) = &args.flash {
        let file = (!f.is_empty()).then(|| PathBuf::from(f));
        if let Err(e) = flasher::run(file, args.flash_port.as_deref(), args.flash_board.as_deref(), args.yes) {
            eprintln!("\nFlashing failed: {e:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if args.list_ports {
        panels::list_ports();
        return Ok(());
    }
    if let Some(class) = &args.check_rig {
        let p4k = args.p4k.clone().ok_or_else(|| anyhow::anyhow!("--check-rig needs --p4k"))?;
        let dd = paths::data_dir();
        let gd = match gamedata::cached(&dd, &p4k) {
            Some(g) if !g.vehicles.is_empty() => g,
            _ => gamedata::read_and_cache(&dd, &p4k)?,
        };
        println!("{} vehicles in the game data", gd.vehicles.len());
        let classes: Vec<String> = if class == "all" { let mut v: Vec<String> = gd.vehicles.keys().cloned().collect(); v.sort(); v } else { class.split(',').map(str::to_owned).collect() };
        let mut files = None;
        for c in classes {
            let Some((key, v)) = rig::lookup(&gd.vehicles, &c) else {
                println!("{c}: not a vehicle in the game data");
                continue;
            };
            let t = std::time::Instant::now();
            match rig::get(&mut files, &dd, &p4k, &key, v, &gd.gear_adb) {
                Ok(r) => {
                    println!(
                        "{key}: {} triangles, {} parts, gear {} tracks ({:.1} s), vtol {} ({:.1} s), transform {} ({:.1} s); {} segments, {} faces, {} points; {:.1} s",
                        r.tris, r.parts.len(), r.states[0].tracks.len(), r.states[0].secs, r.states[1].tracks.len(), r.states[1].secs, r.states[2].tracks.len(), r.states[2].secs,
                        r.segs.len(), r.faces.len(), r.npoints, t.elapsed().as_secs_f32()
                    );
                    // What moves each state, and how the bridge drives it: for ships that change
                    // shape wrongly (or not at all).
                    let lc = key.to_ascii_lowercase();
                    let drive = if rig::transform_by_button(&lc) { "the transform button (followed here)" } else { "the game's transformation, else VTOL" };
                    for (n, st) in ["gear", "vtol", "transform"].iter().zip(&r.states) {
                        if !st.from.is_empty() {
                            println!("  {n}: {}", st.from.join(", "));
                        }
                    }
                    if !r.states[2].tracks.is_empty() {
                        println!("  transform follows {drive}{}", if rig::starts_transformed(&lc) { "; starts transformed" } else { "" });
                    }
                    if !r.unused_groups.is_empty() {
                        println!("  groups that move nothing: {}", r.unused_groups.join(", "));
                    }
                }
                Err(e) => println!("{key}: {e:#}"),
            }
        }
        return Ok(());
    }
    if args.list_mics {
        let mics = voice::list_mics();
        if mics.is_empty() {
            println!("No audio inputs found (voice commands need Windows).");
        }
        for m in mics {
            println!("{m}");
        }
        return Ok(());
    }
    if args.wifi_code {
        let st = wifi::load_store();
        println!("Wi-Fi pairing code: {}", st.code);
        if let Some(a) = wifi::local_addr() {
            println!("This computer: {a} port {}", args.wifi_port);
        }
        for d in &st.devices {
            println!("paired: {} ({})", d.name, d.id);
        }
        return Ok(());
    }

    if let Some(which) = &args.fetch_models {
        let dir = args.model_cache.clone().unwrap_or_else(shipmodel::FleetYards::default_dir);
        let fy = shipmodel::FleetYards::new(dir.clone())?;
        println!("Downloading ship models from FleetYards.net into {}", dir.display());
        let n = fy.fetch(which)?;
        println!("{n} model(s) cached. Run the bridge with --ship-models to use them.");
        return Ok(());
    }

    println!("{VERSION}: unofficial StarScreen bridge for Star Citizen telemetry.");
    println!("Not endorsed or supported by Cloud Imperium Games. Telemetry stays on this PC and your panels.");

    // Pick the source.
    let (source, addr, pass) = if args.demo {
        let ships: Vec<&'static demo::DemoShip> = match &args.demo_ship {
            // A test hook: VMFD_DEMO_CLASS flies the demo in any ship class (for chasing a ship's model).
            Some(_) | None if std::env::var("VMFD_DEMO_CLASS").is_ok() => {
                let c: &'static str = Box::leak(std::env::var("VMFD_DEMO_CLASS").unwrap_or_default().into_boxed_str());
                vec![&*Box::leak(Box::new(demo::DemoShip { name: c, class: c, maker: "", shield_faces: 1 }))]
            }
            Some(code) => vec![demo::ship_by_code(code).with_context(|| format!("no demo ship for maker code {code}"))?],
            None => demo::SHIPS.iter().collect(),
        };
        let mock = MockServer::builder()
            .frames(demo::frames(&ships))
            .interval(Duration::from_micros(demo::FRAME_MS * 1000 / args.demo_speed.clamp(1, 20)))
            .after_frames(AfterFrames::EndStream)
            .actions(demo::DEMO_ACTIONS.iter().copied())
            .passphrase("demo")
            .start()
            .await;
        let addr = mock.addr().to_string();
        tracing::info!("demo flight running ({} ship(s), {} s per lap)", ships.len(), demo::LAP_S);
        (Source::Demo(mock), addr, Some("demo".to_owned()))
    } else if let Some(file) = &args.replay {
        if !file.is_file() {
            bail!("replay file {} not found", file.display());
        }
        let mock = MockServer::builder()
            .replay_file(file)
            .interval(Duration::from_millis(50))
            .after_frames(AfterFrames::EndStream)
            .passphrase("replay")
            .start()
            .await;
        let addr = mock.addr().to_string();
        (Source::Replay(mock), addr, Some("replay".to_owned()))
    } else {
        let pass = args
            .passphrase
            .clone()
            .or_else(|| std::env::var("VMFD_PASSPHRASE").ok())
            .or_else(|| {
                passphrase::lookup(args.game_dir.as_deref()).map(|(p, file)| {
                    tracing::info!("using the telemetry passphrase saved in {}", file.display());
                    p
                })
            });
        if pass.is_none() {
            tracing::warn!(
                "no telemetry passphrase found. In the game, turn on Game Telemetry under Options > Comms, FOIP, VR & Head Tracking, \
                 then restart the bridge, or pass --passphrase."
            );
        }
        (Source::Game, args.addr.clone(), pass)
    };

    let dial = |pass: Option<String>, after_rejection: bool| -> Result<stream::Dial> {
        let passphrase = match pass.as_deref() {
            Some(p) => Passphrase::parse(p).map_err(|e| anyhow::anyhow!("bad passphrase: {e}"))?,
            None => None,
        };
        Ok(stream::Dial { addr: addr.clone(), passphrase, after_rejection, fast_until: Some(Instant::now() + Duration::from_secs(120)) })
    };

    let (senders, receivers) = stream::channels();
    let mut task = stream::spawn(dial(pass.clone(), false)?, senders);
    let mut current_pass = pass;

    // Panels.
    let (pub_tx, pub_rx) = watch::channel(Published::initial());
    let (act_tx, mut act_rx) = mpsc::channel::<ActionRequest>(64);
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<wire::PanelCmd>();
    let roles = args.roles.iter().filter_map(|r| coord::parse_role(r)).collect();
    let mirrors = args.mirrors.iter().map(|m| m.split(',').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect()).collect();
    let coord = Arc::new(std::sync::Mutex::new(coord::Coord::new(roles, mirrors, args.swap && !args.no_swap)));
    coord.lock().expect("coord").voice_panel = args.voice_panel.clone().unwrap_or_default().trim().to_owned();
    let shared = panels::Shared { coord: Arc::clone(&coord), cmds: cmd_tx.clone(), updater: updater.clone() };
    let (upd_tx, upd_rx) = std::sync::mpsc::channel::<u8>();
    {
        let up = updater.clone();
        let auto = !args.no_update_check;
        std::thread::spawn(move || update::worker(up, auto, upd_rx));
    }
    if app_mode {
        let key = app::new_key();
        app::serve(app::Ctx { updater: updater.clone(), upd: upd_tx.clone(), key: key.clone() })?;
        #[cfg(windows)]
        tray::start(key.clone());
        if !background {
            app::open_window(&key);
        }
        tracing::info!("StarScreen {} ({}) running with: {}", env!("CARGO_PKG_VERSION"), option_env!("SS_BUILD").unwrap_or("dev"), app::shown_args(&app::load_settings()));
    }
    if !args.no_scan {
        let cfg = panels::DiscoveryConfig { explicit_ports: args.ports.clone(), scan_all: args.scan_all, baud: args.baud };
        let (p, a, sh) = (pub_rx.clone(), act_tx.clone(), shared.clone());
        std::thread::spawn(move || panels::discover_forever(cfg, p, a, sh, VERSION));
    }
    if args.wifi {
        let (p, a, sh) = (pub_rx.clone(), act_tx.clone(), shared.clone());
        if let Err(e) = wifi::start(args.wifi_port, p, a, sh, VERSION) {
            tracing::warn!("{e:#}");
        }
    }
    {
        // Desktop panels (StarScreen Panel windows on this PC) connect over loopback.
        let (p, a, sh) = (pub_rx.clone(), act_tx.clone(), shared.clone());
        if let Err(e) = wifi::start_desktop(p, a, sh, VERSION) {
            tracing::info!("{e:#}");
        }
    }
    if let Some(path) = &args.record_wire {
        let link = panels::RecordLink::create(path).with_context(|| format!("can't create {}", path.display()))?;
        let (p, a, sh) = (pub_rx.clone(), act_tx.clone(), shared.clone());
        std::thread::spawn(move || {
            let _ = panels::run_session(Box::new(link), p, a, sh, VERSION, Vec::new());
        });
        tracing::info!("recording the panel byte stream to {}", path.display());
    }

    // Actions: only ones a player pressed on a panel, only ones the game allows.
    let game_links = Arc::new(std::sync::RwLock::new((receivers.channel.clone(), receivers.actions.clone())));
    {
        let game_links = Arc::clone(&game_links);
        let action_keys = !args.no_action_keys;
        tokio::spawn(async move {
            while let Some(mut req) = act_rx.recv().await {
                req.action = actions::current(&req.action).to_owned();
                // The radio page's buttons: StarScreen's own, not the game's.
                if let Some(op) = req.action.strip_prefix("starscreen_radio_") {
                    let dd = paths::data_dir();
                    match op {
                        "play" => radio::play(&dd),
                        "stop" => radio::stop(),
                        "up" => {
                            radio::nudge(&dd, true);
                        }
                        "down" => {
                            radio::nudge(&dd, false);
                        }
                        "wave" => {
                            tracing::info!("radio: waveform style now {}", radio::next_wave(&dd));
                        }
                        // A logo touched: "station_3", by its place in the list.
                        _ => {
                            if let Some(k) = op.strip_prefix("station_").and_then(|k| k.parse().ok()) {
                                radio::play_station(&dd, stations::at(k));
                            }
                        }
                    }
                    (req.reply)(1);
                    continue;
                }
                let (channel, allow) = game_links.read().expect("links").clone();
                let link = channel.borrow().clone();
                let Some(link) = link else {
                    (req.reply)(status::NOT_CONNECTED);
                    continue;
                };
                let allowed = allow.borrow().clone();
                match &allowed {
                    Some(list) if list.is_empty() => {
                        tell(&req.panel, status::ACTIONS_OFF);
                        (req.reply)(status::ACTIONS_OFF);
                        continue;
                    }
                    Some(list) if !action_keys && !list.iter().any(|a| a.action_name == req.action) => {
                        tracing::warn!(panel = req.panel, action = req.action, "action is not in the game's allowlist (pressing keys is off)");
                        (req.reply)(status::NOT_ALLOWED);
                        continue;
                    }
                    // An emote the game won't take over telemetry, and with no key of yours: its chat
                    // command, typed as Locate types /showlocation.
                    Some(list) if !list.iter().any(|a| a.action_name == req.action) && showloc::emote_command(&req.action).is_some() && !keybinds::has_key(&req.action) => {
                        let cmd = showloc::emote_command(&req.action).unwrap_or_default();
                        let ok = showloc::type_command(cmd);
                        tracing::info!(panel = req.panel, "emote: {cmd}{}", if ok { "" } else { " (can't type into the game here)" });
                        (req.reply)(if ok { 1 } else { status::NOT_ALLOWED });
                        continue;
                    }
                    Some(list) if !list.iter().any(|a| a.action_name == req.action) => {
                        // Not one the game takes over telemetry: press its key instead (your
                        // binding, else the game's default).
                        let action = req.action.clone();
                        let hold_ms = u32::from(req.hold_ms.min(10_000));
                        let pressed = tokio::task::spawn_blocking(move || keybinds::press_action(&action, hold_ms)).await;
                        match pressed {
                            Ok(Ok(input)) => {
                                tracing::info!(panel = req.panel, action = req.action, input, "pressed the action's key (not in the game's allowlist)");
                                rig::note_action(&req.action);
                                (req.reply)(1);
                            }
                            Ok(Err(e)) => {
                                tracing::warn!(panel = req.panel, action = req.action, "action is not in the game's allowlist, and no key: {e}");
                                tell(&req.panel, status::NOT_ALLOWED);
                                (req.reply)(status::NOT_ALLOWED);
                            }
                            Err(_) => (req.reply)(status::NOT_ALLOWED),
                        }
                        continue;
                    }
                    _ => {}
                }
                // Only some actions may be held; the rest are refused outright if asked to.
                let holdable = allowed.as_ref().is_some_and(|l| l.iter().any(|a| a.action_name == req.action && a.holdable));
                let hold = (req.hold_ms > 0 && holdable).then_some(u32::from(req.hold_ms.min(10_000)));
                let code = match trigger_game_action(&link, &req.action, hold).await {
                    Ok(s) => {
                        if s as u8 == 1 {
                            // the game took it (OK)
                            rig::note_action(&req.action);
                        }
                        s as u8
                    }
                    Err(e) => {
                        tracing::warn!(action = req.action, "action failed: {e}");
                        5
                    }
                };
                if code != 1 {
                    tracing::warn!(panel = req.panel, action = req.action, code, "the game didn't carry out the action (2 unknown, 3 not from this seat or mode, 4 too soon, 5 failed, 6 can't be held, 7 blocked now)");
                }
                tell(&req.panel, code);
                (req.reply)(code);
            }
        });
    }

    // Ship models: the generic one at once, real ones from FleetYards on a worker thread.
    let generic = shipmodel::generic_model();
    let generic_target = {
        let o = &generic.outline;
        Arc::new(shipmodel::Outline { rev: shipmodel::rev_for("generic-target"), segs: o.segs.clone() })
    };
    type Models = Arc<std::sync::Mutex<std::collections::HashMap<String, Option<shipmodel::ShipModel>>>>;
    let models: Models = Default::default();
    let model_tx = if args.ship_models {
        let dir = args.model_cache.clone().unwrap_or_else(shipmodel::FleetYards::default_dir);
        let fy = shipmodel::FleetYards::new(dir.clone())?;
        tracing::info!("ship models from the cache in {} (download more with --fetch-models)", dir.display());
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let store = Arc::clone(&models);
        std::thread::spawn(move || {
            while let Ok(class) = rx.recv() {
                let got = match fy.model(&class) {
                    Ok(Some(m)) => {
                        tracing::info!(class, segments = m.outline.segs.len(), faces = m.faces.tris.len(), "ship model ready");
                        Some(m)
                    }
                    Ok(None) => {
                        tracing::info!(class, "no model of this ship in the cache (see --fetch-models); using the generic one");
                        None
                    }
                    Err(e) => {
                        tracing::warn!(class, "couldn't get the ship model: {e:#}");
                        None
                    }
                };
                let needs_points = got.as_ref().is_some_and(|m| m.points.is_none());
                store.lock().expect("models").insert(shipmodel::class_key(&class), got);
                // The hologram's points take a few seconds the first time: the ship shows meanwhile.
                if needs_points {
                    let t0 = Instant::now();
                    match fy.holo_points(&class) {
                        Ok(Some(t)) => {
                            tracing::info!(class, points = t.w, "hologram ready in {:.1} s", t0.elapsed().as_secs_f32());
                            if let Some(Some(m)) = store.lock().expect("models").get_mut(&shipmodel::class_key(&class)) {
                                m.points = Some(Arc::new(t));
                            }
                        }
                        Ok(None) => {}
                        Err(e) => tracing::warn!(class, "couldn't make the hologram: {e:#}"),
                    }
                }
            }
        });
        Some(tx)
    } else {
        None
    };
    // Ships from the game's own files (Data.p4k on this PC): the model with its moving parts.
    let rigs: Models = Default::default();
    let rig_tx = if !args.no_game_models && args.game_log && matches!(source, Source::Game) {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let store = Arc::clone(&rigs);
        let dd = paths::data_dir();
        std::thread::spawn(move || {
            let mut files: Option<rig::Files> = None;
            while let Ok(class) = rx.recv() {
                // The game data is read at start: wait for it (a minute at most, after a patch).
                let mut waited = 0;
                let (gd, p4k) = loop {
                    if let (Some(g), Some(p)) = (gamedata::current(), gamedata::p4k_path()) {
                        if !g.vehicles.is_empty() {
                            break (Some(g), Some(p));
                        }
                    }
                    if waited >= 180 {
                        break (None, None);
                    }
                    std::thread::sleep(Duration::from_secs(1));
                    waited += 1;
                };
                let (Some(gd), Some(p4k)) = (gd, p4k) else { continue };
                let got = match rig::lookup(&gd.vehicles, &class) {
                    Some((key, v)) => {
                        let t0 = Instant::now();
                        match rig::get(&mut files, &dd, &p4k, &key, v, &gd.gear_adb) {
                            Ok(r) => {
                                tracing::info!(class, parts = r.parts.len(), "ship from the game's files ready in {:.1} s", t0.elapsed().as_secs_f32());
                                Some(rig::ship_model(&r, &key))
                            }
                            Err(e) => {
                                tracing::warn!(class, "couldn't read the ship from the game's files: {e:#}");
                                None
                            }
                        }
                    }
                    None => None,
                };
                store.lock().expect("rigs").insert(shipmodel::class_key(&class), got);
            }
        });
        Some(tx)
    } else {
        None
    };
    let mut rig_asked: std::collections::HashSet<String> = Default::default();
    let mut power_for: (String, Option<gamedata::PowerSum>) = Default::default();
    let mut power_layout = String::new();
    let mut asked: std::collections::HashSet<String> = Default::default();
    let mut model_for = |class: &str| -> Option<shipmodel::ShipModel> {
        let key = shipmodel::class_key(class);
        if let Some(tx) = &rig_tx {
            if rig_asked.insert(key.clone()) {
                let _ = tx.send(class.to_owned());
            }
            if let Some(Some(m)) = rigs.lock().expect("rigs").get(&key) {
                return Some(m.clone());
            }
        }
        if let Some(tx) = &model_tx {
            if asked.insert(key.clone()) {
                let _ = tx.send(class.to_owned());
            }
        }
        models.lock().expect("models").get(&key).cloned().flatten()
    };
    let mut motion = rig::Motion::default();
    let mut xform_toggle = rig::Toggle::default();
    let mut gear_was_down = true;   // a ship starts landed: only lowering it later counts
    let mut xform_ours = false;
    // The tracked contract and the time warnings already given for it (1 ten minutes, 2 two).
    let mut contract_warned: (String, u8) = (String::new(), 0);
    let mut game_gone_since: Option<std::time::Instant> = None;
    let mut session_closed = false;
    let mut body = body::Body::new();
    let mut body_sex = body::Sex::Male;
    let mut body_sex_at: Option<std::time::Instant> = None;
    // The last ship you sat in and its hold (SCU), for trade runs on foot.
    let mut last_hold: Option<(String, i32)> = std::fs::read(paths::data_dir().join("last_ship.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| Some((v["ship"].as_str()?.to_owned(), v["scu"].as_i64()? as i32)));
    let mut motion_rev = 0i32;

    // Extras: derived combat values, game log, recorder, trade, wing, voice.
    let is_demo = matches!(source, Source::Demo(_));
    let mut extras = extras::Extras::default();
    let (log_tx, log_rx) = std::sync::mpsc::channel::<gamelog::LogEvent>();
    let mut logbook = logbook::Logbook::new(&paths::data_dir());
    let mut objectives = objectives::Tracker::default();
    let mut takeoff = takeoff::Takeoff::new(std::time::Instant::now());
    let mut flightcalc = flightcalc::FlightCalc::new(&paths::data_dir());
    let mut threat = threat::Threat::default();
    let mut comms = comms::Comms::default();
    let mut room_lights = lights::Lights::start(&paths::data_dir());
    let mut ticker = ticker::Ticker::new(&paths::data_dir());
    let mut shaker = shaker::Shaker::start(&paths::data_dir());
    sounds::init(&paths::data_dir());
    a11y::init(&paths::data_dir());
    let mut comms_say: Option<String> = None;
    // Read aloud from a panel (Accessibility): said by this PC's own voice, never a cloud one.
    let mut a11y_say: Option<String> = None;
    let mut combat = combat::Combat::new();
    let mut debrief = debrief::Debrief::new();
    let mut sessions = sessions::Sessions::new(&paths::data_dir());
    let mut planner = contracts::Planner::new(&paths::data_dir());
    let mut patch = patchcheck::PatchCheck::new(&paths::data_dir());
    let mut mqtt = match &args.mqtt {
        Some(a) => match outputs::Mqtt::new(a, &args.mqtt_prefix, args.mqtt_user.clone(), std::env::var("STARSCREEN_MQTT_PASSWORD").ok()) {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::warn!("MQTT: {e:#}");
                None
            }
        },
        None => None,
    };
    let mut udp_json = match &args.udp_json {
        Some(a) => match outputs::UdpJson::new(a) {
            Ok(u) => Some(u),
            Err(e) => {
                tracing::warn!("UDP JSON: {e:#}");
                None
            }
        },
        None => None,
    };
    let cig = cigstatus::start();
    let (history_tx, history_rx) = std::sync::mpsc::channel::<usize>();
    let (mut mic_told, mut silence_told) = (None::<std::time::Instant>, false);
    let mut stash: Option<std::sync::Arc<std::sync::Mutex<inventory::Book>>> = None;
    if args.game_log && matches!(source, Source::Game) {
        // Contracts taken before StarScreen started are in the log already.
        for e in gamelog::so_far(args.game_dir.as_deref()) {
            objectives.note_log(&e);
        }
        gamelog::follow(args.game_dir.clone(), log_tx);
        stash = Some(inventory::start(paths::data_dir(), passphrase::channel_dirs(args.game_dir.as_deref())));
        // What the game's own files say (Data.p4k: contracts and their blueprints, rocks, names).
        gamedata::start(passphrase::channel_dirs(args.game_dir.as_deref()), paths::data_dir());
        keybinds::set_dirs(passphrase::channel_dirs(args.game_dir.as_deref()));
        // The blueprints you got in earlier sessions, from the game's backed-up logs (once each).
        let dirs = passphrase::channel_dirs(args.game_dir.as_deref());
        std::thread::spawn(move || {
            let mut b = logbook::Logbook::new(&paths::data_dir());
            let found = b.read_history(&dirs);
            tracing::info!("blueprints: {} known ({found} new from older logs)", b.owned_count());
            let _ = history_tx.send(found);
        });
    } else {
        drop(log_tx);
        drop(history_tx);
    }
    let flights_dir = if args.no_record {
        None
    } else if is_demo && args.flights.is_none() {
        let d = std::env::temp_dir().join("starscreen-demo-flights");
        let _ = std::fs::remove_dir_all(&d);
        Some(d)
    } else {
        Some(args.flights.clone().unwrap_or_else(recorder::default_dir))
    };
    if let Some(d) = &flights_dir {
        tracing::info!("flights are recorded in {}", d.display());
    }
    let mut rec = recorder::Recorder::new(flights_dir);
    let mut career = career::Career::new(&paths::data_dir());
    let mut trade = if args.trade && !is_demo { Some(trade::Trade::start()) } else { None };
    if let Some(relay_addr) = args.wing_relay.clone() {
        tokio::spawn(async move {
            if let Err(e) = wing::relay(relay_addr).await {
                tracing::error!("wing relay stopped: {e:#}");
            }
        });
    }
    let (planet_tx, planet_maps) = planet::start(args.planetfab_dir.clone());
    let mut planet_asked: Option<(planet::Want, Instant)> = None;
    let mut arrive_seen: Option<i32> = None;
    let mut arrive_body: Option<(String, Instant)> = None;
    // Pictures of where you are, from the Star Citizen Wiki (Creative Commons ones only).
    let (place_tx, place_shown) = placepics::start();
    let mut place_asked = placepics::Ask::default();
    // StarScreen's own navigation: /showlocation positions and StarMap's places.
    let mut refinery = refinery::Refinery::default();
    mining::start();
    navcore::set_au(args.distance_au);
    let mut nav = navigator::Navigator::start(!args.no_showlocation && !is_demo);
    if args.no_locate_keys || is_demo {
        showloc::LOCATE.store(0, std::sync::atomic::Ordering::Relaxed);
    }
    let vmfd_link = if args.versemfd { Some(versemfd_link::VerseMfdLink::start(args.versemfd_port, VERSION)?) } else { None };
    #[cfg(feature = "verseguide-dev")]
    let vg = args.verseguide.then(|| verseguide::VerseGuide::start(args.verseguide_port));
    let sg = (args.starglance && !is_demo).then(|| starglance::Starglance::start(args.starglance_port, args.starglance_hub.clone(), args.starglance_show == "fleet"));
    let mut wing = match (&args.wing, &args.wing_key) {
        (Some(addr), Some(key)) if !is_demo && !args.wing_handle.is_empty() => {
            let mut w = wing::Wing::start(addr.clone(), key, args.wing_name.clone());
            w.seat = args.crew_seat.clone();
            Some(w)
        }
        (Some(_), None) => bail!("--wing needs --wing-key (the phrase your wing shares)"),
        (Some(_), Some(_)) if args.wing_handle.is_empty() && !is_demo => bail!("--wing needs --wing-handle (the name your wing sees)"),
        _ => None,
    };
    *voiceaudio::MIC.lock().expect("mic") = args.mic.clone().unwrap_or_default();
    voiceaudio::MIC_GAIN.store(args.mic_gain.clamp(25, 400), std::sync::atomic::Ordering::Relaxed);
    // The companion's name works as a call ("Nova?" → "Yes?") when the companion is set up.
    *voice::CALL_NAME.lock().expect("call name") = companion::load_settings(&paths::data_dir()).config().map(|c| c.name).unwrap_or_default();
    let mut voice = if args.voice || args.speech {
        match voice::Voice::start(&args.wake, args.voice, args.tts_voice.as_deref(), args.mic.as_deref(), &args.voice_engine, &paths::data_dir(), args.tts_volume) {
            Ok(v) => {
                tracing::info!("voice started{}", if args.voice { format!("; say \"{} show map\"", args.wake) } else { String::new() });
                Some(v)
            }
            Err(e) => {
                tracing::warn!("voice isn't available: {e:#}");
                None
            }
        }
    } else {
        None
    };
    // The voice companion (ElevenLabs voice, your choice of brain); settings from the app.
    let data_dir = paths::data_dir();
    let mut stations = station::Service::start(&data_dir);
    let _ = radio::load(&data_dir);   // the panels' waveform style, the volume
    companion::load_settings(&data_dir).start_builtin(&data_dir);
    let mut companion = companion::load_settings(&data_dir).config().map(|c| companion::Companion::start(c, data_dir.clone()));
    if companion.is_some() && voice.is_none() {
        // Answers about your own game are said by the Windows voice, so start it to speak.
        voice = voice::Voice::start(&args.wake, false, args.tts_voice.as_deref(), args.mic.as_deref(), &args.voice_engine, &paths::data_dir(), args.tts_volume).ok();
    }
    let mut announcer = voice::Announcer::default();
    // The companion as crew: moments worth a word, and the ship's state for a model on this PC.
    let mut crew_watch = crew::Watch::default();
    let mut brief_at = std::time::Instant::now();
    let (mut radio_on_since, mut radio_page_shown): (Option<std::time::Instant>, bool) = (None, false);
    let mut director = (!args.no_situation).then(situation::Director::new);
    let (mut voice_state, mut voice_text, mut voice_seq) = (0u8, String::new(), 0i32);
    // "Gear down below 400 meters": the height it waits for. "Launch missile": when to launch
    // (a moment after missile mode).
    let mut actions_logged = 0usize;
    let mut landing = landing::Guide::new(&data_dir);
    let mut instructor = instructor::Instructor::new(&data_dir);
    let (mut gear_armed, mut missile_at): (Option<u32>, Option<std::time::Instant>) = (None, None);
    // "Stay alive": when the mouse was last nudged (None: off). "Panic mode": actions still to press, and when.
    let mut stay_alive: Option<std::time::Instant> = None;
    // "Jump": waiting for the quantum drive to spool before holding engage, until this time.
    let mut jump_until: Option<std::time::Instant> = None;
    let mut overlay_at: Option<std::time::Instant> = None;
    let mut later: std::collections::VecDeque<(std::time::Instant, &'static str, u16)> = std::collections::VecDeque::new();
    // Automatic voice commands ("gear up above fifty meters", "shields up if we're hit").
    let mut watches = watches::Watches::new();
    let mut demo_logged: f32 = -1.0;

    // Publish loop.
    let mut frames = receivers.frames.clone();
    let mut status_rx = receivers.status.clone();
    let mut contract = ContractLatch::default();
    let mut life = life::Life::default();
    let mut last_seq: Option<u64> = None;
    let mut last_new_frame = Instant::now();
    let mut published = Published::initial();
    let mut live = Arc::new(snapshot::Snapshot::empty());
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    let mut recheck_pass = tokio::time::interval(Duration::from_secs(10));
    let deadline = args.seconds.map(|s| Instant::now() + Duration::from_secs(s));
    let is_game = matches!(source, Source::Game);
    let mut last_status_log = String::new();

    loop {
        tokio::select! {
            changed = frames.changed() => {
                if changed.is_err() { break; }
            }
            _ = tick.tick() => {}
            _ = recheck_pass.tick() => {
                // After the player regenerates the passphrase, pick up the new one from the profile.
                if is_game && *status_rx.borrow() == ConnectionStatus::Unauthenticated && args.passphrase.is_none() {
                    if let Some((p, _)) = passphrase::lookup(args.game_dir.as_deref()) {
                        if Some(&p) != current_pass.as_ref() {
                            tracing::info!("found a new passphrase in the game profile; reconnecting");
                            task.abort();
                            let (s, r) = stream::channels();
                            task = stream::spawn(dial(Some(p.clone()), true)?, s);
                            frames = r.frames.clone();
                            status_rx = r.status.clone();
                            *game_links.write().expect("links") = (r.channel.clone(), r.actions.clone());
                            current_pass = Some(p);
                        }
                    }
                }
            }
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("stopping");
                break;
            }
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        let now = std::time::Instant::now();

        let status = status_rx.borrow().clone();
        let log = format!("{status:?}");
        if log != last_status_log {
            match &status {
                ConnectionStatus::Connected => tracing::info!("connected to the telemetry service"),
                ConnectionStatus::Connecting => tracing::info!("connecting to {addr}…"),
                ConnectionStatus::Unauthenticated => tracing::error!("the game refused the telemetry passphrase"),
                ConnectionStatus::Disconnected { last_error: Some(e) } if is_game => tracing::info!("game not reachable ({e}); retrying"),
                _ => {}
            }
            last_status_log = log;
        }
        // The actions this game build takes over telemetry, written down once per build (on this
        // PC) so the voice commands can be checked against them.
        {
            let names: Option<Vec<String>> = game_links.read().expect("links").1.borrow().as_ref().map(|l| l.iter().map(|a| a.action_name.clone()).collect());
            if let Some(mut names) = names.filter(|n| !n.is_empty()) {
                names.sort();
                if names.len() != actions_logged {
                    actions_logged = names.len();
                    let _ = std::fs::write(data_dir.join("game_actions.txt"), names.join("\n"));
                    // Every command, checked against this game: taken over telemetry, else by key.
                    let used: std::collections::BTreeSet<&str> = voice::phrases()
                        .iter()
                        .filter_map(|(_, c)| match c {
                            voice::Cmd::Action { action, want, .. } => Some(want.and_then(|w| actions::set_to(action, w)).unwrap_or(action)),
                            voice::Cmd::Hold { action, .. } => Some(*action),
                            _ => None,
                        })
                        .chain(["v_set_missile_mode", "v_weapon_launch_missile", "v_strafe_up", "v_toggle_qdrive_engagement"])
                        .map(actions::current)
                        .filter(|a| !names.iter().any(|n| n == a))
                        .collect();
                    std::thread::spawn({
                        let used: Vec<String> = used.into_iter().map(str::to_owned).collect();
                        move || {
                            let (by_key, none): (Vec<_>, Vec<_>) = used.into_iter().partition(|a| keybinds::has_key(a));
                            tracing::info!(?by_key, "commands the game doesn't take over telemetry: their keys are pressed");
                            if !none.is_empty() {
                                tracing::warn!(?none, "commands with no key in your game settings: they can't work until you bind them");
                            }
                        }
                    });
                }
            }
        }
        // The game closed: a minute without it ends the play session (its summary goes to the panels).
        if is_game && matches!(status, ConnectionStatus::Disconnected { .. }) {
            let since = *game_gone_since.get_or_insert(now);
            if now.duration_since(since).as_secs() >= 60 && !session_closed {
                session_closed = true;
                sessions.game_closed(now);
                // A new play session needs the wake word again.
                if let Some(v) = &mut voice {
                    v.set_awake(false);
                }
            }
        } else if matches!(status, ConnectionStatus::Connected) {
            game_gone_since = None;
            session_closed = false;
        }
        if !is_game && matches!(status, ConnectionStatus::Disconnected { .. }) {
            // The demo or replay ran out of frames: start again at once.
            task.reconnect_now();
        }

        // Panel commands.
        let mut trade_force = false;
        while let Ok(c) = cmd_rx.try_recv() {
            match c {
                wire::PanelCmd::Recorder { op, arg, pos } => rec.command(op, arg, pos),
                wire::PanelCmd::WingPing(to) => {
                    if let Some(w) = &wing {
                        w.ping(&args.wing_handle, &to);
                    }
                }
                wire::PanelCmd::TradeRefresh => trade_force = true,
                wire::PanelCmd::Crew { op, text } => {
                    if let Some(w) = wing.as_mut() {
                        match op {
                            1 => w.mark(&args.wing_handle, &text),
                            2 => w.call(&args.wing_handle, &text),
                            3 => w.seat = text,
                            _ => {}
                        }
                    }
                }
                wire::PanelCmd::Update(op) => {
                    let _ = upd_tx.send(op);
                }
                wire::PanelCmd::Refinery(1) => refinery::BOOK.lock().expect("refinery").clear_ready(),
                wire::PanelCmd::Refinery(op) if (10..=14).contains(&op) => refinery.answer(op),
                wire::PanelCmd::Refinery(_) => {}
                wire::PanelCmd::Mine(rs) => refinery.ask_rs(rs),
                wire::PanelCmd::Timer { op, arg } => timers::from_panel(&paths::data_dir(), op, arg),
                wire::PanelCmd::Nav { op, arg } => {
                    if let Some(c) = navigator::Cmd::from_panel(op, arg) {
                        nav.command(c);
                    }
                }
                wire::PanelCmd::Speak(t) => {
                    if a11y::CONFIG.lock().expect("a11y").speak {
                        a11y_say = Some(a11y::spoken(&t));
                    }
                }
                wire::PanelCmd::PageShown(_) | wire::PanelCmd::ResendModels | wire::PanelCmd::Place(_) | wire::PanelCmd::Theme(_) | wire::PanelCmd::Sound { .. } | wire::PanelCmd::View { .. } | wire::PanelCmd::Plan(_) | wire::PanelCmd::List { .. } | wire::PanelCmd::Rock { .. } => {}
            }
        }

        // A new live frame: build the snapshot and the derived values.
        let frame = frames.borrow_and_update().clone();
        if let Some(f) = &frame {
            let seq = f.header.as_ref().map(|h| h.sequence);
            if seq != last_seq {
                last_seq = seq;
                last_new_frame = Instant::now();
                contract.absorb(f);
                let codes: Vec<u8> = f.events.iter().flat_map(|ev| ev.events.iter().map(|e| e.r#type.clamp(0, 255) as u8)).collect();
                for &c in &codes {
                    published.event_seq += 1;
                    published.events.push((published.event_seq, c));
                }
                let mut snap = snapshot::build(f, contract.current());
                ride_from_seat(&mut snap);
                snapshot::out_of_bed(&mut snap);
                if life.update(&codes, &snap) {
                    tracing::info!("back alive without a respawn event from the game: clearing KIA");
                    published.event_seq += 1;
                    published.events.push((published.event_seq, life::RESPAWN));
                }
                published.dead = life.dead();
                let keep = published.events.len().saturating_sub(16);
                published.events.drain(..keep);
                let player = match snap.get(fields_gen::id::PLAYER) {
                    wire::Value::Str(p) => p.clone(),
                    _ => String::new(),
                };
                let game_ms = match snap.get(fields_gen::id::GAME_TIME_MS) {
                    wire::Value::I64(v) => *v,
                    _ => 0,
                };
                if history_rx.try_recv().is_ok() {
                    logbook.reload();
                }
                if logbook.handle.is_empty() && !player.is_empty() {
                    logbook.handle = player.clone();
                }
                let where_ = {
                    let txt = |f: u16| match snap.get(f) {
                        wire::Value::Str(v) => v.clone(),
                        _ => String::new(),
                    };
                    let (p, b) = (txt(fields_gen::id::LOC_PLACE), txt(fields_gen::id::LOC_BODY));
                    if p.is_empty() || p == b { b } else if b.is_empty() { p } else { format!("{p}, {b}") }
                };
                while let Ok(e) = log_rx.try_recv() {
                    if let gamelog::LogEvent::RefineryDone(line) = &e {
                        refinery::BOOK.lock().expect("refinery").log_says_done(line);
                        continue;
                    }
                    if comms.note_log(&e, now) {
                        if let Some(say) = comms.spoken.take() {
                            comms_say = Some(say.to_owned());
                        }
                    }
                    body.worn.note_log(&e, &logbook.handle);
                    objectives.note_log(&e);
                    if let Some(s) = &stash {
                        let got = s.lock().expect("inventory").note(&e);
                        // Looted something that was on the shopping list: no need to buy it now.
                        if let Some(class) = got {
                            let name = inventory::item_name(gamedata::current().as_deref(), &class);
                            if sheets::looted(&paths::data_dir(), &name) {
                                tracing::info!("looted {name}: ticked off the shopping list");
                            }
                        }
                    }
                    if logbook.handle(&e, &mut extras, &where_, game_ms, now) {
                        if let Some(d) = director.as_mut() {
                            d.note_kill(std::time::Instant::now());
                        }
                    }
                    let unix_s = gamelog::utc_of(&e).unwrap_or(game_ms) / 1000;
                    combat.note_log(&e, &logbook.handle, logbook.geid, unix_s);
                    let clock = {
                        use chrono::TimeZone;
                        match chrono::Local.timestamp_opt(unix_s, 0) {
                            chrono::LocalResult::Single(t) => t.format("%H:%M:%S").to_string(),
                            _ => String::new(),
                        }
                    };
                    debrief.note_log(&e, logbook.geid, &clock, now);
                    sessions.note_log(&e, logbook::region_of, now);
                    patch.note_log(&e);
                    if let Some((kind, text)) = gamelog::describe(&e, &player, logbook.geid) {
                        extras.push_log(gamelog::utc_of(&e).unwrap_or(game_ms), kind, text);
                    }
                }
                {
                    let num = |f: u16| match snap.get(f) {
                        wire::Value::F32(v) => *v,
                        _ => f32::NAN,
                    };
                    let alt = if num(fields_gen::id::RADAR_ALT).is_finite() { num(fields_gen::id::RADAR_ALT) } else { num(fields_gen::id::ALTITUDE) };
                    logbook.sample(logbook::Sample {
                        at: now,
                        hull: num(fields_gen::id::HULL),
                        shield: num(fields_gen::id::SHIELD_LEVEL),
                        speed: num(fields_gen::id::SPEED),
                        alt,
                        hp: num(fields_gen::id::HP),
                        g: num(fields_gen::id::G_CUR),
                    });
                    let hp = num(fields_gen::id::HP);
                    logbook.watch_health(hp.is_finite().then_some(hp), &where_, game_ms, now);
                }
                if is_demo {
                    let (_, t) = demo::lap_time(game_ms);
                    if t < demo_logged {
                        demo_logged = -1.0;
                    }
                    for (at, kind, text) in demo::LOG_SCRIPT {
                        if t >= *at && demo_logged < *at {
                            extras.push_log(game_ms, *kind, *text);
                        }
                    }
                    demo_logged = t;
                }
                extras.apply(&mut snap, now);
                logbook.publish(&mut snap);
                flightcalc.apply(&mut snap, now);
                combat.apply(&mut snap, now);
                threat.apply(&mut snap, now);
                comms.apply(&mut snap, now);
                mining::publish_advice(&mut snap);
                {
                    let gd = gamedata::current();
                    let open = logbook.open_titles();
                    let bp = |t: &str| gd.as_ref().and_then(|g| g.contract_blueprints(t, &|n| logbook.owns(n))).map(|r| r.2);
                    planner.apply(&mut snap, &open, &bp, now);
                    if let Some(g) = gd.as_ref() {
                        patch.set_patch(&g.key);
                    }
                    let live = matches!(snap.get(fields_gen::id::GAME_TIME_MS), wire::Value::I64(_)) && !is_demo;
                    patch.apply(&mut snap, live, gd.as_ref().map(|g| !g.contracts.is_empty()), now);
                    *patchcheck::STATUS.lock().expect("patch") = (patch.ok, patch.text.clone());
                }
                debrief.sample(&snap, now);
                debrief.publish(&mut snap);
                if !is_demo {
                    sessions.sample(&snap, now);
                }
                cigstatus::publish(&cig.lock().expect("cig status"), &mut snap);
                if is_demo {
                    let (_, t) = demo::lap_time(game_ms);
                    demo::target_fields(t, &mut snap);
                }
                rec.record(&snap, now);
                if !is_demo {
                    career.note(&snap, now);
                }
                // Everything the tracked contract asks for, line by line, and where it goes.
                let contract_at = objectives.publish(&mut snap, &place_at, &grows_where);
                // The tracked contract: its difficulty and terms from the game's data, and a spoken
                // warning at ten and two minutes left (in a seat or on foot).
                let mut warn: Option<String> = None;
                {
                    let cid = match snap.get(fields_gen::id::CONTRACT_ID) {
                        wire::Value::Str(c) if !c.is_empty() => gamedata::contract_key(c),
                        _ => String::new(),
                    };
                    let info = (!cid.is_empty()).then(|| gamedata::current().and_then(|g| g.contract_info.get(&cid).cloned())).flatten();
                    // "stars|buy-in|minutes|rep|illegal|shareable|pay": the pay is what it paid you
                    // before (learned by the planner from your aUEC), 0 if not done yet.
                    let title_now = match snap.get(fields_gen::id::CONTRACT_TITLE) {
                        wire::Value::Str(t) => t.clone(),
                        _ => String::new(),
                    };
                    let pay = planner.learned(&title_now).map_or(0.0, |l| l.pay);
                    snap.put(
                        fields_gen::id::CONTRACT_INFO,
                        info.as_ref().map_or(wire::Value::Absent, |i| {
                            wire::Value::Str(format!("{}|{}|{:.0}|{}|{}|{}|{:.0}", i.stars, i.buy_in, i.minutes, i.rep, i.illegal as u8, i.shareable as u8, pay))
                        }),
                    );
                    let opens = info.as_ref().map(|i| i.opens.join(", ")).unwrap_or_default();
                    snap.put(fields_gen::id::CONTRACT_OPENS, if opens.is_empty() { wire::Value::Absent } else { wire::Value::Str(wire::truncate_utf8(&opens, 62).to_owned()) });
                    // Its brief in parts cut at spaces (panels before 2.0.2 show the first four), and up to three kinds of enemy.
                    let brief = info.as_ref().map(|i| contract_at.fill(&i.brief)).unwrap_or_default();
                    let mut rest = brief.as_str();
                    let bf = [fields_gen::id::CONTRACT_BRIEF0, fields_gen::id::CONTRACT_BRIEF1, fields_gen::id::CONTRACT_BRIEF2, fields_gen::id::CONTRACT_BRIEF3, fields_gen::id::CONTRACT_BRIEF4, fields_gen::id::CONTRACT_BRIEF5,
                        fields_gen::id::CONTRACT_BRIEF6, fields_gen::id::CONTRACT_BRIEF7, fields_gen::id::CONTRACT_BRIEF8, fields_gen::id::CONTRACT_BRIEF9, fields_gen::id::CONTRACT_BRIEF10, fields_gen::id::CONTRACT_BRIEF11];
                    for (n, f) in bf.iter().enumerate() {
                        if rest.is_empty() {
                            snap.put(*f, wire::Value::Absent);
                            continue;
                        }
                        let last = n == bf.len() - 1;
                        let part = if last && rest.len() > 63 {
                            format!("{}...", wire::truncate_utf8(rest, 60).trim_end())
                        } else {
                            let (head, _) = split_field(rest);
                            head
                        };
                        rest = &rest[(part.trim_end_matches("...").len()).min(rest.len())..];
                        snap.put(*f, wire::Value::Str(part.trim().to_owned()));
                        if last {
                            rest = "";
                        }
                    }
                    let enemies = info.as_ref().map(|i| i.enemies.clone()).unwrap_or_default();
                    for (n, f) in [fields_gen::id::CONTRACT_ENEMY0, fields_gen::id::CONTRACT_ENEMY1, fields_gen::id::CONTRACT_ENEMY2].iter().enumerate() {
                        snap.put(*f, enemies.get(n).map_or(wire::Value::Absent, |e| wire::Value::Str(wire::truncate_utf8(e, 62).to_owned())));
                    }
                    let left_s = match snap.get(fields_gen::id::CONTRACT_ENDS_MS) {
                        wire::Value::I64(end) if *end > 0 => Some((*end - chrono::Utc::now().timestamp_millis()) / 1000),
                        _ => None,
                    };
                    if cid != contract_warned.0 {
                        contract_warned = (cid.clone(), left_s.map_or(0, |l| if l <= 120 { 2 } else if l <= 600 { 1 } else { 0 }));
                    }
                    if let Some(l) = left_s.filter(|l| *l > 0) {
                        if l <= 120 && contract_warned.1 < 2 {
                            contract_warned.1 = 2;
                            warn = Some("Contract: two minutes left.".into());
                        } else if l <= 600 && contract_warned.1 < 1 {
                            contract_warned.1 = 1;
                            warn = Some("Contract: ten minutes left.".into());
                        }
                    }
                }
                if let Some(ev) = crew_watch.tick(&snap, now) {
                    if let Some(c) = &companion {
                        if companion::STATUS.lock().expect("companion").state == 1 {
                            let _ = c.tx.send(companion::Req::React(ev));
                        }
                    }
                }
                if companion.is_some() && now.duration_since(brief_at) >= Duration::from_secs(3) {
                    brief_at = now;
                    let threat = matches!(snap.get(fields_gen::id::THREAT_LEVEL), wire::Value::U8(t) if *t > 0);
                    companion::CALM.store(!threat, std::sync::atomic::Ordering::Relaxed);
                    *companion::BRIEF.lock().expect("brief") = format!("{} {}", voice::status_report(&snap), navigator::spoken());
                }
                if let Some(a) = announcer.check(&snap, now).or(warn).or_else(|| comms_say.take()) {
                    match &companion {
                        Some(c) if c.takes_warning(&a) => {
                            let _ = c.tx.send(companion::Req::Fixed(a));
                        }
                        _ => {
                            if let Some(v) = &mut voice {
                                v.say(&a);
                            }
                        }
                    }
                }
                live = Arc::new(snap);
            }
        } else if contract.clear() {
            live = Arc::new(snapshot::Snapshot::empty());
        }
        // Worked out every time round, not only when a frame comes: with the game closed none do.
        let linked = matches!(status, ConnectionStatus::Connected) && last_new_frame.elapsed() < Duration::from_secs(5);
        companion::IN_GAME.store(frame.is_some() && linked && companion::in_the_verse(&live), std::sync::atomic::Ordering::Relaxed);

        if let Some(t) = a11y_say.take() {
            if voice.is_none() {
                voice = voice::Voice::start(&args.wake, false, args.tts_voice.as_deref(), args.mic.as_deref(), &args.voice_engine, &paths::data_dir(), args.tts_volume).ok();
            }
            if let Some(v) = &mut voice {
                v.say(&t);
            }
        }
        // The voice companion: settings changed in the app, push-to-talk, and its local questions.
        if companion::RELOAD.swap(false, std::sync::atomic::Ordering::Relaxed) {
            companion::load_settings(&data_dir).start_builtin(&data_dir);
            companion = companion::load_settings(&data_dir).config().map(|c| companion::Companion::start(c, data_dir.clone()));
            *voice::CALL_NAME.lock().expect("call name") = companion.as_ref().map(|c| c.cfg.name.clone()).unwrap_or_default();
            if companion.is_none() {
                companion::STATUS.lock().expect("companion").state = 0;
            } else if voice.is_none() {
                voice = voice::Voice::start(&args.wake, false, args.tts_voice.as_deref(), args.mic.as_deref(), &args.voice_engine, &paths::data_dir(), args.tts_volume).ok();
            }
        }
        // Commands to carry out this time round: heard, or led to by a talk with the companion.
        let mut todo: Vec<(&'static str, voice::Cmd, bool)> = Vec::new();
        if let Some(c) = &mut companion {
            c.poll_ptt();
            if companion::TEST.swap(false, std::sync::atomic::Ordering::Relaxed) {
                let _ = c.tx.send(companion::Req::Test);
            }
            while let Ok(o) = c.rx.try_recv() {
                let text = match o {
                    companion::Out::Command(t) => {
                        let found = voice::commands_by_text(&t, &args.wake);
                        if found.is_empty() {
                            tracing::info!("voice companion: \"{t}\" isn't a command StarScreen knows");
                        }
                        for (phrase, cmd) in found {
                            todo.push((phrase, cmd, true));
                        }
                        continue;
                    }
                    companion::Out::WindowsSay(t) => t,
                    companion::Out::Local(companion::Local::Ask(q)) => voice::answer(q, &live),
                    // "Where am I?" in conversation: the companion tells you about the place.
                    companion::Out::Local(companion::Local::WhereAmI) => {
                        let (p, b, s) = here_names(&live);
                        let _ = c.tx.send(companion::Req::AboutHere(p, b, s));
                        continue;
                    }
                    companion::Out::Local(companion::Local::Status) => voice::status_report(&live),
                };
                companion::note_ship(&text);
                if let Some(v) = &mut voice {
                    v.say(&text);
                }
            }
        }

        // Voice commands.
        if let Some(v) = &mut voice {
            while let Ok(h) = v.rx.try_recv() {
                match h {
                    voice::Heard::Ready => {
                        voice_state = 1;
                        voice::DIAG.lock().expect("voice diag").ready = true;
                    }
                    voice::Heard::Info(text) => {
                        if !text.contains("sends silence") || !std::mem::replace(&mut silence_told, true) {
                            tracing::info!("voice: {text}");
                        }
                        let mut d = voice::DIAG.lock().expect("voice diag");
                        if let Some(r) = text.strip_prefix("using ") {
                            d.recogniser = r.to_owned();
                        } else if text.starts_with("listening to") || text.contains("isn't plugged in") {
                            d.input = text.clone();
                        }
                    }
                    voice::Heard::NoRecognizer(why) => {
                        tracing::warn!("voice commands aren't available: {why}");
                        voice_state = 0;
                        voice::DIAG.lock().expect("voice diag").error = why;
                    }
                    voice::Heard::Missed(text, conf) => {
                        tracing::info!("voice: heard something like \"{text}\" ({conf:.2}), not sure enough to act");
                        voice::DIAG.lock().expect("voice diag").last = format!("not sure: \"{text}\" ({:.0}%)", conf * 100.0);
                    }
                    // (Every second with a headset that sends nothing between words: once in a while will do.)
                    voice::Heard::Problem(_) if mic_told.is_some_and(|t: std::time::Instant| now.duration_since(t) < Duration::from_secs(600)) => {}
                    voice::Heard::Problem(p) => {
                        mic_told = Some(now);
                        tracing::info!("voice: microphone {}", if p == "NoSignal" { "gives no sound" } else { "is very quiet" });
                    }
                    voice::Heard::Level(l) => voice::DIAG.lock().expect("voice diag").level = l,
                    voice::Heard::Wake => {
                        {
                            let mut d = voice::DIAG.lock().expect("voice diag");
                            d.wake_seq = d.wake_seq.wrapping_add(1);
                        }
                        if !voice::AWAKE.load(std::sync::atomic::Ordering::Relaxed) {
                            tracing::info!("voice: wake word heard; commands work without it until the game closes");
                            v.set_awake(true);
                        }
                    }
                    voice::Heard::Phrase(text, conf) => {
                        voice::DIAG.lock().expect("voice diag").last = format!("\"{text}\" ({:.0}%)", conf * 100.0);
                        let Some((phrase, cmd)) = v.command_for(&text) else { continue };
                        if conf < if voice::is_call(&text) { voice::CALL_MIN_CONF } else { 0.45 } {
                            tracing::info!("voice: heard \"{text}\" but not clearly enough ({conf:.2})");
                            continue;
                        }
                        // Talking with the companion: what you say is for it, not commands.
                        if companion::STATUS.lock().expect("companion").state >= 2 {
                            continue;
                        }
                        // "Stop listening" or "voice control off": no answer, no chime, nothing on the panels, until "voice control on".
                        if cmd == voice::Cmd::StopListening {
                            tracing::info!("voice: stopped listening until \"{} {}\"", args.wake, voice::RESUME_PHRASE);
                            v.set_paused(true);
                            // Said once, so you know commands are being ignored now.
                            match &companion {
                                Some(c) => {
                                    let _ = c.tx.send(companion::Req::Line("Voice recognition off."));
                                }
                                None => v.say("Voice recognition off."),
                            }
                            continue;
                        }
                        if voice::PAUSED.load(std::sync::atomic::Ordering::Relaxed) {
                            if cmd != voice::Cmd::Resume {
                                continue;
                            }
                            tracing::info!("voice: listening again");
                            v.set_paused(false);
                            continue;
                        }
                        if cmd == voice::Cmd::Resume {
                            continue; // already listening
                        }
                        todo.push((phrase, cmd, false));
                    }
                }
            }
            for (phrase, cmd, from_companion) in todo.drain(..) {
                tracing::info!("voice: {phrase}");
                {
                    let mut d = voice::DIAG.lock().expect("voice diag");
                    d.cmd_seq = d.cmd_seq.wrapping_add(1);
                    d.cmd = phrase.to_owned();
                }
                voice_state = 3;
                voice_text = phrase.to_owned();
                voice_seq = voice_seq.wrapping_add(1);
                {
                // Anything else said while she climbs stops the climb.
                if cmd != voice::Cmd::Takeoff {
                    do_takeoff(takeoff.stop(), &act_tx);
                }
                match cmd {
                    voice::Cmd::Takeoff => do_takeoff(takeoff.ask(&live, now), &act_tx),
                    voice::Cmd::StopListening | voice::Cmd::Resume => {}
                    voice::Cmd::Radio(0) | voice::Cmd::Station(_) => {
                        let station = match cmd {
                            voice::Cmd::Station(i) => stations::STATIONS.get(i as usize).map(|s| (i as usize, s.key)),
                            _ => None,
                        };
                        // The companion has just said it's putting the radio on: no second line.
                        if !from_companion {
                            let line = match station {
                                Some((i, key)) => crew::pick(&data_dir, &format!("radio_{key}"), &stations::ANNOUNCE[i]),
                                None => crew::pick(&data_dir, "radio", radio::ANNOUNCE),
                            };
                            match &companion {
                                Some(c) => {
                                    let _ = c.tx.send(companion::Req::Line(line));
                                }
                                None => v.say(line),
                            }
                        }
                        match station {
                            Some((_, key)) => radio::play_station(&data_dir, key),
                            None => radio::play_default(&data_dir),
                        }
                    }
                    voice::Cmd::GearBelow(h) => {
                        let line = if voice::already(&live, fields_gen::id::GEAR, true) {
                            gear_armed = None;
                            "The gear's already down.".to_owned()
                        } else {
                            gear_armed = Some(h);
                            format!("Gear comes down below {} meters.", voice::height_words(h))
                        };
                        if !from_companion {
                            match &companion {
                                Some(c) => {
                                    let _ = c.tx.send(companion::Req::Say(line));
                                }
                                None => v.say(&line),
                            }
                        }
                    }
                    voice::Cmd::StayAlive(on) => {
                        stay_alive = on.then(|| now);
                        let line = if on { "Staying alive. I'll keep you from timing out." } else { "Welcome back. Stay alive is off." };
                        tracing::info!("voice: stay alive {}", if on { "on" } else { "off" });
                        if !from_companion {
                            match &companion {
                                Some(c) => {
                                    let _ = c.tx.send(companion::Req::Say(line.to_owned()));
                                }
                                None => v.say(line),
                            }
                        }
                    }
                    voice::Cmd::Hold { action, ms } => {
                        let req = ActionRequest { panel: "voice".into(), action: action.into(), hold_ms: ms, reply: Box::new(|_| {}) };
                        let _ = act_tx.try_send(req);
                    }
                    voice::Cmd::Seq(steps) => {
                        later.clear();
                        let mut at = now;
                        for &(action, after, hold) in steps {
                            at += Duration::from_millis(u64::from(after));
                            later.push_back((at, action, hold));
                        }
                    }
                    voice::Cmd::Watch(w, n) => {
                        let mut line = watches.arm(w, n);
                        if w.combat() {
                            line.push_str(" Say cancel to stop it.");
                        }
                        if !from_companion {
                            match &companion {
                                Some(c) => {
                                    let _ = c.tx.send(companion::Req::Say(line));
                                }
                                None => v.say(&line),
                            }
                        }
                    }
                    voice::Cmd::Unwatch(w) => {
                        let line = watches.cancel(w);
                        match &companion {
                            Some(c) => {
                                let _ = c.tx.send(companion::Req::Say(line));
                            }
                            None => v.say(&line),
                        }
                    }
                    voice::Cmd::ListWatches => {
                        let line = watches.describe();
                        match &companion {
                            Some(c) => {
                                let _ = c.tx.send(companion::Req::Say(line));
                            }
                            None => v.say(&line),
                        }
                    }
                    voice::Cmd::RadioRequest(song) => {
                        // Under your name in the game (the station's DJ says who asked).
                        let user = match live.get(fields_gen::id::PLAYER) {
                            wire::Value::Str(p) if !p.is_empty() => p.clone(),
                            _ => orglogo::boot(&data_dir).rsi_handle,
                        };
                        let song = song.to_owned();
                        let say_tx = companion.as_ref().map(|c| c.tx.clone());
                        tracing::info!("radio: requesting \"{song}\" for {user} (StarScreen build {} {})", env!("CARGO_PKG_VERSION"), option_env!("SS_BUILD").unwrap_or("dev"));
                        std::thread::spawn(move || {
                            let outcome = radio::request_outcome(&song, &user).unwrap_or_else(|e| radio::Outcome {
                                queued: false,
                                asked: song.clone(),
                                song: song.clone(),
                                reply: format!("{e:#}"),
                            });
                            tracing::info!("radio request: {} ({})", if outcome.queued { "queued" } else { "not queued" }, outcome.reply);
                            match say_tx {
                                // She puts it in her own words.
                                Some(tx) => {
                                    let _ = tx.send(companion::Req::SongDone(outcome));
                                }
                                None => {
                                    let line = if outcome.queued {
                                        format!("Request sent: {}.", outcome.song)
                                    } else {
                                        format!("The People's Radio didn't take the request: {}", outcome.reply)
                                    };
                                    *voice::SAY_LATER.lock().expect("say later") = Some(line);
                                }
                            }
                        });
                    }
                    voice::Cmd::Timers(text) => {
                        if let Some(line) = timers::heard(&data_dir, text) {
                            match &companion {
                                Some(c) => {
                                    let _ = c.tx.send(companion::Req::Say(line));
                                }
                                None => v.say(&line),
                            }
                        }
                    }
                    voice::Cmd::Say(text) => match &companion {
                        Some(c) => {
                            let _ = c.tx.send(companion::Req::Say(text.to_owned()));
                        }
                        None => v.say(text),
                    },
                    voice::Cmd::Jump => {
                        // Quantum mode first if the drive isn't spooling or spooled yet, then engage
                        // is pressed once it's spooled (or after 15 s, when it's tried anyway).
                        let spool = match live.get(fields_gen::id::QT_SPOOL) {
                            wire::Value::F32(v) => *v,
                            _ => 0.0,
                        };
                        let state = match live.get(fields_gen::id::QT_STATE) {
                            wire::Value::U8(v) => *v,
                            _ => 0,
                        };
                        if spool <= 0.0 && state <= 1 {
                            let req = ActionRequest { panel: "voice".into(), action: "v_set_quantum_mode".into(), hold_ms: 0, reply: Box::new(|_| {}) };
                            let _ = act_tx.try_send(req);
                        }
                        jump_until = Some(now + Duration::from_secs(15));
                        tracing::info!("voice: jump (spool {spool:.2})");
                    }
                    voice::Cmd::AbortJump => {
                        jump_until = None;
                        // Engines off, then the ship (only what's on: these are toggles), a second,
                        // then flight ready brings it all back.
                        later.clear();
                        let mut at = now;
                        if voice::already(&live, fields_gen::id::PWR_ENGINES, true) {
                            later.push_back((at, "v_power_toggle_thrusters", 0));
                            at += Duration::from_millis(300);
                        }
                        if voice::ship_powered(&live) != Some(false) {
                            later.push_back((at, "v_power_toggle", 0));
                            at += Duration::from_millis(300);
                        }
                        later.push_back((at + Duration::from_millis(1000), "v_flightready", 0));
                    }
                    voice::Cmd::Panic => {
                        // Decoy, noise, decoy, noise…: a quarter second apart, so each is its own press.
                        later.clear();
                        for k in 0..6u64 {
                            let action = if k % 2 == 0 { "v_weapon_countermeasure_decoy_launch" } else { "v_weapon_countermeasure_noise_launch" };
                            later.push_back((now + Duration::from_millis(250 * k), action, 0));
                        }
                    }
                    voice::Cmd::LaunchMissile => {
                        let req = ActionRequest { panel: "voice".into(), action: "v_set_missile_mode".into(), hold_ms: 0, reply: Box::new(|_| {}) };
                        let _ = act_tx.try_send(req);
                        missile_at = Some(now + Duration::from_millis(450));
                    }
                    voice::Cmd::Radio(1) => radio::stop(),
                    voice::Cmd::Radio(k) => {
                        let vol = radio::nudge(&data_dir, k == 2);
                        tracing::info!("radio: volume {vol}");
                    }
                    voice::Cmd::Page(p) => coord.lock().expect("coord").show_on_primary(p),
                    voice::Cmd::BattleStations => {
                        coord.lock().expect("coord").battle_stations();
                        v.say("Battle stations.");
                    }
                    voice::Cmd::Status => v.say(&voice::status_report(&live)),
                    voice::Cmd::Locate => nav.command(navigator::Cmd::Locate),
                    // With the companion: the lore of the place, in its voice; without, the ship's directions.
                    voice::Cmd::WhereAmI => match &companion {
                        Some(c) => {
                            let (p, b, s) = here_names(&live);
                            let _ = c.tx.send(companion::Req::AboutHere(p, b, s));
                        }
                        None => v.say(&navigator::spoken()),
                    },
                    voice::Cmd::SongAsk => match &companion {
                        Some(c) => {
                            let _ = c.tx.send(companion::Req::AskSong);
                        }
                        None => v.say("Song requests need the voice companion. Turn it on in the app, or say: tell the people's radio to play, then the song."),
                    },
                    voice::Cmd::Talk => match &companion {
                        Some(c) => {
                            let _ = c.tx.send(companion::Req::Listen { ptt: false });
                        }
                        None => v.say("The voice companion isn't set up. Add your ElevenLabs key in the app."),
                    },
                    // The time in the companion's voice when there is one.
                    voice::Cmd::Ask(q @ (voice::Question::Time | voice::Question::Date | voice::Question::LocalTime)) => match &companion {
                        Some(c) => {
                            let _ = c.tx.send(companion::Req::Say(voice::answer(q, &live)));
                        }
                        None => v.say(&voice::answer(q, &live)),
                    },
                    voice::Cmd::Ask(q @ (voice::Question::Hostiles | voice::Question::AreaScan)) => {
                        if voice::pings(&live) {
                            let _ = act_tx.try_send(ActionRequest { panel: "voice".into(), action: "v_invoke_ping".into(), hold_ms: 0, reply: Box::new(|_| {}) });
                        }
                        let line = voice::answer(q, &live);
                        match &companion {
                            Some(c) => {
                                let _ = c.tx.send(companion::Req::Say(line));
                            }
                            None => v.say(&line),
                        }
                    }
                    voice::Cmd::Ask(q) => v.say(&voice::answer(q, &live)),
                    voice::Cmd::Action { action, field, want } => {
                        // Said one way ("gear down"): the action that sets it, whatever it is now.
                        // Only where the game can't, it's flipped, if it isn't that way already.
                        let set = want.and_then(|w| actions::set_to(action, w));
                        if set.is_none() && want.is_some_and(|w| field != 0 && voice::already(&live, field, w)) {
                            continue;
                        }
                        let req = ActionRequest { panel: "voice".into(), action: set.unwrap_or(action).to_owned(), hold_ms: 0, reply: Box::new(|_| {}) };
                        let _ = act_tx.try_send(req);
                    }
                }
                }
            }
        }
        // The armed gear: down once the ground is close enough (radar altitude), in a ship.
        if let Some(h) = gear_armed {
            let in_ship = matches!(live.get(fields_gen::id::VEH_PRESENT), wire::Value::Bool(true));
            let alt = match live.get(fields_gen::id::RADAR_ALT) {
                wire::Value::F32(a) if a.is_finite() && *a >= 0.0 => Some(*a),
                _ => None,
            };
            if !in_ship || voice::already(&live, fields_gen::id::GEAR, true) {
                gear_armed = None;
            } else if alt.is_some_and(|a| a < h as f32) {
                gear_armed = None;
                tracing::info!("voice: below {h} m, gear down");
                let req = ActionRequest { panel: "voice".into(), action: "v_deploy_landing_system".into(), hold_ms: 0, reply: Box::new(|_| {}) };
                let _ = act_tx.try_send(req);
                match &companion {
                    Some(c) => {
                        let _ = c.tx.send(companion::Req::Say("Gear down.".to_owned()));
                    }
                    None => {
                        if let Some(v) = &mut voice {
                            v.say("Gear down.");
                        }
                    }
                }
            }
        }
        // An answer that came back on another thread (the radio's request desk).
        if let Some(line) = voice::SAY_LATER.lock().expect("say later").take() {
            if let Some(v) = &mut voice {
                v.say(&line);
            }
        }
        // The automatic commands: what they press, say or switch.
        {
            let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            for fx in watches.tick(&live, now, now_ms) {
                match fx {
                    watches::Fx::Press(action, hold) => {
                        tracing::info!("watch: {action}");
                        let req = ActionRequest { panel: "voice".into(), action: action.into(), hold_ms: hold.min(u32::from(u16::MAX)) as u16, reply: Box::new(|_| {}) };
                        let _ = act_tx.try_send(req);
                    }
                    watches::Fx::Say(line) => match &companion {
                        Some(c) => {
                            let _ = c.tx.send(companion::Req::Say(line));
                        }
                        None => {
                            if let Some(v) = &mut voice {
                                v.say(&line);
                            }
                        }
                    },
                    watches::Fx::Radio(0) => radio::play(&data_dir),
                    watches::Fx::Radio(_) => radio::stop(),
                    watches::Fx::StayAliveOff => stay_alive = None,
                    watches::Fx::RecordStart => rec.command(6, 0, 0.0),
                }
            }
        }
        // A take-off under way: let go as soon as the telemetry falters.
        do_takeoff(takeoff.tick(&live, now, !is_game || last_new_frame.elapsed() < Duration::from_millis(700)), &act_tx);
        keybinds::keep_holding();
        while later.front().is_some_and(|(t, _, _)| now >= *t) {
            if let Some((_, action, hold)) = later.pop_front() {
                let req = ActionRequest { panel: "voice".into(), action: action.into(), hold_ms: hold, reply: Box::new(|_| {}) };
                let _ = act_tx.try_send(req);
            }
        }
        if let Some(t) = stay_alive {
            // Every three minutes; off when the game has gone.
            if is_game && matches!(status, ConnectionStatus::Disconnected { .. }) && game_gone_since.is_some_and(|g| now.duration_since(g) > Duration::from_secs(60)) {
                stay_alive = None;
            } else if now.duration_since(t) >= Duration::from_secs(180) {
                stay_alive = Some(now);
                std::thread::spawn(|| match keybinds::nudge_mouse() {
                    Ok(true) => tracing::debug!("stay alive: mouse nudged"),
                    Ok(false) => tracing::info!("stay alive: the game isn't the window in front, so the mouse was left alone"),
                    Err(e) => tracing::info!("stay alive: {e}"),
                });
            }
        }
        if let Some(until) = jump_until {
            let spool = match live.get(fields_gen::id::QT_SPOOL) {
                wire::Value::F32(v) => *v,
                _ => 0.0,
            };
            if spool >= 0.99 || now >= until {
                jump_until = None;
                tracing::info!("voice: engaging the quantum drive (spool {spool:.2})");
                let req = ActionRequest { panel: "voice".into(), action: "v_toggle_qdrive_engagement".into(), hold_ms: 0, reply: Box::new(|_| {}) };
                let _ = act_tx.try_send(req);
            }
        }
        if missile_at.is_some_and(|t| now >= t) {
            missile_at = None;
            let req = ActionRequest { panel: "voice".into(), action: "v_weapon_launch_missile".into(), hold_ms: 400, reply: Box::new(|_| {}) };
            let _ = act_tx.try_send(req);
        }

        // What the panels see: the live snapshot, or the flight being played back.
        let mut snap = match rec.playback_frame(now) {
            Some(s) => s,
            None => (*live).clone(),
        };
        rec.publish(&mut snap);
        updater.publish(&mut snap);
        if is_demo {
            let game_ms = match live.get(fields_gen::id::GAME_TIME_MS) {
                wire::Value::I64(v) => *v,
                _ => 0,
            };
            let (_, t) = demo::lap_time(game_ms);
            let place = match live.get(fields_gen::id::LOC_PLACE) {
                wire::Value::Str(p) => p.clone(),
                _ => String::new(),
            };
            trade::demo_info(&place).publish(&mut snap, Some(46));
            starglance::publish_view(&starglance::demo_view(t), &mut snap);
            let w = wing::demo_state(t);
            snap.put(fields_gen::id::PING_SEQ, wire::Value::I32(w.ping_seq));
            snap.put(fields_gen::id::PING_FROM, wire::Value::Str(w.ping_from.clone()));
            wing::publish_crew(&w, "Engineer", &mut snap, "Jade");
        }
        let class = match snap.get(fields_gen::id::VEH_CLASS) {
            wire::Value::Str(c) if !c.is_empty() => Some(c.clone()),
            _ => None,
        };
        let model = class.as_deref().map(|c| model_for(c).unwrap_or_else(|| generic.clone()));
        if let Some(t) = &mut trade {
            // The hold the runs are for: this ship's, or on foot the last one you sat in.
            let here = model.as_ref().and_then(|m| m.cargo_scu).filter(|c| *c > 0);
            if let Some(c) = here {
                let name = match snap.get(fields_gen::id::VEH_NAME) {
                    wire::Value::Str(n) if !n.is_empty() => n.clone(),
                    _ => class.clone().unwrap_or_default(),
                };
                if last_hold.as_ref() != Some(&(name.clone(), c)) {
                    last_hold = Some((name, c));
                    let _ = std::fs::write(paths::data_dir().join("last_ship.json"), serde_json::json!({"ship": last_hold.as_ref().map(|h| &h.0), "scu": c}).to_string());
                }
            }
            let (hold, from) = match (here, &last_hold) {
                (Some(c), Some((n, _))) => (Some(c), Some(format!("{n}|0"))),
                (None, Some((n, c))) if class.is_none() => (Some(*c), Some(format!("{n}|1"))),
                _ => (None, None),
            };
            t.feed(&live, hold, trade_force);
            t.info.lock().expect("trade").publish(&mut snap, hold);
            snap.put(fields_gen::id::TRD_HOLD_SHIP, from.map_or(wire::Value::Absent, wire::Value::Str));
        }
        if let Some(w) = &mut wing {
            w.feed(&args.wing_handle, now);
            if let Some(note) = wing::CREW_NOTE.lock().expect("crew note").take() {
                w.note(&args.wing_handle, &note);
            }
            if sg.is_none() {
                w.publish(&mut snap, &args.wing_handle);
            }
        }
        if let Some(g) = &sg {
            g.publish(&mut snap);
        }
        if let Some(l) = &vmfd_link {
            l.publish(&mut snap);
        }
        #[cfg(feature = "verseguide-dev")]
        if let Some(v) = &vg {
            v.publish(&mut snap);
        }
        // VerseGuide gives the position and directions when it's on and has a position; otherwise
        // StarScreen's own navigation does. Its position also feeds ours, for directions to a
        // destination picked on a panel or in the app (VerseGuide has no route of its own then).
        {
            use fields_gen::id;
            // VerseGuide keeps its last spot until it's given another: once the game says you're
            // somewhere else (a station, another planet), it isn't where you are.
            let left = match snap.get(id::VG_BODY) {
                wire::Value::Str(v) => {
                    let map = starmap::DATA.lock().expect("starmap");
                    [id::LOC_BODY, id::LOC_PLACE].iter().any(|&i| matches!(snap.get(i), wire::Value::Str(g) if map.has_left(v, g)))
                }
                _ => false,
            };
            if left {
                for i in [id::VG_BODY, id::VG_LAT, id::VG_LON, id::VG_ALT, id::VG_SUN_DAY, id::VG_SUN_LINE, id::VG_SUN_RISE_S, id::VG_SUN_SET_S] {
                    snap.put(i, wire::Value::Absent);
                }
                snap.put(id::VG_SPOT_SRC, wire::Value::U8(0));
            }
            let on = matches!(snap.get(id::VG_STATE), wire::Value::U8(3)) && matches!(snap.get(id::VG_SPOT_SRC), wire::Value::U8(1..=2));
            if on {
                if let (wire::Value::Str(b), wire::Value::F32(la), wire::Value::F32(lo)) = (snap.get(id::VG_BODY), snap.get(id::VG_LAT), snap.get(id::VG_LON)) {
                    let alt = match snap.get(id::VG_ALT) { wire::Value::F32(a) => *a as f64, _ => 0.0 };
                    nav.vg_position(&b.clone(), *la as f64, *lo as f64, alt);
                }
            }
        }
        nav.tick(&live);
        instructor.tick(&live, now);
        room_lights.tick(&live, now);
        shaker.tick(&live, now);
        if args.landing_guide {
            landing.tick(&live, now);
        }
        {
            let vg_live = matches!(snap.get(fields_gen::id::VG_STATE), wire::Value::U8(3)) && matches!(snap.get(fields_gen::id::VG_SPOT_SRC), wire::Value::U8(1..=2));
            let maps = planet_maps.lock().expect("maps");
            nav.publish(&mut snap, vg_live, &maps);
        }
        ticker.apply(&mut snap, now);
        published.planet[3] = nav.points();
        published.planet[11] = nav.names();
        // The evening planner: learns quantum jumps, and moves a running route on at each stop.
        if let Some(next) = plan::tick(&data_dir, &live, &snap, nav.arrived_at().as_deref()) {
            if let Some(t) = navigator::Target::parse(&next) {
                tracing::info!("evening plan: on to {next}");
                nav.command(navigator::Cmd::Set(t));
            }
        }
        // Refinery orders, and the rock signature helper.
        if let Some(say) = refinery.tick() {
            tracing::info!("{say}");
            if let Some(v) = &mut voice {
                v.say(&say);
            }
        }
        if published.link == LinkState::Live {
            refinery.watch(&snap);
        }
        refinery.publish(&mut snap);
        // Where VerseGuide's destination is, and the PlanetFab pictures of the body you're on.
        {
            use fields_gen::id;
            fn s(snap: &snapshot::Snapshot, i: u16) -> Option<String> {
                match snap.get(i) { wire::Value::Str(v) => Some(v.clone()), _ => None }
            }
            fn f(snap: &snapshot::Snapshot, i: u16) -> Option<f64> {
                match snap.get(i) { wire::Value::F32(v) => Some(*v as f64), _ => None }
            }
            let maps = planet_maps.lock().expect("maps");
            // The body VerseGuide places you on, else the one the game says you're at.
            // A station or belt the game names as the body isn't one: no globe for it.
            let not_body = |b: &String| starmap::DATA.lock().expect("starmap").is_not_a_body(b);
            // Travelling there, and for a minute after the arrival card names it: the body you're
            // arriving at (the game can still say you're at the one you left), so the card and the
            // globe show it.
            if let wire::Value::I32(seq) = snap.get(id::ARRIVE_SEQ) {
                if arrive_seen != Some(*seq) {
                    arrive_seen = Some(*seq);
                    let place = s(&snap, id::ARRIVE_TITLE).unwrap_or_default();
                    arrive_body = starmap::DATA.lock().expect("starmap").body_of_place(&place).map(|b| (b, Instant::now()));
                }
            }
            let travelling = matches!(snap.get(id::QT_STATE), wire::Value::U8(3 | 4));
            let heading_to = travelling
                .then(|| s(&snap, id::QT_DEST))
                .flatten()
                .and_then(|d| starmap::DATA.lock().expect("starmap").body_of_place(&d));
            let arriving = arrive_body.as_ref().filter(|(_, t)| t.elapsed() < Duration::from_secs(60)).map(|(b, _)| b.clone());
            // Your position is on the body you're at: no "you are here" on one you're arriving at.
            let elsewhere = heading_to.as_ref().or(arriving.as_ref()).is_some_and(|b| s(&snap, id::VG_BODY).is_none_or(|v| !v.eq_ignore_ascii_case(b)));
            let body = heading_to
                .or(arriving)
                .or_else(|| s(&snap, id::VG_BODY))
                .or_else(|| s(&snap, id::LOC_BODY).filter(|b| !not_body(b)))
                .filter(|b| !b.is_empty());
            // Nothing to draw once the game says where you are and it isn't on a planet or moon
            // (a station, rest stop or open space in a system): not a made-up globe.
            let located = [id::LOC_BODY, id::LOC_SYSTEM].iter().any(|&i| s(&snap, i).is_some_and(|b| !b.is_empty()));
            snap.put(id::NAV_NO_BODY, wire::Value::Bool(body.is_none() && located));
            let radius = maps.radius_km.or_else(|| body.as_deref().and_then(planet::known_radius_km));
            if let Some(r) = radius {
                snap.put(id::VG_RADIUS_KM, wire::Value::F32(r as f32));
            }
            let (lat, lon) = (f(&snap, id::VG_LAT), f(&snap, id::VG_LON));
            let mut dest = match (f(&snap, id::VG_DEST_LAT), f(&snap, id::VG_DEST_LON)) {
                (Some(a), Some(b)) => Some((a, b)),
                _ => None,
            };
            if dest.is_none() {
                if let (Some(la), Some(lo), Some(d), Some(h), Some(r)) =
                    (lat, lon, s(&snap, id::VG_ROUTE_DIST).as_deref().and_then(planet::parse_distance_m), f(&snap, id::VG_ROUTE_HDG), radius)
                {
                    let p = planet::destination(la, lo, h, d, r);
                    snap.put(id::VG_DEST_LAT, wire::Value::F32(p.0 as f32));
                    snap.put(id::VG_DEST_LON, wire::Value::F32(p.1 as f32));
                    dest = Some(p);
                }
            }
            published.planet[0] = maps.globe.clone();
            published.planet[1] = maps.close.clone();
            drop(maps);
            for (k, fid) in [(0, id::PLANET_GLOBE_REV), (1, id::PLANET_CLOSE_REV)] {
                snap.put(fid, published.planet[k].as_ref().map_or(wire::Value::Absent, |t| wire::Value::I32(t.rev)));
            }
            if let Some(b) = body {
                let located = lat.is_some() && lon.is_some() && !elsewhere;
                let want = planet::Want { body: b, lat: lat.unwrap_or(0.0), lon: lon.unwrap_or(0.0), dest: dest.filter(|_| located), located, layer: nav.layer };
                let due = planet_asked.as_ref().is_none_or(|(w, t)| *w != want && t.elapsed() > Duration::from_secs(1));
                if due {
                    let _ = planet_tx.send(want.clone());
                    planet_asked = Some((want, Instant::now()));
                }
            } else {
                published.planet[0] = None;
                published.planet[1] = None;
                snap.put(id::PLANET_GLOBE_REV, wire::Value::Absent);
                snap.put(id::PLANET_CLOSE_REV, wire::Value::Absent);
            }
        }
        {
            use fields_gen::id;
            let place = match snap.get(id::LOC_PLACE) { wire::Value::Str(v) => v.clone(), _ => String::new() };
            let body = match snap.get(id::LOC_BODY) { wire::Value::Str(v) => v.clone(), _ => String::new() };
            let system = match snap.get(id::LOC_SYSTEM) { wire::Value::Str(v) => v.clone(), _ => String::new() };
            // StarMap's screenshot of where you're going, else the wiki's picture of where you are.
            let starmap = nav.dest_picture().or_else(|| navigator::Navigator::here_picture(&place, &body, &system));
            let ask = placepics::Ask { place, body, starmap };
            if ask != place_asked && !(ask.place.is_empty() && ask.body.is_empty() && ask.starmap.is_none()) {
                let _ = place_tx.send(ask.clone());
                place_asked = ask;
            }
            let pic = place_shown.lock().expect("places").pic.clone();
            match pic {
                Some(p) => {
                    if published.planet[2].as_ref().is_none_or(|t| t.rev != p.rev) {
                        published.planet[2] = Some(Arc::new(planet::PlanetTex {
                            kind: 2, rev: p.rev, w: p.w, h: p.h, lat0: 0.0, lon0: 0.0, dlat: 0.0, dlon: 0.0, px: p.px.clone(),
                        }));
                    }
                    snap.put(id::PLACE_PIC_REV, wire::Value::I32(p.rev));
                    snap.put(id::PLACE_PIC_CREDIT, wire::Value::Str(p.credit.clone()));
                    snap.put(id::PLACE_PIC_OF, wire::Value::Str(wire::truncate_utf8(&p.of, 62).to_owned()));
                }
                None => {
                    published.planet[2] = None;
                    snap.put(id::PLACE_PIC_REV, wire::Value::Absent);
                    snap.put(id::PLACE_PIC_CREDIT, wire::Value::Absent);
                    snap.put(id::PLACE_PIC_OF, wire::Value::Absent);
                }
            }
        }
        {
            // What can be harvested on the body you're on or at, from the game's data.
            use fields_gen::id;
            let body = match snap.get(id::LOC_BODY) { wire::Value::Str(v) => v.clone(), _ => String::new() };
            // A Wikelo trade you track: what's still to bring.
            let cid = match snap.get(id::CONTRACT_ID) { wire::Value::Str(v) => v.clone(), _ => String::new() };
            let needs = (!cid.is_empty()).then(gamedata::current).flatten().and_then(|gd| {
                let k = gamedata::contract_key(&cid);
                gd.wikelo.iter().find(|t| t.key == k).map(wikelo::missing_line)
            });
            snap.put(id::CONTRACT_NEEDS, needs.map_or(wire::Value::Absent, wire::Value::Str));
            // The loot at the place you're at.
            let loot = gamedata::current().and_then(|gd| {
                let (kind, name) = navigator::here_place()?;
                let ks = loot::at(&gd.loot, &kind, &name);
                (!ks.is_empty()).then(|| (name, loot::summary(&ks)))
            });
            match loot {
                Some((at, line)) => {
                    let (a, b) = split_field(&line);
                    snap.put(id::RES_LOOT_AT, wire::Value::Str(at));
                    snap.put(id::RES_LOOT, wire::Value::Str(a));
                    snap.put(id::RES_LOOT2, if b.is_empty() { wire::Value::Absent } else { wire::Value::Str(b) });
                }
                None => {
                    for f in [id::RES_LOOT_AT, id::RES_LOOT, id::RES_LOOT2] {
                        snap.put(f, wire::Value::Absent);
                    }
                }
            }
            let lines = resources_here(&body);
            // Each in two fields (63 bytes each), cut at a space, so long lists aren't cut short.
            let ids = [(id::RES_SHIP, id::RES_SHIP2), (id::RES_ROC, id::RES_ROC2), (id::RES_HAND, id::RES_HAND2), (id::RES_PLANT, id::RES_PLANT2)];
            for (i, (f, f2)) in ids.into_iter().enumerate() {
                let (a, b) = match &lines { Some(l) => split_field(&l[i]), None => (String::new(), String::new()) };
                snap.put(f, if a.is_empty() { wire::Value::Absent } else { wire::Value::Str(a) });
                snap.put(f2, if b.is_empty() { wire::Value::Absent } else { wire::Value::Str(b) });
            }
        }
        if voice.is_some() {
            snap.put(fields_gen::id::VOICE_STATE, wire::Value::U8(voice_state.min(3)));
            snap.put(fields_gen::id::VOICE_TEXT, wire::Value::Str(voice_text.clone()));
            snap.put(fields_gen::id::VOICE_SEQ, wire::Value::I32(voice_seq));
        }
        snap.put(fields_gen::id::QT_THEME_COLORS, wire::Value::Bool(args.qt_theme_colors));
        // The companion's last looked-up answer (an item, prices, runs): its card on the panels.
        match itemfinder::CARD.lock().expect("card").as_ref() {
            Some(c) => {
                snap.put(fields_gen::id::ITEM_SEQ, wire::Value::I32(c.seq as i32));
                snap.put(fields_gen::id::ITEM_NAME, wire::Value::Str(wire::truncate_utf8(&c.title, 63).to_owned()));
                snap.put(fields_gen::id::ITEM_KIND, wire::Value::Str(wire::truncate_utf8(&c.sub, 63).to_owned()));
                for k in 0..4u16 {
                    snap.put(fields_gen::id::ITEM_SHOP0 + k, c.rows.get(k as usize).map_or(wire::Value::Absent, |r| wire::Value::Str(wire::truncate_utf8(r, 63).to_owned())));
                }
                snap.put(fields_gen::id::ITEM_MORE, wire::Value::I32(c.more as i32));
                snap.put(fields_gen::id::ITEM_SOURCE, wire::Value::Str(c.source.clone()));
            }
            None => snap.put(fields_gen::id::ITEM_SEQ, wire::Value::I32(0)),
        }
        published.planet[7] = itemfinder::PICTURE.lock().expect("item picture").clone();
        snap.put(fields_gen::id::ITEM_PIC_REV, published.planet[7].as_ref().map_or(wire::Value::Absent, |t| wire::Value::I32(t.rev)));
        // The radio: quiet under the companion's voice; what it's playing, for the panels.
        radio::DUCK.store(companion::STATUS.lock().expect("companion").state == 4, std::sync::atomic::Ordering::Relaxed);
        let radio_on = radio::PLAYING.load(std::sync::atomic::Ordering::Relaxed);
        snap.put(fields_gen::id::RADIO_ON, wire::Value::Bool(radio_on));
        custompage::publish(&data_dir, &mut snap);
        usertheme::publish(&data_dir, &mut snap);
        published.planet[8] = orglogo::publish(&data_dir, &mut snap);
        if args.landing_guide {
            landing.publish(&live, &mut snap);
        }
        {
            let names = stations::names(radio::HAS_OWN.load(std::sync::atomic::Ordering::Relaxed));
            let at = radio::AT.load(std::sync::atomic::Ordering::Relaxed);
            let a = crate::wire::truncate_utf8(&names, 63).to_owned();
            let b = crate::wire::truncate_utf8(&names[a.len()..], 63).to_owned();
            snap.put(fields_gen::id::RADIO_STATIONS, wire::Value::Str(a));
            snap.put(fields_gen::id::RADIO_STATIONS2, if b.is_empty() { wire::Value::Absent } else { wire::Value::Str(b) });
            snap.put(fields_gen::id::RADIO_STATION_AT, wire::Value::U8(at));
            snap.put(fields_gen::id::RADIO_FREQ, stations::STATIONS.get(at as usize).map_or(wire::Value::Absent, |s| wire::Value::Str(s.freq.into())));
        }
        published.planet[15] = Some(stations::SHEET.clone());
        snap.put(fields_gen::id::RADIO_WAVE_STYLE, wire::Value::U8(radio::wave_style()));
        snap.put(fields_gen::id::RADIO_EQ, radio::eq_now().map_or(wire::Value::Absent, wire::Value::Str));
        match radio::wave_now() {
            Some((ms, w, bands)) => {
                snap.put(fields_gen::id::RADIO_WAVE, wire::Value::Str(w));
                snap.put(fields_gen::id::RADIO_WAVE_MS, wire::Value::I32(ms));
                // Low, mid and high only for the fine waveform, which shows them.
                let fine = radio::WAVE_FINE.load(std::sync::atomic::Ordering::Relaxed);
                snap.put(fields_gen::id::RADIO_WAVE_BANDS, if fine { wire::Value::Str(bands) } else { wire::Value::Absent });
            }
            None => {
                snap.put(fields_gen::id::RADIO_WAVE_BANDS, wire::Value::Absent);
                snap.put(fields_gen::id::RADIO_WAVE, wire::Value::Absent);
                snap.put(fields_gen::id::RADIO_WAVE_MS, wire::Value::I32(0));
            }
        }
        snap.put(fields_gen::id::RADIO_STATION, if radio_on { wire::Value::Str(crate::wire::truncate_utf8(&radio::STATION.lock().expect("radio"), 63).to_owned()) } else { wire::Value::Absent });
        published.planet[6] = if radio_on { radio::ART.lock().expect("radio art").clone() } else { None };
        snap.put(fields_gen::id::RADIO_ART_REV, published.planet[6].as_ref().map_or(wire::Value::Absent, |t| wire::Value::I32(t.rev)));
        {
            // Titles run long ("The People's Radio News - The Deep Dive - ..."): two fields' worth.
            let t = radio::TITLE.lock().expect("radio").clone();
            let a = crate::wire::truncate_utf8(&t, 63).to_owned();
            let b = crate::wire::truncate_utf8(&t[a.len()..], 63).to_owned();
            snap.put(fields_gen::id::RADIO_TITLE, if radio_on { wire::Value::Str(a) } else { wire::Value::Absent });
            snap.put(fields_gen::id::RADIO_TITLE2, if radio_on && !b.is_empty() { wire::Value::Str(b) } else { wire::Value::Absent });
        }
        // The radio's page comes up on a panel once it's playing (once each time it starts).
        if radio_on && !radio_page_shown {
            let since = *radio_on_since.get_or_insert(std::time::Instant::now());
            if since.elapsed() >= Duration::from_secs(2) {
                coord.lock().expect("coord").show_on_primary("RADIO");
                radio_page_shown = true;
            }
        } else if !radio_on {
            radio_on_since = None;
            radio_page_shown = false;
        }
        // The companion's waveform, kept in step with the sound card's play position.
        match voiceaudio::wave_now() {
            Some((seq, ms, wave)) => {
                snap.put(fields_gen::id::COMP_WAVE, wire::Value::Str(wave));
                snap.put(fields_gen::id::COMP_WAVE_MS, wire::Value::I32(ms));
                snap.put(fields_gen::id::COMP_WAVE_SEQ, wire::Value::I32(seq));
            }
            None => {
                snap.put(fields_gen::id::COMP_WAVE, wire::Value::Absent);
                snap.put(fields_gen::id::COMP_WAVE_MS, wire::Value::I32(0));
            }
        }
        match &model {
            Some(m) => snap.put(fields_gen::id::SHAPE_REV, wire::Value::I32(m.outline.rev)),
            None => snap.put(fields_gen::id::SHAPE_REV, wire::Value::Absent),
        }
        // The station you're at, or in quantum the one you're heading for: its lines and pads.
        {
            use fields_gen::id;
            let g = |i| match snap.get(i) { wire::Value::Str(v) if !v.is_empty() => Some(v.clone()), _ => None };
            let going = matches!(snap.get(id::QT_STATE), wire::Value::U8(3 | 4)).then(|| g(id::QT_DEST)).flatten();
            let ids = snapshot::PLACE_IDS.lock().expect("place ids").clone();
            stations.ask(match going {
                Some(d) => station::Ask { ids: vec![ids.1], names: vec![d] },
                None => station::Ask { ids: ids.0, names: [id::LOC_PLACE, id::LOC_BODY].into_iter().filter_map(g).collect() },
            });
            let shown = stations.shown.lock().expect("station").clone();
            snap.put(id::NAV_STATION_REV, shown.as_ref().map_or(wire::Value::Absent, |s| wire::Value::I32(s.1.rev)));
            snap.put(id::NAV_STATION, shown.as_ref().map_or(wire::Value::Absent, |s| wire::Value::Str(wire::truncate_utf8(&s.0, 62).to_owned())));
            published.planet[9] = shown.map(|s| s.1);
        }
        // The hologram's points go with the model, as picture kind 4.
        published.planet[4] = model.as_ref().and_then(|m| m.points.clone());
        // The on-foot body: built on its own thread when what's worn changes.
        {
            if body_sex_at.is_none_or(|t: std::time::Instant| t.elapsed().as_secs() > 60) {
                body_sex_at = Some(std::time::Instant::now());
                body_sex = match args.body.as_str() {
                    "female" => body::Sex::Female,
                    "male" => body::Sex::Male,
                    _ => body::sex_from_files(&passphrase::channel_dirs(args.game_dir.as_deref())).unwrap_or(body_sex),
                };
            }
            body.tick(body_sex, gamedata::p4k_path().as_deref());
            published.planet[5] = body.points.lock().expect("body").clone();
            snap.put(fields_gen::id::BODY_REV, published.planet[5].as_ref().map_or(wire::Value::Absent, |t| wire::Value::I32(t.rev)));
            snap.put(fields_gen::id::BODY_SEX, wire::Value::Str(body_sex.word().into()));
            let worn: Vec<String> = ["Armor_Undersuit", "Armor_Torso", "Armor_Helmet"]
                .iter()
                .filter_map(|p| body.worn.ports.get(*p))
                .map(|c| gamedata::current().and_then(|g| g.item_name(c).map(str::to_owned)).unwrap_or_else(|| c.clone()))
                .collect();
            snap.put(fields_gen::id::BODY_WORN, if worn.is_empty() { wire::Value::Absent } else { wire::Value::Str(crate::wire::truncate_utf8(&worn.join(" · "), 63).to_owned()) });
        }
        snap.put(fields_gen::id::HOLO_REV, published.planet[4].as_ref().map_or(wire::Value::Absent, |t| wire::Value::I32(t.rev)));
        let target = match (snap.get(fields_gen::id::TGT_PRESENT), snap.get(fields_gen::id::TGT_CLASS)) {
            (wire::Value::Bool(true), wire::Value::Str(c)) => Some(model_for(c).map(|m| m.outline).unwrap_or_else(|| Arc::clone(&generic_target))),
            _ => None,
        };
        snap.put(fields_gen::id::TGT_REV, target.as_ref().map_or(wire::Value::Absent, |t| wire::Value::I32(t.rev)));
        // Moving parts: follow the gear, VTOL and transformation at the game's own pace.
        let rigp = model.as_ref().and_then(|m| m.rig.clone());
        match &rigp {
            Some(r) => {
                if r.rev != motion_rev {
                    motion = rig::Motion::default();
                    motion_rev = r.rev;
                    xform_toggle.reset();
                }
                let class_now = match snap.get(fields_gen::id::VEH_CLASS) {
                    wire::Value::Str(c) => c.clone(),
                    _ => String::new(),
                };
                let st = |id: u16| match snap.get(id) {
                    wire::Value::U8(v) => Some(*v),
                    _ => None,
                };
                // Some ships (the Reliant) report their transformation as VTOL and send no
                // transformation state: their transform animation follows VTOL then.
                let mut hide_vtol = false;
                let mut vtol = st(fields_gen::id::VTOL);
                // The game reports VTOL on some ships with none (the Hurricane): a ship has a VTOL
                // mode only with engines that tilt or thrusters that work only in VTOL.
                if vtol.is_some() && r.rig.states[1].tracks.is_empty() {
                    let real = gamedata::current().is_some_and(|gd| gd.vtol_thrusters.contains(&class_now.to_ascii_lowercase()));
                    if !real {
                        vtol = None;
                        hide_vtol = true;
                    }
                }
                // The Hull series: a button the game doesn't report, followed here. Others with no
                // transformation state (the Reliant) report it as VTOL.
                // (the state this bridge published last time isn't the game's)
                let game_xform = if xform_ours { None } else { st(fields_gen::id::TRANSFORM) };
                let by_button = game_xform.is_none() && !r.rig.states[2].tracks.is_empty() && rig::transform_by_button(&class_now);
                // The Reliant is flat until Transform is pressed (Left Alt+K by default, or your own
                // key from the game's keybindings): the toggle says 1 until then, 3 after.
                let flip = rig::starts_transformed(&class_now);
                // Lowering the Reliant's gear flattens its wings in the game: the toggle follows.
                let gear_down = matches!(st(fields_gen::id::GEAR), Some(2 | 3));
                if flip && gear_down && !gear_was_down {
                    xform_toggle.reset();
                }
                gear_was_down = gear_down;
                let mut pressed = None;
                let xform = game_xform.or_else(|| {
                    if r.rig.states[2].tracks.is_empty() {
                        None
                    } else if by_button {
                        let t = xform_toggle.step();
                        pressed = Some(t);
                        Some(if flip { 4 - t } else { t })
                    } else {
                        vtol
                    }
                });
                // Shown to the panels as if the game had said it, so they offer the button.
                xform_ours = by_button;
                let gear = st(fields_gen::id::GEAR);
                if by_button {
                    snap.put(fields_gen::id::TRANSFORM, wire::Value::U8(pressed.or(xform).unwrap_or(1)));
                }
                if hide_vtol {
                    snap.put(fields_gen::id::VTOL, wire::Value::Absent);
                }
                motion.step(&r.rig, [gear, vtol, xform], now);
                let xf = r.rig.transforms(motion.prog);
                if published.parts.as_ref().is_none_or(|p| p.0 != r.rev || p.1 != xf) {
                    published.parts = Some(Arc::new((r.rev, xf)));
                }
            }
            None => {
                published.parts = None;
                motion_rev = 0;
            }
        }
        published.model = model;
        published.target = target;
        if let Some(d) = director.as_mut() {
            if published.link == LinkState::Live || is_demo {
                d.tick(&snap, &mut coord.lock().expect("coord"));
            }
        }
        sessions.publish(&mut snap);
        // Timers: counted for the panels; one that runs out shows as a card and is said.
        for r in timers::tick(&data_dir, &mut snap) {
            tracing::info!("timer: {} ({})", r.title, r.sub);
            itemfinder::show_card(r.title, r.sub, Vec::new(), "Timers".into());
            match (&companion, &mut voice) {
                (Some(c), _) => {
                    let _ = c.tx.send(companion::Req::Say(r.say));
                }
                (None, Some(v)) => v.say(&r.say),
                _ => {}
            }
        }
        if overlay_at.is_none_or(|t| now.duration_since(t) >= Duration::from_millis(250)) {
            overlay_at = Some(now);
            overlay::feed(&snap, published.link == LinkState::Live, sessions.current(now));
        }
        snap.put(fields_gen::id::DIST_AU, wire::Value::U8(navcore::au() as u8));
        // The ship's power layout from the game files (its default loadout).
        {
            let class = match snap.get(fields_gen::id::VEH_CLASS) {
                wire::Value::Str(c) => c.clone(),
                _ => String::new(),
            };
            if class != power_for.0 {
                let found = gamedata::current().and_then(|g| rig::lookup(&g.vehicles, &class).map(|(_, v)| (v.power, v.power_cols.clone())));
                let found_power = found.as_ref().and_then(|f| f.0);
                if found_power.is_some() || class.is_empty() {
                    power_for = (class, found_power);
                    power_layout = found.map(|f| f.1).unwrap_or_default();
                }
            }
            snap.put(fields_gen::id::PWR_LAYOUT, if power_layout.is_empty() { wire::Value::Absent } else { wire::Value::Str(power_layout.clone()) });
            let pw = power_for.1;
            let put = |snap: &mut snapshot::Snapshot, i: u16, v: Option<u8>| snap.put(i, v.map_or(wire::Value::Absent, wire::Value::U8));
            put(&mut snap, fields_gen::id::PWR_OUTPUT, pw.map(|p| p.output));
            put(&mut snap, fields_gen::id::PWR_SEG_WPN, pw.map(|p| p.weapons));
            put(&mut snap, fields_gen::id::PWR_SEG_ENG, pw.map(|p| p.engines));
            put(&mut snap, fields_gen::id::PWR_SEG_SHD, pw.map(|p| p.shields));
            put(&mut snap, fields_gen::id::PWR_SEG_COOL, pw.map(|p| p.coolers));
            put(&mut snap, fields_gen::id::PWR_SEG_OTHER, pw.map(|p| p.other));
        }
        published.snap = Arc::new(snap);

        published.link = match status {
            ConnectionStatus::Unauthenticated => LinkState::Rejected,
            _ if rec.playing() => LinkState::Live,
            ConnectionStatus::Connected if frame.is_some() => {
                if last_new_frame.elapsed() > Duration::from_secs(5) { LinkState::Stale } else { LinkState::Live }
            }
            ConnectionStatus::Connected | ConnectionStatus::Connecting => LinkState::Connecting,
            _ => LinkState::NoGame,
        };
        if app_mode {
            let txt = |f| match published.snap.get(f) {
                wire::Value::Str(x) => x.clone(),
                _ => String::new(),
            };
            let mut g = app::GAME.lock().expect("game");
            g.link = match published.link {
                LinkState::Live if is_demo => "Demo flight".into(),
                LinkState::Live => "Connected to Star Citizen".into(),
                LinkState::Stale => "Connected, no new data".into(),
                LinkState::Connecting => "Connecting to Star Citizen".into(),
                LinkState::Rejected => "Star Citizen refused the telemetry passphrase".into(),
                _ => "Waiting for Star Citizen (turn on Game Telemetry in its options)".into(),
            };
            g.ship = txt(fields_gen::id::VEH_NAME);
            g.place = txt(fields_gen::id::LOC_PLACE);
        }
        if let Some(m) = mqtt.as_mut() {
            m.feed(&published.snap, std::time::Instant::now());
        }
        if let Some(u) = udp_json.as_mut() {
            u.feed(&published.snap, std::time::Instant::now());
        }
        pub_tx.send_replace(published.clone());
    }

    task.abort();
    // Give the recorder a moment to flush its last chunk.
    tokio::time::sleep(Duration::from_millis(200)).await;
    drop(source);
    Ok(())
}

/// Says why a spoken command didn't happen (a panel's button shows it on the panel).
fn tell(panel: &str, code: u8) {
    if panel == "voice" {
        if let Some(line) = actions::why_not(code) {
            *voice::SAY_LATER.lock().expect("say later") = Some(line.to_owned());
        }
    }
}

/// Carries out what the take-off asks for. What it says goes out as an answer that came back.
fn do_takeoff(todo: Vec<takeoff::Do>, act_tx: &tokio::sync::mpsc::Sender<ActionRequest>) {
    for d in todo {
        match d {
            takeoff::Do::Press(action) => {
                let _ = act_tx.try_send(ActionRequest { panel: "voice".into(), action: action.into(), hold_ms: 0, reply: Box::new(|_| {}) });
            }
            takeoff::Do::Up(true) => {
                if let Err(e) = keybinds::hold("v_strafe_up") {
                    tracing::warn!("take off: {e:#}");
                }
            }
            takeoff::Do::Up(false) => keybinds::let_go(),
            takeoff::Do::Say(line) => *voice::SAY_LATER.lock().expect("say later") = Some(line.to_owned()),
        }
    }
}

/// The StarMap place at a position in its body's turning frame (metres), within 300 m.
fn place_at(p: [f64; 3]) -> Option<String> {
    let km = p.map(|x| x / 1000.0);
    let d = starmap::DATA.lock().expect("starmap");
    d.pois
        .iter()
        .map(|q| (navcore::dist(q.local_km, km), &q.name))
        .filter(|(m, n)| *m < 0.3 && !navigator::raw_name(n))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, n)| n.clone())
}

/// The planets and moons a plant or ore is found on, the likeliest first, from the game's harvest
/// data. None when the data doesn't say.
fn grows_where(name: &str) -> Option<String> {
    let gd = gamedata::current()?;
    let base = name.replace(" (ore)", "").replace(" (raw)", "");
    let mut on: Vec<(f32, &String)> = gd.harvest.iter().filter_map(|(code, l)| l.iter().find(|h| h.name.eq_ignore_ascii_case(&base)).map(|h| (h.share, code))).collect();
    on.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
    let d = starmap::DATA.lock().expect("starmap");
    let names: Vec<String> = on.iter().filter_map(|(_, code)| d.containers.iter().find(|c| c.code == **code).map(|c| c.body.name.clone())).take(3).collect();
    (!names.is_empty()).then(|| names.join(", "))
}

/// The four "Resources here" lines (ship, ground vehicle, by hand, plants) for a body by its
/// name, from its game code in StarMap and the game's harvestable data. Remembered per body.
fn resources_here(body: &str) -> Option<[String; 4]> {
    static LAST: std::sync::Mutex<Option<(String, usize, Option<[String; 4]>)>> = std::sync::Mutex::new(None);
    if body.is_empty() {
        return None;
    }
    let gd = gamedata::current()?;
    let gen = std::sync::Arc::as_ptr(&gd) as usize;
    let mut last = LAST.lock().expect("resources");
    if let Some((b, g, l)) = last.as_ref() {
        if b == body && *g == gen {
            return l.clone();
        }
    }
    let code = starmap::DATA.lock().expect("starmap").container(body).map(|c| c.code.clone()).unwrap_or_default();
    let out = gd.harvest.get(&code).map(|list| ['S', 'G', 'F', 'P'].map(|k| gamedata::harvest_line(list, k)));
    *last = Some((body.to_owned(), gen, out.clone()));
    out
}

/// In a ground vehicle or the ATLS the game sends no vehicle, only your seat: fill the vehicle
/// in from the seat (the game's files say which vehicle each seat belongs to).
fn ride_from_seat(snap: &mut snapshot::Snapshot) {
    use fields_gen::id;
    if matches!(snap.get(id::VEH_PRESENT), wire::Value::Bool(true)) {
        return;
    }
    let seat = match snap.get(id::SEAT) { wire::Value::Str(v) => v.to_lowercase(), _ => return };
    let key = seat.trim().trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_');
    let Some(gd) = gamedata::current() else { return };
    let Some((class, name)) = gd.rides.get(key) else { return };
    let class = class.to_uppercase();
    snap.put(id::VEH_PRESENT, wire::Value::Bool(true));
    snap.put(id::VEH_TYPE, wire::Value::U8(2));
    snap.put(id::VEH_NAME, wire::Value::Str(name.replace("\\n", " ").trim().to_owned()));
    snap.put(id::VEH_MAKER_CODE, wire::Value::Str(snapshot::maker_code(&class, "")));
    snap.put(id::VEH_CLASS, wire::Value::Str(class));
}

/// Where you are by name: the place, its body and its system (from the game log, /showlocation or
/// VerseGuide, as the panels show it).
fn here_names(s: &snapshot::Snapshot) -> (String, String, String) {
    let g = |f| match s.get(f) {
        wire::Value::Str(v) => v.clone(),
        _ => String::new(),
    };
    (g(fields_gen::id::LOC_PLACE), g(fields_gen::id::LOC_BODY), g(fields_gen::id::LOC_SYSTEM))
}
