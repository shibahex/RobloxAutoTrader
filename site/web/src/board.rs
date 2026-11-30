//! A trade board like Rolimons' ad maker: two sides of item slots with
//! their totals, and a picker under it ("Add to Offer" from your inventory,
//! "Add to Request" from every item). Used by Trade ads and Mass send.
//!
//! Each side is an editors::Field holding item ids ("1, 2"), so the same
//! board edits config.cfg (through the save bar) or a page's own state.

use std::collections::HashMap;

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, ItemInfo, OwnedItem};

use crate::api;
use crate::editors::{join_list, split_list, Field, Thumb};
use crate::ui::{load_accounts, num, AccountChip, People, Problem};

/// Item info by id, shared by a page's board, picker and previews.
pub type Infos = RwSignal<HashMap<String, ItemInfo>>;

/// A Field over a page's own string (not config.cfg).
pub fn local_field(start: impl Into<String>) -> (RwSignal<String>, Field) {
    let value = RwSignal::new(start.into());
    let field = Field { value: Memo::new(move |_| value.get()), set: Callback::new(move |v: String| value.set(v)) };
    (value, field)
}

/// Loads info for ids the page doesn't know yet.
pub fn know(infos: Infos, ids: Vec<String>) {
    let missing: Vec<String> = ids.into_iter().filter(|id| infos.with_untracked(|i| !i.contains_key(id))).collect();
    if missing.is_empty() {
        return;
    }
    spawn_local(async move {
        if let Ok(found) = api::get::<Vec<ItemInfo>>(&format!("/api/items?ids={}", missing.join(","))).await {
            let _ = infos.try_update(|i| i.extend(found.into_iter().map(|x| (x.id.clone(), x))));
        }
    });
}

fn push(f: Field, id: &str, max: usize) -> bool {
    let mut list = split_list(&f.value.get_untracked());
    if list.len() >= max {
        return false;
    }
    if max != usize::MAX || !list.iter().any(|x| x == id) {
        list.push(id.to_string());
        f.set.run(join_list(&list));
    }
    true
}

fn remove_at(f: Field, at: usize) {
    let mut list = split_list(&f.value.get_untracked());
    if at < list.len() {
        list.remove(at);
        f.set.run(join_list(&list));
    }
}

/// One side: slots (filled ones click to remove), then Value and RAP.
#[component]
fn Side(
    title: &'static str,
    f: Field,
    infos: Infos,
    /// Slots shown (4 for an ad); usize::MAX = as many as needed plus one
    max: usize,
    #[prop(optional)] tags: Option<Field>,
    /// The picker's tab, and which one adds to this side: its "+" slots
    /// switch the picker here
    picker: Option<(RwSignal<usize>, usize)>,
) -> impl IntoView {
    Effect::new(move |_| know(infos, split_list(&f.value.get())));
    let pick_here = move || {
        if let Some((tab, n)) = picker {
            tab.set(n);
            // Bring the picker's search box up, ready to type
            if let Some(input) = document().query_selector(".picker-search input").ok().flatten() {
                use wasm_bindgen::JsCast;
                if let Ok(input) = input.dyn_into::<web_sys::HtmlElement>() {
                    let _ = input.focus();
                    input.scroll_into_view_with_bool(false);
                }
            }
        }
    };
    let picking = move || picker.is_some_and(|(tab, n)| tab.get() == n);
    let totals = move || {
        infos.with(|i| {
            split_list(&f.value.get())
                .iter()
                .filter_map(|id| i.get(id))
                .fold((0, 0), |(v, r), item| (v + item.rolimons_value.unwrap_or(0), r + item.rap))
        })
    };
    view! {
        <div class="board-side" class:picking=picking>
            <p class="board-title">
                {title}
                {picker.is_some().then(|| view! {
                    <button type="button" class="add-here" title=format!("Add to {title}") on:click=move |_| pick_here()>"+ Add"</button>
                })}
            </p>
            <div class="slots">
                {move || {
                    let ids = split_list(&f.value.get());
                    let tag_list = tags.map(|t| split_list(&t.value.get())).unwrap_or_default();
                    let used = ids.len() + tag_list.len();
                    let empty = if max == usize::MAX { 1 } else { max.saturating_sub(used) };
                    let filled = ids.into_iter().enumerate().map(|(n, id)| {
                        let info = infos.with(|i| i.get(&id).cloned());
                        view! {
                            <button type="button" class="slot filled" title="Click to take it out"
                                on:click=move |_| remove_at(f, n)>
                                <Thumb url=info.as_ref().and_then(|i| i.thumb.clone())/>
                                <span class="slot-name">{info.as_ref().map(|i| i.name.clone()).unwrap_or_else(|| format!("Item {id}"))}</span>
                                <span class="slot-value">{info.map(|i| num(i.value)).unwrap_or_default()}</span>
                            </button>
                        }
                    }).collect_view();
                    let tag_slots = tag_list.into_iter().enumerate().map(|(n, tag)| {
                        let t = tags.expect("tags shown only with a tags field");
                        view! {
                            <button type="button" class="slot filled tag-slot" title="Click to take it out"
                                on:click=move |_| remove_at(t, n)>
                                <span class="tag-mark">{tag.clone()}</span>
                            </button>
                        }
                    }).collect_view();
                    let empties = (0..empty).map(|_| match picker {
                        Some(_) => view! {
                            <button type="button" class="slot empty add" aria-label=format!("Add to {title}")
                                on:click=move |_| pick_here()>"+"</button>
                        }.into_any(),
                        None => view! { <span class="slot empty"></span> }.into_any(),
                    }).collect_view();
                    view! { {filled}{tag_slots}{empties} }
                }}
            </div>
            <dl class="board-totals">
                <div><dt>"Value"</dt><dd class="v">{move || num(totals().0)}</dd></div>
                <div><dt>"RAP"</dt><dd class="r">{move || num(totals().1)}</dd></div>
            </dl>
        </div>
    }
}

