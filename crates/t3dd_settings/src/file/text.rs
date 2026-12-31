//! The text of a value, as a file holds it: the walk of the reflection (`Reflect::visit`) gives
//! a plain value, written in JSON for the player's file and in TOML 1.0 for the files of the
//! author. What is written is what the reader of the reflection reads back: a choice by the
//! name of its variant, a rate by its text form, an empty optional value as `null` (JSON) or
//! `{}` (TOML).

use core::fmt::Write as _;

use t3dd_base::{
    AssetId, Rate, RawHandle, StableId, TIMECODE_TEXT_BYTES, Timecode, TimecodeFormat,
};
use t3dd_reflect::{CellCoords, FieldDesc, TypeDesc, TypeKind, ValueVisitor, VariantDesc};

use crate::value::EXACT_FLOAT_INTEGER;

/// A value as a file writes it.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Plain {
    /// An empty optional value.
    Null,
    /// A boolean.
    Bool(bool),
    /// A signed integer.
    Signed(i64),
    /// An unsigned integer.
    Unsigned(u64),
    /// A float, and the width of its field.
    Float(f64, u8),
    /// A text.
    Text(String),
    /// A list.
    List(Vec<Plain>),
    /// A table, its keys in order.
    Table(Vec<(String, Plain)>),
}

/// What an open composite of the walk holds.
enum Open {
    /// A list: its items.
    List(Vec<Plain>),
    /// A structure, a tuple or an enumeration: its fields, the variant, the name of the
    /// next field.
    Composite {
        desc: &'static TypeDesc,
        variant: Option<&'static VariantDesc>,
        next: Option<&'static str>,
        fields: Vec<(String, Plain)>,
    },
}

/// Builds a `Plain` from the walk of a value.
#[derive(Default)]
pub(crate) struct PlainVisitor {
    open: Vec<Open>,
    done: Option<Plain>,
    /// An empty optional value met where a file has no form for it: an item of a list, a
    /// field by rank (`001-socle-du-moteur-et-reglages/189-reglages-decision-014-validation.md`, point 9).
    refused: bool,
}

impl PlainVisitor {
    /// The value walked, once the walk is over; `None` when a file cannot write it.
    pub(crate) fn finish(self) -> Option<Plain> {
        if self.refused { None } else { self.done }
    }

    /// Puts a value where the walk is: an item of the open list, the field of the open
    /// composite, or the whole value.
    fn put(&mut self, value: Plain) {
        match self.open.last_mut() {
            Some(Open::List(items)) => items.push(value),
            Some(Open::Composite { next, fields, .. }) => {
                let name = next.take().unwrap_or_default();
                fields.push((String::from(name), value));
            }
            None => self.done = Some(value),
        }
    }
}

/// The value of a composite that ends: a structure is a table of its fields; a tuple a list;
/// a wrapper its field; a variant without data the text of its name, any other a table of one
/// key, its name, whose value is its field, the list of its fields or their table.
fn close_composite(
    desc: &'static TypeDesc,
    variant: Option<&'static VariantDesc>,
    fields: Vec<(String, Plain)>,
) -> Plain {
    let shaped = |kind: TypeKind, wrapper: bool, fields: Vec<(String, Plain)>| {
        if wrapper {
            return fields
                .into_iter()
                .next()
                .map_or(Plain::Null, |(_, value)| value);
        }
        match kind {
            TypeKind::Tuple => Plain::List(fields.into_iter().map(|(_, value)| value).collect()),
            _ => Plain::Table(fields),
        }
    };
    match (desc.kind, variant) {
        (TypeKind::Enum, Some(variant)) if variant.fields.is_empty() => {
            Plain::Text(String::from(variant.name))
        }
        (TypeKind::Enum, Some(variant)) => Plain::Table(vec![(
            String::from(variant.name),
            shaped(variant.kind, variant.is_wrapper(), fields),
        )]),
        _ => shaped(desc.kind, desc.is_wrapper(), fields),
    }
}

impl ValueVisitor for PlainVisitor {
    fn begin_composite(&mut self, desc: &'static TypeDesc) {
        self.open.push(Open::Composite {
            desc,
            variant: None,
            next: None,
            fields: Vec::new(),
        });
    }

    fn variant(&mut self, chosen: &'static VariantDesc, _rank: usize) {
        if let Some(Open::Composite { variant, .. }) = self.open.last_mut() {
            *variant = Some(chosen);
        }
    }

    fn field(&mut self, field: &'static FieldDesc, _rank: usize) {
        if let Some(Open::Composite { next, .. }) = self.open.last_mut() {
            *next = Some(field.name);
        }
    }

    fn end_composite(&mut self) {
        if let Some(Open::Composite {
            desc,
            variant,
            fields,
            ..
        }) = self.open.pop()
        {
            let value = close_composite(desc, variant, fields);
            self.put(value);
        }
    }

    fn begin_list(&mut self, count: usize) {
        self.open.push(Open::List(Vec::with_capacity(count)));
    }

    fn end_list(&mut self) {
        if let Some(Open::List(items)) = self.open.pop() {
            self.put(Plain::List(items));
        }
    }

