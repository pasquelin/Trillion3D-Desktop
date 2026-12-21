//! The passes of a view, in the contribution of its output
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.9): its constants, the culling of the instances then of the meshlets, the visibility buffer,
//! the plain light. The processor records the same few commands whatever the scene: the card says
//! how much there is.
//!
//! The section of the scene comes before, in the same contribution, and gives `scene`: the table of
//! the scene stands for all the buffers it names, so that its writing and its readings are ordered.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use t3dd_base::{HasErrorCode, NameKey};
use t3dd_gpu::{BufferRange, LoadAction, PipelineId, StoreAction, TextureFormat};
use t3dd_render_graph::{
    BufferRead, BufferReadWrite, BufferWrite, DeclaredBuffer, DeclaredBufferDesc, DeclaredTexture,
    CurrentTextures, DeclaredTextureDesc, Extent, ImageFacts, PassContext, PassRecord, PassSetBuilder, ReadStage, RecordFault,
    RenderGraphError, TextureRead, TextureWrite, Use,
};

use crate::shaders::generated::{
    CameraBlock, CullCounts, CullInstancesPush, CullMeshletsPush, PlainLight, RasterPush,
    ShadePush, ViewSetupPush,
};

/// Fixed (format): the slots a group of `cull_instances` tests.
const SLOTS_PER_GROUP: u32 = 64;
/// Fixed (format): the side of a group of `shade_plain`, in pixels.
const SHADE_GROUP_SIDE: u32 = 8;
/// Fixed (platform): the most groups on one axis of a dispatch, on every card.
const AXIS_GROUPS: u32 = 65_535;
/// Fixed (format): the bytes of the constants of a view, its tail included.
const VIEW_BYTES: u64 = 224;
/// Fixed (format): the bytes of a visible instance.
const VISIBLE_INSTANCE_BYTES: u64 = 48;
/// Fixed (format): the bytes of a visible meshlet.
const VISIBLE_MESHLET_BYTES: u64 = 8;
/// Fixed (format): the bytes of the arguments of an indirect dispatch, and of an indirect draw.
const DISPATCH_BYTES: u64 = 12;
const DRAW_BYTES: u64 = 16;
/// Fixed (format): the words of the camera, and of the light.
const BLOCK_WORDS: usize = 16;

/// The names of the passes and of the resources of a view.
mod names {
    use t3dd_base::NameKey;

    macro_rules! names {
        ($($name:ident = $text:literal;)+) => {
            $(pub(super) const $name: NameKey = match NameKey::new($text) {
                Ok(name) => name,
                Err(_) => panic!("a name of the render follows the rule of the names"),
            };)+
        };
    }

    names! {
        VIEW = "render_view_constants";
        COUNTS = "render_cull_counts";
        INSTANCES = "render_visible_instances";
        MESHLETS = "render_visible_meshlets";
        DISPATCH = "render_meshlet_dispatch";
        DRAW = "render_meshlet_draw";
        VISIBILITY = "render_visibility";
        DEPTH = "render_depth";
        COLOR = "render_view_color";
        SETUP_PASS = "render_view_setup";
        CULL_INSTANCES_PASS = "render_cull_instances";
        DISPATCH_PASS = "render_write_dispatch";
        CULL_MESHLETS_PASS = "render_cull_meshlets";
        DRAW_PASS = "render_write_draw";
        RASTER_PASS = "render_raster_instances";
        SHADE_PASS = "render_shade_plain";
    }
}

/// The pipelines of a view, made at the loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewPipelines {
    /// `view_setup`.
    pub view_setup: PipelineId,
    /// `cull_instances`.
    pub cull_instances: PipelineId,
    /// `write_meshlet_dispatch`.
    pub write_meshlet_dispatch: PipelineId,
    /// `cull_meshlets`.
    pub cull_meshlets: PipelineId,
    /// `write_draw`.
    pub write_draw: PipelineId,
    /// `raster_vertex` and `raster_fragment`: one side, the depth reversed.
    pub raster_instances: PipelineId,
    /// `shade_plain`.
    pub shade_plain: PipelineId,
}

/// What a view is declared with. Another one asks a new contribution, off the image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewShape {
    /// Its rank among the views of its output: each has resources and passes of its own.
    pub rank: u32,
    /// The size of its image.
    pub extent: Extent,
    /// The slots of the scene: the room of the list of the visible instances.
    pub slots: u32,
    /// The room of the list of the visible meshlets (`cull::visible_capacity`).
    pub visible_meshlets: u32,
    /// `render.meshlet.max_triangles`.
    pub max_triangles: u32,
}

