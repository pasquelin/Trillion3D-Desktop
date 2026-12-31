//! The surface of a window: the presentation layer of Metal, its image to present, and its
//! display link (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/012-gpu-suite-la-surface-ne-peut-pas-survivr.md` §3.20, demands 1, 2 and 5; F21 of the audit: P83, P84, P86,
//! P87, P111, P112, P150, P154 to P158, P169, P170, P177, P181, P185 to P189).
//!
//! **What the main thread holds.** A view of AppKit or of UIKit is an object of the main thread.
//! It lives in **the table of the main thread** of this crate (a `thread_local!`, touched only
//! once `MainThreadMarker` exists, so only the main thread's is ever read): one entry per surface
//! of a window holds its child view (AppKit) or the layer it added under the view's (UIKit), its
//! display link and the link's target, and the generation of its link. The surface holds only
//! the rank of its entry, a flag "finished" it shares with the entry, the layer and the receiving
//! side of the link's sink. No borrow of the table nests in another: the target of a link never touches
//! it, and no message that may call back into this crate is sent while it is borrowed.
//!
//! **The layer** (`CAMetalLayer`) is declared `Sendable` by Apple: the surface keeps it, and
//! takes its images (`nextDrawable`) on the thread that holds the surface, which may move (the
//! mark P177). Its attachment, its size and its link are set on the main thread, with the marker of
//! `objc2` (P154): those functions take a [`MainThreadMarker`], which exists only on the main
//! thread, and [`main_thread`] refuses by its name elsewhere (`gpu.not_main_thread`).
//!
//! **The display link** (`CADisplayLink`, the one of the child view under AppKit) says when the
//! display refreshes, and gives no image: `acquire` always takes the image of the layer
//! (`nextDrawable`), whether the updates of the link come or not. The link of Core Animation that gives
//! the images itself (`CAMetalDisplayLink`) forbids `nextDrawable` for as long as it lives, paused or
//! taken off its run loop too, by an exception of Objective-C that ends the process: this crate cannot
//! name it, the root manifest leaving its feature out (request 182). The system follows the display of the
//! view; it calls no link of a view hidden, or in no window.
//!
//! **The end.** A surface is destroyed on the main thread: its link is invalidated before its
//! target goes (P156), its child view leaves its parent (or its layer its parent layer), its
//! entry is given back and the generation of its link moves on, so that every
//! [`DisplayLinkControl`] of it is refused (`gpu.surface.link_ended`) with no message. A surface
//! dropped elsewhere (a fault of the caller) sends no message to the view: it raises its flag and
//! asks the main queue for its end (`exec_async` of `dispatch2`, never waiting), which ends the
//! entries whose flag is up at its next turn, without a later call of the boundary; the calls of
//! the boundary on the main thread (a setting of a link, `display_link`, [`create_surface`],
//! `resize_layer`) end them too. Until that turn, the target pauses its link at its next update
//! and delivers nothing more, and the last image stays visible in the view (that a layer keeps its
//! last content is not verified).
//!
//! **The device and its surfaces** (P194): a surface holds what it uses of the core of its device
//! (the layer holds the native device; the surface, the Metal 4 queues it set the residency set
//! of its images on, and the core it shares with the device). The device's end waits for no
//! surface. Under Metal 4, the end of a surface takes the residency set of its images out of the
//! queues once no batch may name one of them: its device open, at the service point that sees the
//! epoch of the end reached; its device destroyed once the GPU reached every value, at once;
//! destroyed while the GPU worked, never (kept and counted).
//!
//! **The images of the path `compose`**: a batch writes the texture of the image itself, through
//! its slot in the table of the device. The surface keeps as many places of inscription as the
//! layer had images at its making; at each acquisition, the texture of the image is looked for
//! among them by its address, and Core Animation giving its textures again from one image to the
//! next, a primed chain inscribes nothing more. A texture not found is inscribed on a free place,
//! else on the place acquired least recently that no image acquired or held holds, whose
//! inscription is retired. The surface holds the table weakly: the table goes with the device. The
//! inscriptions are retired by `recreate`, by a change of the format or of the path, and by the end
//! of the surface; the service point gives each back once no batch nor the GPU can still name it.

use core::cell::RefCell;
use core::ffi::c_void;
use core::num::{NonZeroU32, NonZeroUsize};
use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::Thread;

use crossbeam_queue::ArrayQueue;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2::rc::Weak;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSAutoresizingMaskOptions, NSColorSpace, NSView, NSWindowOrderingMode};
use objc2_core_graphics::{
    CGColorSpace, kCGColorSpaceExtendedLinearSRGB, kCGColorSpaceITUR_2100_HLG,
    kCGColorSpaceITUR_2100_PQ,
};
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes, NSSize};
use objc2_metal::{MTL4CommandQueue, MTLDrawable, MTLTexture};
use objc2_quartz_core::{
    CACurrentMediaTime, CADisplayLink, CAEDRMetadata, CAFrameRateRange, CAMetalDrawable,
    CAMetalLayer, CATransaction,
};
#[cfg(not(target_os = "macos"))]
use objc2_ui_kit::UIView;
use raw_window_handle::{RawWindowHandle, WindowHandle};

pub use objc2::MainThreadMarker;

use crate::BridgeError;
use crate::device::{BridgeDevice, DeviceId};
use crate::memory::{
    MemoryKind, NativeObject, SharedTexture, TextureFormat, TextureObject, TextureUsage,
    pixel_format,
};
use crate::pool::{PresentReserves, ReserveLease};
use crate::queue::{NativeQueue, QueueObject};
use crate::residency::ServiceHome;
use crate::table::{NativeSlot, NativeTable};
use crate::times::{PresentedTime, PresentedTimesMode, TimeKeeper};

pub use t3dd_gpu_words::{
    DisplayLinkDesc, DisplayLinkSink, FrameRateRange, HdrMetadata, SurfaceColorSpace,
};

/// Fixed (standard): the latencies a display link admits, in images (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9,
/// `APPLE_LINK_LATENCY_FRAMES`; page `preferredFrameLatency` of `CAMetalDisplayLink`: "the only
/// acceptable values are 1.0 and 2.0", read on 2026-11-28). No message gives it: each setting is
/// compared with it (P155).
pub const APPLE_LINK_LATENCY_FRAMES: [u8; 2] = [1, 2];

/// Fixed (standard): the formats of this crate a presentation layer takes: 8-bit BGRA,
/// normalized, and 16-bit float RGBA, the two of the crate's formats the page `pixelFormat` of
/// `CAMetalLayer` names (P111); any other is refused.
const LAYER_FORMATS: [TextureFormat; 2] = [TextureFormat::Bgra8Unorm, TextureFormat::Rgba16Float];

/// Fixed (standard): the numbers of images a presentation layer takes, the only values the page of
/// `maximumDrawableCount` of `CAMetalLayer` admits (A7); any other is refused before any message.
const LAYER_IMAGE_COUNTS: [u32; 2] = [2, 3];

/// AppKit resizes the child view with the view it was given (§3.20, step 3): width and height
/// sizable, the typed constants of `objc2-app-kit`.
#[cfg(target_os = "macos")]
const RESIZE_WITH_PARENT: NSAutoresizingMaskOptions =
    NSAutoresizingMaskOptions::ViewWidthSizable.union(NSAutoresizingMaskOptions::ViewHeightSizable);

/// Fixed (structure): the places of the sink of a display link: one, the newest alone (§3.20,
/// the sink): an update replaces the one before, let go and counted.
const SINK_PLACES: usize = 1;

/// The marker of the main thread, or a refusal by its name off it (`gpu.not_main_thread`, P154):
/// `objc2` gives it only on the main thread. The calls of the presentation layer take it.
///
/// `apple_layer_calls_need_the_main_thread` (with the test binary of the surface, which shows
/// the refusal on a thread of its own): a call of the layer takes the marker, which compiles on
/// the thread that has it,
///
/// ```
/// fn resized(
///     surface: &mut t3dd_metal_bridge::BridgeSurface,
///     extent: t3dd_metal_bridge::LayerExtent,
///     main: t3dd_metal_bridge::MainThreadMarker,
/// ) {
///     let _ = surface.resize_layer(extent, main);
/// }
/// ```
///
/// and the marker cannot be sent to another thread, so this does not compile (the surface is
/// `Send`; the marker is not):
///
/// ```compile_fail
/// fn resized_elsewhere(
///     mut surface: t3dd_metal_bridge::BridgeSurface,
///     extent: t3dd_metal_bridge::LayerExtent,
///     main: t3dd_metal_bridge::MainThreadMarker,
/// ) {
///     std::thread::spawn(move || {
///         let _ = surface.resize_layer(extent, main);
///     });
/// }
/// ```
pub fn main_thread() -> Result<MainThreadMarker, BridgeError> {
    MainThreadMarker::new().ok_or(BridgeError::NotMainThread)
}

/// How the image of the engine enters the image of the layer (`gpu.surface.final_copy`, §3.20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalCopy {
    /// A render pass whose target is the layer's image: the layer stays a render target only
    /// (`framebufferOnly`, its fastest setting). The texture of each image is inscribed in the
    /// table of the boundary at its acquisition ([`SurfaceImage::slot`]), and
    /// [`crate::NativeBatch::present`] presents the image as the commands of its batch wrote it,
    /// nothing copied.
    Compose,
    /// A copy of the output image into the layer's image: the layer is set with `framebufferOnly`
    /// false, as the copy requires (P84).
    Copy,
}

/// What a layer is made with, and set to again by [`BridgeSurface::configure`] (F21, P84, P111).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerDesc {
    /// The format of its images: one of the formats a layer takes.
    pub format: TextureFormat,
    /// How the output image enters its images.
    pub final_copy: FinalCopy,
    /// Whether it shows content of extended range (`wantsExtendedDynamicRangeContent`).
    pub extended_range: bool,
    /// The color space of its images.
    pub color_space: SurfaceColorSpace,
    /// Whether it is opaque (`setOpaque`), always set, so the default of the class never counts:
    /// `true` is a layer the system shows without its alpha. `false` lets what lies under the
    /// layer show through where its alpha is below one, for a floating window with a transparent
    /// ground, rounded corners and a shadow; the system then composes the layer with a
    /// **premultiplied** alpha, so the pass that writes its images writes premultiplied colors.
    pub opaque: bool,
    /// The number of images of its chain in service (`setMaximumDrawableCount`): `None`, the
    /// layer's own; `Some(2)` or `Some(3)`, set at the making of the surface, before the surface
    /// reads the number that sizes its ways back: that number read is **the number of the
    /// making**. Any other number is refused (`gpu.invalid_description`).
    /// [`BridgeSurface::configure`] sets a number up to the number of the making on the layer,
    /// without a new chain, and refuses a larger one the same way (the surface is made again to
    /// pass it); `None` there keeps the number in service. `recreate` keeps it too.
    pub images: Option<NonZeroU32>,
    /// Whether the layer waits for the display to show an image (`setDisplaySyncEnabled`): `true`,
    /// the layer's default, is the mode `Fifo`; `false` is the mode `Immediate`, under macOS only,
    /// refused elsewhere (`gpu.invalid_description`). Set on the layer at the making and by
    /// `configure`, without a new chain.
    pub display_sync: bool,
}

/// The size of the images of a layer, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerExtent {
    /// Its width.
    pub width: u32,
    /// Its height.
    pub height: u32,
}

/// What a surface keeps of the times of its presentations (F21 `create_surface`; P149): received
/// at the making of the surface, which reads no setting; `recreate` does not change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceTimes {
    /// The places of the times not taken yet by the realization (`gpu.timing.history_images`,
    /// the size of its history): full, the oldest time is lost, counted (`times_lost`).
    pub history_images: NonZeroUsize,
    /// Whether an image presented is kept until its time (`gpu.metal.presented_times`).
    pub mode: PresentedTimesMode,
}

/// The newest update of a display link (§4): its two times, in the clock of
/// Core Animation, in seconds (their base is not written in the page: brought to the monotonic
/// clock of the engine by the backend).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkUpdate {
    /// When the rendering of the image must be done (`targetTimestamp`).
    pub render_deadline: f64,
    /// When the image is expected to show: a period after, an estimate (`update_times`).
    pub target_display: f64,
}

/// The counts of a surface (§3.20, the counts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SurfaceCounters {
    /// Acquisitions that found no image.
    pub missed: u64,
    /// Acquisitions without a link whose `nextDrawable` gave no image within the bound of the
    /// layer, one second (`allowsNextDrawableTimeout`, F21).
    pub acquire_expired: u64,
    /// The wait of the last acquisition without a link, in nanoseconds of the clock of Core
    /// Animation: two reads of `CACurrentMediaTime` around `nextDrawable`.
    pub last_acquire_wait_ns: u64,
    /// Presentations aimed at a time already past, presented at once (P158).
    pub past_times: u64,
    /// Updates the link deposited in the sink, those that replaced one not taken included.
    pub link_deposits: u64,
    /// Images of the link let go without presentation, each replaced by a newer one: in the sink,
    /// or held after `link_update` (P157).
    pub link_replaced: u64,
    /// Calls of the target of the link off the main thread (P189).
    pub delegate_off_main: u64,
    /// Images presented and never shown, a later image shown first (P149, `Replaced`).
    pub skipped: u64,
    /// Times lost before the realization took them: a newer one came, the times not taken yet full
    /// (P149). Almost always zero: the realization takes them all at each acquisition.
    pub times_lost: u64,
    /// Images presented let go without a time from Metal (P149), each entered `Estimated`: more of
    /// them kept than the layer has images, or more of them done between two readings than the
    /// way back holds.
    pub without_time: u64,
    /// Textures of the layer inscribed anew in the table of the boundary, on the path `compose`: at
    /// most as many per chain as the layer has images while Core Animation gives its textures again
    /// from one image to the next; one per acquisition if it does not. Zero on the path `copy`.
    pub fresh_images: u64,
}

/// The layer of a surface, moved between the threads of the surface (P177).
#[derive(Debug)]
pub(crate) struct SurfaceLayer(Retained<CAMetalLayer>);

// SAFETY: P177 — Apple declares `CAMetalLayer` `Sendable`, and not `@MainActor` (read on
// 2026-11-27): the layer may move between threads; `objc2-quartz-core` 0.3.2 marks it neither
// `Send` nor `Sync`. Its attachment and its size are set with the marker of the main thread
// (P154); `nextDrawable` and its format are called by the one thread that holds the surface,
// which is not `Sync`; at the end of a surface of Metal 4, the layer moves to the one thread that
// takes its residency set out of the queues (P180, P194). Nothing shares it by reference: no
// `Sync`.
unsafe impl Send for SurfaceLayer {}

/// The end of a surface of Metal 4 (P180, P194): the residency set of the images of its layer
/// leaves the queues it was set on once no batch may name one of those images, then the layer and
/// the queues are let go.
#[derive(Debug)]
pub(crate) struct SurfaceEnd {
    pub(crate) layer: SurfaceLayer,
    pub(crate) queues: Box<[Retained<ProtocolObject<dyn MTL4CommandQueue>>]>,
    /// The epoch read at the end of the surface: every batch that may name an image of the layer
    /// was opened in it or before.
    pub(crate) epoch: u64,
}

