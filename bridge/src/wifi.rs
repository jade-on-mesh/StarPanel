//! Wi-Fi panels: phones and tablets running the StarScreen Android app join as panels over the
//! local network, speaking the same protocol as a USB panel. Off unless `--wifi`.
//!
//! - **Finding the PC.** The bridge announces itself on UDP port 2963 every two seconds
//!   (`STARSCREEN-WIFI 1 <tcp port> <name>`) and answers a `STARSCREEN-WIFI? 1` query the same way.
//! - **Pairing.** A new device proves it knows the 6-digit code shown in StarScreen (Options > Wi-Fi
//!   panels) and is given a key of its own; after that it signs in with its key. Wrong codes are
//!   rate-limited per address and overall. Devices can be forgotten in the app.
//! - **Local only.** Connections and queries from addresses outside the local network (private,
//!   link-local and loopback ranges) are refused.
//!
//! Handshake (text lines), then the usual panel frames both ways:
//! ```text
//! bridge:  STARSCREEN-WIFI 1 <bridge nonce, 32 hex> <bridge name>
//! device:  PAIR <id> <device nonce> <hex HMAC-SHA256(code,  "starscreen pair\n{bn}\n{dn}\n{id}")> <name>
//!      or  AUTH <id> <device nonce> <hex HMAC-SHA256(key,   "starscreen auth\n{bn}\n{dn}\n{id}")> <name>
//! bridge:  OK <key>   (after PAIR)  |  OK  (after AUTH)  |  NO <reason>
//! ```

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use ring::hmac;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};

use crate::panels::{ActionRequest, PanelLink, Published, Shared};

pub const DEFAULT_PORT: u16 = 2962;
pub const BEACON_PORT: u16 = 2963;
const MAGIC: &str = "STARSCREEN-WIFI";

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub key: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Store {
    pub code: String,
    #[serde(default)]
    pub devices: Vec<Device>,
}

fn store_file() -> PathBuf {
    crate::paths::data_dir().join("wifi.json")
}

fn random_hex(bytes: usize) -> String {
    use ring::rand::SecureRandom;
    let mut b = vec![0u8; bytes];
    ring::rand::SystemRandom::new().fill(&mut b).expect("random");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn new_code() -> String {
    use ring::rand::SecureRandom;
    let mut b = [0u8; 4];
    ring::rand::SystemRandom::new().fill(&mut b).expect("random");
    format!("{:06}", u32::from_le_bytes(b) % 1_000_000)
}

/// The pairing code and paired devices, made on first use.
pub fn load_store() -> Store {
    let mut s: Store = std::fs::read(store_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if s.code.len() != 6 {
        s.code = new_code();
        save_store(&s);
    }
    s
}

pub fn save_store(s: &Store) {
    let _ = std::fs::create_dir_all(crate::paths::data_dir());
    if let Ok(j) = serde_json::to_vec_pretty(s) {
        let _ = std::fs::write(store_file(), j);
    }
}

/// A new pairing code (devices already paired keep working).
pub fn renew_code() -> String {
    let mut s = load_store();
    s.code = new_code();
    save_store(&s);
    s.code
}

pub fn forget(id: &str) {
    let mut s = load_store();
    s.devices.retain(|d| d.id != id);
    save_store(&s);
}

/// Private, link-local, loopback and shared (CGNAT, as Tailscale uses) addresses.
pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local() || (v.octets()[0] == 100 && (v.octets()[1] & 0xC0) == 64),
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return is_local(IpAddr::V4(m));
            }
            let s = v.segments()[0];
            v.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
        }
    }
}

/// This computer's name, shown on the phone.
pub fn host_name() -> String {
    let n = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| "StarScreen".into());
    clean_name(&n)
}

fn clean_name(n: &str) -> String {
    let s: String = n.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if s.is_empty() {
        "device".into()
    } else {
        s
    }
}

/// The address phones on this network reach this computer at (the default route's), if any.
pub fn local_addr() -> Option<IpAddr> {
    // Connecting a UDP socket sends nothing; it only picks the outgoing interface.
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_unspecified())
}

