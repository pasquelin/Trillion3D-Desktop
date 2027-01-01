//! The loading in bulk under a budget (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8, EX-31): a `CreationBatch` is
//! filled off the frame (sections by archetype in detached columns, handles reserved in
//! advance, a table of groups never cut), then applied in an exclusive node that holds the
//! world, in several steps if need be. Whoever applies it says where it comes from
//! (`BatchOrigin`): a batch of the game (`World`) and the content of a cell (`Cell`) are cut by
//! counts, never by the clock, so that the same value gives the same cuts everywhere; a batch
//! of a service (`Service`) is cut by the budget of the clock. The origin and the range of the
//! births reach the observers of structure (`AppliedFrom::Batch`): the rollback keeps one entry
//! per application of a batch there, under its option only.
//!
//! A row of a batch is named by its section and its row in the section, never by a rank that
//! depends on how the batch is filled: a local reference (`CreationBatch::local_reference`)
//! and a link of the batch keep their row whatever the order of the filling and of the cuts
//! (`003-architecture-crates-identites-et-stockage.md` precision 23 point 4).
//!
//! A batch filled every step (shots, sparks) is emptied by `CreationBatch::clear` and filled
//! again: its sections, columns and lists keep their room, and the set its first application
//! checks the groups with is kept by the world (`World::covered_rows`), so that once warm
//! neither the filling nor the application allocates (`005-changements-de-structure-differes.md` precision 56).

use core::any::Any;
use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::ThreadStopwatch;
use t3dd_collections::{BitSet, BoundedQueue, ContentHash, ContentHasher};
use t3dd_reflect::{Reflect, value_as};

use crate::deferred::lanes::{MOST_SECTIONS, local_handle, local_place};
use crate::deferred::reference_table::ReferenceTable;
use crate::entity::EntityHandle;
use crate::entity::observer::{AppliedFrom, BatchOrigin, StructureKind, StructureRecord};
use crate::entity::table::Location;
use crate::entity::world::{
    STORAGE_ACCOUNT, World, WorldCells, WorldTally, arrive_adding, link_records, stage_companion,
};
use crate::fingerprint::hash_value;
use crate::held::room_of;
use crate::identity::StableIdentity;
use crate::registry::archetype::EMPTY_ARCHETYPE;
use crate::registry::decl::{BundleValue, ComponentDecl, GroupOf, Storage};
use crate::registry::detached::DetachedColumn;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::rules::{EcsRules, fraction_of};
use crate::registry::{ArchetypeId, ComponentKey};
use crate::room_to_free::RoomToFree;
use crate::storage::Change;

/// A section of a creation batch: one archetype.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SectionId(u32);

impl SectionId {
    /// The rank of the section.
    fn index(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }

    /// The number of the section in its batch.
    pub(crate) fn raw(self) -> u32 {
        self.0
    }
}

/// The rows of one archetype in a batch.
#[derive(Default)]
struct Section {
    /// Its types, sorted.
    keys: Vec<ComponentKey>,
    /// One detached column per type, in the order of `keys`.
    columns: Vec<Box<dyn DetachedColumn>>,
    /// The handle of each row: reserved in advance, or taken at the application;
    /// `DANGLING` for a row refused.
    handles: Vec<EntityHandle>,
    /// Whether the handles are reserved.
    reserved: bool,
    /// The count of rows a section without a column says it has (`CreationBatch::rows`).
    declared: Option<u32>,
    /// Its count of rows, fixed at the first application and never changed after.
    count: u32,
    /// Where each row is now in the columns (a row applied leaves the last one in its place);
    /// `u32::MAX` once applied or refused.
    at: Vec<u32>,
    /// The row of each place of the columns.
    origin: Vec<u32>,
    /// Its archetype in the world it is applied to, found at the first application.
    archetype: Option<ArchetypeId>,
    /// The bytes of one row: the sizes of its types.
    row_bytes: u64,
    /// The bytes the companions its rows receive add to one row: found with them, at the
    /// first application, so that the bytes of a step count them (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 22 (g)).
    companion_bytes: u64,
    /// Where the values of each column go in the world it is applied to, in the order of
    /// `keys`: read once, at the first application, for every row.
    placing: Vec<Placing>,
    /// Whether a column of it may hold a reference to an entity (`placing`): only then is a
    /// row walked for its references before it is placed. Read with `placing`.
    references: bool,
    /// The companions its rows receive, each with the declaration of the type that asks for
    /// it, whose starting value is pushed in its store (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point
    /// 22 (d)): found once, at the first application; empty for a section without one.
    companions: Vec<(&'static ComponentDecl, ComponentKey)>,
    /// The number of its first row among the rows of the batch, its sections one after the
    /// other: where its rows are in the set of the rows covered (`World::covered_rows`).
    /// Fixed at the first application.
    first: usize,
    /// The detached columns of the types it held before it was given others (`retype`),
    /// emptied, their room kept: given these types again, it takes them back without an
    /// allocation. One per type at most, so never more than the types of the world.
    stash: Vec<(ComponentKey, Box<dyn DetachedColumn>)>,
}

/// Where the values of one column of a section go, and whether they may hold a reference to
/// a row of the batch.
#[derive(Clone, Copy)]
struct Placing {
    key: ComponentKey,
    to: PlaceTo,
    references: bool,
}

/// The store the values of a column go to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlaceTo {
    /// The store of columns of its type.
    Column,
    /// Nowhere: a marker without a store, the value dropped.
    Dropped,
    /// The store by key of its type.
    Keyed,
}

impl Section {
    /// Gives the section the types `keys`, sorted and none twice, `asking` of which ask for a
    /// companion: its lists emptied, the column of each type taken back from its stash, or
    /// made for a type it never held. Its lists keep their room, and its columns go to its
    /// stash, already emptied (`empty`, by `CreationBatch::keep_sections`). Its one caller,
    /// `CreationBatch::section`, has judged every type before.
    fn retype(
        &mut self,
        types: &FrozenTypes,
        keys: &[ComponentKey],
        asking: usize,
    ) -> Result<(), EcsError> {
        self.stash
            .extend(self.keys.drain(..).zip(self.columns.drain(..)));
        self.row_bytes = 0;
        for &key in keys {
            let decl = types.decl(key)?;
            self.row_bytes = self
                .row_bytes
                .saturating_add(u64::try_from(decl.value_bytes()).unwrap_or(u64::MAX));
            let column = match self.stash.iter().position(|(kept, _)| *kept == key) {
                Some(at) => self.stash.swap_remove(at).1,
                None => decl.detached(),
            };
            self.keys.push(key);
            self.columns.push(column);
        }
        self.companions.reserve(asking);
        self.empty();
        Ok(())
    }

    /// Gives up the columns of its stash; the bytes their room held.
    fn trim_stash(&mut self, gone: &mut RoomToFree) -> u64 {
        let given = stash_bytes(&self.stash);
        if given > 0 {
            gone.keep(core::mem::take(&mut self.stash));
        }
        given
    }

    /// The bytes the section holds: the room of its lists, of its columns and of its stash.
    fn room_bytes(&self) -> u64 {
        let lists = [
            room_of(&self.keys),
            room_of(&self.columns),
            room_of(&self.handles),
            room_of(&self.at),
            room_of(&self.origin),
            room_of(&self.placing),
            room_of(&self.companions),
        ];
        let columns = self.columns.iter().fold(0_u64, |bytes, column| {
            bytes.saturating_add(column.room_bytes())
        });
        lists
            .into_iter()
            .fold(columns, |bytes, room| {
                bytes.saturating_add(u64::try_from(room).unwrap_or(u64::MAX))
            })
            .saturating_add(stash_bytes(&self.stash))
    }

    /// Empties the section for a new filling: its types, its columns and the room of every
    /// list kept, what a batch filled again with the same types reuses without an allocation.
    fn empty(&mut self) {
        for column in &mut self.columns {
            column.clear();
        }
        self.handles.clear();
        self.reserved = false;
        self.declared = None;
        self.count = 0;
        self.at.clear();
        self.origin.clear();
        self.archetype = None;
        self.companion_bytes = 0;
        self.placing.clear();
        self.references = false;
        self.companions.clear();
    }

    /// Whether the section holds a handle reserved for a row not applied: its handles reserved
    /// and, once its batch is `prepared`, a row left in its columns (`origin`, one place per
    /// row not settled), before it, a row given at all.
    fn holds_reserved(&self, prepared: bool) -> bool {
        self.reserved
            && if prepared {
                !self.origin.is_empty()
            } else {
                !self.handles.is_empty()
            }
    }

    /// The rows of the section no entity was begun for: once its batch is `prepared`, the rows
    /// left in its columns (`origin`); before it, every row it was given (its columns, or the
    /// count it said, or its handles).
    fn rows_not_begun(&self, prepared: bool) -> u32 {
        if prepared {
            return t3dd_base::saturated_u32(self.origin.len());
        }
        match self.columns.first() {
            Some(column) => column.len(),
            None => self
                .declared
                .unwrap_or_else(|| t3dd_base::saturated_u32(self.handles.len())),
        }
    }

    /// The handle of the row `row`, `DANGLING` when it has none yet.
    fn handle(&self, row: u32) -> EntityHandle {
        handle_of_row(&self.handles, row)
    }

    /// Whether the row `row` was applied (or refused).
    fn settled(&self, row: u32) -> bool {
        self.at
            .get(usize::try_from(row).unwrap_or(usize::MAX))
            .is_some_and(|at| *at == u32::MAX)
    }
}

/// A row of a batch: its section and its row in it.
type Place = (u32, u32);

/// A link of a batch, between two rows of it.
#[derive(Clone, Copy, Debug)]
struct BatchLink {
    relation: ComponentKey,
    source: Place,
    target: Place,
    payload: u32,
}

