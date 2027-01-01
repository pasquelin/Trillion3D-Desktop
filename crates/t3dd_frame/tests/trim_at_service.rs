//! The trim of a track at its lot of service
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! A13.98 (d), A21.5 and A37;
//! `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
//! `007-placement-hierarchie-replication-et-reflexion.md` precision 31 points 19 and 31 (c)): the nodes of the trim of the stores in the graph of service,
//! bound to the world of the track, present only in a lot that trims, so that any other lot plans
//! none of them, even after a request left raised; the free slots of the track lent to the lot that
//! trims, whose room goes back on a worker, and only there where memory returns to the system; the
//! mode of authority free to change while the graph of service is bound. And the trim of the arenas,
//! served by a worker that never rests at the end of a stage.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the bound of time, the worlds and the graph of steps of the tests, not their other probes"
)]
mod l2_common;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use t3dd_base::test_support::TEST_MODULE;
use t3dd_base::test_support::allocations_of;
use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};

use t3dd_alloc::{FrameBuffer, TrimScope};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos, Rate, TrackId};
use t3dd_ecs::test_support::trim_store_walks;
use t3dd_ecs::{AuthorityCheck, TypeRegistry, World};
use t3dd_frame::clock::{SimClock, StepMode};
use t3dd_frame::conductor::{
    ConductorDrive, FrameSettings, ServiceBundle, ServiceDemand, ServiceSource, TrackGraphs,
};
use t3dd_frame::publish::{Lanes, TransformRecord};
use t3dd_frame::ring::FrameSlot;
use t3dd_frame::service::{CompiledTrackGraphs, ServiceGraph, ServicePlace, ServiceTemplate};
use t3dd_frame::step::{STEP_RESOURCES, StepTarget, StepTemplate};
use t3dd_tasks::test_support::exclusive_task;
use t3dd_tasks::{Band, ExclusiveOutcome, TaskContext, TaskKind, TaskPayload};

use l2_common::facts::test_rules;
use l2_common::journal::journal_lines_after;
use l2_common::trim::{TRIM_TYPES, Weight, lanes_account, leave_room, still_given_back};
use l2_common::{
    LetGo, Probe, Rig, STEP_120, TrimOnce, config, idle_service, lot, spec, step_graph, wait_for,
    within, within_alone, world_of,
};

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
    /// The room of the lanes of each lent slot after node S5, in records.
    kept: Mutex<Vec<(usize, usize)>>,
}

/// Gives the first lane of `slot` `ROOM` records of room, `NEED` of them held: what a lot of
/// one step of `NEED` records leaves in a lane made with the room of a larger case, its step
/// closed in the index of the slot.
fn swell(slot: &mut FrameSlot) {
    let mut case = FrameBuffer::new(lanes_account(), ROOM);
    for _ in 0..NEED {
        case.push(TransformRecord::default());
    }
    let first = slot.first();
    slot.restart(first);
    slot.publication_mut().transforms_mut().exchange(&mut case);
    assert!(
        slot.close_tick(SimClock::default()).is_ok(),
        "the step closed"
    );
}

/// The largest room a lane of each family of `slot` kept at node S5, in records: the lanes of
/// the transforms, then those of the display sets.
fn room_kept(slot: &mut FrameSlot) -> (usize, usize) {
    let transforms = family_room(slot, |slot| slot.publication_mut().transforms_mut());
    let sets = family_room(slot, |slot| slot.publication_mut().sets_mut());
    (transforms, sets)
}

/// The largest room among the lanes `family` gives of `slot`, read by exchanging each against an
/// empty case, then given back to the slot in the same order. The slot starts again from its
/// first step: its lanes kept, its index already empty after the trim.
fn family_room(slot: &mut FrameSlot, family: impl Fn(&mut FrameSlot) -> &mut Lanes) -> usize {
    let first = slot.first();
    let count = family(slot).grown();
    slot.restart(first);
    let mut taken = Vec::new();
    for _ in 0..count {
        let mut case = FrameBuffer::new(lanes_account(), 0);
        family(slot).exchange(&mut case);
        taken.push(case);
    }
    let room = taken.iter().map(FrameBuffer::capacity).max().unwrap_or(0);
    slot.restart(first);
    for mut case in taken {
        family(slot).exchange(&mut case);
    }
    slot.restart(first);
    room
}

