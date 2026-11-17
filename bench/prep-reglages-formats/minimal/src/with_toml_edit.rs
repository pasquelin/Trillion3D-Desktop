//! `toml_edit`, as the design uses it: the document read with the position of each value,
//! then edited in place (its decor kept) and written.

/// The line the bench changes for an incremental build of this candidate.
const MARK: i64 = 0;

/// Reads `text`, changes the first integer of `values`, writes it back.
pub fn read_write(text: &str) -> Result<String, String> {
    let doc = toml_edit::Document::parse(text).map_err(|e| e.to_string())?;
    let values = doc
        .get("values")
        .and_then(toml_edit::Item::as_table)
        .ok_or("no table of values")?;
    // Every value with its position, as the engine's reader takes them.
    let positioned = values
        .iter()
        .filter_map(|(_, item)| item.as_value()?.span())
        .count();
    if positioned != values.len() {
        return Err("a value without a position".into());
    }
    let mut doc = doc.into_mut();
    let slot = doc["values"]
        .as_table_mut()
        .and_then(|t| {
            t.iter_mut()
                .find_map(|(_, i)| i.as_value_mut().filter(|v| v.is_integer()))
        })
        .ok_or("no integer setting")?;
    let changed = slot.as_integer().unwrap_or_default().wrapping_add(MARK + 1);
    let decor = slot.decor().clone();
    *slot = toml_edit::Value::from(changed);
    *slot.decor_mut() = decor;
    Ok(doc.to_string())
}
