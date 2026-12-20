//! A refused value leaves its field as it was (`004-monde-entites-et-composants` 3.1): variants,
//! optional values, items of lists, coordinates and time codes are written only once
//! accepted. And what each field admits, through wrappers, optional values, lists and
//! tuples; one error per wrong entry; a reading that goes on after an event out of place.

use t3dd_base::Timecode;
use t3dd_base::test_support::handle_at;
use t3dd_collections::{find_name, intern};
use t3dd_math::{Vec3, WorldPosition};
use t3dd_reflect::{
    Admitted, FieldDesc, NameRule, NumericRange, ReflectError, ReflectReader, TextSpan,
    UnknownFields, ValueEvent as E, check_bounds, check_bounds_keeping_infinities,
};

use crate::Outcome;
use crate::reader::{feed, path, read_into, read_with, the_only_refusal};
use crate::types::{
    Aim, Cue, Item, Kinds, Limit, MIDNIGHT, Meters, Shape, Spawn, TRACK_FIELDS, Track,
};

/// The events of a table of one field.
pub fn one_field<'e>(name: &'e str, value: &[E<'e>]) -> Vec<E<'e>> {
    let mut events = vec![E::TableStart, E::Key(name)];
    events.extend_from_slice(value);
    events.push(E::TableEnd);
    events
}

/// The drop-frame format of NTSC, as events.
pub const NTSC_EVENTS: [E<'static>; 6] = [
    E::TableStart,
    E::Key("rate"),
    E::Text("30000/1001"),
    E::Key("drop_frame"),
    E::Bool(true),
    E::TableEnd,
];

/// The events of the table `events` whose last event gives way to the field `key` at the
/// drop-frame format of NTSC, then to `end`.
pub fn with_format<'e>(mut events: Vec<E<'e>>, key: &'e str, end: E<'e>) -> Vec<E<'e>> {
    events.pop();
    events.push(E::Key(key));
    events.extend_from_slice(&NTSC_EVENTS);
    events.push(end);
    events
}

#[test]
fn a_refused_coordinate_leaves_the_position_as_it_was() -> Outcome {
    let before = WorldPosition::from_array([1.0, 2.0, 3.0]);
    let cases: [(&[E<'_>], ReflectError); 4] = [
        // Out of the range of the field, in the middle.
        (
            &[
                E::ListStart,
                E::Float(1.0),
                E::Float(500.0),
                E::Float(3.0),
                E::ListEnd,
            ],
            ReflectError::OutOfRange,
        ),
        // Not finite.
        (
            &[
                E::ListStart,
                E::Float(f64::NAN),
                E::Float(0.0),
                E::Float(0.0),
                E::ListEnd,
            ],
            ReflectError::OutOfRange,
        ),
        // Not a number.
        (
            &[
                E::ListStart,
                E::Float(0.0),
                E::Text("x"),
                E::Float(0.0),
                E::ListEnd,
            ],
            ReflectError::TypeMismatch,
        ),
        // Too many: one error for the position, not one per coordinate.
        (
            &[
                E::ListStart,
                E::Float(0.0),
                E::Float(0.0),
                E::Float(0.0),
                E::Float(0.0),
                E::Text("x"),
                E::ListEnd,
            ],
            ReflectError::TooLong,
        ),
    ];
    for (value, refusal) in cases {
        let mut track = Track {
            origin: before,
            ..Track::default()
        };
        let errors = read_into(&mut track, &one_field("origin", value));
        assert_eq!(
            the_only_refusal(&errors),
            Some((refusal, path(&[8])?)),
            "{value:?}: {errors:?}"
        );
        assert_eq!(track.origin, before, "{value:?}");
    }
    Ok(())
}

#[test]
fn a_time_code_is_written_once_its_format_is_known() -> Outcome {
    // 00:01:00;00 is a number the drop-frame rule skips; 00:01:00;02 is the next image.
    let mut events = with_format(
        one_field("cue", &[E::Text("00:01:00;00")]),
        "format",
        E::TableEnd,
    );
    let mut track = Track::default();
    let errors = read_into(&mut track, &events);
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TextInvalid, path(&[3])?)),
        "{errors:?}"
    );
    // The optional value refused stays empty.
    assert_eq!(track.cue, None);
    events[2] = E::Text("00:01:00;02");
    let mut track = Track::default();
    assert_eq!(read_into(&mut track, &events), []);
    let expected = Timecode {
        hours: 0,
        minutes: 1,
        seconds: 0,
        frames: 2,
    };
    assert_eq!(track.cue, Some(expected));
    // In a tuple, the time code waits for the end of the tuple too.
    let mut tuple = vec![E::ListStart, E::Text("00:01:00;00")];
    tuple.extend_from_slice(&NTSC_EVENTS);
    tuple.push(E::ListEnd);
    let mut cue = Cue::default();
    let errors = read_into(&mut cue, &tuple);
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TextInvalid, path(&[0])?)),
        "{errors:?}"
    );
    assert_eq!(cue.0, MIDNIGHT);
    tuple[1] = E::Text("00:01:00;02");
    assert_eq!(read_into(&mut cue, &tuple), []);
    assert_eq!(cue.0, expected);
    Ok(())
}