/// A world of the types of the tests and of the step, under rules where memory given back
/// returns to the system or not, of a memory budget of `budget` bytes, or the default one.
fn trial_world(returns_to_system: bool, budget: Option<u64>) -> World {
    let mut types = TypeRegistry::new();
    types.declare(&TRIM_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    let mut rules = test_rules();
    rules.facts.returns_to_system = returns_to_system;
    if let Some(budget) = budget {
        rules.facts.memory_budget_bytes = budget;
    }
    world_of(&types, &rules)
}

/// The graph of service of a track of `world`, compiled for it and bound to it: the nodes of the
/// trim of its stores, a node before node S5 that swells the lanes of the lent slots and writes
/// what it saw in `seen`, and a node after it that reads them back.
#[track_caller]
fn trimmed_service(rig: &Rig, world: &mut World, seen: &Arc<Seen>) -> ServiceGraph {
    let (before, after) = (Arc::clone(seen), Arc::clone(seen));
    let template = ServiceTemplate::track()
        .for_world(&StepTarget::of(world))
        .with_node(
            ServicePlace::BeforeTrim(0),
            "trim_test.before_trim",
            TEST_MODULE,
            exclusive_task(move |_, input| {
                let lot = lot(input);
                before.lent.locked().push(lot.service.trim_slots.len());
                before.threads.locked().push(std::thread::current().id());
                lot.service.trim_slots.iter_mut().for_each(swell);
                Ok(ExclusiveOutcome::Continue)
            }),
        )
        .with_node(
            ServicePlace::AfterTrim,
            "trim_test.after_trim",
            TEST_MODULE,
            exclusive_task(move |_, input| {
                let lot = lot(input);
                after.threads.locked().push(std::thread::current().id());
                let mut kept = after.kept.locked();
                kept.extend(lot.service.trim_slots.iter_mut().map(room_kept));
                Ok(ExclusiveOutcome::Continue)
            }),
        );
    match template.bound(&rig.scheduler, world) {
        Ok(graph) => graph,
        Err(error) => panic!("the graph of service: {error}"),
    }
}

/// A rig of two workers of frame with one track `name`, whose world returns memory to the system
/// or not and whose graph of service is `trimmed_service`'s: the rig, what its nodes around node
/// S5 see, the track, and the time of the conductor once it is added.
#[track_caller]
fn trimmed_rig(name: &str, returns_to_system: bool) -> (Rig, Arc<Seen>, TrackId, Nanos) {
    trimmed_rig_of(name, trial_world(returns_to_system, None))
}

/// The rig of `trimmed_rig`, whose track holds `world`.
#[track_caller]
fn trimmed_rig_of(name: &str, mut world: World) -> (Rig, Arc<Seen>, TrackId, Nanos) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let seen = Arc::new(Seen::default());
    let service = trimmed_service(&rig, &mut world, &seen);
    let graphs = TrackGraphs {
        step: step_graph(&rig.scheduler, &Arc::new(Probe::default())),
        service,
        more: Vec::new(),
    };
    let spec = spec(name, Rate::whole(120), StepMode::Fixed, false);
    let track = match rig.conductor.add_track(&rig.scheduler, spec, world, graphs) {
        Ok(track) => track,
        Err(error) => panic!("the track was not added: {error}"),
    };
    let start = rig.conductor.time();
    (rig, seen, track, start)
}

/// Plays one lot of service of `track` that trims, at `now`, until it came back.
#[track_caller]
fn trim_once(rig: &mut Rig, track: TrackId, now: Nanos) {
    let mut facade = TrimOnce { track: Some(track) };
    // A cycle at each look, kept in the fact waited for.
    let back = until_within(TEST_WAIT_LIMIT, core::time::Duration::ZERO, &mut || {
        l2_common::cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, now);
        facade.track.is_none() && rig.conductor.in_flight() == 0
    });
    assert!(back, "the lot of the trim never came back");
}

/// Plays one lot of service of `track` without the trim, at `now`, until it came back.
fn serve_once(rig: &mut Rig, track: TrackId, now: Nanos) {
    rig.ask_service(track);
    rig.settle(now);
}

