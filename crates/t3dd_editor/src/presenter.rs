//! What presents the images of the preview, through the engine's bridge to Metal
//! (`t3dd_metal_bridge`): the device and its queue, opened once for every window ([`Gpu`]); and
//! for each window ([`Presenter`]) its surface and its display link, the upload ring the composed
//! image goes through, and its thread of presentation (`handoff.rs`), which holds the surface, the
//! output image the surface copies from, and one command pool per image in flight.
//!
//! Each image: the main thread writes the composed pixels into a region of the upload ring and
//! hands the region over, never waiting; the thread of presentation, woken by the display link at
//! each update of the screen, takes the image of the update (which never waits under a link),
//! copies the region into the output image, which the batch copies into the image of the surface,
//! and presents it. Nothing is allocated and nothing waits, past the first images: a region still
//! read by the GPU is never written, a pool still read makes the thread try at the next update.
//! The images the window asks only because it is live are paced by the screen: the next is
//! composed once the one before is taken.

use crate::readout::MILLI;
use crate::settings::PresentSettings;
use core::num::{NonZeroU32, NonZeroUsize};
use core::time::Duration;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Weak};
use std::time::Instant;

use objc2_quartz_core::CACurrentMediaTime;
use raw_window_handle::HasWindowHandle;
use t3dd_metal_bridge::{
    AdapterInfo, ApiPath, BatchKind, BridgeDevice, BridgeError, BridgeSurface, BufferDesc,
    BufferToTexture, BufferUsage, CommandPool, Cut, DisplayLinkControl, DisplayLinkDesc,
    DisplayLinkSink, FinalCopy, FloorVerdict, FrameRateRange, LayerColorSpace, LayerDesc,
    LayerExtent, LinkUpdate, MainThreadMarker, MemoryKind, NativeBatch, NativeQueue, NativeSlot,
    NativeWait, OpenOptions, PassStages, PoolSizes, PresentReserves, PresentedTimesMode,
    RegionOutcome, ReleaseRefusal, ServicePoint, SpentBatch, SurfaceImage, SurfaceTimes,
    TextureDesc, TextureFormat, TextureUsage, UploadRing, Watcher, adapters, create_surface,
    main_thread, open,
};
use winit::event_loop::EventLoopProxy;
use winit::monitor::MonitorHandle;

use crate::app::Wake;
use crate::handoff::{Handoff, PresentTimes, Screen, Shown};
use t3dd_controls::canvas::pixel_count;

/// The path of Metal the device is opened on: Metal 3. Under Metal 4, the bridge has a known
/// fault, a batch opened right after the end of the one before that sometimes stops the process;
/// it is being corrected elsewhere. Metal 3 does not have it.
const API: ApiPath = ApiPath::Metal3;

/// The most images in flight a window has: as many command pools and regions of the upload ring,
/// the highest value of `editor.present.images_in_flight`, which sizes the pools of the device.
const IMAGES_IN_FLIGHT_MOST: usize = *PresentSettings::IMAGES_IN_FLIGHT_RANGE.end() as usize;

/// The format of the images of a layer: 8-bit BGRA in sRGB.
const LAYER_FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;

/// Fixed (structure): the images in flight the display link keeps, the deeper of the two a link
/// admits, so that a late image is never shown late by more than one period. Fixed, not a
/// setting: the preview reads no setting of the presentation (the setting of the images in flight
/// is the engine's presentation's, chosen while it runs, presentation.md §3.12), and its images,
/// composed on the processor, do not hold in one period at the size of a large screen.
const LINK_LATENCY_FRAMES: u8 = 2;

/// Fixed (structure): the updates of the screen in a row with nothing to present after which the
/// display link of a window pauses (its delegate, on the main thread, wakes the loop at each
/// update): two, so that an image asked within a period of the last never waits for the link to
/// start again. At rest, nothing wakes. Fixed, not a setting: it is how the preview rests, not a
/// behaviour of the engine a project chooses, and a value of one would pause the link between two
/// images of a window that is live.
const REST_UPDATES: u64 = 2;

/// The name of the thread of presentation of a window.
const PRESENT_THREAD: &str = "t3dd-editor-present";

/// The layer of a window, `opaque` or not (a window that floats lets what lies under its clear
/// pixels show, its images premultiplied): the output image copied into its images (the bridge
/// has no shader yet to compose into them).
pub(crate) const fn layer(opaque: bool) -> LayerDesc {
    LayerDesc {
        format: LAYER_FORMAT,
        final_copy: FinalCopy::Copy,
        extended_range: false,
        color_space: LayerColorSpace::Srgb,
        opaque,
        // Fixed (count): the layer's own number of images, none asked of it.
        images: None,
        // Fixed (mode): the wait for the display to show an image, the one mode of presentation
        // every system gives at the start.
        display_sync: true,
    }
}

/// The period of the screen of `window`, in milliseconds; `assumed` when it says none.
pub(crate) fn screen_period_ms(window: &winit::window::Window, assumed: f32) -> f32 {
    period_of(window.current_monitor().as_ref(), assumed)
}

/// The period of a screen at `rate_hz` images a second, in milliseconds: the one assumed from
/// `editor.present.assumed_rate_hz` when the screen gives none.
pub(crate) fn period_at(rate_hz: u32) -> f32 {
    (MILLI / f64::from(rate_hz.max(1))) as f32
}

/// The period of `monitor`, in milliseconds; `assumed` when there is none or it says none.
fn period_of(monitor: Option<&MonitorHandle>, assumed: f32) -> f32 {
    monitor
        .and_then(MonitorHandle::refresh_rate_millihertz)
        .filter(|millihertz| *millihertz > 0)
        .map_or(assumed, |millihertz| {
            (MILLI * MILLI / f64::from(millihertz)) as f32
        })
}

/// The screen a window was on last, kept so that a window moved reads the period of its screen
/// only when it changed screen, not at each step of a drag.
#[derive(Debug)]
pub(crate) struct ScreenOf(Option<MonitorHandle>, f32);

