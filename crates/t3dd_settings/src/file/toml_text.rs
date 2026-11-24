//! The text of a value in TOML 1.0, for the files of the author (`docs/design/reglages.md`
//! §3.11: they are written in TOML 1.0, read in 1.1). Behind the option `author-files`, with
//! the reader of those files.

use core::fmt::Write as _;

use crate::file::text::{Plain, float_text};

/// Writes `text` as a basic string of TOML 1.0: the escapes it shares with JSON only.
pub(crate) use crate::file::text::json_string as toml_string;

/// Writes a float of TOML: `inf`, `-inf` and `nan` by hand, which TOML holds and the writer
/// of the shortest text does not define; any other by its shortest text of width `bits`.
pub(crate) fn toml_float(value: f64, bits: u8, out: &mut String) {
    if value.is_nan() {
        out.push_str("nan");
    } else if value == f64::INFINITY {
        out.push_str("inf");
    } else if value == f64::NEG_INFINITY {
        out.push_str("-inf");
    } else {
        float_text(value, bits, out);
    }
}

/// Writes a key of TOML 1.0: bare when it is made of ASCII letters, digits, `_` and `-`
/// only, quoted otherwise (a setting name, with its dots, is always quoted).
fn toml_key(key: &str, out: &mut String) {
    let bare = !key.is_empty()
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if bare {
        out.push_str(key);
    } else {
        toml_string(key, out);
    }
}

/// Writes `value` in TOML 1.0, on one line: an integer past the signed 64 bits as its
/// decimal text (TOML has no wider integer; the reader reads that form), an empty optional
/// value as an empty inline table, a table inline, without a trailing comma.
pub(crate) fn toml_value(value: &Plain, out: &mut String) {
    match value {
        Plain::Null => out.push_str("{}"),
        Plain::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Plain::Signed(value) => {
            let _ = write!(out, "{value}");
        }
        Plain::Unsigned(value) => match i64::try_from(*value) {
            Ok(_) => {
                let _ = write!(out, "{value}");
            }
            Err(_) => {
                let _ = write!(out, "\"{value}\"");
            }
        },
        Plain::Float(value, bits) => toml_float(*value, *bits, out),
        Plain::Text(text) => toml_string(text, out),
        Plain::List(items) => {
            out.push('[');
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    out.push_str(", ");
                }
                toml_value(item, out);
            }
            out.push(']');
        }
        Plain::Table(fields) if fields.is_empty() => out.push_str("{}"),
        Plain::Table(fields) => {
            out.push_str("{ ");
            for (at, (key, item)) in fields.iter().enumerate() {
                if at > 0 {
                    out.push_str(", ");
                }
                toml_key(key, out);
                out.push_str(" = ");
                toml_value(item, out);
            }
            out.push_str(" }");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toml(value: &Plain) -> String {
        let mut out = String::new();
        toml_value(value, &mut out);
        out
    }

    #[test]
    fn texts_are_escaped_by_the_escapes_of_1_0() {
        let text = Plain::Text(String::from("a\"b\\c\n\u{1}\u{1b}\u{7f}é"));
        assert_eq!(toml(&text), "\"a\\\"b\\\\c\\n\\u0001\\u001B\\u007Fé\"");
    }

    #[test]
    fn floats_that_are_not_finite_are_written_by_hand() {
        assert_eq!(toml(&Plain::Float(f64::INFINITY, 64)), "inf");
        assert_eq!(toml(&Plain::Float(f64::NEG_INFINITY, 64)), "-inf");
        assert_eq!(toml(&Plain::Float(f64::NAN, 64)), "nan");
        assert_eq!(toml(&Plain::Float(0.5, 64)), "0.5");
    }

    #[test]
    fn tables_and_lists_stay_on_one_line() {
        let value = Plain::Table(vec![
            (String::from("named"), Plain::Text(String::from("studio"))),
            (
                String::from("a.b"),
                Plain::List(vec![Plain::Unsigned(1), Plain::Float(0.5, 64)]),
            ),
        ]);
        assert_eq!(toml(&value), "{ named = \"studio\", \"a.b\" = [1, 0.5] }");
        assert_eq!(toml(&Plain::Null), "{}");
        assert_eq!(toml(&Plain::Table(Vec::new())), "{}");
        assert_eq!(toml(&Plain::Unsigned(u64::MAX)), "\"18446744073709551615\"");
    }
}
