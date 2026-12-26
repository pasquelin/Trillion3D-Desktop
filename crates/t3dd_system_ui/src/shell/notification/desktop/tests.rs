//! What is asked of a desktop of Linux for a notification, and what is read of its words. The
//! notifications over a real bus are in `tests/desktop_notification.rs`.

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use zbus::fdo;

use super::*;
use crate::settings::LinuxNotifier::{Auto, Portal, Service};
use crate::sleeper::ended_within;

/// The portal takes the notification of a program it does not know, and shows nothing: out of a sandbox it is
/// asked only when the person chose it.
#[test]
fn a_notification_takes_the_ways_the_person_chose() {
    assert_eq!(ways(Auto, false), [Service]);
    assert_eq!(ways(Auto, true), [Portal, Service]);
    for sandboxed in [false, true] {
        assert_eq!(ways(Service, sandboxed), [Service]);
        assert_eq!(ways(Portal, sandboxed), [Portal]);
    }
}

/// The words of a person are words: a service that reads markup shows them whole, and the bus takes them.
#[test]
fn the_words_of_a_notification_are_never_read_as_markup() {
    assert_eq!(marked("<b>A & B</b>\n\0"), "&lt;b&gt;A &amp; B&lt;/b&gt;\n");
    assert_eq!(plain("<b>\0\u{1b}[1m\n"), "<b>[1m\n");
}

/// Each way to show nothing has its reason, that of a service that answers too late comprised.
#[test]
fn each_refusal_of_the_desktop_has_its_reason() {
    let of = |error| why(&zbus::Error::FDO(Box::new(error)));
    let said = String::new;
    assert_eq!(
        of(fdo::Error::ServiceUnknown(said())),
        NotificationRefusal::NoService
    );
    assert_eq!(of(fdo::Error::NoReply(said())), NotificationRefusal::Silent);
    assert_eq!(
        of(fdo::Error::LimitsExceeded(said())),
        NotificationRefusal::Failed
    );
}

/// A press and an end are those of a person only when the desktop says so.
#[test]
fn a_time_that_passed_is_no_act_of_a_person() {
    assert_eq!(closed_by(CLOSED_BY_THE_PERSON), AnswerOrigin::Person);
    for nobody in [1, 3, 4] {
        assert_eq!(closed_by(nobody), AnswerOrigin::System);
    }
    let pressed = |by_action| Some(NotificationEnd::Activated { by_action });
    assert_eq!(pressed_end(BUTTON), pressed(true));
    assert_eq!(pressed_end(SERVICE_BODY), pressed(false));
    assert_eq!(pressed_end(BODY), pressed(false));
    assert_eq!(pressed_end("inline-reply"), None);
}

/// A question the desktop never answers holds the thread no longer than the end lets it.
#[test]
fn a_question_is_left_there_once_the_end_waits_no_longer() {
    let waking = Waking::default();
    let ended = std::thread::scope(|scope| {
        scope.spawn(|| waking.give_up());
        let question = waking.sleeper.unless(|| waking.given_up(), pending::<()>());
        ended_within(TEST_WAIT_LIMIT, question)
    });
    assert_eq!(ended, Some(None));
}