impl SurfaceEnd {
    /// The end, waiting for `epoch`.
    pub(crate) fn at(self, epoch: u64) -> Self {
        Self { epoch, ..self }
    }

    /// Whether the epochs reached the epoch of the end: `reached` is `K`.
    pub(crate) fn reached(&self, reached: u64) -> bool {
        reached >= self.epoch
    }

    /// The residency set of the layer leaves the queues, in a pool of its own (P181): the set is
    /// given to be released later.
    pub(crate) fn leave(self) {
        crate::autorelease::per_call(|| {
            let images = self.layer.0.residencySet();
            for queue in &self.queues {
                queue.removeResidencySet(&images);
            }
        });
    }

    /// Keeps the layer, and with it the residency set of its images, until the end of the process:
    /// the GPU may still read them (P4). The objects kept.
    pub(crate) fn keep(self) -> usize {
        crate::keep_forever(&self.layer.0);
        1
    }
}

/// The end of a layer of `device` that no window shows, its residency set on the Metal 4 queues of
/// the device as a surface sets it: for the tests of the ends, which need no view.
#[cfg(test)]
pub(crate) fn unshown_end(device: &BridgeDevice) -> SurfaceEnd {
    crate::autorelease::per_call(|| {
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(device.native()));
        let queues = metal4_queues(device);
        let images = layer.residencySet();
        for queue in &queues {
            queue.addResidencySet(&images);
        }
        SurfaceEnd {
            layer: SurfaceLayer(layer),
            queues,
            epoch: 0,
        }
    })
}

/// An image of a layer, to present (P177).
#[derive(Debug)]
pub(crate) struct LayerImage(pub(crate) Retained<ProtocolObject<dyn CAMetalDrawable>>);

// SAFETY: P177 — not verified: Apple writes no rule for a drawable used on another thread than
// the one that took it (its page says nothing of threads). One owner at a time: taken by
// `acquire`, it moves through the surface, the surface image and the batch that presents it, each a
// move; nothing shares it by reference, so no `Sync`.
unsafe impl Send for LayerImage {}

/// What a surface shares with its entry of the table, the target of its link, its images and the batches
/// that present them.
#[derive(Debug)]
pub(crate) struct SurfaceShared {
    /// Raised by the death of the surface (`Release`): the target pauses its link and delivers
    /// nothing more, and the end asked of the main queue, or a call of the boundary on the main
    /// thread before it, ends the entry (`Acquire`).
    finished: AtomicBool,
    /// Updates the target of the link deposited in the sink, raised after each deposit, before its wake.
    deposits: AtomicU64,
    /// Images of the link let go without presentation, replaced by newer ones.
    replaced: AtomicU64,
    /// Raised by `display_link`, never lowered while the surface lives (P158).
    linked: AtomicBool,
    /// The presentations aimed at a time accepted and not yet given to the API (P158): from
    /// `present` to the death of their image, after the native call or with its batch thrown
    /// away. With `linked`, a pair read in sequential consistency on both sides: a link and a
    /// presentation at a time are never both accepted.
    timed: AtomicU64,
    /// Calls of the target of the link off the main thread: zero if the system calls it on the thread its
    /// link is posed on (P189, checked by the tests of allocation).
    delegate_off_main: AtomicU64,
    /// Presentations aimed at a time already past, presented at once (P158).
    past_times: AtomicU64,
    /// Whether an image presented comes back once its batch is done, to be kept until its time
    /// (P149, `PresentedTimesMode::Keep`).
    keep_presented: bool,
    /// The images presented whose batch is done, or the times estimated of the images submitted,
    /// on their way back to the thread of presentation (P149, P177): a queue without a lock of as
    /// many places as the layer had images at the making of the surface, reserved then and kept
    /// when `configure` lowers or raises the number; one owner at a time.
    returned: ArrayQueue<Returned>,
    /// The entries of what found the way back full, the oldest on it, to enter `Estimated` at the
    /// next reading: identity and time, of as many places as the way back, reserved at the making
    /// of the surface. Full too (twice as many images done between two readings as the way back
    /// holds), its oldest entry is lost, the image still counted.
    spilled: ArrayQueue<(usize, f64)>,
    /// What found the way back full, counted (`Release`, after its entry is spilled): the reading
    /// takes the spilled entries only when it moved.
    lost_returns: AtomicU64,
    /// Per place of inscription, on the path `compose`: the mark of the image that holds it,
    /// acquired or held, or 0 for none. Written by the surface when it gives the image, and given
    /// back to 0 by the image once presented or let go (a compare-and-swap on its own mark, so that
    /// an image of a chain passed never frees the place of a newer one). As many places as the
    /// layer had images at the making of the surface.
    held_places: Box<[AtomicU64]>,
}

impl SurfaceShared {
    fn new(returns: usize, keep_presented: bool) -> Self {
        Self {
            finished: AtomicBool::new(false),
            deposits: AtomicU64::new(0),
            replaced: AtomicU64::new(0),
            linked: AtomicBool::new(false),
            timed: AtomicU64::new(0),
            delegate_off_main: AtomicU64::new(0),
            past_times: AtomicU64::new(0),
            keep_presented,
            // `ArrayQueue` takes no capacity of zero; a layer has at least two images.
            returned: ArrayQueue::new(returns.max(1)),
            spilled: ArrayQueue::new(returns.max(1)),
            lost_returns: AtomicU64::new(0),
            held_places: (0..returns).map(|_| AtomicU64::new(0)).collect(),
        }
    }

    /// The place `inscribed` holds is no longer held by its image: presented, or let go. One
    /// compare-and-swap on the path `compose`, nothing on the path `copy`.
    fn free_place(&self, inscribed: Inscribed) {
        if let Inscribed::At { place, mark, .. } = inscribed {
            self.free_mark(place, mark);
        }
    }

    /// The place `place` is freed if `mark` holds it still. One compare-and-swap.
    fn free_mark(&self, place: u32, mark: u64) {
        if let Some(held) = self.held_places.get(place as usize) {
            // `Release`: what the image did with its texture happens before the next inscription
            // on its place, which reads the mark `Acquire`. A mark moved on is a newer image's.
            let _ = held.compare_exchange(mark, 0, Ordering::Release, Ordering::Relaxed);
        }
    }
}

/// Where the texture of an image of a surface stands in the table of the boundary (F21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inscribed {
    /// On the path `copy`: nothing inscribed.
    Nowhere,
    /// Inscribed: the place of the surface, its slot, whether the inscription was made for this
    /// acquisition, and the mark the image holds on the place.
    At {
        place: u32,
        slot: NativeSlot,
        fresh: bool,
        mark: u64,
    },
    /// The inscription refused: nothing inscribed, nothing retired.
    Refused(BridgeError),
}

/// A place of inscription of a surface on the path `compose`: a texture of its layer inscribed in
/// the table of the boundary.
#[derive(Debug)]
struct Inscription {
    /// The texture, held by the place so that its address names it alone while the place keeps
    /// it: an acquisition compares addresses, without a message.
    texture: SharedTexture,
    /// Its slot in the table.
    slot: NativeSlot,
    /// The mark of the acquisition that took it last: the least recent is replaced first.
    acquired: u64,
}

/// The place a new inscription takes among `places` (each: the mark of the acquisition that took
/// its texture last, `None` for a free place; and whether an image acquired or held holds it): a
/// free one first, else the one acquired least recently among those no image holds; `None` when
/// every place is held, which the count of the images makes impossible (a fault).
fn place_for_inscription(places: impl Iterator<Item = (Option<u64>, bool)>) -> Option<usize> {
    let mut oldest: Option<(usize, u64)> = None;
    for (place, (acquired, held)) in places.enumerate() {
        match acquired {
            None => return Some(place),
            Some(acquired) if !held && oldest.is_none_or(|(_, mark)| acquired < mark) => {
                oldest = Some((place, acquired));
            }
            Some(_) => {}
        }
    }
    oldest.map(|(place, _)| place)
}

/// The object of the table that inscribes `texture`, a texture of a layer of `format`: a render
/// target only, never destroyed by the boundary. Its size read on the texture (two messages): an
/// image given before `recreate` may already have the size `resize_layer` set.
pub(crate) fn layer_texture_object(
    texture: &Retained<ProtocolObject<dyn MTLTexture>>,
    format: TextureFormat,
) -> NativeObject {
    NativeObject::LayerTexture(TextureObject {
        native: SharedTexture(Retained::clone(texture)),
        width: t3dd_base::saturated_u32(texture.width()),
        height: t3dd_base::saturated_u32(texture.height()),
        format,
        kind: MemoryKind::Device,
        usage: TextureUsage::RENDER_TARGET,
        placed: false,
        // The layer's own: no record of access.
        access: None,
    })
}

/// A texture of a layer no view shows, inscribed in the table of `device` as a surface on the
/// path `compose` inscribes the texture of an image: for the tests of the table and of the
/// device, which need no window. The layer is given with it, held by the test.
#[cfg(test)]
pub(crate) fn layer_texture_for_tests(
    device: &BridgeDevice,
) -> (Retained<CAMetalLayer>, NativeSlot) {
    use crate::test_support::Must;
    crate::autorelease::per_call(|| {
        let layer = CAMetalLayer::new();
        // As a surface sets its layer: in a transaction closed before the next message.
        in_transaction(|| {
            layer.setDevice(Some(device.native()));
            layer.setDrawableSize(NSSize::new(4.0, 4.0));
        });
        let texture = layer.nextDrawable().must().texture();
        let reservation = device.table().reserve(None).must();
        let object = layer_texture_object(&texture, TextureFormat::Bgra8Unorm);
        (layer, reservation.publish_owned(Arc::new(object)))
    })
}

/// A number of images lowered on the path `compose`, armed while more places are inscribed than
/// the new number: at the end of each whole turn, the places no acquisition took again during it
/// and no image holds are retired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Trim {
    /// The new number of images: the textures Core Animation gives in a whole turn.
    images: u64,
    /// The mark of the last acquisition before the turn: a place last acquired at it or before
    /// was not taken again during the turn.
    since: u64,
    /// The textures Core Animation gave since the turn began (`nextDrawable` or the link): an
    /// image held coming back by the way of the held images is not one.
    drawn: u64,
}

impl Trim {
    /// The turn of `images` textures given by Core Animation that follows the mark `since`.
    fn after(since: u64, images: u64) -> Self {
        Self {
            images,
            since,
            drawn: 0,
        }
    }

    /// One acquisition, `drawn` if its texture was given by Core Animation; whether the turn is
    /// whole. One addition and one comparison.
    fn acquired(&mut self, drawn: bool) -> bool {
        self.drawn += u64::from(drawn);
        self.drawn >= self.images
    }
}

/// Fixed (structure): the places a whole turn judges, one bit each of the word it gives: past
/// them, a place is never retired by the turn (a layer has at most three images, A7).
const TURN_PLACES: usize = u64::BITS as usize;

/// The end of a whole turn of a number of images lowered (`trim`): among `places` (each: the mark
/// of the acquisition that took its texture last, `None` for a free place; and whether an image
/// acquired or held holds it), those inscribed, last acquired at the mark of the start of the turn
/// or before, and held by no image, are to retire: one bit each of the word given. And the turn
/// that follows, from `mark`, while the places left inscribed are more than the new number, else
/// `None`: a place Core Animation gave again during a turn, then no more, is retired a turn later;
/// a place still held waits for the turn after its image.
fn end_of_turn(
    trim: Trim,
    places: impl Iterator<Item = (Option<u64>, bool)>,
    mark: u64,
) -> (u64, Option<Trim>) {
    let mut retired = 0_u64;
    let mut left = 0_u64;
    for (place, (acquired, held)) in places.enumerate() {
        let Some(acquired) = acquired else {
            continue;
        };
        if acquired <= trim.since && !held && place < TURN_PLACES {
            retired |= 1 << place;
        } else {
            left += 1;
        }
    }
    (
        retired,
        (left > trim.images).then(|| Trim::after(mark, trim.images)),
    )
}

/// Retires the inscription of `slot`, a texture of a layer, and sends it to the service point of
/// its device, which gives it back once the epoch of its retirement is reached: no batch opened
/// after the retirement names it, and those opened before are done then. Only its surface retires
/// it ([`BridgeDevice::retire`] refuses it): the retirement fails only for a slot its caller gave
/// back already, which is then not sent.
fn retire_inscription(table: &NativeTable<NativeObject>, core: &ServiceHome, slot: NativeSlot) {
    if table.retire_owned(slot).is_ok() {
        core.retire_inscription(slot);
    }
}

/// What comes back to the thread of presentation (P149).
#[derive(Debug)]
enum Returned {
    /// An image presented whose batch is done, to keep until its time, with the time it was aimed
    /// at, or the link's.
    Image {
        image: LayerImage,
        /// The identity of its drawable, read once at its acquisition.
        drawable_id: usize,
        expected: Option<f64>,
    },
    /// The time of an image submitted by a surface set to estimate, entered as is.
    Estimated { drawable_id: usize, seconds: f64 },
}

impl SurfaceShared {
    /// Puts `back` on the way back: one push without a lock. The way back full, the oldest on it
    /// is let go without a time from Metal (P149): its identity, read at its acquisition, and the
    /// time it was aimed at, or now, are spilled, then counted.
    fn send_back(&self, back: Returned) {
        let Some(lost) = self.returned.force_push(back) else {
            return;
        };
        let entry = match lost {
            Returned::Image {
                drawable_id,
                expected,
                ..
            } => (drawable_id, expected.unwrap_or_else(media_time)),
            Returned::Estimated {
                drawable_id,
                seconds,
            } => (drawable_id, seconds),
        };
        let _ = self.spilled.force_push(entry);
        self.lost_returns.fetch_add(1, Ordering::Release);
    }

    /// Enters the spilled entries in `times`, oldest first, `Estimated`, once the count of what
    /// found the way back full moved past `seen`: one atomic read when it did not.
    fn take_spilled<T>(&self, seen: &mut u64, times: &mut TimeKeeper<T>) {
        // `Acquire`: pairs with the `Release` of the count, after the entry was spilled.
        let lost = self.lost_returns.load(Ordering::Acquire);
        if lost == *seen {
            return;
        }
        *seen = lost;
        while let Some((drawable_id, seconds)) = self.spilled.pop() {
            times.estimate(drawable_id, seconds);
        }
    }
}

/// An image given to the API by a batch, held by the parts of the batch until the GPU reached its
/// value (P153), then sent back to its surface to be kept until its time (P149).
#[derive(Debug)]
pub(crate) struct PresentedImage {
    pub(crate) image: LayerImage,
    /// The identity of its drawable, read once at its acquisition.
    drawable_id: usize,
    expected: Option<f64>,
    shared: Arc<SurfaceShared>,
}

