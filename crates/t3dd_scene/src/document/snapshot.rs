//! The snapshot of a save (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.13 step 2): the state of a document at the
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
//! - **Compact by construction**: the copy holds only what the live objects use
//!   (`001-scene-sommaire-et-validation.md` A12.2),
//!   with no text shared between objects.

use t3dd_base::{IdSource, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_collections::{BitSet, FastMap, FastSet};
use t3dd_command::Revision;
use t3dd_ecs::{ComponentKey, DetachedColumn, FrozenTypes};

use crate::document::compact::{WithTexts, copied_entries, moved};
use crate::document::error::DocumentError;
use crate::document::store::{
    AS_READ, Document, DocumentKey, Link, NONE, ObjectAux, ObjectRecord, ObjectSlot, TextRange,
    flag, fresh_generation, id_text, range_after, slice,
};
use crate::document::syntax_copy::{Replacement, copy_table_replacing};
use crate::format::syntax::copy::{copy_object, copy_table};
use crate::format::syntax::tree::Span32;
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{SourceTree, Table, TableKind};
use crate::settings::SceneSaveSettings;

/// The snapshot of a document for a save: its copy, filled page by page.
pub struct SaveSnapshot {
    /// The copy, in its box from the start to the job and to the open document that takes it:
    /// never moved out of it; `None` once taken (`finish`).
    copy: Option<Box<Document>>,
    /// The revision of the document the snapshot holds.
    revision: Revision,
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
        Self::begin_in(document, settings, None)
    }

    /// As `begin`, the copy filling `room` — a document a former save released, emptied off
    /// the thread of the frame (`Released::into_room`) — instead of a new one: its buffers
    /// keep their room, and the copy allocates only past it.
    pub fn begin_in(
        document: &Document,
        settings: &SceneSaveSettings,
        room: Option<SnapshotRoom>,
    ) -> Self {
        let mut copy = room.map_or_else(|| Box::new(Document::new()), |room| room.0);
        copy.compact_dead_factor = document.compact_dead_factor;
        copy.revision = document.revision;
        copy.generation = document.generation;
        copy_head_tree(&document.head, None, &mut copy.head);
        for loose in &document.loose {
            let mut block = *loose;
            block.block = block
                .block
                .with_texts(|range| moved(&document.texts, range, &mut copy.texts));
            copy.loose.push(block);
        }
        for comment in &document.tail {
            let mut comment = *comment;
            comment.text = moved(&document.texts, comment.text, &mut copy.texts);
            copy.tail.push(comment);
        }
        Self {
            revision: copy.revision(),
            copy: Some(copy),
            length: to_u32(document.records.len()),
            page_objects: settings.snapshot_page_objects.max(1),
            next: 0,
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
        let _zone = t3dd_profiling::cpu_zone!("scene.save.copy_pages");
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
        self.copy_page_of(document, types, slot.raw().index())
    }

    /// Before an edit makes `count` objects: copies the pages of the free places they will take
    /// (the last `count` of the free list, which an object made takes from its end), if they
    /// are not yet. A place free at the moment of the save so stays free in the snapshot,
    /// whatever the revision of the object made there; nothing is kept at the start of the save
    /// for it, nor walked on the thread of a frame.
    pub fn before_insert(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        count: u32,
    ) -> Result<(), DocumentError> {
        let free = &document.free;
        let taken = free.get(free.len().saturating_sub(count as usize)..);
        let highest = taken
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|&at| at < self.length)
            .max();
        match highest {
            Some(at) => self.copy_page_of(document, types, at),
            None => Ok(()),
        }
    }

    /// Copies the pages up to the page of the record `at`, if they are not yet; nothing for a
    /// record made after the save began.
    fn copy_page_of(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        at: u32,
    ) -> Result<(), DocumentError> {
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

    /// Takes the copy as it is, whole or in part: a save given up (`SaveRun::abandon`).
    pub(crate) fn take_copy(&mut self) -> Option<Box<Document>> {
        self.copy.take()
    }

    /// Takes the copy, once every page is copied; `None` while pages are left. The snapshot is
    /// then spent: its copy is the job's.
    pub fn finish(&mut self) -> Option<Box<Document>> {
        if self.is_done() {
            self.copy.take()
        } else {
            None
        }
    }

    /// Copies the records from `self.next` up to `end`.
    fn copy_up_to(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        end: u32,
    ) -> Result<(), DocumentError> {
        let Some(copy) = self.copy.as_deref_mut() else {
            return Ok(());
        };
        while self.next < end {
            copy_record(document, types, self.next, copy)?;
            self.next += 1;
        }
        Ok(())
    }
}

/// Copies the header tree `head` into `out`, emptied first, as the writer writes it: its schema,
/// its format, its tables, its tables after the objects and the comments that end it; its
/// identity written `id` when given, in its keys only (its first table), added there when it has
/// none.
fn copy_head_tree(head: &SourceTree, id: Option<&str>, out: &mut SourceTree) {
    out.clear();
    out.set_schema(head.schema());
    if let Some(format) = head.format() {
        out.set_format(format);
    }
    let tables = head.head_tables();
    let has_keys = tables
        .first()
        .is_some_and(|table| table.kind() == TableKind::Head);
    if let (Some(id), false) = (id, has_keys) {
        out.begin_head();
        out.push_text(ID_KEY, id);
    }
    for (rank, table) in tables.iter().enumerate() {
        match id {
            Some(id) if rank == 0 && has_keys => copy_keys_with_id(head, table, id, out),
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

/// Fixed (format): the key of the identity of a document in its header, and the key it follows.
const ID_KEY: &str = "id";
const FORMAT_KEY: &str = "format";

/// Copies the keys `table` of the header `head` into `out` with `id` as its identity: the value of
/// its key `id` replaced, or the key added right after `format`, where a header writes it (first
/// without `format`).
fn copy_keys_with_id(head: &SourceTree, table: &Table, id: &str, out: &mut SourceTree) {
    if head.entry(table, ID_KEY).is_some() {
        copy_table_replacing(head, table, (ID_KEY, Replacement::Text(id)), out);
        return;
    }
    copy_table(head, table, out);
    let first = out.entries.len();
    out.push_text(ID_KEY, id);
    let start = first - head.entries(table).len();
    let after = head
        .entries(table)
        .iter()
        .position(|entry| head.key(entry) == FORMAT_KEY)
        .map_or(start, |format| start + format + 1);
    if let Some(entries) = out.entries.get_mut(after..) {
        entries.rotate_right(1);
    }
}

/// Fixed (format): the rank of the dash in the text of an identity, its middle.
const ID_DASH_AT: usize = STABLE_ID_TEXT_BYTES / 2;

/// What holds the text of an identity that a save under another path renews: a part of an
/// object, by its rank there. A name or a comment never does: they say nothing to the engine,
/// and are written as the person wrote them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum IdHolder {
    /// A kept block of the object (`ObjectAux::kept`): its text.
    Kept(u32),
    /// An unknown field of the object: its text.
    Unknown(u32),
    /// A block of the object as its file had it.
    Origin(u32),
    /// A table of the object held by syntax and kept byte for byte: its text.
    Table(u32),
    /// The value of an entry of a table of the object held by syntax.
    Value { table: u32, entry: u32 },
    /// The decoded text of such an entry, when stored apart from its value.
    Decoded { table: u32, entry: u32 },
}

/// The buffer of a document that holds a text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TextBuffer {
    Texts,
    Syntax,
    Origins,
}

/// Where the text of an identity of a document lies: its object, what of it holds the text,
/// and where in that text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct IdPlace {
    at: u32,
    holder: IdHolder,
    offset: u32,
    old: StableId,
}

/// Gives, in place, each identity `renewed` names its new identity in the part `(start, end)` of
/// `text`: the text of an identity has one length, so every range into `text` stays true.
/// `found` is a buffer, emptied first.
fn renumber_in(
    text: &mut String,
    (start, end): (usize, usize),
    renewed: &FastMap<StableId, StableId>,
    found: &mut Vec<(usize, StableId)>,
) {
    found.clear();
    Document::identities_in(
        text.get(start..end).unwrap_or_default(),
        |id| renewed.contains_key(&id),
        |offset, id| {
            found.push((start + offset, id));
            true
        },
    );
    let mut buffer = [0_u8; STABLE_ID_TEXT_BYTES];
    for &(at, old) in found.iter() {
        if let Some(&new) = renewed.get(&old) {
            let new = id_text(new, &mut buffer);
            text.replace_range(at..at + new.len(), new);
        }
    }
}

/// The range of `range` in its buffer.
fn bounds(range: TextRange) -> (usize, usize) {
    let start = range.start as usize;
    (start, start + range.len as usize)
}

/// The range of `span` in its buffer.
fn span_bounds(span: Span32) -> (usize, usize) {
    (span.start as usize, span.end as usize)
}

/// Whether `part` lies inside `whole`, or is empty: the decoded text of a value written without
/// an escape is the inside of its quotes.
fn inside(part: Span32, whole: Span32) -> bool {
    part.is_empty() || (part.start >= whole.start && part.end <= whole.end)
}

impl Document {
    /// Each identity written in `text` that `known` knows, as the format writes one: sixteen
    /// hexadecimal digits, a dash, sixteen more — even glued to other digits or dashes: every
    /// window of that length whose middle byte is a dash is tried, the dashes found by a
    /// vectorised search, nothing allocated (`004-identites-compositions-et-documents.md` A16.15). Its offset and identity go
    /// to `each`, in the order of the text, while it answers `true`; a window that overlaps one
    /// found is passed over. The one reader of the identities a text holds: the renewal of a
    /// save under another path, the detachment of an instance.
    pub(crate) fn identities_in(
        text: &str,
        known: impl Fn(StableId) -> bool,
        mut each: impl FnMut(usize, StableId) -> bool,
    ) {
        let mut free_from = 0;
        for dash in memchr::memchr_iter(b'-', text.as_bytes()) {
            let Some(start) = dash
                .checked_sub(ID_DASH_AT)
                .filter(|&start| start >= free_from)
            else {
                continue;
            };
            let Some(id) = text
                .get(start..start + STABLE_ID_TEXT_BYTES)
                .and_then(|window| StableId::parse(window).ok())
                .filter(|&id| known(id))
            else {
                continue;
            };
            if !each(start, id) {
                return;
            }
            free_from = start + STABLE_ID_TEXT_BYTES;
        }
    }

    /// Gives the document the identity `key` and each of its objects a new identity drawn from
    /// `ids`, the references to its objects following — values, parents, the objects of the
    /// syntax, and the identities written as text: targets of overrides and of variants, blocks
    /// kept, fields unknown, blocks as their file had them; never a name nor a comment. What a
    /// save under another path does to its copy, in its job, where every walk of it belongs: the
    /// open document takes the copy so renewed at the boundary (`take_renewed`), never a walk of
    /// its own. The identities given.
    pub fn renew_identities(&mut self, key: DocumentKey, ids: &mut IdSource) -> Renewed {
        let mut renewed = FastMap::with_capacity_and_hasher(self.records.len(), Default::default());
        for record in self.records.iter().filter(|record| record.has(flag::LIVE)) {
            renewed.insert(record.id, ids.next());
        }
        self.renumber_identities(key, &renewed);
        Renewed {
            key,
            ids: renewed,
            revision: self.revision,
            copy: None,
        }
    }

    /// Gives the identities `renewed` names their new identity everywhere in the document, and
    /// the document the identity `key`: the work of `renew_identities`, in the job.
    fn renumber_identities(&mut self, key: DocumentKey, renewed: &FastMap<StableId, StableId>) {
        let map = |id: StableId| renewed_or_same(renewed, id);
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
        let taken: FastSet<StableId> = renewed.values().copied().collect();
        for loose in &mut self.loose {
            if let Some(after) = loose.after {
                loose.follow(renewed.get(&after).copied(), taken.contains(&after));
            }
        }
        self.syntax.index.clear();
        for (at, object) in self.syntax.objects.iter_mut().enumerate() {
            object.id = map(object.id);
            object.parent = object.parent.map(map);
            self.syntax.index.entry(object.id).or_insert(to_u32(at));
        }
        let mut places = Vec::new();
        for at in 0..to_u32(self.records.len()) {
            self.renumber_object_texts(at, renewed, &mut places);
        }
        let mut found = Vec::new();
        for loose in &self.loose {
            renumber_in(
                &mut self.texts,
                bounds(loose.block.text),
                renewed,
                &mut found,
            );
        }
        let SourceTree {
            text,
            entries,
            tables,
            ..
        } = &mut self.head;
        for entry in entries.iter() {
            renumber_in(text, span_bounds(entry.value), renewed, &mut found);
            if !inside(entry.decoded, entry.value) {
                renumber_in(text, span_bounds(entry.decoded), renewed, &mut found);
            }
        }
        for table in tables.iter().filter(|table| table.kind == TableKind::Kept) {
            renumber_in(text, span_bounds(table.name), renewed, &mut found);
        }
        self.refer_all();
        let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
        let id = id_text(key.0, &mut text);
        let mut head = SourceTree::new();
        copy_head_tree(&self.head, Some(id), &mut head);
        self.head = head;
    }

    /// Gives the identities `renewed` names their new identity in the texts of the record
    /// `at`, found there by one search; `places` is a buffer.
    fn renumber_object_texts(
        &mut self,
        at: u32,
        renewed: &FastMap<StableId, StableId>,
        places: &mut Vec<IdPlace>,
    ) {
        places.clear();
        self.id_places(at, renewed, places);
        for place in places.iter() {
            self.renumber_at(place, renewed);
        }
    }

    /// Takes the copy a save under another path renewed (`renew_identities`), at the boundary:
    /// the copy becomes the document — its objects, their values, texts, indexes and references
    /// already renewed by the job — and only the objects changed, made or removed since the copy
    /// are taken again from the document as it is now, their references renewed on the way. The
    /// state of the session stays the document's: its revision, its free places, its first
    /// root, its buffers, and the place of each object in the hierarchy around those taken
    /// again. The work is that of the objects changed since the copy and of their neighbours
    /// and ancestors, whatever the size of the document: no index built again, no walk of every
    /// value, no search of every text. The places changed are those the document noted since
    /// the save began (`restart_watch`); without that note, they are found by their revision.
    ///
    /// Nothing is freed here: the document replaced comes back whole, for the caller to drop
    /// off the thread of the frame (`Take::Taken`). Refused, the copy given back the same way,
    /// when the content of the document was replaced whole since the copy (`Take::Replaced`:
    /// read again, cleared); nothing done when the copy was already taken. When taking again
    /// the objects changed fails, the document is as it was and the copy comes back the same
    /// way (`Take::Failed`).
    pub(crate) fn take_renewed(&mut self, renewed: &mut Renewed, types: &FrozenTypes) -> Take {
        let Some(copy) = renewed.copy.take() else {
            return Take::Nothing;
        };
        if copy.generation != self.generation {
            return Take::Replaced(copy);
        }
        // The box of the copy holds the old document from now: nothing allocated nor freed.
        let mut old = copy;
        core::mem::swap(self, &mut *old);
        self.revision = old.revision;
        self.compact_dead_factor = old.compact_dead_factor;
        self.exchange_session(&mut old);
        let mut changed = core::mem::take(&mut old.watch.places);
        let noted = old.watch.from.is_some_and(|from| from <= renewed.revision);
        if !noted {
            // No note from the copy on: every record is read for its revision.
            changed.clear();
            for (at, record) in (0_u32..).zip(&old.records) {
                self.step();
                if record.revision >= renewed.revision {
                    changed.push(at);
                }
            }
        }
        changed.sort_unstable();
        changed.dedup();
        // The places made since the copy, free until taken again below.
        for at in self.records.len()..old.records.len() {
            if let Some(&record) = old.records.get(at) {
                self.records.push(ObjectRecord {
                    flags: 0,
                    links: (0, 0),
                    aux: NONE,
                    name: TextRange::default(),
                    order: TextRange::default(),
                    ..record
                });
            }
        }
        // Their neighbours and their ancestors, before and after: what their moves changed.
        let mut kin = core::mem::take(&mut self.work.kin);
        let mut climbed = core::mem::take(&mut self.work.climbed);
        kin.clear();
        for &at in &changed {
            self.kin_of(at, &mut kin, &mut climbed);
            old.kin_of(at, &mut kin, &mut climbed);
        }
        // Only the bits set are cleared: the set keeps its room, cleared at the cost of what was
        // climbed. A record twice in `kin` is set twice to the same hierarchy below: no sort.
        for &at in &kin {
            climbed.remove(at as usize);
        }
        self.first_root = old.first_root;
        let mut places = core::mem::take(&mut self.work.id_places);
        let mut removed = RemovedRows::default();
        let taken_again = self.take_again(
            &old,
            types,
            &renewed.ids,
            &changed,
            (&mut places, &mut removed),
        );
        self.work.id_places = places;
        if let Err(error) = taken_again {
            // The copy holds a part of the changes: the open document goes back in place as it
            // was — its notes, its free places, its buffers —, the copy comes back whole, with
            // the values it gave up. A list found by revision was never a note: none goes back.
            if !noted {
                changed.clear();
            }
            old.watch.places = changed;
            self.work.kin = kin;
            self.work.climbed = climbed;
            self.exchange_session(&mut old);
            core::mem::swap(self, &mut *old);
            return Take::Failed(error, Released::parts(old, removed));
        }
        for &at in &kin {
            self.step();
            if let (Some(record), Some(now)) = (
                self.records.get_mut(at as usize),
                old.records.get(at as usize),
            ) {
                record.parent = now.parent;
                record.first_child = now.first_child;
                record.next_sibling = now.next_sibling;
                record.prev_sibling = now.prev_sibling;
                record.descendants = now.descendants;
                record.generation = now.generation;
            }
        }
        // The buffers keep their room for the next save watched.
        changed.clear();
        self.watch.places = changed;
        self.work.kin = kin;
        self.work.climbed = climbed;
        self.compact_if_wasteful();
        Take::Taken(Released::parts(old, removed))
    }

    /// Exchanges with `other` what stays with the session through a take: its free places and
    /// its buffers (and, in the tests, its count of steps). Called on the way in and, a take
    /// failed, on the way back.
    fn exchange_session(&mut self, other: &mut Self) {
        core::mem::swap(&mut self.free, &mut other.free);
        core::mem::swap(&mut self.work, &mut other.work);
        #[cfg(test)]
        core::mem::swap(&mut self.steps, &mut other.steps);
    }

    /// Takes again from `old` the objects of the places `changed`, their identities renewed by
    /// `renewed`: every place emptied first, then filled — an object taken again at a place where
    /// the copy held another object of the document (a subtree removed and given back swaps
    /// their places) never meets that one still in the index; the blocks the copy kept as read
    /// for a place emptied are dead room from then (`MigratedOrigins::note_left`). The part of
    /// `take_renewed` that may fail; `places` is a buffer, `removed` takes the values of the copy
    /// that the objects taken again replace.
    fn take_again(
        &mut self,
        old: &Document,
        types: &FrozenTypes,
        renewed: &FastMap<StableId, StableId>,
        changed: &[u32],
        (places, removed): (&mut Vec<IdPlace>, &mut RemovedRows),
    ) -> Result<(), DocumentError> {
        for &at in changed {
            self.step();
            if let Some(record) = self.records.get(at as usize).copied()
                && record.has(flag::LIVE)
            {
                if record.revision == AS_READ {
                    self.origins.note_left(at);
                }
                // The values of the copy go to `removed`, never dropped in the frame.
                for link in self.links_of(&record) {
                    removed.prepare(link.key, types)?;
                }
                self.drop_components(at, Some(removed))?;
                self.drop_record_room(at);
            }
        }
        for &at in changed {
            let Some(record) = copied_record(old, types, at, self, Some(renewed))? else {
                continue;
            };
            if let Some(slot) = self.records.get_mut(at as usize) {
                *slot = record;
            }
            if !record.has(flag::LIVE) {
                continue;
            }
            self.index.entry(record.id).or_insert(at);
            self.hold_source_key(at);
            for index in record.links.0..record.links.1 {
                if let Some(&link) = self.links.get(index as usize) {
                    self.refer(at, link.key, link.row);
                }
            }
            self.renumber_object_texts(at, renewed, places);
        }
        Ok(())
    }

    /// Adds to `out` the record `at`, its siblings before and after, the first child of its
    /// parent (which points back to the last), and its ancestors: the records whose place in
    /// the hierarchy a move, a making or a removal of `at` changes. The climb stops at an
    /// ancestor already climbed (`climbed`, a bit per record): the ones above it are in `out`.
    /// An ancestor reached in this document by another parent than in the other one has
    /// changed, and is climbed from in both on its own.
    fn kin_of(&self, at: u32, out: &mut Vec<u32>, climbed: &mut BitSet) {
        let Some(record) = self.records.get(at as usize) else {
            return;
        };
        out.push(at);
        out.extend(
            [
                record.prev_sibling,
                record.next_sibling,
                self.first_child_of(record.parent),
            ]
            .into_iter()
            .filter(|&kin| kin != NONE),
        );
        // A parent per level, as many levels as records at most: a cycle cannot hold it. The
        // record itself is always climbed from: it changed, its parents may differ here.
        let mut climbing = record.parent;
        for _ in 0..self.records.len() {
            let Some(here) = self.records.get(climbing as usize) else {
                break;
            };
            if !climbed.insert(climbing as usize) {
                break;
            }
            out.push(climbing);
            climbing = here.parent;
        }
    }

    /// Notes from now the places of the objects a change reaches, until the copy of the save
    /// is taken or the save ends (`stop_watch`): what a save under another path that the
    /// session follows takes again from the document at its end. Started anew: no other
    /// such save is under way (`begin_save` refuses one).
    pub(crate) fn restart_watch(&mut self) {
        self.watch.from = Some(self.revision);
        self.watch.places.clear();
    }

    /// Notes no more: the save under another path that the session followed ended without its
    /// copy taken (refused, dropped).
    pub(crate) fn stop_watch(&mut self) {
        self.watch.from = None;
        self.watch.places.clear();
    }

    /// Each part of the record `at` that may hold the text of an identity, with its buffer and
    /// its range there: its kept blocks, its unknown fields, its tables kept and the values of
    /// its tables held by syntax, its blocks as their file had them. Never its name nor its
    /// comments.
    fn each_holder(&self, at: u32, mut each: impl FnMut(IdHolder, TextBuffer, (usize, usize))) {
        let Some(record) = self.records.get(at as usize) else {
            return;
        };
        if let Some(aux) = self.aux_of(record) {
            for (rank, entry) in (0_u32..).zip(slice(&self.kept, aux.kept)) {
                each(IdHolder::Kept(rank), TextBuffer::Texts, bounds(entry.text));
            }
            for (rank, entry) in (0_u32..).zip(slice(&self.unknown, aux.unknown)) {
                each(
                    IdHolder::Unknown(rank),
                    TextBuffer::Texts,
                    bounds(entry.text),
                );
            }
            let syntax = &self.syntax;
            if let Some(object) = syntax.objects().get(aux.syntax as usize) {
                for (table_rank, table) in (0_u32..).zip(syntax.tables(object)) {
                    if table.kind == TableKind::Kept {
                        let holder = IdHolder::Table(table_rank);
                        each(holder, TextBuffer::Syntax, span_bounds(table.name));
                    }
                    for (entry_rank, entry) in (0_u32..).zip(syntax.entries(table)) {
                        let (table, entry_at) = (table_rank, entry_rank);
                        let value = IdHolder::Value {
                            table,
                            entry: entry_at,
                        };
                        each(value, TextBuffer::Syntax, span_bounds(entry.value));
                        if !inside(entry.decoded, entry.value) {
                            let decoded = IdHolder::Decoded {
                                table,
                                entry: entry_at,
                            };
                            each(decoded, TextBuffer::Syntax, span_bounds(entry.decoded));
                        }
                    }
                }
            }
        }
        for (rank, origin) in (0_u32..).zip(self.origins.of_record(at)) {
            let (start, end) = origin.text;
            each(
                IdHolder::Origin(rank),
                TextBuffer::Origins,
                (start as usize, end as usize),
            );
        }
    }

    /// The buffer and the range of `holder` of the record `at`, when it still has it.
    fn holder_bounds(&self, at: u32, holder: IdHolder) -> Option<(TextBuffer, (usize, usize))> {
        let record = self.records.get(at as usize)?;
        let syntax = &self.syntax;
        let table_of = |table: u32| {
            let object = syntax.objects().get(self.aux_of(record)?.syntax as usize)?;
            syntax.tables(object).get(table as usize)
        };
        Some(match holder {
            IdHolder::Kept(rank) => {
                let entry = slice(&self.kept, self.aux_of(record)?.kept).get(rank as usize)?;
                (TextBuffer::Texts, bounds(entry.text))
            }
            IdHolder::Unknown(rank) => {
                let aux = self.aux_of(record)?;
                let entry = slice(&self.unknown, aux.unknown).get(rank as usize)?;
                (TextBuffer::Texts, bounds(entry.text))
            }
            IdHolder::Origin(rank) => {
                let (start, end) = self.origins.of_record(at).get(rank as usize)?.text;
                (TextBuffer::Origins, (start as usize, end as usize))
            }
            IdHolder::Table(table) => (TextBuffer::Syntax, span_bounds(table_of(table)?.name)),
            IdHolder::Value { table, entry } => {
                let entry = syntax.entries(table_of(table)?).get(entry as usize)?;
                (TextBuffer::Syntax, span_bounds(entry.value))
            }
            IdHolder::Decoded { table, entry } => {
                let entry = syntax.entries(table_of(table)?).get(entry as usize)?;
                (TextBuffer::Syntax, span_bounds(entry.decoded))
            }
        })
    }

    fn buffer(&self, buffer: TextBuffer) -> &str {
        match buffer {
            TextBuffer::Texts => &self.texts,
            TextBuffer::Syntax => &self.syntax.text,
            TextBuffer::Origins => &self.origins.texts,
        }
    }

    fn buffer_mut(&mut self, buffer: TextBuffer) -> &mut String {
        match buffer {
            TextBuffer::Texts => &mut self.texts,
            TextBuffer::Syntax => &mut self.syntax.text,
            TextBuffer::Origins => &mut self.origins.texts,
        }
    }

    /// Adds to `out` where each identity `renewed` names lies in the texts of the record `at`.
    fn id_places(&self, at: u32, renewed: &FastMap<StableId, StableId>, out: &mut Vec<IdPlace>) {
        if !self
            .records
            .get(at as usize)
            .is_some_and(|record| record.has(flag::LIVE))
        {
            return;
        }
        self.step();
        self.each_holder(at, |holder, buffer, (start, end)| {
            Self::identities_in(
                self.buffer(buffer).get(start..end).unwrap_or_default(),
                |id| renewed.contains_key(&id),
                |offset, old| {
                    out.push(IdPlace {
                        at,
                        holder,
                        offset: to_u32(offset),
                        old,
                    });
                    true
                },
            );
        });
    }

    /// Writes the new identity of `place` in its place; whether the old one was still there.
    fn renumber_at(&mut self, place: &IdPlace, renewed: &FastMap<StableId, StableId>) -> bool {
        let Some(&new) = renewed.get(&place.old) else {
            return false;
        };
        let Some((buffer, (start, end))) = self.holder_bounds(place.at, place.holder) else {
            return false;
        };
        let from = start + place.offset as usize;
        let to = from + STABLE_ID_TEXT_BYTES;
        let mut old = [0_u8; STABLE_ID_TEXT_BYTES];
        let old = id_text(place.old, &mut old);
        let text = self.buffer_mut(buffer);
        if to > end || text.get(from..to) != Some(old) {
            return false;
        }
        let mut written = [0_u8; STABLE_ID_TEXT_BYTES];
        text.replace_range(from..to, id_text(new, &mut written));
        true
    }

    /// Puts `read` (a document read again from its file, or from a kept copy) in the place of
    /// this one, at the boundary: its revision follows this one's, so that what was said of
    /// the revisions before stays true, and the bound of its compaction stays, as its buffers.
    /// The new revision, and the document replaced, whole: nothing of it is freed here, for
    /// the caller to drop it off the thread of the frame.
    pub fn replace_with(&mut self, read: Document) -> (Revision, Box<Document>) {
        let mut old = Box::new(core::mem::replace(self, read));
        self.revision = old.revision;
        self.compact_dead_factor = old.compact_dead_factor;
        self.generation = fresh_generation();
        core::mem::swap(&mut self.work, &mut old.work);
        // What the buffers know of the types goes with the document replaced: a reading may
        // come with other types (a module reloaded), as `clear` says.
        core::mem::swap(&mut self.work.copies, &mut old.work.copies);
        core::mem::swap(&mut self.work.columns, &mut old.work.columns);
        (self.advance_revision(), old)
    }

    /// Reserves the buffers the end of a save under another path that the session follows
    /// takes (`take_renewed`): a bit for each record for the ancestors climbed, a place for each
    /// record among the neighbours; at the start of the save, never at its end, in a frame.
    pub(crate) fn reserve_for_take(&mut self) {
        let records = self.records.len();
        if self.work.climbed.capacity() < records {
            self.work.climbed = BitSet::with_capacity(records.saturating_mul(RESERVE_GROWTH));
        }
        let most = records.saturating_mul(KIN_PER_RECORD);
        self.work
            .kin
            .reserve(most.saturating_sub(self.work.kin.len()));
    }

    /// Keeps the buffers of the end of the save under way as long as the records, an object
    /// being made while it is noted (`place_record`): the end never allocates them.
    pub(crate) fn reserve_for_a_record_made(&mut self) {
        if self.watch.is_on()
            && (self.work.climbed.capacity() < self.records.len()
                || self.work.kin.capacity() < self.records.len().saturating_mul(KIN_PER_RECORD))
        {
            self.reserve_for_take();
        }
    }

    /// Forgets the blocks as their file had them of the objects removed or touched since the
    /// reading: what a save does once written (`SavedState::record`). Their room was counted
    /// dead when they left the reading (`MigratedOrigins::note_left`) — the writer already
    /// passes over them, their record no longer as read —; the arena is built again, whole,
    /// only when its dead room passes the factor of compaction, as the texts of the document
    /// are: nothing walked otherwise, a cost that follows what changed, not what was migrated.
    pub(crate) fn purge_origins(&mut self) -> Option<String> {
        let factor = usize::try_from(self.compact_dead_factor).unwrap_or(usize::MAX);
        if !self.origins.wasteful(factor) {
            return None;
        }
        let records = &self.records;
        self.steps_of(self.origins.origins.len());
        Some(self.origins.rebuild(|at| {
            records
                .get(at as usize)
                .is_some_and(|record| record.has(flag::LIVE) && record.revision == AS_READ)
        }))
    }
}

/// The identities a save under another path gave: that of the document, and the new identity of
/// each of its objects, by the old; and, once its job wrote it, the copy so renewed, which the
/// open document takes at the boundary (`Document::take_renewed`).
pub struct Renewed {
    /// The identity of the copy.
    pub key: DocumentKey,
    ids: FastMap<StableId, StableId>,
    /// The revision of the document the copy was taken at: an object changed since carries
    /// that revision or a later one.
    revision: u64,
    /// The copy, renewed; `None` before its job hands it over, and once taken.
    copy: Option<Box<Document>>,
}

/// A document emptied for the copy of a next save to fill (`SaveSnapshot::begin_in`): its
/// buffers keep their room. Emptying it frees its values: done by `emptied`, off the thread of
/// the frame.
pub struct SnapshotRoom(Box<Document>);

impl SnapshotRoom {
    /// Empties `document` (`Document::clear`), keeping the room of its buffers: in a job.
    pub fn emptied(mut document: Box<Document>) -> Self {
        document.clear();
        Self(document)
    }
}

impl core::fmt::Debug for SnapshotRoom {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("SnapshotRoom")
    }
}

