//! tradebot-site: a local web page for the bot's settings and accounts.
//!
//! Serves the page (Rust compiled to WebAssembly, built into this binary)
//! and a small JSON API that reads and writes the bot's files. Only listens
//! on 127.0.0.1, and only answers requests addressed to it by that name.

mod accounts;
mod bot;
mod config;
mod files;
mod items;
mod limits;
mod logs;
mod lookups;
mod manage;
mod mass;
mod meta;
mod presets;
mod procs;
mod stats;
mod trades;

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rust_embed::RustEmbed;
use serde::Deserialize;
use shared::{ApiError, NewAccount, SaveRequest, Status, UsePreset, WebhookTest, CHANGE_HEADER};

/// The page, built by `trunk build --release` in ../web (see build.rs).
#[derive(RustEmbed)]
#[folder = "../web/dist"]
struct Page;

struct App {
    bot_dir: PathBuf,
    /// Host headers we answer to (stops DNS rebinding tricks).
    hosts: Vec<String>,
    /// One lock for every file write, so two clicks can't interleave.
    write_lock: Mutex<()>,
    /// config.cfg is backed up once per run, before the first save.
    backed_up: AtomicBool,
    items: items::Items,
    lookups: lookups::Lookups,
    bot: bot::Bot,
    trades: trades::Trades,
    /// Ads posted from the page, by account: when (for the cooldown).
    posted: Mutex<std::collections::HashMap<u64, i64>>,
}

impl App {
    fn config_path(&self) -> PathBuf {
        self.bot_dir.join("config.cfg")
    }
    /// An account's own whole config (used instead of config.cfg if there).
    fn account_config_path(&self, account: u64) -> PathBuf {
        self.bot_dir.join("configs").join("accounts").join(format!("{account}.cfg"))
    }
    /// The config the page edits: an account's own, or config.cfg.
    fn config_for(&self, account: Option<u64>) -> PathBuf {
        account.map_or_else(|| self.config_path(), |a| self.account_config_path(a))
    }
    fn cookies_path(&self) -> PathBuf {
        self.bot_dir.join("cookies.json")
    }
}

type Shared = Arc<App>;

// ------------------------------------------------------------------ errors ---

struct Fail(StatusCode, ApiError);

impl Fail {
    fn bad(message: impl Into<String>) -> Self {
        Fail(StatusCode::BAD_REQUEST, ApiError { message: message.into(), section: None, key: None })
    }
}

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}

impl From<String> for Fail {
    fn from(message: String) -> Self {
        Fail::bad(message)
    }
}

type Answer<T> = Result<Json<T>, Fail>;

// ------------------------------------------------------------------ config ---

fn read_config(app: &App) -> Result<(String, shared::ConfigDoc), Fail> {
    read_config_at(app, &app.config_path())
}

fn read_config_at(app: &App, path: &std::path::Path) -> Result<(String, shared::ConfigDoc), Fail> {
    let path = path.to_path_buf();
    let text = std::fs::read_to_string(&path).map_err(|e| {
        Fail::bad(format!("Couldn't read {}: {e}. Start the bot once to make it, or pick a preset.", path.display()))
    })?;
    let defaults = std::fs::read_to_string(app.bot_dir.join("config.default.cfg")).ok();
    let doc = config::parse("config.cfg", &text, defaults.as_deref());
    Ok((text, doc))
}

#[derive(Deserialize)]
struct ForAccount {
    /// An account's own config instead of config.cfg
    account: Option<u64>,
}

async fn get_config(State(app): State<Shared>, Query(q): Query<ForAccount>) -> Answer<shared::ConfigDoc> {
    Ok(Json(read_config_at(&app, &app.config_for(q.account))?.1))
}

async fn save_config(
    State(app): State<Shared>,
    Query(q): Query<ForAccount>,
    Json(req): Json<SaveRequest>,
) -> Answer<shared::ConfigDoc> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    let path = app.config_for(q.account);
    // Re-read: the file may have changed since the page loaded it
    let (text, doc) = read_config_at(&app, &path)?;
    let new_text = config::apply(&text, &doc, &req.changes).map_err(|e| Fail(StatusCode::BAD_REQUEST, e))?;
    match q.account {
        // Each account's file keeps its own backup, made before every save
        Some(account) => std::fs::write(path.with_file_name(format!("{account}.backup.cfg")), &text)
            .map_err(|e| Fail::bad(format!("Couldn't back up the account's config first: {e}")))?,
        None if !app.backed_up.swap(true, Ordering::SeqCst) => {
            std::fs::write(app.bot_dir.join("config.backup.cfg"), &text)
                .map_err(|e| Fail::bad(format!("Couldn't back up config.cfg first: {e}")))?
        }
        None => {}
    }
    files::write_atomic(&path, new_text.as_bytes())
        .map_err(|e| Fail::bad(format!("Couldn't save {}: {e}", path.display())))?;
    Ok(Json(read_config_at(&app, &path)?.1))
}

