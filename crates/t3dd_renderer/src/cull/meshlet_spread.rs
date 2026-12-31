//! The meshlets of the visible instances spread over the threads of the card, whatever the mesh each
//! belongs to
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.10): the prefix sum of the meshlets of the entries, by the shared kernels, says how many threads
//! there are and which meshlet each one holds. A mesh of ten thousand meshlets takes its share of the
//! groups, never one group for itself.

use std::sync::Arc;

use t3dd_base::HasErrorCode as _;
use t3dd_gpu::PipelineId;
use t3dd_gpu_kernels::{ItemCount, KernelError, ScanBuffers, ScanPipelines, ScanPlan, record_scan};
use t3dd_render_graph::{
    BufferRead, BufferReadWrite, BufferWrite, DeclaredBuffer, ImageFacts, PassContext, PassRecord,
    PassSetBuilder, ReadStage, RecordFault, Stamp,
};

use crate::shaders::generated::{CullInstancesPush, CullMeshletsPush};
use crate::view::culling::{CullShape, SceneReach};
use crate::view::passes::{SAME_COMMANDS, ViewPipelines, arguments, begin, fault, names, of_rank};

/// Fixed (format): the word of the heads that counts the entries (`HEAD_ENTRIES` of
/// `shaders/view.slang`).
pub(crate) const HEAD_ENTRIES: u32 = 0;
/// Fixed (format): the bytes an entry takes: its meshlets, its owner.
pub(crate) const ENTRY_BYTES: u64 = 8;

/// The plan of the prefix sum of the entries `slots` slots of a scene may give to `views` views; one
/// at least, so that the total is written, zero, for a scene without an instance.
pub(crate) const fn spread_plan(slots: u32, views: u32) -> Result<ScanPlan, KernelError> {
    let entries = slots.saturating_mul(views);
    ScanPlan::new(if entries == 0 { 1 } else { entries })
}

/// The prefix sum of the meshlets of the entries, in place: over the slots the scene reached, those
/// `cull_instances` tests, not over its room, so that a simple scene is summed by one dispatch.
struct SpreadPass {
    pipelines: ScanPipelines,
    reach: Arc<SceneReach>,
    slots: u32,
    views_shown: u32,
    starts: BufferReadWrite,
    heads: BufferRead,
    spine: BufferWrite,
}

impl PassRecord for SpreadPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        self.reach.stamp()
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let plan = spread_plan(self.reach.within(self.slots), self.views_shown)
            .map_err(|error| RecordFault { code: error.code() })?;
        let starts = ctx.bind(self.starts.token());
        let buffers = ScanBuffers {
            source: starts,
            target: starts,
            spine: ctx.bind(self.spine.token()),
            heads: None,
        };
        let entries = ItemCount::Written {
            buffer: ctx.bind(self.heads.token()),
            word: HEAD_ENTRIES,
        };
        record_scan(ctx.recorder(), &self.pipelines, &plan, &buffers, entries).map_err(fault)
    }
}

/// The arguments of the dispatch of the meshlets.
struct DispatchPass {
    pipeline: PipelineId,
    total_word: u32,
    spine: BufferRead,
    heads: BufferReadWrite,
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
            starts: ctx.bind(self.spine.token()).0,
            heads: ctx.bind(self.heads.token()).0,
            arguments: ctx.bind(self.arguments.token()).0,
            total_word: self.total_word,
            ..CullInstancesPush::default()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch([1, 1, 1]);
        Ok(())
    }
}

/// The meshlets of the visible instances tested, one thread each.
struct MeshletsPass {
    pipeline: PipelineId,
    shape: CullShape,
    total_word: u32,
    scene: BufferRead,
    views: BufferRead,
    instances: BufferRead,
    starts: BufferRead,
    owners: BufferRead,
    spine: BufferRead,
    dispatch: BufferRead,
    counts: BufferReadWrite,
    heads: BufferReadWrite,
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
            starts: ctx.bind(self.starts.token()).0,
            owners: ctx.bind(self.owners.token()).0,
            heads: ctx.bind(self.heads.token()).0,
            spine: ctx.bind(self.spine.token()).0,
            list: ctx.bind(self.list.token()).0,
            total_word: self.total_word,
            instance_capacity: self.shape.slots,
            tests: self.shape.tests.word(),
            ..CullMeshletsPush::default()
        };
        let groups = arguments(ctx, self.dispatch)?;
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch_indirect(groups);
        Ok(())
    }
}