impl ScreenOf {
    /// The screen `window` is on now; `assumed`, the period when a screen gives none.
    pub(crate) fn of(window: &winit::window::Window, assumed: f32) -> Self {
        Self(window.current_monitor(), assumed)
    }

    /// Takes `assumed` as the period of a screen that gives none, from now on.
    pub(crate) fn set_assumed(&mut self, assumed: f32) {
        self.1 = assumed;
    }

    /// The period of the screen `window` is on, in milliseconds, when it is another than the one
    /// kept, which it becomes; none on the same screen.
    ///
    /// Cost: the screen of the window asked of the system and compared; its period read only on
    /// another screen.
    pub(crate) fn changed(&mut self, window: &winit::window::Window) -> Option<f32> {
        let monitor = window.current_monitor();
        if monitor == self.0 {
            return None;
        }
        let period_ms = period_of(monitor.as_ref(), self.1);
        self.0 = monitor;
        Some(period_ms)
    }
}

/// The range of rates asked of the display link of a window on a screen of period `period_ms`:
/// the rate of the screen, so that the window follows every update of it, never half of them.
fn link_rate(period_ms: f32) -> FrameRateRange {
    let rate_hz = (MILLI / f64::from(period_ms)) as f32;
    FrameRateRange {
        minimum_hz: rate_hz,
        maximum_hz: rate_hz,
        preferred_hz: Some(rate_hz),
    }
}

/// Fixed (format): the bytes of a pixel of the layer's format.
pub(crate) const PIXEL_BYTES: usize = 4;

/// Fixed (structure): the places of the history of the times of presentation of the surface.
const PRESENTED_HISTORY: NonZeroUsize = match NonZeroUsize::new(128) {
    Some(places) => places,
    None => NonZeroUsize::MIN,
};

/// The native queues of the device: one.
const QUEUES: NonZeroUsize = NonZeroUsize::MIN;

/// Fixed (structure): the ring of snapshots of the epochs of the device.
const EPOCH_SNAPSHOTS: NonZeroUsize = match NonZeroUsize::new(8) {
    Some(snapshots) => snapshots,
    None => NonZeroUsize::MIN,
};

/// Fixed (structure): the windows that present at once, at most, all through the one device: the
/// main one, its three floating windows (a list, its submenu, a bubble), the palette of colours,
/// the settings, a window of each kind of the editor, and each panel apart in a window of its own.
const WINDOWS_AT_MOST: usize =
    1 + 3 + 1 + 1 + crate::session::WINDOW_KINDS + crate::session::PANEL_COUNT;

/// Fixed (structure): the most buffers alive at once: the upload ring of each window that presents, and as many let
/// go while the GPU still reads them (a window grown past its ring, which grows by doubling).
const MAX_BUFFERS: usize = 2 * WINDOWS_AT_MOST;

/// Fixed (structure): the most textures alive at once: the output image, and those of sizes passed, given back
/// once the GPU is done with them (a window resized by hand makes many).
const MAX_TEXTURES: usize = 256;

/// Fixed (structure): the heaps: none used, one reserved.
const MAX_HEAPS: usize = 1;

/// Fixed (structure): the slots of a chunk of the table of the native objects: the default of the
/// bridge's setting (1 024), more than the objects of the preview, so that the table makes one
/// chunk only.
const TABLE_CHUNK_SLOTS: NonZeroUsize = match NonZeroUsize::new(1024) {
    Some(slots) => slots,
    None => NonZeroUsize::MIN,
};

/// Fixed (structure): the cases of the table of resources: none used, a few reserved.
const TABLE_CASES: usize = 16;

/// The bytes of the neutral buffer of the table of resources.
const NEUTRAL_BUFFER_BYTES: u64 = 1 << 16;

/// Fixed (structure): the readback slots of the device: none used, one reserved, of a few bytes.
const READBACK_SLOTS: usize = 1;

/// Fixed (structure): the bytes of a readback slot.
const READBACK_SLOT_BYTES: u64 = 256;

/// Fixed (structure): the rings of readback slots: the one of the opening.
const READBACK_RINGS: usize = 1;

/// The sleep of the end of the device between two looks at the GPU.
const CLOSE_STEP: Duration = Duration::from_millis(1);

/// Fixed (count): the reserves of presentation each surface brings to the background reservoir
/// of its queue, the fewest the bridge takes: the preview presents from its own pools.
const PRESENT_RESERVES: NonZeroU32 = NonZeroU32::MIN;

/// The reservoirs of command pools of the bridge: the smallest; the preview makes its own pools.
/// The bound of the pools of the queue counts every pool that may live on it at once, so that no
/// path of Metal refuses one: the growth of the reservoirs, (spare + background) × growth factor;
/// the reserves of presentation of every window that presents at once; and the pools each of
/// those windows makes, one per image in flight.
const POOLS: PoolSizes = {
    let smallest = NonZeroUsize::MIN;
    let reservoirs = (smallest.get() + smallest.get()) * smallest.get();
    let per_window = PRESENT_RESERVES.get() as usize + IMAGES_IN_FLIGHT_MOST;
    PoolSizes {
        spare: smallest,
        background: smallest,
        max_growth_factor: smallest,
        max_per_queue: match NonZeroUsize::new(reservoirs + WINDOWS_AT_MOST * per_window) {
            Some(bound) => bound,
            None => NonZeroUsize::MIN,
        },
    }
};

/// The cut between two copies that touch the same image: the copy of the image before (and of
/// the batches before) finishes before the next one begins.
const COPY_AFTER_COPY: Cut = Cut {
    before: PassStages::COPY,
    after: PassStages::COPY,
};

/// What lets an object of the device go from any thread: retired on the device, then given to
/// the service point of [`Gpu`], which gives it back once the GPU is done with it.
#[derive(Debug, Clone)]
struct Retirer {
    device: Weak<BridgeDevice>,
    retired: Sender<NativeSlot>,
}

