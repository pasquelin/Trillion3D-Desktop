//! What a test says, skipped, on a machine where no adapter meets the floor, written once
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): a module of the suite, and included by path by the test
//! programs of the bridge to Metal, which do not depend on this crate.

/// What a test says, skipped, on a machine where no adapter meets the floor (`open_auto_device`
/// gives `None`, or the bridge sees no adapter at its floor).
pub const NO_ADAPTER_AT_THE_FLOOR: &str = "no adapter of this machine meets the floor";
