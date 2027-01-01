//! What the interface, the commands and the main thread share of the headers: one slot per window of
//! the table, each side written whole by one atomic exchange. Nothing waits on another.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use arc_swap::{ArcSwap, ArcSwapOption};
use t3dd_base::{EngineError, ErrorCode, Nanos};
use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_platform::{
    BandSource, DrawnButton, HeaderSide, ReservedBand, SystemButtonsRow, WINDOW_BUTTONS,
    WindowButton, WindowClient, WindowHeader, WindowId, WindowPartCell, WindowPartWriter,
};

#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
use t3dd_platform::WindowPart;

use crate::alert::AlertShared;
use crate::codes;
use crate::desktop::{DesktopChoices, DesktopShared};
use crate::file_dialog::FileDialogShared;
use crate::menu::MenuShared;
use crate::notification::NotificationShared;
use crate::popup::PopupShared;
use crate::settings::{BandFill, Values};
use crate::tip::TipShared;

/// Where the buttons of a window are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ButtonsPlace {
    /// Where the system puts them.
    #[default]
    System,
    /// On the row of the header.
    Placed,
    /// On the row of the header, in full screen.
    FullScreen,
    /// The window has none.
    NoButtons,
    /// Not placed: the system refused the row, or moved them off it. They are left to the system
    /// until a new row is asked.
    Unplaced,
}

impl ButtonsPlace {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Placed => "placed",
            Self::FullScreen => "full_screen",
            Self::NoButtons => "none",
            Self::Unplaced => "unplaced",
        }
    }
}

/// What became of the title bar the system shows over a window in full screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FullScreenBar {
    /// Hidden.
    Hidden,
    /// Not found yet.
    NotFound,
    /// Still in the window: nothing to hide.
    InWindow,
}

impl FullScreenBar {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hidden => "hidden",
            Self::NotFound => "not_found",
            Self::InWindow => "in_window",
        }
    }
}

/// The buttons of a window the interface draws, as the main thread last left them: where each is, and
/// how to draw it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DrawnButtons {
    /// The buttons, from left to right.
    pub buttons: [Option<DrawnButton>; WINDOW_BUTTONS],
    /// The one under the pointer.
    pub hovered: Option<WindowButton>,
    /// The one that went down and did not come up yet: drawn pressed while it is under the pointer.
    pub pressed: Option<WindowButton>,
    /// Whether the window has the focus; without it, the buttons are drawn muted.
    pub focused: bool,
    /// Whether the button that maximises gives the window back instead: maximised, or in full screen.
    pub restores: bool,
    /// Whether the person prefers a dark interface; `None` where the desktop does not say.
    pub dark: Option<bool>,
}

impl DrawnButtons {
    /// The button under `at_pt`.
    pub fn button_at(&self, at_pt: [f64; PAIR_PARTS]) -> Option<WindowButton> {
        let mut buttons = self.buttons.iter().flatten();
        buttons
            .find(|one| one.rect_pt.contains(at_pt))
            .map(|one| one.button)
    }

    /// The rectangle the header keeps free on `side`.
    pub fn group(&self, side: HeaderSide) -> Option<Rect> {
        t3dd_platform::side_group(&self.buttons, side)
    }

    /// The rectangle of all of them, when they are on one side.
    #[cfg(any(target_os = "linux", windows, test))]
    pub(crate) fn whole_group(&self) -> Option<Rect> {
        match [HeaderSide::Left, HeaderSide::Right].map(|side| self.group(side)) {
            [Some(whole), None] | [None, Some(whole)] => Some(whole),
            _ => None,
        }
    }
}

/// Why the interface draws the buttons of a window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InterfaceBecause {
    /// The system draws none in a header of ours.
    SystemHasNone,
    /// The person chose it (`system_ui.buttons.drawn_by`).
    Chosen,
    /// The image of the window hides what is under it: the system would draw its buttons unseen
    /// ([`SystemUi::say_image_lets_through`]).
    ImageOpaque,
    /// The window is in full screen, where the system draws none.
    FullScreen,
    /// The system was asked, and draws none yet: it is asked again each time the loop
    /// serves the headers.
    SystemRefused,
}

