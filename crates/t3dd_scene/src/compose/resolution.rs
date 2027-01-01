//! The resolved form of a document (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.9, §3.11, §3.17): flat, its
//! compositions, variants, overrides and inclusions applied, each object with its final
//! identity, parents before their children. Memory follows the sources and the overrides,
//! not the instances times the sources: an object names its origin, and its values are
//! written on demand from the origin and the overrides that reach it. A change of a source
//! finds the objects it touches in every instance through an index, never by a walk.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{DECIMAL_64_BYTES, RawHandle, StableId, write_unsigned_decimal};
use t3dd_collections::{ContentHash, ContentHasher, FastMap};
use t3dd_ecs::{ComponentKey, DetachedColumn, EcsError, FrozenTypes, ReferenceJudgments};
use t3dd_reflect::{Reflect, ReflectError, copy_value, resolve, resolve_mut};

use crate::compose::ComposeError;
use crate::compose::links::LinkKind;
use crate::compose::overrides::{
    NONE, OverrideEntry, OverrideKind, OverrideState, OverrideView, Span,
};
use crate::document::values::{Level, ValueReader};
use crate::document::walk::{each_handle_at, renumber as renumber_references, renumber_held};
use crate::document::{Document, DocumentKey, ObjectSlot, range_after};
use crate::format::syntax::scalars::{push_ascii, write_key};
use crate::format::syntax::{SourceTree, TableKind};
use crate::format::{ComponentWriter, EntityIds, Remarks, SceneError};
use crate::identity::derived_id;

/// The generation of the numbers an identity table of the resolution refers by.
const VALUE_REFERENCE: NonZeroU32 = NonZeroU32::MIN;

/// The open documents a resolution reads: the document resolved, the sources of its
/// compositions and the documents it includes, each open once.
pub trait CompositionSources {
    /// The open document of identity `key`.
    fn document(&self, key: DocumentKey) -> Option<&Document>;
}

/// An object of a resolution, as stored.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ObjectEntry {
    pub(crate) id: StableId,
    pub(crate) origin_id: StableId,
    pub(crate) origin: ObjectSlot,
    /// Its parent in the resolution; `NONE` for a root.
    pub(crate) parent: u32,
    /// The document its origin lies in.
    pub(crate) document: u32,
    /// The chain of instances it is seen through: a range of `chains`.
    pub(crate) chain: (u32, u32),
    /// The overrides that reach it, the weakest first: a range of `applied`.
    pub(crate) applied: (u32, u32),
    /// The next object of the same origin, in another instance.
    pub(crate) next_same_origin: u32,
    /// Whether it is an instance: the objects of its composition follow it.
    pub(crate) instance: bool,
}

/// A source a resolution needs and did not find open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MissingSource<'r> {
    /// What links to it.
    pub kind: LinkKind,
    /// The identity of the document.
    pub document: DocumentKey,
    /// The path its file was last at.
    pub hint: Option<&'r str>,
    /// The final identity of the instance, for an instance: projected empty.
    pub instance: Option<StableId>,
    /// The final identity of the object its objects would be under: the instance, for an
    /// instance; the parent of the roots of the document that includes it, for an inclusion
    /// (`None` at the roots).
    pub under: Option<StableId>,
}

/// A source missing, as stored.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MissingEntry {
    pub(crate) kind: LinkKind,
    pub(crate) document: DocumentKey,
    pub(crate) hint: Option<Span>,
    pub(crate) instance: Option<StableId>,
    /// The rank of the object its objects would be under; `NONE` at the roots.
    pub(crate) parent: u32,
}

/// An object of a resolution.
#[derive(Clone, Copy)]
pub struct ResolvedObject<'r> {
    resolution: &'r Resolution,
    entry: &'r ObjectEntry,
}

impl<'r> ResolvedObject<'r> {
    /// Its final identity: its own for an object of a document resolved or included, the one
    /// derived from its chain of instances for an object of a composition.
    pub fn id(&self) -> StableId {
        self.entry.id
    }

    /// The final identity of its parent; `None` for a root.
    pub fn parent(&self) -> Option<StableId> {
        self.resolution
            .objects
            .get(self.entry.parent as usize)
            .map(|parent| parent.id)
    }

    /// The rank of its parent in the resolution; `None` for a root.
    pub fn parent_index(&self) -> Option<u32> {
        (self.entry.parent != NONE).then_some(self.entry.parent)
    }

    /// The document its origin lies in.
    pub fn document(&self) -> DocumentKey {
        self.resolution
            .documents
            .get(self.entry.document as usize)
            .copied()
            .unwrap_or(DocumentKey(StableId::from_bits(0)))
    }

    /// Its origin: its object in that document.
    pub fn origin(&self) -> ObjectSlot {
        self.entry.origin
    }

    /// The identity of its origin in that document.
    pub fn origin_id(&self) -> StableId {
        self.entry.origin_id
    }

    /// The chain of instances it is seen through: their origin identities, the outermost
    /// first; empty for an object of a document resolved or included.
    pub fn chain(&self) -> &'r [StableId] {
        self.resolution.chain(self.entry.chain)
    }

    /// Whether it is an instance: the objects of its composition follow it.
    pub fn is_instance(&self) -> bool {
        self.entry.instance
    }

    /// The overrides that reach it, the weakest first, whatever their state.
    pub fn overrides(&self) -> impl Iterator<Item = OverrideView<'r>> + 'r {
        let resolution = self.resolution;
        resolution
            .applied_range(self.entry.applied)
            .iter()
            .filter_map(move |&at| resolution.view(at))
    }
}

/// The buffers a writing of values works in, kept by the caller from one value to the next:
/// a second writing of the same types allocates nothing.
#[derive(Default)]
pub struct ValueScratch {
    marks: IdentityMarks,
    /// The types of an object, and whether each is there.
    keys: Vec<(ComponentKey, bool)>,
    hash: HashBuffers,
    /// The reader of values an override written again is walked with.
    reader: ValueReader,
}

impl ValueScratch {
    /// Empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// A value of the type of `key` to write into: the one kept for that type, or a new one
    /// the first time. `put_value` keeps it for the next.
    pub(crate) fn take_value(
        &mut self,
        key: ComponentKey,
        types: &FrozenTypes,
    ) -> Result<Box<dyn Reflect>, ComposeError> {
        let kept = self
            .hash
            .values
            .get_mut(usize::from(key.raw()))
            .and_then(Option::take);
        match kept {
            Some(value) => Ok(value),
            None => {
                let make = types
                    .decl(key)?
                    .desc
                    .default_value
                    .ok_or(ComposeError::Reflect(ReflectError::NoDefault))?;
                Ok(make())
            }
        }
    }

    /// Keeps `value`, of the type of `key`, for the next writing.
    pub(crate) fn put_value(&mut self, key: ComponentKey, value: Box<dyn Reflect>) {
        let slot = usize::from(key.raw());
        if self.hash.values.len() <= slot {
            self.hash.values.resize_with(slot + 1, || None);
        }
        if let Some(kept) = self.hash.values.get_mut(slot) {
            *kept = Some(value);
        }
    }
}

