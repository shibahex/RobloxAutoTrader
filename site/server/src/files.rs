use std::io::Write;
use std::path::Path;

use serde_json::Value;

/// Writes a file through a temporary one and a rename, so the bot never reads
/// a half-written file (handle_json.write_data does the same).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".site-tmp");
    let temp = std::path::PathBuf::from(temp);
    {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    std::fs::rename(&temp, path)
}

/// A JSON file the bot keeps; Null if it's missing or unreadable.
pub fn read_json(path: &Path) -> Value {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

/// Saves JSON the way Python's json.dump(..., indent=4) does.
pub fn write_json(path: &Path, data: &Value) -> Result<(), String> {
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(data, &mut ser).map_err(|e| e.to_string())?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    write_atomic(path, &out).map_err(|e| format!("Couldn't save {name}: {e}"))
}

/// An id stored as a number or a string (Roblox and the bot use both).
pub fn id(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}
