//! The types the crate provides beyond the numbers and texts (docs/design/ecs.md, amendment
//! 2, point 15): color spaces, units of light, keys of names, indices and durations of the
//! foundation; and what the containers and the copy do with items without a starting value.

use core::num::NonZeroU32;

use t3dd_base::{
    ColorSpace, NameKey, NanoDuration, PhotometricUnit, RawHandle, TickIndex, TimecodeFormat,
};
use t3dd_math::{Mat4, Vec4};
use t3dd_reflect::{
    Reflect, ReflectError, Reflected, ValueEvent as E, check_field_paths_fit, copy_value, value_as,
};

use crate::Outcome;
use crate::reader::read_into;
use crate::trace::trace;
use crate::types::{Aim, FILM, Foundation, Pinned, Track};

fn handle(index: u32) -> RawHandle {
    RawHandle::new(index, NonZeroU32::MIN)
}

/// A value of the added types.
fn foundation() -> Result<Foundation, t3dd_base::BaseError> {
    Ok(Foundation {
        space: ColorSpace::Srgb,
        spaces: None,
        light: PhotometricUnit::LuminousFlux,
        tick: TickIndex(0),
        wait: NanoDuration(0),
        key: NameKey::new("start")?,
    })
}

#[test]
fn color_spaces_by_their_texts_and_named_ones_by_their_keys() -> Outcome {
    let mut space = ColorSpace::Srgb;
    assert_eq!(read_into(&mut space, &[E::Text("acescg")]), []);
    assert_eq!(space, ColorSpace::AcesCg);
    let named = [
        E::TableStart,
        E::Key("named"),
        E::Text("studio_log"),
        E::TableEnd,
    ];
    assert_eq!(read_into(&mut space, &named), []);
    assert_eq!(space, ColorSpace::Named(NameKey::new("studio_log")?));
    // A key that is not a key of name: refused, the space stays as it was.
    let mut space = ColorSpace::LinearSrgb;
    let bad = [
        E::TableStart,
        E::Key("named"),
        E::Text("Studio Log"),
        E::TableEnd,
    ];
    assert_eq!(
        read_into(&mut space, &bad)[0].error,
        ReflectError::TextInvalid
    );
    assert_eq!(space, ColorSpace::LinearSrgb);
    assert_eq!(
        read_into(&mut space, &[E::Text("rgb")])[0].error,
        ReflectError::NoSuchField
    );
    // Every known space is a variant, by its text.
    let variants: Vec<&str> = ColorSpace::TYPE_DESC
        .variants
        .iter()
        .map(|variant| variant.name)
        .collect();
    let mut expected: Vec<&str> = ColorSpace::KNOWN
        .iter()
        .filter_map(|space| space.known_text())
        .collect();
    expected.push("named");
    assert_eq!(variants, expected);
    // An optional space is made from the text read.
    let mut value = foundation()?;
    let events = [
        E::TableStart,
        E::Key("spaces"),
        E::Text("rec2100_pq"),
        E::TableEnd,
    ];
    assert_eq!(read_into(&mut value, &events), []);
    assert_eq!(value.spaces, Some(ColorSpace::Rec2100Pq));
    Ok(())
}

#[test]
fn the_other_added_types_read_and_write() -> Outcome {
    let mut value = foundation()?;
    let events = [
        E::TableStart,
        E::Key("light"),
        E::Text("lx"),
        E::Key("tick"),
        E::Int(42),
        E::Key("wait"),
        E::Int(250),
        E::Key("key"),
        E::Text("exposure"),
        E::TableEnd,
    ];
    assert_eq!(read_into(&mut value, &events), []);
    assert_eq!(value.light, PhotometricUnit::Illuminance);
    assert_eq!((value.tick, value.wait), (TickIndex(42), NanoDuration(250)));
    assert_eq!(value.key.as_str(), "exposure");
    assert_eq!(
        trace(&value),
        "test.foundation{space=base.color_space{srgb#0:},spaces=none,\
         light=base.photometric_unit{lx#2:},tick=base.tick_index{0=42u64},\
         wait=base.nano_duration{0=250u64},key=\"exposure\"}"
    );
    let refused = [
        E::TableStart,
        E::Key("key"),
        E::Text("Exposure"),
        E::TableEnd,
    ];
    assert_eq!(
        read_into(&mut value, &refused)[0].error,
        ReflectError::TextInvalid
    );
    assert_eq!(value.key.as_str(), "exposure");
    for unit in PhotometricUnit::ALL {
        let mut read = PhotometricUnit::Exposure;
        assert_eq!(read_into(&mut read, &[E::Text(unit.as_str())]), []);
        assert_eq!(read, unit);
    }
    check_field_paths_fit(Foundation::TYPE_DESC)?;
    Ok(())
}

