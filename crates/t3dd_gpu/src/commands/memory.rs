//! What the commands `gpu.memory.status`, `gpu.memory.trim`, `gpu.resource.list` and
//! `gpu.resource.get` read of a device: plain values, off the frame, written into what the
//! caller gives so that a reading allocates only what the caller grows. And the set of those
//! commands and of `gpu.queue.list`: each reaches the device through the weak reference the
//! state of the module holds, and lets it go before it answers.

use core::num::NonZeroU32;

use t3dd_alloc::MemoryAccount;
use t3dd_base::{MessageTemplate, RawHandle};
use t3dd_collections::NameId;
use t3dd_command::{CommandError, ObserveCtx};

use crate::binding::ViewResource;
use crate::commands::queue::service_text;
use crate::commands::refusal_without_state;
use crate::commands::status::{CLOSED_DETAIL, GpuState, NoDevice};
use crate::device::GpuDevice;
use crate::memory::budget::MemoryPressure;
use crate::memory::kinds::{BufferUsage, DeviceObject, MemoryKind, Placement};
use crate::model::handles::{BufferId, HeapId, TextureId};
use crate::retire::{
    Backing, HeapInfo, Held, KeptResource, ObjectSlots, ResourceInfo, TextureShape, widen,
};
use crate::settings::memory::{CardLimited, LIST_LIMIT_HIGHEST};

/// A resource held that passes the filter of its account: what an entry is built from.
enum Passing {
    /// A buffer or a texture, named by its object, and what it was made with.
    Resource(Held<ResourceInfo>, DeviceObject, Described),
    /// A heap.
    Heap(Held<HeapInfo>),
}

impl Passing {
    /// The account of the module that asked it.
    fn account(&self) -> MemoryAccount {
        match self {
            Self::Resource(held, ..) => held.info.account,
            Self::Heap(held) => held.info.account,
        }
    }
}

/// What a buffer or a texture was made with, kept by its table: what `gpu.resource.get` says
/// of its description.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Described {
    /// A buffer, and its uses.
    Buffer(BufferUsage),
    /// A texture, and its shape.
    Texture(TextureShape),
}

/// What a buffer or a texture keeps beyond its entry: what it was made with, and where it lives.
type Kept = (Described, Backing);

#[cfg(test)]
thread_local! {
    /// For the tests: the entries of resources this thread built.
    pub(crate) static ENTRIES_BUILT: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

/// The sort of a resource, as the commands filter it and as `gpu.resource.list` takes it
/// (`kind`).
#[t3dd_command::command_args]
#[reflect(name = "gpu.resource_sort", default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ResourceSort {
    /// A buffer.
    #[default]
    Buffer,
    /// A texture.
    Texture,
    /// A heap, the blocks of the device's own included.
    Heap,
}

// Every sort, in the order the list walks them, a cursor holding the rank of the one it
// stopped in.
t3dd_base::define_choice_table!(pub(crate) ResourceSort { Buffer, Texture, Heap } wide);

impl ResourceSort {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Buffer => "buffer",
            Self::Texture => "texture",
            Self::Heap => "heap",
        }
    }
}

/// A resource of a device, as an entry of a list shows it: its placement is read apart
/// (`GpuDevice::placement`).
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
    /// For a heap, whether it is a block of the device's own.
    pub block: bool,
    /// For a heap, the bytes the API made of it; `None` for a buffer or a texture.
    pub taken_bytes: Option<u64>,
}

/// What the resources hold, by one key, as `gpu.memory.status` takes it (`by`).
#[t3dd_command::command_args]
#[reflect(name = "gpu.memory_grouping", default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum MemoryGrouping {
    /// By kind of memory.
    #[default]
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
    /// The bytes of the largest block (`gpu.heap.block_bytes`).
    pub block_bytes: u64,
    /// The bytes of the blocks open, all together.
    pub block_open_bytes: u64,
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
    /// The heaps the API made of other bytes than their footprint since the opening, each said
    /// in the journal.
    pub heaps_past_footprint: u64,
}

/// Fixed (structure): where the sort starts in a cursor of `gpu.resource.list`, after the
/// index of the slot.
const CURSOR_SORT_SHIFT: u32 = u32::BITS;

impl GpuDevice {
    /// The memory of the device: the budget as last read, the blocks, the resources held.
    pub fn memory_report(&self) -> MemoryReport {
        let status = self.memory_status();
        let objects = &self.objects;
        let blocks = objects.blocks.usage();
        let buffers = objects.buffers.held_count();
        let textures = objects.textures.held_count();
        let heaps = objects.heaps.held_count();
        MemoryReport {
            budget_bytes: status.budget_bytes,
            used_bytes: status.used_bytes,
            taken_bytes: status.taken_bytes,
            pressure: status.pressure,
            blocks: blocks.blocks,
            block_bytes: objects.blocks.block_bytes(),
            block_open_bytes: blocks.open_bytes,
            block_taken_bytes: blocks.taken_bytes,
            buffers,
            textures,
            heaps,
            card_limited: objects.sizes.card_limited,
            heaps_past_footprint: objects.budget.heaps_past_footprint(),
        }
    }

    /// The bytes of the buffers and textures held, grouped `by`, written into `out` (cleared
    /// first).
    pub fn memory_by(&self, by: MemoryGrouping, out: &mut Vec<MemoryGroup>) {
        out.clear();
        let objects = &self.objects;
        self.group_into(&objects.buffers, by, out);
        self.group_into(&objects.textures, by, out);
    }

