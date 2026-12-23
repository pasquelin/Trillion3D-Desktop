//! The pool of a game's objects: generational handles over slots that never move.
//!
//! Two layouts, both written here in safe Rust. **Blocks** (the default): a table of
//! fixed-size blocks that only grows; growing allocates one block and moves no object; a
//! block left entirely free can be given back, its slots' generations kept apart (4 bytes a
//! slot) so that no stale handle becomes valid again. **Flat**, chosen per pool: one array
//! whose capacity is fixed at creation, one access less on each reading, and no growth at
//! all, hence the overflow `refuse` only.
//!
//! The contract of the indices: a handle stays valid until its object is removed, whatever
//! is inserted or removed meanwhile; objects never move.

mod blocks;
mod directory;
mod flat;
mod slot;

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode, RawHandle};

use crate::account::MemoryAccount;
use crate::codes;
use crate::rules;
use crate::settings::names;

pub use directory::pools;

use blocks::BlockStore;
use directory::PoolCard;
use flat::FlatStore;
use slot::Slot;

/// Fixed (structure): the most slots a pool may hold, every 32-bit index.
const HANDLE_SPACE: u64 = 1 << 32;

t3dd_base::define_choice_table! {
    /// How a pool keeps its slots (`memory.pool.layout`, per pool).
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub enum PoolLayout {
        /// `blocks`: fixed-size blocks; grows without moving anything.
        Blocks,
        /// `flat`: one array, its capacity fixed at creation (`initial_blocks ×
        /// slots_per_block`); the overflow must be `refuse`.
        Flat,
    }
    read byte docs
}

impl PoolLayout {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::Flat => "flat",
        }
    }
}

t3dd_base::define_choice_table! {
    /// What a full pool does (`memory.pool.default_overflow`, per module).
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub enum PoolOverflow {
        /// `refuse`: the pool never grows after its creation.
        Refuse,
        /// `grow_and_report`: the pool grows by one block, up to `max_blocks`; each growth is
        /// counted, and its owner reports it.
        GrowAndReport,
    }
    read byte docs
}

impl PoolOverflow {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Refuse => "refuse",
            Self::GrowAndReport => "grow_and_report",
        }
    }
}

/// The limits of a pool, from its owner's settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PoolLimits {
    /// Its layout.
    pub layout: PoolLayout,
    /// The slots of a block: a power of two.
    pub slots_per_block: u32,
    /// The blocks made at creation: the capacity the owner knows it needs at load (the
    /// objects of a scene), at least one.
    pub initial_blocks: u32,
    /// The ceiling of blocks.
    pub max_blocks: u32,
    /// What a full pool does.
    pub overflow: PoolOverflow,
}

/// What a pool's limits are derived from: the settings of its owner and what it holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PoolSizing {
    /// `memory.pool.layout` of this pool.
    pub layout: PoolLayout,
    /// `memory.pool.default_overflow` of its module.
    pub overflow: PoolOverflow,
    /// `memory.pool.default_block_bytes` of this pool.
    pub block_bytes: u64,
    /// `memory.pool.min_slots_per_block`.
    pub min_slots_per_block: u32,
    /// `memory.pool.max_bytes` of this pool.
    pub max_bytes: u64,
    /// The objects the owner knows it needs at load; at least one block is made.
    pub initial_slots: u64,
}

