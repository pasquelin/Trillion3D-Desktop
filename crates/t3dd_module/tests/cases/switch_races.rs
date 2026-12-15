//! Switches that cross a step of the host: a command deposits its request whole, and the host
//! alone decides it at its next pass, with the view of every module; each request has one
//! answer, said by the event that ends it, and read again by `module.get_switch_outcome`.
//! Each test is held by a latch, never by a delay.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use t3dd_base::test_support::{Lift, Outcome, TEST_WAIT_LIMIT, until_within};

use super::common::{
    CAUSE_COMMAND, CAUSE_FAILURE, CAUSE_HOST_STOP, Heard, Held, HeldStep, Inert, KeptOpener, Latch,
    Latched, SPENT_LOT, StepHold, UNCHANGED, ask, closed, command_settings, head_of, history,
    host_facts, place, prepare_and_attach, present, rest, result, said_host, scheduler, serve,
    serve_in, serve_until, switch_of, switch_when_entered, until, values, world,
};
use super::endings::{LONG_WAIT_MS, agent};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, ModuleName, TrackId};
use t3dd_command::{
    CallRequest, CallTicket, CommandDecl, CommandSet, Registry, RegistryBuilder, Status,
};
use t3dd_module::commands::SwitchOutcomeEntry;
use t3dd_module::commands::{ModuleEnableCommand, ModuleGetSwitchOutcomeCommand};
use t3dd_module::{
    ChangeCause, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PreparedModule,
    PresentModule, ServiceContext, Switch, SwitchSense, codes,
};

/// The switch `on` of the module, by `invocation`, without the cascade.
fn switch(on: bool, invocation: u64) -> Switch {
    switch_of(on, false, invocation)
}

/// Deposits the switch `sent` of `name` from another thread while node S3 runs the step held
/// by the latches `held` (entered, released), in one pass.
fn send_during_a_pass(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    held: (&'static Latch, Lift<'static>),
    name: &'static str,
    sent: Switch,
) -> Outcome {
    let taken = std::thread::scope(|scope| {
        let sender = switch_when_entered(scope, host.board(), held, name, vec![sent]);
        serve(host, ctx);
        sender.join()
    });
    Ok(taken.map_err(|_| "the sender panicked")??)
}

/// Fixed (structure): the topics the tests of this file hear, in this order.
const TOPICS: [&str; 4] = [
    "module.start_failed",
    "module.started",
    "module.stopped",
    "module.stop_cancelled",
];
/// The rank of `module.start_failed` among `TOPICS`.
const START_FAILED: usize = 0;
/// The rank of `module.started`.
const STARTED: usize = 1;
/// The rank of `module.stopped`.
const STOPPED: usize = 2;
/// The rank of `module.stop_cancelled`.
const STOP_CANCELLED: usize = 3;

/// The invocations said on the topic of rank `topic` among `TOPICS` for the module at `place`,
/// in order.
fn invocations(heard: &mut Heard, commands: &Registry, topic: usize, place: u64) -> Vec<u64> {
    heard
        .switches(commands)
        .iter()
        .filter(|said| said.topic == topic && said.place == place)
        .map(|said| said.invocation)
        .collect()
}

/// What `module.get_switch_outcome` says of `invocation`.
fn outcome(commands: &Registry, invocation: u64) -> Outcome<SwitchOutcomeEntry> {
    Ok(result(
        commands,
        ModuleGetSwitchOutcomeCommand::NAME,
        &format!("{{\"invocation\":\"{invocation}\"}}"),
    )?)
}

/// A module whose preparation says it blocked while `blocked` holds, keeping its opener in
/// `opener` for the test to ask its service; prepared otherwise.
struct Blocks {
    blocked: &'static AtomicBool,
    opener: &'static KeptOpener,
}

impl ModuleDefinition for Blocks {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        if self.blocked.load(Ordering::Acquire) {
            self.opener.keep(context.opener());
            return Err(context.blocked(
                "device.gpu",
                t3dd_base::message!("no device of the tests yet"),
                None,
            ));
        }
        Ok(Box::new(Inert))
    }
}

/// A module of the tests that does nothing.
struct Plain;

impl ModuleDefinition for Plain {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Inert))
    }
}

static PLAIN: Plain = Plain;

static STOP_ENTERED: Latch = Latch::new();
static STOP_RELEASED: Latch = Latch::new();
static STOP_HELD: Held = Held {
    hold: Some(StepHold {
        at: HeldStep::Stop,
        entered: &STOP_ENTERED,
        released: &STOP_RELEASED,
    }),
    trim_panics: false,
};
static P_STOP_HELD: PresentModule = present("stop_held_by_command", &[], &STOP_HELD);

