//! The merge of three versions of a file of the author, by name of setting and by section
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11, « Fusionner un fichier de réglages par clé »; DEC-143,
//! DEC-188; `001-socle-du-moteur-et-reglages/189-reglages-decision-014-validation.md`, point 1): what changed on one side passes, as it was written; what
//! changed on both sides to two values keeps ours, and the conflict is kept in a table
//! `[[merge_conflict]]` of the same file, which stays valid TOML, one per entry. Values are
//! compared in a canonical form: a space, a comment or another way of writing the same value
//! is no change. A table they removed goes only when nothing in it changed on our side; an
//! entry they add into a section we removed is a conflict, never a section back with it. Our
//! comments and our order are kept: the merge edits our version. A section reads the same
//! written with a header or inline: rewritten from one form to the other, it changes nothing;
//! what the form of our section cannot hold is a conflict, never a value thrown away. A file of
//! a newer engine is never written.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

use crate::file::SettingsFileError;
use crate::file::author::{
    CONFLICT_BASE, CONFLICT_NAME, CONFLICT_OURS, CONFLICT_SECTION, CONFLICT_THEIRS, FORMAT_KEY,
    MERGE_CONFLICT, PROFILES, editable, put_value,
};
use crate::file::text::{FLOAT_64_BITS, write_list, write_separated};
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
    /// The conflict a table `[[merge_conflict]]`, or an inline table of
    /// `merge_conflict = [{ … }]`, keeps.
    pub(crate) fn of_table(table: &dyn TableLike) -> Self {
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

/// The entries and the tables of one version: the canonical text of each entry, nothing else.
#[derive(Default)]
struct Leaves {
    entries: BTreeMap<Place, String>,
    tables: BTreeSet<usize>,
}

/// Whether the item `name`, in the table at `path`, is a section of a file of settings: a key
/// of the root but the format (the conflicts are set aside before), a selector of
/// `[profiles]`, a profile. A section holds entries, written with a header or inline alike;
/// anything below is one entry, whole, whatever its form: its canonical text is the same (a
/// table with a header or inline, a list of tables `[[…]]` or of inline tables `[{…}]`).
fn is_section(path: &[String], name: &str) -> bool {
    match path {
        [] => name != FORMAT_KEY,
        [first] | [first, _] => first == PROFILES,
        _ => false,
    }
}

impl Leaves {
    /// The entries and the sections of `document`, the conflicts kept aside: a section written
    /// inline gives what it gives written with a header. By an explicit stack: a file never
    /// decides the depth of a call.
    fn of(document: &DocumentMut, sections: &mut Sections) -> Self {
        let mut leaves = Self::default();
        let mut stack: Vec<(Vec<String>, usize, &dyn TableLike)> =
            vec![(Vec::new(), sections.rank(&[]), document.as_table())];
        while let Some((path, rank, table)) = stack.pop() {
            for (name, item) in table.iter() {
                if (path.is_empty() && name == MERGE_CONFLICT) || item.is_none() {
                    continue;
                }
                match item.as_table_like() {
                    Some(inner) if is_section(&path, name) => {
                        let mut deeper = path.clone();
                        deeper.push(String::from(name));
                        let deeper_rank = sections.rank(&deeper);
                        leaves.tables.insert(deeper_rank);
                        stack.push((deeper, deeper_rank, inner));
                    }
                    _ => {
                        leaves
                            .entries
                            .insert((rank, String::from(name)), canonical_item(item));
                    }
                }
            }
        }
        leaves
    }

    /// The ranks of the sections under which something differs from `other`, at any depth: an
    /// entry, or a section present in one only. One pass over both versions, each mark carried
    /// up to the sections above.
    fn changed_under(&self, other: &Self, sections: &Sections) -> BTreeSet<usize> {
        let mut changed = BTreeSet::new();
        for (place, text) in &self.entries {
            if other.entries.get(place) != Some(text) {
                changed.insert(place.0);
            }
        }
        for place in other.entries.keys() {
            if !self.entries.contains_key(place) {
                changed.insert(place.0);
            }
        }
        changed.extend(self.tables.symmetric_difference(&other.tables));
        let mut above = BTreeSet::new();
        for rank in &changed {
            let path = sections.path(*rank);
            for length in 0..path.len() {
                if let Some(parent) = sections.ranks.get(&path[..length]) {
                    above.insert(*parent);
                }
            }
        }
        changed.extend(above);
        changed
    }
}

/// The canonical text of an item: a value, or a list of tables, written as a list of inline
/// tables would be.
fn canonical_item(item: &Item) -> String {
    let mut out = String::new();
    write_canonical_item(item, &mut out);
    out
}

/// Writes the canonical text of an item, into `out`: nested items write into the same text.
fn write_canonical_item(item: &Item, out: &mut String) {
    match item {
        Item::Value(value) => write_canonical(value, out),
        Item::ArrayOfTables(tables) => write_list(tables.iter(), write_canonical_table, out),
        Item::Table(table) => write_canonical_table(table, out),
        Item::None => {}
    }
}

/// Writes the canonical text of a table: its keys sorted, its values canonical.
fn write_canonical_table(table: &Table, out: &mut String) {
    write_sorted_fields(table.iter(), write_canonical_item, out);
}

/// Writes the fields of a table or of an inline table on one line, sorted by key, each value
/// by `write`: the one writing of a canonical table, for both kinds.
fn write_sorted_fields<'a, V: 'a>(
    fields: impl Iterator<Item = (&'a str, &'a V)>,
    write: impl Fn(&V, &mut String),
    out: &mut String,
) {
    let mut fields: Vec<(&str, &V)> = fields.collect();
    fields.sort_unstable_by(|a, b| a.0.cmp(b.0));
    out.push('{');
    write_separated(
        fields,
        |(key, value), out| {
            toml_string(key, out);
            out.push_str(" = ");
            write(value, out);
        },
        out,
    );
    out.push('}');
}

/// Writes the canonical text of `value`: strings escaped one way, numbers in their shortest
/// form (`0x10` is `16`, `inf` and `nan` written by hand), the keys of an inline table sorted.
fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::String(text) => toml_string(text.value(), out),
        Value::Integer(number) => {
            let _ = write!(out, "{}", number.value());
        }
        Value::Float(number) => toml_float(*number.value(), FLOAT_64_BITS, out),
        Value::Boolean(flag) => out.push_str(if *flag.value() { "true" } else { "false" }),
        Value::Datetime(date) => {
            let _ = write!(out, "{}", date.value());
        }
        Value::Array(array) => write_list(array.iter(), write_canonical, out),
        Value::InlineTable(inline) => write_sorted_fields(inline.iter(), write_canonical, out),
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

/// The item at `path`, `name` in `document`, through sections with a header or inline.
fn item_at<'d>(document: &'d DocumentMut, path: &[String], name: &str) -> Option<&'d Item> {
    let mut at: &dyn TableLike = document.as_table();
    for part in path {
        at = at.get(part)?.as_table_like()?;
    }
    at.get(name)
}

