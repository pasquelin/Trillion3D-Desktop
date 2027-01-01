//! The conflicts of a merge, as data: what each names, what each side held, and the table
//! `[[merge_conflict]]` that keeps it in the document.

use t3dd_base::StableId;
#[cfg(feature = "engine")]
use t3dd_collections::ContentHasher;

use crate::diff::tree::{CONFLICT_KIND, CONFLICT_OBJECT, MERGE_CONFLICT_PATH, is_merge_conflict};
use crate::format::syntax::tree::{COMPONENT, FIELD, TARGET};
use crate::format::syntax::{SourceTree, Table, TableKind};

/// The component a conflict names for the metadata of an object, which has no type.
pub const META_COMPONENT: &str = "meta";

/// The component a conflict names for an inclusion of the header; its target is the document.
pub const INCLUDE_COMPONENT: &str = "include";

/// The component a conflict names for a variant of the header; its target is the variant.
pub const VARIANT_COMPONENT: &str = "variant";

/// The component a conflict names for an object a cell delta removes; its target is the object.
pub const REMOVED_COMPONENT: &str = "removed";

/// The component a conflict names for what belongs to the whole file: the schema directive
/// (field `schema`) and the comments that end it (field `end`).
pub const FILE_COMPONENT: &str = "file";

/// The field of `FILE_COMPONENT` that names the schema directive.
pub(crate) const FILE_SCHEMA: &str = "schema";

/// The field of `FILE_COMPONENT` that names the comments after everything.
pub(crate) const FILE_END: &str = "end";

/// What comes before the name of a table of settings in the component of its conflicts
/// (`settings.values`).
pub const SETTINGS_PREFIX: &str = "settings.";

/// What joins the variant and the target of one of its overrides, in the target of a conflict.
pub const VARIANT_SEPARATOR: char = '/';

/// Fixed (format): the key of a conflict that holds what the version both started from said.
pub(crate) const BASE: &str = "base";

/// Fixed (format): the key of a conflict that holds what our version said.
pub(crate) const OURS: &str = "ours";

/// Fixed (format): the key of a conflict that holds what the other version said.
pub(crate) const THEIRS: &str = "theirs";

/// Fixed (structure): the characters of the identifier of a conflict: 64 bits of its hash in
/// hexadecimal, far more than the conflicts of a document need to differ.
#[cfg(feature = "engine")]
const IDENTIFIER_CHARS: usize = 16;

/// The sort of a conflict (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.19).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ConflictKind {
    /// A field of a component, or a scene setting.
    Field,
    /// A key of an object, of the header or of one of its tables.
    Key,
    /// An override, of an instance, of a variant or of a cell delta.
    Override,
    /// A track, with its curve.
    Track,
    /// An entry of the metadata of an object.
    Meta,
    /// A comment: listed, and never a reason to stop.
    Comment,
    /// Something one side removed and the other changed: kept, as changed.
    RemovedAndChanged,
    /// Two new objects of one identity, different; or an identity a file holds twice.
    DuplicateId,
    /// A component at two versions, changed on both sides.
    VersionSplit,
    /// The layout of the file (`layout`, `shards`) changed: to be merged again on the whole
    /// documents, by `scene.merge`.
    LayoutChanged,
}

impl ConflictKind {
    /// Every kind, in the order of their declaration.
    pub const ALL: &[Self] = &[
        Self::Field,
        Self::Key,
        Self::Override,
        Self::Track,
        Self::Meta,
        Self::Comment,
        Self::RemovedAndChanged,
        Self::DuplicateId,
        Self::VersionSplit,
        Self::LayoutChanged,
    ];

    /// The text of the kind, in the document and in the result of the commands.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Field => "field",
            Self::Key => "key",
            Self::Override => "override",
            Self::Track => "track",
            Self::Meta => "meta",
            Self::Comment => "comment",
            Self::RemovedAndChanged => "removed_and_changed",
            Self::DuplicateId => "duplicate_id",
            Self::VersionSplit => "version_split",
            Self::LayoutChanged => "layout_changed",
        }
    }

    /// Reads the text of a kind.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.text() == text)
    }

    /// Whether a conflict of this kind stops the merge until a person settles it: every one
    /// but a comment.
    pub const fn blocks(self) -> bool {
        !matches!(self, Self::Comment)
    }
}

