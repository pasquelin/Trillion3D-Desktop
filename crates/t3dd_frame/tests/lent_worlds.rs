//! The worlds lent to node S2 of the main track
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! A40.2) and the events of the structure of a world, said at its boundary
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A40.3): a move of
//! entities between the worlds of two tracks holds them both at home, takes them in one lot of
//! service and gives them back; a track out is waited for, one that leaves ends the call, one of a
//! running pair refuses it; the stop never waits for a loan; nothing is held, looked at nor
//! allocated while no call lends.
//!
//! The time is simulated: each step falls at the instant the test gives, and a step that must stay
//! out waits at a gate of the test.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor and the counts of the lots, not the probes of its test tracks"
)]
mod l2_common;

/// The host and the commands of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests, shared whole: this program makes its registry and its settings service by them"
)]
#[path = "l3_cases/commands.rs"]
mod commands;
/// The worlds, systems and tracks of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of the graph of a step, shared whole: this program adds its own tracks through them"
)]
#[path = "l3_cases/trial.rs"]
mod trial;

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Arc;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, allocations_of, held_while, until_within};
use t3dd_base::{ModuleName, NanoDuration, Nanos, TickIndex, TrackId};
use t3dd_command::test_support::{
    KeptAnswers, give_version, hold_for_replay, listen, queued, result_of,
};
use t3dd_command::{
    BoundaryBudget, CORE_SET, CallRequest, CallSource, Envelope, EventSorter, InvocationId,
    PlayLimits, Registry, SourceId, TopicId,
};
use t3dd_ecs::commands::{
    ENTITY_CREATED, EntityCreateCommand, EntityMoveCommand, EntityMoveResult, SET,
};
use t3dd_ecs::{Component, EntityHandle, ReflectedValues};
use t3dd_frame::clock::SimStep;
use t3dd_frame::conductor::{
    FrameSettings, NoServices, ServiceBundle, ServiceDemand, ServiceSource, TrackRemoval,
};
use t3dd_frame::service::{ServicePlace, ServiceTemplate};
use t3dd_frame::step::{BoundarySettingsReader, SideNodes, StepSystem, StepTemplate, StepVariant};
use t3dd_settings::commands::{FileSettings, SETTING_MODULE};
use t3dd_settings::{SettingSetDecl, SettingValue, SettingsEntry};
use t3dd_tasks::test_support::exclusive_node;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::commands::{commands_on, test_settings_service};
use crate::l2_common::facts::{named_session_write, registry_of};
use crate::l2_common::settings::{TrialTrack, world_value};
use crate::l2_common::{Rig, STEP_120, cycle_with, service_lots, step_lots, within};
use crate::trial::{
    Mark, SECOND, add_track_in, install_born, main_settings, service_graph, trial_world,
};

/// The sets of the settings of the tests: a set of a track, and the files of the settings
/// service.
const SETS: [(&str, &SettingSetDecl); 2] = [
    ("trial", TrialTrack::DECL),
    (SETTING_MODULE.0, FileSettings::DECL),
];

/// No budget for a boundary, and its bounds at their defaults: the calls queued together are
/// played together.
const READER: BoundarySettingsReader = BoundarySettingsReader {
    budget_set: TrialTrack::DECL,
    limits_set: TrialTrack::DECL,
    read: |_, rate| {
        (
            BoundaryBudget {
                budget_permille: 0,
                ..BoundaryBudget::with_defaults(SimStep::of_rate(rate).duration_ns)
            },
            PlayLimits::from_values(t3dd_command::PlayValues::default(), rate),
        )
    },
};

/// The steps within which a call of the tests is taken by the boundary of the main track, then
/// looked at by node S2.
const A_FEW_STEPS: u64 = 8;

/// The steps played to see that something does not happen.
const WATCHED: u64 = 4;

/// Where a step of a track waits while the test keeps it out.
#[derive(Default)]
struct Gate {
    closed: AtomicBool,
    /// Raised by a step that waits at the closed gate.
    reached: AtomicBool,
}

/// A node of the lot of service of the main track that fails while its flag is raised.
struct FailWhile(Arc<AtomicBool>);

impl ExclusiveTask for FailWhile {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        if self.0.load(Ordering::Acquire) {
            return Err(TaskFault {
                code: t3dd_frame::track::codes::UNKNOWN_TRACK,
            });
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// A track of the tests and the gate of its steps.
struct Played {
    track: TrackId,
    gate: Arc<Gate>,
}

/// A conductor whose main track carries the settings service and plays the global commands at its
/// node S2, and whose tracks play their own at their boundary, on simulated time.
struct Bench {
    rig: Rig,
    registry: Arc<Registry>,
    main: TrackId,
    /// Raised, the lots of service of the main track fail after their node S2.
    fails: Arc<AtomicBool>,
    others: Vec<Played>,
    now: Nanos,
    source: CallSource,
    answers: KeptAnswers,
}

impl Bench {
    /// The bench: its main track, then a track for each of `paused`, paused or not.
    fn new(paused: &[bool]) -> Self {
        Self::with(&FrameSettings::default(), paused)
    }

