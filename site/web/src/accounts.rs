//! Home: your accounts as cards (avatar, value, this week's trades), turning
//! them on and off, and adding new ones.

use std::collections::HashMap;

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, BrowserLogin, NewAccount, Profile, TradeStats};

use crate::editors::format_value;
use crate::{api, Route, Store};

#[component]
pub fn HomePage() -> impl IntoView {
    let store = expect_context::<Store>();
    let accounts: RwSignal<Option<Vec<Account>>> = RwSignal::new(None);
    let profiles: RwSignal<HashMap<u64, Profile>> = RwSignal::new(HashMap::new());
    let error = RwSignal::new(None::<String>);
    let adding = RwSignal::new(false);

    let load_profiles = move |list: &[Account]| {
        let ids: Vec<String> = list.iter().map(|a| a.user_id.to_string()).collect();
        if ids.is_empty() {
            return;
        }
        spawn_local(async move {
            if let Ok(found) = api::get::<Vec<Profile>>(&format!("/api/profiles?ids={}", ids.join(","))).await {
                let _ = profiles.try_update(|p| p.extend(found.into_iter().map(|x| (x.user_id, x))));
            }
        });
    };

    // Each account's profit settings, from the config files (no Roblox)
    let gains: RwSignal<HashMap<u64, shared::AccountGains>> = RwSignal::new(HashMap::new());
    spawn_local(async move {
        if let Ok(list) = api::get::<Vec<shared::AccountGains>>("/api/account-gains").await {
            let _ = gains.try_set(list.into_iter().map(|g| (g.user_id, g)).collect());
        }
    });
    // Projected items and who owns them (reads every inventory, so it's slow)
    let projecteds: RwSignal<Option<shared::Projecteds>> = RwSignal::new(None);
    spawn_local(async move {
        if let Ok(found) = api::get::<shared::Projecteds>("/api/projecteds").await {
            let _ = projecteds.try_set(Some(found));
        }
    });
    spawn_local(async move {
        match api::get::<Vec<Account>>("/api/accounts").await {
            Ok(list) => {
                load_profiles(&list);
                let _ = accounts.try_set(Some(list));
            }
            Err(e) => {
                let _ = error.try_set(Some(e.message));
            }
        }
    });

    let week = move || {
        accounts.with(|a| {
            a.iter().flatten().fold(TradeStats::default(), |mut t, x| {
                t.sent += x.week.sent;
                t.accepted += x.week.accepted;
                t.profit += x.week.profit;
                t.incoming += x.week.incoming;
                t
            })
        })
    };

    view! {
        <div class="page wide">
            <header class="home-head">
                <div>
                    <h1>"Accounts"</h1>
                    <p class="lede">{move || {
                        let t = week();
                        let incoming = match t.incoming {
                            0 => String::new(),
                            n => format!("{n} incoming accepted, "),
                        };
                        if t.sent == 0 && t.incoming == 0 {
                            "No trades sent this week yet.".to_string()
                        } else {
                            format!(
                                "This week: {} trades sent, {} accepted, {incoming}{} overall value made.",
                                t.sent, t.accepted, crate::ui::signed(t.profit)
                            )
                        }
                    }}</p>
                </div>
                <button class="btn primary" on:click=move |_| adding.set(true)>
                    <span class="plus" aria-hidden="true"></span>"Add account"
                </button>
            </header>

            {move || store.doc_error.get().map(|_| view! {
                <div class="banner">
                    <div>
                        <strong>"No settings yet"</strong>
                        <p>"Pick a style to get the bot ready to trade."</p>
                    </div>
                    <button class="btn primary" on:click=move |_| store.go(Route::Setup(None))>"Set up"</button>
                </div>
            })}
            {move || error.get().map(|e| view! { <div class="notice bad">{e}</div> })}

            {move || match accounts.get() {
                None => view! { <div class="account-grid"><div class="account-card skeleton"></div></div> }.into_any(),
                Some(list) if list.is_empty() => view! {
                    <button class="empty-card" on:click=move |_| adding.set(true)>
                        <span class="plus big" aria-hidden="true"></span>
                        <strong>"Add your first account"</strong>
                        <span>"The bot trades on the Roblox accounts you add here."</span>
                    </button>
                }.into_any(),
                Some(list) => view! {
                    <div class="account-grid">
                        {list.into_iter().map(|account| view! {
                            <AccountCard account=account accounts=accounts profiles=profiles error=error gains=gains projecteds=projecteds/>
                        }).collect_view()}
                    </div>
                }.into_any(),
            }}

            <Show when=move || adding.get()>
                <AddAccount accounts=accounts adding=adding on_added=Callback::new(move |a: Account| {
                    load_profiles(std::slice::from_ref(&a));
                })/>
            </Show>
        </div>
    }
}

