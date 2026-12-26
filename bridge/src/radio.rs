//! The radio: an internet (Shoutcast/Icecast, MP3 or AAC) station, The People's Radio of Levski by
//! default (stations.rs has the others), played through this PC's speakers or a panel's own speaker. "Computer, play the radio", "stop the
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
pub const DEFAULT_LOGO: &str = "https://thepeoplesradio.space/touch-ipad-ret.png";
/// The station's web player (an AIO radio player): it says what's playing with the station's own
/// picture for it ("tmp/images/the.people.s.radio.news.jpg"), the one its listeners see.
pub const DEFAULT_PLAYER: &str = "https://us7.streamingpulse.com/4232/";
pub const DEFAULT_PLAYER_CHANNEL: &str = "TPR";
/// Samples a second of the panel stream, and per AUDIO message (25 ms).
pub const PANEL_RATE: u32 = 16000;
const PANEL_FRAME: usize = 400;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub url: String,
    pub name: String,
    /// A picture to show when a track has no cover art of its own (the station's logo).
    pub logo: String,
    /// "windows" (this PC's sound output) or "panel" (the speaker of a panel that has one).
    pub output: String,
    pub volume: u8,
    /// The panels' waveform: "bars" (big bars, the last second or so) or "fine" (thin lines,
    /// zoomed out over the last few seconds).
    pub wave: String,
    /// The station's web player, for its pictures of each track (empty: none). Used only with
    /// the stream it was set for.
    pub player: String,
    pub player_channel: String,
    /// The station picked last (stations.rs's key, or "own" for the address above): what Play starts.
    pub station: String,
}

impl Settings {
    /// Whether the address is one you set yourself.
    pub fn has_own(&self) -> bool {
        self.url != DEFAULT_URL && !self.url.is_empty()
    }
    /// The station Play starts: the one picked last, else your own, else The People's Radio.
    pub fn current(&self) -> &'static str {
        match crate::stations::by_key(&self.station) {
            Some(s) => s.key,
            None if self.has_own() => crate::stations::OWN,
            None => crate::stations::STATIONS[0].key,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            url: DEFAULT_URL.into(),
            name: DEFAULT_NAME.into(),
            logo: DEFAULT_LOGO.into(),
            output: "windows".into(),
            volume: 60,
            wave: "bars".into(),
            player: DEFAULT_PLAYER.into(),
            player_channel: DEFAULT_PLAYER_CHANNEL.into(),
            station: String::new(),
        }
    }
}

/// The waveform style for the panels (from radio.json): true for the fine one.
pub static WAVE_FINE: AtomicBool = AtomicBool::new(false);
/// The equaliser instead of a waveform (radio.json's wave "eq").
pub static WAVE_EQ: AtomicBool = AtomicBool::new(false);

/// The panels' style number for the radio page: 0 bars, 1 fine, 2 the 32-band equaliser.
pub fn wave_style() -> u8 {
    if WAVE_EQ.load(Ordering::Relaxed) { 2 } else { WAVE_FINE.load(Ordering::Relaxed) as u8 }
}

fn settings_file(data_dir: &Path) -> PathBuf {
    data_dir.join("radio.json")
}

pub fn load(data_dir: &Path) -> Settings {
    let s = load_file(data_dir);
    WAVE_FINE.store(s.wave == "fine", Ordering::Relaxed);
    WAVE_EQ.store(s.wave == "eq", Ordering::Relaxed);
    s
}

fn load_file(data_dir: &Path) -> Settings {
    let s: Settings = std::fs::read(settings_file(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    VOLUME.store(s.volume.min(100), Ordering::Relaxed);
    AT.store(crate::stations::place(s.current()), Ordering::Relaxed);
    HAS_OWN.store(s.has_own(), Ordering::Relaxed);
    s
}

pub fn save(data_dir: &Path, s: &Settings) -> Result<()> {
    AT.store(crate::stations::place(s.current()), Ordering::Relaxed);
    HAS_OWN.store(s.has_own(), Ordering::Relaxed);
    WAVE_FINE.store(s.wave == "fine", Ordering::Relaxed);
    WAVE_EQ.store(s.wave == "eq", Ordering::Relaxed);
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

/// The station's name as it gives it (icy-name), else the settings'.
pub static STATION: Mutex<String> = Mutex::new(String::new());

/// The radio's sound in 25 ms bars, each with when it reaches the speakers: (bar, level 0-63,
/// low/mid/high levels 0-63, at).
static LEVELS: Mutex<VecDeque<(u64, u8, [u8; 3], Instant)>> = Mutex::new(VecDeque::new());
/// The 32 equaliser bands (0-63) of each bar, by bar number, while the equaliser is shown.
static EQ: Mutex<VecDeque<(u64, [u8; EQ_BANDS])>> = Mutex::new(VecDeque::new());
pub const EQ_BANDS: usize = 32;
const FFT_N: usize = 1024;
const BAR_SAMPLES_MS: u64 = 25;
static WAVE_EPOCH: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

/// What a bar adds up as it comes in: all of the sound, and its lows, mids and highs (split by
/// two simple filters, at about 200 Hz and 2.5 kHz, as a DJ deck's three-band waveform shows).
#[derive(Default)]
struct Acc {
    n: usize,
    all: f64,
    band: [f64; 3],
    lp_lo: f64,
    lp_hi: f64,
    /// The last FFT_N samples (mono), for the equaliser.
    hist: Vec<f32>,
    hist_at: usize,
}

/// An in-place radix-2 FFT (re, im), n a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (i + k, i + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let nc = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nc;
            }
        }
        len <<= 1;
    }
}