    /// The same, the conductor made with `settings`.
    fn with(settings: &FrameSettings, paused: &[bool]) -> Self {
        let mut rig = Rig::new(2, settings);
        let registry = Arc::new(commands_on(
            Some(rig.scheduler.clock()),
            &[],
            &[&CORE_SET, &SET],
        ));
        assert!(rig.wake_for_calls_of(&registry));
        let mut service = Box::new(test_settings_service(registry_of(&SETS)));
        let mut add = |name: &str, paused: bool, template: ServiceTemplate| {
            let gate = Arc::new(Gate::default());
            let at = Arc::clone(&gate);
            let node = exclusive_node("test.gate", ModuleName("trial"), move |_, _| {
                if at.closed.load(Ordering::Acquire) {
                    at.reached.store(true, Ordering::Release);
                    held_while(&at.closed);
                }
                Ok(ExclusiveOutcome::Continue)
            });
            let steps = StepTemplate::new(StepVariant {
                side_nodes: SideNodes(vec![node]),
                ..StepVariant::default()
            })
            .with_commands(Arc::clone(&registry), READER);
            let graph = service_graph(&rig, template);
            let (track, _) = add_track_in(
                &mut rig,
                name,
                steps,
                &[StepSystem::core(&SECOND)],
                paused,
                graph,
                trial_world(),
            );
            if let Err(error) = rig.conductor.open_boundary(track) {
                panic!("the boundary opens: {error}");
            }
            install_born(&mut rig, &mut service, track, name);
            Played { track, gate }
        };
        let fails = Arc::new(AtomicBool::new(false));
        let template = ServiceTemplate::main(Arc::clone(&registry)).with_node(
            ServicePlace::AfterTrim,
            "test.fails",
            ModuleName("trial"),
            Box::new(FailWhile(Arc::clone(&fails))),
        );
        let main = add("main", false, template).track;
        let others = paused
            .iter()
            .enumerate()
            .map(|(rank, &paused)| add(&format!("other{rank}"), paused, ServiceTemplate::track()))
            .collect();
        rig.conductor
            .set_settings_service(main_settings(&registry, service));
        let now = rig.conductor.time();
        let mut bench = Self {
            rig,
            registry,
            main,
            fails,
            others,
            now,
            source: CallSource::interface(9),
            answers: KeptAnswers::default(),
        };
        bench.play(A_FEW_STEPS);
        bench
    }

    /// The track of `others` at `rank`.
    fn other(&self, rank: usize) -> TrackId {
        self.others[rank].track
    }

    /// Cycles at the instant of the bench, `source` the facade, until `done`; fails with `what`.
    fn until_from(
        &mut self,
        source: &mut dyn ServiceSource,
        what: &str,
        done: &mut dyn FnMut(&mut Self) -> bool,
    ) {
        let came = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            cycle_with(
                &mut self.rig.conductor,
                &self.rig.scheduler,
                source,
                self.now,
            );
            done(self)
        });
        assert!(came, "never came: {what}");
    }

    /// Cycles at the instant of the bench until `done`; fails with `what`.
    fn until(&mut self, what: &str, done: &mut dyn FnMut(&mut Self) -> bool) {
        self.until_from(&mut NoServices, what, done);
    }

    /// Plays what is due `steps` steps on, one after the other, all but `out` lots taken back
    /// before the next.
    fn play_but(&mut self, steps: u64, out: usize) {
        for _ in 0..steps {
            self.now = self.now.saturating_add(NanoDuration(STEP_120));
            self.until("the lots back", &mut |bench| {
                bench.rig.conductor.in_flight() <= out
            });
        }
    }

    /// Plays `steps` steps, each taken back before the next.
    fn play(&mut self, steps: u64) {
        self.play_but(steps, 0);
    }

    /// Closes the gate of the track `rank` and plays until one of its steps waits there, the only
    /// lot out.
    fn keep_out(&mut self, rank: usize) -> Arc<Gate> {
        let gate = Arc::clone(&self.others[rank].gate);
        gate.closed.store(true, Ordering::Release);
        self.play_but(1, 1);
        self.until("the step at its gate", &mut |_| {
            gate.reached.load(Ordering::Acquire)
        });
        gate
    }

