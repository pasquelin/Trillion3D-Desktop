//! The surface of Metal, on the path `copy` (`docs/design/gpu.md` §3.20, F21; amendments 16, 17
//! and 18): the layer of the boundary attached to the view of a window, its images kept in cases
//! of their own, its presentation copied into a batch of the main queue after the cut that orders
//! the copy behind the last write of the output, its display link, and its times brought to the
//! clock of the engine.
//!
//! **The paths.** `copy` only: `compose` and `direct` need the acquired image as a target, refused
//! by `gpu.path_blocked { capability: "acquired_image_target" }` (`compose` comes with
//! `metal-L2`; `direct` is never taken under Metal, whose acquisition waits).
//!
//! **The wait of an acquisition.** Without a display link, `acquire` calls `nextDrawable`, which
//! waits up to the bound of the layer, one second, when every image of the layer is taken (a
//! window covered, made small or moved to another screen keeps them): the bound is the layer's,
//! the delay of the layer above is not taken (`takes_acquire_timeout` is false), and the wait is
//! counted. With a display link, `acquire` gives the image of the newest update and never waits:
//! the way the presentation takes under Apple (§3.20, demand 2), on a thread of its own, never
//! the main thread, which runs the link.
//!
//! **The device.** The surface never keeps its device alive (P194): it holds weak references to
//! the device of the boundary and to the cases of the batches, found again only during a
//! presentation, while the layer lends the device; a presentation once the device is closed is
//! refused, the image held.

use std::collections::VecDeque;
use std::sync::{Arc, Weak};

use raw_window_handle::{HandleError, RawWindowHandle};
use t3dd_base::{FrameIndex, MonotonicClock, NanoDuration, Nanos};
use t3dd_gpu::{
    ChainImage, CopiedOutput, DeviceSurfaceBackend, DisplayLinkBackend, DisplayLinkDesc,
    DisplayLinkSink, EXTENT_AXES, FinalPath, FrameRateRange, GpuError, HdrMetadata, LinkUpdate,
    NativeBatch, OutputLastWrite, PresentMode, PresentedKind, PresentedTime, PresentedTimes,
    StageMask, SurfaceBackend, SurfaceColorSpace, SurfaceCounters, SurfaceDesc, SurfaceFormat,
    SurfaceMaking, SurfaceTarget, SurfaceWindow, TargetTime, TextureFormat, WindowKind,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, refusal};
use crate::encode_base::{Batches, pass_stages};
use crate::memory::format_of;
use crate::table::{Found, Native, ObjectTable, widen};

/// Fixed (structure): the capability a path that needs the acquired image as a target is
/// refused by, the name the layer and the reference give it.
const ACQUIRED_IMAGE_TARGET: &str = "acquired_image_target";

/// Fixed (standard): the formats and colour spaces a layer of Metal is announced with: 8-bit BGRA
/// in the two spaces of a standard range, and 16-bit float RGBA in the spaces of an extended range
/// and of a high dynamic range (the two formats a layer takes, P111; the spaces the boundary
/// makes, P191).
const LAYER_FORMATS: [SurfaceFormat; 7] = [
    SurfaceFormat {
        format: TextureFormat::Bgra8Unorm,
        color_space: SurfaceColorSpace::Srgb,
    },
    SurfaceFormat {
        format: TextureFormat::Bgra8Unorm,
        color_space: SurfaceColorSpace::DisplayP3,
    },
    SurfaceFormat {
        format: TextureFormat::Rgba16Float,
        color_space: SurfaceColorSpace::ExtendedSrgb,
    },
    SurfaceFormat {
        format: TextureFormat::Rgba16Float,
        color_space: SurfaceColorSpace::ExtendedLinearSrgb,
    },
    SurfaceFormat {
        format: TextureFormat::Rgba16Float,
        color_space: SurfaceColorSpace::DisplayP3,
    },
    SurfaceFormat {
        format: TextureFormat::Rgba16Float,
        color_space: SurfaceColorSpace::Pq,
    },
    SurfaceFormat {
        format: TextureFormat::Rgba16Float,
        color_space: SurfaceColorSpace::Hlg,
    },
];

