//! Our JSON reader (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11, « Le fichier du joueur », point 1): RFC
//! 8259 and nothing more, neither comment nor trailing comma. It gives a flat list of tokens,
//! each with its span, read by an explicit stack, never by a recursive call: no text nests it
//! deeper than `max_depth`. A number without point nor exponent is an integer, any other a
//! float (`str::parse`, exact); a key written twice in one object is marked, at its place.

use crate::file::meaning::EventSink;
use t3dd_reflect::{TextSpan, ValueEvent};

/// What a token is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum JsonKind {
    /// An object: its members follow, a key then a value each.
    Object,
    /// An array: its items follow.
    Array,
    /// The key of a member.
    Key,
    /// A string.
    Text,
    /// An integer within the signed 64 bits.
    Int(i64),
    /// An integer past the signed 64 bits.
    Unsigned(u64),
    /// A float.
    Float(f64),
    /// `true` or `false`.
    Bool(bool),
    /// `null`.
    Null,
    /// A number past the integers of 64 bits or the range of the floats of 64 bits: valid
    /// JSON (RFC 8259 §6), which no setting holds. Its entry alone is refused, kept as
    /// written.
    OutOfRange,
}

/// One token.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct JsonToken {
    /// What it is.
    pub(crate) kind: JsonKind,
    /// Its span; for an object or an array, from its opening to its closing.
    pub(crate) span: TextSpan,
    /// The index past its last token: itself plus one for a scalar or a key, past its last
    /// member for an object or an array.
    pub(crate) end: usize,
    /// For a key or a string: where its text, unescaped, lies in the texts of the document.
    text: (usize, usize),
    /// For a key: written already in the same object; its member is not read.
    pub(crate) duplicate: bool,
}

/// A document read: its tokens and the texts of its strings.
#[derive(Debug, Default)]
pub(crate) struct JsonDocument {
    pub(crate) tokens: Vec<JsonToken>,
    texts: String,
}

/// One member of an object: its key, its value and the index of its value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct JsonEntry<'d> {
    /// The key token.
    pub(crate) key: &'d JsonToken,
    /// The value token.
    pub(crate) value: &'d JsonToken,
    /// The index of the value token, where its own members start.
    pub(crate) value_at: usize,
}

/// A text that is not JSON: where, and why.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct JsonSyntaxError {
    /// The byte where the reading stopped.
    pub(crate) at: usize,
    /// Why, for a person.
    pub(crate) message: &'static str,
}

impl JsonDocument {
    /// The text of a key or a string token.
    pub(crate) fn text(&self, token: &JsonToken) -> &str {
        self.texts.get(token.text.0..token.text.1).unwrap_or("")
    }

    /// The first number out of range in the value at `index`, by its span.
    pub(crate) fn out_of_range(&self, index: usize) -> Option<TextSpan> {
        let end = self.tokens.get(index)?.end;
        self.tokens
            .get(index..end)?
            .iter()
            .find(|token| token.kind == JsonKind::OutOfRange)
            .map(|token| token.span)
    }

