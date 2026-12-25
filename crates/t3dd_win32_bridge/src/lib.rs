//! The boundary to the windows of Windows: what no library offers in safe Rust, behind safe calls
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`).
//! Empty on another system.

#[cfg(windows)]
mod held_paints;
#[cfg(windows)]
mod system_menu;

#[cfg(windows)]
pub use system_menu::{MenuOwner, pop_up_menu};
