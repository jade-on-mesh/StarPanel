//! Lore for the voice companion: the Galactapedia (RSI's in-universe encyclopedia, through the Star
//! Citizen Wiki API's copy of it), searched on this PC, with the Star Citizen Wiki to fill gaps.
//!
//! The Galactapedia's own search only looks at titles, so StarScreen keeps an index of every
//! article's title, tags and category (refreshed weekly) and scores a question against it here.
//! The best few articles are fetched whole and kept for a month. Only the words of the question's
//! likely subjects are ever looked up: nothing from the game.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value as J;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

const API: &str = "https://api.star-citizen.wiki/api/galactapedia";
const UA: &str = "StarScreen (github.com/jade-on-mesh/StarScreen)";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub category: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    fetched: u64,
    items: Vec<Entry>,
}

static INDEX: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(30)).build()
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("galactapedia")
}

/// Loads the index, and refreshes it in the background when it's a week old (or missing).
pub fn start(data_dir: &Path) {
    let file = dir(data_dir).join("index.json");
    let idx: Index = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let stale = now_s().saturating_sub(idx.fetched) > 7 * 86400 || idx.items.is_empty();
    *INDEX.lock().expect("lore index") = idx.items;
    if stale {
        std::thread::spawn(move || match fetch_index() {
            Ok(items) if !items.is_empty() => {
                tracing::info!("Galactapedia: {} articles indexed", items.len());
                let _ = std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")));
                let _ = std::fs::write(&file, serde_json::to_vec(&Index { fetched: now_s(), items: items.clone() }).unwrap_or_default());
                *INDEX.lock().expect("lore index") = items;
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("Galactapedia index: {e:#}"),
        });
    }
}

fn fetch_index() -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    for page in 1..=40 {
        let r: J = agent()
            .get(API)
            .query("page[size]", "200")
            .query("page[number]", &page.to_string())
            .set("User-Agent", UA)
            .call()?
            .into_json()?;
        let data = r["data"].as_array().cloned().unwrap_or_default();
        for a in &data {
            let (Some(id), Some(title)) = (a["id"].as_str(), a["title"].as_str()) else { continue };
            out.push(Entry {
                id: id.to_owned(),
                title: title.to_owned(),
                tags: a["tag"].as_str().unwrap_or("").to_owned(),
                category: a["category"].as_str().unwrap_or("").to_owned(),
            });
        }
        if data.is_empty() || r["links"]["next"].is_null() {
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok(out)
}

const STOP: &[&str] = &[
    "the", "and", "what", "who", "how", "why", "when", "where", "about", "tell", "can", "you", "does", "did", "was", "were",
    "are", "is", "that", "this", "with", "from", "for", "have", "has", "know", "me", "please", "of", "a", "an", "in", "on",
    "to", "do", "any", "some", "there", "their", "they", "them", "its", "it's", "your", "our", "we", "us", "i", "my", "be",
    "been", "much", "many", "more", "most", "like", "story", "history", "anything", "something", "everything", "thing",
    "things", "really", "think", "whats", "what's", "who's", "whos", "ever", "kind", "sort", "lot", "go", "get", "got",
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '\'' || c == '-' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(|w| w.trim_matches(['\'', '-']).trim_end_matches("'s").to_owned())
        .filter(|w| !w.is_empty())
        .collect()
}

fn stem(w: &str) -> &str {
    if w.len() > 4 && w.ends_with('s') && !w.ends_with("ss") {
        &w[..w.len() - 1]
    } else {
        w
    }
}

/// The articles that best fit a question, best first.
pub fn find(index: &[Entry], question: &str, max: usize) -> Vec<Entry> {
    let q: Vec<String> = words(question).into_iter().filter(|w| !STOP.contains(&w.as_str()) && w.len() > 1).collect();
    if q.is_empty() {
        return Vec::new();
    }
    let qs: Vec<&str> = q.iter().map(|w| stem(w)).collect();
    let qtext = format!(" {} ", words(question).join(" "));
    let mut scored: Vec<(i32, &Entry)> = index
        .iter()
        .filter_map(|e| {
            // "Hurston (Stanton I)": the name, and what's in the brackets, both count.
            let main = e.title.split('(').next().unwrap_or(&e.title);
            let tw = words(main);
            let all_t = words(&e.title);
            let tags = words(&e.tags.replace(',', " "));
            let mut score = 0;
            let mut hit_title = 0;
            for w in &qs {
                if tw.iter().any(|t| stem(t) == *w) {
                    score += 6;
                    hit_title += 1;
                } else if all_t.iter().any(|t| stem(t) == *w) {
                    score += 3;
                } else if tags.iter().any(|t| stem(t) == *w) {
                    score += 2;
                }
            }
            if hit_title == 0 && score < 4 {
                return None;
            }
            // A name in the title's brackets said whole ("Grim HEX") counts like the name itself.
            if let Some(inner) = e.title.split_once('(').map(|(_, r)| r.trim_end_matches(')')) {
                let iw = words(inner);
                if !iw.is_empty() && qtext.contains(&format!(" {} ", iw.join(" "))) && iw.iter().any(|w| !w.chars().all(|c| c.is_ascii_digit())) {
                    score += 14 + 2 * iw.len() as i32;
                    hit_title = hit_title.max(1);
                }
            }
            // The whole name said in the question is the strongest sign.
            let name = format!(" {} ", tw.join(" "));
            if tw.len() > 1 && qtext.contains(&name) {
                score += 10 + 2 * tw.len() as i32;
            }
            if !tw.is_empty() && hit_title == tw.len() {
                score += 4;
            }
            // Short titles that only half match ("Vanduul Raids" for "vanduul") rank below the plain name;
            // a plain kind word left over ("Pyro System") costs nothing, a numeral ("Pyro I") more.
            for t in tw.iter().filter(|t| !qs.contains(&stem(t))) {
                score -= match t.as_str() {
                    "system" | "company" | "corporation" => -2,
                    "i" | "ii" | "iii" | "iv" | "v" | "vi" | "vii" | "viii" | "ix" | "x" => 2,
                    _ => 1,
                };
            }
            Some((score, e))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.title.len().cmp(&b.1.title.len())));
    scored.into_iter().take(max).map(|(_, e)| e.clone()).collect()
}

/// Markdown links to plain words, headings to lines, no images; trimmed whitespace.
pub fn plain(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let b = md.as_bytes();
    let mut i = 0;
    while i < b.len() {
        // An image: dropped whole.
        if b[i] == b'!' && b.get(i + 1) == Some(&b'[') {
            if let Some(end) = md[i..].find("](").and_then(|c| md[i + c..].find(')').map(|e| c + e)) {
                i += end + 1;
                continue;
            }
        }
        if b[i] == b'[' {
            if let Some(close) = md[i..].find("](") {
                let text = &md[i + 1..i + close];
                if let Some(end) = md[i + close..].find(')') {
                    out.push_str(text);
                    i += close + end + 1;
                    continue;
                }
            }
        }
        let c = md[i..].chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8();
    }
    let lines: Vec<String> = out
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim().replace("**", "").replace('*', ""))
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}

/// One article's text (and its facts), from the cache when it's under a month old.
pub fn article(data_dir: &Path, e: &Entry) -> Result<String> {
    let file = dir(data_dir).join(format!("{}.txt", e.id.replace(|c: char| !c.is_ascii_alphanumeric(), "_")));
    if let Ok(meta) = std::fs::metadata(&file) {
        let fresh = meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age < Duration::from_secs(30 * 86400));
        if fresh {
            if let Ok(t) = std::fs::read_to_string(&file) {
                return Ok(t);
            }
        }
    }
    let r: J = agent().get(&format!("{API}/{}", e.id)).query("include", "properties").set("User-Agent", UA).call()?.into_json()?;
    let d = &r["data"];
    let body = d["translations"]["en_EN"].as_str().unwrap_or("");
    let mut facts: Vec<String> = Vec::new();
    if let Some(props) = d["properties"].as_array() {
        let mut by: Vec<(String, Vec<String>)> = Vec::new();
        for p in props {
            let (Some(n), Some(v)) = (p["name"].as_str(), p["value"].as_str()) else { continue };
            if v.trim().is_empty() || v == "None" {
                continue;
            }
            match by.iter_mut().find(|(k, _)| k == n) {
                Some((_, vs)) => vs.push(v.to_owned()),
                None => by.push((n.to_owned(), vec![v.to_owned()])),
            }
        }
        for (k, vs) in by {
            facts.push(format!("{}: {}", spaced(&k), vs.join(", ")));
        }
    }
    let mut text = plain(body);
    if !facts.is_empty() {
        text = format!("{}\n{text}", facts.join("; "));
    }
    let _ = std::fs::create_dir_all(dir(data_dir));
    let _ = std::fs::write(&file, &text);
    Ok(text)
}