impl InterfaceBecause {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SystemHasNone => "system_has_none",
            Self::Chosen => "chosen",
            Self::ImageOpaque => "image_opaque",
            Self::FullScreen => "full_screen",
            Self::SystemRefused => "system_refused",
        }
    }
}

/// The buttons of one window, as the main thread last left them.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SystemButtonsState {
    /// Where they are.
    pub place: ButtonsPlace,
    /// The rectangle of the three on the row, in points from the window's top-left corner; absent
    /// when they are not on it, or on both sides of it ([`DrawnButtons::group`]).
    pub rect_pt: Option<Rect>,
    /// The scale of the window: pixels to the point.
    pub scale: f64,
    /// The times the system refused a row, or moved the buttons off it.
    pub unplaced: u32,
    /// The title bar of the system in full screen, once the header is held in it.
    pub bar: Option<FullScreenBar>,
    /// The band to keep free above the header; absent out of the full screen.
    pub top_band: Option<ReservedBand>,
    /// The buttons to draw; absent where the system draws them, or there are none.
    pub drawn: Option<DrawnButtons>,
    /// Why the interface draws them; absent where it does not.
    pub interface_because: Option<InterfaceBecause>,
}

impl SystemButtonsState {
    /// The rectangle of the three in pixels.
    pub fn rect_px(&self) -> Option<Rect> {
        self.rect_pt
            .map(|rect| Rect::of(rect.parts().map(|part| part * self.scale)))
    }

    /// Fixed (format): who leaves the band above the header, in a command: `system`, `reserved`,
    /// `unknown` or `none`.
    pub fn top_band_source(&self) -> &'static str {
        match self.top_band.map(|band| band.source) {
            None | Some(BandSource::NotFullScreen) => "none",
            Some(BandSource::System) => "system",
            Some(BandSource::Seen | BandSource::Reported | BandSource::Last) => "reserved",
            Some(BandSource::Unknown) => "unknown",
        }
    }
}

/// An exit from the full screen a request asked, not finished yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ExitAsked {
    /// The times it was sent to the system; 0 while it waits for the end of the entry.
    pub(crate) sends: u64,
    /// When it is looked at again, by the clock of the engine.
    pub(crate) due: Option<Nanos>,
}

/// What was said of one window: read only for that window, never for the next one of its slot.
#[derive(Debug)]
struct Of<T> {
    window: WindowId,
    said: T,
}

/// What is shared of the window of one slot.
#[derive(Debug, Default)]
struct Slot {
    row: ArcSwapOption<Of<SystemButtonsRow>>,
    parts: ArcSwapOption<Of<Arc<WindowPartCell>>>,
    state: ArcSwapOption<Of<SystemButtonsState>>,
    exit: ArcSwapOption<Of<ExitAsked>>,
    signs: AtomicBool,
    lets_through: ArcSwapOption<Of<bool>>,
}

/// What `cell` says of `window`.
fn said_of<T: Clone>(cell: &ArcSwapOption<Of<T>>, window: WindowId) -> Option<T> {
    cell.load()
        .as_ref()
        .filter(|of| of.window == window)
        .map(|of| of.said.clone())
}

/// What did not go as the header asked, since the module started.
#[derive(Debug, Default)]
pub(crate) struct Counts {
    pub(crate) unplaced: AtomicU64,
    pub(crate) unheld: AtomicU64,
    pub(crate) bar_not_hidden: AtomicU64,
    pub(crate) bar_windows_put_away: AtomicU64,
    pub(crate) bar_in_another_window: AtomicU64,
    pub(crate) exit_mask_reads: AtomicU64,
    pub(crate) exit_requests_kept: AtomicU64,
    pub(crate) entries_ignored: AtomicU64,
    pub(crate) entries_given_up: AtomicU64,
    pub(crate) exits_ignored: AtomicU64,
    pub(crate) exits_given_up: AtomicU64,
    pub(crate) presses_refused: AtomicU64,
}

