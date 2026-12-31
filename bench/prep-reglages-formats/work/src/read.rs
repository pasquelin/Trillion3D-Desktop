//! F1 and F2: each candidate reads a file and hands every value to the same receiver.
//!
//! - `toml_edit` and `kdl` with its `span` option: the tree of the parser, walked; each value
//!   with the position its span gives, turned into a line and a column (the shape of the
//!   engine's reader, design `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.11; the engine's reader itself is not here);
//! - `kdl` without `span`: the same walk, without positions;
//! - `toml`, `serde_json`, `ron` (witnesses): a table `key → value` by serde, without positions,
//!   then walked.

use crate::fields;
use crate::tally::{Lines, ROOT, Scalar, Sink, extend};
use std::collections::BTreeMap;

/// A reader of the bench.
pub type Reader = fn(&str, &mut dyn Sink) -> Result<(), String>;

/// The name of kdl in this build: with or without its positions.
pub const KDL: &str = if cfg!(feature = "kdl-span") {
    fields::KDL_SPAN_OPTION
} else {
    fields::KDL
};

/// The candidates of a build, by name: their reader, whether it gives positions, and the
/// format it reads. The build with the `span` option of kdl times `toml_edit` beside it, so
/// that the two compare within one process.
pub fn candidates() -> Vec<(&'static str, Reader, bool, crate::data::Format)> {
    use crate::data::Format;
    let mut all: Vec<(&'static str, Reader, bool, Format)> = vec![
        (fields::TOML_EDIT, toml_edit, true, Format::Toml),
        (KDL, kdl, cfg!(feature = "kdl-span"), Format::Kdl),
    ];
    if !cfg!(feature = "kdl-span") {
        all.extend([
            (fields::TOML, toml_serde as Reader, false, Format::Toml),
            (fields::SERDE_JSON, json, false, Format::Json),
            (fields::RON, ron_serde, false, Format::Ron),
        ]);
    }
    all
}

/// `toml_edit`: the document with its spans (`Document`, not `DocumentMut`, which drops them).
pub fn toml_edit(text: &str, sink: &mut dyn Sink) -> Result<(), String> {
    let doc = toml_edit::Document::parse(text).map_err(|e| e.to_string())?;
    let lines = Lines::new(text);
    toml_edit_table(doc.as_table(), ROOT, &lines, sink)
}

fn toml_edit_table(
    table: &toml_edit::Table,
    path: u64,
    lines: &Lines,
    sink: &mut dyn Sink,
) -> Result<(), String> {
    for (key, item) in table.iter() {
        let here = extend(path, key);
        match item {
            toml_edit::Item::Value(value) => {
                let at = value
                    .span()
                    .map(|span| lines.at(span.start))
                    .ok_or_else(|| format!("{key}: a value without a span"))?;
                sink.value(here, toml_edit_scalar(value)?, Some(at));
            }
            toml_edit::Item::Table(t) => toml_edit_table(t, here, lines, sink)?,
            toml_edit::Item::ArrayOfTables(_) | toml_edit::Item::None => {
                return Err(format!("{key}: not a value nor a table"));
            }
        }
    }
    Ok(())
}

/// A value of `toml_edit` as the format typed it.
pub fn toml_edit_scalar(value: &toml_edit::Value) -> Result<Scalar<'_>, String> {
    match value {
        toml_edit::Value::Integer(i) => Ok(Scalar::Int(*i.value())),
        toml_edit::Value::Float(f) => Ok(Scalar::Float(*f.value())),
        toml_edit::Value::Boolean(b) => Ok(Scalar::Bool(*b.value())),
        toml_edit::Value::String(s) => Ok(Scalar::Text(s.value())),
        other => Err(format!("unexpected {}", other.type_name())),
    }
}

/// `kdl`: the document's nodes, walked; a node with children is a table, a node with one
/// argument a value.
pub fn kdl(text: &str, sink: &mut dyn Sink) -> Result<(), String> {
    let doc = kdl::KdlDocument::parse_v2(text).map_err(|e| kdl_error_text(&e))?;
    let lines = cfg!(feature = "kdl-span").then(|| Lines::new(text));
    kdl_nodes(doc.nodes(), ROOT, lines.as_ref(), sink)
}

