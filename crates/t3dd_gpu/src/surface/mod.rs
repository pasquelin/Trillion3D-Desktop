//! The surfaces of presentation, the part of the graphics card (§3.20): a surface owns its
//! target (a window, the images of a runtime, or nothing), keeps its realization's surface
//! before it so that the native surface drops first, and holds neither its device nor a
//! reference to it: it outlives its device, and its caller lends the device to the calls that
//! reach it (`acquire`, `present`, `configure`, `recreate`). An image let go without a present
//! is marked in a word of its case and given back to the realization, held, at the start of
//! the next turn.

pub(crate) mod present;
pub(crate) mod table;
pub(crate) mod times;

use core::marker::PhantomData;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::rc::Rc;
use std::sync::Arc;

use t3dd_base::{ErrorCode, HasErrorCode, NanoDuration};

use crate::model::error::GpuError;

use crate::backend::submit::BatchList;
use crate::backend::surface::{
    ChainImage, FinalPath, HdrMetadata, PresentMode, PresentModes, SurfaceBackend, SurfaceDesc,
    SurfaceFormat, SurfaceMaking, SurfaceTarget,
};
use crate::device::GpuDevice;
use crate::retire::widen;
use crate::settings::surface::FinalCopyChoice;
#[cfg(any(test, feature = "conformance"))]
use crate::surface::table::SurfaceSnapshot;
use crate::surface::table::{AcquireBound, RecordId, RecordShape, SurfaceTable};
use crate::tape::format::EXTENT_AXES;
use crate::watch::wait_refused_thread;

pub use times::{DisplayLinkControl, PresentTicket};

/// The marks of the images of a surface let go without a present: one word per case, the
/// generation of the chain of the image plus one (0, none), and their count. Made once per
/// surface; its address is the identity of the surface its images carry.
#[derive(Debug)]
pub(crate) struct SurfaceMarks {
    words: Box<[AtomicU64]>,
    count: AtomicU32,
}

impl SurfaceMarks {
    /// The marks of `cases` cases, none marked.
    fn new(cases: u32) -> Self {
        Self {
            words: (0..cases).map(|_| AtomicU64::new(0)).collect(),
            count: AtomicU32::new(0),
        }
    }