/// What the session no longer needs, whole — the document a followed copy replaced, a copy not
/// taken, the document a reload replaced, the values of a copy that objects taken again
/// replaced, the identities a renewal gave, an arena of blocks built again, what a save given
/// up leaves —: the host drops it off the thread of the frame, in a job of the service family,
/// so that its buffers are never freed in a frame; or empties its document there as the room
/// of the next copy (`into_room`, `begin_save_in`).
#[derive(Default)]
pub struct Released {
    document: Option<Box<Document>>,
    renewed: Option<Renewed>,
    removed: RemovedRows,
    arena: String,
    rest: Option<Box<dyn Send>>,
}

impl Released {
    /// `document`, and the identities `renewed` gave, released together.
    pub(crate) fn of(document: Box<Document>, renewed: Option<Renewed>) -> Self {
        Self {
            document: Some(document),
            renewed,
            ..Self::default()
        }
    }

    /// `document`, and the values `removed` holds.
    pub(crate) fn parts(document: Box<Document>, removed: RemovedRows) -> Self {
        Self {
            document: Some(document),
            removed,
            ..Self::default()
        }
    }

    /// The same, with the identities `renewed` gave.
    pub(crate) fn with_renewed(mut self, renewed: Renewed) -> Self {
        self.renewed = Some(renewed);
        self
    }

