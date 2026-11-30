//! The Trade limits page: each account's sent trades (trade_partners.json)
//! and its pauses, from the log's "NAME is paused (why) until 7:12 PM".

use std::collections::HashMap;
use std::path::Path;

use chrono::{Datelike, Duration, Local, NaiveTime, TimeZone, Weekday};
use serde_json::Value;
use shared::{AccountLimits, LimitPause, LimitWindow, LimitsPage};

use crate::files::read_json;
use crate::logs;

const PAUSED: &str = " is paused (";
pub(crate) const DAY: i64 = 86400;

pub fn build(bot_dir: &Path, cookies: &Path, days: i64) -> LimitsPage {
    let to = Local::now().timestamp();
    let from = to - days * 86400;
    let accounts = crate::accounts::list(cookies).unwrap_or_default();
    let partners = read_json(&bot_dir.join("trade_partners.json"));

    let mut pauses: HashMap<String, Vec<LimitPause>> = HashMap::new();
    for line in logs::since(bot_dir, from, |l| l.contains(PAUSED)) {
        let Some((name, pause)) = line.at.and_then(|at| paused(&line.text, at)) else { continue };
        let list = pauses.entry(name).or_default();
        // The bot says it again each round: one pause per end time
        match list.last_mut() {
            Some(last) if last.end == pause.end => {}
            Some(last) if pause.start < last.end => last.end = pause.end,
            _ => list.push(pause),
        }
    }

    let accounts = accounts
        .into_iter()
        .map(|a| {
            let sent = partners.get(a.user_id.to_string()).and_then(|p| p.get("sent")).and_then(Value::as_object);
            let (mut sends, mut counters) = (Vec::new(), Vec::new());
            for trade in sent.into_iter().flat_map(|s| s.values()) {
                let Some(at) = trade.get("at").and_then(Value::as_f64).map(|at| at as i64) else { continue };
                match trade.get("source").and_then(Value::as_str) {
                    Some("counter") => counters.push(at),
                    _ => sends.push(at),
                }
            }
            sends.sort_unstable();
            counters.sort_unstable();
            // Windows need the whole history: one can start before the range
            let windows = windows(&sends).into_iter().filter(|w| w.start + DAY > from).collect();
            sends.retain(|at| *at >= from);
            counters.retain(|at| *at >= from);
            AccountLimits {
                windows,
                pauses: pauses.remove(&a.username).unwrap_or_default(),
                username: a.username,
                user_id: a.user_id,
                sends,
                counters,
            }
        })
        .collect();
    LimitsPage { from, to, accounts }
}

/// Roblox counts trades in 24 hour windows: one starts at the first trade
/// after the last ran out. `sends` must be sorted.
pub(crate) fn windows(sends: &[i64]) -> Vec<LimitWindow> {
    let mut list: Vec<LimitWindow> = Vec::new();
    for &at in sends {
        match list.last_mut() {
            Some(w) if at < w.start + DAY => w.trades += 1,
            _ => list.push(LimitWindow { start: at, trades: 1 }),
        }
    }
    list
}

/// "alt is paused (hit the trade limit) until Fri 7:12 PM" said at `at` ->
/// ("alt", the pause).
pub(crate) fn paused(text: &str, at: i64) -> Option<(String, LimitPause)> {
    let (name, rest) = text.split_once(PAUSED)?;
    let (reason, until) = rest.rsplit_once(") until ")?;
    Some((
        name.trim().to_string(),
        LimitPause { start: at, end: until_time(until.trim(), at)?, reason: reason.to_string() },
    ))
}

/// "7:12 PM" (the next one after `after`) or "Fri 7:12 PM" as unix time.
fn until_time(text: &str, after: i64) -> Option<i64> {
    let (weekday, clock) = match text.split_once(' ') {
        Some((day, clock)) if day.parse::<Weekday>().is_ok() => (day.parse::<Weekday>().ok(), clock),
        _ => (None, text),
    };
    let time = NaiveTime::parse_from_str(clock, "%I:%M %p").ok()?;
    let start = Local.timestamp_opt(after, 0).single()?;
    let mut date = start.date_naive();
    for _ in 0..8 {
        let candidate = Local.from_local_datetime(&date.and_time(time)).earliest()?;
        if weekday.is_none_or(|w| date.weekday() == w) && candidate.timestamp() >= after - 60 {
            return Some(candidate.timestamp());
        }
        date += Duration::days(1);
    }
    None
}
