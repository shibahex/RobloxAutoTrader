//! An account's trades from Roblox (with its cookie, which stays here), and
//! each trade's breakdown the way the bot's webhook counts it: Overall,
//! Value, RAP and Algorithm, Robux counting toward all but Value.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use shared::{ItemInfo, Totals, TradeDetail, TradeItem, TradePage, TradeSide, TradeSummary, TradeUser};

use crate::{files, lookups};

/// Trade lists change; ask Roblox at most this often per list.
const KEEP_LIST: Duration = Duration::from_secs(45);
/// Inventories are many pages: keep them a while (the bot shares the limit).
const KEEP_INVENTORY: Duration = Duration::from_secs(5 * 60);

pub const KINDS: &[&str] = &["outbound", "inbound", "completed", "inactive"];

#[derive(Default)]
pub struct Trades {
    lists: Mutex<HashMap<String, (Instant, TradePage)>>,
    /// A trade's items never change, only its status
    details: Mutex<HashMap<u64, Value>>,
    inventories: Mutex<HashMap<u64, (Instant, Vec<(String, u32, u32)>)>>,
}

/// The account's cookie from cookies.json.
fn cookie(cookies: &Path, user_id: u64) -> Result<String, String> {
    let text = std::fs::read_to_string(cookies).map_err(|e| format!("Couldn't read cookies.json: {e}"))?;
    let data: Value = serde_json::from_str(&text).map_err(|e| format!("cookies.json isn't valid JSON: {e}"))?;
    data.get("roblox_accounts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|a| a.get("user_id").and_then(Value::as_u64) == Some(user_id))
        .and_then(|a| a.get("cookie")?.as_str().map(str::to_string))
        .ok_or_else(|| "That account isn't in cookies.json.".into())
}

fn roblox(url: &str, cookie: &str) -> Result<Value, String> {
    let mut response = lookups::agent(15)
        .get(url)
        .header("Cookie", &format!(".ROBLOSECURITY={cookie}"))
        .call()
        .map_err(|e| format!("Couldn't reach Roblox: {e}"))?;
    match response.status().as_u16() {
        200 => response.body_mut().read_json().map_err(|e| format!("Roblox sent something odd: {e}")),
        401 => Err("Roblox logged this account out: its cookie expired. Add it again.".into()),
        429 => Err("Roblox is limiting requests right now. Try again in a minute.".into()),
        code => Err(format!("Roblox answered {code}.")),
    }
}

/// "2026-11-27T21:22:07.12Z" -> unix time.
fn time(value: Option<&Value>) -> Option<i64> {
    let text = value?.as_str()?;
    chrono::DateTime::parse_from_rfc3339(text).ok().map(|t| t.timestamp())
}

fn user(value: Option<&Value>) -> TradeUser {
    let get = |k: &str| value.and_then(|u| u.get(k)).and_then(Value::as_str).unwrap_or_default().to_string();
    TradeUser {
        id: value.and_then(|u| u.get("id")).and_then(Value::as_u64).unwrap_or(0),
        name: get("name"),
        display: get("displayName"),
    }
}

impl Trades {
    pub fn list(&self, cookies: &Path, account: u64, kind: &str, cursor: &str) -> Result<TradePage, String> {
        if !KINDS.contains(&kind) {
            return Err("Unknown kind of trades.".into());
        }
        let key = format!("{account}/{kind}/{cursor}");
        if let Some((at, page)) = self.lists.lock().ok().and_then(|l| l.get(&key).cloned()) {
            if at.elapsed() < KEEP_LIST {
                return Ok(page);
            }
        }
        let cookie = cookie(cookies, account)?;
        let body = roblox(
            &format!("https://trades.roblox.com/v1/trades/{kind}?limit=25&sortOrder=Desc&cursor={cursor}"),
            &cookie,
        )?;
        let trades = body
            .get("data")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|t| {
                Some(TradeSummary {
                    id: files::id(t.get("id"))?,
                    partner: user(t.get("user")),
                    created: time(t.get("created")),
                    expires: time(t.get("expiration")),
                    status: t.get("status").and_then(Value::as_str).unwrap_or_default().to_string(),
                    counter: false,
                    sent_gain: None,
                })
            })
            .collect();
        let page = TradePage { trades, next: body.get("nextPageCursor").and_then(Value::as_str).map(str::to_string) };
        if let Ok(mut lists) = self.lists.lock() {
            lists.insert(key, (Instant::now(), page.clone()));
        }
        Ok(page)
    }

    /// One trade with both sides priced. `items`: Rolimons data by id,
    /// `algo`: the bot's Algorithm prices, `thumbs`: pictures by id.
    pub fn detail(
        &self,
        cookies: &Path,
        account: u64,
        trade_id: u64,
        price: impl Fn(&[String]) -> (HashMap<String, ItemInfo>, HashMap<String, i64>, HashMap<String, Option<String>>),
    ) -> Result<TradeDetail, String> {
        let cached = self.details.lock().ok().and_then(|d| d.get(&trade_id).cloned());
        let json = match cached {
            Some(json) => json,
            None => {
                let json =
                    roblox(&format!("https://trades.roblox.com/v2/trades/{trade_id}"), &cookie(cookies, account)?)?;
                if let Ok(mut details) = self.details.lock() {
                    details.insert(trade_id, json.clone());
                }
                json
            }
        };
        let (a, b) = (json.get("participantAOffer"), json.get("participantBOffer"));
        // Which side is ours: by user id, not by order
        let a_is_ours = a.and_then(|o| o.get("user")?.get("id")?.as_u64()) == Some(account);
        let (ours, theirs) = if a_is_ours { (a, b) } else { (b, a) };

        // Roblox's own name and RAP, for items Rolimons doesn't list
        let mut roblox_info: HashMap<String, (String, i64)> = HashMap::new();
        let mut ids = |offer: Option<&Value>| -> Vec<String> {
            offer
                .and_then(|o| o.get("items")?.as_array().cloned())
                .unwrap_or_default()
                .iter()
                .filter_map(|item| {
                    let target = item.get("itemTarget")?;
                    let kind = if target.get("itemType")?.as_str()? == "Asset" { "1" } else { "2" };
                    let id = files::id(target.get("targetId"))?;
                    roblox_info.insert(
                        id.to_string(),
                        (
                            item.get("itemName").and_then(Value::as_str).unwrap_or_default().to_string(),
                            item.get("recentAveragePrice").and_then(Value::as_i64).unwrap_or(0),
                        ),
                    );
                    Some(format!("{kind}:{id}"))
                })
                .collect()
        };
        let (our_ids, their_ids) = (ids(ours), ids(theirs));
        let plain_ids: Vec<String> = our_ids
            .iter()
            .chain(&their_ids)
            .map(|id| id.split(':').next_back().unwrap_or_default().to_string())
            .collect();
        let (rolimons, algo, thumbs) = price(&plain_ids);

        let side = |offer: Option<&Value>, ids: &[String]| {
            price_side(
                user(offer.and_then(|o| o.get("user"))),
                offer.and_then(|o| o.get("robux")?.as_i64()).unwrap_or(0),
                ids,
                &Prices { rolimons: &rolimons, algo: &algo, thumbs: &thumbs, roblox: &roblox_info },
            )
        };
        let (ours, theirs) = (side(ours, &our_ids), side(theirs, &their_ids));
        let gain = gain_of(&ours, &theirs);
        Ok(TradeDetail {
            id: trade_id,
            status: json.get("status").and_then(Value::as_str).unwrap_or_default().to_string(),
            ours,
            theirs,
            gain,
        })
    }
}