    /// The same, with the old arena of the blocks as read, built again (`purge_origins`).
    pub(crate) fn with_arena(mut self, arena: String) -> Self {
        self.arena = arena;
        self
    }

    /// The same, with what else is to drop: a save given up (`SaveRun::abandon`).
    pub(crate) fn with_rest(mut self, rest: Box<dyn Send>) -> Self {
        self.rest = Some(rest);
        self
    }

    /// The document, for the job that drops it; the rest is dropped there.
    pub fn into_document(self) -> Option<Document> {
        self.document.map(|document| *document)
    }

    /// The document emptied, its buffers kept, as the room the copy of a next save fills
    /// (`begin_save_in`): the emptying, and the drop of the rest, free their values, so it runs
    /// in the job.
    pub fn into_room(self) -> Option<SnapshotRoom> {
        self.document.map(SnapshotRoom::emptied)
    }
}

impl core::fmt::Debug for Released {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Released")
            .field("document", &self.document.is_some())
            .field("renewed", &self.renewed.is_some())
            .field("removed", &self.removed.columns.iter().flatten().count())
            .field("arena", &self.arena.capacity())
            .finish_non_exhaustive()
    }
}

/// The values the objects taken again at the end of a save replace in the copy, moved here by
/// type (`DetachedColumn::swap_remove_into`), never dropped in the frame: they leave with the
/// `Released` of the save.
#[derive(Default)]
pub(crate) struct RemovedRows {
    columns: Vec<Option<Box<dyn DetachedColumn>>>,
}

