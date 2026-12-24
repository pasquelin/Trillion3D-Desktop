//! The adapters, the device and its identity (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/002-gpu-architecture.md` §3.4 to §3.6; F1 to F3, F5 to
//! F7, F11, F13 of the audit: P1 to P5, P7 to P17, P28, P135; invariant 7 of §10).
//!
//! **The adapters** ([`adapters`]) are read off the image: their name, their identity, their
//! memory, their family, whether they take Metal 4, and their verdict against the floor
//! (DEC-241: the family Apple7 at least, and the systems that have residency sets, macOS 15,
//! iOS and iPadOS 18, tvOS 18, visionOS 2). A device below the floor, or on a system below its
//! version, is refused by name, never opened.
//!
//! **The opening** ([`open`]) makes the device's queues of the chosen path, one shared event
//! per queue, the residency set set on every queue, the table of the native objects, the epochs,
//! the table of resources, the readback slots, and the watcher of the queues. It gives three
//! owners: the [`BridgeDevice`], shared by every thread (`Send + Sync`); the
//! [`crate::residency::ServicePoint`], held by the thread of the service point; the
//! [`crate::event::Watcher`], held by the watch thread.
//!
//! **The identity.**
//! Every opening of a device, reopening included, takes a new [`DeviceId`] from one counter of
//! the process, never reused. Everything the boundary gives back carries it, and every call
//! that receives such a value compares it first: a value of device A given to device B is
//! refused (`gpu.wrong_device`), never acted on.
//!
//! A slot carries only the low 32 bits of the identity, its [`DeviceTag`]; for that tag to stay
//! unique, the boundary refuses to open a device past 2³² openings in one process (P3 of the
//! audit).

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use core::time::Duration;
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSPageSize;
use objc2_metal::{
    MTLAllocation, MTLArgumentBuffersTier, MTLCopyAllDevices, MTLDevice, MTLGPUFamily,
    MTLResidencySet,
};

use crate::BridgeError;
use crate::epoch::Epochs;
use crate::event::{QueueEvents, SystemClock, WatchHold, Watcher, done_by};
use crate::memory::{
    self, BindTable, BufferDesc, BufferObject, BufferUsage, HeapCreator, HeapDesc, MemoryKind,
    MemoryLimits, NativeObject, NewHeap, ReturnedHeap, SharedBuffer, TextureDesc, ViewDesc,
    ViewPart,
};
use crate::pool::{PoolHome, PoolSizes};
use crate::queue::{ApiPath, NativeQueue, QueueObject, QueueTimelines, TimelineValues};
use crate::readback::{
    OPENED_RING, READBACK_SLOT_ALIGNMENT, ReadOutcome, ReadRingId, ReadSlot, ReadbackSlots,
    SlotMemory,
};
use crate::residency::{ResidencyKeeper, ServiceHome, ServicePoint};
use crate::table::{NativeSlot, NativeTable};

/// Fixed (standard): the largest side of a 2D texture, in pixels, by family, from the newest down
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9; *Metal Feature Set Tables*, page 8, "Maximum 2D texture width and
/// height": Apple7 to Apple9, 16 384; Apple10 and Apple11, 32 768). No message of the device gives
/// it. The boundary takes the value of the highest family of the table the device supports; a
/// family `objc2-metal` 0.3.2 does not name (Apple11) is not asked, and the highest named one
/// gives a value that is always a safe minimum.
const APPLE_TEXTURE_2D_SIDE_BY_FAMILY: [(AppleFamily, u32); 4] = [
    (AppleFamily::Apple10, 32_768),
    (AppleFamily::Apple9, 16_384),
    (AppleFamily::Apple8, 16_384),
    (AppleFamily::Apple7, 16_384),
];

/// Fixed (standard): the lowest family of Apple GPU the engine opens (DEC-241, question 4 of
/// §13.4; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9).
const APPLE_FAMILY_FLOOR: AppleFamily = AppleFamily::Apple7;

/// The systems of Apple, as a [`SystemFloor`] names them; iPadOS is iOS to the compiler.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppleSystem {
    MacOs,
    Ios,
    TvOs,
    VisionOs,
}

/// The first versions of the systems of Apple that have something (the floor of the systems, the
/// messages of Metal 4), its numbers written once: the decision of production, and the table of
/// the tests.
struct SystemFloor {
    /// Whether the running system meets it: one call of `objc2::available!`, which takes only
    /// written numbers and compares the version of the running system with the entry of the system
    /// the crate is built for (a binary of iOS, wherever it runs, with the version of iOS its host
    /// carries); the version read once per process (`objc2` keeps it in an atomic word), then one
    /// atomic read per call. The crate has no comparison of versions of its own.
    meets: fn() -> bool,
    /// The first version of each system, as the decision reads it.
    #[cfg(test)]
    table: &'static [(AppleSystem, u16)],
}

/// Makes a [`SystemFloor`] of its numbers, the first version of each system, each written once.
macro_rules! apple_system_floor {
    ($($system:ident: $name:ident = $major:literal),+ $(,)?) => {
        SystemFloor {
            meets: {
                fn meets() -> bool {
                    objc2::available!($($name = $major),+)
                }
                meets
            },
            #[cfg(test)]
            table: &[$((AppleSystem::$system, $major)),+],
        }
    };
}

/// Fixed (standard): the first version of each system that has residency sets, the floor of the
/// systems (DEC-241, DEC-252, questions 5 and 10 of §13.4; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9; page
/// `MTLResidencySet`, read on 2026-11-27 and 2026-11-29): macOS 15, iOS and iPadOS 18, tvOS 18,
/// visionOS 2.
const APPLE_SYSTEM_FLOOR: SystemFloor =
    apple_system_floor!(MacOs: macos = 15, Ios: ios = 18, TvOs: tvos = 18, VisionOs: visionos = 2);

/// Whether the running system meets its floor (P2): off the image.
fn system_meets_floor() -> bool {
    (APPLE_SYSTEM_FLOOR.meets)()
}

/// Fixed (standard): the first version of each system that has the messages of Metal 4, the
/// family `Metal4` among them (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §10, the rule of the native messages; the
/// headers of the SDK give `newMTL4CommandQueue` and `MTLGPUFamilyMetal4` as
/// `API_AVAILABLE(macos(26.0), ios(26.0))`, read on 2026-11-30; tvOS and visionOS, which these
/// headers do not name, are taken at the same version, not verified): macOS 26, iOS and iPadOS
/// 26, tvOS 26, visionOS 26.
const APPLE_METAL4_SYSTEMS: SystemFloor = apple_system_floor!(
    MacOs: macos = 26,
    Ios: ios = 26,
    TvOs: tvos = 26,
    VisionOs: visionos = 26,
);

/// What the running system offers, read once per list of the adapters or opening, off the image:
/// its verdict against the floor (P2), and whether it has the messages of Metal 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ThisSystem {
    floor: FloorVerdict,
    metal4: bool,
}

/// Fixed (standard): the total of the threads of one group of a compute dispatch, by family, from
/// the newest down (*Metal Feature Set Tables*, page 7, "Maximum threads per threadgroup": 1024,
/// Apple4 to Apple11, read on 2026-12-05; a theoretical bound, the pipeline's own read with it).
const APPLE_GROUP_THREADS_BY_FAMILY: [(AppleFamily, u32); 1] = [(AppleFamily::Apple7, 1024)];

/// Fixed (standard): the buffers and textures the argument tables of the second tier reach, by
/// family, from the newest down (*Metal Feature Set Tables*, page 8, "Maximum number of textures
/// you can access, per stage, from an argument buffer": 1M, Apple6 to Apple11, and buffers
/// without a limit, read on 2026-12-05): the textures bound the table, which holds both; "1M" is
/// taken as one million, the lower of its two readings.
const APPLE_RESOURCE_SLOTS_BY_FAMILY: [(AppleFamily, u32); 1] = [(AppleFamily::Apple7, 1_000_000)];

/// The value of `table` for `family`: that of the newest family of the table at or below it; none
/// below the table.
fn by_family(table: &[(AppleFamily, u32)], family: AppleFamily) -> u32 {
    table
        .iter()
        .find(|(named, _)| *named <= family)
        .map_or(0, |(_, value)| *value)
}

/// The most threads of one group on `device` of `family`: the lower of the width it gives and the
/// total of its family; none below the floor.
fn group_threads(device: &ProtocolObject<dyn MTLDevice>, family: Option<AppleFamily>) -> u32 {
    let width = t3dd_base::saturated_u32(device.maxThreadsPerThreadgroup().width);
    family.map_or(0, |family| {
        width.min(by_family(&APPLE_GROUP_THREADS_BY_FAMILY, family))
    })
}

/// The largest side of a 2D texture on a device of `family` (P9).
fn texture_side_of(family: AppleFamily) -> u32 {
    by_family(&APPLE_TEXTURE_2D_SIDE_BY_FAMILY, family)
}

/// Fixed (standard): the families of Apple GPUs the floor takes, from the newest down (the
/// families Metal names, `MTLGPUFamily`).
const FAMILIES: [(MTLGPUFamily, AppleFamily); 4] = [
    (MTLGPUFamily::Apple10, AppleFamily::Apple10),
    (MTLGPUFamily::Apple9, AppleFamily::Apple9),
    (MTLGPUFamily::Apple8, AppleFamily::Apple8),
    (MTLGPUFamily::Apple7, AppleFamily::Apple7),
];

// The lowest family the table names is the floor: a family it finds is never below it.
const _: () = assert!(FAMILIES[FAMILIES.len() - 1].1 as u8 == APPLE_FAMILY_FLOOR as u8);

/// The family of an Apple GPU, the newest it supports, from the floor up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AppleFamily {
    /// Apple7, the floor (DEC-241).
    Apple7,
    /// Apple8.
    Apple8,
    /// Apple9.
    Apple9,
    /// Apple10.
    Apple10,
}

/// Fixed (format): what a system under its floor misses, as [`FloorVerdict::Below`] names it.
pub const MISSING_SYSTEM_VERSION: &str = "system.version";
/// Fixed (format): what an adapter without a family of the floor misses.
pub const MISSING_APPLE_FAMILY: &str = "gpu.family.apple7";
/// Fixed (format): what an adapter under the second tier of argument buffers misses.
pub const MISSING_ARGUMENT_BUFFERS: &str = "gpu.argument_buffers.tier2";

/// The verdict of an adapter against the floor: refused by name, never chosen silently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloorVerdict {
    /// It meets the floor.
    Meets,
    /// It is below: what it misses.
    Below {
        /// The name of what is missing.
        missing: &'static str,
    },
}

/// An adapter, as read off the image (F1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterInfo {
    /// Its identity in the system, stable across a session (`registryID`).
    pub registry_id: u64,
    /// Its name.
    pub name: String,
    /// Whether its memory is the processor's.
    pub unified_memory: bool,
    /// Whether it is the integrated adapter of a machine that has two.
    pub low_power: bool,
    /// Whether it can be removed.
    pub removable: bool,
    /// Whether it drives no display.
    pub headless: bool,
    /// The newest family of the floor it supports, if any.
    pub family: Option<AppleFamily>,
    /// Whether it takes Metal 4: the system has its messages, and the adapter its family.
    pub metal4: bool,
    /// The largest buffer it makes, in bytes.
    pub max_buffer_bytes: u64,
    /// The largest side of a 2D texture it makes, in texels, by its family (P9); none below the
    /// floor.
    pub max_texture_2d_side: u32,
    /// The most threads of one group of a compute dispatch: the lower of the width it gives
    /// (`maxThreadsPerThreadgroup`) and the total per group of its family. The total of a pipeline
    /// is read with the pipeline.
    pub max_group_threads: u32,
    /// The samplers the argument tables reach (`maxArgumentBufferSamplerCount`).
    pub sampler_slots: u32,
    /// The buffers and textures the argument tables of the second tier reach, by its family; none
    /// below the floor.
    pub resource_slots: u32,
    /// The memory it is recommended to keep resident, in bytes.
    pub recommended_working_set_bytes: u64,
    /// Its verdict against the floor.
    pub floor: FloorVerdict,
}

/// Lists the adapters of the system and reads their capabilities (F1, P135: the list is held
/// for the reading). Off the image: it allocates. What the system gives to be released later
/// (the names) goes in the call's own pool (P181).
pub fn adapters() -> Vec<AdapterInfo> {
    crate::autorelease::per_call(|| {
        let system = this_system();
        MTLCopyAllDevices()
            .iter()
            .map(|device| adapter_info(&device, system))
            .collect()
    })
}

/// What the running system offers (P2, and the messages of Metal 4): two calls of
/// `objc2::available!`, one atomic read each once the version is read.
fn this_system() -> ThisSystem {
    let floor = if system_meets_floor() {
        FloorVerdict::Meets
    } else {
        FloorVerdict::Below {
            missing: MISSING_SYSTEM_VERSION,
        }
    };
    ThisSystem {
        floor,
        metal4: (APPLE_METAL4_SYSTEMS.meets)(),
    }
}

/// An adapter, read on a system that offers `system`: it takes Metal 4 only on a system that has
/// its messages, and only then is its family `Metal4` asked.
fn adapter_info(device: &ProtocolObject<dyn MTLDevice>, system: ThisSystem) -> AdapterInfo {
    let family = FAMILIES
        .iter()
        .find(|(native, _)| device.supportsFamily(*native))
        .map(|(_, family)| *family);
    let floor = match family {
        None => FloorVerdict::Below {
            missing: MISSING_APPLE_FAMILY,
        },
        // Every family of the floor has the second tier (Apple6 and later): an adapter that says a
        // lower one is below the floor; a later tier holds the second.
        Some(_) if device.argumentBuffersSupport() < MTLArgumentBuffersTier::Tier2 => {
            FloorVerdict::Below {
                missing: MISSING_ARGUMENT_BUFFERS,
            }
        }
        Some(_) => system.floor,
    };
    let (low_power, removable, headless) = mac_facts(device);
    AdapterInfo {
        registry_id: device.registryID(),
        name: device.name().to_string(),
        unified_memory: device.hasUnifiedMemory(),
        low_power,
        removable,
        headless,
        family,
        metal4: system.metal4 && device.supportsFamily(MTLGPUFamily::Metal4),
        max_buffer_bytes: u64::try_from(device.maxBufferLength()).unwrap_or(u64::MAX),
        max_texture_2d_side: family.map_or(0, texture_side_of),
        max_group_threads: group_threads(device, family),
        sampler_slots: t3dd_base::saturated_u32(device.maxArgumentBufferSamplerCount()),
        resource_slots: family.map_or(0, |family| {
            by_family(&APPLE_RESOURCE_SLOTS_BY_FAMILY, family)
        }),
        recommended_working_set_bytes: device.recommendedMaxWorkingSetSize(),
        floor,
    }
}

/// Low power, removable, headless: three facts of the device read under macOS alone (§3.6), the
/// headers of the device of Metal marking them unavailable on iOS, and so on tvOS and visionOS.
#[cfg(target_os = "macos")]
fn mac_facts(device: &ProtocolObject<dyn MTLDevice>) -> (bool, bool, bool) {
    (
        device.isLowPower(),
        device.isRemovable(),
        device.isHeadless(),
    )
}

/// Fixed (standard): low power, removable, headless, without a reading, on the systems that do
/// not have the three messages (§3.6): they serve only the choice among several adapters, and
/// these systems give one, which drives their screen.
#[cfg(not(target_os = "macos"))]
const ONE_ADAPTER_FACTS: (bool, bool, bool) = (false, false, false);

/// The three facts of the device read under macOS alone (§3.6): none read here.
#[cfg(not(target_os = "macos"))]
fn mac_facts(_device: &ProtocolObject<dyn MTLDevice>) -> (bool, bool, bool) {
    ONE_ADAPTER_FACTS
}

/// What the opening of a device reserves: every size here is a setting of the engine, given by
/// its caller (`gpu.queue.*`, `gpu.objects.*`, `gpu.epoch.snapshots`, `gpu.table.resource_slots`,
/// `gpu.table.sampler_slots`, `gpu.bind.neutral_buffer_bytes`, `gpu.readback.max_rings`, the
/// readback slots of `t3dd_gpu`), with the two durations of its destruction (`gpu.device.close_wait_ms`,
/// `gpu.device.metal_close_step_us`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenOptions {
    /// The path of the API.
    pub api: ApiPath,
    /// The number of native queues.
    pub queues: NonZeroUsize,
    /// The largest numbers of buffers, textures, pipelines, acceleration structures and heaps
    /// (`gpu.objects.max_buffers`, `.max_textures`, `.max_pipelines`, `.max_accels`,
    /// `.max_heaps`): the table of the native objects holds their sum and the samplers. A view
    /// counts with its resource.
    pub max_buffers: usize,
    /// See `max_buffers`.
    pub max_textures: usize,
    /// See `max_buffers`: the pipelines of render and of compute, and the states of depth and
    /// stencil, which go with them.
    pub max_pipelines: usize,
    /// See `max_buffers`; the boundary makes no acceleration structure yet.
    pub max_accels: usize,
    /// See `max_buffers`.
    pub max_heaps: usize,
    /// How long the destruction of the device waits, once, for the GPU to reach every value
    /// submitted, then for the notifications in flight and, under Metal 4, the feedback of every
    /// commit (`gpu.device.close_wait_ms`, F3).
    pub close_wait: Duration,
    /// How long the destruction sleeps between two reads of the notifications in flight, or of the
    /// feedback of the commits, once the queues reached their values, within `close_wait`
    /// (`gpu.device.metal_close_step_us`, F3).
    /// Refused at zero (`gpu.invalid_description`): it would spin.
    pub close_step: Duration,
    /// The entries of the ring of snapshots of the epochs.
    pub snapshots: NonZeroUsize,
    /// The cases of the table of resources.
    pub table_cases: usize,
    /// The cases of the table of samplers, the largest number of samplers.
    pub sampler_cases: usize,
    /// The bytes of the neutral buffer, whose address the case of a view of a buffer holds once
    /// emptied (`gpu.bind.neutral_buffer_bytes`).
    pub neutral_buffer_bytes: u64,
    /// The readback slots of the ring of the opening.
    pub readback_slots: usize,
    /// The rings of readback slots the device holds at once, the ring of the opening included
    /// (`gpu.readback.max_rings`).
    pub max_rings: usize,
    /// The bytes of each readback slot.
    pub readback_slot_bytes: u64,
    /// The sizes of the reservoirs of command pools (`gpu.pools.spare`, `gpu.pools.background`,
    /// `gpu.pools.max_growth_factor`), for each family of queues, and the bound of the pools of a
    /// queue alive (`gpu.pools.max_per_queue`).
    pub pools: PoolSizes,
}

/// A device opened: its three owners.
#[derive(Debug)]
pub struct OpenedDevice {
    /// The device, shared by every thread.
    pub device: BridgeDevice,
    /// The service point, for the thread of the service point.
    pub service: ServicePoint,
    /// The watcher of the queues, for the watch thread.
    pub watcher: Watcher,
}

/// Opens the adapter `adapter` (F2): a step of the destruction of zero is refused first
/// (`gpu.invalid_description`); a system below its floor is refused before any call to Metal
/// (`gpu.adapter_below_floor`, P2); then refused if the adapter is not found (P1), below the floor,
/// or if the path asked is not taken by it (`gpu.path_blocked`); refused past 2³² openings (P3).
/// What the system gives to be released later (the error of a refused residency set among them)
/// goes in the call's own pool (P181).
pub fn open(adapter: u64, options: &OpenOptions) -> Result<OpenedDevice, BridgeError> {
    crate::autorelease::per_call(|| open_on_system(this_system(), adapter, options))
}

/// The body of [`open`], inside its pool, on a system that offers `system`.
fn open_on_system(
    system: ThisSystem,
    adapter: u64,
    options: &OpenOptions,
) -> Result<OpenedDevice, BridgeError> {
    if options.close_step.is_zero() {
        return Err(BridgeError::InvalidDescription);
    }
    // P2: the system below its floor is refused before Metal is asked anything.
    if system.floor != FloorVerdict::Meets {
        return Err(BridgeError::BelowFloor);
    }
    let device = MTLCopyAllDevices()
        .iter()
        .find(|device| device.registryID() == adapter)
        .ok_or(BridgeError::AdapterNotFound)?;
    let info = adapter_info(&device, system);
    // A family of the floor, which the verdict says Meets only with.
    if info.floor != FloorVerdict::Meets {
        return Err(BridgeError::BelowFloor);
    }
    if options.api == ApiPath::Metal4 && !info.metal4 {
        return Err(BridgeError::PathBlocked);
    }
    let id = DeviceId::new()?;
    let limits = MemoryLimits {
        max_buffer_bytes: info.max_buffer_bytes,
        max_texture_side: info.max_texture_2d_side,
    };
    let residency = ResidencyKeeper::new(&device)?;
    let queues = (0..options.queues.get())
        .map(|_| QueueObject::new(&device, options.api, &residency.0))
        .collect::<Result<Box<[_]>, _>>()?;
    let events = QueueEvents::new(&device, options.queues.get())?;
    let epochs = Epochs::new(id, options.queues.get(), options.snapshots)?;
    let counts = ObjectCounts::new(options);
    let capacity = counts.capacity()?;
    let table = Arc::new(NativeTable::new(Arc::clone(&epochs), capacity)?);
    let bind = BindTable::new(
        &device,
        options.table_cases,
        options.sampler_cases,
        options.neutral_buffer_bytes,
        &limits,
    )?;
    let (slot_step, readback_bytes) =
        readback_ring_bytes(options.readback_slots, options.readback_slot_bytes)?;
    let readback_buffer = memory::new_readback_buffer(&device, readback_bytes, &limits)?;
    for allocation in bind.allocations() {
        residency.0.addAllocation(allocation);
    }
    residency
        .0
        .addAllocation(ProtocolObject::from_ref(&*readback_buffer.0));
    residency.0.commit();
    let readback = ReadbackSlots::with_places(id, options.max_rings);
    readback.add_ring(
        OPENED_RING,
        options.readback_slots,
        SlotMemory {
            buffer: readback_buffer,
            slot_bytes: slot_step,
        },
        None,
    )?;
    let watcher = Watcher::new(id, &events);
    let watch = watcher.hold();
    // The way back of the heaps their placers let go (P182): a place for every heap the device
    // may have, reserved here.
    let (heap_home, heaps_back) = std::sync::mpsc::sync_channel(options.max_heaps);
    let service_home = ServiceHome::new(Arc::clone(&epochs));
    let pools = PoolHome::new(options.queues.get(), options.pools)?;
    // Under Metal 4, the array of each submission token, reserved once, at the bound of the pools
    // of its queue (§3.11); Metal 3 has none.
    let array_places = match options.api {
        ApiPath::Metal4 => options.pools.max_per_queue.get(),
        ApiPath::Metal3 => 0,
    };
    // The capabilities an artifact may need, read once (P119).
    let pipelines = crate::pipeline::PipelineHome::new(&device)?;
    let opened = OpenedDevice {
        device: BridgeDevice {
            id,
            native: device,
            api: options.api,
            epochs,
            table,
            timelines: {
                let timelines = QueueTimelines::new(options.queues.get(), array_places);
                // A return that raises the floor to the value the watcher awaits rings it.
                timelines.ring_with(&watcher.bell());
                timelines
            },
            queues,
            events,
            readback,
            bind,
            limits,
            counts,
            close_wait: options.close_wait,
            stop_origin: Instant::now(),
            stop_noted: AtomicU64::new(0),
            close_by: OnceLock::new(),
            close_step: options.close_step,
            watch,
            heap_home,
            service_home: Arc::clone(&service_home),
            pools,
            own_waits_kept: AtomicU64::new(0),
            // A function of the binding, safe: the page of the system, read once.
            heap_round: u64::try_from(NSPageSize()).unwrap_or(u64::MAX),
            access: crate::access::AccessHome::default(),
            counters: crate::counters::CounterHome::default(),
            pipelines,
        },
        service: ServicePoint::new(id, residency, heaps_back, options.max_heaps, service_home),
        watcher,
    };
    // The reservoirs of command pools at their starting sizes, their parts made (§3.10).
    opened.device.pools.fill(&opened.device)?;
    Ok(opened)
}

/// The step of readback slots of `slot_bytes` bytes, rounded up to `READBACK_SLOT_ALIGNMENT` so
/// that any format admitted copies into any slot (P53), and the bytes of a ring of `slots` of
/// them, whose slots stay below what a link of a chain names: refused otherwise
/// (`gpu.invalid_description`).
fn readback_ring_bytes(slots: usize, slot_bytes: u64) -> Result<(u64, u64), BridgeError> {
    let step = slot_bytes
        .checked_next_multiple_of(READBACK_SLOT_ALIGNMENT)
        .filter(|step| *step > 0)
        .ok_or(BridgeError::InvalidDescription)?;
    let bytes = u32::try_from(slots)
        .ok()
        .filter(|slots| *slots != u32::MAX)
        .and_then(|slots| u64::from(slots).checked_mul(step))
        .ok_or(BridgeError::InvalidDescription)?;
    Ok((step, bytes))
}

/// A device of Metal, shared by every thread (`Send + Sync`): every value it gives carries its
/// identity, and every call that receives one compares it first (invariant 7).
#[derive(Debug)]
pub struct BridgeDevice {
    id: DeviceId,
    native: Retained<ProtocolObject<dyn MTLDevice>>,
    api: ApiPath,
    epochs: Arc<Epochs>,
    /// Shared with its surfaces, which inscribe the textures of their layers in it and hold it
    /// weakly: it goes with the device.
    table: Arc<NativeTable<NativeObject>>,
    timelines: QueueTimelines,
    queues: Box<[QueueObject]>,
    events: QueueEvents,
    readback: Arc<ReadbackSlots>,
    bind: BindTable,
    limits: MemoryLimits,
    counts: ObjectCounts,
    close_wait: Duration,
    /// The origin of the instant of the stop noted: read at the opening.
    stop_origin: Instant,
    /// The instant of the stop (`note_stop`): the nanoseconds since `stop_origin`, plus one; 0
    /// for none. The first note wins.
    stop_noted: AtomicU64,
    /// The instant its destruction waits until at the latest (`close_by`), under `close_wait`. The
    /// first one given wins.
    close_by: OnceLock<Instant>,
    /// The sleep of its destruction between two reads of the notifications in flight.
    close_step: Duration,
    /// What it holds of its watcher, for its destruction.
    watch: WatchHold,
    /// The way back to the service point of the heaps their placers let go (P182).
    heap_home: SyncSender<ReturnedHeap>,
    /// The way back of what a service point let go holds (P183), and the core it shares with its
    /// surfaces (P194).
    service_home: Arc<ServiceHome>,
    /// The reservoirs of command pools (§3.10, F15).
    pools: Arc<PoolHome>,
    /// Waits towards a batch's own queue kept as an event wait, the batch not begun with a cut
    /// (§3.9).
    own_waits_kept: AtomicU64,
    /// The multiple Metal rounds the size of a heap up to: the page of the system.
    heap_round: u64,
    /// The check of the declared accesses: whether it is reserved, and its table of records
    /// (§3.9; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 3 (f) and 5 (d)).
    access: crate::access::AccessHome,
    /// The heap of the timestamps of the card, once reserved (§3.21, F16k).
    counters: crate::counters::CounterHome,
    /// What the making of pipelines keeps: the capabilities the device carries, read once here
    /// (P119), the state of a draw without a state of depth, and the compiler of Metal 4, made at the first pipeline (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3 (a)).
    pipelines: crate::pipeline::PipelineHome,
}

/// A kind of object counted against its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObjectKind {
    Buffer,
    Texture,
    Heap,
    /// A pipeline of render or of compute, or a state of depth and stencil, which goes with the
    /// pipelines (`gpu.objects.max_pipelines`; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3 (b)).
    Pipeline,
    /// A sampler, as many as its table has cases (`gpu.table.sampler_slots`).
    Sampler,
}

// Each kind at its rank, its place in the counts and the limits of `ObjectCounts`.
t3dd_base::define_choice_table!(pub(crate) ObjectKind { Buffer, Texture, Heap, Pipeline, Sampler });

/// The objects of each kind alive, against their limits (`gpu.objects.*`).
#[derive(Debug)]
pub(crate) struct ObjectCounts {
    alive: [AtomicUsize; KINDS_COUNTED],
    limits: [usize; KINDS_COUNTED],
    /// The limits of the kinds the boundary makes no object of yet, which the table holds room
    /// for.
    others: [usize; KINDS_ONLY_RESERVED],
}

/// Fixed (structure): the kinds the boundary counts: buffers, textures, heaps, pipelines,
/// samplers.
const KINDS_COUNTED: usize = ObjectKind::ALL.len();

/// Fixed (structure): the kinds the table holds room for, of which the boundary makes no object
/// yet (§14): acceleration structures.
const KINDS_ONLY_RESERVED: usize = 1;

impl ObjectCounts {
    fn new(options: &OpenOptions) -> Self {
        Self {
            alive: Default::default(),
            limits: [
                options.max_buffers,
                options.max_textures,
                options.max_heaps,
                options.max_pipelines,
                options.sampler_cases,
            ],
            others: [options.max_accels],
        }
    }

    /// The buffers and the textures the device may hold: the bound of the records of the check of
    /// the declared accesses (§3.9).
    pub(crate) fn resources(&self) -> usize {
        self.limits[ObjectKind::Buffer.rank()]
            .saturating_add(self.limits[ObjectKind::Texture.rank()])
    }

    /// The slots of the table: the sum of the limits.
    fn capacity(&self) -> Result<usize, BridgeError> {
        self.limits
            .iter()
            .chain(self.others.iter())
            .try_fold(0usize, |sum, limit| sum.checked_add(*limit))
            .ok_or(BridgeError::InvalidDescription)
    }

