//! Stats: what the bot's trades turned into, by day and by where it found
//! the people it traded with.

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, Stats, TradeStats};

use crate::api;
use crate::charts::{Bar, StackedBars};
use crate::ui::{load_accounts, num, signed, AccountChip, People};

fn rate(t: &TradeStats) -> String {
    t.accept_rate().map(|r| format!("{:.1}%", r * 100.0)).unwrap_or_else(|| "-".into())
}

#[component]
pub fn StatsPage() -> impl IntoView {
    let stats: RwSignal<Option<Stats>> = RwSignal::new(None);
    let table = RwSignal::new(false);
    let range = RwSignal::new(14i64);
    // None = every account together
    let account = RwSignal::new(None::<u64>);
    let accounts: RwSignal<Vec<Account>> = RwSignal::new(Vec::new());
    let people = People::new();
    load_accounts(accounts, people, |_| {});
    Effect::new(move |_| {
        let d = range.get();
        let who = account.get().map(|a| format!("&account={a}")).unwrap_or_default();
        spawn_local(async move {
            if let Ok(found) = api::get::<Stats>(&format!("/api/stats?days={d}{who}")).await {
                let _ = stats.try_set(Some(found));
            }
        });
    });
    view! {
        <div class="page wide">
            <header class="page-head">
                <h1>"Stats"</h1>
                <p class="lede">"From the trades the bot remembers (trade_partners.json) and its logs."</p>
            </header>
            <div class="picker-row">
                <div class="account-picker">
                    <button class="account-chip" class:on=move || account.get().is_none() on:click=move |_| account.set(None)>
                        <span>"All accounts"</span>
                    </button>
                    {move || accounts.get().into_iter().map(|a| {
                        let id = a.user_id;
                        view! { <AccountChip id=id name=a.username people=people
                            on=move || account.get() == Some(id)
                            pick=move |_| account.set(Some(id))/> }
                    }).collect_view()}
                </div>
                <div class="segmented range-pick">
                    {[(7, "7 days"), (14, "14 days"), (30, "30 days"), (90, "90 days"), (0, "All")].into_iter().map(|(d, label)| view! {
                        <button class:on=move || range.get() == d on:click=move |_| range.set(d)>{label}</button>
                    }).collect_view()}
                </div>
            </div>
            {move || stats.get().map(|s| {
                // Incoming in the picked range
                let inbound = s.days.iter().fold(shared::InboundStats::default(), |mut a, d| {
                    a.accepted += d.inbound.accepted;
                    a.countered += d.inbound.countered;
                    a.declined += d.inbound.declined;
                    a.received += d.inbound.received;
                    a.profit += d.inbound.profit;
                    a
                });
                let span = match range.get() { 0 => "all time".to_string(), d => format!("past {d} days") };
                let made = s.range.profit + inbound.profit;
                let bars: Vec<Bar> = s.days.iter().map(|d| Bar {
                    label: d.day.clone(),
                    parts: vec![d.trades.accepted, d.trades.countered, d.trades.declined + d.trades.expired],
                    total: d.trades.sent,
                }).collect();
                let days = s.days.clone();
                view! {
                    <div class="tiles big">
                        <div class="tile"><span>"Overall value made"</span>
                            <b class:up={made > 0} class:down={made < 0}>{signed(made)}</b>
                            <small>{format!("{}{}: {} from sent trades, {} from incoming", span[..1].to_uppercase(), &span[1..], signed(s.range.profit), signed(inbound.profit))}</small></div>
                        <div class="tile"><span>"Sent"</span><b>{num(s.range.sent as i64)}</b>
                            <small>{format!("{} this week", num(s.week.sent as i64))}</small></div>
                        <div class="tile"><span>"Accepted"</span><b class="up">{num(s.range.accepted as i64)}</b>
                            <small>{format!("{} of answered", rate(&s.range))}</small></div>
                        <div class="tile"><span>"Countered"</span><b>{num(s.range.countered as i64)}</b></div>
                    </div>

                    <section class="card">
                        <header class="card-head"><h2>{format!("Trades people sent you, {span}")}</h2>
                            <p>"From the bot's logs."</p></header>
                        <div class="tiles">
                            <div class="tile"><span>"Received"</span><b>{num(inbound.received as i64)}</b></div>
                            <div class="tile"><span>"Accepted"</span><b class="up">{num(inbound.accepted as i64)}</b>
                                <small>{format!("{} won", signed(inbound.profit))}</small></div>
                            <div class="tile"><span>"Countered"</span><b>{num(inbound.countered as i64)}</b>
                                <small>{format!("{} declined", inbound.declined)}</small></div>
                        </div>
                    </section>

                    <section class="card">
                        <header class="card-head row-head">
                            <h2>{move || match range.get() { 0 => "Sent trades per day, all time".to_string(), d => format!("Sent trades per day, last {d} days") }}</h2>
                            <button class="link" on:click=move |_| table.update(|t| *t = !*t)>
                                {move || if table.get() { "Show chart" } else { "Show table" }}
                            </button>
                        </header>
                        {move || if table.get() {
                            view! {
                                <table class="data">
                                    <thead><tr><th>"Day"</th><th>"Sent"</th><th>"Accepted"</th><th>"Countered"</th><th>"Declined"</th><th>"Expired"</th><th>"Incoming accepted"</th></tr></thead>
                                    <tbody>{days.iter().rev().map(|d| view! {
                                        <tr><th scope="row">{d.day.clone()}</th><td>{d.trades.sent}</td><td>{d.trades.accepted}</td>
                                        <td>{d.trades.countered}</td><td>{d.trades.declined}</td><td>{d.trades.expired}</td><td>{d.inbound.accepted}</td></tr>
                                    }).collect_view()}</tbody>
                                </table>
                            }.into_any()
                        } else {
                            ().into_any()
                        }}
                        <div class:hidden=move || table.get()>
                            <StackedBars bars=bars
                                parts=vec![("Accepted", "c-accepted"), ("Countered", "c-countered"), ("Declined or expired", "c-declined")]
                                rest="No answer yet"/>
                        </div>
                    </section>

                    <section class="card">
                        <header class="card-head"><h2>"Where accepted trades come from"</h2>
                            <p>{format!("Sent trades by where the bot found the person, and incoming trades it accepted, {span}.")}</p></header>
                        <table class="data sources">
                            <thead><tr><th>"Found through"</th><th>"Sent"</th><th>"Accepted"</th><th>"Accept rate"</th><th>"Countered"</th><th>"Value made"</th></tr></thead>
                            <tbody>
                                {s.sources.iter().map(|src| {
                                    let share = src.trades.accept_rate().unwrap_or(0.0);
                                    view! {
                                        <tr>
                                            <th scope="row">{src.source.clone()}</th>
                                            <td>{num(src.trades.sent as i64)}</td>
                                            <td>{src.trades.accepted}</td>
                                            <td class="rate-cell">
                                                <span class="rate-bar"><span style=format!("width: {:.1}%", (share * 100.0 * 20.0).min(100.0))></span></span>
                                                {rate(&src.trades)}
                                            </td>
                                            <td>{src.trades.countered}</td>
                                            <td class:up={src.trades.profit > 0}>{signed(src.trades.profit)}</td>
                                        </tr>
                                    }
                                }).collect_view()}
                                <tr>
                                    <th scope="row">"Incoming trades"</th>
                                    <td>"-"</td>
                                    <td>{inbound.accepted}</td>
                                    <td>"-"</td>
                                    <td>"-"</td>
                                    <td class:up={inbound.profit > 0}>{signed(inbound.profit)}</td>
                                </tr>
                                <tr class="total">
                                    <th scope="row">"All"</th>
                                    <td>{num(s.range.sent as i64)}</td>
                                    <td>{s.range.accepted + inbound.accepted}</td>
                                    <td>{rate(&s.range)}</td>
                                    <td>{s.range.countered}</td>
                                    <td>{signed(made)}</td>
                                </tr>
                            </tbody>
                        </table>
                        <p class="muted small">"Accept rate counts sent trades that got an answer. The bar's full width is 5%."</p>
                    </section>
                }
            })}
        </div>
    }
}
