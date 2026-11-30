//! The [Mass Sender]'s progress, from the files it keeps:
//! mass_sender_owners.json (where it got to on each item), mass_sent_trades.json
//! (the trades it sent, last 14 days) and trade_partners.json (their results).
//! Also the mass configs ([Mass Sender] Config File) in configs/mass/.

use std::path::Path;

use serde_json::Value;
use shared::{MassConfigRow, MassStatus, MassTarget, TradeStats};

use crate::files::read_json;

pub fn status(bot_dir: &Path) -> MassStatus {
    let owners = read_json(&bot_dir.join("mass_sender_owners.json"));
    let targets = owners
        .as_object()
        .into_iter()
        .flatten()
        .map(|(id, entry)| MassTarget {
            id: id.clone(),
            done: entry.get("done").and_then(Value::as_bool).unwrap_or(false),
            started: entry.get("started").and_then(Value::as_f64).map(|t| t as i64),
        })
        .collect();
    let sent_recently = read_json(&bot_dir.join("mass_sent_trades.json"))
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
        .filter_map(Value::as_object)
        .map(|trades| trades.len() as u32)
        .sum();
    let mut results = TradeStats::default();
    let partners = read_json(&bot_dir.join("trade_partners.json"));
    let sent = partners.as_object().into_iter().flat_map(|o| o.values()).filter_map(|a| a.get("sent")?.as_object());
    for trade in sent.flat_map(|s| s.values()) {
        if trade.get("source").and_then(Value::as_str) != Some("mass") {
            continue;
        }
        results.sent += 1;
        match trade.get("outcome").and_then(Value::as_str) {
            Some("accepted") => results.accepted += 1,
            Some("declined") => results.declined += 1,
            Some("countered") => results.countered += 1,
            Some("expired") => results.expired += 1,
            _ => {}
        }
    }
    MassStatus { targets, sent_recently, results }
}

// ------------------------------------------------------- mass configs ---
// [Mass Sender] Config File: a short config read over config.cfg for mass
// trades only. The page keeps them in configs/mass/ (not configs/, where
// every file is a ready-made config to start from).

/// Where mass configs live, as config.cfg writes the path.
pub const MASS_DIR: &str = "configs/mass";

const HEADER: &str = "# Settings for [Mass Sender] trades only (config.cfg [Mass Sender] Config\n\
# File). Read over config.cfg: only the lines here change anything, every\n\
# other setting comes from config.cfg. config.cfg's [Mass Sender] profit\n\
# lines aren't used while this file is: [Profit] here is how much mass\n\
# trades win.\n";

/// "configs/mass/legit.cfg" (or just "legit") -> the file, if it's a plain
/// name in configs/mass/.
pub fn config_path(bot_dir: &Path, file: &str) -> Result<std::path::PathBuf, String> {
    let name = file.trim().trim_start_matches(&format!("{MASS_DIR}/")).trim_end_matches(".cfg");
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err("Use a name with only letters, numbers, - and _.".into());
    }
    Ok(bot_dir.join(MASS_DIR).join(format!("{name}.cfg")))
}

/// The mass configs, as config.cfg writes them ("configs/mass/legit.cfg").
pub fn config_files(bot_dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(bot_dir.join(MASS_DIR))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|name| name.ends_with(".cfg"))
        .map(|name| format!("{MASS_DIR}/{name}"))
        .collect();
    files.sort();
    files
}

/// Every setting in a mass config, in file order. A missing file has none.
pub fn read_config(bot_dir: &Path, file: &str) -> Result<Vec<MassConfigRow>, String> {
    let text = std::fs::read_to_string(config_path(bot_dir, file)?).unwrap_or_default();
    let mut section = String::new();
    let mut rows = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_string();
            continue;
        }
        if let Some((key, value)) = line.split_once(['=', ':']) {
            rows.push(MassConfigRow { section: section.clone(), key: key.trim().into(), value: value.trim().into() });
        }
    }
    Ok(rows)
}

/// Writes a mass config: its settings grouped by section, under the note
/// the file starts with (or the usual one).
pub fn write_config(bot_dir: &Path, file: &str, rows: &[MassConfigRow]) -> Result<(), String> {
    let path = config_path(bot_dir, file)?;
    for row in rows {
        let bad = |s: &str| s.trim().is_empty() || s.contains(['\n', '\r', '[', ']']);
        if bad(&row.section) || bad(&row.key) || row.key.contains(['=', ':']) || row.value.contains(['\n', '\r']) {
            return Err(format!("[{}] {} isn't a setting line", row.section, row.key));
        }
        if row.section.eq_ignore_ascii_case("Mass Sender") {
            return Err("[Mass Sender] is set in config.cfg, not in a mass config.".into());
        }
    }
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let header: String =
        old.lines().take_while(|l| l.trim_start().starts_with('#')).map(|l| format!("{l}\n")).collect();
    let mut text = if header.is_empty() { HEADER.to_string() } else { header };
    let mut sections: Vec<&str> = Vec::new();
    for row in rows {
        if !sections.iter().any(|s| s.eq_ignore_ascii_case(&row.section)) {
            sections.push(row.section.trim());
        }
    }
    for section in sections {
        text.push_str(&format!("\n[{section}]\n"));
        for row in rows.iter().filter(|r| r.section.trim().eq_ignore_ascii_case(section)) {
            text.push_str(&format!("{} = {}\n", row.key.trim(), row.value.trim()));
        }
    }
    std::fs::create_dir_all(path.parent().unwrap_or(bot_dir)).map_err(|e| e.to_string())?;
    crate::files::write_atomic(&path, text.as_bytes()).map_err(|e| format!("Couldn't save {}: {e}", path.display()))
}
