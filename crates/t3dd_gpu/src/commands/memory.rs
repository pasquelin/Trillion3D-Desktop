//! What the commands `gpu.memory.status`, `gpu.memory.trim`, `gpu.resource.list` and
//! `gpu.resource.get` read of a device: plain values, off the frame, written into what the
//! caller gives so that a reading allocates only what the caller grows.

use t3dd_alloc::MemoryAccount;
use t3dd_collections::NameId;

use crate::device::GpuDevice;
use crate::memory::budget::MemoryPressure;
use crate::memory::kinds::{DeviceObject, MemoryKind, Placement};
use crate::model::handles::{BufferId, HeapId, TextureId};
use crate::retire::{Backing, Held, ResourceInfo};
use crate::settings::memory::CardLimited;

/// The sort of a resource, as the commands filter it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResourceSort {
    /// A buffer.
    Buffer,
    /// A texture.
    Texture,
    /// A heap, the blocks of the device's own included.
    Heap,
}

impl ResourceSort {
    /// Fixed (structure): every sort, in the order the list walks them.
    const ALL: [ResourceSort; 3] = [Self::Buffer, Self::Texture, Self::Heap];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Buffer => "buffer",
            Self::Texture => "texture",
            Self::Heap => "heap",
        }
    }
}

/// A resource of a device, as the commands show it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ResourceEntry {
    /// The object, its handle.
    pub object: DeviceObject,
    /// Its sort.
    pub sort: ResourceSort,
    /// Its name.
    pub name: NameId,
    /// Its bytes.
    pub bytes: u64,
    /// Its kind of memory.
    pub kind: MemoryKind,
    /// The account of the module that asked it.
    pub account: MemoryAccount,
    /// Whether it retires.
    pub retiring: bool,
    /// The live objects that name it and hold it while it retires.
    pub held_by: u32,
    /// Its heap and its offset there: placed by its owner, or in a block of the device; none
    /// for an allocation of its own and for a heap.
    pub placement: Option<Placement>,
    /// For a heap, whether it is a block of the device's own.
    pub block: bool,
}

/// What the resources hold, by one key.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MemoryGrouping {
    /// By kind of memory.
    Kind,
    /// By account.
    Account,
    /// By heap: what is placed in each.
    Heap,
}

/// The bytes of one group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemoryGroup {
    /// A kind of memory and the bytes of its resources.
    Kind(MemoryKind, u64),
    /// An account and the bytes of its resources.
    Account(MemoryAccount, u64),
    /// A heap and the bytes placed in it.
    Heap(HeapId, u64),
}

/// The memory of a device, as `gpu.memory.status` shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MemoryReport {
    /// The budget the system gives, as last read.
    pub budget_bytes: u64,
    /// What the process holds of it, as the system says it; `None` while it does not.
    pub used_bytes: Option<u64>,
    /// What the engine took itself: its heaps and its resources of their own allocation.
    pub taken_bytes: u64,
    /// The pressure.
    pub pressure: MemoryPressure,
    /// The blocks of the device's own, open.
    pub blocks: u32,
    /// The bytes of a block.
    pub block_bytes: u64,
    /// The bytes taken in the blocks.
    pub block_taken_bytes: u64,
    /// The slots of buffers not free: live, retiring, or being made.
    pub buffers: u32,
    /// The slots of textures not free, as `buffers`.
    pub textures: u32,
    /// The slots of heaps not free, as `buffers`, the blocks of the device's own included.
    pub heaps: u32,
    /// The tables the limit of the card brought under the size asked, and what was asked.
    pub card_limited: CardLimited,
}

/// Fixed (structure): where the sort starts in a cursor of `gpu.resource.list`, after the
/// index of the slot.
const CURSOR_SORT_SHIFT: u32 = u32::BITS;

impl GpuDevice {
    /// The memory of the device: the budget as last read, the blocks, the resources held.
    pub fn memory_report(&self) -> MemoryReport {
        let status = self.memory_status();
        let objects = &self.objects;
        let (blocks, block_taken_bytes) = objects.blocks.usage();
        let buffers = objects.buffers.held_count();
        let textures = objects.textures.held_count();
        let heaps = objects.heaps.held_count();
        MemoryReport {
            budget_bytes: status.budget_bytes,
            used_bytes: status.used_bytes,
            taken_bytes: status.taken_bytes,
            pressure: status.pressure,
            blocks,
            block_bytes: objects.blocks.block_bytes(),
            block_taken_bytes,
            buffers,
            textures,
            heaps,
            card_limited: objects.sizes.card_limited,
        }
    }

    /// The bytes of the buffers and textures held, grouped `by`, written into `out` (cleared
    /// first).
    pub fn memory_by(&self, by: MemoryGrouping, out: &mut Vec<MemoryGroup>) {
        out.clear();
        let objects = &self.objects;
        for table in [&objects.buffers, &objects.textures] {
            for index in 0..table.capacity() {
                let Some(held) = table.held_at(index) else {
                    continue;
                };
                let info = held.info;
                // Only a grouping by heap reads where a resource is, which takes the lock of
                // the blocks.
                let group = match by {
                    MemoryGrouping::Kind => MemoryGroup::Kind(info.kind, info.bytes),
                    MemoryGrouping::Account => MemoryGroup::Account(info.account, info.bytes),
                    MemoryGrouping::Heap => match self.placement_of(info.backing) {
                        Some(placement) => MemoryGroup::Heap(placement.heap, info.bytes),
                        None => continue,
                    },
                };
                add_to(out, group);
            }
        }
    }

