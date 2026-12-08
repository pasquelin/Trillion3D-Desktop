//! The work of the scene node of a track's service batch (docs/design/scene.md §3.11,
//! §3.12, steps 7 and 9): handles reserved in slices for a projection prepared, its batch
//! sent off the frame to be filled, then applied group by group under the budget of the node,
//! with the origin `Service { owner: "scene" }` (a rollback never goes back before it); a
//! projection cancelled taken back out; a document unloaded, its entities destroyed by slices.
//! Everything per track lives in its world: two tracks' batches never share a state.

use std::collections::VecDeque;

use t3dd_base::{ModuleName, NanoDuration, StableId, ThreadStopwatch, TrackId};
use t3dd_ecs::{BatchOrigin, CreationBatch, EntityHandle, World};

use crate::document::DocumentKey;
use crate::load::LoadReport;
use crate::project::error::ProjectionError;
use crate::project::map::ProjectionMap;
use crate::project::partial::{AddStep, Adding};
use crate::project::reserve::HandleReservation;
use crate::project::resource::{
    FilledProjection, PreparedProjection, Projected, ProjectionMode, SCENE_MODULE, SceneWorld,
    TrackWork,
};
use crate::settings::{Resume, Reveal};

/// Fixed (format): the owner the batches of the scene are applied under: the module `scene`,
/// as the directory of the modules knows it.
pub const SCENE_OWNER: ModuleName = ModuleName(SCENE_MODULE);

/// What the scene asks of its host for the work of its node: the filling of a batch off the
/// frame, and the word of a projection ended. Given by the module (lot scene-L7), which wires
/// them to the jobs of the scheduler and to the internal continuations of the commands.
pub trait SceneService: Send + Sync {
    /// Starts off the frame the filling of `order` for the track `track` (`FillJob`): its end
    /// comes back to the track as `TrackWork::Filled`, or `TrackWork::FillFailed`, deposited by
    /// its boundary.
    fn fill(&self, track: TrackId, order: FillOrder);

    /// A projection ended at the node of `track`, with what its loading reported: said
    /// (`scene.loaded`, `scene.projected`), and
    /// the track resumed when `finished.resume` says so (`frame.resume`).
    fn finished(&self, track: TrackId, finished: &ProjectionFinished, report: &LoadReport);
}

/// A projection whose handles are reserved: what the filling off the frame receives.
pub struct FillOrder {
    /// The projection.
    pub prepared: Box<PreparedProjection>,
    /// The handle of each object of its plan, in its order.
    pub handles: Vec<EntityHandle>,
}

/// How a projection ended at the node of its track.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ProjectionFinished {
    /// The document.
    pub document: DocumentKey,
    /// Edit or play.
    pub mode: ProjectionMode,
    /// The entities made.
    pub entities: u32,
    /// The objects not made because the world already holds their identity
    /// (`scene.identity_collision`).
    pub identities_refused: u32,
    /// The references written dangling: objects the world does not hold.
    pub dangling: u64,
    /// Whether the track made for the document is to be resumed now (`scene.load.resume`).
    pub resume: bool,
    /// Whether `at_once` was asked for a track that plays and the groups came one batch after
    /// the other (`scene.reveal_downgraded`).
    pub reveal_downgraded: bool,
    /// Whether it was cancelled: what it had made is taken back out.
    pub cancelled: bool,
}

impl ProjectionFinished {
    /// The finish of a projection of `document` in `mode`, before anything is applied.
    fn begun(document: DocumentKey, mode: ProjectionMode) -> Self {
        Self {
            document,
            mode,
            entities: 0,
            identities_refused: 0,
            dangling: 0,
            resume: false,
            reveal_downgraded: false,
            cancelled: false,
        }
    }
}

/// What one passage of the node did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ApplyProgress {
    /// The handles reserved.
    pub reserved: u32,
    /// The groups applied.
    pub groups: u32,
    /// The entities made.
    pub entities: u32,
    /// The entities destroyed (an unloading, a cancellation, a removal).
    pub destroyed: u32,
    /// The projections ended (applied, cancelled or unloaded).
    pub finished: u32,
    /// Whether work is left for a later passage.
    pub left: bool,
}

