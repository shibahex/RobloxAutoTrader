//! Projecteds: every item whose price was pushed up (Rolimons' flag or the
//! bot's own price scan), and which of your accounts own one.

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{ProjectedItem, Projecteds};

use crate::api;
use crate::editors::Thumb;
use crate::ui::num;

const FILTERS: [&str; 3] = ["All", "You own", "You don't own"];

#[component]
pub fn ProjectedsPage() -> impl IntoView {
    let page: RwSignal<Option<Result<Projecteds, String>>> = RwSignal::new(None);
    let search = RwSignal::new(String::new());
    let filter = RwSignal::new(0usize);
    let all = RwSignal::new(false);
    spawn_local(async move {
        let found = api::get::<Projecteds>("/api/projecteds").await.map_err(|e| e.message);
        let _ = page.try_set(Some(found));
    });

    view! {
        <div class="page wide">
            <header class="page-head">
                <h1>"Projecteds"</h1>
                <p class="lede">"Items whose price was pushed up and will likely drop, and whether your accounts own them."</p>
            </header>
            <div class="values-tools">
                <input type="search" placeholder="Search an item" prop:value=move || search.get()
                    on:input=move |ev| search.set(event_target_value(&ev))/>
                <div class="segmented small">
                    {FILTERS.iter().enumerate().map(|(n, label)| view! {
                        <button class:on=move || filter.get() == n on:click=move |_| filter.set(n)>{*label}</button>
                    }).collect_view()}
                </div>
            </div>
            {move || match page.get() {
                None => view! { <p class="muted">"Reading your accounts' inventories…"</p> }.into_any(),
                Some(Err(e)) => view! { <div class="notice bad">{e}</div> }.into_any(),
                Some(Ok(p)) => {
                    let owned = p.items.iter().filter(|i| !i.owners.is_empty()).count();
                    let words = search.get().to_lowercase();
                    let mut list: Vec<ProjectedItem> = p.items.clone();
                    list.retain(|i| match filter.get() {
                        1 => !i.owners.is_empty(),
                        2 => i.owners.is_empty(),
                        _ => true,
                    });
                    list.retain(|i| {
                        words.is_empty() || i.item.name.to_lowercase().contains(&words) || i.item.acronym.to_lowercase() == words
                    });
                    let total = list.len();
                    let shown = if all.get() { total } else { total.min(60) };
                    let unread = p.unread.len();
                    view! {
                        <p class="muted small">{format!("{} projected items, {owned} owned by your accounts.", p.items.len())}</p>
                        {(unread > 0).then(|| view! {
                            <div class="notice bad">{format!(
                                "Couldn't read {unread} account{}'s inventory, so it isn't counted.",
                                if unread == 1 { "" } else { "s" }
                            )}</div>
                        })}
                        {if total == 0 {
                            view! { <p class="muted empty-line">"Nothing here."</p> }.into_any()
                        } else {
                            view! {
                                <table class="data values">
                                    <thead><tr><th>"Item"</th><th>"Value"</th><th>"RAP"</th><th>"Flagged by"</th><th>"You own it"</th></tr></thead>
                                    <tbody>
                                        {list.into_iter().take(shown).map(|i| view! {
                                            <tr>
                                                <td class="item-cell"><Thumb url=i.item.thumb.clone()/><span>{i.item.name.clone()}</span></td>
                                                <td>{i.item.rolimons_value.map(num).unwrap_or_else(|| "–".into())}</td>
                                                <td>{num(i.item.rap)}</td>
                                                <td class="muted">{match (i.rolimons, i.scanned) {
                                                    (true, true) => "Rolimons, bot's scan",
                                                    (true, false) => "Rolimons",
                                                    _ => "Bot's scan",
                                                }}</td>
                                                <td>{if i.owners.is_empty() {
                                                    view! { <span class="pill off">"No"</span> }.into_any()
                                                } else {
                                                    view! {
                                                        <div class="pills">
                                                            {i.owners.iter().map(|o| view! {
                                                                <span class="pill wait">{if o.copies > 1 {
                                                                    format!("{} ×{}", o.username, o.copies)
                                                                } else {
                                                                    o.username.clone()
                                                                }}</span>
                                                            }).collect_view()}
                                                        </div>
                                                    }.into_any()
                                                }}</td>
                                            </tr>
                                        }).collect_view()}
                                    </tbody>
                                </table>
                                {(total > shown).then(|| view! {
                                    <button class="btn" on:click=move |_| all.set(true)>{format!("Show all {total}")}</button>
                                })}
                            }.into_any()
                        }}
                    }.into_any()
                }
            }}
        </div>
    }
}
