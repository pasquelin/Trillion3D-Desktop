//! A scheduler of real workers, and the graph of a step of a world played on it, as the
//! template of the step makes it for a family of several passes per step (docs/design/ecs.md
//! amendment 24 point 4, `frame.md` amendment 10 point 36): the node that opens the step, one
//! node per pass of each system, the passes one after the other, the nodes of the point of
//! application, and the node that closes the step. The world is prepared for the systems of the
//! graph (`World::prepare_systems`), then bound, as the binder of a track does.

use core::num::NonZeroUsize;
use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use t3dd_base::{HasErrorCode, ModuleName, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{
    ApplyPoint, EcsError, GraphSlot, GraphSystems, SystemDecl, SystemSetup, World, apply_nodes,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, BoundGraph, CompiledGraph, CompletionPort, CoreOccupancy,
    Count, ExclusiveOutcome, ExclusiveTask, GraphSpec, NodeKind, NodeRank, NodeSpec, PortId,
    RunInput, RunOutcome, RunReport, Scheduler, SchedulerConfig, TaskContext, TaskFault,
    VersionBase,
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
fn world_back(input: &mut dyn RunInput) -> Result<&mut World, &'static str> {
    world_of(input).map_err(|_| "the world")
}

/// Takes part in the work of the scheduler from `me`, `budget` at a time, until `ready` gives
/// a value; `late` once the bound of time from `started` is passed.
fn wait_for<T>(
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
fn bound_to(world: &World, graph: CompiledGraph) -> Result<BoundGraph, Box<dyn std::error::Error>> {
    let mut binding = world.storage_binding()?;
    Ok(graph
        .bind(&mut binding)
        .map_err(|refused| format!("not bound: {}: {}", refused.node, refused.error.code))?)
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
    scheduler: Scheduler,
    me: AttachedThread,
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
    fn lanes(&self) -> Result<u32, Box<dyn std::error::Error>> {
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

/// A graph compiled: its nodes, its systems gathered for the preparation of the world, and the
/// counts of the steps it plays.
struct Compiled {
    spec: GraphSpec,
    systems: GraphSystems,
    played: Arc<AtomicU64>,
    until: Arc<AtomicU64>,
}

/// The graph of a step of the world `world` (its identity and its types): the node that opens
/// the step; then, for each pass from 0 to `passes` − 1, one node of each system of `family`,
/// built for that pass, the ranks pass after pass (every node of the pass k before those of
/// the pass k + 1); the nodes of the point of application; the node that closes the step and
/// repeats it until the steps of the lot are played. Its systems checked as one graph.
fn compile_passes(
    world: t3dd_ecs::WorldId,
    types: &t3dd_ecs::FrozenTypes,
    family: &[&'static SystemDecl],
    passes: u32,
) -> Result<Compiled, EcsError> {
    let to_u32 = |count: usize| u32::try_from(count).map_err(|_| EcsError::Full);
    let mut spec = GraphSpec::new("test.step", Vec::new());
    let mut systems = GraphSystems::new(world, types);
    for pass in 0..passes {
        for decl in family {
            let rank = NodeRank(to_u32(spec.nodes.len())? + 1);
            let setup = SystemSetup::new(world, types, rank).with_pass(pass);
            let built = decl.build_for(&setup)?;
            systems.add(rank, decl, &built)?;
            spec.nodes.push(built.into_node_spec());
        }
    }
    systems.check()?;
    apply_nodes(world, types, ApplyPoint::AfterSimulate).append_to(&mut spec);
    // The rank of the node that closes the step: after the one that opens it and the passes.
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

/// A world played by a scheduler: its graph installed in a slot of the runner.
pub struct Machine<'r> {
    runner: &'r mut Runner,
    world: Option<Box<dyn RunInput>>,
    slot: t3dd_tasks::GraphSlot,
    base: u64,
    played: Arc<AtomicU64>,
    until: Arc<AtomicU64>,
}

impl<'r> Machine<'r> {
    /// The world `world` and the graph of the systems of `family` in `passes` passes per step
    /// (`compile_passes`), the world prepared, then bound and installed in `runner`.
    pub fn with_passes(
        runner: &'r mut Runner,
        mut world: World,
        family: &[&'static SystemDecl],
        passes: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        world.set_lanes(runner.lanes()?)?;
        let slot = runner.scheduler.reserve_graph_slot()?;
        let types = world.types().clone();
        let compiled = compile_passes(world.id(), &types, family, passes)?;
        world.prepare_systems(GraphSlot(0), &compiled.systems)?;
        let bound = bound_to(&world, runner.scheduler.compile_graph(compiled.spec)?)?;
        runner
            .scheduler
            .install_graph(slot, bound)
            .map_err(|refused| format!("not installed: {}", refused.error))?;
        // The base of the first step after the boundary of the world.
        let base = world.version().0 + 1;
        Ok(Self {
            runner,
            world: Some(Box::new(world)),
            slot,
            base,
            played: compiled.played,
            until: compiled.until,
        })
    }

    /// Plays `steps` steps in one lot.
    pub fn play(&mut self, steps: u64) -> Result<(), Box<dyn std::error::Error>> {
        let mut input = self.world.take().ok_or("a lot already runs")?;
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
        match back.outcome {
            RunOutcome::Done => Ok(()),
            other => Err(format!("the lot did not end well: {other:?}").into()),
        }
    }

    /// The world, between two lots.
    pub fn world(&mut self) -> Result<&mut World, Box<dyn std::error::Error>> {
        let input = self.world.as_mut().ok_or("the world is in a lot")?;
        Ok(world_back(&mut **input)?)
    }
}
