//! The part the module takes in the window of loading of the host (core decision 090, row 5 (b);
//! shaders and pipelines §3.8; spec 334, point 1).
//!
//! - core decision 090: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/088-la-fenetre-de-chargement-de-la-facade-toolruns-et-programs.md`
//! - shaders and pipelines §3.8: `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/003-porte-de-chargement-repli-et-paquets.md`
//! - spec 334: `docs/specs/P3-rendu-3d-editeur-et-personnages/334-modules-porte-de-chargement/001-modules-porte-de-chargement.md`
//!
//! - **The shapes**: it takes from the depot `render.shape_pipelines`
//!   (`t3dd_gpu::SHAPE_PIPELINES_DEPOT`) the list of the pipelines of each compiled shape, which it
//!   admits (`ShaderSystem::admit_shape`: a pipeline still pending enters the gate during the
//!   loading), and each shape let go, which it releases.
//! - **Its hold**: the window open, it says it done when three things are true: (i) no package of
//!   the loading is asked or read still — the inventory reachable is read and asked `ForLoad` —;
//!   (ii) the render graph said the window done before it, which the host checks (the rule of the
//!   depots: a `done` of the taker before its poster's does not count, and the host asks it
//!   again); (iii) the gate of loading of its device waits for nothing. What wakes it: the end of a
//!   creation (`GpuDevice::watch_pipeline_ends_for`), the end of a reading (`background_done`),
//!   the `done` of the render graph (the host). Its count pending is the gate's, plus the
//!   readings: the bar of the loading.
//!
//! The gate empty, the window closes; the module `gpu`, woken by the closing, says the loading
//! ended to its device (`GpuDevice::mark_loading_done`), which this module then follows.

use t3dd_gpu::{ShapePipelines, ShapeReleased};
use t3dd_module::{LoadingDepotIntake, LoadingHold, LoadingPhase, LoadingWatch};

use crate::gate::LoadGate;
use crate::recipe::OwnerKey;
use crate::system::ShaderSystem;

/// The handles of the module in the window of loading: its hold, its watch, the taking side of the
/// depot of the shapes.
pub(crate) struct ShaderLoading {
    hold: LoadingHold,
    watch: LoadingWatch,
    intake: LoadingDepotIntake,
}

impl ShaderLoading {
    /// The part of the module over its handles.
    pub(crate) fn new(hold: LoadingHold, watch: LoadingWatch, intake: LoadingDepotIntake) -> Self {
        Self {
            hold,
            watch,
            intake,
        }
    }

    /// Takes every value the depot holds: each shape admitted into `system`, each shape let go
    /// released; a value of another type refused and counted by the host. Off the image, at the
    /// point of service.
    ///
    /// A shape refused (`shader.unknown_pipeline`: a pipeline the module did not make, a shape of
    /// pipelines made apart; `shader.no_device`) admits nothing, and holds nothing of the window:
    /// `admit_shape` counts it, which `shader.status` says (spec 334, point 6).
    pub(crate) fn take_shapes(&self, system: &mut ShaderSystem) {
        while let Some(value) = self.intake.take() {
            match value.downcast::<ShapePipelines>() {
                Ok(shape) => {
                    let _refused =
                        system.admit_shape(shape.device, &shape.pipelines, OwnerKey(shape.owner));
                }
                Err(value) => match value.downcast::<ShapeReleased>() {
                    Ok(released) => {
                        let _released = system.release(released.device, OwnerKey(released.owner));
                    }
                    Err(value) => self.intake.refuse_foreign(value),
                },
            }
        }
    }

    /// At the end of the point of service: the window open, the count pending said — the creations
    /// of `gate` not ended plus `readings`, the packages asked or read —, and the window said done
    /// once both are none. Said again at each point of service while it stays open: a `done` said
    /// before the render graph's does not count, and the host asks it again.
    pub(crate) fn after(&self, gate: &LoadGate, readings: u32) {
        let LoadingPhase::Open { epoch } = self.watch.phase() else {
            return;
        };
        let pending = gate.pending().saturating_add(readings);
        self.hold.set_pending(pending);
        if pending == 0 {
            self.hold.done(epoch);
        }
    }
}

#[cfg(test)]
#[path = "loading_tests.rs"]
mod tests;
