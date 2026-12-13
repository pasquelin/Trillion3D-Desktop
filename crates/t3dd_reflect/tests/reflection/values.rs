//! The provided types and the trait: fields by rank, assignment, structural copy, items,
//! starting values, bounds and descriptors.

use t3dd_base::{Nanos, Rate, Timecode};
use t3dd_math::{Mat3, Mat4, Quat, Vec3, Vec4, WorldPosition};
use t3dd_reflect::{
    Admitted, FieldFlags, NumericRange, Reflect, ReflectError, Reflected, TypeKind, Unit,
    ValueKind, check_bounds, check_fields_bounds, copy_value, value_as, value_as_mut,
};

use crate::Outcome;
use crate::reader::{path, spawn_expected};
use crate::types::{Item, Meters, SPAWN_FIELDS, Shape, Spawn};

/// A second description of `Spawn`, at an address of its own: what the compiler may give a
/// constant in another place (a build without incremental compilation does). Other former
/// names, so that no build folds it into the first; the same type, so the same identity.
static SPAWN_COPY: t3dd_reflect::TypeDesc = Spawn::TYPE_DESC.with_aliases(&["test.former_spawn"]);

#[test]
fn fields_by_rank_and_assignment() -> Outcome {
    let mut spawn = spawn_expected();
    let count = spawn.field_mut(0).ok_or("count")?;
    count.set_from(&12u32)?;
    assert_eq!(count.set_from(&12u64), Err(ReflectError::TypeMismatch));
    assert_eq!(
        count.set_from(&String::from("12")),
        Err(ReflectError::TypeMismatch)
    );
    assert_eq!(spawn.count, 12);
    assert!(spawn.field(13).is_none());
    let label = spawn
        .field_mut(1)
        .and_then(value_as_mut::<String>)
        .ok_or("label")?;
    label.push_str("def");
    assert_eq!(spawn.label, "abcdef");
    // A variant: its fields by rank, the variant by `variant_rank`.
    let mut shape = Shape::Segment(1.0, 2.0);
    assert_eq!(shape.variant_rank(), Some(3));
    assert_eq!(shape.field(1).and_then(value_as::<f32>), Some(&2.0));
    shape.select_variant(1)?;
    assert_eq!(shape, Shape::Sphere { radius: 0.0 });
    assert_eq!(shape.select_variant(9), Err(ReflectError::NoSuchField));
    assert_eq!(spawn.select_variant(0), Err(ReflectError::TypeMismatch));
    assert_eq!(spawn.variant_rank(), None);
    Ok(())
}

#[test]
fn copy_through_the_reflection() -> Outcome {
    let source = spawn_expected();
    let mut target = Spawn::default();
    copy_value(&mut target, &source)?;
    assert_eq!(target, source);
    let mut other = Item::default();
    assert_eq!(
        copy_value(&mut other, &source),
        Err(ReflectError::TypeMismatch)
    );
    let mut meters = Meters(1.0);
    meters.set_from(&Meters(2.0))?;
    assert_eq!(meters, Meters(2.0));
    Ok(())
}

#[test]
fn items_of_containers() -> Outcome {
    let mut list = vec![1u32, 2];
    list.resize_items(4)?;
    assert_eq!(list, [1, 2, 0, 0]);
    list.resize_items(1)?;
    assert_eq!((list.item_count(), list.as_slice()), (1, &[1][..]));
    let mut optional: Option<u8> = None;
    assert_eq!(optional.item_count(), 0);
    assert!(optional.field(0).is_none());
    optional.resize_items(1)?;
    assert_eq!(optional, Some(0));
    assert_eq!(optional.resize_items(2), Err(ReflectError::TooLong));
    optional.resize_items(0)?;
    assert_eq!(optional, None);
    let mut array = [1u8, 2, 3];
    assert_eq!(array.resize_items(3), Ok(()));
    assert_eq!(array.resize_items(2), Err(ReflectError::TooShort));
    assert_eq!(array.resize_items(4), Err(ReflectError::TooLong));
    assert_eq!(array.field(2).and_then(value_as::<u8>), Some(&3));
    Ok(())
}

