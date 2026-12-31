//! The planning of a kernel, made once when its buffers are made, never in an image: from a
//! capacity of items, the tiles, the grid of groups that covers them, and the words of each buffer
//! the caller makes. A plan holds integers only; it allocates nothing.

use t3dd_gpu::GROUP_AXES;

use crate::error::KernelError;
use crate::format::{
    DRAW_WORDS, KEY_BITS, MOST_GROUPS_PER_AXIS, RADIX_BINS, RADIX_BITS, SPINE_TOTAL_WORD,
    SPINE_WORDS_PER_TILE, TILE_ITEMS,
};

/// The groups of a dispatch that covers some tiles, one group per tile, laid in rows of at most
/// [`MOST_GROUPS_PER_AXIS`]: the groups past the last tile of the last row do nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    groups: [u32; GROUP_AXES],
}

impl Grid {
    /// The grid of `tiles`, at least one; none past [`MOST_GROUPS_PER_AXIS`] rows.
    const fn of(tiles: u32) -> Option<Self> {
        let width = if tiles < MOST_GROUPS_PER_AXIS {
            tiles
        } else {
            MOST_GROUPS_PER_AXIS
        };
        if width == 0 {
            return None;
        }
        let rows = tiles.div_ceil(width);
        if rows > MOST_GROUPS_PER_AXIS {
            return None;
        }
        Some(Self {
            groups: [width, rows, 1],
        })
    }

    /// The groups along each axis.
    pub const fn groups(&self) -> [u32; GROUP_AXES] {
        self.groups
    }

    /// The groups along the first axis, which the kernels read to number their tile.
    pub const fn width(&self) -> u32 {
        self.groups[0]
    }
}

/// The plan of an exclusive prefix sum of at most `capacity` items, plain or segmented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanPlan {
    capacity: u32,
    tiles: u32,
    grid: Grid,
}

impl ScanPlan {
    /// The plan of `capacity` items.
    ///
    /// # Errors
    ///
    /// `gpu_kernels.empty` for no item; `gpu_kernels.too_large` past the words of the spine or
    /// the grid.
    pub const fn new(capacity: u32) -> Result<Self, KernelError> {
        if capacity == 0 {
            return Err(KernelError::Empty);
        }
        let tiles = capacity.div_ceil(TILE_ITEMS);
        // The spine holds the total and two words per tile: its last word is under `u32::MAX`.
        let spine_fits = matches!(
            tiles.checked_mul(SPINE_WORDS_PER_TILE),
            Some(words) if words < u32::MAX
        );
        let (true, Some(grid)) = (spine_fits, Grid::of(tiles)) else {
            return Err(KernelError::TooLarge { capacity });
        };
        Ok(Self {
            capacity,
            tiles,
            grid,
        })
    }

    /// The items the buffers hold room for.
    pub const fn capacity(&self) -> u32 {
        self.capacity
    }

    /// The tiles of the capacity, one group each.
    pub const fn tiles(&self) -> u32 {
        self.tiles
    }

    /// The grid of the dispatches over the tiles.
    pub const fn grid(&self) -> Grid {
        self.grid
    }

    /// The words of the spine the caller makes: the total of the items, then two per tile.
    pub const fn spine_words(&self) -> u32 {
        SPINE_TOTAL_WORD + 1 + self.tiles * SPINE_WORDS_PER_TILE
    }

    /// The word of the spine that holds the total of the items, once the scan ran: the sum of
    /// the last segment when segments are given. The same for every plan: a scan may run by the
    /// plan of the items there may be, in the spine of a larger one, and be read alike.
    pub const fn total_word(&self) -> u32 {
        SPINE_TOTAL_WORD
    }
}

/// The plan of a stable radix sort of at most `capacity` keys of `key_bits` bits, with or without
/// their values: one pass per digit of [`RADIX_BITS`] bits, each a count per tile, an exclusive
/// prefix sum of the table of the counts, and a scatter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortPlan {
    keys: ScanPlan,
    key_bits: u32,
    table: ScanPlan,
}

