//! The three buttons of the system of one window, kept on the row its header asks, in and out of
//! the full screen.
//!
//! The system lays its title bar out again when it wants to: at each moment it may have, the
//! buttons are asked on their row again; a call that finds them there only reads. In the full screen
//! of the system, the header is held whole: the band of the menu bar kept free above it, the title
//! bar of the system hidden, three buttons made by AppKit on the row, close and zoom showing their
//! signs under the pointer. The computing of the places is the plan of `t3dd_platform`; the calls are
//! those of [`ButtonsBridge`].
//!
//! While the window enters or leaves the full screen (the library of windows says the full screen,
//! the style of the window does not), nothing is written: the style is read again until it settles.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::{NanoDuration, Nanos};
use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_platform::{
    BandSource, DisplayKey, HeaderPress, HeaderWindow, MenuBandReading, ReservedBand,
    SystemButtonsRow, WindowButton, reserved_menu_band,
};

use crate::settings::{FullScreenSettings, HeaderClick, Values};
use crate::state::{ButtonsPlace, ExitAsked, FullScreenBar, Shared, SystemButtonsState};

/// Fixed (format): the action of a double click the system names for minimising.
const SYSTEM_MINIMIZE: &str = "Minimize";
/// Fixed (format): the action of a double click the system names for doing nothing.
const SYSTEM_NOTHING: &str = "None";

/// The style of a window and the menu bar of its screen, read together.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WindowReading {
    /// The menu bar shown, points; 0 when hidden.
    pub(crate) menu_shown_pt: f64,
    /// What the band is computed from; its `full_screen` is the style of the window.
    pub(crate) band: MenuBandReading,
}

/// What a placement out of the full screen came to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Placement {
    /// On the row: the rectangle of the three.
    OnRow(Rect),
    /// Left where the system put them (its full screen).
    BySystem,
    /// No buttons.
    NoButtons,
    /// Refused, or moved off the row by the system.
    Unplaced,
}

/// What holding the header in full screen came to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Holding {
    /// Held: the rectangle of the three, and what became of the title bar of the system.
    Held(Rect, FullScreenBar),
    /// Nothing to hold yet.
    NotYet,
    /// Refused, or the buttons off the row.
    Unheld,
}

/// What became of the title bar the system showed in full screen, once the header held is given
/// back.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct GivenBack {
    /// Its window was still on the screen, and was taken off it.
    pub(crate) bar_put_away: bool,
    /// Its content was in a window neither ours nor its own.
    pub(crate) bar_in_another_window: bool,
}

/// The calls to the system for one window; it keeps what must be given back.
pub(crate) trait ButtonsBridge {
    /// The style of the window and the menu bar; `None` when they cannot be read.
    fn read(&mut self, window: &dyn HeaderWindow) -> Option<WindowReading>;
    /// The buttons placed on `row`, a frame within `tolerance_pt` of its place counting as on it.
    fn place(
        &mut self,
        window: &dyn HeaderWindow,
        row: &SystemButtonsRow,
        tolerance_pt: f64,
    ) -> Placement;
    /// The place of the system given back: whether nothing is left to give back.
    fn restore(&mut self, window: &dyn HeaderWindow, tolerance_pt: f64) -> bool;
    /// The header held in full screen, its buttons on `row`.
    fn hold(
        &mut self,
        window: &dyn HeaderWindow,
        row: &SystemButtonsRow,
        tolerance_pt: f64,
    ) -> Holding;
    /// The header held given back, the exit from the full screen finished or not.
    fn release(&mut self, exit_finished: bool) -> GivenBack;
    /// The signs of close and zoom shown in full screen, or not.
    fn signs(&mut self, shown: bool);
    /// The exit from the full screen sent: whether the window still had it; `None` when refused.
    fn leave(&mut self, window: &dyn HeaderWindow) -> Option<bool>;
    /// The entry into the full screen sent again, to a window that has it not: whether it had it not;
    /// `None` when refused.
    fn enter(&mut self, window: &dyn HeaderWindow) -> Option<bool>;
    /// The clicks in a row the press being received makes: 1 for a simple one, 0 when the system
    /// is receiving none: it drags a window from a press alone.
    fn clicks(&self) -> usize;
    /// What the person chose in the system for a double click on a title bar, by its name there.
    fn double_click_choice(&self) -> Option<String>;
}