    /// Marks `image` let go: two atomic operations, from any thread, no allocation. The most
    /// recent chain wins its case: an image of a former chain let go after one of the chain in
    /// service never hides it (the former image leaves with its chain anyway).
    fn mark(&self, image: ChainImage) {
        if let Some(word) = self.words.get(widen(image.case)) {
            word.fetch_max(u64::from(image.generation) + 1, Ordering::SeqCst);
            self.count.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Gives each image marked to `backend`, held: one load when none is. The count set back
    /// to zero before the words are taken, so that a mark made meanwhile raises it again and is
    /// seen at the next turn.
    fn give_back(&self, backend: &mut dyn SurfaceBackend) {
        if self.count.load(Ordering::SeqCst) == 0 {
            return;
        }
        self.count.store(0, Ordering::SeqCst);
        for (case, word) in self.words.iter().enumerate() {
            let marked = word.swap(0, Ordering::SeqCst);
            if marked != 0 {
                backend.abandon(ChainImage {
                    case: t3dd_base::saturated_u32(case),
                    generation: t3dd_base::saturated_u32_of(marked - 1),
                });
            }
        }
    }
}

/// An image acquired: its case and the generation of its chain, and the marks of its surface.
/// Neither `Copy` nor `Clone`; dropped without a present, it is held by its surface and given
/// back at the next turn.
#[derive(Debug)]
pub struct SurfaceImage {
    image: ChainImage,
    marks: Arc<SurfaceMarks>,
    armed: bool,
}

impl SurfaceImage {
    /// Its case in the chain of its surface: for the conformance suite.
    #[cfg(any(test, feature = "conformance"))]
    pub(crate) fn case(&self) -> u32 {
        self.image.case
    }

    /// Whether it is of the surface whose marks are `marks`.
    fn is_of(&self, marks: &Arc<SurfaceMarks>) -> bool {
        Arc::ptr_eq(&self.marks, marks)
    }

    /// Its image, the mark it would leave at its drop taken off: it passes to the realization.
    fn disarm(mut self) -> ChainImage {
        self.armed = false;
        self.image
    }
}

impl Drop for SurfaceImage {
    fn drop(&mut self) {
        if self.armed {
            self.marks.mark(self.image);
        }
    }
}

/// A proof, for its caller, that it is on the main thread: made by `new` there, never sent to
/// another thread. The realization checks again at each call.
#[derive(Clone, Copy, Debug)]
pub struct MainThreadToken {
    _not_sent: PhantomData<Rc<()>>,
}

impl MainThreadToken {
    /// `Some` on the main thread, as the realization of `device` says (always `Some` where the
    /// API asks no main thread).
    pub fn new(device: &GpuDevice) -> Option<Self> {
        device.backend_ref().on_main_thread().then_some(Self {
            _not_sent: PhantomData,
        })
    }
}

/// A surface of presentation. Its fields drop in their order: the realization's surface, then
/// the target it was made on, and its record last, so that `gpu.surface.max` never counts a
/// native surface more than it holds.
///
/// # A surface moves between threads, never shared
///
/// ```compile_fail,E0277
/// fn shared<T: Sync>() {}
/// shared::<t3dd_gpu::GpuSurface>();
/// ```
pub struct GpuSurface {
    backend: Box<dyn SurfaceBackend>,
    target: SurfaceTarget,
    marks: Arc<SurfaceMarks>,
    /// The mark of its device: a device lent is compared with it.
    device: u32,
    path: FinalPath,
    /// Its description now, its size that of its chain.
    desc: SurfaceDesc,
    /// The list of one place its present submits.
    list: BatchList,
    /// The bound of acquisition its record holds, written again only when it changes.
    acquire_bound: AcquireBound,
    /// Whether its realization takes the delay of `acquire`: read once, at its creation, fixed
    /// for its life.
    takes_timeout: bool,
    /// The images in service its realization gave right after its making, noted once: a
    /// configuration never asks more.
    creation_images: u32,
    /// Its record in the table of the surfaces, given back as the last field drops.
    held: HeldRecord,
}

/// The record of a surface in the table of its device: given back when it drops, after every
/// field of the surface declared before it, its native surface first.
struct HeldRecord {
    table: Arc<SurfaceTable>,
    record: RecordId,
}

impl Drop for HeldRecord {
    fn drop(&mut self) {
        self.table.give_back(self.record);
    }
}

impl core::fmt::Debug for GpuSurface {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GpuSurface")
            .field("target", &self.target)
            .field("record", &self.held.record)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

/// Fixed (structure): the paths a resolution tries at most, one of each.
const PATHS: usize = FinalPath::ALL.len();

/// The paths `gpu.surface.final_copy` tries, in their order: the one it names; under `auto`,
/// `wants`, then `copy`, then `compose`, each once.
fn paths_tried(choice: FinalCopyChoice, wants: FinalPath) -> [Option<FinalPath>; PATHS] {
    let first = match choice {
        FinalCopyChoice::Compose => FinalPath::Compose,
        FinalCopyChoice::Copy => FinalPath::Copy,
        FinalCopyChoice::Direct => FinalPath::Direct,
        FinalCopyChoice::Auto => wants,
    };
    let mut paths = [Some(first), None, None];
    if choice == FinalCopyChoice::Auto {
        let next = [FinalPath::Copy, FinalPath::Compose]
            .into_iter()
            .filter(|next| *next != wants);
        for (place, next) in paths.iter_mut().skip(1).zip(next) {
            *place = Some(next);
        }
    }
    paths
}

/// Whether `error`, the refusal of a path under `auto`, lets the next path be tried.
fn tries_next(error: &GpuError) -> bool {
    matches!(
        error,
        GpuError::PathBlocked { .. } | GpuError::SurfaceCopyUnsupported { .. }
    )
}

/// Resolves the path of `choice` for `wants` by `attempt`, each path tried once: the setting
/// not `auto`, its path or its refusal; under `auto`, the first path the surface takes; none
/// left, the refusal of `copy`, which names the paths tried and the refusal of each.
fn resolve_path<T>(
    choice: FinalCopyChoice,
    wants: FinalPath,
    mut attempt: impl FnMut(FinalPath) -> Result<T, GpuError>,
) -> Result<(T, FinalPath), GpuError> {
    let auto = choice == FinalCopyChoice::Auto;
    let paths = paths_tried(choice, wants);
    let mut refusals: [Option<(FinalPath, GpuError)>; PATHS] = [None; PATHS];
    for (path, refusal) in paths.into_iter().flatten().zip(&mut refusals) {
        match attempt(path) {
            Ok(made) => return Ok((made, path)),
            Err(error) if auto && tries_next(&error) => *refusal = Some((path, error)),
            Err(error) => return Err(error),
        }
    }
    let refused = |wanted: FinalPath| -> Option<ErrorCode> {
        refusals
            .iter()
            .flatten()
            .find(|(path, _)| *path == wanted)
            .map(|(_, error)| error.code())
    };
    // The refusal of `copy`: by its own code, naming the paths tried; any other refusal of
    // `copy` (a number of images or a mode not carried) given as it is.
    let reason = match refusals
        .iter()
        .flatten()
        .find(|(path, _)| *path == FinalPath::Copy)
    {
        Some((_, GpuError::SurfaceCopyUnsupported { reason, .. })) => *reason,
        Some((_, other)) => return Err(*other),
        None => "not tried",
    };
    Err(GpuError::SurfaceCopyUnsupported {
        reason,
        direct: refused(FinalPath::Direct),
        compose: refused(FinalPath::Compose),
    })
}

/// The shape the record of a surface says: `desc`, on `target`, as `backend` made it, on `path`.
fn record_shape(
    desc: &SurfaceDesc,
    target: &SurfaceTarget,
    backend: &dyn SurfaceBackend,
    path: FinalPath,
) -> RecordShape {
    RecordShape {
        desc: *desc,
        target: target.sort(),
        window: backend.window_kind(),
        extent: backend.extent(),
        path,
        cases: backend.case_bound(),
        images: backend.images(),
        modes: PresentModes::of(backend.present_modes()),
        mode: backend.present_mode(),
    }
}

impl GpuDevice {
    /// Makes a surface of presentation on `target`, which the surface owns, as `desc` says: off
    /// the image. Its path is resolved by `gpu.surface.final_copy` (§3.20): the one it names;
    /// under `auto`, `desc.wants`, then `copy`, then `compose`.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` naming `gpu.surface.max` when every record of the table is taken;
    /// `gpu.surface.copy_unsupported` when no path is left, naming the paths tried; what the
    /// realization refused (`gpu.invalid_description`, `gpu.path_blocked`, …; under a native
    /// backend, `gpu.pool_exhausted` naming `present_reserves`: the reserves of presentation of
    /// the main queue at their bound, nothing made). Nothing made.
    ///
    /// # The surface owns its window
    ///
    /// `surface_owns_its_window`: the window given is the surface's, kept until it drops. This
    /// compiles:
    ///
    /// ```
    /// fn made(
    ///     device: &t3dd_gpu::GpuDevice,
    ///     window: Box<dyn t3dd_gpu::SurfaceWindow>,
    ///     desc: &t3dd_gpu::SurfaceDesc,
    /// ) {
    ///     let surface = device.create_surface(t3dd_gpu::SurfaceTarget::Window(window), desc);
    ///     drop(surface);
    /// }
    /// ```
    ///
    /// and its twin, which differs only by the window dropped before the surface, does not:
    ///
    /// ```compile_fail,E0382
    /// fn made(
    ///     device: &t3dd_gpu::GpuDevice,
    ///     window: Box<dyn t3dd_gpu::SurfaceWindow>,
    ///     desc: &t3dd_gpu::SurfaceDesc,
    /// ) {
    ///     let surface = device.create_surface(t3dd_gpu::SurfaceTarget::Window(window), desc);
    ///     drop(window);
    ///     drop(surface);
    /// }
    /// ```
    pub fn create_surface(
        &self,
        target: SurfaceTarget,
        desc: &SurfaceDesc,
    ) -> Result<GpuSurface, GpuError> {
        let table = &self.surfaces;
        let rank = table.reserve()?;
        let making = SurfaceMaking {
            history_images: table.history_images(),
            clock: self.clock,
            presented: table.presented_times(),
            present_reserves: table.present_reserves(),
        };
        let made = resolve_path(table.final_copy(), desc.wants, |path| {
            self.backend_ref()
                .create_surface(&target, desc, path, making)
        });
        let (backend, path) = match made {
            Ok(made) => made,
            Err(error) => {
                table.unreserve(rank);
                return Err(error);
            }
        };
        let shape = record_shape(desc, &target, backend.as_ref(), path);
        let record = table.fill(rank, &shape);
        let takes_timeout = backend.takes_acquire_timeout();
        Ok(GpuSurface {
            backend,
            target,
            marks: Arc::new(SurfaceMarks::new(shape.cases)),
            device: self.mark(),
            path,
            desc: SurfaceDesc {
                extent: shape.extent,
                ..*desc
            },
            list: BatchList::with_places(1, 0),
            acquire_bound: AcquireBound::NotYet,
            takes_timeout,
            creation_images: shape.images,
            held: HeldRecord {
                table: Arc::clone(table),
                record,
            },
        })
    }
}

impl GpuSurface {
    /// `gpu.wrong_device` when `device` is not the one that made the surface: compared before
    /// any call of the realization.
    fn check_device(&self, device: &GpuDevice) -> Result<(), GpuError> {
        if device.mark() == self.device {
            Ok(())
        } else {
            Err(GpuError::WrongDevice { object: "surface" })
        }
    }

    /// Gives the images let go back to the realization: what starts a turn.
    fn take_marks(&mut self) {
        self.marks.give_back(self.backend.as_mut());
    }

    /// Writes its shape into its record again, after a change.
    fn write_shape(&self) {
        let shape = record_shape(&self.desc, &self.target, self.backend.as_ref(), self.path);
        self.held.table.write_shape(self.held.record, &shape);
    }

    /// The formats and colour spaces it announces.
    pub fn formats(&self) -> &[SurfaceFormat] {
        self.backend.formats()
    }

    /// The modes it announces.
    pub fn present_modes(&self) -> &[PresentMode] {
        self.backend.present_modes()
    }

    /// Asks the system again what it carries, its formats with their colour spaces and its
    /// modes, which `formats` and `present_modes` say from then on; its record says the modes
    /// read. Off the image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (h)); the format and the mode it
    /// was configured with do not change: a caller that finds them no longer announced
    /// configures it again.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device` before any call of the realization; what the realization refused,
    /// the lists before kept.
    pub fn reread_capabilities(&mut self, device: &GpuDevice) -> Result<(), GpuError> {
        self.check_device(device)?;
        self.backend.reread_capabilities(&self.target)?;
        self.write_shape();
        Ok(())
    }

    /// Its size, in pixels.
    pub fn extent(&self) -> [u32; EXTENT_AXES] {
        self.backend.extent()
    }

    /// The format and the colour space it was made or last configured with.
    pub fn format(&self) -> SurfaceFormat {
        SurfaceFormat {
            format: self.desc.format,
            color_space: self.desc.color_space,
        }
    }

    /// The mode in service, as its realization says it.
    pub fn present_mode(&self) -> PresentMode {
        self.backend.present_mode()
    }

    /// The path it took.
    pub fn path(&self) -> FinalPath {
        self.path
    }

    /// The bound of the cases of its images, fixed for its life: for the conformance suite and
    /// the tests.
    #[cfg(any(test, feature = "conformance"))]
    pub(crate) fn case_bound(&self) -> u32 {
        self.backend.case_bound()
    }

    /// Its record as it reads now, what `gpu.surface.list` says of it: for the conformance suite
    /// and the tests.
    #[cfg(any(test, feature = "conformance"))]
    pub(crate) fn snapshot(&self) -> Option<SurfaceSnapshot> {
        self.held.table.read(self.held.record.rank)
    }

    /// Acquires an image, an image held first; `None` when none is free within `timeout`,
    /// counted. Under Metal, `timeout` is ignored: the layer of the API bounds the wait, which
    /// `gpu.surface.list` says.
    ///
    /// # Errors
    ///
    /// Before any call of the realization, nothing taken: `gpu.wait_in_frame` on a thread of the
    /// image or the conductor's; `gpu.wrong_device` for another device than its own. What the
    /// realization refused.
    pub fn acquire(
        &mut self,
        device: &GpuDevice,
        timeout: NanoDuration,
    ) -> Result<Option<SurfaceImage>, GpuError> {
        if let Some(thread) = wait_refused_thread() {
            return Err(GpuError::WaitInFrame { thread });
        }
        self.check_device(device)?;
        self.take_marks();
        // Its bound, written at each acquisition asked of the realization, refused or not.
        let bound = if self.takes_timeout {
            AcquireBound::Given(timeout)
        } else {
            AcquireBound::OfTheLayer
        };
        if self.acquire_bound != bound {
            self.held.table.write_acquire(self.held.record, bound);
            self.acquire_bound = bound;
        }
        let acquired = self.backend.acquire(&self.target, timeout)?;
        Ok(acquired.map(|image| SurfaceImage {
            image,
            marks: Arc::clone(&self.marks),
            armed: true,
        }))
    }

    /// Configures it as `desc` says: the path resolved again, the mode set, the name written
    /// into its record with the images and the mode in service its realization says. The
    /// realization takes the metadata of a high dynamic range off at a change of space or range.
    /// `desc.images`: `None`, or the number in service, changes nothing; a number at most the
    /// one of its creation is set under Metal and on the reference, refused under Vulkan and
    /// DXGI.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device` before any call of the realization; `gpu.invalid_description` before
    /// any change by the realization when `desc.extent` is not its size, read from the
    /// realization (the size changes by `resize_layer` then `recreate`), and before any call
    /// of the realization when `desc.images` is more than the images of its creation (to go
    /// past them, make the surface again); what the realization refused. Nothing changed.
    pub fn configure(&mut self, device: &GpuDevice, desc: &SurfaceDesc) -> Result<(), GpuError> {
        self.check_device(device)?;
        if desc
            .images
            .is_some_and(|images| images.get() > self.creation_images)
        {
            return Err(GpuError::MoreImagesThanMade {
                made: self.creation_images,
            });
        }
        if desc.extent != self.backend.extent() {
            return Err(GpuError::InvalidDescription {
                reason: "a configuration keeps the size of the surface; change it by resize_layer, then recreate",
            });
        }
        let Self {
            backend, target, ..
        } = self;
        let ((), path) = resolve_path(self.held.table.final_copy(), desc.wants, |path| {
            backend.configure(target, desc, path)
        })?;
        self.path = path;
        self.desc = *desc;
        // The images and the mode in service, as the realization says them, written with the
        // shape: one write.
        self.write_shape();
        Ok(())
    }

    /// Sets the metadata of a high dynamic range.
    ///
    /// # Errors
    ///
    /// What the realization refused.
    pub fn set_hdr_metadata(&mut self, metadata: &HdrMetadata) -> Result<(), GpuError> {
        self.backend.set_hdr_metadata(&self.target, metadata)
    }

    /// Recreates its chain at `extent` (under Metal, the size `resize_layer` set is read
    /// instead): the images held or lost leave its count with the former chain; the number of
    /// images in service is kept.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device` before any call of the realization; what the realization refused.
    pub fn recreate(
        &mut self,
        device: &GpuDevice,
        extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError> {
        self.check_device(device)?;
        self.take_marks();
        self.backend.recreate(&self.target, extent)?;
        self.desc.extent = self.backend.extent();
        self.write_shape();
        Ok(())
    }

    /// Sets the size of its display layer, on the main thread (Apple); nothing elsewhere.
    ///
    /// # Errors
    ///
    /// `gpu.not_main_thread`; what the realization refused.
    pub fn resize_layer(
        &mut self,
        extent: [u32; EXTENT_AXES],
        _main: MainThreadToken,
    ) -> Result<(), GpuError> {
        self.backend.resize_layer(&self.target, extent)
    }

    /// Waits for the object of latency of its chain (DXGI): `true` signalled, `false` at the
    /// delay.
    ///
    /// # Errors
    ///
    /// `gpu.wait_in_frame` on a thread of the image or the conductor's, before any call of the
    /// realization;
    /// `gpu.path_blocked` where the API has none.
    pub fn wait_frame_latency(&mut self, timeout: NanoDuration) -> Result<bool, GpuError> {
        if let Some(thread) = wait_refused_thread() {
            return Err(GpuError::WaitInFrame { thread });
        }
        self.backend.wait_frame_latency(&self.target, timeout)
    }

    /// Sets its mode, among `present_modes()`, without a recreation.
    ///
    /// # Errors
    ///
    /// `gpu.path_blocked` where the API changes no mode so; `gpu.invalid_description`.
    pub fn set_present_mode(&mut self, mode: PresentMode) -> Result<(), GpuError> {
        self.backend.set_present_mode(&self.target, mode)?;
        // The record says the mode in service, as the realization says it.
        self.held
            .table
            .write_mode(self.held.record, self.backend.present_mode());
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use core::num::NonZeroU32;
    use core::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, mpsc};
    use std::thread;
    use t3dd_base::test_support::Outcome;

    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
    };
    use t3dd_base::{FrameIndex, HasErrorCode, NS_PER_MS, NanoDuration};
    use t3dd_collections::intern;
    use t3dd_tasks::{Band, TaskTraits};

    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::submit::{BatchKind, NativeBatch, SubmitBackend};
    use crate::backend::surface::{
        FinalStep, OutputLastWrite, PresentedKind, SurfaceWindow, TargetTime,
    };
    use crate::commands::read::tests::texture_holding;
    use crate::memory::kinds::{TextureFormat, TextureUsage};
    use crate::model::error::codes;
    use crate::model::handles::TextureId;
    use crate::queue::QueueRole;
    use crate::retire::tests::{SurfaceProbe, device, device_probing_surfaces, reference};
    use crate::settings::metal::PresentedTimes;
    use crate::submit::tests::service_point;
    use crate::watch::tests::scheduler;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;

    /// Fixed (test): the side of the surfaces and outputs of the tests, in pixels.
    pub(crate) const SIDE: u32 = 4;
    /// Fixed (test): a delay of acquisition the reference never waits for.
    pub(crate) const NO_WAIT: NanoDuration = NanoDuration(0);
    /// Fixed (test): the steps of the sequence of a record at one write: odd, then even again.
    const ONE_WRITE: u32 = 2;
    /// Fixed (test): the final step of the presents of the tests, on `copy`, from an output
    /// written as a colour attachment.
    pub(crate) const COPIED: FinalStep<'static> = FinalStep::Copy {
        last_write: OutputLastWrite::COLOR_WRITE,
    };

    /// The description of a surface of the tests: `rgba8_unorm` in sRGB, on `copy`.
    pub(crate) fn desc() -> SurfaceDesc {
        SurfaceDesc::copied(
            intern("test surface").unwrap_or_else(|error| panic!("{error}")),
            [SIDE, SIDE],
            TextureFormat::Rgba8Unorm,
        )
    }

    /// A surface off screen of `device`, of `desc()`.
    pub(crate) fn surface(device: &GpuDevice) -> GpuSurface {
        device
            .create_surface(SurfaceTarget::Offscreen, &desc())
            .unwrap_or_else(|error| panic!("a surface: {error}"))
    }

    /// A surface off screen of `device`, of `desc()` made with `images` images.
    pub(crate) fn surface_of(device: &GpuDevice, images: u32) -> GpuSurface {
        let asked = SurfaceDesc {
            images: NonZeroU32::new(images),
            ..desc()
        };
        device
            .create_surface(SurfaceTarget::Offscreen, &asked)
            .unwrap_or_else(|error| panic!("a surface of {images} images: {error}"))
    }

    /// An output of `device`, of the size of the surfaces, each byte `byte`.
    pub(crate) fn output(device: &GpuDevice, byte: u8) -> TextureId {
        let texels = vec![byte; usize::try_from(SIDE * SIDE * 4).unwrap_or(0)];
        texture_holding(device, [SIDE, SIDE], TextureUsage::COPY_SOURCE, &texels)
    }

    /// An image acquired by `surface` of `device`.
    pub(crate) fn acquired(surface: &mut GpuSurface, device: &GpuDevice) -> SurfaceImage {
        surface
            .acquire(device, NO_WAIT)
            .unwrap_or_else(|error| panic!("an acquisition: {error}"))
            .unwrap_or_else(|| panic!("an image free"))
    }

    /// Presents `image` of `surface` from `output`, at the number `frame`.
    pub(crate) fn presented(
        surface: &mut GpuSurface,
        device: &GpuDevice,
        frame: u64,
        output: TextureId,
        image: SurfaceImage,
    ) -> PresentTicket {
        surface
            .present(device, FrameIndex(frame), output, image, COPIED, None)
            .unwrap_or_else(|error| panic!("a present: {error}"))
    }

    /// A window of the tests: it gives no handle, and notes, as it drops, the calls the
    /// surfaces of its device received.
    struct NotedWindow {
        calls: Arc<AtomicU32>,
        seen: Arc<AtomicU32>,
    }

    impl HasWindowHandle for NotedWindow {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            Err(HandleError::Unavailable)
        }
    }

    impl HasDisplayHandle for NotedWindow {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            Err(HandleError::Unavailable)
        }
    }

