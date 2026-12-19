//! VerseMFD bridge: connects to the Star Citizen telemetry service on this PC and feeds
//! ESP32 touchscreen panels over USB serial.
//!
//! Unofficial and independent. Not endorsed or supported by Cloud Imperium Games or Roberts
//! Space Industries. Uses the Star Citizen SDK crates under the Star Citizen Developer Terms.

mod demo;
mod fields_gen;
mod panels;
mod passphrase;
mod shipmodel;
mod snapshot;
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

const VERSION: &str = concat!("versemfd-bridge ", env!("CARGO_PKG_VERSION"));

#[derive(Parser, Debug)]
#[command(name = "versemfd-bridge", version, about = "Feeds VerseMFD touchscreen panels from the Star Citizen telemetry service on this PC.")]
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
    /// Star Citizen install folder, if not in C:\Program Files\Roberts Space Industries.
    #[arg(long, value_name = "DIR")]
    game_dir: Option<PathBuf>,
    /// Only use these serial ports (e.g. --port COM5 --port COM7). Default: scan USB serial ports.
    #[arg(long = "port", value_name = "PORT")]
    ports: Vec<String>,
    /// Scan every serial port, not only ESP32-style USB serial chips.
    #[arg(long)]
    scan_all: bool,
    /// Draw your actual ship on the panels' hologram, using FleetYards.net's public 3D models.
    /// Off by default: the bridge then contacts FleetYards (only for the ships you fly) and keeps the
    /// files in a cache folder on this PC. Without it the panels show a generic ship.
    #[arg(long)]
    ship_models: bool,
    /// Where --ship-models keeps its files. Default: %LOCALAPPDATA%\VerseMFD\models.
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
    /// Stop after this many seconds (handy with --record-wire).
    #[arg(long, value_name = "SECS")]
    seconds: Option<u64>,
    /// List serial ports and exit.
    #[arg(long)]
    list_ports: bool,
}