/// Where an exit from the full screen asked by a request stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Exit {
    /// None asked, or the one asked ended.
    Idle,
    /// Asked while the entry starts: sent once the window is in full screen.
    Kept,
    /// Sent `sends` times: looked at again at `due`, sent again `resends_left` times at most.
    Sent {
        due: Nanos,
        sends: u64,
        resends_left: u64,
    },
}

/// An entry into the full screen of the system asked by a request: over once the window kept the full
/// screen until `taken_at`, asked again when it is out of it at `due`, `resends_left` times at most.
/// The system animates one change of space at a time: an entry that comes during another is refused,
/// or meets no answer at all.
#[derive(Clone, Copy, Debug)]
struct Entry {
    due: Nanos,
    resends_left: u64,
    /// While the style of the window has the full screen: when the entry is taken for good. An exit
    /// that comes later is the person's, never undone.
    taken_at: Option<Nanos>,
}

impl Entry {
    /// One asked at `now`.
    fn asked(settings: &FullScreenSettings, now: Nanos, resends_left: u64) -> Self {
        Self {
            due: now.saturating_add(NanoDuration::from_millis(settings.entry_answer_wait_ms)),
            resends_left,
            taken_at: None,
        }
    }
}

/// How many times a request is sent again, once each `wait_ms`, for `span_ms`.
fn resends(span_ms: u64, wait_ms: u64) -> u64 {
    span_ms.checked_div(wait_ms).unwrap_or(0)
}

/// The buttons of one window, followed.
pub(crate) struct Follow {
    bridge: Box<dyn ButtonsBridge>,
    shared: Arc<Shared>,
    /// The row the header asks.
    row: Option<SystemButtonsRow>,
    /// The row was refused, or the buttons moved off it: nothing is written before a new row.
    refused: bool,
    /// The bottom of the row the buttons were moved to, while the place of the system is still to
    /// give back.
    moved_to_pt: Option<f64>,
    said: SystemButtonsState,
    /// The style of the window has the full screen, as last read out of a transition.
    full_screen: bool,
    transition: bool,
    /// The exit is the system layer's, which says the window left before its animation ends:
    /// nothing is written until the looks end.
    left_by_layer: bool,
    /// The full screen was asked again during an exit: the window may be entering it already, which
    /// nothing tells from the end of that exit.
    asked_again: bool,
    /// The header is held in full screen; the pointer is over its buttons.
    held: bool,
    inside: bool,
    /// The full screen refused the row: the system's own until it is left, or a new row.
    held_out: bool,
    /// The menu bar seen out of full screen, by display; the last height found.
    seen: Vec<(DisplayKey, f64)>,
    last_bar_pt: Option<f64>,
    /// The band the header was last asked under; whether the pointer is above it; the calls it made.
    asked_band_pt: f64,
    above: bool,
    recalls: u8,
    /// The full screen as the library of windows last said it, and the looks left to see it settle.
    window_full: bool,
    looks_left: u8,
    look_due: Option<Nanos>,
    exit: Exit,
    entry: Option<Entry>,
    /// The sends of an exit given up, not told yet.
    given_up: Option<u64>,
}

impl Follow {
    /// Nothing asked yet.
    pub(crate) fn new(bridge: Box<dyn ButtonsBridge>, shared: Arc<Shared>) -> Self {
        Self {
            bridge,
            shared,
            row: None,
            refused: false,
            moved_to_pt: None,
            said: SystemButtonsState::default(),
            full_screen: false,
            transition: false,
            left_by_layer: false,
            asked_again: false,
            held: false,
            inside: false,
            held_out: false,
            seen: Vec::new(),
            last_bar_pt: None,
            asked_band_pt: 0.0,
            above: false,
            recalls: 0,
            window_full: false,
            looks_left: 0,
            look_due: None,
            exit: Exit::Idle,
            entry: None,
            given_up: None,
        }
    }

