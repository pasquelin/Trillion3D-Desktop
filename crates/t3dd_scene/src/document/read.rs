//! The reading of a document (docs/design/scene.md §3.4 to §3.10): the records the reader of
//! the format gives, put in the document — the objects in the table, their values in the
//! columns of their types, what the code does not know kept with its text — then the
//! hierarchy built and what an opening says: identities twice, references to absent objects,
//! a path where the identity of an asset is due, a literal text in a screen.

use t3dd_base::{ErrorCode, FieldPath, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_ecs::{ComponentKey, EcsError, FrozenTypes};
use t3dd_reflect::{FieldDesc, Reflect, ValueKind, is_text_key};

use crate::document::error::codes;
use crate::document::store::{
    CommentEntry, Document, KeptEntry, Link, NONE, ObjectRecord, TextRange, UnknownEntry, flag,
    id_text,
};
use crate::document::syntax_copy::{copy_comments, copy_object, copy_table, says_more};
use crate::document::walk::{each_handle, holds_entities};
use crate::format::codes as format_codes;
use crate::format::syntax::read::is_a_path;
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{DocumentFormat, SourceTree, SyntaxReader, TableKind};
use crate::format::{
    CommentPlace, KeptBlock, KeptReason, ObjectHead, ReadContext, ReadReport, RecordReader,
    RecordSink, Remarks, SceneError, SourceSpot,
};
use crate::migrate::MigrationRegistry;

/// The keys an object record holds whole: an object with these keys only, uncommented, keeps
/// nothing by syntax.
const PLAIN_KEYS: &[&str] = &["id", "name", "parent", "order"];

/// The keys the record holds and the writing takes from it: never copied by syntax.
pub(crate) const RECORD_KEYS: &[&str] = &["name", "parent", "order"];

/// The value of the header key `purpose` of a screen of the interface (§3.22.2).
const UI_SCREEN: &str = "ui_screen";

/// The line that opens the block of an object, after the end of the line before.
const OBJECT_LINE: &str = "\n[[object]]";

/// The line that opens a table that ends a file.
const TRAILER_LINE: &str = "\n[[merge_conflict]]";

/// What a component block kept as it is needs before it to be read alone: an object.
const KEPT_BLOCK_OBJECT: &str = "[[object]]\nid = \"0000000000000000-0000000000000000\"\n\n";

/// The bounds of a reading, from the settings of the scene.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DocumentLimits {
    /// The longest key of source an object holds, in bytes (`scene.source_key.max_bytes`): a
    /// longer one is kept and said.
    pub source_key_max_bytes: u32,
}

/// What a reading of a document needs from its host.
pub struct DocumentRead<'a> {
    /// The component types of the build, frozen.
    pub types: &'a FrozenTypes,
    /// The migration steps of the present modules.
    pub migrations: &'a MigrationRegistry,
    /// The bounds of the reading.
    pub limits: DocumentLimits,
}

impl Document {
    /// Reads `text` into the document, emptied first, with `reader` (its buffers kept from
    /// one reading to the next). A damaged document still opens: each faulty block is kept as
    /// it is and said in `report`; only a format the engine cannot read is refused.
    pub fn read(
        &mut self,
        text: &str,
        context: &DocumentRead<'_>,
        reader: &mut RecordReader,
        report: &mut ReadReport,
    ) -> Result<DocumentFormat, SceneError> {
        self.clear();
        let mut references = core::mem::take(&mut self.references);
        let mut builder = Builder {
            document: self,
            types: context.types,
            limits: context.limits,
            open: NONE,
            parents: Vec::new(),
            spots: Vec::new(),
            started: (0, 0, 0),
            remarks: Remarks::new(),
        };
        let mut read_context = ReadContext {
            types: context.types,
            migrations: context.migrations,
            entities: &mut references,
        };
        let read = reader.read(text, &mut read_context, &mut builder, report);
        let Builder {
            parents,
            spots,
            remarks,
            ..
        } = builder;
        self.references = references;
        let format = read?;
        let mut finish = Finish {
            parents: &parents,
            spots: &spots,
            remarks,
        };
        let mut pieces = PieceReader::default();
        keep_trailer(self, text, format, &mut pieces);
        finish.hierarchy(self);
        finish.dangling_values(self);
        finish.refused_texts(self, context.types, format, &mut pieces);
        for remark in finish.remarks.list() {
            report
                .remarks
                .add(remark.code, remark.spot, finish.remarks.subject(remark));
        }
        Ok(format)
    }
}

