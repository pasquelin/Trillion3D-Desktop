//! A field a type does not know, found inside a value (not at the top of its block): put back
//! into the canonical text of that value, in the inline table its path names. The path is in
//! ranks, as the reader of values gives it: the rank of a field, of a variant, of an item; an
//! optional value takes no step. The text is the one the writer of components writes: inline
//! tables and lists, strings with their escapes, no comment.

use t3dd_reflect::{FieldDesc, TypeDesc, TypeKind, ValueKind};

use crate::format::syntax::scalars::write_key;

/// Where the next step of a path looks.
#[derive(Clone, Copy)]
enum Level {
    /// A value of this type.
    Value(&'static TypeDesc),
    /// The table of the named fields of a variant.
    Fields(&'static [FieldDesc]),
    /// The list of the fields by rank of a variant.
    Ranked(&'static [FieldDesc]),
}

/// Writes into `out` the text `value` (the canonical text of a field of type `desc`) with the
/// entry `name = text` added to the inline table that `steps` names inside it; `false`, `out`
/// untouched, when the steps name no inline table of the text.
pub(crate) fn splice_unknown(
    value: &str,
    desc: &'static TypeDesc,
    steps: impl Iterator<Item = u32>,
    name: &str,
    text: &str,
    out: &mut String,
) -> bool {
    let mut level = Level::Value(desc);
    let mut span = (0, value.len());
    let mut steps = steps.peekable();
    loop {
        // An optional value takes no step: its text is that of its item.
        if let Level::Value(inner) = level
            && inner.value_kind == ValueKind::Optional
            && let Some(item) = inner.fields.first()
        {
            level = Level::Value(item.type_desc());
            continue;
        }
        let Some(&step) = steps.peek() else {
            break;
        };
        let Some((next_level, next_span)) = enter(value, span, level, step) else {
            return false;
        };
        steps.next();
        level = next_level;
        span = next_span;
    }
    let bytes = value.as_bytes();
    let start = skip_blank(bytes, span.0);
    if bytes.get(start) != Some(&b'{') {
        return false;
    }
    let Some(end) = value_end(bytes, start, false) else {
        return false;
    };
    let body = value.get(start + 1..end - 1).unwrap_or_default().trim();
    out.push_str(value.get(..start).unwrap_or_default());
    out.push_str("{ ");
    if !body.is_empty() {
        out.push_str(body);
        out.push_str(", ");
    }
    write_key(name, out);
    out.push_str(" = ");
    out.push_str(text);
    out.push_str(" }");
    out.push_str(value.get(end..).unwrap_or_default());
    true
}

/// The level and the span the step `step` leads to, from the value at `span` of `level`.
fn enter(
    value: &str,
    span: (usize, usize),
    level: Level,
    step: u32,
) -> Option<(Level, (usize, usize))> {
    let step = step as usize;
    match level {
        Level::Value(desc) => match desc.kind {
            TypeKind::Struct => {
                let field = desc.fields.get(step)?;
                let found = table_value(value, span, field.name)?;
                Some((Level::Value(field.type_desc()), found))
            }
            TypeKind::Tuple if desc.is_wrapper() => {
                let field = desc.fields.first()?;
                (step == 0).then_some((Level::Value(field.type_desc()), span))
            }
            TypeKind::Tuple => {
                let field = desc.fields.get(step)?;
                let found = list_item(value, span, step)?;
                Some((Level::Value(field.type_desc()), found))
            }
            TypeKind::Enum => {
                let variant = desc.variants.get(step)?;
                let found = table_value(value, span, variant.name)?;
                // Fields by rank are named by their rank: one is written as that field, more
                // as a list; named fields as a table.
                let level = if variant
                    .fields
                    .first()
                    .is_some_and(|first| first.name == "0")
                {
                    Level::Ranked(variant.fields)
                } else {
                    Level::Fields(variant.fields)
                };
                Some((level, found))
            }
            TypeKind::Opaque => {
                let item = desc.fields.first()?;
                let found = list_item(value, span, step)?;
                Some((Level::Value(item.type_desc()), found))
            }
        },
        Level::Fields(fields) => {
            let field = fields.get(step)?;
            let found = table_value(value, span, field.name)?;
            Some((Level::Value(field.type_desc()), found))
        }
        Level::Ranked(fields) => {
            let field = fields.get(step)?;
            let found = if fields.len() == 1 {
                (step == 0).then_some(span)?
            } else {
                list_item(value, span, step)?
            };
            Some((Level::Value(field.type_desc()), found))
        }
    }
}

/// The span of the value of the key `key` of the inline table at `span`.
fn table_value(value: &str, span: (usize, usize), key: &str) -> Option<(usize, usize)> {
    let bytes = value.as_bytes();
    let mut at = skip_blank(bytes, span.0);
    if bytes.get(at) != Some(&b'{') {
        return None;
    }
    at += 1;
    loop {
        at = skip_blank(bytes, at);
        if at >= span.1 || bytes.get(at) == Some(&b'}') {
            return None;
        }
        let key_end = value_end(bytes, at, true)?;
        let found = value.get(at..key_end)?;
        at = skip_blank(bytes, key_end);
        if bytes.get(at) != Some(&b'=') {
            return None;
        }
        at = skip_blank(bytes, at + 1);
        let end = value_end(bytes, at, false)?;
        if unquoted(found) == key {
            return Some((at, end));
        }
        at = skip_blank(bytes, end);
        if bytes.get(at) == Some(&b',') {
            at += 1;
        }
    }
}

/// The span of the item `rank` of the list at `span`.
fn list_item(value: &str, span: (usize, usize), rank: usize) -> Option<(usize, usize)> {
    let bytes = value.as_bytes();
    let mut at = skip_blank(bytes, span.0);
    if bytes.get(at) != Some(&b'[') {
        return None;
    }
    at += 1;
    let mut index = 0;
    loop {
        at = skip_blank(bytes, at);
        if at >= span.1 || bytes.get(at) == Some(&b']') {
            return None;
        }
        let end = value_end(bytes, at, false)?;
        if index == rank {
            return Some((at, end));
        }
        index += 1;
        at = skip_blank(bytes, end);
        if bytes.get(at) == Some(&b',') {
            at += 1;
        }
    }
}

/// A key as written, without its quotes.
fn unquoted(key: &str) -> &str {
    key.strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .or_else(|| {
            key.strip_prefix('\'')
                .and_then(|inner| inner.strip_suffix('\''))
        })
        .unwrap_or(key)
}

/// The first byte from `at` that is not a blank or a line break.
fn skip_blank(bytes: &[u8], mut at: usize) -> usize {
    while bytes
        .get(at)
        .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
    {
        at += 1;
    }
    at
}

/// The end of the value (or, with `key`, of the key) that starts at `at`.
fn value_end(bytes: &[u8], at: usize, key: bool) -> Option<usize> {
    match bytes.get(at)? {
        b'"' | b'\'' => string_end(bytes, at),
        b'{' | b'[' if !key => {
            let mut depth = 0_usize;
            let mut index = at;
            while let Some(&byte) = bytes.get(index) {
                match byte {
                    b'"' | b'\'' => {
                        index = string_end(bytes, index)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(index + 1);
                        }
                    }
                    _ => {}
                }
                index += 1;
            }
            None
        }
        _ => {
            let mut index = at;
            while bytes.get(index).is_some_and(|byte| {
                !matches!(byte, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
                    && !(key && *byte == b'=')
            }) {
                index += 1;
            }
            Some(index)
        }
    }
}

/// The end of the string that starts at `at`: basic or literal, on one line or several.
fn string_end(bytes: &[u8], at: usize) -> Option<usize> {
    let quote = *bytes.get(at)?;
    let triple = bytes.get(at..at + 3) == Some(&[quote; 3]);
    let mut index = if triple { at + 3 } else { at + 1 };
    while let Some(&byte) = bytes.get(index) {
        if byte == b'\\' && quote == b'"' {
            index += 2;
            continue;
        }
        if byte == quote {
            if !triple {
                return Some(index + 1);
            }
            if bytes.get(index..index + 3) == Some(&[quote; 3]) {
                // Up to two more quotes may end the content of a string of three.
                let mut end = index + 3;
                while bytes.get(end) == Some(&quote) && end < index + 5 {
                    end += 1;
                }
                return Some(end);
            }
        }
        index += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use t3dd_reflect::Reflected;

    use super::*;

    /// A point of a path.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.point")]
    struct Point {
        x: f32,
    }

    /// Points, and one optional.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.points")]
    struct Points {
        all: Vec<Point>,
        maybe: Option<Point>,
    }

    fn spliced(value: &str, desc: &'static TypeDesc, steps: &[u32]) -> Option<String> {
        let mut out = String::new();
        splice_unknown(value, desc, steps.iter().copied(), "extra", "1", &mut out).then_some(out)
    }

    #[test]
    fn an_unknown_field_goes_into_the_table_its_path_names() {
        let desc = Points::TYPE_DESC;
        let list = "[\n  { x = 1.0 },\n  { x = \"]\" },\n]";
        let field = |name: &str| desc.fields.iter().find(|field| field.name == name);
        let all = field("all").map(FieldDesc::type_desc);
        let maybe = field("maybe").map(FieldDesc::type_desc);
        assert_eq!(
            all.and_then(|all| spliced(list, all, &[1])).as_deref(),
            Some("[\n  { x = 1.0 },\n  { x = \"]\", extra = 1 },\n]")
        );
        assert_eq!(
            maybe.and_then(|maybe| spliced("{}", maybe, &[])).as_deref(),
            Some("{ extra = 1 }"),
            "an optional value takes no step"
        );
        assert_eq!(
            all.and_then(|all| spliced(list, all, &[2])),
            None,
            "no third item"
        );
        assert_eq!(
            all.and_then(|all| spliced("1.0", all, &[0])),
            None,
            "not a list"
        );
    }
}
