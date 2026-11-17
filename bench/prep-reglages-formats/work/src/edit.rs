//! F4: one key changed in a file the author also writes by hand, comments, order and layout
//! kept; then the text produced. `toml_edit` against `kdl` only: the others do not keep the
//! form of a file.

use crate::data::{Format, Load, Node, Val, write};
use crate::read::Reader;
use crate::tally::{ROOT, Scalar, Tally, entry_hash, extend};
use serde_json::{Value, json};

/// The table of the settings in a settings file.
pub const SECTION: &str = "values";

/// `toml_edit`: the value replaced, its decor (the spaces and comments around it) kept.
pub fn toml_edit_set(
    doc: &mut toml_edit::DocumentMut,
    key: &str,
    value: &Val,
) -> Result<(), String> {
    let slot = doc
        .get_mut(SECTION)
        .and_then(toml_edit::Item::as_table_like_mut)
        .and_then(|t| t.get_mut(key))
        .and_then(toml_edit::Item::as_value_mut)
        .ok_or_else(|| format!("{key}: not found"))?;
    // Taken, not copied: the old value is dropped right after.
    let decor = std::mem::take(slot.decor_mut());
    *slot = crate::write::toml_edit_value(value);
    *slot.decor_mut() = decor;
    Ok(())
}

/// `toml_edit`, the way most of its users write it: `doc[table][key] = value(v)`, the decor
/// of the old value dropped. Checked, never timed.
fn toml_edit_set_plainly(doc: &mut toml_edit::DocumentMut, key: &str, value: &Val) {
    doc[SECTION][key] = toml_edit::value(crate::write::toml_edit_value(value));
}

/// The entry of `key` in the settings table of a kdl document.
fn kdl_entry<'a>(
    doc: &'a mut kdl::KdlDocument,
    key: &str,
) -> Result<&'a mut kdl::KdlEntry, String> {
    doc.get_mut(SECTION)
        .and_then(|n| n.children_mut().as_mut())
        .and_then(|c| c.get_mut(key))
        .and_then(|n| n.entries_mut().first_mut())
        .ok_or_else(|| format!("{key}: not found"))
}

/// `kdl`: the value replaced, and the text kdl keeps for it (`value_repr`) written again in its
/// own place; the spaces around it kept. A text the file quotes stays quoted: kdl's display
/// would write it bare when it can, which changes the form the author wrote (`toml_edit` keeps
/// the quotes).
pub fn kdl_set(doc: &mut kdl::KdlDocument, key: &str, value: &Val) -> Result<(), String> {
    let entry = kdl_entry(doc, key)?;
    let new = crate::write::kdl_value(value);
    if let Some(format) = entry.format_mut() {
        write_kdl_repr(&mut format.value_repr, &new);
    }
    entry.set_value(new);
    Ok(())
}

/// `repr`, the text kdl keeps for a value, written again for `value`: quoted, `\` and `"`
/// escaped, when it was quoted and `value` is a text; as kdl displays it otherwise.
fn write_kdl_repr(repr: &mut String, value: &kdl::KdlValue) {
    use std::fmt::Write as _;
    let quoted = repr.starts_with('"');
    repr.clear();
    match value {
        kdl::KdlValue::String(text) if quoted => {
            repr.push('"');
            for c in text.chars() {
                if matches!(c, '\\' | '"') {
                    repr.push('\\');
                }
                repr.push(c);
            }
            repr.push('"');
        }
        // Writing into a `String` does not fail.
        other => {
            let _ = write!(repr, "{other}");
        }
    }
}

/// `kdl`, with `set_value` alone: the text kdl keeps for the old value stays, and is what it
/// writes. Checked, never timed.
fn kdl_set_plainly(doc: &mut kdl::KdlDocument, key: &str, value: &Val) -> Result<(), String> {
    kdl_entry(doc, key)?.set_value(crate::write::kdl_value(value));
    Ok(())
}

