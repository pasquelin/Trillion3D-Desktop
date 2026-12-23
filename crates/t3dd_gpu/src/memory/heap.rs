//! The heaps of a device and the resources made in them. A durable resource under
//! `gpu.heap.dedicated_min_bytes`, and that an empty block holds, lives in a block the device
//! makes itself: small first (`gpu.heap.first_block_bytes`), then twice the largest open of its
//! kind, up to `gpu.heap.block_bytes`. It is sub-allocated in a constant time per block
//! tried, without allocating on the processor once the block is open; otherwise, it has an
//! allocation of its own; a resource placed by its owner lives at the offset of a heap the
//! owner made, its aliasing the owner's (the render graph's). Every resource carries the
//! account of the module that asks it.
//!
//! What each creation pays: off the frame, one indirect call for the footprint, one for the
//! creation, one atomic add for the bytes the engine took (a heap, a resource of its own
//! allocation), and, for a sub-allocated resource, the lock of the blocks (never taken in a frame)
//! and the open blocks of its kind alone tried, two bit searches each; a new block costs one
//! more creation, and its free lists the first time its number opens, made outside the lock and
//! kept. No lock and no allocation in a frame: the frame reads the word of state of a handle
//! only.

#[cfg(test)]
use core::sync::atomic::AtomicU32;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use t3dd_alloc::{AccountsFull, MemoryAccount, declare_account};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HasErrorCode, RawHandle};
use t3dd_collections::{BitSet, NameError, NameId, intern};
use t3dd_journal::journal;

use crate::backend::objects::{
    CreateRequest, Footprint, NativePlacement, NativeSlot, ResourceDesc,
};
use crate::device::GpuDevice;
use crate::memory::kinds::{
    BufferDesc, DeviceObject, HeapDesc, MemoryKind, Placement, ResourceState, TextureDesc,
};
use crate::memory::suballoc::{Lists, Range, SubAllocator};
use crate::model::error::GpuError;
use crate::model::handles::{BufferId, HeapId, TextureId};
use crate::module::GPU_CHANNEL;
use crate::retire::{
    Backing, BufferInfo, HeapInfo, KeptResource, ObjectSlots, ResourceInfo, RetiredKind,
    TextureInfo, TextureShape, widen,
};
use crate::settings::memory::ObjectSizes;
#[cfg(test)]
use crate::test_support::OnceStep;
use crate::verify::birth::Facts;

/// Fixed (format): the account of the blocks a device makes itself, and the name each block
/// carries.
const BLOCK_ACCOUNT: &str = "gpu.blocks";

/// The blocks a device makes itself, and their ranges: behind one lock, taken off the frame
/// only, at a creation or at the service point.
pub(crate) struct HeapBlocks {
    inner: Mutex<BlockSet>,
    /// The bytes of the first block of a kind of memory.
    first_block_bytes: u64,
    /// The bytes of the largest block.
    block_bytes: u64,
    account: MemoryAccount,
    name: NameId,
    /// Raised when a block became empty, or a trim left one open: the service point under a
    /// critical pressure trims only then, and lowers it in the same exchange.
    emptied: AtomicBool,
    /// Raised when a block became empty beside another, or a trim left one open: the service
    /// point outside a critical pressure looks for those past one per kind only then.
    surplus: AtomicBool,
    /// Per slot of the table of heaps, whether its heap is a block of the device's own: set at
    /// the creation of every heap (release), read by a destruction (acquire) and by a
    /// placement (relaxed), never under a lock.
    is_block: Box<[AtomicBool]>,
    /// For the tests: what a destruction of a heap runs between the read of its word and that
    /// of its flag, once.
    #[cfg(test)]
    pub(crate) between_word_and_flag: OnceStep<GpuDevice>,
    /// The walks of the blocks a trim made, for the tests.
    #[cfg(test)]
    pub(crate) walks: AtomicU32,
    /// For the tests: the take in a new block refused, as a lack of nodes would.
    #[cfg(test)]
    pub(crate) refuse_new_take: AtomicBool,
}

#[cfg(test)]
thread_local! {
    /// For the tests: the locks of the blocks this thread took.
    pub(crate) static BLOCK_LOCKS: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

/// What a trim gave back: what `gpu.memory.trim` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.trim_report", default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TrimReport {
    /// The bytes of the empty blocks destroyed: given back once the counters pass them.
    pub given_back_bytes: u64,
    /// Those blocks.
    pub given_back_blocks: u32,
    /// The empty blocks whose destruction was refused (the queue of retirements full, or the
    /// realization): they stay open, and a later trim takes them again.
    pub refused_blocks: u32,
}

/// Fixed (structure): what a block, or a region of the upload ring, is multiplied by as it grows: a
/// doubling keeps what is open under twice what is needed, by a few growths.
pub(crate) const GROWTH: u64 = 2;

