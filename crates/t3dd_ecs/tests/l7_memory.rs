//! The memory of the table of the hierarchy (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md amendment 29 point 3): what it
//! takes is counted in the account `ecs.hierarchy`, and given back at the trim. A program of its
//! own, with one test, so that no other world counts in the same account while it reads it.

#[path = "common/machine.rs"]
mod machine;

#[path = "common/page_rules.rs"]
mod page_rules;

#[path = "l7_spatial/shared.rs"]
#[expect(
    dead_code,
    reason = "the helpers both sides of the tests of the placement share; this one makes nodes only"
)]
mod shared;

use t3dd_alloc::{TrimReport, TrimScope, declare_account};
use t3dd_base::test_support::Outcome;
use t3dd_ecs::spatial::HIERARCHY_ACCOUNT;
use t3dd_ecs::{TestWorld, World};

use shared::{page_rules, placement, spawn};

/// Ten thousand nodes attached under one root, then all destroyed and the world trimmed: the
/// account of the hierarchy went up with them, and comes back near where it started — the pages
/// kept in reserve (`ecs.spatial.spare_pages`, read), and the room of the lists of the plan for
/// the chunks the storage still holds, a few bytes per chunk, never nothing whatever the pages
/// kept — and no page is left in the order.
#[test]
fn the_table_gives_its_memory_back() -> Outcome {
    let account = declare_account(HIERARCHY_ACCOUNT)?;
    let start = account.stats().reserved_bytes;
    let mut world = TestWorld::new(&[], &[], &page_rules())?;
    let world: &mut World = &mut world;
    let spare = u64::from(world.apply_spatial_rules()?.spare_pages);
    let here = placement([1.0; 3], 0.1, [1.0; 3]);
    let root = spawn(world, here, None)?;
    let mut made = vec![root];
    for _ in 0..10_000 {
        made.push(spawn(world, here, Some(root))?);
    }
    let peak = account.stats().reserved_bytes - start;
    assert!(world.hierarchy_status()?.pages > 50);
    for &entity in made.iter().rev() {
        world.destroy_now(entity)?;
    }
    world.trim(TrimScope::All, &mut TrimReport::new())?;
    let left = account.stats().reserved_bytes - start;
    let page = u64::from(world.rules().chunk_target());
    assert_eq!(world.hierarchy_status()?.pages, 0);
    assert!(
        left > 0 && left >= spare * page / 2 && left < peak / 50 + spare * page,
        "{left} bytes left of {peak}"
    );
    Ok(())
}
