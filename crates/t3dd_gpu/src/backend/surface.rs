//! The part of the contract of a backend that presents: a device makes a surface of
//! presentation on a target it is lent (`DeviceSurfaceBackend`), the surface of the realization
//! acquires, presents in a batch, configures and recreates its chain, and gives its times and
//! its counts (`SurfaceBackend`), and a display link is set from the main thread
//! (`DisplayLinkBackend`). No method has a default body: a realization that forgets one does not
//! compile. The realization keeps each native image in a case of its own and gives the layer
//! only `ChainImage`, the case and the generation of its chain; it judges the generation, the
//! size and the format itself.

use core::any::Any;
use core::num::NonZeroU32;
use std::thread::Thread;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use t3dd_base::{FrameIndex, MonotonicClock, NanoDuration, Nanos};
use t3dd_collections::NameId;

use crate::backend::objects::NativeSlot;
use crate::backend::submit::NativeBatch;
use crate::memory::kinds::TextureFormat;
use crate::model::error::GpuError;
use crate::settings::metal::PresentedTimes;
use crate::tape::cut::{AccessMask, Layout, StageMask};
use crate::tape::format::EXTENT_AXES;
use crate::tape::recorder::CommandTape;

/// A window a surface owns: it gives the handles of a window and of its display, read by the
/// realization only during the calls the window is lent to. No blanket implementation: the
/// window type of the presentation implements it.
pub trait SurfaceWindow: HasWindowHandle + HasDisplayHandle + Send + Sync {}

/// What a surface is made on, owned by the surface and lent to its realization: a window, the
/// images of a runtime, or nothing (off screen).
pub enum SurfaceTarget {
    /// A window, kept alive by the surface: it drops after the surface.
    Window(Box<dyn SurfaceWindow>),
    /// The images a runtime gives (a headset, a compositor).
    Runtime(RuntimeImages),
    /// No display: the images stay off screen.
    Offscreen,
}

impl SurfaceTarget {
    /// Its sort, as the record of the surface says it.
    pub(crate) fn sort(&self) -> TargetSort {
        match self {
            Self::Window(_) => TargetSort::Window,
            Self::Runtime(_) => TargetSort::Runtime,
            Self::Offscreen => TargetSort::Offscreen,
        }
    }
}

impl core::fmt::Debug for SurfaceTarget {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.sort().as_str())
    }
}

/// The sort of a target, in a word of the record of a surface.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum TargetSort {
    /// A window.
    Window,
    /// The images of a runtime.
    Runtime,
    /// Off screen.
    Offscreen,
}

impl TargetSort {
    /// Fixed (structure): every sort, in the order of the variants.
    pub(crate) const ALL: [Self; 3] = [Self::Window, Self::Runtime, Self::Offscreen];

    /// Its name, as `gpu.surface.list` writes it.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Runtime => "runtime",
            Self::Offscreen => "offscreen",
        }
    }
}

/// The images of a runtime, in a box made by a realization and read by it alone (by
/// `downcast_ref` on its own type); another realization refuses it (`gpu.wrong_device`).
pub struct RuntimeImages(Box<dyn Any + Send + Sync>);

impl RuntimeImages {
    /// The images `images` of a realization.
    pub fn new(images: Box<dyn Any + Send + Sync>) -> Self {
        Self(images)
    }

    /// The images, for the realization that made them.
    pub fn images(&self) -> &(dyn Any + Send + Sync) {
        self.0.as_ref()
    }
}

/// The path that brings the output image into the acquired image.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum FinalPath {
    /// A pass of rendering whose target is the acquired image.
    Compose,
    /// A copy of the output image into the acquired image.
    Copy,
    /// The rendering into the acquired image itself.
    Direct,
}

impl FinalPath {
    /// Fixed (structure): every path, in the order of the variants.
    pub const ALL: [Self; 3] = [Self::Compose, Self::Copy, Self::Direct];

