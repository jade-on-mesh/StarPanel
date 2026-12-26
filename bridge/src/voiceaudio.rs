//! Sound in and out for the voice companion and Vosk: 16-bit mono PCM through Windows' wave API
//! (winmm), or on Linux through PulseAudio/PipeWire (parec, pacat) or ALSA (arecord, aplay).

use anyhow::Result;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// How loud played sound is, 0-100 (the ElevenLabs voice's volume setting).
pub static VOLUME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(100);

/// The speakers the companion's voice plays on: a name from `list_outputs` (empty: the system's
/// default). Matched loosely, so a device that's been renamed by Windows still works.
pub static OUTPUT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn output() -> Option<String> {
    OUTPUT.lock().ok().map(|o| o.trim().to_owned()).filter(|o| !o.is_empty())
}

/// The sound outputs the companion can play on (Windows' wave outputs; PulseAudio/PipeWire sinks).
pub fn list_outputs() -> Vec<String> {
    imp::list_outputs()
}

/// The companion's voice as it plays, for the panels' waveform: a level per 25 ms bar, and the
/// moment the first sample left the speakers (from the sound card's own play position).
pub struct Shown {
    pub seq: i32,
    pub env: Vec<u8>,
    pub zero: Option<std::time::Instant>,
}

pub static SHOWN: std::sync::Mutex<Option<Shown>> = std::sync::Mutex::new(None);
static SHOWN_SEQ: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
pub const BAR_MS: u32 = 25;

