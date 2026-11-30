//! The Settings screen: config.cfg one section at a time, or search results
//! across all of it.

use leptos::prelude::*;
use shared::{Block, Section};

use crate::editors::SettingRow;
use crate::{slug, Route, Store};

/// Search text, shared by the sidebar box and the results. Provided by the
/// App, so it outlives both (they come and go with the address).
#[derive(Clone, Copy)]
pub struct Search(pub RwSignal<String>);

fn search() -> RwSignal<String> {
    expect_context::<Search>().0
}

/// config.cfg's sections, grouped by what they're about.
const GROUPS: &[(&str, &[&str])] = &[
    ("Making trades", &["Profit", "Trade Rules", "Items", "Picking Trades", "Projected"]),
    ("Who to trade with", &["Finding Traders", "Trade Partners"]),
    ("After sending", &["Outbounds", "Inbounds"]),
    ("Extra ways to win", &["Mass Sender"]),
    ("Posting and alerts", &["Trade Ads", "Discord"]),
    ("Advanced", &["Debug", "Info"]),
];

/// A section's name on the page; config.cfg's name shows under it.
pub fn friendly(name: &str) -> String {
    match name.to_lowercase().as_str() {
        "profit" => "How much to win",
        "trade rules" => "Downgrade & Upgrade",
        "items" => "Which items",
        "picking trades" => "Choosing a trade",
        "projected" => "Pushed-up prices",
        "finding traders" => "Finding people",
        "trade partners" => "Who to trade again",
        "inbounds" => "Inbound",
        "outbounds" => "Outbound",
        "mass sender" => "Mass send",
        "trade ads" => "Trade ads",
        "discord" => "Discord alerts",
        "debug" => "Debug",
        "info" => "About",
        _ => return name.to_string(),
    }
    .to_string()
}

/// What each section is for, under its name.
fn section_about(name: &str) -> Option<&'static str> {
    Some(match name.to_lowercase().as_str() {
        "profit" => "How much each trade must win, measured four ways, and the Robux the bot adds.",
        "trade rules" => "How many items per side.",
        "items" => "Items never to give or take, demand and copies.",
        "picking trades" => "Which trade to send when several work, and the smallest trade worth sending.",
        "projected" => "Spotting items whose price was pushed up.",
        "finding traders" => "Where the bot looks for people to trade with.",
        "trade partners" => "Learning who accepts, and how long to wait before trading someone again.",
        "inbounds" => "What happens to trades people send you.",
        "outbounds" => "Cancelling trades you sent that turned bad.",
        "mass sender" => "Sending the same kind of trade to everyone who owns an item.",
        "trade ads" => "Posting trade ads on Rolimons.",
        "discord" => "Webhooks for sent, completed and failed trades.",
        "debug" => "Extra logging and test switches.",
        _ => return None,
    })
}

/// Section links in the sidebar, with how many unsaved changes each has.
#[component]
pub fn SectionList() -> impl IntoView {
    let store = expect_context::<Store>();
    let config_for = expect_context::<crate::perconfig::ConfigFor>().0;
    let query = search();
    let current = move || match store.route.get() {
        Route::Settings(slug) => slug,
        _ => None,
    };
    let link = move |section: &Section| {
        let name = section.name.clone();
        let target = slug(&name);
        let active_target = target.clone();
        let count_name = name.clone();
        let count = Memo::new(move |_| store.edits.with(|e| e.keys().filter(|(s, _)| *s == count_name).count()));
        let href = format!("#/settings/{target}");
        view! {
            <a href=href class="section-link"
                class:active=move || {
                    query.with(|q| q.is_empty())
                        && current().as_deref() == Some(active_target.as_str())
                }
                on:click=move |_| {
                    query.set(String::new());
                    // A config.cfg section: every account's settings
                    config_for.set(None);
                    store.go(Route::Settings(Some(target.clone())));
                }>
                <span>{friendly(&name)}</span>
                <Show when=move || { count.get() > 0 }>
                    <span class="count">{move || count.get()}</span>
                </Show>
            </a>
        }
    };

    view! {
        <div class="sections">
            <label class="search">
                <span class="visually-hidden">"Find a setting"</span>
                <input type="search" placeholder="Find a setting…"
                    prop:value=move || query.get()
                    on:input=move |ev| query.set(event_target_value(&ev))/>
            </label>
            {move || store.doc.with(|doc| {
                let Some(doc) = doc else { return ().into_any() };
                // Grouped by what they're about, not config.cfg's order
                let mut used = vec![false; doc.sections.len()];
                let groups = GROUPS.iter().map(|(label, names)| {
                    let links: Vec<_> = names.iter().filter_map(|name| {
                        let i = doc.sections.iter().position(|s| s.name.eq_ignore_ascii_case(name))?;
                        used[i] = true;
                        Some(link(&doc.sections[i]))
                    }).collect();
                    (!links.is_empty()).then(|| view! {
                        <p class="section-group-label">{*label}</p>
                        <div class="section-group">{links.collect_view()}</div>
                    })
                }).collect_view();
                // Sections this list doesn't know (newer bots) go last
                let rest: Vec<_> = doc.sections.iter().enumerate().filter(|(i, _)| !used[*i]).map(|(_, s)| link(s)).collect();
                view! {
                    {groups}
                    {(!rest.is_empty()).then(|| view! {
                        <p class="section-group-label">"Other"</p>
                        <div class="section-group">{rest.collect_view()}</div>
                    })}
                }
                .into_any()
            })}
        </div>
    }
}

