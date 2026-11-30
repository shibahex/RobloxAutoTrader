//! The guided setup: config.cfg regrouped by what you're trying to do, with
//! plain names. Each field points at the real settings it edits. A field whose
//! settings aren't in the config hides.

/// (section, setting) as config.cfg writes them (case doesn't matter).
pub type Ref = (&'static str, &'static str);

pub struct Step {
    pub slug: &'static str,
    pub title: &'static str,
    pub short: &'static str,
    pub intro: &'static str,
    pub cards: &'static [Card],
}

pub struct Card {
    pub title: &'static str,
    pub hint: &'static str,
    pub fields: &'static [Field],
    /// Folded under "More options".
    pub extra: bool,
    /// A picture of the card's settings, drawn above its fields.
    pub visual: Visual,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Visual {
    None,
    /// The cooldowns on one timeline.
    Cooldowns,
    /// What the items per side allow: upgrades, downgrades.
    Upgrade,
}

pub struct Field {
    pub label: &'static str,
    pub hint: &'static str,
    pub control: Control,
    /// Only shown while this setting has one of these values.
    pub when: Option<(Ref, &'static [&'static str])>,
}

pub struct Opt {
    pub value: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

pub enum Control {
    Toggle(Ref),
    /// A number with a unit; `none` labels the "off" button where None is allowed.
    Amount {
        r: Ref,
        unit: &'static str,
        none: Option<&'static str>,
    },
    /// Min and max profit, each in Robux or % of what you give.
    Profit {
        min: Ref,
        max: Ref,
    },
    /// Items per side, 1 to 4.
    Count {
        min: Ref,
        max: Ref,
    },
    /// Extra copies allowed, shown as copies (0 extra = 1 copy).
    Copies(Ref),
    /// Rolimons demand 0-4 by name.
    Demand(Ref),
    Choice {
        r: Ref,
        options: &'static [Opt],
    },
    Items(Ref),
    Tags {
        r: Ref,
        options: &'static [(&'static str, &'static str)],
    },
    /// Pick Trade By as a few named styles.
    Strategy(Ref),
    Webhook(Ref),
}

impl Control {
    pub fn refs(&self) -> Vec<Ref> {
        match self {
            Control::Profit { min, max } | Control::Count { min, max } => vec![*min, *max],
            Control::Toggle(r)
            | Control::Copies(r)
            | Control::Demand(r)
            | Control::Items(r)
            | Control::Strategy(r)
            | Control::Webhook(r)
            | Control::Amount { r, .. }
            | Control::Choice { r, .. }
            | Control::Tags { r, .. } => vec![*r],
        }
    }
}

const fn f(label: &'static str, hint: &'static str, control: Control) -> Field {
    Field { label, hint, control, when: None }
}

const fn when(label: &'static str, hint: &'static str, control: Control, r: Ref, is: &'static [&'static str]) -> Field {
    Field { label, hint, control, when: Some((r, is)) }
}

const fn card(title: &'static str, hint: &'static str, fields: &'static [Field]) -> Card {
    Card { title, hint, fields, extra: false, visual: Visual::None }
}

const fn more(title: &'static str, hint: &'static str, fields: &'static [Field]) -> Card {
    Card { title, hint, fields, extra: true, visual: Visual::None }
}

const OFF: &[&str] = &["false", "none", ""];
const ON: &[&str] = &["true"];

const fn amount(r: Ref, unit: &'static str) -> Control {
    Control::Amount { r, unit, none: None }
}

const fn amount_or(r: Ref, unit: &'static str, none: &'static str) -> Control {
    Control::Amount { r, unit, none: Some(none) }
}

/// Pick Trade By styles: (value, name, what it does).
pub const STRATEGIES: &[(&str, &str, &str)] = &[
    ("highest_likely_profit", "Smart", "Most profit for the chance they say yes"),
    ("blend: lowest_rap_gain, highest_accept_chance", "Easy yes", "Small RAP wins that get accepted"),
    ("highest_overall_gain", "Big wins", "Most profit, fewer accepts"),
    ("closest_score_based_on_overall_value", "Fair", "As close to an even trade as it can"),
];

pub const STYLE: &str = "style";

