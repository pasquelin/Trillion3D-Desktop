//! The waits of the tests of the scheduler, written once: those of the tests of this crate, and
//! the holds the aids shared with other crates give a worker (`ordonnanceur.md` amendment 62).
//! Under `cfg(any(test, all(feature = "test-support", debug_assertions)))`: no shipped build
//! holds them (docs/regles/07-conventions-rust.md).

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;

/// Fixed (test): the bound of time of a test of the scheduler: past it, a wait fails instead of
/// hanging. The value of `t3dd_base::test_support::TEST_WAIT_LIMIT`, written here: under the
/// option `test-support` alone, which `wait_let_go` serves, the aids of `t3dd_base` are not there.
const LIMIT: Duration = Duration::from_secs(60);

// The two bounds stay one value: checked where the aids of `t3dd_base` are there.
#[cfg(test)]
const _: () = assert!(LIMIT.as_nanos() == t3dd_base::test_support::TEST_WAIT_LIMIT.as_nanos());

/// Fixed (test): the pause between two looks of a wait: the test leaves the cores to what it
/// waits for.
pub(crate) const POLL: Duration = Duration::from_millis(1);

/// The one wait of the tests of the crate: until `done`, `POLL` between two looks — the test
/// leaves the cores to what it waits for — at most `LIMIT`: whether it came. Under `cfg(test)`
/// alone, where the `[dev-dependencies]` turn on the aids of `t3dd_base`: the option
/// `test-support` turns on nothing (docs/regles/07-conventions-rust.md).
#[cfg(test)]
pub(crate) fn until(mut done: impl FnMut() -> bool) -> bool {
    t3dd_base::test_support::until_within(LIMIT, POLL, &mut done)
}

/// Holds the calling worker while `hold`, given by the thread that started its scheduler, is
/// set — never once its scheduler stops (`stopping`), so that a test that panics before it lets
/// the worker go never holds the stop. A hold never let go ends at the bound of the waits of the
/// tests (`LIMIT`, `POLL` between two looks): the worker then goes on, without a panic — it runs
/// outside every frontier —, and the test that forgot it fails on what it reads. Its own loop:
/// under the option `test-support` alone, the aids of `t3dd_base` are not there.
pub(crate) fn wait_let_go(hold: Option<&AtomicBool>, stopping: &AtomicBool) {
    let Some(hold) = hold else {
        return;
    };
    let began = std::time::Instant::now();
    while hold.load(Ordering::Acquire)
        && !stopping.load(Ordering::Acquire)
        && began.elapsed() < LIMIT
    {
        std::thread::sleep(POLL);
    }
}
