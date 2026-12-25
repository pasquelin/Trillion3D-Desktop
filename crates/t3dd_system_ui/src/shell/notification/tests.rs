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
    fn open(&mut self) -> bool {
        self.called("open".to_owned());
        !self.0.borrow().bare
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
    tried.notifications.say_allowed(request, true);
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

/// A person who never answers: the questions the system holds are bounded, and an answer asks the next.
#[test]
fn the_questions_without_an_answer_are_bounded() {
    let mut tried = Tried::new();
    let mut one = Values::default();
    one.notification.kept = 1;
    tried.values.values.store(Arc::new(one));
    let first = ask(&tried.notifications, None, KEPT);
    let _ = ask(&tried.notifications, None, KEPT);
    assert_eq!(tried.turn(), ["open", "ask 1", "read"]);
    assert!(tried.notifications.asked.close(first));
    assert_eq!(tried.turn(), ["read"], "the system still holds the first");
    tried.notifications.say_allowed(first, true);
    assert_eq!(tried.turn(), ["ask 2"]);
}

/// The first question has no answer, and the person answers in the settings of the system: those that wait
/// for their question are not held for ever.
#[test]
fn an_answer_given_in_the_settings_frees_those_that_wait() {
    for (said, wanted) in [
        (NotificationAuthorization::Granted, "ask 2"),
        (NotificationAuthorization::Denied, "read"),
    ] {
        let mut tried = Tried::new();
        let mut one = Values::default();
        one.notification.kept = 1;
        tried.values.values.store(Arc::new(one));
        let _ = ask(&tried.notifications, None, KEPT);
        let second = ask(&tried.notifications, None, KEPT);
        let _ = tried.turn();
        tried.notifications.say_authorization(said);
        assert_eq!(tried.turn(), [wanted]);
        let waits = said == NotificationAuthorization::Granted;
        assert_eq!(tried.notifications.asked.waits(second), waits);
    }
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

/// The module stops: what is on the screen goes, then the line is done.
#[test]
fn the_notifications_leave_with_the_module() {
    let mut tried = Tried::new();
    let _ = tried.posted(None);
    tried.notifications.asked.end();
    assert!(!tried.line.ended());
    assert_eq!(tried.turn(), ["withdraw 1"]);
    assert!(tried.line.ended());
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
#[cfg(target_os = "macos")]
#[test]
fn a_notification_of_another_run_is_not_ours() {
    let names = super::center::Names::of_this_run();
    assert_eq!(names.request(&names.name(7)), Some(7));
    assert_eq!(names.request("t3dd.0.0.7"), None);
}