    /// Puts `count` marks in the world of `track`, at home: the last one.
    fn mark(&mut self, track: TrackId, count: u64) -> EntityHandle {
        let mut last = EntityHandle::DANGLING;
        for value in 0..count {
            let world = &mut self.rig.home_lot(track).world;
            last = match world.create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark { value })])) {
                Ok(entity) => entity,
                Err(error) => panic!("a mark: {error}"),
            };
        }
        last
    }

    /// Whether the world of `track`, at home, holds `entity`.
    fn holds(&mut self, track: TrackId, entity: EntityHandle) -> bool {
        self.rig.home_lot(track).world.contains(entity)
    }

    /// Calls `name` with `args`, on `track` or on none.
    fn call(&mut self, track: Option<TrackId>, name: &str, args: &str) -> InvocationId {
        let request = CallRequest {
            track,
            ..CallRequest::json(name, args)
        };
        queued(self.registry.call(&mut self.source, request))
    }

    /// Calls the move of the marks of the track `from` to the track `to`.
    fn call_move(&mut self, from: TrackId, to: TrackId) -> InvocationId {
        let args = format!(
            r#"{{"from_track":{},"to_track":{},"with":["trial.mark"],"mode":"move"}}"#,
            from.to_raw(),
            to.to_raw()
        );
        self.call(None, EntityMoveCommand::NAME, &args)
    }

    /// The answer to `invocation`, if it came.
    fn answer(&mut self, invocation: InvocationId) -> Option<Box<Envelope>> {
        self.answers.take(&self.registry, invocation)
    }

    /// The answer to `invocation`, within a few steps, all but `out` lots taken back.
    fn answered(&mut self, invocation: InvocationId, out: usize) -> Box<Envelope> {
        for _ in 0..A_FEW_STEPS {
            self.play_but(1, out);
            if let Some(answer) = self.answer(invocation) {
                return answer;
            }
        }
        panic!("the call is never answered");
    }

    /// The answer to `invocation` at the instant of the bench, `source` the facade.
    fn answered_now(
        &mut self,
        source: &mut dyn ServiceSource,
        invocation: InvocationId,
    ) -> Box<Envelope> {
        let mut answer = None;
        self.until_from(source, "the answer", &mut |bench| {
            answer = bench.answer(invocation);
            answer.is_some()
        });
        match answer {
            Some(answer) => answer,
            None => panic!("the answer came"),
        }
    }

    /// Plays until `count` tracks are asked for by a call, a lot out at its gate.
    fn until_wanted(&mut self, count: u64) {
        for _ in 0..A_FEW_STEPS {
            if self.lends().0 == count {
                return;
            }
            self.play_but(1, 1);
        }
        panic!("the call never asked for its worlds: {:?}", self.lends());
    }

    /// What `frame.status` says of the loans: the tracks wanted, the calls served, the longest
    /// hold.
    fn lends(&self) -> (u64, u64, u64) {
        let events = self.rig.conductor.status().events;
        (
            events.lend_wanted,
            events.lend_holds,
            events.lend_held_ns_max,
        )
    }

    /// The lots of any kind `track` launched.
    fn lots(&self, track: TrackId) -> u64 {
        step_lots(&self.rig, track) + service_lots(&self.rig, track)
    }

    /// The steps `track` played.
    fn steps(&self, track: TrackId) -> u64 {
        match self.rig.conductor.track_steps(track) {
            Some(steps) => steps,
            None => panic!("no track {track}"),
        }
    }

    /// The track plays each step again, one lot after the other.
    fn plays_on(&mut self, track: TrackId) {
        let played = self.steps(track);
        self.play(WATCHED);
        assert_eq!(self.steps(track), played + WATCHED, "{track} plays on");
    }
}

/// A test that fails opens its gates: no worker stays held past it.
impl Drop for Bench {
    fn drop(&mut self) {
        for other in &self.others {
            other.gate.closed.store(false, Ordering::Release);
        }
    }
}

/// The code a call was refused with.
fn code(answer: &Envelope) -> &'static str {
    match &answer.error {
        Some(error) => error.code().as_str(),
        None => panic!("the call is refused"),
    }
}

/// The result of a move done.
fn moved(answer: &Envelope) -> EntityMoveResult {
    result_of(EntityMoveCommand::NAME, answer).unwrap_or_else(|said| panic!("{said}"))
}

/// The one entity a move of one mark made.
fn arrived(result: &EntityMoveResult) -> EntityHandle {
    let [entity] = result.entities.as_slice() else {
        panic!("one entity: {result:?}");
    };
    match EntityHandle::parse(entity) {
        Ok(entity) => entity,
        Err(_) => panic!("a handle: {entity}"),
    }
}

/// A facade that asks the removal of one track.
struct RemoveOnce {
    asked: Option<TrackId>,
    removed: bool,
}

