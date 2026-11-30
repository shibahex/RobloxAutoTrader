//! Setup: config.cfg as a few short steps (see guide.rs).

use gloo_net::http::Method;
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{ConfigDoc, Preset, Setting, UsePreset};

use crate::controls::{Amount, Choice, Copies, Count, Demand, Profit, Strategy, Tags, Toggle, Webhook};
use crate::editors::{field, Field as Value, Items};
use crate::guide::{self, Card, Control, Field, Ref, Step, STEPS, STYLE};
use crate::{api, Route, Store};

/// The setting a guide Ref points at: (its section as written, the setting).
pub fn find(doc: &ConfigDoc, (section, key): Ref) -> Option<(String, Setting)> {
    let s = doc.sections.iter().find(|s| s.name.eq_ignore_ascii_case(section))?;
    let setting = s.blocks.iter().flat_map(|b| &b.settings).find(|x| x.key.eq_ignore_ascii_case(key))?;
    Some((s.name.clone(), setting.clone()))
}

pub fn value_of(doc: &ConfigDoc, r: Ref) -> Option<Value> {
    find(doc, r).map(|(section, setting)| field(&section, &setting))
}

fn available(doc: &ConfigDoc, f: &Field) -> bool {
    f.control.refs().into_iter().all(|r| find(doc, r).is_some())
}

#[component]
pub fn SetupPage(slug: Option<String>) -> impl IntoView {
    let store = expect_context::<Store>();
    let (index, step) = slug.as_deref().and_then(guide::step).unwrap_or((0, &STEPS[0]));

    view! {
        <div class="page setup">
            <Steps current=index/>
            {move || store.editing.get().map(|id| view! {
                <div class="notice own-banner"><p><strong>"Editing one account's own config. "</strong>
                    {format!("These steps change configs/accounts/{id}.cfg, used only by that account. Pick \"Every account\" on the Config page to edit config.cfg again. Styles and saved configs below still replace config.cfg.")}</p></div>
            })}
            <header class="page-head">
                // Which config these steps change: the default one unless an
                // account's own config is picked (the banner above says so)
                <p class="step-count">{move || match store.editing.get() {
                    Some(id) => format!("Account {id}'s config · Step {} of {}", index + 1, STEPS.len()),
                    None => format!("Default config (config.cfg), used by every account · Step {} of {}", index + 1, STEPS.len()),
                }}</p>
                <h1>{step.title}</h1>
                <p class="lede">{step.intro}</p>
            </header>
            {if step.slug == STYLE {
                view! { <ConfigState/><MyConfigs/><h2 class="group-heading">"Start from a style"</h2><StylePicker/> }.into_any()
            } else {
                view! {
                    {move || {
                        if let Some(error) = store.doc_error.get() {
                            return view! { <div class="notice bad">{error}</div> }.into_any();
                        }
                        store.doc.with(|doc| match doc {
                            None => view! { <p class="muted">"Loading…"</p> }.into_any(),
                            Some(doc) => view! { <StepCards step=step doc=doc.clone()/> }.into_any(),
                        })
                    }}
                }.into_any()
            }}
            <StepNav index=index/>
        </div>
    }
}

#[component]
fn Steps(current: usize) -> impl IntoView {
    let store = expect_context::<Store>();
    view! {
        <nav class="steps" aria-label="Setup steps">
            {STEPS.iter().enumerate().map(|(i, s)| {
                let slug = s.slug;
                view! {
                    <a href=format!("#/setup/{slug}") class="step"
                        class:active={i == current} class:done={i < current}
                        aria-current=(i == current).then_some("step")
                        on:click=move |_| store.go(Route::Setup(Some(slug.to_string())))>
                        <span class="step-dot">{i + 1}</span>
                        <span class="step-name">{s.short}</span>
                    </a>
                }
            }).collect_view()}
        </nav>
    }
}