/// What a view reads at an image besides the scene: written before the plan of the image, read by
/// that plan and by the recording of its passes, which the order of the nodes puts after.
#[derive(Debug, Default)]
pub struct ViewValues {
    camera: [AtomicU32; BLOCK_WORDS],
    light: [AtomicU32; BLOCK_WORDS],
    slots: AtomicU32,
    due: AtomicBool,
}

impl ViewValues {
    /// Writes the values of the image to come: the camera, the light, the slots the scene reached;
    /// and whether the view has something to show that its kept colour does not (the switch of
    /// `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
    /// §3.17). Not due, none of its passes is submitted. Never written: not due.
    pub fn write(&self, camera: &CameraBlock, light: &PlainLight, slots: u32, due: bool) {
        self.due.store(due, Ordering::Relaxed);
        store(&self.camera, bytemuck::cast_ref(camera));
        store(&self.light, bytemuck::cast_ref(light));
        self.slots.store(slots, Ordering::Relaxed);
    }
}

/// Writes `words` in `held`. Relaxed: the nodes of the image order the writing and the readings.
fn store(held: &[AtomicU32; BLOCK_WORDS], words: &[u32; BLOCK_WORDS]) {
    for (held, word) in held.iter().zip(words) {
        held.store(*word, Ordering::Relaxed);
    }
}

/// The words of `held`.
fn load(held: &[AtomicU32; BLOCK_WORDS]) -> [u32; BLOCK_WORDS] {
    core::array::from_fn(|word| held[word].load(Ordering::Relaxed))
}

/// The resources of a view, for the sections that follow.
#[derive(Clone, Copy, Debug)]
pub struct ViewResources {
    /// The table of the scene.
    pub scene: DeclaredBuffer,
    /// The constants of the view.
    pub view: DeclaredBuffer,
    /// What its culling counts.
    pub counts: DeclaredBuffer,
    /// Its visible instances.
    pub instances: DeclaredBuffer,
    /// Its visible meshlets.
    pub meshlets: DeclaredBuffer,
    /// Its visibility buffer.
    pub visibility: DeclaredTexture,
    /// Its depth, reversed.
    pub depth: DeclaredTexture,
    /// Its colour, linear.
    pub color: DeclaredTexture,
}

/// What a refusal of the card is for the graph: the pass is skipped, counted, tried again.
fn fault(error: impl HasErrorCode) -> RecordFault {
    RecordFault { code: error.code() }
}

/// The groups, on a grid of two axes, that hold `groups` groups.
fn grid(groups: u32) -> [u32; 3] {
    [
        groups.min(AXIS_GROUPS),
        groups.div_ceil(AXIS_GROUPS).max(1),
        1,
    ]
}

/// Copies `words` in the upload ring for this image: where a shader reads them.
fn upload(ctx: &mut PassContext<'_>, words: &[u32]) -> Result<[u32; 2], RecordFault> {
    let bytes: &[u8] = bytemuck::cast_slice(words);
    let mut written = Ok(());
    let range = ctx
        .recorder()
        .upload(bytes.len(), &mut |ring| written = ring.write(0, bytes))
        .map_err(fault)?;
    written.map_err(fault)?;
    let span = ctx.recorder().upload_span(&range).map_err(fault)?;
    Ok([span.index.0, span.offset])
}

/// Sets `pipeline` and pushes `block`.
fn begin<P: Pod>(
    ctx: &mut PassContext<'_>,
    pipeline: PipelineId,
    block: &P,
) -> Result<(), RecordFault> {
    ctx.set_pipeline(pipeline).map_err(fault)?;
    ctx.recorder()
        .push_data(bytemuck::bytes_of(block))
        .map_err(fault)
}

/// The range of the arguments `token` names.
fn arguments(ctx: &PassContext<'_>, token: BufferRead) -> Result<BufferRange, RecordFault> {
    ctx.range(token).ok_or(RecordFault {
        code: RenderGraphError::UnknownResource.code(),
    })
}

/// A pass of a view, skipped with the whole view when nothing it shows changed.
struct Switched<P> {
    values: Arc<ViewValues>,
    pass: P,
}

impl<P: PassRecord> PassRecord for Switched<P> {
    fn due(&self, _image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        self.values.due.load(Ordering::Relaxed)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        self.pass.record(ctx, items)
    }
}

/// `pass` under the switch of its view.
fn switched(values: &Arc<ViewValues>, pass: impl PassRecord) -> Box<dyn PassRecord> {
    Box::new(Switched {
        values: Arc::clone(values),
        pass,
    })
}