#[test]
fn a_nested_list_takes_no_length_of_its_field() -> Outcome {
    let point = [
        E::ListStart,
        E::Float(1.0),
        E::Float(2.0),
        E::Float(3.0),
        E::ListEnd,
    ];
    let mut value = vec![E::ListStart];
    for _ in 0..4 {
        value.extend_from_slice(&point);
    }
    value.push(E::ListEnd);
    let mut track = Track::default();
    assert_eq!(read_into(&mut track, &one_field("points", &value)), []);
    assert_eq!(track.points, [Vec3::new(1.0, 2.0, 3.0); 4]);
    // The length bounds the list of the field, not each point.
    value.drain(1..1 + point.len());
    let errors = read_into(&mut track, &one_field("points", &value));
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TooShort, path(&[0])?)),
        "{errors:?}"
    );
    Ok(())
}

#[test]
fn a_wrapper_of_an_optional_value_reads_nothing() {
    let mut limit = Limit(Some(5));
    assert_eq!(read_into(&mut limit, &[E::Null]), []);
    assert_eq!(limit, Limit(None));
    assert_eq!(read_into(&mut limit, &[E::Int(7)]), []);
    assert_eq!(limit, Limit(Some(7)));
}

#[test]
fn floats_keep_their_infinities_and_are_checked_at_their_width() -> Outcome {
    // NaN is refused at both widths, and leaves the field as it was.
    let mut wide = 1.0f64;
    let errors = read_into(&mut wide, &[E::Float(f64::NAN)]);
    assert_eq!(errors[0].error, ReflectError::OutOfRange);
    assert_eq!(wide, 1.0);
    let mut narrow = 1.0f32;
    let errors = read_into(&mut narrow, &[E::Float(f64::NAN)]);
    assert_eq!(errors[0].error, ReflectError::OutOfRange);
    assert_eq!(narrow, 1.0);
    assert_eq!(
        check_bounds(&TRACK_FIELDS[7], &f64::NAN),
        Err(ReflectError::OutOfRange)
    );
    // An infinity is kept at both widths: a scene keeps one and reads it back
    // (`004-monde-entites-et-composants` 17.1).
    for infinity in [f64::INFINITY, f64::NEG_INFINITY] {
        let mut wide = 1.0f64;
        assert_eq!(read_into(&mut wide, &[E::Float(infinity)]), []);
        assert_eq!(wide, infinity);
        let mut narrow = 1.0f32;
        assert_eq!(read_into(&mut narrow, &[E::Float(infinity)]), []);
        assert_eq!(f64::from(narrow), infinity);
        // The items of a list and the value of an optional value, the same.
        let mut floats: Vec<f32> = Vec::new();
        let list = [E::ListStart, E::Float(infinity), E::Float(2.0), E::ListEnd];
        assert_eq!(read_into(&mut floats, &list), []);
        assert_eq!(floats, [narrow, 2.0]);
        let mut lift: Option<f64> = None;
        assert_eq!(read_into(&mut lift, &[E::Float(infinity)]), []);
        assert_eq!(lift, Some(infinity));
        // A range of the field that does not hold it refuses it, and says the range.
        let mut track = Track::default();
        let before = track.gain;
        let errors = read_into(&mut track, &one_field("gain", &[E::Float(infinity)]));
        assert_eq!(
            (errors[0].error, errors[0].path, errors[0].admitted),
            (
                ReflectError::OutOfRange,
                path(&[7])?,
                Admitted::Range(NumericRange::Float {
                    min: 0.0,
                    max: f64::from(0.1f32)
                })
            )
        );
        assert_eq!(track.gain.to_bits(), before.to_bits());
        // A position in the world stays finite, even in a field without a range (the origin
        // of a spawner has none).
        let origin = [
            E::ListStart,
            E::Float(0.0),
            E::Float(infinity),
            E::Float(0.0),
            E::ListEnd,
        ];
        let mut spawn = Spawn::default();
        let errors = read_into(&mut spawn, &one_field("origin", &origin));
        assert_eq!(
            errors.first().map(|error| error.error),
            Some(ReflectError::OutOfRange)
        );
        assert_eq!(spawn.origin, Spawn::default().origin);
        // Written by path, it has no text in JSON: refused (`004-monde-entites-et-composants` 3.1).
        assert_eq!(
            check_bounds(&TRACK_FIELDS[7], &infinity),
            Err(ReflectError::OutOfRange)
        );
        // Put into the world from a scene, it is kept, as by the reader: the same rule, the
        // range of the field included (`004-monde-entites-et-composants` 18.5).
        let reach = FieldDesc::of::<f32>("reach");
        assert_eq!(check_bounds_keeping_infinities(&reach, &narrow), Ok(()));
        assert_eq!(check_bounds_keeping_infinities(&reach, &wide), Ok(()));
        assert_eq!(
            check_bounds_keeping_infinities(&TRACK_FIELDS[7], &narrow),
            Err(ReflectError::OutOfRange)
        );
        let origin = WorldPosition::from_array([0.0, infinity, 0.0]);
        assert_eq!(
            check_bounds_keeping_infinities(&FieldDesc::of::<WorldPosition>("place"), &origin),
            Err(ReflectError::OutOfRange)
        );
    }
    assert_eq!(
        check_bounds_keeping_infinities(&FieldDesc::of::<f32>("reach"), &f32::NAN),
        Err(ReflectError::OutOfRange)
    );
    // A finite float past the width of 32 bits is no infinity: refused, not rounded to one.
    let mut narrow = 1.0f32;
    let errors = read_into(&mut narrow, &[E::Float(1e39)]);
    assert_eq!(errors[0].error, ReflectError::OutOfRange);
    assert_eq!(narrow, 1.0);
    // A 32-bit field keeps its value narrowed: 0.1 narrowed is just above 0.1, and the bound
    // narrowed the same way keeps it; what narrows above the bound is refused.
    let mut track = Track::default();
    let at_bound = f64::from(0.1f32);
    assert_eq!(
        read_into(&mut track, &one_field("gain", &[E::Float(at_bound)])),
        []
    );
    assert_eq!(track.gain, 0.1);
    let errors = read_into(&mut track, &one_field("gain", &[E::Float(0.100_001)]));
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::OutOfRange, path(&[7])?)),
        "{errors:?}"
    );
    assert_eq!(track.gain, 0.1);
    // By path: a float that is not finite is out of range too.
    assert_eq!(
        check_bounds(&TRACK_FIELDS[7], &f32::NAN),
        Err(ReflectError::OutOfRange)
    );
    assert_eq!(check_bounds(&TRACK_FIELDS[7], &0.1f32), Ok(()));
    let origin = WorldPosition::from_array([0.0, f64::INFINITY, 0.0]);
    assert_eq!(
        check_bounds(&TRACK_FIELDS[8], &origin),
        Err(ReflectError::OutOfRange)
    );
    Ok(())
}

