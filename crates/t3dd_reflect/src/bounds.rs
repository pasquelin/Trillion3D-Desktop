//! The bounds of a field, checked against a value: the range of a number, the length of a
//! text or a list, the pattern of a text. `length` applies to the value of the field
//! itself (the characters of a text, the items of a list); `range` and `pattern` apply to
//! every number and every text of the value, items of a list included.

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};

use crate::cell::CellCoords;
use crate::desc::{FieldDesc, LengthRange, NumericRange, TypeDesc, ValueKind, VariantDesc};
use crate::error::ReflectError;
use crate::pattern::pattern_matches;
use crate::reflect::Reflect;
use crate::visit::ValueVisitor;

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

/// Checks a number against a range, by the test `contains` of its kind.
fn check_range(
    range: Option<NumericRange>,
    contains: impl FnOnce(NumericRange) -> bool,
) -> Result<(), Refusal> {
    match range {
        Some(range) if !contains(range) => Err(Refusal::new(
            ReflectError::OutOfRange,
            Admitted::Range(range),
        )),
        _ => Ok(()),
    }
}

/// Checks a signed integer against a range.
pub(crate) fn check_signed(range: Option<NumericRange>, value: i64) -> Result<(), Refusal> {
    check_range(range, |range| range.contains_signed(value))
}

/// Checks an unsigned integer against a range.
pub(crate) fn check_unsigned(range: Option<NumericRange>, value: u64) -> Result<(), Refusal> {
    check_range(range, |range| range.contains_unsigned(value))
}

/// Checks a float against a range.
pub(crate) fn check_float(range: Option<NumericRange>, value: f64) -> Result<(), Refusal> {
    check_range(range, |range| range.contains_float(value))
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

/// Checks a text against a pattern; a pattern outside the subset refuses every text.
pub(crate) fn check_pattern(pattern: Option<&'static str>, text: &str) -> Result<(), Refusal> {
    match pattern {
        Some(pattern) if pattern_matches(pattern, text) != Ok(true) => Err(Refusal::new(
            ReflectError::PatternMismatch,
            Admitted::Pattern(pattern),
        )),
        _ => Ok(()),
    }
}

/// Checks a text that is the whole value of `field`: its length and its pattern.
pub(crate) fn check_text(field: Option<&FieldDesc>, text: &str) -> Result<(), Refusal> {
    let Some(field) = field else {
        return Ok(());
    };
    // The characters are counted only when a length bounds them.
    if field.length.is_some() {
        check_count(field.length, text.chars().count())?;
    }
    check_pattern(field.pattern, text)
}

/// Checks `value` against the bounds of `field`. Allocates nothing.
pub fn check_bounds(field: &FieldDesc, value: &dyn Reflect) -> Result<(), ReflectError> {
    let mut visitor = BoundsVisitor {
        field,
        started: false,
        composites: 0,
        refusal: None,
    };
    value.visit(&mut visitor);
    visitor.refusal.map_or(Ok(()), |refusal| Err(refusal.error))
}

/// Checks the scalars a walk meets.
struct BoundsVisitor<'f> {
    field: &'f FieldDesc,
    /// Whether the value of the field itself has been seen: what follows is inside it.
    started: bool,
    /// The composites open: their fields have their own bounds.
    composites: usize,
    refusal: Option<Refusal>,
}

impl BoundsVisitor<'_> {
    /// Records the first refusal of a check, for a scalar outside any composite.
    fn check(&mut self, check: impl FnOnce(&FieldDesc, bool) -> Result<(), Refusal>) {
        let whole = !self.started;
        self.started = true;
        if self.composites == 0
            && self.refusal.is_none()
            && let Err(refusal) = check(self.field, whole)
        {
            self.refusal = Some(refusal);
        }
    }

    fn check_text_value(&mut self, text: &str) {
        self.check(|field, whole| {
            if whole {
                check_text(Some(field), text)
            } else {
                check_pattern(field.pattern, text)
            }
        });
    }
}

impl ValueVisitor for BoundsVisitor<'_> {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {
        self.started = true;
        self.composites += 1;
    }
    fn variant(&mut self, _variant: &'static VariantDesc, _rank: usize) {}
    fn field(&mut self, _field: &'static FieldDesc, _rank: usize) {}
    fn end_composite(&mut self) {
        self.composites = self.composites.saturating_sub(1);
    }
    fn begin_list(&mut self, count: usize) {
        self.check(|field, whole| {
            if whole {
                check_count(field.length, count)
            } else {
                Ok(())
            }
        });
    }
    fn end_list(&mut self) {}
    fn none(&mut self) {
        self.started = true;
    }
    fn bool(&mut self, _value: bool) {
        self.started = true;
    }
    fn signed(&mut self, value: i64, _bits: u8) {
        self.check(|field, _| check_signed(field.range, value));
    }
    fn unsigned(&mut self, value: u64, _bits: u8) {
        self.check(|field, _| check_unsigned(field.range, value));
    }
    fn float(&mut self, value: f64, _bits: u8) {
        self.check(|field, _| check_float(field.range, value));
    }
    fn text(&mut self, value: &str) {
        self.check_text_value(value);
    }
    fn name(&mut self, value: &str) {
        self.check_text_value(value);
    }
    fn stable_id(&mut self, _value: StableId) {
        self.started = true;
    }
    fn entity(&mut self, _value: RawHandle) {
        self.started = true;
    }
    fn world_position(&mut self, value: [f64; 3]) {
        for coordinate in value {
            self.check(|field, _| check_float(field.range, coordinate));
        }
    }
    fn asset_ref(&mut self, _value: AssetId) {
        self.started = true;
    }
    fn rate(&mut self, _value: Rate) {
        self.started = true;
    }
    fn timecode(&mut self, _value: Timecode, _format: Option<TimecodeFormat>) {
        self.started = true;
    }
    fn cell_key(&mut self, _value: CellCoords) {
        self.started = true;
    }
    fn text_key(&mut self, value: &str) {
        self.check_text_value(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(check_pattern(Some("^a"), "abc").is_ok());
        assert_eq!(
            check_pattern(Some("^a"), "bc").map_err(|refusal| refusal.admitted),
            Err(Admitted::Pattern("^a"))
        );
        // A pattern outside the subset refuses every text.
        assert!(check_pattern(Some("\\b"), "bc").is_err());
    }
}