    /// The members of the object at `index`: the index of each key, its value right after.
    pub(crate) fn members(&self, index: usize) -> Members<'_> {
        let end = self.tokens.get(index).map_or(index, |token| token.end);
        Members {
            document: self,
            next: index + 1,
            end,
        }
    }

    /// The members of the object at `index`, each with its key and its value read: `members`
    /// yields a key only when its value follows, so no member is passed over.
    pub(crate) fn entries(&self, index: usize) -> impl Iterator<Item = JsonEntry<'_>> {
        self.members(index).filter_map(|key| {
            Some(JsonEntry {
                key: self.tokens.get(key)?,
                value: self.tokens.get(key + 1)?,
                value_at: key + 1,
            })
        })
    }

    /// Gives the events of the value at `index` to `out`, in order: what the reader of the
    /// reflection reads. A member under a key written twice is passed over.
    pub(crate) fn emit(&self, index: usize, out: &mut EventSink<'_>) {
        let Some(first) = self.tokens.get(index) else {
            return;
        };
        let end = first.end;
        // The containers open, with the index past their last token.
        let mut open: Vec<(usize, JsonKind, TextSpan)> = Vec::new();
        let mut at = index;
        while at < end {
            close_until(&mut open, at, out);
            let Some(token) = self.tokens.get(at) else {
                break;
            };
            if token.kind == JsonKind::Key && token.duplicate {
                at = self.tokens.get(at + 1).map_or(at + 1, |value| value.end);
                continue;
            }
            let span = token.span;
            match token.kind {
                JsonKind::Object => {
                    out(ValueEvent::TableStart, span);
                    open.push((token.end, token.kind, span));
                }
                JsonKind::Array => {
                    out(ValueEvent::ListStart, span);
                    open.push((token.end, token.kind, span));
                }
                JsonKind::Key => out(ValueEvent::Key(self.text(token)), span),
                JsonKind::Text => out(ValueEvent::Text(self.text(token)), span),
                JsonKind::Int(value) => out(ValueEvent::Int(value), span),
                JsonKind::Unsigned(value) => out(ValueEvent::Unsigned(value), span),
                JsonKind::Float(value) => out(ValueEvent::Float(value), span),
                JsonKind::Bool(value) => out(ValueEvent::Bool(value), span),
                JsonKind::Null => out(ValueEvent::Null, span),
                // A caller refuses such a value before it reads it (`out_of_range`); given
                // anyway, it is NaN, which the bounds of every float refuse: never an infinity
                // read for a number too big.
                JsonKind::OutOfRange => out(ValueEvent::Float(f64::NAN), span),
            }
            at += 1;
        }
        close_until(&mut open, usize::MAX, out);
    }
}

/// Closes the containers that end at or before `at`.
fn close_until(open: &mut Vec<(usize, JsonKind, TextSpan)>, at: usize, out: &mut EventSink<'_>) {
    while let Some(&(end, kind, span)) = open.last() {
        if end > at {
            break;
        }
        open.pop();
        let closing = TextSpan {
            start: span.end.saturating_sub(1),
            end: span.end,
        };
        let event = if kind == JsonKind::Object {
            ValueEvent::TableEnd
        } else {
            ValueEvent::ListEnd
        };
        out(event, closing);
    }
}

/// The members of an object: the index of each key.
pub(crate) struct Members<'d> {
    document: &'d JsonDocument,
    next: usize,
    end: usize,
}

impl Iterator for Members<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        if self.next >= self.end {
            return None;
        }
        let key = self.next;
        let value = self.document.tokens.get(key + 1)?;
        self.next = value.end;
        Some(key)
    }
}

/// What the reader waits for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Expect {
    /// A value: the document, an item, the value of a member.
    Value,
    /// After `[`: an item or `]`.
    ItemOrClose,
    /// After `{`: a key or `}`.
    KeyOrClose,
    /// After `,` in an object: a key.
    Key,
    /// After a key: `:`.
    Colon,
    /// After a value inside a container: `,` or its closing.
    CommaOrClose,
    /// After the whole document: nothing but white space.
    End,
}

