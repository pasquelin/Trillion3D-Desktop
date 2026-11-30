//! The host of the modules: the order of the start and of the stop, a start that fails, the
//! switches asked by the commands, what a stop leaves, the trim.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use super::common::{
    DIRECTORY, Fault, Log, Outcome, Step, TRACK, WITNESS_SYSTEM, Witness, commands, install_launch,
    prepared_host, present, scheduler, serve, serve_with, settings_service, values, witness, world,
};
use super::offers::{Offerer, Seen, Taker};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::MonotonicClock;
use t3dd_command::{JobPriority, JobStep};
use t3dd_ecs::World;
use t3dd_module::{
    ChangeCause, LeftOver, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState,
    PresentModule, ServeReport, ServiceContext, Switch, codes,
};
use t3dd_tasks::{Band, JobTraits, LaneSpec, SteppedJob, TaskContext, TaskError, TaskOpener};

static ORDER_LOG: Log = Log::new();
static BASE: Witness = witness("base", &ORDER_LOG);
static NET: Witness = witness("net", &ORDER_LOG);
static AUDIO: Witness = witness("audio", &ORDER_LOG);
static VOICE: Witness = witness("voice", &ORDER_LOG);
static P_BASE: PresentModule = present("base", &[], &BASE);
static P_NET: PresentModule = present("net", &["base"], &NET);
static P_AUDIO: PresentModule = present("audio", &[], &AUDIO);
static P_VOICE: PresentModule = present("voice", &["net", "audio"], &VOICE);
/// Out of order, as no generated list would write them: the host sorts.
static ORDER_SET: [&PresentModule; 4] = [&P_VOICE, &P_BASE, &P_AUDIO, &P_NET];

/// The order of the start, by rank then name, and of the stop, its reverse, the same at each of
/// 100 launches whose preparations end in an order drawn at each launch.
#[test]
fn start_order_holds_over_a_hundred_launches() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    for launch in 0..100 {
        ORDER_LOG.restart(launch);
        let mut host = prepared_host(&ORDER_SET, true, &scheduler, &commands)?;
        let mut world = world()?;
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut world,
        };
        install_launch(&mut host, &mut ctx)?;
        assert_eq!(
            ORDER_LOG.of(Step::Install),
            ["audio", "base", "net", "voice"]
        );
        let names: Vec<&str> = host.declarations().map(|(name, _)| name.0).collect();
        assert_eq!(names, ["audio", "base", "net", "voice"]);
        assert_eq!(host.state_of("voice"), Some(ModuleState::On));
        let left = host.stop_all(&mut ctx, ChangeCause::HostStop);
        assert!(left.is_empty());
        assert_eq!(ORDER_LOG.of(Step::Stop), ["voice", "net", "base", "audio"]);
        assert_eq!(host.state_of("base"), Some(ModuleState::Off));
    }
    scheduler.stop();
    Ok(())
}

static FAIL_LOG: Log = Log::new();
static FIRST: Witness = witness("first", &FAIL_LOG);
static SECOND: Witness = witness("second", &FAIL_LOG);
static BROKEN: Witness = Witness {
    fault: Fault::Install,
    ..witness("third", &FAIL_LOG)
};
static P_FIRST: PresentModule = present("first", &[], &FIRST);
static P_SECOND: PresentModule = present("second", &["first"], &SECOND);
static P_BROKEN: PresentModule = present("third", &["second"], &BROKEN);
static FAIL_SET: [&PresentModule; 3] = [&P_FIRST, &P_SECOND, &P_BROKEN];

