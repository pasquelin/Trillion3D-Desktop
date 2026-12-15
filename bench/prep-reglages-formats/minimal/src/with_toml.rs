//! `toml` (witness): the user file as a table by serde, its first integer setting changed,
//! written by serde.

/// The line the bench changes for an incremental build of this candidate.
const MARK: i64 = 0;

/// Reads `text`, changes the first integer of `values`, writes it back.
pub fn read_write(text: &str) -> Result<String, String> {
    let mut doc: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    let slot = doc
        .get_mut("values")
        .and_then(toml::Value::as_table_mut)
        .and_then(|t| t.iter_mut().map(|(_, v)| v).find(|v| v.is_integer()))
        .ok_or(crate::NO_INTEGER_SETTING)?;
    let changed = slot.as_integer().unwrap_or_default().wrapping_add(MARK + 1);
    *slot = toml::Value::Integer(changed);
    toml::to_string(&doc).map_err(|e| e.to_string())
}