    /// Where the buttons are now.
    pub(crate) fn state(&self) -> SystemButtonsState {
        self.said
    }

    /// Whether close and zoom show their signs.
    pub(crate) fn signs_shown(&self) -> bool {
        self.inside
    }

    /// The exit from the full screen asked and not finished, if one.
    pub(crate) fn exit_asked(&self) -> Option<ExitAsked> {
        match self.exit {
            Exit::Idle => None,
            Exit::Kept => Some(ExitAsked {
                sends: 0,
                due: None,
            }),
            Exit::Sent { due, sends, .. } => Some(ExitAsked {
                sends,
                due: Some(due),
            }),
        }
    }

    /// The sends of the exit just given up, told once.
    pub(crate) fn take_given_up(&mut self) -> Option<u64> {
        self.given_up.take()
    }

    fn count(&self, one: impl Fn(&crate::state::Counts) -> &AtomicU64) {
        one(&self.shared.counts).fetch_add(1, Ordering::Relaxed);
    }

    /// The row asked is `row` now: whether it changed. A new row, or new settings (`again`), are
    /// tried whatever was refused before; in full screen by looks afresh, its animation may run.
    pub(crate) fn ask(
        &mut self,
        row: Option<SystemButtonsRow>,
        again: bool,
        values: &Values,
    ) -> bool {
        let changed = self.row != row || again;
        if changed {
            self.row = row;
            (self.refused, self.held_out, self.recalls) = (false, false, 0);
            if self.window_full {
                self.look_afresh(values);
            }
        }
        changed
    }

    /// The looks at the full screen start again, the first at the next batch.
    fn look_afresh(&mut self, values: &Values) {
        self.looks_left = values.full_screen.settle_looks;
        self.look_due = Some(Nanos(0));
    }

    /// A moment the system may have moved the buttons: they are asked on their row again.
    pub(crate) fn moment(&mut self, window: &dyn HeaderWindow, values: &Values) {
        self.said.scale = window.scale();
        let reading = self.read_style(window);
        if self.transition {
            return;
        }
        let full_screen = reading.band.full_screen;
        if !full_screen {
            if reading.menu_shown_pt > 0.0 {
                self.keep_seen(window.display(), reading.menu_shown_pt);
            }
            // The next full screen starts afresh.
            (self.held_out, self.recalls, self.above) = (false, 0, false);
        }
        self.full_screen = full_screen;
        let row = self.row.filter(|_| values.buttons.follow_header);
        match row {
            Some(row) if full_screen && values.full_screen.hold_head => {
                if !self.held_out {
                    self.hold(window, values, row, &reading.band);
                }
            }
            _ => {
                self.give_back(!full_screen);
                self.place(window, values, row);
            }
        }
    }

    /// The buttons out of the full screen, or in one left to the system: on `row`, or back at the
    /// place of the system.
    fn place(&mut self, window: &dyn HeaderWindow, values: &Values, row: Option<SystemButtonsRow>) {
        let tolerance_pt = values.buttons.tolerance_pt;
        let Some(row) = row.filter(|_| !self.refused) else {
            self.restore(window, tolerance_pt);
            let place = if self.refused {
                ButtonsPlace::Unplaced
            } else {
                ButtonsPlace::System
            };
            self.said_at(place, None);
            return;
        };
        let bottom_pt = row.top_pt + row.height_pt;
        // The bar of the system was made higher for a lower row: it shrinks back first.
        if self.moved_to_pt.is_some_and(|before| bottom_pt < before) {
            self.restore(window, tolerance_pt);
        }
        match self.bridge.place(window, &row, tolerance_pt) {
            Placement::OnRow(rect) => {
                self.moved_to_pt = Some(bottom_pt);
                self.said_at(ButtonsPlace::Placed, Some(rect));
            }
            Placement::BySystem => self.said_at(ButtonsPlace::System, None),
            Placement::NoButtons => self.said_at(ButtonsPlace::NoButtons, None),
            Placement::Unplaced => {
                self.refused = true;
                self.said.unplaced = self.said.unplaced.saturating_add(1);
                self.count(|counts| &counts.unplaced);
                self.restore(window, tolerance_pt);
                self.said_at(ButtonsPlace::Unplaced, None);
            }
        }
    }

