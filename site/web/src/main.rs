//! The page: Rust compiled to WebAssembly (Leptos).
//!   Accounts, Bot, Stats            what's happening
//!   Trades, Players, Trade ads, Mass send   what the bot did and does
//!   Setup, Config                   the config

mod accounts;
mod ads;
mod api;
mod board;
mod botpage;
mod charts;
mod controls;
mod counter;
mod editors;
mod example;
mod guide;
mod helper;
mod limits;
mod mass;
mod perconfig;
mod players;
mod projecteds;
mod settings;
mod setup;
mod stats;
mod tester;
mod trades;
mod ui;

use std::collections::BTreeMap;

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{ApiError, BotState, BotStatus, Change, ConfigDoc, SaveRequest, Status};

/// Where the page is, kept in the address (#/trades/123) so refresh and the
/// back button work.
#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Home,
    Bot,
    Stats,
    Limits,
    Trades(Option<String>),
    Players,
    Projecteds,
    Ads,
    Mass,
    Helper,
    Tester,
    Setup(Option<String>),
    Settings(Option<String>),
}

impl Route {
    fn from_hash(hash: &str) -> Route {
        let path = hash.trim_start_matches('#').trim_start_matches('/');
        let mut parts = path.splitn(2, '/');
        let rest = |p: Option<&str>| p.filter(|s| !s.is_empty()).map(str::to_string);
        match parts.next() {
            Some("bot") => Route::Bot,
            Some("stats") => Route::Stats,
            Some("limits") => Route::Limits,
            Some("trades") => Route::Trades(rest(parts.next())),
            Some("players") => Route::Players,
            Some("projecteds") => Route::Projecteds,
            Some("ads") => Route::Ads,
            Some("mass") => Route::Mass,
            Some("helper") => Route::Helper,
            Some("tester") => Route::Tester,
            Some("setup") => Route::Setup(rest(parts.next())),
            Some("settings") => Route::Settings(rest(parts.next())),
            _ => Route::Home,
        }
    }

    fn hash(&self) -> String {
        let with = |base: &str, rest: &Option<String>| match rest {
            Some(r) => format!("#/{base}/{r}"),
            None => format!("#/{base}"),
        };
        match self {
            Route::Home => "#/".into(),
            Route::Bot => "#/bot".into(),
            Route::Stats => "#/stats".into(),
            Route::Limits => "#/limits".into(),
            Route::Trades(a) => with("trades", a),
            Route::Players => "#/players".into(),
            Route::Projecteds => "#/projecteds".into(),
            Route::Ads => "#/ads".into(),
            Route::Mass => "#/mass".into(),
            Route::Helper => "#/helper".into(),
            Route::Tester => "#/tester".into(),
            Route::Setup(s) => with("setup", s),
            Route::Settings(s) => with("settings", s),
        }
    }

    /// Which nav item it lights up.
    fn nav(&self) -> &'static str {
        match self {
            Route::Home => "home",
            Route::Bot => "bot",
            Route::Stats => "stats",
            Route::Limits => "limits",
            Route::Trades(_) => "trades",
            Route::Players => "players",
            Route::Projecteds => "projecteds",
            Route::Ads => "ads",
            Route::Mass => "mass",
            Route::Helper => "helper",
            Route::Tester => "tester",
            Route::Setup(_) => "setup",
            Route::Settings(_) => "settings",
        }
    }
}