    /// Adds the resources `table` holds to the groups `out`, by `by`.
    fn group_into<I: KeptResource>(
        &self,
        table: &ObjectSlots<I>,
        by: MemoryGrouping,
        out: &mut Vec<MemoryGroup>,
    ) {
        for index in 0..table.capacity() {
            let Some(held) = table.held_at(index) else {
                continue;
            };
            let info = held.info.resource();
            // Only a grouping by heap reads where a resource is, which takes the lock of the
            // blocks.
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

    /// The resources held, of `sort` when given, of `account` when given, from `cursor` (0 for
    /// the first), at most `limit`, written into `out` (cleared first): the cursor of the next
    /// page, at the next resource that passes the filters; none when no resource is left. A
    /// resource of another account is never built; no placement is read, which takes the lock
    /// of the blocks for a resource in a block of the device's own (`placement` reads it apart).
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
        let mut index = t3dd_base::low_half(cursor);
        for walked in ResourceSort::ALL.into_iter().skip(first) {
            if sort.is_some_and(|sort| sort != walked) {
                index = 0;
                continue;
            }
            while out.len() < limit {
                let Some((entry, at)) = self.entry_from(walked, index, account) else {
                    break;
                };
                index = at + 1;
                out.push(entry);
            }
            // The page full: the next resource that passes is found, never built.
            if out.len() == limit
                && let Some(at) = self.slot_from(walked, index, account)
            {
                return Some(walked.wide_word() << CURSOR_SORT_SHIFT | u64::from(at));
            }
            index = 0;
        }
        None
    }

    /// The resource `object`, when the device holds it: its placement never read.
    pub fn resource(&self, object: DeviceObject) -> Option<ResourceEntry> {
        self.kept_at(object).map(|(entry, _)| entry)
    }

    /// The heap and the offset of the buffer or the texture `object` in it, when the device
    /// holds it: its slot alone read, at its generation; none for an allocation of its own, a
    /// heap, a view, a sampler, or a handle the device no longer holds. The lock of the blocks
    /// is taken for a range of a block of the device's own alone.
    pub fn placement(&self, object: DeviceObject) -> Option<Placement> {
        let objects = &self.objects;
        let backing = match object {
            DeviceObject::Buffer(id) => backing_at(&objects.buffers, id.raw()),
            DeviceObject::Texture(id) => backing_at(&objects.textures, id.raw()),
            DeviceObject::Heap(_) | DeviceObject::View(_) | DeviceObject::Sampler(_) => None,
        }?;
        self.placement_of(backing)
    }

    /// The resource `object`, when the device holds it, what it was made with, and its
    /// placement, read together, from one reading of its slot: no description and no placement
    /// for a heap.
    pub(crate) fn described(
        &self,
        object: DeviceObject,
    ) -> Option<(ResourceEntry, Option<Described>, Option<Placement>)> {
        let (entry, kept) = self.kept_at(object)?;
        let placement = kept.and_then(|(_, backing)| self.placement_of(backing));
        Some((entry, kept.map(|(described, _)| described), placement))
    }

    /// The resource `object`, when the device holds it, and what a buffer or a texture keeps
    /// beyond its entry, from one reading of its slot.
    fn kept_at(&self, object: DeviceObject) -> Option<(ResourceEntry, Option<Kept>)> {
        let (sort, handle) = resource_handle(object)?;
        // Its own slot alone is read, never the slots after it; a slot taken again holds
        // another generation, never answered for this one.
        let built = self.built_at(sort, handle.index(), None)?;
        (built.0.object == object).then_some(built)
    }

    /// The cases of the table of resources of the live views that name `object`, written
    /// into `out` (cleared first): a walk of the views, each read alone under the lock of the
    /// information of the views. A view made or released meanwhile may be said or not.
    pub(crate) fn views_of(&self, object: DeviceObject, out: &mut Vec<u32>) {
        out.clear();
        let named = match object {
            DeviceObject::Buffer(id) => ViewResource::Buffer(id),
            DeviceObject::Texture(id) => ViewResource::Texture(id),
            DeviceObject::Heap(_) | DeviceObject::View(_) | DeviceObject::Sampler(_) => return,
        };
        let views = &self.objects.views;
        for case in 0..views.capacity() {
            if let Some(held) = views.held_at(case)
                && !held.retiring
                && held.info.resource == named
            {
                out.push(case);
            }
        }
    }

    /// The buffers and the textures held whose realization does not say them ready: a walk
    /// of their slots, one call of the realization for each held. 0 where every resource is
    /// ready at once (Vulkan, the reference backend).
    pub fn awaiting_residency(&self) -> u32 {
        let objects = &self.objects;
        self.not_ready_in(&objects.buffers)
            .saturating_add(self.not_ready_in(&objects.textures))
    }

    /// The objects `table` holds that the realization does not say ready: their native slots
    /// alone read, their information never copied.
    fn not_ready_in<I: Copy>(&self, table: &ObjectSlots<I>) -> u32 {
        let backend = self.backend_ref();
        let mut waiting: u32 = 0;
        for index in 0..table.capacity() {
            if let Some(native) = table.native_held_at(index)
                && !backend.is_ready(native)
            {
                waiting = waiting.saturating_add(1);
            }
        }
        waiting
    }

    /// The first resource of `sort` held in the slot `from` or after, of `account` when given,
    /// and its slot.
    fn entry_from(
        &self,
        sort: ResourceSort,
        from: u32,
        account: Option<MemoryAccount>,
    ) -> Option<(ResourceEntry, u32)> {
        (from..self.slots_of(sort))
            .find_map(|index| Some((self.entry_at(sort, index, account)?, index)))
    }

    /// The slots of the table of `sort`.
    fn slots_of(&self, sort: ResourceSort) -> u32 {
        let objects = &self.objects;
        match sort {
            ResourceSort::Buffer => objects.buffers.capacity(),
            ResourceSort::Texture => objects.textures.capacity(),
            ResourceSort::Heap => objects.heaps.capacity(),
        }
    }

    /// The slot of the first resource of `sort` held in the slot `from` or after, of `account`
    /// when given: nothing of it built.
    fn slot_from(
        &self,
        sort: ResourceSort,
        from: u32,
        account: Option<MemoryAccount>,
    ) -> Option<u32> {
        (from..self.slots_of(sort)).find(|&index| self.passing(sort, index, account).is_some())
    }

    /// What the slot `index` of `sort` holds, of `account` when given: one of another account
    /// is left before its entry is built.
    fn passing(
        &self,
        sort: ResourceSort,
        index: u32,
        account: Option<MemoryAccount>,
    ) -> Option<Passing> {
        let objects = &self.objects;
        let held = match sort {
            ResourceSort::Buffer => objects.buffers.held_at(index).map(|held| {
                let object = DeviceObject::Buffer(BufferId::from_raw(held.handle));
                let described = Described::Buffer(held.info.usage);
                Passing::Resource(held.common(), object, described)
            }),
            ResourceSort::Texture => objects.textures.held_at(index).map(|held| {
                let object = DeviceObject::Texture(TextureId::from_raw(held.handle));
                let described = Described::Texture(held.info.shape());
                Passing::Resource(held.common(), object, described)
            }),
            ResourceSort::Heap => objects.heaps.held_at(index).map(Passing::Heap),
        };
        held.filter(|passing| account.is_none_or(|account| account == passing.account()))
    }

    /// The resource of `sort` held in the slot `index`, of `account` when given, built: one of
    /// another account is left before anything of it is built.
    fn entry_at(
        &self,
        sort: ResourceSort,
        index: u32,
        account: Option<MemoryAccount>,
    ) -> Option<ResourceEntry> {
        self.built_at(sort, index, account).map(|(entry, _)| entry)
    }

    /// The resource of `sort` held in the slot `index`, of `account` when given, built, and
    /// what a buffer or a texture keeps beyond its entry, read from the same reading of its
    /// slot: its placement never read.
    fn built_at(
        &self,
        sort: ResourceSort,
        index: u32,
        account: Option<MemoryAccount>,
    ) -> Option<(ResourceEntry, Option<Kept>)> {
        let built = self
            .passing(sort, index, account)
            .map(|passing| match passing {
                Passing::Resource(held, object, described) => (
                    resource_entry(held, object, sort),
                    Some((described, held.info.backing)),
                ),
                Passing::Heap(held) => (
                    ResourceEntry {
                        object: DeviceObject::Heap(HeapId::from_raw(held.handle)),
                        sort,
                        name: held.info.name,
                        bytes: held.info.bytes,
                        kind: held.info.kind,
                        account: held.info.account,
                        retiring: held.retiring,
                        held_by: held.dependants,
                        block: held.info.block.is_some(),
                        taken_bytes: Some(held.info.taken),
                    },
                    None,
                ),
            });
        #[cfg(test)]
        if built.is_some() {
            ENTRIES_BUILT.with(|count| count.set(count.get() + 1));
        }
        built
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

/// The entry of a buffer or a texture held, named `object`.
fn resource_entry(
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
        block: false,
        taken_bytes: None,
    }
}

/// Where the resource of `handle` in `table` lives, when the table holds it at that generation.
fn backing_at<I: KeptResource>(table: &ObjectSlots<I>, handle: RawHandle) -> Option<Backing> {
    table
        .held_at(handle.index())
        .filter(|held| held.handle == handle)
        .map(|held| held.info.resource().backing)
}

impl MemoryGroup {
    /// Its key, in the order the groups are kept: the rank of the kind, the number of the
    /// account, the handle of the heap. The groups of one call are of one grouping, so the
    /// keys of two groupings are never compared.
    fn key(&self) -> u64 {
        match self {
            Self::Kind(kind, _) => kind.wide_word(),
            Self::Account(account, _) => u64::from(account.raw()),
            Self::Heap(heap, _) => {
                let raw = heap.raw();
                t3dd_base::word_of_halves(raw.generation().get(), raw.index())
            }
        }
    }

    /// Its bytes.
    fn bytes(&mut self) -> &mut u64 {
        match self {
            Self::Kind(_, bytes) | Self::Account(_, bytes) | Self::Heap(_, bytes) => bytes,
        }
    }
}

/// Adds `group` to the group of its key in `out`, kept sorted by key: a binary search per
/// resource, an insertion per group.
fn add_to(out: &mut Vec<MemoryGroup>, mut group: MemoryGroup) {
    let added = *group.bytes();
    match out.binary_search_by_key(&group.key(), MemoryGroup::key) {
        Ok(found) => {
            let bytes = out[found].bytes();
            *bytes = bytes.saturating_add(added);
        }
        Err(at) => out.insert(at, group),
    }
}

/// What a command of the device answers when the state of the module reaches no device, with
/// the reason `gpu.status` says (`detail`): the host opens none (`gpu.headless = none`); or the
/// device is closed, the module that owned it gone.
pub(crate) fn refusal_without_device(missing: NoDevice, state: &GpuState) -> CommandError {
    let (code, reason) = match missing {
        NoDevice::NotInThisHost => (
            t3dd_command::codes::UNSUPPORTED_IN_MODE,
            state.status.detail.clone(),
        ),
        NoDevice::Closed => (t3dd_command::codes::UNAVAILABLE, CLOSED_DETAIL.to_owned()),
    };
    CommandError::built(code, &NO_DEVICE, reason, Vec::new())
}

/// A state of the module that reaches no device: the reason `gpu.status` says.
static NO_DEVICE: MessageTemplate = MessageTemplate::checked(
    "{reason}",
    &["reason"],
    None,
    Some(crate::commands::GpuStatusCommand::NAME),
);

/// Runs `read` on the device the state of the module reaches, from a command at node S2; the
/// device dropped before the answer, never kept. Without a state, or without a device, the
/// refusal of the call.
pub(crate) fn on_device<R>(
    state: &GpuState,
    read: impl FnOnce(&GpuDevice) -> R,
) -> Result<R, CommandError> {
    let device = state
        .device()
        .map_err(|missing| refusal_without_device(missing, state))?;
    Ok(read(&device))
}

/// Runs `read` on the device of the module from a command that observes it: without a state of
/// the module, or without a device, the refusal of the call.
pub(crate) fn observe_device<R>(
    ctx: &ObserveCtx<'_>,
    read: impl FnOnce(&GpuDevice) -> Result<R, CommandError>,
) -> Result<R, CommandError> {
    ctx.with_module_state::<GpuState, _>(|state| on_device(state, read)?)
        .map_err(|missing| refusal_without_state(ctx.registry(), missing))?
}

/// The arguments of `gpu.memory.status`.
#[t3dd_command::command_args]
#[reflect(name = "gpu.memory_status_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MemoryStatusArgs {
    /// Groups the bytes of the buffers and textures held by their `kind` of memory, by their
    /// `account`, or by the `heap` they are placed in; no groups when absent.
    pub(crate) by: Option<MemoryGrouping>,
}

/// The tables the limit of the card brought under the size asked, as `gpu.memory.status`
/// says them.
#[t3dd_command::command_result]
#[reflect(name = "gpu.card_limited", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CardLimitedResult {
    /// The cases of the table of resources asked, when the card brought it under them; absent
    /// otherwise.
    pub(crate) resource_slots: Option<u32>,
    /// The cases of the table of samplers asked, when the card brought it under them; absent
    /// otherwise.
    pub(crate) sampler_slots: Option<u32>,
}

