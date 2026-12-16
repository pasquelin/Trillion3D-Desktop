//! The control of a track alone (`docs/design/frame.md` amendment 14 points 121 to 127,
//! amendment 17 points 149 to 156): `frame.pause` cuts the lot at the step of its boundary and
//! answers at once; `frame.step` holds its answer, plays its steps at the time of the track and
//! answers from node 1 of a lot without a step once the track is paused again; a pause or a
//! resume stops it, its answer saying so; a second control is refused while one holds; a step
//! that plays no command reads nothing of the cell.

use std::sync::Arc;

use t3dd_base::test_support::allocations_of;
use t3dd_base::{HostSet, KnownModule, ModuleName, Nanos, TickIndex, TrackId};
use t3dd_command::test_support::KeptAnswers;
use t3dd_command::{CallRequest, CallSource, Envelope, InvocationId, Registry, Status};
use t3dd_ecs::system;
use t3dd_frame::commands::{
    FRAME_SET, FramePauseCommand, FrameResumeCommand, FrameStepCommand, PauseResult, ResumeResult,
    StepResult, control_codes,
};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::settings::FrameCommandSettings;
use t3dd_frame::step::{StepSystem, StepTemplate};
use t3dd_frame::track::TrackState;

use super::commands::commands_on;
use super::tally::{TALLY_READER, calls, tally_registry};
use super::trial::{add_track_in, idle};
use crate::l2_common::{Rig, STEP_120, within, world_of};

/// A system of no work that runs at each step: it keeps the track awake, so that its steps are
/// played.
#[system(module = "tally", always)]
pub(crate) fn awake() {}

/// The modules the registry of these tests knows.
static DIRECTORY: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("tally"),
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
    KnownModule {
        name: ModuleName("frame"),
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
];

/// Fixed (test): the steps of time a test plays at most for an answer to come back.
const STEPS_TO_ANSWER: u32 = 64;

/// Fixed (test): the workers of frame of the tests.
const WORKERS: u32 = 2;

/// A conductor of tracks whose boundaries play the commands `frame.*` and those of the tally,
/// on simulated time.
struct Bench {
    rig: Rig,
    registry: Arc<Registry>,
    source: CallSource,
    now: u64,
    answers: KeptAnswers,
}

impl Bench {
    fn new() -> Self {
        let rig = Rig::new(WORKERS, &FrameSettings::default());
        let now = rig.conductor.time().0;
        let registry = Arc::new(commands_on(None, DIRECTORY, &[&calls::SET, &FRAME_SET]));
        assert!(rig.wake_for_calls_of(&registry));
        Self {
            rig,
            registry,
            source: CallSource::interface(9),
            now,
            answers: KeptAnswers::default(),
        }
    }

    /// Adds a track `name` whose steps keep it awake, paused or not, its boundary opened.
    fn track(&mut self, name: &str, paused: bool) -> TrackId {
        let template =
            StepTemplate::ordinary().with_commands(Arc::clone(&self.registry), TALLY_READER);
        let service = idle(&self.rig);
        let world = world_of(&tally_registry(), &t3dd_ecs::test_support::test_rules());
        let (track, _) = add_track_in(
            &mut self.rig,
            name,
            template,
            &[StepSystem::core(&AWAKE)],
            paused,
            service,
            world,
        );
        if let Err(error) = self.rig.conductor.open_boundary(track) {
            panic!("the boundary opens: {error}");
        }
        track
    }

    /// Plays what is due at the next step of time.
    fn step(&mut self) {
        self.rig.settle(Nanos(self.now));
        self.now += STEP_120;
    }

    /// Calls `name` with `args` on `track`: queued for its next boundary.
    fn call(&mut self, track: TrackId, name: &str, args: &str) -> InvocationId {
        let request = CallRequest {
            track: Some(track),
            ..CallRequest::json(name, args)
        };
        t3dd_command::test_support::queued(self.registry.call(&mut self.source, request))
    }

    /// Plays the steps of time until the first answer to `invocation` comes back.
    fn first_answer(&mut self, invocation: InvocationId) -> Box<Envelope> {
        for _ in 0..STEPS_TO_ANSWER {
            self.step();
            if let Some(answer) = self.answers.take(&self.registry, invocation) {
                return answer;
            }
        }
        panic!("no answer to {invocation} in {STEPS_TO_ANSWER} steps");
    }

    /// Plays the steps of time until the final answer to `invocation` comes back, its `pending`
    /// answers passed.
    fn final_answer(&mut self, invocation: InvocationId) -> Box<Envelope> {
        for _ in 0..STEPS_TO_ANSWER {
            self.step();
            if let Some(answer) = self.answers.take_final(&self.registry, invocation) {
                return answer;
            }
        }
        panic!("no final answer to {invocation} in {STEPS_TO_ANSWER} steps");
    }

    /// The state of `track`.
    fn state(&self, track: TrackId) -> TrackState {
        match self.rig.conductor.tracks().get(track) {
            Some(sim) => sim.state,
            None => panic!("no track {track}"),
        }
    }

    /// The steps `track` played.
    fn steps(&self, track: TrackId) -> u64 {
        self.rig.conductor.track_steps(track).unwrap_or_default()
    }
}

/// The result of `answer`, of type `T`.
fn result_of<T: t3dd_reflect::Reflect + Clone>(answer: &Envelope) -> T {
    match answer.result_as::<T>() {
        Some(result) => result.clone(),
        None => panic!("no result of its type in {answer:?}"),
    }
}

