//! The canonical text of each scalar: numbers, texts, keys, dates.
//!
//! **Floats.** The shortest digits that read back to the same bits in the type of the value,
//! from the formatter that writes that type fastest: `ryu` for an `f32`, `zmij` for an `f64`
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4, DEC-221). The writer sets the shape itself, so that the text
//! of a number never depends on the formatter: the digits and the exponent are taken from
//! the formatter, then written plain when the first digit falls within
//! `[PLAIN_EXPONENT_MIN, PLAIN_EXPONENT_END)`, always with a fractional part (`1.0`,
//! `0.00125`), and with a lowercase exponent otherwise (`1.5e16`, `2e-7`). `inf`, `-inf` and
//! `-0.0` are kept; a NaN is written `nan`, its payload lost (the caller says so).
//!
//! **Texts and keys** are escaped by `toml_writer`, the escaper the settings use: a text is a
//! basic string, a multi-line basic string when it holds a line break and the place allows
//! one; never an escape that TOML 1.0 does not read (`\e`, `\xHH`: a control character is
//! written `\u001B`).

#[cfg(any(feature = "engine", test))]
use t3dd_base::write_unsigned_decimal;
use t3dd_base::{DECIMAL_64_BYTES, DECIMAL_BASE, write_signed_decimal};
use toml_writer::{TomlKeyBuilder, TomlStringBuilder, TomlWrite as _};

/// Fixed (format): the smallest decimal exponent of the first digit of a float written in plain
/// digits: `0.00001` is plain, `1e-6` is not. Part of the canonical form: a change rewrites
/// files.
const PLAIN_EXPONENT_MIN: i32 = -5;

/// Fixed (format): the first decimal exponent of the first digit of a float written with an
/// exponent: plain digits below `1e16`, where the 16 significant digits of an `f64` end. Part
/// of the canonical form: a change rewrites files.
const PLAIN_EXPONENT_END: i32 = 16;

/// Fixed (structure): the room for the digits of a formatted float: 17 significant digits at
/// most, and the zeros a formatter may write before them.
const DIGITS_ROOM: usize = 64;

/// What a float written is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FloatWritten {
    /// A number or an infinity, read back to the same bits.
    Exact,
    /// A NaN, written `nan`: its payload is lost.
    NotANumber,
}

/// Writes `value`, an `f32`, in its canonical text.
#[cfg(feature = "engine")]
pub(crate) fn write_f32(value: f32, out: &mut String) -> FloatWritten {
    if let Some(written) = write_special(value.is_nan(), value.is_infinite(), value < 0.0, out) {
        return written;
    }
    let mut formatter = ryu::Buffer::new();
    write_shaped(formatter.format_finite(value), out);
    FloatWritten::Exact
}

/// Writes `value`, an `f64`, in its canonical text.
pub(crate) fn write_f64(value: f64, out: &mut String) -> FloatWritten {
    if let Some(written) = write_special(value.is_nan(), value.is_infinite(), value < 0.0, out) {
        return written;
    }
    let mut formatter = zmij::Buffer::new();
    write_shaped(formatter.format_finite(value), out);
    FloatWritten::Exact
}

/// Writes a NaN or an infinity; `None` for a finite value.
fn write_special(
    nan: bool,
    infinite: bool,
    negative: bool,
    out: &mut String,
) -> Option<FloatWritten> {
    if nan {
        out.push_str("nan");
        return Some(FloatWritten::NotANumber);
    }
    if infinite {
        out.push_str(if negative { "-inf" } else { "inf" });
        return Some(FloatWritten::Exact);
    }
    None
}

