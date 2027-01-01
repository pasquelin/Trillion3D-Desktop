//! The node of a system for the scheduler (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9): its plan compares the
//! versions of what it reads with those of its last run, and gives the blocks of its first
//! query, or none; each of its tasks borrows its stores, takes its parameters and calls the
//! body of the system on its range of blocks. The node holds its share of the storage, empty
//! when it is compiled and filled when its graph is bound, out of a step.
//!
//! The borrows are taken by each task, and only so (`011-api-publique.md` precision 24 point 1): two operations per
//! store and per task, two per chunk; what keeps one shared line from travelling at each task
//! is the version of a type read before it is written, so that it is written once per node and
//! per type. A borrow refused never waits: it is `task.access_conflict`, a defect of
//! declaration.

use core::any::Any;
use core::cell::Cell;
use core::ops::Range;
use std::sync::{Arc, OnceLock};

use atomic_refcell::AtomicRefCell;
use t3dd_base::{HasErrorCode, SimInstant, TickIndex};
use t3dd_tasks::{
    BindError, ExclusiveOutcome, ExclusiveTask, FrameTask, NodeKind, NodeRank, PlanInput, RunInput,
    TaskContext, TaskFault, WorkPlan,
};

use crate::change::WorldVersion;
use crate::change::step::{NodeRewind, one_version};
use crate::deferred::AuthorityCheck;
use crate::deferred::reach::Reach;
use crate::deferred::{SystemId, WriterId};
use crate::entity::world::{StorageBinding, StorageShare, World, WorldId};
use crate::event::EventKey;
use crate::query::{AccessMode, RowCut, RowSpan, narrow_rows};
use crate::registry::ComponentKey;
use crate::registry::decl::ComponentDecl;
use crate::registry::error::{EcsError, codes};
use crate::registry::frozen::FrozenTypes;
use crate::stage::access::{AccessKey, AccessList, SettingsWatched};
use crate::stage::decl::{
    Activation, BuiltSystem, ReachRule, SharedUse, SystemClasses, SystemDecl, SystemSetup,
};
use crate::stage::graph::GraphSlot;
use crate::stage::need::{
    BlockRun, DeadlineCell, DeadlineWords, KeptReader, NeedBuild, NeedPlan, RunCtx,
};

