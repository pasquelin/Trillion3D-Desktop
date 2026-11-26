//! The node of a system for the scheduler (docs/design/ecs.md §3.9): its plan compares the
//! versions of what it reads with those of its last run, and gives the blocks of its first
//! query, or none; each of its tasks borrows its stores, takes its parameters and calls the
//! body of the system on its range of blocks. The node holds its share of the storage, empty
//! when it is compiled and filled when its graph is bound, out of a step.
//!
//! The borrows are taken by each task, and only so (amendment 24 point 1): two operations per
//! store and per task, two per chunk; what keeps one shared line from travelling at each task
//! is the version of a type read before it is written, so that it is written once per node and
//! per type. A borrow refused never waits: it is `task.access_conflict`, a defect of
//! declaration.

use core::any::Any;
use core::cell::Cell;
use core::ops::Range;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use atomic_refcell::AtomicRefCell;
use t3dd_base::HasErrorCode;
use t3dd_tasks::{
    BindError, ExclusiveOutcome, ExclusiveTask, FrameTask, NodeKind, NodeRank, PlanInput, RunInput,
    TaskContext, TaskFault, WorkPlan,
};

use crate::change::WorldVersion;
use crate::change::step::NodeRewind;
use crate::deferred::{SystemId, WriterId};
use crate::entity::world::{StorageBinding, StorageShare, World, WorldId};
use crate::event::{EventKey, EventReaderId};
use crate::query::AccessMode;
use crate::registry::ComponentKey;
use crate::registry::error::{EcsError, codes};
use crate::stage::access::{AccessKey, AccessList};
use crate::stage::decl::{Activation, BuiltSystem, SystemSetup};
use crate::stage::graph::GraphSlot;
use crate::stage::need::{NO_DEADLINE, NeedBuild, NeedPlan, RunCtx, deadline_of};

/// The body of a system, written by `#[system]`: the states of its parameters, built, planned,
/// and taken by a task to call the function.
pub trait SystemBody: Send + Sync + 'static {
    /// The stable name of the system.
    const NAME: &'static str;
    /// The module that owns it.
    const MODULE: &'static str;
    /// Whether it is declared `always`.
    const ALWAYS: bool;
    /// The states of its parameters.
    type States: Send + Sync + 'static;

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

    /// A run that failed: each parameter takes back what it was before the plan.
    fn rewind(states: &mut Self::States, share: &StorageShare);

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
    /// The reader, with the graph it was made for: set by the first preparation.
    pub(crate) cell: Arc<OnceLock<(GraphSlot, EventReaderId)>>,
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
    /// The step the system asked to be called back at.
    fn deadline(&self) -> Option<u64>;
    /// The cell of its deadline, for a system that asks to be called back.
    fn deadline_cell(&self) -> Option<Arc<AtomicU64>>;
    /// A run alone that failed: drops what it recorded in its writer, if its plan began a
    /// round, the other writers untouched, and takes back the state of the node before its
    /// plan (amendment 24 point 14).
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

/// The fault of an error of the world.
fn fault(error: EcsError) -> TaskFault {
    TaskFault { code: error.code() }
}

/// A parallel node of a system, for the scheduler.
struct ParallelHost(Box<dyn StageTask>);

