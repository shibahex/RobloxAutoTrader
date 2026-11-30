//! One row per setting: its name, the right control for its kind, and what
//! changed. Every control writes to Store::edits; nothing is saved until the
//! save bar's button.

use std::collections::HashMap;

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{ItemInfo, Kind, PickOption, Setting};

use crate::{api, Store};

pub fn is_none(value: &str) -> bool {
    matches!(value.trim().to_lowercase().as_str(), "none" | "null" | "")
}

pub fn is_number(value: &str) -> bool {
    value.trim().replace([',', '_'], "").parse::<f64>().is_ok_and(f64::is_finite)
}

pub fn split_list(value: &str) -> Vec<String> {
    if is_none(value) {
        return Vec::new();
    }
    value.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

pub fn join_list(values: &[String]) -> String {
    if values.is_empty() {
        "None".into()
    } else {
        values.join(", ")
    }
}

/// Same meaning written differently (true / True, 1,500 / 1500).
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let num = |s: &str| s.replace([',', '_'], "").parse::<f64>().ok();
    matches!((num(a), num(b)), (Some(x), Some(y)) if x == y) || (is_none(a) && is_none(b))
}

/// A setting's value as the page has it (edited or saved), and a way to set it.
#[derive(Clone, Copy)]
pub struct Field {
    pub value: Memo<String>,
    pub set: Callback<String>,
}

pub fn field(section: &str, setting: &Setting) -> Field {
    let store = expect_context::<Store>();
    let id = (section.to_string(), setting.key.clone());
    let saved = setting.value.clone();
    let (read_id, read_saved) = (id.clone(), saved.clone());
    let value =
        Memo::new(move |_| store.edits.with(|e| e.get(&read_id).cloned()).unwrap_or_else(|| read_saved.clone()));
    let set = Callback::new(move |new: String| {
        store.save_error.set(None);
        store.edits.update(|e| {
            if same(&new, &saved) {
                e.remove(&id);
            } else {
                e.insert(id.clone(), new);
            }
        });
    });
    Field { value, set }
}

/// A setting's name in plain words, for people who don't know the bot.
/// config.cfg's own name still shows under it.
pub fn plain_name(key: &str) -> Option<&'static str> {
    Some(match key.to_lowercase().as_str() {
        "skip value profit if no valued items" => "Allow trades with only RAP items (skip the Value check)",
        "algorithm for valued items" => "How valued items count in Algorithm profit",
        "add robux" => "Add Robux to trades",
        "max robux" => "Most Robux to add",
        "robux divider" => "Robux added = RAP difference divided by",
        "min overall score" => "Lowest Overall score",
        "max overall score" => "Highest Overall score",
        "min rap score" => "Lowest RAP score",
        "max rap score" => "Highest RAP score",
        "min trade value" => "Whole trade's value, at least",
        "min trade rap" => "Whole trade's RAP, at least",
        "receive faces" => "Trade for faces",
        "receive gears" => "Trade for gears",
        "max seconds per account" => "Seconds searching per round",
        "max seconds per trader" => "Seconds searching per person",
        "stop after passing trades" => "Stop searching after this many good trades",
        "pick trade by" => "Which good trade to send",
        "outbound variety" => "Spread your items across sent trades",
        "never give" => "Never give these items",
        "never receive" => "Never take these items",
        "max duplicates owned" => "Most copies of one item you'll own",
        "max duplicates from trader" => "Most copies of one item from one person",
        "min demand" => "Lowest demand you'll take",
        "min daily sales" => "RAP items: fewest sales a day",
        "max days between sales" => "RAP items: most days between sales",
        "scan type" => "Whose owners to look for",
        "scan rares" => "Include rare items when looking for owners",
        "scrape rolimon ads" => "Trade people posting Rolimons trade ads",
        "min trader items" => "Skip people with fewer items than",
        "max trader value" => "Skip people worth more than",
        "default cooldown days" => "Wait after any trade (days)",
        "declined cooldown days" => "Wait after a decline (days)",
        "expired cooldown days" => "Wait after no answer (days)",
        "accepted cooldown days" => "Wait after an accept (days)",
        "max declines" => "Give up on someone after this many declines",
        "prefer online" => "Trade people who are online first",
        "max items on hold" => "Skip people with more items on hold than",
        "check rolimons profile" => "Look at people's Rolimons profiles",
        "daily trade limit" => "Most trades a day",
        "max trades per hour" => "Most trades an hour",
        "check every minutes" => "How often to check (minutes)",
        "accept good trades" => "Accept trades that are good enough",
        "counter" => "Counter trades that aren't good enough",
        "skip countering wins" => "Leave trades you already win",
        "decline if no counter" => "Decline when no counter works",
        "never decline" => "Never decline anything",
        "lower profit if no counter" => "Accept a smaller win to find a counter",
        "max robux to pay" => "Most Robux a trade may ask from you",
        "max counters per trader" => "Stop countering someone after this many counters",
        "overall and rap cancel offset" => "Cancel a sent trade when its win drops this far",
        "algorithm cancel offset" => "Cancel a sent trade when its Algorithm win drops this far",
        "keep trades on config change" => "Keep sent trades when you change settings",
        "cancel if receiving projected" => "Cancel sent trades that would get you a pushed-up item",
        "cancel if sending projected" => "Cancel sent trades that give away a pushed-up item",
        "use rolimons projected flag" => "Trust Rolimons' projected flag",
        "prioritize sending projecteds" => "Give away your pushed-up items first",
        "min price difference" => "Price this far from RAP = pushed up",
        _ => return None,
    })
}

