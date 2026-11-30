//! How the settings fit together (config.cfg for every account, an
//! account's own changes on top, saved configs to switch between), and an
//! account's own settings (account_configs.jsonc).

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, AccountChanges, AccountSetting, AccountSettings, ConfigRef, CopyConfig, SavedConfig};

use crate::board::local_field;
use crate::editors::Items;
use crate::ui::{load_accounts, AccountChip, People};
use crate::{api, Route, Store};

/// Whose settings the Config page shows: None = every account (config.cfg).
/// Kept by the App, so it survives moving between sections.
#[derive(Clone, Copy)]
pub struct ConfigFor(pub RwSignal<Option<u64>>);

/// Accounts with their own whole config (configs/accounts/ID.cfg).
#[derive(Clone, Copy)]
pub struct OwnConfigs(pub RwSignal<Vec<u64>>);

/// Shows `who`'s settings: its own config in the pages if it has one,
/// else every account's. Refuses while there are unsaved changes.
pub fn pick(store: Store, who: RwSignal<Option<u64>>, own: RwSignal<Vec<u64>>, next: Option<u64>) -> bool {
    if !store.edits.with_untracked(|e| e.is_empty()) {
        store.say("Save or undo your changes first.");
        return false;
    }
    who.set(next);
    let editing = next.filter(|id| own.with_untracked(|o| o.contains(id)));
    if store.editing.get_untracked() != editing {
        store.editing.set(editing);
        store.doc.set(None);
        store.load_config();
    }
    true
}

/// The top of the Config page: how it fits together, and whose settings.
#[component]
pub fn ConfigHeader(
    /// Just whose settings (inside a section); the full map is on the index.
    #[prop(optional)]
    compact: bool,
) -> impl IntoView {
    let store = expect_context::<Store>();
    let who = expect_context::<ConfigFor>().0;
    let own = expect_context::<OwnConfigs>().0;
    let accounts: RwSignal<Vec<Account>> = RwSignal::new(Vec::new());
    let people = People::new();
    load_accounts(accounts, people, |_| {});
    spawn_local(async move {
        if let Ok(list) = api::get::<Vec<u64>>("/api/own-configs").await {
            let _ = own.try_set(list);
        }
    });
    view! {
        <section class="card config-map" class:compact=compact>
            {(!compact).then(|| view! {
            <div class="map-steps">
                <div class="map-step" class:on=move || who.get().is_none()>
                    <span class="map-n">"1"</span>
                    <div><strong>"config.cfg"</strong><p>"Every account's settings. Setup and these pages edit it."</p></div>
                </div>
                <span class="map-arrow" aria-hidden="true">"→"</span>
                <div class="map-step" class:on=move || who.get().is_some()>
                    <span class="map-n">"2"</span>
                    <div><strong>"An account's own config"</strong><p>"A whole config just for it, or only a few changed settings. The rest comes from config.cfg."</p></div>
                </div>
                <span class="map-arrow" aria-hidden="true">"→"</span>
                <div class="map-step">
                    <span class="map-n">"="</span>
                    <div><strong>"What each account uses"</strong><p>"The running bot picks up saved changes on its next round."</p></div>
                </div>
            </div>
            <p class="muted small map-saved">
                "Want to keep a whole setup and switch back later? "
                <a href="#/setup/style" on:click=move |_| store.go(Route::Setup(Some("style".into())))>"Save it in Setup"</a>
                "."
            </p>
            })}
            <div class="config-for">
                <span class="side-title">"Settings for"</span>
                <button class="account-chip" class:on=move || who.get().is_none() on:click=move |_| { pick(store, who, own, None); }>
                    <span class="all-mark">"All"</span><span>"Every account"</span>
                </button>
                {move || accounts.get().into_iter().map(|a| {
                    let id = a.user_id;
                    view! {
                        <AccountChip id=id name=a.username people=people
                            on=move || who.get() == Some(id)
                            pick=move |_| { pick(store, who, own, Some(id)); }>
                            <Show when=move || own.with(|o| o.contains(&id))>
                                <span class="pill counter">"own config"</span>
                            </Show>
                        </AccountChip>
                    }
                }).collect_view()}
            </div>
        </section>
    }
}

