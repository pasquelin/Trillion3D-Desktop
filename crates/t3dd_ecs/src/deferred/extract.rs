//! Passing entities from one world to another (docs/design/ecs.md §3.19, T-ECS-8): the
//! channels of a server, a paired host, zones. `World::extract`, in an exclusive node, takes
//! rows out under the form a loading takes in: sections by archetype in detached columns,
//! made for the types of the world of arrival, and a group per entity. The selection is a list
//! of entities or a filter, closed by the types of link asked (`follow`: an entity leaves with
//! the sources that link to it, its subtree). A reference to an entity of the selection (a
//! field of the kind `entity_ref`, a link) becomes local to the batch and is replaced at the
//! application by the handle the world of arrival reserves; one to the outside becomes
//! `EntityHandle::DANGLING`, counted. The stable identities leave with their rows: the world of
//! arrival refuses one it holds already, and counts it. A type the world of arrival does not
//! have is removed from the batch and named, never in silence. In `Move`, the entities leave
//! the world (destroyed at the same point, their links cleaned, their generations moved on).

use t3dd_collections::BitSet;

use crate::deferred::batch::{CreationBatch, SectionId};
use crate::deferred::lanes::local_handle;
use crate::deferred::values::replace_references;
use crate::deferred::writer::QueryFilter;
use crate::entity::EntityHandle;
use crate::entity::observer::AppliedFrom;
use crate::entity::table::Location;
use crate::entity::world::{World, WorldCells};
use crate::registry::ComponentKey;
use crate::registry::archetype::Archetype;
use crate::registry::decl::{ComponentDecl, OnTargetDestroyed, Storage};
use crate::registry::detached::DetachedColumn;
use crate::registry::error::EcsError;
use crate::storage::{RowTarget, TakeOutAll};

/// Whether the entities leave the world, or are copied.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExtractMode {
    /// They leave: destroyed at the same point, their links cleaned.
    Move,
    /// They stay.
    Copy,
}

/// What `World::extract` takes: a list of entities or a filter, closed by the types of link
/// `follow` (the sources that link to an entity of the selection leave with it).
#[derive(Clone, Copy, Debug)]
pub struct ExtractSelection<'a> {
    entities: &'a [EntityHandle],
    filter: Option<&'static QueryFilter>,
    follow: &'a [ComponentKey],
}

impl<'a> ExtractSelection<'a> {
    /// The entities of `entities`, closed by `follow`.
    pub fn entities(entities: &'a [EntityHandle], follow: &'a [ComponentKey]) -> Self {
        Self {
            entities,
            filter: None,
            follow,
        }
    }

    /// The entities `filter` matches, closed by `follow`.
    pub fn filter(filter: &'static QueryFilter, follow: &'a [ComponentKey]) -> Self {
        Self {
            entities: &[],
            filter: Some(filter),
            follow,
        }
    }
}

/// What `World::extract` did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ExtractReport {
    /// The entities put in the batch.
    pub entities: u32,
    /// The references to an entity outside the selection, made `EntityHandle::DANGLING`
    /// (fields and links).
    pub dangling_refs: u32,
    /// The types the world of arrival does not have, removed from the batch (named in
    /// `CreationBatch::types_absent`).
    pub types_absent: u32,
    /// The links from an entity left behind to an entity of the selection: not carried (in
    /// `Move`, cleaned with it).
    pub incoming_links_dropped: u32,
    /// The entities added to a `Move` because they link to an entity of the selection by a
    /// link that destroys its source: they would have gone with it.
    pub closed_by_destroy_source: u32,
}

/// Where one entity of the selection goes in the batch.
#[derive(Clone, Copy, Debug)]
struct Placed {
    entity: EntityHandle,
    location: Location,
    section: usize,
    row: u32,
}

