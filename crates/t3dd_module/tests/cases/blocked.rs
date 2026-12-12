//! A preparation that says itself blocked (docs/design/core.md §3.7): the module waits, its life
//! kept — a thread that watches for what it misses lives on —; that thread asks its service and
//! the preparation runs again, for the same life, with what it kept; switched off while it
//! waits, its life ends and what it kept drops.

use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use t3dd_base::test_support::Outcome;

use super::common::{
    Heard, Inert, Log, Step, Witness, ask, call, closed, commands, head_of, install_launch,
    open_thread, place, prepared_host, present, put_facts, result, said_host, scheduler, serve,
    serve_until, serve_with, settings_service, until, witness, world,
};
use t3dd_base::{EngineError, TrackId};
use t3dd_command::{CallRequest, EVENT_PAYLOAD_WORDS, Registry};
use t3dd_module::commands::{HostStatus, ModuleList, SwitchOutcomeEntry};
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext,
    PreparedModule, PresentModule, ServiceContext, codes,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{FactSet, FactValue};
use t3dd_tasks::Scheduler;

/// What the capability the tests miss is named.
const CARD: &str = "test_card";

/// How long a watching thread waits for its card before it looks at its stop again: it sleeps
/// meanwhile, as its thread says.
const WATCH_PAUSE: Duration = Duration::from_millis(1);

/// What a blocked module keeps: a number, and a count of its drops.
pub(super) struct Kept {
    pub(super) number: u32,
    pub(super) dropped: &'static AtomicUsize,
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

/// What one watcher module of the tests sees.
struct Seen {
    /// The drops of what it kept.
    dropped: AtomicUsize,
    /// What each of its preparations took back of what it kept.
    took_back: Mutex<Vec<Option<u32>>>,
    /// What tells its watching thread the card came.
    arrive: Mutex<Option<Sender<()>>>,
    /// The threads of its watching that ended.
    watchers_ended: AtomicUsize,
}

impl Seen {
    const fn new() -> Self {
        Self {
            dropped: AtomicUsize::new(0),
            took_back: Mutex::new(Vec::new()),
            arrive: Mutex::new(None),
            watchers_ended: AtomicUsize::new(0),
        }
    }

    fn took_back(&self) -> Vec<Option<u32>> {
        self.took_back
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Tells the watching thread the card came.
    fn card_arrives(&self) -> Outcome {
        self.arrive
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .ok_or("no watching thread was started")?
            .send(())?;
        Ok(())
    }
}

/// A module whose first preparation finds no card: it starts a thread that watches for one,
/// keeps a number, and says itself blocked; the next takes the number back and runs.
struct Watcher {
    seen: &'static Seen,
}

impl ModuleDefinition for Watcher {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let kept = context
            .take_kept()
            .and_then(|kept| kept.downcast::<Kept>().ok());
        self.seen
            .took_back
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(kept.as_ref().map(|kept| kept.number));
        if kept.is_some() {
            return Ok(Box::new(Inert));
        }
        let (arrive, arrived) = channel::<()>();
        *self
            .seen
            .arrive
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(arrive);
        let opener = context.opener().clone();
        let seen = self.seen;
        open_thread(
            context.opener(),
            "test-card-watch",
            Box::new(move |thread| {
                while !thread.should_stop() {
                    match arrived.recv_timeout(WATCH_PAUSE) {
                        Ok(()) => opener.request_service(),
                        Err(RecvTimeoutError::Timeout) => {}
                        // No card can come any more: it waits for its stop alone.
                        Err(RecvTimeoutError::Disconnected) => std::thread::sleep(WATCH_PAUSE),
                    }
                }
                seen.watchers_ended.fetch_add(1, Ordering::Relaxed);
            }),
        )?;
        Err(context.blocked(
            CARD,
            t3dd_base::message!("no card of the tests yet"),
            Some(Box::new(Kept {
                number: 7,
                dropped: &self.seen.dropped,
            })),
        ))
    }
}

static RESTART_SEEN: Seen = Seen::new();
static RESTART: Watcher = Watcher {
    seen: &RESTART_SEEN,
};
static P_RESTART: PresentModule = present("restart_watch", &[], &RESTART);

/// A preparation blocked at the launch leaves the start whole and the module blocked, naming
/// what it misses, lot after lot; its thread asks its service, and the preparation runs again
/// with what it kept, and the module is installed.
#[test]
fn a_blocked_preparation_restarts_on_request() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_RESTART], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    let blocked = Some(ModuleState::Blocked { capability: CARD });
    for _ in 0..5 {
        serve(&mut host, &mut ctx);
        assert_eq!(host.board().state_of("restart_watch"), blocked);
    }
    assert_eq!(RESTART_SEEN.took_back(), [None]);
    RESTART_SEEN.card_arrives()?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "restart_watch",
        ModuleState::On
    ));
    assert_eq!(RESTART_SEEN.took_back(), [None, Some(7)]);
    assert_eq!(RESTART_SEEN.dropped.load(Ordering::Relaxed), 1);
    // The stop of the host asks its watching thread to stop: nothing of the test runs on.
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    assert!(until(|| RESTART_SEEN
        .watchers_ended
        .load(Ordering::Relaxed)
        > 0));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static DISABLED_SEEN: Seen = Seen::new();