/// "jumpPointConnections" -> "jump point connections".
fn spaced(k: &str) -> String {
    let mut s = String::new();
    for c in k.chars() {
        if c.is_uppercase() {
            s.push(' ');
            s.extend(c.to_lowercase());
        } else {
            s.push(c);
        }
    }
    s
}

/// The Galactapedia's articles for a question, for the companion's prompt: the best fit in full
/// (up to about 3,000 characters), the next two shorter.
pub fn for_question(data_dir: &Path, question: &str) -> String {
    let hits = {
        let idx = INDEX.lock().expect("lore index");
        find(&idx, question, 3)
    };
    let mut out = String::new();
    for (i, e) in hits.iter().enumerate() {
        let Ok(t) = article(data_dir, e) else { continue };
        let cap = if i == 0 { 3000 } else { 1200 };
        out += &format!("[Galactapedia: {}] {}\n", e.title, crate::wire::truncate_utf8(&t, cap));
    }
    out
}

/// One Galactapedia article to start a quiet-time remark from, chosen by `pick`, from the places,
/// factions, people and history (not the ship and item pages). Empty before the index is in.
pub fn quiet_piece(data_dir: &Path, pick: usize) -> String {
    let e = {
        let idx = INDEX.lock().expect("lore index");
        let pool: Vec<&Entry> = idx
            .iter()
            .filter(|e| !["Ship", "Vehicle", "Weapon", "Item", "Component"].iter().any(|c| e.category.contains(c)))
            .collect();
        if pool.is_empty() {
            return String::new();
        }
        pool[pick % pool.len()].clone()
    };
    match article(data_dir, &e) {
        Ok(t) => format!("[Galactapedia: {}] {}\n", e.title, crate::wire::truncate_utf8(&t, 2500)),
        Err(_) => String::new(),
    }
}

