//! Helpers shared by the stable text forms of this crate: decimal and hexadecimal digits,
//! written into the caller's buffer and read back strictly, without allocation.

use core::fmt;

use crate::error::BaseError;

/// Fixed (math): the base of the decimal text forms of the engine, and of the decimals every
/// crate reads or writes.
pub const DECIMAL_BASE: u8 = 10;

/// Fixed (math): the value of the hexadecimal digit `a`, the first letter, which follows
/// the digits `0` to `9`.
const HEX_LETTER_A_VALUE: u8 = 10;

/// Fixed (math): the sixteen lowercase digits of base 16, by value.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Fixed (math): the hexadecimal digits of a byte, four bits each.
pub const HEX_DIGITS_PER_BYTE: usize = 2;

/// Fixed (math): the hexadecimal digits of 64 bits.
pub(crate) const HEX_DIGITS_64: usize = HEX_DIGITS_PER_BYTE * size_of::<u64>();

/// Fixed (math): the hexadecimal digits of 128 bits, the most `parse_hex_lower` reads.
pub(crate) const HEX_DIGITS_128: usize = HEX_DIGITS_PER_BYTE * size_of::<u128>();

/// The ASCII digit of `value` modulo the decimal base.
const fn last_digit(value: u64) -> u8 {
    // Widening cast: exact. The rest is below ten: it fits a byte, and the cast is exact.
    b'0' + (value % DECIMAL_BASE as u64) as u8
}

/// Copies `text` into `out` at `at`, and returns where it ends: the one writer of a text into a
/// buffer of fixed size at a place, for a message built at compile time too.
///
/// # Panics
///
/// When `out` holds less than `at` plus the bytes of `text`.
pub const fn put_text(out: &mut [u8], at: usize, text: &str) -> usize {
    let (_, rest) = out.split_at_mut(at);
    let (into, _) = rest.split_at_mut(text.len());
    into.copy_from_slice(text.as_bytes());
    at + text.len()
}

/// The constant texts given, joined end to end at compile time, as one `&'static str`: what a
/// fixed text (a message, a record of the journal, a reason) writes to cite a declared name by
/// the constant that holds it (`TaskSettings::MAX_PARTICIPANTS_NAME`, a name of `fact_names`)
/// rather than by a copy of its text. Each part is a constant `&str`; nothing is left to the
/// run, and the text is the same as if written whole.
///
/// ```
/// const NAME: &str = "task.max_participants";
/// const TEXT: &str = t3dd_base::joined_text!("the workers (`", NAME, "`)");
/// assert_eq!(TEXT, "the workers (`task.max_participants`)");
/// ```
///
/// A part that is not a constant is refused at compile time:
///
/// ```compile_fail
/// let name = String::from("task.max_participants");
/// let _ = t3dd_base::joined_text!("the workers (", name.as_str(), ")");
/// ```
#[macro_export]
macro_rules! joined_text {
    ($($part:expr),+ $(,)?) => {{
        // Names no caller writes: a part may name its own constants freely.
        const __JOINED_TEXT_PARTS: &[&str] = &[$($part),+];
        const __JOINED_TEXT_LEN: usize = {
            let mut len = 0;
            let mut part = 0;
            while part < __JOINED_TEXT_PARTS.len() {
                len += __JOINED_TEXT_PARTS[part].len();
                part += 1;
            }
            len
        };
        const __JOINED_TEXT_BYTES: [u8; __JOINED_TEXT_LEN] = {
            let mut out = [0_u8; __JOINED_TEXT_LEN];
            let mut at = 0;
            let mut part = 0;
            while part < __JOINED_TEXT_PARTS.len() {
                at = $crate::put_text(&mut out, at, __JOINED_TEXT_PARTS[part]);
                part += 1;
            }
            out
        };
        const __JOINED_TEXT: &str = match ::core::str::from_utf8(&__JOINED_TEXT_BYTES) {
            ::core::result::Result::Ok(text) => text,
            ::core::result::Result::Err(_) => {
                ::core::panic!("texts joined whole are a whole text")
            }
        };
        __JOINED_TEXT
    }};
}

