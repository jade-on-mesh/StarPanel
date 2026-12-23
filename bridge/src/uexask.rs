//! The companion's market questions, from UEX (uexcorp.space, the community's market data, as the
//! trade page uses): what a commodity sells for and where, the most profitable runs (profit per
//! SCU and return on investment), and players' listings on the UEX marketplace.
//!
//! Prices and terminals are fetched whole (no position is sent) and kept half an hour; the best
//! runs are worked out here. Where you are only picks the system to look in, on this PC.

use anyhow::{anyhow, Result};
use serde_json::Value as J;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const UEX: &str = "https://api.uexcorp.uk/2.0";

struct Data {
    at: Instant,
    prices: Vec<J>,
    /// terminal id -> (short name, system)
    terminals: HashMap<i64, (String, String)>,
    /// (id, name, code)
    commodities: Vec<(i64, String, String)>,
}

static DATA: Mutex<Option<Data>> = Mutex::new(None);
static MARKET: Mutex<Option<(Instant, Vec<J>)>> = Mutex::new(None);

fn get(path: &str) -> Result<Vec<J>> {
    let a = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(40)).build();
    let r: J = a.get(&format!("{UEX}/{path}")).set("User-Agent", "StarScreen (github.com/jade-on-mesh/StarScreen)").call()?.into_json()?;
    r["data"].as_array().cloned().ok_or_else(|| anyhow!("UEX gave no data for {path}"))
}

fn num(v: &J, k: &str) -> f64 {
    v[k].as_f64().or_else(|| v[k].as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0)
}
fn text<'a>(v: &'a J, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn load() -> Result<()> {
    if DATA.lock().expect("uex").as_ref().is_some_and(|d| d.at.elapsed() < Duration::from_secs(1800)) {
        return Ok(());
    }
    let prices = get("commodities_prices_all")?;
    let terms = get("terminals?type=commodity")?;
    let comms = get("commodities")?;
    let terminals = terms
        .iter()
        .filter_map(|t| {
            let id = t["id"].as_i64()?;
            let nick = text(t, "nickname");
            let name = if nick.is_empty() { text(t, "name") } else { nick };
            Some((id, (name.to_owned(), text(t, "star_system_name").to_owned())))
        })
        .collect();
    let commodities = comms.iter().filter_map(|c| Some((c["id"].as_i64()?, text(c, "name").to_owned(), text(c, "code").to_owned()))).collect();
    *DATA.lock().expect("uex") = Some(Data { at: Instant::now(), prices, terminals, commodities });
    Ok(())
}

#[derive(Debug, PartialEq)]
pub enum Ask {
    /// What a commodity sells for, and where.
    Price(String),
    /// The best runs: for one commodity, or any.
    Routes(Option<String>),
    /// The routes UEX scores highest (its route score: what traders favour), for one commodity or any.
    Popular(Option<String>),
    /// Players' listings for something on the UEX marketplace.
    Market(String),
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().map(str::to_owned).collect()
}

/// Edits between two words (spoken names come out spelled every which way: "quantanium").
fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1]));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// The commodity a question names (the longest name said; codes like "QUAN" too). Names in
/// brackets ("Laranite (Raw)") count only when the brackets are said; long words may be a letter
/// or two off.
pub fn commodity_in(names: &[(i64, String, String)], text: &str) -> Option<String> {
    let tw = words(text);
    let w = format!(" {} ", tw.join(" "));
    // 3 said exactly, 2 by its code, 1 a letter or two off; 0 not said.
    let fit = |nw: &[String], code: &str| -> u8 {
        if nw.is_empty() || nw.len() > tw.len() {
            return 0;
        }
        if tw.windows(nw.len()).any(|win| win.iter().zip(nw).all(|(a, b)| a == b)) {
            return 3;
        }
        if code.len() >= 4 && w.contains(&format!(" {} ", code.to_lowercase())) {
            return 2;
        }
        if tw.windows(nw.len()).any(|win| win.iter().zip(nw).all(|(a, b)| a == b || (b.len() >= 6 && edits(a, b) <= 2))) {
            return 1;
        }
        0
    };
    names
        .iter()
        .map(|(_, n, c)| (fit(&words(n), c), n))
        .filter(|(f, _)| *f > 0)
        .max_by_key(|(f, n)| (*f, words(n).len(), usize::MAX - n.len()))
        .map(|(_, n)| n.clone())
}