/// The sink of the records of one reading.
struct Builder<'d> {
    document: &'d mut Document,
    types: &'d FrozenTypes,
    limits: DocumentLimits,
    /// The record of the object being read; `NONE` between objects.
    open: u32,
    /// The parent each record names in its file.
    parents: Vec<Option<StableId>>,
    /// Where each record starts.
    spots: Vec<SourceSpot>,
    /// The lengths of the kept blocks, unknown fields and comments when the object began.
    started: (u32, u32, u32),
    remarks: Remarks,
}

impl RecordSink for Builder<'_> {
    fn header(&mut self, head: &SourceTree) -> Result<(), SceneError> {
        let to = &mut self.document.head;
        to.clear();
        to.set_schema(head.schema());
        if let Some(format) = head.format() {
            to.set_format(format);
        }
        for table in head.head_tables() {
            copy_table(head, table, to);
        }
        // A file without objects ends its header with the tables that end the file.
        to.begin_trailer();
        for table in head.trailer_tables() {
            copy_table(head, table, to);
        }
        to.tail = copy_comments(head, head.tail, to);
        Ok(())
    }

    fn object(&mut self, head: &ObjectHead<'_>) -> Result<(), SceneError> {
        let document = &mut *self.document;
        let at = to_u32(document.records.len());
        if at == NONE {
            return Err(SceneError::FileTooLarge);
        }
        let mut flags = flag::LIVE;
        match document.index.get(&head.id).copied() {
            Some(first) => {
                flags |= flag::DUPLICATE;
                let first_line = self.spots.get(first as usize).map_or(0, |spot| spot.line);
                if let Some(record) = document.records.get_mut(first as usize) {
                    record.flags |= flag::DUPLICATE;
                }
                let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
                let subject = format!(
                    "{}, first at line {first_line}",
                    id_text(head.id, &mut text)
                );
                self.remarks
                    .add(codes::OBJECT_ID_DUPLICATE, head.spot, &subject);
            }
            None => {
                document.index.insert(head.id, at);
            }
        }
        let name = match head.name {
            Some(name) => {
                flags |= flag::NAMED;
                document.store_text(name)
            }
            None => TextRange::default(),
        };
        let order = document.store_text(head.order);
        let links = to_u32(document.links.len());
        document.records.push(ObjectRecord {
            id: head.id,
            revision: document.revision,
            name,
            order,
            parent: NONE,
            first_child: NONE,
            next_sibling: NONE,
            descendants: 0,
            links: (links, links),
            aux: NONE,
            generation: core::num::NonZeroU32::MIN,
            flags,
        });
        self.parents.push(head.parent);
        self.spots.push(head.spot);
        if let Some(key) = head.source_key {
            let range = document.store_text(key);
            if let Some(aux) = document.aux_mut(at) {
                aux.source_key = Some(range);
            }
            if key.len() > self.limits.source_key_max_bytes as usize {
                self.remarks
                    .add(format_codes::VALUE_INVALID, head.spot, "source_key");
            }
        }
        let tree = head.syntax;
        if let Some(object) = tree.objects().first()
            && says_more(tree, object, PLAIN_KEYS)
        {
            // The keys the record holds stay too: their comments are written with them.
            let kept = copy_object(tree, object, head.id, &mut document.syntax);
            if let Some(aux) = document.aux_mut(at) {
                aux.syntax = kept;
            }
        }
        for comment in tree.tail_comments() {
            let range = document.store_text(comment);
            document.tail.push(range);
        }
        self.open = at;
        self.started = (
            to_u32(document.kept.len()),
            to_u32(document.unknown.len()),
            to_u32(document.comments.len()),
        );
        Ok(())
    }

    fn component(&mut self, key: ComponentKey, value: &dyn Reflect) -> Result<(), SceneError> {
        let open = self.open;
        let pushed = self.document.column_mut(self.types, key).and_then(|column| {
            let row = column.values.push_reflected(value)?;
            column.owners.push(open);
            Ok(row)
        });
        match pushed {
            Ok(row) => {
                let document = &mut *self.document;
                document.links.push(Link { key, row });
                let end = to_u32(document.links.len());
                if let Some(record) = document.records.get_mut(open as usize) {
                    record.links.1 = end;
                }
                Ok(())
            }
            Err(EcsError::Full) => Err(SceneError::FileTooLarge),
            Err(_) => {
                // The reader checked the value as its type does: a refusal of the column is
                // said, the object read without it.
                let spot = self.spots.get(open as usize).copied().unwrap_or_default();
                self.remarks.add(
                    format_codes::VALUE_INVALID,
                    spot,
                    value.type_desc().stable_name,
                );
                Ok(())
            }
        }
    }

    fn kept_block(&mut self, block: &KeptBlock<'_>) {
        let document = &mut *self.document;
        let type_name = document.store_text(block.type_name);
        let text = document.store_text(block.text);
        let entry = KeptEntry {
            reason: block.reason,
            type_name,
            version: block.version,
            text,
            spot: block.spot,
        };
        if self.open == NONE {
            document.loose.push(entry);
        } else {
            document.kept.push(entry);
        }
    }

    fn end_object(&mut self) {
        let document = &mut *self.document;
        let (kept, unknown, comments) = self.started;
        let ends = (
            to_u32(document.kept.len()),
            to_u32(document.unknown.len()),
            to_u32(document.comments.len()),
        );
        if ends != (kept, unknown, comments)
            && let Some(aux) = document.aux_mut(self.open)
        {
            aux.kept = (kept, ends.0);
            aux.unknown = (unknown, ends.1);
            aux.comments = (comments, ends.2);
        }
        self.open = NONE;
    }

    fn unknown_field(&mut self, component: ComponentKey, path: &FieldPath, name: &str, text: &str) {
        let document = &mut *self.document;
        let name = document.store_text(name);
        let text = document.store_text(text);
        document.unknown.push(UnknownEntry {
            key: component,
            path: *path,
            name,
            text,
        });
    }

    fn comment(&mut self, place: CommentPlace<'_>, text: &str) {
        let document = &mut *self.document;
        let field = place.field.map(|field| document.store_text(field));
        let text = document.store_text(text);
        document.comments.push(CommentEntry {
            key: place.component,
            field,
            trailing: place.trailing,
            text,
        });
    }
}