/// The canonical decimal of a constant `u64`, written at compile time, as one `&'static str`:
/// what a fixed text (a help, a message) writes to cite a declared number (a default, a bound)
/// by the constant that holds it, a part of [`joined_text!`]; the same digits as
/// [`write_unsigned_decimal`] writes at the run.
///
/// ```
/// const DEPTH_DEFAULT: u32 = 64;
/// const TEXT: &str =
///     t3dd_base::joined_text!("(default ", t3dd_base::decimal_text!(DEPTH_DEFAULT as u64), ")");
/// assert_eq!(TEXT, "(default 64)");
/// ```
#[macro_export]
macro_rules! decimal_text {
    ($value:expr) => {{
        // Names no caller writes: the value may name its own constants freely.
        const __DECIMAL_TEXT_DIGITS: ([u8; $crate::DECIMAL_64_BYTES], usize) = {
            let mut out = [0_u8; $crate::DECIMAL_64_BYTES];
            let len = $crate::write_unsigned_decimal($value, &mut out);
            (out, len)
        };
        const __DECIMAL_TEXT_BYTES: [u8; __DECIMAL_TEXT_DIGITS.1] = {
            let mut out = [0_u8; __DECIMAL_TEXT_DIGITS.1];
            let (digits, _) = __DECIMAL_TEXT_DIGITS.0.split_at(__DECIMAL_TEXT_DIGITS.1);
            out.copy_from_slice(digits);
            out
        };
        const __DECIMAL_TEXT: &str = match ::core::str::from_utf8(&__DECIMAL_TEXT_BYTES) {
            ::core::result::Result::Ok(text) => text,
            ::core::result::Result::Err(_) => {
                ::core::panic!("decimal digits are a whole text")
            }
        };
        __DECIMAL_TEXT
    }};
}

/// Checks at compile time that each name or code a crate below a declaration cites (the name of
/// a setting, a fact or a module, the code of an error) is the one of that declaration:
/// `declared => below`, each a constant `&str`. A crate that does not see the declaration of a
/// name or a code it cites holds it once, in a small constant;
/// the crate that sees both writes this check beside the declaration, so that a renaming on
/// one side alone does not compile, and the failure names the pair that differs. Nothing is
/// left to the run.
///
/// ```
/// const DECLARED: &str = "name.max_bytes";
/// const BELOW: &str = "name.max_bytes";
/// t3dd_base::named_below! {
///     DECLARED => BELOW,
/// }
/// ```
///
/// Two names that differ do not compile:
///
/// ```compile_fail
/// const DECLARED: &str = "name.max_bytes";
/// const BELOW: &str = "name.max_len";
/// t3dd_base::named_below! {
///     DECLARED => BELOW,
/// }
/// ```
#[macro_export]
macro_rules! named_below {
    ($($declared:expr => $below:expr),+ $(,)?) => {
        $(
            // The pair is said as an argument, never as the format: an expression with braces
            // (a value built in place) is said as written.
            const _: () = ::core::assert!(
                $crate::same_text($declared.as_bytes(), $below.as_bytes()),
                "{}",
                ::core::concat!(
                    ::core::stringify!($declared),
                    " differs from ",
                    ::core::stringify!($below)
                ),
            );
        )+
    };
}

/// Writes `value` in canonical decimal at the start of `out`, no leading zero, and returns
/// the number of bytes written: the one writer of the decimals of the engine's text forms,
/// which a caller writes straight into its own buffer (`DECIMAL_64_BYTES` hold any `u64`).
/// Constant: the refusal of a build setting is written by it at compile time too.
///
/// # Panics
///
/// When `out` is shorter than the decimal form of `value`, before any byte is written.
pub const fn write_unsigned_decimal(value: u64, out: &mut [u8]) -> usize {
    // Its digits written in place, from the last: no buffer copied.
    let len = decimal_digits(value);
    // One check of the room, before any byte is written.
    let (digits, _) = out.split_at_mut(len);
    let mut rest = value;
    let mut at = len;
    while at > 0 {
        at -= 1;
        digits[at] = last_digit(rest);
        // Widening cast: exact.
        rest /= DECIMAL_BASE as u64;
    }
    len
}

/// The count of the decimal digits of `value`: one for zero. The one place of that rule,
/// for the writers and for the longest texts of the text forms (the digits of `u32::MAX`).
pub(crate) const fn decimal_digits(value: u64) -> usize {
    // At most 20 digits: the count fits any `usize`, the cast is exact.
    match value.checked_ilog10() {
        Some(log) => log as usize + 1,
        None => 1,
    }
}

