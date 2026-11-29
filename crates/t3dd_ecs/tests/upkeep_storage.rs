//! The upkeep of the storage of a world (docs/design/ecs.md §3.9): a share taken for the upkeep
//! alone holds the storage but binds no graph, so the mode of authority stays free to change;
//! the world takes no new keys while one lives; each share, at its end, gives back the count
//! it was taken from.

#[path = "common/machine.rs"]
mod machine;

use t3dd_ecs::stage::RekeyRefusal;
use t3dd_ecs::{
    AuthorityCheck, Component, ComponentSet, EcsError, FrozenTypes, TypeRegistry, World,
    component_set,
};
use t3dd_reflect::Reflect;

/// The result of a test that may fail on an error of the world.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A heap of sand: a value with a column.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "upkeep.sand")]
struct Sand(u32);

static UPKEEP: ComponentSet = component_set!(upkeep: Sand);

/// The types of the trial, frozen anew at each call: a freeze of its own each time.
fn types() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&UPKEEP);
    registry.freeze()
}

/// A world of the types of the trial, of chunks of a page of the machine, from one row.
fn world() -> Result<World, EcsError> {
    let rules = machine::rules_with_chunk(machine::rules().facts.page_bytes, 1);
    World::new(&types()?, &rules)
}

/// The other mode of authority than `mode`.
fn other(mode: AuthorityCheck) -> AuthorityCheck {
    match mode {
        AuthorityCheck::Off => AuthorityCheck::Remote,
        AuthorityCheck::Remote => AuthorityCheck::Off,
    }
}

#[test]
fn an_upkeep_share_leaves_the_authority_free() -> Outcome {
    let mut world = world()?;
    let mut binding = world.storage_binding()?;
    let upkeep = binding.upkeep_share();
    drop(binding);
    // A share of upkeep alive: the mode changes at once, nothing waits.
    let mode = other(world.authority_check());
    world.set_authority_check(mode)?;
    assert_eq!(world.authority_check(), mode);
    assert_eq!(world.authority_check_waiting(), None);
    // A share of a graph beside it: the world is bound, the mode refused.
    let mut binding = world.storage_binding()?;
    let graph = binding.share();
    drop(binding);
    assert_eq!(
        world.set_authority_check(other(mode)).err(),
        Some(EcsError::AuthorityWhileBound)
    );
    drop(graph);
    world.set_authority_check(other(mode))?;
    drop(upkeep);
    Ok(())
}

#[test]
fn rekey_refused_while_an_upkeep_share_lives() -> Outcome {
    let mut world = world()?;
    let next = types()?;
    let mut binding = world.storage_binding()?;
    let upkeep = binding.upkeep_share();
    drop(binding);
    assert_eq!(
        world.rekey(&next).err(),
        Some(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::SharesAlive { shares: 1 },
        })
    );
    // The share let go: taken.
    drop(upkeep);
    world.rekey(&next)?;
    assert_eq!(world.types().stamp(), next.stamp());
    Ok(())
}

#[test]
fn each_share_ends_in_its_own_count() -> Outcome {
    let mut world = world()?;
    let mut binding = world.storage_binding()?;
    let (graph, upkeep) = (binding.share(), binding.upkeep_share());
    drop(binding);
    // `world.status` shows every share alive, of a graph or of upkeep.
    assert_eq!(world.status()?.storage_shares, 2);
    // The share of upkeep ends: the count of the graph keeps its share, the world stays bound.
    drop(upkeep);
    assert_eq!(world.status()?.storage_shares, 1);
    let mode = other(world.authority_check());
    assert_eq!(
        world.set_authority_check(mode).err(),
        Some(EcsError::AuthorityWhileBound)
    );
    // A share of upkeep again, then the share of the graph ends: the count of upkeep keeps
    // its share, and the world is bound no more.
    let mut binding = world.storage_binding()?;
    let upkeep = binding.upkeep_share();
    drop(binding);
    drop(graph);
    assert_eq!(world.status()?.storage_shares, 1);
    world.set_authority_check(mode)?;
    drop(upkeep);
    assert_eq!(world.status()?.storage_shares, 0);
    Ok(())
}