/// Makes then destroys `ENTITIES` entities in the world of `track`, at home: chunks emptied,
/// which the world keeps until it is trimmed.
fn empty_chunks(rig: &mut Rig, track: TrackId) {
    leave_room(&mut rig.home_lot(track).world, ENTITIES, |value| Weight {
        value,
    });
}

/// What the stores of the world of `track` still give back when the test trims them: their
/// emptied chunks past the reserve, which the nodes of the stores give back when they walk.
fn stores_given_back(rig: &mut Rig, track: TrackId) -> u64 {
    still_given_back(&mut rig.home_lot(track).world, TrimScope::Pools)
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

/// The batches each node of the trim of the stores of the graph of service of `track` ran in its
/// last run, read from the scheduler.
#[track_caller]
fn store_batches(rig: &Rig, track: TrackId) -> Vec<u32> {
    let Some(slot) = rig.conductor.track_slots(track).map(|slots| slots.service) else {
        panic!("the slots of the track");
    };
    let nodes = match rig.scheduler.graph_nodes(slot) {
        Ok(nodes) => nodes,
        Err(error) => panic!("the nodes of the graph of service: {error}"),
    };
    nodes
        .iter()
        .filter(|node| node.name == STORE_NODE)
        .map(|node| node.activity.last_batches)
        .collect()
}

/// The name of each node of the trim of the stores (`trim_nodes`).
const STORE_NODE: &str = "ecs.trim.store";

/// A lot of service without the trim plans none of the nodes of the trim of the stores: they are absent but in a lot that trims, and walk no store, even when
/// a lot before left the request of the world raised (a lot that failed before node S5). With
/// the trim asked, they give the emptied chunks back, before node S5.
#[test]
fn trim_nodes_plan_nothing_without_trim() {
    within_alone(|| {
        let (mut rig, _, track, start) = trimmed_rig("trim_test.nodes", true);
        // A request left raised by a lot that failed, and chunks emptied: a lot of service
        // without the trim walks no store, and the world keeps its room.
        empty_chunks(&mut rig, track);
        rig.home_lot(track).world.set_trim_requested(true);
        let said = journal_lines_after(0, t3dd_frame::CHANNEL, STORES_GAVE);
        let lots = l2_common::service_lots(&rig, track);
        serve_once(&mut rig, track, start);
        assert_eq!(l2_common::service_lots(&rig, track), lots + 1);
        let batches = store_batches(&rig, track);
        assert!(
            !batches.is_empty(),
            "the graph holds the nodes of the stores"
        );
        assert!(batches.iter().all(|ran| *ran == 0), "{batches:?}");
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, STORES_GAVE),
            said
        );
        assert_eq!(rig.home_lot(track).world.take_trimmed_by_nodes(), 0);
        assert!(
            stores_given_back(&mut rig, track) > 0,
            "the stores kept their room"
        );
        // A lot with the trim: the nodes of the stores gave the chunks back, the world nothing
        // left.
        empty_chunks(&mut rig, track);
        let nothing = journal_lines_after(0, t3dd_frame::CHANNEL, STORES_GAVE_NOTHING);
        trim_once(&mut rig, track, start);
        assert_eq!(l2_common::service_lots(&rig, track), lots + 2);
        let batches = store_batches(&rig, track);
        assert!(batches.iter().any(|ran| *ran > 0), "{batches:?}");
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, STORES_GAVE),
            said + 1
        );
        assert_eq!(
            journal_lines_after(0, t3dd_frame::CHANNEL, STORES_GAVE_NOTHING),
            nothing,
            "the nodes of the stores gave something back"
        );
        assert_eq!(stores_given_back(&mut rig, track), 0);
    });
}

