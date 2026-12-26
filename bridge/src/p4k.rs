//! Reads single files out of the game's Data.p4k (a ZIP64 archive, most files zstd-compressed),
//! read-only. After sc-cockpit-relay's bridge/scdata.py (MIT, see THIRD_PARTY_NOTICES.md).
//!
//! Data.p4k is huge (170 GB, 1.4 million files, a 490 MB directory), so the directory is read once
//! per game build and the place of each wanted file is kept beside the extracted data.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub name: String,
    pub method: u16,
    pub csize: u64,
    pub usize_: u64,
    pub offset: u64,
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn read_at(f: &mut File, off: u64, n: usize) -> Result<Vec<u8>> {
    f.seek(SeekFrom::Start(off))?;
    let mut b = vec![0u8; n];
    f.read_exact(&mut b).with_context(|| format!("reading {n} bytes at {off}"))?;
    Ok(b)
}

/// Finds files in the archive's directory whose paths (case-insensitive, / or \) end with one of
/// `suffixes`; the shortest path wins for each.
pub fn find(p4k: &Path, suffixes: &[&str]) -> Result<Vec<Option<Entry>>> {
    let mut f = File::open(p4k).with_context(|| format!("opening {}", p4k.display()))?;
    let size = f.metadata()?.len();
    let tail_len = size.min(65536 + 22);
    let tail = read_at(&mut f, size - tail_len, tail_len as usize)?;
    let pos = tail.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or_else(|| anyhow!("not a zip archive"))?;
    let eocd = size - tail_len + pos as u64;
    let (mut count, mut cd_size, mut cd_off) = (u16_at(&tail, pos + 10) as u64, u32_at(&tail, pos + 12) as u64, u32_at(&tail, pos + 16) as u64);
    if count == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_off == 0xFFFF_FFFF {
        let loc = read_at(&mut f, eocd - 20, 20)?;
        if &loc[..4] != b"PK\x06\x07" {
            bail!("ZIP64 locator is missing");
        }
        let rec = read_at(&mut f, u64_at(&loc, 8), 56)?;
        if &rec[..4] != b"PK\x06\x06" {
            bail!("ZIP64 end of directory is missing");
        }
        count = u64_at(&rec, 32);
        cd_size = u64_at(&rec, 40);
        cd_off = u64_at(&rec, 48);
    }
    let cd = read_at(&mut f, cd_off, cd_size as usize)?;
    let want: Vec<String> = suffixes.iter().map(|s| s.to_lowercase().replace('\\', "/")).collect();
    let mut found: Vec<Option<Entry>> = vec![None; want.len()];
    let mut p = 0usize;
    let mut n = 0u64;
    while p + 46 <= cd.len() && &cd[p..p + 4] == b"PK\x01\x02" {
        let method = u16_at(&cd, p + 10);
        let (mut cs, mut us) = (u32_at(&cd, p + 20) as u64, u32_at(&cd, p + 24) as u64);
        let (nl, xl, cl) = (u16_at(&cd, p + 28) as usize, u16_at(&cd, p + 30) as usize, u16_at(&cd, p + 32) as usize);
        let mut lho = u32_at(&cd, p + 42) as u64;
        let raw_name = &cd[p + 46..p + 46 + nl];
        // Most files aren't wanted: compare the end of the name before decoding it.
        let tail_matches = want.iter().position(|w| {
            raw_name.len() >= w.len() && raw_name[raw_name.len() - w.len()..].iter().zip(w.bytes()).all(|(a, b)| {
                let a = if *a == b'\\' { b'/' } else { a.to_ascii_lowercase() };
                a == b
            })
        });
        if let Some(i) = tail_matches {
            let extra = &cd[p + 46 + nl..p + 46 + nl + xl];
            let mut x = 0;
            while x + 4 <= extra.len() {
                let (tag, ln) = (u16_at(extra, x), u16_at(extra, x + 2) as usize);
                if tag == 1 {
                    let body = &extra[x + 4..(x + 4 + ln).min(extra.len())];
                    let mut y = 0;
                    if us == 0xFFFF_FFFF && y + 8 <= body.len() {
                        us = u64_at(body, y);
                        y += 8;
                    }
                    if cs == 0xFFFF_FFFF && y + 8 <= body.len() {
                        cs = u64_at(body, y);
                        y += 8;
                    }
                    if lho == 0xFFFF_FFFF && y + 8 <= body.len() {
                        lho = u64_at(body, y);
                    }
                }
                x += 4 + ln;
            }
            let name = String::from_utf8_lossy(raw_name).into_owned();
            let e = Entry { name, method, csize: cs, usize_: us, offset: lho };
            if found[i].as_ref().is_none_or(|old| e.name.len() < old.name.len()) {
                found[i] = Some(e);
            }
        }
        p += 46 + nl + xl + cl;
        n += 1;
    }
    if count != 0 && n != count {
        bail!("directory incomplete: read {n} of {count} files");
    }
    Ok(found)
}

