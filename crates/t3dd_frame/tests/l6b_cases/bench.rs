//! The bench of the tests of control: a conductor of tracks whose boundaries play the commands
//! `frame.*` and those of the tally, on simulated time, and the calls and answers of a test.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::{ErrorCode, ErrorMessage, HostSet, KnownModule, ModuleName, Nanos, TrackId};
use t3dd_collections::InlineVec;
use t3dd_command::test_support::KeptAnswers;
use t3dd_command::{CallRequest, CallSource, Envelope, InvocationId, Registry, Status};
use t3dd_ecs::{AuthorityCheck, EcsError, World, WorldId, system};
use t3dd_frame::commands::{
    FRAME_SET, FrameHistoryReadCommand, FrameTrackDescribeCommand, HistoryPage, PauseResult,
    StatusBoard, TrackEntry,
};
use t3dd_frame::conductor::{FrameSettings, ServiceBundle, ServiceDemand, ServiceSource, TrackLot};
use t3dd_frame::service::{
    CompiledTrackGraphs, ServiceGraph, ServicePlace, ServiceTemplate, ServiceVariant,
};
use t3dd_frame::step::{StepSystem, StepTarget, StepTemplate};
use t3dd_frame::track::{GroupCheck, GroupId, TrackGroup, TrackState};
use t3dd_tasks::test_support::{exclusive_node, exclusive_task};
use t3dd_tasks::{AttachedRole, BoundGraph, CoreOccupancy, GraphSpec, Scheduler};

use super::commands::commands_on;
use super::holder::holds;
use super::tally::{TALLY_READER, Tally, calls, tally_registry};
use super::trial::{add_track_in, idle, service_graph};
use crate::l2_common::{Rig, STEP_120, graph_of, main_graph, world_of};

/// A system of no work that runs at each step: it keeps the track awake, so that its steps are
/// played.
#[system(module = "tally", always)]
pub(crate) fn awake() {}

/// The worlds whose `tally.breaker` fails its next step, once each.
static BREAK: Mutex<Vec<WorldId>> = Mutex::new(Vec::new());

/// Fails the step it runs in, once, in a world `BREAK` names.
#[system(module = "tally", exclusive)]
pub(crate) fn breaker(world: &mut World) -> Result<(), EcsError> {
    let mut breaks = BREAK.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(at) = breaks.iter().position(|&id| id == world.id()) {
        breaks.swap_remove(at);
        return Err(EcsError::Full);
    }
    Ok(())
}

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

/// What the lots of service of the tracks `Service::Held` of a bench do: its own, since the tests
/// run beside each other.
#[derive(Default)]
pub(super) struct ServiceGate {
    /// While set, they wait.
    pub(super) held: AtomicBool,
    /// Once set, the next one fails.
    pub(super) fails: AtomicBool,
}

/// What graph of service a track of the bench has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Service {
    /// The graph of service of the tests, which does nothing.
    Idle,
    /// The graph of the template, with node S0: the first track of a checked group.
    Checked,
    /// The graph of the template, without node S0.
    Plain,
    /// A graph of service that waits while the `ServiceGate` of the bench holds it.
    Held,
    /// A graph of service whose lots fail.
    Failing,
    /// The graph of the template, whose lot that brings graphs of a mode of authority hands back a
    /// graph of steps the scheduler refuses for good: its node runs on a thread gone.
    Unplaced,
}

/// A conductor of tracks whose boundaries play the commands `frame.*`, those of the tally and
/// the one that holds its answer, on simulated time.
pub(super) struct Bench {
    pub(super) rig: Rig,
    pub(super) gate: Arc<ServiceGate>,
    registry: Arc<Registry>,
    source: CallSource,
    now: u64,
    answers: KeptAnswers,
    /// The registry the board of the state is published with, for `frame.track.describe`.
    pub(super) status: Arc<Registry>,
}

impl Bench {
    pub(super) fn new() -> Self {
        Self::with_workers(WORKERS)
    }

    /// A bench of `workers` workers of frame: one runs the lots of a cycle in the order they
    /// leave, and their returns come in that order.
    pub(super) fn with_workers(workers: u32) -> Self {
        Self::with(workers, &FrameSettings::default())
    }

