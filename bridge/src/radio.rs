//! The radio: an internet (Shoutcast/Icecast MP3) station, The People's Radio of Levski by default,
//! played through this PC's speakers or a panel's own speaker. "Computer, play the radio", "stop the
//! radio", "turn it up", "turn it down". It turns itself down while the companion talks.
//!
//! The bridge decodes the stream here. For a panel it is mixed down to 16 kHz mono and sent as
//! μ-law in 25 ms AUDIO messages, which the panel buffers a quarter-second of and plays through its
//! speaker with its own sounds.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const DEFAULT_URL: &str = "https://us1.streamingpulse.com/ssl/7058";
pub const DEFAULT_NAME: &str = "The People's Radio of Levski";
/// Samples a second of the panel stream, and per AUDIO message (25 ms).
pub const PANEL_RATE: u32 = 16000;
const PANEL_FRAME: usize = 400;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub url: String,
    pub name: String,
    /// "windows" (this PC's sound output) or "panel" (the speaker of a panel that has one).
    pub output: String,
    pub volume: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { url: DEFAULT_URL.into(), name: DEFAULT_NAME.into(), output: "windows".into(), volume: 60 }
    }
}

fn settings_file(data_dir: &Path) -> PathBuf {
    data_dir.join("radio.json")
}