/// Writes the finite number a formatter wrote (`-1.25e-7`, `0.001`, `5e+02`, `123.0`) in
/// the canonical shape.
fn write_shaped(formatted: &str, out: &mut String) {
    let bytes = formatted.as_bytes();
    let (negative, unsigned) = match bytes.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, bytes),
    };
    let (mantissa, exponent) = match unsigned.iter().position(|&b| b == b'e' || b == b'E') {
        Some(at) => (&unsigned[..at], read_exponent(&unsigned[at + 1..])),
        None => (unsigned, 0),
    };
    let mut digits = [0_u8; DIGITS_ROOM];
    let mut count = 0;
    let mut integer_digits: i32 = 0;
    let mut after_point = false;
    for &byte in mantissa {
        if byte == b'.' {
            after_point = true;
        } else if byte.is_ascii_digit() && count < DIGITS_ROOM {
            digits[count] = byte;
            count += 1;
            if !after_point {
                integer_digits += 1;
            }
        }
    }
    let mut first = 0;
    while first < count && digits[first] == b'0' {
        first += 1;
        integer_digits -= 1;
    }
    let mut last = count;
    while last > first && digits[last - 1] == b'0' {
        last -= 1;
    }
    if negative {
        out.push('-');
    }
    let significant = &digits[first..last];
    if significant.is_empty() {
        out.push_str("0.0");
        return;
    }
    let point = integer_digits.saturating_add(exponent);
    let leading = point - 1;
    if (PLAIN_EXPONENT_MIN..PLAIN_EXPONENT_END).contains(&leading) {
        write_plain(significant, point, out);
    } else {
        push_ascii(&significant[..1], out);
        if significant.len() > 1 {
            out.push('.');
            push_ascii(&significant[1..], out);
        }
        out.push('e');
        write_i64(i64::from(leading), out);
    }
}

/// Writes `digits` with the decimal point after the first `point` of them.
fn write_plain(digits: &[u8], point: i32, out: &mut String) {
    match usize::try_from(point) {
        Ok(0) | Err(_) => {
            out.push_str("0.");
            for _ in 0..point.unsigned_abs() {
                out.push('0');
            }
            push_ascii(digits, out);
        }
        Ok(point) if point >= digits.len() => {
            push_ascii(digits, out);
            for _ in digits.len()..point {
                out.push('0');
            }
            out.push_str(".0");
        }
        Ok(point) => {
            push_ascii(&digits[..point], out);
            out.push('.');
            push_ascii(&digits[point..], out);
        }
    }
}

/// The exponent a formatter wrote after its `e`: an optional sign, then digits.
fn read_exponent(text: &[u8]) -> i32 {
    let (negative, digits) = match text.split_first() {
        Some((b'-', rest)) => (true, rest),
        Some((b'+', rest)) => (false, rest),
        _ => (false, text),
    };
    let magnitude =
        digits
            .iter()
            .filter(|byte| byte.is_ascii_digit())
            .fold(0_i32, |value, digit| {
                value
                    .saturating_mul(i32::from(DECIMAL_BASE))
                    .saturating_add(i32::from(digit - b'0'))
            });
    if negative { -magnitude } else { magnitude }
}

/// Pushes ASCII digits.
pub(crate) fn push_ascii(bytes: &[u8], out: &mut String) {
    for &byte in bytes {
        out.push(char::from(byte));
    }
}

/// Writes a signed integer in decimal.
pub(crate) fn write_i64(value: i64, out: &mut String) {
    let mut buffer = [0_u8; DECIMAL_64_BYTES];
    let len = write_signed_decimal(value, &mut buffer);
    push_ascii(&buffer[..len], out);
}

/// Writes an unsigned integer: in decimal, or in a text of its decimal digits past
/// `i64::MAX`, which TOML integers do not reach.
#[cfg(any(feature = "engine", test))]
pub(crate) fn write_u64(value: u64, out: &mut String) {
    let mut buffer = [0_u8; DECIMAL_64_BYTES];
    let len = write_unsigned_decimal(value, &mut buffer);
    let past_signed = i64::try_from(value).is_err();
    if past_signed {
        out.push('"');
    }
    push_ascii(&buffer[..len], out);
    if past_signed {
        out.push('"');
    }
}

/// Writes a boolean.
pub(crate) fn write_bool(value: bool, out: &mut String) {
    out.push_str(if value { "true" } else { "false" });
}

/// Writes a text as a TOML string: a multi-line basic string when it holds a line break and
/// `multi_line` allows one, a basic string otherwise. A text one of whose lines, the first
/// included, starts with `[` or `#` after its leading blanks stays on one line: such a line
/// would look like a table header, or a comment above the next object, to the cutting of a
/// file into blocks.
pub(crate) fn write_text(text: &str, multi_line: bool, out: &mut String) {
    let builder = TomlStringBuilder::new(text);
    let string = if multi_line && text.contains('\n') && lines_cut_safe(text) {
        builder.as_ml_basic()
    } else {
        builder.as_basic()
    };
    // Writing to a `String` never fails.
    let _ = out.value(string);
}