    /// The resources held, of `sort` when given, of `account` when given, from `cursor` (0 for
    /// the first), at most `limit`, written into `out` (cleared first): the cursor of the next
    /// page, none after the last.
    pub fn resource_list(
        &self,
        sort: Option<ResourceSort>,
        account: Option<MemoryAccount>,
        cursor: u64,
        limit: usize,
        out: &mut Vec<ResourceEntry>,
    ) -> Option<u64> {
        out.clear();
        if limit == 0 {
            // A page of nothing would give its own cursor back, without end.
            return None;
        }
        let first = usize::try_from(cursor >> CURSOR_SORT_SHIFT).unwrap_or(usize::MAX);
        let mut index = u32::try_from(cursor & u64::from(u32::MAX)).unwrap_or(0);
        for (rank, walked) in ResourceSort::ALL.into_iter().enumerate().skip(first) {
            if sort.is_some_and(|sort| sort != walked) {
                index = 0;
                continue;
            }
            while let Some((entry, next)) = self.entry_from(walked, index) {
                if out.len() == limit {
                    let rank = u64::try_from(rank).unwrap_or(u64::MAX);
                    return Some(rank << CURSOR_SORT_SHIFT | u64::from(index));
                }
                index = next;
                if account.is_none_or(|account| account == entry.account) {
                    out.push(entry);
                }
            }
            index = 0;
        }
        None
    }

    /// The resource `object`, when the device holds it.
    pub fn resource(&self, object: DeviceObject) -> Option<ResourceEntry> {
        let (sort, handle) = match object {
            DeviceObject::Buffer(id) => (ResourceSort::Buffer, id.raw()),
            DeviceObject::Texture(id) => (ResourceSort::Texture, id.raw()),
            DeviceObject::Heap(id) => (ResourceSort::Heap, id.raw()),
            DeviceObject::View(_) | DeviceObject::Sampler(_) => return None,
        };
        // Its own slot alone is read, never the slots after it.
        let entry = self.entry_at(sort, handle.index())?;
        (entry.object == object).then_some(entry)
    }

    /// The first resource of `sort` held in the slot `from` or after, and the slot after it.
    fn entry_from(&self, sort: ResourceSort, from: u32) -> Option<(ResourceEntry, u32)> {
        let objects = &self.objects;
        let capacity = match sort {
            ResourceSort::Buffer => objects.buffers.capacity(),
            ResourceSort::Texture => objects.textures.capacity(),
            ResourceSort::Heap => objects.heaps.capacity(),
        };
        (from..capacity).find_map(|index| Some((self.entry_at(sort, index)?, index + 1)))
    }

    /// The resource of `sort` held in the slot `index`.
    fn entry_at(&self, sort: ResourceSort, index: u32) -> Option<ResourceEntry> {
        let objects = &self.objects;
        match sort {
            ResourceSort::Buffer => objects.buffers.held_at(index).map(|held| {
                let object = DeviceObject::Buffer(BufferId::from_raw(held.handle));
                self.resource_entry(held, object, sort)
            }),
            ResourceSort::Texture => objects.textures.held_at(index).map(|held| {
                let object = DeviceObject::Texture(TextureId::from_raw(held.handle));
                self.resource_entry(held, object, sort)
            }),
            ResourceSort::Heap => objects.heaps.held_at(index).map(|held| ResourceEntry {
                object: DeviceObject::Heap(HeapId::from_raw(held.handle)),
                sort,
                name: held.info.name,
                bytes: held.info.bytes,
                kind: held.info.kind,
                account: held.info.account,
                retiring: held.retiring,
                held_by: held.dependants,
                placement: None,
                block: held.info.block.is_some(),
            }),
        }
    }

    /// The entry of a buffer or a texture held, named `object`.
    fn resource_entry(
        &self,
        held: Held<ResourceInfo>,
        object: DeviceObject,
        sort: ResourceSort,
    ) -> ResourceEntry {
        let info = held.info;
        ResourceEntry {
            object,
            sort,
            name: info.name,
            bytes: info.bytes,
            kind: info.kind,
            account: info.account,
            retiring: held.retiring,
            held_by: held.dependants,
            placement: self.placement_of(info.backing),
            block: false,
        }
    }

    /// The heap and the offset of a resource backed by `backing`: none for an allocation of
    /// its own.
    fn placement_of(&self, backing: Backing) -> Option<Placement> {
        match backing {
            Backing::Own => None,
            Backing::Placed { heap, offset } => Some(Placement { heap, offset }),
            Backing::Block(range) => {
                self.objects
                    .blocks
                    .heap_of(range.block)
                    .map(|heap| Placement {
                        heap,
                        offset: range.offset,
                    })
            }
        }
    }
}

/// Adds `group` to the group of its key in `out`, or appends it.
fn add_to(out: &mut Vec<MemoryGroup>, group: MemoryGroup) {
    let found = out.iter_mut().find_map(|held| match (held, group) {
        (MemoryGroup::Kind(kind, bytes), MemoryGroup::Kind(key, _)) if *kind == key => Some(bytes),
        (MemoryGroup::Account(account, bytes), MemoryGroup::Account(key, _)) if *account == key => {
            Some(bytes)
        }
        (MemoryGroup::Heap(heap, bytes), MemoryGroup::Heap(key, _)) if *heap == key => Some(bytes),
        _ => None,
    });
    let added = match group {
        MemoryGroup::Kind(_, bytes)
        | MemoryGroup::Account(_, bytes)
        | MemoryGroup::Heap(_, bytes) => bytes,
    };
    match found {
        Some(bytes) => *bytes = bytes.saturating_add(added),
        None => out.push(group),
    }
}