impl ServiceSource for RemoveOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if track == TrackId::MAIN && self.asked.is_some() {
            ServiceDemand::TRACKS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        if demand.contains(ServiceDemand::TRACKS) {
            bundle
                .removals
                .extend(self.asked.take().map(TrackRemoval::new));
        }
        bundle
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn track_removed(&mut self, _track: TrackId) {
        self.removed = true;
    }
}

/// A facade that writes one value of a track in the settings, by the lot of service of the main one.
struct WriteOnce(Option<u64>);

impl ServiceSource for WriteOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if track == TrackId::MAIN && self.0.is_some() {
            ServiceDemand::FACTS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        ServiceBundle::new(track, demand)
    }

    fn settings_entries(&mut self, _track: TrackId, entries: &mut Vec<SettingsEntry>) {
        entries.extend(self.0.take().map(|value| {
            named_session_write("trial.track.weight@other0", SettingValue::Unsigned(value))
        }));
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}
}

/// `WriteOnce`, whose value is the version of a line a replay gives once the lot of service left the
/// conductor, before its node S2: the entries are asked last.
struct GivenAsTheLotLeaves {
    write: WriteOnce,
    registry: Arc<Registry>,
}

impl ServiceSource for GivenAsTheLotLeaves {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        self.write.pending(track)
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        self.write.take(track, demand)
    }

    fn settings_entries(&mut self, track: TrackId, entries: &mut Vec<SettingsEntry>) {
        give_version(&self.registry, true);
        self.write.settings_entries(track, entries);
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}
}

/// The line of a version given once the conductor noted the first step each track has not planned:
/// the version still applies at the step the replay holds the other track at. Fault posed: whether the
/// line is given read as the lot leaves, never by node S2 → the version applies at the next step.
#[test]
fn a_version_given_as_the_lot_leaves_applies_at_the_step_held() {
    const WRITTEN: u64 = 9;
    within(|| {
        let mut bench = Bench::new(&[false]);
        let beside = bench.other(0);
        let weight =
            |bench: &mut Bench| world_value(&bench.rig.home_lot(beside).world, TrialTrack::WEIGHT);
        let before = weight(&mut bench);
        assert_ne!(before, Some(SettingValue::Unsigned(WRITTEN)));
        let at = bench.steps(beside) + WATCHED;
        hold_for_replay(&bench.registry, beside, Some(TickIndex(at)));
        let mut facade = GivenAsTheLotLeaves {
            write: WriteOnce(Some(WRITTEN)),
            registry: Arc::clone(&bench.registry),
        };
        while facade.write.0.is_some() {
            bench.until_from(&mut facade, "the lots back", &mut |bench| {
                bench.rig.conductor.in_flight() == 0
            });
        }
        give_version(&bench.registry, false);
        bench.play(2 * WATCHED);
        assert_eq!(bench.steps(beside), at, "held");
        assert_eq!(weight(&mut bench), before, "not before its step");
        hold_for_replay(&bench.registry, beside, None);
        bench.play(1);
        assert!(bench.steps(beside) > at);
        assert_eq!(weight(&mut bench), Some(SettingValue::Unsigned(WRITTEN)));
    });
}

/// A move between two tracks that are not the main one, then between one of them and the main one:
/// both worlds change in one lot of service, and every track plays on with its own world.
#[test]
fn a_move_lends_both_worlds_and_gives_them_back() {
    within(|| {
        let mut bench = Bench::new(&[false, false]);
        let (first, second) = (bench.other(0), bench.other(1));
        let mark = bench.mark(first, 1);
        let call = bench.call_move(first, second);
        let result = moved(&bench.answered(call, 0));
        assert_eq!(result.count, 1);
        assert!(!bench.holds(first, mark), "it left the first world");
        let there = arrived(&result);
        assert!(bench.holds(second, there), "it entered the second");
        for track in [bench.main, first, second] {
            bench.plays_on(track);
        }
        // To the main track, whose world the lot carries already.
        let call = bench.call_move(second, bench.main);
        let result = moved(&bench.answered(call, 0));
        assert!(!bench.holds(second, there));
        assert!(bench.holds(bench.main, arrived(&result)));
        for track in [bench.main, first, second] {
            bench.plays_on(track);
        }
        let (wanted, holds, _) = bench.lends();
        assert_eq!((wanted, holds), (0, 2), "nothing is held any more");
    });
}

/// Moves that share worlds two by two, asked together: each finds both its worlds in one lot, in
/// their order, and all end.
#[test]
fn moves_that_share_worlds_all_end() {
    within(|| {
        let mut bench = Bench::new(&[false, false, false]);
        let tracks = [bench.other(0), bench.other(1), bench.other(2)];
        bench.mark(tracks[0], 1);
        let calls = [
            bench.call_move(tracks[0], tracks[1]),
            bench.call_move(tracks[1], tracks[2]),
            bench.call_move(tracks[2], bench.main),
        ];
        let answers = calls.map(|call| match bench.answer(call) {
            Some(answer) => answer,
            None => bench.answered(call, 0),
        });
        // The one mark went through every world.
        assert_eq!(answers.map(|answer| moved(&answer).count), [1, 1, 1]);
        assert_eq!(bench.lends().0, 0);
        bench.plays_on(tracks[1]);
    });
}