/// The buffers the elimination of the meshlets reads and fills.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpreadLists {
    /// The table of the scene.
    pub(crate) scene: DeclaredBuffer,
    /// The constants of the views.
    pub(crate) views: DeclaredBuffer,
    /// What the elimination counts.
    pub(crate) counts: DeclaredBuffer,
    /// The count of the entries and the heads of the groups.
    pub(crate) heads: DeclaredBuffer,
    /// The visible instances.
    pub(crate) instances: DeclaredBuffer,
    /// The meshlets of each entry, then the first one of each.
    pub(crate) starts: DeclaredBuffer,
    /// The instance and the group of each entry.
    pub(crate) owners: DeclaredBuffer,
    /// The spine of the prefix sum.
    pub(crate) spine: DeclaredBuffer,
    /// The arguments of the dispatch.
    pub(crate) dispatch: DeclaredBuffer,
    /// The visible meshlets, before their sort by groups.
    pub(crate) unsorted: DeclaredBuffer,
}

/// Declares the elimination of the meshlets of the views of one world, after that of the instances,
/// which fills the entries of `views_shown` views. `plan` is that of the whole room, whose spine there
/// is; `reach` says what a scene uses of it. Off the image.
pub(crate) fn declare_meshlets(
    set: &mut PassSetBuilder,
    lists: &SpreadLists,
    (shape, views_shown): (CullShape, u32),
    (plan, reach): (ScanPlan, &Arc<SceneReach>),
    pipelines: &ViewPipelines,
) {
    const COMPUTE: ReadStage = ReadStage::Compute;
    let ScanPipelines {
        reduce,
        spine,
        downsweep,
    } = pipelines.spread;
    let mut pass = set.pass(of_rank(names::SPREAD_PASS, shape.world));
    pass.pipeline(reduce).pipeline(spine).pipeline(downsweep);
    let record = SpreadPass {
        pipelines: pipelines.spread,
        reach: Arc::clone(reach),
        slots: shape.slots,
        views_shown,
        starts: pass.storage_rw_buffer(lists.starts, COMPUTE),
        heads: pass.storage_read_buffer(lists.heads, COMPUTE),
        spine: pass.storage_write_buffer(lists.spine, COMPUTE),
    };
    pass.full_write(record.spine.token());
    pass.record(Box::new(record));

    let mut pass = set.pass(of_rank(names::DISPATCH_PASS, shape.world));
    pass.pipeline(pipelines.write_meshlet_dispatch);
    let record = DispatchPass {
        pipeline: pipelines.write_meshlet_dispatch,
        total_word: plan.total_word(),
        spine: pass.storage_read_buffer(lists.spine, COMPUTE),
        heads: pass.storage_rw_buffer(lists.heads, COMPUTE),
        arguments: pass.storage_write_buffer(lists.dispatch, COMPUTE),
    };
    pass.full_write(record.arguments.token());
    pass.record(Box::new(record));

    let mut pass = set.pass(of_rank(names::CULL_MESHLETS_PASS, shape.world));
    pass.pipeline(pipelines.cull_meshlets);
    let record = MeshletsPass {
        pipeline: pipelines.cull_meshlets,
        shape,
        total_word: plan.total_word(),
        scene: pass.storage_read_buffer(lists.scene, COMPUTE),
        views: pass.storage_read_buffer(lists.views, COMPUTE),
        instances: pass.storage_read_buffer(lists.instances, COMPUTE),
        starts: pass.storage_read_buffer(lists.starts, COMPUTE),
        owners: pass.storage_read_buffer(lists.owners, COMPUTE),
        spine: pass.storage_read_buffer(lists.spine, COMPUTE),
        dispatch: pass.indirect_args(lists.dispatch),
        counts: pass.storage_rw_buffer(lists.counts, COMPUTE),
        heads: pass.storage_rw_buffer(lists.heads, COMPUTE),
        list: pass.storage_write_buffer(lists.unsorted, COMPUTE),
    };
    // Only the places the count of a view reaches are read: nothing of an older content shows.
    pass.full_write(record.list.token());
    pass.record(Box::new(record));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thousand instances in one view are summed by one group, whatever the room of the scene; no
    /// plan is larger than that of the room, whose spine it writes; an empty scene is summed too. Fault
    /// seen failing: the room summed, three dispatches for a scene of a thousand objects.
    #[test]
    fn a_simple_scene_is_summed_by_one_group() {
        const ROOM: u32 = 4_096;
        let tiles = |reached: u32, views| {
            let reach = SceneReach::default();
            reach.write(reached);
            spread_plan(reach.within(ROOM), views).map(|plan| plan.tiles())
        };
        assert_eq!(tiles(1_000, 1), Ok(1));
        assert_eq!(tiles(1_000, 8), Ok(8));
        assert_eq!(tiles(0, 1), Ok(1));
        assert_eq!(tiles(u32::MAX, 1), Ok(4), "what the lists have room for");
    }
}
