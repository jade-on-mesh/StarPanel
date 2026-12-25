//! The bass shaker: a seat transducer (or any speaker) on an audio output of your choice, driven by
//! sound made here from telemetry. Only low frequencies (under about 80 Hz): a rumble that follows
//! the G you pull and the boost, a thump for every hit, a clunk as the gear moves and locks, the
//! quantum drive spooling, jumping and travelling, and a thump on touchdown as hard as you landed.
//! Windows only (waveOut, the same as the voice): elsewhere it stays quiet.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

pub const RATE: u32 = 22_050;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Config {
    #[serde(default)]
    pub enabled: bool,
    /// The output's name as Windows lists it; empty: the default output.
    #[serde(default)]
    pub device: String,
    /// 0..100 %.
    #[serde(default = "d75")]
    pub master: u8,
    #[serde(default = "d70")]
    pub thrust: u8,
    #[serde(default = "d90")]
    pub hits: u8,
    #[serde(default = "d50")]
    pub gear: u8,
    #[serde(default = "d80")]
    pub quantum: u8,
    #[serde(default = "d60")]
    pub touchdown: u8,
}

fn d75() -> u8 {
    75
}
fn d70() -> u8 {
    70
}
fn d90() -> u8 {
    90
}
fn d50() -> u8 {
    50
}
fn d80() -> u8 {
    80
}
fn d60() -> u8 {
    60
}

impl Default for Config {
    fn default() -> Self {
        Config { enabled: false, device: String::new(), master: 75, thrust: 70, hits: 90, gear: 50, quantum: 80, touchdown: 60 }
    }
}

fn file(d: &Path) -> PathBuf {
    d.join("shaker.json")
}