    /// The place of the system given back, if the buttons were moved; tried again at the next
    /// moment while it cannot be (the full screen).
    fn restore(&mut self, window: &dyn HeaderWindow, tolerance_pt: f64) {
        if self.moved_to_pt.is_some() && self.bridge.restore(window, tolerance_pt) {
            self.moved_to_pt = None;
        }
    }

    /// The header held in full screen, its buttons on `row` moved down by the band kept free.
    fn hold(
        &mut self,
        window: &dyn HeaderWindow,
        values: &Values,
        row: SystemButtonsRow,
        reading: &MenuBandReading,
    ) {
        let display = window.display();
        let seen = self
            .seen
            .iter()
            .find(|(one, _)| Some(*one) == display)
            .map(|(_, height)| *height);
        let band = values
            .full_screen
            .reserve_menu_band
            .then(|| reserved_menu_band(reading, seen, self.last_bar_pt));
        self.last_bar_pt = band.and_then(|band| band.bar_pt).or(self.last_bar_pt);
        self.asked_band_pt = band.map_or(0.0, |band| band.pt);
        let lowered = SystemButtonsRow {
            top_pt: row.top_pt + self.asked_band_pt,
            ..row
        };
        match self
            .bridge
            .hold(window, &lowered, values.buttons.tolerance_pt)
        {
            Holding::Held(rect, bar) => {
                self.held = true;
                self.said_at(ButtonsPlace::FullScreen, Some(rect));
                (self.said.bar, self.said.top_band) = (Some(bar), Some(band.unwrap_or(NO_BAND)));
            }
            answer @ (Holding::NotYet | Holding::Unheld) => {
                self.held_out = answer == Holding::Unheld;
                // Refused while the full screen still settles, it is tried again: not counted.
                if self.held_out && self.looks_left == 0 {
                    self.count(|counts| &counts.unheld);
                }
                self.give_back(false);
                self.said_at(ButtonsPlace::System, None);
            }
        }
    }

    /// Notes where the buttons are, out of a full screen held.
    fn said_at(&mut self, place: ButtonsPlace, rect_pt: Option<Rect>) {
        (self.said.place, self.said.rect_pt) = (place, rect_pt);
        (self.said.bar, self.said.top_band) = (None, None);
    }

    /// The header held in full screen given back, if one.
    fn give_back(&mut self, exit_finished: bool) {
        if core::mem::take(&mut self.held) {
            let given = self.bridge.release(exit_finished);
            if given.bar_put_away {
                self.count(|counts| &counts.bar_windows_put_away);
            }
            if given.bar_in_another_window {
                self.count(|counts| &counts.bar_in_another_window);
            }
            self.inside = false;
        }
    }

    /// The menu bar `height` seen on `display` out of full screen.
    fn keep_seen(&mut self, display: Option<DisplayKey>, height: f64) {
        self.last_bar_pt = Some(height);
        let Some(display) = display else {
            return;
        };
        match self.seen.iter_mut().find(|(one, _)| *one == display) {
            Some(kept) => kept.1 = height,
            None => self.seen.push((display, height)),
        }
    }

    /// The style read, nothing written: whether the window is between the two states. A style that
    /// lost the full screen says the exit sent was taken.
    fn read_style(&mut self, window: &dyn HeaderWindow) -> WindowReading {
        let reading = self.bridge.read(window).unwrap_or_default();
        self.transition = if window.full_screen() {
            !reading.band.full_screen
        } else {
            self.left_by_layer
        };
        self.asked_again &= self.transition;
        if self.transition && self.full_screen && matches!(self.exit, Exit::Sent { .. }) {
            self.exit = Exit::Idle;
        }
        reading
    }