/// A launch whose third installation fails: that module alone goes off, the resource its
/// installation registered removed and its life closed, recorded off by a failure; the two
/// it requires, installed before it, run on.
#[test]
fn a_failed_installation_turns_only_its_module_off() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    FAIL_LOG.restart(1);
    let mut host = prepared_host(&FAIL_SET, true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let report = serve(&mut host, &mut ctx);
    assert_eq!((report.installed, report.failed), (2, 1));
    assert_eq!(FAIL_LOG.of(Step::Install), ["first", "second", "third"]);
    assert!(FAIL_LOG.of(Step::Stop).is_empty());
    assert_eq!(host.state_of("third"), Some(ModuleState::Off));
    for name in ["first", "second"] {
        assert_eq!(host.state_of(name), Some(ModuleState::On));
    }
    let mut changes = Vec::new();
    host.board()
        .history()
        .read_after(0, |_, change| changes.push(change));
    let last = changes.last().ok_or("no change recorded")?;
    assert_eq!((last.place, last.cause), (2, ChangeCause::Failure));
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

static PREPARE_LOG: Log = Log::new();
static UNPREPARED: Witness = Witness {
    fault: Fault::Prepare,
    ..witness("unprepared", &PREPARE_LOG)
};
static P_UNPREPARED: PresentModule = present("unprepared", &[], &UNPREPARED);

/// A preparation that fails: the start fails, naming the module; nothing is installed.
#[test]
fn failed_preparation_installs_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    PREPARE_LOG.restart(2);
    let Err(error) = prepared_host(&[&P_UNPREPARED], true, &scheduler, &commands) else {
        return Err("a start whose preparation fails succeeded".into());
    };
    assert_eq!(error.code, codes::STEP_FAILED);
    assert!(error.to_string().contains("unprepared"));
    assert!(PREPARE_LOG.of(Step::Install).is_empty());
    scheduler.stop();
    Ok(())
}

static PANIC_LOG: Log = Log::new();
static PANICKING: Witness = Witness {
    fault: Fault::PreparePanics,
    ..witness("panicking", &PANIC_LOG)
};
static P_PANICKING: PresentModule = present("panicking", &[], &PANICKING);
static AFTER_PANIC: Witness = witness("after_panic", &PANIC_LOG);
static P_AFTER_PANIC: PresentModule = present("after_panic", &[], &AFTER_PANIC);

/// A preparation that panics: the start fails, naming the module; the one worker of service that ran it lives on — the next preparation runs
/// on it — and the scheduler stops.
#[test]
fn panicking_preparation_fails_the_start() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    PANIC_LOG.restart(4);
    let Err(error) = prepared_host(&[&P_PANICKING], true, &scheduler, &commands) else {
        return Err("a start whose preparation panics succeeded".into());
    };
    assert_eq!(error.code, codes::STEP_FAILED);
    assert!(error.to_string().contains("panicking"), "{error}");
    prepared_host(&[&P_AFTER_PANIC], true, &scheduler, &commands)?;
    assert_eq!(PANIC_LOG.of(Step::Prepare), ["panicking", "after_panic"]);
    scheduler.stop();
    Ok(())
}

/// A job that holds the one worker of service until the scheduler stops: it opens and closes a
/// lane until the opening is refused, and tells when it began.
struct HoldsTheWorker {
    opener: TaskOpener,
    began: Arc<AtomicBool>,
}

impl SteppedJob for HoldsTheWorker {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        self.began.store(true, Ordering::Release);
        let probe = LaneSpec {
            name: "test.holds_the_worker",
            max_concurrent: NonZeroU32::MIN,
            capacity: NonZeroU32::MIN,
            band: Band::Deferred,
        };
        while !matches!(self.opener.open_lane(probe), Err(TaskError::Stopping)) {
            std::thread::yield_now();
        }
        JobStep::Done
    }
}

static QUEUED_LOG: Log = Log::new();
static QUEUED: Witness = witness("queued", &QUEUED_LOG);
static P_QUEUED: PresentModule = present("queued", &[], &QUEUED);