impl World {
    /// Takes the entities of `selection` out into `out`, a batch made for the types of the
    /// world of arrival (`CreationBatch::new`), empty: in an exclusive node. In `Move` they
    /// leave this world. `WrongType` for a batch that holds sections already.
    pub fn extract(
        &mut self,
        selection: &ExtractSelection<'_>,
        mode: ExtractMode,
        out: &mut CreationBatch,
    ) -> Result<ExtractReport, EcsError> {
        if out.section_count() != 0 {
            return Err(EcsError::WrongType);
        }
        let mut report = ExtractReport::default();
        let (chosen, closed) = self.selection(selection, mode)?;
        report.closed_by_destroy_source = closed;
        let cells: &WorldCells = &self.cells;
        // The sections: one per archetype and set of keyed types, in the order of the first
        // entity that needs it; each entity's row in its section.
        let mut signatures: Vec<(crate::registry::ArchetypeId, Vec<ComponentKey>)> = Vec::new();
        let mut counts: Vec<u32> = Vec::new();
        let mut placed: Vec<Placed> = Vec::with_capacity(chosen.len());
        let mut keyed_present = Vec::new();
        {
            let entities = cells.entities()?;
            for &entity in &chosen {
                let location = entities.locate(entity)?;
                keyed_present.clear();
                for &key in cells.keyed_keys.iter() {
                    let has = cells
                        .keyed(key)?
                        .try_borrow()
                        .map_err(|_| EcsError::Busy)?
                        .value(entity)
                        .is_some();
                    if has {
                        keyed_present.push(key);
                    }
                }
                let section = match signatures.iter().position(|(archetype, keyed)| {
                    *archetype == location.archetype && *keyed == keyed_present
                }) {
                    Some(at) => at,
                    None => {
                        signatures.push((location.archetype, keyed_present.clone()));
                        counts.push(0);
                        signatures.len() - 1
                    }
                };
                let row = counts.get(section).copied().unwrap_or(0);
                if let Some(count) = counts.get_mut(section) {
                    *count += 1;
                }
                placed.push(Placed {
                    entity,
                    location,
                    section,
                    row,
                });
            }
        }
        // The keys of each section in the world of arrival; the types it lacks, named.
        let arrival = out.types().clone();
        let mut section_ids: Vec<SectionId> = Vec::with_capacity(signatures.len());
        let mut section_keys: Vec<Vec<(ComponentKey, ComponentKey)>> =
            Vec::with_capacity(signatures.len());
        {
            let graph = cells.archetypes()?;
            for ((archetype, keyed), &count) in signatures.iter().zip(&counts) {
                let described: &Archetype = graph.get(*archetype)?;
                let mut pairs = Vec::new();
                for &key in described.by_name().iter().chain(keyed.iter()) {
                    let name = cells.types.name_of(key);
                    match arrival.type_by_name(name) {
                        Ok(there) => pairs.push((key, there)),
                        Err(_) => {
                            if !out.absent.contains(&name) {
                                out.absent.push(name);
                                report.types_absent += 1;
                            }
                        }
                    }
                }
                let there: Vec<ComponentKey> = pairs.iter().map(|(_, there)| *there).collect();
                let section = out.section(&there)?;
                // A section without a column (an entity without a component, or whose types
                // the world of arrival lacks) says its rows.
                out.rows(section, count)?;
                section_ids.push(section);
                section_keys.push(pairs);
            }
        }
        // Where each entity of the selection goes: its section and its row, the one numbering
        // of the batch (amendment 23 point 4).
        let mut by_entity: Vec<(u64, SectionId, u32)> = placed
            .iter()
            .filter_map(|placed| {
                section_ids
                    .get(placed.section)
                    .map(|&section| (handle_key(placed.entity), section, placed.row))
            })
            .collect();
        by_entity.sort_unstable_by_key(|(key, _, _)| *key);
        let local = |handle: EntityHandle| -> Option<(SectionId, u32)> {
            by_entity
                .binary_search_by_key(&handle_key(handle), |(key, _, _)| *key)
                .ok()
                .and_then(|at| by_entity.get(at).map(|&(_, section, row)| (section, row)))
        };
        // The links between two entities of the selection; those to the outside are dropped
        // and counted, those from the outside counted.
        let mut dangling = 0_u32;
        for &relation in cells.relations_by_name.iter() {
            let name = cells.types.name_of(relation);
            let pairs = cells
                .pairs(relation)?
                .try_borrow()
                .map_err(|_| EcsError::Busy)?;
            for placed in &placed {
                pairs.sources_of(placed.entity, &mut |source, _| {
                    if local(source).is_none() {
                        report.incoming_links_dropped =
                            report.incoming_links_dropped.saturating_add(1);
                    }
                });
            }
            let Ok(there) = arrival.type_by_name(name) else {
                // Named only when an entity of the selection holds such a link.
                let held = placed.iter().any(|placed| pairs.has_targets(placed.entity));
                if held && !out.absent.contains(&name) {
                    out.absent.push(name);
                    report.types_absent += 1;
                }
                continue;
            };
            for placed in &placed {
                let Some(source) = local(placed.entity) else {
                    continue;
                };
                let mut failed = Ok(());
                pairs.targets_of(placed.entity, &mut |target, payload| {
                    if failed.is_err() {
                        return;
                    }
                    match local(target) {
                        Some(target) => failed = out.link(there, source, target, payload),
                        None => dangling = dangling.saturating_add(1),
                    }
                });
                failed?;
            }
        }
        // The values: copied through the reflection in `Copy`, moved in `Move`; their
        // references made local or dangling.
        let mut localized = false;
        let mut records = core::mem::take(&mut self.records);
        records.clear();
        let outcome = match mode {
            ExtractMode::Copy => {
                let mut outcome = Ok(());
                for placed in &placed {
                    let (Some(&section), Some(keys)) = (
                        section_ids.get(placed.section),
                        section_keys.get(placed.section),
                    ) else {
                        continue;
                    };
                    let step = copy_values(&self.cells, placed, section, keys, out)
                        .and_then(|()| {
                            localize_row(&self.cells, section, keys, out, &local, &mut dangling)
                        })
                        .map(|made| localized |= made);
                    if let Err(error) = step {
                        outcome = Err(error);
                        break;
                    }
                }
                outcome
            }
            // One change for the whole passage: every entity moved, never copied.
            ExtractMode::Move => {
                // The markers of each section, found once: their rows take their starting value.
                let mut markers: Vec<Vec<(&'static ComponentDecl, ComponentKey)>> =
                    Vec::with_capacity(section_keys.len());
                for keys in &section_keys {
                    let mut found = Vec::new();
                    for &(key, there) in keys {
                        let decl = self.cells.types.decl(key)?;
                        if matches!(decl.storage, Storage::Dense)
                            && !self.cells.stores.has_store(key)
                        {
                            found.push((decl, there));
                        }
                    }
                    markers.push(found);
                }
                let mut all = MoveAll {
                    placed: &placed,
                    section_ids: &section_ids,
                    section_keys: &section_keys,
                    markers: &markers,
                    out,
                    local: &local,
                    dangling: &mut dangling,
                    localized: false,
                    current: None,
                };
                let moved = self.take_out_all(&mut all, &mut records);
                localized = all.localized;
                moved
            }
        };
        // One notice for the whole passage.
        if !records.is_empty() {
            self.notify(&records, AppliedFrom::Immediate);
        }
        records.clear();
        self.records = records;
        outcome?;
        if localized {
            out.local_references = true;
        }
        for placed in &placed {
            let Some(&section) = section_ids.get(placed.section) else {
                continue;
            };
            out.group(&[(section, placed.row, 1)])?;
        }
        report.entities = u32::try_from(placed.len()).map_err(|_| EcsError::Full)?;
        report.dangling_refs = dangling;
        Ok(report)
    }

    /// The entities of `selection`, live, each once, closed by its types of link: the order
    /// of the list (or of a walk of the filter), then the sources found, in order.
    /// In `Move`, the selection is closed by every link that destroys its source as well
    /// (amendment 23 point 5): the second value counts the entities it added.
    fn selection(
        &self,
        selection: &ExtractSelection<'_>,
        mode: ExtractMode,
    ) -> Result<(Vec<EntityHandle>, u32), EcsError> {
        let cells: &WorldCells = &self.cells;
        let mut chosen: Vec<EntityHandle> = Vec::new();
        let end = usize::try_from(cells.entities()?.end()).unwrap_or(0);
        let mut seen = BitSet::with_capacity(end.max(1));
        let mut take = |entity: EntityHandle, chosen: &mut Vec<EntityHandle>| {
            let index = usize::try_from(entity.raw().index()).unwrap_or(usize::MAX);
            let taken = self.contains(entity) && seen.insert(index);
            if taken {
                chosen.push(entity);
            }
            taken
        };
        for &entity in selection.entities {
            take(entity, &mut chosen);
        }
        let mut closing: Vec<ComponentKey> = Vec::new();
        if mode == ExtractMode::Move {
            for &relation in cells.relations_by_name.iter() {
                let destroys = cells.types.decl(relation)?.relation.is_some_and(|rule| {
                    rule.on_target_destroyed == OnTargetDestroyed::DestroySource
                });
                if destroys && !selection.follow.contains(&relation) {
                    closing.push(relation);
                }
            }
        }
        let mut closed = 0_u32;
        if let Some(filter) = selection.filter {
            let graph = cells.archetypes()?;
            let entities = cells.entities()?;
            for index in 0..u32::try_from(end).unwrap_or(u32::MAX) {
                let Some((entity, location)) = entities.live_at(index) else {
                    continue;
                };
                let archetype = graph.get(location.archetype)?;
                if filter_matches(cells, filter, archetype, entity)? {
                    take(entity, &mut chosen);
                }
            }
        }
        let mut next = 0;
        let mut found = Vec::new();
        while let Some(&entity) = chosen.get(next) {
            next += 1;
            for (rank, &relation) in selection.follow.iter().chain(&closing).enumerate() {
                found.clear();
                cells
                    .pairs(relation)?
                    .try_borrow()
                    .map_err(|_| EcsError::Busy)?
                    .sources_of(entity, &mut |source, _| found.push(source));
                for &source in &found {
                    if take(source, &mut chosen) && rank >= selection.follow.len() {
                        closed = closed.saturating_add(1);
                    }
                }
            }
        }
        Ok((chosen, closed))
    }
}

/// A key that orders handles: the index, then the generation.
fn handle_key(handle: EntityHandle) -> u64 {
    let raw = handle.raw();
    (u64::from(raw.index()) << 32) | u64::from(raw.generation().get())
}

/// Copies the values of `placed` into its row of `section` of `out`, through the reflection.
fn copy_values(
    cells: &WorldCells,
    placed: &Placed,
    section: SectionId,
    keys: &[(ComponentKey, ComponentKey)],
    out: &mut CreationBatch,
) -> Result<(), EcsError> {
    let location = placed.location;
    for &(key, there) in keys {
        let decl = cells.types.decl(key)?;
        let column = out.column(section, there)?;
        match decl.storage {
            Storage::Dense if cells.stores.has_store(key) => {
                let mut pushed = Ok(0);
                cells
                    .stores
                    .read(key, location.archetype, location.row, &mut |value| {
                        pushed = column.push_reflected(value);
                    })?;
                pushed?;
            }
            Storage::Dense => push_default(decl, column)?,
            Storage::Keyed => {
                let store = cells.keyed(key)?.try_borrow().map_err(|_| EcsError::Busy)?;
                let value = store.value(placed.entity).ok_or(EcsError::NoComponent)?;
                column.push_reflected(value)?;
            }
        }
    }
    Ok(())
}

/// The entities of a passage in `Move`, each moved into its row of its section of `out`:
/// never a copy (ecs.md amendment 22 point 3), their references made local or dangling.
struct MoveAll<'a> {
    placed: &'a [Placed],
    section_ids: &'a [SectionId],
    section_keys: &'a [Vec<(ComponentKey, ComponentKey)>],
    /// The markers of each section, with their key in the world of arrival.
    markers: &'a [Vec<(&'static ComponentDecl, ComponentKey)>],
    out: &'a mut CreationBatch,
    local: &'a dyn Fn(EntityHandle) -> Option<(SectionId, u32)>,
    dangling: &'a mut u32,
    /// Whether a reference was made local.
    localized: bool,
    /// The section of the entity leaving, and the rank of its keys.
    current: Option<(SectionId, usize)>,
}

