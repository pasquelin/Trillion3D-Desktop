//! The one host of what a control opens over the content (a list, a menu): a window
//! of the system without a frame, over the windows, never drawn in the window that opens it. Every
//! control is hosted the same way: the host asks the control its [`widgets::Surface`], places it
//! by [`widgets::Surface::place`] within the screen the opening window is on (it may pass the
//! edges of that window), shows its window there, and hides it when the control gives none. The
//! window is made once and kept: opened again, it is moved and sized, not made again.
//!
//! Its events are given to the control in its own pixels, and it is drawn at (0, 0) of its own
//! canvas, by whoever owns it ([`Owner`]): the host knows windows, not controls. A submenu opened
//! from a line of a list is a second host of the same sort, the window of the system of its own
//! level (`widgets::Level::Sub`), hung at the right of the list where the first one placed it.

use t3dd_metal_bridge::MainThreadMarker;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

use crate::canvas::Canvas;
use crate::panes::{Pane, PaneKind, Place};
use crate::presenter::Gpu;
use crate::widgets::{self, SurfaceKeys};

/// Whose control a surface is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    /// The open list of a line of the window of settings.
    Settings,
    /// A list of a panel of the main window, by its place in the controls.
    List(u8),
    /// The list of the models of the panel of generation.
    Model,
    /// The list of the files of a field of a file of a panel, by its place in the controls.
    Asset(u8),
    /// The list of an item of a bar of tools over the view.
    Tools(crate::view_tools::Bar),
    /// The list of the categories of the panel of things to place.
    Shelves,
    /// A menu of the bar of a collection (its order, or « ⋯ »), by its place in the controls.
    Bar(u8),
    /// A menu of filters of the bar of the log.
    LogBar,
    /// The menu of the chooser of the project.
    Project,
    /// The menu of a right click on a row of the tree of the scene.
    SceneMenu,
    /// The menu of the tabs of the documents that do not fit in their band.
    Tabs,
    /// The flyout of a face of the status bar, by its place.
    Status(u8),
    /// The bubble of help of the control under the pointer, in a host of its own.
    Tip,
}

/// A surface shown: whose it is, the window it opened from, and where it lies, in the pixels of
/// that window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shown {
    owner: Owner,
    opener: WindowId,
    placed: widgets::Rect,
    /// The content of the window that opened it, in its pixels.
    within: widgets::Rect,
    /// What it hangs from, in the pixels of that window: the control that opened it.
    anchor: widgets::Rect,
}

/// The host of the surfaces of one sort: its window of the system, made at the first opening and
/// kept, and what it shows now.
#[derive(Debug, Default)]
pub(crate) struct SurfaceHost {
    pane: Option<(Pane, PaneKind)>,
    shown: Option<Shown>,
    /// Whether the surface shown took the focus (one that takes the keys).
    pub(crate) focused: bool,
    /// The size the surface was last drawn at, in pixels: its window's, which the system may
    /// round to its points; its events are read at that size.
    drawn: Option<(i64, i64)>,
    /// Whether the run closes by itself: a surface that takes the keys then opens without taking
    /// the hand from the application the person works in.
    quiet: bool,
}

impl SurfaceHost {
    /// No surface open yet; `quiet` in a run that closes by itself.
    pub(crate) fn quiet(quiet: bool) -> Self {
        Self {
            quiet,
            ..Self::default()
        }
    }

    /// Follows what is asked now: `asked`, the owner and the surface its control gives over
    /// `opener` (none: nothing open). Shows the window at its place when it opens or moves, hides
    /// it when nothing is asked. Off the images: the window is made at the first opening.
    pub(crate) fn follow(
        &mut self,
        (event_loop, gpu, main): (&ActiveEventLoop, &mut Gpu, MainThreadMarker),
        opener: &Window,
        asked: Option<(Owner, widgets::Surface)>,
    ) -> Result<(), String> {
        let Some((owner, surface)) = asked else {
            self.hide();
            return Ok(());
        };
        let origin = opener
            .inner_position()
            .unwrap_or_else(|_| PhysicalPosition::new(0, 0));
        let placed = surface.place(work_area(opener, origin));
        let size = opener.inner_size();
        let shown = Shown {
            owner,
            opener: opener.id(),
            placed,
            within: widgets::Rect::new(0, 0, i64::from(size.width), i64::from(size.height)),
            anchor: surface.anchor,
        };
        if self.shown == Some(shown) {
            return Ok(());
        }
        let kind = PaneKind::Surface {
            takes_keys: surface.keys == SurfaceKeys::Takes,
            takes_pointer: !surface.pointer_through,
        };
        // Another sort of window (one that takes the keys, one the pointer goes through) is
        // made again; the same is moved and sized.
        if self.pane.as_ref().is_some_and(|(_, made)| *made != kind)
            && let Some((pane, _)) = self.pane.take()
        {
            pane.close(gpu)?;
        }
        match self.pane.as_mut() {
            Some((pane, _)) => {
                pane.window.set_outer_position(PhysicalPosition::new(
                    origin.x + i32::try_from(placed.x).unwrap_or_default(),
                    origin.y + i32::try_from(placed.y).unwrap_or_default(),
                ));
                let _ = pane.window.request_inner_size(PhysicalSize::new(
                    u32::try_from(placed.w.max(1)).unwrap_or(1),
                    u32::try_from(placed.h.max(1)).unwrap_or(1),
                ));
                pane.window.set_visible(true);
                if surface.keys == SurfaceKeys::Takes && !self.quiet {
                    pane.window.focus_window();
                }
                pane.stale = true;
            }
            None => {
                let scale = opener.scale_factor();
                let pane = Pane::open(
                    (event_loop, gpu),
                    kind,
                    Place::At(opener, (placed.x, placed.y)),
                    (placed.w as f64 / scale, placed.h as f64 / scale),
                    main,
                )?;
                self.pane = Some((pane, kind));
                self.drawn = None;
            }
        }
        self.shown = Some(shown);
        Ok(())
    }