/// The Galactapedia on where you are: the best article for each name (the place, then its body
/// and system), two at most, the first in full.
pub fn for_place(data_dir: &Path, names: &[&str]) -> String {
    let picks: Vec<Entry> = {
        let idx = INDEX.lock().expect("lore index");
        let mut v: Vec<Entry> = Vec::new();
        for (k, n) in names.iter().enumerate().filter(|(_, n)| !n.trim().is_empty()) {
            // After the place itself come the body and system: there the world beats a company of its name.
            let hits = find(&idx, n, 3);
            let world = |e: &Entry| e.category.contains("Planet") || e.category.contains("Moon") || e.category.contains("System") || e.title.ends_with(" System");
            let pick = if k > 0 { hits.iter().find(|e| world(e)).or(hits.first()).cloned() } else { hits.first().cloned() };
            if let Some(e) = pick {
                if !v.iter().any(|x| x.id == e.id) {
                    v.push(e);
                }
            }
            if v.len() >= 2 {
                break;
            }
        }
        v
    };
    let mut out = String::new();
    for (i, e) in picks.iter().enumerate() {
        let Ok(t) = article(data_dir, e) else { continue };
        out += &format!("[Galactapedia: {}] {}\n", e.title, crate::wire::truncate_utf8(&t, if i == 0 { 3000 } else { 1500 }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(id: &str, t: &str, tags: &str) -> Entry {
        Entry { id: id.into(), title: t.into(), tags: tags.into(), category: String::new() }
    }

    #[test]
    fn questions_find_their_articles() {
        let idx = vec![
            e("1", "Vanduul", "vanduul, alien"),
            e("2", "Vanduul Raids", "vanduul"),
            e("3", "Hurston (Stanton I)", "hurston, stanton"),
            e("4", "Hurston Dynamics", "hurston dynamics, weapons"),
            e("5", "Drake Interplanetary", "drake, ships"),
            e("6", "Pyro System", "pyro system, unclaimed system"),
            e("7", "Lorville", "lorville, hurston"),
        ];
        let t = |q: &str| find(&idx, q, 2).into_iter().map(|e| e.title).collect::<Vec<_>>();
        assert_eq!(t("Tell me about the Vanduul")[0], "Vanduul");
        assert_eq!(t("Who founded Drake Interplanetary?")[0], "Drake Interplanetary");
        assert_eq!(t("What does Hurston Dynamics make?")[0], "Hurston Dynamics");
        assert_eq!(t("what's the history of Pyro")[0], "Pyro System");
        assert!(t("how are you today").is_empty());
    }

    #[test]
    fn markdown_becomes_plain_words() {
        let md = "The [Pyro system](https://robertsspaceindustries.com/galactapedia/article/x-pyro) is **unclaimed**.\n# PLANETARY SYSTEM\n![img](a.png)Pyro is a flare star.";
        assert_eq!(plain(md), "The Pyro system is unclaimed.\nPLANETARY SYSTEM\nPyro is a flare star.");
        assert_eq!(spaced("jumpPointConnections"), "jump point connections");
    }

    #[test]
    #[ignore] // network
    fn live_galactapedia() {
        let items = fetch_index().unwrap();
        assert!(items.len() > 1000, "{}", items.len());
        let hit = find(&items, "Tell me about the Pyro system", 1);
        assert_eq!(hit[0].title, "Pyro System");
        let d = std::env::temp_dir().join("lore-live");
        let t = article(&d, &hit[0]).unwrap();
        assert!(t.contains("flare star") && t.contains("jump point connections"), "{t}");
    }
}

#[cfg(test)]
mod real_index {
    use super::*;

    #[test]
    #[ignore] // needs /tmp/gp_index.json
    fn questions_on_the_real_index() {
        let idx: Index = serde_json::from_slice(&std::fs::read("/tmp/gp_index.json").unwrap()).unwrap();
        for q in [
            "Tell me about the Vanduul",
            "Who founded Drake Interplanetary?",
            "What's the story of Pyro?",
            "What is Hurston Dynamics known for?",
            "Tell me about the Xi'an",
            "What happened at the Battle of Vega?",
            "Who is Imperator Addison?",
            "What's Lorville like?",
            "Tell me about the Banu Souli",
            "What do you know about microTech?",
            "What is the Advocacy?",
            "Tell me about Nine Tails",
            "Lorville", "Hurston", "Stanton", "New Babbage", "microTech", "Area18", "ArcCorp", "Levski", "Delamar", "Nyx",
            "Port Tressler", "Everus Harbor", "Orison", "Crusader", "Grim HEX", "Yela", "Daymar", "Ruin Station", "Checkmate",
        ] {
            let hits: Vec<String> = find(&idx.items, q, 3).into_iter().map(|e| e.title).collect();
            println!("{q:45} -> {hits:?}");
        }
    }
}
