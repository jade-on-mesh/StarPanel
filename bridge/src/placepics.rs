//! A picture of where you are, from the Star Citizen Wiki (starcitizen.tools).
//!
//! When the game says you're somewhere new, a worker looks the place up on the wiki (and, if the
//! place has no picture, the planet or moon), takes the first picture it uses (one under a Creative
//! Commons licence first; never icons, logos, maps or placeholders), downloads a 480-pixel copy once and
//! keeps it in StarScreen's data folder with who took it and its licence. The panels show it with
//! that credit. Nothing is uploaded; the wiki only sees which page is asked for.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, SystemTime};

const API: &str = "https://starcitizen.tools/api.php";
/// The picture sent to panels: at most this size, kept to its own shape.
pub const MAX_W: u32 = 320;
pub const MAX_H: u32 = 180;
/// How long a place without a usable picture is left before it's looked up again.
const RETRY_NONE: Duration = Duration::from_secs(7 * 24 * 3600);

/// The picture for a place, as the panels get it.
#[derive(Clone)]
pub struct PlacePic {
    pub rev: i32,
    pub w: u16,
    pub h: u16,
    pub px: Arc<Vec<u16>>,
    /// "VixTheFae, CC BY 4.0, Star Citizen Wiki"
    pub credit: String,
    /// The place or body it shows.
    pub of: String,
}

#[derive(Default)]
pub struct Shown {
    pub pic: Option<Arc<PlacePic>>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
struct Entry {
    /// The wiki's file, or empty when nothing usable was found.
    file: String,
    artist: String,
    license: String,
    w: u32,
    h: u32,
    /// Seconds since 1970 when it was looked up.
    at: u64,
    /// The rule it was looked up under: a "nothing found" from an older, stricter rule is tried again.
    #[serde(default)]
    rule: u8,
}

/// Any picture the wiki uses now, not only Creative Commons ones (Jade's call, 2026-12-24).
const RULE: u8 = 2;

fn dir() -> PathBuf {
    crate::paths::data_dir().join("places")
}

/// Every photo panels have shown, with who took it and its licence, for the app's Photo credits
/// (panels show the photo alone, to give it the room). credits.json: newest first.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Credit {
    pub place: String,
    pub who: String,
    pub license: String,
    /// "Star Citizen Wiki" or "StarMap.space".
    pub source: String,
    pub link: String,
    pub at: u64,
}

fn credits_file() -> PathBuf {
    crate::paths::data_dir().join("credits.json")
}

pub fn credits() -> Vec<Credit> {
    std::fs::read(credits_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn note_credit(c: Credit) {
    let mut all = credits();
    all.retain(|x| x.link != c.link || x.place != c.place);
    all.insert(0, c);
    all.truncate(500);
    if let Ok(b) = serde_json::to_vec_pretty(&all) {
        let _ = std::fs::write(credits_file(), b);
    }
}

fn key(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("StarScreen/", env!("CARGO_PKG_VERSION"), " (https://github.com/jade-on-mesh/StarScreen)"))
        .build()
}

fn api(a: &ureq::Agent, params: &[(&str, &str)]) -> Result<Value> {
    let mut r = a.get(API).query("format", "json").query("formatversion", "2");
    for (k, v) in params {
        r = r.query(k, v);
    }
    Ok(r.call().context("the wiki didn't answer")?.into_json()?)
}

/// Strips the wiki's HTML from an artist line: `<a href="/User:X">X</a>` -> `X`.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A licence the panels may show the picture under: Creative Commons, not "no derivatives" (the
/// picture is made smaller to fit).
pub fn usable_license(l: &str) -> bool {
    let l = l.to_ascii_uppercase();
    let nd = l.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "ND");
    (l.starts_with("CC BY") || l.starts_with("CC0") || l.contains("PUBLIC DOMAIN")) && !nd
}

/// The wiki page for a place: an exact title first, else the search's first hit with the same
/// name. None when the wiki has no page of that name.
fn page_for(a: &ureq::Agent, name: &str) -> Result<Option<String>> {
    let j = api(a, &[("action", "query"), ("titles", name), ("redirects", "1")])?;
    if let Some(p) = j["query"]["pages"].as_array().and_then(|p| p.first()) {
        if p["missing"].as_bool() != Some(true) {
            if let Some(t) = p["title"].as_str() {
                return Ok(Some(t.to_owned()));
            }
        }
    }
    let j = api(a, &[("action", "query"), ("list", "search"), ("srsearch", name), ("srlimit", "5"), ("srnamespace", "0")])?;
    let want = key(name);
    Ok(j["query"]["search"].as_array().into_iter().flatten().filter_map(|h| h["title"].as_str()).find(|t| key(t) == want).map(str::to_owned))
}

