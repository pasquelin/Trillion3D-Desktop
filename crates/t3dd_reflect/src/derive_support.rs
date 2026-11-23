//! What the expansion of `#[derive(Reflect)]` (crate `t3dd_reflect_macros`) names: not an
//! interface to call by hand, and hidden from the documentation.
//!
//! The derivation sees only the tokens of a type. What it cannot know there, it asks the
//! compiler through constants: whether the type implements `Default`, the unit or color
//! space a text names, the bounds a field of a given kind admits, whether the names of the
//! descriptor follow the grammar. Every check below runs at compile time; a refusal is a
//! compile error that names the field, written by the derivation.

use core::marker::PhantomData;

pub use t3dd_base::{ColorSpace, Rate, TimecodeFormat};
use t3dd_base::{NameKey, is_name_segment};

use crate::desc::{FieldDesc, NumericRange, TypeDesc, TypeKind, ValueKind, VariantDesc};
use crate::provided::BITS_64;
use crate::reflect::{Reflect, boxed_default};
use crate::unit::{Unit, same_bytes};

/// Tells at compile time whether `T` implements `Default`: its associated constants, given
/// by the inherent implementations when `T` has `Default`, and otherwise by
/// `WithoutDefault`, which the expansion brings into scope. Never built.
pub struct DefaultProbe<T>(PhantomData<T>);

impl<T: Default> DefaultProbe<T> {
    /// The starting value of `T`: its `Default`.
    pub const STARTING: Option<fn() -> T> = Some(T::default);
}

impl<T: Reflect + Default> DefaultProbe<T> {
    /// The starting value of `T`, boxed, for `TypeDesc::default_value`.
    pub const BOXED: Option<fn() -> Box<dyn Reflect>> = Some(boxed_default::<T>);
}

/// The answer of `DefaultProbe` for a type without `Default`: no starting value.
pub trait WithoutDefault<T> {
    /// No starting value.
    const STARTING: Option<fn() -> T> = None;
    /// No starting value to box.
    const BOXED: Option<fn() -> Box<dyn Reflect>> = None;
}

impl<T> WithoutDefault<T> for DefaultProbe<T> {}

/// A bound of `range(a..=b)`, as written: an integer or a float.
#[derive(Clone, Copy, Debug)]
pub enum Bound {
    /// An integer, wide enough for every integer of 64 bits.
    Int(i128),
    /// A float.
    Float(f64),
}

/// The bounds `range(min..=max)` give a field whose number is of `kind` (the kind of the
/// field's item, `Reflected::ITEM_KIND`): bounds of an integer for an integer, within what
/// its width holds; bounds of a float for a float. A field that is not a number (a wrapper,
/// a vector) takes the bounds as written: a float if one is, a signed integer if one is
/// negative, an unsigned one otherwise. `None` when the bounds do not fit the kind, or when
/// `min` is above `max`.
pub const fn number_range(kind: ValueKind, min: Bound, max: Bound) -> Option<NumericRange> {
    let range = match kind {
        ValueKind::Int { bits, signed } => match (min, max) {
            (Bound::Int(min), Bound::Int(max)) => integer_range(bits, signed, min, max),
            _ => None,
        },
        ValueKind::Float { .. } => Some(float_range(min, max)),
        _ => match (min, max) {
            (Bound::Int(min), Bound::Int(max)) => integer_range(BITS_64, min < 0, min, max),
            _ => Some(float_range(min, max)),
        },
    };
    match range {
        Some(NumericRange::Signed { min, max }) if min > max => None,
        Some(NumericRange::Unsigned { min, max }) if min > max => None,
        Some(NumericRange::Float { min, max }) if min > max => None,
        other => other,
    }
}

/// The bounds `number_range` gives; at compile time, a refusal that says `refusal`.
///
/// # Panics
///
/// When `number_range` gives none: in a constant, a compile error.
pub const fn checked_range(
    kind: ValueKind,
    min: Bound,
    max: Bound,
    refusal: &'static str,
) -> NumericRange {
    match number_range(kind, min, max) {
        Some(range) => range,
        None => panic!("{}", refusal),
    }
}

/// The unit of the text `text`; at compile time, a refusal that says `refusal`.
///
/// # Panics
///
/// When the text is not a unit of the closed list: in a constant, a compile error.
pub const fn checked_unit(text: &'static str, refusal: &'static str) -> Unit {
    match Unit::from_text(text) {
        Some(unit) => unit,
        None => panic!("{}", refusal),
    }
}

