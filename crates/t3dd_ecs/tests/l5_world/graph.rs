//! The deferred changes in a graph of the scheduler (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8): systems whose
//! tasks write in the lanes of their participants, then the three nodes of a point of
//! application. The same script gives the same world for any count of workers (zero
//! included), any cutting, any size of chunk and any order of the tasks. The scheduler, its
//! lots and the nodes that open and close a step are those of the bench of a step, written
//! once (`tests/common/runner.rs`).

use core::any::Any;
use core::ops::Range;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::TEST_MODULE;
use t3dd_base::test_support::allocations_of;

use t3dd_alloc::{TrimReport, TrimScope};

use t3dd_collections::ContentHash;
use t3dd_ecs::deferred::{ReduceInOrder, SystemId};
use t3dd_ecs::test_support::trim_store_walks;
use t3dd_ecs::{
    ApplyNodes, ApplyPoint, EcsError, EntityHandle, FingerprintForm, RoomToFree, StorageBinding,
    StorageShare, World, WorldId, WorldSeed, WriterId, apply_nodes, trim_nodes,
};
use t3dd_tasks::{
    BindError, ExclusiveOutcome, FrameTask, GraphSpec, NodeKind, NodeRank, NodeSpec, PlanInput,
    RunInput, RunOutcome, TaskContext, TaskFault, WorkPlan,
};

use crate::apply::{Shape, deferred_world, deferred_world_of, item_of, write_block, write_step};
use crate::script::{Census, Keys, Mix, act, drawn};
use crate::support::CHUNK_SIZES;
use runner::{Machine, Runner, close_node, exclusive_node, fault, world_back};

#[path = "../common/emptied.rs"]
mod emptied;

#[path = "../common/runner.rs"]
#[expect(
    dead_code,
    reason = "the bench of a step is shared by the tests of the deferred changes, of the systems and of the placement; these build their graphs by hand and read only its scheduler, its lots, its machine and its nodes that open and close a step"
)]
mod runner;

/// The node of a system that writes the script of each step in its lanes: one block per
/// `shape.rows` items.
struct ScriptNode {
    world: WorldId,
    /// The freeze of the types its keys were found in.
    stamp: u64,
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
            let act_of = |at: u32| {
                let item = item_of(self.system, at);
                act(shape.mix, step, item, known, drawn(&random, step, item))
            };
            for block in blocks {
                share
                    .write_deferred(self.writer, participant, block, &mut |deferred| {
                        write_block(deferred, &self.keys, shape, block, &act_of);
                    })
                    .map_err(fault)?;
            }
            Ok(())
        })
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        self.share = Some(StorageBinding::for_node(binding, self.world, self.stamp)?.share());
        Ok(())
    }
}

/// The nodes of the application of `world` after the simulation.
fn apply_after_simulate(world: &World) -> ApplyNodes {
    apply_nodes(
        world.id(),
        world.types(),
        ApplyPoint::AfterSimulate,
        world.authority_check(),
    )
}

/// The node that opens the step: its versions run from its own to the node `last`, the one
/// that closes it; the rank of the step taken from `played`.
fn open_node(last: u32, step: Arc<AtomicU64>, played: Arc<AtomicU64>) -> NodeSpec {
    runner::open_node(last, move || {
        step.store(played.load(Ordering::Acquire), Ordering::Release);
    })
}