/// The page's own picture, then its gallery category ("<page> images"). Not every picture on the
/// page: those include the navigation boxes' pictures of other places.
fn candidates(a: &ureq::Agent, page: &str) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let j = api(a, &[("action", "query"), ("titles", page), ("redirects", "1"), ("prop", "pageimages"), ("piprop", "name")])?;
    if let Some(p) = j["query"]["pages"].as_array().and_then(|p| p.first()) {
        if let Some(n) = p["pageimage"].as_str() {
            out.push(format!("File:{}", n.replace('_', " ")));
        }
    }
    let j = api(a, &[("action", "query"), ("list", "categorymembers"), ("cmtitle", &format!("Category:{page} images")), ("cmtype", "file"), ("cmlimit", "30")])?;
    for m in j["query"]["categorymembers"].as_array().into_iter().flatten() {
        if let Some(t) = m["title"].as_str() {
            out.push(t.to_owned());
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|t| seen.insert(t.clone()));
    // Not icons, logos, maps or placeholders.
    out.retain(|t| {
        let l = t.to_lowercase();
        !["icon", "logo", "placeholder", "map", "symbol", "badge", ".svg", ".gif"].iter().any(|w| l.contains(w))
    });
    out.truncate(40);
    Ok(out)
}

/// The first candidate that's a real picture (landscape, at least 640 wide) under a licence we may
/// show; its 480-wide copy's address, the artist and licence.
fn choose(a: &ureq::Agent, files: &[String]) -> Result<Option<(String, String, String, String, u32, u32)>> {
    if files.is_empty() {
        return Ok(None);
    }
    let titles = files.join("|");
    let j = api(
        a,
        &[
            ("action", "query"),
            ("titles", &titles),
            ("prop", "imageinfo"),
            ("iiprop", "url|size|extmetadata"),
            ("iiurlwidth", "480"),
            ("iiextmetadatafilter", "LicenseShortName|Artist"),
        ],
    )?;
    let pages = j["query"]["pages"].as_array().cloned().unwrap_or_default();
    // A Creative Commons picture first, else any the wiki uses (credited all the same).
    for cc in [true, false] {
    for f in files {
        let Some(p) = pages.iter().find(|p| p["title"].as_str().map(|t| t.replace('_', " ")) == Some(f.replace('_', " "))) else { continue };
        let Some(ii) = p["imageinfo"].as_array().and_then(|i| i.first()) else { continue };
        let (w, h) = (ii["width"].as_u64().unwrap_or(0) as u32, ii["height"].as_u64().unwrap_or(0) as u32);
        if w < 640 || h == 0 || !(1.2..=2.6).contains(&(w as f32 / h as f32)) {
            continue;
        }
        let lic = ii["extmetadata"]["LicenseShortName"]["value"].as_str().unwrap_or("");
        if cc && !usable_license(lic) {
            continue;
        }
        let Some(url) = ii["thumburl"].as_str() else { continue };
        let artist = plain(ii["extmetadata"]["Artist"]["value"].as_str().unwrap_or(""));
        return Ok(Some((f.clone(), url.to_owned(), artist, lic.to_owned(), w, h)));
    }
    }
    Ok(None)
}