    /// A bench of `workers` workers whose conductor runs at `settings`.
    pub(super) fn with(workers: u32, settings: &FrameSettings) -> Self {
        let mut rig = Rig::new(workers, settings);
        let (mut board, reader) = StatusBoard::new();
        let status = Arc::new(
            t3dd_command::test_support::test_registry(&[&FRAME_SET], vec![Box::new(reader)])
                .unwrap_or_else(|said| panic!("{said}")),
        );
        board.with_topics(Arc::clone(&status));
        rig.conductor.set_status_board(Some(Box::new(board)));
        let now = rig.conductor.time().0;
        let registry = Arc::new(commands_on(
            None,
            DIRECTORY,
            &[&calls::SET, &FRAME_SET, &holds::SET],
        ));
        assert!(rig.wake_for_calls_of(&registry));
        Self {
            rig,
            gate: Arc::default(),
            registry,
            source: CallSource::interface(9),
            now,
            answers: KeptAnswers::default(),
            status,
        }
    }

    /// Adds a track `name` whose steps keep it awake, paused or not, its boundary opened.
    pub(super) fn track(&mut self, name: &str, paused: bool) -> TrackId {
        self.track_served(name, paused, Service::Idle)
    }

    /// Adds a track `name` as `track` does, with the graph of service `service`.
    pub(super) fn track_served(&mut self, name: &str, paused: bool, service: Service) -> TrackId {
        self.track_of(name, paused, service, &[StepSystem::core(&AWAKE)])
            .0
    }

    /// Adds a track `name` as `track` does, whose step fails once its world is named to
    /// `break_next`: its track and its world.
    pub(super) fn track_breaking(&mut self, name: &str, paused: bool) -> (TrackId, WorldId) {
        let systems = [StepSystem::core(&AWAKE), StepSystem::core(&BREAKER)];
        self.track_of(name, paused, Service::Idle, &systems)
    }

    /// Adds a track `name` as `track` does, of `systems` alone: a track that may sleep.
    pub(super) fn track_with(
        &mut self,
        name: &str,
        paused: bool,
        systems: &[StepSystem],
    ) -> TrackId {
        self.track_of(name, paused, Service::Idle, systems).0
    }

    /// Adds a track `name`, of `systems`, with the graph of service `service`.
    pub(super) fn track_of(
        &mut self,
        name: &str,
        paused: bool,
        service: Service,
        systems: &[StepSystem],
    ) -> (TrackId, WorldId) {
        let template =
            StepTemplate::ordinary().with_commands(Arc::clone(&self.registry), TALLY_READER);
        let service: ServiceGraph = match service {
            Service::Idle => idle(&self.rig),
            Service::Checked => service_graph(
                &self.rig,
                ServiceTemplate::track().with_variant(ServiceVariant::CheckedGroup),
            ),
            Service::Plain => service_graph(&self.rig, ServiceTemplate::track()),
            Service::Failing => main_graph(graph_of(
                &self.rig.scheduler,
                "test.failing_service",
                |_, _| {
                    Err(t3dd_tasks::TaskFault {
                        code: t3dd_frame::track::codes::GROUP_INVALID,
                    })
                },
            )),
            Service::Unplaced => {
                let unplaced = Mutex::new(Some(unplaced(&self.rig.scheduler)));
                let node = exclusive_task(move |_, input| {
                    if let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>()
                        && let Some(bundle) = lot.service.bundle.as_mut()
                        && bundle.graphs.take().is_some()
                    {
                        lot.service.next_step_graph = unplaced
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .take();
                    }
                    Ok(t3dd_tasks::ExclusiveOutcome::Continue)
                });
                service_graph(
                    &self.rig,
                    ServiceTemplate::track().with_node(
                        ServicePlace::AfterTrim,
                        "test.hands_unplaced",
                        ModuleName("tally"),
                        node,
                    ),
                )
            }
            Service::Held => {
                let gate = Arc::clone(&self.gate);
                main_graph(graph_of(
                    &self.rig.scheduler,
                    "test.held_service",
                    move |_, _| {
                        t3dd_base::test_support::held_while(&gate.held);
                        if gate.fails.swap(false, Ordering::AcqRel) {
                            return Err(t3dd_tasks::TaskFault {
                                code: t3dd_frame::track::codes::GROUP_INVALID,
                            });
                        }
                        Ok(t3dd_tasks::ExclusiveOutcome::Finish)
                    },
                ))
            }
        };
        let mut world = world_of(&tally_registry(), &t3dd_ecs::test_support::test_rules());
        // The tally a system of the tests may write.
        if let Err(error) = world.insert_resource(Tally::default()) {
            panic!("the tally: {error}");
        }
        let (track, world) = add_track_in(
            &mut self.rig,
            name,
            template,
            systems,
            paused,
            service,
            world,
        );
        if let Err(error) = self.rig.conductor.open_boundary(track) {
            panic!("the boundary opens: {error}");
        }
        (track, world)
    }