impl Retirer {
    /// Lets `slot` go; nothing once the device is ended.
    fn retire(&self, slot: NativeSlot) -> Result<(), String> {
        let Some(device) = self.device.upgrade() else {
            return Ok(());
        };
        device
            .retire(slot)
            .map_err(|error| refused("an object let go", error))?;
        // The service point gone, the device ends with what it holds.
        let _ = self.retired.send(slot);
        Ok(())
    }
}

/// An upload ring a window writes its images into, shared by the main thread, which writes, and
/// its thread of presentation, which reads: let go once neither holds a region of it.
#[derive(Debug)]
struct SharedRing {
    ring: UploadRing,
    retirer: Retirer,
}

impl Drop for SharedRing {
    /// Its last region given back: let go, given back by the device once the GPU is done with it.
    fn drop(&mut self) {
        let _ = self.retirer.retire(self.ring.slot());
    }
}

/// A region of the upload ring of a window: where the main thread writes an image, handed over
/// to the thread of presentation, given back once presented or replaced.
#[derive(Debug)]
pub(crate) struct Region {
    ring: Arc<SharedRing>,
    index: usize,
    /// The value of the last submission that read it; zero before.
    after: u64,
    /// Where the image written starts, in bytes.
    offset: u64,
}

/// The device every window presents through, opened once: its queue, and the objects the
/// windows let go, given back once the GPU is done with them. It ends after every [`Presenter`].
#[derive(Debug)]
pub(crate) struct Gpu {
    /// Shared with the threads of presentation, which hold it only while they present.
    device: Arc<BridgeDevice>,
    service: ServicePoint,
    /// The watcher of its queues, kept for the life of the device.
    _watcher: Watcher,
    queue: NativeQueue,
    /// Objects let go, given back once the GPU is done with them.
    retiring: Vec<NativeSlot>,
    /// The way objects let go on other threads come to the service point.
    retired: Sender<NativeSlot>,
    retired_in: Receiver<NativeSlot>,
    /// What wakes the loop of the main thread.
    wake: EventLoopProxy<Wake>,
    /// The images in flight of each window (`editor.present.images_in_flight`): as many command
    /// pools and regions of its upload ring.
    images: usize,
    /// The period of a screen that gives none, in milliseconds (`editor.present.assumed_rate_hz`).
    pub(crate) assumed_period_ms: f32,
    /// How long before the deadline of rendering of an update a thread of presentation stops
    /// taking an image into it (`editor.present.display_margin_ms`).
    display_margin: Duration,
    /// The sendings again an update read past its deadline still gets, the queue busy
    /// (`editor.present.late_busy_retries`).
    late_retries: u32,
}

impl Gpu {
    /// The device of `adapter`, on the path [`API`], and its queue; `wake` wakes the loop of the
    /// main thread for the threads of presentation; each window has `images` images in flight,
    /// one at least, [`IMAGES_IN_FLIGHT_MOST`] at most; an update read past its deadline still
    /// gets `late_retries` sendings again, the queue busy. Off the images.
    pub(crate) fn open(
        adapter: &AdapterInfo,
        wake: EventLoopProxy<Wake>,
        (images, assumed_period_ms, late_retries): (usize, f32, u32),
        (display_margin, close_wait): (Duration, Duration),
    ) -> Result<Self, String> {
        let opened = open_device(adapter, close_wait)?;
        let queue = opened
            .device
            .queue(0)
            .map_err(|error| refused("the queue", error))?;
        let (retired, retired_in) = channel();
        Ok(Self {
            device: Arc::new(opened.device),
            service: opened.service,
            _watcher: opened.watcher,
            queue,
            retiring: Vec::with_capacity(MAX_TEXTURES),
            retired,
            retired_in,
            wake,
            images: images.clamp(1, IMAGES_IN_FLIGHT_MOST),
            assumed_period_ms,
            display_margin,
            late_retries,
        })
    }

    /// The path of Metal the device is opened on.
    pub(crate) fn api(&self) -> ApiPath {
        self.device.api()
    }

    /// What lets an object of the device go from a thread of presentation.
    fn retirer(&self) -> Retirer {
        Retirer {
            device: Arc::downgrade(&self.device),
            retired: self.retired.clone(),
        }
    }

    /// The service point of the device; what was let go is given back once the GPU is done
    /// with it.
    fn service(&mut self) -> Result<(), String> {
        while let Ok(slot) = self.retired_in.try_recv() {
            self.retiring.push(slot);
        }
        let device = &*self.device;
        self.service
            .service(device)
            .map_err(|error| format!("the service point of the device: {error:?}"))?;
        let service = &mut self.service;
        self.retiring.retain(|slot| {
            matches!(
                service.release(device, *slot),
                Err(ReleaseRefusal::NotYet(_))
            )
        });
        Ok(())
    }
}

/// The adapter the preview opens: one at the floor of the engine that drives a screen, the
/// integrated one last.
pub(crate) fn choose_adapter() -> Result<AdapterInfo, String> {
    adapters()
        .into_iter()
        .filter(|adapter| adapter.floor == FloorVerdict::Meets)
        .min_by_key(|adapter| (adapter.headless, adapter.low_power))
        .ok_or_else(|| {
            "no graphics adapter of this machine meets the floor of the engine".to_owned()
        })
}

/// The device opened on `adapter`, on the path [`API`].
/// `close_wait`, how long its end waits for the GPU (`editor.present.close_wait_ms`).
fn open_device(
    adapter: &AdapterInfo,
    close_wait: Duration,
) -> Result<t3dd_metal_bridge::OpenedDevice, String> {
    let options = OpenOptions {
        api: API,
        queues: QUEUES,
        max_buffers: MAX_BUFFERS,
        max_textures: MAX_TEXTURES,
        max_pipelines: 0,
        max_accels: 0,
        max_heaps: MAX_HEAPS,
        table_chunk_slots: TABLE_CHUNK_SLOTS,
        close_wait,
        close_step: CLOSE_STEP,
        snapshots: EPOCH_SNAPSHOTS,
        table_cases: TABLE_CASES,
        neutral_buffer_bytes: NEUTRAL_BUFFER_BYTES,
        readback_slots: READBACK_SLOTS,
        max_rings: READBACK_RINGS,
        readback_slot_bytes: READBACK_SLOT_BYTES,
        pools: POOLS,
    };
    open(adapter.registry_id, &options).map_err(|error| refused("the device opens", error))
}