/// The numbers `1, 2, 3…`, one per item of a list of `N`: each item holds its rank plus one,
/// never zero, so that its negation is another number.
fn ranks<const N: usize>() -> [f32; N] {
    let mut next = 0.0;
    [(); N].map(|()| {
        next += 1.0;
        next
    })
}

/// Each item of `value`, built from `ranks`, holds the number of its rank; each one written
/// takes that number negated, and nothing is past the last.
fn items_at_their_ranks(value: &mut dyn Reflect, ranks: &[f32]) -> Outcome {
    assert_eq!(value.item_count(), ranks.len());
    for (rank, expected) in ranks.iter().enumerate() {
        assert_eq!(value.field(rank).and_then(value_as::<f32>), Some(expected));
        value
            .field_mut(rank)
            .ok_or("an item")?
            .set_from(&-expected)?;
    }
    assert!(value.field(ranks.len()).is_none());
    assert!(value.field_mut(ranks.len()).is_none());
    Ok(())
}

/// Vectors and matrices are lists of floats, every item at its rank: matrices by columns,
/// flat (item 5 of a 3×3 is the third row of the second column).
#[test]
fn vectors_and_matrices_are_lists_of_floats() -> Outcome {
    let negated = |ranks: &[f32]| ranks.iter().map(|rank| -rank).collect::<Vec<_>>();
    let three = ranks();
    let mut vector = Vec3::from_array(three);
    items_at_their_ranks(&mut vector, &three)?;
    assert_eq!(vector.to_array().to_vec(), negated(&three));
    let four = ranks();
    let mut vector = Vec4::from_array(four);
    items_at_their_ranks(&mut vector, &four)?;
    assert_eq!(vector.to_array().to_vec(), negated(&four));
    let mut rotation = Quat::from_array(four);
    items_at_their_ranks(&mut rotation, &four)?;
    assert_eq!(rotation.to_array().to_vec(), negated(&four));
    let nine = ranks();
    let mut matrix = Mat3::from_cols_array(nine);
    items_at_their_ranks(&mut matrix, &nine)?;
    assert_eq!(matrix.to_cols_array().to_vec(), negated(&nine));
    let sixteen = ranks();
    let mut matrix = Mat4::from_cols_array(sixteen);
    items_at_their_ranks(&mut matrix, &sixteen)?;
    assert_eq!(matrix.to_cols_array().to_vec(), negated(&sixteen));
    assert_eq!(
        Quat::default().field(3).and_then(value_as::<f32>),
        Some(&1.0)
    );
    assert_eq!(<Mat4>::VALUE_KIND, ValueKind::List { fixed: Some(16) });
    assert_eq!(WorldPosition::VALUE_KIND, ValueKind::WorldPosition);
    Ok(())
}

#[test]
fn starting_values_of_the_provided_types() -> Outcome {
    for (desc, has_default) in [
        (u32::TYPE_DESC, true),
        (String::TYPE_DESC, true),
        (<Vec<Item>>::TYPE_DESC, true),
        (<[Vec3; 2]>::TYPE_DESC, true),
        (Timecode::TYPE_DESC, true),
        (Nanos::TYPE_DESC, true),
        (Rate::TYPE_DESC, false),
        (t3dd_base::RawHandle::TYPE_DESC, false),
    ] {
        assert_eq!(
            desc.default_value.is_some(),
            has_default,
            "{}",
            desc.stable_name
        );
    }
    let made = (Spawn::TYPE_DESC.default_value.ok_or("a default")?)();
    assert_eq!(value_as::<Spawn>(made.as_ref()), Some(&Spawn::default()));
    let array = (<[Vec3; 2]>::TYPE_DESC.default_value.ok_or("a default")?)();
    assert_eq!(
        value_as::<[Vec3; 2]>(array.as_ref()),
        Some(&[Vec3::ZERO; 2])
    );
    Ok(())
}

