//! The commands `task.*` (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/010-ordonnanceur-surface-de-commande.md §9, lot L5), called through the gate of a
//! registry where the scheduler is published, as a person or an agent calls them: what they
//! read, what the two of class `control` change, their plans, their refusals, and the topics
//! the lot emits. Every test ends within a bound of time, or fails.

mod applied;
mod l5_common;
mod l5_events;
mod l5_graphs;
mod poll;
mod probe_nudge;
mod wait;

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use core::time::Duration;
use std::sync::Arc;

use t3dd_base::test_support::{Lift, TEST_MODULE, held_until};
use t3dd_base::{HostKind, NanoDuration};
use t3dd_command::test_support::{TEST_LISTENER, call_now, listen, local_person as source};
use t3dd_command::{CallRequest, Envelope, Plan, Registry, Status, codes as command_codes};
use t3dd_tasks::test_support::DOES_NOTHING;
use t3dd_tasks::{
    AccessKey, AccessSet, AttachedRole, Band, CoreOccupancy, Count, DedicatedRole, DedicatedSpec,
    ExclusiveOutcome, ExclusiveTask, GraphList, GraphReport, GraphSlot, GraphSpec, LaneList,
    LaneSpec, MOST_BLOCKS, MOST_ROWS, NodeKind, NodeSpec, PlanInput, ProbeValue, RunInput,
    RunOutcome, RunWait, Scheduler, StatusReport, TaskContext, TaskEvents, TaskFault, TaskPayload,
    TaskSettingSets, ThreadList, ThrottleEvents, ThrottleReading, TimerList, TimerSpec,
    TopologyReport, VersionBase, WorkPlan, WorkerList, WorkerRuleEntry, graph_codes, task_codes,
};
use t3dd_topology::test_support::energy_state;
use t3dd_topology::{
    AbsentFact, CpuTopology, LevelDescription, ProbeBlocked, ThermalLevel, ThreadClass,
    TopologyDescription, TopologyFact,
};

use applied::applied;
use l5_common::bound::within;
use l5_common::{one_level, registry, start};
use l5_events::payloads;
use l5_graphs::{install, participant, run_once, run_to_end, slot};
use t3dd_collections::name_head;
use t3dd_command::test_support::result_at_once;
use t3dd_tasks::test_support::test_config;
use t3dd_tasks::{
    GraphGetCommand, GraphListCommand, TaskCounterClearCommand, TaskLaneListCommand,
    TaskProbeStatusCommand, TaskStatusCommand, TaskSystemResumeCommand, TaskThreadListCommand,
    TaskTimerListCommand, TaskTopologyGetCommand, TaskTopologyRereadCommand,
    TaskTopologySimulateCommand, TaskWorkerListCommand,
};
use wait::until;

/// Makes `request` as a person granted every class, without the scope `admin`: a command
/// of reading declared `admin` by mistake is refused here; the envelope, at once.
fn call(registry: &Registry, request: CallRequest<'_>) -> Box<Envelope> {
    call_now(registry, &mut source(false), request)
}

/// The topology of `description`.
fn given(description: TopologyDescription) -> CpuTopology {
    match CpuTopology::from_description(&description) {
        Ok(topology) => topology,
        Err(error) => panic!("a test topology: {error}"),
    }
}

/// Makes `request` as a person granted the scope `admin` too, what `task.system.resume`
/// asks; the envelope, at once.
fn call_admin(registry: &Registry, request: CallRequest<'_>) -> Box<Envelope> {
    call_now(registry, &mut source(true), request)
}

/// The shared nudge (`probe_nudge`), waiting under the bound of this file.
fn nudge(scheduler: &Scheduler) -> bool {
    probe_nudge::nudge(scheduler, |done| until(done))
}

#[test]
fn task_commands_enter_the_registry() {
    let registry = registry(None);
    for (name, has_plan) in [
        (TaskStatusCommand::NAME, false),
        (TaskTopologyGetCommand::NAME, false),
        (TaskWorkerListCommand::NAME, false),
        (TaskThreadListCommand::NAME, false),
        (GraphListCommand::NAME, false),
        (GraphGetCommand::NAME, false),
        (TaskSystemResumeCommand::NAME, true),
        (TaskLaneListCommand::NAME, false),
        (TaskTimerListCommand::NAME, false),
        (TaskCounterClearCommand::NAME, true),
        (TaskProbeStatusCommand::NAME, false),
        (TaskTopologySimulateCommand::NAME, false),
        (TaskTopologyRereadCommand::NAME, true),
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
    within(|| {
        let none = registry(None);
        let envelope = call(&none, CallRequest::json(TaskStatusCommand::NAME, "{}"));
        assert_eq!(envelope.error_code(), Some(command_codes::UNAVAILABLE));
        // The scheduler gone (the facade stopped it), the commands are told it stops.
        let scheduler = start(&test_config(), &one_level(2));
        let published = registry(Some(&scheduler));
        drop(scheduler);
        let envelope = call(
            &published,
            CallRequest::json(TaskTopologyGetCommand::NAME, "{}"),
        );
        assert_eq!(
            envelope.error_code().map(|code| code.as_str()),
            Some("task.stopping")
        );
    });
}

#[test]
fn status_reports_the_scheduler() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let counts = scheduler.worker_counts();
        let status: StatusReport = result_at_once(&registry, TaskStatusCommand::NAME, "{}");
        assert_eq!(
            (status.frame_workers, status.service_workers),
            (counts.frame, counts.service)
        );
        assert_eq!(status.counters.len(), t3dd_tasks::Counter::ALL.len());
        assert!(status.node_timing, "timed in development");
        assert!(status.suspended_systems.is_empty());
        assert_eq!(status.perf_hint, "absent");
        // A task of a frame counted, then the counters cleared by the command.
        let tasks_frame = |registry: &Registry| -> u64 {
            let status: StatusReport = result_at_once(registry, TaskStatusCommand::NAME, "{}");
            status
                .counters
                .iter()
                .find(|counter| counter.name == "tasks_frame")
                .map_or(0, |counter| counter.value)
        };
        // The tasks posted are counted: once the count reaches them, nothing runs any more.
        let mut posted = 0_u64;
        assert!(until(|| {
            if scheduler
                .spawn_fixed(&DOES_NOTHING, TaskPayload::default(), Band::Frame)
                .is_ok()
            {
                posted += 1;
            }
            tasks_frame(&registry) > 0
        }));
        assert!(until(|| tasks_frame(&registry) == posted));
        let plan = call(
            &registry,
            CallRequest::json(TaskCounterClearCommand::NAME, "{}").dry_run(),
        );
        assert!(
            plan.result_as::<Plan>().is_some(),
            "a plan: {:?}",
            plan.error
        );
        let cleared = call(
            &registry,
            CallRequest::json(TaskCounterClearCommand::NAME, "{}"),
        );
        assert_eq!(cleared.status, Status::Done);
        assert_eq!(tasks_frame(&registry), 0, "no task ran since");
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
        let mut config = test_config();
        // A rule other than the declared one: the report gives the rule in force.
        config.worker_rules.frame_min_share =
            *t3dd_tasks::TaskRuleSettings::FRAME_MIN_SHARE_RANGE.end();
        let rules = config.worker_rules;
        let machine = given(description);
        let plan = t3dd_topology::plan_workers(&machine, 0, &rules);
        let declared = t3dd_topology::plan_workers(
            &machine,
            0,
            &t3dd_tasks::TaskRuleSettings::default().rules(),
        );
        assert_ne!(
            plan.frame, declared.frame,
            "the rule written moves the plan"
        );
        let scheduler = start(&config, &machine);
        let registry = registry(Some(&scheduler));
        let topology: TopologyReport =
            result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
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
        assert!(named(t3dd_settings::fact_names::POWER_LOW_POWER_MODE).is_some());
        // The participants of the measure of the ratio are counted by logical processor, and
        // it is said.
        assert!(!topology.hardware_threads_told);
        assert_eq!(
            topology.level_measure.participants,
            "level_ratio_hardware_threads_not_told"
        );
        // The rule of the workers in force, and what it gives.
        assert_ne!(
            rules.frame_min_share,
            t3dd_tasks::TaskRuleSettings::FRAME_MIN_SHARE_DEFAULT
        );
        assert_eq!(topology.rule.frame_min_share, rules.frame_min_share);
        assert_eq!(
            (topology.rule.frame, topology.rule.service),
            (plan.frame, plan.service)
        );
        assert!(topology.rule.units >= 1);
        // The simulation plays the rule of the scheduler published.
        let simulated: WorkerRuleEntry = result_at_once(
            &registry,
            TaskTopologySimulateCommand::NAME,
            r#"{"levels":[{"label":"performance","cores":4},{"label":"efficiency","cores":4}]}"#,
        );
        assert_eq!(simulated.frame_min_share, rules.frame_min_share);
        assert_eq!(
            (simulated.frame, simulated.service),
            (plan.frame, plan.service)
        );
    });
}