/// The camera read, the constants of the view written, its counts emptied.
struct SetupPass {
    pipeline: PipelineId,
    values: Arc<ViewValues>,
    view: BufferWrite,
    counts: BufferWrite,
}

impl PassRecord for SetupPass {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let camera = upload(ctx, &load(&self.values.camera))?;
        let push = ViewSetupPush {
            camera,
            view: ctx.bind(self.view.token()).0,
            counts: ctx.bind(self.counts.token()).0,
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch([1, 1, 1]);
        Ok(())
    }
}

/// The instances of the scene tested; then, as a pass of its own after a cut, the arguments of the
/// dispatch of the meshlets.
struct InstancesPass {
    pipeline: PipelineId,
    values: Arc<ViewValues>,
    scene: BufferRead,
    view: BufferRead,
    counts: BufferReadWrite,
    list: BufferWrite,
}

impl PassRecord for InstancesPass {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let slots = self.values.slots.load(Ordering::Relaxed);
        if slots == 0 {
            return Ok(());
        }
        let groups = grid(slots.div_ceil(SLOTS_PER_GROUP));
        let push = CullInstancesPush {
            scene: ctx.bind(self.scene.token()).0,
            view: ctx.bind(self.view.token()).0,
            counts: ctx.bind(self.counts.token()).0,
            list: ctx.bind(self.list.token()).0,
            slots,
            grid_width: groups[0],
            ..CullInstancesPush::zeroed()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch(groups);
        Ok(())
    }
}

/// The arguments of the dispatch of the meshlets.
struct DispatchPass {
    pipeline: PipelineId,
    counts: BufferRead,
    arguments: BufferWrite,
}

impl PassRecord for DispatchPass {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = CullInstancesPush {
            counts: ctx.bind(self.counts.token()).0,
            arguments: ctx.bind(self.arguments.token()).0,
            ..CullInstancesPush::zeroed()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch([1, 1, 1]);
        Ok(())
    }
}

/// The meshlets of the visible instances tested, one group per instance.
struct MeshletsPass {
    pipeline: PipelineId,
    capacity: u32,
    scene: BufferRead,
    view: BufferRead,
    instances: BufferRead,
    dispatch: BufferRead,
    counts: BufferReadWrite,
    list: BufferWrite,
}

impl PassRecord for MeshletsPass {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = CullMeshletsPush {
            scene: ctx.bind(self.scene.token()).0,
            view: ctx.bind(self.view.token()).0,
            counts: ctx.bind(self.counts.token()).0,
            instances: ctx.bind(self.instances.token()).0,
            list: ctx.bind(self.list.token()).0,
            capacity: self.capacity,
            ..CullMeshletsPush::zeroed()
        };
        let groups = arguments(ctx, self.dispatch)?;
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch_indirect(groups);
        Ok(())
    }
}

/// The record of the indirect draw, written by the card.
struct DrawPass {
    pipeline: PipelineId,
    capacity: u32,
    max_triangles: u32,
    counts: BufferReadWrite,
    arguments: BufferWrite,
}

impl PassRecord for DrawPass {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = CullMeshletsPush {
            counts: ctx.bind(self.counts.token()).0,
            arguments: ctx.bind(self.arguments.token()).0,
            capacity: self.capacity,
            max_triangles: self.max_triangles,
            ..CullMeshletsPush::zeroed()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch([1, 1, 1]);
        Ok(())
    }
}

/// The visibility buffer, by one indirect draw.
struct RasterPass {
    pipeline: PipelineId,
    scene: BufferRead,
    view: BufferRead,
    instances: BufferRead,
    list: BufferRead,
    draw: BufferRead,
}

impl PassRecord for RasterPass {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = RasterPush {
            scene: ctx.bind(self.scene.token()).0,
            view: ctx.bind(self.view.token()).0,
            instances: ctx.bind(self.instances.token()).0,
            list: ctx.bind(self.list.token()).0,
        };
        let draw = arguments(ctx, self.draw)?;
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().draw_one_indirect(draw);
        Ok(())
    }
}