/// Whether someone is on Roblox right now, asked with the first account's
/// cookie (presence needs one). None when Roblox doesn't answer.
pub fn presence(cookies: &Path, user: u64) -> Option<String> {
    let text = std::fs::read_to_string(cookies).ok()?;
    let data: Value = serde_json::from_str(&text).ok()?;
    let cookie = data.get("roblox_accounts")?.as_array()?.first()?.get("cookie")?.as_str()?.to_string();
    let mut response = lookups::agent(10)
        .post("https://presence.roblox.com/v1/presence/users")
        .header("Cookie", &format!(".ROBLOSECURITY={cookie}"))
        .send_json(serde_json::json!({ "userIds": [user] }))
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body: Value = response.body_mut().read_json().ok()?;
    let kind = body.get("userPresences")?.as_array()?.first()?.get("userPresenceType")?.as_i64()?;
    Some(
        match kind {
            1 => "Online",
            2 => "In game",
            3 => "In Studio",
            _ => "Offline",
        }
        .into(),
    )
}

/// The profit the bot recorded for each trade it sent (no Roblox calls).
pub fn mark_sent_gains(bot_dir: &Path, account: u64, page: &mut TradePage) {
    let data = files::read_json(&bot_dir.join("trade_partners.json"));
    let Some(sent) = data.get(account.to_string()).and_then(|a| a.get("sent")) else { return };
    for trade in &mut page.trades {
        trade.sent_gain = sent
            .get(trade.id.to_string())
            .and_then(|t| t.get("view")?.get("our_profit")?.as_f64())
            .map(|g| g.round() as i64);
    }
}

