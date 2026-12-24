//! What the render graph hands the module `shader` through the depot of the window of loading
//! (core decision 090, row 3 (d); gpu decision 067, row 11; spec 334, point 2): the list of the
//! pipelines of each compiled shape, and the shape let go. Neither module depends on the other;
//! both require `gpu`, which writes the two values once.
//!
//! - core decision 090: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
//! - gpu decision 067: `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
//! - spec 334: `docs/specs/P3-rendu-3d-editeur-et-personnages/334-modules-porte-de-chargement/001-modules-porte-de-chargement.md`

use crate::image_gate::DeviceId;
use crate::model::handles::PipelineId;

/// Fixed (format): the name of the depot of the lists of pipelines of the compiled shapes: the
/// render graph posts in it, `shader` takes from it (core decision 090, row 3 (d)).
pub const SHAPE_PIPELINES_DEPOT: &str = "render.shape_pipelines";

/// Fixed (format): the bits of the number of an owner, under its head.
const OWNER_NUMBER_BITS: u32 = 56;

/// Fixed (format): the module an owner of pipelines comes from: the eight bits of head of its key,
/// so that the owners of two modules (shapes, assets, outputs) never meet in `shader`. The one
/// table of the heads: a module that owns pipelines adds its line here, and the compiler refuses
/// two lines of the same value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum OwnerHead {
    /// The render graph: a compiled shape of one of its outputs.
    RenderGraph = 0x01,
    /// The pass that ends each image on its output: the pipelines of its profiles.
    ScreenPass = 0x02,
    /// The render of the scenes: the pipelines of its views.
    Render = 0x03,
}

/// Who holds pipelines: a compiled shape of the graph of rendering, an asset, an output. Made
/// from the head of its module (`OwnerHead`), never from a bare word, so that no module takes the
/// head of another:
///
/// ```compile_fail,E0423
/// let owner = t3dd_gpu::OwnerKey(0x01 << 56);
/// ```
///
/// ```
/// use t3dd_gpu::{OwnerHead, OwnerKey};
///
/// assert_ne!(
///     OwnerKey::new(OwnerHead::RenderGraph, 1),
///     OwnerKey::new(OwnerHead::RenderGraph, 2)
/// );
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct OwnerKey(u64);

impl OwnerKey {
    /// The owner the module of `head` numbers `number`, on 56 bits: the bits above are dropped,
    /// never written over the head.
    pub const fn new(head: OwnerHead, number: u64) -> Self {
        Self(((head as u64) << OWNER_NUMBER_BITS) | (number & ((1 << OWNER_NUMBER_BITS) - 1)))
    }

    /// The word of the key, for a message.
    pub const fn word(self) -> u64 {
        self.0
    }
}

/// A compiled shape that came into place: the pipelines its passes declare, on its device, under
/// the key of its owner, unique for the life of the module that posts it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ShapePipelines {
    /// The device of the shape.
    pub device: DeviceId,
    /// The owner of the shape (`OwnerKey::new`): its head names the module that posts it.
    pub owner: OwnerKey,
    /// The pipelines the shape declares, in the order of its passes.
    pub pipelines: Box<[PipelineId]>,
}

/// A compiled shape let go: its pipelines are no longer asked under its owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShapeReleased {
    /// The device of the shape.
    pub device: DeviceId,
    /// The owner of the shape, as its `ShapePipelines` said it.
    pub owner: OwnerKey,
}
