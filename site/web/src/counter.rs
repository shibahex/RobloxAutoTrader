//! Making a trade by hand, for a counter to an incoming trade: type the
//! gains you want, pin items it must have (it fills in the rest), pick one
//! of the trades the bot finds, and send it.

use std::collections::{BTreeMap, HashMap};

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{OptionsRequest, SendRequest, SentTrade, TradeDetail, TradeOptions};

use crate::api;
use crate::board::{local_field, Board, Infos, Picker};
use crate::controls::ProfitSide;
use crate::editors::split_list;
use crate::trades::Breakdown;
use crate::ui::signed;

/// Config text ("100", "0.08", "None") as the bot's gain number.
pub fn gain(text: &str) -> Option<f64> {
    text.trim().replace(',', "").parse().ok()
}

/// "1:123" for the bot; the board keeps plain ids.
pub fn full(ids: &[String]) -> Vec<String> {
    ids.iter().map(|id| if id.contains(':') { id.clone() } else { format!("1:{id}") }).collect()
}

#[component]
pub fn Counter(account: u64, trader: u64, inbound: TradeDetail) -> impl IntoView {
    let (_, min_overall) = local_field("100");
    let (_, max_overall) = local_field("None");
    let (_, min_value) = local_field("0");
    let (_, give) = local_field("");
    let (_, get) = local_field("");
    let infos: Infos = RwSignal::new(HashMap::new());
    let picker_account = RwSignal::new(Some(account));
    // Their items first: that's what a counter usually changes
    let tab = RwSignal::new(1usize);
    let from_theirs = RwSignal::new(true);
    let finding = RwSignal::new(false);
    let found: RwSignal<Option<Result<TradeOptions, String>>> = RwSignal::new(None);
    let original = (
        inbound.ours.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>(),
        inbound.theirs.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>(),
    );

    let results_at = NodeRef::<leptos::html::Div>::new();
    let find = move |_| {
        let mut gains = BTreeMap::new();
        gains.insert("Minimum_Overall_Gain".to_string(), gain(&min_overall.value.get_untracked()));
        gains.insert("Maximum_Overall_Gain".to_string(), gain(&max_overall.value.get_untracked()));
        gains.insert("Minimum_Value_Gain".to_string(), gain(&min_value.value.get_untracked()));
        let body = OptionsRequest {
            account,
            trader,
            gains,
            pin_give: full(&split_list(&give.value.get_untracked())),
            pin_get: full(&split_list(&get.value.get_untracked())),
            original: from_theirs.get_untracked().then(|| (full(&original.0), full(&original.1))),
            ..Default::default()
        };
        finding.set(true);
        found.set(None);
        spawn_local(async move {
            let result =
                api::send::<TradeOptions>(Method::POST, "/api/trade-options", Some(&body)).await.map_err(|e| e.message);
            let _ = found.try_set(Some(result));
            // Bring the results up
            if let Some(el) = results_at.get_untracked() {
                el.scroll_into_view_with_bool(true);
            }
            let _ = finding.try_set(false);
        });
    };
    view! {
        <div class="counter-maker">
            <h3>"Counter it"</h3>
            <div class="counter-gains">
                <div>
                    <p class="side-title">"You win at least (Overall)"</p>
                    <ProfitSide f=min_overall label="At least" none="Any"/>
                    <ProfitSide f=max_overall label="At most" none="No max"/>
                </div>
                <div>
                    <p class="side-title">"Value won at least"</p>
                    <ProfitSide f=min_value label="At least" none="Any"/>
                </div>
            </div>

            <div class="step-nav">
                <span class="muted small">"Uses your item rules. Nothing is sent until you pick one. Pin items below if you want."</span>
                <span class="spacer"></span>
                <button class="btn primary" disabled=move || finding.get() on:click=find>
                    {move || if finding.get() { "Finding trades… (up to a minute)" } else { "Find trades" }}
                </button>
            </div>

            <Show when=move || finding.get()>
                <crate::ui::LoadingTrade text="The bot is searching trades (up to a minute)…"/>
            </Show>
            <div class="counter-results" node_ref=results_at>
                <Options found=found account=account trader=trader counter_of=Some(inbound.id)/>
            </div>
            <p class="side-title">"Optional: items it must have (the bot fills in the rest)"</p>
            <Board left_title="You give" left=give right_title="You get" right=get infos=infos max=4 tab=tab>
                <label class="check">
                    <input type="checkbox" prop:checked=move || from_theirs.get() on:change=move |ev| from_theirs.set(event_target_checked(&ev))/>
                    " Start from their trade (change as little as it can)"
                </label>
            </Board>
            <Picker left_label="Add to You give" left=give right_label="Add to You get" right=get
                infos=infos max=4 account=picker_account tab=tab their=Signal::stored(trader) load_their_now=true/>

        </div>
    }
}

