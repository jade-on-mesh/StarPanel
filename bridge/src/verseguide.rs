//! VerseGuide (development builds only): reads VerseGuide Desktop's Local API on this PC and shows
//! its location card, directions, heading guide and sunrise/sunset on the panels.
//!
//! The Local API client is built only with `cargo build --features verseguide-dev`, never in
//! releases. `publish` (VerseGuide values → panel fields) is shared with `versemfd_link`. VerseGuide Desktop
//! serves its Local API to VerseGuide's own MFD app only; a VerseGuide Desktop *developer build*
//! (`cargo build --release --features dev-clients`, see its docs/local-api.md) lets unchecked
//! programs pair after you press Allow. That's what this is for: developing and testing until
//! VerseGuide agrees to trust StarScreen's releases. VerseGuide's data stays under its terms.
//!
//! Protocol (VerseGuide Local API, api 1): JSON text frames over ws://127.0.0.1:2950. Hello with a
//! stable client id (and the token from an earlier pairing), wait for the person to press Allow in
//! VerseGuide Desktop, then subscribe to route.*, guide.*, spot.*, sun.*. Read scope only: the
//! bridge never sends VerseGuide commands.

use std::collections::HashMap;
#[cfg(feature = "verseguide-dev")]
use std::net::TcpStream;
#[cfg(feature = "verseguide-dev")]
use std::path::PathBuf;
#[cfg(feature = "verseguide-dev")]
use std::sync::{Arc, Mutex};
#[cfg(feature = "verseguide-dev")]
use std::time::{Duration, Instant};

#[cfg(feature = "verseguide-dev")]
use anyhow::{anyhow, bail, Context, Result};
#[cfg(feature = "verseguide-dev")]
use serde_json::json;
use serde_json::Value as J;

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::{truncate_utf8, Value};

#[derive(Default, Clone)]
pub struct Vg {
    /// 0 off, 1 connecting, 2 waiting for Allow, 3 online, 4 refused.
    pub state: u8,
    pub msg: String,
    pub values: HashMap<String, J>,
}

#[cfg(feature = "verseguide-dev")]
fn data_dir() -> PathBuf {
    crate::paths::data_dir()
}

#[cfg(feature = "verseguide-dev")]
fn read_or_make(name: &str, make: impl FnOnce() -> String) -> String {
    let f = data_dir().join(name);
    if let Ok(s) = std::fs::read_to_string(&f) {
        let s = s.trim().to_owned();
        if !s.is_empty() {
            return s;
        }
    }
    let v = make();
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(&f, &v);
    v
}

