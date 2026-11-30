//! The ends of a switch-on that falls: a launch that fails cancels every switch-on it began,
//! each said on its own; a switch-on that fell while its preparation runs, asked on again, is
//! played at its outcome and forgets the cause of its fall; asked off, its switch-off is said by
//! its invocation; a switch-on asked since the fall and cancelled, at its outcome or at the stop
//! of the host, is said cancelled with its own code; a job of a preparation refused while the host runs asks one quiet lot.

use core::sync::atomic::{AtomicUsize, Ordering};

use super::blocked::Kept;
use super::common::{
    CAUSE_COMMAND, CAUSE_FAILURE, DIRECTORY, Fault, Heard, Held, HeldStep, Inert, Latch, Latched,
    Log, Outcome, StepHold, TRACK, UNCHANGED, Witness, ask, behind, board_registry, closed,
    head_of, history, prepare_every, present, said_host, scheduler,
    scheduler_refusing_preparations, serve, serve_only, serve_until, switch_when_entered, until,
    values, witness, world,
};
use std::sync::Arc;
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock};
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext,
    PreparedModule, PresentModule, ServiceContext, Switch, codes,
};

/// A module whose preparation says it blocked, keeping a `Kept`.
struct BlocksAtLaunch {
    drops: &'static AtomicUsize,
}

impl ModuleDefinition for BlocksAtLaunch {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Err(context.blocked(
            "test_launch_card",
            t3dd_base::message!("no card of the tests at the launch"),
            Some(Box::new(Kept {
                number: 0,
                dropped: self.drops,
            })),
        ))
    }
}

static PREPARED_LOG: Log = Log::new();
static PREPARED: Witness = witness("prepared_at_launch", &PREPARED_LOG);
static P_PREPARED: PresentModule = present("prepared_at_launch", &[], &PREPARED);
static BLOCKED_DROPS: AtomicUsize = AtomicUsize::new(0);
static BLOCKED: BlocksAtLaunch = BlocksAtLaunch {
    drops: &BLOCKED_DROPS,
};
static P_BLOCKED: PresentModule = present("blocked_at_launch", &[], &BLOCKED);
static LATER_LOG: Log = Log::new();
static LATER: Witness = Witness {
    fault: Fault::Prepare,
    ..witness("failing_later", &LATER_LOG)
};
static P_LATER: PresentModule = present(
    "failing_later",
    &["prepared_at_launch", "blocked_at_launch"],
    &LATER,
);

