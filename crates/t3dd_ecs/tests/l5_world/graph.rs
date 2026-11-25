//! The deferred changes in a graph of the scheduler (docs/design/ecs.md §3.8): systems whose
//! tasks write in the lanes of their participants, then the three nodes of a point of
//! application. The same script gives the same world for any count of workers (zero
//! included), any cutting, any size of chunk and any order of the tasks.

use core::any::Any;
use core::num::NonZeroUsize;
use core::ops::Range;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, RwLock};
use std::time::Instant;

use t3dd_base::{HasErrorCode, ModuleName, NanoDuration};
use t3dd_collections::{BoundedQueue, ContentHash};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::deferred::{ReduceInOrder, SystemId};
use t3dd_ecs::{
    ApplyPoint, EcsError, EntityHandle, FingerprintForm, StorageBinding, StorageShare, World,
    WorldId, WorldSeed, WriterId, apply_nodes, trim_nodes,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, BindError, CompletionPort, CoreOccupancy, ExclusiveOutcome,
    ExclusiveTask, FrameTask, GraphSlot, GraphSpec, NodeKind, NodeRank, NodeSpec, PlanInput,
    PortId, RunInput, RunOutcome, RunReport, Scheduler, SchedulerConfig, TaskContext, TaskFault,
    VersionBase, WorkPlan,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use crate::apply::{Shape, deferred_world, deferred_world_of, item_of, write_step};
use crate::script::{Census, Keys, Mix, act, drawn, record};
use crate::support::{CHUNK_SIZES, Outcome, layout};

/// The bound of time of a lot.
const LIMIT: Duration = Duration::from_secs(120);

/// The pause of the test thread when it finds nothing to run while a lot goes on: it leaves
/// its core to the workers instead of turning empty.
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
/// everything), the probe off, small stacks so that 64 workers fit, the order of the tasks
/// ready together mixed by `seed`.
fn config(workers: u32, seed: Option<u64>) -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = t3dd_tasks::Count::Set(workers);
    // Zero workers: no worker of service either, the calling thread does everything.
    config.service_workers = t3dd_tasks::Count::Set(u32::from(workers > 0));
    config.max_participants = t3dd_tasks::Count::Set(workers + 1);
    config.stack_bytes_frame = 256 << 10;
    config.stack_bytes_service = 256 << 10;
    config.arena_initial_bytes = Some(64 << 10);
    config.graph.shuffle_seed = seed;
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

/// The node of a system that writes the script of each step in its lanes: one block per
/// `shape.rows` items.
struct ScriptNode {
    world: WorldId,
    writer: WriterId,
    system: u32,
    shape: Shape,
    keys: Keys,
    census: Census,
    step: Arc<AtomicU64>,
    share: Option<StorageShare>,
}

impl FrameTask for ScriptNode {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        let blocks = self.shape.items.div_ceil(self.shape.rows);
        // A round refused leaves the node without blocks: the world comes out different.
        let begun = self
            .share
            .as_ref()
            .is_some_and(|share| share.begin_writes(self.writer, blocks).is_ok());
        WorkPlan {
            blocks: if begun { blocks } else { 0 },
            rows: Some(self.shape.items),
        }
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        let share = self.share.as_ref().ok_or(TaskFault {
            code: t3dd_ecs::codes::NODE_NOT_BOUND,
        })?;
        let step = self.step.load(Ordering::Acquire);
        let participant = u32::try_from(ctx.participant().0).map_err(|_| fault(EcsError::Full))?;
        let random = share.random();
        let shape = self.shape;
        self.census.with_live(|known| {
            for block in blocks {
                let start = block * shape.rows;
                let end = (start + shape.rows).min(shape.items);
                let backwards = shape.backwards && block % 2 == 1;
                share
                    .write_deferred(self.writer, participant, block, &mut |deferred| {
                        let mut write = |at: u32| {
                            let item = item_of(self.system, at);
                            let word = drawn(&random, step, item);
                            deferred.at_row(at - start);
                            record(
                                deferred,
                                &self.keys,
                                act(shape.mix, step, item, known, word),
                            );
                        };
                        if backwards {
                            (start..end).rev().for_each(&mut write);
                        } else {
                            (start..end).for_each(&mut write);
                        }
                    })
                    .map_err(fault)?;
            }
            Ok(())
        })
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        let wrong = BindError {
            code: t3dd_ecs::codes::BIND_WRONG_VALUE,
        };
        let binding = binding.downcast_mut::<StorageBinding>().ok_or(wrong)?;
        if binding.world() != self.world {
            return Err(wrong);
        }
        self.share = Some(binding.share());
        Ok(())
    }
}

