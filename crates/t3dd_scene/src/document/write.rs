//! The writing of a document (docs/design/scene.md §3.4, §3.6): its syntax tree built from the
//! records — the header as read, each object with its keys, its components through the walk
//! of the reflection, its unknown fields after its known ones, its comments in their place,
//! its kept blocks byte for byte, its keys and tables held by syntax — then written by the
//! canonical writer. A document opened and written without a change gives the bytes it was
//! read from, when they were canonical.

use t3dd_base::{STABLE_ID_TEXT_BYTES, StableId};

use t3dd_reflect::TypeDesc;

use crate::document::read::RECORD_KEYS;
use crate::document::splice::splice_unknown;
use crate::document::store::{
    CommentEntry, Document, KeptEntry, NONE, ObjectRecord, UnknownEntry, flag, slot_of,
};
use crate::document::syntax_copy::{
    copy_entry, copy_entry_comments, copy_object_comments, copy_table, shape_of,
};
use crate::format::syntax::tree::Table;
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{SourceTree, TableKind, TreeWriter};
use crate::format::{ComponentWriter, SceneError, WriteReport};

/// What a writing of a document reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DocumentWritten {
    /// What the writing of the values reports (the NaN written `nan`).
    pub values: WriteReport,
    /// The unknown fields inside a value (not at the top of their block), which the text of
    /// the value cannot take back: kept in the document, not written.
    pub unknown_not_written: u32,
}

/// The writer of documents: its buffers kept from one writing to the next.
#[derive(Default)]
pub struct DocumentWriter {
    components: ComponentWriter,
    text: TreeWriter,
    tree: SourceTree,
    /// The component and kept tables of the object being written, being ordered.
    run: Vec<(Table, u32)>,
    /// A value with an unknown field put back into it.
    spliced: String,
}

impl DocumentWriter {
    /// A writer with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes `document` in canonical text into `out`.
    pub fn write_text(
        &mut self,
        document: &Document,
        out: &mut String,
    ) -> Result<DocumentWritten, SceneError> {
        let mut tree = core::mem::take(&mut self.tree);
        let written = self.write_tree(document, &mut tree);
        if written.is_ok() {
            self.text.write(&tree, out);
        }
        self.tree = tree;
        written
    }

    /// Builds the syntax tree of `document` into `out`, emptied first.
    pub fn write_tree(
        &mut self,
        document: &Document,
        out: &mut SourceTree,
    ) -> Result<DocumentWritten, SceneError> {
        out.clear();
        let head = &document.head;
        out.set_schema(head.schema());
        if let Some(format) = head.format() {
            out.set_format(format);
        }
        for table in head.head_tables() {
            copy_table(head, table, out);
        }
        let mut written = DocumentWritten::default();
        for (at, record) in document.records.iter().enumerate() {
            if record.has(flag::LIVE) {
                self.object(document, at, record, out, &mut written)?;
            }
        }
        out.begin_trailer();
        for loose in &document.loose {
            out.begin_table(TableKind::Kept, document.text(loose.text), 0);
        }
        for table in head.trailer_tables() {
            copy_table(head, table, out);
        }
        let first = to_u32(out.comments.len());
        for comment in head.tail_comments() {
            out.store_comment(comment);
        }
        for &comment in &document.tail {
            out.store_comment(document.text(comment));
        }
        out.tail = (first, to_u32(out.comments.len()));
        Ok(written)
    }

