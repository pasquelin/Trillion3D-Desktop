//! The document in memory: object records, typed columns, kept blocks, comments and
//! revisions.
//!
//! Written by the lot scene-L2 (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.3, §3.6 to §3.8, §3.10, §3.20,
//! §3.22.2, §6).
//!
//! - **The records** (`Document`): one record per object in a dense table, named by a
//!   generational slot (`ObjectSlot`) and by its identity; its name, order key, parent,
//!   children (linked both ways in their order; every change that places an object is given
//!   its place, the sibling it comes after, and never walks the siblings), count of
//!   descendants and revision. The values of its components live in one
//!   typed column per type (`t3dd_ecs::DetachedColumn`), never one allocation per value.
//! - **Nothing is lost**: a block the code does not know, a field a type no longer has, a
//!   comment, a key or a table the document does not read (overrides, tracks, metadata,
//!   reserved keys) is kept with its text and written back in its place; a reference to an
//!   absent object keeps its identity, and an index of who refers to whom gives the
//!   references a removal leaves dangling.
//! - **The reading** (`Document::read`) takes what the reader of the format gives and says
//!   what an opening finds: identities twice, references dangling, paths where identities of
//!   assets are due, literal texts in a screen.
//! - **The writing** (`DocumentWriter`) builds the syntax tree of the document for the
//!   canonical writer: a document opened then written without a change gives its bytes back.
//! - **The changes** (`Document::insert_object`, `set_component`, `copy_subtrees`…) are what
//!   the editions apply, one object at a time. A copy is all or nothing. Nothing taken away
//!   is lost: a removal writes all it took into a `Removed` its caller keeps (given back,
//!   all or nothing, by `restore_subtree`); a replaced value writes the kept blocks and
//!   unknown fields it dropped, a component removed its unknown fields and comments, into a
//!   `Replaced` its caller keeps (given back by `restore_component`); the order keys a
//!   renewal replaced come back by `restore_order_keys`.
//! - **The keys of composition** (`Document::instance_of`, `variant`, `load`, `overrides`;
//!   `set_instance`, `set_override`, `remove_override`, written by the lot scene-L3): a
//!   writing takes the old keys of the object, whole, into a `KeysReplaced` its caller keeps,
//!   given back by `restore_keys`.
//! - **The buffers stay bounded** (`Document::compact`): each buffer a change leaves mostly
//!   dead — texts, links, kept pieces, references — is rebuilt as soon as its dead room
//!   outweighs its live room, alone, walking its own entries; before a save, each one with
//!   dead room; the work buffers of the lookups and changes keep their capacity.

mod absorb;
mod change;
mod compact;
mod composition;
mod error;
mod head_edit;
mod identity;
mod query;
mod read;
mod referrers;
mod removed;
mod revert;
pub(crate) mod scratch;
mod siblings;
mod snapshot;
mod splice;
mod store;
mod syntax_copy;
pub(crate) mod values;
pub(crate) mod walk;
mod write;

/// The types of the tests of the documents, a number and a pointer, for the tests of the
/// crate that read documents of them.
#[cfg(test)]
pub(crate) use change::tests::things;
pub use change::{DroppedBlock, DroppedField, OrderKeys, Replaced};
pub use composition::{InstanceLink, KeysReplaced, OverrideAddress, OverrideEdit, OverrideTable};
pub use error::{DocumentError, codes};
pub use head_edit::HeadReplaced;
pub(crate) use identity::HELD_TWICE;
#[cfg(test)]
pub(crate) use read::tests::Thing;
pub use read::{DocumentLimits, DocumentRead, DocumentReading};
pub use removed::{DanglingReference, Removed};
pub use revert::{LooseReplaced, RevertDiff};
pub(crate) use snapshot::Take;
pub use snapshot::{Released, Renewed, SaveSnapshot, SnapshotRoom};
#[cfg(test)]
pub(crate) use store::StepCount;
pub use store::{Children, Document, DocumentKey, ObjectSlot};
pub(crate) use store::{ObjectRecord, id_text, range_after};
pub(crate) use write::ShardsWritten;
pub use write::{DocumentWriter, DocumentWritten};
