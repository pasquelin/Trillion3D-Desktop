//! The header of a window drawn by the interface
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`):
//! the contracts the module `system_ui` serves. Who draws the header says where the window is
//! dragged by ([`WindowPartWriter`]); the main thread reads it under the pointer
//! ([`WindowPartCell`]); the service that keeps the buttons of the system on the header is a
//! [`HeaderLine`], called by the loop on the main thread for the windows whose header is ours alone.
//!
//! **The parts, never torn.** A publication puts a whole new map in place by one atomic exchange;
//! the reader never waits, never sees two publications mixed. The maps are recycled: a map is
//! written again only once its writer is its one holder, so a header laid out again at each image of
//! a resize allocates nothing once warm.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use arc_swap::ArcSwap;
use raw_window_handle::WindowHandle;
use t3dd_base::Nanos;
use t3dd_math::{PAIR_PARTS, Rect};

use crate::backend::{PlatformEvent, WindowError};
use crate::client::WindowId;
use crate::cursor::CursorIcon;
use crate::display::DisplayKey;
use crate::drawn_buttons::{WindowButton, WindowEdge};
use crate::event_line::WindowFrame;
use crate::keepalive::WindowKeepAlive;

/// Who draws the header of a window.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WindowHeader {
    /// The system: its title bar.
    #[default]
    System,
    /// The interface, the content of the window going up to its top; the buttons stay the
    /// system's where it draws some without its title bar, and are the interface's elsewhere.
    Own,
}

impl WindowHeader {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Own => "own",
        }
    }

    /// The header its name in a command gives.
    pub(crate) fn of_name(name: &str) -> Option<Self> {
        [Self::System, Self::Own]
            .into_iter()
            .find(|header| header.name() == name)
    }
}

/// Whether the headers of the interface are served, as the loop's link keeps it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum HeaderService {
    /// No module serves them.
    Absent,
    /// The module is there, and this system is not served.
    Unavailable,
    /// Served.
    Served,
}

t3dd_base::define_choice_table!(pub(crate) HeaderService { Absent, Unavailable, Served } read byte);

/// What a part of a window is to the system.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowPart {
    /// The interface's own: a press is its own.
    Content,
    /// The window is dragged by it.
    Drag,
    /// It opens the menu of the window (the icon of the program, in a header that shows one), with the
    /// menus of the application under Windows. Served where the system has such a menu and leaves its
    /// buttons to the interface; the interface's own elsewhere.
    WindowMenu,
}

impl WindowPart {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Content => "content",
            Self::Drag => "drag",
            Self::WindowMenu => "window_menu",
        }
    }
}

/// A rectangle of a window and what it is; pixels from the window's top-left corner.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WindowPartZone {
    /// What it is.
    pub part: WindowPart,
    /// Where it is.
    pub rect_px: Rect,
}

/// What a publication came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[must_use = "a publication deferred is asked again at the next image"]
pub enum PublishOutcome {
    /// The map in place is the one given.
    Published,
    /// Every map is being read: the one before stays, whole; publish again at the next image.
    Deferred,
    /// More zones than a map holds (`system_ui.header.zones_max`): the one before stays.
    Refused,
}

/// The parts of one window: written by its one [`WindowPartWriter`], read by the main thread.
#[derive(Debug)]
pub struct WindowPartCell {
    current: ArcSwap<Vec<WindowPartZone>>,
    zones_max: usize,
    publishes: AtomicU64,
    deferred: AtomicU64,
}

impl WindowPartCell {
    /// What the point `at_px` (pixels from the window's top-left corner) is: the last zone given
    /// that holds it, content outside every zone. Never waits, never allocates.
    pub fn part_at(&self, at_px: [f64; PAIR_PARTS]) -> WindowPart {
        self.current
            .load()
            .iter()
            .rev()
            .find(|zone| zone.rect_px.contains(at_px))
            .map_or(WindowPart::Content, |zone| zone.part)
    }

    /// A copy of the zones in place.
    pub fn zones(&self) -> Vec<WindowPartZone> {
        self.current.load().to_vec()
    }

    /// The most zones a map holds.
    pub fn zones_max(&self) -> usize {
        self.zones_max
    }

    /// The publications put in place.
    pub fn publishes(&self) -> u64 {
        self.publishes.load(Ordering::Relaxed)
    }

    /// The publications deferred.
    pub fn deferred(&self) -> u64 {
        self.deferred.load(Ordering::Relaxed)
    }
}

/// The one writer of the parts of a window: whoever draws its header.
#[derive(Debug)]
pub struct WindowPartWriter {
    cell: Arc<WindowPartCell>,
    maps: Box<[Arc<Vec<WindowPartZone>>]>,
}

impl WindowPartWriter {
    /// A writer over `map_slots` maps of `zones_max` zones each, all reserved now, none published.
    pub fn new(map_slots: NonZeroUsize, zones_max: usize) -> Self {
        let maps: Box<[_]> = (0..map_slots.get())
            .map(|_| Arc::new(Vec::with_capacity(zones_max)))
            .collect();
        let cell = Arc::new(WindowPartCell {
            current: ArcSwap::from_pointee(Vec::new()),
            zones_max,
            publishes: AtomicU64::new(0),
            deferred: AtomicU64::new(0),
        });
        Self { cell, maps }
    }

    /// The cell the main thread reads.
    pub fn cell(&self) -> &Arc<WindowPartCell> {
        &self.cell
    }

    /// Puts `zones` in place of the map before, whole. Allocates nothing.
    pub fn publish(&mut self, zones: &[WindowPartZone]) -> PublishOutcome {
        if zones.len() > self.cell.zones_max {
            return PublishOutcome::Refused;
        }
        // The map in place, and one still read, have another holder: `get_mut` passes them over.
        for map in &mut self.maps {
            if let Some(room) = Arc::get_mut(map) {
                room.clear();
                room.extend_from_slice(zones);
                self.cell.current.store(Arc::clone(map));
                self.cell.publishes.fetch_add(1, Ordering::Relaxed);
                return PublishOutcome::Published;
            }
        }
        self.cell.deferred.fetch_add(1, Ordering::Relaxed);
        PublishOutcome::Deferred
    }
}

/// A window whose header is ours, as the system says it, lent on the main thread for one call.
pub trait HeaderWindow {
    /// Its handle; `None` when the system gives none.
    fn handle(&self) -> Option<WindowHandle<'_>>;
    /// A hold of it, for a thread that reads its handles while the system shows a box over it: the
    /// window stays until the hold is let go. `None` for a window that is none of the system.
    fn keep_alive(&self) -> Option<WindowKeepAlive> {
        None
    }
    /// Its scale: pixels to the point.
    fn scale(&self) -> f64;
    /// Whether it takes the whole screen, as the library of windows says it: true from the start
    /// of the entry to the end of the exit.
    fn full_screen(&self) -> bool;
    /// Asks the full screen again of the library of windows, on the display the window is on: for one
    /// whose entry the system refused, and which the library says out of it. Nothing elsewhere.
    fn ask_full_screen(&self) {}
    /// Whether it is maximised.
    fn maximized(&self) -> bool;
    /// The display it is on.
    fn display(&self) -> Option<DisplayKey>;
    /// The size of its content, in pixels; `None` where it is not read.
    fn size_px(&self) -> Option<[u32; PAIR_PARTS]> {
        None
    }
    /// Whether it has the focus.
    fn focused(&self) -> bool {
        true
    }
    /// Whether the person can resize it.
    fn resizable(&self) -> bool {
        true
    }
    /// Whether the project lets the person use its button `button` (`window.allow_close`,
    /// `window.allow_minimize`, `window.allow_maximize`).
    fn allows(&self, _button: WindowButton) -> bool {
        true
    }
    /// Whether the system shows its windows dark; `None` where it does not say.
    fn dark(&self) -> Option<bool> {
        None
    }
    /// Whether the system has a menu for it, asked of the system at this call: a press that would open
    /// one is refused elsewhere. `None` where the system does not say (Wayland).
    fn has_menu(&self) -> Option<bool> {
        Some(false)
    }
    /// Where the pointer is in it now, in pixels from its top-left corner, asked of the system at this
    /// call; `None` where the system does not say, whose moves of the pointer are then the last word.
    fn pointer_px(&self) -> Option<[f64; PAIR_PARTS]> {
        None
    }
    /// Where the pointer is in it, then where its corner is on the desktop, in pixels, read together at
    /// this call: where a manager moves a window some time after it is asked. `None` elsewhere.
    fn pointer_and_corner_px(&self) -> Option<[[i32; PAIR_PARTS]; PAIR_PARTS]> {
        None
    }
}

/// The windows whose header is ours, lent to a line at a batch of requests.
pub trait HeaderWindows {
    /// The window `id`; `None` before it is made (`asked`), and once it is gone.
    fn window(&mut self, id: WindowId) -> Option<&dyn HeaderWindow>;
    /// Where any window of the table is, whatever its header; `None` once it is gone.
    fn frame_of(&mut self, _id: WindowId) -> Option<WindowFrame> {
        None
    }
    /// Whether the window `id` was asked, and is not made yet: it is not lent, and is not gone.
    fn asked(&self, id: WindowId) -> bool;
    /// Whether the window `id` holds the pointer in place: its keys are the game's.
    fn holds_pointer(&self, _id: WindowId) -> bool {
        false
    }
    /// A menu of the system opens over the window `id` and holds the main thread, or closed (`open`).
    ///
    /// The menu keeps the releases: what is held as it opens is released there, by the rule of a loss of
    /// the focus. Meanwhile the raw motions of the mouse are not heard: they would wait for its end
    /// without a bound, then reach the game all at once.
    fn menu_open(&mut self, _id: WindowId, _open: bool) {}
}

/// A moment the buttons of the system may no longer be where the header wants them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeaderMoment {
    /// The window was created, or the line just took its place in the loop.
    Opened,
    /// Its size, its scale, its display, its light or dark appearance, its title or its focus
    /// changed.
    Changed,
    /// It lost the focus.
    FocusLost,
    /// Its full screen was asked by a request: the one of the system, or an exclusive one.
    FullScreenAsked {
        /// The display is taken by the system layer alone, which gives it back.
        exclusive: bool,
    },
    /// Its exit from the full screen was asked of the system layer, which says the window left as
    /// soon as its animation starts.
    FullScreenLeft,
    /// It closes: nothing is lent of it any more after this call. Told of every window, its header
    /// ours or not.
    Closing,
}

/// What a press of the main button in a window asks of the loop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeaderPress {
    /// Nothing: the press goes to the game and to the interface.
    Passed,
    /// The header took it, and asks nothing.
    Taken,
    /// The system drags the window with the pointer.
    Drag,
    /// The same, the window put first at this place of the screen, in pixels: the pointer went that
    /// far from the point it holds before the drag began.
    DragFrom([i32; PAIR_PARTS]),
    /// The window is put at this place of the screen, in pixels, and the pointer said again once it is
    /// there: the drag begins then.
    MoveTo([i32; PAIR_PARTS]),
    /// The window is maximised, or given back.
    ToggleMaximized,
    /// The window is minimised.
    Minimize,
    /// The window goes under every other window.
    Lower,
    /// The system resizes the window by this edge with the pointer.
    Resize(WindowEdge),
    /// The window is asked to close, as by the button of the system: the program may refuse.
    Close,
    /// The menu of the window opens where the pointer is.
    WindowMenu,
    /// The window leaves the full screen.
    LeaveFullScreen,
}

/// What serves the headers of the interface, called on the main thread; every call returns without
/// waiting. The windows whose header is ours alone are told by `moment` (but for `Closing`, told of
/// all), `pointer` and `pressed`; every window, by `opened`, `event` and `closed`, for what the line
/// raises over them.
pub trait HeaderLine {
    /// The window `id` opened, or was open as the line took its place.
    fn opened(&mut self, _id: WindowId) {}
    /// An event of the system, of the window `id` when it is of one of the table, as an `EventLine` is
    /// given it, just before. Allocates nothing but while a surface it raised is open.
    fn event(&mut self, _id: Option<WindowId>, _event: &PlatformEvent<'_>) {}
    /// The window `id` is gone: its handle is stale.
    fn closed(&mut self, _id: WindowId) {}
    /// A moment of the window `id`.
    fn moment(&mut self, id: WindowId, moment: HeaderMoment, window: &dyn HeaderWindow, now: Nanos);
    /// The window `id` is at `position_px` of the screen: said at each move of any window, and as one
    /// whose header is the interface's opens. A system that hides the places always says the same one.
    fn placed(&mut self, _id: WindowId, _position_px: [i32; PAIR_PARTS]) {}
    /// The pointer is at `at_px` (pixels from the window's top-left corner), or left the window: what a
    /// press the header took asks now, once the pointer went far enough with it.
    fn pointer(
        &mut self,
        id: WindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
        window: &dyn HeaderWindow,
    ) -> HeaderPress;
    /// Whether the interface draws the buttons of the windows it serves: they have no frame of the
    /// system, which they take back once the line ends.
    fn draws_buttons(&self) -> bool {
        false
    }
    /// The main button went down where the pointer was last said.
    fn pressed(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress;
    /// The main button came up, whose press the header took, where the pointer was last said.
    fn released(&mut self, _id: WindowId, _window: &dyn HeaderWindow) -> HeaderPress {
        HeaderPress::Passed
    }
    /// The second button went down where the pointer was last said.
    fn second_pressed(&mut self, _id: WindowId, _window: &dyn HeaderWindow) -> HeaderPress {
        HeaderPress::Passed
    }
    /// The middle button went down where the pointer was last said.
    fn middle_pressed(&mut self, _id: WindowId, _window: &dyn HeaderWindow) -> HeaderPress {
        HeaderPress::Passed
    }
    /// What presses the header of the window `id` from now on is a finger or a pen (`on`), or the mouse
    /// again. The system drags a window with the pointer of the mouse alone: one a finger holds is put
    /// under it by [`HeaderPress::MoveTo`] at each move.
    fn by_finger(&mut self, _id: WindowId, _on: bool) {}
    /// The cursor the header wants where the pointer was last said; none, and it is the one the
    /// interface asked.
    fn cursor(&self, _id: WindowId) -> Option<CursorIcon> {
        None
    }
    /// What the header asked of a press was refused by the system.
    fn refused(&mut self, _id: WindowId, _asked: HeaderPress, _refusal: &WindowError) {}
    /// The exit from the full screen is asked by a request: whether the line sees to it itself;
    /// `false` leaves it to the system layer, which keeps the last mode asked during an exit.
    fn leave_full_screen(&mut self, id: WindowId, window: &dyn HeaderWindow, now: Nanos) -> bool;
    /// Puts the child `id`, about to be raised again, over `over`, where the system ties the two and the
    /// library of windows says it only as a window is made: whether the line did.
    fn put_over(
        &mut self,
        _id: WindowId,
        _window: &dyn HeaderWindow,
        _over: &WindowKeepAlive,
    ) -> bool {
        false
    }
    /// Shows the child `id`, raised again, without giving it the focus, which the library of windows
    /// may not do: whether the line did; else that library shows it.
    fn show_raised(&mut self, _id: WindowId, _window: &dyn HeaderWindow) -> bool {
        false
    }
    /// A batch of requests: what other threads asked of the line, and what its own times make due.
    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos);
    /// When the line wants its next batch at the latest; none, and the loop sleeps.
    fn due(&self) -> Option<Nanos>;
    /// Whether the line gave everything back and is let go.
    fn ended(&self) -> bool;
}

/// What makes the line, on the main thread: what it holds of the system never changes thread.
pub type HeaderLineMaker = Box<dyn FnOnce() -> Box<dyn HeaderLine> + Send>;

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use t3dd_math::Rect;

    use super::{PublishOutcome, WindowPart, WindowPartWriter, WindowPartZone};

    /// Fixed (structure): the zones and the maps of the tests.
    const ZONES: usize = 4;
    const MAPS: NonZeroUsize = NonZeroUsize::MIN.saturating_add(2);

    fn zone(part: WindowPart, left: f64, width: f64) -> WindowPartZone {
        WindowPartZone {
            part,
            rect_px: Rect {
                left,
                top: 0.0,
                width,
                height: 10.0,
            },
        }
    }

    #[test]
    fn the_last_zone_wins_and_outside_every_zone_is_content() {
        let mut writer = WindowPartWriter::new(MAPS, ZONES);
        let cell = Arc::clone(writer.cell());
        assert_eq!(cell.part_at([5.0, 5.0]), WindowPart::Content);
        let zones = [
            zone(WindowPart::Drag, 0.0, 100.0),
            zone(WindowPart::Content, 20.0, 10.0),
        ];
        assert_eq!(writer.publish(&zones), PublishOutcome::Published);
        assert_eq!(cell.part_at([5.0, 5.0]), WindowPart::Drag);
        assert_eq!(cell.part_at([25.0, 5.0]), WindowPart::Content);
        assert_eq!(cell.part_at([5.0, 50.0]), WindowPart::Content);
        assert_eq!(cell.zones(), zones);
    }

    #[test]
    fn a_map_too_long_is_refused_and_the_one_before_stays() {
        let mut writer = WindowPartWriter::new(MAPS, ZONES);
        let kept = [zone(WindowPart::Drag, 0.0, 1.0)];
        assert_eq!(writer.publish(&kept), PublishOutcome::Published);
        let long = [zone(WindowPart::Content, 0.0, 1.0); ZONES + 1];
        assert_eq!(writer.publish(&long), PublishOutcome::Refused);
        assert_eq!(writer.cell().zones(), kept);
    }

    #[test]
    fn a_map_still_read_is_never_written_again() {
        let mut writer = WindowPartWriter::new(NonZeroUsize::MIN, ZONES);
        let first = [zone(WindowPart::Drag, 0.0, 1.0)];
        assert_eq!(writer.publish(&first), PublishOutcome::Published);
        // The one map is in place: nothing free to write.
        assert_eq!(writer.publish(&[]), PublishOutcome::Deferred);
        assert_eq!(writer.cell().zones(), first);
        assert_eq!(writer.cell().deferred(), 1);
    }

    #[test]
    fn window_part_map_never_reads_torn() {
        /// Fixed (structure): the reads of the test.
        const READS: usize = 1_000_000;
        let mut writer = WindowPartWriter::new(MAPS, ZONES);
        let cell = Arc::clone(writer.cell());
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut width = 1.0;
                while !done.load(Ordering::Relaxed) {
                    // Every zone of one map has the same width.
                    let _deferred = writer.publish(&[zone(WindowPart::Drag, 0.0, width); ZONES]);
                    width += 1.0;
                }
            });
            let torn = (0..READS).any(|_| {
                let map = cell.current.load();
                map.windows(2)
                    .any(|pair| pair[0].rect_px.width != pair[1].rect_px.width)
            });
            done.store(true, Ordering::Relaxed);
            assert!(!torn, "two publications mixed in one read");
        });
    }

    #[test]
    fn window_part_read_and_publish_allocate_nothing_once_warm() {
        let mut writer = WindowPartWriter::new(MAPS, ZONES);
        let cell = Arc::clone(writer.cell());
        let warm = |writer: &mut WindowPartWriter, width: f64| {
            let _ = writer.publish(&[zone(WindowPart::Drag, 0.0, width); ZONES]);
            cell.part_at([0.5, 0.5])
        };
        let _ = warm(&mut writer, 1.0);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for step in 0..100_u32 {
                assert_eq!(warm(&mut writer, f64::from(step) + 1.0), WindowPart::Drag);
            }
        });
        assert_eq!(counted, 0);
        assert_eq!(writer.cell().deferred(), 0);
    }
}