static DISABLED: Watcher = Watcher {
    seen: &DISABLED_SEEN,
};
static P_DISABLED: PresentModule = present("disabled_watch", &[], &DISABLED);

/// A module switched off while it waits blocked ends its life: what it kept drops, and its
/// watching thread is asked to stop, and ends.
#[test]
fn a_blocked_module_disabled_closes_what_it_kept() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_DISABLED], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(
        host.board().state_of("disabled_watch"),
        Some(ModuleState::Blocked { capability: CARD })
    );
    ask(&host, "disabled_watch", false, 2)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "disabled_watch",
        ModuleState::Off
    ));
    assert_eq!(DISABLED_SEEN.dropped.load(Ordering::Relaxed), 1);
    assert!(
        until(|| DISABLED_SEEN.watchers_ended.load(Ordering::Relaxed) > 0),
        "the watching thread never ended"
    );
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static SAYING_SEEN: Seen = Seen::new();
static SAYING: Watcher = Watcher { seen: &SAYING_SEEN };
static P_SAYING: PresentModule = present("saying_watch", &[], &SAYING);
static ASIDE_LOG: Log = Log::new();
static ASIDE: Witness = witness("a_first", &ASIDE_LOG);
/// A module placed first, never switched on: the watcher is at the place 1.
static P_ASIDE: PresentModule = present("a_first", &[], &ASIDE);

