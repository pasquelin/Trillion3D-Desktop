//! The trim of a track at its lot of service (`docs/design/frame.md` amendment 13 point 98 (d)
//! and amendment 21 point 5; `ecs.md` amendment 31 points 19 and 31 (c)): the nodes of the trim
//! of the stores in the graph of service, bound to the world of the track, which walk nothing
//! without the trim asked, even after a request left raised; the free slots of the track lent to
//! the lot that trims, whose room goes back on a worker, and only there where memory returns to
//! the system; the mode of authority free to change while the graph of service is bound.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the bound of time, the worlds and the graph of steps of the tests, not their other probes"
)]
mod l2_common;

use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::Instant;

use t3dd_alloc::{FrameBuffer, MemoryAccount, TrimReport, TrimScope, declare_account};
use t3dd_base::{NanoDuration, Nanos, Rate, TrackId};
use t3dd_ecs::{
    AuthorityCheck, Component, ComponentSet, ReflectedValues, TypeRegistry, World, component_set,
};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{
    FrameSettings, ServiceBundle, ServiceDemand, ServiceSource, TrackGraphs,
};
use t3dd_frame::publish::TransformRecord;
use t3dd_frame::ring::FrameSlot;
use t3dd_frame::service::{CompiledTrackGraphs, ServiceGraph, ServicePlace, ServiceTemplate};
use t3dd_frame::step::{STEP_RESOURCES, StepTarget, StepTemplate};
use t3dd_reflect::Reflect;
use t3dd_tasks::ExclusiveOutcome;
use t3dd_tasks::test_support::exclusive_task;

use l2_common::facts::test_rules;
use l2_common::journal::journal_lines_after;
use l2_common::{
    INNER_LIMIT, MODULE, Probe, Rig, STEP_120, locked, lot, spec, step_graph, within, within_alone,
    world_of,
};

/// A value the entities of the tests hold: one store of columns, which the nodes of the trim
/// of the stores empty.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "vidage.weight")]
struct Weight {
    value: u64,
}

/// The types of the tests.
static VIDAGE: ComponentSet = component_set!(vidage: Weight);

/// The entities made then destroyed, so that the world keeps emptied chunks well past its spare
/// ones.
const ENTITIES: u64 = 100_000;

/// The records a lane of a lent slot held at its last lot: its need.
const NEED: usize = 16;

/// The room a lane of a lent slot is given past its need, before node S5.
const ROOM: usize = 4_096;

/// What the nodes of the tests around node S5 saw of each lot of service of their track.
#[derive(Default)]
struct Seen {
    /// The free slots the lot carried, before node S5.
    lent: Mutex<Vec<usize>>,
    /// The threads the nodes before and after node S5 ran on.
    threads: Mutex<Vec<ThreadId>>,
    /// The room of the first lane of each lent slot after node S5.
    kept: Mutex<Vec<usize>>,
}

/// The account of the lanes the tests give the lent slots.
fn lanes_account() -> MemoryAccount {
    match declare_account("test.vidage.lanes") {
        Ok(account) => account,
        Err(error) => panic!("an account: {error:?}"),
    }
}

/// Gives the first lane of `slot` `ROOM` records of room, `NEED` of them held: what a lot of
/// `NEED` records leaves in a lane made with the room of a larger case.
fn swell(slot: &mut FrameSlot) {
    let mut case = FrameBuffer::new(lanes_account(), ROOM);
    for _ in 0..NEED {
        case.push(TransformRecord::default());
    }
    slot.publication_mut().transforms_mut().exchange(&mut case);
}

/// The room of the first lane of `slot`, read by exchanging it against an empty case.
fn first_lane_room(slot: &mut FrameSlot) -> usize {
    let mut case = FrameBuffer::new(lanes_account(), 0);
    slot.publication_mut().transforms_mut().exchange(&mut case);
    case.capacity()
}

/// A world of the types of the tests and of the step, under rules where memory given back
/// returns to the system or not.
fn trial_world(returns_to_system: bool) -> World {
    let mut types = TypeRegistry::new();
    types.declare(&VIDAGE);
    types.declare_resources(&STEP_RESOURCES);
    let mut rules = test_rules();
    rules.facts.returns_to_system = returns_to_system;
    world_of(&types, &rules)
}