/// Decodes the downloaded copy (WebP from the wiki's thumbnails, or PNG) into RGB565, fitted
/// within MAX_W × MAX_H.
pub fn to_rgb565(bytes: &[u8]) -> Result<(u16, u16, Vec<u16>)> {
    let (w, h, rgb) = if bytes.starts_with(b"RIFF") {
        let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| anyhow!("webp: {e}"))?;
        let (w, h) = d.dimensions();
        let alpha = d.has_alpha();
        let mut buf = vec![0u8; d.output_buffer_size().ok_or_else(|| anyhow!("webp too large"))?];
        d.read_image(&mut buf).map_err(|e| anyhow!("webp: {e}"))?;
        let rgb: Vec<u8> = if alpha { buf.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect() } else { buf };
        (w, h, rgb)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut d = jpeg_decoder::Decoder::new(std::io::Cursor::new(bytes));
        let px = d.decode().map_err(|e| anyhow!("jpeg: {e}"))?;
        let info = d.info().ok_or_else(|| anyhow!("jpeg without a size"))?;
        let rgb: Vec<u8> = match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => px,
            jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&v| [v, v, v]).collect(),
            jpeg_decoder::PixelFormat::L16 => px.chunks(2).flat_map(|v| [v[0], v[0], v[0]]).collect(),
            jpeg_decoder::PixelFormat::CMYK32 => px.chunks(4).flat_map(|c| { let k = 255 - c[3] as u32; [((255 - c[0] as u32) * k / 255) as u8, ((255 - c[1] as u32) * k / 255) as u8, ((255 - c[2] as u32) * k / 255) as u8] }).collect(),
        };
        (info.width as u32, info.height as u32, rgb)
    } else {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::STRIP_16);
        let mut r = dec.read_info()?;
        let mut buf = vec![0u8; r.output_buffer_size()];
        let info = r.next_frame(&mut buf)?;
        let ch = info.color_type.samples();
        let rgb: Vec<u8> = buf[..info.buffer_size()].chunks(ch).flat_map(|p| if ch >= 3 { [p[0], p[1], p[2]] } else { [p[0], p[0], p[0]] }).collect();
        (info.width, info.height, rgb)
    };
    if w == 0 || h == 0 {
        return Err(anyhow!("empty picture"));
    }
    let s = (MAX_W as f32 / w as f32).min(MAX_H as f32 / h as f32).min(1.0);
    let (ow, oh) = (((w as f32 * s).round() as u32).max(1), ((h as f32 * s).round() as u32).max(1));
    // Box average over the source pixels each output pixel covers.
    let mut px = Vec::with_capacity((ow * oh) as usize);
    for oy in 0..oh {
        let y0 = (oy * h / oh) as usize;
        let y1 = (((oy + 1) * h / oh) as usize).max(y0 + 1);
        for ox in 0..ow {
            let x0 = (ox * w / ow) as usize;
            let x1 = (((ox + 1) * w / ow) as usize).max(x0 + 1);
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for y in y0..y1.min(h as usize) {
                for x in x0..x1.min(w as usize) {
                    let i = (y * w as usize + x) * 3;
                    r += rgb[i] as u32;
                    g += rgb[i + 1] as u32;
                    b += rgb[i + 2] as u32;
                    n += 1;
                }
            }
            let n = n.max(1);
            let (r, g, b) = ((r / n) as u16, (g / n) as u16, (b / n) as u16);
            px.push(((r & 0xF8) << 8) | ((g & 0xFC) << 3) | (b >> 3));
        }
    }
    Ok((ow as u16, oh as u16, px))
}

/// The picture for one name, from the cache or the wiki. None: the wiki has nothing usable.
fn picture_of(a: &ureq::Agent, name: &str) -> Result<Option<(Entry, Vec<u8>)>> {
    let d = dir();
    let k = key(name);
    if k.is_empty() {
        return Ok(None);
    }
    let meta = d.join(format!("{k}.json"));
    let img = d.join(format!("{k}.img"));
    if let Ok(s) = std::fs::read_to_string(&meta) {
        if let Ok(e) = serde_json::from_str::<Entry>(&s) {
            if e.file.is_empty() {
                if e.rule >= RULE && now().saturating_sub(e.at) < RETRY_NONE.as_secs() {
                    return Ok(None);
                }
            } else if let Ok(b) = std::fs::read(&img) {
                return Ok(Some((e, b)));
            }
        }
    }
    std::fs::create_dir_all(&d)?;
    let found = match page_for(a, name)? {
        Some(page) => choose(a, &candidates(a, &page)?)?,
        None => None,
    };
    let Some((file, url, artist, license, w, h)) = found else {
        let e = Entry { at: now(), rule: RULE, ..Default::default() };
        let _ = std::fs::write(&meta, serde_json::to_string(&e)?);
        tracing::info!("no picture of {name} on the Star Citizen Wiki");
        return Ok(None);
    };
    let mut bytes = Vec::new();
    use std::io::Read;
    a.get(&url).call().with_context(|| format!("couldn't download {file}"))?.into_reader().take(8 << 20).read_to_end(&mut bytes)?;
    std::fs::write(&img, &bytes)?;
    let e = Entry { file, artist, license, w, h, at: now(), rule: RULE };
    std::fs::write(&meta, serde_json::to_string(&e)?)?;
    tracing::info!("picture of {name} from the Star Citizen Wiki: {} ({}, {})", e.file, if e.artist.is_empty() { "?" } else { &e.artist }, e.license);
    Ok(Some((e, bytes)))
}