impl RemovedRows {
    /// Makes the column of the type `key` ready, from the frozen `types`.
    fn prepare(&mut self, key: ComponentKey, types: &FrozenTypes) -> Result<(), DocumentError> {
        let index = usize::from(key.raw());
        if self.columns.len() <= index {
            self.columns.resize_with(index + 1, || None);
        }
        if let Some(slot) = self.columns.get_mut(index)
            && slot.is_none()
        {
            *slot = Some(types.decl(key).map_err(DocumentError::Ecs)?.detached());
        }
        Ok(())
    }

    /// The column of the type `key`, once made ready.
    pub(crate) fn column(&mut self, key: ComponentKey) -> Option<&mut dyn DetachedColumn> {
        self.columns
            .get_mut(usize::from(key.raw()))
            .and_then(Option::as_mut)
            .map(|column| &mut **column as &mut dyn DetachedColumn)
    }
}

/// What `Document::take_renewed` did.
pub(crate) enum Take {
    /// The copy is the document now: the document it replaced, whole, and the values of the
    /// copy the objects taken again replaced, to drop off the thread of the frame.
    Taken(Released),
    /// The content of the document was replaced whole since the copy (read again, cleared):
    /// nothing taken; the copy, to drop off the thread of the frame.
    Replaced(Box<Document>),
    /// The copy was already taken, or never handed over.
    Nothing,
    /// Taking the objects changed since the copy failed: the open document is as it was, the
    /// copy — part taken — comes back whole, to drop off the thread of the frame.
    Failed(DocumentError, Released),
}

