//! An open device: one per GPU opened, never a singleton. Two devices live side by side, each
//! with its own realization and its own capabilities.

use core::any::Any;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, AtomicUsize};
use std::sync::{Arc, OnceLock};

use t3dd_base::{DisplayKey, MonotonicClock};
use t3dd_collections::BoundedQueue;
use t3dd_frame::conductor::{ImageRequestHandle, OutputBoard};
use t3dd_math::integer::steps_multiple;

use crate::backend::objects::NativeTableReading;
use crate::backend::submit::ReadRingId;
use crate::backend::{DeviceBackend, DeviceOptions};
use crate::encode::ImageWork;
use crate::image_gate::ImageGate;
use crate::memory::kinds::TextureFormat;
use crate::model::capability::{GpuCapabilities, step_of_limit, widen_limit};
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::{DriverIdentity, GpuAdapterInfo};
use crate::pipeline::Pipelines;
use crate::queue::QueueRole;
use crate::retire::{DeviceObjects, widen};
use crate::submit::BackgroundWork;
use crate::surface::table::SurfaceTable;
use crate::system::GpuSystem;
use crate::tape::chunk_pool::Tapes;
use crate::tape::format::EXTENT_AXES;
use crate::timing::DeviceTiming;
use crate::watch::DeviceWatch;

/// How texels sent from the processor lie in the upload ring (`GpuDevice::texels_staging`), in
/// bytes, each count already in the type its reader takes: nothing left to convert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TexelsStaging {
    /// A row of texels, packed.
    pub(crate) packed: usize,
    /// The step from a row to the next.
    pub(crate) pitch: usize,
    /// The same step, as a copy reads it: at most what 32 bits count.
    pub(crate) row_bytes: u32,
    /// The texels given, packed: `packed` bytes per row.
    pub(crate) texels: usize,
    /// The bytes taken: every row on its step, the last one without its padding.
    pub(crate) staged: usize,
    /// The same bytes, as the device counts them (`GpuDevice::texels_upload_bytes`).
    pub(crate) staged_bytes: u64,
}

/// A device opened on one adapter by `GpuSystem::open`. Its fields drop in the order they are
/// declared: the realization (`backend`) comes after the parts of the layer, so that they drop
/// first; dropped after them, the realization gives back every native object it still holds;
/// the system that made the device, given back by the module, drops after it.
pub struct GpuDevice {
    /// The fiche of its adapter, as the listing gave it when the device opened: read off the
    /// image, without an allocation.
    info: GpuAdapterInfo,
    identity: DriverIdentity,
    capabilities: GpuCapabilities,
    /// `gpu.images_in_flight_capacity` as it opened: the images in flight its rings are reserved
    /// for.
    in_flight_capacity: u32,
    /// Its objects, its tables, its queues: dropped before the realization.
    pub(crate) objects: DeviceObjects,
    /// Its reservoir of chunks of tapes: processor memory, which tells the realization
    /// nothing as it drops.
    pub(crate) tapes: Tapes,
    /// What the nodes of an image change: dropped before the realization.
    pub(crate) image: ImageWork,
    /// The deposits behind a held token, one queue per native queue: their native batches,
    /// which the realization takes back as it drops after them.
    pub(crate) background: BackgroundWork,
    /// The strict verifier, which judges each list as it leaves (`gpu-L5`).
    pub(crate) verify: crate::verify::replay::Verifier,
    /// The accesses the passes of a list may declare together; `None` when nothing reads them.
    declared_place: Option<u32>,
    /// Its watcher, which calls the realization from its thread: stopped, and waited for, as
    /// it drops, so that the realization drops after its last call, here.
    pub(crate) watch: DeviceWatch,
    /// The rings of reading back given back while a copy ran into them, their identity and
    /// their cases: `gpu.readback.max_rings` places reserved at the opening, a ring entering
    /// once. The service point gives each back once no copy runs into it.
    pub(crate) releasing: BoundedQueue<(ReadRingId, u32)>,
    /// The rings given back and not yet freed by the realization: raised before the realization
    /// is asked, lowered once it gave the ring back. Unlike `releasing`, never empty for a
    /// moment while the service point tries a ring again, so that a list that leaves the layer
    /// always sees a ring that waits for its cases.
    pub(crate) rings_waiting: AtomicUsize,
    /// The read backs refused since the opening because every case of their ring was taken
    /// (`gpu.readback_full`), every ring of the device together.
    pub(crate) readback_full: AtomicU64,
    /// The clock of the engine, to which the times of its surfaces are brought.
    pub(crate) clock: MonotonicClock,
    /// The table of its surfaces, shared with them: a surface that outlives the device keeps
    /// it.
    pub(crate) surfaces: Arc<SurfaceTable>,
    /// The gate of its image, shared with its watcher and with every `ImageAccess`: the one way
    /// a task of an image holds the device.
    pub(crate) gate: Arc<ImageGate>,
    /// The handle that asks the conductor for an image, taken by the module from the board of
    /// the outputs once per device: a service point that made a resource ready asks one.
    image_requests: OnceLock<ImageRequestHandle>,
    /// Its pipelines: closed first of all by the end of the device (`impl Drop for GpuDevice`),
    /// before any of its parts drops, the creation running ended and the cache written.
    pub(crate) pipelines: Pipelines,
    /// The times of the card: its ranges of timing paired and kept, its clock calibrated.
    pub(crate) timing: DeviceTiming,
    /// The realization, shared with the watcher alone, which gives its share back before the
    /// watch above ends.
    pub(crate) backend: Arc<dyn DeviceBackend>,
    /// The system that made the device, given back to it by each end of the module: declared
    /// after the realization, it drops after it, with the last reference to the device, whoever
    /// holds that reference. One place, filled once.
    system: BoundedQueue<GpuSystem>,
}