/// The stores of columns walked by one lot of service that trims `track`, emptied before it: by
/// the nodes of the trim of the stores (the batches they ran, one per store with spare chunks),
/// and by the trims in all, nodes and node S5, read from the world. Then checks that nothing is
/// left to give back.
#[track_caller]
fn walks_of_one_trim(rig: &mut Rig, track: TrackId, now: Nanos) -> (u64, u64) {
    empty_chunks(rig, track);
    let before = trim_store_walks(&rig.home_lot(track).world);
    trim_once(rig, track, now);
    let by_nodes = store_batches(rig, track)
        .iter()
        .copied()
        .map(u64::from)
        .sum();
    let in_all = trim_store_walks(&rig.home_lot(track).world) - before;
    assert_eq!(
        stores_given_back(rig, track),
        0,
        "the trim at node S5 gave everything back"
    );
    (by_nodes, in_all)
}

/// A trim asked to node S5 walks each store of columns once: the nodes of the trim of the
/// stores walk theirs, and the trim of the world after them walks none of them again, while it
/// still gives back the rest of what the stores keep.
#[test]
fn a_trim_at_service_walks_each_store_once() {
    within_alone(|| {
        let (mut rig, _, track, start) = trimmed_rig("trim_test.once", true);
        let (by_nodes, in_all) = walks_of_one_trim(&mut rig, track, start);
        assert!(by_nodes > 0, "the nodes of the stores walked");
        assert_eq!(in_all, by_nodes, "no store walked twice");
    });
}

/// Where memory given back never returns to the system, the nodes of the trim of the stores do
/// not run: the trim of the world at node S5 walks the stores of columns itself, each once, and
/// gives back what passes the memory budget (all of it past the reserve, at a budget of zero).
#[test]
fn a_trim_at_service_walks_the_columns_where_memory_never_returns() {
    within_alone(|| {
        let (mut rig, _, track, start) =
            trimmed_rig_of("trim_test.walked", trial_world(false, Some(0)));
        let (by_nodes, in_all) = walks_of_one_trim(&mut rig, track, start);
        assert_eq!(by_nodes, 0, "the nodes of the stores did not run");
        let stores = u64::try_from(store_batches(&rig, track).len()).unwrap_or(u64::MAX);
        assert!(in_all > 0, "the world walked the columns");
        assert!(in_all <= stores, "each store once: {in_all} of {stores}");
    });
}

/// The free slots of the track go to the lot that trims, and the room of their lanes above their
/// need goes back at node S5, on a worker, never on the thread of the conductor; then they are
/// free again.
#[test]
fn free_slots_are_trimmed_on_a_worker() {
    within(|| {
        let conductor = std::thread::current().id();
        let (mut rig, seen, track, start) = trimmed_rig("trim_test.slots", true);
        rig.settle(start);
        let free = free_slots(&rig, track);
        assert!(free > 0, "the slots of a track at rest are free");
        trim_once(&mut rig, track, start);
        assert_eq!(*seen.lent.locked(), [free], "every free slot lent");
        // `frame.pipeline.trim_keep_permille` at its default: each lane keeps its need.
        assert_eq!(*seen.kept.locked(), vec![(NEED, 0); free]);
        let threads = seen.threads.locked().clone();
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
        let (mut rig, seen, track, start) = trimmed_rig("trim_test.no_request", true);
        rig.settle(start);
        let free = free_slots(&rig, track);
        serve_once(&mut rig, track, start);
        assert_eq!(*seen.lent.locked(), [0]);
        assert!(seen.kept.locked().is_empty());
        assert_eq!(free_slots(&rig, track), free);
    });
}

/// Where memory given back never returns to the system, a lot that trims carries no slot: giving
/// their room back would return nothing.
#[test]
fn no_slot_moves_where_memory_never_returns() {
    within(|| {
        let (mut rig, seen, track, start) = trimmed_rig("trim_test.kept", false);
        rig.settle(start);
        let free = free_slots(&rig, track);
        trim_once(&mut rig, track, start);
        assert_eq!(*seen.lent.locked(), [0]);
        assert!(seen.kept.locked().is_empty());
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
        let (mut rig, _, track, start) = trimmed_rig("trim_test.authority", true);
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
                types: None,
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
        assert_eq!(rig.conductor.status().events.step_graphs_refused, 0);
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
        let (mut rig, seen, track, start) = trimmed_rig("trim_test.conductor", true);
        rig.settle(start);
        let free = free_slots(&rig, track);
        // A first trim, off the count: what a first lot of service makes once.
        trim_once(&mut rig, track, start);
        let counted = allocations_of!(|| trim_once(&mut rig, track, start));
        assert_eq!(counted, 0, "the conductor allocated");
        assert_eq!(
            *seen.lent.locked(),
            [free, free],
            "the slots lent at each trim"
        );
        assert_eq!(free_slots(&rig, track), free);
    });
}

