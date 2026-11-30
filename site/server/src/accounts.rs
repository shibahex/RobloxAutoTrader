//! cookies.json, edited the way account_manager.py / handle_json.py do it.
//! The file is read as plain JSON so fields this code doesn't know about are
//! kept. Cookies and 2FA secrets never leave this module.

use std::path::Path;
use std::time::Duration;

use chrono::{Duration as Span, Local, NaiveDateTime};
use serde_json::{json, Map, Value};
use shared::{Account, Pause, TradeStats};

use crate::files;

/// Hours an account waits after hitting the trade limit when cookies.json
/// doesn't say (handle_json.PAUSE_HOURS).
const PAUSE_HOURS: f64 = 6.0;
const TRADE_LIMIT: &str = "hit the trade limit";

/// Roblox's own cookie starts with this; a cookie pasted without it gets it
/// put back (account_manager.COOKIE_WARNING).
const COOKIE_WARNING: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--Sharing-this-will-allow-someone-to-log-in-as-you-and-to-steal-your-ROBUX-and-items.|";

pub fn list(path: &Path) -> Result<Vec<Account>, String> {
    let data = read(path)?;
    let history = trade_history(&path.with_file_name("trade_partners.json"));
    let accepted = trade_history(&path.with_file_name("inbound_accepts.json"));
    Ok(entries(&data)
        .iter()
        .filter_map(|a| {
            let mut account = view(a)?;
            let id = account.user_id.to_string();
            (account.week, account.all_time) = stats(history.get(&id), accepted.get(&id));
            Some(account)
        })
        .collect())
}

/// trade_partners.json: {account id: {"sent": {trade id: {"at", "outcome"}}}}
/// and inbound_accepts.json: {account id: {trade id: {"at", "profit"}}}.
/// Missing or unreadable = no stats (the bot makes them on its first trade).
fn trade_history(path: &Path) -> Map<String, Value> {
    files::read_json(path).as_object().cloned().unwrap_or_default()
}

/// (last 7 days, all time).
fn stats(account: Option<&Value>, accepted: Option<&Value>) -> (TradeStats, TradeStats) {
    let week_start = chrono::Utc::now().timestamp() as f64 - 7.0 * 86400.0;
    let (mut week, mut all) = (TradeStats::default(), TradeStats::default());
    let sent = account.and_then(|a| a.get("sent")).and_then(Value::as_object);
    for trade in sent.into_iter().flat_map(|s| s.values()) {
        let at = trade.get("at").and_then(Value::as_f64).unwrap_or(0.0);
        let outcome = trade.get("outcome").and_then(Value::as_str);
        let profit = trade.get("view").and_then(|v| v.get("our_profit")).and_then(Value::as_f64).unwrap_or(0.0) as i64;
        let count = |s: &mut TradeStats| {
            s.sent += 1;
            match outcome {
                Some("accepted") => {
                    s.accepted += 1;
                    s.profit += profit;
                }
                Some("declined") => s.declined += 1,
                Some("countered") => s.countered += 1,
                Some("expired") => s.expired += 1,
                _ => {}
            }
        };
        count(&mut all);
        if at >= week_start {
            count(&mut week);
        }
    }
    for trade in accepted.and_then(Value::as_object).into_iter().flat_map(|a| a.values()) {
        let at = trade.get("at").and_then(Value::as_f64).unwrap_or(0.0);
        let profit = trade.get("profit").and_then(Value::as_i64).unwrap_or(0);
        let count = |s: &mut TradeStats| {
            s.incoming += 1;
            s.profit += profit;
        };
        count(&mut all);
        if at >= week_start {
            count(&mut week);
        }
    }
    (week, all)
}

pub fn toggle(path: &Path, user_id: u64) -> Result<Vec<Account>, String> {
    change(path, user_id, |account| {
        let on = account.get("use_account").and_then(Value::as_bool).unwrap_or(true);
        account.insert("use_account".into(), Value::Bool(!on));
    })
}

pub fn remove(path: &Path, user_id: u64) -> Result<Vec<Account>, String> {
    let mut data = read(path)?;
    let accounts = accounts_mut(&mut data)?;
    let before = accounts.len();
    accounts.retain(|a| id_of(a) != Some(user_id));
    if accounts.len() == before {
        return Err("That account isn't in cookies.json anymore.".into());
    }
    files::write_json(path, &data)?;
    list(path)
}

/// Checks the cookie with Roblox, then saves the account. Blocking (network).
pub fn add(path: &Path, raw_cookie: &str, raw_secret: &str) -> Result<Account, String> {
    let secret = two_factor_secret(raw_secret)?;
    let candidates = cookie_candidates(raw_cookie);
    if candidates.is_empty() {
        return Err("Paste the account's .ROBLOSECURITY cookie first.".into());
    }
    let mut found = None;
    for cookie in candidates {
        if let Some(user) = whoami(&cookie)? {
            found = Some((cookie, user));
            break;
        }
    }
    let Some((cookie, (user_id, username))) = found else {
        return Err("Roblox didn't accept that cookie. It may be expired: log in again and copy a fresh one.".into());
    };

    let mut data = read(path)?;
    let accounts = accounts_mut(&mut data)?;
    if accounts.iter().any(|a| id_of(a) == Some(user_id) || a.get("cookie").and_then(Value::as_str) == Some(&cookie)) {
        return Err(format!("{username} is already added."));
    }
    accounts.push(json!({
        "username": username,
        "user_id": user_id,
        "use_account": true,
        "last_completed": null,
        "cookie": cookie,
        "auth_secret": secret,
        "ratelimit_timestamp": null,
    }));
    files::write_json(path, &data)?;
    list(path)?.into_iter().find(|a| a.user_id == user_id).ok_or_else(|| "Saved, but couldn't read it back.".into())
}

