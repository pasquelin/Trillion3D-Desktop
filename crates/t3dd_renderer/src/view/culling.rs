//! The elimination of the views an output shows of one world: one pass of each kind for all of
//! them, a dimension of its dispatch per view, their lists one after the other in the same buffers
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.8, §3.9). The processor records the same few commands whatever the scene and whatever the
//! views: the card says how much there is.
//!
//! The section of the scene comes before, in the same contribution, and gives `scene`: the table of
//! the scene stands for all the buffers it names, so that its writing and its readings are ordered.
//!
//! Only `view_setup` reads a camera (§3.17): it records at each image that a view has to draw, and
//! is off with everything that follows it when none has. The other passes say the stamp of what
//! they depend on, so that the graph sends their kept tape again.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use t3dd_base::{NameKey, saturated_u32, saturated_u64};
use t3dd_gpu::PipelineId;
use t3dd_render_graph::{
    BufferRead, BufferReadWrite, BufferWrite, CurrentTextures, DeclaredBuffer, DeclaredBufferDesc,
    ImageFacts, PassContext, PassRecord, PassSetBuilder, ReadStage, RecordFault, Stamp,
};

use super::passes::{
    SAME_COMMANDS, ViewPipelines, ViewValues, arguments, begin, grid, names, of_rank, stamp_of,
    upload,
};
use crate::scene::intake::ImagesMade;
use crate::shaders::generated::{CullCounts, CullInstancesPush, CullMeshletsPush, ViewSetupPush};

/// Fixed (format): the slots a group of `cull_instances` tests.
const SLOTS_PER_GROUP: u32 = 64;
/// Fixed (format): the bytes of the constants of a view, its tail included.
const VIEW_BYTES: u64 = 224;
/// Fixed (format): the bytes of a visible instance.
pub(crate) const VISIBLE_INSTANCE_BYTES: u64 = 48;
/// Fixed (format): the bytes of a visible meshlet.
pub(crate) const VISIBLE_MESHLET_BYTES: u64 = 8;
/// Fixed (format): the bytes of the arguments of an indirect dispatch.
const DISPATCH_BYTES: u64 = 12;
/// Fixed (format): the bytes of the arguments of an indirect draw.
pub(super) const DRAW_BYTES: u64 = 16;

/// What the elimination of the views of one world is declared with. Another one asks a new
/// contribution, off the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CullShape {
    /// The rank of the world among those its output shows: each has passes of its own.
    pub world: u32,
    /// The slots of the scene: the room each view has in the list of the visible instances.
    pub slots: u32,
    /// The room each view has in the list of the visible meshlets (`cull::visible_capacity`).
    pub visible_meshlets: u32,
    /// `render.meshlet.max_triangles`.
    pub max_triangles: u32,
}

/// Fixed (format): the hundredth of the memory of the card the state of the views holds in, by the
/// rule of `render.views.max_per_image`.
const BUDGET_PART: u64 = 100;

/// The most views whose state holds in a hundredth of `budget_bytes`, each with room for `slots`
/// instances and `visible_meshlets` meshlets; at least one.
pub fn most_views(budget_bytes: u64, slots: u32, visible_meshlets: u32) -> u32 {
    let state = VIEW_BYTES
        + saturated_u64(size_of::<CullCounts>())
        + DRAW_BYTES
        + DISPATCH_BYTES
        + u64::from(slots) * VISIBLE_INSTANCE_BYTES
        + u64::from(visible_meshlets) * VISIBLE_MESHLET_BYTES;
    t3dd_base::saturated_u32_of(budget_bytes / BUDGET_PART / state).max(1)
}

/// How far the slots of a scene are used, written in the head of the image, read by the recording
/// of the elimination, which the order of the nodes puts after.
#[derive(Debug, Default)]
pub struct SceneReach(AtomicU32);

impl SceneReach {
    /// Writes the slots the scene reached.
    pub fn write(&self, slots: u32) {
        self.0.store(slots, Ordering::Relaxed);
    }