    /// Its name, as `gpu.surface.final_copy` and `gpu.surface.list` write it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compose => "compose",
            Self::Copy => "copy",
            Self::Direct => "direct",
        }
    }

    /// Whether the path is written: `copy` is; `compose` and `direct`, whose acquired image as
    /// a target is not written yet, are refused by `gpu.path_blocked` naming
    /// the capability `acquired_image_target`. The one refusal of the reference, of a realization and of
    /// `GpuSurface::present`.
    pub const fn written(self) -> Result<(), GpuError> {
        match self {
            Self::Copy => Ok(()),
            Self::Compose | Self::Direct => Err(Self::not_written()),
        }
    }

    /// The refusal of a path whose acquired image as a target is not written yet.
    pub const fn not_written() -> GpuError {
        GpuError::PathBlocked {
            capability: ACQUIRED_IMAGE_TARGET,
            reason: "the acquired image as a target is not written yet",
        }
    }
}

/// Fixed (format): the capability the paths that need the acquired image as a target name,
/// refused by their name until it is written ([`FinalPath::written`]).
pub(crate) const ACQUIRED_IMAGE_TARGET: &str = "acquired_image_target";

/// The kind of window a realization holds, one per kind of handle of `raw-window-handle` 0.6
/// the engine aims at; its byte in the record of the surface.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum WindowKind {
    /// No window: the reference, a target of a runtime or off screen.
    NoWindow,
    /// An `NSView` (macOS).
    AppKit,
    /// A `UIView` (the other systems of Apple).
    UiKit,
    /// A window of Windows.
    Win32,
    /// A window of X11 through Xlib.
    Xlib,
    /// A window of X11 through XCB.
    Xcb,
    /// A surface of Wayland.
    Wayland,
    /// A native window of Android.
    AndroidNdk,
    /// A kind the realization holds that this list does not name.
    Other,
}

impl WindowKind {
    /// Fixed (structure): every kind, in the order of the variants.
    pub const ALL: [Self; 9] = [
        Self::NoWindow,
        Self::AppKit,
        Self::UiKit,
        Self::Win32,
        Self::Xlib,
        Self::Xcb,
        Self::Wayland,
        Self::AndroidNdk,
        Self::Other,
    ];

    /// Its name in lower case, as `gpu.surface.list` writes it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoWindow => "no_window",
            Self::AppKit => "appkit",
            Self::UiKit => "uikit",
            Self::Win32 => "win32",
            Self::Xlib => "xlib",
            Self::Xcb => "xcb",
            Self::Wayland => "wayland",
            Self::AndroidNdk => "android_ndk",
            Self::Other => "other",
        }
    }
}

/// The colour space of the images of a surface.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum SurfaceColorSpace {
    /// sRGB, standard range.
    Srgb,
    /// Display P3.
    DisplayP3,
    /// sRGB, extended range.
    ExtendedSrgb,
    /// Linear sRGB, extended range (scRGB).
    ExtendedLinearSrgb,
    /// Perceptual quantizer (HDR10).
    Pq,
    /// Hybrid log-gamma.
    Hlg,
}

impl SurfaceColorSpace {
    /// Fixed (structure): every space, in the order of the variants.
    pub const ALL: [Self; 6] = [
        Self::Srgb,
        Self::DisplayP3,
        Self::ExtendedSrgb,
        Self::ExtendedLinearSrgb,
        Self::Pq,
        Self::Hlg,
    ];

    /// Its name, as `gpu.surface.list` writes it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Srgb => "srgb",
            Self::DisplayP3 => "display_p3",
            Self::ExtendedSrgb => "extended_srgb",
            Self::ExtendedLinearSrgb => "extended_linear_srgb",
            Self::Pq => "pq",
            Self::Hlg => "hlg",
        }
    }
}

/// A format and a colour space a surface announces.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SurfaceFormat {
    /// The format of its images.
    pub format: TextureFormat,
    /// Their colour space.
    pub color_space: SurfaceColorSpace,
}

/// A mode of presentation a surface announces.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum PresentMode {
    /// Each image waits for its turn at the display's rate.
    Fifo,
    /// As `Fifo`, the latest image ready taken at each turn.
    FifoLatestReady,
    /// The latest image replaces the one waiting.
    Mailbox,
    /// Shown at once, without waiting for the display.
    Immediate,
}

impl PresentMode {
    /// Fixed (structure): every mode, in the order of the variants; its rank is its bit in a
    /// set of modes (`PresentModes`).
    pub const ALL: [Self; 4] = [
        Self::Fifo,
        Self::FifoLatestReady,
        Self::Mailbox,
        Self::Immediate,
    ];

