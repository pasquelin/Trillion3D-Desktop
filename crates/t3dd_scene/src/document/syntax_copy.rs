//! The copy of tables, entries and comments from one syntax tree to another: what the
//! document keeps of an object by syntax (its keys with their comments, its overrides, tracks
//! and metadata), and what it writes back.

use t3dd_base::StableId;

use crate::format::syntax::scalars::starts_as_time;
use crate::format::syntax::tree::{Entry, Span32, Table};
use crate::format::syntax::value::{NONE, to_u32};
use crate::format::syntax::{ObjectNode, SourceTree, TableKind, ValueShape};

/// Copies the comments `range` of `from` to `to`; their range there.
pub(crate) fn copy_comments(
    from: &SourceTree,
    range: (u32, u32),
    to: &mut SourceTree,
) -> (u32, u32) {
    let first = to_u32(to.comments.len());
    for comment in from.comment_range(range) {
        to.store_comment(comment);
    }
    (first, to_u32(to.comments.len()))
}

/// Copies the comment `index` of `from` to `to`; its index there.
pub(crate) fn copy_comment(from: &SourceTree, index: u32, to: &mut SourceTree) -> u32 {
    from.comment(index)
        .map_or(NONE, |comment| to.store_comment(comment))
}

/// Gives the last entry of `to` the comments `entry` has in `from`.
pub(crate) fn copy_entry_comments(from: &SourceTree, entry: &Entry, to: &mut SourceTree) {
    let leading = copy_comments(from, entry.leading, to);
    let trailing = copy_comment(from, entry.trailing, to);
    if let Some(last) = to.entries.last_mut() {
        last.leading = leading;
        last.trailing = trailing;
    }
}

/// Copies `entry` of `from`, with its comments, to the last table of `to`.
pub(crate) fn copy_entry(from: &SourceTree, entry: &Entry, to: &mut SourceTree) {
    let key = to.store(from.key(entry));
    let value = to.store(from.value(entry));
    let decoded = match from.text(entry) {
        Some(text) => to.decoded_of(value, text),
        None => Span32::EMPTY,
    };
    to.push_stored(key, value, decoded, entry.shape());
    copy_entry_comments(from, entry, to);
}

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

/// Copies `table` of `from`, its entries and its comments, to the current section of `to`.
pub(crate) fn copy_table(from: &SourceTree, table: &Table, to: &mut SourceTree) {
    copy_table_but(from, table, None, to);
}

/// `copy_table`, its entry of key `skip` left out when given.
pub(crate) fn copy_table_but(
    from: &SourceTree,
    table: &Table,
    skip: Option<&str>,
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
        if skip != Some(from.key(entry)) {
            copy_entry(from, entry, to);
        }
    }
}

/// Gives the keys table of the object being built in `to` the comments of the keys table
/// `keys` of `from`, and its `id` entry those of the entry `id` there.
pub(crate) fn copy_object_comments(from: &SourceTree, keys: &Table, to: &mut SourceTree) {
    // The keys table of the object being built: its first table.
    let Some(first) = to
        .open_object
        .and_then(|open| to.objects.get(open as usize))
        .map(|object| object.tables.0)
    else {
        return;
    };
    let leading = copy_comments(from, keys.leading, to);
    let trailing = copy_comment(from, keys.trailing, to);
    if let Some(table) = to.tables.get_mut(first as usize) {
        table.leading = leading;
        table.trailing = trailing;
    }
    if let Some(id) = from.entry(keys, "id").copied() {
        let leading = copy_comments(from, id.leading, to);
        let trailing = copy_comment(from, id.trailing, to);
        if let Some(at) = to.tables.get(first as usize).map(|table| table.entries.0)
            && let Some(entry) = to.entries.get_mut(at as usize)
        {
            entry.leading = leading;
            entry.trailing = trailing;
        }
    }
}

/// Copies the object `object` of `from` into `to`, under the identity `id`: its keys but
/// those of `skip`, their comments, its other tables. Its index in `to`.
pub(crate) fn copy_object(
    from: &SourceTree,
    object: &ObjectNode,
    id: StableId,
    skip: &[&str],
    to: &mut SourceTree,
) -> u32 {
    let at = to_u32(to.objects.len());
    to.begin_object(id);
    let tables = from.tables(object);
    if let Some(keys) = tables.first()
        && keys.kind() == TableKind::ObjectKeys
    {
        copy_object_comments(from, keys, to);
        for entry in from.entries(keys) {
            let key = from.key(entry);
            if key != "id" && !skip.contains(&key) {
                copy_entry(from, entry, to);
            }
        }
    }
    if let Some(document) = object.instance_of() {
        to.set_instance(document, from.instance_path(object));
    }
    for table in tables.iter().skip(1) {
        copy_table(from, table, to);
    }
    to.end_object();
    at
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
    matches!(text.as_bytes(), [y0, y1, y2, y3, b'-', ..]
        if [y0, y1, y2, y3].iter().all(|digit| digit.is_ascii_digit()))
        || starts_as_time(text)
}