/// A scheduler and the test thread attached to it as a participant, with its port of end.
pub struct Runner {
    scheduler: Scheduler,
    me: AttachedThread,
    port: PortId,
    keep: Arc<Keep>,
    /// Its workers of frame and the mix of the order of its tasks.
    workers: u32,
    seed: Option<u64>,
}

impl Runner {
    /// A scheduler of `workers` workers of frame, the order of its tasks mixed by `seed`.
    pub fn start(workers: u32, seed: Option<u64>) -> Result<Self, Box<dyn std::error::Error>> {
        let scheduler = Scheduler::start(&config(workers, seed), &one_level(8)?)?;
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
            workers,
            seed,
        })
    }

    /// The places of participants: the lanes a world needs.
    pub fn lanes(&self) -> Result<u32, Box<dyn std::error::Error>> {
        Ok(u32::try_from(self.scheduler.participant_slots())?)
    }

    /// Gives back the slot of a graph whose lots are over: the runner serves another world.
    pub fn release(&self, slot: GraphSlot) -> Result<(), Box<dyn std::error::Error>> {
        Ok(self.scheduler.release_graph_slot(slot)?)
    }

    /// Compiles `spec`, binds it to the storage of `world`, and installs it in a new slot.
    pub fn install(
        &self,
        spec: GraphSpec,
        world: &World,
    ) -> Result<GraphSlot, Box<dyn std::error::Error>> {
        let slot = self.scheduler.reserve_graph_slot()?;
        let compiled = self.scheduler.compile_graph(spec)?;
        let mut binding = world.storage_binding()?;
        let bound = match compiled.bind(&mut binding) {
            Ok(bound) => bound,
            Err(refused) => return Err(format!("not bound: {}", refused.node).into()),
        };
        drop(binding);
        if let Err(refused) = self.scheduler.install_graph(slot, bound) {
            return Err(format!("not installed: {}", refused.error).into());
        }
        Ok(slot)
    }

    /// Runs one lot of `slot` from the base of versions `base` with `input`, waited for from
    /// the test thread, which takes part in it.
    fn lot(
        &mut self,
        slot: GraphSlot,
        base: u64,
        input: Box<dyn RunInput>,
    ) -> Result<Back, Box<dyn std::error::Error>> {
        let ticket =
            match self
                .me
                .run_graph_owned(slot, Band::Frame, VersionBase(base), input, self.port)
            {
                Ok(ticket) => ticket,
                Err(refused) => {
                    return Err(format!("the lot was refused: {}", refused.error).into());
                }
            };
        let started = Instant::now();
        // Pumped by slices, never a wait without end: a lot that hangs fails the test with its
        // message within the bound.
        while self.me.is_done(ticket).is_none() {
            let pumped = self.me.pump(NanoDuration(1_000_000));
            if started.elapsed() > LIMIT {
                return Err("the lot never ended".into());
            }
            if pumped.idle {
                std::thread::sleep(IDLE_PAUSE);
            }
        }
        loop {
            if let Some(back) = self.keep.back.pop() {
                return Ok(back);
            }
            let pumped = self.me.pump(NanoDuration(10_000));
            if started.elapsed() > LIMIT {
                return Err("the port never received the lot".into());
            }
            if pumped.idle {
                std::thread::sleep(IDLE_PAUSE);
            }
        }
    }
}

/// The node that opens the step: its versions run from its own to the node `last`, the one
/// that closes it; the rank of the step taken from `played`.
fn open_node(last: u32, step: Arc<AtomicU64>, played: Arc<AtomicU64>) -> NodeSpec {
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
            step.store(played.load(Ordering::Acquire), Ordering::Release);
            Ok(ExclusiveOutcome::Continue)
        })))),
    )
}

/// The node of the system of rank `1 + system`, which writes the script of `setup`.
fn script_node(
    world: &mut World,
    system: u32,
    setup: Setup,
    census: &Census,
    step: &Arc<AtomicU64>,
) -> Result<NodeSpec, Box<dyn std::error::Error>> {
    let writer = world.add_writer(SystemId(NodeRank(1 + system)))?;
    Ok(NodeSpec::new(
        "test.script",
        MODULE,
        NodeKind::Parallel(Box::new(ScriptNode {
            world: world.id(),
            writer,
            system,
            shape: setup.shape,
            keys: Keys::of(world)?,
            census: census.clone(),
            step: Arc::clone(step),
            share: None,
        })),
    ))
}

