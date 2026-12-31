//! The semantic comparison of two syntax trees (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.19, §9 `scene.diff`):
//! each difference a typed entry, with the readable path of its object on each side.
//!
//! An object is compared by identity: moved (a new parent, a new order key: one entry each)
//! and renamed, never a removal and an addition; its own keys by their canonical texts, so
//! that two files whose texts differ always give an entry. An object added or removed is one
//! entry, its components not listed; a track or a variant added or removed too, its curve and
//! its overrides with it. A component is compared by stable type name: added, removed,
//! migrated (its version changed), then its fields before and after. Overrides and tracks are
//! compared by target, component and field; metadata, settings and the keys of the header by
//! key; comments where they stand, which each entry says. The values are the canonical texts
//! the trees hold.
//!
//! The entries come in the order of the walk (`diff::tree`): the same trees give the same
//! entries in the same order. A window (`DiffWindow`) gives a page of them; all are counted,
//! and the paths are written only for the entries given.

use core::num::NonZeroU64;

use t3dd_base::StableId;

use crate::diff::paths::TreePaths;
use crate::diff::tree::{
    EntrySides, INCLUDE_DOCUMENT, ObjectSides, Place, TableSides, TreeVisitor, TreeWalk,
    VARIANT_NAME,
};
use crate::document::{Document, DocumentWriter};
use crate::format::SceneError;
use crate::format::syntax::SyntaxReader;
use crate::format::syntax::tree::{
    ADDRESS_KEYS, COMPONENT, Entry, FIELD, ObjectNode, PARENT, SourceTree, TARGET, Table, TableKind,
};
use crate::settings::{SceneDiffSettings, SceneDocumentSettings, SettingOutOfRange};

/// What a difference is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DiffEntryKind {
    /// An object only the second tree holds.
    ObjectAdded,
    /// An object only the first tree holds.
    ObjectRemoved,
    /// An object whose parent or order key changed: `field` says which.
    ObjectMoved,
    /// An object whose name changed.
    ObjectRenamed,
    /// Another key of an object changed (`instance_of`, `variant`, `load`, `source_key`…).
    ObjectKeyChanged,
    /// A component only the second tree holds.
    ComponentAdded,
    /// A component only the first tree holds.
    ComponentRemoved,
    /// A component whose version changed: the versions before and after.
    ComponentMigrated,
    /// A field of a component changed, appeared or disappeared.
    FieldChanged,
    /// An override only the second tree holds.
    OverrideAdded,
    /// An override only the first tree holds.
    OverrideRemoved,
    /// An entry of an override changed (`key`).
    OverrideChanged,
    /// A track only the second tree holds.
    TrackAdded,
    /// A track only the first tree holds.
    TrackRemoved,
    /// An entry of a track or of its curve changed (`key`).
    TrackChanged,
    /// An entry of the metadata of an object changed.
    MetaChanged,
    /// A setting of the scene changed.
    SettingsChanged,
    /// Something of the header changed: a key, an inclusion, a variant, the schema directive.
    HeaderChanged,
    /// A comment changed where it stands.
    CommentChanged,
    /// Another table changed: a conflict of a merge, a table this version does not know, a
    /// block kept.
    TableChanged,
}

impl DiffEntryKind {
    /// Fixed (structure): every kind, in the order of the enumeration, the twenty sorts of
    /// entries of the comparison (`003-architecture-format-et-migration.md` A17.1).
    pub const ALL: [Self; 20] = [
        Self::ObjectAdded,
        Self::ObjectRemoved,
        Self::ObjectMoved,
        Self::ObjectRenamed,
        Self::ObjectKeyChanged,
        Self::ComponentAdded,
        Self::ComponentRemoved,
        Self::ComponentMigrated,
        Self::FieldChanged,
        Self::OverrideAdded,
        Self::OverrideRemoved,
        Self::OverrideChanged,
        Self::TrackAdded,
        Self::TrackRemoved,
        Self::TrackChanged,
        Self::MetaChanged,
        Self::SettingsChanged,
        Self::HeaderChanged,
        Self::CommentChanged,
        Self::TableChanged,
    ];