    /// Its name, as `gpu.surface.list` writes it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fifo => "fifo",
            Self::FifoLatestReady => "fifo_latest_ready",
            Self::Mailbox => "mailbox",
            Self::Immediate => "immediate",
        }
    }
}

t3dd_base::define_flags! {
    /// A set of modes of presentation, a bit per rank of `PresentMode::ALL`: those a surface
    /// announces.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct PresentModes(u8) of PresentMode;
}

/// What a surface is made with, and what `configure` changes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SurfaceDesc {
    /// The name the caller gives, the one `gpu.surface.list` shows.
    pub name: NameId,
    /// The starting size, in pixels; at `configure`, the size of the surface.
    pub extent: [u32; EXTENT_AXES],
    /// The format of the images.
    pub format: TextureFormat,
    /// Their colour space.
    pub color_space: SurfaceColorSpace,
    /// Whether the range is extended.
    pub extended_range: bool,
    /// Whether the images are opaque.
    pub opaque: bool,
    /// What the caller will do at `present`: read under `gpu.surface.final_copy = auto` only.
    pub wants: FinalPath,
    /// The images in service. At the making, the number of the creation, fixed with the bound
    /// of the cases for the life of the surface; `None`, the least the API takes (on `direct`,
    /// enough to hold the images in flight; under Metal, the layer's). At `configure`, under
    /// Metal and on the reference, a number at most the one of the creation is set, beyond
    /// refused; under Vulkan and DXGI, another number is refused; `None`, nothing changes.
    pub images: Option<NonZeroU32>,
    /// The starting mode; `None`, the realization chooses, and says it by `present_mode()`.
    pub present_mode: Option<PresentMode>,
}

impl SurfaceDesc {
    /// The surface `name` of `extent` and `format`, opaque, in sRGB of the standard range,
    /// presented by a copy, its images and its mode those the realization chooses.
    pub const fn copied(name: NameId, extent: [u32; EXTENT_AXES], format: TextureFormat) -> Self {
        Self {
            name,
            extent,
            format,
            color_space: SurfaceColorSpace::Srgb,
            extended_range: false,
            opaque: true,
            wants: FinalPath::Copy,
            images: None,
            present_mode: None,
        }
    }
}

/// The metadata of a high dynamic range.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HdrMetadata {
    /// HDR10: what Metal takes, and what Vulkan and DXGI take more (ignored under Metal).
    Hdr10 {
        /// The least luminance of the display, in nits.
        min_nits: f32,
        /// The most luminance of the display, in nits.
        max_nits: f32,
        /// The scale of the optical output.
        optical_output_scale: f32,
        /// The most luminance of the content, in nits.
        max_content_nits: Option<f32>,
        /// The most luminance of an image on average, in nits.
        max_frame_average_nits: Option<f32>,
    },
    /// Hybrid log-gamma.
    Hlg,
}

/// What became of the target time of a present.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TargetTime {
    /// None was given.
    NotGiven,
    /// A way of the API carries it.
    Kept,
    /// No way of the API carries it: the time reported for the image is said `Estimated`.
    Ignored,
}

/// The kind of a time of presentation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PresentedKind {
    /// The API says the image was displayed then.
    Displayed,
    /// The image was replaced before its display.
    Replaced,
    /// The API gives no time: an estimate.
    Estimated,
}

/// A time of presentation, on the monotonic clock of the engine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PresentedTime {
    /// The number of the image of the engine, the one of its ticket.
    pub frame: FrameIndex,
    /// The instant.
    pub at: Nanos,
    /// What the instant is.
    pub kind: PresentedKind,
}

/// Fixed (structure): the history of the times of a surface is reserved at this many times its
/// window, and slid back in place once full.
const HISTORY_SPAN: usize = 2;

/// The history of the times of a surface: the room reserved for a window of `window` times.
pub fn presented_history(window: usize) -> Vec<PresentedTime> {
    Vec::with_capacity(window.saturating_mul(HISTORY_SPAN))
}