/// Adds `item` to the list, or takes it out if it's there.
fn toggle<T: PartialEq + Send + Sync + 'static>(list: RwSignal<Vec<T>>, item: T) {
    list.update(|l| match l.iter().position(|x| *x == item) {
        Some(i) => {
            l.remove(i);
        }
        None => l.push(item),
    });
}

/// Copies one config into others: all of it, or only some sections (a
/// merge). For "make every account trade like this one".
#[component]
pub fn CopyConfigs() -> impl IntoView {
    let store = expect_context::<Store>();
    let own = expect_context::<OwnConfigs>().0;
    let accounts: RwSignal<Vec<Account>> = RwSignal::new(Vec::new());
    let people = People::new();
    load_accounts(accounts, people, |_| {});
    let saved: RwSignal<Vec<SavedConfig>> = RwSignal::new(Vec::new());
    spawn_local(async move {
        if let Ok(list) = api::get::<Vec<SavedConfig>>("/api/myconfigs").await {
            let _ = saved.try_set(list);
        }
    });
    let from = RwSignal::new(ConfigRef::Every);
    let to: RwSignal<Vec<ConfigRef>> = RwSignal::new(Vec::new());
    // Empty = everything
    let sections: RwSignal<Vec<String>> = RwSignal::new(Vec::new());
    let busy = RwSignal::new(false);

    let name_of = move |c: &ConfigRef| match c {
        ConfigRef::Every => "Every account".to_string(),
        ConfigRef::Account(id) => {
            accounts.with(|l| l.iter().find(|a| a.user_id == *id).map(|a| a.username.clone())).unwrap_or(id.to_string())
        }
        ConfigRef::Saved(name) => format!("Saved: {name}"),
    };
    let every_target = move || {
        let mut all = vec![ConfigRef::Every];
        all.extend(accounts.with(|l| l.iter().map(|a| ConfigRef::Account(a.user_id)).collect::<Vec<_>>()));
        all.retain(|c| *c != from.get_untracked());
        all
    };
    let run = move |_| {
        let body =
            CopyConfig { from: from.get_untracked(), to: to.get_untracked(), sections: sections.get_untracked() };
        busy.set(true);
        spawn_local(async move {
            match api::send::<usize>(Method::POST, "/api/configs/copy", Some(&body)).await {
                Ok(n) => {
                    store.say_changed(format!("{n} config(s) changed. The old ones are kept as .backup.cfg."));
                    if let Ok(list) = api::get::<Vec<u64>>("/api/own-configs").await {
                        let _ = own.try_set(list);
                    }
                    store.load_config();
                    let _ = to.try_set(Vec::new());
                }
                Err(e) => store.say(e.message),
            }
            let _ = busy.try_set(false);
        });
    };

    // Every config there is, as chips: pick one (from) or several (to)
    let chip = move |c: ConfigRef, on: Signal<bool>, pick: Callback<()>| {
        let label = name_of(&c);
        let mark = match &c {
            ConfigRef::Account(id) => {
                let id = *id;
                Some(
                    view! { <Show when=move || own.with(|o| o.contains(&id))><span class="pill counter">"own config"</span></Show> },
                )
            }
            _ => None,
        };
        view! {
            <button class="account-chip plain" class:on=move || on.get() on:click=move |_| pick.run(())>
                <span>{label}</span>
                {mark}
            </button>
        }
    };

    view! {
        <section class="card copy-configs">
            <header class="card-head">
                <h2>"Copy or merge configs"</h2>
                <p>"Give other accounts the same settings as one you like. Each changed config is backed up first, and Discord webhooks never move."</p>
            </header>

            <div class="copy-step">
            <p class="side-title">"1. Copy from"</p>
            <div class="account-picker">
                {move || {
                    let mut all = vec![ConfigRef::Every];
                    all.extend(accounts.get().into_iter().map(|a| ConfigRef::Account(a.user_id)));
                    all.extend(saved.get().into_iter().map(|s| ConfigRef::Saved(s.name)));
                    all.into_iter().map(|c| {
                        let (check, set) = (c.clone(), c.clone());
                        chip(c, Signal::derive(move || from.get() == check), Callback::new(move |_| {
                            from.set(set.clone());
                            to.update(|t| t.retain(|x| *x != set));
                        }))
                    }).collect_view()
                }}
            </div>
            </div>

            <div class="copy-step">
            <p class="side-title">"2. Into"</p>
            <div class="account-picker">
                {move || every_target().into_iter().map(|c| {
                    let (check, flip) = (c.clone(), c.clone());
                    chip(c, Signal::derive(move || to.with(|t| t.contains(&check))), Callback::new(move |_| toggle(to, flip.clone())))
                }).collect_view()}
                <button class="btn ghost small" on:click=move |_| to.set(every_target())>"All of them"</button>
            </div>
            <p class="muted small">"An account without its own config gets one."</p>
            </div>

            <div class="copy-step">
            <p class="side-title">"3. What"</p>
            <div class="segmented small">
                <button class:on=move || sections.with(Vec::is_empty) on:click=move |_| sections.set(Vec::new())>"Everything"</button>
                <button class:on=move || !sections.with(Vec::is_empty)
                    on:click=move |_| if sections.with_untracked(Vec::is_empty) { sections.set(vec!["Profit".into()]) }>
                    "Only some sections (merge)"
                </button>
            </div>
            <Show when=move || !sections.with(Vec::is_empty)>
                <div class="tag-row section-picks">
                    {move || store.doc.with(|d| d.as_ref().map(|d| d.sections.iter()
                        .filter(|s| !s.name.eq_ignore_ascii_case("discord"))
                        .map(|s| {
                            let (check, flip) = (s.name.clone(), s.name.clone());
                            view! {
                                <button type="button" class="tag" class:on=move || sections.with(|l| l.contains(&check))
                                    on:click=move |_| toggle(sections, flip.clone())>
                                    {crate::settings::friendly(&s.name)}
                                </button>
                            }
                        }).collect_view()))}
                </div>
            </Show>
            </div>

            <div class="step-nav">
                <span class="muted small">{move || {
                    let what = if sections.with(Vec::is_empty) { "every setting".to_string() } else { format!("{} section(s)", sections.with(Vec::len)) };
                    format!("Copies {what} from {} into {} config(s).", name_of(&from.get()), to.with(Vec::len))
                }}</span>
                <span class="spacer"></span>
                <button class="btn primary" disabled=move || busy.get() || to.with(Vec::is_empty) on:click=run>
                    {move || if busy.get() { "Copying…" } else { "Copy" }}
                </button>
            </div>
        </section>
    }
}

