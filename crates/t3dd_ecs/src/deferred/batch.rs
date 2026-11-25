//! The loading in bulk under a budget (docs/design/ecs.md §3.8, EX-31): a `CreationBatch` is
//! filled off the frame (sections by archetype in detached columns, handles reserved in
//! advance, a table of groups never cut), then applied in an exclusive node that holds the
//! world, in several steps if need be. Whoever applies it says where it comes from
//! (`BatchOrigin`): a batch of the game (`World`) and the content of a cell (`Cell`) are cut by
//! counts, never by the clock, so that the same value gives the same cuts everywhere; a batch
//! of a service (`Service`) is cut by the budget of the clock. The origin and the range of the
//! births reach the observers of structure (`AppliedFrom::Batch`): the rollback keeps one entry
//! per application of a batch there, under its option only.

use core::any::Any;

use t3dd_base::ThreadStopwatch;
use t3dd_reflect::{Reflect, value_as};

use crate::deferred::lanes::{pending_handle, pending_rank};
use crate::deferred::values::replace_references;
use crate::entity::EntityHandle;
use crate::entity::observer::{AppliedFrom, BatchOrigin, StructureKind, StructureRecord};
use crate::entity::table::Location;
use crate::entity::world::{World, WorldCells, link_records, step_archetype};
use crate::identity::StableIdentity;
use crate::registry::archetype::EMPTY_ARCHETYPE;
use crate::registry::decl::{BundleValue, Storage};
use crate::registry::detached::DetachedColumn;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey};

/// A section of a creation batch: one archetype.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SectionId(u32);

impl SectionId {
    /// The rank of the section.
    fn index(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}

/// The rows of one archetype in a batch.
struct Section {
    /// Its types, sorted.
    keys: Vec<ComponentKey>,
    /// One detached column per type, in the order of `keys`.
    columns: Vec<Box<dyn DetachedColumn>>,
    /// The handle of each row, by its first rank: reserved in advance, or taken at the
    /// application; `DANGLING` for a row refused.
    handles: Vec<EntityHandle>,
    /// Whether the handles are reserved in advance.
    reserved: bool,
    /// The rank in the batch of its first row: what a local reference names.
    base: u32,
    /// Where each row is now in the columns, by its first rank (a row applied leaves the last
    /// one in its place); `u32::MAX` once applied.
    at: Vec<u32>,
    /// The first rank of each row by where it is now.
    origin: Vec<u32>,
    /// Its archetype in the world it is applied to, found at the first application.
    archetype: Option<ArchetypeId>,
    /// The bytes of one row: the sizes of its types.
    row_bytes: u64,
}

/// A link of a batch, between two rows of it (by their rank in the batch).
#[derive(Clone, Copy, Debug)]
struct BatchLink {
    relation: ComponentKey,
    source: u32,
    target: u32,
    payload: u32,
    done: bool,
}

/// The counters of the creation batches a world keeps for `world.status`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct BatchCounters {
    /// The applications of batches `World` or `Cell` past their part of the step.
    pub(crate) over_budget: u64,
    /// The groups bigger than their bound.
    pub(crate) oversized_groups: u64,
    /// The rows refused for an identity already held.
    pub(crate) identities_refused: u64,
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
}

impl BatchProgress {
    /// Whether the whole batch is applied.
    pub fn done(&self) -> bool {
        self.groups_left == 0
    }
}

/// Entities to create in bulk, under a budget (`World::apply_creation_batch`).
pub struct CreationBatch {
    types: FrozenTypes,
    sections: Vec<Section>,
    /// Each group, its spans `spans[start..start + count]`.
    groups: Vec<(u32, u32)>,
    spans: Vec<(SectionId, u32, u32)>,
    links: Vec<BatchLink>,
    /// The payloads of the links, one detached column per type of link.
    payloads: Vec<(ComponentKey, Box<dyn DetachedColumn>)>,
    /// The next group to apply.
    next_group: usize,
    /// The rows applied so far, in the order of application.
    births: u32,
    /// Whether rows reference other rows of the batch: then every handle is reserved at the
    /// first application.
    local_references: bool,
    /// The types a world of arrival did not have, removed (`World::extract`).
    pub(crate) absent: Vec<&'static str>,
}

impl CreationBatch {
    /// An empty batch of the types of `types`.
    pub fn new(types: &FrozenTypes) -> Self {
        Self {
            types: types.clone(),
            sections: Vec::new(),
            groups: Vec::new(),
            spans: Vec::new(),
            links: Vec::new(),
            payloads: Vec::new(),
            next_group: 0,
            births: 0,
            local_references: false,
            absent: Vec::new(),
        }
    }

