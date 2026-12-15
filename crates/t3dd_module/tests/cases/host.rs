//! The host of the modules: the order of the start and of the stop, a start that fails, the
//! switches asked by the commands, what a stop leaves, the trim.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use t3dd_base::test_support::Outcome;

use super::common::{
    DIRECTORY, Fault, Heard, Log, Step, WITNESS_SYSTEM, Witness, ask, behind, closed,
    command_settings, commands, head_of, history, host_facts, install_launch, prepared_host,
    present, present_now, said_host, scheduler, scheduler_of_two_services,
    scheduler_refusing_preparations, serve, serve_with, settings_service, switch_and_serve,
    switch_of, until, values, witness, world,
};
use super::offers::{Keeps, Offerer, Seen, Taker};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock, TrackId};
use t3dd_command::{Capabilities, JobPriority, JobStep, RegistryBuilder};
use t3dd_ecs::World;
use t3dd_module::{
    ChangeCause, LeftOver, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState,
    PrepareContext, PreparedModule, PresentModule, RunningModule, ServeReport, ServiceContext,
    StartOutput, codes,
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
/// 100 launches whose preparations, two at once, last lengths drawn at each launch.
#[test]
fn start_order_holds_over_a_hundred_launches() -> Outcome {
    let scheduler = scheduler_of_two_services()?;
    let commands = commands()?;
    for launch in 0..100 {
        ORDER_LOG.restart(launch);
        let mut host = prepared_host(&ORDER_SET, true, &scheduler, &commands)?;
        let mut world = world()?;
        let mut ctx = ServiceContext {
            track: TrackId::MAIN,
            world: &mut world,
            output: None,
        };
        install_launch(&mut host, &mut ctx)?;
        assert_eq!(
            ORDER_LOG.of(Step::Install),
            ["audio", "base", "net", "voice"]
        );
        let names: Vec<&str> = host.declarations().map(|(name, _)| name.0).collect();
        assert_eq!(names, ["audio", "base", "net", "voice"]);
        assert_eq!(host.board().state_of("voice"), Some(ModuleState::On));
        let left = host.stop_all(&mut ctx, ChangeCause::HostStop);
        assert!(left.is_empty());
        assert_eq!(ORDER_LOG.of(Step::Stop), ["voice", "net", "base", "audio"]);
        assert_eq!(host.board().state_of("base"), Some(ModuleState::Off));
        assert!(closed(host), "launch {launch}: the host kept its board");
    }
    scheduler.stop();
    Ok(())
}

/// A witness whose preparation waits until the witness `after` of the same log prepared: it
/// ends after it, whatever their order.
struct Trailing {
    witness: Witness,
    after: &'static str,
}

impl ModuleDefinition for Trailing {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        self.witness.declare()
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let log = self.witness.log;
        if !until(|| log.of(Step::Prepare).contains(&self.after)) {
            return Err(EngineError::new(
                codes::STEP_FAILED,
                t3dd_base::message!("the witness it trails never prepared"),
            ));
        }
        self.witness.prepare(context)
    }
}

static TRAIL_LOG: Log = Log::new();
static TRAILING: Trailing = Trailing {
    witness: witness("a_trailing", &TRAIL_LOG),
    after: "b_leading",
};
static LEADING: Witness = witness("b_leading", &TRAIL_LOG);
static P_TRAILING: PresentModule = present("a_trailing", &[], &TRAILING);
static P_LEADING: PresentModule = present("b_leading", &[], &LEADING);