/// Reads `text`, never deeper than `max_depth` objects and arrays. A byte-order mark is the
/// caller's to take away, once, before the positions are counted.
pub(crate) fn parse(text: &str, max_depth: usize) -> Result<JsonDocument, JsonSyntaxError> {
    let bytes = text.as_bytes();
    let mut document = JsonDocument::default();
    // The containers open: the index of their token.
    let mut open: Vec<usize> = Vec::new();
    let mut at = 0;
    let mut expect = Expect::Value;
    let fail = |at: usize, message: &'static str| JsonSyntaxError { at, message };
    loop {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = bytes.get(at) {
            at += 1;
        }
        let Some(&byte) = bytes.get(at) else {
            return if expect == Expect::End {
                mark_duplicates(&mut document);
                Ok(document)
            } else {
                Err(fail(at, "the text ends before its value does"))
            };
        };
        match (expect, byte) {
            (Expect::End, _) => return Err(fail(at, "text after the end of the value")),
            (Expect::Colon, b':') => {
                at += 1;
                expect = Expect::Value;
            }
            (Expect::Colon, _) => return Err(fail(at, "`:` expected after a key")),
            (Expect::CommaOrClose, b',') => {
                at += 1;
                expect = match open.last().map(|index| document.tokens[*index].kind) {
                    Some(JsonKind::Object) => Expect::Key,
                    _ => Expect::Value,
                };
            }
            (Expect::CommaOrClose | Expect::ItemOrClose | Expect::KeyOrClose, b'}' | b']') => {
                let Some(&index) = open.last() else {
                    return Err(fail(at, "a closing without its opening"));
                };
                let wanted = if document.tokens[index].kind == JsonKind::Object {
                    b'}'
                } else {
                    b']'
                };
                if byte != wanted {
                    return Err(fail(at, "a closing that does not match its opening"));
                }
                open.pop();
                at += 1;
                let end = document.tokens.len();
                let token = &mut document.tokens[index];
                token.end = end;
                token.span.end = at;
                expect = after_value(&open);
            }
            (Expect::CommaOrClose, _) => return Err(fail(at, "`,` or a closing expected")),
            (Expect::KeyOrClose | Expect::Key, b'"') => {
                let start = at;
                let unescaped = read_string(text, &mut at, &mut document.texts)?;
                push(&mut document, JsonKind::Key, start, at, unescaped);
                expect = Expect::Colon;
            }
            (Expect::KeyOrClose | Expect::Key, _) => {
                return Err(fail(at, "a key, in double quotes, expected"));
            }
            (Expect::Value | Expect::ItemOrClose, b'{' | b'[') => {
                if open.len() >= max_depth {
                    return Err(fail(at, "nested deeper than any setting allows"));
                }
                let kind = if byte == b'{' {
                    JsonKind::Object
                } else {
                    JsonKind::Array
                };
                open.push(document.tokens.len());
                push(&mut document, kind, at, at + 1, (0, 0));
                at += 1;
                expect = if kind == JsonKind::Object {
                    Expect::KeyOrClose
                } else {
                    Expect::ItemOrClose
                };
            }
            (Expect::Value | Expect::ItemOrClose, _) => {
                let start = at;
                let (kind, unescaped) = read_scalar(text, &mut at, &mut document.texts)?;
                push(&mut document, kind, start, at, unescaped);
                expect = after_value(&open);
            }
        }
    }
}

/// What follows a value: a separator inside a container, the end otherwise.
fn after_value(open: &[usize]) -> Expect {
    if open.is_empty() {
        Expect::End
    } else {
        Expect::CommaOrClose
    }
}

/// Adds a token from `start` to `end`.
fn push(
    document: &mut JsonDocument,
    kind: JsonKind,
    start: usize,
    end: usize,
    text: (usize, usize),
) {
    let index = document.tokens.len();
    document.tokens.push(JsonToken {
        kind,
        span: TextSpan { start, end },
        end: index + 1,
        text,
        duplicate: false,
    });
}

/// Reads a scalar at `at`: a string, a number, `true`, `false` or `null`.
fn read_scalar(
    text: &str,
    at: &mut usize,
    texts: &mut String,
) -> Result<(JsonKind, (usize, usize)), JsonSyntaxError> {
    let bytes = text.as_bytes();
    let start = *at;
    let word = |at: &mut usize, word: &[u8], kind| {
        if bytes.get(start..start + word.len()) == Some(word) {
            *at = start + word.len();
            Ok((kind, (0, 0)))
        } else {
            Err(JsonSyntaxError {
                at: start,
                message: "a value expected",
            })
        }
    };
    match bytes.get(start) {
        Some(b'"') => read_string(text, at, texts).map(|text| (JsonKind::Text, text)),
        Some(b't') => word(at, b"true", JsonKind::Bool(true)),
        Some(b'f') => word(at, b"false", JsonKind::Bool(false)),
        Some(b'n') => word(at, b"null", JsonKind::Null),
        Some(b'-' | b'0'..=b'9') => read_number(text, at).map(|kind| (kind, (0, 0))),
        _ => Err(JsonSyntaxError {
            at: start,
            message: "a value expected",
        }),
    }
}

