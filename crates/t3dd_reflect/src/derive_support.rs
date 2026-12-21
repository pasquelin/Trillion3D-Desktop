//! What the expansion of `#[derive(Reflect)]` (crate `t3dd_reflect_macros`) names: not an
//! interface to call by hand, and hidden from the documentation.
//!
//! The derivation sees only the tokens of a type. What it cannot know there, it asks the
//! compiler through constants: whether the type implements `Default`, the unit, color space
//! or format of a time code a text names, the kind of a field and the bounds it admits,
//! whether a name follows the grammar. Every check below runs at compile time; a refusal is
//! a compile error whose text the derivation writes, naming the field.

use core::marker::PhantomData;

pub use t3dd_base::is_name_segment;
use t3dd_base::{ColorSpace, Rate, TimecodeFormat, is_dotted_name, same_text};
pub use t3dd_reflect_macros::compiled_text_pattern;

use crate::desc::{FieldDesc, NumericRange, TypeDesc, TypeKind, ValueKind};
use crate::error::ReflectError;
use crate::provided::BITS_32;
use crate::reflect::{Reflect, Reflected, boxed_default};
use crate::unit::Unit;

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

/// A value of `T` made from `value` (`Reflected::from_reflected`), or why not: the error by which
/// a starting value of `T` refuses `value`; without a starting value, `NoDefault` for a composite
/// or a container, `TypeMismatch` for a value read whole.
///
/// # Errors
///
/// When `T` cannot be made from `value`.
pub fn made_from<T: Reflected>(value: &dyn Reflect) -> Result<T, ReflectError> {
    // The descriptor shows a starting value whenever the type has one: no value is made to
    // learn it.
    let composite_without_start =
        !T::TYPE_DESC.value_kind.is_scalar() && T::TYPE_DESC.default_value.is_none();
    made_from_or(
        value,
        if composite_without_start {
            ReflectError::NoDefault
        } else {
            ReflectError::TypeMismatch
        },
    )
}

/// A value of `T` made from `value` (`Reflected::from_reflected`), or why not: the error by which
/// a starting value of `T` refuses `value`, as its own `set_from` says (a key of a cell whose
/// coordinates are past its bits is `OutOfRange`), and `otherwise` for a type without a starting
/// value. What a list and an optional value make their item with, so that an item refused answers
/// the code a field of its type would.
///
/// # Errors
///
/// When `T` cannot be made from `value`.
pub fn made_from_or<T: Reflected>(
    value: &dyn Reflect,
    otherwise: ReflectError,
) -> Result<T, ReflectError> {
    T::from_reflected(value).ok_or_else(|| {
        T::starting()
            .and_then(|mut made| made.set_from(value).err())
            .unwrap_or(otherwise)
    })
}

/// A bound of `range(a..=b)`, as written: an integer or a float.
#[derive(Clone, Copy, Debug)]
pub enum Bound {
    /// An integer, wide enough for every integer of 64 bits.
    Int(i128),
    /// A float.
    Float(f64),
}

/// A bound of `range(a..=b)` named by a constant (`004-monde-entites-et-composants` 19.1): its value, of the
/// type it is written in, made a `Bound` by `bound`, at compile time. One impl per type of
/// number, each a widening that loses nothing; a constant of another type does not compile.
#[derive(Clone, Copy, Debug)]
pub struct NamedBound<T>(pub T);

/// One `NamedBound::bound` per integer type: the integer, widened to `i128`, exactly.
macro_rules! named_integer_bounds {
    ($($ty:ty),*) => {$(
        impl NamedBound<$ty> {
            /// The bound, its value exact.
            pub const fn bound(self) -> Bound {
                Bound::Int(self.0 as i128)
            }
        }
    )*};
}

named_integer_bounds!(u8, u16, u32, u64, i8, i16, i32, i64, i128);

impl NamedBound<f32> {
    /// The bound, its value exact.
    pub const fn bound(self) -> Bound {
        Bound::Float(self.0 as f64)
    }
}

impl NamedBound<f64> {
    /// The bound.
    pub const fn bound(self) -> Bound {
        Bound::Float(self.0)
    }
}

