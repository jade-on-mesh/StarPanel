//! Trade prices from UEX (uexcorp.space, community-reported), for the TRADE page: what the
//! terminal where you are buys and sells, and the best runs from there for your ship's hold.
//!
//! Off unless the bridge runs with --trade. Then it downloads UEX's whole market (every terminal and
//! every price, public endpoints, no account) at start and every half hour, and works out what's
//! traded where you are on this PC. Nothing from the game, not even which station you're at, is
//! sent to UEX: the Star Citizen Developer Terms keep telemetry on your own devices.

use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const UEX: &str = "https://api.uexcorp.uk/2.0";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TradeInfo {
    /// 0 off, 1 fetching, 2 ready, 3 no terminal here, 4 error.
    pub state: u8,
    pub terminal: String,
    /// "Name|buy|sell|stock|demand"
    pub rows: Vec<String>,
    /// "Commodity|destination|margin/SCU|profit full hold|distance Gm"
    pub routes: Vec<String>,
    pub age_min: Option<i32>,
}

impl TradeInfo {
    pub fn publish(&self, snap: &mut Snapshot, cargo_scu: Option<i32>) {
        snap.put(id::TRADE_STATE, Value::U8(self.state));
        snap.put(id::TRADE_WHERE, Value::Str(self.terminal.clone()));
        snap.put(id::CARGO_SCU, cargo_scu.map_or(Value::Absent, Value::I32));
        let rows = [id::TRADE0, id::TRADE1, id::TRADE2, id::TRADE3, id::TRADE4, id::TRADE5, id::TRADE6, id::TRADE7];
        for (i, f) in rows.iter().enumerate() {
            snap.put(*f, self.rows.get(i).cloned().map_or(Value::Absent, Value::Str));
        }
        let routes = [id::ROUTE0, id::ROUTE1, id::ROUTE2, id::ROUTE3, id::ROUTE4, id::ROUTE5];
        for (i, f) in routes.iter().enumerate() {
            snap.put(*f, self.routes.get(i).cloned().map_or(Value::Absent, Value::Str));
        }
        snap.put(id::TRADE_AGE_MIN, self.age_min.map_or(Value::Absent, Value::I32));
    }
}

/// What the worker needs to know.
#[derive(Clone, Debug, PartialEq)]
pub struct Where {
    pub place: String,
    pub body: String,
    pub system: String,
    /// Every level of the game's location below the system and its star, deepest first. A station
    /// in open space (People's Service Station Delta: Nyx system > Nyx > the station) has no
    /// planet level, so its name is only here, not in `place`.
    pub levels: Vec<String>,
    pub cargo_scu: Option<i32>,
}

