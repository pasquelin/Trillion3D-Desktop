//! The work of the scene node of a track's service batch (docs/design/scene.md §3.11,
//! §3.12, steps 7 and 9): handles reserved in slices for a projection prepared, its batch
//! sent off the frame to be filled, then applied group by group under the budget of the node,
//! with the origin `Service { owner: "scene" }` (a rollback never goes back before it); a
//! projection cancelled taken back out; a document unloaded, its entities destroyed by slices;
//! a partial projection asked, a snapshot sent off the frame. Nothing done at the node walks
//! the document: the map of a projection is made off the frame, and a removal follows the
//! hierarchy of the world from the objects named. Each work ends by a word to the host: done,
//! cancelled, failed or removed. Everything per track lives in its world: two tracks' batches
//! never share a state.

use std::collections::VecDeque;
use std::sync::Arc;

use t3dd_base::{ModuleName, NanoDuration, StableId, ThreadStopwatch, TrackId};
use t3dd_ecs::{BatchOrigin, CreationBatch, EntityHandle, World};

use crate::document::DocumentKey;
use crate::load::{LoadReport, LoadRequest};
use crate::project::error::ProjectionError;
use crate::project::map::ProjectionMap;
use crate::project::partial::{AddRequest, revision_of, snapshot};
use crate::project::reserve::HandleReservation;
use crate::project::resource::{
    FilledProjection, PreparedProjection, Projected, ProjectionMode, ProjectionOptions,
    SCENE_MODULE, SceneWorld, TrackWork,
};
use crate::settings::{Resume, Reveal};

/// Fixed (format): the owner the batches of the scene are applied under: the module `scene`,
/// as the directory of the modules knows it.
pub const SCENE_OWNER: ModuleName = ModuleName(SCENE_MODULE);

/// What the scene asks of its host for the work of its node: the jobs of the background it
/// starts, and the word of each work ended. Given by the module (lot scene-L7), which wires
/// them to the jobs of the scheduler, to the internal continuations of the commands and to
/// their answers.
pub trait SceneService: Send + Sync {
    /// Starts off the frame the filling of `order` for the track `track` (`FillJob`): its end
    /// comes back to the track as `TrackWork::Filled`, or `TrackWork::FillFailed`, deposited by
    /// its boundary.
    fn fill(&self, track: TrackId, order: FillOrder);

    /// Starts off the frame the loading `request` of objects of a document edited in this
    /// world (`LoadJob`, `scene.projection.add`): its end comes back as `TrackWork::Prepared`.
    fn prepare(&self, track: TrackId, request: LoadRequest);

    /// A projection ended at the node of `track`, with what its loading reported: said
    /// (`scene.loaded`, `scene.projected`), and the track resumed when `finished.resume` says
    /// so (`frame.resume`).
    fn finished(&self, track: TrackId, finished: &ProjectionFinished, report: &LoadReport);

    /// A projection of `track` cancelled: what it had made is taken back out, what it had
    /// reserved given back.
    fn cancelled(&self, track: TrackId, finished: &ProjectionFinished);

    /// A work for `document` at the node of `track` refused or in fault: what it had reserved
    /// is given back and what it had made taken back out.
    fn failed(&self, track: TrackId, document: DocumentKey, error: ProjectionError);

    /// An unloading or a removal of `document` ended at the node of `track`: `entities`
    /// destroyed.
    fn removed(&self, track: TrackId, document: DocumentKey, entities: u32);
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
    /// The components left out of the plan (`scene.component_not_projected`).
    pub excluded: u32,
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
            excluded: 0,
            resume: false,
            reveal_downgraded: false,
            cancelled: false,
        }
    }
}

