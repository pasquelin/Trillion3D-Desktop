//! Switches that cross a step of the host: a command deposits its request whole, and the host
//! alone decides it at its next pass, with the view of every module; each request has one
//! answer, said by the event that ends it, and read again by `module.get_switch_outcome`.
//! Each test is held by a latch, never by a delay.

use core::sync::atomic::{AtomicBool, Ordering};

use super::common::{
    CAUSE_HOST_STOP, Held, HeldStep, Inert, KeptOpener, Latch, LatchHeld, Latched, Outcome,
    StepHold, TRACK, ask, closed, head_of, present, result, said_host, scheduler, serve,
    serve_until, switch_of, switch_when_entered, until, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::EngineError;
use t3dd_command::{EVENT_PAYLOAD_WORDS, Registry};
use t3dd_module::commands::SwitchOutcomeEntry;
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext,
    PreparedModule, PresentModule, ServiceContext, Switch, SwitchSense, codes,
};

/// The switch `on` of the module, by `invocation`, without the cascade.
pub(super) fn switch(on: bool, invocation: u64) -> Switch {
    switch_of(on, false, invocation)
}

/// Deposits the switch `sent` of `name` from another thread while node S3 runs the step held
/// by `entered` and `released`, in one pass.
pub(super) fn send_during_a_pass(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    (entered, released): (&'static Latch, LatchHeld),
    name: &'static str,
    sent: Switch,
) -> Outcome {
    let taken = std::thread::scope(|scope| {
        let sender = switch_when_entered(scope, host.board(), (entered, released), name, sent);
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
const START_FAILED: u64 = 0;
/// The rank of `module.started`.
const STARTED: u64 = 1;
/// The rank of `module.stopped`.
const STOPPED: u64 = 2;
/// The rank of `module.stop_cancelled`.
const STOP_CANCELLED: u64 = 3;

/// The events of `TOPICS` heard from now on.
struct Heard {
    inner: super::common::Heard,
}

impl Heard {
    fn of(commands: &Registry) -> Outcome<Self> {
        Ok(Self {
            inner: super::common::Heard::of(commands, &TOPICS)?,
        })
    }

    /// Every event heard so far: the rank of its topic, the place of the module, the
    /// invocation, the fourth word (the code of a switch-on failed) and the fifth (the cause of
    /// a change).
    fn rows(&mut self, commands: &Registry) -> Vec<[u64; 5]> {
        self.inner
            .said(commands)
            .iter()
            .map(|(topic, words): &(usize, [u64; EVENT_PAYLOAD_WORDS])| {
                [
                    u64::try_from(*topic).unwrap_or(u64::MAX),
                    words[0],
                    words[2],
                    words[3],
                    words[4],
                ]
            })
            .collect()
    }

    /// The invocations said on the topic of rank `topic` for the module at `place`, in order.
    fn invocations(&mut self, commands: &Registry, topic: u64, place: u64) -> Vec<u64> {
        self.rows(commands)
            .iter()
            .filter(|row| row[0] == topic && row[1] == place)
            .map(|row| row[2])
            .collect()
    }
}

/// What `module.get_switch_outcome` says of `invocation`.
fn outcome(commands: &Registry, invocation: u64) -> Outcome<SwitchOutcomeEntry> {
    result(
        commands,
        "module.get_switch_outcome",
        &format!("{{\"invocation\":\"{invocation}\"}}"),
    )
}

/// The place of `name` on the board of `host`.
fn place(host: &ModuleHost, name: &str) -> Outcome<u64> {
    Ok(u64::try_from(
        host.board().place_of(name).ok_or("a module of the test")?,
    )?)
}

/// Serves until nothing is pending: the rest of the host.
fn rest(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> bool {
    until(|| {
        serve(host, ctx);
        !host.board().pending()
    })
}

/// A module whose preparation says it blocked while `blocked` holds, keeping its opener in
/// `opener` for the test to ask its service; prepared otherwise.
struct Blocks {
    blocked: &'static AtomicBool,
    opener: &'static KeptOpener,
}

impl ModuleDefinition for Blocks {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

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
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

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
        track: TRACK,
        world: &mut world,
    };
    assert!(serve_until(&mut host, &mut ctx, name, ModuleState::On));
    let mut heard = Heard::of(&commands)?;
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
    assert_eq!(heard.invocations(&commands, STOPPED, at), [71]);
    assert_eq!(heard.invocations(&commands, STARTED, at), [72, 73]);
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
/// order while its installation is held by `entered` and `released`.
fn send_during_the_install(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    (entered, released): (&'static Latch, LatchHeld),
    name: &'static str,
    sent: &[Switch],
) -> Outcome {
    let board = host.board();
    let sent: Vec<Switch> = sent.to_vec();
    std::thread::scope(|scope| -> Outcome {
        let sender = scope.spawn(move || {
            let deposited = entered
                .pass()
                .map_err(|error| error.to_string())
                .and_then(|()| {
                    sent.iter().try_for_each(|&switch| {
                        board
                            .request(name, switch)
                            .map(drop)
                            .map_err(|error| error.to_string())
                    })
                });
            released.open();
            deposited
        });
        assert!(serve_until(host, ctx, name, ModuleState::On));
        Ok(sender.join().map_err(|_| "the sender panicked")??)
    })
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
        track: TRACK,
        world: &mut world,
    };
    let mut heard = Heard::of(&commands)?;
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
    assert_eq!(heard.invocations(&commands, STARTED, at), [80]);
    assert_eq!(heard.invocations(&commands, STOPPED, at), [81, 82]);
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
        track: TRACK,
        world: &mut world,
    };
    let mut heard = Heard::of(&commands)?;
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
    assert_eq!(heard.invocations(&commands, STOP_CANCELLED, at), [83]);
    assert_eq!(heard.invocations(&commands, STARTED, at), [85, 84]);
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
        track: TRACK,
        world: &mut world,
    };
    ask(&host, name, true, 91)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| TRIPLE_LATCH.prepared() == 1));
    ask(&host, name, false, 92)?;
    ask(&host, name, true, 93)?;
    serve(&mut host, &mut ctx);
    latch.open();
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
        track: TRACK,
        world: &mut world,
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
        track: TRACK,
        world: &mut world,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "refused_above",
        ModuleState::On
    ));
    let mut heard = Heard::of(&commands)?;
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
    assert_eq!(heard.invocations(&commands, STOP_CANCELLED, at), [101]);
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
        track: TRACK,
        world: &mut world,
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
    let mut heard = Heard::of(&commands)?;
    ask(&host, "asked_on_unplayed", true, 61)?;
    ask(&host, "asked_off_unplayed", false, 62)?;
    ask(&host, "asked_on_off_unplayed", true, 63)?;
    ask(&host, "asked_on_off_unplayed", false, 64)?;
    ask(&host, "asked_off_on_unplayed", false, 65)?;
    ask(&host, "asked_off_on_unplayed", true, 66)?;
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    let rows = heard.rows(&commands);
    let off_on = place(&host, "asked_off_on_unplayed")?;
    assert!(
        rows.iter()
            .any(|row| [row[0], row[1], row[2], row[4]] == [STOPPED, off_on, 0, CAUSE_HOST_STOP]),
        "the stop of the host says its cause: {rows:?}"
    );
    // The code of a switch-on failed is compared; the fourth word of the other events is not.
    let mut said: Vec<[u64; 4]> = rows
        .iter()
        .map(|row| {
            let code = if row[0] == START_FAILED { row[3] } else { 0 };
            [row[0], row[1], row[2], code]
        })
        .collect();
    said.sort_unstable();
    let cancelled = head_of(codes::START_CANCELLED.as_str());
    let mut expected = vec![
        [
            START_FAILED,
            place(&host, "asked_on_unplayed")?,
            61,
            cancelled,
        ],
        [STOPPED, place(&host, "asked_off_unplayed")?, 62, 0],
        [
            START_FAILED,
            place(&host, "asked_on_off_unplayed")?,
            63,
            cancelled,
        ],
        [STOPPED, place(&host, "asked_on_off_unplayed")?, 64, 0],
        [
            STOP_CANCELLED,
            place(&host, "asked_off_on_unplayed")?,
            65,
            0,
        ],
        [STARTED, place(&host, "asked_off_on_unplayed")?, 66, 0],
        [STOPPED, place(&host, "asked_off_on_unplayed")?, 0, 0],
    ];
    expected.sort_unstable();
    assert_eq!(said, expected);
    let unchanged: Vec<&str> = [63, 64, 65, 66]
        .iter()
        .map(|&invocation| outcome(&commands, invocation))
        .collect::<Outcome<Vec<_>>>()?
        .iter()
        .map(|entry| match entry.status.as_str() {
            "failed" => "failed",
            "unchanged" => "unchanged",
            _ => "other",
        })
        .collect();
    assert_eq!(unchanged, ["failed", "unchanged", "failed", "unchanged"]);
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
        heard.rows(&commands).len(),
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

