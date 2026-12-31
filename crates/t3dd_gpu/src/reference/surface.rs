//! The surfaces of the reference backend: off screen always, it reads no window and shows
//! nothing; its images stay in the memory of the processor. A chain of as many cases as the
//! images of its creation (a bound of its own, `REFERENCE_IMAGES_MAX`), each image free, taken,
//! held or in a batch; the number in service, set by `configure` within that bound, changes no
//! case. Its present notes, in the case of the batch, the cuts around its copy and the copy
//! itself; the submission copies the bytes of the output into the image and writes its time, at
//! the instant of the submission, said estimated (the reference never waits for a time aimed
//! at, whose way it does not carry); a batch thrown away gives the image back, held. Its chain
//! is remade only by a configuration that changes what a chain fixes at its making (the path,
//! the format, the colour space, the range, the opacity, the mode) and by a recreation. The
//! path `copy` only: `compose` and `direct` are refused by their name until the acquired image
//! is a target. Each surface brings its background reserves to the reservoir of the main queue,
//! and takes them out at its end.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{FrameIndex, MonotonicClock, NanoDuration, Nanos};
use t3dd_collections::BoundedQueue;

use crate::backend::objects::NativeSlot;
use crate::backend::submit::NativeBatch;
use crate::backend::surface::{
    ChainImage, CopiedOutput, DeviceSurfaceBackend, DisplayLinkBackend, DisplayLinkDesc,
    DisplayLinkSink, FinalPath, HdrMetadata, LinkUpdate, OutputLastWrite, PresentMode,
    PresentedKind, PresentedTime, SurfaceBackend, SurfaceColorSpace, SurfaceCounters, SurfaceDesc,
    SurfaceFormat, SurfaceMaking, SurfaceTarget, TargetTime, WindowKind, presented_history,
    presented_window, push_presented_time,
};
use crate::memory::kinds::TextureFormat;
use crate::model::error::GpuError;
use crate::reference::ReferenceDevice;
use crate::reference::execute::PresentReach;
use crate::retire::widen;
use crate::tape::cut::{AccessMask, Layout, StageMask, SubresourceRange};
use crate::tape::format::EXTENT_AXES;

/// Fixed (structure): the least images of a chain of the reference: one to show, one to
/// draw.
const REFERENCE_IMAGES_MIN: u32 = 2;
/// Fixed (structure): the images of a chain of the reference when the caller leaves the
/// choice to it, the least it takes, as `None` takes the least the API takes elsewhere.
const REFERENCE_IMAGES_DEFAULT: u32 = REFERENCE_IMAGES_MIN;
/// Fixed (structure): the mode of a surface of the reference when the caller leaves the choice
/// to it, the one mode every API announces.
const REFERENCE_MODE_DEFAULT: PresentMode = PresentMode::Fifo;
/// Fixed (structure): the most images of a chain of the reference, its bound of cases.
const REFERENCE_IMAGES_MAX: u32 = 8;

/// Fixed (structure): the formats and colour spaces a surface of the reference announces.
const REFERENCE_FORMATS: [SurfaceFormat; 3] = [
    SurfaceFormat {
        format: TextureFormat::Bgra8Unorm,
        color_space: SurfaceColorSpace::Srgb,
    },
    SurfaceFormat {
        format: TextureFormat::Rgba8Unorm,
        color_space: SurfaceColorSpace::Srgb,
    },
    SurfaceFormat {
        format: TextureFormat::Rgba16Float,
        color_space: SurfaceColorSpace::ExtendedLinearSrgb,
    },
];

/// Fixed (structure): the formats and colour spaces a surface of the reference announces when a
/// test asks it a chain without 8-bit BGRA, as some systems give (`announce_rgba_only`).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
const REFERENCE_FORMATS_RGBA: [SurfaceFormat; 2] = [
    SurfaceFormat {
        format: TextureFormat::Rgba8Unorm,
        color_space: SurfaceColorSpace::Srgb,
    },
    SurfaceFormat {
        format: TextureFormat::Rgba16Float,
        color_space: SurfaceColorSpace::ExtendedLinearSrgb,
    },
];

