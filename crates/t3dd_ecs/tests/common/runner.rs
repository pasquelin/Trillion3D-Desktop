//! A scheduler of real workers, and the graph of a step of a world played on it, as the
//! template of the step makes it (docs/design/ecs.md amendment 24 points 3 and 4, `frame.md`
//! amendment 10 point 36): the node that opens the step; the systems of the phase that
//! simulates, one node per pass of each, the passes one after the other with the edge of order
//! from each node of a pass to each node of the next; the nodes of its point of application;
//! the systems that react and their own point when there are some; and the node that closes
//! the step. The world is prepared for the systems of the graph (`World::prepare_systems`),
//! then bound, as the binder of a track does. One bench, read by the tests of the lots L6a and
//! L6b.

use core::num::NonZeroUsize;
use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use t3dd_base::{HasErrorCode, ModuleName, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{
    ApplyPoint, AuthorityCheck, EcsError, GraphSlot, GraphSystems, SystemDecl, SystemSetup, World,
    apply_nodes,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, BindRefused, BoundGraph, CompiledGraph, CompletionPort,
    CoreOccupancy, Count, ExclusiveOutcome, ExclusiveTask, GraphSpec, NodeKind, NodeRank, NodeSpec,
    OrderConstraint, PortId, RunInput, RunOutcome, RunReport, Scheduler, SchedulerConfig,
    TaskContext, TaskFault, VersionBase,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// The bound of time of a lot.
const LIMIT: Duration = Duration::from_secs(120);

/// The pause of the test thread when it finds nothing to run while a lot goes on.
const IDLE_PAUSE: Duration = Duration::from_micros(50);

/// The module of the nodes of the tests.
const MODULE: ModuleName = ModuleName("test");

/// A machine of `cores` cores of one level, given rather than read.
fn one_level(cores: u16) -> Result<CpuTopology, Box<dyn std::error::Error>> {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", cores)],
        128,
        16_384,
    );
    Ok(CpuTopology::from_description(&description)?)
}

/// The settings of a scheduler of `workers` workers of frame (zero: the calling thread does
/// everything), the probe off, small stacks.
fn config(workers: u32) -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = Count::Set(workers);
    config.service_workers = Count::Set(u32::from(workers > 0));
    config.max_participants = Count::Set(workers + 1);
    config.stack_bytes_frame = 256 << 10;
    config.stack_bytes_service = 256 << 10;
    config.arena_initial_bytes = Some(64 << 10);
    config
}

/// What a lot gave back.
struct Back {
    input: Box<dyn RunInput>,
    report: RunReport,
    outcome: RunOutcome,
}

/// A port of end that keeps what comes back.
struct Keep {
    back: BoundedQueue<Back>,
}

impl CompletionPort for Keep {
    fn finish(&self, input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome) {
        let _ = self.back.push(Back {
            input,
            report: *report,
            outcome,
        });
    }
}

/// The fault of an error of the world.
fn fault(error: EcsError) -> TaskFault {
    TaskFault { code: error.code() }
}

/// The world of the input of a run.
fn world_of(input: &mut dyn RunInput) -> Result<&mut World, TaskFault> {
    input.as_any_mut().downcast_mut::<World>().ok_or(TaskFault {
        code: t3dd_ecs::codes::NODE_INPUT_NOT_WORLD,
    })
}

/// The world a lot gave back, read where it is.
pub fn world_back(input: &mut dyn RunInput) -> Result<&mut World, &'static str> {
    world_of(input).map_err(|_| "the world")
}

/// Takes part in the work of the scheduler from `me`, `budget` at a time, until `ready` gives
/// a value; `late` once the bound of time from `started` is passed.
pub fn wait_for<T>(
    me: &mut AttachedThread,
    started: Instant,
    budget: NanoDuration,
    late: &'static str,
    mut ready: impl FnMut(&AttachedThread) -> Result<Option<T>, Box<dyn std::error::Error>>,
) -> Result<T, Box<dyn std::error::Error>> {
    loop {
        if let Some(value) = ready(&*me)? {
            return Ok(value);
        }
        let pumped = me.pump(budget);
        if started.elapsed() > LIMIT {
            return Err(late.into());
        }
        if pumped.idle {
            std::thread::sleep(IDLE_PAUSE);
        }
    }
}

