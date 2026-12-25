//! `starscreen-bridge --flash`: flashes a panel over USB, no Python or esptool needed.
//!
//! Lists the serial ports with what's on them, finds the chip, picks the matching image from the
//! `firmware` folder next to the exe (asking which board only where two boards share a chip), and
//! writes it at 0x0 with a progress bar.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serialport::{SerialPortInfo, SerialPortType};

use crate::update::flash::{self, Chip};

pub struct Board {
    pub id: &'static str,
    pub name: &'static str,
    pub chip: Chip,
}

pub const BOARDS: &[Board] = &[
    Board { id: "waveshare7", name: "Waveshare ESP32-S3-Touch-LCD-7 (7\")", chip: Chip::Esp32s3 },
    Board { id: "crow70", name: "Elecrow CrowPanel Advance 7.0\"", chip: Chip::Esp32s3 },
    Board { id: "crow50", name: "Elecrow CrowPanel Advance 5.0\"", chip: Chip::Esp32s3 },
    Board { id: "crow35", name: "Elecrow CrowPanel Advance 3.5\"", chip: Chip::Esp32s3 },
    Board { id: "waveshare43", name: "Waveshare ESP32-S3-Touch-LCD-4.3 (4.3\")", chip: Chip::Esp32s3 },
    Board { id: "sunton70", name: "Sunton ESP32-8048S070C (7\")", chip: Chip::Esp32s3 },
    Board { id: "sunton50", name: "Sunton ESP32-8048S050C (5\")", chip: Chip::Esp32s3 },
    Board { id: "guition50", name: "Guition JC8048W550 (5\", 800x480)", chip: Chip::Esp32s3 },
    Board { id: "guition43", name: "Guition JC4827W543C (4.3\", 480x272)", chip: Chip::Esp32s3 },
    Board { id: "round21", name: "Waveshare ESP32-S3-Touch-LCD-2.1 round gauge", chip: Chip::Esp32s3 },
    Board { id: "cyd40", name: "CYD 4.0\" side panel (ESP32-32E)", chip: Chip::Esp32 },
    Board { id: "cyd28", name: "CYD 2.8\" button box (ESP32-2432S028R)", chip: Chip::Esp32 },
    Board { id: "t4s3", name: "LILYGO T4-S3 2.41\" AMOLED", chip: Chip::Esp32s3 },
    Board { id: "wsamoled241", name: "Waveshare ESP32-S3-Touch-AMOLED-2.41", chip: Chip::Esp32s3 },
    Board { id: "ticker_wsmatrix", name: "LED ticker: Waveshare ESP32-S3-RGB-Matrix board + HUB75 panels", chip: Chip::Esp32s3 },
    Board { id: "ticker_s3", name: "LED ticker: any ESP32-S3 wired to HUB75 panels", chip: Chip::Esp32s3 },
    Board { id: "tdisplayp4", name: "LILYGO T-Display-P4 (TFT or AMOLED)", chip: Chip::Esp32p4 },
    Board { id: "guitionp4", name: "Guition JC1060P470 (7\" ESP32-P4, 1024x600)", chip: Chip::Esp32p4 },
    Board { id: "tab5", name: "M5Stack Tab5 (5\" ESP32-P4, 1280x720)", chip: Chip::Esp32p4 },
    Board { id: "ws7b", name: "Waveshare ESP32-P4-WIFI6-Touch-LCD-7B (7\", 1024x600)", chip: Chip::Esp32p4 },
];

pub fn board(id: &str) -> Option<&'static Board> {
    BOARDS.iter().find(|b| b.id == id)
}

pub fn boards_json() -> serde_json::Value {
    serde_json::Value::Array(
        BOARDS.iter().map(|b| serde_json::json!({"id": b.id, "name": b.name, "chip": chip_name(b.chip)})).collect(),
    )
}