/// Fixed (format): the digits of a field of a time of day written as text, hours, minutes and
/// seconds, and of the month and the day of a date: two, padded with a zero. The one place of
/// that width, for the dates (`wall`) and the time codes (`timecode`).
pub(crate) const CLOCK_FIELD_DIGITS: usize = 2;

/// Fixed (format): a field of `CLOCK_FIELD_DIGITS` and the separator after it.
pub(crate) const CLOCK_FIELD_STEP: usize = CLOCK_FIELD_DIGITS + 1;

/// Writes `value` in decimal, padded on the left with zeros to at least `width` digits;
/// returns the number of bytes written.
pub(crate) fn write_padded(value: u64, width: usize, out: &mut [u8]) -> usize {
    let pad = width.saturating_sub(decimal_digits(value));
    out[..pad].fill(b'0');
    pad + write_unsigned_decimal(value, &mut out[pad..])
}

/// The one loop that reads decimal digits in this crate, written once and made for each
/// width: `u64`, the width of every number of a text form, and `u128`, for the long
/// decimals of a rate hint only. Leading zeros allowed; `None` when the text is empty,
/// holds another byte, or overflows.
macro_rules! digits_reader {
    ($(#[$meta:meta])* $name:ident, $ty:ty) => {
        $(#[$meta])*
        pub(crate) fn $name(text: &[u8]) -> Option<$ty> {
            if text.is_empty() {
                return None;
            }
            let mut value: $ty = 0;
            for &byte in text {
                if !byte.is_ascii_digit() {
                    return None;
                }
                value = value
                    .checked_mul(<$ty>::from(DECIMAL_BASE))?
                    .checked_add(<$ty>::from(byte - b'0'))?;
            }
            Some(value)
        }
    };
}

digits_reader!(
    /// Reads ASCII decimal digits into 64 bits.
    parse_digits,
    u64
);
digits_reader!(
    /// Reads ASCII decimal digits into 128 bits: the long decimals of a rate hint.
    parse_digits_wide,
    u128
);

/// Whether a number may have leading zeros: refused for a canonical number (no leading
/// zero except for `0` itself), so that each value has one text; allowed in a field of
/// fixed width (`05` in a date).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LeadingZeros {
    Refused,
    Allowed,
}

/// Reads a decimal number, digits only, no sign, into the integer type `T`: `None` when it
/// is not a number, has a leading zero where `zeros` refuses one, or does not fit `T`.
pub(crate) fn read_number<T: TryFrom<u64>>(text: &[u8], zeros: LeadingZeros) -> Option<T> {
    if zeros == LeadingZeros::Refused && matches!(text, [b'0', _, ..]) {
        return None;
    }
    T::try_from(parse_digits(text)?).ok()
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

/// Writes two lowercase hexadecimal digits per byte of `bytes` at the start of `out`, the high
/// digit first; the bytes past the room of `out` are not written.
pub fn write_hex(bytes: &[u8], out: &mut [u8]) {
    let (pairs, _) = out.as_chunks_mut::<HEX_DIGITS_PER_BYTE>();
    for (pair, byte) in pairs.iter_mut().zip(bytes) {
        *pair = [
            HEX_DIGITS[usize::from(byte >> 4)],
            HEX_DIGITS[usize::from(byte & 0x0f)],
        ];
    }
}

/// The value of the lowercase hexadecimal digit `digit`; `None` for any other byte, upper case
/// included: each value has one text.
pub const fn hex_digit_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + HEX_LETTER_A_VALUE),
        _ => None,
    }
}

