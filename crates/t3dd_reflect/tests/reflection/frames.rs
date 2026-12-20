//! A value read through a frame (a world position, a tuple, a table of a variant) is written
//! only once accepted, and the frame refused puts back what it changed; the time codes are
//! checked against their format at the end of their composite, only when the document gave
//! them or their format (`004-monde-entites-et-composants` 4.1).

use core::sync::atomic::{AtomicUsize, Ordering};

use t3dd_base::{Rate, Timecode, TimecodeFormat};
use t3dd_collections::find_name;
use t3dd_math::WorldPosition;
use t3dd_reflect::{
    FieldDesc, NameRule, Reflect, ReflectError, ReflectReader, Reflected, TimecodeFormatSource,
    TypeDesc, UnknownFields, ValueEvent as E, ValueKind, ValueVisitor, visit_composite,
};

use crate::Outcome;
use crate::reader::{feed, path, read_into, the_only_refusal};
use crate::refusals::{NTSC_EVENTS, one_field, with_format};
use crate::types::{Clip, Cue, FILM, Shape, TimecodePair, Track};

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

/// The drop-frame format of NTSC video: 30000/1001, frame numbers dropped.
pub fn ntsc() -> Result<TimecodeFormat, t3dd_base::BaseError> {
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
        the_only_refusal(&errors),
        Some((ReflectError::OutOfRange, path(&[16])?)),
        "{errors:?}"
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
    let events = with_format(
        one_field(
            "marks",
            &[
                E::ListStart,
                E::Text("00:01:00;02"),
                E::Text("00:01:00;00"),
                E::ListEnd,
            ],
        ),
        "format",
        E::TableEnd,
    );
    let mut track = Track::default();
    let errors = read_into(&mut track, &events);
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TextInvalid, path(&[17, 1])?)),
        "{errors:?}"
    );
    // The time code refused is not in the list; the one that fits is.
    assert_eq!(track.marks, [MINUTE_AND_TWO]);
    // Without the `;` of the drop-frame rule, an item does not fit a format that has it.
    let events = with_format(
        one_field("marks", &[E::ListStart, E::Text("00:01:00:02"), E::ListEnd]),
        "format",
        E::TableEnd,
    );
    let mut track = Track::default();
    let errors = read_into(&mut track, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(track.marks.is_empty());
    Ok(())
}

#[test]
fn a_list_of_time_codes_keeps_its_minimum_once_they_meet_their_format() -> Outcome {
    let before = vec![MINUTE_AND_TWO; 3];
    // Two items given, one of which does not fit the format given after them: the list would
    // hold one item, below its minimum of two. It is refused whole, and keeps its value.
    let events = with_format(
        one_field(
            "marks",
            &[
                E::ListStart,
                E::Text("00:01:00;02"),
                E::Text("00:01:00;00"),
                E::ListEnd,
            ],
        ),
        "format",
        E::TableEnd,
    );
    let mut clip = Clip {
        marks: before.clone(),
        ..Clip::default()
    };
    let errors = read_into(&mut clip, &events);
    let refusals: Vec<_> = errors
        .iter()
        .map(|error| (error.error, error.path))
        .collect();
    assert_eq!(
        refusals,
        [
            (ReflectError::TextInvalid, path(&[1, 1])?),
            (ReflectError::TooShort, path(&[1])?),
        ],
        "{errors:?}"
    );
    assert_eq!(clip.marks, before);
    // Both fit: the list takes them.
    let events = with_format(
        one_field(
            "marks",
            &[
                E::ListStart,
                E::Text("00:01:00;02"),
                E::Text("00:01:00;03"),
                E::ListEnd,
            ],
        ),
        "format",
        E::TableEnd,
    );
    let mut clip = Clip::default();
    assert_eq!(read_into(&mut clip, &events), []);
    assert_eq!(clip.marks.len(), 2);
    Ok(())
}

