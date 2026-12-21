//! VerseMFD link: receives VerseGuide's values from VerseMFD's "StarScreen touchscreens" module
//! (integrations/versemfd-module/starscreen) and shows them on the panels, as the MSN page's
//! VerseGuide card.
//!
//! VerseMFD's own VerseGuide module reads VerseGuide Desktop and publishes its values inside
//! VerseMFD; our module forwards those values here over a WebSocket on 127.0.0.1. The bridge only
//! listens on this PC, refuses browsers (any Origin header), acts on nothing it receives but
//! values, and sends back only a welcome.
//!
//! Messages (JSON text): {"t":"hello","app","version"} → {"t":"welcome","bridge"};
//! {"t":"vg","snapshot":bool,"values":{name:value}} with VerseGuide's value names.

use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Result};
use serde_json::{json, Value as J};

use crate::snapshot::Snapshot;
use crate::verseguide::{publish, Vg};

pub struct VerseMfdLink {
    pub vg: Arc<Mutex<Vg>>,
}

impl VerseMfdLink {
    pub fn start(port: u16, version: &'static str) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| anyhow!("can't listen for VerseMFD on 127.0.0.1:{port}: {e}"))?;
        let vg = Arc::new(Mutex::new(Vg { state: 1, msg: "Waiting for VerseMFD's StarScreen module".into(), ..Default::default() }));
        let v = Arc::clone(&vg);
        tracing::info!("listening for VerseMFD's StarScreen module on 127.0.0.1:{port}");
        std::thread::spawn(move || {
            // Each connection gets a number; only the newest may put the card back to waiting, so
            // an old connection ending doesn't hide a module that has already reconnected.
            let newest = Arc::new(std::sync::atomic::AtomicU64::new(0));
            for (n, stream) in listener.incoming().flatten().enumerate() {
                let n = n as u64 + 1;
                newest.store(n, std::sync::atomic::Ordering::SeqCst);
                let (v, newest) = (Arc::clone(&v), Arc::clone(&newest));
                std::thread::spawn(move || {
                    if let Err(e) = serve(stream, &v, version) {
                        tracing::info!("versemfd link: {e:#}");
                    }
                    if newest.load(std::sync::atomic::Ordering::SeqCst) == n {
                        let mut w = v.lock().expect("vg");
                        *w = Vg { state: 1, msg: "Waiting for VerseMFD's StarScreen module".into(), ..Default::default() };
                    }
                });
            }
        });
        Ok(Self { vg })
    }

    pub fn publish(&self, snap: &mut Snapshot) {
        publish(&self.vg.lock().expect("vg"), snap);
    }
}

/// Whether a connection carrying this Origin header may come in. VerseMFD's modules run in a web
/// view, which names its own origin; a web page in a browser names its site, and is refused: only
/// VerseMFD's own origins, app schemes (not http, https or "null") and this PC's own names pass.
pub fn origin_ok(origin: &str) -> bool {
    let o = origin.trim().to_ascii_lowercase();
    if o.is_empty() || o == "null" {
        return false;
    }
    let Some((scheme, rest)) = o.split_once("://") else { return false };
    if scheme != "http" && scheme != "https" {
        return true; // app://, tauri://, ms-appx-web:// ...: an app's own page, not a web site
    }
    let host = rest.split(['/', ':']).next().unwrap_or("");
    host == "verseguide.com"
        || host.ends_with(".verseguide.com")
        || host == "localhost"
        || host.ends_with(".localhost")
        || host == "127.0.0.1"
}

fn serve(stream: TcpStream, out: &Arc<Mutex<Vg>>, version: &str) -> Result<()> {
    if !stream.peer_addr()?.ip().is_loopback() {
        return Err(anyhow!("refused a connection from outside this PC"));
    }
    let check = |req: &tungstenite::handshake::server::Request, resp| {
        let origin = req.headers().get("origin").and_then(|v| v.to_str().ok());
        if let Some(o) = origin.filter(|o| !origin_ok(o)) {
            tracing::warn!("VerseMFD link: refused a connection from origin {o} (a web page, not VerseMFD)");
            let mut r = tungstenite::handshake::server::ErrorResponse::new(Some("browsers can't connect".into()));
            *r.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
            return Err(r);
        }
        if let Some(o) = origin {
            tracing::info!("VerseMFD link: connection from {o}");
        }
        Ok(resp)
    };
    let mut ws = tungstenite::accept_hdr(stream, check).map_err(|e| anyhow!("handshake: {e}"))?;
    // The module only writes when VerseGuide's values change: a quiet link is pinged, not dropped.
    // It ends when a ping goes unanswered for a minute or VerseMFD closes it.
    ws.get_ref().set_read_timeout(Some(Duration::from_secs(15)))?;
    let mut last_heard = std::time::Instant::now();
    loop {
        let msg = match ws.read() {
            Ok(m) => {
                last_heard = std::time::Instant::now();
                m
            }
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                if last_heard.elapsed() > Duration::from_secs(60) {
                    return Err(anyhow!("VerseMFD stopped answering"));
                }
                ws.send(tungstenite::Message::Ping(Vec::new().into())).map_err(|e| anyhow!("VerseMFD closed the link: {e}"))?;
                continue;
            }
            Err(e) => return Err(anyhow!("VerseMFD closed the link: {e}")),
        };
        let text = match msg {
            tungstenite::Message::Text(t) => t,
            tungstenite::Message::Close(_) => return Ok(()),
            _ => continue,
        };
        if text.len() > 256 * 1024 {
            continue;
        }
        let Ok(j) = serde_json::from_str::<J>(&text) else { continue };
        absorb(&j, out);
        if j["t"].as_str() == Some("hello") {
            tracing::info!("VerseMFD's StarScreen module connected ({})", j["version"].as_str().unwrap_or("?"));
            ws.send(tungstenite::Message::Text(json!({"t": "welcome", "bridge": version}).to_string()))?;
        }
    }
}

