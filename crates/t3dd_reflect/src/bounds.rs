//! The bounds of a field, checked against a value: the range of a number, the length of a
//! text or a list, the pattern of a text, the form of a key of text. `length` applies to
//! the value of the field itself (the characters of a text, the items of a list); `range`
//! and `pattern` apply to every number and every text of the value, items of a list
//! included. A wrapper adds the range of its field to the range of the field it wraps: a
//! value is checked against both. A float is finite, and a float of 32 bits is checked as
//! the 32-bit value it keeps.

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};

use crate::cell::CellCoords;
use crate::desc::{
    FieldDesc, LengthRange, NumericRange, TypeDesc, TypeKind, ValueKind, VariantDesc, narrow_to_f32,
};
use crate::error::ReflectError;
use crate::pattern::{LazyKeptPatterns, PatternCache, PatternError};
use crate::provided::{BITS_32, BITS_64};
use crate::reflect::Reflect;
use crate::text_form::is_text_key;
use crate::visit::ValueVisitor;

/// The form of a key of text, named by its errors.
pub(crate) const TEXT_KEY_FORM: &str =
    "a key of text: segments of `[a-z][a-z0-9_]*` joined by dots";

/// What a field admits, given with an error: the range of a number, the length, the
/// pattern, the kind or the text form expected.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Admitted {
    /// Nothing to say beyond the error.
    Nothing,
    /// A value of this kind.
    Kind(ValueKind),
    /// A number within these bounds.
    Range(NumericRange),
    /// A length within these bounds.
    Length(LengthRange),
    /// A text that matches this pattern.
    Pattern(&'static str),
    /// A text of this form, described.
    Form(&'static str),
}

/// A refusal and what the field admits.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Refusal {
    pub(crate) error: ReflectError,
    pub(crate) admitted: Admitted,
}

impl Refusal {
    pub(crate) fn new(error: ReflectError, admitted: Admitted) -> Self {
        Self { error, admitted }
    }
}

/// The ranges a number is checked against: that of its field, and those of the wrappers
/// around it, intersected.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Ranges {
    /// The range of the field that holds the value.
    pub(crate) field: Option<NumericRange>,
    /// The ranges of the wrappers around that field, intersected.
    pub(crate) outer: Option<NumericRange>,
}

impl Ranges {
    /// The ranges of `field`, inside the wrappers whose ranges are `outer`.
    pub(crate) fn of(field: Option<&FieldDesc>, outer: Option<NumericRange>) -> Self {
        Self {
            field: field.and_then(|field| field.range),
            outer,
        }
    }

    /// The outer ranges of the field a wrapper wraps: those around the wrapper, and the
    /// range of the wrapper's own field.
    pub(crate) fn entering_wrapper(self) -> Option<NumericRange> {
        match (self.outer, self.field) {
            (Some(outer), Some(field)) => Some(outer.intersect(field)),
            (outer, field) => outer.or(field),
        }
    }

    fn check(self, contains: impl Fn(NumericRange) -> bool) -> Result<(), Refusal> {
        for range in [self.outer, self.field].into_iter().flatten() {
            if !contains(range) {
                return Err(Refusal::new(
                    ReflectError::OutOfRange,
                    Admitted::Range(range),
                ));
            }
        }
        Ok(())
    }

    /// Checks a signed integer.
    pub(crate) fn check_signed(self, value: i64) -> Result<(), Refusal> {
        self.check(|range| range.contains_signed(value))
    }

    /// Checks an unsigned integer.
    pub(crate) fn check_unsigned(self, value: u64) -> Result<(), Refusal> {
        self.check(|range| range.contains_unsigned(value))
    }

    /// The value a float field of `bits` keeps of `value`, checked: finite, and for 32
    /// bits, narrowed first, then compared to bounds narrowed the same way. Written by path
    /// and given as JSON, which has no infinity.
    pub(crate) fn check_float(self, bits: u8, value: f64) -> Result<FloatValue, Refusal> {
        self.check_width(bits, value, Infinities::Refused)
    }

    /// The same, an infinity given as such kept: read from a document that writes one (a
    /// scene), and put into the world from it. A range of the field, or of a wrapper around
    /// it, that does not hold the infinity refuses it; a finite float past the width of its
    /// field is no infinity, and stays refused; NaN stays refused.
    pub(crate) fn check_infinity(self, bits: u8, value: f64) -> Result<FloatValue, Refusal> {
        self.check_width(bits, value, Infinities::Kept)
    }