/// Marks the trades the bot sent as counters: counter_history.json has a
/// counter to that person within a couple of minutes of the trade.
pub fn mark_counters(bot_dir: &Path, account: u64, kind: &str, page: &mut TradePage) {
    if kind == "inbound" {
        return;
    }
    let history = files::read_json(&bot_dir.join("counter_history.json"));
    let Some(mine) = history.get(account.to_string()) else { return };
    for trade in &mut page.trades {
        let (Some(created), Some(sent)) = (
            trade.created,
            mine.get(trade.partner.id.to_string()).and_then(|p| p.get("counters")).and_then(Value::as_array),
        ) else {
            continue;
        };
        trade.counter =
            sent.iter().any(|c| c.get(0).and_then(Value::as_f64).is_some_and(|at| (at - created as f64).abs() < 180.0));
    }
}

/// What items are worth: Rolimons by plain id, the bot's Algorithm prices by
/// "1:id", pictures, and Roblox's own (name, RAP) for unlisted items.
pub struct Prices<'a> {
    pub rolimons: &'a HashMap<String, ItemInfo>,
    pub algo: &'a HashMap<String, i64>,
    pub thumbs: &'a HashMap<String, Option<String>>,
    pub roblox: &'a HashMap<String, (String, i64)>,
}

/// One side of a trade, priced. `ids`: "1:123" item ids (repeats = copies).
pub fn price_side(user: TradeUser, robux: i64, ids: &[String], prices: &Prices) -> TradeSide {
    let mut totals = Totals::default();
    let items = ids
        .iter()
        .map(|full| {
            let plain = full.split(':').next_back().unwrap_or_default().to_string();
            let info = prices.rolimons.get(&plain);
            let (roblox_name, roblox_rap) = prices.roblox.get(&plain).cloned().unwrap_or_default();
            let item = TradeItem {
                name: info
                    .map(|i| i.name.clone())
                    .or_else(|| (!roblox_name.is_empty()).then(|| roblox_name.clone()))
                    .unwrap_or_else(|| format!("Item {plain}")),
                thumb: prices.thumbs.get(&plain).cloned().flatten(),
                value: info.map_or(roblox_rap, |i| i.value),
                rap: info.map_or(roblox_rap, |i| i.rap),
                rolimons_value: info.and_then(|i| i.rolimons_value),
                algo: prices.algo.get(full).copied(),
                projected: info.is_some_and(|i| i.projected),
                id: plain,
            };
            totals.overall += item.value;
            totals.value += item.rolimons_value.unwrap_or(0);
            totals.rap += item.rap;
            totals.algo += item.algo.unwrap_or(item.rap);
            item
        })
        .collect();
    TradeSide { user, robux, items, totals }
}

