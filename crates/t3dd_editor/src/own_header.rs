//! The header of the main window, which the editor draws, with the three buttons of the system on
//! its line: the module `system_ui` places them and drags the window; the editor says where its
//! line is, and by which parts of the header the window is dragged.
//!
//! The module runs in the host of the editor, over the loop of the module `window`
//! ([`crate::app::WINDOW`]), which tells it the moments, the pointer and the presses of the window.
//! The editor asks its service ([`MODULE`]), the line and the parts, and reads where the buttons
//! are. Switched on again, everything is asked again. Without the module, the buttons stay where
//! the system puts them.
//!
//! At rest it costs a comparison at each wait of the loop.

use std::ops::Deref;
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use t3dd_controls::widgets;
use t3dd_math::Rect;
use t3dd_platform::winit_backend::key_of;
use t3dd_platform::{
    DisplayKey, HeaderMoment, HeaderWindow, PublishOutcome, ReservedBand, SystemButtonsRow,
    WindowChange, WindowId, WindowMode, WindowPart, WindowPartWriter, WindowPartZone,
};
use t3dd_system_ui::{BandFill, ButtonsPlace, SystemButtonsState, SystemUi, SystemUiModule};
use winit::event::WindowEvent;
use winit::window::Window;

use crate::events_log::EventsLog;
use crate::theme;

/// Fixed (structure): the room of the parts of the header, reserved once.
const PARTS_ROOM: usize = 32;

/// The main window, lent to the module: borrowed for a call, or shared while the module holds it.
#[derive(Debug)]
pub(crate) struct MainWindow<W>(pub(crate) W);

impl<W: Deref<Target = Window>> HeaderWindow for MainWindow<W> {
    fn handle(&self) -> Option<raw_window_handle::WindowHandle<'_>> {
        use raw_window_handle::HasWindowHandle as _;
        self.0.window_handle().ok()
    }

    fn scale(&self) -> f64 {
        self.0.scale_factor()
    }

    fn full_screen(&self) -> bool {
        self.0.fullscreen().is_some()
    }

    fn maximized(&self) -> bool {
        self.0.is_maximized()
    }

    fn display(&self) -> Option<DisplayKey> {
        self.0.current_monitor().map(|monitor| key_of(&monitor))
    }
}

/// The row the buttons are centred in at `scale` pixels to the point, in points from the window's
/// top-left corner: the line of the content of the header, as the header lays it; the first
/// button `left` from the window's starting side, else as far as the line is from the top.
pub(crate) fn row(scale: f64, left: Option<f64>) -> SystemButtonsRow {
    let (air, line) = theme::header_line(scale);
    let top_pt = air as f64 / scale;
    SystemButtonsRow {
        top_pt,
        height_pt: line as f64 / scale,
        left_pt: left.unwrap_or(top_pt),
    }
}

/// `line` in the full screen of the system, whose buttons are not those of the window: moved by
/// `inset` points (`editor.chart.system_buttons_inset`), never past the corner of the window.
fn moved(line: SystemButtonsRow, inset: f64) -> SystemButtonsRow {
    SystemButtonsRow {
        top_pt: (line.top_pt + inset).max(0.0),
        left_pt: (line.left_pt + inset).max(0.0),
        ..line
    }
}

/// The margin the first button wants from the window's starting side once the buttons are at
/// `group_pt` (points), asked `row`: as much as the room over them, so that the corner is even;
/// `None` when it is so already, within `tolerance_pt`.
fn even_left(group_pt: Rect, row: &SystemButtonsRow, tolerance_pt: f64) -> Option<f64> {
    let over = group_pt.top;
    ((row.left_pt - over).abs() > tolerance_pt).then_some(over)
}

/// The moment of the header `event` of the main window is, if it is one: the system may then have
/// put the buttons back at its own place.
pub(crate) fn moment_of(event: &WindowEvent) -> Option<HeaderMoment> {
    match event {
        WindowEvent::Focused(false) => Some(HeaderMoment::FocusLost),
        WindowEvent::Resized(_)
        | WindowEvent::ScaleFactorChanged { .. }
        | WindowEvent::ThemeChanged(_)
        | WindowEvent::Focused(true) => Some(HeaderMoment::Changed),
        _ => None,
    }
}