/// The lines of `after` that differ from those of `before`, when both have the same count of
/// lines and the same ending; `None` otherwise (lines added or removed).
pub fn changed_lines(before: &str, after: &str) -> Option<usize> {
    if before.lines().count() != after.lines().count()
        || before.ends_with('\n') != after.ends_with('\n')
    {
        return None;
    }
    Some(
        before
            .lines()
            .zip(after.lines())
            .filter(|(a, b)| a != b)
            .count(),
    )
}

/// The first key of the settings table holding a value of `kind` (as [`Scalar::kind`] names
/// it), and its value.
pub fn first_of_kind(load: &Load, kind: &str) -> Option<(String, Val)> {
    load.section(SECTION)?.iter().find_map(|i| match &i.node {
        Node::Leaf(v) if v.scalar().kind() == kind => Some((i.key.clone(), v.clone())),
        _ => None,
    })
}

/// Whether `after` is `before` with the text of `old` at its end replaced by that of `new`, in
/// `format`: the value written in place, in the form the file gives it.
fn written_in_place(before: &str, after: &str, old: &Val, new: &Val, format: Format) -> bool {
    before
        .strip_suffix(old.text(format).as_str())
        .is_some_and(|start| after.strip_prefix(start) == Some(new.text(format).as_str()))
}

/// The tally of `load` once `key` holds `new` instead of `old`, without positions.
fn tally_after(load: &Load, key: &str, old: &Val, new: &Val) -> Tally {
    let path = extend(extend(ROOT, SECTION), key);
    let mut tally = load.tally();
    tally.sum = tally
        .sum
        .wrapping_sub(entry_hash(path, old.scalar()))
        .wrapping_add(entry_hash(path, new.scalar()));
    tally
}

/// The kinds of value an edit is checked on, as [`Scalar::kind`] names them: one of each.
const KINDS: [Scalar<'static>; 4] = [
    Scalar::Int(0),
    Scalar::Float(0.0),
    Scalar::Bool(false),
    Scalar::Text(""),
];

/// A `toml_edit` document of `text`, to edit.
pub fn toml_edit_parse(text: &str) -> Result<toml_edit::DocumentMut, String> {
    text.parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())
}

/// One edit, from the text: parse, change, write. The kept form.
pub fn toml_edit_from_text(text: &str, key: &str, value: &Val) -> Result<String, String> {
    let mut doc = toml_edit_parse(text)?;
    toml_edit_set(&mut doc, key, value)?;
    Ok(doc.to_string())
}

/// A `kdl` document of `text`, to edit.
pub fn kdl_parse(text: &str) -> Result<kdl::KdlDocument, String> {
    kdl::KdlDocument::parse_v2(text).map_err(|e| crate::read::kdl_error_text(&e))
}

/// One edit, from the text: parse, change, write. The kept form.
pub fn kdl_from_text(text: &str, key: &str, value: &Val) -> Result<String, String> {
    let mut doc = kdl_parse(text)?;
    kdl_set(&mut doc, key, value)?;
    Ok(doc.to_string())
}

/// One way of editing, checked: the candidate, the way, the format, the text before, the reader
/// of the candidate, and the text written.
type Form<'a> = (
    &'a str,
    &'a str,
    Format,
    &'a str,
    Reader,
    Result<String, String>,
);

