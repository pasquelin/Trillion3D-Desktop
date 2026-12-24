//! The module `system_ui`: the header of a window drawn by the interface, with the three buttons of
//! the system (close, minimize, zoom) on it
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`);
//! the alerts of the system, and its notifications
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//!
//! The interface draws its header in a window created with `header: own`. It says here where the row
//! of the buttons is ([`SystemUi::set_row`]) and by which parts the window is dragged
//! ([`SystemUi::part_writer`]); the main thread does the rest, in and out of the full screen: the
//! buttons stay the system's, which draws them, answers their clicks and reads them to a screen
//! reader.
//!
//! An alert ([`SystemUi::open_alert`]) is a box of the system over a window: a question, or a word to
//! a person. Its answer is read by its number ([`SystemUi::alert`]); no command chooses a button. A
//! notification ([`SystemUi::notify`]) speaks to a person who is in another program; today each is
//! refused, and the refusal is said.
//!
//! Served under macOS. On another system the module runs and says it is not available
//! ([`SystemUi::available`]); a window that asks `header: own` is refused there by its name,
//! and an alert is left to the dialog of the interface.
//!
//! The module serves the windows of the module `window`. A program whose interface draws outside of
//! the world takes the service by `SystemUiModule::new`.
//!
//! At rest it costs nothing: no thread, no timer, no point of service; the loop of the windows
//! wakes for it only while a change of the full screen settles, or while an alert cannot show yet.

pub mod alert;
pub(crate) mod alert_commands;
#[cfg(all(
    target_os = "macos",
    any(test, all(feature = "test-support", debug_assertions))
))]
pub mod alert_test_support;
pub(crate) mod commands;
pub mod module;
#[cfg(test)]
mod module_tests;
pub mod notification;
pub(crate) mod notification_commands;
pub mod settings;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod shell;
pub mod state;

pub use alert::{
    AlertAnswer, AlertButton, AlertLevel, AlertOrigin, AlertRequest, AlertRole, AlertState,
    AlertView,
};
pub use module::{MODULE, MODULE_NAME, SystemUiModule, system_ui};
pub use notification::{NotificationAnswer, NotificationRefusal, NotificationRequest};
pub use settings::{
    BandFill, ButtonsSettings, FullScreenSettings, HeaderDoubleClick, HeaderSettings,
    NotificationSettings, OsDialogSettings,
};
pub use state::{ButtonsPlace, FullScreenBar, SystemButtonsState, SystemUi};

/// Fixed (format): the topic of an exit from the full screen given up; its words: the slot and the
/// generation of the window, then how many times it was sent.
pub const EXIT_GIVEN_UP_TOPIC: &str = commands::EXIT_GIVEN_UP.name;

/// The error codes of the domain `system_ui`.
pub mod codes {
    t3dd_base::error_codes! {
        list LIST;
        /// This system is not served yet: its windows keep the header of the system.
        pub UNAVAILABLE = "system_ui.unavailable";
        /// The row of the buttons is not one: give three finite numbers, the height above zero,
        /// the two others not below it; or none of the three.
        pub ROW_INVALID = "system_ui.buttons.row_invalid";
        /// The header of this window is the system's: create the window with `header: own`.
        pub HEADER_NOT_OWN = "system_ui.buttons.header_not_own";
        /// The request does not make an alert; the message names the rule.
        pub ALERT_INVALID = "system_ui.alert.invalid";
        /// Enter would press the button that loses work: mark another one.
        pub ALERT_DESTRUCTIVE_DEFAULT = "system_ui.alert_destructive_default";
        /// No alert of this request is kept, or it is answered already.
        pub ALERT_UNKNOWN = "system_ui.alert.unknown";
        /// A person alone may choose a button of this alert.
        pub ALERT_PERSON_ONLY = "system_ui.alert.person_only";
        /// Too many alerts wait for an answer: answer or close one.
        pub BUSY = "system_ui.busy";
        /// The request does not make a notification.
        pub NOTIFICATION_INVALID = "system_ui.notification.invalid";
        /// The notifications of the system are switched off by `system_ui.notification.enabled`.
        pub NOTIFICATION_DISABLED = "system_ui.notification.disabled";
        /// The program does not run from a bundle, which the system asks for to show a notification.
        pub NOTIFICATION_NO_BUNDLE = "system_ui.notification.no_bundle";
    }
}