/// The color space of the text `text`; at compile time, a refusal that says `refusal`.
///
/// # Panics
///
/// When the text is not a color space: in a constant, a compile error.
pub const fn checked_color_space(text: &str, refusal: &'static str) -> ColorSpace {
    match color_space_of(text) {
        Some(space) => space,
        None => panic!("{}", refusal),
    }
}

/// The bounds of an integer of `bits`, when both are within what it holds.
const fn integer_range(bits: u8, signed: bool, min: i128, max: i128) -> Option<NumericRange> {
    match NumericRange::of_int(bits, signed) {
        NumericRange::Signed {
            min: least,
            max: most,
        } => {
            if min < least as i128 || max > most as i128 {
                return None;
            }
            // Both are within the bounds of an `i64`, checked above: the conversions are
            // exact.
            Some(NumericRange::Signed {
                min: min as i64,
                max: max as i64,
            })
        }
        NumericRange::Unsigned {
            min: least,
            max: most,
        } => {
            if min < least as i128 || max > most as i128 {
                return None;
            }
            // Both are within the bounds of a `u64`, checked above: the conversions are
            // exact.
            Some(NumericRange::Unsigned {
                min: min as u64,
                max: max as u64,
            })
        }
        NumericRange::Float { .. } => None,
    }
}

/// The bounds of a float; an integer bound is taken as the nearest float.
const fn float_range(min: Bound, max: Bound) -> NumericRange {
    NumericRange::Float {
        min: bound_as_float(min),
        max: bound_as_float(max),
    }
}

/// A bound as a float: an integer rounded to the nearest float, exact up to 2⁵³.
const fn bound_as_float(bound: Bound) -> f64 {
    match bound {
        Bound::Int(value) => value as f64,
        Bound::Float(value) => value,
    }
}

/// The prefix of the text of a space a project names, `named:<key>`: the text form of
/// `t3dd_base`, which `color_spaces_read_as_the_foundation_reads_them` holds to it.
const NAMED_SPACE_PREFIX: &[u8] = b"named:";

/// The color space of the text `text`, as `ColorSpace::parse` reads it: a known space
/// (`linear_srgb`), or a space a project names (`named:studio_log`), its key checked by
/// `NameKey::new`. `None` for any other text.
pub const fn color_space_of(text: &str) -> Option<ColorSpace> {
    let bytes = text.as_bytes();
    if bytes.len() > NAMED_SPACE_PREFIX.len() {
        let (prefix, key) = bytes.split_at(NAMED_SPACE_PREFIX.len());
        if same_bytes(prefix, NAMED_SPACE_PREFIX) {
            return match core::str::from_utf8(key) {
                Ok(key) => match NameKey::new(key) {
                    Ok(key) => Some(ColorSpace::Named(key)),
                    Err(_) => None,
                },
                Err(_) => None,
            };
        }
    }
    let mut at = 0;
    while at < ColorSpace::KNOWN.len() {
        let space = ColorSpace::KNOWN[at];
        if let Some(known) = space.known_text()
            && same_bytes(known.as_bytes(), text.as_bytes())
        {
            return Some(space);
        }
        at += 1;
    }
    None
}

/// Whether a value of `kind` is edited across several objects at once by default: never a
/// reference to an entity, a link or a stable identity, whose value common to several
/// objects has no meaning.
pub const fn edited_together(kind: ValueKind) -> bool {
    !matches!(
        kind,
        ValueKind::EntityHandle | ValueKind::Relation | ValueKind::StableId
    )
}

/// Whether every name of `desc` follows its grammar: the stable name and its former names,
/// `module.name`, segments `[a-z][a-z0-9_]*` joined by dots; the names and former names of
/// the named fields and of the variants, one segment; the settings that quantize a field,
/// joined segments.
pub const fn names_are_valid(desc: &TypeDesc) -> bool {
    is_stable_name(desc.stable_name)
        && all_stable_names(desc.aliases)
        && fields_are_valid(desc.kind, desc.fields)
        && variants_are_valid(desc.variants)
}

/// Whether `text` is segments joined by dots, two at least.
const fn is_stable_name(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut at = 0;
    let mut segments = 0;
    while at <= bytes.len() {
        if at == bytes.len() || bytes[at] == b'.' {
            let (_, rest) = bytes.split_at(start);
            let (segment, _) = rest.split_at(at - start);
            if !is_segment_bytes(segment) {
                return false;
            }
            segments += 1;
            start = at + 1;
        }
        at += 1;
    }
    segments >= 2
}

/// Whether `bytes` are one segment.
const fn is_segment_bytes(bytes: &[u8]) -> bool {
    match core::str::from_utf8(bytes) {
        Ok(text) => is_name_segment(text),
        Err(_) => false,
    }
}

