//! The bot's log files (logs/*.log): the live view, who it's been scanning,
//! the trade ads it posted, and incoming trade results.
//!
//! A line looks like "2026-11-27 4:48:34 PM Trading   alt -> 9860510024: ...";
//! lines without a time belong to the line above (tracebacks, tables).

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDateTime, TimeZone};
use shared::{InboundStats, LogLine, Scanned};

/// The most of a log file read from its end.
const TAIL_BYTES: u64 = 3 * 1024 * 1024;

/// Log files, newest first.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir.join("logs"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "log"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, p)| p).collect()
}

fn tail_text(path: &Path, bytes: u64) -> String {
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(bytes);
    let _ = file.seek(SeekFrom::Start(start));
    let mut raw = Vec::new();
    let _ = file.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    // Started mid-line: drop the partial first line
    if start > 0 {
        text.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or_default()
    } else {
        text
    }
}

/// "2026-11-27 4:48:34 PM Trading   text" -> (time, tag, text).
fn split_line(line: &str) -> Option<(i64, String, String)> {
    let mut parts = line.splitn(4, ' ');
    let (date, clock, half, rest) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if !matches!(half, "AM" | "PM") {
        return None;
    }
    let at = NaiveDateTime::parse_from_str(&format!("{date} {clock} {half}"), "%Y-%m-%d %I:%M:%S %p").ok()?;
    let at = Local.from_local_datetime(&at).earliest()?.timestamp();
    let rest = rest.trim_start();
    let (tag, text) = rest.split_once(' ').unwrap_or(("", rest));
    Some((at, tag.to_string(), text.trim_start().to_string()))
}

/// Every line since `from` (unix time) that `keep` wants, oldest first. Reads
/// whole files, so `keep` should be a quick text check.
pub fn since(dir: &Path, from: i64, keep: impl Fn(&str) -> bool) -> Vec<LogLine> {
    let start = std::time::UNIX_EPOCH + std::time::Duration::from_secs(from.max(0) as u64);
    let mut lines = Vec::new();
    for path in
        files(dir).into_iter().take_while(|p| std::fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|m| m >= start))
    {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut chunk: Vec<LogLine> = text
            .lines()
            .filter(|l| keep(l))
            .filter_map(split_line)
            .filter(|(at, _, _)| *at >= from)
            .map(|(at, tag, text)| LogLine { at: Some(at), tag, text })
            .collect();
        chunk.append(&mut lines);
        lines = chunk;
    }
    lines
}

/// Lines from the newest log(s), oldest first, at most `limit`.
pub fn read(dir: &Path, limit: usize) -> Vec<LogLine> {
    let mut lines: Vec<LogLine> = Vec::new();
    for path in files(dir).into_iter().take(3) {
        let mut chunk: Vec<LogLine> = Vec::new();
        for raw in tail_text(&path, TAIL_BYTES).lines() {
            match split_line(raw) {
                Some((at, tag, text)) => chunk.push(LogLine { at: Some(at), tag, text }),
                None => match chunk.last_mut() {
                    Some(last) => {
                        last.text.push('\n');
                        last.text.push_str(raw);
                    }
                    None => chunk.push(LogLine { at: None, tag: String::new(), text: raw.to_string() }),
                },
            }
        }
        chunk.extend(lines);
        lines = chunk;
        if lines.len() >= limit {
            break;
        }
    }
    let skip = lines.len().saturating_sub(limit);
    lines.split_off(skip)
}

fn number(text: &str) -> Option<u64> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    (digits.len() >= 3).then(|| digits.parse().ok()).flatten()
}

/// People the bot looked at recently, newest first.
pub fn scanned(dir: &Path, limit: usize) -> Vec<Scanned> {
    let mut found: HashMap<u64, Scanned> = HashMap::new();
    let mut order: Vec<u64> = Vec::new();
    for line in read(dir, 6000) {
        let text = line.text.lines().next().unwrap_or_default();
        // (who, which of our accounts, what happened)
        let hit: Option<(u64, Option<String>, String)> = match line.tag.as_str() {
            "Owners" => text
                .strip_prefix("Skipping ")
                .and_then(|r| r.split_once(": ").map(|(id, why)| (number(id), why.to_string())))
                .and_then(|(id, why)| Some((id?, None, why)))
                .or_else(|| {
                    let id = number(text)?;
                    let what = text.split_once(' ').map(|(_, w)| w.to_string())?;
                    Some((id, None, what))
                }),
            "Trading" => text.split_once(" -> ").and_then(|(account, rest)| {
                let (id, what) = rest.split_once(": ")?;
                Some((number(id)?, Some(account.to_string()), what.trim_end_matches('.').to_string()))
            }),
            "Partners" => {
                if let Some(rest) = text.strip_prefix("Skipping ") {
                    rest.split_once(": ").and_then(|(id, why)| Some((number(id)?, None, why.to_string())))
                } else {
                    text.split_once(": picked ").and_then(|(account, rest)| {
                        Some((number(rest)?, Some(account.to_string()), "picked to get a trade".into()))
                    })
                }
            }
            _ => None,
        };
        let Some((id, account, what)) = hit else { continue };
        let sent = what.contains("picked") || what.to_lowercase().contains("sent");
        let entry =
            found.entry(id).or_insert_with(|| Scanned { id, at: None, account: None, events: Vec::new(), sent: false });
        entry.at = line.at.or(entry.at);
        entry.account = account.or(entry.account.take());
        entry.sent |= sent;
        if entry.events.first() != Some(&what) {
            entry.events.insert(0, what);
            entry.events.truncate(5);
        }
        order.retain(|x| *x != id);
        order.push(id);
    }
    order.iter().rev().take(limit).filter_map(|id| found.remove(id)).collect()
}

