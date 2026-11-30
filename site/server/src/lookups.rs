//! Pictures and numbers from Roblox and Rolimons: avatar headshots, item
//! thumbnails, an account's value and RAP. Cached, so the page can ask often.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use shared::{Person, PlayerChart, Profile};

/// Thumbnail URLs barely change; values move, but not by the minute.
const KEEP_THUMBS: Duration = Duration::from_secs(6 * 3600);
const KEEP_VALUES: Duration = Duration::from_secs(10 * 60);
/// A player's Rolimons history changes once a day.
const KEEP_CHARTS: Duration = Duration::from_secs(6 * 3600);
/// Rolimons player pages opened from the page, at most this many a minute
/// (separate from the bot's own lookups, which have their own limit).
const CHARTS_PER_MINUTE: usize = 10;
/// Days of history sent to the page.
const CHART_DAYS: usize = 90;

pub fn agent(timeout: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn get_json(url: &str) -> Result<Value, String> {
    let mut response = agent(15).get(url).call().map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("{url} answered {}", response.status()));
    }
    response.body_mut().read_json().map_err(|e| e.to_string())
}

struct Cache<T> {
    keep: Duration,
    entries: Mutex<HashMap<String, (Instant, T)>>,
}

impl<T: Clone> Cache<T> {
    fn new(keep: Duration) -> Self {
        Cache { keep, entries: Mutex::new(HashMap::new()) }
    }
    fn get(&self, key: &str) -> Option<T> {
        let entries = self.entries.lock().ok()?;
        let (at, value) = entries.get(key)?;
        (at.elapsed() < self.keep).then(|| value.clone())
    }
    fn put(&self, key: String, value: T) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(key, (Instant::now(), value));
        }
    }
}

pub struct Lookups {
    item_thumbs: Cache<Option<String>>,
    avatars: Cache<Option<String>>,
    values: Cache<(Option<i64>, Option<i64>)>,
    names: Cache<(String, String)>,
    charts: Cache<PlayerChart>,
    chart_calls: Mutex<VecDeque<Instant>>,
}

impl Default for Lookups {
    fn default() -> Self {
        Lookups {
            item_thumbs: Cache::new(KEEP_THUMBS),
            avatars: Cache::new(KEEP_THUMBS),
            values: Cache::new(KEEP_VALUES),
            names: Cache::new(KEEP_THUMBS),
            charts: Cache::new(KEEP_CHARTS),
            chart_calls: Mutex::new(VecDeque::new()),
        }
    }
}

impl Lookups {
    /// Item id -> thumbnail URL (blocking; one Roblox call for the missing ones).
    pub fn item_thumbs(&self, ids: &[String]) -> HashMap<String, Option<String>> {
        self.thumbs(&self.item_thumbs, ids, |list| {
            format!("https://thumbnails.roblox.com/v1/assets?assetIds={list}&size=150x150&format=Png&isCircular=false")
        })
    }

    /// Account profiles: headshot, Rolimons value and RAP (blocking).
    pub fn profiles(&self, ids: &[u64]) -> Vec<Profile> {
        let keys: Vec<String> = ids.iter().map(u64::to_string).collect();
        let avatars = self.thumbs(&self.avatars, &keys, |list| {
            format!(
                "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={list}&size=150x150&format=Png&isCircular=false"
            )
        });
        ids.iter()
            .map(|id| {
                let key = id.to_string();
                let (value, rap) = self.values.get(&key).unwrap_or_else(|| {
                    let found = rolimons_player(*id).unwrap_or((None, None));
                    self.values.put(key.clone(), found);
                    found
                });
                Profile { user_id: *id, avatar: avatars.get(&key).cloned().flatten(), value, rap }
            })
            .collect()
    }

    /// Names and headshots for people the bot looked at (blocking: one
    /// Roblox call for the names, one for the pictures).
    pub fn people(&self, ids: &[u64]) -> Vec<Person> {
        let keys: Vec<String> = ids.iter().map(u64::to_string).collect();
        let avatars = self.thumbs(&self.avatars, &keys, |list| {
            format!(
                "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={list}&size=150x150&format=Png&isCircular=false"
            )
        });
        let missing: Vec<u64> = ids.iter().copied().filter(|id| self.names.get(&id.to_string()).is_none()).collect();
        if !missing.is_empty() {
            let body = agent(15)
                .post("https://users.roblox.com/v1/users")
                .send_json(serde_json::json!({ "userIds": missing, "excludeBannedUsers": false }))
                .ok()
                .and_then(|mut r| r.body_mut().read_json::<Value>().ok());
            for user in body.iter().filter_map(|b| b.get("data")?.as_array()).flatten() {
                let (Some(id), Some(name)) =
                    (user.get("id").and_then(Value::as_u64), user.get("name").and_then(Value::as_str))
                else {
                    continue;
                };
                let display = user.get("displayName").and_then(Value::as_str).unwrap_or(name);
                self.names.put(id.to_string(), (name.to_string(), display.to_string()));
            }
        }
        ids.iter()
            .map(|id| {
                let key = id.to_string();
                let name = self.names.get(&key);
                Person {
                    id: *id,
                    name: name.as_ref().map(|n| n.0.clone()),
                    display: name.map(|n| n.1),
                    avatar: avatars.get(&key).cloned().flatten(),
                }
            })
            .collect()
    }

