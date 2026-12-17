//! The fingerprints: `layout` the same for any size of chunk, `content` and by component the
//! same for two builds whose keys differ, NaN brought to one pattern, `-0.0` kept.

use t3dd_base::StableId;
use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::allocations_of;
use t3dd_collections::ContentHash;
use t3dd_ecs::{
    ComponentFilter, EcsError, EcsRules, EntityHandle, FingerprintForm, FingerprintsWritten,
    FrozenTypes, IdentityKeys, StableIdentity, World,
};

use crate::support::{
    Aim, Holds, Mood, Nothing, One, Position, Two, Velocity, Visible, Zone, at, rules,
    rules_with_chunk, test_types, test_world, types_with_extra_first,
};

/// One script of changes: creations, moves, switches, keyed values, groups, links,
/// destructions.
fn script(world: &mut World) -> Result<Vec<EntityHandle>, EcsError> {
    let visible = world
        .types()
        .key_of::<Visible>()
        .ok_or(EcsError::UnknownType)?;
    let holds = world
        .types()
        .key_of::<Holds>()
        .ok_or(EcsError::UnknownType)?;
    let mut entities = Vec::new();
    for rank in 0..600_u16 {
        let value = f32::from(rank);
        let entity = world.create_now(&mut Two(
            Some(at(value)),
            Some(StableIdentity(StableId::from_parts(9, u64::from(rank)))),
        ))?;
        if rank % 2 == 0 {
            world.insert_now(
                entity,
                Velocity {
                    x: value,
                    y: 0.0,
                    z: -0.0,
                },
            )?;
        }
        if rank % 3 == 0 {
            world.insert_now(entity, Visible)?;
            world.set_enabled_now(entity, visible, rank % 6 == 0)?;
        }
        if rank % 5 == 0 {
            world.insert_now(entity, Zone(u32::from(rank % 4)))?;
            world.insert_now(entity, Mood { level: value })?;
        }
        if let Some(previous) = entities.last() {
            world.relate_now(holds, entity, *previous, &Holds)?;
        }
        entities.push(entity);
    }
    for (rank, entity) in entities.iter().enumerate() {
        if rank % 7 == 0 {
            world.destroy_now(*entity)?;
        }
    }
    Ok(entities)
}

#[test]
fn layout_same_for_any_size_of_chunk() -> Outcome {
    let types = test_types()?;
    let mut fingerprints = Vec::new();
    for rules in [
        rules_with_chunk(1, 1),
        rules_with_chunk(1 << 20, 64),
        rules(),
    ] {
        let mut world = World::new(&types, &rules)?;
        script(&mut world)?;
        fingerprints.push(world.fingerprint(FingerprintForm::Layout)?);
    }
    assert!(
        fingerprints
            .windows(2)
            .all(|pair| pair.first() == pair.last())
    );
    // A change of one value changes it.
    let mut world = World::new(&types, &rules())?;
    let entities = script(&mut world)?;
    world.insert_now(*entities.get(1).ok_or("entities")?, at(-1.0))?;
    assert_ne!(
        Some(world.fingerprint(FingerprintForm::Layout)?),
        fingerprints.first().copied()
    );
    Ok(())
}

/// The world of the script, made with `types`.
fn scripted(types: &FrozenTypes, rules: &EcsRules) -> Result<World, EcsError> {
    let mut world = World::new(types, rules)?;
    script(&mut world)?;
    Ok(world)
}

/// The fingerprints by component of `world`.
fn by_component(
    world: &World,
    keys: IdentityKeys,
) -> Result<Vec<(&'static str, ContentHash)>, EcsError> {
    let mut out = [("", ContentHash::of(b"")); 32];
    let count = world.fingerprint_components(&ComponentFilter::All, keys, &mut out)?;
    assert_eq!(count.written, count.total);
    Ok(out
        .get(..count.written)
        .map(<[_]>::to_vec)
        .unwrap_or_default())
}

#[test]
fn content_same_for_two_builds_of_other_keys() -> Outcome {
    let plain = test_types()?;
    let shifted = types_with_extra_first()?;
    assert_ne!(plain.key_of::<Position>(), shifted.key_of::<Position>());
    let first = scripted(&plain, &rules())?;
    let second = scripted(&shifted, &rules_with_chunk(1024, 64))?;
    assert_eq!(
        first.fingerprint(FingerprintForm::Content)?,
        second.fingerprint(FingerprintForm::Content)?
    );
    Ok(())
}