/// A paused track is home: it is lent without a wait, and stays paused.
#[test]
fn a_paused_track_is_lent_at_once() {
    within(|| {
        let mut bench = Bench::new(&[true]);
        let paused = bench.other(0);
        bench.mark(bench.main, 1);
        let call = bench.call_move(bench.main, paused);
        let result = moved(&bench.answered(call, 0));
        assert!(bench.holds(paused, arrived(&result)));
        assert_eq!(bench.steps(paused), 0, "it plays no step");
    });
}

/// Two tracks held, one of them out in a long step: the other loses that return and one lot of
/// service of the main track, no more, and plays the steps it owes afterwards.
#[test]
fn a_track_held_for_a_move_loses_at_most_its_bound() {
    within(|| {
        let mut bench = Bench::new(&[false, false]);
        let (home, out) = (bench.other(0), bench.other(1));
        bench.mark(home, 1);
        let gate = bench.keep_out(1);
        let call = bench.call_move(home, out);
        bench.until_wanted(2);
        let since = bench.now;
        let held = bench.lots(home);
        let main_steps = bench.steps(bench.main);
        let main_services = service_lots(&bench.rig, bench.main);
        bench.play_but(WATCHED, 1);
        assert_eq!(bench.lots(home), held, "no lot of it leaves while held");
        assert_eq!(
            bench.steps(bench.main),
            main_steps + WATCHED,
            "the main track plays on"
        );
        assert_eq!(
            service_lots(&bench.rig, bench.main),
            main_services,
            "a wait launches no lot of service"
        );
        assert!(bench.answer(call).is_none(), "the call waits");
        gate.closed.store(false, Ordering::Release);
        let answer = bench.answered_now(&mut NoServices, call);
        assert_eq!(moved(&answer).count, 1);
        assert_eq!(
            service_lots(&bench.rig, bench.main),
            main_services + 1,
            "one lot of service after the last return"
        );
        bench.until("the lots back", &mut |bench| {
            bench.rig.conductor.in_flight() == 0
        });
        let (_, _, longest) = bench.lends();
        assert_eq!(
            longest,
            bench.now.0 - since.0,
            "held from the ask to the loan"
        );
        bench.plays_on(home);
        assert_eq!(
            bench.steps(home),
            bench.steps(bench.main),
            "it played the steps it owed"
        );
    });
}

/// A track held whose mailbox fills meanwhile plays a step to empty it: the buffer that waits for
/// a place holds back the lot of service that carries the loan. Fault caught: the track held waits
/// for the loan, the loan for its mailbox, and nothing leaves any more.
#[test]
fn a_track_held_with_a_full_mailbox_empties_it() {
    /// More values than the mailbox has places.
    const WRITES: u64 = 5;
    within(|| {
        let settings = FrameSettings {
            settings_mailbox_slots: 2,
            ..FrameSettings::default()
        };
        let mut bench = Bench::with(&settings, &[false, false]);
        let (home, out) = (bench.other(0), bench.other(1));
        bench.mark(home, 1);
        let gate = bench.keep_out(1);
        let call = bench.call_move(home, out);
        bench.until_wanted(2);
        let held = bench.steps(home);
        for value in 1..=WRITES {
            let mut facade = WriteOnce(Some(value));
            bench.now = bench.now.saturating_add(NanoDuration(STEP_120));
            bench.until_from(&mut facade, "the value written", &mut |bench| {
                bench.rig.conductor.in_flight() <= 1
            });
        }
        assert!(
            bench.steps(home) > held,
            "its mailbox was full, and emptied"
        );
        assert!(bench.answer(call).is_none(), "the call waits");
        gate.closed.store(false, Ordering::Release);
        assert_eq!(moved(&bench.answered(call, 0)).count, 1);
        bench.play(A_FEW_STEPS);
        bench.plays_on(home);
    });
}

