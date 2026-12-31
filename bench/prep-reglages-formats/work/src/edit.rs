//! F4: one key changed in a file the author also writes by hand, comments, order and layout
//! kept; then the text produced. `toml_edit` against `kdl` only: the others do not keep the
//! form of a file.

use crate::data::{EDIT_KEYS_LEAST, Format, Load, Node, Val, after_value, key_text};
use crate::fields;
use crate::read::Reader;
use crate::tally::{ROOT, Scalar, Tally, entry_hash, extend};
use serde_json::{Value, json};

/// The table of the settings in a settings file.
pub const SECTION: &str = fields::VALUES;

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
    first_where(load, kind, |_| true).map(|(key, value, _)| (key, value))
}

/// The first entry of the settings table holding a value of `kind` whose comment at the end of
/// the line passes `trailing`: its key, its value and that comment.
fn first_where(
    load: &Load,
    kind: &str,
    trailing: impl Fn(Option<&str>) -> bool,
) -> Option<(String, Val, Option<String>)> {
    load.section(SECTION)?.iter().find_map(|i| match &i.node {
        Node::Leaf(v) if v.scalar().kind() == kind && trailing(i.trailing.as_deref()) => {
            Some((i.key.clone(), v.clone(), i.trailing.clone()))
        }
        _ => None,
    })
}

/// Whether `after` is `before` with the text of `old` replaced by that of `new`, `tail` (what
/// follows the value on its line: the comment at its end, or nothing) kept after it, in
/// `format`: the value written in place, in the form the file gives it.
fn written_in_place(
    before: &str,
    after: &str,
    (old, new): (&Val, &Val),
    format: Format,
    tail: &str,
) -> bool {
    let start = before
        .strip_suffix(tail)
        .and_then(|b| b.strip_suffix(old.text(format).as_str()));
    start.is_some_and(|start| {
        after.strip_prefix(start).and_then(|a| a.strip_suffix(tail))
            == Some(new.text(format).as_str())
    })
}

