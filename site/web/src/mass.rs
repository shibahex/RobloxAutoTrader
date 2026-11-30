//! Mass send: trades that give the items you pick, sent to the owners of the
//! items you want, the normal trader queue or the owners of every valued
//! item in a value range. Set up on a board like Trade ads. For everyone
//! (config.cfg [Mass Sender]) or one account (its own settings in
//! account_configs.jsonc). Mass trades can use their own config file
//! (configs/mass/), read over config.cfg.

use std::collections::HashMap;

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, ConfigDoc, Kind, MassConfigRow, MassOverride, MassStatus};

use crate::board::{know, local_field, Board, Infos, Picker};
use crate::controls::{profit_amount, Amount, Choice, Profit, Toggle};
use crate::editors::{is_none, join_list, split_list, Editor, Field};
use crate::guide::Opt;
use crate::setup::value_of;
use crate::ui::{load_accounts, num, signed, AccountChip, People};
use crate::{api, Store};

/// The settings the form edits: config.cfg's or one account's own.
#[derive(Clone, Copy)]
struct MassFields {
    enabled: Field,
    want: Field,
    give: Field,
    min: Field,
    max: Field,
    resend: Field,
    only: Field,
    /// Send To: "Owners", "Queue" or "Value Range"
    send_to: Field,
    min_target: Field,
    max_target: Field,
    /// Config File: "configs/mass/x.cfg", or "None"
    config_file: Field,
    /// Keep For Mass Trades
    keep: Field,
}

fn is_true(f: &Field) -> bool {
    f.value.get_untracked().trim().eq_ignore_ascii_case("true")
}

const SEND_TO: &[Opt] = &[
    Opt {
        value: "Owners",
        label: "Owners of items you want",
        hint: "Everyone who owns an item in You want gets a trade asking for it, before normal trading.",
    },
    Opt {
        value: "Queue",
        label: "The trader queue",
        hint:
            "Everyone the bot finds for normal trading. They get the mass trade first, a normal one if it doesn't pass.",
    },
    Opt {
        value: "Value Range",
        label: "Owners in a value range",
        hint: "Owners of every valued item worth between the two amounts below, most valuable first.",
    },
];

/// Send To as the bot keeps it: "owners", "queue" or "value_range".
fn mode(send_to: &str) -> &'static str {
    match send_to.trim().to_lowercase().replace('_', " ").as_str() {
        "queue" => "queue",
        "value range" => "value_range",
        _ => "owners",
    }
}

/// Send To as config.cfg writes it.
fn shown_mode(send_to: &str) -> String {
    match mode(send_to) {
        "queue" => "Queue",
        "value_range" => "Value Range",
        _ => "Owners",
    }
    .into()
}

/// Why these settings can't be turned on yet, if they can't.
fn missing(f: &MassFields) -> Option<&'static str> {
    match mode(&f.send_to.value.get()) {
        "owners" if split_list(&f.want.value.get()).is_empty() => {
            Some("Add an item to You want, or pick who to send to.")
        }
        "queue" if split_list(&f.give.value.get()).is_empty() => {
            Some("Sending to the trader queue needs an item in You give.")
        }
        "value_range" if is_none(&f.min_target.value.get()) && is_none(&f.max_target.value.get()) => {
            Some("Set the lowest or highest value of the items to target.")
        }
        _ => None,
    }
}