#[test]
fn topology_get_gives_the_energy_and_the_mask() {
    within(|| {
        let machine = one_level(4);
        let permitted: Vec<u32> = machine.permitted_units().iter().map(u32::from).collect();
        let scheduler = start(&test_config(), &machine);
        let registry = registry(Some(&scheduler));
        let topology: TopologyReport =
            result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
        // The mask of the units the process may use.
        assert_eq!(topology.permitted_unit_numbers, permitted);
        assert_eq!(topology.permitted_unit_numbers.len(), 4);
        // No state of energy given yet: both absent.
        assert_eq!(
            (
                topology.energy.low_power.as_str(),
                topology.energy.thermal.as_str()
            ),
            ("absent", "absent")
        );
        // Given by the facade: said as it is.
        scheduler.set_energy_state(&energy_state(true, ThermalLevel::Hot));
        let topology: TopologyReport =
            result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
        assert_eq!(
            (
                topology.energy.low_power.as_str(),
                topology.energy.thermal.as_str()
            ),
            ("true", "hot")
        );
        scheduler.set_energy_state(&energy_state(false, ThermalLevel::Cool));
        let topology: TopologyReport =
            result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
        assert_eq!(
            (
                topology.energy.low_power.as_str(),
                topology.energy.thermal.as_str()
            ),
            ("false", "cool")
        );
    });
}

#[test]
fn a_clock_too_coarse_stays_the_reason() {
    within(|| {
        // A loop that cannot last long enough for the clock: the calibration blocks the probe.
        // The shortest loop the setting admits, on a clock of a second.
        let mut config = test_config();
        config.throttle.probe = true;
        let shortest = *t3dd_tasks::TaskThrottleSettings::PROBE_ITERATIONS_RANGE.start();
        config.throttle.least_iterations = shortest;
        config.throttle.most_iterations = shortest;
        config.clock_resolution = NanoDuration(t3dd_base::NS_PER_SECOND);
        let scheduler = start(&config, &one_level(2));
        let registry = registry(Some(&scheduler));
        let blocked = || {
            let topology: TopologyReport =
                result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
            topology.probe.blocked
        };
        assert_eq!(blocked(), "clock_too_coarse");
        // A threshold of return posed empty, then given back: the clock stays the reason.
        for release in [ProbeValue::Empty, ProbeValue::Rule] {
            config.throttle.release_factor = release;
            applied(&scheduler, &config, &one_level(2));
            assert_eq!(blocked(), "clock_too_coarse", "{release:?}");
        }
    });
}

#[test]
fn a_value_of_the_probe_posed_empty_blocks_it_and_says_so() {
    within(|| {
        // A threshold of return posed empty: the probe is blocked, and why.
        let mut config = test_config();
        config.throttle.probe = true;
        config.throttle.release_factor = ProbeValue::Empty;
        let scheduler = start(&config, &one_level(2));
        assert_eq!(
            scheduler.throttle_reading().blocked,
            Some(ProbeBlocked::ValuePosedEmpty)
        );
        let registry = registry(Some(&scheduler));
        let topology: TopologyReport =
            result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
        assert_eq!(topology.probe.blocked, "value_posed_empty");
        // A ratio of the levels posed empty, but a factor and its threshold set: not blocked
        // for it, and the source of the ratio says it was posed empty.
        config.throttle.release_factor = ProbeValue::Set(1.2);
        config.throttle.slowdown_factor = ProbeValue::Set(1.5);
        config.throttle.level_ratio = ProbeValue::Empty;
        applied(&scheduler, &config, &one_level(2));
        assert_ne!(
            scheduler.throttle_reading().blocked,
            Some(ProbeBlocked::ValuePosedEmpty)
        );
        let topology: TopologyReport =
            result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
        assert_eq!(topology.probe.level_ratio_source, "empty");
        assert_eq!(topology.probe.level_ratio, None);
    });
}

