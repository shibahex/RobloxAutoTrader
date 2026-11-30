//! Reading config.cfg into the page's model, and writing changed values back
//! without touching anything else (comments, order, spacing).
//!
//! Mirrors the Python Config Manager (config_manager.read_settings and
//! account_settings.set_options) so both edit the file the same way.

use std::collections::HashMap;

use shared::{Block, Change, ConfigDoc, Kind, PickOption, Section};

use crate::meta;

/// Sections a beginner shouldn't need; the page tucks them away.
const ADVANCED: &[&str] = &["debug", "info"];

pub fn parse(file: &str, text: &str, defaults: Option<&str>) -> ConfigDoc {
    let defaults = defaults.map(default_values).unwrap_or_default();

    let mut sections: Vec<Section> = Vec::new();
    // Comment lines waiting for the setting they describe
    let mut pending: Vec<String> = Vec::new();
    let mut heading: Option<String> = None;
    // The last line was a setting (a setting right under it shares its note)
    let mut after_setting = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(name) = section_name(trimmed) {
            sections.push(Section {
                name: name.to_string(),
                intro: String::new(),
                blocks: Vec::new(),
                advanced: ADVANCED.contains(&name.to_lowercase().as_str()),
            });
            pending.clear();
            heading = None;
            after_setting = false;
            continue;
        }
        let Some(section) = sections.last_mut() else {
            continue; // the notes at the top of the file
        };
        if let Some(note) = comment(trimmed) {
            if let Some(title) = heading_text(note) {
                heading = Some(title);
                pending.clear();
            } else if !is_rule(note) {
                pending.push(note.to_string());
            }
            after_setting = false;
            continue;
        }
        if trimmed.is_empty() {
            if section.blocks.is_empty() && !pending.is_empty() {
                if !section.intro.is_empty() {
                    section.intro.push_str("\n\n");
                }
                section.intro.push_str(&pending.join("\n"));
            }
            pending.clear();
            after_setting = false;
            continue;
        }
        let Some((key, value)) = split_setting(trimmed) else {
            continue;
        };
        let help = pending.join("\n");
        pending.clear();
        let default = defaults.get(&(section.name.to_lowercase(), key.to_lowercase())).cloned();
        let setting = shared::Setting {
            kind: kind_for(&section.name, key, value, default.as_deref(), &help),
            key: key.to_string(),
            value: value.to_string(),
            default,
        };
        // No note of its own: it belongs with the setting above it
        // ("Min Overall Profit" / "Max Overall Profit")
        let joins_last = help.is_empty() && heading.is_none() && after_setting;
        match section.blocks.last_mut() {
            Some(block) if joins_last => block.settings.push(setting),
            _ => section.blocks.push(Block { heading: heading.take(), help, settings: vec![setting] }),
        }
        after_setting = true;
    }

    // A setting that's None with no default to go by: a number if the
    // settings sharing its note are ("Max Overall Profit = None" next to
    // "Min Overall Profit = 450"). Otherwise it stays free text, which never
    // refuses a value the bot would take.
    for block in sections.iter_mut().flat_map(|s| s.blocks.iter_mut()) {
        if block.settings.iter().any(|s| matches!(s.kind, Kind::Number { .. })) {
            for setting in &mut block.settings {
                if setting.kind == Kind::Text && is_none(&setting.value) {
                    setting.kind = Kind::Number { nullable: true };
                }
            }
        }
    }

    let description = sections
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case("info"))
        .and_then(|s| s.blocks.iter().flat_map(|b| &b.settings).find(|x| x.key.eq_ignore_ascii_case("description")))
        .map(|s| s.value.clone())
        .filter(|d| !d.is_empty());

    ConfigDoc {
        file: file.to_string(),
        description,
        sections: sections.into_iter().filter(|s| !s.blocks.is_empty()).collect(),
    }
}

