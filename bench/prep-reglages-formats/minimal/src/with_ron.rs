//! `ron`: the user file as a map by serde, its first integer setting changed, written pretty.

use std::collections::BTreeMap;

/// The line the bench changes for an incremental build of this candidate.
const MARK: i64 = 0;

/// The value as an integer, when it is one.
fn integer(value: &ron::Value) -> Option<i64> {
    use ron::value::Number;
    match value {
        ron::Value::Number(Number::I8(i)) => Some(i64::from(*i)),
        ron::Value::Number(Number::I16(i)) => Some(i64::from(*i)),
        ron::Value::Number(Number::I32(i)) => Some(i64::from(*i)),
        ron::Value::Number(Number::I64(i)) => Some(*i),
        ron::Value::Number(Number::U8(i)) => Some(i64::from(*i)),
        ron::Value::Number(Number::U16(i)) => Some(i64::from(*i)),
        ron::Value::Number(Number::U32(i)) => Some(i64::from(*i)),
        ron::Value::Number(Number::U64(i)) => i64::try_from(*i).ok(),
        _ => None,
    }
}

/// Reads `text`, changes the first integer of `values`, writes it back.
pub fn read_write(text: &str) -> Result<String, String> {
    let mut doc: BTreeMap<String, ron::Value> = ron::from_str(text).map_err(|e| e.to_string())?;
    let Some(ron::Value::Map(values)) = doc.get_mut("values") else {
        return Err("no table of values".into());
    };
    let slot = values
        .iter_mut()
        .map(|(_, v)| v)
        .find(|v| integer(v).is_some())
        .ok_or("no integer setting")?;
    let old = integer(slot).unwrap_or_default();
    *slot = ron::Value::Number(ron::value::Number::from(old.wrapping_add(MARK + 1)));
    ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())
}
