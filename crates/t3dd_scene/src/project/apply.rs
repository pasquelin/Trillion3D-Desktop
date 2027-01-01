//! The work of the scene node of a track's service batch (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.11,
//! §3.12, steps 7 and 9): handles reserved in slices for a projection prepared, its batch
//! sent off the frame to be filled, then applied group by group under the budget of the node,
//! with the origin `Service { owner: "scene" }` (a rollback never goes back before it); a
//! projection cancelled taken back out; a document unloaded, its entities destroyed by slices;
//! a partial projection asked, a snapshot sent off the frame. Nothing done at the node walks
//! the document: the map of a projection is made off the frame, and a removal follows the
//! hierarchy of the world from the objects named. Each work ends by a word to the host: done,
//! cancelled, failed or removed. Everything per track lives in its world: two tracks' batches
//! never share a state.

use std::sync::Arc;

use t3dd_base::{ModuleName, NanoDuration, StableId, ThreadStopwatch, TickIndex, TrackId};
use t3dd_ecs::spatial::ChildPlace;
use t3dd_ecs::{BatchOrigin, CreationBatch, EcsError, EntityHandle, World};
use t3dd_frame::clock::SimClock;

use crate::document::DocumentKey;
use crate::load::{LoadReport, LoadRequest};
use crate::project::error::{ProjectionError, codes};
use crate::project::expanded::{Compaction, Merge};
use crate::project::feed::{FillOrder, HandleFeed};
use crate::project::map::{ProjectionMap, Taking};
use crate::project::partial::{AddRequest, revision_of, snapshot};
use crate::project::reserve::HandleReservation;
use crate::project::resource::{
    FilledProjection, Inbox, PreparedProjection, Projected, ProjectionMode, ProjectionOptions,
    SCENE_MODULE, SceneWorld, TrackWork, WorkNumber,
};
use crate::project::slices::SliceRecord;
use crate::settings::{Resume, Reveal};

/// Fixed (format): the owner the batches of the scene are applied under: the module `scene`,
/// as the directory of the modules knows it.
pub const SCENE_OWNER: ModuleName = ModuleName(SCENE_MODULE);

/// What the scene asks of its host for the work of its node: the jobs of the background it
/// starts, and the word of each work ended. Given by the module (lot scene-L7), which wires
/// them to the jobs of the scheduler, to the internal continuations of the commands and to
/// their answers.
pub trait SceneService: Send + Sync {
    /// Starts off the frame the filling of `order` for the track `track` (`FillJob`), or starts
    /// it again once the handles it waited for are reserved (`FillStep::Parked`): its end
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

/// Handles reserved and never applied, to give back to the world by slices.
#[derive(Default)]
pub(crate) struct GiveBack {
    handles: Vec<EntityHandle>,
    /// A batch given up: the handles of its rows never applied, which it holds.
    batch: Option<Box<CreationBatch>>,
    /// The slice they go back by (`scene.load.reserve_chunk` of their projection); without
    /// handles, nothing reads it.
    slice: u32,
}

impl GiveBack {
    /// `handles`, given back by slices of `slice`.
    fn of(handles: Vec<EntityHandle>, slice: u32) -> Self {
        Self {
            handles,
            batch: None,
            slice,
        }
    }

    /// The handles of `batch` never applied, given back by slices of `slice`.
    fn of_batch(batch: CreationBatch, slice: u32) -> Self {
        Self {
            handles: Vec::new(),
            batch: Some(Box::new(batch)),
            slice,
        }
    }
}

/// What a removal takes out, by slices under the budget of the node: handles to give back to
/// the world, objects of a map with what lies under them, entities, a whole map.
pub(crate) struct Removal {
    /// Handles reserved and never applied.
    give_back: GiveBack,
    /// Objects of the map of `end`'s document still to take out, with what lies under them.
    pending: Vec<Taking>,
    /// The objects named by a removal, and those taken out under them that were projected on
    /// demand: deferred again once the map is done, sorted then.
    unexpanded: Vec<StableId>,
    /// Where their taking out of the objects projected on demand stands, once begun.
    deferring: Option<Compaction>,
    /// Entities to destroy; one the world no longer holds is skipped.
    entities: Vec<EntityHandle>,
    /// A map unloaded, emptied as it goes.
    unloaded: ProjectionMap,
    /// The entities destroyed so far.
    destroyed: u32,
    /// Whether a fault of the world giving back handles was written for this removal: once is
    /// enough.
    give_back_fault_said: bool,
    /// Whether a fault of the world destroying entities was written for this removal.
    destroy_fault_said: bool,
    end: RemovalEnd,
}

impl Removal {
    /// A removal with nothing to take out yet, that ends with `end`.
    fn of(end: RemovalEnd) -> Self {
        Self {
            give_back: GiveBack::default(),
            pending: Vec::new(),
            unexpanded: Vec::new(),
            deferring: None,
            entities: Vec::new(),
            unloaded: ProjectionMap::new(),
            destroyed: 0,
            give_back_fault_said: false,
            destroy_fault_said: false,
            end,
        }
    }

