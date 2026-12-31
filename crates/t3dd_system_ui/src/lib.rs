//! The module `system_ui`: the header of a window drawn by the interface, with the three buttons of
//! the system (close, minimize, zoom) on it
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`);
//! the menus of the system, the bar of the application and the menu of the right click
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`);
//! the alerts of the system, and its notifications
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`);
//! its boxes of files
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/406-fenetre-boites-de-fichiers/001-fenetre-boites-de-fichiers.md`);
//! the windows its lists and its bubbles open in
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/407-fenetre-surfaces/001-fenetre-surfaces.md`);
//! the bubbles of help of the system
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/408-fenetre-bulles-du-systeme/001-fenetre-bulles-du-systeme.md`).
//!
//! The interface draws its header in a window created with `header: own`. It says here where the row
//! of the buttons is ([`SystemUi::set_row`]) and by which parts the window is dragged
//! ([`SystemUi::part_writer`]); the main thread does the rest, in and out of the full screen: the
//! buttons stay the system's, which draws them, answers their clicks and reads them to a screen
//! reader.
//!
//! The menus are made of one kind of table ([`MenuRow`]): [`SystemUi::set_app_menu`] shows one in the
//! bar, [`SystemUi::open_context_menu`] opens one over a window, and [`SystemUi::next_menu_choice`]
//! gives the rows chosen, in order.
//!
//! An alert ([`SystemUi::open_alert`]) is a box of the system over a window: a question, or a word to
//! a person. Its answer is read by its number ([`SystemUi::alert`]); no command chooses a button. A
//! notification ([`SystemUi::notify`]) speaks to a person who is in another program; one the system does
//! not show is refused, and the refusal is said, never drawn.
//!
//! A box of files ([`SystemUi::open_file_dialog`]) lets a person choose files, a file to save to, or a
//! folder. Its answer is read the same way ([`SystemUi::file_dialog`]); no command chooses in it.
//!
//! A surface ([`SystemUi::open_popup`]) is a window of ours raised over another: a list, a chooser of
//! colours, a bubble. It is taken from one pool, placed by the work area of its screen, and closed by
//! what closes a list.
//!
//! A bubble of help ([`SystemUi::set_tip`]) is a text the system shows over a part of a window, while
//! the pointer rests on it. Where the system has none, the interface draws its own in a surface.
//!
//! Under Linux the interface draws the buttons too: the module says which, where and in which state
//! ([`SystemButtonsState::drawn`]), as the desktop chose them ([`SystemUi::desktop`]), and answers
//! their clicks, the edges that resize the window and the menu of the window.
//!
//! Under Windows a setting chooses (`system_ui.buttons.drawn_by`): the buttons of Windows, drawn by it
//! through the transparent part of the image ([`SystemUi::say_image_lets_through`]), or those of the
//! interface, as under Linux; [`SystemButtonsState::interface_because`] says why a window has ours.
//! The menu of the right click ([`SystemUi::context_menu_available`]), the alerts
//! ([`SystemUi::alert_available`]), the boxes of files ([`SystemUi::file_dialogs_available`]), the
//! notifications ([`SystemUi::notifications_available`]) and the surfaces are served there too.
//!
//! Under Linux the boxes of files are the desktop's: its portal shows them, or the program `zenity`
//! ([`SystemUi::file_dialogs_available`]). The notifications are the desktop's too: its service of
//! notifications shows them, or its portal in a sandbox. Under X11 the lists, the choosers and the bubbles
//! of the interface are windows of their own ([`SystemUi::popup_available`]); under Wayland the interface
//! has to draw them inside their window ([`SystemUi::popup_inside_window`]): none does yet.
//!
//! The rest is served under macOS alone. For what a system does not serve, the module runs and says
//! it is not available ([`SystemUi::available`]); a window that asks `header: own` is refused by its
//! name where no header is served ([`SystemUi::header_available`]), an alert is left to the dialog of
//! the interface; a surface is refused, and a box of files too where none is served.
//!
//! The module serves the windows of the module `window`. A program whose interface draws outside of
//! the world takes the service by `SystemUiModule::new`.
//!
//! At rest it costs nothing: no timer, no point of service; under Linux, from the first window whose
//! buttons are drawn, one thread that sleeps until the desktop says a change, one more for each box of
//! files open, and a short one, as the module starts, that looks what the desktop has to show them;
//! under Windows, one while an alert or a box of files shows; under both, one that sleeps between two
//! notifications, from the first one or the first reading of what the person chose; the loop of the
//! windows wakes for it only while a change of the full screen settles, while a box cannot show yet, or
//! once to take back what draws a window hidden for long.

