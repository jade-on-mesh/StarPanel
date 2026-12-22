//! Storage: the materials you have and their quality, entered in the app (the game doesn't say
//! what's in your inventory), kept on this PC in storage.json. The crafting card reads it.

use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Lot {
    pub material: String,
    /// 0-1000, as the scanner shows it.
    pub quality: u32,
    /// SCU for resources, pieces for gems and items.
    pub amount: f32,
}

static LOTS: Mutex<Option<Vec<Lot>>> = Mutex::new(None);

fn file() -> std::path::PathBuf {
    crate::paths::data_dir().join("storage.json")
}

fn with<R>(f: impl FnOnce(&mut Vec<Lot>) -> R) -> R {
    let mut g = LOTS.lock().expect("storage");
    let v = g.get_or_insert_with(|| std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
    f(v)
}

fn save(v: &[Lot]) {
    if let Ok(b) = serde_json::to_vec_pretty(v) {
        let _ = std::fs::create_dir_all(crate::paths::data_dir());
        let _ = std::fs::write(file(), b);
    }
}

pub fn all() -> Vec<Lot> {
    with(|v| v.clone())
}

/// Adds to the lot of that material and quality (or starts one); a negative amount takes away,
/// and a lot that reaches nothing goes.
pub fn add(material: &str, quality: u32, amount: f32) {
    with(|v| {
        add_to(v, material, quality, amount);
        save(v);
    });
}

fn add_to(v: &mut Vec<Lot>, material: &str, quality: u32, amount: f32) {
    let q = quality.min(1000);
    match v.iter_mut().find(|l| l.material.eq_ignore_ascii_case(material) && l.quality == q) {
        Some(l) => l.amount += amount,
        None if amount > 0.0 => v.push(Lot { material: material.trim().to_owned(), quality: q, amount }),
        None => {}
    }
    v.retain(|l| l.amount > 1e-4);
    v.sort_by(|a, b| a.material.to_lowercase().cmp(&b.material.to_lowercase()).then(b.quality.cmp(&a.quality)));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lots_add_up_and_go_when_empty() {
        let mut v = Vec::new();
        add_to(&mut v, "Iron", 700, 1.0);
        add_to(&mut v, "iron", 700, 0.5);
        add_to(&mut v, "Iron", 900, 0.2);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].quality, 900);
        assert!((v[1].amount - 1.5).abs() < 1e-6);
        add_to(&mut v, "Iron", 700, -1.5);
        assert_eq!(v.len(), 1);
        add_to(&mut v, "Gold", 500, -1.0);
        assert_eq!(v.len(), 1);
    }
}
