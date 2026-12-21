//! A derived descriptor is equal to its twin written by hand (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.14, the
//! contract of the reflection), down to the descriptors of its fields; and a value goes from
//! one twin to the other by the walk and the reader alone.

use core::any::TypeId;

use t3dd_base::test_support::{handle_at, handle_at_generation};
use t3dd_base::{
    AssetId, ColorSpace, NameKey, NanoDuration, Nanos, PhotometricUnit, Rate, StableId, TickIndex,
    Timecode, TimecodeFormat,
};
use t3dd_collections::intern;
use t3dd_math::{Vec3, WorldPosition};
use t3dd_reflect::{
    CellCoords, FieldDesc, Reflected, TypeDesc, TypeKind, ValueKind, VariantDesc, shape_hash,
};

use t3dd_reflect::derive_support::{edited_together, is_name_segment, is_stable_name};

use crate::Outcome;
use crate::derived;
use crate::handwritten;
use crate::recorder::write_then_read as transfer;
use crate::trace::trace;

/// Where two descriptors part.
type Difference = String;

/// Compares two values of a part of a descriptor.
fn same<T: PartialEq + core::fmt::Debug>(at: &str, a: &T, b: &T) -> Result<(), Difference> {
    if a == b {
        Ok(())
    } else {
        Err(format!("{at}: {a:?} against {b:?}"))
    }
}

/// The identities of the two types a comparison has met, the derived one first.
type Pair = (TypeId, TypeId);

/// Compares two descriptors, down to the descriptors of their fields; a pair of types met
/// again (a recursive one) is compared once. Kept by identity, never by name: every list is
/// `std.list`, and a second list must be compared too.
pub(crate) fn same_desc(
    derived: &'static TypeDesc,
    by_hand: &'static TypeDesc,
    seen: &mut Vec<Pair>,
) -> Result<(), Difference> {
    let at = derived.stable_name;
    same(at, &derived.stable_name, &by_hand.stable_name)?;
    let pair = (derived.identity, by_hand.identity);
    if seen.contains(&pair) {
        return Ok(());
    }
    seen.push(pair);
    same(&format!("{at} version"), &derived.version, &by_hand.version)?;
    same(&format!("{at} aliases"), &derived.aliases, &by_hand.aliases)?;
    same(&format!("{at} kind"), &derived.kind, &by_hand.kind)?;
    same(
        &format!("{at} value"),
        &derived.value_kind,
        &by_hand.value_kind,
    )?;
    same(
        &format!("{at} shape"),
        &derived.shape_hash,
        &by_hand.shape_hash,
    )?;
    same(
        &format!("{at} default"),
        &derived.default_value.is_some(),
        &by_hand.default_value.is_some(),
    )?;
    same(&format!("{at} texts"), derived.texts, by_hand.texts)?;
    same_fields(at, derived.fields, by_hand.fields, seen)?;
    same(
        &format!("{at} variants"),
        &derived.variants.len(),
        &by_hand.variants.len(),
    )?;
    for (derived, by_hand) in derived.variants.iter().zip(by_hand.variants) {
        same_variant(at, derived, by_hand, seen)?;
    }
    Ok(())
}

/// Compares two variants.
fn same_variant(
    owner: &str,
    derived: &VariantDesc,
    by_hand: &VariantDesc,
    seen: &mut Vec<Pair>,
) -> Result<(), Difference> {
    let at = format!("{owner}::{}", derived.name);
    same(&at, &derived.name, &by_hand.name)?;
    same(&format!("{at} aliases"), &derived.aliases, &by_hand.aliases)?;
    same(&format!("{at} kind"), &derived.kind, &by_hand.kind)?;
    same(&format!("{at} texts"), derived.texts, by_hand.texts)?;
    same_fields(&at, derived.fields, by_hand.fields, seen)
}