/// The body of a system, written by `#[system]`: the states of its parameters, built, planned,
/// and taken by a task to call the function.
pub trait SystemBody: Send + Sync + 'static {
    /// The states of its parameters.
    type States: Send + Sync + 'static;

    /// Its declaration, the one source of its name, its module, `always`, its classes, its
    /// family and what it touches.
    fn decl() -> &'static SystemDecl;

    /// Builds the states, the accesses written in `need`.
    ///
    /// # Errors
    ///
    /// A parameter cannot be built.
    fn build(need: &mut NeedBuild<'_>) -> Result<Self::States, EcsError>;

    /// Plans the parameters for a run.
    ///
    /// # Errors
    ///
    /// A parameter cannot be planned.
    fn plan(states: &mut Self::States, plan: &mut NeedPlan<'_>) -> Result<(), EcsError>;

    /// Plans the rows the node walks, once every parameter is planned (`SystemNeed::plan_rows`):
    /// nothing by default, so that a body written by hand has nothing to write; `#[system]`
    /// writes the call of its parameters.
    ///
    /// # Errors
    ///
    /// A parameter cannot plan its window.
    fn plan_rows(states: &mut Self::States, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let _ = (states, plan);
        Ok(())
    }

    /// Whether every parameter lets the system run at this plan (`SystemNeed::gate`).
    fn gate(states: &Self::States, plan: &NeedPlan<'_>) -> bool;

    /// The instant from which the end of a step reopens a gate shut by cadences alone
    /// (`SystemNeed::reopens_at`): the latest of those its shut parameters give, `None` when
    /// one of them gives none. Read once, when the gate is shut past a deadline. None by
    /// default; `#[system]` writes the answer of its parameters.
    fn reopens_at(states: &Self::States, plan: &NeedPlan<'_>) -> Option<SimInstant> {
        let _ = (states, plan);
        None
    }

    /// Whether a parameter asks the node to run at this plan although nothing it watches moved
    /// (`SystemNeed::asks_run`): no by default, so that a body written by hand has nothing to
    /// write; `#[system]` writes the answer of its parameters.
    fn asks_run(states: &Self::States, plan: &NeedPlan<'_>) -> bool {
        let _ = (states, plan);
        false
    }

    /// Takes the parameters and calls the function, for one task.
    ///
    /// # Errors
    ///
    /// A parameter cannot be taken, or the function failed.
    fn run(states: &Self::States, ctx: &RunCtx<'_, '_>) -> Result<(), EcsError>;
}

/// A reader of events a system needs, registered when the world is prepared for its graph,
/// owned by the node of rank `rank` of that graph.
#[derive(Clone)]
pub(crate) struct ReaderRequest {
    pub(crate) event: EventKey,
    pub(crate) rank: NodeRank,
    pub(crate) name: &'static str,
    /// The reader, with the graph it was made for (set by the first preparation), and what a
    /// run keeps of it: one case, shared by the inbox and the node.
    pub(crate) kept: Arc<KeptReader>,
}

/// The writer of the deferred changes of a node, with the graph it was registered for: set by
/// the first preparation of the system built (`World::prepare_systems`), read at its binding.
pub(crate) type WriterCell = Arc<OnceLock<(GraphSlot, WriterId)>>;

/// The readers of events a system needs.
#[derive(Default)]
pub(crate) struct EventReaders(pub(crate) Vec<ReaderRequest>);

impl EventReaders {
    /// Adds one.
    pub(crate) fn push(&mut self, request: ReaderRequest) {
        self.0.push(request);
    }
}

/// What a node of a parallel system does, behind one object: the scheduler's tasks, and the
/// same steps played one after the other on one thread (`World::run_system_alone`).
pub(crate) trait StageTask: Send + Sync {
    /// The plan of a run at `version`.
    fn plan_at(&self, version: WorldVersion) -> WorkPlan;
    /// Runs `blocks` in the lanes of `participant`.
    fn run_blocks(&self, participant: u32, blocks: Range<u32>) -> Result<(), EcsError>;
    /// Takes the share of the binding.
    fn bind_to(&mut self, binding: &mut StorageBinding) -> Result<(), EcsError>;
    /// The step the system asked to be called back at, if it asked one: at a fixed step, the
    /// earlier of the step asked and of the step its instant falls on; under a variable step,
    /// the step asked alone (the step of an instant is known only when it comes).
    fn deadline(&self) -> Option<u64>;
    /// The cell of its deadline, for a system that asks to be called back.
    fn deadline_cell(&self) -> Option<Arc<DeadlineCell>>;
    /// A run alone that failed: drops what it recorded in its writer, if its plan began a
    /// round, the other writers untouched, and takes back the state of the node before its
    /// plan (`011-api-publique.md` precision 24 point 14).
    fn abandon_writes(&self) -> Result<(), EcsError>;
}

/// The node of a system, before it is given to the scheduler.
pub(crate) enum StageNode {
    /// A parallel node.
    Parallel(Box<dyn StageTask>),
    /// An exclusive node.
    Exclusive(ExclusiveSystem),
}

impl StageNode {
    /// The node for the scheduler.
    pub(crate) fn into_kind(self) -> NodeKind {
        match self {
            Self::Parallel(task) => NodeKind::Parallel(Box::new(ParallelHost(task))),
            Self::Exclusive(system) => NodeKind::Exclusive(Box::new(system)),
        }
    }
}

/// A parallel node of a system, for the scheduler.
struct ParallelHost(Box<dyn StageTask>);

impl FrameTask for ParallelHost {
    fn plan(&self, input: &PlanInput) -> WorkPlan {
        self.0.plan_at(WorldVersion(input.version))
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        let participant = u32::try_from(ctx.participant().0).map_err(|_| EcsError::Full.fault())?;
        self.0
            .run_blocks(participant, blocks)
            .map_err(EcsError::fault)
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        let binding = binding.downcast_mut::<StorageBinding>().ok_or(BindError {
            code: codes::BIND_WRONG_VALUE,
        })?;
        self.0
            .bind_to(binding)
            .map_err(|error| BindError { code: error.code() })
    }
}

/// What a node keeps from one run to the next, borrowed by its plan in exclusive mode and by
/// its tasks in shared mode (the scheduler never runs them at once).
struct NodeState<S> {
    states: S,
    /// What the last plan that ran the node set, which its tasks read.
    seen: Seen,
    /// The blocks of the first query at the last plan: what the one task of a node that is
    /// never cut walks.
    walk: u32,
    /// Whether the last plan began a round of its writer.
    began: bool,
    /// What the last plan that ran the node had before it: taken back when its run fails or
    /// panics.
    before: Option<Seen>,
    /// What the plan failed with: the run gives it as its fault.
    failure: Option<EcsError>,
    /// A deadline passed while the gate was shut, taken out of the cell the end of the step
    /// reads (so that it does not wake the graph at each step) and kept for the next plan
    /// whose gate is open; `DeadlineWords::NONE` for none (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9).
    held: DeadlineWords,
    /// The blocks of each archetype the query that gives the blocks planned, with the rows of
    /// a block of each: held only by a node a parameter of which asked them
    /// (`NeedBuild::want_block_runs`), filled by the plan of that query, written only when it
    /// sums its archetypes again.
    block_runs: Option<Vec<BlockRun>>,
    /// Whether the last plan gave one block for a query that planned none, a parameter having
    /// asked it (`NeedBuild::call_without_blocks`): its task is given the blocks `0..0`. False
    /// at each plan before its parameters.
    empty_run: bool,
    /// The version the run of the last plan reads the changes after, when a parameter gave one
    /// (`NeedPlan::read_changes_since`); `None` at each plan before its parameters. `seen`
    /// never takes it.
    reads_since: Option<WorldVersion>,
    /// The ranks of the archetypes of the query that gives the blocks, in its order: held only
    /// by a node a parameter of which may narrow that query to a window of rows
    /// (`NeedBuild::want_row_window`), filled by its plan, written only when it sums its
    /// archetypes again.
    row_spans: Option<Vec<RowSpan>>,
    /// How the window of rows the last plan found cuts the blocks of the query, when a
    /// parameter asked one (`NeedPlan::narrow_rows`) and it keeps less than every row; `None`
    /// at each plan before its parameters. The blocks the scheduler cuts are then those of the
    /// window.
    window: Option<RowCut>,
}

/// What a plan that runs a node sets: what a failure takes back.
#[derive(Clone, Copy)]
struct Seen {
    /// The version of the last run planned, `None` before the first.
    last: Option<u64>,
    version: WorldVersion,
    since: WorldVersion,
}

/// The node of a parallel system of body `B`.
pub(crate) struct SystemNode<B: SystemBody> {
    world: WorldId,
    /// The freeze of the types it was built for: a binding of a world whose types were given
    /// new keys since is refused (`ecs.types_changed`).
    stamp: u64,
    /// The mode of authority it was built for: a binding of a world of another mode is refused.
    authority: AuthorityCheck,
    rank: NodeRank,
    activation: Activation,
    /// The types of components its queries read or write: what a borrow refused is looked
    /// for in, on the way of a fault.
    components: Box<[(ComponentKey, AccessMode)]>,
    /// The types and resources whose versions wake the system.
    watched: Box<[AccessKey]>,
    /// The sets of settings whose versions wake the system.
    settings: Box<[SettingsWatched]>,
    /// Whether it reads events: one read of the version of the events ranged.
    watches_events: bool,
    structural: bool,
    /// Whether a parameter is taken whole by one task: the node is one task over the blocks
    /// of its first query.
    single: bool,
    /// Whether the node is cut into the blocks of its first query (a query gives them, and it
    /// is not `single`): the row of each record of a node that changes the structure comes
    /// from the views of that query, and a record at a row not said is refused (`005-changements-de-structure-differes.md` precision 35
    /// point 1). A node never cut keeps the order of its writing, the same on every machine.
    cut: bool,
    /// Whether a parameter asked a call when the query plans no block
    /// (`NeedBuild::call_without_blocks`).
    without_blocks: bool,
    /// The writer the preparation registered, for a node that records changes.
    writer_cell: Option<WriterCell>,
    writer: Option<WriterId>,
    deadline: Option<Arc<DeadlineCell>>,
    share: Option<StorageShare>,
    /// What the world tells it of a step abandoned.
    rewind: Arc<NodeRewind>,
    state: AtomicRefCell<NodeState<B::States>>,
}

impl<B: SystemBody> SystemNode<B> {
    /// Whether the system has something to do at `version`: its activation, then one read per
    /// type, resource or event it reads. `held`: a deadline its shut gate kept. At a fixed
    /// step, its deadline costs one read of its cell (the due step) and one of the step now.
    fn due(&self, share: &StorageShare, last: Option<u64>, held: DeadlineWords) -> bool {
        let Some(last) = last else {
            return true;
        };
        match self.activation {
            Activation::Always | Activation::EveryStep => return true,
            Activation::AtDeadline => {
                let versions = &share.cells.run_versions;
                let now = versions.tick();
                if held.reached(now, versions)
                    || self
                        .deadline
                        .as_ref()
                        .is_some_and(|cell| cell.reached(now, versions))
                {
                    return true;
                }
            }
            Activation::OnChange => {}
        }
        let cells = &share.cells;
        let moved = self.watched.iter().any(|key| match *key {
            AccessKey::Component(key) | AccessKey::Added(key) => {
                cells.stores.type_version(key).is_ok_and(|v| v > last)
            }
            AccessKey::Resource(key) => cells.resources.version(key) > last,
            AccessKey::Event(_) | AccessKey::Structural => false,
        });
        moved
            || (self.watches_events && cells.events.ranged() > last)
            || (!self.settings.is_empty() && cells.settings_moved(&self.settings, last))
    }

    /// The type whose borrow a task was refused: the first store of the system that a borrow
    /// in shared mode finds held, or else the first written (a chunk held). Read only on the
    /// way of a fault.
    fn conflict(&self, share: &StorageShare) -> EcsError {
        let types = &share.cells.types;
        let mut written = None;
        for &(key, mode) in &*self.components {
            if share.cells.stores.borrow_store(key).is_err() {
                return EcsError::AccessConflict {
                    system: B::decl().name,
                    other: types.name_of(key),
                };
            }
            if mode == AccessMode::Write && written.is_none() {
                written = Some(key);
            }
        }
        EcsError::AccessConflict {
            system: B::decl().name,
            other: written.map_or("", |key| types.name_of(key)),
        }
    }

    /// Takes back what the node compared with before the last plan that ran it; nothing when
    /// that plan did not run it. Its deadline and its readers are given back by the world at
    /// the abandon, or by `abandon_writes` for a run alone.
    fn take_back(state: &mut NodeState<B::States>) {
        if let Some(before) = state.before.take() {
            state.seen = before;
        }
    }

    /// The error of a task: a borrow refused is `task.access_conflict`, with the type.
    fn task_error(&self, share: &StorageShare, error: EcsError) -> EcsError {
        if error == EcsError::Busy {
            self.conflict(share)
        } else {
            error
        }
    }
}

/// The watch of one task of a node over the call of its body: dropped by a panic that unwinds
/// through it, it gives the node its state back
/// (`NodeRewind::run_panicked`). The scheduler catches the panic past it and suspends the system.
struct PanicWatch<'a> {
    rewind: &'a NodeRewind,
}

impl Drop for PanicWatch<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.rewind.run_panicked();
        }
    }
}

