//! The three buttons of the system of the main window (close, minimize, zoom), moved onto the line
//! of the content of the header by the bridge (`docs/design/presentation.md` 15.1, 15.4): the
//! system draws them and answers their clicks; the editor only says where their row is, and asks
//! again whenever the system may have put them back at its own place. A call when they are in
//! place only reads: nothing is asked at an image.
//!
//! In the full screen of the system (16.2, 16.6), the head of the window is held whole: the band of
//! the menu bar kept free at the top (16.3 (c)), the header whole under it, the detached title bar
//! of the system hidden and three buttons made by AppKit on the line of the header, close and zoom
//! showing their signs while the pointer is over them. A move of the pointer costs a comparison;
//! the bridge is called only when it crosses the edge of the group, or the top of the header while
//! the detached bar is not hidden yet (at most twice, 16.6).
//!
//! The editor computes no place of a button: in and out of full screen, it hands the bridge the
//! plan of `t3dd_platform` (16.16 (a), (c)), wrapped in an adapter that only copies the fields of
//! the bridge's types to the plan's and back; the group of the three is the plan's `button_group`
//! of the frames the bridge answers.

use std::time::{Duration, Instant};

use raw_window_handle::{HasWindowHandle, WindowHandle};
use t3dd_metal_bridge::{
    BarRead, BarState, BarValues, ButtonsPlacement, FullScreenHead, HeadAnswer, HeadBack, HeadPlan,
    HeadRead, HeadStep, HeadWrite, HeldBarRead, MainThreadMarker, MenuBand, PlaceNumbers,
    TitleBarPlan, TitleBarRead, TitleBarStep, TitleBarWrite, UnheldWhy, hold_full_screen_head,
    main_thread, place_system_buttons, read_menu_band, release_full_screen_head,
    show_full_screen_signs,
};
use t3dd_platform::{
    ButtonsOnRow, DetachedBarReading, DetachedBarValues, HeadDecision, HeadOnRow, HeadReadBack,
    HeadReading, HeldBarReading, SystemButtonsRow, TitleBarDecision, TitleBarReading,
    TitleBarWriting, button_group,
};
use winit::event::WindowEvent;
use winit::platform::macos::MonitorHandleExtMacOS;
use winit::window::Window;

use crate::events_log::EventsLog;
use crate::theme;

/// The row the buttons are centred in at `scale` pixels to the point, in points from the window's
/// top-left corner: the line of the content of the header, as the header lays it; the first
/// button `left` from the window's starting side, else as far as the line is from the top. Its
/// tolerance is passed beside it, [`theme::SYSTEM_BUTTONS_TOLERANCE`].
pub(crate) fn row(scale: f64, left: Option<f64>) -> SystemButtonsRow {
    let (air, line) = theme::header_line(scale);
    let top_pt = air as f64 / scale;
    SystemButtonsRow {
        top_pt,
        height_pt: line as f64 / scale,
        left_pt: left.unwrap_or(top_pt),
    }
}

/// The margin the first button wants from the window's starting side once the buttons are at
/// `group_pt` (`[left, top, width, height]`, points), asked `row`: as much as the room over them,
/// so that the corner is even; `None` when it is so already, within `tolerance_pt`.
pub(crate) fn even_left(
    group_pt: [f64; 4],
    row: &SystemButtonsRow,
    tolerance_pt: f64,
) -> Option<f64> {
    let over = group_pt[1];
    ((row.left_pt - over).abs() > tolerance_pt).then_some(over)
}

/// The plan of the buttons placed on a row out of full screen (F35), handed to the bridge: the
/// plan of `t3dd_platform`, its fields copied from the bridge's types to the plan's and back,
/// nothing computed (`docs/design/presentation.md` 16.16 (c)). Made on the stack before each call:
/// it allocates nothing.
struct RowPlan(ButtonsOnRow);

/// The bridge's reading of a title bar, copied for the plan.
fn title_bar_reading(read: &TitleBarRead) -> TitleBarReading {
    TitleBarReading {
        window_pt: read.window_pt,
        container_pt: read.container_pt,
        container_in_frame_pt: read.container_in_frame_pt,
        buttons_pt: read.buttons_pt,
    }
}

/// The plan's writing of a title bar, copied for the bridge.
fn title_bar_write(write: TitleBarWriting) -> TitleBarWrite {
    TitleBarWrite {
        container_pt: write.container_pt,
        origins_pt: write.origins_pt,
    }
}

impl TitleBarPlan for RowPlan {
    fn judge_alone(&mut self) -> bool {
        self.0.judge_alone()
    }

    /// A placement on a row puts back no place kept: `kept` is given to a putting back alone, and
    /// the editor never asks one.
    fn first(&mut self, read: &TitleBarRead, _kept: Option<&PlaceNumbers>) -> TitleBarStep {
        match self.0.first(&title_bar_reading(read)) {
            TitleBarDecision::Refused => TitleBarStep::Refused,
            TitleBarDecision::OtherForm => TitleBarStep::OtherForm,
            TitleBarDecision::Keep => TitleBarStep::Keep,
            TitleBarDecision::Write { write, before } => TitleBarStep::Write {
                write: title_bar_write(write),
                before: PlaceNumbers {
                    height_pt: before.height_pt,
                    from_right: before.from_right,
                    offsets_pt: before.offsets_pt,
                },
            },
        }
    }

    fn holds(&mut self, back: &TitleBarRead) -> bool {
        self.0.holds(&title_bar_reading(back))
    }

    fn put_back(&mut self, now: &TitleBarRead) -> TitleBarWrite {
        title_bar_write(self.0.put_back(&title_bar_reading(now)))
    }

    fn as_before(&mut self, back: &TitleBarRead) -> bool {
        self.0.as_before(&title_bar_reading(back))
    }
}

/// The plan of the head held in full screen (F36), handed to the bridge: the plan of
/// `t3dd_platform`, its fields copied from the bridge's types to the plan's and back, nothing
/// computed (16.16 (c)). Made on the stack before each call: it allocates nothing.
struct HeadRowPlan(HeadOnRow);

/// The bridge's values of the detached bar, copied for the plan.
fn bar_values(values: BarValues) -> DetachedBarValues {
    DetachedBarValues {
        hidden: values.hidden,
        ignores_mouse: values.ignores_mouse,
    }
}

/// The plan's values of the detached bar, copied for the bridge.
fn bar_values_back(values: DetachedBarValues) -> BarValues {
    BarValues {
        hidden: values.hidden,
        ignores_mouse: values.ignores_mouse,
    }
}

impl HeadPlan for HeadRowPlan {
    fn judge_alone(&mut self) -> bool {
        self.0.judge_alone()
    }

