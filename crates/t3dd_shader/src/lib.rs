//! The module `shader` (`docs/design/shaders-et-pipelines.md`): recipes declared once, the
//! inventory of every pipeline of a game, the gate of loading, the chain of fallback and the table
//! of the variants. A pipeline is prepared at the loading and never waited for; this crate compiles
//! nothing and signs nothing.

mod commands;

// The crate of the module `gpu`, the dependency `requires` asks: named, never called.
use t3dd_gpu_module as _;

pub mod error;
pub mod fill;
pub mod gate;
pub mod known;
pub mod module;
pub mod order;
pub mod recipe;
pub mod settings;
pub mod system;
pub mod variants;

#[cfg(test)]
mod sealed_tests;

pub use error::{ShaderError, codes};
pub use gate::LoadGate;
pub use known::{Drained, KnownCases};
pub use order::{PrepareItem, PrepareOrder, PrepareQueue};
pub use recipe::{
    AxisKind, AxisValues, Need, OwnerKey, PackageId, PipelineQuality, RecipeId, Resolved, axis_kind,
};
pub use system::{
    AfterLoadPolicy, AxisDecl, MadeState, PackageLine, PipelineLine, RecipeLine, ShaderConfig,
    ShaderCounts, ShaderSystem,
};
pub use variants::{
    Candidate, ListFill, Unforeseen, UnforeseenFallback, UnforeseenQueue, VariantTable,
    VariantTableBuilder,
};
