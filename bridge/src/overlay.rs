//! Stream overlays: small see-through pages for OBS (or any program with a browser source), fed
//! from the same readings as the panels. Each has an address on this PC only, with a key of its
//! own that stays the same from day to day, so a scene set up once keeps working.
//!
//! They show what the person picks: flight, what's playing on the radio, the session so far, the
//! contract, timers. Your place is left out unless it's asked for ("place=1"), since stream
//! snipers read overlays too.

use std::path::Path;
use std::sync::Mutex;

use serde_json::{json, Value as J};

use crate::fields_gen::id;
use crate::sessions::Session;
use crate::snapshot::Snapshot;
use crate::wire::Value;

pub const PAGE: &str = include_str!("../assets/overlay.html");
/// The overlays there are, in the order the app lists them.
pub const KINDS: [&str; 6] = ["flight", "radio", "session", "contract", "timers", "all"];

static LIVE: Mutex<Option<J>> = Mutex::new(None);

/// The overlays' key, made once.
pub fn key(dir: &Path) -> String {
    let f = dir.join("overlay.key");
    if let Ok(k) = std::fs::read_to_string(&f) {
        let k = k.trim().to_owned();
        if k.len() >= 16 && k.chars().all(|c| c.is_ascii_alphanumeric()) {
            return k;
        }
    }
    renew(dir)
}

/// A new key: addresses given out before stop working.
pub fn renew(dir: &Path) -> String {
    use ring::rand::SecureRandom;
    let mut b = [0u8; 12];
    ring::rand::SystemRandom::new().fill(&mut b).expect("random");
    let k: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join("overlay.key"), &k);
    k
}

/// Called a few times a second with what the panels are shown.
pub fn feed(s: &Snapshot, live: bool, session: Option<Session>) {
    let t = |f: u16| match s.get(f) {
        Value::Str(v) if !v.trim().is_empty() => json!(v.trim()),
        _ => J::Null,
    };
    let n = |f: u16| match s.get(f) {
        Value::F32(v) if v.is_finite() && v.abs() < 1.0e12 => json!(v),
        Value::I32(v) => json!(v),
        Value::I64(v) => json!(v),
        Value::U8(v) => json!(v),
        _ => J::Null,
    };
    let b = |f: u16| matches!(s.get(f), Value::Bool(true));
    let title = [t(id::RADIO_TITLE), t(id::RADIO_TITLE2)].iter().filter_map(|x| x.as_str().map(str::to_owned)).collect::<String>();
    let j = json!({
        "live": live,
        "ship": t(id::VEH_NAME),
        "speed": n(id::SPEED),
        "hull": n(id::HULL),
        "shield": n(id::SHIELD_LEVEL),
        "qt": n(id::QT_STATE), "qt_dest": t(id::QT_DEST), "qt_eta": n(id::QT_ETA), "qt_fuel": n(id::QT_FUEL),
        "landed": b(id::LANDED),
        "threat": n(id::THREAT_LEVEL),
        "place": t(id::LOC_PLACE), "body": t(id::LOC_BODY), "system": t(id::LOC_SYSTEM),
        "radio": {"on": b(id::RADIO_ON), "title": title, "station": t(id::RADIO_STATION)},
        "contract": {"title": t(id::CONTRACT_TITLE)},
        "timers": [t(id::TMR_1), t(id::TMR_2), t(id::TMR_3)], "exec": t(id::TMR_EXEC), "exec_state": n(id::TMR_EXEC_STATE),
        "session": session.map(|x| json!({"secs": x.secs, "earned": x.earned, "kills": x.kills, "deaths": x.deaths, "contracts": x.contracts})),
    });
    *LIVE.lock().expect("overlay") = Some(j);
}

/// What a page asks for twice a second: only what it shows.
pub fn data(place: bool) -> J {
    let mut j = LIVE.lock().expect("overlay").clone().unwrap_or_else(|| json!({"live": false}));
    if !place {
        for k in ["place", "body", "system", "qt_dest"] {
            j[k] = J::Null;
        }
    }
    j
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn your_place_stays_out_unless_asked_for() {
        let mut s = Snapshot::empty();
        s.put(id::LOC_PLACE, Value::Str("Grim HEX".into()));
        s.put(id::QT_DEST, Value::Str("Levski".into()));
        s.put(id::SPEED, Value::F32(212.0));
        feed(&s, true, Some(Session { earned: 5, ..Default::default() }));
        assert!(data(false)["place"].is_null() && data(false)["qt_dest"].is_null());
        assert_eq!(data(true)["place"], "Grim HEX");
        assert_eq!(data(false)["speed"], 212.0);
        assert_eq!(data(false)["session"]["earned"], 5);
        assert!(!data(false).to_string().contains("Grim HEX") && !data(false).to_string().contains("Levski"));
    }

    #[test]
    fn the_key_stays() {
        let d = std::env::temp_dir().join(format!("ss-ov-{}", std::process::id()));
        let k = key(&d);
        assert_eq!(key(&d), k);
        assert_ne!(renew(&d), k);
        let _ = std::fs::remove_dir_all(&d);
    }
}
