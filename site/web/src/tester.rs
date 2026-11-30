//! Config tester: the trades the bot would make with your settings, with
//! real inventories, without sending anything (bot --sample-trades).

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, Person, Scanned, TestRequest, TestResult};

use crate::trades::Breakdown;
use crate::ui::{first_enabled, load_accounts, AccountChip, Avatar, People};
use crate::{api, Route, Store};

const MAX_PEOPLE: usize = 6;

#[component]
pub fn TesterPage() -> impl IntoView {
    let store = expect_context::<Store>();
    let accounts: RwSignal<Vec<Account>> = RwSignal::new(Vec::new());
    let account = RwSignal::new(None::<u64>);
    let recent: RwSignal<Vec<u64>> = RwSignal::new(Vec::new());
    let picked: RwSignal<Vec<u64>> = RwSignal::new(Vec::new());
    let people = People::new();
    let name = RwSignal::new(String::new());
    let running = RwSignal::new(false);
    let results: RwSignal<Option<Result<Vec<TestResult>, String>>> = RwSignal::new(None);

    load_accounts(accounts, people, move |list| account.set(first_enabled(list)));
    spawn_local(async move {
        if let Ok(list) = api::get::<Vec<Scanned>>("/api/scanned?limit=40").await {
            let mut ids: Vec<u64> = list.iter().map(|p| p.id).collect();
            people.load(ids.clone());
            let _ = picked.try_set(ids.iter().take(3).copied().collect());
            // 0: a made-up trader with Rolimons items, always first
            ids.insert(0, 0);
            let _ = recent.try_set(ids);
        }
    });

    let toggle = move |id: u64| {
        picked.update(|p| match p.iter().position(|x| *x == id) {
            Some(i) => {
                p.remove(i);
            }
            None if p.len() < MAX_PEOPLE => p.push(id),
            None => {}
        });
    };
    let add_name = move |_| {
        let typed = name.get_untracked().trim().trim_start_matches('@').to_string();
        if typed.is_empty() {
            return;
        }
        if let Ok(id) = typed.parse::<u64>() {
            people.load(vec![id]);
            recent.update(|r| {
                if !r.contains(&id) {
                    r.insert(0, id)
                }
            });
            toggle(id);
            name.set(String::new());
            return;
        }
        spawn_local(async move {
            match api::get::<Vec<Person>>(&format!(
                "/api/people/by-name?names={}",
                js_sys::encode_uri_component(&typed)
            ))
            .await
            {
                Ok(found) if !found.is_empty() => {
                    let id = found[0].id;
                    let _ = people.0.try_update(|k| {
                        k.insert(id, found[0].clone());
                    });
                    let _ = recent.try_update(|r| {
                        if !r.contains(&id) {
                            r.insert(0, id)
                        }
                    });
                    toggle(id);
                    let _ = name.try_set(String::new());
                }
                _ => store.say(format!("No Roblox user called {typed}.")),
            }
        });
    };
    let run = move |_| {
        let (Some(account), traders) = (account.get_untracked(), picked.get_untracked()) else { return };
        if traders.is_empty() {
            return;
        }
        running.set(true);
        results.set(None);
        spawn_local(async move {
            let body = TestRequest { account, traders };
            let found =
                api::send::<Vec<TestResult>>(Method::POST, "/api/tester", Some(&body)).await.map_err(|e| e.message);
            let _ = results.try_set(Some(found));
            let _ = running.try_set(false);
        });
    };

    view! {
        <div class="page wide">
            <header class="page-head">
                <h1>"Config tester"</h1>
                <p class="lede">
                    "See the trades your settings would make, with real inventories. Nothing is sent. "
                    "Change something in Setup, save, and test again."
                </p>
            </header>

            {move || store.doc.get().map(|doc| view! { <crate::example::LiveExample step="all" doc=doc/> })}

            <section class="card">
                <header class="card-head"><h2>"Trade from"</h2></header>
                <div class="account-picker">
                    {move || accounts.get().into_iter().map(|a| {
                        let id = a.user_id;
                        view! { <AccountChip id=id name=a.username people=people
                            on=move || account.get() == Some(id)
                            pick=move |_| account.set(Some(id))/> }
                    }).collect_view()}
                </div>
            </section>

            <section class="card">
                <header class="card-head"><h2>"With"</h2>
                    <p>{format!("Up to {MAX_PEOPLE} people. These are the ones the bot looked at lately; add anyone by username.")}</p></header>
                <div class="add-person">
                    <input type="text" placeholder="Roblox username or user ID" prop:value=move || name.get()
                        on:input=move |ev| name.set(event_target_value(&ev))
                        on:keydown=move |ev| if ev.key() == "Enter" { add_name(()) }/>
                    <button class="btn" on:click=move |_| add_name(())>"Add"</button>
                </div>
                <div class="people-grid">
                    {move || recent.get().into_iter().map(|id| {
                        let on = move || picked.with(|p| p.contains(&id));
                        view! {
                            <button class="person" class:on=on on:click=move |_| toggle(id)>
                                {move || {
                                    let p = people.get(id);
                                    view! { <Avatar url=p.as_ref().and_then(|p| p.avatar.clone()) name=p.as_ref().and_then(|p| p.name.clone()).unwrap_or_default() size=44/> }
                                }}
                                <span>{move || if id == 0 { "Made-up trader".to_string() } else { people.display(id) }}</span>
                            </button>
                        }
                    }).collect_view()}
                </div>
                <div class="step-nav">
                    <span class="muted small">{move || format!("{} picked", picked.with(Vec::len))}</span>
                    <span class="spacer"></span>
                    <button class="btn primary big" disabled=move || running.get() || picked.with(Vec::is_empty) || account.get().is_none()
                        on:click=run>
                        {move || if running.get() { "Making trades…" } else { "Make example trades" }}
                    </button>
                </div>
                <Show when=move || running.get()>
                    <crate::ui::LoadingTrade text="Loading inventories and searching trades, like the bot does. This can take a minute or two."/>
                </Show>
            </section>

            {move || match results.get() {
                None => ().into_any(),
                Some(Err(e)) => view! { <div class="notice bad">{e}</div> }.into_any(),
                Some(Ok(list)) => list.into_iter().map(|r| {
                    let id = r.trader;
                    view! {
                        <article class="trade open example">
                            <div class="trade-head static">
                                {move || {
                                    let p = people.get(id);
                                    view! { <Avatar url=p.as_ref().and_then(|p| p.avatar.clone()) name=p.as_ref().and_then(|p| p.name.clone()).unwrap_or_default() size=40/> }
                                }}
                                <span class="trade-who">
                                    <strong>{move || if id == 0 { "Made-up trader".to_string() } else { people.display(id) }}</strong>
                                    <span class="muted">{move || if id == 0 { "Rolimons items near your items' worth, no real person".to_string() } else { people.get(id).and_then(|p| p.name).map(|n| format!("@{n}")).unwrap_or_default() }}</span>
                                </span>
                                {match (&r.trade, &r.none) {
                                    (Some(t), _) => view! {
                                        <span class="gain" class:up={t.gain.overall > 0} class:down={t.gain.overall < 0}>{crate::ui::signed(t.gain.overall)}</span>
                                        <span class="pill on">"Would send"</span>
                                    }.into_any(),
                                    (None, Some(_)) => view! { <span class="pill off">"No trade"</span> }.into_any(),
                                    _ => view! { <span class="pill bad">"Couldn't test"</span> }.into_any(),
                                }}
                            </div>
                            {(!r.mine.is_empty() || !r.theirs.is_empty()).then(|| {
                                let in_trade = |side: Option<&shared::TradeSide>| -> Vec<String> {
                                    side.map(|s| s.items.iter().map(|i| i.id.clone()).collect()).unwrap_or_default()
                                };
                                view! {
                                    <div class="inv-compare">
                                        <InvSide title="Your items" items=r.mine.clone() used=in_trade(r.trade.as_ref().map(|t| &t.ours))/>
                                        <InvSide title="Their items" items=r.theirs.clone() used=in_trade(r.trade.as_ref().map(|t| &t.theirs))/>
                                    </div>
                                    <p class="legend inv-legend">
                                        <span class="legend-item"><span class="swatch ok"></span>"Your item rules allow it"</span>
                                        <span class="legend-item"><span class="swatch no"></span>"Filtered out by your rules (why is listed under each side)"</span>
                                        <span class="legend-item"><span class="swatch used"></span>"In this trade"</span>
                                    </p>
                                }
                            })}
                            {match (r.trade, r.none, r.error) {
                                (Some(t), _, _) => view! { <Breakdown detail=t/> }.into_any(),
                                (None, Some(why), _) => {
                                    let advice = r.advice.clone();
                                    let table = why.contains('\n');
                                    view! {
                                        <div class="trade-body">
                                            <p class="side-title">"Why no trade"</p>
                                            <ul class="advice">
                                                {advice.into_iter().map(|a| view! { <li>{a}</li> }).collect_view()}
                                            </ul>
                                            <Relax fixes=r.fixes.clone()/>
                                            {table.then(|| view! {
                                                <details class="why-table"><summary>"The bot's full table"</summary><pre class="why">{why.clone()}</pre></details>
                                            })}
                                        </div>
                                    }.into_any()
                                }
                                (None, None, error) => view! {
                                    <div class="trade-body"><p class="field-error">{error.unwrap_or_default()}</p></div>
                                }.into_any(),
                            }}
                        </article>
                    }
                }).collect_view().into_any(),
            }}
            <p class="muted small">
                "Change the settings in " <a href="#/setup/profit" on:click=move |_| store.go(Route::Setup(Some("profit".into())))>"Setup"</a>
                ", save, and run it again."
            </p>
        </div>
    }
}

