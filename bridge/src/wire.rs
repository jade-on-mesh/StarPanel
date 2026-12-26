//! StarScreen wire protocol v1: COBS framing, CRC-16/CCITT-FALSE, and message encoding.
//! See protocol/PROTOCOL.md.

pub const PROTO_VERSION: u8 = 1;
pub const MAX_FRAME: usize = 512;

pub mod msg {
    pub const HELLO: u8 = 0x01;
    pub const WELCOME: u8 = 0x02;
    pub const STATE: u8 = 0x03;
    pub const EVENT: u8 = 0x04;
    pub const ACTION: u8 = 0x05;
    pub const ACTION_RESULT: u8 = 0x06;
    pub const PING: u8 = 0x07;
    pub const LOG: u8 = 0x08;
    pub const SHAPE: u8 = 0x09;
    /// Bridge to panel: show this page (by its short name, e.g. "FLT").
    pub const PAGE: u8 = 0x0A;
    /// Panel to bridge: a command (page changed, flight recorder, wing ping, ...).
    pub const PANEL: u8 = 0x0B;
    /// Bridge to panel: model data other than the outline (solid faces, the target's outline).
    pub const MODEL: u8 = 0x0C;
    /// Bridge to panel: a picture of the body the player is on (from their PlanetFab maps), in
    /// chunks: see planet.rs.
    pub const PLANET: u8 = 0x0D;
    /// Bridge to panel: a setting the app changed for this panel (`key:u8 ‖ value:u8`).
    pub const SETTING: u8 = 0x0E;
    /// Bridge to panel: where a ship's moving parts are now (gear, VTOL, wings...):
    /// `rev:i32 ‖ n:u8 ‖ n × (q:i16×4 ‖ t:i16×3)`, see rig.rs.
    pub const PARTS: u8 = 0x0F;
    pub const AUDIO: u8 = 0x10;
}

/// The PARTS message for an outline's moving parts.
pub fn parts_payload(rev: i32, xf: &[[i16; 7]]) -> Vec<u8> {
    let n = xf.len().min(64);
    let mut p = Vec::with_capacity(6 + n * 14);
    p.push(msg::PARTS);
    p.extend_from_slice(&rev.to_le_bytes());
    p.push(n as u8);
    for x in &xf[..n] {
        for v in x {
            p.extend_from_slice(&v.to_le_bytes());
        }
    }
    p
}

/// Link state sent in every STATE message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LinkState {
    NoGame = 0,
    Connecting = 1,
    Live = 2,
    Stale = 3,
    Rejected = 4,
}

/// Bridge-side action status codes, after the game's own (1..=7).
pub mod status {
    pub const NOT_CONNECTED: u8 = 100;
    pub const ACTIONS_OFF: u8 = 101;
    pub const NOT_ALLOWED: u8 = 102;
}

/// One field value. `Absent` means the game didn't send it.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Absent,
    Bool(bool),
    U8(u8),
    I32(i32),
    F32(f32),
    I64(i64),
    Str(String),
    F32x4(Vec<f32>),
}

impl Value {
    fn type_code(&self) -> u8 {
        match self {
            Value::Absent => 0,
            Value::Bool(_) => 1,
            Value::U8(_) => 2,
            Value::I32(_) => 3,
            Value::F32(_) => 4,
            Value::I64(_) => 5,
            Value::Str(_) => 6,
            Value::F32x4(_) => 7,
        }
    }