#[component]
pub fn SettingsPage(slug: Option<String>) -> impl IntoView {
    let store = expect_context::<Store>();
    let query = search();
    let who = expect_context::<crate::perconfig::ConfigFor>().0;

    view! {
        <div class="page config-page">
            <div class="config-main">
            // The full "how it fits" map on the index; a slim bar in a section
            <crate::perconfig::ConfigHeader compact=slug.is_some()/>
            {move || {
                if let Some(error) = store.doc_error.get() {
                    return view! { <NoConfig error=error/> }.into_any();
                }
                // An account without its own config: the choice; with one,
                // the normal pages edit it (under a banner)
                let own = expect_context::<crate::perconfig::OwnConfigs>().0;
                if let Some(user) = who.get() {
                    if !own.with(|o| o.contains(&user)) {
                        return view! { <crate::perconfig::AccountChoice user=user/> }.into_any();
                    }
                }
                let banner = who.get().map(|user| view! { <crate::perconfig::AccountChoice user=user/> });
                if !query.with(|q| q.trim().is_empty()) {
                    return view! { <SearchResults/> }.into_any();
                }
                let wanted = slug.clone();
                if wanted.is_none() {
                    return view! { {banner}<ConfigIndex/><crate::perconfig::CopyConfigs/> }.into_any();
                }
                // Only the document and the address decide what's shown here:
                // typing in a box mustn't rebuild the page (it'd lose focus)
                store.doc.with(|doc| match doc {
                    None => view! { <p class="muted">"Loading config.cfg…"</p> }.into_any(),
                    Some(doc) => {
                        let section = wanted
                            .as_deref()
                            .and_then(|w| doc.sections.iter().find(|s| crate::slug(&s.name) == w))
                            .or_else(|| doc.sections.first())
                            .cloned();
                        match section {
                            Some(section) => view! {
                                {banner}
                                <Crumbs current=section.name.clone()/>
                                <SectionView section=section.clone() description=doc.description.clone() borrowed=borrowed(doc, &section.name)/>
                                <SectionSteps current=crate::slug(&doc.sections.iter().find(|s| Some(crate::slug(&s.name)) == wanted).map(|s| s.name.clone()).unwrap_or_default())/>
                            }
                            .into_any(),
                            None => view! { <p>"config.cfg has no settings."</p> }.into_any(),
                        }
                    }
                })
            }}
            </div>
            // Every section, always in view on the right
            <aside class="config-nav" aria-label="Config sections">
                <a class="config-nav-home" href="#/settings" on:click=move |_| { query.set(String::new()); store.go(Route::Settings(None)); }>
                    "All sections"
                </a>
                <SectionList/>
            </aside>
        </div>
    }
}

#[component]
fn NoConfig(error: String) -> impl IntoView {
    let store = expect_context::<Store>();
    view! {
        <header class="page-head">
            <h1>"Settings"</h1>
        </header>
        <div class="notice">
            <p>{error}</p>
            <p>"Pick a style in Setup to make one."</p>
            <button class="btn primary" on:click=move |_| store.go(Route::Setup(None))>
                "Set up"
            </button>
        </div>
    }
}