/// `graph` bound to the storage of `world`, the binding given back once bound.
pub fn bound_to(
    world: &World,
    graph: CompiledGraph,
) -> Result<BoundGraph, Box<dyn std::error::Error>> {
    let mut binding = world.storage_binding()?;
    Ok(graph
        .bind(&mut binding)
        .map_err(|refused| format!("not bound: {}: {}", refused.node, refused.error.code))?)
}

/// The refusal of `graph` by the storage of `world`, the binding given back once refused;
/// `why` if the graph binds.
pub fn refused_by(
    world: &World,
    graph: CompiledGraph,
    why: &'static str,
) -> Result<BindRefused, Box<dyn std::error::Error>> {
    let mut binding = world.storage_binding()?;
    Ok(graph.bind(&mut binding).err().ok_or(why)?)
}

/// An exclusive node of a closure.
struct Excl(Box<ExclRun>);

/// What an exclusive node of a closure runs.
type ExclRun = dyn Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync;

impl ExclusiveTask for Excl {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        (self.0)(ctx, input)
    }
}

/// A scheduler and the test thread attached to it as a participant, with its port of end.
pub struct Runner {
    pub scheduler: Scheduler,
    pub me: AttachedThread,
    port: PortId,
    keep: Arc<Keep>,
}

impl Runner {
    /// A scheduler of `workers` workers of frame.
    pub fn start(workers: u32) -> Result<Self, Box<dyn std::error::Error>> {
        let scheduler = Scheduler::start(&config(workers), &one_level(8)?)?;
        let me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let keep = Arc::new(Keep {
            back: BoundedQueue::new(NonZeroUsize::MIN.saturating_add(3)),
        });
        let port = scheduler.register_port(keep.clone())?;
        Ok(Self {
            scheduler,
            me,
            port,
            keep,
        })
    }

    /// The places of participants: the lanes a world needs.
    pub fn lanes(&self) -> Result<u32, Box<dyn std::error::Error>> {
        Ok(u32::try_from(self.scheduler.participant_slots())?)
    }

    /// Runs one lot of `slot` from the base of versions `base` with `input`, waited for from
    /// the test thread, which takes part in it.
    fn lot(
        &mut self,
        slot: t3dd_tasks::GraphSlot,
        base: u64,
        input: Box<dyn RunInput>,
    ) -> Result<Back, Box<dyn std::error::Error>> {
        let ticket = self
            .me
            .run_graph_owned(slot, Band::Frame, VersionBase(base), input, self.port)
            .map_err(|refused| format!("the lot was refused: {}", refused.error))?;
        let started = Instant::now();
        wait_for(
            &mut self.me,
            started,
            NanoDuration(1_000_000),
            "the lot never ended",
            |me| Ok(me.is_done(ticket)),
        )?;
        let keep = &self.keep;
        wait_for(
            &mut self.me,
            started,
            NanoDuration(10_000),
            "the port never received the lot",
            |_| Ok(keep.back.pop()),
        )
    }
}

/// The node that opens the step: its versions run from its own to the node `last`.
fn open_node(last: u32) -> NodeSpec {
    NodeSpec::new(
        "test.open",
        MODULE,
        NodeKind::Exclusive(Box::new(Excl(Box::new(move |ctx, input| {
            let world = world_of(input)?;
            world
                .open_step(VersionRange {
                    start: WorldVersion(ctx.version()),
                    end: WorldVersion(ctx.version() + u64::from(last)),
                })
                .map_err(fault)?;
            Ok(ExclusiveOutcome::Continue)
        })))),
    )
}

/// What the graph of a step holds, and what its systems are built for.
#[derive(Clone, Copy)]
pub struct Shape<'a> {
    /// The systems of the phase that simulates.
    pub simulate: &'a [&'static SystemDecl],
    /// The passes of the phase that simulates in a step: one node of each of its systems per
    /// pass, built for it (`SystemSetup::pass`).
    pub passes: u32,
    /// The systems that react, after the point of application of the phase that simulates,
    /// with their own point after them when there are some.
    pub react: &'a [&'static SystemDecl],
    /// Whether the graph is the resimulation of a track in the scope `marked`.
    pub resim: bool,
}

impl<'a> Shape<'a> {
    /// The systems of `simulate` in one pass, out of a resimulation.
    pub fn of(simulate: &'a [&'static SystemDecl]) -> Self {
        Self {
            simulate,
            passes: 1,
            react: &[],
            resim: false,
        }
    }
}