pub mod alert;
pub(crate) mod alert_commands;
pub(crate) mod asked;
#[cfg(any(target_os = "macos", test))]
pub mod boxes;
#[cfg(target_os = "linux")]
pub(crate) mod bus;
pub(crate) mod commands;
pub mod desktop;
pub(crate) mod desktop_commands;
#[cfg(any(target_os = "linux", windows, test))]
pub(crate) mod drawn;
pub mod file_dialog;
pub(crate) mod file_dialog_commands;
pub mod menu;
pub(crate) mod menu_commands;
pub mod module;
#[cfg(test)]
mod module_tests;
pub mod notification;
pub(crate) mod notification_commands;
pub mod popup;
pub(crate) mod popup_commands;
pub mod settings;
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
pub(crate) mod shell;
pub(crate) mod sleeper;
pub mod state;
#[cfg(all(
    target_os = "macos",
    any(test, all(feature = "test-support", debug_assertions))
))]
pub mod test_support;
pub mod tip;
pub(crate) mod tip_commands;

pub use alert::{
    AlertAnswer, AlertButton, AlertLevel, AlertOrigin, AlertRequest, AlertRole, AlertState,
    AlertView,
};
pub use asked::AnswerOrigin;
#[cfg(any(target_os = "macos", test))]
pub use boxes::ProgramBoxes;
pub use desktop::{DesktopChoices, DesktopSource};
pub use file_dialog::{
    FileDialogAnswer, FileDialogKind, FileDialogRequest, FileDialogState, FileDialogView,
    FileFilter,
};
pub use menu::{
    ContextMenuState, ContextMenuView, MenuChoice, MenuFrom, MenuOrigin, MenuPicture, MenuRow,
    MenuRowKind, MenuRows,
};
pub use module::{MODULE, MODULE_NAME, SystemUiModule, system_ui};
pub use notification::{
    NotificationAnswer, NotificationAuthorization, NotificationEnd, NotificationRefusal,
    NotificationRequest, NotificationState,
};
pub use popup::{CloseCause, RaisedWindowPlaced, RaisedWindowRequest};
pub use settings::{
    AppMenuLayout, AppMenuSettings, BandFill, ButtonsDrawnBy, ButtonsSettings, FullScreenSettings,
    HeaderDoubleClick, HeaderSecondClick, HeaderSettings, LinuxFileBox, LinuxNotifier,
    MenuSettings, NotificationSettings, OsDialogSettings, PopupSettings, SystemUiSettings,
};
pub use state::{
    ButtonsPlace, DrawnButtons, FullScreenBar, InterfaceBecause, SystemButtonsState, SystemUi,
};
pub use tip::{TipPath, TipState, TipView};

/// Fixed (format): the topic of an exit from the full screen given up; its words: the slot and the
/// generation of the window, then how many times it was sent.
pub const EXIT_GIVEN_UP_TOPIC: &str = commands::EXIT_GIVEN_UP.name;