/// The upload ring, as `gpu.memory.status` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.upload_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct UploadResult {
    /// Its regions, one per image in flight.
    pub(crate) regions: u32,
    /// The bytes of a region.
    pub(crate) region_bytes: u64,
    /// The slices refused for want of room since the opening.
    pub(crate) refused: u32,
    /// The most bytes a region took in one turn since the opening.
    pub(crate) high_bytes: u64,
    /// The service points where a change of the ring waited for a background region leased.
    pub(crate) switch_waiting: u64,
    /// The changes of the ring the realization refused since the opening: the footprint of its
    /// new buffer, its new buffer not made, or the switch to it refused.
    pub(crate) switch_refused: u64,
    /// The service points where a growth of the ring was held by the budget.
    pub(crate) growth_held: u64,
    /// Where its size stands now: `settled`, `growing`, `held_by_budget` (the memory of the card is
    /// almost full), `refused_by_card` or `at_its_largest`.
    #[reflect(trusted)]
    pub(crate) growth: String,
    /// The bytes of a region it wants and has not yet; 0 when it wants none.
    pub(crate) growth_wanted_bytes: u64,
    /// What that means and what to do of it, in plain words; absent when there is nothing to do.
    #[reflect(trusted)]
    pub(crate) growth_advice: Option<String>,
    /// The background regions ready to be leased now.
    pub(crate) background_ready: u32,
    /// The leases refused since the opening because no background region was ready.
    pub(crate) background_refused: u64,
    /// Whether a shader may read it: the views of its regions are written.
    pub(crate) readable: bool,
    /// The most bytes one view of the card names, which bounds a region.
    pub(crate) view_bytes: u64,
}