impl PresentedImage {
    /// Its batch is done: back to its surface, if the surface keeps its images (one push without
    /// a lock; the way back full, the oldest on it is let go without a time, entered `Estimated`
    /// at the next reading, counted); else let go.
    pub(crate) fn done(self) {
        if self.shared.keep_presented {
            self.shared.send_back(Returned::Image {
                image: self.image,
                drawable_id: self.drawable_id,
                expected: self.expected,
            });
        }
    }
}

/// What the target of a link holds: `Sync` values alone (P189).
struct LinkIvars {
    shared: Arc<SurfaceShared>,
    sink: Arc<ArrayQueue<LinkUpdate>>,
    /// The thread of presentation, woken after every update (§3.20).
    wake: Thread,
    /// The latency of the link, in images, that the times of its updates count.
    latency: AtomicU8,
}

define_class!(
    // SAFETY: P186 — the superclass is `NSObject`, on every system of Apple, which asks nothing
    // of a subclass; no method of it is overridden, and the class has no `Drop`. Its one
    // constructor (`LinkTarget::made`) sets the ivars, then calls `init` of `NSObject` once, on
    // the main thread (`MainThreadOnly`: the allocation takes the marker). Its name is the default
    // of the macro (module, type and version of the crate), unique in the process.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = LinkIvars]
    struct LinkTarget;

    // SAFETY: P187 — `NSObjectProtocol` is realized by `NSObject`; nothing of it is overridden.
    unsafe impl NSObjectProtocol for LinkTarget {}

    impl LinkTarget {
        // SAFETY: P188 — the signature is the one the page `displayLinkWithTarget:selector:` asks
        // of the selector of a link (`- (void) selector:(CADisplayLink *)sender;`): one object,
        // nothing given back. P189 — the body touches only `Sync` ivars and the link received,
        // which it does not keep; the link is posed on the run loop of the main thread, which
        // calls it there, and a call elsewhere is counted.
        #[unsafe(method(displayRefreshes:))]
        fn display_refreshes(&self, link: &CADisplayLink) {
            self.deliver(link);
        }
    }
);

impl LinkTarget {
    /// The target of the link of one surface, which writes in the sink of `ivars` and wakes its
    /// thread. On the main thread, off the image.
    fn made(main: MainThreadMarker, ivars: LinkIvars) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(ivars);
        // SAFETY: P186 — `init` of `NSObject`, called once on an object just allocated, its ivars
        // set before, as the page of `define_class!` asks when the superclass's `init` is used.
        unsafe { msg_send![super(this), init] }
    }

    /// One update of the link (§3.20): in a pool of its own (P181), the flag "finished" read
    /// (raised: nothing more); its two times put in the sink, where they replace an update not
    /// taken, counted; the deposit counted; then the thread of presentation woken (§3.20). No
    /// allocation (the place of the sink is reserved at its making), no lock (`force_push` is
    /// compare-and-swaps, read in the source of `crossbeam-queue` 0.3.14, not a contract; `unpark`
    /// is an atomic swap, and a signal of a semaphore when the thread sleeps: read in the source of
    /// the standard library, not a contract), no wait, no touch of the table, no code of the caller.
    fn deliver(&self, link: &CADisplayLink) {
        crate::autorelease::per_call(|| {
            let ivars = self.ivars();
            if MainThreadMarker::new().is_none() {
                ivars
                    .shared
                    .delegate_off_main
                    .fetch_add(1, Ordering::Relaxed);
            }
            // Its surface gone, the link is paused (one message, safe on the thread it calls on): it
            // wakes nothing more until the end its surface asked of the main queue ends it (§3.20).
            if pause_if_finished(&ivars.shared, link) {
                return;
            }
            // `Relaxed`: a number alone, which orders nothing.
            let latency = ivars.latency.load(Ordering::Relaxed);
            let update = update_times(link.timestamp(), link.targetTimestamp(), latency);
            if ivars.sink.force_push(update).is_some() {
                ivars.shared.replaced.fetch_add(1, Ordering::Relaxed);
            }
            // `Release`: a thread that reads the count raised sees the deposit in the sink.
            ivars.shared.deposits.fetch_add(1, Ordering::Release);
            // After the deposit: what `force_push` wrote is seen after the `park` this ends.
            ivars.wake.unpark();
        });
    }
}

/// The two times of an update of the link, from the refresh it was called at (`refreshed`), the
/// next one (`next`), in the clock of Core Animation, and its `latency` in images: the image is to be
/// given to the GPU by the next refresh, one period more for each image of latency past the first, and
/// is expected on the display a period after. An estimate: the display says the true time once the
/// image is shown (`presented_times`).
fn update_times(refreshed: f64, next: f64, latency: u8) -> LinkUpdate {
    let period = (next - refreshed).max(0.0);
    let render_deadline = next + f64::from(latency.saturating_sub(1)) * period;
    LinkUpdate {
        render_deadline,
        target_display: render_deadline + period,
    }
}

/// The part of the target that ends its work once its surface is dead (§3.20): the flag "finished"
/// read (`Acquire`: pairs with the `Release` of the death of the surface); raised, `link` is paused.
/// Whether it was.
fn pause_if_finished(shared: &SurfaceShared, link: &CADisplayLink) -> bool {
    let finished = shared.finished.load(Ordering::Acquire);
    if finished {
        link.setPaused(true);
    }
    finished
}

/// The true link of a view and its true target, the target called at an update as the system calls
/// it, its surface dead (`dead`) or alive, for the test kit: whether the update was put in the sink,
/// and whether the link is paused. Posed on no run loop, the link never calls its target by itself.
#[cfg(all(target_os = "macos", feature = "test-support", debug_assertions))]
pub(crate) fn link_left_by_its_target(dead: bool, main: MainThreadMarker) -> (bool, bool) {
    let shared = Arc::new(SurfaceShared::new(1, true));
    shared.finished.store(dead, Ordering::Release);
    let sink = Arc::new(ArrayQueue::new(SINK_PLACES));
    let target = LinkTarget::made(
        main,
        LinkIvars {
            shared,
            sink: Arc::clone(&sink),
            wake: std::thread::current(),
            latency: AtomicU8::new(1),
        },
    );
    let host = Host::ChildView {
        child: NSView::new(main),
        parent: Weak::default(),
    };
    let link = host.link(&target);
    target.deliver(&link);
    let left = (sink.pop().is_some(), link.isPaused());
    link.invalidate();
    left
}

/// A display link and its target, which the link retains until it is invalidated (P156).
struct Link {
    native: Retained<CADisplayLink>,
    target: Retained<LinkTarget>,
}

impl Link {
    /// The link of `host` that calls `target`, at the rates `range`, `paused` or not, posed on the
    /// run loop of the main thread. Out of every borrow of the table: the view is sent a message.
    fn posed(
        host: &Host,
        target: Retained<LinkTarget>,
        range: CAFrameRateRange,
        paused: bool,
        _main: MainThreadMarker,
    ) -> Self {
        let native = host.link(&target);
        native.setPreferredFrameRateRange(range);
        native.setPaused(paused);
        // SAFETY: P155 — the common modes of the run loops, a constant of Foundation, read once.
        let modes = unsafe { NSRunLoopCommonModes };
        let main_loop = NSRunLoop::mainRunLoop();
        // SAFETY: P155 — the link is posed on the run loop of the main thread, from the main
        // thread (the marker, P154): the one thread a run loop may be touched from without other
        // care; the mode is the common modes.
        unsafe { native.addToRunLoop_forMode(&main_loop, modes) };
        Self { native, target }
    }

    /// Ends the link: invalidated (it leaves every run loop, for every mode, and lets its target
    /// go), then the target is let go here (P156).
    fn end(self) {
        self.native.invalidate();
        drop(self.target);
    }
}

/// What a view of the system holds of a surface. A copy holds the same objects: one more count
/// of each.
#[derive(Clone)]
enum Host {
    /// AppKit: the child view the boundary made, which hosts the layer, and a weak reference to
    /// the view received, its parent (§3.20): the parent is never retained, and is
    /// read only while it lives.
    #[cfg(target_os = "macos")]
    ChildView {
        child: Retained<NSView>,
        parent: Weak<NSView>,
    },
    /// UIKit: the layer added under the layer of the view.
    #[cfg(not(target_os = "macos"))]
    Sublayer(Retained<CAMetalLayer>),
}

impl Host {
    /// A display link of its display that calls `target`, posed on no run loop yet.
    fn link(&self, target: &LinkTarget) -> Retained<CADisplayLink> {
        let selector = sel!(displayRefreshes:);
        match self {
            // The one of the view: the system moves it to the display the view is on.
            #[cfg(target_os = "macos")]
            Self::ChildView { child, .. } => {
                // SAFETY: P226 — `target` realizes `displayRefreshes:`, declared above with the
                // signature the page asks; the link retains it until `invalidate`. The view is an
                // object of the main thread, this one.
                unsafe { child.displayLinkWithTarget_selector(target, selector) }
            }
            #[cfg(not(target_os = "macos"))]
            Self::Sublayer(_) => {
                // SAFETY: P226 — as above, by the constructor of the class.
                unsafe { CADisplayLink::displayLinkWithTarget_selector(target, selector) }
            }
        }
    }

    /// Takes the host out of the view: the child view leaves its parent, which lets it go
    /// (AppKit); the layer leaves its parent layer (UIKit).
    fn remove(self) {
        match self {
            #[cfg(target_os = "macos")]
            Self::ChildView { child, .. } => child.removeFromSuperview(),
            #[cfg(not(target_os = "macos"))]
            Self::Sublayer(layer) => layer.removeFromSuperlayer(),
        }
    }

    /// Puts the host above the other surfaces its parent holds, still below its other subviews;
    /// nothing without another surface, nor once the parent is gone.
    fn raise(&self) {
        match self {
            #[cfg(target_os = "macos")]
            Self::ChildView { child, parent } => {
                let Some(parent) = parent.load() else {
                    return;
                };
                let children = parent.subviews().to_vec();
                // From the lowest: the last one is the highest surface.
                let highest = children.iter().rev().find(|view| {
                    view.layer()
                        .is_some_and(|layer| layer.downcast_ref::<CAMetalLayer>().is_some())
                });
                if let Some(highest) = highest
                    && !core::ptr::eq(&**highest, &**child)
                {
                    parent.addSubview_positioned_relativeTo(
                        child,
                        NSWindowOrderingMode::Above,
                        Some(highest),
                    );
                }
            }
            #[cfg(not(target_os = "macos"))]
            Self::Sublayer(layer) => {
                if let Some(parent) = layer.superlayer() {
                    parent.addSublayer(layer);
                }
            }
        }
    }

    /// Sets the frame of the host to the bounds of its parent, and the scale of `layer` to its
    /// `width` pixels across those bounds, on both paths, on the main thread, in a transaction of
    /// Core Animation without actions: the frame and the scale change at once, never animated
    /// (§3.20). The scale is the boundary's to set on both paths: AppKit keeps it only for a
    /// layer its view backs, not for the layer a view hosts, and UIKit never for a sublayer; it
    /// follows the window to a screen of another density, whose new size in pixels comes through
    /// `resize_layer`. The size of the images of `layer` is set to `extent` in the same
    /// transaction, after the frame and the scale: the three reach the compositor at one commit,
    /// never at two turns. Refused, nothing changed, once the view received is gone
    /// (`gpu.surface.window_unavailable`): under AppKit its weak reference no longer loads, under
    /// UIKit the layer has no parent layer any more.
    fn fit(&self, layer: &CAMetalLayer, extent: LayerExtent) -> Result<(), BridgeError> {
        in_transaction(|| {
            self.fit_now(layer, extent.width)?;
            layer.setDrawableSize(size_of(extent));
            Ok(())
        })
    }

    /// [`Host::fit`], inside its transaction.
    fn fit_now(&self, layer: &CAMetalLayer, width: u32) -> Result<(), BridgeError> {
        let bounds = match self {
            #[cfg(target_os = "macos")]
            Self::ChildView { child, parent } => {
                let parent = parent.load().ok_or(BridgeError::WindowUnavailable)?;
                let bounds = parent.bounds();
                child.setFrame(bounds);
                bounds
            }
            #[cfg(not(target_os = "macos"))]
            Self::Sublayer(_) => {
                let parent = layer.superlayer().ok_or(BridgeError::WindowUnavailable)?;
                let bounds = parent.bounds();
                layer.setFrame(bounds);
                bounds
            }
        };
        if bounds.size.width > 0.0 {
            layer.setContentsScale(f64::from(width) / bounds.size.width);
        }
        Ok(())
    }
}

/// Runs `writes`, the writes of properties of a layer, in an explicit transaction of Core
/// Animation without actions, closed before the return on every path, refusal and panic included
/// (§3.20): what they set reaches the compositor from whatever thread calls, the thread of
/// presentation included, which has no run loop to commit a transaction made on its own. On the
/// main thread, the transaction nests in the implicit one of the turn if there is one, and is sent
/// at its commit otherwise. Never `flush`: an explicit transaction in no other is sent at its
/// commit. Every write of a property of a layer off the main thread goes through here: a bare one
/// would open an implicit transaction, in which the next would nest without being sent. Three
/// messages of class, off the image.
fn in_transaction<R>(writes: impl FnOnce() -> R) -> R {
    CATransaction::begin();
    let _closes = TransactionCommit;
    CATransaction::setDisableActions(true);
    writes()
}

/// The commit of the transaction [`in_transaction`] began, at the exit of its scope, unwinding
/// included.
struct TransactionCommit;

impl Drop for TransactionCommit {
    fn drop(&mut self) {
        CATransaction::commit();
    }
}

/// An entry of the table of the main thread.
struct Entry {
    /// The generation of the entry's link: a link takes it at its making; the end of that link,
    /// and the end of the entry, move it on, so that no control of an ended link ever matches.
    generation: u64,
    held: Option<Held>,
}

/// What a live entry holds.
struct Held {
    host: Host,
    shared: Arc<SurfaceShared>,
    link: Option<Link>,
}

impl Held {
    /// Ends what the entry held, on the main thread, out of every borrow of the table.
    fn end(self) {
        if let Some(link) = self.link {
            link.end();
        }
        self.host.remove();
    }
}

/// The table of the main thread: one entry per surface of a window, and the free ranks.
struct MainTable {
    entries: Vec<Entry>,
    free: Vec<u32>,
}

impl MainTable {
    /// An entry for `held`: a free one, or one more (off the image, it may allocate). The list
    /// of the free ranks keeps room for every entry, so that giving one back never allocates.
    fn insert(&mut self, held: Held) -> Result<u32, (BridgeError, Held)> {
        if let Some(rank) = self.free.pop()
            && let Some(entry) = self.entries.get_mut(rank as usize)
        {
            entry.held = Some(held);
            return Ok(rank);
        }
        let Ok(rank) = u32::try_from(self.entries.len()) else {
            return Err((BridgeError::TableFull, held));
        };
        self.free.reserve(self.entries.len() + 1);
        self.entries.push(Entry {
            generation: 0,
            held: Some(held),
        });
        Ok(rank)
    }

