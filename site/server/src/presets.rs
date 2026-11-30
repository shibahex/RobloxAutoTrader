//! The configs/ folder: ready-made configs a beginner can start from.

use std::path::Path;

use shared::{Change, ConfigRef, Preset};

use crate::{config, files};

pub fn list(dir: &Path) -> Vec<Preset> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut presets: Vec<Preset> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "cfg"))
        .filter_map(|p| {
            let file = p.file_name()?.to_str()?.to_string();
            let text = std::fs::read_to_string(&p).ok()?;
            let doc = config::parse(&file, &text, None);
            Some(Preset { file, description: doc.description.clone(), highlights: highlights(&doc) })
        })
        .collect();
    presets.sort_by(|a, b| a.file.cmp(&b.file));
    presets
}

pub fn value<'a>(doc: &'a shared::ConfigDoc, section: &str, key: &str) -> Option<&'a str> {
    doc.sections
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(section))?
        .blocks
        .iter()
        .flat_map(|b| &b.settings)
        .find(|s| s.key.eq_ignore_ascii_case(key))
        .map(|s| s.value.trim())
}

/// A preset's main choices in plain words, for its card.
fn highlights(doc: &shared::ConfigDoc) -> Vec<String> {
    let mut out = Vec::new();
    match value(doc, "Finding Traders", "Scan Type").map(str::to_lowercase).as_deref() {
        Some("value") => out.push("Trades for valued items".to_string()),
        Some("rap") => out.push("Trades for RAP items".to_string()),
        Some("both") => out.push("Trades for any items".to_string()),
        _ => {}
    }
    if let Some(n) = value(doc, "Profit", "Min Overall Profit").and_then(|v| v.parse::<f64>().ok()) {
        let percent = n != 0.0 && n.abs() < 1.0;
        let amount = if percent {
            format!("{}%", (n.abs() * 1000.0).round() / 10.0)
        } else {
            (n.abs().round() as i64).to_string()
        };
        out.push(if n > 0.0 {
            format!("Wins {amount}+ a trade")
        } else if n == 0.0 {
            "Never loses Overall".to_string()
        } else {
            format!("Can lose up to {amount} Overall")
        });
    }
    if let Some(n) = value(doc, "Trade Rules", "Max Items Yours").and_then(|v| v.parse::<f64>().ok()) {
        out.push(format!("Gives up to {} items", n as i64));
    }
    out
}

/// Replaces config.cfg with a preset. The old config is kept as
/// config.backup.cfg, and the [Discord] webhooks carry over (they're yours,
/// not part of a preset).
pub fn apply(bot_dir: &Path, file: &str) -> Result<(), String> {
    // Only a plain file name from configs/, never a path
    if file.contains(['/', '\\']) || file.starts_with('.') || !file.ends_with(".cfg") {
        return Err("That isn't a preset.".into());
    }
    replace_config(bot_dir, &bot_dir.join("configs").join(file), file)
}

/// config.cfg := source, keeping the old one as config.backup.cfg and its
/// webhooks.
fn replace_config(bot_dir: &Path, source: &Path, file: &str) -> Result<(), String> {
    let preset = std::fs::read_to_string(source).map_err(|e| format!("Couldn't read {file}: {e}"))?;
    let target = bot_dir.join("config.cfg");
    let old = std::fs::read_to_string(&target).ok();

    let mut text = preset.clone();
    if let Some(old) = &old {
        std::fs::write(bot_dir.join("config.backup.cfg"), old)
            .map_err(|e| format!("Couldn't back up config.cfg: {e}"))?;
        text = keep_discord(old, &preset);
    }
    files::write_atomic(&target, text.as_bytes()).map_err(|e| format!("Couldn't write config.cfg: {e}"))
}

pub(crate) fn keep_discord(old: &str, preset: &str) -> String {
    let before = config::parse("config.cfg", old, None);
    let after = config::parse("preset", preset, None);
    let Some(discord) = before.sections.iter().find(|s| s.name.eq_ignore_ascii_case("discord")) else {
        return preset.to_string();
    };
    let changes: Vec<Change> = discord
        .blocks
        .iter()
        .flat_map(|b| &b.settings)
        .filter(|s| !s.value.is_empty())
        .map(|s| Change { section: discord.name.clone(), key: s.key.clone(), value: s.value.clone() })
        .collect();
    // A preset without one of these settings just doesn't get it
    let known: Vec<Change> =
        changes.into_iter().filter(|c| config::apply(preset, &after, std::slice::from_ref(c)).is_ok()).collect();
    config::apply(preset, &after, &known).unwrap_or_else(|_| preset.to_string())
}

// ---------------------------------------------------- copying and merging ---

fn path_of(bot_dir: &Path, config: &ConfigRef) -> Result<std::path::PathBuf, String> {
    Ok(match config {
        ConfigRef::Every => bot_dir.join("config.cfg"),
        ConfigRef::Account(id) => bot_dir.join("configs").join("accounts").join(format!("{id}.cfg")),
        ConfigRef::Saved(name) => bot_dir.join(MINE).join(format!("{}.cfg", clean_name(name)?)),
    })
}