// ------------------------------------------------------------------ file ---

fn read(path: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(json!({ "roblox_accounts": [] })),
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| format!("cookies.json isn't valid JSON ({e}). Fix or delete it."))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({ "roblox_accounts": [] })),
        Err(e) => Err(format!("Couldn't read cookies.json: {e}")),
    }
}

fn entries(data: &Value) -> Vec<Value> {
    data.get("roblox_accounts").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn accounts_mut(data: &mut Value) -> Result<&mut Vec<Value>, String> {
    let object = data.as_object_mut().ok_or("cookies.json should hold an object with roblox_accounts.")?;
    object
        .entry("roblox_accounts")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| "roblox_accounts in cookies.json should be a list.".into())
}

fn change(path: &Path, user_id: u64, edit: impl FnOnce(&mut Map<String, Value>)) -> Result<Vec<Account>, String> {
    let mut data = read(path)?;
    let account = accounts_mut(&mut data)?
        .iter_mut()
        .find(|a| id_of(a) == Some(user_id))
        .and_then(Value::as_object_mut)
        .ok_or("That account isn't in cookies.json anymore.")?;
    edit(account);
    files::write_json(path, &data)?;
    list(path)
}

fn id_of(account: &Value) -> Option<u64> {
    files::id(account.get("user_id"))
}

fn view(account: &Value) -> Option<Account> {
    let text = |key: &str| account.get(key).and_then(Value::as_str).unwrap_or_default();
    Some(Account {
        user_id: id_of(account)?,
        username: text("username").to_string(),
        enabled: account.get("use_account").and_then(Value::as_bool).unwrap_or(true),
        has_two_factor: !text("auth_secret").is_empty(),
        rolimons_login: !text("rolimons_cookie").is_empty(),
        paused: pause(account),
        week: TradeStats::default(),
        all_time: TradeStats::default(),
    })
}

/// handle_json.pause_until: ratelimit_timestamp + ratelimit_hours, if still ahead.
fn pause(account: &Value) -> Option<Pause> {
    let stamp = account.get("ratelimit_timestamp")?.as_str()?;
    let start = NaiveDateTime::parse_from_str(stamp, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    let hours = account.get("ratelimit_hours").and_then(Value::as_f64).filter(|h| *h > 0.0).unwrap_or(PAUSE_HOURS);
    let until = start + Span::seconds((hours * 3600.0) as i64);
    let now = Local::now().naive_local();
    if until <= now {
        return None;
    }
    let shown = if until.date() == now.date() {
        until.format("%-I:%M %p").to_string()
    } else {
        until.format("%a %-I:%M %p").to_string()
    };
    let reason =
        account.get("ratelimit_reason").and_then(Value::as_str).filter(|r| !r.is_empty()).unwrap_or(TRADE_LIMIT);
    Some(Pause { reason: reason.to_string(), until: shown })
}

// ----------------------------------------------------------- validation ---

/// pyotp accepts a base32 secret in any case, with spaces, without padding.
pub fn two_factor_secret(raw: &str) -> Result<String, String> {
    let secret: String =
        raw.chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '=').collect::<String>().to_uppercase();
    if secret.is_empty() {
        return Err("Enter the account's 2FA secret (the setup key from Roblox's authenticator setup).".into());
    }
    let valid_chars = secret.chars().all(|c| c.is_ascii_uppercase() || ('2'..='7').contains(&c));
    // Base32 can't end with 1, 3 or 6 leftover characters
    if !valid_chars || matches!(secret.len() % 8, 1 | 3 | 6) {
        return Err(
            "That 2FA secret doesn't look right: it's letters A-Z and numbers 2-7, like JBSWY3DPEHPK3PXP.".into()
        );
    }
    Ok(secret)
}

/// account_manager.cookie_candidates: with or without Roblox's warning text,
/// a pasted ".ROBLOSECURITY=" prefix, quotes or spaces.
pub fn cookie_candidates(raw: &str) -> Vec<String> {
    let mut cookie = raw.trim();
    if cookie.to_lowercase().starts_with(".roblosecurity=") {
        cookie = &cookie[".roblosecurity=".len()..];
    }
    let cookie = cookie.trim().trim_end_matches(';').trim().trim_matches(|c| c == '\'' || c == '"').trim();
    if cookie.is_empty() {
        return Vec::new();
    }
    if cookie.starts_with("_|WARNING:") {
        return vec![cookie.to_string()];
    }
    vec![format!("{COOKIE_WARNING}_{cookie}"), cookie.to_string()]
}

/// (user id, username) the cookie logs in as, None if Roblox refuses it.
fn whoami(cookie: &str) -> Result<Option<(u64, String)>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get("https://users.roblox.com/v1/users/authenticated")
        .header("Cookie", &format!(".ROBLOSECURITY={cookie}"))
        .call()
        .map_err(|e| format!("Couldn't reach Roblox to check the cookie: {e}"))?;
    match response.status().as_u16() {
        200 => {
            let body: Value =
                response.body_mut().read_json().map_err(|e| format!("Roblox sent something unexpected: {e}"))?;
            let id = body.get("id").and_then(Value::as_u64);
            let name = body.get("name").and_then(Value::as_str);
            match (id, name) {
                (Some(id), Some(name)) => Ok(Some((id, name.to_string()))),
                _ => Err("Roblox sent something unexpected.".into()),
            }
        }
        401 | 403 => Ok(None),
        429 => Err("Roblox is rate limiting this computer. Wait a minute and try again.".into()),
        code => Err(format!("Roblox answered {code}. Try again in a minute.")),
    }
}