/// Fixed (structure): one block, the plan of a system without a query, and of a node whose one
/// task gives its fault.
const ONE_BLOCK: WorkPlan = WorkPlan {
    blocks: 1,
    rows: None,
};

impl<B: SystemBody> StageTask for SystemNode<B> {
    fn plan_at(&self, version: WorldVersion) -> WorkPlan {
        // Unbound, the task runs and gives `ecs.node_not_bound`, never an access.
        let unbound = ONE_BLOCK;
        let Some(share) = &self.share else {
            return unbound;
        };
        // The plan runs alone for its node: the state is free.
        let Ok(mut guard) = self.state.try_borrow_mut() else {
            return unbound;
        };
        let state = &mut *guard;
        state.failure = None;
        state.began = false;
        state.empty_run = false;
        state.reads_since = None;
        state.window = None;
        // The step of the last plan was abandoned, or its run panicked: the state before it comes
        // back. One plain read when neither was.
        if self.rewind.abandoned(state.seen.last) {
            Self::take_back(state);
        }
        // What is kept is that of this plan, or nothing: a plan refused or not due never takes
        // back a run before it, which succeeded.
        state.before = None;
        let mut plan = NeedPlan::new(share, version, state.block_runs.as_mut())
            .with_row_spans(B::decl().name, state.row_spans.as_mut());
        // The gate first, before any version is read: a family off its cadence, or of a quota
        // of zero, costs this one read.
        if !B::gate(&state.states, &plan) {
            // A deadline passed leaves the cell the end of the step reads, kept by the node:
            // the graph is not woken at each step while the gate is shut.
            if let Some(cell) = &self.deadline {
                let versions = &share.cells.run_versions;
                if cell.reached(versions.tick(), versions) {
                    state.held = state.held.min(cell.load());
                    cell.clear();
                    // Shut by a cadence alone: the step it reopens at is the deadline the end of
                    // the step reads, and the track sleeps until it. Shut for another reason,
                    // it waits in the node for the gate to open, and the cell holds nothing (a
                    // cell held holds no step, so is never reached here).
                    if let Some(at) = B::reopens_at(&state.states, &plan) {
                        let next = TickIndex(versions.tick().0.saturating_add(1));
                        cell.ask_reopen(at, next, versions.mode());
                    }
                }
            }
            return WorkPlan::default();
        }
        // A parameter may ask the run before the versions are compared.
        if !B::asks_run(&state.states, &plan) && !self.due(share, state.seen.last, state.held) {
            return WorkPlan::default();
        }
        let planned = B::plan(&mut state.states, &mut plan)
            .and_then(|()| B::plan_rows(&mut state.states, &mut plan));
        if let Err(error) = planned {
            state.failure = Some(error);
            return unbound;
        }
        state.reads_since = plan.reads_since;
        // A system without a query is one block.
        let mut work = plan.work.unwrap_or(ONE_BLOCK);
        // The window of rows a parameter asked, after the plans of all of them: the blocks it
        // touches only. A search in the archetypes of the query and in the groups of two of them.
        if let (Some((start, len)), Some(spans)) = (plan.window, plan.row_spans.as_deref()) {
            let narrowed = share
                .cells
                .stores
                .read_layouts()
                .and_then(|layouts| narrow_rows(spans, &layouts, start, len));
            match narrowed {
                Ok(Some((narrowed, cut))) => {
                    work = narrowed;
                    state.window = Some(cut);
                }
                Ok(None) => {}
                Err(error) => {
                    state.failure = Some(error);
                    return unbound;
                }
            }
        }
        state.walk = work.blocks;
        if work.blocks == 0 && self.without_blocks {
            // One block for the scheduler, none for the task: the parameter that asked says
            // what it has to say without a row.
            work = ONE_BLOCK;
            state.empty_run = true;
        }
        if self.single {
            // One task walks every block: two at once would refuse each other the parameter.
            work.blocks = work.blocks.min(1);
        }
        if self.structural && work.blocks > 0 {
            // An old node whose writer's place was given to another is refused there
            // (`ecs.stale`), and never writes in it.
            let begun = self
                .writer
                .ok_or(EcsError::NodeNotBound)
                .and_then(|writer| share.begin_writes(writer, work.blocks));
            if let Err(error) = begun {
                // Not run: what it compares with and its deadline stay those of its last run.
                state.failure = Some(error);
                return unbound;
            }
            state.began = true;
        }
        state.before = Some(state.seen);
        if let Some(cell) = &self.deadline {
            // Only a node that asks to be called back writes at its plan: the world takes its
            // deadline back at once when the step is abandoned. A run that does not ask again
            // has no deadline. One its shut gate kept is given back with it at an abandon, and
            // so is the mark of a reopening.
            let asked = cell
                .load()
                .min(core::mem::replace(&mut state.held, DeadlineWords::NONE));
            self.rewind
                .planned_with_deadline(version.0, asked, cell.reopens());
            cell.clear();
        } else {
            self.rewind.note_planned(version.0);
        }
        state.seen = Seen {
            last: Some(version.0),
            version,
            since: WorldVersion(state.seen.last.unwrap_or(0)),
        };
        work
    }

