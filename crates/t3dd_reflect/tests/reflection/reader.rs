//! The value reader, fed by events: every shape, strict kinds, bounds, aliases, unknown
//! fields, errors with their path, what the field admits and their span, and a reading that
//! goes on after an error.

use t3dd_base::{FieldPath, RawHandle};
use t3dd_math::{Vec3, WorldPosition};
use t3dd_reflect::{
    Admitted, LengthRange, NameRule, NumericRange, ReadError, ReflectError, ReflectReader,
    Reflected, TextSpan, UnknownFields, UnknownSink, ValueEvent as E, ValueKind,
};

use crate::Outcome;
use crate::refusals::one_field;
use crate::types::{Handles, Item, Meters, Node, Shape, Spawn, Track};

/// The bytes between two events in the made-up text of these tests.
const SPAN_STEP: usize = 10;
/// The width of each event.
const SPAN_WIDTH: usize = 4;

/// The span of the event at `at`.
pub fn span_of(at: usize) -> TextSpan {
    TextSpan {
        start: at * SPAN_STEP,
        end: at * SPAN_STEP + SPAN_WIDTH,
    }
}

/// Pushes `events`, each at its span; the errors met, those an event brings after its first
/// included.
pub fn feed(reader: &mut ReflectReader<'_>, events: &[E<'_>]) -> Vec<ReadError> {
    let mut errors = Vec::new();
    for (at, event) in events.iter().enumerate() {
        reader.push_keeping_errors(*event, span_of(at), &mut |error| errors.push(error));
    }
    errors
}