impl PoolLimits {
    /// The limits of a pool of `T` sized by `sizing`: blocks of a power of two of slots
    /// that fill `block_bytes`; enough blocks for `initial_slots`; a ceiling of
    /// `max_bytes`, at most what a 32-bit index names. A `max_bytes` under the bytes of the
    /// initial blocks is refused with the bytes it takes, never raised to them.
    pub fn for_type<T>(sizing: &PoolSizing) -> Result<Self, PoolLimitsError> {
        let slot_bytes = size_of::<Slot<T>>();
        let slots_per_block =
            rules::pool_slots_per_block(slot_bytes, sizing.block_bytes, sizing.min_slots_per_block);
        let slots = u64::from(slots_per_block);
        let block_bytes = slots
            .saturating_mul(u64::try_from(slot_bytes).unwrap_or(u64::MAX))
            .max(1);
        let handle_blocks = HANDLE_SPACE / slots;
        let initial = sizing.initial_slots.div_ceil(slots).clamp(1, handle_blocks);
        let start_bytes = initial.saturating_mul(block_bytes);
        if sizing.max_bytes < start_bytes {
            return Err(PoolLimitsError::MaxBytesUnderStart {
                max_bytes: sizing.max_bytes,
                start_bytes,
            });
        }
        let max = (sizing.max_bytes / block_bytes).min(handle_blocks);
        Ok(Self {
            layout: sizing.layout,
            slots_per_block,
            initial_blocks: t3dd_base::saturated_u32_of(initial),
            max_blocks: t3dd_base::saturated_u32_of(max),
            overflow: sizing.overflow,
        })
    }

    /// Whether these limits describe a pool.
    fn check(&self) -> Result<(), PoolLimitsError> {
        if self.layout == PoolLayout::Flat && self.overflow == PoolOverflow::GrowAndReport {
            return Err(PoolLimitsError::LayoutNeedsRefuse);
        }
        if !self.slots_per_block.is_power_of_two() {
            return Err(PoolLimitsError::SlotsNotPowerOfTwo);
        }
        if self.initial_blocks == 0 {
            return Err(PoolLimitsError::NoBlock);
        }
        if self.max_blocks < self.initial_blocks {
            return Err(PoolLimitsError::CeilingUnderStart);
        }
        let slots = u64::from(self.slots_per_block);
        let space = match self.layout {
            // A flat pool links its free slots by index: the last index stays the end mark.
            PoolLayout::Flat => HANDLE_SPACE - 1,
            PoolLayout::Blocks => HANDLE_SPACE,
        };
        let ceiling = match self.layout {
            PoolLayout::Flat => self.initial_blocks,
            PoolLayout::Blocks => self.max_blocks,
        };
        if u64::from(ceiling).saturating_mul(slots) > space {
            return Err(PoolLimitsError::PastHandleSpace);
        }
        Ok(())
    }
}

/// The storage of a pool, in its layout.
enum Storage<T> {
    Blocks(BlockStore<T>),
    Flat(FlatStore<T>),
}

impl<T> Storage<T> {
    /// The slots it holds without growing.
    fn capacity_slots(&self) -> u64 {
        match self {
            Self::Blocks(store) => store.capacity_slots(),
            Self::Flat(store) => store.capacity_slots(),
        }
    }

    /// Its ceiling of blocks: a flat pool is one array, which never grows.
    fn max_blocks(&self, limits: &PoolLimits) -> u32 {
        match self {
            Self::Blocks(_) => limits.max_blocks,
            Self::Flat(_) => 1,
        }
    }
}

/// A pool of `T`: insertion and removal without allocation while a block has room;
/// reading by handle in one comparison of generations.
pub struct Pool<T> {
    storage: Storage<T>,
    account: MemoryAccount,
    limits: PoolLimits,
    live: u64,
    growths: u64,
    /// Its card in the directory of the pools.
    card: &'static PoolCard,
}

impl<T> Pool<T> {
    /// A pool under `account`, its initial blocks made (and so written) now. A flat pool
    /// asked with `grow_and_report` is refused (`memory.pool_layout_needs_refuse`), never
    /// corrected.
    pub fn new(account: MemoryAccount, limits: PoolLimits) -> Result<Self, PoolLimitsError> {
        limits.check()?;
        let storage = match limits.layout {
            PoolLayout::Blocks => Storage::Blocks(BlockStore::new(&limits, account)),
            PoolLayout::Flat => Storage::Flat(FlatStore::new(&limits, account)),
        };
        let card = directory::take_card(&stats_of(&storage, account, &limits, 0, 0));
        Ok(Self {
            storage,
            account,
            limits,
            live: 0,
            growths: 0,
            card,
        })
    }

    /// The size of one slot of a pool of `T`, in bytes.
    pub const fn slot_bytes() -> usize {
        size_of::<Slot<T>>()
    }