/// What the threads share of the headers.
#[derive(Debug)]
pub(crate) struct Shared {
    slots: Box<[Slot]>,
    /// The settings; a change puts new ones in place.
    pub(crate) values: ArcSwap<Values>,
    pub(crate) counts: Counts,
    /// The module stops: the main thread gives back what it holds, then lets the line go.
    pub(crate) stopping: AtomicBool,
    /// Another shows its boxes of the system now, or is about to, the program that hosts the engine: the
    /// next ones of this side wait for their turn (`boxes`).
    pub(crate) boxes_held: AtomicBool,
    /// What the desktop chose, where the interface draws the buttons.
    pub(crate) desktop: DesktopShared,
    /// Whether the interface is written from right to left, as it says.
    right_to_left: AtomicBool,
    /// Whether the system has a menu for a window, as read when the last one opened.
    window_menu: ArcSwapOption<bool>,
    /// Why the system refused the last press a header gave it.
    press_refused: ArcSwapOption<ErrorCode>,
    /// What the last box of files was asked of, where the system has several ways.
    file_box_way: ArcSwapOption<&'static str>,
    /// What the desktop has to show a box of files.
    #[cfg(target_os = "linux")]
    pub(crate) file_ways: crate::shell::file_dialog::desktop::look::FileWays,
}

impl Shared {
    pub(crate) fn new(slots: usize, values: Values) -> Self {
        Self {
            slots: (0..slots).map(|_| Slot::default()).collect(),
            values: ArcSwap::from_pointee(values),
            counts: Counts::default(),
            stopping: AtomicBool::new(false),
            boxes_held: AtomicBool::new(false),
            desktop: DesktopShared::default(),
            right_to_left: AtomicBool::new(false),
            window_menu: ArcSwapOption::empty(),
            press_refused: ArcSwapOption::empty(),
            file_box_way: ArcSwapOption::empty(),
            #[cfg(target_os = "linux")]
            file_ways: Default::default(),
        }
    }

    /// When what cannot show at `now` is tried again (`system_ui.os_dialog.look_every_ms`).
    #[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
    pub(crate) fn next_look(&self, now: Nanos) -> Nanos {
        let every = self.values.load().os_dialog.look_every_ms;
        now.saturating_add(t3dd_base::NanoDuration::from_millis(every))
    }

    fn slot(&self, window: WindowId) -> Option<&Slot> {
        let at = usize::try_from(window.raw().index()).ok()?;
        self.slots.get(at)
    }

    /// The row asked for the buttons of `window`.
    pub(crate) fn row(&self, window: WindowId) -> Option<SystemButtonsRow> {
        said_of(&self.slot(window)?.row, window)
    }

    /// Asks `row` for the buttons of `window`: the one before.
    pub(crate) fn ask_row(
        &self,
        window: WindowId,
        row: Option<SystemButtonsRow>,
    ) -> Option<SystemButtonsRow> {
        let next = row.map(|said| Arc::new(Of { window, said }));
        self.slot(window)?
            .row
            .swap(next)
            .filter(|of| of.window == window)
            .map(|of| of.said)
    }

    /// Notes whether the image of `window` lets what is under it through: whether that changed.
    pub(crate) fn say_lets_through(&self, window: WindowId, said: bool) -> bool {
        self.slot(window).is_some_and(|slot| {
            let next = Some(Arc::new(Of { window, said }));
            let before = slot.lets_through.swap(next);
            before.is_some_and(|of| of.window == window && of.said) != said
        })
    }

    /// The parts of the header of `window`.
    pub(crate) fn parts(&self, window: WindowId) -> Option<Arc<WindowPartCell>> {
        said_of(&self.slot(window)?.parts, window)
    }

    /// The parts of the header of `window` are read in `said` from now on.
    pub(crate) fn say_parts(&self, window: WindowId, said: Arc<WindowPartCell>) {
        if let Some(slot) = self.slot(window) {
            slot.parts.store(Some(Arc::new(Of { window, said })));
        }
    }