impl FrameTask for ParallelHost {
    fn plan(&self, input: &PlanInput) -> WorkPlan {
        self.0.plan_at(WorldVersion(input.version))
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        let participant = u32::try_from(ctx.participant().0).map_err(|_| fault(EcsError::Full))?;
        self.0.run_blocks(participant, blocks).map_err(fault)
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
    /// The state before the last plan that ran the node: taken back when its run fails.
    before: Option<Before>,
    /// What the plan failed with: the run gives it as its fault.
    failure: Option<EcsError>,
}

/// What a plan that runs a node sets: what a failure takes back.
#[derive(Clone, Copy)]
struct Seen {
    /// The version of the last run planned, `None` before the first.
    last: Option<u64>,
    version: WorldVersion,
    since: WorldVersion,
    steps: u64,
}

/// What a node had before a plan that ran it: what a failure gives back.
#[derive(Clone, Copy)]
struct Before {
    seen: Seen,
    deadline: u64,
}

/// The node of a parallel system of body `B`.
pub(crate) struct SystemNode<B: SystemBody> {
    world: WorldId,
    rank: NodeRank,
    activation: Activation,
    /// The types of components its queries read or write: what a borrow refused is looked
    /// for in, on the way of a fault.
    components: Box<[(ComponentKey, AccessMode)]>,
    /// The types and resources whose versions wake the system.
    watched: Box<[AccessKey]>,
    /// Whether it reads events: one read of the version of the events ranged.
    watches_events: bool,
    structural: bool,
    /// Whether a parameter is taken whole by one task: the node is one task over the blocks
    /// of its first query.
    single: bool,
    /// The writer the preparation registered, for a node that records changes.
    writer_cell: Option<WriterCell>,
    writer: Option<WriterId>,
    deadline: Option<Arc<AtomicU64>>,
    share: Option<StorageShare>,
    /// What the world tells it of a step abandoned.
    rewind: Arc<NodeRewind>,
    state: AtomicRefCell<NodeState<B::States>>,
}

impl<B: SystemBody> SystemNode<B> {
    /// Whether the system has something to do at `version`: its activation, then one read per
    /// type, resource or event it reads.
    fn due(&self, share: &StorageShare, last: Option<u64>) -> bool {
        let Some(last) = last else {
            return true;
        };
        match self.activation {
            Activation::Always | Activation::EveryStep => return true,
            Activation::AtDeadline => {
                let deadline = self
                    .deadline
                    .as_ref()
                    .map_or(NO_DEADLINE, |cell| cell.load(Ordering::Acquire));
                if deadline <= share.cells.run_versions.steps() {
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
        moved || (self.watches_events && cells.events.ranged() > last)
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
                    system: B::NAME,
                    other: types.name_of(key),
                };
            }
            if mode == AccessMode::Write && written.is_none() {
                written = Some(key);
            }
        }
        EcsError::AccessConflict {
            system: B::NAME,
            other: written.map_or("", |key| types.name_of(key)),
        }
    }

