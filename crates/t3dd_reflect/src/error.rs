//! The errors of the reflection and their stable codes, in the domain `ecs`.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::pattern_syntax::{PATTERN_ROOM_TEXT, PATTERN_TOO_BIG_TEXT, Refusal};

/// The codes of the reflection, in the domain `ecs` that owns it: a closed list, and `ALL`
/// holds it.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// A value of another kind than the field holds: a text for a number, a float for
        /// an integer, a list for a table.
        pub TYPE_MISMATCH = "ecs.reflect_type_mismatch"
    );
    t3dd_base::error_code!(
        /// A field, a variant or a rank that the type does not have, or a variant that is
        /// not the current one.
        pub NO_SUCH_FIELD = "ecs.reflect_no_such_field"
    );
    t3dd_base::error_code!(
        /// A number outside the declared range, or outside what its type holds.
        pub OUT_OF_RANGE = "ecs.reflect_out_of_range"
    );
    t3dd_base::error_code!(
        /// A text or a list longer than its declared length.
        pub TOO_LONG = "ecs.reflect_too_long"
    );
    t3dd_base::error_code!(
        /// A text or a list shorter than its declared length.
        pub TOO_SHORT = "ecs.reflect_too_short"
    );
    t3dd_base::error_code!(
        /// A text that does not match the pattern of its field.
        pub PATTERN_MISMATCH = "ecs.reflect_pattern_mismatch"
    );
    t3dd_base::error_code!(
        /// A text that is not a valid form of its kind: a rate, a time code, an identity.
        pub TEXT_INVALID = "ecs.reflect_text_invalid"
    );
    t3dd_base::error_code!(
        /// A write to a field declared read-only.
        pub READ_ONLY = "ecs.reflect_read_only"
    );
    t3dd_base::error_code!(
        /// A path to a field longer than a field path holds (a recursive type only).
        pub PATH_TOO_LONG = "ecs.reflect_path_too_long"
    );
    t3dd_base::error_code!(
        /// An item or a variant to create, of a type that has no starting value.
        pub NO_DEFAULT = "ecs.reflect_no_default"
    );
    t3dd_base::error_code!(
        /// The same field given twice in one table.
        pub DUPLICATE_FIELD = "ecs.reflect_duplicate_field"
    );
    t3dd_base::error_code!(
        /// An event out of its place: a key outside a table, an end without a start, a value
        /// after the whole value.
        pub UNEXPECTED_EVENT = "ecs.reflect_unexpected_event"
    );
    t3dd_base::error_code!(
        /// The pattern of a field is outside the subset this crate checks: a descriptor
        /// written by hand with a pattern the derivation would have refused.
        pub PATTERN_UNSUPPORTED = "ecs.reflect_pattern_unsupported"
    );
    t3dd_base::error_code!(
        /// The pattern of a field is too big for the checker, once its repetitions are
        /// unrolled: a descriptor written by hand with a pattern the derivation would have
        /// refused.
        pub PATTERN_TOO_COMPLEX = "ecs.reflect_pattern_too_complex"
    );

    /// Every code of the reflection.
    pub static ALL: &[&ErrorCode] = &[
        &TYPE_MISMATCH,
        &NO_SUCH_FIELD,
        &OUT_OF_RANGE,
        &TOO_LONG,
        &TOO_SHORT,
        &PATTERN_MISMATCH,
        &TEXT_INVALID,
        &READ_ONLY,
        &PATH_TOO_LONG,
        &NO_DEFAULT,
        &DUPLICATE_FIELD,
        &UNEXPECTED_EVENT,
        &PATTERN_UNSUPPORTED,
        &PATTERN_TOO_COMPLEX,
    ];
}

/// What the reflection refuses. Small and `Copy`: it never allocates. The reader adds the
/// path of the field, its span and what the field admits (`ReadError`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReflectError {
    /// `ecs.reflect_type_mismatch`.
    TypeMismatch,
    /// `ecs.reflect_no_such_field`.
    NoSuchField,
    /// `ecs.reflect_out_of_range`.
    OutOfRange,
    /// `ecs.reflect_too_long`.
    TooLong,
    /// `ecs.reflect_too_short`.
    TooShort,
    /// `ecs.reflect_pattern_mismatch`.
    PatternMismatch,
    /// `ecs.reflect_text_invalid`.
    TextInvalid,
    /// `ecs.reflect_read_only`.
    ReadOnly,
    /// `ecs.reflect_path_too_long`.
    PathTooLong,
    /// `ecs.reflect_no_default`.
    NoDefault,
    /// `ecs.reflect_duplicate_field`.
    DuplicateField,
    /// `ecs.reflect_unexpected_event`.
    UnexpectedEvent,
    /// `ecs.reflect_pattern_unsupported`.
    PatternUnsupported,
    /// `ecs.reflect_pattern_too_complex`.
    PatternTooComplex,
}