    fn run_blocks(&self, participant: u32, blocks: Range<u32>) -> Result<(), EcsError> {
        // No block planned, nothing to run: the scheduler never asks, a caller alone may.
        if blocks.is_empty() {
            return Ok(());
        }
        let share = self.share.as_ref().ok_or(EcsError::NodeNotBound)?;
        let state = self.state.try_borrow().map_err(|_| EcsError::Busy)?;
        if let Some(failure) = state.failure {
            return Err(failure);
        }
        // The one task of a node never cut walks every block of its first query; a call
        // without blocks walks none, whatever block the scheduler gave it.
        let walked = if state.empty_run {
            0..0
        } else if self.single {
            0..state.walk
        } else {
            blocks.clone()
        };
        let since = state.reads_since.unwrap_or(state.seen.since);
        let _watch = PanicWatch {
            rewind: &self.rewind,
        };
        let ran = if self.structural {
            let writer = self.writer.ok_or(EcsError::NodeNotBound)?;
            // One call of the body per block: the deferred writer is the block's, so that the
            // key of each record is (rank, block, rank in the block) whatever the cutting. The
            // writer, its cases and the lane are borrowed once for the task, not per block.
            share.cells.write_deferred_blocks(
                writer,
                participant,
                blocks,
                &mut |block, deferred| {
                    // At each call of the body, so at each block: no row said in a cut node.
                    let rows = deferred.lend_to_system(self.cut);
                    let ctx = RunCtx {
                        share,
                        version: state.seen.version,
                        since,
                        blocks: if self.single {
                            walked.clone()
                        } else {
                            block..block.saturating_add(1)
                        },
                        writer: Cell::new(Some(deferred)),
                        rows: self.cut.then_some(rows),
                        cut: state.window,
                    };
                    B::run(&state.states, &ctx)
                },
            )
        } else {
            let ctx = RunCtx {
                share,
                version: state.seen.version,
                since,
                blocks: walked,
                writer: Cell::new(None),
                rows: None,
                cut: state.window,
            };
            B::run(&state.states, &ctx)
        };
        ran.map_err(|error| self.task_error(share, error))
    }