/// Fixed (standard): the modes of a layer: waiting for the display (`displaySyncEnabled`, the
/// layer's default), and, under macOS alone, the one that does not wait.
#[cfg(target_os = "macos")]
const LAYER_MODES: [PresentMode; 2] = [PresentMode::Fifo, PresentMode::Immediate];
/// Fixed (standard): see above; elsewhere the layer has no such setting.
#[cfg(not(target_os = "macos"))]
const LAYER_MODES: [PresentMode; 1] = [PresentMode::Fifo];

/// Fixed (standard): the kind of window a surface of this system holds.
#[cfg(target_os = "macos")]
const LAYER_WINDOW: WindowKind = WindowKind::AppKit;
/// Fixed (standard): see above.
#[cfg(not(target_os = "macos"))]
const LAYER_WINDOW: WindowKind = WindowKind::UiKit;

/// Fixed (format): the nanoseconds of a second, between the clock of Core Animation, in seconds,
/// and the clock of the engine.
const NANOS_PER_SECOND: f64 = 1e9;

/// Fixed (structure): the presentations waiting for their time, per image of the layer: those kept
/// by the boundary until their time, those on their way back, and those spilled when the way back
/// was full, each bounded by the images of the layer (P149).
const PENDING_PER_IMAGE: usize = 3;

/// Fixed (structure): the history of the times is reserved at this many times its window, and slid
/// back once full, as on the reference.
const HISTORY_SPAN: usize = 2;

/// The gap between the clock of Core Animation and the clock of the engine, read once at the
/// making of the surface: both are monotonic clocks of the system, so the gap holds.
#[derive(Debug, Clone, Copy)]
struct ClockGap {
    /// The seconds of Core Animation at the origin of the clock of the engine.
    origin: f64,
}

impl ClockGap {
    /// The gap now: one reading of each clock, one after the other.
    fn read(clock: &MonotonicClock) -> Self {
        let layer = bridge::media_time();
        let engine = clock.now();
        Self {
            origin: layer - seconds_of(engine),
        }
    }

    /// An instant of Core Animation on the clock of the engine; none before its origin.
    fn engine(self, seconds: f64) -> Nanos {
        let counted = ((seconds - self.origin) * NANOS_PER_SECOND).round();
        if counted.is_nan() || counted <= 0.0 {
            Nanos(0)
        } else if counted >= u64::MAX as f64 {
            Nanos(u64::MAX)
        } else {
            Nanos(counted as u64)
        }
    }

    /// An instant of the engine on the clock of Core Animation.
    fn layer(self, at: Nanos) -> f64 {
        seconds_of(at) + self.origin
    }
}

/// An instant of the engine, in seconds.
fn seconds_of(at: Nanos) -> f64 {
    at.0 as f64 / NANOS_PER_SECOND
}

/// The cut a presentation on `copy` puts before its copy (`docs/design/gpu.md` amendment 17 line
/// 6): the copy waits for the stages of the last write of the output. Metal has no layouts, and the
/// return cut orders no change of layout: the next write of the output, a cut of the graph that
/// names the stage of the copy, covers it. None when the last write names no stage a pass of the
/// boundary covers.
fn entry_cut(last_write: OutputLastWrite) -> Option<bridge::Cut> {
    let cut = bridge::Cut {
        before: pass_stages(last_write.stages),
        after: pass_stages(StageMask::COPY),
    };
    (cut.before != bridge::PassStages::default()).then_some(cut)
}

/// The colour space of the boundary for one of the layer.
const fn space_of(space: SurfaceColorSpace) -> bridge::LayerColorSpace {
    match space {
        SurfaceColorSpace::Srgb => bridge::LayerColorSpace::Srgb,
        SurfaceColorSpace::DisplayP3 => bridge::LayerColorSpace::DisplayP3,
        SurfaceColorSpace::ExtendedSrgb => bridge::LayerColorSpace::ExtendedSrgb,
        SurfaceColorSpace::ExtendedLinearSrgb => bridge::LayerColorSpace::ExtendedLinearSrgb,
        SurfaceColorSpace::Pq => bridge::LayerColorSpace::Pq,
        SurfaceColorSpace::Hlg => bridge::LayerColorSpace::Hlg,
    }
}