    /// The slots the scene reached.
    pub fn slots(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

/// The buffers the elimination of the views of one world fills, one part per view.
#[derive(Clone, Copy, Debug)]
pub struct CulledViews {
    /// The table of the scene.
    pub scene: DeclaredBuffer,
    /// The constants of the views.
    pub views: DeclaredBuffer,
    /// What the elimination counts.
    pub counts: DeclaredBuffer,
    /// The visible instances.
    pub instances: DeclaredBuffer,
    /// The visible meshlets.
    pub meshlets: DeclaredBuffer,
    /// The arguments of the draw of each view.
    pub draws: DeclaredBuffer,
    /// What it was declared with.
    pub shape: CullShape,
}

/// The cameras read, the constants of the views written, their counts emptied.
struct SetupPass {
    pipeline: PipelineId,
    values: Box<[Arc<ViewValues>]>,
    /// Told that an image draws no view; `None` when a view is drawn whatever changed.
    rests: Option<Arc<ImagesMade>>,
    views: BufferWrite,
    counts: BufferWrite,
}

impl SetupPass {
    /// Whether a view has an image to draw.
    fn is_due(&self, image: &ImageFacts) -> bool {
        self.rests.is_none()
            || self
                .values
                .iter()
                .any(|values| values.switch.is_due(image.form()))
    }
}

impl PassRecord for SetupPass {
    fn stamp(&self, image: &ImageFacts) -> Stamp {
        stamp_of(self.is_due(image))
    }

    fn due(&self, image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        let due = self.is_due(image);
        if let Some(images) = self.rests.as_ref().filter(|_| !due) {
            images.note_idle();
        }
        due
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let [cameras, cameras_at] = upload(ctx, self.values.iter().map(|values| values.camera()))?;
        let push = ViewSetupPush {
            cameras,
            cameras_at,
            views: ctx.bind(self.views.token()).0,
            counts: ctx.bind(self.counts.token()).0,
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder()
            .dispatch([saturated_u32(self.values.len()), 1, 1]);
        Ok(())
    }
}

/// The instances of the scene tested for each view.
struct InstancesPass {
    pipeline: PipelineId,
    reach: Arc<SceneReach>,
    views_shown: u32,
    instance_capacity: u32,
    scene: BufferRead,
    views: BufferRead,
    counts: BufferReadWrite,
    list: BufferWrite,
}

impl PassRecord for InstancesPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(u64::from(self.reach.slots()))
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        // A scene that grew past the declared room is declared again; until then, what fits.
        let slots = self.reach.slots().min(self.instance_capacity);
        if slots == 0 {
            return Ok(());
        }
        let [width, height, _] = grid(slots.div_ceil(SLOTS_PER_GROUP));
        let push = CullInstancesPush {
            scene: ctx.bind(self.scene.token()).0,
            views: ctx.bind(self.views.token()).0,
            counts: ctx.bind(self.counts.token()).0,
            list: ctx.bind(self.list.token()).0,
            slots,
            grid_width: width,
            instance_capacity: self.instance_capacity,
            ..CullInstancesPush::default()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch([width, height, self.views_shown]);
        Ok(())
    }
}

/// The arguments of the dispatch of the meshlets.
struct DispatchPass {
    pipeline: PipelineId,
    views_shown: u32,
    counts: BufferRead,
    arguments: BufferWrite,
}

impl PassRecord for DispatchPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        SAME_COMMANDS
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = CullInstancesPush {
            counts: ctx.bind(self.counts.token()).0,
            arguments: ctx.bind(self.arguments.token()).0,
            view_count: self.views_shown,
            ..CullInstancesPush::default()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch([1, 1, 1]);
        Ok(())
    }
}

/// The meshlets of the visible instances tested, one group per instance of a view.
struct MeshletsPass {
    pipeline: PipelineId,
    shape: CullShape,
    scene: BufferRead,
    views: BufferRead,
    instances: BufferRead,
    dispatch: BufferRead,
    counts: BufferReadWrite,
    list: BufferWrite,
}

impl PassRecord for MeshletsPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        SAME_COMMANDS
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = CullMeshletsPush {
            scene: ctx.bind(self.scene.token()).0,
            views: ctx.bind(self.views.token()).0,
            counts: ctx.bind(self.counts.token()).0,
            instances: ctx.bind(self.instances.token()).0,
            list: ctx.bind(self.list.token()).0,
            meshlet_capacity: self.shape.visible_meshlets,
            instance_capacity: self.shape.slots,
            ..CullMeshletsPush::default()
        };
        let groups = arguments(ctx, self.dispatch)?;
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch_indirect(groups);
        Ok(())
    }
}

/// The records of the indirect draws, written by the card, one per view.
struct DrawsPass {
    pipeline: PipelineId,
    shape: CullShape,
    views_shown: u32,
    counts: BufferReadWrite,
    arguments: BufferWrite,
}

impl PassRecord for DrawsPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        SAME_COMMANDS
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = CullMeshletsPush {
            counts: ctx.bind(self.counts.token()).0,
            arguments: ctx.bind(self.arguments.token()).0,
            meshlet_capacity: self.shape.visible_meshlets,
            max_triangles: self.shape.max_triangles,
            ..CullMeshletsPush::default()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch([self.views_shown, 1, 1]);
        Ok(())
    }
}

