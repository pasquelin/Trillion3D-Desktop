//! The `main` of a test program without the standard harness whose windows count every allocation
//! of the process, written once: included by path, as the module `window_tests`, by the one of the
//! graphs of the scheduler (`t3dd_tasks`: `tests/l3_no_allocation.rs`) and the one of the loop of
//! images (`t3dd_frame`: `tests/late_slot.rs`).

use std::process::ExitCode;

/// The runner of the test programs without the harness.
#[path = "main_thread_runner.rs"]
mod main_thread_runner;

use main_thread_runner::Test;

/// Runs `tests`, each its name and its body, one after the other on the main thread, as the
/// arguments choose them; a failure, a panic included, ends the run. The code of the process.
pub(crate) fn run_window_tests(tests: &[(&'static str, fn())]) -> ExitCode {
    let (arguments, []) = main_thread_runner::arguments(std::env::args(), []);
    let tests: Vec<_> = tests
        .iter()
        .map(|&(name, body)| Test {
            name,
            allocation: false,
            body,
        })
        .collect();
    main_thread_runner::run(&arguments, &tests, |body: fn()| {
        body();
        Ok(None)
    })
}
