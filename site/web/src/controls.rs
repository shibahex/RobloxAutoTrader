//! The setup's controls: friendlier versions of the raw editors. They read
//! and write the same config values (see editors::Field), just shown in a way
//! that makes sense without reading the config's notes.

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::WebhookTest;

use crate::editors::{is_none, is_number, join_list, split_list, Field};
use crate::guide::{Opt, STRATEGIES};
use crate::{api, Store};

fn number(value: &str) -> Option<f64> {
    value.trim().replace([',', '_'], "").parse::<f64>().ok().filter(|n| n.is_finite())
}

/// 0.08 -> "0.08"; 1500.0 -> "1500" (no float noise).
fn plain(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{}", (n * 1e6).round() / 1e6)
    }
}

// ------------------------------------------------------------------ toggle ---

#[component]
pub fn Toggle(f: Field) -> impl IntoView {
    let on = move || f.value.get().trim().eq_ignore_ascii_case("true");
    view! {
        <button type="button" role="switch" class="toggle" class:on=on
            aria-checked=move || on().to_string()
            on:click=move |_| f.set.run(if on() { "False" } else { "True" }.into())>
            <span class="toggle-knob"></span>
        </button>
    }
}

// ------------------------------------------------------------------ amount ---

/// A number with its unit. `none`: the label of the "off" button (None).
#[component]
pub fn Amount(f: Field, unit: &'static str, none: Option<&'static str>) -> impl IntoView {
    let off = move || is_none(&f.value.get());
    let bad = move || !off() && !is_number(&f.value.get());
    let last = RwSignal::new(f.value.get_untracked());
    view! {
        <div class="amount-wrap">
            <label class="amount" class:bad=bad class:off=off>
                <input type="text" inputmode="decimal" autocomplete="off"
                    disabled=off
                    prop:value=move || if off() { String::new() } else { f.value.get() }
                    placeholder=move || if off() { none.unwrap_or("") } else { "" }
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        last.set(v.clone());
                        f.set.run(v);
                    }/>
                <span class="unit">{unit}</span>
            </label>
            {none.map(|label| view! {
                <button type="button" class="chip-toggle" class:on=off
                    aria-pressed=move || off().to_string()
                    on:click=move |_| {
                        if off() {
                            let back = last.get_untracked();
                            f.set.run(if is_number(&back) { back } else { "0".into() });
                        } else {
                            f.set.run("None".into());
                        }
                    }>{label}</button>
            })}
        </div>
    }
}

// ------------------------------------------------------------------ profit ---

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Robux,
    Percent,
}

/// How the bot reads a profit setting: None, Robux, or a share of your side
/// when it's between -1 and 1.
fn read_profit(value: &str) -> Option<(Unit, f64)> {
    let n = number(value)?;
    if n != 0.0 && n.abs() < 1.0 {
        Some((Unit::Percent, n * 100.0))
    } else {
        Some((Unit::Robux, n))
    }
}

/// What a profit setting asks for when you give items worth `base`:
/// a % of it, or Robux. None = no limit.
/// Which number a profit setting is about, from its name.
pub fn metric_of(key: &str) -> &'static str {
    let k = key.to_lowercase();
    if k.contains("algorithm") {
        "algo"
    } else if k.contains("rap") {
        "rap"
    } else if k.contains("value profit") || k.contains("value gain") && !k.contains("overall") {
        "value"
    } else {
        "overall"
    }
}

pub fn profit_amount(value: &str, base: f64) -> Option<f64> {
    read_profit(value).map(|(unit, n)| match unit {
        Unit::Percent => base * n / 100.0,
        Unit::Robux => n,
    })
}

