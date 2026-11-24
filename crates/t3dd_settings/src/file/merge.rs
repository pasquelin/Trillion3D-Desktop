//! The merge of three versions of a file of the author, by name of setting and by section
//! (`docs/design/reglages.md` §3.11, « Fusionner un fichier de réglages par clé »; DEC-143,
//! DEC-188; amendment 14, point 1): what changed on one side passes, as it was written; what
//! changed on both sides to two values keeps ours, and the conflict is kept in a table
//! `[[merge_conflict]]` of the same file, which stays valid TOML, one per entry. Values are
//! compared in a canonical form: a space, a comment or another way of writing the same value
//! is no change. A table they removed goes only when nothing in it changed on our side. Our
//! comments and our order are kept: the merge edits our version. A file of a newer engine is
//! never written.

use std::collections::{BTreeMap, BTreeSet};

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

use crate::file::SettingsFileError;
use crate::file::author::{
    CONFLICT_BASE, CONFLICT_NAME, CONFLICT_OURS, CONFLICT_SECTION, CONFLICT_THEIRS, MERGE_CONFLICT,
    editable, put_value, table_at,
};
use crate::file::text::FLOAT_64_BITS;
use crate::file::toml_text::{toml_float, toml_string};

/// A conflict: one entry changed on both sides, to two values.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MergeConflict {
    /// The section, its tables joined by `.`: `values`, `profiles.<selector>.<name>`…; empty
    /// for a key at the root.
    pub section: Box<str>,
    /// The name of the entry.
    pub name: Box<str>,
    /// Its value in the common version, in its canonical form; `None` when absent there.
    pub base: Option<Box<str>>,
    /// Ours, kept in the file.
    pub ours: Option<Box<str>>,
    /// Theirs.
    pub theirs: Option<Box<str>>,
}

impl MergeConflict {
    /// The conflict a table `[[merge_conflict]]` keeps.
    pub(crate) fn of_table(table: &Table) -> Self {
        let field = |key| table.get(key).and_then(Item::as_str).map(Box::from);
        Self {
            section: field(CONFLICT_SECTION).unwrap_or_default(),
            name: field(CONFLICT_NAME).unwrap_or_default(),
            base: field(CONFLICT_BASE),
            ours: field(CONFLICT_OURS),
            theirs: field(CONFLICT_THEIRS),
        }
    }

    /// The table that keeps the conflict.
    fn to_table(&self) -> Table {
        let mut table = Table::new();
        table.insert(CONFLICT_SECTION, toml_edit::value(&*self.section));
        table.insert(CONFLICT_NAME, toml_edit::value(&*self.name));
        for (key, text) in [
            (CONFLICT_BASE, &self.base),
            (CONFLICT_OURS, &self.ours),
            (CONFLICT_THEIRS, &self.theirs),
        ] {
            if let Some(text) = text {
                table.insert(key, toml_edit::value(&**text));
            }
        }
        table
    }

    /// Whether it is about the same entry as `other`.
    fn same_place(&self, other: &Self) -> bool {
        self.section == other.section && self.name == other.name
    }
}

/// What a merge gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MergeOutcome {
    /// The file merged.
    pub text: String,
    /// The conflicts this merge found, also kept in the file.
    pub conflicts: Vec<MergeConflict>,
}

/// The paths of the tables of the three versions, each kept once: an entry names its table by
/// its rank here.
#[derive(Default)]
struct Sections {
    ranks: BTreeMap<Vec<String>, usize>,
    paths: Vec<Vec<String>>,
}

impl Sections {
    /// The rank of `path`, given one the first time.
    fn rank(&mut self, path: &[String]) -> usize {
        if let Some(rank) = self.ranks.get(path) {
            return *rank;
        }
        let rank = self.paths.len();
        self.paths.push(path.to_vec());
        self.ranks.insert(path.to_vec(), rank);
        rank
    }

    fn path(&self, rank: usize) -> &[String] {
        self.paths.get(rank).map_or(&[], Vec::as_slice)
    }
}

/// One entry: the rank of its table and its name.
type Place = (usize, String);

/// What a table holds, at any depth: each entry (its table, its name, its canonical text) and
/// each table under it.
type Contents<'a> = (Vec<(&'a [String], &'a str, &'a str)>, Vec<&'a [String]>);

/// The entries and the tables of one version: the canonical text of each entry, nothing else.
#[derive(Default)]
struct Leaves {
    entries: BTreeMap<Place, String>,
    tables: BTreeSet<usize>,
}

