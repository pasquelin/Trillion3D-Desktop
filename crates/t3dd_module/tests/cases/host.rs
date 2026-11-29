//! The host of the modules: the order of the start and of the stop, a start that fails, the
//! switches asked by the commands, what a stop leaves, the trim.

use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::common::{
    Fault, Log, Outcome, Step, TRACK, Witness, commands, prepared_host, present, remove_nothing,
    scheduler, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::MonotonicClock;
use t3dd_ecs::World;
use t3dd_module::{
    ChangeCause, LeftOver, ModuleDefinition, ModuleHost, ModuleState, PresentModule, ServeLent,
    ServeReport, ServiceContext, Switch, codes,
};

static ORDER_LOG: Log = Log::new();
static BASE: Witness = Witness {
    name: "base",
    log: &ORDER_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
static NET: Witness = Witness {
    name: "net",
    log: &ORDER_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
static AUDIO: Witness = Witness {
    name: "audio",
    log: &ORDER_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
static VOICE: Witness = Witness {
    name: "voice",
    log: &ORDER_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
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
        let mut host = prepared_host(&ORDER_SET, &scheduler, &commands)?;
        let mut world = world()?;
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut world,
        };
        host.install_all(&mut ctx)?;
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
static FIRST: Witness = Witness {
    name: "first",
    log: &FAIL_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
static SECOND: Witness = Witness {
    name: "second",
    log: &FAIL_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
static BROKEN: Witness = Witness {
    name: "third",
    log: &FAIL_LOG,
    fault: Fault::Install,
    remove: remove_nothing,
};
static P_FIRST: PresentModule = present("first", &[], &FIRST);
static P_SECOND: PresentModule = present("second", &["first"], &SECOND);
static P_BROKEN: PresentModule = present("third", &["second"], &BROKEN);
static FAIL_SET: [&PresentModule; 3] = [&P_FIRST, &P_SECOND, &P_BROKEN];

/// A start whose third installation fails: the two modules installed stop, in the reverse
/// order; the error names the module and the code of its failure.
#[test]
fn failed_start_stops_what_started() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    FAIL_LOG.restart(1);
    let mut host = prepared_host(&FAIL_SET, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let Err(error) = host.install_all(&mut ctx) else {
        return Err("a start whose installation fails succeeded".into());
    };
    assert_eq!(error.code, codes::STEP_FAILED);
    let text = error.to_string();
    assert!(
        text.contains("third") && text.contains("witness.failed"),
        "{text}"
    );
    assert_eq!(FAIL_LOG.of(Step::Install), ["first", "second", "third"]);
    assert_eq!(FAIL_LOG.of(Step::Stop), ["second", "first"]);
    for name in ["first", "second", "third"] {
        assert_eq!(host.state_of(name), Some(ModuleState::Off));
    }
    scheduler.stop();
    Ok(())
}

static PREPARE_LOG: Log = Log::new();
static UNPREPARED: Witness = Witness {
    name: "unprepared",
    log: &PREPARE_LOG,
    fault: Fault::Prepare,
    remove: remove_nothing,
};
static P_UNPREPARED: PresentModule = present("unprepared", &[], &UNPREPARED);

/// A preparation that fails: the start fails, naming the module; nothing is installed.
#[test]
fn failed_preparation_installs_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    PREPARE_LOG.restart(2);
    let Err(error) = prepared_host(&[&P_UNPREPARED], &scheduler, &commands) else {
        return Err("a start whose preparation fails succeeded".into());
    };
    assert_eq!(error.code, codes::STEP_FAILED);
    assert!(error.to_string().contains("unprepared"));
    assert!(PREPARE_LOG.of(Step::Install).is_empty());
    scheduler.stop();
    Ok(())
}

/// `declare` gives the same value at each call.
#[test]
fn declare_replays_identically() -> Outcome {
    let first = BASE.declare()?;
    let again = BASE.declare()?;
    assert!(first.same_as(&again));
    assert!(!first.same_as(&t3dd_module::ModuleDeclarations::new()));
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
        super::common::DIRECTORY,
        super::common::values(),
        MonotonicClock::start(),
    );
    assert_eq!(
        looping.err().map(|error| error.code),
        Some(codes::REQUIRES_CYCLE)
    );
    let unknown = ModuleHost::declare(
        &[&P_ALONE],
        super::common::DIRECTORY,
        super::common::values(),
        MonotonicClock::start(),
    );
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
    name: "pulse",
    log: &RESTART_LOG,
    fault: Fault::None,
    remove: remove_pulse,
};
static LEAKY: Witness = Witness {
    name: "leaky",
    log: &RESTART_LOG,
    fault: Fault::Leaves,
    remove: remove_leaky,
};
static P_PULSE: PresentModule = present("pulse", &[], &PULSE);
static P_LEAKY: PresentModule = present("leaky", &[], &LEAKY);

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
        let lent = ServeLent {
            settings: None,
            deadline: None,
        };
        left = left.with(host.serve(ctx, lent).left_over);
        std::thread::yield_now();
    }
    Ok(left)
}

/// A witness stopped and started again a hundred times leaves nothing: its record is empty
/// after each stop; a witness that gives nothing back at its stop has its system and its
/// resource removed by the host, which says so.
#[test]
fn module_restart_leaves_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    RESTART_LOG.restart(3);
    let mut host = prepared_host(&[&P_PULSE, &P_LEAKY], &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    for _ in 0..100 {
        let left = switch_and_serve(&mut host, &mut ctx, "pulse", false)?;
        assert!(left.is_empty(), "{left:?}");
        assert!(
            host.step_systems().len() == 1,
            "only the leaky witness keeps a system"
        );
        switch_and_serve(&mut host, &mut ctx, "pulse", true)?;
    }
    let left = switch_and_serve(&mut host, &mut ctx, "leaky", false)?;
    assert_eq!(
        left,
        LeftOver {
            systems: 1,
            resources: 1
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
static ROOT: Witness = Witness {
    name: "root",
    log: &SWITCH_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
static LEAF: Witness = Witness {
    name: "leaf",
    log: &SWITCH_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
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
    let mut host = ModuleHost::declare(
        &[&P_ROOT, &P_LEAF],
        super::common::DIRECTORY,
        super::common::values(),
        MonotonicClock::start(),
    )?;
    host.prepare_all(&scheduler.job_spawner(), &|_| false, &mut |_| {
        t3dd_module::PrepareInputs::new(Arc::clone(&commands), t3dd_settings::FactSet::default())
    })?;
    host.attach_commands(Arc::clone(&commands));
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    assert_eq!(host.state_of("leaf"), Some(ModuleState::Off));
    assert!(host.step_systems().is_empty());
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
    host.trim(TrimScope::All, &mut report);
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
    let lent = ServeLent {
        settings: None,
        deadline: None,
    };
    let served = host.serve(&mut ctx, lent);
    assert_eq!(served.stopped, 2);
    assert_eq!(SWITCH_LOG.of(Step::Stop), ["leaf", "root"]);
    host.trim(TrimScope::All, &mut report);
    assert_eq!(
        SWITCH_LOG.of(Step::Trim).len(),
        2,
        "a module off is not trimmed"
    );
    assert!(host.step_systems().is_empty());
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
static IDLE: Witness = Witness {
    name: "idle",
    log: &REST_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
static P_IDLE: PresentModule = present("idle", &[], &IDLE);

/// Node S3 with nothing asked, no preparation ended and no settings service: no allocation, a
/// thousand times over.
#[test]
fn serving_at_rest_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    REST_LOG.restart(5);
    let mut host = prepared_host(&[&P_IDLE], &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    let mut served = ServeReport::default();
    let counted = allocation_counter::measure(|| {
        for _ in 0..1_000 {
            served = host.serve(
                &mut ctx,
                ServeLent {
                    settings: None,
                    deadline: None,
                },
            );
        }
    });
    assert_eq!(counted.count_total, 0);
    assert_eq!(served, ServeReport::default());
    scheduler.stop();
    Ok(())
}

static BRITTLE_LOG: Log = Log::new();
static BRITTLE: Witness = Witness {
    name: "brittle",
    log: &BRITTLE_LOG,
    fault: Fault::Prepare,
    remove: remove_nothing,
};
static CHILD: Witness = Witness {
    name: "child",
    log: &BRITTLE_LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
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
    let mut host = ModuleHost::declare(
        &[&P_BRITTLE, &P_CHILD],
        super::common::DIRECTORY,
        super::common::values(),
        MonotonicClock::start(),
    )?;
    host.prepare_all(&scheduler.job_spawner(), &|_| false, &mut |_| {
        t3dd_module::PrepareInputs::new(Arc::clone(&commands), t3dd_settings::FactSet::default())
    })?;
    host.attach_commands(Arc::clone(&commands));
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
        host.serve(
            &mut ctx,
            ServeLent {
                settings: None,
                deadline: None,
            },
        );
        std::thread::yield_now();
    }
    assert!(BRITTLE_LOG.of(Step::Install).is_empty());
    scheduler.stop();
    Ok(())
}
