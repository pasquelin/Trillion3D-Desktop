//! The runner every test program without the standard harness shares, written once in the
//! foundation (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`,
//! `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): included by path, as the module
//! `main_thread_runner`, by the program of the surface of the bridge to Metal
//! (`t3dd_metal_bridge`: `tests/surface.rs`), by the one of the buttons of a window
//! (`t3dd_platform`: `tests/window_buttons.rs`), by the one of the switches of the
//! scheduler (`t3dd_tasks`: `tests/switch_no_allocation.rs`), by `window_tests.rs`, beside it, the
//! `main` of the programs whose windows count every allocation of the process, and by
//! `one_test_on_main.rs` (`t3dd_platform`), which every program of one test of a window includes.
//! It declares how a test ends, the module `outcome` (`outcome.rs`, beside it, included by path),
//! once for all.
//!
//! The calls of the programs of a window need the main thread; the windows of allocation must see
//! no other test, nor a warning of the standard harness, while they are open. The standard harness
//! runs each test on a thread of its own, several at once. Their arguments are read by
//! `libtest-mimic`, after what it does not take as the standard harness does
//! (`main_thread_arguments.rs`); it chooses, runs and reports their tests, on the thread that calls
//! it, the main thread: the reading sets one thread of tests, whatever `--test-threads` says. A test
//! declared with `allocation` (`Test::allocation`) is said ignored unless `--ignored` is given; a
//! run ends at its first failure, a panic included: the tests after it are not run, and say so.

use std::cell::Cell;
use std::process::ExitCode;

use libtest_mimic::{Completion, Failed, Trial};

/// How a test ends (`outcome.rs`, beside this file), declared here once for every program that
/// includes the runner: the step `bridge-alloc` builds the programs of the bridge without the debug
/// assertions, where the aids of the tests of `t3dd_platform` do not exist.
#[path = "outcome.rs"]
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
