//! The heaps of a device and the resources made in them. A durable resource under
//! `gpu.heap.dedicated_min_bytes` lives in a block of `gpu.heap.block_bytes` the device makes
//! itself, sub-allocated in a constant time without allocating on the processor; from that
//! size on, it has an allocation of its own; a resource placed by its owner lives at the offset
//! of a heap the owner made, its aliasing the owner's (the render graph's). Every resource
//! carries the account of the module that asks it.
//!
//! What each creation pays: off the frame, one indirect call for the footprint, one for the
//! creation, one atomic add for the bytes the engine took (a heap, a resource of its own
//! allocation), and, for a sub-allocated resource, the lock of the blocks (never taken in a frame)
//! and two bit searches; a new block costs one more creation and its free lists. No lock and
//! no allocation in a frame: the frame reads the word of state of a handle only.

use std::sync::{Mutex, PoisonError};

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_collections::{NameId, intern};

use crate::backend::objects::{CreateRequest, NativePlacement, NativeSlot, ResourceDesc};
use crate::device::GpuDevice;
use crate::memory::kinds::{
    BufferDesc, HeapDesc, MemoryKind, Placement, ResourceState, TextureDesc,
};
use crate::memory::suballoc::SubAllocator;
use crate::model::error::GpuError;
use crate::model::handles::{BufferId, HeapId, TextureId};
use crate::retire::{Backing, HeapInfo, ResourceInfo, RetiredKind};
use crate::settings::memory::ObjectSizes;

/// Fixed (format): the account of the blocks a device makes itself, and the name each block
/// carries.
const BLOCK_ACCOUNT: &str = "gpu.blocks";

/// The blocks a device makes itself, and their ranges: behind one lock, taken off the frame
/// only, at a creation or at the service point.
pub(crate) struct HeapBlocks {
    inner: Mutex<BlockSet>,
    block_bytes: u64,
    account: MemoryAccount,
    name: NameId,
}

/// What the lock of the blocks holds.
struct BlockSet {
    ranges: SubAllocator,
    /// For each block open, its heap and its kind of memory; the index is the block's number.
    open: Vec<Option<OpenBlock>>,
}