/// What a reading checks once every object is in.
struct Finish<'b> {
    parents: &'b [Option<StableId>],
    spots: &'b [SourceSpot],
    remarks: Remarks,
}

/// Keeps the tables that end the file (`[[merge_conflict]]`) when they lie in its last block,
/// after its last object: the reader of records gives objects only, so that block alone is
/// read again, by syntax. A block that cannot be read is already kept whole.
fn keep_trailer(
    document: &mut Document,
    text: &str,
    format: DocumentFormat,
    pieces: &mut PieceReader,
) {
    let Some(at) = memchr::memmem::rfind(text.as_bytes(), OBJECT_LINE.as_bytes()) else {
        return;
    };
    let block = text.get(at + 1..).unwrap_or_default();
    if memchr::memmem::find(block.as_bytes(), TRAILER_LINE.as_bytes()).is_none() {
        return;
    }
    if let Some(tree) = pieces.read(format, "", block) {
        document.head.begin_trailer();
        for table in tree.trailer_tables() {
            copy_table(tree, table, &mut document.head);
        }
    }
}

/// The reading by syntax, alone, of a piece of a file the reader of records does not give:
/// a rare path, its buffers made at its first piece and kept for the others of the reading.
#[derive(Default)]
struct PieceReader {
    syntax: Option<SyntaxReader>,
    text: String,
    tree: SourceTree,
}

