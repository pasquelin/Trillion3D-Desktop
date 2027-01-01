//! The boundary to the windows of Windows: what no library offers in safe Rust, behind safe calls
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/406-fenetre-boites-de-fichiers/001-fenetre-boites-de-fichiers.md`,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/407-fenetre-surfaces/001-fenetre-surfaces.md`,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/408-fenetre-bulles-du-systeme/001-fenetre-bulles-du-systeme.md`).
//! Empty on another system.

#[cfg(windows)]
mod box_owner;
#[cfg(windows)]
mod box_thread;
#[cfg(windows)]
mod caption;
#[cfg(windows)]
mod pointer_hand;
#[cfg(windows)]
mod raised_window;
#[cfg(windows)]
mod system_alert;
#[cfg(windows)]
mod system_file_box;
#[cfg(windows)]
mod system_menu;
#[cfg(windows)]
mod system_tip;
#[cfg(all(windows, any(test, all(feature = "test-support", debug_assertions))))]
pub mod test_support;
#[cfg(windows)]
mod window_menu;

#[cfg(windows)]
pub use box_owner::BoxOwner;
#[cfg(windows)]
pub use box_thread::BoxThread;
#[cfg(windows)]
pub use caption::{Caption, CaptionForm, CaptionRefused};
#[cfg(windows)]
pub use pointer_hand::{PointerHand, pointer_hand};
#[cfg(windows)]
pub use raised_window::{adopt_raised, program_in_use, put_raised_over, work_area};
#[cfg(windows)]
pub use system_alert::{AlertButtons, AlertPicture, show_alert};
#[cfg(windows)]
pub use system_file_box::{FileBox, FileBoxEnd, FileBoxKind, show_file_box};
#[cfg(windows)]
pub use system_menu::pop_up_menu;
#[cfg(windows)]
pub use system_tip::{SystemTip, pointer_in_window};
#[cfg(windows)]
pub use window_menu::{WindowMenuState, pop_up_window_menu};
