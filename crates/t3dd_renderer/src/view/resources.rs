//! What the sections of a view read and write
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.9). A later part of the render adds its own handle here, by a line.

use t3dd_base::NameKey;
use t3dd_gpu::TextureFormat;
use t3dd_render_graph::{
    DeclaredBuffer, DeclaredTexture, DeclaredTextureDesc, Extent, PassSetBuilder, ReadStage,
    RenderGraphError, Use,
};

use super::culling::CulledViews;
use super::passes::{names, of_rank};
use super::sections::ViewShape;

/// Fixed (format): the whole of the extent of an output, in thousandths.
const WHOLE_OUTPUT: u32 = 1_000;

/// Fixed (structure): the textures of a view, by name, each the size of its output: its visibility
/// buffer, its depth, its colour.
pub(crate) const VIEW_TEXTURES: [(NameKey, TextureFormat); 3] = [
    (names::VISIBILITY, TextureFormat::R32Uint),
    (names::DEPTH, TextureFormat::Depth32Float),
    (names::COLOR, TextureFormat::Rgba16Float),
];

/// The resources of a view, declared before the first of its sections: every section finds them
/// all, filled by the sections before it (§3.9).
#[derive(Clone, Copy, Debug)]
pub struct ViewResources {
    /// The table of the scene.
    pub scene: DeclaredBuffer,
    /// The constants of the views eliminated with it.
    pub views: DeclaredBuffer,
    /// The rank of its part among them.
    pub part: u32,
    /// What the elimination counts, a part per view.
    pub counts: DeclaredBuffer,
    /// The visible instances, a part per view.
    pub instances: DeclaredBuffer,
    /// The first of its visible instances.
    pub first_instance: u32,
    /// The visible meshlets, a part per view.
    pub meshlets: DeclaredBuffer,
    /// The first of its visible meshlets.
    pub first_meshlet: u32,
    /// The heads of the groups of each view.
    pub heads: DeclaredBuffer,
    /// The arguments of the draws of each view, one per group.
    pub draws: DeclaredBuffer,
    /// Its visibility buffer.
    pub visibility: DeclaredTexture,
    /// Its depth, reversed.
    pub depth: DeclaredTexture,
    /// Its colour, linear.
    pub color: DeclaredTexture,
}

/// Declares the resources of a view of the elimination `culled`: its colour is kept and read by the
/// fragments that show it. Off the image.
///
/// # Errors
///
/// What the graph refuses of the export.
pub fn declare_resources(
    set: &mut PassSetBuilder,
    culled: &CulledViews,
    shape: &ViewShape,
) -> Result<ViewResources, RenderGraphError> {
    let [visibility, depth, color] = VIEW_TEXTURES.map(|(name, format)| {
        set.texture(
            of_rank(name, shape.rank),
            &DeclaredTextureDesc {
                // Made at the capacity of the output, drawn at the size of the view.
                extent: Extent::OutputScaled {
                    permille: WHOLE_OUTPUT,
                },
                format,
                mips: 1,
                layers: 1,
                samples: 1,
            },
        )
    });
    set.export_texture(color, Use::Sampled(ReadStage::Fragment))?;
    // `render.view.get` names it, for `gpu.texture.export` to write the image to a file.
    set.copied_outside(color)?;
    Ok(ViewResources {
        scene: culled.scene,
        views: culled.views,
        part: shape.part,
        counts: culled.counts,
        instances: culled.instances,
        first_instance: shape.part.saturating_mul(culled.shape.slots),
        meshlets: culled.meshlets,
        first_meshlet: shape.part.saturating_mul(culled.shape.visible_meshlets),
        heads: culled.heads,
        draws: culled.draws,
        visibility,
        depth,
        color,
    })
}