/// A module a command switches off (71): while its stop runs, `module.enable` (72) is deposited,
/// and applied at the pass that follows; `module.enable` (73), deposited before the module is
/// installed again, is joined. The switch-off is said once, by its invocation; both switch-ons
/// are said done at the installation.
#[test]
fn enable_while_a_command_stops_a_module_keeps_its_invocation() -> Outcome {
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let released = STOP_RELEASED.held();
    let name = "stop_held_by_command";
    let (mut host, commands) = said_host(&[&P_STOP_HELD], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until(&mut host, &mut ctx, name, ModuleState::On));
    let mut heard = Heard::of(&commands, &TOPICS)?;
    let at = place(&host, name)?;
    ask(&host, name, false, 71)?;
    send_during_a_pass(
        &mut host,
        &mut ctx,
        (&STOP_ENTERED, released),
        name,
        switch(true, 72),
    )?;
    assert_eq!(host.board().state_of(name), Some(ModuleState::Off));
    ask(&host, name, true, 73)?;
    assert!(serve_until(&mut host, &mut ctx, name, ModuleState::On));
    assert_eq!(invocations(&mut heard, &commands, STOPPED, at), [71]);
    assert_eq!(invocations(&mut heard, &commands, STARTED, at), [72, 73]);
    for invocation in [71, 72, 73] {
        assert_eq!(
            outcome(&commands, invocation)?.status,
            "done",
            "{invocation}"
        );
    }
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static INSTALL_ENTERED: Latch = Latch::new();
static INSTALL_RELEASED: Latch = Latch::new();
static INSTALL_HELD: Held = Held {
    hold: Some(StepHold {
        at: HeldStep::Install,
        entered: &INSTALL_ENTERED,
        released: &INSTALL_RELEASED,
    }),
    trim_panics: false,
};
static P_INSTALL_HELD: PresentModule = present("install_held", &[], &INSTALL_HELD);

/// Serves until the module `name` is on, the switches `sent` deposited from another thread in
/// order while its installation is held by the latches `held` (entered, released).
fn send_during_the_install(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    held: (&'static Latch, Lift<'static>),
    name: &'static str,
    sent: &[Switch],
) -> Outcome {
    let (installed, taken) = std::thread::scope(|scope| {
        let sender = switch_when_entered(scope, host.board(), held, name, sent.to_vec());
        let installed = serve_until(host, ctx, name, ModuleState::On);
        (installed, sender.join())
    });
    taken.map_err(|_| "the sender panicked")??;
    if installed {
        Ok(())
    } else {
        Err(format!("{name} was never installed").into())
    }
}

/// A switch-off (81) deposited while the module installs: it is installed, then stopped at the
/// pass that follows, `module.stopped` (81); a switch-off (82) deposited after it is joined,
/// `module.stopped` (82).
#[test]
fn disable_while_a_module_installs_keeps_its_invocation() -> Outcome {
    let scheduler = scheduler()?;
    let released = INSTALL_RELEASED.held();
    let name = "install_held";
    let (mut host, commands) = said_host(&[&P_INSTALL_HELD], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut heard = Heard::of(&commands, &TOPICS)?;
    let at = place(&host, name)?;
    ask(&host, name, true, 80)?;
    send_during_the_install(
        &mut host,
        &mut ctx,
        (&INSTALL_ENTERED, released),
        name,
        &[switch(false, 81)],
    )?;
    ask(&host, name, false, 82)?;
    assert!(serve_until(&mut host, &mut ctx, name, ModuleState::Off));
    assert_eq!(invocations(&mut heard, &commands, STARTED, at), [80]);
    assert_eq!(invocations(&mut heard, &commands, STOPPED, at), [81, 82]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static UNDO_ENTERED: Latch = Latch::new();
static UNDO_RELEASED: Latch = Latch::new();
static UNDO_HELD: Held = Held {
    hold: Some(StepHold {
        at: HeldStep::Install,
        entered: &UNDO_ENTERED,
        released: &UNDO_RELEASED,
    }),
    trim_panics: false,
};
static P_UNDO_HELD: PresentModule = present("install_undone", &[], &UNDO_HELD);

/// A switch-off (83) then a switch-on (84) deposited while the module installs: the switch-off
/// is said cancelled, the switch-on done, its state unchanged; the module runs.
#[test]
fn disable_then_enable_while_a_module_installs_answers_both() -> Outcome {
    let scheduler = scheduler()?;
    let released = UNDO_RELEASED.held();
    let name = "install_undone";
    let (mut host, commands) = said_host(&[&P_UNDO_HELD], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut heard = Heard::of(&commands, &TOPICS)?;
    let at = place(&host, name)?;
    ask(&host, name, true, 85)?;
    send_during_the_install(
        &mut host,
        &mut ctx,
        (&UNDO_ENTERED, released),
        name,
        &[switch(false, 83), switch(true, 84)],
    )?;
    assert!(rest(&mut host, &mut ctx));
    assert_eq!(host.board().state_of(name), Some(ModuleState::On));
    let cancelled = outcome(&commands, 83)?;
    assert_eq!(
        (cancelled.status.as_str(), cancelled.code.as_str()),
        ("failed", codes::STOP_CANCELLED.as_str())
    );
    assert_eq!(outcome(&commands, 84)?.status, "unchanged");
    assert_eq!(invocations(&mut heard, &commands, STOP_CANCELLED, at), [83]);
    assert_eq!(invocations(&mut heard, &commands, STARTED, at), [85, 84]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static TRIPLE_LATCH: Latch = Latch::new();
static TRIPLE: Latched = Latched {
    latch: &TRIPLE_LATCH,
    shapes_graphs: false,
};
static P_TRIPLE: PresentModule = present("triple_switch", &[], &TRIPLE);

/// On (91), off (92), on (93) while the preparation runs: the first switch-on is said cancelled,
/// the switch-off cancelled, the last switch-on done at the installation.
#[test]
fn enable_disable_enable_during_a_preparation_answers_all_three() -> Outcome {
    let scheduler = scheduler()?;
    let latch = TRIPLE_LATCH.held();
    let name = "triple_switch";
    let (mut host, commands) = said_host(&[&P_TRIPLE], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, name, true, 91)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| TRIPLE_LATCH.prepared() == 1));
    ask(&host, name, false, 92)?;
    ask(&host, name, true, 93)?;
    serve(&mut host, &mut ctx);
    drop(latch);
    assert!(serve_until(&mut host, &mut ctx, name, ModuleState::On));
    let first = outcome(&commands, 91)?;
    assert_eq!(
        (first.status.as_str(), first.code.as_str()),
        ("failed", codes::START_CANCELLED.as_str())
    );
    let off = outcome(&commands, 92)?;
    assert_eq!(
        (off.status.as_str(), off.code.as_str()),
        ("failed", codes::STOP_CANCELLED.as_str())
    );
    assert_eq!(outcome(&commands, 93)?.status, "done");
    assert_eq!(TRIPLE_LATCH.prepared(), 1, "one preparation only");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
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
static DEPENDENT_HELD: Held = Held {
    hold: Some(StepHold {
        at: HeldStep::Stop,
        entered: &HOST_STOP_ENTERED,
        released: &HOST_STOP_RELEASED,
    }),
    trim_panics: false,
};
static P_TRIM_PANICS: PresentModule = present("trim_panics", &[], &TRIM_PANICS);
static P_DEPENDENT_HELD: PresentModule = present("stop_held", &["trim_panics"], &DEPENDENT_HELD);

/// A module the host stops itself — its requirement's trim panicked —: `module.enable` (61)
/// deposited during that stop is applied at the pass that follows, and switches it on again
/// with its requirement.
#[test]
fn enable_while_the_host_stops_a_module_starts_it_again() -> Outcome {
    let scheduler = scheduler()?;
    let released = HOST_STOP_RELEASED.held();
    let name = "stop_held";
    let (mut host, commands) = said_host(&[&P_TRIM_PANICS, &P_DEPENDENT_HELD], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until(&mut host, &mut ctx, name, ModuleState::On));
    let mut trimmed = TrimReport::new();
    host.trim(TrimScope::All, &mut trimmed, None);
    send_during_a_pass(
        &mut host,
        &mut ctx,
        (&HOST_STOP_ENTERED, released),
        name,
        switch(true, 61),
    )?;
    assert!(serve_until(&mut host, &mut ctx, name, ModuleState::On));
    assert_eq!(host.board().state_of("trim_panics"), Some(ModuleState::On));
    let started = outcome(&commands, 61)?;
    assert_eq!(started.status, "done");
    assert_eq!(started.modules, ["trim_panics", "stop_held"]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static P_BASE: PresentModule = present("refused_base", &[], &PLAIN);
static P_ABOVE: PresentModule = present("refused_above", &["refused_base"], &PLAIN);

/// A switch-off of a module a dependent asked on requires is refused by the host at its pass:
/// the wait ends on `module.stop_cancelled` with `module.required`, and the answer names the
/// dependent; both run on.
#[test]
fn disable_under_an_asked_dependent_is_refused_at_its_pass() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_BASE, &P_ABOVE], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "refused_above",
        ModuleState::On
    ));
    let mut heard = Heard::of(&commands, &TOPICS)?;
    ask(&host, "refused_base", false, 101)?;
    serve(&mut host, &mut ctx);
    let refused = outcome(&commands, 101)?;
    assert_eq!(
        (refused.status.as_str(), refused.code.as_str()),
        ("failed", codes::REQUIRED.as_str())
    );
    assert_eq!(refused.required_by, ["refused_above"]);
    assert!(refused.message.contains("refused_above"), "{refused:?}");
    let at = place(&host, "refused_base")?;
    assert_eq!(
        invocations(&mut heard, &commands, STOP_CANCELLED, at),
        [101]
    );
    for name in ["refused_base", "refused_above"] {
        assert_eq!(host.board().state_of(name), Some(ModuleState::On), "{name}");
    }
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static P_ASKED_ON: PresentModule = present("asked_on_unplayed", &[], &PLAIN);
static P_ASKED_OFF: PresentModule = present("asked_off_unplayed", &[], &PLAIN);
static P_ON_OFF: PresentModule = present("asked_on_off_unplayed", &[], &PLAIN);
static P_OFF_ON: PresentModule = present("asked_off_on_unplayed", &[], &PLAIN);

/// The host stops before any pass played what commands asked since the last: a module asked on
/// (61) says its switch-on cancelled; a module running asked off (62) stops, its
/// `module.stopped` carrying that invocation; a module asked on (63) then off (64) says the
/// switch-on cancelled and the switch-off done, unchanged; a module running asked off (65)
/// then on (66) says the switch-off cancelled and the switch-on done, unchanged, then stops for
/// the stop of the host, `module.stopped` with no invocation. No invocation is left without its
/// answer, and none is answered twice.
#[test]
fn the_stop_of_the_host_answers_every_switch_asked() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(
        &[&P_ASKED_ON, &P_ASKED_OFF, &P_ON_OFF, &P_OFF_ON],
        false,
        &scheduler,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "asked_off_unplayed", true, 59)?;
    ask(&host, "asked_off_on_unplayed", true, 60)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "asked_off_unplayed",
        ModuleState::On
    ));
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "asked_off_on_unplayed",
        ModuleState::On
    ));
    assert!(rest(&mut host, &mut ctx));
    let mut heard = Heard::of(&commands, &TOPICS)?;
    ask(&host, "asked_on_unplayed", true, 61)?;
    ask(&host, "asked_off_unplayed", false, 62)?;
    ask(&host, "asked_on_off_unplayed", true, 63)?;
    ask(&host, "asked_on_off_unplayed", false, 64)?;
    ask(&host, "asked_off_on_unplayed", false, 65)?;
    ask(&host, "asked_off_on_unplayed", true, 66)?;
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    // Each event with the kind of its cause and the bit « unchanged »; the code of a switch
    // failed or cancelled is compared, that of a change is not.
    let mut said: Vec<(usize, u64, u64, u64, u64)> = heard
        .switches(&commands)
        .iter()
        .map(|said| {
            let code = if said.topic == START_FAILED || said.topic == STOP_CANCELLED {
                said.code
            } else {
                0
            };
            (said.topic, said.place, said.invocation, said.cause, code)
        })
        .collect();
    said.sort_unstable();
    let cancelled = head_of(codes::START_CANCELLED.as_str());
    let off_on = place(&host, "asked_off_on_unplayed")?;
    let mut expected: Vec<(usize, u64, u64, u64, u64)> = vec![
        (
            START_FAILED,
            place(&host, "asked_on_unplayed")?,
            61,
            0,
            cancelled,
        ),
        (
            STOPPED,
            place(&host, "asked_off_unplayed")?,
            62,
            CAUSE_COMMAND,
            0,
        ),
        (
            START_FAILED,
            place(&host, "asked_on_off_unplayed")?,
            63,
            0,
            cancelled,
        ),
        (
            STOPPED,
            place(&host, "asked_on_off_unplayed")?,
            64,
            CAUSE_COMMAND | UNCHANGED,
            0,
        ),
        (
            STOP_CANCELLED,
            off_on,
            65,
            0,
            head_of(codes::STOP_CANCELLED.as_str()),
        ),
        (STARTED, off_on, 66, CAUSE_COMMAND | UNCHANGED, 0),
        (STOPPED, off_on, 0, CAUSE_HOST_STOP, 0),
    ];
    expected.sort_unstable();
    assert_eq!(said, expected);
    // Each invocation read again by `module.get_switch_outcome`: answered, none left waiting.
    let statuses = (61..=66)
        .map(|invocation| Ok(outcome(&commands, invocation)?.status))
        .collect::<Outcome<Vec<String>>>()?;
    assert_eq!(
        statuses,
        [
            "failed",
            "done",
            "failed",
            "unchanged",
            "failed",
            "unchanged"
        ]
    );
    for name in [
        "asked_on_unplayed",
        "asked_off_unplayed",
        "asked_on_off_unplayed",
        "asked_off_on_unplayed",
    ] {
        assert_eq!(
            host.board().state_of(name),
            Some(ModuleState::Off),
            "{name}"
        );
    }
    serve(&mut host, &mut ctx);
    assert_eq!(
        heard.switches(&commands).len(),
        said.len(),
        "a switch said twice"
    );
    scheduler.stop();
    drop((heard, commands));
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static P_STOPS_FIRST: PresentModule = present("stops_first", &[], &PLAIN);
static P_STOPS_ABOVE: PresentModule = present("stops_above", &["stops_first"], &PLAIN);
static P_STOPS_LATER: PresentModule = present("stops_later", &["stops_above"], &PLAIN);

/// A switch-off of a module whose dependent stops already is done, whatever the passes: the
/// dependent asked off (111), then the module (112) in the same pass; then the dependent asked
/// off (114) at a pass whose lot is spent, its stop put off behind the stop of its own
/// dependent (116), and the module asked off (115) while the dependent, withdrawn, still runs:
/// each time, both stop, the dependent first.
#[test]
fn disable_while_a_dependent_stops_already_is_done() -> Outcome {
    let scheduler = scheduler()?;
    let present = [&P_STOPS_FIRST, &P_STOPS_ABOVE, &P_STOPS_LATER];
    let (mut host, commands) = said_host(&present, false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "stops_above", true, 110)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "stops_above",
        ModuleState::On
    ));
    let first = place(&host, "stops_first")?;
    let above = place(&host, "stops_above")?;
    let mut heard = Heard::of(&commands, &TOPICS)?;
    for (dependent_off, module_off, put_off) in [(111, 112, false), (114, 115, true)] {
        if put_off {
            ask(&host, "stops_later", true, dependent_off - 1)?;
            assert!(serve_until(
                &mut host,
                &mut ctx,
                "stops_later",
                ModuleState::On
            ));
        }
        let before = heard.switches(&commands).len();
        if put_off {
            // The stop of the dependent's own dependent takes the one unit of the spent lot:
            // the stop of the dependent is put off, the dependent withdrawn and still running.
            ask(&host, "stops_later", false, dependent_off + 2)?;
        }
        ask(&host, "stops_above", false, dependent_off)?;
        if put_off {
            serve_in(&mut host, &mut ctx, SPENT_LOT);
            assert_eq!(host.board().state_of("stops_later"), Some(ModuleState::Off));
            assert_eq!(
                host.board().state_of("stops_above"),
                Some(ModuleState::Stopping)
            );
        }
        ask(&host, "stops_first", false, module_off)?;
        assert!(rest(&mut host, &mut ctx));
        for invocation in [dependent_off, module_off] {
            let answered = outcome(&commands, invocation)?;
            assert_eq!(
                (answered.status.as_str(), answered.code.as_str()),
                ("done", ""),
                "{invocation}"
            );
        }
        assert_eq!(host.board().state_of("stops_first"), Some(ModuleState::Off));
        let stops: Vec<u64> = heard
            .switches(&commands)
            .iter()
            .skip(before)
            .filter(|said| said.topic == STOPPED && [above, first].contains(&said.place))
            .map(|said| said.place)
            .collect();
        assert_eq!(stops, [above, first]);
        ask(&host, "stops_above", true, module_off + 100)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            "stops_above",
            ModuleState::On
        ));
    }
    drop(heard);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static P_LOCKED: PresentModule = PresentModule {
    switch_needs_admin: true,
    ..present("locked_requirement", &[], &PLAIN)
};
static P_ON_LOCKED: PresentModule = present("on_locked", &["locked_requirement"], &PLAIN);