impl PieceReader {
    /// The tree of `piece`, read behind the key `format` of the file and `before`; `None`
    /// when it cannot be read.
    fn read(&mut self, format: DocumentFormat, before: &str, piece: &str) -> Option<&SourceTree> {
        self.text.clear();
        self.text.push_str("format = \"");
        format.write_text(&mut self.text);
        self.text.push_str("\"\n\n");
        self.text.push_str(before);
        self.text.push_str(piece);
        let syntax = self.syntax.get_or_insert_with(SyntaxReader::new);
        syntax.read(&self.text, &mut self.tree).ok()?;
        Some(&self.tree)
    }
}

impl Finish<'_> {
    fn spot(&self, at: u32) -> SourceSpot {
        self.spots.get(at as usize).copied().unwrap_or_default()
    }

    /// Builds the hierarchy: each parent found, the lists of children, the counts of
    /// descendants. A parent absent from the document, or a cycle, leaves the object a root,
    /// its parent kept as written and said.
    fn hierarchy(&mut self, document: &mut Document) {
        let count = to_u32(document.records.len());
        for at in 0..count {
            let Some(written) = self.parents.get(at as usize).copied().flatten() else {
                continue;
            };
            match document.index.get(&written).copied() {
                Some(parent) if parent != at => {
                    if let Some(record) = document.records.get_mut(at as usize) {
                        record.parent = parent;
                    }
                }
                found => {
                    if let Some(aux) = document.aux_mut(at) {
                        aux.written_parent = Some(written);
                    }
                    let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
                    let (code, subject) = match found {
                        None => (codes::REFERENCE_DANGLING, id_text(written, &mut text)),
                        Some(_) => (format_codes::VALUE_INVALID, "parent"),
                    };
                    self.remarks.add(code, self.spot(at), subject);
                }
            }
        }
        // The lists of children, each in the order of the file.
        for at in (0..count).rev() {
            let parent = document.records.get(at as usize).map_or(NONE, |r| r.parent);
            link_child(document, parent, at);
        }
        let mut visited = vec![false; count as usize];
        let mut stack = Vec::new();
        let mut reached = 0_u32;
        let mut root = document.first_root;
        while let Some(record) = document.records.get(root as usize) {
            let next = record.next_sibling;
            count_descendants(document, root, &mut visited, &mut stack);
            reached = reached.saturating_add(
                document
                    .records
                    .get(root as usize)
                    .map_or(0, |r| r.descendants.saturating_add(1)),
            );
            root = next;
        }
        if reached >= count {
            return;
        }
        // What no root reaches lies in a cycle, or under one: the cycle is broken where the
        // walk up from it comes back, that object becomes a root.
        let mut walk = vec![NONE; count as usize];
        for start in 0..count {
            if visited.get(start as usize).copied().unwrap_or(true) {
                continue;
            }
            let mut at = start;
            while walk.get(at as usize).is_some_and(|&mark| mark != start) {
                if let Some(mark) = walk.get_mut(at as usize) {
                    *mark = start;
                }
                at = document.records.get(at as usize).map_or(NONE, |r| r.parent);
            }
            if at == NONE || visited.get(at as usize).copied().unwrap_or(true) {
                continue;
            }
            break_cycle(document, at);
            self.remarks
                .add(format_codes::VALUE_INVALID, self.spot(at), "parent");
            count_descendants(document, at, &mut visited, &mut stack);
        }
    }

    /// Says the references to entities of the values that name an object the document does
    /// not hold: the identity kept, the reference dangling.
    fn dangling_values(&mut self, document: &Document) {
        let any = document
            .references
            .ids
            .iter()
            .any(|id| !document.index.contains_key(id));
        if !any {
            return;
        }
        let mut seen = Vec::new();
        for column in document.columns.iter().flatten() {
            if !holds_entities(column.values.desc(), &mut seen) {
                continue;
            }
            for (row, &owner) in column.owners.iter().enumerate() {
                let Some(value) = column.values.row(u32::try_from(row).unwrap_or(NONE)) else {
                    continue;
                };
                each_handle(value, &mut |handle| {
                    if let Some(id) = document.references.id_of_handle(handle)
                        && !document.index.contains_key(&id)
                    {
                        let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
                        self.remarks.add(
                            codes::REFERENCE_DANGLING,
                            self.spot(owner),
                            id_text(id, &mut text),
                        );
                    }
                });
            }
        }
    }

    /// Says, in the blocks kept for an invalid value, a path where the identity of an asset
    /// is due, and, in a screen, a literal text where a key of text is due: each with the
    /// line of its field.
    fn refused_texts(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        format: DocumentFormat,
        pieces: &mut PieceReader,
    ) {
        let screen = document.head_text("purpose") == Some(UI_SCREEN);
        // What a field refuses in a text: a path where the identity of an asset is due, a
        // literal text in a screen where a key of text is due.
        let refusal = |field: &FieldDesc| -> Option<ErrorCode> {
            let kinds = [field.value_kind, field.item_kind];
            if kinds.contains(&ValueKind::AssetRef) {
                Some(format_codes::ASSET_PATH_REFUSED)
            } else if screen && kinds.contains(&ValueKind::TextKey) {
                Some(codes::LITERAL_TEXT_REFUSED)
            } else {
                None
            }
        };
        for kept in &document.kept {
            if kept.reason != KeptReason::ValueInvalid {
                continue;
            }
            let Ok(desc) = types
                .type_by_name(document.text(kept.type_name))
                .and_then(|key| types.decl(key))
                .map(|decl| decl.desc)
            else {
                continue;
            };
            if !desc.fields.iter().any(|field| refusal(field).is_some()) {
                continue;
            }
            // Read again by syntax: a rare path, for a block already refused.
            let block = document.text(kept.text);
            let Some(tree) = pieces.read(format, KEPT_BLOCK_OBJECT, block) else {
                continue;
            };
            let Some(object) = tree.objects().first() else {
                continue;
            };
            for table in tree.tables(object) {
                if table.kind() != TableKind::Component {
                    continue;
                }
                for entry in tree.entries(table) {
                    let key = tree.key(entry);
                    let Some(code) = desc
                        .field_rank(key)
                        .and_then(|rank| desc.fields.get(rank))
                        .and_then(refusal)
                    else {
                        continue;
                    };
                    let refused = each_text(tree.value(entry), |found| {
                        if code == codes::LITERAL_TEXT_REFUSED {
                            !is_text_key(found)
                        } else {
                            is_a_path(found)
                        }
                    });
                    if refused {
                        let mut spot = kept.spot;
                        spot.line += line_of_key(block, key);
                        self.remarks.add(code, spot, key);
                    }
                }
            }
        }
    }
}