/// A world played by a scheduler: its graph installed in a slot of `runner`, its lots run from
/// the test thread. One runner serves the worlds of one count of workers and one mix, one
/// after the other (`Machine::release`).
pub struct Machine<'r> {
    runner: &'r mut Runner,
    slot: GraphSlot,
    /// The world, while no lot runs.
    world: Option<Box<dyn RunInput>>,
    base: u64,
    /// The steps played, and the step a lot ends at.
    played: Arc<AtomicU64>,
    until: Arc<AtomicU64>,
    pub census: Census,
}

/// What a machine runs: its workers and the mix of the order of its tasks (those of its
/// runner), the size of its chunks, the shape of its steps and its count of systems, and the
/// seed of its world.
#[derive(Clone, Copy)]
pub struct Setup {
    pub workers: u32,
    pub seed: Option<u64>,
    pub chunk: u32,
    pub shape: Shape,
    pub systems: u32,
    pub world_seed: WorldSeed,
    /// Whether the world declares the module `other` before `game`: its keys all differ.
    pub other_modules: bool,
}

impl<'r> Machine<'r> {
    /// A world, and the graph of its steps installed in `runner` (of the workers and the mix
    /// of `setup`): the node that opens the step, one node per system, the nodes of
    /// application, and the node that closes the step.
    pub fn new(runner: &'r mut Runner, setup: Setup) -> Result<Self, Box<dyn std::error::Error>> {
        // The setup names the machine the runner is: a message never names another.
        if (runner.workers, runner.seed) != (setup.workers, setup.seed) {
            return Err(format!(
                "a runner of {} workers and mix {:?} for a setup of {} and {:?}",
                runner.workers, runner.seed, setup.workers, setup.seed
            )
            .into());
        }
        let types = crate::support::types_with(setup.other_modules)?;
        let (mut world, census, _) = deferred_world_of(&types, setup.chunk, 0, 1)?;
        world.set_world_seed(setup.world_seed)?;
        world.set_lanes(runner.lanes()?)?;
        let step = Arc::new(AtomicU64::new(0));
        let played = Arc::new(AtomicU64::new(0));
        let until = Arc::new(AtomicU64::new(0));
        let mut spec = GraphSpec { nodes: Vec::new() };
        // The rank of the node that closes the step: the last.
        let types = world.types().clone();
        let apply = apply_nodes(world.id(), &types, ApplyPoint::AfterSimulate);
        let last = 1 + setup.systems + 1 + u32::try_from(apply.stores.len())? + 1;
        spec.nodes
            .push(open_node(last, Arc::clone(&step), Arc::clone(&played)));
        for system in 0..setup.systems {
            spec.nodes
                .push(script_node(&mut world, system, setup, &census, &step)?);
        }
        apply.append_to(&mut spec);
        let mut ran = NodeSet::with_capacity(last + 1);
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
        let slot = runner.install(spec, &world)?;
        Ok(Self {
            runner,
            slot,
            world: Some(Box::new(world)),
            base: 10,
            played,
            until,
            census,
        })
    }

    /// Plays `steps` steps in one lot; none for zero.
    pub fn play(&mut self, steps: u64) -> Result<(), Box<dyn std::error::Error>> {
        if steps == 0 {
            return Ok(());
        }
        let input = self.world.take().ok_or("a lot already runs")?;
        self.until.store(
            self.played.load(Ordering::Acquire) + steps,
            Ordering::Release,
        );
        let back = self.runner.lot(self.slot, self.base, input)?;
        self.base = back.report.version_base_end.0;
        self.world = Some(back.input);
        match back.outcome {
            RunOutcome::Done => Ok(()),
            other => Err(format!("the lot did not end well: {other:?}").into()),
        }
    }

    /// Gives back the slot of the graph: the runner is free for another world.
    pub fn release(self) -> Result<(), Box<dyn std::error::Error>> {
        self.runner.release(self.slot)
    }

    /// The world, between two lots.
    pub fn world(&mut self) -> Result<&mut World, Box<dyn std::error::Error>> {
        Ok(self
            .world
            .as_mut()
            .and_then(|input| input.as_any_mut().downcast_mut::<World>())
            .ok_or("the world is in a lot")?)
    }
}

/// What a world is, for the tests of invariance: its fingerprints and its entities in the
/// order of their creation.
#[derive(PartialEq, Eq, Debug)]
pub struct Sight {
    layout: ContentHash,
    content: ContentHash,
    live: Vec<EntityHandle>,
}

/// What `world` is.
fn sight(world: &World, census: &Census) -> Result<Sight, EcsError> {
    Ok(Sight {
        layout: layout(world)?,
        content: world.fingerprint(FingerprintForm::Content)?,
        live: census.live(),
    })
}

