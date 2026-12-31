//! The headers followed over a double of the system: a window whose title bar, full screen and menu
//! bar are said by the test, and the calls it receives.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use raw_window_handle::WindowHandle;
use t3dd_base::test_support::{allocations_of, handle_at};
use t3dd_base::{NanoDuration, Nanos};
use t3dd_math::Rect;
use t3dd_platform::{
    BandSource, DisplayKey, HeaderLine, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows,
    MenuBandReading, SystemButtonsRow, WindowButton, WindowId, WindowPart, WindowPartWriter,
    WindowPartZone,
};

use super::line::{ButtonsLine, Told};
use super::system_buttons::{
    ButtonsBridge, GivenBack, Holding, Placement, WindowReading, double_click,
};
use crate::settings::{HeaderClick, Values};
use crate::state::{ButtonsPlace, FullScreenBar, Shared, SystemButtonsState};

/// Fixed (structure): the row and the group of the tests, in points; the menu bar.
const ROW: SystemButtonsRow = SystemButtonsRow {
    top_pt: 8.0,
    height_pt: 28.0,
    left_pt: 14.0,
};
const GROUP: Rect = Rect {
    left: 14.0,
    top: 15.0,
    width: 54.0,
    height: 14.0,
};
const MENU_BAR_PT: f64 = 24.0;
const SCALE: f64 = 2.0;

/// The full screen of the system asked by a request.
const ASKED: HeaderMoment = HeaderMoment::FullScreenAsked { exclusive: false };

/// A call the system received.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Call {
    Place(f64),
    Restore,
    Hold(f64),
    Release(bool),
    Signs(bool),
    Leave,
    /// The full screen asked again: of the library of windows, then of the system.
    AskAgain,
    Enter,
}

/// The system of the tests: what it says of the window, what it answers, what it was asked.
struct System {
    /// The full screen as the library of windows says it, then as the style of the window does.
    window_full: bool,
    style_full: bool,
    placement: Placement,
    holding: Holding,
    given_back: GivenBack,
    clicks: usize,
    choice: Option<&'static str>,
    /// The button the project takes from the person.
    refused: Option<WindowButton>,
    calls: Vec<Call>,
}

impl System {
    /// The calls received since the last look.
    fn taken(&mut self) -> Vec<Call> {
        core::mem::take(&mut self.calls)
    }
}

#[derive(Clone)]
struct Double(Rc<RefCell<System>>);

impl Double {
    /// A window out of the full screen, whose buttons go where they are asked.
    fn new() -> Self {
        Self(Rc::new(RefCell::new(System {
            window_full: false,
            style_full: false,
            placement: Placement::OnRow(GROUP),
            holding: Holding::Held(GROUP, FullScreenBar::Hidden),
            given_back: GivenBack::default(),
            clicks: 1,
            choice: None,
            refused: None,
            calls: Vec::new(),
        })))
    }
}

impl HeaderWindow for Double {
    fn handle(&self) -> Option<WindowHandle<'_>> {
        None
    }
    fn scale(&self) -> f64 {
        SCALE
    }
    fn allows(&self, button: WindowButton) -> bool {
        self.0.borrow().refused != Some(button)
    }
    fn full_screen(&self) -> bool {
        self.0.borrow().window_full
    }
    fn ask_full_screen(&self) {
        self.0.borrow_mut().calls.push(Call::AskAgain);
    }
    fn maximized(&self) -> bool {
        false
    }
    fn display(&self) -> Option<DisplayKey> {
        Some(DisplayKey(1))
    }
}

impl HeaderWindows for Double {
    fn window(&mut self, _: WindowId) -> Option<&dyn HeaderWindow> {
        Some(self)
    }
    fn asked(&self, _: WindowId) -> bool {
        false
    }
}