    /// The buttons of `window`, as the main thread last left them.
    pub(crate) fn state(&self, window: WindowId) -> Option<SystemButtonsState> {
        said_of(&self.slot(window)?.state, window)
    }

    /// The windows an exit from the full screen is asked of, and where it stands.
    pub(crate) fn exits(&self) -> Vec<(WindowId, ExitAsked)> {
        self.slots
            .iter()
            .filter_map(|slot| slot.exit.load().as_ref().map(|of| (of.window, of.said)))
            .collect()
    }

    /// Why the system refused the last press a header gave it; none, and it refused none.
    pub(crate) fn press_refused(&self) -> Option<ErrorCode> {
        self.press_refused.load().as_deref().copied()
    }

    /// The name in a command of what the last box of files was asked of; none before the first one,
    /// and where the system has one way alone.
    pub(crate) fn file_box_way(&self) -> Option<&'static str> {
        self.file_box_way.load().as_deref().copied()
    }

    /// Writes whether the interface is written from right to left: whether that changed.
    pub(crate) fn say_right_to_left(&self, on: bool) -> bool {
        self.right_to_left.swap(on, Ordering::Relaxed) != on
    }

    /// Whether the system has a menu for a window; none before one opened.
    pub(crate) fn window_menu(&self) -> Option<bool> {
        self.window_menu.load().as_deref().copied()
    }

    /// Whether close and zoom of `window` show their signs, in full screen.
    pub(crate) fn signs(&self, window: WindowId) -> bool {
        self.slot(window)
            .is_some_and(|slot| slot.signs.load(Ordering::Relaxed))
    }
}

/// What the main thread writes where the buttons are the system's.
#[cfg(any(target_os = "macos", test))]
impl Shared {
    /// Writes where the exit from the full screen asked of `window` stands; none, and it ended.
    pub(crate) fn say_exit(&self, window: WindowId, said: Option<ExitAsked>) {
        if let Some(slot) = self.slot(window) {
            slot.exit
                .store(said.map(|said| Arc::new(Of { window, said })));
        }
    }

    /// Writes whether close and zoom of `window` show their signs.
    pub(crate) fn say_signs(&self, window: WindowId, shown: bool) {
        if let Some(slot) = self.slot(window) {
            slot.signs.store(shown, Ordering::Relaxed);
        }
    }

    /// Whether the point `at_px` of `window` drags it.
    pub(crate) fn drags(&self, window: WindowId, at_px: [f64; PAIR_PARTS]) -> bool {
        self.part_at(window, at_px) == WindowPart::Drag
    }
}

/// What the main thread writes where the interface draws the buttons.
#[cfg(any(target_os = "linux", windows, test))]
impl Shared {
    /// Whether the image of `window` lets what is under it through.
    pub(crate) fn lets_through(&self, window: WindowId) -> bool {
        self.slot(window)
            .and_then(|slot| said_of(&slot.lets_through, window))
            .unwrap_or(false)
    }

    /// Whether the interface is written from right to left.
    pub(crate) fn runs_right_to_left(&self) -> bool {
        self.right_to_left.load(Ordering::Relaxed)
    }

    /// Writes whether the system has a menu for a window.
    pub(crate) fn say_window_menu(&self, has: Option<bool>) {
        self.window_menu.store(has.map(Arc::new));
    }

    /// Counts a press of a header the system refused, by `code`.
    pub(crate) fn say_press_refused(&self, code: ErrorCode) {
        self.counts.presses_refused.fetch_add(1, Ordering::Relaxed);
        self.press_refused.store(Some(Arc::new(code)));
    }
}

#[cfg(target_os = "linux")]
impl Shared {
    /// Writes that a box of files is asked of `way`.
    pub(crate) fn say_file_box_way(&self, way: &'static str) {
        self.file_box_way.store(Some(Arc::new(way)));
    }
}