impl MoveAll<'_> {
    /// The section of the entity of rank `at`, and the rank of its keys.
    fn section_of(&self, at: usize) -> Result<(SectionId, usize), EcsError> {
        let placed = self.placed.get(at).ok_or(EcsError::NoSuchRow)?;
        let section = self
            .section_ids
            .get(placed.section)
            .ok_or(EcsError::NoSuchRow)?;
        Ok((*section, placed.section))
    }
}

impl TakeOutAll for MoveAll<'_> {
    fn count(&self) -> usize {
        self.placed.len()
    }

    fn entity(&self, at: usize) -> Option<EntityHandle> {
        self.placed.get(at).map(|placed| placed.entity)
    }

    fn target(&mut self, at: usize) -> Result<&mut dyn RowTarget, EcsError> {
        let (section, rank) = self.section_of(at)?;
        // A marker has no value in the world: its row takes its starting value.
        for &(decl, there) in self.markers.get(rank).ok_or(EcsError::NoSuchRow)? {
            push_default(decl, self.out.column(section, there)?)?;
        }
        self.current = Some((section, rank));
        Ok(self)
    }

    fn left(&mut self, cells: &WorldCells) -> Result<(), EcsError> {
        let (section, rank) = self.current.ok_or(EcsError::NoSuchRow)?;
        let keys = self.section_keys.get(rank).ok_or(EcsError::NoSuchRow)?;
        let made = localize_row(cells, section, keys, self.out, self.local, self.dangling)?;
        self.localized |= made;
        Ok(())
    }
}

