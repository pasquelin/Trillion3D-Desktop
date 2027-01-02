//! The bench of the tests of control: a conductor of tracks whose boundaries play the commands
//! `frame.*` and those of the tally, on simulated time, and the calls and answers of a test.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::{
    ErrorCode, ErrorMessage, HostSet, KnownModule, ModuleName, Nanos, TickIndex, TrackId,
};
use t3dd_collections::InlineVec;
use t3dd_command::test_support::KeptAnswers;
use t3dd_command::{
    CallRequest, CallSource, DateTarget, Envelope, Grants, InvocationId, NoArgs, Registry, Script,
    ScriptRun, Status,
};
use t3dd_ecs::{AuthorityCheck, DeferredWriter, EcsError, World, WorldId, system};
use t3dd_frame::commands::{
    FRAME_SET, FrameHistoryReadCommand, FramePauseCommand, FrameTrackDescribeCommand, HistoryPage,
    PauseResult, StatusBoard, TrackEntry,
};
use t3dd_frame::conductor::{
    ConductorDrive, CycleReport, FrameSettings, ServiceBundle, ServiceDemand, ServiceSource,
    TrackLot,
};
use t3dd_frame::service::{
    CompiledTrackGraphs, ServiceGraph, ServicePlace, ServiceTemplate, ServiceVariant,
};
use t3dd_frame::step::{
    BoundarySettingsReader, SideNodes, StepSystem, StepTarget, StepTemplate, StepVariant,
};
use t3dd_frame::track::{GroupCheck, GroupId, TrackGroup, TrackState};
use t3dd_settings::PublishTarget;
use t3dd_tasks::test_support::{exclusive_node, exclusive_task};
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, GraphSpec, NodeSpec, Scheduler, SchedulerConfig,
};

use super::commands::commands_on;
use super::holder::holds;
use super::tally::{Tally, UNLIMITED_READER, calls, tally_registry};
use super::trial::{add_track_in, idle, service_graph};
use crate::l2_common::settings::TrialSettings;
use crate::l2_common::{Rig, STEP_120, graph_of, main_graph, world_of};

/// A system of no work that runs at each step: it keeps the track awake, so that its steps are
/// played.
#[system(module = "tally", always)]
pub(crate) fn awake() {}