/// A switch-on without the scope `admin` never switches on a requirement that needs it: X
/// requires L, which needs `admin`; L switched off with the cascade (with `admin`), then X
/// asked on without it — in the same pass, then in two —: refused `command.permission_denied`,
/// naming L, which stays off.
#[test]
fn an_enable_without_admin_never_switches_an_admin_requirement() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_LOCKED, &P_ON_LOCKED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "on_locked",
        ModuleState::On
    ));
    let without_admin = Switch {
        sense: SwitchSense::On,
        admin: false,
        invocation: 0,
    };
    for (off, on, pass_between) in [(121, 122, false), (123, 124, true)] {
        drop(
            host.board()
                .request("locked_requirement", switch_of(false, true, off))?,
        );
        if pass_between {
            assert!(serve_until(
                &mut host,
                &mut ctx,
                "locked_requirement",
                ModuleState::Off
            ));
        }
        drop(host.board().request(
            "on_locked",
            Switch {
                invocation: on,
                ..without_admin
            },
        )?);
        assert!(rest(&mut host, &mut ctx));
        let refused = outcome(&commands, on)?;
        assert_eq!(
            (
                refused.status.as_str(),
                refused.code.as_str(),
                refused.module.as_str()
            ),
            (
                "failed",
                t3dd_command::codes::PERMISSION_DENIED.as_str(),
                "locked_requirement"
            )
        );
        assert_eq!(
            host.board().state_of("locked_requirement"),
            Some(ModuleState::Off)
        );
        ask(&host, "on_locked", true, on + 100)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            "on_locked",
            ModuleState::On
        ));
    }
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static NAMED_BLOCKED: AtomicBool = AtomicBool::new(true);
static NAMED_OPENER: KeptOpener = KeptOpener::new();
static NAMED_BLOCKS: Blocks = Blocks {
    blocked: &NAMED_BLOCKED,
    opener: &NAMED_OPENER,
};
static P_NAMED_BASE: PresentModule = present("named_base", &[], &PLAIN);
static P_NAMED_TOP: PresentModule = present("named_top", &["named_base"], &PLAIN);
static P_NAMED_BLOCKED: PresentModule = present("named_blocked", &[], &NAMED_BLOCKS);
static P_NAMED_SIDE: PresentModule = present("named_side", &["named_base"], &PLAIN);