/// Fixed (format): an image of a chain free, at the system.
const FREE: u8 = 0;
/// Fixed (format): an image taken by an acquisition.
const TAKEN: u8 = 1;
/// Fixed (format): an image held, refused before its native call or let go without a present.
const HELD: u8 = 2;
/// Fixed (format): an image whose present is in a batch not submitted yet.
const IN_BATCH: u8 = 3;
/// Fixed (structure): the steps of a present on `copy`: the two cuts of the entry of the
/// output, the copy, the two cuts of its return.
pub(crate) const COPY_STEPS: usize = 5;

/// A step a present of the reference notes in the case of its batch, in its order: a cut on its
/// output, or the copy of the output into the image.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CopyStep {
    /// A cut of stages.
    Stages {
        /// The stages waited for.
        before: StageMask,
        /// The stages that wait.
        after: StageMask,
        /// The accesses made visible.
        before_access: AccessMask,
        /// The accesses that see them.
        after_access: AccessMask,
    },
    /// A change of the layout of the output.
    Layout {
        /// Its levels and layers.
        range: SubresourceRange,
        /// Its layout now.
        from: Layout,
        /// Its layout after.
        to: Layout,
    },
    /// The copy of the output into the image.
    Copy,
}

/// The steps of a present on `copy` from an output whose last write is `last_write`: the copy
/// ordered after that write, the output in `CopySource` for it, then given back in the layout of
/// that write, the copy its stage after, so that the next write of the output waits for it.
fn copy_steps(last_write: OutputLastWrite) -> [CopyStep; COPY_STEPS] {
    [
        CopyStep::Stages {
            before: last_write.stages,
            after: StageMask::COPY,
            before_access: last_write.accesses,
            after_access: AccessMask::COPY_READ,
        },
        CopyStep::Layout {
            range: SubresourceRange::FIRST_LEVEL,
            from: last_write.layout,
            to: Layout::CopySource,
        },
        CopyStep::Copy,
        CopyStep::Stages {
            before: StageMask::COPY,
            after: StageMask::COPY,
            before_access: AccessMask::NONE,
            after_access: AccessMask::NONE,
        },
        CopyStep::Layout {
            range: SubresourceRange::FIRST_LEVEL,
            from: Layout::CopySource,
            to: last_write.layout,
        },
    ]
}

/// The chain of a surface of the reference, shared with the cases of the batches its presents
/// are in.
#[derive(Debug)]
pub(super) struct ReferenceChain {
    generation: AtomicU32,
    states: Box<[AtomicU8]>,
    /// The bytes of each image, born at the size of the chain.
    images: Box<[Mutex<Vec<u8>>]>,
    /// The times written by the submissions, not read yet by the surface.
    times: BoundedQueue<PresentedTime>,
    /// The times the full queue above lost.
    times_lost: AtomicU64,
    clock: MonotonicClock,
}

impl ReferenceChain {
    /// The state of the case `case`.
    fn state(&self, case: u32) -> Option<&AtomicU8> {
        self.states.get(widen(case))
    }

    /// Writes `time` for the surface to read: the queue full, it is lost, counted.
    fn write_time(&self, time: PresentedTime) {
        if self.times.push(time).is_err() {
            self.times_lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Gives every image `bytes` zeroed bytes: a size or a format changed, off the image.
    fn resize_images(&self, bytes: usize) {
        for image in &self.images {
            let mut image = image.locked();
            image.clear();
            image.resize(bytes, 0);
        }
    }

    /// For the tests: the bytes of the image of the case `case`.
    #[cfg(test)]
    pub(crate) fn image_bytes(&self, case: u32) -> Vec<u8> {
        self.images
            .get(widen(case))
            .map(|image| image.locked().clone())
            .unwrap_or_default()
    }
}

/// The entry of an output into an image, put into the case of a batch by a present, with the
/// steps it notes there.
#[derive(Debug)]
pub(super) struct CasePresent {
    chain: Arc<ReferenceChain>,
    image: ChainImage,
    output: NativeSlot,
    frame: FrameIndex,
    steps: [CopyStep; COPY_STEPS],
}

impl CasePresent {
    /// The output it copies.
    pub(super) fn output(&self) -> NativeSlot {
        self.output
    }

    /// The steps it notes, in their order: what the submission runs around the copy.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(super) fn steps(&self) -> [CopyStep; COPY_STEPS] {
        self.steps
    }

    /// Its submission: its steps in their order, the copy of the bytes of the output, `bytes`,
    /// into the image among them (a cut orders nothing on the processor), its time written,
    /// the image at the system again.
    pub(super) fn run(&self, bytes: &[u8]) {
        let chain = &self.chain;
        if chain.generation.load(Ordering::SeqCst) != self.image.generation {
            return;
        }
        for step in &self.steps {
            if *step == CopyStep::Copy
                && let Some(image) = chain.images.get(widen(self.image.case))
            {
                let mut image = image.locked();
                let len = image.len().min(bytes.len());
                if let (Some(into), Some(from)) = (image.get_mut(..len), bytes.get(..len)) {
                    into.copy_from_slice(from);
                }
            }
        }
        chain.write_time(PresentedTime {
            frame: self.frame,
            at: chain.clock.now(),
            kind: PresentedKind::Estimated,
        });
        if let Some(state) = chain.state(self.image.case) {
            state.store(FREE, Ordering::SeqCst);
        }
    }

    /// Its batch thrown away: the image held, given at the next acquisition.
    pub(super) fn hold(&self) {
        if self.chain.generation.load(Ordering::SeqCst) == self.image.generation
            && let Some(state) = self.chain.state(self.image.case)
        {
            state.store(HELD, Ordering::SeqCst);
        }
    }
}

/// What a chain of the reference fixes at its making, as a chain of Vulkan does: a
/// configuration that changes any of it remakes the chain.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ChainMaking {
    path: FinalPath,
    format: TextureFormat,
    color_space: SurfaceColorSpace,
    extended_range: bool,
    opaque: bool,
    mode: PresentMode,
}

