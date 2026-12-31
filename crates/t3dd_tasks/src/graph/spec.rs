//! What a graph is given (§3.7, §4): its nodes in an order of declaration, each with a name,
//! the module that owns it, its band, its affinity, its set of accesses, its constraints of
//! order, its kind, its flag of presence, its origin, the determinism it needs and the GPU
//! version it declares. And the two traits other crates implement for its nodes, what a node
//! plans, and what a run carries in and out.

use core::any::Any;
use core::ops::Range;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use t3dd_base::{ErrorCode, ModuleName};

use crate::participant::{AttachedId, TaskContext};
use crate::queue::Band;

/// A key of access: a number the owner of the stored data gives each thing a node reads or
/// writes (a type of component, a resource, a type of event). Opaque
/// here: the layer below never sees the layer above.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct AccessKey(pub u32);

/// The keys a node reads and writes: two nodes conflict when one writes a key the other reads
/// or writes; two conflicting nodes run in their order of declaration.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AccessSet {
    reads: Vec<AccessKey>,
    writes: Vec<AccessKey>,
}

impl AccessSet {
    /// No access.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `key` to the keys read.
    #[must_use]
    pub fn read(mut self, key: AccessKey) -> Self {
        insert_sorted(&mut self.reads, key);
        self
    }

    /// Adds `key` to the keys written.
    #[must_use]
    pub fn write(mut self, key: AccessKey) -> Self {
        insert_sorted(&mut self.writes, key);
        self
    }

    /// The keys read.
    pub fn reads(&self) -> &[AccessKey] {
        &self.reads
    }

    /// The keys written.
    pub fn writes(&self) -> &[AccessKey] {
        &self.writes
    }
}

/// Adds `key` to the sorted list `keys`, once.
fn insert_sorted(keys: &mut Vec<AccessKey>, key: AccessKey) {
    if let Err(at) = keys.binary_search(&key) {
        keys.insert(at, key);
    }
}

/// A constraint of order, by the place of the other node in `GraphSpec::nodes`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OrderConstraint {
    /// This node runs after that one.
    After(usize),
    /// This node runs before that one.
    Before(usize),
}

/// Where a node comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NodeOrigin {
    /// A system a module declares: a panic in it follows `task.panic.on_system`.
    System,
    /// A node of the template of the step, posed by the engine: a panic in it always stops in
    /// order.
    Template,
}

/// The determinism a node needs (DEC-173).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Determinism {
    /// Identical from one machine to another: it stays on the processor.
    Required,
    /// Free: a GPU version may take its place (from P2).
    Free,
}

/// The GPU version of a node, an identifier its module registers: declared, kept, read, and
/// never chosen in P1 (DEC-173).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GpuVariantId(pub u32);

/// The flag of presence of a module (§3.7): a shared atomic boolean, infrastructure and not
/// game data; its count moves only when it is made and when a graph is compiled. Made once
/// per module by the host of the modules, at its `declare`, absent; set by node S3 alone.
/// `Clone` copies the handle, not the value.
#[derive(Clone, Debug)]
pub struct ModulePresence(Arc<AtomicBool>);

impl ModulePresence {
    /// A flag that says absent.
    pub fn new_absent() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    /// The module is installed: its nodes run.
    pub fn set_present(&self) {
        self.0.store(true, Ordering::Release);
    }

    /// The module stops: its nodes plan nothing, from the next node made ready on.
    pub fn set_absent(&self) {
        self.0.store(false, Ordering::Release);
    }

    /// Whether the module is present: one relaxed load, read by the worker before the plan of
    /// a node.
    #[inline]
    pub fn is_present(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// The work of a parallel node in a run (§3.7, §3.20).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct WorkPlan {
    /// The blocks of this run; 0: nothing to do, the node ends on the spot. Past
    /// `MOST_BLOCKS`, the run fails (`task.graph_too_large`).
    pub blocks: u32,
    /// The rows occupied, when known: what the cost learnt per row is multiplied by. Past
    /// `MOST_ROWS`, the run fails (`task.graph_too_large`).
    pub rows: Option<u32>,
}

/// What a plan is told.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PlanInput {
    /// The participants that may take batches now.
    pub participants: u32,
    /// The version of the step of the node: its base plus its rank.
    pub version: u64,
}

/// What an exclusive node gives back (§3.7, point 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExclusiveOutcome {
    /// The graph goes on.
    Continue,
    /// The final node only: the same graph again for the next step, on the same worker.
    RepeatStep,
    /// The final node only: the input and the report go to the port of end.
    Finish,
    /// Any exclusive node: the run ends now, without the nodes left.
    EndRun,
}

/// What a node refuses at the binding, with its code.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BindError {
    /// Why.
    pub code: ErrorCode,
}

/// A fault a node gives back: the run ends in `RunOutcome::Failed`, the input comes back.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TaskFault {
    /// Why.
    pub code: ErrorCode,
}