/// The final answer names what the host decided: the modules switched on, in order, with the
/// state of each; the modules that require one a switch-off would stop, in the reverse order
/// of the sort, as its dry run names them; the capability and the reason a blocked module
/// misses; « nothing to do » as unchanged.
#[test]
fn the_final_answer_names_what_the_host_decided() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(
        &[&P_NAMED_BASE, &P_NAMED_TOP, &P_NAMED_BLOCKED, &P_NAMED_SIDE],
        false,
        &scheduler,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "named_top", true, 131)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "named_top",
        ModuleState::On
    ));
    let on = outcome(&commands, 131)?;
    assert_eq!(
        (
            on.status.as_str(),
            on.modules.as_slice(),
            on.states.as_slice()
        ),
        (
            "done",
            ["named_base".to_owned(), "named_top".to_owned()].as_slice(),
            ["on".to_owned(), "on".to_owned()].as_slice()
        )
    );
    ask(&host, "named_side", true, 130)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "named_side",
        ModuleState::On
    ));
    // The two dependents, by decreasing place: the order of a switch-off.
    let mut by: Vec<(u64, &str)> = ["named_top", "named_side"]
        .iter()
        .map(|&name| Ok((place(&host, name)?, name)))
        .collect::<Outcome<Vec<_>>>()?;
    by.sort_unstable_by(|left, right| right.cmp(left));
    let by: Vec<&str> = by.iter().map(|&(_, name)| name).collect();
    let planned = host
        .board()
        .plan("named_base", switch(false, 0))
        .err()
        .ok_or("the dry run of a switch-off under dependents is refused")?;
    assert!(planned.to_string().contains(&by.join(", ")), "{planned}");
    ask(&host, "named_base", false, 132)?;
    ask(&host, "named_top", true, 133)?;
    ask(&host, "named_blocked", true, 134)?;
    assert!(rest(&mut host, &mut ctx));
    let required = outcome(&commands, 132)?;
    assert_eq!(required.code, codes::REQUIRED.as_str());
    assert_eq!(required.required_by, by);
    // Outside `module.blocked`, neither a capability nor a reason: neither said kept.
    assert_eq!(
        (required.capability_kept, required.reason_kept),
        (false, false)
    );
    assert_eq!(outcome(&commands, 133)?.status, "unchanged");
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "named_blocked",
        ModuleState::Blocked {
            capability: "device.gpu"
        }
    ));
    ask(&host, "named_blocked", true, 135)?;
    assert!(rest(&mut host, &mut ctx));
    let blocked = outcome(&commands, 135)?;
    assert_eq!(
        (
            blocked.status.as_str(),
            blocked.code.as_str(),
            blocked.capability.as_str(),
            blocked.reason_kept
        ),
        ("failed", codes::BLOCKED.as_str(), "device.gpu", true)
    );
    assert!(blocked.reason.contains("no device"), "{blocked:?}");
    // Unblocked since, the module still has its refusal name what it missed.
    NAMED_BLOCKED.store(false, Ordering::Release);
    NAMED_OPENER.take()?.request_service();
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "named_blocked",
        ModuleState::On
    ));
    let read_again = outcome(&commands, 135)?;
    assert_eq!(
        (
            read_again.capability.as_str(),
            read_again.capability_kept,
            read_again.reason_kept
        ),
        ("device.gpu", true, true)
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static PENDING_LATCH: Latch = Latch::new();
static PENDING: Latched = Latched {
    latch: &PENDING_LATCH,
    shapes_graphs: false,
};
static P_PENDING: PresentModule = present("pending_read", &[], &PENDING);
static P_PENDING_BASE: PresentModule = present("pending_base", &[], &PLAIN);
static P_PENDING_TOP: PresentModule = present("pending_top", &["pending_base"], &PLAIN);

/// After `pending`, the outcome is read by the invocation: deposited and not applied yet, it
/// says so with the module; applied and waiting, it says the module it waits on; answered, it
/// gives the refusal `module.required` and the modules that require; unknown, not found.
#[test]
fn an_outcome_past_pending_is_read_by_its_invocation() -> Outcome {
    let scheduler = scheduler()?;
    let latch = PENDING_LATCH.held();
    let (mut host, commands) = said_host(
        &[&P_PENDING, &P_PENDING_BASE, &P_PENDING_TOP],
        false,
        &scheduler,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "pending_read", true, 141)?;
    let deposited = outcome(&commands, 141)?;
    assert_eq!(
        (deposited.status.as_str(), deposited.module.as_str()),
        ("not_applied", "pending_read")
    );
    serve(&mut host, &mut ctx);
    let waiting = outcome(&commands, 141)?;
    assert_eq!(
        (waiting.status.as_str(), waiting.module.as_str()),
        ("waiting", "pending_read")
    );
    drop(latch);
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "pending_read",
        ModuleState::On
    ));
    assert_eq!(outcome(&commands, 141)?.status, "done");
    ask(&host, "pending_top", true, 142)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "pending_top",
        ModuleState::On
    ));
    ask(&host, "pending_base", false, 143)?;
    serve(&mut host, &mut ctx);
    let refused = outcome(&commands, 143)?;
    assert_eq!(
        (refused.status.as_str(), refused.code.as_str()),
        ("failed", codes::REQUIRED.as_str())
    );
    assert_eq!(refused.required_by, ["pending_top"]);
    // Nobody waited for it: its place was given back at the answer, and the outcome is read
    // from the ring, which still names the module asked.
    assert_eq!(refused.module, "pending_base");
    assert!(
        refused
            .message
            .contains("the module pending_base is required by"),
        "{refused:?}"
    );
    assert_eq!(outcome(&commands, 9_999)?.status, "not_found");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static WHOLE_BLOCKED: AtomicBool = AtomicBool::new(true);
static WHOLE_OPENER: KeptOpener = KeptOpener::new();
static WHOLE_BLOCKS: Blocks = Blocks {
    blocked: &WHOLE_BLOCKED,
    opener: &WHOLE_OPENER,
};
static P_WHOLE_A: PresentModule = present("whole_blocked", &[], &WHOLE_BLOCKS);
static P_WHOLE_B: PresentModule = present("whole_waiting", &["whole_blocked"], &PLAIN);
static P_WHOLE_C: PresentModule = present("whole_busy", &[], &PLAIN);

