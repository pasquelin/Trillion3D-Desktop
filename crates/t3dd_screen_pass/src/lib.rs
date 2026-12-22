//! The module `screen_pass`: the final pass, which draws the linear image of the engine into the
//! output of a window, in the colours of its screen
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`,
//! PF.1 to PF.22).
//!
//! Whoever produces the image takes the pass at its point of service ([`screen_pass`]), asks a plan
//! for each output it draws ([`ScreenPass::plan`]), and declares it in its own contribution to the
//! graph of that window ([`ScreenPassPlan::declare`]). It follows the module ([`ScreenPass::follow`])
//! to be asked again when a plan may change: a pipeline made, a package loaded, a device replaced.
//!
//! The pipelines are asked while the game loads, one per format an output may take: a format that
//! changes, a curve chosen in the settings create nothing. The settings of the pass belong to
//! `present` (`present.final.*`); without this module, a window keeps the copy of the image it is
//! given.

pub mod codes;
pub(crate) mod commands;
pub mod error;
pub mod module;
pub mod pass;
pub(crate) mod pipelines;
pub(crate) mod shaders;
pub(crate) mod state;

#[cfg(test)]
mod module_tests;
#[cfg(test)]
mod reference;
// The sealed tests run on the host of the tests alone, a Mac: the realization of Metal opens a device
// there.
#[cfg(all(test, target_os = "macos"))]
mod sealed_tests;
#[cfg(test)]
mod tests;

pub use error::ScreenPassError;
pub use module::{MODULE, MODULE_NAME, ScreenPassModule, screen_pass};
pub use pass::{FINAL_PASS, ScreenPassPlan, ScreenSource, SourceExtent};
pub use state::{ScreenPass, ScreenPassFollow};
