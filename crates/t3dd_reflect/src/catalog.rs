//! The catalog of descriptors, written out of the process: what an isolated extension or a
//! child process of a game compares with its own before it opens a snapshot of a scene, and
//! the data the interface of the extensions is drawn from.
//!
//! The catalog is JSON, written here without any other library: each type by its stable
//! name, version, former names, kinds, bounds, units, color spaces, flags, the fingerprint
//! of its shape and, with the option `descriptions`, the attributes of the editor. No key
//! of a type enters it, nor any order of registration: the types are written by their
//! stable names, so the same types give the same catalog whatever registry holds them.
//!
//! The fingerprint of the catalog mixes, type after type in that order, the stable name,
//! the version and the fingerprint of the shape: what decides whether a snapshot written by
//! one process reads in another. Bounds, flags and texts do not enter it, as they do not
//! enter the fingerprint of a shape.

use core::fmt::{self, Write};

use t3dd_base::TimecodeFormat;

use crate::desc::{
    EXACT_JSON_INTEGER, FieldDesc, FieldFlags, NumericRange, TimecodeFormatSource, TypeDesc,
    TypeKind, ValueKind, VariantDesc,
};
use crate::shape::Fnv;
use crate::texts::EditorDisplay;

/// Fixed (format): the version of the form of the catalog, written in it and mixed into its
/// fingerprint.
pub const CATALOG_FORMAT: u32 = 1;

/// The fingerprint of a catalog, built type after type in the order of the catalog (by
/// stable name): what a reader of a catalog computes again from the entries it reads.
#[derive(Clone, Copy)]
pub struct CatalogFingerprint {
    hash: Fnv,
}

impl Default for CatalogFingerprint {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for CatalogFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CatalogFingerprint({:016x})", self.finish())
    }
}

impl CatalogFingerprint {
    /// The fingerprint of an empty catalog of this form.
    pub const fn new() -> Self {
        Self {
            hash: Fnv::start().word(CATALOG_FORMAT),
        }
    }

    /// Adds the next type of the catalog.
    pub fn add(&mut self, stable_name: &str, version: u32, shape_hash: u64) {
        self.hash = self
            .hash
            .text(stable_name)
            .word(version)
            .bytes(&shape_hash.to_le_bytes());
    }

    /// The fingerprint of the types added.
    pub const fn finish(&self) -> u64 {
        self.hash.value()
    }
}

