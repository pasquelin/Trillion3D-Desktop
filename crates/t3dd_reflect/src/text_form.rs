//! The small text forms the reflection reads and writes itself: canonical decimals (the
//! 64-bit integers carried as texts, the coordinates of a cell) and the grammar of a key of
//! text.

/// The base of the decimal forms.
const DECIMAL_BASE: u32 = 10;

/// The most digits of the decimal form of a 128-bit integer, sign included.
const I128_DECIMAL_BYTES: usize = 40;

/// The most bytes of the decimal form of a 64-bit integer, sign included: what a buffer
/// for `write_decimal` holds when it writes one.
pub const DECIMAL_64_BYTES: usize = 20;

/// Writes `value` in canonical decimal at the start of `out`; returns its length. `out`
/// holds at least the digits of the value (`DECIMAL_64_BYTES` for any 64-bit integer).
pub fn write_decimal(value: i128, out: &mut [u8]) -> usize {
    let mut digits = [0u8; I128_DECIMAL_BYTES];
    let mut count = 0;
    let mut rest = value.unsigned_abs();
    loop {
        // A digit: below ten, the cast is exact.
        let digit = u8::try_from(rest % u128::from(DECIMAL_BASE)).unwrap_or(0);
        digits[count] = b'0' + digit;
        count += 1;
        rest /= u128::from(DECIMAL_BASE);
        if rest == 0 {
            break;
        }
    }
    let mut len = 0;
    if value < 0 {
        out[len] = b'-';
        len += 1;
    }
    for digit in digits[..count].iter().rev() {
        out[len] = *digit;
        len += 1;
    }
    len
}

/// The digits of a canonical decimal without sign: `0`, or digits without a leading zero.
fn canonical_digits(digits: &str) -> bool {
    let bytes = digits.as_bytes();
    match bytes {
        [] => false,
        [b'0'] => true,
        [b'0', ..] => false,
        _ => bytes.iter().all(u8::is_ascii_digit),
    }
}

/// Reads a canonical signed decimal: digits without a leading zero, `-` before a value
/// below zero only (no `+`, no `-0`, no blank).
pub fn read_signed_decimal(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if !canonical_digits(digits) || (digits != text && digits == "0") {
        return None;
    }
    text.parse().ok()
}

/// Reads a canonical unsigned decimal: digits without a leading zero.
pub fn read_unsigned_decimal(text: &str) -> Option<u64> {
    if !canonical_digits(text) {
        return None;
    }
    text.parse().ok()
}

/// Whether `text` is a key of text: segments of `[a-z][a-z0-9_]*` joined by single dots
/// (`menu.start`). A sentence, a capital or a blank is a literal text, never a key. Its
/// length is bounded by the field (`length`), like any text.
pub fn is_text_key(text: &str) -> bool {
    text.split('.').all(is_name_segment)
}

/// Whether `text` is one segment of a name: `[a-z][a-z0-9_]*`, the segment of a key of
/// text and the noun of a count.
pub(crate) fn is_name_segment(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(value: i128) -> String {
        let mut out = [0u8; I128_DECIMAL_BYTES];
        let len = write_decimal(value, &mut out);
        String::from_utf8_lossy(&out[..len]).into_owned()
    }

    #[test]
    fn decimals_are_canonical() {
        assert_eq!(written(0), "0");
        assert_eq!(written(-42), "-42");
        assert_eq!(written(i128::from(u64::MAX)), "18446744073709551615");
        assert_eq!(written(i128::from(i64::MIN)), "-9223372036854775808");
        assert_eq!(written(i128::from(i64::MIN)).len(), DECIMAL_64_BYTES);
        assert_eq!(read_signed_decimal("-12"), Some(-12));
        assert_eq!(read_signed_decimal("0"), Some(0));
        assert_eq!(read_signed_decimal("-9223372036854775808"), Some(i64::MIN));
        assert_eq!(
            read_unsigned_decimal("18446744073709551615"),
            Some(u64::MAX)
        );
        for refused in [
            "",
            "-",
            "-0",
            "+1",
            "01",
            " 1",
            "1 ",
            "1.0",
            "1e3",
            "9223372036854775808",
        ] {
            assert_eq!(read_signed_decimal(refused), None, "{refused}");
        }
        for refused in ["", "-1", "007", "18446744073709551616"] {
            assert_eq!(read_unsigned_decimal(refused), None, "{refused}");
        }
    }

    #[test]
    fn text_keys_follow_their_grammar() {
        for key in ["menu", "menu.start", "hud.ammo_count", "a1.b2"] {
            assert!(is_text_key(key), "{key}");
        }
        for literal in [
            "",
            "Start",
            "Press start",
            "menu..start",
            ".menu",
            "menu.",
            "1menu",
            "menu-start",
        ] {
            assert!(!is_text_key(literal), "{literal}");
        }
    }
}
