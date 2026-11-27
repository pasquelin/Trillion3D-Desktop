//! The jump: the switch of `Placement`, on at the birth of an entity, marked and cleared.

use crate::support::{Outcome, placement, spawn, world};

/// An entity appears: jumped; cleared after its publication, marked again by a respawn.
#[test]
fn a_jump_is_marked_and_cleared() -> Outcome {
    let mut world = world()?;
    let entity = spawn(&mut world, placement([0.0; 3], 0.0, [1.0; 3]), None)?;
    assert!(world.jumped(entity)?);
    assert!(world.clear_jump_now(entity)?);
    assert!(!world.jumped(entity)?);
    assert!(!world.clear_jump_now(entity)?);
    assert!(world.mark_jump_now(entity)?);
    assert!(world.jumped(entity)?);
    Ok(())
}