/// An event carries only numbers: `module.blocked` the place of the module, then the head of
/// the hash of the capability it misses; `module.unblocked` the place alone.
#[test]
fn blocked_and_unblocked_carry_the_place_and_the_capability() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_ASIDE, &P_SAYING], false, &scheduler)?;
    let place = place(&host, "saying_watch")?;
    assert_eq!(place, 1);
    let mut heard = Heard::of(&commands, &["module.blocked", "module.unblocked"])?;

    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "saying_watch", true, 3)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "saying_watch",
        ModuleState::Blocked { capability: CARD }
    ));
    let list: ModuleList = result(&commands, "module.list", "{}")?;
    let listed: Vec<(&str, &str)> = list
        .modules
        .iter()
        .map(|entry| (entry.state.as_str(), entry.capability.as_str()))
        .collect();
    assert_eq!(listed, [("off", ""), ("blocked", CARD)]);
    let status: HostStatus = result(&commands, "module.status", "{}")?;
    let blocked: Vec<(&str, &str, u64)> = status
        .blocked
        .iter()
        .map(|entry| {
            (
                entry.module.as_str(),
                entry.capability.as_str(),
                entry.capability_head,
            )
        })
        .collect();
    assert_eq!(blocked, [("saying_watch", CARD, head_of(CARD))]);
    SAYING_SEEN.card_arrives()?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "saying_watch",
        ModuleState::On
    ));
    let status: HostStatus = result(&commands, "module.status", "{}")?;
    assert!(status.blocked.is_empty(), "unblocked");
    let said = heard.said(&commands);
    let mut blocked_words = [0; EVENT_PAYLOAD_WORDS];
    blocked_words[0] = place;
    blocked_words[1] = head_of(CARD);
    let mut unblocked_words = [0; EVENT_PAYLOAD_WORDS];
    unblocked_words[0] = place;
    assert_eq!(said, [(0, blocked_words), (1, unblocked_words)]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    // Its watching thread holds the opener of its life until it ends.
    assert!(until(
        || SAYING_SEEN.watchers_ended.load(Ordering::Relaxed) > 0
    ));
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The preparations of the module blocked once.
static ONCE_PREPARED: AtomicUsize = AtomicUsize::new(0);

/// A module whose first preparation says it blocked, with no thread to unblock it; every later
/// preparation runs.
struct BlockedOnce;

impl ModuleDefinition for BlockedOnce {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        if ONCE_PREPARED.fetch_add(1, Ordering::Relaxed) == 0 {
            return Err(context.blocked(
                CARD,
                t3dd_base::message!("no card of the tests yet"),
                None,
            ));
        }
        Ok(Box::new(Inert))
    }
}

static ONCE: BlockedOnce = BlockedOnce;
static P_ONCE: PresentModule = present("once_blocked", &[], &ONCE);

/// A module blocked, then switched off, whose next life is prepared at once, says no
/// unblocking: the life that was blocked ended with its switch-off.
#[test]
fn unblocked_is_not_said_for_a_life_never_blocked() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_ONCE], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.unblocked"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let blocked = ModuleState::Blocked { capability: CARD };
    for (invocation, on, state) in [
        (4, true, blocked),
        (5, false, ModuleState::Off),
        (6, true, ModuleState::On),
    ] {
        ask(&host, "once_blocked", on, invocation)?;
        assert!(serve_until(&mut host, &mut ctx, "once_blocked", state));
    }
    assert!(heard.said(&commands).is_empty());
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static NEEDY_LOG: Log = Log::new();
static NEEDY: Witness = witness("needy", &NEEDY_LOG);
/// A module that needs the fact `os`, which the settings of the tests do not give at first.
static P_NEEDY: PresentModule = PresentModule {
    needs: &[NEEDED_FACT],
    ..present("needy", &[], &NEEDY)
};
/// The same, for the test where the fact comes: a log of its own.
static WOKEN_LOG: Log = Log::new();
static WOKEN: Witness = witness("needy", &WOKEN_LOG);
static P_WOKEN: PresentModule = PresentModule {
    needs: &[NEEDED_FACT],
    ..present("needy", &[], &WOKEN)
};

/// The fact the needy module needs: one the engine knows.
const NEEDED_FACT: &str = "os";

/// The invocation that asks the needy module on.
const NEEDY_INVOCATION: u64 = 331;

/// What `needy_blocked` gives: the host, its registry, its settings service.
type NeedyParts = (ModuleHost, Arc<Registry>, SettingsService);

/// Asks the needy module `needy` on, its fact absent, and serves until it waits blocked.
fn needy_blocked(
    needy: &'static PresentModule,
    scheduler: &Scheduler,
    ctx: &mut ServiceContext<'_>,
) -> Outcome<NeedyParts> {
    let (mut host, commands) = said_host(&[needy], false, scheduler)?;
    let mut service = settings_service(&[], &[], FactSet::new(), &[])?;
    ask(&host, "needy", true, NEEDY_INVOCATION)?;
    assert!(until(|| {
        serve_with(&mut host, ctx, &mut service);
        host.board().state_of("needy")
            == Some(ModuleState::Blocked {
                capability: NEEDED_FACT,
            })
    }));
    Ok((host, commands, service))
}