/// A preparation still queued when the scheduler stops — its one worker of service held until
/// then, the registry of the commands running its jobs on that scheduler, as in a game — falls
/// with the tables of the scheduler: its guard gives « interrupted », which the host takes at
/// its next service; the module goes back off, and never prepared.
#[test]
fn a_queued_preparation_falls_at_scheduler_stop() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    commands.set_runner(Box::new(scheduler.job_runner(Arc::downgrade(&commands))));
    let mut host = prepared_host(&[&P_QUEUED], false, &scheduler, &commands)?;
    let began = Arc::new(AtomicBool::new(false));
    let blocking = JobTraits {
        priority: JobPriority::Normal,
        blocking: true,
    };
    scheduler.job_spawner().spawn_job(
        Box::new(HoldsTheWorker {
            opener: scheduler.task_opener(),
            began: Arc::clone(&began),
        }),
        blocking,
    )?;
    while !began.load(Ordering::Acquire) {
        std::thread::yield_now();
    }
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let on = Switch {
        on: true,
        cascade: false,
        dry_run: false,
        invocation: 9,
    };
    host.board().request("queued", on)?;
    serve(&mut host, &mut ctx);
    assert_eq!(host.state_of("queued"), Some(ModuleState::Starting));
    let stopper = std::thread::spawn(move || scheduler.stop());
    if stopper.join().is_err() {
        return Err("the stop of the scheduler panicked".into());
    }
    let report = serve(&mut host, &mut ctx);
    assert_eq!(report.failed, 1, "{report:?}");
    assert_eq!(host.state_of("queued"), Some(ModuleState::Off));
    assert!(QUEUED_LOG.of(Step::Prepare).is_empty());
    Ok(())
}

/// `declare` gives the same value at each call, its systems included.
#[test]
fn declare_replays_identically() -> Outcome {
    let first = BASE.declare()?;
    let again = BASE.declare()?;
    assert!(first.same_as(&again));
    assert_eq!(first.systems().len(), 1);
    assert!(!first.same_as(&ModuleDeclarations::new()));
    let mut one_more = BASE.declare()?;
    one_more.system(&WITNESS_SYSTEM);
    assert!(!first.same_as(&one_more), "a system more is another value");
    Ok(())
}

/// A requirement that loops, or names a module absent, is refused at the declaration.
#[test]
fn requirements_unknown_or_looping_refused() {
    static P_LOOP_A: PresentModule = present("loop_a", &["loop_b"], &BASE);
    static P_LOOP_B: PresentModule = present("loop_b", &["loop_a"], &NET);
    static P_ALONE: PresentModule = present("alone", &["missing"], &AUDIO);
    let looping = ModuleHost::declare(
        &[&P_LOOP_A, &P_LOOP_B],
        DIRECTORY,
        values(),
        MonotonicClock::start(),
    );
    assert_eq!(
        looping.err().map(|error| error.code),
        Some(codes::REQUIRES_CYCLE)
    );
    let unknown = ModuleHost::declare(&[&P_ALONE], DIRECTORY, values(), MonotonicClock::start());
    let text = unknown
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(text.contains("missing") && text.contains("alone"), "{text}");
}

static RESTART_LOG: Log = Log::new();
/// The resources of the pulse witness taken out of the world.
static PULSE_REMOVED: AtomicUsize = AtomicUsize::new(0);
/// The resources of the leaky witness taken out of the world.
static LEAKY_REMOVED: AtomicUsize = AtomicUsize::new(0);

fn remove_pulse(_world: &mut World) -> bool {
    PULSE_REMOVED.fetch_add(1, Ordering::Relaxed);
    true
}

fn remove_leaky(_world: &mut World) -> bool {
    LEAKY_REMOVED.fetch_add(1, Ordering::Relaxed);
    true
}

static PULSE: Witness = Witness {
    remove: remove_pulse,
    ..witness("pulse", &RESTART_LOG)
};
static LEAKY: Witness = Witness {
    fault: Fault::Leaves,
    remove: remove_leaky,
    ..witness("leaky", &RESTART_LOG)
};
static P_PULSE: PresentModule = present("pulse", &[], &PULSE);
static P_LEAKY: PresentModule = present("leaky", &[], &LEAKY);