    fn first(&mut self, read: &HeadRead) -> HeadStep {
        let reading = HeadReading {
            window_pt: read.window_pt,
            system_buttons_pt: read.system_buttons_pt,
            buttons_pt: read.buttons_pt,
            made: read.made,
            minimise_enabled: read.minimise_enabled,
            covered: read.covered,
            bar: match read.bar {
                BarRead::Guarded(values) => DetachedBarReading::Guarded(bar_values(values)),
                BarRead::NotFound => DetachedBarReading::NotFound,
                BarRead::InWindow => DetachedBarReading::InWindow,
            },
            held_bar: match read.held_bar {
                HeldBarRead::None => HeldBarReading::None,
                HeldBarRead::Held {
                    same_window,
                    same_content,
                    kept,
                } => HeldBarReading::Held {
                    same_window,
                    same_content,
                    kept: bar_values(kept),
                },
            },
        };
        match self.0.first(&reading) {
            HeadDecision::Refused => HeadStep::Refused,
            HeadDecision::NoSystemGap => HeadStep::Unheld(UnheldWhy::NoSystemGap),
            HeadDecision::Keep => HeadStep::Keep,
            HeadDecision::Write(write) => HeadStep::Write(HeadWrite {
                origins_pt: write.origins_pt,
                raise: write.raise,
                grey_minimise: write.grey_minimise,
                hide_bar: write.hide_bar,
                keep_bar: write.keep_bar.map(bar_values_back),
                give_back_held: write.give_back_held,
            }),
        }
    }

    fn holds(&mut self, back: &HeadBack) -> bool {
        self.0.holds(&HeadReadBack {
            buttons_pt: back.buttons_pt,
            covered: back.covered,
        })
    }
}

/// Whether `event` of the main window may have put the buttons back at the system's place: a new
/// size (full screen in and out comes as one), a new density, a new theme, the focus gained or
/// lost (15.4).
pub(crate) fn asks_placement(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::ThemeChanged(_)
            | WindowEvent::Focused(_)
    )
}

/// What the band at the top of the window is painted with in full screen
/// (`system_ui.full_screen.band_fill`, 16.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BandFill {
    /// Black, as the band the system leaves on a screen with a housing of a camera.
    Black,
    /// The ground of the header.
    Header,
}

impl BandFill {
    /// Each fill, and its name on the command line.
    pub(crate) const NAMED: [(Self, &'static str); 2] =
        [(Self::Black, "black"), (Self::Header, "header")];

    /// The fill of `name` on the command line, if one.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::NAMED
            .iter()
            .find(|(_, named)| *named == name)
            .map(|(fill, _)| *fill)
    }
}

/// The settings of the head of the window in full screen (`system_ui.full_screen.*`, 16.7), set
/// at the opening from the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FullScreenSettings {
    /// The head held whole in full screen (`hold_head`); off, the buttons and the bar of the
    /// system, as before.
    pub(crate) hold_head: bool,
    /// The band of the menu bar kept free where the system leaves none (`reserve_menu_band`).
    pub(crate) reserve_menu_band: bool,
    /// Close and zoom show their signs while the pointer is over the group (`hover_signs`).
    pub(crate) hover_signs: bool,
    /// What the band is painted with (`band_fill`).
    pub(crate) band_fill: BandFill,
}

impl FullScreenSettings {
    /// The defaults of 16.7: the maintainer's ask, the head held, the band kept, the signs shown,
    /// the band black.
    pub(crate) const DEFAULT: Self = Self {
        hold_head: true,
        reserve_menu_band: true,
        hover_signs: true,
        band_fill: BandFill::Black,
    };
}

/// Where the height of the band kept free at the top in full screen comes from (16.3 (c)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BandSource {
    /// Out of full screen, or the setting off: nothing kept.
    None,
    /// The screen has a safe area at its top: the system leaves the band, nothing is kept by us.
    System,
    /// The menu bar seen on that screen out of full screen.
    Seen,
    /// The height the main menu reports.
    Reported,
    /// The last height found before.
    Last,
    /// No height found: nothing kept.
    Unknown,
}

/// The band kept free at the top of the window in full screen: its height in points, where its
/// height came from, and the height of the menu bar found, if one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Band {
    pub(crate) pt: f64,
    pub(crate) source: BandSource,
    pub(crate) bar_pt: Option<f64>,
}

impl Band {
    /// Nothing kept.
    const NONE: Self = Self {
        pt: 0.0,
        source: BandSource::None,
        bar_pt: None,
    };
}

/// The band to keep free at the top of the window in full screen, `band` read (16.3 (c)): none
/// where the screen's safe area at its top is not zero (the system leaves it); else the height of
/// the menu bar, taken in order from (1) `seen`, the bar seen on that screen out of full screen,
/// (2) the height the main menu reports (in points, as read on this machine), (3) `last`, the last
/// height found, (4) none (unknown, nothing kept); less the band the system already leaves, never
/// below zero; none if `reserve` is off.
pub(crate) fn reserved_band(
    band: &MenuBand,
    (seen, last): (Option<f64>, Option<f64>),
    reserve: bool,
) -> Band {
    if !reserve {
        return Band::NONE;
    }
    if band.safe_top_pt > 0.0 {
        return Band {
            source: BandSource::System,
            ..Band::NONE
        };
    }
    let found = [
        (seen, BandSource::Seen),
        (Some(band.menu_bar_reported), BandSource::Reported),
        (last, BandSource::Last),
    ]
    .into_iter()
    .find_map(|(height, source)| height.filter(|height| *height > 0.0).map(|h| (h, source)));
    match found {
        Some((bar, source)) => Band {
            pt: (bar - band.left_by_system_pt).max(0.0),
            source,
            bar_pt: Some(bar),
        },
        None => Band {
            source: BandSource::Unknown,
            ..Band::NONE
        },
    }
}

/// Fixed (rule of 16.6): the calls the pointer may make, crossing the top of the header while
/// the detached bar is not hidden yet, before the full screen is left or a new row is asked: one
/// going up, one coming down.
const POINTER_RECALLS: u8 = 2;

/// Fixed (rule of the full screen's settling): after a change of the window's flag of the full
/// screen, the system is looked at again every [`SETTLE_EVERY`], [`SETTLE_LOOKS`] times at most,
/// while its style of the window does not say the same yet or the head is not held: the looks
/// span its animation (half a second to a second), which ends with no event of the window, and
/// never one image more than what they find changed asks.
const SETTLE_LOOKS: u8 = 15;
const SETTLE_EVERY: Duration = Duration::from_millis(100);

/// What the editor asks of the bridge for the head of its window: what [`Follow`] calls, the
/// window's own in the editor, a double in the tests. Every code is that of a refusal.
pub(crate) trait Bridge {
    /// What the band of the menu bar is made of, if it can be read.
    fn band(&mut self) -> Option<MenuBand>;
    /// The screen the window is on, if one.
    fn screen(&self) -> Option<u32>;
    /// The buttons of the system placed on `row`, at `tolerance_pt` (F35).
    fn place(
        &mut self,
        row: &SystemButtonsRow,
        tolerance_pt: f64,
    ) -> Result<ButtonsPlacement, &'static str>;
    /// The head held in full screen, the buttons on `row`, at `tolerance_pt` (F36).
    fn hold(
        &mut self,
        row: &SystemButtonsRow,
        tolerance_pt: f64,
    ) -> Result<HeadAnswer, &'static str>;
    /// The head held given back, if one.
    fn release(&mut self);
    /// Close and zoom of the head held in relief, or out of it.
    fn signs(&mut self, shown: bool);
}

