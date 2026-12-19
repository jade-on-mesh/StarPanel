//! Starglance: shows your Starglance fleet's wingmates on the panels.
//!
//! Starglance (github.com/bradqui/starglance) is a separate app, with its own hub that your org
//! runs, which shares what each member chooses with their fleet. Its agent on this PC already
//! receives that fleet view; with `--starglance` the bridge reads it from the agent, on this PC
//! only (`127.0.0.1`), the way Starglance documents for "a tool of your own":
//!
//! 1. The agent proves it holds this PC's Starglance key (`%LOCALAPPDATA%\Starglance\local-secret`,
//!    readable by your Windows account only) by answering a random challenge on `/api/mode`.
//! 2. The bridge then opens `/ws/fleet` with a one-time proof made from the key. The key itself is
//!    never sent.
//!
//! The bridge sends nothing to Starglance or its hub. It only listens, and it never sends your own
//! telemetry anywhere. What your wingmates share is up to them, in their Starglance.

use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use ring::hmac;
use serde_json::Value as J;

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::{truncate_utf8, Value};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mate {
    pub name: String,
    /// Seconds since Starglance last heard from them (0 while live).
    pub age_s: u64,
    pub ship: String,
    pub place: String,
    pub hull: Option<f32>,
    pub shield: Option<f32>,
    pub status: String,
    pub alarm: String,
    /// The planet or moon they're at (or heading to), for the map.
    pub body: String,
}

#[derive(Clone, Debug, Default)]
pub struct View {
    /// 0 off, 1 connecting, 2 online, 3 problem.
    pub state: u8,
    /// The wing's name (or the fleet's), or what's wrong.
    pub title: String,
    pub mates: Vec<Mate>,
}

pub fn key_file() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("STARGLANCE_HOME") {
        return Some(PathBuf::from(h).join("local-secret"));
    }
    // On Linux, Starglance runs in Wine: its %LOCALAPPDATA% is inside the prefix.
    let all: Vec<PathBuf> = crate::paths::windows_local_app_data().into_iter().map(|l| l.join("Starglance").join("local-secret")).collect();
    all.iter().find(|f| f.is_file()).cloned().or_else(|| all.first().cloned())
}

fn read_key() -> Result<String> {
    let f = key_file().ok_or_else(|| anyhow!("Starglance isn't set up on this computer (set STARGLANCE_HOME to its folder)"))?;
    let k = std::fs::read_to_string(&f).map_err(|_| anyhow!("Starglance isn't set up on this computer"))?;
    let k = k.trim().to_owned();
    if k.len() < 32 || k.len() > 128 || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        bail!("Starglance's key file isn't readable");
    }
    Ok(k)
}

