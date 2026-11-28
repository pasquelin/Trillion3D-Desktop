//! The surface of a window: the presentation layer of Metal and its image to present
//! (`docs/design/gpu.md` §3.20, demands 1 and 5; F21 of the audit: P83, P84, P86, P87, P111,
//! P112, P150, P154, P158, P169, P170, P177, P181).
//!
//! **What the main thread holds.** A view of AppKit or of UIKit is an object of the main thread.
//! It lives in **the table of the main thread** of this crate (a `thread_local!`, touched only
//! once `MainThreadMarker` exists, so only the main thread's is ever read): one entry per surface
//! of a window holds its child view (AppKit) or the layer it added under the view's (UIKit). The
//! surface holds only the rank of its entry, a flag "finished" it shares with the entry, and the
//! layer. No borrow of the table nests in another, and no message that may call back into this
//! crate is sent while it is borrowed.
//!
//! **The layer** (`CAMetalLayer`) is declared `Sendable` by Apple: the surface keeps it, and
//! takes its images (`nextDrawable`) on the thread that holds the surface, which may move (the
//! mark P177). Its attachment and its size are set on the main thread, with the marker of
//! `objc2` (P154): those functions take a [`MainThreadMarker`], which exists only on the main
//! thread, and [`main_thread`] refuses by its name elsewhere (`gpu.not_main_thread`).
//!
//! **The end.** A surface is destroyed on the main thread: its child view leaves its parent (or
//! its layer its parent layer), and its entry is given back. A surface dropped elsewhere (a fault
//! of the caller) can send no message: it raises its flag, and the next call of the boundary on
//! the main thread ([`create_surface`], `resize_layer`) ends the entries whose flag is up. Until
//! then the last image stays visible in the view (that a layer keeps its last content is not
//! verified).

use core::cell::RefCell;
use core::ffi::{CStr, c_void};
use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2_foundation::{NSRect, NSSize};
use objc2_metal::{MTL4CommandQueue, MTLDrawable, MTLTexture};
use objc2_quartz_core::{CAEDRMetadata, CAMetalDrawable, CAMetalLayer};
use raw_window_handle::{RawWindowHandle, WindowHandle};

pub use objc2::MainThreadMarker;

use crate::BridgeError;
use crate::device::{BridgeDevice, DeviceId};
use crate::memory::TextureFormat;
use crate::queue::{NativeQueue, QueueObject};

/// Fixed (standard): the formats of this crate a presentation layer takes, among those the fiche
/// `pixelFormat` of `CAMetalLayer` lists (8-bit BGRA, normalized, and 16-bit float RGBA). Which
/// values the layer admits is not verified (P111, lot `metal-L1`): any other is refused.
const LAYER_FORMATS: [TextureFormat; 2] = [TextureFormat::Bgra8Unorm, TextureFormat::Rgba16Float];

/// Fixed (standard): `NSViewWidthSizable | NSViewHeightSizable` of `NSAutoresizingMaskOptions`
/// (AppKit, `NSView.h`: 2 and 16): AppKit resizes the child view with the view it was given
/// (§3.20, step 3).
#[cfg(target_os = "macos")]
const RESIZE_WITH_PARENT: usize = 2 | 16;

/// Fixed (standard): `NSWindowBelow` of `NSWindowOrderingMode` (AppKit, `NSGraphics.h`: -1): with
/// no other view, the child view goes below every subview already there (§3.20, step 4).
#[cfg(target_os = "macos")]
const BELOW_EVERY_SUBVIEW: isize = -1;

/// The class of the views of the system: `NSView` (AppKit), `UIView` (UIKit).
#[cfg(target_os = "macos")]
const VIEW_CLASS: &CStr = c"NSView";
/// The class of the views of the system: `NSView` (AppKit), `UIView` (UIKit).
#[cfg(not(target_os = "macos"))]
const VIEW_CLASS: &CStr = c"UIView";

/// The marker of the main thread, or a refusal by its name off it (`gpu.not_main_thread`, P154):
/// `objc2` gives it only on the main thread. The calls of the presentation layer take it.
///
/// `apple_layer_calls_need_the_main_thread` (with the test binary of the surface, which shows
/// the refusal on a thread of its own): a call of the layer without the marker does not compile.
///
/// ```compile_fail
/// fn resized(surface: &mut t3dd_metal_bridge::BridgeSurface, extent: t3dd_metal_bridge::LayerExtent) {
///     let _ = surface.resize_layer(extent);
/// }
/// ```
pub fn main_thread() -> Result<MainThreadMarker, BridgeError> {
    MainThreadMarker::new().ok_or(BridgeError::NotMainThread)
}

