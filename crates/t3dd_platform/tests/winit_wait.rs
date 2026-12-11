//! The two tests of the loop of the module `window` that need the real loop of winit on the main
//! thread (`docs/design/presentation.md` 16.17 (n) (3), the part that is winit's own, and §3.3,
//! switching on and off in operation; amendment 22 point 9), without the harness: winit makes its
//! loop on the main thread only, once per process, and the standard harness runs each test on a
//! thread of its own. Both run in the one loop of this process, one after the other, driven by a
//! thread of the test while the main thread runs the loop.
//!
//! **Run only when asked**: they open a window, which a machine without a screen (the CI, the
//! daily check) has not. Without the variable `T3DD_WINDOW_LOOP_TESTS` set to `1`, the binary says
//! its one test, `winit_wait`, ignored, with the reason, and succeeds. The arguments are read by
//! `libtest-mimic` (`--list` lists the test without running it, a filter chooses it or leaves it
//! out; `docs/design/presentation.md` amendment 32), and the test runs on the main thread. To run
//! them, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_platform --features conformance --test winit_wait
//! ```
//!
//! - `winit_wait_follows_the_turn_asked`: a turn asked for a window, then three more asked by the
//!   writer of the tests at each passage due, give exactly four passages that winit began because
//!   the time was reached (`StartCause::ResumeTimeReached`), each within `TURN_LATE_LIMIT` of its
//!   time; afterwards the loop waits `Wait` (read back from `ActiveEventLoop::control_flow`), and
//!   none comes at rest. The fault « `next_turn_due` read before `take_requests` » would give two
//!   for each time.
//! - `window_off_in_operation_costs_one_parked_thread`: the stop of the module (`module.disable
//!   window`) closes the window through the loop, which stays on the main thread without a window;
//!   for ten seconds nothing of the engine wakes it (no turn, no `WaitUntil`), and the passages the
//!   system gives of itself are counted and printed.

use std::process::ExitCode;

/// How a test ends, from the aids of the tests of this crate.
#[cfg(debug_assertions)]
use t3dd_platform::test_support::outcome;

/// How a test ends, the same file included by path, without the debug assertions, where those aids
/// do not exist.
#[cfg(not(debug_assertions))]
#[expect(
    dead_code,
    reason = "without the debug assertions, the test is only said ignored: nothing passes nor is \
              checked"
)]
#[path = "../src/test_support/outcome.rs"]
mod outcome;

/// The runner of the test programs without the harness, shared by them.
#[path = "common/main_thread_runner.rs"]
mod main_thread_runner;

/// The `main` of a program of one test of a window, shared by such programs.
#[path = "common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(debug_assertions)]
#[path = "winit_wait/checks.rs"]
mod checks;

/// How the two checks ran.
#[cfg(debug_assertions)]
use checks::run as ran;

/// The name of the one test of the binary: its two checks share the one loop of the process.
const NAME: &str = "winit_wait";

/// Runs the one test of the binary on the main thread; the code of the process.
fn main() -> ExitCode {
    one_test_on_main::run_one_test_on_main(NAME, Some(ran))
}

/// Without the debug assertions: said ignored, with the reason.
#[cfg(not(debug_assertions))]
fn ran() -> outcome::Ran {
    Ok(outcome::Outcome::Skipped(
        "the aids of the tests exist only with the assertions of debugging",
    ))
}