    /// The next step of the track of `world` fails, once.
    pub(super) fn break_next(world: WorldId) {
        BREAK
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(world);
    }

    /// Plays the steps of time until the final answer to `invocation` comes back, `steps` at
    /// most.
    pub(super) fn final_answer_within(
        &mut self,
        invocation: InvocationId,
        steps: u32,
    ) -> Box<Envelope> {
        for _ in 0..steps {
            self.step();
            if let Some(answer) = self.answers.take_final(&self.registry, invocation) {
                return answer;
            }
        }
        panic!("no final answer to {invocation} in {steps} steps");
    }

    /// Groups `tracks`, with `check` before they resume.
    pub(super) fn group(
        &mut self,
        tracks: &[TrackId],
        check: Option<Box<dyn GroupCheck>>,
    ) -> GroupId {
        let Some(tracks) = InlineVec::from_slice(tracks) else {
            panic!("a group of at most two tracks");
        };
        match self.rig.conductor.form_group(TrackGroup { tracks, check }) {
            Ok(group) => group,
            Err(error) => panic!("the group forms: {error}"),
        }
    }

    /// Plays what is due at the next step of time.
    pub(super) fn step(&mut self) {
        self.rig.settle(Nanos(self.now));
        self.now += STEP_120;
    }

    /// Plays what is due at the next step of time, the facade handing `track`, whose graph of
    /// service is `Service::Unplaced`, the graphs of another mode of authority: its slot of steps
    /// is emptied, then the new graph refused.
    pub(super) fn refuse_steps(&mut self, track: TrackId) {
        let target = StepTarget::of(&self.rig.home_lot(track).world);
        let step = StepTemplate::ordinary()
            .assemble(&target, &[])
            .and_then(|graph| graph.compile(&self.rig.scheduler, None))
            .unwrap_or_else(|error| panic!("the step compiles: {error}"));
        let mut facade = ModeOnce {
            track,
            graphs: Some(Box::new(CompiledTrackGraphs {
                step: Some(step),
                service: None,
                authority: Some(AuthorityCheck::Remote),
            })),
        };
        self.rig.settle_with(&mut facade, Nanos(self.now));
        self.now += STEP_120;
        assert!(facade.graphs.is_none(), "a lot of service took the graphs");
    }

    /// Plays one cycle at the time of the bench, without waiting for the lots out: what a test
    /// that holds a lot out drives by hand, cycle by cycle.
    pub(super) fn cycle(&mut self) {
        let _ = self.rig.cycle(Nanos(self.now));
    }

    /// Moves the time on by `steps` steps without playing them: the next cycle finds them all
    /// due at once.
    pub(super) fn leap(&mut self, steps: u64) {
        self.now += STEP_120 * steps;
    }

    /// Plays `steps` steps of time.
    pub(super) fn steps_of_time(&mut self, steps: u32) {
        for _ in 0..steps {
            self.step();
        }
    }

    /// Calls `name` with `args` on `track`: queued for its next boundary.
    pub(super) fn call(&mut self, track: TrackId, name: &str, args: &str) -> InvocationId {
        let request = CallRequest {
            track: Some(track),
            ..CallRequest::json(name, args)
        };
        t3dd_command::test_support::queued(self.registry.call(&mut self.source, request))
    }

