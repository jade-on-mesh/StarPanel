//! Reader for Star Citizen's game database (DataCore: Data/Game2.dcb inside Data.p4k), read-only.
//! A port of sc-cockpit-relay's bridge/datacore.py (MIT, see THIRD_PARTY_NOTICES.md).
//!
//! Layout (version 6 to 8; 8 since 4.x):
//!   header        30 × i32: version, counts of every table and value array, two text sizes
//!   structs       16 bytes each: name, parent, property count, first property, node type
//!   properties    12 bytes each: name, struct (for class and pointer types), data type, conversion
//!   enums          8 bytes each
//!   data mappings  8 bytes each: instance count and struct, in the order the instances follow
//!   records       36 bytes (32 before version 8): name, file, tag, struct, id, instance
//!   value arrays  i8 ... reference, enum options: what arrays point into
//!   text          two tables: values and file names, then the names of structs and properties
//!   instances     per data mapping, back to back
//!
//! Records come out as JSON values like the Python reader's dicts: "_type" for the struct, nested
//! structs inline, strong pointers followed while depth lasts (else {"_ptr", "_inst"}), references as
//! {"_ref": id hex}, and "_record" / "_file" on a record.

use std::collections::HashMap;

use anyhow::{bail, Result};
use serde_json::{json, Map, Value};

const T_BOOL: u16 = 1;
const T_I8: u16 = 2;
const T_I16: u16 = 3;
const T_I32: u16 = 4;
const T_I64: u16 = 5;
const T_U8: u16 = 6;
const T_U16: u16 = 7;
const T_U32: u16 = 8;
const T_U64: u16 = 9;
const T_STR: u16 = 0xA;
const T_F32: u16 = 0xB;
const T_F64: u16 = 0xC;
const T_LOC: u16 = 0xD;
const T_GUID: u16 = 0xE;
const T_ENUM: u16 = 0xF;
const T_CLASS: u16 = 0x10;
const T_STRONG: u16 = 0x110;
const T_WEAK: u16 = 0x210;
const T_REF: u16 = 0x310;
pub const NO_REF: &str = "00000000000000000000000000000000";

/// Value arrays in the order they follow the records: (name, element size).
const ARRAYS: [(&str, usize); 19] = [
    ("i8", 1), ("i16", 2), ("i32", 4), ("i64", 8), ("u8", 1), ("u16", 2), ("u32", 4), ("u64", 8), ("bool", 1), ("f32", 4),
    ("f64", 8), ("guid", 16), ("str", 4), ("loc", 4), ("enum", 4), ("strong", 8), ("weak", 8), ("ref", 20), ("enumopt", 4),
];
/// The header counts them in this order.
const HEADER_ORDER: [&str; 19] =
    ["bool", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f32", "f64", "guid", "str", "loc", "enum", "strong", "weak", "ref", "enumopt"];

fn inline(dtype: u16) -> usize {
    match dtype {
        T_BOOL | T_I8 | T_U8 => 1,
        T_I16 | T_U16 => 2,
        T_I32 | T_U32 | T_F32 | T_STR | T_LOC | T_ENUM => 4,
        T_I64 | T_U64 | T_F64 | T_STRONG | T_WEAK => 8,
        T_GUID => 16,
        T_REF => 20,
        _ => 0,
    }
}

fn array_of(dtype: u16) -> &'static str {
    match dtype {
        T_BOOL => "bool",
        T_I8 => "i8",
        T_I16 => "i16",
        T_I32 => "i32",
        T_I64 => "i64",
        T_U8 => "u8",
        T_U16 => "u16",
        T_U32 => "u32",
        T_U64 => "u64",
        T_STR => "str",
        T_F32 => "f32",
        T_F64 => "f64",
        T_LOC => "loc",
        T_GUID => "guid",
        T_ENUM => "enum",
        T_STRONG => "strong",
        T_WEAK => "weak",
        _ => "ref",
    }
}