impl Renewed {
    /// The new identity of the object `id`, when the copy held it.
    pub fn of(&self, id: StableId) -> Option<StableId> {
        self.ids.get(&id).copied()
    }

    /// Hands over the copy these identities renewed, for the open document to take.
    pub(crate) fn keep_copy(&mut self, copy: Box<Document>) {
        self.copy = Some(copy);
    }
}

impl core::fmt::Debug for Renewed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Renewed")
            .field("key", &self.key)
            .field("objects", &self.ids.len())
            .field("revision", &self.revision)
            .field("copy", &self.copy.is_some())
            .finish()
    }
}

/// The places of the objects changed since a revision, each once: a change notes the place of
/// an object whose revision was before it (`note`). Kept only while a save under another path
/// that the session follows is under way (`Document::restart_watch`): otherwise a change costs
/// one test.
#[derive(Debug, Default)]
pub(crate) struct ChangeWatch {
    from: Option<u64>,
    places: Vec<u32>,
}

/// Fixed (structure): how much the bits of the climbed ancestors are reserved past the records,
/// each time they fall short: doubling, so that the objects made during a save, however many,
/// make the set grow a number of times that is a logarithm of their count — the whole cost of
/// the growth stays linear, as a `Vec` grows.
const RESERVE_GROWTH: usize = 2;

/// Fixed (structure): the most places the neighbours of the end of a save take per record:
/// for each record changed, in each of the two versions, itself, its two siblings and the first
/// child of its parent (eight), and each record climbed once as an ancestor (one).
const KIN_PER_RECORD: usize = 9;

impl ChangeWatch {
    /// Whether the changes are noted.
    pub(crate) fn is_on(&self) -> bool {
        self.from.is_some()
    }

