//! Trade helper: for trading by hand. Pick one of your accounts and type
//! anyone's username: the bot finds trades with them inside an Overall
//! range, using your item rules.

use std::collections::{BTreeMap, HashMap};

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, OptionsRequest, Person, TradeOptions};

use crate::api;
use crate::board::{local_field, Board, Infos, Picker};
use crate::controls::ProfitSide;
use crate::counter::{full, gain, Options};
use crate::editors::split_list;
use crate::ui::{first_enabled, load_accounts, AccountChip, Avatar, LoadingTrade, People};

/// A typed username or user ID as a person.
async fn find_person(typed: &str) -> Result<Person, String> {
    let typed = typed.trim().trim_start_matches('@');
    let url = match typed.parse::<u64>() {
        Ok(id) => format!("/api/people?ids={id}"),
        Err(_) => format!("/api/people/by-name?names={}", js_sys::encode_uri_component(typed)),
    };
    match api::get::<Vec<Person>>(&url).await {
        Ok(found) if !found.is_empty() => Ok(found.into_iter().next().expect("not empty")),
        _ => Err(format!("No Roblox user called {typed}.")),
    }
}

/// "Trading with" nobody in particular (trader 0).
const ANYONE: &str = "Anyone (Rolimons items)";

#[component]
pub fn HelperPage() -> impl IntoView {
    let accounts: RwSignal<Vec<Account>> = RwSignal::new(Vec::new());
    let account = RwSignal::new(None::<u64>);
    let people = People::new();
    let name = RwSignal::new(String::new());
    let them = RwSignal::new(None::<Person>);
    let looking = RwSignal::new(false);
    let problem = RwSignal::new(None::<String>);
    // "Your" side as someone else (not one of your accounts): view only
    let me_other = RwSignal::new(None::<Person>);
    let me_name = RwSignal::new(String::new());
    let me_problem = RwSignal::new(None::<String>);
    let look_me = move || {
        let typed = me_name.get_untracked();
        if typed.trim().is_empty() {
            return;
        }
        spawn_local(async move {
            match find_person(&typed).await {
                Ok(p) => {
                    let _ = me_other.try_set(Some(p));
                    let _ = me_name.try_set(String::new());
                    let _ = me_problem.try_set(None);
                }
                Err(e) => {
                    let _ = me_problem.try_set(Some(e));
                }
            }
        });
    };

    let (_, min_overall) = local_field("100");
    let (_, max_overall) = local_field("0.08");
    let only = RwSignal::new(true);
    let (_, give) = local_field("");
    let (_, get) = local_field("");
    let infos: Infos = RwSignal::new(HashMap::new());
    let tab = RwSignal::new(0usize);
    let finding = RwSignal::new(false);
    let found: RwSignal<Option<Result<TradeOptions, String>>> = RwSignal::new(None);

    load_accounts(accounts, people, move |list| account.set(first_enabled(list)));

    // The typed username or ID as a person (None + a message if there's none)
    let resolve = move || async move {
        let typed = name.get_untracked().trim().trim_start_matches('@').to_string();
        if typed.is_empty() {
            let _ = problem.try_set(Some("Type who you're trading with (their username or user ID) up top.".into()));
            return None;
        }
        let _ = looking.try_set(true);
        let _ = problem.try_set(None);
        let person = match find_person(&typed).await {
            Ok(p) => {
                let _ = them.try_set(Some(p.clone()));
                let _ = name.try_set(String::new());
                Some(p)
            }
            Err(e) => {
                let _ = problem.try_set(Some(e));
                None
            }
        };
        let _ = looking.try_set(false);
        person
    };
    let look_up = move || {
        spawn_local(async move {
            resolve().await;
        });
    };

    let search = move |account: u64, trader: Person| {
        let mut gains = BTreeMap::new();
        gains.insert("Minimum_Overall_Gain".to_string(), gain(&min_overall.value.get_untracked()));
        gains.insert("Maximum_Overall_Gain".to_string(), gain(&max_overall.value.get_untracked()));
        let body = OptionsRequest {
            account,
            trader: trader.id,
            gains,
            pin_give: full(&split_list(&give.value.get_untracked())),
            pin_get: full(&split_list(&get.value.get_untracked())),
            original: None,
            base: Some("trading".into()),
            only_gains: only.get_untracked(),
            self_user: me_other.get_untracked().map(|p| p.id),
        };
        let _ = found.try_set(None);
        spawn_local(async move {
            let result =
                api::send::<TradeOptions>(Method::POST, "/api/trade-options", Some(&body)).await.map_err(|e| e.message);
            let _ = found.try_set(Some(result));
            let _ = finding.try_set(false);
        });
    };
    // Always clickable: looks up a typed name first, or says what's missing
    let find = move |_| {
        let Some(account) = account.get_untracked() else {
            problem.set(Some("Pick one of your accounts up top.".into()));
            return;
        };
        finding.set(true);
        spawn_local(async move {
            let trader = match them.get_untracked() {
                Some(p) => Some(p),
                None => resolve().await,
            };
            match trader {
                Some(p) => search(account, p),
                None => {
                    let _ = finding.try_set(false);
                }
            }
        });
    };
    let trader = Signal::derive(move || them.get().map(|p| p.id).unwrap_or(0));

    view! {
        <div class="page wide">
            <header class="page-head">
                <h1>"Trade helper"</h1>
                <p class="lede">"For trading by hand: the bot finds trades between your account and someone else's that land in the range you pick. Nothing is sent unless you pick one."</p>
            </header>

            <section class="card">
                <div class="helper-who">
                    <div>
                        <p class="side-title">"Your account"</p>
                        <div class="account-picker">
                            {move || accounts.get().into_iter().map(|a| {
                                let id = a.user_id;
                                view! {
                                    <AccountChip id=id name=a.username people=people
                                        on=move || account.get() == Some(id) && me_other.get().is_none()
                                        pick=move |_| { account.set(Some(id)); me_other.set(None); }/>
                                }
                            }).collect_view()}
                            {move || me_other.get().map(|p| view! {
                                <div class="account-chip on">
                                    <Avatar url=p.avatar.clone() name=p.name.clone().unwrap_or_default() size=28/>
                                    <span>{p.display.clone().or(p.name.clone()).unwrap_or_else(|| p.id.to_string())}</span>
                                    <button class="chip-x" aria-label="Back to your accounts" on:click=move |_| me_other.set(None)>"×"</button>
                                </div>
                            })}
                        </div>
                        <div class="add-person small-add">
                            <input type="text" placeholder="Or any username / user ID" prop:value=move || me_name.get()
                                on:input=move |ev| me_name.set(event_target_value(&ev))
                                on:keydown=move |ev| if ev.key() == "Enter" { look_me() }/>
                            <button class="btn small" on:click=move |_| look_me()>"Use"</button>
                        </div>
                        {move || me_problem.get().map(|p| view! { <p class="field-error">{p}</p> })}
                        <Show when=move || me_other.get().is_some()>
                            <p class="muted small">"Someone else's side: the trades are just to look at, they can't be sent. Pinning items to give only lists your accounts' items."</p>
                        </Show>
                    </div>
                    <span class="helper-swap" aria-hidden="true">"⇄"</span>
                    <div>
                        <p class="side-title">"Trading with"</p>
                        {move || match them.get() {
                            Some(p) => view! {
                                <div class="account-chip on">
                                    <Avatar url=p.avatar.clone() name=p.name.clone().unwrap_or_default() size=28/>
                                    <span>{p.display.clone().or(p.name.clone()).unwrap_or_else(|| p.id.to_string())}</span>
                                    <button class="chip-x" aria-label="Change" on:click=move |_| { them.set(None); found.set(None); }>"×"</button>
                                </div>
                            }.into_any(),
                            None => view! {
                                <div class="add-person">
                                    <input type="text" placeholder="Their Roblox username or user ID" prop:value=move || name.get()
                                        on:input=move |ev| name.set(event_target_value(&ev))
                                        on:keydown=move |ev| if ev.key() == "Enter" { look_up() }/>
                                    <button class="btn" disabled=move || looking.get() on:click=move |_| look_up()>
                                        {move || if looking.get() { "Looking…" } else { "Find" }}
                                    </button>
                                </div>
                                <button class="btn ghost small anyone" on:click=move |_| {
                                    problem.set(None);
                                    them.set(Some(Person { id: 0, name: Some("R".into()), display: Some(ANYONE.into()), avatar: None }));
                                }>"Or anyone: Rolimons items, no player needed"</button>
                            }.into_any(),
                        }}
                        {move || problem.get().map(|p| view! { <p class="field-error">{p}</p> })}
                        <Show when=move || them.get().is_some_and(|p| p.id == 0)>
                            <p class="muted small">"A made-up trader holding Rolimons items near your items' worth (plus anything you pin to get). Trades are just to look at, there's no one to send them to."</p>
                        </Show>
                    </div>
                </div>
            </section>

            <section class="card">
                <header class="card-head"><h2>"What you want to win"</h2></header>
                <div class="counter-gains">
                    <div>
                        <p class="side-title">"Overall value"</p>
                        <ProfitSide f=min_overall label="At least" none="Any"/>
                        <ProfitSide f=max_overall label="At most" none="No max"/>
                    </div>
                </div>
                <label class="check">
                    <input type="checkbox" prop:checked=move || only.get() on:change=move |ev| only.set(event_target_checked(&ev))/>
                    " Only these (ignore your other profit settings: Value, RAP, Algorithm)"
                </label>
            </section>

            <section class="card">
                <header class="card-head"><h2>"Must have these (optional)"</h2>
                    <p>"Put in items you want in the trade; the bot fills in the rest."</p></header>
                <Board left_title="You give" left=give right_title="You get" right=get infos=infos max=4 tab=tab>
                    <p class="board-note muted">"Empty = the bot picks everything."</p>
                </Board>
                <Picker left_label="Add to You give" left=give right_label="Add to You get" right=get
                    infos=infos max=4 account=account tab=tab their=trader/>
            </section>

            <div class="step-nav">
                {move || match problem.get() {
                    Some(p) => view! { <span class="field-error">{p}</span> }.into_any(),
                    None => view! { <span class="muted small">"Uses your item rules (never give, demand, copies)."</span> }.into_any(),
                }}
                <span class="spacer"></span>
                <button class="btn primary big" disabled=move || finding.get() on:click=find>
                    {move || if finding.get() { "Finding trades…" } else { "Find trades" }}
                </button>
            </div>
            <Show when=move || finding.get()>
                <LoadingTrade text="Loading both inventories and searching trades, like the bot does (up to a minute)…"/>
            </Show>
            {move || account.get().map(|a| view! {
                <Options found=found account=a trader=trader counter_of=None view_only=Signal::derive(move || me_other.get().is_some() || trader.get() == 0)/>
            })}
        </div>
    }
}