impl ButtonsBridge for Double {
    fn read(&mut self, _: &dyn HeaderWindow) -> Option<WindowReading> {
        let full_screen = self.0.borrow().style_full;
        Some(WindowReading {
            menu_shown_pt: if full_screen { 0.0 } else { MENU_BAR_PT },
            band: MenuBandReading {
                full_screen,
                left_by_system_pt: 0.0,
                menu_bar_reported: 0.0,
                safe_top_pt: 0.0,
                scale: SCALE,
            },
        })
    }
    fn place(&mut self, _: &dyn HeaderWindow, row: &SystemButtonsRow, _: f64) -> Placement {
        let mut system = self.0.borrow_mut();
        if system.style_full {
            return Placement::BySystem;
        }
        system.calls.push(Call::Place(row.top_pt));
        system.placement
    }
    fn restore(&mut self, _: &dyn HeaderWindow, _: f64) -> bool {
        let mut system = self.0.borrow_mut();
        system.calls.push(Call::Restore);
        !system.style_full
    }
    fn hold(&mut self, _: &dyn HeaderWindow, row: &SystemButtonsRow, _: f64) -> Holding {
        let mut system = self.0.borrow_mut();
        system.calls.push(Call::Hold(row.top_pt));
        system.holding
    }
    fn release(&mut self, exit_finished: bool) -> GivenBack {
        let mut system = self.0.borrow_mut();
        system.calls.push(Call::Release(exit_finished));
        system.given_back
    }
    fn signs(&mut self, shown: bool) {
        self.0.borrow_mut().calls.push(Call::Signs(shown));
    }
    fn leave(&mut self, _: &dyn HeaderWindow) -> Option<bool> {
        let mut system = self.0.borrow_mut();
        system.calls.push(Call::Leave);
        Some(system.style_full)
    }
    fn enter(&mut self, _: &dyn HeaderWindow) -> Option<bool> {
        let mut system = self.0.borrow_mut();
        system.calls.push(Call::Enter);
        Some(!system.style_full)
    }
    fn clicks(&self) -> usize {
        self.0.borrow().clicks
    }
    fn double_click_choice(&self) -> Option<String> {
        self.0.borrow().choice.map(str::to_owned)
    }
}

/// The line over the double, one window opened with [`ROW`] asked.
struct Tried {
    line: ButtonsLine,
    system: Double,
    shared: Arc<Shared>,
    window: WindowId,
    events: Rc<RefCell<Vec<Told>>>,
    now: Nanos,
}

impl Tried {
    fn with(values: Values) -> Self {
        let system = Double::new();
        let shared = Arc::new(Shared::new(2, values));
        let events = Rc::new(RefCell::new(Vec::new()));
        let (made, told) = (system.clone(), Rc::clone(&events));
        let line = ButtonsLine::new(
            Arc::clone(&shared),
            Box::new(move || Box::new(made.clone())),
            Box::new(move |_, event| told.borrow_mut().push(event)),
        );
        let mut tried = Self {
            line,
            system,
            shared,
            window: WindowId::from_raw(handle_at(0)),
            events,
            now: Nanos(1),
        };
        tried.shared.ask_row(tried.window, Some(ROW));
        tried.moment(HeaderMoment::Opened);
        tried
    }

    fn new() -> Self {
        Self::with(Values::default())
    }

    fn moment(&mut self, moment: HeaderMoment) {
        let system = self.system.clone();
        self.line.moment(self.window, moment, &system, self.now);
    }

    fn serve(&mut self) {
        let mut system = self.system.clone();
        self.line.serve(&mut system, self.now);
    }

    /// The time goes on by `ms`, then a batch.
    fn after(&mut self, ms: u64) {
        self.now = self.now.saturating_add(NanoDuration::from_millis(ms));
        self.serve();
    }

    /// The pointer at `at_pt`, points.
    fn pointer(&mut self, at_pt: Option<[f64; 2]>) {
        let system = self.system.clone();
        let at_px = at_pt.map(|at| at.map(|pt| pt * SCALE));
        self.line.pointer(self.window, at_px, &system);
    }

    fn calls(&self) -> Vec<Call> {
        self.system.0.borrow_mut().taken()
    }

    fn system(&self, change: impl FnOnce(&mut System)) {
        change(&mut self.system.0.borrow_mut());
    }

    fn state(&self) -> SystemButtonsState {
        self.shared.state(self.window).unwrap_or_default()
    }

    /// The window in full screen or out of it, its style too.
    fn full_screen(&self, full: bool) {
        self.system(|system| (system.window_full, system.style_full) = (full, full));
    }

    /// An exit from the full screen asked by a request.
    fn leave(&mut self) -> bool {
        let system = self.system.clone();
        self.line.leave_full_screen(self.window, &system, self.now)
    }

    /// The looks at the full screen, until the line wants no more.
    fn look_to_the_end(&mut self) {
        let mut looks = 0;
        while self.line.due().is_some() {
            self.after(100);
            looks += 1;
            assert!(looks < 100, "the looks are bounded");
        }
    }

    /// Nothing is written before the last look at an exit of the system layer, which puts the
    /// buttons back on their row.
    #[track_caller]
    fn only_moves_at_the_last_look(&mut self) {
        assert_eq!(self.state().place, ButtonsPlace::FullScreen);
        while self.state().place == ButtonsPlace::FullScreen {
            assert_eq!(self.calls(), []);
            assert!(self.line.due().is_some(), "the looks end on the row");
            self.after(100);
            self.moment(HeaderMoment::Changed);
        }
        assert!(self.calls().contains(&Call::Release(true)));
        assert_eq!(self.state().place, ButtonsPlace::Placed);
    }