/// A launch whose second rank fails: the module that fails says its own code; then each
/// switch-on the launch began — one prepared and not installed, one blocked — is cancelled in
/// the reverse order of the sort and says it on its own (`module.start_cancelled`, never the
/// fall of a requirement); what the blocked one kept drops; every module is off.
#[test]
fn a_failed_launch_says_every_start_it_cancels() -> Outcome {
    let scheduler = scheduler()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(
        &[&P_PREPARED, &P_BLOCKED, &P_LATER],
        DIRECTORY,
        values(),
        clock,
    )?;
    let commands = Arc::new(board_registry(&host, DIRECTORY)?);
    host.attach_commands(Arc::clone(&commands));
    let mut heard = Heard::of(&commands, &["module.start_failed"])?;
    let launched = prepare_every(&mut host, &scheduler, &commands, clock);
    assert_eq!(
        launched.err().map(|error| error.code),
        Some(codes::STEP_FAILED)
    );
    let place = |name: &str| -> Outcome<u64> {
        Ok(u64::try_from(
            host.board().place_of(name).ok_or("a module of the test")?,
        )?)
    };
    let cancelled = head_of(codes::START_CANCELLED.as_str());
    // The reverse order of the sort: the later place first.
    let (prepared, blocked) = (place("prepared_at_launch")?, place("blocked_at_launch")?);
    let later_first = (prepared.max(blocked), prepared.min(blocked));
    let failed: Vec<[u64; 2]> = heard
        .switches(&commands)
        .iter()
        .map(|said| [said.place, said.code])
        .collect();
    assert_eq!(
        failed,
        [
            [place("failing_later")?, head_of("witness.failed")],
            [later_first.0, cancelled],
            [later_first.1, cancelled],
        ]
    );
    assert_eq!(BLOCKED_DROPS.load(Ordering::Relaxed), 1);
    for name in ["prepared_at_launch", "blocked_at_launch", "failing_later"] {
        assert_eq!(
            host.board().state_of(name),
            Some(ModuleState::Off),
            "{name}"
        );
    }
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// Every switch heard, topic by topic in the order of the names heard, each topic in the order
/// said — the sorter numbers the events of one topic after another, so the order across topics
/// is not kept —: the rank of its topic, the invocation, the cause and the code.
fn said_in_order(heard: &mut Heard, commands: &t3dd_command::Registry) -> Vec<[u64; 4]> {
    let mut said: Vec<[u64; 4]> = heard
        .switches(commands)
        .iter()
        .map(|said| {
            [
                u64::try_from(said.topic).unwrap_or(u64::MAX),
                said.invocation,
                said.cause,
                said.code,
            ]
        })
        .collect();
    said.sort_by_key(|said| said[0]);
    said
}

/// Asks `name` on by the board, for `invocation`: the modules the switch takes.
fn enable(host: &ModuleHost, name: &str, invocation: u64) -> Outcome<usize> {
    let switch = Switch {
        on: true,
        cascade: false,
        dry_run: false,
        invocation,
    };
    Ok(host.board().request(name, switch)?.len())
}

static AGAIN_LATCH: Latch = Latch::new();
static AGAIN: Latched = Latched {
    latch: &AGAIN_LATCH,
    shapes_graphs: false,
};
static P_AGAIN: PresentModule = present("fallen_again", &[], &AGAIN);

/// The invocation that asks the fallen module on again.
const ON_AGAIN: u64 = 32;

/// A switch-on that fell — its graphs refused — while its preparation runs, asked on again
/// before its outcome: the command takes it, no second preparation is posted, and its outcome
/// installs it, under the invocation of the new switch-on.
#[test]
fn enable_while_a_failed_start_ends_is_played_at_its_outcome() -> Outcome {
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let again_latch = AGAIN_LATCH.held();
    let (mut host, commands) = said_host(&[&P_AGAIN], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let place = u32::try_from(host.board().place_of("fallen_again").ok_or("the module")?)?;
    ask(&host, "fallen_again", true, 31)?;
    // A lot with no graphs said in force: the switch-on waits for those the test refuses.
    serve_only(&mut host, &mut ctx);
    assert!(until(|| AGAIN_LATCH.prepared() == 1));
    host.graphs_refused(host.board().wanted_generation(), codes::GRAPHS_REFUSED);
    assert_eq!(enable(&host, "fallen_again", ON_AGAIN)?, 1);
    again_latch.open();
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "fallen_again",
        ModuleState::On
    ));
    assert_eq!(AGAIN_LATCH.prepared(), 1, "one preparation only");
    assert_eq!(
        history(&host).last(),
        Some(&(
            place,
            ChangeCause::Command {
                invocation: ON_AGAIN
            }
        ))
    );
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A module whose first preparation waits behind `first`, then asks its service and says itself
/// blocked; every later preparation waits behind `second` and runs.
struct Rebound {
    first: &'static Latch,
    second: &'static Latch,
    prepared: &'static AtomicUsize,
}

impl ModuleDefinition for Rebound {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        if self.prepared.fetch_add(1, Ordering::AcqRel) > 0 {
            self.second.pass()?;
            return Ok(Box::new(Inert));
        }
        self.first.pass()?;
        // Kept while it prepares: the next pass prepares it again, for the same life.
        context.opener().request_service();
        Err(context.blocked(
            "test_rebound_card",
            t3dd_base::message!("no card of the tests yet"),
            None,
        ))
    }
}

static REBOUND_FIRST: Latch = Latch::new();
static REBOUND_SECOND: Latch = Latch::new();
static REBOUND_PREPARED: AtomicUsize = AtomicUsize::new(0);
static REBOUND: Rebound = Rebound {
    first: &REBOUND_FIRST,
    second: &REBOUND_SECOND,
    prepared: &REBOUND_PREPARED,
};
static P_REBOUND: PresentModule = present("rebound", &[], &REBOUND);

/// The invocation that asks the module off at last.
const OFF_AT_LAST: u64 = 35;