    /// Its name in the answers of the commands and in the text form.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ObjectAdded => "object_added",
            Self::ObjectRemoved => "object_removed",
            Self::ObjectMoved => "object_moved",
            Self::ObjectRenamed => "object_renamed",
            Self::ObjectKeyChanged => "object_key_changed",
            Self::ComponentAdded => "component_added",
            Self::ComponentRemoved => "component_removed",
            Self::ComponentMigrated => "component_migrated",
            Self::FieldChanged => "field_changed",
            Self::OverrideAdded => "override_added",
            Self::OverrideRemoved => "override_removed",
            Self::OverrideChanged => "override_changed",
            Self::TrackAdded => "track_added",
            Self::TrackRemoved => "track_removed",
            Self::TrackChanged => "track_changed",
            Self::MetaChanged => "meta_changed",
            Self::SettingsChanged => "settings_changed",
            Self::HeaderChanged => "header_changed",
            Self::CommentChanged => "comment_changed",
            Self::TableChanged => "table_changed",
        }
    }
}

/// One difference. Every text is a view of the trees compared, or of the buffers of the
/// comparison: it lives for the call of the sink.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DiffEntry<'d> {
    /// What it is.
    pub kind: DiffEntryKind,
    /// The object it is about; `None` for the header and the end of the file.
    pub object: Option<StableId>,
    /// The readable path of the object in the first tree, when it holds it.
    pub path_a: Option<&'d str>,
    /// The readable path of the object in the second tree, when it holds it.
    pub path_b: Option<&'d str>,
    /// For an override of a variant: the name of the variant, as written (canonical text).
    pub variant: Option<&'d str>,
    /// What holds the change: the stable type name of a component, or the component an
    /// override or a track changes; the name of a table of settings; for another table, its
    /// label (`include`, `variant`, `removed`), its path, or the header line of a block kept;
    /// where a key or a comment stands: `head` (the keys of the header), `keys` (the keys of
    /// an object), `meta` (its metadata), `end` (the comments after everything).
    pub component: Option<&'d str>,
    /// For an override or a track, the object it aims at; for an inclusion, its document;
    /// for a variant, its name; for a removal of a cell, its object. Decoded.
    pub target: Option<&'d str>,
    /// The field of the component (of an override, of a track), the key of an object, of
    /// the metadata, of the header, the name of a setting; `parent` or `order` for a move,
    /// `name` for a renaming.
    pub field: Option<&'d str>,
    /// Inside an override, a track, its curve (`curve`, `curve.<key>`) or another table:
    /// the key of the entry that changed.
    pub key: Option<&'d str>,
    /// The value in the first tree, in canonical text; a version for a migration.
    pub before: Option<&'d str>,
    /// The value in the second tree, in canonical text; a version for a migration.
    pub after: Option<&'d str>,
}

impl DiffEntry<'_> {
    /// An entry of `kind` about nothing yet.
    const fn of(kind: DiffEntryKind, object: Option<StableId>) -> Self {
        Self {
            kind,
            object,
            path_a: None,
            path_b: None,
            variant: None,
            component: None,
            target: None,
            field: None,
            key: None,
            before: None,
            after: None,
        }
    }
}

/// The page of entries a comparison gives: past the first `skip`, at most `limit` of them.
/// `ALL` gives every entry, without limit; the first page bounded by `scene.diff.max_entries`
/// is made by `from_settings`, and a cursor moves it on (`skip`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DiffWindow {
    /// The entries passed over first: the cursor of a page.
    skip: u64,
    /// The most entries given: at least one, so that a cursor that follows the pages always
    /// moves on.
    limit: NonZeroU64,
}

/// Fixed (format): the name a refused limit of a page of comparison is said by: the argument
/// `limit` of the commands of comparison, bounded by `scene.diff.max_entries`.
pub const PAGE_LIMIT: &str = "scene.diff (limit of a page)";

impl DiffWindow {
    /// Every entry: no limit, no cursor.
    pub const ALL: Self = Self {
        skip: 0,
        limit: NonZeroU64::MAX,
    };