impl Leaves {
    /// The entries and the tables of `document`, the conflicts kept aside. By an explicit
    /// stack: a file never decides the depth of a call.
    fn of(document: &DocumentMut, sections: &mut Sections) -> Self {
        let mut leaves = Self::default();
        let mut stack: Vec<(Vec<String>, &Table)> = vec![(Vec::new(), document.as_table())];
        while let Some((path, table)) = stack.pop() {
            let rank = sections.rank(&path);
            for (name, item) in table.iter() {
                if path.is_empty() && name == MERGE_CONFLICT {
                    continue;
                }
                match item {
                    Item::Table(inner) => {
                        let mut deeper = path.clone();
                        deeper.push(String::from(name));
                        leaves.tables.insert(sections.rank(&deeper));
                        stack.push((deeper, inner));
                    }
                    Item::None => {}
                    other => {
                        leaves
                            .entries
                            .insert((rank, String::from(name)), canonical_item(other));
                    }
                }
            }
        }
        leaves
    }

    /// Everything under the table `path`, its own entries and those of its tables, with the
    /// tables themselves: what says whether a version changed it.
    fn under<'a>(&'a self, sections: &'a Sections, path: &'a [String]) -> Contents<'a> {
        let mut entries: Vec<(&[String], &str, &str)> = self
            .entries
            .iter()
            .filter(|((rank, _), _)| sections.path(*rank).starts_with(path))
            .map(|((rank, name), text)| (sections.path(*rank), name.as_str(), text.as_str()))
            .collect();
        entries.sort_unstable();
        let mut tables: Vec<&[String]> = self
            .tables
            .iter()
            .map(|rank| sections.path(*rank))
            .filter(|table| table.starts_with(path))
            .collect();
        tables.sort_unstable();
        (entries, tables)
    }
}

/// The canonical text of an item: a value, or a list of tables.
fn canonical_item(item: &Item) -> String {
    let mut out = String::new();
    match item {
        Item::Value(value) => write_canonical(value, &mut out),
        Item::ArrayOfTables(tables) => {
            out.push_str("[[");
            for (at, table) in tables.iter().enumerate() {
                if at > 0 {
                    out.push_str(", ");
                }
                write_canonical_table(table, &mut out);
            }
            out.push_str("]]");
        }
        Item::Table(table) => write_canonical_table(table, &mut out),
        Item::None => {}
    }
    out
}

/// Writes the canonical text of a table: its keys sorted, its values canonical.
fn write_canonical_table(table: &Table, out: &mut String) {
    let mut fields: Vec<(&str, &Item)> = table.iter().collect();
    fields.sort_by(|a, b| a.0.cmp(b.0));
    out.push('{');
    for (at, (key, item)) in fields.into_iter().enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        toml_string(key, out);
        out.push_str(" = ");
        out.push_str(&canonical_item(item));
    }
    out.push('}');
}

/// Writes the canonical text of `value`: strings escaped one way, numbers in their shortest
/// form (`0x10` is `16`, `inf` and `nan` written by hand), the keys of an inline table sorted.
fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::String(text) => toml_string(text.value(), out),
        Value::Integer(number) => out.push_str(&number.value().to_string()),
        Value::Float(number) => toml_float(*number.value(), FLOAT_64_BITS, out),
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

/// Parses the version `version` (`base`, `ours`, `theirs`) of the file, refusing a file of a
/// newer engine as an edit does.
fn parse(text: &str, version: &str) -> Result<DocumentMut, SettingsFileError> {
    editable(text).map_err(|error| match error {
        SettingsFileError::Invalid(mut error) => {
            error.message = format!("{version}: {}", error.message).into_boxed_str();
            SettingsFileError::Invalid(error)
        }
        other => other,
    })
}

/// The item at `path`, `name` in `document`.
fn item_at<'d>(document: &'d DocumentMut, path: &[String], name: &str) -> Option<&'d Item> {
    let mut at: &Table = document.as_table();
    for part in path {
        at = at.get(part)?.as_table()?;
    }
    at.get(name)
}