/// (section, key) lowercased -> value, from config.default.cfg.
fn default_values(text: &str) -> HashMap<(String, String), String> {
    let mut values = HashMap::new();
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(name) = section_name(trimmed) {
            section = name.to_lowercase();
        } else if comment(trimmed).is_none() {
            if let Some((key, value)) = split_setting(trimmed) {
                values.insert((section.clone(), key.to_lowercase()), value.to_string());
            }
        }
    }
    values
}

fn section_name(line: &str) -> Option<&str> {
    line.strip_prefix('[')?.strip_suffix(']').map(str::trim)
}

fn comment(line: &str) -> Option<&str> {
    let note = line.strip_prefix('#').or_else(|| line.strip_prefix(';'))?;
    Some(note.strip_prefix(' ').unwrap_or(note).trim_end())
}

/// "--- Cooldowns: days before ... ---" or "===== Overall Profit =====".
fn heading_text(note: &str) -> Option<String> {
    for mark in ['-', '='] {
        let fence: String = std::iter::repeat_n(mark, 3).collect();
        if note.starts_with(&fence) && note.ends_with(&fence) && note.len() > 6 {
            let title = note.trim_matches(mark).trim();
            if !title.is_empty() {
                return Some(title.to_string());
            }
        }
    }
    None
}

/// A comment that's only a line of = or - (a banner).
fn is_rule(note: &str) -> bool {
    let n = note.trim();
    !n.is_empty() && n.chars().all(|c| c == '=' || c == '-')
}

fn split_setting(line: &str) -> Option<(&str, &str)> {
    let at = line.find(['=', ':'])?;
    let key = line[..at].trim();
    if key.is_empty() {
        return None;
    }
    Some((key, line[at + 1..].trim()))
}

fn is_none(value: &str) -> bool {
    matches!(value.trim().to_lowercase().as_str(), "none" | "null" | "")
}

fn is_number(value: &str) -> bool {
    value.trim().replace('_', "").parse::<f64>().is_ok()
}

fn kind_for(section: &str, key: &str, value: &str, default: Option<&str>, help: &str) -> Kind {
    let id = (section.to_lowercase(), key.to_lowercase());
    let id = (id.0.as_str(), id.1.as_str());
    if let Some(options) = meta::choices(id) {
        return Kind::Choice { options };
    }
    if meta::is_item_list(id) {
        return Kind::Items;
    }
    if meta::is_text(id) {
        return Kind::Text;
    }
    if let Some(options) = meta::tags(id) {
        return Kind::Tags { options };
    }
    if meta::is_pick(id) {
        return Kind::Pick {
            options: meta::PICKS
                .iter()
                .map(|(name, help)| PickOption { name: name.to_string(), help: help.to_string() })
                .collect(),
        };
    }
    let is_bool = |v: &str| matches!(v.trim().to_lowercase().as_str(), "true" | "false");
    if is_bool(value) || default.is_some_and(is_bool) {
        return Kind::Bool;
    }
    let looks_numeric = |v: &str| is_number(v);
    // "Max Days Offline = None" with "None = off" in its note: an optional
    // number (text settings that are off are left empty instead)
    let is_limit = ["min ", "max ", "minimum ", "maximum "].iter().any(|p| key.to_lowercase().starts_with(p));
    let off_number = value.trim().eq_ignore_ascii_case("none") && (help.contains("None") || is_limit);
    if looks_numeric(value) || default.is_some_and(looks_numeric) || off_number {
        // Min/Max profit and gain lines: None = no limit, like the bot reads them
        let profit = is_limit && ["profit", "gain"].iter().any(|w| key.to_lowercase().contains(w));
        let nullable = is_none(value) || default.is_some_and(is_none) || help.contains("None") || profit;
        return Kind::Number { nullable };
    }
    Kind::Text
}