    /// Takes what the entry `rank` holds: the entry is free, its generation moved on.
    fn take(&mut self, rank: u32) -> Option<Held> {
        let entry = self.entries.get_mut(rank as usize)?;
        let held = entry.held.take()?;
        entry.generation += 1;
        self.free.push(rank);
        Some(held)
    }

    /// Takes the first entry whose surface died off the main thread, if any: one atomic read per
    /// live entry.
    fn take_finished(&mut self) -> Option<Held> {
        let rank = self.entries.iter().position(|entry| {
            entry
                .held
                .as_ref()
                .is_some_and(|held| held.shared.finished.load(Ordering::Acquire))
        })?;
        self.take(u32::try_from(rank).ok()?)
    }

    /// What the live entry of a control holds, or `gpu.surface.link_ended`.
    fn held(&mut self, control: &DisplayLinkControl) -> Result<&mut Held, BridgeError> {
        self.entries
            .get_mut(control.rank as usize)
            .filter(|entry| entry.generation == control.generation)
            .and_then(|entry| entry.held.as_mut())
            .ok_or(BridgeError::LinkEnded)
    }

    /// The live link of a control, or `gpu.surface.link_ended`.
    fn link(&mut self, control: &DisplayLinkControl) -> Result<&mut Link, BridgeError> {
        self.held(control)?
            .link
            .as_mut()
            .ok_or(BridgeError::LinkEnded)
    }
}

thread_local! {
    /// The table of the main thread; any other thread's is never touched.
    static MAIN_TABLE: RefCell<MainTable> = const {
        RefCell::new(MainTable {
            entries: Vec::new(),
            free: Vec::new(),
        })
    };
}

/// Runs `act` on the table of the main thread: the marker proves the calling thread is it.
fn with_table<R>(_main: MainThreadMarker, act: impl FnOnce(&mut MainTable) -> R) -> R {
    MAIN_TABLE.with_borrow_mut(act)
}

/// Ends every entry whose surface died off the main thread (§3.20 demand 2, the end of the
/// control), each out of the borrow of the table. One atomic read per live entry when none.
fn sweep(main: MainThreadMarker) {
    while let Some(held) = with_table(main, MainTable::take_finished) {
        held.end();
    }
}

/// The view a handle names, for the length of the borrow of the handle: the one conversion of the
/// crate, shared by the surface and the buttons of the window (P169, P210).
pub(crate) fn view_of<'h>(
    pointer: NonNull<c_void>,
    _handle: &'h WindowHandle<'_>,
) -> &'h AnyObject {
    let object = pointer.cast::<AnyObject>();
    // SAFETY: P169 — the pointer comes from a `WindowHandle<'_>`, whose pointers
    // `raw-window-handle` 0.6.2 guarantees "valid, and not dangling, for the lifetime of the
    // handle" (its construction from a raw value is `unsafe`); the reference borrows the handle,
    // so it cannot outlive it. It names an object of Objective-C, a view of the kind of its
    // handle, whose class is checked before any message (P170).
    unsafe { object.as_ref() }
}

/// The view of an AppKit handle, checked by its class before any message (P170): shared by the
/// surface and the buttons of the window (`gpu.surface.window_kind_unsupported`).
#[cfg(target_os = "macos")]
pub(crate) fn appkit_view(view: &AnyObject) -> Result<&NSView, BridgeError> {
    view.downcast_ref::<NSView>()
        .ok_or(BridgeError::WindowKindUnsupported)
}

/// Attaches `layer` to the view of `window`, on the main thread (P169, P170): the kind of the
/// handle, then the class of the view, before any message.
fn attach(
    window: &WindowHandle<'_>,
    layer: &CAMetalLayer,
    main: MainThreadMarker,
) -> Result<Host, BridgeError> {
    let _ = main;
    match window.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => {
            attach_appkit(view_of(handle.ns_view, window), layer, main)
        }
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(handle) => attach_uikit(view_of(handle.ui_view, window), layer),
        _ => Err(BridgeError::WindowKindUnsupported),
    }
}

/// AppKit (§3.20, steps 1 to 4; P170): the view is an `NSView` or a view under it, checked by
/// its class before any message (`gpu.surface.window_kind_unsupported`); a child view of the
/// boundary, at the bounds of the view, hosts the layer (`layer` first, then `wantsLayer`, on a
/// new view whose `wantsLayer` is false: "the order is crucial", page `NSView.wantsLayer`),
/// resizes with its parent, and goes below every subview already there ("below" and no other
/// view: below them all, page of `addSubview:positioned:relativeTo:` read); the parent becomes
/// the child's next responder. The view received is never changed but for the new subview, and
/// never retained: the host keeps a weak reference to it. Every message is a safe method of
/// `objc2-app-kit`, on the main thread (`main`, P154).
#[cfg(target_os = "macos")]
fn attach_appkit(
    view: &AnyObject,
    layer: &CAMetalLayer,
    main: MainThreadMarker,
) -> Result<Host, BridgeError> {
    let view = appkit_view(view)?;
    let child = NSView::initWithFrame(NSView::alloc(main), view.bounds());
    child.setLayer(Some(layer));
    child.setWantsLayer(true);
    child.setAutoresizingMask(RESIZE_WITH_PARENT);
    view.addSubview_positioned_relativeTo(&child, NSWindowOrderingMode::Below, None);
    Ok(Host::ChildView {
        child,
        parent: Weak::from(view),
    })
}

/// UIKit, under iOS, iPadOS, tvOS and visionOS (§3.20; P170): the view is a `UIView` or a view
/// under it, checked by its class before any message (`gpu.surface.window_kind_unsupported`); the
/// layer of the view is read-only and never nil; the layer of Metal is added under it by
/// `addSublayer:`, its delegate untouched; its frame and its scale are set after, by
/// [`Host::fit`]. Every message is a safe method of `objc2-ui-kit` or `objc2-quartz-core`, on the
/// main thread (the caller holds the marker, P154).
#[cfg(not(target_os = "macos"))]
fn attach_uikit(view: &AnyObject, layer: &CAMetalLayer) -> Result<Host, BridgeError> {
    let view: &UIView = view
        .downcast_ref::<UIView>()
        .ok_or(BridgeError::WindowKindUnsupported)?;
    view.layer().addSublayer(layer);
    Ok(Host::Sublayer(Retained::from(layer)))
}

/// A surface of a window (F21): the layer of Metal attached to a view, its images, its link.
/// `Send`, not `Sync`: it moves between the main thread and the thread of presentation, and its
/// methods take `&mut self`.
///
/// `surface_is_not_sync`: on the Apple systems, a surface is `Send`:
///
/// ```
/// fn moved<T: Send>() {}
/// moved::<t3dd_metal_bridge::BridgeSurface>();
/// ```
///
/// and not `Sync`, so this does not compile:
///
/// ```compile_fail
/// fn shared<T: Sync>() {}
/// shared::<t3dd_metal_bridge::BridgeSurface>();
/// ```
#[derive(Debug)]
pub struct BridgeSurface {
    id: u64,
    device: DeviceId,
    layer: SurfaceLayer,
    /// The rank of its entry in the table of the main thread.
    entry: u32,
    shared: Arc<SurfaceShared>,
    /// The generation of its chain: moved on by `recreate` only; no `configure` moves it.
    generation: u64,
    desc: LayerDesc,
    /// The number of images of the layer read at the making, after its number was set: the
    /// size of the ways back, and the bound of the number `configure` sets.
    made_images: usize,
    extent: LayerExtent,
    largest_side: u32,
    /// Where an image acquired and not presented comes back to, held (P150), with its generation.
    home: SyncSender<HeldImage>,
    held: Receiver<HeldImage>,
    /// The sink of its link, if it has one, shared with the target of the link: a live link, as
    /// long as the surface lives (a second link ends the first one only).
    sink: Option<Arc<ArrayQueue<LinkUpdate>>>,
    /// The newest update taken by `link_update`, for which no image was acquired yet.
    update: Option<LinkUpdate>,
    /// The Metal 4 queues the residency set of the layer's images is set on (P180).
    queues: Box<[Retained<ProtocolObject<dyn MTL4CommandQueue>>]>,
    /// The core of the device it shares with the device (P194): its end, after the device's,
    /// waits for nothing.
    core: Arc<ServiceHome>,
    missed: u64,
    /// The acquisitions without a link that expired, and the wait of the last.
    acquisitions: AcquireCounts,
    /// What it keeps of the times of its presentations.
    mode: PresentedTimesMode,
    /// The images presented kept until their time, and the times not taken yet (P149).
    times: TimeKeeper<LayerImage>,
    /// The count of what found the way back full, as the last reading saw it.
    lost_seen: u64,
    /// Whether the images presented were read since the turn began.
    turn: TurnReads,
    /// Its reserves of presentation, held for its life and never read: its end (the `Drop` of the
    /// lease) leaves them to withdraw at the next service point.
    _reserves: ReserveLease,
    /// The table of the device, held weakly, where the textures of its layer are inscribed on the
    /// path `compose`: it goes with the device (P194).
    table: std::sync::Weak<NativeTable<NativeObject>>,
    /// Its places of inscription, as many as the layer had images at its making, reserved then:
    /// each holds a texture of its layer inscribed in the table, on the path `compose`.
    inscriptions: Box<[Option<Inscription>]>,
    /// The mark of the last image given on the path `compose`: one more per acquisition.
    marks: u64,
    /// A number of images lowered, waiting for its turn before its places in excess are retired.
    trim: Option<Trim>,
    /// The inscriptions made anew (`SurfaceCounters::fresh_images`).
    fresh_images: u64,
}

/// An image held by its surface: acquired, not presented.
#[derive(Debug)]
pub(crate) struct HeldImage {
    image: LayerImage,
    /// The identity of its drawable, read once at its acquisition.
    drawable_id: usize,
    generation: u64,
    expected: Option<f64>,
    /// Where its texture was inscribed, and the mark it holds on its place.
    inscribed: Inscribed,
}

/// The next identity of a surface, unique in the process: one atomic, `Relaxed`.
static NEXT_SURFACE: AtomicU64 = AtomicU64::new(0);

/// Creates the surface of the view of `window`, on the main thread (F21 `create_surface`; P154,
/// P169, P170): a handle of another kind than AppKit (macOS) or UIKit (iOS, iPadOS, tvOS,
/// visionOS), or a view of another class, is refused by its name before any message
/// (`gpu.surface.window_kind_unsupported`).
/// The layer is made for `device`, at `extent`, with `desc` (P84, P111; a color space the system
/// does not make is refused, `gpu.path_blocked`; a number of images or a mode the layer does not
/// take, `gpu.invalid_description`, before any message); its number of images, given, is set
/// before the surface reads the number that sizes its ways back; its child view (AppKit) or
/// the layer itself (UIKit) goes in the table of the main thread. `times` says what the surface
/// keeps of the times of its presentations (P149): the places of those not taken yet, and whether
/// an image presented is kept until its time. `reserves` are the reserves of presentation the
/// surface brings to the background reservoir of their queue (F15), counted and made before any
/// message to the layer and to the view: a queue past the queues of the device is refused
/// (`gpu.unknown_queue`); reserves left to withdraw by an ended surface are taken back first, and
/// the rest past the places of the reserves of the queue is refused by
/// `BridgeError::PoolExhausted` (`gpu.pool_exhausted`). Any refusal of the making undoes them:
/// nothing is made. They join the reservoir at the end of the making, and are withdrawn at the
/// service point after the end of the surface. Off the image: it allocates.
pub fn create_surface(
    device: &BridgeDevice,
    window: &WindowHandle<'_>,
    desc: &LayerDesc,
    extent: LayerExtent,
    times: SurfaceTimes,
    reserves: PresentReserves,
    main: MainThreadMarker,
) -> Result<BridgeSurface, BridgeError> {
    crate::autorelease::per_call(|| {
        sweep(main);
        let largest_side = device.largest_texture_side();
        check_desc(desc)?;
        check_extent(extent, largest_side)?;
        // Before the layer and the view: a refusal from here on lets them go, undone.
        let made_reserves = device.pool_home().make_reserves(device, reserves)?;
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(device.native()));
        // `nextDrawable` waits at most a second, then gives none: the bound of an acquisition
        // without a link (§3.20).
        layer.setAllowsNextDrawableTimeout(true);
        apply_desc(&layer, desc)?;
        // Before the number of images is read, which sizes the ways back of the surface.
        if let Some(images) = desc.images {
            layer.setMaximumDrawableCount(images.get() as usize);
        }
        let host = attach(window, &layer, main)?;
        // The size of the images after the frame and the scale, as `resize_layer` sets them.
        host.fit(&layer, extent)?;
        let images = layer.maximumDrawableCount();
        let shared = Arc::new(SurfaceShared::new(
            images,
            times.mode == PresentedTimesMode::Keep,
        ));
        let placed = with_table(main, |table| {
            table.insert(Held {
                host,
                shared: Arc::clone(&shared),
                link: None,
            })
        });
        let entry = match placed {
            Ok(entry) => entry,
            Err((refused, held)) => {
                held.end();
                return Err(refused);
            }
        };
        // Under Metal 4, the images of the layer are resident through its own residency set,
        // which every queue that may present takes (P180).
        let queues = metal4_queues(device);
        if !queues.is_empty() {
            let images = layer.residencySet();
            for queue in &queues {
                queue.addResidencySet(&images);
            }
        }
        let (home, held) = sync_channel(images);
        let reserves = made_reserves.publish(device.pool_home());
        Ok(BridgeSurface {
            id: NEXT_SURFACE.fetch_add(1, Ordering::Relaxed),
            device: device.id(),
            layer: SurfaceLayer(layer),
            entry,
            shared,
            generation: 0,
            desc: *desc,
            made_images: images,
            extent,
            largest_side,
            home,
            held,
            sink: None,
            update: None,
            queues,
            core: Arc::clone(device.service_home()),
            missed: 0,
            acquisitions: AcquireCounts::default(),
            mode: times.mode,
            times: TimeKeeper::new(images, times.history_images.get()),
            lost_seen: 0,
            turn: TurnReads::default(),
            _reserves: reserves,
            table: device.weak_table(),
            inscriptions: (0..images).map(|_| None).collect(),
            marks: 0,
            trim: None,
            fresh_images: 0,
        })
    })
}

/// The counts of the acquisitions without a link (F21): the decision,
/// apart from the native call, so that the tests try it by values (§12).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct AcquireCounts {
    /// Acquisitions whose `nextDrawable` gave no image within the bound of the layer.
    expired: u64,
    /// The wait of the last, in nanoseconds of the clock of Core Animation.
    last_wait_ns: u64,
}

impl AcquireCounts {
    /// An acquisition that gave an image or not, after a wait of `waited` seconds.
    fn note(&mut self, given: bool, waited: f64) {
        self.last_wait_ns = t3dd_base::nanoseconds_from_seconds(waited);
        if !given {
            self.expired += 1;
        }
    }
}

/// Whether the images presented were read in the turn of the thread of presentation (§3.20). A
/// turn begins at `link_update`, which always reads, or at an `acquire` with no `link_update`
/// since the last `acquire`; the `acquire` after a `link_update` and the presentation read nothing
/// more.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct TurnReads {
    /// Raised by `link_update`, lowered by the `acquire` that ends its turn.
    read: bool,
}

