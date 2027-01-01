//! The line of the headers whose buttons the interface draws. It holds, for each window, which button
//! is under the pointer and which is pressed, and asks of the loop what a press means: a button acts
//! as it comes up over itself; an edge resizes and a drag part moves as the button goes down, for the
//! manager of the windows takes the pointer from there.
//!
//! Where the system draws its own buttons in our header ([`SystemCaption`]), the line asks it to when
//! the setting and the window let it, and serves the rest of the header all the same.
//!
//! No call to a system here: the same line serves every system that leaves its buttons to us.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{NanoDuration, Nanos};
use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_platform::{
    CursorIcon, DrawnButtonSize, EdgeBand, HeaderLine, HeaderMoment, HeaderPress, HeaderWindow,
    HeaderWindows, WindowButton, WindowEdge, WindowError, WindowId, WindowPart, edge_at,
    placed_buttons,
};

use super::caption::{SystemCaption, SystemHabits};
use crate::popup::PopupShared;
use crate::settings::{ButtonsDrawnBy, HeaderClick, Values};
use crate::state::{ButtonsPlace, DrawnButtons, InterfaceBecause, Shared, SystemButtonsState};

/// What tells the other threads that the buttons of a window changed.
pub(crate) type Tell = Box<dyn Fn(WindowId)>;

/// What starts the following of the desktop, at the first turn of the loop.
pub(crate) type FollowDesktop = Box<dyn FnOnce()>;

/// What gives the instant of a press.
pub(crate) type Clock = Box<dyn Fn() -> Nanos>;

/// One window served.
struct Served {
    id: WindowId,
    pointer_px: Option<[f64; PAIR_PARTS]>,
    /// The button that went down and did not come up yet.
    pressed: Option<WindowButton>,
    /// The edge under the pointer, whether a press pulls it or not.
    near_edge: Option<WindowEdge>,
    /// The same, when a press pulls it.
    edge: Option<WindowEdge>,
    /// Whether the window is maximised, as last read: under X11 each read waits for the server, so a
    /// move of the pointer reads it only as it comes to a button or to an edge.
    maximized: bool,
    /// Whether the window is in full screen, read at the same time: each read copies the description
    /// of the display.
    full_screen: bool,
    /// The size of the window as last told, in pixels.
    size_px: Option<[u32; PAIR_PARTS]>,
    /// The place of the window on the screen as last told, in pixels.
    place_px: [i32; PAIR_PARTS],
    /// The last press on a part that drags, while a second may follow.
    first_press: Option<FirstPress>,
    /// The press held on a part that drags: the system drags the window only once the pointer went
    /// further than between two clicks.
    held: Option<HeldPress>,
    /// Who draws the buttons: the system, there in pixels of the window, or the interface, and why.
    by: Result<Rect, InterfaceBecause>,
    said: Option<SystemButtonsState>,
    /// What the system says of the hand of the person, as last read.
    habits: Option<SystemHabits>,
    /// Whether what presses the window is a finger or a pen.
    finger: bool,
}

/// A press on a part that drags.
struct FirstPress {
    at: Nanos,
    /// In points of the window.
    place_pt: [f64; PAIR_PARTS],
    /// Where the window was: it follows the pointer from there on.
    window_px: [i32; PAIR_PARTS],
}

/// A press on a part that drags, the button still down.
struct HeldPress {
    /// The point of the window it took, in pixels.
    at_px: [f64; PAIR_PARTS],
    /// When the window was first put back under the pointer that pulls it.
    pulled_since: Option<Nanos>,
}

impl Served {
    /// Reads again what a question to the system says.
    fn read(&mut self, window: &dyn HeaderWindow) {
        self.maximized = window.maximized();
        self.full_screen = window.full_screen();
    }