/// Applies one message from the module.
pub fn absorb(j: &J, out: &Arc<Mutex<Vg>>) {
    let mut w = out.lock().expect("vg");
    match j["t"].as_str() {
        Some("hello") => {
            w.state = 3;
            w.msg.clear();
        }
        Some("vg") => {
            w.state = 3;
            if j["snapshot"].as_bool() == Some(true) {
                w.values.clear();
            }
            if let Some(vals) = j["values"].as_object() {
                for (k, v) in vals.iter().take(512) {
                    if k.len() <= 96 {
                        w.values.insert(k.clone(), v.clone());
                    }
                }
            }
            // VerseMFD's VerseGuide module says whether it reaches VerseGuide Desktop (link.connected);
            // without it all its values are empty, and the panels say what to do instead.
            let linked = w.values.get("link.connected").and_then(|v| v.as_bool()) == Some(true);
            if w.values.is_empty() {
                w.state = 1;
                w.msg = "Add VerseMFD's VerseGuide module in VerseMFD".into();
            } else if !linked {
                // Every value empty. VerseMFD gives VerseGuide's values to a module that can use the
                // network only once VerseGuide has reviewed it (mfd.verseguide.com/#/modules/verseguide),
                // and empties them too while VerseGuide Desktop's Local API is off.
                w.state = 1;
                // Panels show up to 64 characters.
                w.msg = "No VerseGuide data until VerseGuide approves StarScreen's module".into();
            } else {
                w.msg.clear();
            }
            // For bridge.log (this PC only): the values that have something, each time that set
            // changes (not every update).
            let mut names: Vec<&String> = w.values.iter().filter(|(_, v)| !v.is_null()).map(|(k, _)| k).collect();
            names.sort();
            let key = format!("{}|{}", w.values.len(), names.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(","));
            static SEEN: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
            let mut seen = SEEN.lock().expect("seen");
            if *seen != key {
                *seen = key;
                let mut list: Vec<String> = w.values.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| format!("{k}={}", crate::wire::truncate_utf8(&v.to_string(), 60))).collect();
                list.sort();
                if list.is_empty() {
                    tracing::info!("VerseGuide values from VerseMFD: {} names, all empty ({})", w.values.len(), if linked { "linked" } else { "VerseMFD's VerseGuide module isn't connected to VerseGuide Desktop" });
                } else {
                    tracing::info!("VerseGuide values from VerseMFD ({} of {}): {}", list.len(), w.values.len(), list.join(" | "));
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verse_mfd_origins_pass_and_web_sites_do_not() {
        assert!(origin_ok("https://mfd.verseguide.com"));
        assert!(origin_ok("http://tauri.localhost"));
        assert!(origin_ok("tauri://localhost"));
        assert!(origin_ok("ms-appx-web://verseguide.versemfd"));
        assert!(!origin_ok("https://evil.example"));
        assert!(!origin_ok("https://verseguide.com.evil.example"));
        assert!(!origin_ok("null"));
    }
    use crate::fields_gen::id;
    use crate::wire::Value;

    #[test]
    fn forwarded_values_reach_the_panel_fields() {
        let vg = Arc::new(Mutex::new(Vg::default()));
        absorb(&json!({"t": "hello"}), &vg);
        absorb(&json!({"t": "vg", "snapshot": true, "values": {"link.connected": true, "spot_active": true, "spot_body_name": "Daymar", "guide/state": "steer", "guide/instruction": "ON COURSE"}}), &vg);
        let mut s = Snapshot::empty();
        publish(&vg.lock().unwrap(), &mut s);
        assert!(matches!(s.get(id::VG_STATE), Value::U8(3)));
        assert!(matches!(s.get(id::VG_BODY), Value::Str(b) if b == "Daymar"));
        assert!(matches!(s.get(id::VG_GUIDE_INSTR), Value::Str(b) if b == "ON COURSE"));
    }

    /// What a PC sent when VerseMFD's VerseGuide module couldn't reach VerseGuide Desktop: every
    /// value empty. Not online: the panels say to turn on the Local API.
    #[test]
    fn empty_values_mean_verseguide_desktop_is_not_reached() {
        let vg = Arc::new(Mutex::new(Vg::default()));
        absorb(&json!({"t": "hello"}), &vg);
        absorb(&json!({"t": "vg", "snapshot": true, "values": {"link.connected": null, "route.active": null, "spot.lat_deg": null}}), &vg);
        let mut s = Snapshot::empty();
        publish(&vg.lock().unwrap(), &mut s);
        assert!(matches!(s.get(id::VG_STATE), Value::U8(1)));
        assert!(vg.lock().unwrap().msg.contains("approves"));
        assert!(vg.lock().unwrap().msg.len() <= 64);
    }
}
