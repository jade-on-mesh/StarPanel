//! Where to buy an item: Cornerstone's Universal Item Finder (finder.cstone.space, by Meepowski,
//! used with his permission). "Where can I buy an Arclight pistol?" finds the item by name, reads
//! its shops and prices, shows its picture on the panels and the companion says where it's sold.
//!
//! The list of item names is fetched once a day and searched on this PC; then only the one item's
//! page is fetched. Only the item's name comes from what you said; nothing from the game goes out.

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

const SITE: &str = "https://finder.cstone.space";
const UA: &str = "StarScreen (github.com/jade-on-mesh/StarScreen)";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    #[serde(rename = "Sold", default)]
    pub sold: u8,
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    fetched: u64,
    items: Vec<Entry>,
}

static INDEX: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(25)).build()
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The names, from the cache when under a day old, else fetched (and kept).
fn index(data_dir: &Path) -> Vec<Entry> {
    {
        let i = INDEX.lock().expect("items");
        if !i.is_empty() {
            return i.clone();
        }
    }
    let file = data_dir.join("cstone_items.json");
    let cached: Index = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let items = if now_s().saturating_sub(cached.fetched) < 86400 && !cached.items.is_empty() {
        cached.items
    } else {
        match agent().get(&format!("{SITE}/GetSearch")).set("User-Agent", UA).call().map_err(|e| anyhow!("{e}")).and_then(|r| r.into_json::<Vec<Entry>>().map_err(|e| anyhow!("{e}"))) {
            Ok(v) if !v.is_empty() => {
                let _ = std::fs::write(&file, serde_json::to_vec(&Index { fetched: now_s(), items: v.clone() }).unwrap_or_default());
                v
            }
            _ => cached.items,
        }
    };
    *INDEX.lock().expect("items") = items.clone();
    items
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

const FILLER: &[&str] = &["a", "an", "the", "some", "any", "of", "for", "me", "i", "we", "can", "could", "where", "buy", "get", "find", "sold", "is", "are", "do", "does", "to", "purchase", "pick", "up", "one"];

/// The item a question is about: the most of its name's words said, sold items first.
pub fn find<'a>(items: &'a [Entry], what: &str) -> Option<&'a Entry> {
    let q: Vec<String> = words(what).into_iter().filter(|w| !FILLER.contains(&w.as_str())).collect();
    if q.is_empty() {
        return None;
    }
    // "multitool" finds "Multi-Tool": hyphens don't count when comparing.
    let flat = |w: &str| w.replace('-', "");
    let toys = ["bobblehead", "plushie", "poster", "model", "figurine", "replica"];
    let want_toy = q.iter().any(|w| toys.contains(&w.as_str()));
    // Rare words say more than common ones ("ORC-mkX" over "armor").
    let names: Vec<Vec<String>> = items.iter().map(|e| words(&e.name)).collect();
    let matches = |n: &[String], w: &str| n.iter().any(|x| x == w || flat(x) == flat(w) || (w.len() > 3 && flat(x).starts_with(&flat(w))));
    let weight: Vec<i32> = q
        .iter()
        .map(|w| {
            let df = names.iter().filter(|n| matches(n, w)).count().max(1) as f64;
            (10.0 * (1.0 + (items.len() as f64 / df).ln())) as i32
        })
        .collect();
    let mut best: Option<(i32, &Entry)> = None;
    for (e, n) in items.iter().zip(&names) {
        let got: Vec<bool> = q.iter().map(|w| matches(n, w)).collect();
        let hit_w: i32 = got.iter().zip(&weight).filter(|(g, _)| **g).map(|(_, w)| *w).sum();
        let miss_w: i32 = got.iter().zip(&weight).filter(|(g, _)| !**g).map(|(_, w)| *w).sum();
        let hit = got.iter().filter(|g| **g).count() as i32;
        if hit == 0 {
            continue;
        }
        let extra = n.len() as i32 - hit;
        // Every word said should be in the name; a plain name beats a variant ("Arclight Pistol" over "Arclight 'Boneyard' Pistol").
        // A keepsake of the thing isn't the thing.
        if !want_toy && n.iter().any(|x| toys.contains(&x.as_str())) {
            continue;
        }
        let toy = false;
        let score = hit_w - miss_w - extra * 4 + if e.sold == 1 { 6 } else { 0 } - if toy { 60 } else { 0 };
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, e));
        }
    }
    best.filter(|(s, _)| *s > 0).map(|(_, e)| e)
}

#[derive(Clone, Debug, Default)]
pub struct Shop {
    pub place: String,
    pub price: u64,
    pub verified: String,
}

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub maker: String,
    pub shops: Vec<Shop>,
    pub url: String,
}

fn unescape(s: &str) -> String {
    s.replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&#x27;", "'")
}