/// Fixed (test): the switches of another module while a request waits behind a module blocked,
/// many times what the ring of the outcomes keeps.
const SWITCHES_WHILE_WAITING: u64 = 2_000;

/// A request that waits behind a module blocked keeps its outcome whole in its place, whatever
/// the traffic: B requires A, which blocks; `module.enable B` waits while another module
/// switches two thousand times; at the unblocking, the answer still names A and B, in order.
#[test]
fn an_outcome_waited_behind_a_blocked_module_stays_whole() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_WHOLE_A, &P_WHOLE_B, &P_WHOLE_C], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "whole_waiting", true, 151)?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        matches!(
            host.board().state_of("whole_blocked"),
            Some(ModuleState::Blocked { .. })
        )
    }));
    for at in 0..SWITCHES_WHILE_WAITING {
        ask(&host, "whole_busy", at % 2 == 0, 10_000 + at)?;
        serve(&mut host, &mut ctx);
    }
    assert_eq!(outcome(&commands, 151)?.status, "waiting");
    WHOLE_BLOCKED.store(false, Ordering::Release);
    WHOLE_OPENER.take()?.request_service();
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "whole_waiting",
        ModuleState::On
    ));
    let answered = outcome(&commands, 151)?;
    assert_eq!(answered.status, "done");
    assert_eq!(answered.modules, ["whole_blocked", "whole_waiting"]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static P_FROM_THREAD: PresentModule = present("from_another_thread", &[], &PLAIN);

/// A switch asked through the gate from another thread, while the host serves on this one,
/// keeps its answer, whichever comes first: the outcome written before the wait counts itself
/// is read at its registration, one written after is said by the event the wait reads.
#[test]
fn a_switch_posed_from_another_thread_keeps_its_answer() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_FROM_THREAD], false, &scheduler)?;
    let mut sorter = commands.event_sorter().ok_or("a sorter")?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut source = agent();
    let asked = AtomicBool::new(false);
    let waiting = std::thread::scope(|scope| {
        let sender = scope.spawn(|| {
            let request = CallRequest::json(
                ModuleEnableCommand::NAME,
                r#"{"name":"from_another_thread"}"#,
            )
            .wait(LONG_WAIT_MS);
            let ticket = commands.call(&mut source, request);
            asked.store(true, Ordering::Release);
            ticket
        });
        // The host serves while the call is made: its answer may come before the wait counts
        // itself, or after. At most the bound of a wait: a sender that failed is said by its
        // join.
        let _asked = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            asked.load(Ordering::Acquire) || {
                serve(&mut host, &mut ctx);
                false
            }
        });
        sender.join()
    })
    .map_err(|_| "the sender panicked")?;
    let CallTicket::Ready(waiting) = waiting else {
        return Err("a switch is played on the thread of its caller".into());
    };
    let mut answers = vec![waiting];
    assert!(until(|| {
        if answers.iter().any(|answer| answer.status == Status::Done) {
            return true;
        }
        serve(&mut host, &mut ctx);
        commands.sort_events(&mut sorter);
        answers.extend(commands.service_waits(&mut source));
        false
    }));
    assert_eq!(
        host.board().state_of("from_another_thread"),
        Some(ModuleState::On)
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static P_UNDECLARED: PresentModule = present("undeclared_end", &[], &PLAIN);

/// The command of `module.enable` under another name, without its declaration of an end: its
/// handler deposits, hands its receipt to a wait, and is refused the wait.
fn undeclared_enable() -> Outcome<&'static CommandSet> {
    let enable = t3dd_module::commands::SET
        .commands
        .iter()
        .find(|decl| decl.name == ModuleEnableCommand::NAME)
        .ok_or(ModuleEnableCommand::NAME)?;
    let decl: &'static CommandDecl = Box::leak(Box::new(CommandDecl {
        name: "undeclared_end.enable",
        ending: None,
        ..**enable
    }));
    let commands: &'static [&'static CommandDecl] = Box::leak(Box::new([decl]));
    Ok(Box::leak(Box::new(CommandSet {
        module: Some(ModuleName("undeclared_end")),
        commands,
        topics: &[],
    })))
}

/// A wait refused to the handler of a switch (`command.ending_undeclared`) gives the place of
/// its request back: its reader gone, the host gives it back as it answers. More refusals than
/// the reserve holds places, the host serving between them, and a switch still finds one.
#[test]
fn a_refused_ending_gives_its_place_back() -> Outcome {
    let scheduler = scheduler()?;
    let clock = t3dd_base::MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_UNDECLARED], &[], values(), clock)?;
    let settings = command_settings();
    let mut builder = RegistryBuilder::new(&[], &settings, host_facts());
    builder.with_clock(clock);
    builder.add_set(&t3dd_module::commands::SET)?;
    builder.add_set(undeclared_enable()?)?;
    builder.publish(Box::new(host.board()))?;
    let commands = std::sync::Arc::new(builder.freeze()?);
    // On from the launch: its own commands pass the gate.
    prepare_and_attach(&mut host, true, &scheduler, &commands, clock)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "undeclared_end",
        ModuleState::On
    ));
    let mut source = agent();
    let args = r#"{"name":"undeclared_end"}"#;
    // The reserve holds twice the bound per module present for the commands.
    let places = 2 * values().switch_requests_per_module + 1;
    for _ in 0..places {
        let CallTicket::Ready(refused) = commands.call(
            &mut source,
            CallRequest::json("undeclared_end.enable", args).wait(LONG_WAIT_MS),
        ) else {
            return Err("a switch is played on the thread of its caller".into());
        };
        assert_eq!(
            refused.error_code(),
            Some(t3dd_command::codes::ENDING_UNDECLARED),
            "{refused:?}"
        );
        // The host takes the request and answers it: its reader gone, the place comes back.
        serve(&mut host, &mut ctx);
    }
    let CallTicket::Ready(asked) = commands.call(
        &mut source,
        CallRequest::json(ModuleEnableCommand::NAME, args).wait(LONG_WAIT_MS),
    ) else {
        return Err("a switch is played on the thread of its caller".into());
    };
    assert_ne!(
        asked.error_code(),
        Some(codes::SWITCHES_BUSY),
        "a place stayed without its reader: {asked:?}"
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    drop(source);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static BOUND_BLOCKED: AtomicBool = AtomicBool::new(true);
static BOUND_OPENER: KeptOpener = KeptOpener::new();
static BOUND_BLOCKS: Blocks = Blocks {
    blocked: &BOUND_BLOCKED,
    opener: &BOUND_OPENER,
};
static P_BOUND_X: PresentModule = present("bound_blocked", &[], &BOUND_BLOCKS);
static P_BOUND_Y: PresentModule = present("bound_waiting", &["bound_blocked"], &PLAIN);
static P_BOUND_OTHER: PresentModule = present("bound_other", &[], &PLAIN);

/// The switch-ons that wait on one module are bounded: Y requires X, which blocks; of five
/// switch-ons of Y, four wait in its list and the fifth is refused `module.switches_busy`; and
/// another module still switches.
#[test]
fn joined_switches_are_bounded_per_module() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) =
        said_host(&[&P_BOUND_X, &P_BOUND_Y, &P_BOUND_OTHER], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    for invocation in 171..176 {
        ask(&host, "bound_waiting", true, invocation)?;
    }
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        matches!(
            host.board().state_of("bound_blocked"),
            Some(ModuleState::Blocked { .. })
        )
    }));
    for invocation in 171..175 {
        assert_eq!(
            outcome(&commands, invocation)?.status,
            "waiting",
            "{invocation}"
        );
    }
    let busy = outcome(&commands, 175)?;
    assert_eq!(
        (
            busy.status.as_str(),
            busy.code.as_str(),
            busy.module.as_str()
        ),
        ("failed", codes::SWITCHES_BUSY.as_str(), "bound_waiting")
    );
    ask(&host, "bound_other", true, 176)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bound_other",
        ModuleState::On
    ));
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    drop(BOUND_OPENER.take());
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static P_CASCADED: PresentModule = present("cascaded_base", &[], &PLAIN);
static P_GUARDED: PresentModule = PresentModule {
    switch_needs_admin: true,
    ..present("guarded_dependent", &["cascaded_base"], &PLAIN)
};

