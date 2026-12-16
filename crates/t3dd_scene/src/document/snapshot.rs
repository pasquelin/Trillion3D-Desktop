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

use crate::document::compact::{WithTexts, copied_entries, moved};
use crate::document::error::DocumentError;
use crate::document::store::{
    AS_READ, Document, DocumentKey, Link, NONE, ObjectAux, ObjectSlot, TextRange, flag, id_text,
    slice,
};
use crate::document::syntax_copy::{Replacement, copy_object, copy_table, copy_table_replacing};
use crate::format::syntax::SourceTree;
use crate::format::syntax::events::{DriveMode, Driver};
use crate::format::syntax::scalars::write_text;
use crate::format::syntax::tree::Span32;
use crate::format::syntax::value::{ROOT, ValueTree, to_u32};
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
}

impl SaveSnapshot {
    /// Begins the snapshot of `document`: its header, the blocks kept outside any object and
    /// the comments that end it are copied now, its objects by `copy_pages`.
    pub fn begin(document: &Document, settings: &SceneSaveSettings) -> Self {
        let mut copy = Document::new();
        copy.compact_dead_factor = document.compact_dead_factor;
        copy.revision = document.revision;
        copy_head_tree(&document.head, None, &mut copy.head);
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
        }
    }

    /// The revision of the document the snapshot holds.
    pub fn revision(&self) -> Revision {
        self.copy.revision()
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

/// Copies the header tree `head` into `out`, emptied first, as the writer writes it: its schema,
/// its format, its tables, its tables after the objects and the comments that end it; its
/// identity written `id` when given, in its first table only (its keys).
fn copy_head_tree(head: &SourceTree, id: Option<&str>, out: &mut SourceTree) {
    out.clear();
    out.set_schema(head.schema());
    if let Some(format) = head.format() {
        out.set_format(format);
    }
    for (rank, table) in head.head_tables().iter().enumerate() {
        match id {
            Some(id) if rank == 0 && head.entry(table, "id").is_some() => {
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

/// Fixed (format): the hexadecimal digits of each part of the text of an identity, around its
/// dash.
const ID_PART_DIGITS: usize = (STABLE_ID_TEXT_BYTES - 1) / 2;

/// Gives, in place, each identity `renewed` names its new identity, wherever its text stands in
/// `text` (a target of an override, a value kept as written, a block kept): the text of an
/// identity has one length, so every range into `text` stays true. An identity is sixteen
/// hexadecimal digits, a dash, sixteen digits, with no digit right before or after.
fn renumber_ids(
    text: &mut String,
    renewed: &FastMap<StableId, StableId>,
    found: &mut Vec<(usize, StableId)>,
) {
    found.clear();
    let bytes = text.as_bytes();
    for dash in memchr::memchr_iter(b'-', bytes) {
        let Some(start) = dash.checked_sub(ID_PART_DIGITS) else {
            continue;
        };
        let end = dash + 1 + ID_PART_DIGITS;
        let bounded = !start
            .checked_sub(1)
            .and_then(|before| bytes.get(before))
            .is_some_and(u8::is_ascii_hexdigit)
            && !bytes.get(end).is_some_and(u8::is_ascii_hexdigit);
        // The digits and the dash: `StableId::parse` checks them.
        if !bounded {
            continue;
        }
        if let Some(&new) = bytes
            .get(start..end)
            .and_then(|id| core::str::from_utf8(id).ok())
            .and_then(|id| StableId::parse(id).ok())
            .and_then(|id| renewed.get(&id))
        {
            found.push((start, new));
        }
    }
    let mut buffer = [0_u8; STABLE_ID_TEXT_BYTES];
    for &(start, new) in found.iter() {
        let new = id_text(new, &mut buffer);
        text.replace_range(start..start + new.len(), new);
    }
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
    /// own. Every reference to its objects follows — values, parents, the objects of the
    /// syntax, and the identities written as text (targets of overrides, of variants, blocks
    /// kept, fields unknown, blocks as their file had them); those to other documents stay.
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
        self.syntax.index.clear();
        for (at, object) in self.syntax.objects.iter_mut().enumerate() {
            object.id = map(object.id);
            object.parent = object.parent.map(map);
            self.syntax.index.entry(object.id).or_insert(to_u32(at));
        }
        let mut found = Vec::new();
        renumber_ids(&mut self.texts, &renewed.ids, &mut found);
        renumber_ids(&mut self.syntax.text, &renewed.ids, &mut found);
        renumber_ids(&mut self.head.text, &renewed.ids, &mut found);
        renumber_ids(&mut self.origins.texts, &renewed.ids, &mut found);
        self.refer_all();
        let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
        let id = id_text(renewed.key.0, &mut text);
        let mut head = SourceTree::new();
        copy_head_tree(&self.head, Some(id), &mut head);
        self.head = head;
    }

    /// Puts `read` (a document read again from its file, or from a kept copy) in the place of
    /// this one, at the boundary: its revision follows this one's, so that what was said of
    /// the revisions before stays true, and the bound of its compaction stays. The new
    /// revision.
    pub fn replace_with(&mut self, read: Document) -> Revision {
        let revision = self.revision;
        let factor = self.compact_dead_factor;
        *self = read;
        self.revision = revision;
        self.compact_dead_factor = factor;
        self.advance_revision()
    }

    /// Forgets the blocks as their file had them of the objects removed or touched since the
    /// reading: what a save does once written (`SavedState::record`).
    pub fn purge_origins(&mut self) {
        let records = &self.records;
        self.origins.retain(|at| {
            records
                .get(at as usize)
                .is_some_and(|record| record.has(flag::LIVE) && record.revision == AS_READ)
        });
    }

    /// Writes `path` as the path hint of the instance link of `slot`: only the key `path` of
    /// its inline table, its other keys (the document, a time offset, a time scale, a key the
    /// code does not know) as they are, read by the reader of TOML, never searched as text;
    /// without changing the revision of the object: a hint is no edit. Whether the object has
    /// such a link.
    pub(crate) fn set_instance_path(&mut self, slot: ObjectSlot, path: &str) -> bool {
        let Some(node) = self
            .record(slot)
            .and_then(|record| self.aux_of(record))
            .map(|aux| aux.syntax)
            .filter(|&syntax| syntax != NONE)
        else {
            return false;
        };
        let syntax = &self.syntax;
        let Some((at, old)) = syntax
            .objects()
            .get(node as usize)
            .filter(|object| object.instance_of().is_some())
            .and_then(|object| syntax.tables(object).first())
            .and_then(|keys| {
                (keys.entries.0..keys.entries.1).find(|&at| {
                    syntax
                        .entries
                        .get(at as usize)
                        .is_some_and(|entry| syntax.key(entry) == INSTANCE_KEY)
                })
            })
            .and_then(|at| Some((at, syntax.value(syntax.entries.get(at as usize)?))))
        else {
            return false;
        };
        let Some((value, quoted)) = with_path(old, path) else {
            return false;
        };
        let start = to_u32(self.syntax.text.len());
        self.syntax.text.push_str(&value);
        let value = Span32 {
            start,
            end: to_u32(self.syntax.text.len()),
        };
        let quoted = Span32 {
            start: start + quoted.0,
            end: start + quoted.1,
        };
        let hint = self.syntax.decoded_of(quoted, path);
        if let Some(entry) = self.syntax.entries.get_mut(at as usize) {
            entry.value = value;
        }
        if let Some(object) = self.syntax.objects.get_mut(node as usize) {
            object.instance_path = hint;
        }
        true
    }
}

/// Fixed (format): the key of the instance link of an object, and the key of its path hint.
const INSTANCE_KEY: &str = "instance_of";
const INSTANCE_PATH_KEY: &str = "path";

/// Fixed (format): the key an inline table is read under, alone, by `with_path`, and the start
/// of the text it is read in.
const LINK_KEY: &str = "link";
const READ_KEY: &str = "link = ";

/// The inline table `link` with `path` as its key `path`: that key's value replaced, or the key
/// added after the last; and where the quoted path lies in it. `None` for a text the reader of
/// TOML does not read as an inline table.
fn with_path(link: &str, path: &str) -> Option<(String, (u32, u32))> {
    let mut piece = String::with_capacity(READ_KEY.len() + link.len());
    piece.push_str(READ_KEY);
    piece.push_str(link);
    let mut values = ValueTree::default();
    if Driver::default()
        .run(&piece, 0, DriveMode::Full, &mut values)
        .is_some()
    {
        return None;
    }
    let table = values.find(ROOT, LINK_KEY)?;
    let mut quoted = String::new();
    write_text(path, false, &mut quoted);
    let (from, to, before) = match values.find(table, INSTANCE_PATH_KEY) {
        Some(found) => {
            let node = values.node(found)?;
            (node.value_start as usize, node.value_end as usize, "")
        }
        None => {
            let last = values.children(table).last()?;
            let end = values.node(last)?.value_end as usize;
            (end, end, ", path = ")
        }
    };
    let head = piece.get(READ_KEY.len()..from)?;
    let tail = piece.get(to..)?;
    let mut out = String::with_capacity(head.len() + before.len() + quoted.len() + tail.len());
    out.push_str(head);
    out.push_str(before);
    let at = to_u32(out.len());
    out.push_str(&quoted);
    let end = to_u32(out.len());
    out.push_str(tail);
    Some((out, (at, end)))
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

/// A block as its file had it: its object, its type, its version, and its text in the arena,
/// its comments in it.
#[derive(Clone, Copy, Debug)]
struct Origin {
    at: u32,
    key: ComponentKey,
    version: u32,
    text: (u32, u32),
}

/// The text of each block a reading brought to the version of the code by its steps, as the
/// file had it (`scene.save.migrate = touched`, docs/design/scene.md §3.18): the writer writes
/// it again while its object is not touched since the reading. One arena of text and one list
/// sorted by object, beside the texts of the document: none of its ranges moves when the
/// document compacts; it is rebuilt by `retain`, after a save, without the objects removed or
/// touched since. A document at the version of its code keeps nothing here.
#[derive(Clone, Debug, Default)]
pub(crate) struct MigratedOrigins {
    origins: Vec<Origin>,
    texts: String,
}

impl MigratedOrigins {
    /// Keeps the text of the block `key` of the record `at`, read at `version`.
    pub(crate) fn keep(&mut self, at: u32, (key, version): (ComponentKey, u32), text: &str) {
        let start = to_u32(self.texts.len());
        self.texts.push_str(text);
        let origin = Origin {
            at,
            key,
            version,
            text: (start, to_u32(self.texts.len())),
        };
        // The records come in their order: a reading, a copy page after page.
        let place = self.origins.partition_point(|kept| kept.at <= at);
        self.origins.insert(place, origin);
    }

    /// Whether it keeps nothing.
    pub(crate) fn is_empty(&self) -> bool {
        self.origins.is_empty()
    }

    /// The block `key` of the record `at` as its file had it: its text and its version.
    pub(crate) fn of(&self, at: u32, key: ComponentKey) -> Option<(&str, u32)> {
        self.of_record(at)
            .iter()
            .find(|kept| kept.key == key)
            .map(|kept| (self.text(kept), kept.version))
    }

    /// The blocks of the record `at`: one run of the list, sorted by object.
    fn of_record(&self, at: u32) -> &[Origin] {
        let first = self.origins.partition_point(|kept| kept.at < at);
        let end = self.origins.partition_point(|kept| kept.at <= at);
        self.origins.get(first..end).unwrap_or_default()
    }

    fn text(&self, origin: &Origin) -> &str {
        self.texts
            .get(origin.text.0 as usize..origin.text.1 as usize)
            .unwrap_or_default()
    }

    /// Copies those of the record `at` of `from`.
    fn copy_record(&mut self, from: &Self, at: u32) {
        for origin in from.of_record(at) {
            self.keep(at, (origin.key, origin.version), from.text(origin));
        }
    }

    /// Keeps only those of the records `keep` says, the arena built again.
    fn retain(&mut self, keep: impl Fn(u32) -> bool) {
        if self.origins.iter().all(|origin| keep(origin.at)) {
            return;
        }
        let old = core::mem::take(self);
        // Already sorted: each goes at the end.
        for origin in old.origins.iter().filter(|origin| keep(origin.at)) {
            let start = to_u32(self.texts.len());
            self.texts.push_str(old.text(origin));
            self.origins.push(Origin {
                text: (start, to_u32(self.texts.len())),
                ..*origin
            });
        }
    }

    pub(crate) fn clear(&mut self) {
        self.origins.clear();
        self.texts.clear();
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
    // A slot free at the moment of the save, given since to an object made after: free in
    // the snapshot.
    if !record.has(flag::LIVE) || record.revision > to.revision {
        copy.flags &= !flag::LIVE;
        to.records.push(copy);
        return Ok(());
    }
    if record.revision == AS_READ {
        to.origins.copy_record(&from.origins, at);
    }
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
        let kept = copied_entries(
            (slice(&from.kept, aux.kept), texts),
            (&mut to.kept, &mut to.texts),
        );
        let unknown = copied_entries(
            (slice(&from.unknown, aux.unknown), texts),
            (&mut to.unknown, &mut to.texts),
        );
        let comments = copied_entries(
            (slice(&from.comments, aux.comments), texts),
            (&mut to.comments, &mut to.texts),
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

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;

    use super::*;
    use crate::document::read::{DocumentLimits, DocumentRead};
    use crate::document::things;
    use crate::format::syntax::{SyntaxReader, TreeWriter};
    use crate::format::{ReadReport, RecordReader};
    use crate::migrate::MigrationRegistry;

    /// Two objects of one value each.
    const TWO: &str = "format = \"t3dd.scene.v1\"\n\n[[object]]\n\
        id = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[object.\"test.thing@1\"]\nlevel = 1\n\n\
        [[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\n\n[object.\"test.thing@1\"]\n\
        level = 2\n";

    fn opened(text: &str) -> Outcome<Document> {
        let types = things()?;
        let migrations = MigrationRegistry::new();
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: DocumentLimits::default(),
        };
        let mut document = Document::new();
        document.read(
            text,
            &context,
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )?;
        Ok(document)
    }

    /// The blocks as their file had them go with the objects removed or touched, at the end of a
    /// save: none is kept for nothing, the arena built again without them.
    #[test]
    fn origins_go_with_the_objects_touched_or_removed() -> Outcome {
        let mut document = opened(TWO)?;
        let key = document.links.first().ok_or("a value")?.key;
        for at in 0..2 {
            document
                .origins
                .keep(at, (key, 0), "[object.\"test.thing@0\"]\n");
        }
        document.purge_origins();
        assert!(document.origins.of(0, key).is_some());
        assert!(document.origins.of(1, key).is_some());
        let second = document.records.get_mut(1).ok_or("the second")?;
        second.revision = AS_READ + 2;
        document.purge_origins();
        assert!(document.origins.of(0, key).is_some());
        assert!(document.origins.of(1, key).is_none());
        let first = document.records.get_mut(0).ok_or("the first")?;
        first.flags &= !flag::LIVE;
        document.purge_origins();
        assert!(document.origins.is_empty());
        assert!(document.origins.texts.is_empty());
        Ok(())
    }

    /// A reload keeps the bound of the compaction of the document it replaces, as its revision.
    #[test]
    fn a_reload_keeps_the_bound_of_compaction() -> Outcome {
        let mut document = opened(TWO)?;
        document.compact_dead_factor = 7;
        let revision = document.revision();
        let after = document.replace_with(opened(TWO)?);
        assert!(after > revision);
        assert_eq!(document.compact_dead_factor, 7);
        Ok(())
    }

    /// A new identity of the document goes to the key `id` of its header alone: a table of the
    /// header with a key `id` of its own keeps it.
    #[test]
    fn the_identity_goes_to_the_keys_of_the_header_only() -> Outcome {
        let text = "format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000001\"\n\n\
                    [settings]\nid = \"kept\"\n";
        let mut head = SourceTree::new();
        SyntaxReader::new().read(text, &mut head)?;
        let mut copy = SourceTree::new();
        copy_head_tree(&head, Some("0bb0bb0bb0bb0bb0-0000000000000002"), &mut copy);
        let mut written = String::new();
        TreeWriter::new().write_head(&copy, &mut written);
        assert!(
            written.contains("id = \"0bb0bb0bb0bb0bb0-0000000000000002\""),
            "{written}"
        );
        assert!(written.contains("id = \"kept\""), "{written}");
        assert!(!written.contains("0aa0aa0aa0aa0aa0"), "{written}");
        Ok(())
    }

    /// An identity is renumbered wherever its text stands, never a run of hexadecimal digits
    /// longer than an identity, nor one the renewal does not name.
    #[test]
    fn identities_in_text_are_renumbered_in_place() -> Outcome {
        let old = StableId::parse("bbbb000000000000-0000000000000020")?;
        let new = StableId::parse("cccc000000000000-0000000000000099")?;
        let renewed: FastMap<StableId, StableId> = [(old, new)].into_iter().collect();
        let mut text = String::from(
            "target = \"bbbb000000000000-0000000000000020/aaaa000000000000-0000000000000010\"\n\
             longer = \"fbbbb000000000000-0000000000000020\"\n\
             other = \"aaaa000000000000-0000000000000010\"\n",
        );
        let length = text.len();
        renumber_ids(&mut text, &renewed, &mut Vec::new());
        assert_eq!(text.len(), length);
        assert!(text.contains(
            "target = \"cccc000000000000-0000000000000099/aaaa000000000000-0000000000000010\""
        ));
        assert!(text.contains("longer = \"fbbbb000000000000-0000000000000020\""));
        assert!(text.contains("other = \"aaaa000000000000-0000000000000010\""));
        Ok(())
    }
}