/// The systems and the graph of a world compiled: the nodes, the systems gathered for the
/// preparation of the world, and the counts of the steps it plays.
pub struct Compiled {
    pub spec: GraphSpec,
    pub systems: GraphSystems,
    played: Arc<AtomicU64>,
    until: Arc<AtomicU64>,
}

/// The graph of a step of the world `world` (its identity and its types) of the systems
/// `decls`, in this order (`Shape::of`), for a world that is its own authority.
pub fn compile(
    world: t3dd_ecs::WorldId,
    types: &t3dd_ecs::FrozenTypes,
    decls: &[&'static SystemDecl],
) -> Result<Compiled, EcsError> {
    compile_shape(world, types, AuthorityCheck::Off, Shape::of(decls))
}

/// The graph of a step of the world `world` of the shape `shape`, its systems built for the
/// mode of authority `authority`: the node that opens the step; the systems of the phase that
/// simulates, pass after pass, each node of a pass after each node of the pass before; the
/// nodes of its point of application; the systems that react and their own point; the node
/// that closes the step and repeats it until the steps of the lot are played. Each node's rank
/// is its place in the graph. A system the world leaves out (`BuiltSystem::left_out`, the rule
/// a `TestWorld` reads too) takes no place: it is listed (`GraphSystems::left_out`), and the
/// next system is built at its rank. Its systems checked as one graph.
pub fn compile_shape(
    world: t3dd_ecs::WorldId,
    types: &t3dd_ecs::FrozenTypes,
    authority: AuthorityCheck,
    shape: Shape<'_>,
) -> Result<Compiled, EcsError> {
    let to_u32 = |count: usize| u32::try_from(count).map_err(|_| EcsError::Full);
    // Each phase: its systems, its passes, then the nodes of its point of application;
    // `react` only when it has systems.
    let mut phases = vec![(shape.simulate, shape.passes, ApplyPoint::AfterSimulate)];
    if !shape.react.is_empty() {
        phases.push((shape.react, 1, ApplyPoint::AfterReact));
    }
    // The nodes of the phases first, each at its rank (one plus its place, after the node that
    // opens the step, so that its rank is its place in the graph); the node that opens is put
    // before them once their count is known.
    let mut spec = GraphSpec::new("test.step", Vec::new());
    let mut systems = GraphSystems::new(world, types);
    for (decls, passes, point) in phases {
        let mut before: Vec<usize> = Vec::new();
        for pass in 0..passes {
            let mut this = Vec::with_capacity(decls.len());
            for decl in decls {
                let place = spec.nodes.len() + 1;
                let rank = NodeRank(to_u32(place)?);
                let setup = SystemSetup::new(world, types, rank)
                    .with_pass(pass)
                    .with_resim(shape.resim)
                    .with_authority(authority);
                let built = decl.build_for(&setup)?;
                systems.add(rank, decl, &built)?;
                if built.left_out() {
                    continue;
                }
                let mut node = built.into_node_spec();
                // The edge of the template from a pass to the next.
                node.order
                    .extend(before.iter().map(|&at| OrderConstraint::After(at)));
                spec.nodes.push(node);
                this.push(place);
            }
            before = this;
        }
        apply_nodes(world, types, point, authority).append_to(&mut spec);
    }
    systems.check()?;
    // The rank of the node that closes the step: after the one that opens it and the phases.
    let last = to_u32(spec.nodes.len())? + 1;
    spec.nodes.insert(0, open_node(last));
    let played = Arc::new(AtomicU64::new(0));
    let until = Arc::new(AtomicU64::new(0));
    let mut ran = NodeSet::for_graph(GraphSlot(0), last + 1);
    for rank in 0..=last {
        ran.insert(NodeRank(rank));
    }
    let close_played = Arc::clone(&played);
    let close_until = Arc::clone(&until);
    spec.nodes.push(NodeSpec::new(
        "test.close",
        MODULE,
        NodeKind::Exclusive(Box::new(Excl(Box::new(move |ctx, input| {
            let world = world_of(input)?;
            let start = ctx.version() - u64::from(last);
            world.written_in(
                VersionRange {
                    start: WorldVersion(start),
                    end: WorldVersion(ctx.version()),
                },
                &ran,
            );
            let played = close_played.fetch_add(1, Ordering::AcqRel) + 1;
            Ok(if played < close_until.load(Ordering::Acquire) {
                ExclusiveOutcome::RepeatStep
            } else {
                ExclusiveOutcome::Finish
            })
        })))),
    ));
    Ok(Compiled {
        spec,
        systems,
        played,
        until,
    })
}

/// Compiles the graph of `shape` for `world` (`compile_shape`), its systems built for the mode
/// of authority the world is in, prepares the world for it, binds it and installs it in
/// `slot`; the counts of the steps it plays.
pub fn install(
    runner: &Runner,
    slot: t3dd_tasks::GraphSlot,
    world: &mut World,
    shape: Shape<'_>,
) -> Result<(Arc<AtomicU64>, Arc<AtomicU64>), Box<dyn std::error::Error>> {
    let types = world.types().clone();
    let compiled = compile_shape(world.id(), &types, world.authority_check(), shape)?;
    world.prepare_systems(GraphSlot(0), &compiled.systems)?;
    let bound = bound_to(world, runner.scheduler.compile_graph(compiled.spec)?)?;
    runner
        .scheduler
        .install_graph(slot, bound)
        .map_err(|refused| format!("not installed: {}", refused.error))?;
    Ok((compiled.played, compiled.until))
}

/// A world played by a scheduler: its graph installed in a slot of the runner.
pub struct Machine<'r> {
    pub runner: &'r mut Runner,
    pub slot: t3dd_tasks::GraphSlot,
    pub world: Option<Box<dyn RunInput>>,
    base: u64,
    pub played: Arc<AtomicU64>,
    pub until: Arc<AtomicU64>,
}