    /// The window in full screen, its style too; what was called on the way forgotten.
    fn enter(&mut self) {
        self.full_screen(true);
        self.serve();
        self.calls();
    }
}

fn values(change: impl FnOnce(&mut Values)) -> Values {
    let mut values = Values::default();
    change(&mut values);
    values
}

#[test]
fn the_buttons_are_on_the_row_and_said_once() {
    let mut tried = Tried::new();
    let state = tried.state();
    assert_eq!(state.place, ButtonsPlace::Placed);
    assert_eq!(state.rect_pt, Some(GROUP));
    assert_eq!(state.rect_px().map(|rect| rect.width), Some(108.0));
    tried.calls();
    // The size, the scale, the focus, the appearance: asked again, nothing said again.
    for moment in [HeaderMoment::Changed, HeaderMoment::FocusLost] {
        tried.moment(moment);
        assert_eq!(tried.calls(), [Call::Place(ROW.top_pt)]);
    }
    assert_eq!(*tried.events.borrow(), [Told::ButtonsChanged]);
    // At rest: no call, and no time asked of the loop.
    tried.serve();
    assert_eq!(tried.calls(), []);
    assert_eq!(tried.line.due(), None);
}

#[test]
fn system_buttons_follow_header_off_restores() {
    let mut tried = Tried::new();
    tried.calls();
    tried.shared.values.store(Arc::new(values(|values| {
        values.buttons.follow_header = false
    })));
    tried.serve();
    assert_eq!(tried.calls(), [Call::Restore]);
    assert_eq!(tried.state().place, ButtonsPlace::System);
    tried.moment(HeaderMoment::Changed);
    assert_eq!(tried.calls(), []);
    // Asked again, they come back on the row from the next turn on.
    tried.shared.values.store(Arc::new(Values::default()));
    tried.serve();
    assert_eq!(tried.calls(), [Call::Place(ROW.top_pt)]);
}

#[test]
fn system_buttons_stop_after_unplaced() {
    let mut tried = Tried::new();
    tried.calls();
    tried.system(|system| system.placement = Placement::Unplaced);
    tried.moment(HeaderMoment::Changed);
    assert_eq!(tried.calls(), [Call::Place(ROW.top_pt), Call::Restore]);
    assert_eq!(tried.state().place, ButtonsPlace::Unplaced);
    assert_eq!(tried.state().unplaced, 1);
    tried.moment(HeaderMoment::Changed);
    assert_eq!(tried.calls(), []);
    // A new row is tried.
    tried.system(|system| system.placement = Placement::OnRow(GROUP));
    let row = SystemButtonsRow {
        top_pt: 10.0,
        ..ROW
    };
    tried.shared.ask_row(tried.window, Some(row));
    tried.serve();
    assert_eq!(tried.calls(), [Call::Place(10.0)]);
    assert_eq!(tried.state().place, ButtonsPlace::Placed);
}

#[test]
fn system_buttons_lower_row_shrinks_the_bar() {
    let mut tried = Tried::new();
    tried.calls();
    let row = SystemButtonsRow {
        height_pt: 20.0,
        ..ROW
    };
    tried.shared.ask_row(tried.window, Some(row));
    tried.serve();
    assert_eq!(tried.calls(), [Call::Restore, Call::Place(ROW.top_pt)]);
}

#[test]
fn system_buttons_restore_waits_out_full_screen() {
    let mut tried = Tried::new();
    tried.enter();
    tried.shared.ask_row(tried.window, None);
    tried.serve();
    assert_eq!(tried.calls(), [Call::Release(false), Call::Restore]);
    tried.full_screen(false);
    tried.serve();
    assert_eq!(tried.calls(), [Call::Restore]);
    tried.moment(HeaderMoment::Changed);
    assert_eq!(tried.calls(), []);
}

#[test]
fn system_buttons_place_released_on_close() {
    let mut tried = Tried::new();
    tried.calls();
    tried.moment(HeaderMoment::Closing);
    assert_eq!(tried.calls(), [Call::Restore]);
    assert_eq!(tried.shared.row(tried.window), None);
    assert_eq!(tried.shared.state(tried.window), None);
}

#[test]
fn full_screen_head_released_on_close() {
    let mut tried = Tried::new();
    tried.enter();
    tried.moment(HeaderMoment::Closing);
    assert_eq!(tried.calls(), [Call::Release(false), Call::Restore]);
}

