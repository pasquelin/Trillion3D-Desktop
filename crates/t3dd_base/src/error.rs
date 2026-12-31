//! Stable error codes, `domain.reason`, and the errors of this crate.

use core::fmt;

use crate::extension::{ExtensionApiRange, ExtensionApiVersion};
use crate::label::is_dotted_name;
use crate::rate::Rate;

/// A stable error code: lower `snake_case` segments joined by dots, at least two, the
/// first naming the domain (`memory.pool_full`, `command.not_found`). A code never changes
/// meaning, and a retired code is never reused. A code is declared once, by the
/// `error_code!` macro, with the commands of the module that owns its domain.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ErrorCode(&'static str);

impl ErrorCode {
    /// Declares a code. Prefer the `error_code!` macro, which makes a static of it.
    ///
    /// # Panics
    ///
    /// When `text` breaks the grammar of a code. In the initializer of a static, as
    /// `error_code!` writes it, that panic is a compile error.
    pub const fn declare(text: &'static str) -> Self {
        assert!(
            is_valid_error_code(text),
            "an error code is lower snake_case segments joined by dots, at least two: `domain.reason`"
        );
        Self(text)
    }

    /// The text of the code.
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// The domain of the code: its first segment.
    pub fn domain(self) -> &'static str {
        self.0.split_once('.').map_or(self.0, |(domain, _)| domain)
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl fmt::Debug for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ErrorCode({})", self.0)
    }
}

/// Whether `text` follows the grammar of an error code: segments of `[a-z][a-z0-9_]*`,
/// joined by single dots, at least two of them: a name of the engine joined by dots.
pub const fn is_valid_error_code(text: &str) -> bool {
    is_dotted_name(text)
}

/// Declares an error code as a static, checked against the grammar at compile time:
///
/// ```
/// t3dd_base::error_code!(pub POOL_FULL = "memory.pool_full");
/// assert_eq!(POOL_FULL.domain(), "memory");
/// ```
#[macro_export]
macro_rules! error_code {
    ($(#[$meta:meta])* $vis:vis $name:ident = $text:literal) => {
        $(#[$meta])*
        #[doc = concat!("Error code `", $text, "`.")]
        $vis static $name: $crate::ErrorCode = $crate::ErrorCode::declare($text);
    };
}

/// A list of codes with the description of each: `about[i]` is the documentation comment of
/// `codes[i]`, its lines joined by line breaks, as written (the blank that starts each line is
/// taken off by whoever builds a table of them). Made by `error_codes!`, never by hand.
#[derive(Debug)]
pub struct CodeList {
    /// The codes, in the order of their declaration.
    pub codes: &'static [&'static ErrorCode],
    /// The description of each code, at the same rank.
    pub about: &'static [&'static str],
}

impl CodeList {
    /// The number of `code` in an event, which carries words and no text: its rank in this list
    /// plus one, 0 for a code of another list. A new code goes to the end of its list: no number
    /// published moves.
    pub fn number_of(&self, code: ErrorCode) -> u64 {
        self.codes
            .iter()
            .zip(1_u64..)
            .find_map(|(known, number)| (**known == code).then_some(number))
            .unwrap_or(0)
    }
}

