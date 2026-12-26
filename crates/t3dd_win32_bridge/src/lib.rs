//! The boundary to the windows of Windows: what no library offers in safe Rust, behind safe calls
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`).
//! Empty on another system.

#[cfg(windows)]
mod caption;
#[cfg(all(windows, any(test, all(feature = "test-support", debug_assertions))))]
pub mod test_support;

#[cfg(windows)]
pub use caption::{Caption, CaptionForm, CaptionRefused};
