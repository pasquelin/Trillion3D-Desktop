//! The document in memory (docs/design/scene.md §6): a dense table of object records indexed by
//! a generational slot, an index from identity to object, one typed column per type of
//! component, and, for the few objects that have them, what the code does not know (kept
//! blocks, unknown fields), comments, and the keys and tables the document does not read
//! (overrides, tracks, metadata, reserved keys), held by syntax. No `Rc` nor `Arc`: objects
//! name each other by slot and by identity; every text lives in one buffer.

use core::num::NonZeroU32;

use t3dd_base::{FieldPath, RawHandle, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_collections::FastMap;
use t3dd_ecs::{ComponentKey, DetachedColumn, EcsError, FrozenTypes};
use t3dd_reflect::Reflect;

use crate::format::syntax::SourceTree;
use crate::format::{EntityIds, KeptReason, SourceSpot};

/// No index: the end of a list, an absent parent, an object without auxiliary record.
pub(crate) const NONE: u32 = u32::MAX;

t3dd_base::define_handle! {
    /// The slot of an object in its document, for the time the document is open: an index
    /// and a generation, never valid again once the object is removed.
    pub struct ObjectSlot;
}

/// The persistent identity of a document, written in its header (`id`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct DocumentKey(pub StableId);

/// A range of the text buffer of the document.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct TextRange {
    pub(crate) start: u32,
    pub(crate) len: u32,
}

/// The flags of an object.
pub(crate) mod flag {
    /// The slot holds an object.
    pub(crate) const LIVE: u32 = 1;
    /// The object has a name.
    pub(crate) const NAMED: u32 = 1 << 1;
    /// Its identity is twice in the document: read only.
    pub(crate) const DUPLICATE: u32 = 1 << 2;
    /// The slot reached its last generation: never given again.
    pub(crate) const RETIRED: u32 = 1 << 3;
}

/// One object: about eighty bytes, its values in the columns.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ObjectRecord {
    pub(crate) id: StableId,
    /// The revision of the document at its last change.
    pub(crate) revision: u64,
    pub(crate) name: TextRange,
    /// Its order key among its siblings; empty when absent.
    pub(crate) order: TextRange,
    /// Its parent in the hierarchy, as projected; `NONE` for a root.
    pub(crate) parent: u32,
    pub(crate) first_child: u32,
    pub(crate) next_sibling: u32,
    /// The count of objects under it, at any depth: an edit is estimated without a walk.
    pub(crate) descendants: u32,
    /// Its components: a range of `Document::links`.
    pub(crate) links: (u32, u32),
    /// Its auxiliary record, `NONE` for most objects.
    pub(crate) aux: u32,
    pub(crate) generation: NonZeroU32,
    pub(crate) flags: u32,
}

impl ObjectRecord {
    pub(crate) fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

/// A component of an object: its type and its row in the column of the type.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub(crate) key: ComponentKey,
    pub(crate) row: u32,
}

/// The values of one type of component: a typed column and the object of each row.
pub(crate) struct Column {
    pub(crate) values: Box<dyn DetachedColumn>,
    pub(crate) owners: Vec<u32>,
}

/// What few objects have.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ObjectAux {
    /// Its keys and tables by syntax, in `Document::syntax`; `NONE` when the record says all.
    pub(crate) syntax: u32,
    /// The parent its file writes, when the hierarchy holds another (absent from the
    /// document, or a cycle broken): written back as read.
    pub(crate) written_parent: Option<StableId>,
    pub(crate) kept: (u32, u32),
    pub(crate) unknown: (u32, u32),
    pub(crate) comments: (u32, u32),
    /// Its key in its file of origin.
    pub(crate) source_key: Option<TextRange>,
}

impl ObjectAux {
    pub(crate) const EMPTY: Self = Self {
        syntax: NONE,
        written_parent: None,
        kept: (0, 0),
        unknown: (0, 0),
        comments: (0, 0),
        source_key: None,
    };
}

