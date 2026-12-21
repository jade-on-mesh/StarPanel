//! Wing: friends' bridges see who's online and ping each other through a small relay.
//!
//! What crosses the network is only what you typed: your handle (--wing-handle) and pings. No game
//! data at all, not your ship, hull, shields or location: the Star Citizen Developer Terms keep
//! telemetry on the player's own devices and forbid pooling it across players, and the SDK's
//! documentation permits no such transfer. (Should CIG ever document one, this is where it'd go.)
//!
//! One person runs a relay (`--wing-relay 0.0.0.0:7741`, on a PC the others can reach); everyone
//! points their bridge at it with `--wing HOST:7741 --wing-key "shared phrase" --wing-handle NAME`.
//! Everything is encrypted end to end with ChaCha20-Poly1305 under a key derived from the phrase
//! (PBKDF2, 100 000 rounds): the relay only sees which room a message belongs to, never what's in
//! it, and can't forge messages.
//!
//! Relay frames: `len:u32 big-endian ‖ bytes`. The first frame from a client is its room id (32
//! bytes, derived from the key). Every later frame is `nonce:12 ‖ sealed JSON` and goes to everyone
//! else in the room.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const MAX_FRAME: usize = 4096;
const STALE_S: u64 = 15;

pub struct Keys {
    aead: LessSafeKey,
    pub room: [u8; 32],
}

pub fn derive(phrase: &str) -> Keys {
    let mut key = [0u8; 32];
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA256,
        std::num::NonZeroU32::new(100_000).expect("rounds"),
        b"starscreen-wing-v1",
        phrase.as_bytes(),
        &mut key,
    );
    let room_key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &key);
    let tag = ring::hmac::sign(&room_key, b"room");
    let mut room = [0u8; 32];
    room.copy_from_slice(tag.as_ref());
    Keys { aead: LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &key).expect("key")), room }
}

impl Keys {
    pub fn seal(&self, plain: &[u8]) -> Vec<u8> {
        let mut nonce = [0u8; 12];
        SystemRandom::new().fill(&mut nonce).expect("random");
        let mut buf = plain.to_vec();
        self.aead.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(&self.room[..]), &mut buf).expect("seal");
        let mut out = nonce.to_vec();
        out.extend(buf);
        out
    }

    pub fn open(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        if sealed.len() < 12 + 16 {
            return None;
        }
        let nonce: [u8; 12] = sealed[..12].try_into().ok()?;
        let mut buf = sealed[12..].to_vec();
        let plain = self.aead.open_in_place(Nonce::assume_unique_for_key(nonce), Aad::from(&self.room[..]), &mut buf).ok()?;
        Some(plain.to_vec())
    }
}

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

async fn read_frame(s: &mut (impl AsyncReadExt + Unpin)) -> std::io::Result<Vec<u8>> {
    let n = s.read_u32().await? as usize;
    if n > MAX_FRAME {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "frame too big"));
    }
    let mut b = vec![0; n];
    s.read_exact(&mut b).await?;
    Ok(b)
}

async fn write_frame(s: &mut (impl AsyncWriteExt + Unpin), b: &[u8]) -> std::io::Result<()> {
    s.write_u32(b.len() as u32).await?;
    s.write_all(b).await?;
    s.flush().await
}

// ------------------------------------------------------------------------------------- relay

type Rooms = Arc<Mutex<HashMap<[u8; 32], Vec<(u64, mpsc::UnboundedSender<Arc<Vec<u8>>>)>>>>;

/// Runs a relay until the process ends.
pub async fn relay(addr: String) -> anyhow::Result<()> {
    let listener = TcpListener::bind(&addr).await?;
    tracing::info!("wing relay listening on {addr}");
    let rooms: Rooms = Default::default();
    let mut next_id: u64 = 0;
    loop {
        let (sock, peer) = listener.accept().await?;
        next_id += 1;
        let (rooms, cid) = (Arc::clone(&rooms), next_id);
        tokio::spawn(async move {
            let (mut rd, mut wr) = sock.into_split();
            let Ok(Ok(room)) = tokio::time::timeout(Duration::from_secs(10), read_frame(&mut rd)).await else { return };
            let Ok(room): Result<[u8; 32], _> = room.try_into() else { return };
            let (tx, mut rx) = mpsc::unbounded_channel::<Arc<Vec<u8>>>();
            rooms.lock().expect("rooms").entry(room).or_default().push((cid, tx));
            tracing::info!(%peer, "wing relay: client joined");
            let writer = tokio::spawn(async move {
                while let Some(m) = rx.recv().await {
                    if write_frame(&mut wr, &m).await.is_err() {
                        break;
                    }
                }
            });
            let mut budget = (Instant::now(), 0u32);
            while let Ok(Ok(frame)) = tokio::time::timeout(Duration::from_secs(60), read_frame(&mut rd)).await {
                // At most 20 messages a second per client.
                if budget.0.elapsed() > Duration::from_secs(1) {
                    budget = (Instant::now(), 0);
                }
                budget.1 += 1;
                if budget.1 > 20 {
                    continue;
                }
                let m = Arc::new(frame);
                if let Some(peers) = rooms.lock().expect("rooms").get(&room) {
                    for (pid, ptx) in peers {
                        if *pid != cid {
                            let _ = ptx.send(Arc::clone(&m));
                        }
                    }
                }
            }
            writer.abort();
            let mut r = rooms.lock().expect("rooms");
            if let Some(v) = r.get_mut(&room) {
                v.retain(|(pid, _)| *pid != cid);
                if v.is_empty() {
                    r.remove(&room);
                }
            }
            tracing::info!(%peer, "wing relay: client left");
        });
    }
}