#[cfg(feature = "verseguide-dev")]
fn uuid4() -> String {
    use ring::rand::SecureRandom;
    let mut b = [0u8; 16];
    ring::rand::SystemRandom::new().fill(&mut b).expect("random");
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

#[cfg(feature = "verseguide-dev")]
pub struct VerseGuide {
    pub vg: Arc<Mutex<Vg>>,
}

#[cfg(feature = "verseguide-dev")]
impl VerseGuide {
    pub fn start(port: u16) -> Self {
        let vg = Arc::new(Mutex::new(Vg { state: 1, ..Default::default() }));
        let v = Arc::clone(&vg);
        std::thread::spawn(move || loop {
            if let Err(e) = run(port, &v) {
                tracing::info!("verseguide: {e:#}");
                let mut w = v.lock().expect("vg");
                if w.state != 4 {
                    w.state = 1;
                }
                w.msg = truncate_utf8(&format!("{e}"), 62).to_owned();
                w.values.clear();
            }
            std::thread::sleep(Duration::from_secs(10));
        });
        Self { vg }
    }

    pub fn publish(&self, snap: &mut Snapshot) {
        publish(&self.vg.lock().expect("vg"), snap);
    }
}

#[cfg(feature = "verseguide-dev")]
fn run(port: u16, out: &Arc<Mutex<Vg>>) -> Result<()> {
    let client_id = read_or_make("verseguide-client-id", uuid4);
    let token_file = data_dir().join("verseguide-token");
    let token = std::fs::read_to_string(&token_file).ok().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());

    let stream = TcpStream::connect(("127.0.0.1", port)).map_err(|_| anyhow!("VerseGuide Desktop's Local API isn't on (port {port})"))?;
    let (mut ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), stream.try_clone()?).map_err(|e| anyhow!("VerseGuide refused the connection: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_millis(500)))?;
    let mut hello = json!({
        "op": "hello", "api": 1,
        "client": {"id": client_id, "name": "StarScreen (development build)", "version": env!("CARGO_PKG_VERSION")},
        "scopes": ["read"],
    });
    if let Some(t) = &token {
        hello["token"] = J::String(t.clone());
    }
    ws.send(tungstenite::Message::Text(hello.to_string()))?;
    let mut last_ping = Instant::now();
    loop {
        if last_ping.elapsed() > Duration::from_secs(5) {
            last_ping = Instant::now();
            ws.send(tungstenite::Message::Text(json!({"op": "ping"}).to_string()))?;
        }
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => bail!("VerseGuide closed the connection: {e}"),
        };
        let text = match msg {
            tungstenite::Message::Text(t) => t,
            tungstenite::Message::Close(_) => bail!("VerseGuide closed the connection"),
            _ => continue,
        };
        let Ok(j) = serde_json::from_str::<J>(&text) else { continue };
        match j["op"].as_str().unwrap_or("") {
            "pairing" => {
                let mut w = out.lock().expect("vg");
                w.state = 2;
                w.msg = "Press Allow in VerseGuide Desktop".into();
            }
            "paired" => {
                if let Some(t) = j["token"].as_str() {
                    let _ = std::fs::create_dir_all(data_dir());
                    std::fs::write(&token_file, t).context("saving VerseGuide's token")?;
                }
            }
            "denied" => {
                let mut w = out.lock().expect("vg");
                w.state = 4;
                w.msg = match j["reason"].as_str() {
                    Some("revoked") => "Revoked in VerseGuide Desktop".into(),
                    Some(r) => truncate_utf8(r, 60).to_owned(),
                    None => "Denied in VerseGuide Desktop".into(),
                };
                if j["reason"].as_str() == Some("revoked") {
                    let _ = std::fs::remove_file(&token_file);
                }
                bail!("{}", w.msg);
            }
            "error" => {
                let m = j["message"].as_str().or(j["error"].as_str()).unwrap_or("VerseGuide refused StarScreen").to_owned();
                let mut w = out.lock().expect("vg");
                w.state = 4;
                w.msg = if m.contains("only") { "Needs a VerseGuide Desktop developer build".into() } else { truncate_utf8(&m, 60).to_owned() };
                bail!("{m}");
            }
            "welcome" => {
                {
                    let mut w = out.lock().expect("vg");
                    w.state = 3;
                    w.msg.clear();
                }
                ws.send(tungstenite::Message::Text(json!({"op": "subscribe", "paths": ["route.*", "guide.*", "spot.*", "sun.*"], "max_hz": 10}).to_string()))?;
                tracing::info!("verseguide: connected");
            }
            "state" => {
                let mut w = out.lock().expect("vg");
                if j["snapshot"].as_bool() == Some(true) {
                    w.values.clear();
                }
                if let Some(ch) = j["changes"].as_object() {
                    for (k, v) in ch {
                        w.values.insert(k.clone(), v.clone());
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn publish(v: &Vg, snap: &mut Snapshot) {
    // Names as VerseGuide Desktop's Local API spells them ("spot.body_name"); values forwarded by
    // VerseMFD's VerseGuide module may use "_" or "/" between the parts instead.
    let g = |k: &str| {
        v.values
            .get(k)
            .or_else(|| v.values.get(&k.replace('.', "_")))
            .or_else(|| v.values.get(&k.replace('.', "/")))
            .filter(|x| !x.is_null())
    };
    let st = |k: &str| g(k).and_then(J::as_str).map(|s| Value::Str(truncate_utf8(s, 62).to_owned())).unwrap_or(Value::Absent);
    let f = |k: &str| g(k).and_then(J::as_f64).map(|x| Value::F32(x as f32)).unwrap_or(Value::Absent);
    let b = |k: &str| g(k).and_then(J::as_bool).map(Value::Bool).unwrap_or(Value::Absent);
    let secs = |k: &str| g(k).and_then(J::as_f64).map(|x| Value::I32(x.round() as i32)).unwrap_or(Value::Absent);
    snap.put(id::VG_STATE, Value::U8(v.state));
    snap.put(id::VG_MSG, Value::Str(v.msg.clone()));
    if v.state != 3 {
        return;
    }
    let spot = g("spot.active").and_then(J::as_bool) == Some(true);
    snap.put(id::VG_BODY, if spot { st("spot.body_name") } else { Value::Absent });
    snap.put(id::VG_LAT, if spot { f("spot.lat_deg") } else { Value::Absent });
    snap.put(id::VG_LON, if spot { f("spot.lon_deg") } else { Value::Absent });
    snap.put(id::VG_ALT, if spot { f("spot.alt_m") } else { Value::Absent });
    let src = match (spot, g("spot.source").and_then(J::as_str)) {
        (true, Some("fix")) => 1,
        (true, Some("estimate")) => 2,
        _ => 0,
    };
    snap.put(id::VG_SPOT_SRC, Value::U8(src));
    let route = g("route.active").and_then(J::as_bool) == Some(true);
    snap.put(id::VG_ROUTE_TO, if route { st("route.to.name") } else { Value::Absent });
    snap.put(id::VG_ROUTE_DIST, if route { st("route.distance_text") } else { Value::Absent });
    snap.put(id::VG_ROUTE_HDG, if route { f("route.heading_deg") } else { Value::Absent });
    // The destination's own position, when VerseGuide gives it (else the bridge works it out from
    // the distance and heading).
    snap.put(id::VG_DEST_LAT, if route { f("route.to.lat_deg") } else { Value::Absent });
    snap.put(id::VG_DEST_LON, if route { f("route.to.lon_deg") } else { Value::Absent });
    let gs = match g("guide.state").and_then(J::as_str) {
        Some("note") => 1,
        Some("steer") => 2,
        _ => 0,
    };
    snap.put(id::VG_GUIDE_STATE, Value::U8(gs));
    snap.put(id::VG_GUIDE_INSTR, if gs == 2 { st("guide.instruction") } else if gs == 1 { st("guide.note") } else { Value::Absent });
    snap.put(id::VG_GUIDE_TURN, if gs == 2 { f("guide.turn_deg") } else { Value::Absent });
    snap.put(id::VG_GUIDE_DIST, if gs == 2 { st("guide.distance_text") } else { Value::Absent });
    snap.put(id::VG_GUIDE_ETA, if gs == 2 { st("guide.eta_text") } else { Value::Absent });
    let warn = match g("guide.warning").and_then(J::as_str) {
        Some("too_low") => 1,
        Some("sink_rate") => 2,
        Some("pull_up") => 3,
        _ => 0,
    };
    snap.put(id::VG_GUIDE_WARN, Value::U8(warn));
    let sun = g("sun.known").and_then(J::as_bool) == Some(true);
    snap.put(id::VG_SUN_DAY, if sun { b("sun.is_day") } else { Value::Absent });
    snap.put(id::VG_SUN_LINE, if sun { st("sun.line") } else { Value::Absent });
    snap.put(id::VG_SUN_RISE_S, if sun { secs("sun.rise_in_s") } else { Value::Absent });
    snap.put(id::VG_SUN_SET_S, if sun { secs("sun.set_in_s") } else { Value::Absent });
    snap.put(id::VG_ARRIVED, b("route.arrived"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn publishes_the_cards() {
        let mut v = Vg { state: 3, ..Default::default() };
        for (k, x) in [
            ("spot.active", json!(true)),
            ("spot.body_name", json!("Daymar")),
            ("spot.lat_deg", json!(12.5)),
            ("spot.source", json!("estimate")),
            ("route.active", json!(true)),
            ("route.to.name", json!("Shubin SAL-5")),
            ("route.distance_text", json!("42.1 km")),
            ("guide.state", json!("steer")),
            ("guide.instruction", json!("12° RIGHT")),
            ("guide.warning", json!("sink_rate")),
            ("sun.known", json!(true)),
            ("sun.is_day", json!(false)),
            ("sun.rise_in_s", json!(611.4)),
        ] {
            v.values.insert(k.into(), x);
        }
        let mut s = Snapshot::empty();
        publish(&v, &mut s);
        assert!(matches!(s.get(id::VG_BODY), Value::Str(b) if b == "Daymar"));
        assert!(matches!(s.get(id::VG_SPOT_SRC), Value::U8(2)));
        assert!(matches!(s.get(id::VG_GUIDE_INSTR), Value::Str(b) if b == "12° RIGHT"));
        assert!(matches!(s.get(id::VG_GUIDE_WARN), Value::U8(2)));
        assert!(matches!(s.get(id::VG_SUN_RISE_S), Value::I32(611)));
        assert!(matches!(s.get(id::VG_SUN_DAY), Value::Bool(false)));
    }
}