    impl SurfaceWindow for NotedWindow {}

    impl Drop for NotedWindow {
        fn drop(&mut self) {
            self.seen
                .store(self.calls.load(Ordering::SeqCst), Ordering::SeqCst);
        }
    }

    #[test]
    fn surface_drops_before_its_window() {
        let (device, calls) =
            device_probing_surfaces(SurfaceProbe::Forward, &DeviceOptions::default());
        let seen = Arc::new(AtomicU32::new(u32::MAX));
        let window = NotedWindow {
            calls: Arc::clone(&calls),
            seen: Arc::clone(&seen),
        };
        let surface = device
            .create_surface(SurfaceTarget::Window(Box::new(window)), &desc())
            .unwrap_or_else(|error| panic!("a surface: {error}"));
        let before = calls.load(Ordering::SeqCst);
        drop(surface);
        // The end of the native surface is its last call: the window saw it.
        assert_eq!(
            seen.load(Ordering::SeqCst),
            before + 1,
            "the native surface drops before the window"
        );
    }

    #[test]
    fn two_surfaces_one_device() {
        let device = device(&DeviceOptions::default());
        let (mut first, mut second) = (surface(&device), surface(&device));
        let (one, two) = (output(&device, 1), output(&device, 2));
        for frame in 0..3 {
            let image = acquired(&mut first, &device);
            presented(&mut first, &device, 2 * frame, one, image);
            let image = acquired(&mut second, &device);
            presented(&mut second, &device, 2 * frame + 1, two, image);
        }
        // Each its record, its output and its last number.
        let records: Vec<_> = device.surfaces.live().collect();
        assert_eq!(records.len(), 2);
        let word = |texture: TextureId| Some(texture.raw());
        let by_rank = |rank: u32| records.iter().find(|record| record.rank == rank);
        let (a, b) = (
            by_rank(first.held.record.rank).unwrap_or_else(|| panic!("the first record")),
            by_rank(second.held.record.rank).unwrap_or_else(|| panic!("the second record")),
        );
        assert_ne!(a.rank, b.rank);
        assert_eq!((a.output, a.frame), (word(one), FrameIndex(4)));
        assert_eq!((b.output, b.frame), (word(two), FrameIndex(5)));
        // Each its cases: both acquire their first image again.
        assert_eq!(acquired(&mut first, &device).image.case, 0);
        assert_eq!(acquired(&mut second, &device).image.case, 0);
    }