    /// The pointer is at `at_px`, or left the window: the signs of close and zoom follow it, called
    /// only as it crosses the edge of the three buttons; crossing the top of the header while the
    /// title bar of the system is not hidden, the header is asked again, a bounded count of times.
    pub(crate) fn pointer(
        &mut self,
        at_px: Option<[f64; PAIR_PARTS]>,
        window: &dyn HeaderWindow,
        values: &Values,
    ) {
        if !self.held {
            return;
        }
        let at = at_px.map(|at| at.map(|px| px / self.said.scale));
        let over = values.full_screen.hover_signs
            && at.is_some_and(|at| self.said.rect_pt.is_some_and(|rect| rect.contains(at)));
        self.show_signs(over);
        let recalls = values.full_screen.pointer_recalls;
        if self.said.bar == Some(FullScreenBar::Hidden) || self.recalls >= recalls {
            return;
        }
        let above = at.is_none_or(|[_, y]| y < self.asked_band_pt);
        if above != self.above {
            self.above = above;
            self.recalls += 1;
            self.moment(window, values);
            if self.recalls == recalls && self.said.bar != Some(FullScreenBar::Hidden) {
                self.count(|counts| &counts.bar_not_hidden);
            }
        }
    }

    /// The signs shown or put out, called only when they change.
    pub(crate) fn show_signs(&mut self, shown: bool) {
        if self.held && self.inside != shown {
            self.bridge.signs(shown);
            self.inside = shown;
        }
    }

    /// The press of the main button on a part that drags the window: what it asks. A window in full
    /// screen is neither dragged nor resized.
    pub(crate) fn pressed(&self, window: &dyn HeaderWindow, choice: HeaderClick) -> HeaderPress {
        /// Fixed (structure): the clicks in a row of a double click.
        const DOUBLE: usize = 2;
        if window.full_screen() {
            return HeaderPress::Taken;
        }
        let asked = match self.bridge.clicks() {
            1 => HeaderPress::Drag,
            DOUBLE => double_click(choice, || self.bridge.double_click_choice()),
            _ => HeaderPress::Taken,
        };
        // What the project takes from the person, no click asks.
        let given = match asked {
            HeaderPress::ToggleMaximized => {
                window.resizable() && window.allows(WindowButton::Maximize)
            }
            HeaderPress::Minimize => window.allows(WindowButton::Minimize),
            _ => true,
        };
        if given { asked } else { HeaderPress::Taken }
    }

    /// A batch of the loop at `now`: a change of the full screen followed until the style says the
    /// same and the buttons are on the row, the looks bounded; then the exit asked, if one.
    pub(crate) fn settle(&mut self, window: &dyn HeaderWindow, values: &Values, now: Nanos) {
        let window_full = window.full_screen();
        let changed = self.window_full != window_full;
        // A full screen asked again during its exit: the library of windows never said it left, and
        // the system may have made the buttons again.
        if self.transition && self.full_screen {
            let _reading = self.read_style(window);
            if !self.transition && window_full {
                self.look_afresh(values);
            }
        }
        let looks = changed || self.look_due.is_some_and(|due| now >= due);
        if changed {
            self.window_full = window_full;
            self.looks_left = values.full_screen.settle_looks;
            if window_full {
                self.left_by_layer = false;
            } else {
                // An exit asked while the entry started: the entry the system refused is not asked again.
                if self.exit == Exit::Kept {
                    self.entry = None;
                }
                self.exit = Exit::Idle;
            }
        }
        if looks || self.transition {
            self.held_out = false;
            if looks {
                self.looks_left = self.looks_left.saturating_sub(1);
                self.left_by_layer &= window_full || self.looks_left > 0;
            }
            self.moment(window, values);
            if self.transition && self.full_screen {
                self.count(|counts| &counts.exit_mask_reads);
            }
            let settled = !self.transition
                && self.full_screen == window_full
                && (!window_full || self.held || !self.holds(values));
            if settled {
                (self.look_due, self.looks_left) = (None, 0);
            } else if looks {
                let every = NanoDuration::from_millis(values.full_screen.settle_every_ms);
                self.look_due = (self.looks_left > 0).then(|| now.saturating_add(every));
            }
        }
        self.entry_turn(window, &values.full_screen, now);
        self.exit_turn(window, &values.full_screen, now);
    }