    /// The types of the batch.
    pub fn types(&self) -> &FrozenTypes {
        &self.types
    }

    /// A section of the types `keys` (dense or keyed, no link): one detached column each.
    pub fn section(&mut self, keys: &[ComponentKey]) -> Result<SectionId, EcsError> {
        let mut sorted = keys.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let mut columns = Vec::with_capacity(sorted.len());
        let mut row_bytes = 0_u64;
        for &key in &sorted {
            let decl = self.types.decl(key)?;
            if decl.relation.is_some() {
                return Err(EcsError::WrongType);
            }
            row_bytes =
                row_bytes.saturating_add(u64::try_from(decl.value_bytes()).unwrap_or(u64::MAX));
            columns.push(decl.detached());
        }
        let id = SectionId(u32::try_from(self.sections.len()).map_err(|_| EcsError::Full)?);
        self.sections.push(Section {
            keys: sorted,
            columns,
            handles: Vec::new(),
            reserved: false,
            base: 0,
            at: Vec::new(),
            origin: Vec::new(),
            archetype: None,
            row_bytes,
        });
        Ok(id)
    }

    /// The detached column of the type `key` of `section`, to fill.
    pub fn column(
        &mut self,
        section: SectionId,
        key: ComponentKey,
    ) -> Result<&mut dyn DetachedColumn, EcsError> {
        let section = self
            .sections
            .get_mut(section.index())
            .ok_or(EcsError::NoSuchRow)?;
        let at = section
            .keys
            .binary_search(&key)
            .map_err(|_| EcsError::NoComponent)?;
        section
            .columns
            .get_mut(at)
            .map(|column| &mut **column)
            .ok_or(EcsError::NoComponent)
    }

    /// The handles reserved in advance (`World::reserve_entities`) for the rows of `section`,
    /// one per row, in order.
    pub fn use_reserved(
        &mut self,
        section: SectionId,
        handles: &[EntityHandle],
    ) -> Result<(), EcsError> {
        let section = self
            .sections
            .get_mut(section.index())
            .ok_or(EcsError::NoSuchRow)?;
        section.handles.clear();
        section.handles.extend_from_slice(handles);
        section.reserved = true;
        Ok(())
    }

    /// A group: its spans `(section, first row, count of rows)`, applied in this order, never
    /// cut.
    pub fn group(&mut self, spans: &[(SectionId, u32, u32)]) -> Result<(), EcsError> {
        let start = u32::try_from(self.spans.len()).map_err(|_| EcsError::Full)?;
        let count = u32::try_from(spans.len()).map_err(|_| EcsError::Full)?;
        self.spans.extend_from_slice(spans);
        self.groups.push((start, count));
        Ok(())
    }

    /// A link of the type `relation` from the row `source` to the row `target` (sections and
    /// rows of the batch), with `payload`.
    pub fn link(
        &mut self,
        relation: ComponentKey,
        source: (SectionId, u32),
        target: (SectionId, u32),
        payload: &dyn Reflect,
    ) -> Result<(), EcsError> {
        let source = self.rank_of(source)?;
        let target = self.rank_of(target)?;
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
            source,
            target,
            payload,
            done: false,
        });
        self.local_references = true;
        Ok(())
    }

    /// The rank in the batch of the row `row` of `section`: what a field of a value names to
    /// reference another row of the batch (`CreationBatch::local_reference`).
    pub fn rank_of(&mut self, (section, row): (SectionId, u32)) -> Result<u32, EcsError> {
        self.number_rows()?;
        let section = self
            .sections
            .get(section.index())
            .ok_or(EcsError::NoSuchRow)?;
        Ok(section.base.saturating_add(row))
    }

    /// The handle a field of a value holds to reference the row `row` of `section`: replaced,
    /// at the application, by the handle the row takes. Every handle is then reserved at the
    /// first application.
    pub fn local_reference(
        &mut self,
        section: SectionId,
        row: u32,
    ) -> Result<EntityHandle, EcsError> {
        let rank = self.rank_of((section, row))?;
        self.local_references = true;
        pending_handle(rank)
    }

    /// Gives each section the rank of its first row: the rows of the sections before it.
    fn number_rows(&mut self) -> Result<(), EcsError> {
        let mut base = 0_u32;
        for section in &mut self.sections {
            section.base = base;
            base = base.checked_add(rows_of(section)).ok_or(EcsError::Full)?;
        }
        Ok(())
    }

    /// The count of sections.
    pub fn section_count(&self) -> usize {
        self.sections.len()
    }

    /// The groups left to apply.
    pub fn groups_left(&self) -> u32 {
        u32::try_from(self.groups.len().saturating_sub(self.next_group)).unwrap_or(u32::MAX)
    }

    /// The types a world of arrival did not have, removed from the batch by `World::extract`.
    pub fn types_absent(&self) -> &[&'static str] {
        &self.absent
    }
}