#[test]
fn topology_get_reports_probe_age() {
    within(|| {
        let mut config = test_config();
        config.throttle.probe = true;
        config.throttle.interval = t3dd_tasks::ThrottleConfig::SHORTEST_INTERVAL;
        let scheduler = start(&config, &one_level(4));
        let registry = registry(Some(&scheduler));
        assert!(until(|| nudge(&scheduler)
            && scheduler.throttle_reading().age.is_some()
            && scheduler.throttle_reading().throttled.is_some()));
        let topology: TopologyReport =
            result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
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
        let mut config = test_config();
        config.throttle.probe = true;
        let scheduler = start(&config, &one_level(2));
        let registry = registry(Some(&scheduler));
        let topology: TopologyReport =
            result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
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
        let topology: TopologyReport =
            result_at_once(&registry, TaskTopologyGetCommand::NAME, "{}");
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

/// A system that does nothing.
struct Quiet;

impl t3dd_tasks::FrameTask for Quiet {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: core::ops::Range<u32>) -> Result<(), TaskFault> {
        Ok(())
    }
}

/// A system that plans its plan, then panics at each run.
struct Panics(WorkPlan);

/// The plan of one block, rows not given.
const ONE_BLOCK: WorkPlan = WorkPlan {
    blocks: 1,
    rows: None,
};

impl t3dd_tasks::FrameTask for Panics {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        self.0
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: core::ops::Range<u32>) -> Result<(), TaskFault> {
        panic!("the system of the test panics");
    }
}

#[test]
fn suspended_system_listed_and_resumed() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let mut me = participant(&scheduler);
        let slot = slot(&scheduler);
        install_panicking(&scheduler, slot, "test.systems", "test.failing");
        run_once(&mut me, slot);
        // Listed by `task.status`, with its graph, its module and its step.
        let status: StatusReport = result_at_once(&registry, TaskStatusCommand::NAME, "{}");
        assert_eq!(status.suspended_systems.len(), 1);
        let listed = &status.suspended_systems[0];
        assert_eq!(
            (listed.system.as_str(), listed.module.as_str()),
            ("test.failing", "test")
        );
        let graphs: GraphList = result_at_once(&registry, GraphListCommand::NAME, "{}");
        assert!(
            graphs
                .graphs
                .iter()
                .any(|graph| graph.slot == listed.slot && graph.name == "test.systems")
        );
        let args = format!("{{\"slot\":\"{}\"}}", listed.slot);
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        assert!(graph.nodes[0].activity.suspended);
        assert_eq!(graph.nodes[0].origin, "system");
        // A dry run names it and changes nothing.
        let resume = r#"{"system":"test.failing"}"#;
        let plan = call_admin(
            &registry,
            CallRequest::json(TaskSystemResumeCommand::NAME, resume).dry_run(),
        );
        let Some(plan) = plan.result_as::<Plan>() else {
            panic!("a plan: {:?}", plan.error);
        };
        assert_eq!(plan.changes.len(), 1);
        assert_eq!(scheduler.suspended_systems().len(), 1);
        // Without the scope `admin`, refused: it stays suspended.
        let refused = call(
            &registry,
            CallRequest::json(TaskSystemResumeCommand::NAME, resume),
        );
        assert_eq!(refused.error_code(), Some(command_codes::PERMISSION_DENIED));
        assert_eq!(scheduler.suspended_systems().len(), 1);
        // Resumed.
        let resumed = call_admin(
            &registry,
            CallRequest::json(TaskSystemResumeCommand::NAME, resume),
        );
        assert_eq!(resumed.status, Status::Done, "{:?}", resumed.error);
        assert!(scheduler.suspended_systems().is_empty());
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        assert!(!graph.nodes[0].activity.suspended);
        // It runs again, panics again, and is listed again.
        run_once(&mut me, slot);
        assert_eq!(scheduler.suspended_systems().len(), 1);
        // A name that is not suspended is refused.
        let refused = call_admin(
            &registry,
            CallRequest::json(TaskSystemResumeCommand::NAME, r#"{"system":"test.other"}"#),
        );
        assert_eq!(
            refused.error_code(),
            Some(graph_codes::SYSTEM_NOT_SUSPENDED)
        );
        drop(me);
    });
}

/// A system of two passes, both suspended, is one system: a call resumes it whole, once.
#[test]
fn a_system_of_two_passes_is_resumed_once() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let mut me = participant(&scheduler);
        let slot = slot(&scheduler);
        let pass = || {
            NodeSpec::new(
                "test.failing",
                TEST_MODULE,
                NodeKind::Parallel(Box::new(Panics(ONE_BLOCK))),
            )
        };
        install(
            &scheduler,
            slot,
            GraphSpec::new("test.systems", vec![pass(), pass()]),
        );
        run_once(&mut me, slot);
        assert_eq!(scheduler.suspended_systems().len(), 2);
        let resume = r#"{"system":"test.failing"}"#;
        let plan = call_admin(
            &registry,
            CallRequest::json(TaskSystemResumeCommand::NAME, resume).dry_run(),
        );
        let Some(plan) = plan.result_as::<Plan>() else {
            panic!("a plan: {:?}", plan.error);
        };
        assert_eq!(plan.changes.len(), 1, "{:?}", plan.changes);
        let resumed = call_admin(
            &registry,
            CallRequest::json(TaskSystemResumeCommand::NAME, resume),
        );
        assert_eq!(resumed.status, Status::Done, "{:?}", resumed.error);
        assert!(scheduler.suspended_systems().is_empty());
        drop(me);
    });
}

#[test]
fn worker_list_tells_asleep_from_awake() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let me = participant(&scheduler);
        let listed =
            || -> WorkerList { result_at_once(&registry, TaskWorkerListCommand::NAME, "{}") };
        // Nothing to do: every worker ends asleep, its bit among the sleepers.
        assert!(
            until(|| listed()
                .workers
                .iter()
                .filter(|worker| worker.role == "frame" || worker.role == "service")
                .all(|worker| worker.state == "asleep")),
            "{:?}",
            listed().workers
        );
        // Every worker made what it keeps (amendment 53); an attached thread says nothing of it.
        let workers = listed().workers;
        assert!(
            workers
                .iter()
                .filter(|worker| worker.role != "attached")
                .all(|worker| worker.provisioned == Some(true)),
            "{workers:?}"
        );
        // The attached thread, awake in its own code, without a task.
        let Some(attached) = workers.iter().find(|worker| worker.role == "attached") else {
            panic!("the attached thread is listed: {workers:?}");
        };
        assert_eq!(attached.state, "idle");
        assert_eq!(attached.provisioned, None);
        drop(me);
    });
}