pub struct Ad {
    pub at: Option<i64>,
    pub account: String,
    pub offer: Vec<String>,
    pub request: Vec<String>,
    pub tags: Vec<String>,
}

/// "Posted an ad for alt: [1, 2] for [3, 'upgrade']", newest first.
pub fn ads(dir: &Path, limit: usize) -> Vec<Ad> {
    let mut out = Vec::new();
    for line in read(dir, 20000).into_iter().rev() {
        let Some(rest) = line.text.split("Posted an ad for ").nth(1) else { continue };
        let Some((account, sides)) = rest.split_once(": ") else { continue };
        let Some((offer, request)) = sides.split_once(" for ") else { continue };
        let list = |side: &str| -> Vec<String> {
            side.trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .map(|s| s.trim().trim_matches(|c| c == '\'' || c == '"').to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
        let request = list(request);
        let (ids, tags): (Vec<String>, Vec<String>) =
            request.into_iter().partition(|s| s.chars().all(|c| c.is_ascii_digit()));
        out.push(Ad { at: line.at, account: account.to_string(), offer: list(offer), request: ids, tags });
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// Incoming trade results by day ("Inbound  alt: accepted 1, countered 4,
/// declined 0, kept 12"), keyed by the day's start (local time). Accepted
/// ones and their value come from inbound_accepts.json instead (stats.rs).
/// Incoming trades per day from the logs. `user`: only this account's.
pub fn inbound_by_day(dir: &Path, user: Option<&str>) -> HashMap<i64, InboundStats> {
    let mut days: HashMap<i64, InboundStats> = HashMap::new();
    let mut seen: HashSet<u64> = HashSet::new();
    let number = |s: &str| s.trim_matches(|c: char| !c.is_ascii_digit()).parse::<u64>().ok();
    for line in read(dir, 60000) {
        if line.tag != "Inbound" {
            continue;
        }
        let Some(at) = line.at else { continue };
        let entry = days.entry(day_start(at)).or_default();
        // "alt: accepted 1, countered 4, declined 2, kept 12"
        if let Some((who, rest)) = line.text.split_once(": accepted ") {
            if user.is_some_and(|u| u != who.trim()) {
                continue;
            }
            let numbers: Vec<u32> =
                rest.split(", ").filter_map(|part| part.split_whitespace().last()?.parse().ok()).collect();
            if numbers.len() >= 3 {
                entry.countered += numbers[1];
                entry.declined += numbers[2];
            }
            continue;
        }
        // "Not accepting 52854 from 1204 (alt): ...", "Accepted trade 52854
        // from 1204 (alt, overall +232)" and older lines without the trader
        // ("Not accepting 52854: ...", "Keeping 52854, it's an overall win")
        let rest = ["Not accepting ", "Accepted trade ", "Keeping "].iter().find_map(|p| line.text.strip_prefix(p));
        let Some(rest) = rest else { continue };
        let mut words = rest.split_whitespace();
        let Some(trade) = words.next().and_then(number) else { continue };
        let trader = match (words.next(), words.next()) {
            (Some("from"), Some(t)) => number(t),
            _ => None,
        };
        let account =
            trader.and_then(|_| rest.split_once('(')).and_then(|(_, a)| a.split([')', ',']).next()).map(str::trim);
        if user.is_some() && account != user {
            continue;
        }
        if seen.insert(trade) {
            entry.received += 1;
        }
    }
    days
}

pub fn day_start(at: i64) -> i64 {
    Local
        .timestamp_opt(at, 0)
        .single()
        .and_then(|t| t.date_naive().and_hms_opt(0, 0, 0))
        .and_then(|t| Local.from_local_datetime(&t).earliest())
        .map(|t| t.timestamp())
        .unwrap_or(at)
}
