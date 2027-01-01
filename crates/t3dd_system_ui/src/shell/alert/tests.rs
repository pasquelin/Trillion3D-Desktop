//! The alerts followed over a double of the system, which says what it was asked.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::allocations_of;
use t3dd_platform::{DisplayKey, HeaderWindow, HeaderWindows, WindowId};

use crate::alert::tests::{Heard, ask, delete, shared};
use crate::alert::{AlertAnswer, AlertOrigin, AlertRequest, AlertShared, AlertState};
use crate::settings::Values;
use crate::shell::SystemPart;
use crate::shell::sheet::{Chosen, Opening, SheetsBridge, SheetsLine};
use crate::state::Shared;

/// What the system of the tests was asked, and what it answers.
#[derive(Default)]
struct System {
    /// The alerts on the screen, and what receives their button.
    shown: Vec<(u64, Chosen<AlertRequest>)>,
    /// The alerts taken away.
    closed: Vec<u64>,
    /// The answer to an alert to show, when it is not that it shows.
    refuses: Option<Opening>,
    /// Where the thread of an alert says at once that the system shows none.
    left_at_once: Option<Arc<AlertShared>>,
    mouse_held: bool,
    /// The slots of the windows that closed.
    gone: Vec<u32>,
    /// The windows that are not there are asked, and not made yet.
    unmade: bool,
}

#[derive(Clone, Default)]
struct Double(Rc<RefCell<System>>);

impl SheetsBridge<AlertRequest> for Double {
    fn open(
        &mut self,
        request: u64,
        _: &dyn HeaderWindow,
        _: &AlertRequest,
        pressed: Chosen<AlertRequest>,
    ) -> Opening {
        let mut system = self.0.borrow_mut();
        if let Some(refuses) = system.refuses {
            return refuses;
        }
        if let Some(alerts) = &system.left_at_once {
            alerts.say(request, AlertState::Absent);
        }
        system.shown.push((request, pressed));
        Opening::Open
    }
    fn close(&mut self, request: u64) {
        let mut system = self.0.borrow_mut();
        system.shown.retain(|(shown, _)| *shown != request);
        system.closed.push(request);
    }
    fn mouse_held(&self) -> bool {
        self.0.borrow().mouse_held
    }
}

/// A window of the tests, which no box of the system reads.
pub(crate) struct StillWindow;

impl HeaderWindow for StillWindow {
    fn handle(&self) -> Option<raw_window_handle::WindowHandle<'_>> {
        None
    }
    fn scale(&self) -> f64 {
        2.0
    }
    fn full_screen(&self) -> bool {
        false
    }
    fn maximized(&self) -> bool {
        false
    }
    fn display(&self) -> Option<DisplayKey> {
        None
    }
}

impl HeaderWindows for Double {
    fn window(&mut self, id: WindowId) -> Option<&dyn HeaderWindow> {
        if self.0.borrow().gone.contains(&id.raw().index()) {
            return None;
        }
        Some(&StillWindow)
    }
    fn asked(&self, _: WindowId) -> bool {
        self.0.borrow().unmade
    }
}

/// The line over the double.
struct Tried {
    line: SheetsLine<AlertRequest>,
    system: Double,
    alerts: Arc<AlertShared>,
    heard: Heard,
}

impl Tried {
    fn new() -> Self {
        let (alerts, heard) = shared();
        let system = Double::default();
        let values = Arc::new(Shared::new(1, Values::default()));
        Self {
            line: SheetsLine::new(Arc::clone(&alerts), values, Box::new(system.clone())),
            system,
            alerts,
            heard,
        }
    }

    fn serve_at(&mut self, now: u64) {
        self.line.serve(&mut self.system.clone(), Nanos(now));
    }

    fn system(&self, change: impl FnOnce(&mut System)) {
        change(&mut self.system.0.borrow_mut());
    }

    /// The alerts on the screen.
    fn shown(&self) -> Vec<u64> {
        let system = self.system.0.borrow();
        system.shown.iter().map(|(request, _)| *request).collect()
    }

