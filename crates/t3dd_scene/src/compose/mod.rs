//! Compositions: instances, overrides, variants, inclusions, cycles, and the resolved form.
//!
//! Written by the lot scene-L3 (docs/design/scene.md §3.9, §3.10, §3.17, §3.20).
//!
//! One mechanism, three notions. Any scene document can serve as a **composition**; an
//! object of another document is an **instance** of it (`instance_of`): its entity's
//! children are the roots of the composition. An **override** is a change an author made to
//! an object of the composition, seen from the instance, written by the chain of origin
//! identities from that instance (`"<J>/<origin>"`), at any depth. A **variant** is a named
//! set of overrides declared in the composition, which an instance chooses. From the
//! weakest to the strongest: the composition, then the variant chosen, then the overrides
//! of the instance; an outer instance is stronger than an inner one. An override is kept
//! even when it equals its source: the value is pinned. An override whose target is gone
//! is **orphaned**: kept in its document, listed, applied again when the target comes back.
//!
//! - **The links** (`each_link`): the inclusions and the sources of the instances of a
//!   document, without walking its objects; a deferred subtree opens no source.
//! - **The graph** (`CompositionGraph`): the documents and their links, checked once every
//!   source is open, by one walk in depth, `O(links)`: a composition that contains itself
//!   is refused with its chain, and so is a nesting deeper than `scene.composition.max_depth`.
//! - **The catalog** (`DocumentCatalog`): the open documents, sources of compositions
//!   included, each opened once and shared by all its instances; its room is reserved when
//!   the module is switched on, and doubles past it, said (`scene.catalog_grown`); only a
//!   safety bound refuses (`scene.too_many_documents`).
//! - **The resolution** (`Resolver`, `Resolution`): the flat form of a document, its
//!   compositions, variants, overrides and inclusions applied, each object with its final
//!   identity (its own, or derived from the chain of instances), parents first. The values
//!   are not copied per instance: each object names its origin, and a value is written on
//!   demand from the origin and the overrides that reach it (`Resolution::write_component`).
//!   A change of a source finds the objects it touches in every instance without a walk
//!   (`Resolution::affected`).
//! - **The detachment** (`DetachPlan`, `Detached`): the copies an instance becomes when its
//!   link is cut, overrides applied, with identities newly drawn; applied to the document and
//!   undone to the same bytes. It copies everything the resolution shows under the instance,
//!   or refuses without changing anything (amendment 15 points 4 to 6).
//! - **An object added under an object of a composition** is an object of a document whose
//!   parent is the identity that object has seen from that document: the resolution puts it
//!   there, wherever the document is itself instanced; under an object removed or deferred,
//!   it follows it (amendment 14 point 4, amendment 15 point 3).
//! - **An override that waits** for a deferred target is neither applied nor orphaned; a field
//!   a stronger addition or removal of its component replaces is said replaced; what cannot be
//!   read, or is not applied yet, is kept and said (amendment 15 points 3 and 7).

mod catalog;
mod detach;
mod graph;
mod keys;
mod links;
mod overrides;
mod resolution;
mod resolve;

pub use catalog::{CatalogLimits, DocumentCatalog, Opened};
pub use detach::{DetachEntry, DetachPlan, DetachSources, Detached, DetachedIds};
pub use graph::{CompositionGraph, GraphReport};
pub use links::{Link, LinkKind, each_link};
pub use overrides::{OrphanReason, OverrideKind, OverrideState, OverrideView};
pub use resolution::{
    Affected, CompositionSources, MissingSource, Resolution, ResolvedObject, ValueScratch,
};
pub use resolve::{ResolveContext, ResolveLimits, Resolver};

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode, StableId};
use t3dd_ecs::EcsError;
use t3dd_reflect::ReflectError;

use crate::document::{DocumentError, DocumentKey};
use crate::format::SceneError;