/// A track held plays what is due while the service of the main track waits after a failure, for the
/// loan waits with it. Fault caught: the track held plays nothing for as long as that service fails.
#[test]
fn a_track_held_plays_while_the_service_waits_after_a_failure() {
    within(|| {
        let mut bench = Bench::new(&[false, false]);
        let (home, out) = (bench.other(0), bench.other(1));
        bench.mark(home, 1);
        let gate = bench.keep_out(1);
        let call = bench.call_move(home, out);
        bench.until_wanted(2);
        bench.play_but(WATCHED, 1);
        let held = bench.steps(home);
        bench.fails.store(true, Ordering::Release);
        bench.rig.ask_service(bench.main);
        bench.play_but(1, 1);
        assert!(
            bench.rig.conductor.status().stage_failed[1] > 0,
            "the lot of service of the main track failed"
        );
        assert!(bench.steps(home) > held, "it plays what it owes");
        assert!(bench.answer(call).is_none(), "the call waits");
        bench.fails.store(false, Ordering::Release);
        gate.closed.store(false, Ordering::Release);
        assert_eq!(moved(&bench.answered(call, 0)).count, 1);
        bench.play(A_FEW_STEPS);
        bench.plays_on(home);
    });
}

/// Moves the budget cuts, each served by a loan of its own: between two loans the tracks held play
/// a step due. Fault caught: tracks held again at once, which play nothing while moves come.
#[test]
fn loans_in_a_row_leave_the_tracks_held_their_turn() {
    /// The moves asked together.
    const MOVES: u64 = 4;
    /// The marks they move: far more than the budget of one lot of service pays for.
    const MARKS: u64 = 8_000;
    within(|| {
        let mut bench = Bench::new(&[false, false]);
        let (first, second) = (bench.other(0), bench.other(1));
        bench.mark(first, MARKS);
        for rank in 0..MOVES {
            if rank % 2 == 0 {
                bench.call_move(first, second);
            } else {
                bench.call_move(second, first);
            }
        }
        // The calls served and the steps the first track played, after each cycle.
        let mut seen = Vec::new();
        bench.until("the moves served", &mut |bench| {
            bench.now = bench.now.saturating_add(NanoDuration(STEP_120));
            let served = bench.lends().1;
            seen.push((served, bench.steps(first)));
            served == MOVES
        });
        let after_the_first = seen.iter().find(|(served, _)| *served == 1);
        let before_the_last = seen.iter().rev().find(|(served, _)| *served < MOVES);
        let (Some((_, played)), Some((_, last))) = (after_the_first, before_the_last) else {
            panic!("the budget lets every move in one lot");
        };
        assert!(last > played, "no step between the loans: {played}, {last}");
    });
}

/// A track out at the pass that looks for it is never refused: it is lent as soon as it is back.
#[test]
fn a_track_not_home_is_lent_at_the_next_pass() {
    within(|| {
        let mut bench = Bench::new(&[false]);
        let out = bench.other(0);
        bench.mark(bench.main, 1);
        let gate = bench.keep_out(0);
        let call = bench.call_move(bench.main, out);
        bench.until_wanted(1);
        let services = service_lots(&bench.rig, bench.main);
        bench.play_but(WATCHED, 1);
        assert!(bench.answer(call).is_none(), "the call waits");
        gate.closed.store(false, Ordering::Release);
        let answer = bench.answered_now(&mut NoServices, call);
        assert_eq!(moved(&answer).count, 1);
        assert_eq!(service_lots(&bench.rig, bench.main), services + 1);
        // The steps it owes since its gate, then one after the other again.
        bench.play(A_FEW_STEPS);
        bench.plays_on(out);
        assert_eq!(bench.steps(out), bench.steps(bench.main), "it owes none");
    });
}

/// A track removed while it is held leaves; the call ends with « not found », and the other track
/// it held is let go.
#[test]
fn a_track_closed_while_held_is_let_go() {
    within(|| {
        let mut bench = Bench::new(&[false, false]);
        let (stays, leaves) = (bench.other(0), bench.other(1));
        let mark = bench.mark(stays, 1);
        let gate = bench.keep_out(1);
        let call = bench.call_move(stays, leaves);
        bench.until_wanted(2);
        let mut facade = RemoveOnce {
            asked: Some(leaves),
            removed: false,
        };
        bench.until_from(&mut facade, "the removal accepted", &mut |bench| {
            bench.rig.conductor.in_flight() <= 1
        });
        assert!(bench.answer(call).is_none(), "the track is still out");
        gate.closed.store(false, Ordering::Release);
        let answer = bench.answered_now(&mut facade, call);
        assert_eq!(code(&answer), "command.not_found");
        assert!(facade.removed, "the track left");
        bench.until("the lots back", &mut |bench| {
            bench.rig.conductor.in_flight() == 0
        });
        assert!(bench.holds(stays, mark), "nothing moved");
        bench.plays_on(stays);
        assert_eq!(bench.lends().0, 0);
    });
}

