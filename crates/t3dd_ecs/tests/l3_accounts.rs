//! The memory accounts of the world (docs/design/ecs.md §3.22.8): every block it takes is
//! counted in its account, and given back. A program of its own, with one test, so that no
//! other world counts in the same accounts while it reads them.

use t3dd_alloc::{TrimReport, TrimScope, declare_account};
use t3dd_ecs::{
    Component, ENTITIES_ACCOUNT, EcsFacts, EcsRules, ReflectedValues, ReplicationGroup,
    STORAGE_ACCOUNT, TypeRegistry, World,
};

#[test]
fn world_blocks_counted_in_their_accounts() -> Result<(), Box<dyn std::error::Error>> {
    let storage = declare_account(STORAGE_ACCOUNT)?;
    let entities = declare_account(ENTITIES_ACCOUNT)?;
    assert_eq!(storage.stats().name, "ecs.storage");
    assert_eq!(entities.stats().name, "ecs.entities");
    let (storage_before, entities_before) = (storage.stats(), entities.stats());
    let facts = EcsFacts {
        l1d_bytes: Some(64 * 1024),
        page_bytes: 4096,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
    };
    let mut rules = EcsRules::with_rules(facts);
    // Chunks of 1024 rows of a `ReplicationGroup` (4 bytes).
    rules.chunk_target_bytes = Some(4096);
    let types = TypeRegistry::new().freeze()?;
    let mut world = World::new(&types, &rules)?;
    let mut born = Vec::new();
    for rank in 0..3000_u32 {
        born.push(world.create_now(&mut ReflectedValues(&[(
            ReplicationGroup::DECL,
            &ReplicationGroup(rank),
        )]))?);
    }
    // Three chunks, each a block of its column and a block of the list of its entities; one
    // block of the table of entities.
    let chunk = 1024 * 4 + 1024 * 8;
    assert_eq!(world.status()?.chunks, 3);
    assert_eq!(storage.stats().blocks - storage_before.blocks, 6);
    assert_eq!(
        storage.stats().reserved_bytes - storage_before.reserved_bytes,
        3 * chunk
    );
    assert_eq!(entities.stats().blocks - entities_before.blocks, 1);
    // Emptied, then trimmed: the one chunk kept in reserve stays counted.
    for entity in born {
        world.destroy_now(entity)?;
    }
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    assert_eq!(storage.stats().blocks - storage_before.blocks, 2);
    assert_eq!(
        storage.stats().reserved_bytes - storage_before.reserved_bytes,
        chunk
    );
    // Gone with the world.
    drop(world);
    assert_eq!(storage.stats().blocks, storage_before.blocks);
    assert_eq!(
        storage.stats().reserved_bytes,
        storage_before.reserved_bytes
    );
    assert_eq!(entities.stats().blocks, entities_before.blocks);
    assert_eq!(
        entities.stats().reserved_bytes,
        entities_before.reserved_bytes
    );
    Ok(())
}