/// The message of a refusal of the bridge.
fn refused(what: &str, error: BridgeError) -> String {
    format!("{what}: refused by the bridge ({error})")
}

/// The pixels of an image of `extent`.
fn image_pixels(extent: LayerExtent) -> usize {
    pixel_count(extent.width, extent.height)
}

/// The bytes of an image of `extent`.
pub(crate) fn image_bytes(extent: LayerExtent) -> usize {
    image_pixels(extent) * PIXEL_BYTES
}

/// What presents the images of one window, through the device of [`Gpu`]: the main thread's side.
#[derive(Debug)]
pub(crate) struct Presenter {
    /// First, so that its thread ends, and its surface with it, before the window.
    handoff: Handoff<WindowScreen>,
    /// The size of the images the main thread composes: the one asked of the surface last.
    extent: LayerExtent,
    /// The size the layer of the surface took last: the one asked, once the surface lent came
    /// back.
    taken: LayerExtent,
    /// The ring images are written into now.
    ring: Arc<SharedRing>,
    /// Its regions on this side, free.
    free: Vec<Region>,
    /// A region opened, for the next image.
    opened: Option<Region>,
    /// What lets a ring go, for the ring this side makes.
    retirer: Retirer,
    /// The settings of its display link, on the main thread.
    link: DisplayLinkControl,
    /// The range of rates asked of its link: that of the screen of the window.
    rate: FrameRateRange,
    /// Whether its link is paused, the window at rest.
    paused: bool,
    /// Its images in flight: the regions of its ring.
    images: usize,
    /// The period of a screen that gives none, in milliseconds, as its device was told.
    assumed_period_ms: f32,
}

impl Presenter {
    /// The presenter of `window`, its images of `extent` pixels; its upload ring holds images of
    /// `largest_pixels` pixels without being made again; its `layer` ([`layer`]); its display
    /// link at the rate of the screen of the window, waking its thread of presentation. On the
    /// main thread. Off the images: it makes a thread, a surface, a ring and pools.
    pub(crate) fn new(
        gpu: &mut Gpu,
        window: &winit::window::Window,
        (extent, largest_pixels): (LayerExtent, usize),
        layer: &LayerDesc,
        main: MainThreadMarker,
    ) -> Result<Self, String> {
        let proxy = gpu.wake.clone();
        let wake = Box::new(move || {
            // A loop already ended wakes for nothing.
            let _ = proxy.send_event(Wake::Presentation);
        });
        // The regions of a window alive at once: those of its ring, and as many of the ring before
        // a growth, given back by the thread after it.
        let images = gpu.images;
        let mut handoff = Handoff::spawn(
            PRESENT_THREAD,
            (
                images.saturating_mul(crate::numbers::TWICE_USIZE),
                gpu.late_retries,
            ),
            wake,
        )?;
        let times = SurfaceTimes {
            history_images: PRESENTED_HISTORY,
            mode: PresentedTimesMode::Keep,
        };
        let queue = gpu.queue;
        let device = &*gpu.device;
        let reserves = PresentReserves {
            queue,
            count: PRESENT_RESERVES,
        };
        let handle = window
            .window_handle()
            .map_err(|error| format!("the handle of a window: {error}"))?;
        let mut surface = create_surface(device, &handle, layer, extent, times, reserves, main)
            .map_err(|error| refused("the surface of the window", error))?;
        let rate = link_rate(screen_period_ms(window, gpu.assumed_period_ms));
        // The link lives with the surface; only paused at rest, and started again.
        let link = surface
            .display_link(
                &DisplayLinkDesc {
                    latency_frames: LINK_LATENCY_FRAMES,
                    rate,
                },
                DisplayLinkSink {
                    wake: handoff.thread(),
                },
                main,
            )
            .map_err(|error| refused("the display link of the window", error))?;
        let retirer = gpu.retirer();
        let ring = new_ring(
            device,
            (largest_pixels.max(image_pixels(extent)), images),
            &retirer,
        )?;
        let taken = surface.extent();
        let output = new_output(device, taken)?;
        let pools = (0..images)
            .map(|_| {
                device
                    .create_pool(queue)
                    .map_err(|error| refused("a command pool", error))
            })
            .collect::<Result<Box<[_]>, _>>()?;
        handoff.start(WindowScreen {
            device: Arc::downgrade(&gpu.device),
            surface: Some(surface),
            output,
            retirer: retirer.clone(),
            pools,
            next: 0,
            batches: Vec::with_capacity(1),
            spent: Vec::with_capacity(1),
            margin: gpu.display_margin,
            acquired_in: Duration::ZERO,
        })?;
        gpu.service()?;
        let mut presenter = Self {
            handoff,
            extent: taken,
            taken,
            free: Vec::with_capacity(images),
            images,
            assumed_period_ms: gpu.assumed_period_ms,
            ring,
            opened: None,
            retirer,
            link,
            rate,
            paused: false,
        };
        presenter.fill_regions();
        Ok(presenter)
    }

    /// The period of a screen that gives none, in milliseconds (`editor.present.assumed_rate_hz`).
    pub(crate) fn assumed_period_ms(&self) -> f32 {
        self.assumed_period_ms
    }

    /// Takes `period_ms` as the period of a screen that gives none, from now on
    /// (`editor.present.assumed_rate_hz` written).
    pub(crate) fn set_assumed_period_ms(&mut self, period_ms: f32) {
        self.assumed_period_ms = period_ms;
    }

