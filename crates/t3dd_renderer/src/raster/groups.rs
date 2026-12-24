//! The groups of a view: its visible meshlets put by pipeline, one after the other, by a counting
//! sort on the card, and one indirect draw per group
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
//! §3.13). The processor records the same few draws whatever the scene: a group without a meshlet
//! draws zero vertices.

use core::num::NonZeroU32;

use t3dd_gpu::{BufferRange, PipelineId};
use t3dd_gpu_kernels::format::{DRAW_WORDS, RECORD_WORDS};
use t3dd_gpu_kernels::{CompactPlan, ItemCount, record_encoding};
use t3dd_render_graph::{
    BufferRead, BufferReadWrite, BufferWrite, DeclaredBuffer, ImageFacts, PassContext, PassRecord,
    PassSetBuilder, ReadStage, RecordFault, Stamp,
};

use crate::shaders::generated::SortGroupsPush;
use crate::view::culling::CullShape;
use crate::view::passes::{SAME_COMMANDS, ViewPipelines, arguments, begin, fault, names, of_rank};

/// Fixed (structure): the groups of a view, in the order they are drawn: the opaque surfaces of one
/// side, then those of two sides (`GROUPS` of `shaders/view.slang`).
pub(crate) const GROUPS: usize = 2;
/// Fixed (structure): the same, as the card counts them; never zero.
pub(crate) const GROUP_COUNT: NonZeroU32 = NonZeroU32::MIN.saturating_add(1);
const _: () = assert!(GROUP_COUNT.get() as usize == GROUPS);
/// Fixed (format): the bytes of a word.
const WORD_BYTES: u64 = 4;
/// Fixed (format): the words before the heads of the groups (`HEAD_WORDS` of `shaders/view.slang`).
pub(crate) const HEAD_WORDS: u64 = 4;
/// Fixed (format): the words of the head of a group (`GROUP_WORDS` of `shaders/view.slang`).
pub(crate) const GROUP_WORDS: u64 = 4;
/// Fixed (format): the bytes of the arguments of an indirect draw.
pub(crate) const DRAW_BYTES: u64 = DRAW_WORDS as u64 * WORD_BYTES;
/// Fixed (format): the bytes of the neutral record of a draw.
const RECORD_BYTES: u64 = RECORD_WORDS as u64 * WORD_BYTES;
/// Fixed (format): the bytes the groups of a view take: their heads, their records, their draws.
pub(crate) const VIEW_GROUPS_BYTES: u64 =
    GROUP_COUNT.get() as u64 * (GROUP_WORDS * WORD_BYTES + RECORD_BYTES + DRAW_BYTES);

/// The bytes of the heads of the groups of `views` views.
pub(crate) const fn heads_bytes(views: u32) -> u64 {
    (HEAD_WORDS + views as u64 * GROUP_COUNT.get() as u64 * GROUP_WORDS) * WORD_BYTES
}

/// The bytes of the neutral records of `views` views.
pub(crate) const fn records_bytes(views: u32) -> u64 {
    views as u64 * GROUP_COUNT.get() as u64 * RECORD_BYTES
}

/// The bytes of the draws of `views` views.
pub(crate) const fn draws_bytes(views: u32) -> u64 {
    views as u64 * GROUP_COUNT.get() as u64 * DRAW_BYTES
}

/// The draw of the group `group` of the part `part`, in the range `draws` of those of every view.
pub(crate) fn draw_of(draws: BufferRange, part: u32, group: u32) -> BufferRange {
    let rank = u64::from(part) * u64::from(GROUP_COUNT.get()) + u64::from(group);
    BufferRange {
        offset: draws.offset + rank * DRAW_BYTES,
        bytes: DRAW_BYTES,
        ..draws
    }
}

/// Where each group starts, its neutral record, and the arguments of the dispatch that sorts.
struct GroupsPass {
    pipeline: PipelineId,
    shape: CullShape,
    views_shown: u32,
    counts: BufferReadWrite,
    heads: BufferReadWrite,
    records: BufferWrite,
    arguments: BufferWrite,
}

impl PassRecord for GroupsPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        SAME_COMMANDS
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = SortGroupsPush {
            counts: ctx.bind(self.counts.token()).0,
            heads: ctx.bind(self.heads.token()).0,
            records: ctx.bind(self.records.token()).0,
            arguments: ctx.bind(self.arguments.token()).0,
            meshlet_capacity: self.shape.visible_meshlets,
            max_triangles: self.shape.max_triangles,
            view_count: self.views_shown,
            ..SortGroupsPush::default()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch([1, 1, 1]);
        Ok(())
    }
}

/// The meshlets of each view put by groups.
struct SortPass {
    pipeline: PipelineId,
    shape: CullShape,
    counts: BufferRead,
    heads: BufferReadWrite,
    list: BufferRead,
    target: BufferWrite,
    dispatch: BufferRead,
}