/// The count of rows of `section`: the length of its columns, or of its handles for a
/// section without a column.
fn rows_of(section: &Section) -> u32 {
    section
        .columns
        .first()
        .map_or_else(
            || u32::try_from(section.handles.len()).unwrap_or(u32::MAX),
            |column| column.len(),
        )
        .max(u32::try_from(section.origin.len()).unwrap_or(0))
}

/// The handle a local reference `handle` stands for in `sections`.
fn local_handle(sections: &[Section], handle: EntityHandle) -> EntityHandle {
    let Some(rank) = pending_rank(handle) else {
        return handle;
    };
    sections
        .iter()
        .find(|section| {
            rank >= section.base
                && rank - section.base < u32::try_from(section.handles.len()).unwrap_or(0)
        })
        .and_then(|section| {
            section
                .handles
                .get(usize::try_from(rank - section.base).unwrap_or(usize::MAX))
                .copied()
        })
        .unwrap_or(EntityHandle::DANGLING)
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
    pub fn apply_creation_batch(
        &mut self,
        batch: &mut CreationBatch,
        origin: BatchOrigin,
    ) -> Result<BatchProgress, EcsError> {
        let rules = self.cells.rules;
        let step = rules.facts.step_nanos;
        let budget = step_fraction(step, rules.apply_batch_budget_fraction);
        let mut bound = match origin {
            BatchOrigin::World | BatchOrigin::Cell { .. } => Bound::Counts {
                rows: u64::from(rules.world_batch_rows_per_step),
                bytes: rules.world_batch_bytes_per_step,
            },
            BatchOrigin::Service { .. } => Bound::Clock(budget),
        };
        batch.number_rows()?;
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
            if let Bound::Counts {
                rows: left,
                bytes: room,
            } = &mut bound
            {
                *left = left.saturating_sub(rows);
                *room = room.saturating_sub(bytes);
            }
            batch.next_group += 1;
            progress.groups_applied = progress.groups_applied.saturating_add(1);
            if past {
                progress.oversized_groups = progress.oversized_groups.saturating_add(1);
                break;
            }
        }
        if outcome.is_ok() {
            outcome = self.apply_links(batch, &mut records);
        }
        progress.groups_left = batch.groups_left();
        let elapsed = stopwatch.elapsed().0;
        if !matches!(origin, BatchOrigin::Service { .. }) && elapsed > budget {
            progress.over_budget = true;
            self.batch_counters.over_budget = self.batch_counters.over_budget.saturating_add(1);
            t3dd_journal::journal!(
                warn,
                "ecs",
                "ecs.world_batch_over_budget: a batch of {} rows took {} ns, past the budget of {} ns; bounds {} rows and {} bytes per step",
                progress.rows_applied,
                elapsed,
                budget,
                rules.world_batch_rows_per_step,
                rules.world_batch_bytes_per_step
            );
        }
        self.batch_counters.oversized_groups = self
            .batch_counters
            .oversized_groups
            .saturating_add(u64::from(progress.oversized_groups));
        if !records.is_empty() {
            self.notify(
                &records,
                AppliedFrom::Batch {
                    origin,
                    births: (first_birth, batch.births),
                },
            );
        }
        records.clear();
        self.records = records;
        outcome.map(|()| progress)
    }

    /// Before the first application: the archetype of each section, the order of its rows,
    /// and, for a batch that references its own rows, a handle reserved for each row.
    fn prepare_batch(&mut self, batch: &mut CreationBatch) -> Result<(), EcsError> {
        let reserve_all = batch.local_references;
        for at in 0..batch.sections.len() {
            let Some(section) = batch.sections.get_mut(at) else {
                continue;
            };
            if section.archetype.is_none() {
                let cells: &WorldCells = &self.cells;
                let mut change = cells.stores.begin_change(self.version)?;
                let mut graph = cells.archetypes_mut()?;
                let mut archetype = EMPTY_ARCHETYPE;
                for &key in &section.keys {
                    if cells.types.decl(key)?.in_archetype() {
                        archetype =
                            step_archetype(cells, &mut change, &mut graph, archetype, key, true)?;
                    }
                }
                section.archetype = Some(archetype);
                let rows = rows_of(section);
                if section.origin.is_empty() && rows > 0 {
                    section.at.clear();
                    section.at.extend(0..rows);
                    section.origin.clear();
                    section.origin.extend(0..rows);
                }
            }
            if reserve_all && !section.reserved {
                let rows = usize::try_from(rows_of(section)).map_err(|_| EcsError::Full)?;
                section.handles.clear();
                section.handles.resize(rows, EntityHandle::DANGLING);
                self.reserve_entities(&mut section.handles)?;
                section.reserved = true;
            }
        }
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
            let Some(&(section, first, rows)) = batch.spans.get(at) else {
                continue;
            };
            for row in first..first.saturating_add(rows) {
                self.apply_row(batch, section, row, records, progress)?;
            }
        }
        Ok(())
    }

    /// Applies the row `row` of `section`: its entity created, its values moved out of the
    /// detached columns (the last row of the section taking its place there).
    fn apply_row(
        &mut self,
        batch: &mut CreationBatch,
        section_id: SectionId,
        row: u32,
        records: &mut Vec<StructureRecord>,
        progress: &mut BatchProgress,
    ) -> Result<(), EcsError> {
        let cells: &WorldCells = &self.cells;
        let CreationBatch {
            sections, births, ..
        } = batch;
        let section_index = section_id.index();
        let row_index = usize::try_from(row).map_err(|_| EcsError::Full)?;
        let (position, archetype, reserved) = {
            let section = sections.get(section_index).ok_or(EcsError::NoSuchRow)?;
            let position = *section.at.get(row_index).ok_or(EcsError::NoSuchRow)?;
            if position == u32::MAX {
                return Ok(());
            }
            (
                position,
                section.archetype.ok_or(EcsError::NoSuchRow)?,
                section.reserved,
            )
        };
        *births = births.saturating_add(1);
        progress.rows_applied = progress.rows_applied.saturating_add(1);
        // The identity first: a row whose identity is held already is refused, its values
        // dropped.
        let identity = {
            let section = sections.get(section_index).ok_or(EcsError::NoSuchRow)?;
            match cells
                .stable_key
                .and_then(|key| section.keys.binary_search(&key).ok())
            {
                Some(at) => section
                    .columns
                    .get(at)
                    .and_then(|column| column.row(position))
                    .and_then(value_as::<StableIdentity>)
                    .map(|identity| identity.0),
                None => None,
            }
        };
        let taken =
            identity.is_some_and(|id| cells.index().is_ok_and(|index| index.find(id).is_some()));
        if taken {
            progress.identities_refused = progress.identities_refused.saturating_add(1);
            self.batch_counters.identities_refused =
                self.batch_counters.identities_refused.saturating_add(1);
            t3dd_journal::journal!(
                warn,
                "ecs",
                "world.identity_refused: a row of a batch holds a stable identity already held"
            );
            let section = sections.get_mut(section_index).ok_or(EcsError::NoSuchRow)?;
            for column in &mut section.columns {
                column.swap_remove(position)?;
            }
            if reserved && let Some(&handle) = section.handles.get(row_index) {
                cells.entities_mut()?.release(handle)?;
            }
            if let Some(handle) = section.handles.get_mut(row_index) {
                *handle = EntityHandle::DANGLING;
            }
            return settle(section, row_index, position);
        }
        let mut change = cells.stores.begin_change(self.version)?;
        let graph = cells.archetypes()?;
        let described = graph.get(archetype)?;
        let group = match described.group_key() {
            Some(group_key) => {
                let section = sections.get(section_index).ok_or(EcsError::NoSuchRow)?;
                let group_of = cells
                    .types
                    .decl(group_key)?
                    .ops()
                    .group_of
                    .ok_or(EcsError::WrongType)?;
                let at = section
                    .keys
                    .binary_search(&group_key)
                    .map_err(|_| EcsError::NoComponent)?;
                section
                    .columns
                    .get(at)
                    .and_then(|column| column.row(position))
                    .and_then(|value| group_of(value as &dyn Any))
                    .ok_or(EcsError::WrongType)?
            }
            None => 0,
        };
        let handle = {
            let mut entities = cells.entities_mut()?;
            let section = sections.get_mut(section_index).ok_or(EcsError::NoSuchRow)?;
            if reserved {
                *section.handles.get(row_index).ok_or(EcsError::NoSuchRow)?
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
        let new_row = change.allocate_row(archetype, described.columns(), group, handle)?;
        let references_of = |key: ComponentKey| {
            cells
                .deferred
                .references
                .get(key.index())
                .copied()
                .unwrap_or(false)
        };
        let section_keys_len = sections
            .get(section_index)
            .map_or(0, |section| section.keys.len());
        for at in 0..section_keys_len {
            let key = sections
                .get(section_index)
                .and_then(|section| section.keys.get(at).copied())
                .ok_or(EcsError::NoSuchRow)?;
            let decl = cells.types.decl(key)?;
            let references = references_of(key);
            // The local references of the value replaced by the handles of the batch.
            if references {
                let (before, rest) = sections.split_at_mut(section_index);
                let (section, after) = rest.split_first_mut().ok_or(EcsError::NoSuchRow)?;
                if let Some(value) = section
                    .columns
                    .get_mut(at)
                    .and_then(|column| column.row_mut(position))
                {
                    let view = SectionsView {
                        before,
                        current_base: section.base,
                        current: &section.handles,
                        after,
                    };
                    replace_references(value, &|handle| view.resolve(handle));
                }
            }
            let section = sections.get_mut(section_index).ok_or(EcsError::NoSuchRow)?;
            let column = section.columns.get_mut(at).ok_or(EcsError::NoSuchRow)?;
            match decl.storage {
                Storage::Dense if cells.stores.has_store(key) => {
                    change.push_detached(key, archetype, new_row, &mut **column, position)?;
                }
                Storage::Dense => column.swap_remove(position)?,
                Storage::Keyed => {
                    cells
                        .keyed(key)?
                        .try_borrow_mut()
                        .map_err(|_| EcsError::Busy)?
                        .insert_detached(handle, &mut **column, position)?;
                    change.touch(&[key]);
                }
            }
        }
        change.touch(described.by_name());
        drop(graph);
        drop(change);
        cells.entities_mut()?.place_reserved(
            handle,
            Location {
                archetype,
                row: new_row,
            },
        )?;
        if let Some(id) = identity {
            cells.index_mut()?.insert(id, handle)?;
        }
        records.push(StructureRecord::new(handle, None, StructureKind::Create, 0));
        let section = sections.get_mut(section_index).ok_or(EcsError::NoSuchRow)?;
        settle(section, row_index, position)
    }

    /// Makes the links of `batch` whose two rows are created.
    fn apply_links(
        &mut self,
        batch: &mut CreationBatch,
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        let CreationBatch {
            sections,
            links,
            payloads,
            ..
        } = batch;
        for link in links.iter_mut().filter(|link| !link.done) {
            let source = local_handle(sections, pending_handle(link.source)?);
            let target = local_handle(sections, pending_handle(link.target)?);
            if !self.contains(source) || !self.contains(target) {
                continue;
            }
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
            link.done = true;
        }
        Ok(())
    }
}

/// The handles of the sections of a batch, the current one borrowed apart.
struct SectionsView<'a> {
    before: &'a [Section],
    current_base: u32,
    current: &'a [EntityHandle],
    after: &'a [Section],
}