    /// A person presses the button `button` of the first alert on the screen.
    fn press(&self, button: u32) {
        let system = self.system.0.borrow();
        let (_, pressed) = system.shown.first().unwrap_or_else(|| panic!("an alert"));
        pressed(Some(button), AlertOrigin::Person);
    }

    fn state(&self, request: u64) -> Option<AlertState> {
        self.alerts.view(request).map(|view| view.state)
    }
}

fn answered(button: u32, origin: AlertOrigin) -> Option<AlertState> {
    Some(AlertState::Answered(AlertAnswer { button, origin }))
}

/// The turns of the main thread go on while an alert is open: each returns at once, calls nothing of
/// the system, allocates nothing and asks no other turn.
#[test]
fn modal_alert_keeps_the_simulation_running() {
    let mut tried = Tried::new();
    let request = ask(&tried.alerts, 0, delete(false));
    tried.serve_at(5);
    assert_eq!(tried.shown(), [request]);
    assert_eq!(tried.state(request), Some(AlertState::Open));
    let mut windows = tried.system.clone();
    let mut turns = 0;
    let counted = allocations_of!(|| {
        for _ in 0..100 {
            tried.line.serve(&mut windows, Nanos(5));
            turns += 1;
        }
    });
    assert_eq!((turns, counted), (100, 0));
    assert_eq!(tried.line.due(), None, "no turn asked");
    assert_eq!(tried.state(request), Some(AlertState::Open));
}

/// The program that shows the alerts is not here, and its thread says so before the turn that started it
/// ends: the alert is the interface's to answer, not one open that nobody sees.
#[test]
fn an_alert_its_thread_leaves_at_once_is_the_interface_s() {
    let mut tried = Tried::new();
    let alerts = Arc::clone(&tried.alerts);
    tried.system(|system| system.left_at_once = Some(alerts));
    let request = ask(&tried.alerts, 0, delete(false));
    tried.serve_at(5);
    assert_eq!(tried.state(request), Some(AlertState::Absent));
}

#[test]
fn one_alert_a_window_shows_and_the_next_follows_the_answer() {
    let mut tried = Tried::new();
    let first = ask(&tried.alerts, 0, delete(false));
    let second = ask(&tried.alerts, 0, delete(false));
    let elsewhere = ask(&tried.alerts, 1, delete(false));
    tried.serve_at(5);
    assert_eq!(tried.shown(), [first, elsewhere]);
    tried.press(0);
    assert_eq!(tried.state(first), answered(0, AlertOrigin::Person));
    tried.serve_at(5);
    assert_eq!(tried.shown(), [elsewhere, second]);
    let told = AlertAnswer {
        button: 0,
        origin: AlertOrigin::Person,
    };
    assert_eq!(*tried.heard.locked(), [(first, told)], "said once");
}

#[test]
fn an_alert_closed_by_a_command_leaves_the_screen_and_a_late_press_is_nothing() {
    let mut tried = Tried::new();
    let request = ask(&tried.alerts, 0, delete(true));
    tried.serve_at(5);
    assert!(tried.alerts.answer(request, None, AlertOrigin::Command));
    tried.press(0);
    assert_eq!(tried.state(request), answered(1, AlertOrigin::Command));
    tried.serve_at(5);
    assert!(tried.shown().is_empty());
    assert_eq!(tried.system.0.borrow().closed, [request]);
}

/// The system takes the alert away itself, no button pressed: it never waits for ever.
#[test]
fn an_alert_that_leaves_without_a_press_answers_the_button_that_loses_nothing() {
    let mut tried = Tried::new();
    let request = ask(&tried.alerts, 0, delete(true));
    tried.serve_at(5);
    tried.system(|system| {
        let (_, pressed) = system.shown.pop().unwrap_or_else(|| panic!("an alert"));
        pressed(None, AlertOrigin::System);
    });
    assert_eq!(tried.state(request), answered(1, AlertOrigin::System));
}