/// Every file whose lowercase path (with /) passes `keep`, by that path. One pass over the
/// archive's directory.
pub fn index(p4k: &Path, keep: impl Fn(&str) -> bool) -> Result<std::collections::HashMap<String, Entry>> {
    let mut f = File::open(p4k).with_context(|| format!("opening {}", p4k.display()))?;
    let size = f.metadata()?.len();
    let tail_len = size.min(65536 + 22);
    let tail = read_at(&mut f, size - tail_len, tail_len as usize)?;
    let pos = tail.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or_else(|| anyhow!("not a zip archive"))?;
    let eocd = size - tail_len + pos as u64;
    let (mut cd_size, mut cd_off) = (u32_at(&tail, pos + 12) as u64, u32_at(&tail, pos + 16) as u64);
    if cd_size == 0xFFFF_FFFF || cd_off == 0xFFFF_FFFF || u16_at(&tail, pos + 10) == 0xFFFF {
        let loc = read_at(&mut f, eocd - 20, 20)?;
        if &loc[..4] != b"PK\x06\x07" {
            bail!("ZIP64 locator is missing");
        }
        let rec = read_at(&mut f, u64_at(&loc, 8), 56)?;
        cd_size = u64_at(&rec, 40);
        cd_off = u64_at(&rec, 48);
    }
    let cd = read_at(&mut f, cd_off, cd_size as usize)?;
    let mut out = std::collections::HashMap::new();
    let mut p = 0usize;
    while p + 46 <= cd.len() && &cd[p..p + 4] == b"PK\x01\x02" {
        let method = u16_at(&cd, p + 10);
        let (mut cs, mut us) = (u32_at(&cd, p + 20) as u64, u32_at(&cd, p + 24) as u64);
        let (nl, xl, cl) = (u16_at(&cd, p + 28) as usize, u16_at(&cd, p + 30) as usize, u16_at(&cd, p + 32) as usize);
        let mut lho = u32_at(&cd, p + 42) as u64;
        let name: String = cd[p + 46..p + 46 + nl].iter().map(|&c| if c == b'\\' { '/' } else { (c as char).to_ascii_lowercase() }).collect();
        if keep(&name) {
            let extra = &cd[p + 46 + nl..p + 46 + nl + xl];
            let mut x = 0;
            while x + 4 <= extra.len() {
                let (tag, ln) = (u16_at(extra, x), u16_at(extra, x + 2) as usize);
                if tag == 1 {
                    let body = &extra[x + 4..(x + 4 + ln).min(extra.len())];
                    let mut y = 0;
                    if us == 0xFFFF_FFFF && y + 8 <= body.len() {
                        us = u64_at(body, y);
                        y += 8;
                    }
                    if cs == 0xFFFF_FFFF && y + 8 <= body.len() {
                        cs = u64_at(body, y);
                        y += 8;
                    }
                    if lho == 0xFFFF_FFFF && y + 8 <= body.len() {
                        lho = u64_at(body, y);
                    }
                }
                x += 4 + ln;
            }
            out.insert(name.clone(), Entry { name, method, csize: cs, usize_: us, offset: lho });
        }
        p += 46 + nl + xl + cl;
    }
    Ok(out)
}

/// One file, unpacked.
pub fn read(p4k: &Path, e: &Entry) -> Result<Vec<u8>> {
    let mut f = File::open(p4k)?;
    let head = read_at(&mut f, e.offset, 30)?;
    if &head[..4] != b"PK\x03\x04" && &head[..4] != b"PK\x03\x14" {
        bail!("no file header for {} (the game was updated? read again)", e.name);
    }
    let (nl, xl) = (u16_at(&head, 26) as u64, u16_at(&head, 28) as u64);
    let raw = read_at(&mut f, e.offset + 30 + nl + xl, e.csize as usize)?;
    let data = match e.method {
        0 => raw,
        100 => {
            let mut out = Vec::with_capacity(e.usize_ as usize);
            ruzstd::decoding::StreamingDecoder::new(&raw[..]).map_err(|err| anyhow!("{err:?}"))?.read_to_end(&mut out)?;
            out
        }
        m => bail!("unknown compression {m} for {}", e.name),
    };
    if e.usize_ != 0 && data.len() as u64 != e.usize_ {
        bail!("{}: {} bytes unpacked, {} expected (encrypted?)", e.name, data.len(), e.usize_);
    }
    Ok(data)
}