impl ChainMaking {
    /// What `desc` asks on `path`, the mode `mode` kept when it asks none.
    fn of(desc: &SurfaceDesc, path: FinalPath, mode: PresentMode) -> Self {
        Self {
            path,
            format: desc.format,
            color_space: desc.color_space,
            extended_range: desc.extended_range,
            opaque: desc.opaque,
            mode: desc.present_mode.unwrap_or(mode),
        }
    }
}

/// A surface of the reference.
#[derive(Debug)]
struct ReferenceSurface {
    chain: Arc<ReferenceChain>,
    reach: PresentReach,
    /// What its chain was made with: a configuration that changes one of them remakes it.
    made: ChainMaking,
    extent: [u32; EXTENT_AXES],
    /// Its cases, the images of its creation.
    cases: u32,
    /// The images in service, at most `cases`.
    images: u32,
    /// The history of the times, in one piece: the window of the last `history_images` ones
    /// at its end, the vector reserved at twice that size and slid back once full.
    history: Vec<PresentedTime>,
    history_images: usize,
    counters: SurfaceCounters,
    reserves: NonZeroU32,
    /// The formats it announces, read at its making and at each read of its capabilities.
    formats: &'static [SurfaceFormat],
    /// What a test sets its device to announce, read at each read of its capabilities.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    announced: Arc<core::sync::atomic::AtomicBool>,
    /// The display a test gives its device.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    display: Arc<ReferenceDisplay>,
    /// Its display link on that display.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    link: Option<Arc<ReferenceLink>>,
}