/// The types in the order of a catalog: by stable name, whatever order they were given in.
fn in_catalog_order(types: &[&'static TypeDesc]) -> Vec<&'static TypeDesc> {
    let mut sorted = types.to_vec();
    sorted.sort_by(|a, b| a.stable_name.cmp(b.stable_name));
    sorted
}

/// The fingerprint of the catalog of `types`, without writing it.
pub fn catalog_fingerprint(types: &[&'static TypeDesc]) -> u64 {
    fingerprint_of(&in_catalog_order(types))
}

/// The fingerprint of types already in the order of a catalog.
fn fingerprint_of(sorted: &[&'static TypeDesc]) -> u64 {
    let mut fingerprint = CatalogFingerprint::new();
    for desc in sorted {
        fingerprint.add(desc.stable_name, desc.version, desc.shape_hash);
    }
    fingerprint.finish()
}

/// Writes the catalog of `types` to `out`, in JSON: `{"format":1,"fingerprint":"…",
/// "types":[…]}`, the types by stable name, the fingerprint in 16 hexadecimal digits. For
/// the tools and the hosts, never in a frame: it allocates the sorted list of the types.
pub fn export_catalog(types: &[&'static TypeDesc], out: &mut dyn Write) -> fmt::Result {
    let sorted = in_catalog_order(types);
    write!(
        out,
        "{{\"format\":{CATALOG_FORMAT},\"fingerprint\":\"{:016x}\",\"types\":",
        fingerprint_of(&sorted)
    )?;
    write_list(out, &sorted, |out, desc| write_type(out, desc))?;
    out.write_char('}')
}

/// Writes one type.
fn write_type(out: &mut dyn Write, desc: &TypeDesc) -> fmt::Result {
    out.write_str("{\"name\":")?;
    write_string(out, desc.stable_name)?;
    write!(out, ",\"version\":{},\"aliases\":", desc.version)?;
    write_strings(out, desc.aliases)?;
    out.write_str(",\"kind\":")?;
    write_string(out, type_kind_label(desc.kind))?;
    write_value_kind(out, "value", desc.value_kind)?;
    write!(
        out,
        ",\"shape\":\"{:016x}\",\"default\":{}",
        desc.shape_hash,
        desc.default_value.is_some()
    )?;
    let texts = desc.texts;
    write_editor(
        out,
        &[
            ("title", texts.title().map(Attribute::Text)),
            ("category", texts.category().map(Attribute::Text)),
            ("display", texts.display().map(Attribute::Display)),
        ],
    )?;
    out.write_str(",\"fields\":")?;
    write_list(out, desc.fields, write_field)?;
    out.write_str(",\"variants\":")?;
    write_list(out, desc.variants, write_variant)?;
    out.write_char('}')
}

/// Writes one variant.
fn write_variant(out: &mut dyn Write, variant: &VariantDesc) -> fmt::Result {
    out.write_str("{\"name\":")?;
    write_string(out, variant.name)?;
    out.write_str(",\"aliases\":")?;
    write_strings(out, variant.aliases)?;
    out.write_str(",\"kind\":")?;
    write_string(out, type_kind_label(variant.kind))?;
    write_editor(
        out,
        &[("title", variant.texts.title().map(Attribute::Text))],
    )?;
    out.write_str(",\"fields\":")?;
    write_list(out, variant.fields, write_field)?;
    out.write_char('}')
}

/// Writes a JSON list, each item by `write_item`.
fn write_list<T>(
    out: &mut dyn Write,
    items: &[T],
    write_item: impl Fn(&mut dyn Write, &T) -> fmt::Result,
) -> fmt::Result {
    out.write_char('[')?;
    for (rank, item) in items.iter().enumerate() {
        if rank > 0 {
            out.write_char(',')?;
        }
        write_item(out, item)?;
    }
    out.write_char(']')
}

/// Writes one field.
fn write_field(out: &mut dyn Write, field: &FieldDesc) -> fmt::Result {
    out.write_str("{\"name\":")?;
    write_string(out, field.name)?;
    out.write_str(",\"aliases\":")?;
    write_strings(out, field.aliases)?;
    out.write_str(",\"type\":")?;
    write_string(out, field.type_desc().stable_name)?;
    write_value_kind(out, "value", field.value_kind)?;
    write_value_kind(out, "item", field.item_kind)?;
    if let Some(range) = field.range {
        out.write_str(",\"range\":")?;
        write_range(out, range)?;
    }
    if let Some(length) = field.length {
        write!(
            out,
            ",\"length\":{{\"min\":{},\"max\":{}}}",
            length.min, length.max
        )?;
    }
    if let Some(pattern) = field.pattern {
        out.write_str(",\"pattern\":")?;
        write_string(out, pattern.text())?;
    }
    if let Some(unit) = field.unit {
        out.write_str(",\"unit\":")?;
        write_string(out, unit.as_str())?;
    }
    if let Some(space) = field.color_space {
        write!(out, ",\"color_space\":\"{space}\"")?;
    }
    out.write_str(",\"flags\":[")?;
    let mut first = true;
    for (flag, word) in FieldFlags::WORDS {
        if field.flags.contains(flag) {
            if !first {
                out.write_char(',')?;
            }
            first = false;
            write_string(out, word)?;
        }
    }
    out.write_char(']')?;
    if let Some(setting) = field.quantize {
        out.write_str(",\"quantize\":")?;
        write_string(out, setting)?;
    }
    let texts = field.texts;
    write_editor(
        out,
        &[
            ("title", texts.title().map(Attribute::Text)),
            ("category", texts.category().map(Attribute::Text)),
            ("group", texts.group().map(Attribute::Text)),
            ("order", texts.order().map(Attribute::Order)),
            ("display", texts.display().map(Attribute::Display)),
            ("multi_edit", texts.multi_edit().map(Attribute::Flag)),
        ],
    )?;
    out.write_char('}')
}

/// The word of a shape.
fn type_kind_label(kind: TypeKind) -> &'static str {
    match kind {
        TypeKind::Struct => "struct",
        TypeKind::Enum => "enum",
        TypeKind::Tuple => "tuple",
        TypeKind::Opaque => "opaque",
    }
}

/// Writes the kind of a value under `key`, and what it carries: the count of a fixed list,
/// the source of the format of a time code.
fn write_value_kind(out: &mut dyn Write, key: &str, kind: ValueKind) -> fmt::Result {
    write!(out, ",\"{key}\":")?;
    write_string(out, kind.label())?;
    match kind {
        ValueKind::List { fixed: Some(count) } => write!(out, ",\"{key}_count\":{count}"),
        ValueKind::Timecode { format } => {
            write!(out, ",\"{key}_format\":")?;
            match format {
                TimecodeFormatSource::Unset => out.write_str("null"),
                TimecodeFormatSource::Fixed(TimecodeFormat { rate, drop_frame }) => {
                    write!(out, "{{\"rate\":\"{rate}\",\"drop_frame\":{drop_frame}}}")
                }
                TimecodeFormatSource::Field(name) => {
                    out.write_str("{\"field\":")?;
                    write_string(out, name)?;
                    out.write_char('}')
                }
            }
        }
        _ => Ok(()),
    }
}

/// Writes bounds: integers within ±2⁵³ as numbers, beyond as decimal texts, as the
/// commands write their integers of 64 bits; a float as the shortest text that reads back
/// as itself, or `null` when it is not finite.
fn write_range(out: &mut dyn Write, range: NumericRange) -> fmt::Result {
    out.write_str("{\"min\":")?;
    match range {
        NumericRange::Signed { min, max } => {
            write_signed(out, min)?;
            out.write_str(",\"max\":")?;
            write_signed(out, max)?;
        }
        NumericRange::Unsigned { min, max } => {
            write_unsigned(out, min)?;
            out.write_str(",\"max\":")?;
            write_unsigned(out, max)?;
        }
        NumericRange::Float { min, max } => {
            write_float(out, min)?;
            out.write_str(",\"max\":")?;
            write_float(out, max)?;
        }
    }
    out.write_char('}')
}

/// Writes a signed integer.
fn write_signed(out: &mut dyn Write, value: i64) -> fmt::Result {
    if (-EXACT_JSON_INTEGER..=EXACT_JSON_INTEGER).contains(&value) {
        write!(out, "{value}")
    } else {
        write!(out, "\"{value}\"")
    }
}

/// Writes an unsigned integer.
fn write_unsigned(out: &mut dyn Write, value: u64) -> fmt::Result {
    if value <= EXACT_JSON_INTEGER.unsigned_abs() {
        write!(out, "{value}")
    } else {
        write!(out, "\"{value}\"")
    }
}

/// Writes a float.
fn write_float(out: &mut dyn Write, value: f64) -> fmt::Result {
    if value.is_finite() {
        // The debug form is the shortest that reads back as the same float, and is a JSON
        // number: `1000.0`, `0.1`, `1e300`.
        write!(out, "{value:?}")
    } else {
        out.write_str("null")
    }
}

/// An attribute of the editor.
enum Attribute {
    Text(&'static str),
    Order(u32),
    Display(EditorDisplay),
    Flag(bool),
}

/// Writes the attributes of the editor that are kept, under `"editor"`; nothing when none
/// is (without the option `descriptions`).
fn write_editor(out: &mut dyn Write, attributes: &[(&str, Option<Attribute>)]) -> fmt::Result {
    let mut first = true;
    for (key, value) in attributes {
        let Some(value) = value else {
            continue;
        };
        out.write_str(if first { ",\"editor\":{" } else { "," })?;
        first = false;
        write!(out, "\"{key}\":")?;
        match value {
            Attribute::Text(text) => write_string(out, text)?,
            Attribute::Order(order) => write!(out, "{order}")?,
            Attribute::Display(display) => write_string(out, display_word(*display))?,
            Attribute::Flag(flag) => write!(out, "{flag}")?,
        }
    }
    if first { Ok(()) } else { out.write_char('}') }
}

/// The word of a form of display, the one `editor(display = "…")` takes.
fn display_word(display: EditorDisplay) -> &'static str {
    match display {
        EditorDisplay::Color => "color",
        EditorDisplay::Angle => "angle",
        EditorDisplay::Length => "length",
        EditorDisplay::Slider => "slider",
        EditorDisplay::Hidden => "hidden",
    }
}

/// Writes a list of texts.
fn write_strings(out: &mut dyn Write, texts: &[&str]) -> fmt::Result {
    write_list(out, texts, |out, text| write_string(out, text))
}

/// Writes a JSON string: quotes, backslashes and control characters escaped; the runs
/// between them written whole.
fn write_string(out: &mut dyn Write, text: &str) -> fmt::Result {
    out.write_char('"')?;
    let mut run = 0;
    for (at, c) in text.char_indices() {
        let escape = match c {
            '"' => "\\\"",
            '\\' => "\\\\",
            '\n' => "\\n",
            '\r' => "\\r",
            '\t' => "\\t",
            control if control < ' ' => "",
            _ => continue,
        };
        out.write_str(&text[run..at])?;
        if escape.is_empty() {
            write!(out, "\\u{:04x}", u32::from(c))?;
        } else {
            out.write_str(escape)?;
        }
        run = at + c.len_utf8();
    }
    out.write_str(&text[run..])?;
    out.write_char('"')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_and_numbers_are_json() -> fmt::Result {
        let mut text = String::new();
        write_string(&mut text, "a\"b\\c\nd\u{1}é")?;
        assert_eq!(text, "\"a\\\"b\\\\c\\nd\\u0001é\"");
        let mut text = String::new();
        write_range(
            &mut text,
            NumericRange::Unsigned {
                min: 0,
                max: u64::MAX,
            },
        )?;
        assert_eq!(text, "{\"min\":0,\"max\":\"18446744073709551615\"}");
        let mut text = String::new();
        write_range(
            &mut text,
            NumericRange::Float {
                min: f64::NEG_INFINITY,
                max: 1000.0,
            },
        )?;
        assert_eq!(text, "{\"min\":null,\"max\":1000.0}");
        Ok(())
    }

    #[test]
    fn every_flag_is_written_by_its_word() -> fmt::Result {
        let words = |flags: FieldFlags| -> Result<String, fmt::Error> {
            let mut text = String::new();
            write_field(
                &mut text,
                &FieldDesc::of::<String>("file").with_flags(flags),
            )?;
            Ok(text)
        };
        // A field is saved unless said otherwise: each flag after it, in the order of
        // `FieldFlags::WORDS`.
        for (flag, word) in FieldFlags::WORDS {
            let text = words(flag)?;
            let expected = if flag == FieldFlags::SAVED {
                String::from("\"flags\":[\"saved\"]")
            } else {
                format!("\"flags\":[\"saved\",\"{word}\"]")
            };
            assert!(text.contains(&expected), "{text}");
        }
        let text = words(FieldFlags::UNTRUSTED.union(FieldFlags::PATH))?;
        assert!(
            text.contains("\"flags\":[\"saved\",\"untrusted\",\"path\"]"),
            "{text}"
        );
        Ok(())
    }

    #[test]
    fn the_fingerprint_follows_names_versions_and_shapes() {
        let mut one = CatalogFingerprint::new();
        one.add("a.b", 1, 7);
        let mut other = CatalogFingerprint::new();
        other.add("a.b", 2, 7);
        assert_ne!(one.finish(), other.finish());
        let mut again = CatalogFingerprint::default();
        again.add("a.b", 1, 7);
        assert_eq!(one.finish(), again.finish());
        assert_ne!(CatalogFingerprint::new().finish(), one.finish());
    }
}
