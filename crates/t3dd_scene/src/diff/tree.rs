//! The walk the comparison and the merge share (docs/design/scene.md §3.19): two or three
//! syntax trees aligned **by identity, table and key**, without world, reflection nor module.
//!
//! The walk pairs what the trees hold, leaf by leaf, and gives each pairing to a visitor:
//!
//! - **the objects**, by identity (an identity written twice in one file is paired by its
//!   rank among the objects of that identity): those of the first tree in its order, then
//!   those only the second holds, then those only the third holds;
//! - **the tables** of the header, of each object and of the end of the file, by what names
//!   them: a component by its stable type name (its version is a property of the pairing,
//!   not of its name), an override or a track by its target, component and field, an
//!   inclusion by its document, a variant by its name, a conflict of a merge by its kind,
//!   object, component and field, another table by its path; a table named twice by its rank
//!   among those of that name. A curve goes with its track, the overrides of a variant with
//!   their variant, and each comes right after it;
//! - **the entries** of each table, by key.
//!
//! Nothing is compared here: the visitor reads the texts, which the trees hold in canonical
//! form (two values are the same when their texts are). The buffers of a walk are kept from
//! one walk to the next: a warm walk allocates nothing.

use core::cmp::Ordering;

use t3dd_base::StableId;
use t3dd_collections::FastMap;

use crate::format::syntax::tree::{Entry, ObjectNode, SourceTree, Span32, Table, TableKind};
use crate::format::syntax::value::{NONE, to_u32};

/// Fixed (structure): the most trees one walk aligns: the two of a comparison, the three of a
/// merge (the base, ours, theirs).
pub const MAX_SIDES: usize = 3;

/// Fixed (structure): the trees a comparison aligns, the first and the second.
pub const COMPARED_SIDES: usize = 2;

/// Fixed (structure): the most texts that name a table: the path, kind, object, component and
/// field of a conflict of a merge.
pub const NAME_PARTS: usize = 5;

/// The path of the tables that keep the conflicts of a merge in a document.
pub const MERGE_CONFLICT_PATH: &str = "merge_conflict";

/// The key of an inclusion that names its document.
pub(crate) const INCLUDE_DOCUMENT: &str = "document";

/// The key of a variant that names it.
pub(crate) const VARIANT_NAME: &str = "name";

/// The key of an override, a track, a removed object that names the object aimed at.
pub(crate) const TARGET: &str = "target";

/// The key of an override or a track that names the component it changes.
pub(crate) const COMPONENT: &str = "component";

/// The key of an override or a track that names the field it changes.
pub(crate) const FIELD: &str = "field";

/// Fixed (format): the keys that name an override, a track, a removed object: the object aimed
/// at, the component, the field.
pub(crate) const ADDRESS_KEYS: [&str; 3] = [TARGET, COMPONENT, FIELD];

/// The key of a conflict of a merge that names its sort.
pub(crate) const CONFLICT_KIND: &str = "kind";

/// The key of a conflict of a merge that names its object.
pub(crate) const CONFLICT_OBJECT: &str = "object";

/// Fixed (format): the keys that name a conflict of a merge, after its path.
const CONFLICT_KEYS: [&str; 4] = [CONFLICT_KIND, CONFLICT_OBJECT, COMPONENT, FIELD];

/// Whether `table` of `tree` keeps a conflict of a merge: written as a list of tables or, by
/// hand, as one table.
pub(crate) fn is_merge_conflict(tree: &SourceTree, table: &Table) -> bool {
    matches!(table.kind, TableKind::Other { .. }) && tree.name(table) == MERGE_CONFLICT_PATH
}

/// Where a table lies in its file.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Place {
    /// The header, before the objects.
    Head,
    /// The object of this identity.
    Object(StableId),
    /// After the objects: the conflicts of a merge, the blocks kept outside any object.
    Trailer,
}

/// What names a table, the same in every tree that holds it.
#[derive(Clone, Copy, Debug)]
pub struct TableAddress<'t> {
    /// The kind of the table.
    pub kind: TableKind,
    /// Its rank among the tables of the same kind and names, in its place.
    pub occurrence: u32,
    /// For a curve, the rank of its track; for an override of a variant, the rank of its
    /// variant; 0 otherwise.
    pub owner: u32,
    names: [&'t str; NAME_PARTS],
}