/// The parts of the header `header`, all in pixels: the window is dragged by it but where a piece
/// of `pieces` lies. Written in `parts`, emptied first.
fn parts_of(
    header: widgets::Rect,
    pieces: impl Iterator<Item = widgets::Rect>,
    parts: &mut Vec<WindowPartZone>,
) {
    let zone = |part, rect: widgets::Rect| WindowPartZone {
        part,
        rect_px: Rect {
            left: rect.x as f64,
            top: rect.y as f64,
            width: rect.w as f64,
            height: rect.h as f64,
        },
    };
    parts.clear();
    parts.push(zone(WindowPart::Drag, header));
    parts.extend(pieces.map(|piece| zone(WindowPart::Content, piece)));
}

/// The service of the module `system_ui` of the host, as the module gives it at each start; it says
/// itself when it serves no more.
static GIVEN: ArcSwapOption<SystemUi> = ArcSwapOption::const_empty();

/// The module `system_ui` of the host of the editor: its service is read by the header.
pub(crate) static MODULE: SystemUiModule =
    SystemUiModule::new(|ui| GIVEN.store(Some(Arc::new(ui.clone()))));

/// The service that serves now, if one does.
pub(crate) fn service() -> Option<Arc<SystemUi>> {
    GIVEN.load_full().filter(|ui| ui.serves())
}

/// The service while it serves, and what was asked of it.
#[derive(Debug)]
struct Served {
    ui: Arc<SystemUi>,
    /// The main window, as the service names it.
    window: WindowId,
    /// The row last asked.
    row: Option<SystemButtonsRow>,
    /// The writer of the parts, and whether it holds those the header last gave.
    writer: Option<WindowPartWriter>,
    published: bool,
    /// The room the writer was made with (`system_ui.header.zones_max`, `.map_slots`).
    room: [u32; t3dd_math::PAIR_PARTS],
}

/// What the editor follows of its window: a change is painted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Seen {
    full_screen: bool,
    band: Option<ReservedBand>,
    fill: BandFill,
}

/// The header of the main window, kept with the module `system_ui`.
#[derive(Debug)]
pub(crate) struct OwnHeader {
    served: Option<Served>,
    /// The margin of the first button from the window's starting side, once read out of the full
    /// screen: the room over the buttons.
    left_pt: Option<f64>,
    /// The parts of the header as last laid, and the room the next ones are written in.
    parts: Vec<WindowPartZone>,
    next_parts: Vec<WindowPartZone>,
    seen: Seen,
    /// The buttons as last told in the journal.
    told: Option<SystemButtonsState>,
    /// The header took the press of the main button now down: its release goes to no one else.
    press_taken: bool,
}

impl OwnHeader {
    /// Nothing served yet: [`Self::serve`] starts it, once the module holds the window.
    pub(crate) fn new() -> Self {
        Self {
            served: None,
            left_pt: None,
            parts: Vec::with_capacity(PARTS_ROOM),
            next_parts: Vec::with_capacity(PARTS_ROOM),
            seen: Seen::default(),
            told: None,
            press_taken: false,
        }
    }

    /// Follows the service `given` for the window it names: another, and the row and the parts are
    /// asked again; none (the module switched off, the window not held), and nothing is asked. A new
    /// room for the parts takes a new writer.
    fn follow(&mut self, given: Option<(Arc<SystemUi>, WindowId)>) {
        let Some((ui, window)) = given else {
            self.served = None;
            // The system keeps the release of a press that dragged the window: not read any more, it
            // would take the next press from the editor.
            self.press_taken = false;
            return;
        };
        let room = ui.part_room();
        match self.served.as_mut() {
            Some(served) if Arc::ptr_eq(&served.ui, &ui) && served.window == window => {
                if served.room != room {
                    (served.writer, served.published, served.room) = (None, false, room);
                }
            }
            _ => {
                self.served = Some(Served {
                    ui,
                    window,
                    row: None,
                    writer: None,
                    published: false,
                    room,
                });
            }
        }
    }

    /// The row of the buttons in `window` now: the line of the header, moved in the full screen of
    /// the system.
    fn row_in(&self, window: &dyn HeaderWindow) -> SystemButtonsRow {
        let line = row(window.scale(), self.left_pt);
        if window.full_screen() {
            moved(line, theme::chart().system_buttons_inset)
        } else {
            line
        }
    }