/// For the tests: the display a test gives the reference, whose updates it says itself.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[derive(Debug, Default)]
pub(super) struct ReferenceDisplay {
    /// Whether a surface can have a display link.
    pub(super) linked: core::sync::atomic::AtomicBool,
    /// The links made, those ended among them until the next update.
    links: Mutex<Vec<std::sync::Weak<ReferenceLink>>>,
    /// How many times it was plugged: a link made before the last one hears nothing more.
    plugged: AtomicU64,
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl ReferenceDisplay {
    /// An update to show at `target`, given to every link not paused; how many took it.
    pub(super) fn update(&self, target: Nanos) -> usize {
        let plugged = self.plugged.load(Ordering::SeqCst);
        let mut links = self.links.locked();
        links.retain(|link| link.strong_count() > 0);
        links
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .filter(|link| !link.paused.load(Ordering::SeqCst))
            .filter(|link| link.plugged.load(Ordering::SeqCst) == plugged)
            .map(|link| {
                link.target.store(target.0.max(1), Ordering::SeqCst);
                link.wake.unpark();
            })
            .count()
    }

    /// Plugged again, as a display that wakes: the links made until now hear nothing more.
    pub(super) fn plug_again(&self) {
        self.plugged.fetch_add(1, Ordering::SeqCst);
    }

    /// The links that live: whether each is paused, and its latency in images.
    pub(super) fn links(&self) -> Vec<(bool, u8)> {
        self.links
            .locked()
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .map(|link| {
                (
                    link.paused.load(Ordering::SeqCst),
                    link.latency.load(Ordering::SeqCst),
                )
            })
            .collect()
    }
}

/// For the tests: a display link of the reference.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[derive(Debug)]
struct ReferenceLink {
    wake: std::thread::Thread,
    paused: core::sync::atomic::AtomicBool,
    latency: AtomicU8,
    /// The time of the update not taken yet; 0 for none.
    target: AtomicU64,
    /// Its display, and how many times that was plugged as the link was made, or made anew.
    display: Arc<ReferenceDisplay>,
    plugged: AtomicU64,
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl DisplayLinkBackend for Arc<ReferenceLink> {
    fn set_paused(&self, paused: bool) -> Result<(), GpuError> {
        self.paused.store(paused, Ordering::SeqCst);
        Ok(())
    }

    fn set_latency(&self, frames: u8) -> Result<(), GpuError> {
        self.latency.store(frames, Ordering::SeqCst);
        Ok(())
    }

    fn set_rate_range(&self, _range: crate::FrameRateRange) -> Result<(), GpuError> {
        Ok(())
    }

    fn renew(&self) -> Result<(), GpuError> {
        let plugged = self.display.plugged.load(Ordering::SeqCst);
        self.plugged.store(plugged, Ordering::SeqCst);
        Ok(())
    }
}

/// The bytes of an image of `extent` of `format`.
fn image_bytes(extent: [u32; EXTENT_AXES], format: TextureFormat) -> usize {
    let bytes = u64::from(extent[0]) * u64::from(extent[1]) * format.texel_bytes();
    usize::try_from(bytes).unwrap_or(usize::MAX)
}

/// Checks `desc` against what the reference announces: its format and space, a size, its
/// number of images within its bounds, its mode. The number of images it asks, the default when
/// it asks none.
fn checked(desc: &SurfaceDesc, formats: &[SurfaceFormat]) -> Result<u32, GpuError> {
    let announced = formats
        .iter()
        .any(|format| format.format == desc.format && format.color_space == desc.color_space);
    if !announced {
        return Err(GpuError::InvalidDescription {
            reason: "a format or a colour space the surface does not announce",
        });
    }
    if desc.extent.contains(&0) {
        return Err(GpuError::InvalidDescription {
            reason: "a surface has a size",
        });
    }
    let images = desc
        .images
        .map_or(REFERENCE_IMAGES_DEFAULT, NonZeroU32::get);
    if !(REFERENCE_IMAGES_MIN..=REFERENCE_IMAGES_MAX).contains(&images) {
        return Err(GpuError::InvalidDescription {
            reason: "a number of images out of the bounds of the reference, 2 to 8",
        });
    }
    Ok(images)
}

impl DeviceSurfaceBackend for ReferenceDevice {
    fn create_surface(
        &self,
        target: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
        making: SurfaceMaking,
    ) -> Result<Box<dyn SurfaceBackend>, GpuError> {
        Ok(Box::new(self.make_surface(target, desc, path, making)?))
    }

    fn on_main_thread(&self) -> bool {
        true
    }
}

impl ReferenceDevice {
    /// Makes a surface of the reference, as `create_surface` does.
    fn make_surface(
        &self,
        target: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
        making: SurfaceMaking,
    ) -> Result<ReferenceSurface, GpuError> {
        if let SurfaceTarget::Runtime(_) = target {
            return Err(GpuError::WrongDevice {
                object: "images of a runtime",
            });
        }
        path.written()?;
        let formats = self.surface_formats();
        let cases = checked(desc, formats)?;
        let reach = self.execution.present_reach();
        reach.add_reserves(making.present_reserves.get());
        let bytes = image_bytes(desc.extent, desc.format);
        let history_images = widen(making.history_images.get());
        let chain = ReferenceChain {
            generation: AtomicU32::new(1),
            states: (0..cases).map(|_| AtomicU8::new(FREE)).collect(),
            images: (0..cases).map(|_| Mutex::new(vec![0; bytes])).collect(),
            times: BoundedQueue::new(NonZeroUsize::new(widen(cases)).unwrap_or(NonZeroUsize::MIN)),
            times_lost: AtomicU64::new(0),
            clock: making.clock,
        };
        Ok(ReferenceSurface {
            chain: Arc::new(chain),
            reach,
            made: ChainMaking::of(desc, path, REFERENCE_MODE_DEFAULT),
            extent: desc.extent,
            cases,
            images: cases,
            history: presented_history(history_images),
            history_images,
            counters: SurfaceCounters::default(),
            reserves: making.present_reserves,
            formats,
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            announced: Arc::clone(&self.levers.rgba_only),
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            display: Arc::clone(&self.levers.display),
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            link: None,
        })
    }