/// Where a batch application stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BatchProgress {
    /// The groups applied by this call.
    pub groups_applied: u32,
    /// The groups left for a later call.
    pub groups_left: u32,
    /// The rows (entities) applied by this call, refused ones included.
    pub rows_applied: u32,
    /// The groups bigger than the bound, applied alone, by this call.
    pub oversized_groups: u32,
    /// Whether this call went past its part of the step (counted and warned; the cut does not
    /// change).
    pub over_budget: bool,
    /// The identities refused by this call: an identity already held in the world.
    pub identities_refused: u32,
    /// The links of the batch this call gave up: one of their rows was refused.
    pub links_refused: u32,
    /// The rows this call refused because the handle given for them in advance
    /// (`CreationBatch::use_reserved`) was not, or no longer, reserved: their values dropped.
    pub handles_refused: u32,
    /// The rows this call refused because a value of theirs holds a reference deeper than a
    /// path can name (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34 point 13): their values dropped, their
    /// handle given back.
    pub values_refused: u32,
}

impl BatchProgress {
    /// Whether the whole batch is applied.
    pub fn done(&self) -> bool {
        self.groups_left == 0
    }
}

/// What one slice of the giving back of a batch did (`World::cancel_creation_batch_slice`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BatchGivenBack {
    /// The handles given back by this slice.
    pub given_back: u32,
    /// Whether the batch holds none any more.
    pub done: bool,
}

/// Fixed (structure): the lists of handles that wait in an `Abandoned`. A batch dropped past
/// them joins a list that waits already: nothing is lost, whatever their number.
const LISTS_ABANDONED_MAX: NonZeroUsize = NonZeroUsize::MIN.saturating_add(63);

/// Reserved handles of batches dropped, on their way back to their world, given from any thread
/// without a lock.
pub(crate) struct Abandoned(BoundedQueue<Vec<EntityHandle>>);

impl Abandoned {
    pub(crate) fn new() -> Self {
        Self(BoundedQueue::new(LISTS_ABANDONED_MAX))
    }

    /// Gives `handles`; when the queue is full, a list that waits is taken out and given with
    /// them, in its place.
    pub(crate) fn give(&self, mut handles: Vec<EntityHandle>) {
        while let Err(refused) = self.0.push(handles) {
            handles = refused;
            if let Some(mut waiting) = self.0.pop() {
                handles.append(&mut waiting);
            }
        }
    }

    /// How many handles wait: the world gives their indexes back before it applies a batch.
    pub(crate) fn count(&self) -> u32 {
        let handles = self.take();
        let count = t3dd_base::saturated_u32(handles.len());
        if count > 0 {
            self.give(handles);
        }
        count
    }

    /// Every handle that waits, in the order of the handles, never that of the drops, which the
    /// threads decide: what the world gives out next is the same on every machine. Empty,
    /// nothing allocated, when none waits.
    pub(crate) fn take(&self) -> Vec<EntityHandle> {
        let mut handles = Vec::new();
        while let Some(mut waiting) = self.0.pop() {
            handles.append(&mut waiting);
        }
        handles.sort_unstable();
        handles
    }
}

/// Entities to create in bulk, under a budget (`World::apply_creation_batch`). Dropped between
/// its first application and its end, it gives the handles reserved for its rows not applied
/// back to its world, at the next step or the next batch applied there; the handles given to a
/// batch never applied stay with the code that reserved them (`World::cancel_reserved`).
pub struct CreationBatch {
    types: FrozenTypes,
    sections: Vec<Section>,
    /// The sections of the fillings before `CreationBatch::clear`, emptied, their room kept,
    /// each at the place it had in the last filling it was part of: a section is taken from
    /// here, by its types or by its place (`CreationBatch::section`). Never longer than the
    /// largest filling, nor holding more sections.
    spare: Vec<Option<Section>>,
    /// The sections `spare` holds.
    spare_count: usize,
    /// The types a section is asked for, sorted and none twice: its room kept.
    sorting: Vec<ComponentKey>,
    /// Each group, its spans `spans[start..start + count]`.
    groups: Vec<(u32, u32)>,
    spans: Vec<GroupSpan>,
    /// The links not made yet.
    links: Vec<BatchLink>,
    /// The payloads of the links, one detached column per type of link.
    payloads: Vec<(ComponentKey, Box<dyn DetachedColumn>)>,
    /// The next group to apply.
    next_group: usize,
    /// The rows created so far, in the order of application.
    births: u32,
    /// Whether rows reference other rows of the batch: then every handle is reserved at the
    /// first application.
    pub(crate) local_references: bool,
    /// Whether the first application checked and fixed the batch.
    prepared: bool,
    /// Whether the batch is given up and its reserved handles are on their way back, slice by
    /// slice (`World::cancel_creation_batch_slice`): those its sections still hold are left.
    given_up: bool,
    /// The types a world of arrival did not have, removed (`World::extract`).
    pub(crate) absent: Vec<&'static str>,
    /// Where the handles reserved for its rows go back when it is dropped: the world of its
    /// first application, when a section holds some.
    abandoned: Option<Arc<Abandoned>>,
}

/// The rows `first..first + rows` of `section`, in a group.
#[derive(Clone, Copy, Debug)]
struct GroupSpan {
    section: SectionId,
    first: u32,
    rows: u32,
    /// Those of them in no span before it: the rows its application creates, what the bounds of
    /// a step count. Known once the batch is prepared (`check_covered`).
    fresh: u32,
}

impl Drop for CreationBatch {
    fn drop(&mut self) {
        let Some(world) = self.abandoned.take() else {
            return;
        };
        // The handles of the rows left alone: those applied are live, those refused given back.
        let reserved = || self.sections.iter().filter(|section| section.reserved);
        let left = reserved().map(|section| section.origin.len()).sum();
        let mut handles = Vec::with_capacity(left);
        for section in reserved() {
            if self.given_up {
                // Given up half way: what its sections still hold, the world skipping those live.
                handles.extend_from_slice(&section.handles);
            } else {
                handles.extend(section.origin.iter().map(|&row| section.handle(row)));
            }
        }
        if !handles.is_empty() {
            world.give(handles);
        }
    }
}

impl CreationBatch {
    /// An empty batch of the types of `types`: those of the world it is applied to.
    pub fn new(types: &FrozenTypes) -> Self {
        Self {
            types: types.clone(),
            sections: Vec::new(),
            spare: Vec::new(),
            spare_count: 0,
            sorting: Vec::new(),
            groups: Vec::new(),
            spans: Vec::new(),
            links: Vec::new(),
            payloads: Vec::new(),
            next_group: 0,
            births: 0,
            local_references: false,
            prepared: false,
            given_up: false,
            absent: Vec::new(),
            abandoned: None,
        }
    }

    /// The types of the batch.
    pub fn types(&self) -> &FrozenTypes {
        &self.types
    }

    /// A section of the types `keys` (dense or keyed, no link): one detached column each.
    /// `Full` past 2¹⁶ sections.
    pub fn section(&mut self, keys: &[ComponentKey]) -> Result<SectionId, EcsError> {
        self.filling()?;
        let id = u32::try_from(self.sections.len()).map_err(|_| EcsError::Full)?;
        if id >= MOST_SECTIONS {
            return Err(EcsError::Full);
        }
        let sorted = &mut self.sorting;
        sorted.clear();
        sorted.extend_from_slice(keys);
        sorted.sort_unstable();
        sorted.dedup();
        let mut asking = 0;
        for &key in sorted.iter() {
            let decl = self.types.decl(key)?;
            if decl.relation.is_some() {
                return Err(EcsError::WrongType);
            }
            asking += usize::from(decl.companion.is_some());
        }
        // Chosen by its place, so that a filling of the same shape takes back each section it
        // had, even one whose types change at its place: first a section kept of these types,
        // the one at this place looked at first; failing that, the one that had this place in
        // the filling before, still free, given these types; failing that, another free one,
        // the furthest; failing that, a section made. A section given new types takes back the
        // columns of the types it held before (`Section::retype`).
        let place = self.sections.len();
        let (mut section, same_types) =
            take_spare(&mut self.spare, &mut self.spare_count, place, sorted).unwrap_or_default();
        if !same_types {
            section.retype(&self.types, sorted, asking)?;
        }
        self.sections.push(section);
        Ok(SectionId(id))
    }

    /// Empties the batch for a new filling, of the same types: its sections, values, groups,
    /// links and handles are forgotten, the room of every list and column kept, so that a
    /// batch filled again each step with sections of the same types, and no more rows than
    /// before, allocates nothing, to be filled or applied. Refused, nothing changed: a batch
    /// with a row not applied in a section whose handles are reserved (given by `use_reserved`,
    /// or reserved by an application not finished), `Reserved`, so that no handle stays
    /// reserved without a holder; a batch applied whose links still wait, `Busy`, so that no
    /// link is lost in silence: any error at the making of a link leaves it waiting, and an
    /// error that lasts is settled by giving the batch up (`World::cancel_creation_batch`).
    /// Apply it again, or give it up, first.
    ///
    /// Returns the rows it forgets without their entity ever begun: those of a filling never
    /// applied, or the rest of a batch cut before its end (its handles not reserved, or given
    /// back). Zero for a batch applied whole: check `BatchProgress::done` or `groups_left`
    /// before emptying a batch whose rows must all be created.
    pub fn clear(&mut self) -> Result<u32, EcsError> {
        if self
            .sections
            .iter()
            .any(|section| section.holds_reserved(self.prepared && !self.given_up))
        {
            return Err(EcsError::Reserved);
        }
        if self.prepared && !self.links.is_empty() {
            return Err(EcsError::Busy);
        }
        let forgotten = self.sections.iter().fold(0_u32, |rows, section| {
            rows.saturating_add(section.rows_not_begun(self.prepared))
        });
        self.keep_sections();
        self.groups.clear();
        self.spans.clear();
        self.links.clear();
        // The column of the payloads of each type of link kept, emptied: a link of that type
        // finds it again.
        for (_, column) in &mut self.payloads {
            column.clear();
        }
        self.next_group = 0;
        self.births = 0;
        self.local_references = false;
        self.prepared = false;
        self.absent.clear();
        self.abandoned = None;
        Ok(forgotten)
    }