/// The 32 bands of the last FFT_N samples: log-spaced from 40 Hz to 16 kHz, each in dB from -54
/// (nothing) to 0 (full scale) as 0-63.
fn eq_bands(hist: &[f32], at: usize, rate: u32) -> [u8; EQ_BANDS] {
    let n = FFT_N;
    let mut re = vec![0f32; n];
    let mut im = vec![0f32; n];
    for i in 0..n {
        let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos();
        re[i] = hist[(at + i) % n] / 32768.0 * w;
    }
    fft(&mut re, &mut im);
    let bin_hz = rate as f32 / n as f32;
    let mut out = [0u8; EQ_BANDS];
    let (lo, hi) = (40f32, 16000f32.min(rate as f32 / 2.0 - bin_hz));
    for (k, o) in out.iter_mut().enumerate() {
        let f0 = lo * (hi / lo).powf(k as f32 / EQ_BANDS as f32);
        let f1 = lo * (hi / lo).powf((k + 1) as f32 / EQ_BANDS as f32);
        let (b0, b1) = ((f0 / bin_hz) as usize, ((f1 / bin_hz) as usize).max((f0 / bin_hz) as usize + 1));
        let mut p = 0f32;
        for b in b0.max(1)..b1.min(n / 2) {
            p += re[b] * re[b] + im[b] * im[b];
        }
        // A full-scale sine in one band reads 0 dB (the window halves its height; n/4 its sum).
        let db = 10.0 * (p / ((n as f32 / 4.0) * (n as f32 / 4.0)) + 1e-12).log10();
        *o = (((db + 54.0) / 54.0).clamp(0.0, 1.0) * 63.0) as u8;
    }
    out
}

/// A band's level for the panels: square-rooted like the main level, `k` evening out how loud
/// each band usually is in music.
fn band_level(e: f64, n: usize, k: f64) -> u8 {
    let rms = (e / n.max(1) as f64).sqrt() / 32768.0;
    ((rms * k).sqrt().min(1.0) * 63.0) as u8
}

/// Notes the bars of `pcm` (interleaved) that will be heard `delay` from now.
fn note_levels(pcm: &[i16], channels: usize, rate: u32, delay: Duration, bars: &mut u64, acc: &mut Acc) {
    let per_bar = (rate as u64 * BAR_SAMPLES_MS / 1000) as usize;
    let ch = channels.max(1);
    let frames = pcm.len() / ch;
    let now = Instant::now();
    let (a_lo, a_hi) = {
        let dt = 1.0 / rate.max(1) as f64;
        let a = |fc: f64| dt / (dt + 1.0 / (2.0 * std::f64::consts::PI * fc));
        (a(200.0), a(2500.0))
    };
    let mut q = LEVELS.lock().expect("radio levels");
    for f in 0..frames {
        let v = pcm[f * ch] as f64;
        // Both channels for the bands (mono), the first for the level as before.
        let m = pcm[f * ch..f * ch + ch].iter().map(|&x| x as f64).sum::<f64>() / ch as f64;
        if acc.hist.len() != FFT_N {
            acc.hist = vec![0.0; FFT_N];
            acc.hist_at = 0;
        }
        acc.hist[acc.hist_at] = m as f32;
        acc.hist_at = (acc.hist_at + 1) % FFT_N;
        acc.lp_lo += a_lo * (m - acc.lp_lo);
        acc.lp_hi += a_hi * (m - acc.lp_hi);
        let (lo, mid, hi) = (acc.lp_lo, acc.lp_hi - acc.lp_lo, m - acc.lp_hi);
        acc.all += v * v;
        acc.band[0] += lo * lo;
        acc.band[1] += mid * mid;
        acc.band[2] += hi * hi;
        acc.n += 1;
        if acc.n >= per_bar {
            let rms = (acc.all / acc.n as f64).sqrt() / 32768.0;
            // Music sits loud: a gentle curve so the quiet parts still move.
            let lvl = ((rms * 2.2).sqrt().min(1.0) * 63.0) as u8;
            // Weighted alike, as the ear hears them (highs a little up: they're thin in music), so the
            // lows lead on a kick and the highs only show through on hats and cymbals.
            let bands = [band_level(acc.band[0], acc.n, 2.2), band_level(acc.band[1], acc.n, 2.2), band_level(acc.band[2], acc.n, 4.4)];
            let at = now + delay.saturating_sub(Duration::from_micros(((frames - f) as u64) * 1_000_000 / rate as u64));
            // Bars are numbered by when they're heard (25 ms steps since StarScreen started), so the
            // count only ever runs forward with the clock, across stops and starts: the panels
            // keep the timeline they set at the first bar, and a radio started again showed none.
            let b = (at.saturating_duration_since(*WAVE_EPOCH).as_millis() as u64 / BAR_SAMPLES_MS).max(*bars);
            q.push_back((b, lvl, bands, at));
            if WAVE_EQ.load(Ordering::Relaxed) {
                let mut e = EQ.lock().expect("radio eq");
                e.push_back((b, eq_bands(&acc.hist, acc.hist_at, rate)));
                while e.len() > 400 {
                    e.pop_front();
                }
            }
            *bars = b + 1;
            acc.n = 0;
            acc.all = 0.0;
            acc.band = [0.0; 3];
        }
    }
    while q.len() > 400 {
        q.pop_front();
    }
}

/// For the panels: (ms into the radio's bars at the speakers now, "<bar>,<levels from it>",
/// "<bar>,<low mid high for each of the next 18 bars>").
pub fn wave_now() -> Option<(i32, String, String)> {
    if !PLAYING.load(Ordering::Relaxed) {
        return None;
    }
    let now = Instant::now();
    let q = LEVELS.lock().ok()?;
    let at = q.iter().rposition(|(_, _, _, t)| *t <= now)?;
    let (bar, _, _, t) = q[at];
    let ms = bar * BAR_SAMPLES_MS + now.duration_since(t).as_millis().min(BAR_SAMPLES_MS as u128) as u64;
    let levels: String = q.iter().skip(at).take(48).map(|(_, l, _, _)| (b'0' + l.min(&63)) as char).collect();
    let bands: String = q.iter().skip(at).take(18).flat_map(|(_, _, b, _)| b.map(|x| (b'0' + x.min(63)) as char)).collect();
    Some((ms as i32, format!("{bar},{levels}"), format!("{bar},{bands}")))
}