impl ApplyProgress {
    /// The work done, as a service batch counts it: zero when nothing moved.
    pub fn work(&self) -> u32 {
        self.reserved
            .saturating_add(self.groups)
            .saturating_add(self.destroyed)
            .saturating_add(self.finished)
    }
}

/// The work under way at the node.
pub(crate) enum UnderWay {
    /// Handles being reserved.
    Reserving {
        prepared: Box<PreparedProjection>,
        reservation: HandleReservation,
    },
    /// The batch being filled off the frame; `cancelled` once a cancellation came meanwhile.
    Filling {
        document: DocumentKey,
        cancelled: bool,
    },
    /// The batch being applied.
    Applying {
        filled: Box<FilledProjection>,
        finished: ProjectionFinished,
        at_once: bool,
    },
    /// Entities being destroyed: an unloading (its map, emptied as it goes), a cancellation,
    /// a removal.
    Removing {
        entities: Vec<EntityHandle>,
        unloaded: ProjectionMap,
        finished: Option<ProjectionFinished>,
    },
    /// Deferred objects being projected, at the node, into the world of their document.
    Adding {
        adding: Box<Adding>,
        finished: ProjectionFinished,
    },
}

impl UnderWay {
    /// The document it works for, when it is a projection.
    fn document(&self) -> Option<DocumentKey> {
        match self {
            Self::Reserving { prepared, .. } => Some(prepared.document),
            Self::Adding { adding, .. } => Some(adding.document),
            Self::Filling { document, .. } => Some(*document),
            Self::Applying { filled, .. } => Some(filled.prepared.document),
            Self::Removing { finished, .. } => finished.map(|finished| finished.document),
        }
    }
}

/// Where a passage stands: its budget and its clock.
struct Passage {
    stopwatch: ThreadStopwatch,
    budget: NanoDuration,
    progress: ApplyProgress,
}

impl Passage {
    fn left(&self) -> NanoDuration {
        NanoDuration(self.budget.0.saturating_sub(self.stopwatch.elapsed().0))
    }

    fn spent(&self) -> bool {
        self.stopwatch.elapsed() >= self.budget
    }
}

/// What the next step of the work under way gives.
enum Next {
    /// It goes on: the budget is spent, or it waits for the background.
    Stop(Option<UnderWay>),
    /// It ended, or moved to its next stage: the passage goes on.
    Go(Option<UnderWay>),
}

/// Node S4 of the service batch of `track`, on its world (§3.15): reserves the handles of the
/// projections received, sends their batches to be filled off the frame, installs the
/// documents edited, applies whole groups under `budget` (`ecs.apply.batch_budget_fraction`
/// of the nominal step, bounded by what is left of the batch), destroys by slices what an
/// unloading or a cancellation takes out. What is left goes to the next passage.
///
/// # Errors
///
/// The world holds no state of the scene; the world refused a reservation or a batch: the
/// projection in fault is dropped, what it reserved given back.
pub fn apply_pending(
    track: TrackId,
    world: &mut World,
    budget: NanoDuration,
    service: &dyn SceneService,
) -> Result<ApplyProgress, ProjectionError> {
    let (mut inbox, mut under_way) = {
        let mut state = world.resource_mut::<SceneWorld>()?;
        (core::mem::take(&mut state.inbox), state.under_way.take())
    };
    let mut passage = Passage {
        stopwatch: ThreadStopwatch::start(),
        budget,
        progress: ApplyProgress::default(),
    };
    let outcome = run(
        track,
        world,
        (&mut inbox, &mut under_way),
        &mut passage,
        service,
    );
    passage.progress.left = (under_way.is_some()
        && !matches!(under_way, Some(UnderWay::Filling { .. })))
        || !inbox.is_empty();
    let mut state = world.resource_mut::<SceneWorld>()?;
    // Nothing was deposited meanwhile, the world being held here: what is left goes back
    // whole, even after a fault.
    state.inbox = inbox;
    state.under_way = under_way;
    outcome.map(|()| passage.progress)
}