/// The kind of the numbers of a field: the kind of its item (`Reflected::ITEM_KIND`), or,
/// for a wrapper of one number (`desc`, the descriptor of the field's type), the kind of the
/// number it wraps, read in that descriptor. Any other kind when the field holds no number.
pub(crate) const fn number_kind(item_kind: ValueKind, desc: &TypeDesc) -> ValueKind {
    if is_number(item_kind) {
        return item_kind;
    }
    if let (TypeKind::Tuple, [inner]) = (desc.kind, desc.fields)
        && is_number(inner.item_kind)
    {
        return inner.item_kind;
    }
    item_kind
}

/// Whether a value of `kind` is a number, or numbers (a position in the world).
const fn is_number(kind: ValueKind) -> bool {
    matches!(
        kind,
        ValueKind::Int { .. } | ValueKind::Float { .. } | ValueKind::WorldPosition
    )
}

/// The bounds `range(min..=max)` give numbers of `kind` (`number_kind`): bounds of an
/// integer for an integer, within what its width holds; finite bounds for a float or a
/// position. `None` when the field holds no number, when the bounds do not fit its kind, when
/// a bound of a float is not finite (a named one may be), when `min` is above `max`, or when
/// both lie past the floats of 32 bits of the field, on one side: no value is within. On a
/// wrapper, the reader crosses them with the bounds of the field inside.
const fn number_range(kind: ValueKind, min: Bound, max: Bound) -> Option<NumericRange> {
    let range = match kind {
        ValueKind::Int { bits, signed } => match (min, max) {
            (Bound::Int(min), Bound::Int(max)) => integer_range(bits, signed, min, max),
            _ => None,
        },
        ValueKind::Float { bits: BITS_32 } => match float_range(min, max) {
            NumericRange::Float { min, max } if min > f32::MAX as f64 || max < f32::MIN as f64 => {
                None
            }
            range => Some(range),
        },
        ValueKind::Float { .. } | ValueKind::WorldPosition => Some(float_range(min, max)),
        _ => None,
    };
    match range {
        Some(NumericRange::Signed { min, max }) if min > max => None,
        Some(NumericRange::Unsigned { min, max }) if min > max => None,
        Some(NumericRange::Float { min, max })
            if !min.is_finite() || !max.is_finite() || min > max =>
        {
            None
        }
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

/// `field` with the bounds `length(min..=max)` named by constants; at compile time, a refusal
/// that says `refusal` when `min` is above `max` (`004-monde-entites-et-composants` 19.1). Two numbers written
/// are checked at the expansion, and given to `FieldDesc::with_length` directly.
///
/// # Panics
///
/// When `min` is above `max`: in a constant, a compile error.
pub const fn checked_length(
    field: FieldDesc,
    min: u32,
    max: u32,
    refusal: &'static str,
) -> FieldDesc {
    if min > max {
        panic!("{}", refusal);
    }
    field.with_length(min, max)
}

/// Whether `length(a..=b)` fits a field whose value, past every optional value
/// (`Reflected::HELD_KIND`), is of `held_kind`: a text or a list; never a wrapper.
pub const fn takes_length(held_kind: ValueKind) -> bool {
    matches!(held_kind, ValueKind::Text | ValueKind::List { .. })
}

/// Whether `pattern = "…"` fits a field whose item is of `item_kind`: a text, or the texts
/// of a list or of an optional value; never a wrapper.
pub const fn takes_pattern(item_kind: ValueKind) -> bool {
    matches!(item_kind, ValueKind::Text)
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

/// The color space of the text `text`, read by `ColorSpace::parse`; at compile time, a
/// refusal that says `refusal`.
///
/// # Panics
///
/// When the text is not a color space: in a constant, a compile error.
pub const fn checked_color_space(text: &str, refusal: &'static str) -> ColorSpace {
    match ColorSpace::parse(text) {
        Ok(space) => space,
        Err(_) => panic!("{}", refusal),
    }
}

/// The fixed format of a time code, its rate `num / den`, checked by `Rate::new` and
/// `TimecodeFormat::check`; at compile time, a refusal that says `refusal`.
///
/// # Panics
///
/// When the rate or the format is refused: in a constant, a compile error.
pub const fn checked_timecode_format(
    num: u32,
    den: u32,
    drop_frame: bool,
    refusal: &'static str,
) -> TimecodeFormat {
    let rate = match Rate::new(num, den) {
        Ok(rate) => rate,
        Err(_) => panic!("{}", refusal),
    };
    let format = TimecodeFormat { rate, drop_frame };
    match format.check() {
        Ok(()) => format,
        Err(_) => panic!("{}", refusal),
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

/// Whether a value of `kind` is edited across several objects at once by default: never a
/// reference to an entity, a link or a stable identity, whose value common to several
/// objects has no meaning.
pub const fn edited_together(kind: ValueKind) -> bool {
    !matches!(
        kind,
        ValueKind::EntityHandle | ValueKind::Relation | ValueKind::StableId
    )
}

/// Whether `text` is a stable name: a name of the engine, segments `[a-z][a-z0-9_]*` joined by
/// dots, at least `t3dd_base::DOTTED_NAME_MIN_SEGMENTS` of them (`module.name`,
/// `domain.setting`), the one grammar of the foundation.
pub const fn is_stable_name(text: &str) -> bool {
    is_dotted_name(text)
}

/// The descriptors of the fields of a structure that flattens some of its fields: what the
/// derivation writes for it, once, at compile time. Its implementation joins the parts of the
/// structure in the order of declaration, each a field of its own or the fields of the type
/// of a field flattened (`joined_fields`).
pub trait FlattenedFields {
    /// The descriptors, its own and those of the types flattened, in their order.
    const FIELDS: &'static [FieldDesc];
}

/// `parts`, the descriptors of each part of a structure in their order, joined into one array
/// of `N`: the descriptors of a structure that flattens some of its fields. Evaluated at
/// compile time only, once per structure.
///
/// # Panics
///
/// When the parts do not hold `N` descriptors: in a constant, at compile time.
pub const fn joined_fields<const N: usize>(parts: &[&[FieldDesc]]) -> [FieldDesc; N] {
    // Every place is written below: the filler is never read.
    let mut joined = [FieldDesc::of::<bool>(""); N];
    let mut at = 0;
    let mut part = 0;
    while part < parts.len() {
        let fields = parts[part];
        let mut field = 0;
        while field < fields.len() {
            assert!(
                at < N,
                "the parts of the structure hold more fields than counted"
            );
            joined[at] = fields[field];
            at += 1;
            field += 1;
        }
        part += 1;
    }
    assert!(
        at == N,
        "the parts of the structure hold fewer fields than counted"
    );
    joined
}

/// Whether a type may be flattened into a structure: a structure of named fields, read and
/// written field by field (neither a link nor the format of a time code, whose kinds say what
/// the whole value is).
pub const fn flattens(desc: &TypeDesc) -> bool {
    matches!(desc.kind, TypeKind::Struct) && matches!(desc.value_kind, ValueKind::Composite)
}

/// Whether `name` is the name or a former name of one of `fields`.
pub const fn names_a_field(fields: &[FieldDesc], name: &str) -> bool {
    field_named(fields, name).is_some()
}

/// Whether the field of `fields` named `name` (its name or a former name) holds the format of a
/// time code: the field a time code of the owner names (`timecode(format_field = …)`), found
/// among the fields flattened into it, as the reading finds it at run time.
pub const fn names_a_timecode_format(fields: &[FieldDesc], name: &str) -> bool {
    match field_named(fields, name) {
        Some(field) => matches!(field.value_kind, ValueKind::TimecodeFormat),
        None => false,
    }
}

/// The field of `fields` whose name or former name is `name`, the first one.
const fn field_named<'a>(fields: &'a [FieldDesc], name: &str) -> Option<&'a FieldDesc> {
    let mut at = 0;
    while at < fields.len() {
        if is_named(&fields[at], name) {
            return Some(&fields[at]);
        }
        at += 1;
    }
    None
}

/// The starting value of `T`, boxed: the `TypeDesc::default_value` of a structure whose every
/// field starts, by its `default` or, flattened, by the starting value of its type, which the
/// descriptor of that type shows (the expansion names this function only then, at compile
/// time). `T::starting` then gives a value: it builds each field the same way, and the starting
/// value of a type is there exactly when its descriptor shows one (`Reflected::starting`).
///
/// # Panics
///
/// Never for a derived type. Only for a type written by hand whose `starting` gives none while
/// its descriptor shows a starting value, which `Reflected::starting` forbids.
pub fn boxed_starting<T: Reflected>() -> Box<dyn Reflect> {
    match T::starting() {
        Some(made) => Box::new(made),
        None => panic!("a flattened type shows a starting value its `starting` does not give"),
    }
}

/// Whether a field of `first` and a field of `second` share a name or a former name.
pub const fn share_a_name(first: &[FieldDesc], second: &[FieldDesc]) -> bool {
    let mut at = 0;
    while at < first.len() {
        let mut rank = 0;
        while let Some(name) = name_at(&first[at], rank) {
            if names_a_field(second, name) {
                return true;
            }
            rank += 1;
        }
        at += 1;
    }
    false
}

/// Whether `name` is the name or a former name of `field`.
const fn is_named(field: &FieldDesc, name: &str) -> bool {
    let mut rank = 0;
    while let Some(own) = name_at(field, rank) {
        if same_text(own.as_bytes(), name.as_bytes()) {
            return true;
        }
        rank += 1;
    }
    false
}

/// The names of `field`, by `rank`: its name first, then its former names in their order; none
/// past the last.
const fn name_at(field: &FieldDesc, rank: usize) -> Option<&'static str> {
    match rank.checked_sub(1) {
        None => Some(field.name),
        Some(former) if former < field.aliases.len() => Some(field.aliases[former]),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desc::FieldDesc;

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
        // Bounds past every float of 32 bits, on one side: no value of the field within.
        let (far, farther) = (Bound::Float(1e300), Bound::Float(f64::MAX));
        assert_eq!(number_range(float, far, farther), None);
        let (low, lower) = (Bound::Float(-1e300), Bound::Float(f64::MIN));
        assert_eq!(number_range(float, lower, low), None);
        let wide = ValueKind::Float { bits: 64 };
        assert!(number_range(wide, far, farther).is_some());
        assert!(number_range(float, lower, farther).is_some());
        // Not a number: no bounds.
        assert_eq!(
            number_range(ValueKind::Composite, Bound::Int(0), Bound::Int(9)),
            None
        );
        assert_eq!(
            number_range(ValueKind::Text, Bound::Int(0), Bound::Int(9)),
            None
        );
    }

    /// A wrapper of a float, as a descriptor; `Wrapped` is the type it names.
    struct Wrapped;
    const WRAPPED: &[FieldDesc] = &[FieldDesc::of::<f32>("0")];
    const WRAPPER: TypeDesc = TypeDesc::tuple(
        core::any::TypeId::of::<Wrapped>(),
        "test.wrapped",
        1,
        WRAPPED,
        None,
    );

    #[test]
    fn a_wrapper_takes_the_kind_of_its_number() {
        assert_eq!(
            number_kind(ValueKind::Composite, &WRAPPER),
            ValueKind::Float { bits: 32 }
        );
        assert_eq!(
            number_kind(ValueKind::Text, <String as Reflected>::TYPE_DESC),
            ValueKind::Text
        );
        assert!(takes_length(<String as Reflected>::HELD_KIND));
        assert!(takes_length(<Vec<bool> as Reflected>::HELD_KIND));
        assert!(takes_length(<Option<String> as Reflected>::HELD_KIND));
        // Past every optional value, the list itself, whatever its items.
        assert!(takes_length(<Option<Vec<u32>> as Reflected>::HELD_KIND));
        assert!(takes_length(
            <Option<Option<Vec<u32>>> as Reflected>::HELD_KIND
        ));
        assert!(!takes_length(ValueKind::Composite));
        assert!(!takes_length(<Option<bool> as Reflected>::HELD_KIND));
        assert!(takes_pattern(ValueKind::Text));
        assert!(!takes_pattern(ValueKind::Composite));
    }

    #[test]
    fn checked_values_read_as_the_foundation_reads_them() {
        assert_eq!(checked_color_space("acescg", "refused"), ColorSpace::AcesCg);
        assert!(matches!(
            checked_color_space("named:studio_log", "refused"),
            ColorSpace::Named(_)
        ));
        let format = checked_timecode_format(30_000, 1001, true, "refused");
        assert!(format.drop_frame && format.check().is_ok());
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
