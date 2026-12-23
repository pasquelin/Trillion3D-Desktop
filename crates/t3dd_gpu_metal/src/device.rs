//! A device of Metal (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.6, F2, F3): its opening, from the options of the
//! layer to those of the boundary, and the order in which its parts are given back.

use core::any::Any;
use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use crossbeam_queue::ArrayQueue;
use t3dd_base::MonotonicClock;
use t3dd_gpu::{
    ClockSample, DeviceBackend, DeviceOptions, GpuApiLevel, GpuCapabilities, GpuError,
    GpuPoolSettings, GpuTimestamp, NativeQueue, ObjectSizes, QueueMap, QueueRole,
};
use t3dd_metal_bridge as bridge;

use crate::encode_base::{Batches, ReadRings};
use crate::image_cases::ImageCases;
use crate::memory::ServiceSleep;
use crate::table::{HeldUpload, ObjectTable, widen};
use crate::timing::CardTimes;
use crate::watch::Watch;

/// The tag the next device opened carries in its slots: two devices never share one.
static NEXT_DEVICE: AtomicU32 = AtomicU32::new(1);

/// Fixed (structure): the boundary opens a ring of readback slots with the device, at rank 0; the
/// layer makes every ring it reads by `create_readback_ring` and never names that one, so it takes
/// the smallest the boundary accepts: one slot of one byte, rounded up by the boundary to its step.
const OPENING_RING_SLOTS: usize = 1;
/// Fixed (structure): see [`OPENING_RING_SLOTS`].
const OPENING_RING_SLOT_BYTES: u64 = 1;
/// Fixed (structure): the one ring of the opening of the boundary.
const OPENING_RINGS: usize = 1;

/// The parts of a device a surface shares, under one reference count: a surface keeps one weak
/// reference to them, found again once per presentation (P194).
///
/// Invariant of structure: its fields are given back in their order, the device of the boundary
/// last, after the batches and the objects, which name its objects (F3).
#[derive(Debug)]
pub(crate) struct SurfaceShared {
    /// The cases of the batches open, and the scratch of each submission; a presentation goes
    /// into a batch of a case (§3.20).
    pub(crate) batches: Batches,
    /// The native objects, as the layer names them; a presentation finds its output in it.
    pub(crate) objects: ObjectTable,
    /// The device of the boundary, given back last: its destruction waits once for the work in
    /// flight and settles what comes back (F3).
    pub(crate) bridge: bridge::BridgeDevice,
}

/// A device of Metal opened. Its fields are given back in their order: the reserves of image,
/// the rings and the upload ring first, then the service point and the watcher, which give what
/// they hold back to the device, then the batches, the table of the objects and the device of the
/// boundary, last, whose destruction waits once for the work in flight (F3); the last three are
/// the parts shared with its surfaces, which give them back in that order.
#[derive(Debug)]
pub(crate) struct MetalDevice {
    /// The cases of the reserves of image, by queue, region and part.
    pub(crate) image_cases: ImageCases,
    /// The rings of readback slots the layer made.
    pub(crate) rings: ReadRings,
    /// The upload ring the slices come from.
    pub(crate) upload: ArcSwapOption<HeldUpload>,
    /// The regions of every upload ring: the images in flight and the regions of background.
    pub(crate) upload_regions: NonZeroUsize,
    /// The service point, taken and given back by the one thread of the service point.
    pub(crate) service: ArrayQueue<bridge::ServicePoint>,
    /// The sleep of the threads that wait for the service point.
    pub(crate) service_sleep: ServiceSleep,
    /// The buffers and textures of their own allocation made since the last service point, not
    /// ready at their creation: the next service point makes them ready, and says it
    /// (`ServiceNote::made_ready`).
    pub(crate) awaiting_ready: AtomicU32,
    /// The watcher and the marks of its wait.
    pub(crate) watch: Watch,
    /// The batches, the objects and the device of the boundary; shared, weakly, with its
    /// surfaces: a surface never keeps them alive (P194), and finds them again only while the
    /// layer lends the device to a presentation.
    pub(crate) surface_shared: Arc<SurfaceShared>,
    /// The native queue of the layer that plays the main role, the one a surface presents on.
    pub(crate) main_queue: NativeQueue,
    /// The native queues of the boundary, by the rank the layer gives them.
    pub(crate) queues: Box<[bridge::NativeQueue]>,
    /// The native queue under each logical queue: what the declared entry of a submission is
    /// translated by (`gpu-L5`).
    pub(crate) queue_map: t3dd_gpu::QueueMap,
    /// The sizes of its tables, which a refusal of a full one names.
    pub(crate) sizes: ObjectSizes,
    /// The places of a native queue for its pools, `gpu.pools.max_per_queue`.
    pub(crate) pools_per_queue: NonZeroU32,
    /// The largest side of a 2D texture of the adapter, in texels.
    pub(crate) max_texture_side: u32,
    /// The steps of the copies between a buffer and a texture its profile gives
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2), each at least 1.
    pub(crate) texel_copy_steps: TexelCopySteps,
    /// The identifier of the registry of its adapter, by which the system names the device that
    /// drives a display (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
    pub(crate) registry: u64,
    /// Whether the process was launched with the layer of validation of Metal, read once at the
    /// opening (`gpu.validate.api`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 12).
    pub(crate) api_validation: bool,
    /// Whether its boundary judges the declared accesses of each submission
    /// (`gpu.validate.declared_accesses`), its records reserved at the opening.
    pub(crate) access_check: bool,
    /// The times of the card (§3.21), or why this device gives none, which its calibration says.
    pub(crate) timing: Result<CardTimes, GpuError>,
    /// The states of depth its pipelines share (spec `331-carte-graphique-metal-dessin-et-calcul`
    /// point 5).
    pub(crate) pipeline_states: crate::pipeline::DepthStates,
    /// Its pipelines alive, held to `gpu.objects.max_pipelines` alone (spec
    /// `331-carte-graphique-metal-dessin-et-calcul` point 4).
    pub(crate) pipelines_alive: crate::pipeline::PipelineCount,
}