/// The loop of a passage: the work received begun in its order, the work under way moved on,
/// until the budget is spent or the node waits for the background.
fn run(
    track: TrackId,
    world: &mut World,
    (inbox, under_way): (&mut VecDeque<TrackWork>, &mut Option<UnderWay>),
    passage: &mut Passage,
    service: &dyn SceneService,
) -> Result<(), ProjectionError> {
    loop {
        if under_way.is_none() {
            let Some(work) = inbox.pop_front() else {
                return Ok(());
            };
            *under_way = start(world, work)?;
            continue;
        }
        // A cancellation, or the end of the filling, of the projection under way.
        if let Some(document) = under_way.as_ref().and_then(UnderWay::document)
            && let Some(at) = inbox.iter().position(|work| answers(work, document))
            && let Some(work) = inbox.remove(at)
        {
            *under_way = answer(world, under_way.take(), work)?;
            continue;
        }
        let Some(current) = under_way.take() else {
            continue;
        };
        match advance(track, world, current, passage, service)? {
            Next::Go(next) => *under_way = next,
            Next::Stop(next) => {
                *under_way = next;
                return Ok(());
            }
        }
        if passage.spent() {
            return Ok(());
        }
    }
}

/// Whether `work` is the answer to, or the cancellation of, the projection of `document`
/// under way.
fn answers(work: &TrackWork, document: DocumentKey) -> bool {
    match work {
        TrackWork::Filled(filled) => filled.prepared.document == document,
        TrackWork::FillFailed { document: of, .. } | TrackWork::Cancel(of) => *of == document,
        TrackWork::Prepared(_)
        | TrackWork::Unload(_)
        | TrackWork::Remove { .. }
        | TrackWork::Add(_) => false,
    }
}

/// The finish of a projection, before it is applied.
fn finish_of(prepared: &PreparedProjection) -> ProjectionFinished {
    ProjectionFinished::begun(prepared.document, prepared.options.mode)
}

/// The work under way that `work`, taken from the inbox with nothing under way, begins.
fn start(world: &mut World, work: TrackWork) -> Result<Option<UnderWay>, ProjectionError> {
    Ok(match work {
        TrackWork::Prepared(prepared) => {
            let mut reservation = HandleReservation::new();
            reservation.begin(prepared.plan.len());
            Some(UnderWay::Reserving {
                prepared,
                reservation,
            })
        }
        TrackWork::Filled(filled) => Some(applying(filled)),
        TrackWork::FillFailed { handles, .. } => {
            world.cancel_reserved(&handles)?;
            None
        }
        // Nothing under way for it: a cancellation that came after the end.
        TrackWork::Cancel(_) => None,
        TrackWork::Unload(document) => {
            let mut state = world.resource_mut::<SceneWorld>()?;
            let at = state
                .projected
                .iter()
                .position(|found| found.key == document);
            // Its map is destroyed by slices at the node, never walked here.
            at.map(|at| UnderWay::Removing {
                entities: Vec::new(),
                unloaded: state.projected.swap_remove(at).map,
                finished: None,
            })
        }
        TrackWork::Remove {
            document,
            mut objects,
        } => {
            // Sorted, the objects named are found without a walk.
            objects.sort_unstable();
            let mut state = world.resource_mut::<SceneWorld>()?;
            state.find_mut(document).map(|projected| {
                // Taken out, they are deferred again: the next resolution leaves them out.
                projected
                    .expanded
                    .retain(|id| objects.binary_search(id).is_err());
                UnderWay::Removing {
                    entities: take_subtrees(projected, &objects),
                    unloaded: ProjectionMap::new(),
                    finished: None,
                }
            })
        }
        TrackWork::Add(request) => {
            let document = request.document;
            Adding::begin(world, *request)?.map(|adding| UnderWay::Adding {
                adding,
                finished: ProjectionFinished::begun(document, ProjectionMode::Edit),
            })
        }
    })
}

/// The application of a projection filled.
fn applying(filled: Box<FilledProjection>) -> UnderWay {
    let options = filled.prepared.options;
    let wants_at_once = matches!(options.reveal, Reveal::AtOnce);
    let at_once = wants_at_once && options.paused;
    let mut finished = finish_of(&filled.prepared);
    finished.dangling = filled.dangling;
    finished.reveal_downgraded = wants_at_once && !at_once;
    if finished.reveal_downgraded {
        t3dd_journal::journal!(
            warn,
            "scene",
            "scene.reveal_downgraded: at_once asked for a track that plays: the document is shown group by group"
        );
    }
    UnderWay::Applying {
        filled,
        finished,
        at_once,
    }
}