impl Where {
    /// The name to show for where the player is.
    pub fn shown(&self) -> String {
        if !self.place.is_empty() {
            return self.place.clone();
        }
        self.levels.first().cloned().unwrap_or_else(|| self.body.clone())
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// How well a terminal matches where the player is: 0 none, higher better.
pub fn terminal_score(t: &serde_json::Value, place: &str) -> u32 {
    let p = norm(place);
    if p.len() < 3 {
        return 0;
    }
    let mut best = 0;
    for key in ["space_station_name", "city_name", "outpost_name", "displayname", "nickname", "name", "fullname"] {
        let Some(v) = t.get(key).and_then(|v| v.as_str()) else { continue };
        let n = norm(v);
        if n.is_empty() {
            continue;
        }
        let score = if n == p {
            100
        } else if n.contains(&p) || p.contains(&n) {
            60 + (p.len().min(n.len()) * 30 / p.len().max(n.len())) as u32
        } else {
            0
        };
        best = best.max(score);
    }
    best
}

fn num(v: &serde_json::Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0)
}
fn text<'a>(v: &'a serde_json::Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

/// Commodity rows from a commodities_prices answer: biggest trades first.
pub fn rows_from_prices(prices: &[serde_json::Value]) -> Vec<String> {
    let mut v: Vec<(f64, String)> = prices
        .iter()
        .map(|p| {
            let (buy, sell) = (num(p, "price_buy"), num(p, "price_sell"));
            let (stock, demand) = (num(p, "scu_buy"), num(p, "scu_sell"));
            let weight = buy.max(sell) * (stock.max(demand) + 1.0).ln();
            let name = crate::wire::truncate_utf8(text(p, "commodity_name"), 24).replace('|', "/");
            (weight, format!("{}|{:.0}|{:.0}|{:.0}|{:.0}", name, buy, sell, stock, demand))
        })
        .filter(|(w, _)| *w > 0.0)
        .collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().take(8).map(|x| x.1).collect()
}

/// Route rows from a commodities_routes answer, ranked by profit for a hold of `scu`.
pub fn rows_from_routes(routes: &[serde_json::Value], scu: Option<i32>) -> Vec<String> {
    let scu = f64::from(scu.unwrap_or(0).max(0));
    let mut v: Vec<(f64, String)> = routes
        .iter()
        .map(|r| {
            let margin = num(r, "price_margin");
            let avail = num(r, "scu_origin").min(num(r, "scu_destination").max(1.0));
            let hold = if scu > 0.0 { scu.min(avail.max(1.0)) } else { avail };
            let profit = margin * hold;
            let dest = {
                let t = text(r, "destination_terminal_name");
                if t.is_empty() { text(r, "destination_planet_name") } else { t }
            };
            let dist = num(r, "distance");
            let cut = |s: &str, n: usize| crate::wire::truncate_utf8(&s.replace('|', "/"), n).to_owned();
            let commodity = cut(text(r, "commodity_name"), 18);
            let nums = format!("{margin:.0}|{profit:.0}|{dist:.1}");
            // The destination gets what's left of the 63 bytes a string may take on the wire.
            let room = 63usize.saturating_sub(commodity.len() + nums.len() + 2);
            (profit, format!("{commodity}|{}|{nums}", fit_name(&dest.replace('|', "/"), room)))
        })
        .filter(|(p, _)| *p > 0.0)
        .collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().take(6).map(|x| x.1).collect()
}

/// A place's name in at most `n` bytes, still telling it apart from its neighbours: leading words
/// become initials first ("People's Service Station Theta" -> "PSS Theta"), the last word stays
/// whole, and only then is it cut.
pub fn fit_name(s: &str, n: usize) -> String {
    if s.len() <= n {
        return s.to_owned();
    }
    // The short names players already use.
    for (long, short) in [("People's Service Station", "PSS"), ("People’s Service Station", "PSS")] {
        if s.contains(long) {
            let t = s.replace(long, short);
            if t.len() <= n {
                return t;
            }
        }
    }
    let words: Vec<&str> = s.split_whitespace().collect();
    for k in 1..words.len() {
        let initials: String = words[..k].iter().filter_map(|w| w.chars().find(|c| c.is_alphanumeric())).collect();
        let t = format!("{initials} {}", words[k..].join(" "));
        if t.len() <= n {
            return t;
        }
    }
    crate::wire::truncate_utf8(s, n).to_owned()
}

fn get(url: &str) -> anyhow::Result<Vec<serde_json::Value>> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(60)).user_agent("StarScreen-bridge").build();
    let v: serde_json::Value = agent.get(url).call()?.into_json()?;
    Ok(v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default())
}

/// Everything UEX publishes, downloaded whole: every trade terminal and every price at every one.
/// Nothing about the player goes into these requests; the bridge picks out where you are itself.
#[derive(Default)]
pub struct Market {
    pub terminals: Vec<serde_json::Value>,
    pub prices: Vec<serde_json::Value>,
}

impl Market {
    pub fn fetch() -> anyhow::Result<Market> {
        Ok(Market { terminals: get(&format!("{UEX}/terminals?type=commodity"))?, prices: get(&format!("{UEX}/commodities_prices_all"))? })
    }

    /// The trade terminal where the player is, from the place names the game gives.
    fn terminal_for(&self, w: &Where) -> Option<&serde_json::Value> {
        let mut best: Vec<(u32, &serde_json::Value)> = self
            .terminals
            .iter()
            .filter(|t| text(t, "type").is_empty() || text(t, "type") == "commodity")
            .filter(|t| w.system.is_empty() || text(t, "star_system_name").is_empty() || norm(text(t, "star_system_name")) == norm(&w.system))
            .map(|t| {
                // The place counts fully; the deepest level counts fully only when it is (almost)
                // exactly the terminal's station or outpost (it may be a planet); the levels above
                // count half.
                let mut sc = terminal_score(t, &w.place).max(terminal_score(t, &w.body) / 2);
                for (i, l) in w.levels.iter().enumerate() {
                    let v = terminal_score(t, l);
                    sc = sc.max(if i == 0 && v >= 80 { v } else { v / 2 });
                }
                (sc, t)
            })
            .filter(|(s, _)| *s >= 60)
            .collect();
        best.sort_by(|a, b| b.0.cmp(&a.0));
        best.first().map(|(_, t)| *t)
    }

