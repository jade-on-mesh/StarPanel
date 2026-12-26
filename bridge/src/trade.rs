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
    /// Trade copilot: runs ranked by profit per hour ("Buy → Sell|commodity|profit|min|per hour|SCU").
    pub copilot: Vec<String>,
    /// The best run and the best run back from its end: "run A + run B|per hour".
    pub chain: String,
    /// How the best run's cargo fits the hold, e.g. "46 of 46 SCU".
    pub fit: String,
    /// What each copilot run assumes (see trd_det0).
    pub details: Vec<String>,
}

/// One run: buy here, sell at another terminal.
#[derive(Clone, Debug)]
struct Run {
    commodity: String,
    dest_id: i64,
    dest: String,
    buy: f64,
    sell: f64,
    margin: f64,
    /// For sale here, and wanted there (0: not known).
    stock: f64,
    demand: f64,
    minutes: f64,
}

/// What a run's load is held to: your hold, the stock here, the demand there, your wallet, or
/// (no hold known) all that's on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Limit {
    Hold,
    Stock,
    Demand,
    Wallet,
    All,
}

impl Limit {
    fn code(self) -> char {
        match self {
            Limit::Hold => 'h',
            Limit::Stock => 's',
            Limit::Demand => 'd',
            Limit::Wallet => 'w',
            Limit::All => 'a',
        }
    }
}

impl Run {
    /// The load (SCU) and what limits it, for a hold of `scu` (0: not known) and `wallet` aUEC.
    fn load(&self, scu: f64, wallet: Option<f64>) -> (f64, Limit) {
        // The smallest of what's known; with none, all on offer (1 SCU at least, for a price).
        let mut best: Option<(f64, Limit)> = None;
        for (v, why) in [(scu, Limit::Hold), (self.stock, Limit::Stock), (self.demand, Limit::Demand)] {
            if v > 0.0 && best.is_none_or(|b| v < b.0) {
                best = Some((v, why));
            }
        }
        let (mut n, mut why) = best.unwrap_or((1.0, Limit::All));
        n = n.floor().max(1.0);
        // What you can afford (even nothing).
        if let Some(w) = wallet.filter(|_| self.buy > 0.0) {
            let can = (w / self.buy).floor().max(0.0);
            if can < n {
                (n, why) = (can, Limit::Wallet);
            }
        }
        (n, why)
    }
    fn hold(&self, scu: f64) -> f64 {
        self.load(scu, None).0
    }
    fn profit(&self, scu: f64) -> f64 {
        self.margin * self.hold(scu)
    }
    fn per_hour(&self, scu: f64) -> f64 {
        self.profit(scu) / (self.minutes / 60.0)
    }
    /// "SCU|limit|cost|buy|sell|margin|demand"
    fn detail(&self, scu: f64, wallet: Option<f64>) -> String {
        let (n, why) = self.load(scu, wallet);
        format!("{n:.0}|{}|{:.0}|{:.0}|{:.0}|{:.0}|{:.0}", why.code(), n * self.buy, self.buy, self.sell, self.margin, self.demand)
    }
}

/// A rough time for a run, from where the two terminals are: loading and unloading take about
/// 4 minutes each; the same moon or planet's orbit adds about 6, another body in the system about
/// 14 (a quantum jump), another system about 35.
fn run_minutes(a: &serde_json::Value, b: &serde_json::Value) -> f64 {
    let same = |k: &str| num(a, k) > 0.0 && num(a, k) == num(b, k);
    let travel = if same("id_moon") || (num(a, "id_moon") == 0.0 && num(b, "id_moon") == 0.0 && same("id_planet")) {
        6.0
    } else if same("id_star_system") || num(a, "id_star_system") == 0.0 {
        14.0
    } else {
        35.0
    };
    8.0 + travel
}