    /// The buttons of `window` now.
    fn buttons(
        &self,
        window: &dyn HeaderWindow,
        shared: &Shared,
        values: &Values,
    ) -> SystemButtonsState {
        let scale = window.scale();
        let bare = SystemButtonsState {
            place: ButtonsPlace::NoButtons,
            scale,
            ..SystemButtonsState::default()
        };
        let (Some(row), Some(size)) = (shared.row(self.id), window.size_px()) else {
            return bare;
        };
        let placed = if self.full_screen {
            ButtonsPlace::FullScreen
        } else {
            ButtonsPlace::Placed
        };
        let because = match self.by {
            Ok(there) => {
                return SystemButtonsState {
                    place: placed,
                    rect_pt: Some(Rect::of(there.parts().map(|part| part / scale))),
                    ..bare
                };
            }
            Err(because) => because,
        };
        let desktop = shared.desktop.choices();
        let sides = DrawnButtonSize {
            button_pt: values.buttons.drawn_size_pt,
            gap_pt: values.buttons.drawn_gap_pt,
        };
        let width_pt = f64::from(size[0]) / scale;
        let mut layout = desktop.layout_used(values);
        if shared.runs_right_to_left() {
            layout = layout.mirrored();
        }
        for button in WindowButton::ALL {
            // In full screen, this button leaves it.
            let leaves = button == WindowButton::Maximize && self.full_screen;
            let sized = button != WindowButton::Maximize || window.resizable();
            if !(leaves || sized && window.allows(button)) {
                layout = layout.without(button);
            }
        }
        let mut drawn = DrawnButtons {
            buttons: placed_buttons(&layout, &row, sides, width_pt),
            hovered: None,
            pressed: self.pressed,
            focused: window.focused(),
            restores: self.maximized || self.full_screen,
            dark: desktop.dark.or_else(|| window.dark()),
        };
        drawn.hovered = self
            .pointer_px
            .and_then(|at| drawn.button_at(points(at, scale)));
        if drawn.buttons[0].is_none() {
            return bare;
        }
        SystemButtonsState {
            place: placed,
            rect_pt: drawn.whole_group(),
            drawn: Some(drawn),
            interface_because: Some(because),
            ..bare
        }
    }

    /// The height of the header the system draws its buttons in, in pixels; or why it is not asked to.
    fn system_header(
        &self,
        window: &dyn HeaderWindow,
        shared: &Shared,
        values: &Values,
    ) -> Result<u32, InterfaceBecause> {
        if values.buttons.drawn_by == ButtonsDrawnBy::Interface {
            return Err(InterfaceBecause::Chosen);
        }
        if self.full_screen {
            return Err(InterfaceBecause::FullScreen);
        }
        if !shared.lets_through(self.id) {
            return Err(InterfaceBecause::ImageOpaque);
        }
        let row = shared.row(self.id).ok_or(InterfaceBecause::SystemRefused)?;
        let bottom_px = (row.top_pt + row.height_pt) * window.scale();
        // The cast stops at the ends of the numbers of 32 bits.
        Ok(bottom_px.round() as u32)
    }

    /// Where the button of ours that maximises is, in pixels: none in full screen, which it leaves.
    fn maximize_px(&self) -> Option<Rect> {
        let said = self.said?;
        let drawn = said.drawn.filter(|_| !self.full_screen)?;
        let mut buttons = drawn.buttons.iter().flatten();
        let one = buttons.find(|one| one.button == WindowButton::Maximize)?;
        let parts = one.rect_pt.parts();
        Some(Rect::of(parts.map(|part| part * said.scale)))
    }

    /// The button under the pointer.
    fn hovered(&self) -> Option<WindowButton> {
        self.said?.drawn?.hovered
    }

    /// The part of the header under the pointer.
    fn part(&self, shared: &Shared) -> WindowPart {
        self.pointer_px
            .map_or(WindowPart::Content, |at| shared.part_at(self.id, at))
    }

    /// The edge under the pointer: none over a button.
    fn near_edge(&self, window: &dyn HeaderWindow, values: &Values) -> Option<WindowEdge> {
        if self.hovered().is_some() {
            return None;
        }
        let scale = window.scale();
        edge_at(
            points(self.pointer_px?, scale),
            points(window.size_px()?.map(f64::from), scale),
            EdgeBand {
                border_pt: self
                    .habits_used(values)
                    .map_or(values.header.resize_border_pt, |habits| habits.border_pt),
                corner_pt: values.header.resize_corner_pt,
            },
        )
    }

    /// What the system says of the hand of the person, where it is followed.
    fn habits_used(&self, values: &Values) -> Option<SystemHabits> {
        self.habits.filter(|_| values.header.follow_system)
    }

    /// The edge a press would pull: none where the window takes the screen, its size is fixed, a list is
    /// raised (`listed`), which that press closes, or a finger presses, which the system resizes nothing
    /// by.
    fn pulled_edge(&self, window: &dyn HeaderWindow, listed: bool) -> Option<WindowEdge> {
        let free =
            !self.maximized && !self.full_screen && !listed && !self.finger && window.resizable();
        self.near_edge.filter(|_| free)
    }