impl<'t> TableAddress<'t> {
    /// The texts that name the table, as written (canonical values): the settings name; the
    /// stable type name of a component; the header line of a block kept; the document of an
    /// inclusion; the name of a variant; the target, component and field of an override, a
    /// track or its curve (an override of a variant: its variant first); the path of another
    /// table (a conflict of a merge: then its kind, object, component and field). An absent
    /// text is empty.
    pub fn names(&self) -> &[&'t str; NAME_PARTS] {
        &self.names
    }

    /// The text `part` of the names; empty past them.
    pub fn name(&self, part: usize) -> &'t str {
        self.names.get(part).copied().unwrap_or_default()
    }
}

/// An object, paired across the trees.
#[derive(Clone, Copy, Debug)]
pub struct ObjectSides {
    /// Its identity.
    pub id: StableId,
    /// Its rank among the objects of that identity in a file: 0 but for an identity written
    /// twice.
    pub occurrence: u32,
    /// The object in each tree that holds it, by the rank of the tree.
    pub nodes: [Option<ObjectNode>; MAX_SIDES],
}

/// A table, paired across the trees.
#[derive(Clone, Copy, Debug)]
pub struct TableSides<'t> {
    /// Where it lies.
    pub place: Place,
    /// What names it.
    pub address: TableAddress<'t>,
    /// The table in each tree that holds it, by the rank of the tree.
    pub tables: [Option<Table>; MAX_SIDES],
}

/// An entry of a table, paired across the trees.
#[derive(Clone, Copy, Debug)]
pub struct EntrySides<'t> {
    /// Its key.
    pub key: &'t str,
    /// The entry in each tree whose table holds it, by the rank of the tree.
    pub entries: [Option<Entry>; MAX_SIDES],
}