    /// Writes one object.
    fn object(
        &mut self,
        document: &Document,
        at: usize,
        record: &ObjectRecord,
        out: &mut SourceTree,
        written: &mut DocumentWritten,
    ) -> Result<(), SceneError> {
        let syntax = &document.syntax;
        let aux = document.aux_of(record);
        let held = aux
            .filter(|aux| aux.syntax != NONE)
            .and_then(|aux| syntax.objects().get(aux.syntax as usize));
        let keys = held.and_then(|object| syntax.tables(object).first());
        out.begin_object(record.id);
        if let Some(keys) = keys {
            copy_object_comments(syntax, keys, out);
        }
        let comments_of = |out: &mut SourceTree, key: &str| {
            if let Some(entry) = keys.and_then(|keys| syntax.entry(keys, key)) {
                copy_entry_comments(syntax, entry, out);
            }
        };
        if record.has(flag::NAMED) {
            out.push_text("name", document.text(record.name));
            comments_of(out, "name");
        }
        if let Some(parent) = document.written_parent(slot_of(at, record)) {
            let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
            out.push_text("parent", id_text(parent, &mut text));
            comments_of(out, "parent");
        }
        let order = document.text(record.order);
        if !order.is_empty() {
            out.push_text("order", order);
            comments_of(out, "order");
        }
        if let (Some(object), Some(keys)) = (held, keys) {
            for entry in syntax.entries(keys) {
                let key = syntax.key(entry);
                if key != "id" && !RECORD_KEYS.contains(&key) {
                    copy_entry(syntax, entry, out);
                }
            }
            if let Some(source) = object.instance_of() {
                out.set_instance(source, syntax.instance_path(object));
            }
        }
        let unknown = aux.map_or((0, 0), |aux| aux.unknown);
        let comments = aux.map_or((0, 0), |aux| aux.comments);
        for link in document.links_of(record) {
            let Some(value) = document
                .column(link.key)
                .and_then(|column| column.values.row(link.row))
            else {
                continue;
            };
            let report = self
                .components
                .write_component(value, &document.references, out)?;
            written.values.nan_written += report.nan_written;
            let desc = value.type_desc();
            for field in slice(&document.unknown, unknown)
                .iter()
                .filter(|field| field.key == link.key)
            {
                if field.path.is_empty() {
                    let text = document.text(field.text);
                    out.push_entry(document.text(field.name), text, shape_of(text));
                } else if !self.splice(document, field, desc, out) {
                    written.unknown_not_written += 1;
                }
            }
            let mine = slice(&document.comments, comments);
            place_comments(document, mine, link.key, out);
        }
        let kept = slice(&document.kept, aux.map_or((0, 0), |aux| aux.kept));
        for block in kept {
            out.begin_table(TableKind::Kept, document.text(block.text), block.version);
        }
        if let Some(object) = held {
            for table in syntax.tables(object).iter().skip(1) {
                copy_table(syntax, table, out);
            }
        }
        out.end_object();
        self.order_kept(document, kept, out);
        Ok(())
    }

    /// Puts the unknown field `field`, found inside a value, back into the text of that value
    /// in the component block just written; whether its place was found.
    fn splice(
        &mut self,
        document: &Document,
        field: &UnknownEntry,
        desc: &'static TypeDesc,
        out: &mut SourceTree,
    ) -> bool {
        let mut steps = field.path.steps();
        let Some(root) = steps
            .next()
            .and_then(|first| desc.fields.get(first as usize))
        else {
            return false;
        };
        let Some(table) = out.tables.last().copied() else {
            return false;
        };
        let Some(at) = (table.entries.0..table.entries.1).find(|&at| {
            out.entries
                .get(at as usize)
                .is_some_and(|entry| out.key(entry) == root.name)
        }) else {
            return false;
        };
        let Some(entry) = out.entries.get(at as usize).copied() else {
            return false;
        };
        self.spliced.clear();
        let name = document.text(field.name);
        let text = document.text(field.text);
        if !splice_unknown(
            out.value(&entry),
            root.type_desc(),
            steps,
            name,
            text,
            &mut self.spliced,
        ) {
            return false;
        }
        let value = out.store(&self.spliced);
        if let Some(entry) = out.entries.get_mut(at as usize) {
            entry.value = value;
        }
        true
    }

