//! The source format: the reader in two stages (the syntax, `format::syntax`, which needs
//! neither the world nor the reflection, then the meaning), the canonical writer, and the
//! cutting of a file into blocks read one by one.
//!
//! Written by the lot scene-L1 (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4 to §3.7, §3.19 to §3.22, §14).
//!
//! - **The syntax** (`syntax`): `toml_parser` reads each block alone — never a whole
//!   document — into its events; they make a tree of values, then the syntax tree of the
//!   file, whose canonical writer writes TOML 1.0. The merge, the diff and the tools work on
//!   it, without a host.
//! - **The meaning** (with the option `engine`): the events of the component blocks go
//!   straight to the one reader of values of the reflection (`ReflectReader`), one component
//!   table at a time, into the record sink of the caller (`RecordSink`); a block to migrate
//!   goes through its tree of values first, then through the declared steps
//!   (`crate::migrate`). The values are written by the walk of the reflection, into the
//!   canonical text.

pub mod codes;
mod error;
mod remarks;
pub mod syntax;

#[cfg(feature = "engine")]
mod records;
#[cfg(feature = "engine")]
mod translate;
#[cfg(feature = "engine")]
mod values;

pub use error::{ParseProblem, SceneError, SourceSpot, Unwritable};
pub use remarks::{Remark, Remarks};
pub use syntax::scan_types;

#[cfg(feature = "engine")]
pub use records::{
    CommentPlace, KeptBlock, KeptReason, ObjectHead, ReadContext, ReadReport, RecordReader,
    RecordSink,
};
#[cfg(feature = "engine")]
pub use translate::{EntityIds, NoEntities};
#[cfg(feature = "engine")]
pub use values::{ComponentWriter, WriteReport};
