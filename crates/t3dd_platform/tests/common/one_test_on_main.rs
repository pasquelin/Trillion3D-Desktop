//! The `main` of a test program without the harness that holds one test of a window, written once
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` line 2): included by path, as the module
//! `one_test_on_main`, with `#[macro_use]`, by each such program, which then writes
//! `one_test_on_main!(NAME, <where its test runs>, <its body>)`. Each program takes `libtest-mimic`
//! as a test dependency, so that the option `test-support` of this crate turns on none.

use std::process::ExitCode;

/// The runner of the test programs without the harness, which declares how a test ends, written
/// once in `t3dd_base`.
#[path = "../../../t3dd_base/tests/common/main_thread_runner.rs"]
pub(crate) mod main_thread_runner;

use main_thread_runner::Test;
use main_thread_runner::outcome::Ran;

/// Runs the one test `name` of the program on the main thread, as the arguments choose it: its
/// body, or, where it cannot run, the test said ignored with the reason. The code of the process.
pub(crate) fn run_one_test_on_main(
    name: &'static str,
    ran: Result<fn() -> Ran, &'static str>,
) -> ExitCode {
    let (arguments, []) = main_thread_runner::arguments(std::env::args(), []);
    let test = Test {
        name,
        allocation: false,
        body: ran,
    };
    main_thread_runner::run(
        &arguments,
        &[test],
        |ran: Result<fn() -> Ran, &'static str>| {
            ran.map_or_else(|not_here| Ok(Some(not_here)), |ran| ran())
        },
    )
}

/// The `main` of a program of one test of a window: the test `$name`, whose body `$ran` runs where
/// `$runs` holds (a predicate of `cfg`), and which is said ignored elsewhere, the reason naming
/// that predicate.
macro_rules! one_test_on_main {
    ($name:expr, $runs:meta, $ran:path) => {
        /// Runs the one test of the program on the main thread; the code of the process.
        fn main() -> std::process::ExitCode {
            #[cfg($runs)]
            let ran: Result<fn() -> one_test_on_main::main_thread_runner::outcome::Ran, &str> =
                Ok($ran);
            #[cfg(not($runs))]
            let ran: Result<fn() -> one_test_on_main::main_thread_runner::outcome::Ran, &str> = Err(
                concat!("it runs only where `", stringify!($runs), "` holds"),
            );
            one_test_on_main::run_one_test_on_main($name, ran)
        }
    };
}