/// The graph of service of a track of `world`, compiled for it and bound to it: the nodes of the
/// trim of its stores, a node before node S5 that swells the lanes of the lent slots and writes
/// what it saw in `seen`, and a node after it that reads them back.
fn trimmed_service(rig: &Rig, world: &mut World, seen: &Arc<Seen>) -> ServiceGraph {
    let (before, after) = (Arc::clone(seen), Arc::clone(seen));
    let template = ServiceTemplate::track()
        .for_world(&StepTarget::of(world))
        .with_node(
            ServicePlace::BeforeTrim(0),
            "vidage.before_trim",
            MODULE,
            exclusive_task(move |_, input| {
                let lot = lot(input);
                locked(&before.lent).push(lot.service.trim_slots.len());
                locked(&before.threads).push(std::thread::current().id());
                lot.service.trim_slots.iter_mut().for_each(swell);
                Ok(ExclusiveOutcome::Continue)
            }),
        )
        .with_node(
            ServicePlace::AfterTrim,
            "vidage.after_trim",
            MODULE,
            exclusive_task(move |_, input| {
                let lot = lot(input);
                locked(&after.threads).push(std::thread::current().id());
                let mut kept = locked(&after.kept);
                kept.extend(lot.service.trim_slots.iter_mut().map(first_lane_room));
                Ok(ExclusiveOutcome::Continue)
            }),
        );
    match template.bound(&rig.scheduler, world) {
        Ok(graph) => graph,
        Err(error) => panic!("the graph of service: {error}"),
    }
}

/// Adds a track `name` whose world returns memory to the system or not, whose graph of service
/// is `trimmed_service`'s.
fn add_trimmed_track(
    rig: &mut Rig,
    name: &str,
    returns_to_system: bool,
    seen: &Arc<Seen>,
) -> TrackId {
    let mut world = trial_world(returns_to_system);
    let service = trimmed_service(rig, &mut world, seen);
    let graphs = TrackGraphs {
        step: step_graph(&rig.scheduler, &Arc::new(Probe::default())),
        service,
        more: Vec::new(),
    };
    let spec = spec(name, Rate::whole(120), StepMode::Fixed, false);
    match rig.conductor.add_track(&rig.scheduler, spec, world, graphs) {
        Ok(track) => track,
        Err(error) => panic!("the track was not added: {error}"),
    }
}

/// A facade that asks the trim of `track` once.
struct TrimOnce {
    track: Option<TrackId>,
}

impl ServiceSource for TrimOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if self.track == Some(track) {
            ServiceDemand::TRIM
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        if demand.contains(ServiceDemand::TRIM) {
            self.track = None;
        }
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}
}

/// Plays one lot of service of `track` that trims, at `now`, until it came back.
fn trim_once(rig: &mut Rig, track: TrackId, now: Nanos) {
    let mut facade = TrimOnce { track: Some(track) };
    let started = Instant::now();
    loop {
        l2_common::cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, now);
        if facade.track.is_none() && rig.conductor.in_flight() == 0 {
            return;
        }
        std::thread::yield_now();
        assert!(
            started.elapsed() < INNER_LIMIT,
            "the lot of the trim never came back"
        );
    }
}

/// Plays one lot of service of `track` without the trim, at `now`, until it came back.
fn serve_once(rig: &mut Rig, track: TrackId, now: Nanos) {
    rig.ask_service(track);
    rig.settle(now);
}

/// Makes then destroys `ENTITIES` entities in the world of `track`, at home: chunks emptied,
/// which the world keeps until it is trimmed.
fn leave_room(rig: &mut Rig, track: TrackId) {
    let world = &mut rig.home_lot(track).world;
    let mut made = Vec::new();
    for value in 0..ENTITIES {
        match world.create_now(&mut ReflectedValues(&[(Weight::DECL, &Weight { value })])) {
            Ok(entity) => made.push(entity),
            Err(error) => panic!("an entity: {error}"),
        }
    }
    for entity in made {
        assert!(world.destroy_now(entity).is_ok());
    }
}

/// What the stores of the world of `track` still give back when the test trims them: their
/// emptied chunks past the reserve, which the nodes of the stores give back when they walk.
fn still_given_back(rig: &mut Rig, track: TrackId) -> u64 {
    let mut report = TrimReport::new();
    assert!(
        rig.home_lot(track)
            .world
            .trim(TrimScope::Pools, &mut report)
            .is_ok()
    );
    report.total_bytes()
}

