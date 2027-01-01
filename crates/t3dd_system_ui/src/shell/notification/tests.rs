//! The notifications followed over a double of the centre, which says what it was asked.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::allocations_of;
use t3dd_platform::{HeaderWindow, HeaderWindows, WindowId};

use super::{NotificationBridge, NotificationsLine};
use crate::asked::AnswerOrigin;
use crate::notification::tests::{Ends, ask, shared};
use crate::notification::{
    NotificationAuthorization, NotificationEnd, NotificationRefusal, NotificationRequest,
    NotificationShared, NotificationState,
};
use crate::settings::{NotificationSettings, Values};
use crate::shell::SystemPart;
use crate::state::Shared;

/// The notifications the tests let wait.
const KEPT: u32 = 8;

/// What the centre of the tests was asked.
#[derive(Default)]
struct Center {
    /// The program runs from no bundle.
    bare: bool,
    /// Its last calls are not over.
    late: bool,
    calls: Vec<String>,
}

#[derive(Clone, Default)]
struct Double(Rc<RefCell<Center>>);

impl Double {
    fn called(&self, call: String) {
        self.0.borrow_mut().calls.push(call);
    }
}

impl NotificationBridge for Double {
    fn open(&mut self) -> Result<(), NotificationRefusal> {
        self.called("open".to_owned());
        if self.0.borrow().bare {
            Err(NotificationRefusal::NoBundle)
        } else {
            Ok(())
        }
    }
    fn read_authorization(&mut self) {
        self.called("read".to_owned());
    }
    fn ask(&mut self, request: u64) {
        self.called(format!("ask {request}"));
    }
    fn post(&mut self, request: u64, _: &NotificationRequest, _: &NotificationSettings) {
        self.called(format!("post {request}"));
    }
    fn withdraw(&mut self, request: u64) {
        self.called(format!("withdraw {request}"));
    }
    fn clear(&mut self) {
        self.called("clear".to_owned());
    }
    fn finish(&mut self, _: Nanos) -> bool {
        !self.0.borrow().late
    }
}

/// No window: a notification has none.
struct NoWindows;

impl HeaderWindows for NoWindows {
    fn window(&mut self, _: WindowId) -> Option<&dyn HeaderWindow> {
        None
    }
    fn asked(&self, _: WindowId) -> bool {
        false
    }
}

struct Tried {
    line: NotificationsLine,
    center: Double,
    notifications: Arc<NotificationShared>,
    values: Arc<Shared>,
    ends: Ends,
}

impl Tried {
    fn new() -> Self {
        let (notifications, ends) = shared();
        let center = Double::default();
        let values = Arc::new(Shared::new(1, Values::default()));
        Self {
            line: NotificationsLine::new(
                Arc::clone(&notifications),
                Arc::clone(&values),
                Box::new(center.clone()),
            ),
            values,
            center,
            notifications,
            ends,
        }
    }

    /// One turn: the calls it made.
    fn turn(&mut self) -> Vec<String> {
        self.line.serve(&mut NoWindows, Nanos(0));
        core::mem::take(&mut self.center.0.borrow_mut().calls)
    }

    fn state(&self, request: u64) -> Option<NotificationState> {
        self.notifications
            .asked
            .view(request)
            .map(|kept| kept.state)
    }

    /// A notification the person allowed, handed to the system.
    fn posted(&mut self, replaces: Option<u64>) -> u64 {
        let request = ask(&self.notifications, replaces, KEPT);
        let _ = self.turn();
        self.notifications.say_allowed(request, true);
        assert!(self.turn().contains(&format!("post {request}")));
        self.notifications.say_shown(request);
        request
    }
}

/// The person is asked first, and the system receives the notification only once they allow it.
#[test]
fn a_notification_waits_for_the_person_to_allow_it() {
    let mut tried = Tried::new();
    let request = ask(&tried.notifications, None, KEPT);
    assert_eq!(tried.turn(), ["open", "ask 1"]);
    // Another one makes the main thread look again: the first is neither asked nor handed over.
    let other = ask(&tried.notifications, None, KEPT);
    assert_eq!(tried.turn(), ["ask 2"], "asked once, not shown yet");
    assert!(tried.notifications.asked.close(other));
    assert_eq!(tried.turn(), [""; 0]);
    tried.notifications.question(request)(true);
    assert_eq!(tried.turn(), ["post 1"]);
    assert_eq!(
        tried.notifications.authorization(),
        NotificationAuthorization::Granted
    );
    let pressed = NotificationEnd::Activated { by_action: true };
    let asked = &tried.notifications.asked;
    assert!(asked.answer(request, Some(pressed), AnswerOrigin::Person));
    assert_eq!(
        tried.ends.locked().last(),
        Some(&(request, pressed, AnswerOrigin::Person))
    );
    assert_eq!(tried.turn(), ["withdraw 1"], "it leaves the centre");
}

/// A refusal of the person is said, the system receives nothing, and what they said is read again.
#[test]
fn a_notification_the_person_refuses_is_said_refused() {
    let mut tried = Tried::new();
    let request = ask(&tried.notifications, None, KEPT);
    let _ = tried.turn();
    tried.notifications.say_allowed(request, false);
    assert_eq!(tried.turn(), ["read"], "nothing handed to the system");
    let refused = NotificationEnd::Refused(NotificationRefusal::Denied);
    assert_eq!(
        tried.state(request),
        Some(NotificationState::Ended(refused, AnswerOrigin::System))
    );
}

