//! The module `system_ui`: the header of a window drawn by the interface, with the three buttons of
//! the system (close, minimize, zoom) on it
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`);
//! and the menus of the system, the bar of the application and the menu of the right click
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`).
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
//! Served under macOS. On another system the module runs and says it is not available
//! ([`SystemUi::available`]); a window that asks `header: own` is refused there by its name.
//!
//! The module serves the windows of the module `window`. A program whose interface draws outside of
//! the world takes the service by `SystemUiModule::new`.
//!
//! At rest it costs nothing: no thread, no timer, no point of service; the loop of the windows
//! wakes for it only while a change of the full screen settles.

pub(crate) mod commands;
pub mod menu;
pub(crate) mod menu_commands;
pub mod module;
#[cfg(test)]
mod module_tests;
pub mod settings;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod shell;
pub mod state;
#[cfg(all(
    target_os = "macos",
    any(test, all(feature = "test-support", debug_assertions))
))]
pub mod test_support;

pub use menu::{
    ContextMenuState, MenuChoice, MenuFrom, MenuOrigin, MenuPicture, MenuRow, MenuRowKind, MenuRows,
};
pub use module::{MODULE, MODULE_NAME, SystemUiModule, system_ui};
pub use settings::{
    BandFill, ButtonsSettings, FullScreenSettings, HeaderDoubleClick, HeaderSettings, MenuSettings,
};
pub use state::{ButtonsPlace, FullScreenBar, SystemButtonsState, SystemUi};

/// Fixed (format): the topic of an exit from the full screen given up; its words: the slot and the
/// generation of the window, then how many times it was sent.
pub const EXIT_GIVEN_UP_TOPIC: &str = commands::EXIT_GIVEN_UP.name;

/// The error codes of the domain `system_ui`.
pub mod codes {
    t3dd_base::error_codes! {
        list LIST;
        /// This system is not served yet: its windows keep the header of the system, and the
        /// interface shows its own menus.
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
    }
}
