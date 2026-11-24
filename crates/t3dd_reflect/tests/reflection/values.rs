//! The provided types and the trait: fields by rank, assignment, structural copy, items,
//! starting values, bounds and descriptors.

use t3dd_base::{Nanos, Rate, Timecode};
use t3dd_math::{Mat3, Mat4, Quat, Vec3, Vec4, WorldPosition};
use t3dd_reflect::{
    FieldFlags, Reflect, ReflectError, Reflected, TypeKind, Unit, ValueKind, check_bounds,
    copy_value, value_as, value_as_mut,
};

use crate::Outcome;
use crate::reader::spawn_expected;
use crate::types::{Item, Meters, SPAWN_FIELDS, Shape, Spawn};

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

#[test]
fn vectors_and_matrices_are_lists_of_floats() -> Outcome {
    let mut vector = Vec3::new(1.0, 2.0, 3.0);
    vector.field_mut(2).ok_or("z")?.set_from(&9.0f32)?;
    assert_eq!(vector, Vec3::new(1.0, 2.0, 9.0));
    assert!(vector.field(3).is_none());
    assert_eq!(Vec4::default().item_count(), 4);
    assert_eq!(
        Quat::default().field(3).and_then(value_as::<f32>),
        Some(&1.0)
    );
    // Matrices by columns, flat: item 5 of a 3×3 is the third row of the second column.
    let matrix = Mat3::from_cols_array([0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    for index in 0..9u8 {
        assert_eq!(
            matrix.field(usize::from(index)).and_then(value_as::<f32>),
            Some(&f32::from(index))
        );
    }
    let mut big = Mat4::IDENTITY;
    big.field_mut(12)
        .ok_or("translation x")?
        .set_from(&5.0f32)?;
    assert_eq!(big.w_axis.x, 5.0);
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
    Ok(())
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
    // The texts follow the option `descriptions`.
    #[cfg(feature = "descriptions")]
    assert_eq!(desc.texts.doc(), Some("A spawner."));
    #[cfg(not(feature = "descriptions"))]
    assert_eq!(desc.texts.doc(), None);
}
