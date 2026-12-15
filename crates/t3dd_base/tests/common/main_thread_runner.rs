//! The runner every test program without the standard harness shares, written once
//! (`docs/design/gpu.md` amendment 55, `docs/design/presentation.md` amendment 32): included by
//! path, as the module `main_thread_runner`, by the two programs of the bridge to Metal and by
//! `one_test_on_main.rs`, which every program of one test of a window includes. It declares how a
//! test ends, the module `outcome` (`src/test_support/outcome.rs`, included by path), once for all.
//!
//! The calls these programs test need the main thread, and the standard harness runs each test on
//! a thread of its own. Their arguments are read by `libtest-mimic`, after what it does not take as
//! the standard harness does (`main_thread_arguments.rs`); it chooses, runs and reports their
//! tests, on the thread that calls it, the main thread: the reading sets one thread of tests,
//! whatever `--test-threads` says. The tests of allocation are marked ignored, so run under
//! `--ignored` only; and a run ends at its first failure, a panic included: the tests after it are
//! not run, and say so.

use std::cell::Cell;
use std::process::ExitCode;

use libtest_mimic::{Completion, Failed, Trial};

/// How a test ends (`src/test_support/outcome.rs`), declared here once for every program that
/// includes the runner: the step `bridge-alloc` builds the programs of the bridge without the debug
/// assertions, where the aids of the tests of this crate do not exist.
#[path = "../../src/test_support/outcome.rs"]
pub(crate) mod outcome;

use outcome::Ran;

/// What `libtest-mimic` does not read as the standard harness does, read before it.
#[path = "main_thread_arguments.rs"]
mod main_thread_arguments;

use main_thread_arguments::RunArguments;
pub(crate) use main_thread_arguments::arguments;

/// A test: its name, whether it is a test of allocation (run under `--ignored`), its body, which
/// the program calls.
pub(crate) struct Test<B> {
    pub(crate) name: &'static str,
    pub(crate) allocation: bool,
    pub(crate) body: B,
}

/// What a test run after a failure says.
const AFTER_A_FAILURE: &str = "not run: an earlier test failed";

thread_local! {
    /// Whether a test of the run failed or panicked: the tests after it are not run.
    static FAILED: Cell<bool> = const { Cell::new(false) };
}

/// Runs the tests of `tests` that `arguments` choose, on the thread that calls, `call` running one
/// body; the code of the process.
pub(crate) fn run<B: Copy + Send + 'static>(
    arguments: &RunArguments,
    tests: &[Test<B>],
    call: impl Fn(B) -> Ran + Copy + Send + 'static,
) -> ExitCode {
    let trials = tests
        .iter()
        .filter(|test| arguments.chooses(test.name))
        .map(|test| {
            let body = test.body;
            Trial::ignorable_test(test.name, move || completion(call, body))
                .with_ignored_flag(test.allocation)
        })
        .collect();
    libtest_mimic::run(&arguments.harness, trials).exit_code()
}

/// What `call` makes of `body`, unless a test failed before: then it does not run.
fn completion<B>(call: impl FnOnce(B) -> Ran, body: B) -> Result<Completion, Failed> {
    if FAILED.get() {
        return Ok(Completion::ignored_with(AFTER_A_FAILURE));
    }
    // Set until the test passes or is skipped: a panic leaves it set.
    FAILED.set(true);
    let outcome = call(body)?;
    FAILED.set(false);
    Ok(outcome.map_or(Completion::Completed, Completion::ignored_with))
}