fn kdl_nodes(
    nodes: &[kdl::KdlNode],
    path: u64,
    lines: Option<&Lines>,
    sink: &mut dyn Sink,
) -> Result<(), String> {
    for node in nodes {
        let name = node.name().value();
        let here = extend(path, name);
        match (node.children(), node.entries()) {
            (Some(children), []) => kdl_nodes(children.nodes(), here, lines, sink)?,
            (None, [entry]) if entry.name().is_none() => {
                let at = lines.and_then(|l| kdl_offset(entry).map(|o| l.at(o)));
                sink.value(here, kdl_scalar(entry.value())?, at);
            }
            _ => return Err(format!("{name}: not one value nor a table")),
        }
    }
    Ok(())
}

/// The offset of an entry, when kdl keeps it.
#[cfg(feature = "kdl-span")]
pub fn kdl_offset(entry: &kdl::KdlEntry) -> Option<usize> {
    Some(entry.span().offset())
}

/// The offset of an entry, when kdl keeps it: not without its `span` option.
#[cfg(not(feature = "kdl-span"))]
pub fn kdl_offset(_entry: &kdl::KdlEntry) -> Option<usize> {
    None
}

/// The refusal of an integer `i` past the range of `i64`, the one a sink takes.
fn out_of_range(i: impl std::fmt::Display) -> String {
    format!("integer out of range: {i}")
}

/// A value of `kdl` as the format typed it.
pub fn kdl_scalar(value: &kdl::KdlValue) -> Result<Scalar<'_>, String> {
    match value {
        kdl::KdlValue::Integer(i) => i64::try_from(*i)
            .map(Scalar::Int)
            .map_err(|_| out_of_range(i)),
        kdl::KdlValue::Float(f) => Ok(Scalar::Float(*f)),
        kdl::KdlValue::Bool(b) => Ok(Scalar::Bool(*b)),
        kdl::KdlValue::String(s) => Ok(Scalar::Text(s)),
        kdl::KdlValue::Null => Err("unexpected null".into()),
    }
}