/// Checks a new value for its setting and writes it the way the bot reads it.
pub fn clean_value(kind: &Kind, raw: &str) -> Result<String, String> {
    let value = raw.trim();
    match kind {
        Kind::Bool => match value.to_lowercase().as_str() {
            "true" => Ok("True".into()),
            "false" => Ok("False".into()),
            _ => Err("must be True or False".into()),
        },
        Kind::Choice { options } => options
            .iter()
            .find(|o| o.eq_ignore_ascii_case(value))
            .cloned()
            .ok_or_else(|| format!("must be one of: {}", options.join(", "))),
        Kind::Number { nullable } => {
            if is_none(value) {
                return if *nullable { Ok("None".into()) } else { Err("needs a number".into()) };
            }
            let plain = value.replace([',', '_'], "");
            plain
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .map(|_| plain.clone())
                .ok_or_else(|| "must be a number".into())
        }
        Kind::Items => {
            let ids = list(value);
            if let Some(bad) = ids.iter().find(|id| !id.chars().all(|c| c.is_ascii_digit())) {
                return Err(format!("{bad} isn't an item ID (numbers only)"));
            }
            Ok(join(&ids))
        }
        Kind::Tags { options } => {
            let mut picked = Vec::new();
            for tag in list(value) {
                match options.iter().find(|o| o.eq_ignore_ascii_case(&tag)) {
                    Some(known) if !picked.contains(known) => picked.push(known.clone()),
                    Some(_) => {}
                    None => return Err(format!("{tag} isn't one of: {}", options.join(", "))),
                }
            }
            Ok(join(&picked))
        }
        Kind::Pick { options } => {
            let (blend, names) = pick_parts(value);
            if names.is_empty() {
                return Err("pick at least one option".into());
            }
            if let Some(bad) = names.iter().find(|n| !options.iter().any(|o| &o.name == *n)) {
                return Err(format!("{bad} isn't a Pick Trade By option"));
            }
            Ok(if blend { format!("blend: {}", names.join(", ")) } else { names.join(" + ") })
        }
        Kind::Text => {
            if value.contains('\n') {
                Err("must be one line".into())
            } else {
                Ok(value.to_string())
            }
        }
    }
}

/// "blend: a, b" -> (true, [a, b]); "a + b" -> (false, [a, b]).
pub fn pick_parts(text: &str) -> (bool, Vec<String>) {
    let text = text.trim();
    let blend = text.to_lowercase().starts_with("blend:");
    let body = if blend { &text[6..] } else { text };
    let names = body.split([',', '+']).map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect();
    (blend, names)
}

fn list(value: &str) -> Vec<String> {
    if is_none(value) {
        return Vec::new();
    }
    value.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn join(values: &[String]) -> String {
    if values.is_empty() {
        "None".into()
    } else {
        values.join(", ")
    }
}

/// Writes the changes into the config text, keeping everything else as is.
/// Every change is checked first; nothing is written if one is wrong.
pub fn apply(text: &str, doc: &ConfigDoc, changes: &[Change]) -> Result<String, shared::ApiError> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for change in changes {
        let fail = |message: String| shared::ApiError {
            message,
            section: Some(change.section.clone()),
            key: Some(change.key.clone()),
        };
        let setting = doc
            .sections
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&change.section))
            .and_then(|s| s.blocks.iter().flat_map(|b| &b.settings).find(|x| x.key.eq_ignore_ascii_case(&change.key)))
            .ok_or_else(|| fail(format!("[{}] {} isn't in the config", change.section, change.key)))?;
        let value = clean_value(&setting.kind, &change.value).map_err(|why| fail(format!("{}: {why}", setting.key)))?;
        let line = find_line(&lines, &change.section, &setting.key)
            .ok_or_else(|| fail(format!("[{}] {} isn't in the config", change.section, change.key)))?;
        lines[line] = format!("{} = {}", setting.key, value);
    }
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

fn find_line(lines: &[String], section: &str, key: &str) -> Option<usize> {
    let start = lines.iter().position(|l| section_name(l.trim()).is_some_and(|n| n.eq_ignore_ascii_case(section)))?;
    for (i, line) in lines.iter().enumerate().skip(start + 1) {
        let trimmed = line.trim();
        if section_name(trimmed).is_some() {
            break;
        }
        if comment(trimmed).is_some() {
            continue;
        }
        if let Some((k, _)) = split_setting(trimmed) {
            if k.eq_ignore_ascii_case(key) {
                return Some(i);
            }
        }
    }
    None
}
