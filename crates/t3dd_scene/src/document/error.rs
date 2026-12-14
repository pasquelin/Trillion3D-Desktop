//! The codes of the document, and what a change of the document refuses.

use core::fmt;

use t3dd_base::{BaseError, ErrorCode, HasErrorCode, StableId};
use t3dd_ecs::EcsError;

/// The codes of the document: what its reading says (each goes out by its channel,
/// docs/design/scene.md §9, the table of the reports), and what its changes refuse.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// A warning of an opening: an identity twice in a document, both blocks kept, the
        /// first projected, both read only. A change that would add an identity already there
        /// is an error of its own, `command.id_conflict`.
        pub OBJECT_ID_DUPLICATE = "scene.object_id_duplicate"
    );
    t3dd_base::error_code!(
        /// A reference to an object absent from the document (a parent, a field `entity_ref`):
        /// the identity kept as it is, projected as a dangling reference.
        pub REFERENCE_DANGLING = "scene.reference_dangling"
    );
    t3dd_base::error_code!(
        /// A literal text in a field of a screen that holds a key of text: kept as it is, not
        /// projected.
        pub LITERAL_TEXT_REFUSED = "scene.literal_text_refused"
    );
    t3dd_base::error_code!(
        /// A change of an object the document holds read only (an identity twice).
        pub READ_ONLY = "scene.read_only"
    );
    t3dd_base::error_code!(
        /// A slot of an object removed since.
        pub OBJECT_STALE = "scene.object_stale"
    );
    t3dd_base::error_code!(
        /// A parent that would make an object its own ancestor.
        pub HIERARCHY_CYCLE = "scene.hierarchy_cycle"
    );
    t3dd_base::error_code!(
        /// A place among siblings that does not hold: the sibling given (`after`) is not a
        /// child of the parent given, or the order key does not sort right after it.
        pub ORDER_ANCHOR_INVALID = "scene.order_anchor_invalid"
    );
    t3dd_base::error_code!(
        /// A parent written for an object the document projects as a root, that the document
        /// itself holds: such a parent is the object's own, by `move_object`, not a parent
        /// written (amendment 16 point 10).
        pub PARENT_HELD_BY_DOCUMENT = "scene.parent_held_by_document"
    );

    t3dd_base::error_code!(
        /// An order key read outside the alphabet `0-9A-Za-z`: kept as it is, a sibling still
        /// finds a key next to it; a warning, never an error of the reading.
        pub ORDER_KEY_UNUSUAL = "scene.order_key_unusual"
    );
    t3dd_base::error_code!(
        /// A key of source longer than `scene.source_key.max_bytes`: kept as it is; a warning,
        /// never an error of the reading.
        pub SOURCE_KEY_TOO_LONG = "scene.source_key_too_long"
    );

    /// Every code of the documents.
    pub static ALL: &[&ErrorCode] = &[
        &ORDER_KEY_UNUSUAL,
        &SOURCE_KEY_TOO_LONG,
        &OBJECT_ID_DUPLICATE,
        &REFERENCE_DANGLING,
        &LITERAL_TEXT_REFUSED,
        &READ_ONLY,
        &OBJECT_STALE,
        &HIERARCHY_CYCLE,
        &ORDER_ANCHOR_INVALID,
        &PARENT_HELD_BY_DOCUMENT,
    ];
}

/// What a change of the document refuses. Small and `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DocumentError {
    /// `scene.object_stale`: the slot names an object removed since.
    Stale,
    /// `command.id_conflict`: the identity is already an object of the document.
    IdTaken(StableId),
    /// `scene.read_only`: the object is read only (its identity is twice in the document).
    ReadOnly,
    /// `scene.hierarchy_cycle`: the object would become its own ancestor.
    Cycle,
    /// `scene.order_anchor_invalid`: the sibling given is not a child of the parent given, or
    /// the order key does not sort right after it (`order_key_for` makes a key that does).
    OrderAnchor,
    /// `scene.parent_held_by_document`: the parent written for a root is an object of the
    /// document.
    ParentHeldByDocument(StableId),
    /// A refusal of the world's types or columns, with its own code.
    Ecs(EcsError),
    /// `base.text_invalid`: a text of a form the document refuses (an order key outside its
    /// digits).
    Text(BaseError),
    /// `scene.value_unwritable`: a writing the document cannot make — an override rewritten
    /// into a removal, a value whose reference cannot be given another object; nothing is
    /// changed.
    Unwritable,
}

impl From<EcsError> for DocumentError {
    fn from(error: EcsError) -> Self {
        Self::Ecs(error)
    }
}

impl HasErrorCode for DocumentError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Stale => codes::OBJECT_STALE,
            // Refused as a command is: the general code of an identifier already taken.
            Self::IdTaken(_) => t3dd_command::codes::ID_CONFLICT,
            Self::ReadOnly => codes::READ_ONLY,
            Self::Cycle => codes::HIERARCHY_CYCLE,
            Self::OrderAnchor => codes::ORDER_ANCHOR_INVALID,
            Self::ParentHeldByDocument(_) => codes::PARENT_HELD_BY_DOCUMENT,
            Self::Ecs(error) => error.code(),
            Self::Text(error) => error.code(),
            Self::Unwritable => crate::format::codes::VALUE_UNWRITABLE,
        }
    }
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code().as_str())?;
        f.write_str(t3dd_base::CODE_SEPARATOR)?;
        match self {
            Self::Stale => f.write_str("the object was removed from the document"),
            Self::IdTaken(id) => write!(f, "the identity {id} is already an object"),
            Self::ReadOnly => {
                f.write_str("the object is read only: its identity is twice in the document")
            }
            Self::Cycle => f.write_str("the object would become its own ancestor"),
            Self::OrderAnchor => f.write_str(
                "the place does not hold: the sibling is not a child of that parent, or the \
                 order key does not sort right after it",
            ),
            Self::ParentHeldByDocument(id) => write!(
                f,
                "{id} is an object of the document: an object goes under it by a move, not by a \
                 parent written"
            ),
            Self::Ecs(error) => write!(f, "{error}"),
            Self::Text(error) => write!(f, "{error}"),
            Self::Unwritable => f.write_str(
                "the document cannot make that writing: an override rewritten into a removal, \
                 or a reference its value cannot take; nothing was changed",
            ),
        }
    }
}

impl std::error::Error for DocumentError {}