    /// Gives back what the batch keeps for its next fillings and does not use now: the columns
    /// each section stashed for the types it held before (`Section::stash`), and the sections
    /// kept from earlier fillings that the filling now held does not employ. The sections of
    /// that filling, its values and its room stay: the batch is filled, applied and emptied as
    /// before, and makes again what a later filling needs. The bytes given back are recorded
    /// in `report` under `STORAGE_ACCOUNT`, as `World::trim` records its own.
    ///
    /// What it gives back is room kept between two calls: the buffers of a trim. It acts only
    /// for a `scope` that covers them (`TrimScope::covers_buffers`: `Buffers`, `All`,
    /// `Allocator`), and gives nothing for `Arenas` or `Pools`, so that its owner passes on the
    /// scope it is given. A batch belongs to the code of the game, without a name or a handle
    /// the engine could reach: no command trims it alone. Its owner calls this from the step
    /// `trim` of its module, or from the `ResourceDecl::trim` of the resource that holds it;
    /// `memory.trim` and a trim set off by the pressure of memory then reach it.
    ///
    /// The room leaves in `gone`, never freed here: the hook of a resource passes on the one it
    /// is given, and the steps of the track do not wait for it.
    pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport, gone: &mut RoomToFree) {
        if !scope.covers_buffers() {
            return;
        }
        let mut given = self.sections.iter_mut().fold(0_u64, |bytes, section| {
            bytes.saturating_add(section.trim_stash(gone))
        });
        given = self
            .spare
            .iter()
            .flatten()
            .fold(given, |bytes, section| {
                bytes.saturating_add(section.room_bytes())
            })
            .saturating_add(u64::try_from(room_of(&self.spare)).unwrap_or(u64::MAX));
        if self.spare.capacity() > 0 {
            gone.keep(core::mem::take(&mut self.spare));
        }
        self.spare_count = 0;
        report.record(STORAGE_ACCOUNT, given);
    }

    /// Keeps the sections of the filling, emptied, each at its place in `spare`. A section
    /// kept from an earlier filling and not taken by this one, at a place this filling uses,
    /// moves to a free place past it: a batch never holds more sections than its largest
    /// filling, and `spare` has a place for each (it grows only for a filling larger than
    /// any before).
    fn keep_sections(&mut self) {
        let filled = self.sections.len();
        if self.spare.len() < filled {
            self.spare.resize_with(filled, || None);
        }
        let mut free = filled;
        for place in 0..filled {
            let Some(left) = self.spare.get_mut(place).and_then(Option::take) else {
                continue;
            };
            while self.spare.get(free).is_some_and(Option::is_some) {
                free += 1;
            }
            match self.spare.get_mut(free) {
                Some(slot) => *slot = Some(left),
                None => self.spare.push(Some(left)),
            }
        }
        for (slot, mut section) in self.spare.iter_mut().zip(self.sections.drain(..)) {
            section.empty();
            *slot = Some(section);
            self.spare_count += 1;
        }
    }

    /// `Busy` once the batch was applied or cancelled: what it holds was checked and its handles
    /// reserved at its first application, or given back by its cancellation; nothing is added
    /// after.
    fn filling(&self) -> Result<(), EcsError> {
        if self.prepared {
            Err(EcsError::Busy)
        } else {
            Ok(())
        }
    }

    /// The section `section`, to fill.
    fn section_mut(&mut self, section: SectionId) -> Result<&mut Section, EcsError> {
        self.filling()?;
        self.sections
            .get_mut(section.index())
            .ok_or(EcsError::NoSuchRow)
    }

    /// The detached column of the type `key` of `section`, to fill.
    pub fn column(
        &mut self,
        section: SectionId,
        key: ComponentKey,
    ) -> Result<&mut dyn DetachedColumn, EcsError> {
        self.column_and_references(section, key)
            .map(|(column, _)| column)
    }

    /// The detached column of the type `key` of `section`, with the verdicts of the references
    /// of the types of the batch, those of the world it is made for: what an extraction makes
    /// the references of a row local by.
    pub(crate) fn column_and_references(
        &mut self,
        section: SectionId,
        key: ComponentKey,
    ) -> Result<(&mut dyn DetachedColumn, &ReferenceTable), EcsError> {
        self.filling()?;
        // Not `section_mut`: it borrows the whole batch, and the table is read from its types
        // beside the column; the two fields are taken apart here.
        let Self {
            types, sections, ..
        } = self;
        let section = sections
            .get_mut(section.index())
            .ok_or(EcsError::NoSuchRow)?;
        let at = section
            .keys
            .binary_search(&key)
            .map_err(|_| EcsError::NoComponent)?;
        let column = section
            .columns
            .get_mut(at)
            .map(|column| &mut **column)
            .ok_or(EcsError::NoComponent)?;
        Ok((column, types.reference_table()))
    }

    /// The count of rows of `section`, for a section without a column (entities without a
    /// component, or whose types the world of arrival lacks); a section with columns has as
    /// many rows as its columns, and the two must agree.
    pub fn rows(&mut self, section: SectionId, rows: u32) -> Result<(), EcsError> {
        self.section_mut(section)?.declared = Some(rows);
        Ok(())
    }

    /// The handles reserved in advance (`World::reserve_entities`) for the rows of `section`,
    /// one per row, in order.
    pub fn use_reserved(
        &mut self,
        section: SectionId,
        handles: &[EntityHandle],
    ) -> Result<(), EcsError> {
        let section = self.section_mut(section)?;
        section.handles.clear();
        section.handles.extend_from_slice(handles);
        section.reserved = true;
        Ok(())
    }

    /// A group: its spans `(section, first row, count of rows)`, applied in this order, never
    /// cut. Every row of the batch must belong to a group.
    pub fn group(&mut self, spans: &[(SectionId, u32, u32)]) -> Result<(), EcsError> {
        self.filling()?;
        let start = u32::try_from(self.spans.len()).map_err(|_| EcsError::Full)?;
        let count = u32::try_from(spans.len()).map_err(|_| EcsError::Full)?;
        self.spans
            .extend(spans.iter().map(|&(section, first, rows)| GroupSpan {
                section,
                first,
                rows,
                fresh: rows,
            }));
        self.groups.push((start, count));
        Ok(())
    }

    /// A link of the type `relation` from the row `source` to the row `target` (sections and
    /// rows of the batch), with `payload`: made once its two rows are created.
    pub fn link(
        &mut self,
        relation: ComponentKey,
        source: (SectionId, u32),
        target: (SectionId, u32),
        payload: &dyn Reflect,
    ) -> Result<(), EcsError> {
        self.filling()?;
        let decl = self.types.decl(relation)?;
        if decl.relation.is_none() {
            return Err(EcsError::NotRelation);
        }
        let at = match self.payloads.iter().position(|(key, _)| *key == relation) {
            Some(at) => at,
            None => {
                self.payloads.push((relation, decl.detached()));
                self.payloads.len() - 1
            }
        };
        let column = self
            .payloads
            .get_mut(at)
            .map(|(_, column)| column)
            .ok_or(EcsError::NoSuchRow)?;
        let payload = column.push_reflected(payload)?;
        self.links.push(BatchLink {
            relation,
            source: (source.0.0, source.1),
            target: (target.0.0, target.1),
            payload,
        });
        self.local_references = true;
        Ok(())
    }

    /// The handle a field of a value holds to reference the row `row` of `section`: replaced,
    /// at the application, by the handle the row takes. Every handle is then reserved at the
    /// first application. `NoSuchRow` for a section not of this batch.
    pub fn local_reference(
        &mut self,
        section: SectionId,
        row: u32,
    ) -> Result<EntityHandle, EcsError> {
        self.section_mut(section)?;
        self.local_references = true;
        local_handle(section.0, row)
    }

    /// The fingerprint of what the batch holds, before its first application: its sections by
    /// the stable names of their types, each value by the reflection, its groups and its links,
    /// in their order; its rows by their places, and a handle only where one was given. Two
    /// batches of one fingerprint make the same entities in the same order: what a batch of a
    /// cell promises (`BatchOrigin::Cell`).
    pub fn fingerprint(&self) -> Result<ContentHash, EcsError> {
        let mut hasher = ContentHasher::new();
        let word = |hasher: &mut ContentHasher, value: u32| hasher.update(&value.to_le_bytes());
        let count = |hasher: &mut ContentHasher, value: usize| {
            hasher.update(&u64::try_from(value).unwrap_or(u64::MAX).to_le_bytes());
        };
        let values = |hasher: &mut ContentHasher, key, column: &dyn DetachedColumn| {
            let name = self.types.decl(key)?.desc.stable_name;
            count(hasher, name.len());
            hasher.update(name.as_bytes());
            word(hasher, column.len());
            for value in (0..column.len()).filter_map(|row| column.row(row)) {
                hash_value(hasher, value);
            }
            Ok::<(), EcsError>(())
        };
        count(&mut hasher, self.sections.len());
        for section in &self.sections {
            count(&mut hasher, section.keys.len());
            for (&key, column) in section.keys.iter().zip(&section.columns) {
                values(&mut hasher, key, &**column)?;
            }
            word(&mut hasher, section.rows_not_begun(self.prepared));
            count(&mut hasher, section.handles.len());
            for handle in &section.handles {
                hasher.update(&handle.raw().to_word().to_le_bytes());
            }
        }
        count(&mut hasher, self.groups.len());
        for &(start, spans) in &self.groups {
            word(&mut hasher, start);
            word(&mut hasher, spans);
        }
        for span in &self.spans {
            word(&mut hasher, span.section.raw());
            word(&mut hasher, span.first);
            word(&mut hasher, span.rows);
        }
        count(&mut hasher, self.links.len());
        for link in &self.links {
            let name = self.types.decl(link.relation)?.desc.stable_name;
            count(&mut hasher, name.len());
            hasher.update(name.as_bytes());
            for place in [link.source, link.target] {
                word(&mut hasher, place.0);
                word(&mut hasher, place.1);
            }
            word(&mut hasher, link.payload);
        }
        for (key, column) in &self.payloads {
            values(&mut hasher, *key, &**column)?;
        }
        Ok(hasher.finish())
    }

    /// The count of sections.
    pub fn section_count(&self) -> usize {
        self.sections.len()
    }

    /// Whether something is left to apply: false once done or cancelled.
    fn has_work_left(&self) -> bool {
        !self.prepared || self.groups_left() != 0 || !self.links.is_empty()
    }

    /// The groups left to apply.
    pub fn groups_left(&self) -> u32 {
        t3dd_base::saturated_u32(self.groups.len().saturating_sub(self.next_group))
    }

    /// The types a world of arrival did not have, removed from the batch by `World::extract`.
    pub fn types_absent(&self) -> &[&'static str] {
        &self.absent
    }
}