/// A switch-on that fell while its preparation runs, asked on again, blocked at its outcome,
/// prepared again for the same life, then asked off: the end recorded is that switch-off, with
/// the code of a switch-on cancelled — the cause of its fall was forgotten when it was taken
/// up again.
#[test]
fn a_start_taken_again_forgets_the_cause_of_its_fall() -> Outcome {
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let rebound_first = REBOUND_FIRST.held();
    let rebound_second = REBOUND_SECOND.held();
    let (mut host, commands) = said_host(&[&P_REBOUND], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let place = u32::try_from(host.board().place_of("rebound").ok_or("the module")?)?;
    ask(&host, "rebound", true, 33)?;
    serve_only(&mut host, &mut ctx);
    assert!(until(|| REBOUND_PREPARED.load(Ordering::Acquire) == 1));
    host.graphs_refused(host.board().wanted_generation(), codes::GRAPHS_REFUSED);
    assert_eq!(enable(&host, "rebound", 34)?, 1);
    rebound_first.open();
    assert!(
        until(|| {
            serve(&mut host, &mut ctx);
            REBOUND_PREPARED.load(Ordering::Acquire) == 2
        }),
        "the blocked module was never prepared again"
    );
    let mut heard = Heard::of(&commands, &["module.stopped"])?;
    ask(&host, "rebound", false, OFF_AT_LAST)?;
    serve(&mut host, &mut ctx);
    rebound_second.open();
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "rebound",
        ModuleState::Off
    ));
    assert_eq!(
        history(&host).last(),
        Some(&(
            place,
            ChangeCause::Command {
                invocation: OFF_AT_LAST
            }
        ))
    );
    let said: Vec<[u64; 2]> = heard
        .switches(&commands)
        .iter()
        .map(|said| [said.cause, said.code])
        .collect();
    assert_eq!(
        said,
        [[
            CAUSE_COMMAND | UNCHANGED,
            head_of(codes::START_CANCELLED.as_str())
        ]]
    );
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static OFF_LATCH: Latch = Latch::new();
static OFF: Latched = Latched {
    latch: &OFF_LATCH,
    shapes_graphs: false,
};
static P_OFF: PresentModule = present("fallen_off", &[], &OFF);

/// The invocation that asks the fallen module off.
const OFF_ASKED: u64 = 42;

/// A switch-on that fell while its preparation runs, asked off before its outcome: at its
/// outcome, the end recorded is its fall, and a `module.stopped` carries the invocation of the
/// switch-off, the module never having run; no second `module.start_failed`.
#[test]
fn disable_while_a_failed_start_ends_says_its_stop() -> Outcome {
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let off_latch = OFF_LATCH.held();
    let (mut host, commands) = said_host(&[&P_OFF], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let place = u32::try_from(host.board().place_of("fallen_off").ok_or("the module")?)?;
    ask(&host, "fallen_off", true, 41)?;
    serve_only(&mut host, &mut ctx);
    assert!(until(|| OFF_LATCH.prepared() == 1));
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    host.graphs_refused(host.board().wanted_generation(), codes::GRAPHS_REFUSED);
    ask(&host, "fallen_off", false, OFF_ASKED)?;
    off_latch.open();
    assert!(behind(&scheduler)?);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        !host.board().pending()
    }));
    assert_eq!(history(&host).last(), Some(&(place, ChangeCause::Failure)));
    let refused = head_of(codes::GRAPHS_REFUSED.as_str());
    assert_eq!(
        said_in_order(&mut heard, &commands),
        [
            // The fall: its switch-on said failed once, by the invocation that asked it.
            [0, 41, 0, refused],
            // The end recorded at its outcome: the fall.
            [1, 0, CAUSE_FAILURE | UNCHANGED, refused],
            // The switch-off, done, by its invocation.
            [1, OFF_ASKED, CAUSE_COMMAND | UNCHANGED, 0],
        ]
    );
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static AGAIN_OFF_LATCH: Latch = Latch::new();
static AGAIN_OFF: Latched = Latched {
    latch: &AGAIN_OFF_LATCH,
    shapes_graphs: false,
};
static P_AGAIN_OFF: PresentModule = present("fallen_on_then_off", &[], &AGAIN_OFF);

