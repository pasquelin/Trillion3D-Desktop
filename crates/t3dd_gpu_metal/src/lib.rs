//! Metal backend of t3dd_gpu: the realization of the contract of the layer on Metal, Metal 4
//! first (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md` §3.23, lot `metal-L1`).
//!
//! Every native call goes through the boundary `t3dd_metal_bridge`: this crate holds no
//! `unsafe`. It exists only on the Apple systems that have Metal; everywhere else it is empty.

// The crate exists only on the Apple systems that have Metal, as its boundary does: one
// condition, here.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

mod adapter;
mod device;
mod encode_base;
mod encode_draw;
mod image_cases;
mod memory;
mod pipeline;
mod queue;
mod surface;
mod table;
#[cfg(test)]
mod tests;
mod timing;
mod watch;

/// The realization of Metal, as the module `gpu` lists it for its platform.
pub const REALIZATION: t3dd_gpu::Realization = t3dd_gpu::Realization {
    backend: t3dd_gpu::BackendChoice::Metal,
    make: adapter::make,
};