/// The refusal of a path whose acquired image as a target is not written yet under Metal.
fn path_carried(path: FinalPath) -> Result<(), GpuError> {
    match path {
        FinalPath::Copy => Ok(()),
        FinalPath::Compose | FinalPath::Direct => Err(GpuError::PathBlocked {
            capability: ACQUIRED_IMAGE_TARGET,
            reason: "the acquired image as a target is not written under Metal yet",
        }),
    }
}

/// The description of the layer for `desc`, on `copy`, its mode `mode`: refused by
/// `gpu.invalid_description` for a format, a space or a mode the layer is not announced with.
fn layer_of(desc: &SurfaceDesc, mode: PresentMode) -> Result<bridge::LayerDesc, GpuError> {
    let announced = LAYER_FORMATS
        .iter()
        .any(|format| format.format == desc.format && format.color_space == desc.color_space);
    if !announced {
        return Err(GpuError::InvalidDescription {
            reason: "a format or a colour space a layer of Metal is not announced with",
        });
    }
    if !LAYER_MODES.contains(&mode) {
        return Err(GpuError::InvalidDescription {
            reason: "a mode a layer of Metal is not announced with",
        });
    }
    Ok(bridge::LayerDesc {
        format: format_of(desc.format),
        final_copy: bridge::FinalCopy::Copy,
        extended_range: desc.extended_range,
        color_space: space_of(desc.color_space),
        opaque: desc.opaque,
        images: desc.images,
        display_sync: mode != PresentMode::Immediate,
    })
}

/// The name of the kind of a handle refused, as `gpu.surface.window_kind_unsupported` says it.
const fn kind_name(handle: &RawWindowHandle) -> &'static str {
    match handle {
        RawWindowHandle::AppKit(_) => "appkit",
        RawWindowHandle::UiKit(_) => "uikit",
        RawWindowHandle::Win32(_) => "win32",
        RawWindowHandle::Xlib(_) => "xlib",
        RawWindowHandle::Xcb(_) => "xcb",
        RawWindowHandle::Wayland(_) => "wayland",
        RawWindowHandle::AndroidNdk(_) => "android_ndk",
        _ => "other",
    }
}

/// The refusal of the layer for a refusal of the boundary at the making of a surface.
fn making_refusal(
    error: bridge::BridgeError,
    device: &MetalDevice,
    kind: &'static str,
) -> GpuError {
    match error {
        bridge::BridgeError::PoolExhausted => GpuError::PoolExhausted {
            reservoir: "present_reserves",
            size: u32::try_from(device.bridge.present_reserve_places()).unwrap_or(u32::MAX),
        },
        bridge::BridgeError::WindowKindUnsupported => {
            GpuError::SurfaceWindowKindUnsupported { kind }
        }
        other => refusal(other),
    }
}

/// The window of `target`: under Metal, a layer lives in a view, so a surface off screen is
/// refused by `gpu.surface.window_kind_unsupported`, and the images of a runtime, which Metal
/// presents by another way, by `gpu.wrong_device`.
fn window_of(target: &SurfaceTarget) -> Result<&dyn SurfaceWindow, GpuError> {
    match target {
        SurfaceTarget::Window(window) => Ok(window.as_ref()),
        SurfaceTarget::Runtime(_) => Err(GpuError::WrongDevice {
            object: "images of a runtime",
        }),
        SurfaceTarget::Offscreen => {
            Err(GpuError::SurfaceWindowKindUnsupported { kind: "offscreen" })
        }
    }
}

/// The marker of the main thread, or `gpu.not_main_thread`.
fn main_thread() -> Result<bridge::MainThreadMarker, GpuError> {
    bridge::main_thread().map_err(|_| GpuError::NotMainThread { what: "a surface" })
}