/// Declares the elimination of the views of one world, after the section of the scene whose table
/// is `scene`: `values` gives a camera per view, in the order of the parts of the buffers. With
/// `rests`, an image where no view has anything new is off, and says so there. Off the image.
pub fn declare_culling(
    set: &mut PassSetBuilder,
    scene: DeclaredBuffer,
    shape: &CullShape,
    values: &[Arc<ViewValues>],
    (reach, rests): (&Arc<SceneReach>, Option<&Arc<ImagesMade>>),
    pipelines: &ViewPipelines,
) -> CulledViews {
    const COMPUTE: ReadStage = ReadStage::Compute;
    let named = |name: NameKey| of_rank(name, shape.world);
    let views_shown = saturated_u32(values.len());
    // Never empty: a scene without an instance keeps a room of one.
    let shape = CullShape {
        slots: shape.slots.max(1),
        visible_meshlets: shape.visible_meshlets.max(1),
        ..*shape
    };
    let mut buffer = |name: NameKey, bytes: u64| {
        set.buffer(
            named(name),
            &DeclaredBufferDesc {
                bytes: bytes * u64::from(views_shown.max(1)),
            },
        )
    };
    let views = buffer(names::VIEWS, VIEW_BYTES);
    let counts = buffer(names::COUNTS, saturated_u64(size_of::<CullCounts>()));
    let instances = buffer(
        names::INSTANCES,
        u64::from(shape.slots) * VISIBLE_INSTANCE_BYTES,
    );
    let meshlets = buffer(
        names::MESHLETS,
        u64::from(shape.visible_meshlets) * VISIBLE_MESHLET_BYTES,
    );
    let draws = buffer(names::DRAWS, DRAW_BYTES);
    let dispatch = set.buffer(
        named(names::DISPATCH),
        &DeclaredBufferDesc {
            bytes: DISPATCH_BYTES,
        },
    );

    let mut pass = set.pass(named(names::SETUP_PASS));
    pass.pipeline(pipelines.view_setup);
    if rests.is_some() {
        pass.optional();
    }
    let record = SetupPass {
        pipeline: pipelines.view_setup,
        values: values.into(),
        rests: rests.cloned(),
        views: pass.storage_write_buffer(views, COMPUTE),
        counts: pass.storage_write_buffer(counts, COMPUTE),
    };
    pass.full_write(record.views.token())
        .full_write(record.counts.token());
    pass.record(Box::new(record));

    let mut pass = set.pass(named(names::CULL_INSTANCES_PASS));
    pass.pipeline(pipelines.cull_instances);
    let record = InstancesPass {
        pipeline: pipelines.cull_instances,
        reach: Arc::clone(reach),
        views_shown,
        instance_capacity: shape.slots,
        scene: pass.storage_read_buffer(scene, COMPUTE),
        views: pass.storage_read_buffer(views, COMPUTE),
        counts: pass.storage_rw_buffer(counts, COMPUTE),
        list: pass.storage_write_buffer(instances, COMPUTE),
    };
    // Only the places the count of a view reaches are read: nothing of an older content shows.
    pass.full_write(record.list.token());
    pass.record(Box::new(record));

    let mut pass = set.pass(named(names::DISPATCH_PASS));
    pass.pipeline(pipelines.write_meshlet_dispatch);
    let record = DispatchPass {
        pipeline: pipelines.write_meshlet_dispatch,
        views_shown,
        counts: pass.storage_read_buffer(counts, COMPUTE),
        arguments: pass.storage_write_buffer(dispatch, COMPUTE),
    };
    pass.full_write(record.arguments.token());
    pass.record(Box::new(record));

    let mut pass = set.pass(named(names::CULL_MESHLETS_PASS));
    pass.pipeline(pipelines.cull_meshlets);
    let record = MeshletsPass {
        pipeline: pipelines.cull_meshlets,
        shape,
        scene: pass.storage_read_buffer(scene, COMPUTE),
        views: pass.storage_read_buffer(views, COMPUTE),
        instances: pass.storage_read_buffer(instances, COMPUTE),
        dispatch: pass.indirect_args(dispatch),
        counts: pass.storage_rw_buffer(counts, COMPUTE),
        list: pass.storage_write_buffer(meshlets, COMPUTE),
    };
    pass.full_write(record.list.token());
    pass.record(Box::new(record));

    let mut pass = set.pass(named(names::DRAWS_PASS));
    pass.pipeline(pipelines.write_draw);
    let record = DrawsPass {
        pipeline: pipelines.write_draw,
        shape,
        views_shown,
        counts: pass.storage_rw_buffer(counts, COMPUTE),
        arguments: pass.storage_write_buffer(draws, COMPUTE),
    };
    pass.full_write(record.arguments.token());
    pass.record(Box::new(record));

    CulledViews {
        scene,
        views,
        counts,
        instances,
        meshlets,
        draws,
        shape,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state of the views holds in a hundredth of the memory of the card, and one view is always
    /// there. Fault to see failing: the whole budget divided.
    #[test]
    fn the_views_hold_in_a_hundredth_of_the_card() {
        let state = |slots: u32, meshlets: u32| {
            u64::from(slots) * VISIBLE_INSTANCE_BYTES + u64::from(meshlets) * VISIBLE_MESHLET_BYTES
        };
        let budget = 8_u64 << 30;
        let most = most_views(budget, 100_000, 1_000_000);
        assert!(u64::from(most) * state(100_000, 1_000_000) <= budget / 100);
        assert_eq!(most, 6);
        assert_eq!(most_views(0, 1, 1), 1);
    }
}