/// A switch-on that fell — its graphs refused — while its preparation runs, asked on (34) then
/// off (35) before its outcome: at its outcome, the switch-on 34 is said cancelled with its own
/// code, never the code of the fall; then the fall is recorded; then the switch-off 35 is said
/// done, the module never having run.
#[test]
fn enable_then_disable_while_a_failed_start_ends_says_the_start_cancelled() -> Outcome {
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let latch = AGAIN_OFF_LATCH.held();
    let (mut host, commands) = said_host(&[&P_AGAIN_OFF], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let place = u32::try_from(
        host.board()
            .place_of("fallen_on_then_off")
            .ok_or("the module")?,
    )?;
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    ask(&host, "fallen_on_then_off", true, 31)?;
    serve_only(&mut host, &mut ctx);
    assert!(until(|| AGAIN_OFF_LATCH.prepared() == 1));
    host.graphs_refused(host.board().wanted_generation(), codes::GRAPHS_REFUSED);
    assert_eq!(enable(&host, "fallen_on_then_off", 34)?, 1);
    ask(&host, "fallen_on_then_off", false, 35)?;
    latch.open();
    assert!(behind(&scheduler)?);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        !host.board().pending()
    }));
    let refused = head_of(codes::GRAPHS_REFUSED.as_str());
    let cancelled = head_of(codes::START_CANCELLED.as_str());
    assert_eq!(
        said_in_order(&mut heard, &commands),
        [
            [0, 31, 0, refused],
            [0, 34, 0, cancelled],
            [1, 0, CAUSE_FAILURE | UNCHANGED, refused],
            [1, 35, CAUSE_COMMAND | UNCHANGED, 0],
        ]
    );
    assert_eq!(history(&host).last(), Some(&(place, ChangeCause::Failure)));
    assert_eq!(
        host.board().state_of("fallen_on_then_off"),
        Some(ModuleState::Off)
    );
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static STOPPED_FALLEN_LATCH: Latch = Latch::new();
static STOPPED_FALLEN: Latched = Latched {
    latch: &STOPPED_FALLEN_LATCH,
    shapes_graphs: false,
};
static P_FALLEN_ON: PresentModule = present("fallen_asked_on", &[], &STOPPED_FALLEN);
static P_FALLEN_ON_OFF: PresentModule = present("fallen_asked_on_off", &[], &STOPPED_FALLEN);