/// Pushes `time` into `history`, the window of the last `window` times at its end, slid back in
/// place once the room reserved is full; whether the history held a whole window already, which
/// the time pushed overwrites.
pub fn push_presented_time(
    history: &mut Vec<PresentedTime>,
    window: usize,
    time: PresentedTime,
) -> bool {
    // Judged before the slide: the slide keeps `window - 1` times, yet the push it makes room for
    // still drops the oldest of a whole window.
    let overwritten = history.len() >= window;
    if history.len() >= window.saturating_mul(HISTORY_SPAN) {
        let keep = window.saturating_sub(1);
        let from = history.len() - keep;
        history.copy_within(from.., 0);
        history.truncate(keep);
    }
    history.push(time);
    overwritten
}

/// The last `window` times of `history`.
pub fn presented_window(history: &[PresentedTime], window: usize) -> &[PresentedTime] {
    let from = history.len().saturating_sub(window);
    history.get(from..).unwrap_or(&[])
}

/// The counts of a surface.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SurfaceCounters {
    /// Acquisitions that found no image free.
    pub missed_acquisitions: u64,
    /// Acquisitions that waited past their bound.
    pub expired_acquisitions: u64,
    /// The wait of the last acquisition.
    pub last_acquire_wait: NanoDuration,
    /// Presents refused by the API after the native call.
    pub rejected_presents: u64,
    /// Presents skipped during a recreation.
    pub skipped_presents: u64,
    /// Images lost.
    pub lost: u64,
    /// Target times already passed when presented.
    pub past_target_times: u64,
    /// Updates of the display link replaced, in the sink or held.
    pub link_replaced: u64,
    /// Calls of the delegate off the main thread.
    pub delegate_off_main: u64,
    /// Held images replaced.
    pub replaced_images: u64,
    /// Times replaced in the full history.
    pub overwritten_times: u64,
    /// Times lost before the realization took them, a newer one coming while the times not taken
    /// yet were full.
    pub lost_times: u64,
    /// Times said estimated.
    pub estimated_times: u64,
    /// Presents of an occluded window (DXGI).
    pub occluded: u64,
    /// Inscriptions of acquired images anew; zero on `copy`.
    pub fresh_images: u64,
}

/// An update of a display link, on the monotonic clock of the engine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LinkUpdate {
    /// When the image is to be rendered by.
    pub render_deadline: Nanos,
    /// When it is to be displayed.
    pub target_display: Nanos,
}

/// A range of rates of a display link: finite, positive, minimum ≤ preferred ≤ maximum.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FrameRateRange {
    /// The least rate, in hertz.
    pub minimum_hz: f32,
    /// The most rate, in hertz.
    pub maximum_hz: f32,
    /// The rate preferred, in hertz.
    pub preferred_hz: Option<f32>,
}

impl FrameRateRange {
    /// The rate `rate_hz` alone, preferred: a link that follows every update of a display of
    /// that rate.
    pub const fn exactly(rate_hz: f32) -> Self {
        Self {
            minimum_hz: rate_hz,
            maximum_hz: rate_hz,
            preferred_hz: Some(rate_hz),
        }
    }
}

/// What a display link is made with.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DisplayLinkDesc {
    /// Its latency, in images.
    pub latency_frames: u8,
    /// Its rates.
    pub rate: FrameRateRange,
}

/// Where a display link says each update: the thread the delegate unparks; no code of the caller
/// runs on the main thread.
#[derive(Clone, Debug)]
pub struct DisplayLinkSink {
    /// The thread woken after each update.
    pub wake: Thread,
}

/// What the layer gives a realization when it makes a surface.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceMaking {
    /// The size of the history of the times, `gpu.timing.history_images`.
    pub history_images: NonZeroU32,
    /// The clock of the engine, to which the times are brought.
    pub clock: MonotonicClock,
    /// What a realization under Metal keeps of the presented images; ignored elsewhere.
    pub presented: PresentedTimes,
    /// The background reserves of the main family the surface brings, added to that reservoir
    /// at its creation and taken out at its end.
    pub present_reserves: NonZeroU32,
}

/// An image of a chain as the realization gives it to the layer: its case, under
/// `case_bound()`, and the generation of its chain, which moves at each recreation and at each
/// configuration that remakes the chain (never under Metal, whose layer has no chain to remake).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChainImage {
    /// Its case.
    pub case: u32,
    /// The generation of its chain.
    pub generation: u32,
}