impl RowTarget for MoveAll<'_> {
    fn column(&mut self, key: ComponentKey) -> Option<&mut dyn DetachedColumn> {
        let (section, rank) = self.current?;
        let keys = self.section_keys.get(rank)?;
        let &(_, there) = keys.iter().find(|(here, _)| *here == key)?;
        self.out.column(section, there).ok()
    }
}

/// The starting value of the type of `decl`, pushed in `column`.
fn push_default(decl: &ComponentDecl, column: &mut dyn DetachedColumn) -> Result<(), EcsError> {
    let made = decl.desc.default_value.ok_or(EcsError::NoComponent)?;
    column.push_reflected(&*made()).map(drop)
}

/// Replaces the references of the last row of `section` of `out`: to an entity of the
/// selection, by the local reference of its row in the batch; to another entity, by
/// `EntityHandle::DANGLING`, counted. Whether one was made local.
fn localize_row(
    cells: &WorldCells,
    section: SectionId,
    keys: &[(ComponentKey, ComponentKey)],
    out: &mut CreationBatch,
    local: &dyn Fn(EntityHandle) -> Option<(SectionId, u32)>,
    dangling: &mut u32,
) -> Result<bool, EcsError> {
    let mut localized = false;
    for &(key, there) in keys {
        if !cells.deferred.may_hold_references(key) {
            continue;
        }
        let column = out.column(section, there)?;
        let row = column.len().saturating_sub(1);
        let Some(value) = column.row_mut(row) else {
            continue;
        };
        let outside = core::cell::Cell::new(0_u32);
        let made = core::cell::Cell::new(false);
        replace_references(value, &|handle| {
            if handle == EntityHandle::DANGLING {
                return handle;
            }
            let local =
                local(handle).and_then(|(section, row)| local_handle(section.raw(), row).ok());
            match local {
                Some(local) => {
                    made.set(true);
                    local
                }
                None => {
                    outside.set(outside.get().saturating_add(1));
                    EntityHandle::DANGLING
                }
            }
        });
        *dangling = dangling.saturating_add(outside.get());
        localized |= made.get();
    }
    Ok(localized)
}

/// Whether `entity`, of `archetype`, matches `filter`.
fn filter_matches(
    cells: &WorldCells,
    filter: &QueryFilter,
    archetype: &Archetype,
    entity: EntityHandle,
) -> Result<bool, EcsError> {
    for decl in filter.with {
        let Some(key) = cells.types.key_of_decl(decl) else {
            return Ok(false);
        };
        if !crate::entity::world::has_type(cells, entity, archetype, key)? {
            return Ok(false);
        }
    }
    for decl in filter.without {
        if let Some(key) = cells.types.key_of_decl(decl)
            && crate::entity::world::has_type(cells, entity, archetype, key)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}