impl GpuDevice {
    /// A device of `backend`, opened on the adapter of `info` of `identity` (its generation the
    /// one spoken), with `capabilities` chosen at its opening and `options`.
    ///
    /// # Errors
    ///
    /// What the realization refused when the parts of the device were made.
    pub(crate) fn new(
        info: GpuAdapterInfo,
        identity: DriverIdentity,
        capabilities: GpuCapabilities,
        options: &DeviceOptions,
        backend: Box<dyn DeviceBackend>,
        clock: MonotonicClock,
    ) -> Result<Self, GpuError> {
        let backend: Arc<dyn DeviceBackend> = Arc::from(backend);
        let objects = DeviceObjects::new(&capabilities, options, backend.as_ref())?;
        let pipelines = Pipelines::new(
            objects.sizes.max_pipelines,
            &options.pipelines,
            identity,
            clock,
            &backend,
        )?;
        let natives = objects.queues.native_count();
        let objects_main = objects.queues.native(QueueRole::Main);
        let in_flight = options.objects.flight.images_in_flight_capacity;
        let entry = crate::verify::entry::declared_entry_places(options)?;
        let background = BackgroundWork::new(
            natives,
            options.tapes.max_per_queue()?.get(),
            (
                options.tapes.kept_tapes()?,
                entry,
                crate::verify::entry::background_entry_places(options)?,
            ),
            in_flight,
        );
        let verify = crate::verify::replay::Verifier::new(
            options,
            &objects.sizes,
            info.profile.limits.max_texture_2d_side,
            backend.as_ref(),
        )?;
        // A handle armed per native queue and per image in flight: the rhythm of the images.
        let wakes = NonZeroUsize::new(widen(natives).saturating_mul(widen(in_flight)))
            .unwrap_or(NonZeroUsize::MIN);
        Ok(Self {
            info,
            identity,
            in_flight_capacity: in_flight,
            objects,
            tapes: Tapes::new(&options.tapes, in_flight)?,
            image: ImageWork::new(options, natives)?,
            background,
            verify,
            declared_place: options
                .validate
                .declares()
                .then(|| t3dd_base::saturated_u32(entry.uses)),
            watch: DeviceWatch::new(
                natives,
                wakes,
                options.watch.hang_ms()?,
                options.watch.thread_class(),
                (
                    options.watch.max_waiters()?,
                    options.watch.wait_max_ms()?,
                    options.watch.read_max_bytes()?,
                ),
            ),
            releasing: BoundedQueue::new(
                NonZeroUsize::new(widen(options.watch.max_rings()?.get()))
                    .unwrap_or(NonZeroUsize::MIN),
            ),
            rings_waiting: AtomicUsize::new(0),
            readback_full: AtomicU64::new(0),
            clock,
            surfaces: Arc::new(SurfaceTable::new(&options.surfaces, in_flight)?),
            gate: Arc::new(ImageGate::new(options)?),
            image_requests: OnceLock::new(),
            pipelines,
            timing: DeviceTiming::new(
                (natives, objects_main),
                identity.api,
                NonZeroUsize::new(widen(options.watch.readback_slots()?.get()))
                    .unwrap_or(NonZeroUsize::MIN),
                &options.surfaces.timing,
            )?,
            capabilities,
            backend,
            system: BoundedQueue::new(NonZeroUsize::MIN),
        })
    }