    /// People by username (blocking): one Roblox call, then their pictures.
    pub fn by_name(&self, names: &[String]) -> Vec<Person> {
        let body = agent(15)
            .post("https://users.roblox.com/v1/usernames/users")
            .send_json(serde_json::json!({ "usernames": names, "excludeBannedUsers": true }))
            .ok()
            .and_then(|mut r| r.body_mut().read_json::<Value>().ok());
        let ids: Vec<u64> = body
            .iter()
            .filter_map(|b| b.get("data")?.as_array())
            .flatten()
            .filter_map(|u| u.get("id")?.as_u64())
            .collect();
        self.people(&ids)
    }

    /// A player's Rolimons value / RAP / item count history (blocking). Only
    /// when someone opens that player on the page, cached, and rate limited.
    pub fn chart(&self, id: u64) -> Result<PlayerChart, String> {
        let key = id.to_string();
        if let Some(chart) = self.charts.get(&key) {
            return Ok(chart);
        }
        {
            let mut calls = self.chart_calls.lock().map_err(|_| "busy")?;
            while calls.front().is_some_and(|t| t.elapsed() > Duration::from_secs(60)) {
                calls.pop_front();
            }
            if calls.len() >= CHARTS_PER_MINUTE {
                return Err("Opened a lot of players this minute. Try again shortly.".into());
            }
            calls.push_back(Instant::now());
        }
        let mut response = agent(20)
            .get(&format!("https://www.rolimons.com/player/{id}"))
            .call()
            .map_err(|e| format!("Couldn't reach Rolimons: {e}"))?;
        if !response.status().is_success() {
            return Err(format!("Rolimons answered {}.", response.status()));
        }
        let html = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
        let chart = page_var(&html, "chart_data").ok_or("Rolimons has no history for this player.")?;
        let details = page_var(&html, "player_details_data");
        let series = |name: &str| -> Vec<i64> {
            let all: Vec<i64> = chart
                .get(name)
                .and_then(Value::as_array)
                .map(|v| v.iter().map(|x| x.as_i64().unwrap_or(0)).collect())
                .unwrap_or_default();
            all[all.len().saturating_sub(CHART_DAYS)..].to_vec()
        };
        let found = PlayerChart {
            id,
            times: series("nominal_scan_time"),
            value: series("value"),
            rap: series("rap"),
            items: series("num_limiteds"),
            last_online: details.as_ref().and_then(|d| d.get("last_roblox_activity_ts")?.as_i64()),
            trade_ads: details.as_ref().and_then(|d| d.get("trade_ad_count")?.as_i64()),
            presence: None,
        };
        self.charts.put(key, found.clone());
        Ok(found)
    }

    fn thumbs(
        &self,
        cache: &Cache<Option<String>>,
        ids: &[String],
        url: impl Fn(&str) -> String,
    ) -> HashMap<String, Option<String>> {
        let mut found: HashMap<String, Option<String>> = HashMap::new();
        let mut missing = Vec::new();
        for id in ids {
            match cache.get(id) {
                Some(hit) => {
                    found.insert(id.clone(), hit);
                }
                None => missing.push(id.clone()),
            }
        }
        // Roblox takes up to 100 ids a call
        for chunk in missing.chunks(100) {
            let Ok(body) = get_json(&url(&chunk.join(","))) else {
                continue; // no pictures this time; the page shows placeholders
            };
            for entry in body.get("data").and_then(Value::as_array).into_iter().flatten() {
                let id = match entry.get("targetId") {
                    Some(Value::Number(n)) => n.to_string(),
                    _ => continue,
                };
                let image = entry.get("imageUrl").and_then(Value::as_str).filter(|u| !u.is_empty()).map(str::to_string);
                // Pending thumbnails come back without a URL: don't keep those
                if image.is_some() {
                    cache.put(id.clone(), image.clone());
                }
                found.insert(id, image);
            }
        }
        found
    }
}

/// A JSON value assigned to `var name = ...` in a Rolimons page.
fn page_var(html: &str, name: &str) -> Option<Value> {
    let raw = html.split(&format!("var {name}")).nth(1)?.split_once('=')?.1.trim_start();
    serde_json::Deserializer::from_str(raw).into_iter::<Value>().next()?.ok()
}

/// (value, RAP) from Rolimons' player API.
fn rolimons_player(id: u64) -> Option<(Option<i64>, Option<i64>)> {
    let body = get_json(&format!("https://api.rolimons.com/players/v1/playerinfo/{id}")).ok()?;
    if body.get("success").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    Some((body.get("value").and_then(Value::as_i64), body.get("rap").and_then(Value::as_i64)))
}

/// Posts a test message to a Discord webhook (blocking).
pub fn test_webhook(url: &str) -> Result<(), String> {
    let url = url.trim();
    let ok_host = ["https://discord.com/api/webhooks/", "https://discordapp.com/api/webhooks/"]
        .iter()
        .any(|p| url.starts_with(p));
    if !ok_host {
        return Err("That isn't a Discord webhook link. It starts with https://discord.com/api/webhooks/".into());
    }
    let mut response = agent(15)
        .post(url)
        .send_json(serde_json::json!({
            "username": "TradebotRBX",
            "content": "Test from TradebotRBX settings: this channel will get the bot's messages.",
        }))
        .map_err(|e| format!("Couldn't reach Discord: {e}"))?;
    match response.status().as_u16() {
        200..=299 => Ok(()),
        401 | 404 => Err("Discord says this webhook doesn't exist. Copy it again from the channel's settings.".into()),
        code => {
            let text = response.body_mut().read_to_string().unwrap_or_default();
            Err(format!("Discord answered {code}. {}", text.chars().take(120).collect::<String>()))
        }
    }
}
