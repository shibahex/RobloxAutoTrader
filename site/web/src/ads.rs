//! Trade ads: make and post a Rolimons ad yourself (like Rolimons' own ad
//! maker), or save it as the bot's automatic ad. Under it, every ad the bot
//! posted.

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{AdAccount, AdPost, PostedAd};

use crate::board::{local_field, Board, Infos, Picker};
use crate::editors::split_list;
use crate::setup::value_of;
use crate::ui::{ago, AccountChip, ItemTile, People};
use crate::{api, Store};

/// Rolimons: one ad per account every 15 minutes.
const COOLDOWN: i64 = 15 * 60;

#[component]
pub fn AdsPage() -> impl IntoView {
    let store = expect_context::<Store>();
    let infos: Infos = RwSignal::new(Default::default());
    let accounts: RwSignal<Vec<AdAccount>> = RwSignal::new(Vec::new());
    let account = RwSignal::new(None::<u64>);
    let people = People::new();
    let (_, offer) = local_field("None");
    let (_, request) = local_field("None");
    let (_, tags) = local_field("None");
    let posting = RwSignal::new(false);
    let problem = RwSignal::new(None::<String>);
    let tick = RwSignal::new(0u32);

    let load_accounts = move || {
        spawn_local(async move {
            if let Ok(list) = api::get::<Vec<AdAccount>>("/api/ads/accounts").await {
                people.load(list.iter().map(|a| a.user_id).collect());
                if account.get_untracked().is_none() {
                    let _ = account.try_set(list.first().map(|a| a.user_id));
                }
                let _ = accounts.try_set(list);
            }
        });
    };
    load_accounts();
    // The cooldown counts down
    if let Ok(handle) = set_interval_with_handle(move || tick.update(|t| *t += 1), std::time::Duration::from_secs(20)) {
        on_cleanup(move || handle.clear());
    }

    let current = move || {
        let id = account.get();
        accounts.with(|a| a.iter().find(|x| Some(x.user_id) == id).cloned())
    };
    let wait = move || {
        tick.get();
        current().and_then(|a| a.last_posted).map(|t| t + COOLDOWN - crate::ui::now()).filter(|w| *w > 0)
    };
    let ready = move || {
        current().is_some_and(|a| a.rolimons)
            && wait().is_none()
            && !split_list(&offer.value.get()).is_empty()
            && !(split_list(&request.value.get()).is_empty() && split_list(&tags.value.get()).is_empty())
    };

    let post = move |_| {
        let Some(id) = account.get_untracked() else { return };
        posting.set(true);
        problem.set(None);
        let body = AdPost {
            account: id,
            offer: split_list(&offer.value.get_untracked()),
            request: split_list(&request.value.get_untracked()),
            tags: split_list(&tags.value.get_untracked()),
        };
        spawn_local(async move {
            match api::send::<()>(Method::POST, "/api/ads/post", Some(&body)).await {
                Ok(()) => {
                    store.say("Ad posted on Rolimons.");
                    load_accounts();
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
            let _ = posting.try_set(false);
        });
    };

    // Save this ad as the bot's own: Offer Items Using = manual, the ids, the tags
    let use_as_auto = move |_| {
        store.doc.with_untracked(|doc| {
            let Some(doc) = doc else { return };
            let set = |r, v: String| {
                if let Some(f) = value_of(doc, r) {
                    f.set.run(v);
                }
            };
            set(("Trade Ads", "Enabled"), "True".into());
            set(("Trade Ads", "Offer Items Using"), "manual".into());
            set(("Trade Ads", "Offer Item IDs"), offer.value.get_untracked());
            set(("Trade Ads", "Request Item IDs"), request.value.get_untracked());
            set(("Trade Ads", "Request Tags"), tags.value.get_untracked());
        });
        store.say("Ready to save: press Save at the bottom to make it the bot's ad.");
    };

    view! {
        <div class="page wide">
            <header class="page-head">
                <h1>"Trade ads"</h1>
                <p class="lede">"Make a Rolimons trade ad and post it now, or save it as the ad the bot keeps posting."</p>
            </header>

            <div class="account-picker">
                {move || accounts.get().into_iter().map(|a| {
                    let id = a.user_id;
                    view! {
                        <AccountChip id=id name=a.username people=people on=move || account.get() == Some(id)
                            pick=move |_| { account.set(Some(id)); problem.set(None); }/>
                    }
                }).collect_view()}
            </div>

            <div class="ad-status">
                <div><span>"Ads today"</span><b>{move || current().map(|a| a.posted_today).unwrap_or(0)}</b></div>
                <div><span>"Next ad"</span><b>{move || match wait() {
                    Some(w) => format!("in {} min", (w + 59) / 60),
                    None => "Now".to_string(),
                }}</b></div>
                <div><span>"Rolimons"</span><b class:up=move || current().is_some_and(|a| a.rolimons)>
                    {move || if current().is_some_and(|a| a.rolimons) { "Logged in" } else { "Not logged in" }}
                </b></div>
            </div>

            <section class="card">
                {
                let tab = RwSignal::new(0usize);
                view! {
                <Board left_title="Offer" left=offer right_title="Request" right=request infos=infos max=4 tags=tags tab=tab>
                    <button class="btn primary big" disabled=move || !ready() || posting.get() on:click=post>
                        {move || if posting.get() { "Posting…" } else { "Post ad" }}
                    </button>
                    <button class="link" disabled=move || split_list(&offer.value.get()).is_empty() on:click=use_as_auto>
                        "Use as automatic ad"
                    </button>
                </Board>
                {move || problem.get().map(|p| view! { <div class="notice bad">{p}</div> })}
                {move || current().filter(|a| !a.rolimons).map(|_| view! {
                    <p class="muted small">"This account isn't logged into Rolimons yet. Turn on \"Log into Rolimons for me\" in Setup, Ads and alerts, and start the bot once."</p>
                })}
                <Picker left_label="Add to Offer" left=offer right_label="Add to Request" right=request
                    infos=infos max=4 account=account tags=tags tab=tab/>
                }
                }
            </section>

            <History/>
        </div>
    }
}

#[component]
fn History() -> impl IntoView {
    let ads: RwSignal<Option<Vec<PostedAd>>> = RwSignal::new(None);
    let all = RwSignal::new(false);
    Effect::new(move |_| {
        let limit = if all.get() { 2000 } else { 20 };
        spawn_local(async move {
            if let Ok(found) = api::get::<Vec<PostedAd>>(&format!("/api/ads?limit={limit}")).await {
                let _ = ads.try_set(Some(found));
            }
        });
    });
    view! {
        <header class="home-head history-head">
            <h2>"Posted by the bot"</h2>
            <button class="btn small" on:click=move |_| all.update(|a| *a = !*a)>
                {move || if all.get() { "Show recent" } else { "Show all" }}
            </button>
        </header>
        {move || match ads.get() {
            None => view! { <p class="muted">"Reading the log…"</p> }.into_any(),
            Some(list) if list.is_empty() => view! { <p class="muted empty-line">"No ads in the log yet."</p> }.into_any(),
            Some(list) => list.into_iter().map(|ad| view! {
                <article class="ad">
                    <header class="ad-head">
                        <strong>{ad.account.clone()}</strong>
                        <span class="muted">{ago(ad.at)}</span>
                    </header>
                    <div class="sides">
                        <div class="side">
                            <p class="side-title">"Offering"</p>
                            <div class="side-items">{ad.offer.into_iter().map(|i| view! { <ItemTile item=i/> }).collect_view()}</div>
                        </div>
                        <span class="sides-arrow" aria-hidden="true"></span>
                        <div class="side">
                            <p class="side-title">"Asking for"</p>
                            <div class="side-items">
                                {ad.request.into_iter().map(|i| view! { <ItemTile item=i/> }).collect_view()}
                                {ad.tags.into_iter().map(|t| view! { <span class="tag on static">{t}</span> }).collect_view()}
                            </div>
                        </div>
                    </div>
                </article>
            }).collect_view().into_any(),
        }}
    }
}