/// Reads `events` into `target`, unknown fields refused, names interned at the end; every
/// error, the end included.
pub fn read_into(target: &mut dyn t3dd_reflect::Reflect, events: &[E<'_>]) -> Vec<ReadError> {
    read_with(target, events, NameRule::Intern)
}

/// Reads `events` into `target` under the rule of names `names`.
pub fn read_with(
    target: &mut dyn t3dd_reflect::Reflect,
    events: &[E<'_>],
    names: NameRule,
) -> Vec<ReadError> {
    let mut reader = ReflectReader::new(target, UnknownFields::Refuse, names);
    let mut errors = feed(&mut reader, events);
    if let Err(error) = reader.finish() {
        errors.push(error);
    }
    errors
}

/// The path of these ranks.
pub fn path(ranks: &[u32]) -> Result<FieldPath, t3dd_base::FieldPathFull> {
    let mut path = FieldPath::EMPTY;
    for rank in ranks {
        path.push(*rank)?;
    }
    Ok(path)
}

/// The error and the path of the refusal of `errors` when it holds exactly one; `None` otherwise.
pub fn the_only_refusal(errors: &[ReadError]) -> Option<(ReflectError, FieldPath)> {
    match errors {
        [only] => Some((only.error, only.path)),
        _ => None,
    }
}

/// The events of a full `Spawn`.
pub fn spawn_events() -> Vec<E<'static>> {
    vec![
        E::TableStart,
        E::Key("count"),
        E::Int(5),
        E::Key("label"),
        E::Text("abc"),
        E::Key("speed"),
        E::Float(2.5),
        E::Key("enabled"),
        E::Bool(true),
        E::Key("tags"),
        E::ListStart,
        E::Text("a"),
        E::Text("b"),
        E::ListEnd,
        E::Key("lift"),
        E::Float(1.5),
        E::Key("shape"),
        E::TableStart,
        E::Key("sphere"),
        E::TableStart,
        E::Key("radius"),
        E::Float(2.0),
        E::TableEnd,
        E::TableEnd,
        E::Key("scale"),
        E::ListStart,
        E::Float(1.0),
        E::Float(2.0),
        E::Float(3.0),
        E::ListEnd,
        E::Key("origin"),
        E::ListStart,
        E::Float(1.5),
        E::Float(-2.0),
        E::Float(3.25),
        E::ListEnd,
        E::Key("height"),
        E::Float(7.5),
        E::Key("corners"),
        E::ListStart,
        E::Int(1),
        E::Int(2),
        E::ListEnd,
        E::Key("items"),
        E::ListStart,
        E::TableStart,
        E::Key("count"),
        E::Int(1),
        E::TableEnd,
        E::TableStart,
        E::Key("count"),
        E::Int(2),
        E::TableEnd,
        E::ListEnd,
        E::TableEnd,
    ]
}

/// The `Spawn` its events give.
pub fn spawn_expected() -> Spawn {
    Spawn {
        count: 5,
        label: String::from("abc"),
        speed: 2.5,
        enabled: true,
        tags: vec![String::from("a"), String::from("b")],
        lift: Some(1.5),
        shape: Shape::Sphere { radius: 2.0 },
        scale: Vec3::new(1.0, 2.0, 3.0),
        origin: WorldPosition::from_array([1.5, -2.0, 3.25]),
        height: Meters(7.5),
        corners: [1, 2],
        items: vec![Item { count: 1 }, Item { count: 2 }],
        locked: 0,
    }
}

#[test]
fn reads_every_shape_of_field() {
    let mut spawn = Spawn::default();
    assert_eq!(read_into(&mut spawn, &spawn_events()), []);
    assert_eq!(spawn, spawn_expected());
}

#[test]
fn absent_fields_keep_their_value() {
    let mut spawn = Spawn {
        label: String::from("keep"),
        tags: vec![String::from("old")],
        ..Spawn::default()
    };
    let events = [E::TableStart, E::Key("count"), E::Int(9), E::TableEnd];
    assert_eq!(read_into(&mut spawn, &events), []);
    assert_eq!(spawn.count, 9);
    assert_eq!(spawn.label, "keep");
    assert_eq!(spawn.tags, ["old"]);
}

#[test]
fn aliases_are_read_when_the_name_is_unknown() {
    let mut spawn = Spawn::default();
    let events = [
        E::TableStart,
        E::Key("amount"),
        E::Int(7),
        E::Key("shape"),
        E::TableStart,
        E::Key("ball"),
        E::TableStart,
        E::Key("radius"),
        E::Float(4.0),
        E::TableEnd,
        E::TableEnd,
        E::TableEnd,
    ];
    assert_eq!(read_into(&mut spawn, &events), []);
    assert_eq!(spawn.count, 7);
    assert_eq!(spawn.shape, Shape::Sphere { radius: 4.0 });
    let mut shape = Shape::Circle(1.0);
    assert_eq!(read_into(&mut shape, &[E::Text("nothing")]), []);
    assert_eq!(shape, Shape::Empty);
}

#[test]
fn kinds_are_strict() -> Outcome {
    let cases: [(E<'_>, ValueKind); 4] = [
        (E::Text("5"), u32::VALUE_KIND),
        (E::Float(5.0), u32::VALUE_KIND),
        (E::Text("On"), bool::VALUE_KIND),
        (E::Int(1), bool::VALUE_KIND),
    ];
    for (rank, (event, kind)) in [0usize, 0, 3, 3].into_iter().zip(cases) {
        let name = Spawn::TYPE_DESC.fields[rank].name;
        let mut spawn = Spawn::default();
        let errors = read_into(
            &mut spawn,
            &[E::TableStart, E::Key(name), event, E::TableEnd],
        );
        assert_eq!(errors.len(), 1, "{event:?}");
        assert_eq!(errors[0].error, ReflectError::TypeMismatch);
        assert_eq!(errors[0].admitted, Admitted::Kind(kind));
        assert_eq!(errors[0].path, path(&[u32::try_from(rank)?])?);
    }
    // An integer a float holds exactly is a float; a text is never one.
    let mut speed = 0.0f32;
    assert_eq!(read_into(&mut speed, &[E::Int(3)]), []);
    assert_eq!(speed, 3.0);
    let errors = read_into(&mut speed, &[E::Text("3")]);
    assert_eq!(errors[0].error, ReflectError::TypeMismatch);
    // Past what the type holds.
    let mut small = 0u8;
    let errors = read_into(&mut small, &[E::Int(256)]);
    assert_eq!(errors[0].error, ReflectError::OutOfRange);
    assert_eq!(
        errors[0].admitted,
        Admitted::Range(NumericRange::Unsigned { min: 0, max: 255 })
    );
    let mut narrow = 0.0f32;
    assert_eq!(
        read_into(&mut narrow, &[E::Float(1e300)])[0].error,
        ReflectError::OutOfRange
    );
    // A 64-bit integer also as its decimal text, canonical only.
    let mut wide = 0u64;
    assert_eq!(read_into(&mut wide, &[E::Text("18446744073709551615")]), []);
    assert_eq!(wide, u64::MAX);
    assert_eq!(
        read_into(&mut wide, &[E::Text("+1")])[0].error,
        ReflectError::TextInvalid
    );
    let mut short = 0u32;
    assert_eq!(
        read_into(&mut short, &[E::Text("1")])[0].error,
        ReflectError::TypeMismatch
    );
    Ok(())
}

#[test]
fn errors_give_path_range_and_span() -> Outcome {
    let mut spawn = Spawn::default();
    let events = [
        E::TableStart,
        E::Key("count"),
        E::Int(500),
        E::Key("label"),
        E::Text("much_too_long"),
        E::Key("tags"),
        E::ListStart,
        E::Text("a"),
        E::Text("B"),
        E::ListEnd,
        E::Key("speed"),
        E::Float(1.0),
        E::TableEnd,
    ];
    let errors = read_into(&mut spawn, &events);
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::OutOfRange);
    assert_eq!(errors[0].path, path(&[0])?);
    assert_eq!(errors[0].span, span_of(2));
    assert_eq!(
        errors[0].admitted,
        Admitted::Range(NumericRange::Unsigned { min: 1, max: 100 })
    );
    let mut named = String::new();
    errors[0].write_with_names(Spawn::TYPE_DESC, &mut named)?;
    assert_eq!(
        named,
        "ecs.reflect_out_of_range: /count: the number is outside the range the field admits (admitted: 1..=100)"
    );
    assert_eq!(errors[1].error, ReflectError::TooLong);
    assert_eq!(
        errors[1].admitted,
        Admitted::Length(LengthRange { min: 1, max: 8 })
    );
    // The pattern of the list applies to each item; the item is in the path.
    assert_eq!(errors[2].error, ReflectError::PatternMismatch);
    assert_eq!(errors[2].path, path(&[4, 1])?);
    assert_eq!(errors[2].admitted, Admitted::Pattern("^[a-z]+$"));
    // The reading went on: the good values are in.
    assert_eq!(spawn.speed, 1.0);
    assert_eq!(spawn.count, 0);
    Ok(())
}

/// What a sink kept.
#[derive(Default)]
struct Kept(Vec<(FieldPath, String, TextSpan)>);

impl UnknownSink for Kept {
    fn keep(&mut self, path: &FieldPath, name: &str, value_span: TextSpan) {
        self.0.push((*path, name.to_owned(), value_span));
    }
}

#[test]
fn unknown_fields_are_refused_or_kept() -> Outcome {
    let events = [
        E::TableStart,
        E::Key("future"),
        E::TableStart,
        E::Key("deep"),
        E::ListStart,
        E::Int(1),
        E::ListEnd,
        E::TableEnd,
        E::Key("count"),
        E::Int(3),
        E::Key("items"),
        E::ListStart,
        E::TableStart,
        E::Key("weight"),
        E::Float(1.0),
        E::Key("count"),
        E::Int(4),
        E::TableEnd,
        E::ListEnd,
        E::TableEnd,
    ];
    let mut refused = Spawn::default();
    let errors = read_into(&mut refused, &events);
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0].error, ReflectError::NoSuchField);
    assert_eq!(errors[0].span, span_of(1));
    assert_eq!(errors[0].path, FieldPath::EMPTY);
    assert_eq!(errors[1].path, path(&[11, 0])?);
    assert_eq!((refused.count, refused.items.len()), (3, 1));
    assert_eq!(refused.items[0].count, 4);

    let mut kept = Kept::default();
    let mut spawn = Spawn::default();
    let mut reader =
        ReflectReader::new(&mut spawn, UnknownFields::Keep(&mut kept), NameRule::Intern);
    assert_eq!(feed(&mut reader, &events), []);
    reader.finish()?;
    assert_eq!(spawn.count, 3);
    assert_eq!(
        kept.0,
        [
            (
                FieldPath::EMPTY,
                String::from("future"),
                span_of(2).through(span_of(7))
            ),
            (path(&[11, 0])?, String::from("weight"), span_of(14)),
        ]
    );
    Ok(())
}