/// What a call answered, as the journal tells it: told when it changes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    /// At the row: the rectangle of the three, and whether the call moved them.
    Placed([f64; 4], bool),
    /// Where the system put them (full screen, the head not held).
    System,
    /// No buttons to place.
    None,
    /// Not placed; whether they are as before the call.
    Unplaced(bool),
    /// In full screen, the head held: the rectangle of the three, the detached bar, the band.
    Held([f64; 4], BarState, Band),
    /// In full screen, the head not held, and why (the window's own buttons let go by the system
    /// among the reasons): whatever the call wrote is undone.
    Unheld(UnheldWhy),
    /// The call failed: the editor goes on, the buttons stay where they are.
    Failed(&'static str),
}

/// The following of the head of the main window: what was asked and answered, in and out of the
/// full screen.
#[derive(Debug)]
pub(crate) struct Follow {
    settings: FullScreenSettings,
    /// The last answer told.
    told: Option<Answer>,
    /// Whether a failure was written on the error output: once in a run.
    failure_written: bool,
    /// The margin of the first button from the window's starting side, once read out of full
    /// screen: the room over the buttons.
    left_pt: Option<f64>,
    /// Whether the window is in full screen, as last read.
    full_screen: bool,
    /// Whether a head is held, the rectangle of its buttons, and whether the pointer is over it
    /// (its signs shown).
    held: bool,
    group_pt: [f64; 4],
    inside: bool,
    /// The scale of the row the head was refused or not held at: nothing is asked again at it
    /// before the full screen is left or a new row comes.
    held_out: Option<f64>,
    /// The menu bar seen out of full screen, by screen; and the last height found.
    seen: Vec<(u32, f64)>,
    last_bar_pt: Option<f64>,
    /// The band kept free at the top; and the one the head was last asked under in full screen,
    /// kept when the system answered with no head (no buttons yet): the pointer crossing it asks
    /// the head again.
    band: Band,
    asked_band: Band,
    /// Whether the detached bar was found hidden by the last call; whether the pointer is over
    /// the top of the header; the calls the pointer made for the bar.
    bar_hidden: bool,
    above: bool,
    recalls: u8,
    /// Whether the window is in full screen as its own flag said at the last wait of the loop (it
    /// turns on as the entry starts and off once the exit has ended); the waits left to look at
    /// the change again, and when the next is due (none: nothing to look at).
    window_full: Option<bool>,
    settle_looks: u8,
    settle_due: Option<Instant>,
}

impl Follow {
    /// Nothing asked yet, under `settings`.
    pub(crate) fn new(settings: FullScreenSettings) -> Self {
        Self {
            settings,
            told: None,
            failure_written: false,
            left_pt: None,
            full_screen: false,
            held: false,
            group_pt: [0.0; 4],
            inside: false,
            held_out: None,
            seen: Vec::new(),
            last_bar_pt: None,
            band: Band::NONE,
            asked_band: Band::NONE,
            bar_hidden: false,
            above: false,
            recalls: 0,
            window_full: None,
            settle_looks: 0,
            settle_due: None,
        }
    }

    /// Whether a wait of the loop at `now` with the window's flag of the full screen `window_full`
    /// asks the system anything: the flag changed, or a look is due.
    fn settles(&self, window_full: bool, now: Instant) -> bool {
        self.window_full != Some(window_full) || self.settle_due.is_some_and(|due| now >= due)
    }

    /// When the loop must wake to look at the system again, if it must.
    pub(crate) fn settle_due(&self) -> Option<Instant> {
        self.settle_due
    }

    /// At a wait of the loop at `now`, the window's own flag of the full screen `window_full`: a
    /// change since the last wait (the entry started, the exit ended, which no event of the window
    /// tells) asks the moment of the system at once; while the system's style does not say the
    /// same yet, or the head is not held in full screen, it is asked again every
    /// [`SETTLE_EVERY`], [`SETTLE_LOOKS`] times at most (a refusal then is no refusal of the row:
    /// the animation may be going on). Whether the flag, the full screen the system says or the
    /// band changed: only then the editor follows and paints again. Nothing else: a comparison.
    pub(crate) fn settle(
        &mut self,
        bridge: &mut impl Bridge,
        (window_full, now): (bool, Instant),
        (scale, events): (f64, &mut EventsLog),
    ) -> bool {
        if !self.settles(window_full, now) {
            return false;
        }
        let before = (self.window_full, self.full_screen, self.band);
        if self.window_full != Some(window_full) {
            self.window_full = Some(window_full);
            self.settle_looks = SETTLE_LOOKS;
        }
        self.settle_looks = self.settle_looks.saturating_sub(1);
        self.held_out = None;
        self.moment(bridge, scale, events);
        let settled = self.full_screen == window_full
            && (!window_full || self.held || !self.settings.hold_head);
        self.settle_due = (!settled && self.settle_looks > 0).then(|| now + SETTLE_EVERY);
        (self.window_full, self.full_screen, self.band) != before
    }

    /// The band kept free at the top of the window, in points: none out of full screen.
    pub(crate) fn band(&self) -> Band {
        self.band
    }

    /// At a moment the system may have moved the buttons (15.4), the window at `scale`: out of
    /// full screen, the head given back first, then the buttons placed on the line of the header,
    /// the first one as far from the side as they are from the top; in full screen, the head held
    /// on the line moved down by the band (16.6), or, the setting off, the buttons left to the
    /// system. What the bridge answers is told in `events` when it changes.
    pub(crate) fn moment(&mut self, bridge: &mut impl Bridge, scale: f64, events: &mut EventsLog) {
        let band = bridge.band().unwrap_or_default();
        if !band.full_screen {
            if band.menu_shown_pt > 0.0 {
                self.keep_seen(bridge.screen(), band.menu_shown_pt);
            }
            if self.full_screen {
                // The full screen left: the next one starts afresh.
                (self.held_out, self.recalls, self.bar_hidden, self.above) =
                    (None, 0, false, false);
            }
        }
        self.full_screen = band.full_screen;
        // Out of full screen, or the head not held in it: the buttons on the line, by the system.
        if !band.full_screen || !self.settings.hold_head {
            self.give_back(bridge);
            (self.band, self.asked_band) = (Band::NONE, Band::NONE);
            self.place(bridge, scale, events);
            return;
        }
        // Refused or not held at this row: the system's full screen, until a new row.
        if self.held_out == Some(scale) {
            return;
        }
        if self.held_out.is_some() {
            (self.held_out, self.recalls) = (None, 0);
        }
        let seen = bridge.screen().and_then(|screen| {
            self.seen
                .iter()
                .find(|(one, _)| *one == screen)
                .map(|(_, height)| *height)
        });
        self.band = reserved_band(
            &band,
            (seen, self.last_bar_pt),
            self.settings.reserve_menu_band,
        );
        self.last_bar_pt = self.band.bar_pt.or(self.last_bar_pt);
        self.asked_band = self.band;
        let line = row(scale, self.left_pt);
        let moved = SystemButtonsRow {
            top_pt: line.top_pt + self.band.pt,
            ..line
        };
        let answer = match bridge.hold(&moved, theme::SYSTEM_BUTTONS_TOLERANCE) {
            Ok(HeadAnswer::Held {
                buttons_pt, bar, ..
            }) => {
                let group_pt = button_group(&buttons_pt);
                if !self.held {
                    self.inside = false;
                }
                (self.held, self.group_pt) = (true, group_pt);
                self.bar_hidden = bar == BarState::Hidden;
                Answer::Held(group_pt, bar, self.band)
            }
            Ok(HeadAnswer::Unheld { why }) => {
                self.held_out = Some(scale);
                Answer::Unheld(why)
            }
            Ok(HeadAnswer::NotFullScreen | HeadAnswer::NoButtons) => Answer::None,
            Err(code) => {
                self.held_out = Some(scale);
                self.write_failure(code);
                Answer::Failed(code)
            }
        };
        // No head held: the system's full screen, its bar and its buttons; no band kept for them.
        if !matches!(answer, Answer::Held(..)) {
            self.give_back(bridge);
            self.band = Band::NONE;
        }
        self.tell(answer, events);
    }

