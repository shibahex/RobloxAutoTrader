//! Players: who the bot looked at lately (from its log) and what happened.
//! Opening one shows their Rolimons history.

use std::collections::HashMap;

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{PlayerChart, Scanned};

use crate::api;
use crate::charts::{LineChart, Series};
use crate::ui::{ago, num, Avatar, People, Problem};

#[component]
pub fn PlayersPage() -> impl IntoView {
    let list: RwSignal<Option<Vec<Scanned>>> = RwSignal::new(None);
    let only_sent = RwSignal::new(false);
    let all = RwSignal::new(false);
    let people = People::new();
    let open = RwSignal::new(None::<u64>);
    let charts: RwSignal<HashMap<u64, Result<PlayerChart, String>>> = RwSignal::new(HashMap::new());

    let load = move || {
        spawn_local(async move {
            let limit = if all.get_untracked() { 5000 } else { 80 };
            let url = format!("/api/scanned?limit={limit}");
            if let Ok(found) = api::get::<Vec<Scanned>>(&url).await {
                people.load(found.iter().map(|p| p.id).collect());
                let _ = list.try_set(Some(found));
            }
        });
    };
    load();
    if let Ok(handle) = set_interval_with_handle(load, std::time::Duration::from_secs(15)) {
        on_cleanup(move || handle.clear());
    }

    let fetch_chart = move |id: u64| {
        charts.update(|c| {
            c.remove(&id);
        });
        spawn_local(async move {
            let result = api::get::<PlayerChart>(&format!("/api/players/{id}/chart")).await.map_err(|e| e.message);
            let _ = charts.try_update(|c| {
                c.insert(id, result);
            });
        });
    };

    view! {
        <div class="page wide">
            <header class="home-head">
                <div>
                    <h1>"Players"</h1>
                    <p class="lede">"People the bot looked at lately, newest first. Open one to see their Rolimons history."</p>
                </div>
                <button class="btn small" on:click=move |_| { all.update(|a| *a = !*a); load(); }>
                    {move || if all.get() { "Show recent" } else { "Show everyone" }}
                </button>
                <label class="check">
                    <input type="checkbox" prop:checked=move || only_sent.get()
                        on:change=move |ev| only_sent.set(event_target_checked(&ev))/>
                    "Only people it picked"
                </label>
            </header>
            {move || match list.get() {
                None => view! { <p class="muted">"Reading the log…"</p> }.into_any(),
                Some(all) => {
                    let rows: Vec<Scanned> = all.into_iter().filter(|p| !only_sent.get() || p.sent).collect();
                    if rows.is_empty() {
                        return view! { <p class="muted empty-line">"Nobody yet. Start the bot and they'll show up here."</p> }.into_any();
                    }
                    view! {
                        <div class="player-list">
                            {rows.into_iter().map(|p| {
                                let id = p.id;
                                let is_open = move || open.get() == Some(id);
                                view! {
                                    <article class="player" class:open=is_open>
                                        <button class="player-head" on:click=move |_| {
                                            if open.get_untracked() == Some(id) {
                                                open.set(None);
                                            } else {
                                                open.set(Some(id));
                                                if charts.with_untracked(|c| !c.contains_key(&id)) {
                                                    fetch_chart(id);
                                                }
                                            }
                                        }>
                                            {move || {
                                                let person = people.get(id);
                                                view! { <Avatar url=person.as_ref().and_then(|p| p.avatar.clone())
                                                    name=person.as_ref().and_then(|p| p.name.clone()).unwrap_or_default() size=40/> }
                                            }}
                                            <span class="trade-who">
                                                <strong>{move || people.display(id)}</strong>
                                                <span class="muted">{move || people.get(id).and_then(|p| p.name).map(|n| format!("@{n}")).unwrap_or_default()}</span>
                                            </span>
                                            <span class="player-what">{p.events.first().cloned().unwrap_or_default()}</span>
                                            {p.sent.then(|| view! { <span class="pill on">"Picked"</span> })}
                                            <span class="trade-when muted">
                                                {ago(p.at)}{p.account.clone().map(|a| format!(" · {a}"))}
                                            </span>
                                        </button>
                                        <Show when=is_open>
                                            <div class="player-body">
                                                {(p.events.len() > 1).then(|| view! {
                                                    <ul class="events">{p.events.iter().map(|e| view! { <li>{e.clone()}</li> }).collect_view()}</ul>
                                                })}
                                                {move || charts.with(|c| match c.get(&id) {
                                                    None => view! { <p class="muted">"Loading their Rolimons history…"</p> }.into_any(),
                                                    Some(Err(e)) => view! { <Problem message=e.clone() retry=Callback::new(move |_| fetch_chart(id))/> }.into_any(),
                                                    Some(Ok(chart)) => view! { <PlayerHistory chart=chart.clone()/> }.into_any(),
                                                })}
                                                <p class="links">
                                                    <a href=format!("https://www.rolimons.com/player/{id}") target="_blank" rel="noopener">"Rolimons"</a>
                                                    <a href=format!("https://www.roblox.com/users/{id}/profile") target="_blank" rel="noopener">"Roblox profile"</a>
                                                </p>
                                            </div>
                                        </Show>
                                    </article>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                }
            }}
        </div>
    }
}

fn day(t: i64) -> String {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(t as f64 * 1000.0));
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {}", MONTHS[date.get_month() as usize % 12], date.get_date())
}

#[component]
fn PlayerHistory(chart: PlayerChart) -> impl IntoView {
    let last = |v: &[i64]| v.last().copied().unwrap_or(0);
    let first = |v: &[i64]| v.first().copied().unwrap_or(0);
    let change = |v: &[i64]| {
        let (a, b) = (first(v), last(v));
        (a > 0).then(|| (b - a) as f64 / a as f64 * 100.0)
    };
    let days = chart.times.len();
    let value_change = change(&chart.value);
    let labels: Vec<String> = chart.times.iter().map(|t| day(*t)).collect();
    view! {
        <div class="tiles">
            <div class="tile"><span>"Value"</span><b>{num(last(&chart.value))}</b>
                {value_change.map(|c| view! { <small class:up={c > 0.0} class:down={c < 0.0}>{format!("{c:+.1}% in {days} days")}</small> })}
            </div>
            <div class="tile"><span>"RAP"</span><b>{num(last(&chart.rap))}</b></div>
            <div class="tile"><span>"Items"</span><b>{num(last(&chart.items))}</b></div>
            // Roblox's live presence; Rolimons' last activity is only as fresh
            // as its last scan of them, so it's a side note
            <div class="tile"><span>"On Roblox now"</span>
                <b class:up={chart.presence.as_deref().is_some_and(|p| p != "Offline")}>{chart.presence.clone().unwrap_or_else(|| "-".into())}</b>
                <small>{match chart.last_online {
                    Some(t) => format!("Rolimons saw activity {} (can be days behind)", ago(Some(t))),
                    None => "Offline also shows for people who hide it".into(),
                }}</small>
            </div>
        </div>
        {(days > 1).then(|| view! {
            <LineChart labels=labels series=vec![
                Series { name: "Value", class: "c-value", values: chart.value.clone() },
                Series { name: "RAP", class: "c-rap", values: chart.rap.clone() },
            ]/>
        })}
    }
}
