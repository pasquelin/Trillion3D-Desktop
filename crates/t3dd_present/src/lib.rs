//! Presentation: the module `present` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/017-presentation-les-fils-qui-recoit-qui-presente.md` §3.6, §3.7, §3.12, §3.13, §4,
//! §9; amendments 22 and 23).
//!
//! One output per window: its stage, which asks an image at each refresh the bound of the images
//! in flight allows; the graph of its image, made by the module `render_graph` from the passes
//! deposited for the window, and given to the conductor at the point of service; its thread of
//! presentation, which owns the surface of the window, made and resized on the main thread by
//! loan, and presents each image submitted by a copy at the last moment. The line of the main
//! thread (`handoff`) applies the loans, routes the notices of the windows, and destroys a surface
//! on the main thread before its window closes. An output whose thread fails starts again, a
//! bounded number of times.

// The crate of the module `gpu`, which `requires = ["gpu"]` asks as a dependency (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md
// amendment 10 line 28): linked, its code reached through `t3dd_gpu`.
use t3dd_gpu_module as _;

mod auto_in_flight;
pub(crate) mod commands;
pub mod counters;
pub mod events;
pub mod final_pass;
pub(crate) mod follow;
pub(crate) mod graph;
pub(crate) mod handoff;
pub(crate) mod in_flight;
pub(crate) mod loan;
pub mod module;
pub mod painted;
pub(crate) mod restart;
pub mod settings;
pub(crate) mod source;
pub mod stage;
pub(crate) mod thread;

// The aids of the tests of the programs of the crate (`tests/`), under the two barriers of the
// rule of the test aids (docs/regles/07-conventions-rust.md).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;

#[cfg(test)]
mod stage_tests;
#[cfg(test)]
mod tests;

pub use counters::{LostReason, OutputCounters};
pub use events::{FollowerTurn, ImageEvent, ImageEvents, Lead};
pub use final_pass::{DRAWN_OUTPUT, FinalProfile, OutputContent, SDR_FORMATS};
pub use follow::OutputFollow;
pub use module::{
    MODULE, MODULE_NAME, OutputRecord, PresentModule, PresentShared, present_outputs,
};
pub use painted::{
    Area, ChangedAreas, Handed, PAINTED_CONTRIBUTION, PaintTarget, PaintedLayer, ViewPlace,
    declare_covers, declare_painted, painted_alone,
};
pub use settings::ToneCurve;
pub use stage::{DrawnOutput, ImageSubmitted, OutputShared, OutputState, PresentStage};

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
        /// A node the module adds to the graph of a window panicked: the image is lost, and the
        /// output fails after as many lost so in a row as `render_graph.trial.lost_images`, unless
        /// a graph drew before the one at fault.
        pub NODE_PANICKED = "present.node_panicked";
        /// The surface of the window, its capabilities read again, carries no format of the
        /// standard range an output takes: the output failed.
        pub FORMAT_NOT_CARRIED = "present.format_not_carried";
        /// A consumer of the simulation of the window panicked as the head of an image fed it: the
        /// image is lost, and the output fails after the images `render_graph.trial.lost_images`
        /// bounds, lost so in a row.
        pub CONSUMER_PANICKED = "present.consumer_panicked";
    }
}