/// A [Trade Rules] block shown on another section's page instead. It's
/// still saved to [Trade Rules], so the bot and old configs don't change.
struct Moved {
    /// The block holding this setting moves
    key: &'static str,
    to: &'static str,
    heading: &'static str,
    /// Replaces the config's note, None = keep it
    note: Option<&'static str>,
}

const MOVED: &[Moved] = &[
    Moved { key: "Add Robux", to: "Profit", heading: "Robux", note: None },
    Moved {
        key: "Min Overall Score",
        to: "Profit",
        heading: "Score: how one-sided a trade is",
        note: Some(
            "Score = (what you get - what you give) / (both sides added) x 100.\n\
             Example: you give 1,000 and get 1,100. (1,100 - 1,000) / 2,100 x 100 = a score of 4.8.\n\
             Give 1,000 and get 900: (900 - 1,000) / 1,900 x 100 = -5.3.\n\
             0 = even, above 0 = you get more, below 0 = you get less. A lowest score of 0 means \
             you never get less than you give. None = no limit.",
        ),
    },
    Moved {
        key: "Min Trade Value",
        to: "Picking Trades",
        heading: "Size of the whole trade",
        note: Some(
            "Your side and their side added together must be at least this, so tiny trades are skipped.\n\
             Example: you give 600 and get 700, the whole trade is 1,300.\n\
             0 = any size. A value above 0 also means the trade must have valued items.",
        ),
    },
    Moved {
        key: "Receive Faces",
        to: "Items",
        heading: "Faces and gears",
        note: Some("Whether the bot takes faces and gears in trades. Your own can always be traded away."),
    },
];

fn moved(section: &str, block: &Block) -> Option<&'static Moved> {
    if !section.eq_ignore_ascii_case("Trade Rules") {
        return None;
    }
    MOVED.iter().find(|m| block.settings.iter().any(|s| s.key.eq_ignore_ascii_case(m.key)))
}

/// Blocks from other sections shown on this one's page, with their section.
fn borrowed(doc: &shared::ConfigDoc, name: &str) -> Vec<(String, Block)> {
    doc.sections
        .iter()
        .flat_map(|s| s.blocks.iter().map(move |b| (s, b)))
        .filter_map(|(s, b)| {
            let m = moved(&s.name, b).filter(|m| m.to.eq_ignore_ascii_case(name))?;
            let mut b = b.clone();
            b.heading = Some(m.heading.to_string());
            if let Some(note) = m.note {
                b.help = note.to_string();
            }
            Some((s.name.clone(), b))
        })
        .collect()
}

#[component]
fn SectionView(section: Section, description: Option<String>, borrowed: Vec<(String, Block)>) -> impl IntoView {
    let editing = expect_context::<Store>().editing;
    let name = section.name.clone();

    let blocks: Vec<(String, Block)> = section
        .blocks
        .iter()
        .filter(|b| moved(&name, b).is_none())
        .map(|b| (name.clone(), b.clone()))
        .chain(borrowed)
        .collect();
    view! {
        <header class="page-head">
            <p class="eyebrow">
                {move || match editing.get() {
                    Some(id) => format!("configs/accounts/{id}.cfg"),
                    None => "config.cfg".to_string(),
                }}
                {format!(" · [{}]", section.name)}
                {description.map(|d| view! { <span class="eyebrow-note">" · " {d}</span> })}
            </p>
            <h1>{friendly(&section.name)}</h1>
            {section_about(&section.name).map(|a| view! { <p class="lede">{a}</p> })}
            {(!section.intro.is_empty()).then(|| view! { <Note text=section.intro.clone() lines=6/> })}
        </header>
        <div class="blocks">
            {blocks
                .into_iter()
                .map(|(section, block)| view! { <BlockView section=section block=block/> })
                .collect_view()}
        </div>
    }
}

