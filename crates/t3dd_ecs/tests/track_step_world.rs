//! What the world gives the end of the step of a track (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6, §3.9): the
//! least deadline of the systems of one graph, read from that graph alone; the nodes that wrote
//! in a step, every one of them; and the opening of a step at the time of its track, which
//! allocates nothing.

#[path = "common/machine.rs"]
#[expect(
    dead_code,
    reason = "the machine of the tests is shared by every program of tests; these read its rules only"
)]
mod machine;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these play its steps by hand"
)]
mod track;

use t3dd_base::test_support::allocations_of;
use t3dd_base::{NS_PER_SECOND, Rate, RateAnchor, TickIndex};
use t3dd_ecs::change::{NodeSet, UnnamedWrites, VersionRange, WorldVersion};
use t3dd_ecs::{
    Component, EcsError, Event, EventDecl, GraphSlot, GraphSystems, ReflectedValues, Resource,
    ResourceSet, StepTime, TestWorld, TypeRegistry, WakeAt, World, component_set, system,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use crate::track::{RATE, at, on, track_step};

use t3dd_base::test_support::Outcome;

/// The versions of a step of `nodes` nodes after the boundary of `world`.
fn next_step(world: &World, nodes: u64) -> VersionRange {
    VersionRange::after(world.version(), nodes)
}

/// The step the nearest deadline of the graph of the tests is at.
const NEAR: u64 = 20;

/// The step the farthest deadline of the graph of the tests is at.
const FAR: u64 = 50;

/// The step the deadline of a system of another graph is at, before the others.
const SOONER: u64 = 3;

/// At its first run, at step 0, asks to be called back at `FAR`.
#[system(module = "track_step")]
fn asks_far(mut wake: WakeAt<'_>) {
    if wake.now() == TickIndex(0) {
        wake.at(TickIndex(FAR));
    }
}

/// At its first run, at step 0, asks to be called back at `NEAR`.
#[system(module = "track_step")]
fn asks_near(mut wake: WakeAt<'_>) {
    if wake.now() == TickIndex(0) {
        wake.at(TickIndex(NEAR));
    }
}

/// Could ask, and never does.
#[system(module = "track_step")]
fn asks_none(wake: WakeAt<'_>) {
    let _ = wake.now();
}

/// Asks, at each run, to be called back at `SOONER`: run alone, in the graph of the systems run
/// alone.
#[system(module = "track_step")]
fn asks_sooner(mut wake: WakeAt<'_>) {
    wake.at(TickIndex(SOONER));
}

/// The least deadline of a graph is the least of its own systems: neither one of another graph
/// nor a system that asks none; it follows the systems as they run and ask again, a system that
/// takes the rank of another takes its deadline away, and a graph never prepared has none.
#[test]
fn next_deadline_is_the_least_of_its_graph() -> Outcome {
    let mut world = TestWorld::new(&[], &[], &machine::rules())?;
    track_step(&mut world, at(0))?;
    world.run(&ASKS_NONE)?;
    assert_eq!(world.next_deadline(GraphSlot::TESTS), None);
    world.run(&ASKS_FAR)?;
    world.run(&ASKS_NEAR)?;
    world.run_system_alone(&ASKS_SOONER)?;
    assert_eq!(world.next_deadline(GraphSlot::TESTS), Some(TickIndex(NEAR)));
    assert_eq!(
        world.next_deadline(GraphSlot::ALONE),
        Some(TickIndex(SOONER))
    );
    assert_eq!(world.next_deadline(GraphSlot::default()), None);
    // At its deadline, the nearest runs and asks nothing more: the farthest is the least.
    track_step(&mut world, at(NEAR))?;
    world.run(&ASKS_NEAR)?;
    assert_eq!(world.next_deadline(GraphSlot::TESTS), Some(TickIndex(FAR)));
    // Before its deadline, the farthest does not run: its deadline stays.
    world.run(&ASKS_FAR)?;
    assert_eq!(world.next_deadline(GraphSlot::TESTS), Some(TickIndex(FAR)));
    track_step(&mut world, at(FAR))?;
    world.run(&ASKS_FAR)?;
    assert_eq!(world.next_deadline(GraphSlot::TESTS), None);
    // A system run alone at the rank of another takes its place, and its deadline with it.
    world.run_system_alone(&ASKS_NONE)?;
    assert_eq!(world.next_deadline(GraphSlot::ALONE), None);
    Ok(())
}

/// A place.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "track_step.position")]
struct Position {
    x: f32,
}

/// A speed.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "track_step.speed")]
struct Speed {
    x: f32,
}

/// A gauge, written by a node.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Resource)]
#[reflect(name = "track_step.gauge")]
struct Gauge {
    level: u32,
}

/// A dial, never written.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Resource)]
#[reflect(name = "track_step.dial")]
struct Dial {
    turn: u32,
}

static TRACK_STEP: t3dd_ecs::ComponentSet = component_set!(track_step: Position, Speed);

/// A signal, ranged by the world outside the nodes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "track_step.signal")]
struct Signal {
    value: u32,
}

impl Event for Signal {
    const DECL: &'static EventDecl = &EventDecl::of::<Signal>();
}

static TRACK_STEP_RESOURCES: ResourceSet = ResourceSet {
    module: "track_step",
    resources: &[<Gauge as Resource>::DECL, <Dial as Resource>::DECL],
    events: &[Signal::DECL],
};

/// A world of the places, the speeds, the gauge and the dial.
fn typed_world() -> Result<World, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&TRACK_STEP);
    registry.declare_resources(&TRACK_STEP_RESOURCES);
    let mut world = World::new(&registry.freeze()?, &machine::rules())?;
    world.insert_resource(Gauge::default())?;
    world.insert_resource(Dial::default())?;
    Ok(world)
}