/// A switch-off with the cascade from a session without `admin` never stops a dependent that
/// needs it: refused `command.permission_denied` by its dry run and by the answer, both naming
/// the dependent; both run on.
#[test]
fn a_cascade_without_admin_never_stops_an_admin_dependent() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_CASCADED, &P_GUARDED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "guarded_dependent",
        ModuleState::On
    ));
    let cascade = Switch {
        sense: SwitchSense::Off { cascade: true },
        admin: false,
        invocation: 181,
    };
    // Its dry run, on the state the host published, refuses as the host will.
    let planned = host
        .board()
        .plan("cascaded_base", cascade)
        .err()
        .ok_or("the dry run of a cascade without admin stops an admin dependent")?;
    assert_eq!(planned.code, t3dd_command::codes::PERMISSION_DENIED);
    assert!(
        planned.to_string().contains("guarded_dependent"),
        "{planned}"
    );
    drop(host.board().request("cascaded_base", cascade)?);
    assert!(rest(&mut host, &mut ctx));
    let refused = outcome(&commands, 181)?;
    assert_eq!(
        (
            refused.status.as_str(),
            refused.code.as_str(),
            refused.module.as_str()
        ),
        (
            "failed",
            t3dd_command::codes::PERMISSION_DENIED.as_str(),
            "guarded_dependent"
        )
    );
    for name in ["cascaded_base", "guarded_dependent"] {
        assert_eq!(host.board().state_of(name), Some(ModuleState::On), "{name}");
    }
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static DROPPED_LATCH: Latch = Latch::new();
static DROPPED: Latched = Latched {
    latch: &DROPPED_LATCH,
    shapes_graphs: false,
};
static P_DROPPED: PresentModule = present("dropped_preparing", &[], &DROPPED);
static P_DROPPED_OTHER: PresentModule = present("dropped_other", &[], &PLAIN);

static P_PUT_OFF_BASE: PresentModule = present("put_off_base", &[], &PLAIN);
static P_PUT_OFF_TOP: PresentModule = present("put_off_top", &["put_off_base"], &PLAIN);

/// A host dropped after a stop put off says the switch-off done: the base and its dependent
/// running, the cascade on the base (241) at a pass whose lot is spent — the dependent stops,
/// the stop of the base is put off —, then the host dropped: `module.stopped` of 241 on the
/// base, without the bit « unchanged »: the base ran.
#[test]
fn a_host_dropped_with_a_stop_put_off_says_the_switch_off_changed() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_PUT_OFF_BASE, &P_PUT_OFF_TOP], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "put_off_top",
        ModuleState::On
    ));
    assert!(rest(&mut host, &mut ctx));
    let mut heard = Heard::of(&commands, &TOPICS)?;
    let base = place(&host, "put_off_base")?;
    drop(
        host.board()
            .request("put_off_base", switch_of(false, true, 241))?,
    );
    serve_in(&mut host, &mut ctx, SPENT_LOT);
    assert_eq!(host.board().state_of("put_off_top"), Some(ModuleState::Off));
    assert_eq!(
        host.board().state_of("put_off_base"),
        Some(ModuleState::Stopping)
    );
    let left = std::sync::Arc::downgrade(&host.board());
    drop(host);
    let stopped: Vec<(u64, u64)> = heard
        .switches(&commands)
        .iter()
        .filter(|said| said.topic == STOPPED && said.place == base)
        .map(|said| (said.invocation, said.cause))
        .collect();
    assert_eq!(stopped, [(241, CAUSE_COMMAND)]);
    assert_eq!(outcome(&commands, 241)?.status, "done");
    scheduler.stop();
    // Nothing holds the board of the host dropped with its stop put off.
    drop((heard, commands));
    assert!(
        until(|| left.upgrade().is_none()),
        "the dropped host kept its board"
    );
    Ok(())
}

/// A host dropped without its stop answers every switch: a switch-on waiting in the list of a
/// module that prepares, and a request deposited and not applied, are both refused
/// `module.host_stopped`; a request that follows is refused at once.
#[test]
fn a_host_dropped_without_its_stop_answers_every_switch() -> Outcome {
    let scheduler = scheduler()?;
    let latch = DROPPED_LATCH.held();
    let (mut host, commands) = said_host(&[&P_DROPPED, &P_DROPPED_OTHER], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "dropped_preparing", true, 191)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| DROPPED_LATCH.prepared() == 1));
    ask(&host, "dropped_other", true, 192)?;
    let board = host.board();
    drop(host);
    for invocation in [191, 192] {
        let refused = outcome(&commands, invocation)?;
        assert_eq!(
            (refused.status.as_str(), refused.code.as_str()),
            ("failed", codes::HOST_STOPPED.as_str()),
            "{invocation}"
        );
    }
    let after = board
        .request("dropped_other", switch(true, 193))
        .err()
        .map(|error| error.code);
    assert_eq!(after, Some(codes::HOST_STOPPED));
    drop(latch);
    scheduler.stop();
    // Nothing of the host dropped holds its board once the test lets it go: neither the
    // preparation in flight at the drop nor a place answered.
    let left = std::sync::Arc::downgrade(&board);
    drop((board, commands));
    assert!(
        until(|| left.upgrade().is_none()),
        "the dropped host kept its board"
    );
    Ok(())
}

static P_QUIET: PresentModule = present("quiet_switches", &[], &PLAIN);

/// A pass that applies switches allocates nothing: a module running asked off then on again,
/// both answered in the pass — the outcome in the place and in the ring, the place given back,
/// the events said —, measured on a pass once one has warmed what it fills.
#[test]
fn a_pass_that_applies_switches_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_QUIET], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "quiet_switches",
        ModuleState::On
    ));
    assert!(rest(&mut host, &mut ctx));
    let mut invocation = 201;
    let mut pass = |host: &mut ModuleHost, ctx: &mut ServiceContext<'_>| -> Outcome<u64> {
        ask(host, "quiet_switches", false, invocation)?;
        ask(host, "quiet_switches", true, invocation + 1)?;
        invocation += 2;
        let counted = allocation_counter::measure(|| {
            serve(host, ctx);
        });
        Ok(counted.count_total)
    };
    pass(&mut host, &mut ctx)?;
    assert_eq!(pass(&mut host, &mut ctx)?, 0);
    assert_eq!(
        outcome(&commands, 203)?.code,
        codes::STOP_CANCELLED.as_str()
    );
    assert_eq!(outcome(&commands, 204)?.status, "unchanged");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static P_STOPPED_BASE: PresentModule = present("stopped_base", &[], &PLAIN);
static P_STOPPED_TOP: PresentModule = present("stopped_top", &["stopped_base"], &PLAIN);

