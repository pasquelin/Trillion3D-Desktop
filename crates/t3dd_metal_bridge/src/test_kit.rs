//! What the tests of the crates over this one play or hold of AppKit: the choice of a person in the list
//! of a method of input, and a window its close releases; and the texture of an image of a layer, to
//! read it back. Under both barriers of the test aids, never in a shipped build.

use core::mem::ManuallyDrop;
use std::sync::Arc;

use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2::{MainThreadMarker, MainThreadOnly, msg_send};
use objc2_app_kit::{NSBackingStoreType, NSView, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSNotFound, NSRange, NSRect, NSString};
use raw_window_handle::WindowHandle;

use crate::memory::NativeObject;
use crate::system_sheet::view_of_window;
use crate::{BridgeDevice, BridgeError, NativeSlot, SurfaceImage, TextureFormat, TextureUsage};

/// The view of `window`, on which a test plays the events of a person.
///
/// # Errors
///
/// `gpu.surface.window_kind_unsupported`: a handle of another kind than AppKit.
pub fn view_for_tests<'h>(window: &'h WindowHandle<'_>) -> Result<&'h NSView, BridgeError> {
    view_of_window(window)
}

/// Composes `composed` in `view`, then has `chosen` inserted outside any key, as AppKit does once a
/// person clicked it in the list of the method of input. Nothing when the view takes no text.
pub fn choose_in_a_composition(view: &NSView, composed: &str, chosen: &str) {
    let takes = objc2::sel!(insertText:replacementRange:);
    let marks = objc2::sel!(setMarkedText:selectedRange:replacementRange:);
    if !objc2::runtime::NSObjectProtocol::respondsToSelector(view, takes)
        || !objc2::runtime::NSObjectProtocol::respondsToSelector(view, marks)
    {
        return;
    }
    let (composed, chosen) = (NSString::from_str(composed), NSString::from_str(chosen));
    let nowhere = NSRange::new(NSNotFound as usize, 0);
    let end = NSRange::new(composed.len_utf16(), 0);
    // SAFETY: P223 — the view answers the method, just asked; its three arguments are those of
    // `NSTextInputClient` (a string or an attributed string, two ranges), and it gives nothing back.
    let () = unsafe {
        msg_send![view, setMarkedText: &*composed, selectedRange: end, replacementRange: nowhere]
    };
    // SAFETY: P223 — as above: the view answers the method, its two arguments are those of
    // `NSTextInputClient`, and it gives nothing back.
    let () = unsafe { msg_send![view, insertText: &*chosen, replacementRange: nowhere] };
}

/// The true display link of a view, left by its target called at an update, its surface dead (`dead`)
/// or alive: whether the update was given, and whether the link is paused.
pub fn link_left_by_its_target(dead: bool, main: MainThreadMarker) -> (bool, bool) {
    crate::surface::link_left_by_its_target(dead, main)
}

/// When `image` is expected to show: the time of the update it was given for; none without one.
pub fn expected_of(image: &SurfaceImage) -> Option<f64> {
    image.expected()
}

/// The texture of `image`, of `format`, inscribed in the table of `device` as one the card copies
/// from alone: what a layer of the path `copy` holds once its image is presented is read back
/// through it. It stays inscribed as long as the device lives.
///
/// # Errors
///
/// `gpu.usage_mismatch` for an image presented already, and the refusals of the table.
pub fn texture_of(
    device: &BridgeDevice,
    image: &SurfaceImage,
    format: TextureFormat,
) -> Result<NativeSlot, BridgeError> {
    crate::autorelease::per_call(|| {
        let texture = image.texture().ok_or(BridgeError::UsageMismatch)?;
        let reservation = device.table().reserve(None)?;
        let mut object = crate::surface::layer_texture_object(&texture, format);
        if let NativeObject::LayerTexture(read) = &mut object {
            read.usage = TextureUsage::COPY_SOURCE;
        }
        Ok(reservation.publish_owned(Arc::new(object)))
    })
}

/// A window held as the frame of a menu of AppKit holds its glass: made by code, never shown, and
/// released once by its close. Once made, it is asked for nothing but its weak reference.
pub struct HeldWindow {
    /// Taken at the end alone.
    window: Option<Retained<NSWindow>>,
    alive: Weak<NSWindow>,
}

impl HeldWindow {
    /// Makes the window; `None` when AppKit no longer releases such a window by its close.
    pub fn new(main: MainThreadMarker) -> Option<Self> {
        autoreleasepool(|_| {
            // SAFETY: P222 — the window is released by its close, and used no more after it but by its weak
            // reference, which reads none once it is freed (`Drop` forgets a window freed).
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(main),
                    NSRect::ZERO,
                    NSWindowStyleMask::Titled,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            window.isReleasedWhenClosed().then(|| Self {
                alive: Weak::from_retained(&window),
                window: Some(window),
            })
        })
    }

    /// Whether a close of the window would still release it, as its maker meant.
    pub fn freed_by_its_close(&self) -> bool {
        self.window
            .as_ref()
            .is_some_and(|window| window.isReleasedWhenClosed())
    }

    /// Whether the window still lives, though its owner holds it.
    pub fn lives(&self) -> bool {
        autoreleasepool(|_| self.alive.load().is_some())
    }
}

impl Drop for HeldWindow {
    fn drop(&mut self) {
        let window = self.window.take().map(ManuallyDrop::new);
        if self.lives() {
            drop(window.map(ManuallyDrop::into_inner));
        }
    }
}