/// The last write of the output of an image: the layout it leaves the output in, its stages and
/// its accesses. On `copy`, the realization orders its copy after it, and gives the output back
/// in that layout.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct OutputLastWrite {
    /// The layout the last write leaves the output in.
    pub layout: Layout,
    /// The stages of that write.
    pub stages: StageMask,
    /// Its accesses.
    pub accesses: AccessMask,
}

impl OutputLastWrite {
    /// An output last written by a copy into it, left as the destination of a copy.
    pub const COPY_WRITE: Self = Self {
        layout: Layout::CopyDestination,
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
    };

    /// An output last written as a colour attachment of a render pass, left in that layout.
    pub const COLOR_WRITE: Self = Self {
        layout: Layout::ColorTarget,
        stages: StageMask::COLOR_OUTPUT,
        accesses: AccessMask::COLOR_WRITE,
    };
}

/// The final step of a present, one per path: what the caller gives `present` on the path of
/// the surface, and only that.
#[derive(Clone, Copy, Debug)]
pub enum FinalStep<'t> {
    /// On `copy`: the last write of the output, which the copy waits for.
    Copy {
        /// The last write of the output.
        last_write: OutputLastWrite,
    },
    /// On `compose`: the tape of the final pass, drawn into the acquired image.
    Compose(&'t CommandTape),
    /// On `direct`: nothing, the image rendered into the acquired image itself.
    Direct,
}

impl FinalStep<'_> {
    /// The path it is the step of.
    pub(crate) const fn path(&self) -> FinalPath {
        match self {
            Self::Copy { .. } => FinalPath::Copy,
            Self::Compose(_) => FinalPath::Compose,
            Self::Direct => FinalPath::Direct,
        }
    }
}

/// The output a present copies into the acquired image, on `copy`: its slot and its last write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CopiedOutput {
    /// The slot of the output.
    pub slot: NativeSlot,
    /// Its last write.
    pub last_write: OutputLastWrite,
}

/// The device's part of the presentation: makes a surface, and says whether the current thread
/// is the main one.
pub trait DeviceSurfaceBackend: Send + Sync {
    /// Makes the surface of `target`, lent for the call, described by `desc`, on the path
    /// `path` the layer resolved, with what the layer gives in `making`. Off the image.
    ///
    /// # Errors
    ///
    /// `gpu.invalid_description` for a format, a space, a number of images or a mode it does
    /// not announce; `gpu.path_blocked` for a path, a number of images or a mode it does not
    /// carry yet, by its name; `gpu.surface.copy_unsupported` when it refuses `copy`;
    /// `gpu.surface.window_kind_unsupported`, `gpu.surface.window_unavailable`; what the API
    /// refused.
    fn create_surface(
        &self,
        target: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
        making: SurfaceMaking,
    ) -> Result<Box<dyn SurfaceBackend>, GpuError>;

    /// Whether the current thread is the main thread of the process; `true` where the API
    /// asks no main thread.
    fn on_main_thread(&self) -> bool;
}

/// The realization's surface. `lent` is the target the surface keeps, lent to each call that
/// may reach the native surface: the realization refuses a call on a window that became
/// unavailable, where its API reads the window again after the creation.
pub trait SurfaceBackend: Send {
    /// The formats and colour spaces it announces.
    fn formats(&self) -> &[SurfaceFormat];

    /// The modes it announces.
    fn present_modes(&self) -> &[PresentMode];

    /// Asks the system again what the surface carries (its formats with their colour spaces,
    /// its modes), which `formats` and `present_modes` say from then on: off the image, at a
    /// read asked of the surface (`docs/design/gpu.md` amendment 50 (h)). A realization whose
    /// API fixes these lists for the life of a surface (a layer of Metal) keeps them: the
    /// default; one whose system may change them (a chain of Vulkan or of DXGI moved to another
    /// display, the reference set by a test) reads them again.
    ///
    /// # Errors
    ///
    /// What the API refused; `gpu.surface.window_unavailable`. The lists before are kept.
    fn reread_capabilities(&mut self, _lent: &SurfaceTarget) -> Result<(), GpuError> {
        Ok(())
    }

    /// Its size, in pixels.
    fn extent(&self) -> [u32; EXTENT_AXES];