fn mac(key: &str, parts: &[&str]) -> String {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
    hmac::sign(&k, parts.join("\n").as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn mac_ok(key: &str, parts: &[&str], given: &str) -> bool {
    let want = mac(key, parts);
    // Constant-time comparison.
    want.len() == given.len() && want.bytes().zip(given.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
}

/// Failed attempts, per address and overall, so the 6-digit code can't be guessed.
#[derive(Default)]
struct Limits {
    per_ip: HashMap<IpAddr, (u32, Instant)>,
    all: Vec<Instant>,
}

const WINDOW: Duration = Duration::from_secs(600);

impl Limits {
    fn blocked(&mut self, ip: IpAddr) -> bool {
        self.all.retain(|t| t.elapsed() < WINDOW);
        let ip_blocked = self.per_ip.get(&ip).is_some_and(|(n, t)| *n >= 5 && t.elapsed() < WINDOW);
        ip_blocked || self.all.len() >= 30
    }
    fn failed(&mut self, ip: IpAddr) {
        self.all.push(Instant::now());
        let e = self.per_ip.entry(ip).or_insert((0, Instant::now()));
        if e.1.elapsed() >= WINDOW {
            *e = (0, Instant::now());
        }
        e.0 += 1;
        e.1 = Instant::now();
    }
}

pub enum Verdict {
    Paired { name: String, key: String },
    Known { name: String },
    Refused(String),
}

/// Checks one handshake line against the store. Pure, so it can be tested.
pub fn check(store: &mut Store, bridge_nonce: &str, line: &str) -> Verdict {
    let mut it = line.trim_end().splitn(5, ' ');
    let (Some(kind), Some(id), Some(dn), Some(m)) = (it.next(), it.next(), it.next(), it.next()) else {
        return Verdict::Refused("bad request".into());
    };
    let name = clean_name(it.next().unwrap_or("device"));
    let id_ok = (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !id_ok || !(16..=64).contains(&dn.len()) || !dn.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Verdict::Refused("bad request".into());
    }
    match kind {
        "PAIR" => {
            if !mac_ok(&store.code, &["starscreen pair", bridge_nonce, dn, id], m) {
                return Verdict::Refused("wrong pairing code".into());
            }
            let key = random_hex(32);
            store.devices.retain(|d| d.id != id);
            store.devices.push(Device { id: id.to_owned(), name: name.clone(), key: key.clone() });
            Verdict::Paired { name, key }
        }
        "AUTH" => match store.devices.iter_mut().find(|d| d.id == id) {
            Some(d) if mac_ok(&d.key, &["starscreen auth", bridge_nonce, dn, id], m) => {
                d.name = name.clone();
                Verdict::Known { name }
            }
            Some(_) => Verdict::Refused("this device's key doesn't match: pair it again".into()),
            None => Verdict::Refused("this device isn't paired: pair it again".into()),
        },
        _ => Verdict::Refused("bad request".into()),
    }
}

/// A Wi-Fi panel's connection.
pub struct NetLink {
    stream: TcpStream,
    name: String,
}

impl PanelLink for NetLink {
    fn read_some(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.stream.read(buf) {
            Ok(0) => Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the device disconnected")),
            Ok(n) => Ok(n),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(0),
            Err(e) => Err(e),
        }
    }
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.stream.write_all(bytes)
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn can_flash(&self) -> bool {
        false
    }
}

/// Starts the beacon and the listener. Returns once both are running.
pub fn start(port: u16, published: watch::Receiver<Published>, actions: mpsc::Sender<ActionRequest>, shared: Shared, version: &'static str) -> Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| anyhow!("Wi-Fi panels: port {port} is taken: {e}"))?;
    let name = host_name();
    {
        let name = name.clone();
        thread::spawn(move || beacon(port, &name));
    }
    let _ = load_store(); // make the pairing code
    tracing::info!(
        "Wi-Fi panels: listening on port {port}{}; pair a phone with the code in StarScreen's Options",
        local_addr().map(|a| format!(" ({a})")).unwrap_or_default()
    );
    let limits = Arc::new(Mutex::new(Limits::default()));
    let active: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let Ok(peer) = stream.peer_addr() else { continue };
            if !is_local(peer.ip()) {
                tracing::warn!("Wi-Fi panels: refused {} (not on the local network)", peer.ip());
                continue;
            }
            let (p, a, sh, lim, act, name) = (published.clone(), actions.clone(), shared.clone(), Arc::clone(&limits), Arc::clone(&active), name.clone());
            thread::spawn(move || {
                if let Err(e) = serve(stream, peer, &name, p, a, sh, lim, act, version) {
                    tracing::info!("Wi-Fi panel {}: {e:#}", peer.ip());
                }
            });
        }
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn serve(
    stream: TcpStream,
    peer: SocketAddr,
    bridge_name: &str,
    published: watch::Receiver<Published>,
    actions: mpsc::Sender<ActionRequest>,
    shared: Shared,
    limits: Arc<Mutex<Limits>>,
    active: Arc<Mutex<Vec<String>>>,
    version: &'static str,
) -> Result<()> {
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut w = stream.try_clone()?;
    let nonce = random_hex(16);
    writeln!(w, "{MAGIC} 1 {nonce} {bridge_name}")?;
    let mut reader = BufReader::new(stream.try_clone()?.take(512));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    if limits.lock().expect("limits").blocked(peer.ip()) {
        writeln!(w, "NO too many wrong codes: wait ten minutes, or make a new code in StarScreen")?;
        return Ok(());
    }
    let mut store = load_store();
    let name = match check(&mut store, &nonce, &line) {
        Verdict::Paired { name, key, .. } => {
            save_store(&store);
            writeln!(w, "OK {key}")?;
            tracing::info!("Wi-Fi panels: paired {name} ({})", peer.ip());
            name
        }
        Verdict::Known { name } => {
            save_store(&store);
            writeln!(w, "OK")?;
            name
        }
        Verdict::Refused(why) => {
            limits.lock().expect("limits").failed(peer.ip());
            writeln!(w, "NO {why}")?;
            return Err(anyhow!("refused: {why}"));
        }
    };
    // Anything the device sent after its line is panel data.
    let first = reader.buffer().to_vec();
    drop(reader);
    let mut port = format!("wifi:{}", name.replace(char::is_whitespace, "-"));
    {
        let mut a = active.lock().expect("active");
        let base = port.clone();
        let mut n = 2;
        while a.contains(&port) {
            port = format!("{base}-{n}");
            n += 1;
        }
        a.push(port.clone());
    }
    stream.set_read_timeout(Some(Duration::from_millis(5)))?;
    let link = NetLink { stream, name: port.clone() };
    let _ = crate::panels::run_session(Box::new(link), published, actions, shared, version, first);
    active.lock().expect("active").retain(|p| p != &port);
    Ok(())
}

/// Desktop panels: StarScreen Panel windows on this PC (any monitor, including small USB screens).
/// They connect over loopback only, so they need no pairing: the first line names the window
/// ("STARSCREEN-DESKTOP 1 <name>"), then it's an ordinary panel link.
pub const DESKTOP_PORT: u16 = 2964;

pub fn start_desktop(published: watch::Receiver<Published>, actions: mpsc::Sender<ActionRequest>, shared: Shared, version: &'static str) -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", DESKTOP_PORT)).map_err(|e| anyhow!("desktop panels: port {DESKTOP_PORT} is taken: {e}"))?;
    let active: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let Ok(peer) = stream.peer_addr() else { continue };
            if !peer.ip().is_loopback() {
                continue;
            }
            let (p, a, sh, act) = (published.clone(), actions.clone(), shared.clone(), Arc::clone(&active));
            thread::spawn(move || {
                if let Err(e) = serve_desktop(stream, p, a, sh, act, version) {
                    tracing::info!("desktop panel: {e:#}");
                }
            });
        }
    });
    tracing::info!("desktop panels: listening on 127.0.0.1:{DESKTOP_PORT}");
    Ok(())
}