#[component]
pub fn SettingRow(section: String, setting: Setting) -> impl IntoView {
    let store = expect_context::<Store>();
    let f = field(&section, &setting);
    let saved = setting.value.clone();
    let default = setting.default.clone();
    let key = setting.key.clone();
    let id = (section.clone(), setting.key.clone());
    let changed = {
        let id = id.clone();
        Memo::new(move |_| store.edits.with(|e| e.contains_key(&id)))
    };
    let failed = {
        let (section, key) = id.clone();
        move || {
            store.save_error.with(|e| {
                e.as_ref().is_some_and(|e| {
                    e.section.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(&section))
                        && e.key.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(&key))
                })
            })
        }
    };
    let row_id = format!("set-{}", crate::slug(&format!("{section} {key}")));

    // "Default: 5 · Use default" when it's been changed from the default
    let default_hint = {
        let default = default.clone();
        move || {
            let default = default.clone()?;
            let current = f.value.get();
            if same(&current, &default) || changed.get() {
                return None;
            }
            let shown = if default.is_empty() { "empty".to_string() } else { default.clone() };
            Some(view! {
                <span class="hint">
                    "Default " <code>{shown}</code> " · "
                    <button class="link" on:click=move |_| f.set.run(default.clone())>"Use default"</button>
                </span>
            })
        }
    };
    let was = move || {
        changed.get().then(|| {
            let saved = saved.clone();
            let shown = if saved.is_empty() { "empty".to_string() } else { saved.clone() };
            view! {
                <span class="hint changed-hint">
                    "Was " <code>{shown}</code> " · "
                    <button class="link" on:click=move |_| f.set.run(saved.clone())>"Undo"</button>
                </span>
            }
        })
    };

    view! {
        <div class="row" id=row_id.clone() class:changed=changed class:failed=failed>
            <div class="row-label">
                <label for=format!("{row_id}-input")>{plain_name(&key).map(str::to_string).unwrap_or_else(|| key.clone())}</label>
                {plain_name(&key).map(|_| view! { <span class="hint raw-names">{key.clone()}</span> })}
                {default_hint}
                {was}
            </div>
            <div class="row-control">
                <Editor kind=setting.kind.clone() f=f input_id=format!("{row_id}-input")/>
            </div>
        </div>
    }
}

/// The editor for a setting of this kind (also used for mass configs).
#[component]
pub fn Editor(kind: Kind, f: Field, input_id: String) -> impl IntoView {
    match kind {
        Kind::Bool => view! { <Switch f=f input_id=input_id/> }.into_any(),
        Kind::Choice { options } => view! { <Choice f=f options=options input_id=input_id/> }.into_any(),
        Kind::Number { nullable } => view! { <Number f=f nullable=nullable input_id=input_id/> }.into_any(),
        Kind::Items => view! { <Items f=f input_id=input_id/> }.into_any(),
        Kind::Tags { options } => view! { <Tags f=f options=options/> }.into_any(),
        Kind::Pick { options } => view! { <Pick f=f options=options/> }.into_any(),
        Kind::Text => view! { <Text f=f input_id=input_id/> }.into_any(),
    }
}