/// The identities each document of a resolution sees, for the references through nested
/// instances: the final identity of each object by the identity a document at a depth of
/// its chain names it, and the resolution it was built for.
#[derive(Default)]
struct IdentityMarks {
    composed: FastMap<StableId, u32>,
    composed_for: u64,
}

/// What a compaction of the decoded values gave (`Resolution::compact_decoded`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Compaction {
    /// The values used kept, the others gone.
    Kept,
    /// A row out of its column: the values are forgotten.
    RowAstray,
    /// Columns of another freeze: the values and their columns are forgotten.
    OtherFreeze,
}

/// The number the next resolution takes.
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Where an object held lies: the rank of the parent of the object first left out it follows
/// (`NONE` for a root), the first instance of the chain of its scope (`None` for the document
/// resolved and its inclusions), and the final identity of that object left out.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HeldPlace {
    pub(crate) parent: u32,
    pub(crate) outer: Option<StableId>,
    pub(crate) root: StableId,
}

/// An object of the document resolved added under an object of a composition: its final
/// identity, the rank of its parent, and its own rank (`NONE` when it is deferred).
#[derive(Clone, Copy, Debug)]
pub(crate) struct AddedEntry {
    pub(crate) id: StableId,
    pub(crate) parent: u32,
    pub(crate) rank: u32,
}

/// The buffers of the fingerprint of an object.
#[derive(Default)]
struct HashBuffers {
    /// One value per type, written again for each object.
    values: Vec<Option<Box<dyn Reflect>>>,
    /// The canonical text of the object.
    tree: SourceTree,
    writer: ComponentWriter,
    /// The final identities its values refer to, by number.
    refs: Vec<StableId>,
    ref_numbers: FastMap<StableId, u32>,
}

/// The resolved form of a document. Its buffers keep their capacity from one resolution to
/// the next.
#[derive(Default)]
pub struct Resolution {
    /// The documents it reads: the one resolved first, then each source and inclusion.
    pub(crate) documents: Vec<DocumentKey>,
    pub(crate) document_index: FastMap<StableId, u32>,
    /// The documents the document resolved includes, and those they include, each once,
    /// open: their roots walked or not.
    pub(crate) included: Vec<DocumentKey>,
    pub(crate) objects: Vec<ObjectEntry>,
    pub(crate) chains: Vec<StableId>,
    pub(crate) overrides: Vec<OverrideEntry>,
    pub(crate) applied: Vec<u32>,
    pub(crate) by_id: FastMap<StableId, u32>,
    /// The last object met of each origin (document, identity): the others follow it.
    pub(crate) by_origin: FastMap<(u32, StableId), u32>,
    /// The texts of the overrides and of the hints, end to end.
    pub(crate) texts: String,
    pub(crate) missing: Vec<MissingEntry>,
    pub(crate) deferred: Vec<StableId>,
    /// The rank of the parent of each deferred object, `NONE` for a root.
    pub(crate) deferred_parents: Vec<u32>,
    /// The objects added under an object of a composition that is removed or deferred, by
    /// final identity: they follow it.
    pub(crate) held: Vec<StableId>,
    /// For each object held, where it lies.
    pub(crate) held_places: Vec<HeldPlace>,
    /// The objects of the document resolved added under an object of a composition, in the
    /// order met, a deferred one included.
    pub(crate) added: Vec<AddedEntry>,
    /// The number of this resolution, drawn at each `clear`: what a table built for it, kept
    /// by a caller, is known by.
    pub(crate) generation: u64,
    pub(crate) remarks: Remarks,
    /// The decoded values of the overrides, one column per type. Kept from one resolution to
    /// the next, with what refers to them: an override decoded once is not decoded again
    /// while its text stays the same (`004-identites-compositions-et-documents.md` A15.10).
    pub(crate) values: Vec<Option<Box<dyn DetachedColumn>>>,
    /// The identities the decoded values refer to, by number.
    pub(crate) value_refs: Vec<StableId>,
    pub(crate) value_ref_numbers: FastMap<StableId, u32>,
    /// What each text of an override decoded to.
    pub(crate) decoded: DecodedTexts,
    /// The objects whose final identity another object already had.
    pub(crate) collisions: u32,
    /// The steps of the walks that the tests count.
    #[cfg(test)]
    pub(crate) steps: crate::document::StepCount,
}

/// How many decoded values and references a resolution holds: what a reading of overrides that
/// fails goes back to.
pub(crate) struct DecodedRoom {
    /// The count of values of each column, by its type.
    rows: Vec<u32>,
    refs: usize,
}

impl Resolution {
    /// The decoded values held now.
    pub(crate) fn decoded_room(&self) -> DecodedRoom {
        DecodedRoom {
            rows: self
                .values
                .iter()
                .map(|column| column.as_ref().map_or(0, |column| column.len()))
                .collect(),
            refs: self.value_refs.len(),
        }
    }

    /// Forgets the values decoded since `before`, and the references they brought.
    pub(crate) fn rewind_decoded(&mut self, before: &DecodedRoom) {
        for (index, column) in self.values.iter_mut().enumerate() {
            if let Some(column) = column {
                column.truncate(before.rows.get(index).copied().unwrap_or(0));
            }
        }
        for id in self
            .value_refs
            .drain(before.refs.min(self.value_refs.len())..)
        {
            self.value_ref_numbers.remove(&id);
        }
    }

    /// An empty resolution.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the resolution, keeping its capacity, and the values of the overrides it
    /// decoded: a resolution made again into it decodes only the texts it has not met
    /// (`forget_decoded` forgets them).
    pub fn clear(&mut self) {
        self.documents.clear();
        self.included.clear();
        self.document_index.clear();
        self.objects.clear();
        self.chains.clear();
        self.overrides.clear();
        self.applied.clear();
        self.by_id.clear();
        self.by_origin.clear();
        self.texts.clear();
        self.missing.clear();
        self.deferred.clear();
        self.deferred_parents.clear();
        self.held.clear();
        self.held_places.clear();
        self.added.clear();
        self.remarks.clear();
        self.collisions = 0;
        self.generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
    }

    /// The count of texts of overrides decoded since it was made: a text whose value is kept
    /// from an earlier resolution is not read again (`004-identites-compositions-et-documents.md` A15.10).
    pub fn decoded_reads(&self) -> u64 {
        self.decoded.reads
    }

    /// The count of texts of overrides whose decoded values it keeps.
    pub fn decoded_kept(&self) -> usize {
        self.decoded.entries.len()
    }