#[test]
fn workers_threads_lanes_and_timers_are_listed() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let frame: WorkerList = result_at_once(
            &registry,
            TaskWorkerListCommand::NAME,
            r#"{"family":"frame"}"#,
        );
        assert_eq!(
            u32::try_from(frame.workers.len()).ok(),
            Some(scheduler.worker_counts().frame)
        );
        assert!(frame.workers.iter().all(|worker| worker.role == "frame"));
        let refused = call(
            &registry,
            CallRequest::json(TaskWorkerListCommand::NAME, r#"{"family":"other"}"#),
        );
        assert_eq!(refused.error_code(), Some(command_codes::INVALID_ARGUMENTS));
        let threads: ThreadList = result_at_once(&registry, TaskThreadListCommand::NAME, "{}");
        // A frame worker took its class, or the system refused it without privilege, and
        // said why (amendment 25 point 13).
        assert!(threads.threads.iter().any(|thread| {
            thread.role == "worker:frame"
                && (thread.state == "ok"
                    || (thread.state == "refused" && !thread.refusal.is_empty()))
        }));
        // Each thread by its own place in the list.
        let mut places: Vec<u64> = threads.threads.iter().map(|thread| thread.place).collect();
        places.sort_unstable();
        places.dedup();
        assert_eq!(places.len(), threads.threads.len());
        let lane = match scheduler.open_lane(LaneSpec {
            name: "test.lane",
            max_concurrent: NonZeroU32::MIN,
            capacity: NonZeroU32::MIN.saturating_add(7),
            band: Band::Service,
        }) {
            Ok(lane) => lane,
            Err(error) => panic!("{error}"),
        };
        let lanes: LaneList = result_at_once(&registry, TaskLaneListCommand::NAME, "{}");
        assert!(lanes.lanes.iter().any(|lane| lane.name == "test.lane"));
        drop(lane);
        let timer = match scheduler.arm_timer(TimerSpec {
            name: "test.timer",
            module: TEST_MODULE,
            kind: &DOES_NOTHING,
            payload: TaskPayload::default(),
            first_due: scheduler
                .clock()
                .now()
                .saturating_add(NanoDuration(3_600_000_000_000)),
            period: None,
            tolerance_ns: None,
        }) {
            Ok(timer) => timer,
            Err(error) => panic!("{error}"),
        };
        let timers: TimerList = result_at_once(&registry, TaskTimerListCommand::NAME, "{}");
        assert!(
            timers
                .timers
                .iter()
                .any(|timer| timer.name == "test.timer" && timer.module == "test")
        );
        assert!(scheduler.disarm_timer(timer));
        let probe: t3dd_tasks::ProbeStatus =
            result_at_once(&registry, TaskProbeStatusCommand::NAME, "{}");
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
        level_ratio_capped: false,
        slowdown_factor_capped: false,
        main_thread_rereads: 0,
    }
}

#[test]
fn throttle_events_follow_the_fact() {
    let registry = registry(None);
    let mut events = ThrottleEvents::new(&registry);
    // Nobody listens: nothing is built, nothing is emitted.
    assert!(!events.observe(&registry, &reading(Some(true))));
    let (_topics, _sorter) = listen(
        &registry,
        &["task.throttled", "task.unthrottled"],
        TEST_LISTENER,
    )
    .unwrap_or_else(|error| panic!("{error}"));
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
        !events.observe(&registry, &reading(Some(true))),
        "back from absent, unchanged: not said again"
    );
    assert!(
        events.observe(&registry, &reading(Some(false))),
        "task.unthrottled"
    );
    assert!(
        !events.observe(&registry, &reading(Some(false))),
        "unchanged"
    );
    assert!(
        events.observe(&registry, &reading(Some(true))),
        "task.throttled again"
    );
    assert!(
        !events.observe(&registry, &reading(None)),
        "absent: nothing said"
    );
    assert!(
        events.observe(&registry, &reading(Some(false))),
        "throttled, absent, then false: task.unthrottled"
    );
}

/// The editor host, at the start of a child game, lowers the class of its frame workers
/// under the child's conductor, then gives it back at its end: by the function of the editor
/// and `apply` on real workers, the class read on their threads (amendment 25 point 9). No
/// other host reads the setting.
#[test]
fn editor_lowers_its_class_while_child_plays() {
    within(|| {
        let mut config = test_config();
        let scheduler = start(&config, &one_level(4));
        let registry = registry(Some(&scheduler));
        let sets = TaskSettingSets::default();
        for host in [HostKind::Game, HostKind::Server, HostKind::Tool] {
            assert_eq!(sets.frame_class_of(host, true), ThreadClass::Critical);
        }
        let frame_classes = |registry: &Registry| -> Vec<String> {
            let threads: ThreadList = result_at_once(registry, TaskThreadListCommand::NAME, "{}");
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
        applied(&scheduler, &config, &one_level(4));
        assert!(until(|| nudge(&scheduler)
            && frame_classes(&registry)
                .iter()
                .all(|class| class == "standard")));
        // It ends: the class comes back.
        config.frame_class = sets.frame_class_of(HostKind::Editor, false);
        applied(&scheduler, &config, &one_level(4));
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
    let simulated: WorkerRuleEntry = result_at_once(
        &registry,
        TaskTopologySimulateCommand::NAME,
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
    let plan = t3dd_topology::plan_workers(
        &topology,
        0,
        &t3dd_tasks::TaskRuleSettings::default().rules(),
    );
    assert_eq!(
        (simulated.frame, simulated.service, simulated.blocking),
        (plan.frame, plan.service, plan.blocking)
    );
    // A machine that cannot be is refused, named.
    let refused = call(
        &registry,
        CallRequest::json(
            TaskTopologySimulateCommand::NAME,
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
        let scheduler = start(&test_config(), &one_level(2));
        let registry = registry(Some(&scheduler));
        // A dry run reads the machine here and asks nothing.
        let plan = call(
            &registry,
            CallRequest::json(TaskTopologyRereadCommand::NAME, "{}").dry_run(),
        );
        assert!(plan.result_as::<Plan>().is_some(), "{:?}", plan.error);
        assert!(!scheduler.take_reread_request());
        // The call asks; the facade takes the request once.
        let asked = call(
            &registry,
            CallRequest::json(TaskTopologyRereadCommand::NAME, "{}"),
        );
        assert_eq!(asked.status, Status::Done, "{:?}", asked.error);
        assert!(scheduler.take_reread_request());
        assert!(!scheduler.take_reread_request());
    });
}

/// Rereadings closed by the host (the levels of the cores given): the dry run reads nothing
/// and says why, the call asks nothing.
#[test]
fn topology_reread_closed_reads_nothing() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(2));
        scheduler.close_rereads();
        let registry = registry(Some(&scheduler));
        let plan = call(
            &registry,
            CallRequest::json(TaskTopologyRereadCommand::NAME, "{}").dry_run(),
        );
        let Some(plan) = plan.result_as::<Plan>() else {
            panic!("the dry run gives its plan: {:?}", plan.error);
        };
        assert!(
            plan.summary.contains("never read again") && plan.changes.is_empty(),
            "{plan:?}"
        );
        let asked = call(
            &registry,
            CallRequest::json(TaskTopologyRereadCommand::NAME, "{}"),
        );
        assert_eq!(asked.status, Status::Done, "{:?}", asked.error);
        assert!(!scheduler.take_reread_request(), "no rereading asked");
    });
}