    /// The longest time between the two presses of a double click, in milliseconds.
    fn double_click_ms(&self, values: &Values) -> u32 {
        self.habits_used(values)
            .map_or(values.header.double_click_ms, |habits| {
                habits.double_click_ms
            })
    }

    /// What a click on a part that drags asks, `click` being what it does.
    fn clicked(&self, click: HeaderClick, window: &dyn HeaderWindow) -> HeaderPress {
        match click {
            // Its place and its size are the screen's.
            HeaderClick::Maximize
                if window.resizable()
                    && window.allows(WindowButton::Maximize)
                    && !self.full_screen =>
            {
                HeaderPress::ToggleMaximized
            }
            HeaderClick::Minimize if window.allows(WindowButton::Minimize) => HeaderPress::Minimize,
            HeaderClick::Lower => HeaderPress::Lower,
            HeaderClick::WindowMenu => HeaderPress::WindowMenu,
            // `System` is said before, by the desktop or by what it falls back to.
            HeaderClick::System
            | HeaderClick::Maximize
            | HeaderClick::Minimize
            | HeaderClick::None => HeaderPress::Taken,
        }
    }

    /// Whether a press at `now`, on a part that drags, is the second of a double click.
    fn second_press(&mut self, now: Nanos, scale: f64, values: &Values) -> bool {
        let Some(at) = self.pointer_px.map(|at| points(at, scale)) else {
            return false;
        };
        let within = NanoDuration::from_millis(u64::from(self.double_click_ms(values)));
        let near = |gone_pt| within_a_double_click(gone_pt, values);
        let window_px = self.place_px.map(f64::from);
        let second = self.first_press.take().is_some_and(|first| {
            // Thrown aside between the two, the window kept the pointer at the same place of itself.
            let then = first.window_px.map(f64::from);
            let moved = [window_px[0] - then[0], window_px[1] - then[1]];
            let there = first.place_pt;
            near(points(moved, scale))
                && now.0.saturating_sub(first.at.0) <= within.0
                && near([at[0] - there[0], at[1] - there[1]])
        });
        if !second {
            self.first_press = Some(FirstPress {
                at: now,
                place_pt: at,
                window_px: self.place_px,
            });
        }
        second
    }

    /// What the press held asks at `now`, the pointer said: the drag of the window, once it went further
    /// than between two clicks. A drag asked at the press gives the pointer to the manager of the
    /// windows, which may take it after the button came up, and keep the second press of a double click.
    ///
    /// The window is first put back under the point it is held by. A manager that does it some time
    /// later is waited for: a drag asked meanwhile would keep the distance it was behind.
    fn pulled(&mut self, window: &dyn HeaderWindow, now: Nanos, values: &Values) -> HeaderPress {
        let double_click_ms = self.double_click_ms(values);
        let Some((held, at)) = self.held.as_mut().zip(self.pointer_px) else {
            return HeaderPress::Passed;
        };
        let gone = [at[0] - held.at_px[0], at[1] - held.at_px[1]];
        let near = within_a_double_click(points(gone, window.scale()), values);
        if near && held.pulled_since.is_none() {
            return HeaderPress::Passed;
        }
        self.first_press = None;
        // The casts stop at the ends of the numbers of 32 bits.
        let whole = |px: [f64; PAIR_PARTS]| px.map(|part| part.round() as i32);
        let behind = |[x, y]: [i32; PAIR_PARTS], [left, top]: [i32; PAIR_PARTS]| {
            [left.saturating_add(x), top.saturating_add(y)]
        };
        if self.finger {
            // The system drags with the mouse alone: the window is put under the finger, move after move.
            // One maximised stays: its place is the screen's.
            held.pulled_since.get_or_insert(now);
            if self.maximized {
                return HeaderPress::Passed;
            }
            // The place of the finger is counted from where the window is now, which the system tells
            // later: both are read together where it lets them be (X11, where the pointer follows the
            // finger); elsewhere a place asked is taken at once.
            let under = if let Some([[x, y], corner]) = window.pointer_and_corner_px() {
                let from = whole(held.at_px);
                behind([x - from[0], y - from[1]], corner)
            } else {
                behind(whole(gone), self.place_px)
            };
            self.place_px = under;
            return HeaderPress::MoveTo(under);
        }
        let asked = if self.maximized {
            // Its place is the screen's: the manager gives the window its size back as it leaves it.
            HeaderPress::Drag
        } else if let Some([[x, y], corner]) = window.pointer_and_corner_px() {
            let from = whole(held.at_px);
            let gone = [x - from[0], y - from[1]];
            let since = *held.pulled_since.get_or_insert(now);
            // One that does not move it in the time of a double click drags it from where it is.
            let waited = NanoDuration::from_millis(u64::from(double_click_ms));
            if gone != [0; PAIR_PARTS] && now.0.saturating_sub(since.0) <= waited.0 {
                return HeaderPress::MoveTo(behind(gone, corner));
            }
            HeaderPress::Drag
        } else {
            HeaderPress::DragFrom(behind(whole(gone), self.place_px))
        };
        self.held = None;
        asked
    }
}