/// A window gone, before its alert shows, while it shows, or said about to close.
#[test]
fn an_alert_never_outlives_its_window() {
    let mut tried = Tried::new();
    let shown = ask(&tried.alerts, 0, delete(true));
    let waits = ask(&tried.alerts, 0, delete(true));
    tried.serve_at(5);
    tried.system(|system| system.gone.push(0));
    tried.serve_at(5);
    for request in [shown, waits] {
        assert_eq!(tried.state(request), answered(1, AlertOrigin::System));
    }
    assert!(tried.shown().is_empty());
    let other = ask(&tried.alerts, 1, delete(true));
    tried.serve_at(5);
    let window = tried.alerts.view(other).and_then(|view| view.parent);
    tried
        .line
        .closing(window.unwrap_or_else(|| panic!("a window")), &StillWindow);
    assert_eq!(tried.state(other), answered(1, AlertOrigin::System));
    assert!(tried.shown().is_empty());
}

/// An alert asked over a window the loop has not made yet waits for it, instead of being answered by
/// the system.
#[test]
fn an_alert_waits_for_a_window_that_is_not_made_yet() {
    let mut tried = Tried::new();
    let request = ask(&tried.alerts, 0, delete(true));
    tried.system(|system| {
        system.gone.push(0);
        system.unmade = true;
    });
    tried.serve_at(5);
    assert_eq!(tried.state(request), Some(AlertState::Asked));
    let due = tried.line.due().unwrap_or_else(|| panic!("another turn"));
    tried.system(|system| system.gone.clear());
    tried.serve_at(due.0);
    assert_eq!(tried.shown(), [request]);
}

/// The part of `macos_sheet_ignores_a_press_begun_before_it` that is ours: an alert for a person only
/// waits for the release of the mouse, without holding the loop.
#[test]
fn a_person_only_alert_waits_for_the_release_of_the_mouse() {
    let mut tried = Tried::new();
    tried.system(|system| system.mouse_held = true);
    let request = ask(&tried.alerts, 0, delete(true));
    let plain = ask(&tried.alerts, 1, delete(false));
    tried.serve_at(5);
    assert_eq!(tried.shown(), [plain], "for a person only alone");
    let due = tried.line.due().unwrap_or_else(|| panic!("another turn"));
    assert!(due > Nanos(5));
    tried.system(|system| system.mouse_held = false);
    tried.serve_at(due.0 - 1);
    assert_eq!(tried.shown(), [plain], "not before its time");
    tried.serve_at(due.0);
    assert_eq!(tried.shown(), [plain, request]);
    assert_eq!(tried.line.due(), None);
}

#[test]
fn an_alert_the_system_cannot_show_yet_waits_and_one_it_never_shows_is_absent() {
    let mut tried = Tried::new();
    tried.system(|system| system.refuses = Some(Opening::Busy));
    let request = ask(&tried.alerts, 0, delete(false));
    tried.serve_at(5);
    assert_eq!(tried.state(request), Some(AlertState::Asked));
    let due = tried.line.due().unwrap_or_else(|| panic!("another turn"));
    tried.system(|system| system.refuses = Some(Opening::Absent));
    tried.serve_at(due.0);
    assert_eq!(tried.state(request), Some(AlertState::Absent));
    assert_eq!(tried.line.due(), None);
}

#[test]
fn the_end_takes_every_alert_away() {
    let mut tried = Tried::new();
    let request = ask(&tried.alerts, 0, delete(true));
    tried.serve_at(5);
    tried.system(|system| system.refuses = Some(Opening::Busy));
    let _waits = ask(&tried.alerts, 1, delete(false));
    tried.serve_at(5);
    assert!(tried.line.due().is_some());
    tried.alerts.end();
    tried.serve_at(5);
    assert!(tried.line.ended());
    assert_eq!(
        tried.line.due(),
        None,
        "no turn asked for one that never shows"
    );
    assert!(tried.shown().is_empty());
    assert_eq!(tried.state(request), answered(1, AlertOrigin::System));
}
