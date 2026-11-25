//! The commands `task.*` (docs/design/ordonnanceur.md §9, lot L5), called through the gate of a
//! registry where the scheduler is published, as a person or an agent calls them: what they
//! read, what the two of class `control` change, their plans, their refusals, and the topics
//! the lot emits. Every test ends within a bound of time, or fails.

use core::num::NonZeroU32;
use core::time::Duration;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Instant;

use t3dd_base::{HostKind, HostProfile, ModuleName, NanoDuration, Nanos, SessionSeed};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, Capabilities, CommandSettingsValues, Envelope,
    Grants, HostFacts, Plan, Registry, RegistryBuilder, ShippedOutput, SourceId, Status,
    codes as command_codes,
};
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Count, DedicatedRole, DedicatedSpec, GraphList, GraphReport,
    GraphSpec, LaneList, LaneSpec, LevelRatioSource, NodeKind, NodeSpec, PlanInput, RunOutcome,
    RunWait, Scheduler, SchedulerConfig, SchedulerHandle, StatusReport, TASK_SET, TaskContext,
    TaskEvents, TaskFault, TaskKind, TaskPayload, TaskSettingSets, ThreadList, ThrottleConfig,
    ThrottleEvents, ThrottleReading, TimerList, TimerSpec, TopologyReport, VersionBase, WorkPlan,
    WorkerList, WorkerRuleEntry, graph_codes, task_codes,
};
use t3dd_topology::{
    AbsentFact, CpuTopology, LevelDescription, ThreadClass, TopologyDescription, TopologyFact,
};

/// The bound of time of a test: past it, the test fails instead of hanging.
const LIMIT: Duration = Duration::from_secs(60);

/// Runs `body` on a thread of its own, and fails if it does not end within `LIMIT`.
fn within(body: impl FnOnce() + Send + 'static) {
    let (sender, receiver) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        body();
        let _ = sender.send(());
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(()) => {}
        Err(mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
            Err(payload) => std::panic::resume_unwind(payload),
            Ok(()) => panic!("the test ended without its result"),
        },
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("the test did not end within {LIMIT:?}"),
    }
}

/// Waits until `done`, a millisecond between two tries, at most `LIMIT`: whether it came.
fn until(mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > LIMIT {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

/// A machine given rather than read: one level of `cores` cores.
fn one_level(cores: u16) -> CpuTopology {
    given(TopologyDescription::of_levels(
        vec![LevelDescription::cores("performance", cores)],
        128,
        16_384,
    ))
}

/// The topology of `description`.
fn given(description: TopologyDescription) -> CpuTopology {
    match CpuTopology::from_description(&description) {
        Ok(topology) => topology,
        Err(error) => panic!("a test topology: {error}"),
    }
}

/// The settings of a test: two frame workers, one service worker, the probe off.
fn quiet() -> SchedulerConfig {
    SchedulerConfig {
        frame_workers: Count::Set(2),
        service_workers: Count::Set(1),
        throttle: ThrottleConfig {
            probe: false,
            ..ThrottleConfig::default()
        },
        ..SchedulerConfig::default()
    }
}

/// A scheduler of `config` on `topology`, held as the facade holds it.
fn start(config: &SchedulerConfig, topology: &CpuTopology) -> Arc<Scheduler> {
    match Scheduler::start(config, topology) {
        Ok(scheduler) => Arc::new(scheduler),
        Err(error) => panic!("the scheduler starts: {error}"),
    }
}

/// The facts of the host of the tests.
fn host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x51),
        steps_per_second: 120,
        project_fingerprint: 0x7a5c,
    }
}