    /// Counts one more object of `kind`, refused at its limit (`gpu.table_full`). One
    /// compare-and-swap, off the image.
    pub(crate) fn take(&self, kind: ObjectKind) -> Result<(), BridgeError> {
        let index = kind.rank();
        self.alive[index]
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |alive| {
                (alive < self.limits[index]).then_some(alive + 1)
            })
            .map(|_| ())
            .map_err(|_| BridgeError::TableFull)
    }

    /// One object of `kind` less: given back, or never made.
    pub(crate) fn give(&self, kind: ObjectKind) {
        self.alive[kind.rank()].fetch_sub(1, Ordering::Relaxed);
    }
}

/// Objects kept until the end of the process because the GPU may still use them (F3):
/// `gpu.device.closed` says it.
static KEPT_AT_CLOSE: AtomicU64 = AtomicU64::new(0);

/// The native objects kept until the end of the process because the GPU may still use them: by
/// destructions of devices whose GPU had not reached every value submitted, or under Metal 4 whose
/// commits had not all given their feedback, within `close_wait` (F3, P4), with what their service
/// points held (P183) and what the parts of their pools kept, and by heaps let go once their way
/// back was kept or closed (P182).
pub fn kept_at_close() -> u64 {
    KEPT_AT_CLOSE.load(Ordering::Relaxed)
}

#[cfg(test)]
std::thread_local! {
    /// The objects counted kept on this thread, for the tests that need an exact count while
    /// other tests count theirs.
    static KEPT_ON_THIS_THREAD: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// Counts `kept` objects kept until the end of the process.
pub(crate) fn count_kept(kept: usize) {
    if kept > 0 {
        let kept = u64::try_from(kept).unwrap_or(u64::MAX);
        KEPT_AT_CLOSE.fetch_add(kept, Ordering::Relaxed);
        #[cfg(test)]
        KEPT_ON_THIS_THREAD.with(|counted| counted.set(counted.get().saturating_add(kept)));
    }
}

impl BridgeDevice {
    /// The identity of this opening.
    #[inline]
    pub fn id(&self) -> DeviceId {
        self.id
    }

    /// The path of the API it was opened on.
    pub fn api(&self) -> ApiPath {
        self.api
    }

    /// The native queue of index `index`, refused past the device's queues.
    pub fn queue(&self, index: usize) -> Result<NativeQueue, BridgeError> {
        self.timelines.queue(index)
    }

    /// The number of native queues.
    pub fn queue_count(&self) -> usize {
        self.timelines.count()
    }

    /// The value the GPU reached on `queue` (F19 `completed`), with Metal done with it: under
    /// Metal 4, the lower of its event and the floor of the returns of its commits, so that a
    /// value reached says its reserves free (P38; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6);
    /// under Metal 3, its event. One message to its event and one atomic read.
    #[inline]
    pub fn completed(&self, queue: NativeQueue) -> u64 {
        let (event, floor) = self.completed_parts(queue);
        event.min(floor)
    }

    /// The two parts of [`Self::completed`] on `queue`: the value of its event, and the floor of
    /// the returns of its commits (`u64::MAX` under Metal 3, which has none): what a watcher reads
    /// to tell a value the GPU reached from one Metal is done with.
    #[inline]
    pub fn completed_parts(&self, queue: NativeQueue) -> (u64, u64) {
        (
            self.events.completed(queue),
            self.timelines.floor(queue).unwrap_or(u64::MAX),
        )
    }

    /// Notes `value` as the value the watcher awaits at the return of a commit on `queue`, one
    /// its event reached and the floor of the returns not yet; `u64::MAX` once it saw it
    /// reached. The return that raises the floor to it rings the bell of the watcher. Written by
    /// the watcher alone, which reads the floor again after it (`SeqCst`), before it sleeps. One
    /// atomic write.
    #[inline]
    pub fn await_return(&self, queue: NativeQueue, value: u64) {
        self.timelines.await_return(queue, value);
    }

    /// The value the last submission on `queue` signals once done.
    #[inline]
    pub fn submitted(&self, queue: NativeQueue) -> u64 {
        self.timelines.submitted(queue)
    }

    /// The slots of the table of the native objects, and those whose generations are spent.
    pub fn object_slots(&self) -> (usize, u64) {
        (self.table.capacity(), self.table.exhausted())
    }

    /// The slot of this device a word of [`NativeSlot::packed`] names, if its rank is inside the
    /// table: its generation is checked where it is read.
    pub fn slot_of_packed(&self, packed: u64) -> Option<NativeSlot> {
        self.table.slot_of_packed(packed)
    }

    /// `K`: every object retired at this epoch or before is given back at the next release.
    pub fn reached_epoch(&self) -> u64 {
        self.epochs.reached()
    }

    pub(crate) fn native(&self) -> &ProtocolObject<dyn MTLDevice> {
        &self.native
    }

    pub(crate) fn epochs(&self) -> &Arc<Epochs> {
        &self.epochs
    }

    pub(crate) fn table(&self) -> &NativeTable<NativeObject> {
        &self.table
    }

    /// The table, held weakly by a surface, which inscribes the textures of its layer in it
    /// without the device (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 16 (b)): it goes with the
    /// device, never kept by a surface that outlives it (P194).
    pub(crate) fn weak_table(&self) -> std::sync::Weak<NativeTable<NativeObject>> {
        Arc::downgrade(&self.table)
    }

    pub(crate) fn timelines(&self) -> &QueueTimelines {
        &self.timelines
    }

    pub(crate) fn events(&self) -> &QueueEvents {
        &self.events
    }

    /// The times of the card.
    pub(crate) fn counters(&self) -> &crate::counters::CounterHome {
        &self.counters
    }

    pub(crate) fn readback_slots(&self) -> &Arc<ReadbackSlots> {
        &self.readback
    }

    pub(crate) fn bind_table(&self) -> &BindTable {
        &self.bind
    }

    /// The count of the waits towards a batch's own queue kept as an event wait.
    pub(crate) fn own_waits_kept(&self) -> &AtomicU64 {
        &self.own_waits_kept
    }

    /// Waits given to [`Self::submit`] towards the queue of the submission itself (a queue folded
    /// on another) kept as a wait of its event, slower than a cut, because the first batch did not
    /// begin with a cut (§3.9): the backend poses that cut; the count says when it does not.
    pub fn own_queue_waits_kept(&self) -> u64 {
        self.own_waits_kept.load(Ordering::Relaxed)
    }

    /// The reservoirs of command pools.
    pub(crate) fn pool_home(&self) -> &Arc<PoolHome> {
        &self.pools
    }

    /// What the device shares with its service point and its surfaces (P183, P194).
    pub(crate) fn service_home(&self) -> &Arc<ServiceHome> {
        &self.service_home
    }

    /// The one wait of the destruction: whether every queue reaches the last value submitted on
    /// it by `deadline`, each awaited on its event for what remains of the time (P80: bounded).
    /// No deadline (`close_wait` past what the clock counts): each awaited for the whole
    /// `close_wait`, as [`Watcher::wait`] sleeps for its whole timeout.
    fn wait_all_done(&self, deadline: Option<Instant>) -> bool {
        (0..self.timelines.count()).all(|index| {
            let queue = NativeQueue::from_index(index);
            let submitted = self.timelines.submitted(queue);
            if self.events.completed(queue) >= submitted {
                return true;
            }
            let left = deadline.map_or(self.close_wait, |deadline| {
                deadline.saturating_duration_since(Instant::now())
            });
            let milliseconds = u64::try_from(left.as_millis()).unwrap_or(u64::MAX);
            self.events.wait_for(queue, submitted, milliseconds)
        })
    }

    /// A wait of the destruction read again by steps, `wait` to the deadline it is given: by
    /// `deadline`; with no deadline (`close_wait` past what the clock counts), without an end, as
    /// [`Watcher::wait`] has none then: read once at each step, sleeping `close_step` between.
    fn close_steps_done(
        &self,
        deadline: Option<Instant>,
        mut wait: impl FnMut(Instant) -> bool,
    ) -> bool {
        let Some(deadline) = deadline else {
            // Each step reads the facts once, at a deadline of now, then sleeps `close_step`:
            // without an end.
            while !wait(Instant::now()) {
                std::thread::sleep(self.close_step);
            }
            return true;
        };
        wait(deadline)
    }

    /// Notes the instant of the stop of the device, read here on the monotonic clock (F3,
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1): its destruction counts `close_wait` from it,
    /// so that a stop holds at most `close_wait` from its cut, whatever comes between the cut and
    /// the destruction. Once: the first note wins, a note more changes nothing (a cut is final).
    /// From any thread, without a wait, an allocation or a lock: one read of the clock and one
    /// compare-exchange.
    pub fn note_stop(&self) {
        let since = u64::try_from(self.stop_origin.elapsed().as_nanos()).unwrap_or(u64::MAX - 1);
        // Relaxed: the destruction that reads the note has the device alone, after every holder
        // let it go; the note publishes nothing else.
        let _ = self.stop_noted.compare_exchange(
            0,
            since.saturating_add(1),
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
    }

    /// The destruction waits until `until` at the latest, and never longer than `close_wait` allows:
    /// the limit of a close that holds more than this device. Once: the first limit wins. From any
    /// thread, without an allocation.
    pub fn close_by(&self, until: Instant) {
        // Refused, a limit is already given: it stays.
        let _ = self.close_by.set(until);
    }

    /// Until when the destruction waits: `close_wait` from its start, or the limit given if it
    /// comes first; none past what the clock counts.
    fn close_deadline(&self) -> Option<Instant> {
        // By `checked_add`, as `Watcher::wait` computes its own: past what the clock counts, the
        // wait has no end, never a panic.
        let own = self.close_start().checked_add(self.close_wait);
        own.into_iter().chain(self.close_by.get().copied()).min()
    }

    /// The instant the destruction counts `close_wait` from: the stop noted, else now.
    fn close_start(&self) -> Instant {
        // Relaxed: read by the destruction, which has the device alone (`note_stop`).
        self.stop_noted
            .load(Ordering::Relaxed)
            .checked_sub(1)
            .and_then(|since| self.stop_origin.checked_add(Duration::from_nanos(since)))
            .unwrap_or_else(Instant::now)
    }

    /// The counts of the objects of each kind, against their limits.
    pub(crate) fn object_counts(&self) -> &ObjectCounts {
        &self.counts
    }

    /// The limits a creation is compared with (P9).
    pub(crate) fn memory_limits(&self) -> &MemoryLimits {
        &self.limits
    }

    /// What the device holds of the check of the declared accesses.
    pub(crate) fn access_home(&self) -> &crate::access::AccessHome {
        &self.access
    }

    /// What the making of pipelines keeps.
    pub(crate) fn pipeline_home(&self) -> &crate::pipeline::PipelineHome {
        &self.pipelines
    }

    /// Publishes a pipeline or a state `make` makes, counted against `gpu.objects.max_pipelines`
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3 (b)): an object of the table, given back in one step once retired,
    /// never in the residency set.
    pub(crate) fn publish_pipeline(
        &self,
        make: impl FnOnce() -> Result<NativeObject, BridgeError>,
    ) -> Result<NativeSlot, BridgeError> {
        // What Metal gives to be released later, in the making, goes in the pool of the call
        // (P181).
        crate::autorelease::per_call(|| self.publish(ObjectKind::Pipeline, None, |_| make()))
    }

    /// Publishes a sampler `make` makes and writes in its case, counted against the cases of its
    /// table: released in two steps, as a view, its case holding the neutral sampler first; never
    /// in the residency set.
    pub(crate) fn publish_sampler(
        &self,
        make: impl FnOnce() -> Result<NativeObject, BridgeError>,
    ) -> Result<NativeSlot, BridgeError> {
        self.counted(ObjectKind::Sampler, || {
            let reservation = self.table.reserve(None)?;
            Ok(reservation.publish(Arc::new(make()?), true, false))
        })
    }

    /// The largest side of a 2D texture on this device (P9, P53).
    #[inline]
    pub(crate) fn largest_texture_side(&self) -> u32 {
        self.limits.max_texture_side
    }

    pub(crate) fn queue_object(&self, queue: NativeQueue) -> Result<&QueueObject, BridgeError> {
        self.queues
            .get(queue.index())
            .ok_or(BridgeError::UnknownQueue)
    }

    /// Publishes the resource `make` makes in a slot reserved with `holds`. One of its own
    /// allocation is made resident at the next service point, and is released in two steps: out
    /// of the residency set, then given back once the set is committed without it.
    fn publish(
        &self,
        kind: ObjectKind,
        holds: Option<NativeSlot>,
        make: impl FnOnce(NativeSlot) -> Result<NativeObject, BridgeError>,
    ) -> Result<NativeSlot, BridgeError> {
        self.counted(kind, || {
            let reservation = self.table.reserve(holds)?;
            let object = make(reservation.slot())?;
            let resident = object.own_allocation().is_some();
            Ok(reservation.publish(Arc::new(object), resident, resident))
        })
    }

    /// Makes an object of `kind` counted against its limit: the count is given back if the
    /// making fails.
    fn counted<R>(
        &self,
        kind: ObjectKind,
        make: impl FnOnce() -> Result<R, BridgeError>,
    ) -> Result<R, BridgeError> {
        self.counts.take(kind)?;
        let made = make();
        if made.is_err() {
            self.counts.give(kind);
        }
        made
    }

    /// Creates a buffer of its own allocation (F6; P9, P12): its description compared with the
    /// device's limits first. Off the image: the `Arc` of the slot is allocated here.
    ///
    /// With the check of the declared accesses reserved, it takes a record first, refused when
    /// the table is full (`gpu.access_records_full`), before any native call.
    pub fn create_buffer(&self, desc: &BufferDesc) -> Result<NativeSlot, BridgeError> {
        self.publish(ObjectKind::Buffer, None, |slot| {
            let access = self.access.lease(slot)?;
            memory::new_buffer(&self.native, desc, &self.limits)
                .map(|made| NativeObject::Buffer(made.with_access(access)))
        })
    }

    /// Creates a 2D texture of its own allocation (F6; P9).
    pub fn create_texture(&self, desc: &TextureDesc) -> Result<NativeSlot, BridgeError> {
        self.publish(ObjectKind::Texture, None, |slot| {
            let access = self.access.lease(slot)?;
            memory::new_texture(&self.native, desc, &self.limits)
                .map(|made| NativeObject::Texture(made.with_access(access)))
        })
    }

    /// Creates a placement heap (F5; P7, P8). It is not resident yet: the service point makes it
    /// so and gives its [`HeapCreator`]. Its anchor takes a slot of the table, which holds no
    /// object, only the count of the resources placed in it.
    pub fn create_heap(&self, desc: &HeapDesc) -> Result<NewHeap, BridgeError> {
        self.counted(ObjectKind::Heap, || {
            let reservation = self.table.reserve(None)?;
            let heap = memory::new_heap(&self.native, desc)?;
            let anchor = reservation.publish(Arc::new(NativeObject::HeapAnchor), false, false);
            // A message of the binding, safe: the bytes Metal made, at least those asked.
            let made_bytes = u64::try_from(heap.allocation().allocatedSize()).unwrap_or(u64::MAX);
            Ok(NewHeap {
                heap,
                anchor,
                desc: *desc,
                made_bytes,
                home: self.heap_home.clone(),
            })
        })
    }

    /// Gives back a heap made and never made resident (F5; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
    /// 1), at once: no batch ever named it (nothing is placed in it without its [`HeapCreator`],
    /// which it never had) and the residency set never held it, so no epoch nor service point is
    /// awaited. Its anchor leaves the table in one step (its slot free for a creation to come), its
    /// count goes back, and the heap is let go. Refused, nothing changed, the heap given back with
    /// the refusal: a heap of another device (`gpu.wrong_device`). Off the image; no allocation.
    pub fn give_back_new_heap(&self, heap: NewHeap) -> Result<(), (BridgeError, NewHeap)> {
        if heap.anchor.device() != self.id.tag() {
            return Err((BridgeError::WrongDevice, heap));
        }
        if let Err(error) = self.table.give_never_named(heap.anchor) {
            return Err((error, heap));
        }
        self.counts.give(ObjectKind::Heap);
        drop(heap);
        Ok(())
    }

    /// The multiple Metal rounds the size of a heap up to, read once at the opening: the page of
    /// the system (`NSPageSize`; page `MTLHeapDescriptor.size`, "Metal may round a heap's size to
    /// a page boundary", read on 2026-12-05). A heap made says its own bytes
    /// ([`NewHeap::bytes`]).
    pub fn heap_round_bytes(&self) -> u64 {
        self.heap_round
    }

    /// Places a buffer at `offset` of the heap of `creator` (F6; P9, P10, P11): the heap is held
    /// by the buffer, and not given back while the buffer lives.
    pub fn place_buffer(
        &self,
        creator: &mut HeapCreator,
        desc: &BufferDesc,
        offset: u64,
    ) -> Result<NativeSlot, BridgeError> {
        let anchor = creator.anchor;
        self.publish(ObjectKind::Buffer, Some(anchor), |slot| {
            let access = self.access.lease(slot)?;
            memory::place_buffer(&self.native, creator, desc, offset, &self.limits)
                .map(|made| NativeObject::Buffer(made.with_access(access)))
        })
    }

    /// Places a 2D texture at `offset` of the heap of `creator`, as [`Self::place_buffer`].
    pub fn place_texture(
        &self,
        creator: &mut HeapCreator,
        desc: &TextureDesc,
        offset: u64,
    ) -> Result<NativeSlot, BridgeError> {
        let anchor = creator.anchor;
        self.publish(ObjectKind::Texture, Some(anchor), |slot| {
            let access = self.access.lease(slot)?;
            memory::place_texture(&self.native, creator, desc, offset, &self.limits)
                .map(|made| NativeObject::Texture(made.with_access(access)))
        })
    }

    /// Creates a view of a buffer or a texture and writes its case (F7; P13 to P17): the
    /// resource live and of this device, with the use; a view a shader writes refused on memory
    /// the processor sees (`gpu.view_not_allowed`); the case inside the table and free. The view
    /// holds its resource: the resource is not given back while the view lives. Released in two
    /// steps: its case holds the empty descriptor first.
    ///
    /// A buffer not yet resident (of its own allocation, before the service point after its
    /// creation; P180) is refused (`gpu.not_resident_yet`), nothing taken: the caller waits until
    /// [`Self::is_ready`] says the buffer is ready (after the next service point, which it does not
    /// have to ask for), then makes the view again. A texture not yet
    /// resident: the case is taken and holds the neutral texture, so that a shader that reads its
    /// index reads it, never a texture that is not resident; the service point
    /// that commits the residency set holding the resource writes it. The caller does nothing
    /// more.
    pub fn create_view(&self, desc: &ViewDesc) -> Result<NativeSlot, BridgeError> {
        self.make_view(desc, None)
    }

    /// Creates a view of the part `part` of a buffer and writes its case, as [`Self::create_view`]
    /// does: the case holds the address of the first byte of the part. Refused besides, nothing
    /// taken: a part empty, off [`crate::APPLE_BUFFER_VIEW_ALIGNMENT`] or past the end of its buffer
    /// (`gpu.out_of_bounds`), a texture (`gpu.usage_mismatch`). Off the image.
    pub fn create_view_of_part(
        &self,
        desc: &ViewDesc,
        part: ViewPart,
    ) -> Result<NativeSlot, BridgeError> {
        self.make_view(desc, Some(part))
    }

    /// Creates the view of `desc`, of the part `part` of its buffer or of the whole resource.
    fn make_view(
        &self,
        desc: &ViewDesc,
        part: Option<ViewPart>,
    ) -> Result<NativeSlot, BridgeError> {
        let reservation = self.table.reserve(Some(desc.resource))?;
        let resident = self.table.is_ready(desc.resource)?;
        let (view, case, value) = self.table.with_object(desc.resource.rank(), |resource| {
            let resource = resource.ok_or(BridgeError::NotLive)?;
            // A texture of a layer has no view (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 15 (i)):
            // refused before any count is taken.
            if matches!(resource, NativeObject::LayerTexture(_)) {
                return Err(BridgeError::UsageMismatch);
            }
            // A shader reads a buffer by its address up to its own length, which no neutral
            // buffer has: a view of a buffer waits for nothing, its buffer is ready first.
            if !resident && matches!(resource, NativeObject::Buffer(_)) {
                return Err(BridgeError::NotResidentYet);
            }
            // A view counts with its resource.
            self.counted(resource.kind(), || {
                memory::new_view(resource, desc, part, &self.bind)
            })
        })?;
        if resident {
            self.bind.resources.write(case, value)?;
        } else {
            // A view of a texture: its case holds the neutral texture until the service point
            // writes it (a view of a buffer emptied it last, maybe). On the stack before the
            // publication: the case is this creation's until the view's release, which cannot
            // come before it is published.
            self.bind.write_null(&view)?;
            self.bind
                .wait_for_residency(case, reservation.slot(), value);
        }
        Ok(reservation.publish(Arc::new(view), true, false))
    }

    /// Whether the object of `slot` may be named by a batch (F11 `is_ready`, P180): a resource of
    /// its own allocation is, from the service point after its creation; any other, at once.
    pub fn is_ready(&self, slot: NativeSlot) -> Result<bool, BridgeError> {
        self.table.is_ready(slot)
    }

    /// Retires the object of `slot`, from any thread (F11 `retire`, P28): refused, and nothing
    /// marked, for a slot of another device, stale, or already retiring, and, once its generation
    /// is checked, for a texture of the layer of a surface, which its surface alone retires
    /// (`gpu.usage_mismatch`; a mark of the word the retirement reads already). It is given back
    /// by the service point once no batch nor the GPU can still name it.
    pub fn retire(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        self.table.retire(slot)
    }

    /// The service point of the device, once the one before was let go (F11
    /// `take_service_point`, P183): it holds what that one held, and finishes the release of its
    /// heaps. `None` while a service point lives. One pop of a queue without a lock.
    pub fn take_service_point(&self) -> Option<ServicePoint> {
        self.service_home.take()
    }

    /// The readback slot of index `index` of the ring of the opening (F13): refused past the ring
    /// (`gpu.out_of_bounds`).
    pub fn readback_slot(&self, index: usize) -> Result<ReadSlot, BridgeError> {
        self.readback.slot(OPENED_RING, None, index)
    }

    /// Tries to read the readback slot `slot` (F13 `try_take`; P33, P34): never waits. The
    /// borrow borrows the device: it cannot outlive it (P5).
    pub fn try_take(&self, slot: ReadSlot) -> Result<ReadOutcome<'_>, BridgeError> {
        self.readback.try_take(slot, self)
    }

    /// Makes a ring of `slots` readback slots of `slot_bytes` bytes each (F13
    /// `create_readback_ring`), off the image: at a rank of its own among the rings
    /// (`gpu.readback.max_rings`, `gpu.table_full` when every one is taken), which names it in the
    /// links of the chains; its buffer is an object of the table, counted in
    /// `gpu.objects.max_buffers` (`gpu.table_full`), resident from the next service point (a copy
    /// into one of its slots before is refused, `gpu.not_resident_yet`). Both refusals come before
    /// any native call. Refused for no slot, or a size of zero (`gpu.invalid_description`). It
    /// allocates.
    pub fn create_readback_ring(
        &self,
        slots: usize,
        slot_bytes: u64,
    ) -> Result<ReadRingId, BridgeError> {
        if slots == 0 {
            return Err(BridgeError::InvalidDescription);
        }
        let (step, bytes) = readback_ring_bytes(slots, slot_bytes)?;
        let place = self.readback.take_place()?;
        let made = self.make_readback_ring(place, slots, step, bytes);
        if made.is_err() {
            self.readback.give_place(place);
        }
        made
    }

    /// The buffer of a ring at the rank `place`, published in the table, and the ring put there.
    fn make_readback_ring(
        &self,
        place: usize,
        slots: usize,
        step: u64,
        bytes: u64,
    ) -> Result<ReadRingId, BridgeError> {
        let rank = u32::try_from(place).map_err(|_| BridgeError::OutOfBounds)?;
        let mut held = None;
        let buffer = self.publish(ObjectKind::Buffer, None, |_| {
            let made = crate::autorelease::per_call(|| {
                memory::new_readback_buffer(&self.native, bytes, &self.limits)
            })?;
            held = Some(SharedBuffer(Retained::clone(&made.0)));
            Ok(NativeObject::Buffer(BufferObject {
                gpu_address: objc2_metal::MTLBuffer::gpuAddress(&*made.0),
                native: made,
                bytes,
                kind: MemoryKind::Readback,
                // No command names it: its slots are written by `read_back` alone.
                usage: BufferUsage::default(),
                placed: false,
                // The boundary's own: no access of it is ever declared.
                access: None,
            }))
        })?;
        let memory = SlotMemory {
            buffer: held.ok_or(BridgeError::NativeRefused)?,
            slot_bytes: step,
        };
        let generation = self.readback.add_ring(place, slots, memory, Some(buffer))?;
        Ok(ReadRingId {
            place: rank,
            generation,
            buffer,
        })
    }

    /// Lets the ring `ring` go (F13 `release_readback_ring`): its slots given up whose writer is
    /// done are freed first; then it is refused while a slot of it is `Writing`, `Written` or
    /// `Borrowed`, or given up with its writer not done (`gpu.readback_in_use`), nothing else
    /// changed; else no link will name it, its rank is free again, and its buffer is retired: the
    /// service point gives it back once its epoch is reached ([`crate::ServicePoint::release`] of
    /// [`ReadRingId::buffer_slot`]), so that no work of the GPU still writes it. A ring let go
    /// already, or that another call is letting go, is refused (`gpu.stale_handle`).
    pub fn release_readback_ring(&self, ring: ReadRingId) -> Result<(), BridgeError> {
        if ring.buffer.device() != self.id.tag() {
            return Err(BridgeError::WrongDevice);
        }
        self.readback
            .remove_ring(ring.place as usize, ring.generation, self)?;
        self.retire(ring.buffer)
    }

    /// The readback slot of index `index` of the ring `ring` (F13): refused, in this order, for a
    /// ring of another device (`gpu.wrong_device`), a ring let go or replaced (`gpu.stale_handle`),
    /// an index past the ring (`gpu.out_of_bounds`). One read of the place of the ring.
    pub fn readback_slot_in(
        &self,
        ring: ReadRingId,
        index: usize,
    ) -> Result<ReadSlot, BridgeError> {
        if ring.buffer.device() != self.id.tag() {
            return Err(BridgeError::WrongDevice);
        }
        self.readback
            .slot(ring.place as usize, Some(ring.generation), index)
    }

    /// Whether the readback slot `slot` is free: no batch writes it, no borrow reads it; a slot
    /// given up whose writer is done is freed first. A realization asks it before it marks a
    /// slot whose copy it skipped as never written: a slot an old writer still holds stays
    /// unmarked. Refused as [`Self::try_take`] refuses a slot.
    pub fn readback_slot_free(&self, slot: ReadSlot) -> Result<bool, BridgeError> {
        self.readback.is_free(slot, self)
    }

    /// Gives the readback slot `slot` up (F13 `abandon`, P35).
    pub fn abandon(&self, slot: ReadSlot) -> Result<(), BridgeError> {
        self.readback.abandon(slot)
    }
}

impl Drop for BridgeDevice {
    /// Destroys the device (F3, P4), in this order: (1) the watcher arms nothing more; (2) one
    /// wait, at most `close_wait` from the stop noted ([`Self::note_stop`]), else from its own
    /// start, that every queue reaches the last value submitted on it, that
    /// every notification armed ran its block (the values armed pass none submitted), and, under
    /// Metal 4, that Metal gave the feedback of every commit (the value reached does not say Metal
    /// is done giving the memory of a command buffer back to its allocator), the last two read
    /// again every `close_step`, sleeping between, never woken;
    /// (3) reached: everything is given back, the parts of the batches of the pools it holds, and
    /// those its guard of the parts awaiting their return holds, included, the listener and the
    /// blocks a dead watcher gave back after the rest of what this body touches. Not reached (a
    /// GPU, or Metal, that does not finish): what the GPU or Metal may still read or write, the
    /// listener and the blocks included, is kept until the end of the process, and counted
    /// ([`kept_at_close`]), the parts of its pools as they die, never as parts let go in flight (a
    /// close is no fault). The loss of the device, after which nothing would be awaited, is not
    /// read yet (F4, §14). A deadline already past at its start (another holder kept the device
    /// longer than the stop) reads each wait once, without sleeping.
    ///
    /// No surface is awaited (P194): a live surface holds what it uses of the core of the device
    /// (its layer holds the native device, the queues it set the residency set of its images on,
    /// and the core it shares with the device), and its end, after this one, waits for nothing:
    /// the wait reached, the residency set of its images leaves the queues at once; else it is
    /// kept until the end of the process and counted. No submission can follow: every one borrows
    /// the device.
    fn drop(&mut self) {
        self.watch.stop_arming();
        // What parts keep from now is counted at close, never as a fault.
        self.pools.close();
        #[cfg(test)]
        self.pools.wait_begins();
        let deadline = self.close_deadline();
        let done = self.wait_all_done(deadline)
            && self.close_steps_done(deadline, |deadline| {
                self.watch
                    .notifications_done_by(deadline, self.close_step, &mut SystemClock)
            })
            && self.close_steps_done(deadline, |deadline| {
                done_by(deadline, self.close_step, &mut SystemClock, || {
                    self.timelines.all_feedback_came()
                })
            });
        // What a service point let go held: given back, or kept and counted (P183).
        let mut kept = self.service_home.close(done);
        // The parts let go in play that awaited their return: given back if free, else kept and
        // counted.
        kept += self.pools.empty_guard_at_close();
        if done {
            self.watch.release_returned(false);
            count_kept(kept);
            return;
        }
        kept += self.table.keep_all(NativeObject::holds_native);
        kept += self.pipelines.keep();
        kept += self.readback.keep_memory();
        kept += self.counters.keep();
        kept += self.bind.keep();
        kept += self.events.keep();
        for queue in self.queues.iter() {
            kept += queue.keep();
        }
        kept += self.watch.release_returned(true);
        count_kept(kept);
    }
}