    /// The regions of its ring, all free on this side.
    fn fill_regions(&mut self) {
        self.free.clear();
        self.opened = None;
        self.free.extend((0..self.images).map(|index| Region {
            ring: Arc::clone(&self.ring),
            index,
            after: 0,
            offset: 0,
        }));
    }

    /// Its window closes: its thread ends, its surface with it, here; its output image and its
    /// ring are let go, given back by the device once the GPU is done with them. Off the images:
    /// it waits for its thread to end its turn.
    pub(crate) fn close(self, gpu: &mut Gpu) -> Result<(), String> {
        let Self {
            handoff,
            ring,
            free,
            opened,
            ..
        } = self;
        let screen = handoff.finish()?;
        // Its regions let go, then its ring with the last of them, before the service point.
        drop((free, opened, ring));
        if let Some(screen) = screen {
            screen.retirer.retire(screen.output)?;
        }
        gpu.service()
    }

    /// The size of the images it presents, in pixels: the one asked last.
    pub(crate) fn extent(&self) -> LayerExtent {
        self.extent
    }

    /// The size the layer of its surface took last, in pixels: behind the one asked while the
    /// surface is lent for it.
    pub(crate) fn taken(&self) -> LayerExtent {
        self.taken
    }

    /// Follows the screen of its window, of period `period_ms`: its link asked the rate of that
    /// screen when it changed (a window moved to another screen, a screen whose rate changed), so
    /// that it never runs at the rate of the screen it opened on. On the main thread.
    ///
    /// Cost: one comparison; when the rate changed, one message to the link.
    pub(crate) fn follow_screen(
        &mut self,
        period_ms: f32,
        main: MainThreadMarker,
    ) -> Result<(), String> {
        let Some(rate) = rate_change(self.rate, period_ms) else {
            return Ok(());
        };
        self.link
            .set_rate_range(rate, main)
            .map_err(|error| refused("the rate of the display link", error))?;
        self.rate = rate;
        Ok(())
    }

    /// Asks the images of the surface at `extent` pixels, after a change of the size or of the
    /// density of the window: the surface lent by its thread, its layer set by [`Self::follow`];
    /// the upload ring made again here if it is too small (grown up to the pixels of the
    /// `screen` the window is on, see [`ring_grown`]). Never waits; off the image when the ring
    /// grows: it allocates.
    pub(crate) fn resize(
        &mut self,
        gpu: &mut Gpu,
        (extent, screen): (LayerExtent, Option<usize>),
    ) -> Result<(), String> {
        self.extent = extent;
        self.handoff.ask_lend();
        if let Some(pixels) =
            ring_grown(self.ring.ring.region_bytes(), image_pixels(extent), screen)
        {
            // The regions of the ring before, given back by the thread, are let go with it.
            self.ring = new_ring(&gpu.device, (pixels, self.images), &self.retirer)?;
            self.fill_regions();
        }
        gpu.service()
    }

    /// Follows its thread, never waiting, on the main thread: its failure, if it failed; its
    /// surface lent, set to the size asked, with an output image of that size, then sent back,
    /// and the service point that makes the output image resident.
    ///
    /// Cost: two receives; for the surface lent, its layer set, one send, and, at a new size, an
    /// output image made and one service point. No allocation but the output image.
    pub(crate) fn follow(&mut self, gpu: &mut Gpu, main: MainThreadMarker) -> Result<(), String> {
        let extent = self.extent;
        let retirer = &self.retirer;
        let mut made = None;
        self.handoff.follow(|lent| {
            if lent.surface.extent() != extent {
                lent.surface
                    .resize_layer(extent, main)
                    .map_err(|error| refused("the size of the layer", error))?;
                lent.surface.recreate();
                let taken = lent.surface.extent();
                let output = new_output(&gpu.device, taken)?;
                // Resident before the surface goes back: the thread copies into it at once. Refused,
                // the output image, never given to the surface, is let go before the failure.
                if let Err(error) = gpu.service() {
                    return Err(match retirer.retire(output) {
                        Ok(()) => error,
                        Err(also) => format!("{error}; {also}"),
                    });
                }
                lent.output = Some(output);
                made = Some(taken);
            }
            Ok(())
        })?;
        // At rest, the link pauses: its delegate no longer wakes the loop.
        if !self.paused && self.handoff.at_rest(REST_UPDATES) {
            self.link
                .set_paused(true, main)
                .map_err(|error| refused("the pause of the display link", error))?;
            self.paused = true;
        }
        // The size the layer took: the next images are composed at it.
        if let Some(taken) = made {
            self.extent = taken;
            self.taken = taken;
        }
        Ok(())
    }

    /// Starts its link again if it is paused: an image is asked. On the main thread.
    fn wake_link(&mut self) -> Result<(), String> {
        if self.paused {
            let main = main_thread().map_err(|error| refused("the main thread", error))?;
            self.link
                .set_paused(false, main)
                .map_err(|error| refused("the start of the display link", error))?;
            self.paused = false;
            self.handoff.leave_rest();
        }
        Ok(())
    }

    /// Whether an image can be handed over now: a region of the ring free and no longer read by
    /// the GPU, and, `paced`, none handed over still waiting for the screen (images then follow
    /// the rate of the screen). When not, the loop is woken when it can (an image given back, or
    /// the next update of the screen); a refusal of the bridge is told by [`Self::present`]. Asked
    /// only when an image is: the link starts again if it rested.
    ///
    /// Cost: a few atomic reads and receives; a region opened; one message to the link when it
    /// rested. No allocation.
    pub(crate) fn ready(&mut self, gpu: &Gpu, paced: bool) -> bool {
        // An image is asked: the link that wakes the loop runs, if it rested. A refusal is told by
        // `present`, which starts it too.
        if self.wake_link().is_err() {
            return true;
        }
        let ready = |presenter: &mut Self| {
            presenter.open_region(gpu).unwrap_or(true) && !(paced && presenter.handoff.waiting())
        };
        if ready(self) {
            return true;
        }
        self.handoff.ask_wake();
        ready(self)
    }

