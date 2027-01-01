//! What follows the surfaces raised over the windows, at each turn of the main thread: where their
//! owners are, what closes them, and the pool of their windows.
//!
//! At rest a turn reads a few flags: no call to the system, no allocation, no wake asked, but the one
//! that takes back what draws a window hidden for long.

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
pub(crate) mod desk;
#[cfg(test)]
mod tests;
#[cfg(windows)]
pub(crate) mod win32;
#[cfg(target_os = "linux")]
pub(crate) mod x11;

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_math::Rect;
use t3dd_platform::{
    HeaderWindow, HeaderWindows, LogicalKey, NamedKey, PlatformEvent, WindowClient, WindowId,
    WindowKeepAlive,
};

use super::SystemPart;
use crate::popup::{CloseCause, Owner, Popup, PopupShared, PopupTold, Screen};
use crate::state::Shared;

/// What one system says of the desktop, and does to the window of a surface, on the main thread.
pub(crate) trait DesktopSystem {
    /// How many pixels of a window or of a screen one unit of the desktop is, at its `scale`.
    fn unit_px(&self, scale: f64) -> f64;
    /// What the bars of the system leave of each screen of `wholes`, in units of the desktop; none for
    /// one it does not say.
    fn work_areas(&self, wholes: &[Rect]) -> Vec<Option<Rect>>;
    /// Whether the program is the one in use, whichever of its windows has the focus.
    fn active(&self) -> bool;
    /// Whether the bars of scrolling hide while nothing scrolls, as the person chose; none when the
    /// system does not say it.
    fn bars_hide(&self) -> Option<bool>;
    /// Makes `window`, one of the surfaces, a window that a press in it leaves without the focus, where
    /// the library of windows does not.
    fn adopt(&self, _window: &dyn HeaderWindow) {}
    /// Puts `window` over `over`, where the system ties the two: whether it did.
    fn put_over(&self, _window: &dyn HeaderWindow, _over: &WindowKeepAlive) -> bool {
        false
    }
    /// Shows `window` without the focus: whether it did; else the library of windows shows it.
    fn show(&self, window: &dyn HeaderWindow) -> bool;
}

/// What the surfaces ask of the desktop, on the main thread.
pub(crate) trait Desk {
    /// What the system itself says and does.
    fn system(&self) -> &dyn DesktopSystem;
    /// Whether the list of the screens moved since the last [`Self::screens`]: one load.
    fn screens_moved(&self) -> bool;
    /// The screens and their work areas, now.
    fn screens(&mut self) -> Vec<Screen>;
    /// Whether the person sees `window`: shown, and not minimised.
    fn shown(&self, window: WindowId) -> bool;
    /// Whether `window` has the focus.
    fn focused(&self, window: WindowId) -> bool;
    /// Publishes what the person chose in the settings of the system, when it changed.
    fn publish_appearance(&mut self);
}

/// Whether the program has the focus.
#[derive(Default)]
struct Focus {
    /// The window that has it.
    window: Option<WindowId>,
    /// It moved since the last turn.
    moved: bool,
    /// Whether the program was last told in use.
    active: bool,
    /// Whether no window has had it since it was taken as gone.
    left: bool,
    /// When it is taken as gone, once no window has it.
    gone_at: Option<Nanos>,
}

/// The surfaces, on the main thread.
pub(crate) struct PopupsLine {
    popups: Arc<PopupShared>,
    shared: Arc<Shared>,
    windows: WindowClient,
    desk: Box<dyn Desk>,
    /// The windows whose place is to be read again.
    moved: Vec<WindowId>,
    /// The raised surfaces whose screen changed under them.
    rescaled: Vec<WindowId>,
    focus: Focus,
    /// The window the pointer was last told over. Windows may give the wheel to the window that has the
    /// focus, wherever the pointer is: the person chooses it.
    pointed: Option<WindowId>,
    due: Option<Nanos>,
    started: bool,
    /// Whether the bars of scrolling hide, as the desktop of Linux last said it.
    bars_hide: Option<bool>,
    ended: bool,
}

/// What closes a surface that does not stay open.
fn unless_stays(open: &Popup, cause: CloseCause) -> Option<CloseCause> {
    (!open.request.stays_open).then_some(cause)
}

impl PopupsLine {
    pub(crate) fn new(
        popups: Arc<PopupShared>,
        shared: Arc<Shared>,
        windows: WindowClient,
        desk: Box<dyn Desk>,
    ) -> Self {
        let slots = windows.slots();
        Self {
            popups,
            shared,
            windows,
            desk,
            moved: Vec::with_capacity(slots),
            rescaled: Vec::with_capacity(slots),
            focus: Focus {
                left: true,
                ..Focus::default()
            },
            pointed: None,
            due: None,
            started: false,
            bars_hide: None,
            ended: false,
        }
    }

    fn close(&self, cause: impl FnMut(&Popup) -> Option<CloseCause>) {
        let values = self.shared.values.load();
        self.popups.close_where(&self.windows, &values.popup, cause);
    }