/// "Trade Partners" -> "trade-partners", for addresses.
pub fn slug(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// (section, setting) -> the new value, for edits not saved yet.
pub type Edits = BTreeMap<(String, String), String>;

#[derive(Clone, PartialEq)]
pub struct Toast {
    pub text: String,
    /// Show "Restart now" (settings changed while the bot runs).
    pub restart: bool,
}

/// Everything the screens share.
#[derive(Clone, Copy)]
pub struct Store {
    pub route: RwSignal<Route>,
    pub status: RwSignal<Option<Status>>,
    pub doc: RwSignal<Option<ConfigDoc>>,
    pub doc_error: RwSignal<Option<String>>,
    pub edits: RwSignal<Edits>,
    pub save_error: RwSignal<Option<ApiError>>,
    pub saving: RwSignal<bool>,
    pub toast: RwSignal<Option<Toast>>,
    pub bot: RwSignal<Option<BotStatus>>,
    pub bot_busy: RwSignal<bool>,
    /// Whose own whole config the pages edit (configs/accounts/ID.cfg);
    /// None = config.cfg, every account's.
    pub editing: RwSignal<Option<u64>>,
}

impl Store {
    pub fn go(&self, route: Route) {
        if window().location().hash().ok().as_deref() != Some(route.hash().as_str()) {
            let _ = window().location().set_hash(&route.hash());
        }
        self.route.set(route);
    }

    fn show(&self, toast: Toast) {
        let seconds = if toast.restart { 12 } else { 5 };
        self.toast.set(Some(toast.clone()));
        let current = self.toast;
        set_timeout(
            move || {
                if current.get_untracked().as_ref() == Some(&toast) {
                    current.set(None);
                }
            },
            std::time::Duration::from_secs(seconds),
        );
    }

    pub fn say(&self, message: impl Into<String>) {
        self.show(Toast { text: message.into(), restart: false });
    }

    pub fn bot_running(&self) -> bool {
        self.bot.with_untracked(|b| matches!(b.as_ref().map(|b| &b.state), Some(BotState::Running { .. })))
    }

    /// After a change the bot only reads when it starts.
    pub fn say_changed(&self, message: impl Into<String>) {
        let running = self.bot_running();
        let text = message.into();
        if running {
            self.show(Toast { text: format!("{text} The running bot picks it up on its next round."), restart: false });
        } else {
            self.say(format!("{text} A running bot picks it up on its next round."));
        }
    }

    pub fn load_config(&self) {
        let store = *self;
        spawn_local(async move {
            let url = match store.editing.get_untracked() {
                Some(account) => format!("/api/config?account={account}"),
                None => "/api/config".to_string(),
            };
            match api::get::<ConfigDoc>(&url).await {
                Ok(doc) => {
                    store.doc.set(Some(doc));
                    store.doc_error.set(None);
                }
                Err(e) => store.doc_error.set(Some(e.message)),
            }
        });
    }

    pub fn load_bot(&self) {
        let bot = self.bot;
        spawn_local(async move {
            if let Ok(status) = api::get::<BotStatus>("/api/bot").await {
                bot.set(Some(status));
            }
        });
    }

    /// "start", "stop" or "restart".
    pub fn bot_do(&self, action: &'static str) {
        let store = *self;
        if store.bot_busy.get_untracked() {
            return;
        }
        store.bot_busy.set(true);
        spawn_local(async move {
            match api::send::<BotStatus>(Method::POST, &format!("/api/bot/{action}"), api::NOTHING).await {
                Ok(status) => {
                    store.bot.set(Some(status));
                    store.say(match action {
                        "start" => "Bot started.",
                        "stop" => "Bot stopped.",
                        _ => "Bot restarted with your settings.",
                    });
                }
                Err(e) => store.say(e.message),
            }
            store.bot_busy.set(false);
        });
    }

    pub fn save(&self) {
        let store = *self;
        let changes: Vec<Change> = store
            .edits
            .get_untracked()
            .into_iter()
            .map(|((section, key), value)| Change { section, key, value })
            .collect();
        if changes.is_empty() || store.saving.get_untracked() {
            return;
        }
        store.saving.set(true);
        store.save_error.set(None);
        let example = use_context::<example::Example>();
        spawn_local(async move {
            let request = SaveRequest { changes };
            let url = match store.editing.get_untracked() {
                Some(account) => format!("/api/config?account={account}"),
                None => "/api/config".to_string(),
            };
            match api::send::<ConfigDoc>(Method::PATCH, &url, Some(&request)).await {
                Ok(doc) => {
                    store.doc.set(Some(doc));
                    store.edits.set(Edits::new());
                    store.say_changed("Saved.");
                    // The example uses saved settings: make a new one
                    if let Some(ex) = example.filter(|e| e.result.get_untracked().is_some()) {
                        ex.run();
                    }
                }
                Err(e) => store.save_error.set(Some(e)),
            }
            store.saving.set(false);
        });
    }
}

#[component]
fn App() -> impl IntoView {
    let store = Store {
        route: RwSignal::new(Route::from_hash(&window().location().hash().unwrap_or_default())),
        status: RwSignal::new(None),
        doc: RwSignal::new(None),
        doc_error: RwSignal::new(None),
        edits: RwSignal::new(Edits::new()),
        save_error: RwSignal::new(None),
        saving: RwSignal::new(false),
        toast: RwSignal::new(None),
        bot: RwSignal::new(None),
        bot_busy: RwSignal::new(false),
        editing: RwSignal::new(None),
    };
    provide_context(store);
    provide_context(settings::Search(RwSignal::new(String::new())));
    provide_context(example::Example::new(store.editing));
    provide_context(controls::ExampleAccount::new());
    provide_context(perconfig::ConfigFor(RwSignal::new(None)));
    provide_context(perconfig::OwnConfigs(RwSignal::new(Vec::new())));

    // Back / forward buttons
    let _ = window_event_listener(leptos::ev::hashchange, move |_| {
        let hash = window().location().hash().unwrap_or_default();
        store.route.set(Route::from_hash(&hash));
    });

    spawn_local(async move {
        if let Ok(status) = api::get::<Status>("/api/status").await {
            store.status.set(Some(status));
        }
    });
    store.load_config();
    store.load_bot();
    let _ = set_interval_with_handle(move || store.load_bot(), std::time::Duration::from_secs(4));

    view! {
        <TopBar/>
        <div class="shell">
            <SideNav/>
            <main class="main">
                {move || match store.route.get() {
                    Route::Home => view! { <accounts::HomePage/> }.into_any(),
                    Route::Bot => view! { <botpage::BotPage/> }.into_any(),
                    Route::Stats => view! { <stats::StatsPage/> }.into_any(),
                    Route::Limits => view! { <limits::LimitsPage/> }.into_any(),
                    Route::Trades(account) => view! { <trades::TradesPage account=account/> }.into_any(),
                    Route::Players => view! { <players::PlayersPage/> }.into_any(),
                    Route::Projecteds => view! { <projecteds::ProjectedsPage/> }.into_any(),
                    Route::Ads => view! { <ads::AdsPage/> }.into_any(),
                    Route::Mass => view! { <mass::MassPage/> }.into_any(),
                    Route::Helper => view! { <helper::HelperPage/> }.into_any(),
                    Route::Tester => view! { <tester::TesterPage/> }.into_any(),
                    Route::Setup(step) => view! { <setup::SetupPage slug=step/> }.into_any(),
                    Route::Settings(slug) => view! { <settings::SettingsPage slug=slug/> }.into_any(),
                }}
            </main>
        </div>
        <SaveBar/>
        <ToastView/>
    }
}

/// The bot's state as a pill: "Running · 2 h", with Start / Stop.
#[component]
pub fn BotPill() -> impl IntoView {
    let store = expect_context::<Store>();
    let state = move || store.bot.get().map(|b| b.state);
    view! {
        <div class="bot-pill">
            {move || match state() {
                Some(BotState::Running { since, .. }) => view! {
                    <a href="#/bot" class="bot-state on" on:click=move |_| store.go(Route::Bot)>
                        <span class="dot"></span>{format!("Running · {}", ui::ago(Some(since)).replace(" ago", ""))}
                    </a>
                    <button class="btn small ghost" disabled=move || store.bot_busy.get()
                        on:click=move |_| store.bot_do("stop")>"Stop"</button>
                }.into_any(),
                Some(BotState::Stopping { .. }) => view! {
                    <span class="bot-state wait"><span class="dot"></span>"Stopping…"</span>
                }.into_any(),
                Some(_) => view! {
                    <a href="#/bot" class="bot-state off" on:click=move |_| store.go(Route::Bot)>
                        <span class="dot"></span>
                        {move || if store.bot.with(|b| b.as_ref().and_then(|b| b.elsewhere).is_some()) {
                            "Running in another window"
                        } else {
                            "Stopped"
                        }}
                    </a>
                    <button class="btn small primary" disabled=move || store.bot_busy.get()
                        on:click=move |_| store.bot_do("start")>"Start"</button>
                }.into_any(),
                None => ().into_any(),
            }}
        </div>
    }
}

#[component]
fn TopBar() -> impl IntoView {
    let store = expect_context::<Store>();
    view! {
        <header class="topbar">
            <a class="brand" href="#/" on:click=move |_| store.go(Route::Home)>
                <span class="brand-mark" aria-hidden="true">
                    <svg viewBox="0 0 24 24"><path d="M7 5v14h5a7 7 0 0 0 0-14z" /></svg>
                </span>
                <span class="brand-name">"Doggo Trade Bot"</span>
            </a>
            <span class="topbar-note">
                {move || store.status.get().map(|s| s.bot_dir)}
            </span>
            <BotPill/>
        </header>
    }
}

#[component]
fn NavItem(name: &'static str, route: Route, label: &'static str, icon: &'static str) -> impl IntoView {
    let store = expect_context::<Store>();
    let href = route.hash();
    let active = move || store.route.with(|r| r.nav() == name);
    view! {
        <a href=href class="nav-item" class:active=active on:click=move |_| store.go(route.clone())>
            <svg viewBox="0 0 24 24" aria-hidden="true" inner_html=icon></svg>
            <span>{label}</span>
        </a>
    }
}

// Icon paths (24px grid, stroked)
const I_USERS: &str = r#"<circle cx="9" cy="8" r="3.2"/><path d="M3.5 19c.6-3.2 2.8-5 5.5-5s4.9 1.8 5.5 5"/><circle cx="17" cy="9" r="2.4"/><path d="M15.5 14.2c2.3.2 4 1.8 4.5 4.8"/>"#;
const I_BOT: &str = r#"<rect x="4" y="8" width="16" height="11" rx="3"/><path d="M12 4v4M9 13h.01M15 13h.01"/>"#;
const I_LIMITS: &str = r#"<circle cx="12" cy="13" r="8"/><path d="M12 9v4l2.5 2.5M9 2h6"/>"#;
const I_STATS: &str = r#"<path d="M5 20V11M12 20V5M19 20v-7"/>"#;
const I_TRADES: &str = r#"<path d="M4 8h13l-3-3M20 16H7l3 3"/>"#;
const I_PLAYERS: &str = r#"<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5"/>"#;
const I_PROJECTED: &str = r#"<path d="M4 18l5-6 4 3 7-9"/><path d="M15 6h5v5"/>"#;
const I_ADS: &str = r#"<path d="M4 10v4h3l6 4V6L7 10H4zM17 9a4 4 0 0 1 0 6"/>"#;
const I_MASS: &str = r#"<path d="M3 12h4M3 6h4M3 18h4M11 12h10l-3-3M18 15l3-3"/>"#;
const I_SETUP: &str =
    r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#;
const I_TEST: &str = r#"<path d="M9 3h6M10 3v6l-5 9a2 2 0 0 0 2 3h10a2 2 0 0 0 2-3l-5-9V3"/><path d="M7.5 14h9"/>"#;
const I_HELPER: &str = r#"<path d="M7 7h11l-3-3M17 17H6l3 3"/><circle cx="12" cy="12" r="1.5"/>"#;
const I_LIST: &str = r#"<path d="M8 6h12M8 12h12M8 18h12"/><circle cx="4" cy="6" r=".8"/><circle cx="4" cy="12" r=".8"/><circle cx="4" cy="18" r=".8"/>"#;

#[component]
fn SideNav() -> impl IntoView {
    view! {
        <nav class="sidenav" aria-label="Pages">
            <NavItem name="home" route=Route::Home label="Accounts" icon=I_USERS/>
            <NavItem name="bot" route=Route::Bot label="Bot" icon=I_BOT/>
            <NavItem name="stats" route=Route::Stats label="Stats" icon=I_STATS/>
            <NavItem name="limits" route=Route::Limits label="Trade limits" icon=I_LIMITS/>
            <p class="nav-group">"Trading"</p>
            <NavItem name="trades" route=Route::Trades(None) label="Trades" icon=I_TRADES/>
            <NavItem name="players" route=Route::Players label="Players" icon=I_PLAYERS/>
            <NavItem name="projecteds" route=Route::Projecteds label="Projecteds" icon=I_PROJECTED/>
            <NavItem name="ads" route=Route::Ads label="Trade ads" icon=I_ADS/>
            <NavItem name="mass" route=Route::Mass label="Mass send" icon=I_MASS/>
            <NavItem name="helper" route=Route::Helper label="Trade helper" icon=I_HELPER/>
            <p class="nav-group">"Settings"</p>
            <NavItem name="settings" route=Route::Settings(None) label="Config" icon=I_LIST/>
            <NavItem name="setup" route=Route::Setup(None) label="Setup" icon=I_SETUP/>
            <NavItem name="tester" route=Route::Tester label="Config tester" icon=I_TEST/>
        </nav>
    }
}

/// "3 changes not saved [Undo all] [Save]", pinned to the bottom while there
/// are any.
#[component]
fn SaveBar() -> impl IntoView {
    let store = expect_context::<Store>();
    let count = move || store.edits.with(|e| e.len());
    let error_section = move || store.save_error.get().and_then(|e| e.section).map(|s| slug(&s));
    view! {
        <Show when=move || { count() > 0 }>
            <div class="savebar" role="region" aria-label="Unsaved changes">
                <div class="savebar-text">
                    <strong>{move || {
                        let n = count();
                        format!("{n} change{} not saved", if n == 1 { "" } else { "s" })
                    }}</strong>
                    {move || store.save_error.get().map(|e| view! {
                        <span class="savebar-error">
                            {e.message}
                            {error_section().map(|s| view! {
                                <a href="#" on:click=move |ev| {
                                    ev.prevent_default();
                                    store.go(Route::Settings(Some(s.clone())));
                                }>" Show me"</a>
                            })}
                        </span>
                    })}
                </div>
                <button class="btn ghost" on:click=move |_| {
                    store.edits.set(Edits::new());
                    store.save_error.set(None);
                }>"Undo all"</button>
                <button class="btn primary" disabled=move || store.saving.get() on:click=move |_| store.save()>
                    {move || if store.saving.get() { "Saving…" } else { "Save" }}
                </button>
            </div>
        </Show>
    }
}

#[component]
fn ToastView() -> impl IntoView {
    let store = expect_context::<Store>();
    view! {
        {move || store.toast.get().map(|t| view! {
            <div class="toast" role="status">
                <span>{t.text}</span>
                {t.restart.then(|| view! {
                    <button class="btn small" on:click=move |_| {
                        store.toast.set(None);
                        store.bot_do("restart");
                    }>"Restart now"</button>
                })}
            </div>
        })}
    }
}

fn main() {
    console_error_panic_hook::set_once();
    if let Some(boot) = document().get_element_by_id("boot") {
        boot.remove();
    }
    leptos::mount::mount_to_body(App);
}