/// A registry with the commands `task.*`, and the scheduler published when given.
fn registry(scheduler: Option<&Arc<Scheduler>>) -> Registry {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(&[], &settings, host());
    if let Err(error) = builder.add_set(&TASK_SET) {
        panic!("the set of the domain `task` is taken: {error}");
    }
    if let Some(scheduler) = scheduler
        && let Err(error) = builder.publish(Box::new(SchedulerHandle::new(scheduler)))
    {
        panic!("the scheduler is published: {error}");
    }
    match builder.freeze() {
        Ok(registry) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// A source of calls of a person on the machine.
fn source() -> CallSource {
    CallSource::new(
        1,
        CallOrigin::Local,
        Grants::NONE.grant_all(),
        (AuthorKind::Person, 0),
        true,
    )
}

/// Makes `request`; the envelope, at once.
fn call(registry: &Registry, request: CallRequest<'_>) -> Box<Envelope> {
    let name = request.name.to_owned();
    let mut source = source();
    match registry.call(&mut source, request).ready() {
        Some(envelope) => envelope,
        None => panic!("{name} answers at once"),
    }
}

/// The result of `name` called with `args`, read as `T`.
fn result<T: t3dd_reflect::Reflect + Clone>(registry: &Registry, name: &str, args: &str) -> T {
    let envelope = call(registry, CallRequest::json(name, args));
    assert_eq!(
        envelope.status,
        Status::Done,
        "{name}: {:?}",
        envelope.error
    );
    match envelope.result_as::<T>() {
        Some(value) => value.clone(),
        None => panic!("{name} answers its result"),
    }
}

fn nothing(_ctx: &TaskContext<'_>, _payload: TaskPayload) {}

static NOTHING: TaskKind = TaskKind {
    name: "test.nothing",
    run: nothing,
};

/// Posts a task of a frame, a millisecond apart: a worker runs it, then rests.
fn nudge(scheduler: &Scheduler) -> bool {
    std::thread::sleep(Duration::from_millis(1));
    let _ = scheduler.spawn_fixed(&NOTHING, TaskPayload::default(), Band::Frame);
    true
}

#[test]
fn task_commands_enter_the_registry() {
    let registry = registry(None);
    for (name, has_plan) in [
        ("task.status", false),
        ("task.topology.get", false),
        ("task.worker.list", false),
        ("task.thread.list", false),
        ("task.graph.list", false),
        ("task.graph.get", false),
        ("task.system.resume", true),
        ("task.lane.list", false),
        ("task.timer.list", false),
        ("task.counter.clear", true),
        ("task.probe.status", false),
        ("task.topology.simulate", false),
        ("task.topology.reread", true),
    ] {
        let decl = registry
            .find(name)
            .and_then(|id| registry.decl(id))
            .unwrap_or_else(|| panic!("{name} is declared"));
        assert_eq!(decl.plan.is_some(), has_plan, "{name}: its plan");
        assert!(!decl.examples.is_empty(), "{name}: an example");
    }
    for topic in [
        "task.system_resumed",
        "task.throttled",
        "task.unthrottled",
        "task.system_suspended",
        "task.thread.class_refused",
        "task.topology.changed",
        "task.workers.changed",
        "task.batch_overran",
        "task.run.failed",
        "task.graph.installed",
        "task.overflowed",
        "task.step_overran",
    ] {
        assert!(registry.topic(topic).is_some(), "{topic} is declared");
    }
}

#[test]
fn commands_without_a_scheduler_say_so() {
    let registry = registry(None);
    let envelope = call(&registry, CallRequest::json("task.status", "{}"));
    assert_eq!(envelope.error_code(), Some(command_codes::UNAVAILABLE));
    // The scheduler gone (the facade stopped it), the commands are told it stops.
    let scheduler = start(&quiet(), &one_level(2));
    let registry = self::registry(Some(&scheduler));
    drop(scheduler);
    let envelope = call(&registry, CallRequest::json("task.topology.get", "{}"));
    assert_eq!(
        envelope.error_code().map(|code| code.as_str()),
        Some("task.stopping")
    );
}

#[test]
fn status_reports_the_scheduler() {
    within(|| {
        let scheduler = start(&quiet(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let counts = scheduler.worker_counts();
        let status: StatusReport = result(&registry, "task.status", "{}");
        assert_eq!(
            (status.frame_workers, status.service_workers),
            (counts.frame, counts.service)
        );
        assert_eq!(status.counters.len(), t3dd_tasks::Counter::ALL.len());
        assert!(status.node_timing, "timed in development");
        assert!(status.suspended_systems.is_empty());
        assert_eq!(status.perf_hint, "absent");
        // A task of a frame counted, then the counters cleared by the command.
        assert!(until(|| {
            nudge(&scheduler);
            let status: StatusReport = result(&registry, "task.status", "{}");
            status
                .counters
                .iter()
                .any(|counter| counter.name == "tasks_frame" && counter.value > 0)
        }));
        let plan = call(
            &registry,
            CallRequest::json("task.counter.clear", "{}").dry_run(),
        );
        assert!(
            plan.result_as::<Plan>().is_some(),
            "a plan: {:?}",
            plan.error
        );
        let cleared = call(&registry, CallRequest::json("task.counter.clear", "{}"));
        assert_eq!(cleared.status, Status::Done);
        let status: StatusReport = result(&registry, "task.status", "{}");
        assert!(
            status
                .counters
                .iter()
                .all(|counter| counter.name != "tasks_frame" || counter.value <= 1)
        );
    });
}

#[test]
fn absent_facts_are_reported() {
    within(|| {
        let mut description = TopologyDescription::of_levels(
            vec![
                LevelDescription::cores("performance", 4),
                LevelDescription::cores("efficiency", 4),
            ],
            128,
            16_384,
        );
        description.hardware_threads_told = false;
        description.absent.push(AbsentFact {
            fact: TopologyFact::UnitsAllocatedElsewhere,
            reason: "the system gives no allocation flags: every unit counts as free",
        });
        description.absent.push(AbsentFact {
            fact: TopologyFact::LowPowerMode,
            reason: "the system does not say its energy mode",
        });
        let scheduler = start(&quiet(), &given(description));
        let registry = registry(Some(&scheduler));
        let topology: TopologyReport = result(&registry, "task.topology.get", "{}");
        assert_eq!(topology.source, "given");
        assert_eq!(topology.levels.len(), 2);
        assert_eq!(topology.levels_in_use, 2);
        let named = |fact: &str| {
            topology
                .absent_facts
                .iter()
                .find(|absent| absent.fact == fact)
                .map(|absent| absent.reason.clone())
        };
        assert_eq!(
            named("cpu.units_allocated_elsewhere").as_deref(),
            Some("the system gives no allocation flags: every unit counts as free")
        );
        assert!(named("power.low_power_mode").is_some());
        // The participants of the measure of the ratio are counted by logical processor, and
        // it is said.
        assert!(!topology.hardware_threads_told);
        assert_eq!(
            topology.level_measure.participants,
            "level_ratio_hardware_threads_not_told"
        );
        // The rule of the workers, its constants and what it gives.
        assert_eq!(topology.rule.frame_min_share, "1/2");
        assert!(topology.rule.units >= 1);
    });
}

#[test]
fn topology_get_reports_probe_age() {
    within(|| {
        let mut config = quiet();
        config.throttle.probe = true;
        config.throttle.interval = NanoDuration(1_000_000);
        let scheduler = start(&config, &one_level(4));
        let registry = registry(Some(&scheduler));
        assert!(until(|| nudge(&scheduler)
            && scheduler.throttle_reading().age.is_some()
            && scheduler.throttle_reading().throttled.is_some()));
        let topology: TopologyReport = result(&registry, "task.topology.get", "{}");
        let probe = &topology.probe;
        assert!(probe.age_ns.is_some(), "{probe:?}");
        assert!(probe.probes_run > 0);
        assert!(probe.blocked.is_empty(), "{probe:?}");
        assert_ne!(probe.throttled, "absent");
        // One level: the ratio is 1, and said so.
        assert_eq!(probe.level_ratio, Some(1.0));
        assert_eq!(probe.level_ratio_source, "one_level");
        // The probe calibrated: the room of a measure of the ratio is said.
        assert!(
            topology
                .level_measure
                .room_bytes
                .is_some_and(|bytes| bytes > 0)
        );
        assert!(probe.slowdown_factor.is_some());
    });
}

#[test]
fn no_main_thread_service_point_reported() {
    within(|| {
        let mut config = quiet();
        config.throttle.probe = true;
        let scheduler = start(&config, &one_level(2));
        let registry = registry(Some(&scheduler));
        let topology: TopologyReport = result(&registry, "task.topology.get", "{}");
        assert_eq!(topology.probe.main_thread_reread, "unavailable");
        assert!(
            topology
                .probe
                .limits
                .iter()
                .any(|limit| limit == "slight_bridle_after_launch_not_seen")
        );
        // The main thread attached: its class is reread at its service point.
        let main =
            match scheduler.attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping) {
                Ok(main) => main,
                Err(error) => panic!("{error}"),
            };
        let topology: TopologyReport = result(&registry, "task.topology.get", "{}");
        assert_eq!(topology.probe.main_thread_reread, "available");
        // Its class is a sign of a bridle only on the Apple systems.
        assert_eq!(
            topology
                .probe
                .limits
                .iter()
                .any(|limit| limit == "slight_bridle_after_launch_not_seen"),
            !cfg!(target_vendor = "apple")
        );
        drop(main);
    });
}

/// A system that panics at each run.
struct Panics;

impl t3dd_tasks::FrameTask for Panics {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: core::ops::Range<u32>) -> Result<(), TaskFault> {
        panic!("the system of the test panics");
    }
}

/// The module of the systems of the tests.
const MODULE: ModuleName = ModuleName("test");

#[test]
fn suspended_system_listed_and_resumed() {
    within(|| {
        let scheduler = start(&quiet(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let mut me = match scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        {
            Ok(me) => me,
            Err(error) => panic!("{error}"),
        };
        let slot = match scheduler.reserve_graph_slot() {
            Ok(slot) => slot,
            Err(error) => panic!("{error}"),
        };
        let compiled = match scheduler.compile_graph(GraphSpec {
            name: "test.systems",
            nodes: vec![NodeSpec::new(
                "test.failing",
                MODULE,
                NodeKind::Parallel(Box::new(Panics)),
            )],
        }) {
            Ok(compiled) => compiled,
            Err(error) => panic!("{error}"),
        };
        let bound = match compiled.bind(&mut ()) {
            Ok(bound) => bound,
            Err(refused) => panic!("{}", refused.node),
        };
        if let Err(refused) = scheduler.install_graph(slot, bound) {
            panic!("{}", refused.error);
        }
        let run = |me: &mut t3dd_tasks::AttachedThread| {
            let ticket = match me.run_graph(slot, Band::Frame, VersionBase(0)) {
                Ok(ticket) => ticket,
                Err(error) => panic!("{error}"),
            };
            match me.wait(ticket) {
                Ok(RunWait::Finished(outcome)) => outcome,
                other => panic!("the run ends: {other:?}"),
            }
        };
        assert_eq!(run(&mut me), RunOutcome::Done);
        // Listed by `task.status`, with its graph, its module and its step.
        let status: StatusReport = result(&registry, "task.status", "{}");
        assert_eq!(status.suspended_systems.len(), 1);
        let listed = &status.suspended_systems[0];
        assert_eq!(
            (listed.system.as_str(), listed.module.as_str()),
            ("test.failing", "test")
        );
        let graphs: GraphList = result(&registry, "task.graph.list", "{}");
        assert!(
            graphs
                .graphs
                .iter()
                .any(|graph| graph.slot == listed.slot && graph.name == "test.systems")
        );
        let args = format!("{{\"slot\":\"{}\"}}", listed.slot);
        let graph: GraphReport = result(&registry, "task.graph.get", &args);
        assert!(graph.nodes[0].suspended);
        assert_eq!(graph.nodes[0].origin, "system");
        // A dry run names it and changes nothing.
        let resume = r#"{"system":"test.failing"}"#;
        let plan = call(
            &registry,
            CallRequest::json("task.system.resume", resume).dry_run(),
        );
        let Some(plan) = plan.result_as::<Plan>() else {
            panic!("a plan: {:?}", plan.error);
        };
        assert_eq!(plan.changes.len(), 1);
        assert_eq!(scheduler.suspended_systems().len(), 1);
        // Resumed.
        let resumed = call(&registry, CallRequest::json("task.system.resume", resume));
        assert_eq!(resumed.status, Status::Done, "{:?}", resumed.error);
        assert!(scheduler.suspended_systems().is_empty());
        let graph: GraphReport = result(&registry, "task.graph.get", &args);
        assert!(!graph.nodes[0].suspended);
        // It runs again, panics again, and is listed again.
        assert_eq!(run(&mut me), RunOutcome::Done);
        assert_eq!(scheduler.suspended_systems().len(), 1);
        // A name that is not suspended is refused.
        let refused = call(
            &registry,
            CallRequest::json("task.system.resume", r#"{"system":"test.other"}"#),
        );
        assert_eq!(
            refused.error_code(),
            Some(graph_codes::SYSTEM_NOT_SUSPENDED)
        );
        drop(me);
    });
}

#[test]
fn workers_threads_lanes_and_timers_are_listed() {
    within(|| {
        let scheduler = start(&quiet(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let frame: WorkerList = result(&registry, "task.worker.list", r#"{"family":"frame"}"#);
        assert_eq!(
            u32::try_from(frame.workers.len()).ok(),
            Some(scheduler.worker_counts().frame)
        );
        assert!(frame.workers.iter().all(|worker| worker.role == "frame"));
        let refused = call(
            &registry,
            CallRequest::json("task.worker.list", r#"{"family":"other"}"#),
        );
        assert_eq!(refused.error_code(), Some(command_codes::INVALID_ARGUMENTS));
        let threads: ThreadList = result(&registry, "task.thread.list", "{}");
        assert!(
            threads
                .threads
                .iter()
                .any(|thread| thread.role == "worker:frame" && thread.state == "ok")
        );
        let lane = match scheduler.open_lane(LaneSpec {
            name: "test.lane",
            max_concurrent: NonZeroU32::MIN,
            capacity: NonZeroU32::MIN.saturating_add(7),
            band: Band::Service,
        }) {
            Ok(lane) => lane,
            Err(error) => panic!("{error}"),
        };
        let lanes: LaneList = result(&registry, "task.lane.list", "{}");
        assert!(lanes.lanes.iter().any(|lane| lane.name == "test.lane"));
        drop(lane);
        let timer = match scheduler.arm_timer(TimerSpec {
            name: "test.timer",
            module: MODULE,
            kind: &NOTHING,
            payload: TaskPayload::default(),
            first_due: Nanos(scheduler.clock().now().0 + 3_600_000_000_000),
            period: None,
            tolerance_ns: None,
        }) {
            Ok(timer) => timer,
            Err(error) => panic!("{error}"),
        };
        let timers: TimerList = result(&registry, "task.timer.list", "{}");
        assert!(
            timers
                .timers
                .iter()
                .any(|timer| timer.name == "test.timer" && timer.module == "test")
        );
        assert!(scheduler.disarm_timer(timer));
        let probe: t3dd_tasks::ProbeStatus = result(&registry, "task.probe.status", "{}");
        assert_eq!(probe.compiled, cfg!(feature = "allocation-probe"));
        assert!(!probe.limit.is_empty());
    });
}

/// A reading of the probe that says `throttled`.
fn reading(throttled: Option<bool>) -> ThrottleReading {
    ThrottleReading {
        throttled,
        last_ratio: Some(2.0),
        age: Some(NanoDuration(1_000)),
        blocked: None,
        main_thread_says: None,
        slowdown_factor: Some(1.7),
        level_ratio: Some(1.36),
        main_thread_rereads: 0,
        level_ratio_source: LevelRatioSource::Measured,
        measure_room_bytes: None,
    }
}

#[test]
fn throttle_events_follow_the_fact() {
    let registry = registry(None);
    let mut events = ThrottleEvents::new(&registry);
    // Nobody listens: nothing is built, nothing is emitted.
    assert!(!events.observe(&registry, &reading(Some(true))));
    let topics: Vec<_> = ["task.throttled", "task.unthrottled"]
        .iter()
        .filter_map(|name| registry.topic(name))
        .collect();
    assert_eq!(topics.len(), 2);
    assert!(registry.subscribe(SourceId::live(3), &topics).is_some());
    let mut events = ThrottleEvents::new(&registry);
    assert!(
        !events.observe(&registry, &reading(Some(false))),
        "false from the start: no event"
    );
    assert!(
        events.observe(&registry, &reading(Some(true))),
        "task.throttled"
    );
    assert!(
        !events.observe(&registry, &reading(Some(true))),
        "unchanged"
    );
    assert!(
        !events.observe(&registry, &reading(None)),
        "absent: nothing said"
    );
    assert!(
        events.observe(&registry, &reading(Some(true))),
        "back from absent: said again"
    );
    assert!(
        events.observe(&registry, &reading(Some(false))),
        "task.unthrottled"
    );
    assert!(
        !events.observe(&registry, &reading(Some(false))),
        "unchanged"
    );
}

#[test]
fn editor_class_reaches_the_frame_workers() {
    within(|| {
        let mut config = quiet();
        let scheduler = start(&config, &one_level(4));
        let registry = registry(Some(&scheduler));
        let sets = TaskSettingSets::default();
        let frame_classes = |registry: &Registry| -> Vec<String> {
            let threads: ThreadList = result(registry, "task.thread.list", "{}");
            threads
                .threads
                .into_iter()
                .filter(|thread| thread.role == "worker:frame")
                .map(|thread| thread.requested)
                .collect()
        };
        // A child game starts: the editor host poses the class while it plays.
        config.frame_class = sets.frame_class_of(HostKind::Editor, true);
        assert_eq!(config.frame_class, ThreadClass::Standard);
        if let Err(error) = scheduler.apply(&config, &one_level(4)) {
            panic!("{error}");
        }
        assert!(until(|| nudge(&scheduler)
            && frame_classes(&registry)
                .iter()
                .all(|class| class == "standard")));
        // It ends: the class comes back.
        config.frame_class = sets.frame_class_of(HostKind::Editor, false);
        if let Err(error) = scheduler.apply(&config, &one_level(4)) {
            panic!("{error}");
        }
        assert!(until(|| nudge(&scheduler)
            && frame_classes(&registry)
                .iter()
                .all(|class| class == "critical")));
    });
}

#[test]
fn task_codes_are_one_closed_list() {
    let codes: Vec<&str> = task_codes().map(|code| code.as_str()).collect();
    for code in &codes {
        assert!(code.starts_with("task."), "{code}");
    }
    for (at, code) in codes.iter().enumerate() {
        assert!(!codes[at + 1..].contains(code), "{code} declared twice");
    }
    for needed in [
        "task.system_not_suspended",
        "task.class_refused",
        "task.topology_invalid",
        "task.job_table_full",
        "task.node_panicked",
    ] {
        assert!(codes.contains(&needed), "{needed}");
    }
}

#[test]
fn topology_simulate_plays_the_rule() {
    let registry = registry(None);
    let simulated: WorkerRuleEntry = result(
        &registry,
        "task.topology.simulate",
        r#"{"levels":[{"label":"performance","cores":8},{"label":"efficiency","cores":4}]}"#,
    );
    let topology = given(TopologyDescription::of_levels(
        vec![
            LevelDescription::cores("performance", 8),
            LevelDescription::cores("efficiency", 4),
        ],
        0,
        0,
    ));
    let plan = t3dd_topology::plan_workers(&topology, 0, &t3dd_topology::WorkerRules::default());
    assert_eq!(
        (simulated.frame, simulated.service, simulated.blocking),
        (plan.frame, plan.service, plan.blocking)
    );
    // A machine that cannot be is refused, named.
    let refused = call(
        &registry,
        CallRequest::json(
            "task.topology.simulate",
            r#"{"levels":[{"label":"none","cores":0}]}"#,
        ),
    );
    assert_eq!(
        refused.error_code().map(|code| code.as_str()),
        Some("task.topology_invalid")
    );
}

#[test]
fn topology_reread_asks_the_facade() {
    within(|| {
        let scheduler = start(&quiet(), &one_level(2));
        let registry = registry(Some(&scheduler));
        // A dry run reads the machine here and asks nothing.
        let plan = call(
            &registry,
            CallRequest::json("task.topology.reread", "{}").dry_run(),
        );
        assert!(plan.result_as::<Plan>().is_some(), "{:?}", plan.error);
        assert!(!scheduler.take_reread_request());
        // The call asks; the facade takes the request once.
        let asked = call(&registry, CallRequest::json("task.topology.reread", "{}"));
        assert_eq!(asked.status, Status::Done, "{:?}", asked.error);
        assert!(scheduler.take_reread_request());
        assert!(!scheduler.take_reread_request());
    });
}

#[test]
fn realtime_audio_refusal_is_visible() {
    within(|| {
        let scheduler = start(&quiet(), &one_level(2));
        let registry = registry(Some(&scheduler));
        let topic = registry
            .topic("task.thread.class_refused")
            .unwrap_or_else(|| panic!("declared"));
        assert!(registry.subscribe(SourceId::live(9), &[topic]).is_some());
        let mut events = TaskEvents::new(&registry, &scheduler);
        let thread = match scheduler.spawn_dedicated(
            DedicatedSpec {
                name: "test-sound",
                role: DedicatedRole::Peripheral { clock: false },
                class: Some(ThreadClass::RealtimeAudio),
                stack_bytes: None,
                occupancy: CoreOccupancy::DuringFrame,
            },
            Box::new(|context| {
                while !context.should_stop() {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }),
        ) {
            Ok(thread) => thread,
            Err(error) => panic!("{error}"),
        };
        // The refusal, its reason and the fallback posed, read by `task.thread.list`.
        let sound = || -> Option<t3dd_tasks::ThreadEntry> {
            let threads: ThreadList = result(&registry, "task.thread.list", "{}");
            threads
                .threads
                .into_iter()
                .find(|thread| thread.name == "test-sound" && thread.state == "refused")
        };
        assert!(until(|| sound().is_some()));
        let Some(entry) = sound() else {
            panic!("listed");
        };
        assert_eq!(entry.requested, "realtime_audio");
        assert_eq!(entry.refusal, "unavailable_on_platform");
        assert_eq!(entry.fallback, "critical");
        assert!(!entry.read_back.is_empty());
        // The topic tells it.
        assert_eq!(events.observe(&registry, &scheduler), 1);
        assert_eq!(events.observe(&registry, &scheduler), 0, "told once");
        thread.request_stop();
        assert!(until(|| thread.is_finished()));
    });
}

#[test]
fn state_topics_follow_the_scheduler() {
    within(|| {
        let mut config = quiet();
        let scheduler = start(&config, &one_level(4));
        let registry = registry(Some(&scheduler));
        let topics: Vec<_> = [
            "task.workers.changed",
            "task.graph.installed",
            "task.system_suspended",
        ]
        .iter()
        .filter_map(|name| registry.topic(name))
        .collect();
        assert_eq!(topics.len(), 3);
        assert!(registry.subscribe(SourceId::live(11), &topics).is_some());
        let mut events = TaskEvents::new(&registry, &scheduler);
        assert_eq!(events.observe(&registry, &scheduler), 0, "nothing changed");
        // One worker less: `task.workers.changed`.
        config.frame_workers = Count::Set(1);
        if let Err(error) = scheduler.apply(&config, &one_level(4)) {
            panic!("{error}");
        }
        assert_eq!(events.observe(&registry, &scheduler), 1);
        // A graph installed, then a system that panics: two more topics.
        let slot = match scheduler.reserve_graph_slot() {
            Ok(slot) => slot,
            Err(error) => panic!("{error}"),
        };
        let compiled = match scheduler.compile_graph(GraphSpec {
            name: "test.panics",
            nodes: vec![NodeSpec::new(
                "test.failing",
                MODULE,
                NodeKind::Parallel(Box::new(Panics)),
            )],
        }) {
            Ok(compiled) => compiled,
            Err(error) => panic!("{error}"),
        };
        let bound = match compiled.bind(&mut ()) {
            Ok(bound) => bound,
            Err(refused) => panic!("{}", refused.node),
        };
        if let Err(refused) = scheduler.install_graph(slot, bound) {
            panic!("{}", refused.error);
        }
        assert_eq!(events.observe(&registry, &scheduler), 1, "installed");
        let mut me = match scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        {
            Ok(me) => me,
            Err(error) => panic!("{error}"),
        };
        let ticket = match me.run_graph(slot, Band::Frame, VersionBase(0)) {
            Ok(ticket) => ticket,
            Err(error) => panic!("{error}"),
        };
        assert!(matches!(
            me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Done))
        ));
        assert_eq!(events.observe(&registry, &scheduler), 1, "suspended");
        drop(me);
    });
}
