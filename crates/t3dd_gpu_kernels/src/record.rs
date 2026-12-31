//! The recording of the kernels into a pass of compute of the caller, on the path of an image: a
//! few pushed blocks, dispatches and cuts, nothing allocated, nothing read back. The caller orders
//! its own writes of the sources before the call and its reads of the targets after it, by the cuts
//! of its pass or of its graph; between the dispatches of one call, this crate records the cuts.
//!
//! The count of items may be written by the GPU ([`ItemCount::Written`]): the dispatches cover
//! the capacity, and each group past the count does nothing, so that the processor never waits
//! for the card to know it.

use t3dd_gpu::{
    AccessMask, BindIndex, GROUP_AXES, GpuError, PassRecorder, PipelineId, StageMask, SyncCut,
};

use crate::format::{KernelPush, NO_CASE, OPTION_ZERO_TAIL, RADIX_BITS};
use crate::kernel::{Kernel, KernelPipelines, ScanPipelines};
use crate::plan::{CompactPlan, ScanPlan, SortPlan};

/// The writes of one dispatch made visible to the reads and the writes of the next.
const BETWEEN_DISPATCHES: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::COMPUTE,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::SHADER_READ.with(AccessMask::SHADER_WRITE),
};

/// Fixed (structure): the buffers of a pair a sort reads and writes in turn.
pub const SORT_PAIR: usize = 2;

/// Fixed (format): one group, for the scan of the spine.
const ONE_GROUP: [u32; GROUP_AXES] = [1, 1, 1];

/// How many items a kernel reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemCount {
    /// The capacity of its plan.
    Capacity,
    /// The word `word` of the buffer of the case `buffer`, written by the GPU before the kernel,
    /// bounded by the capacity.
    Written {
        /// The case of the buffer.
        buffer: BindIndex,
        /// The word of the count in it.
        word: u32,
    },
}

impl ItemCount {
    /// The case and the word of the count, [`NO_CASE`] for the capacity.
    const fn words(self) -> (u32, u32) {
        match self {
            Self::Capacity => (NO_CASE, 0),
            Self::Written { buffer, word } => (buffer.0, word),
        }
    }
}

/// The buffers of a prefix sum, by their cases: each holds at least the words its plan says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanBuffers {
    /// The items, one word each.
    pub source: BindIndex,
    /// The sums, one word per item; the source itself for a scan in place.
    pub target: BindIndex,
    /// The spine, [`ScanPlan::spine_words`] words; its word [`ScanPlan::total_word`] holds the
    /// total after the scan.
    pub spine: BindIndex,
    /// The starts of the segments, one word per item, not zero at a start; none for one segment.
    pub heads: Option<BindIndex>,
}

/// The buffers of a sort, by their cases: each pair is read and written in turn, one pass after
/// the other, and the result lies in the one [`Sorted`] names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortBuffers {
    /// The keys, and a buffer of as many words; the keys to sort in the first.
    pub keys: [BindIndex; SORT_PAIR],
    /// The values the keys carry, likewise; none for keys alone.
    pub values: Option<[BindIndex; SORT_PAIR]>,
    /// The table of the counts, [`SortPlan::table_words`] words.
    pub table: BindIndex,
    /// The spine of its scan, [`SortPlan::spine_words`] words.
    pub spine: BindIndex,
}

/// Which buffer of each pair of a sort holds the sorted keys and their values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sorted {
    /// The first: an even count of passes.
    First,
    /// The second: an odd count of passes.
    Second,
}

/// The buffers of a compaction of draw arguments, by their cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompactBuffers {
    /// The records, [`RECORD_WORDS`](crate::format::RECORD_WORDS) words each: the pipeline, then
    /// the four words of a draw.
    pub records: BindIndex,
    /// The draws kept, [`CompactPlan::draw_words`] words.
    pub draws: BindIndex,
    /// The pipeline of each draw kept, one word per record; none when no pipeline list is used.
    pub pipelines: Option<BindIndex>,
    /// The marks, then the places, [`CompactPlan::marks_words`] words.
    pub marks: BindIndex,
    /// The spine of the scan of the marks, [`CompactPlan::spine_words`] words.
    pub spine: BindIndex,
    /// The buffer of the count of draws kept, the indirect count of the draws: never the word of
    /// a count of records the GPU wrote ([`ItemCount::Written`]), which the other groups still read.
    pub count: BindIndex,
    /// The word of that count in it.
    pub count_word: u32,
}