    /// Whether nothing is left to take out.
    fn is_done(&self) -> bool {
        self.give_back.handles.is_empty()
            && self.give_back.batch.is_none()
            && self.pending.is_empty()
            && self.unexpanded.is_empty()
            && self.entities.is_empty()
            && self.unloaded.is_drained()
    }
}

/// Where the installation of a projection stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InstallStage {
    /// The rows the world refused marked in the map made, from `next` up: kept in their place,
    /// without an entity.
    Marking { next: usize },
    /// The entries of the map made added to the map of the document, from `next` up: a partial
    /// projection.
    Adding { next: usize },
    /// Its roots that the world holds merged into the objects projected on demand.
    Merging(Merge),
    /// The objects under the marks brought back to life linked to their new entity: the mark
    /// at `next` of the list, from its child `child` (`None`: the first it had when it came
    /// back to life).
    Relinking {
        next: usize,
        child: Option<StableId>,
    },
}

/// One step of a linking: the new entity of a mark brought back to life, the entity of a child
/// of it when it lives, and the child after it.
type RelinkStep = (EntityHandle, Option<EntityHandle>, Option<StableId>);

/// An installation under way.
pub(crate) struct Installation {
    prepared: Box<PreparedProjection>,
    /// Whether the projection is partial (objects of a document already here), decided once,
    /// before its roots are taken.
    partial: bool,
    made: ProjectionMap,
    stage: InstallStage,
    /// The marks of the map of the document this projection brought back to life, each with
    /// the first of the objects that were under it then: those to link to its new entity.
    revived: Vec<(StableId, StableId)>,
    /// Whether a fault of the world linking them was written: once per installation.
    relink_fault_said: bool,
    finished: ProjectionFinished,
}

/// What the node knows of a projection its filling has.
pub(crate) struct Filling {
    document: DocumentKey,
    mode: ProjectionMode,
    /// The slice its handles are reserved and given back by.
    slice: u32,
    feed: Arc<HandleFeed>,
}

impl Filling {
    fn of(prepared: &PreparedProjection) -> Self {
        Self {
            document: prepared.document,
            mode: prepared.options.mode,
            slice: prepared.options.reserve_chunk,
            feed: Arc::clone(prepared.plan.feed()),
        }
    }
}

impl Drop for Filling {
    /// The world gone with the work under way, its filling ends, parked or not.
    fn drop(&mut self) {
        self.feed.close();
    }
}

/// A filling whose end the node waits for.
pub(crate) struct WaitedFilling {
    filling: Filling,
    /// The handles reserved for it, given back when it ends without its batch.
    handles: Vec<EntityHandle>,
    /// The fault the world refused the rest of the handles with: what its end says.
    fault: Option<ProjectionError>,
}

/// The work under way at the node, with the number it was deposited under.
pub(crate) type Current = Option<(WorkNumber, UnderWay)>;

/// The work under way at the node.
pub(crate) enum UnderWay {
    /// Handles being reserved.
    Reserving {
        /// The projection, until its first handles are reserved: its filling has it then.
        prepared: Option<Box<PreparedProjection>>,
        reservation: HandleReservation,
        filling: Filling,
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
        /// While a filling is waited for, what the node keeps of it.
        filling: Option<WaitedFilling>,
    },
    /// The batch being applied.
    Applying {
        filled: Box<FilledProjection>,
        finished: ProjectionFinished,
        at_once: bool,
    },
    /// A projection applied being installed, by slices.
    Installing(Box<Installation>),
    /// What a removal takes out.
    Removing(Box<Removal>),
}

impl UnderWay {
    /// The document it works for.
    fn document(&self) -> DocumentKey {
        match self {
            Self::Reserving { filling, .. } => filling.document,
            Self::Installing(install) => install.prepared.document,
            Self::Waiting { document, .. } => *document,
            Self::Applying { filled, .. } => filled.prepared.document,
            Self::Removing(removal) => removal.end.document(),
        }
    }

    /// Whether it waits for a job of the background, the node having nothing to do for it.
    pub(crate) fn waits(&self) -> bool {
        matches!(self, Self::Waiting { .. })
    }

