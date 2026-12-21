//! The registry and its freeze, the identities and their index, the keys of cells, the
//! identity of generated objects, and the worlds of a process that share nothing.

use std::thread;
use t3dd_base::test_support::Outcome;

use t3dd_base::StableId;
use t3dd_ecs::{
    CellKey, CellKey64, CellKey128, CellKeyPart, Component, ComponentSet, EcsError, EntityHandle,
    FingerprintForm, MachineId, REPLICATION_BUILT, ROLLBACK_BUILT, RuleId, StableIdentity,
    Tracking, World, WorldSeed, generated_id,
};
use t3dd_math::draw;
use t3dd_reflect::derive_support::made_from;
use t3dd_reflect::{CellCoords, Reflect, ReflectError};

use crate::support::{
    ALIAS_ON_A_NAME_TYPES, ALIASED_TYPES, EXTRA_TYPES, LAMP_TYPES, Lantern, Mood, NET_TYPES, One,
    Position, TEST_TYPES, TWICE_ALIASED_TYPES, Two, Velocity, Wind, at, reflected, rules,
    test_types, types_with_extra_first,
};

#[test]
fn type_by_name_aliases_and_absent_module() -> Outcome {
    let types = test_types()?;
    let position = types.key_of::<Position>().ok_or("position")?;
    assert_eq!(types.type_by_name("test.position")?, position);
    assert_eq!(
        types.type_by_name("test.unknown"),
        Err(EcsError::UnknownType)
    );
    match types.type_by_name("audio.emitter") {
        Err(EcsError::ModuleAbsent { module }) => assert_eq!(module.as_str(), "audio"),
        other => return Err(format!("{other:?}").into()),
    }
    // The socle comes first, then the modules in their order.
    assert_eq!(types.modules(), &["identity", "spatial", "test"]);
    assert!(types.key_of::<StableIdentity>() < Some(position));
    // A former name finds its type.
    let aliased = t3dd_ecs::test_support::types_of(&[&ALIASED_TYPES])?;
    let lantern = aliased.key_of::<Lantern>().ok_or("lantern")?;
    assert_eq!(aliased.type_by_name("alias.lantern")?, lantern);
    assert_eq!(aliased.type_by_name("alias.lamp")?, lantern);
    assert_eq!(
        aliased.type_by_name("alias.torch"),
        Err(EcsError::UnknownType)
    );
    Ok(())
}

#[test]
fn freeze_refuses_a_name_that_names_two_types() {
    // One former name for two types.
    assert!(matches!(
        t3dd_ecs::test_support::types_of(&[&TWICE_ALIASED_TYPES]),
        Err(EcsError::DuplicateType {
            name: "alias.lamp",
            ..
        })
    ));
    // A former name that is the name of another type.
    assert!(matches!(
        t3dd_ecs::test_support::types_of(&[&ALIAS_ON_A_NAME_TYPES]),
        Err(EcsError::DuplicateType {
            name: "alias.lantern",
            ..
        })
    ));
}

#[test]
fn list_of_a_socle_type_grows_through_the_reflection() -> Outcome {
    let mut machines: Vec<MachineId> = vec![MachineId(4)];
    machines.resize_items(3)?;
    assert_eq!(machines, vec![MachineId(4), MachineId(0), MachineId(0)]);
    Ok(())
}

/// A type whose stable name is outside its module.
static MISNAMED: ComponentSet = ComponentSet {
    module: "other",
    components: &[Position::DECL],
};

#[test]
fn freeze_refuses_what_cannot_hold() {
    assert!(matches!(
        t3dd_ecs::test_support::types_of(&[&MISNAMED]),
        Err(EcsError::DeclarationRefused {
            ty: "test.position",
            ..
        })
    ));
    assert!(matches!(
        t3dd_ecs::test_support::types_of(&[&TEST_TYPES, &TEST_TYPES]),
        Err(EcsError::DuplicateType {
            first: "test",
            second: "test",
            ..
        })
    ));
    assert!(matches!(
        t3dd_ecs::test_support::types_of(&[&LAMP_TYPES]),
        Err(EcsError::DeclarationRefused {
            ty: "lamp.lamp",
            ..
        })
    ));
    assert!(t3dd_ecs::test_support::types_of(&[&EXTRA_TYPES]).is_ok());
}