/// The rings of reading back, as `gpu.memory.status` says them.
#[t3dd_command::command_result]
#[reflect(name = "gpu.readback_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ReadbackResult {
    /// The rings given back that wait for the end of their copies, given back at a service
    /// point.
    pub(crate) rings_releasing: u32,
    /// The read backs refused since the opening because every case of their ring was taken
    /// (`gpu.readback_full`), every ring of the device together.
    pub(crate) refused_full: u64,
}

/// The bytes of one group of the resources held.
#[t3dd_command::command_result]
#[reflect(name = "gpu.memory_group", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MemoryGroupResult {
    /// The kind of memory, the name of the account, or the handle of the heap.
    #[reflect(trusted)]
    pub(crate) key: String,
    /// The bytes of its buffers and textures.
    pub(crate) bytes: u64,
}

/// What `gpu.memory.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.memory_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MemoryStatusResult {
    /// The budget the system gives, in bytes, as read at the last service point.
    pub(crate) budget_bytes: u64,
    /// What the process holds of the memory, in bytes, as the system says it; absent while it
    /// does not.
    pub(crate) used_bytes: Option<u64>,
    /// What the engine took itself, in bytes: its heaps and its resources of their own
    /// allocation.
    pub(crate) taken_bytes: u64,
    /// `normal`, `warning` or `critical`.
    #[reflect(trusted)]
    pub(crate) pressure: String,
    /// The blocks of the device's own heaps, open.
    pub(crate) blocks: u32,
    /// The bytes of the largest block.
    pub(crate) block_bytes: u64,
    /// The bytes of the blocks open, all together.
    pub(crate) block_open_bytes: u64,
    /// The bytes taken in the blocks.
    pub(crate) block_taken_bytes: u64,
    /// The slots of buffers held: live, retiring or being made.
    pub(crate) buffers: u32,
    /// The slots of textures held, as `buffers`.
    pub(crate) textures: u32,
    /// The slots of heaps held, as `buffers`, the blocks of the device's own included.
    pub(crate) heaps: u32,
    /// The tables the limit of the card brought under the size asked.
    pub(crate) card_limited: CardLimitedResult,
    /// The heaps the API made of other bytes than their footprint since the opening, each said
    /// in the journal (channel `gpu`).
    pub(crate) heaps_past_footprint: u64,
    /// The upload ring.
    pub(crate) upload: UploadResult,
    /// The rings of reading back.
    pub(crate) readback: ReadbackResult,
    /// The buffers and textures held that are not ready to be named yet, counted at the call.
    pub(crate) awaiting_residency: u32,
    /// With `by`, the bytes of the buffers and textures held, by group: the kinds in their
    /// order, the accounts in the order of their declaration, the heaps by slot; absent without
    /// it.
    pub(crate) groups: Option<Vec<MemoryGroupResult>>,
}

/// One logical queue, as `gpu.queue.list` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.queue_line", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct QueueLine {
    /// `main`, `compute`, `copy` or `background`.
    #[reflect(trusted)]
    pub(crate) role: String,
    /// `native`, `folded` or `off`.
    #[reflect(trusted)]
    pub(crate) service: String,
    /// The role of the queue it is folded into; empty when it is not folded.
    #[reflect(trusted)]
    pub(crate) folded_into: String,
    /// The rank of the native queue under it.
    pub(crate) native: u32,
    /// `normal`, `low`, `slices` or `off`.
    #[reflect(trusted)]
    pub(crate) priority: String,
    /// The value the GPU reached on it.
    pub(crate) completed: u64,
    /// The highest value submitted on its native queue since the opening; 0 for none.
    pub(crate) submitted: u64,
    /// The deposits of its native queue not submitted yet, behind a held token.
    pub(crate) background_pending: u32,
}

