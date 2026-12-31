//! The windows AppKit and other owners hold, as the loop of winit ends
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`).
//!
//! winit closes **every** window of the application as its loop ends, those it did not make
//! comprised. A window made by code is released once by its close, unless its owner said otherwise
//! (`releasedWhenClosed`, true from the start). AppKit does not say it of the window that draws the
//! glass of a menu (macOS 27): the frame of the menu holds that window, so the release of the close
//! is one too many, and the frame releases a freed object as it goes.

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

/// Makes the close of each window the application has now release nothing: its owners alone let it
/// go. Called in the turn that ends the loop, just before it: a window that counted on its close to
/// be released lives until the process ends.
pub fn closes_release_no_window(main: MainThreadMarker) {
    for window in NSApplication::sharedApplication(main).windows() {
        if window.isReleasedWhenClosed() {
            // SAFETY: P221 — the setter asks only that a window released by its close be used no more once
            // closed. `false` takes that release away: the window can live longer, never less.
            unsafe { window.setReleasedWhenClosed(false) };
        }
    }
}