/// What the main thread writes, whoever draws the buttons.
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
impl Shared {
    /// Writes where the buttons of `window` are now.
    pub(crate) fn say_state(&self, window: WindowId, said: SystemButtonsState) {
        if let Some(slot) = self.slot(window) {
            slot.state.store(Some(Arc::new(Of { window, said })));
        }
    }

    /// Forgets `window`, which closed.
    pub(crate) fn forget(&self, window: WindowId) {
        if let Some(slot) = self.slot(window) {
            slot.row.store(None);
            slot.parts.store(None);
            slot.state.store(None);
            slot.exit.store(None);
            slot.signs.store(false, Ordering::Relaxed);
            slot.lets_through.store(None);
        }
    }

    /// Where the menu of the application of `window` opens, in pixels: under its icon, else under the
    /// header, else at the top.
    #[cfg(any(target_os = "macos", windows, test))]
    pub(crate) fn app_menu_place(&self, window: WindowId, scale: f64) -> [f64; PAIR_PARTS] {
        let zones = self.parts(window).map(|parts| parts.zones());
        let icon = zones.into_iter().flatten().find_map(|zone| {
            let opens = zone.part == WindowPart::WindowMenu;
            opens.then_some(zone.rect_px)
        });
        match (icon, self.row(window)) {
            (Some(icon), _) => [icon.left, icon.top + icon.height],
            (None, Some(row)) => [0.0, (row.top_pt + row.height_pt) * scale],
            (None, None) => [0.0; PAIR_PARTS],
        }
    }

    /// The part of the header of `window` at `at_px`.
    pub(crate) fn part_at(&self, window: WindowId, at_px: [f64; PAIR_PARTS]) -> WindowPart {
        self.parts(window)
            .map_or(WindowPart::Content, |parts| parts.part_at(at_px))
    }
}

/// The headers of the windows, the menus, the alerts, the boxes of files and the notifications of the
/// system, and the surfaces raised over a window, as the interface asks them from any thread.
#[derive(Clone, Debug)]
pub struct SystemUi {
    pub(crate) shared: Arc<Shared>,
    pub(crate) menus: Arc<MenuShared>,
    pub(crate) alerts: Arc<AlertShared>,
    pub(crate) file_dialogs: Arc<FileDialogShared>,
    pub(crate) notifications: Arc<NotificationShared>,
    pub(crate) popups: Arc<PopupShared>,
    pub(crate) tips: Arc<TipShared>,
    pub(crate) windows: WindowClient,
    pub(crate) available: bool,
}

impl SystemUi {
    /// Whether this system is served whole; the reason is always that its part is not written yet.
    pub fn available(&self) -> bool {
        self.available
    }

    /// Whether a window may be created with `header: own`: its buttons are the system's, or the
    /// interface draws them ([`SystemUi::draws_buttons`]).
    pub fn header_available(&self) -> bool {
        self.available || self.draws_buttons()
    }

    /// Whether the interface draws the buttons of a window whose header is ours, where
    /// [`SystemButtonsState::drawn`] says. Under Windows, a window whose buttons are the system's has
    /// none there, and keeps [`SystemButtonsState::rect_pt`] transparent.
    pub fn draws_buttons(&self) -> bool {
        Self::header_drawn_here()
    }

    /// As [`SystemUi::draws_buttons`], known before the module starts: what a program opens its window
    /// by.
    pub const fn header_drawn_here() -> bool {
        cfg!(any(target_os = "linux", windows))
    }

    /// What the desktop chose for its windows, where the interface draws their buttons.
    pub fn desktop(&self) -> Arc<DesktopChoices> {
        self.shared.desktop.choices()
    }

    /// Whether the system shows an alert, for a person alone or not. Under Windows the buttons have the
    /// words of the system, too little for what a person alone may choose. Under Linux, a program shows
    /// the others when the person chose it (`system_ui.os_dialog.linux_alert`).
    pub fn alert_available(&self, person_only: bool) -> bool {
        let chosen = || self.shared.values.load().os_dialog.linux_alert;
        self.available
            || (cfg!(windows) && !person_only)
            || (cfg!(target_os = "linux") && crate::alert::given_to_program(chosen(), person_only))
    }