/// The whole image for a board (flashed at 0x0): the newest GitHub release's, checked against its
/// SHA256SUMS. Only when GitHub can't be reached does it fall back to the firmware folder that came
/// with StarScreen: those images are as old as the download they came in, and flashing them over and
/// over looked like an update that never took.
pub fn image_for(id: &str, updater: &crate::update::Updater, say: impl Fn(&str)) -> Result<Vec<u8>> {
    let name = format!("StarScreen-{id}.bin");
    let from_github = (|| -> Result<(Vec<u8>, String)> {
        if updater.latest().is_none() {
            updater.check(true)?;
        }
        let version = updater.latest().map(|r| r.version).unwrap_or_default();
        say(&format!("Downloading StarScreen {version} for this panel from GitHub"));
        Ok((updater.download_aside(&name)?, version))
    })();
    let data = match from_github {
        Ok((data, version)) => {
            tracing::info!(board = id, version, "flashing the release's firmware");
            data
        }
        Err(e) => {
            let local = firmware_dir().join(&name);
            if !local.is_file() {
                return Err(e.context(format!("couldn't download {name}")));
            }
            tracing::warn!("couldn't download {name} ({e:#}); using {}", local.display());
            say(&format!("GitHub can't be reached: flashing the copy that came with StarScreen ({})", local.display()));
            std::fs::read(&local).with_context(|| format!("can't read {}", local.display()))?
        }
    };
    if !is_full_image(&data) {
        bail!("the image for {id} isn't a flashable ESP32 image");
    }
    Ok(data)
}

/// A whole flash image (written at 0x0): the bootloader where the chip looks for it (0x0 on the
/// ESP32-S3, 0x1000 on the original ESP32, 0x2000 on the ESP32-P4; padding before it) and the
/// partition table at 0x8000. An app on its own (from 0x10000) passes too, for files picked by hand.
pub fn is_full_image(data: &[u8]) -> bool {
    let at = |i: usize| data.get(i).copied();
    let boot = [0x0, 0x1000, 0x2000].iter().any(|&o| at(o) == Some(0xE9));
    (boot && at(0x8000) == Some(0xAA)) || at(0) == Some(0xE9)
}

/// What a USB serial port probably is, from its USB ids.
pub fn describe(p: &SerialPortInfo) -> (String, bool) {
    match &p.port_type {
        SerialPortType::UsbPort(u) => {
            let what = match (u.vid, u.pid) {
                (0x303A, 0x1001) => "Espressif ESP32-S3 native USB (Waveshare 7\" \"USB\" port, CrowPanel)".to_owned(),
                (0x303A, _) => "Espressif USB".to_owned(),
                (0x1A86, 0x55D3) | (0x1A86, 0x55D4) => "WCH CH343 USB-serial (Waveshare 7\" \"UART\" port)".to_owned(),
                (0x1A86, 0x7523) => "WCH CH340 USB-serial (CYD, CrowPanel, Sunton)".to_owned(),
                (0x1A86, _) => "WCH CH34x USB-serial".to_owned(),
                (0x10C4, _) => "Silicon Labs CP210x USB-serial".to_owned(),
                (0x0403, _) => "FTDI USB-serial".to_owned(),
                _ => u.product.clone().unwrap_or_else(|| "USB serial device".to_owned()),
            };
            let likely = matches!(u.vid, 0x303A | 0x1A86 | 0x10C4);
            let mut s = format!("{what}  [{:04X}:{:04X}]", u.vid, u.pid);
            if let Some(m) = u.manufacturer.as_deref().filter(|m| !m.is_empty()) {
                if !what.contains(m) {
                    s.push_str(&format!("  {m}"));
                }
            }
            (s, likely)
        }
        SerialPortType::BluetoothPort => ("Bluetooth serial".to_owned(), false),
        SerialPortType::PciPort => ("Built-in serial port".to_owned(), false),
        SerialPortType::Unknown => ("Serial port".to_owned(), false),
    }
}

fn ask(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line)? == 0 {
        bail!("no answer");
    }
    Ok(line.trim().to_owned())
}