/// Compares two lists of fields.
fn same_fields(
    owner: &str,
    derived: &[FieldDesc],
    by_hand: &[FieldDesc],
    seen: &mut Vec<Pair>,
) -> Result<(), Difference> {
    same(&format!("{owner} fields"), &derived.len(), &by_hand.len())?;
    for (derived, by_hand) in derived.iter().zip(by_hand) {
        same_field(owner, derived, by_hand, seen)?;
    }
    Ok(())
}

/// Compares two fields, and the descriptors of their types.
fn same_field(
    owner: &str,
    derived: &FieldDesc,
    by_hand: &FieldDesc,
    seen: &mut Vec<Pair>,
) -> Result<(), Difference> {
    let at = format!("{owner}.{}", derived.name);
    same(&at, &derived.name, &by_hand.name)?;
    same(&format!("{at} aliases"), &derived.aliases, &by_hand.aliases)?;
    same(
        &format!("{at} value"),
        &derived.value_kind,
        &by_hand.value_kind,
    )?;
    same(
        &format!("{at} item"),
        &derived.item_kind,
        &by_hand.item_kind,
    )?;
    same(&format!("{at} range"), &derived.range, &by_hand.range)?;
    same(&format!("{at} length"), &derived.length, &by_hand.length)?;
    same(&format!("{at} pattern"), &derived.pattern, &by_hand.pattern)?;
    same(&format!("{at} unit"), &derived.unit, &by_hand.unit)?;
    same(
        &format!("{at} color"),
        &derived.color_space,
        &by_hand.color_space,
    )?;
    same(&format!("{at} flags"), &derived.flags, &by_hand.flags)?;
    same(
        &format!("{at} quantize"),
        &derived.quantize,
        &by_hand.quantize,
    )?;
    same_field_texts(&at, derived, by_hand)?;
    same_desc(derived.type_desc(), by_hand.type_desc(), seen)
}

/// Compares the texts of two fields. One difference is the derivation's by design: a
/// reference to an entity, a link and a stable identity are never edited across several
/// objects, which a descriptor written by hand says only if its author writes it.
fn same_field_texts(at: &str, derived: &FieldDesc, by_hand: &FieldDesc) -> Result<(), Difference> {
    let (a, b) = (derived.texts, by_hand.texts);
    same(&format!("{at} doc"), &a.doc(), &b.doc())?;
    same(&format!("{at} title"), &a.title(), &b.title())?;
    same(&format!("{at} category"), &a.category(), &b.category())?;
    same(&format!("{at} group"), &a.group(), &b.group())?;
    same(&format!("{at} order"), &a.order(), &b.order())?;
    same(&format!("{at} display"), &a.display(), &b.display())?;
    // Only a field of a derived type: the provided types are the same on both sides.
    let single = at.starts_with("test.") && !edited_together(derived.item_kind);
    let expected = b.multi_edit().map(|together| together && !single);
    same(&format!("{at} multi_edit"), &a.multi_edit(), &expected)
}

/// Every twin: the derived descriptor, then the one written by hand.
fn twins() -> [(&'static TypeDesc, &'static TypeDesc); 17] {
    [
        (derived::Meters::TYPE_DESC, handwritten::Meters::TYPE_DESC),
        (derived::Item::TYPE_DESC, handwritten::Item::TYPE_DESC),
        (derived::Shape::TYPE_DESC, handwritten::Shape::TYPE_DESC),
        (derived::Spawn::TYPE_DESC, handwritten::Spawn::TYPE_DESC),
        (derived::Link::TYPE_DESC, handwritten::Link::TYPE_DESC),
        (derived::Kinds::TYPE_DESC, handwritten::Kinds::TYPE_DESC),
        (derived::Node::TYPE_DESC, handwritten::Node::TYPE_DESC),
        (derived::Handles::TYPE_DESC, handwritten::Handles::TYPE_DESC),
        (
            derived::FitsExactly::TYPE_DESC,
            handwritten::FitsExactly::TYPE_DESC,
        ),
        (derived::TooDeep::TYPE_DESC, handwritten::TooDeep::TYPE_DESC),
        (derived::Aim::TYPE_DESC, handwritten::Aim::TYPE_DESC),
        (derived::Pinned::TYPE_DESC, handwritten::Pinned::TYPE_DESC),
        (derived::Limit::TYPE_DESC, handwritten::Limit::TYPE_DESC),
        (derived::Ticks::TYPE_DESC, handwritten::Ticks::TYPE_DESC),
        (derived::Cue::TYPE_DESC, handwritten::Cue::TYPE_DESC),
        (
            derived::Labelled::TYPE_DESC,
            handwritten::Labelled::TYPE_DESC,
        ),
        (
            derived::Foundation::TYPE_DESC,
            handwritten::Foundation::TYPE_DESC,
        ),
    ]
}