#[test]
fn full_screen_head_follows_the_mode() {
    let mut tried = Tried::new();
    tried.calls();
    // The entry starts: nothing is written until the style has the full screen.
    tried.system(|system| system.window_full = true);
    tried.serve();
    assert_eq!(tried.calls(), []);
    assert!(tried.line.due().is_some());
    tried.system(|system| system.style_full = true);
    tried.after(100);
    // On the row, moved down by the menu bar seen out of the full screen.
    assert_eq!(tried.calls(), [Call::Hold(ROW.top_pt + MENU_BAR_PT)]);
    let state = tried.state();
    assert_eq!(state.place, ButtonsPlace::FullScreen);
    assert_eq!(state.bar, Some(FullScreenBar::Hidden));
    assert_eq!(state.top_band_source(), "reserved");
    assert_eq!(state.top_band.map(|band| band.pt), Some(MENU_BAR_PT));
    assert_eq!(tried.line.due(), None);
    // The exit starts by the style, then ends: given back first, then placed.
    tried.system(|system| system.style_full = false);
    tried.serve();
    assert_eq!(tried.calls(), []);
    tried.system(|system| system.window_full = false);
    tried.serve();
    assert_eq!(
        tried.calls(),
        [Call::Release(true), Call::Place(ROW.top_pt)]
    );
    assert_eq!(tried.state().top_band, None);
}

#[test]
fn full_screen_band_is_not_reserved_when_asked_so() {
    let mut tried = Tried::with(values(|values| {
        values.full_screen.reserve_menu_band = false;
    }));
    tried.calls();
    tried.full_screen(true);
    tried.serve();
    assert_eq!(tried.calls(), [Call::Hold(ROW.top_pt)]);
    let band = tried.state().top_band;
    assert_eq!(
        band.map(|band| band.source),
        Some(BandSource::NotFullScreen)
    );
}

#[test]
fn full_screen_hold_head_off_leaves_the_system() {
    let mut tried = Tried::with(values(|values| values.full_screen.hold_head = false));
    tried.calls();
    tried.full_screen(true);
    tried.serve();
    assert_eq!(tried.calls(), []);
    assert_eq!(tried.state().place, ButtonsPlace::System);
    assert_eq!(tried.line.due(), None);
}

#[test]
fn full_screen_signs_follow_the_pointer_over_the_group() {
    let mut tried = Tried::new();
    tried.enter();
    let over = Some([GROUP.left + 1.0, GROUP.top + 1.0]);
    tried.pointer(over);
    tried.pointer(over);
    assert_eq!(tried.calls(), [Call::Signs(true)]);
    assert!(tried.shared.signs(tried.window));
    tried.pointer(Some([300.0, 300.0]));
    assert_eq!(tried.calls(), [Call::Signs(false)]);
    tried.pointer(over);
    tried.calls();
    tried.moment(HeaderMoment::FocusLost);
    assert_eq!(tried.calls()[0], Call::Signs(false));
    assert!(!tried.shared.signs(tried.window));
}

#[test]
fn full_screen_row_refused_gives_the_system_its_own_and_is_counted_once() {
    let mut tried = Tried::new();
    tried.system(|system| system.holding = Holding::Unheld);
    tried.enter();
    // The looks end: the row is asked no more, and the refusal counted once.
    tried.look_to_the_end();
    assert_eq!(tried.shared.counts.unheld.load(Ordering::Relaxed), 1);
    assert_eq!(tried.state().place, ButtonsPlace::System);
    tried.calls();
    tried.moment(HeaderMoment::Changed);
    assert_eq!(tried.calls(), []);
}

#[test]
fn full_screen_signs_switched_off_are_put_out() {
    let mut tried = Tried::new();
    tried.enter();
    let over = Some([GROUP.left + 1.0, GROUP.top + 1.0]);
    tried.pointer(over);
    tried.calls();
    tried.shared.values.store(Arc::new(values(|values| {
        values.full_screen.hover_signs = false;
    })));
    tried.serve();
    assert_eq!(tried.calls()[0], Call::Signs(false));
    tried.pointer(Some([300.0, 300.0]));
    tried.pointer(over);
    assert_eq!(tried.calls(), []);
}

#[test]
fn full_screen_row_refused_gives_the_head_back() {
    let mut tried = Tried::new();
    tried.enter();
    tried.system(|system| system.holding = Holding::Unheld);
    let row = SystemButtonsRow {
        height_pt: 1.0,
        ..ROW
    };
    tried.shared.ask_row(tried.window, Some(row));
    tried.serve();
    let hold = Call::Hold(ROW.top_pt + MENU_BAR_PT);
    assert_eq!(tried.calls(), [hold, Call::Release(false)]);
    assert_eq!(tried.state().place, ButtonsPlace::System);
    // The animation may still run: a refusal is one once the looks end.
    assert_eq!(tried.shared.counts.unheld.load(Ordering::Relaxed), 0);
    tried.look_to_the_end();
    tried.calls();
    assert_eq!(tried.shared.counts.unheld.load(Ordering::Relaxed), 1);
    tried.moment(HeaderMoment::Changed);
    assert_eq!(tried.calls(), []);
}