/// A block open.
#[derive(Clone, Copy, Debug)]
struct OpenBlock {
    heap: HeapId,
    native: NativeSlot,
    kind: MemoryKind,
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
        let account = declare_account(BLOCK_ACCOUNT).map_err(|_| GpuError::TableFull {
            table: "memory accounts",
            capacity: u32::from(u16::MAX),
            setting: "none (a format of 16 bits)",
        })?;
        let name = intern(BLOCK_ACCOUNT).map_err(|_| GpuError::TableFull {
            table: "names",
            capacity: u32::MAX,
            setting: "names.max_bytes",
        })?;
        Ok(Self {
            inner: Mutex::new(BlockSet {
                ranges: SubAllocator::new(sizes.max_heaps, nodes),
                open: (0..sizes.max_heaps).map(|_| None).collect(),
            }),
            block_bytes: sizes.block_bytes,
            account,
            name,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BlockSet> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The bytes of a block.
    pub(crate) fn block_bytes(&self) -> u64 {
        self.block_bytes
    }

    /// The heap of the block `block`, open.
    pub(crate) fn heap_of(&self, block: u32) -> Option<HeapId> {
        let set = self.lock();
        set.open
            .get(usize::try_from(block).ok()?)
            .copied()
            .flatten()
            .map(|open| open.heap)
    }

    /// The blocks open and the bytes taken in them.
    pub(crate) fn usage(&self) -> (u32, u64) {
        let set = self.lock();
        let mut blocks = 0;
        let mut taken = 0;
        for (number, block) in set.open.iter().enumerate() {
            if block.is_some() {
                blocks += 1;
                taken += u32::try_from(number).map_or(0, |number| set.ranges.taken_bytes(number));
            }
        }
        (blocks, taken)
    }
}

impl GpuDevice {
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
        let native = match self.backend_ref().create(&CreateRequest::Heap(desc)) {
            Ok(native) => native,
            Err(error) => {
                objects.heaps.put_back(index);
                return Err(error);
            }
        };
        let handle = objects.heaps.publish(
            index,
            native,
            HeapInfo {
                bytes: desc.bytes,
                kind: desc.kind,
                account: desc.account,
                name: desc.name,
                block,
            },
        );
        objects.budget.take(desc.bytes);
        Ok((HeapId::from_raw(handle), native))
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
        let objects = &self.objects;
        let index = objects.buffers.take()?;
        let made = self.place(ResourceDesc::Buffer(desc), desc.kind, at, |at| {
            CreateRequest::Buffer {
                desc,
                at,
                upload_ring: false,
            }
        });
        match made {
            Ok((native, backing)) => {
                if backing == Backing::Own {
                    objects.budget.take(desc.bytes);
                }
                let handle = objects.buffers.publish(
                    index,
                    native,
                    ResourceInfo {
                        bytes: desc.bytes,
                        kind: desc.kind,
                        account: desc.account,
                        name: desc.name,
                        backing,
                        texture: None,
                    },
                );
                Ok(BufferId::from_raw(handle))
            }
            Err(error) => {
                objects.buffers.put_back(index);
                Err(error)
            }
        }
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
        let objects = &self.objects;
        let index = objects.textures.take()?;
        let made = self.place(ResourceDesc::Texture(desc), desc.kind, at, |at| {
            CreateRequest::Texture { desc, at }
        });
        match made {
            Ok((native, backing)) => {
                if backing == Backing::Own {
                    objects.budget.take(desc.packed_bytes());
                }
                let handle = objects.textures.publish(
                    index,
                    native,
                    ResourceInfo {
                        bytes: desc.packed_bytes(),
                        kind: desc.kind,
                        account: desc.account,
                        name: desc.name,
                        backing,
                        texture: Some(*desc),
                    },
                );
                Ok(TextureId::from_raw(handle))
            }
            Err(error) => {
                objects.textures.put_back(index);
                Err(error)
            }
        }
    }

    /// Makes the native resource `resource` of `kind`: at the placement its owner gives, of its
    /// own allocation from `gpu.heap.dedicated_min_bytes` on, sub-allocated in a block below.
    fn place<'d>(
        &self,
        resource: ResourceDesc<'_>,
        kind: MemoryKind,
        at: Option<Placement>,
        request: impl Fn(Option<NativePlacement>) -> CreateRequest<'d>,
    ) -> Result<(NativeSlot, Backing), GpuError> {
        let backend = self.backend_ref();
        let objects = &self.objects;
        if let Some(at) = at {
            let (heap, native) = objects.heaps.live(at.heap.raw(), "heap")?;
            let slot = backend.create(&request(Some(NativePlacement {
                heap: native,
                offset: at.offset,
            })))?;
            objects.heaps.add_dependant(heap);
            return Ok((
                slot,
                Backing::Placed {
                    heap: at.heap,
                    offset: at.offset,
                },
            ));
        }
        let footprint = backend.footprint(resource)?;
        if footprint.bytes >= objects.dedicated_min_bytes()
            || footprint.bytes > objects.blocks.block_bytes()
        {
            return Ok((backend.create(&request(None))?, Backing::Own));
        }
        let blocks = &objects.blocks;
        let mut set = blocks.lock();
        // Every open block of the kind is tried, in the order of their numbers: a few per
        // device.
        let BlockSet { ranges, open } = &mut *set;
        let mut taken = open.iter().enumerate().find_map(|(number, block)| {
            let block = (*block).filter(|block| block.kind == kind)?;
            ranges
                .take(
                    u32::try_from(number).ok()?,
                    footprint.bytes,
                    footprint.align,
                )
                .map(|range| (range, block))
        });
        if taken.is_none() {
            let Some(number) = set.open.iter().position(Option::is_none) else {
                return Err(GpuError::TableFull {
                    table: "heaps",
                    capacity: u32::try_from(set.open.len()).unwrap_or(u32::MAX),
                    setting: "gpu.objects.max_heaps",
                });
            };
            let number = u32::try_from(number).unwrap_or(u32::MAX);
            if !set.ranges.open_block(number, blocks.block_bytes) {
                return Err(GpuError::TableFull {
                    table: "ranges of the blocks",
                    capacity: u32::MAX,
                    setting: "gpu.objects.max_buffers",
                });
            }
            let desc = HeapDesc {
                bytes: blocks.block_bytes,
                kind,
                account: blocks.account,
                name: blocks.name,
            };
            let (heap, native) = match self.make_heap(&desc, Some(number)) {
                Ok(made) => made,
                Err(error) => {
                    set.ranges.close_block(number);
                    return Err(error);
                }
            };
            let block = OpenBlock { heap, native, kind };
            set.open[usize::try_from(number).unwrap_or(usize::MAX)] = Some(block);
            taken = set
                .ranges
                .take(number, footprint.bytes, footprint.align)
                .map(|range| (range, block));
        }
        let Some((range, block)) = taken else {
            return Err(GpuError::OutOfBounds {
                what: "a resource in a block",
            });
        };
        match backend.create(&request(Some(NativePlacement {
            heap: block.native,
            offset: range.offset,
        }))) {
            Ok(slot) => {
                if let Ok((heap, _)) = objects.heaps.live(block.heap.raw(), "heap") {
                    objects.heaps.add_dependant(heap);
                }
                Ok((slot, Backing::Block(range)))
            }
            Err(error) => {
                set.ranges.give(range);
                Err(error)
            }
        }
    }

    /// Gives back the memory the resource `info` released held: its own allocation, its range
    /// in its block, or its place in its heap. At the service point.
    pub(crate) fn give_backing(&self, info: ResourceInfo) {
        let objects = &self.objects;
        let heap = match info.backing {
            Backing::Own => {
                objects.budget.give(info.bytes);
                return;
            }
            Backing::Placed { heap, .. } => heap,
            Backing::Block(range) => {
                let mut set = objects.blocks.lock();
                set.ranges.give(range);
                match set
                    .open
                    .get(usize::try_from(range.block).unwrap_or(usize::MAX))
                {
                    Some(Some(block)) => block.heap,
                    _ => return,
                }
            }
        };
        objects.dependant_left(RetiredKind::Heap, heap.raw());
    }

    /// The empty blocks, closed and handed to `retire`: what a trim gives back. With `dry_run`,
    /// counted only. At the service point.
    pub(crate) fn trim_blocks(&self, dry_run: bool, mut retire: impl FnMut(HeapId)) -> u64 {
        let objects = &self.objects;
        let mut set = objects.blocks.lock();
        let mut freed = 0;
        for number in 0..set.open.len() {
            let Ok(block) = u32::try_from(number) else {
                break;
            };
            let Some(open) = set.open[number] else {
                continue;
            };
            if !set.ranges.is_empty(block) {
                continue;
            }
            freed += objects.blocks.block_bytes;
            if !dry_run {
                set.ranges.close_block(block);
                set.open[number] = None;
                retire(open.heap);
            }
        }
        freed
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