/// The codes of the compositions.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// A composition that would contain itself, directly or through a chain: the chain
        /// is given.
        pub COMPOSITION_CYCLE = "scene.composition_cycle"
    );
    t3dd_base::error_code!(
        /// Compositions nested deeper than `scene.composition.max_depth`: the chain is given.
        pub DEPTH_EXCEEDED = "scene.depth_exceeded"
    );
    t3dd_base::error_code!(
        /// More open documents than `scene.documents.limit`: a composition that would open
        /// without end. Nothing is opened half.
        pub TOO_MANY_DOCUMENTS = "scene.too_many_documents"
    );
    t3dd_base::error_code!(
        /// Overrides of an instance whose target is no longer in its source: kept in their
        /// document, listed, applied again when the target comes back.
        pub OVERRIDES_ORPHANED = "scene.overrides_orphaned"
    );
    t3dd_base::error_code!(
        /// The catalog of the documents passed the room reserved for it, and doubled: the
        /// new capacity is given.
        pub CATALOG_GROWN = "scene.catalog_grown"
    );
    t3dd_base::error_code!(
        /// A document included or instanced carries settings of the scene: only those of the
        /// document opened count.
        pub SETTINGS_IGNORED = "scene.settings_ignored"
    );
    t3dd_base::error_code!(
        /// An instance chooses a variant its composition does not declare: resolved without
        /// it, said once per instance.
        pub VARIANT_UNKNOWN = "scene.variant_unknown"
    );
    t3dd_base::error_code!(
        /// Overrides of an instance kept without applying: a table or a value that cannot be
        /// read, or a change this version does not apply (a new parent). Kept as written,
        /// said once per instance.
        pub OVERRIDES_NOT_APPLIED = "scene.overrides_not_applied"
    );
    t3dd_base::error_code!(
        /// The object named is not an instance of the document resolved: nothing to detach.
        pub NOT_AN_INSTANCE = "scene.not_an_instance"
    );
    t3dd_base::error_code!(
        /// A detachment would cut an object of the composition that is deferred, not
        /// projected: load it first.
        pub DETACH_DEFERRED = "scene.detach_deferred"
    );
    t3dd_base::error_code!(
        /// A detachment refused midway could not be given back whole: the document is left
        /// changed. The two errors are named.
        pub DETACH_REVERT_FAILED = "scene.detach_revert_failed"
    );
    t3dd_base::error_code!(
        /// A detachment would cut an object of the composition, removed or deferred, that an
        /// object added waits under: it would come back as a root. Remove that object, or
        /// bring its parent back, first.
        pub DETACH_HELD = "scene.detach_held"
    );
    t3dd_base::error_code!(
        /// A detachment would cut from its parent an object a document included adds under
        /// an object of the instance: move it first (amendment 16 point 6).
        pub DETACH_FOREIGN_CHILD = "scene.detach_foreign_child"
    );
    t3dd_base::error_code!(
        /// A detachment would cut an object of the instance that a document included names,
        /// by a value or an override: its reference would hang. Remove or change the
        /// reference first (amendment 16 point 12).
        pub DETACH_INCLUDED_REFERENCE = "scene.detach_included_reference"
    );
    t3dd_base::error_code!(
        /// A detachment would cut an object of the instance that an override of another
        /// instance names in its text, an override that cannot be read: nothing can write it
        /// again, its reference would hang. Correct or remove that override first (amendment
        /// 16 point 15).
        pub DETACH_UNREADABLE_REFERENCE = "scene.detach_unreadable_reference"
    );
    t3dd_base::error_code!(
        /// A detachment took away the overrides of the instance that did not apply, orphaned
        /// or replaced, with its link: their count and their targets; the undo gives them
        /// back (amendment 16 points 7 and 12).
        pub DETACH_DROPPED_OVERRIDES = "scene.detach_dropped_overrides"
    );

    /// Every code of the compositions.
    pub static ALL: &[&ErrorCode] = &[
        &COMPOSITION_CYCLE,
        &DEPTH_EXCEEDED,
        &TOO_MANY_DOCUMENTS,
        &OVERRIDES_ORPHANED,
        &CATALOG_GROWN,
        &SETTINGS_IGNORED,
        &VARIANT_UNKNOWN,
        &OVERRIDES_NOT_APPLIED,
        &NOT_AN_INSTANCE,
        &DETACH_DEFERRED,
        &DETACH_REVERT_FAILED,
        &DETACH_HELD,
        &DETACH_FOREIGN_CHILD,
        &DETACH_DROPPED_OVERRIDES,
        &DETACH_INCLUDED_REFERENCE,
        &DETACH_UNREADABLE_REFERENCE,
    ];
}

