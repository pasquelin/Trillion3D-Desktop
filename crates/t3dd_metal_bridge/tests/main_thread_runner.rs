//! The runner the test binaries without the harness share, in one source (`docs/design/gpu.md` §12,
//! amendments 14 line 13 and 55): included as a module by the test binary of the surface and by the
//! one of the buttons of a window (`autotests = false` keeps it from being a binary of its own).
//!
//! The calls these binaries test need the main thread, and the standard harness runs each test on a
//! thread of its own. Their arguments are read by `libtest-mimic`, which also chooses, runs and
//! reports their tests, on the thread that calls it, the main thread, since the runner sets one
//! thread of tests whatever `--test-threads` says. What the runner keeps is the binaries' own: the
//! flags a binary declares, taken out of the arguments before `libtest-mimic` reads them (one
//! written with one dash is a default of the system and its value, `-name value`, which the system
//! reads itself from the arguments of the process); the tests of allocation, marked ignored, so
//! run under `--ignored` only; and the end of a run at its first failure, a panic included: the
//! tests after it are not run, and say so.
//!
//! Each binary keeps what is its own: its list of tests, what each test receives, and its helpers.

use std::cell::Cell;
use std::process::ExitCode;

use libtest_mimic::{Arguments, Completion, Failed, Trial};

/// What a test gives: passed, or skipped with its reason.
pub(crate) enum Outcome {
    Passed,
    Skipped(&'static str),
}

/// The result of a test: its outcome, or the message of its failure.
pub(crate) type Ran = Result<Outcome, String>;

/// A test: its name, whether it is a test of allocation (run under `--ignored`), its body, which
/// the binary calls.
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

/// The arguments `given` (the name of the binary first) read by `libtest-mimic`, one thread of
/// tests set, once the binary's `own_flags` are taken out (with the value of one written with one
/// dash); and which of those were given.
pub(crate) fn arguments<const N: usize>(
    mut given: impl Iterator<Item = String>,
    own_flags: [&str; N],
) -> (Arguments, [bool; N]) {
    let mut own = [false; N];
    let mut left = Vec::new();
    while let Some(argument) = given.next() {
        match own_flags.iter().position(|flag| *flag == argument) {
            Some(rank) => {
                own[rank] = true;
                if !argument.starts_with("--") {
                    given.next();
                }
            }
            None => left.push(argument),
        }
    }
    let mut arguments = Arguments::from_iter(left);
    arguments.test_threads = Some(1);
    (arguments, own)
}

/// Runs the tests of `tests` that `arguments` choose, on the thread that calls, `call` running one
/// body; the code of the process.
pub(crate) fn run<B: Copy + Send + 'static>(
    arguments: &Arguments,
    tests: &[Test<B>],
    call: fn(B) -> Ran,
) -> ExitCode {
    let trials = tests
        .iter()
        .map(|test| {
            let body = test.body;
            Trial::ignorable_test(test.name, move || completion(call, body))
                .with_ignored_flag(test.allocation)
        })
        .collect();
    libtest_mimic::run(arguments, trials).exit_code()
}

/// What `call` makes of `body`, unless a test failed before: then it does not run.
fn completion<B>(call: fn(B) -> Ran, body: B) -> Result<Completion, Failed> {
    if FAILED.get() {
        return Ok(Completion::ignored_with(AFTER_A_FAILURE));
    }
    // Set until the test passes or is skipped: a panic leaves it set.
    FAILED.set(true);
    let outcome = call(body)?;
    FAILED.set(false);
    Ok(match outcome {
        Outcome::Passed => Completion::Completed,
        Outcome::Skipped(reason) => Completion::ignored_with(reason),
    })
}

/// A failure of a test, with what came instead, unless `holds`.
pub(crate) fn check(holds: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if holds { Ok(()) } else { Err(what()) }
}