#[test]
fn a_refused_value_leaves_its_field_as_it_was() -> Outcome {
    // A variant: refused, the variant and its data stay, whatever the shape refused.
    let cases: [(&[E<'_>], Shape); 4] = [
        // A table where the variant reads a list.
        (
            &[
                E::TableStart,
                E::Key("segment"),
                E::TableStart,
                E::TableEnd,
                E::TableEnd,
            ],
            Shape::Circle(1.0),
        ),
        // A scalar refused, for a variant of one field.
        (
            &[E::TableStart, E::Key("circle"), E::Text("x"), E::TableEnd],
            Shape::Sphere { radius: 3.0 },
        ),
        // A list, for a variant of one scalar.
        (
            &[
                E::TableStart,
                E::Key("circle"),
                E::ListStart,
                E::ListEnd,
                E::TableEnd,
            ],
            Shape::Segment(1.0, 2.0),
        ),
        // A number, for a variant of named fields.
        (
            &[E::TableStart, E::Key("sphere"), E::Float(2.0), E::TableEnd],
            Shape::Circle(4.0),
        ),
    ];
    for (events, before) in cases {
        let mut shape = before.clone();
        let errors = read_into(&mut shape, events);
        assert_eq!(errors.len(), 1, "{events:?}: {errors:?}");
        assert_eq!(shape, before, "{events:?}");
    }
    // A variant whose field has no starting value: made from the value read, refused whole.
    let mut track = Track {
        aim: Aim::At(handle_at(7)),
        ..Track::default()
    };
    let at = |value| one_field("aim", &[E::TableStart, E::Key("at"), value, E::TableEnd]);
    assert_eq!(
        read_into(&mut track, &at(E::Text("bad")))[0].error,
        ReflectError::TextInvalid
    );
    assert_eq!(track.aim, Aim::At(handle_at(7)));
    let mut track = Track::default();
    assert_eq!(read_into(&mut track, &at(E::Text("3v1"))), []);
    assert_eq!(track.aim, Aim::At(handle_at(3)));
    // An optional value: refused, it stays empty.
    let mut track = Track::default();
    let errors = read_into(&mut track, &one_field("item", &[E::Int(5)]));
    assert_eq!(errors[0].error, ReflectError::TypeMismatch);
    assert_eq!(track.item, None);
    // An item of a list: refused, it is not in the list, and the next one takes its place.
    let value = [
        E::ListStart,
        E::TableStart,
        E::Key("count"),
        E::Int(1),
        E::TableEnd,
        E::Int(5),
        E::TableStart,
        E::Key("count"),
        E::Int(2),
        E::TableEnd,
        E::ListEnd,
    ];
    let mut track = Track::default();
    let errors = read_into(&mut track, &one_field("items", &value));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(track.items, [Item { count: 1 }, Item { count: 2 }]);
    Ok(())
}

#[test]
fn refinements_reach_inside_optional_values() -> Outcome {
    let mut track = Track::default();
    let errors = read_into(&mut track, &one_field("label", &[E::Text("Press start")]));
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TextInvalid, path(&[1])?)),
        "{errors:?}"
    );
    assert_eq!(track.label, None);
    assert_eq!(
        read_into(&mut track, &one_field("label", &[E::Text("menu.start")])),
        []
    );
    assert_eq!(track.label.as_deref(), Some("menu.start"));
    // By path as well.
    assert_eq!(
        check_bounds(&TRACK_FIELDS[1], &Some(String::from("Press start"))),
        Err(ReflectError::TextInvalid)
    );
    Ok(())
}

