//! The build of the shaders
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/004-chaine-de-compilation-et-rechargement.md`
//! §3.11): the manifests of the crates that own sources, compiled by separate processes into one
//! sealed package per API, off any image.
//!
//! - [`manifest`]: the one declaration of a recipe and of a structure shared with Rust;
//! - [`BuildJob`]: the build itself. It launches the compilers, returns at once, and moves at a
//!   point of service after a wake: no thread waits for a compiler;
//! - [`bindings`]: the Rust text of the shared structures and of the recipes, versioned beside
//!   their owner and checked without a compiler by the hashes it holds;
//! - [`metal_chain`]: the ways to a library of Metal, which the seal of the test shaders takes too;
//! - [`signing`]: the needs a source declares and the search of its compiler; under the option
//!   `signing`, the key of development of the machine and the one signature of a package, which the
//!   tooling shares. The editor takes the crate without that option.
//!
//! A crate of the tools (`kind = "tool"`): no game links it.

#[cfg(feature = "compile")]
mod assemble;
#[cfg(feature = "compile")]
pub mod bindings;
#[cfg(feature = "compile")]
mod capabilities;
#[cfg(any(feature = "compile", feature = "signing"))]
pub mod closure;
#[cfg(any(feature = "compile", feature = "signing"))]
pub mod codes;
#[cfg(feature = "compile")]
pub mod commands;
#[cfg(any(feature = "compile", feature = "signing"))]
mod error;
#[cfg(feature = "compile")]
mod job;
#[cfg(feature = "compile")]
mod job_cache;
#[cfg(feature = "compile")]
pub mod manifest;
#[cfg(any(feature = "compile", feature = "signing"))]
pub mod math;
#[cfg(any(feature = "compile", feature = "signing"))]
pub mod metal_chain;
#[cfg(any(feature = "compile", feature = "signing"))]
mod programs;
#[cfg(feature = "compile")]
mod reflection;
#[cfg(feature = "compile")]
mod request;
#[cfg(feature = "compile")]
pub mod settings;
#[cfg(any(feature = "compile", feature = "signing"))]
pub mod signing;
#[cfg(feature = "compile")]
mod spirv;
#[cfg(feature = "compile")]
mod tools;
#[cfg(feature = "compile")]
pub mod variants;

#[cfg(all(test, feature = "compile", feature = "signing"))]
mod sealed_tests;
#[cfg(all(test, feature = "compile"))]
mod tests;

#[cfg(any(feature = "compile", feature = "signing"))]
pub use error::BuildError;
#[cfg(feature = "compile")]
pub use job::BuildJob;
#[cfg(any(feature = "compile", feature = "signing"))]
pub use metal_chain::{MetalRoute, Optimization};
#[cfg(any(feature = "compile", feature = "signing"))]
pub use programs::Tool;
#[cfg(feature = "compile")]
pub use request::{
    AxisCost, BuildGoal, BuildOptions, BuildProfile, BuildProgress, BuildReport, BuildRequest,
    BuiltPackage, ExportedArtifact, GeneratedText, JobFailure, ManifestFile, SourceReport,
    ToolPaths,
};