// An item that passes for `test.item` (the same name, version and shape) and differs only
// in a bound, which the fingerprint does not mix: only a comparison that reaches the item
// of the list tells it from the true one. Plain comments: a documentation would be a text.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.item", version = 1)]
struct FalseItem {
    #[reflect(range(0..=9))]
    count: u16,
}

/// The rank of `items` among the fields of the spawner written by hand.
const ITEMS_RANK: usize = 11;

/// The fields of the spawner written by hand, its list of items holding `FalseItem`.
const FALSE_SPAWN_FIELDS: [FieldDesc; 13] = {
    let mut fields = match handwritten::SPAWN_FIELDS.first_chunk::<13>() {
        Some(fields) => *fields,
        None => panic!("the spawner written by hand has thirteen fields"),
    };
    fields[ITEMS_RANK] = FieldDesc::of::<Vec<FalseItem>>("items");
    fields
};

/// A false twin of the spawner: its first list (`tags`) is the true one, its second
/// (`items`) holds `FalseItem`.
static FALSE_SPAWN: TypeDesc = TypeDesc {
    fields: &FALSE_SPAWN_FIELDS,
    ..*handwritten::Spawn::TYPE_DESC
};

#[test]
fn a_false_twin_in_a_second_list_is_caught() {
    assert_eq!(handwritten::SPAWN_FIELDS[ITEMS_RANK].name, "items");
    // Both lists are `std.list`: the second is compared all the same, down to its item.
    let found = same_desc(derived::Spawn::TYPE_DESC, &FALSE_SPAWN, &mut Vec::new());
    assert!(
        found
            .as_ref()
            .is_err_and(|at| at.contains("test.item.count range")),
        "{found:?}"
    );
}

#[test]
fn derived_desc_equals_handwritten() -> Outcome {
    for (derived, by_hand) in twins() {
        same_desc(derived, by_hand, &mut Vec::new())?;
        // The fingerprint is the one the constructors compute, as for a type by hand.
        assert_eq!(
            derived.shape_hash,
            shape_hash(
                derived.kind,
                derived.value_kind,
                derived.fields,
                derived.variants
            )
        );
        // The same contract (name, version, shape), two types: never the same type. A
        // description is its own type, at the same address; a copy of it, at another address,
        // still describes the same type.
        let copy = *by_hand;
        assert!(
            by_hand.same_type(by_hand)
                && !derived.same_type(by_hand)
                && !derived.same_type(&copy)
                && by_hand.same_type(&copy)
                && copy.same_type(by_hand),
            "{}",
            derived.stable_name
        );
    }
    // The one difference by design: a reference to an entity is not edited across objects.
    let target = &derived::Kinds::TYPE_DESC.fields[0];
    assert_eq!(target.value_kind, ValueKind::EntityHandle);
    if cfg!(feature = "descriptions") {
        assert_eq!(target.texts.multi_edit(), Some(false));
        assert_eq!(
            handwritten::Kinds::TYPE_DESC.fields[0].texts.multi_edit(),
            Some(true)
        );
    }
    Ok(())
}