/// The step a pause answered.
fn paused_at(answer: &Envelope) -> u64 {
    result_of::<PauseResult>(answer).paused_at
}

#[test]
fn pause_cuts_the_lot_at_its_step() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.pause", false);
        for _ in 0..4 {
            bench.step();
        }
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let answer = bench.first_answer(pause);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let at = paused_at(&answer);
        // Paused at the step of the boundary that played the call: it played up to the one
        // before, and never opened it.
        assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(at) });
        assert_eq!(bench.steps(track), at);
        for _ in 0..8 {
            bench.step();
        }
        assert_eq!(bench.steps(track), at, "a paused track plays no step");
        // Paused already: nothing changes, the step said.
        let again = bench.call(track, FramePauseCommand::NAME, "{}");
        let answer = bench.first_answer(again);
        assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
        assert_eq!(paused_at(&answer), at);
    });
}

#[test]
fn resume_plays_again_from_the_pause() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.resume", true);
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
        let answer = bench.first_answer(resume);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(result_of::<ResumeResult>(&answer).resumed_at, 0);
        for _ in 0..4 {
            bench.step();
        }
        assert_eq!(bench.state(track), TrackState::Awake);
        assert!(bench.steps(track) > 0, "the track plays again");
        // A track that plays: nothing changes.
        let again = bench.call(track, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.first_answer(again).status, Status::Unchanged);
    });
}

#[test]
fn step_answers_after_its_steps() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.step", true);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":3}"#);
        let first = bench.first_answer(step);
        assert_eq!(first.status, Status::Pending, "{first:?}");
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(
            result_of::<StepResult>(&answer),
            StepResult {
                steps_played: 3,
                last_tick: Some(2),
                cut_short: false,
            }
        );
        assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(3) });
        assert_eq!(bench.steps(track), 3);
        for _ in 0..8 {
            bench.step();
        }
        assert_eq!(bench.steps(track), 3, "paused again after its steps");
    });
}

#[test]
fn pause_ends_a_step_short() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.step_paused", true);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        for _ in 0..4 {
            bench.step();
        }
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let paused = bench.first_answer(pause);
        assert_eq!(paused.status, Status::Done, "{paused:?}");
        let at = paused_at(&paused);
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(
            result_of::<StepResult>(&answer),
            StepResult {
                steps_played: at,
                last_tick: at.checked_sub(1),
                cut_short: true,
            }
        );
        assert_eq!(bench.state(track), TrackState::Paused { at: TickIndex(at) });
    });
}

#[test]
fn resume_ends_a_step_short() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.step_resumed", true);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        for _ in 0..4 {
            bench.step();
        }
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.first_answer(resume).status, Status::Done);
        let answer = bench.final_answer(step);
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let ended = result_of::<StepResult>(&answer);
        assert!(ended.cut_short, "{ended:?}");
        assert!(ended.steps_played < 1000, "{ended:?}");
        let before = bench.steps(track);
        for _ in 0..4 {
            bench.step();
        }
        assert_eq!(bench.state(track), TrackState::Awake);
        assert!(bench.steps(track) > before, "the track plays on");
    });
}

#[test]
fn second_control_is_refused_while_one_holds() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.second", true);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        assert_eq!(bench.first_answer(step).status, Status::Pending);
        bench.step();
        let second = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1}"#);
        let refused = bench.first_answer(second);
        assert_eq!(refused.status, Status::Failed, "{refused:?}");
        assert_eq!(
            refused.error_code(),
            Some(control_codes::CONTROL_IN_PROGRESS)
        );
        // Stopped by a pause, the first answers once.
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        assert_eq!(bench.first_answer(pause).status, Status::Done);
        assert_eq!(bench.final_answer(step).status, Status::Done);
    });
}

#[test]
fn step_on_a_track_that_plays_is_refused() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.not_paused", false);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1}"#);
        let refused = bench.first_answer(step);
        assert_eq!(refused.status, Status::Failed, "{refused:?}");
        assert_eq!(refused.error_code(), Some(control_codes::NOT_PAUSED));
        // Past `frame.command.step_max`: refused at the boundary, before anything else, the
        // field said.
        let most = FrameCommandSettings::default().step_max + 1;
        let many = bench.call(
            track,
            FrameStepCommand::NAME,
            &format!(r#"{{"steps":{most}}}"#),
        );
        let refused = bench.first_answer(many);
        assert_eq!(
            refused.error_code(),
            Some(t3dd_command::codes::INVALID_ARGUMENTS),
            "{refused:?}"
        );
        assert_eq!(bench.state(track), TrackState::Awake);
    });
}

/// Fixed (test): the steps played before the steps counted, so that every reserve is made.
const WARM_STEPS: u32 = 32;

/// Fixed (test): the steps counted without a call (`frame-L6b`: a thousand).
const QUIET_STEPS: u32 = 1000;

#[test]
fn control_costs_nothing_without_a_call() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.quiet", false);
        for _ in 0..WARM_STEPS {
            bench.step();
        }
        let before = bench.rig.home_lot(track).control.reads();
        let steps = bench.steps(track);
        let counted = allocations_of!(|| {
            for _ in 0..QUIET_STEPS {
                bench.step();
            }
        });
        let after = bench.rig.home_lot(track).control.reads();
        assert!(bench.steps(track) >= steps + u64::from(QUIET_STEPS) / 2);
        // Node 1 never tested the order nor read the ends; the conductor never read the cell of
        // a lot that ran its steps out.
        assert_eq!(after, before, "the cell read without a call");
        assert_eq!(counted, 0, "the conductor allocated without a call");
    });
}