    /// Keeps, of the decoded values, only those of the texts the last decoding used: the rows
    /// of the others taken out in place — the last row of a column moved into each, nothing
    /// copied —, the references numbered again, the texts renumbered; no text is read again
    /// and, once warm, nothing allocated (`004-identites-compositions-et-documents.md` A16.2 and 12); whether a type can
    /// hold a reference read from `types`, the freeze the values were decoded with. Refused
    /// when a row is out of its column (`RowAstray`: the caller forgets the values), or, before
    /// any change, when there are more columns than types of `types` (`OtherFreeze`: columns of
    /// another freeze, never read with its answers; the caller forgets the columns too).
    pub(crate) fn compact_decoded(&mut self, types: &FrozenTypes) -> Compaction {
        if self.values.len() > types.len() {
            return Compaction::OtherFreeze;
        }
        let Self {
            values,
            value_refs,
            decoded,
            ..
        } = self;
        let DecodedTexts {
            entries,
            epoch,
            renumber,
            starts,
            row_entries,
            refs,
            numbers,
            ..
        } = decoded;
        // Where the rows of each column start in `row_entries`, which gives by row the entry
        // still used that owns it, or `NONE`.
        starts.clear();
        let mut total = 0_usize;
        for column in values.iter() {
            starts.push(total);
            total += column.as_ref().map_or(0, |column| column.len() as usize);
        }
        row_entries.clear();
        row_entries.resize(total, NONE);
        renumber.clear();
        let mut kept = 0_u32;
        for (at, entry) in entries.iter().enumerate() {
            if entry.epoch != *epoch {
                renumber.push(NONE);
                continue;
            }
            renumber.push(kept);
            kept += 1;
            let Some(key) = entry.key else {
                continue;
            };
            let index = usize::from(key.raw());
            let Some((&start, Some(column))) = starts.get(index).zip(values.get(index)) else {
                continue;
            };
            if entry.row < column.len()
                && let Some(owner) = row_entries.get_mut(start + entry.row as usize)
            {
                *owner = u32::try_from(at).unwrap_or(NONE);
            }
        }
        // The rows no entry uses, from the last: the row moved into each is one kept.
        for (index, column) in values.iter_mut().enumerate() {
            let (Some(column), Some(&start)) = (column.as_mut(), starts.get(index)) else {
                continue;
            };
            for row in (0..column.len()).rev() {
                if row_entries.get(start + row as usize) != Some(&NONE) {
                    continue;
                }
                let last = column.len() - 1;
                if column.swap_remove(row).is_err() {
                    return Compaction::RowAstray;
                }
                if row != last {
                    let moved = row_entries.get(start + last as usize).copied();
                    let moved = moved.unwrap_or(NONE);
                    if let Some(owner) = row_entries.get_mut(start + row as usize) {
                        *owner = moved;
                    }
                    if let Some(entry) = entries.get_mut(moved as usize) {
                        entry.row = row;
                    }
                }
            }
        }
        // The references of the rows kept, numbered again: only in the types that hold any.
        refs.clear();
        numbers.clear();
        // The columns are those of `types` (`forget_decoded_types` drops them under others),
        // each at the rank of its key: more columns than types, refused at the start.
        for (key, column) in types.keys().zip(values.iter_mut()) {
            let Some(column) = column.as_mut() else {
                continue;
            };
            let holds = may_hold_references(types, key);
            if column.is_empty() || !holds {
                continue;
            }
            for row in 0..column.len() {
                let Some(value) = column.row_mut(row) else {
                    continue;
                };
                let mut numbered = NumberedIds {
                    ids: &mut *refs,
                    numbers: &mut *numbers,
                };
                let old = &*value_refs;
                // A value decoded from a text, written by paths: never refused for its depth.
                renumber_held(value, holds, &mut |handle| {
                    (handle.generation() == VALUE_REFERENCE)
                        .then(|| old.get(handle.index() as usize).copied())
                        .flatten()
                        .and_then(|id| numbered.handle_of(id))
                        .unwrap_or(handle)
                });
            }
        }
        decoded.retain_renumbered();
        let DecodedTexts { refs, numbers, .. } = &mut self.decoded;
        core::mem::swap(&mut self.value_refs, refs);
        core::mem::swap(&mut self.value_ref_numbers, numbers);
        // The references of before are dead: emptied now, their room kept for the next.
        refs.clear();
        numbers.clear();
        Compaction::Kept
    }

    /// Forgets the decoded values and drops their columns: the types they were made with are
    /// others, and a column of an old type is never used again (`004-identites-compositions-et-documents.md` A16.12).
    pub(crate) fn forget_decoded_types(&mut self) {
        self.forget_decoded();
        self.values.clear();
    }

    /// Writes into `out` the canonical text of the value of the override at `at` — the field
    /// it sets, through structures and tuples, or the table it adds — from its decoded value,
    /// each identity it names given by `rename`: what an override rewritten says.
    /// `false` when the value cannot be written so: no value decoded;
    /// a value around the field, the default of another field, that the format cannot write
    /// (an empty optional value in a list, `004-identites-compositions-et-documents.md` A16.18); or a field the canonical
    /// text does not give apart.
    pub(crate) fn override_text(
        &self,
        at: u32,
        types: &FrozenTypes,
        scratch: &mut ValueScratch,
        rename: &dyn Fn(StableId) -> StableId,
        out: &mut String,
    ) -> Result<bool, ComposeError> {
        out.clear();
        let Some(found) = self.overrides.get(at as usize) else {
            return Ok(false);
        };
        let Some((key, decoded)) = found
            .key
            .and_then(|key| Some((key, self.decoded(key, found.row)?)))
        else {
            return Ok(false);
        };
        let mut value = scratch.take_value(key, types)?;
        let holds = may_hold_references(types, key);
        let written =
            self.write_override(found, (decoded, &mut *value, holds), scratch, rename, out);
        scratch.put_value(key, value);
        written
    }

    /// Writes the override `found`, its decoded value `decoded` copied into `value`, as
    /// `override_text` says; its references renumbered only when `holds` says a value of its
    /// type can hold one.
    fn write_override(
        &self,
        found: &OverrideEntry,
        (decoded, value, holds): (&dyn Reflect, &mut dyn Reflect, bool),
        scratch: &mut ValueScratch,
        rename: &dyn Fn(StableId) -> StableId,
        out: &mut String,
    ) -> Result<bool, ComposeError> {
        copy_value(value, decoded)?;
        let hash = &mut scratch.hash;
        hash.refs.clear();
        hash.ref_numbers.clear();
        let mut numbered = NumberedIds {
            ids: &mut hash.refs,
            numbers: &mut hash.ref_numbers,
        };
        renumber_references(value, holds, &mut |handle| {
            (handle.generation() == VALUE_REFERENCE)
                .then(|| self.value_refs.get(handle.index() as usize).copied())
                .flatten()
                .and_then(|id| numbered.handle_of(rename(id)))
                .unwrap_or(handle)
        })?;
        hash.tree.clear();
        hash.tree.begin_object(StableId::from_bits(0));
        // A value the format cannot write — an empty optional value in a list — cannot be
        // written again: said by `false`, the override unwritable.
        if hash
            .writer
            .write_component(value, &numbered, &mut hash.tree)
            .is_err()
        {
            return Ok(false);
        }
        hash.tree.end_object();
        let tree = &hash.tree;
        let Some(table) = tree.objects().first().and_then(|object| {
            tree.tables(object)
                .iter()
                .find(|table| table.kind() == TableKind::Component)
        }) else {
            return Ok(false);
        };
        if found.kind == OverrideKind::AddComponent {
            out.push('{');
            for (rank, entry) in tree.entries(table).iter().enumerate() {
                out.push_str(if rank == 0 { " " } else { ", " });
                write_key(tree.key(entry), out);
                out.push_str(" = ");
                out.push_str(tree.value(entry));
            }
            out.push_str(" }");
            return Ok(true);
        }
        // The field by the ranks of its path: the first names an entry of the block, the
        // others are walked in its value by the one reader of values, tuples included.
        let mut steps = found.path.steps();
        let Some(field) = steps
            .next()
            .and_then(|first| value.type_desc().fields.get(first as usize))
        else {
            return Ok(false);
        };
        let Some(text) = tree.entry(table, field.name).map(|entry| tree.value(entry)) else {
            return Ok(false);
        };
        let reader = &mut scratch.reader;
        let Some(mut node) = reader.read_value(text) else {
            return Ok(false);
        };
        let mut level = Level::of_field(field);
        for step in steps {
            let Some((inner, inner_level)) = reader.enter(node, level, step) else {
                return Ok(false);
            };
            node = inner;
            level = inner_level;
        }
        reader.write(node, out);
        Ok(true)
    }

