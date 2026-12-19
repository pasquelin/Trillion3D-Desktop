//! What the render graph hands the module `shader` through the depot of the window of loading
//! (core decision 090, row 3 (d); gpu decision 067, row 11; spec 334, point 2): the list of the
//! pipelines of each compiled shape, and the shape let go. Neither module depends on the other;
//! both require `gpu`, which writes the two values once.
//!
//! - core decision 090: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/088-la-fenetre-de-chargement-de-la-facade-toolruns-et-programs.md`
//! - gpu decision 067: `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/amendements/066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1.md`
//! - spec 334: `docs/specs/P3-rendu-3d-editeur-et-personnages/334-modules-porte-de-chargement/001-modules-porte-de-chargement.md`

use crate::image_gate::DeviceId;
use crate::model::handles::PipelineId;

/// Fixed (format): the name of the depot of the lists of pipelines of the compiled shapes: the
/// render graph posts in it, `shader` takes from it (core decision 090, row 3 (d)).
pub const SHAPE_PIPELINES_DEPOT: &str = "render.shape_pipelines";

/// A compiled shape that came into place: the pipelines its passes declare, on its device, under
/// the key of its owner, unique for the life of the module that posts it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ShapePipelines {
    /// The device of the shape.
    pub device: DeviceId,
    /// The owner of the shape: the eight bits of its head name the module that posts it.
    pub owner: u64,
    /// The pipelines the shape declares, in the order of its passes.
    pub pipelines: Box<[PipelineId]>,
}

/// A compiled shape let go: its pipelines are no longer asked under its owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShapeReleased {
    /// The device of the shape.
    pub device: DeviceId,
    /// The owner of the shape, as its `ShapePipelines` said it.
    pub owner: u64,
}