/// The world `setup` gives after `steps` steps, without a scheduler: each step written, then
/// applied by `write_queued_now`.
fn reference(setup: Setup, steps: u64) -> Result<Sight, Box<dyn std::error::Error>> {
    let (mut world, census, writers) = deferred_world(setup.chunk, setup.systems, 1)?;
    world.set_world_seed(setup.world_seed)?;
    let keys = Keys::of(&world)?;
    for step in 0..steps {
        let known = census.live();
        write_step(&mut world, &keys, &writers, step, setup.shape, &known)?;
        world.write_queued_now()?;
    }
    Ok(sight(&world, &census)?)
}

/// The world `setup` gives after `steps` steps played by `runner`, in two lots.
fn played(
    runner: &mut Runner,
    setup: Setup,
    steps: u64,
) -> Result<Sight, Box<dyn std::error::Error>> {
    let mut machine = Machine::new(runner, setup)?;
    machine.play(steps / 2)?;
    machine.play(steps - steps / 2)?;
    let census = machine.census.clone();
    let seen = sight(machine.world()?, &census)?;
    machine.release()?;
    Ok(seen)
}

/// The runner of `setup`: its workers and the mix of the order of its tasks.
fn runner_of(setup: Setup) -> Result<Runner, Box<dyn std::error::Error>> {
    Runner::start(setup.workers, setup.seed)
}

/// The steps of the tests of invariance.
const STEPS: u64 = 12;

/// A setup of `workers`, the rest by default: the whole mix, 160 items per system in blocks
/// of 16 rows, two systems, chunks of 4 KiB.
fn setup(workers: u32) -> Setup {
    Setup {
        workers,
        seed: None,
        chunk: CHUNK_SIZES[0],
        shape: Shape {
            mix: Mix::All,
            items: 160,
            rows: 16,
            lanes: 1,
            backwards: true,
        },
        systems: 2,
        world_seed: WorldSeed([7, 11]),
        other_modules: false,
    }
}

/// The two sizes of block and of chunk of the tests of invariance.
fn sizes() -> [(u32, u32); 2] {
    [(CHUNK_SIZES[0], 8), (CHUNK_SIZES[1], 64)]
}

#[test]
fn same_world_one_and_eight() -> Outcome {
    let expected = reference(setup(1), STEPS)?;
    // The script made a world worth comparing.
    assert!(expected.live.len() > 200, "{}", expected.live.len());
    for workers in [1, 8] {
        let mut runner = Runner::start(workers, None)?;
        assert_eq!(
            played(&mut runner, setup(workers), STEPS)?,
            expected,
            "{workers} workers"
        );
    }
    Ok(())
}

/// The setups of the two sizes of block and of chunk, each with the world it gives.
fn sized(base: Setup) -> Result<Vec<(Setup, Sight)>, Box<dyn std::error::Error>> {
    sizes()
        .into_iter()
        .map(|(chunk, rows)| {
            let mut setup = base;
            setup.chunk = chunk;
            setup.shape.rows = rows;
            Ok((setup, reference(setup, STEPS)?))
        })
        .collect()
}

#[test]
fn same_world_any_machine() -> Outcome {
    let expected = sized(setup(1))?;
    // One runner per count of workers and per mix, for both sizes.
    let machines = [1, 2, 3, 8, 64]
        .map(|workers| (workers, None))
        .into_iter()
        .chain((0..10).map(|seed| (8, Some(seed))));
    for (workers, seed) in machines {
        let mut runner = Runner::start(workers, seed)?;
        for (base, expected) in &expected {
            let mut setup = *base;
            setup.workers = workers;
            setup.seed = seed;
            assert_eq!(
                played(&mut runner, setup, STEPS)?,
                *expected,
                "{workers} workers, seed {seed:?}, {} rows",
                setup.shape.rows
            );
        }
    }
    Ok(())
}

#[test]
fn same_world_zero_workers() -> Outcome {
    let expected = sized(setup(0))?;
    // The same world at 0, then at 1 and 8 workers.
    for workers in [0, 1, 8] {
        let mut runner = Runner::start(workers, None)?;
        for (base, expected) in &expected {
            let mut setup = *base;
            setup.workers = workers;
            assert_eq!(
                played(&mut runner, setup, STEPS)?,
                *expected,
                "{workers} workers, {} rows",
                setup.shape.rows
            );
        }
    }
    Ok(())
}

