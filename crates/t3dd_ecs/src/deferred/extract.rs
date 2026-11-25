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
use t3dd_reflect::Reflect;

use crate::deferred::batch::{CreationBatch, SectionId};
use crate::deferred::lanes::pending_handle;
use crate::deferred::values::replace_references;
use crate::deferred::writer::QueryFilter;
use crate::entity::EntityHandle;
use crate::entity::table::Location;
use crate::entity::world::{World, WorldCells};
use crate::registry::ComponentKey;
use crate::registry::archetype::Archetype;
use crate::registry::decl::Storage;
use crate::registry::error::EcsError;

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
        let chosen = self.selection(selection)?;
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
        // The rank in the batch of each entity, from the sizes of the sections.
        let mut bases = Vec::with_capacity(counts.len());
        let mut base = 0_u32;
        for &count in &counts {
            bases.push(base);
            base = base.checked_add(count).ok_or(EcsError::Full)?;
        }
        let mut by_entity: Vec<(u64, u32)> = placed
            .iter()
            .map(|placed| {
                let rank = bases
                    .get(placed.section)
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(placed.row);
                (handle_key(placed.entity), rank)
            })
            .collect();
        by_entity.sort_unstable();
        let local = |handle: EntityHandle| -> Option<u32> {
            by_entity
                .binary_search_by_key(&handle_key(handle), |(key, _)| *key)
                .ok()
                .and_then(|at| by_entity.get(at).map(|(_, rank)| *rank))
        };
        // The keys of each section in the world of arrival; the types it lacks, named.
        let arrival = out.types().clone();
        let mut section_ids: Vec<SectionId> = Vec::with_capacity(signatures.len());
        let mut section_keys: Vec<Vec<(ComponentKey, ComponentKey)>> =
            Vec::with_capacity(signatures.len());
        {
            let graph = cells.archetypes()?;
            for (archetype, keyed) in &signatures {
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
                section_ids.push(out.section(&there)?);
                section_keys.push(pairs);
            }
        }
        // The values, copied through the reflection, their references made local or dangling.
        let mut dangling = 0_u32;
        for placed in &placed {
            let (Some(&section), Some(keys)) = (
                section_ids.get(placed.section),
                section_keys.get(placed.section),
            ) else {
                continue;
            };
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
                    Storage::Dense => {
                        let made = decl.desc.default_value.ok_or(EcsError::NoComponent)?;
                        column.push_reflected(&*made())?;
                    }
                    Storage::Keyed => {
                        let store = cells.keyed(key)?.try_borrow().map_err(|_| EcsError::Busy)?;
                        let value = store.value(placed.entity).ok_or(EcsError::NoComponent)?;
                        column.push_reflected(value)?;
                    }
                }
                if cells
                    .deferred
                    .references
                    .get(key.index())
                    .copied()
                    .unwrap_or(false)
                {
                    let row = column.len().saturating_sub(1);
                    if let Some(value) = column.row_mut(row) {
                        localize(value, &local, &mut dangling);
                    }
                }
            }
        }
        // The links between two entities of the selection; those to the outside are dropped
        // and counted.
        for &relation in cells.relations_by_name.iter() {
            let name = cells.types.name_of(relation);
            let pairs = cells
                .pairs(relation)?
                .try_borrow()
                .map_err(|_| EcsError::Busy)?;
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
                let mut failed = Ok(());
                pairs.targets_of(placed.entity, &mut |target, payload| {
                    if failed.is_err() {
                        return;
                    }
                    let Some(target_rank) = local(target) else {
                        dangling = dangling.saturating_add(1);
                        return;
                    };
                    let Some(source_rank) = local(placed.entity) else {
                        return;
                    };
                    failed = link_by_ranks(
                        out,
                        there,
                        &bases,
                        &section_ids,
                        source_rank,
                        target_rank,
                        payload,
                    );
                });
                failed?;
            }
        }
        for placed in &placed {
            let Some(&section) = section_ids.get(placed.section) else {
                continue;
            };
            out.group(&[(section, placed.row, 1)])?;
        }
        report.entities = u32::try_from(placed.len()).map_err(|_| EcsError::Full)?;
        report.dangling_refs = dangling;
        if mode == ExtractMode::Move {
            for placed in &placed {
                if self.contains(placed.entity) {
                    self.destroy_now(placed.entity)?;
                }
            }
        }
        Ok(report)
    }

    /// The entities of `selection`, live, each once, closed by its types of link: the order
    /// of the list (or of a walk of the filter), then the sources found, in order.
    fn selection(&self, selection: &ExtractSelection<'_>) -> Result<Vec<EntityHandle>, EcsError> {
        let cells: &WorldCells = &self.cells;
        let mut chosen: Vec<EntityHandle> = Vec::new();
        let end = usize::try_from(cells.entities()?.end()).unwrap_or(0);
        let mut seen = BitSet::with_capacity(end.max(1));
        let mut take = |entity: EntityHandle, chosen: &mut Vec<EntityHandle>| {
            let index = usize::try_from(entity.raw().index()).unwrap_or(usize::MAX);
            if self.contains(entity) && seen.insert(index) {
                chosen.push(entity);
            }
        };
        for &entity in selection.entities {
            take(entity, &mut chosen);
        }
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
            for &relation in selection.follow {
                found.clear();
                cells
                    .pairs(relation)?
                    .try_borrow()
                    .map_err(|_| EcsError::Busy)?
                    .sources_of(entity, &mut |source, _| found.push(source));
                for &source in &found {
                    take(source, &mut chosen);
                }
            }
        }
        Ok(chosen)
    }
}

/// A key that orders handles: the index, then the generation.
fn handle_key(handle: EntityHandle) -> u64 {
    let raw = handle.raw();
    (u64::from(raw.index()) << 32) | u64::from(raw.generation().get())
}

/// Replaces each reference of `value`: to an entity of the selection, by the local reference
/// of its rank in the batch; to another entity, by `EntityHandle::DANGLING`, counted.
fn localize(
    value: &mut dyn Reflect,
    local: &dyn Fn(EntityHandle) -> Option<u32>,
    dangling: &mut u32,
) {
    let outside = core::cell::Cell::new(0_u32);
    replace_references(value, &|handle| {
        if handle == EntityHandle::DANGLING {
            return handle;
        }
        match local(handle).and_then(|rank| pending_handle(rank).ok()) {
            Some(local) => local,
            None => {
                outside.set(outside.get().saturating_add(1));
                EntityHandle::DANGLING
            }
        }
    });
    *dangling = dangling.saturating_add(outside.get());
}

/// Adds to `out` the link of type `relation` from the entity of rank `source` to that of rank
/// `target`.
fn link_by_ranks(
    out: &mut CreationBatch,
    relation: ComponentKey,
    bases: &[u32],
    sections: &[SectionId],
    source: u32,
    target: u32,
    payload: &dyn Reflect,
) -> Result<(), EcsError> {
    let at = |rank: u32| -> Result<(SectionId, u32), EcsError> {
        let section = bases
            .partition_point(|&base| base <= rank)
            .saturating_sub(1);
        let base = bases.get(section).copied().ok_or(EcsError::NoSuchRow)?;
        let id = sections.get(section).copied().ok_or(EcsError::NoSuchRow)?;
        Ok((id, rank - base))
    };
    out.link(relation, at(source)?, at(target)?, payload)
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
