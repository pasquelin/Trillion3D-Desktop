//! The module gpu: the GPU layer with the realizations of its platform.
//!
//! Work package P2. Design: `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/002-gpu-architecture.md` (§3.3).
//!
//! The one value of the crate is the module, `MODULE`, which the generated list of a game
//! names. Its code is in `t3dd_gpu`; this crate only chooses, by the target it is built for,
//! the realizations the module may make its system on, in the order `gpu.backend = auto`
//! tries them, and, under its option `reference-backend`, the reference backend that
//! `gpu.backend = reference` names. Nothing is registered before `main`, and nothing is global
//! but this value.

use t3dd_gpu::{GpuModule, Realization};

/// The realizations of the platform this crate is built for, in the order `auto` tries them:
/// each enters as one element under the condition of its target
/// (`#[cfg(target_os = "…")] t3dd_gpu_<api>::REALIZATION`). A platform whose list is empty
/// refuses `auto`, and every realization it does not hold, by its name (`gpu.backend_absent`).
const PLATFORM_REALIZATIONS: &[Realization] = &[
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos"
    ))]
    t3dd_gpu_metal::REALIZATION,
];

// The reference backend, held under the option `reference-backend` alone: `auto` never tries
// it, `gpu.backend = reference` names it.
#[cfg(feature = "reference-backend")]
const REFERENCE: Option<Realization> = Some(t3dd_gpu::reference::REFERENCE_REALIZATION);
#[cfg(not(feature = "reference-backend"))]
const REFERENCE: Option<Realization> = None;

/// The module `gpu`.
pub static MODULE: GpuModule = GpuModule::new(PLATFORM_REALIZATIONS, REFERENCE);

// The module is what the contract of the modules takes.
const _: &dyn t3dd_module::ModuleDefinition = &MODULE;

#[cfg(test)]
mod tests {
    use t3dd_gpu::BackendChoice;

    #[test]
    fn the_reference_backend_is_held_under_its_option_alone() {
        let held = super::REFERENCE.map(|realization| realization.backend);
        let expected = cfg!(feature = "reference-backend").then_some(BackendChoice::Reference);
        assert_eq!(held, expected);
    }
}