    /// Whether a full screen is to be held.
    fn holds(&self, values: &Values) -> bool {
        self.row.is_some() && values.buttons.follow_header && values.full_screen.hold_head
    }

    /// The exit from the full screen asked by a request: sent, or kept until the entry ends;
    /// `false` when the window has no full screen to leave, when the system refused, and when the
    /// exit is under way: the system layer then keeps this request as the last mode asked.
    pub(crate) fn leave_asked(
        &mut self,
        window: &dyn HeaderWindow,
        settings: &FullScreenSettings,
        now: Nanos,
    ) -> bool {
        if !window.full_screen() {
            self.entry = None;
            return false;
        }
        let reading = self.read_style(window);
        if self.transition {
            if self.full_screen {
                return false;
            }
            // Entering: kept for the end of the entry.
            if self.exit != Exit::Kept {
                self.exit = Exit::Kept;
                self.count(|counts| &counts.exit_requests_kept);
            }
            return true;
        }
        // Left on purpose: the entry asked before never undoes it.
        self.entry = None;
        self.full_screen = reading.band.full_screen;
        if matches!(self.exit, Exit::Sent { .. }) {
            return true;
        }
        let resends_left = resends(settings.exit_resend_span_ms, settings.exit_answer_wait_ms);
        self.send_exit(window, settings, now, (1, resends_left))
    }

    /// The exit sent for the time `sends`, `resends_left` more allowed: whether it was not refused.
    fn send_exit(
        &mut self,
        window: &dyn HeaderWindow,
        settings: &FullScreenSettings,
        now: Nanos,
        (sends, resends_left): (u64, u64),
    ) -> bool {
        let sent = self.bridge.leave(window);
        self.exit = if sent == Some(true) {
            let wait = NanoDuration::from_millis(settings.exit_answer_wait_ms);
            Exit::Sent {
                due: now.saturating_add(wait),
                sends,
                resends_left,
            }
        } else {
            Exit::Idle
        };
        sent.is_some()
    }

    /// The exit kept sent once the entry ended; the exit sent and not taken at its time sent again,
    /// then given up.
    fn exit_turn(&mut self, window: &dyn HeaderWindow, settings: &FullScreenSettings, now: Nanos) {
        match self.exit {
            Exit::Kept if !self.transition && self.full_screen => {
                self.exit = Exit::Idle;
                let _sent = self.leave_asked(window, settings, now);
            }
            Exit::Sent {
                due,
                sends,
                resends_left,
            } if now >= due => {
                if let Some(left) = resends_left.checked_sub(1) {
                    let _sent = self.send_exit(window, settings, now, (sends + 1, left));
                    // Still in full screen at its time: the system took no notice of the one before.
                    if matches!(self.exit, Exit::Sent { .. }) {
                        self.count(|counts| &counts.exits_ignored);
                    }
                } else {
                    // The style read a last time, nothing sent: an exit that starts now is taken.
                    let _reading = self.read_style(window);
                    if !self.transition {
                        self.given_up = Some(sends);
                        self.count(|counts| &counts.exits_given_up);
                    }
                    self.exit = Exit::Idle;
                }
            }
            Exit::Idle | Exit::Kept | Exit::Sent { .. } => {}
        }
    }

