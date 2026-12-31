//! `toml_edit`, as the design uses it: the document read with the position of each value,
//! then edited in place (its decor kept) and written.

/// The line the bench changes for an incremental build of this candidate.
const MARK: i64 = 0;

/// The sum of the positions of the values of `table` and of its tables: what a reader with
/// positions reads. The same walk as kdl's, over the whole document.
fn positions(table: &toml_edit::Table) -> usize {
    table
        .iter()
        .map(|(_, item)| match item {
            toml_edit::Item::Value(v) => v.span().map_or(0, |s| s.start),
            toml_edit::Item::Table(t) => positions(t),
            _ => 0,
        })
        .sum()
}

/// Reads `text`, changes the first integer of `values`, writes it back.
pub fn read_write(text: &str) -> Result<String, String> {
    let doc = toml_edit::Document::parse(text).map_err(|e| e.to_string())?;
    if positions(doc.as_table()) == 0 {
        return Err(crate::NO_POSITION.into());
    }
    let mut doc = doc.into_mut();
    let slot = doc["values"]
        .as_table_mut()
        .and_then(|t| {
            t.iter_mut()
                .find_map(|(_, i)| i.as_value_mut().filter(|v| v.is_integer()))
        })
        .ok_or(crate::NO_INTEGER_SETTING)?;
    let changed = slot.as_integer().unwrap_or_default().wrapping_add(MARK + 1);
    let decor = std::mem::take(slot.decor_mut());
    *slot = toml_edit::Value::from(changed);
    *slot.decor_mut() = decor;
    Ok(doc.to_string())
}