#[derive(Clone, Copy)]
struct Struct {
    name: i32,
    parent: i32,
    count: u16,
    first: u16,
}
#[derive(Clone, Copy)]
struct Prop {
    name: i32,
    sidx: u16,
    dtype: u16,
    conv: u16,
}
#[derive(Clone, Copy)]
struct Rec {
    name: i32,
    file: i32,
    sidx: i32,
    id: [u8; 16],
    inst: u16,
}

pub struct DataCore {
    b: Vec<u8>,
    structs: Vec<Struct>,
    props: Vec<Prop>,
    records: Vec<Rec>,
    arrays: HashMap<&'static str, (usize, usize)>,
    text1: usize,
    text2: usize,
    blocks: HashMap<usize, (usize, usize)>,
    sizes: HashMap<usize, usize>,
    fields: HashMap<usize, Vec<Prop>>,
    pub struct_index: HashMap<String, usize>,
    by_id: HashMap<[u8; 16], usize>,
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl DataCore {
    pub fn new(b: Vec<u8>) -> Result<Self> {
        if b.len() < 120 {
            bail!("too short for a DataCore file");
        }
        let h: Vec<i32> = (0..30).map(|i| i32_at(&b, i * 4)).collect();
        let version = h[1];
        if !(6..=8).contains(&version) {
            bail!("DataCore version {version} is not supported (6 to 8)");
        }
        let (n_struct, n_prop, n_enum, n_map, n_rec) = (h[4] as usize, h[5] as usize, h[6] as usize, h[7] as usize, h[8] as usize);
        let counts: HashMap<&str, usize> = HEADER_ORDER.iter().zip(h[9..28].iter()).map(|(k, v)| (*k, *v as usize)).collect();
        let (t1, t2) = (h[28] as u32 as usize, h[29] as u32 as usize);
        let mut o = 120;
        let structs: Vec<Struct> = (0..n_struct)
            .map(|i| {
                let p = o + 16 * i;
                Struct { name: i32_at(&b, p), parent: i32_at(&b, p + 4), count: u16_at(&b, p + 8), first: u16_at(&b, p + 10) }
            })
            .collect();
        o += 16 * n_struct;
        let props: Vec<Prop> = (0..n_prop)
            .map(|i| {
                let p = o + 12 * i;
                Prop { name: i32_at(&b, p), sidx: u16_at(&b, p + 4), dtype: u16_at(&b, p + 6), conv: u16_at(&b, p + 8) }
            })
            .collect();
        o += 12 * n_prop;
        o += 8 * n_enum;
        let maps: Vec<(u32, i32)> = (0..n_map).map(|i| (i32_at(&b, o + 8 * i) as u32, i32_at(&b, o + 8 * i + 4))).collect();
        o += 8 * n_map;
        let rsize = if version >= 8 { 36 } else { 32 };
        let records: Vec<Rec> = (0..n_rec)
            .map(|i| {
                let p = o + rsize * i;
                if version >= 8 {
                    Rec { name: i32_at(&b, p), file: i32_at(&b, p + 4), sidx: i32_at(&b, p + 12), id: b[p + 16..p + 32].try_into().unwrap(), inst: u16_at(&b, p + 32) }
                } else {
                    Rec { name: i32_at(&b, p), file: i32_at(&b, p + 4), sidx: i32_at(&b, p + 8), id: b[p + 12..p + 28].try_into().unwrap(), inst: u16_at(&b, p + 28) }
                }
            })
            .collect();
        o += rsize * n_rec;
        let mut arrays = HashMap::new();
        for (key, size) in ARRAYS {
            arrays.insert(key, (o, size));
            o += counts[key] * size;
        }
        let text1 = o;
        let text2 = o + t1;
        o += t1 + t2;
        let mut dc = DataCore {
            b,
            structs,
            props,
            records,
            arrays,
            text1,
            text2,
            blocks: HashMap::new(),
            sizes: HashMap::new(),
            fields: HashMap::new(),
            struct_index: HashMap::new(),
            by_id: HashMap::new(),
        };
        for (count, sidx) in maps {
            let sidx = sidx as usize;
            let size = dc.size_of(sidx);
            dc.blocks.insert(sidx, (o, size));
            o += size * count as usize;
        }
        if o != dc.b.len() {
            bail!("layout does not add up ({o} of {} bytes): another DataCore version?", dc.b.len());
        }
        dc.struct_index = (0..dc.structs.len()).map(|i| (dc.struct_name(i), i)).collect();
        dc.by_id = dc.records.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
        Ok(dc)
    }

    fn cstr(&self, base: usize, off: i32) -> String {
        if off < 0 {
            return String::new();
        }
        let start = base + off as usize;
        let end = self.b[start..].iter().position(|&c| c == 0).map_or(self.b.len(), |e| start + e);
        String::from_utf8_lossy(&self.b[start..end]).into_owned()
    }
    /// A name of a struct, property or record.
    fn name(&self, off: i32) -> String {
        self.cstr(self.text2, off)
    }
    /// A text value or a file name.
    fn text(&self, off: i32) -> String {
        self.cstr(self.text1, off)
    }

    pub fn struct_name(&self, sidx: usize) -> String {
        self.name(self.structs[sidx].name)
    }

    fn fields(&mut self, sidx: usize) -> Vec<Prop> {
        if let Some(f) = self.fields.get(&sidx) {
            return f.clone();
        }
        let s = self.structs[sidx];
        let mut out = if s.parent >= 0 { self.fields(s.parent as usize) } else { Vec::new() };
        out.extend((0..s.count as usize).map(|i| self.props[s.first as usize + i]));
        self.fields.insert(sidx, out.clone());
        out
    }

    fn size_of(&mut self, sidx: usize) -> usize {
        if let Some(s) = self.sizes.get(&sidx) {
            return *s;
        }
        let mut size = 0;
        for p in self.fields(sidx) {
            size += if p.conv != 0 {
                8
            } else if p.dtype == T_CLASS {
                self.size_of(p.sidx as usize)
            } else {
                inline(p.dtype)
            };
        }
        self.sizes.insert(sidx, size);
        size
    }

    fn at(&self, key: &str, idx: usize) -> usize {
        let (base, size) = self.arrays[key];
        base + idx * size
    }

    fn value(&mut self, dtype: u16, off: usize, depth: i32) -> Value {
        let b = &self.b;
        match dtype {
            T_BOOL => json!(b[off] != 0),
            T_I8 => json!(b[off] as i8),
            T_U8 => json!(b[off]),
            T_I16 => json!(i16::from_le_bytes([b[off], b[off + 1]])),
            T_U16 => json!(u16_at(b, off)),
            T_I32 => json!(i32_at(b, off)),
            T_U32 => json!(i32_at(b, off) as u32),
            T_I64 => json!(i64::from_le_bytes(b[off..off + 8].try_into().unwrap())),
            T_U64 => json!(u64::from_le_bytes(b[off..off + 8].try_into().unwrap())),
            T_F32 => json!(f32::from_le_bytes(b[off..off + 4].try_into().unwrap())),
            T_F64 => json!(f64::from_le_bytes(b[off..off + 8].try_into().unwrap())),
            T_STR | T_LOC | T_ENUM => json!(self.text(i32_at(b, off))),
            T_GUID => json!(hex(&b[off..off + 16])),
            T_STRONG | T_WEAK => {
                let (sidx, inst) = (i32_at(b, off), i32_at(b, off + 4));
                if sidx == -1 {
                    Value::Null
                } else if dtype == T_STRONG && depth > 0 {
                    self.instance(sidx as usize, inst as usize, depth - 1)
                } else {
                    json!({"_ptr": self.struct_name(sidx as usize), "_inst": inst})
                }
            }
            T_REF => json!({"_ref": hex(&b[off + 4..off + 20])}),
            _ => Value::Null,
        }
    }

    pub fn instance(&mut self, sidx: usize, inst: usize, depth: i32) -> Value {
        let Some(&(base, size)) = self.blocks.get(&sidx) else { return Value::Null };
        self.read(sidx, base + inst * size, depth)
    }

    fn read(&mut self, sidx: usize, mut off: usize, depth: i32) -> Value {
        let mut out = Map::new();
        out.insert("_type".into(), json!(self.struct_name(sidx)));
        for p in self.fields(sidx) {
            let name = self.name(p.name);
            if p.conv != 0 {
                let (count, first) = (i32_at(&self.b, off) as usize, i32_at(&self.b, off + 4) as usize);
                off += 8;
                let v = if p.dtype == T_CLASS {
                    if depth > 0 { (0..count).map(|i| self.instance(p.sidx as usize, first + i, depth - 1)).collect() } else { Vec::new() }
                } else {
                    let key = array_of(p.dtype);
                    (0..count).map(|i| { let o = self.at(key, first + i); self.value(p.dtype, o, depth) }).collect()
                };
                out.insert(name, Value::Array(v));
            } else if p.dtype == T_CLASS {
                let v = if depth > 0 { self.read(p.sidx as usize, off, depth - 1) } else { json!({}) };
                out.insert(name, v);
                off += self.size_of(p.sidx as usize);
            } else {
                let v = self.value(p.dtype, off, depth);
                out.insert(name, v);
                off += inline(p.dtype);
            }
        }
        Value::Object(out)
    }

    pub fn record(&mut self, i: usize, depth: i32) -> Value {
        let r = self.records[i];
        let mut d = self.instance(r.sidx as usize, r.inst as usize, depth);
        if let Value::Object(m) = &mut d {
            m.insert("_record".into(), json!(self.name(r.name)));
            m.insert("_file".into(), json!(self.text(r.file)));
        }
        d
    }

    pub fn records_of(&self, struct_name: &str) -> Vec<usize> {
        let Some(&sidx) = self.struct_index.get(struct_name) else { return Vec::new() };
        self.records.iter().enumerate().filter(|(_, r)| r.sidx as usize == sidx).map(|(i, _)| i).collect()
    }

    /// The file a record came from, e.g. libs/foundry/records/entities/spaceships/misc_reliant.xml.
    pub fn record_file(&self, i: usize) -> String {
        self.text(self.records[i].file)
    }

    /// A record's id, as references spell it (32 hex digits).
    pub fn record_id(&self, i: usize) -> String {
        hex(&self.records[i].id)
    }

    pub fn record_name(&self, i: usize) -> String {
        self.name(self.records[i].name)
    }

    /// The record a reference ({"_ref": id}) or an id points to.
    pub fn find(&mut self, r: &Value, depth: i32) -> Option<Value> {
        let id = ref_id(r)?;
        let mut key = [0u8; 16];
        for (i, k) in key.iter_mut().enumerate() {
            *k = u8::from_str_radix(id.get(i * 2..i * 2 + 2)?, 16).ok()?;
        }
        let i = *self.by_id.get(&key)?;
        Some(self.record(i, depth))
    }
}

/// The id in a reference, if it points anywhere.
pub fn ref_id(v: &Value) -> Option<&str> {
    let id = v.get("_ref").and_then(Value::as_str).or_else(|| v.as_str())?;
    (id.len() == 32 && id != NO_REF).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the game's own database when STARSCREEN_DCB names it (not in the repository).
    #[test]
    #[ignore]
    fn reads_the_games_database() {
        let path = std::env::var("STARSCREEN_DCB").expect("STARSCREEN_DCB");
        let mut dc = DataCore::new(std::fs::read(path).unwrap()).unwrap();
        let comps = dc.records_of("MineableComposition");
        assert!(comps.len() > 100);
        let r = dc.record(comps[0], 3);
        assert!(r["compositionArray"].as_array().is_some_and(|a| !a.is_empty()), "{r}");
        let el = r["compositionArray"][0]["mineableElement"].clone();
        let e = dc.find(&el, 1).unwrap();
        assert_eq!(e["_type"], "MineableElement");
    }
}
