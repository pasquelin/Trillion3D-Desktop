//! The three-way merge of syntax trees, leaf by leaf (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.19).
//!
//! The walk of `diff::tree` pairs what the three trees hold by identity, table and key; each
//! pairing takes the one rule of `merge::sides`. What both changed differently keeps our version
//! in the file and is listed. A leaf is an entry of a component, of the settings, of the
//! metadata or of the keys of an object; an override, a track with its curve, an inclusion is
//! one leaf whole; the comments of an element are a leaf of their own.
//!
//! A merge of leaves can break what no leaf shows, so three rules look at the objects together:
//! an object a side removed comes back, listed, when the other side put something under it or
//! names it in what it changed; two moves that would put an object under itself keep our
//! parents, listed; an identity a file holds twice is taken whole from one side.

use core::ops::Range;

use t3dd_base::{STABLE_ID_TEXT_BYTES, StableId};
use t3dd_collections::{FastMap, FastSet};

use crate::diff::tree::{
    EntrySides, MAX_SIDES, NAME_PARTS, ObjectSides, Place, TableSides, TreeVisitor, TreeWalk,
    VARIANT_NAME, is_merge_conflict,
};
use crate::format::syntax::TreeWriter;
use crate::format::syntax::copy::{
    ElementComments, comments_of, copy_comment, copy_comments, copy_object, copy_table, copy_value,
    entry_comments, same_comments, same_table, same_tables, same_values,
};
use crate::format::syntax::read::SHARDS_KEY;
use crate::format::syntax::tree::{
    ADDRESS_KEYS, FIELD, ObjectNode, PARENT, REMOVE, SourceTree, Table, TableKind,
};
use crate::format::syntax::value::NONE;
use crate::format::{SceneError, SourceSpot};
use crate::merge::conflict::{
    ConflictKind, ConflictPlace, FILE_COMPONENT, FILE_END, FILE_SCHEMA, INCLUDE_COMPONENT,
    MergeConflict, VARIANT_COMPONENT,
};
use crate::merge::error::MergeError;
use crate::merge::naming::{Named, name_of, type_of, variant_name};
use crate::merge::sides::{Pick, Side, merged_order, pick};

/// Setting default (scene.merge.max_conflicts): the most conflicts of a merge before it is given
/// up. The merge driver of git, which runs without a host and reads no setting, follows it too.
pub const DEFAULT_MAX_CONFLICTS: u32 = 10_000;

/// The comments of an element that has none.
const NO_COMMENTS: ElementComments = ((0, 0), NONE);

/// The key that gives the rank of an object among its siblings.
const ORDER: &str = "order";

/// The key of the header that gives the layout of a document.
const LAYOUT_KEY: &str = "layout";

/// Fixed (format): the characters of each half of the text of an identity,
/// `<16 hex>-<16 hex>`.
const ID_HALF_BYTES: usize = STABLE_ID_TEXT_BYTES / 2;

/// What a merge is given of the document.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MergeScope {
    /// One file of it, as git gives them one by one: a change of its layout cannot be followed
    /// in the other files, and is listed.
    #[default]
    File,
    /// The whole document, its shards included: its layout is a key like another.
    Document,
}

/// How a merge is done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MergeOptions {
    /// What it is given of the document.
    pub scope: MergeScope,
    /// The most conflicts before it is given up (`scene.merge.max_conflicts`).
    pub max_conflicts: u32,
}

impl Default for MergeOptions {
    fn default() -> Self {
        Self {
            scope: MergeScope::File,
            max_conflicts: DEFAULT_MAX_CONFLICTS,
        }
    }
}

/// What a merge did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MergeReport {
    /// The conflicts it found, in the order of the document.
    pub conflicts: Vec<MergeConflict>,
    /// The changes of the other version it brought into ours: one per leaf, and one for an
    /// object or a table taken or removed whole.
    pub merged: u64,
}

impl MergeReport {
    /// Whether a conflict waits for a person: any but those of comments.
    pub fn blocks(&self) -> bool {
        self.conflicts.iter().any(|conflict| conflict.kind.blocks())
    }
}

/// Merges `theirs` into `ours`, both made from `base`, and writes the result into `out`, in
/// canonical form and without any marker; the conflicts are in `report` and, as data, at the
/// end of the text. An empty base is a file that did not exist.
///
/// # Errors
///
/// A side holds nothing while the base holds something (a file cut short, never a scene whose
/// objects were all removed), the three trees are not of one format, or the merge gives more
/// conflicts than `options.max_conflicts`: `out` is left as it was.
pub fn merge3(
    base: &SourceTree,
    ours: &SourceTree,
    theirs: &SourceTree,
    options: &MergeOptions,
    (out, report): (&mut String, &mut MergeReport),
) -> Result<(), MergeError> {
    let mut merged = SourceTree::new();
    merge_trees([base, ours, theirs], options, &mut merged, report)?;
    out.clear();
    TreeWriter::new().write(&merged, out);
    Ok(())
}

/// `merge3`, its result left in `out` as a tree.
pub(crate) fn merge_trees(
    trees: [&SourceTree; MAX_SIDES],
    options: &MergeOptions,
    out: &mut SourceTree,
    report: &mut MergeReport,
) -> Result<(), MergeError> {
    let [base, ours, theirs] = trees;
    if !is_empty(base) {
        for (side, tree) in [(Side::Ours, ours), (Side::Theirs, theirs)] {
            if is_empty(tree) {
                let error = SceneError::FormatUnknown(SourceSpot::default());
                return Err(MergeError::unreadable(side, error));
            }
        }
    }
    let mut formats = trees
        .iter()
        .filter(|tree| !is_empty(tree))
        .map(|tree| tree.format());
    let format = formats.next().flatten();
    if formats.any(|other| other != format) {
        return Err(MergeError::FormatsDiffer);
    }
    out.clear();
    if let Some(format) = format {
        out.set_format(format);
    }
    *report = MergeReport::default();
    let mut merging = Merging {
        trees,
        options,
        out,
        report,
        too_many: false,
        removed_by_ours: FastSet::default(),
        removed_by_theirs: FastSet::default(),
        needed: Vec::new(),
        ours_parent: FastSet::default(),
        twins: FastMap::default(),
        rows: Vec::new(),
        entries: Vec::new(),
        head_done: false,
        writer: TreeWriter::new(),
    };
    merging.survey();
    TreeWalk::new().walk_three(base, ours, theirs, &mut merging);
    if merging.too_many {
        return Err(MergeError::TooManyConflicts(options.max_conflicts));
    }
    Ok(())
}

