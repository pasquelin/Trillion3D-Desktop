//! What presents the images of the preview, through the engine's bridge to Metal
//! (`t3dd_metal_bridge`): the device and its queue, opened once for every window ([`Gpu`]); and
//! for each window ([`Presenter`]) its surface, the output image the surface copies from, the
//! upload ring the composed image goes through, and one command pool per image in flight.
//!
//! Each image: the composed pixels are written into a region of the upload ring, copied into the
//! output image, which the batch copies into the image of the surface, then presented. Nothing is
//! allocated and nothing waits, past the first images: a region or a pool still read by the GPU
//! makes the image skipped, never waited for; the one wait is the surface's, for its next image,
//! which paces the preview at the rate of the screen. An image skipped so is kept and presented
//! again as it is a moment later ([`again_after`]), for every window alike: never composed again
//! for that.

use crate::readout::MILLI;
use core::num::{NonZeroU32, NonZeroUsize};
use core::time::Duration;
use std::time::Instant;

use raw_window_handle::WindowHandle;
use t3dd_metal_bridge::{
    AdapterInfo, ApiPath, BatchKind, BridgeDevice, BridgeError, BridgeSurface, BufferDesc,
    BufferToTexture, BufferUsage, CommandPool, Cut, FinalCopy, FloorVerdict, LayerColorSpace,
    LayerDesc, LayerExtent, MainThreadMarker, MemoryKind, NativeBatch, NativeQueue, NativeSlot,
    NativeWait, OpenOptions, OpenedDevice, PassStages, PoolSizes, PresentReserves,
    PresentedTimesMode, RegionOutcome, ReleaseRefusal, SpentBatch, SurfaceImage, SurfaceTimes,
    TextureDesc, TextureFormat, TextureUsage, UploadRing, adapters, create_surface, open,
};

use crate::canvas::pixel_count;

/// The path of Metal the device is opened on: Metal 3. Under Metal 4, the bridge has a known
/// fault, a batch opened right after the end of the one before that sometimes stops the process;
/// it is being corrected elsewhere. Metal 3 does not have it.
const API: ApiPath = ApiPath::Metal3;

/// The images in flight: as many command pools and regions of the upload ring. One more than
/// the images of a layer of Metal (three), so that the region of an image is free by the time
/// the surface gives its next image.
const IMAGES_IN_FLIGHT: usize = 4;

/// The format of the images of a layer: 8-bit BGRA in sRGB.
const LAYER_FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;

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

/// The period of the screen assumed until the screen gives its own (60 images a second), in
/// milliseconds: what the line written at the end says of it.
const ASSUMED_PERIOD_MS: f32 = 1000.0 / 60.0;

/// The period of the screen of `window`, in milliseconds.
pub(crate) fn screen_period_ms(window: &winit::window::Window) -> f32 {
    window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .filter(|millihertz| *millihertz > 0)
        .map_or(ASSUMED_PERIOD_MS, |millihertz| {
            (MILLI * MILLI / f64::from(millihertz)) as f32
        })
}

/// When an image presented at `now` and `shown` so is presented again, the screen's period being
/// `period_ms`: none when the screen took it; else [`crate::theme::PRESENT_AGAIN_PERIODS`] of a
/// period later, its pixels kept as they are.
pub(crate) fn again_after(shown: Shown, now: Instant, period_ms: f32) -> Option<Instant> {
    (shown != Shown::Presented).then(|| {
        let wait = f64::from(period_ms) * crate::theme::PRESENT_AGAIN_PERIODS / MILLI;
        now + Duration::from_secs_f64(wait.max(0.0))
    })
}

/// Whether a window presents again at `now`, as it is, the image the screen did not take rather
/// than composing one: one waits, due by `again` ([`again_after`]), and nothing the window shows
/// `changed` since (an event, a world that moves, what it shows to draw again). The one rule of
/// every window.
pub(crate) fn presents_kept(again: Option<Instant>, now: Instant, changed: bool) -> bool {
    !changed && again.is_some_and(|due| now >= due)
}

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

/// Fixed (count): the windows that present at once, at most, all through the one device: the
/// main one, its three floating windows (a list, its submenu, a bubble), the palette of colours,
/// the settings, a window of each kind of the editor, and each panel apart in a window of its own.
const WINDOWS_AT_MOST: usize =
    1 + 3 + 1 + 1 + crate::session::WINDOW_KINDS + crate::session::PANEL_COUNT;

