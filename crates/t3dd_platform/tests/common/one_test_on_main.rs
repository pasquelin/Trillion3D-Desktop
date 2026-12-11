//! The `main` of a test program without the harness that holds one test of a window, written once
//! (`docs/design/presentation.md` amendment 32 line 2): included by path, as the module
//! `one_test_on_main` at the root of each such program, beside `main_thread_runner` and `outcome`
//! (`main_thread_runner.rs`). Each program takes `libtest-mimic` as a test dependency, so that the
//! option `test-support` of this crate turns on none.

use std::process::ExitCode;

use super::main_thread_runner::{self, Test};
use super::outcome::{Outcome, Ran};

/// What a test of a window says where it cannot run.
const ONLY_ON_APPLE: &str = "it runs only on the systems of Apple, with the debug assertions";

/// Runs the one test `name` of the program on the main thread, as the arguments choose it: its
/// body `ran`, or, without one, the test said ignored where it cannot run (off the systems of
/// Apple, or without the debug assertions, the barrier of the aids of the tests). The code of the
/// process.
pub(crate) fn run_one_test_on_main(name: &'static str, ran: Option<fn() -> Ran>) -> ExitCode {
    let (arguments, []) = main_thread_runner::arguments(std::env::args(), []);
    let test = Test {
        name,
        allocation: false,
        body: ran,
    };
    main_thread_runner::run(&arguments, &[test], |ran: Option<fn() -> Ran>| {
        ran.map_or(Ok(Outcome::Skipped(ONLY_ON_APPLE)), |ran| ran())
    })
}
