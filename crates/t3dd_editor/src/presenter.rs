//! What presents the images of the editor, through the engine's bridge to Metal
//! (`t3dd_metal_bridge`): the device and its queue, opened once for every window ([`Gpu`]); and
//! for each window ([`Presenter`]) its surface and its display link, the upload ring the composed
//! image goes through, and its thread of presentation (`handoff.rs`), which holds the surface, the
//! output image the surface copies from, and one command pool per image in flight.
//!
//! Each image: the main thread writes the rectangles of the composed image that changed into a
//! region of the upload ring and hands the region over, never waiting; the thread of presentation,
//! woken by the display link at each update of the screen, takes an image of the surface
//! (one is free at each update, else its layer bounds the wait), copies those rectangles into the output image, which it keeps from one
//! image to the next and the batch copies whole into the image of the surface on the GPU, and
//! presents it ([`Changed`], [`Ledger`]). Nothing is allocated and nothing waits, past the first images: a region still
//! read by the GPU is never written, a pool still read makes the thread try at the next update.
//! The images the window asks only because it is live are paced by the screen: the next is
//! composed once the one before is taken.

use crate::readout::MILLI;
use crate::settings::PresentSettings;
use crate::ui::Rect;
use core::num::{NonZeroU32, NonZeroUsize};
use core::time::Duration;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Weak};
use std::time::Instant;

use objc2_quartz_core::CACurrentMediaTime;
use raw_window_handle::HasWindowHandle;
use t3dd_gpu::{GpuBindSettings, GpuWatchSettings, SAMPLER_SLOTS_LOWEST};
use t3dd_metal_bridge::{
    AdapterInfo, ApiPath, BatchKind, BridgeDevice, BridgeError, BridgeSurface, BufferDesc,
    BufferToTexture, BufferUsage, CommandPool, Cut, DisplayLinkControl, DisplayLinkDesc,
    DisplayLinkSink, FinalCopy, FloorVerdict, FrameRateRange, LayerDesc, LayerExtent, LinkUpdate,
    MainThreadMarker, MemoryKind, NativeBatch, NativeQueue, NativeSlot, NativeWait, OpenOptions,
    PassKinds, PoolSizes, PresentReserves, PresentedKind, PresentedTimesMode, RegionOutcome,
    ReleaseRefusal, ServicePoint, SpentBatch, SurfaceColorSpace, SurfaceImage, SurfaceTimes,
    TextureDesc, TextureFormat, TextureUsage, UploadRing, Watcher, adapters, create_surface,
    main_thread, open,
};

use crate::app::Wake;
use crate::desk::{Screen as DisplayScreen, SystemWindow, WakeSender};
use crate::handoff::{Failure, Handoff, PresentTimes, Screen, Shown};
use crate::token_wait::TokenWait;
use t3dd_controls::canvas::{Canvas, pixel_count};

/// The path of Metal the device is opened on: Metal 3. Under Metal 4, the bridge has a known
/// fault, a batch opened right after the end of the one before that sometimes stops the process;
/// it is being corrected elsewhere. Metal 3 does not have it.
const API: ApiPath = ApiPath::Metal3;

/// The most images in flight a window has: as many command pools and regions of the upload ring,
/// the highest value of `editor.present.images_in_flight`, which sizes the pools of the device.
const IMAGES_IN_FLIGHT_MOST: usize = *PresentSettings::IMAGES_IN_FLIGHT_RANGE.end() as usize;

/// The format of the images of a layer: 8-bit BGRA in sRGB.
const LAYER_FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;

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
        color_space: SurfaceColorSpace::Srgb,
        opaque,
        // Fixed (count): the layer's own number of images, none asked of it.
        images: None,
        // Fixed (mode): the wait for the display to show an image, the one mode of presentation
        // every system gives at the start.
        display_sync: true,
    }
}

/// The period of the screen of `window`, in milliseconds; `assumed` when it says none.
pub(crate) fn screen_period_ms(window: &SystemWindow, assumed: f32) -> f32 {
    period_of(window.screen(), assumed)
}

/// The period of a screen at `rate_hz` images a second, in milliseconds: the one assumed from
/// `editor.present.assumed_rate_hz` when the screen gives none.
pub(crate) fn period_at(rate_hz: u32) -> f32 {
    (MILLI / f64::from(rate_hz.max(1))) as f32
}

/// The period of `screen`, in milliseconds; `assumed` when there is none or it says none.
fn period_of(screen: Option<DisplayScreen>, assumed: f32) -> f32 {
    screen
        .and_then(|screen| screen.rate_hz)
        .map_or(assumed, |hz| (MILLI / hz) as f32)
}

/// The screen a window was on last, kept so that a window moved reads the period of its screen
/// only when it changed screen, not at each step of a drag.
#[derive(Debug)]
pub(crate) struct ScreenOf(Option<DisplayScreen>, f32);

impl ScreenOf {
    /// The screen `window` is on now; `assumed`, the period when a screen gives none.
    pub(crate) fn of(window: &SystemWindow, assumed: f32) -> Self {
        Self(window.screen(), assumed)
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
    pub(crate) fn changed(&mut self, window: &SystemWindow) -> Option<f32> {
        let screen = window.screen();
        let key = |screen: Option<DisplayScreen>| screen.map(|screen| screen.key);
        if key(screen) == key(self.0) {
            return None;
        }
        let period_ms = period_of(screen, self.1);
        self.0 = screen;
        Some(period_ms)
    }
}

/// The range of rates asked of the display link of a window on a screen of period `period_ms`:
/// the rate of the screen, so that the window follows every update of it, never half of them.
fn link_rate(period_ms: f32) -> FrameRateRange {
    FrameRateRange::exactly((MILLI / f64::from(period_ms)) as f32)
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

/// Fixed (structure): the cases of the table of resources: none used, a few reserved.
const TABLE_CASES: usize = 16;

/// The cases of the table of samplers: none used, as few as `gpu.table.sampler_slots` takes.
const SAMPLER_CASES: usize = SAMPLER_SLOTS_LOWEST as usize;

/// The bytes of the neutral buffer of the table of resources: the default of
/// `gpu.bind.neutral_buffer_bytes`, the one the engine makes.
const NEUTRAL_BUFFER_BYTES: u64 = GpuBindSettings::NEUTRAL_BUFFER_BYTES_DEFAULT as u64;

/// Fixed (structure): the readback slots of the device: none used, one reserved, of a few bytes.
const READBACK_SLOTS: usize = 1;

/// Fixed (structure): the bytes of a readback slot.
const READBACK_SLOT_BYTES: u64 = 256;

/// Fixed (structure): the rings of readback slots: the one of the opening.
const READBACK_RINGS: usize = 1;

/// The sleep of the end of the device between two looks at the GPU: the default of
/// `gpu.device.metal_close_step_us`, whose rule gives it the value of the slice of the watcher,
/// so that its default is that of the slice (`gpu.watch.metal_slice_us`).
const CLOSE_STEP: Duration = Duration::from_micros(GpuWatchSettings::METAL_SLICE_US_DEFAULT as u64);

/// Fixed (count): the reserves of presentation each surface brings to the background reservoir
/// of its queue, the fewest the bridge takes: the editor presents from its own pools.
const PRESENT_RESERVES: NonZeroU32 = NonZeroU32::MIN;

/// The reservoirs of command pools of the bridge: the smallest; the editor makes its own pools.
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
    before: PassKinds::COPY,
    after: PassKinds::COPY,
};

/// Fixed (structure): the room for rectangles a set of changes holds, the highest value of
/// `editor.present.changed_rects_most`; past the setting, the pair whose union adds the fewest
/// pixels is joined ([`keep_in`]), as a compositor bounds the rectangles of its damage (wlroots,
/// `wlr_damage_ring.c`, `WLR_DAMAGE_RING_MAX_RECTS`): a few rectangles cost a copy each, the rows
/// of many small ones are better sent in fewer.
pub(crate) const CHANGED_ROOM: usize = *PresentSettings::CHANGED_RECTS_MOST_RANGE.end() as usize;

/// What changed in an image since the one before, as the drawings give it: the whole image, or a
/// few rectangles of it (which may pass its edges), kept by the rule of a region of changes
/// ([`keep_in`]): past [`CHANGED_ROOM`], the pair whose union adds the fewest pixels is joined.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Changed {
    areas: [Rect; CHANGED_ROOM],
    count: usize,
    whole: bool,
}