/// Two switch-ons that fell — their graphs refused — while their preparations run, each asked
/// on again (34, 44), the second asked off as well (45), then the host stops before their
/// outcomes: each switch-on asked after the fall is said cancelled with its own code, then the
/// fall is recorded, then the switch-off is said done; the outcomes that come later drop without
/// a word.
#[test]
fn the_stop_of_the_host_says_a_start_asked_after_a_fall_cancelled() -> Outcome {
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let latch = STOPPED_FALLEN_LATCH.held();
    let (mut host, commands) = said_host(&[&P_FALLEN_ON, &P_FALLEN_ON_OFF], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let place = |name: &str| -> Outcome<u64> {
        Ok(u64::try_from(
            host.board().place_of(name).ok_or("a module of the test")?,
        )?)
    };
    let (on, on_off) = (place("fallen_asked_on")?, place("fallen_asked_on_off")?);
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    ask(&host, "fallen_asked_on", true, 31)?;
    ask(&host, "fallen_asked_on_off", true, 41)?;
    serve_only(&mut host, &mut ctx);
    // One worker: one preparation runs, the other waits for it; both are in flight.
    assert!(until(|| STOPPED_FALLEN_LATCH.prepared() == 1));
    host.graphs_refused(host.board().wanted_generation(), codes::GRAPHS_REFUSED);
    assert_eq!(enable(&host, "fallen_asked_on", 34)?, 1);
    assert_eq!(enable(&host, "fallen_asked_on_off", 44)?, 1);
    ask(&host, "fallen_asked_on_off", false, 45)?;
    let before = heard.switches(&commands).len();
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    let refused = head_of(codes::GRAPHS_REFUSED.as_str());
    let cancelled = head_of(codes::START_CANCELLED.as_str());
    let mut at_stop: Vec<[u64; 5]> = heard.switches(&commands)[before..]
        .iter()
        .map(|said| {
            [
                u64::try_from(said.topic).unwrap_or(u64::MAX),
                said.place,
                said.invocation,
                said.cause,
                said.code,
            ]
        })
        .collect();
    // Topic by topic: the sorter does not keep the order across topics.
    at_stop.sort_by_key(|said| said[0]);
    // The reverse order of the sort: the later place first.
    let (first, second) = (on.max(on_off), on.min(on_off));
    let started = |at: u64| [0, at, if at == on { 34 } else { 44 }, 0, cancelled];
    let ends = |at: u64| {
        let fall = [1, at, 0, CAUSE_FAILURE | UNCHANGED, refused];
        if at == on {
            [fall].to_vec()
        } else {
            [fall, [1, at, 45, CAUSE_COMMAND | UNCHANGED, 0]].to_vec()
        }
    };
    let expected = [
        [started(first), started(second)].to_vec(),
        ends(first),
        ends(second),
    ]
    .concat();
    assert_eq!(at_stop, expected);
    latch.open();
    assert!(until(|| STOPPED_FALLEN_LATCH.prepared() == 2));
    assert!(behind(&scheduler)?);
    serve(&mut host, &mut ctx);
    assert_eq!(
        heard.switches(&commands).len(),
        before + at_stop.len(),
        "an outcome after the stop was said"
    );
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static HOST_STOP_ENTERED: Latch = Latch::new();
static HOST_STOP_RELEASED: Latch = Latch::new();
static TRIM_PANICS: Held = Held {
    hold: None,
    trim_panics: true,
};
static STOP_HELD: Held = Held {
    hold: Some(StepHold {
        at: HeldStep::Stop,
        entered: &HOST_STOP_ENTERED,
        released: &HOST_STOP_RELEASED,
    }),
    trim_panics: false,
};
static P_TRIM_PANICS: PresentModule = present("trim_panics", &[], &TRIM_PANICS);
static P_STOP_HELD: PresentModule = present("stop_held", &["trim_panics"], &STOP_HELD);

/// The invocation sent while the host stops the module.
const ON_DURING_STOP: u64 = 61;
/// The invocation that asks the module the host stopped on again, once it is off.
const ON_ONCE_OFF: u64 = 62;

/// A module the host stops itself — its requirement's trim panicked — says it runs until its
/// stop ends: `module.enable` sent during that stop switches nothing on and leaves nothing
/// asked — the module stays off, and no switch is said for that invocation —; once it is off,
/// `module.enable` switches it on, under its own invocation.
#[test]
fn enable_while_the_host_stops_a_module_switches_nothing_on() -> Outcome {
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let released = HOST_STOP_RELEASED.held();
    let (mut host, commands) = said_host(&[&P_TRIM_PANICS, &P_STOP_HELD], true, &scheduler)?;
    let mut heard = Heard::of(
        &commands,
        &["module.start_failed", "module.started", "module.stopped"],
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "stop_held",
        ModuleState::On
    ));
    let mut trimmed = TrimReport::new();
    host.trim(TrimScope::All, &mut trimmed, None);
    let switch = Switch {
        on: true,
        cascade: false,
        dry_run: false,
        invocation: ON_DURING_STOP,
    };
    let taken = std::thread::scope(|scope| {
        let sender = switch_when_entered(
            scope,
            host.board(),
            (&HOST_STOP_ENTERED, released),
            "stop_held",
            switch,
        );
        serve(&mut host, &mut ctx);
        sender.join()
    });
    let taken = taken.map_err(|_| "the sender panicked")??;
    assert_eq!(taken, 0, "a module the host stops was taken");
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        !host.board().pending()
    }));
    assert_eq!(host.board().state_of("stop_held"), Some(ModuleState::Off));
    let place = u64::try_from(host.board().place_of("stop_held").ok_or("the module")?)?;
    assert_eq!(enable(&host, "stop_held", ON_ONCE_OFF)?, 2);
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "stop_held",
        ModuleState::On
    ));
    let said = heard.switches(&commands);
    assert!(
        said.iter().all(|said| said.invocation != ON_DURING_STOP),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|said| said.topic == 1 && said.place == place && said.invocation == ON_ONCE_OFF),
        "{said:?}"
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static REFUSED_LOG: Log = Log::new();
static REFUSED: Witness = witness("refused_in_play", &REFUSED_LOG);
static P_REFUSED: PresentModule = present("refused_in_play", &[], &REFUSED);

/// A switch-on whose job the scheduler refuses while the host runs fails in the lot that posts
/// it; the « interrupted » of the job dropped wakes node S3 as any outcome, and the lot it asks
/// drops it without a word — no failure, no event, nothing recorded —; then node S3 rests.
#[test]
fn a_job_refused_in_play_drops_its_outcome_in_one_quiet_lot() -> Outcome {
    let scheduler = scheduler_refusing_preparations()?;
    let (mut host, commands) = said_host(&[&P_REFUSED], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "refused_in_play", true, 51)?;
    assert!(host.board().pending());
    assert_eq!(serve_only(&mut host, &mut ctx).failed, 1);
    assert!(host.board().pending(), "the refused job woke nobody");
    let said = heard.said(&commands).len();
    let recorded = history(&host).len();
    assert_eq!(serve_only(&mut host, &mut ctx).failed, 0);
    assert_eq!(heard.said(&commands).len(), said, "the outcome was said");
    assert_eq!(history(&host).len(), recorded, "the outcome was recorded");
    assert!(!host.board().pending(), "a lot more is asked");
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
