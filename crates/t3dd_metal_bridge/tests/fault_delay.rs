//! The bound of the waits of the tests of the crate, in one source (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/033-gpu-suite-essai-ce-qu-il-prouve.md` §12):
//! included by `#[path]` by `tests/common.rs`, which gives the name on to the tests of `src/` and to
//! the test binary of the surface, and as a module by the test binary of the buttons of a window
//! (`autotests = false` keeps it from being a binary of its own).

use core::time::Duration;

/// The bound of every wait of a test, of a device or of a window (an animation of full screen lasts
/// about a second): never a condition of success, only the bound of a fault.
pub(crate) const FAULT_DELAY: Duration = Duration::from_secs(10);
