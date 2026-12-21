//! The document in memory (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md §6): a dense table of object records indexed by
//! a generational slot, an index from identity to object, one typed column per type of
//! component, and, for the few objects that have them, what the code does not know (kept
//! blocks, unknown fields), comments, and the keys and tables the document does not read
//! (overrides, tracks, metadata, reserved keys), held by syntax. No `Rc` nor `Arc`: objects
//! name each other by slot and by identity; every text lives in one buffer.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU64, Ordering};

use std::sync::OnceLock;

use t3dd_base::{FieldPath, RawHandle, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_collections::{BitSet, FastMap, FastSet};
use t3dd_command::Revision;
use t3dd_ecs::{ComponentKey, DetachedColumn, EcsError, FrozenTypes};
use t3dd_reflect::Reflect;

use crate::document::error::DocumentError;
use crate::document::referrers::Referrers;
use crate::document::snapshot::{ChangeWatch, IdPlace, MigratedOrigins};
use crate::document::walk::renumber_held;
use crate::format::syntax::SourceTree;
use crate::format::syntax::value::to_u32;
use crate::format::{EntityIds, KeptReason, SourceSpot};
use crate::settings::SceneDocumentsSettings;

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
    /// Fixed (structure): the slot holds an object, the lowest bit of the flags.
    pub(crate) const LIVE: u32 = 1;
    /// The object has a name.
    pub(crate) const NAMED: u32 = 1 << 1;
    /// Its identity is twice in the document: read only.
    pub(crate) const DUPLICATE: u32 = 1 << 2;
    /// The slot reached its last generation: never given again.
    pub(crate) const RETIRED: u32 = 1 << 3;
    /// The texts of its kept blocks, unknown fields and comments may be shared with a copy,
    /// or with its source: they live while the other does, and are no dead room when it goes.
    /// Set by a copy that shares them, cleared by a compaction that finds no text shared.
    pub(crate) const SHARED_TEXTS: u32 = 1 << 4;
    /// Its name may be shared with a copy, or with its source, the same way. Cleared too when
    /// it takes a new name.
    pub(crate) const SHARED_NAME: u32 = 1 << 5;
    /// Its order key may be shared with a copy, or with its source (the copy of an object
    /// under a source keeps its key), the same way. Cleared too when it takes a new key.
    pub(crate) const SHARED_ORDER: u32 = 1 << 6;
    /// Every mark of a shared text: what a compaction that finds none clears.
    pub(crate) const SHARED: u32 = SHARED_TEXTS | SHARED_NAME | SHARED_ORDER;
}

/// Fixed (structure): the revision a reading gives its records: no change stamps it, the revisions of the document
/// starting after it; a record at `AS_READ` is as its file had it (`scene.save.migrate`).
pub(crate) const AS_READ: u64 = 0;

/// The first revision a document carries, the revision `Revision(0)` says.
const FIRST_REVISION: u64 = AS_READ + 1;

/// The public revision of a raw one, counted from `FIRST_REVISION`; a record at `AS_READ` says
/// the first.
fn public_revision(raw: u64) -> Revision {
    Revision(raw.saturating_sub(FIRST_REVISION))
}

/// One object: eighty bytes (its identity aligned on sixteen), its values in the columns.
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
    /// Its children, linked both ways in their order (`siblings`): the first child, the next
    /// and the previous sibling — the first child's previous is the last child.
    pub(crate) first_child: u32,
    pub(crate) next_sibling: u32,
    pub(crate) prev_sibling: u32,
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

/// The values of one type of component: a typed column, the object of each row, and whether
/// a value of its type can hold a reference to an object, read from the freeze of the types
/// when the column is born (`FrozenTypes::may_hold_references`): a fact of its own type only,
/// which the column never has to read again while it lives.
pub(crate) struct Column {
    pub(crate) values: Box<dyn DetachedColumn>,
    pub(crate) owners: Vec<u32>,
    pub(crate) holds_references: bool,
}

/// What few objects have.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ObjectAux {
    /// Its object; `NONE` once the object is removed and the entry emptied: a compaction of
    /// the rare buffers walks these entries, never every object.
    pub(crate) owner: u32,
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
        owner: NONE,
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