#[test]
fn world_random_order_independent() -> Outcome {
    let mut base = setup(1);
    base.systems = 3;
    let expected = reference(base, STEPS)?;
    for workers in [1, 2, 8, 64] {
        for seed in 0..10 {
            let mut setup = base;
            setup.workers = workers;
            setup.seed = Some(seed);
            assert_eq!(
                played(&mut runner_of(setup)?, setup, STEPS)?,
                expected,
                "{workers} workers, seed {seed}"
            );
        }
    }
    // The draws shape the world: another seed of the world gives another world.
    let mut other = base;
    other.world_seed = WorldSeed([7, 12]);
    assert_ne!(reference(other, STEPS)?.layout, expected.layout);
    Ok(())
}

#[test]
fn regroup_same_any_machine() -> Outcome {
    let mut base = setup(1);
    base.shape.mix = Mix::Groups;
    let expected = sized(base)?;
    for workers in [1, 8] {
        let mut runner = Runner::start(workers, None)?;
        for (base, expected) in &expected {
            let mut setup = *base;
            setup.workers = workers;
            assert_eq!(
                played(&mut runner, setup, STEPS)?,
                *expected,
                "{workers} workers, {} rows",
                setup.shape.rows
            );
        }
    }
    Ok(())
}

#[test]
fn relation_cleanup_same_any_machine() -> Outcome {
    let mut base = setup(1);
    base.shape.mix = Mix::Links;
    let expected = reference(base, STEPS)?;
    for workers in [1, 2, 3, 8, 64] {
        let mut runner = Runner::start(workers, None)?;
        // Two sets of modules: the keys of the types differ, the world does not.
        for other_modules in [false, true] {
            let mut setup = base;
            setup.workers = workers;
            setup.other_modules = other_modules;
            assert_eq!(
                played(&mut runner, setup, STEPS)?,
                expected,
                "{workers} workers"
            );
        }
    }
    Ok(())
}

#[test]
fn store_replay_allocates_nothing() -> Outcome {
    let mut setup = setup(0);
    setup.shape.mix = Mix::Steady;
    setup.shape.items = 64;
    let mut runner = runner_of(setup)?;
    let mut machine = Machine::new(&mut runner, setup)?;
    // A population first, which the steady script then keeps at its size.
    {
        let world = machine.world()?;
        for at in 0..200_u16 {
            world.create_now(&mut crate::support::Bundle::at(f32::from(at)))?;
        }
    }
    // Warm up: the lanes, the steps of each store, the chunks, the log reach their size.
    for _ in 0..30 {
        machine.play(4)?;
    }
    let mut outcome = Ok(());
    // Zero workers: every node of the lot runs on this thread, the stores included.
    let allocations = allocation_counter::measure(|| {
        outcome = machine.play(4).map_err(|error| error.to_string());
    })
    .count_total;
    outcome?;
    assert_eq!(allocations, 0);
    Ok(())
}

/// A world of `rules` whose ten thousand rows, of a position and of a velocity when
/// `velocity`, were made, then destroyed.
fn emptied_world_of(rules: &t3dd_ecs::EcsRules, velocity: bool) -> Result<World, EcsError> {
    let mut world = World::new(&crate::support::types()?, rules)?;
    let made: Vec<EntityHandle> = (0..10_000_u16)
        .map(|at| {
            world.create_now(&mut crate::support::Bundle {
                velocity: velocity.then_some(crate::support::Velocity { x: 1.0 }),
                ..crate::support::Bundle::at(f32::from(at))
            })
        })
        .collect::<Result<_, _>>()?;
    for entity in made {
        world.destroy_now(entity)?;
    }
    Ok(world)
}

#[test]
fn trim_nodes_give_back_the_emptied_chunks() -> Outcome {
    let mut runner = Runner::start(2, None)?;
    let world = emptied_world_of(&crate::support::rules(CHUNK_SIZES[0]), true)?;
    let before = world.status()?.resident_bytes;
    let types = world.types().clone();
    let mut trim = trim_nodes(world.id(), &types);
    let nodes = trim.take_nodes();
    let count = u32::try_from(nodes.len())?;
    let slot = runner.install(GraphSpec { nodes }, &world)?;
    let back = runner.lot(slot, 10, Box::new(world))?;
    assert!(matches!(back.outcome, RunOutcome::Done));
    let next_base = back.report.version_base_end.0;
    let mut input = back.input;
    let world = input
        .as_any_mut()
        .downcast_mut::<World>()
        .ok_or("the world")?;
    let given = world.take_trimmed_by_nodes();
    assert!(given > 0);
    let left = before
        .checked_sub(given)
        .ok_or("given back more than held")?;
    assert!(world.status()?.resident_bytes <= left);
    // Nothing left past the reserve: a second run gives back nothing, and plans no block.
    let back = runner.lot(slot, next_base, input)?;
    assert!(matches!(back.outcome, RunOutcome::Done));
    let mut input = back.input;
    let world = input
        .as_any_mut()
        .downcast_mut::<World>()
        .ok_or("the world")?;
    assert_eq!(world.take_trimmed_by_nodes(), 0);
    assert_eq!(back.report.nodes_run, 0);
    assert_eq!(back.report.nodes_skipped, count);
    Ok(())
}