    #[test]
    fn surface_moves_between_threads() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let mut surface = surface(&device);
        let image = acquired(&mut surface, &device);
        let target = output(&device, 3);
        let on_other = Arc::clone(&device);
        let presented = thread::spawn(move || {
            let ticket = presented(&mut surface, &on_other, 1, target, image);
            let next = acquired(&mut surface, &on_other);
            (ticket, next.image.generation, surface)
        })
        .join()
        .unwrap_or_else(|_| panic!("the other thread panicked"));
        assert_eq!(presented.0.frame, FrameIndex(1));
        assert_eq!(presented.1, 1);
    }

    #[test]
    fn present_target_time_is_kept_or_said_estimated() {
        let device = device(&DeviceOptions::default());
        let mut surface = surface(&device);
        let target = output(&device, 4);
        let before = device.clock.now();
        let aimed = before.saturating_add(NanoDuration(3_600_000_000_000));
        let image = acquired(&mut surface, &device);
        let ticket = surface
            .present(&device, FrameIndex(7), target, image, COPIED, Some(aimed))
            .unwrap_or_else(|error| panic!("a present: {error}"));
        assert_eq!(ticket.target, TargetTime::Ignored);
        let _ = surface.link_update();
        let time = *surface
            .presented_times()
            .last()
            .unwrap_or_else(|| panic!("a time"));
        assert_eq!(
            (time.frame, time.kind),
            (FrameIndex(7), PresentedKind::Estimated)
        );
        assert!(
            time.at >= before && time.at <= device.clock.now(),
            "the time of the submission, never the time aimed at"
        );
        // Without a time aimed at.
        let image = acquired(&mut surface, &device);
        let ticket = presented(&mut surface, &device, 8, target, image);
        assert_eq!(ticket.target, TargetTime::NotGiven);
        let _ = surface.link_update();
        let time = surface.presented_times().last().copied();
        assert_eq!(
            time.map(|time| (time.frame, time.kind)),
            Some((FrameIndex(8), PresentedKind::Estimated))
        );
    }

    #[test]
    fn surface_outlives_its_device_without_waiting() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let gone = Arc::downgrade(&device);
        let mut surface = surface(&device);
        let image = acquired(&mut surface, &device);
        presented(&mut surface, &device, 1, output(&device, 5), image);
        let held = acquired(&mut surface, &device);
        let started = std::time::Instant::now();
        drop(device);
        assert!(
            gone.upgrade().is_none(),
            "the device drops while the surface lives"
        );
        // The surface still reads, and drops without a wait, its image held with it.
        assert_eq!(surface.presented_times().len(), 1);
        drop(held);
        drop(surface);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn unpresented_image_is_held_and_reused() {
        let device = device(&DeviceOptions::default());
        let mut surface = surface(&device);
        let target = output(&device, 6);
        // Let go without a present: the next acquisition gives the same case.
        let image = acquired(&mut surface, &device);
        let case = image.image.case;
        drop(image);
        let image = acquired(&mut surface, &device);
        assert_eq!(image.image.case, case);
        // A present refused under a held token: held again, the same case next.
        let main = device.queues().native(QueueRole::Main);
        reference(&device).hold_token(main, true);
        let refused = surface.present(&device, FrameIndex(1), target, image, COPIED, None);
        assert_eq!(
            refused.map_err(|error| error.code()),
            Err(codes::QUEUE_BUSY)
        );
        reference(&device).hold_token(main, false);
        let image = acquired(&mut surface, &device);
        assert_eq!(image.image.case, case);
        // The takes never grew: every other case is still free.
        let mut others = Vec::new();
        while let Ok(Some(other)) = surface.acquire(&device, NO_WAIT) {
            others.push(other);
        }
        assert_eq!(others.len() + 1, widen(surface.case_bound()));
    }

    /// A background batch opened on the main queue of `device`, never submitted: it holds a
    /// reserve of the background reservoir of the queue.
    fn background_opened(device: &GpuDevice) -> Result<NativeBatch, GpuError> {
        let main = device.queues().native(QueueRole::Main);
        let mut batch = NativeBatch::empty(BatchKind::Background, main);
        let report =
            reference(device).encode(&[], &device.handles(), 0, crate::HeadCuts::NONE, &mut batch);
        report.refused.map_or(Ok(batch), Err)
    }

    #[test]
    fn surfaces_in_steady_state_never_exhaust_the_background_pool() {
        let mut options = DeviceOptions::default();
        options.surfaces.surface.max = 2;
        let device = device(&options);
        let base = reference(&device).background_reserves();
        assert_eq!(
            options.tapes.background_reserves().map(NonZeroU32::get),
            Ok(base),
            "a device without a surface has the background reservoir of its family alone"
        );
        let main = device.queues().native(QueueRole::Main);
        let target = output(&device, 7);
        // Every reserve of the base held by a background batch opened: the presents take only
        // the reserves their surfaces brought.
        let mut held = BatchList::with_capacity(widen(base));
        for _ in 0..base {
            let batch = background_opened(&device)
                .unwrap_or_else(|error| panic!("a reserve of the base: {error}"));
            assert!(held.push(batch).is_ok());
        }
        assert_eq!(
            background_opened(&device)
                .map(drop)
                .map_err(|error| error.code()),
            Err(codes::POOL_EXHAUSTED),
            "the base is full"
        );
        let mut surfaces = [surface(&device), surface(&device)];
        let brought = reference(&device).background_reserves();
        let in_flight = options.objects.flight.images_in_flight_capacity;
        assert_eq!(brought, base + 2 * in_flight);
        // The card holds the main queue: each value is reached two images later.
        reference(&device).hold_queue(main, true);
        let mut values = std::collections::VecDeque::new();
        for frame in 0..1_000_u64 {
            for surface in &mut surfaces {
                let image = acquired(surface, &device);
                let ticket = presented(surface, &device, frame, target, image);
                values.push_back(ticket.point.value);
            }
            while values.len() > widen(2 * (in_flight - 1)) {
                if let Some(value) = values.pop_front() {
                    reference(&device).simulate_progress(main, value);
                }
            }
        }
        assert_eq!(
            reference(&device).background_reserves(),
            brought,
            "no growth"
        );
        assert_eq!(reference(&device).discard(&mut held), Ok(()));
        reference(&device).hold_queue(main, false);
        drop(surfaces);
        service_point(&device);
        assert_eq!(reference(&device).background_reserves(), base);
    }

    #[test]
    fn a_surface_ended_takes_its_reserves_out_once_their_values_are_reached() {
        let mut options = DeviceOptions::default();
        options.surfaces.surface.max = 2;
        let device = device(&options);
        let base = reference(&device).background_reserves();
        let main = device.queues().native(QueueRole::Main);
        let (first, second) = (surface(&device), surface(&device));
        let brought = reference(&device).background_reserves();
        let reserves = options.objects.flight.images_in_flight_capacity;
        // The card holds the main queue: every place held by a submission in flight.
        reference(&device).hold_queue(main, true);
        let mut last = 0;
        for _ in 0..brought {
            let batch =
                background_opened(&device).unwrap_or_else(|error| panic!("a reserve: {error}"));
            let mut list = BatchList::with_capacity(1);
            assert!(list.push(batch).is_ok());
            last = reference(&device)
                .submit(main, &mut list, &[])
                .unwrap_or_else(|error| panic!("a submission: {error}"));
        }
        // Its reserves still hold their places: none is taken out before its value.
        drop(first);
        service_point(&device);
        assert_eq!(reference(&device).background_reserves(), brought);
        // Their values reached: taken out at the service point.
        reference(&device).simulate_progress(main, last);
        service_point(&device);
        assert_eq!(reference(&device).background_reserves(), brought - reserves);
        reference(&device).hold_queue(main, false);
        drop(second);
        assert_eq!(reference(&device).background_reserves(), base);
    }

    #[test]
    fn surface_images_and_mode_are_kept_or_refused_by_name() {
        let mut options = DeviceOptions::default();
        options.surfaces.surface.max = 1;
        let device = device(&options);
        // Out of the bounds of the reference.
        let nine = SurfaceDesc {
            images: NonZeroU32::new(9),
            ..desc()
        };
        let refused = device.create_surface(SurfaceTarget::Offscreen, &nine);
        assert_eq!(
            refused.map(drop).map_err(|error| error.code()),
            Err(codes::INVALID_DESCRIPTION)
        );
        let three = SurfaceDesc {
            images: NonZeroU32::new(3),
            present_mode: Some(PresentMode::Mailbox),
            ..desc()
        };
        let mut surface = device
            .create_surface(SurfaceTarget::Offscreen, &three)
            .unwrap_or_else(|error| panic!("a surface: {error}"));
        assert_eq!(surface.case_bound(), 3);
        let listed = |surface: &GpuSurface| {
            surface
                .snapshot()
                .map(|record| (record.cases, record.images, record.mode))
        };
        assert_eq!(listed(&surface), Some((3, 3, PresentMode::Mailbox)));
        // Its record written once at the creation, the mode in service among its words: a
        // reader never sees it without its mode.
        let written = device.surfaces.sequence(surface.held.record.rank);
        assert_eq!(written, Some(ONE_WRITE));
        // At a configuration, more than the images of the creation: refused, nothing changed.
        let asking = |images: u32| SurfaceDesc {
            images: NonZeroU32::new(images),
            ..desc()
        };
        assert_eq!(
            surface
                .configure(&device, &asking(4))
                .map_err(|error| error.code()),
            Err(codes::INVALID_DESCRIPTION)
        );
        assert_eq!(listed(&surface), Some((3, 3, PresentMode::Mailbox)));
        assert_eq!(device.surfaces.sequence(surface.held.record.rank), written);
        // Fewer: set, and read by `gpu.surface.list`.
        assert_eq!(surface.configure(&device, &asking(2)), Ok(()));
        assert_eq!(listed(&surface), Some((3, 2, PresentMode::Mailbox)));
        // Made without a mode, in the record the first surface gave back (one record): the
        // record says the mode the realization chose, never the one it held before.
        drop(surface);
        let chosen = surface_of(&device, 2);
        assert_eq!(listed(&chosen), Some((2, 2, PresentMode::Fifo)));
        // A realization that carries neither refuses each by its name.
        let (without, _calls) =
            device_probing_surfaces(SurfaceProbe::WithoutChoices, &DeviceOptions::default());
        for (asked, name) in [
            (
                SurfaceDesc {
                    images: NonZeroU32::new(2),
                    ..desc()
                },
                "surface_images",
            ),
            (
                SurfaceDesc {
                    present_mode: Some(PresentMode::Fifo),
                    ..desc()
                },
                "present_mode_at_creation",
            ),
        ] {
            let refused = without.create_surface(SurfaceTarget::Offscreen, &asked);
            assert!(
                matches!(refused, Err(GpuError::PathBlocked { capability, .. }) if capability == name),
                "{name}"
            );
        }
    }

    #[test]
    fn configure_keeps_the_chain_unless_it_remakes_it() {
        let device = device(&DeviceOptions::default());
        let made = SurfaceDesc {
            images: NonZeroU32::new(3),
            ..desc()
        };
        let mut surface = surface_of(&device, 3);
        let target = output(&device, 10);
        // An image acquired then let go: held.
        let held = acquired(&mut surface, &device);
        let kept = held.image;
        drop(held);
        // The same description, then fewer images: the chain kept, the held image given back.
        let fewer = SurfaceDesc {
            images: NonZeroU32::new(2),
            ..made
        };
        for asked in [made, fewer] {
            assert_eq!(surface.configure(&device, &asked), Ok(()));
            let again = acquired(&mut surface, &device);
            assert_eq!(again.image, kept, "{asked:?}");
            drop(again);
        }
        // Another format, then another mode, each with an image acquired and kept: the chain
        // remade, the kept image refused, the next one of the next generation.
        let other_format = SurfaceDesc {
            format: TextureFormat::Bgra8Unorm,
            ..fewer
        };
        let other_mode = SurfaceDesc {
            present_mode: Some(PresentMode::Mailbox),
            ..other_format
        };
        let mut generation = kept.generation;
        for asked in [other_format, other_mode] {
            let image = acquired(&mut surface, &device);
            assert_eq!(surface.configure(&device, &asked), Ok(()));
            let refused = surface.present(&device, FrameIndex(1), target, image, COPIED, None);
            assert_eq!(
                refused.map(drop).map_err(|error| error.code()),
                Err(codes::STALE_HANDLE),
                "{asked:?}"
            );
            generation += 1;
            assert_eq!(acquired(&mut surface, &device).image.generation, generation);
        }
    }

    #[test]
    fn swapchain_always_recreates_and_old_chain_is_released() -> Outcome {
        let scheduler = scheduler()?;
        let (device, _) =
            device_probing_surfaces(SurfaceProbe::FirstPresentLost, &DeviceOptions::default());
        let device = Arc::new(device);
        let mut surface = surface_of(&device, 3);
        let target = output(&device, 8);
        let held = acquired(&mut surface, &device);
        let lost = acquired(&mut surface, &device);
        let taken = acquired(&mut surface, &device);
        // An image lost: the native call of its present fails.
        let failed = surface.present(&device, FrameIndex(1), target, lost, COPIED, None);
        assert_eq!(
            failed.map(drop).map_err(|error| error.code()),
            Err(codes::NATIVE_REFUSED)
        );
        // An image held: let go, its wait never submitted.
        drop(held);
        // Recreated at the same size, on a frame worker, where any wait of the layer is
        // refused: nothing waits there.
        let (sender, receiver) = mpsc::channel();
        let on_worker = Arc::clone(&device);
        scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_ctx| {
                let mut surface = surface;
                let recreated = surface.recreate(&on_worker, [SIDE, SIDE]);
                let _ = sender.send((recreated.map_err(|error| error.code()), surface));
            }),
        )?;
        let (recreated, mut surface) = receiver.recv_timeout(TEST_WAIT_LIMIT)?;
        assert_eq!(recreated, Ok(()), "a recreation on a frame worker");
        assert_eq!(surface.extent(), [SIDE, SIDE]);
        // The image of the former chain still taken is retired: refused, never presented.
        let refused = surface.present(&device, FrameIndex(2), target, taken, COPIED, None);
        assert_eq!(
            refused.map(drop).map_err(|error| error.code()),
            Err(codes::STALE_HANDLE)
        );
        // The held and the lost left the count: every case of the new chain is free.
        let mut images = Vec::new();
        while let Ok(Some(image)) = surface.acquire(&device, NO_WAIT) {
            images.push(image);
        }
        assert_eq!(images.len(), widen(surface.case_bound()));
        assert!(images.iter().all(|image| image.image.generation == 2));
        // The new chain presents, at the number of its ticket.
        let image = images.pop().ok_or("an image of the new chain")?;
        let ticket = presented(&mut surface, &device, 3, target, image);
        assert_eq!(ticket.frame, FrameIndex(3));
        let _ = surface.link_update();
        let time = surface.presented_times().last().map(|time| time.frame);
        assert_eq!(time, Some(FrameIndex(3)));
        drop((images, surface));
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn the_record_says_the_bound_of_acquisition() {
        let bound = |made: &GpuSurface| made.snapshot().map(|record| record.acquire_bound);
        let device = device(&DeviceOptions::default());
        let mut made = surface(&device);
        assert_eq!(bound(&made), Some(AcquireBound::NotYet), "none yet");
        // A delay given, even the longest, is said as given.
        let longest = NanoDuration(u64::MAX);
        drop(made.acquire(&device, longest));
        assert_eq!(bound(&made), Some(AcquireBound::Given(longest)));
        // The same delay again leaves the record unwritten; another one is written.
        let written = device.surfaces.sequence(made.held.record.rank);
        drop(made.acquire(&device, longest));
        assert_eq!(
            device.surfaces.sequence(made.held.record.rank),
            written,
            "written on a change only"
        );
        drop(made.acquire(&device, NO_WAIT));
        assert_eq!(bound(&made), Some(AcquireBound::Given(NO_WAIT)));
        // A realization that takes no delay: the layer of the API bounds the wait.
        let (layer, _calls) =
            device_probing_surfaces(SurfaceProbe::BoundByTheLayer, &DeviceOptions::default());
        let mut bounded = surface(&layer);
        drop(acquired(&mut bounded, &layer));
        assert_eq!(bound(&bounded), Some(AcquireBound::OfTheLayer));
    }

    #[test]
    fn an_acquisition_refused_says_its_bound() {
        let (device, _calls) =
            device_probing_surfaces(SurfaceProbe::AcquireRefused, &DeviceOptions::default());
        let mut made = surface(&device);
        let given = NanoDuration(NS_PER_MS);
        let refused = made.acquire(&device, given);
        assert_eq!(
            refused
                .map(|image| image.is_some())
                .map_err(|error| error.code()),
            Err(codes::SURFACE_WINDOW_UNAVAILABLE)
        );
        assert_eq!(
            made.snapshot().map(|record| record.acquire_bound),
            Some(AcquireBound::Given(given)),
            "the bound is written at each acquisition, refused or not"
        );
    }

    #[test]
    fn an_acquisition_calls_its_realization_once() {
        let (device, calls) =
            device_probing_surfaces(SurfaceProbe::Forward, &DeviceOptions::default());
        let mut made = surface(&device);
        // Each image kept: no image let go is given back, the acquisition alone is called.
        let mut images = Vec::new();
        for _ in 0..made.case_bound() {
            let before = calls.load(Ordering::SeqCst);
            images.push(acquired(&mut made, &device));
            assert_eq!(
                calls.load(Ordering::SeqCst) - before,
                1,
                "whether it takes the delay is read once, as it is made"
            );
        }
    }

    #[test]
    fn a_former_image_let_go_last_never_hides_the_new_one() {
        let device = device(&DeviceOptions::default());
        let mut surface = surface(&device);
        let former = acquired(&mut surface, &device);
        surface
            .recreate(&device, [SIDE, SIDE])
            .unwrap_or_else(|error| panic!("a recreation: {error}"));
        let new = acquired(&mut surface, &device);
        assert_eq!(
            new.image.case, former.image.case,
            "the same case, two chains"
        );
        // The image of the chain in service let go first, the former one after it.
        drop(new);
        drop(former);
        let mut images = Vec::new();
        while let Ok(Some(image)) = surface.acquire(&device, NO_WAIT) {
            images.push(image);
        }
        assert_eq!(
            images.len(),
            widen(surface.case_bound()),
            "every case of the chain in service is acquired again"
        );
    }

    #[test]
    fn the_path_follows_the_setting() {
        let device = device(&DeviceOptions::default());
        let composed = SurfaceDesc {
            wants: FinalPath::Compose,
            ..desc()
        };
        // Named by the setting: its path or its refusal, never another in silence.
        for named in [FinalCopyChoice::Compose, FinalCopyChoice::Direct] {
            device.surfaces.set_final_copy(named);
            let refused = device.create_surface(SurfaceTarget::Offscreen, &composed);
            assert!(
                matches!(
                    refused,
                    Err(GpuError::PathBlocked { capability, .. })
                        if capability == crate::backend::surface::ACQUIRED_IMAGE_TARGET
                ),
                "{named:?}"
            );
        }
        // Under auto: what the caller wants, refused by its name, then copy.
        device.surfaces.set_final_copy(FinalCopyChoice::Auto);
        let made = device.create_surface(SurfaceTarget::Offscreen, &composed);
        assert_eq!(
            made.map(|surface| surface.path()).ok(),
            Some(FinalPath::Copy)
        );
        assert_eq!(device.surfaces.live().count(), 0, "every record given back");
    }

    #[test]
    fn the_choices_carried_read_back_as_they_were_set() {
        let device = device(&DeviceOptions::default());
        for choice in FinalCopyChoice::ALL {
            device.surfaces.set_final_copy(choice);
            assert_eq!(device.surfaces.final_copy(), choice);
        }
        for times in PresentedTimes::ALL {
            device.surfaces.set_presented_times(times);
            assert_eq!(device.surfaces.presented_times(), times);
        }
    }

    #[test]
    fn main_thread_token_comes_from_the_realization() {
        let device = device(&DeviceOptions::default());
        assert!(MainThreadToken::new(&device).is_some());
        let (off_main, _calls) =
            device_probing_surfaces(SurfaceProbe::OffMain, &DeviceOptions::default());
        assert!(MainThreadToken::new(&off_main).is_none());
    }

    #[test]
    fn a_full_surface_table_refuses_by_its_setting() {
        let mut options = DeviceOptions::default();
        options.surfaces.surface.max = 1;
        let device = device(&options);
        let first = surface(&device);
        let refused = device.create_surface(SurfaceTarget::Offscreen, &desc());
        assert!(
            matches!(
                refused,
                Err(GpuError::TableFull {
                    setting: crate::GpuSurfaceSettings::MAX_NAME,
                    ..
                })
            ),
            "{refused:?}"
        );
        drop(first);
        drop(surface(&device));
    }

    /// The record of a surface is given back after its native surface dropped: a surface made
    /// while the native one of the table full still lives is refused. Fault seen failing: the
    /// record given back first, one native surface more than `gpu.surface.max` for a moment.
    #[test]
    fn the_record_of_a_surface_outlives_its_native_surface() {
        use crate::retire::tests::HOLD_SURFACE_DROP;

        let mut options = DeviceOptions::default();
        options.surfaces.surface.max = 1;
        let (device, calls) = device_probing_surfaces(SurfaceProbe::HeldAtDrop, &options);
        let first = surface(&device);
        let before = calls.load(Ordering::SeqCst);
        HOLD_SURFACE_DROP.store(true, Ordering::SeqCst);
        let refused = thread::scope(|scope| {
            scope.spawn(move || drop(first));
            // The drop began: its native surface counted its end, and waits.
            let began = t3dd_base::test_support::until_within(
                TEST_WAIT_LIMIT,
                core::time::Duration::ZERO,
                &mut || calls.load(Ordering::SeqCst) > before,
            );
            let refused = device.create_surface(SurfaceTarget::Offscreen, &desc());
            HOLD_SURFACE_DROP.store(false, Ordering::SeqCst);
            assert!(began, "the drop of the native surface began");
            refused.map(|_| ())
        });
        assert!(
            matches!(
                refused,
                Err(GpuError::TableFull {
                    setting: crate::GpuSurfaceSettings::MAX_NAME,
                    ..
                })
            ),
            "{refused:?}"
        );
        assert_eq!(device.surfaces.live().count(), 0, "every record given back");
    }

    /// A read of the capabilities asks the system again what the surface carries: on the
    /// reference set to announce a chain without 8-bit BGRA, the formats read change, the
    /// format the surface was configured with stays until a configuration; a configuration with
    /// a format no longer announced is refused; set back, the read gives every format again
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (h)). Fault seen failing: the layer that does not ask
    /// its realization (the formats of the making read on).
    #[test]
    fn a_read_of_the_capabilities_asks_the_system_again() {
        let device = device(&DeviceOptions::default());
        let made = SurfaceDesc {
            format: TextureFormat::Bgra8Unorm,
            ..desc()
        };
        let mut surface = device
            .create_surface(SurfaceTarget::Offscreen, &made)
            .unwrap_or_else(|error| panic!("a surface: {error}"));
        let bgra = |surface: &GpuSurface| {
            surface
                .formats()
                .iter()
                .any(|format| format.format == TextureFormat::Bgra8Unorm)
        };
        assert!(bgra(&surface), "announced as it is made");
        reference(&device).announce_rgba_only(true);
        assert!(bgra(&surface), "nothing read before a read is asked");
        assert_eq!(surface.reread_capabilities(&device), Ok(()));
        assert!(!bgra(&surface), "read again");
        assert_eq!(surface.format().format, TextureFormat::Bgra8Unorm);
        assert_eq!(
            surface
                .configure(&device, &made)
                .map_err(|error| error.code()),
            Err(codes::INVALID_DESCRIPTION),
            "a format no longer announced"
        );
        let rgba = SurfaceDesc {
            format: TextureFormat::Rgba8Unorm,
            ..made
        };
        assert_eq!(surface.configure(&device, &rgba), Ok(()));
        assert_eq!(surface.format().format, TextureFormat::Rgba8Unorm);
        reference(&device).announce_rgba_only(false);
        assert_eq!(surface.reread_capabilities(&device), Ok(()));
        assert!(bgra(&surface), "every format again");
    }
}
