//! A variant without fields named by a text is read whole (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.14,
//! `004-monde-entites-et-composants` 33.1): made from its rank (`ChosenVariant`) in a list, a list that lends no item
//! included, and in an empty optional value, without a starting value. A variant that cannot be
//! selected is refused, the value left as it was. The enumerations here are derived, but the one
//! that refuses its variants, written by hand like the list that lends nothing.

use t3dd_base::test_support::allocations_of;
use t3dd_base::{ColorSpace, PhotometricUnit};
use t3dd_reflect::{
    ChosenVariant, FieldDesc, NameRule, ReaderStacks, Reflect, ReflectError, ReflectReader,
    Reflected, TextSpan, TypeDesc, UnknownFields, ValueEvent as E, ValueKind, ValueVisitor,
    VariantDesc, boxed_default, visit_composite,
};

use crate::Outcome;
use crate::reader::{path, read_into};
use crate::types::{Shape, set_by_clone};

/// A choice without a starting value, as the choices of the settings are: three variants
/// without fields, and one with a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[reflect(name = "test.pick")]
pub enum Pick {
    A,
    #[reflect(alias("bee"))]
    B,
    C,
    Weighted(u32),
}

/// The same choice with a starting value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Reflect)]
#[reflect(name = "test.tone")]
pub enum Tone {
    #[default]
    A,
    B,
    C,
    Weighted(u32),
}

/// The rank of the variant `weighted`, of both enumerations.
const WEIGHTED: usize = 3;

/// A list that lends no item and grows only by `push_item`, as a list of settings does.
#[derive(Clone, Debug, PartialEq, Default)]
struct Picks(Vec<Pick>);

const PICKS_ITEM: &[FieldDesc] = &[FieldDesc::of::<Pick>("item")];

impl Picks {
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
        core::any::TypeId::of::<Self>(),
        "test.picks",
        ValueKind::List { fixed: None },
        PICKS_ITEM,
        None,
    );
}

impl Reflect for Picks {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, _index: usize) -> Option<&dyn Reflect> {
        None
    }

    fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
        None
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        crate::types::set_by_clone(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        self.0.visit(visitor);
    }

    fn item_count(&self) -> usize {
        self.0.len()
    }

    /// Only shortens: an item is made from a value read, never from nothing.
    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        if count > self.0.len() {
            return Err(ReflectError::NoDefault);
        }
        self.0.truncate(count);
        Ok(())
    }

    fn push_item(&mut self, item: &dyn Reflect) -> Result<(), ReflectError> {
        self.0
            .push(Pick::from_reflected(item).ok_or(ReflectError::TypeMismatch)?);
        Ok(())
    }
}

/// The events of a list of texts.
fn texts<'t>(names: &[&'t str]) -> Vec<E<'t>> {
    let mut events = vec![E::ListStart];
    events.extend(names.iter().map(|name| E::Text(name)));
    events.push(E::ListEnd);
    events
}

#[test]
fn a_variant_named_in_a_list_is_made_from_its_name() {
    // A list that lends nothing: each item added by `push_item`, made from its name.
    let mut picks = Picks::default();
    let errors = read_into(&mut picks, &texts(&["b", "c"]));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(picks.0, [Pick::B, Pick::C]);
    // A former name finds its variant the same way.
    let errors = read_into(&mut picks, &texts(&["bee", "a"]));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(picks.0, [Pick::B, Pick::A]);
    // A list that lends its items, of a choice without a starting value.
    let mut list: Vec<Pick> = Vec::new();
    let errors = read_into(&mut list, &texts(&["b", "c"]));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(list, [Pick::B, Pick::C]);
    // A choice with a starting value: the same list as before.
    let mut tones: Vec<Tone> = vec![Tone::Weighted(4)];
    let errors = read_into(&mut tones, &texts(&["b", "c"]));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(tones, [Tone::B, Tone::C]);
    // A variant given by a table is still written in place, from the starting value.
    let events = [
        E::ListStart,
        E::TableStart,
        E::Key("weighted"),
        E::Int(7),
        E::TableEnd,
        E::ListEnd,
    ];
    let errors = read_into(&mut tones, &events);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(tones, [Tone::Weighted(7)]);
    // An empty list read empties it.
    let errors = read_into(&mut picks, &texts(&[]));
    assert!(errors.is_empty(), "{errors:?}");
    assert!(picks.0.is_empty());
}