/// Fixed (platform): the variable of the environment that turns on the layer of validation of
/// Metal for the process, read before its first device.
const METAL_DEBUG_LAYER: &str = "MTL_DEBUG_LAYER";

/// Whether the variable `name` of the environment of the process is set to anything but `0`.
fn turned_on(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| value != "0" && !value.is_empty())
}

/// Whether the process runs with the layer of validation of Metal, which checks the calls of
/// the API (`gpu.validate.api`); the validation of the shaders checks the shaders alone, and
/// does not count.
fn metal_validation_in_force() -> bool {
    turned_on(METAL_DEBUG_LAYER)
}

/// The steps of the copies between a buffer and a texture, in bytes, read from the limits of the
/// profile at the opening, each at least 1.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TexelCopySteps {
    /// The step of the offset in the buffer of a copy from a texture to a buffer.
    pub(crate) from_texture: u64,
    /// The step of the offset in the buffer of a copy from a buffer to a texture.
    pub(crate) to_texture: u64,
    /// The step of the rows of a copy between a buffer and a texture.
    pub(crate) rows: u64,
}

impl MetalDevice {
    /// The device of the boundary.
    #[inline]
    pub(crate) fn bridge(&self) -> &bridge::BridgeDevice {
        &self.surface_shared.bridge
    }

    /// The cases of the batches open, and the scratch of each submission.
    #[inline]
    pub(crate) fn batches(&self) -> &Batches {
        &self.surface_shared.batches
    }

    /// The native objects, as the layer names them.
    #[inline]
    pub(crate) fn objects(&self) -> &ObjectTable {
        &self.surface_shared.objects
    }
}

impl DeviceBackend for MetalDevice {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn set_watch_slice(&self, slice_us: u32) {
        self.watch.set_slice(slice_us);
    }

    fn api_validation(&self) -> bool {
        self.api_validation
    }

    fn judges_declared_accesses(&self) -> bool {
        self.access_check
    }

    fn has_layouts(&self) -> bool {
        // Metal keeps the layouts of its images itself.
        false
    }

    fn drives_display(&self, display: t3dd_base::DisplayKey) -> Option<bool> {
        // Under macOS, the boundary asks the system display by display; elsewhere it cannot say.
        bridge::drives_display(self.registry, display.0)
    }

    fn verify_package(
        &self,
        table: &[u8],
        signature: &[u8; t3dd_gpu::SIGNATURE_BYTES],
    ) -> Result<t3dd_gpu::VerifiedPackage, GpuError> {
        self.verify_sealed(table, signature)
    }

