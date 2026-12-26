//! The boundary to the windows of Windows: what no library offers in safe Rust, behind safe calls
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//! Empty on another system.

#[cfg(windows)]
mod box_owner;
#[cfg(windows)]
mod caption;
#[cfg(windows)]
mod system_alert;
#[cfg(windows)]
mod system_menu;
#[cfg(all(windows, any(test, all(feature = "test-support", debug_assertions))))]
pub mod test_support;
#[cfg(windows)]
mod window_menu;

#[cfg(windows)]
pub use box_owner::BoxOwner;
#[cfg(windows)]
pub use caption::{Caption, CaptionForm, CaptionRefused};
#[cfg(windows)]
pub use system_alert::{AlertButtons, AlertPicture, AlertThread, show_alert};
#[cfg(windows)]
pub use system_menu::pop_up_menu;
#[cfg(windows)]
pub use window_menu::{WindowMenuState, drop_press_in, pop_up_window_menu};