/// What a compaction keeps and writes past what it keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompactRule {
    /// The pipelines of the list, at least one: a record whose pipeline is at or past it is left
    /// out, so that no draw reaches the API with a pipeline outside the list. One for a list of
    /// one pipeline, the records' first word zero.
    pub bound: core::num::NonZeroU32,
    /// Zeros in every slot of the capacity past the kept draws, for a path that draws the whole
    /// capacity without an indirect count.
    pub zero_tail: bool,
}

/// The case of `case`, [`NO_CASE`] for none.
const fn case_or_none(case: Option<BindIndex>) -> u32 {
    match case {
        Some(case) => case.0,
        None => NO_CASE,
    }
}

/// The block of pushed data over the tiles of `plan`, its items counted by `count`.
const fn tiled_push(plan: &ScanPlan, count: ItemCount) -> KernelPush {
    let (count, count_word) = count.words();
    KernelPush {
        count,
        count_word,
        capacity: plan.capacity(),
        tiles: plan.tiles(),
        grid_x: plan.grid().width(),
        ..KernelPush::NONE
    }
}

/// The kernel of `pipeline` with `push`, over `groups`.
fn dispatch(
    pass: &mut PassRecorder<'_>,
    pipeline: PipelineId,
    push: &KernelPush,
    groups: [u32; GROUP_AXES],
) -> Result<(), GpuError> {
    pass.set_pipeline(pipeline)?;
    pass.push_data(push.bytes())?;
    pass.dispatch(groups);
    Ok(())
}

/// Records the exclusive prefix sum `plan` describes, of the items `count` says, from
/// `buffers.source` into `buffers.target`, segmented by `buffers.heads` when given: three
/// dispatches, a cut between each; the last one alone, without a cut, when one tile holds every item.
/// The sums wrap at 32 bits.
///
/// # Errors
///
/// `gpu.pipeline_not_ready` while a pipeline of the kernels is not made; `gpu.out_of_bounds` for
/// a block of pushed data past `gpu.push_data_bytes`: what came before is recorded, the caller
/// drops the pass.
pub fn record_scan(
    pass: &mut PassRecorder<'_>,
    pipelines: &ScanPipelines,
    plan: &ScanPlan,
    buffers: &ScanBuffers,
    count: ItemCount,
) -> Result<(), GpuError> {
    let push = KernelPush {
        source: buffers.source.0,
        target: buffers.target.0,
        spine: buffers.spine.0,
        heads: case_or_none(buffers.heads),
        ..tiled_push(plan, count)
    };
    let groups = plan.grid().groups();
    if plan.tiles() > 1 {
        dispatch(pass, pipelines.reduce, &push, groups)?;
        pass.cuts(&[BETWEEN_DISPATCHES]);
        dispatch(pass, pipelines.spine, &push, ONE_GROUP)?;
        pass.cuts(&[BETWEEN_DISPATCHES]);
    }
    dispatch(pass, pipelines.downsweep, &push, groups)
}