    /// The checks of `check_float` and `check_infinity`, infinities refused or kept.
    fn check_width(
        self,
        bits: u8,
        value: f64,
        infinities: Infinities,
    ) -> Result<FloatValue, Refusal> {
        let out_of_width = |max: f64| {
            Refusal::new(
                ReflectError::OutOfRange,
                Admitted::Range(NumericRange::Float { min: -max, max }),
            )
        };
        let kept_infinity = infinities == Infinities::Kept && value.is_infinite();
        if bits == BITS_32 {
            let narrow = narrow_to_f32(value);
            if !narrow.is_finite() && !kept_infinity {
                return Err(out_of_width(f64::from(f32::MAX)));
            }
            let ranges = Self {
                field: self.field.map(NumericRange::narrowed_to_f32),
                outer: self.outer.map(NumericRange::narrowed_to_f32),
            };
            ranges.check(|range| range.contains_float(f64::from(narrow)))?;
            Ok(FloatValue::Narrow(narrow))
        } else {
            if !value.is_finite() && !kept_infinity {
                return Err(out_of_width(f64::MAX));
            }
            self.check(|range| range.contains_float(value))?;
            Ok(FloatValue::Wide(value))
        }
    }
}

/// What a check does with an infinity given as such.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Infinities {
    /// Refused: a write by path, a value given as JSON.
    Refused,
    /// Kept, if the ranges hold it: a value read from a scene, and put into the world.
    Kept,
}

/// The value a float field keeps.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum FloatValue {
    /// A float of 64 bits.
    Wide(f64),
    /// A float of 32 bits.
    Narrow(f32),
}

/// Checks a count (of characters or items) against a length.
pub(crate) fn check_count(length: Option<LengthRange>, count: usize) -> Result<(), Refusal> {
    let Some(length) = length else {
        return Ok(());
    };
    let error = if usize::try_from(length.min).is_ok_and(|min| count < min) {
        ReflectError::TooShort
    } else if usize::try_from(length.max).is_ok_and(|max| count > max) {
        ReflectError::TooLong
    } else {
        return Ok(());
    };
    Err(Refusal::new(error, Admitted::Length(length)))
}

/// Checks a text: its length when it is the whole value, its pattern, and the form of a
/// key of text when its kind is one. A pattern outside the subset refuses every text
/// (`PatternUnsupported`), as does one too big for the checker (`PatternTooComplex`).
pub(crate) fn check_text(
    kind: ValueKind,
    length: Option<LengthRange>,
    pattern: Option<&'static str>,
    text: &str,
    patterns: &mut dyn PatternCache,
) -> Result<(), Refusal> {
    if kind == ValueKind::TextKey && !is_text_key(text) {
        return Err(Refusal::new(
            ReflectError::TextInvalid,
            Admitted::Form(TEXT_KEY_FORM),
        ));
    }
    // The characters are counted only when a length bounds them.
    if length.is_some() {
        check_count(length, text.chars().count())?;
    }
    let Some(pattern) = pattern else {
        return Ok(());
    };
    match patterns.matches(pattern, text) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Refusal::new(
            ReflectError::PatternMismatch,
            Admitted::Pattern(pattern),
        )),
        Err(PatternError::Unsupported) => Err(Refusal::new(
            ReflectError::PatternUnsupported,
            Admitted::Pattern(pattern),
        )),
        Err(PatternError::TooComplex) => Err(Refusal::new(
            ReflectError::PatternTooComplex,
            Admitted::Pattern(pattern),
        )),
    }
}

/// Checks `value` against the bounds of `field`, and every field of a composite inside it
/// against its own bounds. Allocates nothing: the walk recurses on the stack, and a
/// pattern is compiled there once for the texts that follow it.
///
/// A float that is not finite is refused: this is the check of a write by path and of a
/// value given as JSON, which has no infinity.
pub fn check_bounds(field: &FieldDesc, value: &dyn Reflect) -> Result<(), ReflectError> {
    check_bounds_of(field, value, Infinities::Refused)
}

/// The same check, an infinity kept wherever the ranges hold it: what a value read from a
/// scene, which keeps its infinities, is checked with on its way into the world. NaN and a
/// position in the world that is not finite stay refused.
pub fn check_bounds_keeping_infinities(
    field: &FieldDesc,
    value: &dyn Reflect,
) -> Result<(), ReflectError> {
    check_bounds_of(field, value, Infinities::Kept)
}

