//! Sound in and out for the voice companion: 16-bit mono PCM through Windows' wave API (winmm),
//! the microphone recorded while you talk and replies played back. Elsewhere these say so.

use anyhow::Result;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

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

    pub fn play(samples: &[i16], rate: u32, stop: &AtomicBool) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        unsafe {
            let mut h: HWAVEOUT = std::ptr::null_mut();
            let f = fmt(rate);
            let r = waveOutOpen(&mut h, WAVE_MAPPER, &f, 0, 0, CALLBACK_NULL);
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
                std::thread::sleep(Duration::from_millis(20));
            }
            waveOutUnprepareHeader(h, &mut hdr, HDR);
            waveOutClose(h);
        }
        Ok(())
    }

    pub fn record(rate: u32, stop_when: StopWhen) -> Result<Vec<i16>> {
        const N: usize = 8;
        let chunk = (rate / 10) as usize; // 100 ms each
        unsafe {
            let mut h: HWAVEIN = std::ptr::null_mut();
            let f = fmt(rate);
            let r = waveInOpen(&mut h, WAVE_MAPPER, &f, 0, 0, CALLBACK_NULL);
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
            let t0 = Instant::now();
            let mut out: Vec<i16> = Vec::new();
            let mut next = 0usize;
            'rec: loop {
                while std::ptr::addr_of!(hdrs[next].dwFlags).read_unaligned() & WHDR_DONE != 0 {
                    let got = (hdrs[next].dwBytesRecorded / 2) as usize;
                    out.extend_from_slice(&bufs[next][..got.min(chunk)]);
                    hdrs[next].dwFlags &= !WHDR_DONE;
                    waveInAddBuffer(h, &mut hdrs[next], HDR);
                    next = (next + 1) % N;
                    if stop_when(&out, t0.elapsed()) {
                        break 'rec;
                    }
                }
                if stop_when(&out, t0.elapsed()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            waveInStop(h);
            waveInReset(h);
            for hd in hdrs.iter_mut() {
                waveInUnprepareHeader(h, hd, HDR);
            }
            waveInClose(h);
            Ok(out)
        }
    }

    /// Whether a key is held now (a virtual-key code), for push-to-talk while the game has focus.
    pub fn key_down(vk: i32) -> bool {
        unsafe { (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn play(_s: &[i16], _r: u32, _stop: &AtomicBool) -> Result<()> {
        anyhow::bail!("the voice companion plays sound on Windows only")
    }
    pub fn record(_r: u32, _s: StopWhen) -> Result<Vec<i16>> {
        anyhow::bail!("the voice companion listens on Windows only")
    }
    pub fn key_down(_vk: i32) -> bool {
        false
    }
}

pub use imp::{key_down, play, record};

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
