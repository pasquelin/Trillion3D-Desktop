//! A box of the system attached to a window, as a sheet: an alert
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`)
//! or a box of files
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/406-fenetre-boites-de-fichiers/001-fenetre-boites-de-fichiers.md`).
//!
//! A window shown without the keyboard goes by the same conversion ([`show_without_focus`]).
//!
//! The box is made by the caller, once the window has room for it; this module attaches it to the window and takes it away. Every
//! message is a safe method of `objc2-app-kit`, on the main thread; the view is taken from the handle
//! by the one conversion the surface uses (P169, P170), and no `unsafe` is here.

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAlert, NSModalResponse, NSModalResponseAbort, NSSavePanel, NSView, NSWindow,
};
use raw_window_handle::{RawWindowHandle, WindowHandle};

use crate::BridgeError;
use crate::surface::{appkit_view, view_of};

/// What receives the code of the end of a box, on the main thread.
pub type SheetEnded = Box<dyn Fn(NSModalResponse)>;

/// What makes the box to attach, with what receives its end.
pub type BoxMaker<'a> = Box<dyn FnOnce() -> (SystemBox, SheetEnded) + 'a>;

/// A box of the system to attach.
#[derive(Debug)]
pub enum SystemBox {
    /// An alert.
    Alert(Retained<NSAlert>),
    /// A box to save a file, or to open files or a folder, which AppKit makes of the same class.
    Files(Retained<NSSavePanel>),
}

/// A box attached to its window: it keeps both alive until [`Sheet::close`].
#[derive(Debug)]
pub struct Sheet {
    shown: SystemBox,
    parent: Retained<NSWindow>,
}

impl Sheet {
    /// Takes the box away from its window, if the system still shows it: its end is then told with a
    /// code no choice of a person has.
    pub fn close(self) {
        match &self.shown {
            SystemBox::Alert(alert) => end(&self.parent, &alert.window()),
            SystemBox::Files(panel) => end(&self.parent, panel),
        }
    }
}

/// Ends `sheet`, if it is still attached to `parent`.
fn end(parent: &NSWindow, sheet: &NSWindow) {
    if sheet.sheetParent().is_some() {
        parent.endSheet_returnCode(sheet, NSModalResponseAbort);
    }
}

/// What became of a box to attach.
#[derive(Debug)]
pub enum SheetOpening {
    /// It shows.
    Open(Sheet),
    /// Another sheet is on the window: nothing is asked, try again once it is gone.
    Busy,
    /// The view is in no window.
    NoWindow,
}

/// Shows `window` over those of its level, the keyboard left to the window that has it: the library of
/// windows gives it to each window it shows again. Whether the view is in a window.
///
/// # Errors
///
/// `gpu.surface.window_kind_unsupported`: a handle of another kind than AppKit.
pub fn show_without_focus(
    window: &WindowHandle<'_>,
    _main: MainThreadMarker,
) -> Result<bool, BridgeError> {
    let shown = window_of(window)?;
    if let Some(shown) = &shown {
        shown.orderFront(None);
    }
    Ok(shown.is_some())
}

/// The view of a handle.
pub(crate) fn view_of_window<'h>(window: &'h WindowHandle<'_>) -> Result<&'h NSView, BridgeError> {
    let RawWindowHandle::AppKit(handle) = window.as_raw() else {
        return Err(BridgeError::WindowKindUnsupported);
    };
    appkit_view(view_of(handle.ns_view, window))
}

/// The window the view of a handle is in; none while it is in none.
pub(crate) fn window_of(
    window: &WindowHandle<'_>,
) -> Result<Option<Retained<NSWindow>>, BridgeError> {
    Ok(view_of_window(window)?.window())
}

/// Attaches the box `make` gives to `window` and returns at once. `make` is called only when the box
/// is to show: a window that waits for its turn is asked again and again, and a box costs a call to
/// another process.
///
/// The run loop enters no special mode: the main thread is not held. Refused: a handle of another
/// kind than AppKit (`gpu.surface.window_kind_unsupported`).
pub fn open_sheet(
    window: &WindowHandle<'_>,
    _main: MainThreadMarker,
    make: BoxMaker<'_>,
) -> Result<SheetOpening, BridgeError> {
    let Some(parent) = window_of(window)? else {
        return Ok(SheetOpening::NoWindow);
    };
    if parent.attachedSheet().is_some() {
        return Ok(SheetOpening::Busy);
    }
    let (shown, ended) = make();
    // AppKit copies the block, and lets it go once it is called.
    let ended = RcBlock::new(move |code: NSModalResponse| ended(code));
    match &shown {
        SystemBox::Alert(alert) => {
            alert.beginSheetModalForWindow_completionHandler(&parent, Some(&ended));
        }
        SystemBox::Files(panel) => {
            panel.beginSheetModalForWindow_completionHandler(&parent, &ended);
        }
    }
    Ok(SheetOpening::Open(Sheet { shown, parent }))
}