    /// An empty optional value: the whole value is `null` (`{}` in TOML); a named field is
    /// not written (an absent key is empty); an item of a list or a field by rank has no form,
    /// and the value is refused.
    fn none(&mut self) {
        match self.open.last_mut() {
            None => self.put(Plain::Null),
            Some(Open::Composite {
                desc,
                variant,
                next,
                ..
            }) => {
                let (kind, wrapper) = match variant {
                    Some(variant) => (variant.kind, variant.is_wrapper()),
                    None => (desc.kind, desc.is_wrapper()),
                };
                if matches!(kind, TypeKind::Struct) && !wrapper {
                    *next = None;
                } else {
                    self.refused = true;
                }
            }
            Some(Open::List(_)) => self.refused = true,
        }
    }

    fn bool(&mut self, value: bool) {
        self.put(Plain::Bool(value));
    }

    fn signed(&mut self, value: i64, _bits: u8) {
        self.put(Plain::Signed(value));
    }

    fn unsigned(&mut self, value: u64, _bits: u8) {
        self.put(Plain::Unsigned(value));
    }

    fn float(&mut self, value: f64, bits: u8) {
        self.put(Plain::Float(value, bits));
    }

    fn text(&mut self, value: &str) {
        self.put(Plain::Text(String::from(value)));
    }

    fn name(&mut self, value: &str) {
        self.put(Plain::Text(String::from(value)));
    }

    fn stable_id(&mut self, value: StableId) {
        self.put(Plain::Text(value.to_string()));
    }

    fn entity(&mut self, value: RawHandle) {
        self.put(Plain::Text(value.to_string()));
    }

    fn world_position(&mut self, value: [f64; t3dd_math::AXES]) {
        self.put(Plain::List(
            value
                .iter()
                .map(|lane| Plain::Float(*lane, FLOAT_64_BITS))
                .collect(),
        ));
    }

    fn asset_ref(&mut self, value: AssetId) {
        self.put(Plain::Text(value.to_string()));
    }

    fn rate(&mut self, value: Rate) {
        self.put(Plain::Text(value.to_string()));
    }

    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        let drop_frame = format.is_some_and(|format| format.drop_frame);
        let mut out = [0_u8; TIMECODE_TEXT_BYTES];
        let len = value.write_text(drop_frame, &mut out);
        let text = out
            .get(..len)
            .and_then(|bytes| core::str::from_utf8(bytes).ok())
            .unwrap_or_default();
        self.put(Plain::Text(String::from(text)));
    }

    fn cell_key(&mut self, value: CellCoords) {
        self.put(Plain::Text(value.to_string()));
    }

    fn text_key(&mut self, value: &str) {
        self.put(Plain::Text(String::from(value)));
    }
}

/// The width of a float of 64 bits, IEEE 754 binary64, read from its type: a world position, a
/// number of a file of the author.
pub(crate) const FLOAT_64_BITS: u8 = bits_of(core::mem::size_of::<f64>());

/// The width of a float field of 32 bits, IEEE 754 binary32, read from its type: its shortest
/// text is that of a 32-bit float.
const FLOAT_32_BITS: u8 = bits_of(core::mem::size_of::<f32>());

/// The bits of a type of `bytes` bytes, each of the bits of a `u8`: checked at compile time to
/// hold in a `u8`, each constant above being evaluated there.
const fn bits_of(bytes: usize) -> u8 {
    // Widening cast: exact.
    t3dd_base::exact_u8_of_usize(bytes * u8::BITS as usize)
}

/// The shortest text of a finite float that reads back to the same value of its width, always
/// with a point or an exponent, so that it reads back as a float.
pub(crate) fn float_text(value: f64, bits: u8, out: &mut String) {
    let mut buffer = zmij::Buffer::new();
    let text = if bits == FLOAT_32_BITS {
        // Narrowing wanted: the field holds a 32-bit float, widened exactly.
        buffer.format_finite(value as f32)
    } else {
        buffer.format_finite(value)
    };
    out.push_str(text);
    if !text.contains(['.', 'e', 'E']) {
        out.push_str(".0");
    }
}