/// What `gpu.queue.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.queue_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct QueueListResult {
    /// The logical queues, in the order of their ranks.
    pub(crate) queues: Vec<QueueLine>,
}

/// The arguments of `gpu.resource.list`.
#[t3dd_command::command_args]
#[reflect(name = "gpu.resource_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ResourceListArgs {
    /// Only the resources of this sort: `buffer`, `texture` or `heap`.
    pub(crate) kind: Option<ResourceSort>,
    /// Only the resources of this account of memory, by its name.
    pub(crate) account: Option<String>,
    /// The `next_cursor` of a page before; 0 for the first.
    #[reflect(range(0..=t3dd_reflect::EXACT_JSON_INTEGER))]
    pub(crate) cursor: u64,
    /// The entries of the page; `gpu.memory.list_limit` when 0, at most its highest bound.
    #[reflect(range(0..=LIST_LIMIT_HIGHEST))]
    pub(crate) limit: u32,
}

/// One resource, as `gpu.resource.list` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.resource_line", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ResourceLine {
    /// Its sort, then its handle: `buffer:12v3`, `texture:…`, `heap:…`.
    #[reflect(trusted)]
    pub(crate) handle: String,
    /// `buffer`, `texture` or `heap`.
    #[reflect(trusted)]
    pub(crate) kind: String,
    /// Its kind of memory.
    #[reflect(trusted)]
    pub(crate) memory: String,
    /// Its name, as the module that asked it gave it.
    #[reflect(untrusted)]
    pub(crate) name: String,
    /// Its bytes.
    pub(crate) bytes: u64,
    /// The name of the account of the module that asked it.
    #[reflect(trusted)]
    pub(crate) account: String,
    /// `live` or `retiring`.
    #[reflect(trusted)]
    pub(crate) state: String,
    /// The live objects that name it and hold it while it retires: the views of a resource,
    /// the resources placed in a heap.
    pub(crate) held_by: u32,
    /// Whether it is a block of the device's own heaps.
    pub(crate) block: bool,
    /// For a heap, the bytes the API made of it (`bytes`: those asked); absent for a buffer or
    /// a texture.
    pub(crate) taken_bytes: Option<u64>,
}

/// What `gpu.resource.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.resource_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ResourceListResult {
    /// The resources of the page: the buffers, then the textures, then the heaps.
    pub(crate) resources: Vec<ResourceLine>,
    /// The cursor of the next page; 0 at the end.
    pub(crate) next_cursor: u64,
}

/// The arguments of `gpu.resource.get`.
#[t3dd_command::command_args]
#[reflect(name = "gpu.resource_get_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ResourceGetArgs {
    /// The resource: `<buffer|texture|heap>:<index>v<generation>`, as `gpu.resource.list`
    /// writes it.
    pub(crate) handle: String,
}

/// Where a resource lives in a heap.
#[t3dd_command::command_result]
#[reflect(name = "gpu.resource_placement", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PlacementResult {
    /// The handle of the heap.
    #[reflect(trusted)]
    pub(crate) heap: String,
    /// The offset in it, in bytes.
    pub(crate) offset: u64,
}

/// The shape a resource was made with.
#[t3dd_command::command_result]
#[reflect(name = "gpu.resource_description", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DescriptionResult {
    /// Its uses, each by its name.
    #[reflect(trusted)]
    pub(crate) usage: Vec<String>,
    /// A texture's format; absent for a buffer.
    #[reflect(trusted)]
    pub(crate) format: Option<String>,
    /// A texture's width in texels; absent for a buffer.
    pub(crate) width: Option<u32>,
    /// A texture's height in texels; absent for a buffer.
    pub(crate) height: Option<u32>,
    /// A texture's levels of detail; absent for a buffer.
    pub(crate) mips: Option<u32>,
    /// A texture's layers; absent for a buffer.
    pub(crate) layers: Option<u32>,
    /// A texture's samples per texel; absent for a buffer.
    pub(crate) samples: Option<u32>,
}

/// What `gpu.resource.get` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.resource_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ResourceEntryResult {
    /// The resource, as `gpu.resource.list` says it.
    pub(crate) entry: ResourceLine,
    /// Its heap and its offset there; absent for an allocation of its own and for a heap.
    pub(crate) placement: Option<PlacementResult>,
    /// The cases of the table of resources of the live views that name it.
    pub(crate) views: Vec<u32>,
    /// The shape it was made with; absent for a heap.
    pub(crate) description: Option<DescriptionResult>,
}

/// The sort and the handle of `object`, when it is a resource.
pub(crate) fn resource_handle(object: DeviceObject) -> Option<(ResourceSort, RawHandle)> {
    match object {
        DeviceObject::Buffer(id) => Some((ResourceSort::Buffer, id.raw())),
        DeviceObject::Texture(id) => Some((ResourceSort::Texture, id.raw())),
        DeviceObject::Heap(id) => Some((ResourceSort::Heap, id.raw())),
        DeviceObject::View(_) | DeviceObject::Sampler(_) => None,
    }
}

/// The handle of a resource of `sort` as the commands write it: `buffer:12v3`.
pub(crate) fn handle_text(sort: ResourceSort, raw: RawHandle) -> String {
    format!("{}:{}v{}", sort.as_str(), raw.index(), raw.generation())
}