/// Whether a track made for a document projected with `options` plays once its projection is
/// applied: a track of play made for it, `scene.load.resume = at_end`. The one rule, for every
/// way a projection ends.
fn resumes(options: &ProjectionOptions) -> bool {
    options.made_for_it
        && matches!(options.mode, ProjectionMode::Play)
        && matches!(options.resume, Resume::AtEnd)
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
    /// The works ended (applied, cancelled, failed, unloaded, removed).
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

/// What a removal ends with.
#[derive(Clone, Copy, Debug)]
pub(crate) enum RemovalEnd {
    /// An unloading or a removal of the document.
    Removed(DocumentKey),
    /// A projection cancelled.
    Cancelled(ProjectionFinished),
    /// A projection in fault, said once its entities are gone.
    Failed(DocumentKey, ProjectionError),
}

/// The work under way at the node.
pub(crate) enum UnderWay {
    /// Handles being reserved.
    Reserving {
        prepared: Box<PreparedProjection>,
        reservation: HandleReservation,
    },
    /// A job of the background works for the document (its preparation, or the filling of its
    /// batch); `cancelled` once a cancellation came meanwhile.
    Waiting {
        document: DocumentKey,
        cancelled: bool,
        /// For a partial projection, what it asked: made again when its result comes from a
        /// revision the document has left.
        again: Option<Box<AddRequest>>,
    },
    /// The batch being applied.
    Applying {
        filled: Box<FilledProjection>,
        finished: ProjectionFinished,
        at_once: bool,
    },
    /// Entities being destroyed: an unloading (its map, emptied as it goes), a cancellation,
    /// a removal, a fault.
    Removing {
        entities: Vec<EntityHandle>,
        unloaded: ProjectionMap,
        destroyed: u32,
        end: RemovalEnd,
    },
}

impl UnderWay {
    /// The document it works for.
    fn document(&self) -> DocumentKey {
        match self {
            Self::Reserving { prepared, .. } => prepared.document,
            Self::Waiting { document, .. } => *document,
            Self::Applying { filled, .. } => filled.prepared.document,
            Self::Removing { end, .. } => match end {
                RemovalEnd::Removed(document) | RemovalEnd::Failed(document, _) => *document,
                RemovalEnd::Cancelled(finished) => finished.document,
            },
        }
    }

    /// Whether it waits for a job of the background, the node having nothing to do for it.
    pub(crate) fn waits(&self) -> bool {
        matches!(self, Self::Waiting { .. })
    }

    /// Whether `work` answers it: the end of the job it waits for, or its cancellation.
    fn answered_by(&self, work: &TrackWork) -> bool {
        let document = self.document();
        match (self, work) {
            (_, TrackWork::Cancel(of)) => !matches!(self, Self::Removing { .. }) && *of == document,
            (Self::Waiting { .. }, TrackWork::Filled(filled)) => {
                filled.prepared.document == document
            }
            (Self::Waiting { .. }, TrackWork::Prepared(prepared)) => {
                prepared.document == document && !prepared.roots.is_empty()
            }
            (Self::Waiting { .. }, TrackWork::FillFailed { document: of, .. }) => *of == document,
            _ => false,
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

/// The track, its host and the passage, which every step reads.
struct Node<'a> {
    track: TrackId,
    service: &'a dyn SceneService,
    passage: Passage,
}

impl Node<'_> {
    /// Says the end of a work.
    fn ended(&mut self) {
        self.passage.progress.finished = self.passage.progress.finished.saturating_add(1);
    }
}

/// Node S4 of the service batch of `track`, on its world (§3.15): reserves the handles of the
/// projections received, sends their batches to be filled off the frame, installs the
/// documents edited, applies whole groups under `budget` (`World::batch_budget`, bounded by what
/// is left of the batch), destroys by slices what an unloading or a cancellation takes out.
/// What is left goes to the next passage. A work refused or in fault is said to the host
/// (`SceneService::failed`) and dropped, what it had reserved given back.
///
/// # Errors
///
/// The world holds no state of the scene (`install` first).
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
    let mut node = Node {
        track,
        service,
        passage: Passage {
            stopwatch: ThreadStopwatch::start(),
            budget,
            progress: ApplyProgress::default(),
        },
    };
    run(world, (&mut inbox, &mut under_way), &mut node);
    node.passage.progress.left =
        under_way.as_ref().is_some_and(|work| !work.waits()) || !inbox.is_empty();
    let mut state = world.resource_mut::<SceneWorld>()?;
    // Nothing was deposited meanwhile, the world being held here: what is left goes back
    // whole.
    state.inbox = inbox;
    state.under_way = under_way;
    Ok(node.passage.progress)
}

/// The loop of a passage: the work received begun in its order, the work under way moved on,
/// until the budget is spent or the node waits for the background.
fn run(
    world: &mut World,
    (inbox, under_way): (&mut VecDeque<TrackWork>, &mut Option<UnderWay>),
    node: &mut Node<'_>,
) {
    loop {
        let Some(current) = under_way.take() else {
            let Some(work) = inbox.pop_front() else {
                return;
            };
            let document = work.document();
            match start(world, work, node) {
                Ok(next) => *under_way = next,
                Err(error) => {
                    node.service.failed(node.track, document, error);
                    node.ended();
                }
            }
            continue;
        };
        // A cancellation, or the end of the job of the background, of the work under way.
        if let Some(at) = inbox.iter().position(|work| current.answered_by(work))
            && let Some(work) = inbox.remove(at)
        {
            let document = current.document();
            *under_way = answer(world, current, work, node)
                .unwrap_or_else(|error| Some(failure(document, error)));
            continue;
        }
        let document = current.document();
        match advance(world, current, node) {
            Ok(Next::Go(next)) => *under_way = next,
            Ok(Next::Stop(next)) => {
                *under_way = next;
                return;
            }
            Err(error) => *under_way = Some(failure(document, error)),
        }
        if node.passage.spent() {
            return;
        }
    }
}

/// A work in fault, said once what it had made is gone (`fault`), or at once.
fn failure(document: DocumentKey, error: ProjectionError) -> UnderWay {
    UnderWay::Removing {
        entities: Vec::new(),
        unloaded: ProjectionMap::new(),
        destroyed: 0,
        end: RemovalEnd::Failed(document, error),
    }
}

/// The work under way that `work`, taken from the inbox with nothing under way, begins.
fn start(
    world: &mut World,
    work: TrackWork,
    node: &mut Node<'_>,
) -> Result<Option<UnderWay>, ProjectionError> {
    Ok(match work {
        TrackWork::Prepared(prepared) => {
            let projected = world
                .resource::<SceneWorld>()?
                .find(prepared.document)
                .is_some();
            if prepared.roots.is_empty() == projected {
                // A whole projection of a document already here, or objects of a document that
                // is not: refused, nothing reserved.
                return Err(if projected {
                    ProjectionError::AlreadyProjected
                } else {
                    ProjectionError::WrongTrack
                });
            }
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
                unloaded: Arc::unwrap_or_clone(state.projected.swap_remove(at).map),
                destroyed: 0,
                end: RemovalEnd::Removed(document),
            })
        }
        TrackWork::Remove { document, objects } => Some(UnderWay::Removing {
            entities: take_subtrees(world, document, &objects)?,
            unloaded: ProjectionMap::new(),
            destroyed: 0,
            end: RemovalEnd::Removed(document),
        }),
        TrackWork::Add(request) => {
            let document = request.document;
            node.service
                .prepare(node.track, snapshot(world, node.track, &request)?);
            Some(UnderWay::Waiting {
                document,
                cancelled: false,
                again: Some(request),
            })
        }
    })
}

