//! The reading of the arguments of the test programs without the standard harness, before
//! `libtest-mimic` (`tests/common/main_thread_arguments.rs`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`),
//! under the standard harness, on every system: the reading holds no call that wants the main
//! thread. The own flags a program declares are an argument of the reading: these tests give
//! flags of their own, of the two forms, and include nothing of a crate above this one; they live
//! with the file they test, in the foundation.

#[path = "common/main_thread_arguments.rs"]
mod main_thread_arguments;

use libtest_mimic::Trial;
use main_thread_arguments::{RunArguments, arguments};

/// The own flags of a program of these tests: one of two dashes, and two defaults of the system
/// written with one dash, each followed by its value.
const OWN_FLAGS: [&str; 3] = ["--own", "-FirstDefault", "-SecondDefault"];

/// The arguments `given`, after the name of a program, with [`OWN_FLAGS`].
fn given(given: &[&str]) -> (RunArguments, [bool; 3]) {
    arguments(
        ["program"]
            .iter()
            .chain(given)
            .map(|&argument| argument.to_owned()),
        OWN_FLAGS,
    )
}

/// The defaults of the system a program declares are taken out with their values, the filter after
/// them kept; a flag of two dashes is taken out alone, and the arguments of the harness around it
/// are read by `libtest-mimic`; one thread of tests is set whatever `--test-threads` says. Fails if
/// the value of a default is taken as a filter, or if an own flag is not seen.
#[test]
fn own_flags_are_taken_out_with_their_values() {
    let (arguments, own) = given(&[
        "-FirstDefault",
        "YES",
        "-SecondDefault",
        "YES",
        "system_buttons_follow",
    ]);
    assert_eq!(
        arguments.harness.filter.as_deref(),
        Some("system_buttons_follow")
    );
    assert_eq!(own, [false, true, true]);
    let (arguments, own) = given(&["--ignored", "--own", "--test-threads", "8"]);
    assert_eq!(own, [true, false, false]);
    assert!(arguments.harness.ignored);
    assert_eq!(arguments.harness.filter, None);
    assert_eq!(arguments.harness.test_threads, Some(1));
}

/// Several filters, as the standard harness takes them: a test is chosen when one of them names
/// it, its whole name under `--exact`; one filter alone is handed on to `libtest-mimic`. Fails if a
/// test one filter names is left out, or one no filter names chosen.
#[test]
fn several_filters_choose_every_test_one_names() {
    let (arguments, _) = given(&["follow", "restore"]);
    assert_eq!(arguments.harness.filter, None);
    assert!(arguments.chooses("system_buttons_follow_the_row"));
    assert!(arguments.chooses("system_buttons_restore_after_resize"));
    assert!(!arguments.chooses("menu_band_read"));
    let (arguments, _) = given(&["--exact", "menu_band_read", "follow"]);
    assert!(arguments.chooses("menu_band_read"));
    assert!(!arguments.chooses("system_buttons_follow_the_row"));
    let (arguments, _) = given(&["follow"]);
    assert_eq!(arguments.harness.filter.as_deref(), Some("follow"));
    assert!(arguments.chooses("menu_band_read"));
}

/// The options of the standard harness `libtest-mimic` does not know are taken without effect, the
/// value of `--shuffle-seed` with it, and none is a filter; `--no-capture` is handed on under the
/// name `libtest-mimic` knows. Fails if one of them, or a value, is taken as a filter or refused.
#[test]
fn options_of_the_standard_harness_are_taken() {
    let (arguments, _) = given(&[
        "--shuffle",
        "--shuffle-seed",
        "7",
        "--report-time",
        "--ensure-time",
        "--shuffle-seed=8",
        "--exclude-should-panic",
        "--force-run-in-process",
        "--fail-fast",
        "--no-capture",
        "follow",
    ]);
    assert_eq!(arguments.harness.filter.as_deref(), Some("follow"));
    assert!(arguments.harness.nocapture);
}

/// `--skip` leaves out the tests whose name holds its filter, in its two forms and given more than
/// once, as the step `bridge-alloc` of `tools/check.sh` gives it, and keeps the others. Fails if a
/// test named by a `--skip` is taken, or one named by none left out. `--skip` without its filter
/// ends the process, so it is tested by a program run again
/// (`t3dd_metal_bridge/tests/window_buttons.rs`, `skip_without_its_filter_is_refused`), as a
/// default of the system given to a program that declares none
/// (`t3dd_metal_bridge/tests/surface.rs`).
#[test]
fn skip_leaves_out_the_names_it_filters() {
    let (arguments, _) = given(&["--ignored", "--skip", "by_hand::", "--skip=slow_"]);
    let left_out = |name: &str| {
        arguments
            .harness
            .is_filtered_out(&Trial::test(name, || Ok(())).with_ignored_flag(true))
    };
    assert!(left_out("table::by_hand::a_measure"));
    assert!(left_out("slow_wait"));
    assert!(!left_out("table::kept"));
}