impl<'r> Machine<'r> {
    /// The world `world` and the graph of its systems `decls` (`Shape::of`).
    pub fn new(
        runner: &'r mut Runner,
        world: World,
        decls: &[&'static SystemDecl],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::with_shape(runner, world, Shape::of(decls))
    }

    /// The world `world` and the graph of `shape`, compiled for the mode of authority of the
    /// world, the world prepared, then bound and installed in `runner`.
    pub fn with_shape(
        runner: &'r mut Runner,
        mut world: World,
        shape: Shape<'_>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        world.set_lanes(runner.lanes()?)?;
        let slot = runner.scheduler.reserve_graph_slot()?;
        let (played, until) = install(runner, slot, &mut world, shape)?;
        // The base of the first step after the boundary of the world.
        let base = world.version().0 + 1;
        Ok(Self {
            runner,
            slot,
            world: Some(Box::new(world)),
            base,
            played,
            until,
        })
    }

    /// Plays `steps` steps in one lot.
    pub fn play(&mut self, steps: u64) -> Result<(), Box<dyn std::error::Error>> {
        match self.play_to_end(steps)? {
            RunOutcome::Done => Ok(()),
            other => Err(format!("the lot did not end well: {other:?}").into()),
        }
    }

    /// Plays `steps` steps in one lot; how it ended.
    pub fn play_to_end(&mut self, steps: u64) -> Result<RunOutcome, Box<dyn std::error::Error>> {
        if steps == 0 {
            return Ok(RunOutcome::Done);
        }
        let mut input = self.world.take().ok_or("a lot already runs")?;
        // A step played on the world between two lots (a system run alone) moved its
        // boundary: the lot starts after it.
        let boundary = world_back(&mut *input)?.version().0;
        self.base = self.base.max(boundary + 1);
        self.until.store(
            self.played.load(Ordering::Acquire) + steps,
            Ordering::Release,
        );
        let back = self.runner.lot(self.slot, self.base, input)?;
        // The next step starts after the version of the boundary the last one left.
        self.base = back.report.version_base_end.0 + 1;
        self.world = Some(back.input);
        Ok(back.outcome)
    }

    /// The world, between two lots.
    pub fn world(&mut self) -> Result<&mut World, Box<dyn std::error::Error>> {
        let input = self.world.as_mut().ok_or("the world is in a lot")?;
        Ok(world_back(&mut **input)?)
    }

    /// Gives back the slot of the graph: the runner serves another world.
    pub fn release(self) -> Result<(), Box<dyn std::error::Error>> {
        Ok(self.runner.scheduler.release_graph_slot(self.slot)?)
    }
}
