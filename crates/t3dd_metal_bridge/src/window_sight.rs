//! Whether a window is in sight, as AppKit says it now
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.7).
//!
//! winit tells the changes alone: a window made behind a locked screen has none to tell, and one that
//! comes in sight while a menu holds the main thread is told once the menu closes. A safe method of
//! `objc2-app-kit`, on the main thread; no `unsafe` is here.

use objc2::MainThreadMarker;
use objc2_app_kit::NSWindowOcclusionState;
use raw_window_handle::WindowHandle;

use crate::BridgeError;
use crate::system_sheet::window_of;

/// Whether a part of `window` may be on a screen now. None while its view is in no window.
///
/// # Errors
///
/// `gpu.surface.window_kind_unsupported`: a handle of another kind than AppKit.
pub fn window_in_sight(
    window: &WindowHandle<'_>,
    _main: MainThreadMarker,
) -> Result<Option<bool>, BridgeError> {
    Ok(window_of(window)?.map(|shown| {
        shown
            .occlusionState()
            .contains(NSWindowOcclusionState::Visible)
    }))
}