    /// Exact comparison, treating every NaN as equal so a NaN doesn't resend each frame.
    pub fn same(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::F32(a), Value::F32(b)) => a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
            (Value::F32x4(a), Value::F32x4(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
            }
            _ => self == other,
        }
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        out.push(self.type_code());
        match self {
            Value::Absent => {}
            Value::Bool(b) => out.push(u8::from(*b)),
            Value::U8(v) => out.push(*v),
            Value::I32(v) => out.extend_from_slice(&v.to_le_bytes()),
            Value::F32(v) => out.extend_from_slice(&v.to_le_bytes()),
            Value::I64(v) => out.extend_from_slice(&v.to_le_bytes()),
            Value::Str(s) => put_str(out, s, 63),
            Value::F32x4(v) => {
                let n = v.len().min(4);
                out.push(n as u8);
                for f in &v[..n] {
                    out.extend_from_slice(&f.to_le_bytes());
                }
            }
        }
    }

    /// Reads a value written by `encode`.
    pub fn decode(r: &mut Reader) -> Option<Value> {
        Some(match r.u8()? {
            0 => Value::Absent,
            1 => Value::Bool(r.u8()? != 0),
            2 => Value::U8(r.u8()?),
            3 => Value::I32(r.u32()? as i32),
            4 => Value::F32(f32::from_bits(r.u32()?)),
            5 => {
                let lo = r.u32()? as u64;
                let hi = r.u32()? as u64;
                Value::I64((lo | (hi << 32)) as i64)
            }
            6 => Value::Str(r.str()?),
            7 => {
                let n = r.u8()?.min(4);
                Value::F32x4((0..n).map(|_| r.u32().map(f32::from_bits)).collect::<Option<Vec<_>>>()?)
            }
            _ => return None,
        })
    }

    /// Encoded size in bytes, including the type code.
    pub fn encoded_len(&self) -> usize {
        1 + match self {
            Value::Absent => 0,
            Value::Bool(_) | Value::U8(_) => 1,
            Value::I32(_) | Value::F32(_) => 4,
            Value::I64(_) => 8,
            Value::Str(s) => 1 + truncate_utf8(s, 63).len(),
            Value::F32x4(v) => 1 + 4 * v.len().min(4),
        }
    }
}

/// The longest prefix of `s` that fits in `max` bytes without splitting a character.
pub fn truncate_utf8(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

pub fn put_str(out: &mut Vec<u8>, s: &str, max: usize) {
    let s = truncate_utf8(s, max);
    out.push(s.len() as u8);
    out.extend_from_slice(s.as_bytes());
}

pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// COBS-encodes `payload ‖ crc16` and appends the 0x00 delimiter.
pub fn frame(payload: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(payload.len() + 2);
    body.extend_from_slice(payload);
    body.extend_from_slice(&crc16(payload).to_le_bytes());

    let mut out = Vec::with_capacity(body.len() + body.len() / 254 + 3);
    let mut code_at = out.len();
    out.push(0);
    let mut code: u8 = 1;
    for &b in &body {
        if b == 0 {
            out[code_at] = code;
            code_at = out.len();
            out.push(0);
            code = 1;
        } else {
            out.push(b);
            code += 1;
            if code == 0xFF {
                out[code_at] = code;
                code_at = out.len();
                out.push(0);
                code = 1;
            }
        }
    }
    out[code_at] = code;
    out.push(0);
    out
}

fn cobs_decode(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let code = input[i] as usize;
        if code == 0 {
            return None;
        }
        i += 1;
        let end = i + code - 1;
        if end > input.len() {
            return None;
        }
        out.extend_from_slice(&input[i..end]);
        i = end;
        if code < 0xFF && i < input.len() {
            out.push(0);
        }
    }
    Some(out)
}

/// Splits a byte stream into checked payloads.
/// Picks plain-text log lines out of a panel's byte stream (between and beside the protocol's
/// frames): start-up progress, ESP-IDF log lines, the boot ROM's messages and crash reports. Only
/// lines that start the way those do are kept, so frame bytes that happen to look like text aren't.
#[derive(Default)]
pub struct TextLines {
    line: Vec<u8>,
}