    /// Takes back the state before the last plan that ran the node: what it compares with,
    /// its deadline, the cursors of its inboxes. Nothing when that plan did not run it.
    fn take_back(&self, state: &mut NodeState<B::States>, share: &StorageShare) {
        if let Some(before) = state.before.take() {
            state.seen = before.seen;
            if let Some(cell) = &self.deadline {
                cell.store(before.deadline, Ordering::Release);
            }
            B::rewind(&mut state.states, share);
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

/// One block: the plan of a system without a query, and of a node whose one task gives its
/// fault.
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
        let Ok(mut state) = self.state.try_borrow_mut() else {
            return unbound;
        };
        state.failure = None;
        state.began = false;
        // The step of the last plan was abandoned: the state before it comes back. One plain
        // read when no step was.
        if self.rewind.abandoned(state.seen.last) {
            self.take_back(&mut state, share);
        }
        // What is kept is that of this plan, or nothing: a plan refused or not due never takes
        // back a run before it, which succeeded.
        state.before = None;
        if !self.due(share, state.seen.last) {
            return WorkPlan::default();
        }
        let mut plan = NeedPlan {
            share,
            version,
            work: None,
        };
        if let Err(error) = B::plan(&mut state.states, &mut plan) {
            state.failure = Some(error);
            return unbound;
        }
        // A system without a query is one block.
        let mut work = plan.work.unwrap_or(ONE_BLOCK);
        state.walk = work.blocks;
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
        let deadline = self
            .deadline
            .as_ref()
            .map_or(NO_DEADLINE, |cell| cell.load(Ordering::Acquire));
        state.before = Some(Before {
            seen: state.seen,
            deadline,
        });
        if self.deadline.is_some() {
            // Only a node that asks to be called back writes at its plan: the world takes its
            // deadline back at once when the step is abandoned.
            self.rewind.planned_with_deadline(version.0, deadline);
        }
        state.seen = Seen {
            last: Some(version.0),
            version,
            since: WorldVersion(state.seen.last.unwrap_or(0)),
            steps: share.cells.run_versions.steps(),
        };
        if let Some(cell) = &self.deadline {
            // A run that does not ask again has no deadline.
            cell.store(NO_DEADLINE, Ordering::Release);
        }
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
        // The one task of a node never cut walks every block of its first query.
        let walked = if self.single {
            0..state.walk
        } else {
            blocks.clone()
        };
        let ran = if self.structural {
            let writer = self.writer.ok_or(EcsError::NodeNotBound)?;
            // One call of the body per block: the deferred writer is the block's, so that the
            // key of each record is (rank, block, rank in the block) whatever the cutting.
            blocks.into_iter().try_for_each(|block| {
                let mut ran = Ok(());
                share.write_deferred(writer, participant, block, &mut |deferred| {
                    let ctx = RunCtx {
                        share,
                        version: state.seen.version,
                        since: state.seen.since,
                        blocks: if self.single {
                            walked.clone()
                        } else {
                            block..block.saturating_add(1)
                        },
                        steps: state.seen.steps,
                        writer: Cell::new(Some(deferred)),
                    };
                    ran = B::run(&state.states, &ctx);
                })?;
                ran
            })
        } else {
            let ctx = RunCtx {
                share,
                version: state.seen.version,
                since: state.seen.since,
                blocks: walked,
                steps: state.seen.steps,
                writer: Cell::new(None),
            };
            B::run(&state.states, &ctx)
        };
        ran.map_err(|error| self.task_error(share, error))
    }

    fn bind_to(&mut self, binding: &mut StorageBinding) -> Result<(), EcsError> {
        if binding.world() != self.world {
            return Err(EcsError::BindWrongValue);
        }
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
        if let Some(share) = &self.share {
            self.take_back(&mut state, share);
        }
        dropped
    }

    fn deadline(&self) -> Option<u64> {
        self.deadline.as_deref().and_then(deadline_of)
    }

    fn deadline_cell(&self) -> Option<Arc<AtomicU64>> {
        self.deadline.clone()
    }
}

/// Builds the system of body `B` for `setup`: what `#[system]` writes as its `build`.
///
/// # Errors
///
/// A parameter cannot be built, or two contradict each other (`ecs.access_contradiction`).
pub fn build_system<B: SystemBody>(setup: &SystemSetup<'_>) -> Result<BuiltSystem, EcsError> {
    let mut need = NeedBuild::new(*setup, B::NAME);
    let states = B::build(&mut need)?;
    let NeedBuild {
        accesses,
        readers,
        deadline,
        single_task,
        ..
    } = need;
    accesses.check(B::NAME, setup.types)?;
    let activation = if B::ALWAYS {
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
    let rewind = Arc::new(NodeRewind::new(deadline.clone()));
    let node = SystemNode::<B> {
        world: setup.world,
        rank: setup.rank,
        activation,
        components,
        watched: watched.into_boxed_slice(),
        watches_events,
        structural,
        single: single_task,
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
                steps: 0,
            },
            walk: 0,
            began: false,
            before: None,
            failure: None,
        }),
    };
    Ok(BuiltSystem {
        name: B::NAME,
        module: B::MODULE,
        rank: setup.rank,
        accesses,
        activation,
        node: StageNode::Parallel(Box::new(node)),
        readers,
        world: setup.world,
        stamp: setup.types.stamp(),
        writer,
    })
}

/// What an exclusive system runs: the world in `&mut`.
pub type ExclusiveRun = fn(&mut World) -> Result<(), EcsError>;

/// The node of an exclusive system: a barrier that receives the world.
pub(crate) struct ExclusiveSystem {
    world: WorldId,
    run: ExclusiveRun,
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
        (self.run)(world)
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
            .map_err(fault)?;
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Builds an exclusive system: what `#[system(exclusive)]` writes as its `build`. It declares
/// no access: it is a barrier, alone in the graph while it runs.
///
/// # Errors
///
/// None in this build; the signature is the one of every `build`.
pub fn build_exclusive(
    setup: &SystemSetup<'_>,
    name: &'static str,
    module: &'static str,
    run: ExclusiveRun,
) -> Result<BuiltSystem, EcsError> {
    Ok(BuiltSystem {
        name,
        module,
        rank: setup.rank,
        accesses: AccessList::new(),
        activation: Activation::Always,
        node: StageNode::Exclusive(ExclusiveSystem {
            world: setup.world,
            run,
        }),
        readers: EventReaders::default(),
        world: setup.world,
        stamp: setup.types.stamp(),
        writer: None,
    })
}
