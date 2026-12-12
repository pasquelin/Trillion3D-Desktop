//! The jump: the switch of `Placement`, reversed: a birth is no jump; marked and cleared.

use crate::support::{placement, spawn, world};
use t3dd_base::test_support::Outcome;

/// A birth is no jump (the appearance is a flag of the publication); a respawn marks it, the
/// publication clears it.
#[test]
fn a_birth_is_no_jump() -> Outcome {
    let mut world = world()?;
    let entity = spawn(&mut world, placement([0.0; 3], 0.0, [1.0; 3]), None)?;
    assert!(!world.jumped(entity)?);
    assert!(!world.clear_jump_now(entity)?);
    assert!(world.mark_jump_now(entity)?);
    assert!(world.jumped(entity)?);
    assert!(!world.mark_jump_now(entity)?);
    assert!(world.clear_jump_now(entity)?);
    assert!(!world.jumped(entity)?);
    Ok(())
}
