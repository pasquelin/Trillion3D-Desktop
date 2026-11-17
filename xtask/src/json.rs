//! A small JSON reader and writer.
//!
//! The tool reads the JSON that Cargo prints and answers in JSON. It has no dependency, so
//! the little it needs of the format lives here. A number keeps the text that spells it:
//! nothing is rounded on the way in or on the way out.

use std::fmt::{self, Write as _};
use std::time::Duration;

use crate::error::{Error, Result as ToolResult};

/// Deepest nesting of arrays and objects the reader accepts.
///
/// Not a tunable: it bounds the recursion of the reader, so that a malformed document
/// cannot exhaust the stack. The documents Cargo prints nest less than ten levels deep.
const MAX_DEPTH: usize = 64;

/// One level of indentation in the text the writer produces.
const INDENT: &str = "  ";

/// Number of hexadecimal digits in a `\u` escape, fixed by the JSON grammar.
const UNICODE_ESCAPE_DIGITS: usize = 4;

/// Radix of the digits of a `\u` escape, fixed by the JSON grammar.
const HEX_RADIX: u32 = 16;

/// A JSON value.
#[derive(Debug, PartialEq)]
pub enum Value {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number, kept as the text that spells it.
    Number(String),
    /// A string, unescaped.
    String(String),
    /// An array.
    Array(Vec<Value>),
    /// An object: its members, in the order of the document.
    Object(Vec<(String, Value)>),
}

impl Value {
    /// A string value.
    pub fn string(text: impl Into<String>) -> Self {
        Self::String(text.into())
    }

    /// A string value, or `null` when the text is unknown.
    pub fn optional_string(text: Option<&str>) -> Self {
        text.map_or(Self::Null, Self::string)
    }

    /// A whole, non-negative number.
    pub fn count(number: usize) -> Self {
        Self::Number(number.to_string())
    }

    /// A duration in seconds, written to the microsecond.
    pub fn seconds(duration: Duration) -> Self {
        Self::Number(format!(
            "{}.{:06}",
            duration.as_secs(),
            duration.subsec_micros()
        ))
    }

    /// An array of strings.
    pub fn strings<'a>(texts: impl IntoIterator<Item = &'a str>) -> Self {
        Self::Array(texts.into_iter().map(Self::string).collect())
    }

    /// An object built from its members, in order.
    pub fn object<'a>(members: impl IntoIterator<Item = (&'a str, Value)>) -> Self {
        Self::Object(
            members
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }

    /// The member of an object named `key`; `None` on anything else than an object.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Object(members) => members
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// The text of a string value.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    /// The elements of an array value.
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Self::Array(elements) => Some(elements),
            _ => None,
        }
    }

    /// The value of a number spelled as a whole, non-negative number that fits in 32 bits.
    pub fn as_u32(&self) -> Option<u32> {
        match self {
            Self::Number(text) => text.parse().ok(),
            _ => None,
        }
    }

    /// Whether the value is `null`.
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// The value as indented text, ending with a line break.
    pub fn to_pretty_string(&self) -> String {
        let mut text = String::new();
        self.write(&mut text, 0);
        text.push('\n');
        text
    }

    fn write(&self, text: &mut String, level: usize) {
        match self {
            Self::Null => text.push_str("null"),
            Self::Bool(true) => text.push_str("true"),
            Self::Bool(false) => text.push_str("false"),
            Self::Number(number) => text.push_str(number),
            Self::String(string) => write_string(string, text),
            Self::Array(elements) if elements.iter().all(Self::is_scalar) => {
                text.push('[');
                for (index, element) in elements.iter().enumerate() {
                    if index > 0 {
                        text.push_str(", ");
                    }
                    element.write(text, level);
                }
                text.push(']');
            }
            Self::Array(elements) => {
                text.push('[');
                for (index, element) in elements.iter().enumerate() {
                    text.push_str(if index > 0 { ",\n" } else { "\n" });
                    indent(text, level + 1);
                    element.write(text, level + 1);
                }
                text.push('\n');
                indent(text, level);
                text.push(']');
            }
            Self::Object(members) if members.is_empty() => text.push_str("{}"),
            Self::Object(members) => {
                text.push('{');
                for (index, (key, value)) in members.iter().enumerate() {
                    text.push_str(if index > 0 { ",\n" } else { "\n" });
                    indent(text, level + 1);
                    write_string(key, text);
                    text.push_str(": ");
                    value.write(text, level + 1);
                }
                text.push('\n');
                indent(text, level);
                text.push('}');
            }
        }
    }

    fn is_scalar(&self) -> bool {
        !matches!(self, Self::Array(_) | Self::Object(_))
    }
}

