//! Posting trade ads, per-account mass sending, and the config tester.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use shared::{AdAccount, MassOverride};

use crate::files::{read_json, write_json};
use crate::{files, logs, lookups};

fn accounts(bot_dir: &Path) -> Vec<Value> {
    read_json(&bot_dir.join("cookies.json"))
        .get("roblox_accounts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

// ------------------------------------------------------------- trade ads ---

/// Rolimons allows one ad per account every 15 minutes.
pub const AD_COOLDOWN: i64 = 15 * 60;

pub fn ad_accounts(bot_dir: &Path, posted_here: &HashMap<u64, i64>) -> Vec<AdAccount> {
    let today = logs::day_start(chrono::Local::now().timestamp());
    let ads = logs::ads(bot_dir, 5000);
    accounts(bot_dir)
        .iter()
        .filter_map(|a| {
            let id = files::id(a.get("user_id"))?;
            let name = a.get("username").and_then(Value::as_str).unwrap_or_default().to_string();
            let mine: Vec<i64> = ads.iter().filter(|ad| ad.account == name).filter_map(|ad| ad.at).collect();
            let last = mine.iter().copied().max().into_iter().chain(posted_here.get(&id).copied()).max();
            Some(AdAccount {
                user_id: id,
                rolimons: a.get("rolimons_cookie").and_then(Value::as_str).is_some_and(|c| !c.is_empty()),
                posted_today: mine.iter().filter(|t| **t >= today).count() as u32,
                last_posted: last,
                username: name,
            })
        })
        .collect()
}

/// Posts a trade ad for the account with its Rolimons cookie (blocking).
pub fn post_ad(bot_dir: &Path, post: &shared::AdPost) -> Result<(), String> {
    let account = accounts(bot_dir)
        .into_iter()
        .find(|a| files::id(a.get("user_id")) == Some(post.account))
        .ok_or("That account isn't in cookies.json.")?;
    let cookie = account
        .get("rolimons_cookie")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .ok_or("This account isn't logged into Rolimons yet. Turn on \"Log into Rolimons for me\" (Setup, Ads and alerts) and start the bot once.")?;
    let ids = |list: &[String]| -> Result<Vec<u64>, String> {
        list.iter().map(|i| i.parse::<u64>().map_err(|_| format!("{i} isn't an item ID"))).collect()
    };
    let (offer, request) = (ids(&post.offer)?, ids(&post.request)?);
    if offer.is_empty() {
        return Err("Put at least one of your items in the offer.".into());
    }
    if offer.len() > 4 || request.len() + post.tags.len() > 4 {
        return Err("4 items a side at most (tags count on the request side).".into());
    }
    if request.is_empty() && post.tags.is_empty() {
        return Err("Ask for an item or a tag.".into());
    }
    let mut response = lookups::agent(15)
        .post("https://api.rolimons.com/tradeads/v1/createad")
        .header("Cookie", &format!("_RoliVerification={cookie}"))
        .send_json(json!({
            "player_id": post.account,
            "offer_item_ids": offer,
            "request_item_ids": request,
            "request_tags": post.tags,
        }))
        .map_err(|e| format!("Couldn't reach Rolimons: {e}"))?;
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if body.get("success").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }
    Err(body
        .get("message")
        .and_then(Value::as_str)
        .map(|m| format!("Rolimons said: {m}"))
        .unwrap_or_else(|| format!("Rolimons answered {}.", response.status())))
}

// --------------------------------------------------------- mass, per account ---

const MASS_KEY: &str = "Mass_Sender";

fn text_of(gain: Option<&Value>) -> String {
    match gain.and_then(Value::as_f64) {
        Some(n) if n.fract() == 0.0 => format!("{}", n as i64),
        Some(n) => format!("{n}"),
        None => "None".into(),
    }
}

/// Accounts with their own [Mass Sender], by user id.
pub fn mass_overrides(bot_dir: &Path) -> HashMap<u64, MassOverride> {
    let data = read_json(&bot_dir.join("account_configs.jsonc"));
    data.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, settings)| {
            let m = settings.get(MASS_KEY)?;
            let list = |k: &str| -> Vec<String> {
                m.get(k)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())))
                    .collect()
            };
            let gains = m.get("Gains");
            Some((
                id.parse().ok()?,
                MassOverride {
                    enabled: m.get("Enabled").and_then(Value::as_bool).unwrap_or(false),
                    always_receive: list("Always_Receive"),
                    always_send: list("Always_Send"),
                    min_overall: text_of(gains.and_then(|g| g.get("Minimum_Overall_Gain"))),
                    max_overall: text_of(gains.and_then(|g| g.get("Maximum_Overall_Gain"))),
                    resend_after_days: m.get("Resend_After_Days").and_then(Value::as_f64).unwrap_or(7.0),
                    only_mass_send: m.get("Only_Mass_Send").and_then(Value::as_bool).unwrap_or(false),
                    send_to: m.get("Send_To").and_then(Value::as_str).unwrap_or("owners").to_string(),
                    min_target: text_of(m.get("Min_Target_Value")),
                    max_target: text_of(m.get("Max_Target_Value")),
                    config_file: m.get("Config_File").and_then(Value::as_str).unwrap_or_default().to_string(),
                    keep_for_mass: m.get("Keep_For_Mass").and_then(Value::as_bool).unwrap_or(false),
                },
            ))
        })
        .collect()
}

fn gain_value(text: &str) -> Result<Value, String> {
    let t = text.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return Ok(Value::Null);
    }
    t.replace(',', "").parse::<f64>().map(|n| json!(n)).map_err(|_| format!("{t} isn't a number"))
}

