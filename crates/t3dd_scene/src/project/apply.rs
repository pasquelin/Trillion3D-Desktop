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
    /// The rows the world refused, for any reason (an identity held, a handle no longer
    /// reserved, a value it cannot hold): none of them is in the map.
    pub refused: u32,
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
            refused: 0,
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

impl RemovalEnd {
    /// The document it ends the work of.
    fn document(&self) -> DocumentKey {
        match self {
            Self::Removed(document) | Self::Failed(document, _) => *document,
            Self::Cancelled(finished) => finished.document,
        }
    }
}

/// What a removal takes out, by slices under the budget of the node: handles to give back to
/// the world, objects of a map with what lies under them, entities, a whole map.
pub(crate) struct Removal {
    /// Handles reserved and never applied, given back one at a time.
    give_back: Vec<EntityHandle>,
    /// Objects of the map of `end`'s document still to take out, each with what lies under it.
    pending: Vec<StableId>,
    /// Entities to destroy; one the world no longer holds is skipped.
    entities: Vec<EntityHandle>,
    /// A map unloaded, emptied as it goes.
    unloaded: ProjectionMap,
    /// The entities destroyed so far.
    destroyed: u32,
    end: RemovalEnd,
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
        mode: ProjectionMode,
        cancelled: bool,
        /// For a partial projection, what it asked: made again when its result comes from a
        /// revision the document has left. `None` while a filling is waited for.
        again: Option<Box<AddRequest>>,
    },
    /// The batch being applied.
    Applying {
        filled: Box<FilledProjection>,
        finished: ProjectionFinished,
        at_once: bool,
    },
    /// The entities of a partial projection being added to the map of its document, by slices.
    Installing {
        prepared: Box<PreparedProjection>,
        made: ProjectionMap,
        next: usize,
        finished: ProjectionFinished,
    },
    /// What a removal takes out.
    Removing(Box<Removal>),
}

impl UnderWay {
    /// The document it works for.
    fn document(&self) -> DocumentKey {
        match self {
            Self::Reserving { prepared, .. } | Self::Installing { prepared, .. } => {
                prepared.document
            }
            Self::Waiting { document, .. } => *document,
            Self::Applying { filled, .. } => filled.prepared.document,
            Self::Removing(removal) => removal.end.document(),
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
            (Self::Removing(_) | Self::Installing { .. }, _) => false,
            (_, TrackWork::Cancel(of)) => *of == document,
            (Self::Waiting { again: None, .. }, TrackWork::Filled(filled)) => {
                filled.prepared.document == document
            }
            (Self::Waiting { again: None, .. }, TrackWork::FillFailed { document: of, .. }) => {
                *of == document
            }
            (Self::Waiting { again: Some(_), .. }, TrackWork::Prepared(prepared)) => {
                prepared.document == document
            }
            (
                Self::Waiting { again: Some(_), .. },
                TrackWork::PrepareFailed { document: of, .. },
            ) => *of == document,
            _ => false,
        }
    }
}