/// Who uploaded a StarMap screenshot: the PNG text chunk "Uploaded_User", or the same key in XMP.
pub fn starmap_uploader(bytes: &[u8]) -> Option<String> {
    let find = |pat: &[u8]| bytes.windows(pat.len()).position(|w| w == pat);
    let take = |from: usize, stop: &[u8]| -> Option<String> {
        let rest = &bytes[from..bytes.len().min(from + 80)];
        let end = rest.iter().position(|b| stop.contains(b)).unwrap_or(rest.len());
        let v = String::from_utf8_lossy(&rest[..end]).trim().to_owned();
        (!v.is_empty()).then_some(v)
    };
    if let Some(i) = find(b"Uploaded_User\0") {
        return take(i + 14, &[0, b'\n']);
    }
    if let Some(i) = find(b"starmap:Uploaded_User=\"") {
        return take(i + 23, b"\"");
    }
    if let Some(i) = find(b"starmap:Uploaded_User>") {
        return take(i + 22, b"<");
    }
    None
}

/// StarMap's main screenshot of a place, from the cache or StarMap (one request, only for the
/// place you're going to). None: it has none.
fn starmap_picture(a: &ureq::Agent, planet: &str, item: i64) -> Result<Option<(String, Vec<u8>)>> {
    let d = dir();
    let k = format!("starmap-{item}");
    let meta = d.join(format!("{k}.json"));
    let img = d.join(format!("{k}.img"));
    if let Ok(s) = std::fs::read_to_string(&meta) {
        if let Ok(e) = serde_json::from_str::<Entry>(&s) {
            if e.file.is_empty() {
                if now().saturating_sub(e.at) < RETRY_NONE.as_secs() {
                    return Ok(None);
                }
            } else if let Ok(b) = std::fs::read(&img) {
                return Ok(Some((e.artist, b)));
            }
        }
    }
    std::fs::create_dir_all(&d)?;
    let url = format!("https://starmap.space/maps/planet-assets/{}/poi-images/{item}.png", planet.to_lowercase().replace(' ', "%20"));
    let resp = match a.get(&url).set("User-Agent", &crate::starmap::user_agent()).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) => {
            let _ = std::fs::write(&meta, serde_json::to_string(&Entry { at: now(), ..Default::default() })?);
            return Ok(None);
        }
        Err(e) => return Err(e.into()),
    };
    let mut bytes = Vec::new();
    use std::io::Read;
    resp.into_reader().take(16 << 20).read_to_end(&mut bytes)?;
    let who = starmap_uploader(&bytes).unwrap_or_default();
    std::fs::write(&img, &bytes)?;
    let e = Entry { file: format!("{item}.png"), artist: who.clone(), license: "StarMap".into(), w: 0, h: 0, at: now(), rule: RULE };
    std::fs::write(&meta, serde_json::to_string(&e)?)?;
    tracing::info!("screenshot of StarMap place {item}{}", if who.is_empty() { String::new() } else { format!(" by {who}") });
    Ok(Some((who, bytes)))
}

/// What to show: the place and body you're at (wiki), or StarMap's screenshot of where you're going.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ask {
    pub place: String,
    pub body: String,
    /// (planet, StarMap item id) of the destination.
    pub starmap: Option<(String, i64)>,
}