impl TurnReads {
    /// `link_update` read: the `acquire` of its turn reads nothing more.
    fn link_update_read(&mut self) {
        self.read = true;
    }

    /// Whether `acquire` reads: only if no `link_update` read in its turn, which it ends.
    fn acquire_reads(&mut self) -> bool {
        !core::mem::replace(&mut self.read, false)
    }
}

/// The clock of Core Animation now, in seconds: the clock of the times of a presentation (P158),
/// of the updates of a display link and of the times of its presentations. Its base is not
/// written by Apple: a caller brings these times to its own clock by the gap between two readings
/// taken one after the other, this one and its own. One safe call, no allocation.
#[inline]
pub fn media_time() -> f64 {
    CACurrentMediaTime()
}

/// The Metal 4 queues of `device`: none on the Metal 3 path.
fn metal4_queues(device: &BridgeDevice) -> Box<[Retained<ProtocolObject<dyn MTL4CommandQueue>>]> {
    (0..device.queue_count())
        .filter_map(
            |index| match device.queue_object(NativeQueue::from_index(index)) {
                Ok(QueueObject::Metal4(queue)) => Some(Retained::clone(queue)),
                _ => None,
            },
        )
        .collect()
}

/// A description a layer takes: a format of [`LAYER_FORMATS`] (P111), no number of images or one
/// of [`LAYER_IMAGE_COUNTS`], and the synchronisation with the display on, or off under macOS
/// alone, the one system whose layer can turn it off.
fn check_desc(desc: &LayerDesc) -> Result<(), BridgeError> {
    let format = LAYER_FORMATS.contains(&desc.format);
    let images = desc
        .images
        .is_none_or(|images| LAYER_IMAGE_COUNTS.contains(&images.get()));
    let sync = desc.display_sync || cfg!(target_os = "macos");
    if format && images && sync {
        Ok(())
    } else {
        Err(BridgeError::InvalidDescription)
    }
}

/// A size of images: not zero, and no side past the largest side of a texture of the device.
fn check_extent(extent: LayerExtent, largest_side: u32) -> Result<(), BridgeError> {
    let inside = |side: u32| side > 0 && side <= largest_side;
    if inside(extent.width) && inside(extent.height) {
        Ok(())
    } else {
        Err(BridgeError::OutOfBounds)
    }
}

/// Sets the layer to `desc`: its color space first (P191), then its format, `framebufferOnly` by
/// the path (P84), its range, its opacity and, under macOS, its synchronisation with the display,
/// either way. A color space the system does not make is refused before anything is set
/// (`gpu.path_blocked`): the layer is as it was. Its number of images is not set here: the making
/// of the surface sets it before reading it, and `configure` within the number of the making.
/// Off the image; the color space is made here, in the pool of the call (P181).
fn apply_desc(layer: &CAMetalLayer, desc: &LayerDesc) -> Result<(), BridgeError> {
    set_color_space(layer, desc.color_space)?;
    layer.setPixelFormat(pixel_format(desc.format));
    layer.setFramebufferOnly(desc.final_copy == FinalCopy::Compose);
    layer.setWantsExtendedDynamicRangeContent(desc.extended_range);
    layer.setOpaque(desc.opaque);
    // Elsewhere the layer has no such setting, and `check_desc` refused it off.
    #[cfg(target_os = "macos")]
    layer.setDisplaySyncEnabled(desc.display_sync);
    Ok(())
}

/// Sets the color space of `layer` (§3.20, P191). Under macOS, sRGB, Display P3 and sRGB extended
/// come from `NSColorSpace` of `objc2-app-kit`, without `unsafe`; off macOS (iOS, tvOS,
/// visionOS), where `objc2-app-kit` does not exist, they come from their names, read from Core
/// Graphics. The three spaces `NSColorSpace` lacks come from their names on every system. A
/// space the system does not make is refused, the layer's as it was (`gpu.path_blocked`).
fn set_color_space(layer: &CAMetalLayer, space: SurfaceColorSpace) -> Result<(), BridgeError> {
    let name = match space {
        #[cfg(target_os = "macos")]
        SurfaceColorSpace::Srgb => return set_app_kit_space(layer, NSColorSpace::sRGBColorSpace()),
        #[cfg(target_os = "macos")]
        SurfaceColorSpace::DisplayP3 => {
            return set_app_kit_space(layer, NSColorSpace::displayP3ColorSpace());
        }
        #[cfg(target_os = "macos")]
        SurfaceColorSpace::ExtendedSrgb => {
            return set_app_kit_space(layer, NSColorSpace::extendedSRGBColorSpace());
        }
        // SAFETY: P191 — a constant of Core Graphics, defined once the framework is loaded, which
        // `objc2-core-graphics` links; read once per `configure`, off the image.
        SurfaceColorSpace::ExtendedLinearSrgb => unsafe { kCGColorSpaceExtendedLinearSRGB },
        // SAFETY: P191 — as above.
        SurfaceColorSpace::Pq => unsafe { kCGColorSpaceITUR_2100_PQ },
        // SAFETY: P191 — as above.
        SurfaceColorSpace::Hlg => unsafe { kCGColorSpaceITUR_2100_HLG },
        // SAFETY: P191 — as above.
        #[cfg(not(target_os = "macos"))]
        SurfaceColorSpace::Srgb => unsafe { objc2_core_graphics::kCGColorSpaceSRGB },
        // SAFETY: P191 — as above.
        #[cfg(not(target_os = "macos"))]
        SurfaceColorSpace::DisplayP3 => unsafe { objc2_core_graphics::kCGColorSpaceDisplayP3 },
        // SAFETY: P191 — as above.
        #[cfg(not(target_os = "macos"))]
        SurfaceColorSpace::ExtendedSrgb => unsafe {
            objc2_core_graphics::kCGColorSpaceExtendedSRGB
        },
    };
    let made = CGColorSpace::with_name(Some(name)).ok_or(BridgeError::PathBlocked)?;
    layer.setColorspace(Some(&made));
    Ok(())
}

/// Sets on `layer` the space of Core Graphics that `named` of AppKit holds (§3.20, P191): refused
/// when it holds none (`gpu.path_blocked`), the layer's as it was.
#[cfg(target_os = "macos")]
fn set_app_kit_space(
    layer: &CAMetalLayer,
    named: Retained<NSColorSpace>,
) -> Result<(), BridgeError> {
    let made = named.CGColorSpace().ok_or(BridgeError::PathBlocked)?;
    layer.setColorspace(Some(&made));
    Ok(())
}

/// A side of the images of a layer in whole pixels, bounded by the largest side of the device: the
/// size `resize_layer` posed is one of them, checked; any other value is brought inside.
fn whole_pixels(side: f64, largest: u32) -> u32 {
    let bounded = side.clamp(0.0, f64::from(largest));
    // The size posed is whole and inside `0..=largest`: the cast drops no whole part; it gives
    // zero for a NaN.
    bounded as u32
}

/// The size of the images of a layer, in the type of the layer.
fn size_of(extent: LayerExtent) -> NSSize {
    NSSize::new(f64::from(extent.width), f64::from(extent.height))
}

/// A copy of the host of the surface at `rank`, taken out of the borrow of the table: a message to a
/// view may call back into this crate (an observer of its frame), which may borrow the table.
fn host_of(rank: u32, main: MainThreadMarker) -> Option<Host> {
    with_table(main, |table| {
        table
            .entries
            .get(rank as usize)
            .and_then(|entry| entry.held.as_ref())
            .map(|held| held.host.clone())
    })
}

impl BridgeSurface {
    /// The device of the surface.
    pub fn device(&self) -> DeviceId {
        self.device
    }

    /// The size of its images, in pixels.
    pub fn extent(&self) -> LayerExtent {
        self.extent
    }

    /// What its layer is set to.
    pub fn desc(&self) -> LayerDesc {
        self.desc
    }

    /// The number of images of its layer read at the making of the surface, after the number
    /// asked was set (`LayerDesc::images`), or the layer's own when none was: the bound of the
    /// number `configure` sets, fixed for the life of the surface. Read without a native call.
    pub fn made_images(&self) -> u32 {
        t3dd_base::saturated_u32(self.made_images)
    }

    /// The number of images of its layer in service: the one `configure` set last, or the number
    /// of the making. Read without a native call.
    pub fn images(&self) -> u32 {
        self.desc
            .images
            .map_or_else(|| self.made_images(), NonZeroU32::get)
    }

    /// Its counts ([`SurfaceCounters`]): of its acquisitions, of its presentations at a time, of
    /// the images of its link, of the calls of the target of its link, and of the times of its
    /// presentations. Read from the surface and from what it shares with that target, without
    /// any native call.
    pub fn counters(&self) -> SurfaceCounters {
        let times = self.times.counts();
        SurfaceCounters {
            missed: self.missed,
            acquire_expired: self.acquisitions.expired,
            last_acquire_wait_ns: self.acquisitions.last_wait_ns,
            past_times: self.shared.past_times.load(Ordering::Relaxed),
            // `Acquire`: pairs with the `Release` of the deposit it counts.
            link_deposits: self.shared.deposits.load(Ordering::Acquire),
            link_replaced: self.shared.replaced.load(Ordering::Relaxed),
            delegate_off_main: self.shared.delegate_off_main.load(Ordering::Relaxed),
            skipped: times.skipped,
            times_lost: times.lost,
            without_time: times.without_time + self.shared.lost_returns.load(Ordering::Relaxed),
            fresh_images: self.fresh_images,
        }
    }

    /// Hands each new time of its presentations to `sink`, once, oldest first, then forgets it (F21
    /// `take_presented_times`; P149): the realization keeps the only history. Without any native
    /// call. Under Metal, a time is known once an image kept has it, read once per turn: at
    /// `link_update`, or at `acquire` when no `link_update` came since the last `acquire`; with
    /// [`PresentedTimesMode::Estimate`], every time is `Estimated`. In seconds of the clock of Core
    /// Animation. At most `history_images` times wait between two takings: past them, the oldest is
    /// lost, counted (`times_lost`).
    ///
    /// Cost: one call of `sink` per time handed; no allocation.
    pub fn take_presented_times(&mut self, sink: &mut dyn FnMut(PresentedTime)) {
        self.times.take(sink);
    }

    /// Reads the images presented (P149), on the thread of presentation: those back from their
    /// batch are kept, the oldest kept let go without a time at the bound of the layer; then the
    /// time of each kept image is read, and those settled wait to be taken. Under
    /// [`PresentedTimesMode::Estimate`], the times of the images submitted since wait as they
    /// are.
    ///
    /// Cost: one pop per image back, and one more that finds none; one message per image kept
    /// (`presentedTime`), the identity of each read at its acquisition; one read of the clock only
    /// when one is let go without a time. Under `Estimate`, one pop per image submitted and no
    /// message. One atomic read of the count of what found the way back full, and one pop per entry
    /// spilled once it moved. No allocation, no lock.
    fn read_presented(&mut self) {
        // What found the way back full is older than what is on it.
        self.shared
            .take_spilled(&mut self.lost_seen, &mut self.times);
        while let Some(back) = self.shared.returned.pop() {
            match back {
                Returned::Image {
                    image,
                    drawable_id,
                    expected,
                } => self.times.keep(image, drawable_id, expected, media_time),
                Returned::Estimated {
                    drawable_id,
                    seconds,
                } => self.times.estimate(drawable_id, seconds),
            }
        }
        if self.mode == PresentedTimesMode::Keep {
            self.times.read(|image| image.0.presentedTime());
        }
    }

    /// The time of an image to present by a surface set to estimate (P149): the time aimed at, or
    /// the link's, or now; held by the image, it is entered once the image is submitted, never if
    /// its batch is thrown away. Its identity read at its acquisition, and a read of the clock
    /// without either.
    pub(crate) fn estimate_presented(&self, image: &mut SurfaceImage, aimed: Option<f64>) {
        if self.mode != PresentedTimesMode::Estimate {
            return;
        }
        let drawable_id = image.drawable_id().unwrap_or_default();
        let seconds = aimed.or(image.expected).unwrap_or_else(media_time);
        image.estimate = Some((drawable_id, seconds));
    }

    /// Sets the layer to `desc` (F21 `configure`; P84, P111, P191), from the thread that holds the
    /// surface: its format, its path, its range, its color space, its opacity and its
    /// synchronisation with the display, and its number of images. A number up to the number of the
    /// making ([`LayerDesc::images`]) is set on the layer (`setMaximumDrawableCount`, only when it
    /// is not the number in service), without a new chain: an image taken before stays valid and
    /// comes back to its place; a larger one is refused, nothing changed
    /// (`gpu.invalid_description`; the surface is made again to pass it); `None` keeps the number
    /// in service. The ways back keep the size of the making; the images kept until their time are
    /// bounded by the number in service, the oldest past it let go without a time, `Estimated` and
    /// counted. No `configure` makes a new chain (the generation moves on at `recreate` only): an
    /// image taken before stays of the chain, and one whose size, format or path is no longer the
    /// layer's is let go: refused at its presentation (`gpu.surface.image_stale`), or passed by
    /// `acquire` when it comes back held. A change of the format or of the path lets go the images
    /// waiting (held, of the newest update, in the sink), of the layer as it was, and retires the
    /// inscriptions of the textures of the layer (on the path `compose`: their textures are of the
    /// layer as it was); any other change keeps them. On the path `compose`, a number of images
    /// lowered retires none at once (an image taken before stays valid and comes back to its
    /// place); at the end of each whole turn of the new number, counted in the textures Core
    /// Animation gives (an acquisition whose inscription is refused among them, an image coming
    /// back held not), it retires the inscriptions no acquisition took during the turn and no image
    /// holds, and arms the next turn while more places are inscribed than the number; a number
    /// raised retires none and ends the turns. A change of the color space or of the range takes
    /// off the metadata of extended range set before (P112): none stays on a space it does not
    /// describe. A color space the system does not make is refused, nothing changed
    /// (`gpu.path_blocked`). The settings and the metadata taken off go in one transaction of Core
    /// Animation, closed before the return: the compositor receives the new space and the absence
    /// of metadata together, from whatever thread holds the surface (§3.20). Off the image: the
    /// color space is made here, in a pool of its own (P181).
    pub fn configure(&mut self, desc: &LayerDesc) -> Result<(), BridgeError> {
        check_desc(desc)?;
        if desc
            .images
            .is_some_and(|images| images.get() as usize > self.made_images)
        {
            return Err(BridgeError::InvalidDescription);
        }
        let in_service = self
            .desc
            .images
            .map_or(self.made_images, |images| images.get() as usize);
        let images = desc
            .images
            .map(|images| images.get() as usize)
            .filter(|&images| images != in_service);
        // Only a change of more than the number of images sets the rest of the layer again.
        let rest_changed = LayerDesc {
            images: self.desc.images,
            ..*desc
        } != self.desc;
        // A change of the format or of the path makes the images waiting unfit for the layer:
        // they are let go; any other change keeps them.
        let remade = desc.format != self.desc.format || desc.final_copy != self.desc.final_copy;
        if rest_changed || images.is_some() {
            let layer = &self.layer.0;
            // Metadata of extended range describe one space: none stays on another (P112).
            let clears = desc.color_space != self.desc.color_space
                || desc.extended_range != self.desc.extended_range;
            crate::autorelease::per_call(|| {
                in_transaction(|| {
                    // The rest of the layer is set again only when it changes: a change of the
                    // number alone makes no color space.
                    if rest_changed {
                        apply_desc(layer, desc)?;
                    }
                    if let Some(images) = images {
                        layer.setMaximumDrawableCount(images);
                    }
                    if clears {
                        layer.setEDRMetadata(None);
                    }
                    Ok(())
                })
            })?;
        }
        self.desc = LayerDesc {
            images: desc.images.or(self.desc.images),
            ..*desc
        };
        if let Some(images) = images {
            self.times.bound_kept(images, media_time);
            // A number lowered may leave places Core Animation no longer gives a texture to:
            // those no acquisition takes again during a whole turn of the new number are retired
            // then, turn after turn while more places are inscribed than the number; an image taken
            // before keeps its place. A number raised retires nothing.
            self.trim = (images < in_service)
                .then(|| Trim::after(self.marks, u64::try_from(images).unwrap_or(u64::MAX)));
        }
        if remade {
            self.let_go_held();
            self.retire_inscriptions();
        }
        Ok(())
    }

