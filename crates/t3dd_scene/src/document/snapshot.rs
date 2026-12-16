//! The snapshot of a save (docs/design/scene.md §3.13 step 2): the state of a document at the
//! moment of `scene.save`, copied page by page into a document of its own, owned, that a job of
//! the background writes. Written by the lot scene-L6.
//!
//! - **By pages, under a budget**: the boundary of the edit track copies pages while its budget
//!   lasts (`scene.save.snapshot_budget_fraction` of the nominal step), the scene node of the
//!   next service batches the rest; a page is `scene.save.snapshot_page_objects` records.
//! - **Copy before a change**: an edit that is about to change an object whose page is not yet
//!   copied copies the pages up to it first (`before_change`); one that cannot name every
//!   object it changes copies the rest (`copy_rest`). The snapshot is so the state at the
//!   moment of the save, without a lock and without stopping the edits. Pages are copied in
//!   their order: a copy forced by an edit takes the pages before it too.
//! - **Binary**: records, links, kept blocks, unknown fields, comments and texts are copied
//!   as they are, each value of a component by its column; nothing is written as text here. The
//!   references a value holds are renumbered into the table of the copy, by identity, so that a
//!   compaction of the document between two pages changes nothing.
//! - **Compact by construction**: the copy holds only what the live objects use (amendment 12
//!   point 2), with no text shared between objects.