enum Source {
    Game,
    Demo(#[allow(dead_code)] MockServer),
    Replay(#[allow(dead_code)] MockServer),
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("VMFD_LOG").unwrap_or_else(|_| "info,h2=warn,tower=warn,hyper=warn".into()),
        )
        .with_target(false)
        .init();

    let args = Args::parse();
    if args.list_ports {
        panels::list_ports();
        return Ok(());
    }

    println!("{VERSION}: unofficial VerseMFD bridge for Star Citizen telemetry.");
    println!("Not endorsed or supported by Cloud Imperium Games. Telemetry stays on this PC and your panels.");

    // Pick the source.
    let (source, addr, pass) = if args.demo {
        let ships: Vec<&'static demo::DemoShip> = match &args.demo_ship {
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
    if !args.no_scan {
        let cfg = panels::DiscoveryConfig { explicit_ports: args.ports.clone(), scan_all: args.scan_all, baud: args.baud };
        let (p, a) = (pub_rx.clone(), act_tx.clone());
        std::thread::spawn(move || panels::discover_forever(cfg, p, a, VERSION));
    }
    if let Some(path) = &args.record_wire {
        let link = panels::RecordLink::create(path).with_context(|| format!("can't create {}", path.display()))?;
        let (p, a) = (pub_rx.clone(), act_tx.clone());
        std::thread::spawn(move || panels::run_session(Box::new(link), p, a, VERSION, Vec::new()));
        tracing::info!("recording the panel byte stream to {}", path.display());
    }

    // Actions: only ones a player pressed on a panel, only ones the game allows.
    let game_links = Arc::new(std::sync::RwLock::new((receivers.channel.clone(), receivers.actions.clone())));
    {
        let game_links = Arc::clone(&game_links);
        tokio::spawn(async move {
            while let Some(req) = act_rx.recv().await {
                let (channel, allow) = game_links.read().expect("links").clone();
                let link = channel.borrow().clone();
                let Some(link) = link else {
                    (req.reply)(status::NOT_CONNECTED);
                    continue;
                };
                let allowed = allow.borrow().clone();
                match allowed {
                    Some(list) if list.is_empty() => {
                        (req.reply)(status::ACTIONS_OFF);
                        continue;
                    }
                    Some(list) if !list.iter().any(|a| a.action_name == req.action) => {
                        tracing::warn!(panel = req.panel, action = req.action, "action is not in the game's allowlist");
                        (req.reply)(status::NOT_ALLOWED);
                        continue;
                    }
                    _ => {}
                }
                let hold = (req.hold_ms > 0).then_some(u32::from(req.hold_ms.min(10_000)));
                let code = match trigger_game_action(&link, &req.action, hold).await {
                    Ok(s) => s as u8,
                    Err(e) => {
                        tracing::warn!(action = req.action, "action failed: {e}");
                        5
                    }
                };
                (req.reply)(code);
            }
        });
    }

    // Ship outlines: the generic one at once, real ones from FleetYards on a worker thread.
    let generic = Arc::new(shipmodel::generic_outline());
    let outlines: Arc<std::sync::Mutex<std::collections::HashMap<String, Option<Arc<shipmodel::Outline>>>>> = Default::default();
    let model_tx = if args.ship_models {
        let dir = args.model_cache.clone().unwrap_or_else(shipmodel::FleetYards::default_dir);
        let fy = shipmodel::FleetYards::new(dir.clone())?;
        tracing::info!("ship models from FleetYards.net, cached in {}", dir.display());
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let store = Arc::clone(&outlines);
        std::thread::spawn(move || {
            while let Ok(class) = rx.recv() {
                let got = match fy.outline(&class) {
                    Ok(Some(o)) => {
                        tracing::info!(class, segments = o.segs.len(), "ship outline ready");
                        Some(Arc::new(o))
                    }
                    Ok(None) => {
                        tracing::info!(class, "FleetYards has no model of this ship; using the generic one");
                        None
                    }
                    Err(e) => {
                        tracing::warn!(class, "couldn't get the ship model: {e:#}");
                        None
                    }
                };
                store.lock().expect("outlines").insert(class, got);
            }
        });
        Some(tx)
    } else {
        None
    };
    let mut asked: std::collections::HashSet<String> = Default::default();

    // Publish loop.
    let mut frames = receivers.frames.clone();
    let mut status_rx = receivers.status.clone();
    let mut contract = ContractLatch::default();
    let mut last_seq: Option<u64> = None;
    let mut last_new_frame = Instant::now();
    let mut published = Published::initial();
    let mut tick = tokio::time::interval(Duration::from_millis(250));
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
        if !is_game && matches!(status, ConnectionStatus::Disconnected { .. }) {
            // The demo or replay ran out of frames: start again at once.
            task.reconnect_now();
        }

        let frame = frames.borrow_and_update().clone();
        if let Some(f) = &frame {
            let seq = f.header.as_ref().map(|h| h.sequence);
            if seq != last_seq {
                last_seq = seq;
                last_new_frame = Instant::now();
                contract.absorb(f);
                if let Some(ev) = &f.events {
                    for e in &ev.events {
                        published.event_seq += 1;
                        published.events.push((published.event_seq, e.r#type.clamp(0, 255) as u8));
                    }
                    let keep = published.events.len().saturating_sub(16);
                    published.events.drain(..keep);
                }
                let mut snap = snapshot::build(f, contract.current());
                let class = match snap.get(fields_gen::id::VEH_CLASS) {
                    wire::Value::Str(c) if !c.is_empty() => Some(c.clone()),
                    _ => None,
                };
                published.outline = class.map(|c| {
                    let key = shipmodel::class_key(&c);
                    if let Some(tx) = &model_tx {
                        if asked.insert(key.clone()) {
                            let _ = tx.send(c.clone());
                        }
                    }
                    outlines.lock().expect("outlines").get(&key).cloned().flatten().unwrap_or_else(|| Arc::clone(&generic))
                });
                match &published.outline {
                    Some(o) => snap.put(fields_gen::id::SHAPE_REV, wire::Value::I32(o.rev)),
                    None => snap.put(fields_gen::id::SHAPE_REV, wire::Value::Absent),
                }
                published.snap = Arc::new(snap);
            }
        } else if contract.clear() {
            published.snap = Arc::new(snapshot::Snapshot::empty());
        }

        published.link = match status {
            ConnectionStatus::Unauthenticated => LinkState::Rejected,
            ConnectionStatus::Connected if frame.is_some() => {
                if last_new_frame.elapsed() > Duration::from_secs(5) { LinkState::Stale } else { LinkState::Live }
            }
            ConnectionStatus::Connected | ConnectionStatus::Connecting => LinkState::Connecting,
            _ => LinkState::NoGame,
        };
        pub_tx.send_replace(published.clone());
    }

    task.abort();
    // Give the recorder a moment to flush its last chunk.
    tokio::time::sleep(Duration::from_millis(200)).await;
    drop(source);
    Ok(())
}