/// A block kept outside any object (an object whose keys cannot be read), and the object it
/// followed in its file: written back after it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LooseBlock {
    pub(crate) block: KeptEntry,
    /// The object before it in the file; `None` before every object.
    pub(crate) after: Option<StableId>,
    /// Among the objects of the identity `after` — a file may hold one twice —, the rank of
    /// the one it followed, in the order of the records.
    pub(crate) twin: u32,
    /// How many times another object took the identity `after` since the one it followed went
    /// away: past 0, it follows no object of that identity.
    pub(crate) past: u32,
    /// The shard file it was read from, where it stays; `NONE` for the file of the document.
    pub(crate) shard: u32,
}

impl LooseBlock {
    /// Follows a change of identities: the object of the identity `after` now has `moved`
    /// (`None`: it keeps it, or is gone), and another object took `after` (`taken`). The change
    /// the other way round gives back what it was.
    pub(crate) fn follow(&mut self, moved: Option<StableId>, taken: bool) {
        if self.past == 0
            && let Some(to) = moved
        {
            self.after = Some(to);
            return;
        }
        self.past = self
            .past
            .saturating_sub(u32::from(moved.is_some()))
            .saturating_add(u32::from(taken));
    }
}

/// A comment that ends a file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TailComment {
    pub(crate) text: TextRange,
    /// The shard file it ends; `NONE` for the file of the document.
    pub(crate) shard: u32,
}

/// Who holds a key of source, by the hash of its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyHolder {
    /// The record of the one object that holds it (or held it, when it was removed since).
    One(u32),
    /// Several objects, or two keys of one hash: a walk of the auxiliary records finds them.
    Several,
}

/// The hash a key of source is held under.
pub(crate) fn source_key_hash(key: &str) -> u64 {
    use core::hash::BuildHasher;
    t3dd_collections::FastHash::default().hash_one(key)
}

/// The range of a text of `len` bytes added after `held` bytes: `None` when it would end past
/// the 32-bit offsets of the texts.
pub(crate) fn range_after(held: usize, len: usize) -> Option<TextRange> {
    let end = held.checked_add(len)?;
    u32::try_from(end).ok()?;
    Some(TextRange {
        start: u32::try_from(held).ok()?,
        len: u32::try_from(len).ok()?,
    })
}

/// Fixed (structure): how many times more room than entries a map of the work keeps when it
/// is emptied: past it, the room of one large change is given back, so that each small change
/// after it empties a small map, not the room of the large one.
const MAP_ROOM_KEPT: usize = 8;

/// Empties `map`, its room kept for the next change of the same size. A map that holds far
/// fewer entries than its room — a large change came before a small one — is made again to
/// the size of the small one: emptying costs its room, not its entries.
pub(crate) fn empty_map<K: Eq + core::hash::Hash, V>(map: &mut FastMap<K, V>) {
    let len = map.len();
    map.clear();
    if len > 0 && map.capacity() > len.saturating_mul(MAP_ROOM_KEPT) {
        map.shrink_to(len);
    }
}

/// The holders of each text a copy shares with its source, by its range (start, length).
pub(crate) type SharedTexts = FastMap<(u32, u32), u32>;

/// The room of the buffers no live object uses any more, by buffer: what the compaction
/// gives back once it passes the room in use.
#[derive(Debug, Default)]
pub(crate) struct Waste {
    pub(crate) texts: usize,
    pub(crate) links: usize,
    pub(crate) aux: usize,
    pub(crate) kept: usize,
    pub(crate) unknown: usize,
    pub(crate) comments: usize,
    pub(crate) syntax: usize,
    /// The bytes of the text of the syntax no entry holds any more: the values a path hint
    /// replaced, weighed against the length of that text.
    pub(crate) syntax_text: usize,
    /// The holders of each shared text: it dies with the last of them. Their compaction moves
    /// the text and keeps its holders.
    pub(crate) holders: SharedTexts,
    /// The bytes these shared texts take more once each holder has its own.
    pub(crate) repeated: usize,
}

