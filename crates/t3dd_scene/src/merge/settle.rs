//! The settling of a conflict a document keeps: what a person, or an agent, picks for it is put
//! where the conflict lies, and the conflict leaves the document.

use t3dd_base::StableId;

use crate::diff::tree::is_merge_conflict;
use crate::format::syntax::copy::{
    ElementComments, copy_comments, copy_entry, copy_object, copy_table, entry_comments,
};
use crate::format::syntax::tree::{Entry, ObjectNode, SourceTree, Table, TableKind};
use crate::format::syntax::value::{NONE, to_u32};
use crate::format::syntax::{SyntaxReader, write_source_tree};
use crate::merge::conflict::{
    ConflictKind, FILE_COMPONENT, FILE_END, FILE_SCHEMA, INCLUDE_COMPONENT, MergeConflict,
    VARIANT_COMPONENT,
};
use crate::merge::naming::{Named, name_of, variant_name};

/// What the settling of a conflict made of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Settled {
    /// The value picked is in the result, and the conflict is not.
    Done,
    /// The document keeps no conflict at this place.
    NotFound,
    /// The value picked cannot be put there: why.
    NotApplicable(&'static str),
}

/// Why a value is refused: it is not what the place holds.
const NOT_A_VALUE: &str = "the value is not one TOML value";

/// Why a text is refused: it is not the table, or the object, of the place.
const NOT_THE_TABLE: &str = "the value is not the whole of what the conflict names, as the \
                             document writes it";

/// Why a comment is refused.
const NOT_A_COMMENT: &str = "the value is not made of comments, each after a `#`";

/// Settles the conflict of `tree` that lies at the place of `conflict`: `value` is put there
/// (`None` takes away what is there), in the text a conflict holds of each side, and the
/// conflict is taken out. The result is in `out`, which holds nothing of use otherwise.
pub fn settle_conflict(
    tree: &SourceTree,
    conflict: &MergeConflict,
    value: Option<&str>,
    out: &mut SourceTree,
) -> Settled {
    let of_this = |table: &Table| {
        MergeConflict::of_table(tree, table).is_some_and(|kept| kept.same_place(conflict))
    };
    if !tree.trailer_tables().iter().any(of_this) {
        return Settled::NotFound;
    }
    let change = match Change::of(tree, conflict, value) {
        Ok(change) => change,
        Err(why) => return Settled::NotApplicable(why),
    };
    let mut settling = Settling {
        tree,
        conflict,
        change,
        placed: false,
    };
    match settling.write(out) {
        Ok(()) => Settled::Done,
        Err(why) => Settled::NotApplicable(why),
    }
}

/// What a settling changes, read from the value picked.
enum Change {
    /// The document holds the value already.
    Nothing,
    /// The value of an entry; `None`, the entry goes. The tree holds it as its last entry.
    Entry(Option<SourceTree>),
    /// The tables, or the objects, of the place; `None`, they go.
    Whole(Option<SourceTree>),
    /// The comments of an element: those before it, the one that ends its line.
    Comments(Vec<String>, Option<String>),
    /// The order of the inclusions or of the variants: the text of the list of their names.
    Order(String),
    /// The schema directive.
    Schema(Option<String>),
}