impl HasErrorCode for ReflectError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::TypeMismatch => codes::TYPE_MISMATCH,
            Self::NoSuchField => codes::NO_SUCH_FIELD,
            Self::OutOfRange => codes::OUT_OF_RANGE,
            Self::TooLong => codes::TOO_LONG,
            Self::TooShort => codes::TOO_SHORT,
            Self::PatternMismatch => codes::PATTERN_MISMATCH,
            Self::TextInvalid => codes::TEXT_INVALID,
            Self::ReadOnly => codes::READ_ONLY,
            Self::PathTooLong => codes::PATH_TOO_LONG,
            Self::NoDefault => codes::NO_DEFAULT,
            Self::DuplicateField => codes::DUPLICATE_FIELD,
            Self::UnexpectedEvent => codes::UNEXPECTED_EVENT,
            Self::PatternUnsupported => codes::PATTERN_UNSUPPORTED,
            Self::PatternTooComplex => codes::PATTERN_TOO_COMPLEX,
        }
    }
}

/// The opening of the reason of a pattern too big: what it names, before what the refusal says
/// of it.
const TOO_COMPLEX_OPENING: &str = "the pattern of the field ";

/// The reason of a pattern too big: its opening, what the refusal says of it, then the room
/// this build holds and the build settings that raise it, the sentence of the derivation.
const TOO_COMPLEX: Refusal<
    { TOO_COMPLEX_OPENING.len() + PATTERN_TOO_BIG_TEXT.len() + PATTERN_ROOM_TEXT.len() },
> = Refusal::new()
    .text(TOO_COMPLEX_OPENING)
    .text(PATTERN_TOO_BIG_TEXT)
    .text(PATTERN_ROOM_TEXT);

impl ReflectError {
    /// What went wrong, in a sentence without the field.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::TypeMismatch => "the value is not of the kind the field holds",
            Self::NoSuchField => "the type has no such field or variant",
            Self::OutOfRange => "the number is outside the range the field admits",
            Self::TooLong => "the value is longer than the field admits",
            Self::TooShort => "the value is shorter than the field admits",
            Self::PatternMismatch => "the text does not match the pattern of the field",
            Self::TextInvalid => "the text is not a valid form of its kind",
            Self::ReadOnly => "the field is read-only",
            Self::PathTooLong => "the path to the field is longer than a field path holds",
            Self::NoDefault => "the type has no starting value to create an item from",
            Self::DuplicateField => "the field is given twice",
            Self::UnexpectedEvent => "the value is not where a value of this shape can be",
            Self::PatternUnsupported => {
                "the pattern of the field is outside the subset the reflection checks"
            }
            Self::PatternTooComplex => TOO_COMPLEX.as_str(),
        }
    }
}

impl fmt::Display for ReflectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.reason())
    }
}

impl std::error::Error for ReflectError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_listed_and_distinct() {
        let all = [
            ReflectError::TypeMismatch,
            ReflectError::NoSuchField,
            ReflectError::OutOfRange,
            ReflectError::TooLong,
            ReflectError::TooShort,
            ReflectError::PatternMismatch,
            ReflectError::TextInvalid,
            ReflectError::ReadOnly,
            ReflectError::PathTooLong,
            ReflectError::NoDefault,
            ReflectError::DuplicateField,
            ReflectError::UnexpectedEvent,
            ReflectError::PatternUnsupported,
            ReflectError::PatternTooComplex,
        ];
        assert_eq!(all.len(), codes::ALL.len());
        for (error, code) in all.iter().zip(codes::ALL) {
            assert_eq!(error.code(), **code);
            assert_eq!(error.code().domain(), "ecs");
            assert!(!error.to_string().is_empty());
        }
    }

    #[test]
    fn a_pattern_too_big_names_the_settings_to_raise() {
        use crate::{PATTERN_INTERVAL_CAPACITY, PATTERN_PROGRAM_CAPACITY};
        assert_eq!(
            ReflectError::PatternTooComplex.to_string(),
            format!(
                "the pattern of the field is too big for the checker once its repetitions are \
                 unrolled: this build holds {PATTERN_PROGRAM_CAPACITY} instructions (the build \
                 setting reflect.pattern.program_capacity, T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY) \
                 and {PATTERN_INTERVAL_CAPACITY} intervals (reflect.pattern.interval_capacity, \
                 T3DD_REFLECT_PATTERN_INTERVAL_CAPACITY), which a project may raise; a loop of \
                 more than 32767 instructions is refused whatever the room"
            )
        );
    }
}