    /// What the terminal where you are trades, and the best runs from it, worked out here.
    pub fn info(&self, w: &Where) -> TradeInfo {
        let Some(term) = self.terminal_for(w) else {
            return TradeInfo { state: 3, terminal: w.shown(), ..Default::default() };
        };
        let tid = num(term, "id") as i64;
        let system = text(term, "star_system_name").to_owned();
        let here: Vec<serde_json::Value> = self.prices.iter().filter(|p| num(p, "id_terminal") as i64 == tid).cloned().collect();
        let names: std::collections::HashMap<i64, (&str, &str)> = self
            .terminals
            .iter()
            .map(|t| {
                let d = text(t, "displayname");
                (num(t, "id") as i64, (if d.is_empty() { text(t, "name") } else { d }, text(t, "star_system_name")))
            })
            .collect();
        // Runs: each commodity you can buy here, to the terminal in the same system that pays most.
        let mut routes = Vec::new();
        for buy in here.iter().filter(|p| num(p, "price_buy") > 0.0) {
            let cid = num(buy, "id_commodity") as i64;
            let best = self
                .prices
                .iter()
                .filter(|p| num(p, "id_commodity") as i64 == cid && num(p, "price_sell") > 0.0)
                .filter(|p| num(p, "id_terminal") as i64 != tid)
                .filter(|p| names.get(&(num(p, "id_terminal") as i64)).is_none_or(|(_, sys)| system.is_empty() || sys.is_empty() || *sys == system))
                .max_by(|a, b| num(a, "price_sell").total_cmp(&num(b, "price_sell")));
            if let Some(sell) = best {
                let margin = num(sell, "price_sell") - num(buy, "price_buy");
                if margin <= 0.0 {
                    continue;
                }
                let dest = names.get(&(num(sell, "id_terminal") as i64)).map_or(text(sell, "terminal_name"), |n| n.0);
                routes.push(serde_json::json!({
                    "commodity_name": text(buy, "commodity_name"), "destination_terminal_name": dest,
                    "price_margin": margin, "scu_origin": num(buy, "scu_buy"), "scu_destination": num(sell, "scu_sell").max(num(sell, "scu_sell_stock")),
                    "distance": 0.0,
                }));
            }
        }
        let newest = here.iter().map(|p| num(p, "date_modified")).fold(0.0, f64::max);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let name = {
            let d = text(term, "displayname");
            if d.is_empty() { text(term, "name") } else { d }
        };
        TradeInfo {
            state: 2,
            terminal: name.to_owned(),
            rows: rows_from_prices(&here),
            routes: rows_from_routes(&routes, w.cargo_scu),
            age_min: (newest > 0.0).then(|| ((now - newest) / 60.0).max(0.0) as i32),
        }
    }
}

/// The worker: downloads the whole market every half hour (and when asked) on a timer of its own;
/// where you are only ever decides what's picked out of it, on this PC.
pub struct Trade {
    market: Arc<Mutex<Option<Market>>>,
    refresh: mpsc::Sender<()>,
    pub info: Arc<Mutex<TradeInfo>>,
    last: Option<(Where, usize)>,
    fetching: Arc<Mutex<bool>>,
    failed: Arc<Mutex<bool>>,
    generation: Arc<Mutex<usize>>,
}

