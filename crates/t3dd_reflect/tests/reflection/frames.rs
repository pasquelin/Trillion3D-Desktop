//! A value read through a frame (a world position, a tuple, a table of a variant) is written
//! only once accepted, and the frame refused puts back what it changed; the time codes are
//! checked against their format at the end of their composite, only when the document gave
//! them or their format (docs/design/ecs.md, amendment 4).

use t3dd_base::{Rate, Timecode, TimecodeFormat};
use t3dd_math::WorldPosition;
use t3dd_reflect::{
    NameRule, ReflectError, ReflectReader, UnknownFields, ValueEvent as E, check_bounds,
    pattern_is_supported,
};

use crate::Outcome;
use crate::reader::{feed, path, read_into};
use crate::refusals::{NTSC_EVENTS, one_field};
use crate::types::{FILM, Shape, TRACK_FIELDS, Track};

/// A time code at 24 images per second that the drop-frame rule of NTSC skips.
const MINUTE: Timecode = Timecode {
    hours: 0,
    minutes: 1,
    seconds: 0,
    frames: 0,
};

/// The image after it, in both formats.
const MINUTE_AND_TWO: Timecode = Timecode {
    hours: 0,
    minutes: 1,
    seconds: 0,
    frames: 2,
};

fn ntsc() -> Result<TimecodeFormat, t3dd_base::BaseError> {
    Ok(TimecodeFormat {
        rate: Rate::new(30_000, 1001)?,
        drop_frame: true,
    })
}

/// The events of a world position.
fn position<'e>(coordinates: [E<'e>; 3]) -> [E<'e>; 5] {
    let [x, y, z] = coordinates;
    [E::ListStart, x, y, z, E::ListEnd]
}

#[test]
fn a_position_of_a_list_is_added_once_accepted() -> Outcome {
    let mut value = vec![E::ListStart];
    value.extend(position([E::Float(1.0), E::Float(2.0), E::Float(3.0)]));
    value.extend(position([E::Float(1.0), E::Text("x"), E::Float(3.0)]));
    value.extend(position([E::Float(4.0), E::Float(5.0), E::Float(6.0)]));
    value.push(E::ListEnd);
    let mut track = Track::default();
    let errors = read_into(&mut track, &one_field("places", &value));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::TypeMismatch);
    assert_eq!(
        track.places,
        [
            WorldPosition::from_array([1.0, 2.0, 3.0]),
            WorldPosition::from_array([4.0, 5.0, 6.0])
        ]
    );
    Ok(())
}

#[test]
fn a_frame_refused_puts_back_what_it_changed() -> Outcome {
    // An empty optional position: refused at its second coordinate, it stays empty.
    let mut track = Track::default();
    let value = position([E::Float(0.0), E::Float(f64::NAN), E::Float(0.0)]);
    let errors = read_into(&mut track, &one_field("spot", &value));
    assert_eq!(
        (errors[0].error, errors[0].path),
        (ReflectError::OutOfRange, path(&[16])?)
    );
    assert_eq!(track.spot, None);
    let value = position([E::Float(0.0), E::Float(1.0), E::Float(0.0)]);
    assert_eq!(read_into(&mut track, &one_field("spot", &value)), []);
    assert_eq!(track.spot, Some(WorldPosition::from_array([0.0, 1.0, 0.0])));
    // A tuple of a variant too short: the variant before comes back, with its data.
    let mut shape = Shape::Circle(4.0);
    let events = [
        E::TableStart,
        E::Key("segment"),
        E::ListStart,
        E::Float(1.0),
        E::ListEnd,
        E::TableEnd,
    ];
    let errors = read_into(&mut shape, &events);
    assert_eq!(errors[0].error, ReflectError::TooShort);
    assert_eq!(shape, Shape::Circle(4.0));
    // An event out of place inside the table of a new variant: the same.
    let mut shape = Shape::Circle(4.0);
    let events = [
        E::TableStart,
        E::Key("sphere"),
        E::TableStart,
        E::Int(3),
        E::TableEnd,
        E::TableEnd,
    ];
    let errors = read_into(&mut shape, &events);
    assert_eq!(errors[0].error, ReflectError::UnexpectedEvent);
    assert_eq!(shape, Shape::Circle(4.0));
    Ok(())
}

#[test]
fn the_time_codes_of_a_list_wait_for_their_format() -> Outcome {
    let mut events = one_field(
        "marks",
        &[
            E::ListStart,
            E::Text("00:01:00;02"),
            E::Text("00:01:00;00"),
            E::ListEnd,
        ],
    );
    events.pop();
    events.push(E::Key("format"));
    events.extend_from_slice(&NTSC_EVENTS);
    events.push(E::TableEnd);
    let mut track = Track::default();
    let errors = read_into(&mut track, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(
        (errors[0].error, errors[0].path),
        (ReflectError::TextInvalid, path(&[17, 1])?)
    );
    // The time code refused is not in the list; the one that fits is.
    assert_eq!(track.marks, [MINUTE_AND_TWO]);
    // Without the `;` of the drop-frame rule, an item does not fit a format that has it.
    let mut events = one_field("marks", &[E::ListStart, E::Text("00:01:00:02"), E::ListEnd]);
    events.pop();
    events.push(E::Key("format"));
    events.extend_from_slice(&NTSC_EVENTS);
    events.push(E::TableEnd);
    let mut track = Track::default();
    let errors = read_into(&mut track, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(track.marks.is_empty());
    Ok(())
}

#[test]
fn a_format_that_no_longer_fits_its_time_code_is_refused() -> Outcome {
    // The time code in place fits 24 images per second, not the drop-frame rule of NTSC: the
    // format given is refused, and keeps the value it had.
    let mut track = Track {
        cue: Some(MINUTE),
        ..Track::default()
    };
    let errors = read_into(&mut track, &one_field("format", &NTSC_EVENTS));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(
        (errors[0].error, errors[0].path),
        (ReflectError::TextInvalid, path(&[2])?)
    );
    assert_eq!((track.format, track.cue), (FILM, Some(MINUTE)));
    // A time code that fits the new format: the format is taken.
    let mut track = Track {
        cue: Some(MINUTE_AND_TWO),
        ..Track::default()
    };
    assert_eq!(
        read_into(&mut track, &one_field("format", &NTSC_EVENTS)),
        []
    );
    assert_eq!(track.format, ntsc()?);
    Ok(())
}

#[test]
fn a_document_that_touches_no_time_code_checks_none() -> Outcome {
    // A value whose time code does not fit its format, as a tool may leave it: a document
    // that gives neither the time code nor its format is not refused for it.
    let mut track = Track {
        format: ntsc()?,
        cue: Some(MINUTE),
        ..Track::default()
    };
    let mut reader = ReflectReader::new(&mut track, UnknownFields::Refuse, NameRule::Intern);
    assert_eq!(feed(&mut reader, &one_field("gain", &[E::Float(0.05)])), []);
    reader.finish()?;
    assert_eq!(track.cue, Some(MINUTE));
    Ok(())
}

#[test]
fn a_pattern_too_big_says_so() -> Outcome {
    let huge = "a{300}";
    assert!(pattern_is_supported(huge).is_err());
    let field = TRACK_FIELDS[14].with_pattern(huge);
    assert_eq!(
        check_bounds(&field, &String::from("a")),
        Err(ReflectError::PatternTooComplex)
    );
    Ok(())
}
