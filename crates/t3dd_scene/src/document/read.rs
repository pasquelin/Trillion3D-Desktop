//! The reading of a document (docs/design/scene.md §3.4 to §3.10): the records the reader of
//! the format gives, put in the document — the objects in the table, their values in the
//! columns of their types, what the code does not know kept with its text — then the
//! hierarchy built and what an opening says: identities twice, references to absent objects,
//! a path where the identity of an asset is due, a literal text in a screen.

use t3dd_base::{ErrorCode, FieldPath, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_ecs::{ComponentKey, EcsError, FrozenTypes};
use t3dd_reflect::{Reflect, TypeDesc, TypeKind, ValueKind, is_text_key};

use crate::document::error::codes;
use crate::document::store::{
    CommentEntry, Document, KeptEntry, Link, LooseBlock, NONE, ObjectRecord, TextRange,
    UnknownEntry, flag, id_text,
};
use crate::document::syntax_copy::{copy_comments, copy_object, copy_table, says_more};
use crate::document::values::{Level, ValueReader};
use crate::document::walk::{each_handle, holds_entities};
use crate::format::codes as format_codes;
use crate::format::syntax::read::is_a_path;
use crate::format::syntax::value::to_u32;
use crate::format::syntax::value::{NodeKind, ROOT, ValueTree};
use crate::format::syntax::{DocumentFormat, SourceTree};
use crate::format::{
    CommentPlace, KeptBlock, KeptReason, ObjectHead, ReadContext, ReadReport, RecordReader,
    RecordSink, Remarks, SceneError, SourceSpot,
};
use crate::identity::is_order_key;
use crate::migrate::MigrationRegistry;

/// The keys an object record holds whole: an object with these keys only, uncommented, keeps
/// nothing by syntax.
const PLAIN_KEYS: &[&str] = &["id", "name", "parent", "order"];

/// The keys the record holds and the writing takes from it: never copied by syntax.
pub(crate) const RECORD_KEYS: &[&str] = &["name", "parent", "order"];

/// The value of the header key `purpose` of a screen of the interface (§3.22.2).
const UI_SCREEN: &str = "ui_screen";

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
            last_object: None,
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
        finish.hierarchy(self);
        finish.dangling_values(self);
        finish.refused_texts(self, context.types);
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
    /// The last object read: a block kept outside any object follows it.
    last_object: Option<StableId>,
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
        let tree = head.syntax;
        let keys = tree
            .objects()
            .first()
            .and_then(|object| tree.tables(object).first());
        // An empty name is a name: the reader gives none, the keys of the object hold it.
        let name = head
            .name
            .or_else(|| keys.and_then(|keys| tree.entry(keys, "name")).map(|_| ""));
        let name = match name {
            Some(name) => {
                flags |= flag::NAMED;
                document.store_text(name)
            }
            None => TextRange::default(),
        };
        if !is_order_key(head.order) {
            // Kept as it is; a sibling still finds a key next to it, by its bytes.
            self.remarks
                .add(format_codes::VALUE_INVALID, head.spot, "order");
        }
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
        if let Some(object) = tree.objects().first()
            && says_more(tree, object, PLAIN_KEYS)
        {
            // The keys the record holds stay too: their comments are written with them.
            let kept = copy_object(tree, object, head.id, &[], &mut document.syntax);
            if let Some(aux) = document.aux_mut(at) {
                aux.syntax = kept;
            }
        }
        // The last block of the file gives the tables that end it, then its last comments.
        if !tree.trailer_tables().is_empty() {
            document.head.begin_trailer();
            for table in tree.trailer_tables() {
                copy_table(tree, table, &mut document.head);
            }
        }
        for comment in tree.tail_comments() {
            let range = document.store_text(comment);
            document.tail.push(range);
        }
        self.last_object = Some(head.id);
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
        let pushed = self
            .document
            .column_mut(self.types, key)
            .and_then(|column| {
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
            document.loose.push(LooseBlock {
                block: entry,
                after: self.last_object,
            });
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
    /// is due, and, in a screen, a literal text where a key of text is due, at any depth of
    /// the value: each with its field and its line.
    fn refused_texts(&mut self, document: &Document, types: &FrozenTypes) {
        let screen = document.head_text("purpose") == Some(UI_SCREEN);
        // Made at the first block to read again: a rare path, for a block already refused.
        let mut reader: Option<ValueReader> = None;
        let mut seen = Vec::new();
        let mut stack: Vec<(u32, Level, u32)> = Vec::new();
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
            if !may_refuse(desc, screen, &mut seen) {
                continue;
            }
            let block = document.text(kept.text);
            let reader = reader.get_or_insert_with(ValueReader::default);
            if !reader.read(block) {
                continue;
            }
            let tree = &reader.tree;
            let Some(table) = tree
                .find(ROOT, "object")
                .and_then(|object| tree.children(object).next())
            else {
                continue;
            };
            stack.clear();
            stack.push((
                table,
                Level::Value(desc, desc.value_kind, desc.value_kind),
                NONE,
            ));
            while let Some((node, level, named)) = stack.pop() {
                match ValueReader::skip_optional(level) {
                    Level::Value(desc, kind, items) => {
                        if let Some(code) = refusal(kind, screen) {
                            let refused = tree.text_of(node).is_some_and(|text| {
                                if code == codes::LITERAL_TEXT_REFUSED {
                                    !is_text_key(text)
                                } else {
                                    is_a_path(text)
                                }
                            });
                            if refused {
                                let at = tree.node(node).map_or(0, |found| found.value_start);
                                let mut spot = kept.spot;
                                spot.line += lines_before(block, at);
                                self.remarks.add(code, spot, tree.key(named));
                            }
                            continue;
                        }
                        push_inner(tree, node, desc, items, named, &mut stack);
                    }
                    Level::Fields(fields) => {
                        for child in tree.children(node) {
                            let key = tree.key(child);
                            if let Some(field) = fields.iter().find(|field| field.name == key) {
                                stack.push((child, Level::of_field(field), child));
                            }
                        }
                    }
                    Level::Ranked(fields) => {
                        if let [one] = fields {
                            stack.push((node, Level::of_field(one), named));
                        } else {
                            for (item, field) in tree.children(node).zip(fields) {
                                stack.push((item, Level::of_field(field), named));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// What a value of `kind` refuses in a text: a path where the identity of an asset is due,
/// and, in a screen, a literal text where a key of text is due.
fn refusal(kind: ValueKind, screen: bool) -> Option<ErrorCode> {
    match kind {
        ValueKind::AssetRef => Some(format_codes::ASSET_PATH_REFUSED),
        ValueKind::TextKey if screen => Some(codes::LITERAL_TEXT_REFUSED),
        _ => None,
    }
}

/// Pushes the values inside the composite or the list `node` of type `desc` (its items of
/// kind `items`), each with the node of the key that names it.
fn push_inner(
    tree: &ValueTree,
    node: u32,
    desc: &'static TypeDesc,
    items: ValueKind,
    named: u32,
    stack: &mut Vec<(u32, Level, u32)>,
) {
    match desc.kind {
        TypeKind::Struct => {
            for child in tree.children(node) {
                let key = tree.key(child);
                if let Some(field) = desc.field_rank(key).and_then(|rank| desc.fields.get(rank)) {
                    stack.push((child, Level::of_field(field), child));
                }
            }
        }
        TypeKind::Tuple if desc.is_wrapper() => {
            if let Some(field) = desc.fields.first() {
                stack.push((node, Level::of_field(field), named));
            }
        }
        TypeKind::Tuple => {
            for (item, field) in tree.children(node).zip(desc.fields) {
                stack.push((item, Level::of_field(field), named));
            }
        }
        TypeKind::Enum => {
            for child in tree.children(node) {
                let key = tree.key(child);
                let Some(variant) = desc.variants.iter().find(|variant| variant.name == key) else {
                    continue;
                };
                let level = if variant
                    .fields
                    .first()
                    .is_some_and(|first| first.name == "0")
                {
                    Level::Ranked(variant.fields)
                } else {
                    Level::Fields(variant.fields)
                };
                stack.push((child, level, child));
            }
        }
        TypeKind::Opaque => {
            if let Some(item) = desc.fields.first()
                && tree.kind(node) == NodeKind::List
            {
                for child in tree.children(node) {
                    stack.push((child, Level::Value(item.type_desc(), items, items), named));
                }
            }
        }
    }
}

/// Whether a value of `root` can hold, at any depth, the identity of an asset, or, in a
/// screen, a key of text; `seen` is a buffer of the walk.
fn may_refuse(root: &'static TypeDesc, screen: bool, seen: &mut Vec<&'static TypeDesc>) -> bool {
    seen.clear();
    seen.push(root);
    let mut at = 0;
    while let Some(&desc) = seen.get(at) {
        at += 1;
        let fields = desc
            .fields
            .iter()
            .chain(desc.variants.iter().flat_map(|variant| variant.fields));
        for field in fields {
            if refusal(field.value_kind, screen).is_some()
                || refusal(field.item_kind, screen).is_some()
            {
                return true;
            }
            let inner = field.type_desc();
            if !seen.iter().any(|known| core::ptr::eq(*known, inner)) {
                seen.push(inner);
            }
        }
    }
    false
}

/// The count of line breaks of `block` before the offset `at`.
fn lines_before(block: &str, at: u32) -> u32 {
    let end = (at as usize).min(block.len());
    to_u32(memchr::memchr_iter(b'\n', block.as_bytes().get(..end).unwrap_or_default()).count())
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
    fn the_lines_before_a_value_are_counted_from_the_block() {
        let block = "# about\n[object.\"x@1\"]\nmesh = \"a/b\"";
        let at = block.find("\"a/b").map_or(0, to_u32);
        assert_eq!(lines_before(block, at), 2);
        assert_eq!(lines_before(block, 0), 0);
    }
}
