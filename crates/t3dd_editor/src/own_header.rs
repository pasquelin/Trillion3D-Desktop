//! The header of the main window, which the editor draws, with the three buttons of the system on
//! its line: the module `system_ui` places them and drags the window; the editor says where its
//! line is, and by which parts of the header the window is dragged.
//!
//! The host of the editor declares its modules and runs none: the editor serves the header itself,
//! on its own loop ([`SoleHeader`]), under the settings and the switch
//! (`module.system_ui.initial_state`) the host resolves, as it opens the entry point of `link`.
//! Switched on again, everything is asked again: the service, the line, the parts.
//!
//! At rest it costs a comparison at each wait of the loop.

use std::time::{Duration, Instant};

use t3dd_base::Nanos;
use t3dd_controls::widgets;
use t3dd_math::Rect;
use t3dd_platform::{
    DisplayKey, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows, PublishOutcome,
    ReservedBand, SystemButtonsRow, WindowId, WindowPart, WindowPartWriter, WindowPartZone,
};
use t3dd_system_ui::{
    BandFill, ButtonsPlace, ButtonsSettings, FullScreenSettings, HeaderSettings, SoleHeader,
    SystemButtonsState,
};
use winit::event::WindowEvent;
use winit::platform::macos::MonitorHandleExtMacOS;
use winit::window::Window;

use crate::events_log::EventsLog;
use crate::theme;

/// The settings of the module, as the editor follows them.
pub(crate) type Settings<'s> = (
    &'s ButtonsSettings,
    &'s HeaderSettings,
    &'s FullScreenSettings,
);

/// Fixed (structure): the room of the parts of the header, reserved once.
const PARTS_ROOM: usize = 32;

/// The main window, lent to the module.
#[derive(Debug)]
pub(crate) struct MainWindow<'w>(pub(crate) &'w Window);

impl HeaderWindow for MainWindow<'_> {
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
        self.0
            .current_monitor()
            .map(|monitor| DisplayKey(u64::from(monitor.native_id())))
    }
}

/// The one window of the editor whose header is its own.
struct Sole<'w>(&'w dyn HeaderWindow);

impl HeaderWindows for Sole<'_> {
    fn window(&mut self, _: WindowId) -> Option<&dyn HeaderWindow> {
        Some(self.0)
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

/// The module while it is on: its service, and what was asked of it.
#[derive(Debug)]
struct Served {
    header: SoleHeader,
    /// The row last asked.
    row: Option<SystemButtonsRow>,
    /// The writer of the parts, and whether it holds those the header last gave.
    writer: Option<WindowPartWriter>,
    published: bool,
    /// The room the writer was made with (`system_ui.header.zones_max`, `.map_slots`).
    room: (u32, u32),
}

/// What the editor follows of its window: a change is painted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Seen {
    full_screen: bool,
    band: Option<ReservedBand>,
}

/// The header of the main window, kept with the module `system_ui`.
#[derive(Debug)]
pub(crate) struct OwnHeader {
    /// When the clock of the module starts.
    started: Instant,
    served: Option<Served>,
    /// The margin of the first button from the window's starting side, once read out of the full
    /// screen: the room over the buttons.
    left_pt: Option<f64>,
    /// How far a button may be from its place (`system_ui.buttons.tolerance_pt`).
    tolerance_pt: f64,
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
    /// Nothing served yet: [`Self::follow`] starts it. Its clock starts at `started`.
    pub(crate) fn new(started: Instant) -> Self {
        Self {
            started,
            served: None,
            left_pt: None,
            tolerance_pt: ButtonsSettings::TOLERANCE_PT_DEFAULT,
            parts: Vec::with_capacity(PARTS_ROOM),
            next_parts: Vec::with_capacity(PARTS_ROOM),
            seen: Seen::default(),
            told: None,
            press_taken: false,
        }
    }

    /// `now` by the clock of the module.
    fn nanos(&self, now: Instant) -> Nanos {
        let since = now.saturating_duration_since(self.started);
        Nanos(u64::try_from(since.as_nanos()).unwrap_or(u64::MAX))
    }

