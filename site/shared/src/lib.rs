//! Types the server sends and the page reads. Both sides are Rust, so they
//! share these exact structs: a field renamed here breaks the build, not the
//! page at runtime.

use serde::{Deserialize, Serialize};

/// Header every request that changes something must carry. A web page on
/// another site can't add it without a CORS preflight, which the server never
/// answers, so random websites can't edit your config through the browser.
pub const CHANGE_HEADER: &str = "x-tradebot";

// ---------------------------------------------------------------- config ---

/// config.cfg as the page shows it: sections in file order, each made of
/// blocks (a note and the settings under it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigDoc {
    pub file: String,
    /// [Info] Description, the config's one line summary.
    pub description: Option<String>,
    pub sections: Vec<Section>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub name: String,
    /// The note right under the [Section] line.
    pub intro: String,
    pub blocks: Vec<Block>,
    /// Debug-like sections a beginner shouldn't need.
    pub advanced: bool,
}

/// One note from the config and the settings it explains (often one, but
/// "Min Overall Profit" / "Max Overall Profit" share a note, for example).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// From a "# --- Cooldowns ---" line above it, if any.
    pub heading: Option<String>,
    pub help: String,
    pub settings: Vec<Setting>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub key: String,
    pub value: String,
    /// The value in config.default.cfg, if it has this setting.
    pub default: Option<String>,
    pub kind: Kind,
}

/// Which editor a setting gets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    Bool,
    Choice {
        options: Vec<String>,
    },
    /// A number. `nullable`: None is allowed (usually "off" / "no limit").
    Number {
        nullable: bool,
    },
    /// Roblox item IDs, comma separated, or None.
    Items,
    /// A comma separated pick from a fixed list.
    Tags {
        options: Vec<String>,
    },
    /// Pick Trade By: one option, a + tie-break chain or a blend.
    Pick {
        options: Vec<PickOption>,
    },
    Text,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PickOption {
    pub name: String,
    pub help: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub section: String,
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveRequest {
    pub changes: Vec<Change>,
}

// --------------------------------------------------------------- presets ---

/// What an account's config asks each trade to win, for its card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccountGains {
    pub user_id: u64,
    /// It has its own whole config (configs/accounts/ID.cfg).
    pub own_config: bool,
    /// Settings it changes on top (account_configs.jsonc).
    pub changed: u32,
    /// (name, min, max) as config text: "100", "0.08", "None".
    pub gains: Vec<(String, String, String)>,
}

/// A setting one account can have its own value for (account_configs.jsonc).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccountSetting {
    /// The bot's name for it ("Minimum_Overall_Gain").
    pub key: String,
    /// Where config.cfg has it.
    pub section: String,
    pub option: String,
    /// config.cfg's value, as text.
    pub everyone: String,
    /// This account's own value, None = uses config.cfg's.
    pub own: Option<String>,
    pub choices: Option<Vec<String>>,
    /// A list of item ids (Never give / Never take).
    pub items: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccountSettings {
    pub settings: Vec<AccountSetting>,
    /// It has its own Mass send settings (set on the Mass send page).
    pub mass: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AccountChanges {
    /// key -> new value as text, None = back to config.cfg's.
    pub set: std::collections::BTreeMap<String, Option<String>>,
}

/// A config you saved (configs/mine/NAME.cfg), to switch between setups.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedConfig {
    pub name: String,
    pub saved: Option<i64>,
    /// Same settings as config.cfg right now.
    pub current: bool,
    pub highlights: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigName {
    pub name: String,
}

/// A whole config: config.cfg, an account's (configs/accounts/ID.cfg, or
/// config.cfg while it has none), or a saved one (configs/mine/NAME.cfg).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ConfigRef {
    Every,
    Account(u64),
    Saved(String),
}

/// Copies `from`'s settings into each of `to`. `sections` empty = all of
/// them (a copy); else only those (a merge). Webhooks never move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CopyConfig {
    pub from: ConfigRef,
    pub to: Vec<ConfigRef>,
    pub sections: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub file: String,
    pub description: Option<String>,
    /// What it does, in a few words each ("Trades for valued items").
    #[serde(default)]
    pub highlights: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsePreset {
    pub file: String,
}

// -------------------------------------------------------------- accounts ---

/// An account from cookies.json, without its cookie or 2FA secret (those
/// never leave the server).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub user_id: u64,
    pub username: String,
    pub enabled: bool,
    pub has_two_factor: bool,
    pub rolimons_login: bool,
    /// Set while the account is paused (trade limit, can't trade...).
    pub paused: Option<Pause>,
    /// Its trades from trade_partners.json, and the inbounds it accepted
    /// (inbound_accepts.json) in `incoming` and `profit`.
    pub week: TradeStats,
    pub all_time: TradeStats,
}

