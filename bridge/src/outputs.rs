//! Outputs for other tools on your own network: MQTT (Home Assistant, Node-RED, SimHub's MQTT
//! plugin...) and JSON over UDP (SimHub dashboards and anything else that reads a UDP feed).
//!
//! Every field the panels get goes out by its name from protocol/fields.def: on MQTT as
//! `<prefix>/<name>` (retained, sent when it changes), over UDP as one JSON object ten times a
//! second. Both only go to addresses on this PC or the local network: game telemetry stays on your
//! own devices, as the Star Citizen Developer Terms ask.

use std::collections::HashMap;
use std::io::Write;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Map, Value as J};

use crate::fields_gen::FIELDS;
use crate::snapshot::Snapshot;
use crate::wire::Value;

fn resolve_local(addr: &str, default_port: u16) -> Result<SocketAddr> {
    let with_port = if addr.contains(':') { addr.to_owned() } else { format!("{addr}:{default_port}") };
    let a = with_port.to_socket_addrs()?.next().ok_or_else(|| anyhow!("can't find {addr}"))?;
    if !crate::wifi::is_local(a.ip()) {
        bail!("{addr} isn't on this PC or your local network: game telemetry stays on your own devices");
    }
    Ok(a)
}

fn to_json(v: &Value) -> Option<J> {
    Some(match v {
        Value::Absent => return None,
        Value::Bool(b) => json!(b),
        Value::U8(x) => json!(x),
        Value::I32(x) => json!(x),
        Value::I64(x) => json!(x),
        Value::F32(x) if x.is_finite() => json!((*x as f64 * 1000.0).round() / 1000.0),
        Value::F32(_) => return None,
        Value::Str(s) => json!(s),
        Value::F32x4(a) => json!(a.iter().map(|x| (*x as f64 * 1000.0).round() / 1000.0).collect::<Vec<_>>()),
    })
}

/// The whole state as one JSON object, by field name.
pub fn state_json(snap: &Snapshot) -> J {
    let mut m = Map::new();
    for (id, name, _) in FIELDS {
        if let Some(v) = to_json(snap.get(*id)) {
            m.insert((*name).to_owned(), v);
        }
    }
    J::Object(m)
}

// ---- MQTT 3.1.1, the little of it we need: connect, publish at QoS 0, keep alive ----------------

fn varint(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let mut b = (n % 128) as u8;
        n /= 128;
        if n > 0 {
            b |= 0x80;
        }
        out.push(b);
        if n == 0 {
            break;
        }
    }
}

fn mqtt_str(s: &str, out: &mut Vec<u8>) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

pub fn mqtt_connect_packet(client_id: &str, user: Option<&str>, pass: Option<&str>) -> Vec<u8> {
    let mut body = Vec::new();
    mqtt_str("MQTT", &mut body);
    body.push(4); // 3.1.1
    let mut flags = 0x02u8; // clean session
    if user.is_some() {
        flags |= 0x80;
    }
    if pass.is_some() {
        flags |= 0x40;
    }
    body.push(flags);
    body.extend_from_slice(&60u16.to_be_bytes());
    mqtt_str(client_id, &mut body);
    if let Some(u) = user {
        mqtt_str(u, &mut body);
    }
    if let Some(p) = pass {
        mqtt_str(p, &mut body);
    }
    let mut p = vec![0x10];
    varint(body.len(), &mut p);
    p.extend(body);
    p
}

pub fn mqtt_publish_packet(topic: &str, payload: &[u8], retain: bool) -> Vec<u8> {
    let mut body = Vec::new();
    mqtt_str(topic, &mut body);
    body.extend_from_slice(payload);
    let mut p = vec![0x30 | if retain { 1 } else { 0 }];
    varint(body.len(), &mut p);
    p.extend(body);
    p
}

pub struct Mqtt {
    addr: SocketAddr,
    prefix: String,
    user: Option<String>,
    pass: Option<String>,
    sock: Option<TcpStream>,
    sent: HashMap<u16, String>,
    next_try: Option<Instant>,
    last_ping: Instant,
    last_all: Instant,
}