/// A pass that answers a switch-off by the stops it asks allocates nothing: B requires A, both
/// running; `module.disable A` with the cascade stops B then A in the pass, and is said done
/// by the event of the last stop — measured once a first round has warmed what it fills. The
/// switch-on between two rounds posts the preparation of B, whose job is boxed once per module
/// posted, a cost the design admits: it is outside the measure.
#[test]
fn a_pass_that_answers_a_cascade_by_its_stops_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_STOPPED_BASE, &P_STOPPED_TOP], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let round =
        |host: &mut ModuleHost, ctx: &mut ServiceContext<'_>, invocation: u64| -> Outcome<u64> {
            assert!(serve_until(host, ctx, "stopped_top", ModuleState::On));
            assert!(rest(host, ctx));
            drop(
                host.board()
                    .request("stopped_base", switch_of(false, true, invocation))?,
            );
            let counted = allocation_counter::measure(|| {
                serve(host, ctx);
            });
            for name in ["stopped_base", "stopped_top"] {
                assert_eq!(
                    host.board().state_of(name),
                    Some(ModuleState::Off),
                    "{name}"
                );
            }
            let answered = outcome(&commands, invocation)?;
            assert_eq!(answered.status, "done");
            assert_eq!(answered.modules, ["stopped_top", "stopped_base"]);
            ask(host, "stopped_top", true, invocation + 1)?;
            Ok(counted.count_total)
        };
    round(&mut host, &mut ctx, 211)?;
    assert_eq!(round(&mut host, &mut ctx, 213)?, 0);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static P_SPELLED_BASE: PresentModule = PresentModule {
    switch_needs_admin: true,
    ..present("spelled_base", &[], &PLAIN)
};
static P_SPELLED_1: PresentModule = present("spelled_1", &["spelled_base"], &PLAIN);
static P_SPELLED_2: PresentModule = present("spelled_2", &["spelled_base", "spelled_1"], &PLAIN);
static P_SPELLED_3: PresentModule = present(
    "spelled_3",
    &["spelled_base", "spelled_1", "spelled_2"],
    &PLAIN,
);
static P_SPELLED_4: PresentModule = present(
    "spelled_4",
    &["spelled_base", "spelled_1", "spelled_2", "spelled_3"],
    &PLAIN,
);
static P_SPELLED_5: PresentModule = present(
    "spelled_5",
    &[
        "spelled_base",
        "spelled_1",
        "spelled_2",
        "spelled_3",
        "spelled_4",
    ],
    &PLAIN,
);

/// A pass that walks the requirements of a module all written out allocates nothing: each
/// module requires every module before it, the first needs `admin`; `module.enable` of the
/// last, without `admin`, walks the five below it and is refused at its pass, naming the first
/// — measured once a first round on a shorter part of the graph has warmed what it fills. The
/// mechanics of the requests allocate nothing; the switch-on of a module keeps one cost, which
/// the design admits: the post of its preparation boxes the job handed to the scheduler, once
/// per module posted, outside an image. A refused switch-on posts nothing: the measure stops
/// before any post.
#[test]
fn a_pass_that_walks_requirements_written_out_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let present = [
        &P_SPELLED_BASE,
        &P_SPELLED_1,
        &P_SPELLED_2,
        &P_SPELLED_3,
        &P_SPELLED_4,
        &P_SPELLED_5,
    ];
    let (mut host, commands) = said_host(&present, false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let round = |host: &mut ModuleHost,
                 ctx: &mut ServiceContext<'_>,
                 (name, invocation): (&str, u64)|
     -> Outcome<u64> {
        let enable = Switch {
            sense: SwitchSense::On,
            admin: false,
            invocation,
        };
        drop(host.board().request(name, enable)?);
        let counted = allocation_counter::measure(|| {
            serve(host, ctx);
        });
        let refused = outcome(&commands, invocation)?;
        assert_eq!(
            (
                refused.status.as_str(),
                refused.code.as_str(),
                refused.module.as_str()
            ),
            (
                "failed",
                t3dd_command::codes::PERMISSION_DENIED.as_str(),
                "spelled_base"
            )
        );
        Ok(counted.count_total)
    };
    // The first round walks two requirements only: the walk of the measured round goes past
    // anything it could have warmed.
    round(&mut host, &mut ctx, ("spelled_2", 222))?;
    assert_eq!(round(&mut host, &mut ctx, ("spelled_5", 223))?, 0);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static TORN_BASE: Held = Held {
    hold: None,
    trim_panics: true,
};
static P_TORN_BASE: PresentModule = present("torn_base", &[], &TORN_BASE);
static P_TORN_LEFT: PresentModule = present("torn_left", &["torn_base"], &PLAIN);
static P_TORN_RIGHT: PresentModule = present("torn_right", &["torn_base"], &PLAIN);
static P_TORN_TOP: PresentModule = present("torn_top", &["torn_left", "torn_right"], &PLAIN);

/// A pass that tears down a module whose trim panicked allocates nothing: a diamond — two
/// modules require the base, a fourth requires both — all running; the trim of the base panics,
/// outside the measure (the panic carries its own payload); the pass that follows stops the
/// three dependents in the reverse order and tears the base down, its walk of the dependents
/// and its acts included — measured once a first round has warmed what it fills, the diamond
/// switched on again between the rounds, outside the measure.
#[test]
fn a_pass_that_tears_down_a_panic_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let present = [&P_TORN_BASE, &P_TORN_LEFT, &P_TORN_RIGHT, &P_TORN_TOP];
    let (mut host, commands) = said_host(&present, false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let round =
        |host: &mut ModuleHost, ctx: &mut ServiceContext<'_>, invocation: u64| -> Outcome<u64> {
            ask(host, "torn_top", true, invocation)?;
            assert!(serve_until(host, ctx, "torn_top", ModuleState::On));
            assert!(rest(host, ctx));
            let mut trimmed = TrimReport::new();
            host.trim(TrimScope::All, &mut trimmed, None);
            let counted = allocation_counter::measure(|| {
                serve(host, ctx);
            });
            for name in ["torn_base", "torn_left", "torn_right", "torn_top"] {
                assert_eq!(
                    host.board().state_of(name),
                    Some(ModuleState::Off),
                    "{name}"
                );
            }
            // The order of the pass, read in the history: the dependents by decreasing place,
            // then the base.
            let mut order = Vec::new();
            for name in ["torn_left", "torn_right", "torn_top"] {
                order.push(u32::try_from(place(host, name)?)?);
            }
            order.sort_unstable_by(|left, right| right.cmp(left));
            order.push(u32::try_from(place(host, "torn_base")?)?);
            let recorded: Vec<u32> = history(host)
                .iter()
                .rev()
                .take(order.len())
                .rev()
                .map(|&(at, _)| at)
                .collect();
            assert_eq!(recorded, order, "the reverse order of the sort");
            Ok(counted.count_total)
        };
    round(&mut host, &mut ctx, 231)?;
    assert_eq!(round(&mut host, &mut ctx, 232)?, 0);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static ASKED_OFF_BASE: Held = Held {
    hold: None,
    trim_panics: true,
};
static ASKED_OFF_TOP_LATCH: Latch = Latch::new();
static ASKED_OFF_TOP: Latched = Latched {
    latch: &ASKED_OFF_TOP_LATCH,
    shapes_graphs: false,
};
static P_ASKED_OFF_BASE: PresentModule = present("asked_off_base", &[], &ASKED_OFF_BASE);
static P_ASKED_OFF_TOP: PresentModule =
    present("asked_off_top", &["asked_off_base"], &ASKED_OFF_TOP);

/// A failure never rewrites the end of a module asked off, on the real host: the base runs;
/// its dependent asked on (251) prepares, held; the cascade on the base (252) withdraws both;
/// the trim of the base panics before its stop. The dependent is still listed stopping after
/// the pass, and once its preparation comes it is off, its end recorded once, for the command
/// 252, with `module.start_cancelled` — never `failure`; the base ends by its own panic.
#[test]
fn a_failure_never_rewrites_the_end_of_a_module_asked_off() -> Outcome {
    let scheduler = scheduler()?;
    let latch = ASKED_OFF_TOP_LATCH.held();
    let present = [&P_ASKED_OFF_BASE, &P_ASKED_OFF_TOP];
    let (mut host, commands) = said_host(&present, false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "asked_off_base", true, 250)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "asked_off_base",
        ModuleState::On
    ));
    let mut heard = Heard::of(&commands, &TOPICS)?;
    let top = place(&host, "asked_off_top")?;
    ask(&host, "asked_off_top", true, 251)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| ASKED_OFF_TOP_LATCH.prepared() == 1));
    let before = history(&host).len();
    drop(
        host.board()
            .request("asked_off_base", switch_of(false, true, 252))?,
    );
    let mut trimmed = TrimReport::new();
    host.trim(TrimScope::All, &mut trimmed, None);
    serve(&mut host, &mut ctx);
    assert_eq!(
        host.board().state_of("asked_off_top"),
        Some(ModuleState::Stopping)
    );
    drop(latch);
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "asked_off_top",
        ModuleState::Off
    ));
    assert!(rest(&mut host, &mut ctx));
    let recorded: Vec<ChangeCause> = history(&host)
        .iter()
        .skip(before)
        .filter(|(at, _)| u64::from(*at) == top)
        .map(|(_, cause)| *cause)
        .collect();
    assert_eq!(recorded, [ChangeCause::Command { invocation: 252 }]);
    // Its switch-on cancelled, and its end — it never ran, off as it was: unchanged — said for
    // 252 with the code its history does not keep. One event of each topic: their order across
    // topics is not kept.
    let mut ends: Vec<(usize, u64, u64, u64)> = heard
        .switches(&commands)
        .iter()
        .filter(|said| said.place == top)
        .map(|said| (said.topic, said.invocation, said.cause, said.code))
        .collect();
    ends.sort_unstable();
    let cancelled = head_of(codes::START_CANCELLED.as_str());
    assert_eq!(
        ends,
        [
            (START_FAILED, 251, 0, cancelled),
            (STOPPED, 252, CAUSE_COMMAND | UNCHANGED, cancelled)
        ]
    );
    // The base, asked off by 252 as well, ends by its own panic: the end of a module that ran
    // and is torn down, whatever withdrew it; its change is said as the panic's, and 252 is
    // answered done, saying its own command.
    let base = place(&host, "asked_off_base")?;
    assert_eq!(
        host.board().state_of("asked_off_base"),
        Some(ModuleState::Off)
    );
    let base_recorded: Vec<ChangeCause> = history(&host)
        .iter()
        .skip(before)
        .filter(|(at, _)| u64::from(*at) == base)
        .map(|(_, cause)| *cause)
        .collect();
    assert_eq!(base_recorded, [ChangeCause::Failure]);
    let base_ends: Vec<(usize, u64, u64, u64)> = heard
        .switches(&commands)
        .iter()
        .filter(|said| said.place == base)
        .map(|said| (said.topic, said.invocation, said.cause, said.code))
        .collect();
    let panicked = head_of(codes::PANICKED.as_str());
    assert_eq!(
        base_ends,
        [
            (STOPPED, 0, CAUSE_FAILURE, panicked),
            (STOPPED, 252, CAUSE_COMMAND, 0)
        ]
    );
    assert_eq!(outcome(&commands, 252)?.status, "done");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static SAME_INSTANT_LATCH: Latch = Latch::new();