/// Each account's profit settings: its own config or config.cfg, with its
/// own changed settings on top. Files only, no bot run.
async fn account_gains(State(app): State<Shared>) -> Answer<Vec<shared::AccountGains>> {
    let list = accounts::list(&app.cookies_path()).map_err(Fail::bad)?;
    let changes: serde_json::Value = files::read_json(&app.bot_dir.join("account_configs.jsonc"));
    // (shown name, config.cfg key, account_configs.jsonc key) for min and max
    const GAINS: &[(&str, &str, &str, &str, &str)] = &[
        ("Overall", "Min Overall Profit", "Minimum_Overall_Gain", "Max Overall Profit", "Maximum_Overall_Gain"),
        ("Value", "Min Value Profit", "Minimum_Value_Gain", "Max Value Profit", "Maximum_Value_Gain"),
        ("RAP", "Min RAP Profit", "Minimum_RAP_Gain", "Max RAP Profit", "Maximum_RAP_Gain"),
        ("Algorithm", "Min Algorithm Profit", "Minimum_Algo_Gain", "Max Algorithm Profit", "Maximum_Algo_Gain"),
    ];
    let mut out = Vec::new();
    for a in list {
        let own_path = app.account_config_path(a.user_id);
        let own_config = own_path.exists();
        let path = if own_config { own_path } else { app.config_path() };
        let doc = read_config_at(&app, &path).ok().map(|(_, d)| d);
        let mine = changes.get(a.user_id.to_string()).and_then(serde_json::Value::as_object);
        let text = |v: &serde_json::Value| match v {
            serde_json::Value::Null => "None".to_string(),
            other => other.to_string().trim_matches('"').to_string(),
        };
        let pick = |cfg: &str, key: &str| -> String {
            mine.and_then(|m| m.get(key)).map(text).unwrap_or_else(|| {
                doc.as_ref().and_then(|d| presets::value(d, "Profit", cfg)).unwrap_or("None").to_string()
            })
        };
        out.push(shared::AccountGains {
            user_id: a.user_id,
            own_config,
            changed: mine.map_or(0, |m| m.len() as u32),
            gains: GAINS
                .iter()
                .map(|(name, min_c, min_k, max_c, max_k)| (name.to_string(), pick(min_c, min_k), pick(max_c, max_k)))
                .collect(),
        });
    }
    Ok(Json(out))
}

/// Accounts with their own whole config.
async fn own_configs(State(app): State<Shared>) -> Json<Vec<u64>> {
    let dir = app.bot_dir.join("configs").join("accounts");
    let mut found: Vec<u64> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".cfg")?.parse().ok())
        .collect();
    found.sort();
    Json(found)
}

/// Gives an account its own config: a copy of config.cfg to change.
async fn make_own_config(State(app): State<Shared>, UrlPath(account): UrlPath<u64>) -> Answer<shared::ConfigDoc> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    let path = app.account_config_path(account);
    if !path.exists() {
        let text = std::fs::read_to_string(app.config_path())
            .map_err(|e| Fail::bad(format!("Couldn't read config.cfg: {e}")))?;
        std::fs::create_dir_all(path.parent().expect("has a folder")).map_err(|e| Fail::bad(e.to_string()))?;
        files::write_atomic(&path, text.as_bytes()).map_err(|e| Fail::bad(format!("Couldn't make it: {e}")))?;
    }
    Ok(Json(read_config_at(&app, &path)?.1))
}

/// Back to config.cfg; the account's file is kept as ID.removed.cfg.
async fn drop_own_config(State(app): State<Shared>, UrlPath(account): UrlPath<u64>) -> Answer<Vec<u64>> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    let path = app.account_config_path(account);
    if path.exists() {
        std::fs::rename(&path, path.with_file_name(format!("{account}.removed.cfg")))
            .map_err(|e| Fail::bad(format!("Couldn't remove it: {e}")))?;
    }
    drop(_lock);
    Ok(own_configs(State(app)).await)
}

/// Copies or merges one config into others; says how many changed.
async fn copy_config(State(app): State<Shared>, Json(req): Json<shared::CopyConfig>) -> Answer<usize> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    let changed = presets::copy(&app.bot_dir, &req.from, &req.to, &req.sections)?;
    if req.to.contains(&shared::ConfigRef::Every) {
        // config.backup.cfg holds the old one now; a later save mustn't overwrite it
        app.backed_up.store(true, Ordering::SeqCst);
    }
    Ok(Json(changed))
}

async fn get_presets(State(app): State<Shared>) -> Answer<Vec<shared::Preset>> {
    Ok(Json(presets::list(&app.bot_dir.join("configs"))))
}

async fn my_configs(State(app): State<Shared>) -> Json<Vec<shared::SavedConfig>> {
    Json(presets::saved(&app.bot_dir))
}

async fn save_my_config(
    State(app): State<Shared>,
    Json(req): Json<shared::ConfigName>,
) -> Answer<Vec<shared::SavedConfig>> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    presets::save_as(&app.bot_dir, &req.name)?;
    Ok(Json(presets::saved(&app.bot_dir)))
}

async fn use_my_config(State(app): State<Shared>, Json(req): Json<shared::ConfigName>) -> Answer<shared::ConfigDoc> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    presets::use_saved(&app.bot_dir, &req.name)?;
    app.backed_up.store(true, Ordering::SeqCst);
    Ok(Json(read_config(&app)?.1))
}

async fn delete_my_config(
    State(app): State<Shared>,
    UrlPath(name): UrlPath<String>,
) -> Answer<Vec<shared::SavedConfig>> {
    presets::delete_saved(&app.bot_dir, &name)?;
    Ok(Json(presets::saved(&app.bot_dir)))
}

async fn use_preset(State(app): State<Shared>, Json(req): Json<UsePreset>) -> Answer<shared::ConfigDoc> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    presets::apply(&app.bot_dir, &req.file)?;
    // The old one is in config.backup.cfg now; a later save mustn't overwrite it
    app.backed_up.store(true, Ordering::SeqCst);
    Ok(Json(read_config(&app)?.1))
}

// ---------------------------------------------------------------- accounts ---

async fn get_accounts(State(app): State<Shared>) -> Answer<Vec<shared::Account>> {
    Ok(Json(accounts::list(&app.cookies_path())?))
}

async fn toggle_account(State(app): State<Shared>, UrlPath(id): UrlPath<u64>) -> Answer<Vec<shared::Account>> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    Ok(Json(accounts::toggle(&app.cookies_path(), id)?))
}