/// One inventory: green = the bot may trade it with your rules, red = your
/// rules filter it out (hover for why, and listed under it), outlined = in
/// the example trade.
#[component]
fn InvSide(title: &'static str, items: Vec<shared::TestItem>, used: Vec<String>) -> impl IntoView {
    let ok = items.iter().filter(|i| i.ok).count();
    let total = items.len();
    // Left out, grouped by reason: "Demand is Low…: Item A, Item B ×2"
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for i in items.iter().filter(|i| !i.ok) {
        let why = i.why.clone().unwrap_or_else(|| "Filtered out".into());
        match groups.iter_mut().find(|(w, _)| *w == why) {
            Some((_, names)) => names.push(i.item.name.clone()),
            None => groups.push((why, vec![i.item.name.clone()])),
        }
    }
    let mut used = used;
    view! {
        <div class="inv-side">
            <p class="side-title">{title}<span class="inv-count-line">{format!(" {ok} of {total} usable")}</span></p>
            <div class="inv-strip">
                {items.into_iter().map(|i| {
                    // Each copy in the trade outlines one tile
                    let in_trade = match used.iter().position(|u| *u == i.item.id) {
                        Some(n) => { used.remove(n); true }
                        None => false,
                    };
                    let tip = format!("{} · {}{}", i.item.name, crate::ui::num(i.item.value), i.why.as_ref().map(|w| format!(" · {w}")).unwrap_or_default());
                    view! {
                        <div class="inv-mini" class:ok=i.ok class:no=!i.ok class:used=in_trade title=tip>
                            <crate::editors::Thumb url=i.item.thumb.clone()/>
                            <span>{crate::ui::num(i.item.value)}</span>
                        </div>
                    }
                }).collect_view()}
            </div>
            {(!groups.is_empty()).then(|| view! {
                <ul class="left-out">
                    {groups.into_iter().map(|(why, names)| {
                        let mut counted: Vec<(String, usize)> = Vec::new();
                        for n in names {
                            match counted.iter_mut().find(|(x, _)| *x == n) {
                                Some((_, c)) => *c += 1,
                                None => counted.push((n, 1)),
                            }
                        }
                        let names = counted.into_iter().map(|(n, c)| if c > 1 { format!("{n} ×{c}") } else { n }).collect::<Vec<_>>().join(", ");
                        view! { <li><strong>{why}</strong><span class="muted">{names}</span></li> }
                    }).collect_view()}
                </ul>
            })}
        </div>
    }
}