/// Whether `test` holds for one of the texts of a value in canonical text: the value itself
/// when it is a text, the texts of a list.
fn each_text(value: &str, test: impl Fn(&str) -> bool) -> bool {
    let mut rest = value;
    let mut decoded = String::new();
    while let Some(open) = rest.find(['"', '\'']) {
        let quote = rest.as_bytes().get(open).copied().unwrap_or(b'"');
        let inside = rest.get(open + 1..).unwrap_or_default();
        decoded.clear();
        let mut end = None;
        let mut chars = inside.char_indices();
        while let Some((at, character)) = chars.next() {
            if quote == b'"' && character == '\\' {
                if let Some((_, escaped)) = chars.next() {
                    decoded.push(escaped);
                }
            } else if character == char::from(quote) {
                end = Some(at);
                break;
            } else {
                decoded.push(character);
            }
        }
        let Some(end) = end else {
            return false;
        };
        if test(&decoded) {
            return true;
        }
        rest = inside.get(end + 1..).unwrap_or_default();
    }
    false
}

/// The count of lines before the line of `key` in a kept block (whose first line is the
/// spot of the block).
fn line_of_key(block: &str, key: &str) -> u32 {
    block
        .lines()
        .position(|line| {
            line.trim_start()
                .strip_prefix(key)
                .is_some_and(|rest| rest.trim_start().starts_with('='))
        })
        .and_then(|before| u32::try_from(before).ok())
        .unwrap_or(0)
}