    /// Forgets the decoded values of the overrides, kept from one resolution to the next: the
    /// next resolution decodes every override again. Done by the resolution itself when the
    /// types or the migration steps it reads with are others.
    pub fn forget_decoded(&mut self) {
        for column in self.values.iter_mut().flatten() {
            column.clear();
        }
        self.value_refs.clear();
        self.value_ref_numbers.clear();
        self.decoded.clear();
    }

    /// The count of objects.
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Whether the resolution holds no object.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// The object at `index`.
    pub fn object(&self, index: u32) -> Option<ResolvedObject<'_>> {
        self.objects
            .get(index as usize)
            .map(|entry| ResolvedObject {
                resolution: self,
                entry,
            })
    }

    /// The objects, parents before their children.
    pub fn objects(&self) -> impl Iterator<Item = ResolvedObject<'_>> + '_ {
        self.objects.iter().map(move |entry| ResolvedObject {
            resolution: self,
            entry,
        })
    }

    /// The rank of the object of final identity `id`.
    pub fn find(&self, id: StableId) -> Option<u32> {
        self.by_id.get(&id).copied()
    }

    /// The documents it reads: the one resolved first, then each source and inclusion, in
    /// the order they were met. Its dependencies.
    pub fn documents(&self) -> &[DocumentKey] {
        &self.documents
    }

    /// The sources needed and not found open: their instances are projected empty.
    pub fn missing(&self) -> impl Iterator<Item = MissingSource<'_>> + '_ {
        self.missing.iter().map(move |missing| MissingSource {
            kind: missing.kind,
            document: missing.document,
            hint: missing.hint.map(|span| self.text(span)),
            instance: missing.instance,
            under: self
                .objects
                .get(missing.parent as usize)
                .map(|parent| parent.id),
        })
    }

    /// The deferred objects skipped, with everything under them, by final identity.
    pub fn deferred(&self) -> &[StableId] {
        &self.deferred
    }

    /// The objects added under an object of a composition that an override removes, or that
    /// is deferred, by final identity: not projected, they follow it (`004-identites-compositions-et-documents.md` A15.3).
    pub fn held(&self) -> &[StableId] {
        &self.held
    }

    /// The objects of the document resolved added under an object of a composition (an
    /// object whose parent is the derived identity of that object), by final identity, in
    /// the order met; a deferred one too, which is not projected (`004-identites-compositions-et-documents.md` A16.6).
    /// Those of a document included, or of a composition, are not: they are not the
    /// document's to move.
    pub fn added(&self) -> impl ExactSizeIterator<Item = StableId> + '_ {
        self.added.iter().map(|added| added.id)
    }

    /// Calls `each` with each identity the decoded value of the override at `at` names, as
    /// its text writes it; `path` is the buffer of the walk of the value, kept by the caller.
    /// Refused for a reference deeper than a path can name, which no text gives.
    pub(crate) fn override_names(
        &self,
        at: u32,
        path: &mut String,
        each: &mut dyn FnMut(StableId),
    ) -> Result<(), EcsError> {
        let Some(found) = self.overrides.get(at as usize) else {
            return Ok(());
        };
        let Some(value) = found.key.and_then(|key| self.decoded(key, found.row)) else {
            return Ok(());
        };
        // A field: only what it sets, never the rest of the value it was decoded in, whose
        // fields stand at their default (`004-identites-compositions-et-documents.md` A16.15). A path that does not
        // resolve walks the whole value: nothing is missed, and the defaults name only
        // `PLACEHOLDER_ID`, never a copy (`004-identites-compositions-et-documents.md` A16.17).
        let value = if found.kind == OverrideKind::Field && !found.path.is_empty() {
            resolve(value, &found.path).unwrap_or(value)
        } else {
            value
        };
        each_handle_at(
            value,
            (&mut ReferenceJudgments::new(), path),
            &mut |handle, _| {
                if handle.generation() == VALUE_REFERENCE
                    && let Some(&id) = self.value_refs.get(handle.index() as usize)
                {
                    each(id);
                }
            },
        )
    }

    /// The override at `rank`, in the order of `overrides`.
    pub fn override_at(&self, rank: u32) -> Option<OverrideView<'_>> {
        self.view(rank)
    }

    /// Every override met, in the order met.
    pub fn overrides(&self) -> impl Iterator<Item = OverrideView<'_>> + '_ {
        (0..self.overrides.len()).filter_map(move |at| self.view(at as u32))
    }

    /// The overrides kept that do not apply because their target is gone.
    pub fn orphaned(&self) -> impl Iterator<Item = OverrideView<'_>> + '_ {
        self.overrides()
            .filter(|view| matches!(view.state, OverrideState::Orphaned(_)))
    }

    /// What the resolution says: overrides orphaned, sources missing, settings ignored.
    pub fn remarks(&self) -> &Remarks {
        &self.remarks
    }

    /// The changes of the delta of the document (`ResolveContext::delta`) that have no effect:
    /// their target gone, or their table or their value not read.
    pub(crate) fn delta_left(&self) -> u32 {
        let left = self.overrides.iter().filter(|entry| {
            entry.owner == NONE
                && !matches!(
                    entry.state,
                    OverrideState::Applied | OverrideState::Superseded
                )
        });
        t3dd_base::saturated_u32(left.count())
    }

    /// The objects whose final identity another object already had.
    pub fn collisions(&self) -> u32 {
        self.collisions
    }

    /// The objects of the resolution whose origin is the object `origin` of the document
    /// `document`: one per instance that sees it. What a change of a source touches, found
    /// without a walk.
    pub fn affected(&self, document: DocumentKey, origin: StableId) -> Affected<'_> {
        let next = self
            .document_index
            .get(&document.0)
            .and_then(|&at| self.by_origin.get(&(at, origin)))
            .copied()
            .unwrap_or(NONE);
        Affected {
            resolution: self,
            next,
        }
    }

    /// The name of the object at `index`, from its origin.
    pub fn name<'s>(&self, index: u32, sources: &'s dyn CompositionSources) -> Option<&'s str> {
        let entry = self.objects.get(index as usize)?;
        self.document_of(entry, sources).ok()?.name(entry.origin)
    }

    /// Calls `each` with the types of the components of the object at `index`: those of its
    /// origin, less the ones overrides remove, then the ones they add.
    pub fn each_component(
        &self,
        index: u32,
        sources: &dyn CompositionSources,
        scratch: &mut ValueScratch,
        each: &mut dyn FnMut(ComponentKey),
    ) -> Result<(), ComposeError> {
        let (entry, document) = self.entry_and_document(index, sources)?;
        self.presence(entry, document, &mut scratch.keys);
        for &(key, present) in &scratch.keys {
            if present {
                each(key);
            }
        }
        Ok(())
    }

    /// Writes into `out` the value of the component `key` of the object at `index`: its
    /// origin's, or the one an override adds, then the fields its overrides set, from the
    /// weakest to the strongest. Each reference it holds names the final identity of its
    /// target, given to `ids` for a handle: a value of a composition naming an object of its
    /// own document names, from an instance, that object in the same instance. `out` is a
    /// value of the type of `key`, a key of `types`, the freeze the resolution was made with,
    /// which says whether a value of that type can hold a reference: when it cannot, the
    /// value is not walked; a key it does not know is walked. Whether the object has the
    /// component.
    pub fn write_component(
        &self,
        (index, key): (u32, ComponentKey),
        types: &FrozenTypes,
        sources: &dyn CompositionSources,
        scratch: &mut ValueScratch,
        out: &mut dyn Reflect,
        ids: &mut dyn EntityIds,
    ) -> Result<bool, ComposeError> {
        let (entry, document) = self.entry_and_document(index, sources)?;
        let from = Origin {
            entry,
            document,
            sources,
        };
        let holds = may_hold_references(types, key);
        self.write_value(from, (key, holds), &mut scratch.marks, out, ids)
    }

    /// The final identity of the object the document at the depth of `chain` names `id`,
    /// when `id` is derived: an object of an instance of its own, nested. Found in a table of
    /// the identities each document sees, built in `marks` once per resolution, on the first
    /// need (`004-identites-compositions-et-documents.md` A16.3).
    fn composed_id(
        &self,
        (id, derived): (StableId, StableId),
        marks: &mut IdentityMarks,
    ) -> Option<StableId> {
        if !id.is_derived() {
            return None;
        }
        if marks.composed_for != self.generation {
            marks.composed.clear();
            for (index, entry) in self.objects.iter().enumerate() {
                let seen = self.chain(entry.chain);
                for depth in 1..seen.len() {
                    let (prefix, rest) = seen.split_at(depth);
                    let key = derived_id(prefix, derived_id(rest, entry.origin_id));
                    marks
                        .composed
                        .insert(key, u32::try_from(index).unwrap_or(NONE));
                }
            }
            marks.composed_for = self.generation;
        }
        let at = *marks.composed.get(&derived)?;
        self.objects.get(at as usize).map(|entry| entry.id)
    }

    /// Writes the value of the component `key` of the object `from`; `holds` whether a value
    /// of its type can hold a reference, read from the freeze by the caller.
    fn write_value(
        &self,
        from: Origin<'_, '_>,
        (key, holds): (ComponentKey, bool),
        marks: &mut IdentityMarks,
        out: &mut dyn Reflect,
        ids: &mut dyn EntityIds,
    ) -> Result<bool, ComposeError> {
        let Origin {
            entry,
            document,
            sources,
        } = from;
        let chain = self.chain(entry.chain);
        let applied = self.applied_range(entry.applied);
        // The value the fields apply to: the origin's, or the last one added; the fields set
        // before a stronger addition or removal are replaced with it.
        let origin = document.component(entry.origin, key);
        let mut base = origin.map(|_| None);
        let mut fields_from = 0;
        for (rank, &at) in applied.iter().enumerate() {
            let Some(found) = self.applying(at, key) else {
                continue;
            };
            match found.kind {
                OverrideKind::RemoveComponent => {
                    base = None;
                    fields_from = rank + 1;
                }
                OverrideKind::AddComponent => {
                    base = Some(Some(at));
                    fields_from = rank + 1;
                }
                _ => {}
            }
        }
        let Some(base) = base else {
            return Ok(false);
        };
        match base {
            None => {
                let value = origin.ok_or(ComposeError::Stale(entry.id))?;
                copy_value(out, value)?;
                if holds {
                    rewrite(out, &mut |handle| {
                        let id = document
                            .referenced(handle)
                            .ok_or(ComposeError::ReferenceUnmapped(None))?;
                        mapped(ids, self.seen_through(chain, document, id, marks))
                    })?;
                }
            }
            Some(at) => {
                let found = self
                    .overrides
                    .get(at as usize)
                    .ok_or(ComposeError::Stale(entry.id))?;
                let value = self
                    .decoded(key, found.row)
                    .ok_or(ComposeError::Stale(entry.id))?;
                copy_value(out, value)?;
                if holds {
                    self.rewrite_decoded(out, found, (chain, sources), marks, ids)?;
                }
            }
        }
        for &at in applied.get(fields_from..).unwrap_or_default() {
            let Some(found) = self.applying(at, key) else {
                continue;
            };
            if found.kind != OverrideKind::Field {
                continue;
            }
            let value = self
                .decoded(key, found.row)
                .ok_or(ComposeError::Stale(entry.id))?;
            let field = resolve_mut(out, &found.path)?;
            field.set_from(resolve(value, &found.path)?)?;
            if holds {
                self.rewrite_decoded(field, found, (chain, sources), marks, ids)?;
            }
        }
        Ok(true)
    }

    /// Rewrites the references of a part of the decoded value of the override `found`,
    /// numbered by the resolution. They are read as the document the override is written in
    /// sees them, through the start of `chain`, the chain of its target, that leads to it:
    /// the override of an instance is written beside the instance, the one of a variant in
    /// the composition (`004-identites-compositions-et-documents.md` A15.2).
    fn rewrite_decoded(
        &self,
        value: &mut dyn Reflect,
        found: &OverrideEntry,
        (chain, sources): (&[StableId], &dyn CompositionSources),
        marks: &mut IdentityMarks,
        ids: &mut dyn EntityIds,
    ) -> Result<(), ComposeError> {
        let length = if found.variant {
            found.level
        } else {
            found.level.saturating_sub(1)
        };
        let chain = chain.get(..length as usize).unwrap_or(chain);
        // Written in the document resolved, the override names what it names: that document
        // is not read, and may be the one a detachment changes.
        let document = if chain.is_empty() {
            None
        } else {
            let key = self
                .documents
                .get(found.document as usize)
                .copied()
                .ok_or(ComposeError::ReferenceUnmapped(None))?;
            Some(
                sources
                    .document(key)
                    .ok_or(ComposeError::DocumentNotFound(key))?,
            )
        };
        rewrite(value, &mut |handle| {
            let id = (handle.generation() == VALUE_REFERENCE)
                .then(|| self.value_refs.get(handle.index() as usize).copied())
                .flatten()
                .ok_or(ComposeError::ReferenceUnmapped(None))?;
            let id = match document {
                Some(document) => self.seen_through(chain, document, id, marks),
                None => id,
            };
            mapped(ids, id)
        })
    }

    /// The final identity of the object `id` a value of `document` names, seen through
    /// `chain`: an object of the same document is seen in the same instance, and so is an
    /// object of a document it includes, projected there; any other stays itself
    /// (`003-architecture-format-et-migration.md` A14.6, `004-identites-compositions-et-documents.md` A15.2).
    fn seen_through(
        &self,
        chain: &[StableId],
        document: &Document,
        id: StableId,
        marks: &mut IdentityMarks,
    ) -> StableId {
        if chain.is_empty() {
            return id;
        }
        let derived = derived_id(chain, id);
        if document.find(id).is_some() || self.by_id.contains_key(&derived) {
            return derived;
        }
        // An object of an instance nested in the document: its identity there is derived.
        self.composed_id((id, derived), marks).unwrap_or(id)
    }

    /// The fingerprint of the content of the object at `index` (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.17):
    /// its identity, name and parent, then each of its components, by stable name, in
    /// canonical text, overrides applied, references by the final identity of their target.
    /// The same content gives the same fingerprint on every machine; a cook redoes only the
    /// objects whose fingerprint changed. Once its buffers have grown, a fingerprint allocates
    /// only what the values themselves hold.
    pub fn content_hash(
        &self,
        index: u32,
        sources: &dyn CompositionSources,
        types: &FrozenTypes,
        scratch: &mut ValueScratch,
    ) -> Result<ContentHash, ComposeError> {
        let (entry, document) = self.entry_and_document(index, sources)?;
        let mut keys = core::mem::take(&mut scratch.keys);
        self.presence(entry, document, &mut keys);
        keys.retain(|&(_, present)| present);
        keys.sort_unstable_by(|(a, _), (b, _)| types.name_of(*a).cmp(types.name_of(*b)));
        let from = Origin {
            entry,
            document,
            sources,
        };
        let hashed = self.hash_object(from, &keys, types, scratch);
        scratch.keys = keys;
        hashed
    }

    /// The fingerprint of the object `from`, whose types are `keys`, in their order.
    fn hash_object(
        &self,
        from: Origin<'_, '_>,
        keys: &[(ComponentKey, bool)],
        types: &FrozenTypes,
        scratch: &mut ValueScratch,
    ) -> Result<ContentHash, ComposeError> {
        let Origin {
            entry, document, ..
        } = from;
        let hash = &mut scratch.hash;
        hash.tree.clear();
        hash.refs.clear();
        hash.ref_numbers.clear();
        hash.tree.begin_object(entry.id);
        if let Some(name) = document.name(entry.origin) {
            hash.tree.push_text("name", name);
        }
        if let Some(parent) = self.objects.get(entry.parent as usize) {
            let mut text = [0_u8; t3dd_base::STABLE_ID_TEXT_BYTES];
            parent.id.write_text(&mut text);
            hash.tree
                .push_text("parent", core::str::from_utf8(&text).unwrap_or_default());
        }
        for &(key, _) in keys {
            let mut value = scratch.take_value(key, types)?;
            let hash = &mut scratch.hash;
            let mut refs = NumberedIds {
                ids: &mut hash.refs,
                numbers: &mut hash.ref_numbers,
            };
            let written = self
                .write_value(
                    from,
                    (key, may_hold_references(types, key)),
                    &mut scratch.marks,
                    &mut *value,
                    &mut refs,
                )
                .and_then(|_| {
                    hash.writer
                        .write_component(&*value, &refs, &mut hash.tree)
                        .map(|_| ())
                        .map_err(ComposeError::from)
                });
            scratch.put_value(key, value);
            written?;
        }
        let mut hasher = ContentHasher::new();
        hasher.update(scratch.hash.tree.text.as_bytes());
        Ok(hasher.finish())
    }

    /// The types of the components of the resolution, each once, in the order of their keys,
    /// into `out` (emptied first): with their versions and shapes, what a reader of the
    /// resolved form checks it has the same code for.
    pub fn types_used(
        &self,
        sources: &dyn CompositionSources,
        scratch: &mut ValueScratch,
        out: &mut Vec<ComponentKey>,
    ) -> Result<(), ComposeError> {
        out.clear();
        // The objects of one document come in runs: it is looked for once per run.
        let mut open: Option<(u32, &Document)> = None;
        for entry in &self.objects {
            let document = match open {
                Some((rank, document)) if rank == entry.document => document,
                _ => {
                    let document = self.document_of(entry, sources)?;
                    open = Some((entry.document, document));
                    document
                }
            };
            self.presence(entry, document, &mut scratch.keys);
            out.extend(
                scratch
                    .keys
                    .iter()
                    .filter(|&&(_, present)| present)
                    .map(|&(key, _)| key),
            );
        }
        out.sort_unstable();
        out.dedup();
        Ok(())
    }

    /// The override at `at`, when it applies to a component of type `key`.
    fn applying(&self, at: u32, key: ComponentKey) -> Option<&OverrideEntry> {
        self.overrides
            .get(at as usize)
            .filter(|found| found.state == OverrideState::Applied && found.key == Some(key))
    }

    /// The decoded value at `row` of the column of `key`.
    fn decoded(&self, key: ComponentKey, row: u32) -> Option<&dyn Reflect> {
        self.values.get(usize::from(key.raw()))?.as_ref()?.row(row)
    }

    /// The types of `entry` and whether each is there, into `keys`: those of its origin, then
    /// the ones its overrides add, each changed by the overrides in their order.
    pub(crate) fn presence(
        &self,
        entry: &ObjectEntry,
        document: &Document,
        keys: &mut Vec<(ComponentKey, bool)>,
    ) {
        keys.clear();
        keys.extend(document.component_keys(entry.origin).map(|key| (key, true)));
        for &at in self.applied_range(entry.applied) {
            let Some(found) = self.overrides.get(at as usize) else {
                continue;
            };
            let (Some(key), OverrideState::Applied) = (found.key, found.state) else {
                continue;
            };
            let present = match found.kind {
                OverrideKind::AddComponent => true,
                OverrideKind::RemoveComponent => false,
                _ => continue,
            };
            match keys.iter_mut().find(|(known, _)| *known == key) {
                Some(slot) => slot.1 = present,
                None => keys.push((key, present)),
            }
        }
    }

    fn entry_and_document<'s>(
        &self,
        index: u32,
        sources: &'s dyn CompositionSources,
    ) -> Result<(&ObjectEntry, &'s Document), ComposeError> {
        let entry = self
            .objects
            .get(index as usize)
            .ok_or(ComposeError::NoSuchObject(index))?;
        Ok((entry, self.document_of(entry, sources)?))
    }

    /// The document `entry` comes from: stale when the resolution no longer knows it, not
    /// found when `sources` no longer hold it.
    fn document_of<'s>(
        &self,
        entry: &ObjectEntry,
        sources: &'s dyn CompositionSources,
    ) -> Result<&'s Document, ComposeError> {
        let key = self
            .documents
            .get(entry.document as usize)
            .copied()
            .ok_or(ComposeError::Stale(entry.id))?;
        sources
            .document(key)
            .ok_or(ComposeError::DocumentNotFound(key))
    }

    pub(crate) fn chain(&self, (start, end): (u32, u32)) -> &[StableId] {
        self.chains
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }

    pub(crate) fn applied_range(&self, (start, end): (u32, u32)) -> &[u32] {
        self.applied
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }

    /// Writes the key of the decoded value of `entry` into `decoded`: one of its own for an
    /// override waiting, decoded for a detachment's plan.
    pub(crate) fn key_decoded(&mut self, entry: &OverrideEntry, waiting: bool) {
        let Self { texts, decoded, .. } = self;
        let text = |span: Span| {
            texts
                .get(span.start as usize..span.end as usize)
                .unwrap_or_default()
        };
        decoded.key_of(
            (entry.kind, waiting),
            [text(entry.component), text(entry.field), text(entry.value)],
        );
    }

    pub(crate) fn text(&self, span: Span) -> &str {
        self.texts
            .get(span.start as usize..span.end as usize)
            .unwrap_or_default()
    }

    /// Stores a text; its span. Refused (`FileTooLarge`) when the texts of the resolution, which
    /// come from every document it reads, would end past their 32-bit offsets.
    pub(crate) fn store(&mut self, text: &str) -> Result<Span, SceneError> {
        let range = range_after(self.texts.len(), text.len()).ok_or(SceneError::FileTooLarge)?;
        self.texts.push_str(text);
        Ok(Span {
            start: range.start,
            end: range.start + range.len,
        })
    }

    pub(crate) fn view(&self, at: u32) -> Option<OverrideView<'_>> {
        let found = self.overrides.get(at as usize)?;
        Some(OverrideView {
            owner: self.objects.get(found.owner as usize)?.id,
            document: *self.documents.get(found.document as usize)?,
            from_variant: found.variant,
            target: self.text(found.target),
            target_id: found.target_id,
            component: self.text(found.component),
            field: self.text(found.field),
            kind: found.kind,
            state: found.state,
        })
    }

    /// Counts one step of a walk, for the tests.
    #[inline]
    fn step(&self) {
        #[cfg(test)]
        self.steps.set(self.steps.get() + 1);
    }
}