#[test]
fn trim_nodes_keep_everything_where_memory_never_returns() -> Outcome {
    let mut runner = Runner::start(2, None)?;
    let mut rules = crate::support::rules(CHUNK_SIZES[0]);
    rules.facts.returns_to_system = false;
    let world = emptied_world_of(&rules, true)?;
    let types = world.types().clone();
    let mut trim = trim_nodes(world.id(), &types);
    let nodes = trim.take_nodes();
    let count = u32::try_from(nodes.len())?;
    let slot = runner.install(GraphSpec { nodes }, &world)?;
    let back = runner.lot(slot, 10, Box::new(world))?;
    assert!(matches!(back.outcome, RunOutcome::Done));
    // A chunk given back would be made again: the nodes leave it to the trim of the world,
    // which gives back only what passes the budget of the memory.
    let mut input = back.input;
    let world = input
        .as_any_mut()
        .downcast_mut::<World>()
        .ok_or("the world")?;
    assert_eq!(world.take_trimmed_by_nodes(), 0);
    assert_eq!(back.report.nodes_skipped, count);
    Ok(())
}

#[test]
fn an_abandoned_step_ends_the_application_it_planned() -> Outcome {
    let setup = setup(2);
    let expected = reference(setup, 1)?;
    let mut runner = Runner::start(setup.workers, None)?;
    let (mut world, census, _) = deferred_world(setup.chunk, 0, 1)?;
    world.set_world_seed(setup.world_seed)?;
    world.set_lanes(runner.lanes()?)?;
    let step = Arc::new(AtomicU64::new(0));
    let types = world.types().clone();
    let apply = apply_nodes(world.id(), &types, ApplyPoint::AfterSimulate);
    // The open node, the systems, the node of plan, then a node that fails: the stores and
    // the log of the application are never reached by the graph.
    let last = 1 + setup.systems + 1;
    let mut spec = GraphSpec { nodes: Vec::new() };
    spec.nodes
        .push(open_node(last, step.clone(), Arc::new(AtomicU64::new(0))));
    for system in 0..setup.systems {
        spec.nodes
            .push(script_node(&mut world, system, setup, &census, &step)?);
    }
    spec.nodes.push(apply.plan);
    spec.nodes.push(NodeSpec::new(
        "test.fail",
        MODULE,
        NodeKind::Exclusive(Box::new(Excl(Box::new(|_, _| Err(fault(EcsError::Busy)))))),
    ));
    let slot = runner.install(spec, &world)?;
    let back = runner.lot(slot, 10, Box::new(world))?;
    assert!(matches!(back.outcome, RunOutcome::Failed { .. }));
    let mut input = back.input;
    let world = input
        .as_any_mut()
        .downcast_mut::<World>()
        .ok_or("the world")?;
    // The step is left: the application it planned ends, whole.
    world.abandon_step();
    assert_eq!(sight(world, &census)?, expected);
    Ok(())
}

/// A world whose 10 000 rows were made then destroyed, a reservation of `promised` rows,
/// then a trim: by the nodes of the trim, or by `World::trim` over the pools. Returns what the
/// trim gave back, and the allocations of `rows` rows made after it.
fn trimmed_after(
    promised: u32,
    rows: u32,
    by_nodes: bool,
) -> Result<(u64, u64), Box<dyn std::error::Error>> {
    let mut world = emptied_world_of(&crate::support::rules(CHUNK_SIZES[0]), false)?;
    let position = crate::support::key::<crate::support::Position>(&world)?;
    if promised > 0 {
        world.reserve_rows(&[position], promised, None)?;
    }
    // The world the lot gives back is read where it is, never replaced by another.
    let mut input;
    let (given, world): (u64, &mut World) = if by_nodes {
        let mut runner = Runner::start(2, None)?;
        let types = world.types().clone();
        let mut trim = trim_nodes(world.id(), &types);
        let slot = runner.install(
            GraphSpec {
                nodes: trim.take_nodes(),
            },
            &world,
        )?;
        let back = runner.lot(slot, 10, Box::new(world))?;
        assert!(matches!(back.outcome, RunOutcome::Done));
        runner.release(slot)?;
        input = back.input;
        let world = input
            .as_any_mut()
            .downcast_mut::<World>()
            .ok_or("the world")?;
        (world.take_trimmed_by_nodes(), world)
    } else {
        let mut report = t3dd_alloc::TrimReport::new();
        world.trim(t3dd_alloc::TrimScope::Pools, &mut report)?;
        (report.total_bytes(), &mut world)
    };
    let mut outcome = Ok(());
    let allocations = allocation_counter::measure(|| {
        outcome = (0..rows).try_for_each(|at| {
            let x = f32::from(u16::try_from(at).map_err(|_| EcsError::Full)?);
            world
                .create_now(&mut crate::support::Bundle::at(x))
                .map(drop)
        });
    })
    .count_total;
    outcome?;
    Ok((given, allocations))
}

