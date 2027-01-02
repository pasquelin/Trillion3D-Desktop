//! The plan of an initial projection (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.11, steps 1, 4 and 5): what a
//! resolved document gives a world, prepared off the frame. Each object of the resolution
//! that is projected becomes one row of a creation batch: its components of role `authored`,
//! its identity (`StableIdentity`), its name (`Name`) when it has one, its link to its parent
//! (`ParentLink`) when it has one. Nothing the world derives is written.
//!
//! The rows are ranged by archetype, in **groups**: an object at the top of the projection and
//! everything under it, never cut, parents before their children. The plan is made once,
//! without a handle; the handles are reserved by the scene node of the track
//! (`HandleReservation`), then the batch is filled off the frame with them (`BatchFill`), so
//! that every reference to an object, and every link to a parent, holds the real handle of its
//! target before the batch reaches the world: no reflected write at the application.
//!
//! A deferred object (`load = "deferred"`) and everything under it are left out by the
//! resolution, unless asked (`ResolveContext::expanded`); the metadata of an object
//! (`[object.meta]`) is not a component and is never projected.

use std::sync::Arc;

use t3dd_base::StableId;
use t3dd_collections::{FastMap, NameId};
use t3dd_ecs::deferred::SectionId;
use t3dd_ecs::spatial::ParentLink;
use t3dd_ecs::{
    ComponentDecl, ComponentKey, CreationBatch, EntityHandle, FrozenTypes, Name, Role,
    StableIdentity,
};
use t3dd_reflect::Reflect;

use crate::compose::{CompositionSources, Resolution, ValueScratch};
use crate::format::EntityIds;
use crate::project::error::{ProjectionError, codes};
use crate::project::feed::HandleFeed;
use crate::project::map::ProjectionMap;
use crate::settings::StableIds;

/// What a plan leaves out or keeps.
#[derive(Clone, Copy)]
pub struct PlanOptions<'a> {
    /// Whether the entities carry their identity (`scene.play.stable_ids`; always kept for a
    /// document edited).
    pub identities: StableIds,
    /// The objects at the top of a partial projection (`scene.projection.add`): only they and
    /// what lies under them are planned. `None`: every object of the resolution.
    pub roots: Option<&'a [StableId]>,
    /// The objects already projected into the world: left out, and the target of a reference
    /// or of a link to a parent among them.
    pub projected: Option<&'a ProjectionMap>,
}

/// An object of a plan.
#[derive(Clone, Copy, Debug)]
struct PlannedObject {
    /// Its rank in the resolution.
    index: u32,
    /// Its final identity.
    id: StableId,
    /// The rank of its parent in the plan, `NONE` when its parent is not planned.
    parent: u32,
    /// Its parent's final identity, planned or not.
    parent_id: Option<StableId>,
    /// Its name, interned.
    name: Option<NameId>,
    /// Its section in the batch and its row there.
    section: u32,
    row: u32,
    /// Its components of role `authored`: a range of `ProjectionPlan::keys`.
    keys: (u32, u32),
}

/// The marker of no rank.
const NONE: u32 = u32::MAX;

/// The keys of the types the projection derives from the keys of an object.
#[derive(Clone, Copy, Debug)]
struct DerivedKeys {
    identity: Option<ComponentKey>,
    name: Option<ComponentKey>,
    parent: Option<ComponentKey>,
}

impl DerivedKeys {
    fn of(types: &FrozenTypes) -> Self {
        Self {
            identity: types.key_of::<StableIdentity>(),
            name: types.key_of::<Name>(),
            parent: types.key_of::<ParentLink>(),
        }
    }

    /// Whether `key` is one of them: a value of the document under that type is not
    /// projected, the keys of the object give it.
    fn holds(&self, key: ComponentKey) -> bool {
        [self.identity, self.name, self.parent].contains(&Some(key))
    }
}