#[test]
fn an_empty_optional_takes_a_variant_named_without_a_starting_value() {
    let mut empty: Option<Pick> = None;
    let errors = read_into(&mut empty, &[E::Text("c")]);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(empty, Some(Pick::C));
    // A full one changes its variant in place.
    let mut full = Some(Pick::A);
    let errors = read_into(&mut full, &[E::Text("bee")]);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(full, Some(Pick::B));
    // A name refused leaves the optional value empty.
    let mut empty: Option<Pick> = None;
    let errors = read_into(&mut empty, &[E::Text("nope")]);
    assert_eq!(
        errors.iter().map(|error| error.error).collect::<Vec<_>>(),
        [ReflectError::NoSuchField]
    );
    assert_eq!(empty, None);
}

#[test]
fn a_refused_variant_name_adds_no_item() -> Outcome {
    // An unknown name: refused at its own place, the items around it kept.
    let mut picks = Picks::default();
    let errors = read_into(&mut picks, &texts(&["b", "nope", "c"]));
    let refused: Vec<_> = errors
        .iter()
        .map(|error| (error.error, error.path))
        .collect();
    assert_eq!(refused, [(ReflectError::NoSuchField, path(&[1])?)]);
    assert_eq!(picks.0, [Pick::B, Pick::C]);
    // The name of a variant with a field: refused, nothing added, the item before it kept; in
    // a list that lends nothing, and in one that lends its items, of a choice with a starting
    // value.
    let errors = read_into(&mut picks, &texts(&["a", "weighted"]));
    assert_eq!(
        errors.iter().map(|error| error.error).collect::<Vec<_>>(),
        [ReflectError::TypeMismatch]
    );
    assert_eq!(picks.0, [Pick::A]);
    let mut tones: Vec<Tone> = Vec::new();
    let errors = read_into(&mut tones, &texts(&["a", "weighted"]));
    assert_eq!(
        errors.iter().map(|error| error.error).collect::<Vec<_>>(),
        [ReflectError::TypeMismatch]
    );
    assert_eq!(tones, [Tone::A]);
    // A variant with fields is never made from its rank alone: neither by a derived
    // enumeration, with a starting value or not, nor by one written by hand.
    let weighted = ChosenVariant { rank: WEIGHTED };
    assert_eq!(Pick::from_reflected(&weighted), None);
    assert_eq!(Tone::from_reflected(&weighted), None);
    let sphere = ChosenVariant {
        rank: Shape::TYPE_DESC.variant_rank("sphere").ok_or("a sphere")?,
    };
    assert_eq!(Shape::from_reflected(&sphere), None);
    // Nor a rank past the variants.
    let past = ChosenVariant {
        rank: Shape::TYPE_DESC.variants.len(),
    };
    assert_eq!(Pick::from_reflected(&past), None);
    assert_eq!(Tone::from_reflected(&past), None);
    assert_eq!(Shape::from_reflected(&past), None);
    // A variant without fields is, by a derived enumeration and by one written by hand.
    let empty = ChosenVariant {
        rank: Shape::TYPE_DESC.variant_rank("empty").ok_or("empty")?,
    };
    assert_eq!(Shape::from_reflected(&empty), Some(Shape::Empty));
    assert_eq!(
        Tone::from_reflected(&ChosenVariant { rank: 2 }),
        Some(Tone::C)
    );
    Ok(())
}

#[test]
fn known_color_spaces_and_units_are_read_by_name_in_a_list() -> Outcome {
    let mut spaces: Vec<ColorSpace> = Vec::new();
    let errors = read_into(&mut spaces, &texts(&["srgb", "acescg"]));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(spaces, [ColorSpace::Srgb, ColorSpace::AcesCg]);
    // `named` has a field: never chosen by its name alone.
    let errors = read_into(&mut spaces, &texts(&["named"]));
    assert_eq!(
        errors.iter().map(|error| error.error).collect::<Vec<_>>(),
        [ReflectError::TypeMismatch]
    );
    let mut units: Vec<PhotometricUnit> = Vec::new();
    let errors = read_into(&mut units, &texts(&["cd", "lm"]));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        units,
        [
            PhotometricUnit::LuminousIntensity,
            PhotometricUnit::LuminousFlux
        ]
    );
    Ok(())
}

/// An enumeration whose variants with data have no starting value: written by hand, it refuses
/// to become one of them, as a type whose field cannot be made from nothing does, unless it
/// takes a whole value of the type.
#[derive(Clone, Debug, PartialEq, Default)]
enum Latch {
    #[default]
    Open,
    Shut {
        bolt: f32,
    },
    Held(Vec<u32>),
}

