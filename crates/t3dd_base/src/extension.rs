//! The types the editor's extensions are described with: the version of the extension
//! interface, the range of versions an extension accepts, and how far it is trusted.

use core::fmt;

use crate::error::BaseError;
use crate::text::{
    LeadingZeros, decimal_digits, display_written, read_keyword, read_number,
    write_unsigned_decimal,
};

/// Fixed (format): the longest text of a version, `65535.65535`: two numbers of 16 bits and
/// the point between them.
pub const EXTENSION_API_VERSION_TEXT_BYTES: usize = 2 * decimal_digits(u16::MAX as u64) + 1;

/// Fixed (format): the separator of the two ends of a range.
const RANGE_SEPARATOR: &str = "..";

/// Fixed (format): the longest text of a range, two versions and their separator.
pub const EXTENSION_API_RANGE_TEXT_BYTES: usize =
    2 * EXTENSION_API_VERSION_TEXT_BYTES + RANGE_SEPARATOR.len();

/// Fixed (format): the form named by `base.text_invalid` when a version cannot be read.
const VERSION_TEXT_FORM: &str =
    "a version of the extension interface: `<major>.<minor>`, in canonical decimal";
/// Fixed (format): the form named when a range cannot be read.
const RANGE_TEXT_FORM: &str =
    "a range of versions of the extension interface: `<min>..<end>`, as `1.4..2.0`";
/// Fixed (format): the form named when a level of trust cannot be read.
const TRUST_TEXT_FORM: &str = "`trusted_rust` or `isolated_wasm`";

/// A version of the extension interface, which is drawn from the registry of commands and
/// versioned with the editor. Text form: `<major>.<minor>` (`1.4`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ExtensionApiVersion {
    /// Changes that break extensions.
    pub major: u16,
    /// Changes that keep them working.
    pub minor: u16,
}

impl ExtensionApiVersion {
    /// Writes the text form at the start of `out`; returns its length in bytes.
    pub fn write_text(self, out: &mut [u8; EXTENSION_API_VERSION_TEXT_BYTES]) -> usize {
        write_version(self, out)
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        parse_version(text).ok_or(BaseError::TextInvalid {
            expected: VERSION_TEXT_FORM,
        })
    }
}

/// Writes `version` at the start of `out`, which holds at least its longest text.
fn write_version(version: ExtensionApiVersion, out: &mut [u8]) -> usize {
    let mut len = write_unsigned_decimal(u64::from(version.major), out);
    out[len] = b'.';
    len += 1;
    len + write_unsigned_decimal(u64::from(version.minor), &mut out[len..])
}

/// Reads `<major>.<minor>`, in canonical decimal.
fn parse_version(text: &str) -> Option<ExtensionApiVersion> {
    let (major, minor) = text.split_once('.')?;
    Some(ExtensionApiVersion {
        major: read_number(major.as_bytes(), LeadingZeros::Refused)?,
        minor: read_number(minor.as_bytes(), LeadingZeros::Refused)?,
    })
}

impl fmt::Display for ExtensionApiVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        display_written(f, |out| self.write_text(out))
    }
}

/// The versions of the extension interface that an extension accepts: `min` included,
/// `max_exclusive` excluded. Text form: `1.4..2.0`. An extension offered a version out of
/// its range is refused with the range it expects (`base.extension_api_out_of_range`); a
/// range that holds no version is refused (`base.extension_api_range_empty`). Its ends are
/// private: a range is built only by `new` or `parse`, so it always holds a version and its
/// text always reads back.
///
/// ```compile_fail
/// use t3dd_base::{ExtensionApiRange, ExtensionApiVersion};
/// let end = ExtensionApiVersion { major: 1, minor: 0 };
/// let _ = ExtensionApiRange { min: end, max_exclusive: end };
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ExtensionApiRange {
    /// The lowest version accepted.
    min: ExtensionApiVersion,
    /// The first version no longer accepted.
    max_exclusive: ExtensionApiVersion,
}

impl ExtensionApiRange {
    /// The range from `min` to `max_exclusive`; refused when it holds no version.
    pub fn new(
        min: ExtensionApiVersion,
        max_exclusive: ExtensionApiVersion,
    ) -> Result<Self, BaseError> {
        if min < max_exclusive {
            Ok(Self { min, max_exclusive })
        } else {
            Err(BaseError::ExtensionApiRangeEmpty)
        }
    }

    /// The lowest version accepted.
    pub const fn min(self) -> ExtensionApiVersion {
        self.min
    }

    /// The first version no longer accepted.
    pub const fn max_exclusive(self) -> ExtensionApiVersion {
        self.max_exclusive
    }

    /// Whether `version` is in the range.
    pub fn contains(self, version: ExtensionApiVersion) -> bool {
        (self.min..self.max_exclusive).contains(&version)
    }

    /// Accepts `version`, or says why not: the version is out of the range, with the range
    /// expected.
    pub fn check(self, version: ExtensionApiVersion) -> Result<(), BaseError> {
        if self.contains(version) {
            Ok(())
        } else {
            Err(BaseError::ExtensionApiOutOfRange {
                found: version,
                accepted: self,
            })
        }
    }

    /// Writes the text form at the start of `out`; returns its length in bytes.
    pub fn write_text(self, out: &mut [u8; EXTENSION_API_RANGE_TEXT_BYTES]) -> usize {
        let mut len = write_version(self.min, out);
        out[len..len + RANGE_SEPARATOR.len()].copy_from_slice(RANGE_SEPARATOR.as_bytes());
        len += RANGE_SEPARATOR.len();
        len + write_version(self.max_exclusive, &mut out[len..])
    }