/// The plan of a projection: its objects in groups, their sections and rows. Owned and
/// `'static`, made off the frame, kept from one projection to the next (capacity kept).
#[derive(Default)]
pub struct ProjectionPlan {
    objects: Vec<PlannedObject>,
    /// The handles of the objects, written by the node: one per object, made with the plan.
    feed: Arc<HandleFeed>,
    /// Each group, a range of `objects`.
    groups: Vec<(u32, u32)>,
    /// The types of each section, sorted.
    sections: Vec<Box<[ComponentKey]>>,
    /// The rows of each section.
    rows: Vec<u32>,
    by_keys: FastMap<Box<[ComponentKey]>, u32>,
    /// The components of role `authored` of the objects, end to end.
    keys: Vec<ComponentKey>,
    /// The stamp of the freeze of the types the plan was made under.
    stamp: u64,
    /// Whether every row carries its identity (`StableIdentity`).
    identities: bool,
    /// The components left out: of a type without a starting value, or of a type of link.
    excluded: u32,
    /// The objects of the resolution, by final identity, whose reference is planned: their
    /// rank in the plan.
    by_id: FastMap<StableId, u32>,
    /// Work buffers.
    scratch: ValueScratch,
    section_keys: Vec<ComponentKey>,
    /// The rank of the top of each object of the resolution, `NONE` when it is not planned.
    tops: Vec<u32>,
    /// By rank of a top: the size of its group, then the next place of the group.
    next_place: Vec<u32>,
    /// The rank in the resolution of each object planned, in the order of the plan.
    places: Vec<u32>,
    /// The objects at the top of a partial projection, sorted: found without a walk.
    roots: Vec<StableId>,
}

impl ProjectionPlan {
    /// An empty plan.
    pub fn new() -> Self {
        Self::default()
    }

    /// The count of objects planned: the handles to reserve.
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Whether nothing is planned.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// The components the plan left out (`scene.component_not_projected`): of a type without a
    /// starting value, or of a type of link, which a batch does not carry as a column.
    pub fn excluded(&self) -> u32 {
        self.excluded
    }