/// The free slots of the ring of `track`.
fn free_slots(rig: &Rig, track: TrackId) -> usize {
    rig.conductor
        .ring(track)
        .map_or(0, t3dd_frame::ring::FrameRing::free_slots)
}

/// The journal line node S5 writes when the nodes of the stores gave something back; and the
/// one it writes when they gave nothing.
const STORES_GAVE: &str = "by the nodes of the stores";
const STORES_GAVE_NOTHING: &str = "bytes: 0 by the nodes of the stores";

/// Without the trim asked, the nodes of the trim of the stores plan nothing and walk no store,
/// even when a lot before left the request raised (a lot that failed before node S5): the node
/// before them writes the request of their own lot. With the trim asked, they give the emptied
/// chunks back, before node S5.
#[test]
fn trim_nodes_plan_nothing_without_trim() {
    within_alone(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let seen = Arc::new(Seen::default());
        let track = add_trimmed_track(&mut rig, "vidage.nodes", true, &seen);
        let start = rig.conductor.time();
        // A request left raised by a lot that failed, and chunks emptied: a lot of service
        // without the trim walks no store, and the world keeps its room.
        leave_room(&mut rig, track);
        rig.home_lot(track).world.set_trim_requested(true);
        let said = journal_lines_after(0, "frame", STORES_GAVE);
        let lots = l2_common::service_lots(&rig, track);
        serve_once(&mut rig, track, start);
        assert_eq!(l2_common::service_lots(&rig, track), lots + 1);
        assert_eq!(journal_lines_after(0, "frame", STORES_GAVE), said);
        assert_eq!(rig.home_lot(track).world.take_trimmed_by_nodes(), 0);
        assert!(
            still_given_back(&mut rig, track) > 0,
            "the stores kept their room"
        );
        // A lot with the trim: the nodes of the stores gave the chunks back, the world nothing
        // left.
        leave_room(&mut rig, track);
        let nothing = journal_lines_after(0, "frame", STORES_GAVE_NOTHING);
        trim_once(&mut rig, track, start);
        assert_eq!(l2_common::service_lots(&rig, track), lots + 2);
        assert_eq!(journal_lines_after(0, "frame", STORES_GAVE), said + 1);
        assert_eq!(
            journal_lines_after(0, "frame", STORES_GAVE_NOTHING),
            nothing,
            "the nodes of the stores gave something back"
        );
        assert_eq!(still_given_back(&mut rig, track), 0);
    });
}

/// The free slots of the track go to the lot that trims, and the room of their lanes above their
/// need goes back at node S5, on a worker, never on the thread of the conductor; then they are
/// free again.
#[test]
fn free_slots_are_trimmed_on_a_worker() {
    within(|| {
        let conductor = std::thread::current().id();
        let mut rig = Rig::new(2, &FrameSettings::default());
        let seen = Arc::new(Seen::default());
        let track = add_trimmed_track(&mut rig, "vidage.slots", true, &seen);
        let start = rig.conductor.time();
        rig.settle(start);
        let free = free_slots(&rig, track);
        assert!(free > 0, "the slots of a track at rest are free");
        trim_once(&mut rig, track, start);
        assert_eq!(*locked(&seen.lent), [free], "every free slot lent");
        // `frame.pipeline.trim_keep_permille` at its default: each lane keeps its need.
        assert_eq!(*locked(&seen.kept), vec![NEED; free]);
        let threads = locked(&seen.threads).clone();
        assert_eq!(threads.len(), 2);
        assert!(
            threads.iter().all(|thread| *thread != conductor),
            "on a worker"
        );
        assert_eq!(free_slots(&rig, track), free, "the slots are free again");
    });
}

/// A lot of service whose demand does not carry the trim carries no slot.
#[test]
fn no_slot_moves_without_the_trim_request() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let seen = Arc::new(Seen::default());
        let track = add_trimmed_track(&mut rig, "vidage.no_request", true, &seen);
        let start = rig.conductor.time();
        rig.settle(start);
        let free = free_slots(&rig, track);
        serve_once(&mut rig, track, start);
        assert_eq!(*locked(&seen.lent), [0]);
        assert!(locked(&seen.kept).is_empty());
        assert_eq!(free_slots(&rig, track), free);
    });
}