impl Change {
    fn of(
        tree: &SourceTree,
        conflict: &MergeConflict,
        value: Option<&str>,
    ) -> Result<Self, &'static str> {
        let held = [&conflict.base, &conflict.ours, &conflict.theirs];
        let whole = held
            .into_iter()
            .flatten()
            .any(|text| text.starts_with('[') || text.contains("\n["));
        let component = conflict.component.as_deref();
        match conflict.kind {
            ConflictKind::Comment
                if component == Some(FILE_COMPONENT)
                    && conflict.field.as_deref() == Some(FILE_SCHEMA) =>
            {
                match value {
                    Some(text) if text.contains(['\n', '\r']) => Err(NOT_A_VALUE),
                    _ => Ok(Self::Schema(value.map(str::to_owned))),
                }
            }
            // The comments of one leaf: the whole table is its text.
            ConflictKind::Comment if !whole => Self::comments(value.unwrap_or_default()),
            ConflictKind::LayoutChanged if value == conflict.ours.as_deref() => Ok(Self::Nothing),
            ConflictKind::LayoutChanged => Err(
                "the files of the document follow its layout: merge the whole documents \
                     again, by scene.merge",
            ),
            ConflictKind::Key
                if conflict.field.is_none()
                    && conflict.target.is_none()
                    && matches!(component, Some(INCLUDE_COMPONENT | VARIANT_COMPONENT)) =>
            {
                value.map_or(Err(NOT_A_VALUE), |value| Ok(Self::Order(value.to_owned())))
            }
            ConflictKind::Field | ConflictKind::Key | ConflictKind::Meta
                if conflict.field.is_some() =>
            {
                value
                    .map(|value| entry_of(conflict.field.as_deref().unwrap_or_default(), value))
                    .transpose()
                    .map(Self::Entry)
            }
            _ => value
                .map(|value| whole_of(tree, conflict, value))
                .transpose()
                .map(Self::Whole),
        }
    }

    /// The comments of the text a conflict of comments holds: the lines ended stand before the
    /// element, a last one not ended stands at the end of its line.
    fn comments(text: &str) -> Result<Self, &'static str> {
        let (mut leading, mut trailing) = (Vec::new(), None);
        for line in text.split_inclusive('\n') {
            let comment = line.trim_end();
            // A character TOML refuses in a comment would make the whole document unreadable.
            if !comment.starts_with('#') || comment.chars().any(|c| c.is_control() && c != '\t') {
                return Err(NOT_A_COMMENT);
            }
            if line.ends_with('\n') {
                leading.push(comment.to_owned());
            } else {
                trailing = Some(comment.to_owned());
            }
        }
        Ok(Self::Comments(leading, trailing))
    }
}

/// The identity the fragments read alone are put under.
const FRAGMENT_OBJECT: StableId = StableId::from_parts(1, 1);

/// Reads `value` as the one value of the key `key`: the last entry of the tree.
fn entry_of(key: &str, value: &str) -> Result<SourceTree, &'static str> {
    let mut text = format!("[[object]]\nid = \"{FRAGMENT_OBJECT}\"\n\n[object.meta]\n");
    crate::format::syntax::scalars::write_key(key, &mut text);
    text.push_str(" = ");
    text.push_str(value);
    text.push('\n');
    let mut tree = SourceTree::new();
    SyntaxReader::new()
        .read_shard(&text, &mut tree)
        .map_err(|_| NOT_A_VALUE)?;
    // The keys of the object, the table of the metadata and its one entry, nothing slipped in.
    let alone = tree.objects.len() == 1
        && tree.tables.len() == 2
        && tree.entries.len() == 2
        && tree.trailer_tables().is_empty();
    alone.then_some(tree).ok_or(NOT_A_VALUE)
}

/// Reads `value` as the tables, or the objects, that `conflict` names.
fn whole_of(
    tree: &SourceTree,
    conflict: &MergeConflict,
    value: &str,
) -> Result<SourceTree, &'static str> {
    let mut read = SourceTree::new();
    let variant = variant_of(tree, conflict);
    let text = match conflict.object {
        // The object whole.
        Some(_) if names_object(conflict) => value.to_owned(),
        Some(_) => format!("[[object]]\nid = \"{FRAGMENT_OBJECT}\"\n\n{value}\n"),
        None => {
            let mut text = "format = \"t3dd.scene.v1\"\n\n".to_owned();
            if let Some(variant) = variant {
                let mut name = SourceTree::new();
                name.begin_head();
                name.begin_table(TableKind::Variant, "", 0);
                name.push_text(crate::diff::tree::VARIANT_NAME, variant);
                write_source_tree(&name, &mut text);
                text.push('\n');
            }
            text.push_str(value);
            text.push('\n');
            text
        }
    };
    if conflict.object.is_some() {
        SyntaxReader::new().read_shard(&text, &mut read)
    } else {
        crate::format::syntax::read_source_tree(&text, &mut read)
    }
    .map_err(|_| NOT_THE_TABLE)?;
    let named = place_of(conflict);
    let right = if names_object(conflict) {
        !read.objects.is_empty()
            && read
                .objects
                .iter()
                .all(|object| Some(object.id) == conflict.object)
    } else {
        let tables = fragment_tables(&read, conflict.object.is_some(), variant.is_some());
        !tables.is_empty()
            && units(&read, tables).all(|(table, name, _)| {
                name == named
                    || matches!(table.kind(), TableKind::Curve)
                    || (named.component.as_deref() == Some(VARIANT_COMPONENT)
                        && table.kind() == TableKind::VariantOverride)
            })
    };
    (right && read.trailer_tables().is_empty())
        .then_some(read)
        .ok_or(NOT_THE_TABLE)
}