/// A text as a quoted JSON string. The escapes are also those of a TOML basic string:
/// the same text is one in both formats.
pub fn quote(text: &str) -> String {
    let mut quoted = String::new();
    write_string(text, &mut quoted);
    quoted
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
    pub fn parse(self, text: &str) -> ToolResult<Value> {
        parse(text).map_err(|source| Error::Json {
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
    pub fn field<'a>(self, value: &'a Value, key: &str) -> ToolResult<&'a Value> {
        value
            .get(key)
            .ok_or_else(|| self.error(&format!("member `{key}`")))
    }

    /// The member `key` of an object, a string.
    pub fn string<'a>(self, value: &'a Value, key: &str) -> ToolResult<&'a str> {
        value
            .get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| self.error(&format!("string `{key}`")))
    }

    /// The member `key` of an object, an array.
    pub fn array<'a>(self, value: &'a Value, key: &str) -> ToolResult<&'a [Value]> {
        value
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| self.error(&format!("array `{key}`")))
    }

    /// The member `key` of an object, an array of strings.
    pub fn strings<'a>(self, value: &'a Value, key: &str) -> ToolResult<Vec<&'a str>> {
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

fn indent(text: &mut String, level: usize) {
    for _ in 0..level {
        text.push_str(INDENT);
    }
}

fn write_string(string: &str, text: &mut String) {
    text.push('"');
    for character in string.chars() {
        match character {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            control if control.is_control() => {
                // A control character fits in one UTF-16 unit, one `\u` escape. Writing
                // into a string cannot fail.
                let _ = write!(text, "\\u{:0UNICODE_ESCAPE_DIGITS$x}", u32::from(control));
            }
            plain => text.push(plain),
        }
    }
    text.push('"');
}

/// Why reading a JSON document stopped.
#[derive(Debug, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// The document ends in the middle of a value.
    UnexpectedEnd,
    /// A character that the grammar does not allow at this place.
    UnexpectedCharacter,
    /// A number that the grammar does not allow.
    InvalidNumber,
    /// An escape sequence that the grammar does not allow, or that names no character.
    InvalidEscape,
    /// A raw control character inside a string.
    ControlCharacter,
    /// Arrays and objects nested deeper than the reader accepts.
    TooDeep,
    /// Something follows the value.
    TrailingCharacters,
}

/// Where and why reading a JSON document stopped.
#[derive(Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Offset in the text, in bytes, where reading stopped.
    pub offset: usize,
    /// Why it stopped.
    pub kind: ParseErrorKind,
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            ParseErrorKind::UnexpectedEnd => "the document ends in the middle of a value",
            ParseErrorKind::UnexpectedCharacter => "unexpected character",
            ParseErrorKind::InvalidNumber => "invalid number",
            ParseErrorKind::InvalidEscape => "invalid escape sequence",
            ParseErrorKind::ControlCharacter => "raw control character in a string",
            ParseErrorKind::TooDeep => "arrays and objects are nested too deep",
            ParseErrorKind::TrailingCharacters => "something follows the value",
        };
        write!(formatter, "invalid JSON at byte {}: {reason}", self.offset)
    }
}

impl std::error::Error for ParseError {}

/// Reads one JSON document.
pub fn parse(text: &str) -> Result<Value, ParseError> {
    let mut reader = Reader { text, position: 0 };
    let value = reader.value(0)?;
    reader.skip_whitespace();
    if reader.position < text.len() {
        return reader.fail(ParseErrorKind::TrailingCharacters);
    }
    Ok(value)
}

struct Reader<'a> {
    text: &'a str,
    position: usize,
}