fn cell_after(s: &str, from: usize) -> Option<(String, usize)> {
    let a = s[from..].find("<td")? + from;
    let b = s[a..].find('>')? + a + 1;
    let c = s[b..].find("</td>")? + b;
    Some((unescape(s[b..c].trim()), c))
}

/// An item's page: its kind ("FPS ranged weapon"), maker and shops, cheapest first.
pub fn parse(id: &str, page: &str) -> Item {
    let mut it = Item { id: id.to_owned(), ..Default::default() };
    if let Some(t) = page.split("<title>").nth(1).and_then(|r| r.split("</title>").next()) {
        let parts: Vec<&str> = t.split(" - ").collect();
        if parts.len() >= 3 {
            it.kind = parts[1].trim().to_owned();
            it.name = unescape(parts[2..].join(" - ").trim());
        }
    }
    let text = page.replace('\n', " ");
    if let Some(i) = text.find(">MANUFACTURER<") {
        if let Some((m, _)) = cell_after(&text, i) {
            let m = m.split('<').filter(|x| !x.contains('>')).collect::<String>();
            it.maker = m.trim().to_owned();
        }
    }
    let mut at = 0;
    while let Some(i) = text[at..].find("href=\"/Location1/") {
        let start = at + i;
        let Some(gt) = text[start..].find('>') else { break };
        let Some(end) = text[start + gt..].find("</a>") else { break };
        let place = unescape(text[start + gt + 1..start + gt + end].trim());
        let after = start + gt + end;
        let (price, p_end) = cell_after(&text, after).unwrap_or_default();
        let (verified, v_end) = cell_after(&text, p_end).unwrap_or_default();
        let price: u64 = price.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
        if !place.is_empty() && price > 0 {
            it.shops.push(Shop { place, price, verified });
        }
        at = v_end.max(after + 1);
    }
    it.shops.sort_by_key(|s| s.price);
    it
}

/// "Stanton - HUR-L1 - Galleria - FPS Armor" -> "Galleria at HUR-L1" (the system goes in the answer).
pub fn short_place(p: &str) -> String {
    let parts: Vec<&str> = p.split(" - ").map(str::trim).collect();
    match parts.len() {
        0 | 1 => p.to_owned(),
        2 => parts[1].to_owned(),
        _ => format!("{} at {}", parts[2], parts[1]),
    }
}

fn system_of(p: &str) -> String {
    p.split(" - ").next().unwrap_or("").split('>').next().unwrap_or("").trim().to_owned()
}

fn auec(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out} aUEC")
}

/// What the companion says: the cheapest few shops, and how many more.
pub fn spoken(it: &Item, here_system: &str) -> String {
    if it.shops.is_empty() {
        return format!("The {} isn't sold in any shop I know of. You may have to find it out there or earn it.", it.name);
    }
    // Shops in your own system first, when you're in one that sells it.
    let mine: Vec<&Shop> = it.shops.iter().filter(|s| !here_system.is_empty() && system_of(&s.place).eq_ignore_ascii_case(here_system)).collect();
    let pool: Vec<&Shop> = if mine.is_empty() { it.shops.iter().collect() } else { mine };
    let lo = pool[0].price;
    let names: Vec<String> = pool.iter().take(3).map(|s| format!("{} in {}", short_place(&s.place), system_of(&s.place))).collect();
    let more = pool.len().saturating_sub(3);
    let list = match names.len() {
        1 => names[0].clone(),
        2 => format!("{} and {}", names[0], names[1]),
        _ => format!("{}, {} and {}", names[0], names[1], names[2]),
    };
    let hi = pool.iter().take(3).map(|s| s.price).max().unwrap_or(lo);
    let price = if hi > lo { format!("from {} to {}", auec(lo), auec(hi)) } else { format!("for {}", auec(lo)) };
    format!("You can buy the {} at {}, {price}.{}", it.name, list, if more > 0 { format!(" {more} more shops have it too.") } else { String::new() })
}

/// A question about where to buy something: the thing asked about.
pub fn ask(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches(['?', '.', '!']).to_owned();
    let low = t.to_lowercase();
    for p in [
        "where can i buy ", "where can i get ", "where can i find ", "where do i buy ", "where do i get ", "where do i find ",
        "where is the best place to buy ", "where's the best place to buy ", "where to buy ", "who sells ", "where are ",
        "where is ", "how much is ", "how much does ", "find me ", "look up ",
    ] {
        if let Some(i) = low.find(p) {
            let rest = t[i + p.len()..].trim();
            let rest = rest.trim_end_matches(" sold").trim_end_matches(" cost").trim_end_matches(" for sale").trim();
            if !rest.is_empty() && (p.starts_with("where") || p.starts_with("who") || p.starts_with("how much") || p.starts_with("find") || p.starts_with("look")) {
                // "where is …" only counts as shopping when it says so ("where is X sold").
                if (p == "where is " || p == "where are ") && !(low.contains(" sold") || low.contains(" for sale")) {
                    continue;
                }
                return Some(rest.to_owned());
            }
        }
    }
    None
}