impl DeviceSurfaceBackend for MetalDevice {
    fn create_surface(
        &self,
        target: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
        making: SurfaceMaking,
    ) -> Result<Box<dyn SurfaceBackend>, GpuError> {
        Ok(Box::new(MetalSurface::make(
            self, target, desc, path, making,
        )?))
    }

    fn on_main_thread(&self) -> bool {
        bridge::main_thread().is_ok()
    }
}

/// A presentation waiting for its time: the identity of its drawable and the image of the engine.
type Pending = (usize, FrameIndex);

/// A surface of Metal.
#[derive(Debug)]
pub(crate) struct MetalSurface {
    /// The surface of the boundary: its layer, its images held, its link.
    surface: bridge::BridgeSurface,
    /// The device of the boundary, never kept alive by the surface.
    bridge: Weak<bridge::BridgeDevice>,
    /// The cases of the batches of the device, never kept alive by the surface.
    batches: Weak<Batches>,
    /// The native objects of the device, where the output is found; never kept alive.
    objects: Weak<ObjectTable>,
    /// The images acquired, each in its case, until their presentation or their giving back.
    cases: Box<[Option<bridge::SurfaceImage>]>,
    /// The generation of the chain: moved on by `recreate` only.
    generation: u32,
    /// The mode in service.
    mode: PresentMode,
    /// The gap between the clocks.
    gap: ClockGap,
    /// The presentations waiting for their time, oldest first; reserved at the making.
    pending: VecDeque<Pending>,
    /// The times of the presentations on the clock of the engine: the window of the last
    /// `history_images` at its end, the vector reserved at twice that size and slid back.
    history: Vec<PresentedTime>,
    history_images: usize,
    /// The times the boundary entered, as the last reading counted them.
    entered: u64,
    /// The times said estimated.
    estimated: u64,
}

impl MetalSurface {
    /// Makes the surface of `target` on `path`, as `create_surface` does: on the main thread,
    /// the window read once.
    fn make(
        device: &MetalDevice,
        target: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
        making: SurfaceMaking,
    ) -> Result<Self, GpuError> {
        let window = window_of(target)?;
        path_carried(path)?;
        let mode = desc.present_mode.unwrap_or(PresentMode::Fifo);
        let layer = layer_of(desc, mode)?;
        let main = main_thread()?;
        let handle = window.window_handle().map_err(|error| match error {
            HandleError::Unavailable => GpuError::SurfaceWindowUnavailable,
            _ => GpuError::SurfaceWindowKindUnsupported { kind: "other" },
        })?;
        let kind = kind_name(&handle.as_raw());
        let queue = device.native_queue(device.main_queue)?;
        let times = bridge::SurfaceTimes {
            history_images: core::num::NonZeroUsize::new(widen(making.history_images.get()))
                .unwrap_or(core::num::NonZeroUsize::MIN),
            mode: match making.presented {
                PresentedTimes::Keep => bridge::PresentedTimesMode::Keep,
                PresentedTimes::Estimate => bridge::PresentedTimesMode::Estimate,
            },
        };
        let reserves = bridge::PresentReserves {
            queue,
            count: making.present_reserves,
        };
        let extent = bridge::LayerExtent {
            width: desc.extent[0],
            height: desc.extent[1],
        };
        let surface = bridge::create_surface(
            &device.bridge,
            &handle,
            &layer,
            extent,
            times,
            reserves,
            main,
        )
        .map_err(|error| making_refusal(error, device, kind))?;
        let made = widen(surface.made_images());
        let history_images = widen(making.history_images.get());
        Ok(Self {
            surface,
            bridge: Arc::downgrade(&device.bridge),
            batches: Arc::downgrade(&device.batches),
            objects: Arc::downgrade(&device.objects),
            cases: (0..made).map(|_| None).collect(),
            generation: 0,
            mode,
            gap: ClockGap::read(&making.clock),
            pending: VecDeque::with_capacity(made.saturating_mul(PENDING_PER_IMAGE)),
            history: Vec::with_capacity(history_images.saturating_mul(HISTORY_SPAN)),
            history_images,
            entered: 0,
            estimated: 0,
        })
    }