/// A switch-off of a module whose dependent stops already is done, whatever the passes: the
/// dependent asked off (111), then the module (112) in the same pass, then the same with a pass
/// between them (114, 115): each time, both stop, the dependent first.
#[test]
fn disable_while_a_dependent_stops_already_is_done() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_STOPS_FIRST, &P_STOPS_ABOVE], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "stops_above",
        ModuleState::On
    ));
    let first = place(&host, "stops_first")?;
    let above = place(&host, "stops_above")?;
    let mut heard = Heard::of(&commands)?;
    for (dependent_off, module_off, pass_between) in [(111, 112, false), (114, 115, true)] {
        let before = heard.rows(&commands).len();
        ask(&host, "stops_above", false, dependent_off)?;
        if pass_between {
            serve(&mut host, &mut ctx);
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
            .rows(&commands)
            .iter()
            .skip(before)
            .filter(|row| row[0] == STOPPED)
            .map(|row| row[1])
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
        track: TRACK,
        world: &mut world,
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

/// The final answer names what the host decided: the modules switched on, in order, with the
/// state of each; the modules that require one a switch-off would stop; the capability and the
/// reason a blocked module misses; « nothing to do » as unchanged.
#[test]
fn the_final_answer_names_what_the_host_decided() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(
        &[&P_NAMED_BASE, &P_NAMED_TOP, &P_NAMED_BLOCKED],
        false,
        &scheduler,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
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
    ask(&host, "named_base", false, 132)?;
    ask(&host, "named_top", true, 133)?;
    ask(&host, "named_blocked", true, 134)?;
    assert!(rest(&mut host, &mut ctx));
    let required = outcome(&commands, 132)?;
    assert_eq!(required.code, codes::REQUIRED.as_str());
    assert_eq!(required.required_by, ["named_top"]);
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
        (read_again.capability.as_str(), read_again.reason_kept),
        ("device.gpu", true)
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
        track: TRACK,
        world: &mut world,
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
    latch.open();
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
        track: TRACK,
        world: &mut world,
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

/// A request deposited from another thread than the gate, its outcome written before anyone
/// reads it, keeps its answer.
///
/// No fault of its own makes it fall yet: nobody waits for the answer, so an outcome written
/// before a wait begins is not played here; only a fault that breaks every switch — a deposit
/// that wakes nobody — does. It proves that a request deposited from another thread is applied.
#[test]
fn a_switch_posed_from_another_thread_keeps_its_answer() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_FROM_THREAD], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let board = host.board();
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                board
                    .request("from_another_thread", switch(true, 161))
                    .map(drop)
                    .map_err(|error| error.to_string())
            })
            .join()
    })
    .map_err(|_| "the sender panicked")??;
    drop(board);
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "from_another_thread",
        ModuleState::On
    ));
    assert_eq!(outcome(&commands, 161)?.status, "done");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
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
        track: TRACK,
        world: &mut world,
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
/// needs it: refused `command.permission_denied` by the answer, which names the dependent; both
/// run on.
#[test]
fn a_cascade_without_admin_never_stops_an_admin_dependent() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_CASCADED, &P_GUARDED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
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
        track: TRACK,
        world: &mut world,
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
    latch.open();
    scheduler.stop();
    drop((board, commands));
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
        track: TRACK,
        world: &mut world,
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
/// by the event of the last stop — measured once a first round has warmed what it fills.
#[test]
fn a_pass_that_answers_a_cascade_by_its_stops_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_STOPPED_BASE, &P_STOPPED_TOP], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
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
/// — measured once a first round on a shorter part of the graph has warmed what it fills. (A
/// switch-on that goes on posts the preparation of each module it asks, a job handed to the
/// scheduler: outside this measure.)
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
        track: TRACK,
        world: &mut world,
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