#[component]
pub fn MassPage() -> impl IntoView {
    let store = expect_context::<Store>();
    let accounts: RwSignal<Vec<Account>> = RwSignal::new(Vec::new());
    let overrides: RwSignal<HashMap<u64, MassOverride>> = RwSignal::new(HashMap::new());
    let who = RwSignal::new(None::<u64>);
    let people = People::new();
    let status: RwSignal<Option<MassStatus>> = RwSignal::new(None);
    let infos: Infos = RwSignal::new(HashMap::new());

    let load_overrides = move || {
        spawn_local(async move {
            if let Ok(list) = api::get::<Vec<(u64, MassOverride)>>("/api/mass/accounts").await {
                let _ = overrides.try_set(list.into_iter().collect());
            }
        });
    };
    load_overrides();
    load_accounts(accounts, people, |_| {});
    spawn_local(async move {
        if let Ok(found) = api::get::<MassStatus>("/api/mass").await {
            let _ = status.try_set(Some(found));
        }
    });

    view! {
        <div class="page wide mass">
            <header class="page-head">
                <h1>"Mass send"</h1>
                <p class="lede">
                    "Send trades that give the items you pick: to everyone who owns an item you want, to the "
                    "traders the bot finds anyway, or to the owners of every item in a value range. Mass trades "
                    "can use their own config."
                </p>
            </header>

            <div class="who-row">
                <span class="who-label">"Settings for"</span>
                <div class="account-picker">
                    <button class="account-chip everyone" class:on=move || who.get().is_none() on:click=move |_| who.set(None)>
                        <span class="face blank" style="--size: 28px">"All"</span><span>"Every account"</span>
                    </button>
                    {move || accounts.get().into_iter().map(|a| {
                        let id = a.user_id;
                        let own = move || overrides.with(|o| o.contains_key(&id));
                        view! {
                            <AccountChip id=id name=a.username people=people
                                on=move || who.get() == Some(id)
                                pick=move |_| who.set(Some(id))>
                                <Show when=own><span class="own-dot" title="Has its own settings"></span></Show>
                            </AccountChip>
                        }
                    }).collect_view()}
                </div>
            </div>

            {move || {
                let target = who.get();
                store.doc.with(|doc| {
                    let Some(doc) = doc else { return view! { <p class="muted">"Loading…"</p> }.into_any() };
                    let shared_fields = (|| Some(MassFields {
                        enabled: value_of(doc, ("Mass Sender", "Enabled"))?,
                        want: value_of(doc, ("Mass Sender", "Always Receive"))?,
                        give: value_of(doc, ("Mass Sender", "Always Send"))?,
                        min: value_of(doc, ("Mass Sender", "Min Overall Profit"))?,
                        max: value_of(doc, ("Mass Sender", "Max Overall Profit"))?,
                        resend: value_of(doc, ("Mass Sender", "Resend After Days"))?,
                        only: value_of(doc, ("Mass Sender", "Only Mass Send"))?,
                        send_to: value_of(doc, ("Mass Sender", "Send To"))?,
                        min_target: value_of(doc, ("Mass Sender", "Min Target Value"))?,
                        max_target: value_of(doc, ("Mass Sender", "Max Target Value"))?,
                        config_file: value_of(doc, ("Mass Sender", "Config File"))?,
                        keep: value_of(doc, ("Mass Sender", "Keep For Mass Trades"))?,
                    }))();
                    let Some(shared_fields) = shared_fields else {
                        return view! { <div class="notice">"This config's [Mass Sender] section is missing some lines (Send To, Min/Max Target Value, Config File, Keep For Mass Trades or its profit lines). Copy them from config.default.cfg, or pick a style in Setup."</div> }.into_any();
                    };
                    match target {
                        None => view! {
                            <MassForm fields=shared_fields infos=infos status=status account=None/>
                            <div class="step-nav">
                                <span class="muted small">"Accounts with their own settings (dot) use those instead."</span>
                                <span class="spacer"></span>
                                {move || missing(&shared_fields).map(|why| view! { <span class="muted small">{why}</span> })}
                                <button class="btn primary big" disabled=move || missing(&shared_fields).is_some()
                                    on:click=move |_| { shared_fields.enabled.set.run("True".into()); store.save(); }>
                                    {move || if shared_fields.enabled.value.get().trim().eq_ignore_ascii_case("true") { "Save" } else { "Turn on and save" }}
                                </button>
                            </div>
                        }.into_any(),
                        Some(id) => {
                            let start = overrides.with_untracked(|o| o.get(&id).cloned());
                            view! { <AccountMass id=id start=start shared=shared_fields infos=infos status=status reload=Callback::new(move |_| load_overrides())/> }.into_any()
                        }
                    }
                })
            }}
        </div>
    }
}