/// Whether two versions hold the same objects, each writing the same, comments included.
fn same_objects(
    trees: &[&SourceTree; MAX_SIDES],
    (a, ours): (Side, &[ObjectNode]),
    (b, theirs): (Side, &[ObjectNode]),
) -> bool {
    let (left, right) = (a.of(trees), b.of(trees));
    ours.len() == theirs.len()
        && ours
            .iter()
            .zip(theirs)
            .all(|(ours, theirs)| same_tables(left, left.tables(ours), right, right.tables(theirs)))
}

/// Whether `tree` holds nothing: a file that did not exist on that side.
fn is_empty(tree: &SourceTree) -> bool {
    tree.tables.is_empty() && tree.objects.is_empty()
}

/// A table paired across the trees, with its entries: a range of `Merging::entries`.
#[derive(Clone, Debug)]
struct Row<'t> {
    sides: TableSides<'t>,
    entries: Range<usize>,
}

impl Row<'_> {
    fn kind(&self) -> TableKind {
        self.sides.address.kind
    }

    /// The order of the unit in the file of `side`, when it is there.
    fn rank(&self, side: Side) -> Option<(u32, u32)> {
        side.of(&self.sides.tables)
            .map(|table| (table.name.start, table.entries.0))
    }

    /// Whether `other` belongs to the same unit: a component and its other versions, a track
    /// and its curve, a variant and its overrides, every table of one path.
    fn same_unit(&self, other: &Self) -> bool {
        let names = match self.kind() {
            TableKind::Track | TableKind::Curve => ADDRESS_KEYS.len(),
            TableKind::Variant | TableKind::VariantOverride | TableKind::Other { .. } => 1,
            _ => self.sides.address.names().len(),
        };
        group(self.kind()) == group(other.kind())
            && self
                .names()
                .iter()
                .take(names)
                .eq(other.names().iter().take(names))
    }

    /// What names the unit: the names of the table, but for an override or a track, whose
    /// component is taken without its version. Two versions of a type name the same field.
    fn names(&self) -> [&str; NAME_PARTS] {
        let mut names = *self.sides.address.names();
        let component = if is_addressed(self.kind()) {
            names.get_mut(component_at(self.kind()))
        } else {
            None
        };
        if let Some(component) = component {
            *component = type_of(component);
        }
        names
    }

    /// The rank, among the variants of one name, of the one this table is, or belongs to.
    fn variant_rank(&self) -> u32 {
        match self.kind() {
            TableKind::Variant => self.sides.address.occurrence,
            TableKind::VariantOverride => self.sides.address.owner,
            _ => 0,
        }
    }
}

/// The kind a table is merged as: that of the table it goes with.
fn group(kind: TableKind) -> TableKind {
    match kind {
        TableKind::Curve => TableKind::Track,
        TableKind::VariantOverride => TableKind::Variant,
        TableKind::Other { .. } => TableKind::Other { array: false },
        other => other,
    }
}

/// Whether a table of this kind is an override.
fn is_override(kind: TableKind) -> bool {
    matches!(
        kind,
        TableKind::Override | TableKind::ObjectOverride | TableKind::VariantOverride
    )
}

/// Whether a table of this kind is named by a component at its version.
fn is_addressed(kind: TableKind) -> bool {
    is_override(kind) || group(kind) == TableKind::Track
}

/// The place of the component in the names of an override or a track: after the target, and after
/// the variant that holds it.
fn component_at(kind: TableKind) -> usize {
    1 + usize::from(kind == TableKind::VariantOverride)
}

/// Whether the order of the tables of this kind is the one of the file, which the canonical
/// order keeps.
fn keeps_order(kind: TableKind) -> bool {
    matches!(
        group(kind),
        TableKind::Include | TableKind::Variant | TableKind::Other { .. }
    )
}