impl PassRecord for SortPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        SAME_COMMANDS
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let push = SortGroupsPush {
            counts: ctx.bind(self.counts.token()).0,
            heads: ctx.bind(self.heads.token()).0,
            list: ctx.bind(self.list.token()).0,
            target: ctx.bind(self.target.token()).0,
            meshlet_capacity: self.shape.visible_meshlets,
            ..SortGroupsPush::default()
        };
        let groups = arguments(ctx, self.dispatch)?;
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch_indirect(groups);
        Ok(())
    }
}

/// The records of the groups turned into the arguments the card draws with, each at its place.
struct DrawsPass {
    pipeline: PipelineId,
    plan: CompactPlan,
    records: BufferRead,
    draws: BufferWrite,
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
        let cases = (ctx.bind(self.records.token()), ctx.bind(self.draws.token()));
        record_encoding(
            ctx.recorder(),
            self.pipeline,
            &self.plan,
            cases,
            ItemCount::Capacity,
            GROUP_COUNT,
        )
        .map_err(fault)
    }
}

/// The buffers the sort reads and fills, a part per view in each.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SortedLists {
    /// What the elimination counted.
    pub(crate) counts: DeclaredBuffer,
    /// The heads of the groups.
    pub(crate) heads: DeclaredBuffer,
    /// The visible meshlets as the elimination left them.
    pub(crate) unsorted: DeclaredBuffer,
    /// The same, by groups.
    pub(crate) sorted: DeclaredBuffer,
    /// The neutral records of the draws.
    pub(crate) records: DeclaredBuffer,
    /// The arguments of the draws.
    pub(crate) draws: DeclaredBuffer,
    /// The arguments of the dispatch that sorts.
    pub(crate) dispatch: DeclaredBuffer,
}

/// Declares the sort by groups of the views of one world and their draws, after the elimination of
/// the meshlets. `plan` is that of the records of `views_shown` views. Off the image.
pub(crate) fn declare_groups(
    set: &mut PassSetBuilder,
    lists: &SortedLists,
    (shape, views_shown): (CullShape, u32),
    plan: CompactPlan,
    pipelines: &ViewPipelines,
) {
    const COMPUTE: ReadStage = ReadStage::Compute;
    let mut pass = set.pass(of_rank(names::GROUPS_PASS, shape.world));
    pass.pipeline(pipelines.write_groups);
    let record = GroupsPass {
        pipeline: pipelines.write_groups,
        shape,
        views_shown,
        counts: pass.storage_rw_buffer(lists.counts, COMPUTE),
        heads: pass.storage_rw_buffer(lists.heads, COMPUTE),
        records: pass.storage_write_buffer(lists.records, COMPUTE),
        arguments: pass.storage_write_buffer(lists.dispatch, COMPUTE),
    };
    pass.full_write(record.records.token())
        .full_write(record.arguments.token());
    pass.record(Box::new(record));

    let mut pass = set.pass(of_rank(names::SORT_PASS, shape.world));
    pass.pipeline(pipelines.sort_groups);
    let record = SortPass {
        pipeline: pipelines.sort_groups,
        shape,
        counts: pass.storage_read_buffer(lists.counts, COMPUTE),
        heads: pass.storage_rw_buffer(lists.heads, COMPUTE),
        list: pass.storage_read_buffer(lists.unsorted, COMPUTE),
        target: pass.storage_write_buffer(lists.sorted, COMPUTE),
        dispatch: pass.indirect_args(lists.dispatch),
    };
    // Only the places the draws of a view reach are read: nothing of an older content shows.
    pass.full_write(record.target.token());
    pass.record(Box::new(record));

    let mut pass = set.pass(of_rank(names::DRAWS_PASS, shape.world));
    pass.pipeline(pipelines.encode_draws);
    let record = DrawsPass {
        pipeline: pipelines.encode_draws,
        plan,
        records: pass.storage_read_buffer(lists.records, COMPUTE),
        draws: pass.storage_write_buffer(lists.draws, COMPUTE),
    };
    pass.full_write(record.draws.token());
    pass.record(Box::new(record));
}

#[cfg(test)]
mod tests {
    use t3dd_gpu::BufferRef;

    use super::*;

    /// The draws of the views follow one another, a group after the other. Fault to see failing: the
    /// second view that draws the groups of the first one.
    #[test]
    fn each_group_of_each_view_has_its_draw() {
        let draws = BufferRange {
            buffer: BufferRef::Upload,
            offset: 256,
            bytes: draws_bytes(3),
        };
        let mut next = draws.offset;
        for part in 0..3 {
            for group in 0..GROUP_COUNT.get() {
                let draw = draw_of(draws, part, group);
                assert_eq!((draw.offset, draw.bytes), (next, DRAW_BYTES));
                next += DRAW_BYTES;
            }
        }
        assert_eq!(next, draws.offset + draws.bytes);
    }
}