    /// Follows the switch of the module (`on`) and its settings: switched off, everything is given
    /// back to the system; switched on again, the service, the row and the parts are asked again;
    /// a new room for the parts takes a new writer.
    pub(crate) fn follow(
        &mut self,
        (on, settings): (bool, Settings<'_>),
        window: &dyn HeaderWindow,
        now: Instant,
        events: &mut EventsLog,
    ) {
        let nanos = self.nanos(now);
        self.tolerance_pt = settings.0.tolerance_pt;
        let room = (settings.1.zones_max, settings.1.map_slots);
        match (self.served.as_mut(), on) {
            (Some(served), true) => {
                served.header.follow(settings);
                if served.room != room {
                    (served.writer, served.published, served.room) = (None, false, room);
                }
            }
            (None, true) => {
                self.served = Some(Served {
                    header: SoleHeader::new(settings, window, nanos),
                    row: None,
                    writer: None,
                    published: false,
                    room,
                });
            }
            (_, false) => self.stop(window, now),
        }
        self.ask_row(window, events);
    }

    /// The module switched off, or the window about to close: everything given back to the system.
    pub(crate) fn stop(&mut self, window: &dyn HeaderWindow, now: Instant) {
        let nanos = self.nanos(now);
        if let Some(served) = self.served.take() {
            served.header.stop(&mut Sole(window), nanos);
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
        if let Err(refused) = served.header.ui().set_row(served.header.window(), row) {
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
            let window = served.header.window();
            served.writer = served.header.ui().part_writer(window).ok();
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

    /// A moment of `window` the system may have moved the buttons at.
    pub(crate) fn moment(
        &mut self,
        moment: HeaderMoment,
        window: &dyn HeaderWindow,
        now: Instant,
        events: &mut EventsLog,
    ) {
        let nanos = self.nanos(now);
        self.ask_row(window, events);
        if let Some(served) = self.served.as_mut() {
            let id = served.header.window();
            served.header.line().moment(id, moment, window, nanos);
        }
    }

    /// The pointer of the window at `at_px`, or out of it. A comparison but where it crosses the
    /// buttons in the full screen.
    pub(crate) fn pointer(&mut self, at_px: Option<(f64, f64)>, window: &dyn HeaderWindow) {
        if let Some(served) = self.served.as_mut() {
            let id = served.header.window();
            let at = at_px.map(|(x, y)| [x, y]);
            served.header.line().pointer(id, at, window);
        }
    }

    /// The main button went down where the pointer is: what the header asks of the window.
    pub(crate) fn pressed(&mut self, window: &dyn HeaderWindow) -> HeaderPress {
        let press = self.served.as_mut().map_or(HeaderPress::Passed, |served| {
            let id = served.header.window();
            served.header.line().pressed(id, window)
        });
        self.press_taken = press != HeaderPress::Passed;
        press
    }

    /// The main button came up: whether the header had taken its press.
    pub(crate) fn released(&mut self) -> bool {
        std::mem::take(&mut self.press_taken)
    }

    /// The exit from the full screen asked by a command: whether the module sees to it; else the
    /// window is to be asked.
    pub(crate) fn leave_full_screen(&mut self, window: &dyn HeaderWindow, now: Instant) -> bool {
        let nanos = self.nanos(now);
        self.served.as_mut().is_some_and(|served| {
            let id = served.header.window();
            served.header.line().leave_full_screen(id, window, nanos)
        })
    }

    /// A wait of the loop: what was asked is done, a change of the full screen followed, an exit
    /// sent looked at. The corner of the buttons is made even once their place is read. Whether
    /// what the editor paints changed (the full screen, the band above the header), or an exit was
    /// given up.
    pub(crate) fn serve(
        &mut self,
        window: &dyn HeaderWindow,
        now: Instant,
        events: &mut EventsLog,
    ) -> bool {
        let nanos = self.nanos(now);
        let full_screen = window.full_screen();
        if full_screen != self.seen.full_screen {
            self.ask_row(window, events);
        }
        self.publish(events);
        let mut given_up = None;
        if let Some(served) = self.served.as_mut() {
            served.header.line().serve(&mut Sole(window), nanos);
            given_up = served.header.take_given_up();
        }
        if let Some(sends) = given_up {
            events.fact(format_args!(
                "full screen exit: given up after {sends} sends"
            ));
        }
        if let Some(left) = self.uneven() {
            self.left_pt = Some(left);
            self.ask_row(window, events);
            if let Some(served) = self.served.as_mut() {
                served.header.line().serve(&mut Sole(window), nanos);
            }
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
            full_screen,
            band: buttons.and_then(|buttons| buttons.top_band),
        };
        std::mem::replace(&mut self.seen, seen) != seen || given_up.is_some()
    }

    /// The margin the first button wants, when the corner of the buttons on their line is not even.
    fn uneven(&self) -> Option<f64> {
        let buttons = self
            .buttons()
            .filter(|buttons| buttons.place == ButtonsPlace::Placed)?;
        let row = self.served.as_ref()?.row?;
        even_left(buttons.rect_pt?, &row, self.tolerance_pt)
    }

    /// Where the buttons are; none while the module is off.
    fn buttons(&self) -> Option<SystemButtonsState> {
        let header = &self.served.as_ref()?.header;
        Some(header.ui().buttons(header.window()))
    }

    /// When the loop must wake for the header, if it must.
    pub(crate) fn due(&mut self) -> Option<Instant> {
        let due = self.served.as_mut()?.header.line().due()?;
        Some(self.started + Duration::from_nanos(due.0))
    }

    /// The height in points of the band kept free above the header: zero out of the full screen.
    pub(crate) fn band_pt(&self) -> f64 {
        self.seen.band.map_or(0.0, |band| band.pt)
    }

    /// What that band is painted with (`system_ui.full_screen.band_fill`).
    pub(crate) fn band_fill(&self) -> BandFill {
        self.served
            .as_ref()
            .map_or(BandFill::default(), |served| served.header.ui().band_fill())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// The settings of the module, a clock the test moves, and the header under them.
    struct Tried {
        settings: (ButtonsSettings, HeaderSettings, FullScreenSettings),
        now: Instant,
        header: OwnHeader,
        events: EventsLog,
    }

    impl Tried {
        fn new() -> Self {
            let now = Instant::now();
            let mut tried = Self {
                settings: Default::default(),
                now,
                header: OwnHeader::new(now),
                events: EventsLog::off(),
            };
            tried.switch(true);
            tried
        }

        /// The module on or off, under the settings as they are.
        fn switch(&mut self, on: bool) {
            let (buttons, header, full_screen) = &self.settings;
            self.header.follow(
                (on, (buttons, header, full_screen)),
                &WINDOW,
                self.now,
                &mut self.events,
            );
        }

        fn serve(&mut self, window: &Told) -> bool {
            self.header.serve(window, self.now, &mut self.events)
        }

        /// The header laid with one piece drawn in it, then served.
        fn lay(&mut self, pieces: &[widgets::Rect]) {
            self.header
                .lay(HEADER, pieces.iter().copied(), &mut self.events);
            self.serve(&WINDOW);
        }

        /// The row the module holds.
        fn row_held(&self) -> Option<SystemButtonsRow> {
            let header = &self.header.served.as_ref()?.header;
            let ui = header.ui();
            let held = ui.set_row(header.window(), None).ok()?;
            let _put_back = ui.set_row(header.window(), held);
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

    fn parts_at(parts: &[WindowPartZone], at: [f64; 2]) -> WindowPart {
        parts
            .iter()
            .rev()
            .find(|zone| zone.rect_px.contains(at))
            .map_or(WindowPart::Content, |zone| zone.part)
    }

    /// The module on holds the line of the header and drags the window by the header, but by what
    /// is drawn in it. Fault caught: the row or the parts not given, a control that drags.
    #[test]
    fn the_module_holds_the_line_of_the_header_and_its_parts() {
        let mut tried = Tried::new();
        tried.lay(&[CONTROL]);
        assert_eq!(tried.row_held(), Some(row(SCALE, None)));
        let Some(parts) = tried.parts_held() else {
            panic!("the parts are given");
        };
        assert_eq!(parts_at(&parts, [1000.0, 40.0]), WindowPart::Drag);
        assert_eq!(parts_at(&parts, [2710.0, 40.0]), WindowPart::Content);
        assert_eq!(parts_at(&parts, [1000.0, 200.0]), WindowPart::Content);
    }

    /// The module switched off then on again: the service, the line and the parts are asked again,
    /// with nothing laid again meanwhile; off, no part drags and the loop is not woken. Fault
    /// caught: what was asked taken for held by the new service.
    #[test]
    fn the_module_on_again_is_asked_the_service_the_line_and_the_parts() {
        let mut tried = Tried::new();
        tried.lay(&[CONTROL]);
        let (line, parts) = (tried.row_held(), tried.parts_held());
        let kept = tried
            .header
            .served
            .as_ref()
            .map(|served| (served.header.ui().clone(), served.header.window()));
        let Some((kept, window)) = kept else {
            panic!("the module is on");
        };
        tried.now += Duration::from_secs(1);
        tried.switch(false);
        assert_eq!(
            kept.set_row(window, line).map_err(|refused| refused.code),
            Err(t3dd_system_ui::codes::UNAVAILABLE),
            "the service before serves no more"
        );
        tried.serve(&WINDOW);
        assert_eq!((tried.row_held(), tried.parts_held()), (None, None));
        assert_eq!(tried.header.pressed(&WINDOW), HeaderPress::Passed);
        assert_eq!(tried.header.due(), None);
        tried.now += Duration::from_secs(1);
        tried.switch(true);
        tried.serve(&WINDOW);
        assert!(line.is_some() && parts.is_some());
        assert_eq!((tried.row_held(), tried.parts_held()), (line, parts));
    }

    /// Another room for the parts takes a new writer, which holds them again; too small a room,
    /// and the header drags nothing rather than by a control. Fault caught: the writer before
    /// kept, the parts of before kept in it.
    #[test]
    fn another_room_for_the_parts_is_taken_at_once() {
        let mut tried = Tried::new();
        tried.settings.1.zones_max = 4;
        tried.switch(true);
        tried.lay(&[CONTROL]);
        assert_eq!(tried.parts_held().map(|parts| parts.len()), Some(2));
        tried.lay(&[CONTROL; 6]);
        assert_eq!(tried.parts_held(), Some(Vec::new()), "nothing drags");
        tried.settings.1.zones_max = 8;
        tried.switch(true);
        tried.serve(&WINDOW);
        assert_eq!(tried.parts_held().map(|parts| parts.len()), Some(7));
    }

    /// In the full screen of the system the row asked is the line moved by the inset of the
    /// chart, never past the corner; out of it, the line again; each change is painted once.
    #[test]
    fn the_row_is_moved_in_the_full_screen_and_comes_back() {
        let mut tried = Tried::new();
        tried.serve(&WINDOW);
        let line = row(SCALE, None);
        assert!(tried.serve(&FULL), "the full screen is painted");
        let inset = theme::chart().system_buttons_inset;
        assert_eq!(tried.row_held(), Some(moved(line, inset)));
        assert!(!tried.serve(&FULL), "once");
        assert!(tried.serve(&WINDOW));
        assert_eq!(tried.row_held(), Some(line));
        let corner = moved(line, -100.0);
        assert_eq!((corner.top_pt, corner.left_pt), (0.0, 0.0));
        assert_eq!(corner.height_pt, line.height_pt);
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

    /// The release of a press the header took is its own, and that one alone.
    #[test]
    fn a_press_passed_leaves_its_release_to_the_editor() {
        let mut tried = Tried::new();
        tried.lay(&[CONTROL]);
        let press = |tried: &mut Tried, at| {
            tried.header.pointer(Some(at), &WINDOW);
            let press = tried.header.pressed(&WINDOW);
            (press == HeaderPress::Passed, tried.header.released())
        };
        assert_eq!(press(&mut tried, (2710.0, 40.0)), (true, false));
        // No press is being received from the system: taken, the window left where it is.
        assert_eq!(press(&mut tried, (1000.0, 40.0)), (false, true));
        assert!(!tried.header.released(), "once");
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

    /// At rest, a move of the pointer and a header laid the same allocate nothing.
    #[test]
    fn a_header_that_does_not_change_allocates_nothing() {
        let mut tried = Tried::new();
        tried.lay(&[CONTROL]);
        tried.lay(&[CONTROL]);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for step in 0..100_u32 {
                tried.header.pointer(Some((f64::from(step), 40.0)), &WINDOW);
                tried.header.ask_row(&WINDOW, &mut tried.events);
                tried.lay(&[CONTROL]);
            }
        });
        assert_eq!(counted, 0);
    }
}