// ------------------------------------------------------------------------------------ client

#[derive(Clone, Debug, PartialEq)]
pub struct Mate {
    pub handle: String,
    pub seen: Instant,
}

#[derive(Default)]
pub struct WingState {
    /// 0 off, 1 connecting, 2 online, 3 error.
    pub state: u8,
    pub mates: HashMap<String, Mate>,
    pub ping_seq: i32,
    pub ping_from: String,
    /// Crew mode: each member's seat and last call (what they pressed or typed, nothing from the game).
    pub crew: HashMap<String, CrewMate>,
    pub call_seq: i32,
    pub call_text: String,
    pub mark: String,
    pub note: String,
}

/// The crew note typed in the app, waiting to be sent.
pub static CREW_NOTE: std::sync::LazyLock<Mutex<Option<String>>> = std::sync::LazyLock::new(|| Mutex::new(None));

#[derive(Clone, Debug, Default)]
pub struct CrewMate {
    pub seat: String,
    pub call: String,
    pub call_ts: u64,
}

pub struct Wing {
    pub name: String,
    pub shared: Arc<Mutex<WingState>>,
    out: mpsc::UnboundedSender<Vec<u8>>,
    keys: Arc<Keys>,
    last_status: Option<Instant>,
    /// Your seat in crew mode ("" = crew mode off).
    pub seat: String,
}

/// Our presence: the handle the player typed, nothing from the game.
pub fn hello_json(handle: &str) -> serde_json::Value {
    json!({"t": "hello", "ts": now_s(), "handle": handle})
}

/// Our presence with a crew seat: still only what the player chose.
fn hello_seat_json(handle: &str, seat: &str) -> serde_json::Value {
    json!({"t": "hello", "ts": now_s(), "handle": handle, "seat": seat})
}

