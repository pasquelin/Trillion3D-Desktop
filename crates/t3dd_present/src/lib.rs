//! Presentation: the module `present` (`docs/design/presentation.md` §3.6, §3.7, §3.12, §3.13, §4,
//! §9; amendments 22 and 23).
//!
//! One output per window: its stage, which asks an image at each refresh the bound of the images
//! in flight allows; the graph of its image, posed by the module at its point of service through
//! the board of the outputs, whose nodes reach the device through its gate only; its thread of
//! presentation, which owns the surface of the window, made and resized on the main thread by
//! loan, and presents each image submitted by a copy at the last moment. The line of the main
//! thread (`handoff`) applies the loans, routes the notices of the windows, and destroys a surface
//! on the main thread before its window closes. An output whose thread fails starts again, a
//! bounded number of times.

// The crate of the module `gpu`, which `requires = ["gpu"]` asks as a dependency (gpu.md
// amendment 10 line 28): linked, its code reached through `t3dd_gpu`.
use t3dd_gpu_module as _;

pub(crate) mod commands;
pub mod counters;
pub mod handoff;
pub mod in_flight;
pub mod loan;
pub mod module;
pub mod restart;
pub mod settings;
pub mod source;
pub mod stage;
pub mod thread;

#[cfg(test)]
mod stage_tests;
#[cfg(test)]
mod tests;

pub use counters::{LostReason, OutputCounters};
pub use module::{MODULE, MODULE_NAME, PresentModule};
pub use stage::{ImageSubmitted, OutputShared, OutputState, PresentStage};

/// The two sides of a size: the axes of an extent of the card, read from there.
pub(crate) const PAIR: usize = t3dd_gpu::EXTENT_AXES;

/// The error codes of the domain `present`.
pub mod codes {
    t3dd_base::error_codes! {
        list LIST;
        /// No output shows images on this window: `present.output.list` says which exist.
        pub UNKNOWN_OUTPUT = "present.unknown_output";
        /// The main thread could not make the surface of the window: the output failed.
        pub SURFACE_REFUSED = "present.surface_refused";
        /// The thread of presentation of an output ended on a panic: its surface went to the
        /// main thread, and the output follows `present.output.failure_policy`.
        pub THREAD_PANICKED = "present.thread_panicked";
    }
}