/// Two modules of one rank whose preparations end against the order of their names, on two
/// workers of service, are installed in that order all the same.
#[test]
fn installation_follows_the_order_not_the_end_of_the_preparations() -> Outcome {
    let scheduler = scheduler_of_two_services()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_LEADING, &P_TRAILING], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(TRAIL_LOG.of(Step::Prepare), ["b_leading", "a_trailing"]);
    assert_eq!(TRAIL_LOG.of(Step::Install), ["a_trailing", "b_leading"]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static FAIL_LOG: Log = Log::new();
static FIRST: Witness = witness("first", &FAIL_LOG);
static SECOND: Witness = witness("second", &FAIL_LOG);
/// The resources of the broken witness taken out of the world.
static BROKEN_REMOVED: AtomicUsize = AtomicUsize::new(0);

fn remove_broken(_world: &mut World) -> bool {
    BROKEN_REMOVED.fetch_add(1, Ordering::Relaxed);
    true
}

static BROKEN: Witness = Witness {
    fault: Fault::Install,
    remove: remove_broken,
    ..witness("third", &FAIL_LOG)
};
static P_FIRST: PresentModule = present("first", &[], &FIRST);
static P_SECOND: PresentModule = present("second", &["first"], &SECOND);
static P_BROKEN: PresentModule = present("third", &["second"], &BROKEN);
static FAIL_SET: [&PresentModule; 3] = [&P_FIRST, &P_SECOND, &P_BROKEN];

/// A launch whose third installation fails: that module alone goes off, the resource its
/// installation registered removed by the host, recorded off by a failure and said failed with
/// the code of its installation; the two it requires, installed before it, run on.
#[test]
fn a_failed_installation_turns_only_its_module_off() -> Outcome {
    let scheduler = scheduler()?;
    FAIL_LOG.restart(1);
    let (mut host, commands) = said_host(&FAIL_SET, true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let report = serve(&mut host, &mut ctx);
    assert_eq!((report.installed, report.failed), (2, 1));
    assert_eq!(FAIL_LOG.of(Step::Install), ["first", "second", "third"]);
    assert!(FAIL_LOG.of(Step::Stop).is_empty());
    assert_eq!(
        BROKEN_REMOVED.load(Ordering::Relaxed),
        1,
        "its resource left"
    );
    let said: Vec<[u64; 4]> = heard
        .said(&commands)
        .iter()
        .map(|(_, words)| [words[0], words[1], words[2], words[3]])
        .collect();
    assert_eq!(
        said,
        [[2, head_of("third"), 0, head_of("witness.failed")]],
        "the launch asked it, with no invocation"
    );
    assert_eq!(host.board().state_of("third"), Some(ModuleState::Off));
    for name in ["first", "second"] {
        assert_eq!(host.board().state_of(name), Some(ModuleState::On));
    }
    let changes = history(&host);
    let last = changes.last().ok_or("no change recorded")?;
    assert_eq!(*last, (2, ChangeCause::Failure));
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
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

/// A preparation that panics: the start fails, naming the module; the one worker of service
/// that ran it lives on — the next preparation runs on it — and the scheduler stops.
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
    // The worker runs a job again: the next preparation cannot wait without end.
    assert!(
        behind(&scheduler)?,
        "the worker of service died with the panic"
    );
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
        indivisible: false,
        preparation: false,
    };
    scheduler.job_spawner().spawn_job(
        Box::new(HoldsTheWorker {
            opener: scheduler.task_opener(),
            began: Arc::clone(&began),
        }),
        blocking,
    )?;
    assert!(
        until(|| began.load(Ordering::Acquire)),
        "the holding job never ran"
    );
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "queued", true, 9)?;
    serve(&mut host, &mut ctx);
    assert_eq!(host.board().state_of("queued"), Some(ModuleState::Starting));
    let stopper = std::thread::spawn(move || scheduler.stop());
    if stopper.join().is_err() {
        return Err("the stop of the scheduler panicked".into());
    }
    let report = serve(&mut host, &mut ctx);
    assert_eq!(report.failed, 1, "{report:?}");
    assert_eq!(host.board().state_of("queued"), Some(ModuleState::Off));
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

/// A module given twice in the modules present is refused at the declaration, by its own
/// message: never as a name its declarations would give twice.
#[test]
fn a_module_given_twice_is_refused() {
    let refused = ModuleHost::declare(
        &[&P_BASE, &P_AUDIO, &P_BASE],
        DIRECTORY,
        values(),
        MonotonicClock::start(),
    );
    let Err(error) = refused else {
        panic!("a module given twice was declared");
    };
    assert_eq!(error.code, codes::DECLARED_TWICE);
    assert!(
        error
            .to_string()
            .contains("the module base is given twice in the modules present"),
        "{error}"
    );
}

/// A module present whose name is empty is refused at the declaration: the empty name means
/// no module, and the host is not born.
#[test]
fn an_empty_module_name_is_refused() {
    static P_NAMELESS: PresentModule = present("", &[], &BASE);
    let refused = ModuleHost::declare(&[&P_NAMELESS], DIRECTORY, values(), MonotonicClock::start());
    let Err(error) = refused else {
        panic!("a module with an empty name was declared");
    };
    assert_eq!(error.code, codes::NAME_EMPTY);
    assert!(error.to_string().contains("empty name"), "{error}");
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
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
    assert!(closed(host), "the host kept its board");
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(host.board().state_of("leaf"), Some(ModuleState::Off));
    assert!(!present_now(&host, "root") && !present_now(&host, "leaf"));
    switch_and_serve(&mut host, &mut ctx, "leaf", true)?;
    assert_eq!(host.board().state_of("root"), Some(ModuleState::On));
    assert_eq!(SWITCH_LOG.of(Step::Install), ["root", "leaf"]);
    // The dry run refuses with the dependent named; the request itself is refused by the host
    // at its pass, and nothing stops.
    let text = host
        .board()
        .plan("root", switch_of(false, false, 8))
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        text.contains("module.required") && text.contains("leaf"),
        "{text}"
    );
    ask(&host, "root", false, 8)?;
    assert_eq!(serve(&mut host, &mut ctx).stopped, 0);
    let planned = host.board().plan("root", switch_of(false, true, 9))?;
    assert_eq!(
        planned.iter().map(|name| name.0).collect::<Vec<_>>(),
        ["leaf", "root"]
    );
    assert_eq!(host.board().state_of("root"), Some(ModuleState::On));
    let mut report = TrimReport::new();
    host.trim(TrimScope::All, &mut report, None);
    assert_eq!(SWITCH_LOG.of(Step::Trim), ["root", "leaf"]);
    drop(host.board().request("root", switch_of(false, true, 10))?);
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
    let changes = history(&host);
    let last = changes.last().ok_or("no change recorded")?;
    assert_eq!(last.1, ChangeCause::Command { invocation: 10 });
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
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
    keeps: Keeps::Running,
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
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
    assert!(closed(host), "the host kept its board");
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "child", true, 11)?;
    let off = |host: &ModuleHost, name| host.board().state_of(name) == Some(ModuleState::Off);
    let both_off = until(|| {
        serve(&mut host, &mut ctx);
        off(&host, "brittle") && off(&host, "child")
    });
    if !both_off {
        return Err("the dependent waits for a requirement that failed".into());
    }
    assert!(BRITTLE_LOG.of(Step::Install).is_empty());
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A module that gives the capabilities `gives` and withholds `withholds` at its installation.
struct Capable {
    gives: &'static [&'static str],
    withholds: &'static str,
}