/// Reads 1 to 32 lowercase hexadecimal digits (`HEX_DIGITS_128`). Upper case is refused:
/// each value has one text.
pub(crate) fn parse_hex_lower(text: &[u8]) -> Option<u128> {
    if text.is_empty() || text.len() > HEX_DIGITS_128 {
        return None;
    }
    let mut value: u128 = 0;
    for &byte in text {
        value = (value << 4) | u128::from(hex_digit_value(byte)?);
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

/// Fixed (format): the most bytes of the canonical decimal form of a 64-bit integer, signed
/// or not, its sign included: `-9223372036854775808` and `18446744073709551615`.
pub const DECIMAL_64_BYTES: usize = decimal_digits(u64::MAX);
// The lowest signed value is no longer: its digits leave room for its sign.
const _: () = assert!(decimal_digits(i64::MIN.unsigned_abs()) < DECIMAL_64_BYTES);

/// Writes `value` in canonical decimal at the start of `out` (`-` before a value below zero,
/// no leading zero); returns its length in bytes. `DECIMAL_64_BYTES` hold any `i64`.
///
/// # Panics
///
/// When `out` is shorter than the decimal form of `value`.
pub fn write_signed_decimal(value: i64, out: &mut [u8]) -> usize {
    let sign = usize::from(value < 0);
    if sign == 1 {
        out[0] = b'-';
    }
    sign + write_unsigned_decimal(value.unsigned_abs(), &mut out[sign..])
}

/// Why a text is not a canonical unsigned decimal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DecimalRefusal {
    /// Empty, a byte other than a digit, or a leading zero before another digit.
    NotDigits,
    /// Digits only, of a number past 64 bits.
    Above,
}

/// The whole number of 64 bits `text` writes in canonical decimal (digits only, no sign, no
/// blank, no leading zero but for `0` itself), and why it is refused: the reading in a
/// constant, for `read_unsigned_decimal` and the build settings. `read_number` reads the same
/// form, its leading zeros refused, into any width, out of a constant (a generic over the
/// width cannot be constant), for the handles and the other text forms of the crate.
pub(crate) const fn canonical_decimal(text: &str) -> Result<u64, DecimalRefusal> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || matches!(bytes, [b'0', _, ..]) {
        return Err(DecimalRefusal::NotDigits);
    }
    let mut at = 0;
    while at < bytes.len() {
        if !bytes[at].is_ascii_digit() {
            return Err(DecimalRefusal::NotDigits);
        }
        at += 1;
    }
    // Digits only: the reading can fail only past 64 bits. Widening cast: exact.
    match u64::from_str_radix(text, DECIMAL_BASE as u32) {
        Ok(value) => Ok(value),
        Err(_) => Err(DecimalRefusal::Above),
    }
}

/// Reads a canonical unsigned decimal: digits, no leading zero but for `0` itself, no
/// sign, no blank. Each value has one text.
pub const fn read_unsigned_decimal(text: &str) -> Option<u64> {
    match canonical_decimal(text) {
        Ok(value) => Some(value),
        Err(_) => None,
    }
}

/// Reads a canonical signed decimal: as `read_unsigned_decimal`, with `-` before a value
/// below zero only (no `+`, no `-0`).
pub fn read_signed_decimal(text: &str) -> Option<i64> {
    match text.strip_prefix('-') {
        Some(magnitude) => {
            let magnitude = read_unsigned_decimal(magnitude).filter(|&value| value != 0)?;
            0i64.checked_sub_unsigned(magnitude)
        }
        None => i64::try_from(read_unsigned_decimal(text)?).ok(),
    }
}

/// Writes to a formatter the text (ASCII, written by this crate) that `write` puts in a room of
/// `N` bytes on the stack, `write` giving its length: the `Display` of a type that writes its
/// text form itself. The width, the fill and the alignment of the formatter apply, as to any
/// text (`{:>40}`). No allocation.
#[inline]
pub(crate) fn display_written<const N: usize>(
    f: &mut fmt::Formatter<'_>,
    write: impl FnOnce(&mut [u8; N]) -> usize,
) -> fmt::Result {
    let mut out = [0u8; N];
    let len = write(&mut out);
    f.pad(core::str::from_utf8(&out[..len]).map_err(|_| fmt::Error)?)
}

/// A text of at most `N` bytes written on the stack, for a number or a short line shown or
/// read: no allocation. A write past its room keeps the start of its text that fits, cut between
/// two characters, and fails (`fmt::Error`).
#[derive(Clone, Copy)]
pub struct StackText<const N: usize> {
    /// Its bytes.
    bytes: [u8; N],
    /// The bytes used.
    len: usize,
}

impl<const N: usize> Default for StackText<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> StackText<N> {
    /// An empty text.
    pub const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    /// `value` written whole: one longer than its room is cut at its end.
    pub fn of(value: &dyn core::fmt::Display) -> Self {
        use core::fmt::Write as _;
        let mut text = Self::new();
        // An error only cuts the text: what fitted is kept.
        let _ = write!(text, "{value}");
        text
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(self.bytes.get(..self.len).unwrap_or_default()).unwrap_or_default()
    }
}

impl<const N: usize> core::fmt::Debug for StackText<N> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.as_str(), formatter)
    }
}