#[component]
fn StepNav(index: usize) -> impl IntoView {
    let store = expect_context::<Store>();
    let last = index + 1 == STEPS.len();
    let back = index.checked_sub(1).map(|i| STEPS[i].slug);
    let next = STEPS.get(index + 1).map(|s| (s.slug, s.short));
    view! {
        <div class="step-nav">
            {back.map(|slug| view! {
                <button class="btn ghost" on:click=move |_| store.go(Route::Setup(Some(slug.into())))>
                    "Back"
                </button>
            })}
            <span class="spacer"></span>
            {match next {
                Some((slug, name)) => view! {
                    <button class="btn primary" on:click=move |_| {
                        store.go(Route::Setup(Some(slug.into())));
                        window().scroll_to_with_x_and_y(0.0, 0.0);
                    }>{format!("Next: {name}")}</button>
                }.into_any(),
                None => view! {
                    <button class="btn primary" on:click=move |_| {
                        if last && store.edits.with(|e| !e.is_empty()) {
                            store.save();
                        } else {
                            store.say("All set. Press Start in the top bar to trade with these settings.");
                        }
                        store.go(Route::Home);
                    }>"Save and finish"</button>
                }.into_any(),
            }}
        </div>
    }
}

#[component]
fn StepCards(step: &'static Step, doc: ConfigDoc) -> impl IntoView {
    let shown = |c: &&Card| c.fields.iter().any(|f| available(&doc, f));
    let main: Vec<&Card> = step.cards.iter().filter(|c| !c.extra).filter(shown).collect();
    let extra: Vec<&Card> = step.cards.iter().filter(|c| c.extra).filter(shown).collect();
    let open = RwSignal::new(false);
    let render = |cards: Vec<&'static Card>, doc: &ConfigDoc| {
        cards.into_iter().map(|c| view! { <CardView card=c doc=doc.clone()/> }).collect_view()
    };
    let extra_count = extra.len();

    let extra_view = render(extra, &doc);
    view! {
        <div class="cards">{render(main, &doc)}</div>
        {(extra_count > 0).then(|| view! {
            <button class="more-toggle" aria-expanded=move || open.get().to_string()
                on:click=move |_| open.update(|o| *o = !*o)>
                <span>{move || if open.get() { "Fewer options" } else { "More options" }}</span>
                <span class="chev" class:up=move || open.get()></span>
            </button>
            <div class="cards" class:hidden=move || !open.get()>{extra_view}</div>
        })}
    }
}

#[component]
fn CardView(card: &'static Card, doc: ConfigDoc) -> impl IntoView {
    let fields = card
        .fields
        .iter()
        .filter(|f| available(&doc, f))
        .map(|f| view! { <FieldRow field=f doc=doc.clone()/> })
        .collect_view();
    view! {
        <section class="card">
            <header class="card-head">
                <h2>{card.title}</h2>
                {(!card.hint.is_empty()).then(|| view! { <p>{card.hint}</p> })}
            </header>
            {(card.visual == guide::Visual::Cooldowns).then(|| view! { <CooldownTimeline doc=doc.clone()/> })}
            <div class="fields">{fields}</div>
            {(card.visual == guide::Visual::Upgrade).then(|| {
                let v = |k| value_of(&doc, ("Trade Rules", k));
                match (v("Min Items Yours"), v("Max Items Yours"), v("Min Items Theirs"), v("Max Items Theirs")) {
                    (Some(a), Some(b), Some(c), Some(d)) => Some(view! { <crate::controls::UpgradeDowngrade ymin=a ymax=b tmin=c tmax=d/> }),
                    _ => None,
                }
            })}
        </section>
    }
}

/// The cooldowns as bars on one 14+ day line: when each kind of trader can
/// get another trade.
#[component]
fn CooldownTimeline(doc: ConfigDoc) -> impl IntoView {
    let rows: Vec<(&'static str, &'static str, Option<Value>)> = vec![
        ("If they never answer", "c-countered", value_of(&doc, ("Trade Partners", "Expired Cooldown Days"))),
        ("After they accept", "c-accepted", value_of(&doc, ("Trade Partners", "Accepted Cooldown Days"))),
        ("After any trade", "c-value", value_of(&doc, ("Trade Partners", "Default Cooldown Days"))),
        ("After they decline", "c-declined", value_of(&doc, ("Trade Partners", "Declined Cooldown Days"))),
    ];
    let days =
        move |f: &Option<Value>| f.as_ref().and_then(|f| f.value.get().trim().parse::<f64>().ok()).unwrap_or(0.0);
    let rows = StoredValue::new(rows);
    view! {
        <div class="timeline" aria-hidden="true">
            {move || {
                let longest = rows.with_value(|r| r.iter().map(|(_, _, f)| days(f)).fold(14.0, f64::max));
                rows.with_value(|r| r.iter().map(|(label, class, f)| {
                    let d = days(f);
                    view! {
                        <div class="timeline-row">
                            <span class="timeline-label">{*label}</span>
                            <span class="timeline-track">
                                <span class=format!("timeline-bar {class}") style=format!("width: {:.1}%", d / longest * 100.0)></span>
                            </span>
                            <span class="timeline-days">{format!("{d} days")}</span>
                        </div>
                    }
                }).collect_view())
            }}
            <p class="muted small">"Bars show how long the bot waits before trading that person again."</p>
        </div>
    }
}

