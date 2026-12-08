//! The partial projection (docs/design/scene.md §3.20, « la charge différée »): a deferred
//! object (`load = "deferred"`) and what lies under it are left out of the world until asked;
//! `scene.projection.add {objects}` projects them into the world of the edit track of their
//! document, which holds it, and `scene.projection.remove {objects}` takes them back out.
//!
//! The objects are resolved again with those asked (`ResolveContext::expanded`), planned alone
//! — their parents, and every object already projected, found in the map —, their handles
//! reserved in slices, their batch filled and applied group by group, all at the scene node of
//! the track and under its budget, the document never leaving its world.

use std::sync::Arc;

use t3dd_base::StableId;
use t3dd_ecs::{CreationBatch, EntityHandle, FrozenTypes, World};

use crate::compose::{Resolution, ResolveContext, ResolveLimits, Resolver};
use crate::document::DocumentKey;
use crate::migrate::MigrationRegistry;
use crate::project::error::ProjectionError;
use crate::project::plan::{BatchFill, FillInputs, PlanOptions, ProjectionPlan};
use crate::project::reserve::HandleReservation;
use crate::project::resource::SceneWorld;
use crate::settings::StableIds;

/// What `scene.projection.add` asks of the node of the edit track of a document.
pub struct AddRequest {
    /// The document, edited in this world.
    pub document: DocumentKey,
    /// The deferred objects to project, with what lies under them.
    pub objects: Vec<StableId>,
    /// The migration steps of the present modules, which the resolution reads.
    pub migrations: Arc<MigrationRegistry>,
    /// The bounds of the resolution.
    pub limits: ResolveLimits,
    /// The entities reserved between two looks at the deadline (`scene.load.reserve_chunk`).
    pub reserve_chunk: u32,
}

/// A partial projection under way at the node.
pub(crate) struct Adding {
    pub(crate) document: DocumentKey,
    resolution: Resolution,
    plan: ProjectionPlan,
    types: FrozenTypes,
    reserve_chunk: u32,
    reservation: HandleReservation,
    handles: Vec<EntityHandle>,
    fill: BatchFill,
    pub(crate) batch: Option<CreationBatch>,
    filled: bool,
}

/// Where a partial projection stands after a step.
pub(crate) enum AddStep {
    /// The budget is spent.
    Stopped,
    /// Its batch is filled: to apply.
    Filled,
}

impl Adding {
    /// Begins the projection `request` asks in `world`: the document resolved again with the
    /// objects asked, those objects planned. `None` when the document is not edited in this
    /// world, or nothing is left to project.
    ///
    /// # Errors
    ///
    /// The resolution or the plan refused.
    pub(crate) fn begin(
        world: &mut World,
        request: AddRequest,
    ) -> Result<Option<Box<Self>>, ProjectionError> {
        let types = world.types().clone();
        let mut state = world.resource_mut::<SceneWorld>()?;
        let Some(projected) = state.find_mut(request.document) else {
            return Ok(None);
        };
        if projected.sources.is_none() {
            return Ok(None);
        }
        for id in &request.objects {
            if !projected.expanded.contains(id) {
                projected.expanded.push(*id);
            }
        }
        let projected = &*projected;
        let Some(sources) = projected.sources.as_ref() else {
            return Ok(None);
        };
        let mut resolution = Resolution::new();
        Resolver::new().resolve(
            request.document,
            &ResolveContext {
                sources,
                types: &types,
                migrations: &request.migrations,
                limits: request.limits,
                expanded: &projected.expanded,
            },
            &mut resolution,
        )?;
        let mut plan = ProjectionPlan::new();
        plan.prepare(
            &resolution,
            sources,
            &types,
            PlanOptions {
                identities: StableIds::Keep,
                roots: Some(&request.objects),
                projected: Some(&projected.map),
            },
        )?;
        if plan.is_empty() {
            return Ok(None);
        }
        let mut reservation = HandleReservation::new();
        reservation.begin(plan.len());
        Ok(Some(Box::new(Self {
            document: request.document,
            resolution,
            plan,
            types,
            reserve_chunk: request.reserve_chunk,
            reservation,
            handles: Vec::new(),
            fill: BatchFill::new(),
            batch: None,
            filled: false,
        })))
    }

    /// Reserves its handles, then fills its batch, within `budget`: `spent` says when the
    /// budget is spent. The handles reserved are counted in `reserved`.
    pub(crate) fn step(
        &mut self,
        world: &mut World,
        spent: &mut dyn FnMut() -> bool,
        left: t3dd_base::NanoDuration,
        reserved: &mut u32,
    ) -> Result<AddStep, ProjectionError> {
        if !self.reservation.is_done() {
            let done = self.reservation.reserve(world, self.reserve_chunk, left)?;
            *reserved = reserved.saturating_add(done.entities);
            if !done.done {
                return Ok(AddStep::Stopped);
            }
        }
        if self.batch.is_none() {
            self.handles = self.reservation.take();
            self.batch = Some(self.fill.begin(&self.plan, &self.types, &self.handles)?);
        }
        if !self.filled {
            let state = world.resource::<SceneWorld>()?;
            let Some(projected) = state.find(self.document) else {
                return Err(ProjectionError::Compose(
                    crate::compose::ComposeError::DocumentNotFound(self.document),
                ));
            };
            let Some(sources) = projected.sources.as_ref() else {
                return Err(ProjectionError::Compose(
                    crate::compose::ComposeError::DocumentNotFound(self.document),
                ));
            };
            let inputs = FillInputs {
                plan: &self.plan,
                handles: &self.handles,
                resolution: &self.resolution,
                sources,
                projected: Some(&projected.map),
            };
            let Some(batch) = self.batch.as_mut() else {
                return Ok(AddStep::Stopped);
            };
            self.filled = self.fill.fill(&inputs, batch, spent)?;
            if !self.filled {
                return Ok(AddStep::Stopped);
            }
        }
        Ok(AddStep::Filled)
    }

    /// The projection applied: its entities those of its handles the world holds, added to
    /// the map, and the resolution kept with the document. How many entities it made.
    pub(crate) fn install(self: Box<Self>, world: &mut World) -> Result<u32, ProjectionError> {
        let Self {
            document,
            resolution,
            plan,
            handles,
            ..
        } = *self;
        let live: Vec<(StableId, EntityHandle)> = plan
            .ids()
            .zip(handles.iter().copied())
            .filter(|(_, entity)| world.contains(*entity))
            .collect();
        let made = t3dd_base::noise::saturated_u32(live.len());
        let mut state = world.resource_mut::<SceneWorld>()?;
        if let Some(projected) = state.find_mut(document) {
            for (id, entity) in live {
                projected.map.insert(id, entity);
            }
            projected.resolution = resolution;
        }
        Ok(made)
    }

    /// Gives back what it reserved and never applied, and takes back out what it made: a
    /// cancellation. The entities to destroy.
    pub(crate) fn cancel(
        mut self: Box<Self>,
        world: &mut World,
    ) -> Result<Vec<EntityHandle>, ProjectionError> {
        if let Some(mut batch) = self.batch.take() {
            world.cancel_creation_batch(&mut batch)?;
        } else {
            self.reservation.cancel(world)?;
        }
        Ok(self
            .handles
            .iter()
            .copied()
            .filter(|entity| world.contains(*entity))
            .collect())
    }
}
