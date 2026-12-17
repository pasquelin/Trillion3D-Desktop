//! The boundary in the step (`docs/design/frame.md` §3.7): the commands of the systems then those
//! of the surfaces in one order of ranks, the same on every machine; the budget and the bounds
//! read from the copies of the settings of each track, and only when they change; the state of
//! the boundary in the lot; a track without a table that pays nothing; the reads of node 2 after
//! the writes of node 1, under the budget of the boundary; the calls of the surfaces played by a
//! lot without a step, and the game actions dated for a step only by the lot that opens it; the
//! hook of the boundary and the fan-out of the settings, called once for each action and each
//! buffer when placed, and empty changing nothing that is played.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use t3dd_base::test_support::allocations_of;

use t3dd_base::{NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_command::test_support::KeptAnswers;
use t3dd_command::{
    BoundaryBudget, BoundaryHook, CallOrigin, CallRequest, CallSource, CallTicket, ChangeRoute,
    CommandError, CommandId, DateTarget, Envelope, InvocationId, PlayArgs, PlayLimits, PlayStamp,
    PlayerChange, PlayerTable, Registry, Status,
};
use t3dd_ecs::{Component, ReflectedValues, World, system};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{FrameSettings, LotKind, MAIN_OUTPUT, OutputRedraw};
use t3dd_frame::service::SettingsFanout;
use t3dd_frame::step::{
    BoundaryDeadline, BoundarySettingsReader, StepSystem, StepTarget, StepTemplate, codes,
};
use t3dd_frame::track::TrackState;
use t3dd_settings::{SettingSetDecl, SettingValue, SettingsVersion};

use super::STEPS_TO_SLEEP;
use super::global::{calls_source, served_tally_rig};
use super::tally::calls::{AddDigitCommand, PlayDigitCommand, TotalCommand};
use super::tally::{
    Row, SEND, SEND_BY_BLOCKS, SEND_TOO, SPENT_PERMILLE, TALLY_READER, Tally,
    TallyBoundarySettings, TallyPlaySettings, Total, read_boundary, read_spent, tally_commands,
    tally_commands_with, tally_registry,
};
use super::trial::node_names;
use super::trial::{TestSettings, add_track_in, idle};
use crate::l2_common::facts::named_session_write;
use crate::l2_common::settings::TrialTrack;
use crate::l2_common::{
    ImageProbe, Rig, STEP_120, TestStage, image_graph, step_lots, wait_for, within, world_of,
};

/// A system of no work that runs at each step: it keeps the track of a test awake, so that its
/// steps are played, without a lock nor a trace.
#[system(module = "tally", always)]
pub(crate) fn awake() {}

/// A world that holds a tally and declares the resources of the step.
pub(crate) fn tally_world() -> World {
    tally_world_of(0)
}

/// The cache of first level the world of the test of the order is made for: small, so that its
/// rows make many blocks, which the tasks of a node share among the workers.
const SMALL_L1D_BYTES: u32 = 4 * 1024;

/// A world of the tally with `rows` rows, made for a small cache of first level.
fn tally_world_of(rows: u32) -> World {
    let mut world = world_of(
        &tally_registry(),
        &t3dd_ecs::test_support::test_rules_with_l1d(SMALL_L1D_BYTES),
    );
    if let Err(error) = world.insert_resource(Tally::default()) {
        panic!("the tally: {error}");
    }
    for value in 0..rows {
        if let Err(error) = world.create_now(&mut ReflectedValues(&[(Row::DECL, &Row { value })])) {
            panic!("a row: {error}");
        }
    }
    world
}

/// The sets of the settings of the tests of the boundary, and one set beside them.
const SETS: [(&str, &SettingSetDecl); 3] = [
    ("tally", TallyBoundarySettings::DECL),
    ("tally", TallyPlaySettings::DECL),
    ("trial", TrialTrack::DECL),
];

/// The lots `Bench::step_until_answer` plays at most for an answer: each gives a read left the
/// budget of its own boundary, so a few are enough on a machine however loaded.
const LOTS_TO_ANSWER: u32 = 16;

/// A conductor of tracks whose steps play the commands of the tally, on simulated time.
struct Bench {
    rig: Rig,
    registry: Arc<Registry>,
    source: CallSource,
    now: u64,
    /// The answers taken from the outbound queue while looking for another one: node 2 plays
    /// its reads in parallel, so their answers come out in any order, and none is lost.
    answers: KeptAnswers,
}

impl Bench {
    /// A conductor on `workers` workers of frame.
    fn new(workers: u32) -> Self {
        Self::on(workers, tally_commands())
    }

    /// A conductor on `workers` workers of frame, whose tracks play the commands of `registry`.
    fn on(workers: u32, registry: Registry) -> Self {
        let rig = Rig::new(workers, &FrameSettings::default());
        let now = rig.conductor.time().0;
        let registry = Arc::new(registry);
        // As the engine does: what a lot leaves (a read not begun at its deadline, calls cut by
        // the budget) asks for the next lot through the conductor.
        assert!(rig.wake_for_calls_of(&registry));
        Self {
            rig,
            registry,
            source: calls_source(),
            now,
            answers: KeptAnswers::default(),
        }
    }

    /// Adds a track `name` of a world of the tally, paused or not, whose steps play the
    /// commands with `systems`, its boundary opened by `reader` unless `None`.
    fn track(
        &mut self,
        name: &str,
        systems: &[StepSystem],
        paused: bool,
        reader: Option<BoundarySettingsReader>,
    ) -> TrackId {
        self.track_in(name, systems, paused, reader, tally_world())
    }

    /// Adds a track as `track` does, of the world `world`.
    fn track_in(
        &mut self,
        name: &str,
        systems: &[StepSystem],
        paused: bool,
        reader: Option<BoundarySettingsReader>,
        world: World,
    ) -> TrackId {
        let template = StepTemplate::ordinary()
            .with_commands(Arc::clone(&self.registry), reader.unwrap_or(TALLY_READER));
        let service = idle(&self.rig);
        let (track, _) = add_track_in(
            &mut self.rig,
            name,
            template,
            systems,
            paused,
            service,
            world,
        );
        if reader.is_some()
            && let Err(error) = self.rig.conductor.open_boundary(track)
        {
            panic!("the boundary opens: {error}");
        }
        track
    }

    /// Plays what is due at the next step of time: one step of each track that plays.
    fn step(&mut self) {
        self.rig.settle(Nanos(self.now));
        self.now += STEP_120;
    }

    /// Cycles once at the next step of time and waits for the lots out to come back: a track
    /// at a variable step plays one step per cycle without a stage, which `step` would never
    /// see end.
    fn turn(&mut self) {
        self.rig.cycle(Nanos(self.now));
        wait_for("the lots back", || {
            self.rig.conductor.lots_back() >= self.rig.conductor.in_flight()
        });
        self.now += STEP_120;
    }

    /// Calls `name` with `args` on `track`: queued for its next boundary.
    fn call(&mut self, track: TrackId, name: &str, args: &str) -> InvocationId {
        self.call_at(track, name, args, None)
    }

    /// Calls `name` with `args` on `track`, dated `at` for a game action.
    fn call_at(
        &mut self,
        track: TrackId,
        name: &str,
        args: &str,
        at: Option<DateTarget>,
    ) -> InvocationId {
        let request = CallRequest {
            track: Some(track),
            at,
            ..CallRequest::json(name, args)
        };
        t3dd_command::test_support::queued(self.registry.call(&mut self.source, request))
    }

    /// The tally of the world of `track`, at home.
    fn tally(&mut self, track: TrackId) -> u64 {
        tally_of(&mut self.rig, track)
    }

    /// Plays the steps of time until the answer to `invocation`, a call queued for `track`,
    /// comes back, `LOTS_TO_ANSWER` of them at most: a read not begun at the deadline of its
    /// lot waits for the next one, which a slow machine may make come later than the first.
    /// After each lot without it, the call still waits for `track` and asks for its next lot
    /// (nothing lost), and a paused `track` has played no step.
    fn step_until_answer(&mut self, track: TrackId, invocation: InvocationId) -> Box<Envelope> {
        let steps = self.rig.conductor.track_steps(track);
        for _ in 0..LOTS_TO_ANSWER {
            self.step();
            if let Some(answer) = self.answers.take(&self.registry, invocation) {
                return answer;
            }
            assert!(
                self.registry.calls_waiting(track),
                "the call {invocation} without an answer asks for no lot"
            );
            if paused(self, track) {
                assert_eq!(self.rig.conductor.track_steps(track), steps);
            }
        }
        panic!("no answer to {invocation} in {LOTS_TO_ANSWER} lots");
    }

    /// The answer to `invocation`, among those the boundary gave back, whatever order they came
    /// out in.
    fn answer(&mut self, invocation: InvocationId) -> Box<Envelope> {
        self.answers
            .take(&self.registry, invocation)
            .unwrap_or_else(|| panic!("no answer to {invocation}"))
    }

    /// Whether the boundary gave back no answer to `invocation` yet; one that came is taken.
    fn unanswered(&mut self, invocation: InvocationId) -> bool {
        self.answers.take(&self.registry, invocation).is_none()
    }

    /// The deadline of the reads in the world of `track`, at home.
    fn deadline(&mut self, track: TrackId) -> BoundaryDeadline {
        match self
            .rig
            .home_lot(track)
            .world
            .resource::<BoundaryDeadline>()
        {
            Ok(deadline) => *deadline,
            Err(error) => panic!("the deadline of the reads: {error}"),
        }
    }
}

/// The digits of the tally of the world of `track`, at home.
pub(crate) fn tally_of(rig: &mut Rig, track: TrackId) -> u64 {
    tally_in(rig, track).digits
}

/// The tally of the world of `track`, at home.
fn tally_in(rig: &mut Rig, track: TrackId) -> Tally {
    match rig.home_lot(track).world.resource::<Tally>() {
        Ok(tally) => *tally,
        Err(error) => panic!("the tally: {error}"),
    }
}

/// The digits appended in order, as one number.
fn digits(list: &[u32]) -> u64 {
    let mut tally = Tally::default();
    for &digit in list {
        tally.append(digit);
    }
    tally.digits
}

/// What a boundary played: the step, the rank, the origin and the command of each call.
type Played = Vec<(u64, u32, u8, u32)>;

/// The calls the boundary of `track` recorded in `registry`, in their order.
fn played(registry: &Registry, track: TrackId) -> Played {
    registry
        .calls_page(track, 0, usize::MAX)
        .calls
        .iter()
        .map(|call| (call.tick, call.rank, call.origin, call.command))
        .collect()
}

/// The rows of the world of the test of the order: many blocks for the system that sends by
/// blocks, shared among the workers.
const ORDER_ROWS: u32 = 20_000;

/// Three steps of a track whose three systems send at each step, without a constraint of order
/// between them, one of them a value of its own per block of its rows, a surface calling one
/// digit before steps 1 and 2: the tally, its fold of every value in its order, and the calls
/// recorded.
fn order_on(workers: u32) -> (Tally, Played) {
    let mut bench = Bench::new(workers);
    let systems = [
        StepSystem::core(&SEND),
        StepSystem::core(&SEND_TOO),
        StepSystem::core(&SEND_BY_BLOCKS),
    ];
    let world = tally_world_of(ORDER_ROWS);
    let track = bench.track_in("l3b.order", &systems, false, Some(TALLY_READER), world);
    bench.step();
    bench.call(track, AddDigitCommand::NAME, r#"{"digit": 3}"#);
    bench.step();
    bench.call(track, AddDigitCommand::NAME, r#"{"digit": 4}"#);
    bench.step();
    (
        tally_in(&mut bench.rig, track),
        played(&bench.registry, track),
    )
}

#[test]
fn system_commands_order_is_total() {
    let one = within(|| order_on(1));
    let four = within(|| order_on(4));
    // The same calls in the same order, whatever the workers and whichever of them sent: the
    // same values, each block's its own, folded in the same order.
    assert_eq!(one, four);
    let (_, played) = one;
    let system = CallOrigin::System.byte();
    let local = CallOrigin::Local.byte();
    for tick in [1, 2] {
        let of_tick: Vec<(u32, u8)> = played
            .iter()
            .filter(|call| call.0 == tick)
            .map(|&(_, rank, origin, _)| (rank, origin))
            .collect();
        // The commands of the systems first, at ranks that follow each other, then the call of
        // the surface.
        let Some(sent) = of_tick.len().checked_sub(1) else {
            panic!("nothing recorded at the step {tick}");
        };
        let ranks: Vec<u32> = of_tick.iter().map(|&(rank, _)| rank).collect();
        assert_eq!(
            ranks,
            (0..u32::try_from(of_tick.len()).unwrap_or(0)).collect::<Vec<_>>()
        );
        assert!(of_tick[..sent].iter().all(|&(_, origin)| origin == system));
        assert_eq!(of_tick[sent].1, local);
        // Two systems of one command each, and many blocks of the third, on several workers.
        assert!(
            sent > 2 + 4,
            "the system by blocks sent from {} blocks",
            sent - 2
        );
    }
}

/// The budget of the boundary node 1 of `track` holds.
fn budget_of(bench: &mut Bench, track: TrackId) -> u32 {
    bench
        .rig
        .home_lot(track)
        .boundary
        .budget()
        .map_or(0, |budget| budget.budget_permille)
}

#[test]
fn boundary_budget_follows_settings_version() {
    within(|| {
        let mut bench = Bench::new(2);
        let track = bench.track(
            "l3b.budget",
            &[StepSystem::core(&AWAKE)],
            false,
            Some(TALLY_READER),
        );
        let mut settings = TestSettings::new(&SETS);
        settings.born(&mut bench.rig, track, "budget");
        bench.step();
        let declared = TallyBoundarySettings::default().budget_permille;
        assert_eq!(budget_of(&mut bench, track), declared);
        // Dated at step 1: applied at its step 1c, after its boundary.
        settings.write(
            &mut bench.rig,
            track,
            "tally.boundary.budget_permille",
            SettingValue::Unsigned(77),
        );
        bench.step();
        assert_eq!(budget_of(&mut bench, track), declared);
        // The boundary of step 2 reads the version step 1 applied.
        bench.step();
        assert_eq!(budget_of(&mut bench, track), 77);
    });
}

/// The bounds of the game actions node 1 of `track` holds.
fn per_tick_of(bench: &mut Bench, track: TrackId) -> u32 {
    bench
        .rig
        .home_lot(track)
        .boundary
        .play_limits()
        .map_or(0, |limits| limits.max_per_tick)
}

#[test]
fn play_limits_follow_track_settings() {
    within(|| {
        let mut bench = Bench::new(2);
        let first = bench.track(
            "l3b.limits_a",
            &[StepSystem::core(&AWAKE)],
            false,
            Some(TALLY_READER),
        );
        let second = bench.track(
            "l3b.limits_b",
            &[StepSystem::core(&AWAKE)],
            false,
            Some(TALLY_READER),
        );
        let mut settings = TestSettings::new(&SETS);
        settings.born(&mut bench.rig, first, "limits_a");
        settings.born(&mut bench.rig, second, "limits_b");
        // A value for each track, by its address.
        settings.write(
            &mut bench.rig,
            first,
            "tally.play.max_per_tick@limits_a",
            SettingValue::Unsigned(7),
        );
        settings.write(
            &mut bench.rig,
            second,
            "tally.play.max_per_tick@limits_b",
            SettingValue::Unsigned(9),
        );
        // Both born and written before step 0, whose step 1c applies the values at the version
        // the copies were placed at: the boundary of step 1 reads them all the same.
        bench.step();
        bench.step();
        assert_eq!(per_tick_of(&mut bench, first), 7);
        assert_eq!(per_tick_of(&mut bench, second), 9);
    });
}

/// The reads of the settings of the boundary the test of the reads made.
static READS: AtomicU32 = AtomicU32::new(0);

/// `read_boundary`, counted.
fn counted_read(world: &World, rate: Rate) -> (BoundaryBudget, PlayLimits) {
    READS.fetch_add(1, Ordering::Relaxed);
    read_boundary(world, rate)
}

#[test]
fn boundary_settings_read_only_on_change() {
    within(|| {
        let reader = BoundarySettingsReader {
            read: counted_read,
            ..TALLY_READER
        };
        let mut bench = Bench::new(2);
        let track = bench.track(
            "l3b.reads",
            &[StepSystem::core(&AWAKE)],
            false,
            Some(reader),
        );
        // Read once, at the opening of the table.
        assert_eq!(READS.load(Ordering::Relaxed), 1);
        for _ in 0..20 {
            bench.step();
        }
        assert_eq!(READS.load(Ordering::Relaxed), 1);
        // The copies installed: read again once.
        let mut settings = TestSettings::new(&SETS);
        settings.born(&mut bench.rig, track, "reads");
        bench.step();
        assert_eq!(READS.load(Ordering::Relaxed), 2);
        // A set beside them changed: compared, never read.
        settings.write(
            &mut bench.rig,
            track,
            "trial.track.weight",
            SettingValue::Unsigned(5),
        );
        for _ in 0..3 {
            bench.step();
        }
        assert_eq!(READS.load(Ordering::Relaxed), 2);
        // The budget changed: read again once.
        settings.write(
            &mut bench.rig,
            track,
            "tally.boundary.budget_permille",
            SettingValue::Unsigned(50),
        );
        for _ in 0..3 {
            bench.step();
        }
        assert_eq!(READS.load(Ordering::Relaxed), 3);
        assert_eq!(budget_of(&mut bench, track), 50);
    });
}

#[test]
fn boundary_state_travels_with_the_lot() {
    within(|| {
        let mut bench = Bench::new(2);
        let track = bench.track("l3b.travel", &[], false, Some(TALLY_READER));
        let mut calls = Vec::new();
        for digit in 1..=5 {
            calls.push(bench.call(
                track,
                AddDigitCommand::NAME,
                &format!(r#"{{"digit": {digit}}}"#),
            ));
            bench.step();
            // Home again with its lot: the same table, open.
            assert!(bench.rig.home_lot(track).boundary.is_open());
        }
        assert_eq!(bench.tally(track), digits(&[1, 2, 3, 4, 5]));
        // Each call played at the boundary of the step after it, by the table of the track.
        for (step, invocation) in (0_u64..).zip(calls) {
            let answer = bench.answer(invocation);
            assert_eq!(answer.status, Status::Done);
            assert_eq!(answer.applied_at_tick, Some(TickIndex(step)));
        }
    });
}

#[test]
fn track_without_commands_skips_the_boundary() {
    within(|| {
        // A template that plays no command has no node of the reads.
        let world = tally_world();
        let graph = match StepTemplate::ordinary().assemble(&StepTarget::of(&world), &[]) {
            Ok(graph) => graph,
            Err(error) => panic!("{error}"),
        };
        let names = node_names(&graph);
        assert!(!names.contains(&"frame.step.boundary_reads"), "{names:?}");
        // A track whose table is not opened: its steps play, its calls are refused at the gate,
        // its world is never touched.
        let mut bench = Bench::new(2);
        let track = bench.track("l3b.closed", &[StepSystem::core(&AWAKE)], false, None);
        let request = CallRequest {
            track: Some(track),
            ..CallRequest::json(AddDigitCommand::NAME, r#"{"digit": 1}"#)
        };
        let CallTicket::Ready(refused) = bench.registry.call(&mut bench.source, request) else {
            panic!("refused at the gate");
        };
        assert_eq!(refused.status, Status::Failed);
        // No table opened for the track: the gate finds no track to queue the call for.
        assert_eq!(refused.error_code(), Some(t3dd_command::codes::NOT_FOUND));
        for _ in 0..5 {
            bench.step();
        }
        assert!(!bench.rig.home_lot(track).boundary.is_open());
        assert_eq!(bench.rig.conductor.track_steps(track), Some(5));
        assert_eq!(bench.tally(track), 0);
        assert!(played(&bench.registry, track).is_empty());
    });
}

/// The budget of a boundary without a limit (`BoundaryBudget::budget_ns`).
const BUDGET_WITHOUT_LIMIT: u32 = 0;

/// `read_boundary`, the budget of the boundary without a limit.
fn read_without_limit(world: &World, rate: Rate) -> (BoundaryBudget, PlayLimits) {
    let (budget, limits) = read_boundary(world, rate);
    (
        BoundaryBudget {
            budget_permille: BUDGET_WITHOUT_LIMIT,
            ..budget
        },
        limits,
    )
}

#[test]
fn boundary_reads_see_node_1_writes() {
    within(|| {
        let mut bench = Bench::new(2);
        // A budget without a limit: node 1 reads both calls at step 0, whatever the load of the
        // machine, and node 2 begins the read.
        let reader = BoundarySettingsReader {
            read: read_without_limit,
            ..TALLY_READER
        };
        let track = bench.track("l3b.see", &[], false, Some(reader));
        bench.call(track, AddDigitCommand::NAME, r#"{"digit": 5}"#);
        let read = bench.call(track, TotalCommand::NAME, "{}");
        bench.step();
        // Played by node 2 of step 0, after the write of node 1 of the same step.
        let answer = bench.answer(read);
        assert_eq!(answer.status, Status::Done);
        assert_eq!(answer.applied_at_tick, Some(TickIndex(0)));
        assert_eq!(
            answer.result_as::<Total>().map(|total| total.digits),
            Some(5)
        );
    });
}

#[test]
fn asleep_track_wakes_for_a_call() {
    within(|| {
        let mut bench = Bench::new(2);
        // No system: its steps change nothing, and it falls asleep without a deadline.
        let track = bench.track("l3b.asleep", &[], false, Some(TALLY_READER));
        for _ in 0..STEPS_TO_SLEEP {
            if asleep(&bench, track) {
                break;
            }
            bench.step();
        }
        assert!(asleep(&bench, track), "the track fell asleep");
        // A call in its table wakes it: played at its next boundary.
        bench.call(track, AddDigitCommand::NAME, r#"{"digit": 5}"#);
        bench.step();
        assert_eq!(bench.tally(track), 5);
    });
}

/// The images a second of the master of the test of the call at a variable step.
const VARIABLE_IMAGES_HZ: u32 = 60;

/// The cycles, a step of time apart, the test of the call at a variable step plays to see its
/// track asleep: a few images of the master.
const VARIABLE_TURNS: u64 = 16;

#[test]
fn asleep_at_a_variable_step_a_call_is_played_and_the_track_sleeps_again() {
    within(|| {
        let mut bench = Bench::new(2);
        let track = bench.track("l3b.variable_call", &[], false, Some(TALLY_READER));
        let start = Nanos(bench.now);
        bench
            .rig
            .sim_mut(track)
            .clock
            .set_step_mode(StepMode::Variable, start);
        // Its first step before the stage, one per cycle without one: it falls asleep without
        // a deadline, and a master that draws on demand has nothing to draw for it.
        bench.turn();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&bench.rig.scheduler, &images);
        let mut stage = TestStage::new(graph, VARIABLE_IMAGES_HZ, start);
        stage.rule = OutputRedraw::OnDemand;
        bench.rig.add_stage(MAIN_OUTPUT, stage);
        for _ in 0..VARIABLE_TURNS {
            if asleep(&bench, track) {
                break;
            }
            bench.turn();
        }
        assert!(asleep(&bench, track), "the track fell asleep");
        let played = bench.rig.conductor.track_steps(track);
        let lots = step_lots(&bench.rig, track);
        // A call between two images wakes it: a lot of no step plays it at once, and the image
        // it then asks of the master plays its next step, after which it sleeps again.
        bench.call(track, AddDigitCommand::NAME, r#"{"digit": 5}"#);
        bench.turn();
        assert!(step_lots(&bench.rig, track) > lots, "no lot for the call");
        assert_eq!(bench.rig.conductor.track_steps(track), played);
        for _ in 0..VARIABLE_TURNS {
            bench.turn();
        }
        assert_eq!(bench.tally(track), 5);
        assert!(
            bench.rig.conductor.track_steps(track) > played,
            "its next step was played"
        );
        assert!(asleep(&bench, track), "asleep again");
    });
}

#[test]
fn lot_without_step_plays_the_surfaces() {
    within(|| {
        let mut bench = Bench::new(2);
        let track = bench.track("l3b.paused", &[], true, Some(TALLY_READER));
        // A call alone, no version: the lot of no step of the paused track plays it, and plays
        // no step.
        bench.call(track, AddDigitCommand::NAME, r#"{"digit": 6}"#);
        bench.step();
        assert_eq!(bench.tally(track), 6);
        assert_eq!(bench.rig.conductor.track_steps(track), Some(0));
    });
}

#[test]
fn a_paused_track_with_a_call_gets_its_lot() {
    within(|| {
        let mut bench = Bench::new(2);
        let track = bench.track("l3b.paused_call", &[], true, Some(TALLY_READER));
        bench.step();
        let lots = |bench: &Bench| {
            bench
                .rig
                .conductor
                .track_lots(track)
                .map_or(0, |(lots, _)| lots[LotKind::Step.rank()])
        };
        // Paused, with nothing that waits: no lot.
        let before = lots(&bench);
        bench.step();
        assert_eq!(lots(&bench), before);
        // A call, and nothing else: no version, no setting. The call alone gives the track one
        // lot of no step (what it plays: `lot_without_step_plays_the_surfaces`).
        bench.call(track, AddDigitCommand::NAME, r#"{"digit": 6}"#);
        assert!(bench.registry.calls_waiting(track));
        bench.step();
        assert_eq!(lots(&bench), before + 1);
    });
}

#[test]
fn a_read_in_pause_is_answered() {
    within(|| {
        let mut bench = Bench::new(2);
        let track = bench.track("l3b.paused_read", &[], true, Some(TALLY_READER));
        bench.step();
        // No read ranged yet: no deadline written.
        assert_eq!(bench.deadline(track), BoundaryDeadline::default());
        // A write and a read for the paused track: its lot of no step plays both, the read
        // after the write, though no node 2 runs.
        bench.call(track, AddDigitCommand::NAME, r#"{"digit": 6}"#);
        let read = bench.call(track, TotalCommand::NAME, "{}");
        let answer = bench.step_until_answer(track, read);
        // The lot of no step wrote the deadline of the read it ranged: the end of a budget
        // with a limit, on the clock of the registry.
        assert_ne!(bench.deadline(track), BoundaryDeadline::default());
        assert_ne!(bench.deadline(track).at(), Nanos(u64::MAX));
        assert_eq!(answer.status, Status::Done);
        assert_eq!(
            answer.result_as::<Total>().map(|total| total.digits),
            Some(6)
        );
        assert_eq!(bench.rig.conductor.track_steps(track), Some(0));
    });
}

#[test]
fn open_boundary_says_a_lot_is_out() {
    within(|| {
        let mut bench = Bench::new(2);
        let track = bench.track("l3b.out", &[], false, None);
        // Its step 0 launched: the lot is out until a cycle takes it back.
        bench.rig.cycle(Nanos(bench.now));
        assert!(bench.rig.conductor.in_flight_of(track));
        let refused = bench.rig.conductor.open_boundary(track);
        assert!(
            matches!(&refused, Err(error) if error.code == codes::TRACK_LOT_OUT),
            "{refused:?}"
        );
        // Back home, it opens.
        bench.step();
        assert!(bench.rig.conductor.open_boundary(track).is_ok());
        assert!(bench.rig.home_lot(track).boundary.is_open());
    });
}

#[test]
fn open_boundary_refuses_a_track_without_commands() {
    within(|| {
        let mut bench = Bench::new(2);
        let service = idle(&bench.rig);
        let (track, _) = add_track_in(
            &mut bench.rig,
            "l3b.no_commands",
            StepTemplate::ordinary(),
            &[],
            false,
            service,
            tally_world(),
        );
        let refused = bench.rig.conductor.open_boundary(track);
        assert!(
            matches!(&refused, Err(error) if error.code == codes::TRACK_WITHOUT_COMMANDS),
            "{refused:?}"
        );
        assert!(!bench.rig.home_lot(track).boundary.is_open());
    });
}

/// Fixed (test): the reads of `reads_over_budget_wait_next_step`, more than the steps it plays
/// at a spent budget (three, each beginning one read), so that at least two are still in the
/// table when the budget without limit plays every read left at once.
const READS_OVER_BUDGET: usize = 5;

#[test]
fn reads_over_budget_wait_next_step() {
    within(|| {
        let reader = BoundarySettingsReader {
            read: read_spent,
            ..TALLY_READER
        };
        let mut bench = Bench::new(2);
        let track = bench.track("l3b.late", &[StepSystem::core(&AWAKE)], false, Some(reader));
        let mut settings = TestSettings::new(&SETS);
        settings.born(&mut bench.rig, track, "late");
        let budget = "tally.boundary.budget_permille";
        settings.write(
            &mut bench.rig,
            track,
            budget,
            SettingValue::Unsigned(SPENT_PERMILLE.into()),
        );
        // Applied at step 0, read at the boundary of step 1: spent from there on.
        bench.step();
        let reads: [InvocationId; READS_OVER_BUDGET] =
            core::array::from_fn(|_| bench.call(track, TotalCommand::NAME, "{}"));
        // Ranged at step 1, past its deadline: node 2 begins the first whatever it, the others
        // wait, in the table, in their order.
        bench.step();
        assert_eq!(bench.answer(reads[0]).status, Status::Done);
        assert!(bench.unanswered(reads[1]));
        // Step 2 ranges nothing new, and its deadline is spent too: the read at the head plays,
        // though that boundary ranged nothing, and only it.
        bench.step();
        assert_eq!(bench.answer(reads[1]).status, Status::Done);
        assert!(bench.unanswered(reads[2]));
        // A budget without limit, applied at step 3, read at the boundary of step 4: step 3,
        // still spent, plays the head; step 4 every read left.
        settings.write(
            &mut bench.rig,
            track,
            budget,
            SettingValue::Unsigned(BUDGET_WITHOUT_LIMIT.into()),
        );
        bench.step();
        assert_eq!(bench.answer(reads[2]).status, Status::Done);
        assert!(bench.unanswered(reads[3]));
        bench.step();
        // The workers of node 2 play them at once: their answers come out in any order.
        for read in &reads[3..] {
            assert_eq!(bench.answer(*read).status, Status::Done);
        }
    });
}

#[test]
fn step_without_reads_touches_no_deadline() {
    within(|| {
        let mut bench = Bench::new(2);
        let track = bench.track("l3b.no_deadline", &[], false, Some(TALLY_READER));
        let read = bench.call(track, TotalCommand::NAME, "{}");
        assert_eq!(bench.step_until_answer(track, read).status, Status::Done);
        // The deadline of the boundary that ranged the read, past which nothing waits.
        let written = bench.deadline(track);
        assert_ne!(written, BoundaryDeadline::default());
        for _ in 0..5 {
            bench.call(track, AddDigitCommand::NAME, r#"{"digit": 1}"#);
            bench.step();
            assert_eq!(bench.deadline(track), written);
        }
    });
}

/// A world of the tally with player 0, whose actions the calls of the tests stamp.
fn played_world() -> World {
    let mut world = tally_world();
    let (_, limits) = read_boundary(&world, Rate::whole(120));
    let mut players = PlayerTable::new(&limits).unwrap_or_else(|error| panic!("{}", error.0));
    assert!(players.add(true).is_some());
    if let Err(error) = world.insert_resource(players) {
        panic!("the players: {error}");
    }
    world
}

/// Whether `track` is paused.
fn paused(bench: &Bench, track: TrackId) -> bool {
    bench
        .rig
        .conductor
        .tracks()
        .get(track)
        .is_some_and(|sim| matches!(sim.state, TrackState::Paused { .. }))
}

/// Whether `track` is asleep.
fn asleep(bench: &Bench, track: TrackId) -> bool {
    bench
        .rig
        .conductor
        .tracks()
        .get(track)
        .is_some_and(|sim| matches!(sim.state, TrackState::Asleep { .. }))
}

/// The steps a game action of the test of the sleep is dated ahead of the next step: past the
/// next, so that the track has steps to sleep through.
const LEAD: u64 = 6;

#[test]
fn a_track_sleeps_until_its_dated_action() {
    within(|| {
        let mut bench = Bench::new(2);
        // No system: a step that writes nothing would let it fall asleep.
        let track = bench.track_in("l3b.lead", &[], false, Some(TALLY_READER), played_world());
        bench.step();
        let next = bench.rig.conductor.track_steps(track).unwrap_or(0);
        let at = TickIndex(next + LEAD);
        let action = bench.call_at(
            track,
            PlayDigitCommand::NAME,
            r#"{"digit": 7}"#,
            Some(DateTarget::Tick(at)),
        );
        // Its boundary dates the action for a step to come, and the step writes nothing: the
        // track sleeps until the step of the action (`docs/design/commandes.md` amendment 118),
        // where it plays it, which writes the tally.
        let mut slept = false;
        for _ in 0..=LEAD {
            bench.step();
            slept |= asleep(&bench, track);
        }
        assert!(slept, "asleep until its dated action");
        let answer = bench.answer(action);
        assert_eq!(answer.status, Status::Done);
        assert_eq!(answer.applied_at_tick, Some(at));
        assert_eq!(bench.tally(track), 7);
    });
}

#[test]
fn a_read_left_keeps_the_track_awake() {
    within(|| {
        let reader = BoundarySettingsReader {
            read: read_spent,
            ..TALLY_READER
        };
        let mut bench = Bench::new(2);
        // No system: a step that writes nothing would let it fall asleep.
        let track = bench.track("l3b.read_left", &[], false, Some(reader));
        let mut settings = TestSettings::new(&SETS);
        settings.born(&mut bench.rig, track, "read_left");
        settings.write(
            &mut bench.rig,
            track,
            "tally.boundary.budget_permille",
            SettingValue::Unsigned(SPENT_PERMILLE.into()),
        );
        bench.step();
        bench.step();
        // Its boundary spends its budget at once: node 2 begins one read a step, the last waits
        // in the table, and the track stays awake for it.
        for _ in 0..STEPS_TO_SLEEP {
            bench.call(track, TotalCommand::NAME, "{}");
        }
        let read = bench.call(track, TotalCommand::NAME, "{}");
        for _ in 0..STEPS_TO_SLEEP {
            bench.step();
            assert!(bench.unanswered(read));
            assert!(!asleep(&bench, track), "asleep with a read left");
        }
    });
}

/// The places of the outbound queue of the test of the sleep on a full queue: the fewest the
/// setting admits.
const OUTBOUND_PLACES: u32 = t3dd_command::settings::bounds::OUTBOUND_CAPACITY_LEAST;

#[test]
fn a_track_sleeps_while_its_answers_wait_for_room() {
    within(|| {
        let mut bench = Bench::on(
            2,
            tally_commands_with(|values| values.outbound_capacity = OUTBOUND_PLACES),
        );
        // No system: a step that writes nothing lets it fall asleep.
        let track = bench.track("l3b.full_outbound", &[], false, Some(TALLY_READER));
        bench.step();
        // One write more than the outbound queue holds, and nobody takes the answers: the last
        // waits in the table of the track for a place.
        let calls: Vec<InvocationId> = (0..=OUTBOUND_PLACES)
            .map(|_| bench.call(track, AddDigitCommand::NAME, r#"{"digit": 1}"#))
            .collect();
        // The step that plays them writes the tally; the next ones write nothing.
        bench.step();
        for _ in 0..STEPS_TO_SLEEP {
            if asleep(&bench, track) {
                break;
            }
            bench.step();
        }
        assert!(
            asleep(&bench, track),
            "the track stays awake while an answer waits for a place"
        );
        // Asleep, it plays no step however long the queue stays full.
        let steps = bench.rig.conductor.track_steps(track);
        for _ in 0..STEPS_TO_SLEEP {
            bench.step();
        }
        assert!(asleep(&bench, track));
        assert_eq!(bench.rig.conductor.track_steps(track), steps);
        // A place freed wakes it: one step, the steps it slept through skipped without a burst,
        // and the answer that waited goes out.
        let mut answered: Vec<InvocationId> = bench
            .answers
            .take_next(&bench.registry)
            .map(|answer| answer.invocation)
            .into_iter()
            .collect();
        bench.step();
        assert_eq!(
            bench.rig.conductor.track_steps(track),
            steps.map(|steps| steps + 1)
        );
        for answer in bench.answers.take_all(&bench.registry) {
            assert_eq!(answer.status, Status::Done);
            answered.push(answer.invocation);
        }
        assert_eq!(answered, calls);
    });
}

/// The places of the queue and of the table of a track of the test of the calls behind a full
/// table: the fewest the setting admits.
const INBOUND_PLACES: u32 = t3dd_command::settings::bounds::INBOUND_CAPACITY_LEAST;

#[test]
fn a_track_sleeps_while_calls_wait_behind_its_full_table() {
    calls_behind_a_full_table(false);
}

#[test]
fn a_paused_track_gets_no_lot_for_calls_behind_its_full_table() {
    calls_behind_a_full_table(true);
}

/// A track, `paused` or not, whose table is full of answers waiting for room in the outbound
/// queue, with calls behind it in its queue: they neither keep it awake nor give it a lot of no
/// step; a take wakes it, and every answer comes out, in the order of the calls.
fn calls_behind_a_full_table(paused: bool) {
    within(move || {
        let mut bench = Bench::on(
            2,
            tally_commands_with(|values| {
                values.inbound_capacity = INBOUND_PLACES;
                values.outbound_capacity = OUTBOUND_PLACES;
            }),
        );
        let track = bench.track("l3b.full_table", &[], paused, Some(TALLY_READER));
        bench.step();
        let mut calls: Vec<InvocationId> = Vec::new();
        let mut send = |bench: &mut Bench| {
            for _ in 0..INBOUND_PLACES {
                calls.push(bench.call(track, AddDigitCommand::NAME, r#"{"digit": 1}"#));
            }
        };
        // A first batch fills the outbound queue, a second the table of the track.
        send(&mut bench);
        bench.step();
        send(&mut bench);
        for _ in 0..STEPS_TO_SLEEP {
            bench.step();
        }
        assert!(paused || asleep(&bench, track), "the track fell asleep");
        // A third batch comes behind the full table: no step, no lot.
        send(&mut bench);
        let steps = bench.rig.conductor.track_steps(track);
        let lots = bench.rig.conductor.track_lots(track);
        for _ in 0..STEPS_TO_SLEEP {
            bench.step();
        }
        assert!(
            paused || asleep(&bench, track),
            "a call behind a full table wakes"
        );
        assert_eq!(bench.rig.conductor.track_steps(track), steps);
        assert_eq!(
            bench.rig.conductor.track_lots(track),
            lots,
            "a call behind a full table gives a lot"
        );
        // A take wakes it: one lot.
        let mut answered: Vec<InvocationId> = bench
            .answers
            .take_next(&bench.registry)
            .map(|answer| answer.invocation)
            .into_iter()
            .collect();
        bench.step();
        assert_ne!(
            bench.rig.conductor.track_lots(track),
            lots,
            "a take wakes no lot"
        );
        // Each take frees a place, whose lot reads a call: all come out, in their order.
        for _ in 0..(calls.len() * STEPS_TO_SLEEP as usize) {
            if answered.len() == calls.len() {
                break;
            }
            for answer in bench.answers.take_all(&bench.registry) {
                assert_eq!(answer.status, Status::Done);
                answered.push(answer.invocation);
            }
            bench.step();
        }
        assert_eq!(answered, calls);
    });
}

#[test]
fn a_dated_action_waits_for_the_lot_that_opens_its_step() {
    within(|| {
        let mut bench = Bench::new(2);
        let track = bench.track_in("l3b.dated", &[], true, Some(TALLY_READER), played_world());
        let mut settings = TestSettings::new(&SETS);
        settings.born(&mut bench.rig, track, "dated");
        // A call of a surface, and a game action dated for step 0, the step still to open.
        bench.call(track, AddDigitCommand::NAME, r#"{"digit": 6}"#);
        let action = bench.call_at(
            track,
            PlayDigitCommand::NAME,
            r#"{"digit": 7}"#,
            Some(DateTarget::Tick(TickIndex(0))),
        );
        // A version for the paused track: its lot of no step plays the call, not the action.
        settings.write(
            &mut bench.rig,
            track,
            "tally.boundary.budget_permille",
            SettingValue::Unsigned(40),
        );
        bench.step();
        assert_eq!(bench.rig.conductor.track_steps(track), Some(0));
        assert_eq!(bench.tally(track), 6);
        assert!(bench.unanswered(action));
        // Running again: the lot that opens step 0 plays it there.
        bench.rig.sim_mut(track).resume(Nanos(bench.now));
        bench.step();
        assert_eq!(bench.tally(track), 67);
        let answer = bench.answer(action);
        assert_eq!(answer.status, Status::Done);
        assert_eq!(answer.applied_at_tick, Some(TickIndex(0)));
    });
}

/// What a hook of the boundary and a fan-out of the tests were called for, counted.
#[derive(Default)]
struct HookCalls {
    before: AtomicU32,
    after: AtomicU32,
    told: AtomicU32,
}

/// A hook of the boundary that counts and lets every action and change through.
struct CountingHook(Arc<HookCalls>);

impl BoundaryHook for CountingHook {
    fn before_input(&mut self, _: &PlayStamp, _: CommandId) -> Result<(), CommandError> {
        self.0.before.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    fn after_input(&mut self, _: &PlayStamp, _: CommandId, _: &dyn PlayArgs) {
        self.0.after.fetch_add(1, Ordering::AcqRel);
    }

    fn player_change(
        &mut self,
        _: InvocationId,
        _: &PlayerChange,
    ) -> Result<ChangeRoute, CommandError> {
        Ok(ChangeRoute::Here)
    }
}

/// A fan-out of the settings that counts.
struct CountingFanout(Arc<HookCalls>);

impl SettingsFanout for CountingFanout {
    fn deposited(&mut self, _: TrackId, _: &SettingsVersion, _: TickIndex) {
        self.0.told.fetch_add(1, Ordering::AcqRel);
    }
}

/// The rounds of the test of the hooks: one game action and one version a round.
const HOOK_ROUNDS: u32 = 8;

/// The steps of the test of the hooks where nothing is called nor written that warm up, not
/// counted.
const QUIET_WARM: u64 = 2;

/// The steps of the test of the hooks where nothing is called nor written whose allocations are
/// counted, after the warm ones.
const QUIET_COUNTED: u64 = 8;

/// What the test of the hooks sees of a run.
#[derive(Debug, PartialEq)]
struct HookedRun {
    /// The tally of the world of the main track.
    tally: u64,
    /// The calls recorded.
    played: Played,
    /// The lots of steps and of service of the main track.
    lots: Option<[u64; LotKind::TRACK_KINDS]>,
    /// The nodes of the graphs of steps and of service of the main track, by name.
    nodes: Vec<&'static str>,
    /// The allocations of the loop over the quiet steps.
    quiet_allocations: u64,
}

/// `HOOK_ROUNDS` steps of a main track that plays a game action at each and applies a version
/// of its settings after each, its hook of the boundary and its fan-out the counting ones when
/// `hooked`, then quiet steps whose boundary has nothing to play.
fn hooked_rounds(hooked: Option<&Arc<HookCalls>>) -> HookedRun {
    let fanout =
        hooked.map(|calls| Box::new(CountingFanout(Arc::clone(calls))) as Box<dyn SettingsFanout>);
    let (mut rig, registry, main) = served_tally_rig(played_world(), fanout);
    if let Some(calls) = hooked {
        rig.home_lot(main).boundary.hook = Some(Box::new(CountingHook(Arc::clone(calls))));
    }
    let mut source = calls_source();
    let start = rig.conductor.time();
    for round in 0..HOOK_ROUNDS {
        let args = format!(r#"{{"digit": {}}}"#, round % 10);
        let request = CallRequest {
            track: Some(main),
            at: Some(DateTarget::Tick(TickIndex(u64::from(round)))),
            ..CallRequest::json(PlayDigitCommand::NAME, &args)
        };
        assert!(matches!(
            registry.call(&mut source, request),
            CallTicket::Queued(_)
        ));
        // A value the round before did not hold: a version each round.
        let value = SettingValue::Unsigned(u64::from(round) + 1);
        let write = named_session_write("trial.track.weight@main", value);
        assert!(
            super::home_settings::home_settings(&mut rig)
                .push(write)
                .is_ok()
        );
        rig.ask_service(main);
        rig.settle(start.saturating_add(NanoDuration(u64::from(round) * STEP_120)));
    }
    let quiet = u64::from(HOOK_ROUNDS);
    let at = |step: u64| start.saturating_add(NanoDuration(step * STEP_120));
    for step in quiet..quiet + QUIET_WARM {
        rig.settle(at(step));
    }
    let counted = allocations_of!(|| {
        for step in quiet + QUIET_WARM..quiet + QUIET_WARM + QUIET_COUNTED {
            rig.settle(at(step));
        }
    });
    let slots = rig
        .conductor
        .track_slots(main)
        .map(|slots| [slots.step, slots.service]);
    let nodes = slots
        .into_iter()
        .flatten()
        .flat_map(|slot| rig.scheduler.graph_nodes(slot).unwrap_or_default())
        .map(|node| node.name)
        .collect();
    HookedRun {
        tally: tally_of(&mut rig, main),
        played: played(&registry, main),
        lots: rig.conductor.track_lots(main).map(|(lots, _)| lots),
        nodes,
        quiet_allocations: counted,
    }
}

#[test]
fn hooks_cost_nothing_when_empty() {
    within(|| {
        // Without a hook of the boundary nor a fan-out: the actions and the versions apply,
        // and a step whose boundary has nothing to play allocates nothing in the loop. Where a
        // hook would be called, the node of the game actions and the node of the versions,
        // nothing is allocated either: counted on the thread of the tests of the crate
        // (`boundary_steps_allocate_nothing`, `applied_settings_go_back_without_allocation`).
        let empty = hooked_rounds(None);
        assert!(!empty.nodes.is_empty());
        assert_eq!(empty.quiet_allocations, 0, "allocations of the quiet steps");
        // With the counting ones: called once per action and once per buffer of a version,
        // and nothing else changes — the same played, the same lots, the same nodes in the
        // graphs; empty, nothing is called.
        let calls = Arc::new(HookCalls::default());
        let hooked = hooked_rounds(Some(&calls));
        assert_eq!(hooked, empty);
        assert_eq!(
            [&calls.before, &calls.after, &calls.told].map(|count| count.load(Ordering::Acquire)),
            [HOOK_ROUNDS; 3]
        );
    });
}
