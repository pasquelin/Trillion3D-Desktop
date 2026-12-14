//! `serde_json`: the user file as a value, its first integer setting changed, written pretty.

/// The line the bench changes for an incremental build of this candidate.
const MARK: i64 = 0;

/// Reads `text`, changes the first integer of `values`, writes it back.
pub fn read_write(text: &str) -> Result<String, String> {
    let mut doc: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let values = doc["values"]
        .as_object_mut()
        .ok_or(crate::NO_TABLE_OF_VALUES)?;
    let slot = values
        .values_mut()
        .find(|v| v.is_i64())
        .ok_or(crate::NO_INTEGER_SETTING)?;
    let changed = slot.as_i64().unwrap_or_default().wrapping_add(MARK + 1);
    *slot = serde_json::Value::from(changed);
    serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
}
