//! The sections of one view after the elimination, in the contribution of its output
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.9): the visibility buffer, then the plain light.

use std::sync::Arc;

use t3dd_base::NameKey;
use t3dd_gpu::{LoadAction, PipelineId, StoreAction, TextureFormat};
use t3dd_render_graph::{
    BufferRead, DeclaredBuffer, DeclaredTexture, DeclaredTextureDesc, Extent, ImageFacts,
    PassContext, PassRecord, PassSetBuilder, ReadStage, RecordFault, RenderGraphError, Stamp,
    TextureRead, TextureWrite, Use,
};

use super::culling::{CulledViews, DRAW_BYTES};
use super::passes::{
    SAME_COMMANDS, ViewPipelines, ViewValues, arguments, begin, names, of_rank, upload,
};
use crate::shaders::generated::{RasterPush, ShadePush};

/// Fixed (format): the side of a group of `shade_plain`, in pixels.
const SHADE_GROUP_SIDE: u32 = 8;

/// What the sections of a view are declared with. Another one asks a new contribution, off the
/// image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewShape {
    /// Its rank among the views of its output: each has resources and passes of its own.
    pub rank: u32,
    /// The rank of its part in the buffers of the elimination it shares.
    pub part: u32,
    /// The size of its image.
    pub extent: Extent,
}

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
    /// The arguments of the draw of each view.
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
    let mut texture = |name: NameKey, format: TextureFormat| {
        set.texture(
            of_rank(name, shape.rank),
            &DeclaredTextureDesc {
                extent: shape.extent,
                format,
                mips: 1,
                layers: 1,
                samples: 1,
            },
        )
    };
    let visibility = texture(names::VISIBILITY, TextureFormat::R32Uint);
    let depth = texture(names::DEPTH, TextureFormat::Depth32Float);
    let color = texture(names::COLOR, TextureFormat::Rgba16Float);
    set.export_texture(color, Use::Sampled(ReadStage::Fragment))?;
    Ok(ViewResources {
        scene: culled.scene,
        views: culled.views,
        part: shape.part,
        counts: culled.counts,
        instances: culled.instances,
        first_instance: shape.part.saturating_mul(culled.shape.slots),
        meshlets: culled.meshlets,
        first_meshlet: shape.part.saturating_mul(culled.shape.visible_meshlets),
        draws: culled.draws,
        visibility,
        depth,
        color,
    })
}

/// The visibility buffer, by one indirect draw.
struct RasterPass {
    pipeline: PipelineId,
    view: ViewResources,
    scene: BufferRead,
    views: BufferRead,
    instances: BufferRead,
    list: BufferRead,
    draws: BufferRead,
}

impl PassRecord for RasterPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        SAME_COMMANDS
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = RasterPush {
            scene: ctx.bind(self.scene.token()).0,
            views: ctx.bind(self.views.token()).0,
            instances: ctx.bind(self.instances.token()).0,
            list: ctx.bind(self.list.token()).0,
            view: self.view.part,
            first_instance: self.view.first_instance,
            first_meshlet: self.view.first_meshlet,
            reserved: 0,
        };
        let mut draw = arguments(ctx, self.draws)?;
        draw.offset += u64::from(self.view.part) * DRAW_BYTES;
        draw.bytes = DRAW_BYTES;
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().draw_one_indirect(draw);
        Ok(())
    }
}

/// Declares the section `Geometry` of a view, after its elimination.
pub fn declare_geometry(
    set: &mut PassSetBuilder,
    shape: &ViewShape,
    view: &ViewResources,
    pipelines: &ViewPipelines,
) {
    const VERTEX: ReadStage = ReadStage::Vertex;
    let mut pass = set.pass(of_rank(names::RASTER_PASS, shape.rank));
    pass.pipeline(pipelines.raster_instances);
    // An empty pixel is the one whose depth stays zero: the farthest, the depth being reversed.
    let empty = LoadAction::Clear([0.0; t3dd_math::VEC4_AXES]);
    pass.color(view.visibility, empty, StoreAction::Store);
    pass.depth(view.depth, empty, StoreAction::Store, true);
    let record = RasterPass {
        pipeline: pipelines.raster_instances,
        view: *view,
        scene: pass.storage_read_buffer(view.scene, VERTEX),
        views: pass.storage_read_buffer(view.views, VERTEX),
        instances: pass.storage_read_buffer(view.instances, VERTEX),
        list: pass.storage_read_buffer(view.meshlets, VERTEX),
        draws: pass.indirect_args(view.draws),
    };
    pass.record(Box::new(record));
}

/// The plain light on the visibility buffer. It reads the light the processor writes for the image:
/// it records at each image.
struct ShadePass {
    pipeline: PipelineId,
    values: Arc<ViewValues>,
    view: ViewResources,
    scene: BufferRead,
    views: BufferRead,
    instances: BufferRead,
    list: BufferRead,
    visibility: TextureRead,
    depth: TextureRead,
    color: TextureWrite,
}

impl PassRecord for ShadePass {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let extent = ctx.extent();
        let [light, light_at] = upload(ctx, core::iter::once(self.values.light()))?;
        let push = ShadePush {
            light,
            light_at,
            extent,
            scene: ctx.bind(self.scene.token()).0,
            views: ctx.bind(self.views.token()).0,
            instances: ctx.bind(self.instances.token()).0,
            list: ctx.bind(self.list.token()).0,
            view: self.view.part,
            first_instance: self.view.first_instance,
            first_meshlet: self.view.first_meshlet,
            visibility: ctx.bind(self.visibility.token()).0,
            depth: ctx.bind(self.depth.token()).0,
            color: ctx.bind(self.color.token()).0,
            ..ShadePush::default()
        };
        begin(ctx, self.pipeline, &push)?;
        let [width, height] = extent.map(|side| side.div_ceil(SHADE_GROUP_SIDE));
        ctx.recorder().dispatch([width, height, 1]);
        Ok(())
    }
}

/// Declares the section `Lighting` of a view: its colour is written whole.
pub fn declare_lighting(
    set: &mut PassSetBuilder,
    shape: &ViewShape,
    view: &ViewResources,
    pipelines: &ViewPipelines,
    values: &Arc<ViewValues>,
) {
    const COMPUTE: ReadStage = ReadStage::Compute;
    let mut pass = set.pass(of_rank(names::SHADE_PASS, shape.rank));
    pass.pipeline(pipelines.shade_plain).keeps_output();
    let record = ShadePass {
        pipeline: pipelines.shade_plain,
        values: Arc::clone(values),
        view: *view,
        scene: pass.storage_read_buffer(view.scene, COMPUTE),
        views: pass.storage_read_buffer(view.views, COMPUTE),
        instances: pass.storage_read_buffer(view.instances, COMPUTE),
        list: pass.storage_read_buffer(view.meshlets, COMPUTE),
        visibility: pass.storage_read(view.visibility, COMPUTE, None),
        depth: pass.storage_read(view.depth, COMPUTE, None),
        color: pass.storage_write(view.color, COMPUTE, None),
    };
    pass.full_write(record.color.token());
    pass.record(Box::new(record));
}