/// Whether `conflict` names an object whole.
fn names_object(conflict: &MergeConflict) -> bool {
    conflict.object.is_some() && conflict.component.is_none() && conflict.field.is_none()
}

/// The names `conflict` gives its place.
fn place_of(conflict: &MergeConflict) -> Named {
    Named {
        component: conflict.component.clone(),
        field: conflict.field.clone(),
        target: conflict.target.clone(),
    }
}

/// The variant of `tree` whose override `conflict` names.
fn variant_of<'t>(tree: &'t SourceTree, conflict: &MergeConflict) -> Option<&'t str> {
    if conflict.object.is_some() || conflict.component.as_deref() == Some(VARIANT_COMPONENT) {
        return None;
    }
    let target = conflict.target.as_deref()?;
    tree.head_tables()
        .iter()
        .filter(|table| table.kind() == TableKind::Variant)
        .map(|table| variant_name(tree, table))
        .find(|name| {
            target
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with(crate::merge::conflict::VARIANT_SEPARATOR))
        })
}

/// The tables of a fragment: those of its object, or of its header, without what only carries
/// them.
fn fragment_tables(read: &SourceTree, in_object: bool, in_variant: bool) -> &[Table] {
    let tables = if in_object {
        read.objects
            .first()
            .map_or(&[][..], |object| read.tables(object))
    } else {
        read.head_tables()
    };
    tables
        .get(1 + usize::from(in_variant)..)
        .unwrap_or_default()
}

/// The tables `tables` of `tree`, each with what a conflict names of it and whether it goes
/// with the table before it.
fn units<'t>(
    tree: &'t SourceTree,
    tables: &'t [Table],
) -> impl Iterator<Item = (&'t Table, Named, bool)> {
    let mut variant = "";
    tables.iter().map(move |table| {
        if table.kind() == TableKind::Variant {
            variant = variant_name(tree, table);
        }
        let follows = matches!(table.kind(), TableKind::Curve | TableKind::VariantOverride);
        (table, name_of(tree, table, variant), follows)
    })
}

/// A settling being written.
struct Settling<'t> {
    tree: &'t SourceTree,
    conflict: &'t MergeConflict,
    change: Change,
    /// Whether the change is in the result.
    placed: bool,
}