#[test]
fn solo_build_pays_no_net_marks() -> Outcome {
    let types = t3dd_ecs::test_support::types_of(&[&NET_TYPES])?;
    let replicated = types.type_by_name("net.signal")?;
    let predicted = types.type_by_name("net.stance")?;
    let expected = |built: bool| {
        if built {
            Tracking::Rows
        } else {
            Tracking::Chunks
        }
    };
    // Without the options, the flags are static data: no row mark.
    assert_eq!(types.tracking(replicated)?, expected(REPLICATION_BUILT));
    assert_eq!(types.tracking(predicted)?, expected(ROLLBACK_BUILT));
    // A type of role `authored` is tracked by row in every build, though it declares no
    // tracking.
    let wind_types = types_with_extra_first()?;
    let wind = wind_types.key_of::<Wind>().ok_or("wind")?;
    assert_eq!(wind_types.tracking(wind)?, Tracking::Rows);
    Ok(())
}

#[test]
fn identity_index_refuses_never_replaces() -> Outcome {
    let mut world = World::new(&test_types()?, &rules())?;
    let id = StableId::from_parts(7, 1);
    let first = world.create_now(&mut Two(Some(at(1.0)), Some(StableIdentity(id))))?;
    assert_eq!(world.find_stable(id), Some(first));
    // A second entity with the same identity: refused, nothing created.
    let mut second = Two(Some(at(2.0)), Some(StableIdentity(id)));
    assert_eq!(
        world.create_now(&mut second),
        Err(EcsError::IdentityTaken { existing: first })
    );
    assert_eq!(world.status()?.entities, 1);
    let other = world.create_now(&mut One(Some(at(3.0))))?;
    assert_eq!(
        world.insert_now(other, StableIdentity(id)),
        Err(EcsError::IdentityTaken { existing: first })
    );
    // Its identity changed, then removed: the index follows.
    let new_id = StableId::from_parts(7, 2);
    world.insert_now(first, StableIdentity(new_id))?;
    assert_eq!(world.find_stable(id), None);
    assert_eq!(world.find_stable(new_id), Some(first));
    world.insert_now(other, StableIdentity(id))?;
    world.destroy_now(other)?;
    assert_eq!(world.find_stable(id), None);
    Ok(())
}

#[test]
fn preview_worlds_share_nothing() -> Outcome {
    let types = test_types()?;
    let id = StableId::from_parts(1, 1);
    let mut worlds: Vec<World> = (0..3)
        .map(|_| World::new(&types, &rules()))
        .collect::<Result<_, _>>()?;
    let mut entities = Vec::new();
    for (rank, world) in (0_u8..).zip(worlds.iter_mut()) {
        entities.push(world.create_now(&mut Two(
            Some(at(f32::from(rank))),
            Some(StableIdentity(id)),
        ))?);
    }
    for ((rank, world), entity) in (0_u8..).zip(&worlds).zip(&entities) {
        assert_eq!(world.find_stable(id), Some(*entity));
        assert_eq!(reflected::<Position>(world, *entity)?, at(f32::from(rank)));
    }
    let ids: Vec<_> = worlds.iter().map(World::id).collect();
    assert!(ids.windows(2).all(|pair| pair.first() != pair.last()));
    Ok(())
}

/// The same calls of the world's interface, from a world just made.
fn script(world: &mut World, session: u64) -> Result<(), EcsError> {
    let mut alive: Vec<EntityHandle> = Vec::new();
    for step in 0..200_u16 {
        let entity = world.create_now(&mut Two(
            Some(at(f32::from(step))),
            Some(StableIdentity(StableId::from_parts(
                session,
                u64::from(step),
            ))),
        ))?;
        alive.push(entity);
        if step % 3 == 0 {
            world.insert_now(entity, Velocity::default())?;
        }
        if step % 7 == 0
            && alive.len() > 1
            && let Some(doomed) = alive.first().copied()
        {
            world.destroy_now(doomed)?;
            alive.remove(0);
        }
        if step % 5 == 0 {
            world.insert_now(entity, Mood { level: 0.5 })?;
        }
    }
    Ok(())
}