#[test]
fn realtime_audio_refusal_is_visible() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(2));
        let registry = registry(Some(&scheduler));
        let (heard, mut sorter) = listen(&registry, &["task.thread.class_refused"], TEST_LISTENER)
            .unwrap_or_else(|error| panic!("the refusals of a class heard: {error}"));
        let topic = heard[0];
        let mut events = TaskEvents::new(&registry, &scheduler);
        let thread = match scheduler.spawn_dedicated(
            DedicatedSpec {
                name: "test-sound",
                role: DedicatedRole::Peripheral { clock: false },
                class: Some(ThreadClass::RealtimeAudio),
                waited: false,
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
            let threads: ThreadList = result_at_once(&registry, TaskThreadListCommand::NAME, "{}");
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
        // The topic tells it, by the place of the thread in `task.thread.list`: the record is
        // written before the signal is raised, so the pump may see it a little later. Refusals
        // that come together are told once, with the words of the last: a worker whose class
        // the system refused just after the sound may be the one named (Linux without
        // privilege). Each event told names a thread listed refused, the sound's or one after.
        let refused_places = || -> Vec<u64> {
            let threads: ThreadList = result_at_once(&registry, TaskThreadListCommand::NAME, "{}");
            threads
                .threads
                .iter()
                .filter(|thread| thread.state == "refused")
                .map(|thread| thread.place)
                .collect()
        };
        // Until something was told and a service point tells nothing more: every refusal
        // raised by then is told.
        assert!(until(|| {
            let told_now = events.observe(&registry, &scheduler);
            told_now == 0 && !payloads(&registry, &mut sorter, topic).is_empty()
        }));
        let told = payloads(&registry, &mut sorter, topic);
        let refused = refused_places();
        assert!(refused.contains(&entry.place));
        assert!(
            told.iter().all(|words| refused.contains(&words[0])),
            "every event names a thread refused: {told:?}, {refused:?}"
        );
        // Told once: the next service point says nothing more.
        events.observe(&registry, &scheduler);
        assert_eq!(
            payloads(&registry, &mut sorter, topic).len(),
            told.len(),
            "told once"
        );
        thread.request_stop();
        assert!(until(|| thread.is_finished()));
    });
}

/// Compiles, binds and installs the graph `name` of one node `node` that panics in `slot`.
fn install_panicking(
    scheduler: &Scheduler,
    slot: GraphSlot,
    name: &'static str,
    node: &'static str,
) {
    install(
        scheduler,
        slot,
        GraphSpec::new(
            name,
            vec![NodeSpec::new(
                node,
                TEST_MODULE,
                NodeKind::Parallel(Box::new(Panics(ONE_BLOCK))),
            )],
        ),
    );
}

#[test]
fn state_topics_follow_the_scheduler() {
    within(|| {
        let mut config = test_config();
        let scheduler = start(&config, &one_level(4));
        let registry = registry(Some(&scheduler));
        let (topics, mut sorter) = listen(
            &registry,
            &[
                "task.workers.changed",
                "task.graph.installed",
                "task.system_suspended",
            ],
            TEST_LISTENER,
        )
        .unwrap_or_else(|error| panic!("the topics of the scheduler heard: {error}"));
        let mut events = TaskEvents::new(&registry, &scheduler);
        assert_eq!(events.observe(&registry, &scheduler), 0, "nothing changed");
        // One worker less: `task.workers.changed`, with the numbers applied.
        config.frame_workers = Count::Set(1);
        applied(&scheduler, &config, &one_level(4));
        assert_eq!(events.observe(&registry, &scheduler), 1);
        let workers = payloads(&registry, &mut sorter, topics[0]);
        assert_eq!(workers.len(), 1);
        assert_eq!((workers[0][0], workers[0][1]), (1, 1), "frame, service");
        // A graph installed, then a system that panics: two more topics.
        let slot = slot(&scheduler);
        install_panicking(&scheduler, slot, "test.panics", "test.failing");
        assert_eq!(events.observe(&registry, &scheduler), 1, "installed");
        let mut me = participant(&scheduler);
        run_once(&mut me, slot);
        assert_eq!(events.observe(&registry, &scheduler), 1, "suspended");
        let suspended = payloads(&registry, &mut sorter, topics[2]);
        assert_eq!(suspended.len(), 1);
        assert_eq!(suspended[0][0], u64::from(slot.index()));
        assert_eq!(
            suspended[0][3],
            name_head("test.failing"),
            "the node by its name"
        );
        // Another graph in the slot, its system that panics at rank 1, replaced before the next
        // service point: the event names no node — no rank either — never a node of the graph
        // installed after.
        install(
            &scheduler,
            slot,
            GraphSpec::new(
                "test.other",
                vec![
                    NodeSpec::new(
                        "test.other_quiet",
                        TEST_MODULE,
                        NodeKind::Parallel(Box::new(Quiet)),
                    ),
                    NodeSpec::new(
                        "test.other_failing",
                        TEST_MODULE,
                        NodeKind::Parallel(Box::new(Panics(ONE_BLOCK))),
                    ),
                ],
            ),
        );
        run_once(&mut me, slot);
        install_panicking(&scheduler, slot, "test.third", "test.third_node");
        assert_eq!(
            events.observe(&registry, &scheduler),
            2,
            "installed, suspended"
        );
        let suspended = payloads(&registry, &mut sorter, topics[2]);
        assert_eq!(suspended.len(), 2);
        assert_eq!(suspended[1][0], u64::from(slot.index()), "its slot");
        assert_eq!(
            suspended[1][1..],
            [0; 5],
            "the graph was replaced: no generation, no rank, no name"
        );
        drop(me);
    });
}

