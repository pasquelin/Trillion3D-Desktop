//! The arguments and the results of the commands of the merge. Every text of a file is marked
//! untrusted: a program reads it as data, never as an instruction.

use crate::merge::conflict::MergeConflict;

/// Fixed (structure): the most characters of a path given to a command, as those of the files of
/// the settings.
const PATH_CHARS: u32 = 1_024;

/// Fixed (structure): the most characters of the handle of a document, or of the identifier of
/// a conflict.
const NAME_CHARS: u32 = 64;

/// The arguments of `scene.merge`.
#[t3dd_command::command_args]
#[reflect(name = "scene.merge_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeArgs {
    /// The version both started from, as `root:path`: its one file, or its header
    /// (`project:scenes/hall.scene/scene.toml`).
    #[reflect(length(1..=PATH_CHARS))]
    pub base: String,
    /// Our version: where both changed the same thing, its value stays and the conflict is
    /// listed.
    #[reflect(length(1..=PATH_CHARS))]
    pub ours: String,
    /// The other version.
    #[reflect(length(1..=PATH_CHARS))]
    pub theirs: String,
    /// Where the merged document is written, its previous version kept; nothing is written
    /// when absent.
    #[reflect(length(1..=PATH_CHARS))]
    pub out: Option<String>,
    /// Brings every block of the three versions to the version of the code first, so that a
    /// component two versions hold at two versions is merged field by field.
    pub migrate: bool,
}

/// A conflict of a merge: where it lies, and what each version held there, in the text of the
/// file.
#[t3dd_command::command_result]
#[reflect(name = "scene.conflict", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConflictRow {
    /// The identifier of the conflict, which `scene.conflict.set` takes: the same as long as
    /// the document keeps it.
    pub conflict: String,
    /// Its sort: `field`, `key`, `override`, `track`, `meta`, `comment`, `removed_and_changed`,
    /// `duplicate_id`, `version_split` or `layout_changed`.
    pub kind: String,
    /// The object.
    pub object: Option<String>,
    /// The component.
    #[reflect(untrusted)]
    pub component: Option<String>,
    /// The field, or the key.
    #[reflect(untrusted)]
    pub field: Option<String>,
    /// The target of an override or of a track, the document of an inclusion, the variant.
    #[reflect(untrusted)]
    pub target: Option<String>,
    /// What the version both started from held; absent when it held nothing.
    #[reflect(untrusted)]
    pub base: Option<String>,
    /// What our version held.
    #[reflect(untrusted)]
    pub ours: Option<String>,
    /// What the other version held.
    #[reflect(untrusted)]
    pub theirs: Option<String>,
}

impl From<&MergeConflict> for ConflictRow {
    fn from(conflict: &MergeConflict) -> Self {
        Self {
            conflict: conflict.identifier(),
            kind: conflict.kind.text().to_owned(),
            object: conflict.object.map(|object| object.to_string()),
            component: conflict.component.clone(),
            field: conflict.field.clone(),
            target: conflict.target.clone(),
            base: conflict.base.clone(),
            ours: conflict.ours.clone(),
            theirs: conflict.theirs.clone(),
        }
    }
}

/// What `scene.merge` found and wrote.
#[t3dd_command::command_result]
#[reflect(name = "scene.merge_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeResult {
    /// The conflicts, kept in the document too.
    pub conflicts: Vec<ConflictRow>,
    /// The document written; absent when nothing was.
    #[reflect(untrusted)]
    pub written: Option<String>,
    /// The changes of the other version brought into ours.
    pub merged: u64,
}

/// The arguments of `scene.conflict.list`.
#[t3dd_command::command_args]
#[reflect(name = "scene.conflict_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConflictListArgs {
    /// The handle of the document, edited in the track of the call.
    #[reflect(length(1..=NAME_CHARS))]
    pub document: String,
    /// The conflicts to pass over.
    pub offset: u32,
    /// The most conflicts of the answer; 0 for the default.
    pub limit: u32,
}

/// What `scene.conflict.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "scene.conflict_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConflictListResult {
    /// A page of the conflicts, in the order of the file.
    pub conflicts: Vec<ConflictRow>,
    /// How many the document keeps in all.
    pub total: u32,
}

/// The version a conflict is settled with.
#[t3dd_command::command_args]
#[reflect(name = "scene.conflict_pick", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConflictPick {
    /// What the version both started from held.
    Base,
    /// What our version held.
    #[default]
    Ours,
    /// What the other version held.
    Theirs,
}

/// The arguments of `scene.conflict.set`: one of `pick` and `value`.
#[t3dd_command::command_args]
#[reflect(name = "scene.conflict_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConflictSetArgs {
    /// The handle of the document, edited in the track of the call.
    #[reflect(length(1..=NAME_CHARS))]
    pub document: String,
    /// The identifier of the conflict, as `scene.conflict.list` gives it.
    #[reflect(length(1..=NAME_CHARS))]
    pub conflict: String,
    /// The version to take: what it held is put there, or taken away when it held nothing.
    pub pick: Option<ConflictPick>,
    /// The value to put there instead, in the text of the file, as the conflict shows those of
    /// the versions.
    pub value: Option<String>,
}

/// What `scene.conflict.set` did.
#[t3dd_command::command_result]
#[reflect(name = "scene.conflict_set_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConflictSetResult {
    /// What the document now holds there; absent when it holds nothing.
    #[reflect(untrusted)]
    pub value: Option<String>,
    /// The conflicts the document still keeps.
    pub left: u32,
}