    /// Takes the size the layer has now, after `resize_layer` on the main thread (F21
    /// `recreate`; P89): the generation moves on, the images held of the chain before are let go,
    /// and those still out are refused at their presentation. On the path `compose`, the
    /// inscriptions of the textures of the chain before leave the table: retired now, given back by
    /// the service point once no batch nor the GPU can still name them. The number of images in
    /// service is kept: the layer's own is not touched. Never waits; the link, posed on the layer,
    /// is not touched.
    pub fn recreate(&mut self) {
        let size = self.layer.0.drawableSize();
        self.extent = LayerExtent {
            width: whole_pixels(size.width, self.largest_side),
            height: whole_pixels(size.height, self.largest_side),
        };
        self.generation += 1;
        self.let_go_held();
        self.retire_inscriptions();
    }

    /// Retires every inscription of a texture of its layer (on the path `compose`), and frees
    /// every place: the images still out are of a layer as it was. The device gone, the table
    /// went with it: nothing is left to retire. Off the steady state: a push of each inscription
    /// retired on the way to the service point, which may allocate.
    fn retire_inscriptions(&mut self) {
        self.trim = None;
        if self.inscriptions.iter().all(Option::is_none) {
            return;
        }
        let table = self.table.upgrade();
        for place in &mut self.inscriptions {
            if let (Some(kept), Some(table)) = (place.take(), table.as_deref()) {
                retire_inscription(table, &self.core, kept.slot);
            }
        }
        for held in &self.shared.held_places {
            held.store(0, Ordering::Release);
        }
    }

    /// After a number of images lowered (`Trim`), counts the acquisition of mark `mark`, `drawn`
    /// if its texture was given by Core Animation; at the end of each whole turn, retires the
    /// inscriptions no acquisition took during the turn and no image acquired or held holds
    /// ([`end_of_turn`]), and arms the next turn while more places are inscribed than the new
    /// number. Off the steady state: armed only after a lowering; a push of each inscription
    /// retired, which may allocate.
    fn trim_after_lowering(&mut self, mark: u64, drawn: bool) {
        let Some(trim) = self.trim.as_mut() else {
            return;
        };
        if !trim.acquired(drawn) {
            return;
        }
        let trim = *trim;
        let held = &self.shared.held_places;
        let (retired, next) = end_of_turn(
            trim,
            self.inscriptions
                .iter()
                .zip(held.iter())
                .map(|(place, held)| {
                    (
                        place.as_ref().map(|kept| kept.acquired),
                        // `Acquire`: pairs with the `Release` of the image that freed the place.
                        held.load(Ordering::Acquire) != 0,
                    )
                }),
            mark,
        );
        self.trim = next;
        if retired == 0 {
            return;
        }
        let table = self.table.upgrade();
        for (index, place) in self.inscriptions.iter_mut().enumerate().take(TURN_PLACES) {
            if retired & (1 << index) == 0 {
                continue;
            }
            if let (Some(kept), Some(table)) = (place.take(), table.as_deref()) {
                retire_inscription(table, &self.core, kept.slot);
            }
        }
    }

    /// Whether `image`, on the path `compose`, is inscribed in a place that still holds its
    /// slot: the condition of its presentation. Its inscription refused, its place retired since
    /// (a `configure` of the path or of the format), or its place inscribed anew since, it is
    /// not: no batch wrote its texture through a slot alive now. One comparison.
    pub(crate) fn keeps_inscription_of(&self, image: &SurfaceImage) -> bool {
        match image.inscribed {
            Inscribed::At { place, slot, .. } => self
                .inscriptions
                .get(place as usize)
                .and_then(Option::as_ref)
                .is_some_and(|kept| kept.slot == slot),
            Inscribed::Nowhere | Inscribed::Refused(_) => false,
        }
    }

    /// The inscription of the texture of the image being given, on the path `compose`: its texture
    /// is looked for among the places by its address, compared without a message; found, its place
    /// and its slot are taken again; unknown, it is inscribed ([`Self::inscribe`]). The image takes
    /// a new mark on its place, which it holds until it is presented or let go.
    ///
    /// Cost on the steady state: one comparison of addresses per place, at most as many as the
    /// layer has images, and one atomic store. No allocation, no lock.
    fn inscribed(
        &mut self,
        texture: &Retained<ProtocolObject<dyn MTLTexture>>,
        drawn: bool,
    ) -> Inscribed {
        self.marks += 1;
        let mark = self.marks;
        let found = self
            .inscriptions
            .iter_mut()
            .enumerate()
            .find_map(|(place, kept)| {
                kept.as_mut()
                    .filter(|kept| core::ptr::eq(&*kept.texture.0, &**texture))
                    .map(|kept| (place, kept))
            });
        let (place, slot, fresh) = match found {
            Some((place, kept)) => {
                kept.acquired = mark;
                (place, kept.slot, false)
            }
            None => match self.inscribe(texture, mark) {
                Ok((place, slot)) => (place, slot, true),
                Err(refused) => {
                    // Refused, the texture was still given by Core Animation: it counts in the
                    // turn.
                    self.trim_after_lowering(mark, drawn);
                    return Inscribed::Refused(refused);
                }
            },
        };
        if let Some(held) = self.shared.held_places.get(place) {
            held.store(mark, Ordering::Relaxed);
        }
        self.trim_after_lowering(mark, drawn);
        Inscribed::At {
            place: t3dd_base::saturated_u32(place),
            slot,
            fresh,
            mark,
        }
    }

    /// Inscribes `texture` in the table, as a texture of its layer the boundary never destroys
    /// (one `Arc`), on a free place, else on the place acquired least recently among those no
    /// image acquired or held holds, whose inscription is retired after the last batch that may
    /// name it; gives the place. Refused, nothing inscribed and nothing retired: a texture whose
    /// format is no longer the layer's (`gpu.surface.image_stale`; one message, read here only,
    /// never on the steady state); every place held (`gpu.out_of_bounds`, a fault the count of
    /// the images makes impossible); the device gone or being destroyed (`gpu.use_after_destroy`:
    /// its table gone, or its service point closed, which would never give the inscription
    /// back); the table full (`gpu.table_full`). Gives the place and the slot; the place takes the
    /// mark of the acquisition, `mark`. Off the steady state: at most as many times per chain as
    /// the layer has images while Core Animation gives its textures again; it allocates.
    fn inscribe(
        &mut self,
        texture: &Retained<ProtocolObject<dyn MTLTexture>>,
        mark: u64,
    ) -> Result<(usize, NativeSlot), BridgeError> {
        if texture.pixelFormat() != pixel_format(self.desc.format) {
            return Err(BridgeError::SurfaceImageStale);
        }
        let held = &self.shared.held_places;
        let place = place_for_inscription(self.inscriptions.iter().zip(held.iter()).map(
            |(place, held)| {
                (
                    place.as_ref().map(|kept| kept.acquired),
                    // `Acquire`: pairs with the `Release` of the image that freed the place.
                    held.load(Ordering::Acquire) != 0,
                )
            },
        ))
        .ok_or(BridgeError::OutOfBounds)?;
        let table = self.table.upgrade().ok_or(BridgeError::NotLive)?;
        if !self.core.is_open() {
            return Err(BridgeError::NotLive);
        }
        let reservation = table.reserve(None)?;
        if let Some(kept) = self.inscriptions.get_mut(place).and_then(Option::take) {
            retire_inscription(&table, &self.core, kept.slot);
        }
        let object = layer_texture_object(texture, self.desc.format);
        let slot = reservation.publish_owned(Arc::new(object));
        if let Some(free) = self.inscriptions.get_mut(place) {
            *free = Some(Inscription {
                texture: SharedTexture(Retained::clone(texture)),
                slot,
                acquired: mark,
            });
        }
        self.fresh_images += 1;
        Ok((place, slot))
    }

    /// Lets go the images held alone (acquired, not presented: P150), and gives how many, for the
    /// count of the caller (F21 `let_go_held`). The generation of the chain does not move, and
    /// the updates of the link are not touched: they hold no image. Never waits.
    ///
    /// Cost: one receive per image held, and one more. No allocation.
    pub fn let_go_held(&mut self) -> u32 {
        let mut let_go = 0;
        while let Ok(held) = self.held.try_recv() {
            self.shared.free_place(held.inscribed);
            let_go += 1;
        }
        let_go
    }

    /// Puts the surface above the other surfaces of its view, on the main thread: it is made below
    /// them. The other subviews of the view stay above it.
    /// For a surface that takes the view back from another one still alive.
    pub fn raise(&self, main: MainThreadMarker) {
        if let Some(host) = host_of(self.entry, main) {
            in_transaction(|| host.raise());
        }
    }

    /// Sets the size of the layer's images to `extent`, the frame of its child view (AppKit) or
    /// its own frame (UIKit) to the bounds of the view, and its scale to `extent` across those
    /// bounds, on the main thread (F21 `resize_layer`; P154). Refused, nothing changed, once the
    /// view received is gone (`gpu.surface.window_unavailable`). The link is not touched. Then
    /// `recreate`, on the thread of the surface.
    pub fn resize_layer(
        &mut self,
        extent: LayerExtent,
        main: MainThreadMarker,
    ) -> Result<(), BridgeError> {
        sweep(main);
        check_extent(extent, self.largest_side)?;
        match host_of(self.entry, main) {
            Some(host) => host.fit(&self.layer.0, extent),
            None => {
                in_transaction(|| self.layer.0.setDrawableSize(size_of(extent)));
                Ok(())
            }
        }
    }

    /// Makes the display link of the layer, on the main thread (F21 `display_link`; P154 to
    /// P156): its description within the bounds of P155 (`gpu.surface.link_out_of_bounds`); the
    /// link made on the child view of this surface, its target made once with it, its range set, posed on the run loop of the main thread in the common modes; the sink a queue of one
    /// place, where the newest update replaces the one before, shared by the target, which
    /// holds the thread of `sink` to wake, and by the surface. A second call ends the first link:
    /// the controls of the first are refused after. In a pool of its own (P181). Off the image: it
    /// allocates.
    pub fn display_link(
        &mut self,
        desc: &DisplayLinkDesc,
        sink: DisplayLinkSink,
        main: MainThreadMarker,
    ) -> Result<DisplayLinkControl, BridgeError> {
        crate::autorelease::per_call(|| self.make_link(desc, sink, main))
    }

    /// The body of [`Self::display_link`], inside its pool.
    fn make_link(
        &mut self,
        desc: &DisplayLinkDesc,
        sink: DisplayLinkSink,
        main: MainThreadMarker,
    ) -> Result<DisplayLinkControl, BridgeError> {
        sweep(main);
        let latency = link_latency(desc.latency_frames)?;
        let range = link_range(&desc.rate)?;
        let host = host_of(self.entry, main).ok_or(BridgeError::LinkEnded)?;
        // Never a link while a presentation at a time is accepted and not given to the API, and
        // never such a presentation once a link is (P158): each side raises its own word, then
        // reads the other's, all in sequential consistency, so at least one sees the other.
        self.shared.linked.store(true, Ordering::SeqCst);
        if self.shared.timed.load(Ordering::SeqCst) > 0 {
            if self.sink.is_none() {
                self.shared.linked.store(false, Ordering::SeqCst);
            }
            return Err(BridgeError::TargetTimeWithLink);
        }
        let shared_sink = Arc::new(ArrayQueue::new(SINK_PLACES));
        let target = LinkTarget::made(
            main,
            LinkIvars {
                shared: Arc::clone(&self.shared),
                sink: Arc::clone(&shared_sink),
                wake: sink.wake,
                latency: AtomicU8::new(latency),
            },
        );
        let rank = self.entry;
        let link = Link::posed(&host, target, range, false, main);
        let placed = with_table(main, |table| {
            let Some(entry) = table.entries.get_mut(rank as usize) else {
                return Err(link);
            };
            let Some(held) = entry.held.as_mut() else {
                return Err(link);
            };
            let before = held.link.replace(link);
            if before.is_some() {
                entry.generation += 1;
            }
            Ok((entry.generation, before))
        });
        let (generation, before) = match placed {
            Ok(placed) => placed,
            Err(unplaced) => {
                unplaced.end();
                return Err(BridgeError::LinkEnded);
            }
        };
        if let Some(before) = before {
            before.end();
        }

        self.sink = Some(shared_sink);
        self.update = None;
        Ok(DisplayLinkControl { rank, generation })
    }

    /// The newest update of the link, on the thread of presentation (F21 `link_update`; §3.20):
    /// taken from the sink, never waiting; kept for the next `acquire`, whose image is
    /// expected at its time; it replaces one no image was acquired for, counted (`link_replaced`,
    /// P157).
    /// `None` without a link, or with no update since the last.
    ///
    /// It begins a turn: the images presented are read (`read_presented`), and the `acquire` of
    /// the turn reads them no more.
    ///
    /// Cost: the reading of the images presented (`read_presented`), one receive on the sink. No
    /// allocation.
    pub fn link_update(&mut self) -> Option<LinkUpdate> {
        self.read_presented();
        self.turn.link_update_read();
        let update = self.sink.as_ref()?.pop()?;
        if self.update.replace(update).is_some() {
            self.shared.replaced.fetch_add(1, Ordering::Relaxed);
        }
        Some(update)
    }