/// Declares a list of error codes, each with its documentation comment (at least one line:
/// a code without one does not match), and the two lists of them: `ALL`, the codes in the
/// order of their declaration, and `LIST`, the same codes with their descriptions
/// (`CodeList`):
///
/// ```
/// t3dd_base::error_codes! {
///     /// The pool has no free block left.
///     pub POOL_FULL = "memory.pool_full";
/// }
/// assert_eq!(ALL.len(), 1);
/// assert_eq!(LIST.about[0], " The pool has no free block left.");
/// ```
///
/// Written `error_codes! { list NAME; ... }`, it makes only the `CodeList` named `NAME`: a
/// second list in the same module, outside `ALL` and `LIST`. Written
/// `error_codes! { codes NAME; ... }`, it makes only the list of the codes named `NAME`, without
/// their descriptions: the codes of a domain no host registers.
#[macro_export]
macro_rules! error_codes {
    (codes $all:ident; $(#[doc = $first:literal] $(#[doc = $more:literal])* $vis:vis $name:ident = $text:literal;)+) => {
        $($crate::error_code!(#[doc = $first] $(#[doc = $more])* $vis $name = $text);)+

        /// Every code of this list, in the order of its declaration.
        pub static $all: &[&$crate::ErrorCode] = &[$(&$name),+];
    };
    (list $list:ident; $(#[doc = $first:literal] $(#[doc = $more:literal])* $vis:vis $name:ident = $text:literal;)+) => {
        $($crate::error_code!(#[doc = $first] $(#[doc = $more])* $vis $name = $text);)+

        /// These codes, with their descriptions.
        pub static $list: $crate::CodeList = $crate::CodeList {
            codes: &[$(&$name),+],
            about: &[$(concat!($first $(, "\n", $more)*)),+],
        };
    };
    ($(#[doc = $first:literal] $(#[doc = $more:literal])* $vis:vis $name:ident = $text:literal;)+) => {
        $($crate::error_code!(#[doc = $first] $(#[doc = $more])* $vis $name = $text);)+

        /// Every code of this list, in the order of its declaration.
        pub static ALL: &[&$crate::ErrorCode] = &[$(&$name),+];

        /// Every code of this list, with its description.
        pub static LIST: $crate::CodeList = $crate::CodeList {
            codes: ALL,
            about: &[$(concat!($first $(, "\n", $more)*)),+],
        };
    };
}

/// An error that gives its stable code without allocating: the small `Copy` errors of the
/// hot functions of the engine.
pub trait HasErrorCode: Copy {
    /// The stable code of this error.
    fn code(&self) -> ErrorCode;
}

/// The codes of the domain `base`, owned by this crate: a closed list, and `ALL` holds it.
pub mod codes {

    crate::error_codes! {
        /// A text form could not be read: the error says which form was expected.
        pub TEXT_INVALID = "base.text_invalid";
        /// A rate of zero images per second, or a zero denominator.
        pub RATE_ZERO = "base.rate_zero";
        /// A rate written as a decimal number; the exact fraction is given as a hint.
        pub RATE_DECIMAL = "base.rate_decimal";
        /// A rate whose period is under one nanosecond: two images would share an instant.
        pub RATE_PERIOD_UNDER_NS = "base.rate_period_under_ns";
        /// A time code at a rate that gives no whole count of images per time code second,
        /// or more than 65535 of them.
        pub TIMECODE_RATE_INVALID = "base.timecode_rate_invalid";
        /// Dropped frame numbers asked at a rate other than 30000/1001 and 60000/1001.
        pub TIMECODE_DROP_FRAME_INVALID = "base.timecode_drop_frame_invalid";
        /// A time code field out of its range, or a count of days past 32 bits.
        pub TIMECODE_OUT_OF_RANGE = "base.timecode_out_of_range";
        /// A time code that names a frame number skipped by the drop-frame rule.
        pub TIMECODE_SKIPPED = "base.timecode_skipped";
        /// A short name outside `[a-z][a-z0-9_]*` or longer than 31 bytes; never truncated.
        pub NAME_KEY_INVALID = "base.name_key_invalid";
        /// A range of extension interface versions that holds no version.
        pub EXTENSION_API_RANGE_EMPTY = "base.extension_api_range_empty";
        /// An extension interface version outside the range an extension accepts.
        pub EXTENSION_API_OUT_OF_RANGE = "base.extension_api_out_of_range";
        /// A step that does not fit in a field path: refused, never cut in silence.
        pub FIELD_PATH_FULL = "base.field_path_full";
        /// A session seed whose highest bit is set: the seed of derived identities, never a
        /// drawn one.
        pub SESSION_SEED_NOT_DRAWN = "base.session_seed_not_drawn";
    }
}

/// The errors of this crate. Each gives its stable code (`HasErrorCode`) and carries only
/// fixed-size values: it never allocates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BaseError {
    /// `base.text_invalid`: a text form could not be read.
    TextInvalid {
        /// The form that was expected, as written in the message.
        expected: &'static str,
    },
    /// `base.rate_zero`.
    RateZero,
    /// `base.rate_decimal`: a decimal rate is refused, never guessed.
    RateDecimal {
        /// The exact rate to write instead, when one is close: `30000/1001` for `29.97`.
        hint: Option<Rate>,
    },
    /// `base.rate_period_under_ns`.
    RatePeriodUnderNs,
    /// `base.timecode_rate_invalid`.
    TimecodeRateInvalid {
        /// The rate of the time code format.
        rate: Rate,
    },
    /// `base.timecode_drop_frame_invalid`.
    TimecodeDropFrameInvalid {
        /// The rate of the time code format.
        rate: Rate,
    },
    /// `base.timecode_out_of_range`.
    TimecodeOutOfRange,
    /// `base.timecode_skipped`.
    TimecodeSkipped,
    /// `base.name_key_invalid`.
    NameKeyInvalid,
    /// `base.extension_api_range_empty`.
    ExtensionApiRangeEmpty,
    /// `base.extension_api_out_of_range`.
    ExtensionApiOutOfRange {
        /// The version that was offered.
        found: ExtensionApiVersion,
        /// The versions that are accepted.
        accepted: ExtensionApiRange,
    },
    /// `base.session_seed_not_drawn`.
    SessionSeedNotDrawn,
}

impl HasErrorCode for BaseError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::TextInvalid { .. } => codes::TEXT_INVALID,
            Self::RateZero => codes::RATE_ZERO,
            Self::RateDecimal { .. } => codes::RATE_DECIMAL,
            Self::RatePeriodUnderNs => codes::RATE_PERIOD_UNDER_NS,
            Self::TimecodeRateInvalid { .. } => codes::TIMECODE_RATE_INVALID,
            Self::TimecodeDropFrameInvalid { .. } => codes::TIMECODE_DROP_FRAME_INVALID,
            Self::TimecodeOutOfRange => codes::TIMECODE_OUT_OF_RANGE,
            Self::TimecodeSkipped => codes::TIMECODE_SKIPPED,
            Self::NameKeyInvalid => codes::NAME_KEY_INVALID,
            Self::ExtensionApiRangeEmpty => codes::EXTENSION_API_RANGE_EMPTY,
            Self::ExtensionApiOutOfRange { .. } => codes::EXTENSION_API_OUT_OF_RANGE,
            Self::SessionSeedNotDrawn => codes::SESSION_SEED_NOT_DRAWN,
        }
    }
}

impl fmt::Display for BaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TextInvalid { expected } => write!(f, "unreadable text: expected {expected}"),
            Self::RateZero => f.write_str("a rate is at least one image per second, over a non-zero denominator"),
            Self::RateDecimal { hint: Some(hint) } => {
                write!(f, "a rate is written as a whole number or a fraction, never a decimal: write `{hint}`")
            }
            Self::RateDecimal { hint: None } => {
                f.write_str("a rate is written as a whole number or a fraction (`24000/1001`), never a decimal")
            }
            Self::RatePeriodUnderNs => write!(
                f,
                "a rate above {} images per second has a period under one nanosecond: two images would share an instant",
                Rate::WHOLE_MAX
            ),
            Self::TimecodeRateInvalid { rate } => write!(
                f,
                "a time code counts a whole number of images per second, at most {}, at a whole rate or at a 1000/1001 video rate; {rate} gives no such count",
                u16::MAX
            ),
            Self::TimecodeDropFrameInvalid { rate } => write!(
                f,
                "dropped frame numbers exist only at 30000/1001 and 60000/1001, not at {rate}"
            ),
            Self::TimecodeOutOfRange => f.write_str(
                "a time code field is out of its range (hours under 24, minutes and seconds under 60, frames under the rate)",
            ),
            Self::TimecodeSkipped => f.write_str(
                "this time code names a frame number that the drop-frame rule skips: it names no image",
            ),
            Self::NameKeyInvalid => {
                f.write_str("a short name is 1 to 31 bytes of `[a-z][a-z0-9_]*`; it is never truncated")
            }
            Self::ExtensionApiRangeEmpty => {
                f.write_str("this range of extension interface versions holds no version: its minimum is not below its end")
            }
            Self::ExtensionApiOutOfRange { found, accepted } => write!(
                f,
                "extension interface version {found} is outside the accepted range {accepted}"
            ),
            Self::SessionSeedNotDrawn => f.write_str(
                "this session seed has its highest bit set: that bit marks derived identities, and a drawn seed never has it",
            ),
        }
    }
}

impl std::error::Error for BaseError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_period_message_names_the_most_images_of_a_whole_rate() {
        assert!(
            BaseError::RatePeriodUnderNs
                .to_string()
                .starts_with("a rate above 1000000000 images per second has a period under")
        );
    }

    #[test]
    fn error_code_grammar() {
        assert!(!is_valid_error_code("memory"));
        for good in [
            "memory.pool_full",
            "command.not_found",
            "world.cell.too_far",
            "base.rate_zero",
            "a.b1_",
        ] {
            assert!(is_valid_error_code(good), "{good}");
        }
        for bad in [
            "",
            "memory",
            "memory.",
            ".pool",
            "Memory.pool",
            "memory..pool",
            "memory.1pool",
            "memory.pool-full",
            "memory._x",
        ] {
            assert!(!is_valid_error_code(bad), "{bad}");
        }
        assert_eq!(codes::RATE_DECIMAL.domain(), "base");
        assert_eq!(codes::RATE_DECIMAL.as_str(), "base.rate_decimal");
    }

    /// The number of a code in an event: its rank plus one, 0 for a code of another list. Fault seen
    /// failing: the numbers counted from 0.
    #[test]
    fn the_number_of_a_code_is_its_rank_plus_one() {
        crate::error_code!(OTHER = "elsewhere.code");
        assert_eq!(codes::LIST.number_of(codes::TEXT_INVALID), 1);
        assert_eq!(codes::LIST.number_of(codes::RATE_ZERO), 2);
        assert_eq!(
            codes::LIST.number_of(codes::SESSION_SEED_NOT_DRAWN),
            u64::from(crate::saturated_u32(codes::ALL.len()))
        );
        assert_eq!(codes::LIST.number_of(OTHER), 0);
    }

    #[test]
    fn base_codes_are_distinct_and_in_their_domain() {
        crate::test_support::codes_are_distinct_in(codes::ALL, "base");
        assert_eq!(codes::LIST.codes, codes::ALL);
        assert_eq!(codes::LIST.about.len(), codes::ALL.len());
        let rank = codes::ALL
            .iter()
            .position(|code| **code == codes::TIMECODE_RATE_INVALID)
            .unwrap_or(usize::MAX);
        assert_eq!(
            codes::LIST.about.get(rank).copied(),
            Some(
                " A time code at a rate that gives no whole count of images per time code second,\n or more than 65535 of them."
            )
        );
        assert_eq!(BaseError::TimecodeSkipped.code(), codes::TIMECODE_SKIPPED);
        assert_eq!(
            BaseError::RateDecimal { hint: None }.code(),
            codes::RATE_DECIMAL
        );
    }
}