/// The section kept in `spare` (`count` of them) for the section at `place` of the types
/// `keys`, taken out, of these types when one is kept; `None` when no section is kept. Costs
/// nothing when none is, and reads one place when the one at `place` has these types.
fn take_spare(
    spare: &mut [Option<Section>],
    count: &mut usize,
    place: usize,
    keys: &[ComponentKey],
) -> Option<(Section, bool)> {
    if *count == 0 {
        return None;
    }
    let same = |kept: &Section| kept.keys == *keys;
    let here = spare.get(place).and_then(Option::as_ref);
    let (at, same_types) = if here.is_some_and(same) {
        (place, true)
    } else if let Some(at) = spare
        .iter()
        .position(|slot| slot.as_ref().is_some_and(same))
    {
        (at, true)
    } else if here.is_some() {
        (place, false)
    } else {
        (spare.iter().rposition(Option::is_some)?, false)
    };
    let section = spare.get_mut(at)?.take()?;
    *count -= 1;
    Some((section, same_types))
}

/// The bytes a stash of columns holds: its list and the room of each column.
fn stash_bytes(stash: &Vec<(ComponentKey, Box<dyn DetachedColumn>)>) -> u64 {
    stash.iter().fold(
        u64::try_from(room_of(stash)).unwrap_or(u64::MAX),
        |bytes, (_, column)| bytes.saturating_add(column.room_bytes()),
    )
}

/// The handle of the row `row` among `handles`, `DANGLING` when it has none: the one lookup
/// of a row's handle.
fn handle_of_row(handles: &[EntityHandle], row: u32) -> EntityHandle {
    handles
        .get(usize::try_from(row).unwrap_or(usize::MAX))
        .copied()
        .unwrap_or(EntityHandle::DANGLING)
}

/// The section of number `section` of `sections`.
fn section_at(sections: &[Section], section: u32) -> Option<&Section> {
    sections.get(usize::try_from(section).unwrap_or(usize::MAX))
}

/// The handle the row `place` of `sections` has, `DANGLING` when it has none.
fn handle_at(sections: &[Section], (section, row): Place) -> EntityHandle {
    section_at(sections, section).map_or(EntityHandle::DANGLING, |section| section.handle(row))
}

/// Whether the row `place` of `sections` was applied or refused.
fn settled_at(sections: &[Section], (section, row): Place) -> bool {
    section_at(sections, section).is_none_or(|section| section.settled(row))
}

/// The bound of one call, by origin.
enum Bound {
    /// Rows and bytes left in the step.
    Counts { rows: u64, bytes: u64 },
    /// The budget of the clock, in nanoseconds.
    Clock(u64),
}