impl TextLines {
    const STARTS: &'static [&'static str] = &[
        "starscreen:", "E (", "W (", "I (", "Guru Meditation", "Backtrace", "abort()", "assert failed",
        "rst:", "ESP-ROM", "Core ", "MEPC", "MCAUSE", "MTVAL", "Stack dump", "***ERROR***", "Rebooting",
        "boot:", "load:", "entry ", "panic", "Debug exception", "Stack canary", "***ERROR*** A stack overflow",
    ];

    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        for &b in bytes {
            match b {
                b'\n' | b'\r' | 0 => {
                    if let Ok(t) = std::str::from_utf8(&self.line) {
                        let t = t.trim();
                        // ESP-IDF colours its log lines: drop the escape codes first.
                        let clean: String = strip_ansi(t);
                        let c = clean.trim();
                        if c.len() >= 4 && Self::STARTS.iter().any(|p| c.starts_with(p)) {
                            out.push(c.to_owned());
                        }
                    }
                    self.line.clear();
                }
                0x1B | 0x20..=0x7E | b'\t' => {
                    // Long enough for a whole backtrace.
                    if self.line.len() < 1200 {
                        self.line.push(b);
                    }
                }
                _ => self.line.clear(),  // not text: whatever this was isn't a log line
            }
        }
        out
    }
}

fn strip_ansi(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut esc = false;
    for ch in t.chars() {
        if esc {
            if ch.is_ascii_alphabetic() {
                esc = false;
            }
        } else if ch == '\u{1b}' {
            esc = true;
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
    overflow: bool,
}

impl Decoder {
    /// Feeds bytes; returns every complete payload (type byte first) with a good CRC.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for &b in bytes {
            if b == 0 {
                if !self.overflow && !self.buf.is_empty() {
                    if let Some(body) = cobs_decode(&self.buf) {
                        if body.len() >= 3 {
                            let (payload, crc) = body.split_at(body.len() - 2);
                            if crc16(payload).to_le_bytes() == [crc[0], crc[1]] {
                                out.push(payload.to_vec());
                            }
                        }
                    }
                }
                self.buf.clear();
                self.overflow = false;
            } else if self.buf.len() < MAX_FRAME + 8 {
                self.buf.push(b);
            } else {
                self.overflow = true;
            }
        }
        out
    }
}

/// A little cursor for reading payloads.
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    pub fn u8(&mut self) -> Option<u8> {
        let v = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(v)
    }
    pub fn u16(&mut self) -> Option<u16> {
        let b = self.data.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }
    pub fn u32(&mut self) -> Option<u32> {
        let b = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }
    pub fn f32(&mut self) -> Option<f32> {
        let b = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn str(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        let b = self.data.get(self.pos..self.pos + n)?;
        self.pos += n;
        Some(String::from_utf8_lossy(b).into_owned())
    }
}

/// Builds STATE payloads that each fit in one frame.
pub fn state_payloads(link: LinkState, entries: &[(u16, &Value)]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut count = 0u8;
    let start = |link: LinkState| vec![msg::STATE, link as u8, 0u8];
    for (id, value) in entries {
        let need = 2 + value.encoded_len();
        if cur.is_empty() {
            cur = start(link);
        }
        if count == 255 || cur.len() + need > MAX_FRAME - 8 {
            cur[2] = count;
            out.push(std::mem::replace(&mut cur, start(link)));
            count = 0;
        }
        cur.extend_from_slice(&id.to_le_bytes());
        value.encode(&mut cur);
        count += 1;
    }
    if cur.is_empty() {
        cur = start(link);
    }
    cur[2] = count;
    out.push(cur);
    out
}

pub fn welcome(version: &str) -> Vec<u8> {
    let mut p = vec![msg::WELCOME, PROTO_VERSION];
    put_str(&mut p, version, 60);
    p
}

pub fn action_result(req: u8, status: u8) -> Vec<u8> {
    vec![msg::ACTION_RESULT, req, status]
}

pub fn event(code: u8) -> Vec<u8> {
    vec![msg::EVENT, code]
}

pub fn ping() -> Vec<u8> {
    vec![msg::PING]
}

/// A parsed message from a panel.
#[derive(Debug, PartialEq)]
pub enum FromPanel {
    /// `fw` and `board`: the firmware's version and board id (empty from firmware before 0.2).
    Hello { kind: u8, name: String, ids: Option<Vec<u16>>, fw: String, board: String },
    Action { req: u8, hold_ms: u16, action: String },
    Ping,
    Log(String),
    Cmd(PanelCmd),
}