impl Trade {
    pub fn start() -> Trade {
        let (refresh, rx) = mpsc::channel::<()>();
        let market: Arc<Mutex<Option<Market>>> = Arc::new(Mutex::new(None));
        let fetching = Arc::new(Mutex::new(false));
        let failed = Arc::new(Mutex::new(false));
        let generation = Arc::new(Mutex::new(0usize));
        let (m, f, fl, g) = (Arc::clone(&market), Arc::clone(&fetching), Arc::clone(&failed), Arc::clone(&generation));
        std::thread::spawn(move || loop {
            *f.lock().expect("trade") = true;
            match Market::fetch() {
                Ok(mk) => {
                    tracing::info!(terminals = mk.terminals.len(), prices = mk.prices.len(), "trade prices downloaded from UEX");
                    *m.lock().expect("trade") = Some(mk);
                    *fl.lock().expect("trade") = false;
                    *g.lock().expect("trade") += 1;
                }
                Err(e) => {
                    tracing::warn!("trade prices: {e:#}");
                    *fl.lock().expect("trade") = true;
                }
            }
            *f.lock().expect("trade") = false;
            // Half an hour, or sooner when a panel asks.
            if let Err(mpsc::RecvTimeoutError::Disconnected) = rx.recv_timeout(Duration::from_secs(30 * 60)) {
                return;
            }
            while rx.try_recv().is_ok() {}
        });
        Trade { market, refresh, info: Arc::new(Mutex::new(TradeInfo { state: 1, ..Default::default() })), last: None, fetching, failed, generation }
    }

    /// Call with each live snapshot: picks the prices for where you are out of the market.
    pub fn feed(&mut self, snap: &Snapshot, cargo_scu: Option<i32>, force: bool) {
        if force {
            let _ = self.refresh.send(());
        }
        let s = |f| match snap.get(f) {
            Value::Str(v) => v.clone(),
            _ => String::new(),
        };
        let levels: Vec<String> = [id::LOC_L5, id::LOC_L4, id::LOC_L3, id::LOC_L2].iter().map(|f| s(*f)).filter(|l| !l.is_empty()).collect();
        let w = Where { place: s(id::LOC_PLACE), body: s(id::LOC_BODY), system: s(id::LOC_SYSTEM), levels, cargo_scu };
        let generation = *self.generation.lock().expect("trade");
        if self.last.as_ref().is_some_and(|(lw, g)| *lw == w && *g == generation) {
            return;
        }
        let mut info = match self.market.lock().expect("trade").as_ref() {
            Some(m) if !w.place.is_empty() || !w.body.is_empty() || !w.levels.is_empty() => m.info(&w),
            Some(_) => TradeInfo { state: 3, ..Default::default() },
            None => TradeInfo { state: if *self.failed.lock().expect("trade") { 4 } else { 1 }, ..Default::default() },
        };
        if *self.fetching.lock().expect("trade") && info.state != 2 {
            info.state = 1;
        }
        *self.info.lock().expect("trade") = info;
        if generation > 0 {
            self.last = Some((w, generation));
        }
    }
}