/// Whether the pointer, gone by `[x, y]` points, is still where a double click may be.
fn within_a_double_click([x, y]: [f64; PAIR_PARTS], values: &Values) -> bool {
    x.hypot(y) <= values.header.double_click_distance_pt
}

/// The line of the headers whose buttons are drawn.
pub(crate) struct DrawnLine {
    shared: Arc<Shared>,
    tell: Tell,
    follow_desktop: Option<FollowDesktop>,
    clock: Clock,
    /// The buttons of the system, where it draws some in a header of ours.
    caption: Option<Box<dyn SystemCaption>>,
    /// The surfaces raised over the windows.
    popups: Option<Arc<PopupShared>>,
    windows: Vec<Served>,
    ended: bool,
}

impl DrawnLine {
    pub(crate) fn new(
        shared: Arc<Shared>,
        tell: Tell,
        follow_desktop: FollowDesktop,
        clock: Clock,
    ) -> Self {
        Self {
            shared,
            tell,
            follow_desktop: Some(follow_desktop),
            clock,
            caption: None,
            popups: None,
            windows: Vec::new(),
            ended: false,
        }
    }

    /// The same line, under the surfaces `popups`: while a list is raised, no edge is pulled.
    pub(crate) fn under(mut self, popups: Arc<PopupShared>) -> Self {
        self.popups = Some(popups);
        self
    }

    /// Whether a list is raised.
    fn listed(&self) -> bool {
        self.popups
            .as_ref()
            .is_some_and(|popups| popups.any_light())
    }

    /// The same line, on a system that draws the buttons itself where it may, by `caption`.
    #[cfg(any(windows, test))]
    pub(crate) fn over(mut self, caption: Box<dyn SystemCaption>) -> Self {
        self.caption = Some(caption);
        self
    }

    /// Gives `act` the window `id`, then says what changed of its buttons.
    fn with<R>(
        &mut self,
        id: WindowId,
        window: &dyn HeaderWindow,
        act: impl FnOnce(&mut Served, &Shared, &Values) -> R,
    ) -> Option<R> {
        let listed = self.listed();
        let one = self.windows.iter_mut().find(|one| one.id == id)?;
        let values = self.shared.values.load();
        let done = act(one, &self.shared, &values);
        look(one, window, &self.shared, &values, &self.tell);
        one.edge = one.pulled_edge(window, listed);
        Some(done)
    }

    /// The button and the edge under the pointer of the window `id`.
    fn under_pointer(&self, id: WindowId) -> Option<(Option<WindowButton>, Option<WindowEdge>)> {
        let one = self.windows.iter().find(|one| one.id == id)?;
        Some((one.hovered(), one.near_edge))
    }
}

/// `parts_px` in points, at `scale` pixels to the point.
fn points(parts_px: [f64; PAIR_PARTS], scale: f64) -> [f64; PAIR_PARTS] {
    parts_px.map(|part| part / scale)
}