/// Reads a number: `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`.
fn read_number(text: &str, at: &mut usize) -> Result<JsonKind, JsonSyntaxError> {
    let bytes = text.as_bytes();
    let start = *at;
    let fail = |at: usize, message| JsonSyntaxError { at, message };
    let digits = |at: &mut usize| {
        let from = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at - from
    };
    let mut cursor = start;
    if bytes.get(cursor) == Some(&b'-') {
        cursor += 1;
    }
    match bytes.get(cursor) {
        Some(b'0') => cursor += 1,
        Some(b'1'..=b'9') => {
            digits(&mut cursor);
        }
        _ => return Err(fail(cursor, "a digit expected")),
    }
    let mut whole = true;
    if bytes.get(cursor) == Some(&b'.') {
        cursor += 1;
        whole = false;
        if digits(&mut cursor) == 0 {
            return Err(fail(cursor, "a digit expected after the point"));
        }
    }
    if let Some(b'e' | b'E') = bytes.get(cursor) {
        cursor += 1;
        whole = false;
        if let Some(b'+' | b'-') = bytes.get(cursor) {
            cursor += 1;
        }
        if digits(&mut cursor) == 0 {
            return Err(fail(cursor, "a digit expected in the exponent"));
        }
    }
    *at = cursor;
    // ASCII only, checked above: the bounds are those of characters.
    let text = text.get(start..cursor).unwrap_or_default();
    if whole {
        if let Ok(value) = text.parse::<i64>() {
            return Ok(JsonKind::Int(value));
        }
        return Ok(text
            .parse::<u64>()
            .map_or(JsonKind::OutOfRange, JsonKind::Unsigned));
    }
    // Past the range of a float at either end: too great for one (an infinity), or too small
    // (a mantissa that is not zero rounded to zero, `1e-400`); never a value changed in silence.
    let mantissa = text.split(['e', 'E']).next().unwrap_or_default();
    let not_zero = mantissa.bytes().any(|byte| matches!(byte, b'1'..=b'9'));
    match text.parse::<f64>() {
        Ok(value) if value.is_finite() && (value != 0.0 || !not_zero) => Ok(JsonKind::Float(value)),
        _ => Ok(JsonKind::OutOfRange),
    }
}

/// Reads a string at `at` (its opening quote), unescaped into `texts`.
fn read_string(
    text: &str,
    at: &mut usize,
    texts: &mut String,
) -> Result<(usize, usize), JsonSyntaxError> {
    let bytes = text.as_bytes();
    let fail = |at: usize, message| JsonSyntaxError { at, message };
    let from = texts.len();
    let mut cursor = *at + 1;
    // The run of plain bytes not yet copied.
    let mut run = cursor;
    loop {
        let Some(&byte) = bytes.get(cursor) else {
            return Err(fail(cursor, "a string without its closing quote"));
        };
        match byte {
            b'"' => {
                copy_run(text, run, cursor, texts);
                *at = cursor + 1;
                return Ok((from, texts.len()));
            }
            b'\\' => {
                copy_run(text, run, cursor, texts);
                let escape = cursor;
                cursor += 1;
                let letter = match bytes.get(cursor) {
                    Some(b'"') => '"',
                    Some(b'\\') => '\\',
                    Some(b'/') => '/',
                    Some(b'b') => '\u{8}',
                    Some(b'f') => '\u{c}',
                    Some(b'n') => '\n',
                    Some(b'r') => '\r',
                    Some(b't') => '\t',
                    Some(b'u') => {
                        let bad = || fail(escape, "a bad \\u escape");
                        let lone = || fail(escape, "a lone surrogate");
                        let high = read_hex4(bytes, cursor + 1).ok_or_else(bad)?;
                        cursor += HEX_DIGITS;
                        if (SURROGATE_HIGH..SURROGATE_LOW).contains(&high) {
                            // A pair of surrogates: the low one must follow, a whole escape.
                            let digits = cursor + 1 + UNICODE_ESCAPE.len();
                            let low = (bytes.get(cursor + 1..digits) == Some(UNICODE_ESCAPE))
                                .then(|| read_hex4(bytes, digits))
                                .flatten()
                                .filter(|low| (SURROGATE_LOW..SURROGATE_END).contains(low))
                                .ok_or_else(lone)?;
                            cursor += UNICODE_ESCAPE.len() + HEX_DIGITS;
                            let code = SUPPLEMENTARY_START
                                + ((high - SURROGATE_HIGH) << SURROGATE_BITS)
                                + (low - SURROGATE_LOW);
                            char::from_u32(code).ok_or_else(bad)?
                        } else {
                            char::from_u32(high).ok_or_else(lone)?
                        }
                    }
                    _ => return Err(fail(escape, "an unknown escape")),
                };
                texts.push(letter);
                cursor += 1;
                run = cursor;
            }
            0x00..=0x1F => return Err(fail(cursor, "a control character in a string")),
            _ => cursor += 1,
        }
    }
}