#[test]
fn bounds_checked_on_a_value() -> Outcome {
    let [count, label, speed, _, tags, lift, ..] = SPAWN_FIELDS else {
        return Err("the fields of a spawn".into());
    };
    assert_eq!(check_bounds(count, &50u32), Ok(()));
    assert_eq!(check_bounds(count, &0u32), Err(ReflectError::OutOfRange));
    assert_eq!(
        check_bounds(label, &String::new()),
        Err(ReflectError::TooShort)
    );
    assert_eq!(
        check_bounds(label, &String::from("ab1")),
        Err(ReflectError::PatternMismatch)
    );
    assert_eq!(check_bounds(speed, &11.0f32), Err(ReflectError::OutOfRange));
    let four: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
    assert_eq!(check_bounds(tags, &four), Err(ReflectError::TooLong));
    let wrong_item = vec![String::from("A")];
    assert_eq!(
        check_bounds(tags, &wrong_item),
        Err(ReflectError::PatternMismatch)
    );
    assert_eq!(
        check_bounds(lift, &Some(20.0f64)),
        Err(ReflectError::OutOfRange)
    );
    assert_eq!(check_bounds(lift, &None::<f64>), Ok(()));
    // The rules of a value read from JSON stay with `check_fields_bounds`: here, the count of
    // a list before its items, and a time code without a text unchecked.
    let four_wrong: Vec<String> = ["a", "B", "c", "d"].map(String::from).to_vec();
    assert_eq!(check_bounds(tags, &four_wrong), Err(ReflectError::TooLong));
    let marks = t3dd_reflect::FieldDesc::of::<Vec<Timecode>>("marks");
    let unreadable = vec![Timecode {
        hours: 100,
        minutes: 0,
        seconds: 0,
        frames: 0,
    }];
    assert_eq!(check_bounds(&marks, &unreadable), Ok(()));
    Ok(())
}

#[test]
fn every_field_of_a_value_checked_with_its_path() -> Outcome {
    assert!(check_fields_bounds(&spawn_expected()).is_ok());
    // The first field refused, its path from the value, what it admits.
    let mut fast = spawn_expected();
    fast.speed = 11.0;
    let refused = check_fields_bounds(&fast).err().ok_or("refused")?;
    assert_eq!(refused.error, ReflectError::OutOfRange);
    assert_eq!(refused.path, path(&[2])?);
    assert_eq!(
        refused.admitted,
        Admitted::Range(NumericRange::Float {
            min: 0.0,
            max: 10.0
        })
    );
    // A float that is not finite is refused, as in JSON.
    fast.speed = f32::NAN;
    let refused = check_fields_bounds(&fast).err().ok_or("refused")?;
    assert_eq!(refused.path, path(&[2])?);
    // Inside an optional value, which takes no step, and in an item of a list, which takes one.
    let mut high = spawn_expected();
    high.lift = Some(20.0);
    let refused = check_fields_bounds(&high).err().ok_or("refused")?;
    assert_eq!(refused.path, path(&[5])?);
    let mut tagged = spawn_expected();
    tagged.tags[1] = String::from("A");
    let refused = check_fields_bounds(&tagged).err().ok_or("refused")?;
    assert_eq!(refused.error, ReflectError::PatternMismatch);
    // The rank of the item refused is a step, as the reader gives it.
    assert_eq!(refused.path, path(&[4, 1])?);
    Ok(())
}

