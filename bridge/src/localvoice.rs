//! The voice companion without ElevenLabs: a voice and ears that run on this PC, downloaded by
//! StarScreen, no account or key. The voice is Piper (MIT licence, github.com/rhasspy/piper, its
//! last MIT release) with a voice model from rhasspy/piper-voices; the ears are whisper.cpp (MIT,
//! github.com/ggml-org/whisper.cpp) with an English Whisper model. Only voices whose recordings
//! are free to use (public domain, CC0, CC BY, CC BY-SA) are offered. Everything sits under llm/ in
//! StarScreen's data folder; nothing you say or hear leaves the PC.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value as J};

use crate::localllm::{dir, fetch, run_job, set, unpack};

pub struct Voice {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// Path under rhasspy/piper-voices v1.0.0, without the extension.
    pub path: &'static str,
    pub bytes: u64,
    pub licence: &'static str,
}

const VOICES_AT: &str = "https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/";

pub const VOICES: &[Voice] = &[
    Voice { id: "kristin", name: "Kristin", about: "Woman, American", path: "en/en_US/kristin/medium/en_US-kristin-medium", bytes: 63_531_379, licence: "public domain (LibriVox recordings)" },
    Voice { id: "alba", name: "Alba", about: "Woman, Scottish", path: "en/en_GB/alba/medium/en_GB-alba-medium", bytes: 63_201_294, licence: "CC BY 4.0 (University of Edinburgh)" },
    Voice { id: "joe", name: "Joe", about: "Man, American", path: "en/en_US/joe/medium/en_US-joe-medium", bytes: 63_201_294, licence: "CC0 (Nabu Casa)" },
    Voice { id: "northern", name: "Northern English", about: "Man, northern English", path: "en/en_GB/northern_english_male/medium/en_GB-northern_english_male-medium", bytes: 63_201_294, licence: "CC BY-SA 4.0 (OpenSLR 83)" },
    Voice { id: "cori", name: "Cori", about: "Woman, English (high quality)", path: "en/en_GB/cori/high/en_GB-cori-high", bytes: 114_219_352, licence: "public domain (LibriVox recordings)" },
    Voice { id: "ljspeech", name: "Linda", about: "Woman, American (high quality)", path: "en/en_US/ljspeech/high/en_US-ljspeech-high", bytes: 114_199_011, licence: "public domain (LJ Speech)" },
    Voice { id: "norman", name: "Norman", about: "Man, American", path: "en/en_US/norman/medium/en_US-norman-medium", bytes: 63_531_379, licence: "public domain (LibriVox recordings)" },
    Voice { id: "john", name: "John", about: "Man, American", path: "en/en_US/john/medium/en_US-john-medium", bytes: 63_531_379, licence: "public domain (LibriVox recordings)" },
    Voice { id: "bryce", name: "Bryce", about: "Man, American", path: "en/en_US/bryce/medium/en_US-bryce-medium", bytes: 63_531_379, licence: "public domain (LibriVox recordings)" },
    Voice { id: "sam", name: "Sam", about: "Non-binary, American", path: "en/en_US/sam/medium/en_US-sam-medium", bytes: 62_950_044, licence: "Apache 2.0" },
];

pub struct Ears {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub file: &'static str,
    pub bytes: u64,
}

const EARS_AT: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";

pub const EARS: &[Ears] = &[
    Ears { id: "base", name: "Whisper base (English)", about: "Quick; good with a clear headset mic.", file: "ggml-base.en.bin", bytes: 147_964_211 },
    Ears { id: "small", name: "Whisper small (English)", about: "Hears better, a little slower.", file: "ggml-small.en.bin", bytes: 487_614_201 },
];

const PIPER_WIN: &str = "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip";
const PIPER_LINUX: &str = "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_linux_x86_64.tar.gz";

pub fn voice(id: &str) -> Option<&'static Voice> {
    VOICES.iter().find(|v| v.id == id)
}
pub fn ears(id: &str) -> Option<&'static Ears> {
    EARS.iter().find(|e| e.id == id)
}

fn voice_file(data_dir: &Path, v: &Voice) -> PathBuf {
    dir(data_dir).join("voices").join(format!("{}.onnx", v.id))
}

pub fn have_voice(data_dir: &Path, id: &str) -> bool {
    voice(id).is_some_and(|v| std::fs::metadata(voice_file(data_dir, v)).is_ok_and(|m| m.len() == v.bytes) && voice_file(data_dir, v).with_extension("onnx.json").exists())
}
pub fn have_ears(data_dir: &Path, id: &str) -> bool {
    ears(id).is_some_and(|e| std::fs::metadata(dir(data_dir).join(e.file)).is_ok_and(|m| m.len() == e.bytes))
}