/// The index and the text of the line of `key` in a text the generator wrote in TOML or KDL:
/// the key as both write it ([`key_text`]: bare when it can be, quoted otherwise), then a
/// space.
fn line_of<'a>(text: &'a str, key: &str) -> Option<(usize, &'a str)> {
    let written = format!("{} ", key_text(key));
    text.lines()
        .enumerate()
        .find(|(_, l)| l.trim_start().starts_with(&written))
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

/// The kinds of value an edit is checked on, as [`Scalar::kind`] names them: one of each, as
/// many as [`Val::KINDS`] (the length of the array is that count, so the two cannot differ).
const KINDS: [Scalar<'static>; Val::KINDS] = [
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

/// One way of editing, checked.
struct Form<'a> {
    /// The candidate.
    candidate: &'a str,
    /// The way of editing.
    way: &'a str,
    /// The format of the file.
    format: Format,
    /// The text before.
    before: &'a str,
    /// The line of the key in `before`: its index and its text.
    at: Option<(usize, &'a str)>,
    /// The reader of the candidate.
    reader: Reader,
    /// The text written.
    after: Result<String, String>,
}

/// What each way of editing does to the file, for each kind of value, on the first value of the
/// kind (it has a comment at the end of its line, C4) and on the first one without such a
/// comment: lines changed (the demand: one), whether that line is the old one with the new value
/// written in place of the old, in the form the file gives it (a quoted text stays quoted), the
/// comment at its end kept, and whether the text written reads back to the file with that one
/// value changed. Read on the load of F4 and its texts in TOML and in KDL (`toml`, `kdl_text`,
/// those the timed edits read), outside any timing. A kind without a value that has a
/// comment at the end of its line, or without one that has none, is an error: one of the two
/// cases would go unchecked.
pub fn checks(load: &Load, toml: &str, kdl_text: &str) -> Result<Value, String> {
    let mut targets = Vec::new();
    for kind in KINDS.map(|s| s.kind()) {
        for (commented, what) in [(true, "with"), (false, "without")] {
            targets.push(
                first_where(load, kind, |t| t.is_some() == commented).ok_or_else(|| {
                    format!(
                        "no {kind} value {what} a comment at the end of its line \
                         (C4 needs at least {EDIT_KEYS_LEAST} keys)"
                    )
                })?,
            );
        }
    }
    let mut out = Vec::new();
    for (key, old, trailing) in targets {
        // The line of the key in each text, found once.
        let at_toml = line_of(toml, &key);
        let at_kdl = line_of(kdl_text, &key);
        let kind = old.scalar().kind();
        let new = old.changed();
        let expected = tally_after(load, &key, &old, &new);
        let plain_toml = toml_edit_parse(toml).map(|mut doc| {
            toml_edit_set_plainly(&mut doc, &key, &new);
            doc.to_string()
        });
        let plain_kdl = kdl_parse(kdl_text).and_then(|mut doc| {
            kdl_set_plainly(&mut doc, &key, &new)?;
            Ok(doc.to_string())
        });
        let forms: [Form<'_>; 4] = [
            Form {
                candidate: fields::TOML_EDIT,
                way: "kept decor",
                format: Format::Toml,
                before: toml,
                at: at_toml,
                reader: crate::read::toml_edit,
                after: toml_edit_from_text(toml, &key, &new),
            },
            Form {
                candidate: crate::read::KDL,
                way: "value_repr written again",
                format: Format::Kdl,
                before: kdl_text,
                at: at_kdl,
                reader: crate::read::kdl,
                after: kdl_from_text(kdl_text, &key, &new),
            },
            Form {
                candidate: fields::TOML_EDIT,
                way: "plain assignment (not timed)",
                format: Format::Toml,
                before: toml,
                at: at_toml,
                reader: crate::read::toml_edit,
                after: plain_toml,
            },
            Form {
                candidate: crate::read::KDL,
                way: "set_value alone (not timed)",
                format: Format::Kdl,
                before: kdl_text,
                at: at_kdl,
                reader: crate::read::kdl,
                after: plain_kdl,
            },
        ];
        for Form {
            candidate,
            way,
            format,
            before,
            at,
            reader,
            after,
        } in forms
        {
            let after = after?;
            let mut tally = Tally::default();
            let read = reader(&after, &mut tally);
            let tail = after_value(format, trailing.as_deref(), "");
            let line_before = at.map(|(_, line)| line);
            let line_after = at.and_then(|(n, _)| after.lines().nth(n));
            let in_place = line_before
                .zip(line_after)
                .is_some_and(|(a, b)| written_in_place(a, b, (&old, &new), format, &tail));
            out.push(json!({
                fields::CANDIDATE: candidate,
                fields::WAY: way,
                fields::KIND: kind,
                "key": key,
                fields::TRAILING_COMMENT: trailing,
                "lines": before.lines().count(),
                fields::LINES_CHANGED: changed_lines(before, &after),
                fields::VALUE_WRITTEN_IN_PLACE: in_place,
                fields::TRAILING_COMMENT_KEPT: trailing
                    .as_ref()
                    .map(|_| line_after.is_some_and(|l| l.ends_with(&*tail))),
                "reads_back": read.is_ok(),
                fields::HOLDS_THE_NEW_VALUE: read.is_ok() && tally.without_positions() == expected,
                "line_before": line_before,
                "line_after": line_after,
            }));
        }
    }
    Ok(json!(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{edit_file, flat, write};

    /// The checks of `load`, on its texts as the generator writes them.
    fn checked(load: &Load) -> Result<Value, String> {
        let (toml, kdl) = (
            write(load, Format::Toml).text,
            write(load, Format::Kdl).text,
        );
        checks(load, &toml, &kdl)
    }

    #[test]
    fn lines_changed_are_counted() {
        assert_eq!(changed_lines("a\nb\nc\n", "a\nx\nc\n"), Some(1));
        assert_eq!(changed_lines("a\nb\n", "a\nb\n"), Some(0));
        assert_eq!(changed_lines("a\nb\n", "a\nb\nc\n"), None);
        assert_eq!(changed_lines("a\nb\n", "a\nb"), None);
    }

    fn ways<'a>(checks: &'a Value, way: &str) -> Vec<&'a Value> {
        checks
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["way"] == way)
            .collect()
    }

    #[test]
    fn the_kept_forms_change_one_line_and_the_value_and_keep_the_comment() {
        let load = edit_file(17, 200, "edit");
        let checks = checked(&load).unwrap_or_default();
        let kept: Vec<&Value> = checks
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| !c["way"].as_str().unwrap_or("").contains("not timed"))
            .collect();
        // Two candidates, four kinds, a value with a comment at the end of its line and one
        // without.
        assert_eq!(kept.len(), 16);
        let commented = kept.iter().filter(|c| c["trailing_comment"].is_string());
        assert_eq!(commented.count(), 8);
        for check in kept {
            assert_eq!(check["lines_changed"], 1, "{check}");
            assert_eq!(check["value_written_in_place"], true, "{check}");
            assert_eq!(check["holds_the_new_value"], true, "{check}");
            let kept_comment = check["trailing_comment"].is_string().then_some(true);
            assert_eq!(
                check["trailing_comment_kept"],
                json!(kept_comment),
                "{check}"
            );
        }
    }

    #[test]
    fn the_plain_forms_drop_the_comment_or_change_nothing() {
        let checks = checked(&edit_file(17, 200, "edit")).unwrap_or_default();
        // `toml_edit`, the decor of the old value dropped: the comment at the end of the line
        // goes, so the value is no longer written in place; without a comment, the line is the
        // same as with the kept decor.
        for check in ways(&checks, "plain assignment (not timed)") {
            let commented = check["trailing_comment"].is_string();
            assert_eq!(check["lines_changed"], 1, "{check}");
            assert_eq!(check["value_written_in_place"], !commented, "{check}");
            let kept_comment = commented.then_some(false);
            assert_eq!(
                check["trailing_comment_kept"],
                json!(kept_comment),
                "{check}"
            );
        }
        // kdl, `set_value` alone: the old text stays, nothing changes.
        for check in ways(&checks, "set_value alone (not timed)") {
            assert_eq!(check["lines_changed"], 0, "{check}");
            assert_eq!(check["value_written_in_place"], false, "{check}");
        }
    }

    #[test]
    fn from_the_least_keys_every_kind_has_a_value_with_and_without_a_comment() {
        for keys in EDIT_KEYS_LEAST..EDIT_KEYS_LEAST + 40 {
            for seed in 0..50 {
                let load = edit_file(seed, keys, "edit");
                for kind in KINDS.map(|s| s.kind()) {
                    assert!(first_where(&load, kind, |t| t.is_some()).is_some());
                    assert!(
                        first_where(&load, kind, |t| t.is_none()).is_some(),
                        "{kind}, {keys} keys, seed {seed}"
                    );
                }
            }
        }
        let load = edit_file(3, EDIT_KEYS_LEAST, "edit");
        assert!(checked(&load).is_ok_and(|c| c.as_array().map_or(0, Vec::len) == 32));
    }

    #[test]
    fn the_checks_read_the_texts_they_are_given() {
        let load = edit_file(5, 60, "edit");
        let toml = format!(
            "# a line of the author\n{}",
            write(&load, Format::Toml).text
        );
        let kdl = write(&load, Format::Kdl).text;
        let found = checks(&load, &toml, &kdl).unwrap_or_default();
        let lines = |candidate: &str| -> Vec<&Value> {
            found
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| c["candidate"] == candidate)
                .map(|c| &c["lines"])
                .collect()
        };
        assert!(!lines("toml_edit").is_empty());
        assert!(
            lines("toml_edit")
                .iter()
                .all(|n| **n == toml.lines().count())
        );
        assert!(
            lines(crate::read::KDL)
                .iter()
                .all(|n| **n == kdl.lines().count())
        );
        // On the shifted TOML, the kept form still changes one line, the value written in
        // place: the line of the key is read in the text given, not in one written again.
        let kept: Vec<&Value> = found
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["candidate"] == "toml_edit" && c["way"] == "kept decor")
            .collect();
        assert_eq!(kept.len(), 8);
        for check in kept {
            assert_eq!(check["lines_changed"], 1, "{check}");
            assert_eq!(check["value_written_in_place"], true, "{check}");
        }
    }

    #[test]
    fn a_kind_without_a_value_lacking_a_comment_is_refused() {
        // Six keys: one boolean and one text, each the first of its kind, so commented.
        let load = edit_file(3, 6, "edit");
        let refused = checked(&load);
        assert!(
            refused
                .as_ref()
                .is_err_and(|e| e.contains("without a comment")),
            "{refused:?}"
        );
    }

    #[test]
    fn an_edit_file_without_a_comment_at_the_end_of_a_line_is_refused() {
        assert!(checked(&flat(17, 200, "edit")).is_err());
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
        let values = (&old, &new);
        assert!(written_in_place(
            "k = \"ab\"",
            "k = \"abx\"",
            values,
            Format::Toml,
            ""
        ));
        assert!(!written_in_place(
            "k \"ab\"",
            "k abx",
            values,
            Format::Kdl,
            ""
        ));
        let tail = " # by hand";
        assert!(written_in_place(
            "k = \"ab\" # by hand",
            "k = \"abx\" # by hand",
            values,
            Format::Toml,
            tail
        ));
        assert!(!written_in_place(
            "k = \"ab\" # by hand",
            "k = \"abx\"",
            values,
            Format::Toml,
            tail
        ));
    }

    #[test]
    fn the_line_of_a_key_is_that_key_and_not_a_longer_one() {
        let text = "[values]\n\"a.b_12\" = 1\n\"a.b_1\" = 2\n";
        assert_eq!(line_of(text, "a.b_1"), Some((2, "\"a.b_1\" = 2")));
        assert_eq!(line_of(text, "a.b_12"), Some((1, "\"a.b_12\" = 1")));
        let kdl = "    \"a.b_1\" 2\n";
        assert_eq!(line_of(kdl, "a.b_1"), Some((0, "    \"a.b_1\" 2")));
        // A key every format takes bare is found bare, as the generator writes it.
        let bare = "format_version = 2\nformat = \"t3dd.settings.v1\"\n";
        assert_eq!(
            line_of(bare, "format"),
            Some((1, "format = \"t3dd.settings.v1\""))
        );
        assert_eq!(
            line_of(bare, "format_version"),
            Some((0, "format_version = 2"))
        );
        assert_eq!(
            line_of("    format 1\n", "format"),
            Some((0, "    format 1"))
        );
    }
}
