//! What the document copies of a syntax tree besides the plain copies of `format::syntax`: a
//! table whose value is replaced, whether an object says more than its plain keys, the shape of
//! a value from its text.

use crate::format::syntax::copy::{copy_comment, copy_comments, copy_entry, copy_entry_comments};
use crate::format::syntax::scalars::{starts_as_date, starts_as_time};
use crate::format::syntax::tree::Table;
use crate::format::syntax::value::NONE;
use crate::format::syntax::{ObjectNode, SourceTree, ValueShape};

/// What `copy_table_replacing` writes in place of a value.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Replacement<'a> {
    /// A canonical text, of its shape.
    Value(&'a str, ValueShape),
    /// A text, written quoted.
    Text(&'a str),
}

/// Copies `table` of `from`, its entries and its comments, to the current section of `to`,
/// but the value of its entry `key`, written as `value` says instead.
pub(crate) fn copy_table_replacing(
    from: &SourceTree,
    table: &Table,
    (key, value): (&str, Replacement<'_>),
    to: &mut SourceTree,
) {
    to.begin_table(table.kind(), from.name(table), table.version());
    let leading = copy_comments(from, table.leading, to);
    let trailing = copy_comment(from, table.trailing, to);
    if let Some(last) = to.tables.last_mut() {
        last.leading = leading;
        last.trailing = trailing;
    }
    for entry in from.entries(table) {
        if from.key(entry) == key {
            match value {
                Replacement::Value(value, shape) => to.push_entry(key, value, shape),
                Replacement::Text(text) => to.push_text(key, text),
            }
            copy_entry_comments(from, entry, to);
        } else {
            copy_entry(from, entry, to);
        }
    }
}

/// Whether the object `object` of `tree` has anything but the keys `plain`, uncommented: a
/// key of another name, a comment, a table besides its keys.
pub(crate) fn says_more(tree: &SourceTree, object: &ObjectNode, plain: &[&str]) -> bool {
    let tables = tree.tables(object);
    let Some(keys) = tables.first() else {
        return false;
    };
    if tables.len() > 1 || has_comments(keys.leading, keys.trailing) {
        return true;
    }
    tree.entries(keys).iter().any(|entry| {
        has_comments(entry.leading, entry.trailing) || !plain.contains(&tree.key(entry))
    })
}

fn has_comments(leading: (u32, u32), trailing: u32) -> bool {
    leading.0 != leading.1 || trailing != NONE
}

/// The shape of a value from its canonical text: what an unknown field is written with.
pub(crate) fn shape_of(text: &str) -> ValueShape {
    match text.as_bytes().first() {
        Some(b'"' | b'\'') => ValueShape::Text,
        Some(b'[') => ValueShape::List,
        Some(b'{') => ValueShape::Table,
        Some(b't' | b'f') => ValueShape::Boolean,
        Some(b'i' | b'n') => ValueShape::Float,
        _ if is_date_time(text) => ValueShape::DateTime,
        _ if text.contains(['.', 'e', 'E', 'n', 'i'])
            && !text.starts_with("0x")
            && !text.starts_with("0o")
            && !text.starts_with("0b") =>
        {
            ValueShape::Float
        }
        _ => ValueShape::Integer,
    }
}

/// Whether a text is a TOML date or time: `1979-05-27…` or `07:32…`.
fn is_date_time(text: &str) -> bool {
    starts_as_date(text) || starts_as_time(text)
}