#[test]
fn bounds_reach_inside_a_composite_and_through_a_wrapper() -> Outcome {
    let whole = FieldDesc::of::<Spawn>("spawn");
    let mut spawn = crate::reader::spawn_expected();
    assert_eq!(check_bounds(&whole, &spawn), Ok(()));
    spawn.items[1].count = 9;
    spawn.count = 500;
    assert_eq!(check_bounds(&whole, &spawn), Err(ReflectError::OutOfRange));
    spawn.count = 5;
    spawn.shape = Shape::Sphere { radius: 200.0 };
    assert_eq!(check_bounds(&whole, &spawn), Err(ReflectError::OutOfRange));
    spawn.shape = Shape::Empty;
    spawn.tags.push(String::from("Upper"));
    assert_eq!(
        check_bounds(&whole, &spawn),
        Err(ReflectError::PatternMismatch)
    );
    // The range of the field that holds a wrapper joins the range inside it.
    assert_eq!(check_bounds(&TRACK_FIELDS[4], &Meters(5.0)), Ok(()));
    assert_eq!(
        check_bounds(&TRACK_FIELDS[4], &Meters(50.0)),
        Err(ReflectError::OutOfRange)
    );
    let mut track = Track::default();
    let errors = read_into(&mut track, &one_field("height", &[E::Float(50.0)]));
    assert_eq!(
        (errors[0].error, errors[0].path, errors[0].admitted),
        (
            ReflectError::OutOfRange,
            path(&[4, 0])?,
            Admitted::Range(NumericRange::Float {
                min: 0.0,
                max: 10.0
            })
        )
    );
    assert_eq!(track.height, Meters(0.0));
    assert_eq!(
        read_into(&mut track, &one_field("height", &[E::Int(5)])),
        []
    );
    assert_eq!(track.height, Meters(5.0));
    Ok(())
}

#[test]
fn names_follow_the_rule_of_the_caller() -> Outcome {
    const UNKNOWN: &str = "reflect_test_name_never_given";
    const LATER: &str = "reflect_test_name_interned_at_the_end";
    // Looked up only: a name the engine does not know is refused, and stays unknown.
    let mut kinds = Kinds::default();
    let errors = read_with(
        &mut kinds,
        &one_field("name", &[E::Text(UNKNOWN)]),
        NameRule::LookupOnly,
    );
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TextInvalid, path(&[8])?)),
        "{errors:?}"
    );
    assert_eq!((kinds.name, find_name(UNKNOWN)), (None, None));
    let known = intern("reflect_test_name_known")?;
    let errors = read_with(
        &mut kinds,
        &one_field("name", &[E::Text("reflect_test_name_known")]),
        NameRule::LookupOnly,
    );
    assert_eq!((errors.len(), kinds.name), (0, Some(known)));
    // Interned: once the whole value is read, not before.
    let mut kinds = Kinds::default();
    let mut reader = ReflectReader::new(&mut kinds, UnknownFields::Refuse, NameRule::Intern);
    assert_eq!(feed(&mut reader, &one_field("name", &[E::Text(LATER)])), []);
    assert_eq!(find_name(LATER), None);
    reader.finish()?;
    let interned = find_name(LATER).ok_or("interned at the end")?;
    assert_eq!(kinds.name, Some(interned));
    Ok(())
}