    /// The final identities planned, in the order of their rows: the order of the handles a
    /// reservation gives.
    pub fn ids(&self) -> impl ExactSizeIterator<Item = StableId> + '_ {
        self.objects.iter().map(|object| object.id)
    }

    /// The map of the objects planned, each with its handle (`handles`, one per object, in its
    /// order): made off the frame, the handles being reserved in advance.
    pub fn map_of(&self, handles: &[EntityHandle]) -> ProjectionMap {
        let mut map = ProjectionMap::new();
        for (object, &entity) in self.objects.iter().zip(handles) {
            map.insert(object.id, entity, object.parent_id);
        }
        map
    }

    /// Plans the projection of `resolution` (its documents in `sources`) for a world of
    /// `types`, after emptying the plan: each object projected (all, or those under
    /// `options.roots`, less those already projected), in groups, parents first.
    ///
    /// # Errors
    ///
    /// The resolution refused to list the components of an object.
    pub fn prepare(
        &mut self,
        resolution: &Resolution,
        sources: &dyn CompositionSources,
        types: &FrozenTypes,
        options: PlanOptions<'_>,
    ) -> Result<(), ProjectionError> {
        self.clear();
        self.stamp = types.stamp();
        let derived = DerivedKeys::of(types);
        self.identities =
            matches!(options.identities, StableIds::Keep) && derived.identity.is_some();
        self.roots.clear();
        if let Some(roots) = options.roots {
            self.roots.extend_from_slice(roots);
            self.roots.sort_unstable();
        }
        let partial = options.roots.is_some();
        let count = resolution.len();
        // The group of each object of the resolution: the rank of its top, NONE when it is
        // not planned. Parents come before their children, so a parent is known first.
        self.tops.clear();
        self.tops.resize(count, NONE);
        let mut groups = 0_u32;
        for (index, object) in (0_u32..).zip(resolution.objects()) {
            let id = object.id();
            let parent_top = object
                .parent_index()
                .and_then(|parent| self.tops.get(parent as usize).copied())
                .unwrap_or(NONE);
            let skipped = options
                .projected
                .is_some_and(|projected| projected.contains(id));
            let top = if skipped {
                NONE
            } else if parent_top != NONE {
                parent_top
            } else if !partial || self.roots.binary_search(&id).is_ok() {
                groups += 1;
                index
            } else {
                NONE
            };
            if let Some(slot) = self.tops.get_mut(index as usize) {
                *slot = top;
            }
        }
        // The objects of each group, in the order of the resolution: a count per top, the
        // groups in the order of their tops, then each object at the next place of its group.
        self.next_place.clear();
        self.next_place.resize(count, 0);
        for &top in &self.tops {
            if let Some(size) = self.next_place.get_mut(top as usize) {
                *size += 1;
            }
        }
        let mut offset = 0_u32;
        for size in &mut self.next_place {
            if *size > 0 {
                self.groups.push((offset, offset + *size));
                let start = offset;
                offset += *size;
                *size = start;
            }
        }
        debug_assert_eq!(groups as usize, self.groups.len());
        self.places.clear();
        self.places.resize(offset as usize, NONE);
        for (index, &top) in (0_u32..).zip(&self.tops) {
            let Some(place) = self.next_place.get_mut(top as usize) else {
                continue;
            };
            if let Some(slot) = self.places.get_mut(*place as usize) {
                *slot = index;
            }
            *place += 1;
        }
        // Each object planned, in the order of its group.
        let places = core::mem::take(&mut self.places);
        self.objects.reserve(places.len());
        let planned = places
            .iter()
            .try_for_each(|&index| self.plan_object(index, resolution, sources, types, &derived));
        self.places = places;
        self.feed = Arc::new(HandleFeed::new(self.objects.len()));
        if self.excluded > 0 {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                code = codes::COMPONENT_NOT_PROJECTED,
                "{} components left out of the projection: of a type without a starting value, or of a type of link",
                self.excluded
            );
        }
        planned
    }

    /// Plans the object of rank `index` of the resolution: its parent, name, components,
    /// section and row.
    fn plan_object(
        &mut self,
        index: u32,
        resolution: &Resolution,
        sources: &dyn CompositionSources,
        types: &FrozenTypes,
        derived: &DerivedKeys,
    ) -> Result<(), ProjectionError> {
        let object = resolution
            .object(index)
            .ok_or(crate::compose::ComposeError::NoSuchObject(index))?;
        let id = object.id();
        let parent_id = object.parent();
        let parent = parent_id
            .and_then(|parent| self.by_id.get(&parent).copied())
            .unwrap_or(NONE);
        let name = resolution
            .name(index, sources)
            // A name the table of names refuses (too long) leaves the entity without one;
            // the document keeps it.
            .and_then(|name| t3dd_collections::intern(name).ok());
        let start = t3dd_base::saturated_u32(self.keys.len());
        let keys = &mut self.keys;
        let excluded = &mut self.excluded;
        resolution.each_component(index, sources, &mut self.scratch, &mut |key| {
            let Ok(decl) = types.decl(key) else {
                return;
            };
            if !matches!(decl.role, Role::Authored) || derived.holds(key) {
                return;
            }
            // A type without a starting value cannot be written from the document, and a type
            // of link is no column of a batch: left out of the plan, counted and said, never a
            // fault of the whole projection.
            if !written_by_projection(decl) {
                *excluded = excluded.saturating_add(1);
                return;
            }
            keys.push(key);
        })?;
        let end = t3dd_base::saturated_u32(self.keys.len());
        self.section_keys.clear();
        self.section_keys.extend_from_slice(
            self.keys
                .get(start as usize..end as usize)
                .unwrap_or_default(),
        );
        for (wanted, key) in [
            (self.identities, derived.identity),
            (name.is_some(), derived.name),
            (parent_id.is_some(), derived.parent),
        ] {
            if let (true, Some(key)) = (wanted, key) {
                self.section_keys.push(key);
            }
        }
        self.section_keys.sort_unstable();
        self.section_keys.dedup();
        let section = match self.by_keys.get(self.section_keys.as_slice()) {
            Some(&section) => section,
            None => {
                let section = t3dd_base::saturated_u32(self.sections.len());
                let keys: Box<[ComponentKey]> = self.section_keys.as_slice().into();
                self.by_keys.insert(keys.clone(), section);
                self.sections.push(keys);
                self.rows.push(0);
                section
            }
        };
        let row = self.rows.get(section as usize).copied().unwrap_or(0);
        if let Some(rows) = self.rows.get_mut(section as usize) {
            *rows += 1;
        }
        let rank = t3dd_base::saturated_u32(self.objects.len());
        self.by_id.insert(id, rank);
        self.objects.push(PlannedObject {
            index,
            id,
            parent,
            parent_id,
            name,
            section,
            row,
            keys: (start, end),
        });
        Ok(())
    }

    /// The handles of its objects, which the node writes as it reserves them.
    pub(crate) fn feed(&self) -> &Arc<HandleFeed> {
        &self.feed
    }

    /// Empties the plan, keeping its room.
    fn clear(&mut self) {
        self.objects.clear();
        self.groups.clear();
        self.sections.clear();
        self.rows.clear();
        self.by_keys.clear();
        self.keys.clear();
        self.by_id.clear();
        self.excluded = 0;
    }
}