/// [Mass Sender] Send To as the bot keeps it: "owners", "queue" or
/// "value_range" (the config writes Owners, Queue, Value Range).
pub fn mass_send_to(text: &str) -> Result<&'static str, String> {
    match text.trim().to_lowercase().replace('_', " ").as_str() {
        "" | "owners" => Ok("owners"),
        "queue" => Ok("queue"),
        "value range" => Ok("value_range"),
        other => Err(format!("{other} isn't who to send to (Owners, Queue or Value Range)")),
    }
}

/// Saves (Some) or removes (None) an account's own [Mass Sender].
pub fn set_mass_override(bot_dir: &Path, account: u64, value: Option<&MassOverride>) -> Result<(), String> {
    let path = bot_dir.join("account_configs.jsonc");
    let mut data = match read_json(&path) {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    let key = account.to_string();
    let settings = data.entry(key.clone()).or_insert_with(|| json!({}));
    let Some(settings) = settings.as_object_mut() else {
        return Err("account_configs.jsonc has something odd for this account.".into());
    };
    match value {
        None => {
            settings.remove(MASS_KEY);
        }
        Some(m) => {
            let ids = |list: &[String]| -> Result<Vec<String>, String> {
                list.iter()
                    .map(|i| {
                        if i.chars().all(|c| c.is_ascii_digit()) {
                            Ok(i.clone())
                        } else {
                            Err(format!("{i} isn't an item ID"))
                        }
                    })
                    .collect()
            };
            let send_to = mass_send_to(&m.send_to)?;
            let (min_target, max_target) = (gain_value(&m.min_target)?, gain_value(&m.max_target)?);
            if m.enabled {
                match send_to {
                    "owners" if m.always_receive.is_empty() => {
                        return Err("Pick at least one item to get before turning it on.".into());
                    }
                    "queue" if m.always_send.is_empty() => {
                        return Err("Sending to the trader queue needs at least one item to give.".into());
                    }
                    "value_range" if min_target.is_null() && max_target.is_null() => {
                        return Err("Set the lowest or highest value of the items to target.".into());
                    }
                    _ => {}
                }
            }
            let config_file = match m.config_file.trim() {
                "" => Value::Null,
                file => {
                    let path = crate::mass::config_path(bot_dir, file)?;
                    if !path.exists() {
                        return Err(format!("{file} doesn't exist."));
                    }
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                    json!(format!("{}/{name}", crate::mass::MASS_DIR))
                }
            };
            settings.insert(
                MASS_KEY.into(),
                json!({
                    "Enabled": m.enabled,
                    "Always_Receive": ids(&m.always_receive)?,
                    "Always_Send": ids(&m.always_send)?,
                    "Resend_After_Days": m.resend_after_days.max(0.1),
                    "Only_Mass_Send": m.only_mass_send,
                    "Send_To": send_to,
                    "Min_Target_Value": min_target,
                    "Max_Target_Value": max_target,
                    "Config_File": config_file,
                    "Keep_For_Mass": m.keep_for_mass,
                    "Gains": {
                        "Minimum_Overall_Gain": gain_value(&m.min_overall)?,
                        "Maximum_Overall_Gain": gain_value(&m.max_overall)?,
                    },
                }),
            );
        }
    }
    if settings.is_empty() {
        data.remove(&key);
    }
    write_json(&path, &Value::Object(data))
}

// ----------------------------------------------------------------- tester ---

/// How long a test may run (it loads inventories, shared rate limit).
const TEST_TIMEOUT: Duration = Duration::from_secs(240);

/// Runs `bot --sample-trades ACCOUNT TRADERS...` and returns its results
/// (blocking): [{"trader", "give", "get", "robux"} | {"trader", "none"} | ...].
pub fn sample_trades(bot_dir: &Path, base: &[String], account: u64, traders: &[u64]) -> Result<Vec<Value>, String> {
    if traders.is_empty() || traders.len() > 6 {
        return Err("Pick 1 to 6 people to test with.".into());
    }
    let mut args = vec!["--sample-trades".to_string(), account.to_string()];
    args.extend(traders.iter().map(u64::to_string));
    let body = run_bot(bot_dir, base, &args, "SAMPLE_TRADES ")?;
    Ok(body.get("results").and_then(Value::as_array).cloned().unwrap_or_default())
}

/// Runs the bot with `args` (blocking, up to TEST_TIMEOUT) and reads the
/// JSON on its last line starting with `tag`. {"error"} becomes Err.
pub fn run_bot(bot_dir: &Path, base: &[String], args: &[String], tag: &str) -> Result<Value, String> {
    run_bot_with(bot_dir, base, args, tag, TEST_TIMEOUT, &[])
}

/// run_bot with its own time limit and extra environment variables.
pub fn run_bot_with(
    bot_dir: &Path,
    base: &[String],
    args: &[String],
    tag: &str,
    timeout: Duration,
    env: &[(&str, &str)],
) -> Result<Value, String> {
    let mut child = Command::new(&base[0])
        .args(&base[1..])
        .args(args)
        .envs(env.iter().copied())
        .current_dir(bot_dir)
        .env("PYTHONUNBUFFERED", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn't run the bot: {e}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() > timeout => {
                crate::procs::kill_all(&mut child);
                return Err("It took too long (Roblox may be rate limiting). Try again in a bit.".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(250)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().rev().find_map(|l| l.split_once(tag).map(|(_, j)| j.to_string())).ok_or_else(|| {
        let err = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = err.lines().rev().take(3).collect();
        format!("The bot didn't answer. {}", tail.into_iter().rev().collect::<Vec<_>>().join(" "))
    })?;
    let body: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
    if let Some(error) = body.get("error").and_then(Value::as_str) {
        return Err(error.to_string());
    }
    Ok(body)
}