#[test]
fn a_list_given_to_a_walk_alone_is_refused_by_its_walk() -> Outcome {
    use crate::types::{WALKED_FIELDS, Walked, WalkedList};

    let field = WALKED_FIELDS.first().ok_or("the field of the list")?;
    let within = WalkedList(vec![1, 10]);
    let past = WalkedList(vec![1, 50]);
    // Its items reach no check by rank: the refusal of the walk is the one given.
    assert_eq!(check_bounds(field, &within), Ok(()));
    assert_eq!(check_bounds(field, &past), Err(ReflectError::OutOfRange));
    assert!(check_fields_bounds(&Walked { list: within }).is_ok());
    let refused = check_fields_bounds(&Walked { list: past })
        .err()
        .ok_or("refused")?;
    assert_eq!(refused.error, ReflectError::OutOfRange);
    assert_eq!(refused.path, path(&[0])?);
    Ok(())
}

#[test]
fn a_type_without_bounds_is_known_ahead() {
    use t3dd_reflect::holds_bounds;

    // Nothing to refuse: integers and texts without bounds, lists and wrappers of them.
    for desc in [
        crate::types::Item::TYPE_DESC,
        crate::types::Ticks::TYPE_DESC,
        <Vec<crate::types::Item>>::TYPE_DESC,
        <Option<String>>::TYPE_DESC,
    ] {
        assert!(!holds_bounds(desc), "{}", desc.stable_name);
    }
    // A range, a length, a pattern, a float, a position, a recursion: something to check.
    for desc in [
        crate::types::Spawn::TYPE_DESC,
        crate::types::Meters::TYPE_DESC,
        crate::types::Track::TYPE_DESC,
        crate::types::Node::TYPE_DESC,
        crate::types::Shape::TYPE_DESC,
        <Option<f64>>::TYPE_DESC,
        WorldPosition::TYPE_DESC,
    ] {
        assert!(holds_bounds(desc), "{}", desc.stable_name);
    }
}

#[test]
fn descriptors_of_fields() {
    let desc = Spawn::TYPE_DESC;
    assert_eq!(desc.kind, TypeKind::Struct);
    assert_eq!(desc.field_rank("count"), Some(0));
    assert_eq!(desc.field_rank("amount"), Some(0));
    assert_eq!(desc.field_rank("nothing"), None);
    assert_eq!(desc.fields[2].unit, Some(Unit::MeterPerSecond));
    assert!(desc.fields[12].flags.contains(FieldFlags::READ_ONLY));
    assert!(desc.fields[8].flags.contains(FieldFlags::WORLD_POSITION));
    assert!(desc.fields[0].flags.contains(FieldFlags::SAVED));
    assert!(Meters::TYPE_DESC.is_wrapper() && !desc.is_wrapper());
    let shape = Shape::TYPE_DESC;
    assert_eq!(shape.variant_rank("ball"), Some(1));
    assert_eq!(shape.variant_rank("circle"), Some(2));
    assert!(shape.variants[2].is_wrapper() && !shape.variants[3].is_wrapper());
    assert_eq!(shape.variants[1].field_rank("radius"), Some(0));
    assert_eq!(
        <Vec<Item>>::TYPE_DESC
            .item()
            .map(|item| item.type_desc().stable_name),
        Some("test.item")
    );
    assert!(desc.same_type(Spawn::TYPE_DESC) && !desc.same_type(Item::TYPE_DESC));
    // The identity of the type, whatever the address of the description: a copy elsewhere is
    // the same type; two lists of composites share their name and their shape, never their type.
    assert!(!core::ptr::eq(Spawn::TYPE_DESC, &SPAWN_COPY) && SPAWN_COPY.same_type(desc));
    let (items, shapes) = (<Vec<Item>>::TYPE_DESC, <Vec<Shape>>::TYPE_DESC);
    assert_eq!(
        (items.stable_name, items.version, items.shape_hash),
        (shapes.stable_name, shapes.version, shapes.shape_hash)
    );
    assert!(!items.same_type(shapes) && items.same_type(items));
    // The texts follow the option `descriptions`.
    #[cfg(feature = "descriptions")]
    assert_eq!(desc.texts.doc(), Some("A spawner."));
    #[cfg(not(feature = "descriptions"))]
    assert_eq!(desc.texts.doc(), None);
}