/// The projected objects `objects` and everything under them, taken out of the map of
/// `projected`: their entities. Under them by the resolution kept with the document; a document
/// played keeps none, and only the objects named, sorted, go.
fn take_subtrees(projected: &mut Projected, objects: &[StableId]) -> Vec<EntityHandle> {
    let resolution = &projected.resolution;
    let mut gone = vec![false; resolution.len()];
    let mut entities = Vec::new();
    for (index, object) in resolution.objects().enumerate() {
        let under = object
            .parent_index()
            .is_some_and(|parent| gone.get(parent as usize).copied().unwrap_or(false));
        if (under || objects.binary_search(&object.id()).is_ok())
            && let Some(slot) = gone.get_mut(index)
        {
            *slot = true;
            if let Some(entity) = projected.map.remove(object.id()) {
                entities.push(entity);
            }
        }
    }
    for &id in objects {
        if let Some(entity) = projected.map.remove(id) {
            entities.push(entity);
        }
    }
    entities
}

/// The work under way once `work` — the end of its filling, or its cancellation — came.
fn answer(
    world: &mut World,
    under_way: Option<UnderWay>,
    work: TrackWork,
) -> Result<Option<UnderWay>, ProjectionError> {
    let cancel = matches!(work, TrackWork::Cancel(_));
    match (under_way, work) {
        (Some(UnderWay::Filling { cancelled, .. }), TrackWork::Filled(mut filled)) => {
            if cancelled {
                world.cancel_creation_batch(&mut filled.batch)?;
                Ok(Some(cancelled_removing(&filled.prepared, Vec::new())))
            } else {
                Ok(Some(applying(filled)))
            }
        }
        (Some(UnderWay::Filling { document, .. }), TrackWork::FillFailed { handles, .. }) => {
            world.cancel_reserved(&handles)?;
            t3dd_journal::journal!(
                error,
                "scene",
                "scene.load_failed: the batch of the document {} could not be filled; its handles are given back",
                document.0
            );
            Ok(None)
        }
        (Some(UnderWay::Filling { document, .. }), _) if cancel => Ok(Some(UnderWay::Filling {
            document,
            cancelled: true,
        })),
        (
            Some(UnderWay::Reserving {
                prepared,
                mut reservation,
            }),
            _,
        ) if cancel => {
            reservation.cancel(world)?;
            Ok(Some(cancelled_removing(&prepared, Vec::new())))
        }
        (
            Some(UnderWay::Applying {
                mut filled,
                finished,
                ..
            }),
            _,
        ) if cancel => {
            world.cancel_creation_batch(&mut filled.batch)?;
            // What was made is taken back out, and a document edited is not open.
            let applied = filled
                .handles
                .iter()
                .copied()
                .filter(|entity| world.contains(*entity))
                .collect();
            uninstall(world, finished.document)?;
            Ok(Some(cancelled_removing(&filled.prepared, applied)))
        }
        (Some(UnderWay::Adding { adding, finished }), _) if cancel => {
            let made = adding.cancel(world)?;
            let mut finished = finished;
            finished.cancelled = true;
            Ok(Some(UnderWay::Removing {
                entities: made,
                unloaded: ProjectionMap::new(),
                finished: Some(finished),
            }))
        }
        // Any other pairing: the work under way stays.
        (under_way, _) => Ok(under_way),
    }
}

/// The destruction of what a cancelled projection had made, then its word.
fn cancelled_removing(prepared: &PreparedProjection, entities: Vec<EntityHandle>) -> UnderWay {
    let mut finished = finish_of(prepared);
    finished.cancelled = true;
    UnderWay::Removing {
        entities,
        unloaded: ProjectionMap::new(),
        finished: Some(finished),
    }
}

/// Takes the projection of `document` out of the state of the world.
fn uninstall(world: &mut World, document: DocumentKey) -> Result<(), ProjectionError> {
    let mut state = world.resource_mut::<SceneWorld>()?;
    state.projected.retain(|found| found.key != document);
    Ok(())
}