/// The time a node of the timed graph takes, in each batch or in its exclusive run: long
/// enough to be seen by any clock.
const NODE_TAKES: Duration = Duration::from_millis(1);

/// A system of four blocks over four hundred rows, each batch taking `NODE_TAKES`.
struct Timed;

impl t3dd_tasks::FrameTask for Timed {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        FOUR_BLOCKS
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: core::ops::Range<u32>) -> Result<(), TaskFault> {
        std::thread::sleep(NODE_TAKES);
        Ok(())
    }
}

/// An exclusive node taking `NODE_TAKES`.
struct TimedWhole;

impl ExclusiveTask for TimedWhole {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        std::thread::sleep(NODE_TAKES);
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The slot of the graph `name`, as `task.graph.list` writes it.
fn listed_slot(registry: &Registry, name: &str) -> String {
    let graphs: GraphList = result_at_once(registry, GraphListCommand::NAME, "{}");
    let Some(graph) = graphs.graphs.into_iter().find(|graph| graph.name == name) else {
        panic!("the graph `{name}` is listed");
    };
    graph.slot
}

#[test]
fn graph_get_gives_the_plan_and_the_time_of_each_node() {
    within(|| {
        let mut config = test_config();
        config.graph.node_timing = true;
        let scheduler = start(&config, &one_level(4));
        let registry = registry(Some(&scheduler));
        let mut me = participant(&scheduler);
        let slot = slot(&scheduler);
        install(
            &scheduler,
            slot,
            GraphSpec::new(
                "test.timed",
                vec![
                    NodeSpec::new(
                        "test.blocks",
                        TEST_MODULE,
                        NodeKind::Parallel(Box::new(Timed)),
                    ),
                    NodeSpec::new(
                        "test.whole",
                        TEST_MODULE,
                        NodeKind::Exclusive(Box::new(TimedWhole)),
                    ),
                ],
            ),
        );
        run_once(&mut me, slot);
        let args = format!("{{\"slot\":\"{}\"}}", listed_slot(&registry, "test.timed"));
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        assert!(graph.node_timing);
        let (blocks, whole) = (&graph.nodes[0], &graph.nodes[1]);
        // The plan of the last run.
        assert_eq!(
            (blocks.activity.plan_blocks, blocks.activity.plan_rows),
            (4, Some(400))
        );
        assert!(blocks.activity.batch_blocks >= 1, "{blocks:?}");
        assert!(blocks.activity.last_batches >= 1, "{blocks:?}");
        assert_eq!(
            (whole.activity.plan_blocks, whole.activity.plan_rows),
            (0, None)
        );
        // The time of each node, an exclusive one too: at least what it slept.
        let least = NanoDuration::from_duration(NODE_TAKES).0;
        assert!(
            blocks
                .activity
                .last_run_ns
                .is_some_and(|took| took >= least),
            "{blocks:?}"
        );
        assert!(
            whole.activity.last_run_ns.is_some_and(|took| took >= least),
            "{whole:?}"
        );
        // The counts of each node since the compilation: one step run, none skipped, its time
        // summed; nothing switched off.
        for node in &graph.nodes {
            assert_eq!(
                (
                    node.activity.runs,
                    node.activity.skips,
                    node.activity.switched_off
                ),
                (1, 0, false),
                "{node:?}"
            );
            assert_eq!(
                node.activity.total_ns, node.activity.last_run_ns,
                "{node:?}"
            );
        }
        let total_before = whole.activity.total_ns;
        // Off: no time, the plan still said.
        config.graph.node_timing = false;
        applied(&scheduler, &config, &one_level(4));
        run_once(&mut me, slot);
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        assert!(!graph.node_timing);
        assert!(
            graph
                .nodes
                .iter()
                .all(|node| node.activity.last_run_ns.is_none()),
            "{:?}",
            graph.nodes
        );
        assert_eq!(graph.nodes[0].activity.plan_blocks, 4);
        // A run not timed adds no time to the sum; switched off, a node says so at once.
        assert_eq!(graph.nodes[1].activity.total_ns, total_before);
        let blocks_rank = t3dd_tasks::NodeRank(graph.nodes[0].rank);
        assert_eq!(scheduler.switch_system(slot, blocks_rank, false), Ok(true));
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        let blocks = &graph.nodes[0];
        assert_eq!(
            (
                blocks.activity.runs,
                blocks.activity.skips,
                blocks.activity.switched_off
            ),
            (2, 0, true),
            "{blocks:?}"
        );
        drop(me);
    });
}

/// The plan of four blocks over four hundred rows.
const FOUR_BLOCKS: WorkPlan = WorkPlan {
    blocks: 4,
    rows: Some(400),
};

#[test]
fn a_system_suspended_shows_no_plan_of_a_run_gone() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let mut me = participant(&scheduler);
        let slot = slot(&scheduler);
        install(
            &scheduler,
            slot,
            GraphSpec::new(
                "test.plans_then_panics",
                vec![NodeSpec::new(
                    "test.failing",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(Panics(FOUR_BLOCKS))),
                )],
            ),
        );
        let args = format!(
            "{{\"slot\":\"{}\"}}",
            listed_slot(&registry, "test.plans_then_panics")
        );
        // It plans, then panics: suspended, its plan of this run said.
        run_once(&mut me, slot);
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        let node = &graph.nodes[0];
        assert!(node.activity.suspended);
        assert_eq!(
            (node.activity.plan_blocks, node.activity.plan_rows),
            (4, Some(400))
        );
        // Suspended, the next run plans nothing: no plan, no rows, no batch.
        run_once(&mut me, slot);
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        let node = &graph.nodes[0];
        assert_eq!(
            (
                node.activity.plan_blocks,
                node.activity.plan_rows,
                node.activity.batch_blocks
            ),
            (0, None, 0),
            "{node:?}"
        );
        // Timed (on by default), it ran nothing: no batch, a time of 0.
        assert!(graph.node_timing);
        assert_eq!(
            (node.activity.last_batches, node.activity.last_run_ns),
            (0, Some(0)),
            "{node:?}"
        );
        drop(me);
    });
}