#[component]
fn FieldRow(field: &'static Field, doc: ConfigDoc) -> impl IntoView {
    let store = expect_context::<Store>();
    let refs: Vec<(String, String)> =
        field.control.refs().into_iter().filter_map(|r| find(&doc, r).map(|(s, x)| (s, x.key))).collect();
    let refs = StoredValue::new(refs);
    let changed =
        Memo::new(move |_| refs.with_value(|refs| store.edits.with(|e| refs.iter().any(|id| e.contains_key(id)))));
    let undo = move |_| {
        store.edits.update(|e| {
            refs.with_value(|refs| {
                refs.iter().for_each(|id| {
                    e.remove(id);
                })
            })
        });
    };
    // Shown only while another setting has certain values
    let visible = {
        let gate = field.when.and_then(|(r, is)| value_of(&doc, r).map(|v| (v, is)));
        move || match gate {
            Some((v, is)) => is.iter().any(|want| v.value.get().trim().eq_ignore_ascii_case(want)),
            None => true,
        }
    };
    let control = control_view(&field.control, &doc);
    let inline = matches!(field.control, Control::Toggle(_));
    let wide = field.label.is_empty()
        || matches!(
            field.control,
            Control::Profit { .. }
                | Control::Strategy(_)
                | Control::Items(_)
                | Control::Tags { .. }
                | Control::Webhook(_)
        )
        || matches!(&field.control, Control::Choice { options, .. } if options.iter().any(|o| !o.hint.is_empty()));

    view! {
        <div class="field" class:inline=inline class:wide=wide class:changed=changed
            class:hidden=move || !visible()>
            {(!field.label.is_empty() || !field.hint.is_empty()).then(|| view! {
                <div class="field-text">
                    <span class="field-label">{field.label}</span>
                    {(!field.hint.is_empty()).then(|| view! { <span class="field-hint">{field.hint}</span> })}
                    <Show when=move || changed.get()>
                        <button type="button" class="undo" on:click=undo>"Undo"</button>
                    </Show>
                </div>
            })}
            <div class="field-control">{control}</div>
        </div>
    }
}

fn control_view(control: &'static Control, doc: &ConfigDoc) -> AnyView {
    let v = |r: Ref| value_of(doc, r).expect("checked by available()");
    match control {
        Control::Toggle(r) => view! { <Toggle f=v(*r)/> }.into_any(),
        Control::Amount { r, unit, none } => view! { <Amount f=v(*r) unit=*unit none=*none/> }.into_any(),
        Control::Profit { min, max } => {
            let metric = crate::controls::metric_of(min.1);
            view! { <Profit min=v(*min) max=v(*max) metric=metric section=min.0/> }.into_any()
        }
        Control::Count { min, max } => view! { <Count min=v(*min) max=v(*max)/> }.into_any(),
        Control::Copies(r) => view! { <Copies f=v(*r)/> }.into_any(),
        Control::Demand(r) => view! { <Demand f=v(*r)/> }.into_any(),
        Control::Choice { r, options } => view! { <Choice f=v(*r) options=*options/> }.into_any(),
        Control::Items(r) => {
            let id = format!("guide-{}", crate::slug(&format!("{} {}", r.0, r.1)));
            view! { <Items f=v(*r) input_id=id/> }.into_any()
        }
        Control::Tags { r, options } => view! { <Tags f=v(*r) options=*options/> }.into_any(),
        Control::Strategy(r) => view! { <Strategy f=v(*r)/> }.into_any(),
        Control::Webhook(r) => view! { <Webhook f=v(*r)/> }.into_any(),
    }
}

// ------------------------------------------------------------------ styles ---

