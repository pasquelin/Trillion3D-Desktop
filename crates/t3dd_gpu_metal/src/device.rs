//! A device of Metal (`docs/design/gpu.md` §3.6, F2, F3): its opening, from the options of the
//! layer to those of the boundary, and the order in which its parts are given back.

use core::any::Any;
use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;

use arc_swap::ArcSwapOption;
use crossbeam_queue::ArrayQueue;
use crossbeam_utils::CachePadded;
use t3dd_gpu::{
    DeviceBackend, DeviceOptions, GpuApiLevel, GpuCapabilities, GpuError, ObjectSizes, QueueMap,
};
use t3dd_metal_bridge as bridge;

use crate::encode_base::{Batches, ReadRings};
use crate::memory::UploadRegion;
use crate::table::{ObjectTable, widen};
use crate::watch::Watch;

/// The tag the next device opened carries in its slots: two devices never share one.
static NEXT_DEVICE: AtomicU32 = AtomicU32::new(1);

/// The default of `gpu.watch.metal_slice_us` (§9), in microseconds, which the rule of
/// `gpu.device.metal_close_step_us` takes, until the layer declares the two settings and the
/// options of the opening carry them: `gpu-metal-accords` declares them (`docs/design/gpu.md`
/// amendment 20 line 11). It goes then; nothing else changes.
pub(crate) const SLICE_US_UNTIL_DECLARED: u64 = 1_000;

/// Fixed (structure): the boundary opens a ring of readback slots with the device, at rank 0; the
/// layer makes every ring it reads by `create_readback_ring` and never names that one, so it takes
/// the smallest the boundary accepts: one slot of one byte, rounded up by the boundary to its step.
const OPENING_RING_SLOTS: usize = 1;
/// Fixed (structure): see [`OPENING_RING_SLOTS`].
const OPENING_RING_SLOT_BYTES: u64 = 1;
/// Fixed (structure): the one ring of the opening of the boundary.
const OPENING_RINGS: usize = 1;

/// A device of Metal opened. Its fields are given back in their order: what names the objects
/// of the boundary first (the batches, the objects, the rings), then the service point and the
/// watcher, which give what they hold back to the device, and the device of the boundary last,
/// whose destruction waits once for the work in flight (F3).
#[derive(Debug)]
pub(crate) struct MetalDevice {
    /// The cases of the batches open, and the scratch of each submission.
    pub(crate) batches: Batches,
    /// The rings of readback slots the layer made.
    pub(crate) rings: ReadRings,
    /// The upload ring the slices come from.
    pub(crate) upload: ArcSwapOption<bridge::UploadRing>,
    /// Each region of the upload ring, on a cache line of its own: its state, its writes in
    /// progress, its bytes taken.
    pub(crate) upload_regions: Box<[CachePadded<UploadRegion>]>,
    /// The native objects, as the layer names them.
    pub(crate) objects: ObjectTable,
    /// The service point, taken and given back by the one thread of the service point.
    pub(crate) service: ArrayQueue<bridge::ServicePoint>,
    /// The watcher and the marks of its wait.
    pub(crate) watch: Watch,
    /// The device of the boundary.
    pub(crate) bridge: bridge::BridgeDevice,
    /// The native queues of the boundary, by the rank the layer gives them.
    pub(crate) queues: Box<[bridge::NativeQueue]>,
    /// The budget of the memory read at the listing of the adapter.
    pub(crate) budget_bytes: u64,
    /// The sizes of its tables, which a refusal of a full one names.
    pub(crate) sizes: ObjectSizes,
    /// The places of a native queue for its pools, `gpu.pools.max_per_queue`.
    pub(crate) pools_per_queue: NonZeroU32,
}

