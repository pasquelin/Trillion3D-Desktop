//! The types the crate provides beyond the numbers and texts (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md, amendment
//! 2, point 15): color spaces, units of light, keys of names, indices and durations of the
//! foundation; and what the containers and the copy do with items without a starting value.

use t3dd_base::test_support::handle_at;
use t3dd_base::{ColorSpace, NameKey, NanoDuration, PhotometricUnit, TickIndex, TimecodeFormat};
use t3dd_reflect::{
    Reflect, ReflectError, Reflected, ValueEvent as E, check_field_paths_fit, copy_value,
};

use crate::Outcome;
use crate::reader::read_into;
use crate::trace::trace;
use crate::types::{Aim, FILM, Foundation, Pinned, Track};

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
    let source = Aim::At(handle_at(4));
    let mut target = Aim::Nowhere;
    copy_value(&mut target, &source)?;
    assert_eq!(target, source);
    let mut target = Aim::At(handle_at(9));
    copy_value(&mut target, &source)?;
    assert_eq!(target, source);
    copy_value(&mut target, &Aim::Nowhere)?;
    assert_eq!(target, Aim::Nowhere);
    Ok(())
}

#[test]
fn a_list_replaced_whole_or_not_at_all() -> Outcome {
    // Items without a starting value cannot be made: a list that would grow stays as it was.
    let mut list = vec![Pinned {
        target: handle_at(1),
    }];
    let other = vec![
        Pinned {
            target: handle_at(2),
        },
        Pinned {
            target: handle_at(3),
        },
    ];
    assert_eq!(list.set_from(&other), Err(ReflectError::NoDefault));
    assert_eq!(
        list,
        [Pinned {
            target: handle_at(1)
        }]
    );
    // As long or shorter, they are assigned in place.
    let mut list = vec![
        Pinned {
            target: handle_at(1),
        },
        Pinned {
            target: handle_at(4),
        },
    ];
    assert_eq!(list.set_from(&other), Ok(()));
    assert_eq!(list, other);
    assert_eq!(
        list.set_from(&vec![Pinned {
            target: handle_at(5)
        }]),
        Ok(())
    );
    assert_eq!(
        list,
        [Pinned {
            target: handle_at(5)
        }]
    );
    // A composite that holds such a list copies, as the copy of a variant does.
    let source = Track {
        pins: vec![Pinned {
            target: handle_at(6),
        }],
        ..Track::default()
    };
    let mut target = Track {
        pins: vec![Pinned {
            target: handle_at(7),
        }],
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

/// `count` pins, the first at `first`.
fn pins(first: u32, count: u32) -> Vec<Pinned> {
    (first..first + count)
        .map(|at| Pinned {
            target: handle_at(at),
        })
        .collect()
}

#[test]
fn a_container_of_lists_refused_is_left_as_it_was() {
    // The first inner list could be assigned, the second would grow by an item that cannot be
    // made: nothing of the first changes either, at any depth, in any container.
    let before = vec![pins(1, 2), pins(3, 1)];
    let refused = vec![pins(5, 1), pins(6, 2)];
    let mut list = before.clone();
    assert_eq!(list.set_from(&refused), Err(ReflectError::NoDefault));
    assert_eq!(list, before);

    let mut array = [pins(1, 2), pins(3, 1)];
    let other = [pins(5, 1), pins(6, 2)];
    assert_eq!(array.set_from(&other), Err(ReflectError::NoDefault));
    assert_eq!(array, [pins(1, 2), pins(3, 1)]);

    let mut optional = Some(before.clone());
    assert_eq!(
        optional.set_from(&Some(refused.clone())),
        Err(ReflectError::NoDefault)
    );
    assert_eq!(optional.as_ref(), Some(&before));
    // Given without its option, the same.
    assert_eq!(optional.set_from(&refused), Err(ReflectError::NoDefault));
    assert_eq!(optional.as_ref(), Some(&before));

    let mut deep = vec![before.clone()];
    assert_eq!(deep.set_from(&vec![refused]), Err(ReflectError::NoDefault));
    assert_eq!(deep, [before]);

    // A composite inside the list: its fields before the refused one stay too.
    let track = |gain, count| Track {
        gain,
        pins: pins(1, count),
        ..Track::default()
    };
    let mut tracks = vec![track(1.0, 1), track(2.0, 1)];
    let others = vec![track(3.0, 1), track(4.0, 2)];
    assert_eq!(tracks.set_from(&others), Err(ReflectError::NoDefault));
    assert_eq!((tracks[0].gain, tracks[1].gain), (1.0, 2.0));

    let mut optional = Some(track(1.0, 1));
    assert_eq!(
        optional.set_from(&Some(track(3.0, 2))),
        Err(ReflectError::NoDefault)
    );
    assert_eq!(optional.map(|track| track.gain), Some(1.0));

    // What can be copied is, the buffers kept and nothing allocated.
    let mut list = vec![pins(1, 2), pins(3, 1)];
    let buffers: Vec<_> = list.iter().map(|inner| inner.as_ptr()).collect();
    let admitted = vec![pins(5, 1), pins(6, 1)];
    let mut copied = Err(ReflectError::TypeMismatch);
    let counted = t3dd_base::test_support::allocations_of!(|| {
        copied = list.set_from(&admitted);
    });
    assert_eq!((copied, counted), (Ok(()), 0));
    assert_eq!(list, admitted);
    assert!(
        list.iter()
            .map(|inner| inner.as_ptr())
            .eq(buffers.iter().copied())
    );
}

#[test]
fn an_array_of_texts_keeps_its_buffers_when_copied() -> Outcome {
    let mut mine = [String::with_capacity(64), String::with_capacity(64)];
    let buffers = mine.each_ref().map(|text| text.as_ptr());
    mine.set_from(&[String::from("left"), String::from("right")])?;
    assert_eq!(mine, ["left", "right"]);
    assert_eq!(mine.each_ref().map(|text| text.as_ptr()), buffers);
    Ok(())
}

#[test]
fn a_value_not_made_says_why() {
    use t3dd_reflect::derive_support::made_from;
    let pinned = Pinned {
        target: handle_at(1),
    };
    // A list has a starting value, its item none: the list refuses the item it cannot make.
    assert_eq!(
        made_from::<Vec<Pinned>>(&vec![pinned.clone()]).err(),
        Some(ReflectError::NoDefault)
    );
    assert_eq!(
        made_from::<Pinned>(&pinned).err(),
        Some(ReflectError::NoDefault)
    );
    assert_eq!(
        made_from::<u32>(&"text".to_owned()).err(),
        Some(ReflectError::TypeMismatch)
    );
    assert_eq!(made_from::<Vec<u32>>(&vec![1u32]), Ok(vec![1]));
}

/// A text that is not a key of name is refused as an invalid text wherever the key is written:
/// alone, as an item of a list, as the inside of an empty option or of a full one, made on its
/// own, or read into a list; what was there stays, the list read aside. A value of another kind
/// stays a mismatch of types. Fault seen failing: a list and an empty option that answered a
/// mismatch of types.
#[test]
fn a_text_not_a_key_keeps_its_code_in_a_container() -> Outcome {
    let bad = "Studio Log".to_owned();
    let key = NameKey::new("studio")?;

    let mut alone = key;
    assert_eq!(alone.set_from(&bad), Err(ReflectError::TextInvalid));
    let mut list = vec![key];
    assert_eq!(list.push_item(&bad), Err(ReflectError::TextInvalid));
    assert_eq!(list.push_item(&true), Err(ReflectError::TypeMismatch));
    assert_eq!((alone, list.as_slice()), (key, [key].as_slice()));

    let mut empty: Option<NameKey> = None;
    assert_eq!(empty.set_from(&bad), Err(ReflectError::TextInvalid));
    assert_eq!(empty.set_from(&true), Err(ReflectError::TypeMismatch));
    let mut full = Some(key);
    assert_eq!(full.set_from(&bad), Err(ReflectError::TextInvalid));
    assert_eq!((empty, full), (None, Some(key)));

    assert_eq!(
        t3dd_reflect::derive_support::made_from::<NameKey>(&bad).err(),
        Some(ReflectError::TextInvalid)
    );
    let read = read_into(
        &mut list,
        &[E::ListStart, E::Text("Studio Log"), E::ListEnd],
    );
    assert_eq!(read[0].error, ReflectError::TextInvalid);
    Ok(())
}

/// A wrapper without a starting value, made from a value of its type all the same.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Link(u32);

t3dd_reflect::reflect_wrapper!(
    Link(u32),
    name = "test.link",
    version = 1,
    starting = none,
    reads = itself,
);

#[test]
fn items_made_without_a_starting_value_are_accepted_at_any_depth() {
    let links = |count: u32| (0..count).map(Link).collect::<Vec<_>>();
    // Each inner list grows: its items are made from those given.
    let mut lists = vec![links(1)];
    assert_eq!(lists.set_from(&vec![links(3)]), Ok(()));
    assert_eq!(lists, [links(3)]);
    let mut array = [links(0), links(1)];
    assert_eq!(array.set_from(&[links(2), links(2)]), Ok(()));
    assert_eq!(array, [links(2), links(2)]);
    let mut optional = Some(links(0));
    assert_eq!(optional.set_from(&Some(links(2))), Ok(()));
    assert_eq!(optional, Some(links(2)));
}