#[component]
fn AccountCard(
    account: Account,
    accounts: RwSignal<Option<Vec<Account>>>,
    profiles: RwSignal<HashMap<u64, Profile>>,
    error: RwSignal<Option<String>>,
    gains: RwSignal<HashMap<u64, shared::AccountGains>>,
    projecteds: RwSignal<Option<shared::Projecteds>>,
) -> impl IntoView {
    let confirming = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let id = account.user_id;
    let name = account.username.clone();
    let profile = move || profiles.with(|p| p.get(&id).cloned()).unwrap_or_default();

    let run = move |method: Method, url: String| {
        busy.set(true);
        spawn_local(async move {
            match api::send::<Vec<Account>>(method, &url, api::NOTHING).await {
                Ok(list) => {
                    let _ = error.try_set(None);
                    let _ = accounts.try_set(Some(list));
                }
                Err(e) => {
                    let _ = error.try_set(Some(e.message));
                }
            }
            let _ = busy.try_set(false);
        });
    };

    let status = match (&account.paused, account.enabled) {
        (_, false) => view! { <span class="pill off">"Off"</span> }.into_any(),
        (Some(p), true) => view! {
            <span class="pill wait">{format!("Paused till {}", p.until)}</span>
            <span class="pause-why">{p.reason.clone()}</span>
        }
        .into_any(),
        (None, true) => view! { <span class="pill on">"Trading"</span> }.into_any(),
    };
    let w = account.week.clone();
    let rate = account.all_time.accept_rate();
    let all_profit = account.all_time.profit;
    let initial = name.chars().next().unwrap_or('?').to_ascii_uppercase().to_string();
    let enabled = account.enabled;

    view! {
        <article class="account-card" class:disabled=!enabled>
            <div class="account-top">
                <a class="avatar-link" href=format!("https://www.rolimons.com/player/{id}")
                    target="_blank" rel="noopener" title="Open on Rolimons">
                    {move || match profile().avatar {
                        Some(url) => view! { <img class="avatar" src=url alt=""/> }.into_any(),
                        None => view! { <span class="avatar blank">{initial.clone()}</span> }.into_any(),
                    }}
                </a>
                <div class="account-id">
                    <strong class="account-name">{name.clone()}</strong>
                    <div class="pills">
                        {status}
                        {(!account.has_two_factor).then(|| view! {
                            <span class="pill bad" title="It's needed to confirm trades">"No 2FA key"</span>
                        })}
                    </div>
                </div>
            </div>

            <dl class="worth">
                <div><dt>"Value"</dt><dd>{move || profile().value.map(format_value).unwrap_or_else(|| "–".into())}</dd></div>
                <div><dt>"RAP"</dt><dd>{move || profile().rap.map(format_value).unwrap_or_else(|| "–".into())}</dd></div>
            </dl>

            <div class="week">
                <p class="week-title">"This week"</p>
                <div class="week-stats">
                    <span><b>{w.sent}</b>"sent"</span>
                    <span class="good"><b>{w.accepted}</b>"accepted"</span>
                    <span><b>{w.countered}</b>"countered"</span>
                    <span><b>{w.declined}</b>"declined"</span>
                </div>
                <Bar stats=w.clone()/>
                <p class="made">
                    <span>"Value made"</span>
                    <b class:up={w.profit > 0} class:down={w.profit < 0}>{crate::ui::signed(w.profit)}</b>
                    <span class="muted">{format!(
                        "this week{} · {} all time",
                        if w.incoming > 0 { format!(" incl. {} incoming", w.incoming) } else { String::new() },
                        crate::ui::signed(all_profit)
                    )}</span>
                </p>
                <p class="rate">{match rate {
                    Some(r) => format!("{:.1}% accepted, all time", r * 100.0),
                    None => "No answers yet".to_string(),
                }}</p>
            </div>

            <OwnedProjecteds id=id projecteds=projecteds/>
            <ConfigOverview id=id gains=gains/>

            <footer class="account-foot">
                {move || if confirming.get() {
                    view! {
                        <span class="confirm-text">"Remove it?"</span>
                        <button class="btn danger small" disabled=move || busy.get()
                            on:click=move |_| run(Method::DELETE, format!("/api/accounts/{id}"))>"Remove"</button>
                        <button class="btn ghost small" on:click=move |_| confirming.set(false)>"Keep"</button>
                    }.into_any()
                } else {
                    view! {
                        <div class="trade-switch">
                            <button type="button" role="switch" class="toggle" class:on=enabled
                                aria-checked=enabled.to_string() aria-label="Trading on this account"
                                disabled=move || busy.get()
                                on:click=move |_| run(Method::POST, format!("/api/accounts/{id}/toggle"))>
                                <span class="toggle-knob"></span>
                            </button>
                            <span>{if enabled { "Trading on" } else { "Trading off" }}</span>
                        </div>
                        <button class="btn ghost small" on:click=move |_| confirming.set(true)>"Remove"</button>
                    }.into_any()
                }}
            </footer>
        </article>
    }
}