    /// The entry asked ends when the style of the window kept the full screen for its time; out of it
    /// when it is due, it is asked again, of the library of windows when it says the window out (the system refused the
    /// entry), else of the system (which never answered); then given up.
    fn entry_turn(&mut self, window: &dyn HeaderWindow, settings: &FullScreenSettings, now: Nanos) {
        let Some(mut entry) = self.entry else {
            return;
        };
        // The style has the full screen as soon as an entry starts, and loses it when the system
        // refuses it an instant later.
        if self.read_style(window).band.full_screen {
            let wait = NanoDuration::from_millis(settings.entry_taken_after_ms);
            let taken_at = *entry.taken_at.get_or_insert(now.saturating_add(wait));
            self.entry = (now < taken_at).then_some(entry);
            return;
        }
        entry.taken_at = None;
        self.entry = Some(entry);
        if now < entry.due {
            return;
        }
        let Some(left) = entry.resends_left.checked_sub(1) else {
            self.entry = None;
            if self.exit == Exit::Kept {
                self.exit = Exit::Idle;
            }
            self.count(|counts| &counts.entries_given_up);
            return;
        };
        self.count(|counts| &counts.entries_ignored);
        let asked = if window.full_screen() {
            self.bridge.enter(window) == Some(true)
        } else {
            window.ask_full_screen();
            true
        };
        self.entry = asked.then(|| Entry::asked(settings, now, left));
    }

    /// The full screen is asked by a request, followed with `settings` when it is the one of the
    /// system: an exit asked before never undoes it. The animation of an exit of the system layer
    /// still runs to its end.
    pub(crate) fn full_screen_asked(
        &mut self,
        window: &dyn HeaderWindow,
        settings: Option<&FullScreenSettings>,
        now: Nanos,
    ) {
        self.entry = settings.map(|settings| {
            let left = resends(settings.entry_resend_span_ms, settings.entry_answer_wait_ms);
            Entry::asked(settings, now, left)
        });
        self.exit = Exit::Idle;
        self.left_by_layer &= !window.full_screen();
        let _reading = self.read_style(window);
        self.asked_again = self.transition && self.full_screen;
    }

    /// The exit is asked of the system layer: started already, or kept by it until the entry ends.
    /// Its animation is given the time of the looks. An exit under way is said at its end, unless
    /// the full screen was asked again since: the window may then be entering it.
    pub(crate) fn full_screen_left(&mut self, window: &dyn HeaderWindow, values: &Values) {
        (self.exit, self.entry) = (Exit::Idle, None);
        let _reading = self.read_style(window);
        self.left_by_layer = self.asked_again || !(self.transition && self.full_screen);
        if !window.full_screen() {
            self.look_afresh(values);
        }
    }

    /// When the loop must come back for this window.
    pub(crate) fn due(&self) -> Option<Nanos> {
        let exit = match self.exit {
            Exit::Sent { due, .. } => Some(due),
            Exit::Idle | Exit::Kept => None,
        };
        let entry = self.entry.map(|entry| entry.taken_at.unwrap_or(entry.due));
        self.look_due.into_iter().chain(exit).chain(entry).min()
    }

    /// The window closes, or the module stops: everything given back to the system.
    pub(crate) fn end(&mut self, window: &dyn HeaderWindow, values: &Values) {
        self.give_back(false);
        // The buttons are not moved during an animation of the system.
        let _reading = self.read_style(window);
        if !self.transition {
            self.restore(window, values.buttons.tolerance_pt);
        }
        (self.exit, self.entry, self.look_due) = (Exit::Idle, None, None);
    }
}

/// No band kept: the setting is off.
const NO_BAND: ReservedBand = ReservedBand {
    pt: 0.0,
    source: BandSource::NotFullScreen,
    bar_pt: None,
};

/// What a double click asks: `choice`, or what the person chose in the system, `system` giving its
/// name. The system fills or zooms by default: both maximise, AppKit having one public way.
pub(crate) fn double_click(
    choice: HeaderClick,
    system: impl FnOnce() -> Option<String>,
) -> HeaderPress {
    match choice {
        HeaderClick::Maximize => HeaderPress::ToggleMaximized,
        HeaderClick::Minimize => HeaderPress::Minimize,
        // This system has neither.
        HeaderClick::Lower | HeaderClick::WindowMenu | HeaderClick::None => HeaderPress::Taken,
        HeaderClick::System => match system().as_deref() {
            Some(SYSTEM_MINIMIZE) => HeaderPress::Minimize,
            Some(SYSTEM_NOTHING) => HeaderPress::Taken,
            _ => HeaderPress::ToggleMaximized,
        },
    }
}
