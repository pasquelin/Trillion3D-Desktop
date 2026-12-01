//! What the commands `gpu.memory.status`, `gpu.memory.trim`, `gpu.resource.list` and
//! `gpu.resource.get` read of a device: plain values, off the frame, written into what the
//! caller gives so that a reading allocates only what the caller grows. And the set of those
//! commands: each reaches the device through the weak reference the state of the module holds,
//! and lets it go before it answers.

use t3dd_alloc::MemoryAccount;
use t3dd_base::{ErrorMessage, MessageTemplate};
use t3dd_collections::NameId;
use t3dd_command::CommandError;

use crate::commands::status::{GpuState, NoDevice};
use crate::commands::{MODULE_NAME, refusal_with};
use crate::device::GpuDevice;
use crate::memory::budget::MemoryPressure;
use crate::memory::kinds::{DeviceObject, MemoryKind, Placement};
use crate::model::handles::{BufferId, HeapId, TextureId};
use crate::retire::{Backing, HeapInfo, Held, KeptResource, ObjectSlots, ResourceInfo};
use crate::settings::memory::CardLimited;

/// A resource held that passes the filter of its account: what an entry is built from.
enum Passing {
    /// A buffer or a texture, named by its object.
    Resource(Held<ResourceInfo>, DeviceObject),
    /// A heap.
    Heap(Held<HeapInfo>),
}