impl World {
    /// Applies whole groups of `batch` until its bound, which depends on `origin`: a batch
    /// `World` or `Cell` at most `ecs.apply.world_batch_rows_per_step` rows and
    /// `ecs.apply.world_batch_bytes_per_step` bytes (the smaller), never cut by the clock (its
    /// duration is watched: past `ecs.apply.batch_budget_fraction` of the step it is counted
    /// and warned, the cut unchanged); a batch `Service` by the budget of the clock, that
    /// fraction of the nominal step. A group bigger than the bound is applied whole, alone in
    /// its call, and counted. The observers receive the origin and the range of the births.
    ///
    /// Each call with work left compares the types of the batch with the world's: a batch
    /// applied in part, whose world took new keys since (`World::rekey`), is refused
    /// `ecs.types_changed`, what it created staying; a batch done or cancelled gives an empty
    /// progress. The first call checks the batch before any row: `WrongType` for a batch made
    /// for other types than the world's, for columns of a section of unequal lengths, or reserved
    /// handles that are not one per row; `NoSuchRow` for a row in no group, or a group or a
    /// link past the rows of its section.
    ///
    /// A batch `World` applied by an exclusive system that says what it touches, in a world
    /// whose authority is elsewhere or in the scope `all` of the going back, is refused whole
    /// (`BatchOutsideTouches`, counted in `authority_refused`) when a type of a section or of
    /// its links is not one it names.
    pub fn apply_creation_batch(
        &mut self,
        batch: &mut CreationBatch,
        origin: BatchOrigin,
    ) -> Result<BatchProgress, EcsError> {
        let rules = self.rules;
        let budget = self.batch_budget;
        let mut bound = match origin {
            BatchOrigin::World | BatchOrigin::Cell { .. } => Bound::Counts {
                rows: u64::from(rules.world_batch_rows_per_step),
                bytes: rules.world_batch_bytes_per_step,
            },
            BatchOrigin::Service { .. } => Bound::Clock(budget),
        };
        // A batch with nothing left, or made for the types before a reload, is answered by its
        // preparation: its keys are not compared.
        let same_types = batch.types.stamp() == self.cells.types.stamp();
        if origin == BatchOrigin::World && batch.has_work_left() && same_types {
            let sections = batch.sections.iter().map(|section| section.keys.as_slice());
            let links = batch
                .payloads
                .iter()
                .filter(|(_, column)| !column.is_empty());
            let links = links.map(|(key, _)| core::slice::from_ref(key));
            self.check_batch_reach(sections.chain(links))?;
        }
        self.prepare_batch(batch)?;
        let stopwatch = ThreadStopwatch::start();
        let mut progress = BatchProgress::default();
        let first_birth = batch.births;
        let mut records = core::mem::take(&mut self.records);
        records.clear();
        let mut outcome = Ok(());
        while let Some(&(start, count)) = batch.groups.get(batch.next_group) {
            let (rows, bytes) = group_size(batch, start, count);
            let first = progress.groups_applied == 0;
            // The first group of a call is always applied: a group bigger than the bound is
            // applied whole, alone, and counted.
            let past = match &bound {
                Bound::Counts {
                    rows: left,
                    bytes: room,
                } => rows > *left || bytes > *room,
                Bound::Clock(limit) => !first && stopwatch.elapsed().0 >= *limit,
            };
            if past && !first {
                break;
            }
            if let Err(error) = self.apply_group(batch, start, count, &mut records, &mut progress) {
                outcome = Err(error);
                break;
            }
            batch.next_group += 1;
            progress.groups_applied = progress.groups_applied.saturating_add(1);
            let oversized = match &mut bound {
                Bound::Counts {
                    rows: left,
                    bytes: room,
                } => {
                    *left = left.saturating_sub(rows);
                    *room = room.saturating_sub(bytes);
                    past
                }
                // The first group alone past the budget of the clock: bigger than its bound.
                Bound::Clock(limit) => first && stopwatch.elapsed().0 >= *limit,
            };
            if oversized {
                progress.oversized_groups = progress.oversized_groups.saturating_add(1);
                break;
            }
        }
        if outcome.is_ok() {
            outcome = self.apply_links(batch, &mut records, &mut progress);
        }
        progress.groups_left = batch.groups_left();
        let elapsed = stopwatch.elapsed().0;
        if !matches!(origin, BatchOrigin::Service { .. }) && elapsed > budget {
            progress.over_budget = true;
            WorldTally::add(&self.cells.tally.world_batch_over_budget, 1);
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "ecs.world_batch_over_budget: a batch of {} rows took {} ns, past the budget of {} ns; bounds {} rows and {} bytes per step",
                progress.rows_applied,
                elapsed,
                budget,
                rules.world_batch_rows_per_step,
                rules.world_batch_bytes_per_step
            );
        }
        WorldTally::add(
            &self.cells.tally.oversized_groups,
            u64::from(progress.oversized_groups),
        );
        self.notify_list(
            records,
            AppliedFrom::Batch {
                origin,
                births: (first_birth, batch.births),
            },
        );
        outcome.map(|()| progress)
    }

    /// Gives back the reserved handles of the rows of `batch` not applied (a loading
    /// cancelled, a cell that left the view): their generation moves on, and the batch is done.
    /// Returns how many were given back. Its work grows with the batch: a node under a budget
    /// gives a large one back by slices (`cancel_creation_batch_slice`).
    pub fn cancel_creation_batch(&mut self, batch: &mut CreationBatch) -> Result<u32, EcsError> {
        let mut given_back = 0_u32;
        loop {
            let slice = self.cancel_creation_batch_slice(batch, u32::MAX)?;
            given_back = given_back.saturating_add(slice.given_back);
            if slice.done {
                return Ok(given_back);
            }
        }
    }

    /// Gives up `batch` and gives back at most `slice` of its handles (one at the least), so
    /// that a caller reads its clock between two slices. From the first slice on the batch
    /// applies nothing more; it is emptied (`CreationBatch::clear`) once the last one is done,
    /// and dropped before that, its world takes back the rest. A handle whose row was applied,
    /// or refused, counts in the slice and stays as it is.
    ///
    /// # Errors
    ///
    /// `Busy` while the entities are held elsewhere: nothing changed. Any other error is the
    /// fault of one handle, which leaves the batch: the next slice goes on after it.
    pub fn cancel_creation_batch_slice(
        &mut self,
        batch: &mut CreationBatch,
        slice: u32,
    ) -> Result<BatchGivenBack, EcsError> {
        let abandoned = (!batch.given_up).then(|| Arc::clone(&self.cells.abandoned));
        let mut entities = self.cells.entities_mut()?;
        if abandoned.is_some() {
            batch.abandoned = abandoned;
            batch.given_up = true;
            batch.next_group = batch.groups.len();
            batch.links.clear();
            // Done, even before its first application: called again, it gives an empty progress
            // and is never prepared, so reserves nothing.
            batch.prepared = true;
        }
        let mut room = slice.max(1);
        let mut given_back = 0_u32;
        for section in &mut batch.sections {
            if !section.reserved {
                continue;
            }
            while room > 0
                && let Some(handle) = section.handles.pop()
            {
                room -= 1;
                // A row applied holds a live handle, a row refused `DANGLING`: neither is
                // reserved.
                if entities.locate(handle) == Err(EcsError::Reserved) {
                    entities.release(handle)?;
                    given_back += 1;
                }
            }
            if !section.handles.is_empty() {
                return Ok(BatchGivenBack {
                    given_back,
                    done: false,
                });
            }
            section.reserved = false;
        }
        batch.given_up = false;
        Ok(BatchGivenBack {
            given_back,
            done: true,
        })
    }

    /// The first application: the batch checked against the world, each section's count of
    /// rows fixed, its archetype and the order of its rows, and, for a batch that references
    /// its own rows, a handle reserved for each row.
    fn prepare_batch(&mut self, batch: &mut CreationBatch) -> Result<(), EcsError> {
        let same_types = batch.types.stamp() == self.cells.types.stamp();
        if batch.prepared {
            // A batch done or cancelled has nothing left to apply: an empty progress, new keys
            // or not. With work left, a batch split over several steps whose world took new
            // keys between two of them refuses its rest (`ecs.types_changed`); what it created
            // stays.
            return if !batch.has_work_left() || same_types {
                Ok(())
            } else {
                Err(EcsError::TypesChanged)
            };
        }
        if !same_types {
            return Err(EcsError::WrongType);
        }
        self.take_abandoned();
        // Every check first, before anything changes.
        for section in &mut batch.sections {
            let mut lengths = section.columns.iter().map(|column| column.len());
            let count = match lengths.next() {
                Some(first) => {
                    if lengths.any(|len| len != first)
                        || section.declared.is_some_and(|declared| declared != first)
                    {
                        return Err(EcsError::WrongType);
                    }
                    first
                }
                None => section
                    .declared
                    .unwrap_or_else(|| t3dd_base::saturated_u32(section.handles.len())),
            };
            if section.reserved && section.handles.len() != usize::try_from(count).unwrap_or(0) {
                return Err(EcsError::WrongType);
            }
            section.count = count;
        }
        // The rows the groups cover, in the set the world keeps from one batch to the next:
        // the bits set are removed after, so that the set is empty between two batches and
        // keeps its room.
        let mut covered = core::mem::take(&mut self.covered_rows);
        let checked = check_covered(batch, &mut covered);
        forget_covered(batch, &mut covered);
        self.covered_rows = covered;
        checked?;
        for link in &batch.links {
            for (section, row) in [link.source, link.target] {
                let count = section_at(&batch.sections, section)
                    .ok_or(EcsError::NoSuchRow)?
                    .count;
                if row >= count {
                    return Err(EcsError::NoSuchRow);
                }
            }
        }
        let reserve_all = batch.local_references;
        for section in &mut batch.sections {
            let cells: &WorldCells = &self.cells;
            let mut change = cells.stores.begin_change(self.version)?;
            let mut graph = cells.archetypes_mut()?;
            // The dense types of its rows, companions included, sorted: the set its archetype
            // is reached by, in the room of the world (`World::adding`, of every type).
            let arriving = &mut self.adding;
            arriving.clear();
            section.placing.clear();
            section.companions.clear();
            let mut asks_companion = false;
            for &key in &section.keys {
                let decl = cells.types.decl(key)?;
                asks_companion |= decl.companion.is_some();
                if decl.in_archetype() {
                    arriving.push(key);
                }
                let to = match decl.storage {
                    Storage::Dense if cells.stores.has_store(key) => PlaceTo::Column,
                    Storage::Dense => PlaceTo::Dropped,
                    Storage::Keyed => PlaceTo::Keyed,
                };
                section.placing.push(Placing {
                    key,
                    to,
                    references: cells.types.may_hold_references(key),
                });
            }
            section.references = section.placing.iter().any(|way| way.references);
            // The companion of each type that has one, when the section lacks it: in the
            // archetype of its rows, its starting value given to each (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 22
            // (d)), its archetype reached at once with them, none made between (`003-architecture-crates-identites-et-stockage.md` precision 54).
            // Chosen once per section; nothing walked for a section without such a type.
            section.companion_bytes = 0;
            let companions = &mut section.companions;
            let companion_bytes = &mut section.companion_bytes;
            let archetype = arrive_adding(
                cells,
                &self.rules,
                &mut change,
                &mut graph,
                EMPTY_ARCHETYPE,
                arriving,
                (
                    section
                        .keys
                        .iter()
                        .filter(|_| asks_companion)
                        .map(|&key| cells.types.decl(key).map(|decl| (key, decl))),
                    |change: &mut Change<'_>, companion, decl| {
                        if change.has_store(companion) {
                            companions.push((decl, companion));
                        }
                        let bytes = decl.companion.map_or(0, ComponentDecl::value_bytes);
                        *companion_bytes = companion_bytes
                            .saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
                        Ok(())
                    },
                ),
            )?;
            section.archetype = Some(archetype);
            section.at.clear();
            section.at.extend(0..section.count);
            section.origin.clear();
            section.origin.extend(0..section.count);
        }
        // Before the first handle is reserved: a refusal on the way leaves none without a holder.
        if reserve_all || batch.sections.iter().any(|section| section.reserved) {
            batch.abandoned = Some(Arc::clone(&self.cells.abandoned));
        }
        if reserve_all {
            for section in &mut batch.sections {
                if section.reserved {
                    continue;
                }
                let rows = usize::try_from(section.count).map_err(|_| EcsError::Full)?;
                section.handles.clear();
                section.handles.resize(rows, EntityHandle::DANGLING);
                self.reserve_entities(&mut section.handles)?;
                section.reserved = true;
            }
        }
        batch.prepared = true;
        Ok(())
    }

    /// Applies the group of spans `spans[start..start + count]` of `batch`.
    fn apply_group(
        &mut self,
        batch: &mut CreationBatch,
        start: u32,
        count: u32,
        records: &mut Vec<StructureRecord>,
        progress: &mut BatchProgress,
    ) -> Result<(), EcsError> {
        let start = usize::try_from(start).map_err(|_| EcsError::Full)?;
        let end = start.saturating_add(usize::try_from(count).map_err(|_| EcsError::Full)?);
        for at in start..end {
            let Some(&GroupSpan {
                section,
                first,
                rows,
                ..
            }) = batch.spans.get(at)
            else {
                continue;
            };
            self.apply_span(batch, section, (first, rows), records, progress)?;
        }
        Ok(())
    }

    /// Applies the rows `first..first + rows` of `section`. What is the same for every row of
    /// the span is done once: the change of structure opened, the archetype read, the reading
    /// of the group and of the identity found, the versions of the types raised at the end.
    fn apply_span(
        &mut self,
        batch: &mut CreationBatch,
        section_id: SectionId,
        (first, rows): (u32, u32),
        records: &mut Vec<StructureRecord>,
        progress: &mut BatchProgress,
    ) -> Result<(), EcsError> {
        let cells: &WorldCells = &self.cells;
        let CreationBatch {
            sections, births, ..
        } = batch;
        let section_index = section_id.index();
        let section = sections.get(section_index).ok_or(EcsError::NoSuchRow)?;
        let archetype = section.archetype.ok_or(EcsError::NoSuchRow)?;
        let mut change = cells.stores.begin_change(self.version)?;
        let graph = cells.archetypes()?;
        let described = graph.get(archetype)?;
        let grouping = match described.group_key() {
            Some(group_key) => Some((
                section
                    .keys
                    .binary_search(&group_key)
                    .map_err(|_| EcsError::NoComponent)?,
                cells
                    .types
                    .decl(group_key)?
                    .ops()
                    .group_of
                    .ok_or(EcsError::WrongType)?,
            )),
            None => None,
        };
        let span = Span {
            index: section_index,
            archetype,
            columns: described.columns(),
            reserved: section.reserved,
            identity: cells
                .stable_key
                .and_then(|key| section.keys.binary_search(&key).ok()),
            grouping,
        };
        // The rows, with the companions of the section or without: chosen once for the span,
        // never by row.
        let rows = first..first.saturating_add(rows);
        let done = if section.companions.is_empty() {
            apply_rows::<false>(cells, &span, &mut change, sections, rows, records)
        } else {
            apply_rows::<true>(cells, &span, &mut change, sections, rows, records)
        };
        let Done {
            placed,
            refused,
            handles_refused,
            values_refused,
            outcome,
        } = done;
        // The versions of the types, raised once for the rows placed.
        if placed > 0 {
            change.touch(described.by_name());
            if let Some(section) = sections.get(section_index) {
                for way in &section.placing {
                    if way.to == PlaceTo::Keyed {
                        change.touch(&[way.key]);
                    }
                }
            }
        }
        drop(graph);
        drop(change);
        // Counted once the entities are placed: the range of the births never overruns.
        *births = births.saturating_add(placed);
        progress.rows_applied = progress
            .rows_applied
            .saturating_add(placed)
            .saturating_add(refused)
            .saturating_add(handles_refused)
            .saturating_add(values_refused);
        progress.identities_refused = progress.identities_refused.saturating_add(refused);
        progress.handles_refused = progress.handles_refused.saturating_add(handles_refused);
        progress.values_refused = progress.values_refused.saturating_add(values_refused);
        // The identities refused are counted row by row, with the first of them
        // (`WorldTally::identity_refused`).
        WorldTally::add(&self.cells.tally.values_refused, u64::from(values_refused));
        outcome
    }

    /// Makes the links of `batch` whose two rows are created; a link one of whose rows was
    /// refused is given up and counted. Both leave the list: a later call walks only the
    /// links still waiting.
    fn apply_links(
        &mut self,
        batch: &mut CreationBatch,
        records: &mut Vec<StructureRecord>,
        progress: &mut BatchProgress,
    ) -> Result<(), EcsError> {
        let CreationBatch {
            sections,
            links,
            payloads,
            ..
        } = batch;
        let mut outcome = Ok(());
        links.retain(|&link| {
            // Past a failure, every link left waits for the next call, the failing one too.
            if outcome.is_err() {
                return true;
            }
            let source = handle_at(sections, link.source);
            let target = handle_at(sections, link.target);
            if self.contains(source) && self.contains(target) {
                return match self.make_link(payloads, link, source, target, records) {
                    Ok(()) => false,
                    Err(error) => {
                        outcome = Err(error);
                        true
                    }
                };
            }
            if settled_at(sections, link.source) && settled_at(sections, link.target) {
                // Both rows are done and one has no entity: the link is given up.
                progress.links_refused = progress.links_refused.saturating_add(1);
                return false;
            }
            true
        });
        outcome
    }

    /// Links `source` to `target` as `link` says.
    fn make_link(
        &mut self,
        payloads: &[(ComponentKey, Box<dyn DetachedColumn>)],
        link: BatchLink,
        source: EntityHandle,
        target: EntityHandle,
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        let payload = payloads
            .iter()
            .find(|(key, _)| *key == link.relation)
            .and_then(|(_, column)| column.row(link.payload))
            .ok_or(EcsError::NoSuchRow)?;
        let decl = self.cells.types.decl(link.relation)?;
        let rule = decl.relation.ok_or(EcsError::NotRelation)?;
        self.cells
            .pairs(link.relation)?
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?
            .link(
                source,
                target,
                BundleValue::Reflected(payload),
                rule.targets,
                decl.ops().order_of,
            )?;
        self.cells
            .stores
            .raise_type_version(link.relation, self.version);
        records.extend(link_records(
            source,
            target,
            link.relation,
            StructureKind::Relate,
        ));
        Ok(())
    }
}