pub fn load(data_dir: &Path) -> Settings {
    let s: Settings = std::fs::read(settings_file(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    VOLUME.store(s.volume.min(100), Ordering::Relaxed);
    s
}

pub fn save(data_dir: &Path, s: &Settings) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    std::fs::write(settings_file(data_dir), serde_json::to_vec_pretty(s)?)?;
    Ok(())
}

pub static PLAYING: AtomicBool = AtomicBool::new(false);
static RUN: AtomicU64 = AtomicU64::new(0);
pub static VOLUME: AtomicU8 = AtomicU8::new(60);
/// The companion is speaking: the radio goes quiet under it.
pub static DUCK: AtomicBool = AtomicBool::new(false);
/// What the station says it's playing, and the panels' output while it goes there.
pub static TITLE: Mutex<String> = Mutex::new(String::new());
pub static ERROR: Mutex<String> = Mutex::new(String::new());
pub static TO_PANEL: AtomicBool = AtomicBool::new(false);
/// The panel stream: (sequence number of the first frame, frames), the last second or so.
pub static PANEL_AUDIO: Mutex<(u64, VecDeque<Vec<u8>>)> = Mutex::new((0, VecDeque::new()));

/// The boards whose panel has a speaker the radio can play through.
pub fn has_speaker(board: &str) -> bool {
    matches!(board, "crow35" | "cyd28" | "cyd40")
}

pub fn play(data_dir: &Path) {
    let s = load(data_dir);
    let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    PLAYING.store(true, Ordering::Relaxed);
    TO_PANEL.store(s.output == "panel", Ordering::Relaxed);
    ERROR.lock().expect("radio").clear();
    std::thread::spawn(move || {
        while RUN.load(Ordering::Relaxed) == run {
            match stream(&s, run) {
                Ok(()) => break,
                Err(e) => {
                    tracing::warn!("radio: {e:#}");
                    *ERROR.lock().expect("radio") = format!("{e:#}");
                    std::thread::sleep(Duration::from_secs(3));
                }
            }
        }
        if RUN.load(Ordering::Relaxed) == run {
            PLAYING.store(false, Ordering::Relaxed);
        }
    });
}

pub fn stop() {
    RUN.fetch_add(1, Ordering::Relaxed);
    PLAYING.store(false, Ordering::Relaxed);
    TITLE.lock().expect("radio").clear();
}

/// Up or down a step (15 of 100), kept for next time.
pub fn nudge(data_dir: &Path, up: bool) -> u8 {
    let mut s = load(data_dir);
    s.volume = if up { (s.volume + 15).min(100) } else { s.volume.saturating_sub(15).max(5) };
    VOLUME.store(s.volume, Ordering::Relaxed);
    let _ = save(data_dir, &s);
    s.volume
}

fn gain() -> f32 {
    let v = VOLUME.load(Ordering::Relaxed).min(100) as f32 / 100.0;
    let v = v * v; // loudness follows the square, so the steps sound even
    if DUCK.load(Ordering::Relaxed) { v * 0.2 } else { v }
}

/// Strips Shoutcast's in-band metadata (every `metaint` bytes) from the stream, noting the title.
pub struct Icy {
    metaint: usize,
    left: usize,
    meta_left: usize,
    meta: Vec<u8>,
}

impl Icy {
    pub fn new(metaint: usize) -> Icy {
        Icy { metaint, left: metaint, meta_left: 0, meta: Vec::new() }
    }

    /// Audio bytes out of `buf`; titles go to `title`.
    pub fn feed(&mut self, mut buf: &[u8], audio: &mut Vec<u8>, title: &mut Option<String>) {
        if self.metaint == 0 {
            audio.extend_from_slice(buf);
            return;
        }
        while !buf.is_empty() {
            if self.meta_left > 0 {
                let n = self.meta_left.min(buf.len());
                self.meta.extend_from_slice(&buf[..n]);
                self.meta_left -= n;
                buf = &buf[n..];
                if self.meta_left == 0 {
                    let text = String::from_utf8_lossy(&self.meta).into_owned();
                    if let Some(t) = text.split("StreamTitle='").nth(1).and_then(|r| r.split("';").next()) {
                        *title = Some(t.trim().to_owned());
                    }
                    self.meta.clear();
                    self.left = self.metaint;
                }
            } else if self.left == 0 {
                self.meta_left = buf[0] as usize * 16;
                buf = &buf[1..];
                if self.meta_left == 0 {
                    self.left = self.metaint;
                }
            } else {
                let n = self.left.min(buf.len());
                audio.extend_from_slice(&buf[..n]);
                self.left -= n;
                buf = &buf[n..];
            }
        }
    }
}

/// G.711 μ-law, the panel stream's 8-bit samples.
pub fn mulaw(s: i16) -> u8 {
    const BIAS: i32 = 0x84;
    let mut v = s as i32;
    let sign = if v < 0 { 0x80 } else { 0 };
    if v < 0 {
        v = -v;
    }
    v = (v + BIAS).min(32635 + BIAS);
    let mut exp = 7;
    let mut mask = 0x4000;
    while exp > 0 && v & mask == 0 {
        exp -= 1;
        mask >>= 1;
    }
    let mant = (v >> (exp + 3)) & 0x0F;
    !(sign | (exp << 4) | mant) as u8
}

/// Mono at 16 kHz from interleaved PCM at any rate (linear interpolation; a little smoothing first).
pub struct Down {
    pos: f64,
    prev: f32,
    lp: f32,
}

impl Down {
    pub fn new() -> Down {
        Down { pos: 0.0, prev: 0.0, lp: 0.0 }
    }
    pub fn run(&mut self, pcm: &[i16], channels: usize, rate: u32, out: &mut Vec<i16>) {
        let step = rate as f64 / PANEL_RATE as f64;
        let frames = pcm.len() / channels.max(1);
        let a = (PANEL_RATE as f32 / rate as f32).min(1.0) * 0.9;
        let mut mono: Vec<f32> = Vec::with_capacity(frames);
        for f in 0..frames {
            let mut v = 0.0;
            for c in 0..channels {
                v += pcm[f * channels + c] as f32;
            }
            self.lp += a * (v / channels as f32 - self.lp);
            mono.push(self.lp);
        }
        while self.pos < frames as f64 {
            let i = self.pos.floor() as usize;
            let f = (self.pos - i as f64) as f32;
            let a = if i == 0 { self.prev } else { mono[i - 1] };
            let b = mono[i];
            out.push((a + (b - a) * f) as i16);
            self.pos += step;
        }
        self.pos -= frames as f64;
        if let Some(l) = mono.last() {
            self.prev = *l;
        }
    }
}

fn stream(s: &Settings, run: u64) -> Result<()> {
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(20)).build();
    let resp = agent.get(&s.url).set("Icy-MetaData", "1").set("User-Agent", "StarScreen (github.com/jade-on-mesh/StarScreen)").call()?;
    let metaint: usize = resp.header("icy-metaint").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    if let Some(ct) = resp.header("content-type") {
        if !ct.contains("mpeg") && !ct.contains("mp3") {
            bail!("the station sends {ct}, and StarScreen plays MP3 streams");
        }
    }
    tracing::info!("radio: playing {}", s.url);
    ERROR.lock().expect("radio").clear();
    let mut body = resp.into_reader();
    let mut icy = Icy::new(metaint);
    let mut dec = nanomp3_core::Decoder::new();
    let mut pcm = vec![0i16; nanomp3_core::MAX_SAMPLES_PER_FRAME];
    let mut mp3: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; 16384];
    let mut out: Option<crate::voiceaudio::Stream> = None;
    let mut down = Down::new();
    let mut mono: Vec<i16> = Vec::new();
    let (t0, mut sent) = (Instant::now(), 0u64);
    while RUN.load(Ordering::Relaxed) == run {
        let n = body.read(&mut buf)?;
        if n == 0 {
            bail!("the station stopped sending");
        }
        let mut title = None;
        icy.feed(&buf[..n], &mut mp3, &mut title);
        if let Some(t) = title {
            if !t.is_empty() {
                tracing::info!("radio: {t}");
            }
            *TITLE.lock().expect("radio") = t;
        }
        // Decode while there's enough for the decoder to see whole frames.
        let mut at = 0;
        while mp3.len() - at > 8192 {
            let (used, r) = dec.decode(&mp3[at..], &mut pcm);
            at += used.max(1);
            let Ok(info) = r else { continue };
            let ch = info.channels.num() as usize;
            let samples = &mut pcm[..info.samples_produced * ch];
            let g = gain();
            for v in samples.iter_mut() {
                *v = (*v as f32 * g) as i16;
            }
            if TO_PANEL.load(Ordering::Relaxed) {
                out = None;
                down.run(samples, ch, info.sample_rate, &mut mono);
                while mono.len() >= PANEL_FRAME {
                    let frame: Vec<u8> = mono.drain(..PANEL_FRAME).map(mulaw).collect();
                    let mut q = PANEL_AUDIO.lock().expect("radio");
                    q.1.push_back(frame);
                    while q.1.len() > 48 {
                        q.1.pop_front();
                        q.0 += 1;
                    }
                    drop(q);
                    // Real time, a third of a second ahead of the panel at most.
                    sent += PANEL_FRAME as u64;
                    let ahead = Duration::from_micros(sent * 1_000_000 / PANEL_RATE as u64).saturating_sub(t0.elapsed());
                    if ahead > Duration::from_millis(350) {
                        std::thread::sleep(ahead - Duration::from_millis(350));
                    }
                }
            } else {
                if out.as_ref().is_none_or(|o| o.rate != info.sample_rate || o.channels != ch as u16) {
                    out = Some(crate::voiceaudio::Stream::open(info.sample_rate, ch as u16)?);
                }
                if let Some(o) = &mut out {
                    o.write(samples)?;
                }
            }
        }
        mp3.drain(..at);
    }
    Ok(())
}