    /// Asks the row of the buttons, when it is not the one asked last.
    pub(crate) fn ask_row(&mut self, window: &dyn HeaderWindow, events: &mut EventsLog) {
        let row = Some(self.row_in(window));
        let Some(served) = self.served.as_mut().filter(|served| served.row != row) else {
            return;
        };
        served.row = row;
        if let Err(refused) = served.ui.set_row(served.window, row) {
            events.fact(format_args!(
                "system buttons: row refused: {}",
                refused.code
            ));
        }
    }

    /// Says by which parts of the header at `header` the window is dragged: by it whole, but the
    /// `pieces` drawn in it. Told to the module only when they changed. No allocation once warm.
    pub(crate) fn lay(
        &mut self,
        header: widgets::Rect,
        pieces: impl Iterator<Item = widgets::Rect>,
        events: &mut EventsLog,
    ) {
        parts_of(header, pieces, &mut self.next_parts);
        if self.next_parts != self.parts {
            std::mem::swap(&mut self.parts, &mut self.next_parts);
            if let Some(served) = self.served.as_mut() {
                served.published = false;
            }
        }
        self.publish(events);
    }

    /// Gives the parts to the module when it does not hold them; more than it takes
    /// (`system_ui.header.zones_max`), and the header drags nothing: no control of it is lost.
    fn publish(&mut self, events: &mut EventsLog) {
        let Some(served) = self.served.as_mut().filter(|served| !served.published) else {
            return;
        };
        if served.writer.is_none() {
            served.writer = served.ui.part_writer(served.window).ok();
        }
        let Some(writer) = served.writer.as_mut() else {
            return;
        };
        served.published = match writer.publish(&self.parts) {
            PublishOutcome::Published => true,
            PublishOutcome::Deferred => false,
            PublishOutcome::Refused => {
                events.fact(format_args!(
                    "header: {} parts, more than system_ui.header.zones_max: it drags nothing",
                    self.parts.len()
                ));
                writer.publish(&[]) == PublishOutcome::Published
            }
        };
    }

    /// Whether a press at `at` drags the window while no service says it (no host, its modules off,
    /// the engine stopped): on the header, on none of its pieces.
    pub(crate) fn drags_alone(&self, at: (f64, f64)) -> bool {
        let lies = |part| {
            self.parts.iter().any(|zone| {
                let rect = &zone.rect_px;
                zone.part == part
                    && (rect.left..rect.left + rect.width).contains(&at.0)
                    && (rect.top..rect.top + rect.height).contains(&at.1)
            })
        };
        self.served.is_none() && lies(WindowPart::Drag) && !lies(WindowPart::Content)
    }

    /// The main button went down over the main window: whether the header took the press
    /// (`taken`), as the loop says it, which did what it asks.
    pub(crate) fn press(&mut self, taken: bool) {
        self.press_taken = taken;
    }

    /// Whether the header took the press now down.
    pub(crate) fn pressed(&self) -> bool {
        self.press_taken
    }

    /// The main button came up: whether the header had taken its press.
    pub(crate) fn released(&mut self) -> bool {
        std::mem::take(&mut self.press_taken)
    }

    /// Asks the window entered in the full screen of the system, or left out of it, of the module,
    /// which sees to the exit: kept during an entry, sent again while the system does not take it.
    /// Whether the module serves; else the window is to be asked.
    pub(crate) fn full_screen(&self, on: bool, events: &mut EventsLog) -> bool {
        let Some(served) = self.served.as_ref() else {
            return false;
        };
        let mode = if on {
            WindowMode::Borderless { display: None }
        } else {
            WindowMode::Windowed
        };
        let asked = served
            .ui
            .windows()
            .request_changes(served.window, &[WindowChange::Mode(mode)]);
        if let Err(refused) = &asked {
            events.fact(format_args!("full screen: not asked: {refused}"));
        }
        asked.is_ok()
    }