fn serve_desktop(stream: TcpStream, published: watch::Receiver<Published>, actions: mpsc::Sender<ActionRequest>, shared: Shared, active: Arc<Mutex<Vec<String>>>, version: &'static str) -> Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream.try_clone()?.take(256));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let name = line.trim().strip_prefix("STARSCREEN-DESKTOP 1").map(|n| clean_name(n.trim())).filter(|n| !n.is_empty()).ok_or_else(|| anyhow!("not a desktop panel"))?;
    let first = reader.buffer().to_vec();
    drop(reader);
    let mut port = format!("desk:{}", name.replace(char::is_whitespace, "-"));
    {
        let mut a = active.lock().expect("active");
        let base = port.clone();
        let mut n = 2;
        while a.contains(&port) {
            port = format!("{base}-{n}");
            n += 1;
        }
        a.push(port.clone());
    }
    tracing::info!("desktop panel {name} connected");
    stream.set_read_timeout(Some(Duration::from_millis(5)))?;
    let link = NetLink { stream, name: port.clone() };
    let _ = crate::panels::run_session(Box::new(link), published, actions, shared, version, first);
    active.lock().expect("active").retain(|p| p != &port);
    Ok(())
}

/// Announces the bridge and answers queries, on UDP port 2963.
fn beacon(port: u16, name: &str) {
    let msg = format!("{MAGIC} 1 {port} {name}");
    let sock = match UdpSocket::bind(("0.0.0.0", BEACON_PORT)).or_else(|_| UdpSocket::bind("0.0.0.0:0")) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("Wi-Fi panels: no beacon ({e}); phones can still connect by address");
            return;
        }
    };
    let _ = sock.set_broadcast(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(500)));
    let mut last = Instant::now() - Duration::from_secs(10);
    let mut buf = [0u8; 128];
    loop {
        if last.elapsed() >= Duration::from_secs(2) {
            last = Instant::now();
            let _ = sock.send_to(msg.as_bytes(), ("255.255.255.255", BEACON_PORT));
        }
        if let Ok((n, from)) = sock.recv_from(&mut buf) {
            if is_local(from.ip()) && buf[..n].starts_with(format!("{MAGIC}? ").as_bytes()) {
                let _ = sock.send_to(msg.as_bytes(), from);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_then_signs_in() {
        let mut s = Store { code: "123456".into(), devices: vec![] };
        let (bn, dn, id) = ("00112233445566778899aabbccddeeff", "ffeeddccbbaa99887766554433221100", "phone-1234abcd");
        // Wrong code.
        let bad = mac("654321", &["starscreen pair", bn, dn, id]);
        assert!(matches!(check(&mut s, bn, &format!("PAIR {id} {dn} {bad} Pixel 8")), Verdict::Refused(_)));
        // Right code: a key.
        let good = mac("123456", &["starscreen pair", bn, dn, id]);
        let key = match check(&mut s, bn, &format!("PAIR {id} {dn} {good} Pixel 8\n")) {
            Verdict::Paired { key, name, .. } => {
                assert_eq!(name, "Pixel 8");
                key
            }
            _ => panic!("not paired"),
        };
        assert_eq!(s.devices.len(), 1);
        // Signing in with the key, then with a wrong one.
        let auth = mac(&key, &["starscreen auth", bn, dn, id]);
        assert!(matches!(check(&mut s, bn, &format!("AUTH {id} {dn} {auth} Pixel 8")), Verdict::Known { .. }));
        let wrong = mac("nope", &["starscreen auth", bn, dn, id]);
        assert!(matches!(check(&mut s, bn, &format!("AUTH {id} {dn} {wrong} Pixel 8")), Verdict::Refused(_)));
        // The same value is pinned in the Android app's handshake test (WifiHandshake.java).
        assert_eq!(good, "53a1bfdb8b34b74f91dac539deb48d92c1ed4cb5b3281182233cbc3431d9060a");
    }

    #[test]
    fn local_addresses_only() {
        for ok in ["192.168.1.5", "10.0.0.2", "172.16.4.4", "127.0.0.1", "169.254.1.1", "100.101.1.1", "fe80::1", "fd00::5", "::ffff:192.168.0.9"] {
            assert!(is_local(ok.parse().unwrap()), "{ok}");
        }
        for no in ["8.8.8.8", "172.32.0.1", "2001:db8::1", "100.200.0.1"] {
            assert!(!is_local(no.parse().unwrap()), "{no}");
        }
    }

    #[test]
    fn rate_limits() {
        let mut l = Limits::default();
        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        for _ in 0..5 {
            assert!(!l.blocked(ip));
            l.failed(ip);
        }
        assert!(l.blocked(ip));
        assert!(!l.blocked("192.168.1.10".parse().unwrap()));
    }
}