/// The card the panels show for the last answer: (seq, title, subtitle, rows "left|right", more, source).
pub struct Card {
    pub seq: u32,
    pub title: String,
    pub sub: String,
    pub rows: Vec<String>,
    pub more: usize,
    pub source: String,
}
pub static CARD: Mutex<Option<Card>> = Mutex::new(None);

/// Puts a card on the panels (a market answer: no picture).
pub fn show_card(title: String, sub: String, rows: Vec<String>, source: String) {
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    *PICTURE.lock().expect("item picture") = None;
    *CARD.lock().expect("card") = Some(Card { seq, title, sub, rows, more: 0, source });
}

/// The item's picture (picture kind 7), 160 across, when the site has one.
pub static PICTURE: Mutex<Option<std::sync::Arc<crate::planet::PlanetTex>>> = Mutex::new(None);
/// What the panels show: (name, kind, maker, shop lines), and a number that changes for each item.
pub static SHOWN: Mutex<Option<(u32, Item)>> = Mutex::new(None);
static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn picture(id: &str) -> Option<crate::planet::PlanetTex> {
    let r = agent().get(&format!("https://cstone.space/uifimages/{id}.png")).set("User-Agent", UA).call().ok()?;
    if !r.content_type().starts_with("image/") {
        return None;
    }
    let mut bytes = Vec::new();
    r.into_reader().take(6_000_000).read_to_end(&mut bytes).ok()?;
    let (w, h, px) = crate::placepics::to_rgb565(&bytes).ok()?;
    // Fit it in 200 x 120, kept in shape.
    let (w, h) = (w as usize, h as usize);
    let s = (200.0 / w as f32).min(120.0 / h as f32).min(1.0);
    let (ow, oh) = (((w as f32 * s) as usize).max(1), ((h as f32 * s) as usize).max(1));
    let mut out = vec![0u16; ow * oh];
    for y in 0..oh {
        for x in 0..ow {
            out[y * ow + x] = px[(y * h / oh) * w + x * w / ow];
        }
    }
    let rev = SEQ.load(std::sync::atomic::Ordering::Relaxed) as i32 + 1;
    Some(crate::planet::PlanetTex { kind: 7, rev, w: ow as u16, h: oh as u16, lat0: 0.0, lon0: 0.0, dlat: 0.0, dlon: 0.0, px: std::sync::Arc::new(out) })
}

/// Looks the item up, puts it on the panels, and gives what to say.
pub fn look_up(data_dir: &Path, what: &str, here_system: &str) -> Result<String> {
    let items = index(data_dir);
    if items.is_empty() {
        return Err(anyhow!("the item finder can't be reached"));
    }
    let Some(e) = find(&items, what).cloned() else {
        return Ok(format!("I couldn't find anything called {what} in the shop listings."));
    };
    let url = format!("{SITE}/Search/{}", e.id);
    let page = agent().get(&url).set("User-Agent", UA).call()?.into_string()?;
    let mut it = parse(&e.id, &page);
    if it.name.is_empty() {
        it.name = e.name.clone();
    }
    it.url = url;
    let pic = picture(&e.id);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    *PICTURE.lock().expect("item picture") = pic.map(std::sync::Arc::new);
    let say = spoken(&it, here_system);
    let sub = [it.kind.as_str(), it.maker.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", ");
    *CARD.lock().expect("card") = Some(Card {
        seq,
        title: it.name.clone(),
        sub,
        rows: it.shops.iter().take(4).map(shop_line).collect(),
        more: it.shops.len().saturating_sub(4),
        source: "Cornerstone Universal Item Finder".into(),
    });
    *SHOWN.lock().expect("item") = Some((seq, it));
    Ok(say)
}

/// Shops for an item by name, cheapest first, for the app (nothing goes to the panels).
pub fn shops_for(data_dir: &Path, what: &str) -> Result<Item> {
    let items = index(data_dir);
    if items.is_empty() {
        return Err(anyhow!("the item finder can't be reached"));
    }
    let e = find(&items, what).cloned().ok_or_else(|| anyhow!("not in the shop listings"))?;
    // Asked for again within the hour: the same answer, without bothering the site.
    static KEPT: Mutex<Vec<(u64, Item)>> = Mutex::new(Vec::new());
    {
        let mut k = KEPT.lock().expect("kept items");
        k.retain(|(t, _)| now_s().saturating_sub(*t) < 3600);
        if let Some((_, it)) = k.iter().find(|(_, it)| it.id == e.id) {
            return Ok(it.clone());
        }
    }
    let url = format!("{SITE}/Search/{}", e.id);
    let page = agent().get(&url).set("User-Agent", UA).call()?.into_string()?;
    let mut it = parse(&e.id, &page);
    if it.name.is_empty() {
        it.name = e.name.clone();
    }
    it.url = url;
    KEPT.lock().expect("kept items").push((now_s(), it.clone()));
    Ok(it)
}