/// Merges three versions of a file of the author, by name of entry and by section.
pub fn merge3(base: &str, ours: &str, theirs: &str) -> Result<MergeOutcome, SettingsFileError> {
    let base_document = parse(base, "base")?;
    let mut merged = parse(ours, "ours")?;
    let theirs_document = parse(theirs, "theirs")?;
    let mut sections = Sections::default();
    let base_leaves = Leaves::of(&base_document, &mut sections);
    let our_leaves = Leaves::of(&merged, &mut sections);
    let their_leaves = Leaves::of(&theirs_document, &mut sections);
    let places: BTreeSet<&Place> = base_leaves
        .entries
        .keys()
        .chain(our_leaves.entries.keys())
        .chain(their_leaves.entries.keys())
        .collect();
    let mut conflicts = Vec::new();
    for place in places {
        let (b, o, t) = (
            base_leaves.entries.get(place).map(String::as_str),
            our_leaves.entries.get(place).map(String::as_str),
            their_leaves.entries.get(place).map(String::as_str),
        );
        if o == t || t == b {
            continue;
        }
        let (rank, name) = place;
        let section = sections.path(*rank);
        if o == b {
            // Changed on their side only: theirs passes, as they wrote it.
            match item_at(&theirs_document, section, name) {
                Some(item) => {
                    if let Some(table) = table_at(merged.as_table_mut(), section, true) {
                        match item {
                            Item::Value(value) => put_value(table, name, value.clone()),
                            other => {
                                table.insert(name, other.clone());
                            }
                        }
                    }
                }
                None => {
                    if let Some(table) = table_at(merged.as_table_mut(), section, false) {
                        table.remove(name);
                    }
                }
            }
            continue;
        }
        conflicts.push(MergeConflict {
            section: section.join(".").into_boxed_str(),
            name: Box::from(name.as_str()),
            base: b.map(Box::from),
            ours: o.map(Box::from),
            theirs: t.map(Box::from),
        });
    }
    // A table they added, empty, comes too.
    for rank in &their_leaves.tables {
        if !base_leaves.tables.contains(rank) && !our_leaves.tables.contains(rank) {
            table_at(merged.as_table_mut(), sections.path(*rank), true);
        }
    }
    // A table they removed goes when nothing under it changed on our side: neither an
    // entry nor a table of it, at any depth. The shallowest first: what is under goes with it.
    let mut removed: Vec<&[String]> = Vec::new();
    let mut gone: Vec<&[String]> = base_leaves
        .tables
        .iter()
        .filter(|rank| !their_leaves.tables.contains(rank) && our_leaves.tables.contains(rank))
        .map(|rank| sections.path(*rank))
        .collect();
    gone.sort_by_key(|path| path.len());
    for path in gone {
        if removed.iter().any(|above| path.starts_with(above)) {
            continue;
        }
        if base_leaves.under(&sections, path) != our_leaves.under(&sections, path) {
            continue;
        }
        if let Some((last, parent)) = path.split_last()
            && let Some(table) = table_at(merged.as_table_mut(), parent, false)
        {
            table.remove(last);
            removed.push(path);
        }
    }
    keep_conflicts(&mut merged, &base_document, &theirs_document, &conflicts);
    Ok(MergeOutcome {
        text: merged.to_string(),
        conflicts,
    })
}

/// The conflicts a merge kept in `document`.
fn conflicts_of(document: &DocumentMut) -> Vec<MergeConflict> {
    match document.get(MERGE_CONFLICT) {
        Some(Item::ArrayOfTables(tables)) => tables.iter().map(MergeConflict::of_table).collect(),
        _ => Vec::new(),
    }
}

/// The conflicts of the file: ours, but those they settled (in the common version, gone
/// from theirs); theirs that neither the common version nor ours holds; then the new ones,
/// each in place of a conflict kept on the same entry. Compared by their fields: the same
/// conflict written another way is one conflict.
fn keep_conflicts(
    merged: &mut DocumentMut,
    base: &DocumentMut,
    theirs: &DocumentMut,
    found: &[MergeConflict],
) {
    let ours = conflicts_of(merged);
    let (base, theirs) = (conflicts_of(base), conflicts_of(theirs));
    let mut kept: Vec<MergeConflict> = ours
        .iter()
        .filter(|conflict| !(base.contains(conflict) && !theirs.contains(conflict)))
        .cloned()
        .collect();
    for conflict in &theirs {
        if !base.contains(conflict) && !kept.contains(conflict) {
            kept.push(conflict.clone());
        }
    }
    for conflict in found {
        match kept.iter_mut().find(|held| held.same_place(conflict)) {
            Some(held) => *held = conflict.clone(),
            None => kept.push(conflict.clone()),
        }
    }
    if kept == ours {
        return;
    }
    if kept.is_empty() {
        merged.remove(MERGE_CONFLICT);
        return;
    }
    let mut tables = ArrayOfTables::new();
    for conflict in &kept {
        tables.push(conflict.to_table());
    }
    merged.insert(MERGE_CONFLICT, Item::ArrayOfTables(tables));
}