/// Commands a panel sends besides actions.
#[derive(Debug, PartialEq, Clone)]
pub enum PanelCmd {
    /// The player switched pages on the panel (or the panel followed the seat mode).
    PageShown(String),
    /// Flight recorder: 1 play flight `arg` (index in the list), 2 pause, 3 resume, 4 back to live,
    /// 5 seek to `pos` seconds, 6 start/stop recording, 7 show debrief of flight `arg`.
    Recorder { op: u8, arg: u8, pos: f32 },
    /// Ping a wingmate by handle ("" = the whole wing).
    WingPing(String),
    /// Fetch trade prices again.
    TradeRefresh,
    /// Updates: 1 check now, 2 update the bridge, 3 update this panel's firmware, 4 check unless
    /// checked lately (a panel sends this when it starts).
    Update(u8),
    /// A model or picture arrived incomplete on the panel: send them all again.
    ResendModels,
    /// Navigation: 1 locate (type /showlocation), 2 pick row `arg` of the picker, 3 picker
    /// category `arg`, 4 picker page by `arg`, 5 clear the destination, 6 favourite it, 7 the
    /// picker opened, 8 next globe layer, 9 locations on the globe on/off.
    Nav { op: u8, arg: i16 },
    /// Refinery: 1 take away the orders that are ready.
    Refinery(u8),
    /// What could a rock with this scan signature be (0: clear).
    Mine(i32),
    /// Crew mode: 1 mark a target by name ("" clears), 2 a quick call, 3 take a seat ("" leaves).
    Crew { op: u8, text: String },
    /// Where the panel sits in a panel wall: 0 none, 1 left, 2 centre, 3 right, 4 overhead, 5 low.
    Place(u8),
    /// The panel's theme setting (0 AUTO, else the index + 1).
    Theme(u8),
    /// Read aloud: the text of a readout held on the panel (Accessibility).
    Speak(String),
    /// The panel is making a sound: its number (vmfd_audio.h) and the sound pack in use (top bit:
    /// the pack's own alarm is on).
    Sound { snd: u8, pack: u8 },
    /// Its globe is zoomed in: the ground round (lat, lon), `span_km` across.
    View { lat: f32, lon: f32, span_km: f32 },
    /// A location map (roommap.rs).
    Plan(crate::roommap::Ask),
    /// A list (sheets.rs): op 0 show it, 1 tick a row.
    List { list: u8, op: u8, arg: i16 },
    /// Timers: 1 the Executive Hangar's lights all turned red just now, 2 the `arg`th turned green,
    /// 3 the `arg`th went out, 4 forget them; 5 a new timer of `arg` minutes, 6 end the `arg`th.
    Timer { op: u8, arg: i16 },
    /// A rock's mass and resistance (%), typed on the panel: does the laser break it?
    Rock { mass: f32, res: f32 },
}

pub mod cmd {
    pub const PAGE_SHOWN: u8 = 1;
    pub const RECORDER: u8 = 2;
    pub const WING_PING: u8 = 3;
    pub const TRADE_REFRESH: u8 = 4;
    pub const UPDATE: u8 = 5;
    pub const RESEND_MODELS: u8 = 6;
    pub const NAV: u8 = 7;
    pub const REFINERY: u8 = 8;
    pub const MINE: u8 = 9;
    pub const CREW: u8 = 10;
    pub const PLACE: u8 = 11;
    pub const THEME: u8 = 12;
    pub const SOUND: u8 = 14;
    pub const SPEAK: u8 = 13;
    pub const VIEW: u8 = 15;
    pub const PLAN: u8 = 16;
    pub const LIST: u8 = 17;
    pub const TIMER: u8 = 18;
    pub const ROCK: u8 = 19;
}

/// A setting the app changed for one panel: key 1 = its place in a panel wall (value as PLACE),
/// key 2 = its theme (0 AUTO, else the index + 1).
pub fn setting(key: u8, value: u8) -> Vec<u8> {
    vec![msg::SETTING, key, value]
}

pub fn page(name: &str) -> Vec<u8> {
    let mut p = vec![msg::PAGE];
    put_str(&mut p, name, 15);
    p
}