async fn remove_account(State(app): State<Shared>, UrlPath(id): UrlPath<u64>) -> Answer<Vec<shared::Account>> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    Ok(Json(accounts::remove(&app.cookies_path(), id)?))
}

async fn add_account(State(app): State<Shared>, Json(req): Json<NewAccount>) -> Answer<shared::Account> {
    // Talks to Roblox: off the async threads
    let added = tokio::task::spawn_blocking(move || {
        let _lock = app.write_lock.lock().map_err(|_| "busy".to_string())?;
        accounts::add(&app.cookies_path(), &req.cookie, &req.two_factor_secret)
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(added))
}

/// How long the browser login waits for someone to log in.
const LOGIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(600);

/// Opens Firefox on the Roblox login page (`--browser-login`, which types the
/// 2FA code), then adds the account with the cookie it got.
async fn add_account_by_browser(
    State(app): State<Shared>,
    Json(req): Json<shared::BrowserLogin>,
) -> Answer<shared::Account> {
    let added = tokio::task::spawn_blocking(move || {
        let secret = accounts::two_factor_secret(&req.two_factor_secret)?;
        let base = app.bot.base_command()?;
        let body = manage::run_bot_with(
            &app.bot_dir,
            &base,
            &["--browser-login".into()],
            "BROWSER_LOGIN ",
            LOGIN_TIMEOUT,
            &[("TRADEBOT_2FA_SECRET", &secret)],
        )?;
        let cookie = body.get("cookie").and_then(serde_json::Value::as_str).ok_or("The login didn't give a cookie.")?;
        let _lock = app.write_lock.lock().map_err(|_| "busy".to_string())?;
        accounts::add(&app.cookies_path(), cookie, &secret)
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(added))
}

// ------------------------------------------------------------------- items ---

#[derive(Deserialize)]
struct ItemQuery {
    ids: Option<String>,
    q: Option<String>,
}

async fn items(State(app): State<Shared>, Query(query): Query<ItemQuery>) -> Answer<Vec<shared::ItemInfo>> {
    let found = tokio::task::spawn_blocking(move || {
        match (query.ids, query.q) {
            (Some(ids), _) => {
                let ids: Vec<String> = ids.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                app.items.lookup(&ids)
            }
            (None, Some(q)) => app.items.search(&q),
            (None, None) => Ok(Vec::new()),
        }
        .map(|mut found| {
            // Pictures for the page (none if Roblox doesn't answer)
            let ids: Vec<String> = found.iter().map(|i| i.id.clone()).collect();
            let thumbs = app.lookups.item_thumbs(&ids);
            for item in &mut found {
                item.thumb = thumbs.get(&item.id).cloned().flatten();
            }
            found
        })
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(found))
}

#[derive(Deserialize)]
struct IdQuery {
    ids: String,
}

async fn profiles(State(app): State<Shared>, Query(query): Query<IdQuery>) -> Answer<Vec<shared::Profile>> {
    let ids: Vec<u64> = query.ids.split(',').filter_map(|s| s.trim().parse().ok()).take(50).collect();
    let found =
        tokio::task::spawn_blocking(move || app.lookups.profiles(&ids)).await.map_err(|e| Fail::bad(e.to_string()))?;
    Ok(Json(found))
}

async fn test_webhook(Json(req): Json<WebhookTest>) -> Answer<()> {
    tokio::task::spawn_blocking(move || lookups::test_webhook(&req.url))
        .await
        .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(()))
}

async fn bot_status(State(app): State<Shared>) -> Json<shared::BotStatus> {
    Json(app.bot.status())
}

async fn bot_action(State(app): State<Shared>, UrlPath(action): UrlPath<String>) -> Answer<shared::BotStatus> {
    let worker = app.clone();
    tokio::task::spawn_blocking(move || match action.as_str() {
        "start" => worker.bot.start(),
        "stop" => worker.bot.stop(),
        "restart" => {
            if worker.bot.running() {
                worker.bot.stop()?;
            }
            worker.bot.start()
        }
        _ => Err("Unknown action.".into()),
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(app.bot.status()))
}

#[derive(Deserialize)]
struct LogQuery {
    limit: Option<usize>,
}

async fn log_lines(State(app): State<Shared>, Query(q): Query<LogQuery>) -> Json<Vec<shared::LogLine>> {
    let limit = q.limit.unwrap_or(400).min(3000);
    let dir = app.bot_dir.clone();
    Json(tokio::task::spawn_blocking(move || logs::read(&dir, limit)).await.unwrap_or_default())
}

async fn trade_limits(State(app): State<Shared>, Query(q): Query<DaysQuery>) -> Json<shared::LimitsPage> {
    let days = q.days.unwrap_or(3).clamp(1, 30);
    let found = tokio::task::spawn_blocking(move || limits::build(&app.bot_dir, &app.cookies_path(), days));
    Json(found.await.unwrap_or_default())
}

#[derive(Deserialize)]
struct LimitQuery {
    limit: Option<usize>,
}

async fn scanned(State(app): State<Shared>, Query(q): Query<LimitQuery>) -> Json<Vec<shared::Scanned>> {
    let dir = app.bot_dir.clone();
    let limit = q.limit.unwrap_or(80).min(5000);
    let found = tokio::task::spawn_blocking(move || logs::scanned(&dir, limit));
    Json(found.await.unwrap_or_default())
}

/// Item ids -> Rolimons info with pictures (blocking).
fn priced(app: &App, ids: &[String]) -> std::collections::HashMap<String, shared::ItemInfo> {
    let mut found: std::collections::HashMap<String, shared::ItemInfo> =
        app.items.lookup(ids).unwrap_or_default().into_iter().map(|i| (i.id.clone(), i)).collect();
    let thumbs = app.lookups.item_thumbs(ids);
    for (id, item) in found.iter_mut() {
        item.thumb = thumbs.get(id).cloned().flatten();
    }
    found
}

async fn posted_ads(State(app): State<Shared>, Query(q): Query<LimitQuery>) -> Json<Vec<shared::PostedAd>> {
    let limit = q.limit.unwrap_or(40).min(2000);
    let found = tokio::task::spawn_blocking(move || {
        let ads = logs::ads(&app.bot_dir, limit);
        let ids: Vec<String> = ads.iter().flat_map(|a| a.offer.iter().chain(&a.request).cloned()).collect();
        let info = priced(&app, &ids);
        let named = |id: &String| {
            info.get(id).cloned().unwrap_or(shared::ItemInfo {
                id: id.clone(),
                name: format!("Item {id}"),
                acronym: String::new(),
                value: 0,
                thumb: None,
                rap: 0,
                rolimons_value: None,
                projected: false,
            })
        };
        ads.into_iter()
            .map(|a| shared::PostedAd {
                at: a.at,
                offer: a.offer.iter().map(named).collect(),
                request: a.request.iter().map(named).collect(),
                tags: a.tags,
                account: a.account,
            })
            .collect()
    })
    .await
    .unwrap_or_default();
    Json(found)
}

#[derive(Deserialize)]
struct TradeQuery {
    kind: String,
    cursor: Option<String>,
}

async fn trade_list(
    State(app): State<Shared>,
    UrlPath(account): UrlPath<u64>,
    Query(q): Query<TradeQuery>,
) -> Answer<shared::TradePage> {
    let page = tokio::task::spawn_blocking(move || {
        let mut page = app.trades.list(&app.cookies_path(), account, &q.kind, q.cursor.as_deref().unwrap_or(""))?;
        trades::mark_counters(&app.bot_dir, account, &q.kind, &mut page);
        trades::mark_sent_gains(&app.bot_dir, account, &mut page);
        Ok::<_, String>(page)
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(page))
}

async fn trade_detail(
    State(app): State<Shared>,
    UrlPath((account, trade)): UrlPath<(u64, u64)>,
) -> Answer<shared::TradeDetail> {
    let detail = tokio::task::spawn_blocking(move || {
        app.trades.detail(&app.cookies_path(), account, trade, |ids| {
            let info = priced(&app, ids);
            let algo = trades::algo_prices(&app.bot_dir, ids);
            let thumbs = info.iter().map(|(k, v)| (k.clone(), v.thumb.clone())).collect();
            (info, algo, thumbs)
        })
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(detail))
}

async fn people(State(app): State<Shared>, Query(query): Query<IdQuery>) -> Json<Vec<shared::Person>> {
    let ids: Vec<u64> = query.ids.split(',').filter_map(|s| s.trim().parse().ok()).take(100).collect();
    Json(tokio::task::spawn_blocking(move || app.lookups.people(&ids)).await.unwrap_or_default())
}

async fn player_chart(State(app): State<Shared>, UrlPath(id): UrlPath<u64>) -> Answer<shared::PlayerChart> {
    let chart = tokio::task::spawn_blocking(move || -> Result<shared::PlayerChart, String> {
        let mut chart = app.lookups.chart(id)?;
        // Live, not cached with the chart
        chart.presence = trades::presence(&app.cookies_path(), id);
        Ok(chart)
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(chart))
}

#[derive(Deserialize)]
struct InventoryOf {
    /// Someone else's inventory, read with the account's cookie
    of: Option<u64>,
}

async fn inventory(
    State(app): State<Shared>,
    UrlPath(account): UrlPath<u64>,
    Query(q): Query<InventoryOf>,
) -> Answer<Vec<shared::OwnedItem>> {
    let owned = tokio::task::spawn_blocking(move || -> Result<Vec<shared::OwnedItem>, String> {
        let counts = app.trades.inventory_of(&app.cookies_path(), account, q.of.unwrap_or(account))?;
        let ids: Vec<String> = counts.iter().map(|(id, _, _)| id.clone()).collect();
        let info = priced(&app, &ids);
        let mut owned: Vec<shared::OwnedItem> = counts
            .into_iter()
            .filter_map(|(id, copies, on_hold)| {
                // Only Rolimons-listed items (limiteds) can be traded by the bot
                Some(shared::OwnedItem { item: info.get(&id)?.clone(), copies, on_hold })
            })
            .collect();
        owned.sort_by(|a, b| b.item.value.cmp(&a.item.value));
        Ok(owned)
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(owned))
}

/// Every projected item (Rolimons' flag or the bot's scan) and which
/// accounts own it.
async fn projecteds(State(app): State<Shared>) -> Answer<shared::Projecteds> {
    let found = tokio::task::spawn_blocking(move || -> Result<shared::Projecteds, String> {
        let scanned = trades::scanned_projected(&app.bot_dir);
        let flagged = app.items.all_where(|i| i.projected || scanned.contains(&i.id))?;
        let ids: Vec<String> = flagged.iter().map(|i| i.id.clone()).collect();
        let thumbs = app.lookups.item_thumbs(&ids);
        let accounts = accounts::list(&app.cookies_path())?;
        // Every account's inventory at once (each is cached for a few minutes)
        let inventories: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> =
                accounts.iter().map(|a| s.spawn(|| app.trades.inventory(&app.cookies_path(), a.user_id))).collect();
            jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err("inventory read broke".into()))).collect()
        });
        let mut unread = Vec::new();
        let mut owned: std::collections::HashMap<&str, Vec<shared::ProjectedOwner>> = Default::default();
        for (account, inventory) in accounts.iter().zip(&inventories) {
            let Ok(inventory) = inventory else {
                unread.push(account.user_id);
                continue;
            };
            for (id, copies, _) in inventory {
                owned.entry(id.as_str()).or_default().push(shared::ProjectedOwner {
                    user_id: account.user_id,
                    username: account.username.clone(),
                    copies: *copies,
                });
            }
        }
        let mut items: Vec<shared::ProjectedItem> = flagged
            .into_iter()
            .map(|mut item| {
                item.thumb = thumbs.get(&item.id).cloned().flatten();
                shared::ProjectedItem {
                    rolimons: item.projected,
                    scanned: scanned.contains(&item.id),
                    owners: owned.remove(item.id.as_str()).unwrap_or_default(),
                    item,
                }
            })
            .collect();
        // Owned first, then the most valuable
        items.sort_by(|a, b| a.owners.is_empty().cmp(&b.owners.is_empty()).then(b.item.value.cmp(&a.item.value)));
        Ok(shared::Projecteds { items, unread })
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(found))
}

async fn mass_status(State(app): State<Shared>) -> Json<shared::MassStatus> {
    let dir = app.bot_dir.clone();
    Json(tokio::task::spawn_blocking(move || mass::status(&dir)).await.unwrap_or_default())
}

#[derive(Deserialize)]
struct DaysQuery {
    /// 0 = everything the bot remembers
    days: Option<i64>,
    /// Only this account's trades
    account: Option<u64>,
}

async fn stats_page(State(app): State<Shared>, Query(q): Query<DaysQuery>) -> Json<shared::Stats> {
    let dir = app.bot_dir.clone();
    let days = q.days.unwrap_or(14);
    let cookies = app.cookies_path();
    Json(
        tokio::task::spawn_blocking(move || {
            let account = q.account.and_then(|id| {
                let list = accounts::list(&cookies).ok()?;
                list.into_iter().find(|a| a.user_id == id).map(|a| (id, a.username))
            });
            stats::build(&dir, days, account)
        })
        .await
        .expect("stats task"),
    )
}

async fn status(State(app): State<Shared>) -> Json<Status> {
    Json(Status {
        bot_dir: app.bot_dir.display().to_string(),
        has_config: app.config_path().exists(),
        has_accounts: app.cookies_path().exists(),
    })
}

// ------------------------------------------------------------ trade ads ---

async fn ad_accounts(State(app): State<Shared>) -> Json<Vec<shared::AdAccount>> {
    let found = tokio::task::spawn_blocking(move || {
        let posted = app.posted.lock().map(|p| p.clone()).unwrap_or_default();
        manage::ad_accounts(&app.bot_dir, &posted)
    })
    .await
    .unwrap_or_default();
    Json(found)
}

async fn post_ad(State(app): State<Shared>, Json(req): Json<shared::AdPost>) -> Answer<()> {
    tokio::task::spawn_blocking(move || {
        let now = chrono::Utc::now().timestamp();
        let last = app.posted.lock().ok().and_then(|p| p.get(&req.account).copied());
        if let Some(wait) = last.map(|t| t + manage::AD_COOLDOWN - now).filter(|w| *w > 0) {
            return Err(format!("Rolimons allows one ad every 15 minutes. Wait {} more.", (wait + 59) / 60));
        }
        manage::post_ad(&app.bot_dir, &req)?;
        if let Ok(mut posted) = app.posted.lock() {
            posted.insert(req.account, now);
        }
        Ok(())
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(()))
}

async fn mass_configs(State(app): State<Shared>) -> Json<Vec<String>> {
    Json(mass::config_files(&app.bot_dir))
}

async fn mass_config(State(app): State<Shared>, UrlPath(name): UrlPath<String>) -> Answer<Vec<shared::MassConfigRow>> {
    Ok(Json(mass::read_config(&app.bot_dir, &name)?))
}

/// Saves (or makes) a mass config in configs/mass/.
async fn set_mass_config(
    State(app): State<Shared>,
    UrlPath(name): UrlPath<String>,
    Json(rows): Json<Vec<shared::MassConfigRow>>,
) -> Answer<()> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    mass::write_config(&app.bot_dir, &name, &rows)?;
    Ok(Json(()))
}

// ----------------------------------------------------- mass, per account ---

async fn mass_overrides(State(app): State<Shared>) -> Json<Vec<(u64, shared::MassOverride)>> {
    Json(manage::mass_overrides(&app.bot_dir).into_iter().collect())
}

async fn set_mass_override(
    State(app): State<Shared>,
    UrlPath(id): UrlPath<u64>,
    Json(req): Json<shared::MassOverride>,
) -> Answer<()> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    manage::set_mass_override(&app.bot_dir, id, Some(&req))?;
    Ok(Json(()))
}

async fn remove_mass_override(State(app): State<Shared>, UrlPath(id): UrlPath<u64>) -> Answer<()> {
    let _lock = app.write_lock.lock().map_err(|_| Fail::bad("busy"))?;
    manage::set_mass_override(&app.bot_dir, id, None)?;
    Ok(Json(()))
}

// ---------------------------------------------------------------- tester ---

/// Prices trades the bot answered with ({"give", "get", "robux"}).
fn price_trades(app: &App, account: u64, trader: u64, raw: &[serde_json::Value]) -> Vec<shared::TradeDetail> {
    let list = |r: &serde_json::Value, k: &str| -> Vec<String> {
        r.get(k)
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    };
    let ids: Vec<String> = raw
        .iter()
        .flat_map(|r| [list(r, "give"), list(r, "get")])
        .flatten()
        .map(|s| s.split(':').next_back().unwrap_or(&s).to_string())
        .collect();
    let info = priced(app, &ids);
    let algo = trades::algo_prices(&app.bot_dir, &ids);
    let thumbs = info.iter().map(|(k, v)| (k.clone(), v.thumb.clone())).collect();
    let none = std::collections::HashMap::new();
    let prices = trades::Prices { rolimons: &info, algo: &algo, thumbs: &thumbs, roblox: &none };
    let who = |id| shared::TradeUser { id, name: String::new(), display: String::new() };
    raw.iter()
        .map(|r| {
            let robux = r.get("robux").and_then(serde_json::Value::as_i64).unwrap_or(0);
            let ours = trades::price_side(who(account), robux, &list(r, "give"), &prices);
            let theirs = trades::price_side(who(trader), 0, &list(r, "get"), &prices);
            let gain = trades::gain_of(&ours, &theirs);
            shared::TradeDetail { id: 0, status: "Option".into(), ours, theirs, gain }
        })
        .collect()
}

async fn account_settings(
    State(app): State<Shared>,
    UrlPath(user): UrlPath<u64>,
    body: Option<Json<shared::AccountChanges>>,
) -> Answer<shared::AccountSettings> {
    let found = tokio::task::spawn_blocking(move || -> Result<shared::AccountSettings, String> {
        let base = app.bot.base_command()?;
        let changes = body.map(|Json(c)| c.set).unwrap_or_default();
        let request = serde_json::json!({ "user": user, "set": changes });
        let body = manage::run_bot(
            &app.bot_dir,
            &base,
            &["--account-settings".into(), request.to_string()],
            "ACCOUNT_SETTINGS ",
        )?;
        serde_json::from_value(body).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(found))
}

async fn trade_options(
    State(app): State<Shared>,
    Json(req): Json<shared::OptionsRequest>,
) -> Answer<shared::TradeOptions> {
    let found = tokio::task::spawn_blocking(move || -> Result<shared::TradeOptions, String> {
        let base = app.bot.base_command()?;
        let request = serde_json::json!({
            "account": req.account,
            "trader": req.trader,
            "gains": req.gains,
            "pin_give": req.pin_give,
            "pin_get": req.pin_get,
            "original": req.original.as_ref().map(|(ours, theirs)| serde_json::json!({ "self": ours, "their": theirs })),
            "base": req.base,
            "only_gains": req.only_gains,
            "self_user": req.self_user,
        });
        let body = manage::run_bot(&app.bot_dir, &base, &["--trade-options".into(), request.to_string()], "TRADE_OPTIONS ")?;
        let raw = body.get("options").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
        Ok(shared::TradeOptions {
            options: price_trades(&app, req.self_user.unwrap_or(req.account), req.trader, &raw),
            none: body.get("none").and_then(serde_json::Value::as_str).map(str::to_string),
        })
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(found))
}

async fn send_trade(State(app): State<Shared>, Json(req): Json<shared::SendRequest>) -> Answer<shared::SentTrade> {
    let sent = tokio::task::spawn_blocking(move || -> Result<shared::SentTrade, String> {
        let base = app.bot.base_command()?;
        let request = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        let body = manage::run_bot(&app.bot_dir, &base, &["--send-trade".into(), request], "SENT_TRADE ")?;
        Ok(shared::SentTrade { trade_id: body.get("trade_id").and_then(serde_json::Value::as_u64) })
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(sent))
}

async fn run_tester(
    State(app): State<Shared>,
    Json(req): Json<shared::TestRequest>,
) -> Answer<Vec<shared::TestResult>> {
    let results = tokio::task::spawn_blocking(move || -> Result<Vec<shared::TestResult>, String> {
        let base = app.bot.base_command()?;
        let raw = manage::sample_trades(&app.bot_dir, &base, req.account, &req.traders)?;
        let ids: Vec<String> = raw
            .iter()
            .flat_map(|r| {
                ["give", "get", "mine_all", "theirs_all"]
                    .map(|k| r.get(k).and_then(serde_json::Value::as_array).cloned().unwrap_or_default())
            })
            .flatten()
            .filter_map(|v| v.as_str().map(|s| s.split(':').next_back().unwrap_or(s).to_string()))
            .collect();
        let info = priced(&app, &ids);
        let algo = trades::algo_prices(&app.bot_dir, &ids);
        let thumbs = info.iter().map(|(k, v)| (k.clone(), v.thumb.clone())).collect();
        let none = std::collections::HashMap::new();
        let prices = trades::Prices { rolimons: &info, algo: &algo, thumbs: &thumbs, roblox: &none };
        Ok(raw
            .into_iter()
            .map(|r| {
                let trader = r.get("trader").and_then(serde_json::Value::as_u64).unwrap_or(0);
                let list = |k: &str| -> Vec<String> {
                    r.get(k)
                        .and_then(serde_json::Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                };
                let text = |k: &str| r.get(k).and_then(serde_json::Value::as_str).map(str::to_string);
                let trade = r.get("give").map(|_| {
                    let who = |id| shared::TradeUser { id, name: String::new(), display: String::new() };
                    let robux = r.get("robux").and_then(serde_json::Value::as_i64).unwrap_or(0);
                    let ours = trades::price_side(who(req.account), robux, &list("give"), &prices);
                    let theirs = trades::price_side(who(trader), 0, &list("get"), &prices);
                    let gain = trades::gain_of(&ours, &theirs);
                    shared::TradeDetail { id: 0, status: "Example".into(), ours, theirs, gain }
                });
                // Each copy: green if your item rules keep it
                let marked = |all: &str, why: &str| -> Vec<shared::TestItem> {
                    let reasons: Vec<Option<String>> = r
                        .get(why)
                        .and_then(serde_json::Value::as_array)
                        .into_iter()
                        .flatten()
                        .map(|v| v.as_str().map(str::to_string))
                        .collect();
                    let mut out: Vec<shared::TestItem> = list(all)
                        .iter()
                        .enumerate()
                        .filter_map(|(n, full)| {
                            let plain = full.split(':').next_back().unwrap_or(full);
                            let item = info.get(plain)?.clone();
                            let why = reasons.get(n).cloned().flatten();
                            Some(shared::TestItem { item, ok: why.is_none(), why })
                        })
                        .collect();
                    out.sort_by(|a, b| b.ok.cmp(&a.ok).then(b.item.value.cmp(&a.item.value)));
                    out
                };
                shared::TestResult {
                    trader,
                    mine: marked("mine_all", "mine_why"),
                    theirs: marked("theirs_all", "theirs_why"),
                    trade,
                    none: text("none"),
                    advice: list("advice"),
                    fixes: r.get("fixes").and_then(|f| serde_json::from_value(f.clone()).ok()).unwrap_or_default(),
                    error: text("error"),
                }
            })
            .collect())
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(results))
}

#[derive(Deserialize)]
struct NameQuery {
    names: String,
}

#[derive(Deserialize)]
struct ExampleQuery {
    min: String,
    max: String,
    seed: Option<u64>,
    metric: Option<String>,
    /// Give one of this account's items
    account: Option<u64>,
    /// Get these (plain ids, "1,2"): the example finds what to give
    get: Option<String>,
}

async fn profit_example(State(app): State<Shared>, Query(q): Query<ExampleQuery>) -> Answer<shared::ProfitExample> {
    let found = tokio::task::spawn_blocking(move || {
        let mine: Option<Vec<shared::ItemInfo>> = match q.account {
            Some(account) => {
                let owned = app.trades.inventory(&app.cookies_path(), account)?;
                let ids: Vec<String> =
                    owned.iter().filter(|(_, copies, hold)| copies > hold).map(|(id, _, _)| id.clone()).collect();
                Some(priced(&app, &ids).into_values().collect())
            }
            None => None,
        };
        let metric = q.metric.as_deref().unwrap_or("overall");
        let want: Vec<String> = q
            .get
            .as_deref()
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let mut ex = if want.is_empty() {
            app.items.example(&q.min, &q.max, 10_000, q.seed.unwrap_or(0), metric, mine.as_deref())?
        } else {
            let info = priced(&app, &want);
            let items: Vec<shared::ItemInfo> = want.iter().filter_map(|id| info.get(id).cloned()).collect();
            app.items.example_for(items, &q.min, &q.max, q.seed.unwrap_or(0), metric, mine.as_deref())?
        };
        let ids: Vec<String> =
            ex.give.iter().chain(&ex.get).chain(ex.more.iter().flatten()).map(|i| i.id.clone()).collect();
        let thumbs = app.lookups.item_thumbs(&ids);
        ex.algo = trades::algo_prices(&app.bot_dir, &ids)
            .into_iter()
            .map(|(key, price)| (key.split_once(':').map_or(key.clone(), |(_, id)| id.to_string()), price))
            .collect();
        for item in ex.give.iter_mut().chain(ex.get.iter_mut()).chain(ex.more.iter_mut().flatten()) {
            item.thumb = thumbs.get(&item.id).cloned().flatten();
        }
        Ok::<_, String>(ex)
    })
    .await
    .map_err(|e| Fail::bad(e.to_string()))??;
    Ok(Json(found))
}

async fn people_by_name(State(app): State<Shared>, Query(q): Query<NameQuery>) -> Json<Vec<shared::Person>> {
    let names: Vec<String> =
        q.names.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).take(20).collect();
    Json(tokio::task::spawn_blocking(move || app.lookups.by_name(&names)).await.unwrap_or_default())
}

// -------------------------------------------------------------------- page ---

async fn page(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    // Unknown paths get the page (it reads the address itself)
    let Some((name, file)) =
        Page::get(path).map(|f| (path, f)).or_else(|| Page::get("index.html").map(|f| ("index.html", f)))
    else {
        return (
            StatusCode::NOT_FOUND,
            "The page wasn't built. Run: cd site/web && trunk build --release, then rebuild the server.",
        )
            .into_response();
    };
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let mut response = Response::new(Body::from(file.data.into_owned()));
    if let Ok(value) = HeaderValue::from_str(mime.as_ref()) {
        response.headers_mut().insert(header::CONTENT_TYPE, value);
    }
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

// ------------------------------------------------------------------- guard ---

/// Only requests addressed to 127.0.0.1 / localhost, and changes only with
/// the x-tradebot header (other websites can't send it).
async fn guard(State(app): State<Shared>, request: Request, next: Next) -> Response {
    let host = request.headers().get(header::HOST).and_then(|h| h.to_str().ok()).map(str::to_ascii_lowercase);
    if !host.is_some_and(|h| app.hosts.contains(&h)) {
        return (StatusCode::FORBIDDEN, "Open this page at http://127.0.0.1 (the address the program printed).")
            .into_response();
    }
    let changes = !matches!(*request.method(), Method::GET | Method::HEAD);
    if changes && !request.headers().contains_key(CHANGE_HEADER) {
        return (StatusCode::FORBIDDEN, "Missing x-tradebot header.").into_response();
    }
    next.run(request).await
}

// -------------------------------------------------------------------- main ---

struct Args {
    bot_dir: PathBuf,
    port: u16,
    open: bool,
    bot_cmd: Option<String>,
}

fn args() -> Args {
    let mut args = Args { bot_dir: guess_bot_dir(), port: 7878, open: true, bot_cmd: None };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--bot-dir" => args.bot_dir = it.next().map(PathBuf::from).unwrap_or(args.bot_dir),
            "--port" => args.port = it.next().and_then(|p| p.parse().ok()).unwrap_or(args.port),
            "--no-open" => args.open = false,
            "--bot-cmd" => args.bot_cmd = it.next(),
            "-h" | "--help" => {
                println!(
                    "tradebot-site [--bot-dir PATH] [--port 7878] [--no-open]\n\n\
                     Opens a page for the bot's settings and accounts.\n\
                     --bot-dir  the folder with config.cfg and cookies.json\n\
                     \x20          (default: here, or the folder above if the bot is there)"
                );
                std::process::exit(0);
            }
            other => eprintln!("Ignoring unknown option {other} (see --help)"),
        }
    }
    args
}

/// The bot's folder: here if it looks like the bot's, else the one above
/// (running from site/ during development).
fn guess_bot_dir() -> PathBuf {
    let looks_like_bot = |dir: &Path| {
        ["config.cfg", "cookies.json", "config.default.cfg", "main.py"].iter().any(|f| dir.join(f).exists())
    };
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if looks_like_bot(&here) {
        return here;
    }
    // The exe's own folder (a release next to TradebotRBX.exe)
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        if looks_like_bot(&exe_dir) {
            return exe_dir;
        }
    }
    match here.parent() {
        Some(up) if looks_like_bot(up) => up.to_path_buf(),
        _ => here,
    }
}

#[tokio::main]
async fn main() {
    let args = args();
    // Windows' canonicalize gives \\?\ paths, which other programs trip over
    let full = if cfg!(windows) { std::path::absolute(&args.bot_dir) } else { args.bot_dir.canonicalize() };
    let bot_dir = full.unwrap_or(args.bot_dir);

    // The first free port from --port up
    let mut listener = None;
    for port in args.port..args.port.saturating_add(20) {
        if let Ok(l) = tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await {
            listener = Some((l, port));
            break;
        }
    }
    let Some((listener, port)) = listener else {
        eprintln!("No free port from {} up. Try --port 9000.", args.port);
        std::process::exit(1);
    };

    let app = Arc::new(App {
        hosts: vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")],
        bot_dir: bot_dir.clone(),
        write_lock: Mutex::new(()),
        backed_up: AtomicBool::new(false),
        items: items::Items::default(),
        lookups: lookups::Lookups::default(),
        bot: bot::Bot::new(bot_dir.clone(), args.bot_cmd.clone()),
        trades: trades::Trades::default(),
        posted: Mutex::new(std::collections::HashMap::new()),
    });

    let api = Router::new()
        .route("/status", get(status))
        .route("/config", get(get_config).patch(save_config))
        .route("/own-configs", get(own_configs))
        .route("/account-gains", get(account_gains))
        .route("/own-configs/{account}", post(make_own_config).delete(drop_own_config))
        .route("/configs/copy", post(copy_config))
        .route("/presets", get(get_presets))
        .route("/presets/use", post(use_preset))
        .route("/trade-options", post(trade_options))
        .route("/account-settings/{user}", get(account_settings).patch(account_settings))
        .route("/send-trade", post(send_trade))
        .route("/myconfigs", get(my_configs).post(save_my_config))
        .route("/myconfigs/use", post(use_my_config))
        .route("/myconfigs/{name}", axum::routing::delete(delete_my_config))
        .route("/accounts", get(get_accounts).post(add_account))
        .route("/accounts/browser", post(add_account_by_browser))
        .route("/accounts/{id}/toggle", post(toggle_account))
        .route("/accounts/{id}", axum::routing::delete(remove_account))
        .route("/items", get(items))
        .route("/profiles", get(profiles))
        .route("/test-webhook", post(test_webhook))
        .route("/bot", get(bot_status))
        .route("/bot/{action}", post(bot_action))
        .route("/logs", get(log_lines))
        .route("/scanned", get(scanned))
        .route("/ads", get(posted_ads))
        .route("/stats", get(stats_page))
        .route("/limits", get(trade_limits))
        .route("/people", get(people))
        .route("/players/{id}/chart", get(player_chart))
        .route("/inventory/{account}", get(inventory))
        .route("/projecteds", get(projecteds))
        .route("/mass", get(mass_status))
        .route("/mass/configs", get(mass_configs))
        .route("/mass/configs/{name}", get(mass_config).put(set_mass_config))
        .route("/mass/accounts", get(mass_overrides))
        .route("/mass/accounts/{id}", axum::routing::put(set_mass_override).delete(remove_mass_override))
        .route("/ads/accounts", get(ad_accounts))
        .route("/ads/post", post(post_ad))
        .route("/tester", post(run_tester))
        .route("/people/by-name", get(people_by_name))
        .route("/example", get(profit_example))
        .route("/trades/{account}", get(trade_list))
        .route("/trades/{account}/{trade}", get(trade_detail));

    let router = Router::new()
        .nest("/api", api)
        .fallback(page)
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app.clone());

    let url = format!("http://127.0.0.1:{port}");
    println!("TradebotRBX settings: {url}");
    println!("Bot folder: {}", bot_dir.display());
    println!("Leave this window open while you use the page. Ctrl+C to stop.");
    if args.open && webbrowser::open(&url).is_err() {
        println!("Couldn't open a browser: open {url} yourself.");
    }
    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    if let Err(e) = axum::serve(listener, router).with_graceful_shutdown(shutdown).await {
        eprintln!("The server stopped: {e}");
    }
    // The bot is this program's child: don't leave it running unmanaged
    if app.bot.running() {
        println!("Stopping the bot...");
        let _ = app.bot.stop();
    }
}