    /// A press in `window`: the surface pressed and those it is raised over stay.
    fn press(&self, window: Option<WindowId>) {
        if !self.popups.any_open() {
            return;
        }
        let mut kept = Vec::new();
        {
            let state = self.popups.state();
            let mut at = window;
            for open in state.open.iter().rev() {
                if Some(open.placed.window) == at {
                    kept.push(open.id);
                    at = Some(open.request.owner);
                }
            }
        }
        self.close(|open| {
            (!kept.contains(&open.id))
                .then(|| unless_stays(open, CloseCause::ClickOutside))
                .flatten()
        });
    }

    /// Escape: the bubbles, and the last other surface raised.
    fn escape(&self) {
        let last = {
            let state = self.popups.state();
            let mut others = state.open.iter().rev();
            others
                .find(|open| !open.request.passes_pointer)
                .map(|open| open.id)
        };
        self.close(|open| {
            (open.request.passes_pointer || Some(open.id) == last).then_some(CloseCause::Escape)
        });
    }

    /// Notes that the place of `window` is to be read again.
    fn note_moved(&mut self, window: WindowId) {
        if !self.moved.contains(&window) {
            self.moved.push(window);
        }
    }

    /// Reads where the windows that moved are; the surfaces over one that changed close.
    fn read_owners(&mut self, windows: &mut dyn HeaderWindows) {
        let mut moved = core::mem::take(&mut self.moved);
        for window in moved.drain(..) {
            let ours = {
                let state = self.popups.state();
                state.raised(window) || state.pooled(window)
            };
            // Where a surface is comes from what was asked for it.
            if ours {
                if let Some(window) = windows.window(window) {
                    self.desk.system().adopt(window);
                }
                continue;
            }
            let read = if self.desk.shown(window) {
                owner_read(windows, window, self.desk.system())
            } else {
                None
            };
            let mut state = self.popups.state();
            let at = state.owners.iter().position(|owner| owner.window == window);
            let before = at.map(|at| state.owners.swap_remove(at));
            state.owners.extend(read);
            drop(state);
            if before.is_none() && read.is_some() {
                // The pool may lack an owner until now.
                self.popups.note_short();
            }
            if before.is_some() && before != read {
                self.close(|open| {
                    (open.request.owner == window).then_some(CloseCause::OwnerChanged)
                });
            }
        }
        // Its room is kept for the next ones.
        self.moved = moved;
    }

    /// Closes the surfaces whose window went away, with their owner or alone, and those asked over a
    /// window that went before they were raised.
    fn close_lost(&self) {
        if !self.popups.any_open() {
            return;
        }
        let owners: Vec<WindowId> = {
            let state = self.popups.state();
            let owners = state.owners.iter().map(|owner| owner.window);
            owners
                .chain(state.open.iter().map(|open| open.placed.window))
                .collect()
        };
        self.close(|open| {
            if !owners.contains(&open.request.owner) {
                return Some(CloseCause::OwnerChanged);
            }
            open.lost().then_some(CloseCause::WindowLost)
        });
    }

    /// Follows the focus: given back to the owner when a surface took it, and the surfaces closed when
    /// it went elsewhere. Whether it is to be tried again at the next turn.
    fn follow_focus(&mut self, now: Nanos) -> bool {
        if let Some(window) = self.focus.window {
            self.focus.gone_at = None;
            if !core::mem::take(&mut self.focus.moved) {
                return false;
            }
            if core::mem::take(&mut self.focus.left) {
                self.desk.publish_appearance();
                // The person may have changed the bars of the system meanwhile.
                self.popups.note_changed();
            }
            if !core::mem::replace(&mut self.focus.active, true) {
                self.popups.tell(PopupTold::Active(true));
            }
            let (root, raised) = {
                let state = self.popups.state();
                (state.root(window), state.raised(window))
            };
            if raised {
                let back = [t3dd_platform::WindowChange::Focus];
                let refused = self.windows.request_changes(root, &back);
                self.focus.moved = refused.is_err_and(|refused| refused.0.retryable);
            }
            let elsewhere: Vec<u64> = {
                let state = self.popups.state();
                let others = state.open.iter();
                others
                    .filter(|open| state.root(open.placed.window) != root)
                    .map(|open| open.id)
                    .collect()
            };
            if !elsewhere.is_empty() {
                self.close(|open| {
                    elsewhere
                        .contains(&open.id)
                        .then(|| unless_stays(open, CloseCause::OwnerChanged))
                        .flatten()
                });
            }
            return self.focus.moved;
        }
        self.focus.moved = false;
        if self.focus.left {
            return false;
        }
        let settle = self.shared.values.load().popup.focus_settle();
        let gone_at = *self.focus.gone_at.get_or_insert(now.saturating_add(settle));
        if now < gone_at {
            return false;
        }
        self.focus.gone_at = None;
        self.focus.left = true;
        // A box of the system took the focus, and the program is still the one in use.
        if self.desk.system().active() {
            return false;
        }
        self.focus.active = false;
        self.popups.tell(PopupTold::Active(false));
        self.close(|open| unless_stays(open, CloseCause::AppDeactivated));
        false
    }