    /// Plays the steps of time until the first answer to `invocation` comes back.
    pub(super) fn first_answer(&mut self, invocation: InvocationId) -> Box<Envelope> {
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
    pub(super) fn final_answer(&mut self, invocation: InvocationId) -> Box<Envelope> {
        for _ in 0..STEPS_TO_ANSWER {
            self.step();
            if let Some(answer) = self.answers.take_final(&self.registry, invocation) {
                return answer;
            }
        }
        panic!("no final answer to {invocation} in {STEPS_TO_ANSWER} steps");
    }

    /// Whether an answer to `invocation`, final or not, came back since the last look, without
    /// playing a step.
    pub(super) fn answered(&mut self, invocation: InvocationId) -> bool {
        self.answers.take(&self.registry, invocation).is_some()
    }

    /// The state of `track`.
    pub(super) fn state(&self, track: TrackId) -> TrackState {
        match self.rig.conductor.tracks().get(track) {
            Some(sim) => sim.state,
            None => panic!("no track {track}"),
        }
    }

    /// What `frame.track.describe` says of `track`, as the last cycle left it.
    pub(super) fn describe(&self, track: TrackId) -> TrackEntry {
        t3dd_command::test_support::result_at_once(
            &self.status,
            FrameTrackDescribeCommand::NAME,
            &format!(r#"{{"track":"{}"}}"#, track.to_raw()),
        )
    }

    /// What `frame.history.read` answers to `args`, or why it refused.
    pub(super) fn history(&self, args: &str) -> Result<HistoryPage, String> {
        t3dd_command::test_support::result_now(&self.status, FrameHistoryReadCommand::NAME, args)
    }

    /// The steps `track` played.
    pub(super) fn steps(&self, track: TrackId) -> u64 {
        self.rig.conductor.track_steps(track).unwrap_or_default()
    }
}

/// A facade that hands its graphs to the next lot of service of `track`, once.
struct ModeOnce {
    track: TrackId,
    graphs: Option<Box<CompiledTrackGraphs>>,
}

impl ServiceSource for ModeOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if self.track == track && self.graphs.is_some() {
            ServiceDemand::GRAPHS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        if self.track == track {
            bundle.graphs = self.graphs.take();
        }
        bundle
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}
}

/// A graph whose node runs on an attached thread gone: the scheduler refuses to install it.
fn unplaced(scheduler: &Scheduler) -> BoundGraph {
    let gone = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                scheduler
                    .attach_current_thread(
                        AttachedRole::Participant("test.gone"),
                        CoreOccupancy::Sleeping,
                    )
                    .ok()
                    .and_then(|attached| attached.id())
            })
            .join()
            .ok()
            .flatten()
    });
    let mut node = exclusive_node("test.unplaced", ModuleName("tally"), |_, _| {
        Ok(t3dd_tasks::ExclusiveOutcome::Finish)
    });
    assert!(gone.is_some(), "an attached thread had a place");
    node.affinity = gone;
    t3dd_tasks::test_support::bound(scheduler, GraphSpec::new("test.unplaced", vec![node]))
}

/// The detail `name` of the error of `answer`, built by node 1 (`frame.md` amendment 69 point
/// 14 (c)) or encoded; none when the error does not give it.
pub(super) fn detail(answer: &Envelope, name: &str) -> Option<String> {
    let error = &answer.error.as_ref()?.0;
    match &error.message {
        ErrorMessage::Built(built) => built
            .details
            .iter()
            .find(|(named, _)| *named == name)
            .map(|(_, value)| value.to_string()),
        ErrorMessage::Encoded { template, args } => {
            // Written as the message writes it, never as its debug form.
            template.names.iter().position(|named| *named == name)?;
            let mut said = String::new();
            t3dd_base::write_formatted(
                &format!("{{{name}}}"),
                template.names,
                args.view(),
                &t3dd_base::NoNames,
                &mut said,
            )
            .ok()?;
            Some(said)
        }
    }
}

/// Checks that `answer` failed with the error `code`.
#[track_caller]
pub(super) fn assert_failed(answer: &Envelope, code: ErrorCode) {
    assert_eq!(answer.status, Status::Failed, "{answer:?}");
    assert_eq!(answer.error_code(), Some(code));
}

/// The result of `answer`, of type `T`.
pub(super) fn result_of<T: t3dd_reflect::Reflect + Clone>(answer: &Envelope) -> T {
    match answer.result_as::<T>() {
        Some(result) => result.clone(),
        None => panic!("no result of its type in {answer:?}"),
    }
}

/// The step a pause answered.
pub(super) fn paused_at(answer: &Envelope) -> u64 {
    result_of::<PauseResult>(answer).paused_at
}
