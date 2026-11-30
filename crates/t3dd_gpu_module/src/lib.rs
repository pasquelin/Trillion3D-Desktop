//! The module gpu: the GPU layer with the realizations of its platform.
//!
//! Work package P2. Design: `docs/design/gpu.md` (§3.3, amendment 10 lines 28 to 30).
//!
//! The one value of the crate is the module, `MODULE`, which the generated list of a game
//! names. Its code is in `t3dd_gpu`; this crate only chooses, by the target it is built for,
//! the realizations the module may make its system on, in the order `gpu.backend = auto`
//! tries them. Nothing is registered before `main`, and nothing is global but this value.

use t3dd_gpu::{GpuModule, Realization};

/// The realizations of the platform this crate is built for, in the order `auto` tries them:
/// each enters as one element under the condition of its target
/// (`#[cfg(target_os = "…")] t3dd_gpu_<api>::REALIZATION`). A platform whose list is empty
/// refuses every value of `gpu.backend` by its name (`gpu.backend_absent`).
const PLATFORM: &[Realization] = &[];

/// The module `gpu`.
pub static MODULE: GpuModule = GpuModule::new(PLATFORM, None);

// The module is what the contract of the modules takes.
const _: &dyn t3dd_module::ModuleDefinition = &MODULE;