/// What each way of editing does to the file, for each kind of value: lines changed (the
/// demand: one), whether that line is the old one with the new value written in place of the
/// old, in the form the file gives it (a quoted text stays quoted), and whether the text
/// written reads back to the file with that one value changed. Read on the load of F4, outside
/// any timing.
pub fn checks(load: &Load) -> Result<Value, String> {
    let toml = write(load, Format::Toml).text;
    let kdl_text = write(load, Format::Kdl).text;
    let mut out = Vec::new();
    for kind in KINDS.map(|s| s.kind()) {
        let (key, old) = first_of_kind(load, kind).ok_or_else(|| format!("no {kind} value"))?;
        let new = old.changed();
        let expected = tally_after(load, &key, &old, &new);
        let plain_toml = toml_edit_parse(&toml).map(|mut doc| {
            toml_edit_set_plainly(&mut doc, &key, &new);
            doc.to_string()
        });
        let plain_kdl = kdl_parse(&kdl_text).and_then(|mut doc| {
            kdl_set_plainly(&mut doc, &key, &new)?;
            Ok(doc.to_string())
        });
        let forms: [Form<'_>; 4] = [
            (
                "toml_edit",
                "kept decor",
                Format::Toml,
                &toml,
                crate::read::toml_edit,
                toml_edit_from_text(&toml, &key, &new),
            ),
            (
                crate::read::KDL,
                "value_repr written again",
                Format::Kdl,
                &kdl_text,
                crate::read::kdl,
                kdl_from_text(&kdl_text, &key, &new),
            ),
            (
                "toml_edit",
                "plain assignment (not timed)",
                Format::Toml,
                &toml,
                crate::read::toml_edit,
                plain_toml,
            ),
            (
                crate::read::KDL,
                "set_value alone (not timed)",
                Format::Kdl,
                &kdl_text,
                crate::read::kdl,
                plain_kdl,
            ),
        ];
        for (candidate, way, format, before, reader, after) in forms {
            let after = after?;
            let mut tally = Tally::default();
            let read = reader(&after, &mut tally);
            let in_place = before
                .lines()
                .zip(after.lines())
                .find(|(a, b)| a != b)
                .is_some_and(|(a, b)| written_in_place(a, b, &old, &new, format));
            out.push(json!({
                "candidate": candidate,
                "way": way,
                "kind": kind,
                "key": key,
                "lines": before.lines().count(),
                "lines_changed": changed_lines(before, &after),
                "value_written_in_place": in_place,
                "reads_back": read.is_ok(),
                "holds_the_new_value": read.is_ok() && tally.without_positions() == expected,
                "line_before": before.lines().find(|l| l.contains(key.as_str())),
                "line_after": after.lines().find(|l| l.contains(key.as_str())),
            }));
        }
    }
    Ok(json!(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::flat;

    #[test]
    fn lines_changed_are_counted() {
        assert_eq!(changed_lines("a\nb\nc\n", "a\nx\nc\n"), Some(1));
        assert_eq!(changed_lines("a\nb\n", "a\nb\n"), Some(0));
        assert_eq!(changed_lines("a\nb\n", "a\nb\nc\n"), None);
        assert_eq!(changed_lines("a\nb\n", "a\nb"), None);
    }

    #[test]
    fn the_kept_forms_change_one_line_and_the_value() {
        let load = flat(17, 200, "edit");
        let checks = checks(&load).unwrap_or_default();
        let kept: Vec<&Value> = checks
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| !c["way"].as_str().unwrap_or("").contains("not timed"))
            .collect();
        assert_eq!(kept.len(), 8);
        for check in kept {
            assert_eq!(check["lines_changed"], 1, "{check}");
            assert_eq!(check["value_written_in_place"], true, "{check}");
            assert_eq!(check["holds_the_new_value"], true, "{check}");
        }
    }

    #[test]
    fn a_quoted_text_stays_quoted_and_escaped() {
        let mut repr = "\"abc\"".to_owned();
        write_kdl_repr(&mut repr, &kdl::KdlValue::String("a\"b\\c".into()));
        assert_eq!(repr, r#""a\"b\\c""#);
        let mut repr = "abc".to_owned();
        write_kdl_repr(&mut repr, &kdl::KdlValue::String("abcx".into()));
        assert_eq!(repr, "abcx");
        let mut repr = "12".to_owned();
        write_kdl_repr(&mut repr, &kdl::KdlValue::Integer(13));
        assert_eq!(repr, "13");
    }

    #[test]
    fn a_value_in_place_is_the_old_line_with_the_new_text() {
        let (old, new) = (Val::Text("ab".into()), Val::Text("abx".into()));
        assert!(written_in_place(
            "k = \"ab\"",
            "k = \"abx\"",
            &old,
            &new,
            Format::Toml
        ));
        assert!(!written_in_place(
            "k \"ab\"",
            "k abx",
            &old,
            &new,
            Format::Kdl
        ));
    }
}