#[test]
fn duplicates_are_refused_and_read_only_fields_loaded() -> Outcome {
    let mut spawn = Spawn::default();
    let events = [
        E::TableStart,
        E::Key("count"),
        E::Int(3),
        E::Key("amount"),
        E::Int(4),
        E::Key("locked"),
        E::Int(1),
        E::TableEnd,
    ];
    let errors = read_into(&mut spawn, &events);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].error, ReflectError::DuplicateField);
    assert_eq!(errors[0].path, path(&[0])?);
    // A read-only field is loaded like any other: only a write by path refuses it
    // (`resolve_mut`), the way of the commands and the inspector.
    assert_eq!((spawn.count, spawn.locked), (3, 1));
    Ok(())
}

#[test]
fn enumerations_in_every_shape() -> Outcome {
    let cases: [(&[E<'_>], Shape); 4] = [
        (&[E::Text("empty")], Shape::Empty),
        (
            &[
                E::TableStart,
                E::Key("sphere"),
                E::TableStart,
                E::Key("radius"),
                E::Float(3.0),
                E::TableEnd,
                E::TableEnd,
            ],
            Shape::Sphere { radius: 3.0 },
        ),
        (
            &[E::TableStart, E::Key("circle"), E::Float(2.0), E::TableEnd],
            Shape::Circle(2.0),
        ),
        (
            &[
                E::TableStart,
                E::Key("segment"),
                E::ListStart,
                E::Float(1.0),
                E::Float(2.0),
                E::ListEnd,
                E::TableEnd,
            ],
            Shape::Segment(1.0, 2.0),
        ),
    ];
    for (events, expected) in cases {
        let mut shape = Shape::Circle(9.0);
        assert_eq!(read_into(&mut shape, events), [], "{expected:?}");
        assert_eq!(shape, expected);
    }
    let refusals: [(&[E<'_>], ReflectError); 5] = [
        (&[E::Text("cube")], ReflectError::NoSuchField),
        (&[E::Text("sphere")], ReflectError::TypeMismatch),
        (
            &[
                E::TableStart,
                E::Key("empty"),
                E::TableStart,
                E::TableEnd,
                E::TableEnd,
            ],
            ReflectError::TypeMismatch,
        ),
        (
            &[
                E::TableStart,
                E::Key("circle"),
                E::Float(1.0),
                E::Key("segment"),
                E::Float(1.0),
                E::TableEnd,
            ],
            ReflectError::TooLong,
        ),
        (
            &[
                E::TableStart,
                E::Key("segment"),
                E::ListStart,
                E::Float(1.0),
                E::ListEnd,
                E::TableEnd,
            ],
            ReflectError::TooShort,
        ),
    ];
    for (events, error) in refusals {
        let mut shape = Shape::Empty;
        let errors = read_into(&mut shape, events);
        assert_eq!(
            errors.first().map(|found| found.error),
            Some(error),
            "{events:?}"
        );
    }
    // The path of a field of a variant: the variant, then the field.
    let mut spawn = Spawn::default();
    let events = [
        E::TableStart,
        E::Key("shape"),
        E::TableStart,
        E::Key("sphere"),
        E::TableStart,
        E::Key("radius"),
        E::Float(-1.0),
        E::TableEnd,
        E::TableEnd,
        E::TableEnd,
    ];
    let errors = read_into(&mut spawn, &events);
    assert_eq!(errors[0].path, path(&[6, 1, 0])?);
    let mut named = String::new();
    t3dd_reflect::write_path_names(Spawn::TYPE_DESC, &errors[0].path, &mut named)?;
    assert_eq!(named, "/shape/sphere/radius");
    Ok(())
}

#[test]
fn lists_arrays_and_optional_values() -> Outcome {
    let mut spawn = Spawn {
        lift: Some(1.0),
        tags: vec![String::from("old")],
        corners: [5, 6],
        ..Spawn::default()
    };
    let events = [
        E::TableStart,
        E::Key("tags"),
        E::ListStart,
        E::Text("a"),
        E::Text("b"),
        E::Text("c"),
        E::Text("d"),
        E::ListEnd,
        E::Key("corners"),
        E::ListStart,
        E::Int(1),
        E::Int(2),
        E::Int(3),
        E::ListEnd,
        E::Key("lift"),
        E::Null,
        E::TableEnd,
    ];
    let errors = read_into(&mut spawn, &events);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert_eq!(
        (errors[0].error, errors[0].path),
        (ReflectError::TooLong, path(&[4])?)
    );
    assert_eq!(errors[1].error, ReflectError::TooLong);
    // A list or an array refused whole keeps the value it had before the reading.
    assert_eq!(spawn.tags, ["old"]);
    assert_eq!(spawn.corners, [5, 6]);
    assert_eq!(spawn.lift, None);

    let short = [
        E::TableStart,
        E::Key("corners"),
        E::ListStart,
        E::Int(7),
        E::ListEnd,
        E::TableEnd,
    ];
    spawn.corners = [1, 2];
    let errors = read_into(&mut spawn, &short);
    assert_eq!(errors[0].error, ReflectError::TooShort);
    assert_eq!(errors[0].span, span_of(2).through(span_of(4)));
    assert_eq!(spawn.corners, [1, 2]);
    // A list shorter than its length, the same.
    let empty = [
        E::TableStart,
        E::Key("label"),
        E::Text("abc"),
        E::Key("tags"),
        E::ListStart,
        E::Text("a"),
        E::ListEnd,
        E::TableEnd,
    ];
    let mut bounded = Track::default();
    let errors = read_into(
        &mut bounded,
        &one_field("points", &[E::ListStart, E::ListEnd]),
    );
    assert_eq!(errors[0].error, ReflectError::TooShort);
    assert!(bounded.points.is_empty());
    bounded.points = vec![Vec3::new(1.0, 2.0, 3.0); 4];
    let errors = read_into(
        &mut bounded,
        &one_field("points", &[E::ListStart, E::ListEnd]),
    );
    assert_eq!(errors[0].error, ReflectError::TooShort);
    assert_eq!(bounded.points, [Vec3::new(1.0, 2.0, 3.0); 4]);
    // A list within its length is taken, as is any list without one.
    assert_eq!(read_into(&mut spawn, &empty), []);
    assert_eq!(spawn.tags, ["a"]);

    // Items without a starting value are made from the values read.
    let mut handles = Handles {
        targets: vec![t3dd_base::test_support::handle_at(9)],
    };
    let events = [
        E::TableStart,
        E::Key("targets"),
        E::ListStart,
        E::Text("3v1"),
        E::Text("bad"),
        E::Text("4v2"),
        E::ListEnd,
        E::TableEnd,
    ];
    let errors = read_into(&mut handles, &events);
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TextInvalid, path(&[0, 1])?)),
        "{errors:?}"
    );
    let indices: Vec<u32> = handles
        .targets
        .iter()
        .map(|handle| handle.index())
        .collect();
    assert_eq!(indices, [3, 4]);
    // An optional value of one is made the same way.
    let mut optional: Option<RawHandle> = None;
    assert_eq!(read_into(&mut optional, &[E::Text("5v1")]), []);
    assert_eq!(optional.map(|handle| handle.index()), Some(5));
    // An item of a list of them given as a table cannot be made: it has no starting value.
    let mut handles = Handles::default();
    let events = [
        E::TableStart,
        E::Key("targets"),
        E::ListStart,
        E::TableStart,
        E::TableEnd,
        E::ListEnd,
        E::TableEnd,
    ];
    let errors = read_into(&mut handles, &events);
    // A table where a reference is read whole: refused as such, nothing created.
    assert_eq!(
        the_only_refusal(&errors),
        Some((ReflectError::TypeMismatch, path(&[0, 0])?)),
        "{errors:?}"
    );
    assert!(handles.targets.is_empty());
    Ok(())
}

#[test]
fn positions_vectors_and_wrappers() -> Outcome {
    let mut spawn = Spawn::default();
    let events = [
        E::TableStart,
        E::Key("origin"),
        E::ListStart,
        E::Int(1),
        E::Float(2.0),
        E::ListEnd,
        E::Key("scale"),
        E::ListStart,
        E::Float(1.0),
        E::Float(1.0),
        E::Float(1.0),
        E::Float(1.0),
        E::ListEnd,
        E::Key("height"),
        E::Float(2000.0),
        E::TableEnd,
    ];
    let errors = read_into(&mut spawn, &events);
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::TooShort);
    assert_eq!(errors[1].error, ReflectError::TooLong);
    assert_eq!(errors[1].path, path(&[7])?);
    // A wrapper takes a step of rank 0, which the names do not show.
    assert_eq!(
        (errors[2].error, errors[2].path),
        (ReflectError::OutOfRange, path(&[9, 0])?)
    );
    let mut named = String::new();
    t3dd_reflect::write_path_names(Spawn::TYPE_DESC, &errors[2].path, &mut named)?;
    assert_eq!(named, "/height");
    Ok(())
}