/// The resource `text` names, in the form `handle_text` writes; none for any other text.
pub(crate) fn handle_named(text: &str) -> Option<DeviceObject> {
    let (sort, rest) = text.split_once(':')?;
    let sort = ResourceSort::ALL
        .into_iter()
        .find(|known| known.as_str() == sort)?;
    let (index, generation) = rest.split_once('v')?;
    let raw = RawHandle::new(decimal(index)?, NonZeroU32::new(decimal(generation)?)?);
    Some(match sort {
        ResourceSort::Buffer => DeviceObject::Buffer(BufferId::from_raw(raw)),
        ResourceSort::Texture => DeviceObject::Texture(TextureId::from_raw(raw)),
        ResourceSort::Heap => DeviceObject::Heap(HeapId::from_raw(raw)),
    })
}

/// `text` read as a number of 32 bits written in decimal digits alone.
fn decimal(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// The name `account` was declared under.
fn account_name(account: MemoryAccount) -> String {
    account.stats().name.to_owned()
}

/// The account of memory named `name`: a walk of the accounts declared, at the call.
fn account_named(name: &str) -> Result<MemoryAccount, CommandError> {
    t3dd_alloc::accounts()
        .find(|stats| stats.name == name)
        .map(|stats| stats.account)
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::NOT_FOUND,
                t3dd_base::message!(
                    "no account of memory is named {account}; gpu.memory.status with by = account says those that hold resources",
                    account = name;
                    hint_command = set::GpuMemoryStatusCommand::NAME
                ),
            )
        })
}

/// What `gpu.memory.status` answers of `device`, its resources grouped `by` when given.
pub(crate) fn memory_status_of(
    device: &GpuDevice,
    by: Option<MemoryGrouping>,
) -> MemoryStatusResult {
    let report = device.memory_report();
    let ring = device.upload_ring();
    let (growth, growth_wanted_bytes) = ring.growth();
    let groups = by.map(|by| {
        let mut groups = Vec::new();
        device.memory_by(by, &mut groups);
        groups.iter().map(MemoryGroup::said).collect()
    });
    MemoryStatusResult {
        budget_bytes: report.budget_bytes,
        used_bytes: report.used_bytes,
        taken_bytes: report.taken_bytes,
        pressure: report.pressure.as_str().to_owned(),
        blocks: report.blocks,
        block_bytes: report.block_bytes,
        block_open_bytes: report.block_open_bytes,
        block_taken_bytes: report.block_taken_bytes,
        buffers: report.buffers,
        textures: report.textures,
        heaps: report.heaps,
        card_limited: CardLimitedResult {
            resource_slots: report.card_limited.resource_slots,
            sampler_slots: report.card_limited.sampler_slots,
        },
        heaps_past_footprint: report.heaps_past_footprint,
        upload: UploadResult {
            regions: ring.regions(),
            region_bytes: ring.region_bytes(),
            refused: t3dd_base::saturated_u32_of(ring.refused()),
            high_bytes: ring.high_bytes(),
            switch_waiting: ring.switch_waiting(),
            switch_refused: ring.switch_refused(),
            growth_held: ring.growth_held(),
            growth: growth.as_str().to_owned(),
            growth_wanted_bytes,
            growth_advice: growth.advice().map(str::to_owned),
            background_ready: ring.background_ready(),
            background_refused: ring.background_refused(),
            readable: ring.is_readable(),
            view_bytes: ring.view_bytes(),
        },
        readback: ReadbackResult {
            rings_releasing: t3dd_base::saturated_u32(device.rings_releasing()),
            refused_full: device.readback_refused_full(),
        },
        awaiting_residency: device.awaiting_residency(),
        groups,
    }
}

/// What `gpu.queue.list` answers of `device`.
pub(crate) fn queue_list_of(device: &GpuDevice) -> QueueListResult {
    QueueListResult {
        queues: device
            .queue_report()
            .iter()
            .map(|entry| {
                let (service, folded_into) = service_text(entry.service);
                QueueLine {
                    role: entry.role.as_str().to_owned(),
                    service: service.to_owned(),
                    folded_into: folded_into
                        .map_or_else(String::new, |into| into.as_str().to_owned()),
                    native: entry.native.0,
                    priority: entry.priority.as_str().to_owned(),
                    completed: entry.completed,
                    submitted: entry.submitted,
                    background_pending: entry.background_pending,
                }
            })
            .collect(),
    }
}

/// Fixed (format): what the commands say of a resource live, and of one retiring.
const STATE_LIVE: &str = "live";
const STATE_RETIRING: &str = "retiring";

/// `entry` as `gpu.resource.list` says it.
fn line_of(entry: &ResourceEntry) -> ResourceLine {
    ResourceLine {
        handle: resource_handle(entry.object)
            .map_or_else(String::new, |(sort, raw)| handle_text(sort, raw)),
        kind: entry.sort.as_str().to_owned(),
        memory: entry.kind.as_str().to_owned(),
        name: entry.name.text().to_owned(),
        bytes: entry.bytes,
        account: account_name(entry.account),
        state: if entry.retiring {
            STATE_RETIRING
        } else {
            STATE_LIVE
        }
        .to_owned(),
        held_by: entry.held_by,
        block: entry.block,
        taken_bytes: entry.taken_bytes,
    }
}

/// The page of the resources of `device` `args` asks, of `account` when it names one.
fn resource_page(
    device: &GpuDevice,
    args: &ResourceListArgs,
    account: Option<MemoryAccount>,
) -> ResourceListResult {
    let limit = match args.limit {
        0 => device.list_limit(),
        asked => asked,
    };
    let mut entries = Vec::new();
    let next = device.resource_list(args.kind, account, args.cursor, widen(limit), &mut entries);
    ResourceListResult {
        resources: entries.iter().map(line_of).collect(),
        next_cursor: next.unwrap_or(0),
    }
}

/// What `described` says of the shape a resource was made with.
fn description_of(described: Described) -> DescriptionResult {
    fn owned(names: impl Iterator<Item = &'static str>) -> Vec<String> {
        names.map(str::to_owned).collect()
    }
    match described {
        Described::Buffer(usage) => DescriptionResult {
            usage: owned(usage.words()),
            ..DescriptionResult::default()
        },
        Described::Texture(shape) => DescriptionResult {
            usage: owned(shape.usage.words()),
            format: Some(shape.format.as_str().to_owned()),
            width: Some(shape.width),
            height: Some(shape.height),
            mips: Some(shape.mips),
            layers: Some(shape.layers),
            samples: Some(shape.samples),
        },
    }
}