static SAME_INSTANT: Latched = Latched {
    latch: &SAME_INSTANT_LATCH,
    shapes_graphs: false,
};
static P_SAME_INSTANT: PresentModule = present("same_instant", &[], &SAME_INSTANT);

/// Two switch-ons of a module that is starting (261, 262) each get their `module.started`, at
/// one instant: the change of the installation, said once in time — the history holds one
/// change for both.
#[test]
fn two_switch_ons_of_a_starting_module_say_the_same_instant() -> Outcome {
    let scheduler = scheduler()?;
    let latch = SAME_INSTANT_LATCH.held();
    let (mut host, commands) = said_host(&[&P_SAME_INSTANT], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut heard = Heard::of(&commands, &TOPICS)?;
    let at = place(&host, "same_instant")?;
    let before = history(&host).len();
    ask(&host, "same_instant", true, 261)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| SAME_INSTANT_LATCH.prepared() == 1));
    ask(&host, "same_instant", true, 262)?;
    serve(&mut host, &mut ctx);
    drop(latch);
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "same_instant",
        ModuleState::On
    ));
    let started: Vec<(u64, u64)> = heard
        .said(&commands)
        .iter()
        .filter(|(topic, words)| *topic == STARTED && words[0] == at)
        .map(|(_, words)| (words[2], words[3]))
        .collect();
    assert_eq!(started.len(), 2, "{started:?}");
    assert_eq!(
        started
            .iter()
            .map(|&(invocation, _)| invocation)
            .collect::<Vec<_>>(),
        [261, 262]
    );
    assert_eq!(started[0].1, started[1].1, "one change, one instant");
    assert_eq!(history(&host).len(), before + 1, "one change recorded");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static OTHER_BASE_LATCH: Latch = Latch::new();
static OTHER_BASE: Latched = Latched {
    latch: &OTHER_BASE_LATCH,
    shapes_graphs: false,
};
static P_OTHER_BASE: PresentModule = present("other_base", &[], &OTHER_BASE);
static P_OTHER_TOP: PresentModule = present("other_top", &["other_base"], &PLAIN);

/// A requirement asked on by the switch-on of another module (10), both withdrawn while the
/// preparation of the requirement runs — the module (11), then the requirement (12) —: that
/// switch-on is said cancelled once on each module, on the module by its own answer, on the
/// requirement, on which nothing waits, by the host alone; at the outcome of the requirement,
/// its switch-off is said stopped, and its end is recorded once, for the command that
/// withdrew it.
#[test]
fn a_requirement_asked_by_another_says_its_cancelled_start() -> Outcome {
    let scheduler = scheduler()?;
    let latch = OTHER_BASE_LATCH.held();
    let (mut host, commands) = said_host(&[&P_OTHER_BASE, &P_OTHER_TOP], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut heard = Heard::of(&commands, &TOPICS)?;
    let (base, top) = (place(&host, "other_base")?, place(&host, "other_top")?);
    let before = history(&host).len();
    ask(&host, "other_top", true, 10)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| OTHER_BASE_LATCH.prepared() == 1));
    ask(&host, "other_top", false, 11)?;
    ask(&host, "other_base", false, 12)?;
    serve(&mut host, &mut ctx);
    drop(latch);
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "other_base",
        ModuleState::Off
    ));
    assert!(rest(&mut host, &mut ctx));
    let cancelled = head_of(codes::START_CANCELLED.as_str());
    let mut failed: Vec<(u64, u64, u64)> = heard
        .switches(&commands)
        .iter()
        .filter(|said| said.topic == START_FAILED)
        .map(|said| (said.place, said.invocation, said.code))
        .collect();
    failed.sort_unstable();
    let mut expected = vec![(base, 10, cancelled), (top, 10, cancelled)];
    expected.sort_unstable();
    assert_eq!(failed, expected, "each cancelled start said once");
    assert_eq!(invocations(&mut heard, &commands, STOPPED, base), [12]);
    assert_eq!(invocations(&mut heard, &commands, STOPPED, top), [11]);
    let answered = outcome(&commands, 10)?;
    assert_eq!(
        (answered.status.as_str(), answered.code.as_str()),
        ("failed", codes::START_CANCELLED.as_str())
    );
    let recorded: Vec<ChangeCause> = history(&host)
        .iter()
        .skip(before)
        .filter(|(at, _)| u64::from(*at) == base)
        .map(|(_, cause)| *cause)
        .collect();
    assert_eq!(recorded, [ChangeCause::Command { invocation: 12 }]);
    for name in ["other_base", "other_top"] {
        assert_eq!(
            host.board().state_of(name),
            Some(ModuleState::Off),
            "{name}"
        );
    }
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