/// The filling of a batch from a plan, off the frame, with the handles a reservation gave: a
/// cursor in the plan, so that it is done in steps, one object at a time. Its buffers are kept
/// from one filling to the next.
#[derive(Default)]
pub struct BatchFill {
    /// The section of the batch of each section of the plan.
    sections: Vec<SectionId>,
    /// The next object to fill.
    next: usize,
    /// One value per type, written from the document: made once, kept while the types of
    /// the build are the same (`stamp`).
    values: FastMap<ComponentKey, Box<dyn Reflect>>,
    stamp: Option<u64>,
    scratch: ValueScratch,
    /// The handles of the sections, end to end, and where each section starts there.
    section_handles: Vec<EntityHandle>,
    starts: Vec<usize>,
    /// The spans of one group.
    spans: Vec<(SectionId, u32, u32)>,
    /// The references to an object the world does not hold, written dangling.
    dangling: u64,
}

/// How far a call of `BatchFill::fill` went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FillReach {
    /// Every object is filled, and the batch has its handles.
    Done,
    /// It gave way between two objects.
    Yielded,
    /// The next object needs the handle of this object of the plan, not reserved yet.
    Waits(usize),
}

/// What a filling reads: the plan, the handles reserved for it so far (one per object, in its order),
/// the resolution and its documents, and the entities of the objects already projected.
#[derive(Clone, Copy)]
pub struct FillInputs<'a> {
    /// The plan.
    pub plan: &'a ProjectionPlan,
    /// The handle of each object of the plan, those reserved so far.
    pub handles: &'a [EntityHandle],
    /// The resolution the plan was made from.
    pub resolution: &'a Resolution,
    /// Its documents.
    pub sources: &'a dyn CompositionSources,
    /// The objects already projected into the world, for a partial projection.
    pub projected: Option<&'a ProjectionMap>,
}

/// What the references of a value of a projection name: the handle reserved for an object of
/// the plan, or the entity of an object already projected; any other object (deferred,
/// missing) is named by the dangling handle, as the world reads a reference to nothing.
struct PlannedIds<'a> {
    plan: &'a ProjectionPlan,
    handles: &'a [EntityHandle],
    projected: Option<&'a ProjectionMap>,
    dangling: &'a mut u64,
    /// The furthest object of the plan named whose handle is not reserved yet.
    waits_for: &'a mut Option<usize>,
}

impl EntityIds for PlannedIds<'_> {
    fn handle_of(&mut self, id: StableId) -> Option<t3dd_base::RawHandle> {
        let found = match self.plan.by_id.get(&id).map(|&rank| rank as usize) {
            Some(rank) => {
                let planned = self.handles.get(rank).copied();
                if planned.is_none() {
                    // Written again once it is reserved: nothing of the object is kept.
                    *self.waits_for = (*self.waits_for).max(Some(rank));
                    return Some(EntityHandle::DANGLING.raw());
                }
                planned
            }
            None => self.projected.and_then(|map| map.entity(id)),
        };
        let handle = found.unwrap_or_else(|| {
            *self.dangling += 1;
            EntityHandle::DANGLING
        });
        Some(handle.raw())
    }

    fn id_of(&self, _handle: t3dd_base::RawHandle) -> Option<StableId> {
        None
    }
}

impl BatchFill {
    /// A filling with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// The references written dangling by the last filling: objects the world does not hold.
    pub fn dangling(&self) -> u64 {
        self.dangling
    }

