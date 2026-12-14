//! The identities of objects: drawn and derived stable identities, references to an object,
//! names and paths, order keys.
//!
//! Written by the lot scene-L2 (docs/design/scene.md §3.8, §3.9, §3.22.2).
//!
//! - **Drawn** identities come from the source of identities of the command context
//!   (`t3dd_base::IdSource`): a session seed and a rank, never a clock; replaying a script
//!   from the same seed gives the same identities. The module keeps no source of its own.
//! - **Derived** identities (`derived_id`) are the hash of a chain of instances and an origin,
//!   the same on every machine, never written in a source file.
//! - A **reference** (`ObjectRef`) is an identity, a readable path, or the handle of an entity.
//! - A **path** is computed from the names, never stored; the **stable path** of an element of
//!   a screen is its chain of identities, which neither a rename nor a reorder changes.
//! - The **order** of siblings is one key per child (`order_key_between`).

mod derive;
mod order;
mod path;
mod reference;

pub use derive::derived_id;
pub use order::{OrderPlacement, is_order_key, order_key_between};
pub use path::{PathSegments, path_segments, segment_is, write_segment};
pub use reference::ObjectRef;

use t3dd_base::{BaseError, ErrorCode, HasErrorCode};

/// The codes of the lookups of an object.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// A path that names several objects: their count is given, and `find_path` lists
        /// them, for the answer of a command to name their identities.
        pub AMBIGUOUS_PATH = "scene.ambiguous_path"
    );
    t3dd_base::error_code!(
        /// A reference that names no object of the document.
        pub OBJECT_NOT_FOUND = "scene.object_not_found"
    );

    /// Every code of the lookups.
    pub static ALL: &[&ErrorCode] = &[&AMBIGUOUS_PATH, &OBJECT_NOT_FOUND];
}

/// Why a reference names no single object.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LookupError {
    /// No object answers it.
    NotFound,
    /// Several objects answer a path: `count` of them, which `find_path` gives.
    Ambiguous {
        /// How many.
        count: u32,
    },
    /// The text is no reference.
    Invalid(BaseError),
}

impl HasErrorCode for LookupError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::NotFound => codes::OBJECT_NOT_FOUND,
            Self::Ambiguous { .. } => codes::AMBIGUOUS_PATH,
            Self::Invalid(error) => error.code(),
        }
    }
}

impl core::fmt::Display for LookupError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.code().as_str())?;
        f.write_str(t3dd_base::CODE_SEPARATOR)?;
        match self {
            Self::NotFound => f.write_str("no object of the document answers the reference"),
            Self::Ambiguous { count } => write!(
                f,
                "the path names {count} objects: name one by its identity"
            ),
            Self::Invalid(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for LookupError {}