    /// The object at `at`, of the revision `before`, changes.
    #[inline]
    pub(crate) fn note(&mut self, at: u32, before: u64) {
        if self.from.is_some_and(|from| before < from) {
            self.places.push(at);
        }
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
/// file had it (`scene.save.migrate = touched`, docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.18): the writer writes
/// it again while its object is not touched since the reading. One arena of text and one list
/// sorted by object, beside the texts of the document: none of its ranges moves when the
/// document compacts. The room of an object removed or touched is counted dead when it leaves
/// the reading (`note_left`); after a save, the arena is built again, without them, only when
/// its dead room passes the factor of compaction, as the texts of the document are. A document
/// at the version of its code keeps nothing here.
#[derive(Clone, Debug, Default)]
pub(crate) struct MigratedOrigins {
    origins: Vec<Origin>,
    texts: String,
    /// The bytes of `texts` no origin holds any more.
    dead: usize,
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

    /// Keeps the blocks `from` keeps, of records that follow these: its record 0 is `first` here.
    pub(crate) fn absorb(&mut self, from: &Self, first: u32) {
        for origin in &from.origins {
            self.keep(
                first.saturating_add(origin.at),
                (origin.key, origin.version),
                from.text(origin),
            );
        }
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

    /// Notes that the record `at` left the reading (touched, removed): its blocks, if it has
    /// any, are dead room from now, counted at once — one search of the sorted list, nothing
    /// kept to walk at the purge.
    pub(crate) fn note_left(&mut self, at: u32) {
        self.dead += self
            .of_record(at)
            .iter()
            .map(|origin| (origin.text.1 - origin.text.0) as usize)
            .sum::<usize>();
    }

    /// Whether the arena passes `factor` times its live room
    /// (`scene.documents.compact_dead_factor`).
    fn wasteful(&self, factor: usize) -> bool {
        let length = self.texts.len();
        self.dead > 0 && length > length.saturating_sub(self.dead).saturating_mul(factor)
    }

    /// Keeps only those of the records `keep` says, and builds the arena again.
    /// The old arena comes back, for the caller to drop off the thread of the frame.
    fn rebuild(&mut self, keep: impl Fn(u32) -> bool) -> String {
        self.origins.retain(|origin| keep(origin.at));
        let live = self.texts.len().saturating_sub(self.dead);
        let old = core::mem::replace(&mut self.texts, String::with_capacity(live));
        // Already sorted: each goes at the end.
        for origin in &mut self.origins {
            let start = to_u32(self.texts.len());
            self.texts.push_str(
                old.get(origin.text.0 as usize..origin.text.1 as usize)
                    .unwrap_or_default(),
            );
            origin.text = (start, to_u32(self.texts.len()));
        }
        self.dead = 0;
        old
    }

    pub(crate) fn clear(&mut self) {
        self.origins.clear();
        self.texts.clear();
        self.dead = 0;
    }
}

/// Copies the record `at` of `from` to the end of the records of `to`, at the same place: a free
/// slot stays free, a live object takes its texts, its values and its auxiliary record. A place
/// free at the moment of the save is still free here: an edit that makes an object copies its
/// page first (`SaveSnapshot::before_insert`).
fn copy_record(
    from: &Document,
    types: &FrozenTypes,
    at: u32,
    to: &mut Document,
) -> Result<(), DocumentError> {
    let Some(record) = copied_record(from, types, at, to, None)? else {
        return Ok(());
    };
    let live = record.has(flag::LIVE);
    if live {
        to.index.entry(record.id).or_insert(at);
    }
    to.records.push(record);
    Ok(())
}

/// The new identity `renewed` gives `id`, or `id` itself when it gives none.
fn renewed_or_same(renewed: &FastMap<StableId, StableId>, id: StableId) -> StableId {
    renewed.get(&id).copied().unwrap_or(id)
}

/// The record `at` of `from` for `to`: a free slot as it is, emptied; a live object with its
/// texts, its values and its auxiliary record copied into `to`, its identity and the identities
/// it names given by `renewed` when it is given (the references of its values now; the texts,
/// the caller's). The caller puts the record in its place and in the index; `None` when `from`
/// has no record `at`.
fn copied_record(
    from: &Document,
    types: &FrozenTypes,
    at: u32,
    to: &mut Document,
    renewed: Option<&FastMap<StableId, StableId>>,
) -> Result<Option<ObjectRecord>, DocumentError> {
    let Some(&record) = from.records.get(at as usize) else {
        return Ok(None);
    };
    let map = |id: StableId| renewed.map_or(id, |renewed| renewed_or_same(renewed, id));
    let mut copy = record;
    copy.flags &= !flag::SHARED;
    copy.links = (0, 0);
    copy.aux = NONE;
    copy.name = TextRange::default();
    copy.order = TextRange::default();
    if !record.has(flag::LIVE) {
        copy.flags &= !flag::LIVE;
        return Ok(Some(copy));
    }
    copy.id = map(record.id);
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
            from.references
                .renumber_mapped(value, holds, &mut to.references, map);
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
            Some(object) => {
                let at = copy_object(&from.syntax, object, copy.id, &[], &mut to.syntax);
                // An object taken again stands for its identity, not the one it replaces, and
                // names its parent by the renewed identity, as the copy does.
                if renewed.is_some() {
                    to.syntax.index.insert(copy.id, at);
                    if let Some(node) = to.syntax.objects.get_mut(at as usize) {
                        node.parent = node.parent.map(map);
                    }
                }
                at
            }
            None => NONE,
        };
        let source_key = aux
            .source_key
            .map(|range| moved(texts, range, &mut to.texts));
        to.aux.push(ObjectAux {
            owner: at,
            syntax,
            written_parent: aux.written_parent.map(map),
            kept,
            unknown,
            comments,
            source_key,
        });
    }
    // The copy shares no text between objects: it can hold more than the document it is of. Its
    // texts are not compacted here: the record copied, not in it yet, holds ranges of them.
    range_after(to.texts.len(), 0).ok_or(DocumentError::TextsFull)?;
    Ok(Some(copy))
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
    /// save: none is kept for nothing, the arena built again once its dead room passes the
    /// factor of compaction, not at each object.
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
        document.advance_revision();
        document.touch(1);
        let length = document.origins.texts.len();
        document.purge_origins();
        assert!(document.origins.of(0, key).is_some());
        // Half the arena dead: under the factor of compaction (2), nothing is copied; the
        // writer passes over the block of an object no longer as read.
        assert_eq!(document.origins.texts.len(), length);
        assert_eq!(document.origins.dead * 2, length);
        document.touch(0);
        let first = document.records.get_mut(0).ok_or("the first")?;
        first.flags &= !flag::LIVE;
        document.purge_origins();
        assert!(document.origins.is_empty());
        assert!(document.origins.texts.is_empty());
        Ok(())
    }

    /// The room of an object that leaves the reading is counted when it leaves, by one search:
    /// the purge at the end of a save walks no block the reading migrated while the dead room
    /// stays under the factor of compaction.
    #[test]
    fn the_purge_walks_nothing_the_reading_migrated() -> Outcome {
        let mut document = opened(TWO)?;
        let key = document.links.first().ok_or("a value")?.key;
        for at in 0..2 {
            for _ in 0..500 {
                document
                    .origins
                    .keep(at, (key, 0), "[object.\"test.thing@0\"]\n");
            }
        }
        document.advance_revision();
        document.touch(1);
        assert_eq!(document.origins.dead * 2, document.origins.texts.len());
        let before = document.steps.get();
        document.purge_origins();
        assert_eq!(document.steps.get(), before);
        Ok(())
    }