/// What `gpu.resource.get` answers of `object` on `device`; none when the device does not hold
/// it. The entry, the shape and the placement are read from one reading of its slot; the views
/// after it.
fn resource_entry_of(device: &GpuDevice, object: DeviceObject) -> Option<ResourceEntryResult> {
    let (entry, described, placement) = device.described(object)?;
    let mut views = Vec::new();
    device.views_of(object, &mut views);
    Some(ResourceEntryResult {
        entry: line_of(&entry),
        placement: placement.map(|placement| PlacementResult {
            heap: handle_text(ResourceSort::Heap, placement.heap.raw()),
            offset: placement.offset,
        }),
        views,
        description: described.map(description_of),
    })
}

impl MemoryGroup {
    /// The group as `gpu.memory.status` says it.
    fn said(&self) -> MemoryGroupResult {
        let (key, bytes) = match *self {
            Self::Kind(kind, bytes) => (kind.as_str().to_owned(), bytes),
            Self::Account(account, bytes) => (account_name(account), bytes),
            Self::Heap(heap, bytes) => (handle_text(ResourceSort::Heap, heap.raw()), bytes),
        };
        MemoryGroupResult { key, bytes }
    }
}

// The commands that read or act on the device of the module. They are refused while the module
// is off, and answer the block themselves while it waits blocked (`when_module_off =
// answers_blocked`): where the verdict of each adapter is read. They need a device
// (`requires(gpu)`).
#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::{
        MemoryStatusArgs, MemoryStatusResult, QueueListResult, ResourceEntryResult,
        ResourceGetArgs, ResourceListArgs, ResourceListResult, account_named, handle_named,
        memory_status_of, observe_device, on_device, queue_list_of, resource_entry_of,
        resource_page,
    };
    use crate::commands::refusal_without_state;
    use crate::commands::status::GpuState;
    use crate::memory::heap::TrimReport;

    /// The memory of the device: budget, use, pressure, blocks, resources, upload ring.
    ///
    /// The budget the system gives and what the process holds of it as the system says it
    /// (absent while it does not), what the engine took itself, the pressure, the blocks of the
    /// device's own heaps, the slots of buffers, textures and heaps held, the tables the card
    /// brought under the size asked, the upload ring, its slices refused and why it does not grow, in
    /// plain words (`upload.growth_advice`: the memory of the card is full), and the resources
    /// not ready to be named yet; with `by`, the bytes of the resources held grouped by kind of
    /// memory, by account or by heap. Read at the call, off the frame.
    #[command(
        name = "gpu.memory.status",
        when_module_off = answers_blocked,
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        example(args = "{}"),
        example(args = "{\"by\":\"account\"}"),
    )]
    pub(crate) fn gpu_memory_status(
        args: &MemoryStatusArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<MemoryStatusResult, CommandError> {
        observe_device(ctx, |device| Ok(memory_status_of(device, args.by)))
    }

    /// The logical queues: native or folded, priority, values reached and submitted.
    ///
    /// Each logical queue in the order of its rank: how it is served (`native`, `folded` into
    /// another, or `off`), the rank of the native queue under it, its priority, the value the
    /// GPU reached on it, and the highest value submitted on its native queue.
    #[command(
        name = "gpu.queue.list",
        when_module_off = answers_blocked,
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        example(args = "{}"),
    )]
    pub(crate) fn gpu_queue_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<QueueListResult, CommandError> {
        observe_device(ctx, |device| Ok(queue_list_of(device)))
    }

    /// The resources and heaps of the device, by pages: handle, kind, name, size, account, state.
    ///
    /// The buffers, then the textures, then the heaps, of one `kind` and of one `account` when
    /// given: each with its handle, its kind of memory, its name, its bytes, its account, its
    /// state (`live`, `retiring`) and the live objects that hold it. A page holds `limit`
    /// entries, `gpu.memory.list_limit` when 0; `next_cursor` starts the next page, 0 at the
    /// end. A page is not a snapshot: a resource made or given back between two entries, or
    /// between two pages, may be missing or appear; no entry is said twice in a page.
    #[command(
        name = "gpu.resource.list",
        when_module_off = answers_blocked,
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        example(args = "{}"),
        example(args = "{\"kind\":\"texture\",\"limit\":20}"),
    )]
    pub(crate) fn gpu_resource_list(
        args: &ResourceListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ResourceListResult, CommandError> {
        observe_device(ctx, |device| {
            let account = args.account.as_deref().map(account_named).transpose()?;
            Ok(resource_page(device, args, account))
        })
    }

    /// One resource or heap: its entry, placement, views and the shape it was made with.
    ///
    /// The entry `gpu.resource.list` gives; its heap and offset when it lives in one; the cases
    /// of the table of resources of the live views that name it; and the description given at
    /// its creation: the uses of a buffer; the format, the size, the levels, the layers, the
    /// samples and the uses of a texture.
    #[command(
        name = "gpu.resource.get",
        when_module_off = answers_blocked,
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        example(args = "{\"handle\":\"buffer:0v1\"}"),
    )]
    pub(crate) fn gpu_resource_get(
        args: &ResourceGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ResourceEntryResult, CommandError> {
        let handle = args.handle.as_str();
        let object = handle_named(handle).ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "the handle {handle} is not of the form <buffer|texture|heap>:<index>v<generation>; a view is read in the views of its resource",
                    handle = handle
                ),
            )
        })?;
        observe_device(ctx, |device| {
            resource_entry_of(device, object).ok_or_else(|| {
                CommandError::new(
                    t3dd_command::codes::NOT_FOUND,
                    t3dd_base::message!(
                        "the device holds no {handle}: never made, or given back",
                        handle = handle;
                        hint_command = GpuResourceListCommand::NAME
                    ),
                )
            })
        })
    }

    /// The pressure of the memory of the device changed.
    ///
    /// Classed at a service point of the module against `gpu.memory.warning_permille` and
    /// `gpu.memory.critical_permille`, once per change: the new pressure, the budget read, and
    /// what classed it — the memory in use as the system says it, or, while it does not, what
    /// the engine took itself; `gpu.memory.status` says the same at any time.
    ///
    /// Its words: `{pressure, budget_bytes, bytes, used_read, 0, 0}`, the pressure 0 normal, 1
    /// warning, 2 critical, `bytes` the memory in use as the system says it when `used_read` is
    /// 1, else what the engine took itself.
    #[event_topic(name = "gpu.memory.pressure_changed")]
    pub(crate) type PressureChanged;

    /// Empty blocks of the device's own heaps, or the bytes of its grown upload ring, were given
    /// back.
    ///
    /// Once per service point for the trim of a critical pressure, and once for all the trims
    /// of `gpu.memory.trim` since the service point before: the bytes given back (once every
    /// queue passed them), the blocks whose destruction was refused (those of the last trim of
    /// the command, which takes again every block refused before it), and whether the command
    /// asked it. For the command, the bytes given back also count those of the upload ring
    /// brought back to the size of its setting at this service point; that return sends the
    /// event even when no block was given back, and a return the realization refused counts
    /// nothing.
    ///
    /// Its words: `{given_back_bytes, refused_blocks, by_command, 0, 0, 0}`, `by_command` 0 for
    /// the trim of a critical pressure and 1 for the trims of `gpu.memory.trim`.
    #[event_topic(name = "gpu.memory.trimmed")]
    pub(crate) type Trimmed;

    /// An epoch of the device was held past its delay.
    ///
    /// A token kept out of its batch holds the releases back, and nothing is given back early.
    /// Said once per epoch, at the first service point that reads it held past
    /// `gpu.epoch.stall_ms` while a batch of an image is open, or past
    /// `gpu.epoch.background_stall_ms` while only background batches are: the epoch, the batches
    /// that hold it, how long, and the sort of the delay. A service point follows at most
    /// `gpu.epoch.stall_ms` after another while images pass, with or without a destruction
    /// waiting; `gpu.status` says the same under `epochs`.
    ///
    /// Its words: `{epoch, open_batches, open_background, held_ms, kind, 0}`, `kind` 0 for a
    /// delay of the batches of an image and 1 for a delay of background batches.
    #[event_topic(name = "gpu.epoch_stalled")]
    pub(crate) type EpochStalled;

    /// Give back now the empty blocks of the device's own heaps; answers what was given back.
    ///
    /// The trim is done by the command, at once: the bytes of the empty blocks whose
    /// destruction is taken (given back to the system once every queue passed them, at the
    /// next service point, which it asks), and the blocks whose destruction was refused (the
    /// queue of retirements full, or the realization): they stay open, and a later trim takes
    /// them again. The answer counts those blocks only. An upload ring grown past the size of
    /// its setting is asked back to it: the service point that brings it back says its bytes in
    /// its `gpu.memory.trimmed`; a return the realization refuses says nothing of them, stays
    /// asked, and is counted in `upload.switch_refused`. Its dry run says both parts apart,
    /// changing nothing; a refusal is known only at the call.
    #[command(
        name = "gpu.memory.trim",
        when_module_off = answers_blocked,
        effect = control,
        scope = global,
        requires(gpu),
        example(args = "{}"),
    )]
    pub(crate) fn gpu_memory_trim(
        _args: &NoArgs,
        result: &mut TrimReport,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result = ctx
            .with_module_state::<GpuState, _>(|state| {
                // The grown upload ring goes back to the size of its setting at the service
                // point: its bytes are said by the event of that point, once given back.
                let (report, grown) = on_device(state, |device| {
                    (
                        device.trim(false),
                        device.upload_ring().trimmable_bytes() != 0,
                    )
                })?;
                state.asked.ring_trim |= grown;
                // Deposited for the service point: the bytes added, the refusals replaced, each
                // trim taking again the blocks refused before it.
                let trims = &mut state.asked.trims;
                trims.given_back_bytes = trims
                    .given_back_bytes
                    .saturating_add(report.given_back_bytes);
                trims.given_back_blocks = trims
                    .given_back_blocks
                    .saturating_add(report.given_back_blocks);
                trims.refused_blocks = report.refused_blocks;
                if (report != TrimReport::default() || grown)
                    && let Some(requester) = &state.asked.requester
                {
                    requester.request();
                }
                Ok::<_, CommandError>(report)
            })
            .map_err(|missing| refusal_without_state(ctx.registry(), missing))??;
        Ok(Applied::Done)
    }

    /// What `gpu.memory.trim` would give back: the bytes and the number of the empty blocks,
    /// nothing changed; without a state of the module or without a device, the refusal of the
    /// call, never a promise.
    #[plan]
    fn gpu_memory_trim_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let (bytes, blocks, ring) = observe_device(ctx, |device| {
            let report = device.trim(true);
            Ok((
                report.given_back_bytes,
                report.given_back_blocks,
                device.upload_ring().trimmable_bytes(),
            ))
        })?;
        Ok(Plan {
            summary: format!(
                "{bytes} bytes in {blocks} empty blocks would be given back now, and {ring} bytes of the grown upload ring at the service point that brings it back to the size of its setting; a refusal is known only at the call"
            ),
            ..Plan::default()
        })
    }
}

pub(crate) use set::{
    EPOCH_STALLED, GpuQueueListCommand, GpuResourceListCommand, PRESSURE_CHANGED, SET, TRIMMED,
};
#[cfg(test)]
pub(crate) use set::{GpuMemoryStatusCommand, GpuMemoryTrimCommand, GpuResourceGetCommand};

/// The public names of the commands of the memory and the queues of the module `gpu`, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 5] = [
        "gpu.memory.status",
        "gpu.memory.trim",
        "gpu.queue.list",
        "gpu.resource.get",
        "gpu.resource.list",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::set::SET, &NAMES);
    }
}
