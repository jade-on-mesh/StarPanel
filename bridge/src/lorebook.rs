//! Lore the companion carries with it, from the lore notes Jade gathered (community sheets): the
//! 'verse lies within our own Milky Way and shares Earth's history until the 2030s; each system's
//! star is a real one (its catalogue name, class, constellation and distance from Sol); and the
//! year each ship was introduced; and a timeline of events from 132 to 2951, with "This Month in
//! History" pieces. Looked up here, by the names, years and months a question says.

const SHIP_YEARS: &str = include_str!("../assets/lore/ship_years.csv");
const SYSTEM_STARS: &str = include_str!("../assets/lore/system_stars.csv");
/// date (YYYY-MM-DD), title, event, script (a "This Month in History" piece).
const TIMELINE: &str = include_str!("../assets/lore/timeline.csv");
/// keys (names, "|"-separated), source, note: lore from the notes Jade gathers (her notebooks).
const NOTES: &str = include_str!("../assets/lore/notes.csv");
/// keys, source ("Comm-Link: <title>"), note: in-universe lore read from every lore Comm-Link
/// (fiction, Galactic Guides, Portfolios, Time Capsules and more), in our own words, with the
/// out-of-universe parts (sales, development news) left out.
const COMMLINKS: &str = include_str!("../assets/lore/commlinks.csv");

/// Told to the brain every time.
pub const SETTING: &str = "The 'verse lies within our own Milky Way galaxy. Its history is Earth's own up to the 2030s, \
     and every system's star is a real star you can find in Earth's skies.";

/// Splits a CSV line (quoted fields with "" inside, as the sheets export).
fn fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter().map(|f| f.trim().trim_matches('*').trim().to_owned()).collect()
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect::<String>().split_whitespace().map(str::to_owned).collect()
}

fn said(q: &[String], name: &str) -> bool {
    let n = words(name);
    !n.is_empty() && q.windows(n.len()).any(|w| w == n.as_slice())
}

/// What this lore says about the systems and ships a question names (and the whole ship timeline
/// when it asks about ship history).
pub fn for_question(question: &str) -> String {
    let q = words(question);
    let mut out = String::new();
    // Notes on people, music, places, events and Comm-Link lore, matched by any of their names.
    // The most specific matches win (a longer name said beats a short one), at most four.
    out += &notes_for(&q);
    for line in SYSTEM_STARS.lines().skip(1) {
        let f = fields(line);
        if f.len() < 9 {
            continue;
        }
        let name = f[0].trim_end_matches(" System");
        if said(&q, name) || said(&q, &f[2]) {
            let dist = if f[7] == "0" { "home of humanity".to_owned() } else { format!("{} light-years from Sol", f[7]) };
            out += &format!(
                "[Star chart: {name}] Its star is {} (spectral class {}), in the constellation {}, {dist}; {} territory.\n",
                f[2],
                f[3],
                f[4],
                match f[8].as_str() {
                    "UEE" => "UEE",
                    "XIAN" => "Xi'an",
                    "BANU" => "Banu",
                    "VNCL" => "Vanduul",
                    "UNC" => "unclaimed",
                    "DEV" => "developing UEE",
                    o => o,
                }
            );
        }
    }
    let ships: Vec<(String, String)> = SHIP_YEARS
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f = fields(l);
            (f.len() >= 2 && !f[0].is_empty() && !f[1].is_empty()).then(|| (f[0].clone(), f[1].clone()))
        })
        .collect();
    // A ship named (by its full name, or the model without its maker: "Cutlass Black", "Idris").
    for (s, y) in &ships {
        let model = s.split_once(' ').map(|x| x.1).unwrap_or(s);
        let model = model.trim_end_matches(" Series");
        if said(&q, s) || (model.len() > 3 && said(&q, model)) {
            out += &format!("[Ship history: {s}] First introduced in {y}.\n");
        }
    }
    use chrono::Datelike;
    out += &timeline_for(question, chrono::Utc::now().month());
    let history = ["first ship", "oldest ship", "ship history", "history of ships", "when was the", "introduced", "timeline", "came out", "first flown", "how old is"];
    let t = question.to_lowercase();
    if history.iter().any(|h| t.contains(h)) && !ships.is_empty() && !out.contains("[Ship history") {
        let list: Vec<String> = ships.iter().map(|(s, y)| format!("{y} {s}")).collect();
        out += &format!("[Ship history: when each was introduced] {}\n", list.join("; "));
    }
    out
}

