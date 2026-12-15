//! The answer of `module.enable` and `module.disable` waits for the end of their request: the
//! gate holds the call, without a thread, until the host answers the request and says it by the
//! event of the module named; past the wait asked, `pending`, which names the command that reads
//! the outcome again.

use super::common::{
    Fault, Log, Witness, closed, result, said_host, scheduler, serve, until, witness, world,
};
use t3dd_base::test_support::Outcome;
use t3dd_base::{NS_PER_MS, TrackId};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, CallTicket, Envelope, EventSorter, Grants,
    Registry, SourceId, Status,
};
use t3dd_module::commands::{
    ModuleDisableCommand, ModuleEnableCommand, ModuleGetSwitchOutcomeCommand,
};
use t3dd_module::commands::{SwitchOutcomeEntry, Switched};
use t3dd_module::{ChangeCause, ModuleHost, ModuleState, PresentModule, ServiceContext, codes};

/// A wait no test outlives.
pub(super) const LONG_WAIT_MS: u32 = 60_000;

/// A wait whose deadline a test meets.
const SHORT_WAIT_MS: u32 = 1;

/// An agent linked to the engine, granted every class but `admin`.
pub(super) fn agent() -> CallSource {
    CallSource::new(
        2,
        CallOrigin::Link,
        Grants::NONE.grant_all(),
        (AuthorKind::Agent, 1),
        false,
    )
}

/// Calls `command` with `args` from `source`, waiting up to `wait_ms` for its end: the envelope
/// the gate gives at once — `pending` while the wait holds the call.
fn switch_call(
    registry: &Registry,
    source: &mut CallSource,
    (command, args): (&str, &str),
    wait_ms: u32,
) -> Outcome<Box<Envelope>> {
    match registry.call(source, CallRequest::json(command, args).wait(wait_ms)) {
        CallTicket::Ready(envelope) => Ok(envelope),
        CallTicket::Queued(_) => Err("a switch is played on the thread of its caller".into()),
    }
}

/// Serves the host and sorts the events until a wait of `source` gives an answer: the first.
fn serve_until_answered(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    (registry, sorter): (&Registry, &mut EventSorter),
    source: &mut CallSource,
) -> Outcome<Box<Envelope>> {
    let mut answer = None;
    until(|| {
        serve(host, ctx);
        registry.sort_events(sorter);
        answer = registry.service_waits(source).into_iter().next();
        answer.is_some()
    });
    answer.ok_or_else(|| "no wait was answered".into())
}

/// The modules and states of the final answer of a switch.
fn switched(envelope: &Envelope) -> Outcome<(Vec<String>, Vec<String>)> {
    let switched = envelope
        .result_as::<Switched>()
        .ok_or("the final answer of a switch")?;
    assert_eq!(switched.invocation, envelope.invocation.number());
    Ok((switched.modules.clone(), switched.states.clone()))
}

static LOG: Log = Log::new();
static ROOT: Witness = witness("end_root", &LOG);
static LEAF: Witness = witness("end_leaf", &LOG);
static P_ROOT: PresentModule = super::common::present("end_root", &[], &ROOT);
static P_LEAF: PresentModule = super::common::present("end_leaf", &["end_root"], &LEAF);
static FALLING: Witness = Witness {
    fault: Fault::PreparePanics,
    ..witness("end_falling", &LOG)
};
static P_FALLING: PresentModule = super::common::present("end_falling", &[], &FALLING);

/// `module.enable` answers once the module is installed: `done`, with the module switched on
/// and its state read again; its place is given back, the wait ended.
#[test]
fn enable_answers_when_installed() -> Outcome {
    answers_when_installed(agent())
}

/// A switch called from a source replayed ends its wait on the event of its end, as a live
/// one: the event carries the whole invocation, the turn of replay of its source included.
#[test]
fn a_replayed_switch_ends_on_its_event() -> Outcome {
    let replayed = CallSource::replay(
        REPLAY_RUN,
        SourceId::live(REPLAYED_SOURCE),
        Grants::NONE.grant_all(),
    );
    answers_when_installed(replayed)
}

/// Fixed (structure): the turn of replay and the recorded source of the replayed calls.
const REPLAY_RUN: u32 = 3;
/// See `REPLAY_RUN`.
const REPLAYED_SOURCE: u32 = 2;

