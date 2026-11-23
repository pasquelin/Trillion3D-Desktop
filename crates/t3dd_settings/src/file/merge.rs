//! The merge of three versions of a file of the author, by name of setting and by section
//! (`docs/design/reglages.md` §3.11, « Fusionner un fichier de réglages par clé »; DEC-143,
//! DEC-188): what changed on one side passes; what changed on both sides to two values keeps
//! ours, and the conflict is kept in a table `[[merge_conflict]]` of the same file, which
//! stays valid TOML. Our comments and our order are kept: the merge edits our version.

use std::collections::{BTreeMap, BTreeSet};

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

use crate::codes;
use crate::file::author::{
    CONFLICT_BASE, CONFLICT_NAME, CONFLICT_OURS, CONFLICT_SECTION, CONFLICT_THEIRS, MERGE_CONFLICT,
};
use crate::file::text::{FLOAT_64_BITS, float_text};
use crate::file::toml_text::toml_string;
use crate::file::{LineIndex, SettingsFileError};

/// A conflict: one entry changed on both sides, to two values.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MergeConflict {
    /// The section, its tables joined by `.`: `values`, `profiles.<selector>.<name>`…; empty
    /// for a key at the root.
    pub section: Box<str>,
    /// The name of the entry.
    pub name: Box<str>,
    /// Its value in the common version, as TOML; `None` when absent there.
    pub base: Option<Box<str>>,
    /// Ours, kept in the file.
    pub ours: Option<Box<str>>,
    /// Theirs.
    pub theirs: Option<Box<str>>,
}

/// What a merge gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MergeOutcome {
    /// The file merged.
    pub text: String,
    /// The conflicts, also kept in the file.
    pub conflicts: Vec<MergeConflict>,
}

/// Which version a text is, for its error.
const VERSIONS: [&str; 3] = ["base", "ours", "theirs"];

/// One entry: its section and its name.
type Place = (Vec<String>, String);

/// The entries and the tables of one version.
#[derive(Default)]
struct Leaves {
    /// Each entry, by place: the canonical text of its value, and the value.
    entries: BTreeMap<Place, (String, Value)>,
    /// Each table, by its path.
    tables: BTreeSet<Vec<String>>,
}

impl Leaves {
    /// The entries and the tables of `document`, the conflicts kept aside. By an explicit
    /// stack: a file never decides the depth of a call.
    fn of(document: &DocumentMut) -> Self {
        let mut leaves = Self::default();
        let mut stack: Vec<(Vec<String>, &Table)> = vec![(Vec::new(), document.as_table())];
        while let Some((path, table)) = stack.pop() {
            for (name, item) in table.iter() {
                if path.is_empty() && name == MERGE_CONFLICT {
                    continue;
                }
                match item {
                    Item::Table(inner) => {
                        let mut deeper = path.clone();
                        deeper.push(String::from(name));
                        leaves.tables.insert(deeper.clone());
                        stack.push((deeper, inner));
                    }
                    Item::Value(value) => {
                        leaves.entries.insert(
                            (path.clone(), String::from(name)),
                            (canonical(value), value.clone()),
                        );
                    }
                    Item::ArrayOfTables(tables) => {
                        // Not a form of a file of settings: compared whole, as a value.
                        let whole = tables.to_string();
                        leaves.entries.insert(
                            (path.clone(), String::from(name)),
                            (whole.clone(), Value::from(whole)),
                        );
                    }
                    Item::None => {}
                }
            }
        }
        leaves
    }

    /// The entries of the table `path`.
    fn entries_of<'a>(&'a self, path: &'a [String]) -> impl Iterator<Item = &'a str> + 'a {
        self.entries
            .iter()
            .filter(move |((section, _), _)| section.as_slice() == path)
            .map(|((_, name), _)| name.as_str())
    }
}

/// The text of a value without its spaces, its comments and its writing (`0x10` is `16`):
/// two versions agree when their values do.
fn canonical(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

/// Writes the canonical text of `value`: strings escaped one way, numbers in their shortest
/// form, the keys of an inline table sorted.
fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::String(text) => toml_string(text.value(), out),
        Value::Integer(number) => out.push_str(&number.value().to_string()),
        Value::Float(number) => float_text(*number.value(), FLOAT_64_BITS, out),
        Value::Boolean(flag) => out.push_str(if *flag.value() { "true" } else { "false" }),
        Value::Datetime(date) => out.push_str(&date.value().to_string()),
        Value::Array(array) => {
            out.push('[');
            for (at, item) in array.iter().enumerate() {
                if at > 0 {
                    out.push_str(", ");
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::InlineTable(inline) => {
            let mut fields: Vec<(&str, &Value)> = inline.iter().collect();
            fields.sort_by(|a, b| a.0.cmp(b.0));
            out.push('{');
            for (at, (key, item)) in fields.into_iter().enumerate() {
                if at > 0 {
                    out.push_str(", ");
                }
                toml_string(key, out);
                out.push_str(" = ");
                write_canonical(item, out);
            }
            out.push('}');
        }
    }
}

/// Parses version `which` of the file.
fn parse(text: &str, which: usize) -> Result<DocumentMut, SettingsFileError> {
    text.parse::<DocumentMut>().map_err(|error| {
        let lines = LineIndex::new(text);
        let span = error.span().map_or(t3dd_reflect::TextSpan::NONE, |range| {
            t3dd_reflect::TextSpan {
                start: range.start,
                end: range.end,
            }
        });
        let version = VERSIONS.get(which).copied().unwrap_or_default();
        SettingsFileError::Invalid(lines.error(
            codes::FILE_INVALID,
            span,
            format!("{version}: {}", error.message()),
        ))
    })
}

/// The table at `path` in `root`, created when absent: the tables on the way implicit.
fn table_at<'d>(root: &'d mut Table, path: &[String]) -> Option<&'d mut Table> {
    let mut at = root;
    for (rank, part) in path.iter().enumerate() {
        if !at.contains_key(part) {
            let mut fresh = Table::new();
            fresh.set_implicit(rank + 1 < path.len());
            at.insert(part, Item::Table(fresh));
        }
        at = at.get_mut(part)?.as_table_mut()?;
    }
    Some(at)
}