/// A config's text. An account without its own config uses config.cfg.
fn text_of(bot_dir: &Path, config: &ConfigRef) -> Result<String, String> {
    let path = path_of(bot_dir, config)?;
    let path =
        if matches!(config, ConfigRef::Account(_)) && !path.exists() { bot_dir.join("config.cfg") } else { path };
    std::fs::read_to_string(&path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))
}

/// `from`'s values for every setting in `sections` (all if empty) that
/// `into` also has, except [Discord]: the target keeps its webhooks.
pub fn merged(from: &str, into: &str, sections: &[String]) -> String {
    let source = config::parse("source", from, None);
    let target = config::parse("target", into, None);
    let wanted = |name: &str| {
        !name.eq_ignore_ascii_case("discord")
            && (sections.is_empty() || sections.iter().any(|s| s.eq_ignore_ascii_case(name)))
    };
    let changes: Vec<Change> = source
        .sections
        .iter()
        .filter(|s| wanted(&s.name))
        .flat_map(|s| s.blocks.iter().flat_map(|b| &b.settings).map(move |x| (s, x)))
        .map(|(s, x)| Change { section: s.name.clone(), key: x.key.clone(), value: x.value.clone() })
        // A setting the target doesn't have (an older config) is skipped
        .filter(|c| config::apply(into, &target, std::slice::from_ref(c)).is_ok())
        .collect();
    config::apply(into, &target, &changes).unwrap_or_else(|_| into.to_string())
}

/// Copies or merges one config into others (see shared::CopyConfig). Each
/// target is backed up next to itself as NAME.backup.cfg first. Returns how
/// many configs changed.
pub fn copy(bot_dir: &Path, from: &ConfigRef, to: &[ConfigRef], sections: &[String]) -> Result<usize, String> {
    let source = text_of(bot_dir, from)?;
    let mut changed = 0;
    for target in to.iter().filter(|t| *t != from) {
        let path = path_of(bot_dir, target)?;
        let old = text_of(bot_dir, target)?;
        let new = merged(&source, &old, sections);
        if new == old {
            continue;
        }
        if path.exists() {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("config");
            std::fs::write(path.with_file_name(format!("{stem}.backup.cfg")), &old)
                .map_err(|e| format!("Couldn't back up {}: {e}", path.display()))?;
        } else if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        files::write_atomic(&path, new.as_bytes()).map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
        changed += 1;
    }
    Ok(changed)
}

// ------------------------------------------------------------ your configs ---

const MINE: &str = "configs/mine";

/// A name safe to be a file name: letters, numbers, spaces, - and _.
fn clean_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 40 {
        return Err("Give it a name (up to 40 letters).".into());
    }
    if !name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')) {
        return Err("Use only letters, numbers, spaces, - and _ in the name.".into());
    }
    Ok(name.to_string())
}

fn same_settings(a: &str, b: &str) -> bool {
    let strip = |t: &str| -> Vec<String> {
        t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect()
    };
    strip(a) == strip(b)
}

pub fn saved(bot_dir: &Path) -> Vec<shared::SavedConfig> {
    let current = std::fs::read_to_string(bot_dir.join("config.cfg")).unwrap_or_default();
    let Ok(entries) = std::fs::read_dir(bot_dir.join(MINE)) else { return Vec::new() };
    let mut list: Vec<shared::SavedConfig> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "cfg"))
        .filter_map(|p| {
            let name = p.file_stem()?.to_str()?.to_string();
            let text = std::fs::read_to_string(&p).ok()?;
            let saved = std::fs::metadata(&p)
                .ok()?
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|d| d.as_secs() as i64);
            let doc = config::parse(&name, &text, None);
            Some(shared::SavedConfig {
                current: same_settings(&text, &current),
                name,
                saved,
                highlights: highlights(&doc),
            })
        })
        .collect();
    list.sort_by(|a, b| b.saved.cmp(&a.saved));
    list
}

/// Saves config.cfg as configs/mine/NAME.cfg (replacing one of that name).
pub fn save_as(bot_dir: &Path, name: &str) -> Result<(), String> {
    let name = clean_name(name)?;
    let text =
        std::fs::read_to_string(bot_dir.join("config.cfg")).map_err(|e| format!("Couldn't read config.cfg: {e}"))?;
    std::fs::create_dir_all(bot_dir.join(MINE)).map_err(|e| format!("Couldn't make {MINE}: {e}"))?;
    files::write_atomic(&bot_dir.join(MINE).join(format!("{name}.cfg")), text.as_bytes())
        .map_err(|e| format!("Couldn't save it: {e}"))
}

/// Switches config.cfg to a saved one (the old one goes to config.backup.cfg).
pub fn use_saved(bot_dir: &Path, name: &str) -> Result<(), String> {
    let name = clean_name(name)?;
    let path = bot_dir.join(MINE).join(format!("{name}.cfg"));
    if !path.exists() {
        return Err(format!("There's no saved config called {name}."));
    }
    replace_config(bot_dir, &path, &format!("{name}.cfg"))
}

pub fn delete_saved(bot_dir: &Path, name: &str) -> Result<(), String> {
    let name = clean_name(name)?;
    std::fs::remove_file(bot_dir.join(MINE).join(format!("{name}.cfg"))).map_err(|e| format!("Couldn't delete it: {e}"))
}