#[test]
fn an_optional_list_of_time_codes_filled_then_refused_stays_empty() -> Outcome {
    let cases: [(&[E<'_>], &[ReflectError]); 2] = [
        // Too short as given: refused at its end, once.
        (
            &[E::ListStart, E::Text("00:01:00;02"), E::ListEnd],
            &[ReflectError::TooShort],
        ),
        // Too short once its time codes meet their format.
        (
            &[
                E::ListStart,
                E::Text("00:01:00;02"),
                E::Text("00:01:00;00"),
                E::ListEnd,
            ],
            &[ReflectError::TextInvalid, ReflectError::TooShort],
        ),
    ];
    for (list, expected) in cases {
        let events = with_format(one_field("cues", list), "format", E::TableEnd);
        let mut clip = Clip::default();
        let errors = read_into(&mut clip, &events);
        let refused: Vec<_> = errors.iter().map(|error| error.error).collect();
        assert_eq!(refused, expected, "{errors:?}");
        assert_eq!(clip.cues, None);
    }
    // A pair of time codes, short of its count, in an optional value it filled: emptied
    // again, with one error, its time code held gone with it.
    let pair = [E::ListStart, E::Text("00:01:00;02"), E::ListEnd];
    let events = with_format(one_field("pair", &pair), "format", E::TableEnd);
    let mut clip = Clip::default();
    let errors = read_into(&mut clip, &events);
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TooShort, path(&[3])?)),
        "{errors:?}"
    );
    assert_eq!(clip.pair, None);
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
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TextInvalid, path(&[2])?)),
        "{errors:?}"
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

/// A format, a time code that takes it, and a number: a value that counts the steps taken
/// into it, so that a test sees what a reading touches.
struct Clocked {
    steps: AtomicUsize,
    gain: f32,
    format: TimecodeFormat,
    cue: Timecode,
}

const CLOCKED_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<f32>("gain"),
    FieldDesc::of::<TimecodeFormat>("format"),
    FieldDesc::of::<Timecode>("cue").with_value_kind(ValueKind::Timecode {
        format: TimecodeFormatSource::Field("format"),
    }),
];

impl Reflected for Clocked {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.clocked",
        1,
        CLOCKED_FIELDS,
        None,
    );
}

impl Reflect for Clocked {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        self.steps.fetch_add(1, Ordering::Relaxed);
        match index {
            0 => Some(&self.gain),
            1 => Some(&self.format),
            2 => Some(&self.cue),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        self.steps.fetch_add(1, Ordering::Relaxed);
        match index {
            0 => Some(&mut self.gain),
            1 => Some(&mut self.format),
            2 => Some(&mut self.cue),
            _ => None,
        }
    }