/// Levels 0-63 per bar, scaled to the reply's loudest bar (a quiet voice still fills the band).
pub fn envelope(samples: &[i16], rate: u32) -> Vec<u8> {
    let n = (rate * BAR_MS / 1000).max(1) as usize;
    let rms: Vec<f32> = samples.chunks(n).map(|c| (c.iter().map(|&v| (v as f32) * (v as f32)).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let peak = rms.iter().cloned().fold(1.0f32, f32::max);
    rms.iter().map(|r| ((r / peak).sqrt() * 63.0).round().clamp(0.0, 63.0) as u8).collect()
}

/// The sound card has played `samples` so far: when sample 0 was heard. Position reports lag
/// a little and never lead, so the earliest moment they imply is the truest.
fn played(samples: u64, rate: u32) {
    if samples == 0 {
        return;
    }
    let at = std::time::Instant::now().checked_sub(Duration::from_micros(samples * 1_000_000 / rate as u64));
    if let (Some(at), Ok(mut g)) = (at, SHOWN.lock()) {
        if let Some(s) = g.as_mut() {
            s.zero = Some(s.zero.map_or(at, |z| z.min(at)));
        }
    }
}

/// Plays like `play`, and shows the waveform on the panels while it does.
pub fn play_shown(samples: &[i16], rate: u32, stop: &AtomicBool) -> Result<()> {
    let seq = SHOWN_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    *SHOWN.lock().expect("shown") = Some(Shown { seq, env: envelope(samples, rate), zero: None });
    let r = play(samples, rate, stop);
    *SHOWN.lock().expect("shown") = None;
    r
}

/// For the panels: (reply, ms into it, "<bar>,<levels from that bar>"), while one is playing.
pub fn wave_now() -> Option<(i32, i32, String)> {
    let g = SHOWN.lock().ok()?;
    let s = g.as_ref()?;
    let ms = s.zero.map_or(0, |z| z.elapsed().as_millis() as u32);
    let bar = (ms / BAR_MS) as usize;
    let levels: String = s.env.iter().skip(bar).take(48).map(|&l| (b'0' + l.min(63)) as char).collect();
    Some((s.seq, ms as i32, format!("{bar},{levels}")))
}

pub use imp::Stream;

/// Plays at the volume setting.
pub fn play(samples: &[i16], rate: u32, stop: &AtomicBool) -> Result<()> {
    let v = VOLUME.load(std::sync::atomic::Ordering::Relaxed).min(100) as i32;
    if v >= 100 {
        return imp::play(samples, rate, stop, true);
    }
    let quiet: Vec<i16> = samples.iter().map(|s| (*s as i32 * v / 100) as i16).collect();
    imp::play(&quiet, rate, stop, true)
}

/// Plays a short sound at its own volume (0..100), over whatever else is playing.
pub fn play_beside(samples: &[i16], rate: u32, volume: u8) -> Result<()> {
    let v = i32::from(volume.min(100));
    let out: Vec<i16> = samples.iter().map(|s| (i32::from(*s) * v / 100) as i16).collect();
    imp::play(&out, rate, &AtomicBool::new(false), false)
}

/// When to stop recording: the samples so far and the time since recording began.
pub type StopWhen<'a> = &'a mut dyn FnMut(&[i16], Duration) -> bool;

#[cfg(windows)]
mod imp {
    use super::*;
    use anyhow::{anyhow, bail};
    use std::sync::atomic::Ordering;
    use std::time::Instant;
    use windows_sys::Win32::Media::Audio::*;

    fn fmt(rate: u32) -> WAVEFORMATEX {
        WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 }
    }
    const HDR: u32 = std::mem::size_of::<WAVEHDR>() as u32;

    pub fn play(samples: &[i16], rate: u32, stop: &AtomicBool, spoken: bool) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        unsafe {
            let mut h: HWAVEOUT = std::ptr::null_mut();
            let f = fmt(rate);
            // A chosen output goes through the wave mapper (WAVE_MAPPED), which converts to its own
            // format; if it's gone (unplugged), the default speakers.
            let dev = out_device(super::output().as_deref());
            let mut r = waveOutOpen(&mut h, dev, &f, 0, 0, CALLBACK_NULL | if dev != WAVE_MAPPER { 0x0004 } else { 0 });
            if r != 0 && dev != WAVE_MAPPER {
                r = waveOutOpen(&mut h, WAVE_MAPPER, &f, 0, 0, CALLBACK_NULL);
            }
            if r != 0 {
                bail!("can't open the speakers (wave error {r})");
            }
            let mut data = samples.to_vec();
            let mut hdr: WAVEHDR = std::mem::zeroed();
            hdr.lpData = data.as_mut_ptr() as *mut u8;
            hdr.dwBufferLength = (data.len() * 2) as u32;
            waveOutPrepareHeader(h, &mut hdr, HDR);
            waveOutWrite(h, &mut hdr, HDR);
            let limit = Instant::now() + Duration::from_millis((samples.len() as u64 * 1000 / rate as u64) + 2000);
            while std::ptr::addr_of!(hdr.dwFlags).read_unaligned() & WHDR_DONE == 0 {
                if stop.load(Ordering::Relaxed) || Instant::now() > limit {
                    waveOutReset(h);
                    break;
                }
                // Where the sound card is, for the panels' waveform.
                let mut mt: windows_sys::Win32::Media::MMTIME = std::mem::zeroed();
                mt.wType = windows_sys::Win32::Media::TIME_SAMPLES;
                if spoken && waveOutGetPosition(h, &mut mt, std::mem::size_of::<windows_sys::Win32::Media::MMTIME>() as u32) == 0 && mt.wType == windows_sys::Win32::Media::TIME_SAMPLES {
                    super::played(mt.u.sample as u64, rate);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            waveOutUnprepareHeader(h, &mut hdr, HDR);
            waveOutClose(h);
        }
        Ok(())
    }

    /// Sound that keeps coming (the radio): a few 100 ms buffers queued on the speakers; `write`
    /// waits while they're full, so it runs at the sound card's own pace.
    pub struct Stream {
        h: HWAVEOUT,
        q: std::collections::VecDeque<(Box<WAVEHDR>, Vec<i16>)>,
        pending: Vec<i16>,
        pub rate: u32,
        pub channels: u16,
    }

    unsafe impl Send for Stream {}

    impl Stream {
        pub fn open(rate: u32, channels: u16) -> Result<Stream> {
            unsafe {
                let mut h: HWAVEOUT = std::ptr::null_mut();
                let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: channels, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 2 * channels as u32, nBlockAlign: 2 * channels, wBitsPerSample: 16, cbSize: 0 };
                let r = waveOutOpen(&mut h, WAVE_MAPPER, &f, 0, 0, CALLBACK_NULL);
                if r != 0 {
                    bail!("can't open the speakers (wave error {r})");
                }
                Ok(Stream { h, q: Default::default(), pending: Vec::new(), rate, channels })
            }
        }

        /// How long until what was written last is heard (the buffers queued and not played yet).
        pub fn queued(&self) -> Duration {
            let samples: usize = self.q.iter().filter(|(h, _)| unsafe { std::ptr::addr_of!(h.dwFlags).read_volatile() } & WHDR_DONE == 0).map(|(_, d)| d.len()).sum::<usize>() + self.pending.len();
            Duration::from_micros(samples as u64 * 1_000_000 / (self.rate as u64 * self.channels as u64))
        }

        pub fn write(&mut self, samples: &[i16]) -> Result<()> {
            self.pending.extend_from_slice(samples);
            let chunk = (self.rate as usize / 10) * self.channels as usize;
            while self.pending.len() >= chunk {
                let data: Vec<i16> = self.pending.drain(..chunk).collect();
                // Wait for room: five buffers queued (half a second) at most.
                while self.q.len() >= 5 {
                    let done = self.q.front().is_some_and(|(h, _)| unsafe { std::ptr::addr_of!(h.dwFlags).read_volatile() } & WHDR_DONE != 0);
                    if done {
                        if let Some((mut h, _d)) = self.q.pop_front() {
                            unsafe { waveOutUnprepareHeader(self.h, &mut *h, HDR) };
                        }
                    } else {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                let mut data = data;
                let mut hdr: Box<WAVEHDR> = Box::new(unsafe { std::mem::zeroed() });
                hdr.lpData = data.as_mut_ptr() as *mut u8;
                hdr.dwBufferLength = (data.len() * 2) as u32;
                unsafe {
                    waveOutPrepareHeader(self.h, &mut *hdr, HDR);
                    waveOutWrite(self.h, &mut *hdr, HDR);
                }
                self.q.push_back((hdr, data));
            }
            Ok(())
        }
    }

    impl Drop for Stream {
        fn drop(&mut self) {
            unsafe {
                waveOutReset(self.h);
                for (h, _) in self.q.iter_mut() {
                    waveOutUnprepareHeader(self.h, &mut **h, HDR);
                }
                waveOutClose(self.h);
            }
        }
    }

    fn out_name(id: u32) -> Option<String> {
        unsafe {
            let mut caps: WAVEOUTCAPSW = std::mem::zeroed();
            if waveOutGetDevCapsW(id as usize, &mut caps, std::mem::size_of::<WAVEOUTCAPSW>() as u32) != 0 {
                return None;
            }
            let pname = caps.szPname;
            Some(String::from_utf16_lossy(&pname).trim_end_matches('\0').trim().to_owned()).filter(|n| !n.is_empty())
        }
    }

    /// Windows' sound outputs, by the names the wave API gives (cut at 31 characters).
    pub fn list_outputs() -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in 0..unsafe { waveOutGetNumDevs() } {
            if let Some(n) = out_name(id) {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
        out
    }

    /// The output whose name matches `want` (case ignored), else the Windows default.
    fn out_device(want: Option<&str>) -> u32 {
        let Some(want) = want.map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()) else { return WAVE_MAPPER };
        let n = unsafe { waveOutGetNumDevs() };
        // An exact name first, then one containing it (or cut short from it).
        for exact in [true, false] {
            for id in 0..n {
                let Some(name) = out_name(id).map(|s| s.to_lowercase()) else { continue };
                if (exact && name == want) || (!exact && (name.contains(&want) || want.starts_with(&name))) {
                    return id;
                }
            }
        }
        WAVE_MAPPER
    }

    /// The input device whose name contains `want` (case ignored), else the Windows default.
    fn device(want: Option<&str>) -> u32 {
        let Some(want) = want.map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()) else { return WAVE_MAPPER };
        unsafe {
            for id in 0..waveInGetNumDevs() {
                let mut caps: WAVEINCAPSW = std::mem::zeroed();
                if waveInGetDevCapsW(id as usize, &mut caps, std::mem::size_of::<WAVEINCAPSW>() as u32) == 0 {
                    let pname = caps.szPname;
                    let name = String::from_utf16_lossy(&pname);
                    let name = name.trim_end_matches('\0').to_lowercase();
                    // Windows cuts names at 31 characters: match either way round.
                    if name.contains(&want) || (!name.is_empty() && want.starts_with(&name)) {
                        return id;
                    }
                }
            }
        }
        WAVE_MAPPER
    }

    /// Records until `f` returns false, handing it each 100 ms of sound as it arrives.
    pub fn stream(rate: u32, mic: Option<&str>, f: &mut dyn FnMut(&[i16]) -> bool) -> Result<()> {
        const N: usize = 8;
        let chunk = (rate / 10) as usize; // 100 ms each
        unsafe {
            let mut h: HWAVEIN = std::ptr::null_mut();
            let fm = fmt(rate);
            // A chosen device goes through the wave mapper (WAVE_MAPPED), which converts from its own
            // format; many USB and wireless headsets only give 48 kHz stereo.
            let dev = device(mic);
            let mut r = waveInOpen(&mut h, dev, &fm, 0, 0, CALLBACK_NULL | if dev != WAVE_MAPPER { 0x0004 } else { 0 });
            if r != 0 && dev != WAVE_MAPPER {
                r = waveInOpen(&mut h, dev, &fm, 0, 0, CALLBACK_NULL);
            }
            if r != 0 {
                return Err(anyhow!("can't open the microphone (wave error {r})"));
            }
            let mut bufs: Vec<Vec<i16>> = (0..N).map(|_| vec![0i16; chunk]).collect();
            let mut hdrs: Vec<WAVEHDR> = (0..N).map(|_| std::mem::zeroed()).collect();
            for i in 0..N {
                hdrs[i].lpData = bufs[i].as_mut_ptr() as *mut u8;
                hdrs[i].dwBufferLength = (chunk * 2) as u32;
                waveInPrepareHeader(h, &mut hdrs[i], HDR);
                waveInAddBuffer(h, &mut hdrs[i], HDR);
            }
            waveInStart(h);
            let mut next = 0usize;
            'rec: loop {
                while std::ptr::addr_of!(hdrs[next].dwFlags).read_unaligned() & WHDR_DONE != 0 {
                    let got = (hdrs[next].dwBytesRecorded / 2) as usize;
                    let more = f(&bufs[next][..got.min(chunk)]);
                    hdrs[next].dwFlags &= !WHDR_DONE;
                    waveInAddBuffer(h, &mut hdrs[next], HDR);
                    next = (next + 1) % N;
                    if !more {
                        break 'rec;
                    }
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            waveInStop(h);
            waveInReset(h);
            for hd in hdrs.iter_mut() {
                waveInUnprepareHeader(h, hd, HDR);
            }
            waveInClose(h);
            Ok(())
        }
    }

    pub fn record(rate: u32, stop_when: StopWhen) -> Result<Vec<i16>> {
        let t0 = Instant::now();
        let mut out: Vec<i16> = Vec::new();
        let mic = super::MIC.lock().map(|m| m.clone()).unwrap_or_default();
        stream(rate, Some(mic.as_str()).filter(|m| !m.trim().is_empty()), &mut |s| {
            out.extend_from_slice(s);
            !stop_when(&out, t0.elapsed())
        })?;
        Ok(out)
    }

    /// Whether a key is held now (a virtual-key code), for push-to-talk while the game has focus.
    pub fn key_down(vk: i32) -> bool {
        unsafe { (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use std::io::Read;
    use std::process::{Command, Stdio};

    /// Plays through PulseAudio/PipeWire (pacat) or ALSA (aplay), whichever is there.
    /// Sound that keeps coming (the radio), through pacat or aplay.
    pub struct Stream {
        child: std::process::Child,
        pub rate: u32,
        pub channels: u16,
    }

    impl Stream {
        pub fn open(rate: u32, channels: u16) -> Result<Stream> {
            let (r, c) = (rate.to_string(), channels.to_string());
            let tries: [(&str, Vec<&str>); 2] = [
                ("pacat", vec!["--playback", "--raw", "--format=s16le", "--channels", &c, "--rate", &r, "--latency-msec=300"]),
                ("aplay", vec!["-q", "-f", "S16_LE", "-c", &c, "-r", &r, "-t", "raw"]),
            ];
            for (prog, args) in tries {
                if let Ok(child) = Command::new(prog).args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                    return Ok(Stream { child, rate, channels });
                }
            }
            anyhow::bail!("no sound player found (pacat or aplay)")
        }

        /// pacat's buffer, roughly.
        pub fn queued(&self) -> Duration {
            Duration::from_millis(300)
        }

        pub fn write(&mut self, samples: &[i16]) -> Result<()> {
            use std::io::Write;
            let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
            self.child.stdin.as_mut().ok_or_else(|| anyhow::anyhow!("the sound player closed"))?.write_all(&bytes)?;
            Ok(())
        }
    }

    impl Drop for Stream {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// PulseAudio/PipeWire sinks, by name.
    pub fn list_outputs() -> Vec<String> {
        match Command::new("pactl").args(["list", "short", "sinks"]).output() {
            Ok(o) => String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.split('\t').nth(1)).map(str::to_owned).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn play(samples: &[i16], rate: u32, stop: &AtomicBool, _spoken: bool) -> Result<()> {
        use std::io::Write;
        let r = rate.to_string();
        let dev = super::output().map(|d| format!("--device={d}"));
        let mut pacat = vec!["--playback", "--raw", "--format=s16le", "--channels=1", "--rate", &r];
        if let Some(d) = dev.as_deref() {
            pacat.push(d);
        }
        let tries: [(&str, Vec<&str>); 2] = [
            ("pacat", pacat),
            ("aplay", vec!["-q", "-f", "S16_LE", "-c", "1", "-r", &r, "-t", "raw"]),
        ];
        for (prog, args) in tries {
            let Ok(mut child) = Command::new(prog).args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { continue };
            let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
            if let Some(mut i) = child.stdin.take() {
                for (k, part) in bytes.chunks((rate as usize / 5) * 2).enumerate() {
                    if k == 0 {
                        // No play position from pacat or aplay: count from the first write.
                        super::played(1, rate);
                    }
                    if stop.load(std::sync::atomic::Ordering::Relaxed) || i.write_all(part).is_err() {
                        break;
                    }
                }
            }
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = child.kill();
            }
            let _ = child.wait();
            return Ok(());
        }
        anyhow::bail!("no sound player found (pacat or aplay)")
    }

    /// Records from PulseAudio/PipeWire (parec, the source whose name contains `mic`, else the
    /// default) or ALSA (arecord), handing `f` each 100 ms until it returns false.
    pub fn stream(rate: u32, mic: Option<&str>, f: &mut dyn FnMut(&[i16]) -> bool) -> Result<()> {
        let r = rate.to_string();
        let dev = mic.map(str::trim).filter(|m| !m.is_empty()).map(|m| format!("--device={m}"));
        let mut parec = vec!["--raw", "--format=s16le", "--channels=1", "--rate", &r];
        if let Some(d) = dev.as_deref() {
            parec.push(d);
        }
        let tries: [(&str, Vec<&str>); 2] = [("parec", parec), ("arecord", vec!["-q", "-f", "S16_LE", "-c", "1", "-r", &r, "-t", "raw"])];
        for (prog, args) in tries {
            let Ok(mut child) = Command::new(prog).args(&args).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { continue };
            let mut out = child.stdout.take().ok_or_else(|| anyhow::anyhow!("no audio"))?;
            let mut buf = vec![0u8; (rate as usize / 10) * 2];
            let mut samples = vec![0i16; rate as usize / 10];
            loop {
                if out.read_exact(&mut buf).is_err() {
                    break;
                }
                for (k, c) in buf.chunks_exact(2).enumerate() {
                    samples[k] = i16::from_le_bytes([c[0], c[1]]);
                }
                if !f(&samples) {
                    break;
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            return Ok(());
        }
        anyhow::bail!("no recorder found (parec or arecord)")
    }

    pub fn record(rate: u32, stop_when: StopWhen) -> Result<Vec<i16>> {
        let t0 = std::time::Instant::now();
        let mut out: Vec<i16> = Vec::new();
        let mic = super::MIC.lock().map(|m| m.clone()).unwrap_or_default();
        stream(rate, Some(mic.as_str()).filter(|m| !m.trim().is_empty()), &mut |s| {
            out.extend_from_slice(s);
            !stop_when(&out, t0.elapsed())
        })?;
        Ok(out)
    }
    pub fn key_down(_vk: i32) -> bool {
        false
    }
}

pub use imp::key_down;

/// Microphone sensitivity, percent (100 = as the microphone gives it; up to 400 for a quiet one,
/// down to 25 for a loud one or a noisy room). Applies to everything that listens.
pub static MIC_GAIN: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(100);

fn gained(samples: &[i16]) -> std::borrow::Cow<'_, [i16]> {
    let g = MIC_GAIN.load(std::sync::atomic::Ordering::Relaxed).clamp(25, 400) as i32;
    if g == 100 {
        return std::borrow::Cow::Borrowed(samples);
    }
    std::borrow::Cow::Owned(samples.iter().map(|&v| (v as i32 * g / 100).clamp(-32767, 32767) as i16).collect())
}

/// When the microphone last heard speech (ms on CLOCK's scale), so a sound can wait until the
/// speaker has stopped.
static LAST_LOUD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static CLOCK: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);

fn note_level(s: &[i16]) {
    if s.is_empty() {
        return;
    }
    let ms = s.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / s.len() as f64;
    if ms.sqrt() > 500.0 {
        LAST_LOUD.store(CLOCK.elapsed().as_millis() as u64, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Waits until the microphone has heard no speech for `quiet` (at most `most`).
pub fn wait_for_quiet(quiet: std::time::Duration, most: std::time::Duration) {
    let start = std::time::Instant::now();
    while start.elapsed() < most {
        let since = CLOCK.elapsed().as_millis() as u64 - LAST_LOUD.load(std::sync::atomic::Ordering::Relaxed).min(CLOCK.elapsed().as_millis() as u64);
        if since >= quiet.as_millis() as u64 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
}

/// Listens on a microphone, handing `f` each chunk (at the sensitivity setting) until it returns false.
pub fn stream(rate: u32, mic: Option<&str>, f: &mut dyn FnMut(&[i16]) -> bool) -> Result<()> {
    imp::stream(rate, mic, &mut |s| {
        let g = gained(s);
        note_level(&g);
        f(&g)
    })
}

/// The microphone the player picked, as whatever listens for commands hears it: the last seconds,
/// so what's said to the companion is heard by the same microphone, from the first word.
struct Tap {
    ring: std::collections::VecDeque<i16>,
    /// Samples ever put in.
    total: u64,
    at: Option<std::time::Instant>,
}
const TAP_RATE: u32 = 16000;
const TAP_KEEP: usize = TAP_RATE as usize * 12;
static TAP: std::sync::Mutex<Tap> = std::sync::Mutex::new(Tap { ring: std::collections::VecDeque::new(), total: 0, at: None });
/// The microphone picked in the app (empty: Windows' default).
pub static MIC: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn tap_push(s: &[i16]) {
    let mut t = TAP.lock().expect("tap");
    t.ring.extend(s);
    let over = t.ring.len().saturating_sub(TAP_KEEP);
    t.ring.drain(..over);
    t.total += s.len() as u64;
    t.at = Some(std::time::Instant::now());
}

/// `stream` for whatever listens all the time: others can listen in (`listen`, `talking`).
pub fn stream_shared(mic: Option<&str>, f: &mut dyn FnMut(&[i16]) -> bool) -> Result<()> {
    stream(TAP_RATE, mic, &mut |s| {
        tap_push(s);
        f(s)
    })
}

/// Whether someone has been talking in the last `ms` milliseconds.
pub fn talking(ms: u32) -> bool {
    let t = TAP.lock().expect("tap");
    if t.at.is_none_or(|a| a.elapsed() > Duration::from_millis(600)) {
        return false;
    }
    let n = (TAP_RATE * ms / 1000) as usize;
    let v: Vec<i16> = t.ring.iter().skip(t.ring.len().saturating_sub(n)).copied().collect();
    v.chunks(TAP_RATE as usize / 20).any(|c| level(c, c.len()) > SPEECH)
}
/// Speech is louder than this (as `level` has it).
pub const SPEECH: f32 = 0.015;

/// Records what's said, starting `back` ago, until `stop_when` says so: from what's listening for
/// commands when something is, else from the microphone picked. The time given is the sound's own.
pub fn listen(back: Duration, stop_when: StopWhen) -> Result<Vec<i16>> {
    let live = || TAP.lock().expect("tap").at.is_some_and(|a| a.elapsed() < Duration::from_millis(600));
    if !live() {
        return record(TAP_RATE, stop_when);
    }
    let mut out: Vec<i16> = Vec::new();
    let mut from = TAP.lock().expect("tap").total.saturating_sub((back.as_millis() as u64) * u64::from(TAP_RATE) / 1000);
    while live() {
        let n = out.len();
        {
            let t = TAP.lock().expect("tap");
            let first = t.total - t.ring.len() as u64;
            from = from.max(first);
            out.extend(t.ring.iter().skip((from - first) as usize));
            from = t.total;
        }
        if out.len() > n && stop_when(&out, Duration::from_millis(out.len() as u64 * 1000 / u64::from(TAP_RATE))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Ok(out)
}

/// Records until `stop_when` says so (at the sensitivity setting).
pub fn record(rate: u32, stop_when: StopWhen) -> Result<Vec<i16>> {
    let mut seen = 0usize;
    let mut all: Vec<i16> = Vec::new();
    let raw = imp::record(rate, &mut |s, t| {
        // Judge with the gain applied, as what's kept is.
        let new = gained(&s[seen.min(s.len())..]);
        all.extend_from_slice(&new);
        seen = s.len();
        stop_when(&all, t)
    })?;
    let _ = raw;
    Ok(all)
}

/// The virtual-key code for a key name: F1-F24, A-Z, 0-9, or a few others.
pub fn vk_of(name: &str) -> Option<i32> {
    let n = name.trim().to_uppercase();
    if let Some(f) = n.strip_prefix('F').and_then(|x| x.parse::<i32>().ok()).filter(|f| (1..=24).contains(f)) {
        return Some(0x70 + f - 1);
    }
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as i32);
        }
    }
    Some(match n.as_str() {
        "CAPSLOCK" | "CAPS" => 0x14,
        "SCROLLLOCK" | "SCROLL" => 0x91,
        "PAUSE" => 0x13,
        "INSERT" => 0x2D,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "RCTRL" | "RIGHTCTRL" => 0xA3,
        "RALT" | "RIGHTALT" => 0xA5,
        "RSHIFT" | "RIGHTSHIFT" => 0xA1,
        "MOUSE4" | "XBUTTON1" => 0x05,
        "MOUSE5" | "XBUTTON2" => 0x06,
        _ => return None,
    })
}

/// A WAV file of 16-bit mono PCM, for the speech-to-text upload.
pub fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        w.extend_from_slice(&s.to_le_bytes());
    }
    w
}

/// Loudness of the last `n` samples, 0..1 (RMS).
pub fn level(samples: &[i16], n: usize) -> f32 {
    let tail = &samples[samples.len().saturating_sub(n)..];
    if tail.is_empty() {
        return 0.0;
    }
    let sum: f64 = tail.iter().map(|s| (*s as f64 / 32768.0).powi(2)).sum();
    (sum / tail.len() as f64).sqrt() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_said_is_heard_from_the_first_word() {
        // Half a second of quiet, then talking, all before anyone asks to hear it.
        tap_push(&[0; 8000]);
        assert!(!talking(300));
        tap_push(&[3000; 4800]);
        assert!(talking(300));
        let got = listen(Duration::from_millis(400), &mut |_, _| true).unwrap();
        assert_eq!((got.len(), got[0], got[6399]), (6400, 0, 3000));
        // From now on: only what comes after.
        let t = std::thread::spawn(|| listen(Duration::ZERO, &mut |s, t| s.len() >= 1600 && t == Duration::from_millis(100)).unwrap());
        std::thread::sleep(Duration::from_millis(80));
        tap_push(&[7; 1600]);
        assert_eq!(t.join().unwrap(), vec![7; 1600]);
    }

    #[test]
    fn keys_and_wav() {
        assert_eq!(vk_of("f8"), Some(0x77));
        assert_eq!(vk_of("T"), Some(b'T' as i32));
        assert_eq!(vk_of("mouse4"), Some(5));
        assert_eq!(vk_of("nope"), None);
        let w = wav(&[0, 1000, -1000], 16000);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(w.len(), 44 + 6);
        assert!(level(&[0; 100], 100) < 0.001);
    }
}

#[cfg(test)]
mod wave_tests {
    use super::*;

    #[test]
    fn waveform_follows_the_play_position() {
        let mut pcm = vec![0i16; 16000];
        for (i, v) in pcm.iter_mut().enumerate().skip(8000) {
            *v = if i % 2 == 0 { 8000 } else { -8000 };
        }
        let env = envelope(&pcm, 16000);
        assert_eq!(env.len(), 40);
        assert_eq!((env[0], env[39]), (0, 63));
        *SHOWN.lock().unwrap() = Some(Shown { seq: 7, env, zero: Some(std::time::Instant::now() - Duration::from_millis(510)) });
        let (seq, ms, w) = wave_now().unwrap();
        assert_eq!(seq, 7);
        assert!((510..560).contains(&ms));
        assert!(w.starts_with("20,o") && w.len() <= 63, "{w}");
        *SHOWN.lock().unwrap() = None;
        assert!(wave_now().is_none());
    }
}