/// The most buffers alive at once: the upload ring of each window that presents, and as many let
/// go while the GPU still reads them (a window grown past its ring, which grows by doubling).
const MAX_BUFFERS: usize = 2 * WINDOWS_AT_MOST;

/// The most textures alive at once: the output image, and those of sizes passed, given back
/// once the GPU is done with them (a window resized by hand makes many).
const MAX_TEXTURES: usize = 256;

/// The heaps: none used, one reserved.
const MAX_HEAPS: usize = 1;

/// Fixed (count): the slots of a chunk of the table of the native objects: the default of the
/// bridge's setting (1 024), more than the objects of the preview, so that the table makes one
/// chunk only.
const TABLE_CHUNK_SLOTS: NonZeroUsize = match NonZeroUsize::new(1024) {
    Some(slots) => slots,
    None => NonZeroUsize::MIN,
};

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
    let per_window = PRESENT_RESERVES.get() as usize + IMAGES_IN_FLIGHT;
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

/// What became of an image asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shown {
    /// Presented.
    Presented,
    /// Skipped: the region or the pool of this image is still read by the GPU, or the output image
    /// of a new size is not resident yet.
    InFlight,
    /// Skipped: the surface gave no image within its bound.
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
}

impl Gpu {
    /// The device of `adapter`, on the path [`API`], and its queue. Off the images.
    pub(crate) fn open(adapter: &AdapterInfo) -> Result<Self, String> {
        let opened = open_device(adapter)?;
        let queue = opened
            .device
            .queue(0)
            .map_err(|error| refused("the queue", error))?;
        Ok(Self {
            opened,
            queue,
            retiring: Vec::with_capacity(MAX_TEXTURES),
        })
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

/// What presents the images of one window, through the device of [`Gpu`].
#[derive(Debug)]
pub(crate) struct Presenter {
    /// First, so that it ends before the window.
    surface: BridgeSurface,
    ring: UploadRing,
    output: NativeSlot,
    flights: Box<[Flight]>,
    next: usize,
    batches: Vec<NativeBatch>,
    spent: Vec<SpentBatch>,
    /// When the last image, which the screen did not take, is presented again ([`again_after`]).
    again: Option<Instant>,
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
        table_chunk_slots: TABLE_CHUNK_SLOTS,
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

/// The pixels of an image of `extent`.
fn image_pixels(extent: LayerExtent) -> usize {
    pixel_count(extent.width, extent.height)
}

/// The bytes of an image of `extent`.
pub(crate) fn image_bytes(extent: LayerExtent) -> usize {
    image_pixels(extent) * PIXEL_BYTES
}

impl Presenter {
    /// The presenter of the window `window`, its images of `extent` pixels; its upload ring holds
    /// images of `largest_pixels` pixels without being made again; its `layer` ([`layer`]). On the
    /// main thread.
    pub(crate) fn new(
        gpu: &mut Gpu,
        window: &WindowHandle<'_>,
        (extent, largest_pixels): (LayerExtent, usize),
        layer: &LayerDesc,
        main: MainThreadMarker,
    ) -> Result<Self, String> {
        let times = SurfaceTimes {
            history_images: PRESENTED_HISTORY,
            mode: PresentedTimesMode::Keep,
        };
        let queue = gpu.queue;
        let device = &gpu.opened.device;
        let reserves = PresentReserves {
            queue,
            count: PRESENT_RESERVES,
        };
        let surface = create_surface(device, window, layer, extent, times, reserves, main)
            .map_err(|error| refused("the surface of the window", error))?;
        let ring = new_ring(device, largest_pixels.max(image_pixels(extent)))?;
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
            ring,
            output,
            flights,
            next: 0,
            batches: Vec::with_capacity(1),
            spent: Vec::with_capacity(1),
            again: None,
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

    /// Sets the images of the surface to `extent` pixels, after a change of the size or of the
    /// density of the window: the layer, the output image, and the upload ring if it is too small
    /// (grown up to the pixels of the `screen` the window is on, see [`ring_grown`]). On the main
    /// thread. Off the image: it allocates.
    pub(crate) fn resize(
        &mut self,
        gpu: &mut Gpu,
        (extent, screen): (LayerExtent, Option<usize>),
        main: MainThreadMarker,
    ) -> Result<(), String> {
        self.surface
            .resize_layer(extent, main)
            .map_err(|error| refused("the size of the layer", error))?;
        self.surface.recreate();
        // An image kept of the size before is of no use: the next is composed at the new size.
        self.again = None;
        let extent = self.surface.extent();
        let device = &gpu.opened.device;
        let output = new_output(device, extent)?;
        let before = core::mem::replace(&mut self.output, output);
        retire(device, before, &mut gpu.retiring)?;
        if let Some(pixels) = ring_grown(self.ring.region_bytes(), image_pixels(extent), screen) {
            let ring = new_ring(device, pixels)?;
            let before = core::mem::replace(&mut self.ring, ring);
            retire(device, before.slot(), &mut gpu.retiring)?;
        }
        gpu.service()
    }

    /// Presents `pixels`, an image of the size of the surface in the layer's format, rows packed;
    /// when the screen does not take them, keeps when they are presented again
    /// ([`again_after`]), the period of the screen read by `period_ms` then only.
    ///
    /// Cost: see [`Self::show`]; the clock read once.
    pub(crate) fn present(
        &mut self,
        gpu: &mut Gpu,
        pixels: &[u8],
        period_ms: impl FnOnce() -> f32,
    ) -> Result<Shown, String> {
        let shown = self.show(gpu, pixels)?;
        self.again = match shown {
            Shown::Presented => None,
            Shown::InFlight | Shown::NoImage => again_after(shown, Instant::now(), period_ms()),
        };
        Ok(shown)
    }

    /// When the image the screen did not take is presented again, if one waits.
    pub(crate) fn again_at(&self) -> Option<Instant> {
        self.again
    }

    /// Presents `pixels` once.
    ///
    /// Cost: one service point of the device; one copy of the pixels into the upload ring; one
    /// batch of two copies and a presentation. No allocation once the first images are made.
    fn show(&mut self, gpu: &mut Gpu, pixels: &[u8]) -> Result<Shown, String> {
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
        let Some(image) = self.surface.acquire() else {
            return Ok(Shown::NoImage);
        };
        let mut slice = self
            .ring
            .upload_slice(index, pixels.len())
            .map_err(|refusal| {
                format!(
                    "a slice of the upload ring: refused ({}, {refusal:?})",
                    refusal.code()
                )
            })?;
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
            origin: [0, 0],
            extent: [extent.width, extent.height],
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
    batch.present(device, surface, Some(copy.destination), image, None)
}

/// The pixels of each region of the upload ring made for an image of `needed` pixels, when the
/// regions of the ring held, of `held_bytes` bytes, are too small: twice as many as they hold, so
/// that a window resized by hand makes a few rings, not one at each step, yet never more than the
/// `screen` the window is on holds when the system says it (a window never grows past its screen:
/// twice would be memory held for nothing), the image always; none when they hold it.
fn ring_grown(held_bytes: usize, needed: usize, screen: Option<usize>) -> Option<usize> {
    let held = held_bytes / PIXEL_BYTES;
    let doubled = held.saturating_mul(2);
    (held < needed).then(|| needed.max(screen.map_or(doubled, |most| doubled.min(most))))
}

/// The pixels of the screen `window` is on, if the system says it.
pub(crate) fn screen_pixels(window: &winit::window::Window) -> Option<usize> {
    window.current_monitor().map(|monitor| {
        let size = monitor.size();
        pixel_count(size.width, size.height)
    })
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
            format: LAYER_FORMAT,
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
    use super::*;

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

    /// An image the screen did not take, in any window, is presented again a moment later, its
    /// pixels kept: not at once (the loop would turn on it), within a period; one taken is not.
    #[test]
    fn an_image_the_screen_did_not_take_is_presented_again_later_within_a_period() {
        let now = Instant::now();
        let period_ms = 1000.0 / 120.0;
        let period = Duration::from_secs_f64(f64::from(period_ms) / 1000.0);
        for shown in [Shown::InFlight, Shown::NoImage] {
            let Some(due) = again_after(shown, now, period_ms) else {
                panic!("{shown:?}: not presented again");
            };
            assert!(due > now, "{shown:?}: not at once");
            assert!(due < now + period, "{shown:?}: within a period");
        }
        assert_eq!(again_after(Shown::Presented, now, period_ms), None, "shown");
        // Due, nothing changed: presented again as it is, none composed; not before it is due,
        // never once something changed (a new image is composed then), nor with none waiting.
        let again = again_after(Shown::InFlight, now, period_ms);
        let due = again.unwrap_or(now);
        assert!(presents_kept(again, due, false));
        assert!(!presents_kept(again, now, false), "not yet due");
        assert!(!presents_kept(again, due, true), "something changed");
        assert!(!presents_kept(None, due, false), "none waits");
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
