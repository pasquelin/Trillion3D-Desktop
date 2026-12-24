//! The alerts of the system
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`):
//! a question or a word to a person, in a box the system draws over a window. Here are the request,
//! its checks, and what the threads share; the main thread shows it (`shell::alert`).
//!
//! Two rules hold for each alert. The button Enter presses never loses work. No command chooses a
//! button: a command reads an alert or closes it, which answers the button that loses nothing.
//!
//! Nothing waits for an answer but `system_ui.alert.wait`, on a thread of work. The mutex is taken when
//! an alert is asked, answered or read alone, never at an image; at rest the main thread reads one
//! flag.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_base::{EngineError, ErrorMessage};
use t3dd_platform::WindowId;

use crate::codes;
use crate::settings::OsDialogSettings;
use crate::state::SystemUi;

/// Fixed (structure): the most buttons of an alert: past three, a person no longer reads them.
pub(crate) const BUTTONS_MOST: u32 = 3;

/// How grave an alert is: the system shows it by its picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AlertLevel {
    /// Something to know.
    #[default]
    Info,
    /// Something may go wrong, or work may be lost.
    Warning,
    /// Something went wrong.
    Error,
}

impl AlertLevel {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// The level its name in a command gives.
    pub(crate) fn of_name(name: &str) -> Option<Self> {
        [Self::Info, Self::Warning, Self::Error]
            .into_iter()
            .find(|level| level.name() == name)
    }
}

/// What a button of an alert does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AlertRole {
    /// It acts, and loses nothing.
    #[default]
    Action,
    /// It gives up and loses nothing: what closes the alert without a choice answers it.
    Cancel,
    /// It loses work: Enter never presses it.
    Destructive,
}

impl AlertRole {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Action => "action",
            Self::Cancel => "cancel",
            Self::Destructive => "destructive",
        }
    }

    /// The role its name in a command gives.
    pub(crate) fn of_name(name: &str) -> Option<Self> {
        [Self::Action, Self::Cancel, Self::Destructive]
            .into_iter()
            .find(|role| role.name() == name)
    }
}

/// A button of an alert.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct AlertButton {
    /// Its words, already in the language of the person.
    pub words: String,
    /// What it does.
    pub role: AlertRole,
    /// Whether Enter presses it. With none marked, Enter presses the button `Cancel` when another one
    /// loses work or when the alert is for a person only, else the first button.
    pub enter: bool,
}

/// An alert to show.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct AlertRequest {
    /// The window it is attached to; none for the window in use, else the first one open.
    pub parent: Option<WindowId>,
    /// How grave it is.
    pub level: AlertLevel,
    /// The question, or what happened, in a few words.
    pub title: String,
    /// The rest; may be empty.
    pub message: String,
    /// Its buttons, three at most; none for the one button of the system (OK, in its language).
    /// From two on, one is `Cancel`.
    pub buttons: Vec<AlertButton>,
    /// Whether a person alone may answer it: a choice made by a command is never taken.
    pub person_only: bool,
}

impl AlertRequest {
    /// The number of its buttons, that of the system comprised.
    fn count(&self) -> usize {
        self.buttons.len().max(1)
    }

    /// The button that loses nothing: `Cancel`, or the only one.
    pub fn safe_button(&self) -> u32 {
        self.place_of(|button| button.role == AlertRole::Cancel)
            .unwrap_or(0)
    }

    /// The button Enter presses.
    pub fn enter_button(&self) -> u32 {
        self.place_of(|button| button.enter).unwrap_or_else(|| {
            let loses = |button: &AlertButton| button.role == AlertRole::Destructive;
            if self.person_only || self.buttons.iter().any(loses) {
                self.safe_button()
            } else {
                0
            }
        })
    }

    fn place_of(&self, is: impl Fn(&AlertButton) -> bool) -> Option<u32> {
        self.buttons
            .iter()
            .position(is)
            .map(t3dd_base::saturated_u32)
    }

    /// Checks that it makes an alert.
    fn checked(&self) -> Result<(), EngineError> {
        let refused = |why: ErrorMessage| Err(EngineError::new(codes::ALERT_INVALID, why));
        let of = |role: AlertRole| self.buttons.iter().filter(move |one| one.role == role);
        if self.title.is_empty() {
            return refused(t3dd_base::message!("the alert has no title"));
        }
        if self.buttons.iter().any(|button| button.words.is_empty()) {
            return refused(t3dd_base::message!("a button of the alert has no words"));
        }
        if t3dd_base::saturated_u32(self.buttons.len()) > BUTTONS_MOST {
            return refused(t3dd_base::message!(
                "the alert has more than {most} buttons",
                most = BUTTONS_MOST
            ));
        }
        if of(AlertRole::Destructive).any(|button| button.enter) {
            return Err(EngineError::new(
                codes::ALERT_DESTRUCTIVE_DEFAULT,
                t3dd_base::message!("Enter would press the button that loses work";
                    hint = "mark another button with enter, or none"),
            ));
        }
        let cancels = of(AlertRole::Cancel).count();
        let needs = self.buttons.len() > 1 || of(AlertRole::Destructive).next().is_some();
        if cancels > 1 || (needs && cancels == 0) {
            return refused(t3dd_base::message!(
                "the alert needs one button that gives up and loses nothing";
                hint = "give one button the role cancel"
            ));
        }
        if self.buttons.iter().filter(|button| button.enter).count() > 1 {
            return refused(t3dd_base::message!("Enter presses one button alone";
                hint = "mark one button with enter, or none"));
        }
        Ok(())
    }
}

/// Fixed (format): the word of an answer the system gave, in an event; before it, 0 for a person and 1
/// for a command.
const SYSTEM_WORD: u64 = 2;

/// Who answered an alert.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AlertOrigin {
    /// A person, on a button of the alert.
    Person,
    /// The program or a command, which closed it.
    Command,
    /// Nobody: its window closed, or the module stopped.
    System,
}

impl AlertOrigin {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Command => "command",
            Self::System => "system",
        }
    }

    /// Its word in an event.
    pub const fn word(self) -> u64 {
        match self {
            Self::Person => 0,
            Self::Command => 1,
            Self::System => SYSTEM_WORD,
        }
    }
}

/// The answer to an alert.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AlertAnswer {
    /// The place of the button in the request, from zero.
    pub button: u32,
    /// Who gave it.
    pub origin: AlertOrigin,
}

/// Where an alert stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AlertState {
    /// It waits for its turn: another alert is on its window, or the main thread has not come yet.
    Asked,
    /// The system shows it.
    Open,
    /// The system does not show it: the interface shows its own, then answers by
    /// [`SystemUi::answer_absent_alert`].
    Absent,
    /// Answered, and closed.
    Answered(AlertAnswer),
}

impl AlertState {
    /// The answer, once it is given.
    pub fn answer(self) -> Option<AlertAnswer> {
        match self {
            Self::Answered(answer) => Some(answer),
            Self::Asked | Self::Open | Self::Absent => None,
        }
    }

    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Asked => "asked",
            Self::Open => "open",
            Self::Absent => "absent",
            Self::Answered(_) => "answered",
        }
    }
}

/// An alert kept.
#[derive(Clone, Debug)]
pub struct AlertView {
    /// The number of the request.
    pub request: u64,
    /// Where it stands.
    pub state: AlertState,
    /// The window it is attached to; none when no window was open and the system shows no alert.
    pub parent: Option<WindowId>,
    /// What was asked.
    pub alert: Arc<AlertRequest>,
}

/// What tells the other threads an answer: the request, then the answer.
pub(crate) type AlertTell = Box<dyn Fn(u64, AlertAnswer) + Send + Sync>;

/// The requests: the last number given, and those kept, the oldest first.
#[derive(Default)]
struct Requests {
    last: u64,
    kept: VecDeque<AlertView>,
}

impl Requests {
    fn of(&mut self, request: u64) -> Option<&mut AlertView> {
        self.kept.iter_mut().find(|kept| kept.request == request)
    }

    fn pending(&self) -> impl Iterator<Item = &AlertView> {
        self.kept
            .iter()
            .filter(|kept| kept.state.answer().is_none())
    }
}

/// What the threads share of the alerts.
pub(crate) struct AlertShared {
    requests: Mutex<Requests>,
    /// Told at each answer.
    answered: Condvar,
    /// Something changed since the main thread last looked.
    changed: AtomicBool,
    ended: AtomicBool,
    tell: AlertTell,
}

impl core::fmt::Debug for AlertShared {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AlertShared").finish_non_exhaustive()
    }
}

impl AlertShared {
    pub(crate) fn new(tell: AlertTell) -> Self {
        Self {
            requests: Mutex::default(),
            answered: Condvar::new(),
            changed: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            tell,
        }
    }

    /// Asks `alert` over `parent`, in `state`: the number of the request. At most `queue` alerts wait
    /// for an answer; the oldest answers past `answers_kept` are forgotten.
    fn ask(
        &self,
        parent: Option<WindowId>,
        alert: AlertRequest,
        state: AlertState,
        rooms: &OsDialogSettings,
    ) -> Result<u64, EngineError> {
        let mut requests = self.requests.locked();
        let pending = requests.pending().count();
        if t3dd_base::saturated_u32(pending) >= rooms.queue {
            return Err(busy());
        }
        let mut answers = requests.kept.len() - pending;
        while t3dd_base::saturated_u32(answers) >= rooms.answers_kept.max(1) {
            let oldest = requests
                .kept
                .iter()
                .position(|kept| kept.state.answer().is_some());
            if let Some(oldest) = oldest {
                requests.kept.remove(oldest);
            }
            answers -= 1;
        }
        requests.last += 1;
        let request = requests.last;
        requests.kept.push_back(AlertView {
            request,
            state,
            parent,
            alert: Arc::new(alert),
        });
        drop(requests);
        self.changed.store(true, Ordering::Release);
        // The module stopped meanwhile: nothing would answer it any more.
        if self.ended.load(Ordering::Acquire) {
            self.answer(request, None, AlertOrigin::System);
        }
        Ok(request)
    }

    /// Refuses one more alert when `queue` of them wait for an answer.
    fn has_room(&self, queue: u32) -> Result<(), EngineError> {
        let pending = self.requests.locked().pending().count();
        if t3dd_base::saturated_u32(pending) >= queue {
            return Err(busy());
        }
        Ok(())
    }

    /// Where `request` stands; none when it is not kept.
    pub(crate) fn view(&self, request: u64) -> Option<AlertView> {
        self.requests.locked().of(request).cloned()
    }

    /// Where `request` stands once it is answered, or after `timeout`; none when it is not kept.
    pub(crate) fn waited(&self, request: u64, timeout: Duration) -> Option<AlertState> {
        let requests = self.requests.locked();
        let (mut requests, _) =
            self.answered
                .wait_timeout_while_locked(requests, timeout, |requests| {
                    requests
                        .of(request)
                        .is_some_and(|kept| kept.state.answer().is_none())
                });
        requests.of(request).map(|kept| kept.state)
    }

    /// The alert `request` is answered by the button `button`, or by the one that loses nothing with
    /// none; written, then told. One answer alone is taken, the first.
    pub(crate) fn answer(&self, request: u64, button: Option<u32>, origin: AlertOrigin) -> bool {
        let answer = {
            let mut requests = self.requests.locked();
            let kept = requests
                .of(request)
                .filter(|kept| kept.state.answer().is_none());
            let Some(kept) = kept else {
                return false;
            };
            let button = button.unwrap_or_else(|| kept.alert.safe_button());
            let answer = AlertAnswer { button, origin };
            kept.state = AlertState::Answered(answer);
            answer
        };
        self.answered.notify_all();
        self.changed.store(true, Ordering::Release);
        (self.tell)(request, answer);
        true
    }

    /// The alerts that wait for an answer, the oldest first.
    pub(crate) fn pending(&self) -> Vec<AlertView> {
        self.requests.locked().pending().cloned().collect()
    }

    /// The module stops: every alert is answered by the button that loses nothing.
    pub(crate) fn end(&self) {
        self.ended.store(true, Ordering::Release);
        for view in self.pending() {
            self.answer(view.request, None, AlertOrigin::System);
        }
    }
}

/// What the main thread reads and writes.
#[cfg(any(target_os = "macos", test))]
impl AlertShared {
    /// Whether the module stopped.
    pub(crate) fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    /// Whether something changed since the last call. Allocates nothing.
    pub(crate) fn take_changed(&self) -> bool {
        self.changed.load(Ordering::Acquire) && self.changed.swap(false, Ordering::AcqRel)
    }

    /// Writes that `request` is `state` now, unless it was answered meanwhile: whether it was not.
    pub(crate) fn say(&self, request: u64, state: AlertState) -> bool {
        let mut requests = self.requests.locked();
        let kept = requests
            .of(request)
            .filter(|kept| kept.state.answer().is_none());
        kept.map(|kept| kept.state = state).is_some()
    }

    /// Whether `request` still waits for an answer.
    pub(crate) fn waits(&self, request: u64) -> bool {
        self.view(request)
            .is_some_and(|kept| kept.state.answer().is_none())
    }
}

/// The refusal of one alert too many.
fn busy() -> EngineError {
    EngineError::new(
        codes::BUSY,
        t3dd_base::message!("too many alerts wait for an answer";
            hint = "answer or close one, or raise system_ui.os_dialog.queue"),
    )
}

/// The refusal of a request that is not kept, or answered.
pub(crate) fn unknown_alert() -> EngineError {
    EngineError::new(
        codes::ALERT_UNKNOWN,
        t3dd_base::message!("no alert of this request is kept, or it is answered already";
            hint = "read the alerts that wait by system_ui.alert.list"),
    )
}

impl SystemUi {
    /// Asks an alert and returns at once: the number of the request. The system shows it over its
    /// window at a next turn of the main thread, one at a time for a window, the others after it.
    ///
    /// Read [`SystemUi::alert`] at each turn of the loop, which an answer wakes: the images and the
    /// simulation go on meanwhile. Where the system shows none ([`SystemUi::available`]), the alert is
    /// `Absent` at once: show your own, then answer by [`SystemUi::answer_absent_alert`].
    ///
    /// # Errors
    ///
    /// `system_ui.alert.invalid`; `system_ui.alert_destructive_default`; `system_ui.busy`;
    /// `system_ui.unavailable` once the module is off; the refusals of `WindowClient::window`.
    pub fn open_alert(&self, alert: AlertRequest) -> Result<u64, EngineError> {
        let parent = self.checked_alert(&alert)?;
        let state = if self.available {
            AlertState::Asked
        } else {
            AlertState::Absent
        };
        let request =
            self.alerts
                .ask(parent, alert, state, &self.shared.values.load().os_dialog)?;
        self.windows.wake_loop();
        Ok(request)
    }

    /// The checks of [`SystemUi::open_alert`], nothing asked: the window it would be attached to.
    pub(crate) fn checked_alert(
        &self,
        alert: &AlertRequest,
    ) -> Result<Option<WindowId>, EngineError> {
        self.running()?;
        alert.checked()?;
        let queue = self.shared.values.load().os_dialog.queue;
        self.alerts.has_room(queue)?;
        if let Some(parent) = alert.parent {
            self.known(parent)?;
            return Ok(Some(parent));
        }
        let mut windows = Vec::new();
        let _being_written = self.windows.windows(&mut windows);
        let open = || windows.iter().filter(|window| window.created);
        let parent = open()
            .find(|window| window.focused)
            .or_else(|| open().next())
            .map(|window| window.id);
        if parent.is_none() && self.available {
            return Err(EngineError::new(
                codes::ALERT_INVALID,
                t3dd_base::message!("no window is open to attach the alert to";
                    hint = "create one by window.create"),
            ));
        }
        Ok(parent)
    }

    /// Where the alert `request` stands; none when its answer is no longer kept
    /// (`system_ui.os_dialog.answers_kept`).
    pub fn alert(&self, request: u64) -> Option<AlertState> {
        self.alerts.view(request).map(|kept| kept.state)
    }

    /// The alerts that wait for an answer, the oldest first.
    pub fn alerts(&self) -> Vec<AlertView> {
        self.alerts.pending()
    }

    /// Closes the alert `request`: its answer is the button that loses nothing. Nothing when it is
    /// answered already.
    ///
    /// # Errors
    ///
    /// `system_ui.alert.unknown`.
    pub fn close_alert(&self, request: u64) -> Result<(), EngineError> {
        if self.alerts.view(request).is_none() {
            return Err(unknown_alert());
        }
        self.alerts.answer(request, None, AlertOrigin::Command);
        Ok(())
    }

    /// Answers an alert the system does not show, by the button `button` of the dialog the interface
    /// shows for it. `origin` is that of the event that pressed the button, as it came.
    ///
    /// # Errors
    ///
    /// `system_ui.alert.unknown`: it is answered, has no such button, or the system shows it;
    /// `system_ui.alert.person_only`: a person alone may choose a button of this alert.
    pub fn answer_absent_alert(
        &self,
        request: u64,
        button: u32,
        origin: AlertOrigin,
    ) -> Result<(), EngineError> {
        let view = self.alerts.view(request).ok_or_else(unknown_alert)?;
        let count = t3dd_base::saturated_u32(view.alert.count());
        if view.state != AlertState::Absent || button >= count {
            return Err(unknown_alert());
        }
        let chosen = button != view.alert.safe_button();
        if view.alert.person_only && chosen && origin != AlertOrigin::Person {
            return Err(EngineError::new(
                codes::ALERT_PERSON_ONLY,
                t3dd_base::message!("a person alone may choose this button";
                    hint = "ask the person, or close the alert by system_ui.alert.destroy"),
            ));
        }
        if self.alerts.answer(request, Some(button), origin) {
            Ok(())
        } else {
            Err(unknown_alert())
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn button(words: &str, role: AlertRole) -> AlertButton {
        AlertButton {
            words: words.to_owned(),
            role,
            enter: false,
        }
    }

    /// « Delete / Cancel », for a person only when asked.
    pub(crate) fn delete(person_only: bool) -> AlertRequest {
        AlertRequest {
            title: "Delete the level?".to_owned(),
            buttons: vec![
                button("Delete", AlertRole::Destructive),
                button("Cancel", AlertRole::Cancel),
            ],
            person_only,
            ..AlertRequest::default()
        }
    }

    /// The alerts of a test, and the answers they tell.
    pub(crate) type Heard = Arc<Mutex<Vec<(u64, AlertAnswer)>>>;

    pub(crate) fn shared() -> (Arc<AlertShared>, Heard) {
        let heard = Heard::default();
        let tell = Arc::clone(&heard);
        let alerts = AlertShared::new(Box::new(move |request, answer| {
            tell.locked().push((request, answer));
        }));
        (Arc::new(alerts), heard)
    }

    /// Asks `alert` over the window of the slot `window`; four wait at most, two answers kept.
    /// Four alerts may wait, two answers are kept.
    fn rooms() -> OsDialogSettings {
        OsDialogSettings {
            queue: 4,
            answers_kept: 2,
            ..OsDialogSettings::default()
        }
    }

    pub(crate) fn ask(alerts: &AlertShared, window: u32, alert: AlertRequest) -> u64 {
        let window = WindowId::from_raw(t3dd_base::test_support::handle_at(window));
        alerts
            .ask(Some(window), alert, AlertState::Asked, &rooms())
            .unwrap_or_else(|error| panic!("the alert: {error}"))
    }

    #[test]
    fn person_only_alert_default_never_loses_work() {
        for person_only in [false, true] {
            let alert = delete(person_only);
            assert!(alert.checked().is_ok());
            assert_eq!(alert.enter_button(), 1, "the one that loses nothing");
            let mut wrong = alert;
            wrong.buttons[0].enter = true;
            let refused = wrong.checked().map_err(|error| error.code);
            assert_eq!(refused, Err(codes::ALERT_DESTRUCTIVE_DEFAULT));
        }
        // Approving loses nothing by itself: for a person only, Enter still does not approve.
        let mut approve = AlertRequest {
            title: "Allow?".to_owned(),
            buttons: vec![
                button("Allow", AlertRole::Action),
                button("Refuse", AlertRole::Cancel),
            ],
            ..AlertRequest::default()
        };
        assert_eq!(approve.enter_button(), 0);
        approve.person_only = true;
        assert_eq!(approve.enter_button(), 1);
    }

    #[test]
    fn an_alert_without_a_way_out_is_refused() {
        let with = |buttons: Vec<AlertButton>| AlertRequest {
            title: "Title".to_owned(),
            buttons,
            ..AlertRequest::default()
        };
        let action = || button("Go", AlertRole::Action);
        let cancel = || button("Cancel", AlertRole::Cancel);
        for (what, right) in [
            ("the button of the system", vec![]),
            ("one button", vec![action()]),
            ("three", vec![action(), action(), cancel()]),
        ] {
            assert!(with(right).checked().is_ok(), "{what}");
        }
        let entered = AlertButton {
            enter: true,
            ..action()
        };
        for (what, wrong) in [
            ("no button gives up", vec![action(), action()]),
            ("two give up", vec![cancel(), cancel()]),
            (
                "alone, it loses work",
                vec![button("Delete", AlertRole::Destructive)],
            ),
            ("no words", vec![button("", AlertRole::Action)]),
            ("four", vec![action(), action(), action(), cancel()]),
            (
                "Enter on two",
                vec![entered.clone(), entered.clone(), cancel()],
            ),
        ] {
            let refused = with(wrong).checked().map_err(|error| error.code);
            assert_eq!(refused, Err(codes::ALERT_INVALID), "{what}");
        }
        let untitled = AlertRequest::default().checked();
        assert_eq!(
            untitled.map_err(|error| error.code),
            Err(codes::ALERT_INVALID)
        );
    }

    #[test]
    fn person_only_alert_closed_answers_the_safe_choice() {
        let (alerts, heard) = shared();
        let request = ask(&alerts, 0, delete(true));
        assert!(alerts.answer(request, None, AlertOrigin::Command));
        let safe = AlertAnswer {
            button: 1,
            origin: AlertOrigin::Command,
        };
        assert_eq!(
            alerts.view(request).map(|kept| kept.state),
            Some(AlertState::Answered(safe))
        );
        assert!(
            !alerts.answer(request, Some(0), AlertOrigin::Person),
            "one answer, the first"
        );
        // The module stops: nobody chose.
        let next = ask(&alerts, 0, delete(true));
        alerts.end();
        let ended = AlertAnswer {
            button: 1,
            origin: AlertOrigin::System,
        };
        assert_eq!(*heard.locked(), [(request, safe), (next, ended)]);
    }

    #[test]
    fn the_alerts_that_wait_are_bounded_and_never_forgotten() {
        let (alerts, _) = shared();
        let first = ask(&alerts, 0, delete(false));
        for _ in 0..3 {
            let request = ask(&alerts, 0, delete(false));
            assert!(alerts.answer(request, None, AlertOrigin::Command));
        }
        assert!(alerts.waits(first), "the answers go, not what waits");
        assert_eq!(alerts.view(2).map(|kept| kept.request), None, "two kept");
        assert!(alerts.view(3).is_some());
        for _ in 0..3 {
            ask(&alerts, 0, delete(false));
        }
        let refused = alerts.ask(None, delete(false), AlertState::Asked, &rooms());
        assert_eq!(refused.map_err(|error| error.code), Err(codes::BUSY));
        assert_eq!(alerts.pending().len(), 4);
    }

    #[test]
    fn a_wait_ends_with_the_answer_and_says_pending_at_its_end() {
        let (alerts, _) = shared();
        let request = ask(&alerts, 0, delete(false));
        assert_eq!(
            alerts.waited(request, Duration::ZERO),
            Some(AlertState::Asked)
        );
        assert_eq!(alerts.waited(request + 1, Duration::ZERO), None);
        std::thread::scope(|scope| {
            let waits =
                scope.spawn(|| alerts.waited(request, t3dd_base::test_support::TEST_WAIT_LIMIT));
            // The wait is under way: it does not find the answer given already.
            std::thread::sleep(t3dd_base::test_support::TEST_PAUSE);
            let answered = std::time::Instant::now();
            alerts.answer(request, Some(0), AlertOrigin::Person);
            let answer = waits.join().ok().flatten().and_then(AlertState::answer);
            assert_eq!(answer.map(|answer| answer.button), Some(0));
            // Woken by the answer, not by the end of its delay.
            assert!(answered.elapsed() < t3dd_base::test_support::TEST_WAIT_LIMIT / 2);
        });
    }
}