#[test]
fn one_error_per_entry() -> Outcome {
    // The fields of a tuple past its count: one error, however many, and the value stays.
    let mut shape = Shape::Empty;
    let events = [
        E::TableStart,
        E::Key("segment"),
        E::ListStart,
        E::Float(1.0),
        E::Float(2.0),
        E::Float(3.0),
        E::Float(4.0),
        E::Float(5.0),
        E::ListEnd,
        E::TableEnd,
    ];
    let errors = read_into(&mut shape, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::TooLong);
    assert_eq!(shape, Shape::Empty);
    Ok(())
}

#[test]
fn an_event_out_of_place_is_refused_and_the_reading_goes_on() -> Outcome {
    // A key without its value: refused; the rest of the table is passed over, and the
    // document ends.
    let mut spawn = Spawn::default();
    let events = [
        E::TableStart,
        E::Key("count"),
        E::Key("label"),
        E::Text("abc"),
        E::TableEnd,
    ];
    let errors = read_into(&mut spawn, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::UnexpectedEvent);
    assert_eq!((spawn.count, spawn.label.as_str()), (0, ""));
    // An end without its key's value, inside a nested table: that table ends, the outer one
    // goes on.
    let events = [
        E::TableStart,
        E::Key("items"),
        E::ListStart,
        E::TableStart,
        E::Key("count"),
        E::TableEnd,
        E::ListEnd,
        E::Key("count"),
        E::Int(4),
        E::TableEnd,
    ];
    let mut spawn = Spawn::default();
    let errors = read_into(&mut spawn, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(spawn.count, 4);
    // A refused key whose value never comes: the table that holds it resynchronizes.
    let events = [E::TableStart, E::Key("future"), E::TableEnd, E::TableStart];
    let mut spawn = Spawn::default();
    let mut reader = ReflectReader::new(&mut spawn, UnknownFields::Refuse, NameRule::Intern);
    let errors = feed(&mut reader, &events);
    assert_eq!(
        errors.iter().map(|error| error.error).collect::<Vec<_>>(),
        [
            ReflectError::NoSuchField,
            ReflectError::UnexpectedEvent,
            ReflectError::UnexpectedEvent
        ]
    );
    assert!(reader.push(E::Int(1), TextSpan::NONE).is_err());
    Ok(())
}

#[test]
fn integers_past_the_signed_ones() {
    let mut wide = 0u64;
    assert_eq!(read_into(&mut wide, &[E::Unsigned(u64::MAX)]), []);
    assert_eq!(wide, u64::MAX);
    let mut count = 0u32;
    let errors = read_into(&mut count, &[E::Unsigned(u64::MAX)]);
    assert_eq!(errors[0].error, ReflectError::OutOfRange);
    let mut float = 0.0f64;
    let errors = read_into(&mut float, &[E::Unsigned(u64::MAX)]);
    assert_eq!(errors[0].error, ReflectError::OutOfRange);
    assert_eq!(read_into(&mut float, &[E::Unsigned(1 << 53)]), []);
    assert_eq!(float, 9_007_199_254_740_992.0);
}

#[test]
fn a_hand_written_descriptor_takes_a_compiled_pattern() -> Outcome {
    // The field `word` of `Track`, written by hand, takes its pattern by `text_pattern!`.
    let mut track = Track::default();
    let errors = read_into(&mut track, &one_field("word", &[E::Text("Any word")]));
    assert_eq!(
        (errors[0].error, errors[0].path, errors[0].admitted),
        (
            ReflectError::PatternMismatch,
            path(&[14])?,
            Admitted::Pattern("^[a-z]+$")
        )
    );
    assert_eq!(track.word, "");
    assert_eq!(
        read_into(&mut track, &one_field("word", &[E::Text("word")])),
        []
    );
    assert_eq!(track.word, "word");
    assert_eq!(
        check_bounds(&TRACK_FIELDS[14], &String::from("Any word")),
        Err(ReflectError::PatternMismatch)
    );
    Ok(())
}