/// The graph of the test of the writers.
const WRITERS_GRAPH: GraphSlot = GraphSlot(1);

/// The nodes of the step of the test of the writers: the opening one, five that write or not,
/// and the closing one.
const WRITER_NODES: u32 = 7;

/// Every node that wrote in a step is named, by its types or by its resources; one that wrote
/// nothing, or that did not run, is not, though it declares a type another wrote. The set
/// given is emptied first and takes the graph of the nodes that ran.
#[test]
fn writers_in_names_every_writer() -> Outcome {
    let mut world = typed_world()?;
    let types = world.types().clone();
    let position = types.key_of::<Position>().ok_or("position")?;
    let speed = types.key_of::<Speed>().ok_or("speed")?;
    let gauge = types.resources().key_of::<Gauge>().ok_or("gauge")?;
    let dial = types.resources().key_of::<Dial>().ok_or("dial")?;
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add_node_writes(NodeRank(1), &[position], &[])?;
    systems.add_node_writes(NodeRank(2), &[speed], &[])?;
    systems.add_node_writes(NodeRank(3), &[], &[gauge])?;
    systems.add_node_writes(NodeRank(4), &[], &[dial])?;
    systems.add_node_writes(NodeRank(5), &[position], &[])?;
    world.prepare_systems(WRITERS_GRAPH, &systems)?;
    let step = next_step(&world, u64::from(WRITER_NODES));
    world.open_step(step, at(0))?;
    // The node of rank 1 makes a place; the node of rank 3 writes the gauge.
    world.enter_node(WorldVersion(step.start.0 + 1))?;
    world.create_now(&mut ReflectedValues(&[(
        Position::DECL,
        &Position { x: 1.0 },
    )]))?;
    world.enter_node(WorldVersion(step.start.0 + 3))?;
    world.resource_mut::<Gauge>()?.level = 1;
    // The node of rank 5 did not run.
    let mut executed = NodeSet::for_graph(WRITERS_GRAPH, WRITER_NODES);
    for rank in 0..5 {
        executed.insert(NodeRank(rank));
    }
    // A set of another graph, holding a node: emptied, given the graph that ran.
    let mut writers = NodeSet::for_graph(GraphSlot::default(), WRITER_NODES);
    writers.insert(NodeRank(2));
    world.writers_in(step, &executed, &mut writers);
    assert_eq!(writers.graph(), WRITERS_GRAPH);
    let named: Vec<u32> = (0..WRITER_NODES)
        .filter(|&rank| writers.contains(NodeRank(rank)))
        .collect();
    assert_eq!(named, [1, 3]);
    assert!(world.written_in(step, &executed));
    Ok(())
}