    /// A wait of the loop, the header served by the loop just before: what was asked is given to
    /// the service `given`, a change of the full screen followed. The corner of the buttons is made
    /// even once their place is read. Whether what the editor paints changed (the full screen, the
    /// band above the header and its paint).
    pub(crate) fn serve(
        &mut self,
        given: Option<(Arc<SystemUi>, WindowId)>,
        window: &dyn HeaderWindow,
        events: &mut EventsLog,
    ) -> bool {
        self.follow(given);
        self.ask_row(window, events);
        self.publish(events);
        if let Some(left) = self.uneven() {
            self.left_pt = Some(left);
            self.ask_row(window, events);
        }
        let buttons = self.buttons();
        if self.told != buttons {
            let unplaced = |said: Option<SystemButtonsState>| {
                said.is_some_and(|said| said.place == ButtonsPlace::Unplaced)
            };
            if unplaced(buttons) && !unplaced(self.told) {
                t3dd_base::say_error!(
                    "t3dd-editor: the system refuses the line of the header for the buttons of \
                     the window: they stay where it puts them"
                );
            }
            self.told = buttons;
            events.fact(format_args!("system buttons: {buttons:?}"));
        }
        let seen = Seen {
            full_screen: window.full_screen(),
            band: buttons.and_then(|buttons| buttons.top_band),
            fill: self.band_fill(),
        };
        std::mem::replace(&mut self.seen, seen) != seen
    }

    /// Whether the buttons are where the header wants them, or stay where the system puts them for
    /// good: the window can be shown.
    pub(crate) fn settled(&self) -> bool {
        self.uneven().is_none()
            && self.served.as_ref().is_some_and(|served| {
                !served.ui.follows_header()
                    || served.ui.buttons(served.window).place != ButtonsPlace::System
            })
    }

    /// The margin the first button wants, when the corner of the buttons on their line is not even.
    fn uneven(&self) -> Option<f64> {
        let buttons = self
            .buttons()
            .filter(|buttons| buttons.place == ButtonsPlace::Placed)?;
        let served = self.served.as_ref()?;
        even_left(buttons.rect_pt?, &served.row?, served.ui.tolerance_pt())
    }

    /// Where the buttons are; none while the module does not serve them.
    fn buttons(&self) -> Option<SystemButtonsState> {
        let served = self.served.as_ref()?;
        Some(served.ui.buttons(served.window))
    }

    /// The height in points of the band kept free above the header, as the module says it now: a new
    /// size of the window is drawn before the next [`Self::serve`]. Zero out of the full screen.
    pub(crate) fn band_pt(&self) -> f64 {
        let band = self.buttons().and_then(|buttons| buttons.top_band);
        band.map_or(0.0, |band| band.pt)
    }

    /// What that band is painted with (`system_ui.full_screen.band_fill`).
    pub(crate) fn band_fill(&self) -> BandFill {
        self.served
            .as_ref()
            .map_or(BandFill::default(), |served| served.ui.band_fill())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::hosted::tests::beside_the_conductor;
    use crate::engine_host::EngineHostLink;
    use crate::test_kit::until;

    /// A window no system holds: its scale, and whether it is in full screen. The calls to the
    /// system find no handle and do nothing; what the editor asks of the module is read back.
    struct Told {
        full_screen: bool,
    }

    /// Fixed (structure): the pixels to the point of the tests.
    const SCALE: f64 = 2.0;

    impl HeaderWindow for Told {
        fn handle(&self) -> Option<raw_window_handle::WindowHandle<'_>> {
            None
        }
        fn scale(&self) -> f64 {
            SCALE
        }
        fn full_screen(&self) -> bool {
            self.full_screen
        }
        fn maximized(&self) -> bool {
            false
        }
        fn display(&self) -> Option<DisplayKey> {
            None
        }
    }

    const WINDOW: Told = Told { full_screen: false };
    const FULL: Told = Told { full_screen: true };