/// A page the situation picked: flags (1 = situational, so a panel set not to follow ignores it)
/// and the reason, shown briefly. Older panels read the name and ignore the rest.
pub fn page_auto(name: &str, why: &str) -> Vec<u8> {
    let mut p = page(name);
    p.push(1);
    put_str(&mut p, why, 40);
    p
}

pub fn parse_from_panel(payload: &[u8]) -> Option<FromPanel> {
    let mut r = Reader::new(payload);
    match r.u8()? {
        msg::HELLO => {
            let _proto = r.u8()?;
            let kind = r.u8()?;
            let name = r.str()?;
            let count = r.u16()?;
            let ids = if count == 0xFFFF {
                None
            } else {
                Some((0..count).map(|_| r.u16()).collect::<Option<Vec<_>>>()?)
            };
            let fw = r.str().unwrap_or_default();
            let board = r.str().unwrap_or_default();
            Some(FromPanel::Hello { kind, name, ids, fw, board })
        }
        msg::ACTION => {
            let req = r.u8()?;
            let hold_ms = r.u16()?;
            let action = r.str()?;
            Some(FromPanel::Action { req, hold_ms, action })
        }
        msg::PING => Some(FromPanel::Ping),
        msg::LOG => Some(FromPanel::Log(r.str()?)),
        msg::PANEL => {
            let c = match r.u8()? {
                cmd::PAGE_SHOWN => PanelCmd::PageShown(r.str()?),
                cmd::RECORDER => {
                    let op = r.u8()?;
                    let arg = r.u8()?;
                    let pos = r.f32().unwrap_or(0.0);
                    PanelCmd::Recorder { op, arg, pos }
                }
                cmd::WING_PING => PanelCmd::WingPing(r.str().unwrap_or_default()),
                cmd::TRADE_REFRESH => PanelCmd::TradeRefresh,
                cmd::CREW => PanelCmd::Crew { op: r.u8()?, text: r.str().unwrap_or_default() },
                cmd::PLACE => PanelCmd::Place(r.u8()?),
                cmd::THEME => PanelCmd::Theme(r.u8()?),
                cmd::SPEAK => PanelCmd::Speak(r.str()?),
                cmd::SOUND => PanelCmd::Sound { snd: r.u8()?, pack: r.u8()? },
                cmd::VIEW => PanelCmd::View { lat: r.f32()?, lon: r.f32()?, span_km: r.f32()? },
                cmd::PLAN => {
                    let map = r.u16()? as i16;
                    let deck = r.u8()? as i8;
                    let (a, b) = (r.u16()? as i16, r.u16()? as i16);
                    PanelCmd::Plan(crate::roommap::Ask { map, deck, a, b, have: r.u32()? as i32 })
                }
                cmd::LIST => PanelCmd::List { list: r.u8()?, op: r.u8()?, arg: r.u16()? as i16 },
                cmd::TIMER => PanelCmd::Timer { op: r.u8()?, arg: r.u16()? as i16 },
                cmd::ROCK => PanelCmd::Rock { mass: f32::from_bits(r.u32()?), res: f32::from_bits(r.u32()?) },
                cmd::UPDATE => PanelCmd::Update(r.u8()?),
                cmd::RESEND_MODELS => PanelCmd::ResendModels,
                cmd::REFINERY => PanelCmd::Refinery(r.u8()?),
                cmd::MINE => PanelCmd::Mine(r.u32()? as i32),
                cmd::NAV => {
                    let op = r.u8()?;
                    let arg = r.u16().unwrap_or(0) as i16;
                    PanelCmd::Nav { op, arg }
                }
                _ => return None,
            };
            Some(FromPanel::Cmd(c))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn panel_asks_for_the_models_again() {
        assert_eq!(super::parse_from_panel(&[0x0B, 6]), Some(super::FromPanel::Cmd(super::PanelCmd::ResendModels)));
    }

    use super::*;

    #[test]
    fn a_panel_asks_for_a_location_map() {
        // As vmfd_send_plan packs it: where you are, deck 2, from 5 to 260, holding revision 0x01020304.
        let p = [0x0B, 16, 0xFF, 0xFF, 2, 5, 0, 4, 1, 4, 3, 2, 1];
        let ask = crate::roommap::Ask { map: -1, deck: 2, a: 5, b: 260, have: 0x0102_0304 };
        assert_eq!(parse_from_panel(&p), Some(FromPanel::Cmd(PanelCmd::Plan(ask))));
        assert_eq!(parse_from_panel(&[0x0B, 17, 2, 0, 0xFF, 0xFF]), Some(FromPanel::Cmd(PanelCmd::List { list: 2, op: 0, arg: -1 })));
    }

    #[test]
    fn crc_matches_the_ccitt_false_check_value() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn frames_round_trip_with_zeros_and_long_runs() {
        let mut d = Decoder::default();
        for payload in [vec![1u8, 0, 0, 2, 0], (0..=255u8).cycle().take(500).collect(), vec![7u8; 300]] {
            let got = d.push(&frame(&payload));
            assert_eq!(got, vec![payload]);
        }
    }

    #[test]
    fn a_corrupt_frame_is_dropped_and_the_next_one_decodes() {
        let mut d = Decoder::default();
        let mut bad = frame(&[3, 1, 2, 3]);
        bad[2] ^= 0x40;
        let good = frame(&[3, 9]);
        let mut stream = bad;
        stream.extend_from_slice(&good);
        assert_eq!(d.push(&stream), vec![vec![3, 9]]);
    }

    #[test]
    fn state_splits_into_frames_that_fit() {
        let long = Value::Str("x".repeat(63));
        let entries: Vec<(u16, &Value)> = (0..40).map(|i| (i, &long)).collect();
        let payloads = state_payloads(LinkState::Live, &entries);
        assert!(payloads.len() > 1);
        let total: usize = payloads.iter().map(|p| p[2] as usize).sum();
        assert_eq!(total, 40);
        assert!(payloads.iter().all(|p| p.len() + 2 <= MAX_FRAME));
    }

    #[test]
    fn log_lines_come_out_and_frames_do_not() {
        let mut t = TextLines::default();
        let mut bytes = b"ESP-ROM:esp32p4-eco2\r\n".to_vec();
        bytes.extend(frame(&event(2)));
        bytes.extend(b"\x1b[0;31mE (123) lcd: init failed\x1b[0m\n");
        bytes.extend(b"starscreen: screen ok\n");
        bytes.extend(b"Guru Meditation Error: Core  1 panic'ed (Load access fault)\r\n");
        bytes.extend(b"random text that is not a log line\n");
        let lines = t.push(&bytes);
        assert_eq!(lines, vec![
            "ESP-ROM:esp32p4-eco2".to_owned(),
            "E (123) lcd: init failed".to_owned(),
            "starscreen: screen ok".to_owned(),
            "Guru Meditation Error: Core  1 panic'ed (Load access fault)".to_owned(),
        ]);
    }

    #[test]
    fn hello_parses() {
        let mut p = vec![msg::HELLO, 1, 2];
        put_str(&mut p, "CYD", 60);
        p.extend_from_slice(&2u16.to_le_bytes());
        p.extend_from_slice(&0x0200u16.to_le_bytes());
        p.extend_from_slice(&0x0500u16.to_le_bytes());
        assert_eq!(
            parse_from_panel(&p),
            Some(FromPanel::Hello { kind: 2, name: "CYD".into(), ids: Some(vec![0x0200, 0x0500]), fw: String::new(), board: String::new() })
        );
        put_str(&mut p, "0.2.0", 15);
        put_str(&mut p, "cyd40", 15);
        assert_eq!(
            parse_from_panel(&p),
            Some(FromPanel::Hello { kind: 2, name: "CYD".into(), ids: Some(vec![0x0200, 0x0500]), fw: "0.2.0".into(), board: "cyd40".into() })
        );
    }

    #[test]
    fn utf8_truncation_keeps_whole_characters() {
        assert_eq!(truncate_utf8("ééé", 5), "éé");
    }
}
