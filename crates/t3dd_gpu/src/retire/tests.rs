//! The lifetime of the objects of a device on the reference backend: nothing is given back
//! before every queue passed it, a view keeps its resource, a heap its placed resources, and a
//! case holds the neutral value of its sort before it is taken again.

use core::any::Any;
use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Barrier, Mutex, OnceLock, Weak};

use t3dd_alloc::{AccountsFull, MemoryAccount, declare_account};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{FrameIndex, HasErrorCode, NanoDuration, Nanos, RawHandle};
use t3dd_collections::{NameError, NameId, intern};
use t3dd_math::integer::steps_multiple;

use crate::backend::objects::{
    CreateRequest, Footprint, MemoryReading, NativeQueue, NativeSlot, NativeTableReading,
    NativeWait, NotYet, ObjectBackend, RegionOutcome, Released, ResourceDesc, ServiceNote,
};
use crate::backend::submit::{
    BatchKind, BatchList, EncodeReport, HeadCuts, KeptBatch, KeptStale, NativeBatch, ReadRingId,
    SlotRead, SubmitBackend, WaitOutcome,
};
use crate::backend::surface::{
    ChainImage, CopiedOutput, DeviceSurfaceBackend, DisplayLinkBackend, DisplayLinkDesc,
    DisplayLinkSink, FinalPath, HdrMetadata, LinkUpdate, PresentMode, PresentedTime,
    SurfaceBackend, SurfaceCounters, SurfaceDesc, SurfaceFormat, SurfaceMaking, SurfaceTarget,
    TargetTime, WindowKind,
};
use crate::backend::{DeviceBackend, DeviceOptions, GpuBackend};
use crate::binding::{SamplerDesc, SamplerFilter, SamplerId, ViewDesc, ViewId, ViewResource};
use crate::commands::memory::{
    ENTRIES_BUILT, MemoryGroup, MemoryGrouping, ResourceEntry, ResourceSort,
};
use crate::conformance::distinct_samplers;
use crate::device::GpuDevice;
use crate::handle_table::HandleTable;
use crate::memory::budget::MemoryPressure;
use crate::memory::heap::{BLOCK_LOCKS, TrimReport, named_part};
use crate::memory::kinds::{
    BufferDesc, BufferUsage, DeviceObject, HeapDesc, MemoryKind, Placement, ResourceState,
    TextureDesc, TextureFormat, TextureUsage,
};
use crate::memory::range_buffer::{PENDING_ALIGN, PENDING_BYTES, RangeBuffer, RangeId, SPAN_BYTES};
use crate::memory::suballoc::SubAllocator;
use crate::memory::upload_bytes::UploadBytes;
use crate::memory::upload_ring::VIEW_SETS;
use crate::model::capability::{CapabilityProfile, GpuCapabilities, step_of_limit};
use crate::model::error::{GpuError, codes};
use crate::model::handles::{AdapterId, BindIndex, BufferId, HeapId};
use crate::model::identity::{AdapterKind, ApiFamily, FloorVerdict, GpuAdapterInfo};
use crate::queue::timeline::TimelinePoint;
use crate::queue::{QueueRole, QueueService};
use crate::reference::{
    ALL_LINKS, CaseContent, ReferenceBackend, ReferenceDevice, simulated_profile,
};
use crate::retire::{
    COUNT_MAX, INFO_LOCKS, LIVE, ObjectSlots, count_of, generation_of, widen, word_of,
};
use crate::settings::base::{GpuPathSettings, GpuQueueSettings, PathSettingValues, QueueChoice};
use crate::settings::memory::{
    GpuHandleSettings, GpuHeapSettings, GpuTableSettings, GpuUploadSettings, PERMILLE,
    RETIRE_CAPACITY_LOWEST,
};
use crate::system::GpuSystem;
use crate::tape::format::EXTENT_AXES;
use crate::tape::recorder::CommandTape;
use crate::test_support::{adapter_of, length_of};
use crate::watch::ReserveCount;

/// The reference backend over one simulated adapter of Vulkan's column.
fn reference_backend() -> ReferenceBackend {
    reference_backend_on(simulated_profile(ApiFamily::Vulkan, ALL_LINKS))
}

/// The reference backend over one simulated adapter of `profile`.
fn reference_backend_on(profile: CapabilityProfile) -> ReferenceBackend {
    ReferenceBackend::new(vec![adapter_of(
        1,
        AdapterKind::Discrete,
        FloorVerdict::Meets,
        profile,
    )])
}

/// A device of `backend`, opened on its one adapter with `options`.
fn device_on(backend: Box<dyn GpuBackend>, options: &DeviceOptions) -> GpuDevice {
    let mut system = GpuSystem::new(backend, None)
        .unwrap_or_else(|error| panic!("the backend lists its adapter: {error}"));
    system
        .open(AdapterId(1), options)
        .unwrap_or_else(|error| panic!("the device opens: {error}"))
}

/// A device of the reference backend on a simulated adapter of Vulkan's column whose copy step
/// is `step`: a buffer of ranges at the step 1 sends exactly the bytes marked.
pub(crate) fn device_at_step(step: u32, options: &DeviceOptions) -> GpuDevice {
    let mut profile = simulated_profile(ApiFamily::Vulkan, ALL_LINKS);
    profile.limits.upload_align_bytes = step;
    device_on(Box::new(reference_backend_on(profile)), options)
}

/// Fixed (test): the steps of the copies between a buffer and a texture of Direct3D 12 without
/// unrestricted pitches, the offset from a texture, the offset to a texture, the rows: rows at
/// 256 bytes, past the step of the slices of the upload ring of a simulated adapter.
pub(crate) const STRICT_TEXEL_STEPS: [u32; 3] = [512, 512, 256];
/// Fixed (test): the steps of the copies between a buffer and a texture of WebGPU, the rows
/// alone on 256 bytes, past the step of the slices of the upload ring of a simulated adapter.
pub(crate) const STEPPED_ROWS_TEXEL_STEPS: [u32; 3] = [1, 1, 256];