#[component]
fn Switch(f: Field, input_id: String) -> impl IntoView {
    let on = move || f.value.get().trim().eq_ignore_ascii_case("true");
    view! {
        <label class="switch">
            <input type="checkbox" role="switch" id=input_id
                prop:checked=on
                on:change=move |ev| {
                    f.set.run(if event_target_checked(&ev) { "True" } else { "False" }.into())
                }/>
            <span class="switch-track" aria-hidden="true"><span class="switch-thumb"></span></span>
            <span class="switch-text">{move || if on() { "On" } else { "Off" }}</span>
        </label>
    }
}

/// A few short options: side by side. More: a dropdown.
#[component]
fn Choice(f: Field, options: Vec<String>, input_id: String) -> impl IntoView {
    let picked = move |o: &str| f.value.get().trim().eq_ignore_ascii_case(o);
    if options.len() <= 3 && options.iter().all(|o| o.len() <= 16) {
        return view! {
            <div class="segmented" role="radiogroup" id=input_id>
                {options.into_iter().map(|o| {
                    let (check, label, value) = (o.clone(), o.clone(), o.clone());
                    view! {
                        <button type="button" role="radio"
                            class:on=move || picked(&check)
                            aria-checked=move || picked(&label).to_string()
                            on:click=move |_| f.set.run(value.clone())>
                            {o}
                        </button>
                    }
                }).collect_view()}
            </div>
        }
        .into_any();
    }
    view! {
        <select id=input_id on:change=move |ev| f.set.run(event_target_value(&ev))>
            {options.into_iter().map(|o| {
                let (check, value) = (o.clone(), o.clone());
                view! { <option value=value selected=move || picked(&check)>{o}</option> }
            }).collect_view()}
        </select>
    }
    .into_any()
}

#[component]
fn Number(f: Field, nullable: bool, input_id: String) -> impl IntoView {
    // The last number typed, to bring back when None is switched off again
    let last = RwSignal::new(f.value.get_untracked());
    let off = move || is_none(&f.value.get());
    let bad = move || !off() && !is_number(&f.value.get());
    view! {
        <div class="number">
            <input type="text" inputmode="decimal" autocomplete="off" id=input_id
                class:bad=bad
                disabled=off
                placeholder=move || if off() { "None" } else { "" }
                prop:value=move || if off() { String::new() } else { f.value.get() }
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    last.set(v.clone());
                    f.set.run(v);
                }/>
            {nullable.then(|| view! {
                <button type="button" class="none-toggle" class:on=off
                    title="None: the note above says what None does here"
                    aria-pressed=move || off().to_string()
                    on:click=move |_| {
                        if off() {
                            let back = last.get_untracked();
                            f.set.run(if is_number(&back) { back } else { "0".into() });
                        } else {
                            f.set.run("None".into());
                        }
                    }>"None"</button>
            })}
            <Show when=bad>
                <span class="field-error">"Needs a number"</span>
            </Show>
        </div>
    }
}

#[component]
fn Text(f: Field, input_id: String) -> impl IntoView {
    view! {
        <input type="text" class="text" id=input_id autocomplete="off" spellcheck="false"
            prop:value=move || f.value.get()
            on:input=move |ev| f.set.run(event_target_value(&ev))/>
    }
}

#[component]
fn Tags(f: Field, options: Vec<String>) -> impl IntoView {
    let has = move |tag: &str| split_list(&f.value.get()).iter().any(|t| t.eq_ignore_ascii_case(tag));
    view! {
        <div class="tags">
            {options.into_iter().map(|tag| {
                let (check, aria, toggle) = (tag.clone(), tag.clone(), tag.clone());
                view! {
                    <button type="button" class="tag" class:on=move || has(&check)
                        aria-pressed=move || has(&aria).to_string()
                        on:click=move |_| {
                            let mut list = split_list(&f.value.get_untracked());
                            if let Some(i) = list.iter().position(|t| t.eq_ignore_ascii_case(&toggle)) {
                                list.remove(i);
                            } else {
                                list.push(toggle.clone());
                            }
                            f.set.run(join_list(&list));
                        }>
                        {tag}
                    </button>
                }
            }).collect_view()}
        </div>
    }
}