impl Waste {
    /// No room counted dead, no text shared: the capacity of its map kept.
    pub(crate) fn forget(&mut self) {
        let mut holders = core::mem::take(&mut self.holders);
        empty_map(&mut holders);
        *self = Self {
            holders,
            ..Self::default()
        };
    }

    /// Notes one more holder of the text `range`, now shared: its source and its copy at the
    /// first copy.
    pub(crate) fn hold(&mut self, range: TextRange) {
        if range.len > 0 {
            let holders = self.holders.entry((range.start, range.len)).or_insert(1);
            *holders = holders.saturating_add(1);
            self.repeated = self.repeated.saturating_add(range.len as usize);
        }
    }

    /// Takes the shared texts as a compaction `placed` them: where each went, and its holders.
    pub(crate) fn share_again(&mut self, placed: &FastMap<(u32, u32), (TextRange, u32)>) {
        empty_map(&mut self.holders);
        self.repeated = 0;
        for &(range, holders) in placed.values() {
            let more = holders.saturating_sub(1);
            if more > 0 {
                self.holders.insert((range.start, range.len), holders);
                let bytes = (range.len as usize).saturating_mul(more as usize);
                self.repeated = self.repeated.saturating_add(bytes);
            }
        }
    }

    /// Counts the text `range` one holder lets go: dead when it held it alone — the text is
    /// not `shared`, or that holder is the last of its holders.
    pub(crate) fn let_go(&mut self, shared: bool, range: TextRange) {
        if shared
            && range.len > 0
            && let Some(holders) = self.holders.get_mut(&(range.start, range.len))
        {
            *holders = holders.saturating_sub(1);
            if *holders > 0 {
                self.repeated = self.repeated.saturating_sub(range.len as usize);
                return;
            }
            self.holders.remove(&(range.start, range.len));
        }
        self.texts += range.len as usize;
    }
}

/// The buffers of the changes and the lookups of a document, their capacity kept from one to
/// the next: a second change of the same size allocates nothing.
#[derive(Default)]
pub(crate) struct Work {
    /// The records of a subtree, parents first.
    pub(crate) subtree: Vec<u32>,
    /// The sources of a copy that no other source holds.
    pub(crate) tops: Vec<u32>,
    /// The marks of a copy, by record: only the records of the copy have one.
    pub(crate) marks: FastMap<u32, u8>,
    /// The copy of each record copied.
    pub(crate) placed: FastMap<u32, u32>,
    /// The new identity of each object copied.
    pub(crate) new_ids: FastMap<StableId, StableId>,
    /// The numbers taken among siblings, for a free name.
    pub(crate) taken: Vec<bool>,
    /// One value of each type, copied out of its column then into it again.
    pub(crate) columns: Vec<Option<Box<dyn DetachedColumn>>>,
    /// Per type: whether its values copy (`UNKNOWN`, `YES`, `NO`).
    pub(crate) copies: Vec<u8>,
    /// The keys and tables of an object, copied out of the document then into it again.
    pub(crate) syntax: SourceTree,
    /// The siblings whose order keys are renewed.
    pub(crate) siblings: Vec<u32>,
    /// One copy per type of component, by the rank of its key, for a field written through a
    /// copy of its component (`Document::set_field`): kept, so that a write of each frame
    /// allocates nothing; dropped with the types (`Document::clear`).
    pub(crate) scratch: Vec<Option<Box<dyn DetachedColumn>>>,
    /// The path of a field and a subject, for the walks of the references.
    pub(crate) walk_path: String,
    pub(crate) walk_subject: String,
    /// The values that name an object being removed: their object and their type.
    pub(crate) referring: Vec<(u32, ComponentKey)>,
    /// The identities a value given whole names, read once by `Document::set_component`
    /// before anything changes, then counted in the index of who refers to whom.
    pub(crate) named: Vec<StableId>,
    /// The order keys a renewal replaced: the record, its generation, the old key in
    /// `renewed_text`.
    pub(crate) renewed: Vec<(u32, NonZeroU32, u32, u32)>,
    pub(crate) renewed_text: String,
    /// The new keys of a renewal, end to end, each as a range: the bounds first and last.
    pub(crate) spread_text: String,
    pub(crate) spread: Vec<(u32, u32)>,
    /// The spans of keys still to split, and a key being made.
    pub(crate) spans: Vec<(u32, u32)>,
    pub(crate) spread_key: String,
    /// The records whose place in the hierarchy the end of a save under another path takes
    /// again, the records whose ancestors it climbed (a bit each), and the places of the
    /// identities written in the texts of an object it takes again (`take_renewed`).
    pub(crate) kin: Vec<u32>,
    pub(crate) climbed: BitSet,
    pub(crate) id_places: Vec<IdPlace>,
    /// The buffers of the last compaction, kept for the next one.
    pub(crate) spare_texts: String,
    /// Where the last compaction of the texts put each shared one, and its holders there.
    pub(crate) placed_texts: FastMap<(u32, u32), (TextRange, u32)>,
    pub(crate) spare_links: Vec<Link>,
    pub(crate) spare_aux: Vec<ObjectAux>,
    pub(crate) spare_kept: Vec<KeptEntry>,
    pub(crate) spare_unknown: Vec<UnknownEntry>,
    pub(crate) spare_comments: Vec<CommentEntry>,
    pub(crate) spare_syntax: SourceTree,
    pub(crate) spare_references: References,
}