/// The board: left side, the action in the middle, right side.
#[component]
pub fn Board(
    left_title: &'static str,
    left: Field,
    right_title: &'static str,
    right: Field,
    infos: Infos,
    max: usize,
    #[prop(optional)] tags: Option<Field>,
    /// The Picker's tab, shared so each side's "+" opens it on that side.
    #[prop(optional)]
    tab: Option<RwSignal<usize>>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="board">
            <Side title=left_title f=left infos=infos max=max picker=tab.map(|t| (t, 0))/>
            <div class="board-action">{children()}</div>
            {match tags {
                Some(t) => view! { <Side title=right_title f=right infos=infos max=max tags=t picker=tab.map(|x| (x, 1))/> }.into_any(),
                None => view! { <Side title=right_title f=right infos=infos max=max picker=tab.map(|x| (x, 1))/> }.into_any(),
            }}
        </div>
    }
}

/// Request tags on Rolimons ads.
pub const AD_TAGS: &[&str] =
    &["any", "demand", "rares", "robux", "upgrade", "downgrade", "wishlist", "projecteds", "adds"];

/// "Add to Offer" (an account's inventory) / "Add to Request" (any item).
#[component]
pub fn Picker(
    left_label: &'static str,
    left: Field,
    right_label: &'static str,
    right: Field,
    infos: Infos,
    max: usize,
    /// Whose inventory "Add to left" shows. None = pick here.
    account: RwSignal<Option<u64>>,
    #[prop(optional)] tags: Option<Field>,
    /// Show account chips to switch inventories.
    #[prop(optional)]
    choose_account: bool,
    /// Shared with the Board's "+" slots.
    #[prop(optional)]
    tab: Option<RwSignal<usize>>,
    /// The other person: "Add to right" lists their inventory (read with
    /// `account`'s cookie). 0 / None = search any item only.
    #[prop(optional, into)]
    their: Option<Signal<u64>>,
    /// Load their inventory right away (a counter: you asked by opening it)
    /// instead of on a "Show their inventory" click.
    #[prop(optional)]
    load_their_now: bool,
) -> impl IntoView {
    let tab = tab.unwrap_or_else(|| RwSignal::new(0usize));
    let search = RwSignal::new(String::new());
    let inventory: RwSignal<Option<Result<Vec<OwnedItem>, String>>> = RwSignal::new(None);
    let results: RwSignal<Vec<ItemInfo>> = RwSignal::new(Vec::new());
    let full = RwSignal::new(None::<&'static str>);
    let accounts: RwSignal<Vec<Account>> = RwSignal::new(Vec::new());
    let people = People::new();
    let their_inv: RwSignal<Option<Result<Vec<OwnedItem>, String>>> = RwSignal::new(None);
    let load_theirs = move || {
        let (Some(me), Some(them)) = (account.get_untracked(), their.map(|t| t.get_untracked()).filter(|t| *t != 0))
        else {
            their_inv.set(None);
            return;
        };
        their_inv.set(None);
        spawn_local(async move {
            let found =
                api::get::<Vec<OwnedItem>>(&format!("/api/inventory/{me}?of={them}")).await.map_err(|e| e.message);
            if let Ok(list) = &found {
                let _ = infos.try_update(|i| i.extend(list.iter().map(|o| (o.item.id.clone(), o.item.clone()))));
            }
            let _ = their_inv.try_set(Some(found));
        });
    };
    // Asked for, not loaded on its own: it's Roblox calls the bot shares
    let asked = RwSignal::new(load_their_now);
    if let Some(t) = their {
        Effect::new(move |_| {
            t.track();
            if asked.get_untracked() {
                load_theirs();
            } else {
                their_inv.set(None);
            }
        });
    }
    // Switched from the board: search the other list
    Effect::new(move |prev: Option<usize>| {
        let now = tab.get();
        if prev.is_some_and(|p| p != now) {
            results.set(Vec::new());
        }
        now
    });

    let load_inventory = move || {
        let Some(id) = account.get_untracked() else { return };
        inventory.set(None);
        spawn_local(async move {
            let found = api::get::<Vec<OwnedItem>>(&format!("/api/inventory/{id}")).await.map_err(|e| e.message);
            if let Ok(list) = &found {
                let _ = infos.try_update(|i| i.extend(list.iter().map(|o| (o.item.id.clone(), o.item.clone()))));
            }
            let _ = inventory.try_set(Some(found));
        });
    };
    Effect::new(move |_| {
        if account.get().is_some() {
            load_inventory();
        }
    });
    if choose_account {
        load_accounts(accounts, people, move |list| {
            if account.get_untracked().is_none() {
                account.set(list.first().map(|a| a.user_id));
            }
        });
    }

    let find = move |text: String| {
        search.set(text.clone());
        if tab.get_untracked() != 1 || text.trim().len() < 2 {
            results.set(Vec::new());
            return;
        }
        spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(250).await;
            if search.get_untracked() != text {
                return;
            }
            if let Ok(found) =
                api::get::<Vec<ItemInfo>>(&format!("/api/items?q={}", js_sys::encode_uri_component(&text))).await
            {
                if search.get_untracked() == text {
                    let _ = infos.try_update(|i| i.extend(found.iter().map(|x| (x.id.clone(), x.clone()))));
                    let _ = results.try_set(found);
                }
            }
        });
    };
    let add = move |side: Field, id: String, name: &'static str| {
        full.set(None);
        if !push(side, &id, max) {
            full.set(Some(name));
        }
    };
    let room_right = move || {
        let used = split_list(&right.value.get()).len() + tags.map(|t| split_list(&t.value.get()).len()).unwrap_or(0);
        max == usize::MAX || used < max
    };

    view! {
        <div class="picker">
            <div class="picker-tabs" role="tablist">
                <button role="tab" class:on=move || tab.get() == 0
                    on:click=move |_| { tab.set(0); results.set(Vec::new()); }>{left_label}</button>
                <button role="tab" class:on=move || tab.get() == 1
                    on:click=move |_| { tab.set(1); let s = search.get_untracked(); find(s); }>{right_label}</button>
            </div>
            {choose_account.then(|| view! {
                <Show when=move || tab.get() == 0>
                    <div class="account-picker">
                        {move || accounts.get().into_iter().map(|a| {
                            let id = a.user_id;
                            view! { <AccountChip id=id name=a.username people=people
                                on=move || account.get() == Some(id)
                                pick=move |_| account.set(Some(id))/> }
                        }).collect_view()}
                    </div>
                </Show>
            })}
            <div class="picker-search">
                <input type="search" autocomplete="off"
                    placeholder=move || if tab.get() == 0 {
                        "Search your inventory"
                    } else if their.is_some_and(|t| t.get() != 0) {
                        "Search their items, or any item"
                    } else {
                        "Search any item: name, acronym or ID"
                    }
                    prop:value=move || search.get()
                    on:input=move |ev| find(event_target_value(&ev))/>
                <button class="icon-btn" aria-label="Clear" on:click=move |_| find(String::new())><span class="x"></span></button>
            </div>
            {move || full.get().map(|side| view! { <p class="field-error">{format!("The {side} side is full (4 at most).")}</p> })}
            {move || if tab.get() == 1 {
                view! {
                    {tags.map(|t| view! {
                        <div class="tag-row picker-tags">
                            {AD_TAGS.iter().map(|tag| {
                                let has = move || split_list(&t.value.get()).iter().any(|x| x == tag);
                                view! {
                                    <button type="button" class="tag" class:on=has disabled=move || !has() && !room_right()
                                        on:click=move |_| {
                                            let mut list = split_list(&t.value.get_untracked());
                                            match list.iter().position(|x| x == tag) {
                                                Some(i) => { list.remove(i); }
                                                None => list.push(tag.to_string()),
                                            }
                                            t.set.run(join_list(&list));
                                        }>{*tag}</button>
                                }
                            }).collect_view()}
                        </div>
                    })}
                    {move || their.filter(|t| t.get() != 0).map(|_| {
                        let words = search.get().to_lowercase();
                        match their_inv.get() {
                            None if !asked.get() => view! {
                                <button class="btn" on:click=move |_| { asked.set(true); load_theirs(); }>"Show their inventory"</button>
                                <p class="muted small">"Loads it from Roblox (kept 5 minutes). Or search any item below."</p>
                            }.into_any(),
                            None => view! { <crate::ui::LoadingTrade text="Loading their inventory…"/> }.into_any(),
                            Some(Err(e)) => view! { <Problem message=e retry=Callback::new(move |_| load_theirs())/> }.into_any(),
                            Some(Ok(list)) => view! {
                                <p class="side-title">"Their items"</p>
                                <div class="inventory">
                                    {list.into_iter()
                                        .filter(|o| words.is_empty() || o.item.name.to_lowercase().contains(&words) || o.item.acronym.to_lowercase() == words)
                                        .map(|owned| {
                                            let id = owned.item.id.clone();
                                            let check = id.clone();
                                            let tradeable = owned.copies > owned.on_hold;
                                            let picked = move || split_list(&right.value.get()).contains(&check);
                                            view! {
                                                <button type="button" class="inv-item" class:on=picked disabled=move || !tradeable || !room_right()
                                                    on:click=move |_| add(right, id.clone(), "right")>
                                                    <Thumb url=owned.item.thumb.clone()/>
                                                    <span class="inv-name">{owned.item.name.clone()}</span>
                                                    <span class="inv-value">{num(owned.item.value)}</span>
                                                    {(owned.copies > 1).then(|| view! { <span class="inv-count">{format!("×{}", owned.copies)}</span> })}
                                                    {(!tradeable).then(|| view! { <span class="inv-count">"on hold"</span> })}
                                                </button>
                                            }
                                        }).collect_view()}
                                </div>
                                <Show when=move || !results.with(Vec::is_empty)>
                                    <p class="side-title">"Any item"</p>
                                </Show>
                            }.into_any(),
                        }
                    })}
                    <div class="inventory">
                        {move || results.get().into_iter().map(|item| {
                            let id = item.id.clone();
                            view! {
                                <button type="button" class="inv-item" disabled=move || !room_right()
                                    on:click=move |_| add(right, id.clone(), "right")>
                                    <Thumb url=item.thumb.clone()/>
                                    <span class="inv-name">{item.name.clone()}</span>
                                    <span class="inv-value">{num(item.value)}</span>
                                </button>
                            }
                        }).collect_view()}
                    </div>
                }.into_any()
            } else {
                view! {
                    {move || match inventory.get() {
                        None if account.get().is_none() => view! { <p class="muted">"Pick an account."</p> }.into_any(),
                        None => view! { <p class="muted">"Loading the inventory…"</p> }.into_any(),
                        Some(Err(e)) => view! { <Problem message=e retry=Callback::new(move |_| load_inventory())/> }.into_any(),
                        Some(Ok(list)) => {
                            let words = search.get().to_lowercase();
                            view! {
                                <div class="inventory">
                                    {list.into_iter()
                                        .filter(|o| words.is_empty() || o.item.name.to_lowercase().contains(&words)
                                            || o.item.acronym.to_lowercase() == words)
                                        .map(|owned| {
                                            let id = owned.item.id.clone();
                                            let check = id.clone();
                                            let tradeable = owned.copies > owned.on_hold;
                                            let picked = move || split_list(&left.value.get()).contains(&check);
                                            view! {
                                                <button type="button" class="inv-item" class:on=picked disabled=!tradeable
                                                    on:click=move |_| add(left, id.clone(), "left")>
                                                    <Thumb url=owned.item.thumb.clone()/>
                                                    <span class="inv-name">{owned.item.name.clone()}</span>
                                                    <span class="inv-value">{num(owned.item.value)}</span>
                                                    {(owned.copies > 1).then(|| view! { <span class="inv-count">{format!("×{}", owned.copies)}</span> })}
                                                    {(!tradeable).then(|| view! { <span class="inv-count">"on hold"</span> })}
                                                </button>
                                            }
                                        }).collect_view()}
                                </div>
                            }.into_any()
                        }
                    }}
                }.into_any()
            }}
        </div>
    }
}