/// A small zip inside the archive (.socpak), its names lowercase with forward slashes.
pub struct Pak {
    b: Vec<u8>,
    /// name -> (method, where its header is, packed size)
    dir: std::collections::HashMap<String, (u16, usize, usize)>,
}

impl Pak {
    pub fn open(b: Vec<u8>) -> Result<Pak> {
        let end = b.windows(4).rposition(|w| w == b"PK\x05\x06").filter(|e| e + 22 <= b.len()).ok_or_else(|| anyhow!("not a zip"))?;
        let (n, mut p) = (u16_at(&b, end + 10) as usize, u32_at(&b, end + 16) as usize);
        let mut dir = std::collections::HashMap::with_capacity(n);
        for _ in 0..n {
            if p + 46 > b.len() || &b[p..p + 4] != b"PK\x01\x02" {
                bail!("the zip's directory is cut short");
            }
            let (nl, xl, cl) = (u16_at(&b, p + 28) as usize, u16_at(&b, p + 30) as usize, u16_at(&b, p + 32) as usize);
            let name = b.get(p + 46..p + 46 + nl).ok_or_else(|| anyhow!("a name runs off the end"))?;
            let name = String::from_utf8_lossy(name).replace('\\', "/").to_lowercase();
            dir.insert(name, (u16_at(&b, p + 10), u32_at(&b, p + 42) as usize, u32_at(&b, p + 20) as usize));
            p += 46 + nl + xl + cl;
        }
        Ok(Pak { b, dir })
    }

    pub fn get(&self, name: &str) -> Option<Vec<u8>> {
        let &(method, at, size) = self.dir.get(name)?;
        self.b.get(at..at + 30)?;
        let from = at + 30 + u16_at(&self.b, at + 26) as usize + u16_at(&self.b, at + 28) as usize;
        let raw = self.b.get(from..from.checked_add(size)?)?;
        match method {
            0 => Some(raw.to_vec()),
            8 => miniz_oxide::inflate::decompress_to_vec(raw).ok(),
            100 => {
                let mut out = Vec::new();
                ruzstd::decoding::StreamingDecoder::new(raw).ok()?.read_to_end(&mut out).ok()?;
                Some(out)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small zip with one stored and one zstd file, as Data.p4k stores them.
    fn zip(files: &[(&str, u16, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for (name, method, data) in files {
            let packed = if *method == 100 { ruzstd::encoding::compress_to_vec(*data, ruzstd::encoding::CompressionLevel::Fastest) } else { data.to_vec() };
            let off = out.len() as u32;
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&[20, 0, 0, 0]);
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0; 8]);
            out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&packed);
            cd.extend_from_slice(b"PK\x01\x02");
            cd.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&[0; 8]);
            cd.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
            cd.extend_from_slice(&[0; 12]);
            cd.extend_from_slice(&off.to_le_bytes());
            cd.extend_from_slice(name.as_bytes());
        }
        let cd_off = out.len() as u32;
        out.extend_from_slice(&cd);
        out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    #[test]
    fn finds_and_unpacks_files() {
        let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let z = zip(&[("Data\\Libs\\x.txt", 0, b"hello"), ("Data\\Game2.dcb", 100, &big), ("Data\\Localization\\english\\global.ini", 100, b"k=v\n")]);
        let p = std::env::temp_dir().join(format!("ss-p4k-{}.zip", std::process::id()));
        std::fs::write(&p, z).unwrap();
        let found = find(&p, &["data/game2.dcb", "data/localization/english/global.ini", "nothing.bin"]).unwrap();
        assert_eq!(found[0].as_ref().unwrap().name, "Data\\Game2.dcb");
        assert!(found[2].is_none());
        assert_eq!(read(&p, found[0].as_ref().unwrap()).unwrap(), big);
        assert_eq!(read(&p, found[1].as_ref().unwrap()).unwrap(), b"k=v\n");
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn opens_a_zip_inside() {
        let p = Pak::open(zip(&[("A_B\\C.XML", 0, b"<x/>"), ("d.soc", 100, b"abcabcabcabc")])).unwrap();
        assert_eq!(p.get("a_b/c.xml").unwrap(), b"<x/>");
        assert_eq!(p.get("d.soc").unwrap(), b"abcabcabcabc");
        assert!(p.get("e").is_none());
        assert!(Pak::open(b"nothing".to_vec()).is_err());
    }
}