    /// Begins the filling of a new batch of `types` for `plan`: its sections and its groups. Their
    /// handles come as they are reserved (`FillInputs::handles`).
    ///
    /// # Errors
    ///
    /// `TypesChanged` for a plan made under another freeze; a section the batch refuses.
    pub fn begin(
        &mut self,
        plan: &ProjectionPlan,
        types: &FrozenTypes,
    ) -> Result<CreationBatch, ProjectionError> {
        if plan.stamp != types.stamp() {
            return Err(ProjectionError::TypesChanged);
        }
        if self.stamp != Some(types.stamp()) {
            self.values.clear();
            self.stamp = Some(types.stamp());
        }
        self.next = 0;
        self.dangling = 0;
        let mut batch = CreationBatch::new(types);
        self.sections.clear();
        for (keys, &rows) in plan.sections.iter().zip(&plan.rows) {
            let section = batch.section(keys)?;
            batch.rows(section, rows)?;
            self.sections.push(section);
        }
        // Each group: the runs of its objects in one section, rows following.
        for &(start, end) in &plan.groups {
            self.spans.clear();
            let members = plan
                .objects
                .get(start as usize..end as usize)
                .unwrap_or_default();
            for object in members {
                let Some(&section) = self.sections.get(object.section as usize) else {
                    continue;
                };
                match self.spans.last_mut() {
                    Some((last, first, count))
                        if *last == section && *first + *count == object.row =>
                    {
                        *count += 1;
                    }
                    _ => self.spans.push((section, object.row, 1)),
                }
            }
            batch.group(&self.spans)?;
        }
        Ok(batch)
    }

    /// The handle of each object of `plan` as a row of `batch`, begun for it: no handle of a
    /// world. The application gives each its entity.
    pub(crate) fn rows_as_handles(
        &self,
        plan: &ProjectionPlan,
        batch: &mut CreationBatch,
    ) -> Result<Vec<EntityHandle>, ProjectionError> {
        let of_object = |object: &PlannedObject| -> Result<EntityHandle, ProjectionError> {
            let section = self
                .sections
                .get(object.section as usize)
                .ok_or(ProjectionError::TypesChanged)?;
            Ok(batch.local_reference(*section, object.row)?)
        };
        plan.objects.iter().map(of_object).collect()
    }

    /// Gives each section of `batch` the handles of its rows, in their order, once all are
    /// reserved: one walk of the objects places each handle at the start of its section plus its
    /// row.
    fn give_handles(
        &mut self,
        plan: &ProjectionPlan,
        handles: &[EntityHandle],
        batch: &mut CreationBatch,
    ) -> Result<(), ProjectionError> {
        if handles.len() != plan.objects.len() {
            return Err(ProjectionError::HandlesMismatch {
                expected: plan.objects.len(),
                given: handles.len(),
            });
        }
        self.starts.clear();
        let mut start = 0_usize;
        for &rows in &plan.rows {
            self.starts.push(start);
            start += rows as usize;
        }
        self.section_handles.clear();
        self.section_handles
            .resize(plan.objects.len(), EntityHandle::DANGLING);
        for (object, &handle) in plan.objects.iter().zip(handles) {
            let at = self
                .starts
                .get(object.section as usize)
                .copied()
                .unwrap_or(0)
                + object.row as usize;
            if let Some(slot) = self.section_handles.get_mut(at) {
                *slot = handle;
            }
        }
        for ((&section, &rows), &first) in self.sections.iter().zip(&plan.rows).zip(&self.starts) {
            let handles = self
                .section_handles
                .get(first..first + rows as usize)
                .unwrap_or_default();
            batch.use_reserved(section, handles)?;
        }
        Ok(())
    }

    /// Fills the values of the next objects of `plan` into `batch` (`fill_rows`), then gives it
    /// the handles of its rows, once every object is filled.
    ///
    /// # Errors
    ///
    /// Those of `fill_rows`.
    pub fn fill(
        &mut self,
        inputs: &FillInputs<'_>,
        batch: &mut CreationBatch,
        yield_now: &mut dyn FnMut() -> bool,
    ) -> Result<FillReach, ProjectionError> {
        let reach = self.fill_rows(inputs, batch, yield_now)?;
        if reach == FillReach::Done {
            self.give_handles(inputs.plan, inputs.handles, batch)?;
        }
        Ok(reach)
    }