/// Whether the pilot is asking what the companion itself would do, likes or picks ("where would you
/// go?", "what's your favourite ship?", "if you could live anywhere…"): she answers as herself then,
/// from everything she knows of the 'verse, instead of turning the question back.
pub fn asks_her_opinion(question: &str) -> bool {
    let q = format!(" {} ", words(&question.replace('\u{2019}', "'")).join(" "));
    const ASKS: &[&str] = &[
        " would you ", " you would ", " you'd ", " would u ", " your favorite ", " your favourite ", " if you could ",
        " do you like ", " do you prefer ", " you rather ", " you pick ", " your pick ", " what about you ", " and you ",
        " you prefer ", " you like best ", " do you want ", " you want to ", " where do you ", " your dream ", " you choose ",
        " you recommend ", " do you think we should ", " your choice ",
    ];
    ASKS.iter().any(|a| q.contains(a))
}

/// A broad look at the 'verse for an answer about what she'd do: a varied handful of systems and
/// places from the Comm-Link notes (a different handful each time), so she has real places to pick from.
pub fn verse_digest(seed: u64, count: usize) -> String {
    let systems: Vec<String> = SYSTEM_STARS.lines().skip(1).filter_map(|l| fields(l).into_iter().next()).map(|n| n.trim_matches('*').to_lowercase()).filter(|n| !n.is_empty()).collect();
    let mut picks: Vec<(String, String)> = Vec::new();
    for line in COMMLINKS.lines().skip(1) {
        let f = fields(line);
        if f.len() < 3 {
            continue;
        }
        let keys: Vec<&str> = f[0].split('|').map(str::trim).collect();
        // A system's own note ("nyx|nyx system").
        if f[1].contains("Galactic Guide") && keys.iter().any(|k| systems.iter().any(|s| k == s || *k == format!("{s} system"))) {
            picks.push((f[1].clone(), f[2].clone()));
        }
    }
    picks.sort();
    picks.dedup_by(|a, b| a.1 == b.1);
    if picks.is_empty() {
        return String::new();
    }
    // A cheap shuffle by the seed: a different handful each time.
    let mut out = String::new();
    let mut x = (seed ^ 0x9E37_79B9_7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9) | 1;
    let mut taken = std::collections::BTreeSet::new();
    for _ in 0..40 {
        if taken.len() >= count {
            break;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let i = (x % picks.len() as u64) as usize;
        if taken.insert(i) {
            let (src, note) = &picks[i];
            let short: String = note.chars().take(260).collect();
            out += &format!("[Lore notes: {src}] {short}\n");
        }
    }
    let names: Vec<String> = SYSTEM_STARS.lines().skip(1).filter_map(|l| fields(l).into_iter().next()).map(|n| n.trim_matches('*').to_owned()).filter(|n| !n.is_empty()).collect();
    format!("[The 'verse at a glance] Known systems: {}.\n{out}", names.join(", "))
}

/// Every name the archive knows (note names, systems, ships), for checking that a place or thing
/// she names in an opinion is real.
pub fn vocabulary() -> String {
    let mut v = String::new();
    for src in [NOTES, COMMLINKS] {
        for line in src.lines().skip(1) {
            if let Some(k) = fields(line).into_iter().next() {
                v += " ";
                v += &k.replace('|', " ");
            }
        }
    }
    for src in [SYSTEM_STARS, SHIP_YEARS] {
        for line in src.lines().skip(1) {
            if let Some(k) = fields(line).into_iter().next() {
                v += " ";
                v += k.trim_matches('*');
            }
        }
    }
    v
}

/// The notes whose names the question says, best (most specific name) first, at most four.
fn notes_for(q: &[String]) -> String {
    let mut hits: Vec<(usize, usize, String)> = Vec::new();
    for (book, src) in [(0usize, NOTES), (1, COMMLINKS)] {
        for line in src.lines().skip(1) {
            let f = fields(line);
            if f.len() < 3 {
                continue;
            }
            let best = f[0]
                .split('|')
                .map(str::trim)
                .filter(|k| !k.is_empty() && said(q, k))
                .map(|k| words(k).len() * 100 + k.len())
                .max();
            if let Some(score) = best {
                // Jade's own notebook comes first on a tie.
                hits.push((score, book, format!("[Lore notes: {}] {}\n", f[1], f[2])));
            }
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out = String::new();
    for (_, _, line) in hits.into_iter().take(4) {
        if !out.contains(&line) {
            out += &line;
        }
    }
    out
}

/// The timeline's rows: (date, title, event, script). CSV rows can span lines (the scripts do).
fn timeline() -> Vec<(String, String, String, String)> {
    let mut rows = Vec::new();
    let mut rec = String::new();
    for line in TIMELINE.lines().skip(1) {
        if !rec.is_empty() {
            rec.push('\n');
        }
        rec.push_str(line);
        // A record is whole when its quotes balance.
        if rec.matches('"').count() % 2 == 0 {
            let f = fields(&rec);
            if f.len() >= 3 {
                rows.push((f[0].clone(), f[1].clone(), f[2].clone(), f.get(3).cloned().unwrap_or_default()));
            }
            rec.clear();
        }
    }
    rows
}

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const COMMON: &[&str] = &["about", "after", "where", "there", "their", "which", "first", "happened", "history", "tell", "what", "when", "years", "year", "month", "these", "those", "other", "would", "could", "should"];

/// Events for a question: a year or decade said ("2546", "the 2540s"), "this month in history" (the
/// month by Standard Earth Time, with its piece), a month and year, or names from the events.
pub fn timeline_for(question: &str, month_now: u32) -> String {
    let t = question.to_lowercase();
    let rows = timeline();
    let mut picks: Vec<usize> = Vec::new();
    let mut with_script = false;
    // "This month in history", "on this day", "what happened this month".
    if ["this month in history", "this month", "on this day", "today in history", "this day in history"].iter().any(|p| t.contains(p)) {
        let mm = format!("-{month_now:02}-");
        picks.extend(rows.iter().enumerate().filter(|(_, r)| r.0.contains(&mm)).map(|(i, _)| i));
        with_script = true;
    }
    // Years and decades: "2546", "in the 2540s".
    for w in t.split(|c: char| !c.is_ascii_alphanumeric()) {
        let (num, decade) = match w.strip_suffix('s') {
            Some(d) if d.len() == 4 && d.ends_with('0') && d.chars().all(|c| c.is_ascii_digit()) => (d, true),
            _ => (w, false),
        };
        if num.len() < 3 || num.len() > 4 || !num.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let y: i32 = num.parse().unwrap_or(0);
        if !(100..=2960).contains(&y) {
            continue;
        }
        // A month named with it narrows it ("May 2947").
        let month = MONTHS.iter().position(|m| t.contains(m)).map(|i| i as u32 + 1);
        for (i, r) in rows.iter().enumerate() {
            let ry: i32 = r.0.get(..4).and_then(|x| x.parse().ok()).unwrap_or(-1);
            let rm: u32 = r.0.get(5..7).and_then(|x| x.parse().ok()).unwrap_or(0);
            let year_ok = if decade { ry / 10 == y / 10 } else { ry == y };
            if year_ok && month.is_none_or(|m| m == rm) {
                picks.push(i);
            }
        }
    }
    // Names: rarer words of the question in an event's words ("Messer", "Jata", "Childress").
    if picks.is_empty() {
        let q: Vec<String> = words(question).into_iter().filter(|w| w.len() > 4 && !COMMON.contains(&w.as_str())).collect();
        let mut scored: Vec<(usize, usize)> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let ew = words(&format!("{} {}", r.1, r.2));
                (q.iter().filter(|w| ew.contains(w)).count(), i)
            })
            .filter(|(n, _)| *n > 0)
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let best = scored.first().map(|x| x.0).unwrap_or(0);
        picks.extend(scored.iter().filter(|(n, _)| *n == best && best > 0).take(4).map(|(_, i)| *i));
    }
    picks.sort();
    picks.dedup();
    let mut out = String::new();
    for (k, i) in picks.iter().take(8).enumerate() {
        let r = &rows[*i];
        out += &format!("[Timeline: {}{}] {}\n", r.0, if r.1.is_empty() { String::new() } else { format!(", {}", r.1) }, r.2);
        // "This month in history": the piece for the first event, to tell it in its own way.
        if with_script && k == 0 && !r.3.is_empty() {
            out += &format!("[This Month in History piece] {}\n", crate::wire::truncate_utf8(&r.3, 1500));
        }
    }
    out
}

/// One record to start a quiet-time remark from: an event from this month in history when there
/// is one, otherwise any event. `pick` chooses among them.
pub fn quiet_piece(pick: usize, month_now: u32) -> String {
    let rows = timeline();
    if rows.is_empty() {
        return String::new();
    }
    let mm = format!("-{month_now:02}-");
    let month: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| r.0.contains(&mm)).map(|(i, _)| i).collect();
    let i = if !month.is_empty() && pick % 2 == 0 { month[pick / 2 % month.len()] } else { pick % rows.len() };
    let r = &rows[i];
    let mut out = format!("[Timeline: {}{}] {}\n", r.0, if r.1.is_empty() { String::new() } else { format!(", {}", r.1) }, r.2);
    if !r.3.is_empty() {
        out += &format!("[This Month in History piece] {}\n", crate::wire::truncate_utf8(&r.3, 1500));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lore_notes_by_name() {
        let a = for_question("Who is Sara Vask?");
        assert!(a.contains("fronts Eridanus"), "{a}");
        let b = for_question("tell me about the band eridanus");
        assert!(b.contains("heavy metal supergroup"), "{b}");
        assert!(!for_question("how are you today").contains("Lore notes"));
        assert!(for_question("what is jynx gin?").contains("omphalotus"));
        assert!(for_question("tell me about the lumborbs on nyx i").contains("seed pods"));
        assert!(for_question("who is thorean basque").contains("Governing Committee"));
        for line in NOTES.lines().skip(1).chain(COMMLINKS.lines().skip(1)) {
            assert_eq!(fields(line).len(), 3, "{line}");
        }
    }

    #[test]
    fn commlink_lore() {
        let a = for_question("Who was Jerry, the first Banu?");
        assert!(a.contains("Vernon Tar") && a.contains("Comm-Link"), "{a}");
        let b = for_question("What is the Zona Souli?");
        assert!(b.contains("Banu protection outfit"), "{b}");
        let c = for_question("tell me about the Siege of Orison");
        assert!(c.contains("Mendo Ren"), "{c}");
        // At most four notes, the most specific name first.
        let d = for_question("Tell me about Nine Tails, XenoThreat, Grim HEX, the CDF and the Vanduul");
        assert!(d.matches("[Lore notes").count() <= 4, "{d}");
        // Out-of-universe words never made it into the Comm-Link notes.
        for line in COMMLINKS.lines().skip(1) {
            let l = words(line);
            for w in ["pledge", "backers", "star citizen", "cloud imperium", "livestream", "concept sale"] {
                assert!(!said(&l, w), "{w}: {line}");
            }
        }
    }

    #[test]
    fn quiet_pieces() {
        for k in 0..6 {
            let p = quiet_piece(k * 7919, 5);
            assert!(p.starts_with("[Timeline: "), "{p}");
        }
    }

    #[test]
    fn stars_and_ships() {
        let a = for_question("What star is Stanton?");
        assert!(a.contains("18 Scorpii") && a.contains("45 light-years") && a.contains("UEE"), "{a}");
        let b = for_question("Tell me about the Baker system");
        assert!(b.contains("V4046 Sagittarii AB"), "{b}");
        let c = for_question("When did the Idris come out?");
        assert!(c.contains("[Ship history: Aegis Idris] First introduced in 2551."), "{c}");
        assert!(for_question("how old is the Cutlass Black").contains("2845"));
        assert!(for_question("What's the oldest ship still flying?").contains("2137 RSI Zeus Mk I"));
        assert!(for_question("Is Sol where it all began?").contains("home of humanity"));
        assert_eq!(fields(r#"a,"+71° 49' 54""",577"#), vec!["a", "+71° 49' 54\"", "577"]);
        let rows = timeline();
        assert!(rows.len() > 150, "{}", rows.len());
        let a = timeline_for("What happened in 2546?", 1);
        assert!(a.contains("Ivar Messer"), "{a}");
        let b = timeline_for("Tell me about the Atrocity at Jata", 1);
        assert!(b.contains("2546-08-23"), "{b}");
        let c = timeline_for("What's this month in history?", 5);
        assert!(c.contains("-05-") && c.contains("[This Month in History piece]"), "{c}");
        assert!(timeline_for("what happened in the 2070s", 1).contains("Childress"));
        assert!(timeline_for("how are you", 1).is_empty());
    }

    #[test]
    fn her_opinion() {
        for q in ["I was thinking, where would you go on a trip?", "No, that's why I was asking you where you would go.", "What's your favourite ship?", "If you could live anywhere, where?", "Where\u{2019}d you go? I mean, where you'd go."] {
            assert!(asks_her_opinion(q), "{q}");
        }
        for q in ["Tell me about Anthony Tanaka.", "Play the radio.", "Where is Lorville?", "How much fuel do we have?"] {
            assert!(!asks_her_opinion(q), "{q}");
        }
        let a = verse_digest(42, 10);
        let b = verse_digest(43, 10);
        assert!(a.starts_with("[The 'verse at a glance] Known systems:") && a.contains("Nyx") && a.contains("Galactic Guide"), "{a}");
        assert_ne!(a, b, "a different handful each time");
        let v = vocabulary();
        assert!(v.contains("terra") && v.contains("Banu") || v.contains("banu"), "Banu and Terra are known names");
    }
}
