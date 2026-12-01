//! What presents the images of the preview, through the engine's bridge to Metal
//! (`t3dd_metal_bridge`): the device and its queue, opened once for every window ([`Gpu`]); and
//! for each window ([`Presenter`]) its surface, the output image the surface copies from, the
//! upload ring the composed image goes through, and one command pool per image in flight.
//!
//! Each image: the composed pixels are written into a region of the upload ring, copied into the
//! output image, which the batch copies into the image of the surface, then presented. Nothing is
//! allocated and nothing waits, past the first images: a region or a pool still read by the GPU
//! makes the image skipped, never waited for.
//!
//! Nothing waits for an image of the surface either: each surface is made with its display link,
//! which hands an image ready at each refresh of the screen instead of the window's thread asking
//! one and waiting for it. The link wakes a thread of its own ([`LinkWaker`]), which turns the loop
//! of events; the window asks whether an image is ready ([`Presenter::ask`]) and composes only
//! then. The link runs only while a window wants images, paused at rest: at rest nothing draws
//! and nothing wakes.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::thread::{JoinHandle, Thread};

use raw_window_handle::HasWindowHandle;
use t3dd_metal_bridge::{
    AdapterInfo, ApiPath, BatchKind, BridgeDevice, BridgeError, BridgeSurface, BufferDesc,
    BufferToTexture, BufferUsage, CommandPool, Cut, DisplayLinkControl, DisplayLinkDesc,
    DisplayLinkSink, FinalCopy, FloorVerdict, FrameRateRange, LayerColorSpace, LayerDesc,
    LayerExtent, MainThreadMarker, MemoryKind, NativeBatch, NativeQueue, NativeSlot, NativeWait,
    OpenOptions, OpenedDevice, PassStages, PoolSizes, PresentedTimesMode, RegionOutcome,
    ReleaseRefusal, SpentBatch, SurfaceImage, SurfaceTimes, TextureDesc, TextureFormat,
    TextureUsage, UploadRing, adapters, create_surface, open,
};
use winit::window::Window;

/// The path of Metal the device is opened on: Metal 3. Under Metal 4, the bridge has a known
/// fault, a batch opened right after the end of the one before that sometimes stops the process;
/// it is being corrected elsewhere. Metal 3 does not have it.
const API: ApiPath = ApiPath::Metal3;

/// The images in flight: as many command pools and regions of the upload ring. One more than
/// the images of a layer of Metal (three), so that the region of an image is free by the time
/// the surface gives its next image.
const IMAGES_IN_FLIGHT: usize = 4;

/// The layer of the window: 8-bit BGRA in sRGB, the output image copied into its images (the
/// bridge has no shader yet to compose into them).
const LAYER: LayerDesc = LayerDesc {
    format: TextureFormat::Bgra8Unorm,
    final_copy: FinalCopy::Copy,
    extended_range: false,
    color_space: LayerColorSpace::Srgb,
};

/// The bytes of a pixel of the layer's format.
pub(crate) const PIXEL_BYTES: usize = 4;

/// The places of the history of the times of presentation of the surface.
const PRESENTED_HISTORY: NonZeroUsize = match NonZeroUsize::new(128) {
    Some(places) => places,
    None => NonZeroUsize::MIN,
};

/// The native queues of the device: one.
const QUEUES: NonZeroUsize = NonZeroUsize::MIN;

/// The ring of snapshots of the epochs of the device.
const EPOCH_SNAPSHOTS: NonZeroUsize = match NonZeroUsize::new(8) {
    Some(snapshots) => snapshots,
    None => NonZeroUsize::MIN,
};

/// The most buffers alive at once: the upload ring, and rings let go while the GPU still reads
/// them (a window grown past the ring).
const MAX_BUFFERS: usize = 8;

/// The most textures alive at once: the output image, and those of sizes passed, given back
/// once the GPU is done with them (a window resized by hand makes many).
const MAX_TEXTURES: usize = 256;

/// The heaps: none used, one reserved.
const MAX_HEAPS: usize = 1;