    /// Fills the values of the next objects of `plan` into `batch`, one object at a time,
    /// until every object is filled, `yield_now` says to stop, or the next one needs a handle —
    /// its own, its parent's or one its values name — that is not reserved yet.
    ///
    /// # Errors
    ///
    /// The resolution refused to write a value; the batch refused a value.
    pub(crate) fn fill_rows(
        &mut self,
        inputs: &FillInputs<'_>,
        batch: &mut CreationBatch,
        yield_now: &mut dyn FnMut() -> bool,
    ) -> Result<FillReach, ProjectionError> {
        let derived = DerivedKeys::of(batch.types());
        let plan = inputs.plan;
        while let Some(object) = plan.objects.get(self.next) {
            // Parents first: its parent's handle is reserved before its own.
            if self.next >= inputs.handles.len() {
                return Ok(FillReach::Waits(self.next));
            }
            if let Some(named) = self.fill_object(inputs, object, batch, &derived)? {
                return Ok(FillReach::Waits(named));
            }
            self.next += 1;
            if self.next < plan.objects.len() && yield_now() {
                return Ok(FillReach::Yielded);
            }
        }
        Ok(FillReach::Done)
    }

    /// Writes the values of `object` into its section of `batch`; nothing of it, and the object
    /// of the plan it waits for, when one of them names an object whose handle is not reserved
    /// yet.
    fn fill_object(
        &mut self,
        inputs: &FillInputs<'_>,
        object: &PlannedObject,
        batch: &mut CreationBatch,
        derived: &DerivedKeys,
    ) -> Result<Option<usize>, ProjectionError> {
        let FillInputs {
            plan,
            handles,
            resolution,
            sources,
            projected,
        } = *inputs;
        let section = *self
            .sections
            .get(object.section as usize)
            .ok_or(ProjectionError::TypesChanged)?;
        let keys = plan
            .keys
            .get(object.keys.0 as usize..object.keys.1 as usize)
            .unwrap_or_default();
        // Every value first, then every row: an object is whole in the batch, or not there.
        let (mut dangling, mut waits_for) = (0, None);
        for &key in keys {
            let types = batch.types();
            let decl = types.decl(key)?;
            // The plan holds only types with a starting value (`plan_object`).
            let make = decl
                .desc
                .default_value
                .ok_or(ProjectionError::Ecs(t3dd_ecs::EcsError::WrongType))?;
            let value = self.values.entry(key).or_insert_with(make);
            let mut ids = PlannedIds {
                plan,
                handles,
                projected,
                dangling: &mut dangling,
                waits_for: &mut waits_for,
            };
            resolution.write_component(
                (object.index, key),
                types,
                sources,
                &mut self.scratch,
                &mut **value,
                &mut ids,
            )?;
        }
        if waits_for.is_some() {
            return Ok(waits_for);
        }
        self.dangling = self.dangling.saturating_add(dangling);
        for &key in keys {
            if let Some(value) = self.values.get(&key) {
                batch.column(section, key)?.push_reflected(&**value)?;
            }
        }
        if let (Some(key), true) = (derived.identity, plan.identities) {
            batch
                .column(section, key)?
                .push_reflected(&StableIdentity(object.id))?;
        }
        if let (Some(key), Some(name)) = (derived.name, object.name) {
            batch.column(section, key)?.push_reflected(&Name(name))?;
        }
        if let (Some(key), Some(parent_id)) = (derived.parent, object.parent_id) {
            let parent = if object.parent == NONE {
                projected
                    .and_then(|map| map.entity(parent_id))
                    .unwrap_or(EntityHandle::DANGLING)
            } else {
                handles
                    .get(object.parent as usize)
                    .copied()
                    .unwrap_or(EntityHandle::DANGLING)
            };
            batch
                .column(section, key)?
                .push_reflected(&ParentLink { parent })?;
        }
        Ok(None)
    }
}

/// Whether the projection writes components of the type `decl` from a document: a type the
/// document authors, with a starting value, and no type of link (no column of a batch).
pub(crate) fn written_by_projection(decl: &ComponentDecl) -> bool {
    matches!(decl.role, Role::Authored)
        && decl.desc.default_value.is_some()
        && decl.relation.is_none()
}
