//! Which editor each setting gets, keyed by how config.cfg writes it.
//! Ported from config_manager.py (CHOICES, ITEM_LISTS, TAG_LISTS, PICK_HELP)
//! and trade_algorithm.SELECT_TRADE_OPTIONS. Keep them in step.

type Id<'a> = (&'a str, &'a str);

pub fn choices(id: Id) -> Option<Vec<String>> {
    let options: &[&str] = match id {
        ("profit", "algorithm for valued items") => &["rap_algo", "rolimon_value", "zero_value"],
        ("finding traders", "scan type") => &["rap", "value", "both"],
        ("trade ads", "offer items using") => &["highest_value", "lowest_value", "random", "outbound", "manual"],
        ("trade partners", "compare by") => &["likely_profit", "accept_chance", "profit"],
        ("mass sender", "send to") => &["Owners", "Queue", "Value Range"],
        _ => return None,
    };
    Some(options.iter().map(|s| s.to_string()).collect())
}

/// Free text even when it reads None (a file path, not an amount).
pub fn is_text(id: Id) -> bool {
    matches!(id, ("mass sender", "config file"))
}

pub fn is_item_list(id: Id) -> bool {
    matches!(
        id,
        ("items", "never give")
            | ("items", "never receive")
            | ("trade ads", "offer item ids")
            | ("trade ads", "request item ids")
            | ("mass sender", "always receive")
            | ("mass sender", "always send")
    )
}

pub fn tags(id: Id) -> Option<Vec<String>> {
    match id {
        ("trade ads", "request tags") => Some(
            ["any", "demand", "rares", "robux", "upgrade", "downgrade", "wishlist", "projecteds", "adds"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        ),
        _ => None,
    }
}

pub fn is_pick(id: Id) -> bool {
    id == ("picking trades", "pick trade by")
}

/// Pick Trade By options with a plain-words explanation.
pub const PICKS: &[(&str, &str)] = &[
    ("highest_likely_profit", "Most likely profit: accept chance × profit"),
    ("highest_accept_chance", "Most likely to be accepted"),
    ("lowest_rap_gain", "Smallest RAP gain (fair, gets accepted more)"),
    ("highest_rap_gain", "Biggest RAP gain"),
    ("lowest_value_gain", "Smallest Value gain"),
    ("highest_value_gain", "Biggest Value gain"),
    ("lowest_overall_gain", "Smallest Overall gain"),
    ("highest_overall_gain", "Biggest Overall gain"),
    ("lowest_algo_gain", "Smallest RAP Algorithm gain"),
    ("highest_algo_gain", "Biggest RAP Algorithm gain"),
    ("closest_score_based_on_overall_value", "Most even trade by Overall"),
    ("closest_score_based_on_rap", "Most even trade by RAP"),
    ("lowest_sum_of_trade_value", "Smallest trade by total Value"),
    ("highest_sum_of_trade_value", "Biggest trade by total Value"),
    ("lowest_sum_of_trade_rap", "Smallest trade by total RAP"),
    ("highest_sum_of_trade_rap", "Biggest trade by total RAP"),
    ("lowest_sum_of_overall_value", "Smallest trade by total Overall"),
    ("highest_sum_of_overall_value", "Biggest trade by total Overall"),
    ("lowest_demand", "Lowest demand of all items"),
    ("highest_demand", "Highest demand of all items"),
    ("lowest_volume_gain", "Least daily sales gained"),
    ("highest_volume_gain", "Most daily sales gained"),
    ("lowest_sum_of_volume", "Least daily sales of all items"),
    ("highest_sum_of_volume", "Most daily sales of all items"),
    ("upgrade", "You give more items than you get"),
    ("downgrade", "You get more items than you give"),
    ("random", "Random (in a chain: random among ties)"),
];