/// What a walk gives its pairings to. Each method receives the trees walked, by rank.
pub trait TreeVisitor<'t> {
    /// Once, first: what belongs to the whole file (the schema directive).
    fn file(&mut self, trees: &[&'t SourceTree]) {
        let _ = trees;
    }

    /// An object; whether to walk its tables.
    fn object(&mut self, trees: &[&'t SourceTree], object: &ObjectSides) -> bool;

    /// The end of the tables of an object walked.
    fn end_object(&mut self, trees: &[&'t SourceTree], object: &ObjectSides) {
        let _ = (trees, object);
    }

    /// A table; whether to walk its entries.
    fn table(&mut self, trees: &[&'t SourceTree], table: &TableSides<'t>) -> bool;

    /// An entry of the table walked last.
    fn entry(&mut self, trees: &[&'t SourceTree], table: &TableSides<'t>, entry: &EntrySides<'t>);

    /// Once, last: what ends the file (the comments after everything).
    fn finish(&mut self, trees: &[&'t SourceTree]) {
        let _ = trees;
    }
}

/// The group of a kind of table, in the order of the walk, close to the canonical order of
/// the writer (a table and its child together): the order of the variants is that order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Group {
    /// The header and the keys of an object.
    Head,
    /// The settings.
    Settings,
    /// The components.
    Component,
    /// The blocks kept.
    Kept,
    /// The inclusions.
    Include,
    /// The overrides of an object.
    ObjectOverride,
    /// The variants and their overrides: a variant owns its rank.
    Variant,
    /// The tracks and their curves: a track owns its rank.
    Track,
    /// The overrides of an instance.
    Override,
    /// The metadata.
    Meta,
    /// The objects removed.
    Removed,
    /// Another table.
    OtherTable,
    /// Another list of tables.
    OtherArray,
    /// The conflicts of a merge kept in the file.
    MergeConflict,
}

/// The group of a kind of table.
fn group_of(kind: TableKind, merge_conflict: bool) -> Group {
    match kind {
        TableKind::Head | TableKind::ObjectKeys => Group::Head,
        TableKind::Settings => Group::Settings,
        TableKind::Component => Group::Component,
        TableKind::Kept => Group::Kept,
        TableKind::Include => Group::Include,
        TableKind::ObjectOverride => Group::ObjectOverride,
        TableKind::Variant | TableKind::VariantOverride => Group::Variant,
        TableKind::Track | TableKind::Curve => Group::Track,
        TableKind::Override => Group::Override,
        TableKind::Meta => Group::Meta,
        TableKind::Removed => Group::Removed,
        TableKind::Other { .. } if merge_conflict => Group::MergeConflict,
        TableKind::Other { array: false } => Group::OtherTable,
        TableKind::Other { array: true } => Group::OtherArray,
    }
}

/// How many names come before the owner in the order: a variant and its overrides share the
/// name of the variant, a track and its curve their three names.
fn prefix_of(kind: TableKind) -> usize {
    match kind {
        TableKind::Variant | TableKind::VariantOverride => 1,
        TableKind::Track | TableKind::Curve => ADDRESS_KEYS.len(),
        _ => NAME_PARTS,
    }
}

/// Whether a table is the child of the table of its group before it.
fn is_child(kind: TableKind) -> bool {
    matches!(kind, TableKind::VariantOverride | TableKind::Curve)
}

/// A table of one tree, with what pairs it.
#[derive(Clone, Copy, Debug)]
struct Keyed {
    group: Group,
    /// 0 for a table, 1 for the child of its group (a curve, an override of a variant).
    sub: u8,
    prefix: u8,
    names: [Span32; NAME_PARTS],
    /// The rank of the owner: first its index in the slice, then its occurrence.
    owner: u32,
    occurrence: u32,
    /// Its index in the slice of the tables of its place.
    table: u32,
}

impl Keyed {
    /// The order of the walk, between a table of the tree of text `a` and one of `b`.
    fn compare(&self, a: &str, other: &Self, b: &str) -> Ordering {
        let prefix = usize::from(self.prefix);
        self.group
            .cmp(&other.group)
            .then_with(|| compare_names(&self.names, a, &other.names, b, 0..prefix))
            .then(self.owner.cmp(&other.owner))
            .then(self.sub.cmp(&other.sub))
            .then_with(|| compare_names(&self.names, a, &other.names, b, prefix..NAME_PARTS))
            .then(self.occurrence.cmp(&other.occurrence))
    }

    /// Whether two tables of one tree have the same kind and names, owner aside.
    fn same_names(&self, other: &Self, text: &str) -> bool {
        self.group == other.group
            && self.sub == other.sub
            && compare_names(&self.names, text, &other.names, text, 0..NAME_PARTS).is_eq()
    }
}

/// Compares the names `range` of two tables.
fn compare_names(
    a: &[Span32; NAME_PARTS],
    text_a: &str,
    b: &[Span32; NAME_PARTS],
    text_b: &str,
    range: core::ops::Range<usize>,
) -> Ordering {
    let left = a.get(range.clone()).unwrap_or_default();
    let right = b.get(range).unwrap_or_default();
    left.iter()
        .zip(right)
        .map(|(x, y)| x.of(text_a).cmp(y.of(text_b)))
        .find(|ordering| ordering.is_ne())
        .unwrap_or(Ordering::Equal)
}

/// An entry of one tree, with what pairs it.
#[derive(Clone, Copy, Debug)]
struct KeyedEntry {
    key: Span32,
    occurrence: u32,
    entry: u32,
}

/// What a walk knows of the objects of one tree written twice under one identity.
#[derive(Default)]
struct Twins {
    /// Whether the tree holds an identity twice.
    any: bool,
    /// The occurrence of each object, by rank (only when `any`).
    occurrence: Vec<u32>,
    /// The object of each occurrence past the first, by identity and occurrence.
    later: FastMap<(StableId, u32), u32>,
    /// The count met so far of each identity, while they are counted.
    counts: FastMap<StableId, u32>,
}

impl Twins {
    fn build(&mut self, tree: &SourceTree) {
        self.occurrence.clear();
        self.later.clear();
        self.counts.clear();
        self.any = tree.objects.len() > tree.index.len();
        if !self.any {
            return;
        }
        for (rank, object) in tree.objects.iter().enumerate() {
            let count = self.counts.entry(object.id).or_insert(0);
            let occurrence = *count;
            *count += 1;
            self.occurrence.push(occurrence);
            if occurrence > 0 {
                self.later.insert((object.id, occurrence), to_u32(rank));
            }
        }
    }

    /// The occurrence of the object at `rank`.
    fn occurrence_of(&self, rank: usize) -> u32 {
        if self.any {
            self.occurrence.get(rank).copied().unwrap_or(0)
        } else {
            0
        }
    }

    /// The rank of the object `id` of `occurrence` in `tree`.
    fn find(&self, tree: &SourceTree, id: StableId, occurrence: u32) -> Option<u32> {
        if occurrence == 0 {
            tree.index.get(&id).copied()
        } else {
            self.later.get(&(id, occurrence)).copied()
        }
    }
}

/// The buffers of one side of a walk.
#[derive(Default)]
struct Side {
    twins: Twins,
    tables: Vec<Keyed>,
    /// The occurrence of each table of the slice, while owners are resolved.
    occurrences: Vec<u32>,
    entries: Vec<KeyedEntry>,
}

/// The walk of two or three trees: its buffers kept from one walk to the next.
#[derive(Default)]
pub struct TreeWalk {
    sides: [Side; MAX_SIDES],
}

impl TreeWalk {
    /// A walk with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Walks two trees: the one before (`a`) and the one after (`b`) of a comparison.
    pub fn walk_two<'t>(
        &mut self,
        a: &'t SourceTree,
        b: &'t SourceTree,
        visitor: &mut dyn TreeVisitor<'t>,
    ) {
        self.walk(&[a, b], visitor);
    }

    /// Walks three trees: the base and the two sides of a merge.
    pub fn walk_three<'t>(
        &mut self,
        base: &'t SourceTree,
        ours: &'t SourceTree,
        theirs: &'t SourceTree,
        visitor: &mut dyn TreeVisitor<'t>,
    ) {
        self.walk(&[base, ours, theirs], visitor);
    }

    /// Walks `trees`, at most `MAX_SIDES` of them (the public walks give two or three).
    fn walk<'t>(&mut self, trees: &[&'t SourceTree], visitor: &mut dyn TreeVisitor<'t>) {
        let trees = trees.get(..trees.len().min(MAX_SIDES)).unwrap_or_default();
        visitor.file(trees);
        self.place(trees, Place::Head, visitor, |_, tree| tree.head_tables());
        self.objects(trees, visitor);
        self.place(trees, Place::Trailer, visitor, |_, tree| {
            tree.trailer_tables()
        });
        visitor.finish(trees);
    }

    /// Walks the objects of `trees`, paired by identity and occurrence.
    fn objects<'t>(&mut self, trees: &[&'t SourceTree], visitor: &mut dyn TreeVisitor<'t>) {
        for (side, tree) in self.sides.iter_mut().zip(trees) {
            side.twins.build(tree);
        }
        for (rank, tree) in trees.iter().enumerate() {
            for (at, object) in tree.objects.iter().enumerate() {
                let occurrence = self.side(rank).twins.occurrence_of(at);
                let id = object.id;
                // Walked from the first tree that holds it.
                let earlier = trees.iter().take(rank).enumerate().any(|(before, other)| {
                    self.side(before)
                        .twins
                        .find(other, id, occurrence)
                        .is_some()
                });
                if earlier {
                    continue;
                }
                let mut sides = ObjectSides {
                    id,
                    occurrence,
                    nodes: [None; MAX_SIDES],
                };
                for (later, other) in trees.iter().enumerate().skip(rank) {
                    let found = self.side(later).twins.find(other, id, occurrence);
                    if let Some(node) = sides.nodes.get_mut(later) {
                        *node = found.and_then(|at| other.objects.get(at as usize)).copied();
                    }
                }
                if visitor.object(trees, &sides) {
                    let nodes = sides.nodes;
                    self.place(trees, Place::Object(id), visitor, |rank, tree| {
                        nodes
                            .get(rank)
                            .copied()
                            .flatten()
                            .map_or(&[][..], |node| tree.table_range(node.tables))
                    });
                    visitor.end_object(trees, &sides);
                }
            }
        }
    }

    fn side(&self, rank: usize) -> &Side {
        // `MAX_SIDES` sides, and never more trees.
        self.sides.get(rank).unwrap_or(&self.sides[0])
    }

    /// Walks the tables of one place, `tables_of` giving them in each tree.
    fn place<'t>(
        &mut self,
        trees: &[&'t SourceTree],
        place: Place,
        visitor: &mut dyn TreeVisitor<'t>,
        tables_of: impl Fn(usize, &'t SourceTree) -> &'t [Table],
    ) {
        for (rank, (side, tree)) in self.sides.iter_mut().zip(trees).enumerate() {
            side.key_tables(tree, tables_of(rank, tree));
        }
        let mut cursors = [0_usize; MAX_SIDES];
        loop {
            // The least table under the cursors, and the trees that hold it.
            let mut least: Option<(usize, Keyed)> = None;
            for (rank, (tree, &cursor)) in trees.iter().zip(&cursors).enumerate() {
                let Some(keyed) = self.table_at(rank, cursor) else {
                    continue;
                };
                let lower = least.is_none_or(|(at, low)| {
                    keyed
                        .compare(&tree.text, &low, trees_text(trees, at))
                        .is_lt()
                });
                if lower {
                    least = Some((rank, keyed));
                }
            }
            let Some((first, low)) = least else {
                break;
            };
            let first_tree = trees.get(first).copied();
            let mut sides = TableSides {
                place,
                address: TableAddress {
                    kind: TableKind::Head,
                    occurrence: low.occurrence,
                    owner: low.owner,
                    names: [""; NAME_PARTS],
                },
                tables: [None; MAX_SIDES],
            };
            for (rank, (tree, cursor)) in trees.iter().zip(&mut cursors).enumerate() {
                let Some(keyed) = self.table_at(rank, *cursor) else {
                    continue;
                };
                if keyed
                    .compare(&tree.text, &low, trees_text(trees, first))
                    .is_eq()
                {
                    let table = tables_of(rank, tree).get(keyed.table as usize).copied();
                    if let Some(slot) = sides.tables.get_mut(rank) {
                        *slot = table;
                    }
                    *cursor += 1;
                }
            }
            if let (Some(tree), Some(table)) =
                (first_tree, sides.tables.get(first).copied().flatten())
            {
                sides.address.kind = table.kind;
                for (name, span) in sides.address.names.iter_mut().zip(&low.names) {
                    *name = span.of(&tree.text);
                }
            }
            if visitor.table(trees, &sides) {
                self.entries(trees, &sides, visitor);
            }
        }
    }

    /// The keyed table `at` of the side `rank`.
    fn table_at(&self, rank: usize, at: usize) -> Option<Keyed> {
        self.sides.get(rank)?.tables.get(at).copied()
    }

    /// Walks the entries of the tables `sides`, paired by key.
    fn entries<'t>(
        &mut self,
        trees: &[&'t SourceTree],
        table: &TableSides<'t>,
        visitor: &mut dyn TreeVisitor<'t>,
    ) {
        for ((side, tree), found) in self.sides.iter_mut().zip(trees).zip(&table.tables) {
            side.key_entries(tree, found.as_ref());
        }
        let mut cursors = [0_usize; MAX_SIDES];
        loop {
            let mut least: Option<(usize, KeyedEntry)> = None;
            for (rank, (tree, &cursor)) in trees.iter().zip(&cursors).enumerate() {
                let Some(keyed) = self.entry_at(rank, cursor) else {
                    continue;
                };
                let lower = least.is_none_or(|(at, low)| {
                    compare_entries(&keyed, &tree.text, &low, trees_text(trees, at)).is_lt()
                });
                if lower {
                    least = Some((rank, keyed));
                }
            }
            let Some((first, low)) = least else {
                break;
            };
            let first_text = trees_text(trees, first);
            let mut sides = EntrySides {
                key: low.key.of(first_text),
                entries: [None; MAX_SIDES],
            };
            for (rank, (tree, cursor)) in trees.iter().zip(&mut cursors).enumerate() {
                let Some(keyed) = self.entry_at(rank, *cursor) else {
                    continue;
                };
                if compare_entries(&keyed, &tree.text, &low, first_text).is_eq() {
                    if let Some(slot) = sides.entries.get_mut(rank) {
                        *slot = tree.entries.get(keyed.entry as usize).copied();
                    }
                    *cursor += 1;
                }
            }
            visitor.entry(trees, table, &sides);
        }
    }

    /// The keyed entry `at` of the side `rank`.
    fn entry_at(&self, rank: usize, at: usize) -> Option<KeyedEntry> {
        self.sides.get(rank)?.entries.get(at).copied()
    }
}

/// The text of the tree `rank`; empty past them.
fn trees_text<'t>(trees: &[&'t SourceTree], rank: usize) -> &'t str {
    trees.get(rank).map_or("", |tree| tree.text.as_str())
}