    /// Takes new limits at the owner's `settings_changed`. The ceiling of blocks is kept at
    /// least at the blocks the pool holds and at most at the handle space (the rule of the
    /// pool, not a correction of a setting). A flat pool asked to `grow_and_report` is
    /// refused (`memory.pool_layout_needs_refuse`), as `Pool::new` refuses it, its limits
    /// unchanged: a flat pool never grows. A pool that turns to `refuse` takes back the
    /// blocks it gave back, so that it keeps the capacity it had: it may not grow in a frame
    /// afterwards. Off the frame: that may allocate.
    pub fn set_limits(
        &mut self,
        max_blocks: u32,
        overflow: PoolOverflow,
    ) -> Result<(), PoolLimitsError> {
        if self.limits.layout == PoolLayout::Flat && overflow == PoolOverflow::GrowAndReport {
            return Err(PoolLimitsError::LayoutNeedsRefuse);
        }
        let held = match &self.storage {
            Storage::Blocks(store) => store.block_count(),
            Storage::Flat(_) => self.limits.initial_blocks,
        };
        let handle_blocks =
            t3dd_base::saturated_u32_of(HANDLE_SPACE / u64::from(self.limits.slots_per_block));
        self.limits.max_blocks = max_blocks.max(held).min(handle_blocks);
        self.limits.overflow = overflow;
        if self.limits.overflow == PoolOverflow::Refuse
            && let Storage::Blocks(store) = &mut self.storage
        {
            store.take_back_all(self.account);
        }
        self.publish_counts();
        Ok(())
    }

    /// Writes what the pool counts now in its card, which `memory.pool.list` reads: called by
    /// its owner at its service point. No lock, no allocation. A growth, new limits and blocks
    /// given back do it too; an insertion and a removal never do.
    pub fn publish_counts(&self) {
        self.card.publish(&self.stats());
    }

    /// Inserts `value`. Without allocation while a block has room; else, under
    /// `grow_and_report`, one block is allocated (or a given-back block taken again) and
    /// counted; a full pool refuses (`memory.pool_full`), the value handed back.
    #[inline]
    pub fn insert(&mut self, value: T) -> Result<RawHandle, PoolFull<T>> {
        let inserted = match &mut self.storage {
            Storage::Blocks(store) => store.insert(value),
            Storage::Flat(store) => store.insert(value),
        };
        match inserted {
            Ok(handle) => {
                self.live += 1;
                Ok(handle)
            }
            Err(value) => self.insert_cold(value),
        }
    }

    /// The cold path of `insert`: no room left.
    #[cold]
    #[inline(never)]
    fn insert_cold(&mut self, value: T) -> Result<RawHandle, PoolFull<T>> {
        let may_grow = self.limits.overflow == PoolOverflow::GrowAndReport;
        let growths = self.growths;
        let inserted = match &mut self.storage {
            Storage::Blocks(store) if may_grow => {
                if store.grow(self.limits.max_blocks, self.account) {
                    self.growths += 1;
                    store.insert(value)
                } else {
                    Err(value)
                }
            }
            Storage::Blocks(_) | Storage::Flat(_) => Err(value),
        };
        match inserted {
            Ok(handle) => {
                self.live += 1;
                if self.growths != growths {
                    self.publish_counts();
                }
                Ok(handle)
            }
            Err(value) => Err(self.full(value)),
        }
    }

    /// The refusal of a full pool.
    fn full(&self, value: T) -> PoolFull<T> {
        PoolFull {
            value,
            capacity_slots: self.capacity_slots(),
            max_blocks: self.storage.max_blocks(&self.limits),
            overflow: self.limits.overflow,
        }
    }

    /// The value of `handle`, if it is still its occupant.
    #[inline]
    pub fn get(&self, handle: RawHandle) -> Option<&T> {
        match &self.storage {
            Storage::Blocks(store) => store.get(handle),
            Storage::Flat(store) => store.get(handle),
        }
    }

    /// The value of `handle`, mutably.
    #[inline]
    pub fn get_mut(&mut self, handle: RawHandle) -> Option<&mut T> {
        match &mut self.storage {
            Storage::Blocks(store) => store.get_mut(handle),
            Storage::Flat(store) => store.get_mut(handle),
        }
    }