    fn calibrate_clocks(&self, clock: &MonotonicClock) -> Result<ClockSample, GpuError> {
        self.sample_clocks(clock)
    }

    fn take_timestamps(&self, out: &mut [GpuTimestamp]) -> usize {
        self.timing
            .as_ref()
            .map_or(0, |times| times.take(self.bridge(), &self.queues, out))
    }

    fn timestamps_lost(&self) -> u64 {
        self.timing.as_ref().map_or(0, CardTimes::lost)
    }

    fn create_pipeline(
        &self,
        desc: &t3dd_gpu::PipelineDesc<'_>,
    ) -> Result<t3dd_gpu::NativeSlot, GpuError> {
        self.make_pipeline(desc)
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
    let map = QueueMap::of(capabilities);
    let natives = map.native_count();
    let queue_count = NonZeroUsize::new(widen(natives)).ok_or(GpuError::InvalidDescription {
        reason: "a device without a queue",
    })?;
    let pools = options.tapes.pool_counts()?;
    let case_bound = options.image_case_bound()?;
    let image_cases = options.tapes.image_cases()?;
    let max_rings = options.watch.max_rings()?;
    let api = match capabilities.api() {
        GpuApiLevel::Metal3 => bridge::ApiPath::Metal3,
        _ => bridge::ApiPath::Metal4,
    };
    let images = sizes.images_in_flight;
    let slice_us = options.watch.metal_slice_us()?;
    let close_wait_ms = options.watch.close_wait_ms()?;
    let snapshots = options.watch.snapshots()?;
    let chunk_slots = options.objects.table_chunk_slots()?;
    let open_options = bridge::OpenOptions {
        api,
        queues: queue_count,
        max_buffers: widen(sizes.max_buffers),
        max_textures: widen(sizes.max_textures),
        // The pipelines, and the states of depth they share in a room of their own.
        max_pipelines: widen(sizes.max_pipelines).saturating_add(crate::pipeline::DEPTH_STATES),
        max_accels: widen(sizes.max_accels),
        max_heaps: widen(sizes.max_heaps),
        close_wait: Duration::from_millis(u64::from(close_wait_ms)),
        close_step: Duration::from_micros(u64::from(options.watch.metal_close_step_us()?)),
        snapshots: NonZeroUsize::new(widen(snapshots)).unwrap_or(NonZeroUsize::MIN),
        table_cases: widen(sizes.resource_slots),
        sampler_cases: widen(sizes.sampler_slots),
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
                    queue: t3dd_base::saturated_u32(index),
                },
                other => refusal(other),
            })
        })
        .collect::<Result<Box<[_]>, _>>()?;
    // The check of the declared accesses, reserved before any buffer or texture (§3.9, F2;
    // `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5 (d)): the native queue under each logical queue given once.
    let check = if options.validate.declared_accesses {
        let native_of = |role: QueueRole| {
            let native = map.native(role);
            queues
                .get(widen(native.0))
                .copied()
                .ok_or(GpuError::UnknownQueue { queue: native.0 })
        };
        // In the order of the logical queues, by their index.
        let [main, compute, copy, background] = QueueRole::ALL;
        bridge::AccessCheck::On {
            memory_permille: options.validate.access_memory_permille()?,
            queues: [
                native_of(main)?,
                native_of(compute)?,
                native_of(copy)?,
                native_of(background)?,
            ],
        }
    } else {
        bridge::AccessCheck::Off
    };
    device.reserve_access_check(check).map_err(refusal)?;
    let cases = ImageCases::new(
        &device,
        &queues,
        images,
        case_bound.get(),
        image_cases.get(),
    )
    .map_err(|error| match error {
        bridge::BridgeError::TableFull => GpuError::TableFull {
            table: "command pools of a native queue",
            capacity: pools.max_per_queue.get(),
            setting: GpuPoolSettings::MAX_PER_QUEUE_NAME,
        },
        other => refusal(other),
    })?;
    let timestamp_slots = options.watch.readback_slots()?;
    let timing = CardTimes::open(
        &device,
        capabilities,
        natives,
        images,
        timestamp_slots.get(),
    );
    let regions = images.saturating_add(sizes.upload_background_regions);
    // One cell per object the boundary counts, and one per case of the table of resources for
    // the views, which the boundary counts with their resource; one per case of the table of
    // samplers; one per pipeline (spec `331-carte-graphique-metal-dessin-et-calcul` point 4).
    let capacity = [
        sizes.max_buffers,
        sizes.max_textures,
        sizes.max_heaps,
        sizes.resource_slots,
        sizes.sampler_slots,
        sizes.max_pipelines,
    ]
    .into_iter()
    .fold(0_u32, u32::saturating_add);
    let tag = NEXT_DEVICE.fetch_add(1, Ordering::Relaxed);
    let service = ArrayQueue::new(1);
    // An empty queue of one place: the push never fails.
    let _ = service.push(opened.service);
    Ok(MetalDevice {
        image_cases: cases,
        rings: ReadRings::new(max_rings),
        upload: ArcSwapOption::empty(),
        upload_regions: NonZeroUsize::new(widen(regions)).ok_or(GpuError::InvalidDescription {
            reason: "an upload ring without a region",
        })?,
        service,
        service_sleep: ServiceSleep::default(),
        awaiting_ready: AtomicU32::new(0),
        watch: Watch::new(
            opened.watcher,
            natives,
            options.watch.metal_mode(),
            slice_us,
            close_wait_ms,
        ),
        surface_shared: Arc::new(SurfaceShared {
            batches: Batches::new(
                tag,
                natives,
                pools.max_per_queue,
                // The boundary tests the declaration of a pass when it checks the declared
                // accesses alone (spec `331-carte-graphique-metal-dessin-et-calcul` point 10).
                if options.validate.declared_accesses {
                    t3dd_gpu::declared_entry_places(options)?
                } else {
                    t3dd_gpu::EntryPlaces::default()
                },
            ),
            objects: ObjectTable::new(tag, capacity, chunk_slots),
            bridge: device,
        }),
        main_queue: map.native(QueueRole::Main),
        queues,
        queue_map: map,
        sizes,
        pools_per_queue: pools.max_per_queue,
        max_texture_side: profile.limits.max_texture_2d_side,
        texel_copy_steps: TexelCopySteps {
            from_texture: u64::from(profile.limits.texture_to_buffer_align_bytes.max(1)),
            to_texture: u64::from(profile.limits.buffer_to_texture_align_bytes.max(1)),
            rows: u64::from(profile.limits.copy_row_pitch_align_bytes.max(1)),
        },
        registry,
        api_validation: metal_validation_in_force(),
        access_check: options.validate.declared_accesses,
        timing,
        pipeline_states: crate::pipeline::DepthStates::default(),
        pipelines_alive: crate::pipeline::PipelineCount::default(),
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
///
/// The boundary gives each code as its constant of `t3dd_gpu_words::codes` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): those the layer declares, and those of the boundary alone, declared there once
/// outside the registry of the layer, each turned here into an error of the layer.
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
        B::ProcessorMemoryRefused { bytes } => GpuError::ProcessorMemoryRefused {
            what: "a table of the native objects of the boundary of Metal",
            bytes,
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
        // The check of the declared accesses (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 18):
        // the boundary names the slot of the resource, which only it reads; the encoding, which
        // knows the handle, names it in the command it skips.
        B::AccessUndeclared { .. } => GpuError::AccessUndeclared { resource: None },
        B::CutMissing { pass, access, last } => GpuError::CutMissing { pass, access, last },
        B::AccessRecordsFull { capacity } => GpuError::AccessRecordsFull { capacity },
        // The seal of the artifacts and the stencil and the samples not made yet, of the boundary
        // (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9; spec
        // `331-carte-graphique-metal-dessin-et-calcul` point 14): their own forms. The index of an
        // artifact unsealed is known by the making of a pipeline, which says it (`crate::pipeline`,
        // before the boundary); under Metal nothing is turned off at the opening,
        // so what an artifact needs is absent from the device.
        B::ArtifactUnsealed => GpuError::ArtifactUnsealed { artifact: None },
        B::ArtifactNeedsUnsupported { artifact, missing } => GpuError::ArtifactNeedsUnsupported {
            artifact,
            absent: missing,
            not_turned_on: t3dd_gpu::PathSet::EMPTY,
        },
        B::StencilOrSamplesUnsupported => GpuError::StencilOrSamplesUnsupported,
    }
}