impl Changed {
    /// Nothing changed.
    pub(crate) const fn none() -> Self {
        Self {
            areas: [Rect::new(0, 0, 0, 0); CHANGED_ROOM],
            count: 0,
            whole: false,
        }
    }

    /// The whole image changed.
    pub(crate) const fn whole() -> Self {
        let mut changed = Self::none();
        changed.whole = true;
        changed
    }

    /// Whether the whole image changed.
    pub(crate) fn is_whole(&self) -> bool {
        self.whole
    }

    /// The whole image changed, from now on.
    pub(crate) fn set_whole(&mut self) {
        self.whole = true;
    }

    /// Nothing changed, in place: its rectangles are forgotten, not touched.
    pub(crate) fn clear(&mut self) {
        self.count = 0;
        self.whole = false;
    }

    /// The rectangles that changed, as given; none when the whole image did.
    pub(crate) fn areas(&self) -> &[Rect] {
        if self.whole {
            &[]
        } else {
            &self.areas[..self.count]
        }
    }

    /// The rectangle `area` changed too, kept by the rule of a region of changes ([`keep_in`]),
    /// [`CHANGED_ROOM`] rectangles at most.
    ///
    /// Cost: a few passes over those held; full, the pairs weighed once. No allocation.
    pub(crate) fn add(&mut self, area: Rect) {
        if self.whole || area.w <= 0 || area.h <= 0 {
            return;
        }
        keep_in(&mut self.areas, &mut self.count, CHANGED_ROOM, area);
    }
}

/// Keeps `area` among the `count` first of `kept`, `most` of them at most, as a region of
/// changes: none held by another, none sharing a pixel with another, so that no pixel is counted
/// or sent twice.
///
/// 1. Held by one kept, it adds nothing; those it holds are let go.
/// 2. Each kept it shares a pixel with joins it, as their bounding rectangle, again until none does
///    (at most as many joins as kept).
/// 3. Room left, it is kept. Else, of the kept and it, the pair whose union adds the fewest pixels
///    is joined (the fewest pixels sent that did not change), and the joined one kept again by the
///    same rule: two changes far apart stay two rectangles. Slint's partial renderer bounds its
///    region of damage the same way, joining a new rectangle to the one it grows the least
///    (`DirtyRegion::add_box`); here the pair is chosen among all, the new one included.
///
/// Cost: at most `most × (most + 1) / 2` pairs weighed once, and a few passes over the kept. No
/// allocation.
fn keep_in(kept: &mut [Rect], count: &mut usize, most: usize, area: Rect) {
    let most = most.min(kept.len());
    let mut pending = area;
    // One pending rectangle at a time: a join that takes a pair puts the joined one back here,
    // the room then left for it; at most two rounds.
    loop {
        if kept[..*count].iter().any(|held| pending.within(held)) {
            return;
        }
        let mut at = 0;
        while at < *count {
            let held = kept[at];
            if held.within(&pending) {
                kept[at] = kept[*count - 1];
                *count -= 1;
            } else if pending.overlaps(&held) {
                pending = pending.bounding(&held);
                kept[at] = kept[*count - 1];
                *count -= 1;
                // The rectangle grew: those passed may share a pixel with it now.
                at = 0;
            } else {
                at += 1;
            }
        }
        if *count < most {
            kept[*count] = pending;
            *count += 1;
            return;
        }
        // Full: the pair, among the kept and the pending one (at `count`), whose union adds the
        // fewest pixels.
        let item = |at: usize, kept: &[Rect]| if at == *count { pending } else { kept[at] };
        let mut best = (0, *count, u64::MAX);
        for one in 0..=*count {
            for other in one + 1..=*count {
                let (a, b) = (item(one, kept), item(other, kept));
                let added = a
                    .bounding(&b)
                    .pixels()
                    .saturating_sub(a.pixels().saturating_add(b.pixels()));
                if added < best.2 {
                    best = (one, other, added);
                }
            }
        }
        let (one, other, _) = best;
        let joined = item(one, kept).bounding(&item(other, kept));
        if other == *count {
            // The pending one and a kept one: the kept one let go, the joined one pending.
            kept[one] = kept[*count - 1];
            *count -= 1;
        } else {
            // Two kept: both let go, the pending one kept in their room, the joined one pending.
            kept[other] = kept[*count - 1];
            *count -= 1;
            kept[one] = pending;
        }
        pending = joined;
    }
}

/// The whole of an image of `extent`.
fn image_rect(extent: LayerExtent) -> Rect {
    Rect::new(0, 0, i64::from(extent.width), i64::from(extent.height))
}

/// The pixels of `area`, cut to an image already: as a count.
fn pixels_of(area: Rect) -> usize {
    usize::try_from(area.pixels()).unwrap_or(usize::MAX)
}

/// What an image sends to the output image: the whole image, or a few rectangles cut to it, kept
/// by the rule of a region of changes ([`keep_in`]), `most` at most
/// (`editor.present.changed_rects_most`), past which the pair whose union adds the fewest pixels
/// is joined.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Areas {
    areas: [Rect; CHANGED_ROOM],
    count: usize,
    whole: bool,
    most: usize,
}

impl Areas {
    /// Nothing to send; `most` rectangles at most (one at least, [`CHANGED_ROOM`] at most), past
    /// which the pair whose union adds the fewest pixels is joined.
    const fn none(most: usize) -> Self {
        Self {
            areas: [Rect::new(0, 0, 0, 0); CHANGED_ROOM],
            count: 0,
            whole: false,
            most: if most == 0 {
                1
            } else if most < CHANGED_ROOM {
                most
            } else {
                CHANGED_ROOM
            },
        }
    }

    /// Nothing to send, in place: `most` rectangles at most from now on. Its rectangles are not
    /// touched, only forgotten.
    fn clear(&mut self, most: usize) {
        self.count = 0;
        self.whole = false;
        self.most = most.clamp(1, CHANGED_ROOM);
    }