#[test]
fn trims_keep_the_chunks_a_reservation_promised() -> Outcome {
    for by_nodes in [true, false] {
        let (without, unreserved) = trimmed_after(0, 5_000, by_nodes)?;
        let (promised, allocations) = trimmed_after(5_000, 5_000, by_nodes)?;
        assert!(
            promised < without,
            "{promised} given back, {without} without a reservation"
        );
        // Every chunk of the 5 000 rows stayed: the rows the reservation announced are made
        // without an allocation; without it, they make their chunks again.
        assert_eq!(allocations, 0, "by the nodes: {by_nodes}");
        assert!(unreserved > 0, "by the nodes: {by_nodes}");
    }
    Ok(())
}

/// One block of a sum in order: the archetype, the group and the rank of its chunk, its rows,
/// and the room its rows are added in.
struct SumBlock {
    archetype: t3dd_ecs::ArchetypeId,
    group: u128,
    chunk: u32,
    rows: Vec<f32>,
    room: RwLock<Vec<f32>>,
}

/// A node that sums the rows of its blocks in order (`ReduceInOrder`), one block per task.
struct SumNode {
    sum: Arc<RwLock<ReduceInOrder<f32>>>,
    blocks: Arc<Vec<SumBlock>>,
    /// The blocks its last plan gave: none when the sum could not begin, which the node that
    /// ends the sum refuses rather than end the sum of an older lot.
    planned: Arc<AtomicU64>,
}

impl FrameTask for SumNode {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        let blocks = u32::try_from(self.blocks.len()).unwrap_or(0);
        let begun = self
            .sum
            .write()
            .is_ok_and(|mut sum| sum.begin(blocks).is_ok());
        let blocks = if begun { blocks } else { 0 };
        self.planned.store(u64::from(blocks), Ordering::Release);
        WorkPlan { blocks, rows: None }
    }

    fn run(&self, _ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        let sum = self.sum.read().map_err(|_| fault(EcsError::Busy))?;
        for block in blocks {
            let at = usize::try_from(block).map_err(|_| fault(EcsError::Full))?;
            let this = self.blocks.get(at).ok_or(fault(EcsError::NoSuchRow))?;
            let mut room = this.room.write().map_err(|_| fault(EcsError::Busy))?;
            room.copy_from_slice(&this.rows);
            sum.write_block(block, this.archetype, this.group, this.chunk, &mut room)
                .map_err(fault)?;
        }
        Ok(())
    }
}

/// The blocks of a sum over three archetypes of `world`, two groups each, some chunks
/// skipped (a filtered query), each of 16 rows.
fn sum_blocks(world: &mut World) -> Result<Vec<SumBlock>, Box<dyn std::error::Error>> {
    let shapes = [
        crate::support::Bundle::at(0.0),
        crate::support::Bundle {
            velocity: Some(crate::support::Velocity { x: 1.0 }),
            ..crate::support::Bundle::at(0.0)
        },
        crate::support::Bundle {
            cell: Some(crate::support::Cell(1)),
            ..crate::support::Bundle::at(0.0)
        },
    ];
    let mut blocks = Vec::new();
    let mut seed = 0x2545_f491_u32;
    for mut shape in shapes {
        let entity = world.create_now(&mut shape)?;
        let archetype = world.place(entity)?.archetype;
        for group in [3_u128, 9] {
            for chunk in [0_u32, 1, 2, 5, 6, 11, 12, 13, 40] {
                let rows = (0..16)
                    .map(|_| {
                        seed ^= seed << 13;
                        seed ^= seed >> 17;
                        seed ^= seed << 5;
                        f32::from(u16::try_from(seed >> 16).unwrap_or(0)) * 1e-3 + 1e-7
                    })
                    .collect::<Vec<f32>>();
                blocks.push(SumBlock {
                    archetype,
                    group,
                    chunk,
                    room: RwLock::new(rows.clone()),
                    rows,
                });
            }
        }
    }
    Ok(blocks)
}

