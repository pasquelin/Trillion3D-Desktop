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
//!
//! The exit from the full screen (16.17 (d), (n)): while winit says the window in full screen and
//! its style does not (a transition), nothing is called; at the « out » of winit, the head is
//! given back with the plan of `t3dd_platform`, then the buttons placed (F35). An exit asked by a
//! command goes by the message of the system's menu (`leave_full_screen`), is kept while an entry
//! starts, and is sent again at its bound while the system has not taken it.

use std::time::{Duration, Instant};

use raw_window_handle::{HasWindowHandle, WindowHandle};
use t3dd_metal_bridge::{
    BarRead, BarState, BarValues, ButtonsPlacement, ContentIn, FullScreenHead, GiveBackOrder,
    GiveBackPlan, GiveBackRead, HeadAnswer, HeadBack, HeadGivenBack, HeadPlan, HeadRead, HeadStep,
    HeadWrite, HeldBarRead, MainThreadMarker, MenuBand, PlaceNumbers, TitleBarPlan, TitleBarRead,
    TitleBarStep, TitleBarWrite, UnheldWhy, hold_full_screen_head, leave_full_screen, main_thread,
    place_system_buttons, read_menu_band, release_full_screen_head, show_full_screen_signs,
};
use t3dd_platform::{
    BarWindowReading, ButtonsOnRow, ContentPlace, DetachedBarReading, DetachedBarValues,
    GiveBackReading, HeadDecision, HeadOnRow, HeadReadBack, HeadReading, HeldBarReading,
    MenuBandReading, ReservedBand, SystemButtonsRow, TitleBarDecision, TitleBarReading,
    TitleBarWriting, bar_window_to_put_away, button_group, reserved_menu_band,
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

/// Fixed (format): the four numbers of a frame, `[left, top, width, height]`.
const FRAME_SIDES: usize = 4;

/// A frame in points, `[left, top, width, height]`.
type Frame = [f64; FRAME_SIDES];

/// The margin the first button wants from the window's starting side once the buttons are at
/// `group_pt` (`[left, top, width, height]`, points), asked `row`: as much as the room over them,
/// so that the corner is even; `None` when it is so already, within `tolerance_pt`.
pub(crate) fn even_left(group_pt: Frame, row: &SystemButtonsRow, tolerance_pt: f64) -> Option<f64> {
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
    /// Fixed (format): each fill, and its name on the command line.
    pub(crate) const NAMED: [(Self, &'static str); 2] =
        [(Self::Black, "black"), (Self::Header, "header")];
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
    /// How long an exit asked holds « exit already under way » while the style of the window
    /// keeps the full screen; past it, the exit is sent again (`exit_answer_wait_ms`, 16.17 (d)).
    pub(crate) exit_answer_wait: Duration,
    /// How long, in bounds after the first send, an exit the system did not take is sent again
    /// (`exit_resend_span_ms`, 16.17 (n)).
    pub(crate) exit_resend_span: Duration,
    /// The calls the pointer may make at the top of the header (`pointer_recalls`, 16.6).
    pub(crate) pointer_recalls: u8,
    /// The looks at the system while the full screen settles, at most (`settle_looks`).
    pub(crate) settle_looks: u8,
    /// How often the system is looked at while the full screen settles (`settle_every_ms`).
    pub(crate) settle_every: Duration,
}

impl FullScreenSettings {
    /// The defaults of 16.7: the maintainer's ask, the head held, the band kept, the signs shown,
    /// the band black; and those of the exit of 16.17: those of the settings
    /// `system_ui.full_screen.*`.
    pub(crate) const DEFAULT: Self = {
        use crate::settings::FullScreenSettings as Declared;
        use crate::settings::SystemButtonsSettings as Rules;
        Self {
            hold_head: Declared::HOLD_HEAD_DEFAULT,
            reserve_menu_band: Declared::RESERVE_MENU_BAND_DEFAULT,
            hover_signs: Declared::HOVER_SIGNS_DEFAULT,
            band_fill: BandFill::Black,
            exit_answer_wait: Duration::from_millis(Declared::EXIT_ANSWER_WAIT_MS_DEFAULT),
            exit_resend_span: Duration::from_millis(Declared::EXIT_RESEND_SPAN_MS_DEFAULT),
            pointer_recalls: Rules::POINTER_RECALLS_DEFAULT,
            settle_looks: Rules::SETTLE_LOOKS_DEFAULT,
            settle_every: Duration::from_millis(Rules::SETTLE_EVERY_MS_DEFAULT),
        }
    };

    /// The values of the settings `declared` (`system_ui.full_screen.*`) and of the editor's rules
    /// of the buttons `rules` (`editor.system_buttons.*`).
    pub(crate) fn of(
        declared: &crate::settings::FullScreenSettings,
        rules: &crate::settings::SystemButtonsSettings,
    ) -> Self {
        Self {
            hold_head: declared.hold_head,
            reserve_menu_band: declared.reserve_menu_band,
            hover_signs: declared.hover_signs,
            band_fill: match declared.band_fill {
                crate::settings::BandFillChoice::Black => BandFill::Black,
                crate::settings::BandFillChoice::Header => BandFill::Header,
            },
            exit_answer_wait: Duration::from_millis(declared.exit_answer_wait_ms),
            exit_resend_span: Duration::from_millis(declared.exit_resend_span_ms),
            pointer_recalls: rules.pointer_recalls,
            settle_looks: rules.settle_looks,
            settle_every: Duration::from_millis(rules.settle_every_ms),
        }
    }

    /// The resends an exit is allowed, fixed at its first send: the span over the bound, rounded
    /// down (16.17 (n) (2)).
    fn resends(&self) -> u32 {
        let wait = self.exit_answer_wait.as_millis();
        let count = self
            .exit_resend_span
            .as_millis()
            .checked_div(wait)
            .unwrap_or(0);
        u32::try_from(count).unwrap_or(u32::MAX)
    }
}

/// The bridge's reading of the band of the menu bar, copied for the engine's computing of the band
/// to keep free (16.15 (a)): five fields, nothing decided.
fn menu_band_reading(band: &MenuBand) -> MenuBandReading {
    MenuBandReading {
        full_screen: band.full_screen,
        left_by_system_pt: band.left_by_system_pt,
        menu_bar_reported: band.menu_bar_reported,
        safe_top_pt: band.safe_top_pt,
        scale: band.scale,
    }
}

/// The height in points of the band kept free at the top, `band`: zero when none is kept (out of
/// full screen, the setting off, or no head held: `none` of 16.7).
fn band_height(band: Option<ReservedBand>) -> f64 {
    band.map_or(0.0, |band| band.pt)
}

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
    /// The head held given back, if one, the exit from the full screen said finished or not (the
    /// plan of the giving back, 16.17 (d)); what it gave back.
    fn release(&mut self, exit_finished: bool) -> Option<HeadGivenBack>;
    /// Close and zoom of the head held in relief, or out of it.
    fn signs(&mut self, shown: bool);
    /// The full screen left by the message of the system's menu, sent only while the style of the
    /// window has it: whether it was sent.
    fn leave(&mut self) -> Result<bool, &'static str>;
}

/// What an exit from the full screen asked by a command came to (16.17 (d) (i), (ii)), as the
/// journal tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExitAnswer {
    /// Winit says the window out of the full screen: nothing to do, nothing kept.
    NotFullScreen,
    /// The message of the system's menu sent.
    Sent,
    /// An exit is under way (ours within its bound or its resends, or the style lost): nothing
    /// sent.
    UnderWay,
    /// An entry is starting: the exit kept, sent once the entry is posed.
    KeptUntilEntered,
    /// The call failed: the window stays as it is.
    Failed(&'static str),
}

impl ExitAnswer {
    /// Whether the call failed: the window stays in full screen.
    fn is_failed(self) -> bool {
        matches!(self, Self::Failed(_))
    }
}

/// An exit sent and not yet seen taken: when its next turn is due, the resends left (fixed at the
/// first send) and the sends made (16.17 (n)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExitSent {
    due: Instant,
    resends_left: u32,
    sends: u32,
}

/// Where an exit from the full screen asked by a command stands (16.17 (d), (n)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExitState {
    /// None asked, or the one asked ended.
    Idle,
    /// Asked while an entry starts: sent once the entry is posed.
    Kept,
    /// Sent and not yet seen taken.
    Sent(ExitSent),
}