/// Where this week's trades ended up, as one bar.
#[component]
fn Bar(stats: TradeStats) -> impl IntoView {
    let total = stats.sent.max(1) as f64;
    let waiting = stats.sent.saturating_sub(stats.accepted + stats.declined + stats.countered + stats.expired);
    let part = |n: u32| format!("width: {:.2}%", n as f64 / total * 100.0);
    view! {
        <div class="bar" aria-hidden="true">
            <span class="bar-accepted" style=part(stats.accepted)></span>
            <span class="bar-countered" style=part(stats.countered)></span>
            <span class="bar-declined" style=part(stats.declined + stats.expired)></span>
            <span class="bar-waiting" style=part(waiting)></span>
        </div>
    }
}

#[component]
fn AddAccount(
    accounts: RwSignal<Option<Vec<Account>>>,
    adding: RwSignal<bool>,
    on_added: Callback<Account>,
) -> impl IntoView {
    let store = expect_context::<Store>();
    let secret = RwSignal::new(String::new());
    let cookie = RwSignal::new(String::new());
    // Which way it's being added, while waiting: "browser" or "cookie"
    let checking = RwSignal::new(None::<&'static str>);
    let problem = RwSignal::new(None::<String>);

    // Both ways end the same: the account is added, or a problem shows
    let add = move |how: &'static str| {
        if checking.get_untracked().is_some() {
            return;
        }
        checking.set(Some(how));
        problem.set(None);
        let two_factor_secret = secret.get_untracked();
        let cookie = cookie.get_untracked();
        spawn_local(async move {
            let result = if how == "browser" {
                let body = BrowserLogin { two_factor_secret };
                api::send::<Account>(Method::POST, "/api/accounts/browser", Some(&body)).await
            } else {
                let body = NewAccount { cookie, two_factor_secret };
                api::send::<Account>(Method::POST, "/api/accounts", Some(&body)).await
            };
            match result {
                Ok(added) => {
                    let _ = accounts.try_update(|list| list.get_or_insert_with(Vec::new).push(added.clone()));
                    on_added.run(added.clone());
                    store.say_changed(format!("{} added.", added.username));
                    let _ = adding.try_set(false);
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
            let _ = checking.try_set(None);
        });
    };
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        add("browser");
    };
    let close = move |_| adding.set(false);
    let no_secret = move || secret.with(|s| s.trim().is_empty());

    view! {
        <div class="modal-back" on:click=close></div>
        <form class="modal" role="dialog" aria-modal="true" aria-labelledby="add-title" on:submit=submit>
            <header class="modal-head">
                <h2 id="add-title">"Add account"</h2>
                <button type="button" class="icon-btn" aria-label="Close" on:click=close>
                    <span class="x" aria-hidden="true"></span>
                </button>
            </header>

            <ol class="add-steps">
                <li>"Paste the account's 2FA key."</li>
                <li>"Click Log in. Firefox opens on the Roblox login page."</li>
                <li>"Log in there. The bot types the 2FA code and adds the account."</li>
            </ol>

            <label class="modal-field">
                <span class="field-label">"2FA key"</span>
                <input type="text" autocomplete="off" spellcheck="false" placeholder="JBSW Y3DP EHPK 3PXP"
                    prop:value=move || secret.get()
                    on:input=move |ev| secret.set(event_target_value(&ev))/>
            </label>
            <details class="how">
                <summary>"Where do I find it?"</summary>
                <p>
                    "On Roblox: Settings, Security, turn on Authenticator App. When it shows the QR code, "
                    "click “Can't scan it?” and copy the key. Add it to your authenticator app too."
                </p>
            </details>

            <Show when=move || checking.get() == Some("browser")>
                <div class="notice" role="status">
                    "Firefox is open on this computer. Log into Roblox there (up to 10 minutes)."
                </div>
            </Show>
            {move || problem.get().map(|p| view! { <div class="notice bad" role="alert">{p}</div> })}

            <footer class="modal-foot">
                <button type="button" class="btn ghost" on:click=close>"Cancel"</button>
                <button type="submit" class="btn primary" disabled=move || checking.get().is_some() || no_secret()>
                    {move || if checking.get() == Some("browser") { "Waiting for you to log in…" } else { "Log in" }}
                </button>
            </footer>

            <details class="how paste-cookie">
                <summary>"No Firefox? Paste the cookie instead"</summary>
                <label class="modal-field">
                    <span class="field-label">"Cookie"</span>
                    <textarea rows="3" spellcheck="false" autocomplete="off" placeholder=".ROBLOSECURITY value"
                        prop:value=move || cookie.get()
                        on:input=move |ev| cookie.set(event_target_value(&ev))></textarea>
                </label>
                <p>
                    "Log into roblox.com, press F12, open Application (Chrome) or Storage (Firefox), then "
                    "Cookies, roblox.com, and copy the value of .ROBLOSECURITY."
                </p>
                <p class="careful">"Anyone with this cookie is logged in as you. Only paste it here."</p>
                <div class="modal-foot">
                    <button type="button" class="btn"
                        disabled=move || checking.get().is_some() || no_secret() || cookie.with(|c| c.trim().is_empty())
                        on:click=move |_| add("cookie")>
                        {move || if checking.get() == Some("cookie") { "Checking with Roblox…" } else { "Add with cookie" }}
                    </button>
                </div>
            </details>
        </form>
    }
}

/// The projected items this account owns, if any.
#[component]
fn OwnedProjecteds(id: u64, projecteds: RwSignal<Option<shared::Projecteds>>) -> impl IntoView {
    let store = expect_context::<Store>();
    view! {
        <div class="owned-projecteds">
            <div class="config-overview-head">
                <p class="week-title">"Projecteds"</p>
                <a class="muted small" href="#/projecteds" on:click=move |_| store.go(Route::Projecteds)>"All projecteds ›"</a>
            </div>
            {move || projecteds.with(|p| match p {
                None => view! { <p class="muted small">"Checking…"</p> }.into_any(),
                Some(p) if p.unread.contains(&id) => view! { <p class="muted small">"Couldn't read its inventory."</p> }.into_any(),
                Some(p) => {
                    let owned: Vec<_> = p.items.iter().filter_map(|i| {
                        let copies = i.owners.iter().find(|o| o.user_id == id)?.copies;
                        Some((i.item.clone(), copies))
                    }).collect();
                    if owned.is_empty() {
                        view! { <p class="muted small">"None"</p> }.into_any()
                    } else {
                        view! {
                            <ul class="owned-projected-list">
                                {owned.into_iter().map(|(item, copies)| view! {
                                    <li>
                                        <crate::editors::Thumb url=item.thumb.clone()/>
                                        <span class="item-tile-name">{item.name.clone()}</span>
                                        {(copies > 1).then(|| view! { <span class="muted small">{format!("×{copies}")}</span> })}
                                        <span class="muted small">{format_value(item.rap)}" RAP"</span>
                                    </li>
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
            })}
        </div>
    }
}

/// Config text as a profit: "0.08" -> "8%", "100" -> "+100", "None" -> None.
fn profit_text(text: &str) -> Option<String> {
    let n: f64 = text.trim().replace(',', "").parse().ok()?;
    Some(if n != 0.0 && n.abs() < 1.0 {
        format!("{:+}%", (n * 1000.0).round() / 10.0)
    } else {
        crate::ui::signed(n.round() as i64)
    })
}

/// What this account's config asks each trade to win, where that comes
/// from, and a button to its settings on the Config page.
#[component]
fn ConfigOverview(id: u64, gains: RwSignal<HashMap<u64, shared::AccountGains>>) -> impl IntoView {
    let store = expect_context::<Store>();
    let who = expect_context::<crate::perconfig::ConfigFor>().0;
    let own = expect_context::<crate::perconfig::OwnConfigs>().0;
    let open = move |_| {
        // Know which accounts have their own config before picking
        if let Some(g) = gains.with_untracked(|g| g.get(&id).cloned()) {
            own.update(|o| {
                o.retain(|x| *x != id);
                if g.own_config {
                    o.push(id);
                }
            });
        }
        if crate::perconfig::pick(store, who, own, Some(id)) {
            store.go(Route::Settings(None));
        }
    };
    view! {
        <div class="config-overview">
            <div class="config-overview-head">
                <p class="week-title">"Config"</p>
                {move || gains.with(|g| g.get(&id).map(|g| {
                    let source = if g.own_config { "Its own config" } else { "Every account's config" };
                    let extra = if g.changed > 0 { format!(" + {} changed", g.changed) } else { Default::default() };
                    view! { <span class="muted small">{format!("{source}{extra}")}</span> }
                }))}
            </div>
            {move || gains.with(|g| g.get(&id).map(|g| view! {
                <dl class="gain-list">
                    {g.gains.iter().map(|(name, min, max)| {
                        let range = match (profit_text(min), profit_text(max)) {
                            (Some(a), Some(b)) => format!("{a} to {b}"),
                            (Some(a), None) => format!("{a} or more"),
                            (None, Some(b)) => format!("up to {b}"),
                            (None, None) => "any".into(),
                        };
                        let off = range == "any";
                        view! { <div class:off=off><dt>{name.clone()}</dt><dd>{range}</dd></div> }
                    }).collect_view()}
                </dl>
            }))}
            <button class="btn small" on:click=open>"Config"</button>
        </div>
    }
}