/// What a conflict names, and what each side held there, in TOML text as the document writes
/// it; `None` where a side holds nothing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MergeConflict {
    /// The sort of the conflict.
    pub kind: ConflictKind,
    /// The object it lies in; `None` outside any object.
    pub object: Option<StableId>,
    /// The stable type name of the component; for what is no component, one of the names of
    /// this module (`META_COMPONENT`, `INCLUDE_COMPONENT`…).
    pub component: Option<String>,
    /// The field, or the key; `None` for the whole.
    pub field: Option<String>,
    /// The target of an override or of a track, the document of an inclusion, the variant.
    pub target: Option<String>,
    /// What the version both started from held.
    pub base: Option<String>,
    /// What our version held.
    pub ours: Option<String>,
    /// What the other version held.
    pub theirs: Option<String>,
}

/// What names the place of a conflict: its kind, its object, its component, its field, its target.
pub(crate) type ConflictPlace<'a> = (
    ConflictKind,
    Option<StableId>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
);

impl MergeConflict {
    /// Whether `other` lies at the same place: same kind, object, component, field and target.
    pub fn same_place(&self, other: &Self) -> bool {
        self.place() == other.place()
    }

    /// What names the place of the conflict.
    pub(crate) fn place(&self) -> ConflictPlace<'_> {
        (
            self.kind,
            self.object,
            self.component.as_deref(),
            self.field.as_deref(),
            self.target.as_deref(),
        )
    }

    /// The identifier of the conflict: a hash of its place, the same as long as the document
    /// keeps it, whatever the conflicts around it become.
    #[cfg(feature = "engine")]
    pub fn identifier(&self) -> String {
        let mut hasher = ContentHasher::new();
        hasher.update(self.kind.text().as_bytes());
        let object = self.object.map(|object| object.to_string());
        for part in [&object, &self.component, &self.field, &self.target] {
            // What is absent is not what is empty, and a part never runs into the next.
            hasher.update(&[u8::from(part.is_some())]);
            let part = part.as_deref().unwrap_or_default();
            hasher.update(&t3dd_base::saturated_u32(part.len()).to_le_bytes());
            hasher.update(part.as_bytes());
        }
        let mut text = hasher.finish().to_string();
        text.truncate(IDENTIFIER_CHARS);
        text
    }

    /// The conflict the table `table` of `tree` keeps; `None` for a table that keeps none, or
    /// whose kind or object is not one this version reads.
    pub fn of_table(tree: &SourceTree, table: &Table) -> Option<Self> {
        if !is_merge_conflict(tree, table) {
            return None;
        }
        let text = |key: &str| tree.entry(table, key).and_then(|entry| tree.text(entry));
        let owned = |key: &str| text(key).map(str::to_owned);
        let object = match text(CONFLICT_OBJECT) {
            Some(written) => Some(StableId::parse(written).ok()?),
            None => None,
        };
        Some(Self {
            kind: ConflictKind::parse(text(CONFLICT_KIND)?)?,
            object,
            component: owned(COMPONENT),
            field: owned(FIELD),
            target: owned(TARGET),
            base: owned(BASE),
            ours: owned(OURS),
            theirs: owned(THEIRS),
        })
    }

    /// Writes the conflict as the next table of the current section of `tree`.
    pub(crate) fn push(&self, tree: &mut SourceTree) {
        tree.begin_table(TableKind::Other { array: true }, MERGE_CONFLICT_PATH, 0);
        tree.push_text(CONFLICT_KIND, self.kind.text());
        if let Some(object) = self.object {
            tree.push_text(CONFLICT_OBJECT, &object.to_string());
        }
        for (key, text) in [
            (COMPONENT, &self.component),
            (FIELD, &self.field),
            (TARGET, &self.target),
            (BASE, &self.base),
            (OURS, &self.ours),
            (THEIRS, &self.theirs),
        ] {
            if let Some(text) = text {
                tree.push_text(key, text);
            }
        }
    }
}

/// The conflicts `tree` keeps, in the order of the file.
pub fn conflicts_of(tree: &SourceTree) -> Vec<MergeConflict> {
    tree.trailer_tables()
        .iter()
        .filter_map(|table| MergeConflict::of_table(tree, table))
        .collect()
}