/// Whether every text is a stable name.
const fn all_stable_names(texts: &[&str]) -> bool {
    let mut at = 0;
    while at < texts.len() {
        if !is_stable_name(texts[at]) {
            return false;
        }
        at += 1;
    }
    true
}

/// Whether every text is one segment.
const fn all_segments(texts: &[&str]) -> bool {
    let mut at = 0;
    while at < texts.len() {
        if !is_name_segment(texts[at]) {
            return false;
        }
        at += 1;
    }
    true
}

/// Whether the names of the fields of a shape of `kind` follow the grammar: a field by
/// rank is named by its rank, and only its former names are checked.
const fn fields_are_valid(kind: TypeKind, fields: &[FieldDesc]) -> bool {
    let mut at = 0;
    while at < fields.len() {
        let field = &fields[at];
        let named = matches!(kind, TypeKind::Tuple) || is_name_segment(field.name);
        let quantize = match field.quantize {
            Some(setting) => is_stable_name(setting),
            None => true,
        };
        if !named || !all_segments(field.aliases) || !quantize {
            return false;
        }
        at += 1;
    }
    true
}

/// Whether the names of the variants and of their fields follow the grammar.
const fn variants_are_valid(variants: &[VariantDesc]) -> bool {
    let mut at = 0;
    while at < variants.len() {
        let variant = &variants[at];
        if !is_name_segment(variant.name)
            || !all_segments(variant.aliases)
            || !fields_are_valid(variant.kind, variant.fields)
        {
            return false;
        }
        at += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_follow_the_kind_of_the_field() {
        let unsigned = ValueKind::Int {
            bits: 8,
            signed: false,
        };
        assert_eq!(
            number_range(unsigned, Bound::Int(1), Bound::Int(200)),
            Some(NumericRange::Unsigned { min: 1, max: 200 })
        );
        // Past what a `u8` holds, below zero, a float, or reversed: refused.
        assert_eq!(number_range(unsigned, Bound::Int(0), Bound::Int(256)), None);
        assert_eq!(number_range(unsigned, Bound::Int(-1), Bound::Int(2)), None);
        assert_eq!(
            number_range(unsigned, Bound::Float(0.0), Bound::Int(2)),
            None
        );
        assert_eq!(number_range(unsigned, Bound::Int(3), Bound::Int(2)), None);
        let signed = ValueKind::Int {
            bits: 64,
            signed: true,
        };
        assert_eq!(
            number_range(signed, Bound::Int(-5), Bound::Int(5)),
            Some(NumericRange::Signed { min: -5, max: 5 })
        );
        let float = ValueKind::Float { bits: 32 };
        assert_eq!(
            number_range(float, Bound::Int(0), Bound::Float(1.5)),
            Some(NumericRange::Float { min: 0.0, max: 1.5 })
        );
        // A wrapper takes the bounds as written.
        assert_eq!(
            number_range(ValueKind::Composite, Bound::Int(0), Bound::Int(9)),
            Some(NumericRange::Unsigned { min: 0, max: 9 })
        );
        assert_eq!(
            number_range(ValueKind::Composite, Bound::Int(-1), Bound::Int(9)),
            Some(NumericRange::Signed { min: -1, max: 9 })
        );
        assert_eq!(
            number_range(ValueKind::Composite, Bound::Int(0), Bound::Float(0.5)),
            Some(NumericRange::Float { min: 0.0, max: 0.5 })
        );
    }

    #[test]
    fn color_spaces_read_as_the_foundation_reads_them() {
        for text in [
            "linear_srgb",
            "acescg",
            "cie_xyz_d65",
            "named:studio_log",
            "named:a",
            "named:",
            "named:Studio",
            "named:a.b",
            "named",
            "srgb2",
            "",
        ] {
            assert_eq!(color_space_of(text), ColorSpace::parse(text).ok(), "{text}");
        }
        for known in ColorSpace::KNOWN {
            assert_eq!(color_space_of(&known.to_string()), Some(known));
        }
    }

    #[test]
    fn names_follow_the_grammar() {
        assert!(is_stable_name("physics.rigid_body"));
        assert!(is_stable_name("a.b.c2"));
        for refused in [
            "physics",
            "physics.",
            ".body",
            "Physics.body",
            "a..b",
            "a.b-c",
            "",
        ] {
            assert!(!is_stable_name(refused), "{refused}");
        }
        assert!(edited_together(ValueKind::Text));
        assert!(!edited_together(ValueKind::EntityHandle));
        assert!(!edited_together(ValueKind::Relation));
        assert!(!edited_together(ValueKind::StableId));
    }
}