/// Asks the system to draw the buttons of `one`, or to leave them to the interface, as the setting, the
/// window and its image let it now; then reads them again ([`look`]).
fn settle(
    one: &mut Served,
    window: &dyn HeaderWindow,
    shared: &Shared,
    values: &Values,
    tell: &Tell,
    caption: Option<&mut (dyn SystemCaption + 'static)>,
) {
    let Some(caption) = caption else {
        look(one, window, shared, values, tell);
        return;
    };
    one.by = one
        .system_header(window, shared, values)
        .and_then(|header_px| {
            let there = caption.draw(one.id, window, header_px);
            there.ok_or(InterfaceBecause::SystemRefused)
        });
    if one.by.is_ok() {
        // Its buttons answer their presses themselves.
        one.pressed = None;
    }
    look(one, window, shared, values, tell);
    if one.by.is_err() {
        caption.leave(one.id, window, one.maximize_px());
    }
}

/// Reads the buttons of `one` again, and says them to the other threads when they changed.
fn look(
    one: &mut Served,
    window: &dyn HeaderWindow,
    shared: &Shared,
    values: &Values,
    tell: &Tell,
) {
    let state = one.buttons(window, shared, values);
    if one.said != Some(state) {
        one.said = Some(state);
        shared.say_state(one.id, state);
        tell(one.id);
    }
    one.near_edge = one.near_edge(window, values);
}

impl HeaderLine for DrawnLine {
    fn draws_buttons(&self) -> bool {
        true
    }

    fn placed(&mut self, id: WindowId, position_px: [i32; PAIR_PARTS]) {
        if let Some(one) = self.windows.iter_mut().find(|one| one.id == id) {
            one.place_px = position_px;
        }
    }

    fn moment(
        &mut self,
        id: WindowId,
        moment: HeaderMoment,
        window: &dyn HeaderWindow,
        _now: Nanos,
    ) {
        let _zone = t3dd_profiling::cpu_zone!("system_ui.header.moment");
        match moment {
            HeaderMoment::Opened if !self.windows.iter().any(|one| one.id == id) => {
                self.windows.push(Served {
                    id,
                    pointer_px: None,
                    pressed: None,
                    near_edge: None,
                    edge: None,
                    maximized: false,
                    full_screen: false,
                    size_px: None,
                    place_px: [0; PAIR_PARTS],
                    first_press: None,
                    held: None,
                    by: Err(InterfaceBecause::SystemHasNone),
                    said: None,
                    habits: None,
                    finger: false,
                });
            }
            HeaderMoment::Closing => {
                self.windows.retain(|one| one.id != id);
                if let Some(caption) = &mut self.caption {
                    caption.forget(id);
                }
                self.shared.forget(id);
                return;
            }
            _ => {}
        }
        if moment == HeaderMoment::Opened {
            self.shared.say_window_menu(window.has_menu());
        }
        let listed = self.listed();
        let habits = self
            .caption
            .as_ref()
            .and_then(|caption| caption.habits(window));
        let Some(one) = self.windows.iter_mut().find(|one| one.id == id) else {
            return;
        };
        one.habits = habits;
        one.read(window);
        let size_px = window.size_px();
        if core::mem::replace(&mut one.size_px, size_px) != size_px {
            // The place last said is one of the window as it was: nothing is under the pointer until it
            // is said again.
            (one.pointer_px, one.held) = (None, None);
        }
        if moment == HeaderMoment::FocusLost {
            // The first press of a double click stays: under X11, a manager may take the focus for as
            // long as the button is down.
            (one.pressed, one.held) = (None, None);
        }
        let values = self.shared.values.load();
        let caption = self.caption.as_deref_mut();
        settle(one, window, &self.shared, &values, &self.tell, caption);
        one.edge = one.pulled_edge(window, listed);
    }

    fn pointer(
        &mut self,
        id: WindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
        window: &dyn HeaderWindow,
    ) -> HeaderPress {
        let now = (self.clock)();
        let before = self.under_pointer(id);
        let asked = self.with(id, window, |one, _, values| {
            one.pointer_px = at_px;
            one.pulled(window, now, values)
        });
        let over = self.under_pointer(id);
        if over != before && over.is_some_and(|(button, edge)| button.is_some() || edge.is_some()) {
            self.with(id, window, |one, _, _| one.read(window));
        }
        asked.unwrap_or(HeaderPress::Passed)
    }

    fn pressed(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        let now = (self.clock)();
        let listed = self.listed();
        self.with(id, window, |one, shared, values| {
            (one.pressed, one.held) = (one.hovered(), None);
            if one.pressed.is_some() {
                return HeaderPress::Taken;
            }
            if one.near_edge.is_some() {
                one.read(window);
            }
            if let Some(edge) = one.pulled_edge(window, listed) {
                return HeaderPress::Resize(edge);
            }
            match one.part(shared) {
                WindowPart::Content => HeaderPress::Passed,
                WindowPart::WindowMenu => HeaderPress::WindowMenu,
                // Its place and its size are the screen's.
                WindowPart::Drag if one.full_screen => HeaderPress::Taken,
                WindowPart::Drag => {
                    let second = one.second_press(now, window.scale(), values);
                    let asked = if second {
                        let double = shared.desktop.choices().double_click_used(values);
                        one.clicked(double, window)
                    } else {
                        HeaderPress::Taken
                    };
                    if asked == HeaderPress::Taken {
                        one.held = one.pointer_px.map(|at_px| HeldPress {
                            at_px,
                            pulled_since: None,
                        });
                    }
                    asked
                }
            }
        })
        .unwrap_or(HeaderPress::Passed)
    }

    fn released(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        self.with(id, window, |one, _, _| {
            one.held = None;
            let pressed = one.pressed.take();
            if pressed.is_none() || pressed != one.hovered() {
                return HeaderPress::Taken;
            }
            match pressed {
                Some(WindowButton::Close) => HeaderPress::Close,
                Some(WindowButton::Minimize) => {
                    // The window goes from under the pointer, which nothing may tell.
                    one.pointer_px = None;
                    HeaderPress::Minimize
                }
                Some(WindowButton::Maximize) if one.full_screen => HeaderPress::LeaveFullScreen,
                Some(WindowButton::Maximize) => HeaderPress::ToggleMaximized,
                None => HeaderPress::Taken,
            }
        })
        .unwrap_or(HeaderPress::Passed)
    }

    fn second_pressed(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        self.with(id, window, |one, shared, values| {
            if one.hovered().is_some() {
                return HeaderPress::Taken;
            }
            if one.part(shared) == WindowPart::Content {
                return HeaderPress::Passed;
            }
            one.clicked(shared.desktop.choices().second_click_used(values), window)
        })
        .unwrap_or(HeaderPress::Passed)
    }

    fn middle_pressed(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        self.with(id, window, |one, shared, values| {
            let click = shared.desktop.choices().middle_click_used(values);
            // Doing nothing, it is left to the interface: a tab in the header closes by it.
            if one.part(shared) != WindowPart::Drag
                || one.hovered().is_some()
                || click == HeaderClick::None
            {
                return HeaderPress::Passed;
            }
            one.clicked(click, window)
        })
        .unwrap_or(HeaderPress::Passed)
    }

    fn by_finger(&mut self, id: WindowId, on: bool) {
        if let Some(one) = self.windows.iter_mut().find(|one| one.id == id) {
            one.finger = on;
        }
    }

    fn cursor(&self, id: WindowId) -> Option<CursorIcon> {
        let one = self.windows.iter().find(|one| one.id == id)?;
        one.edge.map(WindowEdge::cursor)
    }

    fn refused(&mut self, _id: WindowId, _asked: HeaderPress, refusal: &WindowError) {
        self.shared.say_press_refused(refusal.code());
    }

    fn leave_full_screen(&mut self, _: WindowId, _: &dyn HeaderWindow, _: Nanos) -> bool {
        false
    }

    fn show_raised(&mut self, _: WindowId, _: &dyn HeaderWindow) -> bool {
        false
    }

    fn serve(&mut self, windows: &mut dyn HeaderWindows, _now: Nanos) {
        let _zone = t3dd_profiling::cpu_zone!("system_ui.header.serve");
        if self.shared.stopping.load(Ordering::Acquire) {
            // The system frames these windows again: no button of ours is left to draw.
            for one in self.windows.drain(..) {
                self.shared.forget(one.id);
            }
            // The buttons of the system go with the header.
            self.caption = None;
            self.ended = true;
            return;
        }
        // At the first turn, whatever the header of the windows: the desktop says how the bars of
        // scrolling are too.
        if let Some(follow) = self.follow_desktop.take() {
            follow();
        }
        let values = self.shared.values.load();
        let listed = self.listed();
        for one in &mut self.windows {
            if let Some(window) = windows.window(one.id) {
                let caption = self.caption.as_deref_mut();
                settle(one, window, &self.shared, &values, &self.tell, caption);
                one.edge = one.pulled_edge(window, listed);
            }
        }
    }

    fn due(&self) -> Option<Nanos> {
        None
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