    /// Reads the screens and their work areas: the surfaces placed again when they changed.
    fn read_screens(&mut self) {
        let screens = self.desk.screens();
        let mut state = self.popups.state();
        if state.screens == screens {
            return;
        }
        state.screens = screens;
        drop(state);
        let values = self.shared.values.load();
        self.popups.place_again(&self.windows, &values.popup);
    }
}

/// Where `window` is.
fn owner_read(
    windows: &mut dyn HeaderWindows,
    window: WindowId,
    system: &dyn DesktopSystem,
) -> Option<Owner> {
    let scale = windows.window(window)?.scale();
    let unit_px = system.unit_px(scale);
    let frame = windows.frame_of(window)?;
    Some(Owner {
        window,
        area: desk::area_of(frame.inner_px, frame.outer_size_px, unit_px),
        scale,
        unit_px,
    })
}

impl SystemPart for PopupsLine {
    fn opened(&mut self, window: WindowId) {
        self.note_moved(window);
        if self.focus.window.is_none() && self.desk.focused(window) {
            self.focus.window = Some(window);
            self.focus.moved = true;
        }
    }

    fn event(&mut self, window: Option<WindowId>, event: &PlatformEvent<'_>) {
        if event.presses() {
            self.press(window);
            return;
        }
        match *event {
            PlatformEvent::Key {
                logical: LogicalKey::Named(NamedKey::Escape),
                down: true,
                repeat: false,
                synthetic: false,
                ..
            } if self.popups.any_open() => self.escape(),
            // Two fingers put on a trackpad tell a wheel that did not turn.
            PlatformEvent::Wheel { delta, .. }
                if delta.iter().any(|&turned| turned != 0.0) && self.popups.any_open() =>
            {
                let inside = {
                    let state = self.popups.state();
                    let mut over = [window, self.pointed].into_iter().flatten();
                    over.any(|window| state.raised(window))
                };
                if !inside && self.shared.values.load().popup.close_on_outside_wheel {
                    self.close(|open| unless_stays(open, CloseCause::Wheel));
                }
            }
            PlatformEvent::PointerMoved { .. } => self.pointed = window,
            PlatformEvent::PointerLeft { .. } if self.pointed == window => self.pointed = None,
            PlatformEvent::Focus { focused, .. } => {
                if focused {
                    self.focus.window = window;
                } else if self.focus.window == window {
                    self.focus.window = None;
                }
                self.focus.moved = true;
                if let Some(window) = window {
                    self.note_moved(window);
                }
            }
            PlatformEvent::ScaleChanged { .. } => {
                if let Some(window) = window {
                    self.note_moved(window);
                    self.rescaled.push(window);
                }
            }
            PlatformEvent::Moved { .. }
            | PlatformEvent::Resized { .. }
            | PlatformEvent::Minimized { .. }
            | PlatformEvent::Occluded { .. } => {
                if let Some(window) = window {
                    self.note_moved(window);
                }
            }
            _ => {}
        }
    }

    fn pressed(&mut self, window: WindowId) {
        self.press(Some(window));
    }

    fn closed(&mut self, window: WindowId) {
        self.moved.retain(|&moved| moved != window);
        if self.focus.window == Some(window) {
            self.focus.window = None;
            self.focus.moved = true;
        }
        self.popups.lost(window);
    }

    fn put_over(&mut self, window: &dyn HeaderWindow, over: &WindowKeepAlive) -> bool {
        self.desk.system().put_over(window, over)
    }

    fn show_raised(&mut self, window: &dyn HeaderWindow) -> bool {
        self.desk.system().show(window)
    }

    /// Allocates nothing while nothing changed.
    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        if self.shared.stopping.load(Ordering::Acquire) {
            self.close(|_| Some(CloseCause::Command));
            self.ended = self.popups.end(&self.windows);
            self.due = None;
            if !self.ended {
                self.windows.wake_loop();
            }
            return;
        }
        // Under Linux the desktop says a change while the program stays in use.
        let bars_hide = self.shared.desktop.choices().bars_hide;
        if core::mem::replace(&mut self.bars_hide, bars_hide) != bars_hide {
            self.desk.publish_appearance();
        }
        if !core::mem::replace(&mut self.started, true) {
            self.desk.publish_appearance();
        }
        if !self.moved.is_empty() {
            self.read_owners(windows);
        }
        for window in self.rescaled.drain(..) {
            self.popups.hold_place(&self.windows, window);
        }
        let mut again = false;
        if self.focus.moved || self.focus.gone_at.is_some() {
            again = self.follow_focus(now);
        }
        let changed = self.popups.take_changed();
        if changed {
            self.close_lost();
        }
        if changed || self.desk.screens_moved() {
            self.read_screens();
        }
        if changed || self.due.is_some_and(|due| due <= now) {
            let short = self.popups.take_short();
            let values = self.shared.values.load();
            again |= (self.popups).keep_pool(&self.windows, &values.popup, short, now);
            self.due = self.popups.state().due(&values.popup);
        }
        if again {
            // The queue of the loop was full: it is empty at the next turn.
            self.popups.note_changed();
            self.windows.wake_loop();
        }
    }

    fn due(&self) -> Option<Nanos> {
        [self.due, self.focus.gone_at].into_iter().flatten().min()
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
