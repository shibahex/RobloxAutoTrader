//! Numbers for the Stats page: the bot's sent trades (trade_partners.json)
//! by day and by where it found the trader, the incoming trades it accepted
//! (inbound_accepts.json), and other incoming trade results from its logs.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{Local, TimeZone};
use serde_json::Value;
use shared::{DayStats, SourceStats, Stats, TradeStats};

use crate::files::read_json;
use crate::logs;

fn count(stats: &mut TradeStats, outcome: Option<&str>, profit: i64) {
    stats.sent += 1;
    match outcome {
        Some("accepted") => {
            stats.accepted += 1;
            stats.profit += profit;
        }
        Some("declined") => stats.declined += 1,
        Some("countered") => stats.countered += 1,
        Some("expired") => stats.expired += 1,
        _ => {}
    }
}

/// "owners:1:123" -> "Item owners"; the page shows these names.
fn source_name(source: &str) -> String {
    match source.split(':').next().unwrap_or(source) {
        "owners" => "Item owners",
        "ads" => "Trade ads",
        "counter" => "Counters",
        "handoff" => "From another account",
        "mass" => "Mass sender",
        "manual" => "Sent from the web page",
        "" | "unknown" => "Unknown",
        other => return other.to_string(),
    }
    .to_string()
}

/// `days`: the last this many days, 0 = since the bot's first trade.
/// `account`: only this account's trades (id, username).
pub fn build(bot_dir: &Path, days: i64, account: Option<(u64, String)>) -> Stats {
    let mut data = read_json(&bot_dir.join("trade_partners.json"));
    if let (Some((id, _)), Some(all)) = (&account, data.as_object_mut()) {
        all.retain(|k, _| *k == id.to_string());
    }
    let today = logs::day_start(Local::now().timestamp());
    let oldest = data
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
        .filter_map(|a| a.get("sent")?.as_object())
        .flat_map(|s| s.values())
        .filter_map(|t| t.get("at")?.as_f64())
        .fold(f64::MAX, f64::min);
    let span = if days > 0 {
        days
    } else if oldest < f64::MAX {
        ((today - logs::day_start(oldest as i64)) / 86400 + 1).clamp(1, 3650)
    } else {
        14
    };
    let first_day = today - (span - 1) * 86400;
    let week_start = today - 6 * 86400;

    let mut days: BTreeMap<i64, DayStats> = BTreeMap::new();
    for n in 0..span {
        let start = first_day + n * 86400;
        let label = Local
            .timestamp_opt(start + 3600 * 12, 0)
            .single()
            .map(|t| t.format("%b %-d").to_string())
            .unwrap_or_default();
        days.insert(start, DayStats { day: label, trades: TradeStats::default(), inbound: Default::default() });
    }
    let mut sources: BTreeMap<String, TradeStats> = BTreeMap::new();
    let (mut total, mut week, mut range) = (TradeStats::default(), TradeStats::default(), TradeStats::default());

    let accounts = data.as_object().into_iter().flat_map(|o| o.values());
    for trade in accounts.filter_map(|a| a.get("sent")?.as_object()).flat_map(|s| s.values()) {
        let at = trade.get("at").and_then(Value::as_f64).unwrap_or(0.0) as i64;
        let outcome = trade.get("outcome").and_then(Value::as_str);
        let source = trade.get("source").and_then(Value::as_str).unwrap_or("unknown");
        let profit = trade.get("view").and_then(|v| v.get("our_profit")).and_then(Value::as_f64).unwrap_or(0.0) as i64;
        count(&mut total, outcome, profit);
        if at >= week_start {
            count(&mut week, outcome, profit);
        }
        if at >= first_day {
            count(&mut range, outcome, profit);
            count(sources.entry(source_name(source)).or_default(), outcome, profit);
            if let Some(day) = days.get_mut(&logs::day_start(at)) {
                count(&mut day.trades, outcome, profit);
            }
        }
    }
    let user = account.as_ref().map(|(_, name)| name.as_str());
    for (start, inbound) in logs::inbound_by_day(bot_dir, user) {
        if let Some(day) = days.get_mut(&start) {
            day.inbound = inbound;
        }
    }
    let mut accepted = read_json(&bot_dir.join("inbound_accepts.json"));
    if let (Some((id, _)), Some(all)) = (&account, accepted.as_object_mut()) {
        all.retain(|k, _| *k == id.to_string());
    }
    let accepted = accepted.as_object().into_iter().flat_map(|o| o.values());
    for trade in accepted.filter_map(Value::as_object).flat_map(|a| a.values()) {
        let at = trade.get("at").and_then(Value::as_f64).unwrap_or(0.0) as i64;
        if let Some(day) = days.get_mut(&logs::day_start(at)) {
            day.inbound.accepted += 1;
            day.inbound.profit += trade.get("profit").and_then(Value::as_i64).unwrap_or(0);
        }
    }

    let mut sources: Vec<SourceStats> =
        sources.into_iter().map(|(source, trades)| SourceStats { source, trades }).collect();
    sources.sort_by(|a, b| b.trades.sent.cmp(&a.trades.sent));
    Stats { days: days.into_values().collect(), sources, total, week, range }
}