impl Settling<'_> {
    fn write(&mut self, out: &mut SourceTree) -> Result<(), &'static str> {
        let tree = self.tree;
        out.clear();
        out.set_schema(match &self.change {
            Change::Schema(schema) => schema.as_deref(),
            _ => tree.schema(),
        });
        if let Some(format) = tree.format() {
            out.set_format(format);
        }
        self.tables(None, tree.head_tables(), out);
        out.end_head();
        self.objects(out)?;
        self.end(out);
        let kept = matches!(
            self.change,
            Change::Nothing | Change::Schema(_) | Change::Entry(None) | Change::Whole(None)
        );
        if kept || self.placed {
            Ok(())
        } else {
            Err("the document no longer holds what the conflict names")
        }
    }

    fn objects(&mut self, out: &mut SourceTree) -> Result<(), &'static str> {
        let tree = self.tree;
        let whole = names_object(self.conflict) && matches!(self.change, Change::Whole(_));
        for object in &tree.objects {
            if Some(object.id) != self.conflict.object {
                copy_object(tree, object, object.id, &[], out);
            } else if !whole {
                self.object(object, out);
            }
        }
        if let (true, Some(id), Change::Whole(value)) = (whole, self.conflict.object, &self.change)
        {
            match value {
                Some(value) => {
                    for object in &value.objects {
                        copy_object(value, object, id, &[], out);
                    }
                    self.placed = true;
                }
                None if tree.objects.iter().any(|object| object.parent == Some(id)) => {
                    return Err("objects lie under this one: move or remove them first");
                }
                None => {}
            }
        }
        if climbs_to_itself(out, self.conflict.object) {
            return Err("the object would lie under itself: move the other object first");
        }
        Ok(())
    }

    /// Writes the object the conflict lies in.
    fn object(&mut self, object: &ObjectNode, out: &mut SourceTree) {
        let tree = self.tree;
        out.begin_object(object.id);
        self.tables(Some(object.id), tree.tables(object), out);
        if let Some(document) = object.instance_of() {
            out.set_instance(document, tree.instance_path(object));
        }
        out.end_object();
    }

    /// Writes the tables of a place, the change put in it when it is the place of the conflict.
    fn tables(&mut self, object: Option<StableId>, tables: &[Table], out: &mut SourceTree) {
        let tree = self.tree;
        let here = object == self.conflict.object
            && self.conflict.component.as_deref() != Some(FILE_COMPONENT);
        let place = place_of(self.conflict);
        let in_table = Named {
            field: None,
            ..place.clone()
        };
        let ordered = self.ordered(tables);
        let tables = ordered.as_deref().unwrap_or(tables);
        let mut going = false;
        let variant = variant_of(tree, self.conflict);
        let mut in_variant = false;
        for (table, name, follows) in units(tree, tables) {
            let (whole, inside) = (here && name == place, here && name == in_table);
            if in_variant && table.kind() != TableKind::VariantOverride {
                // A new override of the variant comes after those it has.
                self.place_whole(object, out);
                in_variant = false;
            }
            in_variant |= table.kind() == TableKind::Variant
                && variant.is_some_and(|variant| variant_name(tree, table) == variant);
            going = match &self.change {
                Change::Whole(_)
                    if whole && !(follows && going && table.kind() == TableKind::Curve) =>
                {
                    self.place_whole(object, out);
                    true
                }
                _ => going && follows && name_follows(table, self.conflict),
            };
            if going {
                continue;
            }
            let first =
                (table.kind() == TableKind::ObjectKeys).then(|| out.tables.len().saturating_sub(1));
            if first.is_none() {
                out.begin_table(table.kind(), tree.name(table), table.version());
            }
            let comments = match &self.change {
                Change::Comments(leading, trailing) if whole && self.conflict.field.is_none() => {
                    self.placed = true;
                    stored_comments(leading, trailing.as_deref(), out)
                }
                _ => (
                    copy_comments(tree, table.leading, out),
                    crate::format::syntax::copy::copy_comment(tree, table.trailing, out),
                ),
            };
            if let Some(last) = out.tables.last_mut() {
                (last.leading, last.trailing) = comments;
            }
            self.entries(table, inside, out);
        }
        if here {
            self.place_whole(object, out);
        }
    }

    /// Writes the entries of `table`; `inside`, the conflict names one of them.
    fn entries(&mut self, table: &Table, inside: bool, out: &mut SourceTree) {
        let tree = self.tree;
        let field = self.conflict.field.as_deref().filter(|_| inside);
        for entry in tree.entries(table) {
            let found = field == Some(tree.key(entry));
            let is_id = table.kind() == TableKind::ObjectKeys && tree.key(entry) == "id";
            match &self.change {
                Change::Entry(value) if found && !is_id => {
                    if let Some(value) = value {
                        put_value(value, out);
                        let comments = entry_comments(entry);
                        set_entry_comments(tree, comments, out);
                    }
                    self.placed = true;
                }
                Change::Comments(leading, trailing) if found => {
                    if !is_id {
                        copy_entry(tree, entry, out);
                    }
                    let comments = stored_comments(leading, trailing.as_deref(), out);
                    give_comments(comments, out);
                    self.placed = true;
                }
                _ if is_id => set_entry_comments(tree, entry_comments(entry), out),
                _ => copy_entry(tree, entry, out),
            }
        }
        if let Change::Entry(Some(value)) = &self.change
            && inside
            && !self.placed
            && field != Some("id")
        {
            put_value(value, out);
            self.placed = true;
        }
    }

    /// Puts the tables picked, once.
    fn place_whole(&mut self, object: Option<StableId>, out: &mut SourceTree) {
        let Change::Whole(Some(value)) = &self.change else {
            return;
        };
        if self.placed || names_object(self.conflict) {
            return;
        }
        self.placed = true;
        let in_variant = variant_of(self.tree, self.conflict).is_some();
        for table in fragment_tables(value, object.is_some(), in_variant) {
            copy_table(value, table, out);
        }
    }

    /// The tables of the header in the order picked, when that is what the conflict is about.
    fn ordered(&mut self, tables: &[Table]) -> Option<Vec<Table>> {
        let Change::Order(order) = &self.change else {
            return None;
        };
        let kind = if self.conflict.component.as_deref() == Some(INCLUDE_COMPONENT) {
            (TableKind::Include, crate::diff::tree::INCLUDE_DOCUMENT)
        } else {
            (TableKind::Variant, crate::diff::tree::VARIANT_NAME)
        };
        let mut at = usize::MAX;
        let mut ranked: Vec<(usize, Table)> = tables
            .iter()
            .map(|table| {
                if table.kind() == kind.0 {
                    let name = self.tree.entry(table, kind.1);
                    at = name
                        .and_then(|name| order.find(self.tree.value(name)))
                        .unwrap_or(usize::MAX);
                } else if table.kind() != TableKind::VariantOverride {
                    // Another kind: the canonical order of the header puts it back in its place.
                    return (0, *table);
                }
                (at, *table)
            })
            .collect();
        self.placed = true;
        ranked.sort_by_key(|(rank, _)| *rank);
        Some(ranked.into_iter().map(|(_, table)| table).collect())
    }

    /// Writes what ends the file: the other conflicts, and the comments after everything.
    fn end(&mut self, out: &mut SourceTree) {
        let tree = self.tree;
        out.begin_trailer();
        for table in tree.trailer_tables() {
            let settled = is_merge_conflict(tree, table)
                && MergeConflict::of_table(tree, table)
                    .is_some_and(|kept| kept.same_place(self.conflict));
            if !settled {
                copy_table(tree, table, out);
            }
        }
        let of_end = self.conflict.component.as_deref() == Some(FILE_COMPONENT)
            && self.conflict.field.as_deref() == Some(FILE_END);
        out.tail = match &self.change {
            Change::Comments(leading, trailing) if of_end => {
                self.placed = true;
                let lines: Vec<String> = leading.iter().chain(trailing).cloned().collect();
                stored_comments(&lines, None, out).0
            }
            _ => copy_comments(tree, tree.tail, out),
        };
    }
}