impl TimelineValues for BridgeDevice {
    fn submitted(&self, queue: NativeQueue) -> u64 {
        Self::submitted(self, queue)
    }

    fn completed(&self, queue: NativeQueue) -> u64 {
        Self::completed(self, queue)
    }
}

/// Fixed (format): the identity the first device of the process takes; with [`LAST_DEVICE_ID`],
/// the identities are exactly the 2³² values a tag can hold.
const FIRST_DEVICE_ID: u64 = 0;

/// Fixed (format): the highest identity a device may take, the largest value of a tag: past it,
/// two devices would share a tag.
const LAST_DEVICE_ID: u64 = u32::MAX as u64;

/// The next identity to give. Its only use is uniqueness: every change is one read-modify-write
/// of this one atomic, and the modifications of one atomic are totally ordered whatever the
/// ordering asked, so `Relaxed` is enough.
static NEXT_DEVICE_ID: AtomicU64 = AtomicU64::new(FIRST_DEVICE_ID);

/// The identity of one opening of a device, unique in the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceId(u64);

/// The low 32 bits of a [`DeviceId`], carried by every slot of the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct DeviceTag(u32);

impl DeviceId {
    /// A new identity, never given before in this process; refused once the process opened as
    /// many devices as a tag can tell apart (`gpu.device_opens_exhausted`).
    pub(crate) fn new() -> Result<Self, BridgeError> {
        NEXT_DEVICE_ID
            .try_update(Ordering::Relaxed, Ordering::Relaxed, identity_after)
            .map(Self)
            .map_err(|_| BridgeError::DeviceOpensExhausted)
    }

    /// The identity as a number, for reports.
    pub fn value(self) -> u64 {
        self.0
    }

    /// The tag of the identity: its low 32 bits, unique while no identity passes
    /// [`LAST_DEVICE_ID`].
    #[inline]
    pub(crate) fn tag(self) -> DeviceTag {
        // The identities stop at `LAST_DEVICE_ID`, `u32::MAX`: the cast keeps every bit.
        DeviceTag(self.0 as u32)
    }
}