/// The section at `path` in `root`, with a header or inline, and whether it is inline. A
/// section missing is created when `pattern` is given, in the form `pattern` writes it, inline
/// under an inline section; the sections on the way implicit, as `pattern` has them. `None`
/// when an item on the way is no table.
fn section_at<'d>(
    root: &'d mut Table,
    path: &[String],
    pattern: Option<&DocumentMut>,
) -> Option<(&'d mut dyn TableLike, bool)> {
    let mut at: &mut dyn TableLike = root;
    let mut inline = false;
    for (rank, part) in path.iter().enumerate() {
        if !at.contains_key(part) {
            let written = item_at(pattern?, &path[..rank], part);
            let fresh = if inline || written.is_some_and(Item::is_inline_table) {
                Item::Value(Value::InlineTable(InlineTable::new()))
            } else {
                let mut fresh = Table::new();
                fresh.set_implicit(
                    written
                        .and_then(Item::as_table)
                        .map_or(rank + 1 < path.len(), Table::is_implicit),
                );
                Item::Table(fresh)
            };
            at.insert(part, fresh);
        }
        let item = at.get_mut(part)?;
        inline = item.is_inline_table();
        at = item.as_table_like_mut()?;
    }
    Some((at, inline))
}

/// Puts their `item` under `name` in our section `table`, `inline` or not; whether its form
/// holds it. An inline section holds values: a table with a header goes in inline, nothing
/// lost; a list of tables stays one (`001-socle-du-moteur-et-reglages/189-reglages-decision-014-validation.md`, point 1), so it does not go in.
fn put_item(table: &mut dyn TableLike, inline: bool, name: &str, item: &Item) -> bool {
    match item {
        Item::Value(value) => put_value(table, name, value.clone()),
        Item::Table(inner) if inline => put_value(
            table,
            name,
            Value::InlineTable(inner.clone().into_inline_table()),
        ),
        _ if inline => return false,
        other => {
            table.insert(name, other.clone());
        }
    }
    true
}