    /// The page of `limit` entries after the first `skip`, given by hand.
    ///
    /// # Errors
    ///
    /// A limit of zero, or past the most `scene.diff.max_entries` admits (`setting.out_of_range`,
    /// naming the limit of a page, `PAGE_LIMIT`, and its own bounds).
    pub fn new(skip: u64, limit: u64) -> Result<Self, SettingOutOfRange> {
        // A page holds one entry at least (`007-multijoueur-fusion-et-usages-a-venir.md` A18.6), and never more than the
        // setting admits.
        let most = *SceneDiffSettings::MAX_ENTRIES_RANGE.end();
        let Some(limit) = NonZeroU64::new(limit).filter(|limit| limit.get() <= most) else {
            return Err(SettingOutOfRange {
                setting: PAGE_LIMIT,
                value: limit,
                least: 1,
                most,
            });
        };
        Ok(Self { skip, limit })
    }

    /// The entries passed over first.
    pub fn skip(&self) -> u64 {
        self.skip
    }

    /// The most entries given.
    pub fn limit(&self) -> NonZeroU64 {
        self.limit
    }

    /// The first page that `settings` bound (`scene.diff.max_entries`).
    pub fn from_settings(settings: &SceneDocumentSettings) -> Self {
        Self::of(&settings.diff)
    }

    /// The first page `diff` bounds.
    fn of(diff: &SceneDiffSettings) -> Self {
        Self {
            skip: 0,
            // The registry admits no zero; a set made by hand with one gets the least page.
            limit: NonZeroU64::new(diff.max_entries).unwrap_or(NonZeroU64::MIN),
        }
    }

    fn holds(self, index: u64) -> bool {
        index >= self.skip && index - self.skip < self.limit.get()
    }
}

impl Default for DiffWindow {
    /// The first page of the declared default of `scene.diff.max_entries`.
    fn default() -> Self {
        Self::of(&SceneDiffSettings::default())
    }
}

/// What a comparison counted.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct DiffReport {
    /// Every difference between the two trees.
    pub total: u64,
    /// The entries given to the sink.
    pub given: u64,
}

impl DiffReport {
    /// The cursor of the page after `window`, when there are entries past it.
    pub fn next(&self, window: DiffWindow) -> Option<u64> {
        let end = window.skip.saturating_add(window.limit.get());
        (end < self.total).then_some(end)
    }
}

/// The comparison of two trees: its buffers kept from one comparison to the next.
#[derive(Default)]
pub struct SceneDiff {
    walk: TreeWalk,
    paths: TreePaths,
    path_a: String,
    path_b: String,
    composed: String,
    writer: DocumentWriter,
    reader: SyntaxReader,
    text: String,
}