#[test]
fn worlds_share_nothing() -> Outcome {
    let types = test_types()?;
    let runs: Vec<_> = (0..2)
        .map(|_| {
            let types = types.clone();
            thread::spawn(move || -> Result<World, EcsError> {
                let mut world = World::new(&types, &rules())?;
                script(&mut world, 3)?;
                Ok(world)
            })
        })
        .collect();
    let mut worlds = Vec::new();
    for run in runs {
        worlds.push(run.join().map_err(|_| "a run panicked")??);
    }
    let fingerprints: Vec<_> = worlds
        .iter()
        .map(|world| world.fingerprint(FingerprintForm::Layout))
        .collect::<Result<_, _>>()?;
    assert_eq!(fingerprints.first(), fingerprints.last());
    // One destroyed while the other goes on.
    let mut survivor = worlds.pop().ok_or("two worlds")?;
    drop(worlds);
    script(&mut survivor, 4)?;
    assert_ne!(
        Some(survivor.fingerprint(FingerprintForm::Layout)?),
        fingerprints.first().copied()
    );
    Ok(())
}

#[test]
fn cell_key_text_roundtrip() -> Outcome {
    let mut text = [0u8; t3dd_reflect::CELL_COORDS_TEXT_BYTES];
    for index in 0..1_000_000_u64 {
        let bits = draw::word(0x5eed, 1, index);
        let level = u8::try_from(bits & 63)?;
        let coordinate = |shift: u32, width: u32| -> i64 {
            let raw = i64::try_from((bits >> shift) & ((1 << width) - 1)).unwrap_or(0);
            raw - (1 << (width - 1))
        };
        let key = CellKey64::new(
            level,
            coordinate(6, 20),
            coordinate(26, 18),
            coordinate(44, 20),
        )?;
        let len = key.write_text(&mut text);
        let written = core::str::from_utf8(text.get(..len).ok_or("length")?)?;
        assert_eq!(CellKey64::parse(written)?, key);
        let wide = key.widen();
        let len = wide.write_text(&mut text);
        assert_eq!(
            CellKey128::parse(core::str::from_utf8(text.get(..len).ok_or("length")?)?)?,
            wide
        );
    }
    let key = CellKey64::new(3, 12, -4, 0)?;
    assert_eq!(key.to_string(), "L3:12,-4,0");
    assert!(matches!(
        CellKey64::parse("L3:1048576,0,0"),
        Err(EcsError::CellKeyOutOfRange {
            part: CellKeyPart::X,
            ..
        })
    ));
    assert!(CellKey64::parse("L3:+1,0,0").is_err());
    Ok(())
}

/// Coordinates past what a key of a cell holds are refused as out of range wherever the key is
/// written: alone, as an item of a list, as the inside of an empty option or of a full one, or
/// made on its own; what was there stays. A value of another kind stays a mismatch of types.
/// Fault seen failing: a list and an empty option that answered a mismatch of types.
#[test]
fn a_cell_key_out_of_range_keeps_its_code_in_a_container() -> Outcome {
    let past = CellCoords {
        level: 3,
        x: 1_048_576,
        ..CellCoords::default()
    };
    let key = CellKey64::new(3, 12, -4, 0)?;

    let mut alone = key;
    assert_eq!(alone.set_from(&past), Err(ReflectError::OutOfRange));
    let mut list = vec![key];
    assert_eq!(list.push_item(&past), Err(ReflectError::OutOfRange));
    assert_eq!(list.push_item(&true), Err(ReflectError::TypeMismatch));
    assert_eq!((alone, list), (key, vec![key]));

    let mut empty: Option<CellKey64> = None;
    assert_eq!(empty.set_from(&past), Err(ReflectError::OutOfRange));
    assert_eq!(empty.set_from(&true), Err(ReflectError::TypeMismatch));
    let mut full = Some(key);
    assert_eq!(full.set_from(&past), Err(ReflectError::OutOfRange));
    assert_eq!((empty, full), (None, Some(key)));

    assert_eq!(
        made_from::<CellKey64>(&past).err(),
        Some(ReflectError::OutOfRange)
    );
    Ok(())
}