#[component]
fn BlockView(section: String, block: Block) -> impl IntoView {
    // A note's option table ("  rap_algo   the bot's estimate") for a
    // setting set to one of them becomes cards to click, not text
    let (prose, options) = option_table(&block.help);
    let names: Vec<String> = options.iter().map(|(n, _)| n.to_lowercase()).collect();
    let picked = block
        .settings
        .iter()
        .find(|s| !names.is_empty() && names.contains(&s.value.trim().to_lowercase()))
        .map(|s| s.key.clone());
    let note = if picked.is_some() { prose } else { block.help.clone() };
    let cards = picked.map(|key| (key, options));
    view! {
        {block.heading.clone().map(|h| view! { <h2 class="group-heading">{h}</h2> })}
        <section class="block">
            {(!note.trim().is_empty()).then(|| view! { <Note text=note.clone() lines=4/> })}
            <div class="rows">{rows(&section, block.settings, cards)}</div>
        </section>
    }
}

/// A note split into its prose and its option table: lines like
/// "  name   what it does" (deeper-indented lines continue the one above).
fn option_table(help: &str) -> (String, Vec<(String, String)>) {
    let mut prose = Vec::new();
    let mut options: Vec<(String, String)> = Vec::new();
    for line in help.lines() {
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim();
        let mut parts = trimmed.splitn(2, "  ");
        let name = parts.next().unwrap_or_default();
        let rest = parts.next().map(str::trim).unwrap_or_default();
        let is_option = indent >= 2
            && !rest.is_empty()
            && !name.is_empty()
            && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if is_option {
            options.push((name.to_string(), rest.to_string()));
        } else if indent >= 4 && !options.is_empty() {
            if let Some(last) = options.last_mut() {
                last.1.push(' ');
                last.1.push_str(trimmed);
            }
        } else {
            prose.push(line);
        }
    }
    (prose.join("\n"), options)
}