    /// Enters the times the boundary entered since the last reading, on the clock of the engine,
    /// each with the image of the engine its drawable was presented for. Cost: a read of the
    /// counts of the boundary and, per time new, a search among the presentations waiting (a
    /// few) and a write; no allocation.
    fn take_times(&mut self) {
        let Self {
            surface,
            pending,
            history,
            history_images,
            entered,
            estimated,
            gap,
            ..
        } = self;
        let overwritten = surface.counters().times_overwritten;
        let [older, newer] = surface.presented_times();
        let held = older.len() + newer.len();
        let total = (held as u64).saturating_add(overwritten);
        let fresh =
            widen(u32::try_from(total.saturating_sub(*entered)).unwrap_or(u32::MAX)).min(held);
        *entered = total;
        for time in older.iter().chain(newer).skip(held - fresh) {
            // A time of no presentation of this surface's (never: each is noted) is not entered.
            let Some(frame) = take_pending(pending, time.drawable_id) else {
                continue;
            };
            let kind = match time.kind {
                bridge::PresentedKind::Shown => PresentedKind::Displayed,
                bridge::PresentedKind::Replaced => PresentedKind::Replaced,
                bridge::PresentedKind::Estimated => {
                    *estimated += 1;
                    PresentedKind::Estimated
                }
            };
            push_time(
                history,
                *history_images,
                PresentedTime {
                    frame,
                    at: gap.engine(time.seconds),
                    kind,
                },
            );
        }
    }

    /// The image of `image`, taken out of its case: of this chain, else `gpu.stale_handle`.
    fn take_case(&mut self, image: ChainImage) -> Result<bridge::SurfaceImage, GpuError> {
        if image.generation != self.generation {
            return Err(GpuError::StaleHandle {
                object: "image of a chain passed",
            });
        }
        self.cases
            .get_mut(widen(image.case))
            .and_then(Option::take)
            .ok_or(GpuError::StaleHandle {
                object: "image not acquired",
            })
    }
}

/// The image of the engine the drawable `drawable` was presented for: the oldest presentation
/// waiting of that drawable; those before it, never presented (their batch thrown away), let go.
fn take_pending(pending: &mut VecDeque<Pending>, drawable: usize) -> Option<FrameIndex> {
    let at = pending.iter().position(|(id, _)| *id == drawable)?;
    pending.drain(..at);
    pending.pop_front().map(|(_, frame)| frame)
}

/// Notes a presentation of `drawable` for `frame`, waiting for its time: one of the same drawable
/// still waiting was never presented, and goes; full, the oldest goes. No allocation: the queue
/// never grows past the room reserved.
fn note_pending(pending: &mut VecDeque<Pending>, drawable: usize, frame: FrameIndex) {
    pending.retain(|(id, _)| *id != drawable);
    if pending.len() == pending.capacity() {
        pending.pop_front();
    }
    pending.push_back((drawable, frame));
}

/// Pushes `time` into `history`, the window of the last `window` times at its end, slid back in
/// place once the room reserved is full.
fn push_time(history: &mut Vec<PresentedTime>, window: usize, time: PresentedTime) {
    if history.len() >= window.saturating_mul(HISTORY_SPAN) {
        let keep = window.saturating_sub(1);
        let from = history.len() - keep;
        history.copy_within(from.., 0);
        history.truncate(keep);
    }
    history.push(time);
}

impl SurfaceBackend for MetalSurface {
    fn formats(&self) -> &[SurfaceFormat] {
        &LAYER_FORMATS
    }

    fn present_modes(&self) -> &[PresentMode] {
        &LAYER_MODES
    }

    fn extent(&self) -> [u32; EXTENT_AXES] {
        let extent = self.surface.extent();
        [extent.width, extent.height]
    }

    fn window_kind(&self) -> WindowKind {
        LAYER_WINDOW
    }

    fn takes_acquire_timeout(&self) -> bool {
        false
    }

    fn case_bound(&self) -> u32 {
        self.surface.made_images()
    }

    fn images(&self) -> u32 {
        self.surface.images()
    }

    fn present_mode(&self) -> PresentMode {
        self.mode
    }