    /// Keeps `system`, which made the device, until the device drops: it drops then after the
    /// realization, on the thread that lets the last reference to the device go. Each end of the
    /// module gives it once, off the frame.
    pub(crate) fn keep_system(&self, system: GpuSystem) {
        // One place, and the module gives its system once: a second one, never given, would
        // drop here.
        let _ = self.system.push(system);
    }

    /// Takes the handle of the image requests from `board`, once per device: the module, at its
    /// installation or at its first service point whose context lends the board. Off the frame.
    pub(crate) fn take_image_requests(&self, board: Option<&OutputBoard>) {
        if self.image_requests.get().is_none()
            && let Some(board) = board
        {
            // Never taken twice: checked above, and only the module calls it, on one thread.
            let _ = self.image_requests.set(board.image_requests());
        }
    }

    /// Asks one image of every stage when the service point that just ran made a resource
    /// ready (`ServiceNote::made_ready`), which the next image may show: at most once per
    /// service point; without a handle, nothing.
    pub(crate) fn ask_image_if_made_ready(&self, made_ready: bool) {
        if made_ready && let Some(requests) = self.image_requests.get() {
            requests.request_all();
        }
    }

    /// The realization's device, for the parts of the layer: one indirect call per method.
    #[inline]
    pub(crate) fn backend_ref(&self) -> &dyn DeviceBackend {
        self.backend.as_ref()
    }

    /// The mark of this device, which its batches, tickets and surfaces carry.
    pub(crate) fn mark(&self) -> u32 {
        self.upload_ring().native().device()
    }

    /// The identity of its driver, the generation spoken in `api`: the key of the pipeline
    /// cache.
    pub fn identity(&self) -> &DriverIdentity {
        &self.identity
    }

    /// The adapter it was opened on.
    pub fn adapter(&self) -> AdapterId {
        self.info.id
    }

    /// The fiche of the adapter it was opened on, as the listing gave it then: its identity, its
    /// kind, its memory, the displays the listing read, its verdict and its profile. A borrow,
    /// no allocation (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
    pub fn adapter_info(&self) -> &GpuAdapterInfo {
        &self.info
    }

    /// The images in flight its rings were reserved for as it opened
    /// (`gpu.images_in_flight_capacity`): a caller keeps at most one fewer in flight, the one
    /// left being the image recorded (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (h); `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`
    /// §9, `present.images_in_flight`).
    pub fn images_in_flight_capacity(&self) -> u32 {
        self.in_flight_capacity
    }

    /// Whether its adapter drives the display `display`, by the identifier the system gives the
    /// display (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.8, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): asked
    /// of the realization where its API answers display by display (Metal), else read in the
    /// displays the listing gave; `None` when neither says. Off the image: when a surface is
    /// made, a call to the system under Metal.
    pub fn drives_display(&self, display: DisplayKey) -> Option<bool> {
        self.backend.drives_display(display).or_else(|| {
            (!self.info.displays.is_empty()).then(|| self.info.displays.contains(&display))
        })
    }

    /// Its capabilities: a value of this device, chosen once at its opening.
    pub fn capabilities(&self) -> &GpuCapabilities {
        &self.capabilities
    }

    /// The buffers and textures the passes of a list may declare together
    /// (`gpu.tape.tapes_per_image` times `gpu.validate.declared_per_pass`), chosen once at its
    /// opening; `None` when nothing checks what they declare. A pass alone past it is skipped at
    /// each of its encodings: whoever assembles passes refuses it ahead.
    pub fn declared_place(&self) -> Option<u32> {
        self.declared_place
    }

    /// The step a slice of its upload ring is aligned on, `GpuLimits::upload_align_bytes` of its
    /// profile, one at least. The rows of a read back of a texture step on `read_row_step`, not
    /// on this alone.
    pub(crate) fn upload_align(&self) -> u64 {
        widen_limit(self.capabilities.profile().limits.upload_align_bytes)
    }