/// One side of a profit range: amount, Robux or %, and "no limit".
#[component]
pub fn ProfitSide(f: Field, label: &'static str, none: &'static str) -> impl IntoView {
    let start = read_profit(&f.value.get_untracked());
    let unit = RwSignal::new(start.map_or(Unit::Robux, |(u, _)| u));
    let text = RwSignal::new(start.map_or(String::new(), |(_, n)| plain(n)));
    let problem = RwSignal::new(None::<&'static str>);
    let off = move || is_none(&f.value.get());

    // Undo / "Use default" change the value from outside: show it
    Effect::new(move |_| {
        let value = f.value.get();
        let shown = number(&text.get_untracked()).map(|n| match unit.get_untracked() {
            Unit::Percent => n / 100.0,
            Unit::Robux => n,
        });
        if shown != number(&value) {
            if let Some((u, n)) = read_profit(&value) {
                unit.set(u);
                text.set(plain(n));
            } else {
                text.set(String::new());
            }
            problem.set(None);
        }
    });

    let write = move || {
        let typed = text.get_untracked();
        let Some(n) = number(&typed) else {
            problem.set(Some("Needs a number"));
            return;
        };
        let value = match unit.get_untracked() {
            Unit::Percent if n.abs() >= 100.0 => {
                problem.set(Some("Keep it under 100%"));
                return;
            }
            Unit::Percent => n / 100.0,
            Unit::Robux if n != 0.0 && n.abs() < 1.0 => {
                problem.set(Some("Under 1 Robux? Use %"));
                return;
            }
            Unit::Robux => n,
        };
        problem.set(None);
        f.set.run(plain(value));
    };

    let percent = move || unit.get() == Unit::Percent;
    view! {
        <div class="profit-side" class:off=off>
            <span class="profit-label">{label}</span>
            <div class="segmented small unit-choice" role="radiogroup" aria-label=format!("{label}: Robux or percent")>
                <button type="button" role="radio" class:on=move || !percent() disabled=off
                    aria-checked=move || (!percent()).to_string()
                    on:click=move |_| { unit.set(Unit::Robux); write(); }>"Robux"</button>
                <button type="button" role="radio" class:on=percent disabled=off
                    aria-checked=move || percent().to_string()
                    on:click=move |_| { unit.set(Unit::Percent); write(); }>"Percent"</button>
            </div>
            <label class="profit-input" class:bad=move || problem.get().is_some()>
                <input type="text" inputmode="decimal" autocomplete="off" disabled=off
                    aria-label=label
                    placeholder=move || if off() { none } else { "0" }
                    prop:value=move || if off() { String::new() } else { text.get() }
                    on:input=move |ev| {
                        text.set(event_target_value(&ev));
                        write();
                    }/>
                <span class="unit">{move || if percent() { "%" } else { "R$" }}</span>
            </label>
            <button type="button" class="chip-toggle" class:on=off
                on:click=move |_| {
                    if off() {
                        if text.get_untracked().trim().is_empty() {
                            text.set("0".into());
                        }
                        write();
                    } else {
                        f.set.run("None".into());
                    }
                }>{none}</button>
            {move || match problem.get() {
                Some(p) => view! { <span class="field-error">{p}</span> }.into_any(),
                None if percent() && !off() => view! {
                    <span class="unit-hint">"Type 8 for 8%, not 0.08."</span>
                }.into_any(),
                None => ().into_any(),
            }}
        </div>
    }
}

#[component]
pub fn Profit(
    min: Field,
    max: Field,
    #[prop(optional)] metric: Option<&'static str>,
    /// The config section, so the example can check its other gains too.
    #[prop(optional, into)]
    section: Option<String>,
    /// Items you want ([Mass Sender]): the example can get them and find
    /// what to give.
    #[prop(optional)]
    want: Option<Field>,
) -> impl IntoView {
    let metric = metric.unwrap_or("overall");
    view! {
        <div class="profit">
            <ProfitSide f=min label="At least" none="Any"/>
            <ProfitSide f=max label="At most" none="No max"/>
            <ExampleTrade min=min max=max metric=metric section=section want=want/>
        </div>
    }
}

/// A made-up trade with real Rolimons items that fits the range, and its
/// breakdown. `metric`: which number the range is about ("overall",
/// "value", "rap"). "Show another" picks different items.
#[component]
fn ExampleTrade(
    min: Field,
    max: Field,
    metric: &'static str,
    section: Option<String>,
    want: Option<Field>,
) -> impl IntoView {
    use crate::ui::{num, signed};
    // Every gain the bot checks: this setting's own range, and the other
    // Min/Max pairs in the same section (with unsaved changes)
    let store = expect_context::<crate::Store>();
    let gains: Vec<(&'static str, &'static str, Option<(Field, Field)>)> = {
        let found = section.as_deref().and_then(|name| {
            store.doc.with_untracked(|d| d.as_ref().and_then(|d| d.sections.iter().find(|s| s.name == name).cloned()))
        });
        let settings: Vec<shared::Setting> =
            found.map(|s| s.blocks.into_iter().flat_map(|b| b.settings).collect()).unwrap_or_default();
        let pair = |m: &str| -> Option<(Field, Field)> {
            let find = |prefix: &str| {
                settings.iter().find(|s| {
                    let k = s.key.to_lowercase();
                    k.starts_with(prefix) && (k.contains("profit") || k.contains("gain")) && metric_of(&s.key) == m
                })
            };
            let (lo, hi) = (find("min ")?, find("max ")?);
            let name = section.as_deref()?;
            Some((crate::editors::field(name, lo), crate::editors::field(name, hi)))
        };
        [("overall", "Overall"), ("value", "Value"), ("rap", "RAP"), ("algo", "Algorithm")]
            .into_iter()
            .map(|(m, label)| (m, label, if m == metric { Some((min, max)) } else { pair(m) }))
            .collect()
    };
    let gains = StoredValue::new(gains);
    let seed = RwSignal::new(0u64);
    let example: RwSignal<Option<Result<shared::ProfitExample, String>>> = RwSignal::new(None);
    let from = expect_context::<ExampleAccount>();
    from.load();
    let show_more = RwSignal::new(false);
    let loading = RwSignal::new(true);
    // Get the wanted items (on unless turned off)
    let use_want = RwSignal::new(true);
    let wanted =
        move || want.filter(|_| use_want.get()).map(|w| split_list(&w.value.get()).join(",")).unwrap_or_default();
    Effect::new(move |_| {
        let (lo, hi, n, who, get) = (min.value.get(), max.value.get(), seed.get(), from.pick.get(), wanted());
        spawn_local(async move {
            // Wait for typing to pause
            gloo_timers::future::TimeoutFuture::new(300).await;
            // Gone (the section closed) or typed again: stop
            if min.value.try_get_untracked().as_ref() != Some(&lo)
                || max.value.try_get_untracked().as_ref() != Some(&hi)
            {
                return;
            }
            let account = who.map(|a| format!("&account={a}")).unwrap_or_default();
            let get =
                if get.is_empty() { String::new() } else { format!("&get={}", js_sys::encode_uri_component(&get)) };
            let url = format!(
                "/api/example?min={}&max={}&seed={n}&metric={metric}{account}{get}",
                js_sys::encode_uri_component(&lo),
                js_sys::encode_uri_component(&hi)
            );
            let _ = loading.try_set(true);
            let found = api::get::<shared::ProfitExample>(&url).await.map_err(|e| e.message);
            // A newer request took over: leave the spinner to it
            if (min.value.try_get_untracked(), max.value.try_get_untracked(), seed.try_get_untracked())
                != (Some(lo.clone()), Some(hi.clone()), Some(n))
            {
                return;
            }
            let _ = example.try_set(Some(found));
            let _ = loading.try_set(false);
        });
    });
    let tile = |i: &shared::ItemInfo| {
        view! {
            <div class="ex-item">
                <crate::editors::Thumb url=i.thumb.clone()/>
                <span class="ex-name">{i.name.clone()}</span>
                <span class="ex-value">{num(i.value)}</span>
            </div>
        }
    };
    let body = move |ex: shared::ProfitExample| -> AnyView {
        let algo = ex.algo.clone();
        let worth = move |m: &str, i: &shared::ItemInfo| -> i64 {
            match m {
                "value" => i.rolimons_value.unwrap_or(0),
                "rap" => i.rap,
                "algo" => algo.get(&i.id).copied().unwrap_or(i.rap),
                _ => i.value,
            }
        };
        let sum = move |side: &[shared::ItemInfo], m: &str| side.iter().map(|i| worth(m, i)).sum::<i64>();
        let range = match (ex.low, ex.high) {
            (Some(l), Some(h)) => format!("{} to {}", num(l), num(h)),
            (Some(l), None) => format!("{} or more", num(l)),
            (None, Some(h)) => format!("up to {}", num(h)),
            (None, None) => "anything".into(),
        };
        let pinned = ex.pinned_get;
        let empty = ex.get.is_empty() || ex.give.is_empty();
        view! {
                    <p class="ex-title">"Example trade"</p>
                    <div class="ex-row">
                        <div class="ex-side"><span class="ex-label">"You give"</span>
                            {if pinned && ex.give.is_empty() {
                                view! { <span class="muted small">"Nothing to give fits this range."</span> }.into_any()
                            } else {
                                ex.give.iter().map(tile).collect_view().into_any()
                            }}
                        </div>
                        <span class="ex-arrow" aria-hidden="true">"→"</span>
                        <div class="ex-side"><span class="ex-label">"You get"</span>
                            {if empty && !pinned {
                                view! { <span class="muted small">"Nothing fits: the max is below the min."</span> }.into_any()
                            } else {
                                ex.get.iter().map(tile).collect_view().into_any()
                            }}
                        </div>
                    </div>
                    {(!empty).then(|| view! {
                        <p class="ex-title">"Every gain the bot checks"</p>
                        <table class="gains ex-gains">
                            <thead><tr><th></th><th>"You give"</th><th>"You get"</th><th>"You win"</th><th>"Your setting"</th><th></th></tr></thead>
                            <tbody>
                                {gains.get_value().into_iter().map(|(key, label, range)| {
                                    let (give, get) = (sum(&ex.give, key), sum(&ex.get, key));
                                    let win = get - give;
                                    let this = key == metric;
                                    let check = move || {
                                        let (lo, hi) = match range {
                                            Some((a, b)) => (profit_amount(&a.value.get(), give as f64), profit_amount(&b.value.get(), give as f64)),
                                            None => (None, None),
                                        };
                                        let pass = lo.is_none_or(|l| win as f64 >= l) && hi.is_none_or(|h| win as f64 <= h);
                                        let n = |v: f64| signed(v.round() as i64);
                                        let needs = match (lo, hi) {
                                            (Some(l), Some(h)) => format!("{} to {}", n(l), n(h)),
                                            (Some(l), None) => format!("{} or more", n(l)),
                                            (None, Some(h)) => format!("up to {}", n(h)),
                                            (None, None) => "Any".into(),
                                        };
                                        view! {
                                            <td class="muted">{needs}</td>
                                            <td><span class=if pass { "pill on" } else { "pill bad" }>{if pass { "✓ passes" } else { "✗ fails" }}</span></td>
                                        }
                                    };
                                    let guessed = key == "algo" && ex.get.iter().chain(&ex.give).any(|i| !ex.algo.contains_key(&i.id));
                                    view! {
                                        <tr class:this=this>
                                            <th scope="row">{label}{guessed.then(|| view! { <span class="muted small">" ≈"</span> })}</th>
                                            <td>{num(give)}</td>
                                            <td>{num(get)}</td>
                                            <td class="win" class:up={win > 0} class:down={win < 0}>{signed(win)}</td>
                                            {check}
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    })}
                    {(!ex.more.is_empty()).then(|| {
                        let count = ex.more.len();
                        let give_total = sum(&ex.give, metric);
                        let get_total = sum(&ex.get, metric);
                        view! {
                            <button class="link ex-more-toggle" on:click=move |_| show_more.update(|v| *v = !*v)>
                                {move || if show_more.get() {
                                    format!("Hide the other {count} ways")
                                } else if pinned {
                                    format!("Show {count} other things you could give")
                                } else {
                                    format!("Show {count} other things you could get")
                                }}
                            </button>
                            <Show when=move || show_more.get()>
                                <ul class="ex-more">
                                    {ex.more.iter().map(|way| {
                                        let win = if pinned { get_total - sum(way, metric) } else { sum(way, metric) - give_total };
                                        view! {
                                            <li>
                                                <div class="ex-more-items">{way.iter().map(tile).collect_view()}</div>
                                                <span class="win" class:up={win > 0} class:down={win < 0}>{signed(win)}</span>
                                            </li>
                                        }
                                    }).collect_view()}
                                </ul>
                            </Show>
                        }
                    })}
                    <p class="muted small">{if pinned {
                        format!("To win in this range for what you want, you'd give {range}.")
                    } else {
                        format!("This setting lets the bot send trades where you get back {range} for what you give.")
                    }}
                        " " <button class="link" on:click=move |_| seed.update(|s| *s += 1)>"Show another"</button>
                    </p>
                }.into_any()
    };
    view! {
        <div class="example-trade">
            <div class="ex-from">
                <span class="muted small">"You give from"</span>
                <select on:change=move |ev| from.pick.set(event_target_value(&ev).parse().ok())
                    prop:value=move || from.pick.get().map(|a| a.to_string()).unwrap_or_default()>
                    <option value="">"Any items (made up)"</option>
                    {move || from.list.get().into_iter().map(|a| view! {
                        <option value=a.user_id.to_string()>{format!("{}'s inventory", a.username)}</option>
                    }).collect_view()}
                </select>
                {want.map(|w| view! {
                    <label class="check" class:hidden=move || split_list(&w.value.get()).is_empty()>
                        <input type="checkbox" prop:checked=move || use_want.get() on:change=move |ev| use_want.set(event_target_checked(&ev))/>
                        " You get the items you want"
                    </label>
                })}
            </div>
            {move || match (loading.get(), example.get()) {
                (true, None) => Some(view! { <crate::ui::LoadingTrade text="Making an example trade…"/> }.into_any()),
                (_, Some(Err(e))) => Some(view! { <p class="field-error">{e}</p> }.into_any()),
                (busy, Some(Ok(ex))) => Some(view! {
                    // The old one stays, dimmed, under a spinner until the new one is in
                    <div class="example-body" class:refreshing=busy>
                        {body(ex)}
                        {busy.then(|| view! { <p class="loading-text over"><span class="spinner"></span>"Making another…"</p> })}
                    </div>
                }.into_any()),
                (false, None) => None,
            }}
        </div>
    }
}

/// Whose items the example trades give: one of your accounts, or any
/// items. Shared by every example on the page.
#[derive(Clone, Copy)]
pub struct ExampleAccount {
    pub list: RwSignal<Vec<shared::Account>>,
    pub pick: RwSignal<Option<u64>>,
    loaded: RwSignal<bool>,
}

impl ExampleAccount {
    pub fn new() -> Self {
        ExampleAccount { list: RwSignal::new(Vec::new()), pick: RwSignal::new(None), loaded: RwSignal::new(false) }
    }

    fn load(&self) {
        if self.loaded.get_untracked() {
            return;
        }
        self.loaded.set(true);
        let list = self.list;
        spawn_local(async move {
            if let Ok(found) = api::get::<Vec<shared::Account>>("/api/accounts").await {
                let _ = list.try_set(found);
            }
        });
    }
}

// ---------------------------------------------------------- counts, copies ---

#[component]
fn Stepper(value: Signal<i64>, set: Callback<i64>, lo: i64, hi: i64) -> impl IntoView {
    view! {
        <span class="stepper">
            <button type="button" aria-label="Less" disabled=move || { value.get() <= lo }
                on:click=move |_| set.run((value.get_untracked() - 1).max(lo))>"−"</button>
            <span class="stepper-n">{move || value.get()}</span>
            <button type="button" aria-label="More" disabled=move || { value.get() >= hi }
                on:click=move |_| set.run((value.get_untracked() + 1).min(hi))>"+"</button>
        </span>
    }
}

/// Items per side: "2 to 4 items". Roblox allows 4 per side.
#[component]
pub fn Count(min: Field, max: Field) -> impl IntoView {
    let read = |f: Field| Signal::derive(move || number(&f.value.get()).map_or(1, |n| n as i64).clamp(1, 4));
    let (lo, hi) = (read(min), read(max));
    let set_lo = Callback::new(move |n: i64| {
        min.set.run(n.to_string());
        if n > hi.get_untracked() {
            max.set.run(n.to_string());
        }
    });
    let set_hi = Callback::new(move |n: i64| {
        max.set.run(n.to_string());
        if n < lo.get_untracked() {
            min.set.run(n.to_string());
        }
    });
    view! {
        <div class="visual-control">
            <div class="range">
                <Stepper value=lo set=set_lo lo=1 hi=4/>
                <span class="range-word">"to"</span>
                <Stepper value=hi set=set_hi lo=1 hi=4/>
                <span class="range-word">"items"</span>
            </div>
            // Four trade slots: always filled, maybe filled, never
            <div class="mini-slots" aria-hidden="true">
                {(1..=4).map(|n| view! {
                    <span class="mini-slot"
                        class:must=move || { n <= lo.get() }
                        class:may=move || { n > lo.get() && n <= hi.get() }
                        class:never=move || { n > hi.get() }></span>
                }).collect_view()}
            </div>
        </div>
    }
}

/// The config counts extra copies (0 = one copy); this shows copies.
#[component]
pub fn Copies(f: Field) -> impl IntoView {
    let copies = Signal::derive(move || number(&f.value.get()).map_or(1, |n| n as i64 + 1).max(1));
    let set = Callback::new(move |n: i64| f.set.run((n - 1).max(0).to_string()));
    view! {
        <div class="visual-control">
            <div class="range">
                <Stepper value=copies set=set lo=1 hi=20/>
                <span class="range-word">{move || if copies.get() == 1 { "copy" } else { "copies" }}</span>
            </div>
            // The copies it may own, then the one it won't take
            <div class="mini-slots" aria-hidden="true">
                {move || (0..copies.get().min(8)).map(|_| view! { <span class="mini-slot must"></span> }).collect_view()}
                <span class="mini-slot never crossed"></span>
            </div>
        </div>
    }
}

const DEMAND: &[&str] = &["Terrible", "Low", "Normal", "High", "Amazing"];

#[component]
pub fn Demand(f: Field) -> impl IntoView {
    let level = move || number(&f.value.get()).map(|n| n as i64);
    // A scale: levels below the minimum are blocked (red), the rest taken
    view! {
        <div class="demand-scale" role="radiogroup">
            {DEMAND.iter().enumerate().map(|(i, name)| {
                let i = i as i64;
                view! {
                    <button type="button" role="radio" class:on=move || level() == Some(i)
                        class:blocked=move || level().is_some_and(|l| i < l)
                        aria-checked=move || (level() == Some(i)).to_string()
                        on:click=move |_| f.set.run(i.to_string())>{*name}</button>
                }
            }).collect_view()}
        </div>
    }
}

// ----------------------------------------------------------------- choices ---

#[component]
pub fn Choice(f: Field, options: &'static [Opt]) -> impl IntoView {
    let picked = move |v: &str| f.value.get().trim().eq_ignore_ascii_case(v);
    let with_hints = options.iter().any(|o| !o.hint.is_empty());
    if !with_hints {
        return view! {
            <div class="segmented">
                {options.iter().map(|o| view! {
                    <button type="button" class:on=move || picked(o.value)
                        on:click=move |_| f.set.run(o.value.to_string())>{o.label}</button>
                }).collect_view()}
            </div>
        }
        .into_any();
    }
    view! {
        <div class="choice-cards">
            {options.iter().map(|o| view! {
                <button type="button" class="choice-card" class:on=move || picked(o.value)
                    on:click=move |_| f.set.run(o.value.to_string())>
                    <strong>{o.label}</strong>
                    <span>{o.hint}</span>
                </button>
            }).collect_view()}
        </div>
    }
    .into_any()
}

#[component]
pub fn Tags(f: Field, options: &'static [(&'static str, &'static str)]) -> impl IntoView {
    let has = move |tag: &str| split_list(&f.value.get()).iter().any(|t| t.eq_ignore_ascii_case(tag));
    view! {
        <div class="tag-row">
            {options.iter().map(|(value, label)| view! {
                <button type="button" class="tag" class:on=move || has(value)
                    on:click=move |_| {
                        let mut list = split_list(&f.value.get_untracked());
                        match list.iter().position(|t| t.eq_ignore_ascii_case(value)) {
                            Some(i) => { list.remove(i); }
                            None => list.push(value.to_string()),
                        }
                        f.set.run(join_list(&list));
                    }>{*label}</button>
            }).collect_view()}
        </div>
    }
}

/// Pick Trade By as named styles. Anything else is "Custom", edited in
/// All settings.
#[component]
pub fn Strategy(f: Field) -> impl IntoView {
    let store = expect_context::<Store>();
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let current = move || norm(&f.value.get());
    let custom = move || !STRATEGIES.iter().any(|(v, _, _)| norm(v) == current());
    view! {
        <div class="choice-cards">
            {STRATEGIES.iter().map(|(value, name, hint)| view! {
                <button type="button" class="choice-card" class:on=move || norm(value) == current()
                    on:click=move |_| f.set.run(value.to_string())>
                    <strong>{*name}</strong>
                    <span>{*hint}</span>
                </button>
            }).collect_view()}
            <Show when=custom>
                <div class="choice-card on custom">
                    <strong>"Custom"</strong>
                    <code>{move || f.value.get()}</code>
                    <a href="#/settings/picking-trades" on:click=move |_| {
                        store.go(crate::Route::Settings(Some("picking-trades".into())))
                    }>"Edit in Config"</a>
                </div>
            </Show>
        </div>
    }
}

// ----------------------------------------------------------------- webhook ---

#[component]
pub fn Webhook(f: Field) -> impl IntoView {
    let store = expect_context::<Store>();
    let testing = RwSignal::new(false);
    let result = RwSignal::new(None::<Result<(), String>>);
    let test = move |_| {
        let url = f.value.get_untracked();
        testing.set(true);
        result.set(None);
        spawn_local(async move {
            let body = WebhookTest { url };
            let answer = api::send::<()>(Method::POST, "/api/test-webhook", Some(&body)).await;
            if answer.is_ok() {
                store.say("Test sent. Check the Discord channel.");
            }
            let _ = result.try_set(Some(answer.map_err(|e| e.message)));
            let _ = testing.try_set(false);
        });
    };
    view! {
        <div class="webhook">
            <div class="webhook-row">
                <input type="url" autocomplete="off" spellcheck="false"
                    placeholder="https://discord.com/api/webhooks/…"
                    prop:value=move || f.value.get()
                    on:input=move |ev| {
                        result.set(None);
                        f.set.run(event_target_value(&ev).trim().to_string());
                    }/>
                <button type="button" class="btn small"
                    disabled=move || testing.get() || f.value.with(|v| v.trim().is_empty())
                    on:click=test>
                    {move || if testing.get() { "Sending…" } else { "Send test" }}
                </button>
            </div>
            {move || match result.get() {
                Some(Err(e)) => Some(view! { <span class="field-error">{e}</span> }.into_any()),
                Some(Ok(())) => Some(view! { <span class="field-ok">"Sent"</span> }.into_any()),
                None => None,
            }}
        </div>
    }
}

/// What the items-per-side settings allow, in trading words: upgrades (you
/// give more items for fewer, pricier ones), downgrades (fewer for more),
/// even trades; and one click to set each.
#[component]
pub fn UpgradeDowngrade(ymin: Field, ymax: Field, tmin: Field, tmax: Field) -> impl IntoView {
    let n = |f: Field| move || number(&f.value.get()).map_or(1, |n| n as i64).clamp(1, 4);
    let (ylo, yhi, tlo, thi) = (n(ymin), n(ymax), n(tmin), n(tmax));
    // An upgrade needs a trade where you give more items than you get
    let upgrade = move || yhi() > tlo();
    let downgrade = move || thi() > ylo();
    let even = move || ylo().max(tlo()) <= yhi().min(thi()) && yhi().min(thi()) >= 2;
    let set = move |y: (i64, i64), t: (i64, i64)| {
        ymin.set.run(y.0.to_string());
        ymax.set.run(y.1.to_string());
        tmin.set.run(t.0.to_string());
        tmax.set.run(t.1.to_string());
    };
    let is = move |y: (i64, i64), t: (i64, i64)| (ylo(), yhi(), tlo(), thi()) == (y.0, y.1, t.0, t.1);
    let pill = |label: &'static str, example: &'static str, on: Signal<bool>| {
        view! {
            <div class="ud-pill" class:on=move || on.get()>
                <span class="ud-mark">{move || if on.get() { "✓" } else { "✗" }}</span>
                <div><strong>{label}</strong><span class="muted small">{example}</span></div>
            </div>
        }
    };
    view! {
        <div class="upgrade-box">
            <p class="side-title">"Upgrades and downgrades"</p>
            <div class="ud-pills">
                {pill("Upgrades", "give more items for fewer, pricier ones (3 for 1)", Signal::derive(upgrade))}
                {pill("Downgrades", "give fewer items for more, cheaper ones (1 for 3)", Signal::derive(downgrade))}
                {pill("Even", "same number each side (2 for 2)", Signal::derive(even))}
            </div>
            <div class="ud-presets">
                <span class="muted small">"Set it to:"</span>
                <button class="btn small" class:primary=move || is((2, 4), (1, 1)) on:click=move |_| set((2, 4), (1, 1))>"Upgrades only"</button>
                <button class="btn small" class:primary=move || is((1, 1), (2, 4)) on:click=move |_| set((1, 1), (2, 4))>"Downgrades only"</button>
                <button class="btn small" class:primary=move || is((1, 4), (1, 4)) on:click=move |_| set((1, 4), (1, 4))>"Both"</button>
            </div>
            <p class="muted small">"1-for-1 trades are never sent. More items per side means many more trades to check, so searching is slower."</p>
        </div>
    }
}