/// What the lock of the blocks holds.
struct BlockSet {
    ranges: SubAllocator,
    /// For each number of block, what it is; the index is the block's number.
    open: Vec<BlockSlot>,
    /// The numbers of block free.
    free: BitSet,
    /// The numbers of the blocks open, by kind of memory in the order of `MemoryKind::ALL`.
    of_kind: [BitSet; MemoryKind::ALL.len()],
    /// The numbers of the blocks open that hold no range taken.
    empty: BitSet,
}

impl BlockSet {
    /// The bytes of the largest block open of `kind`; `None` when none is.
    fn largest_open(&self, kind: MemoryKind) -> Option<u64> {
        self.of_kind[kind.rank()]
            .iter()
            .filter_map(|number| self.open.get(number)?.open())
            .map(|block| block.bytes)
            .max()
    }

    /// Lists the number `number` open for `block`, in the blocks of its kind.
    fn list_open(&mut self, number: usize, block: OpenBlock) {
        self.open[number] = BlockSlot::Open(block);
        self.of_kind[block.kind.rank()].insert(number);
    }

    /// Closes the block of number `number` (`block_number` in the sub-allocator) and of
    /// `kind`, empty: out of every list, its number free.
    fn close(&mut self, number: usize, block_number: u32, kind: MemoryKind) {
        self.ranges.close_block(block_number);
        self.open[number] = BlockSlot::Free;
        self.of_kind[kind.rank()].remove(number);
        self.empty.remove(number);
        self.free.insert(number);
    }
}

/// A number of block: free, kept while its heap is made outside the lock, or open.
#[derive(Clone, Copy, Debug)]
enum BlockSlot {
    Free,
    Making,
    Open(OpenBlock),
}

impl BlockSlot {
    /// The block, when it is open.
    fn open(self) -> Option<OpenBlock> {
        match self {
            Self::Open(block) => Some(block),
            Self::Free | Self::Making => None,
        }
    }
}

/// A block open.
#[derive(Clone, Copy, Debug)]
struct OpenBlock {
    heap: HeapId,
    native: NativeSlot,
    kind: MemoryKind,
    /// The bytes it was made of.
    bytes: u64,
}

/// What the open blocks of a device hold: what `gpu.memory.status` says of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct BlockUsage {
    /// The blocks open.
    pub(crate) blocks: u32,
    /// The bytes they were made of.
    pub(crate) open_bytes: u64,
    /// The bytes taken in them.
    pub(crate) taken_bytes: u64,
}

/// The bytes of the next block of a kind of memory whose largest open block has `largest` bytes:
/// `first` when none is open, else twice the largest, at most `most`; doubled again until it holds
/// `asked` bytes. A function without state.
fn next_block_bytes(largest: Option<u64>, (first, most): (u64, u64), asked: u64) -> u64 {
    let mut bytes = largest.map_or(first, |largest| largest.saturating_mul(GROWTH));
    while bytes < asked && bytes < most {
        bytes = bytes.saturating_mul(GROWTH);
    }
    bytes.min(most)
}

impl HeapBlocks {
    /// The blocks of a device sized by `sizes`: no block yet, the ranges of every resource the
    /// device can hold reserved.
    pub(crate) fn new(sizes: &ObjectSizes) -> Result<Self, GpuError> {
        let resources = sizes.max_buffers.saturating_add(sizes.max_textures);
        // Two ranges per resource at most, a taken one and a free one, and one per block.
        let nodes = resources
            .saturating_add(resources)
            .saturating_add(sizes.max_heaps);
        let (account, name) = account_and_name(BLOCK_ACCOUNT)?;
        let numbers = widen(sizes.max_heaps);
        let mut free = BitSet::with_capacity(numbers);
        for number in 0..numbers {
            free.insert(number);
        }
        Ok(Self {
            inner: Mutex::new(BlockSet {
                ranges: SubAllocator::new(sizes.max_heaps, nodes),
                open: (0..sizes.max_heaps).map(|_| BlockSlot::Free).collect(),
                free,
                of_kind: core::array::from_fn(|_| BitSet::with_capacity(numbers)),
                empty: BitSet::with_capacity(numbers),
            }),
            first_block_bytes: sizes.first_block_bytes,
            block_bytes: sizes.block_bytes,
            account,
            name,
            emptied: AtomicBool::new(false),
            surplus: AtomicBool::new(false),
            is_block: (0..numbers).map(|_| AtomicBool::new(false)).collect(),
            #[cfg(test)]
            between_word_and_flag: OnceStep::new(),
            #[cfg(test)]
            walks: AtomicU32::new(0),
            #[cfg(test)]
            refuse_new_take: AtomicBool::new(false),
        })
    }