/// The objects of one origin, one per instance that sees it.
pub struct Affected<'r> {
    resolution: &'r Resolution,
    next: u32,
}

impl Iterator for Affected<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        let at = self.next;
        let entry = self.resolution.objects.get(at as usize)?;
        self.resolution.step();
        self.next = entry.next_same_origin;
        Some(at)
    }
}

/// The final identity of `id`, seen through `chain`: itself under no instance, derived from
/// the chain otherwise.
pub(crate) fn final_id(chain: &[StableId], id: StableId) -> StableId {
    if chain.is_empty() {
        id
    } else {
        derived_id(chain, id)
    }
}

/// What one text of an override decoded to: its type, its row in the column of its type, the
/// path of its field, and its state when it does not apply.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Decoded {
    pub(crate) key: Option<ComponentKey>,
    pub(crate) row: u32,
    pub(crate) path: t3dd_base::FieldPath,
    pub(crate) state: OverrideState,
    /// The last decoding that used it.
    pub(crate) epoch: u32,
}

/// Fixed (structure): the texts the key of a decoded override is made of: its component, its
/// field and its value.
const OVERRIDE_TEXTS: usize = 3;

/// The texts of the overrides decoded, each once: by its kind and its texts, what it decoded
/// to. Kept by the resolution from one to the next; a text that changes is a new one, and
/// those no resolution uses any more go when they outnumber those used.
#[derive(Default)]
pub(crate) struct DecodedTexts {
    index: FastMap<String, u32>,
    pub(crate) entries: Vec<Decoded>,
    /// The key of the override being looked for.
    pub(crate) key: String,
    /// The count of decodings, to tell the entries used by the last one; 0 is never a decoding.
    pub(crate) epoch: u32,
    /// What the values were decoded with: the stamps of the types and of the migration steps
    /// (`004-identites-compositions-et-documents.md` A16.1).
    pub(crate) made_with: Option<(u64, u64)>,
    /// The count of texts read since it was made.
    pub(crate) reads: u64,
    /// The buffers of a compaction, kept from one to the next: the new rank of each entry
    /// (`NONE`: gone), where the rows of each column start in `row_entries`, the entry that
    /// owns each row, the references numbered again, the types walked for references.
    pub(crate) renumber: Vec<u32>,
    starts: Vec<usize>,
    row_entries: Vec<u32>,
    refs: Vec<StableId>,
    numbers: FastMap<StableId, u32>,
}