    /// Takes an image to present (F21 `acquire`; P86, P150, P157, P181): an image held by the
    /// surface first (acquired and not presented, of this chain, still fit for the layer: an
    /// unfit one is let go); else `nextDrawable` of the layer, with a link as without, whether its
    /// updates come or not: the link gives the time alone, that of the newest update `link_update`
    /// took, else of the one waiting in the sink, when the image is expected, held or not (one held keeps
    /// its own when no update came since). `nextDrawable` waits at
    /// most a second when every image is taken, then gives none: the layer is made with
    /// `allowsNextDrawableTimeout` true ("if true, `nextDrawable()` returns nil if it can't
    /// provide a drawable in one second; if false, it waits indefinitely", page read), and no
    /// other bound can be given to it, so the delay of `t3dd_gpu` is not taken under Metal. The
    /// wait is measured by two reads of the clock of Core Animation, and an image not given in the
    /// bound is counted (`acquire_expired`). `None` is counted. In a pool of its own. Without a
    /// `link_update` since the last `acquire`, it begins a turn and reads the images presented
    /// first; after one, it reads nothing more. On the path `compose`, the texture of the image
    /// given is inscribed in the table ([`SurfaceImage::slot`]): found among the places of the
    /// surface by its address, or inscribed anew, counted (`fresh_images`).
    ///
    /// Cost: the reading of the images presented (`read_presented`) when it begins the turn, else
    /// one test of a flag; with a link, one receive on the sink when `link_update` took no update
    /// since the last `acquire`, for an image held or not; one receive on the channel of the held
    /// images, and for an image held, one message for its texture and up to four for its fitness;
    /// for another, two messages and two reads of the clock. On the path `compose`,
    /// one message for the texture of an image not held, one comparison of addresses per place,
    /// at most as many as the layer has images, and one atomic store; an inscription anew, at
    /// most as many times per chain as the layer has images, one `Arc` and two messages, and the
    /// retirement of the inscription it replaces. No allocation on the steady state.
    pub fn acquire(&mut self) -> Option<SurfaceImage> {
        crate::autorelease::per_call(|| {
            // Before `nextDrawable`: the images that have their time are let go first (P149), read
            // once per turn.
            if self.turn.acquire_reads() {
                self.read_presented();
            }
            // The newest update, taken by the image given, held or not: an image held shows at its
            // time, no longer at the one it was acquired for.
            let expected = self
                .update
                .take()
                .or_else(|| self.sink.as_ref().and_then(|sink| sink.pop()))
                .map(|newest| newest.target_display);
            // An image held of a chain passed, or no longer fit for the layer (made before a
            // `configure`, let go after it), is let go.
            while let Ok(held) = self.held.try_recv() {
                let texture = held.image.0.texture();
                if held.generation == self.generation && self.fits(&texture) {
                    let inscribed = self.inscribed_if_composed(|| texture, false);
                    return Some(self.image(
                        held.image,
                        held.drawable_id,
                        expected.or(held.expected),
                        inscribed,
                    ));
                }
                self.shared.free_place(held.inscribed);
            }
            let began = media_time();
            let taken = self.layer.0.nextDrawable().map(LayerImage);
            self.acquisitions
                .note(taken.is_some(), media_time() - began);
            match taken {
                Some(image) => {
                    // The identity of the drawable, read once per image, here (one message): its
                    // presentation and its time read it from the image.
                    let drawable_id = image.0.drawableID();
                    let inscribed = self.inscribed_if_composed(|| image.0.texture(), true);
                    Some(self.image(image, drawable_id, expected, inscribed))
                }
                None => {
                    self.missed += 1;
                    None
                }
            }
        })
    }

    /// Gives the layer `metadata` (F21 `set_hdr_metadata`, P112): only on a layer set to show
    /// content of extended range (`gpu.usage_mismatch` otherwise), where the system has the
    /// metadata (`gpu.path_blocked` otherwise). Every refusal comes before any write; the metadata
    /// are set in a transaction of Core Animation, closed before the return, from whatever thread
    /// holds the surface (§3.20). Off the image: the metadata is made here.
    pub fn set_hdr_metadata(&mut self, metadata: &HdrMetadata) -> Result<(), BridgeError> {
        crate::autorelease::per_call(|| {
            if !self.desc.extended_range {
                return Err(BridgeError::UsageMismatch);
            }
            if !CAEDRMetadata::isAvailable() {
                return Err(BridgeError::PathBlocked);
            }
            // P112: metadata only with the space they describe (§3.20).
            let space = match metadata {
                HdrMetadata::Hdr10 { .. } => SurfaceColorSpace::Pq,
                HdrMetadata::Hlg => SurfaceColorSpace::Hlg,
            };
            if self.desc.color_space != space {
                return Err(BridgeError::PathBlocked);
            }
            let made = match *metadata {
                // The luminances of the content are not taken by Metal (§3.20): only those of the
                // display and the scale of the optical output.
                HdrMetadata::Hdr10 {
                    min_nits,
                    max_nits,
                    optical_output_scale,
                    ..
                } => {
                    let fine = |value: f32| value.is_finite() && value >= 0.0;
                    let positive = |value: f32| fine(value) && value > 0.0;
                    if !(fine(min_nits) && positive(max_nits) && positive(optical_output_scale))
                        || min_nits > max_nits
                    {
                        return Err(BridgeError::InvalidDescription);
                    }
                    CAEDRMetadata::HDR10MetadataWithMinLuminance_maxLuminance_opticalOutputScale(
                        min_nits,
                        max_nits,
                        optical_output_scale,
                    )
                }
                HdrMetadata::Hlg => CAEDRMetadata::HLGMetadata(),
            };
            in_transaction(|| self.layer.0.setEDRMetadata(Some(&made)));
            Ok(())
        })
    }

    /// The inscription of the texture of an image on the path `compose` ([`Self::inscribed`]),
    /// the texture given by `texture`; nothing on the path `copy`, where `texture` is not called
    /// (no message).
    fn inscribed_if_composed(
        &mut self,
        texture: impl FnOnce() -> Retained<ProtocolObject<dyn MTLTexture>>,
        drawn: bool,
    ) -> Inscribed {
        if self.desc.final_copy != FinalCopy::Compose {
            return Inscribed::Nowhere;
        }
        self.inscribed(&texture(), drawn)
    }

    fn image(
        &self,
        image: LayerImage,
        drawable_id: usize,
        expected: Option<f64>,
        inscribed: Inscribed,
    ) -> SurfaceImage {
        SurfaceImage {
            surface: self.id,
            generation: self.generation,
            image: Some(image),
            drawable_id,
            expected,
            home: self.home.clone(),
            shared: Arc::clone(&self.shared),
            timed: false,
            past_time: false,
            estimate: None,
            inscribed,
        }
    }

    /// Whether `texture`, of an image of its layer, is fit for the layer now (P84): the size of
    /// the chain, the format of the layer, and its path: on the path `copy`, a texture that is not
    /// `framebufferOnly`, so that the copy never writes a texture that refuses it; on the path
    /// `compose`, either kind, a render target taking both. The one place of this rule: an image
    /// unfit, made before a `configure` or a resize and given after it, is let go at `acquire`
    /// when it comes back held, and at its presentation otherwise (`gpu.surface.image_stale`).
    /// Three messages, four on the path `copy`.
    pub(crate) fn fits(&self, texture: &ProtocolObject<dyn MTLTexture>) -> bool {
        texture.width() == self.extent.width as usize
            && texture.height() == self.extent.height as usize
            && texture.pixelFormat() == pixel_format(self.desc.format)
            && (self.desc.final_copy == FinalCopy::Compose || !texture.isFramebufferOnly())
    }

    /// Whether `image` is of this surface and of its chain now (P87).
    pub(crate) fn owns(&self, image: &SurfaceImage) -> bool {
        image.surface == self.id && image.generation == self.generation
    }
}

impl Drop for BridgeSurface {
    /// Destroys the surface. On the main thread: its link invalidated, then its target let go,
    /// its child view or its layer taken out of the view, its entry given back and the
    /// generation of its link moved on. Elsewhere (a fault of the caller): the flag "finished"
    /// raised, then the end of the entry asked of the main queue (`DispatchQueue::main()
    /// .exec_async` of `dispatch2`, safe, never waiting, its closure of no size boxed without an
    /// allocation): the entry ends at the next turn of the main queue, without a later call, and
    /// until then its target pauses its link (§3.20). Until that turn, the child
    /// view, its last image shown and the paused link stay alive. The residency set of its images
    /// leaves the queues it was set on.
    fn drop(&mut self) {
        // The residency set of the layer is given to be released later: a pool of its own (P181).
        crate::autorelease::per_call(|| self.end());
    }
}

impl BridgeSurface {
    /// The body of the destruction, inside its pool.
    fn end(&mut self) {
        // `Release`: what the surface did happens before what the target of the link and the sweep do next.
        self.shared.finished.store(true, Ordering::Release);
        // The textures of its layer leave the table once no batch nor the GPU can name them.
        self.retire_inscriptions();
        if !self.queues.is_empty() {
            // Out of the queues once no batch may name an image of the layer (P180, P194): one
            // retain of the layer, and the queues moved, no allocation but the push of the end.
            self.core.end_surface(SurfaceEnd {
                layer: SurfaceLayer(Retained::clone(&self.layer.0)),
                queues: core::mem::take(&mut self.queues),
                epoch: 0,
            });
        }
        // The table of the main thread may be gone already when the surface dies at the end of
        // that thread: then there is nothing left to end.
        if MainThreadMarker::new().is_none() {
            DispatchQueue::main().exec_async(sweep_on_the_main_queue);
        } else if let Ok(Some(held)) =
            MAIN_TABLE.try_with(|table| table.borrow_mut().take(self.entry))
        {
            held.end();
        }
    }
}

/// The end of the surfaces let go off the main thread, run by the main queue (§3.20): the main
/// queue runs on the main thread, whose marker is taken; once the table of the main thread is gone
/// (the end of the process), nothing is left to end.
fn sweep_on_the_main_queue() {
    if let Some(main) = MainThreadMarker::new()
        && MAIN_TABLE.try_with(|_| ()).is_ok()
    {
        sweep(main);
    }
}

/// An image of a surface, to present (F21): one value, consumed by its presentation (P86). Let
/// go without being presented, it comes back to its surface, held, and the next acquisition takes
/// it again (P150); of a chain recreated since, it is let go (retired).
#[derive(Debug)]
pub struct SurfaceImage {
    surface: u64,
    generation: u64,
    image: Option<LayerImage>,
    /// The identity of its drawable in its layer (`drawableID`), read once, at its acquisition.
    drawable_id: usize,
    /// The time the system expects it to show, for an image of the link.
    expected: Option<f64>,
    home: SyncSender<HeldImage>,
    /// What its surface shares: its link, the presentations at a time (P158), and the way back of
    /// the images presented (P149).
    shared: Arc<SurfaceShared>,
    /// Whether it is accepted for a presentation at a time.
    timed: bool,
    /// Whether it is presented at a time already past: counted once it is taken for its
    /// presentation, never if its batch is thrown away (P158).
    past_time: bool,
    /// The identity of its drawable and the time estimated of its presentation, under
    /// [`PresentedTimesMode::Estimate`]: sent back to its surface at its submission (P149).
    estimate: Option<(usize, f64)>,
    /// Where its texture is inscribed, on the path `compose`.
    inscribed: Inscribed,
}

impl SurfaceImage {
    /// Where the texture of the image is inscribed in the table of the boundary: on the path
    /// `compose`, its place among the places of inscription of its surface, its slot (a render
    /// target of the size and the format of the image, which a batch names to write it before it
    /// presents it) and whether the inscription was made for this acquisition (`true`) or taken
    /// again from an acquisition before (`false`); on the path `copy`, `None`. The inscription
    /// refused at the acquisition, its refusal: a texture whose format is no longer the layer's
    /// (`gpu.surface.image_stale`), every place held (`gpu.out_of_bounds`, a fault), the device
    /// gone or being destroyed (`gpu.use_after_destroy`), the table full (`gpu.table_full`); the
    /// image is still the caller's, held again if let go. Read without a message.
    ///
    /// **The contract of the caller**: the commands that write the slot are encoded in the batch
    /// that presents this image ([`crate::NativeBatch::present`]), before it, and never after its
    /// presentation nor in another batch. The boundary does not check it, so as to pay nothing more
    /// on the path of an image: the slot stays live while its place keeps the texture, so a write
    /// encoded after the presentation, or in a batch submitted before the one that presents (under
    /// Metal 4, before the queue waited for the drawable), may write an image the screen holds; a
    /// fault of the caller that gives a wrong image, never a fault of memory (the texture lives
    /// while its slot does).
    pub fn slot(&self) -> Result<Option<(u32, NativeSlot, bool)>, BridgeError> {
        match self.inscribed {
            Inscribed::Nowhere => Ok(None),
            Inscribed::At {
                place, slot, fresh, ..
            } => Ok(Some((place, slot, fresh))),
            Inscribed::Refused(refused) => Err(refused),
        }
    }

    /// The identity of its drawable in its layer (`drawableID`, read at its acquisition: no
    /// message), while it is not presented.
    pub fn drawable_id(&self) -> Option<usize> {
        self.image.as_ref().map(|_| self.drawable_id)
    }

    /// When it is expected to show, for the test kit: the time of the update it was given for.
    #[cfg(all(target_os = "macos", feature = "test-support", debug_assertions))]
    pub(crate) fn expected(&self) -> Option<f64> {
        self.expected
    }

    /// The drawable, while the image is not presented.
    pub(crate) fn drawable(&self) -> Option<&ProtocolObject<dyn CAMetalDrawable>> {
        self.image.as_ref().map(|image| &*image.0)
    }

    /// The texture of the drawable.
    pub(crate) fn texture(&self) -> Option<Retained<ProtocolObject<dyn MTLTexture>>> {
        self.drawable().map(|drawable| drawable.texture())
    }

    /// Whether the surface of the image has a display link (P158): read before a time is aimed
    /// at, so that a time with a link is refused even when past.
    pub(crate) fn linked(&self) -> bool {
        self.shared.linked.load(Ordering::SeqCst)
    }

    /// A presentation aimed at a time already past, presented at once (P158): counted once the
    /// image is taken for its presentation.
    pub(crate) fn mark_past_time(&mut self) {
        self.past_time = true;
    }

    /// Marks the image as presented at a time (P158): refused if its surface has a link, or gets
    /// one meanwhile (`gpu.surface.target_time_with_link`); else no link is accepted until the
    /// image dies. Two operations in sequential consistency, and one more if refused.
    pub(crate) fn aim_at_a_time(&mut self) -> Result<(), BridgeError> {
        if self.timed {
            return Ok(());
        }
        self.shared.timed.fetch_add(1, Ordering::SeqCst);
        if self.shared.linked.load(Ordering::SeqCst) {
            self.shared.timed.fetch_sub(1, Ordering::SeqCst);
            return Err(BridgeError::TargetTimeWithLink);
        }
        self.timed = true;
        Ok(())
    }

    /// Lets the image go without presentation and without holding it: of a chain it no longer
    /// matches (P84).
    pub(crate) fn retire(mut self) {
        drop(self.image.take());
        self.shared.free_place(self.inscribed);
    }