/// Compares `a`, before, with `b`, after, giving every entry to `sink`.
pub fn diff_trees(
    a: &SourceTree,
    b: &SourceTree,
    sink: &mut dyn FnMut(&DiffEntry<'_>),
) -> DiffReport {
    SceneDiff::new().diff(a, b, DiffWindow::ALL, sink)
}

impl SceneDiff {
    /// A comparison with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Compares `a`, before, with `b`, after: every difference counted, those of `window`
    /// given to `sink`, in the order of the walk.
    pub fn diff(
        &mut self,
        a: &SourceTree,
        b: &SourceTree,
        window: DiffWindow,
        sink: &mut dyn FnMut(&DiffEntry<'_>),
    ) -> DiffReport {
        let Self {
            walk,
            paths,
            path_a,
            path_b,
            composed,
            ..
        } = self;
        let mut compare = Compare {
            window,
            report: DiffReport::default(),
            sink,
            paths,
            path_a,
            path_b,
            composed,
            current: None,
            paths_ready: false,
            owner: None,
        };
        walk.walk_two(a, b, &mut compare);
        compare.report
    }

    /// Builds into `out` the syntax tree `document` would have once written: its canonical
    /// text read again by syntax, what a comparison of a document open with a file reads.
    /// The tree the writer builds is not that tree: a block the code does not know is a kept
    /// block there, a component in the file read again, and the two would differ where the
    /// files do not (test `a_document_with_a_kept_block_compares_as_its_file`).
    pub fn document_tree(
        &mut self,
        document: &Document,
        out: &mut SourceTree,
    ) -> Result<(), SceneError> {
        self.text.clear();
        self.writer.write_text(document, &mut self.text)?;
        self.reader.read(&self.text, out)
    }
}

/// What an entry needs that the comparison writes for it.
#[derive(Clone, Copy, Debug)]
enum Written {
    /// Nothing.
    Nothing,
    /// The versions of a component, before and after, when each side holds it.
    Versions(Option<u32>, Option<u32>),
    /// The key of an entry of a curve, under `curve.`.
    CurveKey,
}

/// The prefix of the key of an entry of the curve of a track.
const CURVE_KEY_PREFIX: &str = "curve.";

/// The field of a move among siblings.
const ORDER: &str = "order";

/// The field of a renaming.
const NAME: &str = "name";

/// The field of the schema directive.
const SCHEMA: &str = "#:schema";

/// The keys of an object an entry of its own reports: its identity pairs it; its name, its
/// parent and its order are a renaming or a move.
const OBJECT_OWN_KEYS: &[&str] = &["id", NAME, PARENT, ORDER];

/// The key of a curve that says its kind.
const CURVE_KIND: &str = "kind";

/// The key of the curve of a track.
const CURVE: &str = "curve";

/// Where a comment of the keys of the header stands.
const HEAD_LABEL: &str = "head";

/// Where a comment of the keys of an object stands.
const KEYS_LABEL: &str = "keys";

/// Where a comment of the metadata of an object stands.
const META_LABEL: &str = "meta";

/// Where a comment after everything stands.
const END_LABEL: &str = "end";

/// The label of an inclusion, a table of the header that names no component.
const INCLUDE_LABEL: &str = "include";

/// The label of a variant.
const VARIANT_LABEL: &str = "variant";

/// The label of an object a delta of a cell removes.
const REMOVED_LABEL: &str = "removed";

/// The visitor of one comparison.
struct Compare<'c, 's> {
    window: DiffWindow,
    report: DiffReport,
    sink: &'s mut dyn FnMut(&DiffEntry<'_>),
    paths: &'c mut TreePaths,
    path_a: &'c mut String,
    path_b: &'c mut String,
    composed: &'c mut String,
    /// The object walked, and whether its paths are written.
    current: Option<ObjectSides>,
    paths_ready: bool,
    /// The track or the variant walked last, while its children (its curve, its overrides),
    /// walked right after it, are.
    owner: Option<Owner>,
}

/// A track or a variant, while its children are walked.
#[derive(Clone, Copy, Debug)]
struct Owner {
    kind: TableKind,
    /// The rank of the first tree that holds it, and its table there: what a curve is named
    /// by.
    rank: usize,
    table: Table,
    /// Whether both trees hold it: otherwise its children count in its own entry.
    both: bool,
}

impl Compare<'_, '_> {
    /// Counts `entry`, and gives it to the sink when the window holds it: the paths of the
    /// object walked written then, once per object.
    fn emit<'t>(&mut self, trees: &[&'t SourceTree], entry: DiffEntry<'t>, written: Written) {
        let index = self.report.total;
        self.report.total += 1;
        if !self.window.holds(index) {
            return;
        }
        self.report.given += 1;
        let mut entry: DiffEntry<'_> = entry;
        let current = self
            .current
            .filter(|current| Some(current.id) == entry.object);
        if let Some(current) = current {
            if !self.paths_ready {
                for (rank, out) in [&mut *self.path_a, &mut *self.path_b]
                    .into_iter()
                    .enumerate()
                {
                    out.clear();
                    if let (Some(tree), Some(Some(node))) =
                        (trees.get(rank), current.nodes.get(rank))
                    {
                        self.paths.write(tree, node, out);
                    }
                }
                self.paths_ready = true;
            }
            entry.path_a = current.nodes[0].map(|_| self.path_a.as_str());
            entry.path_b = current.nodes[1].map(|_| self.path_b.as_str());
        }
        self.composed.clear();
        match written {
            Written::Nothing => {}
            Written::Versions(before, after) => {
                if let Some(before) = before {
                    write_number(before, self.composed);
                }
                let split = self.composed.len();
                if let Some(after) = after {
                    write_number(after, self.composed);
                }
                entry.before = before.and(self.composed.get(..split));
                entry.after = after.and(self.composed.get(split..));
            }
            Written::CurveKey => {
                self.composed.push_str(CURVE_KEY_PREFIX);
                self.composed.push_str(entry.key.unwrap_or_default());
                entry.key = Some(self.composed.as_str());
            }
        }
        (self.sink)(&entry);
    }
}