/// Writes `text` as a JSON string (RFC 8259), which is also a basic string of TOML 1.0: `"`,
/// `\`, the control characters and DEL escaped, by the escapes the two formats share only
/// (never `\e` nor `\x`, which are of TOML 1.1).
pub fn json_string(text: &str, out: &mut String) {
    out.push('"');
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            control if control < ' ' || control == '\u{7f}' => {
                // Writing into a `String` cannot fail.
                let _ = write!(out, "\\u{:04X}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

/// Writes `value` in JSON, on one line.
pub(crate) fn json_value(value: &Plain, out: &mut String) {
    match value {
        Plain::Null => out.push_str("null"),
        Plain::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        // Past ±2⁵³ a reader of JSON in floats (a browser) would round it: written as its
        // decimal text, the second form the reader of the reflection takes for 64 bits.
        Plain::Signed(value) if value.unsigned_abs() > EXACT_FLOAT_INTEGER => {
            let _ = write!(out, "\"{value}\"");
        }
        Plain::Unsigned(value) if *value > EXACT_FLOAT_INTEGER => {
            let _ = write!(out, "\"{value}\"");
        }
        Plain::Signed(value) => {
            let _ = write!(out, "{value}");
        }
        Plain::Unsigned(value) => {
            let _ = write!(out, "{value}");
        }
        Plain::Float(value, bits) => float_text(*value, *bits, out),
        Plain::Text(text) => json_string(text, out),
        Plain::List(items) => write_list(items.iter(), json_value, out),
        Plain::Table(fields) => {
            out.push('{');
            write_separated(
                fields,
                |(key, item), out| {
                    json_string(key, out);
                    out.push_str(": ");
                    json_value(item, out);
                },
                out,
            );
            out.push('}');
        }
    }
}

/// Writes `items` on one line, `[a, b]`, each by `write`: the one writing of a list of the
/// files, in JSON as in TOML.
pub(crate) fn write_list<T>(
    items: impl IntoIterator<Item = T>,
    write: impl FnMut(T, &mut String),
    out: &mut String,
) {
    out.push('[');
    write_separated(items, write, out);
    out.push(']');
}

/// Writes `items` one after the other, separated by `, `, each by `write`: the one writing of
/// the entries of a list or of a table of the files, in JSON as in TOML.
pub(crate) fn write_separated<T>(
    items: impl IntoIterator<Item = T>,
    mut write: impl FnMut(T, &mut String),
    out: &mut String,
) {
    for (at, item) in items.into_iter().enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        write(item, out);
    }
}

/// A table holding a text and a list, under a bare key and a dotted one: the value the tests
/// of each written form (JSON, TOML) write on one line.
#[cfg(test)]
pub(super) fn nested_table() -> Plain {
    Plain::Table(vec![
        (String::from("named"), Plain::Text(String::from("studio"))),
        (
            String::from("a.b"),
            Plain::List(vec![Plain::Unsigned(1), Plain::Float(0.5, 64)]),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(value: &Plain) -> String {
        let mut out = String::new();
        json_value(value, &mut out);
        out
    }

    #[test]
    fn integers_past_the_exact_floats_are_written_as_texts() {
        let edge = EXACT_FLOAT_INTEGER;
        assert_eq!(json(&Plain::Unsigned(edge)), edge.to_string());
        assert_eq!(
            json(&Plain::Unsigned(edge + 1)),
            format!("\"{}\"", edge + 1)
        );
        assert_eq!(
            json(&Plain::Unsigned(u64::MAX)),
            format!("\"{}\"", u64::MAX)
        );
        assert_eq!(json(&Plain::Signed(i64::MIN)), format!("\"{}\"", i64::MIN));
        assert_eq!(json(&Plain::Signed(-5)), "-5");
    }

    #[test]
    fn floats_are_short_and_read_back_as_floats() {
        let float = |value, bits| {
            let mut out = String::new();
            float_text(value, bits, &mut out);
            out
        };
        assert_eq!(float(1.0, 64), "1.0");
        assert_eq!(float(f64::from(0.1_f32), 32), "0.1");
        assert_eq!(float(0.1, 64), "0.1");
        let large = float(1e300, 64);
        assert!(large.contains('e'), "{large}");
        assert_eq!(large.parse::<f64>().ok(), Some(1e300));
        assert_eq!(float(-2.5, 64), "-2.5");
    }

    /// A structure with an optional field, and a list of optional values: forms no setting
    /// holds today (§3.3), which the writer still keeps right.
    #[derive(Clone, PartialEq, Debug, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.optional_fields")]
    struct OptionalFields {
        width: Option<f32>,
        height: f32,
    }

    #[test]
    fn an_empty_optional_field_is_not_written_and_an_empty_item_is_refused() {
        use t3dd_reflect::Reflect as _;
        let mut visitor = PlainVisitor::default();
        OptionalFields {
            width: None,
            height: 2.0,
        }
        .visit(&mut visitor);
        assert_eq!(
            visitor.finish(),
            Some(Plain::Table(vec![(
                String::from("height"),
                Plain::Float(2.0, 32)
            )]))
        );
        let mut visitor = PlainVisitor::default();
        vec![Some(1.0_f32), None].visit(&mut visitor);
        assert_eq!(visitor.finish(), None);
        let mut visitor = PlainVisitor::default();
        Option::<f32>::None.visit(&mut visitor);
        assert_eq!(visitor.finish(), Some(Plain::Null));
    }

    #[test]
    fn texts_are_escaped() {
        let text = Plain::Text(String::from("a\"b\\c\n\u{1}\u{7f}é"));
        assert_eq!(json(&text), "\"a\\\"b\\\\c\\n\\u0001\\u007Fé\"");
    }

    #[test]
    fn tables_and_lists_stay_on_one_line() {
        let value = nested_table();
        assert_eq!(json(&value), "{\"named\": \"studio\", \"a.b\": [1, 0.5]}");
        assert_eq!(json(&Plain::Null), "null");
    }
}
