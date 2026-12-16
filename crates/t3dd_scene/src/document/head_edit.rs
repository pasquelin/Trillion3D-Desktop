//! The header of a document, written by an edit (docs/design/scene.md §3.9, §3.10, §9; scene
//! amendment 29 point 26): its inclusions (`[[include]]`), the values of its scene settings
//! (`[settings.values]`), the identity of the document, and the header of another document
//! taken whole. A writing builds the header again from the one before, every table it does
//! not touch copied with its comments, and the header of before goes, whole, into a
//! `HeadReplaced` its caller keeps, given back by `Document::restore_head`. The header is a
//! few tables: taking it whole costs no more than the change, and gives the same bytes back.

use t3dd_base::StableId;

use crate::compose::keys::includes;
use crate::document::error::DocumentError;
use crate::document::store::{Document, DocumentKey, id_text};
use crate::document::syntax_copy::{
    Replacement, copy_comment, copy_comments, copy_entry, copy_table, copy_table_replacing,
    shape_of,
};
use crate::format::syntax::value::{NONE, to_u32};
use crate::format::syntax::{SourceTree, Table, TableKind};

/// The key of the document an `[[include]]` names, and the hint of its path.
const INCLUDE_DOCUMENT: &str = "document";
const INCLUDE_PATH: &str = "path";
/// The table of the direct values of the scene settings (`[settings.values]`).
const SETTING_VALUES: &str = "values";
/// The key of the header that names the document.
const DOCUMENT_ID: &str = "id";

/// The header of a document as it was before a writing, whole: given back by
/// `Document::restore_head`. The step of an undo owns it.
#[derive(Debug, Default)]
pub struct HeadReplaced {
    tree: SourceTree,
}

impl HeadReplaced {
    /// The bytes it holds beyond its own size (what an undo step keeping it counts against the
    /// bounds of the history).
    pub fn bytes(&self) -> usize {
        tree_bytes(&self.tree)
    }
}

/// The bytes the buffers of `tree` hold, at their capacity.
pub(crate) fn tree_bytes(tree: &SourceTree) -> usize {
    tree.text.capacity()
        + held(&tree.entries)
        + held(&tree.comments)
        + held(&tree.tables)
        + held(&tree.objects)
        + tree.index.capacity() * (size_of::<StableId>() + size_of::<u32>())
}

/// The bytes of the buffer of `items`, at its capacity.
fn held<T>(items: &Vec<T>) -> usize {
    items.capacity() * size_of::<T>()
}

impl Document {
    /// Includes the document `document`, its file last at `hint`, when `present`, after the
    /// inclusions there are; otherwise takes its inclusion away. `false`, nothing changed, when
    /// it already is so. The header of before goes into `replaced`.
    pub fn set_include(
        &mut self,
        document: DocumentKey,
        hint: Option<&str>,
        present: bool,
        replaced: &mut HeadReplaced,
    ) -> Result<bool, DocumentError> {
        let included = includes(&self.head).any(|(key, _)| key == document);
        if included == present {
            return Ok(false);
        }
        self.rewrite_head(
            replaced,
            &mut |from, table, to| {
                let named = table.kind() == TableKind::Include
                    && from
                        .entry(table, INCLUDE_DOCUMENT)
                        .and_then(|entry| from.text(entry))
                        .and_then(|text| StableId::parse(text).ok())
                        == Some(document.0);
                if !named {
                    copy_table(from, table, to);
                }
            },
            &mut |to| {
                if present {
                    to.begin_table(TableKind::Include, "", 0);
                    let mut text = [0_u8; t3dd_base::STABLE_ID_TEXT_BYTES];
                    to.push_text(INCLUDE_DOCUMENT, id_text(document.0, &mut text));
                    if let Some(hint) = hint {
                        to.push_text(INCLUDE_PATH, hint);
                    }
                }
            },
        );
        Ok(true)
    }

