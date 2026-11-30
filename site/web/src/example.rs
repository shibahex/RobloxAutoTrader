//! The live example on Setup steps: a trade the bot really makes with your
//! saved settings (the config tester, on people it looked at lately), then
//! each of the step's rules checked against it, including unsaved changes.

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, ConfigDoc, Scanned, TestRequest, TestResult};

use crate::api;
use crate::controls::profit_amount;
use crate::editors::split_list;
use crate::setup::value_of;
use crate::trades::Breakdown;
use crate::ui::{signed, Avatar, People};

/// Shared by every step, so it's made once and reused.
#[derive(Clone, Copy)]
pub struct Example {
    pub result: RwSignal<Option<Result<TestResult, String>>>,
    pub running: RwSignal<bool>,
    pub people: People,
    /// Trade with a made-up trader holding Rolimons items (fast, no real
    /// person) instead of people the bot looked at.
    pub market: RwSignal<bool>,
    /// Shown (the panel folds away, and doesn't run while folded).
    pub open: RwSignal<bool>,
    /// The account whose own config is being edited: the example uses it.
    editing: RwSignal<Option<u64>>,
}

impl Example {
    pub fn new(editing: RwSignal<Option<u64>>) -> Self {
        Example {
            result: RwSignal::new(None),
            running: RwSignal::new(false),
            people: People::new(),
            market: RwSignal::new(true),
            open: RwSignal::new(true),
            editing,
        }
    }

    pub fn run(&self) {
        let me = *self;
        if me.running.get_untracked() {
            return;
        }
        me.running.set(true);
        spawn_local(async move {
            let outcome = async {
                let accounts = api::get::<Vec<Account>>("/api/accounts").await.map_err(|e| e.message)?;
                let editing = me.editing.get_untracked();
                let account = accounts
                    .iter()
                    .find(|a| Some(a.user_id) == editing)
                    .or(accounts.iter().find(|a| a.enabled))
                    .or(accounts.first())
                    .ok_or("Add an account first.")?;
                let mut traders: Vec<u64> = Vec::new();
                if !me.market.get_untracked() {
                    let scanned = api::get::<Vec<Scanned>>("/api/scanned?limit=60").await.map_err(|e| e.message)?;
                    // People the bot picked are the likeliest to get a trade
                    traders = scanned.iter().filter(|p| p.sent).map(|p| p.id).take(3).collect();
                    if traders.is_empty() {
                        traders = scanned.iter().map(|p| p.id).take(3).collect();
                    }
                }
                if traders.is_empty() {
                    // A made-up trader with Rolimons items (id 0)
                    traders = vec![0];
                }
                let body = TestRequest { account: account.user_id, traders };
                let results = api::send::<Vec<TestResult>>(Method::POST, "/api/tester", Some(&body))
                    .await
                    .map_err(|e| e.message)?;
                results
                    .iter()
                    .find(|r| r.trade.is_some())
                    .or(results.iter().find(|r| r.none.is_some()))
                    .or(results.first())
                    .cloned()
                    .ok_or_else(|| "The bot didn't answer.".to_string())
            }
            .await;
            if let Some(r) = outcome.as_ref().ok().filter(|r| r.trader != 0) {
                me.people.load(vec![r.trader]);
            }
            let _ = me.result.try_set(Some(outcome));
            let _ = me.running.try_set(false);
        });
    }
}

/// One rule against the example: "Overall +132 · needs +100 to +461" ✓.
struct Check {
    label: String,
    detail: String,
    pass: bool,
}

fn range_text(low: Option<f64>, high: Option<f64>) -> String {
    let n = |v: f64| signed(v.round() as i64);
    match (low, high) {
        (Some(l), Some(h)) => format!("needs {} to {}", n(l), n(h)),
        (Some(l), None) => format!("needs {} or more", n(l)),
        (None, Some(h)) => format!("at most {}", n(h)),
        (None, None) => "no limit".into(),
    }
}