/// The value of every kind of the tests of the reflection, by hand.
fn kinds_by_hand() -> Outcome<handwritten::Kinds> {
    Ok(handwritten::Kinds {
        target: handle_at_generation(17, 3),
        mesh: AssetId::from_bits(0x0123_4567_89ab_cdef_0011_2233_4455_6677),
        rate: Rate::new(24_000, 1001)?,
        at: Timecode {
            hours: 1,
            minutes: 2,
            seconds: 3,
            frames: 4,
        },
        source_format: TimecodeFormat {
            rate: Rate::new(30_000, 1001)?,
            drop_frame: true,
        },
        mark: Timecode {
            hours: 0,
            minutes: 1,
            seconds: 0,
            frames: 2,
        },
        cell: CellCoords {
            level: 3,
            x: 12,
            y: -4,
            z: 0,
        },
        title: String::from("menu.start"),
        name: Some(intern("player_one")?),
        link: handwritten::Link { strength: 0.5 },
        big: u64::MAX,
        exact: -42,
        stable: StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2a),
        elapsed: Nanos(1000),
        color: [0.25, 0.5, 0.75, 1.0],
    })
}

/// A spawner by hand, every field away from its default.
fn spawn_by_hand() -> handwritten::Spawn {
    handwritten::Spawn {
        count: 5,
        label: String::from("abc"),
        speed: 2.5,
        enabled: true,
        tags: vec![String::from("a"), String::from("b")],
        lift: Some(1.5),
        shape: handwritten::Shape::Segment(1.0, 2.0),
        scale: Vec3::new(1.0, 2.0, 3.0),
        origin: WorldPosition::from_array([1.5, -2.0, 3.25]),
        height: handwritten::Meters(7.5),
        corners: [1, 2],
        items: vec![
            handwritten::Item { count: 1 },
            handwritten::Item { count: 2 },
        ],
        locked: 9,
    }
}

#[test]
fn values_go_from_one_twin_to_the_other() -> Outcome {
    // By hand to derived, then derived to by hand: the walks agree at each step.
    let spawn = spawn_by_hand();
    let mut derived_spawn = derived::Spawn::default();
    transfer(&spawn, &mut derived_spawn)?;
    assert_eq!(trace(&derived_spawn), trace(&spawn));
    assert_eq!(derived_spawn.shape, derived::Shape::Segment(1.0, 2.0));
    let mut back = handwritten::Spawn::default();
    transfer(&derived_spawn, &mut back)?;
    assert_eq!(back, spawn);

    let kinds = kinds_by_hand()?;
    let mut derived_kinds = derived::Kinds::default();
    transfer(&kinds, &mut derived_kinds)?;
    assert_eq!(trace(&derived_kinds), trace(&kinds));

    // Every variant of an enumeration, from another variant.
    for shape in [
        handwritten::Shape::Empty,
        handwritten::Shape::Sphere { radius: 2.0 },
        handwritten::Shape::Circle(1.5),
        handwritten::Shape::Segment(1.0, 2.0),
    ] {
        let mut derived_shape = derived::Shape::Sphere { radius: 9.0 };
        transfer(&shape, &mut derived_shape)?;
        assert_eq!(trace(&derived_shape), trace(&shape));
    }
    // A variant whose field has no starting value is built from the value read.
    let handle = handle_at(4);
    let mut aim = derived::Aim::Nowhere;
    transfer(&handwritten::Aim::At(handle), &mut aim)?;
    assert_eq!(aim, derived::Aim::At(handle));

    // A recursive type, a wrapper of an option, a tuple of a time code and its format.
    let node = handwritten::Node {
        value: 1,
        children: vec![handwritten::Node {
            value: 2,
            children: Vec::new(),
        }],
    };
    let mut derived_node = derived::Node::default();
    transfer(&node, &mut derived_node)?;
    assert_eq!(trace(&derived_node), trace(&node));
    let mut limit = derived::Limit(Some(3));
    transfer(&handwritten::Limit(None), &mut limit)?;
    assert_eq!(limit, derived::Limit(None));
    let cue = handwritten::Cue(
        Timecode {
            hours: 0,
            minutes: 0,
            seconds: 1,
            frames: 3,
        },
        handwritten::FILM,
    );
    let mut derived_cue = derived::Cue::default();
    transfer(&cue, &mut derived_cue)?;
    assert_eq!(trace(&derived_cue), trace(&cue));

    // Types without a starting value: written in place.
    let pinned = handwritten::Pinned { target: handle };
    let mut derived_pinned = derived::Pinned {
        target: handle_at(0),
    };
    transfer(&pinned, &mut derived_pinned)?;
    assert_eq!(derived_pinned.target, handle);
    let foundation = handwritten::Foundation {
        space: ColorSpace::AcesCg,
        spaces: Some(ColorSpace::Srgb),
        light: PhotometricUnit::Luminance,
        tick: TickIndex(12),
        wait: NanoDuration(34),
        key: NameKey::new("studio")?,
    };
    let mut derived_foundation = derived::Foundation {
        space: ColorSpace::Srgb,
        spaces: None,
        light: PhotometricUnit::Illuminance,
        tick: TickIndex(0),
        wait: NanoDuration(0),
        key: NameKey::new("none")?,
    };
    transfer(&foundation, &mut derived_foundation)?;
    assert_eq!(trace(&derived_foundation), trace(&foundation));
    Ok(())
}