    /// The pointer of the main window at `at` (points from its top-left corner), or out of it:
    /// over the group of a head held, the signs of close and zoom shown, else put out, called only
    /// as it crosses the edge of the group; crossing the top of the header while the detached bar
    /// is not hidden yet, the head asked again, twice at most (16.6). Nothing else: a comparison.
    pub(crate) fn pointer(
        &mut self,
        bridge: &mut impl Bridge,
        at: Option<(f64, f64)>,
        (scale, events): (f64, &mut EventsLog),
    ) {
        if self.held {
            let [left, top, width, height] = self.group_pt;
            let over = self.settings.hover_signs
                && at.is_some_and(|(x, y)| {
                    x >= left && x < left + width && y >= top && y < top + height
                });
            if over != self.inside {
                bridge.signs(over);
                self.inside = over;
            }
        }
        if self.recalls_on_pointer() {
            // Against the band the head was asked under: with no head given yet, the band kept is
            // none, and the pointer never above it.
            let above = at.is_none_or(|(_, y)| y < self.asked_band.pt);
            if above != self.above {
                self.above = above;
                self.recalls += 1;
                self.moment(bridge, scale, events);
            }
        }
    }

    /// Whether a move of the pointer may ask the head again: in full screen, the head held by the
    /// setting and not refused at this row, the detached bar not hidden yet, a call left (16.6).
    fn recalls_on_pointer(&self) -> bool {
        self.full_screen
            && self.settings.hold_head
            && self.held_out.is_none()
            && !self.bar_hidden
            && self.recalls < POINTER_RECALLS
    }

    /// Whether a move of the pointer may call the bridge at all: a head held (its signs), or a
    /// call left for the bar. Else it asks nothing.
    fn follows_pointer(&self) -> bool {
        self.held || self.recalls_on_pointer()
    }

    /// The signs put out if shown: the pointer gone, or the focus lost.
    pub(crate) fn leave(&mut self, bridge: &mut impl Bridge) {
        if self.inside {
            bridge.signs(false);
            self.inside = false;
        }
    }

    /// The head held given back, if one: the window closes.
    pub(crate) fn give_back(&mut self, bridge: &mut impl Bridge) {
        if self.held {
            bridge.release();
            (self.held, self.inside) = (false, false);
        }
    }

    /// The menu bar `height` seen on `screen` out of full screen, kept for it.
    fn keep_seen(&mut self, screen: Option<u32>, height: f64) {
        self.last_bar_pt = Some(height);
        let Some(screen) = screen else {
            return;
        };
        match self.seen.iter_mut().find(|(one, _)| *one == screen) {
            Some(kept) => kept.1 = height,
            None => self.seen.push((screen, height)),
        }
    }

    /// The buttons placed on the line of the header by the system's own calls (F35), the corner
    /// even (asked again at once if the first answer shows it is not).
    fn place(&mut self, bridge: &mut impl Bridge, scale: f64, events: &mut EventsLog) {
        let tolerance = theme::SYSTEM_BUTTONS_TOLERANCE;
        let line = row(scale, self.left_pt);
        let mut placed = bridge.place(&line, tolerance);
        if let Ok(ButtonsPlacement::Placed { buttons_pt, .. }) = &placed
            && let Some(left) = even_left(button_group(buttons_pt), &line, tolerance)
        {
            self.left_pt = Some(left);
            placed = bridge.place(&row(scale, self.left_pt), tolerance);
        }
        let answer = match &placed {
            Ok(ButtonsPlacement::Placed {
                buttons_pt, moved, ..
            }) => Answer::Placed(button_group(buttons_pt), *moved),
            Ok(ButtonsPlacement::SystemPlaced) => Answer::System,
            Ok(ButtonsPlacement::NoButtons) => Answer::None,
            Ok(ButtonsPlacement::Unplaced { as_before }) => Answer::Unplaced(*as_before),
            Err(code) => {
                self.write_failure(code);
                Answer::Failed(code)
            }
        };
        self.tell(answer, events);
    }

    /// The first failure of a run, on the error output.
    fn write_failure(&mut self, code: &str) {
        if !self.failure_written {
            self.failure_written = true;
            eprintln!("p2-apercu: the buttons of the window left where they are: {code}");
        }
    }

    /// `answer` told in `events` if it changed.
    fn tell(&mut self, answer: Answer, events: &mut EventsLog) {
        if self.told != Some(answer) {
            events.fact(format_args!("system buttons: {answer:?}"));
            self.told = Some(answer);
        }
    }
}

/// The bridge of a window of the editor: its handle, on the main thread, and the head it holds.
struct WindowBridge<'w> {
    window: &'w Window,
    handle: WindowHandle<'w>,
    main: MainThreadMarker,
    head: &'w mut Option<FullScreenHead>,
}

impl Bridge for WindowBridge<'_> {
    fn band(&mut self) -> Option<MenuBand> {
        read_menu_band(&self.handle, self.main).ok()
    }

    fn screen(&self) -> Option<u32> {
        self.window
            .current_monitor()
            .map(|monitor| monitor.native_id())
    }

    fn place(
        &mut self,
        row: &SystemButtonsRow,
        tolerance_pt: f64,
    ) -> Result<ButtonsPlacement, &'static str> {
        let mut plan = RowPlan(ButtonsOnRow::new(*row, tolerance_pt));
        place_system_buttons(&self.handle, self.main, &mut plan).map_err(|error| error.code())
    }

    fn hold(
        &mut self,
        row: &SystemButtonsRow,
        tolerance_pt: f64,
    ) -> Result<HeadAnswer, &'static str> {
        let mut plan = HeadRowPlan(HeadOnRow::new(*row, tolerance_pt));
        hold_full_screen_head(&self.handle, self.main, &mut plan, self.head)
            .map_err(|error| error.code())
    }

    fn release(&mut self) {
        if let Some(head) = self.head.take() {
            // Never refused; what it gave back changes nothing the editor does.
            release_full_screen_head(self.main, head);
        }
    }

    fn signs(&mut self, shown: bool) {
        if let Some(head) = self.head.as_ref() {
            show_full_screen_signs(self.main, head, shown);
        }
    }
}

/// The buttons of the system of the main window and, in full screen, its head.
#[derive(Debug)]
pub(crate) struct SystemButtons {
    follow: Follow,
    /// The head held in full screen, if one: given back out of it, and when the window closes.
    head: Option<FullScreenHead>,
}

impl SystemButtons {
    /// Nothing asked yet, under `settings`.
    pub(crate) fn new(settings: FullScreenSettings) -> Self {
        Self {
            follow: Follow::new(settings),
            head: None,
        }
    }

    /// The band kept free at the top of the window, as last found.
    pub(crate) fn band(&self) -> Band {
        self.follow.band()
    }