/// Fixed (standard): the first high surrogate of UTF-16 (The Unicode Standard, §3.8).
const SURROGATE_HIGH: u32 = 0xD800;
/// Fixed (standard): the first low surrogate, past the high ones (The Unicode Standard, §3.8).
const SURROGATE_LOW: u32 = 0xDC00;
/// Fixed (standard): past the low surrogates (The Unicode Standard, §3.8).
const SURROGATE_END: u32 = 0xE000;
/// Fixed (standard): the bits each surrogate of a pair carries (The Unicode Standard, §3.9).
const SURROGATE_BITS: u32 = 10;
/// Fixed (standard): the first code point past the basic plane, which a pair of surrogates
/// starts from (The Unicode Standard, §3.9).
const SUPPLEMENTARY_START: u32 = 0x1_0000;
/// Fixed (standard): what opens the escape of a code unit in a JSON string (RFC 8259, §7).
const UNICODE_ESCAPE: &[u8] = b"\\u";
/// Fixed (standard): the hexadecimal digits of the escape of a code unit (RFC 8259, §7).
const HEX_DIGITS: usize = 4;

/// Copies the plain bytes `from..to` of a string: whole characters, since a run starts and
/// ends at an ASCII quote or backslash, so nothing is checked again.
fn copy_run(text: &str, from: usize, to: usize, texts: &mut String) {
    texts.push_str(text.get(from..to).unwrap_or_default());
}

/// The value of four hexadecimal digits at `at`.
fn read_hex4(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + HEX_DIGITS)?
        .iter()
        .try_fold(0, |code, digit| {
            Some((code << HEX_DIGIT_BITS) | char::from(*digit).to_digit(HEX_RADIX)?)
        })
}

/// Fixed (standard): the base of the digits of a `\u` escape, hexadecimal (RFC 8259, §7).
const HEX_RADIX: u32 = 16;
/// Fixed (math): the bits one hexadecimal digit carries, the logarithm of its base.
const HEX_DIGIT_BITS: u32 = HEX_RADIX.trailing_zeros();