/// `module.enable` called from `source` answers once the module is installed, `done`, the module
/// switched on and its state read again, at the event of its end, which carries its whole
/// invocation and the module named.
fn answers_when_installed(mut source: CallSource) -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_ROOT], false, &scheduler)?;
    let mut sorter = commands.event_sorter().ok_or("a sorter")?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let args = (ModuleEnableCommand::NAME, r#"{"name":"end_root"}"#);
    let waiting = switch_call(&commands, &mut source, args, LONG_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert!(waiting.answer_follows, "{waiting:?}");
    let answer = &serve_until_answered(&mut host, &mut ctx, (&commands, &mut sorter), &mut source)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(answer.invocation, waiting.invocation);
    assert_eq!(
        switched(answer)?,
        (vec!["end_root".to_owned()], vec!["on".to_owned()])
    );
    assert_eq!(host.board().state_of("end_root"), Some(ModuleState::On));
    // The event that ends it carries its invocation and the module named: the wait ends on it,
    // never later on a look at its deadline.
    let started = commands.topic("module.started").ok_or("the topic")?;
    let invocation = waiting.invocation;
    let records = commands.read_events(&[started], 0, 8).events;
    assert!(
        records.iter().any(|record| {
            record.invocation == (invocation.source.to_word(), invocation.seq)
                && record.payload[0] == 0
        }),
        "{records:?}"
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// Past the wait asked, `module.enable` answers `pending`, naming `module.get_switch_outcome`,
/// which gives the outcome by the number of the invocation once the host answered.
#[test]
fn enable_says_pending_past_its_wait() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_ROOT], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut source = agent();
    let args = (ModuleEnableCommand::NAME, r#"{"name":"end_root"}"#);
    let waiting = switch_call(&commands, &mut source, args, SHORT_WAIT_MS)?;
    // The first answer gives the number of its invocation already.
    let first = waiting
        .result_as::<Switched>()
        .ok_or("the first answer of a switch")?;
    assert_eq!(first.invocation, waiting.invocation.number(), "{waiting:?}");
    // The host never served: the deadline passes with nothing answered.
    let until_ns = commands.clock().now().0 + u64::from(SHORT_WAIT_MS) * NS_PER_MS;
    assert!(until(|| commands.clock().now().0 > until_ns));
    let mut answers = Vec::new();
    assert!(until(|| {
        answers = commands.service_waits(&mut source);
        !answers.is_empty()
    }));
    let answer = answers.first().ok_or("an answer")?;
    assert_eq!(answer.status, Status::Pending, "{answer:?}");
    assert_eq!(
        answer.after_pending,
        Some(ModuleGetSwitchOutcomeCommand::NAME)
    );
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.board().state_of("end_root") == Some(ModuleState::On)
    }));
    let invocation = first.invocation;
    let outcome: SwitchOutcomeEntry = result(
        &commands,
        ModuleGetSwitchOutcomeCommand::NAME,
        &format!(r#"{{"invocation":"{invocation}"}}"#),
    )?;
    assert_eq!(outcome.status, "done", "{outcome:?}");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A switch-on that fails ends its wait on `module.start_failed`: the answer is the error of
/// the failure, with its code.
#[test]
fn enable_fails_on_its_event() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_FALLING], false, &scheduler)?;
    let mut sorter = commands.event_sorter().ok_or("a sorter")?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut source = agent();
    let args = (ModuleEnableCommand::NAME, r#"{"name":"end_falling"}"#);
    switch_call(&commands, &mut source, args, LONG_WAIT_MS)?;
    let answer = &serve_until_answered(&mut host, &mut ctx, (&commands, &mut sorter), &mut source)?;
    assert_eq!(
        answer.error_code(),
        Some(codes::PREPARE_INTERRUPTED),
        "{answer:?}"
    );
    assert_eq!(host.board().state_of("end_falling"), Some(ModuleState::Off));
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A switch-off undone by a switch-on that came before its stop ends its wait on
/// `module.stop_cancelled`, with that code; the switch-on, with nothing to do, is `unchanged`.
#[test]
fn an_undone_disable_ends_its_wait() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_ROOT], true, &scheduler)?;
    let mut sorter = commands.event_sorter().ok_or("a sorter")?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.board().state_of("end_root") == Some(ModuleState::On)
    }));
    let mut source = agent();
    let off = (
        ModuleDisableCommand::NAME,
        r#"{"name":"end_root","cascade":false}"#,
    );
    let disabling = switch_call(&commands, &mut source, off, LONG_WAIT_MS)?;
    let on = (ModuleEnableCommand::NAME, r#"{"name":"end_root"}"#);
    let enabling = switch_call(&commands, &mut source, on, LONG_WAIT_MS)?;
    let mut answers = Vec::new();
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        commands.sort_events(&mut sorter);
        answers.extend(commands.service_waits(&mut source));
        answers.len() == 2
    }));
    let of = |invocation| {
        answers
            .iter()
            .find(|answer| answer.invocation == invocation)
            .ok_or("an answer of each switch")
    };
    let undone = of(disabling.invocation)?;
    assert_eq!(
        undone.error_code(),
        Some(codes::STOP_CANCELLED),
        "{undone:?}"
    );
    assert_eq!(of(enabling.invocation)?.status, Status::Unchanged);
    assert_eq!(host.board().state_of("end_root"), Some(ModuleState::On));
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The wait of `module.enable` of a module ends on the event of that module: the module it
/// requires starts first, with the same invocation, and does not end it; the answer names both,
/// in order, both on.
#[test]
fn enable_waits_for_the_named_module() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_ROOT, &P_LEAF], false, &scheduler)?;
    let mut sorter = commands.event_sorter().ok_or("a sorter")?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut source = agent();
    let args = (ModuleEnableCommand::NAME, r#"{"name":"end_leaf"}"#);
    switch_call(&commands, &mut source, args, LONG_WAIT_MS)?;
    let answer = &serve_until_answered(&mut host, &mut ctx, (&commands, &mut sorter), &mut source)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(host.board().state_of("end_leaf"), Some(ModuleState::On));
    assert_eq!(
        switched(answer)?,
        (
            vec!["end_root".to_owned(), "end_leaf".to_owned()],
            vec!["on".to_owned(), "on".to_owned()]
        )
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The wait of `module.disable` with `cascade` ends on the stop of the module named, which the
/// reverse order of the sort makes the last: the answer names the dependent then the module,
/// both off.
#[test]
fn disable_cascade_waits_for_the_named_module() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_ROOT, &P_LEAF], true, &scheduler)?;
    let mut sorter = commands.event_sorter().ok_or("a sorter")?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.board().state_of("end_leaf") == Some(ModuleState::On)
    }));
    let mut source = agent();
    let args = (
        ModuleDisableCommand::NAME,
        r#"{"name":"end_root","cascade":true}"#,
    );
    switch_call(&commands, &mut source, args, LONG_WAIT_MS)?;
    let answer = &serve_until_answered(&mut host, &mut ctx, (&commands, &mut sorter), &mut source)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(host.board().state_of("end_root"), Some(ModuleState::Off));
    assert_eq!(
        switched(answer)?,
        (
            vec!["end_leaf".to_owned(), "end_root".to_owned()],
            vec!["off".to_owned(), "off".to_owned()]
        )
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The codes of the module of the tests that fails with a code of its own.
mod own_codes {
    t3dd_base::error_codes! {
        /// The preparation of the module of the tests failed on purpose.
        pub OWN_FAILURE = "end_coded.failed";
    }
}

/// A module whose preparation fails with a code its own list declares.
struct OwnCoded;

impl t3dd_module::ModuleDefinition for OwnCoded {
    fn declare(&self) -> Result<t3dd_module::ModuleDeclarations, t3dd_base::EngineError> {
        super::common::declaring(|declared| declared.error_codes(&own_codes::LIST))
    }

    fn prepare(
        &self,
        _context: &mut t3dd_module::PrepareContext<'_>,
    ) -> Result<Box<dyn t3dd_module::PreparedModule>, t3dd_base::EngineError> {
        Err(t3dd_base::EngineError::new(
            own_codes::OWN_FAILURE,
            t3dd_base::message!("the module of the tests fails on purpose"),
        ))
    }
}

static OWN_CODED: OwnCoded = OwnCoded;
static P_OWN_CODED: PresentModule = super::common::present("end_coded", &[], &OWN_CODED);

/// A switch-on whose preparation fails with a code the module declares answers that code as it
/// is: the commands name it among the codes of the modules present.
#[test]
fn a_switch_failed_with_a_code_of_its_module_answers_that_code() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_OWN_CODED], false, &scheduler)?;
    let mut sorter = commands.event_sorter().ok_or("a sorter")?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut source = agent();
    let args = (ModuleEnableCommand::NAME, r#"{"name":"end_coded"}"#);
    switch_call(&commands, &mut source, args, LONG_WAIT_MS)?;
    let answer = &serve_until_answered(&mut host, &mut ctx, (&commands, &mut sorter), &mut source)?;
    assert_eq!(
        answer.error_code(),
        Some(own_codes::OWN_FAILURE),
        "{answer:?}"
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