    /// Without a link, `nextDrawable`, which waits up to the bound of the layer; with one, the
    /// image of the newest update, never waiting. An image held first, of this chain.
    fn acquire(
        &mut self,
        _lent: &SurfaceTarget,
        _timeout: NanoDuration,
    ) -> Result<Option<ChainImage>, GpuError> {
        let acquired = self.surface.acquire();
        self.take_times();
        let Some(image) = acquired else {
            return Ok(None);
        };
        let Some(case) = self.cases.iter().position(Option::is_none) else {
            // Never: the layer gives no more images than it has. Given back, held.
            drop(image);
            return Ok(None);
        };
        if let Some(free) = self.cases.get_mut(case) {
            *free = Some(image);
        }
        Ok(Some(ChainImage {
            case: u32::try_from(case).unwrap_or(u32::MAX),
            generation: self.generation,
        }))
    }

    fn abandon(&mut self, image: ChainImage) {
        // Let go, the image of this chain goes back to the boundary, held, and the next
        // acquisition gives it first; of a chain passed, it is retired.
        let _ = self.take_case(image);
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
        // Out of its case from here: a refusal lets it go, and it comes back held.
        let mut taken = Some(self.take_case(image)?);
        let output = output.ok_or(GpuError::InvalidDescription {
            reason: "a present on the path copy names its output",
        })?;
        let (Some(device), Some(batches), Some(objects)) = (
            self.bridge.upgrade(),
            self.batches.upgrade(),
            self.objects.upgrade(),
        ) else {
            return Err(GpuError::StaleHandle {
                object: "the device of a surface, closed",
            });
        };
        let source = match objects.find(output.slot) {
            Found::Live(held) => match held.as_deref() {
                Some(Native::Texture { slot, .. }) => *slot,
                _ => {
                    return Err(GpuError::UsageMismatch {
                        what: "an output that is not a texture",
                    });
                }
            },
            Found::OtherDevice => return Err(GpuError::WrongDevice { object: "output" }),
            Found::Stale => {
                return Err(GpuError::StaleHandle {
                    object: "output texture",
                });
            }
        };
        let at = target.map(|at| self.gap.layer(at));
        let surface = &mut self.surface;
        let presented = batches.with_open(batch, |open| {
            let image = taken.take().ok_or(bridge::BridgeError::StaleHandle)?;
            let drawable = image.drawable_id().unwrap_or_default();
            if let Some(cut) = entry_cut(output.last_write) {
                open.cut(&device, &cut)?;
            }
            open.present(&device, surface, Some(source), image, at)?;
            Ok::<usize, bridge::BridgeError>(drawable)
        })?;
        let drawable = presented.map_err(refusal)?;
        note_pending(&mut self.pending, drawable, frame);
        Ok(if target.is_some() {
            TargetTime::Kept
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
        path_carried(path)?;
        let mode = desc.present_mode.unwrap_or(self.mode);
        let layer = layer_of(desc, mode)?;
        self.surface.configure(&layer).map_err(refusal)?;
        self.mode = mode;
        Ok(())
    }

    fn set_hdr_metadata(
        &mut self,
        _lent: &SurfaceTarget,
        metadata: &HdrMetadata,
    ) -> Result<(), GpuError> {
        // The luminances of the content are not taken by Metal (§3.20).
        let metadata = match *metadata {
            HdrMetadata::Hdr10 {
                min_nits,
                max_nits,
                optical_output_scale,
                ..
            } => bridge::HdrMetadata::Hdr10 {
                min_nits,
                max_nits,
                optical_output_scale,
            },
            HdrMetadata::Hlg => bridge::HdrMetadata::Hlg,
        };
        self.surface.set_hdr_metadata(&metadata).map_err(refusal)
    }

    /// Takes the size `resize_layer` set; `extent` is not read. The images of the chain before
    /// leave their cases, retired.
    fn recreate(
        &mut self,
        _lent: &SurfaceTarget,
        _extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError> {
        self.surface.recreate();
        self.generation = self.generation.wrapping_add(1);
        for case in &mut self.cases {
            *case = None;
        }
        Ok(())
    }

    fn resize_layer(
        &mut self,
        _lent: &SurfaceTarget,
        extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError> {
        let main = main_thread()?;
        let extent = bridge::LayerExtent {
            width: extent[0],
            height: extent[1],
        };
        self.surface.resize_layer(extent, main).map_err(refusal)
    }

    fn presented_times(&self) -> &[PresentedTime] {
        let from = self.history.len().saturating_sub(self.history_images);
        self.history.get(from..).unwrap_or(&[])
    }

    fn counters(&self) -> SurfaceCounters {
        let counts = self.surface.counters();
        SurfaceCounters {
            missed_acquisitions: counts.missed,
            expired_acquisitions: counts.acquire_expired,
            last_acquire_wait: NanoDuration(counts.last_acquire_wait_ns),
            past_target_times: counts.past_times,
            link_replaced: counts.link_replaced,
            delegate_off_main: counts.delegate_off_main,
            replaced_images: counts.skipped,
            overwritten_times: counts.times_overwritten,
            estimated_times: self.estimated,
            ..SurfaceCounters::default()
        }
    }

    fn display_link(
        &mut self,
        _lent: &SurfaceTarget,
        desc: &DisplayLinkDesc,
        sink: DisplayLinkSink,
    ) -> Result<Box<dyn DisplayLinkBackend>, GpuError> {
        let main = main_thread()?;
        let control = self
            .surface
            .display_link(
                &bridge::DisplayLinkDesc {
                    latency_frames: desc.latency_frames,
                    rate: rate_of(desc.rate),
                },
                bridge::DisplayLinkSink { wake: sink.wake },
                main,
            )
            .map_err(refusal)?;
        Ok(Box::new(MetalLink(control)))
    }

    fn link_update(&mut self) -> Option<LinkUpdate> {
        let update = self.surface.link_update();
        self.take_times();
        update.map(|update| LinkUpdate {
            render_deadline: self.gap.engine(update.render_deadline),
            target_display: self.gap.engine(update.target_display),
        })
    }

    fn wait_frame_latency(
        &mut self,
        _lent: &SurfaceTarget,
        _timeout: NanoDuration,
    ) -> Result<bool, GpuError> {
        Err(GpuError::PathBlocked {
            capability: "frame_latency_wait",
            reason: "Metal has no object of latency",
        })
    }

    fn set_present_mode(
        &mut self,
        _lent: &SurfaceTarget,
        mode: PresentMode,
    ) -> Result<(), GpuError> {
        if !LAYER_MODES.contains(&mode) {
            return Err(GpuError::InvalidDescription {
                reason: "a mode a layer of Metal is not announced with",
            });
        }
        let desc = self.surface.desc();
        let layer = bridge::LayerDesc {
            display_sync: mode != PresentMode::Immediate,
            ..desc
        };
        self.surface.configure(&layer).map_err(refusal)?;
        self.mode = mode;
        Ok(())
    }
}

/// The range of rates of the boundary for one of the layer.
const fn rate_of(rate: FrameRateRange) -> bridge::FrameRateRange {
    bridge::FrameRateRange {
        minimum_hz: rate.minimum_hz,
        maximum_hz: rate.maximum_hz,
        preferred_hz: rate.preferred_hz,
    }
}

/// The settings of a display link of Metal, on the main thread.
#[derive(Debug)]
struct MetalLink(bridge::DisplayLinkControl);

impl DisplayLinkBackend for MetalLink {
    fn set_paused(&self, paused: bool) -> Result<(), GpuError> {
        self.0.set_paused(paused, main_thread()?).map_err(refusal)
    }

    fn set_latency(&self, frames: u8) -> Result<(), GpuError> {
        self.0.set_latency(frames, main_thread()?).map_err(refusal)
    }

    fn set_rate_range(&self, range: FrameRateRange) -> Result<(), GpuError> {
        self.0
            .set_rate_range(rate_of(range), main_thread()?)
            .map_err(refusal)
    }
}

#[cfg(test)]
mod tests;