    /// Whether the system is asked to show the notifications.
    pub fn notifications_available(&self) -> bool {
        self.available || cfg!(any(target_os = "linux", windows))
    }

    /// Whether the menus of the application are the system's: in its bar under macOS, behind an icon
    /// under Windows ([`SystemUi::app_menu_behind_icon`]).
    pub fn app_menu_available(&self) -> bool {
        self.available || self.app_menu_behind_icon()
    }

    /// Whether the menus of the application open from an icon the interface draws at the left of its
    /// header, over a part `WindowPart::WindowMenu`: the system has no bar of its own for them.
    pub fn app_menu_behind_icon(&self) -> bool {
        cfg!(windows)
    }

    /// Whether the menu of the right click is the system's.
    pub fn context_menu_available(&self) -> bool {
        self.available || cfg!(windows)
    }

    /// Whether surfaces are raised over the windows. Under Linux the session says it: X11 does, and
    /// Wayland does not ([`SystemUi::popup_inside_window`]); known once the loop of the windows runs, taken
    /// as so before.
    pub fn popup_available(&self) -> bool {
        self.available
            || cfg!(windows)
            || (cfg!(target_os = "linux") && self.windows.floats_children())
    }

    /// Whether the interface has to draw its lists and its choosers inside their window, which they never
    /// go past, and which none does yet: the system puts no window over another where it is asked (Wayland).
    pub fn popup_inside_window(&self) -> bool {
        cfg!(target_os = "linux") && !self.popup_available()
    }

    /// Whether this service serves: no more once the module is switched off, whose next start gives
    /// another.
    pub fn serves(&self) -> bool {
        !self.shared.stopping.load(Ordering::Acquire)
    }

    /// The windows whose headers it serves: what changes them, their full screen comprised.
    pub fn windows(&self) -> &WindowClient {
        &self.windows
    }

    /// The room a writer of parts is made with now (`system_ui.header.zones_max`, `.map_slots`):
    /// another room, and [`Self::part_writer`] is asked again.
    pub fn part_room(&self) -> [u32; t3dd_math::PAIR_PARTS] {
        let values = self.shared.values.load();
        [values.header.zones_max, values.header.map_slots]
    }

    /// Whether the buttons are put in the header (`system_ui.buttons.follow_header`).
    pub fn follows_header(&self) -> bool {
        self.shared.values.load().buttons.follow_header
    }

    /// How far a button may be from its place, in points (`system_ui.buttons.tolerance_pt`).
    pub fn tolerance_pt(&self) -> f64 {
        self.shared.values.load().buttons.tolerance_pt
    }

    /// The writer of the parts of the header of `window`: the one before it, if any, is read no
    /// more. Its maps are reserved now, out of the image.
    ///
    /// # Errors
    ///
    /// As [`SystemUi::set_row`], but for the row.
    pub fn part_writer(&self, window: WindowId) -> Result<WindowPartWriter, EngineError> {
        self.own(window)?;
        let values = self.shared.values.load();
        let sized = |count: u32| usize::try_from(count).unwrap_or(usize::MAX);
        let slots = NonZeroUsize::new(sized(values.header.map_slots)).unwrap_or(NonZeroUsize::MIN);
        let writer = WindowPartWriter::new(slots, sized(values.header.zones_max));
        self.shared.say_parts(window, Arc::clone(writer.cell()));
        Ok(writer)
    }

    /// Asks the three buttons of `window` centred in `row`, at the next turn of the main thread; or,
    /// with none, left where the system puts them. The row before.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`; `system_ui.buttons.row_invalid`;
    /// `system_ui.buttons.header_not_own`; the refusals of `WindowClient::window`.
    pub fn set_row(
        &self,
        window: WindowId,
        row: Option<SystemButtonsRow>,
    ) -> Result<Option<SystemButtonsRow>, EngineError> {
        self.checked_row(window, row)?;
        let before = self.shared.ask_row(window, row);
        if before != row {
            self.windows.wake_loop();
        }
        Ok(before)
    }