/// For the panels: the 32 equaliser bands at the speakers now ('0'-'o' each), when shown.
pub fn eq_now() -> Option<String> {
    if !PLAYING.load(Ordering::Relaxed) || !WAVE_EQ.load(Ordering::Relaxed) {
        return None;
    }
    let now = Instant::now();
    let bar = {
        let q = LEVELS.lock().ok()?;
        let at = q.iter().rposition(|(_, _, _, t)| *t <= now)?;
        q[at].0
    };
    let e = EQ.lock().ok()?;
    let (_, v) = e.iter().rev().find(|(b, _)| *b <= bar)?;
    Some(v.iter().map(|x| (b'0' + x.min(&63)) as char).collect())
}

/// The cover art for the track playing (picture kind 6), when found.
pub static ART: Mutex<Option<std::sync::Arc<crate::planet::PlanetTex>>> = Mutex::new(None);
static ART_REV: AtomicU64 = AtomicU64::new(0);
const ART_SIZE: usize = 160;

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().map(str::to_owned).collect()
}

/// Half the words of `want` in `got`, at least.
fn fits(want: &str, got: &str) -> bool {
    let w = words(want);
    let g = words(got);
    !w.is_empty() && w.iter().filter(|x| g.contains(x)).count() * 2 >= w.len()
}

/// The station's own programme ("The People's Radio - SpaceWeather"): its artist is the station.
fn station_segment(title: &str, station: &str) -> bool {
    title.split_once(" - ").is_some_and(|(artist, _)| {
        let a = words(artist);
        let st = words(station);
        a.len() >= 2 && a.iter().all(|w| st.contains(w))
    })
}

/// "Artist - Title": its album cover from Apple's public search, only when artist and title both match.
fn itunes_art(agent: &ureq::Agent, title: &str) -> Option<String> {
    let (artist, track) = title.split_once(" - ")?;
    let r: serde_json::Value = agent
        .get("https://itunes.apple.com/search")
        .query("term", &format!("{artist} {track}"))
        .query("entity", "song")
        .query("limit", "5")
        .call()
        .ok()?
        .into_json()
        .ok()?;
    r["results"].as_array()?.iter().find_map(|x| {
        let (a, t) = (x["artistName"].as_str()?, x["trackName"].as_str()?);
        (fits(artist, a) && fits(track, t)).then(|| x["artworkUrl100"].as_str().map(|u| u.replace("100x100bb", "300x300bb")))?
    })
}

fn picture(agent: &ureq::Agent, url: &str) -> Option<crate::planet::PlanetTex> {
    let mut bytes = Vec::new();
    agent.get(url).call().ok()?.into_reader().take(4_000_000).read_to_end(&mut bytes).ok()?;
    decode_art(&bytes)
}

/// The middle square of a picture, `n` pixels across, each the average of those it stands for.
pub fn square(px: &[u16], w: usize, h: usize, n: usize) -> Vec<u16> {
    let side = w.min(h);
    let (x0, y0) = ((w - side) / 2, (h - side) / 2);
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n {
        let (ya, yb) = (y * side / n, ((y + 1) * side / n).max(y * side / n + 1));
        for x in 0..n {
            let (xa, xb) = (x * side / n, ((x + 1) * side / n).max(x * side / n + 1));
            let (mut r, mut g, mut b, mut c) = (0u32, 0u32, 0u32, 0u32);
            for sy in ya..yb {
                for p in &px[(y0 + sy) * w + x0 + xa..(y0 + sy) * w + x0 + xb] {
                    r += u32::from(p >> 11);
                    g += u32::from(p >> 5 & 63);
                    b += u32::from(p & 31);
                    c += 1;
                }
            }
            out.push((((r + c / 2) / c) << 11 | ((g + c / 2) / c) << 5 | ((b + c / 2) / c)) as u16);
        }
    }
    out
}

pub fn decode_art(bytes: &[u8]) -> Option<crate::planet::PlanetTex> {
    let (w, h, px) = crate::placepics::to_rgb565(bytes).ok()?;
    // Square, the middle of it, ART_SIZE across.
    let (w, h) = (w as usize, h as usize);
    let out = square(&px, w, h, ART_SIZE);
    // Numbered on from the clock, not from 1: a panel that kept a cover from before StarScreen
    // restarted must never take a new cover's number for the old one (it showed the wrong cover).
    static BASE: std::sync::LazyLock<u64> = std::sync::LazyLock::new(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_secs() % 1_000_000_000)
    });
    let rev = (*BASE + ART_REV.fetch_add(1, Ordering::Relaxed) + 1) as i32;
    Some(crate::planet::PlanetTex { kind: 6, rev, w: ART_SIZE as u16, h: ART_SIZE as u16, lat0: 0.0, lon0: 0.0, dlat: 0.0, dlon: 0.0, px: std::sync::Arc::new(out) })
}

/// The Shoutcast 2 server behind a stream address: "https://host/ssl/7058" (a TLS proxy in front of
/// port 7058) or "http://host:8000/stream" -> "http://host:PORT".
pub fn dnas_base(url: &str) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let (hostport, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = hostport.split(':').next()?;
    if let Some(port) = path.strip_prefix("ssl/").and_then(|p| p.split('/').next()).filter(|p| p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty()) {
        return Some(format!("http://{host}:{port}"));
    }
    hostport.contains(':').then(|| format!("http://{hostport}"))
}

/// The station's web player's picture for the track playing: its "image" when the artist and
/// title are the ones playing and it isn't the player's stand-in (default.jpg).
fn player_art(agent: &ureq::Agent, player: &str, channel: &str, title: &str) -> Option<crate::planet::PlanetTex> {
    let base = if player.ends_with('/') { player.to_owned() } else { format!("{player}/") };
    let r: serde_json::Value = agent.get(&base).query("c", channel).call().ok()?.into_json().ok()?;
    let url = player_image(&r, title)?;
    picture(agent, &format!("{base}{url}"))
}