    fn set_from(&mut self, _other: &dyn Reflect) -> Result<(), ReflectError> {
        Err(ReflectError::TypeMismatch)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

#[test]
fn a_document_that_touches_no_time_code_checks_none() -> Outcome {
    // A value whose time code does not fit its format, as a tool may leave it: a document
    // that gives neither the time code nor its format is not refused for it, and its time
    // code and format are not even read: one step, the one that writes `gain`.
    let mut clocked = Clocked {
        steps: AtomicUsize::new(0),
        gain: 0.0,
        format: ntsc()?,
        cue: MINUTE,
    };
    let mut reader = ReflectReader::new(&mut clocked, UnknownFields::Refuse, NameRule::Intern);
    assert_eq!(feed(&mut reader, &one_field("gain", &[E::Float(0.5)])), []);
    reader.finish()?;
    assert_eq!((clocked.steps.into_inner(), clocked.gain), (1, 0.5));
    Ok(())
}

#[test]
fn a_time_code_given_but_refused_keeps_its_format_checked() -> Outcome {
    // The time code in place fits 24 images per second, not NTSC; the one given is refused
    // (no `;` under NTSC, or not a time code): the time code stays, so the format is refused.
    for cue in ["00:01:00:00", "not a time code"] {
        let events = ntsc_then(&[E::Key("cue"), E::Text(cue)]);
        let mut track = Track {
            cue: Some(MINUTE),
            ..Track::default()
        };
        let errors = read_into(&mut track, &events);
        let format = path(&[2])?;
        assert!(
            errors
                .iter()
                .any(|error| error.error == ReflectError::TextInvalid && error.path == format),
            "{cue}: {errors:?}"
        );
        assert_eq!((track.format, track.cue), (FILM, Some(MINUTE)), "{cue}");
    }
    Ok(())
}

#[test]
fn a_format_refused_or_given_again_checks_nothing() -> Outcome {
    // A value whose time code does not fit its format: a format refused, or given again the
    // same, changes nothing, and refuses nothing more.
    let mut track = Track {
        format: ntsc()?,
        cue: Some(MINUTE),
        ..Track::default()
    };
    let errors = read_into(&mut track, &one_field("format", &[E::Int(42)]));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::TypeMismatch);
    assert_eq!(
        read_into(&mut track, &one_field("format", &NTSC_EVENTS)),
        []
    );
    assert_eq!((track.format, track.cue), (ntsc()?, Some(MINUTE)));
    Ok(())
}

#[test]
fn a_composite_closed_out_of_place_still_writes_its_time_codes() -> Outcome {
    // The list of time codes, emptied when it opened, gets the one that fits, though its
    // composite ends on a stray end of list.
    let events = with_format(
        one_field("marks", &[E::ListStart, E::Text("00:01:00;02"), E::ListEnd]),
        "format",
        E::ListEnd,
    );
    let mut track = Track {
        marks: vec![MINUTE],
        ..Track::default()
    };
    let errors = read_into(&mut track, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::UnexpectedEvent);
    assert_eq!(
        (track.format, track.marks.as_slice()),
        (ntsc()?, &[MINUTE_AND_TWO][..])
    );
    Ok(())
}

#[test]
fn the_names_inside_a_value_put_back_go_with_it() -> Outcome {
    // An empty optional composite filled for a table that ends out of place: emptied again,
    // and the name it held is neither interned nor written at the end.
    const NAME: &str = "reflect_test_name_of_a_value_put_back";
    let events = one_field(
        "badge",
        &[
            E::TableStart,
            E::Key("name"),
            E::Text(NAME),
            E::Int(3),
            E::TableEnd,
        ],
    );
    let mut track = Track::default();
    let errors = read_into(&mut track, &events);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::UnexpectedEvent);
    assert_eq!(track.badge, None);
    assert_eq!(find_name(NAME), None);
    Ok(())
}

/// The events of a table that gives the format of NTSC, then the events `fields`.
fn ntsc_then<'e>(fields: &[E<'e>]) -> Vec<E<'e>> {
    let mut events = one_field("format", &NTSC_EVENTS);
    events.pop();
    events.extend_from_slice(fields);
    events.push(E::TableEnd);
    events
}

/// The events of a table that gives the format of NTSC and the two time codes of `stamps`.
fn ntsc_and_stamps<'e>(first: &'e str, second: &'e str) -> Vec<E<'e>> {
    ntsc_then(&[
        E::Key("stamps"),
        E::ListStart,
        E::Text(first),
        E::Text(second),
        E::ListEnd,
    ])
}

