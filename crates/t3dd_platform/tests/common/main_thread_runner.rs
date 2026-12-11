//! The runner every test program without the standard harness shares, written once
//! (`docs/design/gpu.md` amendment 55, `docs/design/presentation.md` amendment 32): included by
//! path, as the module `main_thread_runner` at the root of the program, by the two programs of the
//! bridge to Metal and, through `one_test_on_main.rs`, by every program of one test of a window. The
//! root of the program also holds the module `outcome` (`src/test_support/outcome.rs`, the aids of
//! this crate's tests, or that file included by path).
//!
//! The calls these programs test need the main thread, and the standard harness runs each test on
//! a thread of its own. Their arguments are read by `libtest-mimic`, which also chooses, runs and
//! reports their tests, on the thread that calls it, the main thread: the runner sets one thread of
//! tests, whatever `--test-threads` says. What it reads before `libtest-mimic` is what that library
//! does not take as the standard harness does: the flags a program declares (one written with one
//! dash is a default of the system and its value, `-name value`, which the system reads itself from
//! the arguments of the process); several filters of names, a test being chosen when one of them
//! names it (`--exact` taken); and the options of the standard harness `libtest-mimic` does not
//! know, taken without effect. The tests of allocation are marked ignored, so run under `--ignored`
//! only; and a run ends at its first failure, a panic included: the tests after it are not run,
//! and say so.

use std::cell::Cell;
use std::process::ExitCode;

use libtest_mimic::{Arguments, Completion, Failed, Trial};

use super::outcome::{Outcome, Ran};

/// A test: its name, whether it is a test of allocation (run under `--ignored`), its body, which
/// the program calls.
pub(crate) struct Test<B> {
    pub(crate) name: &'static str,
    pub(crate) allocation: bool,
    pub(crate) body: B,
}

/// What a test run after a failure says.
const AFTER_A_FAILURE: &str = "not run: an earlier test failed";

/// Fixed (format): the options `libtest-mimic` 0.8.2 reads whose value is the next argument (its
/// `Arguments`): that value is no filter.
const VALUED_OPTIONS: [&str; 6] = [
    "--test-threads",
    "--logfile",
    "--skip",
    "--color",
    "--format",
    "-Z",
];

/// Fixed (format): the options of the standard harness `libtest-mimic` 0.8.2 does not know, which
/// change nothing for a run on one thread whose output is not captured: taken without effect.
const STANDARD_ONLY_OPTIONS: [&str; 5] = [
    "--shuffle",
    "--report-time",
    "--ensure-time",
    "--exclude-should-panic",
    "--force-run-in-process",
];

/// Fixed (format): the option of the standard harness `libtest-mimic` does not know whose value is
/// the next argument (or follows `=`): taken without effect, its value with it.
const STANDARD_ONLY_VALUED: &str = "--shuffle-seed";

thread_local! {
    /// Whether a test of the run failed or panicked: the tests after it are not run.
    static FAILED: Cell<bool> = const { Cell::new(false) };
}

/// The arguments of a run: those `libtest-mimic` reads, and the filters of names past the first,
/// which the runner applies itself.
pub(crate) struct RunArguments {
    /// What `libtest-mimic` reads: one thread of tests, at most one filter.
    pub(crate) harness: Arguments,
    /// The filters when more than one is given (none otherwise: `libtest-mimic` takes one).
    filters: Vec<String>,
}

impl RunArguments {
    /// Whether the filters the runner applies choose the test `name`: one of them names it, its
    /// whole name under `--exact`; any test when the runner applies none.
    pub(crate) fn chooses(&self, name: &str) -> bool {
        self.filters.is_empty()
            || self.filters.iter().any(|filter| {
                if self.harness.exact {
                    name == filter
                } else {
                    name.contains(filter.as_str())
                }
            })
    }
}

/// The arguments `given` (the name of the program first), the program's `own_flags` taken out
/// (with the value of one written with one dash), and the options of the standard harness that
/// `libtest-mimic` does not know; the filters past the first kept for the runner; the rest read by
/// `libtest-mimic`, which refuses by its name an argument it does not know, and ends the process.
/// Also which of the own flags were given.
pub(crate) fn arguments<const N: usize>(
    mut given: impl Iterator<Item = String>,
    own_flags: [&str; N],
) -> (RunArguments, [bool; N]) {
    let mut own = [false; N];
    let mut left = Vec::new();
    let mut filters = Vec::new();
    left.extend(given.next());
    while let Some(argument) = given.next() {
        let standard_only = STANDARD_ONLY_OPTIONS.contains(&argument.as_str())
            || argument.starts_with(&format!("{STANDARD_ONLY_VALUED}="));
        if let Some(rank) = own_flags.iter().position(|flag| *flag == argument) {
            own[rank] = true;
            if !argument.starts_with("--") {
                given.next();
            }
        } else if argument == STANDARD_ONLY_VALUED {
            given.next();
        } else if standard_only {
            // Taken without effect.
        } else if VALUED_OPTIONS.contains(&argument.as_str()) {
            left.push(argument);
            left.extend(given.next());
        } else if argument.starts_with('-') {
            left.push(argument);
        } else {
            filters.push(argument);
        }
    }
    if filters.len() < 2 {
        left.append(&mut filters);
    }
    let mut harness = Arguments::from_iter(left);
    harness.test_threads = Some(1);
    (RunArguments { harness, filters }, own)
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
    Ok(match outcome {
        Outcome::Passed => Completion::Completed,
        Outcome::Skipped(reason) => Completion::ignored_with(reason),
    })
}