/// Trades the bot found to pick from: each with its breakdown, and sending
/// the one you pick (after a confirm). `counter_of`: send it as a counter.
#[component]
pub fn Options(
    found: RwSignal<Option<Result<TradeOptions, String>>>,
    account: u64,
    #[prop(into)] trader: Signal<u64>,
    counter_of: Option<u64>,
    /// The trades aren't between your account and them: nothing to send.
    #[prop(optional, into)]
    view_only: Signal<bool>,
) -> impl IntoView {
    let sending = RwSignal::new(None::<usize>);
    let confirm = RwSignal::new(None::<usize>);
    let sent = RwSignal::new(None::<Result<SentTrade, String>>);
    // Options hidden with "Hide" (by place in the list)
    let hidden: RwSignal<Vec<usize>> = RwSignal::new(Vec::new());
    // A new search clears what was picked, sent and hidden
    Effect::new(move |_| {
        found.track();
        confirm.set(None);
        sent.set(None);
        hidden.set(Vec::new());
    });
    let send = move |n: usize, t: TradeDetail| {
        sending.set(Some(n));
        let body = SendRequest {
            account,
            trader: trader.get_untracked(),
            give: full(&t.ours.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>()),
            get: full(&t.theirs.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>()),
            robux: t.ours.robux,
            counter_of,
        };
        spawn_local(async move {
            let result =
                api::send::<SentTrade>(Method::POST, "/api/send-trade", Some(&body)).await.map_err(|e| e.message);
            let _ = sent.try_set(Some(result));
            let _ = sending.try_set(None);
            let _ = confirm.try_set(None);
        });
    };
    let what = if counter_of.is_some() { "Counter" } else { "Trade" };
    view! {
        {move || sent.get().map(|r| match r {
            Ok(t) => view! { <div class="notice good">{format!("{what} sent{}.", t.trade_id.map(|id| format!(" (trade {id})")).unwrap_or_default())}</div> }.into_any(),
            Err(e) => view! { <div class="notice bad">{format!("Not sent: {e}")}</div> }.into_any(),
        })}
        {move || match found.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <div class="notice bad">{e}</div> }.into_any(),
            Some(Ok(o)) if o.options.is_empty() => view! {
                <p class="muted">"No trade passed. Widen the range, or take out a pinned item."</p>
                {o.none.map(|why| view! { <details class="why-table"><summary>"Why"</summary><pre class="why">{why}</pre></details> })}
            }.into_any(),
            Some(Ok(o)) => {
                // Lowest Overall win first: the likeliest to be accepted
                let mut list = o.options;
                list.sort_by_key(|t| t.gain.overall);
                let count = list.len();
                view! {
                    <div class="options-head">
                        <p class="side-title">{move || {
                            let hidden = hidden.with(Vec::len);
                            if hidden > 0 { format!("{} trade(s) to pick from, {hidden} hidden", count - hidden) } else { format!("{count} trade(s) to pick from, smallest win first") }
                        }}</p>
                        <Show when=move || hidden.with(|h| !h.is_empty())>
                            <button class="link" on:click=move |_| hidden.set(Vec::new())>"Show hidden"</button>
                        </Show>
                    </div>
                    <div class="options">
                        {list.into_iter().enumerate().map(|(n, t)| {
                            let pick = t.clone();
                            let open = RwSignal::new(false);
                            let thumbs = |side: &shared::TradeSide| side.items.iter().map(|i| view! {
                                <span class="mini-item" title=format!("{} · {}", i.name, crate::ui::num(i.value))>
                                    <crate::editors::Thumb url=i.thumb.clone()/>
                                </span>
                            }).collect_view();
                            let (give, get) = (thumbs(&t.ours), thumbs(&t.theirs));
                            let robux = t.ours.robux;
                            view! {
                                <article class="trade option" class:open=move || open.get() class:hidden=move || hidden.with(|h| h.contains(&n))>
                                    <div class="trade-head static option-head">
                                        <button class="option-toggle" aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|o| *o = !*o)>
                                            <span class="chev" class:up=move || open.get()></span>
                                            <span class="mini-side">{give}{(robux > 0).then(|| view! { <span class="mini-robux">{format!("R${robux}")}</span> })}</span>
                                            <span class="mini-arrow">"→"</span>
                                            <span class="mini-side">{get}</span>
                                        </button>
                                        <span class="spacer"></span>
                                        <span class="gain" class:up={t.gain.overall > 0} class:down={t.gain.overall < 0}>{signed(t.gain.overall)}</span>
                                        <span class="muted small">{format!("value {}", signed(t.gain.value))}</span>
                                        <button class="btn ghost small" on:click=move |_| hidden.update(|h| h.push(n))>"Hide"</button>
                                        {move || if view_only.get() {
                                            view! { <span class="muted small">"Just to look at"</span> }.into_any()
                                        } else if confirm.get() == Some(n) {
                                            let pick = pick.clone();
                                            view! {
                                                <span class="confirm-text">"Send it? Can't be undone."</span>
                                                <button class="btn primary small" disabled=move || sending.get().is_some()
                                                    on:click=move |_| send(n, pick.clone())>
                                                    {move || if sending.get() == Some(n) { "Sending…".to_string() } else { format!("Send {}", what.to_lowercase()) }}
                                                </button>
                                                <button class="btn ghost small" on:click=move |_| confirm.set(None)>"No"</button>
                                            }.into_any()
                                        } else {
                                            view! { <button class="btn small" on:click=move |_| confirm.set(Some(n))>"Use this one"</button> }.into_any()
                                        }}
                                    </div>
                                    <Show when=move || open.get()>
                                        <Breakdown detail=t.clone()/>
                                    </Show>
                                </article>
                            }
                        }).collect_view()}
                    </div>
                }.into_any()
            }
        }}
    }
}