    /// The settings it follows.
    pub(crate) fn settings(&self) -> FullScreenSettings {
        self.follow.settings
    }

    /// At a moment the system may have moved the buttons of `window` (15.4): see
    /// [`Follow::moment`]. Never fails: the buttons stay where they are.
    pub(crate) fn place(&mut self, window: &Window, events: &mut EventsLog) {
        let scale = window.scale_factor();
        self.with_bridge(window, events, |follow, bridge, events| {
            follow.moment(bridge, scale, events);
        });
    }

    /// At a wait of the loop at `now`, the full screen of `window` as its own flag says it: see
    /// [`Follow::settle`]. Whether the flag, the full screen or the band changed.
    pub(crate) fn settle(&mut self, window: &Window, now: Instant, events: &mut EventsLog) -> bool {
        let window_full = window.fullscreen().is_some();
        if !self.follow.settles(window_full, now) {
            return false;
        }
        let scale = window.scale_factor();
        let mut changed = false;
        self.with_bridge(window, events, |follow, bridge, events| {
            changed = follow.settle(bridge, (window_full, now), (scale, events));
        });
        changed
    }

    /// When the loop must wake to look at the full screen again, if it must: see
    /// [`Follow::settle`].
    pub(crate) fn settle_due(&self) -> Option<Instant> {
        self.follow.settle_due()
    }

    /// The pointer of `window` at `at` (pixels from its top-left corner), or out of it: see
    /// [`Follow::pointer`]. Nothing asked of the system while no head is held nor asked again.
    pub(crate) fn pointer(
        &mut self,
        window: &Window,
        at: Option<(f64, f64)>,
        events: &mut EventsLog,
    ) {
        if !self.follow.follows_pointer() {
            return;
        }
        let scale = window.scale_factor();
        let at = at.map(|(x, y)| (x / scale, y / scale));
        self.with_bridge(window, events, |follow, bridge, events| {
            follow.pointer(bridge, at, (scale, events));
        });
    }

    /// The signs put out if shown: the focus of `window` lost.
    pub(crate) fn leave(&mut self, window: &Window, events: &mut EventsLog) {
        if self.follow.inside {
            self.with_bridge(window, events, |follow, bridge, _| follow.leave(bridge));
        }
    }

    /// The head held given back: `window` closes.
    pub(crate) fn give_back(&mut self, window: &Window, events: &mut EventsLog) {
        if self.head.is_some() {
            self.with_bridge(window, events, |follow, bridge, _| follow.give_back(bridge));
        }
    }