    /// Whether a region is opened for the next image: one given back first, of the ring of now (one
    /// of a ring before is let go), then the first free one the GPU no longer reads.
    fn open_region(&mut self, gpu: &Gpu) -> Result<bool, String> {
        while let Some(region) = self.handoff.given_back() {
            if Arc::ptr_eq(&region.ring, &self.ring) {
                self.free.push(region);
            }
        }
        if self.opened.is_some() {
            return Ok(true);
        }
        for at in 0..self.free.len() {
            let region = &self.free[at];
            // A value of zero, never submitted, is reached: the region opens empty all the same.
            let after = Some(NativeWait {
                queue: gpu.queue,
                value: region.after,
            });
            let outcome = region
                .ring
                .ring
                .begin_region(&gpu.device, region.index, after)
                .map_err(|error| refused("a region of the upload ring", error))?;
            if outcome == RegionOutcome::Opened {
                self.opened = Some(self.free.swap_remove(at));
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Hands `pixels` over, an image of the size asked in the layer's format, rows packed: written
    /// into a region of the ring; true. False when no region is free yet ([`Self::ready`]): the
    /// loop is woken when one is.
    ///
    /// Cost: one service point of the device; one copy of the pixels into the upload ring; one
    /// send. No allocation, no wait.
    pub(crate) fn present(&mut self, gpu: &mut Gpu, pixels: &[u8]) -> Result<bool, String> {
        gpu.service()?;
        let extent = self.extent;
        if pixels.len() != image_bytes(extent) {
            return Err(format!(
                "an image of {} bytes for a surface of {}x{} pixels",
                pixels.len(),
                extent.width,
                extent.height
            ));
        }
        if !self.open_region(gpu)? {
            self.handoff.ask_wake();
            return Ok(false);
        }
        let Some(mut region) = self.opened.take() else {
            return Ok(false);
        };
        let mut slice = region
            .ring
            .ring
            .upload_slice(region.index, pixels.len())
            .map_err(|refusal| {
                format!(
                    "a slice of the upload ring: refused ({}, {refusal:?})",
                    refusal.code()
                )
            })?;
        slice.bytes().write_copy_of_slice(pixels);
        region.offset = slice.offset();
        drop(slice);
        self.handoff.post(region, extent)?;
        self.wake_link()?;
        Ok(true)
    }

    /// What its thread of presentation measured so far.
    pub(crate) fn times(&self) -> PresentTimes {
        self.handoff.times()
    }
}

/// The surface a thread of presentation lends the main thread for the size of its layer, and the
/// output image of that size the main thread makes for it (none when the size did not change).
#[derive(Debug)]
pub(crate) struct LentSurface {
    surface: BridgeSurface,
    output: Option<NativeSlot>,
}

/// What the thread of presentation of a window holds: its surface, the output image the
/// surface copies from, one command pool per image in flight.
#[derive(Debug)]
struct WindowScreen {
    /// Held only while it presents: the surface never keeps the device.
    device: Weak<BridgeDevice>,
    /// None while lent to the main thread.
    surface: Option<BridgeSurface>,
    output: NativeSlot,
    retirer: Retirer,
    pools: Box<[CommandPool]>,
    next: usize,
    batches: Vec<NativeBatch>,
    spent: Vec<SpentBatch>,
    /// How long before the deadline of rendering of an update it stops taking an image into it.
    margin: Duration,
    /// How long taking the image of the screen took for the batch in `batches`, kept while the
    /// queue is busy.
    acquired_in: Duration,
}

impl Screen for WindowScreen {
    type Image = Region;
    type Lent = LentSurface;

    /// The deadline of rendering of the update, brought from the clock of Core Animation to the
    /// thread's, less `margin` (`editor.present.display_margin_ms`) ([`taken_until`]).
    ///
    /// Cost: the update read; one read of each clock. No allocation.
    fn updated(&mut self) -> Option<Instant> {
        let update = self.surface.as_mut()?.link_update()?;
        Some(taken_until(
            &update,
            CACurrentMediaTime(),
            Instant::now(),
            self.margin,
        ))
    }

    fn extent(&self) -> Option<LayerExtent> {
        self.surface.as_ref().map(BridgeSurface::extent)
    }

    /// The queue busy (`gpu.queue_busy`, another window submitting at the same moment), the batch
    /// is kept and [`Shown::Busy`] said: the thread sends it again (editeur.md, amendment 5).
    ///
    /// Cost: one look at the output image; one batch opened; the image of the update taken, never
    /// waiting under the link; two copies and a presentation encoded; one submission
    /// ([`Self::submit`]). No allocation.
    fn show(&mut self, region: &mut Region) -> Result<Shown, String> {
        let Some(device) = self.device.upgrade() else {
            return Err("the device ended before its window".to_owned());
        };
        let Some(surface) = self.surface.as_mut() else {
            return Ok(Shown::Later);
        };
        let ready = device
            .is_ready(self.output)
            .map_err(|error| refused("the output image", error))?;
        if !ready {
            return Ok(Shown::Later);
        }
        let pool = &mut self.pools[self.next];
        let mut batch = match device.open_batch(pool, BatchKind::Frame) {
            Ok(batch) => batch,
            Err(BridgeError::PoolBusy) => return Ok(Shown::Later),
            Err(error) => return Err(refused("a batch", error)),
        };
        let asked = Instant::now();
        let Some(image) = surface.acquire() else {
            let acquired_in = asked.elapsed();
            let _ = pool.discard(batch);
            return Ok(Shown::NoImage { acquired_in });
        };
        let acquired_in = asked.elapsed();
        let extent = surface.extent();
        let copy = BufferToTexture {
            source: region.ring.ring.slot(),
            source_offset: region.offset,
            bytes_per_row: (extent.width as usize * PIXEL_BYTES) as u64,
            destination: self.output,
            origin: [0, 0],
            extent: [extent.width, extent.height],
        };
        if let Err(error) = encode(&device, &mut batch, surface, &copy, image) {
            let _ = pool.discard(batch);
            return Err(refused("the commands of the image", error));
        }
        self.batches.push(batch);
        self.acquired_in = acquired_in;
        self.submit(&device, region)
    }

    /// Submits again the batch the busy queue refused, kept as it was made.
    ///
    /// Cost: one submission. No allocation.
    fn send_again(&mut self, region: &mut Region) -> Result<Shown, String> {
        let Some(device) = self.device.upgrade() else {
            return Err("the device ended before its window".to_owned());
        };
        if self.batches.is_empty() {
            return Err("no batch kept to send again".to_owned());
        }
        self.submit(&device, region)
    }

    /// The batch the busy queue refused thrown away, its image back to the surface, held; then
    /// the images the surface holds let go ([`let_go_held_images`]), so that the next update
    /// presents into its own image, never into this one, whose time is past. The images let go.
    ///
    /// Cost: one batch thrown away; the images held let go. No allocation.
    fn put_off(&mut self) -> u32 {
        let pool = &mut self.pools[self.next];
        // Thrown away as on any refusal: a batch of its own pool is never refused.
        for batch in self.batches.drain(..) {
            let _ = pool.discard(batch);
        }
        self.surface.as_mut().map_or(0, let_go_held_images)
    }

    fn lend(&mut self) -> Option<LentSurface> {
        self.surface.take().map(|surface| LentSurface {
            surface,
            output: None,
        })
    }

    /// The output image the main thread made for a new size replaces the one before, let go; the
    /// surface made at that size let go the image of its last update.
    fn take_back(&mut self, lent: LentSurface) -> Result<bool, String> {
        self.surface = Some(lent.surface);
        match lent.output {
            Some(output) => {
                let before = core::mem::replace(&mut self.output, output);
                self.retirer.retire(before)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }
}

impl WindowScreen {
    /// Submits the batch made for `region`: on its acceptance, `region` notes the value of the
    /// submission and the parts of the batch go back to its pool, the next pool turned to; the
    /// queue busy, the batch is kept, untouched by the refusal, for [`Screen::send_again`] or
    /// [`Screen::put_off`]; any other refusal throws it away, a fault.
    ///
    /// Cost: one submission; for each part spent, one return to its pool. No allocation.
    fn submit(&mut self, device: &BridgeDevice, region: &mut Region) -> Result<Shown, String> {
        let pool = &mut self.pools[self.next];
        match device.submit(&mut self.batches, &[], &mut self.spent) {
            Ok(value) => region.after = value,
            Err(BridgeError::QueueBusy) => return Ok(Shown::Busy),
            Err(error) => {
                // Thrown away, the image of the update goes back to the surface, held.
                for batch in self.batches.drain(..) {
                    let _ = pool.discard(batch);
                }
                return Err(refused("the submission", error));
            }
        }
        while let Some(spent) = self.spent.pop() {
            pool.recycle(spent)
                .map_err(|error| refused("the parts of a batch back to their pool", error))?;
        }
        self.next = (self.next + 1) % self.pools.len();
        Ok(Shown::Presented {
            acquired_in: self.acquired_in,
        })
    }
}

/// Lets go the images `surface` holds, acquired and not presented, and gives how many: the one
/// place the preview does it, after an image put off by a busy queue (editeur.md, amendment 5,
/// point 4). The image of the newest update, the updates waiting and the generation of the
/// surface are kept. The bridge has no call yet that lets go the held images alone (a recreation
/// of the surface lets go the updates waiting with them, uncounted): until it has one, none is
/// let go here, and the next acquisition takes the image held again (P150 of gpu.md).
fn let_go_held_images(_surface: &mut BridgeSurface) -> u32 {
    0
}

/// The commands of one image: the upload copied into the output image, then the output image
/// copied into the image of the surface, presented. Each copy waits for the copies before it
/// that touch the same image (the resources of the bridge are not tracked by the driver).
fn encode(
    device: &BridgeDevice,
    batch: &mut NativeBatch,
    surface: &mut BridgeSurface,
    copy: &BufferToTexture,
    image: SurfaceImage,
) -> Result<(), BridgeError> {
    batch.cut(device, &COPY_AFTER_COPY)?;
    batch.copy_buffer_to_texture(device, copy)?;
    batch.cut(device, &COPY_AFTER_COPY)?;
    batch.present(device, surface, Some(copy.destination), image, None)
}

/// Until when the image of `update` takes an image handed over, on the clock of `now`, the clock of
/// Core Animation reading `media_now` at the same moment: its deadline of rendering (the time
/// the system gives to have the image rendered, presentation.md §3.12, E), less `margin`
/// (`editor.present.display_margin_ms`); not the time it expects the image to show, a period
/// later, by which an image presented would show a period late. `now` itself when the deadline is
/// past.
fn taken_until(update: &LinkUpdate, media_now: f64, now: Instant, margin: Duration) -> Instant {
    let left = Duration::try_from_secs_f64(update.render_deadline - media_now)
        .unwrap_or(Duration::ZERO)
        .saturating_sub(margin);
    now.checked_add(left).unwrap_or(now)
}

/// The range of rates a link that asked `kept` asks on a screen of period `period_ms`; none when
/// it is the same.
fn rate_change(kept: FrameRateRange, period_ms: f32) -> Option<FrameRateRange> {
    let rate = link_rate(period_ms);
    (rate != kept).then_some(rate)
}

/// The pixels of each region of the upload ring made for an image of `needed` pixels, when the
/// regions of the ring held, of `held_bytes` bytes, are too small: twice as many as they hold, so
/// that a window resized by hand makes a few rings, not one at each step, yet never more than the
/// `screen` the window is on holds when the system says it (a window never grows past its screen:
/// twice would be memory held for nothing), the image always; none when they hold it.
fn ring_grown(held_bytes: usize, needed: usize, screen: Option<usize>) -> Option<usize> {
    let held = held_bytes / PIXEL_BYTES;
    let doubled = held.saturating_mul(crate::numbers::TWICE_USIZE);
    (held < needed).then(|| needed.max(screen.map_or(doubled, |most| doubled.min(most))))
}

/// The pixels of the screen `window` is on, if the system says it.
pub(crate) fn screen_pixels(window: &winit::window::Window) -> Option<usize> {
    window.current_monitor().map(|monitor| {
        let size = monitor.size();
        pixel_count(size.width, size.height)
    })
}

/// An upload ring of `images` regions of `pixels` pixels each, let go by `retirer`.
fn new_ring(
    device: &BridgeDevice,
    (pixels, images): (usize, usize),
    retirer: &Retirer,
) -> Result<Arc<SharedRing>, String> {
    let regions = NonZeroUsize::new(images).unwrap_or(NonZeroUsize::MIN);
    let bytes = pixels
        .checked_mul(PIXEL_BYTES)
        .and_then(|bytes| bytes.checked_mul(regions.get()))
        .and_then(|bytes| u64::try_from(bytes).ok())
        .ok_or_else(|| "the upload ring is too large".to_owned())?;
    let desc = BufferDesc {
        bytes,
        kind: MemoryKind::Upload,
        usage: BufferUsage::COPY_SOURCE,
        upload_ring: true,
    };
    let ring = device
        .create_upload_ring(&desc, regions)
        .map_err(|error| refused("the upload ring", error))?;
    Ok(Arc::new(SharedRing {
        ring,
        retirer: retirer.clone(),
    }))
}

/// The output image of `extent`: written by the upload, read by the copy into the surface.
fn new_output(device: &BridgeDevice, extent: LayerExtent) -> Result<NativeSlot, String> {
    device
        .create_texture(&TextureDesc {
            width: extent.width,
            height: extent.height,
            format: LAYER_FORMAT,
            usage: TextureUsage::COPY_DESTINATION.with(TextureUsage::COPY_SOURCE),
            kind: MemoryKind::Device,
        })
        .map_err(|error| refused("the output image", error))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fault: the rate of the link was asked once, at the opening, so that a window opened on
    /// a screen of 60 images a second and moved to one of 120 ran at half the rate of its screen.
    /// The rate follows the screen.
    #[test]
    fn the_link_follows_the_rate_of_the_screen_of_its_window() {
        let sixty = link_rate(1000.0 / 60.0);
        let Some(asked) = rate_change(sixty, 1000.0 / 120.0) else {
            panic!("the link kept the rate of the screen it opened on");
        };
        assert!((asked.minimum_hz - 120.0).abs() < 0.01, "{asked:?}");
        assert!((asked.maximum_hz - 120.0).abs() < 0.01, "{asked:?}");
        assert_eq!(rate_change(asked, 1000.0 / 120.0), None, "asked once");
    }

    /// The fault: the image of an update took an image handed over until the time the system
    /// expected it to show, past its deadline of rendering: an image presented between the two
    /// showed a period late. It takes one until the deadline of rendering, less the margin.
    #[test]
    fn the_image_of_an_update_takes_an_image_until_its_deadline_of_rendering() {
        let now = Instant::now();
        let update = LinkUpdate {
            render_deadline: 1.010,
            target_display: 1.026,
        };
        let margin =
            Duration::from_millis(crate::settings::PresentSettings::DISPLAY_MARGIN_MS_DEFAULT);
        let until = taken_until(&update, 1.0, now, margin);
        let left = until.saturating_duration_since(now);
        let expected = Duration::from_millis(10) - margin;
        assert!(
            left.abs_diff(expected) < Duration::from_micros(10),
            "taken for {left:?}, not {expected:?}"
        );
        let past = LinkUpdate {
            render_deadline: 0.990,
            target_display: 1.006,
        };
        assert_eq!(taken_until(&past, 1.0, now, margin), now, "a deadline past");
    }

    /// A window grown by hand, a few pixels at each step, from a small window to a large screen,
    /// makes a few upload rings (they grow by doubling), not one at each step; one that holds the
    /// image is kept.
    #[test]
    fn a_window_grown_by_hand_makes_a_few_rings_not_one_at_each_step() {
        let mut held = image_bytes(LayerExtent {
            width: 400,
            height: 300,
        });
        let mut made = 0;
        for step in 0..1_000_u32 {
            let extent = LayerExtent {
                width: 400 + 4 * step,
                height: 300 + 2 * step,
            };
            if let Some(pixels) = ring_grown(held, image_pixels(extent), None) {
                assert!(pixels >= image_pixels(extent), "it holds the image");
                held = pixels * PIXEL_BYTES;
                made += 1;
            }
        }
        // From 400 by 300 to 4396 by 2298, 84 times the pixels: seven doublings, never more.
        assert!(made <= 7, "{made} rings made");
        assert_eq!(ring_grown(held, held / PIXEL_BYTES, None), None, "kept");
    }

    /// A ring grown by doubling never holds more than the screen the window is on: a window made
    /// full screen a little past its ring grows it to the image, not to twice the ring.
    #[test]
    fn a_ring_grows_no_larger_than_the_screen_of_its_window() {
        let ring = 10_800_000;
        let full = 4112 * 2658;
        let screen = Some(full);
        let grown = ring_grown(ring * PIXEL_BYTES, full, screen);
        assert_eq!(grown, Some(full), "the image, not {}", 2 * ring);
        // Far under the screen, it still doubles; past what the system says, the image all the
        // same.
        assert_eq!(ring_grown(1000 * PIXEL_BYTES, 1500, screen), Some(2000));
        assert_eq!(ring_grown(ring * PIXEL_BYTES, full, Some(1000)), Some(full));
    }
}