    /// The kind of window it holds.
    fn window_kind(&self) -> WindowKind;

    /// Whether `acquire` takes its delay; false where the layer of the API bounds the wait
    /// itself. Fixed for its life: the layer reads it once, as the surface is made.
    fn takes_acquire_timeout(&self) -> bool;

    /// The bound of its cases, fixed for its life: every `ChainImage::case` is under it.
    fn case_bound(&self) -> u32;

    /// The number of images in service: right after the making, the number of the creation,
    /// which the layer notes once. Under Metal and on the reference, `configure` lowers or
    /// raises it within the number of the creation, and `recreate` keeps it.
    fn images(&self) -> u32;

    /// The mode in service: the one asked, or the one the realization chose.
    fn present_mode(&self) -> PresentMode;

    /// Acquires an image, an image held first, without acquiring another; `None` when none is
    /// free within `timeout`, counted.
    ///
    /// # Errors
    ///
    /// What the API refused; `gpu.surface.window_unavailable`.
    fn acquire(
        &mut self,
        lent: &SurfaceTarget,
        timeout: NanoDuration,
    ) -> Result<Option<ChainImage>, GpuError>;

    /// Takes back `image`, let go without a present: held, and given at the next acquisition
    /// before any new one; an image of a chain passed is retired with its chain.
    fn abandon(&mut self, image: ChainImage);

    /// Puts into `batch`, opened on the main queue, the presentation of `image`, which leaves
    /// at the submission of the batch. On `copy` (`output` is `Some` there only): before it, the
    /// cut that orders the copy after the last write of the output and changes its layout to
    /// `CopySource`, the copy of the output into `image`, then the cut that gives the output
    /// back in the layout of its last write, its stage after being the copy. A batch thrown away
    /// gives the image back, held.
    ///
    /// # Errors
    ///
    /// On `copy`: `gpu.usage_mismatch` for an output without the use of a source of copies, of
    /// another format or another count of samples, `gpu.out_of_bounds` for another size, the
    /// image held. `gpu.surface.image_stale` for an image whose size, format or path are no
    /// longer those of the chain, let go; `gpu.stale_handle` for an image of a chain passed,
    /// retired.
    fn present(
        &mut self,
        lent: &SurfaceTarget,
        batch: &mut NativeBatch,
        frame: FrameIndex,
        image: ChainImage,
        output: Option<CopiedOutput>,
        target: Option<Nanos>,
    ) -> Result<TargetTime, GpuError>;

    /// Configures the chain as `desc` says, on `path`: its generation moves on when it remakes
    /// the chain; a configuration that changes nothing the chain fixes at its making keeps the
    /// chain, its images and their layouts. Under Metal and on the reference, `desc.images` at
    /// most the number of the creation is set as the number in service, without a recreation.
    ///
    /// # Errors
    ///
    /// `gpu.invalid_description` for what it does not announce, or a number of images it does
    /// not take (under Vulkan and DXGI, another one); what the API refused.
    fn configure(
        &mut self,
        lent: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
    ) -> Result<(), GpuError>;

    /// Sets the metadata of a high dynamic range.
    ///
    /// # Errors
    ///
    /// `gpu.invalid_description` for metadata the colour space does not take.
    fn set_hdr_metadata(
        &mut self,
        lent: &SurfaceTarget,
        metadata: &HdrMetadata,
    ) -> Result<(), GpuError>;