    /// The value of the scene setting `name` the header writes (`[settings.values]`), in
    /// canonical text.
    pub fn scene_setting(&self, name: &str) -> Option<&str> {
        let head = &self.head;
        head.head_tables()
            .iter()
            .filter(|table| is_setting_values(head, table))
            .find_map(|table| head.entry(table, name))
            .map(|entry| head.slice(entry.value))
    }

    /// Gives the scene setting `name` the value `value`, canonical TOML, in place of the one it
    /// had (its comments kept), or after the others; `None` takes it away, and the table with
    /// it when nothing else is left there. `false`, nothing changed, when it already is so.
    /// The header of before goes into `replaced`.
    pub fn set_scene_setting(
        &mut self,
        name: &str,
        value: Option<&str>,
        replaced: &mut HeadReplaced,
    ) -> Result<bool, DocumentError> {
        if self.scene_setting(name) == value {
            return Ok(false);
        }
        let has_values = self
            .head
            .head_tables()
            .iter()
            .any(|table| is_setting_values(&self.head, table));
        self.rewrite_head(
            replaced,
            &mut |from, table, to| {
                if !is_setting_values(from, table) {
                    copy_table(from, table, to);
                    return;
                }
                let had = from.entry(table, name).is_some();
                match value {
                    Some(value) if had => {
                        let value = Replacement::Value(value, shape_of(value));
                        copy_table_replacing(from, table, (name, value), to);
                    }
                    Some(value) => {
                        copy_table(from, table, to);
                        to.push_entry(name, value, shape_of(value));
                    }
                    None => copy_table_without(from, table, name, to),
                }
            },
            &mut |to| {
                if let (false, Some(value)) = (has_values, value) {
                    to.begin_table(TableKind::Settings, SETTING_VALUES, 0);
                    to.push_entry(name, value, shape_of(value));
                }
            },
        );
        Ok(true)
    }

    /// Names the document `document`: the key `id` of its header. The header of before goes
    /// into `replaced`.
    pub(crate) fn set_document_id(&mut self, document: DocumentKey, replaced: &mut HeadReplaced) {
        let mut text = [0_u8; t3dd_base::STABLE_ID_TEXT_BYTES];
        let text = id_text(document.0, &mut text);
        self.rewrite_head(
            replaced,
            &mut |from, table, to| {
                if table.kind() == TableKind::Head {
                    copy_table_replacing(from, table, (DOCUMENT_ID, Replacement::Text(text)), to);
                } else {
                    copy_table(from, table, to);
                }
            },
            &mut |_| {},
        );
    }

    /// Gives the document the header `from` holds; the header it had goes into `previous`.
    pub fn restore_head(&mut self, from: &HeadReplaced, previous: &mut HeadReplaced) {
        self.head_from(&from.tree, previous);
    }

    /// Gives the document the header of `file`, whole; the header it had goes into `previous`.
    pub fn take_head_of(&mut self, file: &Document, previous: &mut HeadReplaced) {
        self.head_from(&file.head, previous);
    }

    /// Whether the header of `file` writes the same as this one: its keys, its tables, their
    /// comments, the schema, the tables after the objects and the comments that end the file.
    pub(crate) fn same_head(&self, file: &Document) -> bool {
        let (ours, theirs) = (&self.head, &file.head);
        ours.schema() == theirs.schema()
            && ours.format() == theirs.format()
            && same_tables(ours, ours.head_tables(), theirs, theirs.head_tables())
            && same_tables(ours, ours.trailer_tables(), theirs, theirs.trailer_tables())
            && ours.tail_comments().eq(theirs.tail_comments())
    }

    /// Makes the header a copy of `tree`; the header of before goes into `previous`.
    fn head_from(&mut self, tree: &SourceTree, previous: &mut HeadReplaced) {
        previous.tree.clear();
        core::mem::swap(&mut self.head, &mut previous.tree);
        copy_head(
            tree,
            &mut self.head,
            &mut |from, table, to| copy_table(from, table, to),
            &mut |_| {},
        );
    }