/// The full screen asked again during its exit: the library of windows never says it left.
#[test]
fn a_full_screen_asked_again_during_its_exit_is_held_afresh() {
    let mut tried = Tried::new();
    tried.enter();
    tried.system(|system| system.style_full = false);
    tried.moment(ASKED);
    tried.serve();
    // Back in full screen, its buttons made again: the head held before answers no more.
    tried.system(|system| (system.style_full, system.holding) = (true, Holding::Unheld));
    tried.serve();
    assert_eq!(tried.state().place, ButtonsPlace::System);
    tried.system(|system| system.holding = Holding::Held(GROUP, FullScreenBar::Hidden));
    tried.after(100);
    assert_eq!(tried.state().place, ButtonsPlace::FullScreen);
    assert_eq!(tried.shared.counts.unheld.load(Ordering::Relaxed), 0);
}

/// An exit left to the system layer, which says at once that the window left: the buttons are not
/// moved before the time of the animation.
#[test]
fn an_exit_of_the_system_layer_moves_nothing_before_the_looks_end() {
    let mut tried = Tried::new();
    tried.enter();
    tried.system(|system| system.window_full = false);
    tried.moment(HeaderMoment::FullScreenLeft);
    tried.system(|system| system.style_full = false);
    tried.only_moves_at_the_last_look();
}

/// The same exit, asked while the entry still runs: the system layer starts it later on, by itself.
#[test]
fn an_exit_the_system_layer_keeps_is_given_its_time_once_it_starts() {
    let mut tried = Tried::new();
    tried.system(|system| system.window_full = true);
    tried.serve();
    tried.moment(HeaderMoment::FullScreenLeft);
    tried.look_to_the_end();
    tried.system(|system| system.style_full = true);
    tried.serve();
    tried.look_to_the_end();
    tried.calls();
    tried.full_screen(false);
    tried.serve();
    tried.only_moves_at_the_last_look();
}

/// A full screen asked during that exit does not end its time; one the system enters does.
#[test]
fn a_full_screen_after_an_exit_of_the_system_layer_is_held_once_entered() {
    let mut tried = Tried::new();
    tried.enter();
    tried.system(|system| system.window_full = false);
    tried.moment(HeaderMoment::FullScreenLeft);
    tried.system(|system| system.style_full = false);
    tried.moment(ASKED);
    assert_eq!(tried.calls(), []);
    tried.full_screen(true);
    tried.serve();
    assert_eq!(tried.state().place, ButtonsPlace::FullScreen);
    tried.calls();
    // The entry asked is looked at once, at its time.
    tried.after(1500);
    assert_eq!(tried.calls(), []);
    assert_eq!(tried.line.due(), None);
}

/// An exit, a full screen, then an exit again before the window is back in full screen: the system
/// layer starts the last one by itself, and it is given its time too.
#[test]
fn an_exit_after_a_full_screen_asked_again_is_given_its_time() {
    let mut tried = Tried::new();
    tried.enter();
    assert!(tried.leave());
    tried.system(|system| system.style_full = false);
    tried.serve();
    tried.moment(ASKED);
    assert!(!tried.leave());
    tried.moment(HeaderMoment::FullScreenLeft);
    tried.system(|system| system.style_full = true);
    tried.serve();
    tried.look_to_the_end();
    tried.calls();
    tried.full_screen(false);
    tried.serve();
    tried.only_moves_at_the_last_look();
    // The exit after it, taken by the service, is followed to its end: no look is waited.
    tried.enter();
    tried.full_screen(false);
    tried.serve();
    assert_eq!(tried.state().place, ButtonsPlace::Placed);
}

/// A system that has not laid its full screen out yet is asked again, and is no refusal.
#[test]
fn full_screen_not_laid_out_yet_is_looked_at_again() {
    let mut tried = Tried::new();
    tried.system(|system| system.holding = Holding::NotYet);
    tried.enter();
    assert_eq!(tried.state().place, ButtonsPlace::System);
    assert!(tried.line.due().is_some());
    tried.system(|system| {
        system.holding = Holding::Held(GROUP, FullScreenBar::Hidden);
    });
    tried.after(100);
    assert_eq!(tried.state().place, ButtonsPlace::FullScreen);
    assert_eq!(tried.shared.counts.unheld.load(Ordering::Relaxed), 0);
    assert_eq!(tried.line.due(), None);
}