#[cfg(test)]
thread_local! {
    /// For the tests: the entries of resources this thread built.
    pub(crate) static ENTRIES_BUILT: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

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
    /// resource of another account is never built, its placement never read.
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
                let rank = u64::try_from(rank).unwrap_or(u64::MAX);
                return Some(rank << CURSOR_SORT_SHIFT | u64::from(at));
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
        let entry = self.entry_at(sort, handle.index(), None)?;
        (entry.object == object).then_some(entry)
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
    /// when given: nothing of it built, its placement never read.
    fn slot_from(
        &self,
        sort: ResourceSort,
        from: u32,
        account: Option<MemoryAccount>,
    ) -> Option<u32> {
        (from..self.slots_of(sort)).find(|&index| self.passing(sort, index, account).is_some())
    }

    /// What the slot `index` of `sort` holds, of `account` when given: one of another account
    /// is left before anything of it is read past its account.
    fn passing(
        &self,
        sort: ResourceSort,
        index: u32,
        account: Option<MemoryAccount>,
    ) -> Option<Passing> {
        let objects = &self.objects;
        let passes = |held: MemoryAccount| account.is_none_or(|account| account == held);
        match sort {
            ResourceSort::Buffer => objects
                .buffers
                .held_at(index)
                .map(Held::common)
                .filter(|held| passes(held.info.account))
                .map(|held| {
                    let object = DeviceObject::Buffer(BufferId::from_raw(held.handle));
                    Passing::Resource(held, object)
                }),
            ResourceSort::Texture => objects
                .textures
                .held_at(index)
                .map(Held::common)
                .filter(|held| passes(held.info.account))
                .map(|held| {
                    let object = DeviceObject::Texture(TextureId::from_raw(held.handle));
                    Passing::Resource(held, object)
                }),
            ResourceSort::Heap => objects
                .heaps
                .held_at(index)
                .filter(|held| passes(held.info.account))
                .map(Passing::Heap),
        }
    }

    /// The resource of `sort` held in the slot `index`, of `account` when given, built: one of
    /// another account is left before anything of it is built.
    fn entry_at(
        &self,
        sort: ResourceSort,
        index: u32,
        account: Option<MemoryAccount>,
    ) -> Option<ResourceEntry> {
        let entry = self
            .passing(sort, index, account)
            .map(|passing| match passing {
                Passing::Resource(held, object) => self.resource_entry(held, object, sort),
                Passing::Heap(held) => ResourceEntry {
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
                },
            });
        #[cfg(test)]
        if entry.is_some() {
            ENTRIES_BUILT.with(|built| built.set(built.get() + 1));
        }
        entry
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

impl MemoryGroup {
    /// Its key, in the order the groups are kept: the rank of the kind, the number of the
    /// account, the handle of the heap. The groups of one call are of one grouping, so the
    /// keys of two groupings are never compared.
    fn key(&self) -> u64 {
        match self {
            Self::Kind(kind, _) => u64::try_from(kind.rank()).unwrap_or(u64::MAX),
            Self::Account(account, _) => u64::from(account.raw()),
            Self::Heap(heap, _) => {
                let raw = heap.raw();
                u64::from(raw.index()) << u32::BITS | u64::from(raw.generation().get())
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

/// What a command of the device answers when the state of the module reaches no device: the
/// host opens none (`gpu.headless = none`), with the reason `gpu.status` says (`detail`); or
/// the device is closed, the module that owned it gone.
fn refusal_without_device(missing: NoDevice, state: &GpuState) -> CommandError {
    match missing {
        NoDevice::NotInThisHost => CommandError::new(
            t3dd_command::codes::UNSUPPORTED_IN_MODE,
            ErrorMessage::built(&NO_DEVICE_HERE, state.status.detail.clone(), Vec::new()),
        ),
        NoDevice::Closed => refusal_with(
            t3dd_command::codes::UNAVAILABLE,
            &DEVICE_CLOSED,
            &[&MODULE_NAME],
        ),
    }
}

/// Fixed (format): the command that says the state of the device.
const SAY_THE_STATUS: &str = "gpu.status";

/// A host that opens no device: the reason `gpu.status` says.
static NO_DEVICE_HERE: MessageTemplate =
    MessageTemplate::checked("{reason}", &["reason"], None, Some(SAY_THE_STATUS));

/// The device of the module closed.
static DEVICE_CLOSED: MessageTemplate = MessageTemplate::checked(
    "the device of the module {module} is closed",
    &["module"],
    None,
    Some(SAY_THE_STATUS),
);

/// Runs `read` on the device the state of the module reaches, from a command at node S2; the
/// device dropped before the answer, never kept. Without a state, or without a device, the
/// refusal of the call.
fn on_device<R>(state: &GpuState, read: impl FnOnce(&GpuDevice) -> R) -> Result<R, CommandError> {
    let device = state
        .device()
        .map_err(|missing| refusal_without_device(missing, state))?;
    Ok(read(&device))
}

// The commands that read or act on the device of the module. They refuse while the module is
// off (`when_module_off = refuse`, the default), and need a device (`requires(gpu)`).
#[t3dd_command::command_set(module = "gpu")]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::on_device;
    use crate::commands::refusal_without_state;
    use crate::commands::status::GpuState;
    use crate::memory::heap::TrimReport;

    /// The words of an event of the domain `gpu`, six, those not said 0: for
    /// `gpu.memory.pressure_changed`, `{pressure, budget_bytes, bytes, used_read, 0, 0}`, the
    /// pressure 0 normal, 1 warning, 2 critical, `bytes` the memory in use as the system says
    /// it when `used_read` is 1, else what the engine took itself; for `gpu.memory.trimmed`,
    /// `{given_back_bytes, refused_blocks, by_command, 0, 0, 0}`, `by_command` 0 for the trim of
    /// a critical pressure and 1 for the trims of `gpu.memory.trim`.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.event_words", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct GpuEventWords {
        /// The words.
        pub words: Vec<u64>,
    }

    /// The pressure of the memory of the device changed.
    ///
    /// Classed at a service point of the module against `gpu.memory.warning_permille` and
    /// `gpu.memory.critical_permille`, once per change: the new pressure, the budget read, and
    /// what classed it — the memory in use as the system says it, or, while it does not, what
    /// the engine took itself; `gpu.memory.status` says the same at any time.
    #[event_topic(name = "gpu.memory.pressure_changed")]
    pub(crate) type PressureChanged = GpuEventWords;

    /// Empty blocks of the device's own heaps were given back.
    ///
    /// Once per service point for the trim of a critical pressure, and once for every trim of
    /// `gpu.memory.trim` since the last one: the bytes given back (once every queue passed
    /// them), the blocks whose destruction was refused (those of the last trim of the command,
    /// which takes again every block refused before it), and whether the command asked it.
    #[event_topic(name = "gpu.memory.trimmed")]
    pub(crate) type Trimmed = GpuEventWords;

    /// Give back now the empty blocks of the device's own heaps; answers what was given back.
    ///
    /// The trim is done by the command, at once: the bytes of the empty blocks whose
    /// destruction is taken (given back to the system once every queue passed them, at the
    /// next service point, which it asks), and the blocks whose destruction was refused (the
    /// queue of retirements full, or the realization): they stay open, and a later trim takes
    /// them again. Its dry run says what would be given back, changing nothing; a refusal is
    /// known only at the call.
    #[command(
        name = "gpu.memory.trim",
        effect = control,
        scope = global,
        requires(gpu),
        example(args = "{}"),
    )]
    fn gpu_memory_trim(
        _args: &NoArgs,
        result: &mut TrimReport,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result = ctx
            .with_module_state::<GpuState, _>(|state| {
                let report = on_device(state, |device| device.trim(false))?;
                // Deposited for the service point: the bytes added, the refusals replaced, each
                // trim taking again the blocks refused before it.
                let trims = &mut state.asked.trims;
                trims.given_back_bytes = trims
                    .given_back_bytes
                    .saturating_add(report.given_back_bytes);
                trims.refused_blocks = report.refused_blocks;
                if report != TrimReport::default()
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
        let (bytes, blocks) = ctx
            .with_module_state::<GpuState, _>(|state| {
                on_device(state, |device| {
                    let bytes = device.trim(true).given_back_bytes;
                    let block = device.objects.blocks.block_bytes();
                    (bytes, bytes.checked_div(block).unwrap_or(0))
                })
            })
            .map_err(|missing| refusal_without_state(ctx.registry(), missing))??;
        Ok(Plan {
            summary: format!(
                "{bytes} bytes in {blocks} empty blocks would be given back; a refusal is known only at the call"
            ),
            ..Plan::default()
        })
    }
}

pub(crate) use set::{PRESSURE_CHANGED, SET, TRIMMED};