/// The panels' lines for a shop: "Galleria at HUR-L1, Stanton  1,037 aUEC".
pub fn shop_line(s: &Shop) -> String {
    format!("{}, {}|{}", short_place(&s.place), system_of(&s.place), auec(s.price))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><head><title>Star Citizen - FPS ranged weapon - Arclight "Boneyard" Pistol</title></head>
<td>MANUFACTURER</td><td style="x">Klaus &amp; Werner</td>
<tr><td style="font-size: 13px;"><a style="color: #dddddd;" href="/Location1/Stanton - HUR-L1 - Galleria - FPS Armor">Stanton - HUR-L1 - Galleria - FPS Armor</a></td>
<td style="font-size: 13px;width: 165px;">1 037</td> <td style="font-size: 13px;text-align:center">2956-06-01</td></tr>
<tr><td><a href="/Location1/Pyro &gt; Stanton Jump Point - Stanton Gateway - Galleria - FPS Armor">Pyro &gt; Stanton Jump Point - Stanton Gateway - Galleria - FPS Armor</a></td>
<td>1 110</td> <td>2956-05-21</td></tr>
<tr><td><a href="/Location1/Stanton - ARC-L4 - Galleria - FPS Armor">Stanton - ARC-L4 - Galleria - FPS Armor</a></td>
<td>1 014</td> <td>2956-05-21</td></tr>"#;

    #[test]
    fn reads_an_item_page() {
        let it = parse("x", PAGE);
        assert_eq!(it.name, "Arclight \"Boneyard\" Pistol");
        assert_eq!(it.kind, "FPS ranged weapon");
        assert_eq!(it.shops.len(), 3);
        assert_eq!((it.shops[0].price, it.shops[0].place.as_str()), (1014, "Stanton - ARC-L4 - Galleria - FPS Armor"));
        assert_eq!(short_place(&it.shops[0].place), "Galleria at ARC-L4");
        let s = spoken(&it, "Stanton");
        assert_eq!(s, "You can buy the Arclight \"Boneyard\" Pistol at Galleria at ARC-L4 in Stanton and Galleria at HUR-L1 in Stanton, from 1,014 aUEC to 1,037 aUEC.");
        assert!(spoken(&it, "").contains("Stanton Gateway"));
    }

    #[test]
    fn questions_and_names() {
        assert_eq!(ask("Where can I buy an Arclight pistol?").as_deref(), Some("an Arclight pistol"));
        assert_eq!(ask("who sells the Pembroke helmet").as_deref(), Some("the Pembroke helmet"));
        assert_eq!(ask("Where is Lorville?"), None);
        assert_eq!(ask("where is the P4-AR sold").as_deref(), Some("the P4-AR"));
        let items = vec![
            Entry { id: "1".into(), name: "Arclight Pistol".into(), sold: 1 },
            Entry { id: "2".into(), name: "Arclight \"Boneyard\" Pistol".into(), sold: 1 },
            Entry { id: "3".into(), name: "P4-AR Rifle".into(), sold: 1 },
        ];
        assert_eq!(find(&items, "an Arclight pistol").unwrap().id, "1");
        assert_eq!(find(&items, "the Arclight Boneyard pistol").unwrap().id, "2");
        assert_eq!(find(&items, "the P4-AR").unwrap().id, "3");
        assert!(find(&items, "a Gladius").is_none());
    }
}

#[cfg(test)]
mod real {
    use super::*;

    #[test]
    #[ignore] // needs /tmp/cs.json and /tmp/it.html from finder.cstone.space
    fn the_real_list_and_page() {
        let items: Vec<Entry> = serde_json::from_slice(&std::fs::read("/tmp/cs.json").unwrap()).unwrap();
        for q in ["an Arclight pistol", "the P4-AR rifle", "a Pembroke helmet", "Medpen", "the Gallant rifle", "a multitool", "Quantum drive Atlas", "ORC-mkX armor", "a cutter"] {
            println!("{q:24} -> {:?}", find(&items, q).map(|e| &e.name));
        }
        let it = parse("x", &std::fs::read_to_string("/tmp/it.html").unwrap());
        println!("{} | {} | {} | {} shops", it.name, it.kind, it.maker, it.shops.len());
        println!("{}", spoken(&it, "Stanton"));
        assert!(it.shops.len() >= 10);
    }
}
