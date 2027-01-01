//! The notifications of the system
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`):
//! a word to a person who is in another program.
//!
//! One is shown by the system or refused, and the refusal is said with its reason: the engine never
//! draws one. The reasons are read in the order a person can act on them, and nothing of the system is
//! called once one holds. The main thread hands the others to the system (`shell::notification`).

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use t3dd_base::{EngineError, ErrorCode};

use crate::alert::AlertLevel;
use crate::asked::{AnswerOrigin, Asked, AskedShared, Kept, Tell, says_nothing};
use crate::codes;
use crate::settings::{OsDialogSettings, Values};
use crate::state::SystemUi;

/// A notification to show.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct NotificationRequest {
    /// How grave it is. The system shows the three levels alike.
    pub level: AlertLevel,
    /// What happened, in a few words.
    pub title: String,
    /// The rest; may be empty.
    pub body: String,
    /// The notification this one takes the place of, which goes away once the system took this one.
    pub replaces: Option<u64>,
    /// The words of its button; none without one. A press on the body is told too.
    pub action: Option<String>,
}

/// Fixed (format): the word of a program without a bundle, in an event; before it, 0 for the setting off
/// and 1 for a system not served.
const NO_BUNDLE_WORD: u64 = 2;
/// Fixed (format): the word of a person who refuses the notifications of this program.
const DENIED_WORD: u64 = 3;
/// Fixed (format): the word of a notification the system did not take.
const FAILED_WORD: u64 = 4;
/// Fixed (format): the word of a desktop without a service of notifications.
const NO_SERVICE_WORD: u64 = 5;
/// Fixed (format): the word of a desktop that does not answer.
const SILENT_WORD: u64 = 6;

/// Why the system shows no notification.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotificationRefusal {
    /// `system_ui.notification.enabled` is off.
    Disabled,
    /// This system is not served yet.
    Unavailable,
    /// The program does not run from a bundle, which the system asks for.
    NoBundle,
    /// The person refuses the notifications of this program, or the system did for them.
    Denied,
    /// The system did not take this one.
    Failed,
    /// Nothing on the desktop of Linux shows notifications.
    NoService,
    /// The desktop of Linux did not answer in time.
    Silent,
}

impl NotificationRefusal {
    /// Its code.
    pub const fn code(self) -> ErrorCode {
        match self {
            Self::Disabled => codes::NOTIFICATION_DISABLED,
            Self::Unavailable => codes::UNAVAILABLE,
            Self::NoBundle => codes::NOTIFICATION_NO_BUNDLE,
            Self::Denied => codes::NOTIFICATION_DENIED,
            Self::Failed => codes::NOTIFICATION_FAILED,
            Self::NoService => codes::NOTIFICATION_NO_SERVICE,
            Self::Silent => codes::NOTIFICATION_SILENT,
        }
    }

    /// Its word in an event.
    pub const fn word(self) -> u64 {
        match self {
            Self::Disabled => 0,
            Self::Unavailable => 1,
            Self::NoBundle => NO_BUNDLE_WORD,
            Self::Denied => DENIED_WORD,
            Self::Failed => FAILED_WORD,
            Self::NoService => NO_SERVICE_WORD,
            Self::Silent => SILENT_WORD,
        }
    }

    /// What to do about it.
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Disabled => "turn system_ui.notification.enabled on",
            Self::Unavailable => "say the words in the interface: this system is not served yet",
            Self::NoBundle => {
                "make the local bundle by `cargo xtask call dev.notification_bundle.create`, then \
                 open the program from the bundle it names"
            }
            Self::Denied => {
                "allow the program in the settings of the system, page Notifications; when \
                 system_ui.notification.status says not_asked, macOS never asked the person: open the \
                 bundle by `open`, not the program in it; under Linux, ask a notification again once it is \
                 allowed: the status follows"
            }
            Self::Failed => {
                "ask it again; say the words in the interface meanwhile; under Windows and Linux, \
                 give system_ui.app_id letters, digits, dots, dashes and low lines alone"
            }
            Self::NoService => {
                "start the notifications of the desktop, or install a program that shows them, such as \
                 dunst or mako, then ask it again; say the words in the interface meanwhile"
            }
            Self::Silent => {
                "ask it again; if the desktop is slow to start, raise \
                 system_ui.os_dialog.portal_answer_ms; say the words in the interface meanwhile"
            }
        }
    }
}

/// What became of a notification asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotificationAnswer {
    /// Handed to the system: the number of the request. The person may still refuse it:
    /// [`SystemUi::notification`] says so, and an event.
    Asked(u64),
    /// Not shown, nor drawn by anything else: say its words in the line of state and in the journal.
    Refused(NotificationRefusal),
}

/// How a notification ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotificationEnd {
    /// A person pressed it: its button, or its body.
    Activated {
        /// Whether it was its button.
        by_action: bool,
    },
    /// Closed: by a person, by a command, or by the system as the module stops.
    Dismissed,
    /// Never shown.
    Refused(NotificationRefusal),
}

/// Where a notification stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotificationState {
    /// The person is asked to allow it, or what they said is read.
    Asked,
    /// Allowed, not handed to the system yet.
    Allowed,
    /// The system took it.
    Shown,
    /// Ended, and by whom.
    Ended(NotificationEnd, AnswerOrigin),
}

impl NotificationState {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Asked | Self::Allowed => "asked",
            Self::Shown => "shown",
            Self::Ended(NotificationEnd::Activated { .. }, _) => "activated",
            Self::Ended(NotificationEnd::Dismissed, _) => "dismissed",
            Self::Ended(NotificationEnd::Refused(_), _) => "refused",
        }
    }
}

/// What a person said of the notifications of this program, as last read from the system.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum NotificationAuthorization {
    /// Not read yet.
    #[default]
    Unknown,
    /// The person was never asked.
    NotAsked,
    /// Allowed.
    Granted,
    /// Refused.
    Denied,
    /// The system asks the person now, and they have not answered: never read from the system, which
    /// says a refusal meanwhile.
    Asking,
}

impl NotificationAuthorization {
    /// Fixed (structure): every value the system says, in the order of its word.
    const EVERY: [Self; 4] = [Self::Unknown, Self::NotAsked, Self::Granted, Self::Denied];

    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::NotAsked => "not_asked",
            Self::Granted => "granted",
            Self::Denied => "denied",
            Self::Asking => "asking",
        }
    }
}

impl Asked for NotificationRequest {
    type Choice = NotificationEnd;
    type Answer = (NotificationEnd, AnswerOrigin);
    type State = NotificationState;

    fn answer(&self, choice: Option<NotificationEnd>, origin: AnswerOrigin) -> Self::Answer {
        (choice.unwrap_or(NotificationEnd::Dismissed), origin)
    }

    fn answered((end, origin): Self::Answer) -> NotificationState {
        NotificationState::Ended(end, origin)
    }

    fn waits(state: &NotificationState) -> bool {
        !matches!(state, NotificationState::Ended(..))
    }
}

/// What tells the other threads a notification refused before it was kept.
pub(crate) type RefusalTell = Box<dyn Fn(NotificationRefusal) + Send + Sync>;

/// What the threads share of the notifications.
pub(crate) struct NotificationShared {
    /// The identity the system knows the program by: that of the bundle it runs from, under macOS; the
    /// one registered at the first notification, under Windows; the one told with each, under Linux.
    pub(crate) identity: Option<String>,
    /// The notifications kept.
    pub(crate) asked: Arc<AskedShared<NotificationRequest>>,
    /// What the person said, as last read.
    authorization: AtomicU8,
    /// The questions to the person without an answer yet, those of a notification closed since included:
    /// the system still shows them.
    questions: AtomicU32,
    /// A yes of the person was read: macOS asks them once, so a refusal read later is theirs, even when
    /// it never answers the question itself. Off again when macOS says it never asked.
    allowed_once: AtomicBool,
    /// What the person said is to be read again.
    read: AtomicBool,
    /// What the system keeps of the program is to be taken off.
    clear: AtomicBool,
    /// Why the desktop would show none, as it was last seen; none when it would.
    lack: ArcSwapOption<NotificationRefusal>,
    /// What the last notification was asked of, where the system has several ways.
    way: ArcSwapOption<&'static str>,
    refused: RefusalTell,
    /// Asks another turn of the main thread.
    wake: Box<dyn Fn() + Send + Sync>,
}

impl core::fmt::Debug for NotificationShared {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("NotificationShared")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

impl NotificationShared {
    pub(crate) fn new(
        identity: Option<String>,
        ended: Tell<NotificationRequest>,
        refused: RefusalTell,
        wake: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            identity,
            asked: Arc::new(AskedShared::new(ended)),
            authorization: AtomicU8::new(0),
            questions: AtomicU32::new(0),
            allowed_once: AtomicBool::new(false),
            read: AtomicBool::new(false),
            clear: AtomicBool::new(false),
            lack: ArcSwapOption::empty(),
            way: ArcSwapOption::empty(),
            refused,
            wake,
        }
    }

    /// What the person said, as last read; while a first question to them is open, only a yes is
    /// believed, for macOS says a refusal they never gave.
    pub(crate) fn authorization(&self) -> NotificationAuthorization {
        // Before the word: a yes and an answer write the word first.
        let open = self.questions.load(Ordering::Acquire) > 0
            && !self.allowed_once.load(Ordering::Acquire);
        let word = usize::from(self.authorization.load(Ordering::Acquire));
        if open {
            NotificationAuthorization::Asking
        } else {
            NotificationAuthorization::EVERY
                .get(word)
                .copied()
                .unwrap_or_default()
        }
    }

    /// Opens the question to the person for `request`; what is given back receives their answer, once,
    /// and closes it.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn question(self: &Arc<Self>, request: u64) -> Box<dyn Fn(bool) + Send + Sync> {
        self.questions.fetch_add(1, Ordering::AcqRel);
        let shared = Arc::clone(self);
        Box::new(move |allowed| {
            if allowed {
                shared.say_authorization(NotificationAuthorization::Granted);
            }
            shared.say_allowed(request, allowed);
            shared.questions.fetch_sub(1, Ordering::AcqRel);
        })
    }

    /// The name in a command of what the last notification was asked of; none before the first one, and
    /// where the system has one way alone.
    pub(crate) fn way(&self) -> Option<&'static str> {
        self.way.load().as_deref().copied()
    }

    /// Asks the main thread to take off what the system keeps of the program.
    pub(crate) fn ask_clear(&self) {
        self.clear.store(true, Ordering::Release);
        (self.wake)();
    }

    /// Asks the main thread to read what the person said.
    pub(crate) fn ask_read(&self) {
        self.read.store(true, Ordering::Release);
        (self.wake)();
    }

    /// Keeps `notification`, in the room of the one it replaces; else the oldest that waits goes when
    /// `kept` of them do, for a person may never answer one, and the system does not say it. One more is
    /// never refused.
    ///
    /// The one it replaces stays until the system takes this one ([`Self::say_shown`]); one not shown yet
    /// goes at once, and what it was to replace is replaced by this one.
    fn ask(
        &self,
        mut notification: NotificationRequest,
        values: &Values,
    ) -> Result<u64, EngineError> {
        let kept = values.notification.kept.max(1);
        let rooms = OsDialogSettings {
            queue: u32::MAX,
            ..values.os_dialog.clone()
        };
        let replaced = notification.replaces.and_then(|of| self.asked.view(of));
        if let Some(replaced) = replaced.filter(|of| of.state != NotificationState::Shown) {
            self.asked.close(replaced.request);
            notification.replaces = replaced.asked.replaces;
        }
        let pending = self.asked.pending();
        let replaced = |request| {
            notification.replaces == Some(request)
                || pending
                    .iter()
                    .any(|one| one.asked.replaces == Some(request))
        };
        let standing = pending.iter().filter(|one| !replaced(one.request));
        let count = t3dd_base::saturated_u32(standing.clone().count());
        let over = count.saturating_add(1).saturating_sub(kept);
        for (_, oldest) in (0..over).zip(standing) {
            self.asked
                .answer(oldest.request, None, AnswerOrigin::System);
            // It was to take the place of another, whose words are old: both go, unless one more is to
            // take that place.
            if let Some(old) = oldest.asked.replaces
                && notification.replaces != Some(old)
                && !pending
                    .iter()
                    .any(|one| one.request != oldest.request && one.asked.replaces == Some(old))
            {
                self.asked.answer(old, None, AnswerOrigin::System);
            }
        }
        let request = self
            .asked
            .ask(None, notification, NotificationState::Asked, &rooms)?;
        (self.wake)();
        Ok(request)
    }
}

/// What the main thread, and the threads the system answers on, read and write.
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
impl NotificationShared {
    /// Whether what the person said is to be read, once.
    pub(crate) fn take_read(&self) -> bool {
        self.read.load(Ordering::Acquire) && self.read.swap(false, Ordering::AcqRel)
    }

    /// Whether what the system keeps of the program is to be taken off, once.
    pub(crate) fn take_clear(&self) -> bool {
        self.clear.load(Ordering::Acquire) && self.clear.swap(false, Ordering::AcqRel)
    }

    /// Writes what the person said.
    pub(crate) fn say_authorization(&self, said: NotificationAuthorization) {
        self.authorization.store(said as u8, Ordering::Release);
        match said {
            NotificationAuthorization::Granted => self.allowed_once.store(true, Ordering::Release),
            // Reset in the settings of the system: it asks them once more.
            NotificationAuthorization::NotAsked => {
                self.allowed_once.store(false, Ordering::Release);
            }
            _ => {}
        }
    }

    /// The system took `request`: the one it replaces goes away.
    pub(crate) fn say_shown(&self, request: u64) {
        if self.asked.say(request, NotificationState::Shown)
            && let Some(replaced) = self
                .asked
                .view(request)
                .and_then(|kept| kept.asked.replaces)
        {
            self.asked.close(replaced);
        }
    }

    /// The person allows `request`, or not: the main thread hands it to the system, or it is refused.
    pub(crate) fn say_allowed(&self, request: u64, allowed: bool) {
        if allowed {
            if self.asked.say(request, NotificationState::Allowed) {
                self.asked.note_changed();
                (self.wake)();
            }
        } else {
            self.refuse(request, NotificationRefusal::Denied);
            // The system says a refusal of the person and its own alike: only the reading tells them apart.
            self.ask_read();
        }
    }

    /// The system does not show `request`.
    pub(crate) fn refuse(&self, request: u64, why: NotificationRefusal) {
        let end = NotificationEnd::Refused(why);
        self.asked.answer(request, Some(end), AnswerOrigin::System);
    }
}

/// What the thread of the notifications writes, where the desktop may show none, or by several ways.
#[cfg(target_os = "linux")]
impl NotificationShared {
    /// Writes why the desktop would show no notification; none when it would.
    pub(crate) fn say_lack(&self, why: Option<NotificationRefusal>) {
        self.lack.store(why.map(Arc::new));
    }

    /// Writes that `request` is asked of `way` now.
    pub(crate) fn say_way(&self, request: u64, way: &'static str) {
        self.way.store(Some(Arc::new(way)));
        self.asked.say_way(request, way);
    }
}

/// The refusal of a program without an identity.
pub(crate) const NO_IDENTITY: NotificationRefusal = if cfg!(any(target_os = "linux", windows)) {
    NotificationRefusal::Failed
} else {
    NotificationRefusal::NoBundle
};

/// Why none is shown: the choice of the person, the system, then the identity; none when nothing holds.
fn refusal(enabled: bool, served: bool, identity: Option<&str>) -> Option<NotificationRefusal> {
    if !enabled {
        Some(NotificationRefusal::Disabled)
    } else if !served {
        Some(NotificationRefusal::Unavailable)
    } else if identity.is_none() {
        Some(NO_IDENTITY)
    } else {
        None
    }
}

/// The refusal of a request that is not kept.
pub(crate) fn unknown_notification() -> EngineError {
    EngineError::new(
        codes::NOTIFICATION_UNKNOWN,
        t3dd_base::message!("no notification of this request is kept";
            hint = "read the notifications that wait by system_ui.notification.list"),
    )
}

impl SystemUi {
    /// Asks the system to show a notification, and returns at once. The first one of a program makes the
    /// system ask the person whether they allow it; its answer comes at a later turn.
    ///
    /// # Errors
    ///
    /// `system_ui.notification.invalid`; `system_ui.notification.unknown`, for the one it replaces;
    /// `system_ui.unavailable` once the module is off.
    pub fn notify(
        &self,
        notification: NotificationRequest,
    ) -> Result<NotificationAnswer, EngineError> {
        self.checked_notification(&notification)?;
        if let Some(refusal) = self.notification_refusal() {
            (self.notifications.refused)(refusal);
            return Ok(NotificationAnswer::Refused(refusal));
        }
        let values = self.shared.values.load();
        self.notifications
            .ask(notification, &values)
            .map(NotificationAnswer::Asked)
    }

    /// The checks of [`SystemUi::notify`], nothing asked.
    pub(crate) fn checked_notification(
        &self,
        notification: &NotificationRequest,
    ) -> Result<(), EngineError> {
        self.running()?;
        let invalid = |message| Err(EngineError::new(codes::NOTIFICATION_INVALID, message));
        if says_nothing(&notification.title) {
            return invalid(t3dd_base::message!("the notification has no title";
                    hint = "say in title what happened, in a few words"));
        }
        if notification.action.as_deref().is_some_and(says_nothing) {
            return invalid(
                t3dd_base::message!("the button of the notification has no words";
                    hint = "say in action what the button does, or leave it out"),
            );
        }
        // A refused notification has no number: what it would replace is then never looked for.
        if self.notification_refusal().is_none()
            && let Some(replaced) = notification.replaces
        {
            self.notification(replaced)
                .ok_or_else(unknown_notification)?;
        }
        Ok(())
    }

    /// Why the system is asked to show no notification now; none when it is asked. What the person said
    /// is not read here: [`SystemUi::notification_authorization`].
    pub fn notification_refusal(&self) -> Option<NotificationRefusal> {
        refusal(
            self.shared.values.load().notification.enabled,
            self.notifications_available(),
            self.notifications.identity.as_deref(),
        )
    }

    /// What the person said of the notifications of this program, as last read, or that they are being
    /// asked; asks the main thread to read it again when the system may be called. Shows nothing.
    pub fn notification_authorization(&self) -> NotificationAuthorization {
        if self.notification_refusal().is_none() {
            self.notifications.ask_read();
        }
        self.notifications.authorization()
    }

    /// Why the next notification would be refused, as far as it is known: [`Self::notification_refusal`],
    /// then what the person said, or what the desktop lacks, as last read; it is read again, for either
    /// may have changed since.
    pub(crate) fn notification_blocked(&self) -> Option<NotificationRefusal> {
        let denied = NotificationAuthorization::Denied;
        self.notification_refusal().or_else(|| {
            (self.notification_authorization() == denied)
                .then_some(NotificationRefusal::Denied)
                .or_else(|| self.notifications.lack.load().as_deref().copied())
        })
    }

    /// Where the notification `request` stands; none when it is no longer kept.
    pub fn notification(&self, request: u64) -> Option<NotificationState> {
        self.notifications
            .asked
            .view(request)
            .map(|kept| kept.state)
    }

    /// The notifications that wait for a person, the oldest first. One the person cleared without a word
    /// of the system stays here until it is closed, or pushed out by `system_ui.notification.kept`.
    pub(crate) fn notifications_waiting(&self) -> Vec<Kept<NotificationRequest>> {
        self.notifications.asked.pending()
    }

    /// Takes the notification `request` away from the screen. Nothing when it ended already.
    ///
    /// # Errors
    ///
    /// `system_ui.notification.unknown`.
    pub fn close_notification(&self, request: u64) -> Result<(), EngineError> {
        if !self.notifications.asked.close(request) {
            return Err(unknown_notification());
        }
        (self.notifications.wake)();
        Ok(())
    }

    /// Whether the system keeps something of a program that notified: Windows registers it.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`.
    pub(crate) fn notifications_register(&self) -> Result<(), EngineError> {
        self.serving_where(cfg!(windows), "the registration of a program that notifies")
    }

    /// The name the system registers with the program; none where it registers nothing.
    pub(crate) fn registered_name(&self) -> Option<String> {
        #[cfg(windows)]
        let name = Some(crate::module::program_name(
            &self.shared.values.load().system,
        ));
        #[cfg(not(windows))]
        let name = None;
        name
    }

    /// Takes the notifications away, those that wait and those the centre keeps, then what the system
    /// registered of the program: the next notification registers it again.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`: this system registers nothing.
    pub fn clear_notifications(&self) -> Result<(), EngineError> {
        self.notifications_register()?;
        for kept in self.notifications_waiting() {
            // One that ended meanwhile is away already.
            let _closed = self.notifications.asked.close(kept.request);
        }
        self.notifications.ask_clear();
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Mutex;

    use t3dd_base::sync::MutexThroughPoison;

    use super::*;

    /// How the notifications of a test ended.
    pub(crate) type Ends = Arc<Mutex<Vec<(u64, NotificationEnd, AnswerOrigin)>>>;

    pub(crate) fn shared() -> (Arc<NotificationShared>, Ends) {
        let ends = Ends::default();
        let tell = Arc::clone(&ends);
        let shared = NotificationShared::new(
            Some("a.b".to_owned()),
            Box::new(move |request, (end, origin)| tell.locked().push((request, end, origin))),
            Box::new(|_| {}),
            Box::new(|| {}),
        );
        (Arc::new(shared), ends)
    }

    /// Asks a notification that replaces `replaces`; `kept` wait at most.
    pub(crate) fn ask(shared: &NotificationShared, replaces: Option<u64>, kept: u32) -> u64 {
        let mut values = Values::default();
        values.notification.kept = kept;
        let notification = NotificationRequest {
            title: "The import is done".to_owned(),
            replaces,
            ..NotificationRequest::default()
        };
        shared
            .ask(notification, &values)
            .unwrap_or_else(|error| panic!("the notification: {error}"))
    }

    /// The reason a person can act on comes first; without a bundle nothing past it is reached.
    #[test]
    fn notification_without_bundle_never_calls_the_center() {
        use NotificationRefusal::{Disabled, Unavailable};
        for (enabled, served, bundle, wanted) in [
            (false, true, None, Some(Disabled)),
            (false, false, Some("a.b"), Some(Disabled)),
            (true, true, None, Some(NO_IDENTITY)),
            (true, true, Some("a.b"), None),
            (true, false, None, Some(Unavailable)),
        ] {
            assert_eq!(refusal(enabled, served, bundle), wanted);
        }
    }

    /// A person may never answer: the oldest goes, one more is never refused.
    #[test]
    fn the_oldest_notification_goes_when_too_many_wait() {
        let (shared, ends) = shared();
        let first = ask(&shared, None, 2);
        let second = ask(&shared, None, 2);
        let third = ask(&shared, None, 2);
        let waiting: Vec<u64> = shared.asked.pending().iter().map(|k| k.request).collect();
        assert_eq!(waiting, [second, third]);
        let gone = (first, NotificationEnd::Dismissed, AnswerOrigin::System);
        assert_eq!(*ends.locked(), [gone]);
    }

    /// The one replaced gives its room: another that waits is not lost for it.
    #[test]
    fn a_notification_replaced_pushes_no_other_out() {
        let (shared, ends) = shared();
        let first = ask(&shared, None, 2);
        let second = ask(&shared, None, 2);
        assert!(shared.asked.say(second, NotificationState::Shown));
        let third = ask(&shared, Some(second), 2);
        let waiting = || -> Vec<u64> { shared.asked.pending().iter().map(|k| k.request).collect() };
        assert_eq!(waiting(), [first, second, third]);
        shared.say_shown(third);
        assert_eq!(waiting(), [first, third]);
        let gone = (second, NotificationEnd::Dismissed, AnswerOrigin::Command);
        assert_eq!(*ends.locked(), [gone]);
    }

    /// One pushed out before it came takes along the one it was to replace, whose words are old.
    #[test]
    fn a_notification_pushed_out_takes_along_the_one_it_replaces() {
        let (shared, _) = shared();
        let first = ask(&shared, None, 1);
        shared.say_shown(first);
        let _ = ask(&shared, Some(first), 1);
        let third = ask(&shared, None, 1);
        let waiting: Vec<u64> = shared.asked.pending().iter().map(|k| k.request).collect();
        assert_eq!(waiting, [third]);
    }

    /// Two are to take the same place: the one on the screen waits for the last.
    #[test]
    fn a_notification_pushed_out_leaves_the_place_another_takes() {
        let (shared, _) = shared();
        let first = ask(&shared, None, 1);
        shared.say_shown(first);
        let _ = ask(&shared, Some(first), 1);
        let third = ask(&shared, Some(first), 1);
        let waiting: Vec<u64> = shared.asked.pending().iter().map(|k| k.request).collect();
        assert_eq!(waiting, [first, third]);
    }

    /// The one on the screen goes only for one that comes: replaced by one never shown, then by another,
    /// it stays until the system takes the last; the system takes none, it stays.
    #[test]
    fn a_notification_replaced_stays_until_the_other_comes() {
        let (shared, _) = shared();
        let first = ask(&shared, None, 4);
        shared.say_shown(first);
        let second = ask(&shared, Some(first), 4);
        let third = ask(&shared, Some(second), 4);
        assert!(shared.asked.waits(first) && !shared.asked.waits(second));
        shared.refuse(third, NotificationRefusal::Failed);
        assert!(shared.asked.waits(first), "nothing took its place");
        let fourth = ask(&shared, Some(first), 4);
        let fifth = ask(&shared, Some(fourth), 4);
        shared.say_shown(fifth);
        assert!(!shared.asked.waits(first) && shared.asked.waits(fifth));
    }

    /// macOS says a refusal while its question is open: what is said is that the answer is awaited, until
    /// the person gives it, even for a notification closed meanwhile.
    #[test]
    fn an_open_question_is_no_refusal() {
        use NotificationAuthorization::{Asking, Denied, Granted, NotAsked};
        let (shared, _) = shared();
        shared.say_authorization(NotAsked);
        let first = ask(&shared, None, 4);
        assert_eq!(shared.authorization(), NotAsked, "nobody is asked yet");
        let answer = shared.question(first);
        assert_eq!(shared.authorization(), Asking);
        shared.say_authorization(Denied);
        assert_eq!(shared.authorization(), Asking, "the person said nothing");
        assert!(shared.asked.close(first));
        assert_eq!(shared.authorization(), Asking, "still on the screen");
        let second = shared.question(ask(&shared, None, 4));
        answer(true);
        assert_eq!(shared.authorization(), Granted);
        second(true);
        assert_eq!(shared.authorization(), Granted);
        shared.say_authorization(Denied);
        assert_eq!(shared.authorization(), Denied, "no question is open");
    }

    /// The person may allow the program in the settings of the system, its question left without an answer:
    /// what they change there afterwards is theirs, and is said.
    #[test]
    fn a_refusal_after_a_yes_is_said_with_the_question_open() {
        use NotificationAuthorization::{Asking, Denied, Granted};
        let (shared, _) = shared();
        let _unanswered = shared.question(ask(&shared, None, 4));
        shared.say_authorization(Denied);
        assert_eq!(shared.authorization(), Asking);
        shared.say_authorization(Granted);
        assert_eq!(shared.authorization(), Granted);
        shared.say_authorization(Denied);
        assert_eq!(shared.authorization(), Denied, "they were asked already");
    }

    /// The person may reset the notifications of the program in the settings of macOS, which then asks
    /// them once more: its refusal is no longer theirs.
    #[test]
    fn a_program_reset_is_asked_about_as_the_first_time() {
        use NotificationAuthorization::{Asking, Denied, Granted, NotAsked};
        let (shared, _) = shared();
        shared.say_authorization(Granted);
        shared.say_authorization(NotAsked);
        let _open = shared.question(ask(&shared, None, 4));
        shared.say_authorization(Denied);
        assert_eq!(shared.authorization(), Asking);
    }

    /// A no of the person closes the question: the refusal read is then theirs.
    #[test]
    fn a_no_of_the_person_is_a_refusal() {
        let (shared, ends) = shared();
        let request = ask(&shared, None, 4);
        let answer = shared.question(request);
        shared.say_authorization(NotificationAuthorization::Denied);
        answer(false);
        assert_eq!(shared.authorization(), NotificationAuthorization::Denied);
        assert!(shared.take_read(), "what they said is read again");
        let refused = NotificationEnd::Refused(NotificationRefusal::Denied);
        assert_eq!(*ends.locked(), [(request, refused, AnswerOrigin::System)]);
    }

    /// Words a person cannot see are no words: the system would show an empty notification.
    #[test]
    fn words_no_person_can_see_say_nothing() {
        for words in ["", " \n\t", "\u{200B}", "\u{202E}\u{FEFF}", "\u{7}"] {
            assert!(says_nothing(words), "{words:?}");
        }
        for words in ["The import is done", " a ", "\u{200F}\u{5D0}", "1"] {
            assert!(!says_nothing(words), "{words:?}");
        }
    }

    /// Each reason has its own word and its own code: a program reads the event alone.
    #[test]
    fn every_refusal_is_told_apart() {
        use NotificationRefusal::{
            Denied, Disabled, Failed, NoBundle, NoService, Silent, Unavailable,
        };
        let every = [
            Disabled,
            Unavailable,
            NoBundle,
            Denied,
            Failed,
            NoService,
            Silent,
        ];
        for (word, refusal) in (0..).zip(every) {
            assert_eq!(refusal.word(), word);
            assert!(!refusal.hint().is_empty());
        }
        let codes: std::collections::BTreeSet<_> = every
            .iter()
            .map(|refusal| refusal.code().as_str())
            .collect();
        assert_eq!(codes.len(), every.len());
        for (word, said) in (0u8..).zip(NotificationAuthorization::EVERY) {
            assert_eq!(said as u8, word);
        }
    }
}
