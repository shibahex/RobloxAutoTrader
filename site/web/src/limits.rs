//! Trade limits: when each account sent trades, when it hit a limit (daily
//! trade limit, Max Trades Per Hour...), how long it waited and when it
//! started sending again.

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{AccountLimits, LimitPause, LimitsPage as Page};

use crate::api;

/// "5:00 PM", or "Fri 5:00 PM" when it isn't today.
fn clock(at: i64) -> String {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(at as f64 * 1000.0));
    let today = js_sys::Date::new_0().to_date_string() == date.to_date_string();
    let (h, m) = (date.get_hours(), date.get_minutes());
    let time = format!("{}:{m:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" });
    if today {
        time
    } else {
        const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        format!("{} {time}", DAYS[date.get_day() as usize % 7])
    }
}

/// "6 h 5 min", "40 min".
fn span(seconds: i64) -> String {
    let minutes = (seconds.max(0) + 30) / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// The color class for a pause's reason.
fn tone(reason: &str) -> &'static str {
    if reason.contains("trade limit") {
        "daily"
    } else if reason.contains("Per Hour") {
        "hourly"
    } else {
        "other"
    }
}

#[component]
pub fn LimitsPage() -> impl IntoView {
    let days = RwSignal::new(3i64);
    let page: RwSignal<Option<Page>> = RwSignal::new(None);
    Effect::new(move |_| {
        let d = days.get();
        spawn_local(async move {
            if let Ok(found) = api::get::<Page>(&format!("/api/limits?days={d}")).await {
                let _ = page.try_set(Some(found));
            }
        });
    });

    view! {
        <div class="page wide">
            <header class="home-head">
                <div>
                    <h1>"Trade limits"</h1>
                    <p class="lede">"When each account sent trades, when it hit a limit, how long it waited, and when it started again."</p>
                </div>
                <div class="segmented small">
                    {[(1, "24 h"), (3, "3 days"), (7, "7 days"), (14, "14 days")].into_iter().map(|(d, label)| view! {
                        <button class:on=move || days.get() == d on:click=move |_| days.set(d)>{label}</button>
                    }).collect_view()}
                </div>
            </header>
            <p class="limit-legend muted small">
                <span><i class="tick"></i>"trade sent"</span>
                <span><i class="tick counter"></i>"counter sent (doesn't count toward the limit)"</span>
                <span><i class="block daily"></i>"daily trade limit"</span>
                <span><i class="block hourly"></i>"Max Trades Per Hour"</span>
                <span><i class="block other"></i>"other pause"</span>
            </p>
            {move || match page.get() {
                None => view! { <p class="muted">"Reading the log…"</p> }.into_any(),
                Some(p) if p.accounts.is_empty() => view! { <p class="muted">"No accounts yet."</p> }.into_any(),
                Some(p) => p.accounts.into_iter().map(|a| view! { <AccountRow account=a from=p.from to=p.to/> }).collect_view().into_any(),
            }}
        </div>
    }
}

#[component]
fn AccountRow(account: AccountLimits, from: i64, to: i64) -> impl IntoView {
    const WIDTH: f64 = 1000.0;
    let x = move |t: i64| (t - from) as f64 / (to - from).max(1) as f64 * WIDTH;
    // A line at each midnight, labelled with the day
    let mut midnights = Vec::new();
    let mut day = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(from as f64 * 1000.0));
    day.set_hours(24);
    day.set_minutes(0);
    day.set_seconds(0);
    while (day.get_time() / 1000.0) < to as f64 {
        midnights.push((day.get_time() / 1000.0) as i64);
        day = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(day.get_time() + 86_400_000.0));
    }
    let events = account.pauses.iter().rev().map(|p| event(p, &account)).collect_view();
    let (sent, countered) = (account.sends.len(), account.counters.len());
    let paused = account.pauses.iter().map(|p| p.end.min(to) - p.start).sum::<i64>();

    view! {
        <section class="card limit-row">
            <header class="limit-head">
                <h2>{account.username.clone()}</h2>
                <span class="muted small">{format!("{sent} trades and {countered} counters sent, {} paused", span(paused))}</span>
            </header>
            <svg class="limit-chart" viewBox="0 0 1000 44" preserveAspectRatio="none" role="img"
                aria-label=format!("{} timeline", account.username)>
                {midnights.into_iter().map(|m| view! {
                    <line class="midnight" x1=x(m) x2=x(m) y1="0" y2="44"/>
                    <text class="midnight-label" x=x(m) + 4.0 y="10">{weekday(m)}</text>
                }).collect_view()}
                {account.pauses.iter().map(|p| view! {
                    <rect class=format!("block {}", tone(&p.reason)) x=x(p.start.max(from)) y="14"
                        width=(x(p.end.min(to)) - x(p.start.max(from))).max(2.0) height="28">
                        <title>{format!("Paused ({}) {} to {}", p.reason, clock(p.start), clock(p.end))}</title>
                    </rect>
                }).collect_view()}
                // Trades on the top half, counters below
                {account.sends.iter().map(|s| view! { <line class="tick" x1=x(*s) x2=x(*s) y1="16" y2="28"/> }).collect_view()}
                {account.counters.iter().map(|s| view! { <line class="tick counter" x1=x(*s) x2=x(*s) y1="30" y2="42"/> }).collect_view()}
            </svg>
            <div class="limit-axis muted small"><span>{clock(from)}</span><span>"now"</span></div>
            {(!account.pauses.is_empty()).then(|| view! { <ul class="limit-events">{events}</ul> })}
        </section>
    }
}

/// One pause in words: when and why it stopped, how many trades (and
/// counters) it had sent in its limit window, how long it waited, and the
/// first trade after.
fn event(pause: &LimitPause, account: &AccountLimits) -> impl IntoView {
    let (sends, counters) = (&account.sends, &account.counters);
    let between = |list: &[i64], from: i64, to: i64| list.iter().filter(|s| **s >= from && **s <= to).count();
    // The limit window the pause fell in (its start can be before the page's
    // range, so its count comes from the server, less the trades after)
    let window = account.windows.iter().rev().find(|w| w.start <= pause.start && pause.start < w.start + 86_400);
    let (since, before) = match window {
        Some(w) => (w.start, w.trades - between(sends, pause.start + 1, w.start + 86_400)),
        None => (pause.start - 86_400, between(sends, pause.start - 86_400, pause.start)),
    };
    let counters_before = between(counters, since, pause.start);
    let again = sends.iter().find(|s| **s >= pause.end).copied();
    let resumed = match again {
        Some(t) => format!("sent again at {}", clock(t)),
        None if pause.end > js_sys::Date::now() as i64 / 1000 => format!("waiting until {}", clock(pause.end)),
        None => "hasn't sent since".to_string(),
    };
    view! {
        <li>
            <span class=format!("limit-dot {}", tone(&pause.reason))></span>
            <strong>{format!("{} at {}", pause.reason, clock(pause.start))}</strong>
            <span class="muted">{format!(
                " after {before} trades (+{counters_before} counters) since {} · waited {} · {resumed}",
                clock(since),
                span(pause.end - pause.start)
            )}</span>
        </li>
    }
}

/// "Mon" for a unix time, in local time.
fn weekday(t: i64) -> &'static str {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    DAYS[js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(t as f64 * 1000.0)).get_day() as usize % 7]
}