/// What a composition refuses. Small and `Copy`: the chain of a cycle or of a nesting too
/// deep is kept by whoever found it (`CompositionGraph::chain`, `Resolver::chain`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ComposeError {
    /// A composition that would contain itself: the document met again, and the length of
    /// the chain that leads back to it.
    Cycle {
        /// The document met again.
        document: DocumentKey,
        /// The documents of the chain, the one met again counted at both ends.
        length: u32,
    },
    /// Compositions nested deeper than the bound.
    DepthExceeded {
        /// The source that goes past the bound.
        document: DocumentKey,
        /// The bound, `scene.composition.max_depth`.
        max_depth: u32,
    },
    /// More open documents than the bound.
    TooManyDocuments {
        /// The documents open.
        count: u32,
        /// The bound, `scene.documents.limit`.
        limit: u32,
    },
    /// A document the resolution needs is not open.
    DocumentNotFound(DocumentKey),
    /// No object of the resolution has this identity.
    ObjectNotFound(StableId),
    /// No object of the resolution has this rank.
    NoSuchObject(u32),
    /// The object, or one of its overrides, changed since the resolution: resolve again; or
    /// a detachment's plan was made from another resolution than the one given: plan again.
    Stale(StableId),
    /// The object is not an instance of the document resolved: it cannot be detached.
    NotAnInstance(StableId),
    /// A reference of a value could not be given a handle: the identity it names, when it
    /// names one.
    ReferenceUnmapped(Option<StableId>),
    /// A detachment would lose blocks kept as they are or fields unknown to their types in
    /// the objects of the composition, which a copy does not carry, or overrides of the
    /// instance kept without applying: their count.
    DetachWouldLose(u32),
    /// A detachment would cut the deferred object of this final identity, in the composition,
    /// with everything under it: load it first.
    DetachDeferred(StableId),
    /// A detachment would cut the object of the composition, removed or deferred, that the
    /// object added of this final identity waits under: it would come back as a root.
    DetachHeld(StableId),
    /// A detachment would cut from its parent the object of this final identity, that a
    /// document included adds under an object of the instance.
    DetachForeignChild(StableId),
    /// A detachment would cut the object `object` of the instance, which the document
    /// included `document` names.
    DetachIncludedReference {
        /// The document included.
        document: DocumentKey,
        /// The final identity of the object it names.
        object: StableId,
    },
    /// The override of the instance `0`, which names an object copied, cannot be written
    /// again for the copy: the detachment is refused.
    OverrideUnwritable(StableId),
    /// A track of the instance `0`, or of an instance copied, targets no object copied: the
    /// detachment cannot give it a copy, and is refused.
    TrackUnwritable(StableId),
    /// An override of the instance `owner`, kept unread, names the object `object` the
    /// detachment copies in its text: nothing can write it again, and the detachment is
    /// refused.
    DetachUnreadableReference {
        /// The instance the override belongs to.
        owner: StableId,
        /// The final identity of the object copied it names.
        object: StableId,
    },
    /// A detachment applied without a plan, or with a plan refused.
    NotPlanned,
    /// A detachment refused midway, by the first error, could not be given back by the
    /// second: the document is left changed.
    DetachRevertFailed {
        /// The code of the error that refused the detachment.
        first: ErrorCode,
        /// The code of the error that stopped its giving back.
        revert: ErrorCode,
    },
    /// The canonical text of a value could not be written.
    Scene(SceneError),
    /// A change of the document refused.
    Document(DocumentError),
    /// A value could not be written.
    Reflect(ReflectError),
    /// A type of the build refused.
    Ecs(EcsError),
    /// A bound given by hand out of the range of its setting (`ResolveLimits::new`).
    OutOfRange(crate::settings::SettingOutOfRange),
}

impl From<crate::settings::SettingOutOfRange> for ComposeError {
    fn from(error: crate::settings::SettingOutOfRange) -> Self {
        Self::OutOfRange(error)
    }
}

impl From<DocumentError> for ComposeError {
    fn from(error: DocumentError) -> Self {
        Self::Document(error)
    }
}

impl From<ReflectError> for ComposeError {
    fn from(error: ReflectError) -> Self {
        Self::Reflect(error)
    }
}

impl From<SceneError> for ComposeError {
    fn from(error: SceneError) -> Self {
        Self::Scene(error)
    }
}

impl From<EcsError> for ComposeError {
    fn from(error: EcsError) -> Self {
        Self::Ecs(error)
    }
}