/// Fixed (structure): not yet known, for a mark per type, the first of its three states.
pub(crate) const UNKNOWN: u8 = 0;
/// Fixed (structure): yes, for a mark per type, the second of its three states.
pub(crate) const YES: u8 = 1;
/// Fixed (structure): no, for a mark per type, the third of its three states.
pub(crate) const NO: u8 = 2;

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

/// The number the next content of a document takes (`Document::generation`).
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// A number of content no document took before.
pub(crate) fn fresh_generation() -> u64 {
    NEXT_GENERATION.fetch_add(1, Ordering::Relaxed)
}

/// The generation of a reference: the only one.
const REFERENCE_GENERATION: NonZeroU32 = NonZeroU32::MIN;

impl References {
    pub(crate) fn clear(&mut self) {
        self.ids.clear();
        empty_map(&mut self.numbers);
    }

    /// The reference to `id`, numbered at its first use.
    pub(crate) fn handle_of_id(&mut self, id: StableId) -> RawHandle {
        let next = t3dd_base::saturated_u32(self.ids.len());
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

    /// Gives each reference `value` holds the number `to` has for the identity it names here;
    /// a reference this table does not know stays as it is. `holds`: whether a value of its
    /// type can hold one (the fact its column keeps); when it cannot, nothing is walked.
    pub(crate) fn renumber(&self, value: &mut dyn Reflect, holds: bool, to: &mut References) {
        self.renumber_mapped(value, holds, to, |id| id);
    }

    /// As `renumber`, each identity named given first to `map`: the identity `to` numbers.
    pub(crate) fn renumber_mapped(
        &self,
        value: &mut dyn Reflect,
        holds: bool,
        to: &mut References,
        map: impl Fn(StableId) -> StableId,
    ) {
        renumber_held(value, holds, &mut |handle| {
            self.id_of_handle(handle)
                .map_or(handle, |id| to.handle_of_id(map(id)))
        });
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

/// A count of the steps of the walks the tests read: atomic, so that a document kept in the
/// state of a world (`project`), which worlds share between threads, holds one in the tests too.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct StepCount(core::sync::atomic::AtomicU64);

#[cfg(test)]
impl StepCount {
    /// Sets the count.
    pub(crate) fn set(&self, count: u64) {
        self.0.store(count, core::sync::atomic::Ordering::Relaxed);
    }

    /// The count.
    pub(crate) fn get(&self) -> u64 {
        self.0.load(core::sync::atomic::Ordering::Relaxed)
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
    /// The object that holds each key of source, by the hash of its text: what
    /// `find_source_key` reads. Filled as keys are given; an entry of an object removed stays
    /// until the texts are compacted, and each lookup checks the key it finds.
    pub(crate) source_keys: OnceLock<FastMap<u64, KeyHolder>>,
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
    pub(crate) loose: Vec<LooseBlock>,
    /// The comments that end the file, or a shard file.
    pub(crate) tail: Vec<TailComment>,
    /// The shard files (`NONE`: the file of the document) whose objects or tables the reading
    /// found in another file than theirs: no save may hold them written already.
    pub(crate) misplaced: FastSet<u32>,
    pub(crate) references: References,
    /// For each identity a value names, the values that name it.
    pub(crate) referrers: Referrers,
    /// Its revision, counted from `AS_READ + 1`: the revision of a record that no change has
    /// stamped since the reading stays `AS_READ`, whatever the order of `advance_revision` and
    /// of the change (the mark « not touched » of `scene.save.migrate = touched`).
    pub(crate) revision: u64,
    /// The text of each block migrated at the reading, as the file had it.
    pub(crate) origins: MigratedOrigins,
    /// The room no live object uses any more.
    pub(crate) waste: Waste,
    /// The buffers of the changes and the lookups.
    pub(crate) work: Work,
    /// The places of the objects changed since a save under another path that the session
    /// follows took its copy: what the end of that save takes again from the document.
    pub(crate) watch: ChangeWatch,
    /// The number of the content of the document, drawn anew whenever it is made or replaced
    /// whole (`new`, `clear`, `replace_with`), never the same twice in the process: a copy
    /// taken before no longer stands for it (`take_renewed`).
    pub(crate) generation: u64,
    /// A buffer is built again after a change when it has dead room and its length passes
    /// this factor times its live room (`scene.documents.compact_dead_factor`).
    pub(crate) compact_dead_factor: u32,
    /// The steps of the walks that the tests count: siblings walked, entries of a buffer
    /// compacted, values walked for the references of a removal.
    #[cfg(test)]
    pub(crate) steps: StepCount,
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
            source_keys: OnceLock::new(),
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
            misplaced: FastSet::default(),
            references: References::default(),
            referrers: Referrers::default(),
            revision: FIRST_REVISION,
            waste: Waste::default(),
            work: Work::default(),
            watch: ChangeWatch::default(),
            generation: fresh_generation(),
            compact_dead_factor: SceneDocumentsSettings::default().compact_dead_factor,
            origins: MigratedOrigins::default(),
            #[cfg(test)]
            steps: StepCount::default(),
        }
    }

    /// Counts one step of a walk, for the tests.
    #[inline]
    pub(crate) fn step(&self) {
        #[cfg(test)]
        self.steps.set(self.steps.get() + 1);
    }

    /// Empties the document, keeping the capacity of its buffers. The columns go with their
    /// values, and what is known of their types: the next reading makes them again from the
    /// types it is given, which may be others (a module reloaded).
    pub fn clear(&mut self) {
        self.head.clear();
        self.records.clear();
        self.free.clear();
        self.index.clear();
        self.source_keys = OnceLock::new();
        self.first_root = NONE;
        self.links.clear();
        self.columns.clear();
        self.work.copies.clear();
        self.work.columns.clear();
        self.work.scratch.clear();
        self.aux.clear();
        self.kept.clear();
        self.unknown.clear();
        self.comments.clear();
        self.texts.clear();
        self.syntax.clear();
        self.loose.clear();
        self.tail.clear();
        self.misplaced.clear();
        self.references.clear();
        self.referrers.clear();
        self.revision = FIRST_REVISION;
        self.origins.clear();
        self.waste.forget();
        self.work.renewed.clear();
        self.work.renewed_text.clear();
        self.watch = ChangeWatch::default();
        self.generation = fresh_generation();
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
    pub fn revision(&self) -> Revision {
        public_revision(self.revision)
    }

    /// Moves the document to its next revision, which the next changes carry.
    pub fn advance_revision(&mut self) -> Revision {
        self.revision += 1;
        self.revision()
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

    /// The children of `slot` (`None`: the roots), in their order: by order key, then by
    /// identity.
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

    /// The count of records, live or free: the places `live_at` takes.
    pub(crate) fn record_count(&self) -> usize {
        self.records.len()
    }

    /// The identity of the record at the place `at`, and the revision of its last change, when
    /// it is live.
    pub(crate) fn live_at(&self, at: usize) -> Option<(StableId, Revision)> {
        let record = self
            .records
            .get(at)
            .filter(|record| record.has(flag::LIVE))?;
        Some((record.id, public_revision(record.revision)))
    }

    /// The revision of the document at the last change of `slot`.
    pub fn object_revision(&self, slot: ObjectSlot) -> Option<Revision> {
        self.record(slot)
            .map(|record| public_revision(record.revision))
    }

    /// Whether `slot` is read only: its identity is twice in the document.
    pub fn is_read_only(&self, slot: ObjectSlot) -> bool {
        self.record(slot)
            .is_some_and(|record| record.has(flag::DUPLICATE))
    }

    /// The key of `slot` in its file of origin.
    pub fn source_key(&self, slot: ObjectSlot) -> Option<&str> {
        self.source_key_at(self.at(slot)?)
    }

    /// The key of source of the live record `at`.
    pub(crate) fn source_key_at(&self, at: u32) -> Option<&str> {
        let record = self
            .records
            .get(at as usize)
            .filter(|r| r.has(flag::LIVE))?;
        let key = self.aux_of(record)?.source_key?;
        Some(self.text(key))
    }

    /// Records that the live record `at` holds its key of source: `find_source_key` finds it
    /// in one lookup. A second holder of the same hash marks the hash as held by several.
    pub(crate) fn hold_source_key(&mut self, at: u32) {
        // Before the first search, nothing is held: the search reads every key then.
        if let Some(mut holders) = self.source_keys.take() {
            self.hold_source_key_in(&mut holders, at);
            self.source_keys = OnceLock::from(holders);
        }
    }

    /// Records in `holders` that the live record `at` holds its key of source.
    fn hold_source_key_in(&self, holders: &mut FastMap<u64, KeyHolder>, at: u32) {
        let Some(key) = self.source_key_at(at) else {
            return;
        };
        let hash = source_key_hash(key);
        let holder = match holders.get(&hash).copied() {
            None => KeyHolder::One(at),
            Some(KeyHolder::One(other))
                if other != at
                    && self
                        .source_key_at(other)
                        .is_some_and(|held| source_key_hash(held) == hash) =>
            {
                KeyHolder::Several
            }
            Some(KeyHolder::One(_)) => KeyHolder::One(at),
            Some(KeyHolder::Several) => KeyHolder::Several,
        };
        holders.insert(hash, holder);
    }

    /// The holders of the keys of source, made from the live objects at the first search.
    pub(crate) fn source_key_holders(&self) -> &FastMap<u64, KeyHolder> {
        self.source_keys.get_or_init(|| {
            let mut holders = FastMap::default();
            // An entry without an object holds nothing.
            for aux in self.aux.iter().filter(|aux| aux.owner != NONE) {
                self.hold_source_key_in(&mut holders, aux.owner);
            }
            holders
        })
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

    /// The range `of` reads in the auxiliary record of `slot`; empty without one.
    pub(super) fn aux_range(
        &self,
        slot: ObjectSlot,
        of: fn(&ObjectAux) -> (u32, u32),
    ) -> (u32, u32) {
        self.record(slot)
            .and_then(|record| self.aux_of(record))
            .map_or((0, 0), of)
    }

    /// The blocks of `slot` kept as they are: why, their stable type name, their text.
    pub fn kept_blocks(
        &self,
        slot: ObjectSlot,
    ) -> impl Iterator<Item = (KeptReason, &str, &str)> + '_ {
        slice(&self.kept, self.aux_range(slot, |aux| aux.kept))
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
        slice(&self.unknown, self.aux_range(slot, |aux| aux.unknown))
            .iter()
            .filter(move |unknown| unknown.key == key)
            .map(|unknown| (self.text(unknown.name), self.text(unknown.text)))
    }

    /// The blocks kept outside any object, in the order they came: objects whose keys cannot
    /// be read.
    pub fn loose_blocks(&self) -> impl Iterator<Item = (KeptReason, &str)> + '_ {
        self.loose
            .iter()
            .map(|loose| (loose.block.reason, self.text(loose.block.text)))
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
        text_in(&self.texts, range)
    }

    /// Refuses (`TextsFull`) `len` bytes more of texts when they would end past their 32-bit
    /// offsets: a change that stores several texts checks them all before the first. The dead
    /// room of the texts is given back before a refusal. They must hold too once each object has
    /// its own texts: what a save writes. The ranges held before the call are no longer valid.
    pub(crate) fn texts_fit(&mut self, len: usize) -> Result<(), DocumentError> {
        self.texts_fit_in(len, u32::MAX as usize)
    }

    /// The work of `texts_fit`, the texts holding `most` bytes.
    pub(crate) fn texts_fit_in(&mut self, len: usize, most: usize) -> Result<(), DocumentError> {
        let holds = |held: usize| held.checked_add(len).is_some_and(|end| end <= most);
        // Counted as the texts are shared and let go; read from every text only past the bound.
        let Waste {
            texts: dead,
            repeated,
            ..
        } = self.waste;
        let apart = self
            .texts
            .len()
            .saturating_sub(dead)
            .saturating_add(repeated);
        if !holds(apart) && !holds(self.texts_apart()) {
            return Err(DocumentError::TextsFull);
        }
        if !holds(self.texts.len()) && dead > 0 {
            self.compact_texts();
        }
        if holds(self.texts.len()) {
            Ok(())
        } else {
            Err(DocumentError::TextsFull)
        }
    }

    /// Adds `text` to the texts of the document; its range. Refused (`TextsFull`) when the
    /// texts would end past their 32-bit offsets: nothing is added.
    pub(crate) fn store_text(&mut self, text: &str) -> Result<TextRange, DocumentError> {
        let range = range_after(self.texts.len(), text.len()).ok_or(DocumentError::TextsFull)?;
        self.texts.push_str(text);
        Ok(range)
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
            self.aux.push(ObjectAux {
                owner: at,
                ..ObjectAux::EMPTY
            });
        }
        self.aux.get_mut(record.aux as usize)
    }

    pub(crate) fn column(&self, key: ComponentKey) -> Option<&Column> {
        self.columns
            .get(usize::from(key.raw()))
            .and_then(Option::as_ref)
    }

    /// The column of `key`, made at its first value: the one place a column is born, where it
    /// reads from the freeze whether a value of its type can hold a reference.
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
                holds_references: types.may_hold_references(key),
            });
        }
        slot.as_mut().ok_or(EcsError::UnknownType)
    }
}

