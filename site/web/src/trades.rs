//! Trades: an account's sent, incoming, completed and ended trades, read from
//! Roblox. Opening one shows its breakdown (loaded then, so the page doesn't
//! eat the bot's Roblox rate limit).

use std::collections::HashMap;

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, TradeDetail, TradePage, TradeSide, TradeSummary};

use crate::ui::{ago, num, percent, signed, until, Avatar, People, Problem};
use crate::{api, Route, Store};

const KINDS: &[(&str, &str)] = &[
    ("outbound", "Sent"),
    ("inbound", "Incoming"),
    ("completed", "Completed"),
    ("inactive", "Ended"),
    // Incoming trades, opened straight to the counter maker
    ("inbound", "Counter back"),
];
const COUNTER_TAB: usize = 4;

#[component]
pub fn TradesPage(account: Option<String>) -> impl IntoView {
    let store = expect_context::<Store>();
    let accounts: RwSignal<Option<Vec<Account>>> = RwSignal::new(None);
    let kind = RwSignal::new(0usize);
    let pages: RwSignal<Vec<TradeSummary>> = RwSignal::new(Vec::new());
    let next: RwSignal<Option<String>> = RwSignal::new(None);
    let loading = RwSignal::new(false);
    let problem = RwSignal::new(None::<String>);
    let people = People::new();
    let selected = RwSignal::new(account.and_then(|a| a.parse::<u64>().ok()));
    // Opened breakdowns, owned by the page so they outlive the rows (the
    // list is rebuilt on every tab switch)
    let cache = Details(RwSignal::new(HashMap::new()));
    provide_context(cache);
    // "Load every profit": breakdowns one at a time, slowly (each is a
    // Roblox call the bot shares). Never on its own. A new list stops it.
    let run = StoredValue::new(0u32);
    let fill = move |account: u64, ids: Vec<u64>| {
        let mine = run.get_value() + 1;
        run.set_value(mine);
        spawn_local(async move {
            for id in ids {
                if run.try_get_value() != Some(mine) {
                    return;
                }
                if cache.0.try_with_untracked(|d| d.contains_key(&id)).unwrap_or(true) {
                    continue;
                }
                let result =
                    api::get::<TradeDetail>(&format!("/api/trades/{account}/{id}")).await.map_err(|e| e.message);
                let limited = result.as_ref().err().is_some_and(|e| e.contains("limiting"));
                if limited {
                    // Leave the rest for later (or for opening them)
                    return;
                }
                let _ = cache.0.try_update(|d| {
                    d.insert(id, result);
                });
                // Slow, so the running bot keeps most of the Roblox limit
                gloo_timers::future::TimeoutFuture::new(1500).await;
            }
        });
    };

    let load = move |more: bool| {
        let Some(account) = selected.get_untracked() else { return };
        let (kind_name, _) = KINDS[kind.get_untracked()];
        let cursor = if more { next.get_untracked().unwrap_or_default() } else { String::new() };
        loading.set(true);
        problem.set(None);
        if !more {
            pages.set(Vec::new());
            next.set(None);
        }
        spawn_local(async move {
            let url = format!("/api/trades/{account}?kind={kind_name}&cursor={cursor}");
            match api::get::<TradePage>(&url).await {
                Ok(page) => {
                    people.load(page.trades.iter().map(|t| t.partner.id).collect());

                    let _ = next.try_set(page.next);
                    let _ = pages.try_update(|p| {
                        if !more {
                            p.clear();
                        }
                        p.extend(page.trades);
                    });
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
            let _ = loading.try_set(false);
        });
    };

    spawn_local(async move {
        if let Ok(list) = api::get::<Vec<Account>>("/api/accounts").await {
            if selected.get_untracked().is_none() {
                let _ = selected.try_set(list.first().map(|a| a.user_id));
            }
            people.load(list.iter().map(|a| a.user_id).collect());
            let _ = accounts.try_set(Some(list));
            load(false);
        }
    });

    view! {
        <div class="page wide">
            <header class="page-head">
                <h1>"Trades"</h1>
                <p class="lede">"Open a trade to see what's in it and how much it wins."</p>
            </header>

            <div class="picker-row">
                <div class="account-picker">
                    {move || accounts.get().unwrap_or_default().into_iter().map(|a| {
                        let id = a.user_id;
                        let name = a.username.clone();
                        view! {
                            <button class="account-chip" class:on=move || selected.get() == Some(id)
                                on:click=move |_| {
                                    selected.set(Some(id));
                                    store.go(Route::Trades(Some(id.to_string())));
                                    load(false);
                                }>
                                <Avatar url=people.get(id).and_then(|p| p.avatar) name=name.clone() size=28/>
                                <span>{name.clone()}</span>
                            </button>
                        }
                    }).collect_view()}
                </div>
                <div class="segmented">
                    {KINDS.iter().enumerate().map(|(i, (_, label))| view! {
                        <button type="button" class:on=move || kind.get() == i
                            on:click=move |_| { kind.set(i); load(false); }>{*label}</button>
                    }).collect_view()}
                </div>
            </div>

            {move || problem.get().map(|p| view! { <Problem message=p retry=Callback::new(move |_| load(false))/> })}
            <div class="load-profits">
                <span class="muted small">"Profits the bot recorded when sending show right away. Others load when you open a trade, to keep Roblox calls low."</span>
                <button class="btn ghost small" disabled=move || pages.with(Vec::is_empty)
                    on:click=move |_| {
                        if let Some(account) = selected.get_untracked() {
                            fill(account, pages.get_untracked().iter().map(|t| t.id).collect());
                        }
                    }>"Load every profit (slow)"</button>
            </div>

            <div class="trade-list">
                {move || {
                    let list = pages.get();
                    if list.is_empty() && !loading.get() && problem.get().is_none() {
                        return view! { <p class="muted empty-line">"No trades here."</p> }.into_any();
                    }
                    let account = selected.get().unwrap_or(0);
                    let tab = kind.get();
                    let (counter, incoming) = (tab == COUNTER_TAB, tab == 1 || tab == COUNTER_TAB);
                    list.into_iter()
                        .map(|t| view! { <TradeRow trade=t account=account people=people counter=counter incoming=incoming/> })
                        .collect_view()
                        .into_any()
                }}
            </div>
            <Show when=move || loading.get()>
                <p class="muted empty-line">"Loading…"</p>
            </Show>
            <Show when=move || next.get().is_some() && !loading.get()>
                <button class="btn" on:click=move |_| load(true)>"Load more"</button>
            </Show>
        </div>
    }
}

/// Breakdowns already loaded, shared across rows (and tab switches).
#[derive(Clone, Copy)]
struct Details(RwSignal<HashMap<u64, Result<TradeDetail, String>>>);

fn details() -> Details {
    expect_context::<Details>()
}

#[component]
fn TradeRow(trade: TradeSummary, account: u64, people: People, counter: bool, incoming: bool) -> impl IntoView {
    let cache = details();
    let open = RwSignal::new(false);
    // The counter maker, under the breakdown
    let countering = RwSignal::new(counter);
    let partner_id = trade.partner.id;
    let sent_gain = trade.sent_gain;
    let id = trade.id;
    let fetch = move || {
        cache.0.update(|d| {
            d.remove(&id);
        });
        spawn_local(async move {
            let result = api::get::<TradeDetail>(&format!("/api/trades/{account}/{id}")).await.map_err(|e| e.message);
            let _ = cache.0.try_update(|d| {
                d.insert(id, result);
            });
        });
    };
    let toggle = move |_| {
        open.update(|o| *o = !*o);
        if open.get_untracked() && cache.0.with_untracked(|d| !d.contains_key(&id)) {
            fetch();
        }
    };
    let partner = trade.partner.clone();
    let face = move || people.get(partner.id).and_then(|p| p.avatar);
    let status = trade.status.clone();
    let when = match trade.status.as_str() {
        "Open" => format!("sent {} · ends {}", ago(trade.created), until(trade.expires)),
        _ => ago(trade.created),
    };

    view! {
        <article class="trade" class:open=move || open.get()>
            <button class="trade-head" on:click=toggle aria-expanded=move || open.get().to_string()>
                {
                    let name = trade.partner.name.clone();
                    move || view! { <Avatar url=face() name=name.clone() size=40/> }
                }
                <span class="trade-who">
                    <strong>{trade.partner.display.clone()}</strong>
                    <span class="muted">{format!("@{}", trade.partner.name)}</span>
                </span>
                <span class="trade-when muted">{when}</span>
                {move || cache.0.with(|d| match d.get(&id) {
                    Some(Ok(detail)) => {
                        let g = &detail.gain;
                        let base = detail.ours.totals.overall;
                        let pct = percent(g.overall, base);
                        view! {
                            <span class="row-gains">
                                <span class="gain" class:up={g.overall > 0} class:down={g.overall < 0}>{signed(g.overall)}</span>
                                <span class="muted small">{format!("{pct} · value {} · RAP {}", signed(g.value), signed(g.rap))}</span>
                            </span>
                        }.into_any()
                    }
                    _ => match sent_gain {
                        Some(g) => view! {
                            <span class="row-gains">
                                <span class="gain" class:up={g > 0} class:down={g < 0}>{signed(g)}</span>
                                <span class="muted small">"when sent"</span>
                            </span>
                        }.into_any(),
                        None => ().into_any(),
                    },
                })}
                {trade.counter.then(|| view! { <span class="pill counter" title="The bot sent this as a counter to their trade">"Our counter"</span> })}
                <span class=format!("pill {}", status_tone(&status))>{status.clone()}</span>
                <span class="chev" class:up=move || open.get()></span>
            </button>
            <Show when=move || open.get()>
                {move || cache.0.with(|d| match d.get(&id) {
                    None => view! { <p class="muted trade-body">"Loading the trade…"</p> }.into_any(),
                    Some(Err(e)) => view! {
                        <div class="trade-body"><Problem message=e.clone() retry=Callback::new(move |_| fetch())/></div>
                    }.into_any(),
                    Some(Ok(detail)) => {
                        let d = detail.clone();
                        view! {
                            <Breakdown detail=detail.clone()/>
                            {(incoming && trade_open(&d.status)).then(|| view! {
                                <div class="trade-body">
                                    <Show when=move || !countering.get()>
                                        <button class="btn" on:click=move |_| countering.set(true)>"Counter this trade…"</button>
                                    </Show>
                                    <Show when=move || countering.get()>
                                        <crate::counter::Counter account=account trader=partner_id inbound=d.clone()/>
                                    </Show>
                                </div>
                            })}
                        }.into_any()
                    }
                })}
            </Show>
        </article>
    }
}

fn trade_open(status: &str) -> bool {
    matches!(status, "Open" | "")
}

fn status_tone(status: &str) -> &'static str {
    match status {
        "Open" => "wait",
        "Completed" => "on",
        "Declined" | "Expired" | "Countered" | "RejectedDueToError" => "off",
        _ => "off",
    }
}

#[component]
pub fn Breakdown(detail: TradeDetail) -> impl IntoView {
    let g = detail.gain.clone();
    let give = detail.ours.totals.clone();
    view! {
        <div class="trade-body">
            <div class="sides">
                <Side title="You give" side=detail.ours.clone()/>
                <div class="sides-mid">
                    <span class="gain" class:up={g.overall > 0} class:down={g.overall < 0}>{signed(g.overall)}</span>
                    <span class="muted small">{percent(g.overall, give.overall)}</span>
                    <span class="sides-arrow" aria-hidden="true"></span>
                </div>
                <Side title="You get" side=detail.theirs.clone()/>
            </div>
            <table class="gains">
                <thead><tr><th></th><th>"You give"</th><th>"You get"</th><th>"You win"</th></tr></thead>
                <tbody>
                    <GainRow label="Overall" hint="Rolimons value, or RAP" give=give.overall get=detail.theirs.totals.overall win=g.overall base=give.overall/>
                    <GainRow label="Value" hint="valued items only" give=give.value get=detail.theirs.totals.value win=g.value base=give.value/>
                    <GainRow label="RAP" hint="" give=give.rap get=detail.theirs.totals.rap win=g.rap base=give.rap/>
                    <GainRow label="Algorithm" hint="the bot's price" give=give.algo get=detail.theirs.totals.algo win=g.algo base=give.algo/>
                </tbody>
            </table>
            {(detail.ours.robux != 0 || detail.theirs.robux != 0).then(|| view! {
                <p class="muted small">{format!(
                    "Robux: you add {}, they add {}. Robux counts in everything but Value.",
                    num(detail.ours.robux), num(detail.theirs.robux)
                )}</p>
            })}
        </div>
    }
}

#[component]
fn Side(title: &'static str, side: TradeSide) -> impl IntoView {
    view! {
        <div class="side">
            <p class="side-title">{title}</p>
            <div class="side-items">
                {side.items.into_iter().map(|item| view! {
                    <div class="item-tile" class:projected=item.projected>
                        <crate::editors::Thumb url=item.thumb.clone()/>
                        <div class="item-tile-text">
                            <span class="item-tile-name">{item.name.clone()}</span>
                            // The Rolimons value up front; RAP items say so
                            {match item.rolimons_value {
                                Some(v) => view! {
                                    <span class="item-tile-value"><span class="item-tag value">"Value"</span>{num(v)}</span>
                                }.into_any(),
                                None => view! {
                                    <span class="item-tile-value"><span class="item-tag rap">"RAP item"</span>{num(item.rap)}</span>
                                }.into_any(),
                            }}
                            <span class="item-tile-note">
                                {item.rolimons_value.is_some().then(|| format!("RAP {}", num(item.rap)))}
                                {item.projected.then_some(" · projected")}
                            </span>
                        </div>
                    </div>
                }).collect_view()}
                {(side.robux > 0).then(|| view! {
                    <div class="item-tile robux"><span class="thumb robux-mark">"R$"</span>
                        <div class="item-tile-text"><span class="item-tile-name">"Robux"</span>
                        <span class="item-tile-value">{num(side.robux)}</span></div></div>
                })}
            </div>
            <div class="side-totals">
                <span><span class="muted">"Value "</span><strong>{num(side.totals.value)}</strong></span>
                <span><span class="muted">"Overall "</span><strong>{num(side.totals.overall)}</strong></span>
                <span><span class="muted">"RAP "</span><strong>{num(side.totals.rap)}</strong></span>
            </div>
        </div>
    }
}

#[component]
fn GainRow(label: &'static str, hint: &'static str, give: i64, get: i64, win: i64, base: i64) -> impl IntoView {
    let pct = (base > 0).then(|| win as f64 / base as f64 * 100.0);
    view! {
        <tr>
            <th scope="row">{label}{(!hint.is_empty()).then(|| view! { <span class="muted small">{format!(" {hint}")}</span> })}</th>
            <td>{num(give)}</td>
            <td>{num(get)}</td>
            <td class="win" class:up={win > 0} class:down={win < 0}>
                {signed(win)}
                {pct.map(|p| view! { <span class="pct">{format!(" ({p:+.1}%)")}</span> })}
            </td>
        </tr>
    }
}