/// Puts the record `at` first in the children of `parent` (`NONE`: the roots).
pub(crate) fn link_child(document: &mut Document, parent: u32, at: u32) {
    let first = match document.records.get(parent as usize) {
        Some(record) => record.first_child,
        None => document.first_root,
    };
    if let Some(record) = document.records.get_mut(at as usize) {
        record.next_sibling = first;
    }
    match document.records.get_mut(parent as usize) {
        Some(record) => record.first_child = at,
        None => document.first_root = at,
    }
}

/// Takes the record `at` out of the children of its parent.
pub(crate) fn unlink_child(document: &mut Document, at: u32) {
    let (parent, next) = document
        .records
        .get(at as usize)
        .map_or((NONE, NONE), |record| (record.parent, record.next_sibling));
    let first = match document.records.get(parent as usize) {
        Some(record) => record.first_child,
        None => document.first_root,
    };
    if first == at {
        match document.records.get_mut(parent as usize) {
            Some(record) => record.first_child = next,
            None => document.first_root = next,
        }
        return;
    }
    let mut before = first;
    while let Some(record) = document.records.get(before as usize) {
        if record.next_sibling == at {
            if let Some(record) = document.records.get_mut(before as usize) {
                record.next_sibling = next;
            }
            return;
        }
        before = record.next_sibling;
    }
}

/// Makes the record `at`, in a cycle, a root: its parent kept as written.
fn break_cycle(document: &mut Document, at: u32) {
    unlink_child(document, at);
    let parent = document.records.get(at as usize).map_or(NONE, |r| r.parent);
    let written = document
        .records
        .get(parent as usize)
        .map(|record| record.id);
    if let Some(record) = document.records.get_mut(at as usize) {
        record.parent = NONE;
    }
    if let Some(aux) = document.aux_mut(at) {
        aux.written_parent = written;
    }
    link_child(document, NONE, at);
}

/// Counts the descendants of every object under `top`, `top` included, by a walk in post
/// order; marks them visited.
fn count_descendants(
    document: &mut Document,
    top: u32,
    visited: &mut [bool],
    stack: &mut Vec<(u32, bool)>,
) {
    stack.clear();
    stack.push((top, false));
    while let Some((at, done)) = stack.pop() {
        if done {
            let mut total = 0_u32;
            let mut child = document
                .records
                .get(at as usize)
                .map_or(NONE, |r| r.first_child);
            while let Some(record) = document.records.get(child as usize) {
                total = total.saturating_add(record.descendants.saturating_add(1));
                child = record.next_sibling;
            }
            if let Some(record) = document.records.get_mut(at as usize) {
                record.descendants = total;
            }
            continue;
        }
        if visited.get(at as usize).copied().unwrap_or(true) {
            continue;
        }
        if let Some(mark) = visited.get_mut(at as usize) {
            *mark = true;
        }
        stack.push((at, true));
        let mut child = document
            .records
            .get(at as usize)
            .map_or(NONE, |r| r.first_child);
        while let Some(record) = document.records.get(child as usize) {
            stack.push((child, false));
            child = record.next_sibling;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_of_a_value_are_found_in_lists_and_alone() {
        let path = |text: &str| each_text(text, is_a_path);
        assert!(path("\"meshes/crate.mesh\""));
        assert!(path("[\"0123\", 'a\\b']"));
        assert!(!path("\"0123456789abcdef0123456789abcdef\""));
        assert!(!path("[\"a\", \"b\"]"));
        assert!(each_text("\"Press \\\"start\\\"\"", |text| text == "Press \"start\""));
    }

    #[test]
    fn the_line_of_a_key_is_counted_from_the_block() {
        let block = "# about\n[object.\"x@1\"]\nmesh = \"a/b\"";
        assert_eq!(line_of_key(block, "mesh"), 2);
        assert_eq!(line_of_key(block, "other"), 0);
    }
}