/// How the image of the engine enters the image of the layer (`gpu.surface.final_copy`, §3.20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalCopy {
    /// A render pass whose target is the layer's image: the layer stays a render target only
    /// (`framebufferOnly`, its fastest setting). Its pass needs a shader, which comes with
    /// `metal-pont-L2`: [`crate::NativeBatch::present`] refuses it until then (`gpu.path_blocked`).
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
}

/// The size of the images of a layer, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerExtent {
    /// Its width.
    pub width: u32,
    /// Its height.
    pub height: u32,
}

/// The counts of a surface (§3.20, "les comptes").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SurfaceCounters {
    /// Acquisitions that found no image.
    pub missed: u64,
}

/// The metadata of extended range given to a layer (F21 `set_hdr_metadata`, P112; the
/// constructors of `CAEDRMetadata`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HdrMetadata {
    /// HDR10, from the luminances of the display the content was made on, in nits, and the
    /// scale of the optical output (the nits of the value 1.0).
    Hdr10 {
        /// The lowest luminance.
        min_nits: f32,
        /// The highest luminance.
        max_nits: f32,
        /// The nits of the value 1.0.
        optical_output_scale: f32,
    },
    /// Hybrid log-gamma, with the environment of viewing of the system.
    Hlg,
}

/// The layer of a surface, moved between the threads of the surface (P177).
#[derive(Debug)]
struct SurfaceLayer(Retained<CAMetalLayer>);

// SAFETY: P177 — Apple declares `CAMetalLayer` `Sendable`, and not `@MainActor` (read on
// 2026-11-27): the layer may move between threads; `objc2-quartz-core` 0.3.2 marks it neither
// `Send` nor `Sync`. Its attachment and its size are set with the marker of the main thread
// (P154); `nextDrawable` and its format are called by the one thread that holds the surface,
// which is not `Sync`. Nothing shares it by reference: no `Sync`.
unsafe impl Send for SurfaceLayer {}

/// An image of a layer, to present (P177).
#[derive(Debug)]
pub(crate) struct LayerImage(pub(crate) Retained<ProtocolObject<dyn CAMetalDrawable>>);

// SAFETY: P177 — not verified: Apple writes no rule for a drawable used on another thread than
// the one that took it (its fiche says nothing of threads). One owner at a time: taken by the
// `acquire`, it moves through the surface image and the batch that presents it, each a move; nothing shares it by reference, so
// no `Sync`.
unsafe impl Send for LayerImage {}

/// What a surface shares with its entry of the table.
#[derive(Debug, Default)]
struct SurfaceShared {
    /// Raised by the death of the surface (`Release`): the next call of the boundary on the main
    /// thread ends the entry (`Acquire`).
    finished: AtomicBool,
}

/// What a view of the system holds of a surface.
enum Host {
    /// AppKit: the child view the boundary made, which hosts the layer.
    #[cfg(target_os = "macos")]
    ChildView(Retained<AnyObject>),
    /// UIKit: the layer added under the layer of the view.
    #[cfg(not(target_os = "macos"))]
    Sublayer(Retained<CAMetalLayer>),
}

impl Host {
    /// Takes the host out of the view: the child view leaves its parent, which lets it go
    /// (AppKit); the layer leaves its parent layer (UIKit).
    fn remove(self) {
        match self {
            #[cfg(target_os = "macos")]
            Self::ChildView(view) => {
                // SAFETY: P170 — `view` is the `NSView` this crate made, on the main thread (the
                // caller holds the marker); `removeFromSuperview` takes nothing.
                let () = unsafe { msg_send![&*view, removeFromSuperview] };
            }
            #[cfg(not(target_os = "macos"))]
            Self::Sublayer(layer) => layer.removeFromSuperlayer(),
        }
    }