#[test]
fn a_format_of_time_code_is_made_from_itself() -> Outcome {
    let mut format: Option<TimecodeFormat> = None;
    format.set_from(&FILM)?;
    assert_eq!(format, Some(FILM));
    assert_eq!(TimecodeFormat::from_reflected(&FILM), Some(FILM));
    Ok(())
}

#[test]
fn a_variant_is_copied_from_its_source() -> Outcome {
    // `at` has no starting value: the copy takes the variant from the source, whole.
    let source = Aim::At(handle(4));
    let mut target = Aim::Nowhere;
    copy_value(&mut target, &source)?;
    assert_eq!(target, source);
    let mut target = Aim::At(handle(9));
    copy_value(&mut target, &source)?;
    assert_eq!(target, source);
    copy_value(&mut target, &Aim::Nowhere)?;
    assert_eq!(target, Aim::Nowhere);
    Ok(())
}

#[test]
fn a_list_replaced_whole_or_not_at_all() -> Outcome {
    // Items without a starting value cannot be made: a list that would grow stays as it was.
    let mut list = vec![Pinned { target: handle(1) }];
    let other = vec![Pinned { target: handle(2) }, Pinned { target: handle(3) }];
    assert_eq!(list.set_from(&other), Err(ReflectError::NoDefault));
    assert_eq!(list, [Pinned { target: handle(1) }]);
    // As long or shorter, they are assigned in place.
    let mut list = vec![Pinned { target: handle(1) }, Pinned { target: handle(4) }];
    assert_eq!(list.set_from(&other), Ok(()));
    assert_eq!(list, other);
    assert_eq!(list.set_from(&vec![Pinned { target: handle(5) }]), Ok(()));
    assert_eq!(list, [Pinned { target: handle(5) }]);
    // A composite that holds such a list copies, as the copy of a variant does.
    let source = Track {
        pins: vec![Pinned { target: handle(6) }],
        ..Track::default()
    };
    let mut target = Track {
        pins: vec![Pinned { target: handle(7) }],
        ..Track::default()
    };
    copy_value(&mut target, &source)?;
    assert_eq!(target.pins, source.pins);
    // The texts of a list keep their buffers.
    let mut texts = vec![String::with_capacity(64)];
    let capacity = texts[0].capacity();
    texts.set_from(&vec![String::from("a")])?;
    assert_eq!((texts[0].as_str(), texts[0].capacity()), ("a", capacity));
    // Items that can be made replace the list, shorter or longer.
    let mut numbers = vec![1u8, 2, 3];
    assert_eq!(numbers.set_from(&vec![7u8]), Ok(()));
    assert_eq!(numbers, [7]);
    let mut array = [1u8, 2];
    assert_eq!(array.set_from(&[5u8, 6]), Ok(()));
    assert_eq!(array, [5, 6]);
    Ok(())
}

#[test]
fn a_matrix_by_the_rank_of_each_number() {
    let mut matrix = Mat4::IDENTITY;
    assert_eq!(matrix.field(0).and_then(value_as::<f32>), Some(&1.0));
    assert_eq!(matrix.field(1).and_then(value_as::<f32>), Some(&0.0));
    assert_eq!(matrix.field(15).and_then(value_as::<f32>), Some(&1.0));
    assert!(matrix.field(16).is_none());
    if let Some(last) = matrix.field_mut(14) {
        assert_eq!(last.set_from(&2.5f32), Ok(()));
    }
    assert_eq!(matrix.w_axis.z, 2.5);
    let vector = Vec4::new(1.0, 2.0, 3.0, 4.0);
    assert_eq!(vector.field(3).and_then(value_as::<f32>), Some(&4.0));
}