    fn bind_to(&mut self, binding: &mut StorageBinding) -> Result<(), EcsError> {
        // The mode of the world may have changed since the graph was prepared, and its types
        // taken new keys.
        binding.refuse_other(self.world, self.authority, self.stamp)?;
        let share = binding.share();
        // Told when a step is abandoned; registered before any field changes.
        share.cells.run_versions.register(&self.rewind)?;
        if let Some(cell) = &self.writer_cell {
            // The writer of a node that records changes is registered when the world is
            // prepared for its graph, by (graph, rank): a world not prepared, or prepared
            // again without the node, is a wrong binding.
            let &(graph, writer) = cell.get().ok_or(EcsError::BindWrongValue)?;
            if share.cells.deferred.writer_of(graph, SystemId(self.rank))? != Some(writer) {
                return Err(EcsError::BindWrongValue);
            }
            self.writer = Some(writer);
        }
        self.share = Some(share);
        Ok(())
    }

    fn abandon_writes(&self) -> Result<(), EcsError> {
        let mut state = self.state.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        let dropped = match (&self.share, self.writer) {
            (Some(share), Some(writer)) if state.began => share.cells.deferred.drop_round(writer),
            _ => Ok(()),
        };
        state.began = false;
        if let Some(share) = &self.share
            && state.before.is_some()
        {
            // The run of the last plan, alone: what it changed outside the node comes back now.
            self.rewind.give_back(
                one_version(state.seen.version.0),
                &share.cells.events,
                share.cells.run_versions.mode(),
            );
        }
        Self::take_back(&mut state);
        dropped
    }

    fn deadline(&self) -> Option<u64> {
        self.deadline.as_deref()?.tick().map(|tick| tick.0)
    }

    fn deadline_cell(&self) -> Option<Arc<DeadlineCell>> {
        self.deadline.clone()
    }
}

/// Why a system that changes the structure is refused a call without blocks
/// (`NeedBuild::call_without_blocks`), with what to do instead.
const WITHOUT_BLOCKS_REFUSED: &str = "a system that changes the structure is not called without blocks: write the structure in another system";

/// Why a system whose blocks no query gives is refused a window of rows
/// (`NeedBuild::want_row_window`), with what to do instead.
const WINDOW_WITHOUT_QUERY: &str = "a window of rows narrows the first query of a system, and this system has no query: give it the query the window narrows";

/// Why a system one parameter of which reads the rows per block of the plan
/// (`NeedBuild::want_block_runs`) is refused a window of rows, with what to do instead.
const WINDOW_WITH_BLOCK_RUNS: &str = "a window of rows is refused to a system that reserves an output per block of its query: the blocks of its tasks would be those of the window; write the output in another system";