/// The diagnostics of a kdl error, as text: of each, its message, its label and its help, those
/// it has; `(no message)` when it has none of them.
pub fn kdl_error_text(error: &kdl::KdlError) -> String {
    error
        .diagnostics
        .iter()
        .map(|d| {
            let parts: Vec<&str> = [&d.message, &d.label, &d.help]
                .into_iter()
                .filter_map(|p| p.as_deref())
                .collect();
            if parts.is_empty() {
                "(no message)".to_owned()
            } else {
                parts.join(" — ")
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// `toml` (witness): a table by serde, walked.
pub fn toml_serde(text: &str, sink: &mut dyn Sink) -> Result<(), String> {
    let table: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    toml_table(&table, ROOT, sink)
}

fn toml_table(table: &toml::Table, path: u64, sink: &mut dyn Sink) -> Result<(), String> {
    for (key, value) in table {
        let here = extend(path, key);
        match value {
            toml::Value::Table(t) => toml_table(t, here, sink)?,
            other => sink.value(here, toml_scalar(other)?, None),
        }
    }
    Ok(())
}

/// A value of `toml` as the format typed it.
pub fn toml_scalar(value: &toml::Value) -> Result<Scalar<'_>, String> {
    match value {
        toml::Value::Integer(i) => Ok(Scalar::Int(*i)),
        toml::Value::Float(f) => Ok(Scalar::Float(*f)),
        toml::Value::Boolean(b) => Ok(Scalar::Bool(*b)),
        toml::Value::String(s) => Ok(Scalar::Text(s)),
        other => Err(format!("unexpected {}", other.type_str())),
    }
}

/// `serde_json` (witness): a map by serde, walked.
pub fn json(text: &str, sink: &mut dyn Sink) -> Result<(), String> {
    let map: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(text).map_err(|e| e.to_string())?;
    json_map(&map, ROOT, sink)
}

fn json_map(
    map: &serde_json::Map<String, serde_json::Value>,
    path: u64,
    sink: &mut dyn Sink,
) -> Result<(), String> {
    for (key, value) in map {
        let here = extend(path, key);
        match value {
            serde_json::Value::Object(m) => json_map(m, here, sink)?,
            other => sink.value(here, json_scalar(other)?, None),
        }
    }
    Ok(())
}

/// A value of `serde_json` as the format typed it: a number written without a point or an
/// exponent is an integer.
pub fn json_scalar(value: &serde_json::Value) -> Result<Scalar<'_>, String> {
    match value {
        serde_json::Value::Number(n) => match (n.as_i64(), n.is_f64(), n.as_f64()) {
            (Some(i), _, _) => Ok(Scalar::Int(i)),
            (None, true, Some(f)) => Ok(Scalar::Float(f)),
            _ => Err(format!("number out of range: {n}")),
        },
        serde_json::Value::Bool(b) => Ok(Scalar::Bool(*b)),
        serde_json::Value::String(s) => Ok(Scalar::Text(s)),
        other => Err(format!("unexpected {other}")),
    }
}

/// `ron` (witness): a map by serde, walked.
pub fn ron_serde(text: &str, sink: &mut dyn Sink) -> Result<(), String> {
    let map: BTreeMap<String, ron::Value> = ron::from_str(text).map_err(|e| e.to_string())?;
    for (key, value) in &map {
        ron_value(value, extend(ROOT, key), key, sink)?;
    }
    Ok(())
}

fn ron_value(value: &ron::Value, here: u64, key: &str, sink: &mut dyn Sink) -> Result<(), String> {
    if let ron::Value::Map(map) = value {
        for (k, v) in map.iter() {
            let ron::Value::String(k) = k else {
                return Err(format!("{key}: a key that is not a text"));
            };
            ron_value(v, extend(here, k), k, sink)?;
        }
        return Ok(());
    }
    sink.value(here, ron_scalar(value)?, None);
    Ok(())
}

/// A value of `ron` as the format typed it.
pub fn ron_scalar(value: &ron::Value) -> Result<Scalar<'_>, String> {
    use ron::value::Number;
    match value {
        ron::Value::Number(n) => match n {
            Number::I8(i) => Ok(Scalar::Int(i64::from(*i))),
            Number::I16(i) => Ok(Scalar::Int(i64::from(*i))),
            Number::I32(i) => Ok(Scalar::Int(i64::from(*i))),
            Number::I64(i) => Ok(Scalar::Int(*i)),
            Number::U8(i) => Ok(Scalar::Int(i64::from(*i))),
            Number::U16(i) => Ok(Scalar::Int(i64::from(*i))),
            Number::U32(i) => Ok(Scalar::Int(i64::from(*i))),
            Number::U64(i) => i64::try_from(*i)
                .map(Scalar::Int)
                .map_err(|_| out_of_range(i)),
            Number::F32(f) => Ok(Scalar::Float(f64::from(f.get()))),
            Number::F64(f) => Ok(Scalar::Float(f.get())),
            other => Err(format!("unexpected number {other:?}")),
        },
        ron::Value::Bool(b) => Ok(Scalar::Bool(*b)),
        ron::Value::String(s) => Ok(Scalar::Text(s)),
        other => Err(format!("unexpected {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{edit_file, flat, profiles, user, write};
    use crate::tally::Tally;

    /// Counts the values a reader gives with a position.
    #[derive(Default)]
    struct Placed {
        values: usize,
        with_position: usize,
    }

    impl Sink for Placed {
        fn value(&mut self, _path: u64, _value: Scalar<'_>, at: Option<crate::tally::Position>) {
            self.values += 1;
            self.with_position += usize::from(at.is_some());
        }
    }

    #[test]
    fn kdl_gives_every_position_with_span_and_none_without() {
        let span = cfg!(feature = "kdl-span");
        assert_eq!(KDL, if span { "kdl-span" } else { "kdl" });
        let all = candidates();
        assert!(all.iter().any(|c| c.0 == KDL && c.2 == span));
        // The witnesses run only in the builds without kdl's positions.
        assert_eq!(all.len(), if span { 2 } else { 5 });
        let text = write(&flat(13, 50, "flat"), crate::data::Format::Kdl).text;
        let mut placed = Placed::default();
        assert_eq!(kdl(&text, &mut placed), Ok(()));
        assert!(placed.values > 50);
        let expected = if span { placed.values } else { 0 };
        assert_eq!(placed.with_position, expected);
    }

    #[test]
    fn every_reader_gives_back_what_was_written() {
        for load in [
            flat(11, 120, "flat"),
            edit_file(11, 120, "edit"),
            profiles(11, 10, 30),
            user(11, 40),
        ] {
            for (name, reader, positions, format) in candidates() {
                let written = write(&load, format);
                let mut tally = Tally::default();
                let read = reader(&written.text, &mut tally);
                assert_eq!(read, Ok(()), "{name} {}", load.name);
                let expected = if positions {
                    written.tally
                } else {
                    written.tally.without_positions()
                };
                assert_eq!(tally, expected, "{name} {}", load.name);
            }
        }
    }
}