    /// The formats its surfaces announce now.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn surface_formats(&self) -> &'static [SurfaceFormat] {
        announced_formats(&self.levers.rgba_only)
    }

    /// The formats its surfaces announce: all of them.
    #[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
    fn surface_formats(&self) -> &'static [SurfaceFormat] {
        &REFERENCE_FORMATS
    }
}

/// The formats a surface of the reference announces: all of them, unless a test asks a chain
/// without 8-bit BGRA (`rgba_only`).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
fn announced_formats(rgba_only: &core::sync::atomic::AtomicBool) -> &'static [SurfaceFormat] {
    if rgba_only.load(Ordering::Relaxed) {
        &REFERENCE_FORMATS_RGBA
    } else {
        &REFERENCE_FORMATS
    }
}

impl ReferenceSurface {
    /// Reads the times the submissions wrote into its history, the oldest slid out once full.
    fn read_times(&mut self) {
        let lost = self.chain.times_lost.swap(0, Ordering::Relaxed);
        self.counters.lost_times += lost;
        while let Some(time) = self.chain.times.pop() {
            if push_presented_time(&mut self.history, self.history_images, time) {
                self.counters.overwritten_times += 1;
            }
            self.counters.estimated_times += 1;
        }
    }

    /// Moves to a new chain: every image of the former one retired.
    fn new_chain(&mut self) {
        self.chain.generation.fetch_add(1, Ordering::SeqCst);
        for state in &self.chain.states {
            state.store(FREE, Ordering::SeqCst);
        }
    }
}

impl Drop for ReferenceSurface {
    fn drop(&mut self) {
        self.reach.take_reserves(self.reserves.get());
    }
}

impl SurfaceBackend for ReferenceSurface {
    fn formats(&self) -> &[SurfaceFormat] {
        self.formats
    }

    fn reread_capabilities(&mut self, _lent: &SurfaceTarget) -> Result<(), GpuError> {
        // What a test set its device to announce; nothing else changes a list of the reference.
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        {
            self.formats = announced_formats(&self.announced);
        }
        Ok(())
    }

    fn present_modes(&self) -> &[PresentMode] {
        &PresentMode::ALL
    }

    fn extent(&self) -> [u32; EXTENT_AXES] {
        self.extent
    }

    fn window_kind(&self) -> WindowKind {
        WindowKind::NoWindow
    }

    fn takes_acquire_timeout(&self) -> bool {
        true
    }

    fn case_bound(&self) -> u32 {
        self.cases
    }

    fn images(&self) -> u32 {
        self.images
    }

    fn present_mode(&self) -> PresentMode {
        self.made.mode
    }

    fn acquire(
        &mut self,
        _lent: &SurfaceTarget,
        _timeout: NanoDuration,
    ) -> Result<Option<ChainImage>, GpuError> {
        self.read_times();
        let states = &self.chain.states;
        let held = states
            .iter()
            .position(|state| state.load(Ordering::SeqCst) == HELD);
        let case = held.or_else(|| {
            states
                .iter()
                .position(|state| state.load(Ordering::SeqCst) == FREE)
        });
        let Some(case) = case else {
            self.counters.missed_acquisitions += 1;
            return Ok(None);
        };
        if let Some(state) = states.get(case) {
            state.store(TAKEN, Ordering::SeqCst);
        }
        Ok(Some(ChainImage {
            case: t3dd_base::saturated_u32(case),
            generation: self.chain.generation.load(Ordering::SeqCst),
        }))
    }

    fn abandon(&mut self, image: ChainImage) {
        if image.generation != self.chain.generation.load(Ordering::SeqCst) {
            // Of a chain passed: retired with it.
            return;
        }
        if let Some(state) = self.chain.state(image.case) {
            let _ = state.compare_exchange(TAKEN, HELD, Ordering::SeqCst, Ordering::SeqCst);
        }
    }