impl ModuleDefinition for Capable {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            for &capability in self.gives {
                declared.capability(capability);
            }
        })
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Capable {
            gives: self.gives,
            withholds: self.withholds,
        }))
    }
}

impl PreparedModule for Capable {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        output.withhold_capability(self.withholds);
        Ok(self)
    }
}

impl RunningModule for Capable {
    t3dd_module::trims_nothing!();

    t3dd_module::stops_nothing!();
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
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
    assert_eq!(
        host.board().state_of("overreaching"),
        Some(ModuleState::Off)
    );
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The capabilities in force at the gate of the commands follow the modules installed: those
/// of the kind of host, plus those each module installed gives, less those its installation
/// withheld; written by node S3 at each installation and each stop.
#[test]
fn capabilities_follow_the_installed_modules() -> Outcome {
    let scheduler = scheduler()?;
    let settings = command_settings();
    let host_kind = t3dd_command::HostFacts {
        capabilities: Capabilities::WINDOW,
        ..host_facts()
    };
    let commands = Arc::new(RegistryBuilder::new(DIRECTORY, &settings, host_kind).freeze()?);
    let mut host = prepared_host(&[&P_WITHHOLDING], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert_eq!(commands.capabilities(), Capabilities::WINDOW);
    switch_and_serve(&mut host, &mut ctx, "withholding", true)?;
    // `gpu` withheld by its installation: `audio_device` alone joins the kind of host.
    assert_eq!(
        commands.capabilities(),
        Capabilities::WINDOW.with(Capabilities::AUDIO_DEVICE)
    );
    switch_and_serve(&mut host, &mut ctx, "withholding", false)?;
    assert_eq!(commands.capabilities(), Capabilities::WINDOW);
    // Switched on again, then the stop of the host: what the module gave goes with it.
    switch_and_serve(&mut host, &mut ctx, "withholding", true)?;
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    assert_eq!(commands.capabilities(), Capabilities::WINDOW);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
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

static REFUSED_JOB_LOG: Log = Log::new();
static REFUSED_JOB: Witness = witness("refused_job", &REFUSED_JOB_LOG);
static P_REFUSED_JOB: PresentModule = present("refused_job", &[], &REFUSED_JOB);

/// A preparation the scheduler refuses gives « interrupted » as its job drops: that outcome is
/// not the one of a preparation under way, and it drops without a word. The history holds one
/// stop per refusal, and a switch-on asked again fails with the code of its own refusal: that
/// of the scheduler, which `module.start_failed`, after the invocation, and `module.stopped`
/// say, never a code that wraps it in a message.
#[test]
fn a_refused_preparation_job_leaves_no_stray_outcome() -> Outcome {
    let scheduler = scheduler_refusing_preparations()?;
    let (mut host, commands) = said_host(&[&P_REFUSED_JOB], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let refused = head_of(t3dd_tasks::codes::BLOCKING_WITHOUT_WORKER.as_str());
    let mut asked_by = Vec::new();
    for (asked, invocation) in [(1, 41), (2, 42)] {
        ask(&host, "refused_job", true, invocation)?;
        // The refusal leaves its job's « interrupted », which wakes node S3; the next pass
        // drops it, unsaid.
        serve(&mut host, &mut ctx);
        assert!(
            host.board().pending(),
            "switch-on {asked}: the refused job woke nobody"
        );
        serve(&mut host, &mut ctx);
        assert!(
            !host.board().pending(),
            "switch-on {asked}: an outcome is left"
        );
        asked_by.push([invocation, refused]);
        let said = heard.switches(&commands);
        let failed: Vec<[u64; 2]> = said
            .iter()
            .filter(|said| said.topic == 0)
            .map(|said| [said.invocation, said.code])
            .collect();
        let stopped: Vec<u64> = said
            .iter()
            .filter(|said| said.topic == 1)
            .map(|said| said.code)
            .collect();
        assert_eq!(failed, asked_by, "switch-on {asked}");
        assert_eq!(stopped, vec![refused; asked], "switch-on {asked}");
        let stops = history(&host);
        assert_eq!(stops.len(), asked, "{stops:?}");
        assert!(
            stops
                .iter()
                .all(|(_, cause)| *cause == ChangeCause::Failure)
        );
    }
    assert!(REFUSED_JOB_LOG.of(Step::Prepare).is_empty());
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// Fixed (format): the places a receipt can name, the rank of a place on 16 bits.
const PLACES_A_RECEIPT_NAMES: usize = 1 << 16;

/// A module of the tests that counts the calls of its `declare`.
struct CountsDeclares {
    declared: &'static AtomicUsize,
}

impl ModuleDefinition for CountsDeclares {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        self.declared.fetch_add(1, Ordering::Relaxed);
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(super::common::Inert))
    }
}

static RESERVE_DECLARED: AtomicUsize = AtomicUsize::new(0);
static RESERVE_COUNTED: CountsDeclares = CountsDeclares {
    declared: &RESERVE_DECLARED,
};
static P_RESERVE: PresentModule = present("reserve_counted", &[], &RESERVE_COUNTED);

/// A reserve of places past what a receipt can name is refused at the birth of the host, before
/// the code of any module runs, with the largest value admitted said; at that largest value, the
/// host is born. One module present: 2 × 1 × k + 1 places, at most `PLACES_A_RECEIPT_NAMES`.
#[test]
fn a_reserve_past_the_receipt_is_refused_at_birth() -> Outcome {
    let largest = (PLACES_A_RECEIPT_NAMES - 1) / 2;
    let at = |bound: usize| -> Outcome<t3dd_module::ModuleHostValues> {
        Ok(t3dd_module::ModuleHostValues {
            switch_requests_per_module: u32::try_from(bound)?,
            ..values()
        })
    };
    let refused = ModuleHost::declare(
        &[&P_RESERVE],
        DIRECTORY,
        at(largest + 1)?,
        MonotonicClock::start(),
    )
    .err()
    .ok_or("a reserve past the receipt was made")?;
    assert_eq!(refused.code, codes::RESERVE_TOO_LARGE);
    assert_eq!(
        RESERVE_DECLARED.load(Ordering::Relaxed),
        0,
        "a module declared for a host that is not born"
    );
    let text = refused.to_string();
    assert!(text.contains(&largest.to_string()), "{text}");
    assert!(
        text.contains(t3dd_module::ModuleStateSettings::SWITCH_REQUESTS_PER_MODULE_NAME),
        "{text}"
    );
    let born = ModuleHost::declare(
        &[&P_RESERVE],
        DIRECTORY,
        at(largest)?,
        MonotonicClock::start(),
    )?;
    assert_eq!(RESERVE_DECLARED.load(Ordering::Relaxed), 1);
    assert!(closed(born), "the host kept its board");
    Ok(())
}

static KEPT_APART_LOG: Log = Log::new();
static KEPT_APART: Witness = witness("kept_apart", &KEPT_APART_LOG);
static P_KEPT_APART: PresentModule = present("kept_apart", &[], &KEPT_APART);

/// The commands never take a place kept for the reopening: one module present, its reserve
/// 2 × 1 × k + 1 places; 2 × k switches deposited without a pass take every place the
/// commands may take, and the next is refused `module.switches_busy`, its message giving 2 × k
/// and saying what holds them.
#[test]
fn a_command_never_takes_a_place_kept_for_the_reopening() -> Outcome {
    let values = values();
    let for_commands = 2 * usize::try_from(values.switch_requests_per_module)?;
    let host = ModuleHost::declare(&[&P_KEPT_APART], DIRECTORY, values, MonotonicClock::start())?;
    let board = host.board();
    let mut held = Vec::new();
    for at in 0..for_commands {
        let invocation = u64::try_from(at)? + 1;
        held.push(board.request("kept_apart", switch_of(at % 2 == 0, false, invocation))?);
    }
    let refused = board
        .request("kept_apart", switch_of(true, false, 9_999))
        .err()
        .ok_or("a command took a place kept for the reopening")?;
    assert_eq!(refused.code, codes::SWITCHES_BUSY);
    let text = refused.to_string();
    assert!(
        text.contains(&format!("the {for_commands} places")),
        "{text}"
    );
    // A place is held from its deposit to the end of its wait: the message names both.
    assert!(
        text.contains("by switches not answered yet or whose answer is not read yet"),
        "{text}"
    );
    drop(held);
    drop(board);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