/// Whether `table`, which goes with the one before it, goes away with it: a curve with its
/// track, an override with its variant when the variant is what the conflict names.
fn name_follows(table: &Table, conflict: &MergeConflict) -> bool {
    table.kind() == TableKind::Curve || conflict.component.as_deref() == Some(VARIANT_COMPONENT)
}

/// Puts the last entry of `value` in the last table of `out`, without its comments.
fn put_value(value: &SourceTree, out: &mut SourceTree) {
    if let Some(entry) = value.entries.last() {
        let plain = Entry {
            leading: (0, 0),
            trailing: NONE,
            ..*entry
        };
        copy_entry(value, &plain, out);
    }
}

fn set_entry_comments(
    from: &SourceTree,
    (leading, trailing): ElementComments,
    out: &mut SourceTree,
) {
    let comments = (
        copy_comments(from, leading, out),
        crate::format::syntax::copy::copy_comment(from, trailing, out),
    );
    give_comments(comments, out);
}

/// Gives the last entry of `out` the comments `comments`, stored there.
fn give_comments((leading, trailing): ElementComments, out: &mut SourceTree) {
    if let Some(last) = out.entries.last_mut() {
        last.leading = leading;
        last.trailing = trailing;
    }
}

fn stored_comments(
    leading: &[String],
    trailing: Option<&str>,
    out: &mut SourceTree,
) -> ElementComments {
    let first = to_u32(out.comments.len());
    for line in leading {
        out.store_comment(line);
    }
    let end = to_u32(out.comments.len());
    let trailing = trailing.map_or(NONE, |line| out.store_comment(line));
    ((first, end), trailing)
}

/// Whether the object `object` of `tree` lies under itself.
fn climbs_to_itself(tree: &SourceTree, object: Option<StableId>) -> bool {
    let parent = |id: StableId| tree.object(id).and_then(|object| object.parent);
    let Some(object) = object else {
        return false;
    };
    let mut at = parent(object);
    for _ in 0..tree.objects.len() {
        match at {
            Some(above) if above == object => return true,
            Some(above) => at = parent(above),
            None => return false,
        }
    }
    false
}