#[test]
fn each_position_of_an_array_of_time_codes_fits_the_new_format() -> Outcome {
    // The first given fits NTSC, the second does not and the one in place at its position
    // does not either: the format is refused, put back, and the time codes taken under it.
    let mut track = Track {
        stamps: TimecodePair([MINUTE, MINUTE]),
        ..Track::default()
    };
    let errors = read_into(&mut track, &ntsc_and_stamps("00:01:00;02", "00:01:00:00"));
    // Two refusals: the format first, then the time code that does not fit it.
    assert_eq!(
        (errors[0].error, errors[0].path),
        (ReflectError::TextInvalid, path(&[2])?)
    );
    assert_eq!(track.format, FILM);
    assert_eq!(track.stamps, TimecodePair([MINUTE, MINUTE]));
    // The inverse: the first given does not fit, so the array stays whole as it was, and the
    // second in place does not fit either: the format is refused.
    let before = TimecodePair([MINUTE_AND_TWO, MINUTE]);
    let mut track = Track {
        stamps: before,
        ..Track::default()
    };
    let errors = read_into(&mut track, &ntsc_and_stamps("00:01:00:00", "00:01:00;02"));
    assert_eq!(
        (errors[0].error, errors[0].path),
        (ReflectError::TextInvalid, path(&[2])?)
    );
    assert_eq!((track.format, track.stamps), (FILM, before));
    // Both in place fit: the format is taken, the first given refused, and the array, which
    // the second would have changed, stays whole as it was.
    let mut track = Track {
        stamps: TimecodePair([MINUTE_AND_TWO; 2]),
        ..Track::default()
    };
    let errors = read_into(&mut track, &ntsc_and_stamps("00:01:00:00", "00:01:00;03"));
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TextInvalid, path(&[20, 0])?)),
        "{errors:?}"
    );
    assert_eq!(track.format, ntsc()?);
    assert_eq!(track.stamps, TimecodePair([MINUTE_AND_TWO, MINUTE_AND_TWO]));
    Ok(())
}

#[test]
fn a_composite_closed_out_of_place_gives_its_other_errors_after() -> Outcome {
    // The stray end of list is refused first; the time code that does not fit its format,
    // checked as the composite ends, follows.
    let events = with_format(
        one_field("marks", &[E::ListStart, E::Text("00:01:00:00"), E::ListEnd]),
        "format",
        E::ListEnd,
    );
    let mut track = Track::default();
    let errors = read_into(&mut track, &events);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::UnexpectedEvent);
    assert_eq!(
        (errors[1].error, errors[1].path),
        (ReflectError::TextInvalid, path(&[17, 0])?)
    );
    assert!(track.marks.is_empty());
    Ok(())
}

#[test]
fn an_array_with_a_refused_item_stays_whole_as_it_was() -> Outcome {
    // One refused item, before or after those accepted: one error, and nothing changed.
    let ends = [E::ListStart, E::Int(7), E::Int(300), E::ListEnd];
    let starts = [E::ListStart, E::Int(300), E::Int(7), E::ListEnd];
    for (events, refused) in [(ends, 1), (starts, 0)] {
        let mut array = [1u8, 2];
        let errors = read_into(&mut array, &events);
        assert_eq!(
            the_only_refusal(&errors),
            Some((ReflectError::OutOfRange, path(&[refused])?)),
            "{errors:?}"
        );
        assert_eq!(array, [1, 2]);
        // An empty optional value it filled: empty again.
        let mut optional: Option<[u8; 2]> = None;
        assert_eq!(read_into(&mut optional, &events).len(), 1);
        assert_eq!(optional, None);
        // Inside another array, accepted but for it: at any depth, the whole stays.
        let mut deep = [[1u8, 2], [3, 4]];
        let within = [
            &[E::ListStart, E::ListStart, E::Int(5), E::Int(6), E::ListEnd][..],
            &events,
            &[E::ListEnd],
        ]
        .concat();
        assert_eq!(read_into(&mut deep, &within).len(), 1);
        assert_eq!(deep, [[1, 2], [3, 4]]);
    }
    // A variant refused, by its name or by what it holds, refuses the item it is.
    let before = [Shape::Circle(1.0), Shape::Empty];
    let by_name = [E::TableStart, E::Key("cone"), E::Float(1.0), E::TableEnd];
    let by_value = [E::TableStart, E::Key("circle"), E::Text("x"), E::TableEnd];
    for refused in [&by_name, &by_value] {
        let mut shapes = before.clone();
        let events = [
            &[E::ListStart, E::Text("empty")][..],
            refused,
            &[E::ListEnd],
        ]
        .concat();
        assert_eq!(read_into(&mut shapes, &events).len(), 1);
        assert_eq!(shapes, before);
    }
    // Every item accepted: taken.
    let mut array = [1u8, 2];
    let events = [E::ListStart, E::Int(7), E::Int(8), E::ListEnd];
    assert_eq!(read_into(&mut array, &events), []);
    assert_eq!(array, [7, 8]);
    Ok(())
}