/// A track open for commands that this conductor does not play is never lent: the call ends with
/// its error, and waits for nothing.
#[test]
fn a_track_this_conductor_does_not_play_ends_the_move() {
    within(|| {
        let mut bench = Bench::new(&[]);
        let foreign = TrackId::from_raw(3);
        let limits = PlayLimits::from_values(
            t3dd_command::PlayValues::default(),
            t3dd_base::Rate::whole(120),
        );
        if let Err(error) = bench.registry.open_track(foreign, &limits) {
            panic!("the table opens: {error:?}");
        }
        let call = bench.call_move(bench.main, foreign);
        let answer = bench.answered(call, 0);
        assert_eq!(code(&answer), "command.unavailable");
        bench.plays_on(bench.main);
        assert_eq!(bench.lends().0, 0);
    });
}

/// The end of the global work at the stop of the host ends a call that waits for a world, a lot
/// still out: the stop never waits for a loan.
#[test]
fn the_stop_never_waits_for_a_loan() {
    within(|| {
        let mut bench = Bench::new(&[false]);
        let gate = bench.keep_out(0);
        let call = bench.call_move(bench.main, bench.other(0));
        bench.until_wanted(1);
        bench.until("the main track home", &mut |bench| {
            !bench.rig.conductor.in_flight_of(bench.main)
        });
        let limit = NanoDuration(u64::try_from(TEST_WAIT_LIMIT.as_nanos()).unwrap_or(u64::MAX));
        let until = bench.rig.scheduler.clock().now().saturating_add(limit);
        let mut answer = None;
        let ended = bench.rig.conductor.end_global_work(
            &bench.rig.scheduler,
            &bench.registry,
            until,
            false,
            &mut |_| {
                answer = answer
                    .take()
                    .or_else(|| bench.answers.take(&bench.registry, call));
                answer.is_some()
            },
        );
        gate.closed.store(false, Ordering::Release);
        if let Err(error) = ended {
            panic!("the end of the global work: {error}");
        }
        let Some(answer) = answer else {
            panic!("the stop leaves the call without an answer");
        };
        assert_eq!(code(&answer), "command.unavailable");
    });
}

/// Without a call that lends, no track is held and the cycles allocate nothing, the lots of
/// service of the main track among them.
#[test]
fn nothing_is_held_when_no_call_lends() {
    within(|| {
        let mut bench = Bench::new(&[false, false]);
        let round = |bench: &mut Bench| {
            for track in [bench.main, bench.other(0), bench.other(1)] {
                bench.rig.ask_service(track);
            }
            bench.play(1);
        };
        for _ in 0..A_FEW_STEPS {
            round(&mut bench);
        }
        let services = service_lots(&bench.rig, bench.main);
        let steps = bench.steps(bench.other(0));
        let allocated = allocations_of!(|| {
            for _ in 0..A_FEW_STEPS {
                round(&mut bench);
            }
        });
        assert_eq!(allocated, 0, "a cycle without a loan allocates");
        assert_eq!(service_lots(&bench.rig, bench.main), services + A_FEW_STEPS);
        assert_eq!(bench.steps(bench.other(0)), steps + A_FEW_STEPS);
        assert_eq!(bench.lends(), (0, 0, 0), "nothing was held");
    });
}

/// A loan allocates nothing on the conductor: the lists have their room, and the lots move in
/// their boxes.
#[test]
fn a_loan_allocates_nothing_on_the_conductor() {
    within(|| {
        let mut bench = Bench::new(&[false, false]);
        let (first, second) = (bench.other(0), bench.other(1));
        bench.mark(first, 1);
        let round = |bench: &mut Bench, from: TrackId, to: TrackId| {
            let served = bench.lends().1;
            let call = bench.call_move(from, to);
            let allocated = allocations_of!(|| bench.play(A_FEW_STEPS));
            assert_eq!(bench.lends().1, served + 1, "the loan was within the count");
            match bench.answer(call) {
                Some(answer) => assert_eq!(moved(&answer).count, 1),
                None => panic!("the move is answered"),
            }
            allocated
        };
        // The first round trip warms what a loan takes once.
        round(&mut bench, first, second);
        round(&mut bench, second, first);
        let allocated = round(&mut bench, first, second) + round(&mut bench, second, first);
        assert_eq!(allocated, 0, "a loan allocates");
    });
}

/// The world of a track of a running pair is not lent: the mark, set by hand here, refuses the
/// call, and the track plays on.
#[test]
fn a_paired_running_track_is_not_lent() {
    within(|| {
        let mut bench = Bench::new(&[false]);
        let paired = bench.other(0);
        let mark = bench.mark(paired, 1);
        bench.rig.home_lot(paired).world.set_pair_running(true);
        let call = bench.call_move(paired, bench.main);
        let answer = bench.answered(call, 0);
        assert_eq!(code(&answer), "world.pair_running");
        assert!(bench.holds(paired, mark), "nothing moved");
        bench.plays_on(paired);
        bench.rig.home_lot(paired).world.set_pair_running(false);
        let call = bench.call_move(paired, bench.main);
        assert_eq!(moved(&bench.answered(call, 0)).count, 1);
    });
}