fn find_exe(root: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() && depth < 3 {
            if let Some(f) = find_exe(&p, name, depth + 1) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name)) {
            return Some(p);
        }
    }
    None
}

fn piper_exe(data_dir: &Path) -> Option<PathBuf> {
    find_exe(&dir(data_dir).join("piper"), if cfg!(windows) { "piper.exe" } else { "piper" }, 0)
}
fn whisper_exe(data_dir: &Path) -> Option<PathBuf> {
    find_exe(&dir(data_dir).join("whisper"), if cfg!(windows) { "whisper-cli.exe" } else { "whisper-cli" }, 0)
}

/// For the app: voices and ears, downloaded or not, and whether the programs are here.
pub fn status(data_dir: &Path) -> J {
    json!({
        "voices": VOICES.iter().map(|v| json!({"id": v.id, "name": v.name, "about": v.about, "licence": v.licence, "have": have_voice(data_dir, v.id)})).collect::<Vec<_>>(),
        "ears": EARS.iter().map(|e| json!({"id": e.id, "name": e.name, "about": e.about, "mb": e.bytes / 1_000_000, "have": have_ears(data_dir, e.id)})).collect::<Vec<_>>(),
        "piper": piper_exe(data_dir).is_some(),
        "whisper": whisper_exe(data_dir).is_some(),
    })
}

/// Downloads Piper and a voice, and/or whisper.cpp and its model, whatever isn't here yet.
pub fn download(data_dir: &Path, voice_id: Option<&str>, ears_id: Option<&str>) -> Result<()> {
    let v = voice_id.map(|id| voice(id).ok_or_else(|| anyhow!("no such voice"))).transpose()?;
    let e = ears_id.map(|id| ears(id).ok_or_else(|| anyhow!("no such ears"))).transpose()?;
    let dd = data_dir.to_path_buf();
    run_job("voice", "The voice and ears are ready".into(), move || {
        let d = dir(&dd);
        std::fs::create_dir_all(d.join("voices"))?;
        if let Some(v) = v {
            if piper_exe(&dd).is_none() {
                set(|j| j.what = "Downloading Piper (the voice)".into());
                let (url, name) = if cfg!(windows) { (PIPER_WIN, "piper.zip") } else { (PIPER_LINUX, "piper.tar.gz") };
                let a = d.join(name);
                fetch(url, &a, None)?;
                set(|j| j.what = "Unpacking Piper".into());
                unpack(&a, &d.join("piper"))?;
                let _ = std::fs::remove_file(&a);
                if piper_exe(&dd).is_none() {
                    bail!("piper wasn't in its archive");
                }
            }
            if !have_voice(&dd, v.id) {
                set(|j| j.what = format!("Downloading the voice {}", v.name));
                let f = voice_file(&dd, v);
                fetch(&format!("{VOICES_AT}{}.onnx.json", v.path), &f.with_extension("onnx.json"), None)?;
                fetch(&format!("{VOICES_AT}{}.onnx", v.path), &f, Some(v.bytes))?;
            }
        }
        if let Some(e) = e {
            if whisper_exe(&dd).is_none() {
                if !cfg!(windows) {
                    bail!("whisper.cpp has no ready-made Linux build: listening needs Windows");
                }
                set(|j| j.what = "Finding whisper.cpp's newest release".into());
                let (name, url) = crate::localllm::release_asset("ggml-org/whisper.cpp", &["whisper-bin-x64.zip"])?;
                set(|j| j.what = format!("Downloading whisper.cpp ({name})"));
                let a = d.join(&name);
                fetch(&url, &a, None)?;
                set(|j| j.what = "Unpacking whisper.cpp".into());
                unpack(&a, &d.join("whisper"))?;
                let _ = std::fs::remove_file(&a);
                if whisper_exe(&dd).is_none() {
                    bail!("whisper-cli wasn't in the release archive");
                }
            }
            if !have_ears(&dd, e.id) {
                set(|j| j.what = format!("Downloading {} ({} MB)", e.name, e.bytes / 1_000_000));
                fetch(&format!("{EARS_AT}{}", e.file), &d.join(e.file), Some(e.bytes))?;
            }
        }
        Ok(())
    })
}