/// The panel stream's frames after `seq` (and the sequence number to ask from next time).
pub fn panel_frames(after: u64) -> (u64, Vec<Vec<u8>>) {
    let q = PANEL_AUDIO.lock().expect("radio");
    let end = q.0 + q.1.len() as u64;
    if !PLAYING.load(Ordering::Relaxed) || !TO_PANEL.load(Ordering::Relaxed) {
        return (end, Vec::new());
    }
    let from = after.max(q.0);
    // A panel that fell behind starts at the newest few, not a second late.
    let from = from.max(end.saturating_sub(8));
    (end, q.1.iter().skip((from - q.0) as usize).cloned().collect())
}

/// What the companion says before the station comes on.
pub const ANNOUNCE: &[&str] = &[
    "Now playing The People's Radio.",
    "Here's The People's Radio of Levski.",
    "Tuning in The People's Radio.",
    "The People's Radio, coming up.",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icy_metadata_comes_out_of_the_audio() {
        let mut stream = vec![1u8; 8];
        let meta = b"StreamTitle='Levski Nights';";
        let blocks = meta.len().div_ceil(16);
        stream.push(blocks as u8);
        stream.extend_from_slice(meta);
        stream.resize(9 + blocks * 16, 0);
        stream.extend_from_slice(&[2u8; 8]);
        stream.push(0);
        stream.extend_from_slice(&[3u8; 4]);
        let mut icy = Icy::new(8);
        let (mut audio, mut title) = (Vec::new(), None);
        for chunk in stream.chunks(5) {
            icy.feed(chunk, &mut audio, &mut title);
        }
        assert_eq!(title.as_deref(), Some("Levski Nights"));
        assert_eq!(audio, [[1u8; 8], [2u8; 8]].concat().into_iter().chain([3u8; 4]).collect::<Vec<_>>());
    }

    #[test]
    fn mulaw_and_downmix() {
        assert_eq!(mulaw(0), 0xFF);
        assert_eq!(mulaw(32767), 0x80);
        assert_eq!(mulaw(-32768), 0x00);
        let pcm: Vec<i16> = (0..4410).flat_map(|i| {
            let v = ((i as f32 * 2.0 * std::f32::consts::PI * 440.0 / 44100.0).sin() * 10000.0) as i16;
            [v, v]
        }).collect();
        let mut d = Down::new();
        let mut out = Vec::new();
        d.run(&pcm, 2, 44100, &mut out);
        assert!((out.len() as i32 - 1600).abs() <= 1, "{}", out.len());
        assert!(out.iter().any(|v| *v > 7000));
    }

    #[test]
    #[ignore] // needs /tmp/radio.bin, a few seconds of the station
    fn decodes_the_station() {
        let raw = std::fs::read("/tmp/radio.bin").unwrap();
        let mut icy = Icy::new(8192);
        let (mut mp3, mut title) = (Vec::new(), None);
        icy.feed(&raw, &mut mp3, &mut title);
        let mut dec = nanomp3_core::Decoder::new();
        let mut pcm = vec![0i16; nanomp3_core::MAX_SAMPLES_PER_FRAME];
        let (mut at, mut frames, mut rate) = (0, 0, 0);
        while mp3.len() - at > 2048 {
            let (used, r) = dec.decode(&mp3[at..], &mut pcm);
            at += used.max(1);
            if let Ok(i) = r {
                frames += 1;
                rate = i.sample_rate;
            }
        }
        println!("title {title:?}, {frames} frames at {rate} Hz");
        assert!(frames > 100 && rate == 44100);
    }
}