/// Trades the bot sent and what became of them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TradeStats {
    pub sent: u32,
    pub accepted: u32,
    pub declined: u32,
    pub countered: u32,
    pub expired: u32,
    /// Overall value won by the accepted ones (what the bot counted when it
    /// sent them).
    #[serde(default)]
    pub profit: i64,
    /// Incoming trades the bot accepted (only on accounts; their value is in
    /// `profit` too).
    #[serde(default)]
    pub incoming: u32,
}

impl TradeStats {
    /// Accepted out of the trades that got an answer, if any did.
    pub fn accept_rate(&self) -> Option<f64> {
        let answered = self.accepted + self.declined + self.countered + self.expired;
        (answered > 0).then(|| self.accepted as f64 / answered as f64)
    }
}

/// What Roblox and Rolimons show about an account (looked up, cached).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub user_id: u64,
    pub avatar: Option<String>,
    pub value: Option<i64>,
    pub rap: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WebhookTest {
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pause {
    pub reason: String,
    /// Local time the pause ends, already formatted ("Fri 7:12 PM").
    pub until: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewAccount {
    pub cookie: String,
    pub two_factor_secret: String,
}

/// Add account by logging in with Firefox (on the bot's computer).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrowserLogin {
    pub two_factor_secret: String,
}

// ----------------------------------------------------------------- items ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemInfo {
    pub id: String,
    pub name: String,
    pub acronym: String,
    /// Rolimons value, or RAP for items without one (the bot's "Overall").
    pub value: i64,
    /// Roblox thumbnail URL, when it could be looked up.
    pub thumb: Option<String>,
    #[serde(default)]
    pub rap: i64,
    /// Rolimons value; None for RAP items.
    #[serde(default)]
    pub rolimons_value: Option<i64>,
    #[serde(default)]
    pub projected: bool,
}