fn hidden(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Text spoken in a Piper voice: 16-bit mono at `rate`.
pub fn speak(data_dir: &Path, voice_id: &str, text: &str, rate: u32) -> Result<Vec<i16>> {
    let v = voice(voice_id).ok_or_else(|| anyhow!("no such voice {voice_id}"))?;
    if !have_voice(data_dir, voice_id) {
        bail!("the voice {} isn't downloaded yet (Options, Voice companion)", v.name);
    }
    let exe = piper_exe(data_dir).ok_or_else(|| anyhow!("Piper isn't downloaded yet"))?;
    let model = voice_file(data_dir, v);
    let meta: J = std::fs::read(model.with_extension("onnx.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let src_rate = meta["audio"]["sample_rate"].as_u64().unwrap_or(22050) as u32;
    let mut cmd = Command::new(&exe);
    cmd.arg("--model").arg(&model).arg("--output_raw").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Some(p) = exe.parent() {
        cmd.current_dir(p);
    }
    hidden(&mut cmd);
    let mut child = cmd.spawn().context("starting Piper")?;
    {
        let mut si = child.stdin.take().ok_or_else(|| anyhow!("no stdin"))?;
        // One line: Piper speaks each line it's given.
        si.write_all(text.replace(['\r', '\n'], " ").as_bytes())?;
        si.write_all(b"\n")?;
    }
    let mut raw = Vec::new();
    child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?.take(60_000_000).read_to_end(&mut raw)?;
    let _ = child.wait();
    if raw.len() < 200 {
        bail!("Piper made no sound");
    }
    let pcm: Vec<i16> = raw.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    Ok(resample(&pcm, src_rate, rate))
}

/// Linear resampling: plenty for speech.
pub fn resample(pcm: &[i16], from: u32, to: u32) -> Vec<i16> {
    if from == to || pcm.is_empty() {
        return pcm.to_vec();
    }
    let n = (pcm.len() as u64 * to as u64 / from as u64) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * from as f64 / to as f64;
            let k = x as usize;
            let f = x - k as f64;
            let a = pcm[k.min(pcm.len() - 1)] as f64;
            let b = pcm[(k + 1).min(pcm.len() - 1)] as f64;
            (a + (b - a) * f).round() as i16
        })
        .collect()
}

/// What was said (16 kHz mono), heard by whisper.cpp on this PC.
pub fn hear(data_dir: &Path, ears_id: &str, samples: &[i16]) -> Result<String> {
    let e = ears(ears_id).ok_or_else(|| anyhow!("no such ears"))?;
    if !have_ears(data_dir, ears_id) {
        bail!("{} isn't downloaded yet (Options, Voice companion)", e.name);
    }
    let exe = whisper_exe(data_dir).ok_or_else(|| anyhow!("whisper.cpp isn't downloaded yet"))?;
    let wav = std::env::temp_dir().join(format!("starscreen-heard-{}.wav", std::process::id()));
    std::fs::write(&wav, crate::voiceaudio::wav(samples, 16000))?;
    let threads = std::thread::available_parallelism().map(|n| n.get().clamp(2, 8)).unwrap_or(4);
    let mut cmd = Command::new(&exe);
    cmd.arg("-m").arg(dir(data_dir).join(e.file)).arg("-f").arg(&wav).args(["-l", "en", "-nt", "-np", "-t", &threads.to_string()]).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Some(p) = exe.parent() {
        cmd.current_dir(p);
    }
    hidden(&mut cmd);
    let out = cmd.output().context("running whisper.cpp")?;
    let _ = std::fs::remove_file(&wav);
    let text = String::from_utf8_lossy(&out.stdout);
    // Whisper marks silence and noise in brackets: "[BLANK_AUDIO]", "(wind blowing)".
    let said: String = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('[') && !l.starts_with('(')).collect::<Vec<_>>().join(" ");
    Ok(said.trim().to_owned())
}

/// Takes a voice or ears off this PC.
pub fn remove(data_dir: &Path, voice_id: Option<&str>, ears_id: Option<&str>) -> Result<()> {
    if let Some(v) = voice_id.and_then(voice) {
        let f = voice_file(data_dir, v);
        for p in [f.clone(), f.with_extension("onnx.json"), f.with_extension("part")] {
            if p.exists() {
                std::fs::remove_file(p)?;
            }
        }
    }
    if let Some(e) = ears_id.and_then(ears) {
        let f = dir(data_dir).join(e.file);
        for p in [f.clone(), f.with_extension("part")] {
            if p.exists() {
                std::fs::remove_file(p)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_speech() {
        let pcm: Vec<i16> = (0..22050).map(|i| ((i as f64 * 0.05).sin() * 10000.0) as i16).collect();
        let out = resample(&pcm, 22050, 16000);
        assert_eq!(out.len(), 16000);
        assert_eq!(resample(&pcm, 16000, 16000).len(), pcm.len());
    }
}