    /// Removes the value of `handle`; its slot's generation moves on, so the handle is
    /// stale from now on. Without allocation.
    #[inline]
    pub fn remove(&mut self, handle: RawHandle) -> Option<T> {
        let removed = match &mut self.storage {
            Storage::Blocks(store) => store.remove(handle),
            Storage::Flat(store) => store.remove(handle),
        };
        if removed.is_some() {
            self.live -= 1;
        }
        removed
    }

    /// Every value and its handle, in the order of the slots.
    pub fn iter(&self) -> impl Iterator<Item = (RawHandle, &T)> {
        let (blocks, flat) = match &self.storage {
            Storage::Blocks(store) => (Some(store.iter()), None),
            Storage::Flat(store) => (None, Some(store.iter())),
        };
        blocks
            .into_iter()
            .flatten()
            .chain(flat.into_iter().flatten())
    }

    /// The values held.
    pub fn len(&self) -> u64 {
        self.live
    }

    /// Whether the pool holds no value.
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// The slots the pool holds without growing.
    pub fn capacity_slots(&self) -> u64 {
        self.storage.capacity_slots()
    }

    /// Gives back to the global allocator every block left entirely free, keeping the
    /// generations of its slots; returns the bytes given back. At the owner's `trim` step
    /// only. A flat pool, and a pool under `refuse`, give nothing back: their capacity is
    /// fixed at load, and taking a block again would allocate in a frame.
    pub fn release_free_blocks(&mut self) -> usize {
        let given_back = match &mut self.storage {
            Storage::Blocks(store) if self.limits.overflow == PoolOverflow::GrowAndReport => {
                store.release_free_blocks(self.account)
            }
            Storage::Blocks(_) | Storage::Flat(_) => 0,
        };
        self.publish_counts();
        given_back
    }

    /// What the pool counts now.
    pub fn stats(&self) -> PoolStats {
        stats_of(
            &self.storage,
            self.account,
            &self.limits,
            self.live,
            self.growths,
        )
    }
}

/// What a pool of this storage counts.
fn stats_of<T>(
    storage: &Storage<T>,
    account: MemoryAccount,
    limits: &PoolLimits,
    live: u64,
    growths: u64,
) -> PoolStats {
    let (capacity_slots, max_blocks) = (storage.capacity_slots(), storage.max_blocks(limits));
    let (blocks_held, blocks_given_back, retired_slots) = match storage {
        Storage::Blocks(store) => store.counts(),
        // One array: one block, as its tag counts it.
        Storage::Flat(store) => (1, 0, store.retired_slots()),
    };
    PoolStats {
        account,
        layout: limits.layout,
        overflow: limits.overflow,
        capacity_slots,
        live,
        blocks_held,
        blocks_given_back,
        max_blocks,
        growths,
        retired_slots,
        slot_bytes: Pool::<T>::slot_bytes(),
    }
}

impl<T> Drop for Pool<T> {
    fn drop(&mut self) {
        self.card.give_back();
        match &self.storage {
            Storage::Blocks(store) => store.give_back_all(self.account),
            Storage::Flat(store) => store.give_back_all(self.account),
        }
    }
}

/// What `memory.pool.list` shows of one pool.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PoolStats {
    /// Its tag.
    pub account: MemoryAccount,
    /// Its layout.
    pub layout: PoolLayout,
    /// Its overflow.
    pub overflow: PoolOverflow,
    /// The slots it holds without growing.
    pub capacity_slots: u64,
    /// The values it holds.
    pub live: u64,
    /// The blocks it holds.
    pub blocks_held: u32,
    /// The blocks given back, whose generations it keeps.
    pub blocks_given_back: u32,
    /// Its ceiling of blocks.
    pub max_blocks: u32,
    /// Its growths since creation (each one an allocation).
    pub growths: u64,
    /// The slots retired, their generation spent.
    pub retired_slots: u64,
    /// The size of one slot.
    pub slot_bytes: usize,
}