/// "highest_likely_profit" -> "Highest likely profit".
fn humanize(name: &str) -> String {
    let words = name.replace('_', " ");
    let mut chars = words.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// A pick-one setting as cards: each choice, what it does, and for some an
/// example of what it means for a trade.
#[component]
fn OptionCards(section: String, setting: shared::Setting, options: Vec<(String, String)>) -> impl IntoView {
    use crate::editors::{field, plain_name};
    let f = field(&section, &setting);
    let key = setting.key.clone();
    let example = example_for(&key);
    view! {
        <div class="row wide-row option-row">
            <div class="row-label">
                <label>{plain_name(&key).map(str::to_string).unwrap_or_else(|| key.clone())}</label>
                <span class="hint raw-names">{key.clone()}</span>
            </div>
            {example.as_ref().map(|(text, _)| view! { <p class="option-example">{*text}</p> })}
            <div class="option-cards" role="radiogroup">
                {options.into_iter().map(|(name, about)| {
                    let value = name.clone();
                    let check = name.clone();
                    let on = move || f.value.get().trim().eq_ignore_ascii_case(&check);
                    let shows = example.as_ref().and_then(|(_, per)| per.iter().find(|(n, _)| *n == name).map(|(_, v)| *v));
                    view! {
                        <button type="button" role="radio" class="option-card" class:on=on.clone() aria-checked=move || on().to_string()
                            on:click=move |_| f.set.run(value.clone())>
                            <strong>{humanize(&name)}</strong>
                            <span>{about}</span>
                            {shows.map(|v| view! { <span class="option-shows">{v}</span> })}
                            <code>{name.clone()}</code>
                        </button>
                    }
                }).collect_view()}
            </div>
        </div>
    }
}

/// A worked example for some pick-one settings: the situation, then what
/// each choice makes of it.
fn example_for(key: &str) -> Option<(&'static str, Vec<(&'static str, &'static str)>)> {
    match key.to_lowercase().as_str() {
        "algorithm for valued items" => Some((
            "Example: you give a valued item. Rolimons values it at 10,000; it sold for about 9,200 lately (the bot's estimate). In Algorithm profit it counts as:",
            vec![("rap_algo", "9,200"), ("rolimon_value", "10,000"), ("zero_value", "0 (left out)")],
        )),
        "scan type" => Some((
            "Which items' owners the bot looks for to trade with:",
            vec![("rap", "RAP items only"), ("value", "valued items only"), ("both", "both")],
        )),
        _ => None,
    }
}

/// A block's settings, with the same visual controls as Setup where one
/// fits: Min/Max profit pairs (with an example trade), items per side,
/// copies, demand. The rest get the plain editor.
fn rows(section: &str, settings: Vec<shared::Setting>, cards: Option<(String, Vec<(String, String)>)>) -> AnyView {
    use crate::controls::{metric_of, Copies, Count, Demand, Profit};
    use crate::editors::field;
    let lower = |s: &shared::Setting| s.key.to_lowercase();
    let mut used = vec![false; settings.len()];
    let mut out: Vec<AnyView> = Vec::new();
    for i in 0..settings.len() {
        if used[i] {
            continue;
        }
        let s = &settings[i];
        let key = lower(s);
        let caption = |keys: &[&str]| view! { <span class="hint raw-names">{keys.join(" · ")}</span> };
        // "Min X" with a matching "Max X" in the same block
        let partner =
            key.strip_prefix("min ").and_then(|rest| settings.iter().position(|o| lower(o) == format!("max {rest}")));
        let is_number = |s: &shared::Setting| matches!(s.kind, shared::Kind::Number { .. });
        if let Some(j) = partner.filter(|j| is_number(s) && is_number(&settings[*j])) {
            used[i] = true;
            used[j] = true;
            let (min, max) = (field(section, s), field(section, &settings[j]));
            let rest = s.key[4..].to_string();
            if key.contains("items") {
                out.push(view! {
                    <div class="row wide-row"><div class="row-label"><label>{rest}</label>{caption(&[&s.key, &settings[j].key])}</div>
                        <div class="row-control"><Count min=min max=max/></div></div>
                }.into_any());
            } else if key.contains("profit") || key.contains("gain") {
                let metric = metric_of(&s.key);
                out.push(view! {
                    <div class="row wide-row"><div class="row-label"><label>{rest}</label>{caption(&[&s.key, &settings[j].key])}</div>
                        <div class="row-control"><Profit min=min max=max metric=metric section=section.to_string()/></div></div>
                }.into_any());
            } else {
                used[j] = false;
                out.push(view! { <SettingRow section=section.to_string() setting=s.clone()/> }.into_any());
            }
            continue;
        }
        used[i] = true;
        let f = field(section, s);
        if let Some((_, options)) = cards.as_ref().filter(|(k, _)| *k == s.key) {
            out.push(
                view! { <OptionCards section=section.to_string() setting=s.clone() options=options.clone()/> }
                    .into_any(),
            );
            continue;
        }
        out.push(if key.starts_with("max duplicates") {
            view! { <div class="row"><div class="row-label"><label>{s.key.clone()}</label>{caption(&["copies you'd own / take"])}</div>
                <div class="row-control"><Copies f=f/></div></div> }.into_any()
        } else if key == "min demand" {
            view! { <div class="row wide-row"><div class="row-label"><label>{s.key.clone()}</label></div>
                <div class="row-control"><Demand f=f/></div></div> }.into_any()
        } else {
            view! { <SettingRow section=section.to_string() setting=s.clone()/> }.into_any()
        });
    }
    // Both items-per-side pairs: what they allow, upgrades and downgrades
    let find = |k: &str| settings.iter().find(|s| lower(s) == k).map(|s| field(section, s));
    if let (Some(a), Some(b), Some(c), Some(d)) =
        (find("min items yours"), find("max items yours"), find("min items theirs"), find("max items theirs"))
    {
        out.push(view! { <crate::controls::UpgradeDowngrade ymin=a ymax=b tmin=c tmax=d/> }.into_any());
    }
    out.collect_view().into_any()
}

/// Words a setting is also found by in the search (what people call it).
fn also_known_as(key: &str) -> &'static str {
    let k = key.to_lowercase();
    if k.contains("items yours") || k.contains("items theirs") {
        "upgrade upgrades downgrade downgrades trade size items per side"
    } else if k.contains("never give") || k.contains("never receive") || k == "nft" || k == "nfr" {
        "protected nft nfr keep"
    } else {
        ""
    }
}