/// What every row of a span shares, read once.
struct Span<'g> {
    /// The rank of the section.
    index: usize,
    archetype: ArchetypeId,
    /// The columns of the archetype.
    columns: &'g [ComponentKey],
    /// Whether the handles of the section were reserved in advance.
    reserved: bool,
    /// The column of the section holding the stable identity, if any.
    identity: Option<usize>,
    /// The column of the section holding the group key, and what reads the group from it.
    grouping: Option<(usize, GroupOf)>,
}

/// What became of a row of a span.
enum RowDone {
    /// Applied by an earlier call.
    Before,
    /// Its handle given in advance not reserved: refused, its values dropped.
    HandleRefused,
    /// Its identity held already: refused, its values dropped.
    Refused,
    /// A value whose walk of the references refused it: refused, its values dropped.
    ValueRefused,
    /// Its entity created and placed.
    Placed,
}

/// What the rows of a span became.
struct Done {
    placed: u32,
    refused: u32,
    handles_refused: u32,
    values_refused: u32,
    outcome: Result<(), EcsError>,
}

/// Applies the rows `rows` of the section of `span`, with the companions of the section when
/// `COMPANIONS`; stops on the first error.
fn apply_rows<const COMPANIONS: bool>(
    cells: &WorldCells,
    span: &Span<'_>,
    change: &mut Change<'_>,
    sections: &mut [Section],
    rows: core::ops::Range<u32>,
    records: &mut Vec<StructureRecord>,
) -> Done {
    let mut done = Done {
        placed: 0,
        refused: 0,
        handles_refused: 0,
        values_refused: 0,
        outcome: Ok(()),
    };
    for row in rows {
        match apply_row::<COMPANIONS>(cells, span, change, sections, row, records) {
            Ok(RowDone::Placed) => done.placed = done.placed.saturating_add(1),
            Ok(RowDone::Refused) => done.refused = done.refused.saturating_add(1),
            Ok(RowDone::HandleRefused) => {
                done.handles_refused = done.handles_refused.saturating_add(1);
            }
            Ok(RowDone::ValueRefused) => {
                done.values_refused = done.values_refused.saturating_add(1);
            }
            Ok(RowDone::Before) => {}
            Err(error) => {
                done.outcome = Err(error);
                break;
            }
        }
    }
    done
}

/// Applies the row `row` of the section of `span`: its entity created, its values moved out
/// of the detached columns (the last row of the section taking its place there), and, when
/// `COMPANIONS`, the starting value of each companion of the section pushed.
fn apply_row<const COMPANIONS: bool>(
    cells: &WorldCells,
    span: &Span<'_>,
    change: &mut Change<'_>,
    sections: &mut [Section],
    row: u32,
    records: &mut Vec<StructureRecord>,
) -> Result<RowDone, EcsError> {
    let row_index = usize::try_from(row).map_err(|_| EcsError::Full)?;
    let section = sections.get(span.index).ok_or(EcsError::NoSuchRow)?;
    let position = *section.at.get(row_index).ok_or(EcsError::NoSuchRow)?;
    let references = section.references;
    if position == u32::MAX {
        return Ok(RowDone::Before);
    }
    // The identity first: a row whose identity is held already is refused, its values
    // dropped.
    let identity = span
        .identity
        .and_then(|at| section.columns.get(at))
        .and_then(|column| column.row(position))
        .and_then(value_as::<StableIdentity>)
        .map(|identity| identity.0);
    let holder = match identity {
        Some(id) => cells.index()?.find(id),
        None => None,
    };
    if let Some(holder) = holder {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            line = crate::deferred::IDENTITY_REFUSED_LINE,
            "a row of a batch holds a stable identity already held"
        );
        let section = sections.get_mut(span.index).ok_or(EcsError::NoSuchRow)?;
        // The entity refused: the handle given in advance, if one was; a batch names no
        // system.
        let mut refused = EntityHandle::DANGLING;
        if span.reserved
            && let Some(&handle) = section.handles.get(row_index)
        {
            cells.entities_mut()?.release(handle)?;
            refused = handle;
        }
        cells.tally.identity_refused(refused, holder, "");
        refuse_row(section, row_index, position)?;
        return Ok(RowDone::Refused);
    }
    let group = match span.grouping {
        Some((at, group_of)) => section
            .columns
            .get(at)
            .and_then(|column| column.row(position))
            .and_then(|value| group_of(value as &dyn Any))
            .ok_or(EcsError::WrongType)?,
        None => 0,
    };
    // The handle before any row moves: a handle given as reserved that is not (cancelled, or
    // used elsewhere by the caller) refuses the row, its values dropped, counted; the batch
    // goes on.
    let handle = {
        let mut entities = cells.entities_mut()?;
        let section = sections.get_mut(span.index).ok_or(EcsError::NoSuchRow)?;
        if span.reserved {
            let handle = section.handle(row);
            if entities.locate(handle) != Err(EcsError::Reserved) {
                drop(entities);
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "world.handle_refused: a row of a batch was given a handle that is not reserved"
                );
                refuse_row(section, row_index, position)?;
                return Ok(RowDone::HandleRefused);
            }
            handle
        } else {
            let handle = entities.reserve()?;
            if section.handles.len() <= row_index {
                section
                    .handles
                    .resize(row_index + 1, EntityHandle::DANGLING);
            }
            if let Some(slot) = section.handles.get_mut(row_index) {
                *slot = handle;
            }
            handle
        }
    };
    // The local references of the values replaced by the handles of the batch, in every column
    // before the row is placed: a value the walk refuses (a reference deeper than a path can
    // name, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34 point 13) refuses the row, its handle given back,
    // its values dropped, counted and said in the journal; the batch goes on. A row placed
    // before that names this one keeps the handle given back: a stale handle, as that of an
    // entity destroyed.
    if references && !resolve_row(cells, span, sections, position)? {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            line = crate::deferred::VALUE_REFUSED_LINE,
            "a row of a batch holds a reference to an entity deeper than a path to a field can name; it was refused"
        );
        cells.entities_mut()?.release(handle)?;
        let section = sections.get_mut(span.index).ok_or(EcsError::NoSuchRow)?;
        refuse_row(section, row_index, position)?;
        return Ok(RowDone::ValueRefused);
    }
    let allocated = change.allocate_row(span.archetype, span.columns, group, handle);
    let section = sections.get_mut(span.index).ok_or(EcsError::NoSuchRow)?;
    let new_row = match allocated {
        Ok(row) => row,
        Err(error) => {
            // The handle taken for this try alone goes back: the next call takes another, and
            // one reserved in advance stays with its row.
            if !span.reserved {
                cells.entities_mut()?.release(handle)?;
                if let Some(slot) = section.handles.get_mut(row_index) {
                    *slot = EntityHandle::DANGLING;
                }
            }
            return Err(error);
        }
    };
    let Section {
        columns,
        placing,
        companions,
        ..
    } = section;
    for (column, way) in columns.iter_mut().zip(placing.iter()) {
        match way.to {
            PlaceTo::Column => {
                change.push_detached(way.key, span.archetype, new_row, &mut **column, position)?;
            }
            PlaceTo::Dropped => column.swap_remove(position)?,
            PlaceTo::Keyed => {
                cells
                    .keyed(way.key)?
                    .try_borrow_mut()
                    .map_err(|_| EcsError::Busy)?
                    .insert_detached(handle, &mut **column, position)?;
            }
        }
    }
    if COMPANIONS {
        for &(asking, companion) in companions.iter() {
            stage_companion(change, companion, asking)?;
            change.push_staged(companion, span.archetype, new_row)?;
        }
    }
    cells.entities_mut()?.place_reserved(
        handle,
        Location {
            archetype: span.archetype,
            row: new_row,
        },
    )?;
    if let Some(id) = identity {
        cells.index_mut()?.insert(id, handle)?;
    }
    records.push(StructureRecord::new(handle, None, StructureKind::Create, 0));
    let section = sections.get_mut(span.index).ok_or(EcsError::NoSuchRow)?;
    settle(section, row_index, position)?;
    Ok(RowDone::Placed)
}

