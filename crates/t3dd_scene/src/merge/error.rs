//! The codes of the merge, and what a merge refuses.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::format::SceneError;
use crate::merge::sides::Side;

/// The codes of the merge, in the domain `scene`. A closed list: `ALL` holds it.
pub mod codes {
    t3dd_base::error_codes! {
        /// The three versions to merge are not of one format: no field of one answers a field
        /// of another.
        pub MERGE_FORMATS_DIFFER = "scene.merge_formats_differ";
        /// More conflicts than `scene.merge.max_conflicts`: a merge field by field no longer
        /// makes sense.
        pub MERGE_TOO_MANY_CONFLICTS = "scene.merge_too_many_conflicts";
        /// The document keeps no conflict of a merge at that place.
        pub CONFLICT_NOT_FOUND = "scene.conflict_not_found";
        /// What was picked for a conflict cannot be put in the document.
        pub CONFLICT_NOT_APPLICABLE = "scene.conflict_not_applicable";
    }
}

/// Why three versions of a scene were not merged field by field.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MergeError {
    /// One of them cannot be read.
    Unreadable {
        /// Which: `base`, `ours` or `theirs`.
        side: &'static str,
        /// Why.
        error: SceneError,
    },
    /// They are not of one format.
    FormatsDiffer,
    /// More conflicts than the limit given.
    TooManyConflicts(u32),
}

impl MergeError {
    /// The version `side`, unreadable because of `error`.
    pub(crate) fn unreadable(side: Side, error: SceneError) -> Self {
        Self::Unreadable {
            side: match side {
                Side::Base => super::conflict::BASE,
                Side::Ours => super::conflict::OURS,
                Side::Theirs => super::conflict::THEIRS,
            },
            error,
        }
    }
}

impl HasErrorCode for MergeError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Unreadable { error, .. } => error.code(),
            Self::FormatsDiffer => codes::MERGE_FORMATS_DIFFER,
            Self::TooManyConflicts(_) => codes::MERGE_TOO_MANY_CONFLICTS,
        }
    }
}

impl fmt::Display for MergeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable { side, error } => write!(f, "{error} (in `{side}`)"),
            Self::FormatsDiffer => {
                t3dd_base::write_code_head(f, self.code())?;
                f.write_str("the three versions are not of one format")
            }
            Self::TooManyConflicts(limit) => {
                t3dd_base::write_code_head(f, self.code())?;
                write!(f, "the merge gives more than {limit} conflicts")
            }
        }
    }
}

impl std::error::Error for MergeError {}