impl<'t> TreeVisitor<'t> for Compare<'_, '_> {
    fn finish(&mut self, trees: &[&'t SourceTree]) {
        self.tail(trees);
    }

    fn file(&mut self, trees: &[&'t SourceTree]) {
        let (Some(a), Some(b)) = (trees.first(), trees.get(1)) else {
            return;
        };
        if a.schema() != b.schema() {
            let mut entry = DiffEntry::of(DiffEntryKind::HeaderChanged, None);
            entry.field = Some(SCHEMA);
            entry.before = a.schema();
            entry.after = b.schema();
            self.emit(trees, entry, Written::Nothing);
        }
    }

    fn object(&mut self, trees: &[&'t SourceTree], object: &ObjectSides) -> bool {
        self.current = Some(*object);
        self.paths_ready = false;
        self.owner = None;
        let id = Some(object.id);
        let (Some(tree_a), Some(tree_b)) = (trees.first().copied(), trees.get(1).copied()) else {
            return false;
        };
        let (a, b) = match (object.nodes[0], object.nodes[1]) {
            (Some(_), None) => {
                self.emit(
                    trees,
                    DiffEntry::of(DiffEntryKind::ObjectRemoved, id),
                    Written::Nothing,
                );
                return false;
            }
            (None, Some(_)) => {
                self.emit(
                    trees,
                    DiffEntry::of(DiffEntryKind::ObjectAdded, id),
                    Written::Nothing,
                );
                return false;
            }
            (Some(a), Some(b)) => (a, b),
            (None, None) => return false,
        };
        // The canonical texts of the keys, never their decoded forms: an empty name and no
        // name, two texts no reader takes for a parent, differ all the same. A new parent and
        // a new rank are two entries.
        let own = [
            (PARENT, DiffEntryKind::ObjectMoved),
            (ORDER, DiffEntryKind::ObjectMoved),
            (NAME, DiffEntryKind::ObjectRenamed),
        ];
        for (field, kind) in own {
            let (before, after) = (key_value(tree_a, &a, field), key_value(tree_b, &b, field));
            if before != after {
                let mut entry = DiffEntry::of(kind, id);
                entry.field = Some(field);
                entry.before = before;
                entry.after = after;
                self.emit(trees, entry, Written::Nothing);
            }
        }
        true
    }

    fn table(&mut self, trees: &[&'t SourceTree], table: &TableSides<'t>) -> bool {
        let (Some(tree_a), Some(tree_b)) = (trees.first().copied(), trees.get(1).copied()) else {
            return false;
        };
        // The side that holds it, for what names it.
        let Some(held) = held_side(tree_a, tree_b, table) else {
            return false;
        };
        let kind = table.address.kind;
        let a = table.tables[0];
        let b = table.tables[1];
        match kind {
            TableKind::Track | TableKind::Variant => {
                self.owner = Some(Owner {
                    kind,
                    rank: usize::from(a.is_none()),
                    table: held.1,
                    both: a.is_some() && b.is_some(),
                });
            }
            // The curve of a track, the overrides of a variant, one tree holds: in the entry
            // of their owner, added or removed with them.
            TableKind::Curve | TableKind::VariantOverride => {
                if !self.owner.is_some_and(|owner| owner.both) {
                    return false;
                }
            }
            _ => self.owner = None,
        }
        let owner = self.owner_of(trees, kind);
        let object = object_of(table.place);
        // What names the table, looked up only for an entry it reports.
        let named = |kind: DiffEntryKind| {
            let mut entry = name_entry((held.0, &held.1), table, object, owner);
            entry.kind = kind;
            entry
        };
        if comments_differ(
            (tree_a, a.map(|table| Comments::of_table(&table))),
            (tree_b, b.map(|table| Comments::of_table(&table))),
        ) {
            self.emit(
                trees,
                named(DiffEntryKind::CommentChanged),
                Written::Nothing,
            );
        }
        match kind {
            TableKind::Head
            | TableKind::ObjectKeys
            | TableKind::Settings
            | TableKind::Meta
            | TableKind::Other { array: false } => true,
            TableKind::Component => match (a, b) {
                (Some(a), Some(b)) => {
                    if a.version != b.version {
                        let versions = Written::Versions(Some(a.version), Some(b.version));
                        self.emit(trees, named(DiffEntryKind::ComponentMigrated), versions);
                    }
                    true
                }
                (Some(a), None) => {
                    let versions = Written::Versions(Some(a.version), None);
                    self.emit(trees, named(DiffEntryKind::ComponentRemoved), versions);
                    false
                }
                _ => {
                    let versions = Written::Versions(None, Some(held.1.version));
                    self.emit(trees, named(DiffEntryKind::ComponentAdded), versions);
                    false
                }
            },
            TableKind::Kept => {
                let same =
                    matches!((a, b), (Some(a), Some(b)) if tree_a.name(&a) == tree_b.name(&b));
                if !same {
                    let mut named = named(DiffEntryKind::TableChanged);
                    named.before = a.map(|a| tree_a.name(&a));
                    named.after = b.map(|b| tree_b.name(&b));
                    self.emit(trees, named, Written::Nothing);
                }
                false
            }
            _ => match (a, b) {
                (Some(_), Some(_)) => true,
                _ => {
                    let mut named = named(one_sided(kind, a.is_some()));
                    if kind == TableKind::Curve {
                        named.before = a.and_then(|a| shown(tree_a, &a, CURVE_KIND));
                        named.after = b.and_then(|b| shown(tree_b, &b, CURVE_KIND));
                    } else {
                        named.before = a.map(|a| first_value(tree_a, &a));
                        named.after = b.map(|b| first_value(tree_b, &b));
                    }
                    self.emit(trees, named, Written::Nothing);
                    false
                }
            },
        }
    }

    fn entry(&mut self, trees: &[&'t SourceTree], table: &TableSides<'t>, entry: &EntrySides<'t>) {
        let (Some(tree_a), Some(tree_b)) = (trees.first().copied(), trees.get(1).copied()) else {
            return;
        };
        let Some(held) = held_side(tree_a, tree_b, table) else {
            return;
        };
        let kind = table.address.kind;
        let (a, b) = (entry.entries[0], entry.entries[1]);
        let comments = comments_differ(
            (tree_a, a.map(|entry| Comments::of_entry(&entry))),
            (tree_b, b.map(|entry| Comments::of_entry(&entry))),
        );
        let before = a.map(|a| tree_a.value(&a));
        let after = b.map(|b| tree_b.value(&b));
        // The key of an entry of a curve is written under `curve.`, whatever the entry says.
        let keyed = if kind == TableKind::Curve {
            Written::CurveKey
        } else {
            Written::Nothing
        };
        let written = if before == after {
            None
        } else {
            match kind {
                // An entry of its own reports these.
                TableKind::ObjectKeys if OBJECT_OWN_KEYS.contains(&entry.key) => None,
                TableKind::ObjectOverride
                | TableKind::VariantOverride
                | TableKind::Override
                | TableKind::Track
                    if ADDRESS_KEYS.contains(&entry.key) =>
                {
                    None
                }
                _ => Some(keyed),
            }
        };
        if !comments && written.is_none() {
            // Most entries: nothing to name.
            return;
        }
        let owner = self.owner_of(trees, kind);
        let mut named = name_entry((held.0, &held.1), table, object_of(table.place), owner);
        match kind {
            TableKind::Head
            | TableKind::Meta
            | TableKind::ObjectKeys
            | TableKind::Settings
            | TableKind::Component => named.field = Some(entry.key),
            _ => named.key = Some(entry.key),
        }
        if comments {
            named.kind = DiffEntryKind::CommentChanged;
            self.emit(trees, named, keyed);
        }
        if let Some(written) = written {
            named.kind = changed(kind);
            named.before = before;
            named.after = after;
            self.emit(trees, named, written);
        }
    }
}

/// The first of the two trees that holds the table `sides`, with its table: what names it.
fn held_side<'t>(
    tree_a: &'t SourceTree,
    tree_b: &'t SourceTree,
    sides: &TableSides<'_>,
) -> Option<(&'t SourceTree, Table)> {
    match (sides.tables[0], sides.tables[1]) {
        (Some(table), _) => Some((tree_a, table)),
        (None, Some(table)) => Some((tree_b, table)),
        (None, None) => None,
    }
}

/// Whether the comments of an element both trees hold differ.
fn comments_differ(
    (tree_a, a): (&SourceTree, Option<Comments>),
    (tree_b, b): (&SourceTree, Option<Comments>),
) -> bool {
    matches!((a, b), (Some(a), Some(b)) if !a.same_as(tree_a, &b, tree_b))
}

/// The object a table of `place` belongs to.
fn object_of(place: Place) -> Option<StableId> {
    match place {
        Place::Object(id) => Some(id),
        Place::Head | Place::Trailer => None,
    }
}

/// The kind of an entry of a table of `kind` that changed.
fn changed(kind: TableKind) -> DiffEntryKind {
    match kind {
        TableKind::ObjectKeys => DiffEntryKind::ObjectKeyChanged,
        TableKind::Component => DiffEntryKind::FieldChanged,
        TableKind::ObjectOverride | TableKind::VariantOverride | TableKind::Override => {
            DiffEntryKind::OverrideChanged
        }
        TableKind::Track | TableKind::Curve => DiffEntryKind::TrackChanged,
        TableKind::Meta => DiffEntryKind::MetaChanged,
        TableKind::Settings => DiffEntryKind::SettingsChanged,
        TableKind::Head | TableKind::Include | TableKind::Variant | TableKind::Removed => {
            DiffEntryKind::HeaderChanged
        }
        TableKind::Other { .. } | TableKind::Kept => DiffEntryKind::TableChanged,
    }
}

/// The kind of a table of `kind` only one tree holds: the first (`removed`) or the second.
fn one_sided(kind: TableKind, removed: bool) -> DiffEntryKind {
    match (kind, removed) {
        (TableKind::ObjectOverride | TableKind::VariantOverride | TableKind::Override, true) => {
            DiffEntryKind::OverrideRemoved
        }
        (TableKind::ObjectOverride | TableKind::VariantOverride | TableKind::Override, false) => {
            DiffEntryKind::OverrideAdded
        }
        (TableKind::Track, true) => DiffEntryKind::TrackRemoved,
        (TableKind::Track, false) => DiffEntryKind::TrackAdded,
        _ => changed(kind),
    }
}

/// An entry about the table `table` of `tree`: what names it filled in; a curve named by
/// the track that owns it.
fn name_entry<'t>(
    (tree, table): (&'t SourceTree, &Table),
    sides: &TableSides<'t>,
    object: Option<StableId>,
    owner: Option<(&'t SourceTree, Table)>,
) -> DiffEntry<'t> {
    let kind = sides.address.kind;
    // The walk names an override of a variant by its variant first.
    let variant = sides.address.name(0);
    let mut entry = DiffEntry::of(DiffEntryKind::TableChanged, object);
    match kind {
        TableKind::Settings | TableKind::Component | TableKind::Other { .. } => {
            entry.component = Some(tree.name(table));
        }
        // The walk names a block kept by its header line.
        TableKind::Kept => entry.component = Some(sides.address.name(0)),
        TableKind::ObjectOverride | TableKind::Override | TableKind::Track => {
            address(tree, table, &mut entry);
        }
        // An entry of the curve gives its own key (`curve.<key>`) in place of this one.
        TableKind::Curve => {
            if let Some((tree, track)) = owner {
                address(tree, &track, &mut entry);
            }
            entry.key = Some(CURVE);
        }
        TableKind::VariantOverride => {
            address(tree, table, &mut entry);
            entry.variant = Some(variant);
        }
        // A table that names no component: its label, so that an entry says where it stands.
        TableKind::Include => {
            entry.component = Some(INCLUDE_LABEL);
            entry.target = shown(tree, table, INCLUDE_DOCUMENT);
        }
        TableKind::Variant => {
            entry.component = Some(VARIANT_LABEL);
            entry.target = shown(tree, table, VARIANT_NAME);
        }
        TableKind::Removed => {
            entry.component = Some(REMOVED_LABEL);
            entry.target = shown(tree, table, TARGET);
        }
        TableKind::Head => entry.component = Some(HEAD_LABEL),
        TableKind::ObjectKeys => entry.component = Some(KEYS_LABEL),
        TableKind::Meta => entry.component = Some(META_LABEL),
    }
    entry
}

/// The target, component and field of an override or a track, decoded.
fn address<'t>(tree: &'t SourceTree, table: &Table, entry: &mut DiffEntry<'t>) {
    entry.target = shown(tree, table, TARGET);
    entry.component = shown(tree, table, COMPONENT);
    entry.field = shown(tree, table, FIELD);
}

/// The decoded text of the entry `key` of `table`, or its canonical value when it is no text.
fn shown<'t>(tree: &'t SourceTree, table: &Table, key: &str) -> Option<&'t str> {
    let entry = tree.entry(table, key)?;
    Some(tree.text(entry).unwrap_or_else(|| tree.value(entry)))
}

/// The value of the first entry of `table` that is not a key of an address (`target`,
/// `component`, `field`): what an override, an inclusion, a variant added or removed shows —
/// for an inclusion or a variant, the key that names it — its other keys not listed (as an
/// object added is one entry, its components not listed).
fn first_value<'t>(tree: &'t SourceTree, table: &Table) -> &'t str {
    tree.entries(table)
        .iter()
        .find(|entry| !ADDRESS_KEYS.contains(&tree.key(entry)))
        .or_else(|| tree.entries(table).first())
        .map_or("", |entry| tree.value(entry))
}