/// What we win: their side minus ours. Robux counts in all but Value.
pub fn gain_of(ours: &TradeSide, theirs: &TradeSide) -> Totals {
    let robux = theirs.robux - ours.robux;
    Totals {
        overall: theirs.totals.overall - ours.totals.overall + robux,
        value: theirs.totals.value - ours.totals.value,
        rap: theirs.totals.rap - ours.totals.rap + robux,
        algo: theirs.totals.algo - ours.totals.algo + robux,
    }
}

impl Trades {
    /// inventory(), kept for KEEP_INVENTORY.
    pub fn inventory(&self, cookies: &Path, account: u64) -> Result<Vec<(String, u32, u32)>, String> {
        self.inventory_of(cookies, account, account)
    }

    /// Anyone's tradeable items, read with `account`'s cookie.
    pub fn inventory_of(&self, cookies: &Path, account: u64, user: u64) -> Result<Vec<(String, u32, u32)>, String> {
        if let Some((at, items)) = self.inventories.lock().ok().and_then(|i| i.get(&user).cloned()) {
            if at.elapsed() < KEEP_INVENTORY {
                return Ok(items);
            }
        }
        let items = inventory(cookies, account, user)?;
        if let Ok(mut all) = self.inventories.lock() {
            all.insert(user, (Instant::now(), items.clone()));
        }
        Ok(items)
    }
}

/// `user`'s tradeable items, asked with `account`'s cookie: plain item id ->
/// (copies, copies on hold). Reads every inventory page (blocking).
fn inventory(cookies: &Path, account: u64, user: u64) -> Result<Vec<(String, u32, u32)>, String> {
    let cookie = cookie(cookies, account)?;
    let mut counts: Vec<(String, u32, u32)> = Vec::new();
    let mut cursor = String::new();
    for _ in 0..20 {
        let page = roblox(
            &format!(
                "https://trades.roblox.com/v2/users/{user}/tradableItems?sortBy=CreationTime&sortOrder=2&limit=50&cursor={cursor}"
            ),
            &cookie,
        )?;
        for item in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = item.get("itemTarget").and_then(|t| files::id(t.get("targetId"))) else {
                continue;
            };
            let instances = item.get("instances").and_then(Value::as_array).cloned().unwrap_or_default();
            let held =
                instances.iter().filter(|i| i.get("isOnHold").and_then(Value::as_bool) == Some(true)).count() as u32;
            let copies = (instances.len() as u32).max(1);
            match counts.iter_mut().find(|(i, _, _)| *i == id.to_string()) {
                Some(entry) => {
                    entry.1 += copies;
                    entry.2 += held;
                }
                None => counts.push((id.to_string(), copies, held)),
            }
        }
        match page.get("nextPageCursor").and_then(Value::as_str) {
            Some(next) if !next.is_empty() => cursor = next.to_string(),
            _ => break,
        }
    }
    Ok(counts)
}

/// projected_checker.json: {"1:123": {"value": algorithm price, ...}}.
pub fn algo_prices(bot_dir: &Path, ids: &[String]) -> HashMap<String, i64> {
    let data = files::read_json(&bot_dir.join("projected_checker.json"));
    ids.iter()
        .flat_map(|id| [format!("1:{id}"), format!("2:{id}")])
        .filter_map(|key| {
            let price = data.get(&key)?.get("value")?.as_f64()?;
            Some((key, price.round() as i64))
        })
        .collect()
}

/// Plain item ids the bot's own price scan flags projected
/// (projected_checker.json: {"1:123": {"is_projected": true, ...}}).
pub fn scanned_projected(bot_dir: &Path) -> std::collections::HashSet<String> {
    let data = files::read_json(&bot_dir.join("projected_checker.json"));
    data.as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| v.get("is_projected").and_then(Value::as_bool) == Some(true))
        .map(|(key, _)| key.split_once(':').map_or(key.as_str(), |(_, id)| id).to_string())
        .collect()
}