    /// A reload keeps the bound of the compaction of the document it replaces, as its revision.
    #[test]
    fn a_reload_keeps_the_bound_of_compaction() -> Outcome {
        let mut document = opened(TWO)?;
        document.compact_dead_factor = 7;
        let revision = document.revision();
        let (after, _) = document.replace_with(opened(TWO)?);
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

    /// A header without an identity takes one, right after its format; a header without keys
    /// (a document made in memory) takes a table of keys for it.
    #[test]
    fn a_header_without_identity_takes_one() -> Outcome {
        let id = "0bb0bb0bb0bb0bb0-0000000000000002";
        let mut head = SourceTree::new();
        SyntaxReader::new().read("format = \"t3dd.scene.v1\"\nshards = 16\n", &mut head)?;
        let mut copy = SourceTree::new();
        let mut written = String::new();
        for (head, expected) in [
            (
                head,
                "format = \"t3dd.scene.v1\"\nid = \"0bb0bb0bb0bb0bb0-0000000000000002\"\nshards = 16\n",
            ),
            (
                SourceTree::new(),
                "id = \"0bb0bb0bb0bb0bb0-0000000000000002\"\n",
            ),
        ] {
            copy_head_tree(&head, Some(id), &mut copy);
            written.clear();
            TreeWriter::new().write_head(&copy, &mut written);
            assert_eq!(written, expected);
        }
        Ok(())
    }

    /// A followed save under another path, begun on `document`, its copy whole and renewed, the
    /// copy handed over: what the job gives the boundary.
    fn followed_copy(
        document: &mut Document,
        state: &mut crate::save::SavedState,
        types: &FrozenTypes,
        seed: u64,
    ) -> Outcome<Renewed> {
        use t3dd_base::SessionSeed;
        use t3dd_command::persist::{StoragePath, StorageRoot};

        use crate::save::{SaveAs, SaveBegin, SaveOptions, begin_save};

        let path =
            StoragePath::new(StorageRoot::Project, "scenes/copy.scene.toml").ok_or("a path")?;
        let mut ids = IdSource::new(SessionSeed(seed), 1)?;
        let options = SaveOptions {
            overwrite: false,
            save_as: Some(SaveAs {
                path,
                key: DocumentKey(ids.next()),
                ids: ids.split(64),
                switch: true,
            }),
        };
        let SaveBegin::Begun(mut run) =
            begin_save(document, state, options, &SceneSaveSettings::default())?
        else {
            return Err("a save under another path is begun".into());
        };
        let snapshot = run.snapshot_mut();
        snapshot.copy_rest(document, types)?;
        let mut copy = snapshot.finish().ok_or("the copy")?;
        let mut renewed = copy.renew_identities(DocumentKey(ids.next()), &mut ids);
        renewed.keep_copy(copy);
        Ok(renewed)
    }

    /// An object held by syntax (a key the record does not say) and taken again at the
    /// boundary names its parent by the renewed identity, as the copy does: never the old one.
    #[test]
    fn an_object_held_by_syntax_taken_again_names_its_renewed_parent() -> Outcome {
        let types = things()?;
        let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\n\
            id = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[[object]]\n\
            id = \"1f2c4a1b7e3d5f60-0000000000000002\"\n\
            parent = \"1f2c4a1b7e3d5f60-0000000000000001\"\ncustom = \"kept\"\n";
        let mut document = opened(text)?;
        let parent = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1);
        let child = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 2);
        let syntax_parent = |document: &Document, id: StableId| {
            let slot = document.find(id)?;
            let record = document.records.get(slot.raw().index() as usize)?;
            let aux = document.aux_of(record)?;
            document.syntax.objects().get(aux.syntax as usize)?.parent()
        };
        assert_eq!(
            syntax_parent(&document, child),
            Some(parent),
            "held by syntax"
        );
        let mut state = crate::save::SavedState::default();
        let mut renewed = followed_copy(&mut document, &mut state, &types, 7)?;
        let slot = document.find(child).ok_or("the child")?;
        document.set_name(slot, Some("changed"))?;
        let taken = document.take_renewed(&mut renewed, &types);
        assert!(matches!(taken, Take::Taken(_)));
        let (new_parent, new_child) = (
            renewed.of(parent).ok_or("the parent renewed")?,
            renewed.of(child).ok_or("the child renewed")?,
        );
        assert_eq!(syntax_parent(&document, new_child), Some(new_parent));
        Ok(())
    }

    /// The buffers of the end of a followed save are reserved at its start, never at its end
    /// in a frame — a bit and a place for each record —, and a reload keeps them with the other
    /// buffers of the document.
    #[test]
    fn the_buffers_of_the_take_are_reserved_at_the_start() -> Outcome {
        let types = things()?;
        let mut document = opened(TWO)?;
        assert_eq!(document.work.climbed.capacity(), 0);
        let mut state = crate::save::SavedState::default();
        let _renewed = followed_copy(&mut document, &mut state, &types, 13)?;
        let records = document.records.len();
        assert!(document.work.climbed.capacity() >= records);
        assert!(document.work.kin.capacity() >= records);
        let (climbed, kin) = (
            document.work.climbed.capacity(),
            document.work.kin.capacity(),
        );
        document.replace_with(opened(TWO)?);
        assert_eq!(document.work.climbed.capacity(), climbed);
        assert_eq!(document.work.kin.capacity(), kin);
        Ok(())
    }

    /// Taking again the objects changed since the copy may fail (a value that no longer reads):
    /// the open document is then as it was — its identities, its changes, its note of the
    /// changes, its buffers —, and the copy comes back whole, nothing freed in the frame.
    #[test]
    fn a_take_that_fails_leaves_the_document_as_it_was() -> Outcome {
        let types = things()?;
        let mut document = opened(TWO)?;
        let mut state = crate::save::SavedState::default();
        let mut renewed = followed_copy(&mut document, &mut state, &types, 19)?;
        let first = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1);
        let slot = document.find(first).ok_or("the first")?;
        document.set_name(slot, Some("changed"))?;
        // The value of the object changed can no longer be read: its column is gone.
        let key = document.links.first().ok_or("a value")?.key;
        let column = document
            .columns
            .get_mut(usize::from(key.raw()))
            .ok_or("its column")?
            .take();
        let (revision, kin) = (document.revision(), document.work.kin.capacity());
        let Take::Failed(_, copy) = document.take_renewed(&mut renewed, &types) else {
            return Err("the take fails".into());
        };
        drop(copy);
        assert_eq!(document.find(first), Some(slot));
        assert_eq!(document.name(slot), Some("changed"));
        assert_eq!(document.revision(), revision);
        assert_eq!(document.watch.places, vec![slot.raw().index()]);
        assert_eq!(document.work.kin.capacity(), kin);
        if let Some(place) = document.columns.get_mut(usize::from(key.raw())) {
            *place = column;
        }
        assert_eq!(document.len(), 2);
        Ok(())
    }

    /// A followed save given up at the boundary stops everything it began: its mark, and the
    /// note of the changes for a copy that will never come; its run comes back whole.
    #[test]
    fn an_abandoned_followed_save_stops_the_note() -> Outcome {
        use t3dd_base::SessionSeed;
        use t3dd_command::persist::{StoragePath, StorageRoot};

        use crate::save::{SaveAs, SaveBegin, SaveOptions, SavedState, begin_save};

        let mut document = opened(TWO)?;
        let mut state = SavedState::default();
        let mut ids = IdSource::new(SessionSeed(23), 1)?;
        let options = SaveOptions {
            overwrite: false,
            save_as: Some(SaveAs {
                path: StoragePath::new(StorageRoot::Project, "scenes/copy.scene.toml")
                    .ok_or("a path")?,
                key: DocumentKey(ids.next()),
                ids: ids.split(16),
                switch: true,
            }),
        };
        let SaveBegin::Begun(run) = begin_save(
            &mut document,
            &mut state,
            options,
            &SceneSaveSettings::default(),
        )?
        else {
            return Err("a save under another path is begun".into());
        };
        assert!(document.watch.is_on());
        let released = run.abandon(&mut state, &mut document);
        assert!(!document.watch.is_on());
        assert!(!state.saves());
        assert!(released.document.is_some() && released.rest.is_some());
        Ok(())
    }

    /// The note of the changes holds each place once, however often its object changes: it
    /// never grows past the records, even when no save follows it.
    #[test]
    fn the_note_of_the_changes_never_passes_the_records() -> Outcome {
        let types = things()?;
        let mut document = opened(TWO)?;
        let mut state = crate::save::SavedState::default();
        let _renewed = followed_copy(&mut document, &mut state, &types, 21)?;
        let slots: Vec<ObjectSlot> = document.slots().collect();
        for round in 0..100 {
            document.advance_revision();
            for &slot in &slots {
                document.set_name(slot, Some(if round % 2 == 0 { "a" } else { "b" }))?;
            }
        }
        assert_eq!(document.watch.places.len(), slots.len());
        Ok(())
    }

    /// A reload keeps the buffers of the document, but not what they know of the types: those
    /// leave with the document replaced, as `clear` drops them, a reading coming maybe with
    /// other types.
    #[test]
    fn a_reload_leaves_the_type_caches_with_the_document_replaced() -> Outcome {
        let mut document = opened(TWO)?;
        document.work.copies.push(1);
        document.work.columns.push(None);
        let (_, old) = document.replace_with(opened(TWO)?);
        assert!(document.work.copies.is_empty() && document.work.columns.is_empty());
        assert_eq!(old.work.copies, vec![1]);
        assert_eq!(old.work.columns.len(), 1);
        Ok(())
    }

    /// The end of a followed save allocates nothing for its neighbours nor its ancestors, even
    /// when most objects moved and some were made during the save: reserved at its start, and
    /// as objects are made.
    #[test]
    fn the_take_allocates_no_buffer_when_most_objects_moved() -> Outcome {
        let types = things()?;
        let mut text = String::from("format = \"t3dd.scene.v1\"\n");
        for rank in 1..=64 {
            text.push_str(&format!(
                "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\n"
            ));
        }
        let mut document = opened(&text)?;
        let mut state = crate::save::SavedState::default();
        let mut renewed = followed_copy(&mut document, &mut state, &types, 15)?;
        let first = document
            .find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1))
            .ok_or("the first")?;
        // Each object under the one before it: a chain as deep as the document.
        let mut parent = first;
        for rank in 2..=60 {
            let slot = document
                .find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank))
                .ok_or("an object")?;
            document.set_parent(slot, Some(parent), None)?;
            parent = slot;
        }
        let mut ids = IdSource::new(t3dd_base::SessionSeed(17), 1)?;
        let mut last = None;
        for _ in 0..80 {
            last = Some(document.insert_object(ids.next(), Some(parent), last, None, "")?);
        }
        let (climbed, kin) = (
            document.work.climbed.capacity(),
            document.work.kin.capacity(),
        );
        let taken = document.take_renewed(&mut renewed, &types);
        assert!(matches!(taken, Take::Taken(_)));
        assert_eq!(document.work.climbed.capacity(), climbed);
        assert_eq!(document.work.kin.capacity(), kin);
        assert_eq!(document.len(), 64 + 80);
        Ok(())
    }

    /// A followed save that ends without its copy taken stops the note of the changes; the next
    /// one notes only the changes made since its own start.
    #[test]
    fn the_next_followed_save_notes_only_its_own_changes() -> Outcome {
        let types = things()?;
        let mut document = opened(TWO)?;
        let mut state = crate::save::SavedState::default();
        let first = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1);
        let second = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 2);
        let dropped = followed_copy(&mut document, &mut state, &types, 9)?;
        let slot = document.find(first).ok_or("the first")?;
        document.set_name(slot, Some("during the first"))?;
        drop(dropped);
        state.save_ended(&mut document);
        assert_eq!(document.watch.from, None);
        let _renewed = followed_copy(&mut document, &mut state, &types, 11)?;
        assert!(document.watch.places.is_empty());
        let slot = document.find(second).ok_or("the second")?;
        document.set_name(slot, Some("during the second"))?;
        assert_eq!(document.watch.places, vec![slot.raw().index()]);
        Ok(())
    }

    /// A save under another path the session follows takes, at the boundary, only what
    /// changed since its copy: the same work for a document of 64 objects as for one of 1024,
    /// one object renamed and one made since the copy — no index built again, no value walked,
    /// no text searched for the others. The object renamed keeps its new name under its new
    /// identity; the one made keeps its own.
    #[test]
    fn a_followed_save_as_takes_again_only_what_changed_since_its_copy() -> Outcome {
        use t3dd_base::SessionSeed;
        use t3dd_command::persist::{StoragePath, StorageRoot};

        use crate::save::{SaveAs, SaveBegin, SaveOptions, SavedState, begin_save};

        let types = things()?;
        let path =
            StoragePath::new(StorageRoot::Project, "scenes/copy.scene.toml").ok_or("a path")?;
        let mut work = Vec::new();
        for many in [64_u32, 1_024] {
            let mut text = String::from("format = \"t3dd.scene.v1\"\n");
            for rank in 1..=many {
                text.push_str(&format!(
                    "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\n\n\
                     [object.\"test.thing@1\"]\nlevel = {rank}\n"
                ));
            }
            let mut document = opened(&text)?;
            let mut ids = IdSource::new(SessionSeed(5), 1)?;
            let options = SaveOptions {
                overwrite: false,
                save_as: Some(SaveAs {
                    path: path.clone(),
                    key: DocumentKey(ids.next()),
                    ids: ids.split(many.into()),
                    switch: true,
                }),
            };
            let settings = SceneSaveSettings::default();
            let mut state = SavedState::default();
            let SaveBegin::Begun(mut run) =
                begin_save(&mut document, &mut state, options, &settings)?
            else {
                return Err("a save under another path is begun".into());
            };
            let snapshot = run.snapshot_mut();
            snapshot.copy_rest(&document, &types)?;
            let mut copy = snapshot.finish().ok_or("the copy")?;
            let mut renewed = copy.renew_identities(DocumentKey(ids.next()), &mut ids);
            renewed.keep_copy(copy);
            // Since the copy: one object renamed, one made.
            let renamed = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 2);
            let slot = document.find(renamed).ok_or("the second")?;
            document.set_name(slot, Some("renamed"))?;
            let made = ids.next();
            document.insert_object(made, None, None, Some("made"), "")?;
            let before = document.steps.get();
            assert!(matches!(
                document.take_renewed(&mut renewed, &types),
                Take::Taken(_)
            ));
            work.push(document.steps.get() - before);
            let new = renewed.of(renamed).ok_or("renewed")?;
            assert_eq!(document.find(renamed), None);
            let slot = document.find(new).ok_or("the second, renewed")?;
            assert_eq!(document.name(slot), Some("renamed"));
            assert!(document.find(made).is_some());
            assert_eq!(document.len(), many as usize + 1);
        }
        assert_eq!(work.first(), work.last(), "{work:?}");
        Ok(())
    }

    /// An identity is renumbered wherever its text stands, glued to other digits as the one
    /// reader of identities finds it (`004-identites-compositions-et-documents.md` A16.15), never one the renewal does not
    /// name; two identities that overlap are one, the first.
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
        renumber_in(&mut text, (0, length), &renewed, &mut Vec::new());
        assert_eq!(text.len(), length);
        assert!(text.contains(
            "target = \"cccc000000000000-0000000000000099/aaaa000000000000-0000000000000010\""
        ));
        assert!(text.contains("longer = \"fcccc000000000000-0000000000000099\""));
        assert!(text.contains("other = \"aaaa000000000000-0000000000000010\""));
        Ok(())
    }
}