const SHUT_FIELDS: &[FieldDesc] = &[FieldDesc::of::<f32>("bolt")];
const HELD_FIELDS: &[FieldDesc] = &[FieldDesc::of::<Vec<u32>>("0")];
const LATCH_VARIANTS: &[VariantDesc] = &[
    VariantDesc::unit("open"),
    VariantDesc::with_named("shut", SHUT_FIELDS),
    VariantDesc::with_ranked("held", HELD_FIELDS),
];

impl Reflected for Latch {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
        core::any::TypeId::of::<Self>(),
        "test.latch",
        1,
        LATCH_VARIANTS,
        Some(boxed_default::<Latch>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for Latch {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match (self, index) {
            (Self::Shut { bolt }, 0) => Some(bolt),
            (Self::Held(items), 0) => Some(items),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match (self, index) {
            (Self::Shut { bolt }, 0) => Some(bolt),
            (Self::Held(items), 0) => Some(items),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        set_by_clone(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }

    fn variant_rank(&self) -> Option<usize> {
        Some(match self {
            Self::Open => 0,
            Self::Shut { .. } => 1,
            Self::Held(_) => 2,
        })
    }

    /// A whole value of the type, its variant with data included, built from `source`: what
    /// the copy that puts the value back is made with.
    fn adopt_variant(&mut self, source: &dyn Reflect) -> Result<(), ReflectError> {
        set_by_clone(self, source)
    }

    /// A variant with data only when it already is the current one.
    fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
        if self.variant_rank() == Some(rank) {
            return Ok(());
        }
        match rank {
            0 => *self = Self::Open,
            1 | 2 => return Err(ReflectError::NoDefault),
            _ => return Err(ReflectError::NoSuchField),
        }
        Ok(())
    }
}

#[test]
fn a_variant_that_cannot_be_selected_is_refused_and_the_value_stays() {
    // A variant of named fields, and one that wraps a list: each refused by the change of
    // variant, the value left as it was.
    let cases: [&[E<'_>]; 2] = [
        &[
            E::TableStart,
            E::Key("shut"),
            E::TableStart,
            E::Key("bolt"),
            E::Float(1.0),
            E::TableEnd,
            E::TableEnd,
        ],
        &[
            E::TableStart,
            E::Key("held"),
            E::ListStart,
            E::Int(1),
            E::ListEnd,
            E::TableEnd,
        ],
    ];
    for events in cases {
        let mut latch = Latch::Open;
        let refused: Vec<_> = read_into(&mut latch, events)
            .iter()
            .map(|error| error.error)
            .collect();
        assert_eq!(refused, [ReflectError::NoDefault], "{events:?}");
        assert_eq!(latch, Latch::Open, "{events:?}");
    }
    // From a variant with data: the copy made to put it back, the change refused, is kept for
    // the next value of its type, which then makes none; the value stays as it was.
    let mut latch = Latch::Shut { bolt: 2.0 };
    let mut stacks = ReaderStacks::keeping_at_most(usize::MAX);
    let mut refusals = Vec::new();
    let mut read_again = |latch: &mut Latch, refusals: &mut Vec<ReflectError>| {
        let mut reader =
            ReflectReader::reusing(latch, UnknownFields::Refuse, NameRule::Intern, &mut stacks);
        for event in cases[1] {
            reader.push_keeping_errors(*event, TextSpan::NONE, &mut |error| {
                refusals.push(error.error);
            });
        }
        if let Err(error) = reader.finish() {
            refusals.push(error.error);
        }
    };
    // The first value grows the stacks, makes the copy and the room of the refusals.
    read_again(&mut latch, &mut refusals);
    assert_eq!(refusals, [ReflectError::NoDefault]);
    assert_eq!(latch, Latch::Shut { bolt: 2.0 });
    refusals.clear();
    let counted = allocations_of!(|| read_again(&mut latch, &mut refusals));
    assert_eq!(
        (counted, refusals.as_slice()),
        (0, [ReflectError::NoDefault].as_slice())
    );
    assert_eq!(latch, Latch::Shut { bolt: 2.0 });
    // Already the variant: no change, the data read.
    let mut latch = Latch::Shut { bolt: 0.0 };
    assert_eq!(read_into(&mut latch, cases[0]), []);
    assert_eq!(latch, Latch::Shut { bolt: 1.0 });
    let mut latch = Latch::Held(Vec::new());
    assert_eq!(read_into(&mut latch, cases[1]), []);
    assert_eq!(latch, Latch::Held(vec![1]));
}