/// What a market question asks, given the commodity names.
pub fn ask_with(names: &[(i64, String, String)], text: &str) -> Option<Ask> {
    let t = text.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|x| t.contains(x));
    let comm = commodity_in(names, text);
    if has(&["marketplace", "anyone selling", "anybody selling", "players selling", "player selling", "for sale by"]) {
        let what = t
            .split(['?', '.'])
            .next()
            .unwrap_or("")
            .replace("on the uex marketplace", "")
            .replace("on the marketplace", "")
            .replace("marketplace", "");
        let what = ["is anyone selling ", "is anybody selling ", "anyone selling ", "are players selling ", "players selling ", "selling ", "price of ", "for "]
            .iter()
            .find_map(|p| what.find(p).map(|i| what[i + p.len()..].trim().to_owned()))
            .unwrap_or_default();
        let what = what.trim_start_matches("a ").trim_start_matches("an ").trim_start_matches("the ").trim().to_owned();
        return (!what.is_empty()).then_some(Ask::Market(what));
    }
    if has(&["popular", "favourite route", "favorite route", "most traded", "what are people hauling", "what's everyone hauling"]) {
        return Some(Ask::Popular(comm));
    }
    if has(&["route", "trade run", "best run", "profit per scu", "per scu profit", "roi", "return on", "most profitable", "what should i haul", "what to haul", "best to haul", "popular run", "cargo run"]) {
        return Some(Ask::Routes(comm));
    }
    let c = comm?;
    if has(&["price", "how much", "sell", "buy", "worth", "going for", "where can i", "where do i", "where to"]) {
        return Some(Ask::Price(c));
    }
    None
}

/// The question, if it's about the market (loads UEX's commodity names the first time).
pub fn ask(text: &str) -> Option<Ask> {
    let t = text.to_lowercase();
    // Cheap first look, so ordinary talk doesn't fetch anything.
    let maybe = ["price", "sell", "buy", "route", "run", "haul", "roi", "profit", "marketplace", "worth", "how much", "return on", "going for", "cargo", "popular", "traded"].iter().any(|w| t.contains(w));
    if !maybe {
        return None;
    }
    if load().is_err() {
        return None;
    }
    let g = DATA.lock().expect("uex");
    let d = g.as_ref()?;
    ask_with(&d.commodities, text)
}