// ------------------------------------------------------------------- bot ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BotState {
    Stopped,
    Running {
        pid: u32,
        since: i64,
    },
    Stopping {
        pid: u32,
    },
    /// It stopped by itself (crash, no accounts...).
    Exited {
        code: Option<i32>,
        at: i64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BotStatus {
    pub state: BotState,
    /// What runs when it starts ("python main.py --trade").
    pub command: Option<String>,
    /// Why it can't start, if it can't (no Python, no bot found).
    pub problem: Option<String>,
    /// Its last lines of output (startup errors show here).
    pub output: Vec<String>,
    /// Seconds since the bot's log last changed, when this page didn't start
    /// it: it may be running in another window.
    pub elsewhere: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    /// Unix time, when the line has one.
    pub at: Option<i64>,
    pub tag: String,
    pub text: String,
}

// ---------------------------------------------------------------- trades ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradeUser {
    pub id: u64,
    pub name: String,
    pub display: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradeSummary {
    pub id: u64,
    pub partner: TradeUser,
    pub created: Option<i64>,
    pub expires: Option<i64>,
    pub status: String,
    /// The bot sent it as a counter to one of their trades.
    #[serde(default)]
    pub counter: bool,
    /// Overall profit the bot counted when it sent it (trade_partners.json),
    /// so the list shows it without asking Roblox.
    #[serde(default)]
    pub sent_gain: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradePage {
    pub trades: Vec<TradeSummary>,
    pub next: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradeItem {
    pub id: String,
    pub name: String,
    pub thumb: Option<String>,
    /// Overall: Rolimons value, or RAP for items without one.
    pub value: i64,
    pub rap: i64,
    pub rolimons_value: Option<i64>,
    /// The bot's Algorithm price (projected_checker.json), when it has one.
    pub algo: Option<i64>,
    pub projected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub overall: i64,
    pub value: i64,
    pub rap: i64,
    pub algo: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradeSide {
    pub user: TradeUser,
    pub robux: i64,
    pub items: Vec<TradeItem>,
    pub totals: Totals,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradeDetail {
    pub id: u64,
    pub status: String,
    pub ours: TradeSide,
    pub theirs: TradeSide,
    /// What we win (their side minus ours; Robux counts except for Value).
    pub gain: Totals,
}

// --------------------------------------------------------------- players ---

/// Someone the bot looked at recently (from its log).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scanned {
    pub id: u64,
    pub at: Option<i64>,
    /// Our account that looked at them, if the log says.
    pub account: Option<String>,
    /// What happened, newest first ("no trade passed your config").
    pub events: Vec<String>,
    pub sent: bool,
}

/// When each account sent trades, and when it stopped for a limit (daily
/// trade limit, Max Trades Per Hour, can't trade...) and for how long.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LimitsPage {
    pub from: i64,
    pub to: i64,
    pub accounts: Vec<AccountLimits>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AccountLimits {
    pub user_id: u64,
    pub username: String,
    /// Unix times of the trades it sent, counters not included.
    pub sends: Vec<i64>,
    /// Unix times of its counters (they don't count toward Roblox's limit).
    #[serde(default)]
    pub counters: Vec<i64>,
    pub pauses: Vec<LimitPause>,
    /// Its limit windows that overlap the page's time range.
    #[serde(default)]
    pub windows: Vec<LimitWindow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LimitPause {
    pub start: i64,
    pub end: i64,
    /// "hit the trade limit", "hit Max Trades Per Hour"...
    pub reason: String,
}

/// One of Roblox's trade limit windows: 24 hours from its first trade,
/// counters left out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LimitWindow {
    pub start: i64,
    pub trades: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub id: u64,
    pub name: Option<String>,
    pub display: Option<String>,
    pub avatar: Option<String>,
}

/// A player's Rolimons history: daily points, oldest first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerChart {
    pub id: u64,
    pub times: Vec<i64>,
    pub value: Vec<i64>,
    pub rap: Vec<i64>,
    pub items: Vec<i64>,
    /// Rolimons' "last Roblox activity": only updated when Rolimons rescans
    /// the player, so it can be days behind.
    pub last_online: Option<i64>,
    pub trade_ads: Option<i64>,
    /// Roblox right now: "Online", "In game", "In Studio" or "Offline"
    /// (also what people who hide it show). None = couldn't ask.
    #[serde(default)]
    pub presence: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PostedAd {
    pub at: Option<i64>,
    pub account: String,
    pub offer: Vec<ItemInfo>,
    pub request: Vec<ItemInfo>,
    pub tags: Vec<String>,
}

// ----------------------------------------------------------------- stats ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DayStats {
    /// "Nov 27"
    pub day: String,
    pub trades: TradeStats,
    pub inbound: InboundStats,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InboundStats {
    pub accepted: u32,
    pub countered: u32,
    pub declined: u32,
    /// Different trades people sent.
    #[serde(default)]
    pub received: u32,
    /// Overall value won by accepted ones.
    #[serde(default)]
    pub profit: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceStats {
    pub source: String,
    pub trades: TradeStats,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub days: Vec<DayStats>,
    pub sources: Vec<SourceStats>,
    pub total: TradeStats,
    pub week: TradeStats,
    /// Sent trades in the picked range (`total` is everything remembered).
    #[serde(default)]
    pub range: TradeStats,
}

// ---------------------------------------------------------------- errors ---

/// What the server sends back instead of the result when something fails.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApiError {
    pub message: String,
    /// The setting it's about, for errors while saving.
    pub section: Option<String>,
    pub key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub bot_dir: String,
    pub has_config: bool,
    pub has_accounts: bool,
}

// ------------------------------------------------------------ mass send ---

/// An item one of our accounts can trade, and how many copies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnedItem {
    pub item: ItemInfo,
    pub copies: u32,
    /// Copies on hold (just traded for): can't be traded yet.
    pub on_hold: u32,
}

/// A projected item (its price was pushed up) and which of our accounts own it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectedItem {
    pub item: ItemInfo,
    /// Rolimons flags it projected.
    pub rolimons: bool,
    /// The bot's own price scan flags it (projected_checker.json).
    pub scanned: bool,
    pub owners: Vec<ProjectedOwner>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectedOwner {
    pub user_id: u64,
    pub username: String,
    pub copies: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Projecteds {
    pub items: Vec<ProjectedItem>,
    /// Accounts whose inventory couldn't be read, so ownership is unknown.
    pub unread: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MassTarget {
    pub id: String,
    /// Every owner had a trade (it waits Resend After Days now).
    pub done: bool,
    /// When this round of owners started.
    pub started: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MassStatus {
    pub targets: Vec<MassTarget>,
    /// Mass trades sent in the last 14 days (mass_sent_trades.json).
    pub sent_recently: u32,
    /// What became of them (trade_partners.json).
    pub results: TradeStats,
}

// -------------------------------------------------------- ad posting ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdPost {
    pub account: u64,
    pub offer: Vec<String>,
    pub request: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdAccount {
    pub user_id: u64,
    pub username: String,
    /// Logged into Rolimons (cookies.json has its Rolimons cookie).
    pub rolimons: bool,
    pub posted_today: u32,
    pub last_posted: Option<i64>,
}

// ------------------------------------------------- per-account mass ---

/// One account's own [Mass Sender] (account_configs.jsonc "Mass_Sender").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MassOverride {
    pub enabled: bool,
    pub always_receive: Vec<String>,
    pub always_send: Vec<String>,
    /// Config text: "300", "0.02" (2%) or "None".
    pub min_overall: String,
    pub max_overall: String,
    pub resend_after_days: f64,
    pub only_mass_send: bool,
    /// Who gets the trades: "owners", "queue" or "value_range".
    #[serde(default = "owners")]
    pub send_to: String,
    /// Send To = Value Range: config text, a Robux amount or "None".
    #[serde(default = "none_text")]
    pub min_target: String,
    #[serde(default = "none_text")]
    pub max_target: String,
    /// The [Mass Sender] Config File ("configs/x.cfg"), or "" for none.
    #[serde(default)]
    pub config_file: String,
    /// Keep For Mass Trades: only mass trades give the always_send items.
    #[serde(default)]
    pub keep_for_mass: bool,
}

fn owners() -> String {
    "owners".into()
}

fn none_text() -> String {
    "None".into()
}

/// One line of a [Mass Sender] Config File: `[section] key = value`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MassConfigRow {
    pub section: String,
    pub key: String,
    pub value: String,
}

// ------------------------------------------------------------- tester ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TestRequest {
    pub account: u64,
    pub traders: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TestResult {
    pub trader: u64,
    /// Both inventories: each item and whether your item rules let the bot
    /// trade it (green) or filter it out (red).
    #[serde(default)]
    pub mine: Vec<TestItem>,
    #[serde(default)]
    pub theirs: Vec<TestItem>,
    pub trade: Option<TradeDetail>,
    /// Why no trade passed: the bot's full table.
    pub none: Option<String>,
    /// Why no trade passed, in plain words worked out from the inventories.
    #[serde(default)]
    pub advice: Vec<String>,
    /// Setting changes that would let some trades pass ("Relax").
    #[serde(default)]
    pub fixes: Vec<Fix>,
    pub error: Option<String>,
}

/// A config.cfg change that loosens a setting, with why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub section: String,
    pub key: String,
    pub value: String,
    pub why: String,
}

/// One copy in a tester inventory: usable (green) or why your item rules
/// leave it out (red).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TestItem {
    pub item: ItemInfo,
    pub ok: bool,
    pub why: Option<String>,
}

/// Trades to pick from for someone (a counter, or by hand).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OptionsRequest {
    pub account: u64,
    pub trader: u64,
    /// Bot gain keys over the config's inbound ones:
    /// {"Minimum_Overall_Gain": 100.0, "Minimum_Value_Gain": 0.05, ...}
    pub gains: std::collections::BTreeMap<String, Option<f64>>,
    /// Item ids ("1:123") every option must have.
    pub pin_give: Vec<String>,
    pub pin_get: Vec<String>,
    /// For a counter: the trade they sent (item ids), tried first.
    pub original: Option<(Vec<String>, Vec<String>)>,
    /// "trading": start from [Profit]'s gains instead of [Inbounds]'.
    #[serde(default)]
    pub base: Option<String>,
    /// Every gain not in `gains` is off.
    #[serde(default)]
    pub only_gains: bool,
    /// Someone else's user id for "your" side; `account` only loads the
    /// inventories, and these trades can't be sent.
    #[serde(default)]
    pub self_user: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradeOptions {
    pub options: Vec<TradeDetail>,
    /// Why there are none.
    pub none: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SendRequest {
    pub account: u64,
    pub trader: u64,
    pub give: Vec<String>,
    pub get: Vec<String>,
    pub robux: i64,
    /// Send it as a counter to this inbound.
    pub counter_of: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SentTrade {
    pub trade_id: Option<u64>,
}

/// A made-up trade that fits a profit range, with real items.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfitExample {
    pub give: Vec<ItemInfo>,
    pub get: Vec<ItemInfo>,
    /// The range of what you'd get back for `give`, None = no limit.
    pub low: Option<i64>,
    pub high: Option<i64>,
    /// The bot's algorithm price by item id, for items it has worked one out
    /// for (projected_checker.json). Others count at RAP.
    #[serde(default)]
    pub algo: std::collections::HashMap<String, i64>,
    /// Other things to get back that also fit (up to 20). With `pinned_get`:
    /// other things to give instead.
    #[serde(default)]
    pub more: Vec<Vec<ItemInfo>>,
    /// `get` is the items you asked for, and the bot found what to give:
    /// low/high are then the range of what you'd give.
    #[serde(default)]
    pub pinned_get: bool,
}