fn gain_check(
    doc: &ConfigDoc,
    section: &'static str,
    label: &str,
    keys: (&'static str, &'static str),
    gain: i64,
    base: i64,
) -> Option<Check> {
    let (min, max) = (value_of(doc, (section, keys.0))?, value_of(doc, (section, keys.1))?);
    let low = profit_amount(&min.value.get(), base as f64);
    let high = profit_amount(&max.value.get(), base as f64);
    let pass = low.is_none_or(|l| gain as f64 >= l) && high.is_none_or(|h| gain as f64 <= h);
    Some(Check { label: format!("{label} {}", signed(gain)), detail: range_text(low, high), pass })
}

fn checks(step: &str, doc: &ConfigDoc, r: &TestResult) -> Vec<Check> {
    let Some(t) = &r.trade else { return Vec::new() };
    let (g, give) = (&t.gain, &t.ours.totals);
    let mut out = Vec::new();
    match step {
        "profit" => {
            out.extend(gain_check(
                doc,
                "Profit",
                "Overall",
                ("Min Overall Profit", "Max Overall Profit"),
                g.overall,
                give.overall,
            ));
            out.extend(gain_check(
                doc,
                "Profit",
                "Value",
                ("Min Value Profit", "Max Value Profit"),
                g.value,
                give.value,
            ));
            out.extend(gain_check(doc, "Profit", "RAP", ("Min RAP Profit", "Max RAP Profit"), g.rap, give.rap));
            out.extend(gain_check(
                doc,
                "Profit",
                "Algorithm",
                ("Min Algorithm Profit", "Max Algorithm Profit"),
                g.algo,
                give.algo,
            ));
        }
        "items" => {
            let count = |side: &str, n: usize, keys: (&'static str, &'static str)| -> Option<Check> {
                let lo: usize = value_of(doc, ("Trade Rules", keys.0))?.value.get().trim().parse().ok()?;
                let hi: usize = value_of(doc, ("Trade Rules", keys.1))?.value.get().trim().parse().ok()?;
                Some(Check {
                    label: format!("{side} {n} items"),
                    detail: format!("allowed {lo} to {hi}"),
                    pass: n >= lo && n <= hi,
                })
            };
            out.extend(count("You give", t.ours.items.len(), ("Min Items Yours", "Max Items Yours")));
            out.extend(count("You get", t.theirs.items.len(), ("Min Items Theirs", "Max Items Theirs")));
            for (side, key, items) in
                [("give away", "Never Give", &t.ours.items), ("take", "Never Receive", &t.theirs.items)]
            {
                if let Some(f) = value_of(doc, ("Items", key)) {
                    let banned = split_list(&f.value.get());
                    let hit = items.iter().find(|i| banned.contains(&i.id));
                    out.push(Check {
                        label: format!("Never {side}"),
                        detail: match hit {
                            Some(i) => format!("{} is in the trade", i.name),
                            None => format!("{} protected item(s), none in the trade", banned.len()),
                        },
                        pass: hit.is_none(),
                    });
                }
            }
        }
        "all" => {
            // Every rule the tester page checks, in one list
            for part in ["profit", "items", "incoming"] {
                out.extend(checks(part, doc, r));
            }
        }
        "incoming" | "inbounds" => {
            // The same trade, sent to you: what the bot would do with it
            let pass = [
                gain_check(
                    doc,
                    "Inbounds",
                    "Overall",
                    ("Min Overall Profit", "Max Overall Profit"),
                    g.overall,
                    give.overall,
                ),
                gain_check(doc, "Inbounds", "Value", ("Min Value Profit", "Max Value Profit"), g.value, give.value),
            ];
            let ok = pass.iter().flatten().all(|c| c.pass);
            out.extend(pass.into_iter().flatten());
            let on =
                |k| value_of(doc, ("Inbounds", k)).is_some_and(|f| f.value.get().trim().eq_ignore_ascii_case("true"));
            let verdict = if ok && on("Accept Good Trades") {
                "Accepted"
            } else if ok {
                "Left alone (Accept good trades is off)"
            } else if on("Counter") {
                "Countered"
            } else if on("Decline If No Counter") {
                "Declined"
            } else {
                "Left alone"
            };
            out.push(Check { label: "If someone sent you this".into(), detail: verdict.into(), pass: ok });
        }
        _ => {}
    }
    out
}

