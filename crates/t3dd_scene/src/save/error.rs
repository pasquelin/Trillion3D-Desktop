//! The codes of the saving, and what a save refuses.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_command::CommandError;
use t3dd_command::persist::StoragePath;

use crate::format::SceneError;

/// The codes of the saving (docs/design/scene.md §9, « Signalements »). A closed list: `ALL`
/// holds it. A file changed by another tool since it was read is refused with the general
/// code of a conflict, `command.conflict`, as the design writes it (§3.13).
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// A list of a component longer than `scene.inline_array.max_values`, met while a save
        /// writes: the save is refused, the type and the field named; the same data goes in a
        /// binary file named by an asset identity.
        pub HEAVY_INLINE_REFUSED = "scene.heavy_inline_refused"
    );

    t3dd_base::error_code!(
        /// A document with unsaved changes asked to be read again or closed: refused, nothing
        /// lost; `scene.changes.clear` drops the changes, `scene.save` keeps them.
        pub UNSAVED_CHANGES = "scene.unsaved_changes"
    );

    /// Every code of the saving.
    pub static ALL: &[&ErrorCode] = &[&HEAVY_INLINE_REFUSED, &UNSAVED_CHANGES];
}

/// What a save refuses.
#[derive(Clone, PartialEq, Debug)]
pub enum SaveError {
    /// `scene.heavy_inline_refused`: a list longer than the bound, in the component of an
    /// object.
    HeavyInline {
        /// The stable name of the type of the component.
        type_name: &'static str,
        /// The field of the component that holds the list, at the top of the component.
        field: &'static str,
        /// The count of items of the list.
        count: u64,
        /// The bound, `scene.inline_array.max_values`.
        most: u32,
    },
    /// `command.conflict`: the file no longer holds what was read or written last; another
    /// tool changed it. The save writes nothing; `overwrite` passes over it, the other version
    /// going to the common store of copies.
    FileChanged(StoragePath),
    /// `command.invalid_arguments`: a document that has no file yet and is saved without a
    /// path; `scene.save_as` gives one.
    NoPath,
    /// `command.invalid_arguments`: the path of the document gives no path for one of its
    /// files (a shard beside its header): the header named.
    BadPath(StoragePath),
    /// `scene.unsaved_changes`: a reload of a document that has unsaved changes, or that
    /// changed while it was read again.
    UnsavedChanges,
    /// `backup.unknown_copy`: no kept copy of that rank for the file; for a document in shards,
    /// the copies are taken by groups, which the common store of copies does not name yet.
    UnknownCopy {
        /// The rank asked, 1 the most recent.
        rank: u32,
        /// A document in shards.
        in_shards: bool,
    },
    /// The writer refused a value, with its own code (`scene.value_unwritable`).
    Write(SceneError),
    /// The snapshot refused a value of the document, with its own code.
    Snapshot(crate::document::DocumentError),
    /// The storage refused, with the code of the mechanism of the files (`command.io_failed`,
    /// `persist.*`).
    Storage(CommandError),
}

impl From<SceneError> for SaveError {
    fn from(error: SceneError) -> Self {
        Self::Write(error)
    }
}

impl From<crate::document::DocumentError> for SaveError {
    fn from(error: crate::document::DocumentError) -> Self {
        Self::Snapshot(error)
    }
}

impl From<CommandError> for SaveError {
    fn from(error: CommandError) -> Self {
        Self::Storage(error)
    }
}

impl SaveError {
    /// The stable code.
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::HeavyInline { .. } => codes::HEAVY_INLINE_REFUSED,
            Self::FileChanged(_) => t3dd_command::codes::CONFLICT,
            Self::NoPath | Self::BadPath(_) => t3dd_command::codes::INVALID_ARGUMENTS,
            Self::UnsavedChanges => codes::UNSAVED_CHANGES,
            Self::UnknownCopy { .. } => t3dd_command::codes::UNKNOWN_COPY,
            Self::Write(error) => error.code(),
            Self::Snapshot(error) => error.code(),
            Self::Storage(error) => error.code(),
        }
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HeavyInline {
                type_name,
                field,
                count,
                most,
            } => {
                t3dd_base::write_code_head(f, self.code())?;
                write!(
                    f,
                    "the field {field} of {type_name} holds {count} values, more than \
                     scene.inline_array.max_values ({most}): heavy data goes in a binary file \
                     named by an asset identity"
                )
            }
            Self::FileChanged(path) => {
                t3dd_base::write_code_head(f, self.code())?;
                write!(
                    f,
                    "the file {} changed since it was opened: save with overwrite (the other \
                     version kept), save under another path (scene.save_as), or drop the changes \
                     (scene.changes.clear) and read it again (scene.reload)",
                    path.to_text()
                )
            }
            Self::BadPath(path) => {
                t3dd_base::write_code_head(f, self.code())?;
                write!(
                    f,
                    "the header {} gives no path for the files of its shards (objects/ beside \
                     it): save the document under another path (scene.save_as)",
                    path.to_text()
                )
            }
            Self::NoPath => {
                t3dd_base::write_code_head(f, self.code())?;
                f.write_str("the document has no file yet: save it under a path (scene.save_as)")
            }
            Self::UnsavedChanges => {
                t3dd_base::write_code_head(f, self.code())?;
                f.write_str(
                    "the document has unsaved changes: save them (scene.save) or drop them \
                     (scene.changes.clear) first",
                )
            }
            Self::UnknownCopy { rank, in_shards } => {
                t3dd_base::write_code_head(f, self.code())?;
                if *in_shards {
                    f.write_str(
                        "the copies of a document in shards are taken by groups of its shards, \
                         which the store of copies does not name yet",
                    )
                } else {
                    write!(
                        f,
                        "no kept copy of rank {rank} for the file of the document; see backup.list"
                    )
                }
            }
            Self::Write(error) => write!(f, "{error}"),
            Self::Snapshot(error) => write!(f, "{error}"),
            Self::Storage(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for SaveError {}