impl Wing {
    /// Connects (and reconnects) to the relay in the background.
    pub fn start(addr: String, phrase: &str, name: String) -> Wing {
        let keys = Arc::new(derive(phrase));
        let shared: Arc<Mutex<WingState>> = Arc::new(Mutex::new(WingState { state: 1, ..Default::default() }));
        let (out, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let (k, sh) = (Arc::clone(&keys), Arc::clone(&shared));
        tokio::spawn(async move {
            loop {
                sh.lock().expect("wing").state = 1;
                match TcpStream::connect(&addr).await {
                    Ok(sock) => {
                        let _ = sock.set_nodelay(true);
                        let (mut rd, mut wr) = sock.into_split();
                        if write_frame(&mut wr, &k.room).await.is_ok() {
                            tracing::info!("wing: connected to the relay at {addr}");
                            sh.lock().expect("wing").state = 2;
                            loop {
                                tokio::select! {
                                    m = out_rx.recv() => {
                                        let Some(m) = m else { return };
                                        if write_frame(&mut wr, &m).await.is_err() { break; }
                                    }
                                    f = read_frame(&mut rd) => {
                                        let Ok(f) = f else { break };
                                        if let Some(plain) = k.open(&f) {
                                            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&plain) {
                                                absorb(&sh, &v);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        tracing::info!("wing: relay connection lost; retrying");
                    }
                    Err(e) => tracing::debug!("wing: can't reach {addr}: {e}"),
                }
                sh.lock().expect("wing").state = 3;
                // Drop what queued up while offline.
                while out_rx.try_recv().is_ok() {}
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
        Wing { name, shared, out, keys, last_status: None, seat: String::new() }
    }

    /// Says we're here every five seconds.
    pub fn feed(&mut self, handle: &str, now: Instant) {
        if handle.is_empty() || self.last_status.is_some_and(|t| now.duration_since(t) < Duration::from_secs(5)) {
            return;
        }
        self.last_status = Some(now);
        let v = if self.seat.is_empty() { hello_json(handle) } else { hello_seat_json(handle, &self.seat) };
        let _ = self.out.send(self.keys.seal(v.to_string().as_bytes()));
    }

    fn send(&self, v: serde_json::Value) {
        let _ = self.out.send(self.keys.seal(v.to_string().as_bytes()));
    }

    /// Crew mode: a quick call ("Shields ready"), shown to everyone else.
    pub fn call(&self, handle: &str, text: &str) {
        self.send(json!({"t": "call", "ts": now_s(), "from": handle, "text": text}));
        let mut w = self.shared.lock().expect("wing");
        let me = w.crew.entry(handle.to_owned()).or_default();
        me.call = text.to_owned();
        me.call_ts = now_s();
    }

    /// Crew mode: the target you picked from your threat list ("" clears it).
    pub fn mark(&self, handle: &str, name: &str) {
        self.send(json!({"t": "mark", "ts": now_s(), "from": handle, "name": name}));
        self.shared.lock().expect("wing").mark = name.to_owned();
    }

    /// Crew mode: the shared note (a plan, a checklist), typed in the app.
    pub fn note(&self, handle: &str, text: &str) {
        self.send(json!({"t": "note", "ts": now_s(), "from": handle, "text": text}));
        self.shared.lock().expect("wing").note = text.to_owned();
    }

    pub fn ping(&self, handle: &str, to: &str) {
        let v = json!({"t": "ping", "ts": now_s(), "from": handle, "to": to});
        let _ = self.out.send(self.keys.seal(v.to_string().as_bytes()));
    }

    pub fn publish(&self, snap: &mut Snapshot, my_handle: &str) {
        let w = self.shared.lock().expect("wing");
        publish_state(&w, &self.name, snap, my_handle);
        publish_crew(&w, &self.seat, snap, my_handle);
    }
}

fn absorb(sh: &Mutex<WingState>, v: &serde_json::Value) {
    let ts = v.get("ts").and_then(|t| t.as_u64()).unwrap_or(0);
    if now_s().abs_diff(ts) > 30 {
        return; // replayed or from a clock far off
    }
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_owned();
    let mut w = sh.lock().expect("wing");
    match v.get("t").and_then(|t| t.as_str()) {
        Some("hello") => {
            let handle = s("handle");
            if !handle.is_empty() {
                let seat = s("seat");
                if !seat.is_empty() {
                    w.crew.entry(handle.clone()).or_default().seat = seat;
                } else {
                    w.crew.remove(&handle);
                }
                w.mates.insert(handle.clone(), Mate { handle, seen: Instant::now() });
            }
        }
        Some("call") => {
            let from = s("from");
            let text = crate::wire::truncate_utf8(&s("text"), 40).to_owned();
            if !from.is_empty() && !text.is_empty() {
                let m = w.crew.entry(from.clone()).or_default();
                m.call = text.clone();
                m.call_ts = ts;
                w.call_seq = w.call_seq.wrapping_add(1);
                w.call_text = format!("{from}: {text}");
            }
        }
        Some("mark") => w.mark = s("name"),
        Some("note") => w.note = s("text"),
        Some("ping") => {
            w.ping_seq = w.ping_seq.wrapping_add(1);
            w.ping_from = s("from");
            let from = s("from");
            if !from.is_empty() {
                w.mates.insert(from.clone(), Mate { handle: from, seen: Instant::now() });
            }
        }
        _ => {}
    }
}

pub fn publish_state(w: &WingState, name: &str, snap: &mut Snapshot, my_handle: &str) {
    snap.put(id::WING_SRC, Value::U8(1));
    snap.put(id::WING_STATE, Value::U8(w.state));
    snap.put(id::WING_NAME, Value::Str(name.to_owned()));
    let mut mates: Vec<&Mate> =
        w.mates.values().filter(|m| m.seen.elapsed() < Duration::from_secs(STALE_S * 4) && m.handle != my_handle).collect();
    mates.sort_by(|a, b| a.handle.to_lowercase().cmp(&b.handle.to_lowercase()));
    snap.put(id::WING_N, Value::I32(mates.len() as i32));
    let slots = [id::WING0, id::WING1, id::WING2, id::WING3, id::WING4, id::WING5];
    for (i, f) in slots.iter().enumerate() {
        let v = mates.get(i).map_or(Value::Absent, |m| {
            Value::Str(format!("{}|{}", crate::wire::truncate_utf8(&m.handle.replace('|', "/"), 40), m.seen.elapsed().as_secs().min(999)))
        });
        snap.put(*f, v);
    }
    snap.put(id::PING_SEQ, Value::I32(w.ping_seq));
    snap.put(id::PING_FROM, Value::Str(w.ping_from.clone()));
}

/// Crew mode's fields: seats and calls from the crew, your seat, the shared note and target.
pub fn publish_crew(w: &WingState, seat: &str, snap: &mut Snapshot, my_handle: &str) {
    let on = !seat.is_empty() && w.state == 2;
    snap.put(id::CREW_ON, Value::Bool(on));
    snap.put(id::CREW_SEAT, if seat.is_empty() { Value::Absent } else { Value::Str(crate::wire::truncate_utf8(seat, 30).to_owned()) });
    let mut crew: Vec<(&String, &CrewMate)> = w
        .crew
        .iter()
        .filter(|(h, m)| *h != my_handle && !m.seat.is_empty() && w.mates.get(*h).is_some_and(|x| x.seen.elapsed() < Duration::from_secs(STALE_S * 4)))
        .collect();
    crew.sort_by_key(|(h, _)| h.to_lowercase());
    for (i, f) in [id::CREW0, id::CREW1, id::CREW2, id::CREW3].into_iter().enumerate() {
        snap.put(f, match crew.get(i) {
            Some((h, m)) if on => Value::Str(crate::wire::truncate_utf8(&format!("{}|{}|{}|{}", h.replace('|', "/"), m.seat, m.call.replace('|', "/"), m.call_ts), 63).to_owned()),
            _ => Value::Absent,
        });
    }
    snap.put(id::CREW_CALL_SEQ, Value::I32(w.call_seq));
    snap.put(id::CREW_CALL, Value::Str(crate::wire::truncate_utf8(&w.call_text, 63).to_owned()));
    snap.put(id::CREW_NOTE, if w.note.is_empty() || !on { Value::Absent } else { Value::Str(crate::wire::truncate_utf8(&w.note, 63).to_owned()) });
    if on && !w.mark.is_empty() {
        snap.put(id::THR_MARK, Value::Str(crate::wire::truncate_utf8(&w.mark, 63).to_owned()));
    }
}

/// A made-up wing for the demo.
pub fn demo_state(t: f32) -> WingState {
    let mut mates = HashMap::new();
    for h in ["Vexa", "Ronin_77", "Mags"] {
        mates.insert(h.to_owned(), Mate { handle: h.into(), seen: Instant::now() });
    }
    let mut crew = HashMap::new();
    let now = now_s();
    crew.insert("Vexa".to_owned(), CrewMate { seat: "Pilot".into(), call: "More power to shields".into(), call_ts: now.saturating_sub(12) });
    crew.insert("Ronin_77".to_owned(), CrewMate { seat: "Gunner".into(), call: if t > 40.0 { "Target down".into() } else { String::new() }, call_ts: now.saturating_sub(3) });
    WingState {
        state: 2,
        mates,
        ping_seq: if t > 63.0 { 1 } else { 0 },
        ping_from: if t > 63.0 { "Ronin_77".into() } else { String::new() },
        crew,
        call_seq: if t > 40.0 { 1 } else { 0 },
        call_text: if t > 40.0 { "Ronin_77: Target down".into() } else { String::new() },
        mark: String::new(),
        note: "Haul to Lorville, then refuel at ARC-L1".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_messages_open_only_with_the_same_phrase() {
        let a = derive("blue cheese moon");
        let b = derive("blue cheese moon");
        let c = derive("other phrase");
        assert_eq!(a.room, b.room);
        assert_ne!(a.room, c.room);
        let m = a.seal(b"hello wing");
        assert_eq!(b.open(&m).as_deref(), Some(&b"hello wing"[..]));
        assert_eq!(c.open(&m), None);
        let mut bad = m.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert_eq!(b.open(&bad), None);
    }

    #[tokio::test]
    async fn two_bridges_see_each_other_through_a_relay() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        drop(l);
        let a2 = addr.clone();
        tokio::spawn(async move { relay(a2).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut w1 = Wing::start(addr.clone(), "phrase", "Test".into());
        let w2 = Wing::start(addr, "phrase", "Test".into());
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            w1.last_status = None;
            w1.feed("Jade", Instant::now());
            if w2.shared.lock().unwrap().mates.contains_key("Jade") {
                break;
            }
        }
        assert!(w2.shared.lock().unwrap().mates.contains_key("Jade"), "w2 sees Jade");
        w1.ping("Jade", "");
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if w2.shared.lock().unwrap().ping_seq > 0 {
                break;
            }
        }
        assert_eq!(w2.shared.lock().unwrap().ping_from, "Jade");
    }
}