impl DeviceBackend for MetalDevice {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Opens the adapter of registry identity `registry`, as `capabilities` chose it, with `options`
/// (F2). Off the image: it allocates.
///
/// # Errors
///
/// What an option or the boundary refused, by its code.
pub(crate) fn open(
    registry: u64,
    capabilities: &GpuCapabilities,
    options: &DeviceOptions,
) -> Result<MetalDevice, GpuError> {
    let profile = capabilities.profile();
    let sizes = options.objects.sizes(profile)?;
    let natives = QueueMap::of(capabilities).native_count();
    let queue_count = NonZeroUsize::new(widen(natives)).ok_or(GpuError::InvalidDescription {
        reason: "a device without a queue",
    })?;
    let pools = options.tapes.pool_counts()?;
    let max_rings = options.watch.max_rings()?;
    let api = match capabilities.api() {
        GpuApiLevel::Metal3 => bridge::ApiPath::Metal3,
        _ => bridge::ApiPath::Metal4,
    };
    let images = sizes.images_in_flight;
    let open_options = bridge::OpenOptions {
        api,
        queues: queue_count,
        max_buffers: widen(sizes.max_buffers),
        max_textures: widen(sizes.max_textures),
        max_pipelines: widen(sizes.max_pipelines),
        max_accels: widen(sizes.max_accels),
        max_heaps: widen(sizes.max_heaps),
        close_wait: Duration::from_millis(u64::from(options.watch.close_wait_ms()?)),
        close_step: Duration::from_micros(SLICE_US_UNTIL_DECLARED),
        // The rule of `gpu.epoch.snapshots` (§9): an epoch closes per service point, and the GPU
        // has at most the images in flight between two, twice for the margin.
        snapshots: NonZeroUsize::new(widen(images.saturating_add(1)).saturating_mul(2))
            .unwrap_or(NonZeroUsize::MIN),
        table_cases: widen(sizes.resource_slots),
        neutral_buffer_bytes: u64::from(sizes.neutral_buffer_bytes),
        readback_slots: OPENING_RING_SLOTS,
        // The ring of the opening takes the rank 0 of the boundary: the layer's rings come after.
        max_rings: widen(max_rings.get()).saturating_add(OPENING_RINGS),
        readback_slot_bytes: OPENING_RING_SLOT_BYTES,
        pools: bridge::PoolSizes {
            spare: nonzero(pools.spare),
            background: nonzero(pools.background),
            max_growth_factor: nonzero(pools.max_growth_factor),
            max_per_queue: nonzero(pools.max_per_queue),
        },
    };
    let opened = bridge::open(registry, &open_options).map_err(refusal)?;
    let device = opened.device;
    let queues = (0..queue_count.get())
        .map(|index| {
            device.queue(index).map_err(|error| match error {
                bridge::BridgeError::UnknownQueue => GpuError::UnknownQueue {
                    queue: u32::try_from(index).unwrap_or(u32::MAX),
                },
                other => refusal(other),
            })
        })
        .collect::<Result<Box<[_]>, _>>()?;
    let regions = images.saturating_add(sizes.upload_background_regions);
    // One cell per object the boundary counts, and one per case of the table of resources for
    // the views, which the boundary counts with their resource.
    let capacity = [
        sizes.max_buffers,
        sizes.max_textures,
        sizes.max_heaps,
        sizes.resource_slots,
    ]
    .into_iter()
    .fold(0_u32, u32::saturating_add);
    let tag = NEXT_DEVICE.fetch_add(1, Ordering::Relaxed);
    let service = ArrayQueue::new(1);
    // An empty queue of one place: the push never fails.
    let _ = service.push(opened.service);
    Ok(MetalDevice {
        batches: Batches::new(tag, natives, pools.max_per_queue),
        rings: ReadRings::new(max_rings),
        upload: ArcSwapOption::empty(),
        upload_regions: (0..regions)
            .map(|_| CachePadded::new(UploadRegion::new()))
            .collect(),
        objects: ObjectTable::new(tag, capacity),
        service,
        watch: Watch::new(opened.watcher, natives, SLICE_US_UNTIL_DECLARED),
        bridge: device,
        queues,
        budget_bytes: profile.memory.budget_bytes,
        sizes,
        pools_per_queue: pools.max_per_queue,
    })
}

/// A count of the settings, never zero, as the boundary takes it.
fn nonzero(value: NonZeroU32) -> NonZeroUsize {
    NonZeroUsize::new(widen(value.get())).unwrap_or(NonZeroUsize::MIN)
}

/// Fixed (structure): the reason a path the boundary does not carry yet is refused or skipped
/// with.
const LATER_LOT: &str = "not carried by the boundary of Metal yet";

/// The refusal of a path the boundary does not carry yet, named by its capability.
pub(crate) const fn blocked(capability: &'static str) -> GpuError {
    GpuError::PathBlocked {
        capability,
        reason: LATER_LOT,
    }
}

/// The refusal of the layer for a refusal of the boundary, by its code. A full table, a wait not
/// submitted, an unknown queue and a reservoir exhausted carry what only their caller knows:
/// each call that may meet them says them itself (`MetalDevice::table_full`,
/// `MetalDevice::wait_refusal`, the queues of the opening, `MetalDevice::pool_refusal`); the
/// forms here are what is left without a caller's word, and name no value.
pub(crate) fn refusal(error: bridge::BridgeError) -> GpuError {
    use bridge::BridgeError as B;
    match error {
        B::WrongDevice => GpuError::WrongDevice {
            object: "an object",
        },
        B::StaleHandle => GpuError::StaleHandle {
            object: "an object",
        },
        B::AlreadyRetiring => GpuError::AlreadyRetiring,
        B::NotLive => GpuError::UseAfterDestroy {
            object: "an object",
        },
        // Without the call, neither the table, nor its size, nor its setting is known.
        B::TableFull => GpuError::NativeRefused {
            object: "a case of a table of the boundary, full",
        },
        B::DeviceOpensExhausted => GpuError::NativeRefused {
            object: "a device past the openings a process may make",
        },
        B::InvalidDescription => GpuError::InvalidDescription {
            reason: "refused by the boundary of Metal",
        },
        B::ReadbackInUse => GpuError::ReadbackInUse,
        B::ReadbackNotRequested => GpuError::ReadbackNotRequested,
        B::ReadbackUnavailable => GpuError::StaleHandle {
            object: "a readback slot",
        },
        B::ReadbackAbandoned => GpuError::ReadbackAbandoned,
        B::QueueBusy => GpuError::QueueBusy,
        // Without the call, no rank is known.
        B::UnknownQueue => GpuError::InvalidDescription {
            reason: "a queue the boundary of Metal does not hold",
        },
        // Without the waits of the call, no value is known: the refusal names none.
        B::WaitNotSubmitted => GpuError::InvalidDescription {
            reason: "a wait for a value its queue had not submitted when the call was made",
        },
        B::AdapterNotFound => GpuError::NativeRefused {
            object: "an adapter no longer listed",
        },
        B::BelowFloor => GpuError::PathBlocked {
            capability: "device",
            reason: "the adapter or the system is below the floor",
        },
        B::PathBlocked => GpuError::PathBlocked {
            capability: "metal",
            reason: "refused by the boundary of Metal",
        },
        B::NativeRefused => GpuError::NativeRefused {
            object: "an object",
        },
        B::OutOfBounds => GpuError::OutOfBounds {
            what: "a range, a case or a placement",
        },
        B::UsageMismatch => GpuError::UsageMismatch {
            what: "a use the object was not made with",
        },
        B::ViewNotAllowed => GpuError::UsageMismatch {
            what: "a view a shader writes, on memory the processor sees",
        },
        B::CaseTaken => GpuError::CaseTaken,
        B::PoolBusy | B::PoolMismatch => GpuError::UsageMismatch {
            what: "a command pool busy or of another queue",
        },
        B::NotWatchThread => GpuError::WaitInFrame {
            thread: "another thread than the watcher's",
        },
        B::NotResidentYet => GpuError::NotResidentYet,
        // Without the call, neither the reservoir nor its places are known.
        B::PoolExhausted => GpuError::NativeRefused {
            object: "a command pool past the reservoirs of the boundary",
        },
        B::NotMainThread => GpuError::NotMainThread { what: "a surface" },
        B::WindowKindUnsupported => GpuError::SurfaceWindowKindUnsupported { kind: "a view" },
        B::WindowUnavailable => GpuError::SurfaceWindowUnavailable,
        B::LinkEnded => GpuError::SurfaceLinkEnded,
        B::LinkOutOfBounds => GpuError::SurfaceLinkOutOfBounds {
            what: "a latency or a range of rates",
        },
        B::SurfaceImageStale => GpuError::SurfaceImageStale,
        B::TargetTimeWithLink => GpuError::SurfaceTargetTimeWithLink,
        B::ButtonRowInvalid => GpuError::InvalidDescription {
            reason: "the row of the buttons of the system",
        },
    }
}