/// The hold of `Held`, shared with the test: armed and released by it, held by the node.
#[derive(Default)]
struct Hold {
    armed: AtomicBool,
    held: AtomicBool,
    released: AtomicBool,
}

/// An exclusive node held, when the test arms it, until the test lets it go.
struct Held(Arc<Hold>);

impl ExclusiveTask for Held {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let hold = &self.0;
        if hold.armed.swap(false, Ordering::AcqRel) {
            hold.held.store(true, Ordering::Release);
            // Let go by the guard of the test, whatever way it ends; at most the bound of a
            // whole test, as a last resort.
            held_until(&hold.released);
        }
        std::thread::sleep(NODE_TAKES);
        Ok(ExclusiveOutcome::Continue)
    }
}

#[test]
fn node_timing_changed_during_a_run_takes_effect_at_the_next() {
    within(|| {
        let mut config = test_config();
        config.graph.node_timing = false;
        let scheduler = start(&config, &one_level(4));
        let registry = registry(Some(&scheduler));
        let mut me = participant(&scheduler);
        let slot = slot(&scheduler);
        let hold = Arc::new(Hold::default());
        // The held node, then the system after it: it writes what the system reads.
        let mut first = NodeSpec::new(
            "test.held",
            TEST_MODULE,
            NodeKind::Exclusive(Box::new(Held(Arc::clone(&hold)))),
        );
        first.access = AccessSet::new().write(AccessKey(1));
        let mut then = NodeSpec::new(
            "test.blocks",
            TEST_MODULE,
            NodeKind::Parallel(Box::new(Timed)),
        );
        then.access = AccessSet::new().read(AccessKey(1));
        install(
            &scheduler,
            slot,
            GraphSpec::new("test.toggled", vec![first, then]),
        );
        let args = format!(
            "{{\"slot\":\"{}\"}}",
            listed_slot(&registry, "test.toggled")
        );
        // A run started with `on`, the setting changed to `timing` while its first node is
        // held: the time of every node, as the start read it.
        let mut toggled = |on: bool, timing: bool| -> GraphReport {
            config.graph.node_timing = on;
            applied(&scheduler, &config, &one_level(4));
            hold.armed.store(true, Ordering::Release);
            hold.held.store(false, Ordering::Release);
            hold.released.store(false, Ordering::Release);
            let released = Lift::releasing(&hold.released);
            let ticket = match me.run_graph(slot, Band::Frame, VersionBase(0)) {
                Ok(ticket) => ticket,
                Err(error) => panic!("the run starts: {error}"),
            };
            assert!(
                until(|| hold.held.load(Ordering::Acquire)),
                "the node is held"
            );
            config.graph.node_timing = timing;
            applied(&scheduler, &config, &one_level(4));
            drop(released);
            assert!(matches!(
                me.wait(ticket),
                Ok(RunWait::Finished(RunOutcome::Done))
            ));
            result_at_once(&registry, GraphGetCommand::NAME, &args)
        };
        // Started off, turned on during the run: the run stays untimed, every node.
        let graph = toggled(false, true);
        assert_eq!((graph.node_timing, graph.last_run_timed), (true, false));
        assert!(
            graph
                .nodes
                .iter()
                .all(|node| node.activity.last_run_ns.is_none()),
            "{:?}",
            graph.nodes
        );
        // Started on, turned off during the run: the run stays timed, every node.
        let graph = toggled(true, false);
        // The setting now off, the last run timed: the answer says both.
        assert_eq!((graph.node_timing, graph.last_run_timed), (false, true));
        assert!(
            graph
                .nodes
                .iter()
                .all(|node| node.activity.last_run_ns.is_some()),
            "{:?}",
            graph.nodes
        );
        // The next, off from its start: untimed.
        run_once(&mut me, slot);
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        assert!(
            graph
                .nodes
                .iter()
                .all(|node| node.activity.last_run_ns.is_none()),
            "{:?}",
            graph.nodes
        );
        drop(me);
    });
}

/// What a switched system does in its plan.
const PLANS_FOUR: u8 = 0;
const PANICS_IN_PLAN: u8 = 1;
const PLANS_TOO_MANY: u8 = 2;
const PLANS_TOO_MANY_ROWS: u8 = 3;

/// A system that plans four blocks, panics in its plan, or plans too many blocks or rows,
/// as its switch says; its batches do nothing.
struct Switched(Arc<AtomicU8>);

impl t3dd_tasks::FrameTask for Switched {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        match self.0.load(Ordering::Acquire) {
            PANICS_IN_PLAN => panic!("the plan of the test panics"),
            PLANS_TOO_MANY => WorkPlan {
                blocks: MOST_BLOCKS + 1,
                rows: Some(400),
            },
            PLANS_TOO_MANY_ROWS => WorkPlan {
                blocks: 4,
                rows: Some(MOST_ROWS + 1),
            },
            _ => FOUR_BLOCKS,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: core::ops::Range<u32>) -> Result<(), TaskFault> {
        Ok(())
    }
}

/// An exclusive node that ends the run when the test arms it.
struct EndsWhenArmed(Arc<AtomicBool>);

impl ExclusiveTask for EndsWhenArmed {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok(if self.0.swap(false, Ordering::AcqRel) {
            ExclusiveOutcome::EndRun
        } else {
            ExclusiveOutcome::Continue
        })
    }
}

/// The plan `task.graph.get` gives for the node of rank `rank`: blocks, rows, batch.
fn plan_of(registry: &Registry, args: &str, rank: usize) -> (u32, Option<u32>, u32) {
    let graph: GraphReport = result_at_once(registry, GraphGetCommand::NAME, args);
    let Some(node) = graph.nodes.get(rank) else {
        panic!("the node {rank}: {:?}", graph.nodes);
    };
    (
        node.activity.plan_blocks,
        node.activity.plan_rows,
        node.activity.batch_blocks,
    )
}