    /// Whether the heap of the slot `index` of the table of heaps is a block of the device's
    /// own, as a placement reads it: one relaxed load.
    pub(crate) fn is_block(&self, index: u32) -> bool {
        // Relaxed: read after a dependant taken at the heap's generation, whose word read
        // (acquire) follows the flag's store; and the slot is not given back while that
        // dependant lives, so no later occupant changes the flag.
        self.is_block
            .get(widen(index))
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    /// Whether the heap of the slot `index` is a block of the device's own, as a destruction
    /// reads it, with no dependant held: one acquire load.
    pub(crate) fn is_block_for_destroy(&self, index: u32) -> bool {
        // Acquire: a flag stored by a later occupant (release) is read with all that came
        // before its store, the return of the slot by the earlier generation included.
        self.is_block
            .get(widen(index))
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    /// Gives `range` back into its block, under the lock: a block left empty is marked so,
    /// and the flag of the service point raised.
    fn give_range(&self, set: &mut BlockSet, range: Range) {
        let _ = set.ranges.give(range);
        if set.ranges.is_empty(range.block) {
            set.empty.insert(widen(range.block));
            // Release: the trim the flag asks sees the range given back.
            self.emptied.store(true, Ordering::Release);
            if set.empty.iter().nth(1).is_some() {
                self.surplus.store(true, Ordering::Release);
            }
        }
    }

    /// What the refusal `error` of the destruction of the empty block `block` leaves: the
    /// block open and empty either way; the queue of retirements full, the flag raised, so
    /// that the next service point under a critical pressure tries again; any other refusal,
    /// lasting, said in the journal at each try, and tried again only by a later trim (once
    /// another block empties, or when asked).
    fn refused(&self, error: &GpuError, block: u32) {
        if matches!(error, GpuError::RetireFull { .. }) {
            // Release: the trim the flag asks sees the block left open.
            self.emptied.store(true, Ordering::Release);
            self.surplus.store(true, Ordering::Release);
        } else {
            journal!(
                warn,
                GPU_CHANNEL,
                "the empty block {} was not destroyed ({}): it stays open, tried again once another block empties",
                block,
                error.code()
            );
        }
    }

    /// Whether a block became empty, or a trim left one open, since the last call: one
    /// exchange, which lowers it.
    pub(crate) fn take_emptied(&self) -> bool {
        // Acquire: the trim that follows sees the ranges given back before it was raised.
        self.emptied.swap(false, Ordering::Acquire)
    }

    /// Whether a block became empty beside another, or a trim left one open, since the last
    /// call: one read, and an exchange only then.
    pub(crate) fn take_surplus(&self) -> bool {
        // Acquire: as `take_emptied`.
        self.surplus.load(Ordering::Relaxed) && self.surplus.swap(false, Ordering::Acquire)
    }

    /// Whether [`Self::take_surplus`] would find one: one read.
    pub(crate) fn has_surplus(&self) -> bool {
        // Relaxed: the service point that takes it acquires.
        self.surplus.load(Ordering::Relaxed)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BlockSet> {
        #[cfg(test)]
        BLOCK_LOCKS.with(|count| count.set(count.get() + 1));
        self.inner.locked()
    }

    /// The bytes of the largest block.
    pub(crate) fn block_bytes(&self) -> u64 {
        self.block_bytes
    }

    /// The heap of the block `block`, open.
    pub(crate) fn heap_of(&self, block: u32) -> Option<HeapId> {
        let set = self.lock();
        set.open
            .get(widen(block))
            .and_then(|slot| slot.open())
            .map(|open| open.heap)
    }

    /// The blocks open, their bytes and those taken in them: a walk of the blocks open only.
    pub(crate) fn usage(&self) -> BlockUsage {
        let set = self.lock();
        let mut usage = BlockUsage::default();
        for number in set.of_kind.iter().flat_map(BitSet::iter) {
            let Some(block) = set.open.get(number).and_then(|slot| slot.open()) else {
                continue;
            };
            usage.blocks += 1;
            usage.open_bytes += block.bytes;
            usage.taken_bytes +=
                u32::try_from(number).map_or(0, |number| set.ranges.taken_bytes(number));
        }
        usage
    }
}

/// The account `name` and the interned name `name`: what a part of the device that takes
/// memory of its own carries. Off the frame, when the part is made.
pub(crate) fn account_and_name(name: &'static str) -> Result<(MemoryAccount, NameId), GpuError> {
    named_part(name, declare_account(name), intern(name))
}

/// What the tables of the process gave the part `name`, a refusal said by a code of `gpu`
/// that joins the code of the table: `gpu.account_refused`, `gpu.name_refused`.
pub(crate) fn named_part(
    name: &'static str,
    account: Result<MemoryAccount, AccountsFull>,
    interned: Result<NameId, NameError>,
) -> Result<(MemoryAccount, NameId), GpuError> {
    let account = account.map_err(|error| GpuError::AccountRefused { what: name, error })?;
    let interned = interned.map_err(|error| GpuError::NameRefused { what: name, error })?;
    Ok((account, interned))
}

impl GpuDevice {
    /// What `resource` takes placed in a heap: its bytes, and the alignment of its offset, as the
    /// realization reads them from its API without making anything. The description asked is the
    /// one its creation takes: a use left out may change both. Off the frame.
    ///
    /// # Errors
    ///
    /// `gpu.invalid_description`, `gpu.path_blocked`: what the realization refused.
    pub fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError> {
        self.backend_ref().footprint(resource)
    }

    /// Makes a heap of `desc`, where its owner places resources at the offsets it chooses.
    /// Off the frame.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when the device holds `gpu.objects.max_heaps` heaps; what the
    /// realization refused.
    pub fn create_heap(&self, desc: &HeapDesc) -> Result<HeapId, GpuError> {
        self.make_heap(desc, None).map(|(heap, _)| heap)
    }

    /// Makes a heap of `desc` in the table of heaps, a block of the device's own when `block`
    /// says its number.
    fn make_heap(
        &self,
        desc: &HeapDesc,
        block: Option<u32>,
    ) -> Result<(HeapId, NativeSlot), GpuError> {
        let objects = &self.objects;
        let index = objects.heaps.take()?;
        if let Some(flag) = objects.blocks.is_block.get(widen(index)) {
            // Release: after the take of the slot, which follows its return by the earlier
            // generation; a destruction that reads this flag (acquire) sees that return in
            // the word it reads again. Published with the heap's word (release) as well.
            flag.store(block.is_some(), Ordering::Release);
        }
        let backend = self.backend_ref();
        // The footprint first: what the API will make for these bytes, by the rule the
        // realization knows; refused, nothing is made.
        let made = backend
            .footprint(ResourceDesc::Heap(desc))
            .and_then(|footprint| {
                backend
                    .create(&CreateRequest::Heap(desc))
                    .map(|native| (native, footprint))
            });
        let (native, footprint) = match made {
            Ok(made) => made,
            Err(error) => {
                objects.heaps.put_back(index);
                return Err(error);
            }
        };
        let taken = self.heap_taken(native, desc.bytes, footprint.bytes);
        let handle = objects.heaps.publish(
            index,
            native,
            HeapInfo {
                bytes: desc.bytes,
                taken,
                kind: desc.kind,
                account: desc.account,
                name: desc.name,
                block,
            },
        );
        // A heap takes the bytes the API made of it, given back as they are at its release.
        objects.budget.take(taken);
        Ok((HeapId::from_raw(handle), native))
    }

    /// The bytes the API made for the heap `native`, asked of `asked` bytes and of `footprint`
    /// by the rule of its realization: a size other than the footprint is counted and said
    /// once, the bytes made counted all the same; a reading refused counts the footprint, said.
    /// Off the frame, once per heap.
    fn heap_taken(&self, native: NativeSlot, asked: u64, footprint: u64) -> u64 {
        match self.backend_ref().heap_bytes(native) {
            Ok(made) => {
                if made != footprint {
                    self.objects.budget.note_heap_past_footprint();
                    journal!(
                        warn,
                        GPU_CHANNEL,
                        "the API made a heap of other bytes than its footprint: its rule of rounding is not the one the realization knows ({} bytes asked, a footprint of {}, {} made)",
                        asked,
                        footprint,
                        made
                    );
                }
                made
            }
            Err(error) => {
                journal!(
                    warn,
                    GPU_CHANNEL,
                    "the size of a heap just made was refused ({}): its footprint is counted",
                    error.code()
                );
                footprint
            }
        }
    }

    /// Makes a buffer of `desc`, placed at `at` or in the memory the device chooses. A placed
    /// buffer, or one sub-allocated in a block, is nameable at once; one of its own allocation
    /// may await its residency (`buffer_state`). Off the frame.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when the device holds `gpu.objects.max_buffers` buffers;
    /// `gpu.stale_handle` or `gpu.use_after_destroy` for a heap gone or retiring;
    /// `gpu.invalid_description`, `gpu.out_of_bounds`: what the realization refused.
    pub fn create_buffer(
        &self,
        desc: &BufferDesc,
        at: Option<Placement>,
    ) -> Result<BufferId, GpuError> {
        let buffers = &self.objects.buffers;
        let index = buffers.take()?;
        let made = self.place(ResourceDesc::Buffer(desc), desc.kind, at, |at| {
            CreateRequest::Buffer {
                desc,
                at,
                upload_ring: false,
            }
        });
        let placement = Facts::placement_of(&made);
        self.publish_resource(buffers, index, made, |backing, taken| BufferInfo {
            resource: ResourceInfo {
                bytes: desc.bytes,
                kind: desc.kind,
                account: desc.account,
                name: desc.name,
                backing,
                taken,
            },
            usage: desc.usage,
        })
        .map(BufferId::from_raw)
        .inspect(|id| {
            // What it takes in its heap, when placed: the range the verifier compares, read
            // only when the verifier keeps the facts.
            self.verify.born(DeviceObject::Buffer(*id), || {
                Facts::of(
                    placement,
                    || self.placed_bytes(ResourceDesc::Buffer(desc), desc.bytes),
                    (1, 1),
                )
            });
        })
    }

    /// Makes a texture of `desc`, as `create_buffer` makes a buffer; a view on it awaiting its
    /// residency reserves its case, which holds the neutral texture until then. Off the frame.
    ///
    /// # Errors
    ///
    /// As `create_buffer`, with `gpu.objects.max_textures`.
    pub fn create_texture(
        &self,
        desc: &TextureDesc,
        at: Option<Placement>,
    ) -> Result<TextureId, GpuError> {
        let textures = &self.objects.textures;
        if let Some(what) = desc.usage.transient_refusal(desc.kind) {
            return Err(GpuError::UsageMismatch { what });
        }
        let index = textures.take()?;
        let made = self.place(ResourceDesc::Texture(desc), desc.kind, at, |at| {
            CreateRequest::Texture { desc, at }
        });
        let placement = Facts::placement_of(&made);
        let shape = TextureShape {
            width: desc.width,
            height: desc.height,
            mips: desc.mips,
            layers: desc.layers,
            samples: desc.samples,
            usage: desc.usage,
            format: desc.format,
        };
        self.publish_resource(textures, index, made, |backing, taken| {
            TextureInfo::new(
                ResourceInfo {
                    bytes: desc.packed_bytes(),
                    kind: desc.kind,
                    account: desc.account,
                    name: desc.name,
                    backing,
                    taken,
                },
                shape,
            )
        })
        .map(TextureId::from_raw)
        .inspect(|id| {
            self.verify.born(DeviceObject::Texture(*id), || {
                Facts::of(
                    placement,
                    || self.placed_bytes(ResourceDesc::Texture(desc), desc.packed_bytes()),
                    (desc.mips, desc.layers),
                )
            });
        })
    }

    /// Publishes in the slot `index` of `slots` the resource `made` gave, kept as `info` makes
    /// it from its backing and what the engine took for it, which is counted (one atomic add,
    /// only for an allocation of its own); a refusal gives the slot back. What the slot keeps,
    /// its shape included, is written under the lock of the information of the table, already
    /// taken by the publication, without allocating.
    fn publish_resource<I: KeptResource>(
        &self,
        slots: &ObjectSlots<I>,
        index: u32,
        made: Result<(NativeSlot, Backing, u64), GpuError>,
        info: impl FnOnce(Backing, u64) -> I,
    ) -> Result<RawHandle, GpuError> {
        match made {
            Ok((native, backing, taken)) => {
                if taken != 0 {
                    self.objects.budget.take(taken);
                }
                Ok(slots.publish(index, native, info(backing, taken)))
            }
            Err(error) => {
                slots.put_back(index);
                Err(error)
            }
        }
    }

    /// What `resource`, placed, takes in its heap, as the realization reads its footprint;
    /// `packed` when it refuses to say. Off the frame, once per placed resource.
    fn placed_bytes(&self, resource: ResourceDesc<'_>, packed: u64) -> u64 {
        self.backend_ref()
            .footprint(resource)
            .map_or(packed, |footprint| footprint.bytes)
    }

    /// Makes the native resource `resource` of `kind`: at the placement its owner gives, of its
    /// own allocation from `gpu.heap.dedicated_min_bytes` on or when no empty block holds it,
    /// sub-allocated in a block below.
    /// A placed resource takes its dependant on its heap before it is made; the native
    /// creations are made outside the lock of the blocks, so that a service point never waits
    /// behind one. With what the engine took for it: the footprint of an allocation of its own,
    /// nothing in a heap.
    fn place<'d>(
        &self,
        resource: ResourceDesc<'_>,
        kind: MemoryKind,
        at: Option<Placement>,
        request: impl Fn(Option<NativePlacement>) -> CreateRequest<'d>,
    ) -> Result<(NativeSlot, Backing, u64), GpuError> {
        let backend = self.backend_ref();
        let objects = &self.objects;
        if let Some(at) = at {
            let (index, native) = objects.heaps.take_dependant(at.heap.raw(), "heap")?;
            if objects.blocks.is_block(index) {
                // A block of the device's own is never lent: its ranges are live.
                objects.dependant_left(RetiredKind::Heap, at.heap.raw());
                return Err(GpuError::UsageMismatch {
                    what: "a placement in a block of the device's own",
                });
            }
            return match backend.create(&request(Some(NativePlacement {
                heap: native,
                offset: at.offset,
            }))) {
                Ok(slot) => Ok((
                    slot,
                    Backing::Placed {
                        heap: at.heap,
                        offset: at.offset,
                    },
                    0,
                )),
                Err(error) => {
                    objects.dependant_left(RetiredKind::Heap, at.heap.raw());
                    Err(error)
                }
            };
        }
        let footprint = backend.footprint(resource)?;
        // A resource no empty block holds, by the rounding of the sub-allocator, takes an
        // allocation of its own whatever the threshold.
        if footprint.bytes >= objects.dedicated_min_bytes()
            || !SubAllocator::empty_block_holds(
                objects.blocks.block_bytes(),
                footprint.bytes,
                footprint.align,
            )
        {
            return Ok((
                backend.create(&request(None))?,
                Backing::Own,
                footprint.bytes,
            ));
        }
        let (range, block) = self.block_range(kind, footprint)?;
        match backend.create(&request(Some(NativePlacement {
            heap: block.native,
            offset: range.offset,
        }))) {
            Ok(slot) => Ok((slot, Backing::Block(range), 0)),
            Err(error) => {
                objects.blocks.give_range(&mut objects.blocks.lock(), range);
                objects.dependant_left(RetiredKind::Heap, block.heap.raw());
                Err(error)
            }
        }
    }

    /// A range of `footprint` in an open block of `kind`, its dependant taken on the block: in
    /// the first block that holds it, or in a block made for it, its heap and its lists made
    /// outside the lock. A new block is twice the largest open of its kind, and holds the resource
    /// ([`next_block_bytes`]): the memory taken follows the need, by a few creations of blocks.
    fn block_range(
        &self,
        kind: MemoryKind,
        footprint: Footprint,
    ) -> Result<(Range, OpenBlock), GpuError> {
        let blocks = &self.objects.blocks;
        let heaps = &self.objects.heaps;
        let (number, block_number, bytes, needs_lists) = {
            let mut set = blocks.lock();
            let BlockSet {
                ranges,
                open,
                of_kind,
                empty,
                ..
            } = &mut *set;
            // The open blocks of the kind alone are tried, in the order of their numbers. The
            // dependant is taken under the lock, so that no trim sees the block empty in
            // between.
            let found = of_kind[kind.rank()].iter().find_map(|number| {
                let block = open.get(number).and_then(|slot| slot.open())?;
                let range = ranges.take(
                    u32::try_from(number).ok()?,
                    footprint.bytes,
                    footprint.align,
                )?;
                Some((number, range, block))
            });
            if let Some((number, range, block)) = found {
                // Out of the empty blocks once its dependant is taken only: refused, the
                // blocks are left as they were.
                return match heaps.take_dependant(block.heap.raw(), "heap") {
                    Ok(_) => {
                        empty.remove(number);
                        Ok((range, block))
                    }
                    Err(error) => {
                        let _ = ranges.give(range);
                        Err(error)
                    }
                };
            }
            let next = set.free.iter().next();
            let bytes = next_block_bytes(
                set.largest_open(kind),
                (blocks.first_block_bytes, blocks.block_bytes),
                footprint.bytes,
            );
            let Some(number) = next else {
                return Err(GpuError::TableFull {
                    table: "heaps",
                    capacity: t3dd_base::saturated_u32(set.open.len()),
                    setting: crate::GpuHandleSettings::MAX_HEAPS_NAME,
                });
            };
            set.free.remove(number);
            set.open[number] = BlockSlot::Making;
            let block_number = t3dd_base::saturated_u32(number);
            let needs_lists = set.ranges.needs_lists(block_number);
            (number, block_number, bytes, needs_lists)
        };
        // The lists of a number never opened are made here, outside the lock; dropped after
        // it, when they are not taken.
        let lists = needs_lists.then(Lists::new);
        let desc = HeapDesc {
            bytes,
            kind,
            account: blocks.account,
            name: blocks.name,
        };
        let made = self.make_heap(&desc, Some(block_number));
        let mut set = blocks.lock();
        let (heap, native) = match made {
            Ok(made) => made,
            Err(error) => {
                set.open[number] = BlockSlot::Free;
                set.free.insert(number);
                return Err(error);
            }
        };
        let block = OpenBlock {
            heap,
            native,
            kind,
            bytes,
        };
        let opened = set.ranges.open_block(block_number, bytes, lists);
        let range = opened
            .then(|| {
                set.ranges
                    .take(block_number, footprint.bytes, footprint.align)
            })
            .flatten();
        #[cfg(test)]
        let range = match range {
            Some(taken) if blocks.refuse_new_take.load(Ordering::Relaxed) => {
                let _ = set.ranges.give(taken);
                None
            }
            range => range,
        };
        set.list_open(number, block);
        let Some(range) = range else {
            // No node left (the bound of the nodes, two per resource and one per block, keeps
            // it from happening), or a resource the block does not hold after all. As a trim
            // does: the block, open and empty, is destroyed under the lock, so that no
            // creation takes a range of it in between, and closed only once that is taken;
            // refused, it stays open and empty for a later trim. Taken, it asks the service of
            // the module once the lock is given back, which gives it back.
            set.empty.insert(number);
            let queued = match self.retire_object(DeviceObject::Heap(heap)) {
                Ok(_) => {
                    set.close(number, block_number, kind);
                    true
                }
                Err(error) => {
                    blocks.refused(&error, block_number);
                    false
                }
            };
            let capacity = set.ranges.node_capacity();
            drop(set);
            if queued {
                self.objects.ask_service();
            }
            return Err(if opened {
                GpuError::OutOfBounds {
                    what: "a resource in a block",
                }
            } else {
                GpuError::TableFull {
                    table: "ranges of the blocks",
                    capacity,
                    setting: crate::GpuHandleSettings::MAX_HEAPS_NAME,
                }
            });
        };
        // A heap just made, live: the dependant is never refused.
        heaps.take_dependant(heap.raw(), "heap")?;
        Ok((range, block))
    }

    /// Gives back the memory the resource `info` released held: its own allocation, its range
    /// in its block, or its place in its heap. At the service point.
    pub(crate) fn give_backing(&self, info: ResourceInfo) {
        let objects = &self.objects;
        let heap = match info.backing {
            Backing::Own => {
                objects.budget.give(info.taken);
                return;
            }
            Backing::Placed { heap, .. } => heap,
            Backing::Block(range) => {
                let mut set = objects.blocks.lock();
                objects.blocks.give_range(&mut set, range);
                match set
                    .open
                    .get(widen(range.block))
                    .and_then(|slot| slot.open())
                {
                    Some(block) => block.heap,
                    None => return,
                }
            }
        };
        objects.dependant_left(RetiredKind::Heap, heap.raw());
    }

    /// Gives back the empty blocks of the device's own heaps: each is destroyed first, and
    /// closed and counted only once its destruction is taken; refused (the queue of
    /// retirements full, or the realization), it stays open, counted apart, and a later trim
    /// takes it again (see `HeapBlocks::refused`). With
    /// `dry_run`, counted only, nothing changed. Off the frame: a walk of the empty blocks
    /// alone, nothing freed under the lock (a block keeps its lists for the next of its
    /// number).
    pub fn trim(&self, dry_run: bool) -> TrimReport {
        self.trim_empty(dry_run, false)
    }

    /// Gives back the empty blocks past one per kind of memory, as [`Self::trim`] does: the
    /// smallest stays for the next resource: one it holds, made again and again, opens no block; a
    /// larger one opens its own again, the price of the memory given back.
    /// Whether one is given back is told by the count of the blocks alone: no pressure asks it.
    pub(crate) fn trim_surplus(&self) {
        let _ = self.trim_empty(false, true);
    }

    /// The trim of the two above: every empty block, or with `keep_one` those past the smallest
    /// of each kind.
    fn trim_empty(&self, dry_run: bool, keep_one: bool) -> TrimReport {
        let objects = &self.objects;
        let mut set = objects.blocks.lock();
        #[cfg(test)]
        objects.blocks.walks.fetch_add(1, Ordering::Relaxed);
        let mut report = TrimReport::default();
        let BlockSet {
            ranges,
            open,
            free,
            of_kind,
            empty,
        } = &mut *set;
        let mut kept = [None; MemoryKind::ALL.len()];
        if keep_one {
            for number in empty.iter() {
                if let Some(block) = open.get(number).and_then(|slot| slot.open()) {
                    let smallest = &mut kept[block.kind.rank()];
                    let this = (block.bytes, number);
                    *smallest = Some(smallest.map_or(this, |least: (u64, usize)| least.min(this)));
                }
            }
        }
        for number in empty.iter() {
            let (Ok(block), Some(block_open)) = (
                u32::try_from(number),
                open.get(number).and_then(|slot| slot.open()),
            ) else {
                continue;
            };
            if kept[block_open.kind.rank()].is_some_and(|(_, least)| least == number) {
                continue;
            }
            // The bytes the API made of the block, which the budget took and gets back at its
            // release: never the bytes it asked. A read of its information, under its own lock.
            let taken = objects
                .heaps
                .held_at(block_open.heap.raw().index())
                .map_or(block_open.bytes, |held| held.info.taken);
            if dry_run {
                report.given_back_bytes += taken;
                report.given_back_blocks += 1;
                continue;
            }
            // Destroying takes no lock of the blocks: it is called under this one, so that no
            // creation takes a range of the block in between.
            if let Err(error) = self.retire_object(DeviceObject::Heap(block_open.heap)) {
                report.refused_blocks += 1;
                objects.blocks.refused(&error, block);
                continue;
            }
            report.given_back_bytes += taken;
            report.given_back_blocks += 1;
            ranges.close_block(block);
            open[number] = BlockSlot::Free;
            of_kind[block_open.kind.rank()].remove(number);
            free.insert(number);
        }
        if !dry_run {
            // The blocks closed are free now; those refused stay empty, for a later trim.
            empty.difference_with(free);
        }
        report
    }

    /// Whether `buffer` may be named now: one load of its word of state, then one indirect
    /// call to the realization's word. `AwaitingResidency` for a buffer gone, so that nothing
    /// names it.
    pub fn buffer_state(&self, buffer: BufferId) -> ResourceState {
        self.state_of(
            self.objects
                .buffers
                .live(buffer.raw(), "buffer")
                .ok()
                .map(|(_, native)| native),
        )
    }

    /// Whether `texture` may be named now, as `buffer_state`.
    pub fn texture_state(&self, texture: TextureId) -> ResourceState {
        self.state_of(
            self.objects
                .textures
                .live(texture.raw(), "texture")
                .ok()
                .map(|(_, native)| native),
        )
    }

    fn state_of(&self, native: Option<NativeSlot>) -> ResourceState {
        match native {
            Some(native) if self.backend_ref().is_ready(native) => ResourceState::Ready,
            _ => ResourceState::AwaitingResidency,
        }
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::AtomicU64;

    use super::*;
    use crate::memory::kinds::{BufferUsage, TextureFormat, TextureUsage};
    use crate::retire::tests::device_with_budget_in_pages;

    /// Fixed (test): the first and the largest block of the rule below, in mebibytes.
    const FIRST: u64 = 32;
    const MOST: u64 = 256;

    /// The blocks of a kind double from the first to the largest, never past it, and a block holds
    /// what opens it. Faults seen failing: a first block of the largest size; no doubling; a block
    /// smaller than the resource.
    #[test]
    fn a_block_doubles_the_largest_open_and_holds_its_resource() {
        let next = |largest, asked| next_block_bytes(largest, (FIRST, MOST), asked);
        assert_eq!(next(None, 1), FIRST);
        assert_eq!(next(Some(FIRST), 1), FIRST * 2);
        assert_eq!(next(Some(MOST), 1), MOST);
        assert_eq!(next(None, FIRST * 2 + 1), FIRST * 4);
        assert_eq!(next(Some(FIRST), MOST), MOST);
        // Every block of one size, `gpu.heap.block_bytes` set.
        assert_eq!(next_block_bytes(None, (MOST, MOST), 1), MOST);
    }

    /// The step the realization of the test rounds its footprints to, and aligns them on.
    const PAGE: u64 = 256;
    /// The bytes of the buffer asked, off that step.
    const ASKED: u64 = 100;

    /// The public way returns the size and the alignment the realization reads, for a buffer and
    /// for a texture. Fault seen failing: an alignment of 1 returned.
    #[test]
    fn the_footprint_is_what_the_realization_reads() {
        static BUDGET: AtomicU64 = AtomicU64::new(1 << 40);
        let device = device_with_budget_in_pages(&BUDGET, PAGE);
        let (account, name) = account_and_name("gpu.footprint_asked")
            .unwrap_or_else(|error| panic!("an account: {error}"));
        let buffer = BufferDesc {
            bytes: ASKED,
            kind: MemoryKind::Device,
            usage: BufferUsage::COPY_SOURCE,
            account,
            name,
        };
        assert_eq!(
            device.footprint(ResourceDesc::Buffer(&buffer)),
            Ok(Footprint {
                bytes: PAGE,
                align: PAGE
            })
        );
        let texture = TextureDesc::one_level(
            [3, 2],
            TextureFormat::Depth32Float,
            TextureUsage::RENDER_TARGET,
            account,
            name,
        );
        let texture = ResourceDesc::Texture(&texture);
        let read = device.backend_ref().footprint(texture);
        assert_eq!(read.as_ref().map(|footprint| footprint.align), Ok(PAGE));
        assert_eq!(device.footprint(texture), read);
    }
}