/// The order of two entries: by key, then by rank among the entries of that key.
fn compare_entries(a: &KeyedEntry, text_a: &str, b: &KeyedEntry, text_b: &str) -> Ordering {
    a.key
        .of(text_a)
        .cmp(b.key.of(text_b))
        .then(a.occurrence.cmp(&b.occurrence))
}

impl Side {
    /// Keys the tables of one place of `tree`, sorted in the order of the walk.
    fn key_tables(&mut self, tree: &SourceTree, tables: &[Table]) {
        self.tables.clear();
        // The last track and variant met: what a curve and an override of a variant follow.
        let mut owner_of_curve = NONE;
        let mut owner_of_override = NONE;
        for (index, table) in tables.iter().enumerate() {
            let at = to_u32(index);
            let merge_conflict = is_merge_conflict(tree, table);
            let mut keyed = Keyed {
                group: group_of(table.kind, merge_conflict),
                sub: u8::from(is_child(table.kind)),
                prefix: u8::try_from(prefix_of(table.kind)).unwrap_or(u8::MAX),
                names: [Span32::EMPTY; NAME_PARTS],
                owner: NONE,
                occurrence: 0,
                table: at,
            };
            match table.kind {
                TableKind::Settings | TableKind::Component => keyed.names[0] = table.name,
                TableKind::Kept => keyed.names[0] = kept_header(tree, table.name),
                TableKind::Include => keyed.names[0] = value_of(tree, table, INCLUDE_DOCUMENT),
                TableKind::Variant => {
                    keyed.names[0] = value_of(tree, table, VARIANT_NAME);
                    owner_of_override = at;
                }
                TableKind::VariantOverride => {
                    if let Some(variant) = self.tables.get(owner_of_override as usize) {
                        keyed.names[0] = variant.names[0];
                    }
                    for (name, key) in keyed.names.iter_mut().skip(1).zip(ADDRESS_KEYS) {
                        *name = value_of(tree, table, key);
                    }
                    keyed.owner = owner_of_override;
                }
                TableKind::Track => {
                    address_names(tree, table, &mut keyed.names);
                    owner_of_curve = at;
                }
                TableKind::Curve => {
                    if let Some(track) = self.tables.get(owner_of_curve as usize) {
                        keyed.names = track.names;
                    }
                    keyed.owner = owner_of_curve;
                }
                TableKind::Override | TableKind::ObjectOverride | TableKind::Removed => {
                    address_names(tree, table, &mut keyed.names);
                }
                TableKind::Other { .. } => {
                    keyed.names[0] = table.name;
                    if merge_conflict {
                        for (name, key) in keyed.names.iter_mut().skip(1).zip(CONFLICT_KEYS) {
                            *name = value_of(tree, table, key);
                        }
                    }
                }
                TableKind::Head | TableKind::ObjectKeys | TableKind::Meta => {}
            }
            self.tables.push(keyed);
        }
        let text = tree.text.as_str();
        // The rank of each table among those of its kind and names, in the order of the file.
        self.tables.sort_unstable_by(|a, b| {
            (a.group, a.sub)
                .cmp(&(b.group, b.sub))
                .then_with(|| compare_names(&a.names, text, &b.names, text, 0..NAME_PARTS))
                .then(a.table.cmp(&b.table))
        });
        self.number(text);
        if !self.tables.iter().any(|keyed| keyed.sub != 0) {
            // Without a child, the rank of a track or a variant is its owner, and the order
            // by kind and names is already the order of the walk.
            for keyed in &mut self.tables {
                keyed.owner = if matches!(keyed.group, Group::Variant | Group::Track) {
                    keyed.occurrence
                } else {
                    0
                };
            }
            return;
        }
        // A track and a variant own their rank; a child takes the rank of its owner.
        self.occurrences.clear();
        self.occurrences.resize(self.tables.len(), 0);
        for keyed in &self.tables {
            if let Some(slot) = self.occurrences.get_mut(keyed.table as usize) {
                *slot = keyed.occurrence;
            }
        }
        for keyed in &mut self.tables {
            keyed.owner = match keyed.sub {
                0 if matches!(keyed.group, Group::Variant | Group::Track) => keyed.occurrence,
                0 => 0,
                _ => self
                    .occurrences
                    .get(keyed.owner as usize)
                    .copied()
                    .unwrap_or(NONE),
            };
        }
        // The children numbered again under their owner, then all in the order of the walk.
        self.tables
            .sort_unstable_by(|a, b| a.compare(text, b, text).then(a.table.cmp(&b.table)));
        self.number_children(text);
        self.tables
            .sort_unstable_by(|a, b| a.compare(text, b, text));
    }

