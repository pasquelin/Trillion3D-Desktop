//! The documents the tool reads and writes: the answers of Cargo, the results of the measures.
//!
//! The JSON is `serde_json`'s, the one implementation of the workspace
//! (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, §15.1); what lives here is how the tool builds its values and how
//! it reads a document whose shape it knows, naming the document in every error.

use std::time::Duration;

use serde_json::{Map, Number, Value};

use crate::error::{Error, Result};

/// An object built from its members, in order: the order of the document written.
pub fn object<'a>(members: impl IntoIterator<Item = (&'a str, Value)>) -> Value {
    Value::Object(
        members
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect::<Map<String, Value>>(),
    )
}

/// A string value.
pub fn string(text: impl Into<String>) -> Value {
    Value::String(text.into())
}

/// A string value, or `null` when the text is unknown.
pub fn optional_string(text: Option<&str>) -> Value {
    text.map_or(Value::Null, string)
}

/// A whole, non-negative number.
pub fn count(number: usize) -> Value {
    Value::from(number)
}

/// An array of strings.
pub fn strings<'a>(texts: impl IntoIterator<Item = &'a str>) -> Value {
    Value::Array(texts.into_iter().map(string).collect())
}

/// A duration in seconds, to the microsecond: the decimal written with six figures after the
/// point, read back as the nearest number, which `serde_json` writes in its shortest form.
pub fn seconds(duration: Duration) -> Value {
    format!("{}.{:06}", duration.as_secs(), duration.subsec_micros())
        .parse::<f64>()
        .ok()
        .and_then(Number::from_f64)
        .map_or(Value::Null, Value::Number)
}

/// The value of a whole, non-negative number that fits in 32 bits.
pub fn as_u32(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|number| u32::try_from(number).ok())
}

/// The value as indented text, ending with a line break.
pub fn pretty(value: &Value) -> String {
    // A `Value` always serializes: its keys are texts and its numbers finite (serde_json makes
    // no `Value` of a non-finite float), and the writer is a `String`, which never fails. The
    // empty text of the error case cannot happen.
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

/// Reads a document whose shape is known, naming the document in every error: what is
/// missing, or of another type, is reported against where the document came from.
#[derive(Clone, Copy)]
pub struct Shape<'o> {
    origin: &'o str,
}

impl<'o> Shape<'o> {
    /// The shape of the document that came from `origin`, as a message names it.
    pub const fn of(origin: &'o str) -> Self {
        Self { origin }
    }

    /// Reads the document.
    pub fn parse(self, text: &str) -> Result<Value> {
        serde_json::from_str(text).map_err(|source| Error::Json {
            origin: self.origin.to_owned(),
            source,
        })
    }

    /// The error for a document that lacks `expected`.
    pub fn error(self, expected: &str) -> Error {
        Error::UnexpectedShape {
            origin: self.origin.to_owned(),
            expected: expected.to_owned(),
        }
    }

    /// The member `key` of an object, of any type.
    pub fn field<'a>(self, value: &'a Value, key: &str) -> Result<&'a Value> {
        value
            .get(key)
            .ok_or_else(|| self.error(&format!("member `{key}`")))
    }

    /// The member `key` of an object, a string.
    pub fn string<'a>(self, value: &'a Value, key: &str) -> Result<&'a str> {
        value
            .get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| self.error(&format!("string `{key}`")))
    }

    /// The member `key` of an object, an array.
    pub fn array<'a>(self, value: &'a Value, key: &str) -> Result<&'a [Value]> {
        value
            .get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .ok_or_else(|| self.error(&format!("array `{key}`")))
    }

    /// The member `key` of an object, an array of strings.
    pub fn strings<'a>(self, value: &'a Value, key: &str) -> Result<Vec<&'a str>> {
        self.array(value, key)?
            .iter()
            .map(|element| {
                element
                    .as_str()
                    .ok_or_else(|| self.error(&format!("string in `{key}`")))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_seconds_to_the_microsecond() {
        assert_eq!(
            seconds(Duration::from_micros(1_234_567)).to_string(),
            "1.234567"
        );
        assert_eq!(seconds(Duration::from_secs(2)).to_string(), "2.0");
        // What is under the microsecond is not written.
        assert_eq!(
            seconds(Duration::from_nanos(611_000_999)).to_string(),
            "0.611"
        );
    }

    #[test]
    fn keeps_the_order_of_the_members() {
        let value = object([("b", count(1)), ("a", string("x"))]);
        assert_eq!(value.to_string(), r#"{"b":1,"a":"x"}"#);
        assert!(pretty(&value).ends_with("}\n"));
    }

    #[test]
    fn names_the_document_in_its_errors() {
        let shape = Shape::of("the answer of a test");
        let refused = shape.parse("{").err().map(|error| error.to_string());
        assert!(
            refused
                .as_deref()
                .is_some_and(|message| message.contains("the answer of a test")),
            "{refused:?}"
        );
        let value = object([("n", count(4_294_967_296))]);
        assert_eq!(value.get("n").and_then(as_u32), None);
        assert!(shape.string(&value, "n").is_err());
    }
}