/// `check_bounds`, with infinities refused or kept.
fn check_bounds_of(
    field: &FieldDesc,
    value: &dyn Reflect,
    infinities: Infinities,
) -> Result<(), ReflectError> {
    // The patterns are prepared at the first one met, not for a value that has none.
    check_bounds_with(field, value, infinities, &mut LazyKeptPatterns::new())
}

/// `check_bounds_of`, with the patterns `patterns`.
fn check_bounds_with(
    field: &FieldDesc,
    value: &dyn Reflect,
    infinities: Infinities,
    patterns: &mut LazyKeptPatterns,
) -> Result<(), ReflectError> {
    check_value(Bounds::of_field(field, None, infinities), value, patterns)
        .map_err(|refusal| refusal.error)
}

/// The bounds that apply to one value.
#[derive(Clone, Copy)]
struct Bounds {
    ranges: Ranges,
    /// The length, for the whole value of the field only.
    length: Option<LengthRange>,
    pattern: Option<&'static str>,
    /// The refinement of the scalars of the value (`text_key`).
    refinement: ValueKind,
    /// What an infinity given as such meets.
    infinities: Infinities,
}

impl Bounds {
    fn of_field(field: &FieldDesc, outer: Option<NumericRange>, infinities: Infinities) -> Self {
        Self {
            ranges: Ranges::of(Some(field), outer),
            length: field.length,
            pattern: field.pattern,
            refinement: field.item_kind,
            infinities,
        }
    }
}

/// Checks one value, then what it holds.
fn check_value(
    bounds: Bounds,
    value: &dyn Reflect,
    patterns: &mut LazyKeptPatterns,
) -> Result<(), Refusal> {
    let desc = value.type_desc();
    match (desc.kind, desc.value_kind) {
        (TypeKind::Opaque, ValueKind::Optional) => match value.field(0) {
            Some(inner) => check_value(bounds, inner, patterns),
            None => Ok(()),
        },
        (TypeKind::Opaque, ValueKind::List { .. }) => {
            let count = value.item_count();
            check_count(bounds.length, count)?;
            let items = Bounds {
                length: None,
                ..bounds
            };
            // Items read whole: one walk of the list gives them all.
            if let Some(item) = desc.item().map(FieldDesc::type_desc)
                && matches!(item.kind, TypeKind::Opaque)
                && !matches!(
                    item.value_kind,
                    ValueKind::Optional | ValueKind::List { .. }
                )
            {
                return check_scalars(items, item.value_kind, value, patterns);
            }
            for index in 0..count {
                if let Some(item) = value.field(index) {
                    check_value(items, item, patterns)?;
                }
            }
            Ok(())
        }
        (TypeKind::Opaque, kind) => check_scalars(bounds, kind, value, patterns),
        (TypeKind::Tuple, _) if desc.is_wrapper() => match (desc.fields.first(), value.field(0)) {
            (Some(field), Some(inner)) => check_value(
                Bounds::of_field(field, bounds.ranges.entering_wrapper(), bounds.infinities),
                inner,
                patterns,
            ),
            _ => Ok(()),
        },
        (TypeKind::Struct | TypeKind::Tuple, _) => {
            check_fields(desc.fields, value, bounds.infinities, patterns)
        }
        (TypeKind::Enum, _) => {
            let fields = value
                .variant_rank()
                .and_then(|rank| desc.variants.get(rank))
                .map_or(&[][..], |variant| variant.fields);
            check_fields(fields, value, bounds.infinities, patterns)
        }
    }
}

/// Checks the scalars of kind `kind` a walk of `value` gives: one scalar, or the items of a
/// list of them.
fn check_scalars(
    bounds: Bounds,
    kind: ValueKind,
    value: &dyn Reflect,
    patterns: &mut LazyKeptPatterns,
) -> Result<(), Refusal> {
    let mut scalar = ScalarCheck {
        bounds,
        kind: kind.refined_by(bounds.refinement),
        patterns,
        result: Ok(()),
    };
    value.visit(&mut scalar);
    scalar.result
}

/// Checks each field of a composite against its own bounds.
fn check_fields(
    fields: &'static [FieldDesc],
    value: &dyn Reflect,
    infinities: Infinities,
    patterns: &mut LazyKeptPatterns,
) -> Result<(), Refusal> {
    for (rank, field) in fields.iter().enumerate() {
        if let Some(child) = value.field(rank) {
            check_value(Bounds::of_field(field, None, infinities), child, patterns)?;
        }
    }
    Ok(())
}

