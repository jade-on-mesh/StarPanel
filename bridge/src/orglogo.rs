//! Your theme's boot logo (2.0): an org's logo (uploaded, or the main organization's from an RSI
//! citizen page) that fades in when a ship powers up on a panel using your theme.
//!
//! Logos are always see-through: a picture with no transparency of its own (a JPG, a logo on a
//! solid square) has its background taken out, from the edges in, so colours inside the logo
//! stay. It goes to the panels as picture kind 8 in LVGL's RGB565A8 (16-bit colours, then one
//! opacity byte a pixel), so it's cut out on any theme's ground.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, bail, Result};

use crate::planet::PlanetTex;

/// The biggest side on the panels (their picture slots take 200 × 200).
pub const SIDE: u32 = 200;

/// A logo ready to blend: RGBA, at most SIDE on its longer side.
#[derive(Clone)]
pub struct Logo {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("mytheme_logo.bin")
}

static CACHE: Mutex<Option<(Arc<Logo>, Option<Arc<PlanetTex>>)>> = Mutex::new(None);
static LOADED: Mutex<bool> = Mutex::new(false);

/// Decodes PNG (with its transparency), JPEG or WebP to RGBA.
pub fn decode(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h, rgba) = if bytes.starts_with(b"RIFF") {
        let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| anyhow!("webp: {e}"))?;
        let (w, h) = d.dimensions();
        let alpha = d.has_alpha();
        let mut buf = vec![0u8; d.output_buffer_size().ok_or_else(|| anyhow!("webp too large"))?];
        d.read_image(&mut buf).map_err(|e| anyhow!("webp: {e}"))?;
        let rgba: Vec<u8> = if alpha { buf } else { buf.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect() };
        (w, h, rgba)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut d = jpeg_decoder::Decoder::new(std::io::Cursor::new(bytes));
        let px = d.decode().map_err(|e| anyhow!("jpeg: {e}"))?;
        let info = d.info().ok_or_else(|| anyhow!("jpeg without a size"))?;
        let rgba: Vec<u8> = match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => px.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&v| [v, v, v, 255]).collect(),
            jpeg_decoder::PixelFormat::L16 => px.chunks(2).flat_map(|v| [v[0], v[0], v[0], 255]).collect(),
            jpeg_decoder::PixelFormat::CMYK32 => px
                .chunks(4)
                .flat_map(|c| {
                    let k = 255 - c[3] as u32;
                    [((255 - c[0] as u32) * k / 255) as u8, ((255 - c[1] as u32) * k / 255) as u8, ((255 - c[2] as u32) * k / 255) as u8, 255]
                })
                .collect(),
        };
        (info.width as u32, info.height as u32, rgba)
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
        let mut r = dec.read_info()?;
        let mut buf = vec![0u8; r.output_buffer_size()];
        let info = r.next_frame(&mut buf)?;
        let ch = info.color_type.samples();
        let rgba: Vec<u8> = buf[..info.buffer_size()]
            .chunks(ch)
            .flat_map(|p| match ch {
                4 => [p[0], p[1], p[2], p[3]],
                3 => [p[0], p[1], p[2], 255],
                2 => [p[0], p[0], p[0], p[1]],
                _ => [p[0], p[0], p[0], 255],
            })
            .collect();
        (info.width, info.height, rgba)
    } else {
        bail!("not a PNG, JPEG or WebP picture");
    };
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        bail!("an empty picture");
    }
    Ok((w, h, rgba))
}

/// True when the picture has transparency of its own worth keeping (over 1% of it see-through).
fn has_alpha(rgba: &[u8]) -> bool {
    let n = rgba.len() / 4;
    rgba.chunks(4).filter(|p| p[3] < 250).count() * 100 > n
}