/// Step 1: the presets in configs/ as cards.
#[component]
fn StylePicker() -> impl IntoView {
    let store = expect_context::<Store>();
    let presets: RwSignal<Option<Vec<Preset>>> = RwSignal::new(None);
    let asking = RwSignal::new(None::<String>);
    let working = RwSignal::new(false);
    let problem = RwSignal::new(None::<String>);

    spawn_local(async move {
        match api::get::<Vec<Preset>>("/api/presets").await {
            Ok(list) => {
                let _ = presets.try_set(Some(list));
            }
            Err(e) => {
                let _ = problem.try_set(Some(e.message));
            }
        }
    });

    let apply = move |file: String| {
        working.set(true);
        spawn_local(async move {
            let body = UsePreset { file: file.clone() };
            match api::send::<ConfigDoc>(Method::POST, "/api/presets/use", Some(&body)).await {
                Ok(doc) => {
                    store.doc.set(Some(doc));
                    store.doc_error.set(None);
                    store.edits.set(Default::default());
                    store.say_changed("Style changed. Your old settings are in config.backup.cfg.");
                    let _ = asking.try_set(None);
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
            let _ = working.try_set(false);
        });
    };
    let in_use = move || store.doc.with(|d| d.as_ref().and_then(|d| d.description.clone()));

    view! {
        {move || problem.get().map(|p| view! { <div class="notice bad">{p}</div> })}
        <div class="styles">
            {move || presets.get().map(|mut list| {
                // Starter first, then the order in guide::preset_rank
                list.sort_by_key(|p| guide::preset_rank(&p.file));
                list
            }).map(|list| list.into_iter().map(|p| {
                let file = p.file.clone();
                let name = guide::preset_name(&file)
                    .map(str::to_string)
                    .unwrap_or_else(|| file.trim_end_matches(".cfg").replace('_', " "));
                let description = p.description.clone().unwrap_or_default();
                let current = {
                    let description = description.clone();
                    Memo::new(move |_| !description.is_empty() && in_use().as_deref() == Some(description.as_str()))
                };
                let (ask_file, is_asking_file, apply_file) = (file.clone(), file.clone(), file.clone());
                let is_asking = move || asking.get().as_deref() == Some(is_asking_file.as_str());
                view! {
                    <article class="style-card" class:current=move || current.get()>
                        <div class="style-title">
                            <h2>{name.clone()}</h2>
                            {(p.file == "small_value.cfg").then(|| view! { <span class="pill new">"Start here"</span> })}
                        </div>
                        <p>{description}</p>
                        <ul class="style-facts">
                            {p.highlights.iter().map(|h| view! { <li>{h.clone()}</li> }).collect_view()}
                        </ul>
                        <div class="style-actions">
                            {move || if current.get() {
                                view! { <span class="pill on">"In use"</span> }.into_any()
                            } else if is_asking() {
                                let f = apply_file.clone();
                                view! {
                                    <span class="confirm-text">"Replaces your settings"</span>
                                    <button class="btn primary small" disabled=move || working.get()
                                        on:click=move |_| apply(f.clone())>"Use it"</button>
                                    <button class="btn ghost small" on:click=move |_| asking.set(None)>"Cancel"</button>
                                }.into_any()
                            } else {
                                let f = ask_file.clone();
                                view! {
                                    <button class="btn small" on:click=move |_| asking.set(Some(f.clone()))>"Use this style"</button>
                                }.into_any()
                            }}
                        </div>
                    </article>
                }
            }).collect_view())}
        </div>
        <p class="muted small">"Your Discord webhooks stay when you switch."</p>
    }
}

/// Where the config is and what it is: shown first, so it's clear whether
/// this is a first setup or an edit.
#[component]
fn ConfigState() -> impl IntoView {
    let store = expect_context::<Store>();
    view! {
        <div class="notice config-state">
            {move || match (store.status.get().map(|s| s.has_config), store.doc.with(|d| d.as_ref().and_then(|d| d.description.clone()))) {
                (Some(false), _) => view! {
                    <p><strong>"First time? "</strong>"There's no config.cfg yet. Pick a style below: it makes config.cfg for you, then the next steps tune it."</p>
                }.into_any(),
                (_, about) => view! {
                    <p><strong>"You have a config. "</strong>
                        {about.map(|a| format!("It says: \"{}\". ", a.trim_end_matches('.'))).unwrap_or_default()}
                        "The steps edit it in place, and the running bot picks up saved changes on its next round. Picking a style below replaces it (the old one is kept as config.backup.cfg)."</p>
                }.into_any(),
            }}
        </div>
    }
}

/// Configs you saved (configs/mine): switch between setups, save the
/// current one under a name, delete old ones.
#[component]
fn MyConfigs() -> impl IntoView {
    let store = expect_context::<Store>();
    let list: RwSignal<Vec<shared::SavedConfig>> = RwSignal::new(Vec::new());
    let name = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let problem = RwSignal::new(None::<String>);
    let reload = move || {
        spawn_local(async move {
            if let Ok(found) = api::get::<Vec<shared::SavedConfig>>("/api/myconfigs").await {
                let _ = list.try_set(found);
            }
        });
    };
    reload();
    let save = move || {
        let body = shared::ConfigName { name: name.get_untracked() };
        busy.set(true);
        problem.set(None);
        spawn_local(async move {
            match api::send::<Vec<shared::SavedConfig>>(Method::POST, "/api/myconfigs", Some(&body)).await {
                Ok(found) => {
                    let _ = list.try_set(found);
                    let _ = name.try_set(String::new());
                    store.say(format!("Saved as {}.", body.name.trim()));
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
            let _ = busy.try_set(false);
        });
    };
    let switch = move |n: String| {
        busy.set(true);
        spawn_local(async move {
            let body = shared::ConfigName { name: n.clone() };
            match api::send::<ConfigDoc>(Method::POST, "/api/myconfigs/use", Some(&body)).await {
                Ok(doc) => {
                    store.doc.set(Some(doc));
                    store.doc_error.set(None);
                    store.edits.set(Default::default());
                    store.say_changed(format!("Now using {n}. The old config is in config.backup.cfg."));
                    reload();
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
            let _ = busy.try_set(false);
        });
    };
    let delete = move |n: String| {
        spawn_local(async move {
            let url = format!("/api/myconfigs/{}", js_sys::encode_uri_component(&n));
            match api::send::<Vec<shared::SavedConfig>>(Method::DELETE, &url, None::<&()>).await {
                Ok(found) => {
                    let _ = list.try_set(found);
                }
                Err(e) => {
                    let _ = problem.try_set(Some(e.message));
                }
            }
        });
    };
    view! {
        <section class="card my-configs">
            <header class="card-head"><h2>"Your saved configs"</h2>
                <p>"Keep more than one setup and switch between them. Saving keeps config.cfg as it is now, so save your changes first."</p></header>
            {move || problem.get().map(|p| view! { <div class="notice bad">{p}</div> })}
            <div class="saved-list">
                {move || {
                    let items = list.get();
                    if items.is_empty() {
                        return view! { <p class="muted small">"None yet. Save the current one below."</p> }.into_any();
                    }
                    items.into_iter().map(|c| {
                        let (use_name, del_name) = (c.name.clone(), c.name.clone());
                        view! {
                            <div class="saved-config" class:current=c.current>
                                <div>
                                    <strong>{c.name.clone()}</strong>
                                    <span class="muted small">{format!(" · saved {}", crate::ui::ago(c.saved))}</span>
                                    <ul class="style-facts">{c.highlights.iter().take(3).map(|h| view! { <li>{h.clone()}</li> }).collect_view()}</ul>
                                </div>
                                <div class="saved-actions">
                                    {if c.current {
                                        view! { <span class="pill on">"In use"</span> }.into_any()
                                    } else {
                                        view! { <button class="btn small" disabled=move || busy.get() on:click=move |_| switch(use_name.clone())>"Use"</button> }.into_any()
                                    }}
                                    <button class="btn ghost small" on:click=move |_| delete(del_name.clone())>"Delete"</button>
                                </div>
                            </div>
                        }
                    }).collect_view().into_any()
                }}
            </div>
            <div class="add-person">
                <input type="text" placeholder="Name, like \"Value upgrades\"" prop:value=move || name.get()
                    on:input=move |ev| name.set(event_target_value(&ev))
                    on:keydown=move |ev| if ev.key() == "Enter" { save() }/>
                <button class="btn" disabled=move || busy.get() || name.with(|n| n.trim().is_empty()) on:click=move |_| save()>"Save current config"</button>
            </div>
        </section>
    }
}
