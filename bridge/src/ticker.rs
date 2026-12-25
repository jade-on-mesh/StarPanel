//! The LED ticker: market prices from UEX (uexcorp.space, the community's market data) scrolling on
//! HUB75 LED matrix panels driven by an ESP32 (firmware env "ticker"). UEX's public commodity list
//! gives each commodity's average buy and sell price; StarScreen keeps one price a day per commodity
//! on this PC (ticker_hist.json) to show how far it moved since yesterday. Nothing from the game
//! goes to UEX.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value as J;

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const UEX: &str = "https://api.uexcorp.uk/2.0/commodities";
const ITEMS: [u16; 10] = [id::TICKER_1, id::TICKER_2, id::TICKER_3, id::TICKER_4, id::TICKER_5, id::TICKER_6, id::TICKER_7, id::TICKER_8, id::TICKER_9, id::TICKER_10];
pub const DEFAULT_CODES: &[&str] = &["QUAN", "LARA", "AGRI", "GOLD", "TARA", "BEXA", "TITA", "STIL", "HADA", "DIAM"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Config {
    /// Commodity codes in the order they scroll (at most 10).
    #[serde(default = "default_codes")]
    pub codes: Vec<String>,
    /// 64x32 panels chained (1..4).
    #[serde(default = "one")]
    pub panels: u8,
    /// 1..5.
    #[serde(default = "three")]
    pub speed: u8,
    /// 5..100 %.
    #[serde(default = "forty")]
    pub brightness: u8,
    /// "scroll" (a big line and a smaller one below) or "flip" (one whole item at a time).
    #[serde(default = "scroll")]
    pub style: String,
}

fn scroll() -> String {
    "scroll".into()
}

fn default_codes() -> Vec<String> {
    DEFAULT_CODES.iter().map(|s| s.to_string()).collect()
}
fn one() -> u8 {
    1
}
fn three() -> u8 {
    3
}
fn forty() -> u8 {
    40
}

impl Default for Config {
    fn default() -> Self {
        Config { codes: default_codes(), panels: 1, speed: 3, brightness: 40, style: scroll() }
    }
}

fn cfg_file(d: &Path) -> PathBuf {
    d.join("ticker.json")
}
fn hist_file(d: &Path) -> PathBuf {
    d.join("ticker_hist.json")
}

pub fn load(d: &Path) -> Config {
    std::fs::read(cfg_file(d)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(d: &Path, c: &Config) -> Result<()> {
    std::fs::write(cfg_file(d), serde_json::to_vec_pretty(c)?)?;
    *CONFIG.lock().expect("ticker") = c.clone();
    Ok(())
}

pub static CONFIG: LazyLock<Mutex<Config>> = LazyLock::new(|| Mutex::new(Config::default()));

#[derive(Clone, Debug, Default, Serialize)]
pub struct Commodity {
    pub code: String,
    pub name: String,
    pub sell: f64,
    pub buy: f64,
}

/// The latest list from UEX, when it came.
pub static MARKET: LazyLock<Mutex<Option<(Instant, Vec<Commodity>)>>> = LazyLock::new(|| Mutex::new(None));

/// One sell price per commodity per day: day number → code → price.
type History = BTreeMap<i64, BTreeMap<String, f64>>;

fn today() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64 / 86400).unwrap_or(0)
}

fn parse(list: &[J]) -> Vec<Commodity> {
    list.iter()
        .filter(|c| c["is_sellable"].as_i64() == Some(1) && c["price_sell"].as_f64().unwrap_or(0.0) > 0.0)
        .map(|c| Commodity {
            code: c["code"].as_str().unwrap_or("").to_owned(),
            name: c["name"].as_str().unwrap_or("").to_owned(),
            sell: c["price_sell"].as_f64().unwrap_or(0.0),
            buy: c["price_buy"].as_f64().unwrap_or(0.0),
        })
        .filter(|c| !c.code.is_empty())
        .collect()
}

/// The change since the newest day before today, in percent.
fn change(hist: &History, day: i64, code: &str, now: f64) -> Option<f64> {
    let (_, prev) = hist.range(..day).rev().find(|(_, m)| m.contains_key(code))?;
    let p = *prev.get(code)?;
    (p > 0.0).then(|| (now - p) / p * 100.0)
}

/// The panel's line for one commodity: "QUAN|150882|-2.1".
fn item(c: &Commodity, ch: Option<f64>) -> String {
    let ch = ch.map(|v| format!("{v:.1}")).unwrap_or_default();
    let s = format!("{}|{:.0}|{}", c.code, c.sell, ch);
    crate::wire::truncate_utf8(&s, 63).to_owned()
}

pub struct Ticker {
    data_dir: PathBuf,
    hist: History,
    fetching: bool,
    rx: Option<std::sync::mpsc::Receiver<Result<Vec<Commodity>>>>,
    last_try: Option<Instant>,
}

impl Ticker {
    pub fn new(data_dir: &Path) -> Ticker {
        *CONFIG.lock().expect("ticker") = load(data_dir);
        let hist = std::fs::read(hist_file(data_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Ticker { data_dir: data_dir.to_owned(), hist, fetching: false, rx: None, last_try: None }
    }

    /// Fetches UEX's list every half hour, only while a ticker is plugged in.
    fn refresh(&mut self, now: Instant, wanted: bool) {
        if let Some(rx) = &self.rx {
            if let Ok(r) = rx.try_recv() {
                self.fetching = false;
                self.rx = None;
                match r {
                    Ok(list) => {
                        let day = today();
                        let e = self.hist.entry(day).or_default();
                        for c in &list {
                            e.insert(c.code.clone(), c.sell);
                        }
                        // A fortnight is plenty.
                        while self.hist.len() > 14 {
                            let first = *self.hist.keys().next().expect("non-empty");
                            self.hist.remove(&first);
                        }
                        let _ = serde_json::to_vec(&self.hist).map(|b| std::fs::write(hist_file(&self.data_dir), b));
                        *MARKET.lock().expect("market") = Some((now, list));
                    }
                    Err(e) => tracing::warn!("ticker: UEX: {e:#}"),
                }
            }
        }
        let fresh = MARKET.lock().expect("market").as_ref().is_some_and(|(t, _)| now.duration_since(*t) < Duration::from_secs(1800));
        let retry = self.last_try.is_none_or(|t| now.duration_since(t) > Duration::from_secs(120));
        if wanted && !fresh && !self.fetching && retry {
            self.fetching = true;
            self.last_try = Some(now);
            let (tx, rx) = std::sync::mpsc::channel();
            self.rx = Some(rx);
            std::thread::spawn(move || {
                let r = (|| -> Result<Vec<Commodity>> {
                    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).user_agent("StarScreen (github.com/jade-on-mesh/StarScreen)").build();
                    let v: J = agent.get(UEX).call()?.into_json()?;
                    Ok(parse(v["data"].as_array().map(Vec::as_slice).unwrap_or(&[])))
                })();
                let _ = tx.send(r);
            });
        }
    }

    pub fn apply(&mut self, snap: &mut Snapshot, now: Instant) {
        let wanted = crate::panels::PANELS.lock().expect("panels").values().any(|p| p.kind == KIND);
        self.refresh(now, wanted);
        let c = CONFIG.lock().expect("ticker").clone();
        snap.put(id::TICKER_PANELS, Value::U8(c.panels.clamp(1, 4)));
        snap.put(id::TICKER_SPEED, Value::U8(c.speed.clamp(1, 5)));
        snap.put(id::TICKER_BRIGHT, Value::U8(c.brightness.clamp(5, 100)));
        snap.put(id::TICKER_STYLE, Value::U8(u8::from(c.style == "flip")));
        let m = MARKET.lock().expect("market");
        let day = today();
        let list: Vec<String> = match m.as_ref() {
            Some((_, l)) => c.codes.iter().filter_map(|code| l.iter().find(|x| &x.code == code)).map(|x| item(x, change(&self.hist, day, &x.code, x.sell))).collect(),
            None => Vec::new(),
        };
        for (i, f) in ITEMS.iter().enumerate() {
            snap.put(*f, list.get(i).map(|s| Value::Str(s.clone())).unwrap_or(Value::Absent));
        }
        snap.put(id::TICKER_AGE, Value::I32(m.as_ref().map(|(t, _)| (now.duration_since(*t).as_secs() / 60) as i32).unwrap_or(-1)));
    }
}

/// The panel kind a ticker says in its hello.
pub const KIND: u8 = 5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_and_changes() {
        let raw: Vec<J> = serde_json::from_str(r#"[{"code":"QUAN","name":"Quantainium","price_sell":150882,"price_buy":0,"is_sellable":1},{"code":"X","name":"Ore","price_sell":0,"is_sellable":1}]"#).unwrap();
        let l = parse(&raw);
        assert_eq!(l.len(), 1);
        let mut h = History::new();
        assert_eq!(item(&l[0], change(&h, 100, "QUAN", l[0].sell)), "QUAN|150882|");
        h.entry(98).or_default().insert("QUAN".into(), 140000.0);
        h.entry(100).or_default().insert("QUAN".into(), 150882.0);
        assert_eq!(item(&l[0], change(&h, 100, "QUAN", l[0].sell)), "QUAN|150882|7.8");
    }
}