/// The cases of the table of resources: none used, a few reserved.
const TABLE_CASES: usize = 16;

/// The bytes of the neutral buffer of the table of resources.
const NEUTRAL_BUFFER_BYTES: u64 = 1 << 16;

/// The readback slots of the device: none used, one reserved, of a few bytes.
const READBACK_SLOTS: usize = 1;

/// The bytes of a readback slot.
const READBACK_SLOT_BYTES: u64 = 256;

/// The rings of readback slots: the one of the opening.
const READBACK_RINGS: usize = 1;

/// How long the end of the device waits for the GPU to finish.
const CLOSE_WAIT: Duration = Duration::from_secs(2);

/// The sleep of the end of the device between two looks at the GPU.
const CLOSE_STEP: Duration = Duration::from_millis(1);

/// The reservoirs of command pools of the bridge: the smallest; the preview makes its own pools.
const POOLS: PoolSizes = PoolSizes {
    spare: NonZeroUsize::MIN,
    background: NonZeroUsize::MIN,
    max_growth_factor: NonZeroUsize::MIN,
    max_per_queue: match NonZeroUsize::new(16) {
        Some(bound) => bound,
        None => NonZeroUsize::MIN,
    },
};

/// The cut between two copies that touch the same image: the copy of the image before (and of
/// the batches before) finishes before the next one begins.
const COPY_AFTER_COPY: Cut = Cut {
    before: PassStages::COPY,
    after: PassStages::COPY,
};

/// The images of a display link between its update and their showing: two, since the window is
/// composed on the processor, which takes most of a period of a fast screen; one would miss the
/// time of the screen image after image.
const LINK_LATENCY_FRAMES: u8 = 2;

/// The rate of a screen that names none, in images per second.
const ASSUMED_RATE_HZ: f32 = 60.0;

/// Fixed (unit): millihertz in a hertz.
const MILLIHERTZ: f32 = 1000.0;

/// What became of an image asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shown {
    /// Presented.
    Presented,
    /// Skipped: the region or the pool of this image is still read by the GPU, or the output image
    /// of a new size is not resident yet.
    InFlight,
    /// Skipped: the display link held no image.
    NoImage,
}

/// One image in flight: its command pool, and the value its last submission signals.
#[derive(Debug)]
struct Flight {
    pool: CommandPool,
    value: u64,
}

/// The device every window presents through, opened once: its queue, and the objects the
/// windows let go, given back once the GPU is done with them. It ends after every [`Presenter`].
#[derive(Debug)]
pub(crate) struct Gpu {
    opened: OpenedDevice,
    queue: NativeQueue,
    /// Objects let go, given back once the GPU is done with them.
    retiring: Vec<NativeSlot>,
    /// What the display links of every window wake.
    waker: LinkWaker,
}

impl Gpu {
    /// The device of `adapter`, on the path [`API`], and its queue; `waker` is what the display
    /// link of each window wakes. Off the images.
    pub(crate) fn open(adapter: &AdapterInfo, waker: LinkWaker) -> Result<Self, String> {
        let opened = open_device(adapter)?;
        let queue = opened
            .device
            .queue(0)
            .map_err(|error| refused("the queue", error))?;
        Ok(Self {
            opened,
            queue,
            retiring: Vec::with_capacity(MAX_TEXTURES),
            waker,
        })
    }

    /// The loop of events took the turn the display links asked: the next update wakes it again.
    pub(crate) fn link_turn_taken(&self) {
        self.waker.taken();
    }

    /// The path of Metal the device is opened on.
    pub(crate) fn api(&self) -> ApiPath {
        self.opened.device.api()
    }

    /// The service point of the device; what was let go is given back once the GPU is done
    /// with it.
    fn service(&mut self) -> Result<(), String> {
        let OpenedDevice {
            device, service, ..
        } = &mut self.opened;
        service
            .service(device)
            .map_err(|error| format!("the service point of the device: {error:?}"))?;
        self.retiring.retain(|slot| {
            matches!(
                service.release(device, *slot),
                Err(ReleaseRefusal::NotYet(_))
            )
        });
        Ok(())
    }
}