/// Made-up prices for the demo.
pub fn demo_info(place: &str) -> TradeInfo {
    TradeInfo {
        state: 2,
        terminal: format!("{} TDD (demo)", if place.is_empty() { "Area18" } else { place }),
        rows: vec![
            "Laranite|0|2905|0|840".into(),
            "Agricium|2410|0|1520|0".into(),
            "Titanium|0|86|0|6200".into(),
            "Medical Supplies|1680|1902|420|260".into(),
            "Hydrogen|102|0|9800|0".into(),
            "Quantanium|0|8800|0|120".into(),
        ],
        routes: vec![
            "Agricium|Port Tressler|402|38592|38.4".into(),
            "Medical Supplies|Everus Harbor|355|34080|21.9".into(),
            "Hydrogen|Baijini Point|41|3936|17.2".into(),
            "Fluorine|New Babbage|196|18816|44.0".into(),
        ],
        age_min: Some(37),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_places_keep_what_tells_them_apart() {
        assert_eq!(fit_name("Levski", 22), "Levski");
        assert_eq!(fit_name("People's Service Station Theta", 22), "PSS Theta");
        assert_eq!(fit_name("People's Service Station Theta", 30), "People's Service Station Theta");
        assert_eq!(fit_name("Seraphim Station", 14), "S Station");
    }
    use serde_json::json;

    #[test]
    fn terminals_match_the_place_by_name() {
        let t = json!({"space_station_name": "Port Tressler", "name": "Admin - Port Tressler"});
        assert_eq!(terminal_score(&t, "Port Tressler"), 100);
        assert_eq!(terminal_score(&t, "Lorville"), 0);
        let city = json!({"city_name": "Area 18", "name": "TDD - Area 18"});
        assert_eq!(terminal_score(&city, "Area18"), 100);
    }

    #[test]
    fn the_market_is_read_here_for_the_terminal_where_you_are() {
        let m = Market {
            terminals: vec![
                json!({"id": 1, "type": "commodity", "displayname": "Area18 TDD", "city_name": "Area18", "star_system_name": "Stanton"}),
                json!({"id": 2, "type": "commodity", "displayname": "Port Tressler", "space_station_name": "Port Tressler", "star_system_name": "Stanton"}),
                json!({"id": 3, "type": "commodity", "displayname": "Ruin Station", "space_station_name": "Ruin Station", "star_system_name": "Pyro"}),
            ],
            prices: vec![
                json!({"id_terminal": 1, "id_commodity": 7, "commodity_name": "Agricium", "price_buy": 2400.0, "scu_buy": 500.0}),
                json!({"id_terminal": 2, "id_commodity": 7, "commodity_name": "Agricium", "price_sell": 2800.0, "scu_sell": 900.0}),
                json!({"id_terminal": 3, "id_commodity": 7, "commodity_name": "Agricium", "price_sell": 9999.0, "scu_sell": 900.0}),
            ],
        };
        let w = Where { place: "Area18".into(), body: "ArcCorp".into(), system: "Stanton".into(), levels: vec!["Area18".into(), "ArcCorp".into()], cargo_scu: Some(100) };
        let i = m.info(&w);
        assert_eq!(i.state, 2);
        assert_eq!(i.terminal, "Area18 TDD");
        // The best run stays in the system: Port Tressler, not Pyro.
        assert_eq!(i.routes[0], "Agricium|Port Tressler|400|40000|0.0");
    }

    #[test]
    fn a_station_orbiting_the_star_is_found() {
        // Nyx system > Nyx > People's Service Station Delta: no planet level, so no "place".
        let m = Market {
            terminals: vec![
                json!({"id": 9, "type": "commodity", "displayname": "Admin - People's Service Station Delta", "space_station_name": "People's Service Station Delta", "star_system_name": "Nyx"}),
                json!({"id": 10, "type": "commodity", "displayname": "Levski", "city_name": "Levski", "star_system_name": "Nyx"}),
            ],
            prices: vec![json!({"id_terminal": 9, "id_commodity": 3, "commodity_name": "Hydrogen", "price_sell": 1.2, "scu_sell": 4000.0})],
        };
        let w = Where { place: "".into(), body: "People's Service Station Delta".into(), system: "Nyx".into(), levels: vec!["People's Service Station Delta".into()], cargo_scu: Some(46) };
        let i = m.info(&w);
        assert_eq!(i.state, 2, "found the station's terminal");
        assert!(i.terminal.contains("Delta"));
        // A planet surface with no place doesn't pick a terminal that merely mentions the planet.
        let m2 = Market { terminals: vec![json!({"id": 1, "type": "commodity", "displayname": "Hurston Dynamics Admin Office", "star_system_name": "Stanton"})], prices: vec![] };
        let w2 = Where { place: "".into(), body: "Hurston".into(), system: "Stanton".into(), levels: vec!["Hurston".into()], cargo_scu: None };
        let i2 = m2.info(&w2);
        assert_eq!(i2.state, 3);
        assert_eq!(i2.terminal, "Hurston", "shows where it looked");
    }

    #[test]
    fn routes_rank_by_profit_for_the_hold() {
        let r = vec![
            json!({"commodity_name": "Agricium", "destination_terminal_name": "Tressler", "price_margin": 400.0, "scu_origin": 1000.0, "scu_destination": 1000.0, "distance": 30.0}),
            json!({"commodity_name": "Hydrogen", "destination_terminal_name": "Baijini", "price_margin": 40.0, "scu_origin": 9000.0, "scu_destination": 9000.0, "distance": 10.0}),
        ];
        let rows = rows_from_routes(&r, Some(96));
        assert_eq!(rows[0], "Agricium|Tressler|400|38400|30.0");
        assert_eq!(rows.len(), 2);
    }
}