/// What a call answered, as the journal tells it: told when it changes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    /// At the row: the rectangle of the three, and whether the call moved them.
    Placed(Frame, bool),
    /// Where the system put them (full screen, the head not held).
    System,
    /// No buttons to place.
    None,
    /// Not placed; whether they are as before the call.
    Unplaced(bool),
    /// In full screen, the head held: the rectangle of the three, the detached bar, the band kept
    /// (none, the setting off).
    Held(Frame, BarState, Option<ReservedBand>),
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
    group_pt: Frame,
    inside: bool,
    /// The scale of the row the head was refused or not held at: nothing is asked again at it
    /// before the full screen is left or a new row comes.
    held_out: Option<f64>,
    /// The menu bar seen out of full screen, by screen; and the last height found.
    seen: Vec<(u32, f64)>,
    last_bar_pt: Option<f64>,
    /// The band kept free at the top, as the engine's [`reserved_menu_band`] gives it (none: out of
    /// full screen, the setting off, or no head held); and the one the head was last asked under
    /// in full screen, kept when the system answered with no head (no buttons yet): the pointer
    /// crossing it asks the head again.
    band: Option<ReservedBand>,
    asked_band: Option<ReservedBand>,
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
    /// Whether the window was in transition at the last reading: winit saying it in full screen,
    /// its style not (16.17 (d)). `full_screen` then keeps the style from before: in full screen,
    /// an exit under way; out of it, an entry starting.
    transition: bool,
    /// The exit asked by a command: kept while an entry starts, or sent and not yet seen taken.
    exit: ExitState,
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
            group_pt: [0.0; FRAME_SIDES],
            inside: false,
            held_out: None,
            seen: Vec::new(),
            last_bar_pt: None,
            band: None,
            asked_band: None,
            bar_hidden: false,
            above: false,
            recalls: 0,
            window_full: None,
            settle_looks: 0,
            settle_due: None,
            transition: false,
            exit: ExitState::Idle,
        }
    }

    /// Whether a wait of the loop at `now` with the window's flag of the full screen `window_full`
    /// asks the system anything: the flag changed, the window is in transition (its style read
    /// again at each wait until it ends), or a look is due.
    fn settles(&self, window_full: bool, now: Instant) -> bool {
        self.window_full != Some(window_full)
            || self.transition
            || self.settle_due.is_some_and(|due| now >= due)
    }

    /// When the loop must wake to look at the system again, if it must.
    pub(crate) fn settle_due(&self) -> Option<Instant> {
        self.settle_due
    }

    /// At a wait of the loop at `now`, the window's own flag of the full screen `window_full`: a
    /// change since the last wait (the entry started, the exit ended, which no event of the window
    /// tells) asks the moment of the system at once; while the system's style does not say the
    /// same yet, or the head is not held in full screen, it is asked again every `settle_every`,
    /// `settle_looks` times at most (`system_ui.full_screen.*`; a refusal then is no refusal of the
    /// row: the animation may be going on). In transition, the style is read again at each wait,
    /// the looks left untouched. The flag turned off is the « out » of winit (16.17 (d)): the exit
    /// sent or kept ends there. Whether the flag, the full screen the system says or the band
    /// changed: only then the editor follows and paints again. Nothing else: a comparison.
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
        let flag_changed = self.window_full != Some(window_full);
        let looks = flag_changed || self.settle_due.is_some_and(|due| now >= due);
        if flag_changed {
            if self.window_full == Some(true) {
                events.fact(format_args!("full screen: out, as winit says it"));
                self.exit_ends(events);
            }
            self.window_full = Some(window_full);
            self.settle_looks = self.settings.settle_looks;
        }
        if looks {
            self.settle_looks = self.settle_looks.saturating_sub(1);
        }
        self.held_out = None;
        self.moment(bridge, (window_full, scale), events);
        let settled = !self.transition
            && self.full_screen == window_full
            && (!window_full || self.held || !self.settings.hold_head);
        if settled {
            self.settle_due = None;
        } else if looks {
            self.settle_due = (self.settle_looks > 0).then(|| now + self.settings.settle_every);
        }
        (self.window_full, self.full_screen, self.band) != before
    }

    /// When the loop must wake for the exit sent, if one: its next turn (16.17 (n) (3)).
    pub(crate) fn exit_due(&self) -> Option<Instant> {
        match self.exit {
            ExitState::Sent(sent) => Some(sent.due),
            ExitState::Idle | ExitState::Kept => None,
        }
    }

    /// Whether a wait at `now` has a turn of the exit to make: a kept exit waiting for the entry
    /// to be posed, or the bound of the exit sent reached.
    fn exit_waits(&self, now: Instant) -> bool {
        match self.exit {
            ExitState::Idle => false,
            ExitState::Kept => true,
            ExitState::Sent(sent) => now >= sent.due,
        }
    }

    /// A turn of the exit, at a wait of the loop at `now`, after [`Follow::settle`] (16.17 (d)
    /// (ii), (n)): the exit kept sent once winit and the style both say the full screen; the exit
    /// sent and not taken at its bound sent again, while resends are left; none left, the style
    /// read, and the exit given up if it keeps the full screen. The guard of the bridge answering
    /// that the style lost the full screen, the exit is under way: nothing more is sent. Whether
    /// the exit was given up or refused with the window still in full screen, so that the editor
    /// reads its flag again (a next command starts over, 16.17 (n)).
    pub(crate) fn exit_turn(
        &mut self,
        bridge: &mut impl Bridge,
        (window_full, now): (bool, Instant),
        events: &mut EventsLog,
    ) -> bool {
        if !self.exit_waits(now) {
            return false;
        }
        if !window_full {
            self.exit_ends(events);
            return false;
        }
        match self.exit {
            ExitState::Kept if !self.transition && self.full_screen => {
                events.fact(format_args!(
                    "full screen exit: the entry posed, the exit kept sent"
                ));
                self.send_exit(bridge, now, (self.settings.resends(), 1), events)
                    .is_failed()
            }
            ExitState::Idle | ExitState::Kept => false,
            ExitState::Sent(sent) if sent.resends_left == 0 => {
                self.exit = ExitState::Idle;
                let kept_full = bridge.band().is_some_and(|band| band.full_screen);
                if kept_full {
                    events.fact(format_args!(
                        "full screen exit: given up after {} sends, the style still full screen",
                        sent.sends
                    ));
                } else {
                    events.fact(format_args!("full screen exit: under way, the style lost"));
                }
                kept_full
            }
            // Ignored by the system: sent again.
            ExitState::Sent(sent) => self
                .send_exit(bridge, now, (sent.resends_left - 1, sent.sends + 1), events)
                .is_failed(),
        }
    }

    /// An exit from the full screen asked by a command, winit saying the window in full screen or
    /// not (`window_full`), at `now` (16.17 (d) (i), (ii)): the style read first, nothing written;
    /// out of full screen, nothing; an exit under way (sent and not past its turn, or the style
    /// lost), nothing sent; an entry starting, the exit kept, one only; else the message of the
    /// system's menu sent, the resends allowed fixed, the next turn asked one bound later.
    pub(crate) fn leave_asked(
        &mut self,
        bridge: &mut impl Bridge,
        (window_full, now): (bool, Instant),
        events: &mut EventsLog,
    ) -> ExitAnswer {
        let answer = if window_full {
            let was_in_transition = self.transition;
            self.read_style(bridge, window_full, events);
            // The transition ended here, before the wait that would have held the head: the style
            // says the full screen, and that wait looks again at once.
            if was_in_transition && !self.transition {
                self.full_screen = true;
                self.settle_due = Some(now);
            }
            if matches!(self.exit, ExitState::Sent(_)) || (self.transition && self.full_screen) {
                ExitAnswer::UnderWay
            } else if self.transition {
                self.exit = ExitState::Kept;
                ExitAnswer::KeptUntilEntered
            } else {
                self.send_exit(bridge, now, (self.settings.resends(), 1), events)
            }
        } else {
            ExitAnswer::NotFullScreen
        };
        events.fact(format_args!("full screen exit asked: {answer:?}"));
        answer
    }

    /// The message of the system's menu sent for an exit, its send `sends` with `resends_left`
    /// resends after it (the first send: those the settings allow, 16.17 (n) (2)): sent, the next
    /// turn asked one bound later; the style already lost, an exit under way; nothing kept but a
    /// send made.
    fn send_exit(
        &mut self,
        bridge: &mut impl Bridge,
        now: Instant,
        (resends_left, sends): (u32, u32),
        events: &mut EventsLog,
    ) -> ExitAnswer {
        self.exit = ExitState::Idle;
        match bridge.leave() {
            Ok(true) => {
                let wait = self.settings.exit_answer_wait;
                self.exit = ExitState::Sent(ExitSent {
                    due: now + wait,
                    resends_left,
                    sends,
                });
                events.fact(format_args!(
                    "full screen exit: send {sends}, {resends_left} resends left, next turn asked \
                     in {} ms",
                    wait.as_millis()
                ));
                ExitAnswer::Sent
            }
            Ok(false) => {
                events.fact(format_args!("full screen exit: under way, the style lost"));
                ExitAnswer::UnderWay
            }
            Err(code) => {
                // Its own line on the error output: the exit refused, not the buttons.
                eprintln!("t3dd-editor: the exit from the full screen refused: {code}");
                events.fact(format_args!("full screen exit: refused: {code}"));
                ExitAnswer::Failed(code)
            }
        }
    }

    /// The exit sent or kept dropped, if one: the « out » of winit, the window closed, or an entry
    /// asked by a command, which it never undoes (16.17 (n) (4)).
    fn exit_ends(&mut self, events: &mut EventsLog) {
        if self.exit != ExitState::Idle {
            self.exit = ExitState::Idle;
            events.fact(format_args!("full screen exit: no more turn asked"));
        }
    }

    /// A call to the system failed with `code`: written once, told when it changes.
    fn failed(&mut self, code: &'static str, events: &mut EventsLog) {
        self.write_failure(code);
        self.tell(Answer::Failed(code), events);
    }

    /// The band kept free at the top of the window: none out of full screen, the setting off, or
    /// no head held.
    pub(crate) fn band(&self) -> Option<ReservedBand> {
        self.band
    }

    /// The style of the window read, winit saying the window in full screen or not
    /// (`window_full`), nothing written: the transition followed (16.17 (d)), and, the style lost
    /// while it had the full screen, the exit sent taken (an exit under way, ours or the system's:
    /// nothing more is sent). What the bridge read.
    fn read_style(
        &mut self,
        bridge: &mut impl Bridge,
        window_full: bool,
        events: &mut EventsLog,
    ) -> MenuBand {
        let band = bridge.band().unwrap_or_default();
        let transition = window_full && !band.full_screen;
        if transition != self.transition {
            self.transition = transition;
            events.fact(format_args!(
                "full screen: {}",
                if transition {
                    "in transition, nothing called"
                } else {
                    "transition ended"
                }
            ));
        }
        if transition && self.full_screen && matches!(self.exit, ExitState::Sent(_)) {
            self.exit = ExitState::Idle;
        }
        band
    }

    /// At a moment the system may have moved the buttons (15.4), winit saying the window in full
    /// screen or not (`window_full`), the window at `scale`: in transition (winit says full
    /// screen, the style does not), nothing is called, the style only read (16.17 (d)); out of
    /// full screen, the head given back first, with the plan (the exit finished), then the buttons
    /// placed on the line of the header, the first one as far from the side as they are from the
    /// top; in full screen, the head held on the line moved down by the band (16.6), or, the
    /// setting off, the buttons left to the system. What the bridge answers is told in `events`
    /// when it changes.
    pub(crate) fn moment(
        &mut self,
        bridge: &mut impl Bridge,
        (window_full, scale): (bool, f64),
        events: &mut EventsLog,
    ) {
        let band = self.read_style(bridge, window_full, events);
        if self.transition {
            return;
        }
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
            // Out of transition and of the style's full screen, winit says it out too: the exit
            // is finished.
            self.give_back(bridge, !band.full_screen, events);
            (self.band, self.asked_band) = (None, None);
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
        // The band computed by the engine (16.15 (a)); the setting off, not asked at all.
        self.band = self
            .settings
            .reserve_menu_band
            .then(|| reserved_menu_band(&menu_band_reading(&band), seen, self.last_bar_pt));
        self.last_bar_pt = self.band.and_then(|band| band.bar_pt).or(self.last_bar_pt);
        self.asked_band = self.band;
        // The buttons AppKit makes for the full screen are moved by the inset the maintainer
        // chose, they alone: the real ones of the window keep the line of the header.
        let line = row(scale, self.left_pt);
        let moved = SystemButtonsRow {
            top_pt: line.top_pt + band_height(self.band) + theme::chart().system_buttons_inset,
            left_pt: line.left_pt + theme::chart().system_buttons_inset,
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
            self.give_back(bridge, false, events);
            self.band = None;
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
            let above = at.is_none_or(|(_, y)| y < band_height(self.asked_band));
            if above != self.above {
                self.above = above;
                self.recalls += 1;
                let window_full = self.window_full.unwrap_or(self.full_screen);
                self.moment(bridge, (window_full, scale), events);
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
            && self.recalls < self.settings.pointer_recalls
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

    /// The head held given back, if one, the exit said finished or not (`exit_finished`, read by
    /// the plan of the giving back); what it gave back told in `events`.
    fn give_back(&mut self, bridge: &mut impl Bridge, exit_finished: bool, events: &mut EventsLog) {
        if self.held {
            if let Some(given) = bridge.release(exit_finished) {
                events.fact(format_args!(
                    "system buttons: head given back, exit finished {exit_finished}: {given:?}"
                ));
            }
            (self.held, self.inside) = (false, false);
        }
    }

    /// The window closes: the head held given back, the exit said not finished (the window gone,
    /// the plan takes nothing off the screen), and the exit sent or kept dropped (16.17 (d)).
    pub(crate) fn closed(&mut self, bridge: &mut impl Bridge, events: &mut EventsLog) {
        self.give_back(bridge, false, events);
        self.exit_ends(events);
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
            eprintln!("t3dd-editor: the buttons of the window left where they are: {code}");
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

    fn release(&mut self, exit_finished: bool) -> Option<HeadGivenBack> {
        // Never refused; what it gave back changes nothing the editor does but its journal.
        let head = self.head.take()?;
        Some(release_full_screen_head(
            self.main,
            head,
            &mut ExitPlan { exit_finished },
        ))
    }

    fn signs(&mut self, shown: bool) {
        if let Some(head) = self.head.as_ref() {
            show_full_screen_signs(self.main, head, shown);
        }
    }

    fn leave(&mut self) -> Result<bool, &'static str> {
        leave_full_screen(&self.handle, self.main).map_err(|error| error.code())
    }
}

/// The plan of the giving back of the head (16.17 (d)): the engine's [`bar_window_to_put_away`],
/// the bridge's reading copied field for field, nothing computed.
struct ExitPlan {
    /// Whether the exit from the full screen is finished: the « out » of winit.
    exit_finished: bool,
}

/// The bridge's reading at the giving back, copied for the engine's choice: nothing decided.
fn give_back_reading(read: &GiveBackRead) -> GiveBackReading {
    GiveBackReading {
        our_window: read.our_window,
        full_screen: read.full_screen,
        bar_window: BarWindowReading {
            exists: read.bar_window.exists,
            ours: read.bar_window.ours,
            on_screen: read.bar_window.on_screen,
        },
        content_in: match read.content_in {
            ContentIn::Gone => ContentPlace::Gone,
            ContentIn::OurWindow => ContentPlace::OurWindow,
            ContentIn::BarWindow => ContentPlace::BarWindow,
            ContentIn::Another { on_screen } => ContentPlace::Another { on_screen },
        },
    }
}

impl GiveBackPlan for ExitPlan {
    fn order(&mut self, read: &GiveBackRead) -> GiveBackOrder {
        GiveBackOrder {
            put_away_bar_window: bar_window_to_put_away(
                &give_back_reading(read),
                self.exit_finished,
            ),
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

    /// The height in points of the band kept free at the top of the window, as last found: zero
    /// when none is kept.
    pub(crate) fn band_pt(&self) -> f64 {
        band_height(self.follow.band())
    }

    /// Follows the settings `settings` from now on (`system_ui.full_screen.*` written).
    pub(crate) fn follow_settings(&mut self, settings: FullScreenSettings) {
        self.follow.settings = settings;
    }

    /// The settings it follows.
    pub(crate) fn settings(&self) -> FullScreenSettings {
        self.follow.settings
    }

    /// At a moment the system may have moved the buttons of `window` (15.4): see
    /// [`Follow::moment`]. Never fails: the buttons stay where they are.
    pub(crate) fn place(&mut self, window: &Window, events: &mut EventsLog) {
        let window_full = window.fullscreen().is_some();
        let scale = window.scale_factor();
        self.with_bridge(window, events, |follow, bridge, events| {
            follow.moment(bridge, (window_full, scale), events);
        });
    }

    /// At a wait of the loop at `now`, the full screen of `window` as its own flag says it: see
    /// [`Follow::settle`]; then the turn of the exit sent or kept, if one is due
    /// ([`Follow::exit_turn`]), before the loop reads when to wake. Whether the flag, the full
    /// screen or the band changed, or an exit given up or refused left the window in full screen.
    pub(crate) fn settle(&mut self, window: &Window, now: Instant, events: &mut EventsLog) -> bool {
        let window_full = window.fullscreen().is_some();
        let settles = self.follow.settles(window_full, now);
        if !settles && !self.follow.exit_waits(now) {
            return false;
        }
        let scale = window.scale_factor();
        let mut changed = false;
        self.with_bridge(window, events, |follow, bridge, events| {
            if settles {
                changed = follow.settle(bridge, (window_full, now), (scale, events));
            }
            // An exit given up or refused leaves the window in full screen: the editor's flag
            // is read again, so that a next command starts over.
            changed |= follow.exit_turn(bridge, (window_full, now), events);
        });
        changed
    }

    /// When the loop must wake to look at the full screen again, if it must: see
    /// [`Follow::settle`].
    pub(crate) fn settle_due(&self) -> Option<Instant> {
        self.follow.settle_due()
    }

    /// When the loop must wake for the next turn of the exit sent, if one: see
    /// [`Follow::exit_turn`].
    pub(crate) fn exit_due(&self) -> Option<Instant> {
        self.follow.exit_due()
    }

    /// An exit from the full screen of `window` asked by a command at `now`: see
    /// [`Follow::leave_asked`]. Whether the exit was refused: the window then stays in full
    /// screen, and the editor reads its flag again.
    pub(crate) fn leave_asked(
        &mut self,
        window: &Window,
        now: Instant,
        events: &mut EventsLog,
    ) -> bool {
        let window_full = window.fullscreen().is_some();
        let mut refused = false;
        self.with_bridge(window, events, |follow, bridge, events| {
            refused = follow
                .leave_asked(bridge, (window_full, now), events)
                .is_failed();
        });
        refused
    }

    /// An entry into the full screen asked by a command: see [`Follow::exit_ends`].
    pub(crate) fn entry_asked(&mut self, events: &mut EventsLog) {
        self.follow.exit_ends(events);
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

    /// `window` closes: see [`Follow::closed`].
    pub(crate) fn closed(&mut self, window: &Window, events: &mut EventsLog) {
        if self.head.is_some() {
            self.with_bridge(window, events, |follow, bridge, events| {
                follow.closed(bridge, events);
            });
        } else {
            self.follow.exit_ends(events);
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
            Err(code) => self.follow.failed(code, events),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_platform::BandSource;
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

    /// The band kept: the editor keeps the memory and the setting, the engine computes
    /// (`reserved_menu_band`, 16.15 (a)). The menu bar seen out of full screen is kept for its
    /// screen and comes first there; on a screen never seen, the height the main menu reports;
    /// reporting none, the last height the engine gave, not the one seen elsewhere; the setting
    /// off, none kept and the head held on the line itself. Each band kept is the engine's, of
    /// the bridge's reading copied field for field: a room the system leaves, a bar no higher than
    /// it, a room not finite, a screen with a safe area. Red on the editor's own computing, a field
    /// of the copy dropped, the memory not by screen, the last height not the engine's, or the
    /// setting not followed.
    #[test]
    fn the_band_kept_comes_from_each_source_in_its_order() {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut events = events();
        let kept = |follow: &Follow| follow.band().map(|band| (band.pt, band.source));
        // Out of full screen on screen 1, the menu bar seen at 37.
        let mut bridge = Double {
            band: MenuBand {
                menu_shown_pt: 37.0,
                ..MenuBand::default()
            },
            screen: 1,
            ..Double::default()
        };
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert_eq!(follow.band(), None, "out of full screen");
        // (1) In full screen on that screen: the bar seen there.
        bridge.band = full_screen_band();
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert_eq!(kept(&follow), Some((37.0, BandSource::Seen)));
        // (2) On a screen never seen: the height the main menu reports.
        bridge.screen = 2;
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert_eq!(kept(&follow), Some((24.0, BandSource::Reported)));
        // (3) Reporting none: the last height the engine gave, 24, not the 37 seen on screen 1.
        bridge.band.menu_bar_reported = 0.0;
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert_eq!(kept(&follow), Some((24.0, BandSource::Last)));
        // Back on screen 1: each band the engine's, of the reading copied field for field.
        bridge.screen = 1;
        for (left, safe) in [(10.0, 0.0), (50.0, 0.0), (f64::NAN, 0.0), (32.0, 32.0)] {
            bridge.band = MenuBand {
                left_by_system_pt: left,
                safe_top_pt: safe,
                ..full_screen_band()
            };
            follow.moment_as_style(&mut bridge, 2.0, &mut events);
            let reading = MenuBandReading {
                full_screen: true,
                left_by_system_pt: left,
                menu_bar_reported: 24.0,
                safe_top_pt: safe,
                scale: 2.0,
            };
            assert_eq!(
                follow.band(),
                Some(reserved_menu_band(&reading, Some(37.0), None)),
                "room {left}, safe area {safe}"
            );
        }
        // The setting off: none kept, the head held on the line itself.
        let mut off = Follow::new(FullScreenSettings {
            reserve_menu_band: false,
            ..FullScreenSettings::DEFAULT
        });
        let mut bridge = Double {
            band: full_screen_band(),
            ..Double::default()
        };
        off.moment_as_style(&mut bridge, 2.0, &mut events);
        assert!(off.held);
        assert_eq!(off.band(), None);
        assert_eq!(
            bridge.holds.last().map(|row| row.top_pt),
            Some(row(2.0, off.left_pt).top_pt + theme::chart().system_buttons_inset)
        );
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
    const SYSTEM_BUTTONS: [Frame; 3] = [
        [7.0, 6.0, 14.0, 16.0],
        [27.0, 6.0, 14.0, 16.0],
        [49.0, 6.0, 14.0, 16.0],
    ];

    /// `buttons`, each at the origin `origins` gives it, if one.
    fn moved_to(mut buttons: [Frame; 3], origins: [Option<[f64; 2]>; 3]) -> [Frame; 3] {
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
        screen: u32,
        bar: Option<BarState>,
        refuse: bool,
        no_buttons: bool,
        unheld: Option<UnheldWhy>,
        places: usize,
        holds: Vec<SystemButtonsRow>,
        releases: usize,
        signs: Vec<bool>,
        holding: bool,
        /// The exit said finished at each giving back, in order.
        given_back: Vec<bool>,
        /// The messages of the system's menu sent to leave, and whether the style takes them at
        /// once (`leaves_taken`): it then loses the full screen, as AppKit does at the start of
        /// its animation.
        leaves: usize,
        leaves_taken: bool,
        /// Each message to leave refused, as the bridge refuses a window of another kind.
        leave_refused: bool,
        /// Every call that writes, in order: place, hold, release, leave.
        calls: Vec<&'static str>,
    }

    /// The frames of three buttons 14 points wide and high, 23 points apart, the first with its
    /// top-left corner at `left`, `top`: their group is 60 by 14.
    const fn three_at(left: f64, top: f64) -> [Frame; 3] {
        [
            [left, top, 14.0, 14.0],
            [left + 23.0, top, 14.0, 14.0],
            [left + 46.0, top, 14.0, 14.0],
        ]
    }

    /// The frames of the three buttons of the head the double answers, and their group, in points.
    const HELD: [Frame; 3] = three_at(12.0, 30.0);
    const GROUP: Frame = [12.0, 30.0, 60.0, 14.0];

    impl Bridge for Double {
        fn band(&mut self) -> Option<MenuBand> {
            Some(self.band)
        }

        fn screen(&self) -> Option<u32> {
            Some(self.screen)
        }

        fn place(
            &mut self,
            row: &SystemButtonsRow,
            _tolerance_pt: f64,
        ) -> Result<ButtonsPlacement, &'static str> {
            self.calls.push("place");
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
            self.calls.push("hold");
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

        fn release(&mut self, exit_finished: bool) -> Option<HeadGivenBack> {
            self.calls.push("release");
            self.releases += 1;
            self.holding = false;
            self.given_back.push(exit_finished);
            None
        }

        fn signs(&mut self, shown: bool) {
            self.signs.push(shown);
        }

        fn leave(&mut self) -> Result<bool, &'static str> {
            if self.leave_refused {
                return Err("gpu.surface.window_kind_unsupported");
            }
            if !self.band.full_screen {
                return Ok(false);
            }
            self.calls.push("leave");
            self.leaves += 1;
            if self.leaves_taken {
                self.band.full_screen = false;
            }
            Ok(true)
        }
    }

    fn events() -> EventsLog {
        EventsLog::off()
    }

    impl Follow {
        /// A moment with winit saying what the style of the window says: no transition.
        fn moment_as_style(&mut self, bridge: &mut Double, scale: f64, events: &mut EventsLog) {
            let window_full = bridge.band.full_screen;
            self.moment(bridge, (window_full, scale), events);
        }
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
        assert!(band_height(follow.band()) > 0.0);
        // Asked at the looks alone, spaced over the animation, never at each wait; the editor
        // follows and paints again for what changed alone: the flag, then the band once held.
        let asked = bridge.holds.len() - holds;
        assert!(
            asked <= usize::from(FullScreenSettings::DEFAULT.settle_looks),
            "{asked} looks"
        );
        assert_eq!(changes, 2);
        assert_eq!(follow.settle_due(), None, "nothing to wake for once held");
        // (2) The menu bar shown and hidden: the waits ask nothing more.
        let holds = bridge.holds.len();
        bridge.band.menu_shown_pt = 24.0;
        for _ in 0..2 * FullScreenSettings::DEFAULT.settle_looks {
            assert!(!wait(&mut follow, &mut bridge, (true, at)));
            at += FullScreenSettings::DEFAULT.settle_every;
        }
        assert_eq!(bridge.holds.len(), holds);
        // (3) The exit: a resize during its animation, the style still full screen, holds the head
        // again; then the exit ends with no event: the next wait gives it back at once, the band
        // gone, nothing left to wake for.
        follow.moment_as_style(&mut bridge, 2.0, &mut self::events());
        assert!(follow.held);
        bridge.band = MenuBand::default();
        assert!(wait(&mut follow, &mut bridge, (false, at)));
        assert!(!follow.held && !bridge.holding, "one set of buttons");
        assert!(!follow.full_screen);
        assert_eq!(follow.band(), None);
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
        assert_eq!(
            bridge.holds.len() - holds,
            usize::from(FullScreenSettings::DEFAULT.settle_looks)
        );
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
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert!(bridge.places > 0 && bridge.holds.is_empty());
        assert_eq!(follow.band(), None);
        // In full screen: the head held on the line moved down by the bar seen, F35 not called.
        bridge.band = full_screen_band();
        let places = bridge.places;
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert_eq!(bridge.places, places, "F35 is not called in full screen");
        let line = row(2.0, follow.left_pt);
        assert_eq!(
            bridge.holds.last().map(|row| row.top_pt),
            Some(line.top_pt + 37.0 + theme::chart().system_buttons_inset)
        );
        assert_eq!(
            follow.band().map(|band| band.source),
            Some(BandSource::Seen)
        );
        // Out of it: the head given back first, then F35.
        bridge.band = MenuBand::default();
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert_eq!(bridge.releases, 1);
        assert!(bridge.places > places);
        assert_eq!(follow.band(), None);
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
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        for y in [5.0, 100.0, 5.0, 100.0] {
            follow.pointer(&mut bridge, Some((20.0, y)), (2.0, &mut events));
        }
        follow.pointer(&mut bridge, None, (2.0, &mut events));
        assert!(bridge.holds.is_empty() && bridge.signs.is_empty() && bridge.releases == 0);
        assert!(bridge.places > 0, "the system's buttons, as before");
        assert_eq!(follow.band(), None);
    }

    #[test]
    fn the_signs_follow_the_pointer_over_the_group_and_a_move_inside_calls_nothing() {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut events = events();
        let mut bridge = Double {
            band: full_screen_band(),
            ..Double::default()
        };
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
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
        quiet.moment_as_style(&mut bridge, 2.0, &mut events);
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
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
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
        refused.moment_as_style(&mut bridge, 2.0, &mut events);
        refused.moment_as_style(&mut bridge, 2.0, &mut events);
        assert_eq!(bridge.holds.len(), 1);
        refused.moment_as_style(&mut bridge, 1.0, &mut events);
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
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert!(follow.held && band_height(follow.band()) > 0.0);
        bridge.unheld = Some(UnheldWhy::SystemButtonsGone);
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert_eq!(
            follow.told,
            Some(Answer::Unheld(UnheldWhy::SystemButtonsGone))
        );
        assert!(!follow.held && !bridge.holding, "the head given back");
        assert_eq!(bridge.releases, 1);
        assert_eq!(follow.band(), None);
        let holds = bridge.holds.len();
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert_eq!(bridge.holds.len(), holds, "not asked again at that row");
        follow.moment_as_style(&mut bridge, 1.0, &mut events);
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
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
        assert!(!follow.held);
        assert_eq!(follow.band(), None);
        bridge.no_buttons = false;
        for y in [100.0, 5.0] {
            follow.pointer(&mut bridge, Some((300.0, y)), (2.0, &mut events));
        }
        assert_eq!(bridge.holds.len(), 2, "asked again by the pointer");
        assert!(follow.held && band_height(follow.band()) > 0.0);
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
        follow.moment_as_style(&mut bridge, 2.0, &mut events);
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

    /// The time between two waits of the loop in the tests of the exit: an image every 8 ms.
    const WAIT_STEP: Duration = Duration::from_millis(8);

    /// A follow holding the head in full screen, winit and the style both saying it, after a wait
    /// at `at`; the calls of the double emptied.
    fn held_in_full_screen(at: Instant) -> (Follow, Double) {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut bridge = Double {
            band: full_screen_band(),
            ..Double::default()
        };
        follow.settle(&mut bridge, (true, at), (2.0, &mut events()));
        assert!(follow.held);
        bridge.calls.clear();
        (follow, bridge)
    }

    /// A follow out of full screen whose entry starts at `at`: winit says the full screen, the
    /// style not yet.
    fn entry_starting(at: Instant) -> (Follow, Double) {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut bridge = Double::default();
        follow.settle(&mut bridge, (false, at), (2.0, &mut events()));
        follow.settle(&mut bridge, (true, at + WAIT_STEP), (2.0, &mut events()));
        assert!(follow.transition && !follow.held);
        (follow, bridge)
    }

    /// 16.17 (d): an exit the system starts (its style loses the full screen while winit still
    /// says it) calls nothing, at a moment or at a wait, until the « out » of winit; there, once,
    /// the head given back with the exit said finished, then the buttons placed (F35). Red on
    /// the transition not followed (the head given back and F35 called as the style is lost).
    #[test]
    fn in_transition_nothing_is_called_and_the_out_of_winit_gives_the_head_back_then_places() {
        let at = Instant::now();
        let (mut follow, mut bridge) = held_in_full_screen(at);
        let mut events = events();
        bridge.band = MenuBand::default();
        // A resize of the animation, then the waits of the loop over half a second.
        follow.moment(&mut bridge, (true, 2.0), &mut events);
        let mut now = at;
        for _ in 0..60 {
            now += WAIT_STEP;
            follow.settle(&mut bridge, (true, now), (2.0, &mut events));
            follow.exit_turn(&mut bridge, (true, now), &mut events);
        }
        assert!(bridge.calls.is_empty(), "{:?}", bridge.calls);
        assert!(follow.held);
        // The « out » of winit.
        now += WAIT_STEP;
        assert!(follow.settle(&mut bridge, (false, now), (2.0, &mut events)));
        assert_eq!(bridge.calls.first(), Some(&"release"), "{:?}", bridge.calls);
        assert!(
            bridge.calls.len() > 1 && bridge.calls[1..].iter().all(|call| *call == "place"),
            "{:?}",
            bridge.calls
        );
        assert_eq!(bridge.given_back, [true], "the exit said finished");
        assert_eq!(follow.settle_due(), None);
        // Once: the waits after call nothing.
        let calls = bridge.calls.len();
        follow.settle(&mut bridge, (false, now + WAIT_STEP), (2.0, &mut events));
        assert_eq!(bridge.calls.len(), calls);
    }

    /// 16.17 (d) (1): at an entry, the head is held at the first wait where the style takes the
    /// full screen, without waiting for a look. Red on the style not read again at each wait of a
    /// transition.
    #[test]
    fn the_head_is_held_at_the_first_wait_the_style_takes_the_full_screen() {
        let at = Instant::now();
        let (mut follow, mut bridge) = entry_starting(at);
        let mut events = events();
        assert!(bridge.holds.is_empty());
        bridge.band = full_screen_band();
        assert!(follow.settle(&mut bridge, (true, at + WAIT_STEP * 2), (2.0, &mut events)));
        assert!(follow.held, "held at that wait");
        assert_eq!(bridge.holds.len(), 1);
        assert_eq!(follow.settle_due(), None);
    }

    /// 16.17 (d) (i), (n): an exit asked goes by the message of the system's menu; asked again
    /// within its bound, it is under way, nothing sent and nothing restarted; ignored by the
    /// system, it is sent again one bound after the send before, `exit_resend_span_ms /
    /// exit_answer_wait_ms` times, the next turn asked each time; then, one bound after the last,
    /// the style read and the exit given up, nothing more asked. Red on the resend taken out, on
    /// resends without end, and on the second ask sent.
    #[test]
    fn an_exit_asked_is_sent_by_the_menu_message_then_again_at_each_bound_then_given_up() {
        let at = Instant::now();
        let (mut follow, mut bridge) = held_in_full_screen(at);
        let mut events = events();
        let wait =
            Duration::from_millis(crate::settings::FullScreenSettings::EXIT_ANSWER_WAIT_MS_DEFAULT);
        let asked = follow.leave_asked(&mut bridge, (true, at), &mut events);
        assert_eq!(asked, ExitAnswer::Sent);
        assert_eq!(bridge.leaves, 1);
        assert_eq!(follow.exit_due(), Some(at + wait));
        let soon = at + WAIT_STEP;
        let again = follow.leave_asked(&mut bridge, (true, soon), &mut events);
        assert_eq!(again, ExitAnswer::UnderWay);
        assert_eq!(bridge.leaves, 1, "nothing sent within the bound");
        assert_eq!(follow.exit_due(), Some(at + wait), "nothing restarted");
        // Every send ignored: the style keeps the full screen.
        let mut sends_at = vec![at];
        let mut now = soon;
        let mut given_up = 0;
        while now < at + Duration::from_secs(10) {
            now += WAIT_STEP;
            let before = bridge.leaves;
            given_up += usize::from(follow.exit_turn(&mut bridge, (true, now), &mut events));
            if bridge.leaves > before {
                sends_at.push(now);
                assert_eq!(follow.exit_due(), Some(now + wait), "the next turn asked");
            }
        }
        let resends = usize::try_from(
            crate::settings::FullScreenSettings::EXIT_RESEND_SPAN_MS_DEFAULT
                / crate::settings::FullScreenSettings::EXIT_ANSWER_WAIT_MS_DEFAULT,
        )
        .unwrap_or(0);
        assert_eq!(sends_at.len(), 1 + resends, "{sends_at:?}");
        for pair in sends_at.windows(2) {
            let gap = pair[1] - pair[0];
            assert!(gap >= wait && gap < wait + WAIT_STEP, "{gap:?}");
        }
        assert_eq!(follow.exit_due(), None, "given up: no more turn asked");
        assert_eq!(
            given_up, 1,
            "the editor told once that the window kept the full screen"
        );
        assert!(follow.held, "still in full screen: the head kept");
    }

    /// An exit refused by the bridge, at the command or at a resend, tells the editor that the
    /// window kept the full screen, so that its flag follows the window again. Red on the refusal
    /// not told.
    #[test]
    fn an_exit_refused_tells_the_window_kept_the_full_screen() {
        let at = Instant::now();
        let (mut follow, mut bridge) = held_in_full_screen(at);
        let mut events = events();
        bridge.leave_refused = true;
        let asked = follow.leave_asked(&mut bridge, (true, at), &mut events);
        assert!(asked.is_failed(), "{asked:?}");
        assert_eq!(follow.exit_due(), None, "nothing to send again");
        // Refused at a resend.
        let (mut follow, mut bridge) = held_in_full_screen(at);
        follow.leave_asked(&mut bridge, (true, at), &mut events);
        bridge.leave_refused = true;
        let bound = at
            + Duration::from_millis(
                crate::settings::FullScreenSettings::EXIT_ANSWER_WAIT_MS_DEFAULT,
            );
        assert!(follow.exit_turn(&mut bridge, (true, bound), &mut events));
        assert_eq!(follow.exit_due(), None);
    }

    /// A command that finds the entry just posed (the transition ends as it reads the style)
    /// takes the full screen as said and asks the next wait to look at once, so that the head is
    /// held. Red on no look asked.
    #[test]
    fn a_transition_ended_at_a_command_looks_again_at_the_next_wait() {
        let at = Instant::now();
        let (mut follow, mut bridge) = held_in_full_screen(at);
        let mut events = events();
        follow.transition = true;
        follow.full_screen = false;
        follow.leave_asked(&mut bridge, (true, at), &mut events);
        assert!(!follow.transition);
        assert!(follow.full_screen, "the style says the full screen");
        assert_eq!(follow.settle_due(), Some(at));
    }

    /// 16.17 (d) (i): an exit the system took (its style lost) is under way until the « out » of
    /// winit: nothing more sent, no turn asked, nothing given back before the « out ». The style
    /// is seen lost at a moment of the animation (a resize), or, with no event (a window filling
    /// the screen), by the guard of the bridge at the bound. Red on the exit not dropped as the
    /// style is seen lost.
    #[test]
    fn an_exit_taken_by_the_system_is_under_way_until_the_out_of_winit() {
        // No event: the guard at the bound answers that the style lost the full screen.
        let at = Instant::now();
        let (mut follow, mut bridge) = held_in_full_screen(at);
        let mut events = events();
        bridge.leaves_taken = true;
        follow.leave_asked(&mut bridge, (true, at), &mut events);
        follow.exit_turn(
            &mut bridge,
            (
                true,
                at + Duration::from_millis(
                    crate::settings::FullScreenSettings::EXIT_ANSWER_WAIT_MS_DEFAULT,
                ),
            ),
            &mut events,
        );
        assert_eq!(follow.exit_due(), None, "under way: no turn asked");
        assert_eq!(bridge.leaves, 1);
        // A resize of the animation.
        let (mut follow, mut bridge) = held_in_full_screen(at);
        bridge.leaves_taken = true;
        let asked = follow.leave_asked(&mut bridge, (true, at), &mut events);
        assert_eq!(asked, ExitAnswer::Sent);
        follow.moment(&mut bridge, (true, 2.0), &mut events);
        assert_eq!(follow.exit_due(), None, "taken: no turn asked");
        let again = follow.leave_asked(&mut bridge, (true, at + WAIT_STEP * 2), &mut events);
        assert_eq!(again, ExitAnswer::UnderWay);
        let mut now = at + WAIT_STEP * 2;
        while now < at + Duration::from_secs(3) {
            now += WAIT_STEP;
            follow.settle(&mut bridge, (true, now), (2.0, &mut events));
            follow.exit_turn(&mut bridge, (true, now), &mut events);
        }
        assert_eq!(bridge.leaves, 1);
        assert_eq!(
            bridge.releases, 0,
            "nothing given back before the out of winit"
        );
        follow.settle(&mut bridge, (false, now + WAIT_STEP), (2.0, &mut events));
        assert_eq!(bridge.given_back, [true]);
    }

    /// 16.17 (d) (ii): an exit asked while an entry starts (winit says the full screen, the style
    /// not yet) is kept, one only, and sent at the wait where the entry is posed; it is dropped at
    /// the « out » of winit, at the close of the window, and by an entry asked. Red on the exit
    /// not kept.
    #[test]
    fn an_exit_asked_while_an_entry_starts_is_kept_then_sent_once_the_entry_is_posed() {
        let at = Instant::now();
        let (mut follow, mut bridge) = entry_starting(at);
        let mut events = events();
        for step in [2, 3] {
            let asked = follow.leave_asked(&mut bridge, (true, at + WAIT_STEP * step), &mut events);
            assert_eq!(asked, ExitAnswer::KeptUntilEntered);
        }
        assert_eq!(bridge.leaves, 0);
        bridge.band = full_screen_band();
        let posed = at + WAIT_STEP * 4;
        follow.settle(&mut bridge, (true, posed), (2.0, &mut events));
        follow.exit_turn(&mut bridge, (true, posed), &mut events);
        assert!(follow.held);
        assert_eq!(bridge.leaves, 1, "sent once, at the entry posed");
        assert_eq!(
            follow.exit_due(),
            Some(
                posed
                    + Duration::from_millis(
                        crate::settings::FullScreenSettings::EXIT_ANSWER_WAIT_MS_DEFAULT
                    )
            )
        );
        // Dropped: (0) the « out » of winit (an entry failed), (1) the close, (2) an entry asked.
        for end in 0..3 {
            let (mut follow, mut bridge) = entry_starting(at);
            let asked = follow.leave_asked(&mut bridge, (true, at + WAIT_STEP * 2), &mut events);
            assert_eq!(asked, ExitAnswer::KeptUntilEntered);
            let later = at + WAIT_STEP * 3;
            match end {
                0 => {
                    follow.settle(&mut bridge, (false, later), (2.0, &mut events));
                }
                1 => follow.closed(&mut bridge, &mut events),
                _ => follow.exit_ends(&mut events),
            }
            bridge.band = full_screen_band();
            follow.settle(&mut bridge, (true, later + WAIT_STEP), (2.0, &mut events));
            follow.exit_turn(&mut bridge, (true, later + WAIT_STEP), &mut events);
            assert_eq!(bridge.leaves, 0, "case {end}");
        }
    }

    /// 16.17 (n) (4): an entry asked drops the exit sent: no turn asked, nothing sent again.
    #[test]
    fn an_entry_asked_drops_the_exit_sent() {
        let at = Instant::now();
        let (mut follow, mut bridge) = held_in_full_screen(at);
        let mut events = events();
        follow.leave_asked(&mut bridge, (true, at), &mut events);
        follow.exit_ends(&mut events);
        assert_eq!(follow.exit_due(), None);
        follow.exit_turn(
            &mut bridge,
            (true, at + Duration::from_secs(1)),
            &mut events,
        );
        assert_eq!(bridge.leaves, 1);
    }

    /// Out of full screen, as winit says it, an exit asked sends nothing and keeps nothing
    /// (16.17 (n) (7)).
    #[test]
    fn an_exit_asked_out_of_full_screen_does_nothing() {
        let mut follow = Follow::new(FullScreenSettings::DEFAULT);
        let mut bridge = Double::default();
        let asked = follow.leave_asked(&mut bridge, (false, Instant::now()), &mut events());
        assert_eq!(asked, ExitAnswer::NotFullScreen);
        assert!(
            bridge.calls.is_empty()
                && follow.exit_due().is_none()
                && follow.exit == ExitState::Idle
        );
    }

    /// The resends allowed: the span over the bound, rounded down (16.17 (n) (2)).
    #[test]
    fn the_resends_are_the_span_over_the_bound_rounded_down() {
        let of = |wait: u64, span: u64| {
            FullScreenSettings {
                exit_answer_wait: Duration::from_millis(wait),
                exit_resend_span: Duration::from_millis(span),
                ..FullScreenSettings::DEFAULT
            }
            .resends()
        };
        assert_eq!(FullScreenSettings::DEFAULT.resends(), 4);
        assert_eq!(of(500, 0), 0);
        assert_eq!(of(500, 1999), 3);
        assert_eq!(of(100, 10_000), 100);
    }

    /// The plan of the giving back copies the bridge's reading field for field and asks the
    /// engine: the window of the bar left on the screen taken off only once the exit is finished.
    /// Red on a field of the copy dropped or the exit not passed.
    #[test]
    fn the_plan_of_the_giving_back_reaches_the_engine_field_for_field() {
        use t3dd_metal_bridge::BarWindowSeen;
        let left = GiveBackRead {
            our_window: true,
            full_screen: false,
            bar_window: BarWindowSeen {
                exists: true,
                ours: false,
                on_screen: true,
            },
            content_in: ContentIn::BarWindow,
        };
        let order = |read: &GiveBackRead, exit_finished: bool| {
            ExitPlan { exit_finished }.order(read).put_away_bar_window
        };
        assert!(order(&left, true));
        assert!(!order(&left, false));
        for read in [
            GiveBackRead {
                our_window: false,
                ..left
            },
            GiveBackRead {
                full_screen: true,
                ..left
            },
            GiveBackRead {
                bar_window: BarWindowSeen {
                    exists: false,
                    ..left.bar_window
                },
                ..left
            },
            GiveBackRead {
                bar_window: BarWindowSeen {
                    ours: true,
                    ..left.bar_window
                },
                ..left
            },
            GiveBackRead {
                bar_window: BarWindowSeen {
                    on_screen: false,
                    ..left.bar_window
                },
                ..left
            },
        ] {
            assert!(!order(&read, true), "{read:?}");
        }
        for (content_in, place) in [
            (ContentIn::Gone, ContentPlace::Gone),
            (ContentIn::OurWindow, ContentPlace::OurWindow),
            (ContentIn::BarWindow, ContentPlace::BarWindow),
            (
                ContentIn::Another { on_screen: true },
                ContentPlace::Another { on_screen: true },
            ),
        ] {
            let read = GiveBackRead { content_in, ..left };
            assert_eq!(give_back_reading(&read).content_in, place);
        }
    }
}
