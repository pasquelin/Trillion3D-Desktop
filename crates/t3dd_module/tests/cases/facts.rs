//! The facts a module gives (docs/design/core.md §3.6, §3.7): declared, checked against the
//! facts the engine knows at the declaration, published through the outbox the preparation
//! hands, and taken off the board by the facade; and what the preparation is handed to open
//! its threads under its name.

use std::sync::{Mutex, PoisonError};

use super::common::{
    DIRECTORY, Outcome, TRACK, commands, install_launch, prepared_host, present, scheduler, serve,
    values, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, ModuleName, MonotonicClock};
use t3dd_module::{
    FactOutbox, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext, Switch,
    codes,
};
use t3dd_settings::{FactSet, FactValue};

/// The fact the tests give: one whose provider, in the facts the engine knows, is `facade`.
const GIVEN: &str = "os";

/// A fact of the same provider the witness does not declare.
const NOT_DECLARED: &str = "arch";

/// The module a preparation was handed the opener of, and what its two publications answered.
type Seen = (ModuleName, Result<(), EngineError>, Result<(), EngineError>);

/// What the preparations of the witness saw.
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

/// A module that declares the facts `gives`, publishes one it declared and one it did not.
struct Giver {
    gives: &'static [&'static str],
}

impl ModuleDefinition for Giver {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for fact in self.gives {
            declared.fact(fact);
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let out = context.facts_out();
        let given = out.publish(GIVEN, FactValue::Text(Box::from("test-os")));
        let refused = out.publish(NOT_DECLARED, FactValue::Text(Box::from("test-arch")));
        SEEN.lock().unwrap_or_else(PoisonError::into_inner).push((
            context.opener().module(),
            given,
            refused,
        ));
        Ok(Box::new(Giver { gives: self.gives }))
    }
}

impl PreparedModule for Giver {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Giver {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static FACADE: Giver = Giver { gives: &[GIVEN] };
static P_FACADE: PresentModule = present("facade", &[], &FACADE);

/// The preparation publishes a fact it declared and is refused one it did not; the opener it
/// was handed is of its module; the refused fact never reaches the board.
#[test]
fn a_fact_not_declared_is_refused() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(&[&P_FACADE], true, &scheduler, &commands)?;
    let seen = core::mem::take(&mut *SEEN.lock().unwrap_or_else(PoisonError::into_inner));
    let [(module, given, refused)] = &seen[..] else {
        panic!("one preparation: {}", seen.len());
    };
    assert_eq!(*module, ModuleName("facade"));
    assert_eq!(*given, Ok(()));
    assert_eq!(
        refused.as_ref().err().map(|error| error.code),
        Some(codes::FACT_NOT_DECLARED)
    );
    let mut taken = FactSet::new();
    host.board().take_facts(&mut taken);
    assert_eq!(taken.get(NOT_DECLARED), &FactValue::Absent);
    scheduler.stop();
    Ok(())
}

/// The outbox the publisher keeps from its preparation.
static PUBLISHER_KEPT: Mutex<Option<FactOutbox>> = Mutex::new(None);

/// A module that publishes the fact it gives at its preparation, and keeps its outbox.
struct Publisher;

impl ModuleDefinition for Publisher {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.fact(GIVEN);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let out = context.facts_out();
        out.publish(GIVEN, FactValue::Text(Box::from("test-os")))?;
        *PUBLISHER_KEPT
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(out.clone());
        Ok(Box::new(OutboxKeeper))
    }
}

static PUBLISHER: Publisher = Publisher;
static P_PUBLISHER: PresentModule = present("facade", &[], &PUBLISHER);

/// A fact published reaches the board: it says a box waits, gives the fact once, then says
/// nothing waits; the outbox kept beyond the preparation publishes again, the last value wins.
#[test]
fn a_fact_published_reaches_the_registry() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(&[&P_PUBLISHER], true, &scheduler, &commands)?;
    let board = host.board();
    assert!(board.facts_pending());
    let mut taken = FactSet::new();
    board.take_facts(&mut taken);
    assert_eq!(taken.get(GIVEN), &FactValue::Text(Box::from("test-os")));
    assert_eq!(taken.len(), 1);
    assert!(!board.facts_pending(), "nothing waits once taken");
    let mut again = FactSet::new();
    board.take_facts(&mut again);
    assert!(again.is_empty());

    let kept = PUBLISHER_KEPT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the outbox was not kept")?;
    kept.publish(GIVEN, FactValue::Text(Box::from("first")))?;
    kept.publish(GIVEN, FactValue::Text(Box::from("later")))?;
    assert!(board.facts_pending());
    board.take_facts(&mut taken);
    assert_eq!(taken.get(GIVEN), &FactValue::Text(Box::from("later")));
    scheduler.stop();
    Ok(())
}

/// A module that gives a fact and never publishes it.
struct Silent;

impl ModuleDefinition for Silent {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.fact(GIVEN);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(OutboxKeeper))
    }
}

static SILENT: Silent = Silent;
static P_SILENT: PresentModule = present("facade", &[], &SILENT);

/// A module that gives a fact and publishes nothing leaves the board at rest: nothing waits,
/// and a thousand gatherings of the facts each pay the one load of the flag of the board — no
/// allocation, nothing taken.
#[test]
fn nothing_published_costs_one_load() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_SILENT], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let board = host.board();
    let mut taken = FactSet::new();
    let mut pending = false;
    let counted = allocation_counter::measure(|| {
        for _ in 0..1_000 {
            pending |= board.facts_pending();
            board.take_facts(&mut taken);
        }
    });
    assert!(!pending, "a box waits with nothing published");
    assert_eq!(counted.count_total, 0);
    assert!(taken.is_empty());
    scheduler.stop();
    Ok(())
}