/// The identity that follows `given`, or `None` once `given` is the last one.
fn identity_after(given: u64) -> Option<u64> {
    (given <= LAST_DEVICE_ID).then_some(given + 1)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::common::{
        FAULT_DELAY, NO_ADAPTER_AT_THE_FLOOR, allocations, floor_adapter, options, paths,
    };
    use crate::cut::{Cut, PassKinds};
    use crate::encode::{
        BufferCopy, BufferFill, BufferToTexture, CommandPool, NativeBatch, ReadSource, SpentBatch,
        TextureCopy, TextureToBuffer,
    };
    use crate::epoch::{BatchKind, KeptVerifyError};
    use crate::memory::{BufferUsage, MemoryKind, TextureFormat, TextureUsage};
    use crate::queue::NativeWait;
    use crate::readback::ReadOutcome;
    use crate::table::{NotYet, ReleaseRefusal};
    use crate::test_support::{Must, metal4_adapter, wait_until};
    use crate::upload::RegionOutcome;
    use core::time::Duration;
    use objc2_metal::MTLSharedEvent;

    const SIDE: u32 = 4;

    /// The adapter of the machine that meets the floor, and whether it takes Metal 4. On a
    /// machine without one (a virtual machine, a Mac below the floor), `None`, said by the test:
    /// a test of a device is then skipped, never failed.
    fn adapter() -> Option<AdapterInfo> {
        let found = floor_adapter();
        if found.is_none() {
            eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
        }
        found
    }

    /// A device of the path `api`, on a machine whose adapter meets the floor ([`paths`] is
    /// empty otherwise).
    pub(crate) fn open_on(api: ApiPath) -> OpenedDevice {
        open(adapter().must().registry_id, &options(api)).must()
    }

    /// A device of the Metal 3 path, or `None` on a machine without an adapter at the floor.
    fn metal3() -> Option<OpenedDevice> {
        adapter().map(|adapter| open(adapter.registry_id, &options(ApiPath::Metal3)).must())
    }

    /// The objects `let_go` counts kept, on this thread: exact while other tests count theirs.
    fn kept_by(let_go: impl FnOnce()) -> u64 {
        let before = KEPT_ON_THIS_THREAD.with(core::cell::Cell::get);
        let_go();
        KEPT_ON_THIS_THREAD.with(core::cell::Cell::get) - before
    }

    /// What a test's submission of one batch gives: the value it signals, and the batch's parts.
    pub(crate) struct Sent {
        pub(crate) value: u64,
        pub(crate) spent: SpentBatch,
    }

    /// Submits one batch with `waits`, for the tests that need no list.
    pub(crate) fn send(device: &BridgeDevice, batch: NativeBatch, waits: &[NativeWait]) -> Sent {
        send_declared(device, batch, waits, &crate::access::SubmitEntry::NONE)
    }

    /// Submits one batch with `waits` and what it `declared`, for the tests that need no list.
    pub(crate) fn send_declared(
        device: &BridgeDevice,
        batch: NativeBatch,
        waits: &[NativeWait],
        declared: &crate::access::SubmitEntry<'_>,
    ) -> Sent {
        let mut batches = vec![batch];
        let mut spent = Vec::with_capacity(1);
        let value = device
            .submit_declared(&mut batches, waits, declared, &mut spent)
            .must();
        Sent {
            value,
            spent: spent.pop().must(),
        }
    }

    /// Waits until `object` is gone: Metal lets go of a command buffer once it has seen it
    /// complete, a little after its event. The delay only bounds the failure.
    fn assert_gone<T: objc2::Message>(object: &objc2::rc::Weak<T>, api: ApiPath) {
        let start = std::time::Instant::now();
        while object.load().is_some() {
            assert!(start.elapsed() < FAULT_DELAY, "{api:?}: an object is held");
            std::thread::yield_now();
        }
    }

    /// Waits until `queue` reached `value`, by the watcher, then, under Metal 4, until Metal gave
    /// the feedback of every commit up to it, yielding the core: the parts of those commits are
    /// then free to reopen. The delay only bounds a fault.
    pub(crate) fn wait_done(opened: &OpenedDevice, queue: NativeQueue, value: u64) {
        opened.watcher.bind_to_this_thread().must();
        let mut waited = Duration::ZERO;
        // The event first: under Metal 4, `completed` waits for the feedback too, which the
        // notification of the event does not wake; the feedback is awaited below.
        while opened.device.completed_parts(queue).0 < value {
            opened.watcher.arm(queue, value).must();
            let step = Duration::from_millis(100);
            opened.watcher.wait(step).must();
            opened.watcher.take_woken(queue);
            waited += step;
            assert!(waited < FAULT_DELAY, "the GPU never reached {value}");
        }
        // The feedback, then the floor of the returns it raises a moment after: what a reading of
        // the device (`completed`, a readback slot) compares.
        let start = std::time::Instant::now();
        while !opened.device.timelines().feedback_up_to(queue, value)
            || opened.device.completed(queue) < value
        {
            assert!(start.elapsed() < FAULT_DELAY, "no feedback up to {value}");
            std::thread::yield_now();
        }
        // Never a call of a block more than its settings; as many once the last value came.
        let (sets, calls) = opened.device.timelines().feedback_counts(queue);
        assert!(
            calls <= sets,
            "{calls} calls of the feedback blocks for {sets} settings"
        );
        if value == opened.device.submitted(queue) {
            assert_eq!(calls, sets, "the feedback of every commit up to {value}");
        }
    }

    /// Service points until the epochs closed every batch and the GPU reached them.
    pub(crate) fn settle(opened: &mut OpenedDevice) {
        for _ in 0..4 {
            opened.service.service(&opened.device).must();
        }
    }

    /// Releases a resource of its own allocation, retired and its epoch reached: out of the
    /// residency set at the first try, given back at the try after the next service point.
    fn release_fully(opened: &mut OpenedDevice, slot: NativeSlot) {
        assert_eq!(
            opened.service.release(&opened.device, slot),
            Err(ReleaseRefusal::NotYet(NotYet::StepPoint))
        );
        opened.service.service(&opened.device).must();
        opened.service.release(&opened.device, slot).must();
    }

    /// Retires each of `slots`, then gives each back once the epochs are reached.
    fn give_back(opened: &mut OpenedDevice, slots: &[NativeSlot]) {
        for &slot in slots {
            opened.device.retire(slot).must();
        }
        settle(opened);
        for &slot in slots {
            release_fully(opened, slot);
        }
    }

    /// The reading of the whole of a texture of the tests, `SIDE` pixels square, its rows packed.
    pub(crate) fn whole_read(texture: NativeSlot) -> ReadSource {
        ReadSource::Texture {
            texture,
            origin: [0, 0],
            extent: [SIDE, SIDE],
            bytes_per_row: u64::from(SIDE) * TextureFormat::Rgba8Unorm.texel_bytes(),
        }
    }

    /// A square texture of `SIDE` pixels.
    fn texture_desc(usage: TextureUsage, kind: MemoryKind) -> TextureDesc {
        TextureDesc {
            width: SIDE,
            height: SIDE,
            format: TextureFormat::Rgba8Unorm,
            usage,
            kind,
        }
    }

    fn target(device: &BridgeDevice, usage: TextureUsage) -> NativeSlot {
        device
            .create_texture(&texture_desc(usage, MemoryKind::Device))
            .must()
    }

    /// A device on `api` and a target drawn into then read back, its creation serviced.
    fn read_back_target(api: ApiPath) -> (OpenedDevice, NativeSlot) {
        let mut opened = open_on(api);
        let texture = target(
            &opened.device,
            TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
        );
        opened.service.service(&opened.device).must();
        (opened, texture)
    }

    /// The bytes of the buffers of the tests, and of their copies.
    const BUFFER_BYTES: u64 = 256;

    /// A buffer of `BUFFER_BYTES`, no upload ring.
    fn buffer_desc(kind: MemoryKind, usage: BufferUsage) -> BufferDesc {
        BufferDesc {
            bytes: BUFFER_BYTES,
            kind,
            usage,
            upload_ring: false,
        }
    }

    fn buffer(device: &BridgeDevice, kind: MemoryKind, usage: BufferUsage) -> NativeSlot {
        device.create_buffer(&buffer_desc(kind, usage)).must()
    }

    /// A copy of `BUFFER_BYTES` from the start of `source` to the start of `destination`.
    fn whole_copy(source: NativeSlot, destination: NativeSlot) -> BufferCopy {
        BufferCopy {
            source,
            source_offset: 0,
            destination,
            destination_offset: 0,
            bytes: BUFFER_BYTES,
        }
    }

    /// The first queue of `device`, a pool on it, and an image batch opened from that pool.
    fn image_batch(device: &BridgeDevice) -> (NativeQueue, CommandPool, NativeBatch) {
        let queue = device.queue(0).must();
        let mut pool = device.create_pool(queue).must();
        let batch = device.open_batch(&mut pool, BatchKind::Image).must();
        (queue, pool, batch)
    }

    /// After a service point that makes `from` and `into` resident, a batch of the first queue,
    /// held on the GPU, that copies `from` whole into `into`, submitted: its queue, its pool, the
    /// event that holds it, and what the submission gave.
    fn held_copy(
        opened: &mut OpenedDevice,
        from: NativeSlot,
        into: NativeSlot,
    ) -> (
        NativeQueue,
        CommandPool,
        Retained<ProtocolObject<dyn MTLSharedEvent>>,
        Sent,
    ) {
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        let (queue, pool, mut batch) = image_batch(device);
        let held = batch.hold_on_gpu(device);
        batch.copy_buffer(device, &whole_copy(from, into)).must();
        let sent = send(device, batch, &[]);
        (queue, pool, held, sent)
    }

    /// A device on `api`, a target of `usage`, and two buffers a whole copy goes from and into,
    /// their creations serviced.
    fn target_and_copy_pair(
        api: ApiPath,
        usage: TextureUsage,
    ) -> (OpenedDevice, NativeSlot, NativeSlot, NativeSlot) {
        let mut opened = open_on(api);
        let device = &opened.device;
        let x = target(device, usage);
        let y = buffer(device, MemoryKind::Device, BufferUsage::COPY_SOURCE);
        let z = buffer(device, MemoryKind::Device, BufferUsage::COPY_DESTINATION);
        opened.service.service(&opened.device).must();
        (opened, x, y, z)
    }

    /// The heap of the tests.
    const TEST_HEAP: HeapDesc = HeapDesc {
        bytes: 1 << 20,
        kind: MemoryKind::Device,
    };

    /// `apple_system_below_its_floor_is_refused_by_name` (P2): the floor the decision reads is the
    /// floor decided (DEC-241, DEC-252; these numbers are its oracle, which the program does not
    /// read): macOS 15, iOS 18, tvOS 18, visionOS 2; the machine of the test meets it; a system
    /// below it is refused by `gpu.adapter_below_floor`.
    #[test]
    fn apple_system_below_its_floor_is_refused_by_name() {
        assert_eq!(
            APPLE_SYSTEM_FLOOR.table,
            [
                (AppleSystem::MacOs, 15),
                (AppleSystem::Ios, 18),
                (AppleSystem::TvOs, 18),
                (AppleSystem::VisionOs, 2),
            ]
        );
        assert!(system_meets_floor());
        assert_eq!(this_system().floor, FloorVerdict::Meets);
        assert_eq!(
            BridgeError::BelowFloor.code(),
            t3dd_gpu_words::codes::ADAPTER_BELOW_FLOOR.as_str()
        );
    }

    /// `metal4_is_taken_only_on_a_system_that_has_it` (§10, the rule of the native messages): the
    /// first systems of Metal 4 are those its headers give (these numbers are their oracle): macOS,
    /// iOS, tvOS and visionOS 26; on a system without its messages, an adapter does not take
    /// Metal 4, even one whose family says it does, and the path is refused
    /// (`gpu.path_blocked`).
    #[test]
    fn metal4_is_taken_only_on_a_system_that_has_it() {
        assert_eq!(
            APPLE_METAL4_SYSTEMS.table,
            [
                (AppleSystem::MacOs, 26),
                (AppleSystem::Ios, 26),
                (AppleSystem::TvOs, 26),
                (AppleSystem::VisionOs, 26),
            ]
        );
        let Some(adapter) = adapter() else {
            return;
        };
        let without = ThisSystem {
            floor: FloorVerdict::Meets,
            metal4: false,
        };
        let read = crate::autorelease::per_call(|| {
            MTLCopyAllDevices()
                .iter()
                .find(|device| device.registryID() == adapter.registry_id)
                .map(|device| adapter_info(&device, without))
        });
        assert!(!read.must().metal4, "Metal 4 taken on a system without it");
        assert_eq!(
            open_on_system(without, adapter.registry_id, &options(ApiPath::Metal4))
                .map(|_| ())
                .err(),
            Some(BridgeError::PathBlocked)
        );
    }

    /// A system below its floor is refused before any call to Metal (P2): with an adapter that
    /// does not exist, a refusal after the list of the adapters would be
    /// `gpu.adapter_not_found`; it is `gpu.adapter_below_floor`.
    #[test]
    fn system_below_its_floor_is_refused_before_metal() {
        let below = ThisSystem {
            floor: FloorVerdict::Below {
                missing: MISSING_SYSTEM_VERSION,
            },
            metal4: true,
        };
        assert_eq!(
            open_on_system(below, u64::MAX, &options(ApiPath::Metal3))
                .map(|_| ())
                .err(),
            Some(BridgeError::BelowFloor)
        );
    }

    /// The largest side of a 2D texture is the value of the highest family of the table the
    /// device supports (§9).
    #[test]
    fn the_texture_side_is_the_highest_family_s() {
        assert_eq!(texture_side_of(AppleFamily::Apple7), 16_384);
        assert_eq!(texture_side_of(AppleFamily::Apple9), 16_384);
        assert_eq!(texture_side_of(AppleFamily::Apple10), 32_768);
    }

    /// A depth format is taken only as a render target that no shader writes, so on memory
    /// private to the GPU (P9): any other description is refused before any native call.
    #[test]
    fn depth_texture_is_only_a_target() {
        let limits = MemoryLimits {
            max_buffer_bytes: BUFFER_BYTES,
            max_texture_side: SIDE,
        };
        let depth = |usage, kind| TextureDesc {
            format: TextureFormat::Depth32Float,
            ..texture_desc(usage, kind)
        };
        let target = TextureUsage::RENDER_TARGET;
        for (usage, kind) in [
            (TextureUsage::SHADER_READ, MemoryKind::Device),
            (target.with(TextureUsage::SHADER_WRITE), MemoryKind::Device),
            (target, MemoryKind::Upload),
        ] {
            assert_eq!(
                memory::check_texture(&depth(usage, kind), &limits),
                Err(BridgeError::InvalidDescription),
                "{usage:?} {kind:?}"
            );
        }
        let read_target = target.with(TextureUsage::SHADER_READ);
        assert_eq!(
            memory::check_texture(&depth(read_target, MemoryKind::Device), &limits),
            Ok(())
        );
    }

    /// A transient texture, a use of the layer the boundary shares and does not make yet (memory
    /// of tiles), is refused before any native call, never made as a texture of its own memory.
    #[test]
    fn transient_texture_is_refused() {
        let limits = MemoryLimits {
            max_buffer_bytes: BUFFER_BYTES,
            max_texture_side: SIDE,
        };
        let transient = TextureUsage::RENDER_TARGET.with(TextureUsage::TRANSIENT);
        assert_eq!(
            memory::check_texture(&texture_desc(transient, MemoryKind::Device), &limits),
            Err(BridgeError::InvalidDescription)
        );
        assert_eq!(
            memory::check_texture(
                &texture_desc(TextureUsage::RENDER_TARGET, MemoryKind::Device),
                &limits
            ),
            Ok(())
        );
    }

    #[test]
    fn identities_are_never_given_twice() {
        let first = DeviceId::new();
        let second = DeviceId::new();
        assert!(matches!((first, second), (Ok(a), Ok(b)) if a != b && a.tag() != b.tag()));
    }

    #[test]
    fn openings_stop_before_two_devices_share_a_tag() {
        assert_eq!(identity_after(LAST_DEVICE_ID - 1), Some(LAST_DEVICE_ID));
        // The last identity is given, then nothing more.
        assert_eq!(identity_after(LAST_DEVICE_ID), Some(LAST_DEVICE_ID + 1));
        assert_eq!(identity_after(LAST_DEVICE_ID + 1), None);
    }

    /// The owners move as the design says: the device is shared by every thread; the service
    /// point, the watcher, a pool and a batch move between threads, one owner at a time.
    #[test]
    fn the_owners_move_between_threads_as_they_should() {
        fn shared<T: Send + Sync>() {}
        fn moved<T: Send>() {}
        shared::<BridgeDevice>();
        moved::<ServicePoint>();
        moved::<Watcher>();
        moved::<crate::encode::CommandPool>();
        moved::<crate::encode::NativeBatch>();
        moved::<crate::encode::SpentBatch>();
    }

    /// `the_adapter_says_its_limits` (F1; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8): the adapter
    /// at the floor says each limit the backend fills `GpuLimits` with, none of them zero nor the
    /// largest number its field holds; the largest side is the one its creations are checked
    /// against. Fault seen failing: a field left at `u32::MAX`.
    #[test]
    fn the_adapter_says_its_limits() {
        let Some(adapter) = adapter() else {
            return;
        };
        for (limit, value) in [
            ("max_texture_2d_side", adapter.max_texture_2d_side),
            ("max_group_threads", adapter.max_group_threads),
            ("sampler_slots", adapter.sampler_slots),
            ("resource_slots", adapter.resource_slots),
        ] {
            assert!(value > 0 && value < u32::MAX, "{limit}: {value}");
        }
        let opened = open_on(ApiPath::Metal3);
        assert_eq!(
            opened.device.largest_texture_side(),
            adapter.max_texture_2d_side
        );
    }

    /// The adapter of the machine is read and meets the floor; on a machine without one, the
    /// test says so (`skipped: …`), and so does every test of a device.
    #[test]
    fn the_adapter_of_the_machine_is_read_and_meets_the_floor() {
        let Some(adapter) = adapter() else {
            return;
        };
        assert!(
            adapter
                .family
                .is_some_and(|family| family >= AppleFamily::Apple7)
        );
        assert!(adapter.max_buffer_bytes > 0);
        assert_eq!(
            open(u64::MAX, &options(ApiPath::Metal3)).map(|_| ()).err(),
            Some(BridgeError::AdapterNotFound)
        );
    }

    /// A pass clears a target; a second batch, waiting for the first on another queue, copies it
    /// into a readback slot; the slot is lent once the GPU is done, with the cleared bytes. On
    /// each path of the machine.
    #[test]
    fn a_cleared_target_reads_back_on_every_path() {
        for (_, api) in paths() {
            let mut opened = open_on(api);
            let device = &opened.device;
            let texture = target(
                device,
                TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
            );
            let first = device.queue(0).must();
            let second = device.queue(1).must();
            let mut pool_a = device.create_pool(first).must();
            let mut pool_b = device.create_pool(second).must();
            let mut batch = device.open_batch(&mut pool_a, BatchKind::Image).must();
            // Not resident before the service point that commits the residency set.
            assert_eq!(
                batch.clear(device, texture, [1.0, 0.0, 0.0, 1.0]),
                Err(BridgeError::NotResidentYet)
            );
            drop(batch);
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            let mut batch = device.open_batch(&mut pool_a, BatchKind::Image).must();
            batch.clear(device, texture, [1.0, 0.0, 0.0, 1.0]).must();
            let cleared = send(device, batch, &[]);
            let wait = NativeWait {
                queue: first,
                value: cleared.value,
            };
            let slot = device.readback_slot(0).must();
            let mut batch = device.open_batch(&mut pool_b, BatchKind::Image).must();
            batch.read_back(device, whole_read(texture), slot).must();
            // `readback_writer_blocks_borrow`: marked by a batch not yet submitted.
            assert!(matches!(device.try_take(slot), Ok(ReadOutcome::NotYet)));
            let read = send(device, batch, &[wait]);
            wait_done(&opened, second, read.value);
            let device = &opened.device;
            let ReadOutcome::Ready(borrow) = device.try_take(slot).must() else {
                panic!("the slot is written and its writer done");
            };
            // The borrow gives the bytes copied, the packed rows of the texture, not the whole
            // slot.
            let texels = SIDE as usize * SIDE as usize;
            assert_eq!(borrow.bytes().len(), texels * 4);
            assert!(
                borrow
                    .bytes()
                    .chunks(4)
                    .all(|texel| texel == [255, 0, 0, 255])
            );
            drop(borrow);
            // The first queue too, by its own value: under Metal 4, its value counts as reached
            // once the return of its commit came, which the second queue's end does not order;
            // the epochs then reach the texture's retirement within the service points below.
            wait_done(&opened, first, cleared.value);
            pool_a.recycle(cleared.spent).must();
            pool_b.recycle(read.spent).must();
            give_back(&mut opened, &[texture]);
        }
    }

    /// `readback_ring_is_created_and_released_after_its_cases` (F13): a ring
    /// made after the opening is named once resident; a copy into one of its slots is read back;
    /// the ring is not let go while a slot is written or borrowed, then is, and its buffer goes
    /// back through the epochs as any buffer; a slot of it, and the ring, are refused after,
    /// even once a new ring takes its place. On each path.
    #[test]
    fn readback_ring_is_created_and_released_after_its_cases() {
        for (_, api) in paths() {
            let mut opened = open_on(api);
            let device = &opened.device;
            assert_eq!(
                device.create_readback_ring(0, 256).err(),
                Some(BridgeError::InvalidDescription)
            );
            // The source resident first: the copy waits only for the ring.
            let source = buffer(device, MemoryKind::Device, BufferUsage::COPY_SOURCE);
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            let ring = device.create_readback_ring(2, 256).must();
            let slot = device.readback_slot_in(ring, 0).must();
            let from = ReadSource::Buffer {
                buffer: source,
                offset: 0,
                bytes: 256,
            };
            let (queue, mut pool, mut batch) = image_batch(device);
            assert_eq!(
                batch.read_back(device, from, slot),
                Err(BridgeError::NotResidentYet),
                "{api:?}"
            );
            drop(batch);
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            let mut batch = device.open_batch(&mut pool, BatchKind::Image).must();
            batch.read_back(device, from, slot).must();
            let sent = send(device, batch, &[]);
            assert_eq!(
                device.release_readback_ring(ring),
                Err(BridgeError::ReadbackInUse),
                "{api:?}: a slot written"
            );
            wait_done(&opened, queue, sent.value);
            let device = &opened.device;
            let ReadOutcome::Ready(borrow) = device.try_take(slot).must() else {
                panic!("{api:?}: the slot is written and its writer done");
            };
            assert_eq!(borrow.bytes().len(), 256);
            assert_eq!(
                device.release_readback_ring(ring),
                Err(BridgeError::ReadbackInUse),
                "{api:?}: a slot borrowed"
            );
            drop(borrow);
            device.release_readback_ring(ring).must();
            assert_eq!(
                device.release_readback_ring(ring),
                Err(BridgeError::StaleHandle)
            );
            assert_eq!(
                device.try_take(slot).err(),
                Some(BridgeError::ReadbackUnavailable)
            );
            pool.recycle(sent.spent).must();
            settle(&mut opened);
            release_fully(&mut opened, ring.buffer_slot());
            let device = &opened.device;
            let again = device.create_readback_ring(2, 256).must();
            assert_eq!(
                device.readback_slot_in(ring, 0).err(),
                Some(BridgeError::StaleHandle)
            );
            assert_eq!(
                device.try_take(slot).err(),
                Some(BridgeError::ReadbackUnavailable),
                "{api:?}: a slot of the ring let go never names the new one"
            );
            device.readback_slot_in(again, 1).must();
        }
    }

    /// A copy of a whole buffer of the tests into `slot`, submitted on the first queue of a pool
    /// of `pool`; the parts of the batch and the value it signals.
    fn copy_into(
        opened: &OpenedDevice,
        pool: &mut CommandPool,
        source: NativeSlot,
        slot: ReadSlot,
    ) -> Sent {
        let device = &opened.device;
        let mut batch = device.open_batch(pool, BatchKind::Image).must();
        let from = ReadSource::Buffer {
            buffer: source,
            offset: 0,
            bytes: BUFFER_BYTES,
        };
        batch.read_back(device, from, slot).must();
        send(device, batch, &[])
    }

    /// `ring_ranks_do_not_follow_the_object_table` (§3.13): a ring takes a rank of its own among
    /// `gpu.readback.max_rings`, whatever the rank of its buffer in the table; every rank taken,
    /// the next ring is refused (`gpu.table_full`) before any buffer is made; a rank given back
    /// is taken again, a generation higher.
    #[test]
    fn ring_ranks_do_not_follow_the_object_table() {
        let Some(adapter) = adapter() else {
            return;
        };
        let two_rings = OpenOptions {
            max_rings: 2,
            ..options(ApiPath::Metal3)
        };
        let mut opened = open(adapter.registry_id, &two_rings).must();
        let device = &opened.device;
        let objects =
            [MemoryKind::Device; 4].map(|kind| buffer(device, kind, BufferUsage::COPY_SOURCE));
        let ring = device.create_readback_ring(2, BUFFER_BYTES).must();
        assert_eq!(ring.place, 1);
        assert!(ring.buffer_slot().rank() >= objects.len());
        let alive = device.counts.alive[ObjectKind::Buffer.rank()].load(Ordering::Relaxed);
        assert_eq!(
            device.create_readback_ring(2, BUFFER_BYTES).err(),
            Some(BridgeError::TableFull)
        );
        assert_eq!(
            device.counts.alive[ObjectKind::Buffer.rank()].load(Ordering::Relaxed),
            alive,
            "no buffer made for a ring refused"
        );
        device.release_readback_ring(ring).must();
        let again = device.create_readback_ring(2, BUFFER_BYTES).must();
        assert_eq!((again.place, again.generation), (1, ring.generation + 1));
        settle(&mut opened);
    }

    /// `service_point_reads_one_word_without_dropped_slots` (§3.13): with no readback slot given
    /// up, a service point looks through no ring; with one given up, through its ring alone, which
    /// it frees once its writer is done; then through none again.
    #[test]
    fn service_point_reads_one_word_without_dropped_slots() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let source = buffer(&opened.device, MemoryKind::Device, BufferUsage::COPY_SOURCE);
        let ring = opened.device.create_readback_ring(2, BUFFER_BYTES).must();
        settle(&mut opened);
        let visits = || opened.device.readback_slots().visits();
        assert_eq!(visits(), 0, "nothing given up: no ring looked through");
        let queue = opened.device.queue(0).must();
        let mut pool = opened.device.create_pool(queue).must();
        let slot = opened.device.readback_slot_in(ring, 1).must();
        let sent = copy_into(&opened, &mut pool, source, slot);
        opened.device.abandon(slot).must();
        wait_done(&opened, queue, sent.value);
        opened.service.service(&opened.device).must();
        assert_eq!(visits(), 1, "the ring of the slot given up alone");
        assert!(matches!(
            opened.device.try_take(slot),
            Err(BridgeError::ReadbackNotRequested)
        ));
        opened.service.service(&opened.device).must();
        assert_eq!(visits(), 1, "nothing given up any more");
        pool.recycle(sent.spent).must();
    }

    /// `ring_with_a_finished_dropped_slot_is_released` (§3.13): a ring whose slot was given up
    /// and whose writer is done is let go without waiting for a service point; let go twice, the
    /// second is refused (`gpu.stale_handle`).
    #[test]
    fn ring_with_a_finished_dropped_slot_is_released() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let source = buffer(&opened.device, MemoryKind::Device, BufferUsage::COPY_SOURCE);
        let ring = opened.device.create_readback_ring(2, BUFFER_BYTES).must();
        settle(&mut opened);
        let queue = opened.device.queue(0).must();
        let mut pool = opened.device.create_pool(queue).must();
        let slot = opened.device.readback_slot_in(ring, 0).must();
        let sent = copy_into(&opened, &mut pool, source, slot);
        opened.device.abandon(slot).must();
        wait_done(&opened, queue, sent.value);
        opened.device.release_readback_ring(ring).must();
        assert_eq!(
            opened.device.release_readback_ring(ring),
            Err(BridgeError::StaleHandle)
        );
        pool.recycle(sent.spent).must();
    }

    /// `readback_slot_of_another_device_is_refused` (§3.13, invariant 7): a ring of one device is
    /// refused by another, though a ring of that device has the same rank and generation.
    #[test]
    fn readback_slot_of_another_device_is_refused() {
        let (Some(a), Some(b)) = (metal3(), metal3()) else {
            return;
        };
        let ring = a.device.create_readback_ring(2, BUFFER_BYTES).must();
        let same = b.device.create_readback_ring(2, BUFFER_BYTES).must();
        assert_eq!((same.place, same.generation), (ring.place, ring.generation));
        assert_eq!(
            b.device.readback_slot_in(ring, 0).err(),
            Some(BridgeError::WrongDevice)
        );
        assert_eq!(
            b.device.release_readback_ring(ring),
            Err(BridgeError::WrongDevice)
        );
    }

    /// `folded_queue_wait_becomes_a_cut` (§3.9): a batch that begins with a cut
    /// and waits for its own queue (a queue folded on another) waits for no event, and reads what
    /// the batch before it wrote; the same batch without the cut keeps its wait, counted. On each
    /// path.
    #[test]
    fn folded_queue_wait_becomes_a_cut() {
        for (_, api) in paths() {
            let (opened, texture) = read_back_target(api);
            let device = &opened.device;
            let (queue, mut pool, mut batch) = image_batch(device);
            let slot = device.readback_slot(0).must();
            batch.clear(device, texture, [0.0, 0.0, 1.0, 1.0]).must();
            let cleared = send(device, batch, &[]);
            let own = [NativeWait {
                queue,
                value: cleared.value,
            }];
            pool.recycle(cleared.spent).must();
            let mut other = device.create_pool(queue).must();
            let kept = device.own_queue_waits_kept();
            let mut batch = device.open_batch(&mut other, BatchKind::Image).must();
            batch
                .cut(
                    device,
                    &Cut {
                        before: PassKinds::RENDER,
                        after: PassKinds::COPY,
                    },
                )
                .must();
            batch.read_back(device, whole_read(texture), slot).must();
            let read = send(device, batch, &own);
            assert_eq!(
                device.own_queue_waits_kept(),
                kept,
                "{api:?}: the wait dropped"
            );
            assert_read(&opened, queue, read.value, slot, [0, 0, 255, 255], api);
            other.recycle(read.spent).must();
            // Without the cut, the wait stays, counted.
            let mut batch = device.open_batch(&mut other, BatchKind::Image).must();
            batch.clear(device, texture, [0.0, 0.0, 1.0, 1.0]).must();
            let waited = send(device, batch, &own);
            assert_eq!(
                device.own_queue_waits_kept(),
                kept + 1,
                "{api:?}: the wait kept"
            );
            wait_done(&opened, queue, waited.value);
            other.recycle(waited.spent).must();
        }
    }

    /// `empty_batch_with_a_head_cut_keeps_its_wait` (§3.9): a cut given before the first pass but
    /// never written drops no wait towards the batch's own
    /// queue: a batch without a pass, and a batch whose first pass is of other work than the cut
    /// holds back, keep it, counted (§3.9). On each path.
    #[test]
    fn empty_batch_with_a_head_cut_keeps_its_wait() {
        for (_, api) in paths() {
            let mut opened = open_on(api);
            let device = &opened.device;
            let texture = target(device, TextureUsage::RENDER_TARGET);
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            let queue = device.queue(0).must();
            let mut pool = device.create_pool(queue).must();
            let mut other = device.create_pool(queue).must();
            let first = send(
                device,
                device.open_batch(&mut pool, BatchKind::Image).must(),
                &[],
            );
            let own = [NativeWait {
                queue,
                value: first.value,
            }];
            let to_copy = Cut {
                before: PassKinds::RENDER,
                after: PassKinds::COPY,
            };
            let kept = device.own_queue_waits_kept();
            let mut batch = device.open_batch(&mut other, BatchKind::Image).must();
            batch.cut(device, &to_copy).must();
            let empty = send(device, batch, &own);
            assert_eq!(device.own_queue_waits_kept(), kept + 1, "{api:?}: no pass");
            wait_done(&opened, queue, empty.value);
            other.recycle(empty.spent).must();
            let device = &opened.device;
            let mut batch = device.open_batch(&mut other, BatchKind::Image).must();
            batch.cut(device, &to_copy).must();
            batch.clear(device, texture, [1.0, 1.0, 1.0, 1.0]).must();
            let cleared = send(device, batch, &own);
            assert_eq!(
                device.own_queue_waits_kept(),
                kept + 2,
                "{api:?}: a first pass of other work"
            );
            wait_done(&opened, queue, cleared.value);
            other.recycle(cleared.spent).must();
            pool.recycle(first.spent).must();
            give_back(&mut opened, &[texture]);
        }
    }

    /// `metal3_command_buffers_retain_what_they_name` (§3.11): under Metal 3, the
    /// command buffer of a batch and the one of the waits of its submission hold what they name
    /// until they complete. Under Metal 4, "skipped", by its name: its command buffers retain
    /// nothing, by the API.
    #[test]
    fn metal3_command_buffers_retain_what_they_name() {
        let Some(mut opened) = metal3() else {
            return;
        };
        if metal4_adapter().is_some() {
            eprintln!("skipped: Metal4: its command buffers retain nothing, by the API");
        }
        let device = &opened.device;
        let (first, second) = (device.queue(0).must(), device.queue(1).must());
        let mut pool_a = device.create_pool(first).must();
        let mut pool_b = device.create_pool(second).must();
        let earlier = send(
            device,
            device.open_batch(&mut pool_b, BatchKind::Image).must(),
            &[],
        );
        let wait = NativeWait {
            queue: second,
            value: earlier.value,
        };
        let waiting = send(
            device,
            device.open_batch(&mut pool_a, BatchKind::Image).must(),
            &[wait],
        );
        assert_eq!(waiting.spent.metal3_retains(), Some((true, Some(true))));
        wait_done(&opened, first, waiting.value);
        pool_a.recycle(waiting.spent).must();
        pool_b.recycle(earlier.spent).must();
        settle(&mut opened);
    }

    /// The validation of Metal the step `gpu-metal` of `tools/check.sh` asks (`MTL_DEBUG_LAYER=1`) is
    /// in force on the devices of these tests: each is then the device of the layer of validation,
    /// told by the name of its class, not that of the driver. Without the variable, nothing is asked.
    /// Fault seen failing: the variable read, and the layer not put in force.
    #[test]
    fn the_validation_is_in_force_when_it_is_asked() {
        if std::env::var_os("MTL_DEBUG_LAYER").is_none_or(|value| value != "1") {
            eprintln!("skipped: the validation of Metal is not asked (MTL_DEBUG_LAYER=1)");
            return;
        }
        for (_, api) in paths() {
            let opened = open_on(api);
            let device: &objc2::runtime::AnyObject = (*opened.device.native).as_ref();
            let class = device.class().name().to_string_lossy();
            assert!(class.contains("Debug"), "{api:?}: {class}");
        }
    }

    /// `metal3_release_at_value_passes_validation` (§3.11, §3.12; P4, P27): each round, on a device
    /// of its own, a texture cleared by a pass, a buffer written by a copy from a buffer placed in
    /// a heap, and a view in the table on a texture of its own, reached by the table only (no
    /// command names it); the reading of the texture waits for them on the other queue. Once that
    /// queue reached its value, every object is retired, then each is given back at the first
    /// service point that lets it go, the heap at the same service point as the buffer placed in
    /// it: a release falls in the moment between the signal and the end of the command buffer.
    /// Run under the validation of Metal by the step `gpu-metal` of `tools/check.sh`
    /// (`MTL_DEBUG_LAYER=1`), which stops the process on an object given back while a command
    /// buffer still needs it; without it, as the step `test` runs it, it shows the releases go
    /// through. On each path.
    #[test]
    fn metal3_release_at_value_passes_validation() {
        /// The rounds: enough for a release to fall in that moment, at the rate it did (§12: at
        /// least 80).
        const RELEASES: usize = 80;
        /// The case of the table the view takes.
        const VIEW_CASE: u32 = 1;
        for (_, api) in paths() {
            for _ in 0..RELEASES {
                // A device of its own each round: the first command buffers of a queue are those
                // whose end lags most behind their signal.
                let mut opened = open_on(api);
                let device = &opened.device;
                let (queue, other) = (device.queue(0).must(), device.queue(1).must());
                let mut pool = device.create_pool(queue).must();
                let mut after = device.create_pool(other).must();
                let texture = target(
                    device,
                    TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
                );
                let copied = buffer(device, MemoryKind::Device, BufferUsage::COPY_DESTINATION);
                let seen = target(device, TextureUsage::SHADER_READ);
                let view = device
                    .create_view(&ViewDesc {
                        resource: seen,
                        case: VIEW_CASE,
                        writable: false,
                    })
                    .must();
                let heap = device.create_heap(&TEST_HEAP).must();
                let mut creator = opened.service.make_resident(&opened.device, heap).must();
                let placed = opened
                    .device
                    .place_buffer(
                        &mut creator,
                        &buffer_desc(MemoryKind::Device, BufferUsage::COPY_SOURCE),
                        0,
                    )
                    .must();
                opened.service.service(&opened.device).must();
                let device = &opened.device;
                let mut batch = device.open_batch(&mut pool, BatchKind::Image).must();
                batch.clear(device, texture, [1.0, 1.0, 0.0, 1.0]).must();
                batch
                    .copy_buffer(device, &whole_copy(placed, copied))
                    .must();
                let cleared = send(device, batch, &[]);
                // Read back on the other queue, which waits for it: every object is given back
                // once that queue reached its value.
                let wait = NativeWait {
                    queue,
                    value: cleared.value,
                };
                let slot = device.readback_slot(0).must();
                let mut reading = device.open_batch(&mut after, BatchKind::Image).must();
                reading.read_back(device, whole_read(texture), slot).must();
                let waited = send(device, reading, &[wait]);
                wait_done(&opened, other, waited.value);
                let device = &opened.device;
                assert!(matches!(device.try_take(slot), Ok(ReadOutcome::Ready(_))));
                pool.recycle(cleared.spent).must();
                after.recycle(waited.spent).must();
                // The view before its texture, which waits for it.
                let mut left = vec![view, seen, texture, copied, placed];
                for &slot in &left {
                    opened.device.retire(slot).must();
                }
                // The first try retires the heap's anchor.
                let (_, creator) = opened
                    .service
                    .release_heap(&opened.device, creator)
                    .err()
                    .must();
                let mut heap = Some(creator);
                let began = std::time::Instant::now();
                while !left.is_empty() || heap.is_some() {
                    assert!(began.elapsed() < FAULT_DELAY, "{api:?}: never given back");
                    opened.service.service(&opened.device).must();
                    left.retain(|&slot| match opened.service.release(&opened.device, slot) {
                        Ok(()) => false,
                        Err(ReleaseRefusal::NotYet(_)) => true,
                        Err(refusal) => panic!("{api:?}: {refusal:?}"),
                    });
                    if !left.contains(&placed)
                        && let Some(creator) = heap.take()
                    {
                        match opened.service.release_heap(&opened.device, creator) {
                            Ok(()) => {}
                            Err((ReleaseRefusal::NotYet(_), back)) => heap = Some(back),
                            Err((refusal, _)) => panic!("{api:?}: {refusal:?}"),
                        }
                    }
                }
            }
        }
    }

    /// `encoder_refusal_leaves_the_batch_unchanged` (§12): an encoder Metal
    /// refuses (injected before the native call) refuses the command, `gpu.native_refused`, and
    /// leaves the batch as it was: the cut given still waits for the next pass, the readback slot
    /// is free; the same commands then pass, and the copy reads what was cleared. On each path.
    #[test]
    fn encoder_refusal_leaves_the_batch_unchanged() {
        for (_, api) in paths() {
            let (opened, texture) = read_back_target(api);
            let device = &opened.device;
            let (queue, mut pool, mut batch) = image_batch(device);
            let slot = device.readback_slot(0).must();
            batch.refuse_next_encoder();
            assert_eq!(
                batch.clear(device, texture, [1.0, 0.0, 1.0, 1.0]),
                Err(BridgeError::NativeRefused),
                "{api:?}"
            );
            batch.clear(device, texture, [1.0, 0.0, 1.0, 1.0]).must();
            let cut = Cut {
                before: PassKinds::RENDER,
                after: PassKinds::COPY,
            };
            batch.cut(device, &cut).must();
            let before = batch.cut_messages();
            batch.refuse_next_encoder();
            assert_eq!(
                batch.read_back(device, whole_read(texture), slot),
                Err(BridgeError::NativeRefused),
                "{api:?}"
            );
            assert!(
                matches!(
                    device.try_take(slot),
                    Err(BridgeError::ReadbackNotRequested)
                ),
                "{api:?}: the slot is free"
            );
            batch.read_back(device, whole_read(texture), slot).must();
            assert!(
                batch.cut_messages() > before,
                "{api:?}: the cut, kept, is written in the next pass"
            );
            let read = send(device, batch, &[]);
            assert_read(&opened, queue, read.value, slot, [255, 0, 255, 255], api);
            pool.recycle(read.spent).must();
        }
    }

    /// `clear_then_copy_is_ordered_by_its_cut` (F16j, P139): in one batch, a pass clears a
    /// target, a cut orders the render pass before the copy, and the copy reads the target back:
    /// the bytes are the cleared ones, and the boundary wrote both sides of the cut, one barrier
    /// under Metal 4, a fence updated then waited for under Metal 3. A cut with an empty side is
    /// refused. A read that succeeds does not prove the absence of a race; the messages counted
    /// show the cut is written. On each path of the machine.
    #[test]
    fn clear_then_copy_is_ordered_by_its_cut() {
        for (_, api) in paths() {
            let (mut opened, texture) = read_back_target(api);
            let device = &opened.device;
            let (queue, mut pool, mut batch) = image_batch(device);
            let slot = device.readback_slot(0).must();
            assert_eq!(
                batch.cut(
                    device,
                    &Cut {
                        before: PassKinds::default(),
                        after: PassKinds::COPY,
                    },
                ),
                Err(BridgeError::InvalidDescription)
            );
            batch.clear(device, texture, [0.0, 1.0, 0.0, 1.0]).must();
            batch
                .cut(
                    device,
                    &Cut {
                        before: PassKinds::RENDER,
                        after: PassKinds::COPY,
                    },
                )
                .must();
            batch.read_back(device, whole_read(texture), slot).must();
            let written = match api {
                ApiPath::Metal4 => 1,
                ApiPath::Metal3 => 2,
            };
            assert_eq!(batch.cut_messages(), written, "{api:?}");
            let read = send(device, batch, &[]);
            assert_read(&opened, queue, read.value, slot, [0, 255, 0, 255], api);
            pool.recycle(read.spent).must();
            give_back(&mut opened, &[texture]);
        }
    }

    /// The bytes of the readback slot `slot` once `queue` reached `value`: every texel `texel`.
    fn assert_read(
        opened: &OpenedDevice,
        queue: NativeQueue,
        value: u64,
        slot: ReadSlot,
        texel: [u8; 4],
        api: ApiPath,
    ) {
        wait_done(opened, queue, value);
        let ReadOutcome::Ready(borrow) = opened.device.try_take(slot).must() else {
            panic!("{api:?}: the slot is written and its writer done");
        };
        assert!(
            borrow.bytes().chunks(4).all(|read| read == texel),
            "{api:?}: the read did not see the cleared target"
        );
    }

    /// A cut from the render pass and the copies to the copies.
    const RENDER_TO_COPY: Cut = Cut {
        before: PassKinds::RENDER.with(PassKinds::COPY),
        after: PassKinds::COPY,
    };

    /// `metal3_fence_wait_covers_every_earlier_update` (P139, §13.3): under Metal 3, in one batch,
    /// a long copy A, a cut from the copies to the copies, a short pass B of another kind (a
    /// clear), then the pass C that reads what A wrote: C waits for the fence of the queue, which B
    /// updated last; a thousand times, C never reads the data from before A (each round copies the
    /// other of two patterns). It keeps the reading of Apple's page that a wait on a fence covers
    /// every update before it. Run under the validation of Metal by the step `gpu-metal` of
    /// `tools/check.sh` (`MTL_DEBUG_LAYER=1`), without it by the step `test`.
    #[test]
    fn metal3_fence_wait_covers_every_earlier_update() {
        /// The rounds of the test.
        const ROUNDS: usize = 1000;
        /// The bytes of the long copy.
        const LONG: u64 = 32 << 20;
        /// The bytes of each of the two patterns.
        const PATTERNS: [u8; 2] = [0x11, 0x22];
        let Some(mut opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let long = usize::try_from(LONG).must();
        let ring = device
            .create_upload_ring(
                &BufferDesc {
                    bytes: 2 * LONG,
                    kind: MemoryKind::Upload,
                    usage: BufferUsage::COPY_SOURCE,
                    upload_ring: true,
                },
                NonZeroUsize::MIN,
            )
            .must();
        assert_eq!(
            ring.begin_region(device, 0, None),
            Ok(RegionOutcome::Opened)
        );
        let sources = PATTERNS.map(|pattern| {
            let mut slice = ring.upload_slice(0, long).must();
            for byte in slice.bytes() {
                byte.write(pattern);
            }
            slice.offset()
        });
        let written = device
            .create_buffer(&BufferDesc {
                bytes: LONG,
                kind: MemoryKind::Device,
                usage: BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
                upload_ring: false,
            })
            .must();
        let cleared = target(device, TextureUsage::RENDER_TARGET);
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        let queue = device.queue(0).must();
        let mut pool = device.create_pool(queue).must();
        let slot = device.readback_slot(0).must();
        let copies_to_copies = Cut {
            before: PassKinds::COPY,
            after: PassKinds::COPY,
        };
        for round in 0..ROUNDS {
            let which = round % PATTERNS.len();
            let mut batch = device.open_batch(&mut pool, BatchKind::Image).must();
            let copy = BufferCopy {
                source: ring.slot(),
                source_offset: sources[which],
                destination: written,
                destination_offset: 0,
                bytes: LONG,
            };
            batch.copy_buffer(device, &copy).must();
            batch.cut(device, &copies_to_copies).must();
            batch.clear(device, cleared, [0.0, 0.0, 0.0, 1.0]).must();
            let end = ReadSource::Buffer {
                buffer: written,
                offset: LONG - BUFFER_BYTES,
                bytes: BUFFER_BYTES,
            };
            batch.read_back(device, end, slot).must();
            let sent = send(device, batch, &[]);
            wait_done(&opened, queue, sent.value);
            let ReadOutcome::Ready(read) = device.try_take(slot).must() else {
                panic!("the slot is written and its writer done");
            };
            assert!(
                read.bytes().iter().all(|byte| *byte == PATTERNS[which]),
                "round {round}: C read the data from before A"
            );
            drop(read);
            pool.recycle(sent.spent).must();
        }
    }

    /// `cut_orders_every_pass_before_it` (F16j, P139): clear X, copy Y to Z,
    /// cut, read X: the read sees X cleared, though the clear is not the pass just before the cut.
    /// Metal 4: the clear in a render pass, the copy and the read in one pass of copy, ordered by
    /// the barrier of the queue then the barrier of the encoder, the pass kept open (two
    /// messages). Metal 3: every pass updates the fence of the queue as it ends, the read waits for
    /// it (three messages: the updates of the clear and of the copy, the wait). A read that
    /// succeeds
    /// does not prove the absence of a race; the messages counted show the cut is written. On each
    /// path of the machine.
    #[test]
    fn cut_orders_every_pass_before_it() {
        for (_, api) in paths() {
            let (mut opened, x, y, z) = target_and_copy_pair(
                api,
                TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
            );
            let device = &opened.device;
            let (queue, mut pool, mut batch) = image_batch(device);
            let slot = device.readback_slot(0).must();
            batch.clear(device, x, [0.0, 0.0, 1.0, 1.0]).must();
            batch.copy_buffer(device, &whole_copy(y, z)).must();
            let before = batch.watch_encoder().must().load().must();
            batch.cut(device, &RENDER_TO_COPY).must();
            batch.read_back(device, whole_read(x), slot).must();
            let (written, same_pass) = match api {
                ApiPath::Metal4 => (2, true),
                ApiPath::Metal3 => (3, false),
            };
            assert_eq!(batch.cut_messages(), written, "{api:?}");
            let after = batch.watch_encoder().must().load().must();
            assert_eq!(core::ptr::eq(&*before, &*after), same_pass, "{api:?}");
            drop((before, after));
            let read = send(device, batch, &[]);
            assert_read(&opened, queue, read.value, slot, [0, 0, 255, 255], api);
            pool.recycle(read.spent).must();
            give_back(&mut opened, &[x, y, z]);
        }
    }

    /// `cut_at_batch_start_orders_the_previous_batch` (F16j, P139): a batch
    /// clears X; the next batch of the same queue, from another pool, cuts before its first pass
    /// and reads X: the read sees X cleared. Metal 3: the clear updated the fence of the queue as
    /// it ended, the read waits for it; Metal 4: the barrier of the queue at the start of the read.
    /// One message each. On each path of the machine.
    #[test]
    fn cut_at_batch_start_orders_the_previous_batch() {
        for (_, api) in paths() {
            let (mut opened, x) = read_back_target(api);
            let device = &opened.device;
            let queue = device.queue(0).must();
            let mut clearing = device.create_pool(queue).must();
            let mut reading = device.create_pool(queue).must();
            let slot = device.readback_slot(0).must();
            let mut batch = device.open_batch(&mut clearing, BatchKind::Image).must();
            batch.clear(device, x, [1.0, 1.0, 0.0, 1.0]).must();
            let cleared = send(device, batch, &[]);
            let mut batch = device.open_batch(&mut reading, BatchKind::Image).must();
            batch.cut(device, &RENDER_TO_COPY).must();
            assert_eq!(
                batch.cut_messages(),
                0,
                "{api:?}: written at the first pass"
            );
            batch.read_back(device, whole_read(x), slot).must();
            assert_eq!(batch.cut_messages(), 1, "{api:?}");
            let read = send(device, batch, &[]);
            assert_read(&opened, queue, read.value, slot, [255, 255, 0, 255], api);
            clearing.recycle(cleared.spent).must();
            reading.recycle(read.spent).must();
            give_back(&mut opened, &[x]);
        }
    }

    /// `pending_cut_waits_for_a_command_of_its_stages` (§3.9): a cut is written at the next
    /// command of the work it holds back, never at a command of
    /// other work: copy, cut from the copies to the render passes, copy, clear: the second copy
    /// passes the cut, the clear waits for it. A cut that holds back both: under Metal 4 the
    /// barrier of the queue in the clear holds back the copy after it too; under Metal 3 the copy
    /// after the clear waits for the fence as well. On each path.
    #[test]
    fn pending_cut_waits_for_a_command_of_its_stages() {
        for (_, api) in paths() {
            let (mut opened, x, y, z) = target_and_copy_pair(api, TextureUsage::RENDER_TARGET);
            let device = &opened.device;
            let (queue, mut pool, mut batch) = image_batch(device);
            let copy_to_render = Cut {
                before: PassKinds::COPY,
                after: PassKinds::RENDER,
            };
            batch.copy_buffer(device, &whole_copy(y, z)).must();
            batch.cut(device, &copy_to_render).must();
            batch.copy_buffer(device, &whole_copy(y, z)).must();
            // Metal 3: the update of the fence by the pass the cut ended, no wait.
            let passed = match api {
                ApiPath::Metal4 => 0,
                ApiPath::Metal3 => 1,
            };
            assert_eq!(
                batch.cut_messages(),
                passed,
                "{api:?}: the copy took the cut"
            );
            batch.clear(device, x, [0.0, 1.0, 1.0, 1.0]).must();
            // Metal 3: the update by the pass of the second copy, the wait of the clear.
            let waited = match api {
                ApiPath::Metal4 => 1,
                ApiPath::Metal3 => 3,
            };
            assert_eq!(batch.cut_messages(), waited, "{api:?}: the clear waits");
            batch
                .cut(
                    device,
                    &Cut {
                        before: PassKinds::RENDER,
                        after: PassKinds::RENDER.with(PassKinds::COPY),
                    },
                )
                .must();
            batch.clear(device, x, [0.0, 1.0, 1.0, 1.0]).must();
            batch.copy_buffer(device, &whole_copy(y, z)).must();
            // Metal 4: one barrier; Metal 3: the update by the first clear, the wait of the
            // second, its update, the wait of the copy.
            let both = match api {
                ApiPath::Metal4 => waited + 1,
                ApiPath::Metal3 => waited + 4,
            };
            assert_eq!(batch.cut_messages(), both, "{api:?}: both works wait");
            let sent = send(device, batch, &[]);
            wait_done(&opened, queue, sent.value);
            pool.recycle(sent.spent).must();
            give_back(&mut opened, &[x, y, z]);
        }
    }

    /// `copy_cut_keeps_the_pass_open` (F16j, P139): under Metal 4, a cut
    /// between two copies of one pass of copy writes the barrier of the queue then the barrier of
    /// the encoder, and the pass stays open: one encoder, two messages; two cuts in a row are one.
    /// Under Metal 3 the cut ends the pass (an encoder of copy has no barrier inside): skipped by
    /// its name.
    #[test]
    fn copy_cut_keeps_the_pass_open() {
        for (_, api) in paths() {
            if api == ApiPath::Metal3 {
                eprintln!("skipped on Metal3: a pass of copy of Metal 3 has no barrier inside");
                continue;
            }
            let (mut opened, x) = read_back_target(api);
            let device = &opened.device;
            let (queue, mut pool, mut batch) = image_batch(device);
            let (first, second) = (
                device.readback_slot(0).must(),
                device.readback_slot(1).must(),
            );
            batch.clear(device, x, [1.0, 0.0, 1.0, 1.0]).must();
            batch.cut(device, &RENDER_TO_COPY).must();
            batch.read_back(device, whole_read(x), first).must();
            assert_eq!(batch.cut_messages(), 1);
            let open = batch.watch_encoder().must().load().must();
            let copies = Cut {
                before: PassKinds::COPY,
                after: PassKinds::COPY,
            };
            batch.cut(device, &copies).must();
            batch.cut(device, &copies).must();
            batch.read_back(device, whole_read(x), second).must();
            assert_eq!(batch.cut_messages(), 3);
            let still = batch.watch_encoder().must().load().must();
            assert!(core::ptr::eq(&*open, &*still), "the pass of copy was ended");
            drop((open, still));
            let read = send(device, batch, &[]);
            for slot in [first, second] {
                assert_read(&opened, queue, read.value, slot, [255, 0, 255, 255], api);
            }
            pool.recycle(read.spent).must();
            give_back(&mut opened, &[x]);
        }
    }

    /// `discarded_batch_frees_its_readback_slots` (F15 `discard`, §3.13): a batch that copies into
    /// two readback slots, thrown away into its pool, frees both at once, never submitted; a batch
    /// that dies unsubmitted frees its slot too. On each path of the machine.
    #[test]
    fn discarded_batch_frees_its_readback_slots() {
        for (_, api) in paths() {
            let mut opened = open_on(api);
            let usage = BufferUsage::COPY_SOURCE;
            let source = buffer(&opened.device, MemoryKind::Device, usage);
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            let (_, mut pool, mut batch) = image_batch(device);
            let slots = [
                device.readback_slot(0).must(),
                device.readback_slot(1).must(),
            ];
            let from = ReadSource::Buffer {
                buffer: source,
                offset: 0,
                bytes: 16,
            };
            for slot in slots {
                batch.read_back(device, from, slot).must();
                assert!(matches!(device.try_take(slot), Ok(ReadOutcome::NotYet)));
            }
            pool.discard(batch).must();
            for slot in slots {
                assert_eq!(
                    device.try_take(slot).err(),
                    Some(BridgeError::ReadbackNotRequested),
                    "{api:?}"
                );
            }
            let mut batch = device.open_batch(&mut pool, BatchKind::Image).must();
            batch.read_back(device, from, slots[0]).must();
            drop(batch);
            assert_eq!(
                device.try_take(slots[0]).err(),
                Some(BridgeError::ReadbackNotRequested),
                "{api:?}"
            );
        }
    }

    /// A copy between two buffers, then both read back: the same bytes.
    #[test]
    fn a_copy_between_buffers_reads_back_the_same_bytes() {
        for (_, api) in paths() {
            let mut opened = open_on(api);
            let device = &opened.device;
            let usage = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
            let from = buffer(device, MemoryKind::DeviceVisible, usage);
            let to = buffer(device, MemoryKind::Device, usage);
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            let (queue, mut pool, mut batch) = image_batch(device);
            batch.copy_buffer(device, &whole_copy(from, to)).must();
            let copied = send(device, batch, &[]);
            pool.recycle(copied.spent).must();
            wait_done(&opened, queue, copied.value);
            let device = &opened.device;
            let wait = NativeWait {
                queue,
                value: copied.value,
            };
            let mut batch = device.open_batch(&mut pool, BatchKind::Image).must();
            let (slot_a, slot_b) = (
                device.readback_slot(1).must(),
                device.readback_slot(2).must(),
            );
            for (buffer, slot) in [(from, slot_a), (to, slot_b)] {
                batch
                    .read_back(
                        device,
                        ReadSource::Buffer {
                            buffer,
                            offset: 0,
                            bytes: 256,
                        },
                        slot,
                    )
                    .must();
            }
            let read = send(device, batch, &[wait]);
            wait_done(&opened, queue, read.value);
            let device = &opened.device;
            let (Ok(ReadOutcome::Ready(a)), Ok(ReadOutcome::Ready(b))) =
                (device.try_take(slot_a), device.try_take(slot_b))
            else {
                panic!("both slots are written and done");
            };
            assert_eq!(a.bytes(), b.bytes());
            drop((a, b));
            pool.recycle(read.spent).must();
            // Out of bounds, misaligned, overlapping in one buffer: refused before any call.
            let mut batch = device.open_batch(&mut pool, BatchKind::Image).must();
            let copy = |source_offset, destination_offset, bytes, destination| BufferCopy {
                source: from,
                source_offset,
                destination,
                destination_offset,
                bytes,
            };
            for refused in [
                copy(0, 4, 256, to),
                copy(2, 0, 4, to),
                copy(0, 8, 16, from),
                copy(u64::MAX, 0, 4, to),
            ] {
                assert_eq!(
                    batch.copy_buffer(device, &refused),
                    Err(BridgeError::OutOfBounds)
                );
            }
            drop(batch);
            give_back(&mut opened, &[from, to]);
        }
    }

    /// `wrong_device_is_refused`: two devices of one adapter, the second with a smaller table; a
    /// slot, a batch, a pool or a readback slot of one is refused by the other, a slot past the
    /// table of the other included.
    #[test]
    fn wrong_device_is_refused() {
        let Some(adapter) = adapter() else {
            return;
        };
        let a = open(adapter.registry_id, &options(ApiPath::Metal3)).must();
        let small = OpenOptions {
            max_buffers: 1,
            max_textures: 1,
            max_heaps: 1,
            ..options(ApiPath::Metal3)
        };
        let mut b = open(adapter.registry_id, &small).must();
        assert_ne!(a.device.id(), b.device.id());
        let usage = BufferUsage::COPY_SOURCE.with(BufferUsage::SHADER_READ);
        let slot = buffer(&a.device, MemoryKind::Device, usage);
        assert_eq!(b.device.retire(slot), Err(BridgeError::WrongDevice));
        let (b_slots, _) = b.device.object_slots();
        let past = (0..b_slots)
            .map(|_| buffer(&a.device, MemoryKind::Device, usage))
            .last()
            .must();
        assert!(past.rank() >= b_slots);
        assert_eq!(
            b.service.release(&b.device, past),
            Err(ReleaseRefusal::Refused(BridgeError::WrongDevice))
        );
        assert_eq!(
            b.device
                .create_view(&ViewDesc {
                    resource: slot,
                    case: 0,
                    writable: false,
                })
                .err(),
            Some(BridgeError::WrongDevice)
        );
        let queue = a.device.queue(0).must();
        let mut pool = a.device.create_pool(queue).must();
        assert_eq!(
            b.device.open_batch(&mut pool, BatchKind::Image).err(),
            Some(BridgeError::WrongDevice)
        );
        let batch = a.device.open_batch(&mut pool, BatchKind::Image).must();
        let mut batches = vec![batch];
        let mut spent = Vec::new();
        assert_eq!(
            b.device.submit(&mut batches, &[], &mut spent),
            Err(BridgeError::WrongDevice)
        );
        // Refused: the batch is left as it was.
        let refused = batches.first_mut().must();
        let read = a.device.readback_slot(0).must();
        assert_eq!(
            refused.read_back(
                &b.device,
                ReadSource::Buffer {
                    buffer: slot,
                    offset: 0,
                    bytes: 4,
                },
                read,
            ),
            Err(BridgeError::WrongDevice)
        );
        assert!(matches!(
            b.device.try_take(read),
            Err(BridgeError::WrongDevice)
        ));
    }

    /// `upload_memory_refuses_writable_view`: no view a shader writes is made on memory the
    /// processor sees; a view that only reads is.
    #[test]
    fn upload_memory_refuses_writable_view() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let usage = BufferUsage::SHADER_READ.with(BufferUsage::SHADER_WRITE);
        let kinds = [MemoryKind::Upload, MemoryKind::DeviceVisible];
        let visible = kinds.map(|kind| buffer(&opened.device, kind, usage));
        let private = buffer(&opened.device, MemoryKind::Device, usage);
        // A view of a buffer is made once the buffer is resident.
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        for (case, visible) in visible.into_iter().enumerate() {
            let view = |writable| ViewDesc {
                resource: visible,
                case: u32::try_from(case).must(),
                writable,
            };
            assert_eq!(
                device.create_view(&view(true)).err(),
                Some(BridgeError::ViewNotAllowed)
            );
            assert!(device.create_view(&view(false)).is_ok());
        }
        assert!(
            device
                .create_view(&ViewDesc {
                    resource: private,
                    case: 2,
                    writable: true,
                })
                .is_ok()
        );
        // The case is held by its view: a second one is refused.
        assert_eq!(
            device
                .create_view(&ViewDesc {
                    resource: private,
                    case: 2,
                    writable: false,
                })
                .err(),
            Some(BridgeError::CaseTaken)
        );
    }

    /// `a_view_of_a_part_holds_its_own_address` (G-R3.15): the case of a view of a part of a buffer
    /// holds the address of the first byte of the part; a part empty, off the alignment or past
    /// the end of its buffer is refused, and one of a texture too, each case left free. Fault seen
    /// failing: the address of the buffer written, the start of the part left out.
    #[test]
    fn a_view_of_a_part_holds_its_own_address() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let named = buffer(&opened.device, MemoryKind::Upload, BufferUsage::SHADER_READ);
        let texture = target(
            &opened.device,
            TextureUsage::SHADER_READ.with(TextureUsage::RENDER_TARGET),
        );
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        let view_on = |resource, case| ViewDesc {
            resource,
            case,
            writable: false,
        };
        let step = u64::from(crate::memory::APPLE_BUFFER_VIEW_ALIGNMENT);
        let part = |offset, bytes| ViewPart { offset, bytes };
        device.create_view(&view_on(named, 0)).must();
        device
            .create_view_of_part(&view_on(named, 1), part(step, step))
            .must();
        let bind = device.bind_table();
        assert_eq!(
            bind.resources.read(1),
            bind.resources.read(0).map(|address| address + step)
        );
        for refused in [
            part(0, 0),
            part(step - 1, step),
            part(step, u64::MAX),
            part(u64::MAX - step + 1, step),
        ] {
            assert_eq!(
                device
                    .create_view_of_part(&view_on(named, 2), refused)
                    .err(),
                Some(BridgeError::OutOfBounds),
                "{refused:?}"
            );
        }
        assert_eq!(
            device
                .create_view_of_part(&view_on(texture, 2), part(0, step))
                .err(),
            Some(BridgeError::UsageMismatch)
        );
        // Every refusal left the case free.
        device.create_view(&view_on(named, 2)).must();
    }

    /// `device_visible_upload_ring_refuses_gpu_writes` (F6, P17, P30; invariant 2 by region): a
    /// buffer marked as an upload ring in `DeviceVisible` memory is refused at its creation with a
    /// use the GPU writes by, and in memory the processor does not see; made with the uses the
    /// GPU reads by, a copy into it and a view a shader writes through are refused, while an
    /// unmarked `DeviceVisible` buffer takes the copy.
    #[test]
    fn device_visible_upload_ring_refuses_gpu_writes() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let ring = |kind, usage| BufferDesc {
            bytes: 256,
            kind,
            usage,
            upload_ring: true,
        };
        let device = &opened.device;
        let read = BufferUsage::COPY_SOURCE.with(BufferUsage::SHADER_READ);
        for written in [BufferUsage::COPY_DESTINATION, BufferUsage::SHADER_WRITE] {
            assert_eq!(
                device
                    .create_buffer(&ring(MemoryKind::DeviceVisible, read.with(written)))
                    .err(),
                Some(BridgeError::UsageMismatch)
            );
        }
        assert_eq!(
            device.create_buffer(&ring(MemoryKind::Device, read)).err(),
            Some(BridgeError::InvalidDescription)
        );
        let marked = device
            .create_buffer(&ring(MemoryKind::DeviceVisible, read))
            .must();
        let copied = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
        let source = buffer(device, MemoryKind::Device, copied);
        let unmarked = buffer(device, MemoryKind::DeviceVisible, copied);
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        assert_eq!(
            device
                .create_view(&ViewDesc {
                    resource: marked,
                    case: 0,
                    writable: true,
                })
                .err(),
            Some(BridgeError::ViewNotAllowed)
        );
        let (_, mut pool, mut batch) = image_batch(device);
        assert_eq!(
            batch.copy_buffer(device, &whole_copy(source, marked)),
            Err(BridgeError::UsageMismatch)
        );
        assert!(
            batch
                .copy_buffer(device, &whole_copy(source, unmarked))
                .is_ok()
        );
        pool.discard(batch).must();
    }

    /// `view_case_waits_for_residency` (F7, F20, P180): a view on a texture of its own
    /// allocation, made before the service point that makes the texture resident, takes its case,
    /// which keeps the neutral view until that service point writes it; a view retired before it
    /// leaves its case neutral; a view on a texture placed in a resident heap writes its case at
    /// once.
    #[test]
    fn view_case_waits_for_residency() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let read = TextureUsage::SHADER_READ.with(TextureUsage::RENDER_TARGET);
        let (waiting, retired) = (target(device, read), target(device, read));
        let view_on = |resource, case| ViewDesc {
            resource,
            case,
            writable: false,
        };
        device.create_view(&view_on(waiting, 5)).must();
        let gone = device.create_view(&view_on(retired, 6)).must();
        let bind = device.bind_table();
        assert_eq!(bind.resources.read(5), Some(bind.neutral()));
        assert_eq!(bind.resources.read(6), Some(bind.neutral()));
        // The case is taken meanwhile.
        assert_eq!(
            device.create_view(&view_on(retired, 5)).err(),
            Some(BridgeError::CaseTaken)
        );
        device.retire(gone).must();
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        let bind = device.bind_table();
        assert_ne!(bind.resources.read(5), Some(bind.neutral()));
        assert_eq!(bind.resources.read(6), Some(bind.neutral()));
        let heap = device.create_heap(&TEST_HEAP).must();
        let mut creator = opened.service.make_resident(&opened.device, heap).must();
        let device = &opened.device;
        let placed = device
            .place_texture(
                &mut creator,
                &texture_desc(TextureUsage::SHADER_READ, MemoryKind::Device),
                0,
            )
            .must();
        device.create_view(&view_on(placed, 7)).must();
        assert_ne!(
            device.bind_table().resources.read(7),
            Some(device.bind_table().neutral())
        );
    }

    /// `retired_before_service_resource_held_by_a_view_becomes_resident` (P180): a texture of its
    /// own allocation retired before its first service point, while a view that
    /// stays alive holds it: that service point puts it into the residency set, and the view's
    /// case is written only then (P180).
    #[test]
    fn retired_before_service_resource_held_by_a_view_becomes_resident() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let texture = target(
            device,
            TextureUsage::SHADER_READ.with(TextureUsage::RENDER_TARGET),
        );
        device
            .create_view(&ViewDesc {
                resource: texture,
                case: 4,
                writable: false,
            })
            .must();
        device.retire(texture).must();
        opened.service.service(&opened.device).must();
        assert!(opened.service.holds(&opened.device, texture));
        let bind = opened.device.bind_table();
        assert_ne!(bind.resources.read(4), Some(bind.neutral()));
    }

    /// `buffer_view_on_a_buffer_not_ready_is_refused` (P180): a view of a buffer of its own
    /// allocation that waits for residency is refused, its case left free; from the service point
    /// that made the buffer resident, it is made.
    #[test]
    fn buffer_view_on_a_buffer_not_ready_is_refused() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let read = buffer(device, MemoryKind::Device, BufferUsage::SHADER_READ);
        let view = ViewDesc {
            resource: read,
            case: 8,
            writable: false,
        };
        assert_eq!(
            device.create_view(&view).err(),
            Some(BridgeError::NotResidentYet)
        );
        opened.service.service(&opened.device).must();
        assert!(opened.device.create_view(&view).is_ok(), "the case is free");
    }

    /// `buffer_view_case_holds_the_neutral_buffer` (§3.8): the case of a view of a buffer holds
    /// the address of its buffer, then, emptied before the view goes, the address of the neutral
    /// buffer, never the identifier of a texture.
    #[test]
    fn buffer_view_case_holds_the_neutral_buffer() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let read = buffer(&opened.device, MemoryKind::Device, BufferUsage::SHADER_READ);
        opened.service.service(&opened.device).must();
        let view = opened
            .device
            .create_view(&ViewDesc {
                resource: read,
                case: 8,
                writable: false,
            })
            .must();
        let bind = opened.device.bind_table();
        assert_ne!(bind.resources.read(8), Some(bind.neutral_buffer()));
        opened.device.retire(view).must();
        settle(&mut opened);
        assert_eq!(
            opened.service.release(&opened.device, view),
            Err(ReleaseRefusal::NotYet(NotYet::StepPoint))
        );
        let bind = opened.device.bind_table();
        assert_eq!(bind.resources.read(8), Some(bind.neutral_buffer()));
    }

    /// `view_keeps_its_resource` and `null_descriptor_before_destroy`, on the device: the
    /// resource of a view is not given back while the view lives; the view's case holds its
    /// identifier, then the neutral one before the view goes, which waits for the epoch noted
    /// after that write.
    #[test]
    fn a_view_keeps_its_resource_and_empties_its_case_first() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let texture = target(
            device,
            TextureUsage::SHADER_READ.with(TextureUsage::RENDER_TARGET),
        );
        let view = device
            .create_view(&ViewDesc {
                resource: texture,
                case: 3,
                writable: false,
            })
            .must();
        // Written by the service point that makes the texture resident (P180).
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        let bind = device.bind_table();
        let identifier = bind.resources.read(3).must();
        assert_ne!(identifier, bind.neutral());
        device.retire(texture).must();
        settle(&mut opened);
        assert_eq!(
            opened.service.release(&opened.device, texture),
            Err(ReleaseRefusal::NotYet(NotYet::Dependants))
        );
        opened.device.retire(view).must();
        settle(&mut opened);
        // First step: the case holds the neutral identifier, the view still lives.
        assert_eq!(
            opened.service.release(&opened.device, view),
            Err(ReleaseRefusal::NotYet(NotYet::StepPoint))
        );
        let bind = opened.device.bind_table();
        assert_eq!(bind.resources.read(3), Some(bind.neutral()));
        assert_eq!(
            opened.service.release(&opened.device, view),
            Err(ReleaseRefusal::NotYet(NotYet::StepPoint))
        );
        settle(&mut opened);
        opened.service.release(&opened.device, view).must();
        release_fully(&mut opened, texture);
        // The case is free again.
        let texture = target(&opened.device, TextureUsage::SHADER_READ);
        assert!(
            opened
                .device
                .create_view(&ViewDesc {
                    resource: texture,
                    case: 3,
                    writable: false,
                })
                .is_ok()
        );
    }

    /// `heap_kept_while_resource_placed`, on the device: a heap is not given back while a
    /// resource placed in it lives; a placement past the heap, or misaligned, is refused.
    #[test]
    fn heap_kept_while_resource_placed() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let heap = opened.device.create_heap(&TEST_HEAP).must();
        let mut creator = opened.service.make_resident(&opened.device, heap).must();
        let desc = buffer_desc(MemoryKind::Device, BufferUsage::COPY_SOURCE);
        assert_eq!(
            opened
                .device
                .place_buffer(&mut creator, &desc, 1 << 20)
                .err(),
            Some(BridgeError::OutOfBounds)
        );
        assert_eq!(
            opened.device.place_buffer(&mut creator, &desc, 1).err(),
            Some(BridgeError::OutOfBounds)
        );
        let placed = opened.device.place_buffer(&mut creator, &desc, 0).must();
        // The first try retires the heap's anchor; once its epoch is reached, the placed buffer
        // alone holds it.
        let (_, creator) = opened
            .service
            .release_heap(&opened.device, creator)
            .err()
            .must();
        settle(&mut opened);
        let (refusal, creator) = opened
            .service
            .release_heap(&opened.device, creator)
            .err()
            .must();
        assert_eq!(refusal, ReleaseRefusal::NotYet(NotYet::Dependants));
        opened.device.retire(placed).must();
        settle(&mut opened);
        opened.service.release(&opened.device, placed).must();
        let mut creator = creator;
        let began = std::time::Instant::now();
        loop {
            assert!(
                began.elapsed() < FAULT_DELAY,
                "the heap is never given back"
            );
            match opened.service.release_heap(&opened.device, creator) {
                Ok(()) => break,
                Err((ReleaseRefusal::NotYet(NotYet::Epoch), back)) => {
                    creator = back;
                    settle(&mut opened);
                }
                Err((refusal, _)) => panic!("{refusal:?}"),
            }
        }
    }

    /// `heap_creator_dropped_in_flight_keeps_its_heap` (P182): a batch that reads a buffer placed
    /// in a heap is held on the GPU, and the heap's placer is let go: the heap comes back to the
    /// service point and is not given back while the buffer lives and the GPU holds the batch,
    /// whatever the service points; once the GPU is let go and the buffer given back, the next
    /// service point takes the heap out of the residency set, commits it, then gives it back.
    #[test]
    fn heap_creator_dropped_in_flight_keeps_its_heap() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let heap = opened.device.create_heap(&TEST_HEAP).must();
        let mut creator = opened.service.make_resident(&opened.device, heap).must();
        let device = &opened.device;
        let placed = device
            .place_buffer(
                &mut creator,
                &buffer_desc(MemoryKind::Device, BufferUsage::COPY_SOURCE),
                0,
            )
            .must();
        let into = buffer(device, MemoryKind::Device, BufferUsage::COPY_DESTINATION);
        let (queue, mut pool, held, sent) = held_copy(&mut opened, placed, into);
        let device = &opened.device;
        let watched = creator.watch_heap();
        drop(creator);
        device.retire(placed).must();
        settle(&mut opened);
        assert!(opened.service.release(&opened.device, placed).is_err());
        assert_eq!(opened.service.returning_heaps(), 1);
        assert!(watched.load().is_some());
        held.setSignaledValue(1);
        wait_done(&opened, queue, sent.value);
        settle(&mut opened);
        opened.service.release(&opened.device, placed).must();
        assert_eq!(opened.service.returning_heaps(), 1);
        settle(&mut opened);
        assert_eq!(opened.service.returning_heaps(), 0);
        pool.recycle(sent.spent).must();
        drop(pool);
        assert_gone(&watched, ApiPath::Metal3);
    }

    /// `released_heap_never_fills_the_way_back` (P182): on a device of one
    /// heap, a heap given back by `release_heap` sends nothing to the way back; the next heap,
    /// let go before the next service point, comes back, is given back, and its count with it: a
    /// third heap is made.
    #[test]
    fn released_heap_never_fills_the_way_back() {
        let Some(adapter) = adapter() else {
            return;
        };
        let one_heap = OpenOptions {
            max_heaps: 1,
            ..options(ApiPath::Metal3)
        };
        let mut opened = open(adapter.registry_id, &one_heap).must();
        let heap = opened.device.create_heap(&TEST_HEAP).must();
        let first = opened.service.make_resident(&opened.device, heap).must();
        // Its anchor retired at the first try, given back once its epoch is reached.
        let Err((_, first)) = opened.service.release_heap(&opened.device, first) else {
            panic!("a heap whose anchor was just retired is given back");
        };
        settle(&mut opened);
        opened
            .service
            .release_heap(&opened.device, first)
            .map_err(|(refusal, _)| refusal)
            .must();
        let heap = opened.device.create_heap(&TEST_HEAP).must();
        let second = opened.service.make_resident(&opened.device, heap).must();
        let watched = second.watch_heap();
        drop(second);
        settle(&mut opened);
        assert_eq!(opened.service.returning_heaps(), 0);
        assert_gone(&watched, ApiPath::Metal3);
        let third = opened.device.create_heap(&TEST_HEAP).must();
        given_back(&opened.device, third);
    }

    /// Gives back a heap made and never made resident, the test failing on a refusal.
    fn given_back(device: &BridgeDevice, heap: NewHeap) {
        device
            .give_back_new_heap(heap)
            .map_err(|(refusal, _)| refusal)
            .must();
    }

    /// `refused_heap_comes_back_unchanged` (P172): a heap refused by the service point of another
    /// device, or given with another device, comes back to its caller with the refusal, and the
    /// set that refused it is not committed; its own service point makes it resident, and once
    /// let go its count comes back: a device that allows one heap makes a second.
    #[test]
    fn refused_heap_comes_back_unchanged() {
        let Some(adapter) = adapter() else {
            return;
        };
        let one_heap = OpenOptions {
            max_heaps: 1,
            ..options(ApiPath::Metal3)
        };
        let mut a = open(adapter.registry_id, &one_heap).must();
        let mut b = open(adapter.registry_id, &options(ApiPath::Metal3)).must();
        let heap = a.device.create_heap(&TEST_HEAP).must();
        let commits = b.service.commits();
        let Err((refused, heap)) = b.service.make_resident(&b.device, heap) else {
            panic!("a heap of another device is refused");
        };
        assert_eq!(refused, BridgeError::WrongDevice);
        let Err((refused, heap)) = b.service.make_resident(&a.device, heap) else {
            panic!("a service point of another device refuses");
        };
        assert_eq!(refused, BridgeError::WrongDevice);
        assert_eq!(b.service.commits(), commits, "a refusal commits nothing");
        drop(a.service.make_resident(&a.device, heap).must());
        settle(&mut a);
        assert_eq!(a.service.returning_heaps(), 0);
        let second = a.device.create_heap(&TEST_HEAP).must();
        given_back(&a.device, second);
    }

    /// `a_refused_new_heap_is_given_back_whole` (F5; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1): a
    /// heap made on A, refused by the service point of B, is refused by B's `give_back_new_heap`
    /// too and comes back; A takes it back: its count of heaps goes back to zero, its anchor's
    /// slot is stale and is the next one taken, a generation further, and A makes as many heaps
    /// as its limit again. Fault seen failing: the heap let go without its anchor, the count stays
    /// at one, and the last creation is refused (`gpu.table_full`).
    #[test]
    fn a_refused_new_heap_is_given_back_whole() {
        let Some(adapter) = adapter() else {
            return;
        };
        let a = open(adapter.registry_id, &options(ApiPath::Metal3)).must();
        let mut b = open(adapter.registry_id, &options(ApiPath::Metal3)).must();
        let heap = a.device.create_heap(&TEST_HEAP).must();
        let anchor = heap.anchor;
        let Err((refused, heap)) = b.service.make_resident(&b.device, heap) else {
            panic!("a heap of another device is refused");
        };
        assert_eq!(refused, BridgeError::WrongDevice);
        let Err((refused, heap)) = b.device.give_back_new_heap(heap) else {
            panic!("a heap of another device is not taken back");
        };
        assert_eq!(refused, BridgeError::WrongDevice);
        given_back(&a.device, heap);
        let heaps = &a.device.object_counts().alive[ObjectKind::Heap.rank()];
        assert_eq!(heaps.load(Ordering::Relaxed), 0, "its count went back");
        assert_eq!(a.device.is_ready(anchor), Err(BridgeError::StaleHandle));
        let made: Vec<NewHeap> = (0..options(ApiPath::Metal3).max_heaps)
            .map(|_| a.device.create_heap(&TEST_HEAP).must())
            .collect();
        assert!(
            made.iter().any(|heap| heap.anchor.rank() == anchor.rank()
                && Some(t3dd_base::high_half(heap.anchor.packed()))
                    == t3dd_base::high_half(anchor.packed()).checked_add(1)),
            "its anchor's slot is taken again, a generation further"
        );
        for heap in made {
            given_back(&a.device, heap);
        }
    }

    /// `a_new_heap_says_the_bytes_metal_made` (F5; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (d)):
    /// heaps of one byte, of a page less one, of a page and one, of 64 MiB and one: each says the
    /// bytes it asked rounded up to `heap_round_bytes`, the page of the system, which is the rule
    /// Metal keeps on this machine. On each path.
    #[test]
    fn a_new_heap_says_the_bytes_metal_made() {
        for (_, api) in paths() {
            let opened = open_on(api);
            let device = &opened.device;
            let page = device.heap_round_bytes();
            assert!(page.is_power_of_two(), "{api:?}: a page of {page} bytes");
            for asked in [1, page - 1, page + 1, (64 << 20) + 1] {
                let heap = device
                    .create_heap(&HeapDesc {
                        bytes: asked,
                        kind: MemoryKind::Device,
                    })
                    .must();
                assert_eq!(
                    heap.bytes(),
                    asked.next_multiple_of(page),
                    "{api:?}: a heap of {asked} bytes asked"
                );
                given_back(device, heap);
            }
        }
    }

    /// `only_resources_and_texture_views_hold_a_native_object` (P4): what a destruction while the
    /// GPU works counts among the objects it keeps: a buffer, a texture and a view of a texture
    /// hold a native object; a view of a buffer and the anchor of a heap hold none.
    #[test]
    fn only_resources_and_texture_views_hold_a_native_object() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let buffer = buffer(device, MemoryKind::Device, BufferUsage::SHADER_READ);
        let texture = device
            .create_texture(&texture_desc(TextureUsage::SHADER_READ, MemoryKind::Device))
            .must();
        let heap = device.create_heap(&TEST_HEAP).must();
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        let view = |resource, case| {
            device
                .create_view(&ViewDesc {
                    resource,
                    case,
                    writable: false,
                })
                .must()
        };
        let buffer_view = view(buffer, 0);
        let texture_view = view(texture, 1);
        let (_layer, layer_texture) = crate::surface::layer_texture_for_tests(device);
        let holds = |slot: NativeSlot| {
            device
                .table()
                .with_object(slot.rank(), |object| object.map(NativeObject::holds_native))
        };
        // A texture of a layer is its layer's: not counted in `kept_at_close` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
        // 2). Fault seen failing: the texture of a layer said to hold a native object.
        assert_eq!(
            [
                buffer,
                texture,
                texture_view,
                buffer_view,
                heap.anchor,
                layer_texture
            ]
            .map(holds),
            [
                Some(true),
                Some(true),
                Some(true),
                Some(false),
                Some(false),
                Some(false)
            ]
        );
    }

    /// `a_texture_of_a_layer_has_no_view_and_takes_no_count` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// line 15 (i), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): on a device whose textures are at their limit, a view of
    /// a texture of a layer is refused by `gpu.usage_mismatch`, before any count is taken. Fault
    /// seen failing: the refusal left to the making of the view, after the count, which refuses
    /// first by `gpu.table_full`.
    #[test]
    fn a_texture_of_a_layer_has_no_view_and_takes_no_count() {
        let Some(adapter) = adapter() else {
            return;
        };
        let full = OpenOptions {
            max_textures: 1,
            ..options(ApiPath::Metal3)
        };
        let opened = open(adapter.registry_id, &full).must();
        let device = &opened.device;
        device
            .create_texture(&texture_desc(TextureUsage::SHADER_READ, MemoryKind::Device))
            .must();
        let (_layer, layer_texture) = crate::surface::layer_texture_for_tests(device);
        assert_eq!(
            device
                .create_view(&ViewDesc {
                    resource: layer_texture,
                    case: 0,
                    writable: false,
                })
                .err(),
            Some(BridgeError::UsageMismatch)
        );
    }

    /// `service_point_dropped_keeps_its_heaps` (P182, P183): a heap let go
    /// waits in the way back; the service point is let go: the heap and the residency set live
    /// on, held by the device, which gives them to the next service point, one at a time; that
    /// one gives the heap back.
    #[test]
    fn service_point_dropped_keeps_its_heaps() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let heap = opened.device.create_heap(&TEST_HEAP).must();
        let creator = opened.service.make_resident(&opened.device, heap).must();
        let watched = creator.watch_heap();
        drop(creator);
        let set = opened.service.watch_set().must();
        assert!(opened.device.take_service_point().is_none());
        let OpenedDevice {
            device,
            service,
            watcher,
        } = opened;
        drop(service);
        assert!(
            watched.load().is_some(),
            "the heap went with its service point"
        );
        let service = device.take_service_point().must();
        assert!(device.take_service_point().is_none());
        let kept = service.watch_set().must().load().must();
        assert!(core::ptr::eq(&*kept, &*set.load().must()));
        drop(kept);
        let mut opened = OpenedDevice {
            device,
            service,
            watcher,
        };
        settle(&mut opened);
        assert_eq!(opened.service.returning_heaps(), 0);
        assert_gone(&watched, ApiPath::Metal3);
    }

    /// `service_point_dropped_in_flight_keeps_the_set` (P183): a batch that reads a buffer of
    /// its own allocation is held on the GPU, and the service point is let go: its residency set
    /// goes back to the device; the next service point holds the same set, and gives the buffer
    /// back once the GPU is let go. On each path of the machine.
    #[test]
    fn service_point_dropped_in_flight_keeps_the_set() {
        for (_, api) in paths() {
            let mut opened = open_on(api);
            let device = &opened.device;
            let read = buffer(device, MemoryKind::Device, BufferUsage::COPY_SOURCE);
            let into = buffer(device, MemoryKind::Device, BufferUsage::COPY_DESTINATION);
            let (queue, mut pool, held, sent) = held_copy(&mut opened, read, into);
            let set = opened.service.watch_set().must();
            let OpenedDevice {
                device,
                service,
                watcher,
            } = opened;
            drop(service);
            let service = device.take_service_point().must();
            let kept = service.watch_set().must().load().must();
            assert!(core::ptr::eq(&*kept, &*set.load().must()), "{api:?}");
            drop(kept);
            let mut opened = OpenedDevice {
                device,
                service,
                watcher,
            };
            held.setSignaledValue(1);
            wait_done(&opened, queue, sent.value);
            pool.recycle(sent.spent).must();
            give_back(&mut opened, &[read, into]);
        }
    }

    /// A pool opens one batch at a time, and the next only once its last is done on the GPU; a
    /// batch thrown away frees its pool.
    #[test]
    fn a_pool_waits_for_its_last_batch() {
        let Some(opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let (queue, mut pool, batch) = image_batch(device);
        assert_eq!(
            device.open_batch(&mut pool, BatchKind::Image).err(),
            Some(BridgeError::PoolBusy)
        );
        drop(batch);
        let batch = device.open_batch(&mut pool, BatchKind::Image).must();
        let submitted = send(device, batch, &[]);
        pool.recycle(submitted.spent).must();
        wait_done(&opened, queue, submitted.value);
        assert!(
            opened
                .device
                .open_batch(&mut pool, BatchKind::Image)
                .is_ok()
        );
        // A wait on a value not submitted is refused at the submission (P74), the batch left as
        // it was.
        let mut other = opened.device.create_pool(queue).must();
        let wait = NativeWait {
            queue,
            value: submitted.value + 1,
        };
        let mut batches = vec![
            opened
                .device
                .open_batch(&mut other, BatchKind::Image)
                .must(),
        ];
        let mut spent = Vec::new();
        assert_eq!(
            opened.device.submit(&mut batches, &[wait], &mut spent),
            Err(BridgeError::WaitNotSubmitted)
        );
        assert_eq!(batches.len(), 1);
    }

    /// `batch_returned_to_another_pool_is_refused`: two pools of one queue; B opens a batch, A
    /// opens one and
    /// submits it; the parts of A's batch given to B are refused, so B never resets an allocator
    /// under its open batch, and A takes them back. The value of a pool's batch is noted at its
    /// submission: before it is recycled, the pool refuses to reuse its parts until the GPU
    /// reached that value, and a batch thrown away into its pool keeps its parts.
    #[test]
    fn batch_returned_to_another_pool_is_refused() {
        for (_, api) in paths() {
            let opened = open_on(api);
            let device = &opened.device;
            let queue = device.queue(0).must();
            let mut pool_a = device.create_pool(queue).must();
            let mut pool_b = device.create_pool(queue).must();
            let b1 = device.open_batch(&mut pool_b, BatchKind::Image).must();
            let a1 = device.open_batch(&mut pool_a, BatchKind::Image).must();
            let submitted = send(device, a1, &[]);
            let value = submitted.value;
            assert_eq!(
                pool_b.recycle(submitted.spent),
                Err(BridgeError::PoolMismatch)
            );
            // B's batch is still its own, open: B opens nothing more, and takes it back.
            assert_eq!(
                device.open_batch(&mut pool_b, BatchKind::Image).err(),
                Some(BridgeError::PoolBusy)
            );
            assert_eq!(pool_a.discard(b1).err(), Some(BridgeError::PoolMismatch));
            let b2 = device.open_batch(&mut pool_b, BatchKind::Image).must();
            pool_b.discard(b2).must();
            // A's parts came home by its box with the refused batch: A takes them again, and
            // makes none. Their value is the one noted at their submission: recycled while the
            // GPU holds the batch, they are not reused before the GPU reached it.
            wait_done(&opened, queue, value);
            let device = &opened.device;
            let a2 = device.open_batch(&mut pool_a, BatchKind::Image).must();
            assert_eq!(pool_a.sets_made(), 1, "{api:?}: A's parts came home");
            let held = a2.hold_on_gpu(device);
            let again = send(device, a2, &[]);
            assert!(again.value > value);
            pool_a.recycle(again.spent).must();
            assert_eq!(
                device.open_batch(&mut pool_a, BatchKind::Image).err(),
                Some(BridgeError::PoolBusy)
            );
            held.setSignaledValue(1);
            wait_done(&opened, queue, again.value);
            assert!(
                opened
                    .device
                    .open_batch(&mut pool_a, BatchKind::Image)
                    .is_ok()
            );
        }
    }

    /// `autoreleased_objects_end_with_their_call` (P181): many batches (opened, cleared, copied,
    /// read back, submitted, done, their pool destroyed) inside one pool of the test thread, never
    /// drained meanwhile; every copy encoder, command buffer and allocator of a batch is gone once
    /// the calls that made it returned and its pool is gone, before the next batch: no object
    /// Metal gives to be released later waits in the thread's pool, which would hold it (an encoder
    /// holds its command buffer). On each path of the machine.
    #[test]
    fn autoreleased_objects_end_with_their_call() {
        // The batches of the test: more than the command buffers Metal 3 lets live at once on a
        // queue (64 by default, `newCommandQueue`), so that objects left in the thread's pool would
        // block the next making, and the watch of each batch would see them held.
        const BATCHES: usize = 256;
        for (_, api) in paths() {
            let mut opened = open_on(api);
            let device = &opened.device;
            let texture = target(
                device,
                TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
            );
            let usage = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
            let (from, to) = (
                buffer(device, MemoryKind::Device, usage),
                buffer(device, MemoryKind::Device, usage),
            );
            opened.service.service(&opened.device).must();
            objc2::rc::autoreleasepool(|_| {
                let device = &opened.device;
                let queue = device.queue(0).must();
                let slot = device.readback_slot(0).must();
                for _ in 0..BATCHES {
                    let mut watched = Vec::new();
                    let mut pool = device.create_pool(queue).must();
                    let mut batch = device.open_batch(&mut pool, BatchKind::Image).must();
                    batch.clear(device, texture, [0.0, 0.0, 1.0, 1.0]).must();
                    batch.copy_buffer(device, &whole_copy(from, to)).must();
                    watched.extend(batch.watch_encoder());
                    batch.read_back(device, whole_read(texture), slot).must();
                    let submitted = send(device, batch, &[]);
                    wait_done(&opened, queue, submitted.value);
                    watched.extend(submitted.spent.watch());
                    pool.recycle(submitted.spent).must();
                    drop(pool);
                    let ReadOutcome::Ready(read) = device.try_take(slot).must() else {
                        panic!("the slot is written and its writer done");
                    };
                    drop(read);
                    // Each object of the batch is awaited until it goes, before the next batch:
                    // were it in the thread's pool, it would be held for good, and the test fails
                    // at its bound rather than pile up command buffers until the queue refuses
                    // more.
                    for object in &watched {
                        assert_gone(object, api);
                    }
                }
            });
        }
    }

    /// The five limits `gpu.objects.*` are taken separately: a kind at its limit refuses one more
    /// (`gpu.table_full`), the other kinds do not, and an object given back makes room.
    #[test]
    fn objects_are_counted_by_kind() {
        let Some(adapter) = adapter() else {
            return;
        };
        let mut opened = open(
            adapter.registry_id,
            &OpenOptions {
                max_buffers: 1,
                ..options(ApiPath::Metal3)
            },
        )
        .must();
        let usage = BufferUsage::COPY_SOURCE;
        let first = buffer(&opened.device, MemoryKind::Device, usage);
        let desc = buffer_desc(MemoryKind::Device, usage);
        assert_eq!(
            opened.device.create_buffer(&desc).err(),
            Some(BridgeError::TableFull)
        );
        let texture = target(&opened.device, TextureUsage::RENDER_TARGET);
        opened.service.service(&opened.device).must();
        opened.device.retire(first).must();
        settle(&mut opened);
        release_fully(&mut opened, first);
        assert!(opened.device.create_buffer(&desc).is_ok());
        assert!(opened.device.retire(texture).is_ok());
    }

    /// How a test ends the work it held on the GPU when its device is destroyed.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum AtClose {
        /// The GPU is done before the destruction.
        Done,
        /// The GPU is held, then let go during the destruction's one wait.
        LetGoDuringTheWait,
        /// The GPU is held past the wait, which lasts nothing.
        HeldPastTheWait,
    }

    /// `surface_end_waits_for_its_epoch` (P180, P194): under Metal 4,
    /// the end of a surface, its device open, waits while a batch opened before it lives and until
    /// a service point sees its epoch reached; then the residency set of its layer leaves the
    /// queues. The device destroyed once the GPU reached every value, an end waiting is settled by
    /// the destruction, and a later end at once (that nothing is kept: the test binary of the
    /// surface, whose tests run one at a time). Under Metal 3 a surface sets no
    /// residency set: "skipped", by its name.
    #[test]
    fn surface_end_waits_for_its_epoch() {
        let Some(mut opened) = metal4() else {
            return;
        };
        let (_, pool, batch) = image_batch(&opened.device);
        let home = Arc::clone(opened.device.service_home());
        home.end_surface(crate::surface::unshown_end(&opened.device));
        settle(&mut opened);
        assert_eq!(
            home.ends_waiting(),
            1,
            "a batch opened before the end lives"
        );
        drop(batch);
        settle(&mut opened);
        assert_eq!(home.ends_waiting(), 0, "the epoch of the end is reached");
        home.end_surface(crate::surface::unshown_end(&opened.device));
        let after = crate::surface::unshown_end(&opened.device);
        drop(pool);
        drop(opened);
        assert_eq!(home.ends_waiting(), 0, "settled by the destruction");
        home.end_surface(after);
        assert_eq!(
            home.ends_waiting(),
            0,
            "settled at once after the destruction"
        );
    }

    /// `device_dropped_with_work_in_flight_frees_nothing_early` (F3, P4): a device destroyed while
    /// the GPU runs a batch that copies its buffers waits once for the end: done before, or
    /// during the wait, the buffers are given back, and, done before, the heap they are placed in
    /// once its creator, which outlives the device, is let go; held past the wait, they, the heap
    /// and the state of a draw without a state of depth are kept until the end of the process, and
    /// counted: the residency set once, by the
    /// service point let go, and the heap once, by its creator let go, nothing kept otherwise. The
    /// thread that lets the GPU go does it once it sees the watcher refused (step 1 of the
    /// destruction): no delay decides. On each path.
    #[test]
    fn device_dropped_with_work_in_flight_frees_nothing_early() {
        for (_, api) in paths() {
            for at_close in [
                AtClose::Done,
                AtClose::LetGoDuringTheWait,
                AtClose::HeldPastTheWait,
            ] {
                let close_wait = if at_close == AtClose::HeldPastTheWait {
                    Duration::ZERO
                } else {
                    FAULT_DELAY
                };
                let mut opened = open(
                    adapter().must().registry_id,
                    &OpenOptions {
                        close_wait,
                        ..options(api)
                    },
                )
                .must();
                let usage = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
                // Placed buffers: no residency set names them, so only the table holds them.
                let heap = opened.device.create_heap(&TEST_HEAP).must();
                let mut creator = opened.service.make_resident(&opened.device, heap).must();
                let desc = buffer_desc(MemoryKind::Device, usage);
                let device = &opened.device;
                let from = device.place_buffer(&mut creator, &desc, 0).must();
                let align = 1 << 16;
                let to = device.place_buffer(&mut creator, &desc, align).must();
                let watched = device
                    .table()
                    .with_object(from.rank(), |object| match object {
                        Some(NativeObject::Buffer(buffer)) => {
                            Some(objc2::rc::Weak::new(&*buffer.native.0))
                        }
                        _ => None,
                    })
                    .must();
                let (queue, pool, mut batch) = image_batch(device);
                let held = (at_close != AtClose::Done).then(|| batch.hold_on_gpu(device));
                batch.copy_buffer(device, &whole_copy(from, to)).must();
                let submitted = send(device, batch, &[]);
                if at_close == AtClose::Done {
                    wait_done(&opened, queue, submitted.value);
                }
                drop((submitted, pool));
                let OpenedDevice {
                    device,
                    watcher,
                    service,
                } = opened;
                let letting_go = (at_close == AtClose::LetGoDuringTheWait).then(|| {
                    let held = held.clone().must();
                    std::thread::spawn(move || {
                        // Until the watcher is refused; the delay only bounds a failure.
                        let start = std::time::Instant::now();
                        let mut stopped = false;
                        while !stopped && start.elapsed() < FAULT_DELAY {
                            stopped = watcher.arm(queue, 0) == Err(BridgeError::NotLive);
                            std::thread::yield_now();
                        }
                        held.setSignaledValue(1);
                        stopped
                    })
                });
                let no_depth = crate::pipeline::no_depth_kept_on_this_thread();
                let kept_by_the_device = kept_by(|| drop(device));
                let no_depth = crate::pipeline::no_depth_kept_on_this_thread() - no_depth;
                if let Some(thread) = letting_go {
                    assert!(
                        thread.join().must(),
                        "{api:?}: the watcher was never stopped"
                    );
                }
                // The creator outlives its device and its service point: let go now, its heap
                // is settled by the verdict of the destruction.
                let kept_by_the_service = kept_by(|| drop(service));
                let heap = creator.watch_heap();
                let kept_by_the_creator = kept_by(|| drop(creator));
                let held_past = u64::from(at_close == AtClose::HeldPastTheWait);
                assert_eq!(
                    (kept_by_the_service, kept_by_the_creator),
                    (held_past, held_past),
                    "{api:?}: the residency set and the heap kept, each once"
                );
                assert_eq!(kept_by_the_device > 0, held_past == 1, "{api:?}");
                // Of no table: a draw in flight may name it all the same.
                assert_eq!(no_depth, held_past, "{api:?}: the state of no depth");
                if at_close == AtClose::HeldPastTheWait {
                    // The heap stays with the objects kept, which the GPU still reads.
                    assert!(heap.load().is_some(), "{api:?}");
                    assert!(watched.load().is_some(), "{api:?}");
                    if let Some(held) = held {
                        held.setSignaledValue(1);
                        // Nothing written says a queue of Metal 4 retains the event it waits on,
                        // and the device that would await it is gone: the event is kept.
                        let _kept = objc2::rc::Retained::into_raw(held);
                    }
                } else {
                    assert_gone(&watched, api);
                    // Let go during the wait, the pool was let go in flight and keeps its command
                    // buffer, which under Metal 3 holds its queue and so the residency set that
                    // names the heap: only the heap of a device whose GPU was done is watched.
                    if at_close == AtClose::Done {
                        assert_gone(&heap, api);
                    }
                }
            }
        }
    }

    /// `the_memory_the_card_holds_rises_with_a_buffer` (F25, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
    /// 211), on the machine of measure: after a buffer of 16 MiB of its own, what the device holds
    /// rose by at least 16 MiB, and comes down by as much once it is given back; the budget is
    /// read. Fault seen failing: what is held read on the recommended working set, which does not
    /// move. What the card holds counts every device of the process: played alone, one test at a
    /// time.
    #[test]
    #[ignore = "run by the step bridge-alloc of tools/check.sh: what the card holds, one test at a time"]
    fn the_memory_the_card_holds_rises_with_a_buffer() {
        /// Fixed (test): the bytes of the buffer.
        const BYTES: u64 = 16 << 20;
        let Some(adapter) = adapter() else {
            return;
        };
        let mut opened = open(adapter.registry_id, &options(ApiPath::Metal3)).must();
        let before = opened.device.memory_budget();
        assert!(before.budget_bytes > 0, "the budget is read");
        let desc = BufferDesc {
            bytes: BYTES,
            ..buffer_desc(MemoryKind::Device, BufferUsage::COPY_SOURCE)
        };
        let buffer = opened.device.create_buffer(&desc).must();
        let made = opened.device.memory_budget().used_bytes;
        assert!(
            made >= before.used_bytes + BYTES,
            "held: {} before, {made} after a buffer of {BYTES}",
            before.used_bytes
        );
        opened.service.service(&opened.device).must();
        opened.device.retire(buffer).must();
        settle(&mut opened);
        release_fully(&mut opened, buffer);
        let given = opened.device.memory_budget().used_bytes;
        assert!(
            given + BYTES <= made,
            "held: {made} with the buffer, {given} once it is given back"
        );
    }

    /// `close_counts_its_wait_from_the_stop_noted` (F3, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1),
    /// on the machine of measure: a device opened with `close_wait` at 150 ms, its GPU held past
    /// the wait by a batch that copies its buffers. The stop noted, then 100 ms, the destruction
    /// ends within 50 ms and a step of the close (and a slack of the machine), the objects kept
    /// and counted; a second note 100 ms after the first does not push the deadline; without a
    /// note, the destruction lasts at least 150 ms. Fault seen failing: the deadline counted from
    /// the start of the destruction, which then lasts 150 ms. Its slack is under the 50 ms a fault
    /// adds: played alone, one test at a time, off the load of the whole suite.
    #[test]
    #[ignore = "run by the step bridge-alloc of tools/check.sh: a bound of time, one test at a time, off load"]
    fn close_counts_its_wait_from_the_stop_noted() {
        /// Fixed (test): the wait of the destruction.
        const CLOSE_WAIT: Duration = Duration::from_millis(150);
        /// Fixed (test): the time between the note and the destruction.
        const AFTER_THE_NOTE: Duration = Duration::from_millis(100);
        /// Fixed (test): what the rest of a destruction and a loaded machine may add to its wait,
        /// under the 50 ms a fault adds at least.
        const SLACK: Duration = Duration::from_millis(30);
        let Some(adapter) = adapter() else {
            return;
        };
        let api = ApiPath::Metal3;
        // The destruction of a device whose GPU is held past its wait, after `before` ran on it:
        // how long it lasted, and what it kept.
        let close_held = |before: &dyn Fn(&BridgeDevice)| {
            let mut opened = open(
                adapter.registry_id,
                &OpenOptions {
                    close_wait: CLOSE_WAIT,
                    ..options(api)
                },
            )
            .must();
            let usage = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
            let desc = buffer_desc(MemoryKind::Device, usage);
            let from = opened.device.create_buffer(&desc).must();
            let to = opened.device.create_buffer(&desc).must();
            // Resident from the service point after their creation.
            let (_, pool, held, submitted) = held_copy(&mut opened, from, to);
            drop((submitted, pool));
            before(&opened.device);
            let OpenedDevice {
                device, service, ..
            } = opened;
            let began = std::time::Instant::now();
            let kept = kept_by(|| drop(device));
            let lasted = began.elapsed();
            drop(service);
            held.setSignaledValue(1);
            // Nothing written says a queue retains the event it waits on, and the device that
            // would await it is gone: the event is kept.
            let _kept = objc2::rc::Retained::into_raw(held);
            (lasted, kept)
        };
        let (noted, kept) = close_held(&|device| {
            device.note_stop();
            std::thread::sleep(AFTER_THE_NOTE);
        });
        let step = options(api).close_step;
        let most = CLOSE_WAIT - AFTER_THE_NOTE + step + SLACK;
        assert!(noted <= most, "the stop noted: {noted:?}, at most {most:?}");
        assert!(kept > 0, "what the GPU still reads is kept and counted");
        let (noted_twice, _) = close_held(&|device| {
            device.note_stop();
            std::thread::sleep(AFTER_THE_NOTE);
            device.note_stop();
            std::thread::sleep(AFTER_THE_NOTE);
        });
        assert!(
            noted_twice <= step + SLACK,
            "a second note does not push the deadline: {noted_twice:?}"
        );
        let (limited, kept) = close_held(&|device| {
            device.close_by(Instant::now());
            device.close_by(Instant::now() + CLOSE_WAIT);
        });
        assert!(
            limited <= step + SLACK,
            "the limit of the close, the first one given: {limited:?}"
        );
        assert!(kept > 0, "what the GPU still reads is kept and counted");
        let (unnoted, _) = close_held(&|_| {});
        // The wait of an event counts whole milliseconds: it may end within one of its bound.
        let whole = Duration::from_millis(1);
        assert!(unnoted + whole >= CLOSE_WAIT, "without a note: {unnoted:?}");
    }

    /// `heap_sent_to_a_kept_way_back_lives_and_is_counted_once` (P182, P183, P4): a placer let go
    /// while its device is destroyed with the GPU held past the wait announces its heap while the
    /// way back is open, and sends it once the service point let go has kept the way back: the
    /// heap is never given back, and counted once, by the destruction. Each step is a call of the
    /// test: no delay nor load decides the interleaving.
    #[test]
    fn heap_sent_to_a_kept_way_back_lives_and_is_counted_once() {
        let Some(adapter) = adapter() else {
            return;
        };
        let held_past_the_wait = OpenOptions {
            close_wait: Duration::ZERO,
            ..options(ApiPath::Metal3)
        };
        let mut opened = open(adapter.registry_id, &held_past_the_wait).must();
        let heap = opened.device.create_heap(&TEST_HEAP).must();
        let mut creator = opened.service.make_resident(&opened.device, heap).must();
        let watched = creator.watch_heap();
        let device = &opened.device;
        let (_, pool, batch) = image_batch(device);
        let held = batch.hold_on_gpu(device);
        drop((send(device, batch, &[]), pool));
        // The first step of the end of the placer: the way back is still open.
        assert!(creator.device_home.announce_heap());
        let OpenedDevice {
            device,
            watcher,
            service,
        } = opened;
        drop((device, watcher));
        // The residency set, and the heap announced, not received.
        assert_eq!(kept_by(|| drop(service)), 2);
        // The second step: sent into the way back kept, counted by the destruction only.
        let sent = kept_by(|| {
            assert_eq!(creator.send_home(), 0);
            drop(creator);
        });
        assert_eq!(sent, 0);
        assert!(watched.load().is_some());
        held.setSignaledValue(1);
        // Nothing written says a queue retains the event it waits on: the event is kept.
        let _kept = objc2::rc::Retained::into_raw(held);
    }

    /// `pool_destroyed_in_flight_keeps_its_commands` (P4): the parts of a batch the GPU has not
    /// finished, let go with their pool or with their spent batch once their pool is dead, keep
    /// their command buffer and, under Metal 4, their allocator, held by the guard of the device,
    /// and are counted once (`gpu.pool_dropped_in_flight`); once the GPU is done, they go,
    /// uncounted.
    #[test]
    fn pool_destroyed_in_flight_keeps_its_commands() {
        for (_, api) in paths() {
            for (in_flight, through_pool) in [(false, true), (true, true), (true, false)] {
                let opened = open_on(api);
                let device = &opened.device;
                let (queue, mut pool, batch) = image_batch(device);
                let held = in_flight.then(|| batch.hold_on_gpu(device));
                let submitted = send(device, batch, &[]);
                let value = submitted.value;
                if !in_flight {
                    wait_done(&opened, queue, value);
                }
                let watched = submitted.spent.watch();
                let before = device.pool_counts().dropped_in_flight;
                if through_pool {
                    pool.recycle(submitted.spent).must();
                    drop(pool);
                } else {
                    drop(pool);
                    drop(submitted);
                }
                assert_eq!(
                    device.pool_counts().dropped_in_flight - before,
                    u64::from(in_flight),
                    "{api:?}: the parts let go in flight, counted"
                );
                for object in &watched {
                    if in_flight {
                        assert!(object.load().is_some(), "{api:?}");
                    } else {
                        assert_gone(object, api);
                    }
                }
                if let Some(held) = &held {
                    held.setSignaledValue(1);
                    // The event lives until the GPU is done with the wait on it: nothing written
                    // says a queue of Metal 4 retains it.
                    wait_done(&opened, queue, value);
                }
            }
        }
    }

    /// `parts_outliving_their_pool_die_alone` (§3.10, P4): a pool made by `create_pool` and let go
    /// while a batch of it submitted lives; the parts hold their pool weakly, so it dies at once;
    /// once the GPU is done, the spent batch let go gives its native objects back, and nothing is
    /// kept. On each path.
    #[test]
    fn parts_outliving_their_pool_die_alone() {
        for (_, api) in paths() {
            let opened = open_on(api);
            let device = &opened.device;
            let (queue, pool, batch) = image_batch(device);
            let submitted = send(device, batch, &[]);
            assert!(submitted.spent.pool_alive(), "{api:?}");
            drop(pool);
            assert!(
                !submitted.spent.pool_alive(),
                "{api:?}: the parts held their pool"
            );
            wait_done(&opened, queue, submitted.value);
            let watched = submitted.spent.watch();
            drop(submitted);
            for object in &watched {
                assert_gone(object, api);
            }
        }
    }

    /// `parts_coming_home_race_their_pool` (§3.10): a thousand rounds of a batch submitted, done
    /// on the GPU, and its spent batch let go on another thread while the owner of its pool looks
    /// at the pool and opens it: the pool waits for its parts and takes them from its box, never
    /// making a second set. On each path.
    #[test]
    fn parts_coming_home_race_their_pool() {
        /// The rounds of the race.
        const ROUNDS: usize = 1000;
        for (_, api) in paths() {
            let opened = open_on(api);
            let device = &opened.device;
            let queue = device.queue(0).must();
            let mut pool = device.create_pool(queue).must();
            for _ in 0..ROUNDS {
                let batch = device.open_batch(&mut pool, BatchKind::Image).must();
                let Sent { value, spent } = send(device, batch, &[]);
                wait_done(&opened, queue, value);
                std::thread::scope(|scope| {
                    scope.spawn(move || drop(spent));
                    // Until the parts are home; the delay only bounds a fault.
                    let start = std::time::Instant::now();
                    let batch = loop {
                        if pool.is_free()
                            && let Ok(batch) = device.open_batch(&mut pool, BatchKind::Image)
                        {
                            break batch;
                        }
                        assert!(start.elapsed() < FAULT_DELAY, "{api:?}: never home");
                        std::hint::spin_loop();
                    };
                    pool.discard(batch).must();
                });
                assert_eq!(pool.sets_made(), 1, "{api:?}: a second set of parts");
            }
        }
    }

    /// `released_object_leaves_the_committed_set_first` (P82): a resource of its own allocation
    /// leaves the
    /// residency set at the first try of its release, and is given back only once a service
    /// point committed the set without it; the service point commits once for every resource
    /// that left since its last commit, the release never.
    #[test]
    fn released_object_leaves_the_committed_set_first() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let usage = BufferUsage::COPY_SOURCE;
        let slots = [
            buffer(&opened.device, MemoryKind::Device, usage),
            buffer(&opened.device, MemoryKind::Device, usage),
        ];
        opened.service.service(&opened.device).must();
        for slot in slots {
            opened.device.retire(slot).must();
        }
        settle(&mut opened);
        let commits = opened.service.commits();
        for slot in slots {
            assert_eq!(
                opened.service.release(&opened.device, slot),
                Err(ReleaseRefusal::NotYet(NotYet::StepPoint))
            );
            // Not given back before the commit that leaves it out.
            assert_eq!(
                opened.service.release(&opened.device, slot),
                Err(ReleaseRefusal::NotYet(NotYet::StepPoint))
            );
        }
        assert_eq!(opened.service.commits(), commits);
        opened.service.service(&opened.device).must();
        assert_eq!(opened.service.commits(), commits + 1);
        for slot in slots {
            opened.service.release(&opened.device, slot).must();
        }
        // Nothing changed since: no commit.
        opened.service.service(&opened.device).must();
        assert_eq!(opened.service.commits(), commits + 1);
    }

    /// A commit made by `make_resident` counts as a service point's (P82): a resource taken out of
    /// the set before it is given back after it, without a service point; and the service point
    /// after, nothing changed since, commits nothing.
    #[test]
    fn a_heap_commit_counts_for_a_released_resource() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let slot = buffer(&opened.device, MemoryKind::Device, BufferUsage::COPY_SOURCE);
        opened.service.service(&opened.device).must();
        opened.device.retire(slot).must();
        settle(&mut opened);
        assert_eq!(
            opened.service.release(&opened.device, slot),
            Err(ReleaseRefusal::NotYet(NotYet::StepPoint))
        );
        let commits = opened.service.commits();
        let heap = opened.device.create_heap(&TEST_HEAP).must();
        let creator = opened.service.make_resident(&opened.device, heap).must();
        assert_eq!(opened.service.commits(), commits + 1);
        opened.service.release(&opened.device, slot).must();
        opened.service.service(&opened.device).must();
        assert_eq!(
            opened.service.commits(),
            commits + 1,
            "nothing left to commit"
        );
        // The heap goes back by the way back of the service point.
        drop(creator);
    }

    /// `watcher_outlives_its_armed_notifications` (P81): a watcher whose notifications all ran
    /// lets its blocks go when it dies; one that dies with a notification still armed gives its
    /// listener and blocks to the device; the device gives them back after its one wait if
    /// nothing is in flight any more, and keeps them otherwise (a wait that lasts nothing, here).
    /// Metal may hold a block a moment after it ran, and nothing it says tells when it lets it go:
    /// the count of what the blocks share never falls under its floor, and reaches it, read again
    /// under the bound of a fault alone, once the watcher is dead, then once the device is.
    #[test]
    fn watcher_outlives_its_armed_notifications() {
        /// Waits until the holders of `shared` are `floor`, never fewer.
        fn settles_at<T>(shared: &Arc<T>, floor: usize, what: &str) {
            let start = std::time::Instant::now();
            loop {
                let holders = Arc::strong_count(shared);
                assert!(holders >= floor, "{what}: {holders} holders, under {floor}");
                if holders == floor {
                    return;
                }
                assert!(
                    start.elapsed() < FAULT_DELAY,
                    "{what}: {holders} holders, not {floor}"
                );
                std::thread::yield_now();
            }
        }
        for reached in [true, false] {
            let Some(adapter) = adapter() else {
                return;
            };
            let opened = open(
                adapter.registry_id,
                &OpenOptions {
                    close_wait: Duration::ZERO,
                    ..options(ApiPath::Metal3)
                },
            )
            .must();
            let OpenedDevice {
                device, watcher, ..
            } = opened;
            let queue = device.queue(0).must();
            let shared = watcher.shared_count();
            let blocks = device.queue_count();
            // A value reached at once, or one never submitted.
            let value = if reached { 0 } else { u64::MAX };
            watcher.arm(queue, value).must();
            if reached {
                let start = std::time::Instant::now();
                while watcher.in_flight() != 0 {
                    assert!(start.elapsed() < FAULT_DELAY, "the notification never came");
                    std::thread::yield_now();
                }
            } else {
                assert_eq!(watcher.in_flight(), 1);
            }
            drop(watcher);
            // The test and the device; and every block given back to the device.
            let given = if reached { 2 } else { 2 + blocks };
            settles_at(&shared, given, "the watcher dead");
            drop(device);
            // The test alone; or also every block kept.
            let kept = if reached { 1 } else { 1 + blocks };
            settles_at(&shared, kept, "the device destroyed");
        }
    }

    /// A clock the test drives, for the wait of the destruction: each sleep moves its time by
    /// the duration asked, and nothing else does; it counts the reads of its time, one per read of
    /// a count not zero, and its sleeps, and fails when either passes `most_reads`, so that a wait
    /// that sleeps without reading it fails rather than runs on; at the sleep `lower_at`, it ends
    /// the notification in flight, as a block would.
    struct DrivenClock<'a> {
        now: Instant,
        reads: u64,
        most_reads: u64,
        sleeps: u64,
        lower_at: Option<(u64, &'a WatchHold)>,
    }

    impl DrivenClock<'_> {
        fn new(now: Instant, most_reads: u64) -> Self {
            Self {
                now,
                reads: 0,
                most_reads,
                sleeps: 0,
                lower_at: None,
            }
        }
    }

    impl crate::event::CloseClock for DrivenClock<'_> {
        fn now(&mut self) -> Instant {
            self.reads += 1;
            assert!(
                self.reads <= self.most_reads,
                "more reads than steps: it spins"
            );
            self.now
        }

        fn sleep(&mut self, duration: Duration) {
            self.now += duration;
            self.sleeps += 1;
            assert!(
                self.sleeps <= self.most_reads,
                "more sleeps than steps: it never reads the clock"
            );
            if let Some((sleep, hold)) = self.lower_at
                && sleep == self.sleeps
            {
                hold.set_in_flight(0);
            }
        }
    }

    /// The clock of the system, its reads counted.
    struct CountedSystemClock {
        reads: u64,
    }

    impl crate::event::CloseClock for CountedSystemClock {
        fn now(&mut self) -> Instant {
            self.reads += 1;
            SystemClock.now()
        }

        fn sleep(&mut self, duration: Duration) {
            SystemClock.sleep(duration);
        }
    }

    /// `close_wait_beyond_the_clock_never_panics` (F3): a device whose `close_wait` is past what
    /// the clock counts, with a batch it ran, is destroyed without a panic: its deadline is taken
    /// by `checked_add`, and with none, its waits end as soon as their facts hold; nothing is kept.
    /// The destruction runs on a thread of its own, which the test waits for by the delay of a
    /// fault: a wait that would never end fails the test, never blocks it. On each path.
    #[test]
    fn close_wait_beyond_the_clock_never_panics() {
        for (adapter, api) in paths() {
            let endless = OpenOptions {
                close_wait: Duration::MAX,
                ..options(api)
            };
            let opened = open(adapter, &endless).must();
            let device = &opened.device;
            let (queue, mut pool, batch) = image_batch(device);
            let Sent { value, spent } = send(device, batch, &[]);
            wait_done(&opened, queue, value);
            pool.recycle(spent).must();
            drop(pool);
            let OpenedDevice {
                device, watcher, ..
            } = opened;
            // The objects kept are counted on the thread that destroys the device.
            let destroying = std::thread::spawn(move || kept_by(|| drop(device)));
            wait_until("the destruction never ended", || destroying.is_finished());
            assert_eq!(destroying.join().must(), 0, "{api:?}");
            drop(watcher);
        }
    }

    /// `close_waits_for_notification_blocks_by_steps` (§3.11, F3, P81), on a clock the test
    /// drives, so that no delay nor load decides. Nothing in flight: the wait ends at its first
    /// read. One notification that never ends: it says so exactly at its deadline, a thousand
    /// steps and a half (between two steps, so that a sleep past it shows), never before, reading
    /// at most once per step and twice more. One ended by the test during the step `k`: it ends
    /// at the next read, one step later at most. A step of zero, which would spin, is refused at
    /// the opening. Then on the clock of the system, so that it is tried too: a deadline of two
    /// steps, never said before it, with at most two reads more than the steps gone (a loaded
    /// machine sleeps longer and reads less).
    #[test]
    fn close_waits_for_notification_blocks_by_steps() {
        /// The step of the test, and the steps of the deadline of the case that never ends.
        const STEP: Duration = Duration::from_millis(1);
        const STEPS: u32 = 1000;
        /// The step during which the test ends the notification in flight.
        const LOWERED_AT: u32 = 7;
        /// The steps of the deadline on the clock of the system.
        const SYSTEM_STEPS: u32 = 2;
        let Some(adapter) = adapter() else {
            return;
        };
        let zero_step = OpenOptions {
            close_step: Duration::ZERO,
            ..options(ApiPath::Metal3)
        };
        assert_eq!(
            open(adapter.registry_id, &zero_step).map(|_| ()).err(),
            Some(BridgeError::InvalidDescription)
        );
        let opened = open(adapter.registry_id, &options(ApiPath::Metal3)).must();
        let hold = &opened.device.watch;
        let start = Instant::now();
        let deadline = start + STEP * STEPS + STEP / 2;
        let most_reads = u64::from(STEPS) + 2;
        let mut clock = DrivenClock::new(start, most_reads);
        assert!(hold.notifications_done_by(deadline, STEP, &mut clock));
        assert_eq!(
            (clock.reads, clock.sleeps),
            (0, 0),
            "nothing in flight: no read of the clock, no sleep"
        );
        hold.set_in_flight(1);
        let mut clock = DrivenClock::new(start, most_reads);
        assert!(!hold.notifications_done_by(deadline, STEP, &mut clock));
        assert_eq!(
            clock.now, deadline,
            "said before its deadline, or slept past it"
        );
        let mut clock = DrivenClock {
            lower_at: Some((u64::from(LOWERED_AT), hold)),
            ..DrivenClock::new(start, most_reads)
        };
        assert!(hold.notifications_done_by(deadline, STEP, &mut clock));
        assert_eq!(
            clock.now,
            start + STEP * LOWERED_AT,
            "the end is not seen at the next read"
        );
        hold.set_in_flight(1);
        let mut system = CountedSystemClock { reads: 0 };
        let began = Instant::now();
        assert!(!hold.notifications_done_by(began + STEP * SYSTEM_STEPS, STEP, &mut system));
        let elapsed = began.elapsed();
        hold.set_in_flight(0);
        assert!(elapsed >= STEP * SYSTEM_STEPS, "said before its deadline");
        assert!(elapsed < FAULT_DELAY, "the wait never ended");
        let steps_gone = u64::try_from(elapsed.as_nanos() / STEP.as_nanos()).must();
        assert!(
            system.reads <= steps_gone + 2,
            "more reads than steps: it spins"
        );
    }

    /// `watch_wait_times_out_only_at_its_deadline` (§3.11, P80): a wait of the watcher woken with
    /// no notification (a wake left on its thread beforehand) sleeps again: it says the delay
    /// passed only at its deadline.
    #[test]
    fn watch_wait_times_out_only_at_its_deadline() {
        /// The delay of the wait.
        const DELAY: Duration = Duration::from_millis(20);
        let Some(opened) = metal3() else {
            return;
        };
        opened.watcher.bind_to_this_thread().must();
        std::thread::current().unpark();
        let began = std::time::Instant::now();
        assert_eq!(
            opened.watcher.wait(DELAY),
            Ok(crate::event::WakeOutcome::TimedOut)
        );
        assert!(began.elapsed() >= DELAY, "timed out before its delay");
    }

    /// `the_path_of_an_image_never_allocates` (C-2): once a worker is primed and its pool's
    /// parts made, no function of the path of an image allocates: reserving the pools of the
    /// image, opening a region of the upload ring, taking a slice of it and reading the bytes it
    /// took, opening a batch, clearing, cutting, copying (the slice uploaded among them; a part of
    /// a texture, a texture into another and into a buffer), filling a buffer, reading back a
    /// buffer, a texture or a part of one with its rows spaced, submitting, a refused submission,
    /// recycling, throwing a batch away into its pool, reading the value reached, trying and
    /// dropping a borrow, letting a spent batch go and opening the batch that takes its parts from
    /// the box. On each path of the machine; each function counted alone.
    ///
    /// With debug assertions on, `objc2` checks the signature of every message it sends, and
    /// that check allocates (it reads the method's encoding into boxes, `src/verify.rs` of
    /// `objc2` 0.6.5): what is counted then is `objc2`'s, not the boundary's. The ordinary tests
    /// keep that check; this one runs in the step `bridge-alloc` of `tools/check.sh`, under the
    /// profile `bridge-alloc`, without debug assertions, as in a game shipped (§12). Under debug
    /// assertions, run by hand, it says it is skipped.
    #[test]
    #[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
    fn the_path_of_an_image_never_allocates() {
        if cfg!(debug_assertions) {
            eprintln!(
                "skipped: objc2 checks every message under debug assertions, which allocates"
            );
            return;
        }
        for (_, api) in paths() {
            let mut opened = open_on(api);
            let device = &opened.device;
            let texture = target(
                device,
                TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
            );
            let usage = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
            let (from, to) = (
                buffer(device, MemoryKind::Device, usage),
                buffer(device, MemoryKind::Device, usage),
            );
            // The upload ring of one region, and the buffer its slice is copied into.
            let ring = device
                .create_upload_ring(
                    &BufferDesc {
                        bytes: 4096,
                        kind: MemoryKind::Upload,
                        usage: BufferUsage::COPY_SOURCE,
                        upload_ring: true,
                    },
                    NonZeroUsize::MIN,
                )
                .must();
            let uploaded = buffer(device, MemoryKind::Device, BufferUsage::COPY_DESTINATION);
            // The texture a buffer is copied into.
            let painted = target(device, TextureUsage::COPY_DESTINATION);
            opened.service.service(&opened.device).must();
            let Some(other) = metal3() else {
                return;
            };
            crate::prime_this_thread();
            let device = &opened.device;
            let queue = device.queue(0).must();
            let far = device.queue(1).must();
            let (slot_a, slot_b, slot_c) = (
                device.readback_slot(0).must(),
                device.readback_slot(1).must(),
                device.readback_slot(2).must(),
            );
            // The pool of a worker of a frame, reserved at the start of each image.
            let mut frames = [device.create_frame_pool(queue).must()];
            let copy = whole_copy(from, to);
            let to_texture = BufferToTexture {
                source: from,
                source_offset: 0,
                bytes_per_row: u64::from(SIDE) * TextureFormat::Rgba8Unorm.texel_bytes(),
                destination: painted,
                origin: [0, 0],
                extent: [SIDE, SIDE],
            };
            // A part of a texture, written, read with its rows spaced, copied into another and
            // into a buffer; a buffer filled.
            let to_part = BufferToTexture {
                origin: [1, 1],
                extent: [2, 2],
                ..to_texture
            };
            let spaced_part = ReadSource::Texture {
                texture,
                origin: [1, 0],
                extent: [2, 3],
                bytes_per_row: 16,
            };
            let between = TextureCopy {
                source: texture,
                source_origin: [0, 0],
                destination: painted,
                destination_origin: [2, 2],
                extent: [2, 2],
            };
            let into_buffer = TextureToBuffer {
                source: texture,
                origin: [2, 1],
                extent: [2, 2],
                destination: to,
                destination_offset: 16,
                bytes_per_row: 16,
            };
            let fill = BufferFill {
                buffer: to,
                offset: 0,
                bytes: 256,
                byte: u8::MAX,
            };
            let mut last = 0;
            // The lists of a submission, reserved once, as a worker does.
            let mut batches = Vec::with_capacity(1);
            let mut spent = Vec::with_capacity(1);
            // The first round makes the pool's parts; the next ones are the image's.
            for round in 0..3 {
                let counted = |count: u64, what: &str| {
                    if round > 0 {
                        assert_eq!(count, 0, "{api:?}: {what} allocates");
                    }
                };
                let (count, reserved) = allocations(|| device.reserve_frame_pools(&mut frames));
                counted(count, "reserve_frame_pools");
                reserved.must();
                // The region of the ring opens once the batch that read its last turn is done.
                let read_before = (round > 0).then_some(NativeWait { queue, value: last });
                let (count, region) = allocations(|| ring.begin_region(device, 0, read_before));
                counted(count, "begin_region");
                assert_eq!(region, Ok(RegionOutcome::Opened), "{api:?}");
                let (count, slice) = allocations(|| ring.upload_slice(0, 256));
                counted(count, "upload_slice");
                let mut slice = slice.must();
                let (count, taken) = allocations(|| ring.taken(0));
                counted(count, "taken");
                assert_eq!(taken, Ok(256), "{api:?}");
                for byte in slice.bytes() {
                    byte.write(u8::MAX);
                }
                let upload = BufferCopy {
                    source: ring.slot(),
                    source_offset: slice.offset(),
                    destination: uploaded,
                    destination_offset: 0,
                    bytes: 256,
                };
                let (count, ()) = allocations(|| drop(slice));
                counted(count, "the end of a slice");
                let (count, batch) =
                    allocations(|| device.open_batch(&mut frames[0], BatchKind::Image));
                counted(count, "open_batch");
                let mut batch = batch.must();
                let (count, cleared) =
                    allocations(|| batch.clear(device, texture, [0.0, 1.0, 0.0, 1.0]));
                counted(count, "clear");
                cleared.must();
                let after_the_clear = Cut {
                    before: PassKinds::RENDER,
                    after: PassKinds::COPY,
                };
                let (count, cut) = allocations(|| batch.cut(device, &after_the_clear));
                counted(count, "cut");
                cut.must();
                let (count, copied) = allocations(|| batch.copy_buffer(device, &copy));
                counted(count, "copy_buffer");
                copied.must();
                let from_buffer = ReadSource::Buffer {
                    buffer: to,
                    offset: 0,
                    bytes: 256,
                };
                let (count, read) = allocations(|| batch.read_back(device, from_buffer, slot_a));
                counted(count, "read_back of a buffer");
                read.must();
                let (count, read) =
                    allocations(|| batch.read_back(device, whole_read(texture), slot_b));
                counted(count, "read_back of a texture");
                read.must();
                let (count, copied) = allocations(|| batch.copy_buffer(device, &upload));
                counted(count, "copy_buffer from the upload ring");
                copied.must();
                let (count, copied) =
                    allocations(|| batch.copy_buffer_to_texture(device, &to_texture));
                counted(count, "copy_buffer_to_texture");
                copied.must();
                let (count, copied) =
                    allocations(|| batch.copy_buffer_to_texture(device, &to_part));
                counted(count, "copy_buffer_to_texture of a part");
                copied.must();
                let (count, read) = allocations(|| batch.read_back(device, spaced_part, slot_c));
                counted(count, "read_back of a part of a texture, its rows spaced");
                read.must();
                let (count, copied) = allocations(|| batch.copy_texture(device, &between));
                counted(count, "copy_texture");
                copied.must();
                let (count, copied) =
                    allocations(|| batch.copy_texture_to_buffer(device, &into_buffer));
                counted(count, "copy_texture_to_buffer");
                copied.must();
                let (count, filled) = allocations(|| batch.fill_buffer(device, &fill));
                counted(count, "fill_buffer");
                filled.must();
                batches.push(batch);
                let (count, refused) =
                    allocations(|| other.device.submit(&mut batches, &[], &mut spent));
                counted(count, "a refused submission");
                assert_eq!(refused, Err(BridgeError::WrongDevice));
                let (count, submitted) =
                    allocations(|| device.submit(&mut batches, &[], &mut spent));
                counted(count, "submit");
                last = submitted.must();
                let done = spent.pop().must();
                let (count, recycled) = allocations(|| frames[0].recycle(done));
                counted(count, "recycle");
                recycled.must();
                let (count, _) = allocations(|| device.completed(queue));
                counted(count, "completed");
                wait_done(&opened, queue, last);
                let device = &opened.device;
                for slot in [slot_a, slot_b, slot_c] {
                    let (count, taken) = allocations(|| match device.try_take(slot) {
                        Ok(ReadOutcome::Ready(borrow)) => borrow.bytes().len(),
                        _ => 0,
                    });
                    counted(count, "try_take and the borrow's death");
                    assert!(taken > 0);
                }
                // The recycled parts are taken again, without being made anew.
                let (count, batch) =
                    allocations(|| device.open_batch(&mut frames[0], BatchKind::Image));
                counted(count, "open_batch after recycle");
                let batch = batch.must();
                let (count, discarded) = allocations(|| frames[0].discard(batch));
                counted(count, "discard");
                discarded.must();
                // A spent batch let go: its parts come home by the box of their pool, and the
                // next opening takes them from it.
                batches.push(device.open_batch(&mut frames[0], BatchKind::Image).must());
                // With a wait towards the other queue, at the last value submitted on it.
                let across = [NativeWait {
                    queue: far,
                    value: device.submitted(far),
                }];
                let (count, value) =
                    allocations(|| device.submit(&mut batches, &across, &mut spent));
                counted(count, "submit with a wait");
                let value = value.must();
                let done = spent.pop().must();
                let (count, ()) = allocations(|| drop(done));
                counted(count, "a spent batch let go");
                wait_done(&opened, queue, value);
                let device = &opened.device;
                let (count, batch) =
                    allocations(|| device.open_batch(&mut frames[0], BatchKind::Image));
                counted(count, "open_batch after the return by the box");
                frames[0].discard(batch.must()).must();
                // Parts let go in flight, their pool dead, on the other queue, which the GPU holds:
                // into the guard of the device; a service point reads it empty, then holding them.
                let (count, ()) = allocations(|| device.pool_home().serve_guard());
                counted(count, "the service of an empty guard");
                let mut lone = device.create_pool(far).must();
                let batch = device.open_batch(&mut lone, BatchKind::Image).must();
                let held = batch.hold_on_gpu(device);
                batches.push(batch);
                let value = device.submit(&mut batches, &[], &mut spent).must();
                let parted = spent.pop().must();
                drop(lone);
                let (count, ()) = allocations(|| drop(parted));
                counted(count, "parts let go in flight, into the guard");
                let (count, ()) = allocations(|| device.pool_home().serve_guard());
                counted(count, "the service of a guard whose parts wait");
                // The service points of the epochs, the GPU held on the other queue: each closes
                // an epoch whose snapshot waits; past the entries of the ring, it is full, and
                // the service tries to make room before the closure.
                let mut full = false;
                for _ in 0..=options(api).snapshots.get() {
                    let (count, report) = allocations(|| opened.service.service(&opened.device));
                    counted(count, "a service point whose snapshots wait");
                    full = report.must().snapshots_full;
                }
                assert!(full, "{api:?}: the ring of snapshots never filled");
                held.setSignaledValue(1);
                wait_done(&opened, far, value);
                // Given back, off the count: what Metal does as it lets its objects go is its own.
                opened.device.pool_home().serve_guard();
                // The GPU caught up: one service point lets go of every snapshot.
                let (count, report) = allocations(|| opened.service.service(&opened.device));
                counted(count, "a service point that lets go of the snapshots");
                let report = report.must();
                // The epoch just closed is two below the current one, and reached.
                assert!(report.advanced, "{api:?}");
                assert_eq!(report.reached + 2, report.epoch, "{api:?}");
            }
            assert!(last > 0);
        }
    }

    /// `opening_cost_follows_the_objects_made` (§6, §10 invariant 5; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9 (b), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): the time of an opening then a
    /// closing of a device whose `gpu.objects.*` are at their defaults is no more than that of a
    /// device whose `gpu.objects.*` are at their low bound, past the noise of DEC-103 (twice the
    /// larger interquartile range of the series) and one allowance alone: the flat table of the
    /// native objects, its places of 16 bytes written (a word and an empty object) and its arrays
    /// at zero (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6 (a) and (c), DEC-306). The allowance is measured, in turn with
    /// the openings: the making and closing of a table of as many places as it holds more at the
    /// defaults (the opening at the low bound makes its own table inside its own time). The series
    /// take their turns one round at a time, in an order that turns from one round to the next,
    /// each term first, second and third in as many rounds, after one round uncounted that pays
    /// what a first opening of the process pays alone; the test compares the median of the margin
    /// of each round (its opening at the defaults less its opening at the low bound and its
    /// allowance), so that a load of the machine that comes and goes weighs on the three terms of
    /// a round alike. Anything else that follows the capacity, out of the table, still fails: the
    /// capacity is a reserve of names, never made. A cost added inside the table is excused here
    /// with it: openings made one after another in one process pay for the arrays at zero too
    /// (measured in `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), so the allowance cannot be the places
    /// alone; the measure of the layer (`t3dd_gpu_metal`, `tests/opening_cost.rs`), each opening
    /// the first of a fresh process, excuses the places alone. The medians and the ranges are
    /// said, for the report. Run in the step `bridge-alloc` of `tools/check.sh`, without debug
    /// assertions, as a game shipped. Faults seen failing: at the chunks of the table before it
    /// was flat, every chunk of the table made at the opening; flat, an array more that follows
    /// the capacity, written at the opening out of the table; the words of the sets of declared
    /// resources written at zero by the bridge (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), past the noise of the moment.
    #[test]
    #[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
    fn opening_cost_follows_the_objects_made() {
        /// The terms of a round, whose order turns from one round to the next: the opening at the
        /// low bound, the opening at the defaults, the allowance.
        const TERMS: usize = 3;
        /// The rounds counted, a multiple of the terms, so that each term comes first, second and
        /// third in as many rounds.
        const ROUNDS: usize = 7 * TERMS;
        /// The low bound of each of `gpu.objects.*` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9).
        const LOW_BOUND: usize = 64;
        /// The snapshots of the epochs of the table timed for the allowance: any count, the table
        /// names none.
        const SNAPSHOTS_OF_A_TABLE: usize = 8;
        /// The defaults of `gpu.objects.max_pipelines` and `.max_accels` (§9).
        const DEFAULT_PIPELINES: usize = 65_536;
        /// The default of `gpu.objects.max_heaps`, the budget over the size of a block: the
        /// blocks of a budget, `gpu.heap.blocks_per_budget` at its default (§9).
        const DEFAULT_HEAPS: usize = 64;
        if cfg!(debug_assertions) {
            eprintln!(
                "skipped: objc2 checks every message under debug assertions, which allocates"
            );
            return;
        }
        let Some(adapter) = adapter() else {
            return;
        };
        // The defaults of buffers and textures: the cases of the table of resources, the device's
        // limit when the budget allows it (§9).
        let resources = adapter.resource_slots as usize;
        let defaults = OpenOptions {
            max_buffers: resources,
            max_textures: resources,
            max_pipelines: DEFAULT_PIPELINES,
            max_accels: DEFAULT_PIPELINES,
            max_heaps: DEFAULT_HEAPS,
            ..options(ApiPath::Metal3)
        };
        let low = OpenOptions {
            max_buffers: LOW_BOUND,
            max_textures: LOW_BOUND,
            max_pipelines: LOW_BOUND,
            max_accels: LOW_BOUND,
            max_heaps: LOW_BOUND,
            ..options(ApiPath::Metal3)
        };
        let timed = |options: &OpenOptions| {
            let began = std::time::Instant::now();
            drop(open(adapter.registry_id, options).must());
            began.elapsed()
        };
        let places = |options: &OpenOptions| ObjectCounts::new(options).capacity().must();
        let more_places = places(&defaults) - places(&low);
        let table_epochs = crate::epoch::tests::epochs(1, SNAPSHOTS_OF_A_TABLE);
        let allowance = || {
            let began = std::time::Instant::now();
            let table: NativeTable<NativeObject> =
                NativeTable::new(Arc::clone(&table_epochs), more_places).must();
            drop(core::hint::black_box(table));
            began.elapsed()
        };
        let term = |which: usize| match which {
            0 => timed(&low),
            1 => timed(&defaults),
            _ => allowance(),
        };
        // One round uncounted: what the first opening of a process pays, once, is no capacity's.
        for which in 0..TERMS {
            term(which);
        }
        let mut series: [Vec<Duration>; TERMS] = core::array::from_fn(|_| Vec::new());
        let mut margins = Vec::new();
        // Signed, in nanoseconds: a round whose opening at the defaults costs less than the other
        // two is a margin below zero.
        let nanos = |time: Duration| i128::try_from(time.as_nanos()).must();
        for round in 0..ROUNDS {
            let mut times = [Duration::ZERO; TERMS];
            for turn in 0..TERMS {
                let which = (round + turn) % TERMS;
                times[which] = term(which);
            }
            let [low_time, default_time, allowance_time] = times;
            margins.push(nanos(default_time) - nanos(low_time) - nanos(allowance_time));
            for (kept, time) in series.iter_mut().zip(times) {
                kept.push(time);
            }
        }
        // The median and the interquartile range of a series.
        let spread = |times: &mut Vec<Duration>| {
            times.sort_unstable();
            let quartile = |part: usize| times[(ROUNDS - 1) * part / 4];
            (quartile(2), quartile(3).saturating_sub(quartile(1)))
        };
        let [low_times, default_times, allowance_times] = &mut series;
        let (low_median, low_range) = spread(low_times);
        let (default_median, default_range) = spread(default_times);
        let (allowance_median, allowance_range) = spread(allowance_times);
        let noise = 2 * low_range.max(default_range).max(allowance_range);
        margins.sort_unstable();
        let margin = margins[(ROUNDS - 1) / 2];
        eprintln!(
            "an opening and a closing: {default_median:?} at the defaults (range \
             {default_range:?}), {low_median:?} at the low bound (range {low_range:?}); the \
             allowance, a table of {more_places} places made and closed, {allowance_median:?} \
             (range {allowance_range:?}); the median margin of a round {margin} ns; noise \
             {noise:?}"
        );
        assert!(
            margin <= nanos(noise),
            "the opening follows the capacity: a margin of {margin} ns a round past the noise \
             {noise:?} ({default_median:?} against {low_median:?} and the allowance \
             {allowance_median:?})"
        );
    }

    /// The bounded wait by slices blocks only the bound thread, as the wait does: a watcher moved
    /// to another thread after its binding is refused there.
    #[test]
    fn the_wait_by_slices_is_the_bound_thread_s() {
        let Some(opened) = metal3() else {
            return;
        };
        let OpenedDevice {
            device, watcher, ..
        } = opened;
        let queue = device.queue(0).must();
        watcher.bind_to_this_thread().must();
        assert_eq!(watcher.wait_slice(queue, 0, Duration::ZERO), Ok(true));
        let elsewhere = std::thread::spawn(move || watcher.wait_slice(queue, 0, Duration::ZERO));
        assert_eq!(elsewhere.join().must(), Err(BridgeError::NotWatchThread));
    }

    /// A slice shorter than a millisecond still waits: the native wait counts whole milliseconds,
    /// and a slice of 0.5 ms truncated to 0 ms would return at once, a core spinning at the end of
    /// each wait run out. Fault seen failing: the slice truncated to its whole milliseconds.
    #[test]
    fn a_slice_under_a_millisecond_still_waits() {
        let Some(opened) = metal3() else {
            return;
        };
        let OpenedDevice {
            device, watcher, ..
        } = opened;
        let queue = device.queue(0).must();
        watcher.bind_to_this_thread().must();
        let slice = Duration::from_micros(500);
        let start = Instant::now();
        // A value the queue never reaches: the wait runs out.
        assert_eq!(watcher.wait_slice(queue, u64::MAX, slice), Ok(false));
        let waited = start.elapsed();
        assert!(
            waited >= slice,
            "a slice of {slice:?} waited only {waited:?}"
        );
    }

    /// A batch is held once: a second hold of the same batch panics, its first hold kept, so that
    /// no wait of Metal 4 stays posed on the queue without the hold that ends it. Fault seen
    /// failing: the assertion taken off, the second hold is given.
    #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
    #[test]
    fn a_batch_is_held_once() {
        let Some(opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let (_, _pool, mut batch) = image_batch(device);
        let first = batch.hold_until_released(device).must();
        let second = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            batch.hold_until_released(device)
        }));
        assert!(
            second.is_err(),
            "a second hold of the same batch is refused"
        );
        first.release();
    }

    /// P53: a copy between a buffer and a texture keeps its layout: the offset and the bytes of a
    /// row multiples of the pixel, the row at most a pixel times the largest side; the readback
    /// slots are spaced by `READBACK_SLOT_ALIGNMENT`, which takes any format admitted.
    #[test]
    fn copies_between_buffer_and_texture_keep_their_layout() {
        assert_eq!(READBACK_SLOT_ALIGNMENT, 16);
        let Some(mut opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let texture = target(device, TextureUsage::COPY_DESTINATION);
        // Room for the longest row refused below: its refusal is the layout's, not the range's.
        let longest = 4 * u64::from(device.largest_texture_side());
        let rows = device
            .create_buffer(&BufferDesc {
                bytes: (longest + 4) * u64::from(SIDE),
                kind: MemoryKind::Device,
                usage: BufferUsage::COPY_SOURCE,
                upload_ring: false,
            })
            .must();
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        let (_, room) = device
            .readback_slots()
            .range_of(device.readback_slot(1).must())
            .must();
        assert!(room.is_multiple_of(READBACK_SLOT_ALIGNMENT));
        let (_, mut pool, mut batch) = image_batch(device);
        let row = u64::from(SIDE) * 4;
        let copy = |source_offset, bytes_per_row| BufferToTexture {
            source: rows,
            source_offset,
            bytes_per_row,
            destination: texture,
            origin: [0, 0],
            extent: [SIDE, SIDE],
        };
        for (offset, pitch) in [(2, row), (0, row + 2), (0, longest + 4)] {
            assert_eq!(
                batch.copy_buffer_to_texture(device, &copy(offset, pitch)),
                Err(BridgeError::OutOfBounds),
                "{offset} {pitch}"
            );
        }
        assert_eq!(batch.copy_buffer_to_texture(device, &copy(4, row)), Ok(()));
        pool.discard(batch).must();
    }

    /// Invariant 2: a texture the processor writes for upload is never the destination of a copy;
    /// one private to the GPU is.
    #[test]
    fn an_upload_texture_is_never_a_destination() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let usage = TextureUsage::COPY_DESTINATION.with(TextureUsage::SHADER_READ);
        let texture = |kind| device.create_texture(&texture_desc(usage, kind)).must();
        let (upload, private) = (texture(MemoryKind::Upload), texture(MemoryKind::Device));
        let rows = buffer(device, MemoryKind::Device, BufferUsage::COPY_SOURCE);
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        let (_, mut pool, mut batch) = image_batch(device);
        let copy = |destination| BufferToTexture {
            source: rows,
            source_offset: 0,
            bytes_per_row: u64::from(SIDE) * 4,
            destination,
            origin: [0, 0],
            extent: [SIDE, SIDE],
        };
        assert_eq!(
            batch.copy_buffer_to_texture(device, &copy(upload)),
            Err(BridgeError::UsageMismatch)
        );
        assert_eq!(batch.copy_buffer_to_texture(device, &copy(private)), Ok(()));
        pool.discard(batch).must();
    }

    /// A case past the table of resources is refused, never written.
    #[test]
    fn a_case_past_the_table_is_refused() {
        let Some(opened) = metal3() else {
            return;
        };
        let bind = opened.device.bind_table();
        let cases = options(ApiPath::Metal3).table_cases;
        assert_eq!(
            bind.resources.write(cases, 0),
            Err(BridgeError::OutOfBounds)
        );
        assert_eq!(bind.resources.write(cases - 1, bind.neutral()), Ok(()));
    }

    /// `own_allocation_is_named_from_the_next_image` (P180): a resource of its own allocation is
    /// not ready, and a batch that names it is refused (`gpu.not_resident_yet`), until the service
    /// point that commits the residency set with it; a placed one is ready at once.
    #[test]
    fn own_allocation_is_named_from_the_next_image() {
        let Some(mut opened) = metal3() else {
            return;
        };
        let usage = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
        let (from, to) = (
            buffer(&opened.device, MemoryKind::Device, usage),
            buffer(&opened.device, MemoryKind::Device, usage),
        );
        let heap = opened.device.create_heap(&TEST_HEAP).must();
        let mut creator = opened.service.make_resident(&opened.device, heap).must();
        let placed = opened
            .device
            .place_buffer(&mut creator, &buffer_desc(MemoryKind::Device, usage), 0)
            .must();
        assert_eq!(opened.device.is_ready(placed), Ok(true));
        assert_eq!(opened.device.is_ready(from), Ok(false));
        let copy = whole_copy(from, to);
        let (_, mut pool, mut batch) = image_batch(&opened.device);
        assert_eq!(
            batch.copy_buffer(&opened.device, &copy),
            Err(BridgeError::NotResidentYet)
        );
        pool.discard(batch).must();
        opened.service.service(&opened.device).must();
        assert_eq!(opened.device.is_ready(from), Ok(true));
        let mut batch = opened.device.open_batch(&mut pool, BatchKind::Image).must();
        assert_eq!(batch.copy_buffer(&opened.device, &copy), Ok(()));
        pool.discard(batch).must();
        // Retired, it is not ready any more: no batch names it.
        opened.device.retire(from).must();
        assert_eq!(opened.device.is_ready(from), Err(BridgeError::NotLive));
    }

    /// `metal3_wait_buffer_holds_the_next_batch` (P74, F18): the waits of a submission are given at
    /// `submit`: the batches submitted on queue 1, waiting for queue 0, whose batch the GPU holds,
    /// do not end before it, two batches in one submission, one value; let go, they end. On each
    /// path (Metal 3: the command buffer of the waits, committed first).
    #[test]
    fn metal3_wait_buffer_holds_the_next_batch() {
        for (_, api) in paths() {
            let opened = open_on(api);
            let device = &opened.device;
            let (first, second) = (device.queue(0).must(), device.queue(1).must());
            let mut pool_a = device.create_pool(first).must();
            let (mut pool_b, mut pool_c) = (
                device.create_pool(second).must(),
                device.create_pool(second).must(),
            );
            let held_batch = device.open_batch(&mut pool_a, BatchKind::Image).must();
            let held = held_batch.hold_on_gpu(device);
            let before = send(device, held_batch, &[]);
            let mut batches = vec![
                device.open_batch(&mut pool_b, BatchKind::Image).must(),
                device.open_batch(&mut pool_c, BatchKind::Image).must(),
            ];
            let mut spent = Vec::with_capacity(2);
            let wait = NativeWait {
                queue: first,
                value: before.value,
            };
            let after = device.submit(&mut batches, &[wait], &mut spent).must();
            assert!(batches.is_empty());
            assert_eq!(spent.len(), 2);
            // Queue 0 is held: queue 1 waits for it, whatever the time.
            assert!(device.completed(second) < after, "{api:?}");
            held.setSignaledValue(1);
            wait_done(&opened, second, after);
            // The order the GPU keeps is of the events: queue 1 ended after the value of queue 0
            // was signalled. Under Metal 4, `completed` waits too for the feedback of queue 0's
            // commit, which comes back on its own time: not part of the promise.
            assert!(
                opened.device.completed_parts(first).0 >= before.value,
                "{api:?}"
            );
            // The feedback of queue 0's commit still comes back, on its own time.
            wait_done(&opened, first, before.value);
            let spent_c = spent.pop().must();
            pool_c.recycle(spent_c).must();
            pool_b.recycle(spent.pop().must()).must();
            pool_a.recycle(before.spent).must();
        }
    }

    /// The last batch of a submission signals its value, never an earlier one (F18): two batches
    /// in one submission, the second held on the GPU; the value is not reached while it is held,
    /// whatever the time. Metal 3 only: there the hold is in the second batch's own command
    /// buffer, where under Metal 4 it is the queue's and holds both.
    #[test]
    fn the_last_batch_of_a_submission_signals() {
        let Some(opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let queue = device.queue(0).must();
        let (mut pool_a, mut pool_b) = (
            device.create_pool(queue).must(),
            device.create_pool(queue).must(),
        );
        let first = device.open_batch(&mut pool_a, BatchKind::Image).must();
        let second = device.open_batch(&mut pool_b, BatchKind::Image).must();
        let held = second.hold_on_gpu(device);
        let mut batches = vec![first, second];
        let mut spent = Vec::with_capacity(2);
        let value = device.submit(&mut batches, &[], &mut spent).must();
        // The first batch is free to end; were the value its, it would be reached.
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_millis(100) {
            assert!(
                device.completed(queue) < value,
                "the value came before the last batch"
            );
            std::thread::yield_now();
        }
        held.setSignaledValue(1);
        wait_done(&opened, queue, value);
        pool_b.recycle(spent.pop().must()).must();
        pool_a.recycle(spent.pop().must()).must();
    }

    /// A device of the Metal 4 path, or `None`, said, on a machine whose adapter does not take it.
    fn metal4() -> Option<OpenedDevice> {
        metal4_adapter().map(|adapter| open(adapter, &options(ApiPath::Metal4)).must())
    }

    /// `metal4_reopen_while_feedback_is_held` (§3.10, P38, P209): a thousand rounds under Metal 4.
    /// The block of the commit feedback, held by the test, holds the thread Metal calls it on at
    /// the very instant its mark turns visible; meanwhile the test reopens the parts by
    /// `open_batch` (the allocator reset, the command buffer begun again) and sends them again,
    /// which sets the block again on options Metal may still be emptying; then it lets the block
    /// go, and the feedback of that next commit comes. Every round: the block never let go by the
    /// bound of a fault (it would be, were it called under the allocator's lock), one set of
    /// parts, as many calls of the block as settings.
    #[test]
    fn metal4_reopen_while_feedback_is_held() {
        use core::sync::atomic::Ordering::SeqCst;
        /// The rounds of the test.
        const ROUNDS: u64 = 1000;
        let Some(opened) = metal4() else {
            return;
        };
        let device = &opened.device;
        let queue = device.queue(0).must();
        let mut pool = device.create_pool(queue).must();
        let hold = &device
            .timelines()
            .mark(queue, pool.place_index().must())
            .must()
            .hold;
        hold.armed.store(true, SeqCst);
        let batch = device.open_batch(&mut pool, BatchKind::Image).must();
        pool.recycle(send(device, batch, &[]).spent).must();
        for round in 1..=ROUNDS {
            wait_until("the feedback never came", || {
                hold.entered.load(SeqCst) >= round
            });
            assert_eq!(
                device.timelines().feedback_counts(queue),
                (round, round),
                "the block called once per setting"
            );
            // The thread of Metal held in the block: reopened, and sent again.
            let batch = device.open_batch(&mut pool, BatchKind::Image).must();
            pool.recycle(send(device, batch, &[]).spent).must();
            hold.reopened.store(round, SeqCst);
            assert!(!hold.let_go.load(SeqCst), "the block let go, round {round}");
            assert_eq!(pool.sets_made(), 1, "a second set of parts");
        }
        hold.armed.store(false, SeqCst);
        hold.reopened.store(u64::MAX, SeqCst);
        wait_until("the last feedback never came", || pool.is_free());
        assert!(!hold.let_go.load(SeqCst), "the block let go");
        assert_eq!(
            device.timelines().feedback_counts(queue),
            (ROUNDS + 1, ROUNDS + 1)
        );
    }

    /// `feedback_block_is_called_once_per_commit` (§3.10, P209): under Metal 4, a thousand commits
    /// of the same parts, each awaited: after the k-th, the block was set k times and called k
    /// times, never k + 1, since Metal empties the blocks of an options object when it commits it.
    /// Every hundredth round, a submission refused (the token held) sets no block.
    #[test]
    fn feedback_block_is_called_once_per_commit() {
        /// The commits of the test, and how often one is refused.
        const COMMITS: u64 = 1000;
        const REFUSED_EVERY: u64 = 100;
        let Some(opened) = metal4() else {
            return;
        };
        let device = &opened.device;
        let queue = device.queue(0).must();
        let mut pool = device.create_pool(queue).must();
        let mut batches = Vec::with_capacity(1);
        let mut spent = Vec::with_capacity(1);
        for commit in 1..=COMMITS {
            batches.push(device.open_batch(&mut pool, BatchKind::Image).must());
            if commit % REFUSED_EVERY == 0 {
                let held = device.timelines().take_token(queue).must();
                assert_eq!(
                    device.submit(&mut batches, &[], &mut spent),
                    Err(BridgeError::QueueBusy)
                );
                drop(held);
            }
            device.submit(&mut batches, &[], &mut spent).must();
            pool.recycle(spent.pop().must()).must();
            wait_until("the feedback never came", || pool.is_free());
            assert_eq!(
                device.timelines().feedback_counts(queue),
                (commit, commit),
                "settings and calls of the block after commit {commit}"
            );
        }
    }

    /// `parts_let_go_before_their_feedback_come_back_at_the_service_point` (§3.10, P4): under
    /// Metal 4, the parts of a spent batch whose pool is dead, let go once the queue's event
    /// reached their value (set from the processor while the GPU is held) but before the feedback
    /// of their commit came, are held by the guard of the device: their command buffer and their
    /// allocator alive, counted once as a set let go in flight, nothing kept until the end of the
    /// process, their place held (no new pool takes it), and still held after a service point,
    /// since the value reached does not say Metal is done with them. The GPU let go and the
    /// feedback come, their place is still held until the next service point, which gives them
    /// back: their objects go, and a new pool takes their place again.
    #[test]
    fn parts_let_go_before_their_feedback_come_back_at_the_service_point() {
        let Some(mut opened) = metal4() else {
            return;
        };
        let device = &opened.device;
        let (queue, pool, batch) = image_batch(device);
        let place = pool.place_index().must();
        let held = batch.hold_on_gpu(device);
        let Sent { value, spent } = send(device, batch, &[]);
        let watched = spent.watch();
        drop(pool);
        device.events().event(queue).must().setSignaledValue(value);
        let sets = device.pool_counts().dropped_in_flight;
        let commands = crate::encode::commands_kept_on_this_thread();
        assert_eq!(
            kept_by(|| drop(spent)),
            0,
            "kept until the end of the process"
        );
        assert_eq!(
            (
                device.pool_counts().dropped_in_flight - sets,
                crate::encode::commands_kept_on_this_thread() - commands
            ),
            (1, 0),
            "held by the guard, counted once"
        );
        let other = device.create_pool(queue).must();
        assert_ne!(other.place_index(), Some(place), "the place given away");
        drop(other);
        opened.service.service(&opened.device).must();
        assert!(
            watched.iter().all(|object| object.load().is_some()),
            "given back before the feedback of their commit"
        );
        held.setSignaledValue(1);
        wait_done(&opened, queue, value);
        let device = &opened.device;
        let other = device.create_pool(queue).must();
        assert_ne!(
            other.place_index(),
            Some(place),
            "the place given away before the service point"
        );
        drop(other);
        opened.service.service(&opened.device).must();
        for object in &watched {
            assert_gone(object, ApiPath::Metal4);
        }
        assert_eq!(
            opened.device.create_pool(queue).must().place_index(),
            Some(place),
            "the place given back with the parts"
        );
    }

    /// The first queue of `device` and a background pool on it, the delay of the feedback block
    /// of the pool's place armed: the marks of the queue, that place, and a background batch
    /// opened from the pool.
    fn armed_background(
        device: &BridgeDevice,
    ) -> (
        NativeQueue,
        crate::pool::BackgroundPool,
        crate::queue::FeedbackMarks,
        usize,
        NativeBatch,
    ) {
        let queue = device.queue(0).must();
        let mut pool = device.take_background_pool(queue).must();
        let marks = device.timelines().marks(queue).must();
        let place = pool.place_index().must();
        marks[place].delay.armed.store(true, Ordering::SeqCst);
        let batch = device.open_batch(&mut pool, BatchKind::Background).must();
        (queue, pool, marks, place, batch)
    }

    /// `close_waits_for_the_commit_feedback` (F3, §3.10): under Metal 4, a device
    /// destroyed just after a commit of a pool it holds (on its way back) waits, within its one
    /// wait, for the feedback of that commit, not for the value alone: the parts are then given
    /// back, nothing kept. The block of the feedback is delayed, before it writes its mark, until
    /// the thread that lets it go sees the wait of the destruction read that mark awaited: no
    /// delay decides.
    #[test]
    fn close_waits_for_the_commit_feedback() {
        use core::sync::atomic::Ordering::SeqCst;
        let Some(opened) = metal4() else {
            return;
        };
        let device = &opened.device;
        let (_, mut pool, marks, place, batch) = armed_background(device);
        pool.recycle(send(device, batch, &[]).spent).must();
        // To the way back of the device: the parts die with it.
        drop(pool);
        let OpenedDevice {
            device,
            watcher,
            service,
        } = opened;
        let letting_go = std::thread::spawn(move || {
            let delay = &marks[place].delay;
            // Until the wait of the destruction read the mark awaited; the delay only bounds a
            // failure.
            let start = std::time::Instant::now();
            while !delay.seen_awaited.load(SeqCst) && start.elapsed() < FAULT_DELAY {
                std::thread::yield_now();
            }
            delay.let_go.store(true, SeqCst);
            delay.seen_awaited.load(SeqCst)
        });
        let commands = crate::encode::commands_kept_on_this_thread();
        let kept = kept_by(|| drop(device));
        drop(watcher);
        assert_eq!(
            (
                kept,
                crate::encode::commands_kept_on_this_thread() - commands
            ),
            (0, 0),
            "kept by a close the feedback came within"
        );
        assert!(
            letting_go.join().must(),
            "the close never awaited the feedback"
        );
        drop(service);
    }

    /// `metal4_completion_waits_for_the_commit_feedback` (P38; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// line 6): under Metal 4, the return of a commit held by the test, the event reaches the value
    /// and `completed` stays under it, the parts awaited by the watcher; the return let go, it
    /// rejoins the value and rings the bell of the watcher, asleep on it. Then a return of a
    /// commit that is not the last of its submission (a present between two) raises nothing.
    /// Faults seen failing: the floor ignored, `completed` reaches the value with the event; every
    /// return raising the floor, the floor passes the value of a commit not the last.
    #[test]
    fn metal4_completion_waits_for_the_commit_feedback() {
        use core::sync::atomic::Ordering::SeqCst;
        let Some(opened) = metal4() else {
            return;
        };
        let device = &opened.device;
        let (queue, mut pool, marks, place, batch) = armed_background(device);
        let sent = send(device, batch, &[]);
        let value = sent.value;
        let start = std::time::Instant::now();
        while device.completed_parts(queue).0 < value {
            assert!(
                start.elapsed() < FAULT_DELAY,
                "the GPU never reached {value}"
            );
            std::thread::yield_now();
        }
        assert!(
            device.completed(queue) < value,
            "not done while its return is held"
        );
        // The watcher awaits it, reads the floor again, then sleeps on its bell.
        opened.watcher.bind_to_this_thread().must();
        device.await_return(queue, value);
        assert!(device.completed_parts(queue).1 < value);
        let letting_go = {
            let marks = Arc::clone(&marks);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                marks[place].delay.let_go.store(true, SeqCst);
            })
        };
        assert_eq!(
            opened.watcher.wait(FAULT_DELAY),
            Ok(crate::WakeOutcome::Rung),
            "the return rings the watcher"
        );
        letting_go.join().must();
        device.await_return(queue, u64::MAX);
        assert!(device.completed(queue) >= value, "done at its return");
        pool.recycle(sent.spent).must();
        // A commit before a present, not the last of its submission: its return raises nothing.
        let floor = device.completed_parts(queue).1;
        let other = (0..marks.len()).find(|index| *index != place).must();
        marks[other].arm(value + 10, false);
        crate::queue::feedback_block_work(&marks, other);
        assert_eq!(device.completed_parts(queue).1, floor, "the floor kept");
        marks[other].arm(value + 10, true);
        crate::queue::feedback_block_work(&marks, other);
        assert_eq!(
            device.completed_parts(queue).1,
            value + 10,
            "the last raises it"
        );
    }

    /// `close_past_its_deadline_keeps_what_awaits_feedback` (F3, P4, §3.10): under Metal 4, a
    /// device destroyed while the GPU holds a commit past the test's short deadline keeps what
    /// awaits the feedback of that commit: the parts of a pool that outlives the device, let go
    /// after it, keep their allocator, their command buffer, their argument tables, their options
    /// and their block,
    /// counted among the objects kept at close on the test's thread, never as parts let go in
    /// flight.
    #[test]
    fn close_past_its_deadline_keeps_what_awaits_feedback() {
        /// What the parts keep: the allocator, the command buffer, the options and the block, and
        /// the two argument tables the commands took snapshots of (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` amendment
        /// 62 line 3 (c)).
        const PARTS_OBJECTS: u64 = (crate::encode::METAL4_COMMAND_OBJECTS
            + crate::encode::FEEDBACK_OBJECTS
            + crate::argument_table::ARGUMENT_TABLES) as u64;
        let Some(adapter) = metal4_adapter() else {
            return;
        };
        let short = OpenOptions {
            close_wait: Duration::ZERO,
            ..options(ApiPath::Metal4)
        };
        let opened = open(adapter, &short).must();
        let device = &opened.device;
        let (_, mut pool, batch) = image_batch(device);
        let in_flight = device.pool_home().in_flight_parts();
        let held = batch.hold_on_gpu(device);
        pool.recycle(send(device, batch, &[]).spent).must();
        assert!(kept_by(|| drop(opened)) > 0, "the device kept nothing");
        let commands = crate::encode::commands_kept_on_this_thread();
        assert_eq!(
            kept_by(|| drop(pool)),
            PARTS_OBJECTS,
            "the parts awaiting their feedback, counted at close"
        );
        assert_eq!(crate::encode::commands_kept_on_this_thread() - commands, 1);
        assert_eq!(in_flight.sets(), 0, "a close counted as a fault");
        held.setSignaledValue(1);
        // Nothing written says a queue of Metal 4 retains the event it waits on, and the device
        // that would await it is gone: the event is kept.
        let _kept = objc2::rc::Retained::into_raw(held);
    }

    /// `pool_let_go_with_a_batch_open_keeps_its_place` (§3.10, P209): under Metal 4, a pool let go
    /// while a batch of it is open leaves its place to no other pool while those parts live, so
    /// that no other parts arm its mark; once the parts are sent, done and let go, the place is
    /// given back.
    #[test]
    fn pool_let_go_with_a_batch_open_keeps_its_place() {
        let Some(opened) = metal4() else {
            return;
        };
        let device = &opened.device;
        let (queue, pool, orphan) = image_batch(device);
        let place = pool.place_index().must();
        drop(pool);
        let other = device.create_pool(queue).must();
        assert_ne!(
            other.place_index(),
            Some(place),
            "the place of parts alive given to another pool"
        );
        let Sent { value, spent } = send(device, orphan, &[]);
        wait_done(&opened, queue, value);
        drop(spent);
        let again = device.create_pool(queue).must();
        assert_eq!(
            again.place_index(),
            Some(place),
            "given back with the last parts"
        );
    }

    /// `metal4_parts_reopen_only_after_their_commit_feedback` (§3.10, P38): under Metal 4, two
    /// pools of one queue, a batch of each, the first held on the GPU, both sent by one
    /// submission. The test sets the value of that submission on the queue's event from the
    /// processor while the GPU is held: the value is reached, the feedback has not come, so
    /// neither pool is free nor opens. The GPU let go, both become free and reopen their own
    /// parts, the second by the mark of the first, whose options the commit took.
    #[test]
    fn metal4_parts_reopen_only_after_their_commit_feedback() {
        let Some(opened) = metal4() else {
            return;
        };
        let device = &opened.device;
        let queue = device.queue(0).must();
        let mut pools = [
            device.create_pool(queue).must(),
            device.create_pool(queue).must(),
        ];
        let [first, second] = &mut pools;
        let mut batches = vec![
            device.open_batch(first, BatchKind::Image).must(),
            device.open_batch(second, BatchKind::Image).must(),
        ];
        let held = batches[0].hold_on_gpu(device);
        let mut spent = Vec::with_capacity(batches.len());
        let value = device.submit(&mut batches, &[], &mut spent).must();
        for (pool, done) in pools.iter_mut().zip(spent) {
            pool.recycle(done).must();
        }
        // The value reached on the queue's event, as by the GPU; the GPU still held: the queue is
        // not done for the layer before the feedback (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6).
        device.events().event(queue).must().setSignaledValue(value);
        assert!(device.completed_parts(queue).0 >= value);
        assert!(device.completed(queue) < value);
        for pool in &mut pools {
            assert!(!pool.is_free(), "free before the feedback of its commit");
            assert_eq!(
                device.open_batch(pool, BatchKind::Image).err(),
                Some(BridgeError::PoolBusy)
            );
        }
        held.setSignaledValue(1);
        for pool in &mut pools {
            wait_until("the feedback never came", || pool.is_free());
            let batch = device.open_batch(pool, BatchKind::Image).must();
            assert_eq!(pool.sets_made(), 1, "its own parts, reopened");
            pool.discard(batch).must();
        }
        assert_eq!(device.timelines().feedback_counts(queue), (1, 1));
    }

    /// `single_commit_per_submission` (F18, §3.11): under Metal 4, the batches of a submission
    /// that presents nothing go to the queue by one commit, more batches than one worker holds;
    /// the value the submission signals is reached.
    #[test]
    fn single_commit_per_submission() {
        let Some(opened) = metal4() else {
            return;
        };
        let device = &opened.device;
        let queue = device.queue(0).must();
        let mut pools: Vec<CommandPool> =
            (0..3).map(|_| device.create_pool(queue).must()).collect();
        let mut batches: Vec<NativeBatch> = pools
            .iter_mut()
            .map(|pool| device.open_batch(pool, BatchKind::Image).must())
            .collect();
        let mut spent = Vec::with_capacity(batches.len());
        let before = device.timelines().commits(queue);
        let value = device.submit(&mut batches, &[], &mut spent).must();
        assert_eq!(
            device.timelines().commits(queue) - before,
            1,
            "one commit for the three batches"
        );
        wait_done(&opened, queue, value);
        for (pool, done) in pools.iter_mut().zip(spent) {
            pool.recycle(done).must();
        }
    }

    /// `submission_array_never_grows_in_an_image` (F18, §3.11): under Metal 4, the array of the
    /// token is reserved at the opening, at the bound of the pools of its queue, and its capacity
    /// changes neither through a thousand images nor through creations of pools, the token home or
    /// held. Pools let go under their open batches, and replaced, give exactly as many open
    /// batches as places left free, each of its own place: the parts of each hold its place, so
    /// the creation past the places is refused (`gpu.table_full`); the submission of every batch
    /// open, at once, fits in the array, which stays as it was.
    #[test]
    fn submission_array_never_grows_in_an_image() {
        /// The images of the test.
        const IMAGES: usize = 1000;
        /// The places the test leaves free past the pools the reservoirs start with.
        const FREE_PLACES: usize = 4;
        let Some(adapter) = metal4_adapter() else {
            return;
        };
        let sizes = options(ApiPath::Metal4).pools;
        let started = sizes.spare.get() + sizes.background.get();
        let bound = NonZeroUsize::new(started + FREE_PLACES).must();
        let bounded = OpenOptions {
            pools: PoolSizes {
                max_per_queue: bound,
                ..sizes
            },
            ..options(ApiPath::Metal4)
        };
        let opened = open(adapter, &bounded).must();
        let device = &opened.device;
        let queue = device.queue(0).must();
        let places = device.timelines().array_capacity(queue);
        assert!(places >= bound.get(), "reserved at the opening");
        let mut pool = device.create_pool(queue).must();
        let mut batches = Vec::with_capacity(1);
        let mut spent = Vec::with_capacity(1);
        for _ in 0..IMAGES {
            batches.push(device.open_batch(&mut pool, BatchKind::Image).must());
            let value = device.submit(&mut batches, &[], &mut spent).must();
            wait_done(&opened, queue, value);
            pool.recycle(spent.pop().must()).must();
        }
        assert_eq!(
            device.timelines().array_capacity(queue),
            places,
            "through the images"
        );
        drop(pool);
        let held = device.timelines().take_token(queue).must();
        let created = device.create_pool(queue).must();
        drop(held);
        drop(created);
        let created = device.create_pool(queue).must();
        assert_eq!(
            device.timelines().array_capacity(queue),
            places,
            "through the creations"
        );
        drop(created);
        let mut batches = Vec::with_capacity(places + 1);
        let mut taken = Vec::with_capacity(places + 1);
        let refused = loop {
            match device.create_pool(queue) {
                Ok(mut pool) => {
                    taken.push(pool.place_index().must());
                    batches.push(device.open_batch(&mut pool, BatchKind::Image).must());
                }
                Err(refused) => break refused,
            }
            assert!(batches.len() <= places, "more open batches than places");
        };
        assert_eq!(refused, BridgeError::TableFull);
        assert_eq!(
            batches.len(),
            FREE_PLACES,
            "one open batch per place left free"
        );
        taken.sort_unstable();
        taken.dedup();
        assert_eq!(taken.len(), FREE_PLACES, "two open batches on one place");
        let mut spent = Vec::with_capacity(batches.len());
        let value = device.submit(&mut batches, &[], &mut spent).must();
        wait_done(&opened, queue, value);
        assert_eq!(
            device.timelines().array_capacity(queue),
            places,
            "through a submission of every batch open"
        );
    }

    /// A kept form is checked in the guard of the batch that executes it again: one that names
    /// a retired object is stale.
    #[test]
    fn a_kept_form_naming_a_retired_object_is_stale() {
        let Some(opened) = metal3() else {
            return;
        };
        let device = &opened.device;
        let slot = buffer(device, MemoryKind::Device, BufferUsage::COPY_SOURCE);
        let queue = device.queue(0).must();
        let mut pool = device.create_pool(queue).must();
        let batch = device.open_batch(&mut pool, BatchKind::Background).must();
        let kept = batch.keep_objects(device, &[slot]).must();
        assert_eq!(batch.verify_kept(device, &kept), Ok(()));
        device.retire(slot).must();
        assert!(matches!(
            batch.verify_kept(device, &kept),
            Err(KeptVerifyError::Stale(_))
        ));
    }
}