/// A module whose needed fact is absent waits blocked, its code not run: `module.list` and
/// `module.status` say it blocked with the fact it misses, its switch-on waits on it, and a second
/// switch-on is refused `module.blocked`, dry run included.
#[test]
fn blocked_module_says_why() -> Outcome {
    let scheduler = scheduler()?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let (mut host, commands, mut service) = needy_blocked(&P_NEEDY, &scheduler, &mut ctx)?;
    assert!(NEEDY_LOG.of(Step::Prepare).is_empty(), "its code ran");
    let list: ModuleList = result(&commands, "module.list", "{}")?;
    let entry = list
        .modules
        .iter()
        .find(|entry| entry.name == "needy")
        .ok_or("needy in the list")?;
    assert_eq!(
        (entry.state.as_str(), entry.capability.as_str()),
        ("blocked", NEEDED_FACT)
    );
    // Its switch-on waits on it: it starts by itself once the fact comes.
    let outcome: SwitchOutcomeEntry = result(
        &commands,
        "module.get_switch_outcome",
        &format!(r#"{{"invocation":"{NEEDY_INVOCATION}"}}"#),
    )?;
    assert_eq!(
        (outcome.status.as_str(), outcome.module.as_str()),
        ("waiting", "needy")
    );
    let status: HostStatus = result(&commands, "module.status", "{}")?;
    let blocked = status.blocked.first().ok_or("a module blocked")?;
    assert_eq!(
        (blocked.module.as_str(), blocked.capability.as_str()),
        ("needy", NEEDED_FACT)
    );
    // A second switch-on is refused with the fact it misses and why, at the next pass.
    let second = call(
        &commands,
        CallRequest::json("module.enable", r#"{"name":"needy"}"#),
    )?;
    serve_with(&mut host, &mut ctx, &mut service);
    let refused: SwitchOutcomeEntry = result(
        &commands,
        "module.get_switch_outcome",
        &format!(r#"{{"invocation":"{}"}}"#, second.invocation.number()),
    )?;
    assert_eq!(
        (refused.status.as_str(), refused.code.as_str()),
        ("failed", codes::BLOCKED.as_str())
    );
    assert_eq!(refused.capability, NEEDED_FACT);
    assert!(refused.reason.contains(NEEDED_FACT), "{refused:?}");
    let again = call(
        &commands,
        CallRequest::json("module.enable", r#"{"name":"needy"}"#).dry_run(),
    )?;
    assert_eq!(again.error_code(), Some(codes::BLOCKED), "{again:?}");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A module blocked for a fact it needs starts by itself once the fact comes, while it is asked
/// on: prepared again, then installed.
#[test]
fn a_blocked_module_wakes_when_its_fact_comes() -> Outcome {
    let scheduler = scheduler()?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let (mut host, commands, mut service) = needy_blocked(&P_WOKEN, &scheduler, &mut ctx)?;
    put_facts(
        &mut service,
        &commands,
        FactSet::new().with(NEEDED_FACT, FactValue::Text(Box::from("test"))),
    );
    assert!(until(|| {
        serve_with(&mut host, &mut ctx, &mut service);
        host.board().state_of("needy") == Some(ModuleState::On)
    }));
    assert_eq!(WOKEN_LOG.of(Step::Install), ["needy"]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static LATE_LOG: Log = Log::new();
static LATE: Witness = witness("needy", &LATE_LOG);
static P_LATE: PresentModule = PresentModule {
    needs: &[NEEDED_FACT],
    ..present("needy", &[], &LATE)
};

/// A fact that comes while the preparation of its module runs on a copy without it: the module
/// says itself blocked after the host saw the facts move, and is woken all the same, the host
/// looking at the facts of now as it takes the block.
#[test]
fn a_fact_that_comes_during_the_preparation_wakes_its_module() -> Outcome {
    let scheduler = scheduler()?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let (mut host, commands) = said_host(&[&P_LATE], false, &scheduler)?;
    let mut service = settings_service(&[], &[], FactSet::new(), &[])?;
    ask(&host, "needy", true, NEEDY_INVOCATION)?;
    // The preparation is posted on the facts of now, without the one it needs.
    assert!(until(|| {
        serve_with(&mut host, &mut ctx, &mut service);
        host.board().state_of("needy") == Some(ModuleState::Starting)
    }));
    // The fact comes before the host takes the outcome of that preparation.
    put_facts(
        &mut service,
        &commands,
        FactSet::new().with(NEEDED_FACT, FactValue::Text(Box::from("test"))),
    );
    assert!(until(|| {
        serve_with(&mut host, &mut ctx, &mut service);
        host.board().state_of("needy") == Some(ModuleState::On)
    }));
    assert_eq!(LATE_LOG.of(Step::Install), ["needy"]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The command of the needy module that answers the block itself
/// (`when_module_off = answers_blocked`): refused while the module is off, it reaches the module
/// while it waits blocked.
static PINGED_ANSWER: t3dd_command::CommandDecl = t3dd_command::CommandDecl {
    phase: t3dd_command::Phase::Immediate,
    scope: t3dd_command::Scope::Global,
    when_module_off: t3dd_command::WhenModuleOff::AnswersBlocked,
    examples: &[t3dd_command::Example {
        args: "{}",
        result: None,
    }],
    ..t3dd_command::CommandDecl::new(
        "pinged.get_answer",
        "Answer from the module of the tests, or say why it cannot.",
        <t3dd_command::NoArgs as t3dd_reflect::Reflected>::TYPE_DESC,
        <t3dd_command::NoArgs as t3dd_reflect::Reflected>::TYPE_DESC,
        t3dd_command::Entry::Observe(answer_the_block),
    )
};

/// The command of the needy module that reads its state (`when_module_off = refuse`, the
/// default): the gate answers for it while the module is off or blocked.
static PINGED_STATE: t3dd_command::CommandDecl = t3dd_command::CommandDecl {
    phase: t3dd_command::Phase::Immediate,
    scope: t3dd_command::Scope::Global,
    examples: &[t3dd_command::Example {
        args: "{}",
        result: None,
    }],
    ..t3dd_command::CommandDecl::new(
        "pinged.get_state",
        "Read the state of the module of the tests.",
        <t3dd_command::NoArgs as t3dd_reflect::Reflected>::TYPE_DESC,
        <t3dd_command::NoArgs as t3dd_reflect::Reflected>::TYPE_DESC,
        t3dd_command::Entry::Observe(read_the_state),
    )
};

/// The code by which the command of the needy module that answers the block says it itself.
fn said_by_the_module() -> t3dd_base::ErrorCode {
    codes::STEP_FAILED
}

/// What the command that answers the block answers: the module says it itself.
fn answer_the_block(
    _args: &dyn t3dd_reflect::Reflect,
    _out: &mut dyn t3dd_reflect::Reflect,
    _ctx: &mut t3dd_command::ObserveCtx<'_>,
) -> t3dd_command::HandlerResult {
    Err(t3dd_command::CommandError::new(
        said_by_the_module(),
        t3dd_base::message!("the module of the tests waits blocked, and says so itself"),
    ))
}

/// What the command that reads the state answers once it reaches the module: done.
fn read_the_state(
    _args: &dyn t3dd_reflect::Reflect,
    _out: &mut dyn t3dd_reflect::Reflect,
    _ctx: &mut t3dd_command::ObserveCtx<'_>,
) -> t3dd_command::HandlerResult {
    Ok(t3dd_command::Applied::Done)
}

/// The command of the needy module that needs a window, which the host of the tests lacks; it
/// is allowed while the module is off, so that only the capability refuses it.
static PINGED_VIEW: t3dd_command::CommandDecl = t3dd_command::CommandDecl {
    phase: t3dd_command::Phase::Immediate,
    scope: t3dd_command::Scope::Global,
    when_module_off: t3dd_command::WhenModuleOff::Allow,
    requires: t3dd_command::Capabilities::WINDOW,
    examples: &[t3dd_command::Example {
        args: "{}",
        result: None,
    }],
    ..t3dd_command::CommandDecl::new(
        "pinged.get_view",
        "Read the view of the module of the tests.",
        <t3dd_command::NoArgs as t3dd_reflect::Reflected>::TYPE_DESC,
        <t3dd_command::NoArgs as t3dd_reflect::Reflected>::TYPE_DESC,
        t3dd_command::Entry::Observe(read_the_state),
    )
};

/// The set of commands of the needy module.
static PINGED_SET: t3dd_command::CommandSet = t3dd_command::CommandSet {
    module: Some(t3dd_base::ModuleName("pinged")),
    commands: &[&PINGED_ANSWER, &PINGED_STATE, &PINGED_VIEW],
    topics: &[],
};

/// A module that needs the fact `os` and declares a command: its code never runs here, the fact
/// absent.
struct Pinged;

impl ModuleDefinition for Pinged {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.commands(&PINGED_SET);
        })
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Inert))
    }
}

static PINGED: Pinged = Pinged;
static P_PINGED: PresentModule = PresentModule {
    needs: &[NEEDED_FACT],
    ..present("pinged", &[], &PINGED)
};

/// The gate tells a module blocked from a module off, and `command.list` reads what it reads.
/// Off, both commands of the module are refused, `command.module_off`. Blocked once switched on
/// in play: a command that reads the state of the module is refused `module.blocked`, with what
/// the module misses, and listed unavailable for that reason; one that answers the block itself
/// reaches the module, and is listed available.
#[test]
fn the_gate_lets_a_blocked_module_say_why() -> Outcome {
    let scheduler = scheduler()?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let clock = t3dd_base::MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_PINGED], &[], super::common::values(), clock)?;
    let settings = super::common::command_settings();
    let mut builder =
        t3dd_command::RegistryBuilder::new(&[], &settings, super::common::host_facts());
    builder.with_clock(clock);
    builder.add_set(&t3dd_command::CORE_SET)?;
    builder.add_set(&t3dd_module::commands::SET)?;
    builder.add_set(&PINGED_SET)?;
    builder.publish(Box::new(host.board()))?;
    let commands = Arc::new(builder.freeze()?);
    super::common::prepare_and_attach(&mut host, false, &scheduler, &commands, clock)?;
    let mut service = settings_service(&[], &[], FactSet::new(), &[])?;
    let refused =
        |commands: &Registry, name: &str| -> Outcome<(Option<t3dd_base::ErrorCode>, String)> {
            let envelope = call(commands, CallRequest::json(name, "{}"))?;
            let said = envelope
                .error
                .as_ref()
                .map(|error| error.0.to_string())
                .unwrap_or_default();
            Ok((envelope.error_code(), said))
        };
    let off = Some(t3dd_command::codes::MODULE_OFF);
    assert_eq!(refused(&commands, "pinged.get_answer")?.0, off);
    assert_eq!(refused(&commands, "pinged.get_state")?.0, off);
    ask(&host, "pinged", true, NEEDY_INVOCATION)?;
    assert!(until(|| {
        serve_with(&mut host, &mut ctx, &mut service);
        matches!(
            host.board().state_of("pinged"),
            Some(ModuleState::Blocked { .. })
        )
    }));
    assert_eq!(
        refused(&commands, "pinged.get_answer")?.0,
        Some(said_by_the_module())
    );
    let (code, said) = refused(&commands, "pinged.get_state")?;
    assert_eq!(code, Some(codes::BLOCKED), "{said}");
    assert!(said.contains(NEEDED_FACT), "{said}");
    let listing = call(
        &commands,
        CallRequest::json("command.list", r#"{"module":"pinged"}"#),
    )?;
    let list = t3dd_command::test_support::envelope_json(&commands, &listing);
    let listed = |name: &str| {
        list["result"]["commands"]
            .as_array()
            .and_then(|entries| entries.iter().find(|entry| entry["name"] == name))
            .map(|entry| {
                (
                    entry["available"].as_bool().unwrap_or_default(),
                    entry["reason"].as_str().unwrap_or_default().to_owned(),
                )
            })
    };
    assert_eq!(listed("pinged.get_answer"), Some((true, String::new())));
    let (available, reason) = listed("pinged.get_state").ok_or("listed")?;
    assert!(!available, "{reason}");
    assert!(
        reason.starts_with(codes::BLOCKED.as_str()) && reason.contains(NEEDED_FACT),
        "{reason}"
    );
    // A command the gate refuses for a capability the host lacks is listed unavailable for
    // it, and left out of the commands available.
    let (available, reason) = listed("pinged.get_view").ok_or("listed")?;
    assert!(
        !available && reason.starts_with(t3dd_command::codes::UNSUPPORTED_IN_MODE.as_str()),
        "{reason}"
    );
    let only = call(
        &commands,
        CallRequest::json(
            "command.list",
            r#"{"module":"pinged","available_only":true}"#,
        ),
    )?;
    let only = t3dd_command::test_support::envelope_json(&commands, &only);
    let names: Vec<&str> = only["result"]["commands"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry["name"].as_str())
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(names, ["pinged.get_answer"]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static SLOW_LATCH: super::common::Latch = super::common::Latch::new();

/// A module that declares the needy module's commands and whose preparation waits for its
/// latch: while it waits, the module starts.
struct Slow;

impl ModuleDefinition for Slow {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.commands(&PINGED_SET);
        })
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        SLOW_LATCH.pass()?;
        Ok(Box::new(Inert))
    }
}

static SLOW: Slow = Slow;
static P_SLOW: PresentModule = present("pinged", &[], &SLOW);

/// While a module asked on starts, the gate says so — `module.starting`, worth calling again —,
/// never that it is off, which would advise to switch on a module asked on already; once it is
/// installed, the command reaches it.
#[test]
fn the_gate_says_a_module_starting() -> Outcome {
    let scheduler = scheduler()?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let clock = t3dd_base::MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_SLOW], &[], super::common::values(), clock)?;
    let settings = super::common::command_settings();
    let mut builder =
        t3dd_command::RegistryBuilder::new(&[], &settings, super::common::host_facts());
    builder.with_clock(clock);
    builder.add_set(&t3dd_module::commands::SET)?;
    builder.add_set(&PINGED_SET)?;
    builder.publish(Box::new(host.board()))?;
    let commands = Arc::new(builder.freeze()?);
    super::common::prepare_and_attach(&mut host, false, &scheduler, &commands, clock)?;
    let state = |commands: &Registry| -> Outcome<Option<t3dd_base::ErrorCode>> {
        Ok(call(commands, CallRequest::json("pinged.get_state", "{}"))?.error_code())
    };
    assert_eq!(state(&commands)?, Some(t3dd_command::codes::MODULE_OFF));
    let held = SLOW_LATCH.held();
    ask(&host, "pinged", true, NEEDY_INVOCATION)?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.board().state_of("pinged") == Some(ModuleState::Starting)
    }));
    let starting = call(&commands, CallRequest::json("pinged.get_state", "{}"))?;
    assert_eq!(
        starting.error_code(),
        Some(t3dd_command::codes::MODULE_STARTING),
        "{starting:?}"
    );
    held.open();
    assert!(serve_until(&mut host, &mut ctx, "pinged", ModuleState::On));
    assert_eq!(state(&commands)?, None);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