use t3dd_base::{IdSource, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_collections::FastMap;
use t3dd_command::Revision;
use t3dd_ecs::{ComponentKey, FrozenTypes};

use crate::document::compact::{WithTexts, moved};
use crate::document::error::DocumentError;
use crate::document::store::{
    CommentEntry, Document, DocumentKey, Link, NONE, ObjectAux, ObjectSlot, TextRange, flag,
    id_text, slice,
};
use crate::document::syntax_copy::{Replacement, copy_object, copy_table, copy_table_replacing};
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{SourceTree, TableKind, shard_of};
use crate::settings::SceneSaveSettings;

/// The snapshot of a document for a save: its copy, filled page by page.
pub struct SaveSnapshot {
    copy: Document,
    /// The records of the document at the moment of the save: the objects made since are not
    /// in it.
    length: u32,
    /// The records of a page.
    page_objects: u32,
    /// The first record not yet copied.
    next: u32,
    /// The revision of the document at the moment of the save.
    revision: Revision,
}

impl SaveSnapshot {
    /// Begins the snapshot of `document`: its header, the blocks kept outside any object and
    /// the comments that end it are copied now, its objects by `copy_pages`.
    pub fn begin(document: &Document, settings: &SceneSaveSettings) -> Self {
        let mut copy = Document::new();
        copy.compact_dead_factor = document.compact_dead_factor;
        copy.revision = document.revision;
        copy_head(document, &mut copy);
        for loose in &document.loose {
            let mut block = *loose;
            block.block = block
                .block
                .with_texts(|range| moved(&document.texts, range, &mut copy.texts));
            copy.loose.push(block);
        }
        for &comment in &document.tail {
            let range = moved(&document.texts, comment, &mut copy.texts);
            copy.tail.push(range);
        }
        Self {
            copy,
            length: to_u32(document.records.len()),
            page_objects: settings.snapshot_page_objects.max(1),
            next: 0,
            revision: document.revision(),
        }
    }

    /// The revision of the document the snapshot holds.
    pub fn revision(&self) -> Revision {
        self.revision
    }

    /// Whether every page is copied.
    pub fn is_done(&self) -> bool {
        self.next >= self.length
    }

    /// Copies pages of `document` until every page is copied or `out_of_time` says the budget
    /// is spent, asked between two pages: at least one page per call. Whether every page is
    /// copied.
    pub fn copy_pages(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        out_of_time: &mut dyn FnMut() -> bool,
    ) -> Result<bool, DocumentError> {
        while !self.is_done() {
            let end = self.next.saturating_add(self.page_objects).min(self.length);
            self.copy_up_to(document, types, end)?;
            if out_of_time() {
                break;
            }
        }
        Ok(self.is_done())
    }

    /// Before an edit changes the object `slot`: copies the pages up to the page of `slot`,
    /// if they are not yet; nothing for an object made after the save began.
    pub fn before_change(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        slot: ObjectSlot,
    ) -> Result<(), DocumentError> {
        let at = slot.raw().index();
        if at < self.next || at >= self.length {
            return Ok(());
        }
        let page_end = (at / self.page_objects)
            .saturating_add(1)
            .saturating_mul(self.page_objects)
            .min(self.length);
        self.copy_up_to(document, types, page_end)
    }

    /// Before an edit that cannot name every object it changes: copies every page left.
    pub fn copy_rest(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
    ) -> Result<(), DocumentError> {
        self.copy_up_to(document, types, self.length)
    }

    /// Takes the copy, once every page is copied; `None` while pages are left. The snapshot is
    /// then spent: its copy is the job's.
    pub fn finish(&mut self) -> Option<Document> {
        self.is_done().then(|| core::mem::take(&mut self.copy))
    }

    /// Copies the records from `self.next` up to `end`.
    fn copy_up_to(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        end: u32,
    ) -> Result<(), DocumentError> {
        while self.next < end {
            copy_record(document, types, self.next, &mut self.copy)?;
            self.next += 1;
        }
        Ok(())
    }
}

/// Copies the header of `from`, as the writer writes it: its schema, its format, its tables, its
/// tables after the objects and the comments that end it.
fn copy_head(from: &Document, to: &mut Document) {
    copy_head_tree(&from.head, None, &mut to.head);
}

/// Copies the header tree `head` into `out`, emptied first; its identity written `id` when given.
fn copy_head_tree(head: &SourceTree, id: Option<&str>, out: &mut SourceTree) {
    out.clear();
    out.set_schema(head.schema());
    if let Some(format) = head.format() {
        out.set_format(format);
    }
    for table in head.head_tables() {
        match id {
            Some(id) if head.entry(table, "id").is_some() => {
                copy_table_replacing(head, table, ("id", Replacement::Text(id)), out);
            }
            _ => copy_table(head, table, out),
        }
    }
    out.begin_trailer();
    for table in head.trailer_tables() {
        copy_table(head, table, out);
    }
    let first = to_u32(out.comments.len());
    for comment in head.tail_comments() {
        out.store_comment(comment);
    }
    out.tail = (first, to_u32(out.comments.len()));
}

impl Document {
    /// Gives the document the identity `key` and each of its objects a new identity drawn from
    /// `ids`, the references to its objects following: what a save under another path writes.
    /// The identities given, for the open document to take them when the session follows the
    /// copy (`take_renewed`).
    pub fn renew_identities(&mut self, key: DocumentKey, ids: &mut IdSource) -> Renewed {
        let mut renewed = Renewed {
            key,
            ids: FastMap::default(),
        };
        for record in self.records.iter().filter(|record| record.has(flag::LIVE)) {
            renewed.ids.insert(record.id, ids.next());
        }
        self.take_renewed(&renewed);
        renewed
    }

    /// Takes the identities a save under another path gave (`renew_identities`): the identity
    /// of the document, and that of each object the copy held; an object made since keeps its
    /// own. The references to its objects follow; those to other documents stay.
    pub fn take_renewed(&mut self, renewed: &Renewed) {
        let map = |id: StableId| renewed.ids.get(&id).copied().unwrap_or(id);
        for record in self
            .records
            .iter_mut()
            .filter(|record| record.has(flag::LIVE))
        {
            record.id = map(record.id);
        }
        self.index.clear();
        for (at, record) in self.records.iter().enumerate() {
            if record.has(flag::LIVE) {
                self.index.entry(record.id).or_insert(to_u32(at));
            }
        }
        self.references.numbers.clear();
        for (number, id) in self.references.ids.iter_mut().enumerate() {
            *id = map(*id);
            self.references.numbers.insert(*id, to_u32(number));
        }
        for aux in &mut self.aux {
            aux.written_parent = aux.written_parent.map(map);
        }
        for loose in &mut self.loose {
            loose.after = loose.after.map(map);
        }
        self.refer_all();
        let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
        let id = id_text(renewed.key.0, &mut text);
        let mut head = SourceTree::new();
        copy_head_tree(&self.head, Some(id), &mut head);
        self.head = head;
    }

    /// Puts `read` (a document read again from its file, or from a kept copy) in the place of
    /// this one, at the boundary: its revision follows this one's, so that what was said of
    /// the revisions before stays true. The new revision.
    pub fn replace_with(&mut self, read: Document) -> Revision {
        let revision = self.revision;
        *self = read;
        self.revision = revision;
        self.advance_revision()
    }

    /// Keeps, in this owned copy, only the objects of the shards `keep` marks, of `count`: the
    /// others leave the objects the writer walks, so that a save serializes only its dirty
    /// shards. Their records stay, so that a parent is still named by its identity.
    pub(crate) fn keep_only_shards(&mut self, count: u32, keep: &[bool]) {
        for record in &mut self.records {
            if record.has(flag::LIVE)
                && !keep
                    .get(shard_of(record.id, count) as usize)
                    .copied()
                    .unwrap_or(true)
            {
                record.flags &= !flag::LIVE;
            }
        }
    }
}

/// The identities a save under another path gave: that of the document, and the new identity of
/// each of its objects, by the old.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Renewed {
    /// The identity of the copy.
    pub key: DocumentKey,
    ids: FastMap<StableId, StableId>,
}

impl Renewed {
    /// The new identity of the object `id`, when the copy held it.
    pub fn of(&self, id: StableId) -> Option<StableId> {
        self.ids.get(&id).copied()
    }
}

/// The text of each block a reading brought to the version of the code by its steps, as the
/// file had it, by the record of its object (`scene.save.migrate = touched`, docs/design/scene.md
/// §3.18): the writer writes it again while the object is not touched since the reading. Only
/// migrated blocks have one: a document at the version of its code keeps nothing here.
#[derive(Clone, Debug, Default)]
pub(crate) struct MigratedOrigins {
    by_record: FastMap<u32, Vec<(ComponentKey, u32, Box<str>)>>,
}