/// Whether `side` removed the section `path`, or a section above it, that `base` holds.
fn removed_by(side: &Leaves, base: &Leaves, sections: &Sections, path: &[String]) -> bool {
    (1..=path.len()).any(|length| {
        sections
            .ranks
            .get(&path[..length])
            .is_some_and(|rank| base.tables.contains(rank) && !side.tables.contains(rank))
    })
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
        // Changed on their side only: theirs passes, as they wrote it, but into a section we
        // removed (`001-socle-du-moteur-et-reglages/190-reglages-decision-015-validation.md`, point 11). What our section cannot hold, by its form, is a
        // conflict below: ours stays, theirs is kept there.
        if o == b && !removed_by(&our_leaves, &base_leaves, &sections, section) {
            let passed = match item_at(&theirs_document, section, name) {
                Some(item) => section_at(merged.as_table_mut(), section, Some(&theirs_document))
                    .is_some_and(|(table, inline)| put_item(table, inline, name, item)),
                None => {
                    if let Some((table, _)) = section_at(merged.as_table_mut(), section, None) {
                        table.remove(name);
                    }
                    true
                }
            };
            if passed {
                continue;
            }
        }
        conflicts.push(MergeConflict {
            section: section.join(".").into_boxed_str(),
            name: Box::from(name.as_str()),
            base: b.map(Box::from),
            ours: o.map(Box::from),
            theirs: t.map(Box::from),
        });
    }
    // A section they added, empty, comes too, but under a section we removed.
    for rank in &their_leaves.tables {
        if !base_leaves.tables.contains(rank)
            && !our_leaves.tables.contains(rank)
            && !removed_by(&our_leaves, &base_leaves, &sections, sections.path(*rank))
        {
            section_at(
                merged.as_table_mut(),
                sections.path(*rank),
                Some(&theirs_document),
            );
        }
    }
    // A section they removed goes when nothing under it changed on our side: neither an
    // entry nor a section of it, at any depth. The shallowest first: what is under goes with
    // it. Only what is still a section goes. What changed on our side is looked for only when
    // they removed a section.
    let mut gone: Vec<usize> = base_leaves
        .tables
        .iter()
        .filter(|rank| !their_leaves.tables.contains(rank) && our_leaves.tables.contains(rank))
        .copied()
        .collect();
    if !gone.is_empty() {
        let changed = base_leaves.changed_under(&our_leaves, &sections);
        gone.retain(|rank| !changed.contains(rank));
    }
    let mut gone: Vec<&[String]> = gone.into_iter().map(|rank| sections.path(rank)).collect();
    gone.sort_by_key(|path| path.len());
    let mut removed: Vec<&[String]> = Vec::new();
    for path in gone {
        if removed.iter().any(|above| path.starts_with(above)) {
            continue;
        }
        if let Some((last, parent)) = path.split_last()
            && let Some((table, _)) = section_at(merged.as_table_mut(), parent, None)
            && table.get(last).is_some_and(Item::is_table_like)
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

/// The conflicts a merge kept in `document`: written as tables `[[merge_conflict]]`, or by hand
/// as an inline array of inline tables.
pub(crate) fn conflicts_of(document: &DocumentMut) -> Vec<MergeConflict> {
    match document.get(MERGE_CONFLICT) {
        Some(Item::ArrayOfTables(tables)) => tables
            .iter()
            .map(|table| MergeConflict::of_table(table))
            .collect(),
        Some(Item::Value(Value::Array(items))) => items
            .iter()
            .filter_map(Value::as_inline_table)
            .map(|table| MergeConflict::of_table(table))
            .collect(),
        _ => Vec::new(),
    }
}

/// The conflicts of the file: ours, but those they settled (in the common version, gone
/// from theirs); theirs that the common version does not hold, on an entry no conflict kept
/// is about; then the new ones, each in place of a conflict kept on the same entry. Compared
/// by their fields: the same conflict written another way is one conflict.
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
    // Theirs, unless a conflict kept is about the same entry: one per entry, ours first.
    for conflict in &theirs {
        if !base.contains(conflict) && !kept.iter().any(|held| held.same_place(conflict)) {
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
    // A conflict kept as it was keeps its table, comments included; a new one is written.
    let written: Vec<Table> = match merged.get(MERGE_CONFLICT) {
        Some(Item::ArrayOfTables(tables)) => tables.iter().cloned().collect(),
        _ => Vec::new(),
    };
    let mut tables = ArrayOfTables::new();
    for conflict in &kept {
        let held = ours
            .iter()
            .position(|other| other == conflict)
            .and_then(|at| written.get(at));
        tables.push(held.cloned().unwrap_or_else(|| conflict.to_table()));
    }
    merged.insert(MERGE_CONFLICT, Item::ArrayOfTables(tables));
}