#[test]
fn component_fingerprints_stable() -> Outcome {
    let plain = test_types()?;
    let shifted = types_with_extra_first()?;
    let first = scripted(&plain, &rules())?;
    let second = scripted(&shifted, &rules_with_chunk(1024, 64))?;
    for keys in [IdentityKeys::Layout, IdentityKeys::Identity] {
        let ours = by_component(&first, keys)?;
        let theirs: Vec<_> = by_component(&second, keys)?
            .into_iter()
            .filter(|(name, _)| !name.starts_with("extra."))
            .collect();
        assert_eq!(ours, theirs);
        // One fingerprint per type of the world, the socle's and the module's, but those
        // declared out of the fingerprints (docs/design/ecs.md amendment 75 point 21 (b)).
        let fingerprinted = first
            .types()
            .keys()
            .filter(|key| {
                first
                    .types()
                    .decl(*key)
                    .is_ok_and(|decl| decl.fingerprinted)
            })
            .count();
        assert!(fingerprinted < first.types().len());
        assert_eq!(ours.len(), fingerprinted);
        let mut names: Vec<&str> = ours.iter().map(|(name, _)| *name).collect();
        assert!(names.is_sorted());
        names.dedup();
        assert_eq!(names.len(), ours.len());
    }
    // A filter by names.
    let mut out = [("", ContentHash::of(b"")); 4];
    let named = ["test.velocity", "test.unknown"];
    assert_eq!(
        first.fingerprint_components(
            &ComponentFilter::Named(&named),
            IdentityKeys::Layout,
            &mut out
        )?,
        FingerprintsWritten {
            written: 1,
            total: 1
        }
    );
    // A place too short: what was written, and how many there were.
    let mut short = [("", ContentHash::of(b"")); 2];
    assert_eq!(
        first.fingerprint_components(&ComponentFilter::All, IdentityKeys::Layout, &mut short)?,
        FingerprintsWritten {
            written: 2,
            total: first
                .types()
                .keys()
                .filter(|key| {
                    first
                        .types()
                        .decl(*key)
                        .is_ok_and(|decl| decl.fingerprinted)
                })
                .count()
        }
    );
    Ok(())
}

#[test]
fn component_fingerprints_allocate_nothing_once_warm() -> Outcome {
    let world = scripted(&test_types()?, &rules())?;
    let mut out = [("", ContentHash::of(b"")); 32];
    let run = |out: &mut [(&'static str, ContentHash)]| -> Result<(), EcsError> {
        for keys in [IdentityKeys::Layout, IdentityKeys::Identity] {
            world.fingerprint_components(&ComponentFilter::All, keys, out)?;
        }
        Ok(())
    };
    run(&mut out)?;
    let first = out;
    run(&mut out)?;
    let mut outcome = Ok(());
    let allocations = allocations_of!(|| outcome = run(&mut out));
    outcome?;
    assert_eq!(allocations, 0);
    // The same fingerprints from one call to the next.
    assert_eq!(out, first);
    Ok(())
}

/// The fingerprint by identity of the type named `name` in `world`.
fn by_identity(world: &World, name: &str) -> Result<ContentHash, EcsError> {
    let mut out = [("", ContentHash::of(b"")); 1];
    let names = [name];
    world.fingerprint_components(
        &ComponentFilter::Named(&names),
        IdentityKeys::Identity,
        &mut out,
    )?;
    Ok(out
        .first()
        .map(|(_, hash)| *hash)
        .unwrap_or(ContentHash::of(b"")))
}

#[test]
fn reference_to_a_destroyed_entity_has_its_own_tag() -> Outcome {
    // One world whose aimed entity lives without identity, one where it was destroyed.
    let mut fingerprints = Vec::new();
    for destroy in [false, true] {
        let mut world = test_world()?;
        let aimed = world.create_now(&mut Nothing)?;
        world.create_now(&mut Two(
            Some(Aim(aimed)),
            Some(StableIdentity(StableId::from_parts(3, 1))),
        ))?;
        if destroy {
            world.destroy_now(aimed)?;
        }
        fingerprints.push(by_identity(&world, "test.aim")?);
    }
    assert_ne!(fingerprints.first(), fingerprints.last());
    Ok(())
}

#[test]
fn unordered_link_written_as_a_set() -> Outcome {
    let mut fingerprints = Vec::new();
    for reversed in [false, true] {
        let mut world = test_world()?;
        let holds = world.types().key_of::<Holds>().ok_or("holds")?;
        let mut made = Vec::new();
        for rank in 0..4 {
            made.push(
                world.create_now(&mut One(Some(StableIdentity(StableId::from_parts(
                    5, rank,
                )))))?,
            );
        }
        let (holder, held) = made.split_first().ok_or("four")?;
        let mut order: Vec<EntityHandle> = held.to_vec();
        if reversed {
            order.reverse();
        }
        for target in order {
            world.relate_now(holds, *holder, target, &Holds)?;
        }
        fingerprints.push(by_identity(&world, "test.holds")?);
    }
    assert_eq!(fingerprints.first(), fingerprints.last());
    Ok(())
}

/// The fingerprint of `Velocity` in a world of one entity of velocity `x`.
fn velocity_fingerprint(x: f32) -> Result<ContentHash, EcsError> {
    let mut world = World::new(&test_types()?, &rules())?;
    world.create_now(&mut One(Some(Velocity { x, y: 0.0, z: 0.0 })))?;
    let mut out = [("", ContentHash::of(b"")); 1];
    let named = ["test.velocity"];
    world.fingerprint_components(
        &ComponentFilter::Named(&named),
        IdentityKeys::Layout,
        &mut out,
    )?;
    Ok(out
        .first()
        .map(|(_, hash)| *hash)
        .unwrap_or(ContentHash::of(b"")))
}

#[test]
fn nan_brought_to_one_pattern_negative_zero_kept() -> Outcome {
    let quiet = f32::NAN;
    let other = f32::from_bits(0x7fc0_1234);
    let negative = f32::from_bits(0xffc0_0000);
    let signaling = f32::from_bits(0x7f80_0001);
    for nan in [other, negative, signaling] {
        assert!(nan.is_nan());
        assert_eq!(velocity_fingerprint(quiet)?, velocity_fingerprint(nan)?);
    }
    assert_ne!(velocity_fingerprint(0.0)?, velocity_fingerprint(-0.0)?);
    Ok(())
}