    /// Sets the frame of the host to the bounds of its parent, and gives the scale of the layer
    /// for `width` pixels across (UIKit), on the main thread.
    fn fit(&self, width: u32) {
        match self {
            #[cfg(target_os = "macos")]
            Self::ChildView(view) => {
                let _ = width;
                // SAFETY: P170 — `view` is the `NSView` this crate made, on the main thread;
                // `superview` takes nothing and gives a view or nil.
                let parent: Option<Retained<AnyObject>> = unsafe { msg_send![&**view, superview] };
                if let Some(parent) = parent {
                    // SAFETY: P170 — `parent` is the view the child was added to, an `NSView`
                    // (its class checked at the creation), on the main thread.
                    let bounds: NSRect = unsafe { msg_send![&*parent, bounds] };
                    // SAFETY: P170 — `view` is an `NSView`, on the main thread; `setFrame:` takes
                    // a rectangle.
                    let () = unsafe { msg_send![&**view, setFrame: bounds] };
                }
            }
            #[cfg(not(target_os = "macos"))]
            Self::Sublayer(layer) => {
                if let Some(parent) = layer.superlayer() {
                    let bounds = parent.bounds();
                    layer.setFrame(bounds);
                    if bounds.size.width > 0.0 {
                        layer.setContentsScale(f64::from(width) / bounds.size.width);
                    }
                }
            }
        }
    }
}

/// An entry of the table of the main thread.
struct Entry {
    held: Option<Held>,
}

/// What a live entry holds.
struct Held {
    host: Host,
    shared: Arc<SurfaceShared>,
}