/// A pair that plays lends neither of its worlds, and a loan refused leaves no track waiting: the
/// one held for it goes home while the other waits for its steps, and both play on. Paused, its
/// worlds are lent again. Fault caught: a pair whose worlds carry no mark, parted by a move.
#[cfg(feature = "paired-tracks")]
#[test]
fn a_pair_that_plays_lends_neither_world() {
    use t3dd_frame::pairing::{PairParts, PairSpec, TrackPair};
    within(|| {
        let mut bench = Bench::new(&[true, true]);
        let sides = [bench.other(0), bench.other(1)];
        let [authority, mirror] = sides;
        let spec = PairSpec {
            max_ticks: 4,
            queue_capacity: 16,
        };
        let parts = PairParts::new(&bench.registry, spec);
        let pair = TrackPair { authority, mirror };
        if let Err(error) = bench.rig.conductor.pair_tracks(pair, parts) {
            panic!("the pair forms: {error}");
        }
        let now = bench.now;
        for side in sides {
            bench.rig.sim_mut(side).resume(now);
        }
        bench.play(A_FEW_STEPS);
        for side in sides {
            let mark = bench.mark(side, 1);
            let call = bench.call_move(side, bench.main);
            assert_eq!(code(&bench.answered(call, 0)), "world.pair_running");
            assert!(bench.holds(side, mark), "nothing moved");
            let before = sides.map(|side| bench.steps(side));
            bench.play(A_FEW_STEPS);
            for (side, before) in sides.into_iter().zip(before) {
                assert!(bench.steps(side) > before, "{side} plays on");
            }
        }
        let now = bench.now;
        for side in sides {
            bench.rig.sim_mut(side).pause(now);
        }
        bench.play(1);
        let call = bench.call_move(authority, bench.main);
        assert_eq!(moved(&bench.answered(call, 0)).count, 1);
    });
}

/// What the tests hear of the entities created.
struct Heard {
    topics: Vec<TopicId>,
    sorter: EventSorter,
    after: u64,
}

impl Heard {
    /// Listens to the entities created in the worlds of `bench`.
    fn new(bench: &Bench) -> Self {
        match listen(&bench.registry, &[ENTITY_CREATED.name], SourceId::live(7)) {
            Ok((topics, sorter)) => Self {
                topics,
                sorter,
                after: 0,
            },
            Err(said) => panic!("{said}"),
        }
    }

    /// The entities each event said since the last look says created.
    fn counts(&mut self, bench: &Bench) -> Vec<u64> {
        bench.registry.sort_events(&mut self.sorter);
        let read = bench
            .registry
            .read_events(&self.topics, self.after, usize::MAX);
        self.after = read.last;
        read.events.iter().map(|event| event.payload[2]).collect()
    }
}

/// The entities the calls of one boundary create are said in one event, at that boundary; those of
/// a paused track at the end of its lot of service, a move into its world included; and nothing is
/// said again.
#[test]
fn structure_events_are_said_once_per_boundary_and_in_pause() {
    within(|| {
        let mut bench = Bench::new(&[false, true]);
        let (playing, paused) = (bench.other(0), bench.other(1));
        let mut heard = Heard::new(&bench);
        bench.play(WATCHED);
        heard.counts(&bench);
        let create = |bench: &mut Bench, track: TrackId, count: u32| {
            bench.call(
                Some(track),
                EntityCreateCommand::NAME,
                &format!(r#"{{"count":{count}}}"#),
            )
        };
        // Two calls of one boundary, one event; said by the very step that played them.
        create(&mut bench, playing, 3);
        create(&mut bench, playing, 4);
        bench.play(1);
        assert_eq!(heard.counts(&bench), [7]);
        bench.play(WATCHED);
        assert!(heard.counts(&bench).is_empty(), "nothing is said again");
        // A paused track plays no step: its lot of service says it.
        create(&mut bench, paused, 5);
        bench.play(WATCHED);
        assert_eq!(heard.counts(&bench), [5]);
        bench.rig.ask_service(paused);
        bench.play(WATCHED);
        assert!(heard.counts(&bench).is_empty(), "nothing is said again");
        // Moved into its world by node S2 of the main track.
        bench.mark(playing, 1);
        bench.play(1);
        assert_eq!(heard.counts(&bench), [1], "the mark itself");
        let call = bench.call_move(playing, paused);
        assert_eq!(moved(&bench.answered(call, 0)).count, 1);
        bench.play(WATCHED);
        assert_eq!(heard.counts(&bench), [1], "the entity that arrived");
        assert_eq!(bench.steps(paused), 0);
    });
}
