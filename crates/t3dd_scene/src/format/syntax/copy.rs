//! The copy of tables, entries and comments from one syntax tree to another, and the comparison
//! of what two trees write: what the document keeps of an object by syntax, and what a merge
//! takes of each side.

use t3dd_base::StableId;

use crate::format::syntax::tree::{Entry, ObjectNode, SourceTree, Span32, Table, TableKind};
use crate::format::syntax::value::{NONE, to_u32};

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
    copy_value(from, entry, to);
    copy_entry_comments(from, entry, to);
}

/// Copies the key and the value of `entry` of `from` to the last table of `to`, without comments.
pub(crate) fn copy_value(from: &SourceTree, entry: &Entry, to: &mut SourceTree) {
    let key = to.store(from.key(entry));
    let value = to.store(from.value(entry));
    let decoded = match from.text(entry) {
        Some(text) => to.decoded_of(value, text),
        None => Span32::EMPTY,
    };
    to.push_stored(key, value, decoded, entry.shape());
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

/// Whether the tables `ours` of `a` and `theirs` of `b` write the same: kind, name, version,
/// entries and comments, in order.
pub(crate) fn same_tables(
    a: &SourceTree,
    ours: &[Table],
    b: &SourceTree,
    theirs: &[Table],
) -> bool {
    ours.len() == theirs.len()
        && ours
            .iter()
            .zip(theirs)
            .all(|(ours, theirs)| same_table(a, ours, b, theirs))
}

/// Whether `ours` of `a` and `theirs` of `b` write the same.
pub(crate) fn same_table(a: &SourceTree, ours: &Table, b: &SourceTree, theirs: &Table) -> bool {
    same_values(a, ours, b, theirs)
        && same_comments(a, comments_of(ours), b, comments_of(theirs))
        && a.entries(ours)
            .iter()
            .zip(b.entries(theirs))
            .all(|(ours, theirs)| same_comments(a, entry_comments(ours), b, entry_comments(theirs)))
}

/// Whether `ours` of `a` and `theirs` of `b` write the same, their comments aside: kind, name,
/// version and entries, in order.
pub(crate) fn same_values(a: &SourceTree, ours: &Table, b: &SourceTree, theirs: &Table) -> bool {
    let (our_entries, their_entries) = (a.entries(ours), b.entries(theirs));
    ours.kind() == theirs.kind()
        && ours.version() == theirs.version()
        && a.name(ours) == b.name(theirs)
        && our_entries.len() == their_entries.len()
        && our_entries.iter().zip(their_entries).all(|(ours, theirs)| {
            a.key(ours) == b.key(theirs)
                && a.value(ours) == b.value(theirs)
                && ours.shape() == theirs.shape()
        })
}

/// The comments of an element: those on the lines before it, and the one that ends its line.
pub(crate) type ElementComments = ((u32, u32), u32);

/// The comments of `table` itself, those of its entries aside.
pub(crate) fn comments_of(table: &Table) -> ElementComments {
    (table.leading, table.trailing)
}

/// The comments of `entry`.
pub(crate) fn entry_comments(entry: &Entry) -> ElementComments {
    (entry.leading, entry.trailing)
}

/// Whether the comments `ours` of `a` and `theirs` of `b` are the same.
pub(crate) fn same_comments(
    a: &SourceTree,
    ours: ElementComments,
    b: &SourceTree,
    theirs: ElementComments,
) -> bool {
    a.comment_range(ours.0).eq(b.comment_range(theirs.0))
        && a.comment(ours.1) == b.comment(theirs.1)
}
