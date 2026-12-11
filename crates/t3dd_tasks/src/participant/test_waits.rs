//! The waits of the tests of the scheduler, written once: those of the tests of this crate, and
//! the holds the aids shared with other crates give a worker (`ordonnanceur.md` amendment 62).
//! Under `cfg(any(test, all(feature = "test-support", debug_assertions)))`: no shipped build
//! holds them (docs/regles/07-conventions-rust.md).

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;

/// Fixed (test): the bound of time of a test of the scheduler: past it, a wait fails instead of
/// hanging.
pub(crate) const LIMIT: Duration = Duration::from_secs(60);

/// Fixed (test): the pause between two looks of a wait: the test leaves the cores to what it
/// waits for.
pub(crate) const POLL: Duration = Duration::from_millis(1);

/// The one wait of the tests of the crate: until `done`, `POLL` between two looks — the test
/// leaves the cores to what it waits for — at most `LIMIT`: whether it came.
pub(crate) fn until(mut done: impl FnMut() -> bool) -> bool {
    t3dd_base::test_support::until_within(LIMIT, POLL, &mut done)
}

/// Holds the calling worker while `hold`, given by the thread that started its scheduler, is
/// set — never once its scheduler stops (`stopping`), so that a test that panics before it lets
/// the worker go never holds the stop. A hold never let go ends at the bound of the waits of the
/// tests: the worker then goes on, and the test that forgot it fails on what it reads.
pub(crate) fn wait_let_go(hold: Option<&AtomicBool>, stopping: &AtomicBool) {
    if let Some(hold) = hold {
        let let_go = until(|| !hold.load(Ordering::Acquire) || stopping.load(Ordering::Acquire));
        debug_assert!(let_go, "a worker held by a test was never let go");
    }
}