    /// The whole image to send, in place.
    fn set_whole(&mut self) {
        self.whole = true;
        self.count = 0;
    }

    /// Becomes `changed`, cut to an image of `extent`, in place: each rectangle cut, kept by the
    /// rule of a region of changes; the whole image when the rectangles hold as many pixels as it
    /// (its rows then go in one copy).
    ///
    /// Cost: a few passes over those kept for each rectangle; no copy of the room. No
    /// allocation.
    fn cut_from(&mut self, changed: &Changed, extent: LayerExtent, most: usize) {
        self.clear(most);
        if changed.whole {
            self.set_whole();
            return;
        }
        let image = image_rect(extent);
        for area in changed.areas() {
            if let Some(area) = area.cut_to(image) {
                self.keep(area);
            }
        }
        self.whole_if_as_large(extent);
    }

    /// The whole image instead, when its rectangles hold as many pixels as an image of `extent`.
    fn whole_if_as_large(&mut self, extent: LayerExtent) {
        let pixels: usize = self.areas[..self.count]
            .iter()
            .map(|area| pixels_of(*area))
            .sum();
        if pixels >= pixel_count(extent.width, extent.height) {
            self.set_whole();
        }
    }

    /// Keeps `area` by the rule of a region of changes ([`keep_in`]), `most` rectangles at most.
    ///
    /// Cost: a few passes over those kept; full, the pairs weighed once. No allocation.
    fn keep(&mut self, area: Rect) {
        keep_in(&mut self.areas, &mut self.count, self.most, area);
    }

    /// These and `other` together, in an image of `extent`.
    fn join(&mut self, other: &Self, extent: LayerExtent) {
        if self.whole {
            return;
        }
        if other.whole {
            self.set_whole();
            return;
        }
        for area in &other.areas[..other.count] {
            self.keep(*area);
        }
        self.whole_if_as_large(extent);
    }

    /// The rectangles to send of an image of `extent`: the whole image as one when it all
    /// changed (it then holds no rectangle of its own).
    fn areas_in(&self, extent: LayerExtent) -> impl Iterator<Item = Rect> + '_ {
        self.whole
            .then_some(image_rect(extent))
            .into_iter()
            .chain(self.areas[..self.count].iter().copied())
    }

    /// The bytes its rectangles take, packed, in an image of `extent`.
    fn bytes(&self, extent: LayerExtent) -> usize {
        self.areas_in(extent).map(pixels_of).sum::<usize>() * PIXEL_BYTES
    }
}

/// Fixed (structure): the images whose changes the ledger remembers: as many as can be handed over
/// and not yet known applied, the regions of a ring and those of the ring before a growth
/// (`Handoff::spawn`, twice the images in flight). Past them, an image is sent whole.
const LEDGER_IMAGES: usize = 2 * IMAGES_IN_FLIGHT_MOST;

/// What the output image of a window holds, as the main thread knows it: what each image handed
/// over changed, by its number, and the last one known applied to the output image. An image sends
/// what it changed and what every image after the last one known applied changed: the output
/// image, which held that one or a later one, then holds this one. The method of the age of a
/// buffer (Khronos, `EGL_EXT_buffer_age`: « applications can keep track of all the regions that
/// have changed over the last n frames and [...] efficiently repair buffers »), with one image kept
/// on the GPU, written only by its submissions, in their order.
#[derive(Debug, Clone, Copy)]
struct Ledger {
    /// What each image changed, by its number modulo [`LEDGER_IMAGES`].
    changes: [Areas; LEDGER_IMAGES],
    /// The rectangles an image sends at most (`editor.present.changed_rects_most`).
    most: usize,
    /// The number of the next image.
    next: u64,
    /// The first number whose image the output image may not hold: the one after the last known
    /// applied, or the first since the output image was made.
    unknown_from: u64,
    /// The size of the images handed over last; none before the first, or once the output image
    /// was made again.
    extent: Option<LayerExtent>,
}

impl Ledger {
    /// Nothing handed over yet: the first image is sent whole; `most` rectangles an image at most.
    fn new(most: usize) -> Self {
        Self {
            changes: [Areas::none(most); LEDGER_IMAGES],
            most,
            next: 0,
            unknown_from: 0,
            extent: None,
        }
    }

    /// An image of `extent` is handed over, `changed` since the one before: its number, and what
    /// it sends, cut to `extent`. Whole when its size is not the size before (a new output image),
    /// or when more images than the ledger remembers wait to be known applied.
    ///
    /// Cost: a join of the changes of each image not known applied, a few at most. No allocation.
    fn hand(&mut self, changed: &Changed, extent: LayerExtent, sent: &mut Areas) -> u64 {
        let number = self.next;
        self.next += 1;
        let own = &mut self.changes[number as usize % LEDGER_IMAGES];
        if self.extent == Some(extent) {
            own.cut_from(changed, extent, self.most);
        } else {
            own.clear(self.most);
            own.set_whole();
        }
        self.extent = Some(extent);
        sent.clear(self.most);
        if number - self.unknown_from >= LEDGER_IMAGES as u64 {
            sent.set_whole();
            return number;
        }
        for before in self.unknown_from..=number {
            sent.join(&self.changes[before as usize % LEDGER_IMAGES], extent);
        }
        number
    }

    /// The image `number` reached the output image: it holds it, or a later one.
    fn applied(&mut self, number: u64) {
        if number >= self.unknown_from {
            self.unknown_from = number + 1;
        }
    }

    /// The output image was made again: it holds nothing, the next image is sent whole, and an
    /// image handed over before tells nothing of it.
    fn forget(&mut self) {
        self.unknown_from = self.next;
        self.extent = None;
    }
}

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
    /// The rectangles written there, packed one after the other, each cut to the image.
    changed: Areas,
    /// The number of the image written there, in the order the main thread hands them over.
    number: u64,
    /// Whether its rectangles reached the output image: set by the thread of presentation when
    /// the submission that copies them is accepted, read by the main thread when it comes back.
    applied: bool,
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
    wake: WakeSender,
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
    /// The rectangles an image of a window sends at most (`editor.present.changed_rects_most`).
    changed_most: usize,
    /// The wait of the threads of presentation for the token of its queue, each wait bounded by
    /// `editor.present.busy_wait_most_us`.
    token_wait: Arc<TokenWait>,
    /// How long the end of a thread of presentation is waited for (`editor.present.close_wait_ms`,
    /// as the end of the device), and the limit of the close of the editor, once it closes.
    end_wait: Duration,
    end_by: Option<Instant>,
    /// The times of presentation the next presenter made keeps, at most: set by the main window
    /// before its presenter while the journal of the events is open (the journal of the images),
    /// taken by that presenter; none for every other window.
    pub(crate) keep_times: usize,
    /// The images in flight the link of a window to the screen keeps
    /// (`editor.present.link_latency_images`, read as each presenter is made), and the updates with
    /// nothing to show after which it rests (`editor.present.rest_updates`).
    pub(crate) link_latency: u8,
    pub(crate) rest_updates: u64,
}