/// One account's own settings: starts from its saved ones, or from
/// everyone's, and saves to account_configs.jsonc.
#[component]
fn AccountMass(
    id: u64,
    start: Option<MassOverride>,
    shared: MassFields,
    infos: Infos,
    status: RwSignal<Option<MassStatus>>,
    reload: Callback<()>,
) -> impl IntoView {
    let store = expect_context::<Store>();
    let has_own = start.is_some();
    let text = |f: &Field| f.value.get_untracked();
    let tf = |b: bool| if b { "True".to_string() } else { "False".to_string() };
    let fields = match &start {
        Some(m) => MassFields {
            enabled: local_field(tf(m.enabled)).1,
            want: local_field(join_list(&m.always_receive)).1,
            give: local_field(join_list(&m.always_send)).1,
            min: local_field(m.min_overall.clone()).1,
            max: local_field(m.max_overall.clone()).1,
            resend: local_field(format!("{}", m.resend_after_days)).1,
            only: local_field(tf(m.only_mass_send)).1,
            send_to: local_field(shown_mode(&m.send_to)).1,
            min_target: local_field(m.min_target.clone()).1,
            max_target: local_field(m.max_target.clone()).1,
            config_file: local_field(if m.config_file.is_empty() { "None".to_string() } else { m.config_file.clone() })
                .1,
            keep: local_field(tf(m.keep_for_mass)).1,
        },
        None => MassFields {
            enabled: local_field(text(&shared.enabled)).1,
            want: local_field(text(&shared.want)).1,
            give: local_field(text(&shared.give)).1,
            min: local_field(text(&shared.min)).1,
            max: local_field(text(&shared.max)).1,
            resend: local_field(text(&shared.resend)).1,
            only: local_field(text(&shared.only)).1,
            send_to: local_field(shown_mode(&text(&shared.send_to))).1,
            min_target: local_field(text(&shared.min_target)).1,
            max_target: local_field(text(&shared.max_target)).1,
            config_file: local_field(text(&shared.config_file)).1,
            keep: local_field(text(&shared.keep)).1,
        },
    };
    let saving = RwSignal::new(false);
    let problem = RwSignal::new(None::<String>);
    let save = move |_| {
        let body = MassOverride {
            enabled: is_true(&fields.enabled),
            always_receive: split_list(&fields.want.value.get_untracked()),
            always_send: split_list(&fields.give.value.get_untracked()),
            min_overall: fields.min.value.get_untracked(),
            max_overall: fields.max.value.get_untracked(),
            resend_after_days: fields.resend.value.get_untracked().trim().parse().unwrap_or(7.0),
            only_mass_send: is_true(&fields.only),
            send_to: mode(&fields.send_to.value.get_untracked()).to_string(),
            min_target: fields.min_target.value.get_untracked(),
            max_target: fields.max_target.value.get_untracked(),
            config_file: {
                let file = fields.config_file.value.get_untracked();
                if is_none(&file) {
                    String::new()
                } else {
                    file.trim().to_string()
                }
            },
            keep_for_mass: is_true(&fields.keep),
        };
        saving.set(true);
        problem.set(None);
        spawn_local(async move {
            match api::send::<()>(Method::PUT, &format!("/api/mass/accounts/{id}"), Some(&body)).await {
                Ok(()) => {
                    store.say_changed("Saved for this account.");
                    reload.run(());
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
            let _ = saving.try_set(false);
        });
    };
    let reset = move |_| {
        spawn_local(async move {
            match api::send::<()>(Method::DELETE, &format!("/api/mass/accounts/{id}"), api::NOTHING).await {
                Ok(()) => {
                    store.say_changed("This account uses everyone's settings again.");
                    reload.run(());
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
        });
    };
    view! {
        <p class="notice small-notice">{if has_own {
            "This account has its own mass send settings."
        } else {
            "This account uses everyone's settings. Change anything here and save to give it its own."
        }}</p>
        <MassForm fields=fields infos=infos status=status account=Some(id)/>
        {move || problem.get().map(|p| view! { <div class="notice bad">{p}</div> })}
        <div class="step-nav">
            {has_own.then(|| view! { <button class="btn ghost" on:click=reset>"Use everyone's settings"</button> })}
            <span class="spacer"></span>
            <button class="btn primary big" disabled=move || saving.get() on:click=save>
                {move || if saving.get() { "Saving…" } else { "Save for this account" }}
            </button>
        </div>
    }
}

#[component]
fn MassForm(
    fields: MassFields,
    infos: Infos,
    status: RwSignal<Option<MassStatus>>,
    account: Option<u64>,
) -> impl IntoView {
    let on = move || fields.enabled.value.get().trim().eq_ignore_ascii_case("true");
    let picker_account = RwSignal::new(account);
    Effect::new(move |_| {
        know(
            infos,
            split_list(&fields.want.value.get()).into_iter().chain(split_list(&fields.give.value.get())).collect(),
        );
    });
    view! {
        <section class="card mass-status" class:on=on>
            <div class="mass-switch">
                <Toggle f=fields.enabled/>
                <div>
                    <h2>{move || if on() { "Mass sending is on" } else { "Mass sending is off" }}</h2>
                    <p class="muted">{move || status.get().map(|s| {
                        if s.sent_recently == 0 && s.results.sent == 0 {
                            "Nothing sent yet.".to_string()
                        } else {
                            format!("{} mass trades in the last 14 days, {} accepted, {} countered.",
                                s.sent_recently, s.results.accepted, s.results.countered)
                        }
                    })}</p>
                </div>
            </div>
        </section>

        <section class="card">
            <header class="card-head"><h2>"Who gets the trades"</h2></header>
            <Choice f=fields.send_to options=SEND_TO/>
            <Show when=move || mode(&fields.send_to.value.get()) == "value_range">
                <div class="fields mass-range">
                    <div class="field"><div class="field-text"><span class="field-label">"Lowest value"</span>
                        <span class="field-hint">"Items worth less than this aren't targeted."</span></div>
                        <div class="field-control"><Amount f=fields.min_target unit="R$" none=Some("No min")/></div></div>
                    <div class="field"><div class="field-text"><span class="field-label">"Highest value"</span>
                        <span class="field-hint">"Items worth more than this aren't targeted."</span></div>
                        <div class="field-control"><Amount f=fields.max_target unit="R$" none=Some("No max")/></div></div>
                </div>
            </Show>
        </section>

        <section class="card">
            {
            let tab = RwSignal::new(0usize);
            view! {
            <Board left_title="You give" left=fields.give right_title="You want" right=fields.want infos=infos max=usize::MAX tab=tab>
                <p class="board-note">{move || match mode(&fields.send_to.value.get()) {
                    "queue" => "Everyone in the trader queue gets a trade giving at least one item on the left. You want isn't used.",
                    "value_range" => "Owners of every item in your value range get a trade asking for it, giving at least one item on the left. You want isn't used.",
                    _ => "Everyone who owns an item on the right gets a trade asking for it, giving at least one item on the left.",
                }}</p>
                <p class="board-note muted">{move || if mode(&fields.send_to.value.get()) == "queue" {
                    "Needs at least one item on the left."
                } else {
                    "Nothing on the left = any of your items."
                }}</p>
            </Board>
            <Picker left_label="Add to You give" left=fields.give right_label="Add to You want" right=fields.want
                infos=infos max=usize::MAX account=picker_account choose_account=account.is_none() tab=tab/>
            <div class="fields mass-keep">
                <div class="field inline"><div class="field-text"><span class="field-label">"Only mass trades give these"</span>
                    <span class="field-hint">"Normal trades and counters never offer the You give items, and inbounds that ask "
                        "for them aren't accepted."</span></div>
                    <div class="field-control"><Toggle f=fields.keep/></div></div>
            </div>
            }
            }
        </section>

        // With a mass config, how much mass trades win is set in it (below)
        <Show when=move || is_none(&fields.config_file.value.get())>
            <section class="card">
                <header class="card-head"><h2>"How much you win"</h2>
                    <p>"Mass trades use these instead of your normal profit settings. Pick a mass trade config "
                       "below to set every gain instead."</p></header>
                <Profit min=fields.min max=fields.max want=fields.want/>
                <Preview want=fields.want give=fields.give min=fields.min max=fields.max infos=infos/>
            </section>
        </Show>

        <MassConfig f=fields.config_file/>

        <section class="card">
            <header class="card-head"><h2>"How often"</h2></header>
            <div class="fields">
                <div class="field"><div class="field-text"><span class="field-label">"Start over after"</span>
                    <span class="field-hint">"Once every owner had a trade, wait this long, then do it again."</span></div>
                    <div class="field-control"><Amount f=fields.resend unit="days" none=None/></div></div>
                <div class="field inline"><div class="field-text"><span class="field-label">"Only mass send"</span>
                    <span class="field-hint">"No normal trading. When it's done it checks again every hour."</span></div>
                    <div class="field-control"><Toggle f=fields.only/></div></div>
            </div>
        </section>
    }
}

/// Would these trades pass? Each item you give against each item you want.
#[component]
fn Preview(want: Field, give: Field, min: Field, max: Field, infos: Infos) -> impl IntoView {
    view! {
        {move || {
            let targets = split_list(&want.value.get());
            let offers = split_list(&give.value.get());
            if targets.is_empty() || offers.is_empty() {
                return view! { <p class="muted small">"Put items on both sides to see if those trades would pass."</p> }.into_any();
            }
            let info = infos.get();
            let rows: Vec<_> = targets.iter().flat_map(|t| offers.iter().map(move |o| (t.clone(), o.clone()))).take(10).collect();
            view! {
                <table class="data preview">
                    <thead><tr><th>"You give"</th><th>"You get"</th><th>"You'd win"</th><th></th></tr></thead>
                    <tbody>
                        {rows.into_iter().map(|(t, o)| {
                            let (Some(get), Some(giving)) = (info.get(&t), info.get(&o)) else {
                                return view! { <tr><td colspan="4" class="muted">"Loading values…"</td></tr> }.into_any();
                            };
                            let win = get.value - giving.value;
                            let base = giving.value as f64;
                            let low = profit_amount(&min.value.get(), base);
                            let high = profit_amount(&max.value.get(), base);
                            let (verdict, tone) = if low.is_some_and(|l| (win as f64) < l) {
                                (format!("Too little. Needs {}", signed(low.unwrap_or(0.0).ceil() as i64)), "bad")
                            } else if high.is_some_and(|h| (win as f64) > h) {
                                (format!("Too much. Max {}", signed(high.unwrap_or(0.0).floor() as i64)), "bad")
                            } else {
                                ("Passes".to_string(), "on")
                            };
                            view! {
                                <tr>
                                    <td>{giving.name.clone()}<span class="muted">{format!(" {}", num(giving.value))}</span></td>
                                    <td>{get.name.clone()}<span class="muted">{format!(" {}", num(get.value))}</span></td>
                                    <td class="win" class:up={win > 0} class:down={win < 0}>{signed(win)}</td>
                                    <td><span class=format!("pill {tone}")>{verdict}</span></td>
                                </tr>
                            }.into_any()
                        }).collect_view()}
                    </tbody>
                </table>
                <p class="muted small">
                    "One item for one item. The bot can add more items from either side to make a trade fit, "
                    "so a pair that doesn't pass alone can still work."
                </p>
            }.into_any()
        }}
    }
}

/// configs/mass/legit.cfg -> legit (how the server names it in a URL).
fn config_name(file: &str) -> String {
    file.trim().trim_start_matches("configs/mass/").trim_end_matches(".cfg").to_string()
}

/// A setting of the config the page edits, for its editor and normal value.
fn setting_in(doc: &ConfigDoc, section: &str, key: &str) -> Option<shared::Setting> {
    let s = doc.sections.iter().find(|s| s.name.eq_ignore_ascii_case(section))?;
    s.blocks.iter().flat_map(|b| &b.settings).find(|x| x.key.eq_ignore_ascii_case(key)).cloned()
}

/// [Mass Sender] Config File: pick, make and edit the config mass trades use
/// over the normal one.
#[component]
fn MassConfig(f: Field) -> impl IntoView {
    let store = expect_context::<Store>();
    let files: RwSignal<Vec<String>> = RwSignal::new(Vec::new());
    let new_name = RwSignal::new(String::new());
    let problem = RwSignal::new(None::<String>);
    let load = move || {
        spawn_local(async move {
            if let Ok(found) = api::get::<Vec<String>>("/api/mass/configs").await {
                let _ = files.try_set(found);
            }
        });
    };
    load();
    let picked = move || {
        let v = f.value.get();
        (!is_none(&v)).then(|| v.trim().to_string())
    };
    let create = move |_| {
        let name = config_name(&new_name.get_untracked());
        problem.set(None);
        spawn_local(async move {
            let rows: Vec<MassConfigRow> = Vec::new();
            match api::send::<()>(Method::PUT, &format!("/api/mass/configs/{name}"), Some(&rows)).await {
                Ok(()) => {
                    load();
                    let _ = new_name.try_set(String::new());
                    f.set.run(format!("configs/mass/{name}.cfg"));
                    store.say_changed("Made it. Add settings below, then save the page to use it.");
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
        });
    };
    view! {
        <section class="card">
            <header class="card-head"><h2>"Mass trade config"</h2>
                <p>"Settings only mass trades use, over your normal config: how much they win, Pick Trade By, how "
                   "many items each side gives, and so on. Only the settings you change here differ from your "
                   "normal ones."</p></header>
            <div class="fields">
                <div class="field"><div class="field-text"><span class="field-label">"Use"</span>
                    <span class="field-hint">"Files in configs/mass/. None = mass trades use your normal settings."</span></div>
                    <div class="field-control">
                        <select on:change=move |ev| {
                            let v = event_target_value(&ev);
                            f.set.run(if v.is_empty() { "None".into() } else { v });
                        }>
                            <option value="" selected=move || picked().is_none()>"None"</option>
                            {move || {
                                let mut list = files.get();
                                if let Some(current) = picked().filter(|c| !list.contains(c)) {
                                    list.push(current);
                                }
                                list.into_iter().map(|file| {
                                    let check = file.clone();
                                    view! { <option value=file.clone() selected=move || picked().as_deref() == Some(check.as_str())>{file.clone()}</option> }
                                }).collect_view()
                            }}
                        </select>
                    </div></div>
                <div class="field"><div class="field-text"><span class="field-label">"New file"</span>
                    <span class="field-hint">"Letters, numbers, - and _."</span></div>
                    <div class="field-control mass-new">
                        <input type="text" placeholder="legit" prop:value=move || new_name.get()
                            on:input=move |ev| new_name.set(event_target_value(&ev))/>
                        <button class="btn small" disabled=move || config_name(&new_name.get()).is_empty() on:click=create>"Make"</button>
                    </div></div>
            </div>
            {move || problem.get().map(|p| view! { <div class="notice bad">{p}</div> })}
            {move || picked().map(|file| view! { <ConfigRows file=file/> })}
        </section>
    }
}

/// The settings in one mass config, each with the editor the main config
/// page uses for it. Saved on its own (not with the page's Save).
#[component]
fn ConfigRows(file: String) -> impl IntoView {
    let store = expect_context::<Store>();
    let name = config_name(&file);
    // Values change without redrawing the list (typing keeps its focus);
    // `drawn` redraws it when rows come or go
    let rows: RwSignal<Vec<MassConfigRow>> = RwSignal::new(Vec::new());
    let drawn = RwSignal::new(0u32);
    let loaded = RwSignal::new(false);
    let dirty = RwSignal::new(false);
    let problem = RwSignal::new(None::<String>);
    let url = format!("/api/mass/configs/{name}");
    {
        let url = url.clone();
        spawn_local(async move {
            match api::get::<Vec<MassConfigRow>>(&url).await {
                Ok(found) => {
                    let _ = rows.try_set(found);
                    let _ = drawn.try_update(|d| *d += 1);
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
            let _ = loaded.try_set(true);
        });
    }
    let save = {
        let url = url.clone();
        move |_| {
            let url = url.clone();
            let body = rows.get_untracked();
            problem.set(None);
            spawn_local(async move {
                match api::send::<()>(Method::PUT, &url, Some(&body)).await {
                    Ok(()) => {
                        let _ = dirty.try_set(false);
                        store.say_changed("Mass config saved. The bot picks it up on its own.");
                    }
                    Err(e) => {
                        let _ = problem.try_set(Some(e.message));
                    }
                }
            });
        }
    };
    let add = move |ev: leptos::ev::Event| {
        let picked = event_target_value(&ev);
        let Some((section, key)) = picked.split_once('\u{1f}') else { return };
        let normal =
            store.doc.with_untracked(|d| d.as_ref().and_then(|d| setting_in(d, section, key)).map(|s| s.value));
        rows.update(|r| {
            r.push(MassConfigRow { section: section.into(), key: key.into(), value: normal.unwrap_or_default() })
        });
        drawn.update(|d| *d += 1);
        dirty.set(true);
    };
    view! {
        <div class="mass-config">
            <h3>{file.clone()}</h3>
            <Show when=move || loaded.get() fallback=|| view! { <p class="muted">"Loading…"</p> }>
                <h4 class="mass-config-sub">"How much you win"</h4>
                <p class="muted small">"Every gain from your [Profit] settings. Mass trades must pass all of them. "
                    "Change one to set it for mass trades only; × goes back to your normal setting."</p>
                <ProfitRows rows=rows drawn=drawn dirty=dirty/>
                <h4 class="mass-config-sub">"Other settings"</h4>
                {move || {
                    drawn.get();
                    let list = rows.get_untracked();
                    if list.iter().all(|r| r.section.eq_ignore_ascii_case(PROFIT)) {
                        return view! { <p class="muted small">"None yet: mass trades use your normal ones. Add one below."</p> }.into_any();
                    }
                    let doc = store.doc.get_untracked();
                    view! {
                        <div class="fields">
                            {list.into_iter().enumerate().filter(|(_, row)| !row.section.eq_ignore_ascii_case(PROFIT)).map(|(i, row)| {
                                let setting = doc.as_ref().and_then(|d| setting_in(d, &row.section, &row.key));
                                let kind = match setting.as_ref().map(|s| s.kind.clone()).unwrap_or(Kind::Text) {
                                    // Saved as None here: let it be switched back to a number
                                    Kind::Number { .. } if is_none(&row.value) => Kind::Number { nullable: true },
                                    kind => kind,
                                };
                                let normal = setting.map(|s| s.value).unwrap_or_else(|| "not in config.cfg".into());
                                let f = Field {
                                    value: Memo::new(move |_| rows.with(|r| r.get(i).map(|x| x.value.clone()).unwrap_or_default())),
                                    set: Callback::new(move |v: String| {
                                        rows.update(|r| if let Some(x) = r.get_mut(i) { x.value = v });
                                        dirty.set(true);
                                    }),
                                };
                                let remove = move |_| {
                                    rows.update(|r| { if i < r.len() { r.remove(i); } });
                                    drawn.update(|d| *d += 1);
                                    dirty.set(true);
                                };
                                view! {
                                    <div class="field">
                                        <div class="field-text">
                                            <span class="field-label">{row.key.clone()}</span>
                                            <span class="field-hint">{format!("[{}] · normally {}", row.section, normal)}</span>
                                        </div>
                                        <div class="field-control mass-row">
                                            <Editor kind=kind f=f input_id=format!("mass-{i}")/>
                                            <button class="btn ghost small" title="Remove: use the normal setting" on:click=remove>"×"</button>
                                        </div>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                }}
            </Show>
            <div class="mass-config-actions">
                <select aria-label="Add a setting" on:change=add prop:value="">
                    <option value="" selected=true>"+ Add a setting…"</option>
                    {move || {
                        drawn.get();
                        let taken = rows.get_untracked();
                        store.doc.with(|doc| doc.as_ref().map(|doc| doc.sections.iter()
                            .filter(|s| !["mass sender", "profit", "info", "discord", "debug"].contains(&s.name.to_lowercase().as_str()))
                            .map(|s| {
                                let options: Vec<_> = s.blocks.iter().flat_map(|b| &b.settings)
                                    .filter(|x| !taken.iter().any(|r| r.section.eq_ignore_ascii_case(&s.name) && r.key.eq_ignore_ascii_case(&x.key)))
                                    .map(|x| view! { <option value=format!("{}\u{1f}{}", s.name, x.key)>{x.key.clone()}</option> })
                                    .collect_view();
                                view! { <optgroup label=s.name.clone()>{options}</optgroup> }
                            }).collect_view()))
                    }}
                </select>
                <span class="spacer"></span>
                {move || dirty.get().then(|| view! { <span class="muted small">"Not saved"</span> })}
                <button class="btn primary" disabled=move || !dirty.get() on:click=save>"Save mass config"</button>
            </div>
            {move || problem.get().map(|p| view! { <div class="notice bad">{p}</div> })}
        </div>
    }
}

/// The [Profit] section the gains come from.
const PROFIT: &str = "Profit";

/// Every [Profit] setting, grouped like config.cfg, each showing the mass
/// config's value or else the normal one. Changing one puts it in the file.
#[component]
fn ProfitRows(rows: RwSignal<Vec<MassConfigRow>>, drawn: RwSignal<u32>, dirty: RwSignal<bool>) -> impl IntoView {
    let store = expect_context::<Store>();
    let set_in_file = move |key: &str| {
        rows.with(|r| r.iter().any(|x| x.section.eq_ignore_ascii_case(PROFIT) && x.key.eq_ignore_ascii_case(key)))
    };
    move || {
        let Some(doc) = store.doc.get() else { return view! { <p class="muted">"Loading…"</p> }.into_any() };
        let Some(profit) = doc.sections.iter().find(|s| s.name.eq_ignore_ascii_case(PROFIT)).cloned() else {
            return view! { <p class="muted small">"Your config has no [Profit] section."</p> }.into_any();
        };
        view! {
            <div class="fields mass-gains">
                {profit.blocks.into_iter().flat_map(|b| b.settings).map(|setting| {
                    let key = setting.key.clone();
                    let normal = setting.value.clone();
                    let (read_key, write_key, reset_key, mark_key) = (key.clone(), key.clone(), key.clone(), key.clone());
                    let read_normal = normal.clone();
                    let f = Field {
                        value: Memo::new(move |_| rows.with(|r| {
                            r.iter()
                                .find(|x| x.section.eq_ignore_ascii_case(PROFIT) && x.key.eq_ignore_ascii_case(&read_key))
                                .map(|x| x.value.clone())
                                .unwrap_or_else(|| read_normal.clone())
                        })),
                        set: Callback::new(move |v: String| {
                            rows.update(|r| match r.iter_mut().find(|x| x.section.eq_ignore_ascii_case(PROFIT) && x.key.eq_ignore_ascii_case(&write_key)) {
                                Some(x) => x.value = v,
                                None => r.push(MassConfigRow { section: PROFIT.into(), key: write_key.clone(), value: v }),
                            });
                            dirty.set(true);
                        }),
                    };
                    let kind = match setting.kind {
                        Kind::Number { .. } => Kind::Number { nullable: true },
                        kind => kind,
                    };
                    let reset = move |_| {
                        rows.update(|r| r.retain(|x| !(x.section.eq_ignore_ascii_case(PROFIT) && x.key.eq_ignore_ascii_case(&reset_key))));
                        drawn.update(|d| *d += 1);
                        dirty.set(true);
                    };
                    let own = Memo::new(move |_| set_in_file(&mark_key));
                    view! {
                        <div class="field" class:changed=move || own.get()>
                            <div class="field-text">
                                <span class="field-label">{key.clone()}</span>
                                <span class="field-hint">{move || if own.get() { format!("mass trades only · normally {normal}") } else { "your normal setting".to_string() }}</span>
                            </div>
                            <div class="field-control mass-row">
                                <Editor kind=kind f=f input_id=format!("mass-gain-{}", key.replace(' ', "-"))/>
                                <button class="btn ghost small" title="Use your normal setting" disabled=move || !own.get() on:click=reset>"×"</button>
                            </div>
                        </div>
                    }
                }).collect_view()}
            </div>
        }.into_any()
    }
}