/// Replaces the local references of the values at `position` of the section of `span` by the
/// handles of the batch, through the table of the freeze (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34
/// point 12): only the columns of the types that may hold one, each value entered by one read
/// per part that may. Whether every value was taken: `false` for a value the walk refuses.
fn resolve_row(
    cells: &WorldCells,
    span: &Span<'_>,
    sections: &mut [Section],
    position: u32,
) -> Result<bool, EcsError> {
    let table = cells.types.reference_table();
    // The section borrowed once for all its columns, the others beside it for the references.
    let (before, rest) = sections.split_at_mut(span.index);
    let (section, after) = rest.split_first_mut().ok_or(EcsError::NoSuchRow)?;
    let Section {
        columns,
        handles,
        placing,
        ..
    } = section;
    let view = SectionsView {
        before,
        current: handles,
        after,
    };
    for (column, way) in columns.iter_mut().zip(placing.iter()) {
        if way.references
            && let Some(value) = column.row_mut(position)
            && table
                .map_references(way.key, value, &mut |handle| view.resolve(handle))
                .is_err()
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The handles of the sections of a batch, the current one borrowed apart.
struct SectionsView<'a> {
    before: &'a [Section],
    current: &'a [EntityHandle],
    after: &'a [Section],
}

impl SectionsView<'_> {
    /// The handle a local reference `handle` stands for: the handle of its row, `DANGLING`
    /// for a row that has none; any other handle as it is.
    fn resolve(&self, handle: EntityHandle) -> EntityHandle {
        let Some((section, row)) = local_place(handle) else {
            return handle;
        };
        let section = usize::try_from(section).unwrap_or(usize::MAX);
        let handles: &[EntityHandle] = match section.cmp(&self.before.len()) {
            core::cmp::Ordering::Less => self
                .before
                .get(section)
                .map_or(&[], |section| section.handles.as_slice()),
            core::cmp::Ordering::Equal => self.current,
            core::cmp::Ordering::Greater => self
                .after
                .get(section - self.before.len() - 1)
                .map_or(&[], |section| section.handles.as_slice()),
        };
        handle_of_row(handles, row)
    }
}

/// Refuses the row `row` of `section`, at `position` in the columns: its values dropped, its
/// handle `DANGLING`, the row settled.
fn refuse_row(section: &mut Section, row: usize, position: u32) -> Result<(), EcsError> {
    for column in &mut section.columns {
        column.swap_remove(position)?;
    }
    if let Some(handle) = section.handles.get_mut(row) {
        *handle = EntityHandle::DANGLING;
    }
    settle(section, row, position)
}

/// The row `row` of `section`, applied from `position`: the last row of the columns took its
/// place there.
fn settle(section: &mut Section, row: usize, position: u32) -> Result<(), EcsError> {
    let last = u32::try_from(section.origin.len())
        .map_err(|_| EcsError::Full)?
        .checked_sub(1)
        .ok_or(EcsError::NoSuchRow)?;
    let moved = *section
        .origin
        .get(usize::try_from(last).map_err(|_| EcsError::Full)?)
        .ok_or(EcsError::NoSuchRow)?;
    if position != last {
        if let Some(slot) = section
            .origin
            .get_mut(usize::try_from(position).map_err(|_| EcsError::Full)?)
        {
            *slot = moved;
        }
        if let Some(slot) = section
            .at
            .get_mut(usize::try_from(moved).map_err(|_| EcsError::Full)?)
        {
            *slot = position;
        }
    }
    section.origin.pop();
    if let Some(slot) = section.at.get_mut(row) {
        *slot = u32::MAX;
    }
    Ok(())
}

/// Whether every row of `batch` belongs to a group, each span within its section, and the rows
/// each span is the first to hold (`GroupSpan::fresh`): the rows
/// numbered one section after the other (`Section::first`), each row a group covers set in
/// `covered`, empty, and counted once. A span within its section sets bits of that section
/// only: every row is covered when the bits set are as many as the rows of the batch.
/// `NoSuchRow` for a span past the rows of its section or for a row in no group.
fn check_covered(batch: &mut CreationBatch, covered: &mut BitSet) -> Result<(), EcsError> {
    let mut next = 0_usize;
    for section in &mut batch.sections {
        section.first = next;
        next = next
            .checked_add(usize::try_from(section.count).map_err(|_| EcsError::Full)?)
            .ok_or(EcsError::Full)?;
    }
    let mut set = 0_usize;
    for span in &mut batch.spans {
        let section = section_at(&batch.sections, span.section.0).ok_or(EcsError::NoSuchRow)?;
        let end = span_end(section, span.first, span.rows).ok_or(EcsError::NoSuchRow)?;
        span.fresh = 0;
        for row in span.first..end {
            let bit = section
                .first
                .saturating_add(usize::try_from(row).map_err(|_| EcsError::Full)?);
            span.fresh += u32::from(covered.insert(bit));
        }
        set = set.saturating_add(usize::try_from(span.fresh).map_err(|_| EcsError::Full)?);
    }
    if set != next {
        return Err(EcsError::NoSuchRow);
    }
    Ok(())
}

/// The end of the span of `rows` rows from `first` in `section`, `None` past its rows.
fn span_end(section: &Section, first: u32, rows: u32) -> Option<u32> {
    first.checked_add(rows).filter(|&end| end <= section.count)
}

/// Removes from `covered` the rows `check_covered` set for `batch`, whatever its outcome: those
/// of the spans within their section, the only ones it may have set. The cost follows the rows
/// of the batch, never the room of the set.
fn forget_covered(batch: &CreationBatch, covered: &mut BitSet) {
    for &GroupSpan {
        section,
        first,
        rows,
        ..
    } in &batch.spans
    {
        let Some(section) = batch.sections.get(section.index()) else {
            continue;
        };
        let Some(end) = span_end(section, first, rows) else {
            continue;
        };
        for row in first..end {
            if let Ok(row) = usize::try_from(row) {
                covered.remove(section.first.saturating_add(row));
            }
        }
    }
}

/// The rows and the bytes the group of spans `spans[start..start + count]` creates: a row of two
/// groups, or twice in one, counts in the first span that holds it.
fn group_size(batch: &CreationBatch, start: u32, count: u32) -> (u64, u64) {
    let start = usize::try_from(start).unwrap_or(usize::MAX);
    let end = start.saturating_add(usize::try_from(count).unwrap_or(0));
    batch.spans.get(start..end).unwrap_or(&[]).iter().fold(
        (0_u64, 0_u64),
        |(rows, bytes), &GroupSpan { section, fresh, .. }| {
            let row_bytes = batch.sections.get(section.index()).map_or(0, |section| {
                section.row_bytes.saturating_add(section.companion_bytes)
            });
            (
                rows.saturating_add(u64::from(fresh)),
                bytes.saturating_add(u64::from(fresh).saturating_mul(row_bytes)),
            )
        },
    )
}

/// The budget of the clock of a creation batch under `rules`, in nanoseconds:
/// `ecs.apply.batch_budget_fraction` of their nominal step, judged within its declared range
/// by the world (`EcsRules::check`), never brought back here; made whole by `fraction_of`,
/// within `0..=step_nanos` for a fraction of its range. Computed by the world when it takes its
/// rules or the facts of its step, never by a batch (`World::batch_budget`).
pub(crate) fn batch_budget_of(rules: &EcsRules) -> u64 {
    fraction_of(rules.facts.step_nanos, rules.apply_batch_budget_fraction)
}

#[cfg(test)]
mod tests {
    use t3dd_base::KIB;

    use super::{CreationBatch, batch_budget_of};
    use crate::settings::{EcsApplySettings, EcsSettings};
    use crate::{BatchOrigin, EcsError, EcsFacts, EcsRules, TypeRegistry, World};

    /// A batch dropped at its last row gives back the handle of that row alone: the world never
    /// sorts nor walks those of the rows applied.
    #[test]
    fn a_batch_dropped_gives_back_the_handles_of_the_rows_left_alone() -> Result<(), EcsError> {
        const ROWS: u32 = 8;
        let mut rules = crate::test_support::test_rules();
        rules.world_batch_rows_per_step = ROWS - 1;
        let mut world = World::new(&TypeRegistry::new().freeze()?, &rules)?;
        let mut batch = CreationBatch::new(world.types());
        let section = batch.section(&[])?;
        batch.rows(section, ROWS)?;
        // A handle is reserved for every row.
        batch.local_reference(section, 0)?;
        for row in 0..ROWS {
            batch.group(&[(section, row, 1)])?;
        }
        assert_eq!(
            world
                .apply_creation_batch(&mut batch, BatchOrigin::World)?
                .groups_left,
            1
        );
        let left = batch.sections[0].handle(ROWS - 1);
        drop(batch);
        assert_eq!(world.cells.abandoned.take(), [left]);
        Ok(())
    }

