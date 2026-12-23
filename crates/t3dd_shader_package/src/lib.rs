//! The one format of a package of shaders (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md` §3.1, §3.10):
//! its archived types, the order of its writing, its version, and its checked reading.
//!
//! The tool that prepares the game writes a package per API (option `write`); the module `shader`
//! reads it whole in a work of the background, checks its bytes once, and reads it in place. The
//! format names no type of the layer of the GPU: the module turns its records into the
//! description of a pipeline.

pub mod codes;
pub mod format;
mod read;
#[cfg(any(test, feature = "write"))]
mod write;

pub use read::{
    HashPart, HashedPart, PACKAGE_EXTENSION, PACKAGE_FORMAT_VERSION, PackageBytes, PackageError,
    PackageView, read_package,
};
#[cfg(any(test, feature = "write"))]
pub use write::{WriteError, write_package};