/// A device of the reference backend on a simulated adapter of Vulkan's column whose steps of
/// the copies between a buffer and a texture are `steps`: the offset of a copy from a texture, that
/// of a copy to a texture, and the rows
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md`
/// §4).
pub(crate) fn device_with_texel_steps(steps: [u32; 3], options: &DeviceOptions) -> GpuDevice {
    device_on(
        Box::new(reference_backend_on(texel_steps_profile(steps))),
        options,
    )
}

/// A device as `device_with_texel_steps`, whose slices of the upload ring step on a multiple of
/// the step of a copy to a texture, as every realization's do: a slice is the source of a copy to a
/// texture.
pub(crate) fn device_with_uploads_on_texel_steps(
    steps: [u32; 3],
    options: &DeviceOptions,
) -> GpuDevice {
    let mut profile = texel_steps_profile(steps);
    let upload = steps_multiple(
        step_of_limit(profile.limits.upload_align_bytes),
        step_of_limit(profile.limits.buffer_to_texture_align_bytes),
    );
    profile.limits.upload_align_bytes = t3dd_base::saturated_u32_of(upload);
    device_on(Box::new(reference_backend_on(profile)), options)
}

/// The profile of a simulated adapter of Vulkan's column whose steps of the copies between a
/// buffer and a texture are `steps`.
fn texel_steps_profile(steps: [u32; 3]) -> CapabilityProfile {
    let mut profile = simulated_profile(ApiFamily::Vulkan, ALL_LINKS);
    let [from_texture, to_texture, rows] = steps;
    profile.limits.texture_to_buffer_align_bytes = from_texture;
    profile.limits.buffer_to_texture_align_bytes = to_texture;
    profile.limits.copy_row_pitch_align_bytes = rows;
    profile
}

/// A device of the reference backend on a simulated adapter of Vulkan's column.
pub(crate) fn device(options: &DeviceOptions) -> GpuDevice {
    device_on(Box::new(reference_backend()), options)
}

/// A realization for the tests: the reference backend, whose footprints are padded and
/// aligned to `align`, as an API may give them, whose memory in use is left unread when
/// `unread` says so, as an API may leave it, and whose budget is read from `budget` when a
/// test moves it from outside the device.
pub(crate) struct Probe {
    inner: ReferenceBackend,
    align: u64,
    unread: bool,
    budget: Option<&'static AtomicU64>,
    /// The calls of `open_upload_region` its devices received.
    openings: Arc<AtomicU32>,
    /// What its devices tell of their retirements, when a test watches them.
    watch: Option<Arc<Watch>>,
    /// Where its devices stop a creation, when a test arms it.
    stop: Option<&'static CreationStop>,
    /// What notes its drop, when a test reads the ends of its devices and its own.
    ends: Option<EndNote>,
    /// The step of a change of the upload ring its devices refuse (`RING_*`), when a test sets
    /// it.
    rings_refused: Option<&'static AtomicU8>,
    /// Whether its devices carry no kept form: `encode_kept` refuses, `gpu.path_blocked`.
    kept_blocked: bool,
    /// The calls of `encode` its devices received.
    encodes: Arc<AtomicU32>,
    /// What its devices change of the surfaces.
    surfaces: SurfaceProbe,
    /// The calls of their surfaces its devices received.
    surface_calls: Arc<AtomicU32>,
    /// The calls of `completed` its devices received.
    completed_calls: Arc<AtomicU32>,
    /// The passes of the tapes `encode` was told begin with a cut, in their order, when a test
    /// reads them.
    cut_passes: Option<Arc<Mutex<Vec<u32>>>>,
    /// The calls of `ring_ready` its devices answer `false` before forwarding.
    rings_unready: Arc<AtomicU32>,
}

/// What a `Probe` changes of the surfaces of its devices.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SurfaceProbe {
    /// Everything forwarded.
    Forward,
    /// Its devices say the current thread is never the main one.
    OffMain,
    /// Its devices pose neither a number of images nor a mode at a creation: refused by their
    /// name.
    WithoutChoices,
    /// Its surfaces take no delay of acquisition: the layer of the API bounds the wait.
    BoundByTheLayer,
    /// Its surfaces refuse every acquisition: their window became unavailable.
    AcquireRefused,
    /// The native call of the first present of each surface fails: its image is lost, never
    /// at the system again, until a recreation retires it.
    FirstPresentLost,
    /// Its surfaces announce `Fifo` alone, yet pass every mode asked to the reference: a
    /// realization that does not refuse a mode it does not announce.
    FifoAnnouncedOnly,
    /// The drop of each of its surfaces, once counted as a call, waits while `HOLD_SURFACE_DROP`
    /// is raised: a test reads what the layer holds while a native surface is still alive.
    HeldAtDrop,
    /// Its surfaces say the counts of a display link, which the reference has not:
    /// `LINK_DEPOSITS` updates deposited, `LINK_REPLACED` of them replaced.
    LinkCounted,
    /// Its surfaces leave one image at a time to the application, as a chain of an API may past
    /// the images it keeps, and say the time of a present one turn after the first that could:
    /// what the contract allows and the reference never does.
    Sparing,
}

/// Fixed (test): the updates deposited the surfaces of `SurfaceProbe::LinkCounted` say.
pub(crate) const LINK_DEPOSITS: u64 = 7;
/// Fixed (test): the updates replaced the surfaces of `SurfaceProbe::LinkCounted` say.
pub(crate) const LINK_REPLACED: u64 = 3;

/// Fixed (test): what the surfaces of `SurfaceProbe::HeldAtDrop` wait on as they drop.
pub(crate) static HOLD_SURFACE_DROP: AtomicBool = AtomicBool::new(false);

/// Fixed (test): the modes a surface of `SurfaceProbe::FifoAnnouncedOnly` announces.
const FIFO_ONLY: [PresentMode; 1] = [PresentMode::Fifo];

/// Fixed (test): a `Probe` refuses no step of a change of the upload ring.
pub(crate) const RING_CHANGES: u8 = 0;
/// Fixed (test): a `Probe` refuses to make a buffer of the upload ring.
pub(crate) const RING_NOT_MADE: u8 = 1;
/// Fixed (test): a `Probe` refuses the switch of the upload ring to a new buffer.
pub(crate) const RING_NOT_SWITCHED: u8 = 2;
/// Fixed (test): a `Probe` refuses the footprint of a buffer of upload memory.
pub(crate) const RING_NOT_MEASURED: u8 = 3;
/// Fixed (test): a `Probe` answers `Opened` to a switch to the ring in use, which its realization
/// refused: a realization that breaks its contract, taking that ring for a new one.
pub(crate) const RING_IN_USE_OPENED: u8 = 4;
/// Fixed (test): a `Probe` answers `Opened` to a switch to the ring in use once, as
/// [`RING_IN_USE_OPENED`], then refuses every switch, as [`RING_NOT_SWITCHED`].
pub(crate) const RING_IN_USE_OPENED_THEN_NOT_SWITCHED: u8 = 5;
/// Fixed (test): a `Probe` refuses to make a buffer of the upload ring once, then refuses no step.
pub(crate) const RING_NOT_MADE_ONCE: u8 = 6;

/// Fixed (test): what an `EndLog` says of a device dropped.
pub(crate) const DEVICE_ENDED: &str = "device";
/// Fixed (test): what an `EndLog` says of a system dropped, through the backend it held.
pub(crate) const SYSTEM_ENDED: &str = "system";

/// What a test reads of the ends of the devices of a `Probe` and of the `Probe` itself, the
/// backend its system holds: what dropped, in its order; and the service point of a device that
/// panics when the test asks it, and the card that reaches every value once the test says so,
/// without holding the device. Each end notes the thread it dropped on.
pub(crate) struct EndLog {
    ended: Mutex<Vec<(&'static str, std::thread::ThreadId)>>,
    panic_at_service: AtomicBool,
    every_value_reached: AtomicBool,
}

impl EndLog {
    /// A log with nothing ended.
    pub(crate) const fn new() -> Self {
        Self {
            ended: Mutex::new(Vec::new()),
            panic_at_service: AtomicBool::new(false),
            every_value_reached: AtomicBool::new(false),
        }
    }

    /// The card of the devices of the log reaches every value from now on.
    pub(crate) fn reach_every_value(&self) {
        self.every_value_reached.store(true, Ordering::SeqCst);
    }

    /// What dropped since the last call, in its order, with the thread it dropped on.
    pub(crate) fn taken_with_threads(&self) -> Vec<(&'static str, std::thread::ThreadId)> {
        core::mem::take(&mut *self.ended.locked())
    }

    /// What dropped since the last call, in its order.
    pub(crate) fn taken(&self) -> Vec<&'static str> {
        self.taken_with_threads()
            .into_iter()
            .map(|(what, _)| what)
            .collect()
    }

    /// The next service point of a device panics.
    pub(crate) fn panic_at_next_service(&self) {
        self.panic_at_service.store(true, Ordering::SeqCst);
    }
}

/// Notes in its log, as it drops, the end of what holds it.
struct EndNote {
    log: &'static EndLog,
    what: &'static str,
}

impl Drop for EndNote {
    fn drop(&mut self) {
        self.log
            .ended
            .locked()
            .push((self.what, std::thread::current().id()));
    }
}

/// Where the next creation of a view or of a placed resource of a device of `Probe` stops, once
/// a test arms it: at a rendezvous with the test's thread once the layer took its dependant,
/// then at a second one, after which the realization refuses it. No timed wait.
pub(crate) struct CreationStop {
    armed: AtomicBool,
    meeting: Barrier,
}

impl CreationStop {
    /// A stop not armed.
    pub(crate) const fn new() -> Self {
        Self {
            armed: AtomicBool::new(false),
            meeting: Barrier::new(2),
        }
    }

    /// Stops the next creation of a view or of a placed resource.
    pub(crate) fn arm(&self) {
        self.armed.store(true, Ordering::SeqCst);
    }

    /// Meets the creation stopped: the first time, its dependant is taken; the second, it is
    /// let go, to be refused.
    pub(crate) fn meet(&self) {
        self.meeting.wait();
    }

    /// What the thread of a creation that may stop here holds while it creates: dropped, on a
    /// return as on a panic, it meets the test twice in the place of a creation that ended
    /// without the stop, so that the test sees a wrong result and fails, never waits.
    pub(crate) fn creating(&self) -> OwedMeetings<'_> {
        OwedMeetings {
            stop: self,
            by: Owing::Creation,
        }
    }

    /// What the thread of the test holds between its two meetings: dropped, on a return as on
    /// a panic, it makes the second, so that the creation is never left waiting.
    pub(crate) fn between(&self) -> OwedMeetings<'_> {
        OwedMeetings {
            stop: self,
            by: Owing::Test,
        }
    }

    /// Whether `request` is the creation this stop waits for: then it meets the test twice.
    fn stops(&self, request: &CreateRequest<'_>) -> bool {
        let named = matches!(
            request,
            CreateRequest::View { .. }
                | CreateRequest::Buffer { at: Some(_), .. }
                | CreateRequest::Texture { at: Some(_), .. }
        );
        if !named || !self.armed.swap(false, Ordering::SeqCst) {
            return false;
        }
        self.meet();
        self.meet();
        true
    }
}

/// Which thread owes the meetings of an `OwedMeetings`.
enum Owing {
    /// The creation: both, when the stop was never served.
    Creation,
    /// The test: the second.
    Test,
}

/// The meetings of a `CreationStop` a thread owes, made as it drops.
pub(crate) struct OwedMeetings<'s> {
    stop: &'s CreationStop,
    by: Owing,
}

impl Drop for OwedMeetings<'_> {
    fn drop(&mut self) {
        match self.by {
            Owing::Creation => {
                if self.stop.armed.swap(false, Ordering::SeqCst) {
                    self.stop.meet();
                    self.stop.meet();
                }
            }
            Owing::Test => self.stop.meet(),
        }
    }
}

/// What a test watches of the retirements of a device of `Probe`.
#[derive(Default)]
struct Watch {
    /// The device, whose service point `retire` runs before it forwards.
    device: OnceLock<Weak<GpuDevice>>,
    /// The native slots `retire` was told of.
    announced: Mutex<Vec<NativeSlot>>,
    /// The releases asked for a native slot `retire` was not told of yet.
    early: AtomicU32,
    /// Whether `retire` refuses.
    refuse: AtomicBool,
    /// The calls of `retire` it refused.
    refused: AtomicU32,
    /// Whether `retire` forwards without its service point: for a destruction under the lock
    /// of the blocks, which that service point would take again.
    quiet: AtomicBool,
    /// What the next creation of a view does to the resource it names, once.
    view_hook: Mutex<Option<ViewHook>>,
    /// Whether `is_ready` says no object is ready yet, as a realization says of a buffer whose
    /// memory is not resident.
    unready: AtomicBool,
}

/// Where the next creation of a view of a watched device destroys the resource it names: in
/// the middle of its creation, after the layer took its dependant on the resource.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ViewHook {
    /// Before the view is forwarded: the realization refuses it.
    Before,
    /// Before the view is forwarded, then a service point, which parks the resource on the
    /// dependant the view took: the realization refuses the view.
    BeforeThenServe,
    /// Once the realization made the view, before the layer publishes it.
    After,
}

impl Watch {
    /// Sets `hook` for the next creation of a view.
    fn set_view_hook(&self, hook: ViewHook) {
        *self.view_hook.locked() = Some(hook);
    }

    /// The device watched, while it lives.
    fn device(&self) -> Arc<GpuDevice> {
        self.device
            .get()
            .and_then(Weak::upgrade)
            .unwrap_or_else(|| panic!("the watched device lives"))
    }
}

/// The object a view of `resource` names.
fn object_of(resource: ViewResource) -> DeviceObject {
    match resource {
        ViewResource::Buffer(buffer) => DeviceObject::Buffer(buffer),
        ViewResource::Texture(texture) => DeviceObject::Texture(texture),
    }
}

impl GpuBackend for Probe {
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError> {
        self.inner.adapters()
    }

    fn open(
        &mut self,
        adapter: AdapterId,
        capabilities: &GpuCapabilities,
        options: &DeviceOptions,
    ) -> Result<Box<dyn DeviceBackend>, GpuError> {
        Ok(Box::new(ProbeDevice {
            inner: self.inner.open(adapter, capabilities, options)?,
            align: self.align,
            unread: self.unread,
            budget: self.budget,
            openings: Arc::clone(&self.openings),
            watch: self.watch.clone(),
            stop: self.stop,
            ends: self.ends.as_ref().map(|note| EndNote {
                log: note.log,
                what: DEVICE_ENDED,
            }),
            rings_refused: self.rings_refused,
            kept_blocked: self.kept_blocked,
            encodes: Arc::clone(&self.encodes),
            surfaces: self.surfaces,
            surface_calls: Arc::clone(&self.surface_calls),
            completed_calls: Arc::clone(&self.completed_calls),
            cut_passes: self.cut_passes.clone(),
            rings_unready: Arc::clone(&self.rings_unready),
        }))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A device of `Probe`: every call goes to the reference device it opened, but the three
/// readings `Probe` changes.
struct ProbeDevice {
    inner: Box<dyn DeviceBackend>,
    align: u64,
    unread: bool,
    budget: Option<&'static AtomicU64>,
    openings: Arc<AtomicU32>,
    watch: Option<Arc<Watch>>,
    stop: Option<&'static CreationStop>,
    ends: Option<EndNote>,
    rings_refused: Option<&'static AtomicU8>,
    kept_blocked: bool,
    encodes: Arc<AtomicU32>,
    surfaces: SurfaceProbe,
    surface_calls: Arc<AtomicU32>,
    completed_calls: Arc<AtomicU32>,
    cut_passes: Option<Arc<Mutex<Vec<u32>>>>,
    rings_unready: Arc<AtomicU32>,
}

impl DeviceSurfaceBackend for ProbeDevice {
    fn create_surface(
        &self,
        target: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
        making: SurfaceMaking,
    ) -> Result<Box<dyn SurfaceBackend>, GpuError> {
        if self.surfaces == SurfaceProbe::WithoutChoices {
            if desc.images.is_some() {
                return Err(GpuError::PathBlocked {
                    capability: "surface_images",
                    reason: "not_carried",
                });
            }
            if desc.present_mode.is_some() {
                return Err(GpuError::PathBlocked {
                    capability: "present_mode_at_creation",
                    reason: "not_carried",
                });
            }
        }
        let inner = self.inner.create_surface(target, desc, path, making)?;
        Ok(Box::new(CountedSurface {
            inner,
            calls: Arc::clone(&self.surface_calls),
            probe: self.surfaces,
            lost_one: false,
            image_out: false,
            turns_late: 0,
        }))
    }

    fn on_main_thread(&self) -> bool {
        self.surfaces != SurfaceProbe::OffMain && self.inner.on_main_thread()
    }
}

/// A surface whose every call is counted, then forwarded.
struct CountedSurface {
    inner: Box<dyn SurfaceBackend>,
    calls: Arc<AtomicU32>,
    /// What it changes: no delay of acquisition taken, every acquisition refused, or its first
    /// present lost.
    probe: SurfaceProbe,
    /// Whether it lost a present already.
    lost_one: bool,
    /// Whether an image is acquired, neither presented nor let go: `SurfaceProbe::Sparing`.
    image_out: bool,
    /// The turns before the time of its last present is said: `SurfaceProbe::Sparing`.
    turns_late: u32,
}

impl CountedSurface {
    /// Counts a call.
    fn called(&self) {
        self.calls.fetch_add(1, Ordering::SeqCst);
    }
}

impl Drop for CountedSurface {
    /// Its end is counted as a call: a test reads when the native surface dropped.
    fn drop(&mut self) {
        self.called();
        if self.probe == SurfaceProbe::HeldAtDrop {
            while HOLD_SURFACE_DROP.load(Ordering::SeqCst) {
                std::thread::yield_now();
            }
        }
    }
}

impl SurfaceBackend for CountedSurface {
    fn formats(&self) -> &[SurfaceFormat] {
        self.called();
        self.inner.formats()
    }
    fn present_modes(&self) -> &[PresentMode] {
        self.called();
        if self.probe == SurfaceProbe::FifoAnnouncedOnly {
            return &FIFO_ONLY;
        }
        self.inner.present_modes()
    }
    fn extent(&self) -> [u32; EXTENT_AXES] {
        self.called();
        self.inner.extent()
    }
    fn window_kind(&self) -> WindowKind {
        self.called();
        self.inner.window_kind()
    }
    fn takes_acquire_timeout(&self) -> bool {
        self.called();
        self.probe != SurfaceProbe::BoundByTheLayer && self.inner.takes_acquire_timeout()
    }
    fn case_bound(&self) -> u32 {
        self.called();
        self.inner.case_bound()
    }
    fn images(&self) -> u32 {
        self.called();
        self.inner.images()
    }
    fn present_mode(&self) -> PresentMode {
        self.called();
        self.inner.present_mode()
    }
    fn acquire(
        &mut self,
        lent: &SurfaceTarget,
        timeout: NanoDuration,
    ) -> Result<Option<ChainImage>, GpuError> {
        self.called();
        if self.probe == SurfaceProbe::AcquireRefused {
            return Err(GpuError::SurfaceWindowUnavailable);
        }
        if self.probe == SurfaceProbe::Sparing && self.image_out {
            return Ok(None);
        }
        let acquired = self.inner.acquire(lent, timeout)?;
        self.image_out = acquired.is_some();
        Ok(acquired)
    }
    fn abandon(&mut self, image: ChainImage) {
        self.called();
        self.image_out = false;
        self.inner.abandon(image);
    }
    fn present(
        &mut self,
        lent: &SurfaceTarget,
        batch: &mut NativeBatch,
        frame: FrameIndex,
        image: ChainImage,
        output: Option<CopiedOutput>,
        target: Option<Nanos>,
    ) -> Result<TargetTime, GpuError> {
        self.called();
        if self.probe == SurfaceProbe::FirstPresentLost && !self.lost_one {
            self.lost_one = true;
            return Err(GpuError::NativeRefused {
                object: "the first present of a surface",
            });
        }
        self.image_out = false;
        self.turns_late = 2;
        self.inner
            .present(lent, batch, frame, image, output, target)
    }
    fn configure(
        &mut self,
        lent: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
    ) -> Result<(), GpuError> {
        self.called();
        self.inner.configure(lent, desc, path)
    }
    fn set_hdr_metadata(
        &mut self,
        lent: &SurfaceTarget,
        metadata: &HdrMetadata,
    ) -> Result<(), GpuError> {
        self.called();
        self.inner.set_hdr_metadata(lent, metadata)
    }
    fn recreate(
        &mut self,
        lent: &SurfaceTarget,
        extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError> {
        self.called();
        self.inner.recreate(lent, extent)
    }
    fn resize_layer(
        &mut self,
        lent: &SurfaceTarget,
        extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError> {
        self.called();
        self.inner.resize_layer(lent, extent)
    }
    fn presented_times(&self) -> &[PresentedTime] {
        self.called();
        let times = self.inner.presented_times();
        match times.split_last() {
            Some((_, before)) if self.probe == SurfaceProbe::Sparing && self.turns_late > 0 => {
                before
            }
            _ => times,
        }
    }
    fn counters(&self) -> SurfaceCounters {
        self.called();
        let counters = self.inner.counters();
        if self.probe == SurfaceProbe::LinkCounted {
            return SurfaceCounters {
                link_deposits: LINK_DEPOSITS,
                link_replaced: LINK_REPLACED,
                ..counters
            };
        }
        counters
    }
    fn display_link(
        &mut self,
        lent: &SurfaceTarget,
        desc: &DisplayLinkDesc,
        sink: DisplayLinkSink,
    ) -> Result<Box<dyn DisplayLinkBackend>, GpuError> {
        self.called();
        self.inner.display_link(lent, desc, sink)
    }
    fn link_update(&mut self) -> Option<LinkUpdate> {
        self.called();
        self.turns_late = self.turns_late.saturating_sub(1);
        self.inner.link_update()
    }
    fn wait_frame_latency(
        &mut self,
        lent: &SurfaceTarget,
        timeout: NanoDuration,
    ) -> Result<bool, GpuError> {
        self.called();
        self.inner.wait_frame_latency(lent, timeout)
    }
    fn set_present_mode(
        &mut self,
        lent: &SurfaceTarget,
        mode: PresentMode,
    ) -> Result<(), GpuError> {
        self.called();
        self.inner.set_present_mode(lent, mode)
    }
}

/// A device of the reference backend opened with `options` on the probe `probe` makes around a
/// counter, and that counter.
fn device_counting(
    options: &DeviceOptions,
    probe: impl FnOnce(Arc<AtomicU32>) -> Probe,
) -> (GpuDevice, Arc<AtomicU32>) {
    let counter = Arc::new(AtomicU32::new(0));
    let device = device_on(Box::new(probe(Arc::clone(&counter))), options);
    (device, counter)
}

/// A device of the reference backend opened with `options` whose surfaces are changed as
/// `surfaces` says, and the count of the calls its surfaces receive.
pub(crate) fn device_probing_surfaces(
    surfaces: SurfaceProbe,
    options: &DeviceOptions,
) -> (GpuDevice, Arc<AtomicU32>) {
    device_counting(options, |counter| Probe {
        surfaces,
        surface_calls: counter,
        ..Probe::forwarding()
    })
}

/// A device of the reference backend opened with `options`, and the count of the calls of
/// `completed` it receives.
pub(crate) fn device_counting_completed(options: &DeviceOptions) -> (GpuDevice, Arc<AtomicU32>) {
    device_counting(options, |counter| Probe {
        completed_calls: counter,
        ..Probe::forwarding()
    })
}

impl ProbeDevice {
    /// Whether the test refuses the step `step` of a change of the upload ring now.
    fn refuses_ring(&self, step: u8) -> bool {
        self.rings_refused
            .is_some_and(|refused| refused.load(Ordering::SeqCst) == step)
    }
}

impl DeviceBackend for ProbeDevice {
    fn as_any(&self) -> &dyn Any {
        self.inner.as_any()
    }

    fn set_watch_slice(&self, slice_us: u32) {
        self.inner.set_watch_slice(slice_us);
    }

    fn api_validation(&self) -> bool {
        self.inner.api_validation()
    }

    fn judges_declared_accesses(&self) -> bool {
        self.inner.judges_declared_accesses()
    }

    fn has_layouts(&self) -> bool {
        self.inner.has_layouts()
    }
}

impl SubmitBackend for ProbeDevice {
    fn encode(
        &self,
        block: &[&CommandTape],
        handles: &HandleTable<'_>,
        part: u32,
        cuts: HeadCuts,
        out: &mut NativeBatch,
    ) -> EncodeReport {
        self.encodes.fetch_add(1, Ordering::SeqCst);
        if let Some(passes) = &self.cut_passes {
            let mut passes = passes.locked();
            for rank in cuts.ranks() {
                if let Some(tape) = block.get(widen(*rank)) {
                    passes.push(tape.header().pass);
                }
            }
        }
        self.inner.encode(block, handles, part, cuts, out)
    }

    fn reserve_image_pools(&self, region: u32, parts: u32) -> Result<u32, GpuError> {
        self.inner.reserve_image_pools(region, parts)
    }

    fn encode_kept(
        &self,
        tape: &CommandTape,
        handles: &HandleTable<'_>,
        queue: NativeQueue,
    ) -> Result<KeptBatch, GpuError> {
        if self.kept_blocked {
            return Err(GpuError::PathBlocked {
                capability: "kept_forms",
                reason: "a realization of the tests that carries no kept form",
            });
        }
        self.inner.encode_kept(tape, handles, queue)
    }

    fn submit(
        &self,
        queue: NativeQueue,
        batches: &mut BatchList,
        waits: &[NativeWait],
    ) -> Result<u64, GpuError> {
        self.inner.submit(queue, batches, waits)
    }

    fn discard(&self, batches: &mut BatchList) -> Result<(), GpuError> {
        self.inner.discard(batches)
    }

    fn verify_kept(&self, queue: NativeQueue, kept: &KeptBatch) -> Result<(), KeptStale> {
        self.inner.verify_kept(queue, kept)
    }

    fn wait_any(&self, armed: &[NativeWait], timeout: NanoDuration) -> WaitOutcome {
        self.inner.wait_any(armed, timeout)
    }

    fn cut_wait(&self) {
        self.inner.cut_wait();
    }

    fn wake_wait(&self) {
        self.inner.wake_wait();
    }

    fn create_readback_ring(&self, slots: u32, slot_bytes: u64) -> Result<ReadRingId, GpuError> {
        self.inner.create_readback_ring(slots, slot_bytes)
    }

    fn release_readback_ring(&self, ring: ReadRingId) -> Result<(), GpuError> {
        self.inner.release_readback_ring(ring)
    }

    fn read_slot(
        &self,
        ring: ReadRingId,
        slot: u32,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<SlotRead, GpuError> {
        self.inner.read_slot(ring, slot, read)
    }

    fn abandon_slot(&self, ring: ReadRingId, slot: u32) -> Result<(), GpuError> {
        self.inner.abandon_slot(ring, slot)
    }

    fn ring_ready(&self, ring: ReadRingId) -> bool {
        let unready = self
            .rings_unready
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .is_ok();
        !unready && self.inner.ring_ready(ring)
    }

    fn count_background_reserves(&self, queue: NativeQueue) -> ReserveCount {
        self.inner.count_background_reserves(queue)
    }
}

impl ObjectBackend for ProbeDevice {
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError> {
        if self.stop.is_some_and(|stop| stop.stops(request)) {
            return Err(GpuError::NativeRefused {
                object: "a creation the test stopped",
            });
        }
        let ring = matches!(
            request,
            CreateRequest::Buffer {
                upload_ring: true,
                ..
            }
        );
        let once = |refused: &AtomicU8| {
            let (from, to) = (RING_NOT_MADE_ONCE, RING_CHANGES);
            refused
                .compare_exchange(from, to, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        };
        if ring && (self.refuses_ring(RING_NOT_MADE) || self.rings_refused.is_some_and(once)) {
            return Err(GpuError::NativeRefused {
                object: "a buffer of the upload ring the test refused",
            });
        }
        let hooked = match (&self.watch, request) {
            (Some(watch), CreateRequest::View { desc, .. }) => watch
                .view_hook
                .locked()
                .take()
                .map(|hook| (watch.device(), hook, object_of(desc.resource))),
            _ => None,
        };
        let Some((device, hook, resource)) = hooked else {
            return self.inner.create(request);
        };
        let destroy = || {
            device
                .destroy(resource)
                .unwrap_or_else(|error| panic!("the resource destroyed: {error}"));
        };
        match hook {
            ViewHook::Before => {
                destroy();
                self.inner.create(request)
            }
            ViewHook::BeforeThenServe => {
                destroy();
                device.serve_objects();
                assert_eq!(
                    device.waiting_on_views(),
                    1,
                    "the resource parks on the view being made"
                );
                self.inner.create(request)
            }
            ViewHook::After => {
                let made = self.inner.create(request);
                destroy();
                made
            }
        }
    }

    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError> {
        let Some(watch) = &self.watch else {
            return self.inner.retire(slot);
        };
        if watch.refuse.load(Ordering::Relaxed) {
            watch.refused.fetch_add(1, Ordering::Relaxed);
            return Err(GpuError::NativeRefused {
                object: "a retirement",
            });
        }
        // A service point runs before the realization is told: it sees no request yet.
        if !watch.quiet.load(Ordering::Relaxed)
            && let Some(device) = watch.device.get().and_then(Weak::upgrade)
        {
            device.serve_objects();
        }
        watch.announced.locked().push(slot);
        self.inner.retire(slot)
    }

    fn release(&self, slot: NativeSlot) -> Result<Released, NotYet> {
        if let Some(watch) = &self.watch {
            let announced = watch.announced.locked().contains(&slot);
            if !announced {
                watch.early.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.inner.release(slot)
    }

    fn service(&self) -> ServiceNote {
        if let Some(note) = &self.ends
            && note.log.panic_at_service.swap(false, Ordering::SeqCst)
        {
            panic!("the service point of the device panics, as the test asks");
        }
        self.inner.service()
    }

    fn heap_bytes(&self, heap: NativeSlot) -> Result<u64, GpuError> {
        self.inner.heap_bytes(heap)
    }

    fn is_ready(&self, slot: NativeSlot) -> bool {
        let unready = self
            .watch
            .as_ref()
            .is_some_and(|watch| watch.unready.load(Ordering::Relaxed));
        !unready && self.inner.is_ready(slot)
    }

    fn completed(&self, queue: NativeQueue) -> u64 {
        self.completed_calls.fetch_add(1, Ordering::SeqCst);
        if self
            .ends
            .as_ref()
            .is_some_and(|note| note.log.every_value_reached.load(Ordering::SeqCst))
        {
            return u64::MAX;
        }
        self.inner.completed(queue)
    }

    fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError> {
        if let ResourceDesc::Buffer(desc) = resource
            && desc.kind == MemoryKind::Upload
            && self.refuses_ring(RING_NOT_MEASURED)
        {
            return Err(GpuError::NativeRefused {
                object: "the footprint of a buffer of upload memory the test refused",
            });
        }
        let footprint = self.inner.footprint(resource)?;
        Ok(Footprint {
            bytes: footprint.bytes.next_multiple_of(self.align),
            align: footprint.align.max(self.align),
        })
    }

    fn memory(&self) -> MemoryReading {
        let reading = self.inner.memory();
        MemoryReading {
            budget_bytes: self.budget.map_or(reading.budget_bytes, |budget| {
                budget.load(Ordering::Relaxed)
            }),
            used_bytes: reading.used_bytes.filter(|_| !self.unread),
        }
    }

    fn open_upload_region(
        &self,
        region: u32,
        after: Option<NativeWait>,
    ) -> Result<RegionOutcome, GpuError> {
        self.openings.fetch_add(1, Ordering::Relaxed);
        self.inner.open_upload_region(region, after)
    }

    fn upload_write(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<u64, GpuError> {
        self.inner.upload_write(region, bytes, write)
    }

    fn upload_taken(&self, region: u32) -> Result<u64, GpuError> {
        self.inner.upload_taken(region)
    }

    fn upload_idle(&self) -> bool {
        self.inner.upload_idle()
    }

    fn switch_upload_ring(&self, ring: NativeSlot) -> Result<RegionOutcome, GpuError> {
        if self.refuses_ring(RING_NOT_SWITCHED) {
            return Err(GpuError::NativeRefused {
                object: "a switch of the upload ring the test refused",
            });
        }
        let answer = self.inner.switch_upload_ring(ring);
        let in_use = answer
            == Err(GpuError::UsageMismatch {
                what: "a switch to the upload ring in use",
            });
        if in_use && self.refuses_ring(RING_IN_USE_OPENED) {
            return Ok(RegionOutcome::Opened);
        }
        if in_use
            && let Some(step) = self.rings_refused
            && step
                .compare_exchange(
                    RING_IN_USE_OPENED_THEN_NOT_SWITCHED,
                    RING_NOT_SWITCHED,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                )
                .is_ok()
        {
            return Ok(RegionOutcome::Opened);
        }
        answer
    }

    fn native_table(&self) -> NativeTableReading {
        self.inner.native_table()
    }

    fn boundary_word(&self, slot: NativeSlot) -> u64 {
        self.inner.boundary_word(slot)
    }
}

/// A device of `Probe` opened with `options`, its footprints aligned to `align`, its memory in
/// use unread when `unread` says so, its calls of `open_upload_region` counted in `openings`.
fn probe_device(
    align: u64,
    unread: bool,
    openings: &Arc<AtomicU32>,
    options: &DeviceOptions,
) -> GpuDevice {
    device_on(
        Box::new(Probe {
            align,
            unread,
            openings: Arc::clone(openings),
            ..Probe::forwarding()
        }),
        options,
    )
}

impl Probe {
    /// The reference backend over one simulated adapter of Vulkan's column, every call
    /// forwarded as it is.
    fn forwarding() -> Self {
        Self {
            inner: reference_backend(),
            align: 1,
            unread: false,
            budget: None,
            openings: Arc::default(),
            watch: None,
            stop: None,
            ends: None,
            rings_refused: None,
            kept_blocked: false,
            encodes: Arc::default(),
            surfaces: SurfaceProbe::Forward,
            surface_calls: Arc::default(),
            completed_calls: Arc::default(),
            cut_passes: None,
            rings_unready: Arc::default(),
        }
    }
}

/// A device of the reference backend with the default options whose budget is read from
/// `budget`, which a test moves.
pub(crate) fn device_with_budget(budget: &'static AtomicU64) -> GpuDevice {
    // Footprints of one byte pages: those of the bytes asked.
    device_with_budget_in_pages(budget, 1)
}

/// A device of the reference backend with the default options whose budget is read from
/// `budget`, which a test moves, and whose footprints are rounded up to `page` bytes, as a
/// realization that adds to the bytes of a buffer may.
pub(crate) fn device_with_budget_in_pages(budget: &'static AtomicU64, page: u64) -> GpuDevice {
    device_on(
        Box::new(Probe {
            align: page,
            ..budget_read_from(budget)
        }),
        &DeviceOptions::default(),
    )
}

/// A device of the reference backend opened with `options`, and the count of the calls of
/// `encode` it receives.
pub(crate) fn device_counting_encodes(options: &DeviceOptions) -> (GpuDevice, Arc<AtomicU32>) {
    device_counting(options, |counter| Probe {
        encodes: counter,
        ..Probe::forwarding()
    })
}

/// A device of the reference backend opened with `options`, and the passes of the tapes its
/// `encode` is told begin with a cut, in their order.
pub(crate) fn device_noting_cuts(options: &DeviceOptions) -> (GpuDevice, Arc<Mutex<Vec<u32>>>) {
    let passes = Arc::new(Mutex::new(Vec::new()));
    let device = device_on(
        Box::new(Probe {
            cut_passes: Some(Arc::clone(&passes)),
            ..Probe::forwarding()
        }),
        options,
    );
    (device, passes)
}

/// A device of the reference backend whose `ring_ready` says `false` the next times its count
/// says, as a realization that makes a ring resident at a service point; the count.
pub(crate) fn device_with_rings_unready(options: &DeviceOptions) -> (GpuDevice, Arc<AtomicU32>) {
    device_counting(options, |counter| Probe {
        rings_unready: counter,
        ..Probe::forwarding()
    })
}

/// A device of the reference backend that carries no kept form: its `encode_kept` refuses,
/// `gpu.path_blocked`, as the contract lets a realization do.
pub(crate) fn device_without_kept_forms() -> GpuDevice {
    device_on(
        Box::new(Probe {
            kept_blocked: true,
            ..Probe::forwarding()
        }),
        &DeviceOptions::default(),
    )
}

/// The reference backend over one simulated adapter of Vulkan's column, whose devices read
/// their budget from `budget`: what a module of the tests opens, for a test that moves the
/// budget of a device it cannot reach.
pub(crate) fn budget_read_from(budget: &'static AtomicU64) -> Probe {
    Probe {
        budget: Some(budget),
        ..Probe::forwarding()
    }
}

/// The reference backend over one simulated adapter of Vulkan's column, whose devices refuse
/// the step of a change of the upload ring `step` holds (`RING_*`): what a module of the tests
/// opens, for a test that refuses a change of the ring of a device it cannot reach.
pub(crate) fn ring_changes_refused_by(step: &'static AtomicU8) -> Probe {
    Probe {
        rings_refused: Some(step),
        ..Probe::forwarding()
    }
}

/// A device of [`ring_changes_refused_by`] `step`, opened with the default options.
pub(crate) fn device_with_ring_changes_refused_by(step: &'static AtomicU8) -> GpuDevice {
    device_on(
        Box::new(ring_changes_refused_by(step)),
        &DeviceOptions::default(),
    )
}

/// The reference backend over one simulated adapter of Vulkan's column, whose devices stop a
/// creation at `stop` once a test arms it: what a module of the tests opens, for a test that
/// refuses a creation while another thread destroys what it names.
pub(crate) fn stopped_at(stop: &'static CreationStop) -> Probe {
    Probe {
        stop: Some(stop),
        ..Probe::forwarding()
    }
}

/// The reference backend over one simulated adapter of Vulkan's column, whose drop and those
/// of its devices `log` notes: what a module of the tests opens, for a test that reads the
/// order in which a device and its system end.
pub(crate) fn ends_noted_in(log: &'static EndLog) -> Probe {
    Probe {
        ends: Some(EndNote {
            log,
            what: SYSTEM_ENDED,
        }),
        ..Probe::forwarding()
    }
}

/// A device of `Probe` whose retirements `watch` sees: its `retire` runs a service point of
/// the device before it forwards, and its `release` counts the slots it was not told of.
fn watched_device(watch: &Arc<Watch>) -> Arc<GpuDevice> {
    let device = Arc::new(device_on(
        Box::new(Probe {
            watch: Some(Arc::clone(watch)),
            ..Probe::forwarding()
        }),
        &DeviceOptions::default(),
    ));
    let _ = watch.device.set(Arc::downgrade(&device));
    device
}

/// Options whose compute queue is native: four native queues.
pub(crate) fn every_queue_native() -> DeviceOptions {
    let queue = GpuQueueSettings {
        compute: QueueChoice::Native,
        ..GpuQueueSettings::default()
    };
    let force = GpuPathSettings::default().force;
    let paths = PathSettingValues {
        queue: &queue,
        tile: Default::default(),
        mesh: Default::default(),
        rays: Default::default(),
        indirect_max_level: None,
        force: &force,
    }
    .forces()
    .unwrap_or_else(|capability| panic!("{capability} takes the value written"));
    DeviceOptions {
        paths,
        ..DeviceOptions::default()
    }
}

/// The realization of `device`.
pub(crate) fn reference(device: &GpuDevice) -> &ReferenceDevice {
    device
        .realization()
        .downcast_ref()
        .unwrap_or_else(|| panic!("a device of the reference backend"))
}

/// Encodes `tapes` into a new batch of `kind` on the native queue `queue` of the reference
/// realization of `device`: the batch and the report.
pub(crate) fn encoded_on(
    device: &GpuDevice,
    queue: NativeQueue,
    kind: BatchKind,
    tapes: &[&crate::tape::recorder::CommandTape],
) -> (NativeBatch, EncodeReport) {
    let mut batch = NativeBatch::empty(kind, queue);
    let report = reference(device).encode(tapes, &device.handles(), 0, HeadCuts::NONE, &mut batch);
    (batch, report)
}

/// Submits `batch` alone on the native queue `queue` of the reference realization of `device`:
/// the value it signals.
pub(crate) fn submitted_on(
    device: &GpuDevice,
    queue: NativeQueue,
    batch: NativeBatch,
) -> Result<u64, crate::GpuError> {
    let mut list = BatchList::with_capacity(1);
    assert!(list.push(batch).is_ok());
    reference(device).submit(queue, &mut list, &[])
}

/// The account of the objects of these tests.
fn test_account() -> MemoryAccount {
    declare_account("test.gpu").unwrap_or_else(|_| panic!("an account"))
}

/// The name of the objects of these tests.
fn test_name() -> NameId {
    intern("test").unwrap_or_else(|_| panic!("a name"))
}

/// The bytes of a buffer that takes an allocation of its own on `device`: twice its
/// threshold, read from the device rather than from its rule.
pub(crate) fn own_bytes(device: &GpuDevice) -> u64 {
    device.objects.dedicated_min_bytes() * 2
}

/// A texture that takes an allocation of its own on `device`: the smallest square side whose
/// texels reach its threshold.
fn own_texture(device: &GpuDevice) -> TextureDesc {
    let threshold = device.objects.dedicated_min_bytes();
    // At most one doubling per bit of a side: past them, no side reaches the threshold.
    (0..u32::BITS)
        .map(|power| texture_desc(1 << power))
        .find(|desc| desc.packed_bytes() >= threshold)
        .unwrap_or_else(|| panic!("no side of a texture reaches {threshold} bytes"))
}

/// Sends every span `ranges` marked to `seen`, none refused.
fn send_all(ranges: &mut RangeBuffer, seen: &mut dyn FnMut(u64, &[u8])) {
    ranges
        .send(&mut |offset, bytes| {
            seen(offset, bytes);
            Ok(length_of(bytes))
        })
        .unwrap_or_else(|error| panic!("sent: {error}"));
}

/// A heap of `bytes` in the memory of the device.
pub(crate) fn heap_desc(bytes: u64) -> HeapDesc {
    HeapDesc {
        bytes,
        kind: MemoryKind::Device,
        account: test_account(),
        name: test_name(),
    }
}

/// A buffer of `bytes` of device memory, read and written by shaders.
pub(crate) fn buffer_desc(bytes: u64) -> BufferDesc {
    BufferDesc {
        bytes,
        kind: MemoryKind::Device,
        usage: BufferUsage::SHADER_READ
            .with(BufferUsage::SHADER_WRITE)
            .with(BufferUsage::COPY_DESTINATION),
        account: test_account(),
        name: test_name(),
    }
}

/// A buffer of `bytes` bytes on `device` (`buffer_desc`), a source and a target of copies, of
/// `usage` too.
pub(crate) fn buffer_with(device: &GpuDevice, bytes: u64, usage: BufferUsage) -> BufferId {
    let desc = buffer_desc(bytes);
    let desc = BufferDesc {
        usage: desc.usage.with(BufferUsage::COPY_SOURCE).with(usage),
        ..desc
    };
    device
        .create_buffer(&desc, None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"))
}

/// A texture of `side` × `side` texels.
pub(crate) fn texture_desc(side: u32) -> TextureDesc {
    TextureDesc::one_level(
        [side, side],
        TextureFormat::Rgba8Unorm,
        TextureUsage::SHADER_READ,
        test_account(),
        test_name(),
    )
}

/// Submits nothing on every native queue of `device`: the values each signals.
fn submit_everywhere(device: &GpuDevice) -> Vec<(NativeQueue, u64)> {
    let queues = device.queues();
    (0..queues.native_count())
        .map(|queue| {
            let queue = NativeQueue(queue);
            (queue, reference(device).simulate_submission(queue))
        })
        .collect()
}

/// Submits nothing on every native queue of `device`, then lets each reach what it signals:
/// every queue past everything retired before.
fn pass_every_queue(device: &GpuDevice) {
    for (queue, value) in submit_everywhere(device) {
        reference(device).simulate_progress(queue, value);
    }
}

#[test]
fn retired_resource_outlives_every_queue() {
    let device = device(&every_queue_native());
    assert_eq!(device.queues().native_count(), 4);
    let small = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    let own = device
        .create_buffer(&buffer_desc(own_bytes(&device)), None)
        .unwrap_or_else(|error| panic!("a buffer of its own: {error}"));
    let submitted = submit_everywhere(&device);
    for buffer in [small, own] {
        device
            .destroy(DeviceObject::Buffer(buffer))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    for (rank, &(queue, value)) in submitted.iter().enumerate() {
        let report = device.serve_objects();
        assert_eq!(
            report.released, 0,
            "released before queue {rank} reached its value"
        );
        assert_eq!(report.waiting, 2);
        assert!(
            device
                .resource(DeviceObject::Buffer(small))
                .is_some_and(|entry| entry.retiring)
        );
        reference(&device).simulate_progress(queue, value);
    }
    let report = device.serve_objects();
    assert_eq!(report.released, 2, "every queue passed both");
    assert_eq!(report.waiting, 0);
    for buffer in [small, own] {
        assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
        assert_eq!(
            device.destroy(DeviceObject::Buffer(buffer)),
            Err(GpuError::StaleHandle { object: "buffer" })
        );
    }
}

#[test]
fn double_retire_is_refused() {
    let device = device(&DeviceOptions::default());
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    assert_eq!(device.destroy(DeviceObject::Buffer(buffer)), Ok(()));
    assert_eq!(
        device.destroy(DeviceObject::Buffer(buffer)),
        Err(GpuError::AlreadyRetiring)
    );
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(
        device.destroy(DeviceObject::Buffer(buffer)),
        Err(GpuError::StaleHandle { object: "buffer" })
    );
}

#[test]
fn null_descriptor_after_release() {
    let device = device(&DeviceOptions::default());
    let texture = device
        .create_texture(&texture_desc(16), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let buffer = device
        .create_buffer(&buffer_desc(1_024), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let texture_view = view_of(&device, ViewResource::Texture(texture));
    let buffer_view = view_of(&device, ViewResource::Buffer(buffer));
    let case = |view: ViewId| reference(&device).resource_case(view.index());
    assert!(matches!(
        case(texture_view),
        Some(CaseContent::Object { .. })
    ));
    let main = device.queues().native(QueueRole::Main);
    let value = reference(&device).simulate_submission(main);
    for view in [texture_view, buffer_view] {
        device
            .destroy(DeviceObject::View(view))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    // The GPU may still read the cases: they keep their views.
    device.serve_objects();
    assert!(matches!(
        case(texture_view),
        Some(CaseContent::Object { .. })
    ));
    reference(&device).simulate_progress(main, value);
    // The neutral value of each sort is written; the case is not free yet.
    let report = device.serve_objects();
    assert_eq!(report.released, 0);
    assert_eq!(case(texture_view), Some(CaseContent::NeutralTexture));
    assert_eq!(case(buffer_view), Some(CaseContent::NeutralBuffer));
    assert_eq!(
        device.destroy(DeviceObject::View(texture_view)),
        Err(GpuError::AlreadyRetiring)
    );
    // At the next service point, the counters read at the writing of the neutral value are
    // reached: the views are released, their cases free again, still neutral.
    assert_eq!(device.serve_objects().released, 2);
    assert_eq!(case(buffer_view), Some(CaseContent::NeutralBuffer));
    assert_eq!(
        device.destroy(DeviceObject::View(texture_view)),
        Err(GpuError::StaleHandle { object: "view" })
    );
    assert_eq!(
        reference(&device).neutral_buffer_bytes(),
        DeviceOptions::default().objects.bind.neutral_buffer_bytes
    );
}

#[test]
fn table_update_needs_no_heap_copy() {
    let device = device(&DeviceOptions::default());
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let in_flight = view_of(&device, ViewResource::Texture(texture));
    // A batch that reads the first case is in flight.
    let main = device.queues().native(QueueRole::Main);
    reference(&device).simulate_submission(main);
    let slots = device.objects.sizes.resource_slots;
    let realization = reference(&device);
    let cases = || -> Vec<_> {
        (0..slots)
            .map(|index| realization.resource_case(BindIndex(index)))
            .collect()
    };
    let before = cases();
    let written = view_of(&device, ViewResource::Texture(texture));
    let after = cases();
    let changed: Vec<_> = (0..slots)
        .filter(|&index| before[index as usize] != after[index as usize])
        .collect();
    assert_eq!(
        changed,
        vec![written.index().0],
        "only the case written changes"
    );
    assert_ne!(written, in_flight);
    assert_eq!(
        reference(&device).resource_case(in_flight.index()),
        before[in_flight.index().0 as usize]
    );
}

/// A heap of a mebibyte on `device`, and a buffer of four kibibytes placed at its start.
fn placed_in_heap(device: &GpuDevice) -> (HeapId, BufferId) {
    let heap = device
        .create_heap(&heap_desc(1 << 20))
        .unwrap_or_else(|error| panic!("a heap: {error}"));
    let placed = device
        .create_buffer(&buffer_desc(4_096), Some(Placement { heap, offset: 0 }))
        .unwrap_or_else(|error| panic!("a placed buffer: {error}"));
    (heap, placed)
}

#[test]
fn view_keeps_its_resource_and_heap_its_placed_resources() {
    let device = device(&DeviceOptions::default());
    let (heap, placed) = placed_in_heap(&device);
    let view = device
        .create_view(&ViewDesc {
            resource: ViewResource::Buffer(placed),
            writable: true,
        })
        .unwrap_or_else(|error| panic!("a view: {error}"));
    device
        .destroy(DeviceObject::Heap(heap))
        .unwrap_or_else(|error| panic!("heap destroyed: {error}"));
    device
        .destroy(DeviceObject::Buffer(placed))
        .unwrap_or_else(|error| panic!("buffer destroyed: {error}"));
    for _ in 0..4 {
        device.serve_objects();
    }
    let entry = device
        .resource(DeviceObject::Buffer(placed))
        .unwrap_or_else(|| panic!("the buffer is kept by its view"));
    assert!(entry.retiring);
    assert_eq!(entry.held_by, 1);
    assert_eq!(
        device.placement(DeviceObject::Buffer(placed)),
        Some(Placement { heap, offset: 0 })
    );
    assert!(device.resource(DeviceObject::Heap(heap)).is_some());
    device
        .destroy(DeviceObject::View(view))
        .unwrap_or_else(|error| panic!("view destroyed: {error}"));
    let mut released = 0;
    for _ in 0..4 {
        released += device.serve_objects().released;
    }
    assert_eq!(released, 3, "the view, then the buffer, then the heap");
    assert_eq!(device.resource(DeviceObject::Heap(heap)), None);
}

#[test]
fn the_resources_not_resident_are_counted_at_the_call() {
    let watch = Arc::new(Watch::default());
    let device = watched_device(&watch);
    device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    assert_eq!(device.awaiting_residency(), 0);
    // Their memory not resident yet: both are counted, at the call, by a walk of their slots.
    watch.unready.store(true, Ordering::Relaxed);
    assert_eq!(device.awaiting_residency(), 2);
    watch.unready.store(false, Ordering::Relaxed);
    assert_eq!(device.awaiting_residency(), 0);
}

#[test]
fn a_view_of_a_buffer_not_ready_is_refused() {
    let watch = Arc::new(Watch::default());
    let device = watched_device(&watch);
    let buffer = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let realization = reference(&device);
    let slots = device.objects.sizes.resource_slots;
    let cases = || -> Vec<_> {
        (0..slots)
            .map(|index| realization.resource_case(BindIndex(index)))
            .collect()
    };
    let held_by = || {
        device
            .resource(DeviceObject::Buffer(buffer))
            .map(|entry| entry.held_by)
    };
    let taken = || (cases(), device.objects.views.held_count(), held_by());
    let before = taken();
    assert_eq!(before.2, Some(0), "no view names the buffer yet");
    // Its memory not resident yet: the view is refused, and nothing is taken.
    watch.unready.store(true, Ordering::Relaxed);
    assert_eq!(
        device.buffer_state(buffer),
        ResourceState::AwaitingResidency
    );
    assert_eq!(
        device.create_view(&ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: false,
        }),
        Err(GpuError::NotResidentYet)
    );
    assert_eq!(
        taken(),
        before,
        "no case written or held, no dependant taken"
    );
    // Ready, an image later: the view is made.
    watch.unready.store(false, Ordering::Relaxed);
    assert_eq!(device.buffer_state(buffer), ResourceState::Ready);
    let view = view_of(&device, ViewResource::Buffer(buffer));
    let after = taken();
    assert_eq!((after.1, after.2), (before.1 + 1, Some(1)));
    assert_ne!(
        after.0[widen(view.index().0)],
        before.0[widen(view.index().0)],
        "the case of the view is written"
    );
}

#[test]
fn small_resources_share_a_block_and_large_ones_have_their_own() {
    let device = device(&DeviceOptions::default());
    let first = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let second = device
        .create_texture(&texture_desc(32), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let large = device
        .create_buffer(&buffer_desc(own_bytes(&device)), None)
        .unwrap_or_else(|error| panic!("a large buffer: {error}"));
    let placement = |object| device.placement(object);
    let (Some(first), Some(second)) = (
        placement(DeviceObject::Buffer(first)),
        placement(DeviceObject::Texture(second)),
    ) else {
        panic!("both are in a block");
    };
    assert_eq!(first.heap, second.heap);
    assert_ne!(first.offset, second.offset);
    assert_eq!(placement(DeviceObject::Buffer(large)), None);
    let report = device.memory_report();
    assert_eq!(report.blocks, 1);
    assert_eq!(report.buffers, 2);
}

#[test]
fn a_range_given_back_is_taken_before_a_new_block() {
    let device = device(&DeviceOptions::default());
    let block = device.objects.sizes.first_block_bytes;
    let quarter = block / 4;
    assert!(
        quarter < device.objects.dedicated_min_bytes(),
        "a quarter lives in a block"
    );
    let make = || {
        device
            .create_buffer(&buffer_desc(quarter), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    };
    let first: Vec<_> = (0..4).map(|_| make()).collect();
    let spill = make();
    // The first block is full: the next goes to the second, which has room.
    make();
    assert_eq!(device.memory_report().blocks, 2);
    device
        .destroy(DeviceObject::Buffer(first[1]))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    assert_eq!(device.serve_objects().released, 1);
    let again = make();
    assert_eq!(device.memory_report().blocks, 2, "no third block");
    let heap_of = |buffer| {
        device
            .placement(DeviceObject::Buffer(buffer))
            .map(|placement| placement.heap)
    };
    assert_eq!(heap_of(again), heap_of(first[0]));
    assert_ne!(heap_of(spill), heap_of(first[0]));
}

/// Fixed (test): the buffers a small scene keeps in the blocks, and the bytes of one.
const SCENE_BUFFERS: u64 = 48;
const SCENE_BUFFER_BYTES: u64 = 256 << 10;

/// A device whose largest block is far larger than the first one: the first of the smallest size,
/// the budget cut in the fewest blocks.
fn device_of_growing_blocks() -> GpuDevice {
    let mut options = DeviceOptions::default();
    options.objects.heap.first_block_bytes = *GpuHeapSettings::FIRST_BLOCK_BYTES_RANGE.start();
    options.objects.heap.blocks_per_budget = *GpuHeapSettings::BLOCKS_PER_BUDGET_RANGE.start();
    let device = device(&options);
    let sizes = &device.objects.sizes;
    assert!(sizes.block_bytes >= 4 * sizes.first_block_bytes);
    device
}

/// The blocks follow the need: whatever the budget, what is open is at most the first block and
/// twice what is taken, by a few creations. Faults not posed yet: a first block of the largest
/// size; blocks that never grow, one creation per first block of content.
#[test]
fn the_blocks_open_follow_the_need() {
    let device = device_of_growing_blocks();
    let first = device.objects.sizes.first_block_bytes;
    for _ in 0..SCENE_BUFFERS {
        device
            .create_buffer(&buffer_desc(SCENE_BUFFER_BYTES), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        let report = device.memory_report();
        assert!(
            report.block_open_bytes <= first + 2 * report.block_taken_bytes,
            "{} open for {} taken",
            report.block_open_bytes,
            report.block_taken_bytes
        );
    }
    let taken = device.memory_report().block_taken_bytes;
    assert!(taken > 2 * first, "the scene passes the first block");
    // n blocks, each twice the one before, hold first x (2^n - 1).
    let doublings = (taken / first + 1).ilog2() + 1;
    assert!(device.memory_report().blocks <= doublings);
}

/// The empty blocks past one per kind go back at the service point, without any pressure: the
/// memory a scene no longer needs is not held; the smallest stays. Fault not posed yet: nothing
/// given back outside a critical pressure.
#[test]
fn the_empty_blocks_past_one_are_given_back() {
    let device = device_of_growing_blocks();
    let buffers: Vec<_> = (0..SCENE_BUFFERS)
        .map(|_| {
            device
                .create_buffer(&buffer_desc(SCENE_BUFFER_BYTES), None)
                .unwrap_or_else(|error| panic!("a buffer: {error}"))
        })
        .collect();
    assert!(device.memory_report().blocks > 1, "several blocks");
    for buffer in buffers {
        device
            .destroy(DeviceObject::Buffer(buffer))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    assert_eq!(device.serve_objects().trim, TrimReport::default());
    device.serve_objects();
    let report = device.memory_report();
    assert_eq!(
        (report.blocks, report.block_open_bytes),
        (1, device.objects.sizes.first_block_bytes)
    );
}

#[test]
fn memory_pressure_trims() {
    let device = device(&DeviceOptions::default());
    let realization = reference(&device);
    let buffers: Vec<_> = (0..8)
        .map(|_| {
            device
                .create_buffer(&buffer_desc(64 << 10), None)
                .unwrap_or_else(|error| panic!("a buffer: {error}"))
        })
        .collect();
    let used = device
        .backend_ref()
        .memory()
        .used_bytes
        .unwrap_or_else(|| panic!("the reference backend says what it allocated"));
    // Between the two thresholds, a warning: the budget whose share in use is their middle.
    let thresholds = DeviceOptions::default().objects.memory;
    let middle = (thresholds.warning_permille + thresholds.critical_permille) / 2;
    realization.set_budget(used * PERMILLE / u64::from(middle));
    let report = device.serve_objects();
    assert_eq!(report.budget.pressure, Some(MemoryPressure::Warning));
    assert_eq!(report.trim, TrimReport::default());
    for buffer in buffers {
        device
            .destroy(DeviceObject::Buffer(buffer))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    assert_eq!(device.serve_objects().released, 8);
    // Past the critical threshold: the empty block is given back.
    realization.set_budget(used);
    let report = device.serve_objects();
    assert_eq!(report.budget.pressure, Some(MemoryPressure::Critical));
    assert_eq!(
        report.trim.given_back_bytes,
        device.objects.sizes.first_block_bytes
    );
    // No queue holds the block: it is released by the same service point.
    assert_eq!(report.released, 1, "the block retires and is released");
    assert_eq!(report.waiting, 0);
    assert_eq!(device.memory_report().blocks, 0);
    assert!(
        device
            .backend_ref()
            .memory()
            .used_bytes
            .is_some_and(|now| now < used)
    );
}

/// Fixed (test): an alignment of a resource in a heap larger than a byte, as an API gives it.
const PROBE_ALIGN: u64 = 256;

#[test]
fn placed_resources_follow_the_footprint() {
    let device = probe_device(
        PROBE_ALIGN,
        false,
        &Arc::default(),
        &DeviceOptions::default(),
    );
    let mut taken = Vec::new();
    for bytes in [100, 300, 1, 4_096] {
        let desc = buffer_desc(bytes);
        let buffer = device
            .create_buffer(&desc, None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        let footprint = device
            .backend_ref()
            .footprint(ResourceDesc::Buffer(&desc))
            .unwrap_or_else(|error| panic!("a footprint: {error}"));
        taken.push((buffer, footprint));
    }
    let mut ranges: Vec<_> = taken
        .iter()
        .map(|&(buffer, footprint)| {
            let placement = device
                .placement(DeviceObject::Buffer(buffer))
                .unwrap_or_else(|| panic!("a small buffer is in a block"));
            (placement.offset, footprint.bytes)
        })
        .collect();
    ranges.sort_unstable();
    for &(offset, _) in &ranges {
        assert!(
            offset.is_multiple_of(PROBE_ALIGN),
            "{offset} follows the alignment"
        );
    }
    for pair in ranges.windows(2) {
        assert!(
            pair[0].0 + pair[0].1 <= pair[1].0,
            "{pair:?}: each takes its whole footprint"
        );
    }
    let footprints: u64 = taken.iter().map(|(_, footprint)| footprint.bytes).sum();
    assert_eq!(device.memory_report().block_taken_bytes, footprints);
}

#[test]
fn budget_unread_is_said_unread() {
    // Footprints padded by the API: the engine counts them, never the descriptions. A region
    // of the upload ring a byte past its lowest bound, so that the probe pads the ring too.
    let mut options = DeviceOptions::default();
    options.objects.upload.bytes_per_image =
        Some(*GpuUploadSettings::BYTES_PER_IMAGE_RANGE.start() + 1);
    let device = probe_device(PROBE_ALIGN, true, &Arc::default(), &options);
    assert_eq!(device.memory_status().used_bytes, None);
    let footprint = |desc: &BufferDesc| {
        device
            .backend_ref()
            .footprint(ResourceDesc::Buffer(desc))
            .unwrap_or_else(|error| panic!("a footprint: {error}"))
            .bytes
    };
    let own_desc = buffer_desc(own_bytes(&device) + 1);
    let own_bytes = footprint(&own_desc);
    assert_ne!(own_bytes, own_desc.bytes, "the probe pads the footprint");
    let own = device
        .create_buffer(&own_desc, None)
        .unwrap_or_else(|error| panic!("a buffer of its own: {error}"));
    device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a buffer in a block: {error}"));
    let ring = device.upload_ring();
    let ring_desc = buffer_desc(ring.region_bytes() * ring.region_count());
    let ring_bytes = footprint(&ring_desc);
    assert_ne!(ring_bytes, ring_desc.bytes, "the probe pads the ring");
    let taken = device.memory_status().taken_bytes;
    assert_eq!(
        taken,
        ring_bytes + own_bytes + device.objects.sizes.first_block_bytes,
        "the engine counts the ring, the buffer of its own and the block"
    );
    // What the engine took fills the budget: critical, though the system said nothing.
    reference(&device).set_budget(taken);
    let report = device.serve_objects();
    assert_eq!(report.budget.pressure, Some(MemoryPressure::Critical));
    let status = device.memory_status();
    assert_eq!(status.used_bytes, None, "unread, never a zero");
    assert_eq!(device.memory_report().used_bytes, None);
    device
        .destroy(DeviceObject::Buffer(own))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(device.memory_status().taken_bytes, taken - own_bytes);
}

/// A view of `resource` on `device`, read by shaders.
pub(crate) fn view_of(device: &GpuDevice, resource: ViewResource) -> ViewId {
    device
        .create_view(&ViewDesc {
            resource,
            writable: false,
        })
        .unwrap_or_else(|error| panic!("a view: {error}"))
}

/// Fixed (test): views destroyed in one go.
const VIEWS_TOGETHER: u32 = 8;

#[test]
fn views_destroyed_together_leave_in_two_service_points() {
    let device = device(&DeviceOptions::default());
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    for _ in 0..VIEWS_TOGETHER {
        let view = view_of(&device, ViewResource::Texture(texture));
        device
            .destroy(DeviceObject::View(view))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    // No queue holds them: the first service point writes every neutral value, and says so,
    // the second releases them all.
    let first = device.serve_objects();
    assert_eq!(
        (first.released, first.nulled, first.waiting),
        (0, VIEWS_TOGETHER, VIEWS_TOGETHER)
    );
    let second = device.serve_objects();
    assert_eq!(
        (second.released, second.nulled, second.waiting),
        (VIEWS_TOGETHER, 0, 0)
    );
}

#[test]
fn resource_destroyed_before_its_view_leaves_after_it() {
    let device = device(&DeviceOptions::default());
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let other = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let view = view_of(&device, ViewResource::Buffer(buffer));
    for object in [DeviceObject::Buffer(buffer), DeviceObject::Buffer(other)] {
        device
            .destroy(object)
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    // The buffer its view names does not hold the head: the other one leaves behind it.
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(device.resource(DeviceObject::Buffer(other)), None);
    let kept = device
        .resource(DeviceObject::Buffer(buffer))
        .unwrap_or_else(|| panic!("the buffer waits on its view"));
    assert!(kept.retiring);
    assert_eq!(kept.held_by, 1);
    device
        .destroy(DeviceObject::View(view))
        .unwrap_or_else(|error| panic!("view destroyed: {error}"));
    // The neutral value, the view, then the buffer it put back.
    let released: Vec<_> = (0..3).map(|_| device.serve_objects().released).collect();
    assert_eq!(released, vec![0, 1, 1]);
    assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
}

/// Fixed (test): the service points a resource waits on its view through.
const SERVICE_POINTS_KEPT: u32 = 16;

#[test]
fn waiting_resource_costs_nothing_per_service_point() {
    let device = device(&DeviceOptions::default());
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let view = view_of(&device, ViewResource::Buffer(buffer));
    device
        .destroy(DeviceObject::Buffer(buffer))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    for _ in 0..SERVICE_POINTS_KEPT {
        let report = device.serve_objects();
        // Nothing to read: no request in any queue, no service point asked for it.
        assert_eq!((report.released, report.waiting), (0, 0));
        assert_eq!(device.objects.retiring.len(), 0);
        assert_eq!(device.objects.aside.len(), 0);
    }
    assert_eq!(device.waiting_on_views(), 1);
    device
        .destroy(DeviceObject::View(view))
        .unwrap_or_else(|error| panic!("view destroyed: {error}"));
    let released: u32 = (0..3).map(|_| device.serve_objects().released).sum();
    assert_eq!(released, 2, "the view, then the buffer");
    assert_eq!(device.waiting_on_views(), 0);
}

#[test]
fn waiting_resource_returns_even_when_the_queue_is_full() {
    // The fewest places the setting admits, and one object with a case per place but the buffer's.
    let mut options = DeviceOptions::default();
    options.objects.retire.capacity = RETIRE_CAPACITY_LOWEST;
    let device = device(&options);
    let capacity = device.objects.sizes.retire_capacity;
    assert!(capacity - 1 <= device.objects.sizes.resource_slots);
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let view = view_of(&device, ViewResource::Buffer(buffer));
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    // The view, the buffer and these take every place.
    let others: Vec<_> = (2..capacity)
        .map(|_| cased(&device, ViewResource::Texture(texture)))
        .collect();
    let main = device.queues().native(QueueRole::Main);
    let value = reference(&device).simulate_submission(main);
    let destroyed = [DeviceObject::View(view), DeviceObject::Buffer(buffer)]
        .into_iter()
        .chain(others.iter().copied());
    for object in destroyed {
        device
            .destroy(object)
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    // The views fill the second queue; the buffer waits on its view in the last place.
    assert_eq!(device.serve_objects().released, 0);
    assert_eq!(device.objects.aside.len(), widen(capacity - 1));
    assert_eq!(device.waiting_on_views(), 1);
    // No place left, though the first queue is empty: refused at once.
    assert_eq!(
        device.destroy(DeviceObject::Texture(texture)),
        Err(GpuError::RetireFull { capacity })
    );
    reference(&device).simulate_progress(main, value);
    assert_eq!(device.serve_objects().released, 0, "the neutral values");
    assert_eq!(device.serve_objects().released, capacity - 1, "every view");
    assert_eq!(device.waiting_on_views(), 0);
    assert!(
        device
            .resource(DeviceObject::Buffer(buffer))
            .is_some_and(|entry| entry.retiring)
    );
    // Put back into the place it kept: it leaves at the next service point.
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
    assert_eq!(device.destroy(DeviceObject::Texture(texture)), Ok(()));
}

/// An object of `device` with a case of its own, released in two calls: a view of `texture`, or a
/// sampler no one holds once the resource table is full, which holds the cases of the upload ring too.
fn cased(device: &GpuDevice, texture: ViewResource) -> DeviceObject {
    let view = device.create_view(&ViewDesc {
        resource: texture,
        writable: false,
    });
    match view {
        Ok(view) => DeviceObject::View(view),
        Err(GpuError::TableFull { .. }) => distinct_samplers()
            .find_map(|description| {
                let held = device.objects.samplers.held_count();
                let sampler = device
                    .create_sampler(&description)
                    .map(DeviceObject::Sampler)
                    .unwrap_or_else(|error| panic!("a sampler: {error}"));
                if device.objects.samplers.held_count() > held {
                    return Some(sampler);
                }
                // The case of an equal one: its use is given back.
                assert_eq!(device.destroy(sampler), Ok(()));
                None
            })
            .unwrap_or_else(|| panic!("a description no sampler has")),
        Err(error) => panic!("a view: {error}"),
    }
}

/// Takes every place of the queue of retirements of `device` by objects with a case, the views of a
/// texture of its own first, destroyed: two service points give them back.
pub(crate) fn fill_the_retire_queue(device: &GpuDevice) {
    let texture = device
        .create_texture(&own_texture(device), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    for _ in 0..device.objects.sizes.retire_capacity {
        device
            .destroy(cased(device, ViewResource::Texture(texture)))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
}

/// The cases of the resource table of `device` its upload ring holds: two sets, one per region.
fn ring_cases(device: &GpuDevice) -> u32 {
    let ring = &device.objects.upload;
    t3dd_base::saturated_u32(VIEW_SETS) * (ring.regions() + ring.background_regions())
}

/// The two service points of the upload ring of `device`, asked to shrink when `shrink`: those of a
/// change, its buffer made then the ring switched to it; or those of the return of the buffer it
/// left, on a card that passed it, its views emptied then given back with it.
pub(crate) fn serve_ring_steps(device: &GpuDevice, shrink: bool) {
    for _ in 0..2 {
        device.serve_upload_ring(shrink);
    }
}

#[test]
fn trim_under_a_full_queue_keeps_the_block_and_counts_nothing() {
    let mut options = DeviceOptions::default();
    options.objects.retire.capacity = RETIRE_CAPACITY_LOWEST;
    let device = device(&options);
    // An empty block: its one buffer released.
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    device
        .destroy(DeviceObject::Buffer(buffer))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(device.memory_report().blocks, 1);
    fill_the_retire_queue(&device);
    // The block cannot be destroyed: it stays open, and nothing is counted as given back.
    assert_eq!(
        device.trim(false),
        TrimReport {
            given_back_bytes: 0,
            given_back_blocks: 0,
            refused_blocks: 1,
        }
    );
    assert_eq!(device.memory_report().blocks, 1);
    // Once the views left, a later trim takes it again.
    device.serve_objects();
    device.serve_objects();
    assert_eq!(
        device.trim(false),
        TrimReport {
            given_back_bytes: device.objects.sizes.first_block_bytes,
            given_back_blocks: 1,
            refused_blocks: 0,
        }
    );
    assert_eq!(device.memory_report().blocks, 0);
}

#[test]
fn a_view_destroyed_twice_never_reaches_the_next_owner() {
    let device = device(&DeviceOptions::default());
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    // Every case held but one, so that the next view takes the case of the one released.
    let slots = device.objects.sizes.resource_slots - ring_cases(&device);
    let held: Vec<_> = (1..slots)
        .map(|_| view_of(&device, ViewResource::Texture(texture)))
        .collect();
    let old = view_of(&device, ViewResource::Texture(texture));
    device
        .destroy(DeviceObject::View(old))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    device.serve_objects();
    assert_eq!(device.serve_objects().released, 1);
    let next = view_of(&device, ViewResource::Texture(texture));
    assert_eq!(next.index(), old.index(), "the case is taken again");
    // The second destruction of the old handle is refused; the next owner's view lives.
    assert_eq!(
        device.destroy(DeviceObject::View(old)),
        Err(GpuError::StaleHandle { object: "view" })
    );
    assert!(matches!(
        reference(&device).resource_case(next.index()),
        Some(CaseContent::Object { .. })
    ));
    assert_eq!(device.destroy(DeviceObject::View(next)), Ok(()));
    assert_eq!(held.len(), widen(slots - 1));
}

#[test]
fn a_service_point_asked_meanwhile_says_what_waits() {
    let device = device(&DeviceOptions::default());
    let main = device.queues().native(QueueRole::Main);
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    reference(&device).simulate_submission(main);
    device
        .destroy(DeviceObject::Buffer(buffer))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    assert_eq!(device.serve_objects().waiting, 1);
    // While another service point runs, the last count known, never a zero.
    let running = device.objects.held.locked();
    let report = device.serve_objects();
    drop(running);
    assert_eq!((report.released, report.waiting), (0, 1));
}

#[test]
fn the_list_of_resources_pages_and_filters() {
    let device = device(&DeviceOptions::default());
    let other = declare_account("test.gpu.other").unwrap_or_else(|_| panic!("an account"));
    let mine: Vec<_> = (0..6)
        .map(|_| {
            device
                .create_buffer(&buffer_desc(256), None)
                .unwrap_or_else(|error| panic!("a buffer: {error}"))
        })
        .collect();
    let theirs = BufferDesc {
        account: other,
        ..buffer_desc(256)
    };
    device
        .create_buffer(&theirs, None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let texture = device
        .create_texture(&texture_desc(16), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let heap = device
        .create_heap(&heap_desc(64 << 10))
        .unwrap_or_else(|error| panic!("a heap: {error}"));
    let mut out = Vec::new();
    // Every page of the walk, bounded by the resources there are: a cursor that does not move
    // fails here, never loops.
    let mut pages = |sort: Option<ResourceSort>| {
        let mut seen = Vec::new();
        let mut cursor = Some(0);
        for _ in 0..=device.objects.buffers.capacity() {
            let Some(from) = cursor else {
                break;
            };
            cursor = device.resource_list(sort, Some(test_account()), from, 2, &mut out);
            // A cursor leads to a page that holds something.
            assert!((1..=2).contains(&out.len()), "a page of {}", out.len());
            seen.extend(out.iter().map(|entry| entry.object));
        }
        assert_eq!(cursor, None, "the walk ends");
        seen
    };
    let buffers: Vec<_> = mine
        .iter()
        .map(|&buffer| DeviceObject::Buffer(buffer))
        .collect();
    assert_eq!(
        pages(Some(ResourceSort::Buffer)),
        buffers,
        "every buffer of the account, once, in order"
    );
    // Every sort: the buffers, then the texture, then the heap, the blocks of another account.
    let mut every = buffers;
    every.extend([DeviceObject::Texture(texture), DeviceObject::Heap(heap)]);
    assert_eq!(pages(None), every);
    assert_eq!(
        pages(Some(ResourceSort::Texture)),
        vec![DeviceObject::Texture(texture)]
    );
    // A page of nothing gives no cursor, so that no caller loops.
    assert_eq!(device.resource_list(None, None, 0, 0, &mut out), None);
    assert!(out.is_empty());
}

/// Fixed (test): the resources a page of the test of full pages holds.
const PAGE: usize = 2;

#[test]
fn a_full_page_of_resources_builds_no_next_entry() {
    let device = device(&DeviceOptions::default());
    let buffers: Vec<_> = (0..PAGE)
        .map(|_| {
            let buffer = device
                .create_buffer(&buffer_desc(256), None)
                .unwrap_or_else(|error| panic!("a buffer: {error}"));
            DeviceObject::Buffer(buffer)
        })
        .collect();
    let texture = device
        .create_texture(&texture_desc(16), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let mut out = Vec::new();
    let objects = |out: &[ResourceEntry]| out.iter().map(|entry| entry.object).collect::<Vec<_>>();
    // A page full of the buffers: its cursor at the next resource, of the next sort.
    let account = Some(test_account());
    let built = || ENTRIES_BUILT.with(core::cell::Cell::get);
    let before = built();
    let cursor = device.resource_list(None, account, 0, PAGE, &mut out);
    assert_eq!(objects(&out), buffers);
    assert_eq!(
        built() - before,
        t3dd_base::saturated_u32(PAGE),
        "the entries of the page, and not the next"
    );
    let next = cursor.unwrap_or_else(|| panic!("a resource is left"));
    assert_eq!(
        device.resource_list(None, account, next, PAGE, &mut out),
        None
    );
    assert_eq!(objects(&out), vec![DeviceObject::Texture(texture)]);
    // A page full of the last resources of its sort: no cursor, never one to an empty page.
    assert_eq!(
        device.resource_list(Some(ResourceSort::Buffer), account, 0, PAGE, &mut out),
        None
    );
    assert_eq!(objects(&out), buffers);
}

#[test]
fn the_copy_of_a_buffer_of_ranges_is_counted_under_its_account() {
    /// Fixed (test): the bytes of the buffer of ranges of this test.
    const BYTES: u64 = 1 << 16;
    let account = declare_account("test.gpu.ranges_kept").unwrap_or_else(|_| panic!("an account"));
    let device = device(&DeviceOptions::default());
    let reserved = || account.stats().reserved_bytes;
    let before = reserved();
    let mut ranges = device
        .create_range_buffer(
            &BufferDesc {
                account,
                ..buffer_desc(BYTES)
            },
            4,
        )
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    // Its copy kept on the processor, counted under the account of its description while it
    // lives, given back at its destruction.
    assert!(
        reserved() >= before + BYTES,
        "{} for {BYTES}",
        reserved() - before
    );
    assert_eq!(ranges.destroy(&device), Ok(()));
    assert_eq!(reserved(), before);
}

/// Fixed (test): the bytes of a buffer of ranges whose copy no address space of a program on a
/// host of 64 bits holds.
#[cfg(target_pointer_width = "64")]
const BEYOND_ANY_ADDRESS_SPACE: u64 = 1 << 60;

#[cfg(target_pointer_width = "64")]
#[test]
fn a_refused_copy_of_a_buffer_of_ranges_names_the_processor_memory() {
    use crate::module::GPU_CHANNEL;
    use crate::module::tests::journal_lines_after;

    // Taken straight from the system, the copy is refused; made in the heap, it would stop the
    // program instead of giving an error.
    assert!(
        t3dd_alloc::settings::direct_buffer_policy_in_force()
            .min_bytes
            .takes_from_system(BEYOND_ANY_ADDRESS_SPACE),
        "the rule in force takes the copy from the system"
    );
    let device = device(&DeviceOptions::default());
    let buffers = device.memory_report().buffers;
    let before = t3dd_journal::newest_sequence();
    assert_eq!(
        device
            .create_range_buffer(&buffer_desc(BEYOND_ANY_ADDRESS_SPACE), 4)
            .map(|_| ()),
        Err(GpuError::ProcessorMemoryRefused {
            what: "the copy of a buffer of ranges kept on the processor",
            bytes: BEYOND_ANY_ADDRESS_SPACE,
        })
    );
    assert_eq!(
        device.memory_report().buffers,
        buffers,
        "nothing on the card"
    );
    let said = format!(
        "{BEYOND_ANY_ADDRESS_SPACE} bytes, was refused by the system (memory.direct_buffer_failed)"
    );
    assert_eq!(
        journal_lines_after(before, GPU_CHANNEL, &said)
            .unwrap_or_else(|error| panic!("the journal read: {error}")),
        1
    );
}

#[test]
fn a_buffer_of_ranges_sends_each_byte_once() {
    let device = device_at_step(1, &DeviceOptions::default());
    assert!(matches!(
        device.create_range_buffer(&buffer_desc(4_096), 0),
        Err(GpuError::InvalidDescription { .. })
    ));
    let mut ranges = device
        .create_range_buffer(&buffer_desc(4_096), 4)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let range = ranges
        .take_range(64, 1)
        .unwrap_or_else(|| panic!("a range"));
    send_all(&mut ranges, &mut |_, _| {});
    // Two spans apart, a third that widens the first, then one that joins them: one span,
    // sent once.
    for (offset, bytes) in [(0, [1_u8; 4]), (20, [2; 4]), (2, [3; 4])] {
        ranges
            .write(range, offset, &bytes)
            .unwrap_or_else(|error| panic!("written: {error}"));
    }
    ranges
        .write(range, 6, &[4; 16])
        .unwrap_or_else(|error| panic!("written: {error}"));
    let mut sent = Vec::new();
    send_all(&mut ranges, &mut |offset, bytes| {
        sent.push((offset, bytes.len()))
    });
    assert_eq!(sent, vec![(range.offset(), 24)]);
}

#[test]
fn folded_queue_keeps_semantics() {
    let folded = device(&DeviceOptions::default());
    let native = device(&every_queue_native());
    assert_eq!(
        folded.queues().service(QueueRole::Compute),
        QueueService::Folded(QueueRole::Main)
    );
    assert_eq!(
        folded.queues().native(QueueRole::Compute),
        folded.queues().native(QueueRole::Main)
    );
    assert_eq!(
        native.queues().service(QueueRole::Compute),
        QueueService::Native
    );
    assert_ne!(
        native.queues().native(QueueRole::Compute),
        native.queues().native(QueueRole::Main)
    );
    // The same work on both: two submissions of the compute queue, reached one by one.
    let mut seen = Vec::new();
    for device in [&folded, &native] {
        let queue = device.queues().native(QueueRole::Compute);
        let realization = reference(device);
        let first = TimelinePoint {
            role: QueueRole::Compute,
            value: realization.simulate_submission(queue),
        };
        // Work of the main queue between the two: on the same native queue once folded.
        realization.simulate_submission(device.queues().native(QueueRole::Main));
        let second = TimelinePoint {
            role: QueueRole::Compute,
            value: realization.simulate_submission(queue),
        };
        let mut reached = vec![(device.reached(first), device.reached(second))];
        realization.simulate_progress(queue, first.value);
        reached.push((device.reached(first), device.reached(second)));
        realization.simulate_progress(queue, second.value);
        reached.push((device.reached(first), device.reached(second)));
        assert!(device.completed(QueueRole::Compute) >= second.value);
        seen.push(reached);
    }
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[0], vec![(false, false), (true, false), (true, true)]);
}

#[test]
fn rewrite_before_submit_refused_after_submission() {
    let device = device(&DeviceOptions::default());
    let ring = device.upload_ring();
    let main = device.queues().native(QueueRole::Main);
    assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
    let chunk = device
        .take_upload_chunk(0, 100, &mut no_write)
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    assert_eq!(chunk.bytes, 100, "exactly the bytes asked");
    assert_eq!(ring.check_rewrite(0, chunk.offset, 100), Ok(()));
    assert!(matches!(
        ring.check_rewrite(0, ring.region_bytes() - 1, 2),
        Err(GpuError::OutOfBounds { .. })
    ));
    let submitted = TimelinePoint {
        role: QueueRole::Main,
        value: reference(&device).simulate_submission(main),
    };
    ring.seal(0, submitted)
        .unwrap_or_else(|error| panic!("sealed: {error}"));
    assert_eq!(
        ring.check_rewrite(0, chunk.offset, 100),
        Err(GpuError::RegionSubmitted)
    );
    // The region opens again only once the GPU reached its image.
    assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::NotYet));
    reference(&device).simulate_progress(main, submitted.value);
    assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
}

#[test]
fn small_uploads_take_their_exact_bytes() {
    let device = device(&DeviceOptions::default());
    let align = device.upload_align();
    assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
    let first = device
        .take_upload_chunk(0, 5, &mut no_write)
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    let second = device
        .take_upload_chunk(0, 3, &mut no_write)
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    assert_eq!((first.bytes, second.bytes), (5, 3));
    assert_eq!(second.offset, (first.offset + 5).next_multiple_of(align));
}

#[test]
fn upload_offsets_follow_the_profile_alignment() {
    // A profile whose step is no power of two.
    let device = device_at_step(12, &DeviceOptions::default());
    for region in [0, 1] {
        assert_eq!(
            device.begin_upload_region(region),
            Ok(RegionOutcome::Opened)
        );
        for bytes in [5, 7, 1, 12, 13] {
            let chunk = device
                .take_upload_chunk(region, bytes, &mut no_write)
                .unwrap_or_else(|error| panic!("a chunk: {error}"));
            assert_eq!(chunk.offset % 12, 0, "{chunk:?}");
            assert_eq!(chunk.bytes, bytes);
        }
    }
}

/// A writer that writes nothing: the slice lent is left as it was.
fn no_write(_: &mut UploadBytes<'_>) {}

/// A background region of `device` leased refuses a slice of `past` bytes, for want of room:
/// the ring wants to grow. Its lease dropped after.
pub(crate) fn refuse_past(device: &GpuDevice, past: u64) {
    let lease = device
        .begin_background_region()
        .unwrap_or_else(|error| panic!("a background region leased: {error}"));
    let (index, expected) = (lease.pass_region().index(), lease.pass_region().expected());
    assert!(matches!(
        device.take_upload_slice(index, expected, past, past, &mut no_write),
        Err(GpuError::UploadFull { .. })
    ));
}

#[test]
fn a_full_region_refuses_and_keeps_its_position() {
    let device = device(&DeviceOptions::default());
    let ring = device.upload_ring();
    let align = device.upload_align();
    device
        .begin_upload_region(1)
        .unwrap_or_else(|error| panic!("opened: {error}"));
    let whole = ring.region_bytes();
    let first = device
        .take_upload_chunk(1, whole - align, &mut no_write)
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    assert_eq!(first.offset, whole);
    let mut called = false;
    assert_eq!(
        device.take_upload_chunk(1, align + 1, &mut |_| called = true),
        Err(GpuError::UploadFull {
            asked: align + 1,
            left: align
        })
    );
    assert!(!called, "a refused chunk is never lent");
    assert_eq!(ring.refused(), 1);
    // The position kept: what is left is taken where the refused chunk would have started,
    // and a byte more is refused again.
    let last = device
        .take_upload_chunk(1, align, &mut no_write)
        .unwrap_or_else(|error| panic!("the rest of the region: {error}"));
    assert_eq!(last.offset, first.offset + (whole - align));
    assert_eq!(
        device.take_upload_chunk(1, 1, &mut no_write),
        Err(GpuError::UploadFull { asked: 1, left: 0 })
    );
    assert_eq!(
        device.take_upload_chunk(0, 1, &mut no_write),
        Err(GpuError::UsageMismatch {
            what: "a chunk of a region not open"
        })
    );
}

/// What the journal says of a change of the upload ring the realization refused, before the
/// size of region the ring keeps.
const SWITCH_KEPT: &str = "it keeps regions of";

#[test]
fn a_refused_change_of_the_ring_is_counted_and_said_once() {
    use crate::commands::memory::memory_status_of;
    use crate::module::GPU_CHANNEL;
    use crate::module::tests::journal_lines_after;

    static REFUSED: AtomicU8 = AtomicU8::new(RING_CHANGES);
    let device = device_on(
        Box::new(ring_changes_refused_by(&REFUSED)),
        &DeviceOptions::default(),
    );
    let ring = device.upload_ring();
    device.serve_upload_ring(false);
    let past = ring.region_bytes().saturating_mul(2);
    refuse_past(&device, past);
    // The ring wants to grow; its new buffer refused at two service points in a row: both
    // counted, said once.
    REFUSED.store(RING_NOT_MADE, Ordering::SeqCst);
    let before = t3dd_journal::newest_sequence();
    let set = ring.region_bytes();
    device.serve_upload_ring(false);
    device.serve_upload_ring(false);
    assert_eq!((ring.switched(), ring.region_bytes()), (0, set));
    assert_eq!(memory_status_of(&device, None).upload.switch_refused, 2);
    // The line of this ring: it keeps the size of its setting, which a ring of another test
    // that refuses its return to it does not.
    let said = format!("{SWITCH_KEPT} {set} bytes");
    assert_eq!(
        journal_lines_after(before, GPU_CHANNEL, &said)
            .unwrap_or_else(|error| panic!("the journal read: {error}")),
        1
    );
    // Made again, the change keeps the size its refusals wanted.
    REFUSED.store(RING_CHANGES, Ordering::SeqCst);
    serve_ring_steps(&device, false);
    assert!(ring.region_bytes() >= past, "the ring grew for the refusal");
    assert_eq!((ring.switched(), ring.switch_refused()), (1, 2));
    // The footprint of the new buffer of a growth refused: a refused change, never a growth
    // held by the budget; its line is that of a refusal. The buffer the growth left given back
    // first.
    serve_ring_steps(&device, false);
    let grown = ring.region_bytes();
    refuse_past(&device, grown.saturating_mul(2));
    REFUSED.store(RING_NOT_MEASURED, Ordering::SeqCst);
    let before = t3dd_journal::newest_sequence();
    device.serve_upload_ring(false);
    let status = memory_status_of(&device, None).upload;
    assert_eq!(
        (
            ring.region_bytes(),
            status.switch_refused,
            status.growth_held
        ),
        (grown, 3, 0)
    );
    let said = format!("{SWITCH_KEPT} {grown} bytes");
    let lines = || {
        journal_lines_after(before, GPU_CHANNEL, &said)
            .unwrap_or_else(|error| panic!("the journal read: {error}"))
    };
    assert_eq!(lines(), 1);
    // The switch to a new buffer refused: counted, the new buffer left with the bytes the budget
    // took for it, the background regions put back; the same run of refusals, said once.
    let taken = device.memory_status().taken_bytes;
    let ready = ring.background_ready();
    REFUSED.store(RING_NOT_SWITCHED, Ordering::SeqCst);
    serve_ring_steps(&device, true);
    assert_eq!(
        (ring.region_bytes(), ring.switched(), ring.switch_refused()),
        (grown, 1, 4)
    );
    assert_eq!(ring.background_ready(), ready, "the regions put back");
    assert_eq!(lines(), 1);
    // The buffer that never served is given back, no other made meanwhile.
    REFUSED.store(RING_NOT_MADE, Ordering::SeqCst);
    serve_ring_steps(&device, false);
    assert_eq!(device.memory_status().taken_bytes, taken, "nothing kept");
}

/// A card that refuses the larger buffer at each service point makes the refusal last: what an image
/// is refused then counts against its form, until the card makes the buffer. Fault seen failing: the
/// refusal of the card taken for a growth on its way, a form that never leaves and is never given up
/// (request 381).
#[test]
fn a_larger_ring_the_card_refuses_is_waited_for_by_no_one() {
    static REFUSED: AtomicU8 = AtomicU8::new(RING_CHANGES);
    let device = device_on(
        Box::new(ring_changes_refused_by(&REFUSED)),
        &DeviceOptions::default(),
    );
    let ring = device.upload_ring();
    device.serve_upload_ring(false);
    // Of a size of its own: the journal names it, and another test counts the lines of its rings.
    refuse_past(&device, ring.region_bytes().saturating_mul(3));
    serve_ring_steps(&device, false);
    serve_ring_steps(&device, false);
    let switched = ring.switched();
    let past = ring.region_bytes().saturating_mul(2);
    let first = ring.look();
    let refuse = || {
        assert!(device.hold_image_region(0));
        assert!(matches!(
            device.take_upload_chunk(0, past, &mut no_write),
            Err(GpuError::UploadFull { .. })
        ));
        let waits = ring.makes_room(0, first);
        device.abandon_upload_region(0);
        waits
    };
    assert!(refuse(), "no service point looked yet");
    REFUSED.store(RING_NOT_MADE, Ordering::SeqCst);
    for image in 0..3 {
        serve_ring_steps(&device, false);
        assert!(!refuse(), "image {image}: the card made no larger buffer");
    }
    assert_eq!(ring.switched(), switched);
    REFUSED.store(RING_CHANGES, Ordering::SeqCst);
    serve_ring_steps(&device, false);
    assert!(ring.region_bytes() >= past, "the card makes it at last");
}

/// A buffer twice the size the realization refuses is not asked again: the ring takes at the same
/// service point what was refused alone, and an image refused meanwhile still waits for it. Fault to
/// see failing: the need left to the next point, the ring said as large as it may be.
#[test]
fn a_double_the_card_refuses_leaves_the_need() {
    static REFUSED: AtomicU8 = AtomicU8::new(RING_CHANGES);
    let device = device_on(
        Box::new(ring_changes_refused_by(&REFUSED)),
        &DeviceOptions::default(),
    );
    let ring = device.upload_ring();
    device.serve_upload_ring(false);
    // Of a size of its own, as above.
    refuse_past(&device, ring.region_bytes().saturating_mul(4));
    serve_ring_steps(&device, false);
    serve_ring_steps(&device, false);
    let grown = ring.region_bytes();
    let past = grown + grown / 4;
    refuse_past(&device, past);
    REFUSED.store(RING_NOT_MADE_ONCE, Ordering::SeqCst);
    let first = ring.look();
    device.serve_upload_ring(false);
    assert_eq!((ring.region_bytes(), ring.switch_refused()), (grown, 1));
    assert!(device.hold_image_region(0));
    assert!(matches!(
        device.take_upload_chunk(0, past, &mut no_write),
        Err(GpuError::UploadFull { .. })
    ));
    assert!(ring.makes_room(0, first), "what it needs is on its way");
    device.abandon_upload_region(0);
    serve_ring_steps(&device, false);
    let now = ring.region_bytes();
    assert!(now >= past && now < grown * 2, "{now}");
}

/// `a_ring_not_resident_is_not_read` (G-R3.6): before the views of the ring are written, no service
/// point having found its buffer resident, a span is refused (`gpu.not_resident_yet`) and nothing is
/// recorded: the tape names no ring. The first service point that finds it resident writes the
/// views. Then the refusals by name: a range outside the ring, a pass without a region, a range of
/// another region. Fault seen failing: the case out of service given before its view is written.
#[test]
fn a_ring_not_resident_is_not_read() {
    use crate::commands::memory::memory_status_of;
    use crate::memory::upload_ring::UploadSpan;
    use crate::tape::format::{BufferRange, BufferRef};
    use crate::tape::recorder::{PassHeader, PassRegion};

    let watch = Arc::new(Watch::default());
    let device = watched_device(&watch);
    let bytes = device.upload_ring().region_bytes();
    let at = |offset| BufferRange {
        buffer: BufferRef::Upload,
        offset,
        bytes: 16,
    };
    // The answer of a pass of `region` to a span of `range`, and whether its tape names the ring.
    let asked = |region, range: BufferRange| {
        let mut pass = device
            .begin_compute(&PassHeader::main(1, region))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let answer = pass.upload_span(&range);
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        assert_eq!(tape.commands(), 0, "a span is no command");
        (answer, tape.names_upload_ring())
    };
    let image = PassRegion::image(1);
    let not_yet = (Err(GpuError::NotResidentYet), false);
    assert_eq!(asked(image, at(bytes)), not_yet, "before any service point");
    watch.unready.store(true, Ordering::Relaxed);
    device.serve_upload_ring(false);
    assert_eq!(asked(image, at(bytes)), not_yet, "not resident");
    assert!(!memory_status_of(&device, None).upload.readable);
    watch.unready.store(false, Ordering::Relaxed);
    device.serve_upload_ring(false);
    let status = memory_status_of(&device, None).upload;
    assert_eq!((status.readable, status.view_bytes), (true, u64::MAX));
    let (Ok(UploadSpan { index, offset }), true) = asked(image, at(bytes + 32)) else {
        panic!("the ring is read once resident");
    };
    assert_eq!(offset, 32, "counted from the region, never from the ring");
    assert!(matches!(
        reference(&device).resource_case(index),
        Some(CaseContent::Object { .. })
    ));
    // Each refusal by its name, nothing recorded.
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let outside = BufferRange {
        buffer: BufferRef::Buffer(buffer),
        ..at(0)
    };
    for (region, range) in [(image, outside), (PassRegion::without(), at(0))] {
        let (answer, named) = asked(region, range);
        assert!(
            matches!(answer, Err(GpuError::UsageMismatch { .. })),
            "{answer:?}"
        );
        assert!(!named);
    }
    for offset in [0, 2 * bytes - 8, 2 * bytes, u64::MAX - 8] {
        let (answer, named) = asked(image, at(offset));
        assert!(
            matches!(answer, Err(GpuError::OutOfBounds { .. })),
            "{offset}: {answer:?}"
        );
        assert!(!named);
    }
}

/// `the_cases_a_card_may_read_are_never_written` (G-R3.4, G-R3.5): a growth takes two service points:
/// the first makes the buffer and changes nothing a shader reads; the second writes the views of
/// the new buffer into the set of cases out of service, the case an image in flight reads keeping
/// its view until the card passed it; a second growth takes the first set again only after. Fault
/// seen failing: one set of cases, the case of the image in flight written again.
#[test]
fn the_cases_a_card_may_read_are_never_written() {
    use crate::tape::format::{BufferRange, BufferRef};
    use crate::tape::recorder::{PassHeader, PassRegion};

    let device = device(&DeviceOptions::default());
    let ring = device.upload_ring();
    let main = device.queues().native(QueueRole::Main);
    let index = || {
        let mut pass = device
            .begin_compute(&PassHeader::main(1, PassRegion::image(0)))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        pass.upload_span(&BufferRange {
            buffer: BufferRef::Upload,
            offset: 0,
            bytes: 16,
        })
        .unwrap_or_else(|error| panic!("a span: {error}"))
        .index
    };
    let case = |index| reference(&device).resource_case(index);
    device.serve_upload_ring(false);
    let (before, held) = (index(), case(index()));
    assert!(matches!(held, Some(CaseContent::Object { .. })));
    // An image in flight reads the case when the ring grows.
    let in_flight = reference(&device).simulate_submission(main);
    refuse_past(&device, ring.region_bytes() * 2);
    device.serve_upload_ring(false);
    assert_eq!(ring.switched(), 0, "the buffer made alone");
    assert_eq!((index(), case(before)), (before, held));
    device.serve_upload_ring(false);
    assert_eq!(ring.switched(), 1);
    let after = index();
    assert_ne!(after, before, "the other set in service");
    assert_ne!(case(after), held, "a view of the new buffer");
    // As long as the image runs, its case keeps its view, and no other growth begins.
    refuse_past(&device, ring.region_bytes() * 2);
    for _ in 0..4 {
        device.serve_upload_ring(false);
    }
    assert_eq!(
        case(before),
        held,
        "the case the card reads is never written"
    );
    assert_eq!(ring.switched(), 1, "two buffers at most");
    // The card passed: the views leave with their buffer, then the ring grows into their cases.
    reference(&device).simulate_progress(main, in_flight);
    for _ in 0..4 {
        device.serve_upload_ring(false);
    }
    assert_eq!((ring.switched(), index()), (2, before));
    assert_ne!(case(before), held);
}

/// `a_region_never_passes_the_view_of_the_card` (G-R3.3): under the smallest bound Vulkan guarantees,
/// 2^27 bytes a view, a region asked larger is brought to it at the opening, said once in the
/// journal; the size is rounded to the step of a view; and a growth wanted past the bound stops at
/// it, said once, and asks nothing more. Fault seen failing: the bound not read, the region as asked.
#[test]
fn a_region_never_passes_the_view_of_the_card() {
    use crate::module::GPU_CHANNEL;
    use crate::module::tests::journal_lines_after;

    /// Fixed (standard): the smallest `maxStorageBufferRange` Vulkan guarantees, and the largest
    /// `minStorageBufferOffsetAlignment`.
    const VULKAN_VIEW: (u64, u32) = (1 << 27, 256);
    let bounded = |(bytes, align): (u64, u32), asked: Option<u64>| {
        let mut profile = simulated_profile(ApiFamily::Vulkan, ALL_LINKS);
        profile.limits.buffer_view_bytes = bytes;
        profile.limits.buffer_view_align_bytes = align;
        let mut options = DeviceOptions::default();
        options.objects.upload.bytes_per_image = asked;
        device_on(Box::new(reference_backend_on(profile)), &options)
    };
    let lines = |before, said: &str| {
        journal_lines_after(before, GPU_CHANNEL, said)
            .unwrap_or_else(|error| panic!("the journal read: {error}"))
    };
    let before = t3dd_journal::newest_sequence();
    let device = bounded(VULKAN_VIEW, Some(VULKAN_VIEW.0 + 4_096));
    assert_eq!(device.upload_ring().region_bytes(), VULKAN_VIEW.0);
    let said = format!(
        "asks {} bytes; a view of the card reads {} bytes at most",
        VULKAN_VIEW.0 + 4_096,
        VULKAN_VIEW.0
    );
    assert_eq!(lines(before, &said), 1);
    drop(device);
    // The region on the step of a view, the slices of the realization counted from there.
    let set = bounded((u64::MAX, 1), None).upload_ring().region_bytes();
    let device = bounded((u64::MAX, 256), Some(set + 16));
    assert_eq!(device.upload_ring().region_bytes(), set + 256);
    for region in [0, 1] {
        assert_eq!(
            device.begin_upload_region(region),
            Ok(RegionOutcome::Opened)
        );
        let chunk = device
            .take_upload_chunk(region, 16, &mut no_write)
            .unwrap_or_else(|error| panic!("a chunk: {error}"));
        assert_eq!(chunk.offset, u64::from(region) * (set + 256));
    }
    drop(device);
    // A growth past the bound stops there, and nothing wants more.
    let bound = set + set / 2;
    let device = bounded((bound, 256), Some(set));
    let ring = device.upload_ring();
    device.serve_upload_ring(false);
    let before = t3dd_journal::newest_sequence();
    let first = ring.look();
    for _ in 0..2 {
        refuse_past(&device, set * 4);
        serve_ring_steps(&device, false);
        serve_ring_steps(&device, false);
        assert_eq!((ring.region_bytes(), ring.switched()), (bound, 1));
    }
    let said = format!("a view of the card reads {bound} bytes at most");
    assert_eq!(lines(before, &said), 1);
    // What an image is refused now lasts, and the journal says there is nothing to raise.
    let said = format!("as large as it may be, regions of {bound} bytes");
    assert_eq!(lines(before, &said), 1);
    assert!(device.hold_image_region(0));
    assert!(matches!(
        device.take_upload_chunk(0, set * 4, &mut no_write),
        Err(GpuError::UploadFull { .. })
    ));
    assert!(ring.has_refused(0) && !ring.makes_room(0, first));
}

/// Fixed (test): the threads that take slices of one region at once.
const WRITERS: u32 = 4;

#[test]
fn upload_slices_never_overlap_on_every_backend() {
    let device = device(&DeviceOptions::default());
    let ring = device.upload_ring();
    // Slices of a multiple of the alignment; the last one takes what is left, so that they
    // tile the region exactly whatever its size.
    let chunk = device.upload_align() * 4_096;
    let whole = ring.region_bytes();
    let main = device.queues().native(QueueRole::Main);
    assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
    // While a slice of the region is alive, the realization never opens it again under it,
    // even asked with a value reached; and the layer leaves an open region alone.
    let mut inside = None;
    let first = device
        .take_upload_chunk(1, chunk, &mut |slice| {
            let reached = NativeWait {
                queue: main,
                value: 0,
            };
            inside = Some((
                slice.len(),
                device.backend_ref().open_upload_region(1, Some(reached)),
                device.begin_upload_region(1),
            ));
        })
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    let lent = usize::try_from(chunk).unwrap_or(usize::MAX);
    assert_eq!(
        inside,
        Some((lent, Ok(RegionOutcome::NotYet), Ok(RegionOutcome::Opened)))
    );
    // Writers on every thread take the rest until the region is full, each slice written
    // whole with the number of its writer.
    let mut taken: Vec<(u64, u64)> = std::thread::scope(|scope| {
        let writers: Vec<_> = (0..WRITERS)
            .map(|writer| {
                let device = &device;
                scope.spawn(move || {
                    let mark = t3dd_base::saturated_u8_of_u32(writer);
                    let mut mine = Vec::new();
                    let mut asked = chunk;
                    // At most every slice of the region and the rest: a ring that does not
                    // move fails here, never loops.
                    for _ in 0..=whole / chunk + 1 {
                        let mut length = 0;
                        let made = device.take_upload_chunk(1, asked, &mut |slice| {
                            length = slice.len();
                            assert!(slice.fill(0, length, mark).is_ok());
                        });
                        match made {
                            Ok(made) => {
                                assert_eq!(u64::try_from(length).ok(), Some(made.bytes));
                                mine.push((made.offset, made.bytes));
                            }
                            Err(GpuError::UploadFull { left: 0, .. }) => return mine,
                            Err(GpuError::UploadFull { left, .. }) => asked = left.min(chunk),
                            Err(error) => panic!("a chunk: {error}"),
                        }
                    }
                    panic!("the region never filled")
                })
            })
            .collect();
        writers
            .into_iter()
            .flat_map(|writer| {
                writer
                    .join()
                    .unwrap_or_else(|_| panic!("a writer finishes"))
            })
            .collect()
    });
    taken.push((first.offset, first.bytes));
    taken.sort_unstable();
    // The slices tile the region exactly: none overlaps another, none is lost.
    let mut end = whole;
    for &(offset, bytes) in &taken {
        assert_eq!(
            offset, end,
            "{taken:?}: each slice starts where the last ended"
        );
        end = offset + bytes;
    }
    assert_eq!(end, 2 * whole);
    // Sealed, and its image reached: the region opens again, from its start.
    let value = reference(&device).simulate_submission(main);
    device
        .upload_ring()
        .seal(
            1,
            TimelinePoint {
                role: QueueRole::Main,
                value,
            },
        )
        .unwrap_or_else(|error| panic!("sealed: {error}"));
    reference(&device).simulate_progress(main, value);
    assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
    let again = device
        .take_upload_chunk(1, 1, &mut no_write)
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    assert_eq!(again.offset, whole);
}

#[test]
fn an_open_region_opens_again_without_moving() {
    let device = device(&DeviceOptions::default());
    assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
    let first = device
        .take_upload_chunk(0, 16, &mut no_write)
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    // Opened again for the same image, by the layer and by the realization asked with no
    // value: nothing moves, the next slice follows the first.
    assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
    assert_eq!(
        device.backend_ref().open_upload_region(0, None),
        Ok(RegionOutcome::Opened)
    );
    let second = device
        .take_upload_chunk(0, 16, &mut no_write)
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    assert!(
        second.offset >= first.offset + first.bytes,
        "{first:?} then {second:?}"
    );
    // The layer does not even ask the realization for a region open already.
    let openings = Arc::default();
    let probed = probe_device(1, false, &openings, &DeviceOptions::default());
    assert_eq!(probed.begin_upload_region(0), Ok(RegionOutcome::Opened));
    assert_eq!(probed.begin_upload_region(0), Ok(RegionOutcome::Opened));
    assert_eq!(openings.load(Ordering::Relaxed), 1);
}

#[test]
fn range_buffer_sends_only_changes() {
    let device = device_at_step(1, &DeviceOptions::default());
    let mut ranges = device
        .create_range_buffer(&buffer_desc(4_096), 8)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let range = ranges
        .take_range(256, 16)
        .unwrap_or_else(|| panic!("a range"));
    // A range taken is sent whole once.
    assert_eq!(ranges.pending_bytes(), 256);
    let mut sent = Vec::new();
    send_all(&mut ranges, &mut |offset, bytes| {
        sent.push((offset, bytes.len()))
    });
    assert_eq!(sent, vec![(range.offset(), 256)]);
    // The same bytes again: nothing to send.
    ranges
        .write(range, 0, &[0; 64])
        .unwrap_or_else(|error| panic!("written: {error}"));
    assert_eq!(ranges.pending_bytes(), 0);
    // One byte changed: one byte to send.
    let mut bytes = [0_u8; 64];
    bytes[10] = 7;
    ranges
        .write(range, 0, &bytes)
        .unwrap_or_else(|error| panic!("written: {error}"));
    assert_eq!(ranges.pending_bytes(), 1);
    sent.clear();
    send_all(&mut ranges, &mut |offset, bytes| {
        sent.push((offset, bytes.len()))
    });
    assert_eq!(sent, vec![(range.offset() + 10, 1)]);
    assert_eq!(ranges.pending_bytes(), 0);
    assert!(matches!(
        ranges.write(range, 250, &[1; 10]),
        Err(GpuError::OutOfBounds { .. })
    ));
}

#[test]
fn view_on_a_resource_being_destroyed_is_refused() {
    let device = device(&DeviceOptions::default());
    let texture = device
        .create_texture(&texture_desc(8), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    device
        .destroy(DeviceObject::Texture(texture))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    let held = device.objects.views.held_count();
    assert_eq!(
        device.create_view(&ViewDesc {
            resource: ViewResource::Texture(texture),
            writable: false,
        }),
        Err(GpuError::UseAfterDestroy { object: "texture" })
    );
    // Nothing taken: no case, no dependant; the texture leaves at once.
    assert_eq!(device.objects.views.held_count(), held);
    assert_eq!(device.serve_objects().released, 1);
    let sampler = device
        .create_sampler(&SamplerDesc::default())
        .unwrap_or_else(|error| panic!("a sampler: {error}"));
    assert!(matches!(
        reference(&device).sampler_case(sampler.index()),
        Some(CaseContent::Object { .. })
    ));
}

#[test]
fn a_dependant_of_a_case_taken_again_never_reaches_its_next_occupant() {
    // One slot, so that the next occupant takes the case of the one before.
    let slots: ObjectSlots<u32> =
        ObjectSlots::new("tests", "none", 1).unwrap_or_else(|error| panic!("a table: {error}"));
    let native = NativeSlot::new(0, 1, 0);
    let first = slots.publish(
        slots.take().unwrap_or_else(|error| panic!("{error}")),
        native,
        1,
    );
    // A creation read the first occupant live, then was suspended; it is destroyed and
    // released, and its case taken again.
    slots
        .mark(first, "test")
        .unwrap_or_else(|error| panic!("marked: {error}"));
    assert!(!slots.park(first), "no dependant: released at once");
    slots.release(first);
    let next = slots.publish(
        slots.take().unwrap_or_else(|error| panic!("{error}")),
        native,
        2,
    );
    assert_eq!(next.index(), first.index());
    // The suspended creation takes its dependant now: refused, nothing taken.
    assert_eq!(
        slots.take_dependant(first, "test"),
        Err(GpuError::StaleHandle { object: "test" })
    );
    assert!(!slots.drop_dependant(first));
    // The next occupant, destroyed, leaves at once: no ghost dependant holds it.
    slots
        .mark(next, "test")
        .unwrap_or_else(|error| panic!("marked: {error}"));
    assert!(!slots.park(next), "the next occupant is named by nothing");
    assert_eq!(slots.retiring(next).map(|(_, count)| count), Some(0));
}

#[test]
fn a_full_table_of_the_process_is_named_by_a_gpu_code() {
    let part = "test.part";
    let refusals = [
        named_part(part, Err(AccountsFull), Ok(test_name())),
        named_part(part, Ok(test_account()), Err(NameError::TableFull)),
    ];
    let expected = [
        (codes::ACCOUNT_REFUSED, AccountsFull.code()),
        (codes::NAME_REFUSED, NameError::TableFull.code()),
    ];
    for (refusal, (code, cause)) in refusals.iter().zip(expected) {
        let error = refusal.err().unwrap_or_else(|| panic!("{part} is refused"));
        // A code of `gpu`, declared by its module; the code of the table joined.
        assert_eq!(error.code(), code);
        assert!(codes::ALL.contains(&&code), "{code} is declared");
        let said = error.to_string();
        assert!(said.starts_with(code.as_str()), "{said}");
        assert!(said.contains(cause.as_str()), "{said}");
        assert!(said.contains(part), "{said}");
    }
}

/// Fixed (test): the ranges of a buffer of ranges an essay of its marks takes.
const RANGES_MARKED: u32 = 64;
/// Fixed (test): the bytes of each of these ranges.
const RANGE_BYTES: u64 = 64;

/// Fixed (test): two fields apart in a range, at these offsets, of four bytes each.
const FIELDS: [u64; 2] = [8, 20];

/// A buffer of ranges of `RANGES_MARKED` ranges of `RANGE_BYTES`, each taken and sent once.
fn ranges_taken(device: &GpuDevice) -> (RangeBuffer, Vec<RangeId>) {
    let mut ranges = device
        .create_range_buffer(
            &buffer_desc(RANGE_BYTES * u64::from(RANGES_MARKED)),
            RANGES_MARKED,
        )
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let taken = (0..RANGES_MARKED)
        .map(|_| {
            ranges
                .take_range(RANGE_BYTES, 1)
                .unwrap_or_else(|| panic!("a range"))
        })
        .collect();
    send_all(&mut ranges, &mut |_, _| {});
    (ranges, taken)
}

#[test]
fn a_refused_send_keeps_what_it_did_not_send() {
    let device = device_at_step(1, &DeviceOptions::default());
    let (mut ranges, taken) = ranges_taken(&device);
    for (rank, range) in taken.iter().enumerate() {
        let byte = t3dd_base::saturated_u8(rank + 1);
        ranges
            .write(*range, 8, &[byte; 8])
            .unwrap_or_else(|error| panic!("written: {error}"));
    }
    let whole = ranges.pending_bytes();
    // The buffer is refused in the middle of the send (another refusal than the room): what
    // was taken is sent, the span refused and those after it kept whole.
    let mut left = whole / 2;
    let mut first = Vec::new();
    let gone = GpuError::StaleHandle { object: "buffer" };
    let refused = ranges.send(&mut |offset, bytes| {
        let asked = length_of(bytes);
        if asked > left {
            return Err(gone);
        }
        left -= asked;
        first.push((offset, bytes.to_vec()));
        Ok(asked)
    });
    assert_eq!(refused, Err(gone));
    let sent: u64 = first.iter().map(|(_, bytes)| length_of(bytes)).sum();
    assert!(sent > 0 && sent < whole, "{sent} of {whole}");
    assert_eq!(ranges.pending_bytes(), whole - sent);
    // The next send takes the rest, byte for byte, none twice.
    let mut second = Vec::new();
    send_all(&mut ranges, &mut |offset, bytes| {
        second.push((offset, bytes.to_vec()));
    });
    assert_eq!(ranges.pending_bytes(), 0);
    let mut every: Vec<(u64, Vec<u8>)> = first.into_iter().chain(second).collect();
    every.sort_unstable();
    let expected: Vec<(u64, Vec<u8>)> = taken
        .iter()
        .enumerate()
        .map(|(rank, range)| {
            let byte = t3dd_base::saturated_u8(rank + 1);
            (range.offset() + 8, vec![byte; 8])
        })
        .collect();
    assert_eq!(every, expected);
}

/// Fixed (test): the bytes a send of these tests takes at most, as a region of an image would.
const REGION_BYTES: u64 = 256;
/// Fixed (test): the bytes of a range larger than that region: three regions and one byte.
const LARGE_RANGE_BYTES: u64 = 3 * REGION_BYTES + 1;
/// Fixed (test): the bytes of the small range marked after the large one.
const SMALL_RANGE_BYTES: u64 = 64;
/// Fixed (test): the bytes of the buffer that holds both.
const PIECES_BUFFER_BYTES: u64 = 4_096;
/// Fixed (test): the sends a test of pieces makes at most, past the four it needs.
const SENDS_AT_MOST: u32 = 8;

/// A buffer of ranges with a large range, then a small one, both written: the bytes of each,
/// distinct, so that a byte sent out of place shows.
fn large_then_small(device: &GpuDevice) -> (RangeBuffer, [(RangeId, Vec<u8>); 2]) {
    let mut ranges = device
        .create_range_buffer(&buffer_desc(PIECES_BUFFER_BYTES), 2)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let written = [LARGE_RANGE_BYTES, SMALL_RANGE_BYTES].map(|bytes| {
        let range = ranges
            .take_range(bytes, 1)
            .unwrap_or_else(|| panic!("a range"));
        let pattern = image_bytes(bytes, 0);
        ranges
            .write(range, 0, &pattern)
            .unwrap_or_else(|error| panic!("written: {error}"));
        (range, pattern)
    });
    (ranges, written)
}

/// The bytes of a range of `bytes` at image `image`: each byte its own, distinct from those of
/// a range of another length at the same place, and changed at every image.
fn image_bytes(bytes: u64, image: u64) -> Vec<u8> {
    (0..bytes)
        .map(|at| u8::try_from((at + bytes + image) % u64::from(u8::MAX)).unwrap_or(0) + 1)
        .collect()
}

/// The image `byte` was written at, at `at` of a range of `bytes`, as `image_bytes` writes it:
/// none for a byte never received.
fn image_of(byte: u8, at: u64, bytes: u64) -> Option<u64> {
    let period = u64::from(u8::MAX);
    let value = u64::from(byte.checked_sub(1)?);
    Some((value + period - (at + bytes) % period) % period)
}

/// One send that takes at most `budget` bytes in all, as a region of an image holds them,
/// copied into `received` at their offset: the spans it took bytes of, their offset and the
/// bytes taken.
fn send_within(ranges: &mut RangeBuffer, budget: u64, received: &mut [u8]) -> Vec<(u64, u64)> {
    let mut left = budget;
    let mut handed = Vec::new();
    ranges
        .send(&mut |offset, bytes| {
            let taken = left.min(length_of(bytes));
            let at = usize::try_from(offset).unwrap_or(usize::MAX);
            let count = usize::try_from(taken).unwrap_or(usize::MAX);
            received[at..at + count].copy_from_slice(&bytes[..count]);
            left -= taken;
            if taken > 0 {
                handed.push((offset, taken));
            }
            Ok(taken)
        })
        .unwrap_or_else(|error| panic!("a lack of room is no refusal: {error}"));
    handed
}

/// One send with the region full, as the upload ring says it: `gpu.upload_full` for every
/// span, which is never a refusal.
fn send_with_the_ring_full(ranges: &mut RangeBuffer) {
    let full = ranges.send(&mut |_, bytes| {
        Err(GpuError::UploadFull {
            asked: length_of(bytes),
            left: 0,
        })
    });
    assert_eq!(full, Ok(()), "a lack of room is no refusal");
}

/// Whether the bytes at `offset` of the buffer are of `range`.
fn within(range: RangeId, offset: u64) -> bool {
    (range.offset()..range.offset() + range.bytes()).contains(&offset)
}

/// Whether `handed` took bytes of `range`, in any piece of it.
fn took_of(handed: &[(u64, u64)], range: RangeId) -> bool {
    handed.iter().any(|&(offset, _)| within(range, offset))
}

/// The bytes of `range` in `received`.
fn bytes_of(received: &[u8], range: RangeId) -> &[u8] {
    let start = usize::try_from(range.offset()).unwrap_or(usize::MAX);
    let length = usize::try_from(range.bytes()).unwrap_or(usize::MAX);
    &received[start..start + length]
}

/// That every byte of `range` in `received` arrived, as `image_bytes` writes it, at image
/// `image` written less than `bound` images ago: a range rewritten at every image and sent
/// within `bound` images has an age of at most `bound` less one.
fn assert_arrived_within(received: &[u8], range: RangeId, image: u64, bound: u64) {
    for (at, &byte) in (0..).zip(bytes_of(received, range)) {
        let written = image_of(byte, at, range.bytes())
            .unwrap_or_else(|| panic!("byte {at} of {range:?} never arrived, at image {image}"));
        assert!(
            image.checked_sub(written).is_some_and(|age| age < bound),
            "byte {at} of {range:?}, of image {written} at image {image}"
        );
    }
}

#[test]
fn a_range_larger_than_the_region_arrives_in_pieces() {
    let device = device(&DeviceOptions::default());
    let (mut ranges, [(large, large_bytes), (small, small_bytes)]) = large_then_small(&device);
    let mut received = vec![0; usize::try_from(PIECES_BUFFER_BYTES).unwrap_or(0)];
    let mut sends = 0;
    let mut small_at = None;
    for send in 1..=SENDS_AT_MOST {
        if ranges.pending_bytes() == 0 {
            break;
        }
        let handed = send_within(&mut ranges, REGION_BYTES, &mut received);
        sends = send;
        if small_at.is_none() && took_of(&handed, small) {
            small_at = Some(send);
        }
    }
    // The large range in four pieces, the small one with the second: none waits behind it.
    assert_eq!(sends, 4, "the large range arrives whole, in pieces");
    assert_eq!(
        small_at,
        Some(2),
        "the small range leaves at the second send"
    );
    assert_eq!(bytes_of(&received, large), large_bytes.as_slice());
    assert_eq!(bytes_of(&received, small), small_bytes.as_slice());
    // A region full, said by gpu.upload_full: no byte taken, never a refusal, and nothing
    // changes, the order neither: the next send, with room, starts with the large range, and
    // the small one leaves at the send after it.
    let (mut ranges, [(large, _), (small, small_bytes)]) = large_then_small(&device);
    let whole = ranges.pending_bytes();
    send_with_the_ring_full(&mut ranges);
    assert_eq!(ranges.pending_bytes(), whole, "nothing sent, nothing lost");
    received.fill(0);
    let handed = send_within(&mut ranges, REGION_BYTES, &mut received);
    assert_eq!(handed, vec![(large.offset(), REGION_BYTES)]);
    let handed = send_within(&mut ranges, REGION_BYTES, &mut received);
    assert_eq!(handed.first(), Some(&(small.offset(), SMALL_RANGE_BYTES)));
    assert_eq!(bytes_of(&received, small), small_bytes.as_slice());
}

/// Fixed (test): the ranges a test of rewrites writes at every image, the large one and the
/// small one.
const REWRITTEN_RANGES: u64 = 2;

#[test]
fn a_range_rewritten_every_image_arrives_whole() {
    let device = device_at_step(1, &DeviceOptions::default());
    let (mut ranges, [(large, _), (small, _)]) = large_then_small(&device);
    // The bound, in sends: (k + 1) × ⌈L ÷ R⌉, k the other ranges listed, R the room a send
    // gives the large range at its head, a room of an image.
    let bound = REWRITTEN_RANGES * LARGE_RANGE_BYTES.div_ceil(REGION_BYTES);
    // The same bound for the small range, which a send holds whole: two images.
    let small_bound = REWRITTEN_RANGES * SMALL_RANGE_BYTES.div_ceil(REGION_BYTES);
    let mut received = vec![0; usize::try_from(PIECES_BUFFER_BYTES).unwrap_or(0)];
    let last = 2 * bound + 1;
    // `image_of` reads the image modulo the period of the bytes: every image must be under it.
    assert!(last < u64::from(u8::MAX), "{last} images");
    for image in 1..=last {
        // Both rewritten whole, every byte changed: the start of each marked at every image.
        for range in [large, small] {
            ranges
                .write(range, 0, &image_bytes(range.bytes(), image))
                .unwrap_or_else(|error| panic!("written: {error}"));
        }
        send_within(&mut ranges, REGION_BYTES, &mut received);
        // Every byte of each range arrived once its bound passed, the end of the large one
        // too, written less than its bound ago.
        for (range, range_bound) in [(large, bound), (small, small_bound)] {
            if image >= range_bound {
                assert_arrived_within(&received, range, image, range_bound);
            }
        }
    }
    // Written once and never again: each byte leaves once, none twice.
    let (mut ranges, [(large, _), (small, _)]) = large_then_small(&device);
    let mut sent = [0; 2];
    for _ in 0..bound {
        if ranges.pending_bytes() == 0 {
            break;
        }
        for (offset, taken) in send_within(&mut ranges, REGION_BYTES, &mut received) {
            sent[usize::from(!within(large, offset))] += taken;
        }
    }
    assert_eq!(ranges.pending_bytes(), 0);
    assert_eq!(sent, [large.bytes(), small.bytes()]);
}

/// Fixed (test): a range many times the room of an image, and half a room more, so that its
/// end leaves in a piece of its own.
const LONG_RANGE_BYTES: u64 = 8 * REGION_BYTES + REGION_BYTES / 2;
/// Fixed (test): the rounds of its bound the test of a long range plays, the first one
/// included, which brings every byte once.
const BOUND_ROUNDS: u64 = 4;

#[test]
fn a_range_rewritten_every_image_keeps_every_byte_within_its_bound() {
    let device = device(&DeviceOptions::default());
    let mut ranges = device
        .create_range_buffer(&buffer_desc(PIECES_BUFFER_BYTES), 1)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let range = ranges
        .take_range(LONG_RANGE_BYTES, 1)
        .unwrap_or_else(|| panic!("a range"));
    // A range alone: each byte leaves within ⌈L ÷ R⌉ sends, its end too.
    let bound = LONG_RANGE_BYTES.div_ceil(REGION_BYTES);
    let last = BOUND_ROUNDS * bound;
    // `image_of` reads the image modulo the period of the bytes: every image must be under it.
    assert!(last < u64::from(u8::MAX), "{last} images");
    let mut received = vec![0; usize::try_from(PIECES_BUFFER_BYTES).unwrap_or(0)];
    for image in 1..=last {
        ranges
            .write(range, 0, &image_bytes(LONG_RANGE_BYTES, image))
            .unwrap_or_else(|error| panic!("written: {error}"));
        send_within(&mut ranges, REGION_BYTES, &mut received);
        if image < bound {
            continue;
        }
        assert_arrived_within(&received, range, image, bound);
    }
}

/// Fixed (test): a range two rooms of an image and a half long, listed between two ranges of a
/// room each.
const BETWEEN_RANGE_BYTES: u64 = 2 * REGION_BYTES + REGION_BYTES / 2;
/// Fixed (test): the ranges listed in the test of a range reached without room.
const LISTED_RANGES: u32 = 3;

#[test]
fn a_range_reached_without_room_keeps_its_place() {
    let device = device(&DeviceOptions::default());
    let mut ranges = device
        .create_range_buffer(&buffer_desc(PIECES_BUFFER_BYTES), LISTED_RANGES)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    // Listed in this order: a range of a room, the long one, another of a room, all three
    // rewritten whole at every image, a room of an image for each send.
    let [first, long, third] = [REGION_BYTES, BETWEEN_RANGE_BYTES, REGION_BYTES].map(|bytes| {
        ranges
            .take_range(bytes, 1)
            .unwrap_or_else(|| panic!("a range"))
    });
    // The bound, in sends: (k + 1) × ⌈L ÷ R⌉, k the two other ranges.
    let bound = u64::from(LISTED_RANGES) * BETWEEN_RANGE_BYTES.div_ceil(REGION_BYTES);
    let last = 2 * bound;
    // `image_of` reads the image modulo the period of the bytes: every image must be under it.
    assert!(last < u64::from(u8::MAX), "{last} images");
    let mut received = vec![0; usize::try_from(PIECES_BUFFER_BYTES).unwrap_or(0)];
    for image in 1..=last {
        for range in [first, long, third] {
            ranges
                .write(range, 0, &image_bytes(range.bytes(), image))
                .unwrap_or_else(|error| panic!("written: {error}"));
        }
        send_within(&mut ranges, REGION_BYTES, &mut received);
        // Every byte of each range arrived once its bound passed, written less than its bound
        // ago: the long one, and the two others, of a room each.
        for range in [first, long, third] {
            let range_bound = u64::from(LISTED_RANGES) * range.bytes().div_ceil(REGION_BYTES);
            if image >= range_bound {
                assert_arrived_within(&received, range, image, range_bound);
            }
        }
    }
}

/// Fixed (test): two ranges of two rooms of an image each, for the test of a ring full every
/// other image.
const TWO_ROOMS_BYTES: u64 = 2 * REGION_BYTES;
/// Fixed (test): the ranges of that test.
const ALTERNATE_RANGES: u32 = 2;
/// Fixed (test): one image in this many has room, the others none.
const IMAGES_PER_ROOM: u64 = 2;

#[test]
fn two_ranges_with_the_ring_full_every_other_image_both_arrive() {
    let device = device(&DeviceOptions::default());
    let mut ranges = device
        .create_range_buffer(&buffer_desc(PIECES_BUFFER_BYTES), ALTERNATE_RANGES)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let both = [TWO_ROOMS_BYTES; ALTERNATE_RANGES as usize].map(|bytes| {
        ranges
            .take_range(bytes, 1)
            .unwrap_or_else(|| panic!("a range"))
    });
    // The bound, in useful sends: (k + 1) × ⌈L ÷ R⌉, k the other range; one useful send every
    // other image, so twice that in images.
    let useful = u64::from(ALTERNATE_RANGES) * TWO_ROOMS_BYTES.div_ceil(REGION_BYTES);
    let bound = IMAGES_PER_ROOM * useful;
    let last = 2 * bound;
    // `image_of` reads the image modulo the period of the bytes: every image must be under it.
    assert!(last < u64::from(u8::MAX), "{last} images");
    let mut received = vec![0; usize::try_from(PIECES_BUFFER_BYTES).unwrap_or(0)];
    for image in 1..=last {
        for range in both {
            ranges
                .write(range, 0, &image_bytes(range.bytes(), image))
                .unwrap_or_else(|error| panic!("written: {error}"));
        }
        // A room of an image at odd images; the ring full at the others.
        if image % IMAGES_PER_ROOM == 1 {
            send_within(&mut ranges, REGION_BYTES, &mut received);
        } else {
            send_with_the_ring_full(&mut ranges);
        }
        if image < bound {
            continue;
        }
        // Every byte of both arrived, written less than the bound ago.
        for range in both {
            assert_arrived_within(&received, range, image, bound);
        }
    }
}

/// Fixed (test): the bytes a range costs for its send, as the doc of the buffer of ranges says.
const SEND_BYTES_PER_RANGE: usize = 72;
/// Fixed (test): the bytes of a span, its start and its end, as that doc says.
const SPAN_BYTES_SAID: usize = 16;
/// Fixed (test): the spans of what waits of one node, the one leaving and the fresh one.
const SPANS_PER_NODE: usize = 2;
/// Fixed (test): the bytes a send takes of a range written whole, short of the range.
const SENT_IN_PART: u64 = 16;
/// Fixed (test): a range written in its middle, at this offset, then given back.
const WRITTEN_AT: u64 = 40;
/// Fixed (test): the bytes of the range taken in its place, short of where the first was
/// written.
const SHORT_RANGE_BYTES: u64 = 16;

#[test]
fn the_pending_spans_of_a_node_are_aligned_on_their_size() {
    // Aligned on their size, a power of two: a mark touches one line of cache, never two.
    assert!(PENDING_BYTES.is_power_of_two());
    assert_eq!(PENDING_ALIGN, PENDING_BYTES);
}

#[test]
fn the_memory_of_a_range_is_what_its_doc_says() {
    let device = device_at_step(1, &DeviceOptions::default());
    let (ranges, _) = ranges_taken(&device);
    // A span in 16 bytes; two per node, the one leaving and the fresh one.
    assert_eq!(SPAN_BYTES, SPAN_BYTES_SAID);
    assert_eq!(PENDING_BYTES, SPANS_PER_NODE * SPAN_BYTES_SAID);
    // Two nodes per range, and the one of its block, each a state and a place in the list.
    let per_node = SEND_BYTES_PER_RANGE / 2;
    let nodes = usize::try_from(RANGES_MARKED).unwrap_or(0) * 2 + 1;
    assert_eq!(ranges.send_reserve_bytes(), per_node * nodes);
    // A range sent in part, then marked at its start: the rest leaves first, from where the
    // part ended, then the byte marked; the start of the span leaving never moves back.
    let mut ranges = device
        .create_range_buffer(&buffer_desc(RANGE_BYTES), 1)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let range = ranges
        .take_range(RANGE_BYTES, 1)
        .unwrap_or_else(|| panic!("a range"));
    let mut received = vec![0; usize::try_from(RANGE_BYTES).unwrap_or(0)];
    let handed = send_within(&mut ranges, SENT_IN_PART, &mut received);
    assert_eq!(handed, vec![(range.offset(), SENT_IN_PART)]);
    ranges
        .write(range, 0, &[1])
        .unwrap_or_else(|error| panic!("written: {error}"));
    let handed = send_within(&mut ranges, RANGE_BYTES, &mut received);
    assert_eq!(
        handed,
        vec![
            (range.offset() + SENT_IN_PART, RANGE_BYTES - SENT_IN_PART),
            (range.offset(), 1)
        ]
    );
    // A range written in its middle and given back after its mark: the range taken in its
    // place sends its own bytes only, nothing of the old mark.
    let mut ranges = device
        .create_range_buffer(&buffer_desc(RANGE_BYTES), 1)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let old = ranges
        .take_range(RANGE_BYTES, 1)
        .unwrap_or_else(|| panic!("a range"));
    send_all(&mut ranges, &mut |_, _| {});
    ranges
        .write(old, WRITTEN_AT, &[1; 4])
        .unwrap_or_else(|error| panic!("written: {error}"));
    ranges
        .give_range(old)
        .unwrap_or_else(|error| panic!("given back: {error}"));
    assert_eq!(ranges.pending_bytes(), 0);
    let new = ranges
        .take_range(SHORT_RANGE_BYTES, 1)
        .unwrap_or_else(|| panic!("a range"));
    assert_eq!(new.offset(), old.offset());
    assert_eq!(ranges.pending_bytes(), SHORT_RANGE_BYTES);
    let mut sent = Vec::new();
    send_all(&mut ranges, &mut |offset, bytes| {
        sent.push((offset, length_of(bytes)))
    });
    assert_eq!(sent, vec![(new.offset(), SHORT_RANGE_BYTES)]);
}

#[test]
fn a_span_just_sent_is_not_sent_again_with_the_fresh_one() {
    let device = device_at_step(1, &DeviceOptions::default());
    let mut ranges = device
        .create_range_buffer(&buffer_desc(RANGE_BYTES), 1)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let range = ranges
        .take_range(RANGE_BYTES, 1)
        .unwrap_or_else(|| panic!("a range"));
    let mut received = vec![0; usize::try_from(RANGE_BYTES).unwrap_or(0)];
    // Sent in part at one image, then written whole at the next, which has room: the rest of
    // the span leaving goes, then the fresh span less what just went, each byte once.
    send_within(&mut ranges, SENT_IN_PART, &mut received);
    let rewritten = image_bytes(RANGE_BYTES, 1);
    ranges
        .write(range, 0, &rewritten)
        .unwrap_or_else(|error| panic!("written: {error}"));
    // Room for both spans whole, so that a byte sent twice would show: L bytes in all.
    let handed = send_within(&mut ranges, 2 * RANGE_BYTES, &mut received);
    assert_eq!(
        handed,
        vec![
            (range.offset() + SENT_IN_PART, RANGE_BYTES - SENT_IN_PART),
            (range.offset(), SENT_IN_PART)
        ]
    );
    assert_eq!(bytes_of(&received, range), rewritten.as_slice());
    // Nothing left listed for nothing.
    assert_eq!(ranges.pending_bytes(), 0);
    assert!(send_within(&mut ranges, RANGE_BYTES, &mut received).is_empty());
}

/// Fixed (test): where a range is written in its middle.
const MIDDLE_AT: u64 = 16;
/// Fixed (test): the bytes written there, more than a send in part takes.
const MIDDLE_BYTES: u64 = 32;

/// A buffer of one range of `RANGE_BYTES`, written in its middle and sent in part, then written
/// whole, the rest of the middle lying strictly inside the fresh span: the buffer, its range,
/// the bytes written last, and what was received.
fn rest_inside_the_fresh_span(device: &GpuDevice) -> (RangeBuffer, RangeId, Vec<u8>, Vec<u8>) {
    let mut ranges = device
        .create_range_buffer(&buffer_desc(RANGE_BYTES), 1)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let range = ranges
        .take_range(RANGE_BYTES, 1)
        .unwrap_or_else(|| panic!("a range"));
    let mut received = vec![0; usize::try_from(RANGE_BYTES).unwrap_or(0)];
    send_all(&mut ranges, &mut |_, _| {});
    ranges
        .write(range, MIDDLE_AT, &image_bytes(MIDDLE_BYTES, 1))
        .unwrap_or_else(|error| panic!("written: {error}"));
    send_within(&mut ranges, SENT_IN_PART, &mut received);
    let rewritten = image_bytes(RANGE_BYTES, 2);
    ranges
        .write(range, 0, &rewritten)
        .unwrap_or_else(|error| panic!("written: {error}"));
    (ranges, range, rewritten, received)
}

#[test]
fn a_span_sent_inside_the_fresh_one_is_not_sent_again() {
    let device = device_at_step(1, &DeviceOptions::default());
    let rest = MIDDLE_AT + SENT_IN_PART;
    let end = MIDDLE_AT + MIDDLE_BYTES;
    let after = RANGE_BYTES - end;
    // Room for every span whole: the rest of the middle, then the piece of the fresh span after
    // it, so that the span leaving only moves on, then the piece before it; each byte once, L
    // bytes in all.
    let (mut ranges, range, rewritten, mut received) = rest_inside_the_fresh_span(&device);
    let handed = send_within(&mut ranges, 2 * RANGE_BYTES, &mut received);
    let at = |offset: u64| range.offset() + offset;
    assert_eq!(
        handed,
        vec![(at(rest), end - rest), (at(end), after), (at(0), rest)]
    );
    assert_eq!(bytes_of(&received, range), rewritten.as_slice());
    assert_eq!(ranges.pending_bytes(), 0);
    // Room short of the piece after: it keeps its rest, which leaves first at the next send,
    // then the piece before; each byte once still.
    let (mut ranges, range, rewritten, mut received) = rest_inside_the_fresh_span(&device);
    let at = |offset: u64| range.offset() + offset;
    let cut = after / 2;
    let handed = send_within(&mut ranges, end - rest + cut, &mut received);
    assert_eq!(handed, vec![(at(rest), end - rest), (at(end), cut)]);
    let handed = send_within(&mut ranges, 2 * RANGE_BYTES, &mut received);
    assert_eq!(handed, vec![(at(end + cut), after - cut), (at(0), rest)]);
    assert_eq!(bytes_of(&received, range), rewritten.as_slice());
    assert_eq!(ranges.pending_bytes(), 0);
}

#[test]
fn a_refused_range_buffer_destruction_can_be_tried_again() {
    let mut options = DeviceOptions::default();
    options.objects.retire.capacity = RETIRE_CAPACITY_LOWEST;
    let device = device_at_step(1, &options);
    let mut ranges = device
        .create_range_buffer(&buffer_desc(RANGE_BYTES), 1)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let range = ranges
        .take_range(RANGE_BYTES, 1)
        .unwrap_or_else(|| panic!("a range"));
    send_all(&mut ranges, &mut |_, _| {});
    fill_the_retire_queue(&device);
    // Refused: the buffer stays whole, written and sent as before.
    assert!(matches!(
        ranges.destroy(&device),
        Err(GpuError::RetireFull { .. })
    ));
    ranges
        .write(range, 0, &[1; 4])
        .unwrap_or_else(|error| panic!("written after the refusal: {error}"));
    let mut sent = Vec::new();
    send_all(&mut ranges, &mut |offset, bytes| {
        sent.push((offset, bytes.to_vec()))
    });
    assert_eq!(sent, vec![(range.offset(), vec![1; 4])]);
    // The queue passed: destroyed again, it is emptied, its ranges of before refused.
    device.serve_objects();
    device.serve_objects();
    ranges
        .destroy(&device)
        .unwrap_or_else(|error| panic!("destroyed again: {error}"));
    assert_eq!(
        ranges.write(range, 0, &[2; 4]),
        Err(GpuError::StaleHandle { object: "range" })
    );
    assert_eq!(ranges.pending_bytes(), 0);
    assert_eq!(ranges.send_reserve_bytes(), 0);
    // The buffer of the card given back once every queue passed it.
    pass_every_queue(&device);
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(
        device.destroy(DeviceObject::Buffer(ranges.buffer())),
        Err(GpuError::StaleHandle { object: "buffer" })
    );
}

#[test]
fn a_range_given_back_is_refused_by_its_generation() {
    let device = device_at_step(1, &DeviceOptions::default());
    let mut ranges = device
        .create_range_buffer(&buffer_desc(RANGE_BYTES), 1)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let old = ranges
        .take_range(RANGE_BYTES, 1)
        .unwrap_or_else(|| panic!("a range"));
    ranges
        .give_range(old)
        .unwrap_or_else(|error| panic!("given back: {error}"));
    // Written after its return: refused.
    let stale = Err(GpuError::StaleHandle { object: "range" });
    assert_eq!(ranges.write(old, 0, &[1; 4]), stale);
    // Taken again by another, at the same place.
    let new = ranges
        .take_range(RANGE_BYTES, 1)
        .unwrap_or_else(|| panic!("a range"));
    assert_eq!(new.offset(), old.offset());
    send_all(&mut ranges, &mut |_, _| {});
    // The old handle is refused, and the range of the new owner left whole.
    assert_eq!(ranges.give_range(old), stale);
    assert_eq!(ranges.write(old, 0, &[1; 4]), stale);
    assert_eq!(ranges.pending_bytes(), 0);
    ranges
        .write(new, 0, &[2; 4])
        .unwrap_or_else(|error| panic!("the new owner writes: {error}"));
    assert_eq!(ranges.pending_bytes(), 4);
    ranges
        .give_range(new)
        .unwrap_or_else(|error| panic!("the new owner gives it back: {error}"));
}

#[test]
fn the_marks_of_many_ranges_stay_one_per_range() {
    let device = device_at_step(1, &DeviceOptions::default());
    let (mut ranges, taken) = ranges_taken(&device);
    // Two fields apart in each range, in every range: one span per range, from the first to
    // the last byte changed of the range, never one across the buffer.
    for range in &taken {
        for offset in FIELDS {
            ranges
                .write(*range, offset, &[9; 4])
                .unwrap_or_else(|error| panic!("written: {error}"));
        }
    }
    let span = FIELDS[1] + 4 - FIELDS[0];
    assert_eq!(ranges.pending_bytes(), span * u64::from(RANGES_MARKED));
    let mut spans = 0;
    send_all(&mut ranges, &mut |_, bytes| {
        spans += 1;
        assert_eq!(u64::try_from(bytes.len()).ok(), Some(span));
    });
    assert_eq!(spans, RANGES_MARKED);
    // A write of the same bytes marks nothing.
    ranges
        .write(taken[0], FIELDS[0], &[9; 4])
        .unwrap_or_else(|error| panic!("written: {error}"));
    assert_eq!(ranges.pending_bytes(), 0);
}

#[test]
fn a_retirement_is_queued_only_once_announced() {
    let watch = Arc::new(Watch::default());
    let device = watched_device(&watch);
    let small = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    let submitted = submit_everywhere(&device);
    // Its `retire` runs a service point before it forwards: that service point sees no
    // request, so it asks the release of nothing the realization was not told of.
    device
        .destroy(DeviceObject::Buffer(small))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    assert_eq!(watch.early.load(Ordering::Relaxed), 0);
    for (queue, value) in submitted {
        reference(&device).simulate_progress(queue, value);
    }
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(watch.early.load(Ordering::Relaxed), 0);
}

#[test]
fn a_refused_retire_leaves_nothing_marked() {
    let watch = Arc::new(Watch::default());
    let device = watched_device(&watch);
    let small = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    watch.refuse.store(true, Ordering::Relaxed);
    assert_eq!(
        device.destroy(DeviceObject::Buffer(small)),
        Err(GpuError::NativeRefused {
            object: "a retirement"
        })
    );
    // Live, its place given back, nothing queued.
    assert_eq!(device.buffer_state(small), ResourceState::Ready);
    assert!(
        device
            .resource(DeviceObject::Buffer(small))
            .is_some_and(|entry| !entry.retiring)
    );
    assert_eq!(device.objects.places.load(Ordering::Relaxed), 0);
    assert_eq!(device.serve_objects().waiting, 0);
    // Told again, it retires as any other.
    watch.refuse.store(false, Ordering::Relaxed);
    device
        .destroy(DeviceObject::Buffer(small))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    assert_eq!(device.objects.places.load(Ordering::Relaxed), 1);
}

#[test]
fn a_slot_not_announced_is_never_released() {
    let device = device(&DeviceOptions::default());
    let small = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    let (_, native) = device
        .objects
        .buffers
        .live(small.raw(), "buffer")
        .unwrap_or_else(|error| panic!("live: {error}"));
    pass_every_queue(&device);
    // Live, every queue past it, never retired: the realization refuses its release.
    assert_eq!(
        ObjectBackend::release(reference(&device), native),
        Err(NotYet)
    );
    assert_eq!(device.buffer_state(small), ResourceState::Ready);
}

/// The sampler `device` gives for `desc`.
fn sampler_of(device: &GpuDevice, desc: &SamplerDesc) -> SamplerId {
    device
        .create_sampler(desc)
        .unwrap_or_else(|error| panic!("a sampler: {error}"))
}

/// A thousand equal requests take one case, which leaves after the last use and once the card is past
/// the images submitted until then; another description, or the same one while the first retires, has
/// a case of its own. Faults to be seen: a case per request; the case given back at the first
/// destruction; a use taken on a sampler that retires.
#[test]
fn equal_descriptions_of_samplers_share_one_case_until_the_last_use() {
    const USES: usize = 1_000;
    let device = device(&every_queue_native());
    let samplers = &device.objects.samplers;
    let desc = SamplerDesc {
        magnify: SamplerFilter::Linear,
        ..SamplerDesc::default()
    };
    let sampler = sampler_of(&device, &desc);
    for _ in 1..USES {
        assert_eq!(sampler_of(&device, &desc), sampler);
    }
    assert_eq!(samplers.held_count(), 1);
    let other = sampler_of(&device, &SamplerDesc::default());
    assert_ne!(other.index(), sampler.index());
    // Every use given back but one: the sampler stays, and nothing waits.
    let leaves = || device.destroy(DeviceObject::Sampler(sampler));
    for _ in 1..USES {
        assert_eq!(leaves(), Ok(()));
    }
    pass_every_queue(&device);
    let report = device.serve_objects();
    assert_eq!((report.released, report.nulled, report.waiting), (0, 0, 0));
    assert!(samplers.live(sampler.raw(), "sampler").is_ok());
    // The last use, an image still on each queue: the case holds the sampler until the card is past.
    let submitted = submit_everywhere(&device);
    assert_eq!(leaves(), Ok(()));
    assert_eq!(leaves(), Err(GpuError::AlreadyRetiring));
    let case = || reference(&device).sampler_case(sampler.index());
    let again = sampler_of(&device, &desc);
    assert_ne!(
        again.index(),
        sampler.index(),
        "one that retires is not taken again"
    );
    for _ in 0..3 {
        assert_eq!(device.serve_objects().released, 0);
    }
    assert_eq!(samplers.held_count(), 3, "the case stays taken");
    for (queue, value) in submitted {
        reference(&device).simulate_progress(queue, value);
    }
    // The realization proves it in two calls: the neutral value, then the object.
    let released: u32 = (0..3)
        .map(|_| {
            pass_every_queue(&device);
            device.serve_objects().released
        })
        .sum();
    assert_eq!(released, 1);
    assert!(!matches!(case(), Some(CaseContent::Object { .. })));
    assert_eq!(samplers.held_count(), 2);
    assert!(samplers.live(again.raw(), "sampler").is_ok());
}

/// Equal descriptions asked by several threads together take one case, and as many destructions give
/// it back. Fault to be seen: two creations that run together, each finding no sampler.
#[test]
fn equal_descriptions_asked_together_take_one_case() {
    const THREADS: usize = 4;
    const ROUNDS: usize = 200;
    let device = device(&every_queue_native());
    let desc = SamplerDesc::default();
    for _ in 0..ROUNDS {
        let together = Barrier::new(THREADS);
        let made: Vec<SamplerId> = std::thread::scope(|scope| {
            let asked: Vec<_> = (0..THREADS)
                .map(|_| {
                    scope.spawn(|| {
                        together.wait();
                        sampler_of(&device, &desc)
                    })
                })
                .collect();
            asked
                .into_iter()
                .map(|thread| thread.join().unwrap_or_else(|_| panic!("a thread ends")))
                .collect()
        });
        assert!(made.iter().all(|sampler| *sampler == made[0]), "{made:?}");
        assert_eq!(device.objects.samplers.held_count(), 1);
        for sampler in made {
            assert_eq!(device.destroy(DeviceObject::Sampler(sampler)), Ok(()));
        }
        for _ in 0..3 {
            pass_every_queue(&device);
            let _ = device.serve_objects();
        }
        assert_eq!(device.objects.samplers.held_count(), 0);
    }
}

/// A sampler whose count of uses is at its end is not shared once more: the next equal request takes
/// a case of its own. Fault to be seen: the count carried out of its word, a sampler in use given
/// back at its next destruction.
#[test]
fn a_full_count_of_uses_is_never_passed() {
    let device = device(&DeviceOptions::default());
    let desc = SamplerDesc::default();
    let sampler = sampler_of(&device, &desc);
    let word = &device.objects.samplers.words[widen(sampler.raw().index())];
    word.store(
        word_of(sampler.raw().generation().get(), LIVE, COUNT_MAX),
        Ordering::Release,
    );
    assert_ne!(sampler_of(&device, &desc).index(), sampler.index());
    assert_eq!(count_of(word.load(Ordering::Acquire)), COUNT_MAX);
}

#[test]
fn a_neutral_case_is_said_by_release() {
    let device = device(&DeviceOptions::default());
    let named = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let alone = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let view = view_of(&device, ViewResource::Buffer(named));
    let sampler = device
        .create_sampler(&SamplerDesc::default())
        .unwrap_or_else(|error| panic!("a sampler: {error}"));
    let objects = &device.objects;
    let native = |live: Result<(u32, NativeSlot), GpuError>| {
        live.unwrap_or_else(|error| panic!("live: {error}")).1
    };
    let natives = [
        native(objects.views.live(view.raw(), "view")),
        native(objects.samplers.live(sampler.raw(), "sampler")),
        native(objects.buffers.live(alone.raw(), "buffer")),
    ];
    for object in [
        DeviceObject::View(view),
        DeviceObject::Sampler(sampler),
        DeviceObject::Buffer(alone),
    ] {
        device
            .destroy(object)
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    let release = |slot| ObjectBackend::release(reference(&device), slot);
    // A view and a sampler: the neutral value in the case first, then the object.
    for slot in &natives[..2] {
        assert_eq!(release(*slot), Ok(Released::Nulled));
        assert_eq!(release(*slot), Ok(Released::Gone));
    }
    // A buffer has no case: destroyed in one call.
    assert_eq!(release(natives[2]), Ok(Released::Gone));
}

#[test]
fn a_placed_resource_keeps_its_heap() {
    let device = device(&DeviceOptions::default());
    let (heap, placed) = placed_in_heap(&device);
    // The heap destroyed first: it waits on its placed buffer, whatever the counters say.
    device
        .destroy(DeviceObject::Heap(heap))
        .unwrap_or_else(|error| panic!("the heap destroyed: {error}"));
    pass_every_queue(&device);
    assert_eq!(device.serve_objects().released, 0);
    assert!(
        device
            .resource(DeviceObject::Heap(heap))
            .is_some_and(|entry| entry.retiring)
    );
    // The buffer leaves, then the heap after it.
    device
        .destroy(DeviceObject::Buffer(placed))
        .unwrap_or_else(|error| panic!("the buffer destroyed: {error}"));
    pass_every_queue(&device);
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(device.resource(DeviceObject::Buffer(placed)), None);
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(device.resource(DeviceObject::Heap(heap)), None);
}

#[test]
fn a_resource_no_empty_block_holds_takes_its_own_allocation() {
    // A block that is no power of two, and a footprint one step past it.
    let mut options = DeviceOptions::default();
    let block = *GpuHeapSettings::BLOCK_BYTES_RANGE.start() + PROBE_ALIGN * 3 + 7;
    options.objects.heap.block_bytes = Some(block);
    options.objects.heap.dedicated_min_bytes =
        Some(*GpuHeapSettings::DEDICATED_MIN_BYTES_RANGE.end());
    let device = probe_device(PROBE_ALIGN, false, &Arc::default(), &options);
    let bytes = block + PROBE_ALIGN;
    assert!(!SubAllocator::empty_block_holds(block, bytes, PROBE_ALIGN));
    for _ in 0..2 {
        let buffer = device
            .create_buffer(&buffer_desc(bytes), None)
            .unwrap_or_else(|error| panic!("a buffer of its own: {error}"));
        let object = DeviceObject::Buffer(buffer);
        assert!(device.resource(object).is_some(), "the buffer is listed");
        assert_eq!(device.placement(object), None, "an allocation of its own");
    }
    // No block was born.
    assert_eq!(device.memory_report().blocks, 0);
}

#[test]
fn a_block_of_the_device_is_neither_placed_in_nor_destroyed() {
    let device = device(&DeviceOptions::default());
    let small = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    let block = device
        .placement(DeviceObject::Buffer(small))
        .unwrap_or_else(|| panic!("a small buffer lives in a block"));
    let placed = Placement {
        heap: block.heap,
        offset: block.offset,
    };
    let refused = |result: Result<(), GpuError>| {
        assert!(
            matches!(result, Err(GpuError::UsageMismatch { .. })),
            "{result:?}"
        );
    };
    refused(
        device
            .create_buffer(&buffer_desc(4_096), Some(placed))
            .map(|_| ()),
    );
    refused(device.destroy(DeviceObject::Heap(block.heap)));
    // Nothing changed: the block is open, listed, and holds its buffer.
    assert_eq!(device.memory_report().blocks, 1);
    assert!(
        device
            .resource(DeviceObject::Heap(block.heap))
            .is_some_and(|entry| entry.block && !entry.retiring)
    );
    assert_eq!(device.buffer_state(small), ResourceState::Ready);
}

#[test]
fn a_heap_destroyed_twice_is_refused_by_its_name() {
    let mut options = DeviceOptions::default();
    options.objects.objects.max_heaps = Some(*GpuHandleSettings::MAX_HEAPS_RANGE.start());
    let device = device(&options);
    let desc = heap_desc(64 << 10);
    let heap = device
        .create_heap(&desc)
        .unwrap_or_else(|error| panic!("a heap: {error}"));
    // Every other slot of the table taken: the slot of the heap, once given back, is the one
    // the next block takes.
    let (_, refused) = fill(device.objects.sizes.max_heaps, || {
        device.create_heap(&desc).map(|_| ())
    });
    assert!(matches!(refused, GpuError::TableFull { .. }), "{refused}");
    // The other destruction passes between the read of the word and that of the flag: the
    // heap given back, its slot taken again by a block of the device's own, its flag raised.
    let block = Arc::new(OnceLock::new());
    let seen = Arc::clone(&block);
    device
        .objects
        .blocks
        .between_word_and_flag
        .set(Box::new(move |device: &GpuDevice| {
            device
                .destroy(DeviceObject::Heap(heap))
                .unwrap_or_else(|error| panic!("destroyed first: {error}"));
            pass_every_queue(device);
            assert_eq!(device.serve_objects().released, 1);
            let small = device
                .create_buffer(&buffer_desc(4_096), None)
                .unwrap_or_else(|error| panic!("a small buffer: {error}"));
            let placed = device
                .placement(DeviceObject::Buffer(small))
                .unwrap_or_else(|| panic!("a small buffer lives in a block"));
            assert_eq!(placed.heap.raw().index(), heap.raw().index());
            let _ = seen.set(placed.heap);
        }));
    assert_eq!(
        device.destroy(DeviceObject::Heap(heap)),
        Err(GpuError::StaleHandle { object: "heap" })
    );
    // The block stays live and listed, nothing marked.
    let block = *block
        .get()
        .unwrap_or_else(|| panic!("the other destruction passed"));
    assert_eq!(device.memory_report().blocks, 1);
    assert!(
        device
            .resource(DeviceObject::Heap(block))
            .is_some_and(|entry| entry.block && !entry.retiring)
    );
}

#[test]
fn a_critical_pressure_trims_only_once_a_block_empties() {
    let device = device(&DeviceOptions::default());
    let small = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    let used = device
        .backend_ref()
        .memory()
        .used_bytes
        .unwrap_or_else(|| panic!("the reference backend says what it allocated"));
    reference(&device).set_budget(used);
    let walks = || device.objects.blocks.walks.load(Ordering::Relaxed);
    // Critical, no block empty: no walk of the blocks, service point after service point.
    for _ in 0..3 {
        let report = device.serve_objects();
        assert_eq!(device.objects.budget.pressure(), MemoryPressure::Critical);
        assert_eq!(report.trim, TrimReport::default());
    }
    assert_eq!(walks(), 0);
    // The block empties: one walk, the block given back, then none again.
    device
        .destroy(DeviceObject::Buffer(small))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    pass_every_queue(&device);
    assert_eq!(device.serve_objects().released, 1);
    let report = device.serve_objects();
    assert_eq!(walks(), 1);
    assert_eq!(
        report.trim.given_back_bytes,
        device.objects.sizes.first_block_bytes
    );
    device.serve_objects();
    assert_eq!(walks(), 1);
    assert_eq!(device.memory_report().blocks, 0);
}

/// A small buffer made in a block of `device`, then destroyed and released: the heap of its
/// block, open and empty.
fn an_emptied_block(device: &GpuDevice) -> HeapId {
    let small = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    let block = device
        .placement(DeviceObject::Buffer(small))
        .unwrap_or_else(|| panic!("in a block"))
        .heap;
    device
        .destroy(DeviceObject::Buffer(small))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    pass_every_queue(device);
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(device.memory_report().blocks, 1);
    block
}

#[test]
fn a_refused_creation_leaves_the_blocks_as_they_were() {
    let device = device(&DeviceOptions::default());
    let block = an_emptied_block(&device);
    // The heap of the empty block found refuses the dependant of a creation.
    device
        .objects
        .heaps
        .mark(block.raw(), "heap")
        .unwrap_or_else(|error| panic!("marked: {error}"));
    assert!(matches!(
        device.create_buffer(&buffer_desc(4_096), None),
        Err(GpuError::UseAfterDestroy { .. })
    ));
    device.objects.heaps.unmark(block.raw());
    // Still among the empty ones, as a trim counts them.
    assert_eq!(
        device.trim(true).given_back_bytes,
        device.objects.sizes.first_block_bytes
    );
    // The range the refused creation took is back in its block: the next one takes the block
    // from its start.
    let again = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let placement = device
        .placement(DeviceObject::Buffer(again))
        .unwrap_or_else(|| panic!("in a block"));
    assert_eq!((placement.heap, placement.offset), (block, 0));
    device
        .destroy(DeviceObject::Buffer(again))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    pass_every_queue(&device);
    assert_eq!(device.serve_objects().released, 1);
    // The block is still among the empty ones: a trim gives it back.
    assert_eq!(
        device.trim(false).given_back_bytes,
        device.objects.sizes.first_block_bytes
    );
    assert_eq!(device.memory_report().blocks, 0);
}

/// A trim says the bytes it gives back to the budget: the bytes the API made of each block, as
/// the budget took them, not the bytes a block asks. Fault seen failing: the bytes asked counted.
#[test]
fn a_trim_says_the_bytes_the_blocks_took() {
    /// Fixed (test): the step the reference rounds its heaps to, and the bytes it makes past it.
    const HEAP_STEP: u64 = 4_096;
    let device = device(&DeviceOptions::default());
    reference(&device).make_heaps(HEAP_STEP, HEAP_STEP);
    let block = an_emptied_block(&device);
    let taken = device
        .resource(DeviceObject::Heap(block))
        .and_then(|entry| entry.taken_bytes)
        .unwrap_or_else(|| panic!("the bytes the block took"));
    assert_ne!(
        taken, device.objects.sizes.first_block_bytes,
        "made past its bytes"
    );
    assert_eq!(device.trim(true).given_back_bytes, taken, "counted");
    assert_eq!(device.trim(false).given_back_bytes, taken, "given back");
}

/// Makes a small buffer on `device` while the take in a new block is refused: the new block
/// fails, and stays listed open and empty, as its destruction was refused.
fn a_new_block_fails(device: &GpuDevice) {
    device
        .objects
        .blocks
        .refuse_new_take
        .store(true, Ordering::Relaxed);
    assert!(matches!(
        device.create_buffer(&buffer_desc(4_096), None),
        Err(GpuError::OutOfBounds { .. })
    ));
    device
        .objects
        .blocks
        .refuse_new_take
        .store(false, Ordering::Relaxed);
    assert_eq!(device.memory_report().blocks, 1, "listed open and empty");
}

#[test]
fn a_block_the_queue_refuses_is_given_back_later() {
    // The queue of retirements full.
    let mut options = DeviceOptions::default();
    options.objects.retire.capacity = RETIRE_CAPACITY_LOWEST;
    let device = device(&options);
    fill_the_retire_queue(&device);
    a_new_block_fails(&device);
    pass_every_queue(&device);
    device.serve_objects();
    device.serve_objects();
    let given_back = device.trim(false);
    assert_eq!(
        given_back.given_back_bytes,
        device.objects.sizes.first_block_bytes
    );
    assert_eq!(device.memory_report().blocks, 0);
    // The realization refuses `retire`.
    let watch = Arc::new(Watch::default());
    watch.quiet.store(true, Ordering::Relaxed);
    let device = watched_device(&watch);
    watch.refuse.store(true, Ordering::Relaxed);
    a_new_block_fails(&device);
    assert_eq!(watch.refused.load(Ordering::Relaxed), 1);
    watch.refuse.store(false, Ordering::Relaxed);
    assert_eq!(
        device.trim(false).given_back_bytes,
        device.objects.sizes.first_block_bytes
    );
    assert_eq!(device.memory_report().blocks, 0);
}

/// Fixed (test): the service points under a critical pressure that follow a block emptied.
const CRITICAL_SERVICE_POINTS: u32 = 4;

#[test]
fn trim_retries_only_a_full_queue() {
    let watch = Arc::new(Watch::default());
    let device = watched_device(&watch);
    an_emptied_block(&device);
    // Critical, the block emptied, a realization that refuses `retire` for good: one try, the
    // block counted refused, then none again until another block empties.
    let used = device
        .backend_ref()
        .memory()
        .used_bytes
        .unwrap_or_else(|| panic!("the reference backend says what it allocated"));
    reference(&device).set_budget(used);
    watch.refuse.store(true, Ordering::Relaxed);
    let refused: u32 = (0..CRITICAL_SERVICE_POINTS)
        .map(|_| device.serve_objects().trim.refused_blocks)
        .sum();
    assert_eq!(device.objects.budget.pressure(), MemoryPressure::Critical);
    assert_eq!(refused, 1);
    assert_eq!(watch.refused.load(Ordering::Relaxed), 1);
    assert_eq!(device.memory_report().blocks, 1, "the block stays open");
}

#[test]
fn a_full_queue_makes_the_service_point_trim_again() {
    let mut options = DeviceOptions::default();
    options.objects.retire.capacity = RETIRE_CAPACITY_LOWEST;
    let device = device(&options);
    an_emptied_block(&device);
    fill_the_retire_queue(&device);
    let used = device
        .backend_ref()
        .memory()
        .used_bytes
        .unwrap_or_else(|| panic!("the reference backend says what it allocated"));
    reference(&device).set_budget(used);
    // Critical, the queue of retirements full: the block refused, the flag raised again.
    assert_eq!(device.serve_objects().trim.refused_blocks, 1);
    // The queue passed: a later service point trims again, and gives the block back, with no
    // trim asked by hand.
    pass_every_queue(&device);
    let given_back: u64 = (0..CRITICAL_SERVICE_POINTS)
        .map(|_| device.serve_objects().trim.given_back_bytes)
        .sum();
    assert_eq!(given_back, device.objects.sizes.first_block_bytes);
    assert_eq!(device.memory_report().blocks, 0);
}

/// Makes objects by `make` until a refusal, at most `bound` and one more: how many were made,
/// and the refusal.
fn fill(bound: u32, mut make: impl FnMut() -> Result<(), GpuError>) -> (u32, GpuError) {
    for made in 0..=bound {
        if let Err(refused) = make() {
            return (made, refused);
        }
    }
    panic!("more than {bound} objects made")
}

#[test]
fn every_table_fills_to_its_own_bound() {
    // Each table at the lowest bound of its own setting; what the device took is read back,
    // a limit of the card being able to bring a table under its bound.
    let mut options = DeviceOptions::default();
    let objects = &mut options.objects;
    objects.objects.max_buffers = Some(*GpuHandleSettings::MAX_BUFFERS_RANGE.start());
    objects.objects.max_textures = Some(*GpuHandleSettings::MAX_TEXTURES_RANGE.start());
    objects.objects.max_heaps = Some(*GpuHandleSettings::MAX_HEAPS_RANGE.start());
    objects.table.resource_slots = Some(*GpuTableSettings::RESOURCE_SLOTS_RANGE.start());
    objects.table.sampler_slots = Some(*GpuTableSettings::SAMPLER_SLOTS_RANGE.start());
    let device = device(&options);
    let sizes = device.objects.sizes;
    let (buffers_bound, textures_bound, heaps_bound) =
        (sizes.max_buffers, sizes.max_textures, sizes.max_heaps);
    let (resource_slots, sampler_slots) = (sizes.resource_slots, sizes.sampler_slots);
    let full = |refused: GpuError, setting: &str| match refused {
        GpuError::TableFull { setting: named, .. } => assert_eq!(named, setting),
        other => panic!("{other} instead of the table of {setting}"),
    };
    // Every table at its bound together, the blocks of the device's own among the heaps.
    let mut buffers = Vec::new();
    let (made, refused) = fill(buffers_bound, || {
        buffers.push(device.create_buffer(&buffer_desc(4_096), None)?);
        Ok(())
    });
    assert_eq!(made, buffers_bound);
    full(refused, crate::GpuHandleSettings::MAX_BUFFERS_NAME);
    let (made, refused) = fill(textures_bound, || {
        device.create_texture(&texture_desc(16), None).map(|_| ())
    });
    assert_eq!(made, textures_bound);
    full(refused, crate::GpuHandleSettings::MAX_TEXTURES_NAME);
    let blocks = device.memory_report().blocks;
    let heap = heap_desc(64 << 10);
    let (made, refused) = fill(heaps_bound, || device.create_heap(&heap).map(|_| ()));
    assert_eq!(made + blocks, heaps_bound);
    full(refused, crate::GpuHandleSettings::MAX_HEAPS_NAME);
    let resource = ViewResource::Buffer(buffers[0]);
    let (made, refused) = fill(resource_slots, || {
        device
            .create_view(&ViewDesc {
                resource,
                writable: false,
            })
            .map(|_| ())
    });
    assert_eq!(made + ring_cases(&device), resource_slots);
    full(refused, crate::GpuTableSettings::RESOURCE_SLOTS_NAME);
    // One case per description: as many descriptions as the table and the refusal take.
    let mut descriptions = distinct_samplers();
    let (made, refused) = fill(sampler_slots, || {
        let desc = descriptions
            .next()
            .unwrap_or_else(|| panic!("a description left"));
        device.create_sampler(&desc).map(|_| ())
    });
    assert_eq!(made, sampler_slots);
    full(refused, crate::GpuTableSettings::SAMPLER_SLOTS_NAME);
}

#[test]
fn the_levels_past_the_bits_of_an_extent_count_one_texel_each() {
    let mut desc = texture_desc(4);
    let texel = desc.format.texel_bytes();
    // Every level walked one by one: the extents halved, never under one texel.
    let walked = |levels: u32| -> u64 {
        (0..levels)
            .map(|level| {
                let side = |extent: u32| u64::from(extent.checked_shr(level).unwrap_or(0).max(1));
                side(desc.width) * side(desc.height)
            })
            .sum()
    };
    for mips in [1, 3, u32::BITS, u32::BITS + 5] {
        desc.mips = mips;
        assert_eq!(desc.packed_bytes(), walked(mips) * texel, "{mips} levels");
    }
    // A count of levels no file should hold: a texel per level past the bits, at once.
    desc.mips = u32::MAX;
    let past = u64::from(u32::MAX - u32::BITS);
    assert_eq!(desc.packed_bytes(), (walked(u32::BITS) + past) * texel);
}

#[test]
fn the_memory_groups_by_its_key_in_order() {
    let device = device(&DeviceOptions::default());
    let other = declare_account("test.gpu.grouped").unwrap_or_else(|_| panic!("an account"));
    let accounts = [test_account(), other];
    let bytes = 256;
    for round in 0..3 {
        for account in accounts {
            let desc = BufferDesc {
                account,
                ..buffer_desc(bytes << round)
            };
            device
                .create_buffer(&desc, None)
                .unwrap_or_else(|error| panic!("a buffer: {error}"));
        }
    }
    let each = bytes + (bytes << 1) + (bytes << 2);
    let mut out = Vec::new();
    // One group per account, its bytes summed, the groups in the order of their numbers.
    device.memory_by(MemoryGrouping::Account, &mut out);
    let mut expected: Vec<_> = accounts
        .iter()
        .map(|&account| MemoryGroup::Account(account, each))
        .collect();
    expected.sort_unstable_by_key(|group| match group {
        MemoryGroup::Account(account, _) => account.raw(),
        _ => 0,
    });
    assert_eq!(out, expected);
    // One kind for them all.
    device.memory_by(MemoryGrouping::Kind, &mut out);
    assert_eq!(out, vec![MemoryGroup::Kind(MemoryKind::Device, each * 2)]);
}

#[test]
fn a_stale_handle_never_reads_the_next_occupant() {
    // One slot, so that the next occupant takes the case of the one before.
    let slots: ObjectSlots<u32> =
        ObjectSlots::new("tests", "none", 1).unwrap_or_else(|error| panic!("a table: {error}"));
    let take = || slots.take().unwrap_or_else(|error| panic!("{error}"));
    let first = slots.publish(take(), NativeSlot::new(1, 1, 0), 1);
    // A reading of the old handle reads its word, then is suspended.
    let (slot, word) = slots
        .word(first)
        .unwrap_or_else(|| panic!("the first occupant is live"));
    // The object is destroyed and released, its slot taken again.
    slots
        .mark(first, "test")
        .unwrap_or_else(|error| panic!("marked: {error}"));
    assert!(!slots.park(first), "no dependant: released at once");
    slots.release(first);
    let second = NativeSlot::new(2, 1, 0);
    let next = slots.publish(take(), second, 2);
    // The reading goes on: it reads the native slot of the next occupant, and refuses it.
    let read = slots.native_acquired(slot);
    assert_eq!(read, second);
    assert_eq!(
        slots.confirm(slot, word, read, "test"),
        Err(GpuError::StaleHandle { object: "test" })
    );
    // On one thread: the old handle refused, the new one read.
    assert_eq!(
        slots.live(first, "test"),
        Err(GpuError::StaleHandle { object: "test" })
    );
    assert_eq!(slots.live(next, "test"), Ok((next.index(), second)));
    // A dependant taken between the two loads changes the count only: still live.
    let (slot, word) = slots
        .word(next)
        .unwrap_or_else(|| panic!("the next occupant is live"));
    slots
        .take_dependant(next, "test")
        .unwrap_or_else(|error| panic!("a dependant: {error}"));
    assert_eq!(slots.confirm(slot, word, second, "test"), Ok(second));
}

#[test]
fn a_dry_trim_changes_nothing() {
    let device = device(&DeviceOptions::default());
    let small = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    device
        .destroy(DeviceObject::Buffer(small))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    pass_every_queue(&device);
    assert_eq!(device.serve_objects().released, 1);
    let before = device.memory_report();
    let places = device.objects.places.load(Ordering::Relaxed);
    // Counted, nothing given back.
    let dry = device.trim(true);
    assert_eq!(dry.given_back_bytes, device.objects.sizes.first_block_bytes);
    assert_eq!(device.memory_report(), before);
    assert_eq!(device.objects.places.load(Ordering::Relaxed), places);
    // The same block, given back for real afterwards.
    assert_eq!(device.trim(false), dry);
    assert_eq!(device.memory_report().blocks, 0);
}

/// A buffer and a texture on `device`: the resources a view may name.
fn resources_of(device: &GpuDevice) -> [ViewResource; 2] {
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    [ViewResource::Buffer(buffer), ViewResource::Texture(texture)]
}

#[test]
fn a_resource_destroyed_while_its_view_is_made_leaves_no_dependant() {
    for hook in [ViewHook::Before, ViewHook::BeforeThenServe] {
        let watch = Arc::new(Watch::default());
        let device = watched_device(&watch);
        for resource in resources_of(&device) {
            let held = device.objects.views.held_count();
            // The layer takes the dependant, then the resource is destroyed before the view is
            // forwarded: the realization refuses it.
            watch.set_view_hook(hook);
            assert_eq!(
                device.create_view(&ViewDesc {
                    resource,
                    writable: false,
                }),
                Err(GpuError::UseAfterDestroy { object: "resource" }),
                "{hook:?}"
            );
            // No case taken, the dependant given back, the resource put back if it parked.
            assert_eq!(device.objects.views.held_count(), held, "{hook:?}");
            let entry = device
                .resource(object_of(resource))
                .unwrap_or_else(|| panic!("{hook:?}: the resource retires"));
            assert!(entry.retiring);
            assert_eq!(entry.held_by, 0, "{hook:?}: no dependant left behind");
            assert_eq!(device.waiting_on_views(), 0, "{hook:?}");
            // Nothing submitted: it leaves at the next service point.
            assert_eq!(device.serve_objects().released, 1, "{hook:?}");
            assert_eq!(device.resource(object_of(resource)), None);
        }
        assert_eq!(watch.early.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn a_resource_destroyed_once_its_view_is_made_waits_on_it() {
    let watch = Arc::new(Watch::default());
    let device = watched_device(&watch);
    for resource in resources_of(&device) {
        // The realization made the view, then the resource is destroyed before the layer
        // publishes it: the view lives, and its resource waits on it.
        watch.set_view_hook(ViewHook::After);
        let view = view_of(&device, resource);
        assert!(matches!(
            reference(&device).resource_case(view.index()),
            Some(CaseContent::Object { .. })
        ));
        let entry = device
            .resource(object_of(resource))
            .unwrap_or_else(|| panic!("the resource retires"));
        assert!(entry.retiring);
        assert_eq!(entry.held_by, 1);
        assert_eq!(device.serve_objects().released, 0);
        assert_eq!(device.waiting_on_views(), 1, "it parks on its view");
        device
            .destroy(DeviceObject::View(view))
            .unwrap_or_else(|error| panic!("the view destroyed: {error}"));
        // The neutral value, the view, then the resource it put back.
        let released: Vec<_> = (0..3).map(|_| device.serve_objects().released).collect();
        assert_eq!(released, vec![0, 1, 1]);
        assert_eq!(device.resource(object_of(resource)), None);
        assert_eq!(device.waiting_on_views(), 0);
    }
    assert_eq!(watch.early.load(Ordering::Relaxed), 0);
}

/// Fixed (test): how many times each destruction the layer refuses is tried.
const REFUSALS_REPEATED: u32 = 3;

#[test]
fn a_destruction_the_layer_refuses_gives_its_place_back() {
    // The fewest places the setting admits.
    let mut options = DeviceOptions::default();
    options.objects.retire.capacity = RETIRE_CAPACITY_LOWEST;
    let device = device(&options);
    let capacity = device.objects.sizes.retire_capacity;
    assert!(capacity - 2 <= device.objects.sizes.resource_slots);
    let places = || device.objects.places.load(Ordering::Relaxed);
    let buffer = || {
        device
            .create_buffer(&buffer_desc(256), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    };
    // A handle gone: destroyed and released.
    let gone = buffer();
    device
        .destroy(DeviceObject::Buffer(gone))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    assert_eq!(device.serve_objects().released, 1);
    let retiring = buffer();
    let live = [buffer(), buffer()];
    let block = device
        .placement(DeviceObject::Buffer(live[0]))
        .unwrap_or_else(|| panic!("a small buffer lives in a block"))
        .heap;
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    // Every place but one taken: a buffer retiring and objects with a case, views of the texture.
    let views: Vec<_> = (2..capacity)
        .map(|_| cased(&device, ViewResource::Texture(texture)))
        .collect();
    let taken = [DeviceObject::Buffer(retiring)]
        .into_iter()
        .chain(views.iter().copied());
    for object in taken {
        device
            .destroy(object)
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    assert_eq!(places(), capacity - 1);
    for _ in 0..REFUSALS_REPEATED {
        assert_eq!(
            device.destroy(DeviceObject::Buffer(retiring)),
            Err(GpuError::AlreadyRetiring)
        );
        assert_eq!(device.destroy(views[0]), Err(GpuError::AlreadyRetiring));
        assert_eq!(
            device.destroy(DeviceObject::Buffer(gone)),
            Err(GpuError::StaleHandle { object: "buffer" })
        );
        assert!(matches!(
            device.destroy(DeviceObject::Heap(block)),
            Err(GpuError::UsageMismatch { .. })
        ));
    }
    // Each refusal gave its place back: the last one is still free, and it is the last.
    assert_eq!(places(), capacity - 1);
    assert_eq!(device.destroy(DeviceObject::Buffer(live[0])), Ok(()));
    assert_eq!(
        device.destroy(DeviceObject::Buffer(live[1])),
        Err(GpuError::RetireFull { capacity })
    );
    assert_eq!(places(), capacity);
    // A full queue keeps nothing either: once a service point gave places back, it passes.
    assert_eq!(device.serve_objects().released, 2, "the two buffers");
    assert_eq!(device.destroy(DeviceObject::Buffer(live[1])), Ok(()));
}

/// The passes of the stop of `a_listed_entry_never_mixes_two_resources`.
static ENTRY_STOP_PASSES: AtomicU32 = AtomicU32::new(0);

/// The stop of `a_listed_entry_never_mixes_two_resources`, which `held_at` runs between its first
/// read of the word of the slot `index` and the lock of the information: counted; then, only
/// when it gets that lock by a try, given back at once (a fault that holds the lock there never
/// makes it block), the slot is released and taken again by its next generation, whose
/// information is that generation.
fn take_the_slot_again(slots: &ObjectSlots<u32>, index: u32) {
    ENTRY_STOP_PASSES.fetch_add(1, Ordering::Relaxed);
    if slots.info.try_lock().is_err() {
        return;
    }
    let generation = generation_of(slots.words[widen(index)].load(Ordering::Relaxed));
    let Some(generation) = NonZeroU32::new(generation) else {
        return;
    };
    slots.release(RawHandle::new(index, generation));
    let taken = slots
        .take()
        .unwrap_or_else(|error| panic!("the slot given back: {error}"));
    let next = generation.get().checked_add(1).unwrap_or(1);
    slots.publish(taken, NativeSlot::new(0, next, 0), next);
}

/// Fixed (test): the entries `a_listed_entry_never_mixes_two_resources` reads.
const ENTRIES_READ: u32 = 8;

#[test]
fn a_listed_entry_never_mixes_two_resources() {
    // One slot, each information the generation it is published under.
    let mut slots: ObjectSlots<u32> =
        ObjectSlots::new("tests", "none", 1).unwrap_or_else(|error| panic!("a table: {error}"));
    slots.after_word = Some(take_the_slot_again);
    let index = slots
        .take()
        .unwrap_or_else(|error| panic!("a slot: {error}"));
    let first = slots.publish(index, NativeSlot::new(0, 1, 0), 1);
    assert_eq!(first.generation().get(), 1);
    let before = ENTRY_STOP_PASSES.load(Ordering::Relaxed);
    let mut generation = first.generation().get();
    for _ in 0..ENTRIES_READ {
        let held = slots
            .held_at(index)
            .unwrap_or_else(|| panic!("the slot is held"));
        // Read again under the lock, the word and the information are those of one occupant.
        assert_eq!(
            held.info,
            held.handle.generation().get(),
            "an entry mixes two occupants"
        );
        // That occupant took the slot again, before the lock: a stop that moves nothing proves
        // nothing.
        generation += 1;
        assert_eq!(
            held.info, generation,
            "the slot is taken again at each reading"
        );
    }
    // The stop was reached at each reading: a stop never run would prove nothing.
    assert_eq!(
        ENTRY_STOP_PASSES.load(Ordering::Relaxed) - before,
        ENTRIES_READ
    );
}

#[test]
fn a_free_slot_is_skipped_without_the_lock() {
    // Four slots: one published, one taken and never published, one published then released,
    // one never taken.
    let slots: ObjectSlots<u32> =
        ObjectSlots::new("tests", "none", 4).unwrap_or_else(|error| panic!("a table: {error}"));
    let take = || {
        slots
            .take()
            .unwrap_or_else(|error| panic!("a slot: {error}"))
    };
    let published = take();
    slots.publish(published, NativeSlot::new(0, 1, 0), 1);
    let _taken = take();
    let released = take();
    let gone = slots.publish(released, NativeSlot::new(1, 1, 0), 1);
    assert_eq!(slots.release(gone), Some(1));
    let locks = || INFO_LOCKS.with(core::cell::Cell::get);
    // A count of the locks taken, and not a lock held by the test: taking again a lock this
    // thread holds would never return, and the test would hang instead of failing.
    let before = locks();
    let entries = (0..slots.capacity())
        .filter_map(|index| slots.held_at(index))
        .count();
    assert_eq!(entries, 1, "the slot published alone");
    assert_eq!(
        locks() - before,
        1,
        "the lock taken for the slot held alone"
    );
    let before = locks();
    let natives = (0..slots.capacity())
        .filter_map(|index| slots.native_held_at(index))
        .count();
    assert_eq!(natives, 1, "the slot published alone");
    assert_eq!(
        locks() - before,
        1,
        "the lock taken for the slot held alone"
    );
}

/// Fixed (test): the small buffers `a_page_of_resources_takes_no_lock_of_the_blocks` makes, and
/// the entries of its page, which holds them all.
const SMALL_BUFFERS: usize = 3;

#[test]
fn a_page_of_resources_takes_no_lock_of_the_blocks() {
    let device = device(&DeviceOptions::default());
    let made: Vec<_> = (0..SMALL_BUFFERS)
        .map(|_| {
            let buffer = device
                .create_buffer(&buffer_desc(4_096), None)
                .unwrap_or_else(|error| panic!("a small buffer: {error}"));
            DeviceObject::Buffer(buffer)
        })
        .collect();
    let locks = || BLOCK_LOCKS.with(core::cell::Cell::get);
    let before = locks();
    let mut out = Vec::new();
    let next = device.resource_list(Some(ResourceSort::Buffer), None, 0, SMALL_BUFFERS, &mut out);
    assert_eq!(next, None, "one page holds them");
    let listed: Vec<_> = out.iter().map(|entry| entry.object).collect();
    assert_eq!(listed, made, "the page says the three buffers");
    assert_eq!(locks(), before, "a page takes no lock of the blocks");
    // The count is alive: the placement, read apart, takes it once for a block of the device.
    let placement = device
        .placement(made[0])
        .unwrap_or_else(|| panic!("a small buffer lives in a block"));
    assert_eq!(
        locks() - before,
        1,
        "the placement takes the lock of the blocks"
    );
    assert!(
        device
            .resource(DeviceObject::Heap(placement.heap))
            .is_some_and(|heap| heap.block),
        "the heap of a block of the device"
    );
    assert!(
        made.iter()
            .all(|&object| device.placement(object).is_some()),
        "each small buffer lives in a block"
    );
}

/// Fixed (test): the most a slot of the table of buffers keeps beyond the common part, for its
/// uses (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §9, the kept shape).
const BUFFER_SHAPE_BYTES_AT_MOST: usize = 8;
/// Fixed (test): the most a slot of the table of textures keeps beyond the common part, for its
/// shape laid flat beside it.
const TEXTURE_SHAPE_BYTES_AT_MOST: usize = 24;

#[test]
fn the_kept_shape_costs_what_its_line_says() {
    use core::mem::size_of;

    use crate::retire::{BufferInfo, ResourceInfo, TextureInfo};

    // What the vector of the information of each table holds per slot.
    let common = size_of::<Option<ResourceInfo>>();
    let buffer = size_of::<Option<BufferInfo>>();
    let texture = size_of::<Option<TextureInfo>>();
    assert!(
        buffer.saturating_sub(common) <= BUFFER_SHAPE_BYTES_AT_MOST,
        "a slot of a buffer weighs {buffer} bytes, the common part {common}"
    );
    assert!(
        texture.saturating_sub(common) <= TEXTURE_SHAPE_BYTES_AT_MOST,
        "a slot of a texture weighs {texture} bytes, the common part {common}"
    );
}

/// Fixed (test): the names `the_time_of_reading_a_name` reads in one run.
const NAME_READS: usize = 1_000_000;
/// Fixed (test): the runs of `the_time_of_reading_a_name` whose median it says.
const NAME_READ_RUNS: usize = 20;
/// Fixed (test): the names `the_time_of_reading_a_name` reads in turn, and the slots left to the
/// thread that makes and destroys beside it.
const NAME_READ_SLOTS: u32 = 1_024;

/// The time of reading a name in the image (`ObjectSlots::live`): a million reads, the median of
/// twenty runs, alone and with a thread that makes and destroys in a loop on other slots of the
/// same table. Said on the error output, for the report of the lot: before and after a change of
/// the table, the two medians agree within the noise of DEC-103. Measured without debug assertions,
/// by hand: `cargo test --profile bridge-alloc -p t3dd_gpu --lib -- --ignored
/// the_time_of_reading_a_name --nocapture`.
#[test]
#[ignore = "a measure, run by hand without debug assertions"]
fn the_time_of_reading_a_name() {
    use std::time::{Duration, Instant};

    let slots: ObjectSlots<u32> = ObjectSlots::new("tests", "none", 2 * NAME_READ_SLOTS)
        .unwrap_or_else(|error| panic!("a table: {error}"));
    let names: Vec<RawHandle> = (0..NAME_READ_SLOTS)
        .map(|rank| {
            let index = slots
                .take()
                .unwrap_or_else(|error| panic!("a slot: {error}"));
            slots.publish(index, NativeSlot::new(rank, 1, 0), rank)
        })
        .collect();
    let run = || {
        let mut times: Vec<Duration> = (0..NAME_READ_RUNS)
            .map(|_| {
                let began = Instant::now();
                for read in 0..NAME_READS {
                    let name = names[read % names.len()];
                    let _ =
                        core::hint::black_box(slots.live(core::hint::black_box(name), "buffer"));
                }
                began.elapsed()
            })
            .collect();
        times.sort_unstable();
        let quartile = |part: usize| times[(NAME_READ_RUNS - 1) * part / 4];
        (quartile(2), quartile(3).saturating_sub(quartile(1)))
    };
    let (alone, alone_range) = run();
    let stop = AtomicBool::new(false);
    let (churned, churned_range) = std::thread::scope(|scope| {
        // The churn stops as the guard falls, whatever way the test ends.
        let churning = t3dd_base::test_support::Lift::releasing(&stop);
        scope.spawn(|| {
            while !stop.load(Ordering::Relaxed) {
                let Ok(index) = slots.take() else {
                    continue;
                };
                let name = slots.publish(index, NativeSlot::new(index, 1, 0), index);
                let _ = slots.mark(name, "buffer");
                let _ = slots.release(name);
            }
        });
        let times = run();
        drop(churning);
        times
    });
    eprintln!(
        "a million names read: {alone:?} alone (range {alone_range:?}), {churned:?} beside a \
         thread that makes and destroys (range {churned_range:?})"
    );
}

