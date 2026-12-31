//! The sections of one view after the elimination, in the contribution of its output
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.9): the visibility buffer, then the plain light.

use core::num::NonZeroU32;
use std::sync::Arc;

use t3dd_base::ErrorCode;
use t3dd_gpu::{LoadAction, PipelineId, StoreAction, TextureId};
use t3dd_render_graph::{
    BufferRead, CurrentTextures, ImageFacts, OutputExtent, PassContext, PassRecord, PassSetBuilder,
    ReadStage, RecordFault, Stamp, TextureRead, TextureWrite,
};

use super::culling::MeshletPart;
use super::passes::{
    ViewPipelines, ViewRanks, ViewValues, arguments, begin, names, of_rank, stamp_of, upload,
};
use super::resources::ViewResources;
use super::table::ShownView;
use crate::codes::SCENE_NOT_THERE;
use crate::raster::groups::{GROUPS, draw_of};
use crate::scene::lot::SceneLink;
use crate::shaders::generated::{RasterPush, ShadePush};

/// Fixed (format): the side of a group of `shade_plain`, in pixels.
const SHADE_GROUP_SIDE: u32 = 8;

/// Fixed (format): the bits of a side in the stamp of an extent.
const SIDE_BITS: u32 = 32;

/// What the sections of a view are declared with. Another one asks a new contribution, off the
/// image.
#[derive(Clone, Debug)]
pub struct ViewShape {
    /// Its rank among the views of its output: each has resources and passes of its own.
    pub rank: u32,
    /// The rank of its part in the buffers of the elimination it shares.
    pub part: u32,
    /// Its part of the list of the visible meshlets.
    pub meshlets: MeshletPart,
    /// The size of its image, written in the head of each image, never past that of the output: a
    /// view that changes size keeps its targets.
    pub extent: OutputExtent,
    /// What its passes read at an image, and whether it has one to draw.
    pub values: Arc<ViewValues>,
    /// Whether its passes are off while it has nothing new to show: `false` with a hook that draws
    /// at each image.
    pub rests: bool,
}

impl ViewShape {
    /// Whether the view is drawn at the image `image`.
    pub(crate) fn is_drawn(&self, image: &ImageFacts) -> bool {
        !self.rests || self.values.switch.is_due(image.form())
    }
}

/// The place that says which image shows a view, and in which texture.
#[derive(Clone)]
pub(crate) struct ShownNote {
    /// The generation of the view.
    pub(crate) generation: NonZeroU32,
    pub(crate) shown: Arc<ShownView>,
    /// The scene, whose lot counts the images.
    pub(crate) link: Arc<SceneLink>,
    /// The ranks that name the passes of the view.
    pub(crate) ranks: ViewRanks,
}

impl ShownNote {
    /// The image of `facts`, `image` for its scene, writes `texture` for the view. In an image.
    pub(crate) fn say(&self, facts: &ImageFacts, texture: TextureId, image: u64) {
        self.shown.note(self.generation, texture, image);
        let drawn = (facts.form(), facts.image());
        self.shown.note_drawn(self.generation, self.ranks, drawn);
    }
}

/// The visibility buffer, by one indirect draw per group.
struct RasterPass {
    pipelines: [PipelineId; GROUPS],
    shape: ViewShape,
    view: ViewResources,
    scene: BufferRead,
    views: BufferRead,
    instances: BufferRead,
    list: BufferRead,
    heads: BufferRead,
    draws: BufferRead,
}

impl PassRecord for RasterPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        let [width, height] = self.shape.extent.read();
        // A side has at most 2^16 texels: never the stamp that always records.
        Stamp((u64::from(height) << SIDE_BITS) | u64::from(width))
    }

    fn due(&self, image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        self.shape.is_drawn(image)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        // The draw covers the whole of its targets, larger than the image of the output.
        let target = ctx.facts().capacity();
        let view = self.shape.extent.read();
        let push = RasterPush {
            scene: ctx.bind(self.scene.token()).0,
            views: ctx.bind(self.views.token()).0,
            instances: ctx.bind(self.instances.token()).0,
            list: ctx.bind(self.list.token()).0,
            view: self.view.part,
            first_instance: self.view.first_instance,
            first_meshlet: self.view.first_meshlet,
            heads: ctx.bind(self.heads.token()).0,
            // An image has at most 2^16 pixels a side: exact.
            covered: core::array::from_fn(|axis| view[axis] as f32 / target[axis].max(1) as f32),
            ..RasterPush::default()
        };
        let draws = arguments(ctx, self.draws)?;
        for (material_group, pipeline) in (0_u32..).zip(self.pipelines) {
            let push = RasterPush {
                material_group,
                ..push
            };
            begin(ctx, pipeline, &push)?;
            let draw = draw_of(draws, self.view.part, material_group);
            ctx.recorder().draw_one_indirect(draw);
        }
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
    for pipeline in pipelines.raster {
        pass.pipeline(pipeline);
    }
    if shape.rests {
        pass.optional();
    }
    // An empty pixel is the one whose depth stays zero: the farthest, the depth being reversed.
    let empty = LoadAction::Clear([0.0; t3dd_math::VEC4_AXES]);
    pass.color(view.visibility, empty, StoreAction::Store);
    pass.depth(view.depth, empty, StoreAction::Store, true);
    let record = RasterPass {
        pipelines: pipelines.raster,
        shape: shape.clone(),
        view: *view,
        scene: pass.storage_read_buffer(view.scene, VERTEX),
        views: pass.storage_read_buffer(view.views, VERTEX),
        instances: pass.storage_read_buffer(view.instances, VERTEX),
        list: pass.storage_read_buffer(view.meshlets, VERTEX),
        heads: pass.storage_read_buffer(view.heads, VERTEX),
        draws: pass.indirect_args(view.draws),
    };
    pass.record(Box::new(record));
}

/// The plain light on the visibility buffer. It reads the light the processor writes for the image:
/// it records at each image the view is drawn at.
struct ShadePass {
    pipeline: PipelineId,
    shape: ViewShape,
    note: ShownNote,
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
    /// Not a lot the point of service settles at this instant: the next image finds it.
    fn blames(&self, code: ErrorCode) -> bool {
        code != SCENE_NOT_THERE
    }

    fn stamp(&self, image: &ImageFacts) -> Stamp {
        stamp_of(self.shape.is_drawn(image))
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let extent = self.shape.extent.read();
        let [light, light_at] = upload(ctx, core::iter::once(self.shape.values.light()))?;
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
        // Said here, by a pass left out with its view: one that runs without it would name a colour
        // nothing writes at this image.
        let image = self.note.link.lots.read(|lot| lot.serial);
        let image = image.ok_or(RecordFault {
            code: SCENE_NOT_THERE,
        })?;
        if let Some(texture) = ctx.texture(self.color.token()) {
            self.note.say(ctx.facts(), texture, image);
        }
        Ok(())
    }
}

/// Declares the section `Lighting` of a view: its colour is written whole, and `note` says so.
pub(crate) fn declare_lighting(
    set: &mut PassSetBuilder,
    shape: &ViewShape,
    view: &ViewResources,
    pipelines: &ViewPipelines,
    note: ShownNote,
) {
    const COMPUTE: ReadStage = ReadStage::Compute;
    let mut pass = set.pass(of_rank(names::SHADE_PASS, shape.rank));
    pass.pipeline(pipelines.shade_plain).keeps_output();
    let record = ShadePass {
        pipeline: pipelines.shade_plain,
        shape: shape.clone(),
        note,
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
