//! The alerts of the system
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`):
//! a question or a word to a person, in a box the system draws over a window. Here are the request,
//! its checks and its answers; the main thread shows it (`shell::alert`).
//!
//! Two rules hold for each alert. The button Enter presses never loses work. No command chooses a
//! button: a command reads an alert or closes it, which answers the button that loses nothing.
//!
//! What waits, and for how long an answer is kept: `asked`.

use std::sync::Arc;

use t3dd_base::{EngineError, ErrorMessage};
use t3dd_platform::WindowId;

use crate::asked::{AnswerOrigin, Asked, AskedShared, Kept, says_nothing};
use crate::codes;
use crate::settings::LinuxAlert;
use crate::state::SystemUi;

/// Fixed (structure): the most buttons of an alert: three choices and the one that gives up; past them,
/// a person no longer reads them.
pub(crate) const BUTTONS_MOST: u32 = 4;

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
    /// The window it is attached to; none for the window in use, else that of the last alert
    /// that waits, else of the last box of files, else the first one a person sees.
    pub parent: Option<WindowId>,
    /// How grave it is.
    pub level: AlertLevel,
    /// The question, or what happened, in a few words.
    pub title: String,
    /// The rest; may be empty.
    pub message: String,
    /// Its buttons, four at most; none for the one button of the system (OK, in its language).
    /// From two on, one is `Cancel`. Windows shows three at most: past them, the alert is absent there.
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
    pub(crate) fn checked(&self) -> Result<(), EngineError> {
        let refused = |why: ErrorMessage| Err(EngineError::new(codes::ALERT_INVALID, why));
        let of = |role: AlertRole| self.buttons.iter().filter(move |one| one.role == role);
        if says_nothing(&self.title) {
            return refused(t3dd_base::message!("the alert has no title"));
        }
        if self
            .buttons
            .iter()
            .any(|button| says_nothing(&button.words))
        {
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

/// Who answered an alert.
pub type AlertOrigin = AnswerOrigin;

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

impl Asked for AlertRequest {
    type Choice = u32;
    type Answer = AlertAnswer;
    type State = AlertState;

    fn answer(&self, button: Option<u32>, origin: AlertOrigin) -> AlertAnswer {
        AlertAnswer {
            button: button.unwrap_or_else(|| self.safe_button()),
            origin,
        }
    }

    fn answered(answer: AlertAnswer) -> AlertState {
        AlertState::Answered(answer)
    }

    fn waits(state: &AlertState) -> bool {
        state.answer().is_none()
    }

    fn holds(state: &AlertState) -> bool {
        matches!(state, AlertState::Asked | AlertState::Open)
    }
}

/// What the threads share of the alerts.
pub(crate) type AlertShared = AskedShared<AlertRequest>;

/// Whether an alert of Linux, for a person alone or not, is given to the program the person chose: never
/// one for a person alone, which a program that takes that name would answer for them.
pub(crate) fn given_to_program(chosen: LinuxAlert, person_only: bool) -> bool {
    chosen == LinuxAlert::Zenity && !person_only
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
    /// The surfaces raised over the windows and the menu of the right click close as it is asked.
    ///
    /// Read [`SystemUi::alert`] at each turn of the loop, which an answer wakes: the images and the
    /// simulation go on meanwhile. Where the system shows none ([`SystemUi::alert_available`]), the alert is
    /// `Absent` at once: show your own, then answer by [`SystemUi::answer_absent_alert`].
    ///
    /// # Errors
    ///
    /// `system_ui.alert.invalid`; `system_ui.alert_destructive_default`; `system_ui.busy`;
    /// `system_ui.unavailable` once the module is off; the refusals of `WindowClient::window`.
    pub fn open_alert(&self, alert: AlertRequest) -> Result<u64, EngineError> {
        let parent = self.checked_alert(&alert)?;
        let shows = self.alert_available(alert.person_only);
        let state = if shows {
            AlertState::Asked
        } else {
            AlertState::Absent
        };
        let request =
            self.alerts
                .ask(parent, alert, state, &self.shared.values.load().os_dialog)?;
        if shows {
            self.box_opened(crate::popup::SystemBoxKind::Alert);
        }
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
        let parent = self.parent_of(alert.parent)?;
        if parent.is_none() && self.alert_available(alert.person_only) {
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
        let view = |kept: Kept<AlertRequest>| AlertView {
            request: kept.request,
            state: kept.state,
            parent: kept.parent,
            alert: kept.asked,
        };
        self.alerts.pending().into_iter().map(view).collect()
    }

    /// Closes the alert `request`: its answer is the button that loses nothing. Nothing when it is
    /// answered already.
    ///
    /// # Errors
    ///
    /// `system_ui.alert.unknown`.
    pub fn close_alert(&self, request: u64) -> Result<(), EngineError> {
        if self.alerts.close(request) {
            Ok(())
        } else {
            Err(unknown_alert())
        }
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
        let count = t3dd_base::saturated_u32(view.asked.count());
        if view.state != AlertState::Absent || button >= count {
            return Err(unknown_alert());
        }
        let chosen = button != view.asked.safe_button();
        if view.asked.person_only && chosen && origin != AlertOrigin::Person {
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
    use core::time::Duration;
    use std::sync::Mutex;

    use t3dd_base::sync::MutexThroughPoison;

    use super::*;
    use crate::asked::{Awaited as _, WaitJob, WaitStep};
    use crate::settings::{OsDialogSettings, Values};
    use crate::state::Shared;

    #[test]
    fn person_only_alert_never_uses_zenity() {
        for chosen in [LinuxAlert::Absent, LinuxAlert::Zenity] {
            assert!(!given_to_program(chosen, true), "{chosen:?}");
        }
        assert!(given_to_program(LinuxAlert::Zenity, false));
        assert!(
            !given_to_program(LinuxAlert::default(), false),
            "off by default"
        );
    }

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

    /// Four boxes may wait, two answers are kept.
    pub(crate) fn rooms() -> OsDialogSettings {
        OsDialogSettings {
            queue: 4,
            answers_kept: 2,
            ..OsDialogSettings::default()
        }
    }

    /// Asks `alert` over the window of the slot `window`; four wait at most, two answers kept.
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
            ("four", vec![action(), action(), action(), cancel()]),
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
            (
                "five",
                vec![action(), action(), action(), action(), cancel()],
            ),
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

    /// An alert answered late is a new answer, however old its request: the older answers go first.
    #[test]
    fn the_answers_forgotten_are_the_oldest_given_not_the_oldest_asked() {
        let (alerts, _) = shared();
        let first = ask(&alerts, 0, delete(false));
        let others = [(); 2].map(|()| ask(&alerts, 0, delete(false)));
        for request in others.into_iter().chain([first]) {
            assert!(alerts.answer(request, None, AlertOrigin::Command));
        }
        ask(&alerts, 0, delete(false));
        assert!(alerts.view(first).is_some(), "the last answer given");
        assert!(alerts.view(others[0]).is_none(), "the first answer given");
    }

    /// A wait gives its thread back between two steps, so that a job cancelled ends: the engine that
    /// stops never waits for a person.
    #[test]
    fn a_wait_is_cut_in_steps() {
        let (alerts, _) = shared();
        let request = ask(&alerts, 0, delete(false));
        let mut values = Values::default();
        values.os_dialog.look_every_ms = 1;
        let mut job = WaitJob::new(&alerts, &Shared::new(1, values));
        assert!(matches!(job.waited(request, u32::MAX), WaitStep::Again));
        alerts.answer(request, Some(0), AlertOrigin::Person);
        let over = job.waited(request, u32::MAX);
        assert!(matches!(over, WaitStep::Over(kept) if kept.state.answer().is_some()));
        assert!(matches!(job.waited(9, 0), WaitStep::Unknown));
    }

    #[test]
    fn a_wait_ends_with_the_answer_and_says_pending_at_its_end() {
        let (alerts, _) = shared();
        let request = ask(&alerts, 0, delete(false));
        assert_eq!(
            alerts
                .waited(request, Duration::ZERO)
                .map(|kept| kept.state),
            Some(AlertState::Asked)
        );
        assert!(alerts.waited(request + 1, Duration::ZERO).is_none());
        std::thread::scope(|scope| {
            let waits =
                scope.spawn(|| alerts.waited(request, t3dd_base::test_support::TEST_WAIT_LIMIT));
            // The wait is under way: it does not find the answer given already.
            std::thread::sleep(t3dd_base::test_support::TEST_PAUSE);
            let answered = std::time::Instant::now();
            alerts.answer(request, Some(0), AlertOrigin::Person);
            let kept = waits.join().ok().flatten();
            let answer = kept.and_then(|kept| kept.state.answer());
            assert_eq!(answer.map(|answer| answer.button), Some(0));
            // Woken by the answer, not by the end of its delay.
            assert!(answered.elapsed() < t3dd_base::test_support::TEST_WAIT_LIMIT / 2);
        });
    }
}