/// The error codes of the domain `system_ui`.
pub mod codes {
    t3dd_base::error_codes! {
        list LIST;
        /// This system does not serve what was asked yet: its windows keep the header of the system, and
        /// the interface shows its own surfaces. `system_ui.status` says each.
        pub UNAVAILABLE = "system_ui.unavailable";
        /// The row of the buttons is not one: give three finite numbers, the height above zero,
        /// the two others not below it; or none of the three.
        pub ROW_INVALID = "system_ui.buttons.row_invalid";
        /// The header of this window is the system's: create the window with `header: own`.
        pub HEADER_NOT_OWN = "system_ui.buttons.header_not_own";
        /// The rows do not make a menu; the message names the row and the rule.
        pub ROWS_INVALID = "system_ui.menu.rows_invalid";
        /// No menu of this request waits for an answer, or the menu has no such row to choose now.
        pub MENU_UNKNOWN = "system_ui.menu.unknown";
        /// An alert or a box of files of the system holds the window: answer or close it, then ask the menu
        /// again.
        pub MENU_WINDOW_HELD = "system_ui.menu.window_held";
        /// The request does not make an alert; the message names the rule.
        pub ALERT_INVALID = "system_ui.alert.invalid";
        /// Enter would press the button that loses work: mark another one.
        pub ALERT_DESTRUCTIVE_DEFAULT = "system_ui.alert_destructive_default";
        /// No alert of this request is kept, or it is answered already.
        pub ALERT_UNKNOWN = "system_ui.alert.unknown";
        /// A person alone may choose a button of this alert.
        pub ALERT_PERSON_ONLY = "system_ui.alert.person_only";
        /// The request does not make a box of files; the message names the rule.
        pub FILE_DIALOG_INVALID = "system_ui.file_dialog.invalid";
        /// No box of files of this request is kept.
        pub FILE_DIALOG_UNKNOWN = "system_ui.file_dialog.unknown";
        /// The desktop has no portal that shows boxes of files, and no program `zenity` either:
        /// install `xdg-desktop-portal` with its part for the desktop, or `zenity`.
        pub FILE_DIALOG_NO_DESKTOP_BOX = "system_ui.file_dialog.no_desktop_box";
        /// The portal of the desktop did not answer in the time of
        /// `system_ui.os_dialog.portal_answer_ms`, and no other way showed the box.
        pub FILE_DIALOG_PORTAL_SILENT = "system_ui.file_dialog.portal_silent";
        /// The portal of the desktop refused to show the box, or answered what is not a path.
        pub FILE_DIALOG_PORTAL_REFUSED = "system_ui.file_dialog.portal_refused";
        /// The portal of the desktop ended the box without a choice nor a word of the person, or left
        /// while the box was open.
        pub FILE_DIALOG_PORTAL_ENDED = "system_ui.file_dialog.portal_ended";
        /// A person chose a file whose name is not a text, which a command cannot carry: rename it, or read
        /// the answer from Rust ([`SystemUi::file_dialog`]).
        pub FILE_DIALOG_PATH_NOT_TEXT = "system_ui.file_dialog.path_not_text";
        /// The program `zenity` ended by a failure.
        pub FILE_DIALOG_ZENITY_FAILED = "system_ui.file_dialog.zenity_failed";
        /// The thread that waits for the box could not start: raise `task.max_dedicated_threads`.
        pub FILE_DIALOG_NOT_STARTED = "system_ui.file_dialog.not_started";
        /// Too many boxes of the system wait for an answer: answer or close one.
        pub BUSY = "system_ui.busy";
        /// The request does not make a notification.
        pub NOTIFICATION_INVALID = "system_ui.notification.invalid";
        /// The notifications of the system are switched off by `system_ui.notification.enabled`.
        pub NOTIFICATION_DISABLED = "system_ui.notification.disabled";
        /// The program does not run from a bundle, which the system asks for to show a notification.
        pub NOTIFICATION_NO_BUNDLE = "system_ui.notification.no_bundle";
        /// The person refuses the notifications of this program, or the system did for them.
        pub NOTIFICATION_DENIED = "system_ui.notification.denied";
        /// The system did not take the notification.
        pub NOTIFICATION_FAILED = "system_ui.notification.failed";
        /// Nothing on the desktop of Linux shows notifications, or its bus is not there.
        pub NOTIFICATION_NO_SERVICE = "system_ui.notification.no_service";
        /// The desktop of Linux did not answer in time (`system_ui.os_dialog.portal_answer_ms`).
        pub NOTIFICATION_SILENT = "system_ui.notification.silent";
        /// No notification of this request is kept.
        pub NOTIFICATION_UNKNOWN = "system_ui.notification.unknown";
        /// The request does not make a surface: its anchor or its size is not one.
        pub POPUP_INVALID = "system_ui.popup.invalid";
        /// No surface of this number is raised: it closed already.
        pub POPUP_UNKNOWN = "system_ui.popup.unknown";
        /// The window the surface is asked over is hidden, minimised, or not on the screen yet.
        pub POPUP_OWNER_NOT_SHOWN = "system_ui.popup.owner_not_shown";
        /// The request does not make a bubble of help: its part of the window or its text is not one.
        pub TOOLTIP_INVALID = "system_ui.tooltip.invalid";
    }
}