    /// Takes the drawable out for its presentation, at its submission, aimed at `aimed` if at a
    /// time: once taken, nothing gives it back to its surface as an image to present (P153); once
    /// its batch is done, it goes back to be kept until its time (P149). Its time estimated, if
    /// any, goes back now, one push without a lock; a time already past is counted, one atomic
    /// addition (P158). One count of what its surface shares.
    pub(crate) fn take_presented(&mut self, aimed: Option<f64>) -> Option<PresentedImage> {
        let image = self.image.take()?;
        // Presented: no longer acquired nor held; its inscription stays until its place is taken
        // again, retired then after the last batch that may name it.
        self.shared.free_place(self.inscribed);
        if self.past_time {
            self.shared.past_times.fetch_add(1, Ordering::Relaxed);
        }
        if let Some((drawable_id, seconds)) = self.estimate.take() {
            self.shared.send_back(Returned::Estimated {
                drawable_id,
                seconds,
            });
        }
        Some(PresentedImage {
            image,
            drawable_id: self.drawable_id,
            expected: aimed.or(self.expected),
            shared: Arc::clone(&self.shared),
        })
    }
}

impl Drop for SurfaceImage {
    fn drop(&mut self) {
        if self.timed {
            // After the native call, or with its batch thrown away: a link may come again.
            self.shared.timed.fetch_sub(1, Ordering::SeqCst);
        }
        if let Some(image) = self.image.take() {
            // The surface gone, or its held images at their count: the image is let go.
            let sent = self.home.try_send(HeldImage {
                image,
                drawable_id: self.drawable_id,
                generation: self.generation,
                expected: self.expected,
                inscribed: self.inscribed,
            });
            if sent.is_err() {
                self.shared.free_place(self.inscribed);
            }
        }
    }
}

/// The bounds of P155 on a latency: 1 or 2 images.
fn link_latency(frames: u8) -> Result<u8, BridgeError> {
    if APPLE_LINK_LATENCY_FRAMES.contains(&frames) {
        Ok(frames)
    } else {
        Err(BridgeError::LinkOutOfBounds)
    }
}

/// The bounds of P155 on a range of rates, which no page writes (the cautious way, not
/// verified): every value finite and positive, the minimum at most the maximum, the preferred
/// rate inside. No preferred rate is given to the link as zero, the value of none (the initializer
/// of `CAFrameRateRange` takes it as optional; not verified).
fn link_range(range: &FrameRateRange) -> Result<CAFrameRateRange, BridgeError> {
    let fine = |rate: f32| rate.is_finite() && rate > 0.0;
    let inside = range
        .preferred_hz
        .is_none_or(|rate| fine(rate) && range.minimum_hz <= rate && rate <= range.maximum_hz);
    let bounded = fine(range.minimum_hz) && fine(range.maximum_hz);
    if bounded && range.minimum_hz <= range.maximum_hz && inside {
        Ok(CAFrameRateRange {
            minimum: range.minimum_hz,
            maximum: range.maximum_hz,
            preferred: range.preferred_hz.unwrap_or_default(),
        })
    } else {
        Err(BridgeError::LinkOutOfBounds)
    }
}

/// The settings of a display link, without the surface (F21; §3.20 demand 2, setting the link
/// without lending the surface; P185): the rank of the entry of its link in the table of the main
/// thread and the generation of the link, two integers, `Send` and `Sync` by its fields, no mark.
///
/// `display_link_control_is_send_and_sync`:
///
/// ```
/// fn shared<T: Send + Sync>() {}
/// shared::<t3dd_metal_bridge::DisplayLinkControl>();
/// ```
///
/// `display_link_control_needs_the_main_thread`: a setting takes the marker of the main thread,
///
/// ```
/// fn paused(
///     control: t3dd_metal_bridge::DisplayLinkControl,
///     main: t3dd_metal_bridge::MainThreadMarker,
/// ) {
///     let _ = control.set_paused(true, main);
/// }
/// ```
///
/// which cannot go to another thread with the control, so this does not compile (the control is
/// `Send`; the marker is not):
///
/// ```compile_fail
/// fn paused_elsewhere(
///     control: t3dd_metal_bridge::DisplayLinkControl,
///     main: t3dd_metal_bridge::MainThreadMarker,
/// ) {
///     std::thread::spawn(move || {
///         let _ = control.set_paused(true, main);
///     });
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayLinkControl {
    rank: u32,
    generation: u64,
}

impl DisplayLinkControl {
    /// Pauses the link, or lets it run again, on the main thread. Refused once its link is
    /// ended, with no message (`gpu.surface.link_ended`).
    ///
    /// Cost: the sweep (one atomic read per surface of a window), one borrow of the table, one
    /// comparison of generation, one message to the link. No allocation.
    pub fn set_paused(&self, paused: bool, main: MainThreadMarker) -> Result<(), BridgeError> {
        sweep(main);
        with_table(main, |table| {
            table.link(self).map(|link| link.native.setPaused(paused))
        })
    }

    /// Sets the images in flight of the link, 1 or 2 (P155, `gpu.surface.link_out_of_bounds`),
    /// on the main thread, as [`Self::set_paused`].
    pub fn set_latency(&self, frames: u8, main: MainThreadMarker) -> Result<(), BridgeError> {
        sweep(main);
        with_table(main, |table| {
            let link = table.link(self)?;
            let latency = link_latency(frames)?;
            // `Relaxed`: a number alone, read by the next update of the link.
            link.target
                .ivars()
                .latency
                .store(latency, Ordering::Relaxed);
            Ok(())
        })
    }

    /// Sets the range of rates of the link (P155, `gpu.surface.link_out_of_bounds`), on the main
    /// thread, as [`Self::set_paused`].
    pub fn set_rate_range(
        &self,
        range: FrameRateRange,
        main: MainThreadMarker,
    ) -> Result<(), BridgeError> {
        sweep(main);
        with_table(main, |table| {
            let link = table.link(self)?;
            let range = link_range(&range)?;
            link.native.setPreferredFrameRateRange(range);
            Ok(())
        })
    }

    /// Makes the link anew on the display its view is on now, on the main thread: the same target,
    /// rates and pause, posed as the one before, which is ended after. For a link the system no longer
    /// calls: a display that slept, or was plugged again, may leave it on what the display was. This
    /// control stays the link's. Refused once its link is ended (`gpu.surface.link_ended`). Off the
    /// image: it allocates.
    pub fn renew(&self, main: MainThreadMarker) -> Result<(), BridgeError> {
        sweep(main);
        crate::autorelease::per_call(|| {
            let (host, target, range, paused) = with_table(main, |table| {
                let held = table.held(self)?;
                let link = held.link.as_ref().ok_or(BridgeError::LinkEnded)?;
                let (range, paused) = (
                    link.native.preferredFrameRateRange(),
                    link.native.isPaused(),
                );
                Ok((held.host.clone(), link.target.clone(), range, paused))
            })?;
            let made = Link::posed(&host, target, range, paused, main);
            // The view was sent a message since: the link may have been ended by what it called.
            let (ended, renewed) = with_table(main, |table| match table.link(self) {
                Ok(place) => (core::mem::replace(place, made), Ok(())),
                Err(error) => (made, Err(error)),
            });
            ended.end();
            renewed
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::times::PresentedKind;

    /// `the_times_of_an_update_count_its_latency` (request 182): the image of an update is due at the next
    /// refresh, a period later at a latency of two, and shows a period after; a clock that goes back
    /// gives no time before the next refresh. Fault to see failing: the latency not counted.
    #[test]
    fn the_times_of_an_update_count_its_latency() {
        for (refreshed, next, latency, due, shown) in [
            (1.0, 1.5, 1, 1.5, 2.0),
            (1.0, 1.5, 2, 2.0, 2.5),
            (2.0, 1.5, 2, 1.5, 1.5),
        ] {
            let times = update_times(refreshed, next, latency);
            assert_eq!((times.render_deadline, times.target_display), (due, shown));
        }
    }

    /// A way back full (P149): the oldest on it is let go and counted, and its entry is entered
    /// `Estimated` at the next reading, before what stays on the way back; a reading with nothing
    /// lost enters nothing.
    #[test]
    fn a_full_way_back_enters_its_oldest_estimated() {
        let shared = SurfaceShared::new(1, true);
        let mut times = TimeKeeper::<LayerImage>::new(1, 4);
        let mut seen = 0;
        shared.send_back(Returned::Estimated {
            drawable_id: 1,
            seconds: 1.0,
        });
        shared.take_spilled(&mut seen, &mut times);
        assert!(times.untaken().is_empty(), "nothing lost");
        shared.send_back(Returned::Estimated {
            drawable_id: 2,
            seconds: 2.0,
        });
        assert_eq!(shared.lost_returns.load(Ordering::Relaxed), 1);
        shared.take_spilled(&mut seen, &mut times);
        let entries = times.untaken();
        assert_eq!(
            crate::times::ids_times_and_kinds(&entries),
            [(1, 1.0, PresentedKind::Estimated)],
            "the oldest entered, estimated"
        );
        assert!(
            matches!(
                shared.returned.pop(),
                Some(Returned::Estimated { drawable_id: 2, .. })
            ),
            "the newest stays on the way back"
        );
    }

    /// `window_handle_of_another_kind_is_refused` (§12), its part under UIKit (§3.20, P170): an
    /// object that is no view is refused by its class, before any message to it, and the layer is
    /// added to nothing. The part of a handle of another kind needs the marker of the main thread
    /// and a borrowed handle, which the test binary of the surface makes under macOS for the same
    /// arm of `attach`. Compiled for iOS; not run where no device of those systems is at hand.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn window_handle_of_another_kind_is_refused() {
        let object = NSObject::new();
        let layer = CAMetalLayer::new();
        assert!(matches!(
            attach_uikit(&object, &layer),
            Err(BridgeError::WindowKindUnsupported)
        ));
        assert!(
            layer.superlayer().is_none(),
            "the layer is added to nothing"
        );
    }

    /// `expired_acquisition_is_counted` (§12): an acquisition whose `nextDrawable`
    /// gave no image is counted, with its wait; one that gave an image sets the wait only; a wait
    /// below zero or not a number is none. The expiry itself, a bound of the layer, is kept by the
    /// page, `examples/p2-fenetre` and `bench/pacing`.
    #[test]
    fn expired_acquisition_is_counted() {
        let mut counts = AcquireCounts::default();
        counts.note(true, 0.002);
        assert_eq!((counts.expired, counts.last_wait_ns), (0, 2_000_000));
        counts.note(false, 1.0);
        assert_eq!((counts.expired, counts.last_wait_ns), (1, 1_000_000_000));
        counts.note(false, f64::NAN);
        assert_eq!((counts.expired, counts.last_wait_ns), (2, 0));
        counts.note(true, -1.0);
        assert_eq!((counts.expired, counts.last_wait_ns), (2, 0));
    }

    /// `a_new_inscription_takes_a_free_place_else_the_oldest_unheld`: a free place first, whatever
    /// the marks of the others; every place taken, the least recently acquired of those no image
    /// holds; every place held, none (`gpu.out_of_bounds` at the inscription). Fault seen failing:
    /// the oldest place taken even when held, the second case gives the held place 0.
    #[test]
    fn a_new_inscription_takes_a_free_place_else_the_oldest_unheld() {
        let free = [(Some(1), false), (None, false), (Some(2), false)];
        assert_eq!(place_for_inscription(free.into_iter()), Some(1));
        let taken = [(Some(1), true), (Some(5), false), (Some(3), false)];
        assert_eq!(place_for_inscription(taken.into_iter()), Some(2));
        let held = [(Some(1), true), (Some(2), true), (Some(3), true)];
        assert_eq!(place_for_inscription(held.into_iter()), None);
    }

    /// `an_image_frees_its_place_only_with_its_own_mark`: an image presented or let go frees the
    /// place it holds; one whose mark moved on (a newer image took the place since, or the chain
    /// was recreated) frees nothing; a place past the places frees nothing, and an image on the
    /// path `copy` or refused holds no place. Fault seen failing: the place freed by a plain store,
    /// the first case frees the newer image's place.
    #[test]
    fn an_image_frees_its_place_only_with_its_own_mark() {
        let shared = SurfaceShared::new(2, true);
        shared.held_places[1].store(7, Ordering::Relaxed);
        shared.free_mark(1, 6);
        assert_eq!(shared.held_places[1].load(Ordering::Relaxed), 7);
        shared.free_mark(1, 7);
        assert_eq!(shared.held_places[1].load(Ordering::Relaxed), 0);
        shared.held_places[0].store(3, Ordering::Relaxed);
        shared.free_mark(2, 3);
        shared.free_place(Inscribed::Nowhere);
        shared.free_place(Inscribed::Refused(BridgeError::TableFull));
        assert_eq!(shared.held_places[0].load(Ordering::Relaxed), 3);
    }

    /// `a_held_return_does_not_close_a_turn`: after a number lowered to two, the images coming back
    /// by the way of the held images do not count in the turn; the turn is whole at the second
    /// texture Core Animation gives. Fault seen failing: every acquisition counted, the turn closed
    /// by two returns.
    #[test]
    fn a_held_return_does_not_close_a_turn() {
        let mut trim = Trim::after(10, 2);
        assert!(!trim.acquired(false));
        assert!(!trim.acquired(false));
        assert!(!trim.acquired(true));
        assert!(!trim.acquired(false));
        assert!(trim.acquired(true));
    }

    /// `a_place_given_again_in_the_first_turn_is_retired_later`: three places inscribed, the number
    /// lowered to two at the mark 10. Core Animation gives the three textures again during the
    /// first turn (one of them by a place an image came back to): nothing is retired, and since
    /// three places stay inscribed, the next turn is armed from the end of the first; in that turn
    /// it gives only two of them, and the third is retired, the turns then disarmed. Fault seen
    /// failing: one turn only, the third place is kept for ever.
    #[test]
    fn a_place_given_again_in_the_first_turn_is_retired_later() {
        let first = [(Some(11), false), (Some(12), false), (Some(13), false)];
        let (retired, next) = end_of_turn(Trim::after(10, 2), first.into_iter(), 13);
        assert_eq!(retired, 0);
        assert_eq!(next, Some(Trim::after(13, 2)));
        let second = [(Some(14), false), (Some(15), false), (Some(13), false)];
        let (retired, next) = end_of_turn(Trim::after(13, 2), second.into_iter(), 15);
        assert_eq!(retired, 0b100);
        assert_eq!(next, None);
    }

    /// `a_held_place_waits_for_the_turn_after_its_image`: a place not taken again during the turn
    /// but held by an image is not retired, and the next turn is armed for it; free places are
    /// passed. Fault seen failing: the hold not read, the held place retired.
    #[test]
    fn a_held_place_waits_for_the_turn_after_its_image() {
        let places = [
            (Some(5), true),
            (None, false),
            (Some(11), false),
            (Some(12), false),
        ];
        let (retired, next) = end_of_turn(Trim::after(10, 2), places.into_iter(), 12);
        assert_eq!(retired, 0);
        assert_eq!(next, Some(Trim::after(12, 2)));
    }
}