/// Starts the worker. Send it the place and the body (planet or moon) you're at; it publishes the
/// place's picture, else the body's, else none.
pub fn start() -> (mpsc::Sender<Ask>, Arc<Mutex<Shown>>) {
    let (tx, rx) = mpsc::channel::<Ask>();
    let shown = Arc::new(Mutex::new(Shown::default()));
    let out = shown.clone();
    std::thread::Builder::new()
        .name("placepics".into())
        .spawn(move || {
            let a = agent();
            let mut rev = 0i32;
            while let Ok(mut want) = rx.recv() {
                // Only the newest place matters.
                while let Ok(w) = rx.try_recv() {
                    want = w;
                }
                let Ask { place, body, starmap } = want;
                let mut pic = None;
                if let Some((planet, item)) = &starmap {
                    match starmap_picture(&a, planet, *item) {
                        Ok(Some((who, bytes))) => match to_rgb565(&bytes) {
                            Ok((w, h, px)) => {
                                rev = rev.wrapping_add(1).max(1);
                                let credit = crate::wire::truncate_utf8(&if who.is_empty() { "StarMap.space".to_owned() } else { format!("{who}, StarMap.space") }, 64).to_owned();
                                note_credit(Credit { place: place.clone(), who: who.clone(), license: String::new(), source: "StarMap.space".into(),
                                    link: "https://starmap.space".into(), at: now() });
                                pic = Some(Arc::new(PlacePic { rev, w, h, px: Arc::new(px), credit, of: if place.is_empty() { body.clone() } else { place.clone() } }));
                            }
                            Err(err) => tracing::warn!("StarMap's screenshot of place {item} couldn't be read: {err:#}"),
                        },
                        Ok(None) => {}
                        Err(err) => tracing::info!("couldn't get StarMap's screenshot of place {item}: {err:#}"),
                    }
                }
                for name in [place.as_str(), body.as_str()] {
                    if pic.is_some() {
                        break;
                    }
                    if name.trim().is_empty() {
                        continue;
                    }
                    match picture_of(&a, name) {
                        Ok(Some((e, bytes))) => match to_rgb565(&bytes) {
                            Ok((w, h, px)) => {
                                rev = rev.wrapping_add(1).max(1);
                                // Panels show up to 64 characters, in fonts without "·".
                                let who = if e.artist.is_empty() { String::new() } else { format!("{}, ", e.artist) };
                                let credit = crate::wire::truncate_utf8(&format!("{who}{}, Star Citizen Wiki", e.license), 64).to_owned();
                                note_credit(Credit { place: name.to_owned(), who: e.artist.clone(), license: e.license.clone(), source: "Star Citizen Wiki".into(),
                                    link: format!("https://starcitizen.tools/File:{}", e.file.replace(' ', "_")), at: now() });
                                pic = Some(Arc::new(PlacePic { rev, w, h, px: Arc::new(px), credit, of: name.to_owned() }));
                                break;
                            }
                            Err(err) => tracing::warn!("the picture of {name} couldn't be read: {err:#}"),
                        },
                        Ok(None) => {}
                        Err(err) => {
                            tracing::info!("couldn't look up a picture of {name}: {err:#}");
                            break; // the wiki isn't reachable: try again at the next place
                        }
                    }
                }
                out.lock().expect("places").pic = pic;
            }
        })
        .expect("placepics thread");
    (tx, shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_creative_commons_without_no_derivatives() {
        assert!(usable_license("CC BY 4.0"));
        assert!(usable_license("CC BY-SA 4.0"));
        assert!(usable_license("CC BY-NC 2.0"));
        assert!(!usable_license("CC BY-ND 4.0"));
        assert!(usable_license("CC BY NC SA 2.0"));   // as the wiki writes them
        assert!(!usable_license("CC BY NC ND 3.0"));
        assert!(!usable_license("Copyright Cloud Imperium Games"));
        assert!(!usable_license(""));
    }

    #[test]
    fn artist_html_is_made_plain() {
        assert_eq!(plain(r#"<a href="/User:VixTheFae" title="User:VixTheFae">VixTheFae</a>"#), "VixTheFae");
    }

    #[test]
    fn starmap_uploader_from_png_text_and_xmp() {
        let mut png = b"\x89PNG....tEXtUploaded_User\0ExampleUser".to_vec();
        png.extend_from_slice(b"\x00\x00");
        assert_eq!(starmap_uploader(&png).as_deref(), Some("ExampleUser"));
        let xmp = br#"<x:xmpmeta> starmap:Uploaded_User="Jade Star" starmap:Uploaded_Date="2025"#;
        assert_eq!(starmap_uploader(xmp).as_deref(), Some("Jade Star"));
        assert_eq!(starmap_uploader(b"nothing"), None);
    }

    #[test]
    fn a_webp_from_the_wiki_decodes() {
        let p = std::env::temp_dir().join("sp-test.webp");
        if std::process::Command::new("python3").args(["-c", &format!("from PIL import Image; Image.new('RGB',(480,270),(30,90,160)).save('{}','WEBP')", p.display())]).status().map(|s| s.success()).unwrap_or(false) {
            let (w, h, px) = to_rgb565(&std::fs::read(&p).unwrap()).unwrap();
            assert_eq!((w, h), (320, 180));
            let c = px[px.len() / 2];
            assert!((c >> 11) < 8 && (c & 31) > 15, "{c:04x}");   // still blue
        }
    }

    #[test]
    fn a_picture_is_fitted_and_kept_in_shape() {
        // A 640×360 grey PNG becomes 320×180.
        let mut png_bytes = Vec::new();
        {
            let mut e = png::Encoder::new(&mut png_bytes, 640, 360);
            e.set_color(png::ColorType::Rgb);
            e.write_header().unwrap().write_image_data(&vec![128u8; 640 * 360 * 3]).unwrap();
        }
        let (w, h, px) = to_rgb565(&png_bytes).unwrap();
        assert_eq!((w, h), (320, 180));
        assert_eq!(px.len(), 320 * 180);
    }
}