/// Fixed (test): the cases of the resource table `the_tables_of_names_take_nothing_at_the_opening`
/// asks.
const MILLION_SLOTS: u32 = 1_048_576;
/// Fixed (test): the buffers `the_tables_of_names_take_nothing_at_the_opening` makes one by one.
const BUFFERS_MADE: u32 = 1_025;
/// Fixed (test): the buffers each of its four threads makes.
const BUFFERS_PER_THREAD: u32 = 64;

#[test]
fn the_tables_of_names_take_nothing_at_the_opening() {
    let mut options = DeviceOptions::default();
    options.objects.table.resource_slots = Some(MILLION_SLOTS);
    options.objects.objects.max_buffers = Some(2_048);
    let device = device(&options);
    let objects = &device.objects;
    let fresh = |what: &str| -> u32 {
        match what {
            "buffers" => objects.buffers.fresh_taken(),
            "textures" => objects.textures.fresh_taken(),
            "heaps" => objects.heaps.fresh_taken(),
            "views" => objects.views.fresh_taken(),
            _ => objects.samplers.fresh_taken(),
        }
    };
    // Two cases per region of the upload ring, taken from the table of views alone.
    let ring_cases = t3dd_base::saturated_u32_of(device.upload_ring().region_count()) * 2;
    for table in ["buffers", "textures", "heaps", "views", "samplers"] {
        let taken = if table == "views" { ring_cases } else { 0 };
        assert_eq!(fresh(table), taken, "the table of {table} at the opening");
    }
    // The reference made the buffer of the upload ring at the opening, and nothing else: no
    // slot of its table follows its capacity.
    let opened = reference(&device).fresh_taken();
    assert_eq!(opened, 1, "the native objects at the opening");
    let made: Vec<BufferId> = (0..BUFFERS_MADE)
        .map(|_| {
            device
                .create_buffer(&buffer_desc(256), None)
                .unwrap_or_else(|error| panic!("a buffer: {error}"))
        })
        .collect();
    assert_eq!(fresh("buffers"), BUFFERS_MADE);
    // A buffer destroyed and given back, then a creation: its rank is taken again.
    let given = made[BUFFERS_MADE as usize / 2];
    device
        .destroy(DeviceObject::Buffer(given))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    assert_eq!(device.serve_objects().released, 1);
    let again = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    assert_eq!(
        again.raw().index(),
        given.raw().index(),
        "the rank given back"
    );
    assert_eq!(fresh("buffers"), BUFFERS_MADE, "no fresh rank taken");
    // Four threads that make together: every rank distinct.
    let mut together: Vec<u32> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    (0..BUFFERS_PER_THREAD)
                        .map(|_| {
                            device
                                .create_buffer(&buffer_desc(256), None)
                                .unwrap_or_else(|error| panic!("a buffer: {error}"))
                                .raw()
                                .index()
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|thread| thread.join().unwrap_or_else(|_| panic!("a thread")))
            .collect()
    });
    together.sort_unstable();
    together.dedup();
    assert_eq!(together.len(), 4 * BUFFERS_PER_THREAD as usize);
    // Beyond the capacity: `gpu.table_full`, naming its setting.
    let refused = loop {
        if let Err(error) = device.create_buffer(&buffer_desc(256), None) {
            break error;
        }
    };
    assert!(
        matches!(
            refused,
            GpuError::TableFull {
                setting: crate::GpuHandleSettings::MAX_BUFFERS_NAME,
                ..
            }
        ),
        "{refused:?}"
    );
}