fn money(n: f64) -> String {
    let n = n.round() as i64;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// One run: a commodity bought at one terminal and sold at another in the same system.
#[derive(Clone, Debug)]
pub struct Run {
    pub commodity: String,
    pub from: String,
    pub to: String,
    pub system: String,
    pub buy: f64,
    pub sell: f64,
}

impl Run {
    pub fn margin(&self) -> f64 {
        self.sell - self.buy
    }
    pub fn roi(&self) -> f64 {
        if self.buy > 0.0 { 100.0 * self.margin() / self.buy } else { 0.0 }
    }
}

/// The best run for each commodity in `system` (or any), most profit per SCU first. Only
/// terminals with stock to sell and demand to buy count.
pub fn runs(prices: &[J], terminals: &HashMap<i64, (String, String)>, system: &str, only: Option<&str>) -> Vec<Run> {
    let mut by: HashMap<String, (Option<(f64, i64)>, Option<(f64, i64)>)> = HashMap::new();
    for p in prices {
        let c = text(p, "commodity_name");
        if only.is_some_and(|o| !o.eq_ignore_ascii_case(c)) {
            continue;
        }
        let tid = p["id_terminal"].as_i64().unwrap_or(0);
        let Some((_, sys)) = terminals.get(&tid) else { continue };
        if !system.is_empty() && !sys.eq_ignore_ascii_case(system) {
            continue;
        }
        let e = by.entry(c.to_owned()).or_default();
        let (buy, sell) = (num(p, "price_buy"), num(p, "price_sell"));
        if buy > 0.0 && num(p, "scu_buy") > 0.0 && e.0.is_none_or(|(b, _)| buy < b) {
            e.0 = Some((buy, tid));
        }
        if sell > 0.0 && e.1.is_none_or(|(s, _)| sell > s) {
            e.1 = Some((sell, tid));
        }
    }
    let mut out: Vec<Run> = by
        .into_iter()
        .filter_map(|(c, (b, s))| {
            let ((buy, bt), (sell, st)) = (b?, s?);
            (sell > buy && bt != st).then(|| Run {
                commodity: c,
                from: terminals[&bt].0.clone(),
                to: terminals[&st].0.clone(),
                system: terminals[&bt].1.clone(),
                buy,
                sell,
            })
        })
        .collect();
    out.sort_by(|a, b| b.margin().total_cmp(&a.margin()));
    out
}

/// What the panels' card shows: title, subtitle, rows ("left|right"), and its source.
pub type Card = (String, String, Vec<String>, String);

/// Answers a market question: what to say, and the card for the panels.
pub fn answer(q: &Ask, here_system: &str) -> Result<(String, Option<Card>)> {
    match q {
        Ask::Market(what) => market(what),
        _ => {
            load()?;
            let g = DATA.lock().expect("uex");
            let d = g.as_ref().ok_or_else(|| anyhow!("no UEX data"))?;
            let sys = if here_system.is_empty() { "Stanton" } else { here_system };
            match q {
                Ask::Price(c) => Ok(price(d, c, sys)),
                Ask::Routes(c) => Ok(routes(d, c.as_deref(), sys)),
                Ask::Popular(c) => {
                    // The commodities to ask UEX about: the one named, else the eight most profitable here.
                    let ids: Vec<(i64, String)> = match c {
                        Some(c) => d.commodities.iter().filter(|(_, n, _)| n.eq_ignore_ascii_case(c)).map(|(i, n, _)| (*i, n.clone())).collect(),
                        None => {
                            let top: Vec<String> = runs(&d.prices, &d.terminals, sys, None).into_iter().take(8).map(|r| r.commodity).collect();
                            d.commodities.iter().filter(|(_, n, _)| top.contains(n)).map(|(i, n, _)| (*i, n.clone())).collect()
                        }
                    };
                    drop(g);
                    popular(&ids, sys, c.as_deref())
                }
                Ask::Market(_) => unreachable!(),
            }
        }
    }
}

fn price(d: &Data, c: &str, sys: &str) -> (String, Option<Card>) {
    let rows: Vec<&J> = d.prices.iter().filter(|p| text(p, "commodity_name").eq_ignore_ascii_case(c)).collect();
    let in_sys = |p: &&J| d.terminals.get(&p["id_terminal"].as_i64().unwrap_or(0)).is_some_and(|t| t.1.eq_ignore_ascii_case(sys));
    let local: Vec<&J> = rows.iter().copied().filter(in_sys).collect();
    let pool = if local.is_empty() { rows } else { local };
    let name = |p: &J| d.terminals.get(&p["id_terminal"].as_i64().unwrap_or(0)).map(|t| t.0.clone()).unwrap_or_default();
    let mut buys: Vec<&J> = pool.iter().copied().filter(|p| num(p, "price_buy") > 0.0).collect();
    buys.sort_by(|a, b| num(a, "price_buy").total_cmp(&num(b, "price_buy")));
    let mut sells: Vec<&J> = pool.iter().copied().filter(|p| num(p, "price_sell") > 0.0).collect();
    sells.sort_by(|a, b| num(b, "price_sell").total_cmp(&num(a, "price_sell")));
    if buys.is_empty() && sells.is_empty() {
        return (format!("The market has no prices for {c} right now."), None);
    }
    let mut say = c.to_owned();
    let mut card = Vec::new();
    if let Some(s) = sells.first() {
        say += &format!(" sells best at {} for {} aUEC a unit", name(s), money(num(s, "price_sell")));
    }
    if let Some(b) = buys.first() {
        say += &format!("{} you can buy it at {} for {}", if sells.is_empty() { "" } else { ", and" }, name(b), money(num(b, "price_buy")));
        if let Some(s) = sells.first() {
            let m = num(s, "price_sell") - num(b, "price_buy");
            if m > 0.0 {
                say += &format!(", about {} profit a unit", money(m));
            }
        }
    }
    say += ".";
    for s in sells.iter().take(2) {
        card.push(format!("Sell: {}|{}/SCU", name(s), money(num(s, "price_sell"))));
    }
    for b in buys.iter().take(2) {
        card.push(format!("Buy: {}|{}/SCU", name(b), money(num(b, "price_buy"))));
    }
    (say, Some((c.to_owned(), format!("Commodity prices, {sys}"), card, "UEX".into())))
}

fn routes(d: &Data, c: Option<&str>, sys: &str) -> (String, Option<Card>) {
    let mut rs = runs(&d.prices, &d.terminals, sys, c);
    if rs.is_empty() {
        rs = runs(&d.prices, &d.terminals, "", c);
    }
    if rs.is_empty() {
        return (match c { Some(c) => format!("I can't find a profitable run for {c} right now."), None => "I can't find a profitable run right now.".into() }, None);
    }
    let card_rows: Vec<String> = rs.iter().take(4).map(|r| format!("{}: {} > {}|+{} {:.0}%", r.commodity, r.from, r.to, money(r.margin()), r.roi())).collect();
    let say = match c {
        Some(c) => {
            let r = &rs[0];
            format!(
                "The best {c} run in {} buys at {} for {} and sells at {} for {}: {} profit a unit, a {:.0} percent return.",
                r.system, r.from, money(r.buy), r.to, money(r.sell), money(r.margin()), r.roi()
            )
        }
        None => {
            let top: Vec<String> = rs.iter().take(3).map(|r| format!("{}, {} to {}, {} a unit at {:.0} percent", r.commodity, r.from, r.to, money(r.margin()), r.roi())).collect();
            format!("The most profitable runs in {} right now: {}.", rs[0].system, top.join("; "))
        }
    };
    let title = c.map(|c| format!("{c} runs")).unwrap_or_else(|| "Best runs".into());
    (say, Some((title, format!("Profit per SCU and return, {}", rs[0].system), card_rows, "UEX".into())))
}

static ROUTES: Mutex<Option<HashMap<i64, (Instant, Vec<J>)>>> = Mutex::new(None);

/// UEX's routes for a commodity (its route score among them), kept half an hour. Only the
/// commodity is asked for, never where you are.
fn routes_for(id: i64) -> Result<Vec<J>> {
    if let Some((t, v)) = ROUTES.lock().expect("routes").as_ref().and_then(|m| m.get(&id)) {
        if t.elapsed() < Duration::from_secs(1800) {
            return Ok(v.clone());
        }
    }
    let v = get(&format!("commodities_routes?id_commodity={id}"))?;
    ROUTES.lock().expect("routes").get_or_insert_with(HashMap::new).insert(id, (Instant::now(), v.clone()));
    Ok(v)
}

/// The best-scored routes from UEX's route list, in `sys` when it has some there.
pub fn rank_popular(all: &[J], sys: &str) -> Vec<J> {
    let in_sys: Vec<J> = all.iter().filter(|r| text(r, "origin_star_system_name").eq_ignore_ascii_case(sys) && text(r, "destination_star_system_name").eq_ignore_ascii_case(sys)).cloned().collect();
    let mut v = if in_sys.is_empty() { all.to_vec() } else { in_sys };
    v.sort_by(|a, b| num(b, "score").total_cmp(&num(a, "score")));
    v
}

fn popular(ids: &[(i64, String)], sys: &str, named: Option<&str>) -> Result<(String, Option<Card>)> {
    let mut all = Vec::new();
    for (id, _) in ids.iter().take(8) {
        if let Ok(v) = routes_for(*id) {
            all.extend(v);
        }
    }
    let ranked = rank_popular(&all, sys);
    if ranked.is_empty() {
        return Ok(("UEX has no scored routes for that right now.".into(), None));
    }
    // "TDD - Trade and Development Division - Cloudview Center - Orison" -> "Orison".
    let term = |r: &J, k: &str| text(r, k).rsplit(" - ").next().unwrap_or("").trim().to_owned();
    let per_scu = |r: &J| num(r, "price_destination") - num(r, "price_origin");
    let line = |r: &J| format!("{}, {} to {}, {} a unit", text(r, "commodity_name"), term(r, "origin_terminal_name"), term(r, "destination_terminal_name"), money(per_scu(r)));
    let say = match named {
        Some(c) => format!("The {c} route traders rate highest on UEX: {}, a {:.0} percent return.", line(&ranked[0]), num(&ranked[0], "price_roi")),
        None => format!("The routes UEX rates highest right now: {}.", ranked.iter().take(3).map(line).collect::<Vec<_>>().join("; ")),
    };
    let rows = ranked
        .iter()
        .take(4)
        .map(|r| format!("{}: {} > {}|+{} {:.0}%", text(r, "commodity_name"), term(r, "origin_terminal_name"), term(r, "destination_terminal_name"), money(per_scu(r)), num(r, "price_roi")))
        .collect();
    let title = named.map(|c| format!("Popular {c} routes")).unwrap_or_else(|| "Popular routes".into());
    Ok((say, Some((title, "UEX route score".into(), rows, "UEX".into()))))
}

fn market(what: &str) -> Result<(String, Option<Card>)> {
    let fresh = MARKET.lock().expect("market").as_ref().is_some_and(|(t, _)| t.elapsed() < Duration::from_secs(600));
    if !fresh {
        let l = get("marketplace_listings")?;
        *MARKET.lock().expect("market") = Some((Instant::now(), l));
    }
    let g = MARKET.lock().expect("market");
    let all = &g.as_ref().ok_or_else(|| anyhow!("no listings"))?.1;
    let want = words(what);
    let mut hits: Vec<&J> = all
        .iter()
        .filter(|l| text(l, "operation") == "sell" && num(l, "price") > 0.0)
        .filter(|l| {
            let tw = words(text(l, "title"));
            want.iter().all(|w| tw.iter().any(|t| t == w || (w.len() > 3 && t.starts_with(w.as_str()))))
        })
        .collect();
    hits.sort_by(|a, b| num(a, "price").total_cmp(&num(b, "price")));
    if hits.is_empty() {
        return Ok((format!("Nobody on the UEX marketplace is selling {what} right now."), None));
    }
    let l = hits[0];
    let at = text(l, "location");
    let say = format!(
        "{} on the UEX marketplace. The cheapest is {} for {} {}{}.",
        if hits.len() == 1 { "One player is selling it".to_owned() } else { format!("{} players are selling it", hits.len()) },
        text(l, "title"),
        money(num(l, "price")),
        if text(l, "currency") == "UEC" { "aUEC" } else { text(l, "currency") },
        if at.is_empty() { String::new() } else { format!(", at {at}") }
    );
    let rows = hits.iter().take(4).map(|l| format!("{} ({})|{}", text(l, "title"), text(l, "user_username"), money(num(l, "price")))).collect();
    Ok((say, Some((what.to_owned(), "Player listings".into(), rows, "UEX marketplace".into()))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn names() -> Vec<(i64, String, String)> {
        vec![(1, "Laranite".into(), "LARA".into()), (2, "Quantanium".into(), "QUAN".into()), (3, "Gold".into(), "GOLD".into()), (4, "Refined Gold".into(), "RGLD".into())]
    }

    #[test]
    fn questions() {
        let n = names();
        assert_eq!(ask_with(&n, "What's the price of Laranite?"), Some(Ask::Price("Laranite".into())));
        assert_eq!(ask_with(&n, "Where can I sell quantainium"), Some(Ask::Price("Quantanium".into())));
        assert_eq!(ask_with(&n, "What's the best route for gold?"), Some(Ask::Routes(Some("Gold".into()))));
        assert_eq!(ask_with(&n, "What's the most profitable trade route right now?"), Some(Ask::Routes(None)));
        assert_eq!(ask_with(&n, "what's the ROI on refined gold"), Some(Ask::Routes(Some("Refined Gold".into()))));
        assert_eq!(ask_with(&n, "Is anyone selling a Sadaryx on the marketplace?"), Some(Ask::Market("sadaryx".into())));
        assert_eq!(ask_with(&n, "tell me about Pyro"), None);
        assert_eq!(ask_with(&n, "What are the most popular trade routes?"), Some(Ask::Popular(None)));
        assert_eq!(ask_with(&n, "what's a popular gold route"), Some(Ask::Popular(Some("Gold".into()))));
    }

    #[test]
    fn popular_by_score() {
        let all = vec![
            json!({"commodity_name": "Agricium", "origin_star_system_name": "Stanton", "destination_star_system_name": "Stanton", "score": 2289740, "price_origin": 8892, "price_destination": 12000, "origin_terminal_name": "ArcCorp Mining Area 141", "destination_terminal_name": "Admin - ARC-L4", "price_roi": 34.9}),
            json!({"commodity_name": "Gold", "origin_star_system_name": "Pyro", "destination_star_system_name": "Pyro", "score": 9999999, "price_origin": 1, "price_destination": 2}),
            json!({"commodity_name": "Agricium", "origin_star_system_name": "Stanton", "destination_star_system_name": "Stanton", "score": 813810, "price_origin": 8892, "price_destination": 9000}),
        ];
        let r = rank_popular(&all, "Stanton");
        assert_eq!(r.len(), 2);
        assert_eq!(num(&r[0], "score") as i64, 2289740);
    }

    #[test]
    fn best_runs() {
        let terms: HashMap<i64, (String, String)> = [(1, ("Area18".to_string(), "Stanton".to_string())), (2, ("Lorville".into(), "Stanton".into())), (3, ("Ruin".into(), "Pyro".into()))].into();
        let p = vec![
            json!({"commodity_name": "Laranite", "id_terminal": 1, "price_buy": 2400, "scu_buy": 500, "price_sell": 0}),
            json!({"commodity_name": "Laranite", "id_terminal": 2, "price_buy": 0, "price_sell": 3050}),
            json!({"commodity_name": "Laranite", "id_terminal": 3, "price_buy": 0, "price_sell": 9000}),
            json!({"commodity_name": "Gold", "id_terminal": 2, "price_buy": 5000, "scu_buy": 10, "price_sell": 0}),
            json!({"commodity_name": "Gold", "id_terminal": 1, "price_buy": 0, "price_sell": 5300}),
        ];
        let r = runs(&p, &terms, "Stanton", None);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].commodity.as_str(), r[0].from.as_str(), r[0].to.as_str(), r[0].margin()), ("Laranite", "Area18", "Lorville", 650.0));
        assert!((r[0].roi() - 27.08).abs() < 0.1);
        assert_eq!(money(1234567.0), "1,234,567");
    }
}