/// Whether the systems of the module `name` play: its flag of presence, which each of its
/// nodes carries.
fn present_now(host: &ModuleHost, name: &str) -> bool {
    host.presence(name)
        .is_some_and(t3dd_tasks::ModulePresence::is_present)
}

/// Switches `name` by the board, then serves until it reaches `state`, its preparation running
/// in the background: what the host had to remove after a stop.
fn switch_and_serve(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    name: &str,
    on: bool,
) -> Outcome<LeftOver> {
    let switch = Switch {
        on,
        cascade: false,
        dry_run: false,
        invocation: 7,
    };
    host.board().request(name, switch)?;
    let wanted = if on {
        ModuleState::On
    } else {
        ModuleState::Off
    };
    let mut left = LeftOver::default();
    while host.state_of(name) != Some(wanted) {
        left = left.with(serve(host, ctx).left_over);
        std::thread::yield_now();
    }
    Ok(left)
}

/// A witness stopped and started again a hundred times leaves nothing: its record is empty
/// after each stop, and its systems leave the step with it; a witness that gives nothing back
/// at its stop has its resource removed by the host, which says so.
#[test]
fn module_restart_leaves_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    RESTART_LOG.restart(3);
    let mut host = prepared_host(&[&P_PULSE, &P_LEAKY], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    for _ in 0..100 {
        let left = switch_and_serve(&mut host, &mut ctx, "pulse", false)?;
        assert!(left.is_empty(), "{left:?}");
        assert!(
            !present_now(&host, "pulse") && present_now(&host, "leaky"),
            "only the systems of the leaky witness, still on, play"
        );
        switch_and_serve(&mut host, &mut ctx, "pulse", true)?;
    }
    let left = switch_and_serve(&mut host, &mut ctx, "leaky", false)?;
    assert_eq!(
        left,
        LeftOver {
            resources: 1,
            ..LeftOver::default()
        }
    );
    assert_eq!(RESTART_LOG.of(Step::Stop).len(), 101);
    // The pulse witness took its resource out itself at each stop; the host took the leaky
    // one's.
    assert_eq!(PULSE_REMOVED.load(Ordering::Relaxed), 100);
    assert_eq!(LEAKY_REMOVED.load(Ordering::Relaxed), 1);
    scheduler.stop();
    Ok(())
}

static SWITCH_LOG: Log = Log::new();
static ROOT: Witness = witness("root", &SWITCH_LOG);
static LEAF: Witness = witness("leaf", &SWITCH_LOG);
static P_ROOT: PresentModule = present("root", &[], &ROOT);
static P_LEAF: PresentModule = present("leaf", &["root"], &LEAF);

/// A module switched on brings what it requires; switched off while a module on requires it,
/// it is refused with that module named, unless the cascade is asked; a module off has no
/// system and is skipped by the trim; the history says each change and its command.
#[test]
fn switches_follow_requirements() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    SWITCH_LOG.restart(4);
    let mut host = prepared_host(&[&P_ROOT, &P_LEAF], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(host.state_of("leaf"), Some(ModuleState::Off));
    assert!(!present_now(&host, "root") && !present_now(&host, "leaf"));
    switch_and_serve(&mut host, &mut ctx, "leaf", true)?;
    assert_eq!(host.state_of("root"), Some(ModuleState::On));
    assert_eq!(SWITCH_LOG.of(Step::Install), ["root", "leaf"]);
    let refused = host.board().request(
        "root",
        Switch {
            on: false,
            cascade: false,
            dry_run: false,
            invocation: 8,
        },
    );
    let text = refused
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        text.contains("module.required") && text.contains("leaf"),
        "{text}"
    );
    let planned = host.board().request(
        "root",
        Switch {
            on: false,
            cascade: true,
            dry_run: true,
            invocation: 9,
        },
    )?;
    assert_eq!(
        planned.iter().map(|name| name.0).collect::<Vec<_>>(),
        ["leaf", "root"]
    );
    assert_eq!(host.state_of("root"), Some(ModuleState::On));
    let mut report = TrimReport::new();
    host.trim(TrimScope::All, &mut report, None);
    assert_eq!(SWITCH_LOG.of(Step::Trim), ["root", "leaf"]);
    host.board().request(
        "root",
        Switch {
            on: false,
            cascade: true,
            dry_run: false,
            invocation: 10,
        },
    )?;
    let served = serve(&mut host, &mut ctx);
    assert_eq!(served.stopped, 2);
    assert_eq!(SWITCH_LOG.of(Step::Stop), ["leaf", "root"]);
    host.trim(TrimScope::All, &mut report, None);
    assert_eq!(
        SWITCH_LOG.of(Step::Trim).len(),
        2,
        "a module off is not trimmed"
    );
    assert!(!present_now(&host, "root") && !present_now(&host, "leaf"));
    let mut changes = Vec::new();
    host.board()
        .history()
        .read_after(0, |_, change| changes.push(change));
    let last = changes.last().ok_or("no change recorded")?;
    assert_eq!(last.cause, ChangeCause::Command { invocation: 10 });
    scheduler.stop();
    Ok(())
}