/// A window the system gives no buttons says so, and is no row refused.
#[test]
fn a_window_without_buttons_says_none() {
    let mut tried = Tried::new();
    tried.system(|system| system.placement = Placement::NoButtons);
    tried.moment(HeaderMoment::Changed);
    assert_eq!(tried.state().place, ButtonsPlace::NoButtons);
    assert_eq!(tried.state().rect_pt, None);
    assert_eq!(tried.state().unplaced, 0);
}

#[test]
fn full_screen_bar_recalls_are_bounded() {
    let mut tried = Tried::new();
    tried.system(|system| system.holding = Holding::Held(GROUP, FullScreenBar::NotFound));
    tried.enter();
    for _ in 0..4 {
        tried.pointer(Some([300.0, 1.0]));
        tried.pointer(Some([300.0, 300.0]));
    }
    let holds = tried.calls();
    assert_eq!(holds, [Call::Hold(ROW.top_pt + MENU_BAR_PT); 2]);
    let count = &tried.shared.counts.bar_not_hidden;
    assert_eq!(count.load(Ordering::Relaxed), 1);
}

#[test]
fn an_exit_asked_is_sent_again_then_given_up() {
    let mut tried = Tried::new();
    let asked = |tried: &Tried| tried.shared.exits().first().map(|(_, exit)| exit.sends);
    let given_up = |tried: &Tried| tried.events.borrow().contains(&Told::ExitGivenUp(5));
    // Out of the full screen, the loop does it itself.
    assert!(!tried.leave());
    tried.enter();
    assert!(tried.leave());
    // Asked again while it is under way: sent once.
    assert!(tried.leave());
    assert_eq!(tried.calls(), [Call::Leave]);
    assert_eq!(asked(&tried), Some(1));
    for _ in 0..4 {
        tried.after(500);
    }
    assert_eq!(tried.calls(), [Call::Leave; 4]);
    assert_eq!(asked(&tried), Some(5));
    assert!(!given_up(&tried));
    tried.after(500);
    assert_eq!(tried.calls(), []);
    let shared = Arc::clone(&tried.shared);
    let counts = &shared.counts;
    assert_eq!(counts.exits_ignored.load(Ordering::Relaxed), 4);
    assert_eq!(counts.exits_given_up.load(Ordering::Relaxed), 1);
    assert!(given_up(&tried));
    assert_eq!(asked(&tried), None);
    assert_eq!(tried.line.due(), None);
}

/// An exit the system took, its style lost, is over at its time: the bridge then sends nothing and says
/// so, none is counted as ignored. Fault seen failing: the answer « nothing sent » read as a send.
#[test]
fn an_exit_the_system_took_is_not_counted_ignored() {
    let mut tried = Tried::new();
    tried.enter();
    assert!(tried.leave());
    tried.system(|system| system.style_full = false);
    tried.after(500);
    tried.after(5_000);
    let shared = Arc::clone(&tried.shared);
    assert_eq!(shared.counts.exits_ignored.load(Ordering::Relaxed), 0);
    assert_eq!(shared.counts.exits_given_up.load(Ordering::Relaxed), 0);
    assert!(shared.exits().is_empty());
}

/// The system animates one full screen at a time. An entry it refuses, once started, leaves the window
/// out, the library of windows saying so; one it never answers leaves the library saying the full
/// screen for ever. Both are asked again, until the window is there. Fault posed: the entry not followed → the window stays
/// out, nothing asked.
#[test]
fn an_entry_the_system_does_not_take_is_asked_again() {
    for (library_full, again) in [(false, Call::AskAgain), (true, Call::Enter)] {
        let mut tried = Tried::new();
        // The entry starts, said by both, then ends an instant later.
        tried.full_screen(true);
        tried.moment(ASKED);
        tried.serve();
        tried.full_screen(false);
        tried.system(|system| system.window_full = library_full);
        let asked = |tried: &mut Tried, ms: u64| {
            tried.after(ms);
            let calls = tried.calls();
            calls.iter().filter(|call| **call == again).count()
        };
        assert_eq!(asked(&mut tried, 1400), 0, "an animation may run");
        assert_eq!(asked(&mut tried, 100), 1);
        assert_eq!(asked(&mut tried, 1400), 0);
        assert_eq!(asked(&mut tried, 100), 1, "{again:?}");
        tried.full_screen(true);
        assert_eq!(asked(&mut tried, 100), 0);
        assert_eq!(tried.state().place, ButtonsPlace::FullScreen);
        assert_eq!(asked(&mut tried, 60_000), 0, "it ended");
        let shared = Arc::clone(&tried.shared);
        let counts = &shared.counts;
        assert_eq!(counts.entries_ignored.load(Ordering::Relaxed), 2);
        assert_eq!(counts.entries_given_up.load(Ordering::Relaxed), 0);
        assert_eq!(tried.line.due(), None);
    }
}