/// The plain light on the visibility buffer.
struct ShadePass {
    pipeline: PipelineId,
    values: Arc<ViewValues>,
    scene: BufferRead,
    view: BufferRead,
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
        let light = upload(ctx, &load(&self.values.light))?;
        let push = ShadePush {
            light,
            extent,
            scene: ctx.bind(self.scene.token()).0,
            view: ctx.bind(self.view.token()).0,
            instances: ctx.bind(self.instances.token()).0,
            list: ctx.bind(self.list.token()).0,
            visibility: ctx.bind(self.visibility.token()).0,
            depth: ctx.bind(self.depth.token()).0,
            color: ctx.bind(self.color.token()).0,
            reserved: 0,
        };
        begin(ctx, self.pipeline, &push)?;
        let [width, height] = extent.map(|side| side.div_ceil(SHADE_GROUP_SIDE));
        ctx.recorder().dispatch([width, height, 1]);
        Ok(())
    }
}

/// `name` for the view `rank` of an output. A rank whose text does not fit gives the name of the
/// first view, which the builder refuses as taken.
fn of_view(name: NameKey, rank: u32) -> NameKey {
    if rank == 0 {
        return name;
    }
    NameKey::new(&format!("{}_{rank}", name.as_str())).unwrap_or(name)
}