impl<const N: usize> core::fmt::Write for StackText<N> {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let room = N - self.len;
        // The longest start of `text` that fits, cut between two characters.
        let fits = if text.len() <= room {
            text.len()
        } else {
            (0..=room)
                .rev()
                .find(|&at| text.is_char_boundary(at))
                .unwrap_or(0)
        };
        let end = self.len + fits;
        if let (Some(into), Some(from)) = (self.bytes.get_mut(self.len..end), text.get(..fits)) {
            into.copy_from_slice(from.as_bytes());
            self.len = end;
        }
        if fits == text.len() {
            Ok(())
        } else {
            Err(core::fmt::Error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_written_by_its_type_takes_the_width_asked() {
        let handle = crate::test_support::handle_at_generation(17, 3);
        let id = crate::StableId::from_parts(1, 2);
        let rate = crate::Rate::whole(120);
        assert_eq!(format!("[{handle:>6}]"), "[  17v3]");
        assert_eq!(format!("[{handle:<6}]"), "[17v3  ]");
        assert_eq!(format!("[{rate:^7}]"), "[  120  ]");
        let id_text = id.to_string();
        assert_eq!(format!("{id:>40}"), format!("{id_text:>40}"));
        let asset = crate::AssetId::from_bits(7);
        let asset_text = asset.to_string();
        assert_eq!(format!("{asset:*<40}"), format!("{asset_text:*<40}"));
    }

    #[test]
    fn texts_joined_at_compile_time_give_the_text_written_whole() {
        const NAME: &str = "task.max_participants";
        const JOINED: &str = crate::joined_text!("the workers (`", NAME, "`) ", "", "é");
        assert_eq!(JOINED, "the workers (`task.max_participants`) é");
        assert_eq!(crate::joined_text!(NAME), NAME);
        // A part of a caller named as a constant of the macro before the renaming (`LEN`) is
        // the caller's: the constants of a macro are no hygiene, so its own are named apart.
        const LEN: &str = "own";
        assert_eq!(crate::joined_text!(LEN, "!"), "own!");
    }

    #[test]
    fn a_decimal_written_at_compile_time_is_the_one_written_at_the_run() {
        const DEPTH: u32 = 64;
        const TEXT: &str = crate::joined_text!(
            "(",
            crate::decimal_text!(DEPTH as u64),
            ", ",
            crate::decimal_text!(0),
            ")"
        );
        assert_eq!(TEXT, "(64, 0)");
        for value in [0, 9, 10, 1_048_576, u64::MAX] {
            let mut out = [0_u8; DECIMAL_64_BYTES];
            let len = write_unsigned_decimal(value, &mut out);
            assert_eq!(out.get(..len), Some(value.to_string().as_bytes()));
        }
        assert_eq!(crate::decimal_text!(u64::MAX), u64::MAX.to_string());
    }

    #[test]
    fn a_stack_text_keeps_the_start_that_fits_cut_between_two_characters() {
        use core::fmt::Write as _;
        // A text of several bytes per character past the room: the characters that fit are
        // kept, the one cut is dropped whole, and the writing says it was cut.
        let mut cut = StackText::<2>::new();
        assert!(cut.write_str("a\u{2318}").is_err());
        assert_eq!(cut.as_str(), "a");
        // A text that fits exactly: kept whole, and the writing goes through; the room full,
        // a further character is refused and the text stays.
        let mut exact = StackText::<4>::new();
        assert!(exact.write_str("a\u{2318}").is_ok());
        assert_eq!(exact.as_str(), "a\u{2318}");
        assert!(exact.write_str("b").is_err());
        assert_eq!(exact.as_str(), "a\u{2318}");
        // Written whole through `of`: cut at its end the same way.
        assert_eq!(StackText::<3>::of(&"\u{2318}\u{2318}").as_str(), "\u{2318}");
    }

    #[test]
    fn decimal_written_and_read_back() {
        let mut out = [0u8; DECIMAL_64_BYTES];
        for value in [
            0,
            7,
            9,
            10,
            99,
            100,
            4_294_967_295,
            10_000_000_000_000_000_000,
            u64::MAX,
        ] {
            let len = write_unsigned_decimal(value, &mut out);
            assert_eq!(
                read_number::<u64>(&out[..len], LeadingZeros::Refused),
                Some(value)
            );
        }
        let len = write_padded(7, 2, &mut out);
        assert_eq!(&out[..len], b"07");
        let len = write_padded(123, 2, &mut out);
        assert_eq!(&out[..len], b"123");
        assert_eq!(read_number::<u64>(b"01", LeadingZeros::Refused), None);
        assert_eq!(read_number::<u64>(b"01", LeadingZeros::Allowed), Some(1));
        assert_eq!(read_number::<u64>(b"0", LeadingZeros::Refused), Some(0));
        assert_eq!(read_number::<u64>(b"", LeadingZeros::Allowed), None);
        assert_eq!(read_number::<u64>(b"-1", LeadingZeros::Allowed), None);
        assert_eq!(
            read_number::<u64>(b"18446744073709551616", LeadingZeros::Refused),
            None
        );
        assert_eq!(read_number::<u8>(b"256", LeadingZeros::Refused), None);
    }

    #[test]
    fn public_decimals_are_canonical() {
        let mut out = [0u8; DECIMAL_64_BYTES];
        for value in [0, 1, -1, 42, -42, i64::MAX, i64::MIN] {
            let len = write_signed_decimal(value, &mut out);
            let text = core::str::from_utf8(&out[..len]).unwrap_or_default();
            assert_eq!(text, value.to_string());
            assert_eq!(read_signed_decimal(text), Some(value));
        }
        let len = write_unsigned_decimal(u64::MAX, &mut out);
        assert_eq!(&out[..len], b"18446744073709551615");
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
            "-01",
            " 1",
            "1 ",
            "1.0",
            "1e3",
            "9223372036854775808",
            "-9223372036854775809",
        ] {
            assert_eq!(read_signed_decimal(refused), None, "{refused}");
        }
        for refused in ["", "-1", "007", "18446744073709551616"] {
            assert_eq!(read_unsigned_decimal(refused), None, "{refused}");
        }
        // The one reading says why: not digits, or digits past 64 bits.
        for not_digits in ["", "+1", "01", " 1", "1a", "-0"] {
            assert_eq!(
                canonical_decimal(not_digits),
                Err(DecimalRefusal::NotDigits),
                "{not_digits}"
            );
        }
        assert_eq!(
            canonical_decimal("18446744073709551616"),
            Err(DecimalRefusal::Above)
        );
        assert_eq!(canonical_decimal("0"), Ok(0));
        // In a constant too.
        const READ: Option<u64> = read_unsigned_decimal("42");
        assert_eq!(READ, Some(42));
    }

    /// Every byte written as its two lowercase digits, the high one first, then read back by
    /// `hex_digit_value`; any other byte, upper case among them, is refused.
    #[test]
    fn hex_written_and_read_back() {
        let mut bytes = [0u8; 256];
        for (slot, byte) in bytes.iter_mut().zip(u8::MIN..=u8::MAX) {
            *slot = byte;
        }
        let mut out = [0u8; 256 * HEX_DIGITS_PER_BYTE];
        write_hex(&bytes, &mut out);
        let (pairs, rest) = out.as_chunks::<HEX_DIGITS_PER_BYTE>();
        assert!(rest.is_empty());
        for (&byte, &[high, low]) in bytes.iter().zip(pairs) {
            let digit = |value: u8| char::from_digit(u32::from(value), 16);
            assert_eq!(
                (Some(char::from(high)), Some(char::from(low))),
                (digit(byte >> 4), digit(byte & 0x0f)),
                "{byte}"
            );
            let read = hex_digit_value(high)
                .zip(hex_digit_value(low))
                .map(|(h, l)| (h << 4) | l);
            assert_eq!(read, Some(byte));
        }
        // Every byte but `0` to `9` and `a` to `f` refused, `A` to `F` among them.
        for refused in
            (u8::MIN..=u8::MAX).filter(|b| !b.is_ascii_digit() && !(b'a'..=b'f').contains(b))
        {
            assert_eq!(hex_digit_value(refused), None, "{refused}");
        }
    }

    #[test]
    fn hexadecimal_written_and_read_back() {
        assert_eq!((HEX_DIGITS_64, HEX_DIGITS_128, DECIMAL_BASE), (16, 32, 10));
        assert_eq!(parse_hex_lower(&[b'f'; 33]), None);
        assert_eq!(parse_hex_lower(&[b'f'; 32]), Some(u128::MAX));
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