/// Fixed (test): the first chunk of an arena, and what the first busy task writes in it.
const ARENA_START: usize = 4 << 10;
const ARENA_WRITE: usize = 1 << 20;

/// The tasks of `stay_busy` that ran, and whether the chain goes on.
static BUSY_RUNS: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicBool = AtomicBool::new(true);

static STAY_BUSY: TaskKind = TaskKind {
    name: "test.stay_busy",
    run: stay_busy,
};

/// Writes `payload[0]` bytes in the arena of its worker, then posts the next task there: while
/// `BUSY` holds, its worker finds a task at each look and never rests.
fn stay_busy(ctx: &TaskContext<'_>, payload: TaskPayload) {
    let bytes = usize::try_from(payload.0[0]).unwrap_or(0);
    let _written = ctx.scratch().alloc_slice_fill_copy(bytes, 1_u8);
    BUSY_RUNS.fetch_add(1, Ordering::AcqRel);
    if BUSY.load(Ordering::Acquire) {
        let posted = ctx.spawn_fixed(&STAY_BUSY, TaskPayload([0; 4]), Band::Service);
        assert_eq!(posted, Ok(()), "the chain goes on");
    }
}

/// Waits until the chain ran two tasks more: the second one began after this call.
fn busy_goes_on() {
    let runs = BUSY_RUNS.load(Ordering::Acquire);
    wait_for("the chain goes on", || {
        BUSY_RUNS.load(Ordering::Acquire) >= runs + 2
    });
}

/// A trim of the arenas asked while the only worker of service never rests: served at the next
/// stage the conductor ends, by a lot that came back, before the next task (request 317). Not
/// before: the chain alone ends no stage. No other worker takes the band of the chain, and the lots
/// are played by the worker of the frame.
#[test]
fn a_worker_that_never_rests_serves_a_trim_at_the_end_of_a_stage() {
    within_alone(|| {
        let mut config = config(1, None);
        config.arena_initial_bytes = Some(ARENA_START);
        config.arena_retention = t3dd_alloc::ArenaRetention::Keep;
        config.arena_high_water_window = NanoDuration(1);
        let mut rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
        let service = idle_service(&rig.scheduler);
        let probe = Arc::new(Probe::default());
        let track = rig.add_track("trim_test.busy", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let written = u64::try_from(ARENA_WRITE).unwrap_or(u64::MAX);
        let largest = |rig: &Rig| {
            let arenas = rig.scheduler.arena_list();
            arenas.map(|arena| arena.capacity_bytes).max().unwrap_or(0)
        };

        let payload = TaskPayload([written, 0, 0, 0]);
        let posted = rig
            .scheduler
            .spawn_fixed(&STAY_BUSY, payload, Band::Service);
        assert_eq!(posted, Ok(()));
        // The chain ends before the scheduler stops, a test that fails included.
        let _end = LetGo::new(|| BUSY.store(false, Ordering::Release));
        // Two stages: the first may end before the chain wrote, the second then counts it. What it
        // wrote is no longer recent at the trim: a window lasts a nanosecond.
        for step in 0..2 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            busy_goes_on();
        }
        assert!(largest(&rig) >= written, "the arena kept its chunk");

        let asked = t3dd_alloc::request_trim(
            t3dd_alloc::TrimScope::Arenas,
            t3dd_alloc::ReleaseOn::Never,
            true,
        );
        assert_eq!(asked, Ok(()));
        busy_goes_on();
        assert!(largest(&rig) >= written, "no stage ended, no rest");
        let steps = rig.conductor.track_steps(track);
        rig.settle(start.saturating_add(NanoDuration(2 * STEP_120)));
        assert!(rig.conductor.track_steps(track) > steps, "a lot came back");
        busy_goes_on();
        assert!(
            largest(&rig) < written,
            "the busy worker served the trim: {:?}",
            rig.scheduler.arena_list().collect::<Vec<_>>()
        );
    });
}