    /// Whether `work` answers it, `number` the number it was deposited under: the end of the
    /// job it waits for, or its cancellation, which names that number. Only a partial
    /// projection answers a partial projection asked: a whole projection of the same document
    /// is another work, which waits its turn.
    fn answered_by(&self, number: WorkNumber, work: &TrackWork) -> bool {
        let document = self.document();
        match (self, work) {
            (Self::Removing(_) | Self::Installing(_), _) => false,
            (_, TrackWork::Cancel(of)) => *of == number,
            (Self::Waiting { again: None, .. }, TrackWork::Filled(filled)) => {
                filled.prepared.document == document
            }
            (
                Self::Waiting { again: None, .. } | Self::Reserving { prepared: None, .. },
                TrackWork::FillFailed { document: of },
            ) => *of == document,
            (Self::Waiting { again: Some(_), .. }, TrackWork::Prepared(prepared)) => {
                prepared.document == document && !prepared.roots.is_empty()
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
pub(crate) fn ready(under_way: Option<&(WorkNumber, UnderWay)>, inbox: &Inbox) -> bool {
    match under_way {
        Some((number, current)) if current.waits() => inbox
            .iter()
            .any(|(_, work)| current.answered_by(*number, work)),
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
    let progress = node.passage.progress;
    // A world no loop drives has no step: its slices are all before the first.
    let tick = world
        .resource::<SimClock>()
        .map_or(TickIndex(0), |clock| clock.tick);
    let mut state = world.resource_mut::<SceneWorld>()?;
    // Nothing was deposited meanwhile, the world being held here: what is left goes back
    // whole.
    state.inbox = inbox;
    state.under_way = under_way;
    if progress.work() > 0
        && let Some(slices) = &mut state.slices
    {
        slices.push(SliceRecord {
            tick,
            reserved: progress.reserved,
            groups: progress.groups,
            destroyed: progress.destroyed,
            finished: progress.finished,
        });
    }
    Ok(progress)
}

/// The loop of a passage: the work received begun in its order, the work under way moved on,
/// until the budget is spent or the node waits for the background.
fn run(world: &mut World, (inbox, under_way): (&mut Inbox, &mut Current), node: &mut Node<'_>) {
    loop {
        let Some((number, current)) = under_way.take() else {
            let Some((number, work)) = inbox.take(0) else {
                return;
            };
            // Cancelled before it began: said, nothing launched.
            if let Some(finished) = cancelled_before_start(inbox, number, &work) {
                node.service.cancelled(node.track, &finished);
                node.ended();
                if node.passage.spent() {
                    return;
                }
                continue;
            }
            let document = work.document();
            match start(world, work, node) {
                Ok(next) => *under_way = next.map(|next| (number, next)),
                Err(error) => {
                    // Only a cancellation names no document, and it is never refused.
                    if let Some(document) = document {
                        node.service.failed(node.track, document, error);
                    }
                    node.ended();
                }
            }
            continue;
        };
        // A cancellation, or the end of the job of the background, of the work under way.
        if let Some(at) = inbox.position(|(_, work)| current.answered_by(number, work))
            && let Some((_, work)) = inbox.take(at)
        {
            let document = current.document();
            *under_way = answer(world, current, work, node)
                .unwrap_or_else(|error| Some(failure(document, error)))
                .map(|next| (number, next));
            continue;
        }
        let document = current.document();
        match advance(world, current, node) {
            Ok(Next::Go(next)) => *under_way = next.map(|next| (number, next)),
            Ok(Next::Stop(next)) => {
                *under_way = next.map(|next| (number, next));
                return;
            }
            Err(error) => *under_way = Some((number, failure(document, error))),
        }
        if node.passage.spent() {
            return;
        }
    }
}

/// The removal of `entities` and the giving back of `give_back` by its slices, then the
/// word `end`. An entity the world no longer holds (a row never applied, its handle given back;
/// one destroyed by the game) is skipped there, under the budget: nothing is walked to sort
/// them.
fn removing(give_back: GiveBack, entities: Vec<EntityHandle>, end: RemovalEnd) -> UnderWay {
    UnderWay::Removing(Box::new(Removal {
        give_back,
        entities,
        ..Removal::of(end)
    }))
}

/// The end of `work`, deposited under `number`, when its cancellation already waits in the
/// inbox: a projection prepared, or a partial projection asked, is then not begun — no
/// reservation, no job of the background — and the cancellation is taken out.
fn cancelled_before_start(
    inbox: &mut Inbox,
    number: WorkNumber,
    work: &TrackWork,
) -> Option<ProjectionFinished> {
    let (document, mode) = match work {
        TrackWork::Add(request) => (request.document, request.options.mode),
        TrackWork::Prepared(prepared) => (prepared.document, prepared.options.mode),
        _ => return None,
    };
    if !inbox.has_cancels() {
        return None;
    }
    let at =
        inbox.position(|(_, waiting)| matches!(waiting, TrackWork::Cancel(of) if *of == number))?;
    inbox.take(at);
    Some(cancelled_finished(document, mode))
}

/// A work in fault with nothing made, said at once.
fn failure(document: DocumentKey, error: ProjectionError) -> UnderWay {
    removing(
        GiveBack::default(),
        Vec::new(),
        RemovalEnd::Failed(document, error),
    )
}

/// The end of a work of `document` in `mode` cancelled.
fn cancelled_end(document: DocumentKey, mode: ProjectionMode) -> RemovalEnd {
    RemovalEnd::Cancelled(cancelled_finished(document, mode))
}

/// What a work of `document` in `mode` cancelled says.
fn cancelled_finished(document: DocumentKey, mode: ProjectionMode) -> ProjectionFinished {
    let mut finished = ProjectionFinished::begun(document, mode);
    finished.cancelled = true;
    finished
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
                filling: Filling::of(&prepared),
                prepared: Some(prepared),
                reservation,
            })
        }
        TrackWork::Filled(filled) => Some(applying(filled)),
        // The end of a job whose work is gone: nothing is reserved for it any more.
        TrackWork::FillFailed { document } => Some(failure(document, ProjectionError::Unfilled)),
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
                unloaded: taken_alone(state.projected.swap_remove(at).map),
                ..Removal::of(RemovalEnd::Removed(document))
            })))
        }
        TrackWork::Remove { document, objects } => {
            let state = world.resource::<SceneWorld>()?;
            if state
                .find(document)
                .is_none_or(|found| found.sources.is_none())
            {
                return Err(ProjectionError::WrongTrack);
            }
            // The objects named are deferred again whatever the map holds of them: one never
            // made, or refused, does not stay projected on demand.
            Some(UnderWay::Removing(Box::new(Removal {
                pending: objects
                    .iter()
                    .map(|&id| Taking { id, under: false })
                    .collect(),
                unexpanded: objects,
                ..Removal::of(RemovalEnd::Removed(document))
            })))
        }
        TrackWork::Add(request) => {
            if request.objects.is_empty() {
                return Err(ProjectionError::NothingAsked);
            }
            let document = request.document;
            let mode = request.options.mode;
            node.service
                .prepare(node.track, snapshot(world, node.track, &request)?);
            Some(UnderWay::Waiting {
                document,
                mode,
                cancelled: false,
                again: Some(request),
                filling: None,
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
            crate::CHANNEL,
            code = codes::REVEAL_DOWNGRADED,
            "at_once asked for a track that plays: the document is shown group by group"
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
        (UnderWay::Waiting { cancelled, .. }, TrackWork::Filled(filled)) => {
            if !cancelled {
                return Ok(Some(applying(filled)));
            }
            // Nothing of it was applied: its handles go back with its batch.
            let FilledProjection {
                prepared, batch, ..
            } = *filled;
            Ok(Some(removing(
                GiveBack::of_batch(batch, prepared.options.reserve_chunk),
                Vec::new(),
                cancelled_end(prepared.document, prepared.options.mode),
            )))
        }
        (
            UnderWay::Waiting {
                document,
                mode,
                cancelled,
                filling,
                ..
            },
            TrackWork::FillFailed { .. },
        ) => {
            let (give_back, fault) = match filling {
                Some(WaitedFilling {
                    filling,
                    handles,
                    fault,
                }) => (GiveBack::of(handles, filling.slice), fault),
                None => (GiveBack::default(), None),
            };
            Ok(Some(removing(
                give_back,
                Vec::new(),
                waiting_end(
                    (document, mode, cancelled),
                    fault.unwrap_or(ProjectionError::Unfilled),
                ),
            )))
        }
        // The filling ended before every handle was reserved.
        (
            UnderWay::Reserving {
                mut reservation,
                filling,
                ..
            },
            TrackWork::FillFailed { .. },
        ) => Ok(Some(removing(
            GiveBack::of(reservation.take(), filling.slice),
            Vec::new(),
            RemovalEnd::Failed(filling.document, ProjectionError::Unfilled),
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
            GiveBack::default(),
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
                ..
            },
            TrackWork::Prepared(prepared),
        ) => {
            if cancelled {
                return Ok(Some(removing(
                    GiveBack::default(),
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
                    filling: None,
                }));
            }
            start(world, TrackWork::Prepared(prepared), node)
        }
        (
            UnderWay::Waiting {
                document,
                mode,
                again,
                filling,
                ..
            },
            _,
        ) if cancel => {
            // Its filling stops at its next object: nothing of it is used.
            if let Some(waited) = &filling {
                waited.filling.feed.close();
            }
            Ok(Some(UnderWay::Waiting {
                document,
                mode,
                cancelled: true,
                again,
                filling,
            }))
        }
        (
            UnderWay::Reserving {
                prepared,
                reservation,
                filling,
            },
            _,
        ) if cancel => Ok(Some(reservation_stopped(
            prepared.is_none(),
            reservation,
            filling,
            None,
        ))),
        (UnderWay::Applying { filled, .. }, _) if cancel => {
            // What was made is taken back out; nothing was installed yet.
            let end = cancelled_end(filled.prepared.document, filled.prepared.options.mode);
            Ok(Some(taking_back(*filled, end)))
        }
        // Any other pairing: the work under way stays.
        (current, _) => Ok(Some(current)),
    }
}

/// The work under way once a reservation stops before its end: cancelled, or refused by the world
/// with `fault`. The handles are given back at once when no job reads them (its filling not
/// `begun`, or parked), otherwise when the job said its end, which comes soon.
fn reservation_stopped(
    begun: bool,
    mut reservation: HandleReservation,
    filling: Filling,
    fault: Option<ProjectionError>,
) -> UnderWay {
    let handles = reservation.take();
    let (document, mode) = (filling.document, filling.mode);
    let cancelled = fault.is_none();
    if begun && !filling.feed.close() {
        return UnderWay::Waiting {
            document,
            mode,
            cancelled,
            again: None,
            filling: Some(WaitedFilling {
                filling,
                handles,
                fault,
            }),
        };
    }
    let end = match fault {
        Some(error) => RemovalEnd::Failed(document, error),
        None => cancelled_end(document, mode),
    };
    removing(GiveBack::of(handles, filling.slice), Vec::new(), end)
}

/// The removal of what the projection `filled` applied, which ends with `end`: the handles of
/// its rows never applied given back with its batch, then its entities destroyed, both by
/// slices: the world gives back only the handles still reserved, and destroys only those that
/// live.
fn taking_back(filled: FilledProjection, end: RemovalEnd) -> UnderWay {
    let FilledProjection {
        prepared,
        handles,
        batch,
        ..
    } = filled;
    removing(
        GiveBack::of_batch(batch, prepared.options.reserve_chunk),
        handles,
        end,
    )
}

/// The version `shared` of the state of the module, to change in place. No job holds it then:
/// one work at a time at the node, and a job lets its versions go before its word — checked in
/// the builds with assertions; were one to hold it still, it would be copied, never shared
/// changed.
fn alone<T: Clone>(shared: &mut Arc<T>) -> &mut T {
    assert_alone(shared);
    Arc::make_mut(shared)
}

/// The version `shared` of the state of the module, taken whole (`alone`).
fn taken_alone<T: Clone>(shared: Arc<T>) -> T {
    assert_alone(&shared);
    Arc::unwrap_or_clone(shared)
}

/// Checks, in the builds with assertions, that no job holds the version `shared` still.
fn assert_alone<T>(shared: &Arc<T>) {
    debug_assert_eq!(
        Arc::strong_count(shared),
        1,
        "a version of the scene still shared"
    );
}

/// Takes `step` until it says it is done, or the budget of the passage is spent: whether it is
/// done.
fn by_steps(passage: &Passage, mut step: impl FnMut() -> bool) -> bool {
    loop {
        if step() {
            return true;
        }
        if passage.spent() {
            return false;
        }
    }
}

/// Writes a fault of the world met by a removal, once per removal (`said`): the next ones are
/// the same story.
fn said_once(said: &mut bool, error: &EcsError, what: &str) {
    if !*said {
        *said = true;
        said_fault(error, what);
    }
}

/// Writes a fault of the world met while the scene takes something out: the work goes on.
fn said_fault(error: &t3dd_ecs::EcsError, what: &str) {
    t3dd_journal::journal!(
        error,
        crate::CHANNEL,
        t3dd_journal::joined_text!("{}", t3dd_journal::CODE_SEPARATOR, "{}"),
        t3dd_base::HasErrorCode::code(error),
        what
    );
}

/// Moves the work under way on, within what is left of the passage.
fn advance(
    world: &mut World,
    current: UnderWay,
    node: &mut Node<'_>,
) -> Result<Next, ProjectionError> {
    match current {
        UnderWay::Reserving {
            mut prepared,
            mut reservation,
            filling,
        } => loop {
            // One slice, then its handles given to the filling, one slice behind.
            let reserved = match reservation.reserve(world, filling.slice, NanoDuration(0)) {
                Ok(reserved) => reserved,
                // A fault: what was reserved is given back by slices, then the fault said.
                Err(error) => {
                    return Ok(Next::Go(Some(reservation_stopped(
                        prepared.is_none(),
                        reservation,
                        filling,
                        Some(error.into()),
                    ))));
                }
            };
            let progress = &mut node.passage.progress;
            progress.reserved = progress.reserved.saturating_add(reserved.entities);
            if let Some(prepared) = prepared.take_if(|prepared| prepared.plan.is_empty()) {
                // Nothing to make: the document is installed, the projection ended.
                let mut finished = ProjectionFinished::begun(filling.document, filling.mode);
                finished.excluded = prepared.plan.excluded();
                finished.resume = resumes(&prepared.options);
                return install(world, (prepared, ProjectionMap::new()), finished, node);
            }
            let waited = filling.feed.publish(reservation.reserved());
            if let Some(order) = prepared.take().map(FillOrder::new).or(waited) {
                node.service.fill(node.track, order);
            }
            if reserved.done {
                return Ok(Next::Stop(Some(UnderWay::Waiting {
                    document: filling.document,
                    mode: filling.mode,
                    cancelled: false,
                    again: None,
                    filling: Some(WaitedFilling {
                        filling,
                        handles: reservation.take(),
                        fault: None,
                    }),
                })));
            }
            if node.passage.spent() {
                return Ok(Next::Stop(Some(UnderWay::Reserving {
                    prepared,
                    reservation,
                    filling,
                })));
            }
        },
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
                // A fault: what is reserved given back, what is made taken back out by slices,
                // then the fault said.
                Err(error) => {
                    let end = RemovalEnd::Failed(finished.document, error);
                    return Ok(Next::Go(Some(taking_back(*filled, end))));
                }
            }
            said_collisions(&finished);
            finished.resume = resumes(&filled.prepared.options);
            let FilledProjection { prepared, made, .. } = *filled;
            install(world, (prepared, made), finished, node)
        }
        UnderWay::Installing(install) => install_slices(world, *install, node),
        UnderWay::Removing(mut removal) => {
            remove_slices(world, &mut removal, &mut node.passage)?;
            if !removal.is_done() {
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

/// Moves a removal on under the budget of the passage: the handles given back by slices, then
/// the objects of the map taken out — the document found once, each object a constant step —
/// then the entities destroyed one at a time, then the map unloaded. A fault of the world is
/// said and the removal goes on: nothing of it is lost.
fn remove_slices(
    world: &mut World,
    removal: &mut Removal,
    passage: &mut Passage,
) -> Result<(), ProjectionError> {
    const NOT_GIVEN_BACK: &str = "handles of the scene could not be given back";
    let (give_back, said) = (&mut removal.give_back, &mut removal.give_back_fault_said);
    while let Some(batch) = &mut give_back.batch {
        match world.cancel_creation_batch_slice(batch, give_back.slice) {
            Ok(slice) => {
                if slice.done {
                    give_back.batch = None;
                }
            }
            Err(error) => {
                said_once(said, &error, NOT_GIVEN_BACK);
                // Held elsewhere: tried again at the next passage. A handle's own fault: that
                // handle has left the batch, the next slice goes on.
                if error == EcsError::Busy {
                    return Ok(());
                }
            }
        }
        if passage.spent() {
            return Ok(());
        }
    }
    while !give_back.handles.is_empty() {
        let keep = give_back
            .handles
            .len()
            .saturating_sub(give_back.slice.max(1) as usize);
        let slice = give_back.handles.get(keep..).unwrap_or_default();
        if let Err(error) = world.cancel_reserved(slice) {
            said_once(said, &error, NOT_GIVEN_BACK);
            // The table of the entities held elsewhere: the slice is kept, and tried again at
            // the next passage (a handle already given back is no longer reserved, and is
            // skipped then).
            if error == EcsError::Busy {
                return Ok(());
            }
            // A handle's own fault: the rest of the slice is given back one handle at a time.
            for handle in slice.chunks(1) {
                match world.cancel_reserved(handle) {
                    Ok(_) => {}
                    Err(EcsError::Busy) => return Ok(()),
                    Err(again) => said_once(said, &again, NOT_GIVEN_BACK),
                }
            }
        }
        give_back.handles.truncate(keep);
        if passage.spent() {
            return Ok(());
        }
    }
    if !removal.pending.is_empty() {
        let document = removal.end.document();
        let mut state = world.resource_mut::<SceneWorld>()?;
        match state.find_mut(document) {
            Some(projected) => {
                let map = alone(&mut projected.map);
                while let Some(taking) = removal.pending.pop() {
                    if let Some(entity) = map.take(taking, &mut removal.pending) {
                        removal.entities.push(entity);
                        // An object named is already among those deferred again.
                        if taking.under && projected.expanded.binary_search(&taking.id).is_ok() {
                            removal.unexpanded.push(taking.id);
                        }
                    }
                    if passage.spent() {
                        break;
                    }
                }
            }
            None => removal.pending.clear(),
        }
    }
    // The objects named, and those taken out that were projected on demand, deferred again:
    // the next resolution leaves them out unless asked. Sorted once — as many as the removal
    // took —, then taken out of the list by steps.
    if removal.pending.is_empty() && !removal.unexpanded.is_empty() {
        if removal.deferring.is_none() {
            removal.unexpanded.sort_unstable();
            removal.unexpanded.dedup();
        }
        let done = {
            // Cannot fail once the removal has begun: the state of the scene was found when it
            // began, and only this node, one work at a time, takes it away.
            let mut state = world.resource_mut::<SceneWorld>()?;
            match state.find_mut(removal.end.document()) {
                None => true,
                Some(projected) => {
                    let list = alone(&mut projected.expanded);
                    let compaction = removal
                        .deferring
                        .get_or_insert_with(|| Compaction::new(list, &removal.unexpanded));
                    by_steps(passage, || compaction.step(list, &removal.unexpanded))
                }
            }
        };
        if !done {
            return Ok(());
        }
        removal.unexpanded.clear();
        removal.deferring = None;
    }
    loop {
        let entity = match removal.entities.pop() {
            Some(entity) => Some(entity),
            None if removal.pending.is_empty() => match removal.unloaded.drain_next() {
                Some(entity) => entity,
                None => return Ok(()),
            },
            None => return Ok(()),
        };
        // An entity already gone (destroyed by the game, a row never applied) is skipped; a
        // mark has none.
        if let Some(entity) = entity
            && world.contains(entity)
        {
            match world.destroy_now(entity) {
                Ok(()) => {
                    removal.destroyed = removal.destroyed.saturating_add(1);
                    passage.progress.destroyed = passage.progress.destroyed.saturating_add(1);
                }
                Err(error) => {
                    said_once(
                        &mut removal.destroy_fault_said,
                        &error,
                        "entities of the scene could not be destroyed",
                    );
                    // The world held elsewhere: the entity is kept, and tried again at the
                    // next passage.
                    if error == EcsError::Busy {
                        removal.entities.push(entity);
                        return Ok(());
                    }
                }
            }
        }
        if passage.spent() {
            return Ok(());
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
            crate::CHANNEL,
            code = codes::IDENTITY_COLLISION,
            "{} objects of the document {} were not made: the world already holds their identity",
            finished.identities_refused,
            finished.document.0
        );
    }
}

/// Installs the projection `prepared` in the state of the world, `made` the map made off the
/// frame, by slices (`install_slices`): the rows the world refused, if any, marked first.
fn install(
    world: &mut World,
    (prepared, made): (Box<PreparedProjection>, ProjectionMap),
    finished: ProjectionFinished,
    node: &mut Node<'_>,
) -> Result<Next, ProjectionError> {
    let stage = if finished.refused > 0 {
        InstallStage::Marking { next: 0 }
    } else {
        InstallStage::Adding { next: 0 }
    };
    let partial = !prepared.roots.is_empty();
    install_slices(
        world,
        Installation {
            prepared,
            partial,
            made,
            stage,
            revived: Vec::new(),
            relink_fault_said: false,
            finished,
        },
        node,
    )
}

/// Moves an installation on under the budget of the passage: the rows the world refused marked
/// in `made` — kept in their place in the hierarchy, without an entity, so that what lies under
/// them is still reached from their parent; then, for a whole projection, `made` moved in as
/// its map, its document too when it is edited here; for a partial projection, its entries
/// added to the map of its document (found once per passage), an object waiting for its parent
/// among the orphans, its roots that the world holds kept as projected on demand, merged in
/// place, and the objects under a mark it brought back to life linked to its new entity.
fn install_slices(
    world: &mut World,
    mut install: Installation,
    node: &mut Node<'_>,
) -> Result<Next, ProjectionError> {
    // Boxed only when it goes on at the next passage.
    let stop =
        |install: Installation| Ok(Next::Stop(Some(UnderWay::Installing(Box::new(install)))));
    if let InstallStage::Marking { mut next } = install.stage {
        while let Some((_, entity, _)) = install.made.entry_at(next) {
            if !world.contains(entity) {
                install.made.mark_at(next);
            }
            next += 1;
            if node.passage.spent() && install.made.entry_at(next).is_some() {
                install.stage = InstallStage::Marking { next };
                return stop(install);
            }
        }
        install.stage = InstallStage::Adding { next: 0 };
    }
    if !install.partial {
        let Installation {
            prepared,
            made,
            mut finished,
            ..
        } = install;
        finished.entities = t3dd_base::saturated_u32(made.len());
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
        return Ok(Next::Go(None));
    }
    if let InstallStage::Adding { mut next } = install.stage {
        // The versions the job read are let go first: the map is then held once, and changes
        // in place.
        install.prepared.projected = None;
        let mut state = world.resource_mut::<SceneWorld>()?;
        let projected = state
            .find_mut(install.prepared.document)
            .ok_or(ProjectionError::WrongTrack)?;
        let map = alone(&mut projected.map);
        while let Some((id, entity, parent)) = install.made.entry_at(next) {
            next += 1;
            if let Some(first) = map.insert(id, entity, parent) {
                install.revived.push((id, first));
            }
            if entity != EntityHandle::DANGLING {
                install.finished.entities = install.finished.entities.saturating_add(1);
            }
            if node.passage.spent() && install.made.entry_at(next).is_some() {
                install.stage = InstallStage::Adding { next };
                return stop(install);
            }
        }
        install.stage = InstallStage::Merging(Merge::new());
    }
    if let InstallStage::Merging(mut merge) = install.stage {
        // Only the roots the world holds now are projected on demand: one refused is not. The
        // roots come sorted from the job; those refused are taken out of them as they are read.
        debug_assert!(
            merge != Merge::new() || install.prepared.roots.is_sorted_by(|a, b| a < b),
            "the roots of a partial projection come sorted, without a double"
        );
        let merged = {
            // Cannot fail once the installation has begun: the state of the scene and the
            // document were found by its earlier stage, and only this node, one work at a
            // time, changes them.
            let mut state = world.resource_mut::<SceneWorld>()?;
            let projected = state
                .find_mut(install.prepared.document)
                .ok_or(ProjectionError::WrongTrack)?;
            let expanded = alone(&mut projected.expanded);
            let made = &install.made;
            let roots = &mut install.prepared.roots;
            by_steps(&node.passage, || {
                merge.step(expanded, roots, |id| made.entity(id).is_some())
            })
        };
        if !merged {
            install.stage = InstallStage::Merging(merge);
            return stop(install);
        }
        install.stage = InstallStage::Relinking {
            next: 0,
            child: None,
        };
    }
    if let InstallStage::Relinking {
        mut next,
        mut child,
    } = install.stage
    {
        // The map of the document, found once per passage; held while the world gives parents,
        // which does not change it.
        let map = world
            .resource::<SceneWorld>()?
            .find(install.prepared.document)
            .map(|projected| Arc::clone(&projected.map));
        while let Some(&(revived, first)) = install.revived.get(next) {
            match map
                .as_deref()
                .and_then(|map| relink_step(map, revived, child.unwrap_or(first)))
            {
                Some((parent, under, after)) => {
                    if let Some(under) = under
                        && let Err(error) =
                            world.set_parent_now(under, Some(parent), ChildPlace::First)
                    {
                        said_once(
                            &mut install.relink_fault_said,
                            &error,
                            "objects of the scene could not be linked to their parent made again",
                        );
                        // The world held elsewhere: this child is linked at the next passage.
                        if error == EcsError::Busy {
                            install.stage = InstallStage::Relinking { next, child };
                            return stop(install);
                        }
                    }
                    child = after;
                }
                None => child = None,
            }
            if child.is_none() {
                next += 1;
            }
            if node.passage.spent() && install.revived.get(next).is_some() {
                install.stage = InstallStage::Relinking { next, child };
                return stop(install);
            }
        }
    }
    node.service
        .finished(node.track, &install.finished, &install.prepared.report);
    node.ended();
    Ok(Next::Go(None))
}

/// One step of the linking of what lies under the mark `revived`, brought back to life, at
/// its child `at`: its new entity, the entity of that child when it lives, and the child after
/// it. `None` once the mark is gone from the map. Constant work.
fn relink_step(map: &ProjectionMap, revived: StableId, at: StableId) -> Option<RelinkStep> {
    let parent = map.entity(revived)?;
    Some((parent, map.entity(at), map.next_of(at)))
}