/// A merge under way.
struct Merging<'t, 'm> {
    trees: [&'t SourceTree; MAX_SIDES],
    options: &'m MergeOptions,
    out: &'m mut SourceTree,
    report: &'m mut MergeReport,
    too_many: bool,
    /// The objects ours removed and theirs left as they were, which go.
    removed_by_ours: FastSet<StableId>,
    /// The objects theirs removed and ours left as they were, which go.
    removed_by_theirs: FastSet<StableId>,
    /// The objects that come back, each with the side that removed it: the other side needs
    /// them.
    needed: Vec<(StableId, Side)>,
    /// The objects that keep our parent, whatever theirs says: the two moves together would put
    /// them under themselves.
    ours_parent: FastSet<StableId>,
    /// The identities a file holds twice, each with its objects in each tree.
    twins: FastMap<StableId, [Vec<ObjectNode>; MAX_SIDES]>,
    /// The tables of the place being walked.
    rows: Vec<Row<'t>>,
    /// Their entries.
    entries: Vec<EntrySides<'t>>,
    head_done: bool,
    writer: TreeWriter,
}

impl<'t> TreeVisitor<'t> for Merging<'t, '_> {
    fn file(&mut self, trees: &[&'t SourceTree]) {
        let _ = trees;
        let schema = |side: Side| side.of(&self.trees).schema();
        let side = match pick(|a, b| schema(a) == schema(b)) {
            Pick::Same => Side::Ours,
            Pick::Changed(side) => side,
            Pick::Conflict => {
                let texts = [Side::Base, Side::Ours, Side::Theirs]
                    .map(|side| schema(side).map(str::to_owned));
                self.conflict(ConflictKind::Comment, None, file_part(FILE_SCHEMA), texts);
                Side::Ours
            }
        };
        self.out.set_schema(side.of(&self.trees).schema());
    }

    fn object(&mut self, trees: &[&'t SourceTree], object: &ObjectSides) -> bool {
        let _ = trees;
        self.end_head();
        if self.twins.contains_key(&object.id) {
            if object.occurrence == 0 {
                self.twin_objects(object.id);
            }
            return false;
        }
        self.object_sides(object)
    }

    fn end_object(&mut self, trees: &[&'t SourceTree], object: &ObjectSides) {
        let _ = trees;
        self.out.begin_object(object.id);
        self.place(Some(object.id));
        self.out.end_object();
    }

    fn table(&mut self, trees: &[&'t SourceTree], table: &TableSides<'t>) -> bool {
        let _ = trees;
        if table.place == Place::Trailer {
            self.end_head();
        }
        let at = self.entries.len();
        self.rows.push(Row {
            sides: *table,
            entries: at..at,
        });
        !matches!(
            table.address.kind,
            TableKind::Include | TableKind::Track | TableKind::Curve | TableKind::Kept
        )
    }

    fn entry(&mut self, trees: &[&'t SourceTree], table: &TableSides<'t>, entry: &EntrySides<'t>) {
        let _ = (trees, table);
        self.entries.push(*entry);
        if let Some(row) = self.rows.last_mut() {
            row.entries.end = self.entries.len();
        }
    }

    fn finish(&mut self, trees: &[&'t SourceTree]) {
        let _ = trees;
        self.end_head();
        self.bring_back();
        self.undo_loops_left();
        self.out.begin_trailer();
        self.tail();
        self.trailer();
    }
}

impl<'t> Merging<'t, '_> {
    fn tree(&self, side: Side) -> &'t SourceTree {
        side.of(&self.trees)
    }

    // ---- what the objects say together, before any leaf ----

    /// Finds the identities written twice, the objects that go, and the moves that would close
    /// a loop.
    fn survey(&mut self) {
        for tree in self.trees {
            if tree.objects.len() > tree.index.len() {
                let mut seen = FastSet::default();
                for object in &tree.objects {
                    if !seen.insert(object.id) {
                        self.twins.entry(object.id).or_default();
                    }
                }
            }
        }
        if !self.twins.is_empty() {
            for (at, tree) in self.trees.into_iter().enumerate() {
                for object in &tree.objects {
                    let found = self.twins.get_mut(&object.id);
                    if let Some(nodes) = found.and_then(|nodes| nodes.get_mut(at)) {
                        nodes.push(*object);
                    }
                }
            }
        }
        for (&id, [base, ours, theirs]) in &self.twins {
            let (gone, kept) = match (ours.is_empty(), theirs.is_empty()) {
                (true, false) => (&mut self.removed_by_ours, (Side::Theirs, theirs.as_slice())),
                (false, true) => (&mut self.removed_by_theirs, (Side::Ours, ours.as_slice())),
                _ => continue,
            };
            if same_objects(&self.trees, (Side::Base, base), kept) {
                gone.insert(id);
            }
        }
        for object in &self.tree(Side::Base).objects {
            let id = object.id;
            if self.twins.contains_key(&id) {
                continue;
            }
            let ours = self.tree(Side::Ours).object(id);
            let theirs = self.tree(Side::Theirs).object(id);
            match (ours, theirs) {
                (None, Some(kept))
                    if self.same_object((Side::Base, object), (Side::Theirs, kept)) =>
                {
                    self.removed_by_ours.insert(id);
                }
                (Some(kept), None)
                    if self.same_object((Side::Base, object), (Side::Ours, kept)) =>
                {
                    self.removed_by_theirs.insert(id);
                }
                _ => {}
            }
        }
        self.keep_trees_of_parents();
    }

    /// Whether two versions of an object write the same, comments included.
    fn same_object(
        &self,
        (a, ours): (Side, &ObjectNode),
        (b, theirs): (Side, &ObjectNode),
    ) -> bool {
        same_objects(&self.trees, (a, &[*ours]), (b, &[*theirs]))
    }

    /// The parent the merge gives `id`, and whether it is theirs against ours.
    fn merged_parent(&self, id: StableId) -> (Option<StableId>, bool) {
        let parent = |side: Side| self.tree(side).object(id).map(ObjectNode::parent);
        let ours = parent(Side::Ours);
        let theirs = parent(Side::Theirs);
        match (ours, theirs) {
            (Some(ours), Some(theirs)) => {
                let moved = ours != theirs
                    && parent(Side::Base) == Some(ours)
                    && !self.ours_parent.contains(&id);
                (if moved { theirs } else { ours }, moved)
            }
            (Some(only), None) | (None, Some(only)) => (only, false),
            (None, None) => (None, false),
        }
    }

    /// Two moves, each right alone, can put two objects under each other: no root holds them any
    /// more. Every object of such a loop that theirs moved keeps our parent, and the loop that
    /// this may close in turn is undone the same way.
    fn keep_trees_of_parents(&mut self) {
        loop {
            // The objects already walked up from, each with the walk that met it.
            let mut met: FastSet<StableId> = FastSet::default();
            let mut kept: Vec<StableId> = Vec::new();
            for object in &self.tree(Side::Theirs).objects {
                let start = object.id;
                // A loop of two versions without one goes through a move of theirs; the loops
                // of a version broken already are left to `undo_loops_left`.
                if !self.merged_parent(start).1 || met.contains(&start) {
                    continue;
                }
                let mut path = vec![start];
                met.insert(start);
                let mut at = start;
                while let (Some(parent), _) = self.merged_parent(at) {
                    if met.insert(parent) {
                        path.push(parent);
                        at = parent;
                        continue;
                    }
                    // Met by this walk: a loop, from the parent on; by another: nothing new.
                    if let Some(first) = path.iter().position(|&id| id == parent) {
                        kept.extend(
                            path.iter()
                                .skip(first)
                                .filter(|&&id| self.merged_parent(id).1),
                        );
                    }
                    break;
                }
            }
            if kept.is_empty() {
                return;
            }
            self.ours_parent.extend(kept);
        }
    }

    // ---- objects ----

    /// Merges one object; whether its tables are to be walked.
    fn object_sides(&mut self, object: &ObjectSides) -> bool {
        let id = object.id;
        let nodes = object.nodes;
        let same = |a: Side, b: Side| match (a.of(&nodes), b.of(&nodes)) {
            (Some(left), Some(right)) => self.same_object((a, &left), (b, &right)),
            (None, None) => true,
            _ => false,
        };
        let everywhere = nodes.iter().all(Option::is_some);
        if everywhere && self.ours_parent.contains(&id) {
            return true;
        }
        // The same change on both sides, which may name an object that goes.
        let both = self.removes() && !same(Side::Base, Side::Ours);
        match pick(same) {
            Pick::Same => {
                self.take_object(Side::Ours, &nodes);
                if both {
                    let [base, ours, theirs] = self.tables_of(&nodes);
                    self.scan_taken(Side::Ours, ours, base, theirs);
                }
            }
            Pick::Changed(side) => {
                self.count(side);
                self.take_object(side, &nodes);
                let tables = self.tables_of(&nodes);
                self.scan_taken(side, side.of(&tables), Side::Base.of(&tables), &[]);
            }
            Pick::Conflict if everywhere => return true,
            Pick::Conflict => {
                let (kind, side) = match nodes {
                    // Two new objects of one identity.
                    [None, _, _] => (ConflictKind::DuplicateId, Side::Ours),
                    [_, None, _] => (ConflictKind::RemovedAndChanged, Side::Theirs),
                    _ => (ConflictKind::RemovedAndChanged, Side::Ours),
                };
                self.take_object(side, &nodes);
                let tables = self.tables_of(&nodes);
                self.scan_taken(side, side.of(&tables), &[], side.other().of(&tables));
                let texts = self.texts(|merging, side| {
                    let node = side.of(&nodes)?;
                    merging.tables_text(side, merging.tree(side).tables(&node).iter())
                });
                self.conflict(kind, Some(id), Named::default(), texts);
            }
        }
        false
    }

    /// The tables of an object in each tree; none where it is not.
    fn tables_of(&self, nodes: &[Option<ObjectNode>; MAX_SIDES]) -> [&'t [Table]; MAX_SIDES] {
        [Side::Base, Side::Ours, Side::Theirs].map(|side| {
            side.of(nodes)
                .map_or(&[][..], |node| self.tree(side).tables(&node))
        })
    }

    /// Takes the object as `side` holds it, when it does.
    fn take_object(&mut self, side: Side, nodes: &[Option<ObjectNode>; MAX_SIDES]) {
        if let Some(node) = side.of(nodes) {
            copy_object(self.tree(side), &node, node.id, &[], self.out);
        }
    }

    /// An identity a file holds more than once: which of its objects answers which is not
    /// known, so all of them are taken from one side.
    fn twin_objects(&mut self, id: StableId) {
        let nodes = self.twins.get(&id).cloned().unwrap_or_default();
        let nodes = nodes.each_ref().map(Vec::as_slice);
        let of = |side: Side| side.of(&nodes);
        let side = match pick(|a, b| same_objects(&self.trees, (a, of(a)), (b, of(b)))) {
            Pick::Same => Side::Ours,
            Pick::Changed(side) => {
                self.count(side);
                side
            }
            Pick::Conflict => {
                let texts = self.texts(|merging, side| {
                    let tree = merging.tree(side);
                    let tables = of(side).iter().flat_map(|node| tree.tables(node));
                    merging.tables_text(side, tables)
                });
                self.conflict(ConflictKind::DuplicateId, Some(id), Named::default(), texts);
                if of(Side::Ours).is_empty() {
                    Side::Theirs
                } else {
                    Side::Ours
                }
            }
        };
        for node in of(side) {
            copy_object(self.tree(side), node, id, &[], self.out);
            self.scan_tables(side, self.tree(side).tables(node));
        }
    }

    /// Puts back the objects a side removed and the other needs, and what holds them.
    fn bring_back(&mut self) {
        let mut at = 0;
        while let Some(&(id, remover)) = self.needed.get(at) {
            at += 1;
            if self.out.index.contains_key(&id) {
                continue;
            }
            let side = remover.other();
            let tree = self.tree(side);
            let of = |merging: &Self, side: Side| match merging.twins.get(&id) {
                Some(nodes) => side.of(&nodes.each_ref().map(Vec::as_slice)).to_vec(),
                None => merging.tree(side).object(id).copied().into_iter().collect(),
            };
            let nodes = of(self, side);
            if nodes.is_empty() {
                continue;
            }
            for node in &nodes {
                copy_object(tree, node, id, &[], self.out);
                if let Some(parent) = node.parent {
                    self.need(side, parent);
                }
            }
            let texts = self.texts(|merging, side| {
                let (nodes, tree) = (of(merging, side), merging.tree(side));
                merging.tables_text(side, nodes.iter().flat_map(|node| tree.tables(node)))
            });
            self.conflict(
                ConflictKind::RemovedAndChanged,
                Some(id),
                Named::default(),
                texts,
            );
        }
    }

    /// Undoes the loops of parents no move of theirs made: a side whose own parents were broken
    /// already, an object under one it had removed. One object of each loop goes to the root,
    /// and its parent is listed.
    fn undo_loops_left(&mut self) {
        let mut met: FastSet<StableId> = FastSet::default();
        let mut roots: Vec<StableId> = Vec::new();
        let mut path: Vec<StableId> = Vec::new();
        for object in &self.out.objects {
            if object.parent.is_none() || !met.insert(object.id) {
                continue;
            }
            path.clear();
            path.push(object.id);
            let mut parent = object.parent;
            while let Some(at) = parent {
                if met.insert(at) {
                    path.push(at);
                    parent = self.out.object(at).and_then(ObjectNode::parent);
                    continue;
                }
                if let Some(first) = path.iter().position(|&id| id == at) {
                    roots.extend(path.iter().skip(first).min());
                }
                break;
            }
        }
        for id in roots {
            self.out.take_parent(id);
            let named = Named {
                field: Some(PARENT.to_owned()),
                ..Named::default()
            };
            let listed = self.report.conflicts.iter().any(|conflict| {
                conflict.kind == ConflictKind::Key
                    && conflict.object == Some(id)
                    && conflict.component.is_none()
                    && conflict.field == named.field
            });
            if listed {
                continue;
            }
            let texts = self.texts(|merging, side| {
                let tree = merging.tree(side);
                let keys = tree.tables(tree.object(id)?).first()?;
                tree.entry(keys, PARENT)
                    .map(|entry| tree.value(entry).to_owned())
            });
            self.conflict(ConflictKind::Key, Some(id), named, texts);
        }
    }

    /// Notes that what `side` changed needs the object `id`, which comes back when the other
    /// side alone removed it.
    fn need(&mut self, side: Side, id: StableId) {
        let remover = side.other();
        let removed = match remover {
            Side::Ours => &self.removed_by_ours,
            Side::Theirs => &self.removed_by_theirs,
            Side::Base => return,
        };
        if removed.contains(&id) {
            self.needed.push((id, remover));
        }
    }

    /// Looks in `text`, which `side` changed and the result holds, for the identities it names.
    fn scan(&mut self, side: Side, text: &str) {
        if !self.removes() {
            return;
        }
        for dash in memchr::memchr_iter(b'-', text.as_bytes()) {
            let Some(start) = dash.checked_sub(ID_HALF_BYTES) else {
                continue;
            };
            if let Some(id) = text
                .get(start..start + STABLE_ID_TEXT_BYTES)
                .and_then(|text| StableId::parse(text).ok())
            {
                self.need(side, id);
            }
        }
    }

    /// `scan`, over every value of `tables`.
    fn scan_tables(&mut self, side: Side, tables: &[Table]) {
        let tree = self.tree(side);
        for table in tables {
            for entry in tree.entries(table) {
                self.scan(side, tree.value(entry));
            }
        }
    }

    /// Whether an object goes: what the result names is then to be looked at.
    fn removes(&self) -> bool {
        !(self.removed_by_ours.is_empty() && self.removed_by_theirs.is_empty())
    }

    /// `scan`, over the values of `tables`, which the result takes from `side`, but those the
    /// base holds there already, in `held`: an identity `side` did not write is not one it
    /// needs. What the other side holds there too, in `other`, it needs as well.
    fn scan_taken(&mut self, side: Side, tables: &[Table], held: &[Table], other: &[Table]) {
        if !self.removes() {
            return;
        }
        let tree = self.tree(side);
        let (base, others) = (self.tree(Side::Base), self.tree(side.other()));
        let named = |from: &SourceTree, tables: &[Table]| {
            let mut named: FastMap<(TableKind, Named), Table> = FastMap::default();
            for table in tables {
                let name = (table.kind(), name_of(from, table, ""));
                named.entry(name).or_insert(*table);
            }
            named
        };
        let (held, other) = (named(base, held), named(others, other));
        for table in tables {
            let name = (table.kind(), name_of(tree, table, ""));
            let (before, beside) = (held.get(&name), other.get(&name));
            let holds = |from: &SourceTree, there: Option<&Table>, key: &str, value: &str| {
                there
                    .and_then(|table| from.entry(table, key))
                    .is_some_and(|entry| from.value(entry) == value)
            };
            for entry in tree.entries(table) {
                let (key, value) = (tree.key(entry), tree.value(entry));
                if holds(base, before, key, value) {
                    continue;
                }
                self.scan(side, value);
                if holds(others, beside, key, value) {
                    self.scan(side.other(), value);
                }
            }
        }
    }

    // ---- tables ----

    /// Ends the walk of the header: its tables merged.
    fn end_head(&mut self) {
        if !self.head_done {
            self.head_done = true;
            self.place(None);
            self.out.end_head();
        }
    }

    /// Merges the tables gathered of one place: the header, or the object being built.
    fn place(&mut self, object: Option<StableId>) {
        let mut rows = core::mem::take(&mut self.rows);
        let entries = core::mem::take(&mut self.entries);
        if rows
            .iter()
            .any(|row| matches!(row.kind(), TableKind::Other { .. }))
        {
            // A path written as a table on one side and as a list on another is one unit.
            rows.sort_by_key(|row| match row.kind() {
                TableKind::Other { .. } => Some(row.sides.address.name(0)),
                _ => None,
            });
        }
        // The versions of a type are one unit, its overrides and tracks side by side; an override
        // never leaves its variant, even when the file gives two variants one name.
        for run in rows.chunk_by_mut(|a, b| group(a.kind()) == group(b.kind())) {
            if run.iter().any(|row| is_addressed(row.kind())) {
                let key = |row: &Row<'t>| (row.sides.address.name(0), row.variant_rank());
                run.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.names().cmp(&b.names())));
            }
        }
        let mut units: Vec<&[Row<'t>]> = rows.chunk_by(Row::same_unit).collect();
        for run in units.chunk_by_mut(|a, b| {
            let kind = |unit: &[Row<'_>]| unit.first().map(|row| group(row.kind()));
            kind(a) == kind(b)
        }) {
            self.order_units(object, run);
        }
        for unit in units {
            self.unit(object, unit, &entries);
        }
        self.overrides_hidden(object, &rows);
        rows.clear();
        self.rows = rows;
        self.entries = entries;
        self.entries.clear();
    }

    /// Lists what one side alone took away whole by an override (a component, an object, an object
    /// of a cell) while the other changed an override under it: both stay, and the change of the
    /// other has no effect, which nothing else would say.
    fn overrides_hidden(&mut self, object: Option<StableId>, rows: &[Row<'t>]) {
        let changed = |row: &Row<'t>, side: Side| {
            let unit = core::slice::from_ref(row);
            pick(|a, b| self.same_rows(unit, a, b, same_values)) == Pick::Changed(side)
        };
        // What names an override: its variant, its target, its component.
        let named = |row: &Row<'t>| {
            let (at, address) = (component_at(row.kind()), &row.sides.address);
            let in_variant = row.kind() == TableKind::VariantOverride;
            let variant = if in_variant { address.name(0) } else { "" };
            (variant, address.name(at - 1), type_of(address.name(at)))
        };
        let mut under: FastSet<(Side, (&str, &str, &str))> = FastSet::default();
        for row in rows.iter().filter(|row| is_override(row.kind())) {
            for side in [Side::Ours, Side::Theirs] {
                let Some(table) = side.of(&row.sides.tables) else {
                    continue;
                };
                if changed(row, side) {
                    let (variant, target, component) = named(row);
                    under.insert((side, (variant, target, "")));
                    if self.tree(side).entry(&table, FIELD).is_some() {
                        under.insert((side, (variant, target, component)));
                    }
                }
            }
        }
        if under.is_empty() {
            return;
        }
        let hiding: Vec<&Row<'t>> = rows
            .iter()
            .filter(|row| {
                [Side::Ours, Side::Theirs].into_iter().any(|side| {
                    let whole = side.of(&row.sides.tables).is_some_and(|table| {
                        let tree = self.tree(side);
                        row.kind() == TableKind::Removed
                            || (is_override(row.kind())
                                && tree.entry(&table, REMOVE).is_some()
                                && tree.entry(&table, FIELD).is_none())
                    });
                    whole && changed(row, side) && under.contains(&(side.other(), named(row)))
                })
            })
            .collect();
        for row in hiding {
            let named = self.named(row);
            let listed = self.report.conflicts.iter().any(|conflict| {
                conflict.place()
                    == (
                        ConflictKind::Override,
                        object,
                        named.component.as_deref(),
                        named.field.as_deref(),
                        named.target.as_deref(),
                    )
            });
            if listed {
                continue;
            }
            self.unit_conflict(ConflictKind::Override, object, core::slice::from_ref(row));
        }
    }

    /// Puts units of one kind in the order of the merged file, when their order is the file's.
    fn order_units(&mut self, object: Option<StableId>, units: &mut [&[Row<'t>]]) {
        let Some(kind) = units
            .first()
            .and_then(|unit| unit.first())
            .map(|row| group(row.kind()))
            .filter(|&kind| keeps_order(kind) && units.len() > 1)
        else {
            return;
        };
        let in_file = [Side::Base, Side::Ours, Side::Theirs].map(|side| {
            let mut held: Vec<((u32, u32), usize)> = units
                .iter()
                .enumerate()
                .filter_map(|(at, unit)| {
                    let rank = unit.iter().filter_map(|row| row.rank(side)).min()?;
                    Some((rank, at))
                })
                .collect();
            held.sort_unstable();
            held.into_iter().map(|(_, at)| at).collect::<Vec<_>>()
        });
        let [base, ours, theirs] = &in_file;
        let (order, both) = merged_order([base, ours, theirs], &vec![true; units.len()]);
        let component = match kind {
            TableKind::Include => INCLUDE_COMPONENT,
            TableKind::Variant => VARIANT_COMPONENT,
            _ => "",
        };
        if both && !component.is_empty() {
            let list = |order: &[usize]| {
                let names = order
                    .iter()
                    .filter_map(|&at| units.get(at)?.first())
                    .map(|row| row.sides.address.name(0));
                Some(format!("[{}]", names.collect::<Vec<_>>().join(", ")))
            };
            let texts = [list(base), list(ours), list(theirs)];
            let named = Named {
                component: Some(component.to_owned()),
                ..Named::default()
            };
            self.conflict(ConflictKind::Key, object, named, texts);
        }
        let ordered: Vec<&[Row<'t>]> = order
            .iter()
            .filter_map(|&at| units.get(at).copied())
            .collect();
        // What the base alone still holds has no place in that order: after the rest.
        let mut left = units.to_vec();
        left.retain(|unit| {
            let held = |side: Side| unit.iter().any(|row| row.rank(side).is_some());
            !held(Side::Ours) && !held(Side::Theirs)
        });
        for (slot, unit) in units.iter_mut().zip(ordered.into_iter().chain(left)) {
            *slot = unit;
        }
    }

    /// Merges one unit: a table, or the tables that go together.
    fn unit(&mut self, object: Option<StableId>, unit: &[Row<'t>], entries: &[EntrySides<'t>]) {
        let Some(first) = unit.first() else {
            return;
        };
        if matches!(first.kind(), TableKind::Head | TableKind::ObjectKeys) {
            self.table_entries(object, first, false, entries);
            return;
        }
        let side = match pick(|a, b| self.same_rows(unit, a, b, same_table)) {
            Pick::Same => {
                if self.removes() && !self.same_rows(unit, Side::Base, Side::Ours, same_table) {
                    self.scan_rows(Side::Ours, unit, true);
                }
                Side::Ours
            }
            Pick::Changed(side) => {
                self.count(side);
                self.scan_rows(side, unit, true);
                side
            }
            Pick::Conflict => {
                let held = |side: Side| unit.iter().any(|row| side.of(&row.sides.tables).is_some());
                if held(Side::Ours) && held(Side::Theirs) {
                    if self.by_parts(object, unit, entries, held(Side::Base)) {
                        return;
                    }
                    self.whole_conflict(object, unit)
                } else {
                    // Held by the base, or the other side alone would have changed it.
                    let side = if held(Side::Ours) {
                        Side::Ours
                    } else {
                        Side::Theirs
                    };
                    self.unit_conflict(ConflictKind::RemovedAndChanged, object, unit);
                    self.scan_rows(side, unit, false);
                    side
                }
            }
        };
        self.take_rows(side, unit);
    }

    /// Merges a unit both sides hold and changed, entry by entry; `false` when it is one leaf.
    fn by_parts(
        &mut self,
        object: Option<StableId>,
        unit: &[Row<'t>],
        entries: &[EntrySides<'t>],
        in_base: bool,
    ) -> bool {
        let Some((first, others)) = unit.split_first() else {
            return false;
        };
        match first.kind() {
            TableKind::Settings | TableKind::Meta | TableKind::Other { array: false }
                if others.is_empty() =>
            {
                self.table_entries(object, first, false, entries);
                true
            }
            TableKind::Component if others.is_empty() => {
                let [base, ours, theirs] = first
                    .sides
                    .tables
                    .map(|table| table.map(|table| table.version));
                if ours != theirs {
                    return false;
                }
                // At another version than the base, no field of the base answers one of theirs.
                self.table_entries(object, first, base != ours, entries);
                true
            }
            TableKind::Variant
                if in_base && others.iter().all(|row| row.kind() != TableKind::Variant) =>
            {
                self.table_entries(object, first, false, entries);
                for child in others.chunk_by(|a, b| a.names() == b.names()) {
                    // One leaf, named after its variant.
                    self.unit(object, child, &[]);
                }
                true
            }
            _ => false,
        }
    }

    /// The conflict of a unit that is one leaf: a comment when only comments differ; the side
    /// whose tables are taken.
    fn whole_conflict(&mut self, object: Option<StableId>, unit: &[Row<'t>]) -> Side {
        let kind = if self.same_rows(unit, Side::Ours, Side::Theirs, same_values) {
            ConflictKind::Comment
        } else {
            match unit.first().map(Row::kind) {
                Some(TableKind::Component) => {
                    let versions = |side: Side| {
                        unit.iter()
                            .map(move |row| side.of(&row.sides.tables).map(|table| table.version))
                    };
                    if versions(Side::Ours).eq(versions(Side::Theirs)) {
                        ConflictKind::Field
                    } else {
                        ConflictKind::VersionSplit
                    }
                }
                Some(TableKind::Settings) => ConflictKind::Field,
                Some(TableKind::Track | TableKind::Curve) => ConflictKind::Track,
                Some(TableKind::Meta) => ConflictKind::Meta,
                Some(
                    TableKind::Override
                    | TableKind::ObjectOverride
                    | TableKind::VariantOverride
                    | TableKind::Removed,
                ) => ConflictKind::Override,
                _ => ConflictKind::Key,
            }
        };
        self.unit_conflict(kind, object, unit);
        self.scan_rows(Side::Ours, unit, false);
        Side::Ours
    }

    /// Lists a conflict on a whole unit, its tables as text.
    fn unit_conflict(&mut self, kind: ConflictKind, object: Option<StableId>, unit: &[Row<'t>]) {
        let Some(first) = unit.first() else {
            return;
        };
        let texts = self.texts(|merging, side| {
            let tables: Vec<Table> = unit
                .iter()
                .filter_map(|row| side.of(&row.sides.tables))
                .collect();
            merging.tables_text(side, tables.iter())
        });
        let named = self.named(first);
        self.conflict(kind, object, named, texts);
    }

    /// Whether two sides hold the same tables in `unit`, compared by `same`.
    fn same_rows(
        &self,
        unit: &[Row<'t>],
        a: Side,
        b: Side,
        same: fn(&SourceTree, &Table, &SourceTree, &Table) -> bool,
    ) -> bool {
        unit.iter().all(
            |row| match (a.of(&row.sides.tables), b.of(&row.sides.tables)) {
                (Some(left), Some(right)) => same(self.tree(a), &left, self.tree(b), &right),
                (None, None) => true,
                _ => false,
            },
        )
    }

    /// `scan_taken`, over the tables of `unit` taken from `side`; `changed`: what the base holds
    /// there already does not count.
    fn scan_rows(&mut self, side: Side, unit: &[Row<'t>], changed: bool) {
        for row in unit {
            let tables = &row.sides.tables;
            let held = Side::Base.of(tables).filter(|_| changed);
            self.scan_taken(
                side,
                side.of(tables).as_slice(),
                held.as_slice(),
                side.other().of(tables).as_slice(),
            );
        }
    }

    fn take_rows(&mut self, side: Side, unit: &[Row<'t>]) {
        for table in unit.iter().filter_map(|row| side.of(&row.sides.tables)) {
            copy_table(self.tree(side), &table, self.out);
        }
    }

    // ---- entries ----

    /// Merges a table entry by entry into the result. `apart`: the base does not answer the two
    /// sides (absent, or a component at another version), so that what differs between them is a
    /// conflict.
    fn table_entries(
        &mut self,
        object: Option<StableId>,
        row: &Row<'t>,
        apart: bool,
        entries: &[EntrySides<'t>],
    ) {
        let tables = row.sides.tables;
        let Some((side, table)) = [Side::Ours, Side::Theirs, Side::Base]
            .into_iter()
            .find_map(|side| side.of(&tables).map(|table| (side, table)))
        else {
            return;
        };
        if row.kind() != TableKind::ObjectKeys {
            self.out
                .begin_table(row.kind(), self.tree(side).name(&table), table.version);
        }
        let comments = tables.map(|table| table.as_ref().map_or(NO_COMMENTS, comments_of));
        let taken = self.merged_comments(object, comments, |merging| merging.named(row));
        if let Some(table) = self.out.tables.last_mut() {
            (table.leading, table.trailing) = taken;
        }
        let entries = entries.get(row.entries.clone()).unwrap_or_default();
        let sides: Vec<Option<Side>> = entries
            .iter()
            .map(|entry| self.entry_side(object, row, entry, apart))
            .collect();
        let kept: Vec<bool> = sides.iter().map(Option::is_some).collect();
        let in_file = [Side::Base, Side::Ours, Side::Theirs].map(|side| {
            let mut held: Vec<(u32, usize)> = entries
                .iter()
                .enumerate()
                .filter_map(|(at, entry)| {
                    side.of(&entry.entries).map(|entry| (entry.key.start, at))
                })
                .collect();
            held.sort_unstable();
            held.into_iter().map(|(_, at)| at).collect::<Vec<_>>()
        });
        let [base, ours, theirs] = &in_file;
        // The order of the fields of a table changes nothing of what it says.
        let (order, _) = merged_order([base, ours, theirs], &kept);
        for at in order {
            if let (Some(entry), Some(&Some(side))) = (entries.get(at), sides.get(at)) {
                self.take_entry(object, row, entry, side);
            }
        }
    }

    /// The side whose value the result takes for `entry`; none when the entry goes.
    fn entry_side(
        &mut self,
        object: Option<StableId>,
        row: &Row<'t>,
        entry: &EntrySides<'t>,
        apart: bool,
    ) -> Option<Side> {
        let held = entry.entries;
        let trees = self.trees;
        let tree = |side: Side| side.of(&trees);
        let value = |side: Side| {
            side.of(&held)
                .filter(|_| !(apart && side == Side::Base))
                .map(|entry| tree(side).value(&entry))
        };
        let in_both = Side::Ours.of(&held).is_some() && Side::Theirs.of(&held).is_some();
        let same = |a: Side, b: Side| {
            value(a) == value(b)
                // Against a removal, a comment changed is a change: nothing else would say it.
                && (in_both
                    || match (a.of(&held), b.of(&held)) {
                        (Some(left), Some(right)) => same_comments(
                            tree(a),
                            entry_comments(&left),
                            tree(b),
                            entry_comments(&right),
                        ),
                        _ => true,
                    })
        };
        let keeps_ours = object.is_some_and(|id| self.ours_parent.contains(&id))
            && row.kind() == TableKind::ObjectKeys
            && matches!(entry.key, PARENT | ORDER);
        let layout = row.kind() == TableKind::Head
            && self.options.scope == MergeScope::File
            && matches!(entry.key, LAYOUT_KEY | SHARDS_KEY);
        let picked = match pick(same) {
            // Added on one side to a table both made: the two tables are two versions of it.
            Pick::Changed(_) if apart => Pick::Conflict,
            picked => picked,
        };
        let side = match picked {
            Pick::Same => Side::Ours,
            Pick::Changed(side) if !layout && !(keeps_ours && side == Side::Theirs) => {
                self.count(side);
                side
            }
            _ => {
                let kind = match row.kind() {
                    _ if layout => ConflictKind::LayoutChanged,
                    TableKind::Component | TableKind::Settings => ConflictKind::Field,
                    TableKind::Meta => ConflictKind::Meta,
                    _ => ConflictKind::Key,
                };
                let texts = [Side::Base, Side::Ours, Side::Theirs].map(|side| {
                    side.of(&held)
                        .map(|entry| tree(side).value(&entry).to_owned())
                });
                let named = self.named_entry(row, entry.key);
                self.conflict(kind, object, named, texts);
                Side::Ours
            }
        };
        let taken = side.of(&held)?;
        if keeps_ours || value(side) != value(Side::Base) {
            self.scan(side, tree(side).value(&taken));
            if picked == Pick::Same {
                self.scan(side.other(), tree(side).value(&taken));
            }
        }
        Some(side)
    }

    /// Puts `entry` in the last table of the result, its value from `side`, its comments merged.
    fn take_entry(
        &mut self,
        object: Option<StableId>,
        row: &Row<'t>,
        entry: &EntrySides<'t>,
        side: Side,
    ) {
        let Some(found) = side.of(&entry.entries) else {
            return;
        };
        let tree = self.tree(side);
        let both =
            Side::Ours.of(&entry.entries).is_some() && Side::Theirs.of(&entry.entries).is_some();
        let comments = if both {
            let comments = entry
                .entries
                .map(|entry| entry.as_ref().map_or(NO_COMMENTS, entry_comments));
            self.merged_comments(object, comments, |merging| {
                merging.named_entry(row, entry.key)
            })
        } else {
            self.take_comments(side, entry_comments(&found))
        };
        let is_id = row.kind() == TableKind::ObjectKeys && entry.key == "id";
        if is_id {
            // Written by the beginning of the object: its first entry.
            let first = self.out.tables.last().map(|table| table.entries.0);
            if let Some(id) = first.and_then(|at| self.out.entries.get_mut(at as usize)) {
                (id.leading, id.trailing) = comments;
            }
            return;
        }
        copy_value(tree, &found, self.out);
        if let Some(last) = self.out.entries.last_mut() {
            (last.leading, last.trailing) = comments;
        }
        if row.kind() == TableKind::ObjectKeys
            && entry.key == "instance_of"
            && let Some(node) = object.and_then(|id| tree.object(id))
            && let Some(document) = node.instance_of
        {
            self.out.set_instance(document, tree.instance_path(node));
        }
    }

    // ---- comments ----

    /// The comments of an element the two sides hold, merged into the result.
    fn merged_comments(
        &mut self,
        object: Option<StableId>,
        comments: [ElementComments; MAX_SIDES],
        named: impl FnOnce(&Self) -> Named,
    ) -> ElementComments {
        let side = match pick(|a, b| {
            same_comments(self.tree(a), a.of(&comments), self.tree(b), b.of(&comments))
        }) {
            Pick::Same => Side::Ours,
            Pick::Changed(side) => {
                self.count(side);
                side
            }
            Pick::Conflict => {
                let texts = self
                    .texts(|merging, side| comments_text(merging.tree(side), side.of(&comments)));
                let named = named(self);
                self.conflict(ConflictKind::Comment, object, named, texts);
                Side::Ours
            }
        };
        self.take_comments(side, side.of(&comments))
    }

    fn take_comments(
        &mut self,
        side: Side,
        (leading, trailing): ElementComments,
    ) -> ElementComments {
        let tree = self.tree(side);
        (
            copy_comments(tree, leading, self.out),
            copy_comment(tree, trailing, self.out),
        )
    }

    // ---- the end of the file ----

    /// Merges the comments after everything.
    fn tail(&mut self) {
        let tails = self.trees.map(|tree| (tree.tail, NONE));
        let (tail, _) = self.merged_comments(None, tails, |_| file_part(FILE_END));
        self.out.tail = tail;
    }

    /// Merges the conflicts the three versions kept, then adds those of this merge: one settled
    /// by a side is gone, and one found again takes the place of the one kept there.
    fn trailer(&mut self) {
        let rows = core::mem::take(&mut self.rows);
        let found: FastSet<ConflictPlace<'_>> = self
            .report
            .conflicts
            .iter()
            .map(MergeConflict::place)
            .collect();
        for unit in rows.chunk_by(|a, b| a.sides.address.names() == b.sides.address.names()) {
            let held = |side: Side| unit.iter().any(|row| side.of(&row.sides.tables).is_some());
            let side = match pick(|a, b| self.same_rows(unit, a, b, same_table)) {
                Pick::Changed(side) => side,
                Pick::Conflict if !held(Side::Ours) => Side::Theirs,
                Pick::Same | Pick::Conflict => Side::Ours,
            };
            let tree = self.trees;
            let tree = side.of(&tree);
            for table in unit.iter().filter_map(|row| side.of(&row.sides.tables)) {
                let again = MergeConflict::of_table(tree, &table)
                    .is_some_and(|kept| found.contains(&kept.place()));
                if again {
                    continue;
                }
                copy_table(tree, &table, self.out);
                // One written alone by hand joins the list.
                if is_merge_conflict(tree, &table)
                    && let Some(last) = self.out.tables.last_mut()
                {
                    last.kind = TableKind::Other { array: true };
                }
            }
        }
        for conflict in &self.report.conflicts {
            conflict.push(self.out);
        }
    }

    // ---- what a conflict says ----

    /// Counts a change of theirs brought into the result.
    fn count(&mut self, side: Side) {
        if side == Side::Theirs {
            self.report.merged += 1;
        }
    }

    fn conflict(
        &mut self,
        kind: ConflictKind,
        object: Option<StableId>,
        named: Named,
        [base, ours, theirs]: [Option<String>; MAX_SIDES],
    ) {
        let max = usize::try_from(self.options.max_conflicts).unwrap_or(usize::MAX);
        if self.report.conflicts.len() >= max {
            self.too_many = true;
            return;
        }
        self.report.conflicts.push(MergeConflict {
            kind,
            object,
            component: named.component,
            field: named.field,
            target: named.target,
            base,
            ours,
            theirs,
        });
    }

    /// What `text` gives for each side.
    fn texts(
        &mut self,
        mut text: impl FnMut(&mut Self, Side) -> Option<String>,
    ) -> [Option<String>; MAX_SIDES] {
        [Side::Base, Side::Ours, Side::Theirs].map(|side| text(self, side))
    }

    /// The tables `tables` of `side` as the document writes them; `None` for none.
    fn tables_text<'a>(
        &mut self,
        side: Side,
        tables: impl Iterator<Item = &'a Table>,
    ) -> Option<String> {
        let tree = self.tree(side);
        let mut text = String::new();
        for table in tables {
            self.writer.write_table(tree, table, &mut text);
        }
        text.truncate(text.trim_end().len());
        (!text.is_empty()).then_some(text)
    }

    /// What a conflict names of the table of `row`.
    fn named(&self, row: &Row<'t>) -> Named {
        let found = [Side::Ours, Side::Theirs, Side::Base]
            .into_iter()
            .find_map(|side| {
                side.of(&row.sides.tables)
                    .map(|table| (self.tree(side), table))
            });
        found.map_or_else(Named::default, |(tree, table)| {
            // An override of a variant is named after it: decoded, from the table of the variant.
            let variant = match table.kind() {
                TableKind::VariantOverride => tree
                    .head_tables()
                    .iter()
                    .filter(|other| other.kind() == TableKind::Variant)
                    .find(|other| {
                        tree.entry(other, VARIANT_NAME)
                            .is_some_and(|name| tree.value(name) == row.sides.address.name(0))
                    })
                    .map_or("", |variant| variant_name(tree, variant)),
                _ => "",
            };
            name_of(tree, &table, variant)
        })
    }

    /// What a conflict names of the entry `key` of the table of `row`.
    fn named_entry(&self, row: &Row<'t>, key: &str) -> Named {
        Named {
            field: Some(key.to_owned()),
            ..self.named(row)
        }
    }
}

/// The name of a part of the whole file.
fn file_part(field: &str) -> Named {
    Named {
        component: Some(FILE_COMPONENT.to_owned()),
        field: Some(field.to_owned()),
        target: None,
    }
}

/// The comments of an element as text: each of the lines before it, ended, then the one that
/// ends its line; `None` for none.
fn comments_text(tree: &SourceTree, (leading, trailing): ElementComments) -> Option<String> {
    let mut text = String::new();
    for line in tree.comment_range(leading) {
        text.push_str(line);
        text.push('\n');
    }
    text.push_str(tree.comment(trailing).unwrap_or_default());
    (!text.is_empty()).then_some(text)
}