/// A note from the config. Long ones fold to a few lines with "More".
#[component]
pub fn Note(text: String, lines: usize) -> impl IntoView {
    let long = text.lines().count() > lines + 1;
    let open = RwSignal::new(!long);
    // Lines laid out in columns with spaces ("  rap    only items...") keep
    // their alignment in a monospace font; the rest reads as normal text
    let table = |line: &str| line.starts_with("  ") || line.trim().contains("   ");
    let shown = text
        .lines()
        .map(|line| {
            let mono = table(line);
            view! { <span class="line" class:mono=mono>{line.to_string()}</span> }
        })
        .collect_view();
    view! {
        <div class="note" class:folded=move || !open.get()
            style=format!("--lines: {lines}")>
            {shown}
        </div>
        <Show when=move || long>
            <button class="link" on:click=move |_| open.update(|o| *o = !*o)>
                {move || if open.get() { "Less" } else { "More" }}
            </button>
        </Show>
    }
}

/// Settings whose name or note has every word typed in the search box.
#[component]
fn SearchResults() -> impl IntoView {
    let store = expect_context::<Store>();
    let query = search();
    view! {
        <header class="page-head">
            <p class="eyebrow">"Search"</p>
            <h1>{move || format!("“{}”", query.get().trim())}</h1>
        </header>
        {move || {
            let words: Vec<String> = query
                .get()
                .to_lowercase()
                .split_whitespace()
                .map(str::to_string)
                .collect();
            store.doc.with(|doc| {
                let Some(doc) = doc else { return ().into_any() };
                let mut found = Vec::new();
                for section in &doc.sections {
                    for block in &section.blocks {
                        let help = block.help.to_lowercase();
                        let settings: Vec<_> = block
                            .settings
                            .iter()
                            .filter(|s| {
                                let key = format!(
                                    "{} {} {}",
                                    s.key.to_lowercase(),
                                    also_known_as(&s.key),
                                    crate::editors::plain_name(&s.key).unwrap_or("").to_lowercase()
                                );
                                words.iter().all(|w| key.contains(w) || help.contains(w))
                            })
                            .cloned()
                            .collect();
                        if !settings.is_empty() {
                            found.push((section.name.clone(), Block { settings, ..block.clone() }));
                        }
                    }
                }
                if found.is_empty() {
                    return view! {
                        <p class="muted">"No setting matches. Try fewer words, like “cooldown” or “profit”."</p>
                    }
                    .into_any();
                }
                found
                    .into_iter()
                    .map(|(section, block)| {
                        let target = slug(&section);
                        view! {
                            <p class="result-section">
                                <a href=format!("#/settings/{target}") on:click=move |_| {
                                    query.set(String::new());
                                    store.go(Route::Settings(Some(target.clone())));
                                }>{section.clone()}</a>
                            </p>
                            <BlockView section=section block=Block { heading: None, ..block }/>
                        }
                    })
                    .collect_view()
                    .into_any()
            })
        }}
    }
}

/// Back / Next at the bottom, in the same order as the tabs.
#[component]
fn SectionSteps(current: String) -> impl IntoView {
    let store = expect_context::<Store>();
    let names: Vec<String> = store.doc.with_untracked(|d| {
        d.as_ref().map(|d| d.sections.iter().map(|s| s.name.clone()).collect()).unwrap_or_default()
    });
    let mut order: Vec<String> = GROUPS
        .iter()
        .flat_map(|(_, list)| list.iter())
        .filter_map(|n| names.iter().find(|x| x.eq_ignore_ascii_case(n)).cloned())
        .collect();
    order.extend(names.iter().filter(|n| !order.contains(n)).cloned().collect::<Vec<_>>());
    let at = order.iter().position(|n| crate::slug(n) == current).unwrap_or(0);
    let link = move |name: Option<&String>, label: &'static str| {
        name.cloned().map(|name| {
            let target = crate::slug(&name);
            view! {
                <a class="btn" href=format!("#/settings/{target}") on:click=move |_| store.go(Route::Settings(Some(target.clone())))>
                    {format!("{label} {}", friendly(&name))}
                </a>
            }
        })
    };
    view! {
        <div class="step-nav section-steps">
            {link(at.checked_sub(1).and_then(|i| order.get(i)), "←")}
            <span class="spacer"></span>
            {link(order.get(at + 1), "Next:")}
        </div>
    }
}

/// The group a section is in ("Making trades").
fn group_of(name: &str) -> &'static str {
    GROUPS
        .iter()
        .find(|(_, list)| list.iter().any(|n| n.eq_ignore_ascii_case(name)))
        .map_or("Other", |(label, _)| *label)
}