static REST_LOG: Log = Log::new();
static IDLE: Witness = witness("idle", &REST_LOG);
static P_IDLE: PresentModule = present("idle", &[], &IDLE);
static REST_SEEN: Seen = Seen::new();
static REST_OFFERER: Offerer = Offerer { seen: &REST_SEEN };
static REST_TAKER: Taker = Taker {
    from: "rest_ring",
    seen: &REST_SEEN,
    on_thread: false,
};
static P_REST_OFFERER: PresentModule = present("rest_ring", &[], &REST_OFFERER);
static P_REST_TAKER: PresentModule = present("rest_window", &["rest_ring"], &REST_TAKER);

/// Node S3 with nothing asked, no preparation ended, no set changed and no fact moved, in a
/// host that holds an offer taken by the module that requires it: no allocation, a thousand
/// times over, without the settings service and lent it.
#[test]
fn serving_at_rest_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    REST_LOG.restart(5);
    let mut host = prepared_host(
        &[&P_IDLE, &P_REST_OFFERER, &P_REST_TAKER],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(
        REST_SEEN.found().len(),
        1,
        "the taker holds the lease of its offer"
    );
    let mut served = ServeReport::default();
    let counted = allocation_counter::measure(|| {
        for _ in 0..1_000 {
            served = serve(&mut host, &mut ctx);
        }
    });
    assert_eq!(counted.count_total, 0);
    assert_eq!(served, ServeReport::default());
    // Lent the settings service, as every lot of the main track is: no set changed, no fact
    // moved, nothing allocated either.
    let mut service = settings_service(&[], &[], t3dd_settings::FactSet::new(), &[])?;
    serve_with(&mut host, &mut ctx, &mut service);
    let counted = allocation_counter::measure(|| {
        for _ in 0..1_000 {
            served = serve_with(&mut host, &mut ctx, &mut service);
        }
    });
    assert_eq!(counted.count_total, 0);
    assert_eq!(served, ServeReport::default());
    scheduler.stop();
    Ok(())
}

static BRITTLE_LOG: Log = Log::new();
static BRITTLE: Witness = Witness {
    fault: Fault::Prepare,
    ..witness("brittle", &BRITTLE_LOG)
};
static CHILD: Witness = witness("child", &BRITTLE_LOG);
static P_BRITTLE: PresentModule = present("brittle", &[], &BRITTLE);
static P_CHILD: PresentModule = present("child", &["brittle"], &CHILD);

/// Fixed (structure): the service points the test of a failed requirement serves at most, far
/// more than two preparations take; a host that waits for a requirement that failed never ends.
const MOST_SERVICE_POINTS: u32 = 10_000_000;