impl DecodedTexts {
    /// Forgets every text, not what the values were decoded with.
    fn clear(&mut self) {
        self.index.clear();
        self.entries.clear();
        self.key.clear();
    }

    /// Writes into `key` the key of an override of kind `kind` and texts `texts`: each text
    /// after its length, so that no two sets of texts share a key.
    pub(crate) fn key_of(
        &mut self,
        (kind, waiting): (OverrideKind, bool),
        [component, field, value]: [&str; OVERRIDE_TEXTS],
    ) {
        self.key.clear();
        self.key.push(match (kind, waiting) {
            (OverrideKind::AddComponent, false) => 'a',
            (OverrideKind::AddComponent, true) => 'A',
            (_, false) => 'f',
            (_, true) => 'F',
        });
        // The last text runs to the end: only the first two need their length. Written
        // digit by digit, without the machinery of formatting (`004-identites-compositions-et-documents.md` A16.9).
        for text in [component, field] {
            push_decimal(text.len(), &mut self.key);
            self.key.push(':');
            self.key.push_str(text);
        }
        self.key.push_str(value);
    }

    /// Keeps the entries `renumber` says, the others gone, each renumbered: `renumber` gives,
    /// by entry, its new rank, or `NONE`.
    fn retain_renumbered(&mut self) {
        let keep = &self.renumber;
        self.index.retain(|_, at| match keep.get(*at as usize) {
            Some(&new) if new != NONE => {
                *at = new;
                true
            }
            _ => false,
        });
        let mut rank = 0;
        self.entries.retain(|_| {
            let kept = keep.get(rank).is_some_and(|&new| new != NONE);
            rank += 1;
            kept
        });
    }