/// An entry never taken is given up after its last time; one left meanwhile, or exclusive, is not asked
/// again.
#[test]
fn an_entry_is_not_asked_for_ever() {
    let entries = |tried: &mut Tried| {
        for _ in 0..200 {
            tried.after(100);
        }
        let calls = tried.calls();
        let asked = calls.iter().filter(|call| **call == Call::AskAgain).count();
        let given_up = &tried.shared.counts.entries_given_up;
        (asked, given_up.load(Ordering::Relaxed), tried.line.due())
    };
    let mut tried = Tried::new();
    tried.moment(ASKED);
    assert_eq!(entries(&mut tried), (4, 1, None));
    let mut tried = Tried::new();
    tried.moment(ASKED);
    assert!(!tried.leave());
    assert_eq!(entries(&mut tried), (0, 0, None));
    tried.moment(HeaderMoment::FullScreenAsked { exclusive: true });
    assert_eq!(entries(&mut tried), (0, 0, None));
}

/// A window entered, then left by the person or by a command before the entry is due, stays out; so does
/// one whose entry is refused after an exit was asked of it. Fault posed: the entry followed until it is
/// due, whoever left → the window goes back in full screen.
#[test]
fn an_entry_never_undoes_an_exit() {
    let asked_again = |tried: &mut Tried| {
        for _ in 0..200 {
            tried.after(100);
        }
        let again = [Call::AskAgain, Call::Enter];
        let calls = tried.calls();
        assert_eq!(tried.line.due(), None);
        calls.iter().filter(|call| again.contains(call)).count()
    };
    let entered = || {
        let mut tried = Tried::new();
        tried.moment(ASKED);
        tried.full_screen(true);
        tried.serve();
        tried
    };
    // By the person: the green button, or its key.
    let mut tried = entered();
    tried.after(500);
    tried.after(300);
    tried.full_screen(false);
    assert_eq!(asked_again(&mut tried), 0, "left by the person");
    // By a command, even at once.
    let mut tried = entered();
    assert!(tried.leave());
    tried.full_screen(false);
    assert_eq!(asked_again(&mut tried), 0, "left by a command");
    // By a command while the entry starts, which the system then refuses.
    let mut tried = Tried::new();
    tried.moment(ASKED);
    tried.system(|system| system.window_full = true);
    tried.serve();
    assert!(tried.leave());
    tried.full_screen(false);
    assert_eq!(asked_again(&mut tried), 0, "refused after an exit asked");
}

/// An exit the system starts just as the last wait ends is taken: neither sent again, nor given up.
#[test]
fn an_exit_that_starts_at_its_last_look_is_not_given_up() {
    let mut tried = Tried::with(values(|values| values.full_screen.exit_resend_span_ms = 0));
    tried.enter();
    assert!(tried.leave());
    tried.system(|system| system.style_full = false);
    tried.after(500);
    // Under way: a request is the system layer's, which may hold another mode for the end.
    assert!(!tried.leave());
    let shared = Arc::clone(&tried.shared);
    let counts = &shared.counts;
    assert_eq!(counts.exits_given_up.load(Ordering::Relaxed), 0);
    assert_eq!(tried.line.due(), None);
    // The looks at the exit are counted, and what became of the title bar once it ends.
    tried.serve();
    assert!(counts.exit_mask_reads.load(Ordering::Relaxed) > 0);
    tried.system(|system| {
        system.window_full = false;
        system.given_back = GivenBack {
            bar_put_away: true,
            bar_in_another_window: true,
        };
    });
    tried.serve();
    assert_eq!(counts.bar_windows_put_away.load(Ordering::Relaxed), 1);
    assert_eq!(counts.bar_in_another_window.load(Ordering::Relaxed), 1);
}

#[test]
fn an_exit_asked_during_the_entry_is_kept_until_it_ends() {
    let mut tried = Tried::new();
    tried.calls();
    tried.system(|system| system.window_full = true);
    tried.serve();
    assert!(tried.leave());
    assert!(tried.leave());
    assert_eq!(tried.calls(), []);
    let kept = tried
        .shared
        .counts
        .exit_requests_kept
        .load(Ordering::Relaxed);
    assert_eq!(kept, 1);
    tried.system(|system| system.style_full = true);
    tried.serve();
    assert!(tried.calls().contains(&Call::Leave));
    // An entry asked after it: the exit never undoes it.
    tried.moment(ASKED);
    tried.calls();
    tried.after(5_000);
    assert_eq!(tried.calls(), []);
}