/// The text `range` of the buffer `texts`.
pub(crate) fn text_in(texts: &str, range: TextRange) -> &str {
    let start = range.start as usize;
    texts
        .get(start..start + range.len as usize)
        .unwrap_or_default()
}

// The entries of a range of a list: written once, beside `to_u32`.
pub(crate) use crate::format::syntax::value::slice;

/// The entries of `range` of `list`, to write.
pub(crate) fn slice_mut<T>(list: &mut [T], (start, end): (u32, u32)) -> &mut [T] {
    list.get_mut(start as usize..end as usize)
        .unwrap_or_default()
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

/// Adds `item` at the end of the range `range` of `list`: in place when the range ends the
/// list, otherwise after a copy of the range at its end, the old one dead (counted in
/// `waste`). The new range.
pub(crate) fn append<T: Copy>(
    list: &mut Vec<T>,
    (start, end): (u32, u32),
    item: T,
    waste: &mut usize,
) -> (u32, u32) {
    let (start, end) = if end == to_u32(list.len()) {
        (start, end)
    } else {
        *waste += (end - start) as usize;
        let from = to_u32(list.len());
        if start < end && end as usize <= list.len() {
            list.extend_from_within(start as usize..end as usize);
        }
        (from, to_u32(list.len()))
    };
    list.push(item);
    (start, end + 1)
}