    /// The checks of [`SystemUi::set_row`], nothing asked.
    pub(crate) fn checked_row(
        &self,
        window: WindowId,
        row: Option<SystemButtonsRow>,
    ) -> Result<(), EngineError> {
        let holds = |at: f64| at.is_finite() && at >= 0.0;
        if let Some(row) = row
            && !(holds(row.top_pt)
                && holds(row.left_pt)
                && row.height_pt.is_finite()
                && row.height_pt > 0.0)
        {
            return Err(EngineError::new(
                codes::ROW_INVALID,
                t3dd_base::message!("the row of the buttons is not one";
                    hint = "give top_pt and left_pt from zero, height_pt above zero, in points"),
            ));
        }
        self.own(window)
    }

    /// Says whether the image of `window` lets what is under it through where it is transparent: what
    /// presents it knows. Not said, it does not. Under Windows, the buttons of the system are seen by
    /// that alone; elsewhere it changes nothing.
    ///
    /// # Errors
    ///
    /// Those of [`SystemUi::set_row`], its numbers aside.
    pub fn say_image_lets_through(&self, window: WindowId, lets: bool) -> Result<(), EngineError> {
        self.own(window)?;
        if self.shared.say_lets_through(window, lets) {
            self.windows.wake_loop();
        }
        Ok(())
    }

    /// Says whether the interface is written from right to left: the buttons it draws then change ends and
    /// order, as those of the other windows of the desktop do. A system that draws its own follows its own
    /// language.
    pub fn say_runs_right_to_left(&self, on: bool) {
        if self.shared.say_right_to_left(on) {
            self.windows.wake_loop();
        }
    }

    /// Whether the system has a menu for a window whose header is ours, which a press may open; `None` under
    /// Linux before such a window opened: its desktop is asked then.
    pub fn window_menu_available(&self) -> Option<bool> {
        if self.draws_buttons() {
            self.shared.window_menu()
        } else {
            Some(false)
        }
    }

    /// The buttons of `window`, as the main thread last left them; the system's before its first
    /// look, or for a window whose header is the system's.
    pub fn buttons(&self, window: WindowId) -> SystemButtonsState {
        self.shared.state(window).unwrap_or_default()
    }

    /// What the interface paints the band above the header with in full screen
    /// (`system_ui.full_screen.band_fill`).
    pub fn band_fill(&self) -> BandFill {
        self.shared.values.load().full_screen.band_fill
    }

    /// Whether `window` exists.
    pub(crate) fn known(&self, window: WindowId) -> Result<(), EngineError> {
        self.windows
            .window(window)
            .map(drop)
            .map_err(|error| error.0)
    }

    /// Whether the module still runs: refused once it was switched off.
    pub(crate) fn running(&self) -> Result<(), EngineError> {
        if self.serves() {
            return Ok(());
        }
        Err(EngineError::new(
            codes::UNAVAILABLE,
            t3dd_base::message!("the module system_ui was switched off since this was given";
                hint = "switch it on, then ask for its service again"),
        ))
    }

    /// Whether `what`, which this system serves when `here`, is served now.
    pub(crate) fn serving_where(&self, here: bool, what: &'static str) -> Result<(), EngineError> {
        if !here {
            return Err(EngineError::new(
                codes::UNAVAILABLE,
                t3dd_base::message!("{what} is not available on this system yet", what = what;
                    hint = "read system_ui.status: the interface shows its own meanwhile"),
            ));
        }
        self.running()
    }

    /// Whether the header of `window` is ours, on a system served.
    fn own(&self, window: WindowId) -> Result<(), EngineError> {
        self.serving_where(self.header_available(), "the header of the interface")?;
        let view = self.windows.window(window).map_err(|error| error.0)?;
        if view.header == WindowHeader::Own {
            return Ok(());
        }
        Err(EngineError::new(
            codes::HEADER_NOT_OWN,
            t3dd_base::message!("the header of this window is the system's";
                hint = "create the window with header own"),
        ))
    }
}