/// The image path the player's answer gives for `title` ("Artist - Title"), if it's a real one.
fn player_image(r: &serde_json::Value, title: &str) -> Option<String> {
    let (artist, track) = (r["artist"].as_str()?, r["title"].as_str()?);
    if words(&format!("{artist} - {track}")) != words(title) {
        return None;
    }
    let img = r["image"].as_str()?.trim_start_matches('/');
    let file = img.rsplit('/').next().unwrap_or(img);
    (!img.is_empty() && !img.starts_with("http") && !file.starts_with("default.")).then(|| img.to_owned())
}

/// The cover the station itself sends for the track playing (Shoutcast 2's /playingart), if any.
fn station_art(agent: &ureq::Agent, base: &str, which: &str) -> Option<crate::planet::PlanetTex> {
    let r = agent.get(&format!("{base}/{which}")).query("sid", "1").call().ok()?;
    if !r.content_type().starts_with("image/") && r.header("content-length").is_some_and(|l| l.trim() == "0") {
        return None;
    }
    let mut bytes = Vec::new();
    r.into_reader().take(4_000_000).read_to_end(&mut bytes).ok()?;
    if bytes.len() < 64 {
        return None;
    }
    decode_art(&bytes)
}

/// Finds the art for each new title (in the background): the station's own cover for the track,
/// else the album's from Apple's search, else the station's logo.
fn art_for(title: String, s: &Settings, run: u64) {
    let built_in = crate::stations::by_key(&s.station).map(|b| b.logo);
    let (logo, url) = (s.logo.clone(), s.url.clone());
    // The web player goes with the stream it was set for (the default station's, unless changed).
    let player = (!s.player.is_empty() && (s.url == DEFAULT_URL || s.player != DEFAULT_PLAYER)).then(|| (s.player.clone(), s.player_channel.clone()));
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(8)).timeout_read(Duration::from_secs(15)).build();
        let base = dnas_base(&url);
        // The station's own picture for the track: its web player's, else the stream server's.
        // Both can come a moment after the title (the player looks every few seconds): look three times.
        let mut pic = None;
        if player.is_some() || base.is_some() {
            for wait in [1500u64, 6000, 8000] {
                std::thread::sleep(Duration::from_millis(wait));
                if *TITLE.lock().expect("radio") != title || RUN.load(Ordering::Relaxed) != run {
                    return;
                }
                pic = player.as_ref().and_then(|(p, c)| player_art(&agent, p, c, &title)).or_else(|| base.as_ref().and_then(|b| station_art(&agent, b, "playingart")));
                if pic.is_some() {
                    break;
                }
            }
        }
        // A cover of the song comes before any picture of the station's, which is only for when
        // there's no cover (Jade's call, 2026-12-26).
        let pic = pic
            .or_else(|| {
                // The station's own shows have no album: their picture is the station's.
                let own = station_segment(&title, &STATION.lock().expect("radio"));
                (!own).then(|| itunes_art(&agent, &title).and_then(|u| picture(&agent, &u))).flatten()
            })
            .or_else(|| built_in.and_then(decode_art))
            .or_else(|| base.as_deref().and_then(|b| station_art(&agent, b, "streamart")))
            .or_else(|| (!logo.is_empty()).then(|| picture(&agent, &logo)).flatten());
        // Still the same track?
        if *TITLE.lock().expect("radio") == title && RUN.load(Ordering::Relaxed) == run {
            *ART.lock().expect("radio art") = pic.map(std::sync::Arc::new);
        }
    });
}

/// The boards whose panel has a speaker the radio can play through.
pub fn has_speaker(board: &str) -> bool {
    matches!(board, "crow35" | "cyd28" | "cyd40")
}

/// For the panels' row of logos: the station picked, by its place in the list, and whether you
/// have one of your own on it.
pub static AT: AtomicU8 = AtomicU8::new(0);
pub static HAS_OWN: AtomicBool = AtomicBool::new(false);

/// Plays the station picked last.
pub fn play(data_dir: &Path) {
    let key = load(data_dir).current();
    play_station(data_dir, key);
}

/// "Play the radio": The People's Radio, or the station you set yourself in its place.
pub fn play_default(data_dir: &Path) {
    let own = load(data_dir).has_own();
    play_station(data_dir, if own { crate::stations::OWN } else { crate::stations::STATIONS[0].key });
}

/// Plays a station by its key, and keeps it as the one Play starts.
pub fn play_station(data_dir: &Path, key: &str) {
    AT.store(crate::stations::place(key), Ordering::Relaxed);
    let mut s = load(data_dir);
    if s.station != key {
        s.station = key.to_owned();
        let _ = save(data_dir, &s);
    }
    let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    let logo = match crate::stations::by_key(key) {
        Some(b) => {
            s.url = b.url.into();
            s.name = b.name.into();
            decode_art(b.logo)
        }
        None => {
            // Your own station: no logo of ours for it.
            if s.name == DEFAULT_NAME {
                s.name = String::new();
            }
            if s.logo == DEFAULT_LOGO {
                s.logo = String::new();
            }
            None
        }
    };
    // Nothing of the station before stays up while this one tunes in.
    TITLE.lock().expect("radio").clear();
    *STATION.lock().expect("radio") = s.name.clone();
    *ART.lock().expect("radio art") = logo.map(std::sync::Arc::new);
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
    *ART.lock().expect("radio art") = None;
}

/// Up or down a step (15 of 100), kept for next time.
/// The People's Radio's request desk (the same one its Twitch !play uses).
const REQUEST_URL: &str = "https://thepeoplesradio.space/peoples_embed/StationOps/twitchrequest.php";