#[test]
fn an_optional_pair_with_a_time_code_that_does_not_fit_stays_empty() -> Outcome {
    let pair = |second| {
        let pair = [
            E::ListStart,
            E::Text("00:01:00;02"),
            E::Text(second),
            E::ListEnd,
        ];
        with_format(one_field("pair", &pair), "format", E::TableEnd)
    };
    let mut clip = Clip::default();
    let errors = read_into(&mut clip, &pair("00:01:00;00"));
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TextInvalid, path(&[3, 1])?)),
        "{errors:?}"
    );
    assert_eq!((clip.format, clip.pair), (ntsc()?, None));
    // Both fit: taken.
    assert_eq!(read_into(&mut clip, &pair("00:01:00;02")), []);
    assert_eq!(clip.pair, Some(TimecodePair([MINUTE_AND_TWO; 2])));
    Ok(())
}

#[test]
fn a_list_put_back_must_fit_the_new_format() -> Outcome {
    // Too short under the new format, the list would come back with a time code that format
    // skips: the format is refused, then the list under the former one.
    let before = vec![MINUTE, MINUTE_AND_TWO];
    let mut clip = Clip {
        marks: before.clone(),
        ..Clip::default()
    };
    let marks = [
        E::ListStart,
        E::Text("00:01:00;02"),
        E::Text("00:01:00;00"),
        E::ListEnd,
    ];
    let events = with_format(one_field("marks", &marks), "format", E::TableEnd);
    let errors = read_into(&mut clip, &events);
    assert_eq!(
        (errors[0].error, errors[0].path),
        (ReflectError::TextInvalid, path(&[0])?),
        "{errors:?}"
    );
    assert_eq!((clip.format, clip.marks), (FILM, before));
    Ok(())
}

