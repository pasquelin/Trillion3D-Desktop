//! A variant without fields named by a text is read whole (docs/design/ecs.md §3.14,
//! amendment 33): made from its rank (`ChosenVariant`) in a list, a list that lends no item
//! included, and in an empty optional value, without a starting value. The enumerations here
//! are derived, the list that lends nothing is written by hand.

use t3dd_base::{ColorSpace, PhotometricUnit};
use t3dd_reflect::{
    ChosenVariant, FieldDesc, Reflect, ReflectError, Reflected, TypeDesc, ValueEvent as E,
    ValueKind, ValueVisitor, value_as,
};

use crate::Outcome;
use crate::reader::{path, read_into};
use crate::types::Shape;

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
        let other = value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        self.clone_from(other);
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visitor.begin_list(self.0.len());
        for item in &self.0 {
            item.visit(visitor);
        }
        visitor.end_list();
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

/// The known space named `text`.
fn known(text: &str) -> Result<ColorSpace, String> {
    ColorSpace::KNOWN
        .iter()
        .find(|space| space.known_text() == Some(text))
        .copied()
        .ok_or(format!("{text} is a known space"))
}

/// The unit of light named `text`.
fn unit(text: &str) -> Result<PhotometricUnit, String> {
    PhotometricUnit::ALL
        .iter()
        .find(|unit| unit.as_str() == text)
        .copied()
        .ok_or(format!("{text} is a unit"))
}

#[test]
fn known_color_spaces_and_units_are_read_by_name_in_a_list() -> Outcome {
    let mut spaces: Vec<ColorSpace> = Vec::new();
    let errors = read_into(&mut spaces, &texts(&["srgb", "acescg"]));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(spaces, [known("srgb")?, known("acescg")?]);
    // `named` has a field: never chosen by its name alone.
    let errors = read_into(&mut spaces, &texts(&["named"]));
    assert_eq!(
        errors.iter().map(|error| error.error).collect::<Vec<_>>(),
        [ReflectError::TypeMismatch]
    );
    let mut units: Vec<PhotometricUnit> = Vec::new();
    let errors = read_into(&mut units, &texts(&["cd", "lm"]));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(units, [unit("cd")?, unit("lm")?]);
    Ok(())
}