impl SectionsView<'_> {
    /// The handle a local reference `handle` stands for.
    fn resolve(&self, handle: EntityHandle) -> EntityHandle {
        let Some(rank) = pending_rank(handle) else {
            return handle;
        };
        let in_current = rank
            .checked_sub(self.current_base)
            .and_then(|row| self.current.get(usize::try_from(row).ok()?).copied());
        match in_current {
            Some(found) => found,
            None => {
                let before = local_handle(self.before, handle);
                if before == EntityHandle::DANGLING {
                    local_handle(self.after, handle)
                } else {
                    before
                }
            }
        }
    }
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

/// The rows and the bytes of the group of spans `spans[start..start + count]`.
fn group_size(batch: &CreationBatch, start: u32, count: u32) -> (u64, u64) {
    let start = usize::try_from(start).unwrap_or(usize::MAX);
    let end = start.saturating_add(usize::try_from(count).unwrap_or(0));
    batch.spans.get(start..end).unwrap_or(&[]).iter().fold(
        (0_u64, 0_u64),
        |(rows, bytes), &(section, _, count)| {
            let row_bytes = batch
                .sections
                .get(section.index())
                .map_or(0, |section| section.row_bytes);
            (
                rows.saturating_add(u64::from(count)),
                bytes.saturating_add(u64::from(count).saturating_mul(row_bytes)),
            )
        },
    )
}

/// `fraction` of a step of `step_nanos` nanoseconds; zero for a fraction that is not a
/// number.
fn step_fraction(step_nanos: u64, fraction: f64) -> u64 {
    if fraction.is_nan() {
        return 0;
    }
    // A cast from a float saturates: within `0..=step_nanos` for a fraction within its bounds.
    (step_nanos as f64 * fraction.clamp(0.0, 1.0)) as u64
}