/// A block kept as it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeptEntry {
    pub(crate) reason: KeptReason,
    pub(crate) type_name: TextRange,
    pub(crate) version: u32,
    pub(crate) text: TextRange,
    pub(crate) spot: SourceSpot,
}

/// A field a type does not know, kept with its text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct UnknownEntry {
    pub(crate) key: ComponentKey,
    pub(crate) path: FieldPath,
    pub(crate) name: TextRange,
    pub(crate) text: TextRange,
}

/// A comment of a component.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CommentEntry {
    pub(crate) key: ComponentKey,
    /// The field it is on; `None` for the header of the block.
    pub(crate) field: Option<TextRange>,
    pub(crate) trailing: bool,
    pub(crate) text: TextRange,
}

/// The identities the values of the document refer to, by number: a reference to an entity
/// in a value is the number of the identity it names, so that the value holds whatever the
/// world, and keeps the identity of an object that is not in the document.
#[derive(Default)]
pub(crate) struct References {
    pub(crate) ids: Vec<StableId>,
    pub(crate) numbers: FastMap<StableId, u32>,
}

/// The generation of a reference: the only one.
const REFERENCE_GENERATION: NonZeroU32 = NonZeroU32::MIN;

impl References {
    pub(crate) fn clear(&mut self) {
        self.ids.clear();
        self.numbers.clear();
    }

    /// The reference to `id`, numbered at its first use.
    pub(crate) fn handle_of_id(&mut self, id: StableId) -> RawHandle {
        let next = u32::try_from(self.ids.len()).unwrap_or(u32::MAX);
        let number = *self.numbers.entry(id).or_insert(next);
        if number == next {
            self.ids.push(id);
        }
        RawHandle::new(number, REFERENCE_GENERATION)
    }

    /// The identity a reference names.
    pub(crate) fn id_of_handle(&self, handle: RawHandle) -> Option<StableId> {
        if handle.generation() != REFERENCE_GENERATION {
            return None;
        }
        self.ids.get(usize::try_from(handle.index()).ok()?).copied()
    }
}

impl EntityIds for References {
    fn handle_of(&mut self, id: StableId) -> Option<RawHandle> {
        Some(self.handle_of_id(id))
    }

    fn id_of(&self, handle: RawHandle) -> Option<StableId> {
        self.id_of_handle(handle)
    }
}

/// A scene document in memory.
pub struct Document {
    /// The header as read: format, identity, settings, inclusions, variants, and the comments
    /// after the header of a file without objects.
    pub(crate) head: SourceTree,
    pub(crate) records: Vec<ObjectRecord>,
    pub(crate) free: Vec<u32>,
    /// Identity to record; the first of two objects of the same identity.
    pub(crate) index: FastMap<StableId, u32>,
    pub(crate) first_root: u32,
    pub(crate) links: Vec<Link>,
    /// By the number of the type (`ComponentKey::raw`).
    pub(crate) columns: Vec<Option<Column>>,
    pub(crate) aux: Vec<ObjectAux>,
    pub(crate) kept: Vec<KeptEntry>,
    pub(crate) unknown: Vec<UnknownEntry>,
    pub(crate) comments: Vec<CommentEntry>,
    /// Names, order keys, source keys, kept blocks, unknown fields, comments.
    pub(crate) texts: String,
    /// The objects whose keys or tables the record does not say, by syntax.
    pub(crate) syntax: SourceTree,
    /// Blocks kept outside any object: an object whose keys cannot be read.
    pub(crate) loose: Vec<KeptEntry>,
    /// The comments that end the file.
    pub(crate) tail: Vec<TextRange>,
    pub(crate) references: References,
    pub(crate) revision: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// An empty document, without header: what a reading fills.
    pub fn new() -> Self {
        Self {
            head: SourceTree::new(),
            records: Vec::new(),
            free: Vec::new(),
            index: FastMap::default(),
            first_root: NONE,
            links: Vec::new(),
            columns: Vec::new(),
            aux: Vec::new(),
            kept: Vec::new(),
            unknown: Vec::new(),
            comments: Vec::new(),
            texts: String::new(),
            syntax: SourceTree::new(),
            loose: Vec::new(),
            tail: Vec::new(),
            references: References::default(),
            revision: 0,
        }
    }