/// Whether the node has work it can do now: a work under way that does not wait, the answer to
/// one that waits, or a work received while nothing is under way. What lowers the flag of the
/// track, and what the conductor asks a service batch for.
pub(crate) fn ready(under_way: Option<&UnderWay>, inbox: &VecDeque<TrackWork>) -> bool {
    match under_way {
        Some(current) if current.waits() => inbox.iter().any(|work| current.answered_by(work)),
        Some(_) => true,
        None => !inbox.is_empty(),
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
/// is left of the batch), destroys by slices what an unloading, a removal or a cancellation
/// takes out. What is left goes to the next passage. A work refused or in fault is said to the
/// host (`SceneService::failed`) and dropped, what it had reserved given back.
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
    node.passage.progress.left = ready(under_way.as_ref(), &inbox);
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

/// The removal of `entities` and the giving back of `give_back`, by slices, then the word
/// `end`. An entity the world no longer holds (a row never applied, its handle given back; one
/// destroyed by the game) is skipped there, under the budget: nothing is walked to sort them.
fn removing(
    give_back: Vec<EntityHandle>,
    entities: Vec<EntityHandle>,
    end: RemovalEnd,
) -> UnderWay {
    UnderWay::Removing(Box::new(Removal {
        give_back,
        entities,
        ..Removal::of(end)
    }))
}

impl Removal {
    /// A removal with nothing to take out yet, that ends with `end`.
    fn of(end: RemovalEnd) -> Self {
        Self {
            give_back: Vec::new(),
            pending: Vec::new(),
            entities: Vec::new(),
            unloaded: ProjectionMap::new(),
            destroyed: 0,
            end,
        }
    }
}

/// A work in fault with nothing made, said at once.
fn failure(document: DocumentKey, error: ProjectionError) -> UnderWay {
    removing(Vec::new(), Vec::new(), RemovalEnd::Failed(document, error))
}

/// The end of a work of `document` in `mode` cancelled.
fn cancelled_end(document: DocumentKey, mode: ProjectionMode) -> RemovalEnd {
    let mut finished = ProjectionFinished::begun(document, mode);
    finished.cancelled = true;
    RemovalEnd::Cancelled(finished)
}

/// The end of a work of `document` in `mode` waiting for the background, whose job ended in
/// `error`: its cancellation, when one came meanwhile.
fn waiting_end(
    (document, mode, cancelled): (DocumentKey, ProjectionMode, bool),
    error: ProjectionError,
) -> RemovalEnd {
    if cancelled {
        cancelled_end(document, mode)
    } else {
        RemovalEnd::Failed(document, error)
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
            let reservation = HandleReservation::new(prepared.plan.len());
            Some(UnderWay::Reserving {
                prepared,
                reservation,
            })
        }
        TrackWork::Filled(filled) => Some(applying(filled)),
        // The end of a job whose work is gone: what it holds is given back.
        TrackWork::FillFailed { document, handles } => Some(removing(
            handles,
            Vec::new(),
            RemovalEnd::Failed(document, ProjectionError::Unfilled),
        )),
        // Nothing under way for them: a cancellation that came after the end, the refusal of a
        // preparation already ended.
        TrackWork::Cancel(_) | TrackWork::PrepareFailed { .. } => None,
        TrackWork::Unload(document) => {
            let mut state = world.resource_mut::<SceneWorld>()?;
            let at = state
                .projected
                .iter()
                .position(|found| found.key == document)
                .ok_or(ProjectionError::WrongTrack)?;
            Some(UnderWay::Removing(Box::new(Removal {
                unloaded: Arc::unwrap_or_clone(state.projected.swap_remove(at).map),
                ..Removal::of(RemovalEnd::Removed(document))
            })))
        }
        TrackWork::Remove {
            document,
            mut objects,
        } => {
            let mut state = world.resource_mut::<SceneWorld>()?;
            let Some(projected) = state
                .find_mut(document)
                .filter(|found| found.sources.is_some())
            else {
                return Err(ProjectionError::WrongTrack);
            };
            // Sorted once: what stays deferred is found without a walk of the objects named.
            objects.sort_unstable();
            objects.dedup();
            // Taken out, they are deferred again: the next resolution leaves them out.
            Arc::make_mut(&mut projected.expanded).retain(|id| objects.binary_search(id).is_err());
            Some(UnderWay::Removing(Box::new(Removal {
                pending: objects,
                ..Removal::of(RemovalEnd::Removed(document))
            })))
        }
        TrackWork::Add(request) => {
            if request.objects.is_empty() {
                return Err(ProjectionError::NothingAsked);
            }
            let document = request.document;
            node.service
                .prepare(node.track, snapshot(world, node.track, &request)?);
            Some(UnderWay::Waiting {
                document,
                mode: ProjectionMode::Edit,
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
            if !cancelled {
                return Ok(Some(applying(filled)));
            }
            let end = cancelled_end(filled.prepared.document, filled.prepared.options.mode);
            let handles = core::mem::take(&mut filled.handles);
            world.cancel_creation_batch(&mut filled.batch)?;
            Ok(Some(removing(Vec::new(), handles, end)))
        }
        (
            UnderWay::Waiting {
                document,
                mode,
                cancelled,
                ..
            },
            TrackWork::FillFailed { handles, .. },
        ) => Ok(Some(removing(
            handles,
            Vec::new(),
            waiting_end((document, mode, cancelled), ProjectionError::Unfilled),
        ))),
        (
            UnderWay::Waiting {
                document,
                mode,
                cancelled,
                ..
            },
            TrackWork::PrepareFailed { error, .. },
        ) => Ok(Some(removing(
            Vec::new(),
            Vec::new(),
            waiting_end(
                (document, mode, cancelled),
                error.unwrap_or(ProjectionError::Stopped),
            ),
        ))),
        (
            UnderWay::Waiting {
                document,
                mode,
                cancelled,
                again,
            },
            TrackWork::Prepared(prepared),
        ) => {
            if cancelled {
                return Ok(Some(removing(
                    Vec::new(),
                    Vec::new(),
                    cancelled_end(document, mode),
                )));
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
                    mode,
                    cancelled: false,
                    again: Some(request),
                }));
            }
            start(world, TrackWork::Prepared(prepared), node)
        }
        (
            UnderWay::Waiting {
                document,
                mode,
                again,
                ..
            },
            _,
        ) if cancel => Ok(Some(UnderWay::Waiting {
            document,
            mode,
            cancelled: true,
            again,
        })),
        (
            UnderWay::Reserving {
                prepared,
                mut reservation,
            },
            _,
        ) if cancel => Ok(Some(removing(
            reservation.take(),
            Vec::new(),
            cancelled_end(prepared.document, prepared.options.mode),
        ))),
        (UnderWay::Applying { mut filled, .. }, _) if cancel => {
            // What was made is taken back out; nothing was installed yet. The handles are
            // taken first: a fault of the world below leaves them to the removal all the same.
            let end = cancelled_end(filled.prepared.document, filled.prepared.options.mode);
            let handles = core::mem::take(&mut filled.handles);
            give_back_batch(world, &mut filled.batch);
            Ok(Some(removing(Vec::new(), handles, end)))
        }
        // Any other pairing: the work under way stays.
        (current, _) => Ok(Some(current)),
    }
}

