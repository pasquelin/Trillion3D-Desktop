//! The tests of the chain with the compilers of the machine
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/007-plan-de-tests-et-de-mesures.md`
//! §12): the shaders of `shaders/` compiled for Metal, sealed by the key of the machine, and computed
//! on its card. Each is ignored by default and run by the step `sealed-draw` of `tools/check.sh`,
//! under the key of the build; without `slangc` each says it is skipped, never fails.
//! They are empty but on a Mac: no other system of Apple launches a compiler.

#[cfg(target_os = "macos")]
mod chain;
#[cfg(target_os = "macos")]
mod image;
