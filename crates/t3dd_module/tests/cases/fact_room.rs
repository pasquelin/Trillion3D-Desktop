//! A box of facts copied by the gathering gets its set back emptied, its room kept: a module
//! that publishes the same facts again allocates their names only, never the table of its box.

use std::sync::{Mutex, PoisonError};

use super::common::{Inert, Outcome, closed, commands, prepared_host, present, scheduler};
use t3dd_base::EngineError;
use t3dd_module::{
    FactOutbox, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
};
use t3dd_settings::{FactSet, FactValue};

/// The fact the module of the test gives, one the engine knows.
const ROOM_FACT: &str = "os";
/// A fact the gathering holds already, so that the box is copied rather than moved.
const HELD_FACT: &str = "arch";

/// The outbox of the module of the test, kept from its preparation.
static KEPT: Mutex<Option<FactOutbox>> = Mutex::new(None);

/// A module that gives `ROOM_FACT` and keeps its outbox, publishing nothing at its preparation.
struct Republisher;

impl ModuleDefinition for Republisher {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.fact(ROOM_FACT);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *KEPT.lock().unwrap_or_else(PoisonError::into_inner) = Some(context.facts_out().clone());
        Ok(Box::new(Inert))
    }
}

static REPUBLISHER: Republisher = Republisher;
/// Named as the provider of `os` among the facts the engine knows.
static P_REPUBLISHER: PresentModule = present("facade", &[], &REPUBLISHER);

/// A box published, gathered by a copy, then published again with the same fact: the second
/// publication allocates the name of the fact alone, the set of the box kept from the first.
#[test]
fn a_box_that_republishes_keeps_its_room() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(&[&P_REPUBLISHER], true, &scheduler, &commands)?;
    let board = host.board();
    let outbox = KEPT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the outbox was not kept")?;
    outbox.publish(ROOM_FACT, FactValue::Text(Box::from("first")))?;
    let mut gathered = FactSet::new().with(HELD_FACT, FactValue::Bool(true));
    board.take_facts(&mut gathered);
    assert_eq!(
        gathered.get(ROOM_FACT),
        &FactValue::Text(Box::from("first"))
    );
    // The value made before the count: only what the publication itself allocates is counted.
    let again = FactValue::Text(Box::from("again"));
    let mut published = Ok(());
    let counted = allocation_counter::measure(|| {
        published = outbox.publish(ROOM_FACT, again);
    });
    published?;
    // The name of the fact, which the set of the box owns: nothing else.
    assert_eq!(counted.count_total, 1);
    board.take_facts(&mut gathered);
    assert_eq!(
        gathered.get(ROOM_FACT),
        &FactValue::Text(Box::from("again"))
    );
    drop((outbox, board));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