    fn present(
        &mut self,
        _lent: &SurfaceTarget,
        batch: &mut NativeBatch,
        frame: FrameIndex,
        image: ChainImage,
        output: Option<CopiedOutput>,
        target: Option<Nanos>,
    ) -> Result<TargetTime, GpuError> {
        if image.generation != self.chain.generation.load(Ordering::SeqCst) {
            return Err(GpuError::StaleHandle {
                object: "image of a chain passed",
            });
        }
        let state = self.chain.state(image.case).ok_or(GpuError::OutOfBounds {
            what: "a case of a chain",
        })?;
        let held = |error: GpuError| {
            state.store(HELD, Ordering::SeqCst);
            error
        };
        let output = output
            .ok_or(GpuError::InvalidDescription {
                reason: "a present on the path copy names its output",
            })
            .map_err(held)?;
        self.reach
            .check_output(output.slot, self.made.format, self.extent)
            .map_err(held)?;
        let present = CasePresent {
            chain: Arc::clone(&self.chain),
            image,
            output: output.slot,
            frame,
            steps: copy_steps(output.last_write),
        };
        self.reach.put_present(batch, present).map_err(held)?;
        state.store(IN_BATCH, Ordering::SeqCst);
        Ok(if target.is_some() {
            TargetTime::Ignored
        } else {
            TargetTime::NotGiven
        })
    }

    fn configure(
        &mut self,
        _lent: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
    ) -> Result<(), GpuError> {
        path.written()?;
        let images = checked(desc, self.formats)?;
        let made = ChainMaking::of(desc, path, self.made.mode);
        if made.format != self.made.format {
            self.chain
                .resize_images(image_bytes(self.extent, made.format));
        }
        if made != self.made {
            self.made = made;
            self.new_chain();
        }
        // A number asked is in service, within the cases the layer checked it against; none
        // asked keeps the number in service.
        if desc.images.is_some() {
            self.images = images;
        }
        Ok(())
    }

    fn set_hdr_metadata(
        &mut self,
        _lent: &SurfaceTarget,
        _metadata: &HdrMetadata,
    ) -> Result<(), GpuError> {
        Ok(())
    }