#[test]
fn a_plan_that_panics_or_is_too_large_shows_no_plan_of_a_run_gone() {
    for mode in [PANICS_IN_PLAN, PLANS_TOO_MANY, PLANS_TOO_MANY_ROWS] {
        within(move || {
            let scheduler = start(&test_config(), &one_level(4));
            let registry = registry(Some(&scheduler));
            let mut me = participant(&scheduler);
            let slot = slot(&scheduler);
            let switch = Arc::new(AtomicU8::new(PLANS_FOUR));
            install(
                &scheduler,
                slot,
                GraphSpec::new(
                    "test.switched",
                    vec![NodeSpec::new(
                        "test.switched",
                        TEST_MODULE,
                        NodeKind::Parallel(Box::new(Switched(Arc::clone(&switch)))),
                    )],
                ),
            );
            let args = format!(
                "{{\"slot\":\"{}\"}}",
                listed_slot(&registry, "test.switched")
            );
            run_once(&mut me, slot);
            let (blocks, rows, _) = plan_of(&registry, &args, 0);
            assert_eq!((blocks, rows), (4, Some(400)));
            // Its plan panics, or plans past the most blocks or rows: no plan of this run.
            // A plan past the bounds fails the run, said by its code; a panic suspends the
            // system, the run goes on.
            switch.store(mode, Ordering::Release);
            let outcome = run_to_end(&mut me, slot);
            if mode == PANICS_IN_PLAN {
                assert_eq!(outcome, RunOutcome::Done);
            } else {
                assert!(
                    matches!(
                        outcome,
                        RunOutcome::Failed { code, .. } if code == graph_codes::GRAPH_TOO_LARGE
                    ),
                    "mode {mode}: {outcome:?}"
                );
            }
            assert_eq!(plan_of(&registry, &args, 0), (0, None, 0), "mode {mode}");
            drop(me);
        });
    }
}

#[test]
fn a_run_ended_early_shows_no_plan_for_the_nodes_it_never_reached() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let mut me = participant(&scheduler);
        let slot = slot(&scheduler);
        let end = Arc::new(AtomicBool::new(false));
        // The exclusive node, then the system after it: it writes what the system reads.
        let mut first = NodeSpec::new(
            "test.ends",
            TEST_MODULE,
            NodeKind::Exclusive(Box::new(EndsWhenArmed(Arc::clone(&end)))),
        );
        first.access = AccessSet::new().write(AccessKey(1));
        let mut then = NodeSpec::new(
            "test.after",
            TEST_MODULE,
            NodeKind::Parallel(Box::new(Switched(Arc::new(AtomicU8::new(PLANS_FOUR))))),
        );
        then.access = AccessSet::new().read(AccessKey(1));
        install(
            &scheduler,
            slot,
            GraphSpec::new("test.ended", vec![first, then]),
        );
        let args = format!("{{\"slot\":\"{}\"}}", listed_slot(&registry, "test.ended"));
        run_once(&mut me, slot);
        let (blocks, rows, _) = plan_of(&registry, &args, 1);
        assert_eq!((blocks, rows), (4, Some(400)));
        // Ended by the exclusive node: the system after it never plans.
        end.store(true, Ordering::Release);
        assert!(matches!(
            run_to_end(&mut me, slot),
            RunOutcome::Ended { .. }
        ));
        assert_eq!(plan_of(&registry, &args, 1), (0, None, 0));
        drop(me);
    });
}

/// The final node of a run of two steps: at the first, it turns the system's plan to a
/// panic and plays the step again; at the second, it finishes.
struct RepeatsOnce {
    switch: Arc<AtomicU8>,
    repeated: AtomicBool,
}

impl ExclusiveTask for RepeatsOnce {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok(if self.repeated.swap(true, Ordering::AcqRel) {
            ExclusiveOutcome::Finish
        } else {
            self.switch.store(PANICS_IN_PLAN, Ordering::Release);
            ExclusiveOutcome::RepeatStep
        })
    }
}

#[test]
fn a_plan_of_a_step_gone_is_not_shown_after_a_panic_in_the_next() {
    within(|| {
        let scheduler = start(&test_config(), &one_level(4));
        let registry = registry(Some(&scheduler));
        let mut me = participant(&scheduler);
        let slot = slot(&scheduler);
        let switch = Arc::new(AtomicU8::new(PLANS_FOUR));
        // The system, then the final node after it: it reads what the system writes.
        let mut system = NodeSpec::new(
            "test.planned_then_panics",
            TEST_MODULE,
            NodeKind::Parallel(Box::new(Switched(Arc::clone(&switch)))),
        );
        system.access = AccessSet::new().write(AccessKey(2));
        let mut last = NodeSpec::new(
            "test.repeats_once",
            TEST_MODULE,
            NodeKind::Exclusive(Box::new(RepeatsOnce {
                switch: Arc::clone(&switch),
                repeated: AtomicBool::new(false),
            })),
        );
        last.access = AccessSet::new().read(AccessKey(2));
        install(
            &scheduler,
            slot,
            GraphSpec::new("test.two_steps", vec![system, last]),
        );
        let args = format!(
            "{{\"slot\":\"{}\"}}",
            listed_slot(&registry, "test.two_steps")
        );
        // The first step plans four blocks and runs them; the second panics in its plan.
        run_once(&mut me, slot);
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        let node = &graph.nodes[0];
        assert!(node.activity.suspended, "{node:?}");
        assert!(
            node.activity.last_batches >= 1,
            "the first step ran: {node:?}"
        );
        assert_eq!(
            (
                node.activity.plan_blocks,
                node.activity.plan_rows,
                node.activity.batch_blocks
            ),
            (0, None, 0),
            "no plan of the first step: {node:?}"
        );
        drop(me);
    });
}

#[test]
fn a_graph_installed_again_is_not_said_timed_before_it_runs() {
    within(|| {
        let mut config = test_config();
        config.graph.node_timing = true;
        let scheduler = start(&config, &one_level(4));
        let registry = registry(Some(&scheduler));
        let mut me = participant(&scheduler);
        let slot = slot(&scheduler);
        let timed = || {
            GraphSpec::new(
                "test.reinstalled",
                vec![NodeSpec::new(
                    "test.blocks",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(Timed)),
                )],
            )
        };
        install(&scheduler, slot, timed());
        run_once(&mut me, slot);
        let args = format!(
            "{{\"slot\":\"{}\"}}",
            listed_slot(&registry, "test.reinstalled")
        );
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        assert!(graph.last_run_timed);
        // Installed again in the same slot, not run yet: its nodes have no time, and the
        // answer does not say the last run timed.
        install(&scheduler, slot, timed());
        let graph: GraphReport = result_at_once(&registry, GraphGetCommand::NAME, &args);
        assert!(
            graph
                .nodes
                .iter()
                .all(|node| node.activity.last_run_ns.is_none()),
            "{:?}",
            graph.nodes
        );
        assert!(!graph.last_run_timed);
        drop(me);
    });
}