/// The value of the key `key` of `object`, in canonical text.
fn key_value<'t>(tree: &'t SourceTree, object: &ObjectNode, key: &str) -> Option<&'t str> {
    let keys = tree
        .tables(object)
        .first()
        .filter(|table| table.kind == TableKind::ObjectKeys)?;
    tree.entry(keys, key).map(|entry| tree.value(entry))
}

/// Writes `number` in decimal into `out`.
fn write_number(number: u32, out: &mut String) {
    use core::fmt::Write as _;
    // Writing into a `String` cannot fail.
    let _ = write!(out, "{number}");
}

/// The comments of an element: those on the lines before it, the one that ends its line.
#[derive(Clone, Copy, Debug)]
struct Comments {
    leading: (u32, u32),
    trailing: u32,
}

impl Comments {
    fn of_table(table: &Table) -> Self {
        Self {
            leading: table.leading,
            trailing: table.trailing,
        }
    }

    fn of_entry(entry: &Entry) -> Self {
        Self {
            leading: entry.leading,
            trailing: entry.trailing,
        }
    }

    /// Whether these comments of `tree` read as `other` of `other_tree`.
    fn same_as(&self, tree: &SourceTree, other: &Self, other_tree: &SourceTree) -> bool {
        tree.comment(self.trailing) == other_tree.comment(other.trailing)
            && tree
                .comment_range(self.leading)
                .eq(other_tree.comment_range(other.leading))
    }
}

impl Compare<'_, '_> {
    /// The track a curve of `kind` belongs to, with its tree; `None` for another kind.
    fn owner_of<'t>(
        &self,
        trees: &[&'t SourceTree],
        kind: TableKind,
    ) -> Option<(&'t SourceTree, Table)> {
        let owner = self
            .owner
            .filter(|owner| kind == TableKind::Curve && owner.kind == TableKind::Track)?;
        trees.get(owner.rank).map(|tree| (*tree, owner.table))
    }

    /// Reports the comments after everything that differ.
    fn tail(&mut self, trees: &[&SourceTree]) {
        if let (Some(a), Some(b)) = (trees.first(), trees.get(1))
            && !a.tail_comments().eq(b.tail_comments())
        {
            let mut entry = DiffEntry::of(DiffEntryKind::CommentChanged, None);
            entry.component = Some(END_LABEL);
            self.emit(trees, entry, Written::Nothing);
        }
    }
}