pub const STEPS: &[Step] = &[
    Step {
        slug: STYLE,
        title: "Your config",
        short: "Config",
        intro: "Everything here edits config.cfg in the bot's folder: the one file the bot reads. Save it under a name to keep a setup, or start over from a style. Then go through the steps to tune it.",
        cards: &[],
    },
    Step {
        slug: "profit",
        title: "Profit",
        short: "Profit",
        intro: "How much a trade has to win before the bot sends it.",
        cards: &[
            card("Overall", "Rolimons value, or RAP for items without one.", &[
                f("Each trade wins", "A max stops offers so greedy nobody takes them.",
                  Control::Profit { min: ("Profit", "Min Overall Profit"), max: ("Profit", "Max Overall Profit") }),
            ]),
            card("Value", "Only counts items with a Rolimons value.", &[
                f("Value won", "Above 0 means every trade gets you valued items.",
                  Control::Profit { min: ("Profit", "Min Value Profit"), max: ("Profit", "Max Value Profit") }),
                f("RAP-only trades skip this", "Off: trades with no valued items count as 0.",
                  Control::Toggle(("Profit", "Skip Value Profit If No Valued Items"))),
            ]),
            card("Robux", "", &[
                f("Add Robux to even out trades", "", Control::Toggle(("Trade Rules", "Add Robux"))),
                when("Most Robux per trade", "", amount(("Trade Rules", "Max Robux"), "R$"),
                     ("Trade Rules", "Add Robux"), ON),
            ]),
            more("RAP and Algorithm", "", &[
                f("RAP won", "", Control::Profit { min: ("Profit", "Min RAP Profit"), max: ("Profit", "Max RAP Profit") }),
                f("Algorithm won", "The bot's own price from sales history. Ignores price spikes.",
                  Control::Profit { min: ("Profit", "Min Algorithm Profit"), max: ("Profit", "Max Algorithm Profit") }),
                f("Valued items in the Algorithm", "", Control::Choice {
                    r: ("Profit", "Algorithm For Valued Items"),
                    options: &[
                        Opt { value: "rap_algo", label: "Sales estimate", hint: "" },
                        Opt { value: "rolimon_value", label: "Rolimons value", hint: "" },
                        Opt { value: "zero_value", label: "Leave out", hint: "" },
                    ],
                }),
            ]),
        ],
    },
    Step {
        slug: "items",
        title: "Your items",
        short: "Items",
        intro: "What the bot gives away and what it takes.",
        cards: &[
            Card { title: "Downgrade & Upgrade", hint: "", extra: false, visual: Visual::Upgrade, fields: &[
                f("You give", "", Control::Count { min: ("Trade Rules", "Min Items Yours"), max: ("Trade Rules", "Max Items Yours") }),
                f("You get", "", Control::Count { min: ("Trade Rules", "Min Items Theirs"), max: ("Trade Rules", "Max Items Theirs") }),
            ]},
            card("Protected items", "", &[
                f("Never give away", "", Control::Items(("Items", "Never Give"))),
                f("Never take", "", Control::Items(("Items", "Never Receive"))),
            ]),
            card("Copies", "", &[
                f("Own at most", "of the same item", Control::Copies(("Items", "Max Duplicates Owned"))),
                f("Take at most", "of the same item from one person", Control::Copies(("Items", "Max Duplicates From Trader"))),
            ]),
            card("Item quality", "", &[
                f("Lowest demand you'll take", "Valued items, by Rolimons demand.", Control::Demand(("Items", "Min Demand"))),
                f("RAP items sell at least", "", amount_or(("Items", "Min Daily Sales"), "a day", "Any")),
                f("Days between sales, at most", "", amount_or(("Items", "Max Days Between Sales"), "days", "Any")),
            ]),
            more("Projected and other items", "Projected = a price someone pushed up.", &[
                f("Use Rolimons' projected tag too", "", Control::Toggle(("Projected", "Use Rolimons Projected Flag"))),
                f("Trade away your projected items first", "", Control::Toggle(("Projected", "Prioritize Sending Projecteds"))),
                f("Trade for faces", "", Control::Toggle(("Trade Rules", "Receive Faces"))),
                f("Trade for gears", "", Control::Toggle(("Trade Rules", "Receive Gears"))),
            ]),
        ],
    },
    Step {
        slug: "traders",
        title: "Who to trade with",
        short: "Traders",
        intro: "Where the bot finds people, and who gets your 100 trades a day.",
        cards: &[
            card("Find people who own", "", &[
                f("", "", Control::Choice {
                    r: ("Finding Traders", "Scan Type"),
                    options: &[
                        Opt { value: "value", label: "Valued items", hint: "Finds people with valued items" },
                        Opt { value: "rap", label: "RAP items", hint: "Items without a Rolimons value" },
                        Opt { value: "both", label: "Both", hint: "" },
                    ],
                }),
                f("Items worth at least", "", amount(("Finding Traders", "Min Item Value"), "value")),
                f("Only people posting trade ads", "They're trading right now.",
                  Control::Toggle(("Finding Traders", "Scrape Rolimon Ads"))),
                f("Online players first", "", Control::Toggle(("Trade Partners", "Prefer Online"))),
            ]),
            card("Skip people", "", &[
                f("With fewer items than", "", amount(("Finding Traders", "Min Trader Items"), "items")),
                f("Worth more than", "Rich traders rarely take RAP trades.",
                  amount_or(("Finding Traders", "Max Trader Value"), "value", "No limit")),
            ]),
            Card { title: "Wait before trading someone again", hint: "", extra: false, visual: Visual::Cooldowns, fields: &[
                f("After any trade", "", amount(("Trade Partners", "Default Cooldown Days"), "days")),
                f("After they decline", "", amount(("Trade Partners", "Declined Cooldown Days"), "days")),
                f("If they never answer", "", amount(("Trade Partners", "Expired Cooldown Days"), "days")),
                f("After they accept", "", amount(("Trade Partners", "Accepted Cooldown Days"), "days")),
                f("Give up after", "", amount_or(("Trade Partners", "Max Declines"), "declines", "Never")),
            ]},
            card("Which trade to send", "When a few trades work with someone, the bot sends:", &[
                f("", "", Control::Strategy(("Picking Trades", "Pick Trade By"))),
            ]),
            more("Picking people", "The bot learns who accepts from your trade history.", &[
                f("Compare", "people, then send to the best one", amount(("Trade Partners", "Compare Traders"), "people")),
                f("Best means", "", Control::Choice {
                    r: ("Trade Partners", "Compare By"),
                    options: &[
                        Opt { value: "likely_profit", label: "Profit × chance", hint: "" },
                        Opt { value: "accept_chance", label: "Most likely yes", hint: "" },
                        Opt { value: "profit", label: "Most profit", hint: "" },
                    ],
                }),
                f("Check their Rolimons profile", "", Control::Toggle(("Trade Partners", "Check Rolimons Profile"))),
                f("Give them items on their wishlist", "", Control::Toggle(("Trade Partners", "Use Wishlist"))),
                f("Match what their trade ad asks for", "", Control::Toggle(("Trade Partners", "Match Ad Requests"))),
                f("Scan items whose owners accept more", "", Control::Toggle(("Trade Partners", "Learn Items"))),
            ]),
            more("Pace", "", &[
                f("Trades a day", "Roblox's limit is 100.", amount(("Trade Partners", "Daily Trade Limit"), "trades")),
                f("At most", "", amount_or(("Trade Partners", "Max Trades Per Hour"), "an hour", "No limit")),
            ]),
        ],
    },
    Step {
        slug: "incoming",
        title: "Inbound",
        short: "Inbound",
        intro: "What the bot does with trades other people send you.",
        cards: &[
            card("Autopilot", "", &[
                f("Accept good trades", "Ones that pass the profit below.", Control::Toggle(("Inbounds", "Accept Good Trades"))),
                f("Counter the rest", "Changes as few items as it can.", Control::Toggle(("Inbounds", "Counter"))),
                when("Leave trades you already win", "", Control::Toggle(("Inbounds", "Skip Countering Wins")),
                     ("Inbounds", "Counter"), ON),
                when("Lower your profit to find a counter", "Always still a win for you.",
                     Control::Toggle(("Inbounds", "Lower Profit If No Counter")), ("Inbounds", "Counter"), ON),
                when("Go down to", "of your profit", amount(("Inbounds", "Lowest Profit Percent"), "%"),
                     ("Inbounds", "Lower Profit If No Counter"), ON),
                f("Never decline", "Trades that don't pass are left for them to cancel. Counter spammers just stop getting counters.",
                  Control::Toggle(("Inbounds", "Never Decline"))),
                when("Decline when nothing works", "Off: left for the next check.",
                     Control::Toggle(("Inbounds", "Decline If No Counter")), ("Inbounds", "Never Decline"), OFF),
                f("Pay up to", "Robux a trade may ask you to add. It counts against the profit. 0 = never.",
                  amount(("Inbounds", "Max Robux To Pay"), "R$")),
            ]),
            card("Profit on incoming trades", "", &[
                f("Each trade wins", "", Control::Profit { min: ("Inbounds", "Min Overall Profit"), max: ("Inbounds", "Max Overall Profit") }),
                f("Value won", "", Control::Profit { min: ("Inbounds", "Min Value Profit"), max: ("Inbounds", "Max Value Profit") }),
            ]),
            more("Counters", "", &[
                f("Counters per person", "Then their trades get declined.",
                  amount_or(("Inbounds", "Max Counters Per Trader"), "counters", "No limit")),
                f("Check every", "", amount(("Inbounds", "Check Every Minutes"), "min")),
            ]),
        ],
    },
    Step {
        slug: "ads",
        title: "Ads and alerts",
        short: "Ads & alerts",
        intro: "Post Rolimons trade ads, and get Discord messages about your trades.",
        cards: &[
            card("Rolimons trade ads", "More ads, more trades sent to you.", &[
                f("Post trade ads", "", Control::Toggle(("Trade Ads", "Enabled"))),
                when("Every", "", amount(("Trade Ads", "Post Every Minutes"), "min"), ("Trade Ads", "Enabled"), ON),
                when("Offer", "", Control::Choice {
                    r: ("Trade Ads", "Offer Items Using"),
                    options: &[
                        Opt { value: "highest_value", label: "Best items", hint: "" },
                        Opt { value: "lowest_value", label: "Cheapest items", hint: "" },
                        Opt { value: "random", label: "Random", hint: "" },
                        Opt { value: "outbound", label: "From my trades", hint: "" },
                        Opt { value: "manual", label: "I'll pick", hint: "" },
                    ],
                }, ("Trade Ads", "Enabled"), ON),
                when("Items to offer", "", Control::Items(("Trade Ads", "Offer Item IDs")),
                     ("Trade Ads", "Offer Items Using"), &["manual"]),
                when("Ask for", "", Control::Tags {
                    r: ("Trade Ads", "Request Tags"),
                    options: &[
                        ("any", "Any"), ("demand", "Demand"), ("rares", "Rares"), ("robux", "Robux"),
                        ("upgrade", "Upgrade"), ("downgrade", "Downgrade"), ("wishlist", "Wishlist"),
                        ("projecteds", "Projecteds"), ("adds", "Adds"),
                    ],
                }, ("Trade Ads", "Enabled"), ON),
                when("Log into Rolimons for me", "Uses the account's Roblox login.",
                     Control::Toggle(("Trade Ads", "Auto Rolimons Login")), ("Trade Ads", "Enabled"), ON),
            ]),
            card("Discord", "Paste a webhook from a channel's settings (Integrations, Webhooks).", &[
                f("Trades sent", "", Control::Webhook(("Discord", "Send Webhook"))),
                f("Trades done", "", Control::Webhook(("Discord", "Completed Webhook"))),
                f("Problems", "", Control::Webhook(("Discord", "Error Webhook"))),
                f("Hide account names", "", Control::Toggle(("Discord", "Hide Username"))),
            ]),
        ],
    },
    Step {
        slug: "safety",
        title: "Safety",
        short: "Safety",
        intro: "Cancel trades that went bad, or try the bot without trading.",
        cards: &[
            card("Outbound", "", &[
                f("Cancel if you'd get a projected item", "Its price may crash.",
                  Control::Toggle(("Outbounds", "Cancel If Receiving Projected"))),
                f("Cancel if you'd give a projected item", "",
                  Control::Toggle(("Outbounds", "Cancel If Sending Projected"))),
                f("Keep them when you change settings", "Off: they must pass your new settings.",
                  Control::Toggle(("Outbounds", "Keep Trades On Config Change"))),
            ]),
            card("Test mode", "", &[
                f("Don't send trades", "Finds trades and logs them, sends nothing.",
                  Control::Toggle(("Debug", "Dont Send Trades"))),
            ]),
        ],
    },
];

pub fn step(slug: &str) -> Option<(usize, &'static Step)> {
    STEPS.iter().enumerate().find(|(_, s)| s.slug == slug)
}

/// Where a preset goes in the list (unknown ones last).
pub fn preset_rank(file: &str) -> usize {
    const ORDER: &[&str] = &[
        "small_value.cfg",
        "big_value.cfg",
        "rap_to_value.cfg",
        "value_to_rap.cfg",
        "rap_config.cfg",
        "rap_algorithm.cfg",
    ];
    ORDER.iter().position(|f| *f == file).unwrap_or(ORDER.len())
}

/// Friendly names for the presets in configs/ (others use their file name).
pub fn preset_name(file: &str) -> Option<&'static str> {
    Some(match file {
        "small_value.cfg" => "Starter",
        "big_value.cfg" => "Big inventory",
        "rap_config.cfg" => "RAP only",
        "rap_algorithm.cfg" => "RAP, careful",
        "rap_to_value.cfg" => "RAP to Value",
        "value_to_rap.cfg" => "Value to RAP",
        _ => return None,
    })
}