/// Checks the scalars a walk gives, until the first refused: past it, nothing is checked.
struct ScalarCheck<'p> {
    bounds: Bounds,
    kind: ValueKind,
    patterns: &'p mut dyn PatternCache,
    result: Result<(), Refusal>,
}

impl ScalarCheck<'_> {
    fn record(&mut self, result: Result<(), Refusal>) {
        if self.result.is_ok() {
            self.result = result;
        }
    }

    /// Whether a scalar was refused already.
    fn refused(&self) -> bool {
        self.result.is_err()
    }

    fn check_text_value(&mut self, text: &str) {
        if self.refused() {
            return;
        }
        let checked = check_text(
            self.kind,
            self.bounds.length,
            self.bounds.pattern,
            text,
            self.patterns,
        );
        self.record(checked);
    }

    fn check_float_value(&mut self, value: f64, bits: u8) {
        let checked = self
            .bounds
            .ranges
            .check_width(bits, value, self.bounds.infinities);
        self.record(checked.map(|_| ()));
    }
}

impl ValueVisitor for ScalarCheck<'_> {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {}
    fn variant(&mut self, _variant: &'static VariantDesc, _rank: usize) {}
    fn field(&mut self, _field: &'static FieldDesc, _rank: usize) {}
    fn end_composite(&mut self) {}
    fn begin_list(&mut self, _count: usize) {}
    fn end_list(&mut self) {}
    fn none(&mut self) {}
    fn bool(&mut self, _value: bool) {}
    fn signed(&mut self, value: i64, _bits: u8) {
        let checked = self.bounds.ranges.check_signed(value);
        self.record(checked);
    }
    fn unsigned(&mut self, value: u64, _bits: u8) {
        let checked = self.bounds.ranges.check_unsigned(value);
        self.record(checked);
    }
    fn float(&mut self, value: f64, bits: u8) {
        self.check_float_value(value, bits);
    }
    fn text(&mut self, value: &str) {
        self.check_text_value(value);
    }
    fn name(&mut self, value: &str) {
        self.check_text_value(value);
    }
    fn stable_id(&mut self, _value: StableId) {}
    fn entity(&mut self, _value: RawHandle) {}
    fn world_position(&mut self, value: [f64; t3dd_math::AXES]) {
        // A position in the world stays finite, whatever its field may hold.
        for coordinate in value {
            let checked = self.bounds.ranges.check_float(BITS_64, coordinate);
            self.record(checked.map(|_| ()));
        }
    }
    fn asset_ref(&mut self, _value: AssetId) {}
    fn rate(&mut self, _value: Rate) {}
    fn timecode(&mut self, _value: Timecode, _format: Option<TimecodeFormat>) {}
    fn cell_key(&mut self, _value: CellCoords) {}
    fn text_key(&mut self, value: &str) {
        self.kind = ValueKind::TextKey;
        self.check_text_value(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts the searches of a pattern, all found.
    struct CountedSearches(usize);

    impl PatternCache for CountedSearches {
        fn matches(&mut self, _pattern: &'static str, _text: &str) -> Result<bool, PatternError> {
            self.0 += 1;
            Ok(true)
        }
    }

    #[test]
    fn a_walk_checks_nothing_past_its_first_refusal() {
        let mut searches = CountedSearches(0);
        let mut scalar = ScalarCheck {
            bounds: Bounds {
                ranges: Ranges {
                    field: Some(NumericRange::Unsigned { min: 0, max: 9 }),
                    outer: None,
                },
                length: Some(LengthRange { min: 0, max: 3 }),
                pattern: Some("^a"),
                refinement: ValueKind::Text,
                infinities: Infinities::Refused,
            },
            kind: ValueKind::Text,
            patterns: &mut searches,
            result: Ok(()),
        };
        scalar.text("abc");
        // Too long: refused before its pattern; nothing after it is searched or checked.
        scalar.text("abcd");
        for _ in 0..100 {
            scalar.text("abc");
            scalar.unsigned(99, BITS_64);
            scalar.signed(-1, BITS_64);
            scalar.float(f64::NAN, BITS_64);
        }
        assert_eq!(
            scalar.result.map_err(|refusal| refusal.error),
            Err(ReflectError::TooLong)
        );
        assert_eq!(searches.0, 1);
    }

    #[test]
    fn counts_and_texts() {
        let length = Some(LengthRange { min: 2, max: 3 });
        assert_eq!(
            check_count(length, 1).map_err(|refusal| refusal.error),
            Err(ReflectError::TooShort)
        );
        assert_eq!(
            check_count(length, 4).map_err(|refusal| refusal.error),
            Err(ReflectError::TooLong)
        );
        assert!(check_count(length, 3).is_ok() && check_count(None, 99).is_ok());
        let mut patterns = crate::pattern::KeptPatterns::default();
        let mut text = |kind, pattern, value| {
            check_text(kind, None, pattern, value, &mut patterns).map_err(|refusal| refusal.error)
        };
        assert_eq!(text(ValueKind::Text, Some("^a"), "abc"), Ok(()));
        assert_eq!(
            text(ValueKind::Text, Some("^a"), "bc"),
            Err(ReflectError::PatternMismatch)
        );
        // A pattern outside the subset refuses every text, and says why.
        assert_eq!(
            text(ValueKind::Text, Some("\\b"), "bc"),
            Err(ReflectError::PatternUnsupported)
        );
        assert_eq!(
            text(ValueKind::TextKey, None, "Press start"),
            Err(ReflectError::TextInvalid)
        );
        assert_eq!(text(ValueKind::TextKey, None, "menu.start"), Ok(()));
    }

    #[test]
    fn floats_are_finite_and_narrowed_before_their_check() {
        let ranges = Ranges {
            field: Some(NumericRange::Float { min: 0.0, max: 0.1 }),
            outer: None,
        };
        // 0.1 as a 32-bit float is just above 0.1: the bound narrowed the same way keeps it.
        assert_eq!(
            ranges.check_float(BITS_32, 0.1),
            Ok(FloatValue::Narrow(0.1))
        );
        for refused in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                Ranges::default()
                    .check_float(BITS_64, refused)
                    .map_err(|refusal| refusal.error),
                Err(ReflectError::OutOfRange)
            );
        }
        assert_eq!(
            Ranges::default()
                .check_float(BITS_32, 1e39)
                .map_err(|refusal| refusal.error),
            Err(ReflectError::OutOfRange)
        );
        // An infinity given as such is kept at either width, unless a range leaves it out; a
        // finite float past 32 bits is no infinity; NaN stays refused.
        for bits in [BITS_32, BITS_64] {
            for infinity in [f64::INFINITY, f64::NEG_INFINITY] {
                let kept = Ranges::default().check_infinity(bits, infinity);
                assert!(
                    matches!(kept, Ok(FloatValue::Narrow(value)) if f64::from(value) == infinity)
                        || matches!(kept, Ok(FloatValue::Wide(value)) if value == infinity),
                    "{bits} {infinity}"
                );
                assert_eq!(
                    ranges
                        .check_infinity(bits, infinity)
                        .map_err(|refusal| refusal.error),
                    Err(ReflectError::OutOfRange)
                );
            }
            assert!(Ranges::default().check_infinity(bits, f64::NAN).is_err());
        }
        assert!(Ranges::default().check_infinity(BITS_32, 1e39).is_err());
        let open_above = Ranges {
            field: Some(NumericRange::Float {
                min: 0.0,
                max: f64::INFINITY,
            }),
            outer: None,
        };
        assert_eq!(
            open_above.check_infinity(BITS_32, f64::INFINITY),
            Ok(FloatValue::Narrow(f32::INFINITY))
        );
        let wrapped = Ranges {
            field: Some(NumericRange::Unsigned { min: 0, max: 100 }),
            outer: Some(NumericRange::Unsigned { min: 0, max: 10 }),
        };
        assert!(wrapped.check_unsigned(10).is_ok() && wrapped.check_unsigned(11).is_err());
    }

    /// Two texts, each with its own pattern.
    #[derive(Default, crate::Reflect)]
    #[reflect(name = "test.two_patterns", crate = "crate")]
    struct TwoPatterns {
        #[reflect(pattern = "^a")]
        first: String,
        #[reflect(pattern = "^b")]
        second: String,
    }

    /// Checks `value` as the whole value of `field`, with the patterns `patterns`.
    fn checked(
        field: &FieldDesc,
        value: &dyn Reflect,
        patterns: &mut LazyKeptPatterns,
    ) -> Result<(), ReflectError> {
        check_bounds_with(field, value, Infinities::Refused, patterns)
    }

    #[test]
    fn a_check_prepares_its_patterns_only_at_the_first_one() {
        let mut patterns = LazyKeptPatterns::new();
        let plain = FieldDesc::of::<String>("plain");
        assert_eq!(
            checked(&plain, &String::from("any text"), &mut patterns),
            Ok(())
        );
        let count = FieldDesc::of::<u32>("count");
        assert_eq!(checked(&count, &7_u32, &mut patterns), Ok(()));
        assert!(
            !patterns.is_prepared(),
            "a value without pattern prepares nothing"
        );
        // One walk that meets two patterns prepares once, and keeps both.
        let two = TwoPatterns {
            first: String::from("a1"),
            second: String::from("b2"),
        };
        let field = FieldDesc::of::<TwoPatterns>("two");
        assert_eq!(checked(&field, &two, &mut patterns), Ok(()));
        assert!(patterns.is_prepared());
        // Both, unless the build keeps fewer.
        let both = 2.min(crate::PATTERN_KEPT_ON_STACK);
        assert_eq!(patterns.kept_count(), both);
        let wrong = TwoPatterns {
            first: String::from("a1"),
            second: String::from("c2"),
        };
        assert_eq!(
            checked(&field, &wrong, &mut patterns),
            Err(ReflectError::PatternMismatch)
        );
        assert_eq!(patterns.kept_count(), both);
    }

    /// Fixed (standard): what the standard library keeps of the stack of every thread it starts
    /// on Windows, to handle a stack overflow: `SetThreadStackGuarantee(0x5000)`, in
    /// `reserve_stack` of `library/std/src/sys/pal/windows/stack_overflow.rs`, at the tag
    /// 1.100.0.
    #[cfg(windows)]
    const STD_STACK_GUARANTEE: usize = 0x5000;

    /// Fixed (standard): the guard page of a stack on Windows, the last page of its reserve,
    /// never given to the thread: a page of 4 KiB, on x86-64 and ARM64. Source: "Thread Stack
    /// Size", in the documentation of Microsoft: the stack grows up to its reserved size minus
    /// one page, used as a guard page.
    #[cfg(windows)]
    const STACK_GUARD_PAGE: usize = 0x1000;

    /// What the platform keeps of the stack of a thread, beyond what a check may take: on
    /// Windows, the guarantee of the standard library and the guard page.
    #[cfg(windows)]
    const STACK_KEPT_BY_PLATFORM: usize = STD_STACK_GUARANTEE + STACK_GUARD_PAGE;

    /// What the platform keeps of the stack of a thread, beyond what a check may take: nothing,
    /// outside Windows.
    #[cfg(not(windows))]
    const STACK_KEPT_BY_PLATFORM: usize = 0;

    /// A check at its worst fits the stack room of its build. The room is what a check may
    /// take, not the whole stack of a thread: the thread is given the room and what the
    /// platform keeps of a thread stack for itself, so that the test fails only when the check
    /// takes more than its room.
    #[test]
    fn a_check_at_its_worst_fits_the_stack_room_of_its_build() {
        use std::sync::LazyLock;

        use crate::pattern::{
            PATTERN_INTERVAL_CAPACITY, PATTERN_KEPT_ON_STACK, PATTERN_PROGRAM_CAPACITY,
            PATTERN_STACK_ROOM_BYTES,
        };
        // The longest pattern the capacities admit: a class of every interval, then as many
        // characters as the program holds beside the class and the end. As many copies as the
        // check keeps, and one more, each its own text (a kept pattern is known by its text's
        // place): the oldest goes, and is compiled again.
        static LONGEST: LazyLock<Vec<String>> = LazyLock::new(|| {
            (0..=PATTERN_KEPT_ON_STACK)
                .map(|_| {
                    format!(
                        "[{}]a{{{}}}",
                        "a".repeat(PATTERN_INTERVAL_CAPACITY),
                        PATTERN_PROGRAM_CAPACITY - 2
                    )
                })
                .collect()
        });
        for longest in LONGEST.iter() {
            assert_eq!(crate::pattern_is_supported(longest), Ok(()));
        }
        let fields: Vec<FieldDesc> = LONGEST
            .iter()
            .map(|longest| FieldDesc::of::<String>("text").with_pattern(longest))
            .collect();
        let text = String::from("b");
        let checks = std::thread::Builder::new()
            .stack_size(PATTERN_STACK_ROOM_BYTES + STACK_KEPT_BY_PLATFORM)
            .spawn(move || {
                let mut patterns = LazyKeptPatterns::new();
                for _ in 0..2 {
                    for field in &fields {
                        let checked = checked(field, &text, &mut patterns);
                        if checked != Err(ReflectError::PatternMismatch) {
                            return checked;
                        }
                    }
                }
                Ok(())
            });
        let joined = checks.map(|thread| thread.join());
        assert!(matches!(joined, Ok(Ok(Ok(())))), "{joined:?}");
    }
}
