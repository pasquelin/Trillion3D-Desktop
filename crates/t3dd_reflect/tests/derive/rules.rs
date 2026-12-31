//! The rules of the derivation that the review of `ecs-L2` set (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md,
//! `004-monde-entites-et-composants` 9.1): bounds through a wrapper, starting values field by field, variants of
//! several fields without a starting value, names in `snake_case`, defaults that name `Self`.

use t3dd_base::RawHandle;
use t3dd_base::test_support::handle_at;
use t3dd_reflect::{
    NameRule, NumericRange, Reflect, ReflectError, ReflectReader, Reflected, TextSpan,
    UnknownFields, ValueEvent as E, check_bounds, check_field_paths_fit, value_as,
};

use crate::Outcome;
use crate::derived::Meters;
use crate::recorder::write_then_read as transfer;

/// A wrapper of a signed integer, bounded.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.offset")]
pub struct Offset(#[reflect(range(-100..=100))] pub i32);

/// Bounds written on wrappers, in the kind of the number they wrap.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.wrapped")]
pub struct Wrapped {
    #[reflect(range(0..=10))]
    pub height: Meters,
    #[reflect(range(-5..=5))]
    pub offset: Offset,
}

/// Bounds and lengths through lists and optional values: on the wrapper an optional value or
/// a list holds, on the list an optional value holds.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.held")]
pub struct Held {
    #[reflect(range(0..=10))]
    pub height: Option<Meters>,
    #[reflect(range(0..=10))]
    pub heights: Vec<Meters>,
    #[reflect(length(1..=2))]
    pub counts: Option<Vec<u32>>,
    #[reflect(range(0..=10))]
    pub ends: [Meters; 2],
}

/// Reads `events` into `target`: the first error, if any.
fn read_events(target: &mut dyn Reflect, events: &[E<'_>]) -> Option<ReflectError> {
    let mut reader = ReflectReader::new(target, UnknownFields::Refuse, NameRule::Intern);
    for event in events {
        if let Err(refusal) = reader.push(*event, TextSpan::NONE) {
            return Some(refusal.error);
        }
    }
    reader.finish().err().map(|refusal| refusal.error)
}

/// Reads `{ key: number }` into `target`: the error, if any.
fn read_one(target: &mut dyn Reflect, key: &str, number: E<'_>) -> Option<ReflectError> {
    read_events(target, &[E::TableStart, E::Key(key), number, E::TableEnd])
}

#[test]
fn a_wrapper_takes_bounds_in_the_kind_of_its_number() {
    let fields = Wrapped::TYPE_DESC.fields;
    assert_eq!(
        fields[0].range,
        Some(NumericRange::Float {
            min: 0.0,
            max: 10.0
        })
    );
    assert_eq!(
        fields[1].range,
        Some(NumericRange::Signed { min: -5, max: 5 })
    );
    // Crossed with the bounds inside: 500 fits the meters (to 1000), not the field (to 10).
    let mut wrapped = Wrapped::default();
    assert_eq!(
        read_one(&mut wrapped, "height", E::Float(500.0)),
        Some(ReflectError::OutOfRange)
    );
    assert_eq!(read_one(&mut wrapped, "height", E::Float(7.5)), None);
    assert_eq!(wrapped.height, Meters(7.5));
    assert_eq!(
        read_one(&mut wrapped, "offset", E::Int(50)),
        Some(ReflectError::OutOfRange)
    );
    assert_eq!(
        read_one(&mut wrapped, "offset", E::Int(-50)),
        Some(ReflectError::OutOfRange)
    );
    assert_eq!(read_one(&mut wrapped, "offset", E::Int(-4)), None);
    assert_eq!(wrapped.offset, Offset(-4));
}

#[test]
fn bounds_and_lengths_reach_through_lists_and_optional_values() {
    let fields = Held::TYPE_DESC.fields;
    let ten = Some(NumericRange::Float {
        min: 0.0,
        max: 10.0,
    });
    assert_eq!((fields[0].range, fields[1].range), (ten, ten));
    let mut held = Held::default();
    assert_eq!(
        read_one(&mut held, "height", E::Float(500.0)),
        Some(ReflectError::OutOfRange)
    );
    assert_eq!(read_one(&mut held, "height", E::Float(7.5)), None);
    assert_eq!(held.height, Some(Meters(7.5)));
    let list = [E::ListStart, E::Float(1.0), E::Float(50.0), E::ListEnd];
    assert_eq!(
        read_events(
            &mut held,
            &[
                &[E::TableStart, E::Key("heights")][..],
                &list,
                &[E::TableEnd]
            ]
            .concat()
        ),
        Some(ReflectError::OutOfRange)
    );
    let three = [E::ListStart, E::Int(1), E::Int(2), E::Int(3), E::ListEnd];
    assert_eq!(
        read_events(
            &mut held,
            &[
                &[E::TableStart, E::Key("counts")][..],
                &three,
                &[E::TableEnd]
            ]
            .concat()
        ),
        Some(ReflectError::TooLong)
    );
}

/// A structure without `Default`, one field with a `default`, the other from its type.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "demo.mixed")]
pub struct Mixed {
    #[reflect(default = 5)]
    pub count: u32,
    pub label: String,
    #[reflect(skip)]
    pub scratch: Vec<u8>,
}

/// The same, with a field whose type has no starting value.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "demo.mixed_pin")]
pub struct MixedPin {
    #[reflect(default = 5)]
    pub count: u32,
    pub target: RawHandle,
}

/// A structure without `Default` nor any `default`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "demo.plain")]
pub struct Plain {
    pub count: u32,
    pub items: Vec<u8>,
}

#[test]
fn starting_values_field_by_field() {
    // Each field by its `default` or by its type; the descriptor shows no default, since not
    // every field has a `default`.
    assert_eq!(
        Mixed::starting(),
        Some(Mixed {
            count: 5,
            label: String::new(),
            scratch: Vec::new(),
        })
    );
    assert!(Mixed::TYPE_DESC.default_value.is_none());
    assert_eq!(
        Plain::starting(),
        Some(Plain {
            count: 0,
            items: Vec::new(),
        })
    );
    // A field without a starting value leaves the structure without one.
    assert_eq!(MixedPin::starting(), None);
    // A list grows from the starting value of its item.
    let mut list: Vec<Mixed> = Vec::new();
    assert_eq!(list.resize_items(1), Ok(()));
    assert_eq!(list[0].count, 5);
}

/// A variant of two fields without a starting value, and others.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.tie")]
pub enum Tie {
    #[default]
    Off,
    Pair {
        a: RawHandle,
        b: RawHandle,
    },
    One(RawHandle),
    Counted(#[reflect(default = 3)] u32),
    Held(MixedPin),
}

#[test]
fn a_variant_of_several_fields_without_starting_values_is_adopted() -> Outcome {
    let (a, b) = (handle_at(1), handle_at(2));
    let pair = Tie::Pair { a, b };
    // The reader enters a variant at the starting values of its fields, and refuses this one,
    // `NoDefault` (the rule of the reader, `004-monde-entites-et-composants` 2.11); the
    // value read into, a variant that holds data, is left as it was.
    let (a_text, b_text) = (a.to_string(), b.to_string());
    let mut tie = Tie::Counted(7);
    let events = [
        E::TableStart,
        E::Key("pair"),
        E::TableStart,
        E::Key("a"),
        E::Text(&a_text),
        E::Key("b"),
        E::Text(&b_text),
        E::TableEnd,
        E::TableEnd,
    ];
    assert_eq!(
        read_events(&mut tie, &events),
        Some(ReflectError::NoDefault)
    );
    assert_eq!(tie, Tie::Counted(7));
    // By the copy of the reflection: each field made from the field of the source.
    let mut tie = Tie::Off;
    tie.set_from(&pair)?;
    assert_eq!(tie, pair);
    let mut tie = Tie::One(a);
    tie.set_from(&pair)?;
    assert_eq!(tie, pair);
    // A variant of one such field, by the walk and the reader.
    let mut tie = Tie::Off;
    transfer(&Tie::One(b), &mut tie)?;
    assert_eq!(tie, Tie::One(b));
    // A field with a `default` starts from it. Made from a value of another type, a field
    // that is a composite without a starting value (`Held`) is `NoDefault`, a field read
    // whole (`One`) is `TypeMismatch`; either way the current variant and its data stay.
    tie.select_variant(3)?;
    assert_eq!(tie, Tie::Counted(3));
    assert_eq!(
        tie.select_variant_with(4, &7u32),
        Err(ReflectError::NoDefault)
    );
    assert_eq!(
        tie,
        Tie::Counted(3),
        "`Held` refused: the current variant and its data stay"
    );
    assert_eq!(
        tie.select_variant_with(2, &7u32),
        Err(ReflectError::TypeMismatch)
    );
    assert_eq!(
        tie,
        Tie::Counted(3),
        "`One` refused: the current variant and its data stay"
    );
    Ok(())
}

/// Variants whose names hold runs of capitals.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.signal")]
#[expect(
    clippy::upper_case_acronyms,
    reason = "the names of these variants are written as the test of their stable names asks"
)]
pub enum Signal {
    #[default]
    RGB,
    HDRPq,
    #[expect(non_camel_case_types, reason = "the underscore is what the test reads")]
    Foo_Bar,
}

#[test]
fn variant_names_in_snake_case() {
    let names: Vec<&str> = Signal::TYPE_DESC
        .variants
        .iter()
        .map(|variant| variant.name)
        .collect();
    assert_eq!(names, ["rgb", "hdr_pq", "foo_bar"]);
}

/// Defaults that name a constant of the type itself.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "demo.gain")]
pub struct Gain {
    #[reflect(default = Self::NEUTRAL)]
    pub level: f32,
    #[reflect(default = Self::NEUTRAL * 2.0)]
    pub ceiling: f32,
}

impl Gain {
    /// No change.
    pub const NEUTRAL: f32 = 1.0;
}

/// A variant whose field starts from a constant of the type.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.level")]
pub enum Level {
    #[default]
    Mute,
    Set(#[reflect(default = Self::FULL)] u8),
}

impl Level {
    /// The loudest.
    pub const FULL: u8 = 255;
}

#[test]
fn defaults_name_self() -> Outcome {
    let gain = Gain::starting().ok_or("every field has a default")?;
    assert_eq!((gain.level, gain.ceiling), (1.0, 2.0));
    let boxed = (Gain::TYPE_DESC
        .default_value
        .ok_or("shown in the descriptor")?)();
    assert_eq!(value_as::<Gain>(&*boxed), Some(&gain));
    let mut level = Level::Mute;
    level.select_variant(1)?;
    assert_eq!(level, Level::Set(255));
    Ok(())
}

/// What has no starting value.
#[derive(Debug, PartialEq)]
struct Opened(u32);

#[derive(Debug, PartialEq, Default, Reflect)]
#[reflect(name = "demo.channel", version = 1, default)]
enum Channel {
    #[default]
    Closed,
    Numbered(u32),
    Held {
        count: u32,
        #[reflect(skip)]
        _door: Option<Opened>,
    },
    Open {
        count: u32,
        #[reflect(skip)]
        door: Opened,
    },
}

#[test]
fn a_list_refuses_whole_a_variant_whose_skipped_field_cannot_be_made() {
    let open = |count| Channel::Open {
        count,
        door: Opened(1),
    };
    let held = |count| Channel::Held { count, _door: None };
    // The first item could be assigned; the second cannot take the variant.
    let mut list = vec![Channel::Numbered(1), Channel::Closed];
    assert!(list.set_from(&vec![Channel::Numbered(2), open(3)]).is_err());
    assert_eq!(list, [Channel::Numbered(1), Channel::Closed]);
    // The variant it already has: its skipped field stays. Another that can be made is taken.
    let mut list = vec![Channel::Closed, open(1)];
    assert_eq!(list.set_from(&vec![held(4), open(3)]), Ok(()));
    assert_eq!(list, [held(4), open(3)]);
}

/// Three types that hold one another: `Turn` is first met inside `Coil`, where its walk is cut
/// both on `Ring` and on `Coil`, then directly in `Ring`, where `Coil` is no longer on the way.
#[derive(Default, Reflect)]
#[reflect(name = "demo.ring")]
struct Ring {
    coil: Coil,
    turn: Turn,
}

#[derive(Default, Reflect)]
#[reflect(name = "demo.coil")]
struct Coil {
    turns: Vec<Turn>,
    deep: Vec<Vec<Vec<u8>>>,
}

#[derive(Default, Reflect)]
#[reflect(name = "demo.turn")]
struct Turn {
    rings: Vec<Ring>,
    coils: Vec<Vec<Vec<Coil>>>,
}

#[test]
fn a_walk_cut_on_two_types_holds_only_while_both_are_open() -> Outcome {
    let refused = check_field_paths_fit(Ring::TYPE_DESC)
        .err()
        .ok_or("the path through `turn`, `coils` and `deep` does not fit")?;
    let text = refused.to_string();
    assert!(text.contains("/turn/coils/"), "{text}");
    Ok(())
}

#[test]
fn values_given_typed_meet_the_bounds_through_lists_and_optional_values() {
    let field = |rank: usize| &Held::TYPE_DESC.fields[rank];
    let refused = |rank, value: &dyn Reflect| check_bounds(field(rank), value).err();
    assert_eq!(refused(0, &Some(Meters(7.5))), None);
    assert_eq!(
        refused(0, &Some(Meters(500.0))),
        Some(ReflectError::OutOfRange)
    );
    assert_eq!(
        refused(1, &vec![Meters(1.0), Meters(50.0)]),
        Some(ReflectError::OutOfRange)
    );
    assert_eq!(
        refused(3, &[Meters(1.0), Meters(50.0)]),
        Some(ReflectError::OutOfRange)
    );
    assert_eq!(refused(2, &None::<Vec<u32>>), None);
    assert_eq!(refused(2, &Some(vec![1u32])), None);
    assert_eq!(
        refused(2, &Some(Vec::<u32>::new())),
        Some(ReflectError::TooShort)
    );
    assert_eq!(
        refused(2, &Some(vec![1u32, 2, 3])),
        Some(ReflectError::TooLong)
    );
}