/// Gives back to the world the handles of `batch` never applied, whole (the creation batch of
/// the world has no giving back by slices: amendment 27 point 10). A fault is said, never
/// stops the removal that follows.
fn give_back_batch(world: &mut World, batch: &mut CreationBatch) {
    if let Err(error) = world.cancel_creation_batch(batch) {
        t3dd_journal::journal!(
            error,
            "scene",
            "{}: the handles of a batch of the scene could not be given back",
            t3dd_base::HasErrorCode::code(&error)
        );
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
                // A fault: what was reserved is given back by slices, then the fault said.
                Err(error) => {
                    return Ok(Next::Go(Some(removing(
                        reservation.take(),
                        Vec::new(),
                        RemovalEnd::Failed(prepared.document, error.into()),
                    ))));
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
                return install(world, prepared, ProjectionMap::new(), finished, node);
            }
            let document = prepared.document;
            let mode = prepared.options.mode;
            node.service.fill(
                node.track,
                FillOrder {
                    prepared,
                    handles: reservation.take(),
                },
            );
            Ok(Next::Stop(Some(UnderWay::Waiting {
                document,
                mode,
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
                // A fault: the handles taken first, what is reserved given back, what is made
                // taken back out by slices, then the fault said.
                Err(error) => {
                    let handles = core::mem::take(&mut filled.handles);
                    give_back_batch(world, &mut filled.batch);
                    return Ok(Next::Go(Some(removing(
                        Vec::new(),
                        handles,
                        RemovalEnd::Failed(finished.document, error),
                    ))));
                }
            }
            said_collisions(&finished);
            finished.resume = resumes(&filled.prepared.options);
            let FilledProjection { prepared, made, .. } = *filled;
            install(world, prepared, made, finished, node)
        }
        UnderWay::Installing {
            prepared,
            made,
            next,
            finished,
        } => install_slices(world, (prepared, made, next), finished, node),
        UnderWay::Removing(mut removal) => {
            if remove_slices(world, &mut removal, &mut node.passage)? {
                return Ok(Next::Stop(Some(UnderWay::Removing(removal))));
            }
            let Removal { destroyed, end, .. } = *removal;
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

/// Moves a removal on under the budget of the passage, one handle, object or entity at a
/// time: the handles given back, then the objects of the map with what lies under them, then
/// the entities, then the map unloaded. Whether work is left.
fn remove_slices(
    world: &mut World,
    removal: &mut Removal,
    passage: &mut Passage,
) -> Result<bool, ProjectionError> {
    let document = removal.end.document();
    loop {
        let entity = if let Some(handle) = removal.give_back.pop() {
            world.cancel_reserved(&[handle])?;
            None
        } else if let Some(id) = removal.pending.pop() {
            let mut state = world.resource_mut::<SceneWorld>()?;
            state.find_mut(document).and_then(|projected| {
                Arc::make_mut(&mut projected.map).take(id, &mut removal.pending)
            })
        } else if let Some(entity) = removal.entities.pop() {
            Some(entity)
        } else if let Some((_, entity)) = removal.unloaded.pop() {
            Some(entity)
        } else {
            return Ok(false);
        };
        // An entity already gone (destroyed by the game, a row never applied) is skipped.
        if let Some(entity) = entity
            && world.contains(entity)
        {
            world.destroy_now(entity)?;
            removal.destroyed = removal.destroyed.saturating_add(1);
            passage.progress.destroyed = passage.progress.destroyed.saturating_add(1);
        }
        if passage.spent() {
            let left = !(removal.give_back.is_empty()
                && removal.pending.is_empty()
                && removal.entities.is_empty()
                && removal.unloaded.is_empty());
            if left {
                return Ok(true);
            }
        }
    }
}

/// Applies whole groups of `batch`, origin `Service { owner: "scene" }`, until it is done or,
/// unless `at_once`, until the passage is spent: at least one call, which the world bounds by
/// its own budget. Whether the batch is done. Every row the world refuses is counted
/// (`ProjectionFinished::refused`).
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
        finished.refused = finished
            .refused
            .saturating_add(progress.identities_refused)
            .saturating_add(progress.handles_refused)
            .saturating_add(progress.values_refused);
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

/// Installs the projection `prepared` in the state of the world: `made`, the map made off the
/// frame, less the rows the world refused, if it refused any (`finished.refused`). A whole
/// projection takes `made` as its map, its document when it is edited here, at once. A partial
/// projection (`scene.projection.add`) adds `made` to the map of its document by slices
/// (`install_slices`), and keeps its roots as projected on demand only then.
fn install(
    world: &mut World,
    prepared: Box<PreparedProjection>,
    mut made: ProjectionMap,
    mut finished: ProjectionFinished,
    node: &mut Node<'_>,
) -> Result<Next, ProjectionError> {
    if !prepared.roots.is_empty() {
        return install_slices(world, (prepared, made, 0), finished, node);
    }
    if finished.refused > 0 {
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
    let PreparedProjection {
        document,
        sources,
        options,
        report,
        ..
    } = *prepared;
    let edited = matches!(options.mode, ProjectionMode::Edit);
    world
        .resource_mut::<SceneWorld>()?
        .projected
        .push(Projected {
            key: document,
            sources: edited.then_some(sources),
            map: Arc::new(made),
            expanded: Arc::new(Vec::new()),
        });
    node.service.finished(node.track, &finished, &report);
    node.ended();
    Ok(Next::Go(None))
}

/// Adds the entries of `made` from `next` to the map of the document of `prepared`, one at a
/// time under the budget, parents first so that each is linked under its parent; a row the
/// world refused is left out. The versions the job read are let go first: the map is then held
/// once, and changes in place.
fn install_slices(
    world: &mut World,
    (mut prepared, made, mut next): (Box<PreparedProjection>, ProjectionMap, usize),
    mut finished: ProjectionFinished,
    node: &mut Node<'_>,
) -> Result<Next, ProjectionError> {
    prepared.projected = None;
    let refused = finished.refused > 0;
    while let Some((id, entity, parent)) = made.entry_at(next) {
        next += 1;
        // A row the world refused holds no entity: left out, looked at only when there is one.
        if !refused || world.contains(entity) {
            let mut state = world.resource_mut::<SceneWorld>()?;
            let projected = state
                .find_mut(prepared.document)
                .ok_or(ProjectionError::WrongTrack)?;
            Arc::make_mut(&mut projected.map).insert(id, entity, parent);
            finished.entities = finished.entities.saturating_add(1);
        }
        if node.passage.spent() && next < made.len() {
            return Ok(Next::Stop(Some(UnderWay::Installing {
                prepared,
                made,
                next,
                finished,
            })));
        }
    }
    let mut state = world.resource_mut::<SceneWorld>()?;
    let projected = state
        .find_mut(prepared.document)
        .ok_or(ProjectionError::WrongTrack)?;
    let expanded = Arc::make_mut(&mut projected.expanded);
    for &id in &prepared.roots {
        if let Err(at) = expanded.binary_search(&id) {
            expanded.insert(at, id);
        }
    }
    drop(state);
    node.service
        .finished(node.track, &finished, &prepared.report);
    node.ended();
    Ok(Next::Go(None))
}