/// Where memory given back never returns to the system, a lot that trims carries no slot: giving
/// their room back would return nothing.
#[test]
fn no_slot_moves_where_memory_never_returns() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let seen = Arc::new(Seen::default());
        let track = add_trimmed_track(&mut rig, "vidage.kept", false, &seen);
        let start = rig.conductor.time();
        rig.settle(start);
        let free = free_slots(&rig, track);
        trim_once(&mut rig, track, start);
        assert_eq!(*locked(&seen.lent), [0]);
        assert!(locked(&seen.kept).is_empty());
        assert_eq!(free_slots(&rig, track), free);
    });
}

/// A facade that brings the graphs of a mode of authority for `track` once, and keeps what
/// comes back.
struct SwitchOnce {
    track: TrackId,
    graphs: Option<Box<CompiledTrackGraphs>>,
    back: Vec<ServiceBundle>,
}

impl ServiceSource for SwitchOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if track == self.track && self.graphs.is_some() {
            ServiceDemand::GRAPHS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        if track == self.track && demand.contains(ServiceDemand::GRAPHS) {
            bundle.graphs = self.graphs.take();
        }
        bundle
    }

    fn give_back(&mut self, bundle: ServiceBundle) {
        self.back.push(bundle);
    }
}

/// The graph of service holds the nodes of the trim of the stores bound to the world, each with
/// its share of upkeep of the storage: the mode of authority of the world still changes, at
/// node S6 of the lot that brings the graphs of the mode, at once, and the track plays again in
/// that mode.
#[test]
fn an_authority_switch_passes_with_the_service_graph_bound() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let seen = Arc::new(Seen::default());
        let track = add_trimmed_track(&mut rig, "vidage.authority", true, &seen);
        let start = rig.conductor.time();
        rig.settle(start);
        let Some(home) = rig.conductor.track_lot(track) else {
            panic!("the track is home");
        };
        let world = &home.world;
        let target = StepTarget {
            authority: AuthorityCheck::Remote,
            ..StepTarget::of(world)
        };
        let step = StepTemplate::ordinary()
            .assemble(&target, &[])
            .and_then(|graph| graph.compile(&rig.scheduler, None));
        let step = match step {
            Ok(step) => step,
            Err(error) => panic!("the graph of steps of the mode: {error}"),
        };
        let mut facade = SwitchOnce {
            track,
            graphs: Some(Box::new(CompiledTrackGraphs {
                step: Some(step),
                service: None,
                authority: Some(AuthorityCheck::Remote),
            })),
            back: Vec::new(),
        };
        let lots = l2_common::service_lots(&rig, track);
        rig.settle_with(&mut facade, start);
        // Taken at the first lot that brought the graphs: never sent back to wait.
        assert_eq!(l2_common::service_lots(&rig, track), lots + 1);
        assert!(facade.graphs.is_none());
        assert!(facade.back.iter().all(|bundle| {
            bundle
                .graphs
                .as_ref()
                .is_none_or(|graphs| graphs.authority.is_none())
                && bundle.step_graph_refused.is_none()
        }));
        assert_eq!(
            rig.home_lot(track).world.authority_check(),
            AuthorityCheck::Remote
        );
        assert_eq!(rig.conductor.status().step_graphs_refused, 0);
        // The track plays its steps in the new mode.
        let before = rig.conductor.track_steps(track);
        for step in 1..4 {
            rig.settle_with(
                &mut facade,
                start.saturating_add(NanoDuration(step * STEP_120)),
            );
        }
        assert!(
            rig.conductor.track_steps(track) > before,
            "the track plays again"
        );
    });
}

/// Lending the free slots to a lot that trims and taking them back allocate nothing on the
/// thread of the conductor: two exchanges of lists within their room.
#[test]
fn a_trim_allocates_nothing_on_the_conductor() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let seen = Arc::new(Seen::default());
        let track = add_trimmed_track(&mut rig, "vidage.conductor", true, &seen);
        let start = rig.conductor.time();
        rig.settle(start);
        let free = free_slots(&rig, track);
        // A first trim, off the count: what a first lot of service makes once.
        trim_once(&mut rig, track, start);
        let counted = allocation_counter::measure(|| trim_once(&mut rig, track, start));
        assert_eq!(counted.count_total, 0, "the conductor allocated");
        assert_eq!(
            *locked(&seen.lent),
            [free, free],
            "the slots lent at each trim"
        );
        assert_eq!(free_slots(&rig, track), free);
    });
}