/// Sends a song request to The People's Radio under the player's name; returns what the station
/// answered, cleaned up to say aloud.
pub fn request(song: &str, user: &str) -> Result<String> {
    // Short enough to say.
    request_full(song, user).map(|(r, _)| if r.chars().count() > 200 { format!("{}…", r.chars().take(200).collect::<String>()) } else { r })
}

/// How a song request went, for the companion to tell in her own words.
#[derive(Clone, Debug)]
pub struct Outcome {
    /// The station took it.
    pub queued: bool,
    /// What was asked for (the pilot's words).
    pub asked: String,
    /// What went in: "The Prodigy - Voodoo People (Jetfire Remix)" when StarScreen picked from the
    /// station's list, else what was asked for.
    pub song: String,
    /// The station's own answer, cleaned up.
    pub reply: String,
}

pub fn request_outcome(song: &str, user: &str) -> Result<Outcome> {
    let (reply, used) = request_full(song, user)?;
    let r = reply.to_lowercase();
    let queued = !not_found(&reply) && (r.contains("submitted") || r.contains("queued") || r.contains("added to"));
    Ok(Outcome { queued, asked: song.trim().to_owned(), song: used, reply })
}

/// The station's answer, and the song that answer is about.
fn request_full(song: &str, user: &str) -> Result<(String, String)> {
    let used = song.trim().to_owned();
    request_full_inner(song, user).map(|(r, u)| (r, u.unwrap_or(used)))
}

fn request_full_inner(song: &str, user: &str) -> Result<(String, Option<String>)> {
    let first = request_once(song, user)?;
    // Just an artist: the station lists some of their songs. Ask for one of those, and only a
    // song (not a fun fact, a station ID or an advert).
    let choices = song_choices(&first);
    if !choices.is_empty() {
        let pick = &choices[(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) as usize) % choices.len()];
        // The station searches song titles: ask for the title, then the whole "Artist - Title".
        if let Some((_, title)) = pick.split_once(" - ") {
            let r = request_once(title.trim(), user)?;
            if !not_found(&r) && song_choices(&r).is_empty() {
                return Ok((r, Some(pick.clone())));
            }
        }
        return request_once(pick, user).map(|r| (r, Some(pick.clone())));
    }
    if first.to_lowercase().starts_with("ambiguous") {
        return Ok((format!("The People's Radio found nothing but station extras for {}; try a song title.", song.trim()), None));
    }
    if !not_found(&first) {
        return Ok((first, None));
    }
    // "The Prodigy": the station's search may only know "Prodigy".
    let t = song.trim();
    if let Some(rest) = t.strip_prefix("the ").or_else(|| t.strip_prefix("The ")).or_else(|| t.strip_prefix("THE ")) {
        if !rest.trim().is_empty() {
            return request_full_inner(rest, user);
        }
    }
    // Speech often runs a name together ("subfocus" for Sub Focus): try it as two words.
    for v in split_tries(song) {
        let r = request_once(&v, user)?;
        if !not_found(&r) {
            return Ok((r, Some(v.clone())));
        }
    }
    Ok((format!("The People's Radio couldn't find {}.", song.trim()), None))
}

/// The songs in the station's "Ambiguous input. Did you mean one of the following? A -OR- B -OR- C"
/// answer, leaving out what isn't music.
fn song_choices(reply: &str) -> Vec<String> {
    let Some(i) = reply.find("Did you mean") else { return Vec::new() };
    let rest = &reply[i..];
    let Some(q) = rest.find('?') else { return Vec::new() };
    rest[q + 1..]
        .split("-OR-")
        .map(|c| c.trim().trim_end_matches(['.', '?']).trim().to_owned())
        .filter(|c| !c.is_empty() && is_song(c))
        .collect()
}

/// Not a song: the station's own spots.
fn is_song(title: &str) -> bool {
    let t = title.to_lowercase();
    !["fun fact", "station id", "commercial", "advert", "promo", "news", "jingle", "sweeper", "deep dive", "hottest mix", "interview", "shout out", "shoutout"]
        .iter()
        .any(|w| t.contains(w))
}

fn not_found(reply: &str) -> bool {
    let r = reply.to_lowercase();
    r.contains("not found") || r.contains("no match") || r.contains("couldn't find")
}

/// A single long word split in two, the likeliest first ("subfocus" → "sub focus", …); at most three.
fn split_tries(song: &str) -> Vec<String> {
    let w = song.trim();
    if w.contains(char::is_whitespace) || w.chars().count() < 7 || !w.chars().all(char::is_alphanumeric) {
        return Vec::new();
    }
    let c: Vec<char> = w.chars().collect();
    let vowel = |ch: char| "aeiouy".contains(ch.to_ascii_lowercase());
    // Splits between a vowel and a consonant read most like two words.
    let mut at: Vec<usize> = (3..=c.len() - 3).collect();
    at.sort_by_key(|&i| (u8::from(!(vowel(c[i - 1]) != vowel(c[i]))), (i as i64 - c.len() as i64 / 2).abs()));
    at.into_iter().take(3).map(|i| format!("{} {}", c[..i].iter().collect::<String>(), c[i..].iter().collect::<String>())).collect()
}

fn request_once(song: &str, user: &str) -> Result<String> {
    let r = request_once_inner(song, user);
    match &r {
        Ok(a) => tracing::info!("radio request: asked for \"{song}\", the station said: {}", a.chars().take(300).collect::<String>()),
        Err(e) => tracing::info!("radio request: asked for \"{song}\": {e:#}"),
    }
    r
}