/// A parallel node: it holds what it reaches since it was built, and runs a range of
/// blocks; several of its batches run at once on several participants.
///
/// A node is `'static`: the workers that run it outlive any frame of the caller. A node that
/// borrows a datum of the caller is refused by the compiler, never by a check at run time:
///
/// ```compile_fail,E0597
/// # use core::ops::Range;
/// # use t3dd_tasks::{FrameTask, PlanInput, TaskContext, TaskFault, WorkPlan};
/// struct Each<F>(F);
/// impl<F: Fn(Range<u32>) + Send + Sync + 'static> FrameTask for Each<F> {
///     fn plan(&self, _: &PlanInput) -> WorkPlan { WorkPlan { blocks: 1, rows: None } }
///     fn run(&self, _: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
///         (self.0)(blocks);
///         Ok(())
///     }
/// }
/// fn node() -> Box<dyn FrameTask> {
///     let local = vec![1_u32, 2, 3];
///     let read = &local;
///     Box::new(Each(move |blocks: Range<u32>| {
///         let _ = read.get(blocks.start as usize);
///     }))
/// }
/// ```
pub trait FrameTask: Send + Sync + 'static {
    /// The blocks of this run, by the worker that makes the node ready; 0: nothing to do.
    fn plan(&self, input: &PlanInput) -> WorkPlan;
    /// Runs `blocks`.
    ///
    /// # Errors
    ///
    /// A fault ends the run in `RunOutcome::Failed`.
    fn run(&self, ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault>;
    /// Once per run that planned work, by the worker of its last batch, before the nodes
    /// after it are released.
    fn finish(&self) {}
    /// Time 2 (§3.7): takes, once per binding of its graph, what it reaches in `binding`; by
    /// default, nothing. A graph refused by another node is bound again whole at its next try,
    /// with the binding of that try: each call takes anew, in place of what an earlier one took,
    /// and never refuses because an earlier call took already.
    ///
    /// # Errors
    ///
    /// The graph is refused, and given back.
    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        let _ = binding;
        Ok(())
    }
}

/// An exclusive node: a barrier that receives the input of the run in `&mut`.
pub trait ExclusiveTask: Send + Sync + 'static {
    /// Runs, with the input of the run (an empty one for a run without input).
    ///
    /// # Errors
    ///
    /// A fault ends the run in `RunOutcome::Failed`.
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault>;
    /// Time 2 (§3.7): takes, once per binding of its graph, what it reaches in `binding`; by
    /// default, nothing. A graph refused by another node is bound again whole at its next try,
    /// with the binding of that try: each call takes anew, in place of what an earlier one took,
    /// and never refuses because an earlier call took already.
    ///
    /// # Errors
    ///
    /// The graph is refused, and given back.
    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        let _ = binding;
        Ok(())
    }
}

/// The input of a run, moved in and given back through the port (§3.8). An `Any` above all: its
/// owner finds its own type to read through `&dyn Any`, and to write through `as_any_mut`.
pub trait RunInput: Any + Send {
    /// The input as `Any`, for its owner to find its own type.
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// An opaque mark the owner gives each run (its step): what a system suspended after a
    /// panic is listed with. 0 by default.
    fn step_mark(&self) -> u64 {
        0
    }
}

/// The input of a run that has none: what an exclusive node receives then.
pub(crate) struct NoInput;

impl RunInput for NoInput {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The kind of a node.
pub enum NodeKind {
    /// A parallel node.
    Parallel(Box<dyn FrameTask>),
    /// An exclusive node: a barrier.
    Exclusive(Box<dyn ExclusiveTask>),
    /// A milestone: it ends when someone calls `signal_milestone`.
    Milestone,
}

/// A node, as it is declared.
pub struct NodeSpec {
    /// Its name, for the journal, the faults and `task.graph.get`.
    pub name: &'static str,
    /// The module that owns it.
    pub module: ModuleName,
    /// Its band.
    pub band: Band,
    /// The attached thread it runs on, if any: one task per run, in its inbox.
    pub affinity: Option<AttachedId>,
    /// What it reads and writes.
    pub access: AccessSet,
    /// Its constraints of order.
    pub order: Vec<OrderConstraint>,
    /// What it is.
    pub kind: NodeKind,
    /// The flag of presence of its module; `None`: a node of the core of the engine. A
    /// milestone leaves it `None`: it ends by its signal, and the compilation refuses one with a
    /// flag (`task.milestone_with_presence`).
    pub presence: Option<ModulePresence>,
    /// Where it comes from.
    pub origin: NodeOrigin,
    /// The determinism it needs.
    pub determinism: Determinism,
    /// Its GPU version, declared and never chosen in P1.
    pub gpu_variant: Option<GpuVariantId>,
}

impl NodeSpec {
    /// A node of `kind`, in the band `Frame`, without affinity, access, order, presence nor
    /// GPU version, a system of free determinism.
    pub fn new(name: &'static str, module: ModuleName, kind: NodeKind) -> Self {
        Self {
            name,
            module,
            band: Band::Frame,
            affinity: None,
            access: AccessSet::new(),
            order: Vec::new(),
            kind,
            presence: None,
            origin: NodeOrigin::System,
            determinism: Determinism::Free,
            gpu_variant: None,
        }
    }
}

/// The nodes of a graph, in their order of declaration, and its name.
#[derive(Default)]
pub struct GraphSpec {
    /// The name of the graph, as `task.graph.list` shows it: the step
    /// of a track, its service lot, an image.
    pub name: &'static str,
    /// The nodes.
    pub nodes: Vec<NodeSpec>,
}

impl GraphSpec {
    /// The graph `name` of `nodes`, in their order of declaration.
    pub fn new(name: &'static str, nodes: Vec<NodeSpec>) -> Self {
        Self { name, nodes }
    }
}