/// The node of the system of rank `1 + system`, which writes the script of `setup`.
fn script_node(
    world: &mut World,
    system: u32,
    setup: Setup,
    census: &Census,
    step: &Arc<AtomicU64>,
) -> Outcome<NodeSpec> {
    let writer = world.add_writer(SystemId(NodeRank(1 + system)))?;
    Ok(NodeSpec::new(
        "test.script",
        TEST_MODULE,
        NodeKind::Parallel(Box::new(ScriptNode {
            world: world.id(),
            stamp: world.types().stamp(),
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

/// A world of `setup` played by `runner` (of the workers and the mix of `setup`), and the
/// census of its entities: the graph of its steps installed, the node that opens the step, one
/// node per system, the nodes of application, and the node that closes the step. One runner
/// serves the worlds of one count of workers and one mix, one after the other
/// (`Machine::release`).
fn script_machine(runner: &mut Runner, setup: Setup) -> Outcome<(Machine<'_>, Census)> {
    // The setup names the machine the runner is: a message never names another.
    if runner.machine() != (setup.workers, setup.seed) {
        return Err(format!(
            "a runner of {:?} for a setup of {} workers and mix {:?}",
            runner.machine(),
            setup.workers,
            setup.seed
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
    let mut spec = GraphSpec::new("test.steps", Vec::new());
    let apply = apply_after_simulate(&world);
    // The rank of the node that closes the step: the last.
    let last = 1 + setup.systems + 1 + u32::try_from(apply.stores.len())? + 1;
    spec.nodes
        .push(open_node(last, Arc::clone(&step), Arc::clone(&played)));
    for system in 0..setup.systems {
        spec.nodes
            .push(script_node(&mut world, system, setup, &census, &step)?);
    }
    apply.append_to(&mut spec);
    spec.nodes
        .push(close_node(last, Arc::clone(&played), Arc::clone(&until)));
    let slot = install_spec(runner, spec, &world)?;
    Ok((Machine::in_slot(runner, slot, world, played, until), census))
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
        layout: world.fingerprint(FingerprintForm::Layout)?,
        content: world.fingerprint(FingerprintForm::Content)?,
        live: census.live(),
    })
}

/// The world `setup` gives after `steps` steps, without a scheduler: each step written, then
/// applied by `write_queued_now`.
fn reference(setup: Setup, steps: u64) -> Outcome<Sight> {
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
fn played(runner: &mut Runner, setup: Setup, steps: u64) -> Outcome<Sight> {
    let (mut machine, census) = script_machine(runner, setup)?;
    machine.play(steps / 2)?;
    machine.play(steps - steps / 2)?;
    let seen = sight(machine.world()?, &census)?;
    machine.release()?;
    Ok(seen)
}

/// `spec`, a graph built by hand, bound to the storage of `world` and installed in a new slot
/// of `runner`.
fn install_spec(runner: &Runner, spec: GraphSpec, world: &World) -> Outcome<t3dd_tasks::GraphSlot> {
    let slot = runner.scheduler.reserve_graph_slot()?;
    runner.install_in(slot, spec, world)?;
    Ok(slot)
}

/// The runner of `setup`: its workers and the mix of the order of its tasks.
fn runner_of(setup: Setup) -> Outcome<Runner> {
    Runner::mixed(setup.workers, setup.seed)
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
        let mut runner = Runner::start(workers)?;
        assert_eq!(
            played(&mut runner, setup(workers), STEPS)?,
            expected,
            "{workers} workers"
        );
    }
    Ok(())
}

/// The setups of the two sizes of block and of chunk, each with the world it gives.
fn sized(base: Setup) -> Outcome<Vec<(Setup, Sight)>> {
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

/// Each world of `expected` (`sized`) played on one runner of `workers` workers, the order of
/// its tasks mixed by `seed`: the same world as the one expected, at each size.
fn same_sized(expected: &[(Setup, Sight)], workers: u32, seed: Option<u64>) -> Outcome {
    let mut runner = Runner::mixed(workers, seed)?;
    for (base, expected) in expected {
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
    Ok(())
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
        same_sized(&expected, workers, seed)?;
    }
    Ok(())
}

#[test]
fn same_world_zero_workers() -> Outcome {
    let expected = sized(setup(0))?;
    // The same world at 0, then at 1 and 8 workers.
    for workers in [0, 1, 8] {
        same_sized(&expected, workers, None)?;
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
        same_sized(&expected, workers, None)?;
    }
    Ok(())
}

#[test]
fn relation_cleanup_same_any_machine() -> Outcome {
    let mut base = setup(1);
    base.shape.mix = Mix::Links;
    let expected = reference(base, STEPS)?;
    for workers in [1, 2, 3, 8, 64] {
        let mut runner = Runner::start(workers)?;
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
    let (mut machine, _) = script_machine(&mut runner, setup)?;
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
    let allocations = allocations_of!(|| {
        outcome = machine.play(4).map_err(|error| error.to_string());
    });
    outcome?;
    assert_eq!(allocations, 0);
    Ok(())
}

/// A world of `rules` whose rows, of a position and of a velocity when `velocity`, were made,
/// then destroyed.
fn emptied_world_of(rules: &t3dd_ecs::EcsRules, velocity: bool) -> Result<World, EcsError> {
    let mut world = World::new(&crate::support::types()?, rules)?;
    emptied::empty_after_rows(&mut world, &mut |world, at| {
        world.create_now(&mut crate::support::Bundle {
            velocity: velocity.then_some(crate::support::Velocity { x: 1.0 }),
            ..crate::support::Bundle::at(f32::from(at))
        })
    })?;
    Ok(world)
}

#[test]
fn trim_nodes_give_back_the_emptied_chunks() -> Outcome {
    let mut runner = Runner::start(2)?;
    let mut world = emptied_world_of(&crate::support::rules(CHUNK_SIZES[0]), true)?;
    world.set_trim_requested(true);
    let before = world.status()?.resident_bytes;
    let types = world.types().clone();
    let mut trim = trim_nodes(world.id(), &types);
    let nodes = trim.take_nodes();
    let count = u32::try_from(nodes.len())?;
    let slot = install_spec(&runner, GraphSpec::new("test.trim", nodes), &world)?;
    let back = runner.lot(slot, 10, Box::new(world))?;
    assert!(matches!(back.outcome, RunOutcome::Done));
    let next_base = back.report.version_base_end.0;
    let mut input = back.input;
    let world = world_back(&mut *input)?;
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
    assert_eq!(world_back(&mut *input)?.take_trimmed_by_nodes(), 0);
    assert_eq!(back.report.nodes_run, 0);
    assert_eq!(back.report.nodes_skipped, count);
    Ok(())
}

#[test]
fn trim_nodes_keep_everything_where_memory_never_returns() -> Outcome {
    let mut runner = Runner::start(2)?;
    let mut rules = crate::support::rules(CHUNK_SIZES[0]);
    rules.facts.returns_to_system = false;
    let mut world = emptied_world_of(&rules, true)?;
    // Asked, all the same: the memory that never returns is what keeps the chunks.
    world.set_trim_requested(true);
    let types = world.types().clone();
    let mut trim = trim_nodes(world.id(), &types);
    let nodes = trim.take_nodes();
    let count = u32::try_from(nodes.len())?;
    let slot = install_spec(&runner, GraphSpec::new("test.trim_kept", nodes), &world)?;
    let back = runner.lot(slot, 10, Box::new(world))?;
    assert!(matches!(back.outcome, RunOutcome::Done));
    // A chunk given back would be made again: the nodes leave it to the trim of the world,
    // which gives back only what passes the budget of the memory.
    let mut input = back.input;
    assert_eq!(world_back(&mut *input)?.take_trimmed_by_nodes(), 0);
    assert_eq!(back.report.nodes_skipped, count);
    Ok(())
}

/// What a lot of the nodes of the step `trim`, then the trim of node S5 after them, did.
struct AfterNodes {
    /// The stores of columns the nodes walked.
    by_nodes: u64,
    /// The stores of columns the trim of the world walked.
    by_world: u64,
    /// The bytes the trim of the world gave back.
    given: u64,
    /// The nodes of the step `trim`: one per store of columns.
    nodes: u64,
}

/// The lot played before the trim of node S5.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LotBefore {
    /// The nodes of the step `trim`, to their end.
    Nodes,
    /// A lot without them: one exclusive node that does nothing.
    Without,
    /// The nodes of the step `trim` after an exclusive node that fails: the run ends before
    /// any of them plans.
    Failed,
    /// One node of the step `trim` only, of the first store of columns: the other stores are
    /// ended by no node.
    Part,
}

/// Plays `lot` on an emptied world of `rules`, then the trim of node S5 after it
/// (`World::trim_after_store_nodes`), the request of the world raised when `raised`, as the
/// conductor raises it for a lot that trims; checks that nothing is left after.
fn trim_after_lot(rules: &t3dd_ecs::EcsRules, raised: bool, lot: LotBefore) -> Outcome<AfterNodes> {
    let mut runner = Runner::start(2)?;
    let mut world = emptied_world_of(rules, true)?;
    world.set_trim_requested(raised);
    let before = trim_store_walks(&world);
    let types = world.types().clone();
    let trim = trim_nodes(world.id(), &types).take_nodes();
    let count = u64::try_from(trim.len())?;
    let nodes = match lot {
        LotBefore::Nodes => trim,
        LotBefore::Without => vec![exclusive_node("test.nothing", |_, _| {
            Ok(ExclusiveOutcome::Continue)
        })],
        LotBefore::Failed => {
            let mut nodes = vec![exclusive_node("test.fail", |_, _| {
                Err(fault(EcsError::Busy))
            })];
            nodes.extend(trim);
            nodes
        }
        LotBefore::Part => trim.into_iter().take(1).collect(),
    };
    let slot = install_spec(&runner, GraphSpec::new("test.trim_then_s5", nodes), &world)?;
    let back = runner.lot(slot, 10, Box::new(world))?;
    if lot == LotBefore::Failed {
        assert!(matches!(back.outcome, RunOutcome::Failed { .. }));
    } else {
        assert!(matches!(back.outcome, RunOutcome::Done));
    }
    let mut input = back.input;
    let world = world_back(&mut *input)?;
    let by_nodes = trim_store_walks(world) - before;
    if lot == LotBefore::Nodes {
        assert_eq!(
            by_nodes,
            u64::from(back.report.nodes_run),
            "a node walks its store once"
        );
    }
    let mut report = TrimReport::new();
    world.trim_after_store_nodes(TrimScope::All, &mut report, &mut RoomToFree::default())?;
    let by_world = trim_store_walks(world) - before - by_nodes;
    // Nothing is left past the reserve, columns nor lists: a trim that walks every store
    // gives nothing more.
    world.set_trim_requested(false);
    let mut again = TrimReport::new();
    world.trim(TrimScope::Pools, &mut again)?;
    assert_eq!(again.total_bytes(), 0, "everything given back once");
    Ok(AfterNodes {
        by_nodes,
        by_world,
        given: report.total_bytes(),
        nodes: count,
    })
}

/// After the nodes of the step `trim` of the same lot, the trim of node S5 walks no store of
/// columns again: each store is walked once, by its node; the world gives back the lists of
/// the slots the nodes emptied, and nothing is left.
#[test]
fn the_trim_after_the_nodes_walks_no_store_again() -> Outcome {
    let after = trim_after_lot(
        &crate::support::rules(CHUNK_SIZES[0]),
        true,
        LotBefore::Nodes,
    )?;
    assert!(after.by_nodes > 0, "the nodes walked their stores");
    assert!(after.by_nodes <= after.nodes);
    assert_eq!(after.by_world, 0, "no store walked twice");
    assert!(after.given > 0, "the lists of the slots emptied");
    Ok(())
}

/// The trim of node S5 after the nodes frees nothing on the thread of the lot: what the nodes and
/// the world give up is freed when `gone` falls, all of it, and a second trim has nothing left.
/// The same when the world walks the columns itself.
#[test]
fn the_trim_after_the_nodes_frees_nothing_itself() -> Outcome {
    for raised in [true, false] {
        let mut runner = Runner::start(2)?;
        let mut world = emptied_world_of(&crate::support::rules(CHUNK_SIZES[0]), true)?;
        world.set_trim_requested(raised);
        let types = world.types().clone();
        let nodes = trim_nodes(world.id(), &types).take_nodes();
        let slot = install_spec(&runner, GraphSpec::new("test.trim_apart", nodes), &world)?;
        let back = runner.lot(slot, 10, Box::new(world))?;
        assert!(matches!(back.outcome, RunOutcome::Done));
        let mut input = back.input;
        let world = world_back(&mut *input)?;
        let by_nodes = world.take_trimmed_by_nodes();
        assert_eq!(by_nodes > 0, raised);
        let (mut report, mut gone) = (TrimReport::new(), RoomToFree::default());
        let mut trimmed = Ok(());
        let lot = allocation_counter::measure(|| {
            trimmed = world.trim_after_store_nodes(TrimScope::All, &mut report, &mut gone);
        });
        trimmed?;
        let given = i64::try_from(by_nodes.saturating_add(report.total_bytes()))?;
        // The log of these rows keeps more than half of its block: cut in place, alone.
        let log = report
            .given_back()
            .iter()
            .find(|(owner, _)| *owner == "ecs.log")
            .map_or(0, |(_, bytes)| *bytes);
        let log = i64::try_from(log)?;
        assert!(
            lot.bytes_current >= -log,
            "{} freed in the lot, {log} by the log",
            lot.bytes_current
        );
        let apart = allocation_counter::measure(|| drop(gone)).bytes_current;
        assert!(
            apart <= -(given - log),
            "{apart} freed apart of {given}, {log} by the log"
        );
        let mut second = RoomToFree::default();
        world.trim_after_store_nodes(TrimScope::All, &mut TrimReport::new(), &mut second)?;
        assert!(second.is_empty(), "two trims in a row");
    }
    Ok(())
}

/// The chunks the nodes of a lot that failed after them released wait in the stores: the next lot
/// takes them without a trim asked, once, and with none waiting it allocates nothing.
#[test]
fn the_chunks_of_a_failed_lot_are_taken_by_the_next() -> Outcome {
    let mut runner = Runner::start(2)?;
    let mut world = emptied_world_of(&crate::support::rules(CHUNK_SIZES[0]), true)?;
    world.set_trim_requested(true);
    let types = world.types().clone();
    let mut nodes = trim_nodes(world.id(), &types).take_nodes();
    nodes.push(exclusive_node("test.fail", |_, _| {
        Err(fault(EcsError::Busy))
    }));
    let slot = install_spec(&runner, GraphSpec::new("test.trim_failed", nodes), &world)?;
    let back = runner.lot(slot, 10, Box::new(world))?;
    assert!(matches!(back.outcome, RunOutcome::Failed { .. }));
    let mut input = back.input;
    let world = world_back(&mut *input)?;
    world.set_trim_requested(false);
    let given = i64::try_from(world.take_trimmed_by_nodes())?;
    assert!(given > 0);
    let mut gone = RoomToFree::default();
    world.take_released(&mut gone);
    assert!(allocation_counter::measure(|| drop(gone)).bytes_current <= -given);
    let mut again = RoomToFree::default();
    let calm = allocation_counter::measure(|| world.take_released(&mut again));
    assert_eq!(calm.count_total, 0);
    assert!(again.is_empty());
    Ok(())
}

/// Without the request, no node walks: the trim of node S5 walks the stores of columns itself,
/// each once, and gives their chunks back.
#[test]
fn the_trim_after_the_nodes_walks_the_columns_without_the_request() -> Outcome {
    let after = trim_after_lot(
        &crate::support::rules(CHUNK_SIZES[0]),
        false,
        LotBefore::Nodes,
    )?;
    assert_eq!(after.by_nodes, 0);
    assert!(after.by_world > 0, "the world walked the columns");
    assert!(after.by_world <= after.nodes, "each store once");
    assert!(after.given > 0);
    Ok(())
}

/// The request raised, but a lot without the nodes of the step `trim`, or one that failed before
/// they planned: no store was given back by a node, so the trim of node S5 walks the stores of
/// columns itself, each once, and keeps no chunk of a slot it marks empty.
#[test]
fn the_trim_after_a_lot_without_the_nodes_walks_the_columns() -> Outcome {
    for lot in [LotBefore::Without, LotBefore::Failed] {
        let after = trim_after_lot(&crate::support::rules(CHUNK_SIZES[0]), true, lot)?;
        assert_eq!(after.by_nodes, 0, "no node ran");
        assert!(after.by_world > 0, "the world walked the columns");
        assert!(after.by_world <= after.nodes, "each store once");
        assert!(after.given > 0);
    }
    Ok(())
}

/// The request raised, but a lot where only the node of the first store of columns ran: the
/// trim of node S5 walks the stores of columns itself, and keeps no chunk of the stores no node
/// ended.
#[test]
fn the_trim_after_a_lot_with_part_of_the_nodes_walks_the_columns() -> Outcome {
    let after = trim_after_lot(
        &crate::support::rules(CHUNK_SIZES[0]),
        true,
        LotBefore::Part,
    )?;
    assert!(after.nodes >= 2, "at least two stores of columns");
    assert!(after.by_nodes <= 1, "one node at most walked its store");
    assert!(after.by_world > 0, "the world walked the columns");
    assert!(after.given > 0);
    Ok(())
}

/// The count of the stores the nodes ended serves one trim: a second trim of node S5 after the
/// same lot, chunks emptied again in between, walks the columns and keeps none of them.
#[test]
fn the_count_of_the_nodes_serves_one_trim() -> Outcome {
    let mut runner = Runner::start(2)?;
    let mut world = emptied_world_of(&crate::support::rules(CHUNK_SIZES[0]), true)?;
    world.set_trim_requested(true);
    let types = world.types().clone();
    let nodes = trim_nodes(world.id(), &types).take_nodes();
    let slot = install_spec(&runner, GraphSpec::new("test.trim_once", nodes), &world)?;
    let back = runner.lot(slot, 10, Box::new(world))?;
    assert!(matches!(back.outcome, RunOutcome::Done));
    let mut input = back.input;
    let world = world_back(&mut *input)?;
    world.trim_after_store_nodes(
        TrimScope::All,
        &mut TrimReport::new(),
        &mut RoomToFree::default(),
    )?;
    // Rows made then destroyed again: new chunks emptied past the reserve.
    emptied::empty_after_rows(world, &mut |world, at| {
        world.create_now(&mut crate::support::Bundle {
            velocity: Some(crate::support::Velocity { x: 1.0 }),
            ..crate::support::Bundle::at(f32::from(at))
        })
    })?;
    let before = trim_store_walks(world);
    world.trim_after_store_nodes(
        TrimScope::All,
        &mut TrimReport::new(),
        &mut RoomToFree::default(),
    )?;
    assert!(
        trim_store_walks(world) > before,
        "the world walked the columns"
    );
    world.set_trim_requested(false);
    let mut again = TrimReport::new();
    world.trim(TrimScope::Pools, &mut again)?;
    assert_eq!(again.total_bytes(), 0, "no chunk kept");
    Ok(())
}

/// Where memory never returns to the system, the nodes give nothing, even asked: the trim of
/// node S5 walks the stores of columns itself, each once, and gives back what passes the
/// budget of the memory (none here: everything past the reserve).
#[test]
fn the_trim_after_the_nodes_walks_the_columns_where_memory_never_returns() -> Outcome {
    let mut rules = crate::support::rules(CHUNK_SIZES[0]);
    rules.facts.returns_to_system = false;
    rules.facts.memory_budget_bytes = 0;
    let after = trim_after_lot(&rules, true, LotBefore::Nodes)?;
    assert_eq!(after.by_nodes, 0, "the nodes kept everything");
    assert!(after.by_world > 0, "the world walked the columns");
    assert!(after.by_world <= after.nodes, "each store once");
    assert!(after.given > 0);
    Ok(())
}

#[test]
fn an_abandoned_step_ends_the_application_it_planned() -> Outcome {
    let setup = setup(2);
    let expected = reference(setup, 1)?;
    let mut runner = Runner::start(setup.workers)?;
    let (mut world, census, _) = deferred_world(setup.chunk, 0, 1)?;
    world.set_world_seed(setup.world_seed)?;
    world.set_lanes(runner.lanes()?)?;
    let step = Arc::new(AtomicU64::new(0));
    let apply = apply_after_simulate(&world);
    // The open node, the systems, the node of plan, then a node that fails: the stores and
    // the log of the application are never reached by the graph.
    let last = 1 + setup.systems + 1;
    let mut spec = GraphSpec::new("test.abandoned_step", Vec::new());
    spec.nodes
        .push(open_node(last, step.clone(), Arc::new(AtomicU64::new(0))));
    for system in 0..setup.systems {
        spec.nodes
            .push(script_node(&mut world, system, setup, &census, &step)?);
    }
    spec.nodes.push(apply.plan);
    spec.nodes.push(exclusive_node("test.fail", |_, _| {
        Err(fault(EcsError::Busy))
    }));
    let slot = install_spec(&runner, spec, &world)?;
    let back = runner.lot(slot, 10, Box::new(world))?;
    assert!(matches!(back.outcome, RunOutcome::Failed { .. }));
    let mut input = back.input;
    let world = world_back(&mut *input)?;
    // The step is left: the application it planned ends, whole.
    world.abandon_step();
    assert_eq!(sight(world, &census)?, expected);
    Ok(())
}

/// A world whose 10 000 rows were made then destroyed, a reservation of `promised` rows,
/// then a trim: by the nodes of the trim, or by `World::trim` over the pools. Returns what the
/// trim gave back, and the allocations of `rows` rows made after it.
fn trimmed_after(promised: u32, rows: u32, by_nodes: bool) -> Outcome<(u64, u64)> {
    let mut world = emptied_world_of(&crate::support::rules(CHUNK_SIZES[0]), false)?;
    let position = crate::support::type_key::<crate::support::Position>(&world)?;
    if promised > 0 {
        world.reserve_rows(&[position], promised, None)?;
    }
    // The world the lot gives back is read where it is, never replaced by another.
    let mut input;
    let (given, world): (u64, &mut World) = if by_nodes {
        let mut runner = Runner::start(2)?;
        world.set_trim_requested(true);
        let types = world.types().clone();
        let mut trim = trim_nodes(world.id(), &types);
        let slot = install_spec(
            &runner,
            GraphSpec::new("test.trimmed_after", trim.take_nodes()),
            &world,
        )?;
        let back = runner.lot(slot, 10, Box::new(world))?;
        assert!(matches!(back.outcome, RunOutcome::Done));
        runner.release(slot)?;
        input = back.input;
        let world = world_back(&mut *input)?;
        (world.take_trimmed_by_nodes(), world)
    } else {
        let mut report = t3dd_alloc::TrimReport::new();
        world.trim(t3dd_alloc::TrimScope::Pools, &mut report)?;
        (report.total_bytes(), &mut world)
    };
    let mut outcome = Ok(());
    let allocations = allocations_of!(|| {
        outcome = (0..rows).try_for_each(|at| {
            let x = f32::from(u16::try_from(at).map_err(|_| EcsError::Full)?);
            world
                .create_now(&mut crate::support::Bundle::at(x))
                .map(drop)
        });
    });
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
fn sum_blocks(world: &mut World) -> Outcome<Vec<SumBlock>> {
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
        let mut runner = Runner::start(workers)?;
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
        let spec = GraphSpec::new(
            "test.reduce",
            vec![
                NodeSpec::new(
                    "test.sum",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(SumNode {
                        sum: Arc::clone(&sum),
                        blocks: Arc::clone(&blocks),
                        planned: Arc::clone(&planned),
                    })),
                ),
                exclusive_node("test.sum.end", move |_, _| {
                    // A sum that did not begin is a fault, never the sum of an older lot.
                    if end_planned.load(Ordering::Acquire) != u64::from(count) {
                        return Err(fault(EcsError::Busy));
                    }
                    let mut sum = end_sum.write().map_err(|_| fault(EcsError::Busy))?;
                    let total = sum.finish().map_err(fault)?.ok_or(fault(EcsError::Full))?;
                    end_bits.store(
                        t3dd_base::word_of_halves(total.to_bits(), 1),
                        Ordering::Release,
                    );
                    Ok(ExclusiveOutcome::Continue)
                }),
            ],
        );
        let slot = install_spec(&runner, spec, &world)?;
        let mut input: Box<dyn RunInput> = Box::new(world);
        let mut base = 10;
        // Warm: the second lot runs on the room of the first.
        for lot in 0..2 {
            ended.store(0, Ordering::Release);
            planned.store(0, Ordering::Release);
            let mut back = None;
            let allocations = allocations_of!(|| {
                back = Some(runner.lot(slot, base, input));
            });
            let back = back.ok_or("a lot")??;
            assert!(matches!(back.outcome, RunOutcome::Done));
            base = back.report.version_base_end.0;
            input = back.input;
            let bits = ended.load(Ordering::Acquire);
            assert_eq!(
                t3dd_base::high_half(bits),
                1,
                "{workers} workers: the sum ended"
            );
            let total = t3dd_base::low_half(bits);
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