    /// Empties the document, keeping its capacity; the columns keep their types, emptied.
    pub fn clear(&mut self) {
        self.head.clear();
        self.records.clear();
        self.free.clear();
        self.index.clear();
        self.first_root = NONE;
        self.links.clear();
        for column in self.columns.iter_mut().flatten() {
            while !column.values.is_empty() {
                // Rows come out from the last: no row moves.
                let _ = column.values.swap_remove(column.values.len() - 1);
            }
            column.owners.clear();
        }
        self.aux.clear();
        self.kept.clear();
        self.unknown.clear();
        self.comments.clear();
        self.texts.clear();
        self.syntax.clear();
        self.loose.clear();
        self.tail.clear();
        self.references.clear();
        self.revision = 0;
    }

    // ---- the identity of the document ----

    /// The identity of the document, from its header.
    pub fn key(&self) -> Option<DocumentKey> {
        self.head
            .head_text("id")
            .and_then(|text| StableId::parse(text).ok())
            .map(DocumentKey)
    }

    /// The decoded text of the header key `key` (`purpose`, `thumbnail`…).
    pub fn head_text(&self, key: &str) -> Option<&str> {
        self.head.head_text(key)
    }

    /// The header, by syntax.
    pub fn head(&self) -> &SourceTree {
        &self.head
    }

    /// The revision of the document: the change it is at.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Moves the document to its next revision, which the next changes carry.
    pub fn advance_revision(&mut self) -> u64 {
        self.revision += 1;
        self.revision
    }

    // ---- objects ----

    /// The count of objects.
    pub fn len(&self) -> usize {
        self.records.len() - self.free.len()
    }