fn request_once_inner(song: &str, user: &str) -> Result<String> {
    let song: String = song.chars().filter(|c| !c.is_control()).take(120).collect();
    let song = song.trim();
    if song.is_empty() {
        anyhow::bail!("say what to play");
    }
    let user: String = user.chars().filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' ')).take(40).collect();
    let user = if user.trim().is_empty() { "StarScreen listener".to_owned() } else { user.trim().to_owned() };
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(20))
        .user_agent(concat!("StarScreen/", env!("CARGO_PKG_VERSION")))
        .build();
    // The station's web host checks for a browser first: it answers with a script that sets a
    // "humans_…" cookie and reloads. StarScreen sets that cookie and asks again, as a browser
    // would, and keeps it for the next request.
    for attempt in 0..2 {
        let mut req = agent.get(REQUEST_URL).query("input", song).query("username", &user);
        if let Some(c) = HOST_COOKIE.lock().expect("radio cookie").clone() {
            req = req.set("Cookie", &c);
        }
        let mut body = String::new();
        let (ok, code) = match req.call() {
            Ok(r) => {
                r.into_reader().take(4000).read_to_string(&mut body)?;
                (true, 200)
            }
            Err(ureq::Error::Status(code, r)) => {
                let _ = r.into_reader().take(4000).read_to_string(&mut body);
                (false, code)
            }
            Err(e) => anyhow::bail!("couldn't reach the station ({})", e.kind()),
        };
        if let Some(c) = host_check_cookie(&body) {
            *HOST_COOKIE.lock().expect("radio cookie") = Some(c);
            if attempt == 0 {
                continue;
            }
            anyhow::bail!("the station's website is checking for a browser and didn't let StarScreen through");
        }
        let why = clean_reply(&body);
        if ok {
            return Ok(why);
        }
        if why == "Request sent to The People's Radio." {
            anyhow::bail!("{}", refusal(code))
        }
        anyhow::bail!("{why}")
    }
    anyhow::bail!("the station didn't answer")
}

static HOST_COOKIE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The cookie a web host's browser check sets: `document.cookie = "humans_21909=1"` gives
/// "humans_21909=1".
fn host_check_cookie(body: &str) -> Option<String> {
    let i = body.find("document.cookie")?;
    let rest = &body[i..];
    let q = rest.find('"')? + 1;
    let end = rest[q..].find('"')? + q;
    let c = rest[q..end].split(';').next()?.trim();
    let (k, v) = c.split_once('=')?;
    (!k.is_empty() && k.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') && v.chars().all(|ch| ch.is_ascii_alphanumeric())).then(|| c.to_owned())
}

/// What a refusal with no message of its own means.
fn refusal(code: u16) -> &'static str {
    match code {
        409 => "it's already asked for, or asked for too recently",
        404 => "it couldn't find that song",
        429 => "too many requests just now; try again in a minute",
        _ => "the station said no",
    }
}

/// The station's answer without markup, one line, short enough to say.
fn clean_reply(body: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in body.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out.replace("&amp;", "&").replace("&#39;", "'").replace("&quot;", "\"");
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() || out.contains("Error Connecting To WebProxy Service") {
        "Request sent to The People's Radio.".into()
    } else {
        out.chars().take(1500).collect()
    }
}

/// The next waveform style (tapped on a panel): bars, fine, equaliser, bars...
pub fn next_wave(data_dir: &Path) -> String {
    let mut s = load(data_dir);
    s.wave = match s.wave.as_str() {
        "bars" | "" => "fine",
        "fine" => "eq",
        _ => "bars",
    }
    .into();
    let _ = save(data_dir, &s);
    s.wave
}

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

/// The stream's decoder: MP3, or AAC in ADTS frames (plain AAC and AAC+, which HCN sends).
enum Kind {
    Mp3(Box<nanomp3_core::Decoder>, Vec<i16>),
    Aac(Box<rusty_aac::AacDecoder>),
}

struct Dec {
    kind: Kind,
    channels: usize,
    rate: u32,
}

impl Dec {
    fn new(aac: bool) -> Dec {
        let kind = if aac { Kind::Aac(Box::new(rusty_aac::AacDecoder::new())) } else { Kind::Mp3(Box::new(nanomp3_core::Decoder::new()), vec![0i16; nanomp3_core::MAX_SAMPLES_PER_FRAME]) };
        Dec { kind, channels: 2, rate: 44100 }
    }

    /// The next frame of `b` into `pcm` (interleaved; empty when those bytes held no sound): the
    /// bytes used, or none until more of the stream is in.
    fn next(&mut self, b: &[u8], pcm: &mut Vec<i16>) -> Option<usize> {
        pcm.clear();
        match &mut self.kind {
            Kind::Mp3(d, buf) => {
                // Enough for the decoder to see whole frames.
                if b.len() <= 8192 {
                    return None;
                }
                let (used, r) = d.decode(b, buf);
                if let Ok(i) = r {
                    self.channels = i.channels.num() as usize;
                    self.rate = i.sample_rate;
                    pcm.extend_from_slice(&buf[..i.samples_produced * self.channels]);
                }
                Some(used.max(1))
            }
            Kind::Aac(d) => {
                // A stream starts anywhere in a frame: a frame is one that the next one follows.
                if b.len() < 9 {
                    return None;
                }
                let Some(len) = rusty_aac::parse_adts(b).ok().map(|h| h.frame_length).filter(|&l| l > 7) else {
                    return Some(1 + b[1..].iter().position(|&x| x == 0xFF).unwrap_or(b.len() - 1));
                };
                if b.len() < len + 2 {
                    return None;
                }
                if b[len] != 0xFF || b[len + 1] & 0xF6 != 0xF0 {
                    return Some(1);
                }
                match d.decode(&b[..len], None) {
                    Ok(f) if f.channels > 0 => {
                        self.channels = f.channels as usize;
                        self.rate = f.sample_rate as u32;
                        pcm.extend(f.samples.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16));
                    }
                    Ok(_) => {}
                    Err(e) => tracing::debug!("radio: an AAC frame didn't decode ({e:?})"),
                }
                Some(len)
            }
        }
    }
}