    /// Hides the window: nothing is open.
    pub(crate) fn hide(&mut self) {
        self.focused = false;
        if self.shown.take().is_some()
            && let Some((pane, _)) = self.pane.as_mut()
        {
            pane.window.set_visible(false);
            pane.cursor = None;
        }
    }

    /// Whose control is open, if one is.
    pub(crate) fn owner(&self) -> Option<Owner> {
        self.shown.map(|shown| shown.owner)
    }

    /// The control the surface shown hangs from, in the pixels of the window `opener`, if it was
    /// opened from that window.
    pub(crate) fn anchor_in(&self, opener: WindowId) -> Option<widgets::Rect> {
        self.shown
            .filter(|shown| shown.opener == opener)
            .map(|shown| shown.anchor)
    }

    /// Where the surface shown lies, in the pixels of the window that opened it, if one is shown:
    /// what a submenu opened from it hangs from.
    pub(crate) fn placed(&self) -> Option<widgets::Rect> {
        self.shown.map(|shown| shown.placed)
    }

    /// The window of the surface shown, if one is.
    pub(crate) fn id(&self) -> Option<WindowId> {
        self.shown
            .and_then(|_| self.pane.as_ref().map(|(pane, _)| pane.id()))
    }

    /// Whether the surface shown passes an edge of the window that opened it.
    pub(crate) fn passes(&self) -> bool {
        self.shown.is_some_and(|shown| {
            let (placed, within) = (shown.placed, shown.within);
            placed.x < within.x
                || placed.y < within.y
                || placed.right() > within.right()
                || placed.bottom() > within.bottom()
        })
    }

    /// Whether the window of the surface shown has the focus.
    pub(crate) fn has_focus(&self) -> bool {
        self.shown.is_some()
            && self
                .pane
                .as_ref()
                .is_some_and(|(pane, _)| pane.window.has_focus())
    }

    /// The size the surface shown was given, in pixels.
    pub(crate) fn size(&self) -> (i64, i64) {
        self.shown.map_or((0, 0), |shown| {
            self.drawn.unwrap_or((shown.placed.w, shown.placed.h))
        })
    }

    /// Where the pointer is over the surface shown, in its pixels, if it is over it.
    pub(crate) fn pointer(&self) -> Option<(f64, f64)> {
        self.shown?;
        self.pane.as_ref().and_then(|(pane, _)| pane.cursor)
    }

    /// The window of the surface shown, to hear the pointer over it.
    pub(crate) fn pane_mut(&mut self) -> Option<&mut Pane> {
        self.shown?;
        self.pane.as_mut().map(|(pane, _)| pane)
    }

    /// Asks the surface shown to be drawn again at the next image.
    pub(crate) fn touch(&mut self) {
        if let Some(pane) = self.pane_mut() {
            pane.stale = true;
        }
    }

    /// Asks the system to draw the surface shown, when it changed.
    pub(crate) fn request(&self) {
        if let (Some(_), Some((pane, _))) = (self.shown, self.pane.as_ref())
            && pane.stale
        {
            pane.window.request_redraw();
        }
    }

    /// Draws the surface shown with `draw` (into its canvas, at its size) and presents it.
    pub(crate) fn draw(
        &mut self,
        (gpu, main): (&mut Gpu, MainThreadMarker),
        draw: impl FnOnce(&mut Canvas, (i64, i64)),
    ) -> Result<(), String> {
        let Some((pane, _)) = self.pane.as_mut().filter(|_| self.shown.is_some()) else {
            return Ok(());
        };
        pane.begin(gpu, main)?;
        // At the size of the canvas, the window's: the content fills it whole, never a band of
        // it left undrawn when the system rounded the window to its points.
        let size = (
            i64::from(pane.canvas.width()),
            i64::from(pane.canvas.height()),
        );
        self.drawn = Some(size);
        draw(&mut pane.canvas, size);
        pane.present(gpu)
    }

    /// What the surface shows, for a snapshot, if one is shown.
    pub(crate) fn canvas(&self) -> Option<&Canvas> {
        self.shown?;
        self.pane.as_ref().map(|(pane, _)| &pane.canvas)
    }

    /// Ends its window; what its presenter holds on the device is let go.
    pub(crate) fn close(&mut self, gpu: &mut Gpu) -> Result<(), String> {
        self.shown = None;
        match self.pane.take() {
            Some((pane, _)) => pane.close(gpu),
            None => Ok(()),
        }
    }
}

/// The screen `window` is on, in the pixels of its content (whose top left is `origin` on the
/// screens): where a surface it opens may lie. Its whole window when the system names no screen.
pub(crate) fn work_area(window: &Window, origin: PhysicalPosition<i32>) -> widgets::Rect {
    match window.current_monitor() {
        Some(monitor) => {
            let at = monitor.position();
            let size = monitor.size();
            widgets::Rect::new(
                i64::from(at.x) - i64::from(origin.x),
                i64::from(at.y) - i64::from(origin.y),
                i64::from(size.width),
                i64::from(size.height),
            )
        }
        None => {
            let size = window.inner_size();
            widgets::Rect::new(0, 0, i64::from(size.width), i64::from(size.height))
        }
    }
}