impl Reader<'_> {
    fn fail<T>(&self, kind: ParseErrorKind) -> Result<T, ParseError> {
        Err(ParseError {
            offset: self.position,
            kind,
        })
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.position).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.position += 1;
        }
    }

    /// Consumes `expected` if it comes next; says whether it did.
    fn eat(&mut self, expected: u8) -> bool {
        let found = self.peek() == Some(expected);
        if found {
            self.position += 1;
        }
        found
    }

    fn value(&mut self, depth: usize) -> Result<Value, ParseError> {
        self.skip_whitespace();
        match self.peek() {
            None => self.fail(ParseErrorKind::UnexpectedEnd),
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => self.string().map(Value::String),
            Some(b't') => self.literal("true", Value::Bool(true)),
            Some(b'f') => self.literal("false", Value::Bool(false)),
            Some(b'n') => self.literal("null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => self.fail(ParseErrorKind::UnexpectedCharacter),
        }
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, ParseError> {
        if self
            .text
            .as_bytes()
            .get(self.position..)
            .is_some_and(|rest| rest.starts_with(word.as_bytes()))
        {
            self.position += word.len();
            Ok(value)
        } else {
            self.fail(ParseErrorKind::UnexpectedCharacter)
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.position;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.position += 1;
        }
        self.position - start
    }

    fn number(&mut self) -> Result<Value, ParseError> {
        let start = self.position;
        self.eat(b'-');
        // The grammar allows a lone zero or digits that do not start with zero.
        if !self.eat(b'0') && self.digits() == 0 {
            return self.fail(ParseErrorKind::InvalidNumber);
        }
        if self.eat(b'.') && self.digits() == 0 {
            return self.fail(ParseErrorKind::InvalidNumber);
        }
        if self.eat(b'e') || self.eat(b'E') {
            if !self.eat(b'+') {
                self.eat(b'-');
            }
            if self.digits() == 0 {
                return self.fail(ParseErrorKind::InvalidNumber);
            }
        }
        if matches!(self.peek(), Some(b'0'..=b'9')) {
            return self.fail(ParseErrorKind::InvalidNumber);
        }
        match self.text.get(start..self.position) {
            Some(spelling) => Ok(Value::Number(spelling.to_owned())),
            None => self.fail(ParseErrorKind::InvalidNumber),
        }
    }

    fn string(&mut self) -> Result<String, ParseError> {
        // The caller saw the opening quote.
        self.position += 1;
        let mut string = String::new();
        loop {
            let start = self.position;
            while self
                .peek()
                .is_some_and(|byte| byte != b'"' && byte != b'\\' && byte >= b' ')
            {
                self.position += 1;
            }
            // The run starts and ends next to an ASCII byte: both are character boundaries.
            match self.text.get(start..self.position) {
                Some(run) => string.push_str(run),
                None => return self.fail(ParseErrorKind::UnexpectedCharacter),
            }
            match self.peek() {
                None => return self.fail(ParseErrorKind::UnexpectedEnd),
                Some(b'"') => {
                    self.position += 1;
                    return Ok(string);
                }
                Some(b'\\') => {
                    self.position += 1;
                    string.push(self.escape()?);
                }
                Some(_) => return self.fail(ParseErrorKind::ControlCharacter),
            }
        }
    }

    fn escape(&mut self) -> Result<char, ParseError> {
        let Some(letter) = self.peek() else {
            return self.fail(ParseErrorKind::UnexpectedEnd);
        };
        self.position += 1;
        match letter {
            b'"' => Ok('"'),
            b'\\' => Ok('\\'),
            b'/' => Ok('/'),
            b'b' => Ok('\u{0008}'),
            b'f' => Ok('\u{000C}'),
            b'n' => Ok('\n'),
            b'r' => Ok('\r'),
            b't' => Ok('\t'),
            b'u' => self.unicode_escape(),
            _ => self.fail(ParseErrorKind::InvalidEscape),
        }
    }

    /// Reads what follows `\u`: one UTF-16 unit, or two when the first opens a pair.
    fn unicode_escape(&mut self) -> Result<char, ParseError> {
        let first = self.utf16_unit()?;
        if let Some(character) = char::from_u32(u32::from(first)) {
            return Ok(character);
        }
        // `first` is half of a surrogate pair: the other half must follow.
        if !(self.eat(b'\\') && self.eat(b'u')) {
            return self.fail(ParseErrorKind::InvalidEscape);
        }
        let second = self.utf16_unit()?;
        match char::decode_utf16([first, second]).next() {
            Some(Ok(character)) => Ok(character),
            _ => self.fail(ParseErrorKind::InvalidEscape),
        }
    }

    fn utf16_unit(&mut self) -> Result<u16, ParseError> {
        let end = self.position + UNICODE_ESCAPE_DIGITS;
        let digits = self.text.as_bytes().get(self.position..end);
        // Checked digit by digit: the standard parser would also accept a leading sign.
        let unit = digits
            .filter(|digits| digits.iter().all(u8::is_ascii_hexdigit))
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u16::from_str_radix(digits, HEX_RADIX).ok());
        match unit {
            Some(unit) => {
                self.position = end;
                Ok(unit)
            }
            None => self.fail(ParseErrorKind::InvalidEscape),
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, ParseError> {
        if depth >= MAX_DEPTH {
            return self.fail(ParseErrorKind::TooDeep);
        }
        // The caller saw the opening bracket.
        self.position += 1;
        let mut elements = Vec::new();
        self.skip_whitespace();
        if self.eat(b']') {
            return Ok(Value::Array(elements));
        }
        loop {
            elements.push(self.value(depth + 1)?);
            self.skip_whitespace();
            if self.eat(b']') {
                return Ok(Value::Array(elements));
            }
            if !self.eat(b',') {
                return self.fail_on_separator();
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, ParseError> {
        if depth >= MAX_DEPTH {
            return self.fail(ParseErrorKind::TooDeep);
        }
        // The caller saw the opening brace.
        self.position += 1;
        let mut members = Vec::new();
        self.skip_whitespace();
        if self.eat(b'}') {
            return Ok(Value::Object(members));
        }
        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return self.fail_on_separator();
            }
            let key = self.string()?;
            self.skip_whitespace();
            if !self.eat(b':') {
                return self.fail_on_separator();
            }
            members.push((key, self.value(depth + 1)?));
            self.skip_whitespace();
            if self.eat(b'}') {
                return Ok(Value::Object(members));
            }
            if !self.eat(b',') {
                return self.fail_on_separator();
            }
        }
    }

    /// The error for a missing separator: the end of the text, or the wrong character.
    fn fail_on_separator<T>(&self) -> Result<T, ParseError> {
        match self.peek() {
            None => self.fail(ParseErrorKind::UnexpectedEnd),
            Some(_) => self.fail(ParseErrorKind::UnexpectedCharacter),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(text: &str) -> Option<ParseErrorKind> {
        parse(text).err().map(|error| error.kind)
    }

    #[test]
    fn reads_every_kind_of_value() -> Result<(), ParseError> {
        let value = parse(r#" {"a": [1, -2.5e3, true, false, null], "b": {"c": "d"}, "e": {}} "#)?;
        let a = value.get("a").and_then(Value::as_array);
        assert_eq!(
            a,
            Some(
                &[
                    Value::Number("1".to_owned()),
                    Value::Number("-2.5e3".to_owned()),
                    Value::Bool(true),
                    Value::Bool(false),
                    Value::Null,
                ][..]
            )
        );
        assert_eq!(
            value
                .get("b")
                .and_then(|b| b.get("c"))
                .and_then(Value::as_str),
            Some("d")
        );
        assert_eq!(value.get("e"), Some(&Value::Object(Vec::new())));
        assert_eq!(value.get("missing"), None);
        Ok(())
    }

    #[test]
    fn reads_whole_numbers_only_as_whole_numbers() -> Result<(), ParseError> {
        assert_eq!(parse("5")?.as_u32(), Some(5));
        assert_eq!(parse("0")?.as_u32(), Some(0));
        assert_eq!(parse("-1")?.as_u32(), None);
        assert_eq!(parse("1.0")?.as_u32(), None);
        assert_eq!(parse("4294967296")?.as_u32(), None);
        assert_eq!(parse("\"5\"")?.as_u32(), None);
        Ok(())
    }

    #[test]
    fn unescapes_strings() -> Result<(), ParseError> {
        let value = parse(r#""a\"b\\c\/d\n\t\u00e9\ud83d\ude00 é""#)?;
        assert_eq!(value.as_str(), Some("a\"b\\c/d\n\t\u{e9}\u{1f600} é"));
        Ok(())
    }

    #[test]
    fn refuses_malformed_documents() {
        assert_eq!(kind_of(""), Some(ParseErrorKind::UnexpectedEnd));
        assert_eq!(kind_of("[1, 2"), Some(ParseErrorKind::UnexpectedEnd));
        assert_eq!(
            kind_of("{\"a\" 1}"),
            Some(ParseErrorKind::UnexpectedCharacter)
        );
        assert_eq!(kind_of("{a: 1}"), Some(ParseErrorKind::UnexpectedCharacter));
        assert_eq!(kind_of("[1 2]"), Some(ParseErrorKind::UnexpectedCharacter));
        assert_eq!(kind_of("nul"), Some(ParseErrorKind::UnexpectedCharacter));
        assert_eq!(kind_of("01"), Some(ParseErrorKind::InvalidNumber));
        assert_eq!(kind_of("1."), Some(ParseErrorKind::InvalidNumber));
        assert_eq!(kind_of("-"), Some(ParseErrorKind::InvalidNumber));
        assert_eq!(kind_of("1e"), Some(ParseErrorKind::InvalidNumber));
        assert_eq!(kind_of("\"a"), Some(ParseErrorKind::UnexpectedEnd));
        assert_eq!(kind_of("\"\\x\""), Some(ParseErrorKind::InvalidEscape));
        assert_eq!(kind_of("\"\\u+0041\""), Some(ParseErrorKind::InvalidEscape));
        assert_eq!(kind_of("\"\\ud83d\""), Some(ParseErrorKind::InvalidEscape));
        assert_eq!(
            kind_of("\"\\ude00\\ud83d\""),
            Some(ParseErrorKind::InvalidEscape)
        );
        assert_eq!(kind_of("\"a\nb\""), Some(ParseErrorKind::ControlCharacter));
        assert_eq!(kind_of("1 2"), Some(ParseErrorKind::TrailingCharacters));
    }

    #[test]
    fn bounds_the_nesting() {
        let deep = "[".repeat(MAX_DEPTH + 1);
        assert_eq!(kind_of(&deep), Some(ParseErrorKind::TooDeep));
        let allowed = format!("{}{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
        assert_eq!(kind_of(&allowed), None);
        // Objects count as arrays do.
        let deep_objects = "{\"a\":".repeat(MAX_DEPTH + 1);
        assert_eq!(kind_of(&deep_objects), Some(ParseErrorKind::TooDeep));
        let allowed_objects = format!("{}1{}", "{\"a\":".repeat(MAX_DEPTH), "}".repeat(MAX_DEPTH));
        assert_eq!(kind_of(&allowed_objects), None);
    }

    #[test]
    fn keeps_the_spelling_of_every_number_the_grammar_allows() -> Result<(), ParseError> {
        for number in ["-0", "1E+2", "0.5e-3", "-12.25E7", "0"] {
            assert_eq!(parse(number)?, Value::Number(number.to_owned()), "{number}");
        }
        Ok(())
    }

    #[test]
    fn reads_every_escape_in_values_and_keys() -> Result<(), ParseError> {
        assert_eq!(parse(r#""\b\f""#)?.as_str(), Some("\u{8}\u{c}"));
        let value = parse(r#"{"a\tb\u00e9": 1}"#)?;
        assert_eq!(
            value.get("a\tb\u{e9}"),
            Some(&Value::Number("1".to_owned()))
        );
        // A high surrogate must be followed by a low one, not by any unit.
        assert_eq!(
            kind_of(r#""\ud83d\u0041""#),
            Some(ParseErrorKind::InvalidEscape)
        );
        Ok(())
    }

    #[test]
    fn writes_control_characters_as_escapes_and_reads_them_back() -> Result<(), ParseError> {
        for text in ["\u{7f}", "\u{85}", "a\u{0}b"] {
            let written = quote(text);
            assert!(written.contains("\\u00"), "{written}");
            assert_eq!(parse(&written)?.as_str(), Some(text));
        }
        Ok(())
    }

    #[test]
    fn writes_what_it_reads_back() -> Result<(), ParseError> {
        let value = Value::object([
            (
                "text",
                Value::string("a \"quoted\" line\nwith a tab\t, a bell \u{7} and é"),
            ),
            ("count", Value::count(12)),
            ("seconds", Value::seconds(Duration::new(3, 1_500_000))),
            ("flags", Value::Array(vec![Value::Bool(true), Value::Null])),
            ("names", Value::strings(["a", "b"])),
            (
                "nested",
                Value::Array(vec![Value::object([("k", Value::Array(Vec::new()))])]),
            ),
            ("unknown", Value::optional_string(None)),
            ("empty", Value::Object(Vec::new())),
        ]);
        let text = value.to_pretty_string();
        assert!(text.contains("\"seconds\": 3.001500"), "{text}");
        assert!(text.contains("\"names\": [\"a\", \"b\"]"), "{text}");
        assert!(text.contains("\\u0007"), "{text}");
        assert!(text.ends_with("}\n"), "{text}");
        assert_eq!(parse(&text)?, value);
        Ok(())
    }
}
