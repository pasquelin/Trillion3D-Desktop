//! The notifications of the system
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`):
//! a word to a person who is in another program.
//!
//! One is shown by the system or refused, and the refusal is said with its reason: the engine never
//! draws one. Today each is refused: what hands them to the centre of notifications is not written.
//! The reasons are read in the order a person can act on them, and nothing of the system is called
//! once one holds.

use t3dd_base::{EngineError, ErrorCode};

use crate::alert::AlertLevel;
use crate::codes;
use crate::state::SystemUi;

/// A notification to show.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct NotificationRequest {
    /// How grave it is.
    pub level: AlertLevel,
    /// What happened, in a few words.
    pub title: String,
    /// The rest; may be empty.
    pub body: String,
}

/// Fixed (format): the word of a program without a bundle, in an event; before it, 0 for the setting off
/// and 1 for a system not served.
const NO_BUNDLE_WORD: u64 = 2;

/// Why the system shows no notification.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotificationRefusal {
    /// `system_ui.notification.enabled` is off.
    Disabled,
    /// This system is not served yet.
    Unavailable,
    /// The program does not run from a bundle, which the system asks for.
    NoBundle,
}

impl NotificationRefusal {
    /// Its code.
    pub const fn code(self) -> ErrorCode {
        match self {
            Self::Disabled => codes::NOTIFICATION_DISABLED,
            Self::Unavailable => codes::UNAVAILABLE,
            Self::NoBundle => codes::NOTIFICATION_NO_BUNDLE,
        }
    }

    /// Its word in an event.
    pub const fn word(self) -> u64 {
        match self {
            Self::Disabled => 0,
            Self::Unavailable => 1,
            Self::NoBundle => NO_BUNDLE_WORD,
        }
    }
}

/// What became of a notification.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotificationAnswer {
    /// Not shown, nor drawn by anything else: say its words in the line of state and in the journal.
    Refused(NotificationRefusal),
}

/// What tells the other threads a refusal.
pub(crate) type RefusalTell = Box<dyn Fn(NotificationRefusal) + Send + Sync>;

/// What the threads share of the notifications.
pub(crate) struct NotificationShared {
    /// The identifier of the bundle the program runs from.
    pub(crate) bundle: Option<String>,
    tell: RefusalTell,
}

impl core::fmt::Debug for NotificationShared {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("NotificationShared")
            .field("bundle", &self.bundle)
            .finish_non_exhaustive()
    }
}

impl NotificationShared {
    pub(crate) fn new(bundle: Option<String>, tell: RefusalTell) -> Self {
        Self { bundle, tell }
    }
}

/// Why none is shown: the choice of the person, the system, then the bundle.
fn refusal(enabled: bool, served: bool, bundle: Option<&str>) -> NotificationRefusal {
    if !enabled {
        NotificationRefusal::Disabled
    } else if served && bundle.is_none() {
        NotificationRefusal::NoBundle
    } else {
        NotificationRefusal::Unavailable
    }
}

impl SystemUi {
    /// Asks the system to show a notification: what became of it, told by an event too.
    ///
    /// # Errors
    ///
    /// `system_ui.notification.invalid`; `system_ui.unavailable` once the module is off.
    pub fn notify(
        &self,
        notification: &NotificationRequest,
    ) -> Result<NotificationAnswer, EngineError> {
        self.checked_notification(notification)?;
        let refusal = self.notification_refusal();
        (self.notifications.tell)(refusal);
        Ok(NotificationAnswer::Refused(refusal))
    }

    /// The checks of [`SystemUi::notify`], nothing asked.
    pub(crate) fn checked_notification(
        &self,
        notification: &NotificationRequest,
    ) -> Result<(), EngineError> {
        self.running()?;
        if notification.title.is_empty() {
            return Err(EngineError::new(
                codes::NOTIFICATION_INVALID,
                t3dd_base::message!("the notification has no title";
                    hint = "say in title what happened, in a few words"),
            ));
        }
        Ok(())
    }

    /// Why the system shows no notification now.
    pub fn notification_refusal(&self) -> NotificationRefusal {
        refusal(
            self.shared.values.load().notification.enabled,
            self.available,
            self.notifications.bundle.as_deref(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reason a person can act on comes first; without a bundle nothing past it is reached.
    #[test]
    fn notification_without_bundle_never_calls_the_center() {
        use NotificationRefusal::{Disabled, NoBundle, Unavailable};
        for (enabled, served, bundle, wanted) in [
            (false, true, None, Disabled),
            (false, false, Some("a.b"), Disabled),
            (true, true, None, NoBundle),
            (true, true, Some("a.b"), Unavailable),
            (true, false, None, Unavailable),
        ] {
            assert_eq!(refusal(enabled, served, bundle), wanted);
        }
    }
}