/// One account's own settings: the ones it changes (edit or put back), and
/// every other one it could change, by section.
#[component]
pub fn AccountConfig(user: u64) -> impl IntoView {
    let store = expect_context::<Store>();
    let data: RwSignal<Option<Result<AccountSettings, String>>> = RwSignal::new(None);
    let search = RwSignal::new(String::new());
    // Settings being added (not saved yet)
    let adding: RwSignal<Vec<String>> = RwSignal::new(Vec::new());
    let name = RwSignal::new(String::new());
    spawn_local(async move {
        if let Ok(list) = api::get::<Vec<Account>>("/api/accounts").await {
            if let Some(a) = list.into_iter().find(|a| a.user_id == user) {
                let _ = name.try_set(a.username);
            }
        }
    });
    let load = move || {
        spawn_local(async move {
            let found =
                api::get::<AccountSettings>(&format!("/api/account-settings/{user}")).await.map_err(|e| e.message);
            let _ = data.try_set(Some(found));
        });
    };
    load();
    // Saves one setting (None = back to every account's); Err = why not
    let save = Callback::new(move |(key, value): (String, Option<String>)| {
        let mut body = AccountChanges::default();
        body.set.insert(key.clone(), value.clone());
        spawn_local(async move {
            match api::send::<AccountSettings>(Method::PATCH, &format!("/api/account-settings/{user}"), Some(&body))
                .await
            {
                Ok(found) => {
                    let _ = data.try_set(Some(Ok(found)));
                    let _ = adding.try_update(|a| a.retain(|k| *k != key));
                    let who = name.try_get_untracked().unwrap_or_default();
                    store.say_changed(match value {
                        Some(_) => format!("Saved for {who}."),
                        None => format!("{who} uses every account's setting again."),
                    });
                }
                Err(e) => store.say(e.message),
            }
        });
    });

    view! {
        {move || match data.get() {
            None => view! { <p class="muted">"Loading…"</p> }.into_any(),
            Some(Err(e)) => view! { <div class="notice bad">{e}</div> }.into_any(),
            Some(Ok(all)) => {
                let (own, rest): (Vec<AccountSetting>, Vec<AccountSetting>) =
                    all.settings.into_iter().partition(|s| s.own.is_some() || adding.with(|a| a.contains(&s.key)));
                let words = search.get().to_lowercase();
                let rest: Vec<AccountSetting> = rest
                    .into_iter()
                    .filter(|s| words.is_empty() || s.option.to_lowercase().contains(&words) || s.section.to_lowercase().contains(&words))
                    .collect();
                let mut sections: Vec<(String, Vec<AccountSetting>)> = Vec::new();
                for s in rest {
                    match sections.iter_mut().find(|(n, _)| *n == s.section) {
                        Some((_, list)) => list.push(s),
                        None => sections.push((s.section.clone(), vec![s])),
                    }
                }
                let count = own.iter().filter(|s| s.own.is_some()).count();
                view! {
                    <header class="page-head">
                        <h1>{move || format!("{}'s own settings", name.get())}</h1>
                        <p class="lede">{if count == 0 {
                            "This account uses every account's settings (config.cfg) for everything. Change any below just for it.".to_string()
                        } else {
                            format!(
                                "This account does {} differently. Everything else comes from config.cfg.",
                                if count == 1 { "1 thing".to_string() } else { format!("{count} things") }
                            )
                        }}</p>
                    </header>
                    {all.mass.then(|| view! {
                        <p class="notice">"It also has its own Mass send settings: "
                            <a href="#/mass" on:click=move |_| store.go(Route::Mass)>"Mass send"</a>"."</p>
                    })}
                    {(!own.is_empty()).then(|| view! {
                        <section class="card">
                            <header class="card-head"><h2>"Different for this account"</h2></header>
                            <div class="own-rows">
                                {own.into_iter().map(|s| view! { <OwnRow setting=s save=save cancel=Callback::new(move |k: String| adding.update(|a| a.retain(|x| *x != k)))/> }).collect_view()}
                            </div>
                        </section>
                    })}
                    <section class="card">
                        <header class="card-head"><h2>"Change something just for this account"</h2>
                            <p>"Pick a setting: it starts from every account's value."</p></header>
                        <input type="search" class="own-search" placeholder="Find a setting…" prop:value=move || search.get()
                            on:input=move |ev| search.set(event_target_value(&ev))/>
                        {sections.into_iter().map(|(section, list)| view! {
                            <p class="section-group-label">{section}</p>
                            <div class="pick-rows">
                                {list.into_iter().map(|s| {
                                    let key = s.key.clone();
                                    view! {
                                        <button class="pick-row" on:click=move |_| adding.update(|a| a.push(key.clone()))>
                                            <span>{s.option.clone()}</span>
                                            <span class="muted small">{format!("every account: {}", s.everyone)}</span>
                                            <span class="pick-plus">"Change"</span>
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                        }).collect_view()}
                    </section>
                }.into_any()
            }
        }}
    }
}

/// A setting this account changes (or is about to): every account's value,
/// this account's, and Save / Back to every account's.
#[component]
fn OwnRow(
    setting: AccountSetting,
    save: Callback<(String, Option<String>)>,
    cancel: Callback<String>,
) -> impl IntoView {
    let saved = setting.own.clone();
    let start = saved.clone().unwrap_or_else(|| setting.everyone.clone());
    let (value, field) = local_field(start.clone());
    let key = setting.key.clone();
    let dirty = {
        let saved = saved.clone();
        move || saved.as_deref() != Some(value.get().as_str())
    };
    let is_bool = matches!(setting.everyone.to_lowercase().as_str(), "true" | "false");
    let editor = if setting.items {
        view! { <Items f=field input_id=format!("own-{}", setting.key)/> }.into_any()
    } else if is_bool {
        view! {
            <div class="segmented small">
                {["True", "False"].into_iter().map(|v| view! {
                    <button class:on=move || value.get().eq_ignore_ascii_case(v) on:click=move |_| value.set(v.to_string())>
                        {if v == "True" { "On" } else { "Off" }}
                    </button>
                }).collect_view()}
            </div>
        }.into_any()
    } else if let Some(options) = setting.choices.clone() {
        view! {
            <select prop:value=move || value.get() on:change=move |ev| value.set(event_target_value(&ev))>
                {options.into_iter().map(|o| view! { <option value=o.clone()>{o.clone()}</option> }).collect_view()}
            </select>
        }
        .into_any()
    } else {
        view! {
            <input type="text" class="own-input" prop:value=move || value.get() on:input=move |ev| value.set(event_target_value(&ev))/>
        }.into_any()
    };
    let (save_key, reset_key, cancel_key) = (key.clone(), key.clone(), key);
    let is_saved = saved.is_some();
    view! {
        <div class="own-row" class:new=!is_saved>
            <div class="own-name">
                <strong>{setting.option.clone()}</strong>
                <span class="muted small">{format!("{} · every account: {}", setting.section, setting.everyone)}</span>
            </div>
            <div class="own-edit">{editor}</div>
            <div class="own-actions">
                <button class="btn primary small" disabled=move || !dirty()
                    on:click=move |_| save.run((save_key.clone(), Some(value.get_untracked())))>"Save"</button>
                {if is_saved {
                    view! { <button class="btn ghost small" on:click=move |_| save.run((reset_key.clone(), None))>"Use every account's"</button> }.into_any()
                } else {
                    view! { <button class="btn ghost small" on:click=move |_| cancel.run(cancel_key.clone())>"Cancel"</button> }.into_any()
                }}
            </div>
        </div>
    }
}

/// An account picked on the Config page: its own whole config (the normal
/// pages edit it) or every account's, and switching between the two.
#[component]
pub fn AccountChoice(user: u64) -> impl IntoView {
    let store = expect_context::<Store>();
    let who = expect_context::<ConfigFor>().0;
    let own = expect_context::<OwnConfigs>().0;
    let busy = RwSignal::new(false);
    let confirm = RwSignal::new(false);
    let few = RwSignal::new(false);
    let has_own = move || own.with(|o| o.contains(&user));
    let make = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::send::<shared::ConfigDoc>(Method::POST, &format!("/api/own-configs/{user}"), None::<&()>).await {
                Ok(_) => {
                    own.update(|o| o.push(user));
                    pick(store, who, own, Some(user));
                    store.say_changed("It has its own config now, a copy of every account's to change.");
                }
                Err(e) => store.say(e.message),
            }
            let _ = busy.try_set(false);
        });
    };
    let drop = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::send::<Vec<u64>>(Method::DELETE, &format!("/api/own-configs/{user}"), None::<&()>).await {
                Ok(list) => {
                    own.set(list);
                    store.editing.set(None);
                    store.doc.set(None);
                    store.load_config();
                    store.say_changed(
                        "It uses every account's config again. Its old one is kept as a .removed.cfg file.",
                    );
                }
                Err(e) => store.say(e.message),
            }
            let _ = busy.try_set(false);
            let _ = confirm.try_set(false);
        });
    };
    view! {
        {move || if has_own() {
            view! {
                <div class="notice own-banner">
                    <p><strong>"You're editing this account's own config. "</strong>
                        {format!("It's configs/accounts/{user}.cfg, and only this account uses it. Setup's steps edit it too while it's picked.")}</p>
                    {move || if confirm.get() {
                        view! {
                            <span class="confirm-text">"Go back to every account's config?"</span>
                            <button class="btn danger small" disabled=move || busy.get() on:click=drop>"Yes"</button>
                            <button class="btn ghost small" on:click=move |_| confirm.set(false)>"No"</button>
                        }.into_any()
                    } else {
                        view! { <button class="btn ghost small" on:click=move |_| confirm.set(true)>"Use every account's config instead"</button> }.into_any()
                    }}
                </div>
            }.into_any()
        } else {
            view! {
                <section class="card own-choice">
                    <header class="card-head"><h2>"This account uses every account's config"</h2>
                        <p>"Give it its own to set it up completely differently: it starts as a copy, then every page here edits it (examples and all)."</p></header>
                    <div class="own-choice-actions">
                        <button class="btn primary" disabled=move || busy.get() on:click=make>"Give it its own config"</button>
                        <button class="btn ghost" on:click=move |_| few.update(|f| *f = !*f)>
                            {move || if few.get() { "Hide small changes" } else { "Or change just a few settings" }}
                        </button>
                    </div>
                </section>
                <Show when=move || few.get()>
                    <AccountConfig user=user/>
                </Show>
            }.into_any()
        }}
    }
}