/// Declares the passes of a view after the section of the scene, whose table is `scene`: its
/// colour, linear, is kept and read by the fragments that show it. Off the image.
///
/// # Errors
///
/// What the graph refuses of the export; any other refusal is said by `PassSetBuilder::finish`.
pub fn declare_view(
    set: &mut PassSetBuilder,
    scene: DeclaredBuffer,
    shape: &ViewShape,
    pipelines: &ViewPipelines,
    values: &Arc<ViewValues>,
) -> Result<ViewResources, RenderGraphError> {
    const COMPUTE: ReadStage = ReadStage::Compute;
    let named = |name: NameKey| of_view(name, shape.rank);
    let mut buffer = |name: NameKey, bytes: u64| {
        set.buffer(named(name), &DeclaredBufferDesc { bytes })
    };
    let view = buffer(names::VIEW, VIEW_BYTES);
    let counts = buffer(
        names::COUNTS,
        t3dd_base::saturated_u64(size_of::<CullCounts>()),
    );
    let instances = buffer(
        names::INSTANCES,
        u64::from(shape.slots.max(1)) * VISIBLE_INSTANCE_BYTES,
    );
    let meshlets = buffer(
        names::MESHLETS,
        u64::from(shape.visible_meshlets.max(1)) * VISIBLE_MESHLET_BYTES,
    );
    let dispatch = buffer(names::DISPATCH, DISPATCH_BYTES);
    let draw = buffer(names::DRAW, DRAW_BYTES);
    let mut texture = |name: NameKey, format: TextureFormat| {
        set.texture(
            named(name),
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

    let mut pass = set.pass(named(names::SETUP_PASS));
    pass.pipeline(pipelines.view_setup);
    let record = SetupPass {
        pipeline: pipelines.view_setup,
        values: Arc::clone(values),
        view: pass.storage_write_buffer(view, COMPUTE),
        counts: pass.storage_write_buffer(counts, COMPUTE),
    };
    pass.full_write(record.view.token())
        .full_write(record.counts.token());
    pass.optional().record(switched(values, record));

    let mut pass = set.pass(named(names::CULL_INSTANCES_PASS));
    pass.pipeline(pipelines.cull_instances);
    let record = InstancesPass {
        pipeline: pipelines.cull_instances,
        values: Arc::clone(values),
        scene: pass.storage_read_buffer(scene, COMPUTE),
        view: pass.storage_read_buffer(view, COMPUTE),
        counts: pass.storage_rw_buffer(counts, COMPUTE),
        list: pass.storage_write_buffer(instances, COMPUTE),
    };
    // Only the places the count reaches are read: nothing of an older content shows.
    pass.full_write(record.list.token());
    pass.optional().record(switched(values, record));

    let mut pass = set.pass(named(names::DISPATCH_PASS));
    pass.pipeline(pipelines.write_meshlet_dispatch);
    let record = DispatchPass {
        pipeline: pipelines.write_meshlet_dispatch,
        counts: pass.storage_read_buffer(counts, COMPUTE),
        arguments: pass.storage_write_buffer(dispatch, COMPUTE),
    };
    pass.full_write(record.arguments.token());
    pass.optional().record(switched(values, record));

    let mut pass = set.pass(named(names::CULL_MESHLETS_PASS));
    pass.pipeline(pipelines.cull_meshlets);
    let record = MeshletsPass {
        pipeline: pipelines.cull_meshlets,
        capacity: shape.visible_meshlets,
        scene: pass.storage_read_buffer(scene, COMPUTE),
        view: pass.storage_read_buffer(view, COMPUTE),
        instances: pass.storage_read_buffer(instances, COMPUTE),
        dispatch: pass.indirect_args(dispatch),
        counts: pass.storage_rw_buffer(counts, COMPUTE),
        list: pass.storage_write_buffer(meshlets, COMPUTE),
    };
    pass.full_write(record.list.token());
    pass.optional().record(switched(values, record));

    let mut pass = set.pass(named(names::DRAW_PASS));
    pass.pipeline(pipelines.write_draw);
    let record = DrawPass {
        pipeline: pipelines.write_draw,
        capacity: shape.visible_meshlets,
        max_triangles: shape.max_triangles,
        counts: pass.storage_rw_buffer(counts, COMPUTE),
        arguments: pass.storage_write_buffer(draw, COMPUTE),
    };
    pass.full_write(record.arguments.token());
    pass.optional().record(switched(values, record));

    let mut pass = set.pass(named(names::RASTER_PASS));
    pass.pipeline(pipelines.raster_instances);
    // An empty pixel is the one whose depth stays zero: the farthest, the depth being reversed.
    let empty = LoadAction::Clear([0.0; t3dd_math::VEC4_AXES]);
    pass.color(visibility, empty, StoreAction::Store);
    pass.depth(depth, empty, StoreAction::Store, true);
    let record = RasterPass {
        pipeline: pipelines.raster_instances,
        scene: pass.storage_read_buffer(scene, ReadStage::Vertex),
        view: pass.storage_read_buffer(view, ReadStage::Vertex),
        instances: pass.storage_read_buffer(instances, ReadStage::Vertex),
        list: pass.storage_read_buffer(meshlets, ReadStage::Vertex),
        draw: pass.indirect_args(draw),
    };
    pass.optional().record(switched(values, record));

    let mut pass = set.pass(named(names::SHADE_PASS));
    pass.pipeline(pipelines.shade_plain).keeps_output();
    let record = ShadePass {
        pipeline: pipelines.shade_plain,
        values: Arc::clone(values),
        scene: pass.storage_read_buffer(scene, COMPUTE),
        view: pass.storage_read_buffer(view, COMPUTE),
        instances: pass.storage_read_buffer(instances, COMPUTE),
        list: pass.storage_read_buffer(meshlets, COMPUTE),
        visibility: pass.storage_read(visibility, COMPUTE, None),
        depth: pass.storage_read(depth, COMPUTE, None),
        color: pass.storage_write(color, COMPUTE, None),
    };
    pass.full_write(record.color.token());
    pass.optional().record(switched(values, record));

    Ok(ViewResources {
        scene,
        view,
        counts,
        instances,
        meshlets,
        visibility,
        depth,
        color,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid holds every group asked, no axis past the bound of the cards. Fault to see failing:
    /// the second axis rounded down.
    #[test]
    fn a_grid_holds_every_group() {
        for groups in [1, 64, AXIS_GROUPS, AXIS_GROUPS + 1, 1 << 20] {
            let [width, height, depth] = grid(groups);
            assert!(width <= AXIS_GROUPS && height <= AXIS_GROUPS && depth == 1);
            assert!(u64::from(width) * u64::from(height) >= u64::from(groups));
        }
    }

    /// Two views of one output never share a name. Fault to see failing: the rank left out.
    #[test]
    fn each_view_has_names_of_its_own() {
        assert_eq!(of_view(names::DEPTH, 0), names::DEPTH);
        assert_ne!(of_view(names::DEPTH, 1), names::DEPTH);
        assert_ne!(of_view(names::DEPTH, 1), of_view(names::DEPTH, 2));
        // The longest name still takes a rank of three digits.
        assert_ne!(of_view(names::INSTANCES, 255), names::INSTANCES);
    }

    /// The values an image writes are those its passes read. Fault to see failing: the light
    /// written over the camera.
    #[test]
    fn the_values_of_an_image_are_read_back() {
        let camera = CameraBlock {
            near_m: 0.05,
            layers: 3,
            ..CameraBlock::default()
        };
        let light = PlainLight {
            exposure: 2.0,
            ..PlainLight::default()
        };
        let values = ViewValues::default();
        assert!(!values.due.load(Ordering::Relaxed));
        values.write(&camera, &light, 9, true);
        assert!(values.due.load(Ordering::Relaxed));
        assert_eq!(bytemuck::cast::<_, CameraBlock>(load(&values.camera)), camera);
        assert_eq!(bytemuck::cast::<_, PlainLight>(load(&values.light)), light);
        assert_eq!(values.slots.load(Ordering::Relaxed), 9);
    }
}