/// Moves the work under way on, within what is left of the passage.
fn advance(
    track: TrackId,
    world: &mut World,
    current: UnderWay,
    passage: &mut Passage,
    service: &dyn SceneService,
) -> Result<Next, ProjectionError> {
    match current {
        UnderWay::Reserving {
            prepared,
            mut reservation,
        } => {
            let reserved =
                match reservation.reserve(world, prepared.options.reserve_chunk, passage.left()) {
                    Ok(reserved) => reserved,
                    Err(error) => {
                        reservation.cancel(world)?;
                        return Err(error.into());
                    }
                };
            passage.progress.reserved = passage.progress.reserved.saturating_add(reserved.entities);
            if !reserved.done {
                return Ok(Next::Stop(Some(UnderWay::Reserving {
                    prepared,
                    reservation,
                })));
            }
            if prepared.plan.is_empty() {
                // Nothing to make: the document is installed, the projection ended.
                let finished = finish_of(&prepared);
                let report = install(world, prepared, Vec::new())?;
                end(track, (finished, &report), passage, service);
                return Ok(Next::Go(None));
            }
            let document = prepared.document;
            service.fill(
                track,
                FillOrder {
                    prepared,
                    handles: reservation.take(),
                },
            );
            Ok(Next::Stop(Some(UnderWay::Filling {
                document,
                cancelled: false,
            })))
        }
        // The filling is off the frame: the node waits for its end in the inbox.
        filling @ UnderWay::Filling { .. } => Ok(Next::Stop(Some(filling))),
        UnderWay::Adding {
            mut adding,
            mut finished,
        } => {
            let left = passage.left();
            let stopwatch = &passage.stopwatch;
            let budget = passage.budget;
            let mut spent = || stopwatch.elapsed() >= budget;
            let stepped = adding.step(world, &mut spent, left, &mut passage.progress.reserved);
            let applied = match stepped {
                Ok(AddStep::Stopped) => Ok(false),
                Ok(AddStep::Filled) => match adding.batch.as_mut() {
                    Some(batch) => apply_groups(world, batch, false, passage, &mut finished),
                    None => Ok(true),
                },
                Err(error) => Err(error),
            };
            match applied {
                Ok(true) => {}
                Ok(false) => return Ok(Next::Stop(Some(UnderWay::Adding { adding, finished }))),
                // A fault: what it reserved is given back and what it made taken back out,
                // never left in the world without a map.
                Err(error) => {
                    let made = adding.cancel(world)?;
                    destroy_made(world, &made)?;
                    return Err(error);
                }
            }
            said_collisions(&finished);
            finished.entities = adding.install(world)?;
            end(track, (finished, &LoadReport::default()), passage, service);
            Ok(Next::Go(None))
        }
        UnderWay::Applying {
            mut filled,
            mut finished,
            at_once,
        } => {
            match apply_groups(world, &mut filled.batch, at_once, passage, &mut finished) {
                Ok(true) => {}
                Ok(false) => {
                    return Ok(Next::Stop(Some(UnderWay::Applying {
                        filled,
                        finished,
                        at_once,
                    })));
                }
                // A fault: what is reserved is given back and what is made taken back out,
                // never left in the world without a map.
                Err(error) => {
                    world.cancel_creation_batch(&mut filled.batch)?;
                    destroy_made(world, &filled.handles)?;
                    return Err(error);
                }
            }
            said_collisions(&finished);
            let options = filled.prepared.options;
            finished.resume = options.made_for_it
                && matches!(options.mode, ProjectionMode::Play)
                && matches!(options.resume, Resume::AtEnd);
            let FilledProjection {
                prepared, handles, ..
            } = *filled;
            // Made entities are counted by what the world holds: a refused row holds none.
            let live = prepared.plan.live_rows(world, &handles);
            finished.entities = t3dd_base::noise::saturated_u32(live.len());
            let report = install(world, prepared, live)?;
            end(track, (finished, &report), passage, service);
            Ok(Next::Go(None))
        }
        UnderWay::Removing {
            mut entities,
            mut unloaded,
            finished,
        } => {
            while let Some(entity) = entities
                .pop()
                .or_else(|| unloaded.pop().map(|(_, entity)| entity))
            {
                // An entity already gone (destroyed by the game) is skipped.
                if world.contains(entity) {
                    world.destroy_now(entity)?;
                    passage.progress.destroyed = passage.progress.destroyed.saturating_add(1);
                }
                if passage.spent() && !(entities.is_empty() && unloaded.is_empty()) {
                    return Ok(Next::Stop(Some(UnderWay::Removing {
                        entities,
                        unloaded,
                        finished,
                    })));
                }
            }
            if let Some(finished) = finished {
                end(track, (finished, &LoadReport::default()), passage, service);
            }
            Ok(Next::Go(None))
        }
    }
}