/// Why a system `predicted` whose first query writes is refused rows served lap by lap
/// (`NeedBuild::want_row_laps`), with what to do instead.
const LAPS_OF_PREDICTED_ROWS: &str = "a system `predicted` whose first query writes does not serve its rows by a quota: where the authority is elsewhere that query keeps the entities predicted only, and a rank there names another row; take the quota in a system whose first query reads, and write in a system after it, or do not declare the system `predicted`";

/// Builds the system of body `B` for `setup`: what `#[system]` writes as its `build`.
///
/// # Errors
///
/// A parameter cannot be built, two contradict each other (`ecs.access_contradiction`), a
/// parameter asks a call without blocks of a system that changes the structure, a window of
/// rows of a system without a query or that reserves an output per block, or rows served lap by
/// lap of a system `predicted` whose first query writes
/// (`ecs.declaration_refused`), or
/// its accesses, the shape of its queries or what it touches break the rules of its classes
/// (`ecs.cosmetic_read_by_predicted`, `ecs.cosmetic_write_refused`,
/// `ecs.derived_write_refused`). Its name, its module and `always` are read from its
/// declaration (`SystemBody::decl`).
pub fn build_system<B: SystemBody>(setup: &SystemSetup<'_>) -> Result<BuiltSystem, EcsError> {
    let decl = B::decl();
    let mut need = NeedBuild::new(*setup, decl);
    let states = B::build(&mut need)?;
    let predicted = decl.classes.predicted && !decl.classes.derived;
    let NeedBuild {
        mut accesses,
        shape,
        readers,
        deadline,
        mut single_task,
        driven,
        driver_writes,
        block_runs,
        without_blocks,
        mut row_window,
        row_laps,
        ..
    } = need;
    accesses.check(decl.name, setup.types)?;
    // Once every parameter is built, whatever their order: a system that changes the structure
    // is called block by block with the writer of each, never without a block.
    if without_blocks && accesses.is_structural() {
        return Err(EcsError::DeclarationRefused {
            ty: decl.name,
            reason: WITHOUT_BLOCKS_REFUSED,
        });
    }
    // Rows served lap by lap: decided here, where the first query is known whatever the order of
    // the parameters, by the classes declared alone, so that a project is taken or refused the
    // same on a client and on the authority.
    if row_laps && driven {
        if !predicted {
            row_window = true;
        } else if driver_writes {
            return Err(EcsError::DeclarationRefused {
                ty: decl.name,
                reason: LAPS_OF_PREDICTED_ROWS,
            });
        } else {
            single_task = true;
        }
    }
    // A window of rows narrows the query that gives the blocks: a system without one has
    // nothing to narrow.
    if row_window && !driven {
        return Err(EcsError::DeclarationRefused {
            ty: decl.name,
            reason: WINDOW_WITHOUT_QUERY,
        });
    }
    // The outputs reserved by block of the whole plan are named by the ranks of that plan, and
    // the blocks of a task are then those of the window: what a task writes would be lost.
    if row_window && block_runs {
        return Err(EcsError::DeclarationRefused {
            ty: decl.name,
            reason: WINDOW_WITH_BLOCK_RUNS,
        });
    }
    // What it touches is set before its classes are checked: they read it.
    accesses.set_reach(
        keys_of(decl.touches, setup.types)?,
        keys_of(decl.destroys_with, setup.types)?,
    );
    check_classes(decl.name, decl.classes, &accesses, &shape, setup.types)?;
    let authority_only = writes_for_authority(decl.classes, &accesses, setup.types)?;
    let shared = shared_of(&accesses, setup.types);
    let activation = if decl.always {
        Activation::Always
    } else if accesses.reads_every_step() {
        Activation::EveryStep
    } else if accesses.wants_deadline() {
        Activation::AtDeadline
    } else {
        Activation::OnChange
    };
    let mut watched: Vec<AccessKey> = Vec::new();
    let mut watches_events = false;
    for access in accesses.iter() {
        match access.key {
            AccessKey::Component(_) | AccessKey::Added(_) | AccessKey::Resource(_) => {
                if !watched.contains(&access.key) {
                    watched.push(access.key);
                }
            }
            AccessKey::Event(_) => watches_events |= access.mode == AccessMode::Read,
            AccessKey::Structural => {}
        }
    }
    let structural = accesses.is_structural();
    let components = accesses
        .iter()
        .filter_map(|access| match access.key {
            AccessKey::Component(key) => Some((key, access.mode)),
            _ => None,
        })
        .collect();
    let writer = structural.then(|| Arc::new(OnceLock::new()));
    let kept = readers
        .0
        .iter()
        .map(|request| Arc::clone(&request.kept))
        .collect();
    let rewind = Arc::new(NodeRewind::new(deadline.clone(), kept));
    let view_rewind = Arc::clone(&rewind);
    let node = SystemNode::<B> {
        world: setup.world,
        stamp: setup.types.stamp(),
        authority: setup.authority,
        rank: setup.rank,
        activation,
        components,
        watched: watched.into_boxed_slice(),
        settings: accesses.settings_read().into(),
        watches_events,
        structural,
        single: single_task,
        cut: driven && !single_task,
        without_blocks,
        writer_cell: writer.clone(),
        writer: None,
        deadline,
        share: None,
        rewind,
        state: AtomicRefCell::new(NodeState {
            states,
            seen: Seen {
                last: None,
                version: WorldVersion(0),
                since: WorldVersion(0),
            },
            walk: 0,
            began: false,
            before: None,
            failure: None,
            held: DeadlineWords::NONE,
            block_runs: block_runs.then(Vec::new),
            empty_run: false,
            reads_since: None,
            row_spans: row_window.then(Vec::new),
            window: None,
        }),
    };
    Ok(BuiltSystem {
        name: decl.name,
        module: decl.module,
        rank: setup.rank,
        accesses,
        activation,
        classes: decl.classes,
        authority_only,
        left_out: authority_only && setup.authority == AuthorityCheck::Remote,
        authority: setup.authority,
        shared,
        node: StageNode::Parallel(Box::new(node)),
        readers,
        world: setup.world,
        stamp: setup.types.stamp(),
        writer,
        rewind: view_rewind,
    })
}