    /// The header under the service of the module of a host, for the window it holds.
    struct Tried<'l> {
        link: &'l mut EngineHostLink,
        window: WindowId,
        header: OwnHeader,
        events: EventsLog,
    }

    /// What `act` tries of the header, in a host started with `more`.
    fn tried(more: &[&str], act: impl FnOnce(&mut Tried<'_>) + Send + 'static) {
        beside_the_conductor(more, |link, window| {
            let mut tried = Tried {
                link,
                window,
                header: OwnHeader::new(),
                events: EventsLog::off(),
            };
            tried.serve(&WINDOW);
            act(&mut tried);
        });
    }

    impl Tried<'_> {
        fn serve(&mut self, window: &Told) -> bool {
            let given = service().map(|ui| (ui, self.window));
            self.header.serve(given, window, &mut self.events)
        }

        /// The header laid with one piece drawn in it, then served.
        fn lay(&mut self, pieces: &[widgets::Rect]) {
            self.header
                .lay(HEADER, pieces.iter().copied(), &mut self.events);
            self.serve(&WINDOW);
        }

        /// The row the module holds.
        fn row_held(&self) -> Option<SystemButtonsRow> {
            let served = self.header.served.as_ref()?;
            let held = served.ui.set_row(served.window, None).ok()?;
            let _put_back = served.ui.set_row(served.window, held);
            held
        }

        /// The parts the module holds.
        fn parts_held(&self) -> Option<Vec<WindowPartZone>> {
            let writer = self.header.served.as_ref()?.writer.as_ref()?;
            Some(writer.cell().zones())
        }
    }

    /// Fixed (structure): the header of the tests and a control in it, in pixels.
    const HEADER: widgets::Rect = widgets::Rect {
        x: 0,
        y: 0,
        w: 2880,
        h: 88,
    };
    const CONTROL: widgets::Rect = widgets::Rect {
        x: 2700,
        y: 16,
        w: 56,
        h: 56,
    };

    /// The module on holds the line of the header and drags the window by the header, but by what
    /// is drawn in it. Fault caught: the row or the parts not given, a control that drags.
    #[test]
    fn the_module_holds_the_line_of_the_header_and_its_parts() {
        tried(&[], |tried| {
            tried.lay(&[CONTROL]);
            assert_eq!(tried.row_held(), Some(row(SCALE, None)));
            let served = tried.header.served.as_ref();
            let Some(writer) = served.and_then(|served| served.writer.as_ref()) else {
                panic!("the parts are given");
            };
            let part_at = |at| writer.cell().part_at(at);
            assert_eq!(part_at([1000.0, 40.0]), WindowPart::Drag);
            assert_eq!(part_at([2710.0, 40.0]), WindowPart::Content);
            assert_eq!(part_at([1000.0, 200.0]), WindowPart::Content);
        });
    }

    /// The module switched off then on again: the service, the line and the parts are asked again,
    /// with nothing laid again meanwhile; off, no part drags and the full screen is asked of the
    /// window. Fault caught: what was asked taken for held by the new service.
    #[test]
    fn the_module_on_again_is_asked_the_service_the_line_and_the_parts() {
        tried(&[], |tried| {
            tried.lay(&[CONTROL]);
            let (line, parts) = (tried.row_held(), tried.parts_held());
            let Some(kept) = service() else {
                panic!("the module is on");
            };
            let named = r#"{"name":"system_ui"}"#;
            let _off = tried.link.call("module.disable", named);
            assert!(until(|| service().is_none()), "switched off");
            assert_eq!(
                kept.set_row(tried.window, line)
                    .map_err(|refused| refused.code),
                Err(t3dd_system_ui::codes::UNAVAILABLE),
                "the service before serves no more"
            );
            tried.serve(&WINDOW);
            assert_eq!((tried.row_held(), tried.parts_held()), (None, None));
            assert!(!tried.header.full_screen(true, &mut tried.events));
            let _on = tried.link.call("module.enable", named);
            assert!(until(|| service().is_some()), "switched on");
            tried.serve(&WINDOW);
            assert!(line.is_some() && parts.is_some());
            assert_eq!((tried.row_held(), tried.parts_held()), (line, parts));
        });
    }

    /// Another room for the parts takes a new writer, which holds them again; too small a room,
    /// and the header drags nothing rather than by a control. Fault caught: the writer before
    /// kept, the parts of before kept in it.
    #[test]
    fn another_room_for_the_parts_is_taken_at_once() {
        tried(&["--set=system_ui.header.zones_max=4"], |tried| {
            tried.lay(&[CONTROL]);
            assert_eq!(tried.parts_held().map(|parts| parts.len()), Some(2));
            tried.lay(&[CONTROL; 6]);
            assert_eq!(tried.parts_held(), Some(Vec::new()), "nothing drags");
            let _wider = tried.link.call(
                "setting.set",
                r#"{"name":"system_ui.header.zones_max","value":"8"}"#,
            );
            let wider = || service().is_some_and(|ui| ui.part_room()[0] == 8);
            assert!(until(wider), "the module follows its settings");
            tried.serve(&WINDOW);
            assert_eq!(tried.parts_held().map(|parts| parts.len()), Some(7));
        });
    }

    /// In the full screen of the system the row asked is the line moved by the inset of the
    /// chart, never past the corner; out of it, the line again; each change is painted once.
    #[test]
    fn the_row_is_moved_in_the_full_screen_and_comes_back() {
        tried(&[], |tried| {
            let line = row(SCALE, None);
            assert!(tried.serve(&FULL), "the full screen is painted");
            let inset = theme::chart().system_buttons_inset;
            assert_eq!(tried.row_held(), Some(moved(line, inset)));
            assert!(!tried.serve(&FULL), "once");
            assert!(tried.serve(&WINDOW));
            assert_eq!(tried.row_held(), Some(line));
        });
        let line = row(SCALE, None);
        let corner = moved(line, -100.0);
        assert_eq!((corner.top_pt, corner.left_pt), (0.0, 0.0));
        assert_eq!(corner.height_pt, line.height_pt);
    }

    /// Without a service, the window is dragged by its header, but not by a piece drawn in it.
    /// Fault posed: the pieces not looked at → a press on a button of the header drags the window.
    #[test]
    fn the_header_drags_the_window_without_a_service() {
        let zone = |x, w| widgets::Rect { x, y: 0, w, h: 40 };
        let mut header = OwnHeader::new();
        assert!(!header.drags_alone((5.0, 5.0)), "nothing laid yet");
        header.lay(
            zone(0, 800),
            [zone(100, 50)].into_iter(),
            &mut EventsLog::off(),
        );
        let taken = [(5.0, 5.0), (120.0, 5.0), (5.0, 60.0)].map(|at| header.drags_alone(at));
        assert_eq!(taken, [true, false, false]);
    }

    /// The first button goes as far from the side as the buttons are from the top, once their
    /// place is read, and no more is asked within the tolerance.
    #[test]
    fn the_corner_of_the_buttons_is_even() {
        let line = row(SCALE, None);
        let group = |top| Rect {
            left: line.left_pt,
            top,
            width: 54.0,
            height: 14.0,
        };
        assert_eq!(even_left(group(15.0), &line, 0.5), Some(15.0));
        let even = row(SCALE, Some(15.0));
        assert_eq!(even_left(group(15.0), &even, 0.5), None);
        assert_eq!(even_left(group(15.4), &even, 0.5), None);
        assert_eq!((even.top_pt, even.height_pt), (line.top_pt, line.height_pt));
    }

    /// The release of a press the header took is its own, and that one alone. Fault caught: the
    /// release after a press passed kept from the editor.
    #[test]
    fn a_press_passed_leaves_its_release_to_the_editor() {
        let mut header = OwnHeader::new();
        header.press(false);
        assert_eq!((header.pressed(), header.released()), (false, false));
        header.press(true);
        assert_eq!((header.pressed(), header.released()), (true, true));
        assert!(!header.released(), "once");
    }

    /// The moments the system may have put the buttons back at its own place.
    #[test]
    fn each_change_the_system_lays_its_buttons_out_at_is_a_moment_of_the_header() {
        let size = winit::dpi::PhysicalSize::new(800, 600);
        for (event, moment) in [
            (WindowEvent::Resized(size), Some(HeaderMoment::Changed)),
            (
                WindowEvent::ThemeChanged(winit::window::Theme::Dark),
                Some(HeaderMoment::Changed),
            ),
            (WindowEvent::Focused(true), Some(HeaderMoment::Changed)),
            (WindowEvent::Focused(false), Some(HeaderMoment::FocusLost)),
            (WindowEvent::RedrawRequested, None),
            (WindowEvent::CloseRequested, None),
        ] {
            assert_eq!(moment_of(&event), moment, "{event:?}");
        }
    }

    /// At rest, a header laid the same allocates nothing.
    #[test]
    fn a_header_that_does_not_change_allocates_nothing() {
        tried(&[], |tried| {
            tried.lay(&[CONTROL]);
            tried.lay(&[CONTROL]);
            let counted = t3dd_base::test_support::allocations_of!(|| {
                for _ in 0..100_u32 {
                    tried.header.ask_row(&WINDOW, &mut tried.events);
                    tried.lay(&[CONTROL]);
                }
            });
            assert_eq!(counted, 0);
        });
    }
}