    /// Reads the text form; an empty range is refused.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: RANGE_TEXT_FORM,
        };
        let (min, max_exclusive) = text.split_once(RANGE_SEPARATOR).ok_or(invalid)?;
        let min = parse_version(min).ok_or(invalid)?;
        let max_exclusive = parse_version(max_exclusive).ok_or(invalid)?;
        Self::new(min, max_exclusive)
    }
}

impl fmt::Display for ExtensionApiRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        display_written(f, |out| self.write_text(out))
    }
}

/// How far an extension of the editor is trusted. The rights an isolated extension asks
/// for are the access levels per class of effect of the commands: no third system of
/// rights.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExtensionTrust {
    /// The studio's extension, compiled with the editor: a module. `trusted_rust`.
    TrustedRust,
    /// A third party's extension, in WebAssembly, behind the interface, its limits read by
    /// command. `isolated_wasm`.
    IsolatedWasm,
}

impl ExtensionTrust {
    /// Fixed (structure): every level of trust.
    pub const ALL: [ExtensionTrust; 2] = [Self::TrustedRust, Self::IsolatedWasm];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TrustedRust => "trusted_rust",
            Self::IsolatedWasm => "isolated_wasm",
        }
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        read_keyword(text, &Self::ALL, Self::as_str, TRUST_TEXT_FORM)
    }
}

impl fmt::Display for ExtensionTrust {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasErrorCode;
    use crate::error::codes;
    use crate::test_support::Outcome;
    use crate::test_support::check_keyword_list;

    fn version(major: u16, minor: u16) -> ExtensionApiVersion {
        ExtensionApiVersion { major, minor }
    }

    #[test]
    fn extension_types_text_stable() -> Outcome {
        assert_eq!(ExtensionApiVersion::parse("1.4"), Ok(version(1, 4)));
        assert_eq!(version(1, 4).to_string(), "1.4");
        assert_eq!(version(u16::MAX, u16::MAX).to_string(), "65535.65535");
        let range = ExtensionApiRange::parse("1.4..2.0")?;
        assert_eq!(
            (range.min(), range.max_exclusive()),
            (version(1, 4), version(2, 0))
        );
        assert_eq!(range.to_string(), "1.4..2.0");
        let widest = ExtensionApiRange::new(version(0, 0), version(u16::MAX, u16::MAX))?;
        assert_eq!(ExtensionApiRange::parse(&widest.to_string()), Ok(widest));
        assert_eq!(ExtensionTrust::TrustedRust.to_string(), "trusted_rust");
        assert_eq!(ExtensionTrust::IsolatedWasm.to_string(), "isolated_wasm");
        for trust in [ExtensionTrust::TrustedRust, ExtensionTrust::IsolatedWasm] {
            assert_eq!(ExtensionTrust::parse(trust.as_str()), Ok(trust));
        }

        // Empty ranges and versions out of range are refused.
        for empty in ["2.0..1.4", "1.4..1.4"] {
            assert_eq!(
                ExtensionApiRange::parse(empty),
                Err(BaseError::ExtensionApiRangeEmpty),
                "{empty}"
            );
        }
        assert_eq!(
            ExtensionApiRange::new(version(2, 0), version(1, 0)),
            Err(BaseError::ExtensionApiRangeEmpty)
        );
        assert_eq!(range.check(version(1, 4)), Ok(()));
        assert_eq!(range.check(version(1, 99)), Ok(()));
        for outside in [version(1, 3), version(2, 0), version(3, 1)] {
            let refused = range.check(outside);
            assert_eq!(
                refused,
                Err(BaseError::ExtensionApiOutOfRange {
                    found: outside,
                    accepted: range
                })
            );
            assert_eq!(
                refused.map_err(|error| error.code()),
                Err(codes::EXTENSION_API_OUT_OF_RANGE)
            );
        }
        assert!(
            BaseError::ExtensionApiOutOfRange {
                found: version(2, 0),
                accepted: range
            }
            .to_string()
            .contains("1.4..2.0")
        );

        // Unreadable texts.
        for bad in [
            "", "1", "1.", ".4", "01.4", "1.04", "1.4.0", "65536.0", "-1.4", "1,4",
        ] {
            assert_eq!(
                ExtensionApiVersion::parse(bad).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{bad}"
            );
        }
        for bad in ["", "1.4", "1.4..", "..2.0", "1.4...2.0", "1.4 .. 2.0"] {
            assert_eq!(
                ExtensionApiRange::parse(bad).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{bad}"
            );
        }
        for bad in ["", "trusted", "TrustedRust", "isolated-wasm"] {
            assert_eq!(
                ExtensionTrust::parse(bad).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{bad}"
            );
        }
        Ok(())
    }

    #[test]
    fn trust_list_is_whole() -> Outcome {
        check_keyword_list(
            ExtensionTrust::TrustedRust,
            &ExtensionTrust::ALL,
            |trust| match trust {
                ExtensionTrust::TrustedRust => Some(ExtensionTrust::IsolatedWasm),
                ExtensionTrust::IsolatedWasm => None,
            },
            ExtensionTrust::as_str,
            ExtensionTrust::parse("trusted"),
        )
    }
}