/// Checks every name of `desc` against the grammar the derivation checks, down to the types
/// of its fields, each type once (by `TypeDesc::same_type`: the identity of the type, so that
/// a list of texts seen does not hide a list of items): its stable name and former names
/// (`module.name`), the names and former names of its named fields and of its variants
/// (`[a-z][a-z0-9_]*`), the settings that quantize a field (`domain.name`).
fn names_follow_the_grammar(desc: &'static TypeDesc, seen: &mut Vec<&'static TypeDesc>) -> Outcome {
    if seen.iter().any(|known| known.same_type(desc)) {
        return Ok(());
    }
    seen.push(desc);
    let owner = desc.stable_name;
    for name in core::iter::once(&owner).chain(desc.aliases) {
        if !is_stable_name(name) {
            return Err(format!("the stable name `{name}` of `{owner}`").into());
        }
    }
    for variant in desc.variants {
        for name in core::iter::once(&variant.name).chain(variant.aliases) {
            if !is_name_segment(name) {
                return Err(format!("the variant `{name}` of `{owner}`").into());
            }
        }
    }
    let variants = desc
        .variants
        .iter()
        .map(|variant| (variant.kind, variant.fields));
    for (kind, fields) in core::iter::once((desc.kind, desc.fields)).chain(variants) {
        for field in fields {
            // A field by rank, or the item of a container, is named by the reflection.
            let named = kind == TypeKind::Struct;
            if named && !is_name_segment(field.name) {
                return Err(format!("the field `{}` of `{owner}`", field.name).into());
            }
            if let Some(alias) = field.aliases.iter().find(|alias| !is_name_segment(alias)) {
                return Err(format!("the former name `{alias}` of `{owner}`").into());
            }
            if let Some(setting) = field.quantize.filter(|setting| !is_stable_name(setting)) {
                return Err(format!("the setting `{setting}` of `{owner}`").into());
            }
            names_follow_the_grammar(field.type_desc(), seen)?;
        }
    }
    Ok(())
}

#[test]
fn every_type_by_hand_is_described() -> Outcome {
    // The list of the tests of the reflection: each of its types, by hand or provided, has
    // names that follow the grammar the derivation checks.
    let mut seen = Vec::new();
    for desc in handwritten::declared() {
        names_follow_the_grammar(desc, &mut seen)?;
    }
    // The types of the tests of the reflection without a twin.
    let handwritten::TimecodePair(stamps) = handwritten::TimecodePair::default();
    assert_eq!(stamps, [handwritten::MIDNIGHT; 2]);
    assert_eq!(handwritten::TRACK_FIELDS.len(), 21);
    assert_eq!(handwritten::SPAWN_FIELDS.len(), 13);
    assert!(handwritten::Track::starting().is_some());
    Ok(())
}
