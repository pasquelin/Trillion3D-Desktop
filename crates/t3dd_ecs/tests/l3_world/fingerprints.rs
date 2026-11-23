//! The fingerprints: `layout` the same for any size of chunk, `content` and by component the
//! same for two builds whose keys differ, NaN brought to one pattern, `-0.0` kept.

use t3dd_base::StableId;
use t3dd_collections::ContentHash;
use t3dd_ecs::{
    ComponentFilter, EcsError, EcsRules, EntityHandle, FingerprintForm, FrozenTypes, IdentityKeys,
    StableIdentity, World,
};

use crate::support::{
    Holds, Mood, One, Outcome, Position, Two, Velocity, Visible, Zone, at, rules, rules_with_chunk,
    test_types, types_with_extra_first,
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
    Ok(out.get(..count).map(<[_]>::to_vec).unwrap_or_default())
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
        let mut names: Vec<&str> = ours.iter().map(|(name, _)| *name).collect();
        let sorted = {
            let mut sorted = names.clone();
            sorted.sort_unstable();
            sorted
        };
        assert_eq!(names, sorted);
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
        1
    );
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
    assert!(other.is_nan());
    assert_eq!(velocity_fingerprint(quiet)?, velocity_fingerprint(other)?);
    assert_ne!(velocity_fingerprint(0.0)?, velocity_fingerprint(-0.0)?);
    Ok(())
}