impl SortPlan {
    /// The plan of `capacity` keys of `key_bits` bits, the low bits of each key.
    ///
    /// # Errors
    ///
    /// `gpu_kernels.empty` for no key; `gpu_kernels.key_bits_out_of_range` outside 1 to 32;
    /// `gpu_kernels.too_large` past the words of the table of the counts or the grid.
    pub const fn new(capacity: u32, key_bits: u32) -> Result<Self, KernelError> {
        if key_bits == 0 || key_bits > KEY_BITS {
            return Err(KernelError::KeyBitsOutOfRange { key_bits });
        }
        let keys = match ScanPlan::new(capacity) {
            Ok(keys) => keys,
            Err(error) => return Err(error),
        };
        let Some(table_words) = keys.tiles.checked_mul(RADIX_BINS) else {
            return Err(KernelError::TooLarge { capacity });
        };
        let table = match ScanPlan::new(table_words) {
            Ok(table) => table,
            Err(_) => return Err(KernelError::TooLarge { capacity }),
        };
        Ok(Self {
            keys,
            key_bits,
            table,
        })
    }

    /// The plan of the tiles of the keys, which every dispatch of a pass but the scan covers.
    pub(crate) const fn keys(&self) -> ScanPlan {
        self.keys
    }

    /// The keys the buffers hold room for.
    pub const fn capacity(&self) -> u32 {
        self.keys.capacity
    }

    /// The tiles of the keys, one group each.
    pub const fn tiles(&self) -> u32 {
        self.keys.tiles
    }

    /// The grid of the dispatches over the tiles of the keys.
    pub const fn grid(&self) -> Grid {
        self.keys.grid
    }

    /// The bits of the keys sorted.
    pub const fn key_bits(&self) -> u32 {
        self.key_bits
    }

    /// The passes, one per digit: an even count leaves the result in the first buffer of each
    /// pair, an odd count in the second.
    pub const fn passes(&self) -> u32 {
        self.key_bits.div_ceil(RADIX_BITS)
    }

    /// The mask of the digit the pass `pass_rank` reads: [`RADIX_BITS`] bits, fewer in a last pass
    /// past the bits of the keys, so that the bits above them are never sorted.
    pub const fn digit_mask(&self, pass_rank: u32) -> u32 {
        let left = self.key_bits.saturating_sub(pass_rank * RADIX_BITS);
        let bits = if left < RADIX_BITS { left } else { RADIX_BITS };
        (1 << bits) - 1
    }

    /// The plan of the scan of the table of the counts.
    pub const fn table(&self) -> ScanPlan {
        self.table
    }

    /// The words of the table of the counts the caller makes: one per digit and per tile.
    pub const fn table_words(&self) -> u32 {
        self.table.capacity
    }

    /// The words of the spine of the scan of that table.
    pub const fn spine_words(&self) -> u32 {
        self.table.spine_words()
    }
}

/// The plan of the compaction of at most `capacity` records of draw arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompactPlan {
    marks: ScanPlan,
}

impl CompactPlan {
    /// The plan of `capacity` records.
    ///
    /// # Errors
    ///
    /// `gpu_kernels.empty` for no record; `gpu_kernels.too_large` past the words of the draws,
    /// of the spine or the grid.
    pub const fn new(capacity: u32) -> Result<Self, KernelError> {
        if capacity.checked_mul(crate::format::RECORD_WORDS).is_none() {
            return Err(KernelError::TooLarge { capacity });
        }
        match ScanPlan::new(capacity) {
            Ok(marks) => Ok(Self { marks }),
            Err(error) => Err(error),
        }
    }

    /// The records the buffers hold room for, and the draws the target holds.
    pub const fn capacity(&self) -> u32 {
        self.marks.capacity
    }

    /// The plan of the scan of the marks.
    pub const fn marks(&self) -> ScanPlan {
        self.marks
    }

    /// The words of the buffer of the marks, then of the places, the caller makes: one per record.
    pub const fn marks_words(&self) -> u32 {
        self.marks.capacity
    }

    /// The words of the spine of the scan of the marks.
    pub const fn spine_words(&self) -> u32 {
        self.marks.spine_words()
    }

    /// The words of the target of the draws: [`DRAW_WORDS`] per record.
    pub const fn draw_words(&self) -> u32 {
        self.marks.capacity * DRAW_WORDS
    }
}

#[cfg(test)]
mod tests;
