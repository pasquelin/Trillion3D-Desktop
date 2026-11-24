//! The document in memory: object records, typed columns, kept blocks, comments and
//! revisions.
//!
//! Written by the lot scene-L2 (docs/design/scene.md §3.3, §3.6 to §3.8, §3.10, §3.20,
//! §3.22.2, §6).
//!
//! - **The records** (`Document`): one record per object in a dense table, named by a
//!   generational slot (`ObjectSlot`) and by its identity; its name, order key, parent,
//!   children (linked both ways in their order: a move never walks the siblings), count of
//!   descendants and revision. The values of its components live in one
//!   typed column per type (`t3dd_ecs::DetachedColumn`), never one allocation per value.
//! - **Nothing is lost**: a block the code does not know, a field a type no longer has, a
//!   comment, a key or a table the document does not read (overrides, tracks, metadata,
//!   reserved keys) is kept with its text and written back in its place; a reference to an
//!   absent object keeps its identity.
//! - **The reading** (`Document::read`) takes what the reader of the format gives and says
//!   what an opening finds: identities twice, references dangling, paths where identities of
//!   assets are due, literal texts in a screen.
//! - **The writing** (`DocumentWriter`) builds the syntax tree of the document for the
//!   canonical writer: a document opened then written without a change gives its bytes back.
//! - **The changes** (`Document::insert_object`, `set_component`, `copy_subtrees`…) are what
//!   the editions apply, one object at a time. A copy is all or nothing. Nothing taken away
//!   is lost: a removal hands back all it took (`Removed`, given back by
//!   `restore_subtree`), a replaced value the kept blocks and unknown fields it dropped
//!   (`Replaced`, given back by `restore_component`).
//! - **The buffers stay bounded** (`Document::compact`): each buffer a change leaves mostly
//!   dead — texts, links, kept pieces — is rebuilt as soon as its dead room outweighs its live
//!   room, alone, and all of them before a save; the work buffers of the lookups and changes
//!   keep their capacity.

mod change;
mod compact;
mod error;
mod query;
mod read;
mod removed;
mod siblings;
mod splice;
mod store;
mod syntax_copy;
mod values;
mod walk;
mod write;

pub use change::{DroppedBlock, DroppedField, Replaced};
pub use error::{DocumentError, codes};
pub use read::{DocumentLimits, DocumentRead};
pub use removed::{DanglingReference, Removed};
pub use store::{Children, Document, DocumentKey, ObjectSlot};
pub use write::{DocumentWriter, DocumentWritten};