impl HasErrorCode for ComposeError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Cycle { .. } => codes::COMPOSITION_CYCLE,
            Self::DepthExceeded { .. } => codes::DEPTH_EXCEEDED,
            Self::TooManyDocuments { .. } => codes::TOO_MANY_DOCUMENTS,
            Self::DocumentNotFound(_) => crate::index::codes::DOCUMENT_NOT_FOUND,
            Self::ObjectNotFound(_) | Self::NoSuchObject(_) => {
                crate::identity::codes::OBJECT_NOT_FOUND
            }
            Self::NotAnInstance(_) => codes::NOT_AN_INSTANCE,
            Self::Stale(_) => crate::document::codes::OBJECT_STALE,
            Self::ReferenceUnmapped(_) => crate::format::codes::VALUE_INVALID,
            Self::DetachWouldLose(_) | Self::NotPlanned => t3dd_command::codes::UNAVAILABLE,
            Self::DetachDeferred(_) => codes::DETACH_DEFERRED,
            Self::DetachHeld(_) => codes::DETACH_HELD,
            Self::DetachForeignChild(_) => codes::DETACH_FOREIGN_CHILD,
            Self::DetachIncludedReference { .. } => codes::DETACH_INCLUDED_REFERENCE,
            Self::DetachUnreadableReference { .. } => codes::DETACH_UNREADABLE_REFERENCE,
            Self::OverrideUnwritable(_) | Self::TrackUnwritable(_) => {
                crate::format::codes::VALUE_UNWRITABLE
            }
            Self::DetachRevertFailed { .. } => codes::DETACH_REVERT_FAILED,
            Self::Scene(error) => error.code(),
            Self::Document(error) => error.code(),
            Self::Reflect(error) => error.code(),
            Self::Ecs(error) => error.code(),
            Self::OutOfRange(error) => error.code(),
        }
    }
}

impl fmt::Display for ComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The errors of other domains say their code themselves.
        match self {
            Self::Document(error) => return write!(f, "{error}"),
            Self::Reflect(error) => return write!(f, "{error}"),
            Self::Ecs(error) => return write!(f, "{error}"),
            Self::Scene(error) => return write!(f, "{error}"),
            _ => {}
        }
        write!(f, "{}: ", self.code())?;
        match self {
            Self::Cycle { document, length } => write!(
                f,
                "the composition {} would contain itself, through a chain of {length} documents",
                document.0
            ),
            Self::DepthExceeded {
                document,
                max_depth,
            } => write!(
                f,
                "the composition {} nests instances deeper than {max_depth}",
                document.0
            ),
            Self::TooManyDocuments { count, limit } => write!(
                f,
                "{count} documents are open, the bound is {limit}: a composition opens without end"
            ),
            Self::DocumentNotFound(key) => write!(f, "the document {} is not open", key.0),
            Self::ObjectNotFound(id) => write!(f, "no object of the resolution is {id}"),
            Self::NoSuchObject(rank) => write!(f, "the resolution has no object of rank {rank}"),
            Self::Stale(id) => write!(
                f,
                "{id} changed in its source since the resolution, or the plan of its detachment \
                 was made from another resolution: resolve again, then plan again"
            ),
            Self::NotAnInstance(id) => write!(
                f,
                "{id} is not an instance of the document resolved: nothing to detach"
            ),
            Self::ReferenceUnmapped(Some(id)) => {
                write!(f, "no handle was given for the reference to {id}")
            }
            Self::ReferenceUnmapped(None) => {
                f.write_str("a reference of a value names no identity the document knows")
            }
            Self::DetachWouldLose(count) => write!(
                f,
                "{count} blocks kept, unknown fields or overrides not applied of the composition \
                 would be lost by a copy: detach after removing them, or keep the instance"
            ),
            Self::DetachDeferred(id) => write!(
                f,
                "{id}, in the composition, is deferred: load it first, then detach"
            ),
            Self::DetachHeld(id) => write!(
                f,
                "{id} waits under an object of the composition removed or deferred, and would \
                 come back as a root: remove it, or bring its parent back, then detach"
            ),
            Self::DetachForeignChild(id) => write!(
                f,
                "a document included adds {id} under this instance: move it first, then detach"
            ),
            Self::DetachIncludedReference { document, object } => write!(
                f,
                "the document {} included names {object} of this instance: remove or change \
                 the reference first, then detach",
                document.0
            ),
            Self::OverrideUnwritable(owner) => write!(
                f,
                "an override of {owner} names an object copied and cannot be written again for \
                 its copy: the detachment is refused"
            ),
            Self::DetachUnreadableReference { owner, object } => write!(
                f,
                "an override of {owner} that cannot be read names {object}, which the \
                 detachment copies: correct or remove that override first, then detach"
            ),
            Self::TrackUnwritable(owner) => write!(
                f,
                "a track of {owner} targets no object the detachment copies: retarget or remove \
                 it first"
            ),
            Self::NotPlanned => f.write_str("no detachment is planned: plan it first"),
            Self::DetachRevertFailed { first, revert } => write!(
                f,
                "the detachment refused by {first} could not be given back ({revert}): the \
                 document is left changed"
            ),
            Self::OutOfRange(error) => write!(f, "{error}"),
            Self::Document(_) | Self::Reflect(_) | Self::Ecs(_) | Self::Scene(_) => Ok(()),
        }
    }
}

impl std::error::Error for ComposeError {}