    /// Opens a new decoding: the next epoch. Past the last one, every entry is marked as used
    /// by none and the count starts again, so that an entry unused for 2³² decodings is never
    /// taken for one used by this decoding.
    pub(crate) fn next_epoch(&mut self) {
        if let Some(next) = self.epoch.checked_add(1) {
            self.epoch = next;
            return;
        }
        for entry in &mut self.entries {
            entry.epoch = 0;
        }
        self.epoch = 1;
    }

    /// The entry of the key written last.
    pub(crate) fn find(&self) -> Option<u32> {
        self.index.get(self.key.as_str()).copied()
    }

    /// Keeps `decoded` under the key written last: a text decoded for the first time.
    pub(crate) fn insert(&mut self, decoded: Decoded) {
        let at = t3dd_base::saturated_u32(self.entries.len());
        self.entries.push(decoded);
        self.index.insert(self.key.clone(), at);
    }
}

/// Pushes the decimal digits of `length` onto `out`: no machinery of formatting.
pub(crate) fn push_decimal(length: usize, out: &mut String) {
    let mut digits = [0_u8; DECIMAL_64_BYTES];
    let written = write_unsigned_decimal(u64::try_from(length).unwrap_or(u64::MAX), &mut digits);
    push_ascii(digits.get(..written).unwrap_or_default(), out);
}