fn stream(s: &Settings, run: u64) -> Result<()> {
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(20)).build();
    let resp = agent.get(&s.url).set("Icy-MetaData", "1").set("User-Agent", "StarScreen (github.com/jade-on-mesh/StarScreen)").call()?;
    let metaint: usize = resp.header("icy-metaint").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    if let Some(ct) = resp.header("content-type") {
        if !ct.contains("mpeg") && !ct.contains("mp3") && !ct.contains("aac") {
            bail!("the station sends {ct}, and StarScreen plays MP3 and AAC streams");
        }
    }
    let aac = resp.header("content-type").is_some_and(|ct| ct.contains("aac"));
    tracing::info!("radio: playing {}", s.url);
    // A station of your own goes by the name it gives itself.
    if crate::stations::by_key(&s.station).is_none() {
        *STATION.lock().expect("radio") = resp.header("icy-name").map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| s.name.clone());
        if !s.logo.is_empty() && ART.lock().expect("radio art").is_none() {
            art_for(String::new(), s, run);
        }
    }
    LEVELS.lock().expect("radio levels").clear();
    let (mut bars, mut acc) = (0u64, Acc::default());
    ERROR.lock().expect("radio").clear();
    let mut body = resp.into_reader();
    let mut icy = Icy::new(metaint);
    let mut dec = Dec::new(aac);
    let mut pcm: Vec<i16> = Vec::new();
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
        // Stopped, or another station picked, while this waited.
        if RUN.load(Ordering::Relaxed) != run {
            break;
        }
        let mut title = None;
        icy.feed(&buf[..n], &mut mp3, &mut title);
        if let Some(t) = title {
            let t = crate::stations::tidy_title(&s.station, &t);
            if !t.is_empty() {
                tracing::info!("radio: {t}");
            }
            if *TITLE.lock().expect("radio") != t {
                *TITLE.lock().expect("radio") = t.clone();
                // The last song's cover goes with it: the logo until this one's is found.
                if let Some(b) = crate::stations::by_key(&s.station) {
                    *ART.lock().expect("radio art") = decode_art(b.logo).map(std::sync::Arc::new);
                }
                art_for(t, s, run);
            }
        }
        // Decode while there's enough for the decoder to see whole frames.
        let mut at = 0;
        while let Some(used) = dec.next(&mp3[at..], &mut pcm) {
            at += used;
            if pcm.is_empty() {
                continue;
            }
            let (ch, rate) = (dec.channels, dec.rate);
            let samples = &mut pcm[..];
            let g = gain();
            // The waveform shows the music, whatever the volume: levels from before the gain.
            let shown: Vec<i16> = samples.to_vec();
            for v in samples.iter_mut() {
                *v = (*v as f32 * g) as i16;
            }
            if TO_PANEL.load(Ordering::Relaxed) {
                out = None;
                // Heard on the panel once its quarter-second buffer and what's on the way have played.
                let ahead = Duration::from_micros(sent * 1_000_000 / PANEL_RATE as u64).saturating_sub(t0.elapsed());
                note_levels(&shown, ch, rate, ahead + Duration::from_millis(280), &mut bars, &mut acc);
                down.run(samples, ch, rate, &mut mono);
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
                if out.as_ref().is_none_or(|o| o.rate != rate || o.channels != ch as u16) {
                    out = Some(crate::voiceaudio::Stream::open(rate, ch as u16)?);
                }
                if let Some(o) = &mut out {
                    note_levels(&shown, ch, rate, o.queued() + Duration::from_millis(samples.len() as u64 * 1000 / (rate as u64 * ch as u64)), &mut bars, &mut acc);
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

/// What the companion says before the station comes on, when it's just "play the radio".
pub const ANNOUNCE: &[&str] = &[
    "Now playing The People's Radio.",
    "Here's The People's Radio of Levski.",
    "Tuning in The People's Radio.",
    "The People's Radio, coming up.",
];

#[cfg(test)]
mod tests {
    #[test]
    fn picks_songs_from_the_stations_choices() {
        let r = "Ambiguous input. Did you mean one of the following? The Prodigy - Spitfire (Sj Ocean Tribute Remix) -OR- The Prodigy - Artist Fun Fact -OR- The Prodigy - Voodoo People (Jet Remix)";
        let c = super::song_choices(r);
        assert_eq!(c, vec!["The Prodigy - Spitfire (Sj Ocean Tribute Remix)", "The Prodigy - Voodoo People (Jet Remix)"]);
        assert!(super::song_choices("Song queued: X").is_empty());
    }

    /// A tone through the AAC decoder, starting mid-frame as a stream does, in odd-sized pieces.
    #[test]
    fn decodes_aac_from_anywhere() {
        let tone: Vec<f32> = (0..88200).flat_map(|i| [0.5 * (i as f32 * 440.0 * std::f32::consts::TAU / 44100.0).sin(); 2]).collect();
        let mut enc = rusty_aac::AacEncoder::new(rusty_aac::AacEncoderConfig { bitrate_bps: 128_000, ..Default::default() });
        enc.push_pcm(&tone, 2, 44100).unwrap();
        enc.finish();
        let mut b = vec![0xFF, 0xF1, 0x12, 0xFF, 0x00, 0x55];
        while let Ok(p) = enc.next_packet() {
            b.extend(rusty_aac::write_adts_header(&rusty_aac::AdtsHeader { object_type: 2, sample_rate: 44100, channels: 2, frame_length: 7 + p.data.len(), header_len: 7 }));
            b.extend_from_slice(&p.data);
        }
        let (mut dec, mut held, mut out, mut pcm) = (super::Dec::new(true), Vec::new(), Vec::new(), Vec::new());
        for piece in b[..].chunks(777) {
            held.extend_from_slice(piece);
            let mut at = 0;
            while let Some(n) = dec.next(&held[at..], &mut pcm) {
                at += n;
                out.extend_from_slice(&pcm);
            }
            held.drain(..at);
        }
        assert_eq!((dec.channels, dec.rate), (2, 44100));
        assert!(out.len() > 160_000, "{}", out.len());
        let mid = &out[out.len() / 2..out.len() / 2 + 8820];
        let rms = (mid.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / mid.len() as f64).sqrt();
        assert!((rms - 0.5 * 32767.0 / 2f64.sqrt()).abs() < 600.0, "{rms}");
    }

    #[test]
    fn splits_run_together_names() {
        let t = super::split_tries("subfocus");
        assert!(t.iter().take(3).any(|x| x == "sub focus"), "{t:?}");
        assert!(super::split_tries("sub focus").is_empty());
        assert!(super::split_tries("prodigy").len() <= 3);
        assert!(super::not_found("Song not found."));
    }

    #[test]
    fn reads_the_hosts_browser_check() {
        let body = r#"<html><body><script>document.cookie = "humans_21909=1"; document.location.reload(true)</script></body></html>"#;
        assert_eq!(super::host_check_cookie(body).as_deref(), Some("humans_21909=1"));
        assert_eq!(super::host_check_cookie("Request queued: Zardonic"), None);
    }
    use super::*;

    /// Plays the station (to the panel stream, no speakers) for 20 s and prints the waveform the
    /// panels would get, twice over with a stop between. STARSCREEN_RADIO_TEST=1 to run.
    #[test]
    #[ignore]
    fn live_waveform() {
        let dd = std::env::temp_dir().join("radiotest");
        std::fs::create_dir_all(&dd).unwrap();
        std::fs::write(dd.join("radio.json"), r#"{"output":"panel","volume":60}"#).unwrap();
        for round in crate::stations::STATIONS.iter().map(|s| s.key).chain(["tpr"]) {
            play_station(&dd, round);
            for i in 0..19 {
                std::thread::sleep(Duration::from_millis(500));
                if i % 9 == 0 {
                    println!("{round} {i}: {:?}, {:?}, picture {:?}, {} panel frames, levels {:?}, error {:?}", STATION.lock().unwrap(), TITLE.lock().unwrap(), ART.lock().unwrap().as_ref().map(|a| if crate::stations::by_key(round).and_then(|b| decode_art(b.logo)).is_some_and(|l| l.px == a.px) { "the logo" } else { "a cover" }), PANEL_AUDIO.lock().unwrap().0, wave_now().map(|w| w.1.chars().skip(5).take(24).collect::<String>()), ERROR.lock().unwrap());
                }
            }
        }
    }

    #[test]
    fn equaliser_finds_the_tone() {
        let rate = 44100u32;
        for (hz, want) in [(100.0f64, 0..8usize), (1000.0, 12..20), (8000.0, 24..30)] {
            let hist: Vec<f32> = (0..FFT_N).map(|i| (16000.0 * (2.0 * std::f64::consts::PI * hz * i as f64 / rate as f64).sin()) as f32).collect();
            let e = eq_bands(&hist, 0, rate);
            let top = (0..EQ_BANDS).max_by_key(|&k| e[k]).unwrap();
            assert!(want.contains(&top), "{hz} Hz peaked in band {top}: {e:?}");
            assert!(e[top] > 50, "{e:?}");
        }
    }

    #[test]
    fn bands_follow_the_pitch() {
        let rate = 44100u32;
        let tone = |hz: f64| -> [u8; 3] {
            let pcm: Vec<i16> = (0..rate as usize / 2).flat_map(|i| {
                let v = (12000.0 * (2.0 * std::f64::consts::PI * hz * i as f64 / rate as f64).sin()) as i16;
                [v, v]
            }).collect();
            LEVELS.lock().unwrap().clear();
            let (mut bars, mut acc) = (0u64, Acc::default());
            note_levels(&pcm, 2, rate, Duration::ZERO, &mut bars, &mut acc);
            LEVELS.lock().unwrap().back().unwrap().2
        };
        let lo = tone(60.0);
        assert!(lo[0] > lo[1] && lo[0] > lo[2], "{lo:?}");
        let hi = tone(8000.0);
        assert!(hi[2] > hi[0] && hi[2] > hi[1], "{hi:?}");
        let mid = tone(800.0);
        assert!(mid[1] > mid[0] && mid[1] > mid[2], "{mid:?}");
    }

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
    fn the_shoutcast_server_behind_a_stream() {
        assert_eq!(dnas_base("https://us1.streamingpulse.com/ssl/7058").as_deref(), Some("http://us1.streamingpulse.com:7058"));
        assert_eq!(dnas_base("http://radio.example:8000/stream").as_deref(), Some("http://radio.example:8000"));
        assert_eq!(dnas_base("https://radio.example/live.mp3"), None);
    }

    #[test]
    fn the_players_own_picture() {
        let r = serde_json::json!({"artist": "The People's Radio News", "title": "NewsBrief - Levski Rejects Relocation", "image": "tmp/images/the.people.s.radio.news.jpg"});
        assert_eq!(player_image(&r, "The People's Radio News - NewsBrief - Levski Rejects Relocation").as_deref(), Some("tmp/images/the.people.s.radio.news.jpg"));
        assert_eq!(player_image(&r, "Someone Else - Another Song"), None);
        let d = serde_json::json!({"artist": "We Are Magonia", "title": "From Outer Space, With Love", "image": "tmp/images/default.jpg"});
        assert_eq!(player_image(&d, "We Are Magonia - From Outer Space, With Love"), None);
    }

    #[test]
    fn station_shows_are_not_albums() {
        let st = "The People's Radio of Levski";
        assert!(station_segment("The People's Radio - SpaceWeather", st));
        assert!(!station_segment("Noisia - Tentacles", st));
        assert!(!station_segment("Radio - Song", st));
        assert!(!station_segment("SpaceWeather", st));
    }

    #[test]
    fn cover_art_only_for_a_real_match() {
        assert!(fits("Daft Punk", "Daft Punk"));
        assert!(fits("Around the World", "Around the World (Radio Edit)"));
        assert!(!fits("The People's Radio News", "Radio Ga Ga"));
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