/// Item IDs as named chips, plus a search box (Rolimons names, acronyms or IDs).
#[component]
pub fn Items(f: Field, input_id: String) -> impl IntoView {
    let names: RwSignal<HashMap<String, ItemInfo>> = RwSignal::new(HashMap::new());
    let query = RwSignal::new(String::new());
    let results: RwSignal<Vec<ItemInfo>> = RwSignal::new(Vec::new());
    let lookup_error = RwSignal::new(None::<String>);

    // Names for the IDs already there
    let ids = split_list(&f.value.get_untracked());
    if !ids.is_empty() {
        spawn_local(async move {
            let url = format!("/api/items?ids={}", ids.join(","));
            if let Ok(found) = api::get::<Vec<ItemInfo>>(&url).await {
                names.try_update(|n| n.extend(found.into_iter().map(|i| (i.id.clone(), i))));
            }
        });
    }

    let search = move |text: String| {
        query.set(text.clone());
        if text.trim().len() < 2 {
            results.set(Vec::new());
            return;
        }
        spawn_local(async move {
            // Wait for typing to pause
            gloo_timers::future::TimeoutFuture::new(250).await;
            if query.get_untracked() != text {
                return;
            }
            let url = format!("/api/items?q={}", encode(&text));
            match api::get::<Vec<ItemInfo>>(&url).await {
                Ok(found) if query.get_untracked() == text => {
                    lookup_error.try_set(None);
                    results.try_set(found);
                }
                Ok(_) => {}
                Err(e) => {
                    lookup_error.try_set(Some(e.message));
                }
            }
        });
    };
    let add = move |item: ItemInfo| {
        let mut list = split_list(&f.value.get_untracked());
        if !list.contains(&item.id) {
            list.push(item.id.clone());
        }
        names.update(|n| {
            n.insert(item.id.clone(), item);
        });
        f.set.run(join_list(&list));
        query.set(String::new());
        results.set(Vec::new());
    };

    view! {
        <div class="items">
            <div class="chips">
                {move || {
                    let list = split_list(&f.value.get());
                    if list.is_empty() {
                        return view! { <span class="muted small">"None"</span> }.into_any();
                    }
                    list.into_iter().map(|id| {
                        let info = names.with(|n| n.get(&id).cloned());
                        let name = info.as_ref().map(|i| i.name.clone());
                        let thumb = info.and_then(|i| i.thumb);
                        let remove = id.clone();
                        view! {
                            <span class="chip">
                                <Thumb url=thumb/>
                                <span class="chip-name">{name.unwrap_or_else(|| format!("Item {id}"))}</span>
                                <button type="button" class="chip-x" aria-label=format!("Remove {id}")
                                    on:click=move |_| {
                                        let list: Vec<String> = split_list(&f.value.get_untracked())
                                            .into_iter().filter(|x| *x != remove).collect();
                                        f.set.run(join_list(&list));
                                    }>"×"</button>
                            </span>
                        }
                    }).collect_view().into_any()
                }}
            </div>
            <div class="item-search">
                <input type="search" id=input_id placeholder="Add an item: name, acronym or ID"
                    autocomplete="off"
                    prop:value=move || query.get()
                    on:input=move |ev| search(event_target_value(&ev))/>
                <Show when=move || !results.with(Vec::is_empty)>
                    <ul class="results" role="listbox">
                        {move || results.get().into_iter().map(|item| {
                            let pick = item.clone();
                            view! {
                                <li role="option">
                                    <button type="button" on:click=move |_| add(pick.clone())>
                                        <Thumb url=item.thumb.clone()/>
                                        <span>{item.name.clone()}</span>
                                        {(!item.acronym.is_empty()).then(|| view! {
                                            <span class="muted">{item.acronym.clone()}</span>
                                        })}
                                        <span class="num">{format_value(item.value)}</span>
                                    </button>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </Show>
                {move || lookup_error.get().map(|e| view! { <span class="field-error">{e}</span> })}
            </div>
        </div>
    }
}

/// An item picture, or a plain square while there's none.
#[component]
pub fn Thumb(url: Option<String>) -> impl IntoView {
    match url {
        Some(url) => view! { <img class="thumb" src=url alt="" loading="lazy"/> }.into_any(),
        None => view! { <span class="thumb blank"></span> }.into_any(),
    }
}

pub fn format_value(value: i64) -> String {
    let digits = value.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if value < 0 {
        format!("-{out}")
    } else {
        out
    }
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Pick Trade By: one option, a tie-break chain (a + b) or a blend.
#[component]
fn Pick(f: Field, options: Vec<PickOption>) -> impl IntoView {
    let parts = move || {
        let text = f.value.get();
        let text = text.trim();
        let blend = text.to_lowercase().starts_with("blend:");
        let body = if blend { &text[6..] } else { text };
        let names: Vec<String> =
            body.split([',', '+']).map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect();
        (blend, names)
    };
    let write = move |blend: bool, names: Vec<String>| {
        f.set.run(if blend && names.len() > 1 { format!("blend: {}", names.join(", ")) } else { names.join(" + ") });
    };
    let help: HashMap<String, String> = options.iter().map(|o| (o.name.clone(), o.help.clone())).collect();
    let help = StoredValue::new(help);
    let options = StoredValue::new(options);

    view! {
        <div class="pick">
            <ol class="pick-list">
                {move || {
                    let (blend, names) = parts();
                    let count = names.len();
                    names.clone().into_iter().enumerate().map(|(i, name)| {
                        let explain = help.with_value(|h| h.get(&name).cloned()).unwrap_or_default();
                        let rest = names.clone();
                        let up = names.clone();
                        view! {
                            <li>
                                <span class="pick-rank">{i + 1}</span>
                                <span class="pick-name">
                                    <code>{name.clone()}</code>
                                    <span class="muted small">{explain}</span>
                                </span>
                                <span class="pick-actions">
                                    {(i > 0).then(|| view! {
                                        <button type="button" class="icon" aria-label="Move up"
                                            on:click=move |_| {
                                                let mut list = up.clone();
                                                list.swap(i, i - 1);
                                                write(blend, list);
                                            }>"↑"</button>
                                    })}
                                    {(count > 1).then(|| view! {
                                        <button type="button" class="icon" aria-label="Remove"
                                            on:click=move |_| {
                                                let mut list = rest.clone();
                                                list.remove(i);
                                                write(blend, list);
                                            }>"×"</button>
                                    })}
                                </span>
                            </li>
                        }
                    }).collect_view()
                }}
            </ol>
            <div class="pick-add">
                <select aria-label="Add a rule" on:change=move |ev| {
                    let name = event_target_value(&ev);
                    // Back to "Add another rule…" for the next pick
                    event_target::<web_sys::HtmlSelectElement>(&ev).set_value("");
                    if name.is_empty() { return; }
                    let (blend, mut names) = parts();
                    if !names.contains(&name) {
                        names.push(name);
                    }
                    write(blend, names);
                }>
                    <option value="" selected=true>"Add another rule…"</option>
                    {options.with_value(|o| o.iter().map(|o| view! {
                        <option value=o.name.clone()>{format!("{} — {}", o.name, o.help)}</option>
                    }).collect_view())}
                </select>
                <Show when=move || { parts().1.len() > 1 }>
                    <div class="segmented small" role="radiogroup" aria-label="How rules combine">
                        <button type="button" role="radio" class:on=move || !parts().0
                            on:click=move |_| { let (_, n) = parts(); write(false, n); }>
                            "First decides, next breaks ties"
                        </button>
                        <button type="button" role="radio" class:on=move || parts().0
                            on:click=move |_| { let (_, n) = parts(); write(true, n); }>
                            "Blend them"
                        </button>
                    </div>
                </Show>
            </div>
        </div>
    }
}