impl Held {
    /// Ends what the entry held, on the main thread, out of every borrow of the table.
    fn end(self) {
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
    fn insert(&mut self, held: Held) -> Result<u32, BridgeError> {
        if let Some(rank) = self.free.pop()
            && let Some(entry) = self.entries.get_mut(rank as usize)
        {
            entry.held = Some(held);
            return Ok(rank);
        }
        let rank = u32::try_from(self.entries.len()).map_err(|_| BridgeError::TableFull)?;
        self.free.reserve(self.entries.len() + 1);
        self.entries.push(Entry { held: Some(held) });
        Ok(rank)
    }

    /// Takes what the entry `rank` holds: the entry is free.
    fn take(&mut self, rank: u32) -> Option<Held> {
        let entry = self.entries.get_mut(rank as usize)?;
        let held = entry.held.take()?;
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

/// Ends every entry whose surface died off the main thread (§3.20 demand 2, "la fin du
/// contrôle"), each out of the borrow of the table. One atomic read per live entry when none.
fn sweep(main: MainThreadMarker) {
    while let Some(held) = with_table(main, MainTable::take_finished) {
        held.end();
    }
}

/// Whether `object` is of the class named `name`, or of a class under it: no message.
fn is_of_class(object: &AnyObject, name: &CStr) -> bool {
    let Some(class) = AnyClass::get(name) else {
        return false;
    };
    let mut current = Some(object.class());
    while let Some(checked) = current {
        if checked == class {
            return true;
        }
        current = checked.superclass();
    }
    false
}

/// The view a handle names, for the length of the borrow of the handle.
fn view_of<'h>(pointer: NonNull<c_void>, _handle: &'h WindowHandle<'_>) -> &'h AnyObject {
    // SAFETY: P169 — the pointer comes from a `WindowHandle<'_>`, whose pointers
    // `raw-window-handle` 0.6.2 guarantees "valid, and not dangling, for the lifetime of the
    // handle" (its construction from a raw value is `unsafe`); the reference borrows the handle,
    // so it cannot outlive it. It names an object of Objective-C, a view of the kind of its
    // handle, whose class is checked before any message (P170).
    unsafe { pointer.cast::<AnyObject>().as_ref() }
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
        RawWindowHandle::AppKit(handle) => attach_appkit(view_of(handle.ns_view, window), layer),
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(handle) => attach_uikit(view_of(handle.ui_view, window), layer),
        _ => Err(BridgeError::WindowKindUnsupported),
    }
}

/// AppKit (§3.20, steps 1 to 4): a child view of the boundary, at the bounds of the view, hosts
/// the layer (`layer` first, then `wantsLayer`, on a new view whose `wantsLayer` is false),
/// resizes with its parent, and goes below every subview already there. The view received is
/// never changed but for the new subview.
#[cfg(target_os = "macos")]
fn attach_appkit(view: &AnyObject, layer: &CAMetalLayer) -> Result<Host, BridgeError> {
    if !is_of_class(view, VIEW_CLASS) {
        return Err(BridgeError::WindowKindUnsupported);
    }
    let class = AnyClass::get(VIEW_CLASS).ok_or(BridgeError::WindowKindUnsupported)?;
    // SAFETY: P170 — `view` is an `NSView` (its class just checked), on the main thread (the
    // caller holds the marker, P154); `bounds` takes nothing and gives a rectangle.
    let bounds: NSRect = unsafe { msg_send![view, bounds] };
    // SAFETY: P170 — `alloc` of the class `NSView`, on the main thread; it gives an object to be
    // initialized once, just below.
    let child: Allocated<AnyObject> = unsafe { msg_send![class, alloc] };
    // SAFETY: P170 — `initWithFrame:`, the initializer of `NSView`, once, on the object just
    // allocated, with a rectangle; nil is refused.
    let child: Option<Retained<AnyObject>> = unsafe { msg_send![child, initWithFrame: bounds] };
    let child = child.ok_or(BridgeError::NativeRefused)?;
    // SAFETY: P170 — on the new `NSView`, whose `wantsLayer` is false by default, `setLayer:`
    // first, with the layer of Metal ("the order is crucial", fiche `NSView.wantsLayer`).
    let () = unsafe { msg_send![&*child, setLayer: layer] };
    // SAFETY: P170 — then `setWantsLayer:` true, on the same view: it hosts the layer.
    let () = unsafe { msg_send![&*child, setWantsLayer: true] };
    // SAFETY: P170 — `setAutoresizingMask:` with width and height sizable, an
    // `NSAutoresizingMaskOptions`.
    let () = unsafe { msg_send![&*child, setAutoresizingMask: RESIZE_WITH_PARENT] };
    // SAFETY: P170 — `addSubview:positioned:relativeTo:` on the `NSView` received, "below" and no
    // other view: below every subview already there (fiche read); the parent becomes the child's
    // next responder.
    let () = unsafe {
        msg_send![view, addSubview: &*child, positioned: BELOW_EVERY_SUBVIEW, relativeTo: None::<&AnyObject>]
    };
    Ok(Host::ChildView(child))
}

/// UIKit (§3.20): the layer of the view is read-only and never nil; the layer of Metal is added
/// under it by `addSublayer:`, at its bounds, its delegate untouched.
#[cfg(not(target_os = "macos"))]
fn attach_uikit(view: &AnyObject, layer: &CAMetalLayer) -> Result<Host, BridgeError> {
    if !is_of_class(view, VIEW_CLASS) {
        return Err(BridgeError::WindowKindUnsupported);
    }
    // SAFETY: P170 — `view` is a `UIView` (its class just checked), on the main thread (the
    // caller holds the marker, P154); `layer` takes nothing and gives its layer, never nil.
    let parent: Retained<objc2_quartz_core::CALayer> = unsafe { msg_send![view, layer] };
    layer.setFrame(parent.bounds());
    parent.addSublayer(layer);
    Ok(Host::Sublayer(Retained::from(layer)))
}

/// A surface of a window (F21): the layer of Metal attached to a view, and its images.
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
    /// The generation of its chain: moved on by `recreate` and `configure`.
    generation: u64,
    desc: LayerDesc,
    extent: LayerExtent,
    largest_side: u32,
    /// Where an image acquired and not presented comes back to, held (P150), with its generation.
    home: SyncSender<HeldImage>,
    held: Receiver<HeldImage>,
    /// The Metal 4 queues the residency set of the layer's images is set on (P180).
    queues: Box<[Retained<ProtocolObject<dyn MTL4CommandQueue>>]>,
    missed: u64,
}

/// An image held by its surface: acquired, not presented.
#[derive(Debug)]
pub(crate) struct HeldImage {
    image: LayerImage,
    generation: u64,
}

/// The next identity of a surface, unique in the process: one atomic, `Relaxed`.
static NEXT_SURFACE: AtomicU64 = AtomicU64::new(0);

/// Creates the surface of the view of `window`, on the main thread (F21 `create_surface`; P154,
/// P169, P170): a handle of another kind than AppKit (macOS) or UIKit (iOS, iPadOS), or a view of
/// another class, is refused by its name before any message (`gpu.surface.window_kind_unsupported`).
/// The layer is made for `device`, at `extent`, with `desc` (P84, P111); its child view (AppKit) or
/// the layer itself (UIKit) goes in the table of the main thread. Off the image: it allocates.
pub fn create_surface(
    device: &BridgeDevice,
    window: &WindowHandle<'_>,
    desc: &LayerDesc,
    extent: LayerExtent,
    main: MainThreadMarker,
) -> Result<BridgeSurface, BridgeError> {
    crate::autorelease::per_call(|| {
        sweep(main);
        let largest_side = device.largest_texture_side();
        check_desc(desc)?;
        check_extent(extent, largest_side)?;
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(device.native()));
        apply_desc(&layer, desc);
        layer.setDrawableSize(size_of(extent));
        let host = attach(window, &layer, main)?;
        host.fit(extent.width);
        let shared = Arc::new(SurfaceShared::default());
        let placed = with_table(main, |table| {
            table.insert(Held {
                host,
                shared: Arc::clone(&shared),
            })
        });
        let entry = match placed {
            Ok(entry) => entry,
            Err(refused) => return Err(refused),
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
        let (home, held) = sync_channel(layer.maximumDrawableCount());
        Ok(BridgeSurface {
            id: NEXT_SURFACE.fetch_add(1, Ordering::Relaxed),
            device: device.id(),
            layer: SurfaceLayer(layer),
            entry,
            shared,
            generation: 0,
            desc: *desc,
            extent,
            largest_side,
            home,
            held,
            queues,
            missed: 0,
        })
    })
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

/// A description a layer takes: a format of [`LAYER_FORMATS`] (P111).
fn check_desc(desc: &LayerDesc) -> Result<(), BridgeError> {
    if LAYER_FORMATS.contains(&desc.format) {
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

/// Sets the layer to `desc`: its format, `framebufferOnly` by the path (P84), its range.
fn apply_desc(layer: &CAMetalLayer, desc: &LayerDesc) {
    layer.setPixelFormat(desc.format.native());
    layer.setFramebufferOnly(desc.final_copy == FinalCopy::Compose);
    layer.setWantsExtendedDynamicRangeContent(desc.extended_range);
}

/// The size of the images of a layer, in the type of the layer.
fn size_of(extent: LayerExtent) -> NSSize {
    NSSize::new(f64::from(extent.width), f64::from(extent.height))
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

    /// Its counts: acquisitions that found no image.
    pub fn counters(&self) -> SurfaceCounters {
        SurfaceCounters {
            missed: self.missed,
        }
    }

    /// Sets the layer to `desc` (F21 `configure`; P84, P111), from the thread that holds the
    /// surface: the images taken before belong to the chain before, and are refused at their
    /// presentation (the generation moves on). The color space is not set by this lot: it needs
    /// `CGColorSpace`, of a crate the design does not take.
    pub fn configure(&mut self, desc: &LayerDesc) -> Result<(), BridgeError> {
        check_desc(desc)?;
        apply_desc(&self.layer.0, desc);
        self.desc = *desc;
        self.next_generation();
        Ok(())
    }

    /// Takes the size the layer has now, after `resize_layer` on the main thread (F21
    /// `recreate`; P89): the generation moves on, the images held of the chain before are let go,
    /// and those still out are refused at their presentation. Never waits.
    pub fn recreate(&mut self) {
        let size = self.layer.0.drawableSize();
        // The size was set by `resize_layer`, checked against the largest side, in whole pixels.
        self.extent = LayerExtent {
            width: size.width as u32,
            height: size.height as u32,
        };
        self.next_generation();
    }

    fn next_generation(&mut self) {
        self.generation += 1;
        while self.held.try_recv().is_ok() {}
    }

    /// Sets the size of the layer's images to `extent`, and the frame of its child view (AppKit)
    /// or its own frame and scale (UIKit) to the bounds of the view, on the main thread (F21
    /// `resize_layer`; P154). Then `recreate`, on the thread of the surface.
    pub fn resize_layer(
        &mut self,
        extent: LayerExtent,
        main: MainThreadMarker,
    ) -> Result<(), BridgeError> {
        sweep(main);
        check_extent(extent, self.largest_side)?;
        self.layer.0.setDrawableSize(size_of(extent));
        let rank = self.entry;
        with_table(main, |table| {
            if let Some(held) = table
                .entries
                .get(rank as usize)
                .and_then(|entry| entry.held.as_ref())
            {
                held.host.fit(extent.width);
            }
        });
        Ok(())
    }

    /// Takes an image to present (F21 `acquire`; P86, P150, P181): an image held by the surface
    /// first (acquired and not presented, of this chain); else `nextDrawable` of the layer, which
    /// waits at most a second when every image is taken, then gives none (fiche read, P177): no
    /// other bound can be given to it. `None` is counted. In a pool of its own.
    ///
    /// Cost: one receive on the channel of the held images, then one message. No allocation.
    pub fn acquire(&mut self) -> Option<SurfaceImage> {
        crate::autorelease::per_call(|| {
            while let Ok(held) = self.held.try_recv() {
                if held.generation == self.generation {
                    return Some(self.image(held.image));
                }
            }
            match self.layer.0.nextDrawable() {
                Some(drawable) => Some(self.image(LayerImage(drawable))),
                None => {
                    self.missed += 1;
                    None
                }
            }
        })
    }

    /// Gives the layer `metadata` (F21 `set_hdr_metadata`, P112): only on a layer set to show
    /// content of extended range (`gpu.usage_mismatch` otherwise), where the system has the
    /// metadata (`gpu.path_blocked` otherwise). Off the image: the metadata is made here.
    pub fn set_hdr_metadata(&mut self, metadata: &HdrMetadata) -> Result<(), BridgeError> {
        crate::autorelease::per_call(|| {
            if !self.desc.extended_range {
                return Err(BridgeError::UsageMismatch);
            }
            if !CAEDRMetadata::isAvailable() {
                return Err(BridgeError::PathBlocked);
            }
            let made = match *metadata {
                HdrMetadata::Hdr10 {
                    min_nits,
                    max_nits,
                    optical_output_scale,
                } => {
                    let fine = |value: f32| value.is_finite() && value >= 0.0;
                    if !(fine(min_nits) && fine(max_nits) && fine(optical_output_scale))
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
            self.layer.0.setEDRMetadata(Some(&made));
            Ok(())
        })
    }

    fn image(&self, image: LayerImage) -> SurfaceImage {
        SurfaceImage {
            surface: self.id,
            generation: self.generation,
            image: Some(image),
            home: self.home.clone(),
        }
    }

    /// Whether `image` is of this surface and of its chain now (P87).
    pub(crate) fn owns(&self, image: &SurfaceImage) -> bool {
        image.surface == self.id && image.generation == self.generation
    }
}

impl Drop for BridgeSurface {
    /// Destroys the surface. On the main thread: its child view or its layer taken out of the
    /// view, its entry given back. Elsewhere (a fault of the caller): the flag "finished"
    /// raised, and nothing else; the next call of the boundary on the main thread ends the entry.
    /// The residency set of its images leaves the queues it was set on.
    fn drop(&mut self) {
        // `Release`: what the surface did happens before what the sweep does next.
        self.shared.finished.store(true, Ordering::Release);
        if !self.queues.is_empty() {
            let images = self.layer.0.residencySet();
            for queue in &self.queues {
                queue.removeResidencySet(&images);
            }
        }
        if let Some(main) = MainThreadMarker::new()
            && let Some(held) = with_table(main, |table| table.take(self.entry))
        {
            held.end();
        }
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
    home: SyncSender<HeldImage>,
}

impl SurfaceImage {
    /// The identity of its drawable in its layer (`drawableID`, one message), while it is not
    /// presented.
    pub fn drawable_id(&self) -> Option<usize> {
        self.drawable().map(|drawable| drawable.drawableID())
    }

    /// The drawable, while the image is not presented.
    pub(crate) fn drawable(&self) -> Option<&ProtocolObject<dyn CAMetalDrawable>> {
        self.image.as_ref().map(|image| &*image.0)
    }

    /// The texture of the drawable.
    pub(crate) fn texture(&self) -> Option<Retained<ProtocolObject<dyn MTLTexture>>> {
        self.drawable().map(|drawable| drawable.texture())
    }

    /// Takes the drawable out for its presentation: once taken, nothing gives it back to the
    /// surface (P153).
    pub(crate) fn take_presented(&mut self) -> Option<LayerImage> {
        self.image.take()
    }
}

impl Drop for SurfaceImage {
    fn drop(&mut self) {
        if let Some(image) = self.image.take() {
            // The surface gone, or its held images at their count: the image is let go.
            let _ = self.home.try_send(HeldImage {
                image,
                generation: self.generation,
            });
        }
    }
}