/// What the display links wake: a thread of its own, parked until a link has an image, which
/// then turns the loop of events once (`turn`); the updates that come before the loop took the
/// turn ask no other. Its thread ends with it.
#[derive(Debug)]
pub(crate) struct LinkWaker {
    shared: Arc<WakerShared>,
    thread: Option<JoinHandle<()>>,
}

/// What the waker and its thread share.
#[derive(Debug, Default)]
struct WakerShared {
    /// A turn is asked and the loop has not taken it yet.
    asked: AtomicBool,
    /// The waker ended: its thread returns.
    ended: AtomicBool,
}

impl LinkWaker {
    /// Starts its thread; `turn` turns the loop of events, and says whether the loop still runs.
    pub(crate) fn start(turn: impl Fn() -> bool + Send + 'static) -> Result<Self, String> {
        let shared = Arc::new(WakerShared::default());
        let theirs = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("p2-apercu display link".to_owned())
            .spawn(move || {
                loop {
                    std::thread::park();
                    if theirs.ended.load(Ordering::Acquire) {
                        return;
                    }
                    if !theirs.asked.swap(true, Ordering::AcqRel) && !turn() {
                        return;
                    }
                }
            })
            .map_err(|error| format!("the thread of the display links: {error}"))?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    /// The thread a display link wakes.
    fn thread(&self) -> Option<Thread> {
        self.thread.as_ref().map(|thread| thread.thread().clone())
    }

    /// The loop took the turn asked: the next update asks another.
    fn taken(&self) {
        self.shared.asked.store(false, Ordering::Release);
    }
}

impl Drop for LinkWaker {
    fn drop(&mut self) {
        self.shared.ended.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

/// The rate of the screen `window` is on, in images per second.
fn screen_rate_hz(window: &Window) -> f32 {
    window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .filter(|millihertz| *millihertz > 0)
        .map_or(ASSUMED_RATE_HZ, |millihertz| millihertz as f32 / MILLIHERTZ)
}

/// What presents the images of one window, through the device of [`Gpu`].
#[derive(Debug)]
pub(crate) struct Presenter {
    /// First, so that it ends before the window.
    surface: BridgeSurface,
    /// The display link of the surface: the one way it gives an image.
    link: DisplayLinkControl,
    /// The link runs: a window wants images.
    running: bool,
    /// An image of the link is held for the next presentation.
    held: bool,
    ring: UploadRing,
    output: NativeSlot,
    flights: Box<[Flight]>,
    next: usize,
    batches: Vec<NativeBatch>,
    spent: Vec<SpentBatch>,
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
fn open_device(adapter: &AdapterInfo) -> Result<OpenedDevice, String> {
    let options = OpenOptions {
        api: API,
        queues: QUEUES,
        max_buffers: MAX_BUFFERS,
        max_textures: MAX_TEXTURES,
        max_pipelines: 0,
        max_accels: 0,
        max_heaps: MAX_HEAPS,
        close_wait: CLOSE_WAIT,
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

/// The bytes of an image of `extent`.
pub(crate) fn image_bytes(extent: LayerExtent) -> usize {
    extent.width as usize * extent.height as usize * PIXEL_BYTES
}

impl Presenter {
    /// The presenter of the window `window`, its images of `extent` pixels; its upload ring holds
    /// images of `largest_pixels` pixels without being made again. Its surface is made with its
    /// display link, at the rate of the screen of the window, paused until images are wanted. On
    /// the main thread.
    pub(crate) fn new(
        gpu: &mut Gpu,
        window: &Window,
        extent: LayerExtent,
        largest_pixels: usize,
        main: MainThreadMarker,
    ) -> Result<Self, String> {
        let times = SurfaceTimes {
            history_images: PRESENTED_HISTORY,
            mode: PresentedTimesMode::Keep,
        };
        let queue = gpu.queue;
        let device = &gpu.opened.device;
        let handle = window
            .window_handle()
            .map_err(|error| format!("the handle of a window of the system: {error}"))?;
        let mut surface = create_surface(device, &handle, &LAYER, extent, times, main)
            .map_err(|error| refused("the surface of the window", error))?;
        let rate = screen_rate_hz(window);
        let desc = DisplayLinkDesc {
            latency_frames: LINK_LATENCY_FRAMES,
            rate: FrameRateRange {
                minimum_hz: rate,
                maximum_hz: rate,
                preferred_hz: Some(rate),
            },
        };
        let wake = gpu
            .waker
            .thread()
            .ok_or_else(|| "the thread of the display links has ended".to_owned())?;
        let link = surface
            .display_link(&desc, DisplayLinkSink { wake }, main)
            .map_err(|error| refused("the display link", error))?;
        link.set_paused(true, main)
            .map_err(|error| refused("the display link", error))?;
        let ring = new_ring(
            device,
            largest_pixels.max(image_bytes(extent) / PIXEL_BYTES),
        )?;
        let output = new_output(device, extent)?;
        let flights = (0..IMAGES_IN_FLIGHT)
            .map(|_| {
                device
                    .create_pool(queue)
                    .map(|pool| Flight { pool, value: 0 })
                    .map_err(|error| refused("a command pool", error))
            })
            .collect::<Result<Box<[_]>, _>>()?;
        gpu.service()?;
        Ok(Self {
            surface,
            link,
            running: false,
            held: false,
            ring,
            output,
            flights,
            next: 0,
            batches: Vec::with_capacity(1),
            spent: Vec::with_capacity(1),
        })
    }

    /// Its window closes: its output image and its upload ring are let go, given back by the
    /// device once the GPU is done with them; its surface ends with it. Off the images.
    pub(crate) fn close(self, gpu: &mut Gpu) -> Result<(), String> {
        let device = &gpu.opened.device;
        retire(device, self.output, &mut gpu.retiring)?;
        retire(device, self.ring.slot(), &mut gpu.retiring)?;
        gpu.service()
    }

    /// The size of the images of the surface, in pixels.
    pub(crate) fn extent(&self) -> LayerExtent {
        self.surface.extent()
    }

    /// Lets the display link run while images are `wanted`, pauses it otherwise; whether an image
    /// of the link is ready for [`Self::present`] now. Never waits: the image is held from the
    /// newest update of the link, or there is none yet and the link wakes the loop when it has
    /// one. On the main thread.
    ///
    /// Cost: a message to the link when it starts or stops; one look at its updates. No
    /// allocation.
    pub(crate) fn ask(&mut self, wanted: bool, main: MainThreadMarker) -> Result<bool, String> {
        if wanted != self.running {
            self.link
                .set_paused(!wanted, main)
                .map_err(|error| refused("the display link", error))?;
            self.running = wanted;
        }
        if !self.held && self.surface.link_update().is_some() {
            self.held = true;
        }
        Ok(self.held)
    }

    /// Sets the images of the surface to `extent` pixels, after a change of the size or of the
    /// density of the window: the layer, the output image, and the upload ring if it is too small.
    /// On the main thread. Off the image: it allocates.
    pub(crate) fn resize(
        &mut self,
        gpu: &mut Gpu,
        extent: LayerExtent,
        main: MainThreadMarker,
    ) -> Result<(), String> {
        self.surface
            .resize_layer(extent, main)
            .map_err(|error| refused("the size of the layer", error))?;
        // The images of the size before are let go, the one held among them.
        self.surface.recreate();
        self.held = false;
        let extent = self.surface.extent();
        let device = &gpu.opened.device;
        let output = new_output(device, extent)?;
        let before = core::mem::replace(&mut self.output, output);
        retire(device, before, &mut gpu.retiring)?;
        if self.ring.region_bytes() < image_bytes(extent) {
            let ring = new_ring(device, image_bytes(extent) / PIXEL_BYTES)?;
            let before = core::mem::replace(&mut self.ring, ring);
            retire(device, before.slot(), &mut gpu.retiring)?;
        }
        gpu.service()
    }

    /// Presents `pixels`, an image of the size of the surface in the layer's format, rows packed.
    ///
    /// Cost: one service point of the device; one copy of the pixels into the upload ring; one
    /// batch of two copies and a presentation. No allocation once the first images are made.
    pub(crate) fn present(&mut self, gpu: &mut Gpu, pixels: &[u8]) -> Result<Shown, String> {
        gpu.service()?;
        let queue = gpu.queue;
        let device = &gpu.opened.device;
        let extent = self.surface.extent();
        if pixels.len() != image_bytes(extent) {
            return Err(format!(
                "an image of {} bytes for a surface of {}x{} pixels",
                pixels.len(),
                extent.width,
                extent.height
            ));
        }
        let ready = device
            .is_ready(self.output)
            .map_err(|error| refused("the output image", error))?;
        if !ready {
            return Ok(Shown::InFlight);
        }
        let index = self.next;
        let flight = &mut self.flights[index];
        let after = (flight.value > 0).then_some(NativeWait {
            queue,
            value: flight.value,
        });
        let region = self
            .ring
            .begin_region(device, index, after)
            .map_err(|error| refused("a region of the upload ring", error))?;
        if region == RegionOutcome::NotYet {
            return Ok(Shown::InFlight);
        }
        // With its link, the surface gives the image it holds or none, never waiting.
        self.held = false;
        let Some(image) = self.surface.acquire() else {
            return Ok(Shown::NoImage);
        };
        let mut slice = self
            .ring
            .upload_slice(index, pixels.len())
            .map_err(|full| format!("the upload ring is full: {full:?}"))?;
        slice.bytes().write_copy_of_slice(pixels);
        let source_offset = slice.offset();
        let mut batch = match device.open_batch(&mut flight.pool, BatchKind::Frame) {
            Ok(batch) => batch,
            Err(BridgeError::PoolBusy) => return Ok(Shown::InFlight),
            Err(error) => return Err(refused("a batch", error)),
        };
        let copy = BufferToTexture {
            source: self.ring.slot(),
            source_offset,
            bytes_per_row: (extent.width as usize * PIXEL_BYTES) as u64,
            destination: self.output,
        };
        if let Err(error) = encode(device, &mut batch, &mut self.surface, &copy, image) {
            let _ = flight.pool.discard(batch);
            return Err(refused("the commands of the image", error));
        }
        self.batches.push(batch);
        match device.submit(&mut self.batches, &[], &mut self.spent) {
            Ok(value) => flight.value = value,
            Err(error) => {
                for batch in self.batches.drain(..) {
                    let _ = flight.pool.discard(batch);
                }
                return Err(refused("the submission", error));
            }
        }
        while let Some(spent) = self.spent.pop() {
            flight
                .pool
                .recycle(spent)
                .map_err(|error| refused("the parts of a batch back to their pool", error))?;
        }
        self.next = (index + 1) % self.flights.len();
        Ok(Shown::Presented)
    }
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
    batch.present(device, surface, copy.destination, image, None)
}

/// An upload ring of [`IMAGES_IN_FLIGHT`] regions of `pixels` pixels each.
fn new_ring(device: &BridgeDevice, pixels: usize) -> Result<UploadRing, String> {
    let regions = NonZeroUsize::new(IMAGES_IN_FLIGHT).unwrap_or(NonZeroUsize::MIN);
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
    device
        .create_upload_ring(&desc, regions)
        .map_err(|error| refused("the upload ring", error))
}

/// The output image of `extent`: written by the upload, read by the copy into the surface.
fn new_output(device: &BridgeDevice, extent: LayerExtent) -> Result<NativeSlot, String> {
    device
        .create_texture(&TextureDesc {
            width: extent.width,
            height: extent.height,
            format: LAYER.format,
            usage: TextureUsage::COPY_DESTINATION.with(TextureUsage::COPY_SOURCE),
            kind: MemoryKind::Device,
        })
        .map_err(|error| refused("the output image", error))
}

/// Lets `slot` go: given back once the GPU is done with it.
fn retire(
    device: &BridgeDevice,
    slot: NativeSlot,
    retiring: &mut Vec<NativeSlot>,
) -> Result<(), String> {
    device
        .retire(slot)
        .map_err(|error| refused("an object let go", error))?;
    retiring.push(slot);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::LinkWaker;

    /// `source` without its comments and its module of tests, without spaces.
    fn code(source: &str) -> String {
        let body = source
            .find("#[cfg(test)]\nmod ")
            .map_or(source, |end| &source[..end]);
        body.lines()
            .map(str::trim_start)
            .filter(|line| !line.starts_with("//"))
            .flat_map(|line| line.chars().filter(|one| !one.is_whitespace()))
            .collect()
    }

    /// Without a display link, the surface's next image is asked of the layer, which waits up to a
    /// second when every image is taken (after a change of size, the images of the size before
    /// still out): on the thread of the window, the editor stands still. Every surface is made
    /// here and given its link before anything asks it an image; the size changed, the image held
    /// of the size before is let go; nothing else in the window asks a surface for an image.
    /// What `text` holds from `mark` on.
    fn from<'a>(text: &'a str, mark: &str) -> &'a str {
        match text.find(mark) {
            Some(at) => &text[at..],
            None => panic!("{mark} is not in the presenter"),
        }
    }

    #[test]
    fn no_image_of_a_window_is_taken_without_the_display_link_of_its_surface() {
        let ours = code(include_str!("presenter.rs"));
        assert_eq!(ours.matches("create_surface(").count(), 1, "made once");
        let made = from(&ours, "create_surface(");
        let linked = &made[..made.find("Ok(Self{").unwrap_or(made.len())];
        assert!(
            linked.contains(".display_link(") && linked.contains(".set_paused(true,main)"),
            "the surface is made with its display link, paused until images are wanted"
        );
        assert_eq!(ours.matches(".acquire()").count(), 1, "one acquisition");
        assert!(
            from(from(&ours, "fnresize("), ".recreate();")
                .starts_with(".recreate();self.held=false;"),
            "the image held of the size before is let go with it"
        );
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut others = Vec::new();
        let mut folders = vec![folder];
        while let Some(folder) = folders.pop() {
            let entries = match std::fs::read_dir(&folder) {
                Ok(entries) => entries,
                Err(error) => panic!("{}: {error}", folder.display()),
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && path.file_name().is_some_and(|name| name != "presenter.rs")
                {
                    let read = match std::fs::read_to_string(&path) {
                        Ok(source) => code(&source),
                        Err(error) => panic!("{}: {error}", path.display()),
                    };
                    if read.contains("create_surface(")
                        || read.contains(".acquire()")
                        || read.contains(".display_link(")
                    {
                        others.push(path);
                    }
                }
            }
        }
        assert!(
            others.is_empty(),
            "only the presenter takes images: {others:?}"
        );
    }

    #[test]
    fn the_waker_turns_the_loop_once_for_the_updates_before_the_turn_is_taken() {
        let (turns, turned) = channel();
        let Ok(waker) = LinkWaker::start(move || turns.send(()).is_ok()) else {
            panic!("its thread does not start");
        };
        let Some(thread) = waker.thread() else {
            panic!("its thread is not there");
        };
        let settle = || std::thread::sleep(std::time::Duration::from_millis(20));
        for _ in 0..3 {
            thread.unpark();
            settle();
        }
        assert_eq!(turned.try_iter().count(), 1, "one turn until it is taken");
        waker.taken();
        thread.unpark();
        settle();
        assert_eq!(turned.try_iter().count(), 1, "the next update asks another");
        drop(waker);
        thread.unpark();
        settle();
        assert_eq!(turned.try_iter().count(), 0, "ended, it turns nothing");
    }
}