/// Sends `frame.pause` to its track at each step, as the menu of a game does: a call that holds no
/// answer.
#[system(module = "tally", always)]
pub(crate) fn pauser(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.send::<FramePauseCommand>(NoArgs::default());
    Ok(())
}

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
pub(super) static DIRECTORY: &[KnownModule] = &[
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

/// Fixed (test): the number of the replay of a bench, never 0.
const REPLAY_RUN: u32 = 1;

/// Fixed (test): the steps of time a replay of a few lines is given.
pub(super) const REPLAY_STEPS: u32 = 64;

/// The script of `lines`: the track of each call, its name, its arguments, its step.
pub(super) fn script_of(lines: &[(u16, &str, &str, u64)]) -> String {
    let mut script = String::from(
        r#"{"format":"t3dd.script.v1","api_level":0,"catalog":"","modules":[],"seed":"000000000000002a","next":0}"#,
    );
    for (track, name, args, tick) in lines {
        script.push_str(&format!(
            "\n{{\"call\":\"{name}\",\"args\":{args},\"track\":{track},\"tick\":{tick}}}"
        ));
    }
    script
}

/// Fixed (test): the workers of frame of the tests.
pub(super) const WORKERS: u32 = 2;

/// What the lots of service of the tracks `Service::Held` of a bench do: its own, since the tests
/// run beside each other.
#[derive(Default)]
pub(super) struct ServiceGate {
    /// While set, they wait.
    pub(super) held: AtomicBool,
    /// Once set, the next one fails.
    pub(super) fails: AtomicBool,
    /// While set, the lots of service of the tracks `Service::Breaking` fail before node S6.
    pub(super) breaks: AtomicBool,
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
    /// The graph of the template, whose lots fail before node S6 while the `ServiceGate` of the
    /// bench breaks them.
    Breaking,
    /// A graph of service whose lots fail.
    Failing,
    /// The graph of the template, whose first lot that brings graphs of a mode of authority hands
    /// back a graph of steps the scheduler refuses for good: its node runs on a thread gone. The
    /// graphs brought after it are bound as they are.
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
    /// What reads the budget of the boundaries of the tracks added: without a limit of time, so
    /// that the calls a test queues before a boundary are all applied at it, however slow the
    /// machine. A test of the budget gives its own.
    pub(super) reader: BoundarySettingsReader,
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
        let sets = [&calls::SET, &FRAME_SET, &holds::SET];
        Self::played_by(workers, settings, commands_on(None, DIRECTORY, &sets))
    }

    /// The bench of `with`, whose boundaries play the commands of `registry`.
    pub(super) fn played_by(workers: u32, settings: &FrameSettings, registry: Registry) -> Self {
        // Without a worker of the frame, none of the service either, which would play its tasks.
        let config = SchedulerConfig::for_tests(workers, workers.min(1));
        let mut rig = Rig::with(&config, settings, ConductorDrive::Owned);
        let (mut board, reader) = StatusBoard::new();
        let status = Arc::new(
            t3dd_command::test_support::test_registry(&[&FRAME_SET], vec![Box::new(reader)])
                .unwrap_or_else(|said| panic!("{said}")),
        );
        board.with_topics(Arc::clone(&status));
        rig.conductor.set_status_board(Some(Box::new(board)));
        let now = rig.conductor.time().0;
        let registry = Arc::new(registry);
        assert!(rig.wake_for_calls_of(&registry));
        Self {
            rig,
            gate: Arc::default(),
            registry,
            source: t3dd_command::test_support::interface_person_numbered(9),
            now,
            answers: KeptAnswers::default(),
            status,
            reader: UNLIMITED_READER,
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
        let mut world = world_of(&tally_registry(), &t3dd_ecs::test_support::test_rules());
        // The tally a system of the tests may write.
        if let Err(error) = world.insert_resource(Tally::default()) {
            panic!("the tally: {error}");
        }
        self.track_in(name, paused, service, systems, world)
    }

    /// Adds a track `name` as `track_of` does, of the world `world`.
    pub(super) fn track_in(
        &mut self,
        name: &str,
        paused: bool,
        service: Service,
        systems: &[StepSystem],
        world: World,
    ) -> (TrackId, WorldId) {
        let template =
            StepTemplate::ordinary().with_commands(Arc::clone(&self.registry), self.reader);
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
            Service::Breaking => {
                let gate = Arc::clone(&self.gate);
                let node = exclusive_task(move |_, _| {
                    if gate.breaks.load(Ordering::Acquire) {
                        return Err(t3dd_tasks::TaskFault {
                            code: t3dd_frame::track::codes::GROUP_INVALID,
                        });
                    }
                    Ok(t3dd_tasks::ExclusiveOutcome::Continue)
                });
                service_graph(
                    &self.rig,
                    ServiceTemplate::track().with_node(
                        ServicePlace::BeforeTrim(0),
                        "test.breaks",
                        ModuleName("tally"),
                        node,
                    ),
                )
            }
            Service::Unplaced => {
                let unplaced = Mutex::new(Some(unplaced(&self.rig.scheduler)));
                let node = exclusive_task(move |_, input| {
                    if let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>()
                        && let Some(bundle) = lot.service.bundle.as_mut()
                        && bundle.graphs.is_some()
                        && let Some(refused) = unplaced
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .take()
                    {
                        bundle.graphs = None;
                        lot.service.next_step_graph = Some(refused);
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
            if let Some(answer) = self.final_answer_at_step(invocation) {
                return answer;
            }
        }
        panic!("no final answer to {invocation} in {steps} steps");
    }

    /// Plays a step of time: the final answer to `invocation`, if it came back.
    pub(super) fn final_answer_at_step(
        &mut self,
        invocation: InvocationId,
    ) -> Option<Box<Envelope>> {
        self.step();
        self.answers.take_final(&self.registry, invocation)
    }

    /// Replays `script` on the main track as `script.run` does, at most `steps` steps of time.
    /// The replay, over or not.
    pub(super) fn replay(&mut self, script: &str, steps: u32) -> ScriptRun {
        let mut run = Self::replay_of(script);
        self.replay_on(&mut run, steps);
        run
    }

    /// The replay of `script`, nothing of it given yet.
    pub(super) fn replay_of(script: &str) -> ScriptRun {
        let script = Script::parse(script).unwrap_or_else(|said| panic!("the script: {said}"));
        ScriptRun::new(script, REPLAY_RUN, Grants::interface().grant_all(), true)
    }

    /// Goes on with `run` until its end, at most `steps` steps of time.
    pub(super) fn replay_on(&mut self, run: &mut ScriptRun, steps: u32) {
        for _ in 0..steps {
            self.replay_lines(run);
            if run.is_done() {
                break;
            }
            self.step();
        }
        run.end(&self.registry);
    }

    /// The answers that came handed to `run`, then its lines due given, at the step it reads
    /// (`ScriptRun::step_now`).
    pub(super) fn replay_lines(&mut self, run: &mut ScriptRun) {
        while let Some(answer) = self.registry.take_outbound() {
            run.collect(&self.registry, &answer);
        }
        let now = run.step_now(&self.registry);
        run.at_step(now);
        let _checkpoint = run.submit_due(&self.registry, now);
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

    /// Plays what is due at the next step of time, the facade handing `track` the graphs of another
    /// mode of authority: its slot of steps is emptied. The graphs given back, the world still
    /// waiting for their mode.
    pub(super) fn change_mode(&mut self, track: TrackId) -> Option<Box<CompiledTrackGraphs>> {
        self.change_mode_to(track, AuthorityCheck::Remote, StepVariant::default())
    }

    /// `change_mode` to `mode`, its graph of steps compiled as `variant`.
    pub(super) fn change_mode_to(
        &mut self,
        track: TrackId,
        mode: AuthorityCheck,
        variant: StepVariant,
    ) -> Option<Box<CompiledTrackGraphs>> {
        let mut target = StepTarget::of(&self.rig.home_lot(track).world);
        target.authority = mode;
        let step = StepTemplate::new(variant)
            .with_commands(Arc::clone(&self.registry), self.reader)
            .assemble(&target, &[StepSystem::core(&AWAKE)])
            .and_then(|graph| graph.compile(&self.rig.scheduler, None))
            .unwrap_or_else(|error| panic!("the step compiles: {error}"));
        self.hand_graphs(
            track,
            Box::new(CompiledTrackGraphs {
                step: Some(step),
                service: None,
                authority: Some(mode),
            }),
        )
    }

    /// Plays what is due at the next step of time, the facade handing `graphs` to `track`: those
    /// given back with their mode.
    pub(super) fn hand_graphs(
        &mut self,
        track: TrackId,
        graphs: Box<CompiledTrackGraphs>,
    ) -> Option<Box<CompiledTrackGraphs>> {
        let mut facade = ModeOnce {
            track,
            graphs: Some(graphs),
            back: None,
        };
        self.rig.settle_with(&mut facade, Nanos(self.now));
        self.now += STEP_120;
        assert!(facade.graphs.is_none(), "a lot of service took the graphs");
        facade.back
    }

    /// `change_mode` of `track`, whose graph of service is `Service::Unplaced`: the new graph of
    /// steps is refused by the scheduler.
    pub(super) fn refuse_steps(&mut self, track: TrackId) {
        assert!(self.change_mode(track).is_none(), "the graph was bound");
    }

    /// Changes the mode of authority of `track` to one whose graph of steps, bound to its world,
    /// the scheduler refuses for good: a node of it runs on a thread gone.
    pub(super) fn refuse_bound_steps(&mut self, track: TrackId) {
        let side = refused_node(&self.rig.scheduler);
        let variant = StepVariant {
            side_nodes: SideNodes(vec![side]),
            ..StepVariant::default()
        };
        let mut back = self.change_mode_to(track, AuthorityCheck::Remote, variant);
        crate::l2_common::wait_for("the graph bound", || match back.take() {
            Some(graphs) => {
                back = self.hand_graphs(track, graphs);
                false
            }
            None => true,
        });
    }

    /// Fails node 1 of the next lot of `track`, after its calls: a version of settings due, and no
    /// room in the list of returns. The buffers are of other settings: none is applied.
    pub(super) fn break_boundary(&mut self, track: TrackId) {
        let mut settings = TrialSettings::new();
        let _ = settings.track_born(track, "broken");
        let mut value = 0;
        let mut delta = || {
            value += 1;
            settings
                .written("trial.track.weight@broken", value)
                .take_delta(PublishTarget::Track(track))
                .unwrap_or_else(|| panic!("a buffer for the track"))
        };
        let lot = self.rig.home_lot(track);
        while lot.returns.free() > 0 {
            assert!(lot.returns.push(delta()).is_ok());
        }
        assert!(lot.mailbox.push(delta(), TickIndex(0)).is_ok());
    }

    /// Takes the buffers `break_boundary` left on `track` away.
    pub(super) fn mend_boundary(&mut self, track: TrackId) {
        while self.rig.home_lot(track).returns.pop().is_some() {}
        let sim = self.rig.sim_mut(track);
        let tick = sim.clock.next_tick();
        while sim.queue.pop_due(tick).is_some() {}
    }

    /// Plays one cycle at the time of the bench, without waiting for the lots out: what a test
    /// that holds a lot out drives by hand, cycle by cycle.
    pub(super) fn cycle(&mut self) {
        let _ = self.rig.cycle(Nanos(self.now));
    }

    /// One cycle at the time of the bench, without waiting for the lots out: that time and what
    /// the cycle did, its deadline among it.
    pub(super) fn cycle_report(&mut self) -> (Nanos, CycleReport) {
        let now = Nanos(self.now);
        (now, self.rig.cycle(now))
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
        self.queue(track, CallRequest::json(name, args))
    }

    /// Calls `name` with `args` on `track`, dated by `date`.
    pub(super) fn call_at(
        &mut self,
        track: TrackId,
        name: &str,
        args: &str,
        date: DateTarget,
    ) -> InvocationId {
        self.queue(track, CallRequest::json(name, args).at(date))
    }

    /// Queues `request` on `track`.
    fn queue(&mut self, track: TrackId, request: CallRequest<'_>) -> InvocationId {
        let request = CallRequest {
            track: Some(track),
            ..request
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
            if let Some(answer) = self.final_answer_at_step(invocation) {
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

    /// Whether the final answer to `invocation` came back since the last look, without playing a
    /// step.
    pub(super) fn answered_for_good(&mut self, invocation: InvocationId) -> bool {
        self.answers
            .take_final(&self.registry, invocation)
            .is_some()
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

    /// The registry whose commands the boundaries of the tracks play.
    pub(super) fn registry(&self) -> &Arc<Registry> {
        &self.registry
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
    /// The graphs given back with their mode, which the world still waits for.
    back: Option<Box<CompiledTrackGraphs>>,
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

    fn give_back(&mut self, bundle: ServiceBundle) {
        if let Some(graphs) = bundle.graphs
            && graphs.authority.is_some()
        {
            self.back = Some(graphs);
        }
    }
}

/// A graph whose node runs on an attached thread gone: the scheduler refuses to install it.
fn unplaced(scheduler: &Scheduler) -> BoundGraph {
    let node = refused_node(scheduler);
    t3dd_tasks::test_support::bound(scheduler, GraphSpec::new("test.unplaced", vec![node]))
}

/// A node that runs on an attached thread gone: the scheduler installs no graph that holds it.
fn refused_node(scheduler: &Scheduler) -> NodeSpec {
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
        Ok(t3dd_tasks::ExclusiveOutcome::Continue)
    });
    assert!(gone.is_some(), "an attached thread had a place");
    node.affinity = gone;
    node
}

/// The detail `name` of the error of `answer`, built by node 1
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A69.14 (c))
/// or encoded; none when the error does not give it.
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