fn mac(key: &str, parts: &[&str]) -> String {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
    hmac::sign(&k, parts.join("\n").as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// What a genuine Starglance answers our challenge with.
pub fn server_proof(key: &str, port: u16, challenge: &str) -> String {
    mac(key, &["starglance local server", &port.to_string(), challenge])
}

/// The proof header for one request: `v1.<time>.<nonce>.<hmac>`.
pub fn request_proof(key: &str, port: u16, method: &str, path: &str, body: &[u8], ts: u64, nonce: &str) -> String {
    let body_hash: String = ring::digest::digest(&ring::digest::SHA256, body).as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let m = mac(key, &["starglance local request", &port.to_string(), &method.to_uppercase(), path, &ts.to_string(), nonce, &body_hash]);
    format!("v1.{ts}.{nonce}.{m}")
}

fn token(n: usize) -> String {
    use ring::rand::SecureRandom;
    let mut b = vec![0u8; n];
    ring::rand::SystemRandom::new().fill(&mut b).expect("random");
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    b.iter().map(|x| A[(*x as usize) % 64] as char).collect()
}

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Merges a Starglance patch: objects merge key by key, anything else replaces.
pub fn apply_patch(target: &mut J, patch: &J) {
    match (target.as_object_mut(), patch.as_object()) {
        (Some(t), Some(p)) => {
            for (k, v) in p {
                match t.get_mut(k) {
                    Some(old) if old.is_object() && v.is_object() => apply_patch(old, v),
                    _ => {
                        t.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        _ => *target = patch.clone(),
    }
}

fn frac(v: &J) -> Option<f32> {
    let x = v.as_f64()? as f32;
    Some(if x > 1.5 { x / 100.0 } else { x }.clamp(0.0, 1.0))
}

fn s<'a>(v: &'a J, k: &str) -> Option<&'a str> {
    v.get(k)?.as_str().filter(|s| !s.is_empty())
}

/// One roster row as the panel shows it.
pub fn mate_from(m: &J, now_ms: u64) -> Mate {
    let name = s(m, "handle").or_else(|| s(m, "name")).unwrap_or("?").to_owned();
    let presence = s(m, "presence").unwrap_or("offline");
    let age_s = match presence {
        "live" => 0,
        _ => m.get("last_seen").and_then(J::as_u64).map_or(999, |t| now_ms.saturating_sub(t) / 1000),
    };
    let ship = &m["ship"];
    let loc = &m["location"];
    let route = &loc["route"];
    let en_route = s(route, "state") == Some("en_route");
    let place = if en_route {
        format!(">{}", s(route, "destination").unwrap_or("?"))
    } else {
        s(loc, "landing").or_else(|| s(loc, "body")).or_else(|| s(loc, "system")).unwrap_or("").to_owned()
    };
    let health = m["vitals"]["health"].as_f64();
    let status = if presence == "offline" {
        "OFF"
    } else if presence == "stale" {
        "STALE"
    } else if health.is_some_and(|h| h <= 0.0) {
        "DOWN"
    } else if ship.is_null() {
        match s(m, "locomotion") {
            Some("foot") | Some("on_foot") | Some("walking") => "ON FOOT",
            _ => "",
        }
    } else if ship["quantum"].as_bool() == Some(true) || en_route {
        "QT"
    } else if ship["landed"].as_bool() == Some(true) {
        "LANDED"
    } else if ship["stealth"].as_bool() == Some(true) {
        "STEALTH"
    } else {
        s(ship, "master_mode").unwrap_or("")
    };
    Mate {
        name,
        age_s,
        ship: s(ship, "model").unwrap_or("").to_owned(),
        place,
        hull: frac(&ship["hull"]),
        shield: frac(&ship["shields"]["level"]),
        status: status.to_owned(),
        alarm: s(ship, "alarm").unwrap_or("").to_owned(),
        body: if en_route { s(route, "destination") } else { s(loc, "body").or_else(|| s(loc, "system")) }.unwrap_or("").to_owned(),
    }
}

/// Starglance's fleet view, kept up to date from its messages.
#[derive(Default)]
pub struct Fleet {
    pub me: Option<String>,
    pub org: String,
    pub roster: J,
    pub wings: Vec<J>,
}

impl Fleet {
    pub fn absorb(&mut self, msg: &J) -> Option<String> {
        match s(msg, "type")? {
            "hello" => {
                self.me = msg["me"]["id"].as_str().map(str::to_owned);
                self.org = s(msg, "org").unwrap_or("").to_owned();
            }
            "roster" => self.roster = msg["members"].clone(),
            "roster_delta" => apply_patch(&mut self.roster, &msg["patch"]),
            "wings" => self.wings = msg["wings"].as_array().cloned().unwrap_or_default(),
            "unlinked" => return Some("This PC isn't in a Starglance fleet".into()),
            "error" => return Some(s(msg, "message").unwrap_or("Starglance can't reach the fleet hub").to_owned()),
            _ => {}
        }
        None
    }

    /// Whom to show: the people in your wing, or (with `fleet`, or when you're in no wing)
    /// everyone online, live first. At most six.
    pub fn view(&self, fleet: bool, now_ms: u64) -> View {
        let members: Vec<(&String, &J)> = self.roster.as_object().map(|o| o.iter().collect()).unwrap_or_default();
        let my_wing = self.me.as_ref().and_then(|me| members.iter().find(|(k, m)| *k == me || m["id"].as_str() == Some(me))).and_then(|(_, m)| m["wing"].as_i64());
        let wing_name = my_wing.and_then(|w| self.wings.iter().find(|x| x["id"].as_i64() == Some(w))).and_then(|w| s(w, "name").map(str::to_owned));
        let only_wing = !fleet && my_wing.is_some();
        let mut rows: Vec<(u8, Mate)> = members
            .iter()
            .filter(|(k, m)| self.me.as_deref() != Some(k.as_str()) && self.me.as_deref() != m["id"].as_str())
            .filter(|(_, m)| !only_wing || m["wing"].as_i64() == my_wing)
            .filter(|(_, m)| only_wing || s(m, "presence").is_some_and(|p| p != "offline"))
            .map(|(_, m)| {
                let rank = match s(m, "presence") {
                    Some("live") => 0,
                    Some("idle") => 1,
                    Some("stale") => 2,
                    _ => 3,
                };
                (rank, mate_from(m, now_ms))
            })
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase())));
        let title = if only_wing {
            wing_name.unwrap_or_else(|| "Wing".into())
        } else if self.org.is_empty() {
            "Fleet".into()
        } else {
            self.org.clone()
        };
        View { state: 2, title, mates: rows.into_iter().take(6).map(|r| r.1).collect() }
    }
}

pub struct Starglance {
    pub view: Arc<Mutex<View>>,
}

impl Starglance {
    pub fn start(port: u16, hub: Option<String>, fleet: bool) -> Self {
        let view = Arc::new(Mutex::new(View { state: 1, title: "Starglance".into(), mates: Vec::new() }));
        let v = Arc::clone(&view);
        std::thread::spawn(move || loop {
            if let Err(e) = run(port, hub.as_deref(), fleet, &v) {
                tracing::info!("starglance: {e:#}");
                let mut w = v.lock().expect("starglance");
                w.state = 3;
                w.title = truncate_utf8(&format!("{e}"), 60).to_owned();
                w.mates.clear();
            }
            std::thread::sleep(Duration::from_secs(10));
        });
        Self { view }
    }

    pub fn publish(&self, snap: &mut Snapshot) {
        publish_view(&self.view.lock().expect("starglance"), snap);
    }
}

pub fn publish_view(v: &View, snap: &mut Snapshot) {
    snap.put(id::WING_SRC, Value::U8(2));
    snap.put(id::WING_STATE, Value::U8(v.state));
    snap.put(id::WING_NAME, Value::Str(truncate_utf8(&v.title, 60).to_owned()));
    snap.put(id::WING_N, Value::I32(v.mates.iter().filter(|m| m.status != "OFF").count() as i32));
    let a = [id::WING0, id::WING1, id::WING2, id::WING3, id::WING4, id::WING5];
    let b = [id::WINGB0, id::WINGB1, id::WINGB2, id::WINGB3, id::WINGB4, id::WINGB5];
    let clean = |x: &str, n: usize| truncate_utf8(&x.replace('|', "/"), n).to_owned();
    let pct = |x: Option<f32>| x.map_or(String::new(), |f| format!("{f:.2}"));
    for i in 0..6 {
        match v.mates.get(i) {
            Some(m) => {
                snap.put(a[i], Value::Str(format!("{}|{}", clean(&m.name, 40), m.age_s.min(999))));
                // 63 bytes at most: ship and place share what's left after the numbers.
                let tail = format!("|{}|{}|{}|{}|{}", pct(m.hull), pct(m.shield), m.status, m.alarm, clean(&m.body, 16));
                let room = 63usize.saturating_sub(tail.len() + 1);
                let ship = clean(&m.ship, room / 2);
                let place = clean(&m.place, room - ship.len());
                snap.put(b[i], Value::Str(format!("{ship}|{place}{tail}")));
            }
            None => {
                snap.put(a[i], Value::Absent);
                snap.put(b[i], Value::Absent);
            }
        }
    }
}

fn run(port: u16, hub: Option<&str>, fleet: bool, out: &Arc<Mutex<View>>) -> Result<()> {
    let key = read_key()?;
    // 1. Is it really this account's Starglance?
    let challenge = token(24);
    let mode: J = ureq::get(&format!("http://127.0.0.1:{port}/api/mode?challenge={challenge}"))
        .timeout(Duration::from_secs(3))
        .call()
        .map_err(|_| anyhow!("Starglance isn't running"))?
        .into_json()
        .context("Starglance's answer")?;
    let said = mode["proof"].as_str().unwrap_or("");
    let want = server_proof(&key, port, &challenge);
    let same = said.len() == want.len() && said.bytes().zip(want.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0;
    if !same {
        bail!("what's on port {port} isn't your Starglance");
    }
    // 2. The fleet stream, with a proof for this one request.
    let path = match hub {
        Some(h) => format!("/ws/fleet?hub={}", urlencode(h)),
        None => "/ws/fleet".to_owned(),
    };
    let proof = request_proof(&key, port, "GET", &path, b"", now_s(), &token(22));
    let mut req = tungstenite::client::IntoClientRequest::into_client_request(format!("ws://127.0.0.1:{port}{path}"))?;
    req.headers_mut().insert("X-Starglance-Proof", proof.parse()?);
    let stream = TcpStream::connect(("127.0.0.1", port)).context("connecting to Starglance")?;
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    let (mut ws, _) = tungstenite::client(req, stream).map_err(|e| anyhow!("Starglance refused the fleet view: {e}"))?;
    tracing::info!("starglance: reading the fleet view");
    let mut f = Fleet::default();
    loop {
        let msg = ws.read().map_err(|e| anyhow!("Starglance closed the fleet view: {e}"))?;
        let text = match msg {
            tungstenite::Message::Text(t) => t,
            tungstenite::Message::Close(_) => bail!("Starglance closed the fleet view"),
            _ => continue,
        };
        let Ok(j) = serde_json::from_str::<J>(&text) else { continue };
        if let Some(problem) = f.absorb(&j) {
            let mut w = out.lock().expect("starglance");
            *w = View { state: 3, title: problem, mates: Vec::new() };
            continue;
        }
        let now_ms = now_s() * 1000;
        *out.lock().expect("starglance") = f.view(fleet, now_ms);
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A made-up Starglance wing for the demo and the simulator.
pub fn demo_view(t: f32) -> View {
    let hit = t > 70.0 && t < 80.0;
    View {
        state: 2,
        title: "Red Wing".into(),
        mates: vec![
            Mate { name: "Vexa".into(), age_s: 0, ship: "F7C-M Super Hornet".into(), place: "Hurston".into(), hull: Some(if hit { 0.62 } else { 0.94 }), shield: Some(if hit { 0.18 } else { 0.9 }), status: "SCM".into(), alarm: if hit { "major".into() } else { String::new() }, body: "Hurston".into() },
            Mate { name: "Ronin_77".into(), age_s: 0, ship: "Gladius".into(), place: if t < 40.0 { ">Everus Harbor".into() } else { "Everus Harbor".into() }, hull: Some(1.0), shield: Some(1.0), status: if t < 40.0 { "QT".into() } else { "NAV".into() }, alarm: String::new(), body: "Hurston".into() },
            Mate { name: "Mags".into(), age_s: 0, ship: "C2 Hercules".into(), place: "Lorville".into(), hull: Some(1.0), shield: Some(0.75), status: "LANDED".into(), alarm: String::new(), body: "Hurston".into() },
            Mate { name: "Kestrel".into(), age_s: 140, ship: String::new(), place: "Port Tressler".into(), hull: None, shield: None, status: "STALE".into(), alarm: String::new(), body: "Crusader".into() },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn proofs_match_starglance() {
        // Reference values computed with Starglance's own localcall.py.
        let key = "k".repeat(43);
        assert_eq!(server_proof(&key, 8740, "abcdefghijklmnop"), "60941039c48dbf5120950d5aefc4fb82631d01b1543f33f460b56e187cf84c0e");
        let p = request_proof(&key, 8740, "get", "/ws/fleet", b"", 1_700_000_000, "nonce_nonce_nonce_xx");
        let parts: Vec<&str> = p.split('.').collect();
        assert_eq!(parts[0], "v1");
        assert_eq!(parts[1], "1700000000");
        assert_eq!(parts[2], "nonce_nonce_nonce_xx");
        assert_eq!(parts[3], "1cfae6c82604ef5f9a37402b11203b860edf462527ad63525a1806a887dc94ac");
    }

    #[test]
    fn patches_merge() {
        let mut t = json!({"a": {"x": 1, "y": 2}, "b": 1});
        apply_patch(&mut t, &json!({"a": {"y": 3}, "c": null}));
        assert_eq!(t, json!({"a": {"x": 1, "y": 3}, "b": 1, "c": null}));
    }

    #[test]
    fn wing_view_from_roster() {
        let mut f = Fleet::default();
        f.absorb(&json!({"type": "hello", "me": {"id": "u1", "name": "Jade"}, "org": "CascadiaMesh"}));
        f.absorb(&json!({"type": "wings", "wings": [{"id": 7, "name": "Red Wing", "tag": "RED"}]}));
        f.absorb(&json!({"type": "roster", "members": {
            "u1": {"id": "u1", "name": "Jade", "wing": 7, "presence": "live"},
            "u2": {"id": "u2", "name": "vexa", "handle": "Vexa", "wing": 7, "presence": "live",
                   "ship": {"model": "Gladius", "hull": 0.9, "shields": {"level": 0.5}, "master_mode": "SCM", "alarm": "major"},
                   "location": {"system": "Stanton", "body": "Hurston", "route": null}},
            "u3": {"id": "u3", "name": "Mags", "wing": 7, "presence": "stale", "last_seen": 1_000_000, "ship": null,
                   "location": {"system": "Stanton", "route": {"destination": "ArcCorp", "state": "en_route"}}},
            "u4": {"id": "u4", "name": "Other", "wing": 2, "presence": "live"}
        }}));
        let v = f.view(false, 1_030_000);
        assert_eq!(v.title, "Red Wing");
        assert_eq!(v.mates.len(), 2);
        assert_eq!(v.mates[0].name, "Vexa");
        assert_eq!(v.mates[0].place, "Hurston");
        assert_eq!(v.mates[0].status, "SCM");
        assert_eq!(v.mates[0].shield, Some(0.5));
        assert_eq!(v.mates[1].status, "STALE");
        assert_eq!(v.mates[1].age_s, 30);
        assert_eq!(v.mates[1].place, ">ArcCorp");
        f.absorb(&json!({"type": "roster_delta", "patch": {"u2": {"ship": {"hull": 0.4}}}}));
        assert_eq!(f.view(false, 1_030_000).mates[0].hull, Some(0.4));
        assert_eq!(f.view(true, 1_030_000).mates.len(), 3);
        let mut snap = Snapshot::empty();
        publish_view(&v, &mut snap);
        match snap.get(id::WINGB0) {
            Value::Str(s) => {
                assert_eq!(s, "Gladius|Hurston|0.90|0.50|SCM|major|Hurston");
                assert!(s.len() <= 63);
            }
            other => panic!("{other:?}"),
        }
    }
}