#[test]
fn an_optional_value_filled_for_a_refused_variant_is_emptied_again() {
    // Refused by its name, by its value at once, or at the end of its list: the enumeration is
    // refused, and the optional value made for it stays empty.
    let short = [E::ListStart, E::Float(1.0), E::ListEnd];
    let refused: [(&str, &[E<'_>]); 3] = [
        ("cone", &[E::Float(1.0)]),
        ("circle", &[E::Text("x")]),
        ("segment", &short),
    ];
    for (variant, value) in refused {
        let mut shape: Option<Shape> = None;
        let errors = read_into(&mut shape, &one_field(variant, value));
        assert_eq!(errors.len(), 1, "{variant}: {errors:?}");
        assert_eq!(shape, None, "{variant}");
        // Full before: the value it had.
        let mut shape = Some(Shape::Circle(4.0));
        assert_eq!(read_into(&mut shape, &one_field(variant, value)).len(), 1);
        assert_eq!(shape, Some(Shape::Circle(4.0)), "{variant}");
    }
}

#[test]
fn a_document_that_stops_ends_what_it_left_open() -> Outcome {
    // The document stops after an item of a list, its composite still open: the time codes
    // given meet the format given, as at the end of their composite.
    let marks = [
        E::ListStart,
        E::Text("00:01:00;02"),
        E::Text("00:01:00;00"),
        E::ListEnd,
    ];
    let mut events = ntsc_then(&[&[E::Key("marks")][..], &marks].concat());
    for stop in [events.len() - 1, events.len() - 2] {
        events.truncate(stop);
        let mut track = Track {
            marks: vec![MINUTE_AND_TWO; 3],
            ..Track::default()
        };
        let errors = read_into(&mut track, &events);
        assert_eq!(errors[0].error, ReflectError::UnexpectedEvent, "{errors:?}");
        assert_eq!(
            (track.format, &track.marks[..]),
            (ntsc()?, &[MINUTE_AND_TWO][..])
        );
        // Of at least two, the list is refused whole: closed, it would keep one; open, it has
        // no end.
        let mut clip = Clip {
            marks: vec![MINUTE_AND_TWO; 3],
            ..Clip::default()
        };
        read_into(&mut clip, &events);
        assert_eq!(clip.marks, [MINUTE_AND_TWO; 3]);
    }
    // An array left open comes back whole, and the item under way leaves its list.
    let mut array = [1u8, 2];
    assert_eq!(read_into(&mut array, &[E::ListStart, E::Int(7)]).len(), 1);
    assert_eq!(array, [1, 2]);
    let mut pairs: Vec<[u8; 2]> = Vec::new();
    let open = [E::ListStart, E::ListStart, E::Int(1), E::Int(2), E::ListEnd];
    read_into(&mut pairs, &[&open[..], &open[1..3]].concat());
    assert_eq!(pairs, [[1, 2]]);
    Ok(())
}

#[test]
fn a_tuple_too_short_gives_the_error_of_its_time_code_too() -> Outcome {
    // Its time code does not fit the format in place, and its format is missing.
    let events = [E::ListStart, E::Text("00:01:00;02"), E::ListEnd];
    let errors = read_into(&mut crate::types::Cue::default(), &events);
    let refused: Vec<_> = errors
        .iter()
        .map(|error| (error.error, error.path))
        .collect();
    assert_eq!(
        refused,
        [
            (ReflectError::TooShort, path(&[])?),
            (ReflectError::TextInvalid, path(&[0])?),
        ]
    );
    Ok(())
}

#[test]
fn a_tuple_too_short_stays_as_it_was() {
    let short = [E::ListStart, E::Float(9.0), E::ListEnd];
    // The fields of the variant already there, alone, in an optional value and in an array.
    let before = Shape::Segment(1.0, 2.0);
    let given = one_field("segment", &short);
    let mut shape = before.clone();
    let errors = read_into(&mut shape, &given);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::TooShort);
    assert_eq!(shape, before);
    let mut optional = Some(before.clone());
    assert_eq!(read_into(&mut optional, &given).len(), 1);
    assert_eq!(optional.as_ref(), Some(&before));
    let mut array = [before.clone(), before.clone()];
    let events = [&[E::ListStart], &given[..], &given, &[E::ListEnd]].concat();
    assert_eq!(read_into(&mut array, &events).len(), 2);
    assert_eq!(array, [before.clone(), before.clone()]);
    // A list makes its items anew: the refused one leaves it.
    let mut list = vec![before.clone()];
    assert_eq!(read_into(&mut list, &events).len(), 2);
    assert_eq!(list, []);
    // Left open by a document that stops, or closed by an event out of its place.
    for end in [&given[..3], &[&given[..4], &[E::TableEnd; 2]].concat()] {
        let mut shape = before.clone();
        assert!(!read_into(&mut shape, end).is_empty());
        assert_eq!(shape, before);
    }
    // Whole, it is taken.
    let whole = [E::ListStart, E::Float(9.0), E::Float(8.0), E::ListEnd];
    assert!(read_into(&mut shape, &one_field("segment", &whole)).is_empty());
    assert_eq!(shape, Shape::Segment(9.0, 8.0));
}

#[test]
fn a_tuple_too_long_stays_as_it_was() {
    let long = [
        E::ListStart,
        E::Float(9.0),
        E::Float(8.0),
        E::Float(7.0),
        E::ListEnd,
    ];
    let given = one_field("segment", &long);
    let before = Shape::Segment(1.0, 2.0);
    let mut shape = before.clone();
    let errors = read_into(&mut shape, &given);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::TooLong);
    assert_eq!(shape, before);
    let mut optional = Some(before.clone());
    assert_eq!(read_into(&mut optional, &given).len(), 1);
    assert_eq!(optional, Some(before.clone()));
    optional = None;
    assert_eq!(read_into(&mut optional, &given).len(), 1);
    assert_eq!(optional, None);
    let events = [&[E::ListStart], &given[..], &given, &[E::ListEnd]].concat();
    let mut array = [before.clone(), before.clone()];
    assert_eq!(read_into(&mut array, &events).len(), 2);
    assert_eq!(array, [before.clone(), before]);
    let mut list: Vec<Shape> = Vec::new();
    assert_eq!(read_into(&mut list, &events).len(), 2);
    assert_eq!(list, []);
}