    /// `act` with the bridge of `window`, on the main thread; a failure to reach it is told once.
    fn with_bridge(
        &mut self,
        window: &Window,
        events: &mut EventsLog,
        act: impl FnOnce(&mut Follow, &mut WindowBridge<'_>, &mut EventsLog),
    ) {
        let reached = main_thread()
            .map_err(|error| error.code())
            .and_then(|main| {
                window
                    .window_handle()
                    .map(|handle| (main, handle))
                    .map_err(|_| "window.handle_unavailable")
            });
        match reached {
            Ok((main, handle)) => {
                let mut bridge = WindowBridge {
                    window,
                    handle,
                    main,
                    head: &mut self.head,
                };
                act(&mut self.follow, &mut bridge, events);
            }
            Err(code) => {
                self.follow.write_failure(code);
                self.follow.tell(Answer::Failed(code), events);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::{PhysicalPosition, PhysicalSize};
    use winit::event::DeviceId;
    use winit::window::Theme;

    /// The corner is even: once the buttons are read with their top at T, the row asked next has
    /// its left at T; a row at T already asks nothing again. At 1 and 2 pixels a point.
    #[test]
    fn the_first_button_is_as_far_from_the_side_as_the_buttons_are_from_the_top() {
        let tolerance = theme::SYSTEM_BUTTONS_TOLERANCE;
        for scale in [1.0, 2.0] {
            let first = row(scale, None);
            // The box of the buttons, 14 high, centred in the line of 28 laid at 6.
            let top = first.top_pt + (first.height_pt - 14.0) / 2.0;
            let group = [first.left_pt, top, 60.0, 14.0];
            let Some(left) = even_left(group, &first, tolerance) else {
                panic!("the corner is not even at {scale}: asked again");
            };
            let next = row(scale, Some(left));
            assert_eq!(next.left_pt, top, "at {scale}");
            assert_eq!(
                (next.top_pt, next.height_pt),
                (first.top_pt, first.height_pt)
            );
            assert_eq!(
                even_left([top, top, 60.0, 14.0], &next, tolerance),
                None,
                "at {scale}"
            );
        }
    }

    /// A new size (full screen in and out among them), a new theme, the focus gained or lost: the
    /// buttons are asked again; an image or a move of the pointer asks nothing. (A new density
    /// cannot be made outside the window library: it is in the same arm.)
    #[test]
    fn each_change_the_system_lays_its_buttons_out_at_asks_them_back_on_the_line() {
        for event in [
            WindowEvent::Resized(PhysicalSize::new(800, 600)),
            WindowEvent::ThemeChanged(Theme::Dark),
            WindowEvent::Focused(true),
            WindowEvent::Focused(false),
        ] {
            assert!(asks_placement(&event), "{event:?}");
        }
        for event in [
            WindowEvent::RedrawRequested,
            WindowEvent::CursorMoved {
                device_id: DeviceId::dummy(),
                position: PhysicalPosition::new(1.0, 1.0),
            },
        ] {
            assert!(!asks_placement(&event), "{event:?}");
        }
    }

    /// A band of a screen in full screen: no safe area, no band left by the system, the main menu
    /// reporting 24.
    fn full_screen_band() -> MenuBand {
        MenuBand {
            full_screen: true,
            menu_bar_reported: 24.0,
            scale: 2.0,
            ..MenuBand::default()
        }
    }

    #[test]
    fn the_band_kept_comes_from_each_source_in_its_order() {
        let band = full_screen_band();
        // (1) the bar seen on that screen out of full screen comes first.
        let seen = reserved_band(&band, (Some(37.0), Some(30.0)), true);
        assert_eq!((seen.pt, seen.source), (37.0, BandSource::Seen));
        // (2) then the height the main menu reports.
        let reported = reserved_band(&band, (None, Some(30.0)), true);
        assert_eq!((reported.pt, reported.source), (24.0, BandSource::Reported));
        // (3) then the last height found.
        let none_reported = MenuBand {
            menu_bar_reported: 0.0,
            ..band
        };
        let last = reserved_band(&none_reported, (None, Some(30.0)), true);
        assert_eq!((last.pt, last.source), (30.0, BandSource::Last));
        // (4) else nothing, said unknown.
        let unknown = reserved_band(&none_reported, (None, None), true);
        assert_eq!((unknown.pt, unknown.source), (0.0, BandSource::Unknown));
        // The band the system already leaves is taken off, never below zero.
        let left = MenuBand {
            left_by_system_pt: 10.0,
            ..band
        };
        assert_eq!(reserved_band(&left, (Some(37.0), None), true).pt, 27.0);
        let wide = MenuBand {
            left_by_system_pt: 50.0,
            ..band
        };
        assert_eq!(reserved_band(&wide, (Some(37.0), None), true).pt, 0.0);
        // A screen with a safe area at its top: the system's band, none kept by us.
        let housed = MenuBand {
            safe_top_pt: 32.0,
            left_by_system_pt: 32.0,
            ..band
        };
        let system = reserved_band(&housed, (Some(37.0), None), true);
        assert_eq!((system.pt, system.source), (0.0, BandSource::System));
        // The setting off: nothing.
        let off = reserved_band(&band, (Some(37.0), None), false);
        assert_eq!((off.pt, off.source), (0.0, BandSource::None));
    }

    /// The row of the tests of the plans: 40 points under a gutter of 6, the first button 6 points
    /// from the side.
    const PLAN_ROW: SystemButtonsRow = SystemButtonsRow {
        top_pt: 6.0,
        height_pt: 40.0,
        left_pt: 6.0,
    };

    /// The window of the tests of the plans, its width and height in points.
    const PLAN_WINDOW: [f64; 2] = [800.0, 500.0];

    /// The window's own three buttons as the system lays them out from the left: 14 by 16, 6
    /// points down, at gaps of 20 then 22 points.
    const SYSTEM_BUTTONS: [[f64; 4]; 3] = [
        [7.0, 6.0, 14.0, 16.0],
        [27.0, 6.0, 14.0, 16.0],
        [49.0, 6.0, 14.0, 16.0],
    ];

    /// `buttons`, each at the origin `origins` gives it, if one.
    fn moved_to(mut buttons: [[f64; 4]; 3], origins: [Option<[f64; 2]>; 3]) -> [[f64; 4]; 3] {
        for (button, origin) in buttons.iter_mut().zip(origins) {
            if let Some([left, top]) = origin {
                (button[0], button[1]) = (left, top);
            }
        }
        buttons
    }

    /// The plan of F35 the bridge is handed decides as the plan of `t3dd_platform`, every field
    /// copied: a title bar as the system lays it out gives a write; read back where it was written,
    /// it holds, and a new call there writes nothing; a button off it does not hold; rule R puts
    /// back the frames read first, which are then as before, and the place written is not. Red if
    /// a field of a copy is dropped or crossed.
    #[test]
    fn the_plan_of_the_title_bar_reaches_the_bridge_field_for_field() {
        let tolerance = theme::SYSTEM_BUTTONS_TOLERANCE;
        let bar = [0.0, 0.0, PLAN_WINDOW[0], 28.0];
        let read = TitleBarRead {
            window_pt: PLAN_WINDOW,
            container_pt: bar,
            container_in_frame_pt: bar,
            buttons_pt: SYSTEM_BUTTONS,
        };
        let mut plan = RowPlan(ButtonsOnRow::new(PLAN_ROW, tolerance));
        assert!(plan.judge_alone());
        let TitleBarStep::Write { write, before } = plan.first(&read, None) else {
            panic!("a write was due on the system's place");
        };
        assert!(!before.from_right);
        assert_eq!(before.height_pt, bar[3]);
        assert_eq!(before.offsets_pt[1], [6.0, 27.0]);
        let back = TitleBarRead {
            container_pt: write.container_pt,
            container_in_frame_pt: write.container_pt,
            buttons_pt: moved_to(SYSTEM_BUTTONS, write.origins_pt.map(Some)),
            ..read
        };
        assert!(plan.holds(&back), "read back where it was written");
        let mut again = RowPlan(ButtonsOnRow::new(PLAN_ROW, tolerance));
        assert_eq!(again.first(&back, None), TitleBarStep::Keep);
        let mut off = back;
        off.buttons_pt[1][0] += 2.0;
        assert!(!plan.holds(&off), "a button off the place written");
        let put = plan.put_back(&back);
        assert_eq!(put.container_pt, bar);
        assert_eq!(put.origins_pt, SYSTEM_BUTTONS.map(|b| [b[0], b[1]]));
        assert!(plan.as_before(&read));
        assert!(!plan.as_before(&back));
    }

    /// The plan of F36 the bridge is handed decides as the plan of `t3dd_platform`, every field
    /// copied: buttons just made are written on the row, minimize greyed, the bar found hidden and
    /// its values kept as read; read back where they were written they hold, covered they do not;
    /// the same bar held, hidden, asks nothing more; a bar replaced in its window gives back the
    /// part not shared; no gap of the system is « not held », not a refusal. Red if a field of a
    /// copy is dropped or crossed, or the gap is answered otherwise.
    #[test]
    fn the_plan_of_the_head_reaches_the_bridge_field_for_field() {
        let tolerance = theme::SYSTEM_BUTTONS_TOLERANCE;
        // Two values that differ, so that a crossing shows.
        let shown = BarValues {
            hidden: false,
            ignores_mouse: true,
        };
        let hidden = BarValues {
            hidden: true,
            ignores_mouse: true,
        };
        let made = HeadRead {
            window_pt: PLAN_WINDOW,
            system_buttons_pt: SYSTEM_BUTTONS,
            buttons_pt: [[0.0, 0.0, 14.0, 16.0]; 3],
            made: true,
            minimise_enabled: true,
            covered: [false; 3],
            bar: BarRead::Guarded(shown),
            held_bar: HeldBarRead::None,
        };
        let mut plan = HeadRowPlan(HeadOnRow::new(PLAN_ROW, tolerance));
        assert!(plan.judge_alone());
        let HeadStep::Write(write) = plan.first(&made) else {
            panic!("a write was due on buttons just made");
        };
        assert!(write.origins_pt.iter().all(Option::is_some));
        assert!(write.grey_minimise && write.hide_bar);
        assert_eq!(write.keep_bar, Some(shown));
        assert_eq!(write.give_back_held, [false, false]);
        let buttons_pt = moved_to(made.buttons_pt, write.origins_pt);
        assert_eq!(buttons_pt[0][0], PLAN_ROW.left_pt);
        assert!(plan.holds(&HeadBack {
            buttons_pt,
            covered: [false; 3],
        }));
        assert!(!plan.holds(&HeadBack {
            buttons_pt,
            covered: [false, true, false],
        }));
        // Held: the same bar, hidden, asks nothing.
        let held = HeadRead {
            buttons_pt,
            made: false,
            minimise_enabled: false,
            bar: BarRead::Guarded(hidden),
            held_bar: HeldBarRead::Held {
                same_window: true,
                same_content: true,
                kept: shown,
            },
            ..made
        };
        let mut again = HeadRowPlan(HeadOnRow::new(PLAN_ROW, tolerance));
        assert_eq!(again.first(&held), HeadStep::Keep);
        // The bar rebuilt in its window alone: that part given back, the content's kept.
        let rebuilt = HeadRead {
            bar: BarRead::Guarded(shown),
            held_bar: HeldBarRead::Held {
                same_window: false,
                same_content: true,
                kept: hidden,
            },
            ..held
        };
        let mut rebuilt_plan = HeadRowPlan(HeadOnRow::new(PLAN_ROW, tolerance));
        let HeadStep::Write(write) = rebuilt_plan.first(&rebuilt) else {
            panic!("a write was due on a bar rebuilt");
        };
        assert_eq!(write.give_back_held, [false, true]);
        assert_eq!(write.keep_bar, Some(hidden));
        // No gap between the window's own buttons: not held, nothing written.
        let no_gap = HeadRead {
            system_buttons_pt: [SYSTEM_BUTTONS[0]; 3],
            ..made
        };
        let mut gapless = HeadRowPlan(HeadOnRow::new(PLAN_ROW, tolerance));
        assert_eq!(
            gapless.first(&no_gap),
            HeadStep::Unheld(UnheldWhy::NoSystemGap)
        );
    }

    /// The calls a double of the bridge gets.
    #[derive(Debug, Default)]
    struct Double {
        band: MenuBand,
        bar: Option<BarState>,
        refuse: bool,
        no_buttons: bool,
        unheld: Option<UnheldWhy>,
        places: usize,
        holds: Vec<SystemButtonsRow>,
        releases: usize,
        signs: Vec<bool>,
        holding: bool,
    }

    /// The frames of three buttons 14 points wide and high, 23 points apart, the first with its
    /// top-left corner at `left`, `top`: their group is 60 by 14.
    const fn three_at(left: f64, top: f64) -> [[f64; 4]; 3] {
        [
            [left, top, 14.0, 14.0],
            [left + 23.0, top, 14.0, 14.0],
            [left + 46.0, top, 14.0, 14.0],
        ]
    }

    /// The frames of the three buttons of the head the double answers, and their group, in points.
    const HELD: [[f64; 4]; 3] = three_at(12.0, 30.0);
    const GROUP: [f64; 4] = [12.0, 30.0, 60.0, 14.0];

    impl Bridge for Double {
        fn band(&mut self) -> Option<MenuBand> {
            Some(self.band)
        }

        fn screen(&self) -> Option<u32> {
            Some(1)
        }

        fn place(
            &mut self,
            row: &SystemButtonsRow,
            _tolerance_pt: f64,
        ) -> Result<ButtonsPlacement, &'static str> {
            self.places += 1;
            Ok(if self.band.full_screen {
                ButtonsPlacement::SystemPlaced
            } else {
                ButtonsPlacement::Placed {
                    buttons_pt: three_at(row.left_pt, row.left_pt),
                    moved: false,
                    before: None,
                }
            })
        }

        fn hold(
            &mut self,
            row: &SystemButtonsRow,
            _tolerance_pt: f64,
        ) -> Result<HeadAnswer, &'static str> {
            self.holds.push(*row);
            if self.refuse {
                return Err("gpu.surface.button_row_invalid");
            }
            if self.no_buttons {
                return Ok(HeadAnswer::NoButtons);
            }
            if let Some(why) = self.unheld {
                return Ok(HeadAnswer::Unheld { why });
            }
            self.holding = true;
            Ok(HeadAnswer::Held {
                buttons_pt: HELD,
                bar: self.bar.unwrap_or(BarState::Hidden),
                wrote: true,
            })
        }

        fn release(&mut self) {
            self.releases += 1;
            self.holding = false;
        }

        fn signs(&mut self, shown: bool) {
            self.signs.push(shown);
        }
    }

    fn events() -> EventsLog {
        EventsLog::off()
    }

    /// The full screen entered then left by the system, as winit tells it: the window's flag on as
    /// the entry starts, off once the exit has ended, and no event of the window at either end.
    /// The loop waits often (an image every 8 ms) while the animation of the entry lasts 0,8 s,
    /// the system answering « no buttons » through it.
    #[test]
    fn the_waits_of_the_loop_hold_the_head_at_the_end_of_the_entry_and_give_it_back_once_out() {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut events = events();
        let mut bridge = Double {
            band: MenuBand {
                menu_shown_pt: 37.0,
                ..MenuBand::default()
            },
            ..Double::default()
        };
        let mut wait = |follow: &mut Follow, bridge: &mut Double, full: (bool, Instant)| {
            follow.settle(bridge, full, (2.0, &mut events))
        };
        let step = Duration::from_millis(8);
        let mut at = Instant::now();
        // The opening, out of full screen: the first wait looks once, then nothing is due.
        assert!(wait(&mut follow, &mut bridge, (false, at)));
        assert!(!wait(&mut follow, &mut bridge, (false, at + step)));
        assert_eq!(follow.settle_due(), None);
        // (1) The entry: the flag on, the system's style full screen, no buttons for 0,8 s.
        bridge.band = full_screen_band();
        let (entry, holds) = (at + Duration::from_secs(1), bridge.holds.len());
        let mut changes = 0;
        at = entry;
        while at < entry + Duration::from_secs(2) {
            bridge.no_buttons = at < entry + Duration::from_millis(800);
            changes += usize::from(wait(&mut follow, &mut bridge, (true, at)));
            at += step;
        }
        assert!(
            follow.held && bridge.holding,
            "the head held at the end of the entry"
        );
        assert!(follow.band().pt > 0.0);
        // Asked at the looks alone, spaced over the animation, never at each wait; the editor
        // follows and paints again for what changed alone: the flag, then the band once held.
        let asked = bridge.holds.len() - holds;
        assert!(asked <= usize::from(SETTLE_LOOKS), "{asked} looks");
        assert_eq!(changes, 2);
        assert_eq!(follow.settle_due(), None, "nothing to wake for once held");
        // (2) The menu bar shown and hidden: the waits ask nothing more.
        let holds = bridge.holds.len();
        bridge.band.menu_shown_pt = 24.0;
        for _ in 0..2 * SETTLE_LOOKS {
            assert!(!wait(&mut follow, &mut bridge, (true, at)));
            at += SETTLE_EVERY;
        }
        assert_eq!(bridge.holds.len(), holds);
        // (3) The exit: a resize during its animation, the style still full screen, holds the head
        // again; then the exit ends with no event: the next wait gives it back at once, the band
        // gone, nothing left to wake for.
        follow.moment(&mut bridge, 2.0, &mut self::events());
        assert!(follow.held);
        bridge.band = MenuBand::default();
        assert!(wait(&mut follow, &mut bridge, (false, at)));
        assert!(!follow.held && !bridge.holding, "one set of buttons");
        assert!(!follow.full_screen);
        assert_eq!(follow.band(), Band::NONE);
        assert_eq!(follow.settle_due(), None);
        assert!(!wait(&mut follow, &mut bridge, (false, at + step)));
        // (4) An entry the system never lets hold: the looks end, nothing wakes the loop then.
        bridge.band = full_screen_band();
        bridge.no_buttons = true;
        let holds = bridge.holds.len();
        for _ in 0..1000 {
            at += step;
            wait(&mut follow, &mut bridge, (true, at));
        }
        assert_eq!(bridge.holds.len() - holds, usize::from(SETTLE_LOOKS));
        assert_eq!(follow.settle_due(), None, "no wake without end");
    }

    #[test]
    fn in_full_screen_the_head_is_held_on_the_line_moved_down_by_the_band_and_given_back_out_of_it()
    {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut events = events();
        // Out of full screen, the menu bar seen at 37: the buttons placed by the system's calls.
        let mut bridge = Double {
            band: MenuBand {
                menu_shown_pt: 37.0,
                ..MenuBand::default()
            },
            ..Double::default()
        };
        follow.moment(&mut bridge, 2.0, &mut events);
        assert!(bridge.places > 0 && bridge.holds.is_empty());
        assert_eq!(follow.band().pt, 0.0);
        // In full screen: the head held on the line moved down by the bar seen, F35 not called.
        bridge.band = full_screen_band();
        let places = bridge.places;
        follow.moment(&mut bridge, 2.0, &mut events);
        assert_eq!(bridge.places, places, "F35 is not called in full screen");
        let line = row(2.0, follow.left_pt);
        assert_eq!(
            bridge.holds.last().map(|row| row.top_pt),
            Some(line.top_pt + 37.0)
        );
        assert_eq!(follow.band().source, BandSource::Seen);
        // Out of it: the head given back first, then F35.
        bridge.band = MenuBand::default();
        follow.moment(&mut bridge, 2.0, &mut events);
        assert_eq!(bridge.releases, 1);
        assert!(bridge.places > places);
        assert_eq!(follow.band(), Band::NONE);
    }

    #[test]
    fn the_head_held_off_calls_nothing_of_the_full_screen() {
        let settings = FullScreenSettings {
            hold_head: false,
            ..FullScreenSettings::DEFAULT
        };
        let mut follow = Follow::new(settings);
        let mut events = events();
        let mut bridge = Double {
            band: full_screen_band(),
            bar: Some(BarState::NotFound),
            ..Double::default()
        };
        follow.moment(&mut bridge, 2.0, &mut events);
        for y in [5.0, 100.0, 5.0, 100.0] {
            follow.pointer(&mut bridge, Some((20.0, y)), (2.0, &mut events));
        }
        follow.pointer(&mut bridge, None, (2.0, &mut events));
        assert!(bridge.holds.is_empty() && bridge.signs.is_empty() && bridge.releases == 0);
        assert!(bridge.places > 0, "the system's buttons, as before");
        assert_eq!(follow.band(), Band::NONE);
    }

    #[test]
    fn the_signs_follow_the_pointer_over_the_group_and_a_move_inside_calls_nothing() {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut events = events();
        let mut bridge = Double {
            band: full_screen_band(),
            ..Double::default()
        };
        follow.moment(&mut bridge, 2.0, &mut events);
        let inside = (GROUP[0] + 5.0, GROUP[1] + 5.0);
        for at in [
            Some((300.0, 300.0)),
            Some(inside),
            Some((inside.0 + 1.0, inside.1)),
            Some((300.0, 300.0)),
            Some(inside),
            None,
        ] {
            follow.pointer(&mut bridge, at, (2.0, &mut events));
        }
        assert_eq!(bridge.signs, [true, false, true, false]);
        // The focus lost while over the group: the signs put out.
        follow.pointer(&mut bridge, Some(inside), (2.0, &mut events));
        follow.leave(&mut bridge);
        assert_eq!(bridge.signs.last(), Some(&false));
        // The signs off by the setting: never shown.
        let mut quiet = Follow::new(FullScreenSettings {
            hover_signs: false,
            ..FullScreenSettings::DEFAULT
        });
        let mut bridge = Double {
            band: full_screen_band(),
            ..Double::default()
        };
        quiet.moment(&mut bridge, 2.0, &mut events);
        quiet.pointer(&mut bridge, Some(inside), (2.0, &mut events));
        assert!(bridge.signs.is_empty());
    }

    #[test]
    fn the_calls_for_a_bar_not_hidden_are_two_at_most_and_a_refusal_holds_out_until_a_new_row() {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut events = events();
        let mut bridge = Double {
            band: full_screen_band(),
            bar: Some(BarState::NotFound),
            ..Double::default()
        };
        follow.moment(&mut bridge, 2.0, &mut events);
        // Moves under the top of the header call nothing; up then down, once each; no more.
        for y in [100.0, 120.0, 5.0, 100.0, 5.0, 100.0, 5.0] {
            follow.pointer(&mut bridge, Some((300.0, y)), (2.0, &mut events));
        }
        assert_eq!(bridge.holds.len(), 1 + 2, "{:?}", bridge.holds.len());
        // A refusal: the head given back, nothing asked again at that row, asked at a new one.
        let mut refused = Follow::new(FullScreenSettings::DEFAULT);
        let mut bridge = Double {
            band: full_screen_band(),
            refuse: true,
            ..Double::default()
        };
        refused.moment(&mut bridge, 2.0, &mut events);
        refused.moment(&mut bridge, 2.0, &mut events);
        assert_eq!(bridge.holds.len(), 1);
        refused.moment(&mut bridge, 1.0, &mut events);
        assert_eq!(bridge.holds.len(), 2, "a new row");
    }

    /// In full screen, a head held then not held because the system let the window's own buttons
    /// go (16.16 (a), the original buttons kept by the head): the head given back, no band kept,
    /// the answer told with its reason, nothing asked again at that row; asked at a new one.
    #[test]
    fn a_head_unheld_for_the_window_buttons_gone_is_given_back_and_told_with_its_reason() {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut events = events();
        let mut bridge = Double {
            band: full_screen_band(),
            ..Double::default()
        };
        follow.moment(&mut bridge, 2.0, &mut events);
        assert!(follow.held && follow.band().pt > 0.0);
        bridge.unheld = Some(UnheldWhy::SystemButtonsGone);
        follow.moment(&mut bridge, 2.0, &mut events);
        assert_eq!(
            follow.told,
            Some(Answer::Unheld(UnheldWhy::SystemButtonsGone))
        );
        assert!(!follow.held && !bridge.holding, "the head given back");
        assert_eq!(bridge.releases, 1);
        assert_eq!(follow.band(), Band::NONE);
        let holds = bridge.holds.len();
        follow.moment(&mut bridge, 2.0, &mut events);
        assert_eq!(bridge.holds.len(), holds, "not asked again at that row");
        follow.moment(&mut bridge, 1.0, &mut events);
        assert_eq!(bridge.holds.len(), holds + 1, "asked at a new row");
    }

    /// In full screen, the system answering « no buttons » (its animation going on): no band kept,
    /// yet the pointer going up into the band the head was asked under asks it again, and holds it
    /// once the system gives its buttons.
    #[test]
    fn the_pointer_asks_the_head_again_after_an_answer_with_no_buttons() {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut events = events();
        let mut bridge = Double {
            band: full_screen_band(),
            no_buttons: true,
            ..Double::default()
        };
        follow.moment(&mut bridge, 2.0, &mut events);
        assert!(!follow.held);
        assert_eq!(follow.band(), Band::NONE);
        bridge.no_buttons = false;
        for y in [100.0, 5.0] {
            follow.pointer(&mut bridge, Some((300.0, y)), (2.0, &mut events));
        }
        assert_eq!(bridge.holds.len(), 2, "asked again by the pointer");
        assert!(follow.held && follow.band().pt > 0.0);
    }

    #[test]
    fn a_move_of_the_pointer_in_full_screen_allocates_nothing() {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut events = events();
        let mut bridge = Double {
            band: full_screen_band(),
            signs: Vec::with_capacity(1024),
            ..Double::default()
        };
        follow.moment(&mut bridge, 2.0, &mut events);
        let inside = (GROUP[0] + 5.0, GROUP[1] + 5.0);
        let counted = allocation_counter::measure(|| {
            for index in 0..400 {
                let at = if index % 2 == 0 {
                    inside
                } else {
                    (300.0, 300.0)
                };
                follow.pointer(&mut bridge, Some(at), (2.0, &mut events));
            }
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert_eq!(bridge.signs.len(), 400);
    }
}