fn dist(a: [u8; 3], b: [u8; 3]) -> f32 {
    let d = |i: usize| a[i] as f32 - b[i] as f32;
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// Takes the background out of an opaque picture: the colour most of its edge shares, flooded
/// in from the edge (so the same colour inside the logo stays), with a soft rim.
pub fn cut_background(w: u32, h: u32, rgba: &mut [u8]) {
    let (w, h) = (w as usize, h as usize);
    let at = |x: usize, y: usize| (y * w + x) * 4;
    // The edge's usual colour: the most common, in coarse bins.
    let mut bins = std::collections::HashMap::<(u8, u8, u8), (u32, [u32; 3])>::new();
    let mut edge = |x: usize, y: usize| {
        let i = at(x, y);
        let c = [rgba[i], rgba[i + 1], rgba[i + 2]];
        let e = bins.entry((c[0] >> 4, c[1] >> 4, c[2] >> 4)).or_default();
        e.0 += 1;
        for k in 0..3 {
            e.1[k] += c[k] as u32;
        }
    };
    for x in 0..w {
        edge(x, 0);
        edge(x, h - 1);
    }
    for y in 0..h {
        edge(0, y);
        edge(w - 1, y);
    }
    let Some((_, (n, sum))) = bins.into_iter().max_by_key(|(_, (n, _))| *n) else { return };
    let key = [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8];
    // Within NEAR it's background; NEAR..FAR fades (anti-aliased edges); past FAR it's the logo.
    const NEAR: f32 = 28.0;
    const FAR: f32 = 80.0;
    let mut seen = vec![false; w * h];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for x in 0..w {
        stack.push((x, 0));
        stack.push((x, h - 1));
    }
    for y in 0..h {
        stack.push((0, y));
        stack.push((w - 1, y));
    }
    while let Some((x, y)) = stack.pop() {
        if seen[y * w + x] {
            continue;
        }
        seen[y * w + x] = true;
        let i = at(x, y);
        let d = dist([rgba[i], rgba[i + 1], rgba[i + 2]], key);
        if d >= FAR {
            continue;
        }
        if d <= NEAR {
            rgba[i + 3] = 0;
            if x > 0 { stack.push((x - 1, y)); }
            if x + 1 < w { stack.push((x + 1, y)); }
            if y > 0 { stack.push((x, y - 1)); }
            if y + 1 < h { stack.push((x, y + 1)); }
        } else {
            // The rim: partly see-through, and the background's colour taken back out of it.
            let a = (d - NEAR) / (FAR - NEAR);
            rgba[i + 3] = (a * 255.0) as u8;
            for k in 0..3 {
                let v = (rgba[i + k] as f32 - key[k] as f32 * (1.0 - a)) / a.max(0.05);
                rgba[i + k] = v.clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Trims the see-through margin, then shrinks (area-averaged, weighted by opacity) so the longer
/// side is at most SIDE.
pub fn fit(w: u32, h: u32, rgba: &[u8]) -> Logo {
    let (w, h) = (w as usize, h as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] > 8 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 {
        (x0, y0, x1, y1) = (0, 0, w - 1, h - 1);
    }
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let s = (SIDE as f64 / cw.max(ch) as f64).min(1.0);
    let (ow, oh) = (((cw as f64 * s).round() as usize).max(1), ((ch as f64 * s).round() as usize).max(1));
    let mut out = vec![0u8; ow * oh * 4];
    for oy in 0..oh {
        let (sy0, sy1) = (y0 + oy * ch / oh, (y0 + (oy + 1) * ch / oh).max(y0 + oy * ch / oh + 1));
        for ox in 0..ow {
            let (sx0, sx1) = (x0 + ox * cw / ow, (x0 + (ox + 1) * cw / ow).max(x0 + ox * cw / ow + 1));
            let (mut r, mut g, mut b, mut a, mut n) = (0f64, 0f64, 0f64, 0f64, 0f64);
            for sy in sy0..sy1.min(h) {
                for sx in sx0..sx1.min(w) {
                    let i = (sy * w + sx) * 4;
                    let al = rgba[i + 3] as f64;
                    r += rgba[i] as f64 * al;
                    g += rgba[i + 1] as f64 * al;
                    b += rgba[i + 2] as f64 * al;
                    a += al;
                    n += 1.0;
                }
            }
            let o = (oy * ow + ox) * 4;
            if a > 0.0 {
                out[o] = (r / a) as u8;
                out[o + 1] = (g / a) as u8;
                out[o + 2] = (b / a) as u8;
            }
            out[o + 3] = (a / n.max(1.0)) as u8;
        }
    }
    Logo { w: ow as u32, h: oh as u32, rgba: out }
}

/// From a picture's bytes to a logo: always see-through, trimmed and sized for the panels.
pub fn prepare(bytes: &[u8]) -> Result<Logo> {
    let (w, h, mut rgba) = decode(bytes)?;
    if (w as u64) * (h as u64) > 40_000_000 {
        bail!("that picture is too big ({w} × {h})");
    }
    if !has_alpha(&rgba) {
        cut_background(w, h, &mut rgba);
    }
    Ok(fit(w, h, &rgba))
}

/// Saves a new logo (the picture as it came) and makes it current.
pub fn save(data_dir: &Path, bytes: &[u8]) -> Result<Arc<Logo>> {
    let logo = Arc::new(prepare(bytes)?);
    std::fs::write(file(data_dir), bytes)?;
    *CACHE.lock().expect("logo") = Some((Arc::clone(&logo), None));
    *LOADED.lock().expect("logo") = true;
    Ok(logo)
}

pub fn delete(data_dir: &Path) {
    let _ = std::fs::remove_file(file(data_dir));
    *CACHE.lock().expect("logo") = None;
    *LOADED.lock().expect("logo") = true;
}

pub fn current(data_dir: &Path) -> Option<Arc<Logo>> {
    let mut loaded = LOADED.lock().expect("logo");
    if !*loaded {
        *loaded = true;
        if let Some(l) = std::fs::read(file(data_dir)).ok().and_then(|b| prepare(&b).ok()) {
            *CACHE.lock().expect("logo") = Some((Arc::new(l), None));
        }
    }
    CACHE.lock().expect("logo").as_ref().map(|(l, _)| Arc::clone(l))
}

fn rev_now() -> i32 {
    static N: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_secs() % 1_000_000_000) as i32;
    secs.wrapping_add(N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).max(1)
}

/// RGB565 colours, then the opacity bytes two to a word.
pub fn pack(logo: &Logo) -> Vec<u16> {
    let n = (logo.w * logo.h) as usize;
    let mut px: Vec<u16> = Vec::with_capacity(n + n.div_ceil(2));
    px.extend(logo.rgba.chunks(4).map(|p| ((u16::from(p[0]) >> 3) << 11) | ((u16::from(p[1]) >> 2) << 5) | (u16::from(p[2]) >> 3)));
    let alpha: Vec<u8> = logo.rgba.chunks(4).map(|p| p[3]).collect();
    px.extend(alpha.chunks(2).map(|a| u16::from(a[0]) | (u16::from(*a.get(1).unwrap_or(&0)) << 8)));
    px
}

/// The logo as picture kind 8: w×h RGB565 colours, then w×h opacity bytes packed two to a
/// word (low byte first), which the wire sends as the bytes in order: LVGL's RGB565A8.
pub fn picture(data_dir: &Path) -> Option<Arc<PlanetTex>> {
    let logo = current(data_dir)?;
    let mut g = CACHE.lock().expect("logo");
    let (l, made) = g.as_mut()?;
    if !Arc::ptr_eq(l, &logo) {
        return None;
    }
    if let Some(t) = made {
        return Some(Arc::clone(t));
    }
    let t = Arc::new(PlanetTex { kind: 8, rev: rev_now(), w: logo.w as u16, h: logo.h as u16, lat0: 0.0, lon0: 0.0, dlat: 0.0, dlon: 0.0, px: Arc::new(pack(&logo)) });
    *made = Some(Arc::clone(&t));
    Some(t)
}

// ---- When it shows (bootlogo.json) ---------------------------------------------------------------

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(default)]
pub struct Boot {
    /// On your own theme's power-up.
    pub on_mine: bool,
    /// On every theme's power-up, the makers' too.
    pub on_all: bool,
    /// Under the logo (your org's name), or alone on panels that take no pictures.
    pub text: String,
    /// The RSI handle the logo came from, if it did.
    pub rsi_handle: String,
}

static BOOT: Mutex<Option<Boot>> = Mutex::new(None);

fn boot_file(data_dir: &Path) -> PathBuf {
    data_dir.join("bootlogo.json")
}

pub fn boot(data_dir: &Path) -> Boot {
    let mut g = BOOT.lock().expect("boot logo");
    g.get_or_insert_with(|| std::fs::read_to_string(boot_file(data_dir)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()).clone()
}

pub fn save_boot(data_dir: &Path, mut b: Boot) -> Result<Boot> {
    b.text = crate::wire::truncate_utf8(b.text.trim(), 40).to_owned();
    b.rsi_handle = b.rsi_handle.trim().to_owned();
    if !valid_handle(&b.rsi_handle) {
        b.rsi_handle.clear();
    }
    std::fs::write(boot_file(data_dir), serde_json::to_string_pretty(&b)?)?;
    *BOOT.lock().expect("boot logo") = Some(b.clone());
    Ok(b)
}

/// The fields and the picture the panels need for the power-up.
pub fn publish(data_dir: &Path, snap: &mut crate::snapshot::Snapshot) -> Option<Arc<PlanetTex>> {
    use crate::fields_gen::id;
    use crate::wire::Value;
    let b = boot(data_dir);
    let mode = i32::from(b.on_mine) | (i32::from(b.on_all) << 1);
    snap.put(id::UTHEME_BOOT, Value::I32(mode));
    snap.put(id::UTHEME_BOOT_TEXT, if mode != 0 && !b.text.is_empty() { Value::Str(b.text.clone()) } else { Value::Absent });
    let pic = if mode != 0 { picture(data_dir) } else { None };
    snap.put(id::UTHEME_LOGO_REV, pic.as_ref().map_or(Value::Absent, |t| Value::I32(t.rev)));
    pic
}

/// The logo as a PNG (with its transparency), for the app.
pub fn png(logo: &Logo) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, logo.w, logo.h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        if let Ok(mut w) = e.write_header() {
            let _ = w.write_image_data(&logo.rgba);
        }
    }
    out
}

// ---- The main organization from an RSI citizen page -------------------------------------------

/// What an RSI citizen page says of the main organization.
#[derive(Debug, Clone, PartialEq)]
pub struct MainOrg {
    pub name: String,
    pub sid: String,
    /// The logo's address on robertsspaceindustries.com.
    pub logo: String,
}

pub fn valid_handle(h: &str) -> bool {
    !h.is_empty() && h.len() <= 60 && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&#039;", "'").replace("&#39;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").trim().to_owned()
}

/// Reads the "Main organization" box of a citizen page.
pub fn parse_main_org(html: &str) -> Result<MainOrg> {
    let start = html.find("class=\"main-org").ok_or_else(|| anyhow!("no main organization on that profile"))?;
    let tag_end = html[start..].find('>').map_or(start, |i| start + i);
    let head = &html[start..tag_end];
    // Hidden or redacted: the page shows no org.
    if head.contains("visibility-R") || head.contains("visibility-H") {
        bail!("that profile keeps its main organization hidden");
    }
    let block = &html[start..(start + 6000).min(html.len())];
    let block = &block[..block.find("deco-separator").unwrap_or(block.len())];
    let between = |s: &str, a: &str, b: &str| -> Option<String> {
        let i = s.find(a)? + a.len();
        let j = s[i..].find(b)? + i;
        Some(s[i..j].to_owned())
    };
    let img = between(block, "<img src=\"", "\"").ok_or_else(|| anyhow!("the main organization has no logo"))?;
    let sid = between(block, "href=\"/orgs/", "\"").unwrap_or_default();
    let name = block
        .find("class=\"value")
        .and_then(|i| between(&block[i..], ">", "<"))
        .map(|n| unescape(&n))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| sid.clone());
    let logo = if img.starts_with("http") { img } else { format!("https://robertsspaceindustries.com{img}") };
    if !logo.starts_with("https://robertsspaceindustries.com/") && !logo.starts_with("https://cdn.robertsspaceindustries.com/") {
        bail!("the logo isn't on the RSI site");
    }
    Ok(MainOrg { name, sid, logo })
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(30))
        .user_agent(concat!("StarScreen/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn get(agent: &ureq::Agent, url: &str, cap: u64) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    agent.get(url).call()?.into_reader().take(cap).read_to_end(&mut b)?;
    Ok(b)
}

/// Looks up a citizen's main organization and saves its logo. Its full-size picture first (for
/// a sharp logo), else the page's own smaller one.
pub fn from_rsi(data_dir: &Path, handle: &str) -> Result<(MainOrg, Arc<Logo>)> {
    if !valid_handle(handle) {
        bail!("an RSI handle is letters, numbers, - and _");
    }
    let a = agent();
    let html = String::from_utf8_lossy(&get(&a, &format!("https://robertsspaceindustries.com/en/citizens/{handle}"), 3_000_000)?).into_owned();
    if html.contains("<title>404") || !html.contains("citizen") {
        bail!("no citizen called {handle}");
    }
    let org = parse_main_org(&html)?;
    let full = org.logo.replacen("/heap_infobox/", "/source/", 1);
    let bytes = (full != org.logo).then(|| get(&a, &full, 12_000_000).ok()).flatten().filter(|b| decode(b).is_ok());
    let bytes = match bytes {
        Some(b) => b,
        None => get(&a, &org.logo, 3_000_000)?,
    };
    let logo = save(data_dir, &bytes)?;
    Ok((org, logo))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<div class="main-org right-col visibility-V"> <span class="title">Main organization </span> <div class="inner clearfix"> <div class="thumb"> <a href="/orgs/BLKSLEGION"><img src="/media/m31fibr60w969r/heap_infobox/BLKSLEGION-Logo.png"></a> </div> <div class="info"> <p class="entry"> <a href="/orgs/BLKSLEGION" class="value data8" style="background-position:-142px center">Black Star</a> </p> <p class="entry"> <span class="label data9">Spectrum Identification (SID)</span> <strong class="value data3">BLKSLEGION</strong> </p> </div> </div> <span class="deco-separator top"></span></div>"#;

    #[test]
    fn reads_the_main_org() {
        let o = parse_main_org(PAGE).unwrap();
        assert_eq!(o.name, "Black Star");
        assert_eq!(o.sid, "BLKSLEGION");
        assert_eq!(o.logo, "https://robertsspaceindustries.com/media/m31fibr60w969r/heap_infobox/BLKSLEGION-Logo.png");
    }

    #[test]
    fn a_hidden_org_is_refused() {
        assert!(parse_main_org(&PAGE.replace("visibility-V", "visibility-R")).is_err());
        assert!(parse_main_org("<html>no org</html>").is_err());
    }

    #[test]
    fn handles_are_checked() {
        assert!(valid_handle("JadeStarwatcher"));
        assert!(!valid_handle("../x") && !valid_handle("a b") && !valid_handle(""));
    }

    #[test]
    fn an_opaque_logo_loses_its_background_but_keeps_its_inside() {
        // 40×40 white square, a red ring, white inside the ring.
        let (w, h) = (40u32, 40u32);
        let mut px = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let d = (((x as f32 - 19.5).powi(2) + (y as f32 - 19.5).powi(2)).sqrt() - 12.0).abs();
                if d < 3.0 {
                    let i = ((y * w + x) * 4) as usize;
                    px[i] = 200;
                    px[i + 1] = 20;
                    px[i + 2] = 20;
                }
            }
        }
        cut_background(w, h, &mut px);
        let a = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize];
        assert_eq!(a(0, 0), 0, "the corner is see-through");
        assert_eq!(a(20, 20), 255, "white inside the ring stays");
        assert_eq!(a(20, 8), 255, "the ring stays");
        let l = fit(w, h, &px);
        assert!(l.w <= 31 && l.h <= 31, "trimmed to the ring (30 across): {}×{}", l.w, l.h);
    }

    /// LOGO_IN=picture LOGO_OUT=file: writes w, h and the packed logo for the simulator's --logo,
    /// and LOGO_OUT.png as the app shows it.
    #[test]
    #[ignore]
    fn dump_for_the_simulator() {
        let (Ok(i), Ok(o)) = (std::env::var("LOGO_IN"), std::env::var("LOGO_OUT")) else { return };
        let l = prepare(&std::fs::read(i).unwrap()).unwrap();
        let mut b = Vec::new();
        b.extend_from_slice(&(l.w as u16).to_le_bytes());
        b.extend_from_slice(&(l.h as u16).to_le_bytes());
        for v in pack(&l) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(&o, b).unwrap();
        std::fs::write(format!("{o}.png"), png(&l)).unwrap();
    }

    #[test]
    fn big_logos_shrink_to_the_panels_slot() {
        let px = vec![255u8; 800 * 400 * 4];
        let l = fit(800, 400, &px);
        assert_eq!((l.w, l.h), (200, 100));
    }
}