/// The sum of `blocks` written level by level over every rank, without the tree of
/// `ReduceInOrder`: each group its own tree, the groups added in their order.
fn sum_by_levels(blocks: &[SumBlock]) -> Option<f32> {
    let mut total: Option<f32> = None;
    let mut at = 0;
    while let Some(first) = blocks.get(at) {
        let same = blocks
            .iter()
            .skip(at)
            .take_while(|block| block.archetype == first.archetype && block.group == first.group)
            .count();
        let group = blocks.get(at..at + same).unwrap_or(&[]);
        let ranks = group.last().map_or(0, |block| block.chunk as usize + 1);
        let mut level = vec![None; ranks];
        for block in group {
            if let Some(slot) = level.get_mut(block.chunk as usize) {
                *slot = t3dd_ecs::deferred::pairwise(&mut block.rows.clone());
            }
        }
        if let Some(sum) = t3dd_ecs::deferred::pairwise_present(&mut level) {
            total = Some(total.map_or(sum, |total| total + sum));
        }
        at += same;
    }
    total
}

#[test]
fn reduce_in_order_same_in_a_graph_at_any_count_of_workers() -> Outcome {
    let mut expected = None;
    for workers in [0_u32, 1, 8, 64] {
        let mut runner = Runner::start(workers, None)?;
        let mut world = crate::support::world(CHUNK_SIZES[0])?;
        let blocks = Arc::new(sum_blocks(&mut world)?);
        let wanted = sum_by_levels(&blocks).ok_or("a sum")?;
        // The rows added one after the other give another float: the order counts here.
        let in_a_row = blocks
            .iter()
            .flat_map(|block| block.rows.iter())
            .fold(0.0_f32, |total, row| total + row);
        assert_ne!(in_a_row.to_bits(), wanted.to_bits());
        let count = u32::try_from(blocks.len())?;
        let sum = Arc::new(RwLock::new(ReduceInOrder::<f32>::with_capacity(count)));
        let ended = Arc::new(AtomicU64::new(0));
        let end_sum = Arc::clone(&sum);
        let planned = Arc::new(AtomicU64::new(0));
        let end_planned = Arc::clone(&planned);
        let end_bits = Arc::clone(&ended);
        let spec = GraphSpec {
            nodes: vec![
                NodeSpec::new(
                    "test.sum",
                    MODULE,
                    NodeKind::Parallel(Box::new(SumNode {
                        sum: Arc::clone(&sum),
                        blocks: Arc::clone(&blocks),
                        planned: Arc::clone(&planned),
                    })),
                ),
                NodeSpec::new(
                    "test.sum.end",
                    MODULE,
                    NodeKind::Exclusive(Box::new(Excl(Box::new(move |_, _| {
                        // A sum that did not begin is a fault, never the sum of an older lot.
                        if end_planned.load(Ordering::Acquire) != u64::from(count) {
                            return Err(fault(EcsError::Busy));
                        }
                        let mut sum = end_sum.write().map_err(|_| fault(EcsError::Busy))?;
                        let total = sum.finish().map_err(fault)?.ok_or(fault(EcsError::Full))?;
                        end_bits.store(u64::from(total.to_bits()) | 1 << 32, Ordering::Release);
                        Ok(ExclusiveOutcome::Continue)
                    })))),
                ),
            ],
        };
        let slot = runner.install(spec, &world)?;
        let mut input: Box<dyn RunInput> = Box::new(world);
        let mut base = 10;
        // Warm: the second lot runs on the room of the first.
        for lot in 0..2 {
            ended.store(0, Ordering::Release);
            planned.store(0, Ordering::Release);
            let mut back = None;
            let allocations = allocation_counter::measure(|| {
                back = Some(runner.lot(slot, base, input));
            })
            .count_total;
            let back = back.ok_or("a lot")??;
            assert!(matches!(back.outcome, RunOutcome::Done));
            base = back.report.version_base_end.0;
            input = back.input;
            let bits = ended.load(Ordering::Acquire);
            assert_eq!(bits >> 32, 1, "{workers} workers: the sum ended");
            let total = u32::try_from(bits & u64::from(u32::MAX))?;
            // The same to the bit as the tree written level by level, at any count of workers.
            assert_eq!(total, wanted.to_bits(), "{workers} workers");
            assert_eq!(*expected.get_or_insert(total), total);
            // On zero workers every task runs on this thread: a warm sum allocates nothing.
            if workers == 0 && lot == 1 {
                assert_eq!(allocations, 0);
            }
        }
        runner.release(slot)?;
    }
    Ok(())
}
