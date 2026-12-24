//! An alert of the system attached to a window, as a sheet
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//!
//! The alert is made by the caller; this module attaches it to the window and takes it away. Every
//! message is a safe method of `objc2-app-kit`, on the main thread; the view is taken from the handle
//! by the one conversion the surface uses (P169, P170), and no `unsafe` is here.

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSAlert, NSModalResponse, NSModalResponseAbort, NSWindow};
use raw_window_handle::{RawWindowHandle, WindowHandle};

use crate::BridgeError;
use crate::surface::{appkit_view, view_of};

/// What receives the code of the end of an alert, on the main thread.
pub type AlertEnded = Box<dyn Fn(NSModalResponse)>;

/// An alert attached to its window: it keeps both alive until [`AlertSheet::close`].
#[derive(Debug)]
pub struct AlertSheet {
    alert: Retained<NSAlert>,
    parent: Retained<NSWindow>,
}

impl AlertSheet {
    /// Takes the alert away from its window, if the system still shows it: its end is then told with
    /// a code no button has.
    pub fn close(self) {
        let sheet = self.alert.window();
        if sheet.sheetParent().is_some() {
            self.parent
                .endSheet_returnCode(&sheet, NSModalResponseAbort);
        }
    }
}

/// What became of an alert to attach.
#[derive(Debug)]
pub enum AlertOpening {
    /// It shows.
    Open(AlertSheet),
    /// Another sheet is on the window: nothing is asked, try again once it is gone.
    Busy,
    /// The view is in no window.
    NoWindow,
}

/// Attaches `alert` to `window` and returns at once; `ended` receives the code of the button pressed.
///
/// The run loop enters no special mode: the main thread is not held. Refused: a handle of another
/// kind than AppKit (`gpu.surface.window_kind_unsupported`).
pub fn open_alert_sheet(
    window: &WindowHandle<'_>,
    _main: MainThreadMarker,
    alert: Retained<NSAlert>,
    ended: AlertEnded,
) -> Result<AlertOpening, BridgeError> {
    let RawWindowHandle::AppKit(handle) = window.as_raw() else {
        return Err(BridgeError::WindowKindUnsupported);
    };
    let view = appkit_view(view_of(handle.ns_view, window))?;
    let Some(parent) = view.window() else {
        return Ok(AlertOpening::NoWindow);
    };
    if parent.attachedSheet().is_some() {
        return Ok(AlertOpening::Busy);
    }
    // AppKit copies the block, and lets it go once it is called.
    let ended = RcBlock::new(move |code: NSModalResponse| ended(code));
    alert.beginSheetModalForWindow_completionHandler(&parent, Some(&ended));
    Ok(AlertOpening::Open(AlertSheet { alert, parent }))
}