/// The application of a projection filled.
fn applying(filled: Box<FilledProjection>) -> UnderWay {
    let options = filled.prepared.options;
    let wants_at_once = matches!(options.reveal, Reveal::AtOnce);
    let at_once = wants_at_once && options.paused;
    let mut finished = ProjectionFinished::begun(filled.prepared.document, options.mode);
    finished.dangling = filled.dangling;
    finished.excluded = filled.prepared.plan.excluded();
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

/// The objects `objects` of the document `document`, edited in `world`, and everything under
/// them, taken out of its map: their entities. Under them by the hierarchy the map keeps: the
/// work is that of the objects removed, never of the document. Their identities are deferred
/// again, so that the next resolution leaves them out.
///
/// # Errors
///
/// `WrongTrack`: the document is not edited in this world.
fn take_subtrees(
    world: &mut World,
    document: DocumentKey,
    objects: &[StableId],
) -> Result<Vec<EntityHandle>, ProjectionError> {
    let mut state = world.resource_mut::<SceneWorld>()?;
    let Some(projected) = state
        .find_mut(document)
        .filter(|found| found.sources.is_some())
    else {
        return Err(ProjectionError::WrongTrack);
    };
    let mut ids = Vec::new();
    let mut entities = Vec::new();
    for &object in objects {
        projected.map.each_under(object, &mut |id, entity| {
            ids.push(id);
            entities.push(entity);
        });
    }
    // One work at a time at the node: no job holds these versions now, which change in place.
    let map = Arc::make_mut(&mut projected.map);
    for id in ids {
        map.remove(id);
    }
    Arc::make_mut(&mut projected.expanded).retain(|id| !objects.contains(id));
    Ok(entities)
}

/// The work under way once `work` — the end of its job of the background, or its cancellation
/// — came.
fn answer(
    world: &mut World,
    current: UnderWay,
    work: TrackWork,
    node: &mut Node<'_>,
) -> Result<Option<UnderWay>, ProjectionError> {
    let cancel = matches!(work, TrackWork::Cancel(_));
    match (current, work) {
        (UnderWay::Waiting { cancelled, .. }, TrackWork::Filled(mut filled)) => {
            if cancelled {
                world.cancel_creation_batch(&mut filled.batch)?;
                Ok(Some(cancelled_removing(&filled.prepared, Vec::new())))
            } else {
                Ok(Some(applying(filled)))
            }
        }
        (
            UnderWay::Waiting {
                document,
                cancelled,
                again,
            },
            TrackWork::Prepared(prepared),
        ) => {
            if cancelled {
                return Ok(Some(cancelled_removing(&prepared, Vec::new())));
            }
            // Made from a revision the document has left: refused, and made again from the
            // version of the day.
            if let Some(request) = again
                && prepared.revision != revision_of(world, document)
            {
                node.service
                    .prepare(node.track, snapshot(world, node.track, &request)?);
                return Ok(Some(UnderWay::Waiting {
                    document,
                    cancelled: false,
                    again: Some(request),
                }));
            }
            start(world, TrackWork::Prepared(prepared), node)
        }
        (UnderWay::Waiting { document, .. }, TrackWork::FillFailed { handles, .. }) => {
            world.cancel_reserved(&handles)?;
            Ok(Some(failure(document, ProjectionError::Unfilled)))
        }
        (
            UnderWay::Waiting {
                document, again, ..
            },
            _,
        ) if cancel => Ok(Some(UnderWay::Waiting {
            document,
            cancelled: true,
            again,
        })),
        (
            UnderWay::Reserving {
                prepared,
                mut reservation,
            },
            _,
        ) if cancel => {
            reservation.cancel(world)?;
            Ok(Some(cancelled_removing(&prepared, Vec::new())))
        }
        (UnderWay::Applying { mut filled, .. }, _) if cancel => {
            world.cancel_creation_batch(&mut filled.batch)?;
            // What was made is taken back out; nothing was installed yet.
            let made = filled
                .handles
                .iter()
                .copied()
                .filter(|entity| world.contains(*entity))
                .collect();
            Ok(Some(cancelled_removing(&filled.prepared, made)))
        }
        // Any other pairing: the work under way stays.
        (current, _) => Ok(Some(current)),
    }
}

/// The destruction of what a cancelled projection had made, then its word.
fn cancelled_removing(prepared: &PreparedProjection, entities: Vec<EntityHandle>) -> UnderWay {
    let mut finished = ProjectionFinished::begun(prepared.document, prepared.options.mode);
    finished.cancelled = true;
    UnderWay::Removing {
        entities,
        unloaded: ProjectionMap::new(),
        destroyed: 0,
        end: RemovalEnd::Cancelled(finished),
    }
}

/// Moves the work under way on, within what is left of the passage.
fn advance(
    world: &mut World,
    current: UnderWay,
    node: &mut Node<'_>,
) -> Result<Next, ProjectionError> {
    match current {
        UnderWay::Reserving {
            prepared,
            mut reservation,
        } => {
            let reserved = match reservation.reserve(
                world,
                prepared.options.reserve_chunk,
                node.passage.left(),
            ) {
                Ok(reserved) => reserved,
                Err(error) => {
                    reservation.cancel(world)?;
                    return Err(error.into());
                }
            };
            let progress = &mut node.passage.progress;
            progress.reserved = progress.reserved.saturating_add(reserved.entities);
            if !reserved.done {
                return Ok(Next::Stop(Some(UnderWay::Reserving {
                    prepared,
                    reservation,
                })));
            }
            if prepared.plan.is_empty() {
                // Nothing to make: the document is installed, the projection ended.
                let mut finished =
                    ProjectionFinished::begun(prepared.document, prepared.options.mode);
                finished.excluded = prepared.plan.excluded();
                finished.resume = resumes(&prepared.options);
                let report = install(world, prepared, ProjectionMap::new())?;
                node.service.finished(node.track, &finished, &report);
                node.ended();
                return Ok(Next::Go(None));
            }
            let document = prepared.document;
            node.service.fill(
                node.track,
                FillOrder {
                    prepared,
                    handles: reservation.take(),
                },
            );
            Ok(Next::Stop(Some(UnderWay::Waiting {
                document,
                cancelled: false,
                again: None,
            })))
        }
        // A job of the background works: the node waits for its end in the inbox.
        waiting @ UnderWay::Waiting { .. } => Ok(Next::Stop(Some(waiting))),
        UnderWay::Applying {
            mut filled,
            mut finished,
            at_once,
        } => {
            match apply_groups(
                world,
                &mut filled.batch,
                at_once,
                &mut node.passage,
                &mut finished,
            ) {
                Ok(true) => {}
                Ok(false) => {
                    return Ok(Next::Stop(Some(UnderWay::Applying {
                        filled,
                        finished,
                        at_once,
                    })));
                }
                // A fault: what is reserved is given back, what is made taken back out by
                // slices, then the fault said.
                Err(error) => {
                    world.cancel_creation_batch(&mut filled.batch)?;
                    let made = filled
                        .handles
                        .iter()
                        .copied()
                        .filter(|entity| world.contains(*entity))
                        .collect();
                    return Ok(Next::Go(Some(UnderWay::Removing {
                        entities: made,
                        unloaded: ProjectionMap::new(),
                        destroyed: 0,
                        end: RemovalEnd::Failed(finished.document, error),
                    })));
                }
            }
            said_collisions(&finished);
            finished.resume = resumes(&filled.prepared.options);
            let FilledProjection {
                prepared, mut made, ..
            } = *filled;
            // The map was made off the frame; only the rows the world refused, if any, are
            // taken out of it here.
            if finished.identities_refused > 0 {
                let refused: Vec<StableId> = made
                    .entries()
                    .filter(|(_, entity)| !world.contains(*entity))
                    .map(|(id, _)| id)
                    .collect();
                for id in refused {
                    made.remove(id);
                }
            }
            finished.entities = t3dd_base::noise::saturated_u32(made.len());
            let report = install(world, prepared, made)?;
            node.service.finished(node.track, &finished, &report);
            node.ended();
            Ok(Next::Go(None))
        }
        UnderWay::Removing {
            mut entities,
            mut unloaded,
            mut destroyed,
            end,
        } => {
            while let Some(entity) = entities
                .pop()
                .or_else(|| unloaded.pop().map(|(_, entity)| entity))
            {
                // An entity already gone (destroyed by the game) is skipped.
                if world.contains(entity) {
                    world.destroy_now(entity)?;
                    destroyed = destroyed.saturating_add(1);
                    let progress = &mut node.passage.progress;
                    progress.destroyed = progress.destroyed.saturating_add(1);
                }
                if node.passage.spent() && !(entities.is_empty() && unloaded.is_empty()) {
                    return Ok(Next::Stop(Some(UnderWay::Removing {
                        entities,
                        unloaded,
                        destroyed,
                        end,
                    })));
                }
            }
            match end {
                RemovalEnd::Removed(document) => {
                    node.service.removed(node.track, document, destroyed);
                }
                RemovalEnd::Cancelled(finished) => node.service.cancelled(node.track, &finished),
                RemovalEnd::Failed(document, error) => {
                    node.service.failed(node.track, document, error);
                }
            }
            node.ended();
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

/// Installs the projection `prepared` in the state of the world: `made`, its objects whose
/// entity the world holds, as its map; its document when it is edited here. A partial
/// projection (`scene.projection.add`) adds to the map of its document, and its roots are kept
/// as projected on demand only now. What its loading reported.
fn install(
    world: &mut World,
    prepared: Box<PreparedProjection>,
    made: ProjectionMap,
) -> Result<LoadReport, ProjectionError> {
    let PreparedProjection {
        document,
        sources,
        options,
        roots,
        report,
        projected,
        ..
    } = *prepared;
    // The versions the job read are let go first: the map and the objects projected on demand
    // are then held once, and change in place, without a copy.
    drop(projected);
    let mut state = world.resource_mut::<SceneWorld>()?;
    if !roots.is_empty() {
        drop(sources);
        let projected = state
            .find_mut(document)
            .ok_or(ProjectionError::WrongTrack)?;
        Arc::make_mut(&mut projected.map).absorb(made);
        let expanded = Arc::make_mut(&mut projected.expanded);
        for id in roots {
            if !expanded.contains(&id) {
                expanded.push(id);
            }
        }
        return Ok(report);
    }
    let edited = matches!(options.mode, ProjectionMode::Edit);
    state.projected.push(Projected {
        key: document,
        sources: edited.then_some(sources),
        map: Arc::new(made),
        expanded: Arc::new(Vec::new()),
    });
    Ok(report)
}