/// Applies whole groups of `batch`, origin `Service { owner: "scene" }`, until it is done or,
/// unless `at_once`, until the passage is spent: at least one call, which the world bounds by
/// its own budget. Whether the batch is done.
fn apply_groups(
    world: &mut World,
    batch: &mut CreationBatch,
    at_once: bool,
    passage: &mut Passage,
    finished: &mut ProjectionFinished,
) -> Result<bool, ProjectionError> {
    let origin = BatchOrigin::Service { owner: SCENE_OWNER };
    loop {
        let progress = world.apply_creation_batch(batch, origin)?;
        passage.progress.groups = passage
            .progress
            .groups
            .saturating_add(progress.groups_applied);
        passage.progress.entities = passage
            .progress
            .entities
            .saturating_add(progress.rows_applied);
        finished.identities_refused = finished
            .identities_refused
            .saturating_add(progress.identities_refused);
        if progress.done() {
            return Ok(true);
        }
        if !at_once && passage.spent() {
            return Ok(false);
        }
    }
}

/// Destroys the entities of `handles` the world still holds: what a projection in fault had
/// made, never left in the world without a map.
fn destroy_made(world: &mut World, handles: &[EntityHandle]) -> Result<(), ProjectionError> {
    for &entity in handles {
        if world.contains(entity) {
            world.destroy_now(entity)?;
        }
    }
    Ok(())
}

/// Says the objects a projection did not make because the world already held their identity.
fn said_collisions(finished: &ProjectionFinished) {
    if finished.identities_refused > 0 {
        t3dd_journal::journal!(
            warn,
            "scene",
            "scene.identity_collision: {} objects of the document {} were not made: the world already holds their identity",
            finished.identities_refused,
            finished.document.0
        );
    }
}

/// Says the end of a projection.
fn end(
    track: TrackId,
    (finished, report): (ProjectionFinished, &LoadReport),
    passage: &mut Passage,
    service: &dyn SceneService,
) {
    passage.progress.finished = passage.progress.finished.saturating_add(1);
    service.finished(track, &finished, report);
}

/// Installs the projection `prepared` in the state of the world: `live`, its objects whose
/// entity the world holds, in its map; its document and its resolution when it is edited
/// here. A projection of objects of a document already projected (`scene.projection.add`)
/// adds to its map. What its loading reported.
fn install(
    world: &mut World,
    prepared: Box<PreparedProjection>,
    live: Vec<(StableId, EntityHandle)>,
) -> Result<LoadReport, ProjectionError> {
    let PreparedProjection {
        document,
        sources,
        resolution,
        plan: _,
        types: _,
        options,
        roots,
        report,
    } = *prepared;
    let mut state = world.resource_mut::<SceneWorld>()?;
    let edited = matches!(options.mode, ProjectionMode::Edit);
    if !roots.is_empty()
        && let Some(projected) = state.find_mut(document)
    {
        for (id, entity) in live {
            projected.map.insert(id, entity);
        }
        if edited {
            projected.resolution = resolution;
        }
        return Ok(report);
    }
    let mut projected = Projected {
        key: document,
        sources: edited.then_some(sources),
        resolution: if edited {
            resolution
        } else {
            Default::default()
        },
        map: ProjectionMap::new(),
        expanded: Vec::new(),
    };
    for (id, entity) in live {
        projected.map.insert(id, entity);
    }
    state.projected.retain(|found| found.key != document);
    state.projected.push(projected);
    Ok(report)
}