/// The parts of the header of the window: it drags the window left of 100 pixels.
fn drag_part(tried: &Tried) -> WindowPartWriter {
    let mut writer = WindowPartWriter::new(core::num::NonZeroUsize::MIN, 1);
    let zone = WindowPartZone {
        part: WindowPart::Drag,
        rect_px: Rect {
            left: 0.0,
            top: 0.0,
            width: 100.0,
            height: 80.0,
        },
    };
    let _published = writer.publish(&[zone]);
    tried
        .shared
        .say_parts(tried.window, Arc::clone(writer.cell()));
    writer
}

#[test]
fn a_press_drags_the_window_by_its_parts_alone() {
    let mut tried = Tried::new();
    let _writer = drag_part(&tried);
    let system = tried.system.clone();
    let press = |tried: &mut Tried, at_pt| {
        tried.pointer(Some(at_pt));
        tried.line.pressed(tried.window, &system)
    };
    assert_eq!(press(&mut tried, [10.0, 10.0]), HeaderPress::Drag);
    assert_eq!(press(&mut tried, [60.0, 10.0]), HeaderPress::Passed);
    tried.system(|system| system.clicks = 2);
    assert_eq!(
        press(&mut tried, [10.0, 10.0]),
        HeaderPress::ToggleMaximized
    );
    tried.system(|system| system.choice = Some("Minimize"));
    assert_eq!(press(&mut tried, [10.0, 10.0]), HeaderPress::Minimize);
    // What the project takes from the person, no click asks.
    for (choice, button) in [
        ("Minimize", WindowButton::Minimize),
        ("Fill", WindowButton::Maximize),
    ] {
        tried.system(|system| (system.choice, system.refused) = (Some(choice), Some(button)));
        assert_eq!(press(&mut tried, [10.0, 10.0]), HeaderPress::Taken);
    }
    // A third click, and a press the system receives no more: nothing asked of it.
    for clicks in [3, 0] {
        tried.system(|system| system.clicks = clicks);
        assert_eq!(press(&mut tried, [10.0, 10.0]), HeaderPress::Taken);
    }
    // A window in full screen stays where it is.
    tried.enter();
    tried.system(|system| system.clicks = 1);
    assert_eq!(press(&mut tried, [10.0, 10.0]), HeaderPress::Taken);
}

#[test]
fn double_click_follows_the_system_preference() {
    use HeaderClick as Choice;
    let by = |choice, name: Option<&str>| double_click(choice, || name.map(str::to_owned));
    let maximise = HeaderPress::ToggleMaximized;
    for name in [None, Some("Fill"), Some("Maximize"), Some("Other")] {
        assert_eq!(by(Choice::System, name), maximise);
    }
    assert_eq!(by(Choice::System, Some("Minimize")), HeaderPress::Minimize);
    assert_eq!(by(Choice::System, Some("None")), HeaderPress::Taken);
    // The setting of the engine wins over the system's.
    assert_eq!(by(Choice::Maximize, Some("None")), maximise);
    assert_eq!(by(Choice::Minimize, None), HeaderPress::Minimize);
    for nothing in [Choice::None, Choice::Lower, Choice::WindowMenu] {
        assert_eq!(by(nothing, None), HeaderPress::Taken);
    }
}

#[test]
fn each_window_has_its_own_buttons() {
    let mut tried = Tried::new();
    let other = WindowId::from_raw(handle_at(1));
    let system = tried.system.clone();
    tried
        .line
        .moment(other, HeaderMoment::Opened, &system, tried.now);
    let place = |window| tried.shared.state(window).map(|state| state.place);
    assert_eq!(place(tried.window), Some(ButtonsPlace::Placed));
    // No row asked of the second: its buttons stay the system's.
    assert_eq!(place(other), Some(ButtonsPlace::System));
}

#[test]
fn a_module_that_stops_gives_everything_back() {
    let mut tried = Tried::new();
    tried.calls();
    tried.shared.stopping.store(true, Ordering::Release);
    assert!(!tried.line.ended());
    tried.serve();
    assert_eq!(tried.calls(), [Call::Restore]);
    assert!(tried.line.ended());
}

#[test]
fn a_move_of_the_pointer_and_a_batch_at_rest_allocate_nothing() {
    let mut tried = Tried::new();
    let _writer = drag_part(&tried);
    tried.enter();
    tried.pointer(Some([300.0, 300.0]));
    tried.serve();
    let counted = allocations_of!(|| {
        for step in 0..100_u32 {
            tried.pointer(Some([300.0 + f64::from(step), 300.0]));
            tried.serve();
        }
    });
    assert_eq!(counted, 0);
}