fn pick_port(given: Option<&str>) -> Result<String> {
    let mut ports = serialport::available_ports().unwrap_or_default();
    ports.sort_by_key(|p| port_sort_key(&p.port_name));
    if let Some(g) = given {
        return Ok(normalize(g));
    }
    if ports.is_empty() {
        bail!("no serial ports found. Plug the panel in with a USB cable that carries data (some only charge).");
    }
    println!("Serial ports:");
    let mut likely = Vec::new();
    for (i, p) in ports.iter().enumerate() {
        let (what, l) = describe(p);
        if l {
            likely.push(i);
        }
        println!("  {:>2}  {:<13} {}{}", i + 1, p.port_name, what, if l { "   <- likely a panel" } else { "" });
    }
    println!();
    let default = (likely.len() == 1).then(|| likely[0]);
    let prompt = match default {
        Some(d) => format!("Which port? [1-{}, or a port name; Enter = {}]: ", ports.len(), ports[d].port_name),
        None => format!("Which port? [1-{}, or a port name]: ", ports.len()),
    };
    let a = ask(&prompt)?;
    if a.is_empty() {
        return default.map(|d| ports[d].port_name.clone()).ok_or_else(|| anyhow!("no port chosen"));
    }
    if let Ok(n) = a.parse::<usize>() {
        if (1..=ports.len()).contains(&n) {
            return Ok(ports[n - 1].port_name.clone());
        }
    }
    Ok(normalize(&a))
}

/// Orders COM3 before COM10 and /dev/ttyACM0 before /dev/ttyUSB0.
pub fn port_sort_key(name: &str) -> (String, u32) {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (head, num) = name.split_at(name.len() - digits);
    (head.to_owned(), num.parse().unwrap_or(0))
}

/// Why a port won't open, with what to do about the usual Linux cause.
pub fn open_error(port: &str, e: &serialport::Error) -> String {
    let denied = matches!(e.kind(), serialport::ErrorKind::Io(std::io::ErrorKind::PermissionDenied)) || e.to_string().contains("ermission denied");
    if denied && !cfg!(windows) {
        format!(
            "can't open {port}: permission denied. Run the installer's udev step (sudo ./install.sh --udev) and plug the panel in again, \
             or add yourself to the dialout group (uucp on Arch) and sign in again"
        )
    } else {
        format!("can't open {port}: {e}")
    }
}

/// "23", "com23" and "COM23" all mean COM23 on Windows; "ttyACM0" means /dev/ttyACM0 on Linux.
pub fn normalize(a: &str) -> String {
    let a = a.trim();
    if !cfg!(windows) && !a.is_empty() && !a.contains('/') {
        // "ttyACM0" means /dev/ttyACM0.
        return format!("/dev/{a}");
    }
    if cfg!(windows) {
        if a.chars().all(|c| c.is_ascii_digit()) && !a.is_empty() {
            return format!("COM{a}");
        }
        if a.len() > 3 && a[..3].eq_ignore_ascii_case("com") {
            return format!("COM{}", &a[3..]);
        }
    }
    a.to_owned()
}

fn firmware_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    for d in [dir.join("firmware"), PathBuf::from("firmware")] {
        if d.is_dir() {
            return d;
        }
    }
    dir.join("firmware")
}

pub fn chip_name(c: Chip) -> &'static str {
    match c {
        Chip::Esp32 => "ESP32",
        Chip::Esp32s3 => "ESP32-S3",
        Chip::Esp32p4 => "ESP32-P4",
        _ => "another ESP32 chip",
    }
}