/// The panel. `step`: which rules to check ("profit", "items", "incoming").
#[component]
pub fn LiveExample(step: &'static str, doc: ConfigDoc) -> impl IntoView {
    let ex = expect_context::<Example>();
    let doc = StoredValue::new(doc);
    if ex.result.get_untracked().is_none() && ex.open.get_untracked() {
        ex.run();
    }
    // A new config to edit (another account's): a new example
    Effect::new(move |prev: Option<Option<u64>>| {
        let now = ex.editing.get();
        if prev.is_some_and(|p| p != now) && ex.open.get_untracked() {
            ex.run();
        }
        now
    });
    view! {
        <section class="card live-example">
            <header class="card-head row-head">
                <div>
                    <h2>"Quick example from the bot"</h2>
                    <p>"A trade the bot really makes with your saved settings, and every rule it checks."</p>
                </div>
                <div class="row-actions">
                    <Show when=move || ex.open.get()>
                        <button class="btn small" disabled=move || ex.running.get() on:click=move |_| ex.run()>
                            {move || if ex.running.get() { "Making a trade…" } else { "New example" }}
                        </button>
                    </Show>
                    <button class="btn ghost small" aria-expanded=move || ex.open.get().to_string()
                        on:click=move |_| {
                            ex.open.update(|o| *o = !*o);
                            if ex.open.get_untracked() && ex.result.get_untracked().is_none() {
                                ex.run();
                            }
                        }>
                        {move || if ex.open.get() { "Hide" } else { "Show" }}
                    </button>
                </div>
            </header>
            <Show when=move || ex.open.get()>
            <div class="segmented small ex-with">
                <button class:on=move || ex.market.get() on:click=move |_| { ex.market.set(true); ex.run(); }>"Made-up trader (Rolimons items)"</button>
                <button class:on=move || !ex.market.get() on:click=move |_| { ex.market.set(false); ex.run(); }>"People the bot looked at"</button>
            </div>
            {move || (ex.running.get() && ex.result.with(|r| r.is_some())).then(|| view! {
                <p class="loading-text"><span class="spinner"></span>"The bot is making a new one…"</p>
            })}
            {move || match ex.result.get() {
                None => view! { <crate::ui::LoadingTrade text="The bot is looking for a trade (up to a minute)…"/> }.into_any(),
                Some(Err(e)) => view! { <div class="notice bad">{e}</div> }.into_any(),
                Some(Ok(r)) => {
                    let id = r.trader;
                    let lines = doc.with_value(|doc| checks(step, doc, &r));
                    view! {
                        <div class="ex-who">
                            {move || {
                                let p = ex.people.get(id);
                                view! { <Avatar url=p.as_ref().and_then(|p| p.avatar.clone()) name=p.as_ref().and_then(|p| p.name.clone()).unwrap_or_else(|| "R".into()) size=32/> }
                            }}
                            <span>{move || if id == 0 {
                                "With a made-up trader holding Rolimons items near your items' worth".to_string()
                            } else {
                                format!("With {}", ex.people.display(id))
                            }}</span>
                        </div>
                        {match (r.trade, r.none) {
                            (Some(t), _) => view! { <Breakdown detail=t/> }.into_any(),
                            (None, Some(why)) => view! {
                                <p class="muted small">"No trade passed for them:"</p>
                                <ul class="advice">{r.advice.into_iter().map(|a| view! { <li>{a}</li> }).collect_view()}</ul>
                                <crate::tester::Relax fixes=r.fixes.clone()/>
                                <details class="why-table"><summary>"The bot's full table"</summary><pre class="why">{why}</pre></details>
                            }.into_any(),
                            _ => view! { <p class="field-error">{r.error.unwrap_or_default()}</p> }.into_any(),
                        }}
                        {(!lines.is_empty()).then(|| view! {
                            <ul class="checks">
                                {lines.into_iter().map(|c| view! {
                                    <li class:pass=c.pass class:fail=!c.pass>
                                        <span class="check-mark">{if c.pass { "✓" } else { "✗" }}</span>
                                        <strong>{c.label}</strong>
                                        <span class="muted">{c.detail}</span>
                                    </li>
                                }).collect_view()}
                            </ul>
                        })}
                    }.into_any()
                }
            }}
            </Show>
        </section>
    }
}
