//! A box of facts copied by the gathering gets its set back emptied, its room kept: a module
//! that publishes the same facts again allocates their names only, never the table of its box.

use std::sync::{Mutex, PoisonError};
use t3dd_base::test_support::Outcome;

use super::common::{closed, commands, prepared_host, present, scheduler};
use super::facts::{GIVEN, OutboxKeeper};
use t3dd_module::{FactOutbox, PresentModule};
use t3dd_settings::{FactSet, FactValue};

/// A fact the gathering holds already, so that the box is copied rather than moved.
const HELD_FACT: &str = t3dd_settings::fact_names::ARCH;

/// The outbox of the module of the test, kept from its preparation.
static KEPT: Mutex<Vec<FactOutbox>> = Mutex::new(Vec::new());
static KEEPER: OutboxKeeper = OutboxKeeper { kept: &KEPT };
/// Named as the provider of `os` among the facts the engine knows.
static P_KEEPER: PresentModule = present("facade", &[], &KEEPER);

/// A box published, gathered by a copy, then published again with the same fact: the second
/// publication allocates the name of the fact alone, the set of the box kept from the first.
#[test]
fn a_box_that_republishes_keeps_its_room() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(&[&P_KEEPER], true, &scheduler, &commands)?;
    let board = host.board();
    let outbox = KEPT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pop()
        .ok_or("the outbox was not kept")?;
    outbox.publish(GIVEN, FactValue::Text(Box::from("first")))?;
    let mut gathered = FactSet::new().with(HELD_FACT, FactValue::Bool(true));
    board.take_facts(&mut gathered);
    assert_eq!(gathered.get(GIVEN), &FactValue::Text(Box::from("first")));
    // The value made before the count: only what the publication itself allocates is counted.
    let again = FactValue::Text(Box::from("again"));
    let mut published = Ok(());
    let counted = allocation_counter::measure(|| {
        published = outbox.publish(GIVEN, again);
    });
    published?;
    // The name of the fact, which the set of the box owns: nothing else.
    assert_eq!(counted.count_total, 1);
    board.take_facts(&mut gathered);
    assert_eq!(gathered.get(GIVEN), &FactValue::Text(Box::from("again")));
    drop((outbox, board));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
