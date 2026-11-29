//! The facts a module gives (docs/design/core.md §3.6, §3.7): declared, checked against the
//! facts the engine knows at the declaration, published through the outbox the preparation
//! hands, and taken off the board by the facade; and what the preparation is handed to open
//! its threads under its name.

use std::sync::{Mutex, PoisonError};

use super::common::{DIRECTORY, Outcome, commands, prepared_host, present, scheduler, values};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, ModuleName, MonotonicClock};
use t3dd_module::{
    FactOutbox, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleOpener, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext, codes,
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

/// The handles the witness keeps from its preparation.
static KEPT: Mutex<Option<(ModuleOpener, FactOutbox)>> = Mutex::new(None);

/// A module that declares the facts `gives`.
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
        *KEPT.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((context.opener().clone(), out.clone()));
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

/// The preparation publishes a fact it declared and is refused one it did not; the board says
/// a box waits, gives the fact once, then says nothing waits; the handles the preparation was
/// given are of its module and outlive it.
#[test]
fn a_fact_not_declared_is_refused() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(&[&P_FACADE], true, &scheduler, &commands)?;
    let board = host.board();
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

    assert!(board.facts_pending());
    let mut taken = FactSet::new();
    board.take_facts(&mut taken);
    assert_eq!(taken.get(GIVEN), &FactValue::Text(Box::from("test-os")));
    assert_eq!(taken.len(), 1);
    assert!(!board.facts_pending(), "nothing waits once taken");
    let mut again = FactSet::new();
    board.take_facts(&mut again);
    assert!(again.is_empty());

    let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some((opener, out)) = kept else {
        panic!("the handles were kept");
    };
    assert_eq!(opener.module(), ModuleName("facade"));
    out.publish(GIVEN, FactValue::Text(Box::from("later")))?;
    assert!(
        board.facts_pending(),
        "a kept outbox publishes after the preparation"
    );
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