/// Refuses the accesses of the system `system` that its classes forbid (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md
/// §3.17.1, §3.20, `011-api-publique.md` precision 24 points 27 and 35): a system `predicted` reads no type
/// `cosmetic` (a query that writes reads too, and so does a read of the rows added) and
/// filters on none (`shape`, the types its queries require or exclude); a system `cosmetic`
/// writes only types `cosmetic`, and no resource `predicted`; a system `derived` only types of
/// the role `derived`; either one, if it takes the deferred writer, says what it touches and
/// what the entities it destroys carry (`touches(…)`, `destroys_with(…)`, set already); what
/// it says is of its class whether it takes the writer or not
/// (`006-systemes-ressources-et-couts.md` precision 24 point 39), by the rule the derivation
/// asserts too (`SystemClasses::reach_refusal`). Once, when it is built: nothing is checked at a
/// step. The events a system `cosmetic` emits and the resources it writes are rules of the graph
/// (`GraphSystems::check`).
fn check_classes(
    system: &'static str,
    classes: SystemClasses,
    accesses: &AccessList,
    shape: &[ComponentKey],
    types: &FrozenTypes,
) -> Result<(), EcsError> {
    if classes == SystemClasses::default() {
        return Ok(());
    }
    if classes.predicted {
        for &key in shape {
            let decl = types.decl(key)?;
            if decl.cosmetic {
                return Err(EcsError::CosmeticReadByPredicted {
                    system,
                    ty: decl.desc.stable_name,
                });
            }
        }
    }
    // What a type written, touched or destroyed with may be, one rule for each path.
    let reach = |key: ComponentKey| -> Result<(), EcsError> {
        let decl = types.decl(key)?;
        let ty = decl.desc.stable_name;
        match classes.reach_refusal(decl) {
            Some(ReachRule::NotCosmetic) => Err(EcsError::CosmeticWrite { system, ty }),
            Some(ReachRule::NotDerived) => Err(EcsError::DerivedWrite { system, ty }),
            None => Ok(()),
        }
    };
    let said = accesses.touches().into_iter().flatten();
    for &key in said.chain(accesses.destroys_with().into_iter().flatten()) {
        reach(key)?;
    }
    let unsaid = accesses.touches().is_none() || accesses.destroys_with().is_none();
    if accesses.writes_structure() && unsaid && (classes.cosmetic || classes.derived) {
        return Err(if classes.cosmetic {
            EcsError::CosmeticWriterUnsaid { system }
        } else {
            EcsError::DerivedWriterUnsaid { system }
        });
    }
    for access in accesses.iter() {
        if let AccessKey::Resource(key) = access.key
            && classes.cosmetic
            && access.mode == AccessMode::Write
            && let Some(decl) = types.resources().decl(key)
            && decl.predicted
        {
            return Err(EcsError::CosmeticWritesPredictedResource {
                system,
                ty: decl.desc.stable_name,
            });
        }
        let (AccessKey::Component(key) | AccessKey::Added(key)) = access.key else {
            continue;
        };
        let decl = types.decl(key)?;
        let ty = decl.desc.stable_name;
        if classes.predicted && decl.cosmetic {
            return Err(EcsError::CosmeticReadByPredicted { system, ty });
        }
        if access.mode == AccessMode::Write && access.key == AccessKey::Component(key) {
            reach(key)?;
        }
    }
    Ok(())
}