/// An object of a resolution, the document its origin lies in, and the open sources.
#[derive(Clone, Copy)]
struct Origin<'e, 's> {
    entry: &'e ObjectEntry,
    document: &'s Document,
    sources: &'s dyn CompositionSources,
}

/// Rewrites every reference to an entity `value` holds by what `map` gives for it, through
/// the walk of the document; the first refusal of `map` is the answer. Its callers have read
/// first, from the freeze, that a value of its type can hold a reference.
fn rewrite(
    value: &mut dyn Reflect,
    map: &mut dyn FnMut(RawHandle) -> Result<RawHandle, ComposeError>,
) -> Result<(), ComposeError> {
    let mut refused = None;
    let walked = renumber_references(value, true, &mut |handle| match map(handle) {
        Ok(mapped) => mapped,
        Err(error) => {
            refused.get_or_insert(error);
            handle
        }
    });
    // The first refusal of `map`, met before the walk was refused, is the answer.
    if let Some(error) = refused {
        return Err(error);
    }
    walked.map_err(ComposeError::from)
}

/// Whether a value of the type of `key` can hold a reference, read from the freeze `types`:
/// a key outside its table, a type it does not know, says yes and is walked, so that no
/// reference is missed (`004-identites-compositions-et-documents.md` A16.16, `005-projection-chargement-et-enregistrement.md` A25.1).
pub(crate) fn may_hold_references(types: &FrozenTypes, key: ComponentKey) -> bool {
    usize::from(key.raw()) >= types.len() || types.may_hold_references(key)
}

/// The handle `ids` gives for `id`.
fn mapped(ids: &mut dyn EntityIds, id: StableId) -> Result<RawHandle, ComposeError> {
    ids.handle_of(id)
        .ok_or(ComposeError::ReferenceUnmapped(Some(id)))
}

/// A numbering of identities, both ways: those the decoded values of the overrides refer
/// to, or those of the values of an object being fingerprinted.
pub(crate) struct NumberedIds<'a> {
    pub(crate) ids: &'a mut Vec<StableId>,
    pub(crate) numbers: &'a mut FastMap<StableId, u32>,
}

impl EntityIds for NumberedIds<'_> {
    fn handle_of(&mut self, id: StableId) -> Option<RawHandle> {
        let next = u32::try_from(self.ids.len()).ok()?;
        let number = *self.numbers.entry(id).or_insert(next);
        if number == next {
            self.ids.push(id);
        }
        Some(RawHandle::new(number, VALUE_REFERENCE))
    }

    fn id_of(&self, handle: RawHandle) -> Option<StableId> {
        (handle.generation() == VALUE_REFERENCE)
            .then(|| self.ids.get(handle.index() as usize).copied())
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_ecs::TypeRegistry;

    use super::*;
    use crate::compose::{ResolveContext, ResolveLimits, Resolver, ValueScratch};
    use crate::document::{Thing, things};
    use crate::migrate::MigrationRegistry;
    use crate::test_support::{Shelf, open_document};

    #[test]
    fn a_decoding_begun_again_leaves_nothing_of_the_first() -> Outcome {
        let types = things()?;
        let key = types.type_by_name("test.thing")?;
        let mut column = types.decl(key)?.detached();
        column.push_reflected(&Thing { level: 1 })?;
        let mut out = Resolution::new();
        out.values.push(Some(column));
        let (first, second) = (StableId::from_parts(1, 1), StableId::from_parts(1, 2));
        out.value_refs.push(first);
        out.value_ref_numbers.insert(first, 0);
        let before = out.decoded_room();
        if let Some(Some(column)) = out.values.first_mut() {
            column.push_reflected(&Thing { level: 2 })?;
        }
        out.value_refs.push(second);
        out.value_ref_numbers.insert(second, 1);
        out.rewind_decoded(&before);
        let rows = out.values.first().and_then(Option::as_ref);
        assert_eq!(rows.map(|column| column.len()), Some(1));
        assert_eq!(out.value_refs, [first]);
        assert!(!out.value_ref_numbers.contains_key(&second));
        Ok(())
    }

    /// A source closed after the resolution is said not found, by the reading of the types
    /// of the whole resolution and by the one of a single object alike.
    #[test]
    fn a_source_closed_after_the_resolution_is_not_found() -> Outcome {
        let types = TypeRegistry::new().freeze()?;
        let migrations = MigrationRegistry::new();
        let source = "format = \"t3dd.scene.v1\"\nid = \"00000000000000aa-0000000000000001\"\n\n[[object]]\nid = \"00000000000000aa-0000000000000010\"\norder = \"a0\"\n";
        let level = "format = \"t3dd.scene.v1\"\nid = \"00000000000000bb-0000000000000001\"\n\n[[object]]\nid = \"00000000000000bb-0000000000000010\"\norder = \"a0\"\ninstance_of = { document = \"00000000000000aa-0000000000000001\" }\n";
        let source_key = DocumentKey(StableId::from_parts(0xaa, 1));
        let level_key = DocumentKey(StableId::from_parts(0xbb, 1));
        let both = Shelf(vec![
            open_document(source, &types, &migrations)?.0,
            open_document(level, &types, &migrations)?.0,
        ]);
        let context = ResolveContext {
            sources: &both,
            types: &types,
            migrations: &migrations,
            limits: ResolveLimits::default(),
            expanded: &[],
            delta: None,
        };
        let mut resolution = Resolution::new();
        Resolver::new().resolve(level_key, &context, &mut resolution)?;
        let mut scratch = ValueScratch::new();
        let mut used = Vec::new();
        resolution.types_used(&both, &mut scratch, &mut used)?;
        let from_source = resolution
            .objects()
            .position(|object| object.document() == source_key)
            .and_then(|at| u32::try_from(at).ok())
            .ok_or("an object of the source")?;
        resolution.each_component(from_source, &both, &mut scratch, &mut |_| {})?;
        // The source closed: only the level is left.
        let level_only = Shelf(vec![open_document(level, &types, &migrations)?.0]);
        assert_eq!(
            resolution.types_used(&level_only, &mut scratch, &mut used),
            Err(ComposeError::DocumentNotFound(source_key))
        );
        assert_eq!(
            resolution.each_component(from_source, &level_only, &mut scratch, &mut |_| {}),
            Err(ComposeError::DocumentNotFound(source_key))
        );
        Ok(())
    }

    /// A text left unused while the count of decodings goes round is not taken for one used.
    #[test]
    fn a_text_unused_for_a_whole_round_of_decodings_stays_unused() {
        let mut decoded = DecodedTexts::default();
        decoded.next_epoch();
        decoded.insert(Decoded {
            key: None,
            row: NONE,
            path: t3dd_base::FieldPath::EMPTY,
            state: OverrideState::Unreadable,
            epoch: decoded.epoch,
        });
        // A whole round of decodings later, none of them using it: the count back where it was.
        decoded.epoch = u32::MAX;
        decoded.next_epoch();
        decoded.next_epoch();
        assert!(
            decoded
                .entries
                .iter()
                .all(|entry| entry.epoch != decoded.epoch),
            "no decoding used it since"
        );
    }
}