/// Whether no line of `text` starts with `[` or `#` after its leading blanks.
fn lines_cut_safe(text: &str) -> bool {
    text.split('\n')
        .all(|line| !line.trim_start_matches([' ', '\t']).starts_with(['[', '#']))
}

/// Writes a key: bare when it can be, quoted otherwise.
pub(crate) fn write_key(key: &str, out: &mut String) {
    // Writing to a `String` never fails.
    let _ = out.key(TomlKeyBuilder::new(key).as_default());
}

/// Fixed (standard): the bytes of the hour and the minutes of a time of RFC 3339, `HH:MM`.
const HOUR_MINUTE_BYTES: usize = 5;

/// Whether `text` starts as a date of RFC 3339: the four digits of a year, then a dash. The
/// one definition, for the writing of a date and the shape of a value alike.
pub(crate) fn starts_as_date(text: &str) -> bool {
    matches!(text.as_bytes(), [y0, y1, y2, y3, b'-', ..]
        if [y0, y1, y2, y3].iter().all(|digit| digit.is_ascii_digit()))
}

/// Whether `text` starts as a time of RFC 3339: the two bytes of an hour, then a colon.
pub(crate) fn starts_as_time(text: &str) -> bool {
    matches!(text.as_bytes(), [_, _, b':', ..])
}