#[test]
fn an_enumeration_of_two_keys_stays_as_it_was() {
    let circle = [E::Key("circle"), E::Float(9.0)];
    let segment = [
        E::Key("segment"),
        E::ListStart,
        E::Float(9.0),
        E::Float(8.0),
        E::ListEnd,
    ];
    let sphere = [
        E::Key("sphere"),
        E::TableStart,
        E::Key("radius"),
        E::Float(9.0),
        E::TableEnd,
    ];
    let unknown = [E::Key("x"), E::Int(2)];
    let table = |first: &[E<'static>], second: &[E<'static>]| {
        [&[E::TableStart], first, second, &[E::TableEnd]].concat()
    };
    let places = [
        Shape::Empty,
        Shape::Circle(1.0),
        Shape::Segment(1.0, 2.0),
        Shape::Sphere { radius: 1.0 },
    ];
    for variant in [&circle[..], &segment, &sphere] {
        for second in [&unknown[..], variant, &circle] {
            for given in [table(variant, second), table(second, variant)] {
                for before in &places {
                    let mut shape = before.clone();
                    let errors = read_into(&mut shape, &given);
                    assert!(!errors.is_empty());
                    assert_eq!(&shape, before, "{given:?}: {errors:?}");
                    let mut optional = Some(before.clone());
                    read_into(&mut optional, &given);
                    assert_eq!(optional.as_ref(), Some(before), "{given:?}");
                }
                let mut empty: Option<Shape> = None;
                read_into(&mut empty, &given);
                assert_eq!(empty, None, "{given:?}");
                // The item refused leaves its list, the next one stays.
                let next = table(&circle, &[]);
                let events = [&[E::ListStart], &given[..], &next, &[E::ListEnd]].concat();
                let mut list: Vec<Shape> = Vec::new();
                read_into(&mut list, &events);
                assert_eq!(list, [Shape::Circle(9.0)], "{given:?}");
            }
        }
    }
}

#[test]
fn a_tuple_put_back_takes_its_time_codes_and_formats_with_it() -> Outcome {
    let code = [E::ListStart, E::Text("00:01:00;02")];
    let whole = [&code[..], &NTSC_EVENTS, &[E::ListEnd]].concat();
    let long = [&code[..], &NTSC_EVENTS, &[E::Int(1), E::ListEnd]].concat();
    let cue = Cue(MINUTE_AND_TWO, ntsc()?);
    let pair = |first: &[E<'static>], second: &[E<'static>]| {
        [&[E::ListStart], first, second, &[E::ListEnd]].concat()
    };
    // Alone, and in an array, put back whole with the cue already accepted.
    let mut alone = Cue::default();
    assert_eq!(read_into(&mut alone, &long).len(), 1);
    assert_eq!(alone, Cue::default());
    let mut array = [Cue::default(), Cue::default()];
    for given in [pair(&whole, &long), pair(&long, &whole)] {
        assert_eq!(read_into(&mut array, &given).len(), 1);
        assert_eq!(array, [Cue::default(), Cue::default()]);
        // A list keeps the other one, its time code written in its own place.
        let mut list: Vec<Cue> = Vec::new();
        assert_eq!(read_into(&mut list, &given).len(), 1);
        assert_eq!(list, core::slice::from_ref(&cue));
    }
    assert!(read_into(&mut array, &pair(&whole, &whole)).is_empty());
    assert_eq!(array, [cue.clone(), cue]);
    Ok(())
}
