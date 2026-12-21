//! CIG's server status, from the public status page (status.robertsspaceindustries.com, a cState
//! site): its index.json every five minutes. The panels show the Persistent Universe's state and
//! the first open incident.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::fields_gen::id;
use crate::snapshot::Snapshot;
use crate::wire::Value;

const URL: &str = "https://status.robertsspaceindustries.com/index.json";

#[derive(Default, Clone)]
pub struct Status {
    pub level: u8,
    pub text: String,
}

/// The status page's word -> 1 operational, 2 degraded, 3 partial outage, 4 major outage.
fn level_of(word: &str) -> u8 {
    let w = word.to_lowercase();
    if w.contains("major") || w == "down" {
        4
    } else if w.contains("partial") {
        3
    } else if w.contains("degraded") || w.contains("disrupted") || w.contains("maintenance") || w.contains("notice") {
        2
    } else if w.contains("operational") || w == "ok" {
        1
    } else {
        0
    }
}

pub fn parse(j: &serde_json::Value) -> Status {
    let systems = j["systems"].as_array().cloned().unwrap_or_default();
    let pu = systems.iter().find(|s| s["name"].as_str().is_some_and(|n| n.contains("Persistent")));
    let word = pu.and_then(|s| s["status"].as_str()).or_else(|| j["summaryStatus"].as_str()).unwrap_or("");
    let worst = systems.iter().filter_map(|s| s["status"].as_str()).map(level_of).max().unwrap_or(0);
    let issue = systems
        .iter()
        .flat_map(|s| s["unresolvedIssues"].as_array().cloned().unwrap_or_default())
        .find_map(|i| i["title"].as_str().map(str::to_owned));
    let level = level_of(word).max(if worst > 1 { 2 } else { 0 });
    let text = match (issue, level) {
        (Some(t), _) => t,
        (None, 1) => "All systems operational".to_owned(),
        (None, _) => word.replace('-', " "),
    };
    Status { level, text }
}

/// Fetches the status every five minutes on a thread.
pub fn start() -> Arc<Mutex<Status>> {
    let st = Arc::new(Mutex::new(Status::default()));
    let out = st.clone();
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(20)).build();
        loop {
            let got = agent
                .get(URL)
                .set("User-Agent", concat!("starscreen-bridge/", env!("CARGO_PKG_VERSION")))
                .call()
                .ok()
                .and_then(|r| r.into_json::<serde_json::Value>().ok());
            if let Some(j) = got {
                *out.lock().expect("cig status") = parse(&j);
            }
            std::thread::sleep(Duration::from_secs(300));
        }
    });
    st
}

pub fn publish(st: &Status, snap: &mut Snapshot) {
    snap.put(id::CIG_STATUS, Value::U8(st.level));
    snap.put(id::CIG_STATUS_TEXT, if st.text.is_empty() { Value::Absent } else { Value::Str(crate::wire::truncate_utf8(&st.text, 62).to_owned()) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_status_page() {
        let ok = serde_json::json!({"summaryStatus": "operational", "systems": [
            {"name": "Platform", "status": "operational", "unresolvedIssues": []},
            {"name": "Persistent Universe", "status": "operational", "unresolvedIssues": []}]});
        let s = parse(&ok);
        assert_eq!((s.level, s.text.as_str()), (1, "All systems operational"));
        let bad = serde_json::json!({"summaryStatus": "disrupted", "systems": [
            {"name": "Platform", "status": "operational", "unresolvedIssues": []},
            {"name": "Persistent Universe", "status": "partial-outage", "unresolvedIssues": [{"title": "PU login issues"}]}]});
        let s = parse(&bad);
        assert_eq!((s.level, s.text.as_str()), (3, "PU login issues"));
    }
}