/// Whether a system of the classes `classes` is one of the authority (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md
/// precision 24 point 26): not `predicted`, it writes a type `replicated` by a query, or it may
/// change the structure without saying what it touches, or saying a type `replicated` (who does
/// not say what it touches counts as touching every type). Its touches are set already.
fn writes_for_authority(
    classes: SystemClasses,
    accesses: &AccessList,
    types: &FrozenTypes,
) -> Result<bool, EcsError> {
    if classes.predicted {
        return Ok(false);
    }
    for access in accesses.iter() {
        if let AccessKey::Component(key) = access.key
            && access.mode == AccessMode::Write
            && types.decl(key)?.replicated
        {
            return Ok(true);
        }
    }
    if !accesses.writes_structure() {
        return Ok(false);
    }
    let Some(touched) = accesses.touches() else {
        return Ok(true);
    };
    for &key in touched {
        if types.decl(key)?.replicated {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The keys of the types of `decls` in the build of `types`; `None` stays `None`.
fn keys_of(
    decls: Option<&'static [&'static ComponentDecl]>,
    types: &FrozenTypes,
) -> Result<Option<Vec<ComponentKey>>, EcsError> {
    decls
        .map(|decls| {
            decls
                .iter()
                .map(|decl| types.key_of_decl(decl).ok_or(EcsError::UnknownType))
                .collect()
        })
        .transpose()
}

/// The types of events of `accesses`, read or emitted, and its resources, read or written, by
/// their stable names.
fn shared_of(accesses: &AccessList, types: &FrozenTypes) -> Vec<SharedUse> {
    accesses
        .iter()
        .filter(|access| matches!(access.key, AccessKey::Event(_) | AccessKey::Resource(_)))
        .map(|access| SharedUse {
            key: access.key,
            mode: access.mode,
            name: crate::stage::access::name_of(access.key, types),
        })
        .collect()
}

/// What an exclusive system runs: the world in `&mut`.
pub type ExclusiveRun = fn(&mut World) -> Result<(), EcsError>;

/// The node of an exclusive system: a barrier that receives the world.
pub(crate) struct ExclusiveSystem {
    world: WorldId,
    /// The freeze of the types it was built for: a binding of a world whose types were given
    /// new keys since is refused (`ecs.types_changed`).
    stamp: u64,
    /// The mode of authority it was built for: a binding of a world of another mode is refused.
    authority: AuthorityCheck,
    run: ExclusiveRun,
    /// Where its runs note their version: what the view of the systems reads.
    rewind: Arc<NodeRewind>,
    /// What its declaration says it reaches: the world holds it while the system runs.
    reach: Arc<Reach>,
}

impl ExclusiveSystem {
    /// Runs the system on `world` at `version`, the version of its node in the step open (or
    /// the version of the boundary out of a step).
    pub(crate) fn run_on(&self, world: &mut World, version: WorldVersion) -> Result<(), EcsError> {
        if world.id() != self.world {
            return Err(EcsError::RunWrongWorld);
        }
        if world.step().is_some() {
            world.enter_node(version)?;
        }
        self.rewind.note_planned(version.0);
        world.running = Some(Arc::clone(&self.reach));
        let ran = (self.run)(world);
        world.running = None;
        ran
    }
}

impl ExclusiveTask for ExclusiveSystem {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let world = input
            .as_any_mut()
            .downcast_mut::<World>()
            .ok_or(TaskFault {
                code: codes::NODE_INPUT_NOT_WORLD,
            })?;
        self.run_on(world, WorldVersion(ctx.version()))
            .map_err(EcsError::fault)?;
        Ok(ExclusiveOutcome::Continue)
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        // Another world, then another mode, then other types, as the other nodes refuse them:
        // an exclusive system of the authority built for a world that was its own would run on
        // a client.
        StorageBinding::bind_exclusive(binding, self.world, self.authority, self.stamp).map(|_| ())
    }
}

/// Builds the exclusive system of `decl`: what `#[system(exclusive)]` writes as its `build`.
/// It declares no access: it is a barrier, alone in the graph while it runs; what it touches
/// is said by its declaration. Not `predicted`, it is of the authority (none of its writes is
/// declared, so none can be checked): a world whose authority is elsewhere leaves it out.
///
/// # Errors
///
/// It is declared in a family (`ecs.family_on_exclusive`: a barrier is never cut by a
/// quota), or a type it touches is not of this build.
pub fn build_exclusive(
    setup: &SystemSetup<'_>,
    decl: &'static SystemDecl,
    run: ExclusiveRun,
) -> Result<BuiltSystem, EcsError> {
    if decl.family.is_some() {
        return Err(EcsError::FamilyOnExclusive { system: decl.name });
    }
    let mut accesses = AccessList::new();
    accesses.set_reach(
        keys_of(decl.touches, setup.types)?,
        keys_of(decl.destroys_with, setup.types)?,
    );
    let reach = Arc::new(Reach::of(decl.name, decl.classes, &accesses));
    let authority_only = !decl.classes.predicted;
    // An exclusive node asks no deadline and reads no inbox: its rewind only keeps the version
    // of its last run.
    let rewind = Arc::new(NodeRewind::new(None, Box::new([])));
    Ok(BuiltSystem {
        name: decl.name,
        module: decl.module,
        rank: setup.rank,
        accesses,
        activation: Activation::Always,
        classes: decl.classes,
        authority_only,
        left_out: authority_only && setup.authority == AuthorityCheck::Remote,
        authority: setup.authority,
        shared: Vec::new(),
        node: StageNode::Exclusive(ExclusiveSystem {
            world: setup.world,
            stamp: setup.types.stamp(),
            authority: setup.authority,
            run,
            rewind: Arc::clone(&rewind),
            reach,
        }),
        readers: EventReaders::default(),
        world: setup.world,
        stamp: setup.types.stamp(),
        writer: None,
        rewind,
    })
}