/// What wrote in a step without naming a node is told by cause, each alone: the structure
/// (an entity made), an event ranged, a resource written outside the nodes that declare it, as
/// an exclusive node does; a step that wrote nothing says none.
#[test]
fn unnamed_writes_in_tells_each_cause() -> Outcome {
    let mut world = typed_world()?;
    let signal = world.types().events().key_of::<Signal>().ok_or("signal")?;
    let mut tick = 0;
    let mut cause = |world: &mut World,
                     write: &dyn Fn(&mut World) -> Result<(), EcsError>|
     -> Result<UnnamedWrites, EcsError> {
        let step = next_step(world, 3);
        world.open_step(step, at(tick))?;
        tick += 1;
        world.enter_node(WorldVersion(step.start.0 + 1))?;
        write(world)?;
        let unnamed = world.unnamed_writes_in(step);
        let _ = world.written_in(step, &NodeSet::for_graph(WRITERS_GRAPH, 3));
        Ok(unnamed)
    };
    assert_eq!(cause(&mut world, &|_| Ok(()))?, UnnamedWrites::default());
    let made = cause(&mut world, &|world| {
        world.create_now(&mut ReflectedValues(&[(
            Position::DECL,
            &Position { x: 1.0 },
        )]))?;
        Ok(())
    })?;
    assert_eq!(
        made,
        UnnamedWrites {
            structure: true,
            ..UnnamedWrites::default()
        }
    );
    let ranged = cause(&mut world, &|world| {
        world.add_event(signal, &Signal { value: 1 })?;
        Ok(())
    })?;
    assert_eq!(
        ranged,
        UnnamedWrites {
            event: true,
            ..UnnamedWrites::default()
        }
    );
    let turned = cause(&mut world, &|world| {
        world.resource_mut::<Dial>()?.turn = 1;
        Ok(())
    })?;
    assert_eq!(
        turned,
        UnnamedWrites {
            exclusive_resource: true,
            ..UnnamedWrites::default()
        }
    );
    Ok(())
}

/// The steps played before the measure: past the window of the structure log, so that its
/// segments come and go.
const WARM_STEPS: u64 = 100;

/// The steps measured.
const MEASURED_STEPS: u64 = 64;

/// The steps a track skips at each sleep of the measure.
const SLEPT_STEPS: u64 = 1_000;

/// A wait no step of the measure reaches: an hour of simulated time.
const FAR_WAIT_NS: u64 = 3_600 * NS_PER_SECOND;

/// At its first run, asks to be called back an hour of simulated time on: an instant every
/// change of rate or of step mode of the measure finds the step of again.
#[system(module = "track_step")]
fn asks_an_hour(mut wake: WakeAt<'_>) {
    if wake.now() == TickIndex(0) {
        wake.after_duration(FAR_WAIT_NS);
    }
}

/// Opening a step at the time of its track allocates nothing, in a world whose system waits a
/// duration: a step after the step before, a step after a sleep, a step whose anchor moved to a
/// new rate, the first variable step after fixed ones, a variable step after another, and the
/// first fixed step after variable ones; the steps of a change of rate or of mode find the step
/// of the instant kept again.
#[test]
fn open_step_allocates_nothing() -> Outcome {
    let mut world = TestWorld::new(&[], &[], &machine::rules())?;
    track_step(&mut world, at(0))?;
    world.run(&ASKS_AN_HOUR)?;
    let mut tick = 1;
    for _ in 0..WARM_STEPS {
        track_step(&mut world, at(tick))?;
        tick += 1;
    }
    let mut anchor = RateAnchor::at_birth(RATE);
    for measured in 0..MEASURED_STEPS {
        // Every fourth step, a sleep; every eighth, a new rate; of each eight, two variable.
        if measured % 4 == 0 {
            tick += SLEPT_STEPS;
        }
        if measured % 8 == 0 {
            let rate = if anchor.rate == RATE {
                Rate::whole(60)
            } else {
                RATE
            };
            anchor = anchor.moved_to(TickIndex(tick), rate);
        }
        let time = StepTime {
            variable_step: (5..7).contains(&(measured % 8)),
            ..on(anchor, tick)
        };
        let step = next_step(&world, 1);
        let mut opened = Ok(());
        let allocations = allocations_of!(|| {
            opened = world.open_step(step, time);
        });
        opened?;
        world.written_in(step, &NodeSet::with_capacity(0));
        assert_eq!(allocations, 0, "step {tick}");
        tick += 1;
    }
    // The instant was kept all along: the step it falls on, not the next step.
    assert!(
        world
            .next_deadline(GraphSlot::TESTS)
            .is_some_and(|due| due.0 > tick)
    );
    Ok(())
}

/// Reading the least deadline of a graph allocates nothing: what the end of the last step of a
/// lot reads.
#[test]
fn next_deadline_allocates_nothing() -> Outcome {
    let mut world = TestWorld::new(&[], &[], &machine::rules())?;
    track_step(&mut world, at(0))?;
    world.run(&ASKS_FAR)?;
    world.run(&ASKS_NEAR)?;
    world.run(&ASKS_NONE)?;
    let mut least = None;
    let allocations = allocations_of!(|| {
        least = world.next_deadline(GraphSlot::TESTS);
    });
    assert_eq!(least, Some(TickIndex(NEAR)));
    assert_eq!(allocations, 0);
    Ok(())
}
