//! The form the kernels share with their Slang source, `shaders/kernels.slang`: the sizes of a
//! group and of a tile, the digit of the sort, the records of the compaction, and the block of
//! pushed data, field for field. The test `format_follows_its_slang_source` compares the names,
//! the order and the values with the source.
//!
//! The sizes are of the artifact: changing one compiles the kernels again. They are not settings
//! of the game for that reason (spec `333-carte-graphique-noyaux-somme-prefixe-et-tri`, « Ce que
//! le lot précise »).

use bytemuck::{Pod, Zeroable};

/// Fixed (format): the threads of a group; one radix bin per thread in the sort.
pub const GROUP_THREADS: u32 = 256;
/// Fixed (format): the items one thread reads in a tile.
pub const ITEMS_PER_THREAD: u32 = 4;
/// Fixed (format): the items of a tile, one tile per group.
pub const TILE_ITEMS: u32 = GROUP_THREADS * ITEMS_PER_THREAD;
/// Fixed (format): the bits of a digit of the radix sort, one pass per digit.
pub const RADIX_BITS: u32 = 8;
/// Fixed (format): the bins of a digit.
pub const RADIX_BINS: u32 = 1 << RADIX_BITS;
/// Fixed (format): the case that names no buffer.
pub const NO_CASE: u32 = u32::MAX;
/// Fixed (format): the words of a record of draw arguments the compaction reads: the pipeline,
/// then the four words of a draw (vertices, instances, first vertex, first instance).
pub const RECORD_WORDS: u32 = 5;
/// Fixed (format): the words of the arguments of a draw the compaction writes, the same in the
/// three APIs.
pub const DRAW_WORDS: u32 = 4;
/// Fixed (format): the option that writes zeros past the kept records.
pub const OPTION_ZERO_TAIL: u32 = 1;
/// Fixed (format): the words of the spine per tile: whether a segment starts in the tile, then
/// its sum, scanned in place; the total of the items after the last tile.
pub const SPINE_WORDS_PER_TILE: u32 = 2;
/// Fixed (format): the bits of a key the sort reads.
pub const KEY_BITS: u32 = u32::BITS;
/// Fixed (format): the groups of a dispatch along one axis every API takes: 65 535 under
/// Direct3D 12 (`D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION`), the least
/// `maxComputeWorkGroupCount` of Vulkan and `maxComputeWorkgroupsPerDimension` of the web; Metal
/// takes more. The layer reads no such limit: the kernels lay their tiles on two axes within it.
pub const MOST_GROUPS_PER_AXIS: u32 = 65_535;
/// Fixed (format): the bytes of the memory of a group the largest kernel takes, `sort_scatter`:
/// two arrays of packed entries of a tile, the bins, and the two arrays of pairs of a scan. Under
/// the 16 384 bytes the least device of Vulkan and of the web gives.
pub const GROUP_MEMORY_BYTES: u32 = (2 * TILE_ITEMS + RADIX_BINS + 4 * GROUP_THREADS) * 4;
/// Fixed (format): the bytes of the memory of a group the least device of Vulkan
/// (`maxComputeSharedMemorySize`) and of the web (`maxComputeWorkgroupStorageSize`) gives.
pub const LEAST_GROUP_MEMORY_BYTES: u32 = 16_384;

/// The block of pushed data of every kernel: seventeen words, each kernel reading its own. A case
/// is the place of a view of a buffer in the resource table; [`NO_CASE`] names none.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct KernelPush {
    /// The buffer read: the items of a scan, the keys of a pass of the sort, the records of a
    /// compaction.
    pub source: u32,
    /// The buffer written: the sums of a scan, the counts or the keys of a pass of the sort, the
    /// draws of a compaction.
    pub target: u32,
    /// The spine of a scan (two words per tile and the total); the scanned table of the counts
    /// in the scatter of the sort.
    pub spine: u32,
    /// The buffer of the count of items the GPU wrote, or [`NO_CASE`]: the capacity is read.
    pub count: u32,
    /// The word of that count in its buffer.
    pub count_word: u32,
    /// The values the sort carries with its keys, or [`NO_CASE`].
    pub source_values: u32,
    /// Where the sort writes them; where the compaction writes the pipeline of each draw, or
    /// [`NO_CASE`].
    pub target_values: u32,
    /// The starts of the segments of a scan (one word per item, not zero at a start), or
    /// [`NO_CASE`]; the marks, then the places, of a compaction.
    pub heads: u32,
    /// The items the buffers hold room for.
    pub capacity: u32,
    /// The tiles of the capacity.
    pub tiles: u32,
    /// The shift of the digit a pass of the sort reads.
    pub shift: u32,
    /// The pipelines of the list of a compaction: a record whose pipeline is at or past it is
    /// left out.
    pub bound: u32,
    /// The buffer the compaction writes its count of draws in.
    pub written_count: u32,
    /// The word of that count in its buffer.
    pub written_count_word: u32,
    /// The options of a compaction: [`OPTION_ZERO_TAIL`].
    pub options: u32,
    /// The groups along the first axis of the grid of tiles.
    pub grid_x: u32,
    /// The bits of the digit a pass of the sort reads, under the bits of its keys: all
    /// [`RADIX_BITS`] but in a last pass of fewer.
    pub digit_mask: u32,
}

/// Fixed (format): the bytes of [`KernelPush`], a block of constants of seventeen words.
pub const PUSH_BYTES: u32 = 68;

const _: () = assert!(size_of::<KernelPush>() == PUSH_BYTES as usize);
const _: () = assert!(GROUP_THREADS == RADIX_BINS);
const _: () = assert!(PUSH_BYTES <= t3dd_gpu::PUSH_DATA_BYTES);
const _: () = assert!(GROUP_MEMORY_BYTES <= LEAST_GROUP_MEMORY_BYTES);
const _: () = assert!(KEY_BITS.is_multiple_of(RADIX_BITS));

impl KernelPush {
    /// A block that names no buffer: every case [`NO_CASE`], every word zero.
    pub const NONE: Self = Self {
        source: NO_CASE,
        target: NO_CASE,
        spine: NO_CASE,
        count: NO_CASE,
        count_word: 0,
        source_values: NO_CASE,
        target_values: NO_CASE,
        heads: NO_CASE,
        capacity: 0,
        tiles: 0,
        shift: 0,
        bound: 0,
        written_count: NO_CASE,
        written_count_word: 0,
        options: 0,
        grid_x: 0,
        digit_mask: 0,
    };

    /// The bytes pushed.
    pub fn bytes(&self) -> &[u8] {
        bytemuck::bytes_of(self)
    }
}

#[cfg(test)]
mod tests;