/// The setting turned off while the person is asked: their yes shows nothing any more.
#[test]
fn a_notification_switched_off_meanwhile_is_not_shown() {
    let mut tried = Tried::new();
    let request = ask(&tried.notifications, None, KEPT);
    let _ = tried.turn();
    let mut off = Values::default();
    off.notification.enabled = false;
    tried.values.values.store(Arc::new(off));
    tried.notifications.say_allowed(request, true);
    assert_eq!(tried.turn(), [""; 0]);
    let refused = NotificationEnd::Refused(NotificationRefusal::Disabled);
    assert_eq!(
        tried.state(request),
        Some(NotificationState::Ended(refused, AnswerOrigin::System))
    );
}

/// Without a bundle, only the reading of the bundle is asked: no other call.
#[test]
fn a_bare_program_asks_nothing_of_the_center() {
    let mut tried = Tried::new();
    tried.center.0.borrow_mut().bare = true;
    let request = ask(&tried.notifications, None, KEPT);
    assert_eq!(tried.turn(), ["open"]);
    let refused = NotificationEnd::Refused(NotificationRefusal::NoBundle);
    assert_eq!(
        *tried.ends.locked(),
        [(request, refused, AnswerOrigin::System)]
    );
}

/// The one replaced leaves the screen; one closed before the person answers is never handed over.
#[test]
fn a_notification_replaced_or_closed_leaves_the_screen() {
    let mut tried = Tried::new();
    let first = tried.posted(None);
    let second = ask(&tried.notifications, Some(first), KEPT);
    assert_eq!(tried.turn(), ["ask 2"], "it stays until the other comes");
    tried.notifications.say_allowed(second, true);
    assert_eq!(tried.turn(), ["post 2"]);
    tried.notifications.say_shown(second);
    assert_eq!(tried.turn(), ["withdraw 1"]);
    let third = ask(&tried.notifications, None, KEPT);
    assert_eq!(tried.turn(), ["ask 3"]);
    assert!(tried.notifications.asked.close(third));
    tried.notifications.say_allowed(third, true);
    assert_eq!(tried.turn(), [""; 0], "closed meanwhile: never shown");
}

/// The turn that comes as the module stops, before each one is answered: none stays on the screen.
#[test]
fn a_stop_leaves_no_notification_behind() {
    let mut tried = Tried::new();
    let _ = tried.posted(None);
    let _ = tried.posted(None);
    tried.notifications.asked.begin_end();
    assert_eq!(tried.turn(), ["withdraw 1", "withdraw 2"]);
    assert!(tried.line.ended());
}

/// What the system keeps of the program goes once, and before a notification asked in the same turn, which
/// registers the program again.
#[test]
fn a_clear_goes_before_the_next_notification() {
    let mut tried = Tried::new();
    tried.notifications.ask_clear();
    assert_eq!(tried.turn(), ["open", "clear"]);
    assert_eq!(tried.turn(), [""; 0], "once");
}

/// The loop of the windows leaves before the module stops: none stays on the screen. Fault seen failing:
/// the notifications of macOS left in the centre as the program ends.
#[test]
fn the_notifications_leave_with_the_loop() {
    let mut tried = Tried::new();
    let _ = tried.posted(None);
    let _ = tried.posted(None);
    let center = tried.center.clone();
    drop(tried);
    assert_eq!(center.0.borrow().calls, ["withdraw 1", "withdraw 2"]);
}

/// A system that may show one said nothing of the person: it is no agreement. Fault seen failing: the
/// agreement written with each notification.
#[test]
fn a_notification_that_may_show_is_no_agreement() {
    let mut tried = Tried::new();
    let before = tried.notifications.authorization();
    let _ = tried.posted(None);
    assert_ne!(before, NotificationAuthorization::Granted);
    assert_eq!(tried.notifications.authorization(), before);
}

/// A system slow to take the last ones away: the main thread looks again, and never waits for it.
#[test]
fn a_slow_end_is_looked_at_again() {
    let mut tried = Tried::new();
    let _ = tried.posted(None);
    tried.center.0.borrow_mut().late = true;
    tried.notifications.asked.end();
    assert!(!tried.line.ended(), "one is still on the screen");
    assert_eq!(tried.turn(), ["withdraw 1"]);
    assert!(!tried.line.ended() && tried.line.due().is_some());
    tried.center.0.borrow_mut().late = false;
    assert_eq!(tried.turn(), [""; 0], "withdrawn once");
    assert!(tried.line.ended() && tried.line.due().is_none());
}

/// At rest a turn calls nothing and allocates nothing.
#[test]
fn notifications_at_rest_cost_nothing() {
    let mut tried = Tried::new();
    let allocated = allocations_of!(|| tried.line.serve(&mut NoWindows, Nanos(0)));
    assert_eq!(allocated, 0);
    assert_eq!(tried.turn(), [""; 0]);
    assert!(tried.line.due().is_none());
}

/// A click on a notification of a run before names no request of this one.
#[test]
fn a_notification_of_another_run_is_not_ours() {
    let names = super::names::Names::of_this_run();
    assert_eq!(names.request(&names.name(7)), Some(7));
    assert_eq!(names.request("t3dd.0.0.7"), None);
}
