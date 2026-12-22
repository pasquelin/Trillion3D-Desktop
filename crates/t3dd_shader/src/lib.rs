//! The module `shader` (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`): recipes declared once, the
//! inventory of every pipeline of a game, the gate of loading, the chain of fallback and the table
//! of the variants. A pipeline is prepared at the loading and never waited for; this crate compiles
//! nothing and signs nothing.

mod commands;

/// The journal channel of this crate; its default level is given by the module `shader`.
pub const CHANNEL: &str = "shader";

// The crate of the module `gpu`, the dependency `requires` asks: named, never called.
use t3dd_gpu_module as _;

mod durations;
mod error;
mod fill;
mod gate;
mod known;
mod loading;
mod module;
mod order;
mod recipe;
mod refusals;
pub mod settings;
mod system;
mod variants;

#[cfg(test)]
mod sealed_tests;

// The interface of §4 of the design, and the module a game names: nothing else leaves the crate.
pub use error::ShaderError;
use error::codes;
pub use gate::LoadGate;
pub use module::{MODULE, MODULE_NAME, SHADER_CHANNEL_LEVEL, ShaderModule, ShaderState};
pub use recipe::{AxisKind, AxisValues, Need, PackageId, PipelineQuality, RecipeId, Resolved};
pub use system::{RecipeDecl, ShaderSystem};
pub use variants::{ListFill, VariantTable};