#[test]
fn cell_key_orders_same_any_machine() -> Outcome {
    // The order of the keys is that of (level, x, y, z), negative coordinates included.
    let coordinates = [-3_i64, -1, 0, 1, 2];
    let mut keys = Vec::new();
    for level in [0_u8, 1, 5] {
        for x in coordinates {
            for y in coordinates {
                for z in coordinates {
                    keys.push(((level, x, y, z), CellKey64::new(level, x, y, z)?));
                }
            }
        }
    }
    let mut by_word = keys.clone();
    by_word.sort_unstable_by_key(|(_, key)| *key);
    let mut by_parts = keys.clone();
    by_parts.sort_unstable_by_key(|(parts, _)| *parts);
    assert_eq!(by_word, by_parts);
    // The packed words are a published format: the same on every machine.
    assert_eq!(
        CellKey64::new(0, 0, 0, 0)?.word(),
        (1_u64 << 57) | (1 << 37) | (1 << 19)
    );
    assert_eq!(
        CellKey64::new(3, -1, 0, 0)?.word(),
        (3_u64 << 58) | (0x7_ffff << 38) | (1 << 37) | (1 << 19)
    );
    let wide = CellKey128::new(255, -(1 << 39), 0, (1 << 39) - 1)?;
    assert_eq!(wide.word(), (255_u128 << 120) | (1 << 79) | ((1 << 40) - 1));
    let world_key: CellKey = CellKey::default();
    assert_eq!((world_key.level(), world_key.x()), (0, 0));
    Ok(())
}

#[test]
fn generated_id_same_any_machine() -> Outcome {
    let seed = WorldSeed([0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210]);
    let rule = RuleId::of_name("town.house");
    assert_eq!(rule, RuleId::of_name("town.house"));
    assert_ne!(rule, RuleId::of_name("town.tree"));
    let cell = CellKey::new(2, -5, 7, 0)?;
    // Published values: the four words of the one generator, the same on arm64, x86-64 and
    // WebAssembly (the generator is made of integer operations only).
    let found =
        PUBLISHED.map(|(index, _)| (index, generated_id(&seed, cell, rule, index).to_bits()));
    assert_eq!(found, PUBLISHED);
    for (index, bits) in PUBLISHED {
        let id = StableId::from_bits(bits);
        // The same four words, read straight from the generator.
        let key = draw::key_from_seed(seed.bits());
        let counter = (u128::from(fingerprint_of(cell)) << 64)
            | (u128::from(rule.0) << 32)
            | u128::from(index);
        let words = draw::block(key, counter);
        let read = words
            .iter()
            .rev()
            .fold(0_u128, |bits, word| (bits << 32) | u128::from(*word));
        assert_eq!(id, StableId::from_bits(read));
    }
    assert_eq!(rule.0, RULE_TOWN_HOUSE);
    let mut seen = std::collections::HashSet::new();
    for index in 0..10_000 {
        assert!(seen.insert(generated_id(&seed, cell, rule, index)));
    }
    Ok(())
}

/// The identity of the rule `town.house`: FNV-1a on 64 bits of its name, folded on 32.
const RULE_TOWN_HOUSE: u32 = 3_137_612_903;

#[test]
fn rule_identity_is_the_published_fnv() {
    // The test vectors of the algorithm (the empty text, "a": the published values of FNV-1a on
    // 64 bits, their halves folded), and names of rules: the same values as before the identity
    // of a rule called the one FNV-1a of the engine. Each written here, never computed again.
    for (name, identity) in [
        ("", 0xcbf2_9ce4_u32 ^ 0x8422_2325),
        ("a", 0xaf63_dc4c_u32 ^ 0x8601_ec8c),
        ("town.house", RULE_TOWN_HOUSE),
        ("town.tree", 1_184_826_446),
        ("forest.oak_old", 2_104_318_764),
    ] {
        assert_eq!(RuleId::of_name(name).0, identity, "{name}");
    }
}

/// The identities of the objects 0, 1 and 1000 of the rule `town.house` in the cell
/// `L2:-5,7,0` of the world of seed `[0x0123456789abcdef, 0xfedcba9876543210]`.
#[cfg(not(feature = "cell-key-128"))]
const PUBLISHED: [(u32, u128); 3] = [
    (0, 118654371878604449166926943059139007536),
    (1, 300015722229872481805811133635855192782),
    (1000, 165658877534439959795606475921849662488),
];

/// The same, with the key of a cell on 128 bits.
#[cfg(feature = "cell-key-128")]
const PUBLISHED: [(u32, u128); 3] = [
    (0, 94976081068325786834850395511778418464),
    (1, 193534697196560846501317563239125741151),
    (1000, 80490200693180060277286999681111188408),
];

/// The fingerprint of a cell in the identity of a generated object.
#[cfg(not(feature = "cell-key-128"))]
fn fingerprint_of(cell: CellKey) -> u64 {
    cell.word()
}

/// The fingerprint of a cell in the identity of a generated object.
#[cfg(feature = "cell-key-128")]
fn fingerprint_of(cell: CellKey) -> u64 {
    cell.folded()
}