#[cfg(test)]
mod real {
    use super::*;

    #[test]
    #[ignore] // needs /tmp/upa.json, /tmp/ut.json, /tmp/uc.json and /tmp/ml.json from UEX
    fn the_real_market() {
        let rd = |f: &str| -> Vec<J> { serde_json::from_slice::<J>(&std::fs::read(f).unwrap()).unwrap()["data"].as_array().unwrap().clone() };
        let terms = rd("/tmp/ut.json");
        let comms = rd("/tmp/uc.json");
        let d = Data {
            at: Instant::now(),
            prices: rd("/tmp/upa.json"),
            terminals: terms.iter().filter_map(|t| Some((t["id"].as_i64()?, ((if text(t, "nickname").is_empty() { text(t, "name") } else { text(t, "nickname") }).to_owned(), text(t, "star_system_name").to_owned())))).collect(),
            commodities: comms.iter().filter_map(|c| Some((c["id"].as_i64()?, text(c, "name").to_owned(), text(c, "code").to_owned()))).collect(),
        };
        for q in ["What's the price of Laranite?", "Where can I sell quantanium?", "What's the best route for agricium?", "What are the most profitable trade routes?", "What's the ROI on medical supplies?"] {
            let a = ask_with(&d.commodities, q).unwrap();
            let (say, card) = match &a { Ask::Price(c) => price(&d, c, "Stanton"), Ask::Routes(c) => routes(&d, c.as_deref(), "Stanton"), _ => unreachable!() };
            println!("{q}\n  {a:?}\n  {say}\n  {:?}", card.map(|c| c.2));
        }
        *MARKET.lock().unwrap() = Some((Instant::now(), rd("/tmp/ml.json")));
        println!("{:?}", market("sadaryx").unwrap().0);
    }
}