    /// The step of the rows of a reading of a texture into a case of a ring, which the recording
    /// computes and the caller does not choose: the least common multiple of the step of the
    /// slices of its upload ring and of the step of the rows of a copy of texels
    /// (`GpuLimits::copy_row_pitch_align_bytes`), each one at least.
    pub(crate) fn read_row_step(&self) -> u64 {
        let limits = &self.capabilities.profile().limits;
        steps_multiple(
            step_of_limit(limits.upload_align_bytes),
            step_of_limit(limits.copy_row_pitch_align_bytes),
        )
    }

    /// The bytes `PassRecorder::upload_texels` takes from the upload ring for texels of
    /// `extent` in `format`: each row on the step of the rows of a copy, the last one without
    /// its padding. `None` for an extent of no width or no height, or past what the copy counts:
    /// what `upload_texels` refuses. A few integer operations, no lock: a caller checks a size
    /// before it makes its texels.
    pub fn texels_upload_bytes(
        &self,
        extent: [u32; EXTENT_AXES],
        format: TextureFormat,
    ) -> Option<u64> {
        self.texels_staging(extent, format)
            .map(|staging| staging.staged_bytes)
    }

    /// How texels of `extent` in `format` lie in the upload ring: the bytes of a packed row, the
    /// step of a row (the least multiple of the step of the rows of a copy,
    /// `GpuLimits::copy_row_pitch_align_bytes`, and of the texel, that holds the row), and the
    /// bytes taken, the last row without its padding; and the bytes of the texels given,
    /// packed. The one writing of that layout and of its checks, which `texels_upload_bytes` and
    /// `PassRecorder::upload_texels` read. `None` for an extent of no width or no height, or a
    /// row past 32 bits, or a whole past 64 bits or past `usize`.
    pub(crate) fn texels_staging(
        &self,
        [width, height]: [u32; EXTENT_AXES],
        format: TextureFormat,
    ) -> Option<TexelsStaging> {
        if width == 0 || height == 0 {
            return None;
        }
        let texel = format.texel_bytes().max(1);
        // Two steps of 32 bits, whose multiple always fits 64 bits: no check left to a recording.
        let step = steps_multiple(
            step_of_limit(
                self.capabilities
                    .profile()
                    .limits
                    .copy_row_pitch_align_bytes,
            ),
            format.texel_step(),
        );
        let packed = u64::from(width).checked_mul(texel)?;
        let pitch = packed.checked_next_multiple_of(step)?;
        let row_bytes = u32::try_from(pitch).ok()?;
        let staged_bytes = pitch
            .checked_mul(u64::from(height - 1))?
            .checked_add(packed)?;
        // What the ring is asked is counted in `usize`: a whole past it is refused here too. The
        // packed texels are no more (a step holds its row), and neither is a row; the step is
        // converted apart, past the whole when there is one row.
        let staged = usize::try_from(staged_bytes).ok()?;
        let packed = usize::try_from(packed).ok()?;
        let texels = packed.checked_mul(usize::try_from(height).ok()?)?;
        let pitch = usize::try_from(pitch).ok()?;
        Some(TexelsStaging {
            packed,
            pitch,
            row_bytes,
            texels,
            staged,
            staged_bytes,
        })
    }

    /// The table of the native objects of its realization now (`native_table` of `gpu.status`):
    /// its slots, those whose generations are spent, the epoch reached where the realization
    /// keeps epochs. One indirect call and a few atomic loads, off the image.
    pub fn native_table(&self) -> NativeTableReading {
        self.backend.native_table()
    }

    /// The realization's device, cold, never on the path of an image: only the realization
    /// names its type, so only it can find it again by `downcast_ref`.
    pub fn realization(&self) -> &dyn Any {
        self.backend.as_any()
    }
}

impl Drop for GpuDevice {
    /// Closes its pipelines before any of its parts drops (constat 2 of the second round of the
    /// review of `gpu-L6`): the creation running ends while the objects, the tapes, the image, the
    /// background work and the watcher are all there, and no creation runs after.
    fn drop(&mut self) {
        self.pipelines.close();
        #[cfg(test)]
        crate::pipeline::at_device_close(self);
    }
}

impl core::fmt::Debug for GpuDevice {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GpuDevice")
            .field("adapter", &self.info.id)
            .field("identity", &self.identity)
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}