static WRONG: Giver = Giver { gives: &[GIVEN] };
static P_WRONG: PresentModule = present("not_the_provider", &[], &WRONG);
static UNKNOWN: Giver = Giver {
    gives: &["test.no_such_fact"],
};
static P_UNKNOWN: PresentModule = present("facade", &[], &UNKNOWN);

/// A fact whose provider is another module, or that the engine does not know, refuses the
/// declaration, naming the module.
#[test]
fn a_fact_of_another_provider_is_refused() {
    let declare = |present: &'static PresentModule| {
        ModuleHost::declare(&[present], DIRECTORY, values(), MonotonicClock::start())
            .err()
            .map(|error| (error.code, error.to_string()))
    };
    let Some((code, text)) = declare(&P_WRONG) else {
        panic!("a fact of another provider was accepted");
    };
    assert_eq!(code, codes::FACT_NOT_ITS_OWN);
    assert!(
        text.contains("not_the_provider") && text.contains("facade"),
        "{text}"
    );
    let Some((code, text)) = declare(&P_UNKNOWN) else {
        panic!("a fact the engine does not know was accepted");
    };
    assert_eq!(code, codes::FACT_UNKNOWN);
    assert!(text.contains("test.no_such_fact"), "{text}");
}

static OVER_EXACT: Giver = Giver { gives: &["host.*"] };
static P_OVER_EXACT: PresentModule = present("facade", &[], &OVER_EXACT);
static P_OVER_OTHERS: PresentModule = present("not_the_host", &[], &OVER_EXACT);
static OVER_NOTHING: Giver = Giver {
    gives: &["test_nothing_here.*"],
};
static P_OVER_NOTHING: PresentModule = present("facade", &[], &OVER_NOTHING);

/// A family declared over exact lines of the facts the engine knows — no line of the family
/// itself — is admitted when every line under its prefix names the module as provider;
/// refused when they name another, or when no line falls under it.
#[test]
fn a_family_declared_over_exact_lines_is_admitted() {
    let declare = |present: &'static PresentModule| {
        ModuleHost::declare(&[present], DIRECTORY, values(), MonotonicClock::start())
            .err()
            .map(|error| error.code)
    };
    assert_eq!(declare(&P_OVER_EXACT), None);
    assert_eq!(declare(&P_OVER_OTHERS), Some(codes::FACT_NOT_ITS_OWN));
    assert_eq!(declare(&P_OVER_NOTHING), Some(codes::FACT_UNKNOWN));
}

/// What the keeper of the outbox kept from each of its preparations, in order.
static KEPT_BY_LIFE: Mutex<Vec<FactOutbox>> = Mutex::new(Vec::new());

/// A module that keeps the outbox of each of its lives and publishes nothing by itself.
struct OutboxKeeper;

impl ModuleDefinition for OutboxKeeper {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.fact(GIVEN);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        KEPT_BY_LIFE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(context.facts_out().clone());
        Ok(Box::new(OutboxKeeper))
    }
}

impl PreparedModule for OutboxKeeper {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for OutboxKeeper {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static OUTBOX_KEEPER: OutboxKeeper = OutboxKeeper;
static P_OUTBOX_KEEPER: PresentModule = present("facade", &[], &OUTBOX_KEEPER);

/// The outbox of a life that stopped refuses to publish, and what it published before the
/// stop is dropped with its box: the fact goes absent; the outbox of the next life publishes.
#[test]
fn a_fact_published_after_stop_is_refused() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_OUTBOX_KEEPER], true, &scheduler, &commands)?;
    let board = host.board();
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let first = KEPT_BY_LIFE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(0);
    first.publish(GIVEN, FactValue::Text(Box::from("before the stop")))?;
    assert!(board.facts_pending());
    switch(&mut host, &mut ctx, false)?;
    let refused = first.publish(GIVEN, FactValue::Text(Box::from("after the stop")));
    assert_eq!(
        refused.err().map(|error| error.code),
        Some(codes::HANDLE_REVOKED)
    );
    let mut taken = FactSet::new();
    board.take_facts(&mut taken);
    let held: Vec<(&str, &FactValue)> = taken.iter().collect();
    assert_eq!(
        held,
        [(GIVEN, &FactValue::Absent)],
        "the box of a stopped life was not emptied"
    );

    switch(&mut host, &mut ctx, true)?;
    let second = KEPT_BY_LIFE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(0);
    assert_eq!(
        first
            .publish(GIVEN, FactValue::Absent)
            .err()
            .map(|error| error.code),
        Some(codes::HANDLE_REVOKED),
        "the outbox of a life before publishes in the next one"
    );
    second.publish(GIVEN, FactValue::Text(Box::from("next life")))?;
    board.take_facts(&mut taken);
    assert_eq!(taken.get(GIVEN), &FactValue::Text(Box::from("next life")));
    scheduler.stop();
    Ok(())
}

/// Switches the module `facade` on or off by the board, then serves until it is there.
fn switch(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>, on: bool) -> Outcome {
    let switch = Switch {
        on,
        cascade: false,
        dry_run: false,
        invocation: 11,
    };
    host.board().request("facade", switch)?;
    let wanted = if on {
        ModuleState::On
    } else {
        ModuleState::Off
    };
    while host.state_of("facade") != Some(wanted) {
        serve(host, ctx);
        std::thread::yield_now();
    }
    Ok(())
}