/// "← All sections / Making trades / Profit", and a jump-to menu.
#[component]
fn Crumbs(current: String) -> impl IntoView {
    let store = expect_context::<Store>();
    let names: Vec<String> = store.doc.with_untracked(|d| {
        d.as_ref().map(|d| d.sections.iter().map(|s| s.name.clone()).collect()).unwrap_or_default()
    });
    let selected = crate::slug(&current);
    view! {
        <nav class="crumbs" aria-label="Where you are">
            <a href="#/settings" on:click=move |_| store.go(Route::Settings(None))>"← All sections"</a>
            <span class="muted">"/"</span>
            <span class="muted">{group_of(&current)}</span>
            <span class="muted">"/"</span>
            <strong>{friendly(&current)}</strong>
            <span class="spacer"></span>
            <label class="jump">
                <span class="muted small">"Jump to"</span>
                <select on:change=move |ev| store.go(Route::Settings(Some(event_target_value(&ev))))>
                    {GROUPS.iter().map(|(label, list)| {
                        let here: Vec<&String> = list.iter().filter_map(|n| names.iter().find(|x| x.eq_ignore_ascii_case(n))).collect();
                        view! {
                            <optgroup label=*label>
                                {here.into_iter().map(|n| {
                                    let slug = crate::slug(n);
                                    view! { <option value=slug.clone() selected=slug == selected>{friendly(n)}</option> }
                                }).collect_view()}
                            </optgroup>
                        }
                    }).collect_view()}
                </select>
            </label>
        </nav>
    }
}

/// The Config home: every section as a card, by topic, like a blog's index.
#[component]
fn ConfigIndex() -> impl IntoView {
    let store = expect_context::<Store>();
    view! {
        {move || store.doc.with(|doc| {
            let Some(doc) = doc else { return view! { <p class="muted">"Loading…"</p> }.into_any() };
            let mut used = vec![false; doc.sections.len()];
            let mut groups: Vec<(&str, Vec<usize>)> = GROUPS
                .iter()
                .map(|(label, list)| {
                    let found: Vec<usize> = list
                        .iter()
                        .filter_map(|n| {
                            let i = doc.sections.iter().position(|s| s.name.eq_ignore_ascii_case(n))?;
                            used[i] = true;
                            Some(i)
                        })
                        .collect();
                    (*label, found)
                })
                .filter(|(_, l)| !l.is_empty())
                .collect();
            let rest: Vec<usize> = (0..doc.sections.len()).filter(|i| !used[*i]).collect();
            if !rest.is_empty() {
                groups.push(("Other", rest));
            }
            view! {
                <header class="page-head">
                    <h1>"Config"</h1>
                    <p class="lede">"Every setting, by topic. Pick one to read about it and change it; Setup walks you through the main ones."</p>
                </header>
                {groups.into_iter().map(|(label, idx)| view! {
                    <section class="index-group">
                        <h2 class="index-group-title">{label}</h2>
                        <div class="index-cards">
                            {idx.into_iter().map(|i| {
                                let sec = &doc.sections[i];
                                let name = sec.name.clone();
                                let target = crate::slug(&name);
                                let settings = sec.blocks.iter().map(|b| b.settings.len()).sum::<usize>();
                                let count_name = name.clone();
                                let unsaved = move || store.edits.try_with(|e| e.keys().filter(|(s, _)| *s == count_name).count()).unwrap_or(0);
                                view! {
                                    <a class="index-card" href=format!("#/settings/{target}")
                                        on:click=move |_| store.go(Route::Settings(Some(target.clone())))>
                                        <strong>{friendly(&name)}</strong>
                                        <span class="index-raw">{format!("[{name}]")}</span>
                                        <p>{section_about(&name).unwrap_or("")}</p>
                                        <span class="index-meta">
                                            {format!("{settings} settings")}
                                            {move || {
                                                let n = unsaved();
                                                (n > 0).then(|| view! { <span class="pill wait">{format!("{n} not saved")}</span> })
                                            }}
                                            <span class="index-go">"Read →"</span>
                                        </span>
                                    </a>
                                }
                            }).collect_view()}
                        </div>
                    </section>
                }).collect_view()}
            }.into_any()
        })}
    }
}