impl MigratedOrigins {
    /// Keeps the text of the block `key` of the record `at`, read at `version`.
    pub(crate) fn keep(&mut self, at: u32, key: ComponentKey, version: u32, text: &str) {
        self.by_record
            .entry(at)
            .or_default()
            .push((key, version, text.into()));
    }

    /// The text of the block `key` of the record `at` as the file had it, and its version.
    pub(crate) fn of(&self, at: u32, key: ComponentKey) -> Option<(&str, u32)> {
        self.by_record
            .get(&at)?
            .iter()
            .find(|(of, _, _)| *of == key)
            .map(|(_, version, text)| (&**text, *version))
    }

    /// Copies those of the record `at` of `from`.
    fn copy_record(&mut self, from: &Self, at: u32) {
        if let Some(blocks) = from.by_record.get(&at) {
            self.by_record.insert(at, blocks.clone());
        }
    }

    pub(crate) fn clear(&mut self) {
        self.by_record.clear();
    }
}

/// Writes the block `key` of an object not touched since the reading as the file had it
/// (`text`, at `version`), as a kept table, its comments before its header with it; the
/// comments of its fields are in its text.
pub(crate) fn write_origin(
    document: &Document,
    comments: &[CommentEntry],
    key: ComponentKey,
    (text, version): (&str, u32),
    out: &mut SourceTree,
) {
    out.begin_table(TableKind::Kept, text, version);
    let first = to_u32(out.comments.len());
    for comment in comments
        .iter()
        .filter(|comment| comment.key == key && comment.field.is_none() && !comment.trailing)
    {
        out.store_comment(document.text(comment.text));
    }
    let leading = (first, to_u32(out.comments.len()));
    if let Some(last) = out.tables.last_mut() {
        last.leading = leading;
    }
}

/// Copies the record `at` of `from` to the end of the records of `to`, at the same place: a free
/// slot stays free, a live object takes its texts, its values and its auxiliary record.
fn copy_record(
    from: &Document,
    types: &FrozenTypes,
    at: u32,
    to: &mut Document,
) -> Result<(), DocumentError> {
    let Some(&record) = from.records.get(at as usize) else {
        return Ok(());
    };
    let mut copy = record;
    copy.flags &= !flag::SHARED;
    copy.links = (0, 0);
    copy.aux = NONE;
    copy.name = TextRange::default();
    copy.order = TextRange::default();
    if !record.has(flag::LIVE) {
        to.records.push(copy);
        return Ok(());
    }
    to.origins.copy_record(&from.origins, at);
    copy.name = moved(&from.texts, record.name, &mut to.texts);
    copy.order = moved(&from.texts, record.order, &mut to.texts);
    let first_link = to_u32(to.links.len());
    for link in from.links_of(&record) {
        let column = from
            .column(link.key)
            .ok_or(DocumentError::Ecs(t3dd_ecs::EcsError::NoComponent))?;
        let value = column
            .values
            .row(link.row)
            .ok_or(DocumentError::Ecs(t3dd_ecs::EcsError::NoSuchRow))?;
        let holds = column.holds_references;
        let row = {
            let target = to.column_mut(types, link.key)?;
            let row = target.values.push_reflected(value)?;
            target.owners.push(at);
            row
        };
        if holds
            && let Some(Some(target)) = to.columns.get_mut(usize::from(link.key.raw()))
            && let Some(value) = target.values.row_mut(row)
        {
            from.references.renumber(value, holds, &mut to.references);
        }
        to.links.push(Link { key: link.key, row });
    }
    copy.links = (first_link, to_u32(to.links.len()));
    if let Some(aux) = from.aux_of(&record) {
        copy.aux = to_u32(to.aux.len());
        let texts = &from.texts;
        let kept = copy_entries(&from.kept, aux.kept, &mut to.kept, texts, &mut to.texts);
        let unknown = copy_entries(
            &from.unknown,
            aux.unknown,
            &mut to.unknown,
            texts,
            &mut to.texts,
        );
        let comments = copy_entries(
            &from.comments,
            aux.comments,
            &mut to.comments,
            texts,
            &mut to.texts,
        );
        let syntax = match from.syntax.objects().get(aux.syntax as usize) {
            Some(object) => copy_object(&from.syntax, object, record.id, &[], &mut to.syntax),
            None => NONE,
        };
        let source_key = aux
            .source_key
            .map(|range| moved(texts, range, &mut to.texts));
        to.aux.push(ObjectAux {
            owner: at,
            syntax,
            written_parent: aux.written_parent,
            kept,
            unknown,
            comments,
            source_key,
        });
    }
    to.index.entry(record.id).or_insert(at);
    to.records.push(copy);
    Ok(())
}

/// Appends the entries `range` of `from` to `to`, their texts moved from `texts` to `out`; their
/// range in `to`.
fn copy_entries<T: WithTexts>(
    from: &[T],
    range: (u32, u32),
    to: &mut Vec<T>,
    texts: &str,
    out: &mut String,
) -> (u32, u32) {
    let first = to_u32(to.len());
    for entry in slice(from, range) {
        to.push(entry.with_texts(|text| moved(texts, text, out)));
    }
    (first, to_u32(to.len()))
}
