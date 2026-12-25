//! The bubble of help of the system over a window
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/408-fenetre-bulles-du-systeme/001-fenetre-bulles-du-systeme.md`).
//!
//! AppKit draws it, places it under the pointer and shows it after its own delay, once the view of the
//! window has a text. Every message is a safe method of `objc2-app-kit`, on the main thread; the view is
//! taken from the handle by the one conversion the surface uses (P169, P170), and no `unsafe` is here.

use objc2::MainThreadMarker;
use objc2_app_kit::NSView;
use objc2_foundation::NSString;
use raw_window_handle::{RawWindowHandle, WindowHandle};
use t3dd_math::PAIR_PARTS;

use crate::BridgeError;
use crate::surface::{appkit_view, view_of};

/// The view of a handle.
fn view<'h>(window: &'h WindowHandle<'_>) -> Result<&'h NSView, BridgeError> {
    let RawWindowHandle::AppKit(handle) = window.as_raw() else {
        return Err(BridgeError::WindowKindUnsupported);
    };
    appkit_view(view_of(handle.ns_view, window))
}

/// Gives the view of `window` the text of its bubble; with none, the bubble goes at once. AppKit copies
/// the text, and lets it go with the view.
///
/// # Errors
///
/// `gpu.surface.window_kind_unsupported`: a handle of another kind than AppKit.
pub fn set_system_tip(
    window: &WindowHandle<'_>,
    text: Option<&str>,
    _main: MainThreadMarker,
) -> Result<(), BridgeError> {
    let text = text.map(NSString::from_str);
    view(window)?.setToolTip(text.as_deref());
    Ok(())
}

/// Where the pointer is in the view of `window` now, in points from its top left corner; it may be past
/// its edges. None while the view is in no window.
///
/// # Errors
///
/// `gpu.surface.window_kind_unsupported`: a handle of another kind than AppKit.
pub fn pointer_in_window(
    window: &WindowHandle<'_>,
    _main: MainThreadMarker,
) -> Result<Option<[f64; PAIR_PARTS]>, BridgeError> {
    let view = view(window)?;
    Ok(view.window().map(|shown| {
        let at = view.convertPoint_fromView(shown.mouseLocationOutsideOfEventStream(), None);
        let down = if view.isFlipped() {
            at.y
        } else {
            view.bounds().size.height - at.y
        };
        [at.x, down]
    }))
}