/// A module switched on whose requirement fails its preparation does not wait for it: both end
/// off, nothing is installed.
#[test]
fn a_failed_requirement_leaves_its_dependents_off() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    BRITTLE_LOG.restart(6);
    let mut host = prepared_host(&[&P_BRITTLE, &P_CHILD], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.board().request(
        "child",
        Switch {
            on: true,
            cascade: false,
            dry_run: false,
            invocation: 11,
        },
    )?;
    let off = |host: &ModuleHost, name| host.state_of(name) == Some(ModuleState::Off);
    let mut served = 0_u32;
    while !(off(&host, "brittle") && off(&host, "child")) {
        served += 1;
        if served > MOST_SERVICE_POINTS {
            return Err("the dependent waits for a requirement that failed".into());
        }
        serve(&mut host, &mut ctx);
        std::thread::yield_now();
    }
    assert!(BRITTLE_LOG.of(Step::Install).is_empty());
    scheduler.stop();
    Ok(())
}

/// A module that gives the capabilities `gives` and withholds `withholds` at its installation.
struct Capable {
    gives: &'static [&'static str],
    withholds: &'static str,
}

impl ModuleDefinition for Capable {
    fn declare(&self) -> Result<ModuleDeclarations, t3dd_base::EngineError> {
        let mut declared = ModuleDeclarations::new();
        for &capability in self.gives {
            declared.capability(capability);
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut t3dd_module::PrepareContext<'_>,
    ) -> Result<Box<dyn t3dd_module::PreparedModule>, t3dd_base::EngineError> {
        Ok(Box::new(Capable {
            gives: self.gives,
            withholds: self.withholds,
        }))
    }
}

impl t3dd_module::PreparedModule for Capable {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        output: &mut t3dd_module::StartOutput,
    ) -> Result<Box<dyn t3dd_module::RunningModule>, t3dd_base::EngineError> {
        output.withhold_capability(self.withholds);
        Ok(self)
    }
}

impl t3dd_module::RunningModule for Capable {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut t3dd_module::StopContext<'_>) {}
}

/// The capabilities the capable modules of the tests give.
const GIVEN_CAPABILITIES: &[&str] = &["gpu", "audio_device"];

static WITHHOLDING: Capable = Capable {
    gives: GIVEN_CAPABILITIES,
    withholds: "gpu",
};
static P_WITHHOLDING: PresentModule = present("withholding", &[], &WITHHOLDING);
static OVERREACHING: Capable = Capable {
    gives: GIVEN_CAPABILITIES,
    withholds: "window",
};
static P_OVERREACHING: PresentModule = present("overreaching", &[], &OVERREACHING);

/// A capability withheld by an installation is not among those the modules installed give;
/// the others are, while the module runs and no longer once it stopped. Withholding one the
/// module does not give fails its installation.
#[test]
fn a_withheld_capability_is_absent() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_WITHHOLDING], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let mut given = Vec::new();
    host.capabilities(&mut given);
    assert_eq!(given, ["audio_device"]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    given.clear();
    host.capabilities(&mut given);
    assert!(given.is_empty(), "{given:?}");

    let mut host = prepared_host(&[&P_OVERREACHING], true, &scheduler, &commands)?;
    let report = serve(&mut host, &mut ctx);
    assert_eq!((report.installed, report.failed), (0, 1));
    assert_eq!(host.state_of("overreaching"), Some(ModuleState::Off));
    scheduler.stop();
    Ok(())
}

static MISTYPED: Capable = Capable {
    gives: &["gpu", "gpus"],
    withholds: "gpu",
};
static P_MISTYPED: PresentModule = present("mistyped", &[], &MISTYPED);

/// A capability declared that no host has — a name mistyped — refuses the launch, naming the
/// module and the name.
#[test]
fn an_unknown_capability_is_refused_at_launch() {
    let refused = ModuleHost::declare(&[&P_MISTYPED], DIRECTORY, values(), MonotonicClock::start())
        .err()
        .map(|error| (error.code, error.to_string()));
    let Some((code, text)) = refused else {
        panic!("a capability no host has was accepted");
    };
    assert_eq!(code, codes::CAPABILITY_UNKNOWN);
    assert!(text.contains("mistyped") && text.contains("gpus"), "{text}");
}