pub fn run(file: Option<PathBuf>, port: Option<&str>, board: Option<&str>, yes: bool) -> Result<()> {
    println!("StarScreen panel flasher\n");
    let port = pick_port(port)?;
    println!("\nConnecting to {port}... (if this fails: hold BOOT, tap RESET, let go of BOOT, then try again)");
    let flasher = flash::connect(&port).map_err(|e| {
        let msg = e.to_string();
        if msg.contains("Access is denied") || msg.contains("busy") || msg.contains("denied") {
            anyhow!("{port} is in use. Close the StarScreen bridge (and any serial monitor) and try again.")
        } else {
            e
        }
    })?;
    let chip = flasher.chip();
    println!("Found {} on {port}.", chip_name(chip));

    let (image, label) = match file {
        Some(f) => {
            let name = f.display().to_string();
            (f, name)
        }
        None => {
            let fits: Vec<&Board> = BOARDS.iter().filter(|b| b.chip == chip).collect();
            let b = match (board, fits.len()) {
                (Some(id), _) => BOARDS.iter().find(|b| b.id == id).ok_or_else(|| anyhow!("unknown board {id}: see the list in Flash a panel"))?,
                (None, 0) => bail!("StarScreen has no firmware for {} boards", chip_name(chip)),
                (None, 1) => fits[0],
                (None, _) => {
                    println!();
                    for (i, b) in fits.iter().enumerate() {
                        println!("  {}  {}", i + 1, b.name);
                    }
                    let a = ask(&format!("Which board is it? [1-{}]: ", fits.len()))?;
                    let n: usize = a.parse().ok().filter(|n| (1..=fits.len()).contains(n)).ok_or_else(|| anyhow!("no board chosen"))?;
                    fits[n - 1]
                }
            };
            if b.chip != chip {
                bail!("{} has an {}, but this board is {}", b.name, chip_name(b.chip), chip_name(chip));
            }
            (firmware_dir().join(format!("StarScreen-{}.bin", b.id)), b.name.to_owned())
        }
    };
    let data = std::fs::read(&image).with_context(|| format!("can't read {}", image.display()))?;
    if !is_full_image(&data) {
        bail!("{} isn't a flashable ESP32 image", image.display());
    }
    println!("\nImage: {} ({} KB)", image.display(), data.len() / 1024);
    if !yes {
        let a = ask(&format!("Flash {label} on {port}? This replaces what's on it and resets the panel's settings. [Y/n]: "))?;
        if a.eq_ignore_ascii_case("n") || a.eq_ignore_ascii_case("no") {
            bail!("cancelled");
        }
    }
    let mut last = usize::MAX;
    flash::write(flasher, 0x0, &data, |done, total| {
        let pct = done * 100 / total.max(1);
        if pct != last {
            last = pct;
            let bar = "#".repeat(pct / 4);
            print!("\r  [{bar:<25}] {pct:>3}%");
            let _ = io::stdout().flush();
        }
    })?;
    println!("\n\nDone. The panel restarts by itself (press RESET if it doesn't).");
    println!("Next: start StarScreen. Later updates come from Settings > Updates on the panel.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_names() {
        if cfg!(windows) {
            assert_eq!(normalize("23"), "COM23");
            assert_eq!(normalize("com7"), "COM7");
        } else {
            assert_eq!(normalize("ttyACM0"), "/dev/ttyACM0");
        }
        let mut v = vec!["COM10", "COM3", "/dev/ttyUSB0", "/dev/ttyACM1", "/dev/ttyACM0"];
        v.sort_by_key(|n| port_sort_key(n));
        assert_eq!(v, ["/dev/ttyACM0", "/dev/ttyACM1", "/dev/ttyUSB0", "COM3", "COM10"]);
        assert_eq!(normalize("/dev/ttyACM0"), "/dev/ttyACM0");
    }
}

#[cfg(test)]
mod image_tests {
    use super::is_full_image;

    fn image(boot: usize) -> Vec<u8> {
        let mut d = vec![0xFF; 0x11000];
        d[boot] = 0xE9;
        d[0x8000] = 0xAA;
        d[0x10000] = 0xE9;
        d
    }

    #[test]
    fn bootloaders_where_each_chip_keeps_them() {
        assert!(is_full_image(&image(0x0)));     // ESP32-S3
        assert!(is_full_image(&image(0x1000)));  // ESP32 (the CYDs)
        assert!(is_full_image(&image(0x2000)));  // ESP32-P4
        assert!(!is_full_image(&vec![0xFF; 0x11000]));
        assert!(!is_full_image(b"<html>not firmware</html>"));
    }
}
