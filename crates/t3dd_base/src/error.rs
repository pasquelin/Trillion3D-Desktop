//! Stable error codes, `domain.reason`, and the errors of this crate.

use core::fmt;

use crate::extension::{ExtensionApiRange, ExtensionApiVersion};
use crate::label::is_name_segment_bytes;
use crate::rate::Rate;

/// Fixed (format): the fewest segments of an error code, its domain and its reason.
const ERROR_CODE_MIN_SEGMENTS: usize = 2;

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
/// joined by single dots, at least two of them.
pub const fn is_valid_error_code(text: &str) -> bool {
    let mut rest = text.as_bytes();
    let mut segments = 0;
    loop {
        // The next segment: up to the next dot, or to the end.
        let mut end = 0;
        while end < rest.len() && rest[end] != b'.' {
            end += 1;
        }
        let (segment, after) = rest.split_at(end);
        if !is_name_segment_bytes(segment) {
            return false;
        }
        segments += 1;
        match after {
            [] => return segments >= ERROR_CODE_MIN_SEGMENTS,
            [_dot, next @ ..] => rest = next,
        }
    }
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

/// An error that gives its stable code without allocating: the small `Copy` errors of the
/// hot functions of the engine.
pub trait HasErrorCode: Copy {
    /// The stable code of this error.
    fn code(&self) -> ErrorCode;
}

/// The codes of the domain `base`, owned by this crate: a closed list, and `ALL` holds it.
pub mod codes {
    use crate::ErrorCode;

    crate::error_code!(
        /// A text form could not be read: the error says which form was expected.
        pub TEXT_INVALID = "base.text_invalid"
    );
    crate::error_code!(
        /// A rate of zero images per second, or a zero denominator.
        pub RATE_ZERO = "base.rate_zero"
    );
    crate::error_code!(
        /// A rate written as a decimal number; the exact fraction is given as a hint.
        pub RATE_DECIMAL = "base.rate_decimal"
    );
    crate::error_code!(
        /// A rate whose period is under one nanosecond: two images would share an instant.
        pub RATE_PERIOD_UNDER_NS = "base.rate_period_under_ns"
    );
    crate::error_code!(
        /// A time code at a rate that gives no whole count of images per time code second,
        /// or more than 65535 of them.
        pub TIMECODE_RATE_INVALID = "base.timecode_rate_invalid"
    );
    crate::error_code!(
        /// Dropped frame numbers asked at a rate other than 30000/1001 and 60000/1001.
        pub TIMECODE_DROP_FRAME_INVALID = "base.timecode_drop_frame_invalid"
    );
    crate::error_code!(
        /// A time code field out of its range, or a count of days past 32 bits.
        pub TIMECODE_OUT_OF_RANGE = "base.timecode_out_of_range"
    );
    crate::error_code!(
        /// A time code that names a frame number skipped by the drop-frame rule.
        pub TIMECODE_SKIPPED = "base.timecode_skipped"
    );
    crate::error_code!(
        /// A short name outside `[a-z][a-z0-9_]*` or longer than 31 bytes; never truncated.
        pub NAME_KEY_INVALID = "base.name_key_invalid"
    );
    crate::error_code!(
        /// A range of extension interface versions that holds no version.
        pub EXTENSION_API_RANGE_EMPTY = "base.extension_api_range_empty"
    );
    crate::error_code!(
        /// An extension interface version outside the range an extension accepts.
        pub EXTENSION_API_OUT_OF_RANGE = "base.extension_api_out_of_range"
    );
    crate::error_code!(
        /// A step that does not fit in a field path: refused, never cut in silence.
        pub FIELD_PATH_FULL = "base.field_path_full"
    );
    crate::error_code!(
        /// A session seed whose highest bit is set: the seed of derived identities, never a
        /// drawn one.
        pub SESSION_SEED_NOT_DRAWN = "base.session_seed_not_drawn"
    );

    /// Fixed (format): every code of the domain `base`.
    pub static ALL: &[&ErrorCode] = &[
        &TEXT_INVALID,
        &RATE_ZERO,
        &RATE_DECIMAL,
        &RATE_PERIOD_UNDER_NS,
        &TIMECODE_RATE_INVALID,
        &TIMECODE_DROP_FRAME_INVALID,
        &TIMECODE_OUT_OF_RANGE,
        &TIMECODE_SKIPPED,
        &NAME_KEY_INVALID,
        &EXTENSION_API_RANGE_EMPTY,
        &EXTENSION_API_OUT_OF_RANGE,
        &FIELD_PATH_FULL,
        &SESSION_SEED_NOT_DRAWN,
    ];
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

    #[test]
    fn base_codes_are_distinct_and_in_their_domain() {
        for (at, code) in codes::ALL.iter().enumerate() {
            assert_eq!(code.domain(), "base");
            assert!(
                codes::ALL[at + 1..].iter().all(|other| other != code),
                "{code} twice"
            );
        }
        assert_eq!(BaseError::TimecodeSkipped.code(), codes::TIMECODE_SKIPPED);
        assert_eq!(
            BaseError::RateDecimal { hint: None }.code(),
            codes::RATE_DECIMAL
        );
    }
}