    /// The budget of the clock of a batch `Service` follows `ecs.apply.batch_budget_fraction`:
    /// two shares of the step, two budgets, each the share of the step the rules were made of.
    #[test]
    fn the_budget_of_a_batch_follows_its_setting() -> Result<(), std::num::TryFromIntError> {
        let facts = EcsFacts {
            l1d_bytes: Some(u32::try_from(64 * KIB)?),
            step_nanos: 8_000_000,
            ..crate::test_support::test_facts()
        };
        let budget = |fraction: f64| {
            let settings = EcsSettings {
                apply: EcsApplySettings {
                    batch_budget_fraction: fraction,
                    ..EcsApplySettings::default()
                },
                ..EcsSettings::default()
            };
            batch_budget_of(&EcsRules::from_settings(&settings, facts))
        };
        assert_eq!(budget(0.125), 1_000_000);
        assert_eq!(budget(0.5), 4_000_000);
        Ok(())
    }

    /// Fixed (test): a count, the type of the rows of the batches of the tests.
    #[derive(
        Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect, crate::Component,
    )]
    #[reflect(name = "cleared.count")]
    struct Count(u32);

    /// What a row follows: a link, one target.
    #[derive(
        Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect, crate::Component,
    )]
    #[reflect(name = "cleared.follows")]
    #[component(relation(targets = "one", on_target_destroyed = "remove"))]
    struct Follows;

    /// A size, the second type of the sections of the tests.
    #[derive(
        Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect, crate::Component,
    )]
    #[reflect(name = "cleared.size")]
    struct Size(u8);

    /// The types of the tests of the emptying.
    static CLEARED: crate::ComponentSet = crate::component_set!(cleared: Count, Size, Follows);

    /// The bytes a batch keeps for its next fillings and does not use now: the stashes of its
    /// sections, the sections kept and the list of their places.
    fn kept_bytes(batch: &super::CreationBatch) -> u64 {
        let stashes = batch
            .sections
            .iter()
            .map(|section| super::stash_bytes(&section.stash))
            .sum::<u64>();
        let spare = batch
            .spare
            .iter()
            .flatten()
            .map(super::Section::room_bytes)
            .sum::<u64>();
        let places = u64::try_from(crate::held::room_of(&batch.spare)).unwrap_or(u64::MAX);
        stashes + spare + places
    }

    /// A trim of the buffers gives back the columns a section stashed and the sections kept
    /// that the filling does not employ, and counts their bytes (a trim of the arenas or of the
    /// pools, nothing): what the batch keeps falls to zero, a second
    /// trim gives back nothing, and the batch, emptied and filled again, is applied as before.
    #[test]
    fn a_trim_gives_back_what_the_batch_keeps_unused() -> Result<(), crate::EcsError> {
        let types = crate::test_support::types_of(&[&CLEARED])?;
        let mut world = crate::World::new(&types, &crate::test_support::test_rules())?;
        let count = crate::test_support::type_key::<Count>(&world)?;
        let size = crate::test_support::type_key::<Size>(&world)?;
        let mut batch = super::CreationBatch::new(world.types());
        // Two sections kept; then a filling of one section of no type at the first place,
        // which stashes the column of counts, the second section kept unused.
        let counts = batch.section(&[count])?;
        batch.column(counts, count)?.push_reflected(&Count(1))?;
        batch.section(&[size])?;
        batch.clear()?;
        batch.section(&[])?;
        let kept = kept_bytes(&batch);
        assert!(kept > 0);
        let trim = |batch: &mut super::CreationBatch, scope| {
            let mut report = t3dd_alloc::TrimReport::new();
            batch.trim(scope, &mut report, &mut crate::RoomToFree::default());
            report.total_bytes()
        };
        // A scope that does not cover the buffers gives nothing back.
        for scope in [t3dd_alloc::TrimScope::Arenas, t3dd_alloc::TrimScope::Pools] {
            assert_eq!(trim(&mut batch, scope), 0);
            assert_eq!(kept_bytes(&batch), kept);
        }
        assert_eq!(trim(&mut batch, t3dd_alloc::TrimScope::Buffers), kept);
        assert_eq!(kept_bytes(&batch), 0);
        assert_eq!(trim(&mut batch, t3dd_alloc::TrimScope::All), 0);
        // Used again: emptied, filled, applied whole.
        batch.clear()?;
        let counts = batch.section(&[count])?;
        for row in 0..2 {
            batch.column(counts, count)?.push_reflected(&Count(row))?;
        }
        batch.group(&[(counts, 0, 2)])?;
        assert!(
            world
                .apply_creation_batch(&mut batch, crate::BatchOrigin::World)?
                .done()
        );
        assert_eq!(world.status()?.entities, 2);
        Ok(())
    }

    /// A section inserted in the middle of a filling, then taken out, then put back, step after
    /// step: the batch never holds more sections than its largest filling, nor more places to
    /// keep them; each section keeps the columns of the types it held, one per type at most.
    #[test]
    fn the_sections_kept_are_bound_by_the_largest_filling() -> Result<(), crate::EcsError> {
        let types = crate::test_support::types_of(&[&CLEARED])?;
        let world = crate::World::new(&types, &crate::test_support::test_rules())?;
        let count = crate::test_support::type_key::<Count>(&world)?;
        let size = crate::test_support::type_key::<Size>(&world)?;
        let mut batch = super::CreationBatch::new(world.types());
        let shapes: [&[&[crate::ComponentKey]]; 4] = [
            &[&[count], &[size]],
            &[&[count], &[count, size], &[size]],
            &[&[size], &[count]],
            &[&[count, size], &[count], &[size]],
        ];
        // Fixed (test): the rounds of the shapes, each played several times.
        const ROUNDS: usize = 64;
        for round in 0..ROUNDS {
            let shape = shapes[round % shapes.len()];
            for keys in shape {
                batch.section(keys)?;
            }
            batch.clear()?;
            let held = batch.spare.iter().filter(|slot| slot.is_some()).count();
            assert_eq!(held, batch.spare_count);
            assert!(
                batch.spare.len() <= 3,
                "a place per section of the largest filling"
            );
            assert!(held <= 3, "no more sections than the largest filling");
            for section in batch.spare.iter().flatten() {
                assert!(section.stash.len() + section.keys.len() <= 2);
            }
        }
        Ok(())
    }

    /// A batch applied whole whose link could not be made (its store of links borrowed
    /// elsewhere) is not emptied: the link would be lost in silence (`Busy`). Applied again,
    /// the link made, it is.
    #[test]
    fn a_batch_whose_links_wait_is_not_cleared() -> Result<(), crate::EcsError> {
        let mut world = crate::test_support::world_of_sets(&[&CLEARED])?;
        let count = crate::test_support::type_key::<Count>(&world)?;
        let follows = crate::test_support::type_key::<Follows>(&world)?;
        let mut batch = super::CreationBatch::new(world.types());
        let rows = batch.section(&[count])?;
        for row in 0..2 {
            batch.column(rows, count)?.push_reflected(&Count(row))?;
        }
        batch.link(follows, (rows, 1), (rows, 0), &Follows)?;
        batch.group(&[(rows, 0, 2)])?;
        let cells = std::sync::Arc::clone(&world.cells);
        let held = cells
            .pairs(follows)?
            .try_borrow_mut()
            .map_err(|_| crate::EcsError::Busy)?;
        assert_eq!(
            world.apply_creation_batch(&mut batch, crate::BatchOrigin::World),
            Err(crate::EcsError::Busy)
        );
        drop(held);
        drop(cells);
        assert_eq!(batch.groups_left(), 0);
        assert_eq!(batch.clear(), Err(crate::EcsError::Busy));
        assert_eq!(batch.section_count(), 1);
        assert!(
            world
                .apply_creation_batch(&mut batch, crate::BatchOrigin::World)?
                .done()
        );
        batch.clear()?;
        assert_eq!(world.status()?.entities, 2);
        Ok(())
    }

    /// Fixed (test): the rows of the big batch the trim is tried after: a set of rows covered
    /// of half a kibibyte.
    const BIG_BATCH_ROWS: u32 = 1 << 12;

    /// The bytes a trim of the buffers of `world` gives back.
    fn trimmed(world: &mut crate::World) -> Result<u64, crate::EcsError> {
        let mut report = t3dd_alloc::TrimReport::new();
        world.trim(t3dd_alloc::TrimScope::Buffers, &mut report)?;
        Ok(report.total_bytes())
    }

    /// A trim of the buffers gives back the set of the rows covered the world keeps, and counts
    /// its bytes: the other buffers given back by a first trim, the set kept aside, a second
    /// trim with the set gives back the bytes of the set exactly. A third gives back nothing.
    #[test]
    fn a_trim_gives_back_the_rows_covered() -> Result<(), crate::EcsError> {
        let types = crate::test_support::types_of(&[&CLEARED])?;
        let mut rules = crate::test_support::test_rules();
        rules.world_batch_rows_per_step = BIG_BATCH_ROWS;
        let mut world = crate::World::new(&types, &rules)?;
        let count = crate::test_support::type_key::<Count>(&world)?;
        let mut batch = super::CreationBatch::new(world.types());
        let rows = batch.section(&[count])?;
        for row in 0..BIG_BATCH_ROWS {
            batch.column(rows, count)?.push_reflected(&Count(row))?;
        }
        batch.group(&[(rows, 0, BIG_BATCH_ROWS)])?;
        assert!(
            world
                .apply_creation_batch(&mut batch, crate::BatchOrigin::World)?
                .done()
        );
        let set_bytes = u64::try_from(world.covered_rows.capacity() / crate::held::BYTE_BITS)
            .unwrap_or(u64::MAX);
        let rows = usize::try_from(BIG_BATCH_ROWS).unwrap_or(usize::MAX);
        assert!(set_bytes >= u64::try_from(rows / crate::held::BYTE_BITS).unwrap_or(u64::MAX));
        let set = core::mem::take(&mut world.covered_rows);
        trimmed(&mut world)?;
        world.covered_rows = set;
        assert_eq!(trimmed(&mut world)?, set_bytes);
        assert_eq!(world.covered_rows.capacity(), 0);
        assert_eq!(trimmed(&mut world)?, 0);
        Ok(())
    }
}