/// Records the stable radix sort `plan` describes, of the keys `count` says, in
/// `buffers.keys[0]`, their values with them: per digit, a count per tile, the scan of the table,
/// and a scatter into the other buffer of each pair, a cut between each. Keys equal in the bits
/// sorted keep their order. Gives the buffer of each pair that holds the result.
///
/// # Errors
///
/// As [`record_scan`].
pub fn record_sort(
    pass: &mut PassRecorder<'_>,
    pipelines: &KernelPipelines,
    plan: &SortPlan,
    buffers: &SortBuffers,
    count: ItemCount,
) -> Result<Sorted, GpuError> {
    let table = plan.table();
    let table_buffers = ScanBuffers {
        source: buffers.table,
        target: buffers.table,
        spine: buffers.spine,
        heads: None,
    };
    let tiled = tiled_push(&plan.keys(), count);
    let groups = plan.grid().groups();
    let mut from = 0_usize;
    for pass_rank in 0..plan.passes() {
        let to = 1 - from;
        let shift = pass_rank * RADIX_BITS;
        let digit_mask = plan.digit_mask(pass_rank);
        if pass_rank > 0 {
            pass.cuts(&[BETWEEN_DISPATCHES]);
        }
        let counted = KernelPush {
            source: buffers.keys[from].0,
            target: buffers.table.0,
            shift,
            digit_mask,
            ..tiled
        };
        dispatch(pass, pipelines.of(Kernel::SortCount), &counted, groups)?;
        pass.cuts(&[BETWEEN_DISPATCHES]);
        record_scan(
            pass,
            &pipelines.scans(),
            &table,
            &table_buffers,
            ItemCount::Capacity,
        )?;
        pass.cuts(&[BETWEEN_DISPATCHES]);
        let (source_values, target_values) = buffers
            .values
            .map_or((NO_CASE, NO_CASE), |values| (values[from].0, values[to].0));
        let scattered = KernelPush {
            source: buffers.keys[from].0,
            target: buffers.keys[to].0,
            spine: buffers.table.0,
            source_values,
            target_values,
            shift,
            digit_mask,
            ..tiled
        };
        dispatch(pass, pipelines.of(Kernel::SortScatter), &scattered, groups)?;
        from = to;
    }
    Ok(if from == 0 {
        Sorted::First
    } else {
        Sorted::Second
    })
}

/// Records the compaction `plan` describes, of the records `count` says: a mark per record kept
/// under `rule`, the scan of the marks into places, then each kept draw written at its place, the
/// count of draws kept, and with `rule.zero_tail` zeros past it; a cut between each. The draws
/// keep the order of their records.
///
/// # Errors
///
/// As [`record_scan`].
pub fn record_compaction(
    pass: &mut PassRecorder<'_>,
    pipelines: &KernelPipelines,
    plan: &CompactPlan,
    buffers: &CompactBuffers,
    count: ItemCount,
    rule: CompactRule,
) -> Result<(), GpuError> {
    let marks = plan.marks();
    let tiled = tiled_push(&marks, count);
    let groups = marks.grid().groups();
    let marked = KernelPush {
        source: buffers.records.0,
        heads: buffers.marks.0,
        bound: rule.bound.get(),
        ..tiled
    };
    dispatch(pass, pipelines.of(Kernel::ArgsMark), &marked, groups)?;
    pass.cuts(&[BETWEEN_DISPATCHES]);
    let places = ScanBuffers {
        source: buffers.marks,
        target: buffers.marks,
        spine: buffers.spine,
        heads: None,
    };
    record_scan(pass, &pipelines.scans(), &marks, &places, count)?;
    pass.cuts(&[BETWEEN_DISPATCHES]);
    let scattered = KernelPush {
        source: buffers.records.0,
        target: buffers.draws.0,
        spine: buffers.spine.0,
        target_values: case_or_none(buffers.pipelines),
        heads: buffers.marks.0,
        bound: rule.bound.get(),
        written_count: buffers.count.0,
        written_count_word: buffers.count_word,
        options: if rule.zero_tail { OPTION_ZERO_TAIL } else { 0 },
        ..tiled
    };
    dispatch(pass, pipelines.of(Kernel::ArgsScatter), &scattered, groups)
}

/// Records the encoding of the records `count` says, at most the capacity of `plan`, from the case
/// `records` into the case `draws` ([`CompactPlan::draw_words`] words): the draw of each at its own
/// place, zeros for a record whose pipeline is at or past `bound`, for one that draws nothing and past
/// the count. One dispatch, by `pipeline`, that of [`Kernel::ArgsEncode`].
///
/// # Errors
///
/// As [`record_scan`].
pub fn record_encoding(
    pass: &mut PassRecorder<'_>,
    pipeline: PipelineId,
    plan: &CompactPlan,
    (records, draws): (BindIndex, BindIndex),
    count: ItemCount,
    bound: core::num::NonZeroU32,
) -> Result<(), GpuError> {
    let marks = plan.marks();
    let push = KernelPush {
        source: records.0,
        target: draws.0,
        bound: bound.get(),
        ..tiled_push(&marks, count)
    };
    dispatch(pass, pipeline, &push, marks.grid().groups())
}

#[cfg(test)]
mod tests;