/// `memory.pool_full`: a pool may not grow, or is at its ceiling. The value is handed back.
pub struct PoolFull<T> {
    /// The value that was not inserted.
    pub value: T,
    /// The slots the pool holds.
    pub capacity_slots: u64,
    /// Its ceiling of blocks.
    pub max_blocks: u32,
    /// Its overflow: `refuse` (it never grows) or `grow_and_report` (at its ceiling).
    pub overflow: PoolOverflow,
}

impl<T> PoolFull<T> {
    /// The stable code.
    pub fn code(&self) -> ErrorCode {
        codes::POOL_FULL
    }
}

impl<T> fmt::Debug for PoolFull<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PoolFull")
            .field("capacity_slots", &self.capacity_slots)
            .field("max_blocks", &self.max_blocks)
            .field("overflow", &self.overflow)
            .finish_non_exhaustive()
    }
}

impl<T> fmt::Display for PoolFull<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.overflow {
            PoolOverflow::Refuse => write!(
                f,
                "the pool is full at {} slots and never grows (`{setting}` is `refuse`)",
                self.capacity_slots,
                setting = names::MEMORY_POOL_DEFAULT_OVERFLOW,
            ),
            PoolOverflow::GrowAndReport => write!(
                f,
                "the pool is full at {} slots, its ceiling of {} blocks (`{setting}`)",
                self.capacity_slots,
                self.max_blocks,
                setting = names::MEMORY_POOL_MAX_BYTES,
            ),
        }
    }
}

/// Limits that describe no pool.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PoolLimitsError {
    /// `memory.pool_layout_needs_refuse`: a flat pool with the overflow `grow_and_report`.
    LayoutNeedsRefuse,
    /// `memory.pool_limits_invalid`: no initial block.
    NoBlock,
    /// `memory.pool_limits_invalid`: slots per block not a power of two.
    SlotsNotPowerOfTwo,
    /// `memory.pool_limits_invalid`: a ceiling under the initial blocks.
    CeilingUnderStart,
    /// `memory.pool_limits_invalid`: more slots than a 32-bit index names.
    PastHandleSpace,
    /// `memory.pool_limits_invalid`: `memory.pool.max_bytes` under the bytes of the initial
    /// blocks.
    MaxBytesUnderStart {
        /// The `memory.pool.max_bytes` given.
        max_bytes: u64,
        /// The bytes of the initial blocks: the least `max_bytes` takes.
        start_bytes: u64,
    },
}

impl HasErrorCode for PoolLimitsError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::LayoutNeedsRefuse => codes::POOL_LAYOUT_NEEDS_REFUSE,
            Self::NoBlock
            | Self::SlotsNotPowerOfTwo
            | Self::CeilingUnderStart
            | Self::PastHandleSpace
            | Self::MaxBytesUnderStart { .. } => codes::POOL_LIMITS_INVALID,
        }
    }
}

impl fmt::Display for PoolLimitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LayoutNeedsRefuse => f.write_str(t3dd_base::joined_text!(
                "a flat pool never grows: with `",
                names::MEMORY_POOL_LAYOUT,
                " = flat`, set `",
                names::MEMORY_POOL_DEFAULT_OVERFLOW,
                " = refuse` for its module",
            )),
            Self::NoBlock => f.write_str("a pool holds at least one block"),
            Self::SlotsNotPowerOfTwo => f.write_str("the slots of a pool block are a power of two"),
            Self::CeilingUnderStart => {
                f.write_str("the ceiling of blocks of a pool is under its initial blocks")
            }
            Self::PastHandleSpace => {
                f.write_str("a pool holds at most as many slots as a 32-bit index names")
            }
            Self::MaxBytesUnderStart {
                max_bytes,
                start_bytes,
            } => write!(
                f,
                "`{setting}` is {max_bytes} bytes, under the {start_bytes} bytes of the pool's initial blocks: it takes {start_bytes} bytes or more",
                setting = names::MEMORY_POOL_MAX_BYTES,
            ),
        }
    }
}

impl std::error::Error for PoolLimitsError {}

#[cfg(test)]
mod tests;