    /// Builds the header again from the one it had, which goes into `replaced`: each of its
    /// tables through `each`, then what `add` adds, in canonical order.
    fn rewrite_head(
        &mut self,
        replaced: &mut HeadReplaced,
        each: &mut dyn FnMut(&SourceTree, &Table, &mut SourceTree),
        add: &mut dyn FnMut(&mut SourceTree),
    ) {
        replaced.tree.clear();
        core::mem::swap(&mut self.head, &mut replaced.tree);
        copy_head(&replaced.tree, &mut self.head, each, add);
    }
}

/// Copies the header of `from` into `to`, emptied first: its schema, its format and the
/// remarks of its reading, each table of its header through `each`, then what `add` adds,
/// in canonical order; the tables after the objects and the comments that end the file.
fn copy_head(
    from: &SourceTree,
    to: &mut SourceTree,
    each: &mut dyn FnMut(&SourceTree, &Table, &mut SourceTree),
    add: &mut dyn FnMut(&mut SourceTree),
) {
    to.clear();
    to.set_schema(from.schema());
    if let Some(format) = from.format() {
        to.set_format(format);
    }
    to.remarks.clone_from(&from.remarks);
    for table in from.head_tables() {
        each(from, table, to);
    }
    add(to);
    to.end_head();
    to.begin_trailer();
    for table in from.trailer_tables() {
        copy_table(from, table, to);
    }
    let first = to_u32(to.comments.len());
    for comment in from.tail_comments() {
        to.store_comment(comment);
    }
    to.tail = (first, to_u32(to.comments.len()));
}

/// Whether `table` of `tree` is `[settings.values]`.
fn is_setting_values(tree: &SourceTree, table: &Table) -> bool {
    table.kind() == TableKind::Settings && tree.name(table) == SETTING_VALUES
}

/// Copies `table` of `from` into `to` but its entry `key`; nothing when that entry was all
/// it held, without a comment.
fn copy_table_without(from: &SourceTree, table: &Table, key: &str, to: &mut SourceTree) {
    let others = from
        .entries(table)
        .iter()
        .any(|entry| from.key(entry) != key);
    let commented = table.leading.0 != table.leading.1 || table.trailing != NONE;
    if !others && !commented {
        return;
    }
    to.begin_table(table.kind(), from.name(table), table.version());
    let leading = copy_comments(from, table.leading, to);
    let trailing = copy_comment(from, table.trailing, to);
    if let Some(last) = to.tables.last_mut() {
        last.leading = leading;
        last.trailing = trailing;
    }
    for entry in from.entries(table) {
        if from.key(entry) != key {
            copy_entry(from, entry, to);
        }
    }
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
fn same_table(a: &SourceTree, ours: &Table, b: &SourceTree, theirs: &Table) -> bool {
    let (our_entries, their_entries) = (a.entries(ours), b.entries(theirs));
    ours.kind() == theirs.kind()
        && ours.version() == theirs.version()
        && a.name(ours) == b.name(theirs)
        && a.comment_range(ours.leading)
            .eq(b.comment_range(theirs.leading))
        && comment_at(a, ours.trailing) == comment_at(b, theirs.trailing)
        && our_entries.len() == their_entries.len()
        && our_entries.iter().zip(their_entries).all(|(ours, theirs)| {
            a.key(ours) == b.key(theirs)
                && a.slice(ours.value) == b.slice(theirs.value)
                && ours.shape() == theirs.shape()
                && a.comment_range(ours.leading)
                    .eq(b.comment_range(theirs.leading))
                && comment_at(a, ours.trailing) == comment_at(b, theirs.trailing)
        })
}

/// The comment of rank `at` of `tree`, when there is one.
fn comment_at(tree: &SourceTree, at: u32) -> Option<&str> {
    tree.comments.get(at as usize).map(|&span| tree.slice(span))
}