impl TradeInfo {
    pub fn publish(&self, snap: &mut Snapshot, cargo_scu: Option<i32>) {
        snap.put(id::TRADE_STATE, Value::U8(self.state));
        snap.put(id::TRADE_WHERE, Value::Str(self.terminal.clone()));
        snap.put(id::CARGO_SCU, cargo_scu.map_or(Value::Absent, Value::I32));
        let rows = [
            id::TRADE0, id::TRADE1, id::TRADE2, id::TRADE3, id::TRADE4, id::TRADE5, id::TRADE6, id::TRADE7,
            id::TRADE8, id::TRADE9, id::TRADE10, id::TRADE11, id::TRADE12, id::TRADE13,
        ];
        for (i, f) in rows.iter().enumerate() {
            snap.put(*f, self.rows.get(i).cloned().map_or(Value::Absent, Value::Str));
        }
        let routes = [id::ROUTE0, id::ROUTE1, id::ROUTE2, id::ROUTE3, id::ROUTE4, id::ROUTE5];
        for (i, f) in routes.iter().enumerate() {
            snap.put(*f, self.routes.get(i).cloned().map_or(Value::Absent, Value::Str));
        }
        snap.put(id::TRADE_AGE_MIN, self.age_min.map_or(Value::Absent, Value::I32));
        for (i, f) in [id::TRD_BEST, id::TRD_RUN1, id::TRD_RUN2, id::TRD_RUN3].into_iter().enumerate() {
            snap.put(f, self.copilot.get(i).cloned().map_or(Value::Absent, Value::Str));
        }
        snap.put(id::TRD_CHAIN, if self.chain.is_empty() { Value::Absent } else { Value::Str(self.chain.clone()) });
        snap.put(id::TRD_FIT, if self.fit.is_empty() { Value::Absent } else { Value::Str(self.fit.clone()) });
        for (i, f) in [id::TRD_DET0, id::TRD_DET1, id::TRD_DET2, id::TRD_DET3].into_iter().enumerate() {
            snap.put(f, self.details.get(i).cloned().map_or(Value::Absent, Value::Str));
        }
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
    /// Your aUEC, rounded to the thousand so small changes don't redo the sums.
    pub wallet_k: Option<i64>,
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

/// Commodity rows from a commodities_prices answer: biggest trades first, every commodity the
/// terminal buys or sells (out of stock too), up to 14.
pub fn rows_from_prices(prices: &[serde_json::Value]) -> Vec<String> {
    let mut v: Vec<(f64, String)> = prices
        .iter()
        .map(|p| {
            let (buy, sell) = (num(p, "price_buy"), num(p, "price_sell"));
            let (stock, demand) = (num(p, "scu_buy"), num(p, "scu_sell"));
            // Out of stock still counts: the terminal trades it (as the game's own list shows).
            let weight = buy.max(sell) * ((stock.max(demand) + 1.0).ln() + 1.0);
            let name = crate::wire::truncate_utf8(text(p, "commodity_name"), 24).replace('|', "/");
            (weight, format!("{}|{:.0}|{:.0}|{:.0}|{:.0}", name, buy, sell, stock, demand))
        })
        .filter(|(w, _)| *w > 0.0)
        .collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().take(14).map(|x| x.1).collect()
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

pub fn get(url: &str) -> anyhow::Result<Vec<serde_json::Value>> {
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
            ..self.copilot(tid, &system, w.cargo_scu, w.wallet_k.map(|k| k as f64 * 1000.0))
        }
    }

    fn terminal(&self, tid: i64) -> Option<&serde_json::Value> {
        self.terminals.iter().find(|t| num(t, "id") as i64 == tid)
    }

    fn name_of(&self, tid: i64) -> String {
        self.terminal(tid).map(|t| {
            let d = text(t, "displayname");
            (if d.is_empty() { text(t, "name") } else { d }).to_owned()
        }).unwrap_or_default()
    }

    /// Every run from a terminal: each commodity bought there, to the terminal in the system that
    /// pays most for it.
    fn runs_from(&self, tid: i64, system: &str) -> Vec<Run> {
        let Some(here_t) = self.terminal(tid) else { return Vec::new() };
        let mut out = Vec::new();
        for buy in self.prices.iter().filter(|p| num(p, "id_terminal") as i64 == tid && num(p, "price_buy") > 0.0) {
            let cid = num(buy, "id_commodity") as i64;
            let best = self
                .prices
                .iter()
                .filter(|p| num(p, "id_commodity") as i64 == cid && num(p, "price_sell") > 0.0 && num(p, "id_terminal") as i64 != tid)
                .filter(|p| self.terminal(num(p, "id_terminal") as i64).is_none_or(|t| system.is_empty() || text(t, "star_system_name").is_empty() || text(t, "star_system_name") == system))
                .max_by(|a, b| num(a, "price_sell").total_cmp(&num(b, "price_sell")));
            let Some(sell) = best else { continue };
            let margin = num(sell, "price_sell") - num(buy, "price_buy");
            if margin <= 0.0 {
                continue;
            }
            let dest_id = num(sell, "id_terminal") as i64;
            let minutes = self.terminal(dest_id).map_or(22.0, |d| run_minutes(here_t, d));
            out.push(Run {
                commodity: text(buy, "commodity_name").to_owned(),
                dest_id,
                dest: self.name_of(dest_id),
                buy: num(buy, "price_buy"),
                sell: num(sell, "price_sell"),
                margin,
                stock: num(buy, "scu_buy"),
                demand: num(sell, "scu_sell").max(num(sell, "scu_sell_stock")),
                minutes,
            });
        }
        out
    }

    /// The trade copilot: runs from here by profit per hour, a run back from the best one's end,
    /// and how the cargo fits.
    fn copilot(&self, tid: i64, system: &str, cargo: Option<i32>, wallet: Option<f64>) -> TradeInfo {
        let scu = f64::from(cargo.unwrap_or(0).max(0));
        let mut runs = self.runs_from(tid, system);
        runs.sort_by(|a, b| b.per_hour(scu).total_cmp(&a.per_hour(scu)));
        let here = self.name_of(tid);
        let line = |r: &Run, from: &str| {
            let head = format!("{} → {}", fit_name(from, 18), fit_name(&r.dest, 18));
            let tail = format!("|{}|{:.0}|{:.0}|{:.0}|{:.0}", fit_name(&r.commodity, 14).replace('|', "/"), r.profit(scu), r.minutes, r.per_hour(scu), r.hold(scu));
            crate::wire::truncate_utf8(&format!("{}{}", head.replace('|', "/"), tail), 63).to_owned()
        };
        let copilot: Vec<String> = runs.iter().take(4).map(|r| line(r, &here)).collect();
        let details: Vec<String> = runs.iter().take(4).map(|r| r.detail(scu, wallet)).collect();
        let (mut chain, mut fit) = (String::new(), String::new());
        if let Some(best) = runs.first() {
            if scu > 0.0 {
                fit = format!("{:.0} of {:.0} SCU", best.hold(scu), scu);
            }
            // The best run onward from where the first one ends.
            let mut back = self.runs_from(best.dest_id, system);
            back.sort_by(|a, b| {
                let home = |r: &Run| if r.dest_id == tid { 1.15 } else { 1.0 };
                (b.per_hour(scu) * home(b)).total_cmp(&(a.per_hour(scu) * home(a)))
            });
            if let Some(b2) = back.first() {
                let ph = (best.profit(scu) + b2.profit(scu)) / ((best.minutes + b2.minutes) / 60.0);
                let words = format!("{} to {}, then {} to {}", fit_name(&best.commodity, 12), fit_name(&best.dest, 14), fit_name(&b2.commodity, 12), fit_name(&b2.dest, 14)).replace('|', "/");
                chain = format!("{}|{:.0}", crate::wire::truncate_utf8(&words, 52), ph);
            }
        }
        TradeInfo { copilot, chain, fit, details, ..Default::default() }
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
        let wallet_k = match snap.get(id::UEC) {
            Value::I64(v) => Some(*v / 1000),
            _ => None,
        };
        let w = Where { place: s(id::LOC_PLACE), body: s(id::LOC_BODY), system: s(id::LOC_SYSTEM), levels, cargo_scu, wallet_k };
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
        details: vec!["46|h|110860|2410|2812|402|900".into(), "46|h|77280|1680|2035|355|260".into(), "46|h|4692|102|143|41|5000".into()],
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
        copilot: vec![
            "Area18 → Everus Harbor|Medical Supplies|16330|22|44536|46".into(),
            "Area18 → Port Tressler|Agricium|18492|28|39626|46".into(),
            "Area18 → Baijini Point|Hydrogen|1886|22|5144|46".into(),
        ],
        chain: "Medical Supplies to Everus Harbor, then Titanium to Area18|38900".into(),
        fit: "46 of 46 SCU".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runs_load_is_held_to_the_tightest_limit() {
        let r = Run { commodity: "Compboard".into(), dest_id: 2, dest: "Levski".into(), buy: 28114.0, sell: 34000.0, margin: 5886.0, stock: 2.0, demand: 900.0, minutes: 22.0 };
        // On foot, no hold known: all 2 SCU in stock, as on Jade's panel.
        assert_eq!(r.load(0.0, None), (2.0, Limit::Stock));
        assert_eq!(r.detail(0.0, None), "2|s|56228|28114|34000|5886|900");
        let big = Run { stock: 5000.0, ..r.clone() };
        assert_eq!(big.load(696.0, None), (696.0, Limit::Hold));
        assert_eq!(big.load(696.0, Some(1_000_000.0)), (35.0, Limit::Wallet));
        assert_eq!(big.load(0.0, None), (900.0, Limit::Demand));
        assert_eq!(big.load(696.0, Some(100.0)), (0.0, Limit::Wallet));
    }

    #[test]
    fn copilot_ranks_by_profit_per_hour_and_chains_back() {
        use serde_json::json;
        let t = |id: i64, name: &str, planet: i64, moon: i64| json!({"id": id, "name": name, "star_system_name": "Stanton", "id_star_system": 1, "id_planet": planet, "id_moon": moon});
        let p = |term: i64, com: i64, name: &str, buy: f64, sell: f64| json!({"id_terminal": term, "id_commodity": com, "commodity_name": name, "price_buy": buy, "price_sell": sell, "scu_buy": 500, "scu_sell": 500});
        let m = Market {
            terminals: vec![t(1, "Area18", 1, 0), t(2, "Near", 1, 0), t(3, "Far", 2, 0)],
            prices: vec![
                p(1, 10, "Close", 100.0, 0.0), p(2, 10, "Close", 0.0, 140.0),
                p(1, 11, "Distant", 100.0, 0.0), p(3, 11, "Distant", 0.0, 150.0),
                p(2, 12, "Back", 50.0, 0.0), p(1, 12, "Back", 0.0, 80.0),
            ],
        };
        let c = m.copilot(1, "Stanton", Some(46), None);
        // 40/SCU in 14 min beats 50/SCU in 22 min.
        assert!(c.copilot[0].starts_with("Area18 → Near|Close|1840|14|"), "{:?}", c.copilot);
        assert!(c.chain.contains("then Back to Area18|"), "{}", c.chain);
        assert_eq!(c.fit, "46 of 46 SCU");
    }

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
        let w = Where { place: "Area18".into(), body: "ArcCorp".into(), system: "Stanton".into(), levels: vec!["Area18".into(), "ArcCorp".into()], cargo_scu: Some(100), wallet_k: None };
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
        let w = Where { place: "".into(), body: "People's Service Station Delta".into(), system: "Nyx".into(), levels: vec!["People's Service Station Delta".into()], cargo_scu: Some(46), wallet_k: None };
        let i = m.info(&w);
        assert_eq!(i.state, 2, "found the station's terminal");
        assert!(i.terminal.contains("Delta"));
        // A planet surface with no place doesn't pick a terminal that merely mentions the planet.
        let m2 = Market { terminals: vec![json!({"id": 1, "type": "commodity", "displayname": "Hurston Dynamics Admin Office", "star_system_name": "Stanton"})], prices: vec![] };
        let w2 = Where { place: "".into(), body: "Hurston".into(), system: "Stanton".into(), levels: vec!["Hurston".into()], cargo_scu: None, wallet_k: None };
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