impl Gpu {
    /// The device of `adapter`, on the path [`API`], and its queue; `wake` wakes the loop of the
    /// main thread for the threads of presentation; each window has `images` images in flight,
    /// one at least, [`IMAGES_IN_FLIGHT_MOST`] at most; an update read past its deadline still
    /// gets `late_retries` sendings again, the queue busy, each wait for its token at most
    /// `busy_wait_most`. Off the images.
    pub(crate) fn open(
        adapter: &AdapterInfo,
        wake: WakeSender,
        (images, assumed_period_ms, late_retries, changed_most): (usize, f32, u32, usize),
        (display_margin, close_wait, busy_wait_most): (Duration, Duration, Duration),
    ) -> Result<Self, String> {
        let opened = open_device(adapter, close_wait)?;
        let queue = opened
            .device
            .queue(0)
            .map_err(|error| refused("the queue", error))?;
        let (retired, retired_in) = channel();
        // Until the window says its own.
        let usual = PresentSettings::default();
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
            changed_most,
            token_wait: Arc::new(TokenWait::new(busy_wait_most)),
            end_wait: close_wait,
            end_by: None,
            keep_times: 0,
            link_latency: usual.link_latency(),
            rest_updates: usual.rest_updates.into(),
        })
    }

    /// The link of the windows to the screen, as `settings` say now.
    pub(crate) fn set_link(&mut self, settings: &PresentSettings) {
        self.link_latency = settings.link_latency();
        self.rest_updates = settings.rest_updates.into();
    }

    /// The rectangles an image sends at most, for the presenters made from now on
    /// (`editor.present.changed_rects_most`, read at the creation of each presenter).
    pub(crate) fn set_changed_most(&mut self, most: u32) {
        self.changed_most = usize::try_from(most).unwrap_or(usize::MAX);
    }

    /// The editor closes: the threads of presentation, then the end of the device, are waited for
    /// until `until` at the latest.
    pub(crate) fn closes_by(&mut self, until: Instant) {
        self.device.close_by(until);
        self.end_by = Some(until);
    }

    /// Until when the end of a thread of presentation asked now is waited for.
    fn ends_until(&self) -> Instant {
        let own = Instant::now() + self.end_wait;
        self.end_by.map_or(own, |by| own.min(by))
    }

    /// What wakes the loop of the main thread.
    pub(crate) fn wake(&self) -> WakeSender {
        self.wake.clone()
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

    /// Gives back what was let go and the GPU still read then: nothing else runs the service point
    /// while no window presents by this device. One comparison when nothing waits. A refusal is said
    /// once and what waits left to the end of the device: no window shows by it.
    pub(crate) fn give_back_retired(&mut self) {
        if !self.retiring.is_empty()
            && let Err(why) = self.service()
        {
            t3dd_base::say_error!("t3dd-editor: what the main window let go is kept: {why}");
            self.retiring.clear();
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

/// The adapter the editor opens: one at the floor of the engine that drives a screen, the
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
        close_wait,
        close_step: CLOSE_STEP,
        snapshots: EPOCH_SNAPSHOTS,
        table_cases: TABLE_CASES,
        sampler_cases: SAMPLER_CASES,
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
    /// What each image handed over changed, until the output image is known to hold it.
    ledger: Ledger,
    /// What was sent to the GPU so far.
    sent: Sent,
}

/// What a presenter sent to the GPU: the images, their bytes in all, and those of the last image
/// with the count of its rectangles and when it was handed over, in seconds of the clock of the
/// display (the clock of the times the screen shows the images at: a measure reads them from it).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Sent {
    pub(crate) images: u64,
    pub(crate) bytes: u64,
    pub(crate) last_bytes: usize,
    /// The rectangles of the last image; none when it was sent whole.
    pub(crate) last_areas: Option<usize>,
    pub(crate) last_handed_at: f64,
}

impl Sent {
    /// What was sent in all, `later` sent after these; the last image of the later when it sent one.
    pub(crate) fn after(self, later: Self) -> Self {
        let last = if later.images > 0 { later } else { self };
        Self {
            images: self.images + later.images,
            bytes: self.bytes + later.bytes,
            ..last
        }
    }
}

/// The times of presentation a presenter kept (the journal of the images): each time in seconds of
/// the clock of the display, and whether the image showed (else a later one showed first, or the
/// time is estimated); and the times lost past what it kept.
#[derive(Debug, Default)]
pub(crate) struct KeptTimes {
    pub(crate) times: Vec<(f64, bool)>,
    pub(crate) lost: u64,
    /// The times the surface itself lost, more waiting than its history holds.
    pub(crate) surface_lost: u64,
}

impl KeptTimes {
    /// Adds those of a presenter made after.
    pub(crate) fn add(&mut self, later: Self) {
        self.times.extend(later.times);
        self.lost += later.lost;
        self.surface_lost += later.surface_lost;
    }
}

impl Presenter {
    /// The presenter of `window`, its images of `extent` pixels; its upload ring holds images of
    /// `largest_pixels` pixels without being made again; its `layer` ([`layer`]); its display
    /// link at the rate of the screen of the window, waking its thread of presentation. On the
    /// main thread. Off the images: it makes a thread, a surface, a ring and pools.
    pub(crate) fn new(
        gpu: &mut Gpu,
        window: &SystemWindow,
        (extent, largest_pixels): (LayerExtent, usize),
        layer: &LayerDesc,
        main: MainThreadMarker,
    ) -> Result<Self, String> {
        let proxy = gpu.wake.clone();
        let wake = Box::new(move || {
            // A loop already ended wakes for nothing.
            proxy.send(Wake::Presentation);
        });
        // The regions of a window alive at once: those of its ring, and as many of the ring before
        // a growth, given back by the thread after it.
        let images = gpu.images;
        let mut handoff = Handoff::spawn(
            PRESENT_THREAD,
            (
                images.saturating_mul(crate::numbers::TWICE_USIZE),
                gpu.late_retries,
                gpu.end_wait,
            ),
            Arc::clone(&gpu.token_wait),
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
        // Above the surface of the engine, which may still live when the window is taken back.
        surface.raise(main);
        let rate = link_rate(screen_period_ms(window, gpu.assumed_period_ms));
        // The link lives with the surface; only paused at rest, and started again.
        let link = surface
            .display_link(
                &DisplayLinkDesc {
                    latency_frames: gpu.link_latency,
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
            kept: KeptTimes {
                times: Vec::with_capacity(core::mem::take(&mut gpu.keep_times)),
                lost: 0,
                surface_lost: 0,
            },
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
            ledger: Ledger::new(gpu.changed_most),
            sent: Sent::default(),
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
            changed: Areas::none(0),
            number: 0,
            applied: false,
        }));
    }

    /// Its window closes: its thread ends, its surface with it, here; its output image and its
    /// ring are let go, given back by the device once the GPU is done with them. Off the images:
    /// it waits for its thread to end its turn.
    pub(crate) fn close(self, gpu: &mut Gpu) -> Result<(), String> {
        self.close_keeping_times(gpu).map(drop)
    }

    /// [`Self::close`], giving back the times of presentation its thread kept.
    pub(crate) fn close_keeping_times(self, gpu: &mut Gpu) -> Result<KeptTimes, String> {
        let Self {
            handoff,
            ring,
            free,
            opened,
            ..
        } = self;
        let screen = handoff.finish(gpu.ends_until())?;
        // Its regions let go, then its ring with the last of them, before the service point.
        drop((free, opened, ring));
        let mut kept = KeptTimes::default();
        if let Some(screen) = screen {
            screen.retirer.retire(screen.output)?;
            kept = screen.kept;
            kept.surface_lost = screen
                .surface
                .as_ref()
                .map_or(0, |surface| surface.counters().times_lost);
        }
        gpu.service()?;
        Ok(kept)
    }

    /// The size of the images it presents, in pixels: the one asked last.
    pub(crate) fn extent(&self) -> LayerExtent {
        self.extent
    }

    /// The size the layer of its surface took last, in pixels: behind the one asked while the
    /// surface is lent for it.
    #[cfg(feature = "self-test")]
    pub(crate) fn taken(&self) -> LayerExtent {
        self.taken
    }

    /// Follows the screen of its window, of period `period_ms`: its link asked the rate of that
    /// screen when it changed (a window moved to another screen, a screen whose rate changed), so
    /// that it never runs at the rate of the screen it opened on. On the main thread.
    ///
    /// Refused, the journal says it, once. Cost: one comparison; when the rate changed, one message
    /// to the link.
    pub(crate) fn follow_screen(&mut self, period_ms: f32, main: MainThreadMarker) {
        follow_rate(&(&self.link, main), &mut self.rate, period_ms);
    }

    /// Follows its window onto another screen, of period `period_ms`: its link made anew, then
    /// asked the rate of that screen. A screen unplugged moves its windows, never hidden, to
    /// another: the link before may stay on the screen gone, and no update would ever come. What
    /// is refused, the journal says it. On the main thread, off the image.
    pub(crate) fn change_screen(&mut self, period_ms: f32, main: MainThreadMarker) {
        change_screen(&(&self.link, main), &mut self.rate, period_ms);
    }

    /// Makes its link anew, its window back in sight: a display that slept, or was plugged again,
    /// may leave the link before on what the display was, and no update would ever come. Refused,
    /// the link before stays, and the journal says it. On the main thread, off the image.
    pub(crate) fn renew_link(&self, main: MainThreadMarker) {
        renew_link(&(&self.link, main));
    }

    /// Says whether its window is hidden, before an image is handed over ([`Handoff::set_hidden`]).
    pub(crate) fn set_hidden(&self, hidden: bool) {
        self.handoff.set_hidden(hidden);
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
        // At rest, the link pauses: its target no longer wakes the loop.
        if !self.paused && self.handoff.at_rest(gpu.rest_updates) {
            self.link
                .set_paused(true, main)
                .map_err(|error| refused("the pause of the display link", error))?;
            self.paused = true;
        }
        // The size the layer took: the next images are composed at it, the first one whole, into
        // the output image made for it.
        if let Some(taken) = made {
            self.extent = taken;
            self.taken = taken;
            self.ledger.forget();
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
            if region.applied {
                self.ledger.applied(region.number);
            }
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

    /// Hands `pixels` over, an image of the size asked in the layer's format, rows packed, all of
    /// it changed: written whole into a region of the ring; true. False when no region is free yet
    /// ([`Self::ready`]): the loop is woken when one is.
    ///
    /// Cost: one service point of the device; one copy of the pixels into the upload ring; one
    /// send. No allocation, no wait.
    pub(crate) fn present(&mut self, gpu: &mut Gpu, pixels: &[u8]) -> Result<bool, String> {
        let extent = self.extent;
        if pixels.len() != image_bytes(extent) {
            return Err(format!(
                "an image of {} bytes for a surface of {}x{} pixels",
                pixels.len(),
                extent.width,
                extent.height
            ));
        }
        // Whole: one copy, the rows already packed as the ring takes them.
        self.hand_over(gpu, &Changed::whole(), &mut |_, out| {
            if let Some(place) = out.get_mut(..pixels.len()) {
                place.write_copy_of_slice(pixels);
            }
        })
    }

    /// Hands `image` over, of the size asked, of which only the rectangles `changed` differ from
    /// the image handed over before: those rectangles, with those of the images before that the
    /// output image is not known to hold yet ([`Ledger`]), are written into a region of the ring,
    /// their rows packed; true. False when no region is free yet ([`Self::ready`]): the loop is
    /// woken when one is.
    ///
    /// Cost: one service point of the device; one copy of the rows of the rectangles sent into the
    /// upload ring; one send. No allocation, no wait.
    pub(crate) fn present_changed(
        &mut self,
        gpu: &mut Gpu,
        image: &Canvas,
        changed: &Changed,
    ) -> Result<bool, String> {
        let extent = self.extent;
        if (image.width(), image.height()) != (extent.width, extent.height) {
            return Err(format!(
                "an image of {}x{} pixels for a surface of {}x{} pixels",
                image.width(),
                image.height(),
                extent.width,
                extent.height
            ));
        }
        self.hand_over(gpu, changed, &mut |sent, out| {
            let mut at = 0;
            for area in sent.areas_in(extent) {
                image.rows_of(area.numbers(), &mut |row| {
                    if let Some(place) = out.get_mut(at..at + row.len()) {
                        place.write_copy_of_slice(row);
                    }
                    at += row.len();
                });
            }
        })
    }

    /// Hands an image over, `changed` since the one before: what is to be sent worked out by the
    /// ledger, written by `write` into a region of the ring, which it fills.
    fn hand_over(
        &mut self,
        gpu: &mut Gpu,
        changed: &Changed,
        write: &mut dyn FnMut(&Areas, &mut [core::mem::MaybeUninit<u8>]),
    ) -> Result<bool, String> {
        gpu.service()?;
        if !self.open_region(gpu)? {
            self.handoff.ask_wake();
            return Ok(false);
        }
        let Some(mut region) = self.opened.take() else {
            return Ok(false);
        };
        let extent = self.extent;
        // Worked out where it goes, the room of the rectangles never copied.
        let number = self.ledger.hand(changed, extent, &mut region.changed);
        let sent = &region.changed;
        let bytes = sent.bytes(extent);
        region.offset = 0;
        if bytes > 0 {
            let _zone = t3dd_profiling::cpu_zone!("editor.image.copy_to_ring");
            let mut slice =
                region
                    .ring
                    .ring
                    .upload_slice(region.index, bytes)
                    .map_err(|refusal| {
                        format!(
                            "a slice of the upload ring: refused ({}, {refusal:?})",
                            refusal.code()
                        )
                    })?;
            write(sent, slice.bytes());
            region.offset = slice.offset();
        }
        let last_areas = (!region.changed.whole).then_some(region.changed.count);
        region.number = number;
        region.applied = false;
        self.sent = Sent {
            images: self.sent.images + 1,
            bytes: self.sent.bytes + bytes as u64,
            last_bytes: bytes,
            last_areas,
            last_handed_at: CACurrentMediaTime(),
        };
        self.handoff.post(region, extent)?;
        self.wake_link()?;
        Ok(true)
    }

    /// What it sent to the GPU so far.
    pub(crate) fn sent(&self) -> Sent {
        self.sent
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
    /// The times of presentation kept for the journal of the images, room reserved once; none
    /// when the journal is off.
    kept: KeptTimes,
}

impl Screen for WindowScreen {
    type Image = Region;
    type Lent = LentSurface;

    /// The deadline of rendering of the update, brought from the clock of Core Animation to the
    /// thread's, less `margin` (`editor.present.display_margin_ms`) ([`taken_until`]).
    ///
    /// Cost: the update read; one read of each clock. No allocation.
    fn updated(&mut self) -> Option<Instant> {
        let surface = self.surface.as_mut()?;
        let update = surface.link_update()?;
        // The journal of the images: each time the screen gave, within the room reserved.
        let kept = &mut self.kept;
        if kept.times.capacity() > 0 {
            surface.take_presented_times(&mut |time| {
                if kept.times.len() < kept.times.capacity() {
                    kept.times
                        .push((time.seconds, time.kind == PresentedKind::Displayed));
                } else {
                    kept.lost += 1;
                }
            });
        }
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
    /// is kept and [`Shown::Busy`] said: the thread sends it again (`009-editeur`).
    ///
    /// Cost: one look at the output image; one batch opened; an image taken, whose wait the
    /// layer bounds; two copies and a presentation encoded; one submission
    /// ([`Self::submit`]). No allocation.
    fn show(&mut self, region: &mut Region) -> Result<Shown, Failure> {
        let _zone = t3dd_profiling::cpu_zone!("editor.image.present");
        let Some(device) = self.device.upgrade() else {
            return Err(Failure::before_sending(
                "the device ended before its window".to_owned(),
            ));
        };
        let Some(surface) = self.surface.as_mut() else {
            return Ok(Shown::Later);
        };
        let ready = device
            .is_ready(self.output)
            .map_err(|error| Failure::before_sending(refused("the output image", error)))?;
        if !ready {
            return Ok(Shown::Later);
        }
        let pool = &mut self.pools[self.next];
        let mut batch = match device.open_batch(pool, BatchKind::Image) {
            Ok(batch) => batch,
            Err(BridgeError::PoolBusy) => return Ok(Shown::Later),
            Err(error) => return Err(Failure::before_sending(refused("a batch", error))),
        };
        let asked = Instant::now();
        let Some(image) = surface.acquire() else {
            let acquired_in = asked.elapsed();
            let _ = pool.discard(batch);
            return Ok(Shown::NoImage { acquired_in });
        };
        let acquired_in = asked.elapsed();
        let extent = surface.extent();
        let sent = (region.ring.ring.slot(), region.offset, &region.changed);
        if let Err(error) = encode(
            &device,
            &mut batch,
            surface,
            (sent, extent, self.output),
            image,
        ) {
            let _ = pool.discard(batch);
            return Err(Failure::before_sending(refused(
                "the commands of the image",
                error,
            )));
        }
        self.batches.push(batch);
        self.acquired_in = acquired_in;
        self.submit(&device, region)
    }

    /// Submits again the batch the busy queue refused, kept as it was made.
    ///
    /// Cost: one submission. No allocation.
    fn send_again(&mut self, region: &mut Region) -> Result<Shown, Failure> {
        let Some(device) = self.device.upgrade() else {
            return Err(Failure::before_sending(
                "the device ended before its window".to_owned(),
            ));
        };
        if self.batches.is_empty() {
            return Err(Failure::before_sending(
                "no batch kept to send again".to_owned(),
            ));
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
    fn submit(&mut self, device: &BridgeDevice, region: &mut Region) -> Result<Shown, Failure> {
        let pool = &mut self.pools[self.next];
        match device.submit(&mut self.batches, &[], &mut self.spent) {
            Ok(value) => {
                region.after = value;
                // Its rectangles are in the output image, in the order of the submissions.
                region.applied = true;
            }
            Err(BridgeError::QueueBusy) => return Ok(Shown::Busy),
            Err(error) => {
                // Thrown away, the image of the update goes back to the surface, held.
                for batch in self.batches.drain(..) {
                    let _ = pool.discard(batch);
                }
                return Err(Failure::in_sending(refused("the submission", error)));
            }
        }
        while let Some(spent) = self.spent.pop() {
            pool.recycle(spent).map_err(|error| {
                Failure::in_sending(refused("the parts of a batch back to their pool", error))
            })?;
        }
        self.next = (self.next + 1) % self.pools.len();
        Ok(Shown::Presented {
            acquired_in: self.acquired_in,
        })
    }
}

/// Lets go the images `surface` holds, acquired and not presented, and gives how many: the one
/// place the editor does it, after an image put off by a busy queue
/// (`016-editeur-boucle-d-image-et-presentation.md`, point 4), through the bridge's
/// `BridgeSurface::let_go_held`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
/// The image of the newest update, the updates waiting and the generation of the surface are kept.
///
/// Cost: one receive per image held, and one more. No allocation.
fn let_go_held_images(surface: &mut BridgeSurface) -> u32 {
    surface.let_go_held()
}

/// The commands of one image: each rectangle `sent` (the ring, where its rows start, the
/// rectangles packed there) copied from the upload into the output image of `extent`, which keeps
/// the rest from the images before; then the output image copied whole into the image of the
/// surface, on the GPU, and presented. The copies wait for the copies before them that touch the
/// same image (the resources of the bridge are not tracked by the driver); those of the rectangles,
/// which write the same pixels where they overlap, need no cut between them.
fn encode(
    device: &BridgeDevice,
    batch: &mut NativeBatch,
    surface: &mut BridgeSurface,
    ((ring, offset, areas), extent, output): ((NativeSlot, u64, &Areas), LayerExtent, NativeSlot),
    image: SurfaceImage,
) -> Result<(), BridgeError> {
    batch.cut(device, &COPY_AFTER_COPY)?;
    let mut at = offset;
    for area in areas.areas_in(extent) {
        // Cut to the image: its numbers are those of pixels of the image, none below zero.
        let texels = |value: i64| u32::try_from(value).unwrap_or_default();
        let (origin, size) = (
            [texels(area.x), texels(area.y)],
            [texels(area.w), texels(area.h)],
        );
        let bytes_per_row = (size[0] as usize * PIXEL_BYTES) as u64;
        batch.copy_buffer_to_texture(
            device,
            &BufferToTexture {
                source: ring,
                source_offset: at,
                bytes_per_row,
                destination: output,
                origin,
                extent: size,
            },
        )?;
        at += bytes_per_row * u64::from(size[1]);
    }
    batch.cut(device, &COPY_AFTER_COPY)?;
    batch.present(device, surface, Some(output), image, None)
}

/// Until when the image of `update` takes an image handed over, on the clock of `now`, the clock of
/// Core Animation reading `media_now` at the same moment: its deadline of rendering (the time
/// the system gives to have the image rendered, docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md §3.12, E), less `margin`
/// (`editor.present.display_margin_ms`); not the time it expects the image to show, a period
/// later, by which an image presented would show a period late. `now` itself when the deadline is
/// past.
fn taken_until(update: &LinkUpdate, media_now: f64, now: Instant, margin: Duration) -> Instant {
    let left = Duration::try_from_secs_f64(update.render_deadline - media_now)
        .unwrap_or(Duration::ZERO)
        .saturating_sub(margin);
    now.checked_add(left).unwrap_or(now)
}

/// What a window asks of its display link as it goes from a screen to another.
trait WindowLink {
    /// Makes the link anew, its settings kept; the link before stays when it is refused.
    fn renew(&self) -> Result<(), BridgeError>;

    /// Asks the link the range of rates `rate`.
    fn set_rate_range(&self, rate: FrameRateRange) -> Result<(), BridgeError>;
}

impl WindowLink for (&DisplayLinkControl, MainThreadMarker) {
    fn renew(&self) -> Result<(), BridgeError> {
        self.0.renew(self.1)
    }

    fn set_rate_range(&self, rate: FrameRateRange) -> Result<(), BridgeError> {
        self.0.set_rate_range(rate, self.1)
    }
}

/// Says in the journal what a display link refused, if it did: never a failure of the window.
fn say_refused(came: Result<(), String>) {
    if let Err(message) = came {
        t3dd_base::say_error!("t3dd-editor: {message}");
    }
}

/// Makes `link` anew; refused, the link before stays: a line of the journal, never a failure.
fn renew_link(link: &impl WindowLink) {
    let renewed = link.renew();
    say_refused(
        renewed.map_err(|error| refused("the display link of the window, made anew", error)),
    );
}

/// Asks `link`, which asked `kept`, the rate of a screen of period `period_ms` when it is another:
/// once, refused or not (a link ended refuses every rate): a line of the journal, never a failure.
fn follow_rate(link: &impl WindowLink, kept: &mut FrameRateRange, period_ms: f32) {
    if let Some(rate) = rate_change(*kept, period_ms) {
        *kept = rate;
        let asked = link.set_rate_range(rate);
        say_refused(asked.map_err(|error| refused("the rate of the display link", error)));
    }
}

/// Follows a window onto another screen, of period `period_ms`: `link` made anew, whatever the
/// rate, then asked the rate of that screen.
fn change_screen(link: &impl WindowLink, kept: &mut FrameRateRange, period_ms: f32) {
    renew_link(link);
    follow_rate(link, kept, period_ms);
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
pub(crate) fn screen_pixels(window: &SystemWindow) -> Option<usize> {
    window
        .screen()
        .map(|screen| pixel_count(screen.size.width, screen.size.height))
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

    /// The link of a window of a test: what it was asked, in order; ended, it refuses all
    /// of it if `refuses`.
    struct AskedLink {
        asked: std::cell::RefCell<Vec<&'static str>>,
        refuses: bool,
    }

    impl WindowLink for AskedLink {
        fn renew(&self) -> Result<(), BridgeError> {
            self.asked("anew")
        }

        fn set_rate_range(&self, _: FrameRateRange) -> Result<(), BridgeError> {
            self.asked("rate")
        }
    }

    impl AskedLink {
        fn asked(&self, what: &'static str) -> Result<(), BridgeError> {
            self.asked.borrow_mut().push(what);
            if self.refuses {
                Err(BridgeError::LinkEnded)
            } else {
                Ok(())
            }
        }
    }

    /// A window that changes screen without ever being covered (its screen unplugged) has its link
    /// made anew, at the same rate too; a link that refuses to be made anew, then its rate, is asked
    /// each once, and gives no failure to its window, which goes on. Fault to see failing: only the
    /// rate asked (the link stays silent).
    #[test]
    fn a_window_on_another_screen_has_its_link_made_anew() {
        for refuses in [false, true] {
            let link = AskedLink {
                asked: std::cell::RefCell::default(),
                refuses,
            };
            let mut kept = link_rate(1000.0 / 60.0);
            change_screen(&link, &mut kept, 1000.0 / 60.0);
            assert_eq!(link.asked.take(), ["anew"], "a screen of the same rate");
            change_screen(&link, &mut kept, 1000.0 / 120.0);
            assert_eq!(
                link.asked.take(),
                ["anew", "rate"],
                "a screen of another rate"
            );
            assert_eq!(kept, link_rate(1000.0 / 120.0));
            follow_rate(&link, &mut kept, 1000.0 / 120.0);
            assert!(link.asked.take().is_empty(), "the rate asked once");
        }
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

    /// The rectangles an image sends at most, by default.
    const MOST: usize = PresentSettings::CHANGED_RECTS_MOST_DEFAULT as usize;

    const IMAGE: LayerExtent = LayerExtent {
        width: 100,
        height: 80,
    };

    /// An image handed over to `ledger`, of the size of [`IMAGE`]: its number, and what it sends.
    fn hand(ledger: &mut Ledger, changed: &Changed) -> (u64, Areas) {
        hand_at(ledger, changed, IMAGE)
    }

    /// An image of `extent` handed over to `ledger`: its number, and what it sends.
    fn hand_at(ledger: &mut Ledger, changed: &Changed, extent: LayerExtent) -> (u64, Areas) {
        let mut sent = Areas::none(MOST);
        let number = ledger.hand(changed, extent, &mut sent);
        (number, sent)
    }

    /// `changed`, cut to [`IMAGE`].
    fn areas_of(changed: &Changed) -> Areas {
        let mut areas = Areas::none(MOST);
        areas.cut_from(changed, IMAGE, MOST);
        areas
    }

    /// Changes of the rectangles `areas`.
    fn changes(areas: &[(i64, i64, i64, i64)]) -> Changed {
        let mut changed = Changed::none();
        for area in areas {
            changed.add(Rect::new(area.0, area.1, area.2, area.3));
        }
        changed
    }

    /// The rectangles sent, as the drawings give them.
    fn sent(areas: &Areas) -> Vec<(i64, i64, i64, i64)> {
        areas.areas_in(IMAGE).map(|area| area.numbers()).collect()
    }

    /// The fault: the whole image was copied into the ring and sent at every image. Once the
    /// output image is known to hold the image before, an image sends what it changed alone; the
    /// first image of an output image is sent whole.
    #[test]
    fn only_the_rectangles_changed_are_sent_once_the_output_image_holds_the_image_before() {
        let mut ledger = Ledger::new(MOST);
        let (first, whole) = hand(&mut ledger, &changes(&[(1, 2, 3, 4)]));
        assert!(whole.whole, "the first image fills the output image");
        assert_eq!(whole.bytes(IMAGE), 100 * 80 * PIXEL_BYTES);
        ledger.applied(first);
        let (_, sent_now) = hand(&mut ledger, &changes(&[(10, 10, 5, 2)]));
        assert_eq!(sent(&sent_now), [(10, 10, 5, 2)]);
        assert_eq!(sent_now.bytes(IMAGE), 5 * 2 * PIXEL_BYTES);
        // Nothing changed, nothing sent.
        let mut ledger = Ledger::new(MOST);
        let (first, _) = hand(&mut ledger, &Changed::none());
        ledger.applied(first);
        assert_eq!(hand(&mut ledger, &Changed::none()).1.bytes(IMAGE), 0);
    }

    /// The images handed over and not yet known in the output image (replaced, put off by a busy
    /// queue, or still on their way) have their changes sent again with the next one, until one
    /// is known applied; a rectangle cut to the image.
    #[test]
    fn the_changes_of_the_images_not_known_applied_are_sent_again() {
        let mut ledger = Ledger::new(MOST);
        let (first, _) = hand(&mut ledger, &Changed::none());
        ledger.applied(first);
        let (_, one) = hand(&mut ledger, &changes(&[(0, 0, 10, 10)]));
        assert_eq!(sent(&one), [(0, 0, 10, 10)]);
        let (two, both) = hand(&mut ledger, &changes(&[(90, 70, 20, 20)]));
        assert_eq!(
            sent(&both),
            [(0, 0, 10, 10), (90, 70, 10, 10)],
            "cut to the image"
        );
        ledger.applied(two);
        // An image known applied late, older than the last: it tells nothing more.
        ledger.applied(first);
        let (_, three) = hand(&mut ledger, &changes(&[(50, 50, 1, 1)]));
        assert_eq!(sent(&three), [(50, 50, 1, 1)]);
    }

    /// An output image made again (a new size) holds nothing: the next image is sent whole, and an
    /// image applied before it tells nothing of it; past the images the ledger remembers, whole.
    #[test]
    fn a_new_output_image_or_too_many_images_not_known_applied_send_the_whole_image() {
        let mut ledger = Ledger::new(MOST);
        let (first, _) = hand(&mut ledger, &Changed::none());
        let (second, _) = hand(&mut ledger, &changes(&[(1, 1, 1, 1)]));
        ledger.forget();
        ledger.applied(first);
        ledger.applied(second);
        let (_, after) = hand(&mut ledger, &changes(&[(1, 1, 1, 1)]));
        assert!(after.whole, "made again: whole");
        // Another size: whole.
        let other = LayerExtent {
            width: 50,
            height: 40,
        };
        assert!(
            hand_at(&mut ledger, &changes(&[(1, 1, 1, 1)]), other)
                .1
                .whole
        );
        // None known applied over more images than remembered: whole.
        let mut ledger = Ledger::new(MOST);
        let (first, _) = hand(&mut ledger, &Changed::none());
        ledger.applied(first);
        // As many as it remembers: their rectangles; one more: whole.
        for _ in 0..LEDGER_IMAGES {
            assert!(!hand(&mut ledger, &changes(&[(1, 1, 1, 1)])).1.whole);
        }
        assert!(hand(&mut ledger, &changes(&[(1, 1, 1, 1)])).1.whole);
    }

    /// A rectangle held by another is sent once; one that holds others takes their place; as
    /// many pixels as the image, whole.
    #[test]
    fn a_rectangle_held_by_another_is_sent_once() {
        let held = areas_of(&changes(&[(0, 0, 10, 10), (2, 2, 3, 3)]));
        assert_eq!(sent(&held), [(0, 0, 10, 10)]);
        let holding = areas_of(&changes(&[(2, 2, 3, 3), (6, 6, 1, 1), (0, 0, 10, 10)]));
        assert_eq!(sent(&holding), [(0, 0, 10, 10)]);
        let large = areas_of(&changes(&[(0, 0, 100, 40), (0, 40, 100, 40)]));
        assert!(large.whole, "the rows of the whole image in one copy");
    }

    /// Whether no two of `areas` share a pixel.
    fn apart(areas: &[(i64, i64, i64, i64)]) -> bool {
        let share = |a: &(i64, i64, i64, i64), b: &(i64, i64, i64, i64)| {
            a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
        };
        areas
            .iter()
            .enumerate()
            .all(|(at, one)| areas[at + 1..].iter().all(|other| !share(one, other)))
    }

    /// The fault: past the bound, a new rectangle far away joined a kept one across the image.
    /// Sixteen small ones grouped in a corner and one far away: the far one stays as it is, and
    /// no rectangle reaches across the image.
    #[test]
    fn past_the_bound_a_rectangle_far_away_is_not_stretched_across_the_image() {
        let far = (90, 70, 10, 10);
        let mut given: Vec<_> = (0..MOST as i64)
            .map(|at| (3 * (at % 4), 3 * (at / 4), 2, 2))
            .collect();
        given.push(far);
        let kept = sent(&areas_of(&changes(&given)));
        assert_eq!(kept.len(), MOST, "{kept:?}");
        assert!(kept.contains(&far), "{kept:?}");
        assert!(
            kept.iter().all(|area| area.2 < 50 && area.3 < 50),
            "{kept:?}"
        );
        // As the drawings give them, past their room, the same rule.
        let mut drawn = Changed::none();
        for at in 0..CHANGED_ROOM as i64 {
            drawn.add(Rect::new(3 * (at % 8), 3 * (at / 8), 2, 2));
        }
        drawn.add(Rect::new(1_000, 500, 10, 10));
        assert_eq!(drawn.areas().len(), CHANGED_ROOM);
        assert!(
            drawn.areas().contains(&Rect::new(1_000, 500, 10, 10)),
            "the far one kept"
        );
        assert!(drawn.areas().iter().all(|area| area.w < 100), "none across");
    }

    /// The fault: a rectangle joined to another came to share pixels with a third, counted and
    /// sent twice. After a join, no two rectangles share a pixel.
    #[test]
    fn after_a_join_no_two_rectangles_share_a_pixel() {
        let (a, b) = ((0, 0, 10, 10), (8, 11, 10, 10));
        let mut given = vec![a, b];
        given.extend((0..MOST as i64 - 2).map(|at| (30 + 5 * at, 60, 1, 1)));
        // Under the first, by the side of the second: joined to the first, the join reaches the
        // second.
        given.push((0, 12, 6, 1));
        let kept = sent(&areas_of(&changes(&given)));
        assert!(kept.len() <= MOST, "{kept:?}");
        assert!(apart(&kept), "{kept:?}");
    }

    /// The fault: rectangles that share pixels counted those pixels twice, and the image was sent
    /// whole while their union was smaller than it. They are joined first; the whole image is sent
    /// only when what is sent covers it.
    #[test]
    fn the_whole_image_is_sent_only_when_the_changes_cover_it() {
        // Two that share half of their pixels: 9 600 counted, 7 200 in their union, of 8 000.
        let two = areas_of(&changes(&[(0, 0, 60, 80), (30, 0, 60, 80)]));
        assert!(!two.whole, "{:?}", sent(&two));
        assert_eq!(sent(&two), [(0, 0, 90, 80)]);
        let all = areas_of(&changes(&[(0, 0, 60, 80), (30, 0, 70, 80)]));
        assert!(all.whole, "their union is the image");
    }

    /// What an image sends is worked out with no allocation, its rectangles joined over the images
    /// not known applied: in the steady state of the editor, nothing is allocated per image.
    #[test]
    fn what_an_image_sends_is_worked_out_without_allocating() {
        let mut ledger = Ledger::new(MOST);
        let (first, _) = hand(&mut ledger, &Changed::none());
        ledger.applied(first);
        let changed = changes(&[(0, 0, 10, 10), (20, 20, 5, 5), (90, 70, 20, 20)]);
        let mut sent = Areas::none(MOST);
        let counted = allocation_counter::measure(|| {
            for _ in 0..100 {
                let number = ledger.hand(&changed, IMAGE, &mut sent);
                assert!(sent.bytes(IMAGE) > 0);
                ledger.applied(number.saturating_sub(1));
            }
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }
}