/// Writes a date or a time as read, in the canonical form TOML 1.0 reads: `T` between the
/// date and the time, `Z` for universal time, and the seconds a time without them lacks
/// (`07:32` is written `07:32:00`).
pub(crate) fn write_date_time(raw: &str, out: &mut String) {
    // A full date of RFC 3339, `YYYY-MM-DD`, which TOML 1.0 reads: the date the foundation
    // writes at the head of a universal time.
    use t3dd_base::DATE_TEXT_BYTES;
    let time_at = if starts_as_date(raw) {
        // The date, its separator, then the time.
        if raw.len() > DATE_TEXT_BYTES {
            Some(DATE_TEXT_BYTES + 1)
        } else {
            None
        }
    } else if starts_as_time(raw) {
        Some(0)
    } else {
        None
    };
    let Some(time_at) = time_at else {
        out.push_str(raw);
        return;
    };
    if time_at > 0 {
        out.push_str(raw.get(..DATE_TEXT_BYTES).unwrap_or_default());
        out.push('T');
    }
    let time = raw.get(time_at..).unwrap_or_default();
    // `HH:MM`, then the seconds when the time has them.
    out.push_str(time.get(..HOUR_MINUTE_BYTES).unwrap_or(time));
    let rest = time.get(HOUR_MINUTE_BYTES..).unwrap_or_default();
    if !rest.starts_with(':') {
        out.push_str(":00");
    }
    for character in rest.chars() {
        out.push(if character == 'z' { 'Z' } else { character });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "engine")]
    use t3dd_base::test_support::Draws;

    #[test]
    fn a_date_starts_with_the_four_digits_of_its_year() {
        assert!(starts_as_date("1979-05-27"));
        assert!(!starts_as_date("abcd-ef"));
        assert!(!starts_as_date("-100-"));
    }

    #[cfg(feature = "engine")]
    fn shaped(formatted: &str) -> String {
        let mut out = String::new();
        write_shaped(formatted, &mut out);
        out
    }

    #[cfg(feature = "engine")]
    #[test]
    fn float_text_shape_same_for_both_formatters() {
        let mut draws = Draws::new(0x9e37_79b9_7f4a_7c15);
        let mut ryu_buffer = ryu::Buffer::new();
        let mut zmij_buffer = zmij::Buffer::new();
        for _ in 0..200_000 {
            let bits = draws.number();
            let single = f32::from_bits(t3dd_base::high_half(bits));
            if single.is_finite() {
                let by_ryu = shaped(ryu_buffer.format_finite(single));
                let by_zmij = shaped(zmij_buffer.format_finite(single));
                assert_eq!(by_ryu, by_zmij, "f32 {single:e}");
                assert_eq!(
                    by_ryu.parse::<f32>().map(f32::to_bits),
                    Ok(single.to_bits())
                );
            }
            let double = f64::from_bits(bits);
            if double.is_finite() {
                let by_ryu = shaped(ryu_buffer.format_finite(double));
                let by_zmij = shaped(zmij_buffer.format_finite(double));
                assert_eq!(by_ryu, by_zmij, "f64 {double:e}");
                assert_eq!(
                    by_ryu.parse::<f64>().map(f64::to_bits),
                    Ok(double.to_bits())
                );
            }
        }
    }

    #[test]
    fn floats_take_the_canonical_shape() {
        let cases: [(f64, &str); 12] = [
            (1.0, "1.0"),
            (0.1, "0.1"),
            (-3.25, "-3.25"),
            (12.5, "12.5"),
            (100.0, "100.0"),
            (0.00001, "0.00001"),
            (0.000001, "1e-6"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e16"),
            (1.5e300, "1.5e300"),
            (-0.0, "-0.0"),
            (0.0, "0.0"),
        ];
        for (value, text) in cases {
            let mut out = String::new();
            assert_eq!(write_f64(value, &mut out), FloatWritten::Exact);
            assert_eq!(out, text);
        }
        let mut out = String::new();
        assert_eq!(write_f64(f64::NAN, &mut out), FloatWritten::NotANumber);
        assert_eq!(write_f64(f64::NEG_INFINITY, &mut out), FloatWritten::Exact);
        assert_eq!(out, "nan-inf");
    }

    #[cfg(feature = "engine")]
    #[test]
    fn a_float_of_32_bits_takes_its_own_shortest_text() {
        let mut out = String::new();
        assert_eq!(write_f32(0.1, &mut out), FloatWritten::Exact);
        assert_eq!(write_f32(f32::NEG_INFINITY, &mut out), FloatWritten::Exact);
        assert_eq!(out, "0.1-inf");
    }

    #[cfg(feature = "engine")]
    #[test]
    fn subnormals_and_extremes_read_back_to_their_bits() {
        let singles = [
            f32::MIN_POSITIVE,
            f32::from_bits(1),
            f32::MAX,
            f32::MIN,
            -0.0,
        ];
        for value in singles {
            let mut out = String::new();
            write_f32(value, &mut out);
            assert_eq!(
                out.parse::<f32>().map(f32::to_bits),
                Ok(value.to_bits()),
                "{out}"
            );
        }
        let doubles = [
            f64::MIN_POSITIVE,
            f64::from_bits(1),
            f64::MAX,
            f64::MIN,
            -0.0,
        ];
        for value in doubles {
            let mut out = String::new();
            write_f64(value, &mut out);
            assert_eq!(
                out.parse::<f64>().map(f64::to_bits),
                Ok(value.to_bits()),
                "{out}"
            );
        }
    }

    #[test]
    fn integers_past_the_signed_ones_are_texts() {
        let mut out = String::new();
        write_u64(u64::MAX, &mut out);
        out.push(' ');
        write_u64(7, &mut out);
        out.push(' ');
        write_i64(i64::MIN, &mut out);
        assert_eq!(out, "\"18446744073709551615\" 7 -9223372036854775808");
    }

    #[test]
    fn dates_take_the_form_toml_1_0_reads() {
        let cases = [
            ("1979-05-27 07:32:00Z", "1979-05-27T07:32:00Z"),
            ("1979-05-27t07:32z", "1979-05-27T07:32:00Z"),
            ("07:32", "07:32:00"),
            ("07:32:11.5", "07:32:11.5"),
            ("1979-05-27", "1979-05-27"),
            ("1979-05-27T07:32-07:00", "1979-05-27T07:32:00-07:00"),
        ];
        for (raw, canonical) in cases {
            let mut out = String::new();
            write_date_time(raw, &mut out);
            assert_eq!(out, canonical);
        }
    }

    #[test]
    fn texts_never_use_an_escape_of_toml_1_1() {
        let mut out = String::new();
        write_text("a\u{1b}b\nc", false, &mut out);
        assert_eq!(out, "\"a\\u001Bb\\nc\"");
        out.clear();
        write_text("line\nnext", true, &mut out);
        assert_eq!(out, "\"\"\"\nline\nnext\"\"\"");
    }
}