    /// Puts the kept blocks of the object just written among its component blocks, by
    /// stable type name then version, as the order of a file read by syntax has them: the
    /// tree sorts them before the others, knowing only their text.
    fn order_kept(&mut self, document: &Document, kept: &[KeptEntry], out: &mut SourceTree) {
        if kept.is_empty() {
            return;
        }
        let Some((first, end)) = out.objects.last().map(|object| object.tables) else {
            return;
        };
        let is_block =
            |table: &Table| matches!(table.kind(), TableKind::Component | TableKind::Kept);
        let start = first + 1;
        let mut stop = start;
        while stop < end && out.tables.get(stop as usize).is_some_and(is_block) {
            stop += 1;
        }
        self.run.clear();
        let mut next_kept = 0_u32;
        for table in out
            .tables
            .get(start as usize..stop as usize)
            .unwrap_or_default()
        {
            if table.kind() == TableKind::Kept {
                self.run.push((*table, next_kept));
                next_kept += 1;
            } else {
                self.run.push((*table, NONE));
            }
        }
        let name = |(table, rank): &(Table, u32)| -> &str {
            match kept.get(*rank as usize) {
                Some(block) if *rank != NONE => document.text(block.type_name),
                _ => out.name(table),
            }
        };
        self.run.sort_by(|a, b| {
            name(a)
                .cmp(name(b))
                .then(a.0.version().cmp(&b.0.version()))
                .then((a.1 != NONE).cmp(&(b.1 != NONE)))
        });
        for (slot, (table, _)) in out
            .tables
            .get_mut(start as usize..stop as usize)
            .unwrap_or_default()
            .iter_mut()
            .zip(&self.run)
        {
            *slot = *table;
        }
    }
}

/// The entries of `range` of `list`.
fn slice<T>(list: &[T], (start, end): (u32, u32)) -> &[T] {
    list.get(start as usize..end as usize).unwrap_or_default()
}

/// Writes the text of `id` into a buffer.
fn id_text(id: StableId, out: &mut [u8; STABLE_ID_TEXT_BYTES]) -> &str {
    id.write_text(out);
    core::str::from_utf8(out).unwrap_or_default()
}

/// Gives the component block just written the comments of its type: those of its header,
/// those of each field (a comment whose field is not there goes before the block, never
/// lost).
fn place_comments(
    document: &Document,
    comments: &[CommentEntry],
    key: t3dd_ecs::ComponentKey,
    out: &mut SourceTree,
) {
    let Some(table) = out.tables.last().copied() else {
        return;
    };
    let mine = || comments.iter().filter(move |comment| comment.key == key);
    if mine().next().is_none() {
        return;
    }
    let field_of = |out: &SourceTree, comment: &CommentEntry| -> Option<u32> {
        let field = document.text(comment.field?);
        (table.entries.0..table.entries.1).find(|&at| {
            out.entries
                .get(at as usize)
                .is_some_and(|entry| out.key(entry) == field)
        })
    };
    // The header: its own comments, and those whose field is not there.
    let first = to_u32(out.comments.len());
    let mut header_trailing = None;
    for comment in mine() {
        let header = comment.field.is_none() || field_of(out, comment).is_none();
        if !header {
            continue;
        }
        if comment.trailing && comment.field.is_none() && header_trailing.is_none() {
            header_trailing = Some(comment.text);
            continue;
        }
        out.store_comment(document.text(comment.text));
    }
    let leading = (first, to_u32(out.comments.len()));
    let trailing = header_trailing.map_or(NONE, |text| out.store_comment(document.text(text)));
    if let Some(last) = out.tables.last_mut() {
        last.leading = leading;
        last.trailing = trailing;
    }
    for at in table.entries.0..table.entries.1 {
        let first = to_u32(out.comments.len());
        let mut trailing = None;
        for comment in mine() {
            if field_of(out, comment) != Some(at) {
                continue;
            }
            if comment.trailing && trailing.is_none() {
                trailing = Some(comment.text);
            } else {
                out.store_comment(document.text(comment.text));
            }
        }
        let leading = (first, to_u32(out.comments.len()));
        let trailing = trailing.map_or(NONE, |text| out.store_comment(document.text(text)));
        if let Some(entry) = out.entries.get_mut(at as usize) {
            entry.leading = leading;
            entry.trailing = trailing;
        }
    }
}
