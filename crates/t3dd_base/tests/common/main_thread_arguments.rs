//! The reading of the arguments of a test program without the standard harness, before
//! `libtest-mimic` reads the rest, written once (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): a module of
//! the runner (`main_thread_runner.rs`), and included by path by its tests
//! (`tests/main_thread_arguments.rs`), which run under the standard harness on every system.
//!
//! What it takes out is what `libtest-mimic` 0.8.2 does not take as the standard harness does: the
//! flags a program declares (one written with one dash is a default of the system and its value,
//! `-name value`, which the system reads itself from the arguments of the process); several
//! filters of names, a test being chosen when one of them names it (`--exact` taken); and the
//! options of the standard harness `libtest-mimic` does not know, taken without effect, or, for
//! `--no-capture`, given to it under the name it knows. Its lists follow `libtest-mimic` 0.8.2,
//! pinned to that version in the manifest of the workspace: they are read again at each new
//! version.

use libtest_mimic::Arguments;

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
/// change nothing for a run on one thread whose output is not captured and which already ends at
/// its first failure: taken without effect.
const STANDARD_ONLY_OPTIONS: [&str; 6] = [
    "--shuffle",
    "--fail-fast",
    "--report-time",
    "--ensure-time",
    "--exclude-should-panic",
    "--force-run-in-process",
];

/// Fixed (format): the option of the standard harness `libtest-mimic` does not know whose value is
/// the next argument (or follows `=`): taken without effect, its value with it.
const STANDARD_ONLY_VALUED: &str = "--shuffle-seed";

/// Fixed (format): the name the standard harness gives the option that does not capture the
/// output of the tests, and the name `libtest-mimic` knows it by (it never captures).
const NO_CAPTURE: [&str; 2] = ["--no-capture", "--nocapture"];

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
            || argument
                .strip_prefix(STANDARD_ONLY_VALUED)
                .is_some_and(|rest| rest.starts_with('='));
        if let Some(rank) = own_flags.iter().position(|flag| *flag == argument) {
            own[rank] = true;
            if !argument.starts_with("--") {
                given.next();
            }
        } else if argument == STANDARD_ONLY_VALUED {
            given.next();
        } else if standard_only {
            // Taken without effect.
        } else if argument == NO_CAPTURE[0] {
            left.push(NO_CAPTURE[1].to_owned());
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