    /// Numbers the tables sorted by kind and names: their rank among those alike.
    fn number(&mut self, text: &str) {
        let mut previous: Option<Keyed> = None;
        for keyed in &mut self.tables {
            keyed.occurrence = match previous {
                Some(before) if before.same_names(keyed, text) => before.occurrence + 1,
                _ => 0,
            };
            previous = Some(*keyed);
        }
    }

    /// Numbers the children sorted under their owner: their rank among those alike there.
    fn number_children(&mut self, text: &str) {
        let mut previous: Option<Keyed> = None;
        for keyed in &mut self.tables {
            if keyed.sub == 0 {
                previous = None;
                continue;
            }
            keyed.occurrence = match previous {
                Some(before) if before.owner == keyed.owner && before.same_names(keyed, text) => {
                    before.occurrence + 1
                }
                _ => 0,
            };
            previous = Some(*keyed);
        }
    }

    /// Keys the entries of `table` of `tree`, sorted by key.
    fn key_entries(&mut self, tree: &SourceTree, table: Option<&Table>) {
        self.entries.clear();
        let Some(table) = table else {
            return;
        };
        for index in table.entries.0..table.entries.1 {
            if let Some(entry) = tree.entries.get(index as usize) {
                self.entries.push(KeyedEntry {
                    key: entry.key,
                    occurrence: 0,
                    entry: index,
                });
            }
        }
        let text = tree.text.as_str();
        self.entries.sort_unstable_by(|a, b| {
            a.key
                .of(text)
                .cmp(b.key.of(text))
                .then(a.entry.cmp(&b.entry))
        });
        let mut previous: Option<KeyedEntry> = None;
        for keyed in &mut self.entries {
            keyed.occurrence = match previous {
                Some(before) if before.key.of(text) == keyed.key.of(text) => before.occurrence + 1,
                _ => 0,
            };
            previous = Some(*keyed);
        }
    }
}

/// The value of the entry `key` of `table`, as written; empty when it has none.
fn value_of(tree: &SourceTree, table: &Table, key: &str) -> Span32 {
    tree.entry(table, key)
        .map_or(Span32::EMPTY, |entry| entry.value)
}

/// The target, component and field of `table` into the first names.
fn address_names(tree: &SourceTree, table: &Table, names: &mut [Span32; NAME_PARTS]) {
    for (name, key) in names.iter_mut().zip(ADDRESS_KEYS) {
        *name = value_of(tree, table, key);
    }
}

/// The header line of a block kept (`[object."audio.source@2"]`), the first line of its text
/// that opens a table; the whole text when none does.
fn kept_header(tree: &SourceTree, text: Span32) -> Span32 {
    let body = text.of(&tree.text);
    let mut at = 0_usize;
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            let start = at + (line.len() - trimmed.len());
            let end = at + line.trim_end().len();
            return Span32 {
                start: text.start + to_u32(start),
                end: text.start + to_u32(end),
            };
        }
        at += line.len();
    }
    text
}
