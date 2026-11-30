//! Small pieces several pages use: numbers, times, avatars, item tiles.

use std::collections::HashMap;

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{Account, ItemInfo, Person};

use crate::api;
use crate::editors::Thumb;

pub fn now() -> i64 {
    (js_sys::Date::now() / 1000.0) as i64
}

/// "3 min ago", "2 h ago", "Nov 24".
pub fn ago(at: Option<i64>) -> String {
    let Some(at) = at else { return String::new() };
    let secs = (now() - at).max(0);
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86_399 => format!("{} h ago", secs / 3600),
        _ => {
            let days = secs / 86_400;
            if days == 1 {
                "yesterday".into()
            } else {
                format!("{days} days ago")
            }
        }
    }
}

/// "in 3 days" for a time ahead.
pub fn until(at: Option<i64>) -> String {
    let Some(at) = at else { return String::new() };
    let secs = at - now();
    match secs {
        i64::MIN..=0 => "now".into(),
        1..=3599 => format!("in {} min", secs / 60 + 1),
        3600..=86_399 => format!("in {} h", secs / 3600),
        _ => format!("in {} days", secs / 86_400),
    }
}

pub fn num(n: i64) -> String {
    crate::editors::format_value(n)
}

/// "+1,200" / "−300" / "0".
pub fn signed(n: i64) -> String {
    match n {
        0 => "0".into(),
        n if n > 0 => format!("+{}", num(n)),
        n => format!("−{}", num(-n)),
    }
}

/// People by id, loaded in one call and kept for the page's lifetime.
#[derive(Clone, Copy)]
pub struct People(pub RwSignal<HashMap<u64, Person>>);

impl People {
    pub fn new() -> Self {
        People(RwSignal::new(HashMap::new()))
    }

    pub fn load(&self, ids: Vec<u64>) {
        let known = self.0;
        // Called after an await too: the page may be gone by then
        let missing: Vec<String> = ids
            .into_iter()
            .filter(|id| known.try_with_untracked(|k| !k.contains_key(id)).unwrap_or(false))
            .map(|id| id.to_string())
            .collect();
        if missing.is_empty() {
            return;
        }
        spawn_local(async move {
            for chunk in missing.chunks(100) {
                if let Ok(found) = api::get::<Vec<Person>>(&format!("/api/people?ids={}", chunk.join(","))).await {
                    let _ = known.try_update(|k| k.extend(found.into_iter().map(|p| (p.id, p))));
                }
            }
        });
    }

    pub fn get(&self, id: u64) -> Option<Person> {
        self.0.try_with(|k| k.get(&id).cloned()).flatten()
    }

    /// Their display name, or the id until it's loaded.
    pub fn display(&self, id: u64) -> String {
        self.get(id).and_then(|p| p.display).unwrap_or_else(|| id.to_string())
    }
}

/// Loads the bot's accounts into `accounts` and their pictures into
/// `people`, then runs `then` with the list (to pick one, say).
pub fn load_accounts(accounts: RwSignal<Vec<Account>>, people: People, then: impl FnOnce(&[Account]) + 'static) {
    spawn_local(async move {
        if let Ok(list) = api::get::<Vec<Account>>("/api/accounts").await {
            people.load(list.iter().map(|a| a.user_id).collect());
            then(&list);
            let _ = accounts.try_set(list);
        }
    });
}

/// The account to start with: the first one trading, else the first.
pub fn first_enabled(list: &[Account]) -> Option<u64> {
    list.iter().find(|a| a.enabled).or(list.first()).map(|a| a.user_id)
}

/// One account to pick, as its picture and name. `children`: a mark after
/// the name (own config, own settings).
#[component]
pub fn AccountChip(
    id: u64,
    name: String,
    people: People,
    #[prop(into)] on: Signal<bool>,
    #[prop(into)] pick: Callback<()>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <button class="account-chip" class:on=move || on.get() on:click=move |_| pick.run(())>
            <Avatar url=people.get(id).and_then(|p| p.avatar) name=name.clone() size=28/>
            <span>{name}</span>
            {children.map(|c| c())}
        </button>
    }
}

/// `part` as a signed share of `base` ("+4.8%"), empty when base is 0.
pub fn percent(part: i64, base: i64) -> String {
    if base > 0 {
        format!("{:+.1}%", part as f64 / base as f64 * 100.0)
    } else {
        String::new()
    }
}

/// A round headshot, or the first letter while there's no picture.
#[component]
pub fn Avatar(url: Option<String>, name: String, #[prop(optional)] size: Option<u32>) -> impl IntoView {
    let size = format!("--size: {}px", size.unwrap_or(40));
    match url {
        Some(url) => view! { <img class="face" style=size src=url alt="" loading="lazy"/> }.into_any(),
        None => {
            let letter = name.chars().next().unwrap_or('?').to_uppercase().to_string();
            view! { <span class="face blank" style=size>{letter}</span> }.into_any()
        }
    }
}

/// An item: picture, name, value. `note`: a small line under it.
#[component]
pub fn ItemTile(item: ItemInfo, #[prop(optional)] note: Option<String>) -> impl IntoView {
    view! {
        <div class="item-tile" title=item.name.clone()>
            <Thumb url=item.thumb.clone()/>
            <div class="item-tile-text">
                <span class="item-tile-name">{item.name.clone()}</span>
                <span class="item-tile-value">{num(item.value)}</span>
                {note.map(|n| view! { <span class="item-tile-note">{n}</span> })}
            </div>
        </div>
    }
}

/// "Couldn't load: ..." with a Try again button.
#[component]
pub fn Problem(message: String, retry: Callback<()>) -> impl IntoView {
    view! {
        <div class="notice bad problem">
            <span>{message}</span>
            <button class="btn small" on:click=move |_| retry.run(())>"Try again"</button>
        </div>
    }
}

/// A trade being made: two sides of shimmering item slots and a spinner
/// with what's happening.
#[component]
pub fn LoadingTrade(#[prop(into)] text: String) -> impl IntoView {
    let slots = |n: usize| (0..n).map(|_| view! { <span class="skeleton-item"></span> }).collect_view();
    view! {
        <div class="loading-trade" role="status" aria-live="polite">
            <div class="loading-sides" aria-hidden="true">
                <div class="loading-side">{slots(2)}</div>
                <span class="loading-arrow"></span>
                <div class="loading-side">{slots(3)}</div>
            </div>
            <p class="loading-text"><span class="spinner"></span>{text}</p>
        </div>
    }
}
