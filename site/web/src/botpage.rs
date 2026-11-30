//! Bot: start / stop / restart, and its log as it happens.

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{BotState, LogLine};

use crate::{api, ui, Store};

/// Log filters: (label, matches a line).
const FILTERS: &[(&str, fn(&LogLine) -> bool)] = &[
    ("Everything", |_| true),
    ("Trades", |l| l.tag == "Trading" && !l.text.contains("no trade passed")),
    ("Incoming", |l| l.tag == "Inbound" || l.tag == "Counter"),
    ("Finding people", |l| l.tag == "Owners" || l.tag == "Partners"),
    ("Trade ads", |l| l.tag == "Trade" || l.text.contains("Posted an ad")),
    ("Problems", |l| {
        let t = l.text.to_lowercase();
        t.contains("warning")
            || t.contains("error")
            || t.contains("couldn't")
            || t.contains("crash")
            || t.contains("failed")
    }),
];

#[component]
pub fn BotPage() -> impl IntoView {
    let store = expect_context::<Store>();
    let lines: RwSignal<Vec<LogLine>> = RwSignal::new(Vec::new());
    let filter = RwSignal::new(0usize);
    let search = RwSignal::new(String::new());
    let paused = RwSignal::new(false);

    let load = move || {
        if paused.get_untracked() {
            return;
        }
        spawn_local(async move {
            if let Ok(found) = api::get::<Vec<LogLine>>("/api/logs?limit=800").await {
                let _ = lines.try_set(found);
            }
        });
    };
    load();
    if let Ok(handle) = set_interval_with_handle(load, std::time::Duration::from_secs(3)) {
        on_cleanup(move || handle.clear());
    }

    let shown = move || {
        let (_, keep) = FILTERS[filter.get()];
        let words = search.get().to_lowercase();
        lines.with(|all| {
            all.iter()
                .rev()
                .filter(|l| keep(l) && (words.is_empty() || l.text.to_lowercase().contains(&words)))
                .take(300)
                .cloned()
                .collect::<Vec<_>>()
        })
    };

    view! {
        <div class="page wide">
            <header class="page-head">
                <h1>"Bot"</h1>
                <p class="lede">"Start and stop trading, and watch what it's doing."</p>
            </header>

            <section class="card bot-card">
                {move || {
                    let status = store.bot.get();
                    let state = status.as_ref().map(|s| s.state.clone());
                    let (title, detail, tone) = match &state {
                        Some(BotState::Running { pid, since }) => (
                            "Trading".to_string(),
                            format!("Running for {} (process {pid})", ui::ago(Some(*since)).replace(" ago", "")),
                            "on",
                        ),
                        Some(BotState::Stopping { .. }) => ("Stopping…".into(), "Finishing up".into(), "wait"),
                        Some(BotState::Exited { code, at }) => (
                            "Stopped by itself".into(),
                            format!("{} ({})", ui::ago(Some(*at)), match code {
                                Some(0) => "finished".to_string(),
                                Some(c) => format!("exit code {c}"),
                                None => "killed".to_string(),
                            }),
                            "bad",
                        ),
                        _ => match status.as_ref().and_then(|s| s.elsewhere) {
                            Some(age) => (
                                "Running in another window?".into(),
                                format!("Its log changed {} seconds ago, but this page didn't start it. Stop it there before starting it here.", age),
                                "wait",
                            ),
                            None => ("Stopped".into(), "Not trading".into(), "off"),
                        },
                    };
                    let running = matches!(state, Some(BotState::Running { .. }));
                    let problem = status.as_ref().and_then(|s| s.problem.clone());
                    let blocked = problem.is_some();
                    let command = status.as_ref().and_then(|s| s.command.clone());
                    let output = status.map(|s| s.output).unwrap_or_default();
                    let show_output = matches!(state, Some(BotState::Exited { .. })) && !output.is_empty();
                    view! {
                        <div class="bot-head">
                            <span class=format!("bot-light {tone}")></span>
                            <div class="bot-words">
                                <h2>{title}</h2>
                                <p>{detail}</p>
                            </div>
                            <div class="bot-actions">
                                {if running {
                                    view! {
                                        <button class="btn" disabled=move || store.bot_busy.get()
                                            on:click=move |_| store.bot_do("restart")>"Restart"</button>
                                        <button class="btn danger" disabled=move || store.bot_busy.get()
                                            on:click=move |_| store.bot_do("stop")>"Stop"</button>
                                    }.into_any()
                                } else {
                                    view! {
                                        <button class="btn primary big" disabled=move || store.bot_busy.get() || blocked
                                            on:click=move |_| store.bot_do("start")>"Start trading"</button>
                                    }.into_any()
                                }}
                            </div>
                        </div>
                        {problem.map(|p| view! { <div class="notice bad">{p}</div> })}
                        {command.map(|c| view! { <p class="bot-cmd">"Runs " <code>{c}</code></p> })}
                        {show_output.then(|| view! {
                            <details class="bot-output" open=true>
                                <summary>"Its last output"</summary>
                                <pre>{output.join("\n")}</pre>
                            </details>
                        })}
                    }
                }}
            </section>

            <section class="card log-card">
                <div class="log-tools">
                    <div class="segmented small">
                        {FILTERS.iter().enumerate().map(|(i, (label, _))| view! {
                            <button type="button" class:on=move || filter.get() == i
                                on:click=move |_| filter.set(i)>{*label}</button>
                        }).collect_view()}
                    </div>
                    <input type="search" placeholder="Search the log" prop:value=move || search.get()
                        on:input=move |ev| search.set(event_target_value(&ev))/>
                    <button class="btn small" on:click=move |_| paused.update(|p| *p = !*p)>
                        {move || if paused.get() { "Resume" } else { "Pause" }}
                    </button>
                </div>
                <ol class="log">
                    {move || {
                        let rows = shown();
                        if rows.is_empty() {
                            return view! { <li class="log-empty">"Nothing here yet."</li> }.into_any();
                        }
                        rows.into_iter().map(|line| {
                            let bad = FILTERS[5].1(&line);
                            view! {
                                <li class:bad=bad>
                                    <span class="log-time">{ui::ago(line.at)}</span>
                                    <span class="log-tag">{line.tag.clone()}</span>
                                    <span class="log-text">{line.text.clone()}</span>
                                </li>
                            }
                        }).collect_view().into_any()
                    }}
                </ol>
            </section>
        </div>
    }
}