/// "Too strict? Relax it": the bot's suggested changes, each one click
/// into your unsaved changes (the Save bar), or all at once.
#[component]
pub fn Relax(fixes: Vec<shared::Fix>) -> impl IntoView {
    let store = expect_context::<Store>();
    if fixes.is_empty() {
        return ().into_any();
    }
    let apply = move |list: Vec<shared::Fix>| {
        store.edits.update(|e| {
            for f in &list {
                e.insert((f.section.clone(), f.key.clone()), f.value.clone());
            }
        });
        store.say("Added to your unsaved changes. Press Save, then test again.");
    };
    let all = fixes.clone();
    view! {
        <div class="relax">
            <div class="relax-head">
                <strong>"Too strict? Relax it"</strong>
                {(fixes.len() > 1).then(|| view! {
                    <button class="btn small primary" on:click=move |_| apply(all.clone())>"Use all"</button>
                })}
            </div>
            {fixes.into_iter().map(|f| {
                let one = vec![f.clone()];
                let shown = if f.value.eq_ignore_ascii_case("none") { "no limit".to_string() } else { f.value.clone() };
                view! {
                    <div class="relax-row">
                        <div>
                            <strong>{format!("{} → {}", f.key, shown)}</strong>
                            <span class="muted small">{f.why.clone()}</span>
                        </div>
                        <button class="btn small" on:click=move |_| apply(one.clone())>"Use this"</button>
                    </div>
                }
            }).collect_view()}
        </div>
    }
    .into_any()
}