    /// Recreates the chain at `extent` (under Metal, the size `resize_layer` set): its
    /// generation moves on, the images held or lost leave the count with the former chain.
    ///
    /// # Errors
    ///
    /// What the API refused.
    fn recreate(
        &mut self,
        lent: &SurfaceTarget,
        extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError>;

    /// Sets the size of the display layer, on the main thread, where the API has one; nothing
    /// elsewhere.
    ///
    /// # Errors
    ///
    /// `gpu.not_main_thread`.
    fn resize_layer(
        &mut self,
        lent: &SurfaceTarget,
        extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError>;

    /// The times of presentation, oldest first.
    fn presented_times(&self) -> &[PresentedTime];

    /// Its counts.
    fn counters(&self) -> SurfaceCounters;

    /// Makes a display link that wakes `sink`.
    ///
    /// # Errors
    ///
    /// `gpu.path_blocked { capability: "display_link" }` where the API has none;
    /// `gpu.surface.target_time_with_link`.
    fn display_link(
        &mut self,
        lent: &SurfaceTarget,
        desc: &DisplayLinkDesc,
        sink: DisplayLinkSink,
    ) -> Result<Box<dyn DisplayLinkBackend>, GpuError>;

    /// The newest update of the display link, if one came; `None` without a link.
    fn link_update(&mut self) -> Option<LinkUpdate>;

    /// Waits for the object of latency of the chain (DXGI): `true` signalled, `false` at the
    /// delay.
    ///
    /// # Errors
    ///
    /// `gpu.path_blocked { capability: "frame_latency_wait" }` where the API has none.
    fn wait_frame_latency(
        &mut self,
        lent: &SurfaceTarget,
        timeout: NanoDuration,
    ) -> Result<bool, GpuError>;

    /// Sets the mode, among `present_modes()`, without a recreation.
    ///
    /// # Errors
    ///
    /// `gpu.path_blocked { capability: "present_mode_change" }` where the API changes no mode
    /// so; `gpu.invalid_description` for a mode it does not announce.
    fn set_present_mode(&mut self, lent: &SurfaceTarget, mode: PresentMode)
    -> Result<(), GpuError>;
}

/// The realization's display link, set from the main thread.
pub trait DisplayLinkBackend: Send + Sync {
    /// Pauses it, or starts it again.
    ///
    /// # Errors
    ///
    /// `gpu.not_main_thread`; `gpu.surface.link_ended`.
    fn set_paused(&self, paused: bool) -> Result<(), GpuError>;

    /// Sets its latency, in images.
    ///
    /// # Errors
    ///
    /// `gpu.not_main_thread`; `gpu.surface.link_ended`; `gpu.surface.link_out_of_bounds`.
    fn set_latency(&self, frames: u8) -> Result<(), GpuError>;

    /// Sets its rates.
    ///
    /// # Errors
    ///
    /// `gpu.not_main_thread`; `gpu.surface.link_ended`; `gpu.surface.link_out_of_bounds`.
    fn set_rate_range(&self, range: FrameRateRange) -> Result<(), GpuError>;
}

#[cfg(test)]
mod tests {
    use t3dd_base::{FrameIndex, Nanos};

    use super::{
        HISTORY_SPAN, PresentMode, PresentedKind, PresentedTime, presented_history,
        presented_window, push_presented_time,
    };

    /// `PresentMode::ALL` lists every mode of presentation once, in order:
    /// the members of `PresentModes`.
    #[test]
    fn every_mode_of_presentation_is_listed() {
        t3dd_base::test_support::lists_every_variant(
            PresentMode::Fifo,
            &PresentMode::ALL,
            |mode| match mode {
                PresentMode::Fifo => Some(PresentMode::FifoLatestReady),
                PresentMode::FifoLatestReady => Some(PresentMode::Mailbox),
                PresentMode::Mailbox => Some(PresentMode::Immediate),
                PresentMode::Immediate => None,
            },
        );
    }

    /// The history keeps its window of the last times, slid back in place once its room is full,
    /// without growing, and says when it held a whole window already, the push that slides it
    /// included. Faults posed: the oldest kept instead of the newest, and the window judged after
    /// the slide (one time missed in each `window + 1`), both seen failing.
    #[test]
    fn the_history_keeps_the_last_times() {
        let window = 3;
        let mut history = presented_history(window);
        let mut overwritten = 0_u64;
        for frame in 0..20 {
            let time = PresentedTime {
                frame: FrameIndex(frame),
                at: Nanos(frame),
                kind: PresentedKind::Displayed,
            };
            let full = frame >= window as u64;
            assert_eq!(push_presented_time(&mut history, window, time), full);
            overwritten += u64::from(full);
        }
        // Every push past the first window drops one time, the slides of the room included.
        assert_eq!(overwritten, 20 - window as u64);
        assert_eq!(history.capacity(), window * HISTORY_SPAN);
        let last: Vec<u64> = presented_window(&history, window)
            .iter()
            .map(|time| time.frame.0)
            .collect();
        assert_eq!(last, [17, 18, 19]);
    }
}