pub fn load(d: &Path) -> Config {
    std::fs::read(file(d)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(d: &Path, c: &Config) -> Result<()> {
    std::fs::write(file(d), serde_json::to_vec_pretty(c)?)?;
    *CONFIG.lock().expect("shaker") = c.clone();
    Ok(())
}

pub static CONFIG: LazyLock<Mutex<Config>> = LazyLock::new(|| Mutex::new(Config::default()));

// ---- The sound ----------------------------------------------------------------------------------

/// One shaped burst: a sine whose pitch slides from `f0` to `f1` while it fades in and out.
#[derive(Clone, Copy, Debug)]
pub struct Burst {
    pub amp: f32,
    pub f0: f32,
    pub f1: f32,
    /// Seconds.
    pub len: f32,
    /// Seconds to reach full strength (the rest fades out).
    pub attack: f32,
    pub delay: f32,
}

/// What the sound is doing now: a steady rumble, and bursts on top.
#[derive(Default)]
pub struct Synth {
    pub rumble: f32,
    pub rumble_hz: f32,
    pub bursts: VecDeque<(Burst, f32, f32)>, // the burst, its time so far, its phase
    phase: f32,
    noise: u32,
    lp: f32,
    level: f32,
}

impl Synth {
    pub fn add(&mut self, b: Burst) {
        if self.bursts.len() < 16 {
            self.bursts.push_back((b, -b.delay, 0.0));
        }
    }

    /// The next block of samples at `master` (0..1).
    pub fn render(&mut self, out: &mut [i16], master: f32) {
        let dt = 1.0 / RATE as f32;
        for s in out.iter_mut() {
            // The rumble eases toward its target, so changes don't click.
            self.level += (self.rumble - self.level) * 0.0015;
            let hz = self.rumble_hz.clamp(18.0, 70.0);
            self.phase = (self.phase + hz * dt) % 1.0;
            // A little low noise makes it feel like an engine, not a tone.
            self.noise = self.noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (self.noise >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0;
            self.lp += (n - self.lp) * 0.02;
            let mut v = self.level * ((self.phase * std::f32::consts::TAU).sin() * 0.7 + self.lp * 2.5);
            for (b, t, ph) in self.bursts.iter_mut() {
                *t += dt;
                if *t < 0.0 {
                    continue;
                }
                let x = (*t / b.len).min(1.0);
                let f = b.f0 + (b.f1 - b.f0) * x;
                *ph = (*ph + f * dt) % 1.0;
                let env = if *t < b.attack { *t / b.attack.max(0.001) } else { (1.0 - (*t - b.attack) / (b.len - b.attack).max(0.001)).max(0.0).powf(1.6) };
                v += b.amp * env * (*ph * std::f32::consts::TAU).sin();
            }
            self.bursts.retain(|(b, t, _)| *t < b.len);
            // Soft limit: loud moments squash rather than clip.
            let y = (v * master).tanh();
            *s = (y * 30_000.0) as i16;
        }
    }
}

pub static SYNTH: LazyLock<Mutex<Synth>> = LazyLock::new(|| Mutex::new(Synth { rumble_hz: 32.0, ..Default::default() }));

fn pct(v: u8) -> f32 {
    v.min(100) as f32 / 100.0
}

/// A hit felt in the seat: strength 0..1, scaled by the setting.
pub fn hit(strength: f32, gain: f32) -> Burst {
    Burst { amp: (0.35 + 0.65 * strength.clamp(0.0, 1.0)) * gain, f0: 55.0, f1: 30.0, len: 0.22, attack: 0.004, delay: 0.0 }
}

// ---- From telemetry -----------------------------------------------------------------------------

#[derive(Default)]
pub struct Shaker {
    hit_seq: Option<i32>,
    gear: Option<u8>,
    qt: Option<u8>,
    landed: Option<bool>,
    vsi_air: f32,
    started: bool,
}

impl Shaker {
    pub fn start(data_dir: &Path) -> Shaker {
        *CONFIG.lock().expect("shaker") = load(data_dir);
        Shaker::default()
    }

    /// Each tick: the rumble for now, and bursts for what just happened.
    pub fn tick(&mut self, snap: &Snapshot, _now: Instant) {
        let c = CONFIG.lock().expect("shaker").clone();
        if c.enabled && !self.started {
            self.started = true;
            output::start();
        }
        let f = |i: u16| match snap.get(i) {
            Value::F32(v) if v.is_finite() => Some(*v),
            _ => None,
        };
        let u8v = |i: u16| match snap.get(i) {
            Value::U8(v) => Some(*v),
            _ => None,
        };
        let in_ship = matches!(snap.get(id::VEH_PRESENT), Value::Bool(true)) && !matches!(snap.get(id::MENU_OPEN), Value::Bool(true));
        let mut synth = SYNTH.lock().expect("shaker synth");
        if !c.enabled || !in_ship {
            synth.rumble = 0.0;
            // Remember where things stand, so nothing fires when you sit back down.
            self.hit_seq = match snap.get(id::HIT_SEQ) {
                Value::I32(v) => Some(*v),
                _ => self.hit_seq,
            };
            self.gear = u8v(id::GEAR).or(self.gear);
            self.qt = u8v(id::QT_STATE).or(self.qt);
            self.landed = match snap.get(id::LANDED) {
                Value::Bool(b) => Some(*b),
                _ => self.landed,
            };
            return;
        }
        // Thrust: the G you pull and the boost, over a low idle while the engines run.
        let g = f(id::G_CUR).unwrap_or(0.0).abs();
        let boost = matches!(snap.get(id::BOOST_ENGAGED), Value::Bool(true));
        let landed = matches!(snap.get(id::LANDED), Value::Bool(true));
        let idle = if landed { 0.03 } else { 0.06 };
        let push = ((g - 0.3) / 5.0).clamp(0.0, 1.0) + if boost { 0.35 } else { 0.0 };
        let qt = u8v(id::QT_STATE);
        let travel_hum = if qt == Some(4) { 0.25 * pct(c.quantum) } else { 0.0 };
        synth.rumble = ((idle + push * 0.8) * pct(c.thrust)).max(travel_hum).min(1.0);
        synth.rumble_hz = if qt == Some(4) { 22.0 } else { 28.0 + g.min(6.0) * 5.0 + if boost { 8.0 } else { 0.0 } };

        // Hits.
        if let Value::I32(s) = snap.get(id::HIT_SEQ) {
            if let Some(p) = self.hit_seq {
                if *s > p {
                    let faces = match snap.get(id::HIT_FACES) {
                        Value::F32x4(v) => v.iter().cloned().fold(0.0f32, f32::max),
                        _ => 0.5,
                    };
                    for k in 0..(*s - p).min(3) {
                        let mut b = hit(faces, pct(c.hits));
                        b.delay = k as f32 * 0.07;
                        synth.add(b);
                    }
                }
            }
            self.hit_seq = Some(*s);
        }
        // Gear: a clunk as it starts to move, a heavier one as it locks.
        if let Some(gr) = u8v(id::GEAR) {
            if self.gear.is_some_and(|p| p != gr) {
                let lock = gr == 1 || gr == 3;
                synth.add(Burst { amp: (if lock { 0.8 } else { 0.5 }) * pct(c.gear), f0: 48.0, f1: 38.0, len: if lock { 0.16 } else { 0.1 }, attack: 0.003, delay: 0.0 });
                if lock {
                    synth.add(Burst { amp: 0.4 * pct(c.gear), f0: 40.0, f1: 32.0, len: 0.12, attack: 0.003, delay: 0.09 });
                }
            }
            self.gear = Some(gr);
        }
        // Quantum: rising as it aligns, a boom as it jumps.
        if let Some(q) = qt {
            if self.qt.is_some_and(|p| p != q) {
                match q {
                    3 => synth.add(Burst { amp: 0.45 * pct(c.quantum), f0: 18.0, f1: 45.0, len: 4.0, attack: 3.6, delay: 0.0 }),
                    4 => synth.add(Burst { amp: 1.0 * pct(c.quantum), f0: 34.0, f1: 20.0, len: 0.9, attack: 0.01, delay: 0.0 }),
                    5 => synth.add(Burst { amp: 0.6 * pct(c.quantum), f0: 26.0, f1: 40.0, len: 0.5, attack: 0.02, delay: 0.0 }),
                    _ => {}
                }
            }
            self.qt = Some(q);
        }
        // Touchdown: as hard as the descent was.
        if let Some(v) = f(id::VSI) {
            if !landed {
                self.vsi_air = v;
            }
        }
        if self.landed == Some(false) && landed {
            let hard = (self.vsi_air.abs() / 4.0).clamp(0.25, 1.0);
            synth.add(Burst { amp: hard * pct(c.touchdown), f0: 42.0, f1: 26.0, len: 0.3 + hard * 0.2, attack: 0.005, delay: 0.0 });
        }
        if let Value::Bool(b) = snap.get(id::LANDED) {
            self.landed = Some(*b);
        }
    }
}

/// The app's "Feel a test hit".
pub fn test_hit() {
    output::start();
    let c = CONFIG.lock().expect("shaker").clone();
    let mut s = SYNTH.lock().expect("shaker synth");
    s.add(hit(1.0, pct(c.hits).max(0.6)));
    s.add(Burst { amp: 0.6 * pct(c.gear).max(0.5), f0: 48.0, f1: 38.0, len: 0.16, attack: 0.003, delay: 0.5 });
    s.add(Burst { amp: 0.9 * pct(c.quantum).max(0.5), f0: 34.0, f1: 20.0, len: 0.9, attack: 0.01, delay: 1.0 });
}

// ---- The audio output ---------------------------------------------------------------------------

#[cfg(windows)]
pub mod output {
    use super::{CONFIG, RATE, SYNTH};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use windows_sys::Win32::Media::Audio::*;

    static RUNNING: AtomicBool = AtomicBool::new(false);
    /// Bumped when the output changes: the stream reopens on the new one.
    pub static GEN: AtomicU32 = AtomicU32::new(0);

    /// The audio outputs Windows lists, in its order.
    pub fn devices() -> Vec<String> {
        let mut v = Vec::new();
        unsafe {
            let n = waveOutGetNumDevs();
            for i in 0..n {
                let mut caps: WAVEOUTCAPSW = std::mem::zeroed();
                if waveOutGetDevCapsW(i as usize, &mut caps, std::mem::size_of::<WAVEOUTCAPSW>() as u32) == 0 {
                    let name = caps.szPname; // copied out of the packed struct
                    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                    v.push(String::from_utf16_lossy(&name[..end]));
                }
            }
        }
        v
    }

    pub fn start() {
        if RUNNING.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::Builder::new()
            .name("shaker".into())
            .spawn(|| loop {
                if let Err(e) = stream() {
                    tracing::warn!("bass shaker: {e:#}");
                    std::thread::sleep(std::time::Duration::from_secs(3));
                }
            })
            .ok();
    }

    const BLOCK: usize = 1024;
    const NBUF: usize = 4;

    fn stream() -> anyhow::Result<()> {
        let gen = GEN.load(Ordering::SeqCst);
        let want = CONFIG.lock().expect("shaker").device.clone();
        let id = devices().iter().position(|d| !want.is_empty() && d == &want).map(|i| i as u32).unwrap_or(WAVE_MAPPER);
        let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        let mut bufs = vec![vec![0i16; BLOCK]; NBUF];
        let mut hdrs: Vec<WAVEHDR> = (0..NBUF).map(|_| unsafe { std::mem::zeroed() }).collect();
        unsafe {
            let mut h: HWAVEOUT = std::ptr::null_mut();
            let r = waveOutOpen(&mut h, id, &f, 0, 0, CALLBACK_NULL);
            if r != 0 {
                anyhow::bail!("couldn't open the audio output (error {r})");
            }
            tracing::info!("bass shaker: playing to {}", if want.is_empty() { "the default output" } else { &want });
            const HDR: u32 = std::mem::size_of::<WAVEHDR>() as u32;
            for k in 0..NBUF {
                hdrs[k].lpData = bufs[k].as_mut_ptr() as *mut u8;
                hdrs[k].dwBufferLength = (BLOCK * 2) as u32;
                waveOutPrepareHeader(h, &mut hdrs[k], HDR);
                hdrs[k].dwFlags |= WHDR_DONE;
            }
            loop {
                let c = CONFIG.lock().expect("shaker").clone();
                if GEN.load(Ordering::SeqCst) != gen {
                    break;
                }
                let mut wrote = false;
                for k in 0..NBUF {
                    if hdrs[k].dwFlags & WHDR_DONE != 0 {
                        let master = if c.enabled || !SYNTH.lock().expect("shaker synth").bursts.is_empty() { c.master.min(100) as f32 / 100.0 } else { 0.0 };
                        SYNTH.lock().expect("shaker synth").render(&mut bufs[k], master);
                        hdrs[k].dwFlags &= !WHDR_DONE;
                        waveOutWrite(h, &mut hdrs[k], HDR);
                        wrote = true;
                    }
                }
                if !wrote {
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
            }
            waveOutReset(h);
            for k in 0..NBUF {
                waveOutUnprepareHeader(h, &mut hdrs[k], HDR);
            }
            waveOutClose(h);
        }
        Ok(())
    }
}

#[cfg(not(windows))]
pub mod output {
    pub static GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    pub fn devices() -> Vec<String> {
        Vec::new()
    }
    pub fn start() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(kv: &[(u16, Value)]) -> Snapshot {
        let mut s = Snapshot::empty();
        for (k, v) in kv {
            s.put(*k, v.clone());
        }
        s
    }

    #[test]
    fn events_become_bursts() {
        *CONFIG.lock().unwrap() = Config { enabled: true, ..Config::default() };
        let mut sh = Shaker::default();
        sh.started = true;
        let t = Instant::now();
        let base = [(id::VEH_PRESENT, Value::Bool(true)), (id::HIT_SEQ, Value::I32(3)), (id::GEAR, Value::U8(1)), (id::QT_STATE, Value::U8(2)), (id::LANDED, Value::Bool(false)), (id::VSI, Value::F32(-3.0))];
        sh.tick(&snap(&base), t);
        SYNTH.lock().unwrap().bursts.clear();
        let mut next = base.to_vec();
        next[1] = (id::HIT_SEQ, Value::I32(4));
        next[2] = (id::GEAR, Value::U8(2));
        next[3] = (id::QT_STATE, Value::U8(4));
        next[4] = (id::LANDED, Value::Bool(true));
        sh.tick(&snap(&next), t);
        // A hit, a gear clunk, the quantum boom and the touchdown.
        assert_eq!(SYNTH.lock().unwrap().bursts.len(), 4);
        let mut buf = vec![0i16; 4096];
        SYNTH.lock().unwrap().render(&mut buf, 0.8);
        assert!(buf.iter().any(|v| v.abs() > 3000));
        // Out of the ship: quiet rumble, nothing new fires.
        SYNTH.lock().unwrap().bursts.clear();
        sh.tick(&snap(&[(id::VEH_PRESENT, Value::Bool(false))]), t);
        assert_eq!(SYNTH.lock().unwrap().rumble, 0.0);
    }

    #[test]
    fn stays_in_the_bass() {
        // A burst at its highest pitch still crosses zero no faster than 80 Hz allows.
        let mut s = Synth::default();
        s.add(Burst { amp: 1.0, f0: 55.0, f1: 55.0, len: 0.5, attack: 0.01, delay: 0.0 });
        let mut buf = vec![0i16; RATE as usize / 2];
        s.render(&mut buf, 1.0);
        let crossings = buf.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count();
        assert!(crossings <= 80, "{crossings} zero crossings in half a second");
    }
}