    /// Whether the document holds no object.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The slots of the objects, in the order of their slots.
    pub fn slots(&self) -> impl Iterator<Item = ObjectSlot> + '_ {
        self.records
            .iter()
            .enumerate()
            .filter(|(_, record)| record.has(flag::LIVE))
            .map(|(at, record)| slot_of(at, record))
    }

    /// The object of identity `id`: the first, when the identity is there twice.
    pub fn find(&self, id: StableId) -> Option<ObjectSlot> {
        let at = *self.index.get(&id)?;
        self.records
            .get(at as usize)
            .map(|record| slot_of(at as usize, record))
    }

    /// The record of `slot`, when it is still an object.
    pub(crate) fn record(&self, slot: ObjectSlot) -> Option<&ObjectRecord> {
        let raw = slot.raw();
        self.records
            .get(raw.index() as usize)
            .filter(|record| record.has(flag::LIVE) && record.generation == raw.generation())
    }

    /// The index of the record of `slot`, when it is still an object.
    pub(crate) fn at(&self, slot: ObjectSlot) -> Option<u32> {
        self.record(slot).map(|_| slot.raw().index())
    }

    /// The slot of the record at `at`.
    pub(crate) fn slot_at(&self, at: u32) -> Option<ObjectSlot> {
        self.records
            .get(at as usize)
            .filter(|record| record.has(flag::LIVE))
            .map(|record| slot_of(at as usize, record))
    }

    /// The identity of `slot`.
    pub fn id(&self, slot: ObjectSlot) -> Option<StableId> {
        self.record(slot).map(|record| record.id)
    }

    /// The name of `slot`, when it has one.
    pub fn name(&self, slot: ObjectSlot) -> Option<&str> {
        self.record(slot)
            .filter(|record| record.has(flag::NAMED))
            .map(|record| self.text(record.name))
    }

    /// The order key of `slot` among its siblings; empty when absent.
    pub fn order(&self, slot: ObjectSlot) -> Option<&str> {
        self.record(slot).map(|record| self.text(record.order))
    }

    /// The parent of `slot` in the hierarchy; `None` for a root (an object whose parent is
    /// absent from the document is a root).
    pub fn parent(&self, slot: ObjectSlot) -> Option<ObjectSlot> {
        let record = self.record(slot)?;
        self.slot_at(record.parent)
    }

    /// The parent `slot` names in its file: its parent in the hierarchy, or an identity the
    /// document does not hold.
    pub fn written_parent(&self, slot: ObjectSlot) -> Option<StableId> {
        let record = self.record(slot)?;
        match self.aux_of(record).and_then(|aux| aux.written_parent) {
            Some(id) => Some(id),
            None => self
                .records
                .get(record.parent as usize)
                .map(|parent| parent.id),
        }
    }

    /// The children of `slot` (`None`: the roots), in no particular order.
    pub fn children(&self, slot: Option<ObjectSlot>) -> Children<'_> {
        let first = match slot {
            Some(slot) => self.record(slot).map_or(NONE, |record| record.first_child),
            None => self.first_root,
        };
        Children {
            document: self,
            next: first,
        }
    }

    /// The count of objects under `slot`, at any depth.
    pub fn descendants(&self, slot: ObjectSlot) -> Option<u32> {
        self.record(slot).map(|record| record.descendants)
    }

    /// The revision of the document at the last change of `slot`.
    pub fn object_revision(&self, slot: ObjectSlot) -> Option<u64> {
        self.record(slot).map(|record| record.revision)
    }

    /// Whether `slot` is read only: its identity is twice in the document.
    pub fn is_read_only(&self, slot: ObjectSlot) -> bool {
        self.record(slot)
            .is_some_and(|record| record.has(flag::DUPLICATE))
    }

    /// The key of `slot` in its file of origin.
    pub fn source_key(&self, slot: ObjectSlot) -> Option<&str> {
        let record = self.record(slot)?;
        let key = self.aux_of(record)?.source_key?;
        Some(self.text(key))
    }

    // ---- components ----

    /// The types of the components of `slot`, in the order they came.
    pub fn component_keys(&self, slot: ObjectSlot) -> impl Iterator<Item = ComponentKey> + '_ {
        self.record(slot)
            .map(|record| self.links_of(record))
            .unwrap_or_default()
            .iter()
            .map(|link| link.key)
    }

    /// The value of the component `key` of `slot`.
    pub fn component(&self, slot: ObjectSlot, key: ComponentKey) -> Option<&dyn Reflect> {
        let record = self.record(slot)?;
        let link = self.links_of(record).iter().find(|link| link.key == key)?;
        self.column(key)?.values.row(link.row)
    }

    /// The blocks of `slot` kept as they are: why, their stable type name, their text.
    pub fn kept_blocks(
        &self,
        slot: ObjectSlot,
    ) -> impl Iterator<Item = (KeptReason, &str, &str)> + '_ {
        let range = self
            .record(slot)
            .and_then(|record| self.aux_of(record))
            .map_or((0, 0), |aux| aux.kept);
        slice(&self.kept, range)
            .iter()
            .map(|kept| (kept.reason, self.text(kept.type_name), self.text(kept.text)))
    }

    /// The fields of the component `key` of `slot` its type does not know: their names and
    /// their texts.
    pub fn unknown_fields(
        &self,
        slot: ObjectSlot,
        key: ComponentKey,
    ) -> impl Iterator<Item = (&str, &str)> + '_ {
        let range = self
            .record(slot)
            .and_then(|record| self.aux_of(record))
            .map_or((0, 0), |aux| aux.unknown);
        slice(&self.unknown, range)
            .iter()
            .filter(move |unknown| unknown.key == key)
            .map(|unknown| (self.text(unknown.name), self.text(unknown.text)))
    }

    /// The blocks kept outside any object, in the order they came: objects whose keys cannot
    /// be read.
    pub fn loose_blocks(&self) -> impl Iterator<Item = (KeptReason, &str)> + '_ {
        self.loose
            .iter()
            .map(|kept| (kept.reason, self.text(kept.text)))
    }

    // ---- references ----

    /// The reference a value holds to the object `id`, in or out of the document.
    pub fn reference_to(&mut self, id: StableId) -> RawHandle {
        self.references.handle_of_id(id)
    }

    /// The identity a reference of a value names.
    pub fn referenced(&self, handle: RawHandle) -> Option<StableId> {
        self.references.id_of_handle(handle)
    }

    // ---- inside ----

    pub(crate) fn text(&self, range: TextRange) -> &str {
        let start = range.start as usize;
        self.texts
            .get(start..start + range.len as usize)
            .unwrap_or_default()
    }

    pub(crate) fn store_text(&mut self, text: &str) -> TextRange {
        let start = u32::try_from(self.texts.len()).unwrap_or(u32::MAX);
        self.texts.push_str(text);
        TextRange {
            start,
            len: u32::try_from(text.len()).unwrap_or(u32::MAX),
        }
    }

    pub(crate) fn links_of(&self, record: &ObjectRecord) -> &[Link] {
        slice(&self.links, record.links)
    }

    pub(crate) fn aux_of(&self, record: &ObjectRecord) -> Option<&ObjectAux> {
        self.aux.get(record.aux as usize)
    }

    /// The auxiliary record of the record at `at`, made when it has none.
    pub(crate) fn aux_mut(&mut self, at: u32) -> Option<&mut ObjectAux> {
        let record = self.records.get_mut(at as usize)?;
        if record.aux == NONE {
            record.aux = u32::try_from(self.aux.len()).unwrap_or(NONE);
            self.aux.push(ObjectAux::EMPTY);
        }
        self.aux.get_mut(record.aux as usize)
    }

    pub(crate) fn column(&self, key: ComponentKey) -> Option<&Column> {
        self.columns
            .get(usize::from(key.raw()))
            .and_then(Option::as_ref)
    }

    /// The column of `key`, made at its first value.
    pub(crate) fn column_mut(
        &mut self,
        types: &FrozenTypes,
        key: ComponentKey,
    ) -> Result<&mut Column, EcsError> {
        let index = usize::from(key.raw());
        if self.columns.len() <= index {
            self.columns.resize_with(index + 1, || None);
        }
        let slot = self.columns.get_mut(index).ok_or(EcsError::UnknownType)?;
        if slot.is_none() {
            *slot = Some(Column {
                values: types.decl(key)?.detached(),
                owners: Vec::new(),
            });
        }
        slot.as_mut().ok_or(EcsError::UnknownType)
    }
}

/// The entries of `range` of `list`.
pub(crate) fn slice<T>(list: &[T], (start, end): (u32, u32)) -> &[T] {
    list.get(start as usize..end as usize).unwrap_or_default()
}

/// Writes the text of `id` into a buffer.
pub(crate) fn id_text(id: StableId, out: &mut [u8; STABLE_ID_TEXT_BYTES]) -> &str {
    id.write_text(out);
    core::str::from_utf8(out).unwrap_or_default()
}

/// The slot of the record at `at`.
pub(crate) fn slot_of(at: usize, record: &ObjectRecord) -> ObjectSlot {
    ObjectSlot::from_raw(RawHandle::new(
        u32::try_from(at).unwrap_or(NONE),
        record.generation,
    ))
}

/// The children of an object, or the roots.
pub struct Children<'d> {
    document: &'d Document,
    next: u32,
}

impl Iterator for Children<'_> {
    type Item = ObjectSlot;

    fn next(&mut self) -> Option<ObjectSlot> {
        let at = self.next;
        let record = self.document.records.get(at as usize)?;
        self.next = record.next_sibling;
        Some(slot_of(at as usize, record))
    }
}
