//! The `main` of a test program without the harness that holds one test of a window, written once
//! (`docs/design/presentation.md` amendment 32 line 2): included by path, as the module
//! `one_test_on_main`, with `#[macro_use]`, by each such program, which then writes
//! `one_test_on_main!(NAME, <where its test runs>, <its body>)`. Each program takes `libtest-mimic`
//! as a test dependency, so that the option `test-support` of this crate turns on none.

use std::process::ExitCode;

/// How a test ends (`src/test_support/outcome.rs`), included by path: where the test cannot run,
/// the aids of the tests of this crate do not exist.
#[path = "../../src/test_support/outcome.rs"]
pub(crate) mod outcome;

/// The runner of the test programs without the harness.
#[path = "main_thread_runner.rs"]
mod main_thread_runner;

use main_thread_runner::Test;
use outcome::Ran;

/// What a test of a window says where it cannot run.
const NOT_HERE: &str =
    "it does not run here: it needs the debug assertions and a system its test runs on";

/// Runs the one test `name` of the program on the main thread, as the arguments choose it: its
/// body `ran`, or, without one, the test said ignored where it cannot run. The code of the
/// process.
pub(crate) fn run_one_test_on_main(name: &'static str, ran: Option<fn() -> Ran>) -> ExitCode {
    let (arguments, []) = main_thread_runner::arguments(std::env::args(), []);
    let test = Test {
        name,
        allocation: false,
        body: ran,
    };
    main_thread_runner::run(&arguments, &[test], |ran: Option<fn() -> Ran>| {
        ran.map_or(Ok(Some(NOT_HERE)), |ran| ran())
    })
}

/// The `main` of a program of one test of a window: the test `$name`, whose body `$ran` runs where
/// `$runs` holds (a predicate of `cfg`), and which is said ignored elsewhere.
macro_rules! one_test_on_main {
    ($name:expr, $runs:meta, $ran:path) => {
        /// Runs the one test of the program on the main thread; the code of the process.
        fn main() -> std::process::ExitCode {
            #[cfg($runs)]
            let ran: Option<fn() -> one_test_on_main::outcome::Ran> = Some($ran);
            #[cfg(not($runs))]
            let ran: Option<fn() -> one_test_on_main::outcome::Ran> = None;
            one_test_on_main::run_one_test_on_main($name, ran)
        }
    };
}
