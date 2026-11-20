//! Helpers shared by the stable text forms of this crate: decimal and hexadecimal digits,
//! written into the caller's buffer and read back strictly, without allocation.

use core::fmt;

use crate::error::BaseError;

/// The largest number of decimal digits of a `u64`.
const U64_DECIMAL_DIGITS: usize = 20;

/// The lowercase hexadecimal digits, by value.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// The ASCII digit of `value % 10`.
fn last_digit(value: u64) -> u8 {
    // `value % 10` is below ten: it fits a byte, and the cast is exact.
    b'0' + (value % 10) as u8
}

/// Writes `value` in decimal at the start of `out` and returns the number of bytes
/// written. Every caller passes a buffer sized for its text form.
pub(crate) fn write_decimal(value: u64, out: &mut [u8]) -> usize {
    let mut digits = [0u8; U64_DECIMAL_DIGITS];
    let mut rest = value;
    let mut start = U64_DECIMAL_DIGITS;
    loop {
        start -= 1;
        digits[start] = last_digit(rest);
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    let len = U64_DECIMAL_DIGITS - start;
    out[..len].copy_from_slice(&digits[start..]);
    len
}

/// Writes `value` in decimal, padded on the left with zeros to at least `width` digits;
/// returns the number of bytes written.
pub(crate) fn write_padded(value: u64, width: usize, out: &mut [u8]) -> usize {
    let mut digits = [0u8; U64_DECIMAL_DIGITS];
    let len = write_decimal(value, &mut digits);
    let pad = width.saturating_sub(len);
    out[..pad].fill(b'0');
    out[pad..pad + len].copy_from_slice(&digits[..len]);
    pad + len
}

/// Reads ASCII decimal digits, leading zeros allowed (the fixed-width fields of a time
/// code or a date). `None` when the text is empty, holds another byte, or overflows.
pub(crate) fn parse_digits(text: &[u8]) -> Option<u64> {
    u64::try_from(parse_digits_wide(text)?).ok()
}

/// Reads ASCII decimal digits into 128 bits, leading zeros allowed: the one loop that
/// reads digits in this crate. `None` when the text is empty, holds another byte, or
/// overflows.
pub(crate) fn parse_digits_wide(text: &[u8]) -> Option<u128> {
    if text.is_empty() {
        return None;
    }
    let mut value: u128 = 0;
    for &byte in text {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value
            .checked_mul(10)?
            .checked_add(u128::from(byte - b'0'))?;
    }
    Some(value)
}

/// Reads a canonical decimal number: digits only, no sign, and no leading zero except for
/// `0` itself, so that each value has one text.
pub(crate) fn parse_decimal(text: &[u8]) -> Option<u64> {
    if let [b'0', _, ..] = text {
        return None;
    }
    parse_digits(text)
}

/// Whether a number may have leading zeros: refused for a canonical number, so that each
/// value has one text; allowed in a field of fixed width (`05` in a date).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LeadingZeros {
    Refused,
    Allowed,
}

/// Reads a decimal number into the integer type `T`: `None` when it is not a number, has a
/// leading zero where `zeros` refuses one, or does not fit `T`.
pub(crate) fn read_number<T: TryFrom<u64>>(text: &[u8], zeros: LeadingZeros) -> Option<T> {
    let value = match zeros {
        LeadingZeros::Refused => parse_decimal(text)?,
        LeadingZeros::Allowed => parse_digits(text)?,
    };
    T::try_from(value).ok()
}

/// Reads a keyword: the value of `all` whose text is `text`; otherwise `base.text_invalid`,
/// naming the form `expected`.
pub(crate) fn read_keyword<T: Copy>(
    text: &str,
    all: &[T],
    text_of: fn(T) -> &'static str,
    expected: &'static str,
) -> Result<T, BaseError> {
    all.iter()
        .copied()
        .find(|value| text_of(*value) == text)
        .ok_or(BaseError::TextInvalid { expected })
}

/// Writes two lowercase hexadecimal digits per byte of `bytes` at the start of `out`.
pub(crate) fn write_hex(bytes: &[u8], out: &mut [u8]) {
    let (pairs, _) = out.as_chunks_mut::<2>();
    for (pair, byte) in pairs.iter_mut().zip(bytes) {
        *pair = [
            HEX_DIGITS[usize::from(byte >> 4)],
            HEX_DIGITS[usize::from(byte & 0x0f)],
        ];
    }
}

/// Reads 1 to 32 lowercase hexadecimal digits. Upper case is refused: each value has one
/// text.
pub(crate) fn parse_hex_lower(text: &[u8]) -> Option<u128> {
    if text.is_empty() || text.len() > 32 {
        return None;
    }
    let mut value: u128 = 0;
    for &byte in text {
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return None,
        };
        value = (value << 4) | u128::from(digit);
    }
    Some(value)
}

/// The high and low 64 bits of `value`, without a narrowing cast.
pub(crate) const fn halves(value: u128) -> (u64, u64) {
    let b = value.to_be_bytes();
    (
        u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
        u64::from_be_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]),
    )
}

/// Writes the text held by `bytes` (ASCII, written by this crate) to a formatter.
pub(crate) fn write_ascii(bytes: &[u8], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(core::str::from_utf8(bytes).map_err(|_| fmt::Error)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_written_and_read_back() {
        let mut out = [0u8; U64_DECIMAL_DIGITS];
        for value in [0, 7, 10, 4_294_967_295, u64::MAX] {
            let len = write_decimal(value, &mut out);
            assert_eq!(parse_decimal(&out[..len]), Some(value));
        }
        let len = write_padded(7, 2, &mut out);
        assert_eq!(&out[..len], b"07");
        let len = write_padded(123, 2, &mut out);
        assert_eq!(&out[..len], b"123");
        assert_eq!(parse_decimal(b"01"), None);
        assert_eq!(parse_digits(b"01"), Some(1));
        assert_eq!(parse_decimal(b""), None);
        assert_eq!(parse_decimal(b"-1"), None);
        assert_eq!(parse_decimal(b"18446744073709551616"), None);
    }

    #[test]
    fn hexadecimal_written_and_read_back() {
        let mut out = [0u8; 32];
        let value = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210_u128;
        write_hex(&value.to_be_bytes(), &mut out);
        assert_eq!(&out, b"0123456789abcdeffedcba9876543210");
        assert_eq!(parse_hex_lower(&out), Some(value));
        assert_eq!(parse_hex_lower(b"ABCD"), None);
        assert_eq!(parse_hex_lower(b""), None);
        assert_eq!(
            halves(value),
            (0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210)
        );
    }
}