    fn recreate(
        &mut self,
        _lent: &SurfaceTarget,
        extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError> {
        if extent.contains(&0) {
            return Err(GpuError::InvalidDescription {
                reason: "a surface has a size",
            });
        }
        if extent != self.extent {
            self.chain
                .resize_images(image_bytes(extent, self.made.format));
            self.extent = extent;
        }
        self.new_chain();
        Ok(())
    }

    fn resize_layer(
        &mut self,
        _lent: &SurfaceTarget,
        _extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError> {
        Ok(())
    }

    fn presented_times(&self) -> &[PresentedTime] {
        presented_window(&self.history, self.history_images)
    }

    fn counters(&self) -> SurfaceCounters {
        self.counters
    }

    #[cfg_attr(
        not(any(test, all(feature = "test-support", debug_assertions))),
        expect(unused_variables, reason = "only the display of a test takes a link")
    )]
    fn display_link(
        &mut self,
        _lent: &SurfaceTarget,
        desc: &DisplayLinkDesc,
        sink: DisplayLinkSink,
    ) -> Result<Box<dyn DisplayLinkBackend>, GpuError> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        if self.display.linked.load(Ordering::SeqCst) {
            let link = Arc::new(ReferenceLink {
                wake: sink.wake,
                paused: core::sync::atomic::AtomicBool::new(false),
                latency: AtomicU8::new(desc.latency_frames),
                target: AtomicU64::new(0),
                display: Arc::clone(&self.display),
                plugged: AtomicU64::new(self.display.plugged.load(Ordering::SeqCst)),
            });
            self.display.links.locked().push(Arc::downgrade(&link));
            self.link = Some(Arc::clone(&link));
            return Ok(Box::new(link));
        }
        Err(GpuError::PathBlocked {
            capability: "display_link",
            reason: "the reference has no display",
        })
    }

    fn link_update(&mut self) -> Option<LinkUpdate> {
        self.read_times();
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        if let Some(link) = &self.link {
            let target = link.target.swap(0, Ordering::SeqCst);
            if target > 0 {
                return Some(LinkUpdate {
                    render_deadline: Nanos(target),
                    target_display: Nanos(target),
                });
            }
        }
        None
    }

    fn wait_frame_latency(
        &mut self,
        _lent: &SurfaceTarget,
        _timeout: NanoDuration,
    ) -> Result<bool, GpuError> {
        Err(GpuError::PathBlocked {
            capability: "frame_latency_wait",
            reason: "the reference has no object of latency",
        })
    }

    fn set_present_mode(
        &mut self,
        _lent: &SurfaceTarget,
        _mode: PresentMode,
    ) -> Result<(), GpuError> {
        Err(GpuError::PathBlocked {
            capability: "present_mode_change",
            reason: "the reference changes its mode only at configure",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::submit::{BatchKind, BatchList};
    use crate::device::GpuDevice;
    use crate::handle_table::Resolved;
    use crate::queue::QueueRole;
    use crate::retire::tests::{device, reference};
    use crate::surface::tests::{SIDE, desc, output};
    use crate::tape::format::{HandleKind, HandleWord};

    /// An offscreen surface of the reference on `device`, finished by a copy, keeping
    /// `history_images` images of history.
    fn offscreen_surface(device: &GpuDevice, history_images: NonZeroU32) -> ReferenceSurface {
        let making = SurfaceMaking {
            history_images,
            clock: device.clock,
            presented: crate::settings::metal::PresentedTimes::Keep,
            present_reserves: NonZeroU32::MIN,
        };
        reference(device)
            .make_surface(&SurfaceTarget::Offscreen, &desc(), FinalPath::Copy, making)
            .unwrap_or_else(|error| panic!("a surface: {error}"))
    }

    #[test]
    fn the_presented_image_holds_the_bytes_of_the_output() {
        let device = device(&DeviceOptions::default());
        let target = output(&device, 9);
        let mut surface = offscreen_surface(&device, NonZeroU32::MIN);
        let image = surface
            .acquire(&SurfaceTarget::Offscreen, NanoDuration(0))
            .ok()
            .flatten()
            .unwrap_or_else(|| panic!("an image"));
        let main = device.queues().native(QueueRole::Main);
        let backend = device.backend_ref();
        let mut batch = NativeBatch::empty(BatchKind::Background, main);
        let report = backend.encode(&[], &device.handles(), 0, crate::HeadCuts::NONE, &mut batch);
        assert_eq!(report.refused, None);
        let Resolved::Live(slot) = device
            .handles()
            .resolve(HandleWord::of(HandleKind::Texture, target.raw()))
        else {
            panic!("the output lives");
        };
        let presented = surface.present(
            &SurfaceTarget::Offscreen,
            &mut batch,
            FrameIndex(1),
            image,
            Some(CopiedOutput {
                slot,
                last_write: OutputLastWrite::COLOR_WRITE,
            }),
            None,
        );
        assert_eq!(presented, Ok(TargetTime::NotGiven));
        let mut list = BatchList::with_capacity(1);
        assert!(list.push(batch).is_ok());
        assert!(backend.submit(main, &mut list, &[]).is_ok());
        let bytes = usize::try_from(SIDE * SIDE * 4).unwrap_or(0);
        assert_eq!(surface.chain.image_bytes(image.case), vec![9; bytes]);
    }

    /// `times_lost_before_the_reading_are_counted_apart`
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`):
    /// more times written than the queue of the chain holds, none read between: those the full
    /// queue lost go to `lost_times`, and a history that holds the others replaces none,
    /// `overwritten_times` at 0. Fault posed: the lost times counted in `overwritten_times` (the
    /// line before
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`),
    /// seen failing.
    #[test]
    fn times_lost_before_the_reading_are_counted_apart() {
        /// Fixed (test): the times written past the queue.
        const PAST: u64 = 2;
        let device = device(&DeviceOptions::default());
        let cases = checked(&desc(), &REFERENCE_FORMATS)
            .unwrap_or_else(|error| panic!("a description: {error}"));
        let mut surface =
            offscreen_surface(&device, NonZeroU32::new(cases).unwrap_or(NonZeroU32::MIN));
        for frame in 0..u64::from(cases) + PAST {
            surface.chain.write_time(PresentedTime {
                frame: FrameIndex(frame),
                at: device.clock.now(),
                kind: PresentedKind::Estimated,
            });
        }
        surface.read_times();
        assert_eq!(surface.counters.lost_times, PAST);
        assert_eq!(surface.counters.overwritten_times, 0);
        assert_eq!(surface.counters.estimated_times, u64::from(cases));
    }
}