/// The table at `path` in `root`, when present.
fn table_of<'d>(root: &'d mut Table, path: &[String]) -> Option<&'d mut Table> {
    let mut at = root;
    for part in path {
        at = at.get_mut(part)?.as_table_mut()?;
    }
    Some(at)
}

/// Merges three versions of a file of the author, by name of entry and by section.
pub fn merge3(base: &str, ours: &str, theirs: &str) -> Result<MergeOutcome, SettingsFileError> {
    let base_document = parse(base, 0)?;
    let mut merged = parse(ours, 1)?;
    let theirs_document = parse(theirs, 2)?;
    let (base_leaves, our_leaves, their_leaves) = (
        Leaves::of(&base_document),
        Leaves::of(&merged),
        Leaves::of(&theirs_document),
    );
    let places: BTreeSet<&Place> = base_leaves
        .entries
        .keys()
        .chain(our_leaves.entries.keys())
        .chain(their_leaves.entries.keys())
        .collect();
    let mut conflicts = Vec::new();
    for place in places {
        let text = |leaves: &Leaves| leaves.entries.get(place).map(|(text, _)| text.clone());
        let (b, o, t) = (text(&base_leaves), text(&our_leaves), text(&their_leaves));
        if o == t || t == b {
            continue;
        }
        let (section, name) = place;
        if o == b {
            // Changed on their side only: theirs passes.
            match their_leaves.entries.get(place) {
                Some((_, value)) => {
                    if let Some(table) = table_at(merged.as_table_mut(), section) {
                        put(table, name, value.clone());
                    }
                }
                None => {
                    if let Some(table) = table_of(merged.as_table_mut(), section) {
                        table.remove(name);
                    }
                }
            }
            continue;
        }
        conflicts.push(MergeConflict {
            section: section.join(".").into_boxed_str(),
            name: Box::from(name.as_str()),
            base: b.map(String::into_boxed_str),
            ours: o.map(String::into_boxed_str),
            theirs: t.map(String::into_boxed_str),
        });
    }
    // A table they added, empty, comes too; a table they removed that we left as it was
    // goes too.
    for path in &their_leaves.tables {
        if !base_leaves.tables.contains(path) && !our_leaves.tables.contains(path) {
            table_at(merged.as_table_mut(), path);
        }
    }
    for path in &base_leaves.tables {
        let unchanged_here = base_leaves.entries_of(path).eq(our_leaves.entries_of(path))
            && base_leaves.entries_of(path).all(|name| {
                let place = (path.clone(), String::from(name));
                base_leaves.entries.get(&place).map(|(text, _)| text)
                    == our_leaves.entries.get(&place).map(|(text, _)| text)
            });
        if !their_leaves.tables.contains(path)
            && our_leaves.tables.contains(path)
            && unchanged_here
            && let Some((last, parent)) = path.split_last()
            && let Some(table) = table_of(merged.as_table_mut(), parent)
        {
            table.remove(last);
        }
    }
    keep_conflicts(&mut merged, &base_document, &theirs_document, &conflicts);
    Ok(MergeOutcome {
        text: merged.to_string(),
        conflicts,
    })
}

/// Puts `value` under `name`, keeping the spaces and the comment of the value it replaces.
fn put(table: &mut Table, name: &str, mut value: Value) {
    match table.get_mut(name) {
        Some(Item::Value(former)) => {
            *value.decor_mut() = former.decor().clone();
            *former = value;
        }
        Some(item) => *item = Item::Value(value),
        None => {
            value.decor_mut().clear();
            table.insert(name, Item::Value(value));
        }
    }
}

/// The conflicts of the file: ours, theirs that neither the common version nor ours holds,
/// then the new ones.
fn keep_conflicts(
    merged: &mut DocumentMut,
    base: &DocumentMut,
    theirs: &DocumentMut,
    conflicts: &[MergeConflict],
) {
    let held = |document: &DocumentMut| match document.get(MERGE_CONFLICT) {
        Some(Item::ArrayOfTables(tables)) => tables.clone(),
        _ => ArrayOfTables::new(),
    };
    let mut kept = held(merged);
    let base_kept = held(base);
    let known: Vec<String> = kept
        .iter()
        .chain(base_kept.iter())
        .map(Table::to_string)
        .collect();
    for table in held(theirs).iter() {
        if !known.contains(&table.to_string()) {
            kept.push(table.clone());
        }
    }
    for conflict in conflicts {
        let mut table = Table::new();
        table.insert(CONFLICT_SECTION, toml_edit::value(&*conflict.section));
        table.insert(CONFLICT_NAME, toml_edit::value(&*conflict.name));
        for (key, text) in [
            (CONFLICT_BASE, &conflict.base),
            (CONFLICT_OURS, &conflict.ours),
            (CONFLICT_THEIRS, &conflict.theirs),
        ] {
            if let Some(text) = text {
                table.insert(key, toml_edit::value(&**text));
            }
        }
        kept.push(table);
    }
    if !kept.is_empty() {
        merged.insert(MERGE_CONFLICT, Item::ArrayOfTables(kept));
    }
}