#[test]
fn a_name_of_an_untaken_rank_is_stale() {
    let device = device(&DeviceOptions::default());
    for generation in [1, 2] {
        let forged = RawHandle::new(7, NonZeroU32::new(generation).unwrap_or(NonZeroU32::MIN));
        assert_eq!(
            device.objects.buffers.live(forged, "buffer"),
            Err(GpuError::StaleHandle { object: "buffer" }),
            "a name of generation {generation} of a rank never taken"
        );
    }
}

#[test]
fn an_exhausted_slot_is_never_taken_again() {
    let mut options = DeviceOptions::default();
    options.objects.objects.max_buffers = Some(*GpuHandleSettings::MAX_BUFFERS_RANGE.start());
    let device = device(&options);
    let buffers = &device.objects.buffers;
    let make = || {
        device
            .create_buffer(&buffer_desc(256), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    };
    let gone = |buffer: BufferId| {
        device
            .destroy(DeviceObject::Buffer(buffer))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
        assert_eq!(device.serve_objects().released, 1);
    };
    let first = make();
    let index = first.raw().index();
    gone(first);
    // The slot pushed to the generation before its end, free; the last rank given back is the
    // next taken.
    buffers.words[widen(index)].store(
        super::word_of(u32::MAX - 1, super::FREE, 0),
        Ordering::Relaxed,
    );
    let before_end = make();
    assert_eq!(before_end.raw().index(), index);
    assert_eq!(before_end.raw().generation().get(), u32::MAX - 1);
    gone(before_end);
    let at_end = make();
    assert_eq!(at_end.raw().index(), index, "taken again once, at the end");
    assert_eq!(at_end.raw().generation(), NonZeroU32::MAX);
    gone(at_end);
    assert_eq!(device.exhausted_slots(), 1, "retire.exhausted_slots");
    let next = make();
    assert_ne!(next.raw().index(), index, "never taken again");
    assert_eq!(
        buffers.held_count(),
        1,
        "an exhausted slot is neither held nor free"
    );
    for generation in [NonZeroU32::MIN, NonZeroU32::MAX] {
        assert_eq!(
            buffers.live(RawHandle::new(index, generation), "buffer"),
            Err(GpuError::StaleHandle { object: "buffer" })
        );
    }
}

/// A hold of the epoch `epoch` for `held_ms`, by `open` batches of which `background` are
/// background ones.
fn epoch_hold(epoch: u64, held_ms: u64, open: u64, background: u64) -> crate::EpochHold {
    crate::EpochHold {
        epoch,
        held: NanoDuration(held_ms * t3dd_base::NS_PER_MS),
        open_batches: open,
        open_background: background,
    }
}

/// `an_epoch_held_past_its_delay_is_said_once`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
/// §14, lot `metal-L1`): the reference set to say the epoch 7 held by one batch of an image,
/// `gpu.epoch.stall_ms` at 10. Held 5 ms: nothing said, a deadline of service set. Held 12 ms: said
/// once, of the delay of an image, `epochs.stalls` at 1; three service points more, a note without
/// a hold, the epoch 7 again: nothing more. The epoch 8 held past it: said, `epochs.stalls` at 2.
/// Only background batches open: the delay `gpu.epoch.background_stall_ms`. Faults seen failing:
/// the note thrown away, nothing said; the epoch said set back on an empty note, the epoch 7 said
/// twice.
#[test]
fn an_epoch_held_past_its_delay_is_said_once() {
    let mut options = DeviceOptions::default();
    options.watch.epoch.stall_ms = 10;
    let device = device(&options);
    let hold = |held: Option<crate::EpochHold>| {
        reference(&device).hold_epochs(held);
        device.serve_objects().epoch_stalled
    };
    let stalls = || device.epoch_reading()[3];
    assert_eq!(hold(Some(epoch_hold(7, 5, 1, 0))), None);
    assert!(device.watch.service_due_set(), "a deadline of service set");
    assert_eq!(stalls(), 0);
    let said = hold(Some(epoch_hold(7, 12, 1, 0)));
    assert_eq!(said.map(|said| said.epoch), Some(7));
    assert_eq!(stalls(), 1);
    assert_eq!(device.epoch_reading()[1], 1, "epochs.open_batches");
    for _ in 0..3 {
        assert_eq!(hold(Some(epoch_hold(7, 12, 1, 0))), None);
    }
    assert_eq!(hold(None), None);
    assert_eq!(
        device.epoch_reading()[0],
        0,
        "epochs.held_ms with no hold read"
    );
    assert_eq!(hold(Some(epoch_hold(7, 12, 1, 0))), None);
    assert_eq!(stalls(), 1);
    assert_eq!(
        hold(Some(epoch_hold(8, 12, 1, 0))).map(|said| said.epoch),
        Some(8)
    );
    assert_eq!(stalls(), 2);
    // Only background batches: a minute by default.
    assert_eq!(hold(Some(epoch_hold(9, 12, 1, 1))), None);
    assert_eq!(
        hold(Some(epoch_hold(9, 60_001, 1, 1))).map(|said| said.epoch),
        Some(9)
    );
    assert_eq!(stalls(), 3);
}