/// Marks each key written a second time in the same object, at its own place: sorted by
/// text, then by place, the later of two equal keys is the duplicate.
fn mark_duplicates(document: &mut JsonDocument) {
    let mut keys: Vec<usize> = Vec::new();
    for index in 0..document.tokens.len() {
        if document.tokens[index].kind != JsonKind::Object {
            continue;
        }
        keys.clear();
        keys.extend(document.members(index));
        keys.sort_by(|a, b| {
            let (a_text, b_text) = (
                document.text(&document.tokens[*a]),
                document.text(&document.tokens[*b]),
            );
            a_text.cmp(b_text).then(a.cmp(b))
        });
        for pair in 1..keys.len() {
            let (earlier, later) = (keys[pair - 1], keys[pair]);
            if document.text(&document.tokens[earlier]) == document.text(&document.tokens[later]) {
                document.tokens[later].duplicate = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEEP: usize = 8;

    fn kinds(text: &str) -> Vec<JsonKind> {
        match parse(text, DEEP) {
            Ok(document) => document.tokens.iter().map(|token| token.kind).collect(),
            Err(error) => panic!("{text}: {error:?}"),
        }
    }

    #[test]
    fn values_have_their_kinds() {
        assert_eq!(
            kinds(r#"{"a": [1, -2, 2.5, 1e3, true, null, "x", 18446744073709551615]}"#),
            [
                JsonKind::Object,
                JsonKind::Key,
                JsonKind::Array,
                JsonKind::Int(1),
                JsonKind::Int(-2),
                JsonKind::Float(2.5),
                JsonKind::Float(1000.0),
                JsonKind::Bool(true),
                JsonKind::Null,
                JsonKind::Text,
                JsonKind::Unsigned(u64::MAX),
            ]
        );
    }

    #[test]
    fn strings_are_unescaped() {
        let Ok(document) = parse(r#""a\"\\\/\n\u00e9\ud83d\ude00b""#, DEEP) else {
            panic!("a string");
        };
        assert_eq!(document.text(&document.tokens[0]), "a\"\\/\né😀b");
    }

    #[test]
    fn what_is_not_json_is_refused_at_its_place() {
        for (text, at) in [
            ("{\"a\": 1,}", 8),
            ("[1 2]", 3),
            ("{a: 1}", 1),
            ("01", 1),
            ("1.", 2),
            ("\"\u{1}\"", 1),
            ("[1] x", 4),
            ("{\"a\" 1}", 5),
            ("\"\\ud800\"", 1),
            ("// no comment", 0),
            ("[}", 1),
            ("", 0),
        ] {
            match parse(text, DEEP) {
                Ok(_) => panic!("{text:?} is refused"),
                Err(error) => assert_eq!(error.at, at, "{text:?}: {error:?}"),
            }
        }
    }

    #[test]
    fn numbers_past_the_limits_are_tokens_out_of_range() {
        for text in [
            "18446744073709551616",
            "-9223372036854775809",
            "1e400",
            "-1e400",
            "1e-400",
            "-2.5e-400",
        ] {
            assert_eq!(kinds(text), [JsonKind::OutOfRange], "{text}");
        }
        // A whole zero has no sign: `-0` is the number 0, nothing of its value is lost.
        assert_eq!(kinds("-0"), [JsonKind::Int(0)]);
        // A zero written as such stays a zero, whatever its exponent.
        for text in ["0e-400", "0.000e-400", "-0.0"] {
            assert_eq!(kinds(text), [JsonKind::Float(0.0)], "{text}");
        }
        let Ok(document) = parse("[1, 1e400]", DEEP) else {
            panic!("a list");
        };
        assert_eq!(
            document.out_of_range(0),
            Some(TextSpan { start: 4, end: 9 })
        );
        assert_eq!(document.out_of_range(1), None);
        // Given anyway, it is NaN, never an infinity a float would hold.
        let mut floats = Vec::new();
        document.emit(0, &mut |event, _| {
            if let ValueEvent::Float(value) = event {
                floats.push(value);
            }
        });
        assert_eq!(floats.len(), 1);
        assert!(floats[0].is_nan(), "{floats:?}");
    }

    #[test]
    fn a_byte_order_mark_is_the_callers_to_take_away() {
        assert_eq!(
            parse("\u{feff}{}", DEEP)
                .map(|_| ())
                .map_err(|error| error.at),
            Err(0)
        );
    }

    #[test]
    fn depth_is_bounded() {
        assert!(parse("[[1]]", 2).is_ok());
        assert_eq!(
            parse("[[[1]]]", 2).map(|_| ()).map_err(|error| error.at),
            Err(2)
        );
    }

    #[test]
    fn a_key_written_twice_is_marked() {
        let Ok(document) = parse(r#"{"b": 1, "a": 2, "b": 3}"#, DEEP) else {
            panic!("an object");
        };
        let duplicates: Vec<_> = document
            .tokens
            .iter()
            .filter(|token| token.duplicate)
            .map(|token| token.span.start)
            .collect();
        assert_eq!(duplicates, [17]);
        let mut events = Vec::new();
        document.emit(0, &mut |event, _| events.push(format!("{event:?}")));
        assert_eq!(
            events,
            [
                "TableStart",
                "Key(\"b\")",
                "Int(1)",
                "Key(\"a\")",
                "Int(2)",
                "TableEnd"
            ]
        );
    }

    #[test]
    fn events_close_every_container() {
        let Ok(document) = parse(r#"[{"a": [1, {}]}, []]"#, DEEP) else {
            panic!("a list");
        };
        let mut events = Vec::new();
        document.emit(0, &mut |event, _| events.push(format!("{event:?}")));
        assert_eq!(
            events.join(" "),
            "ListStart TableStart Key(\"a\") ListStart Int(1) TableStart TableEnd ListEnd TableEnd ListStart ListEnd ListEnd"
        );
    }
}
