//! The bubble of help of the system over a window
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/408-fenetre-bulles-du-systeme/001-fenetre-bulles-du-systeme.md`).
//!
//! AppKit draws it, places it under the pointer and shows it after its own delay, once the view of the
//! window has a text. Every message is a safe method of `objc2-app-kit`, on the main thread; the view is
//! taken from the handle by the one conversion the surface uses (P169, P170), and no `unsafe` is here.

use objc2::MainThreadMarker;
use objc2_foundation::NSString;
use raw_window_handle::WindowHandle;
use t3dd_math::PAIR_PARTS;

use crate::BridgeError;
use crate::system_sheet::view_of_window;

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
    let view = view_of_window(window)?;
    let text = text.map(NSString::from_str);
    if text.is_some() && view.toolTip().is_none() {
        // A text given a few milliseconds after the one before went is at times never shown, wherever the
        // pointer goes in the view. Given, taken back and given again in one turn, it always is. Fault
        // seen failing (`window_tip`): given once.
        view.setToolTip(text.as_deref());
        view.setToolTip(None);
    }
    view.setToolTip(text.as_deref());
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
    let view = view_of_window(window)?;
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