impl Mqtt {
    pub fn new(addr: &str, prefix: &str, user: Option<String>, pass: Option<String>) -> Result<Mqtt> {
        Ok(Mqtt {
            addr: resolve_local(addr, 1883)?,
            prefix: prefix.trim_end_matches('/').to_owned(),
            user,
            pass,
            sock: None,
            sent: HashMap::new(),
            next_try: None,
            last_ping: Instant::now(),
            last_all: Instant::now(),
        })
    }

    fn connect(&mut self) -> std::io::Result<()> {
        let mut s = TcpStream::connect_timeout(&self.addr, Duration::from_millis(800))?;
        s.set_nodelay(true)?;
        s.set_write_timeout(Some(Duration::from_millis(500)))?;
        s.write_all(&mqtt_connect_packet("starscreen", self.user.as_deref(), self.pass.as_deref()))?;
        // The broker's CONNACK is read and ignored: a refusal closes the connection.
        self.sock = Some(s);
        self.sent.clear();
        tracing::info!("MQTT: connected to {}", self.addr);
        Ok(())
    }

    /// Publishes what changed (everything every 30 s). Call often; it limits itself to 5 a second.
    pub fn feed(&mut self, snap: &Snapshot, now: Instant) {
        if self.sock.is_none() {
            if self.next_try.is_some_and(|t| now < t) {
                return;
            }
            self.next_try = Some(now + Duration::from_secs(10));
            if let Err(e) = self.connect() {
                tracing::debug!("MQTT: can't reach {}: {e}", self.addr);
                return;
            }
        }
        let all = now.duration_since(self.last_all) >= Duration::from_secs(30);
        if all {
            self.last_all = now;
            self.sent.clear();
        }
        let mut out = Vec::new();
        for (id, name, _) in FIELDS {
            let text = match to_json(snap.get(*id)) {
                Some(J::String(s)) => s,
                Some(v) => v.to_string(),
                None => String::new(),
            };
            if self.sent.get(id) != Some(&text) {
                out.extend(mqtt_publish_packet(&format!("{}/{}", self.prefix, name), text.as_bytes(), true));
                self.sent.insert(*id, text);
            }
        }
        if now.duration_since(self.last_ping) >= Duration::from_secs(30) {
            self.last_ping = now;
            out.extend([0xC0, 0x00]); // PINGREQ
        }
        if !out.is_empty() {
            if let Some(s) = self.sock.as_mut() {
                if s.write_all(&out).is_err() {
                    tracing::info!("MQTT: connection to {} lost", self.addr);
                    self.sock = None;
                }
            }
        }
    }
}

pub struct UdpJson {
    sock: UdpSocket,
    to: SocketAddr,
    last: Option<Instant>,
}

impl UdpJson {
    pub fn new(addr: &str) -> Result<UdpJson> {
        let to = resolve_local(addr, 20777)?;
        Ok(UdpJson { sock: UdpSocket::bind(("0.0.0.0", 0))?, to, last: None })
    }

    /// Ten times a second.
    pub fn feed(&mut self, snap: &Snapshot, now: Instant) {
        if self.last.is_some_and(|t| now.duration_since(t) < Duration::from_millis(100)) {
            return;
        }
        self.last = Some(now);
        let j = state_json(snap).to_string();
        let _ = self.sock.send_to(j.as_bytes(), self.to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fields_gen::id;

    #[test]
    fn packets_and_json() {
        // CONNECT for "starscreen", clean session, keep alive 60.
        let c = mqtt_connect_packet("starscreen", None, None);
        assert_eq!(&c[..2], &[0x10, 22]);
        let p = mqtt_publish_packet("starscreen/speed", b"124.5", true);
        assert_eq!(p[0], 0x31);
        assert_eq!(p[1] as usize, 2 + 16 + 5);
        let mut s = Snapshot::empty();
        s.put(id::SPEED, Value::F32(124.5));
        s.put(id::VEH_NAME, Value::Str("Cutlass Black".into()));
        let j = state_json(&s);
        assert_eq!(j["speed"], json!(124.5));
        assert_eq!(j["veh_name"], json!("Cutlass Black"));
        assert!(resolve_local("8.8.8.8", 1883).is_err());
        assert!(resolve_local("127.0.0.1", 1883).is_ok());
    }
}