/// The events of a chain of nodes `depth` deep, each with the value 1.
fn chain(depth: usize) -> Vec<E<'static>> {
    let mut events = Vec::new();
    for _ in 0..depth {
        events.extend([
            E::TableStart,
            E::Key("value"),
            E::Int(1),
            E::Key("children"),
            E::ListStart,
        ]);
    }
    for _ in 0..depth {
        events.extend([E::ListEnd, E::TableEnd]);
    }
    events
}

#[test]
fn a_recursive_value_past_the_path_capacity() -> Outcome {
    // Below the first level, each adds two steps of one byte (the field `children`, then the
    // index): the value of the sixteenth level lies at 31 bytes and fits; past it, nothing.
    let mut node = Node::default();
    assert_eq!(read_into(&mut node, &chain(16)), []);
    let mut deep = Node::default();
    let errors = read_into(&mut deep, &chain(20));
    assert!(!errors.is_empty());
    for error in &errors {
        assert_eq!(error.error, ReflectError::PathTooLong);
        assert!(error.path.is_truncated());
    }
    let mut named = String::new();
    t3dd_reflect::write_path_names(Node::TYPE_DESC, &errors[0].path, &mut named)?;
    assert!(named.ends_with("/…"), "{named}");
    // What fits is read: sixteen levels; the seventeenth is created, its value unwritten.
    let mut values = vec![deep.value];
    let mut level = &deep;
    while let Some(child) = level.children.first() {
        values.push(child.value);
        level = child;
    }
    assert_eq!(values.len(), 17);
    assert!(values[..16].iter().all(|value| *value == 1));
    assert_eq!(values[16], 0);
    Ok(())
}

#[test]
fn events_out_of_their_place() {
    let mut count = 0u32;
    assert_eq!(
        read_into(&mut count, &[E::Key("x")])[0].error,
        ReflectError::UnexpectedEvent
    );
    let mut count = 0u32;
    let errors = read_into(&mut count, &[E::Int(1), E::Int(2)]);
    assert_eq!(errors[0].error, ReflectError::UnexpectedEvent);
    assert_eq!(count, 1);
    let mut spawn = Spawn::default();
    let errors = read_into(&mut spawn, &[E::TableStart, E::Int(1)]);
    // The value without a key, then an unfinished value.
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert_eq!(errors[0].error, ReflectError::UnexpectedEvent);
    assert_eq!(errors[1].error, ReflectError::UnexpectedEvent);
    let mut empty = Spawn::default();
    assert_eq!(
        read_into(&mut empty, &[])[0].error,
        ReflectError::UnexpectedEvent
    );
}
