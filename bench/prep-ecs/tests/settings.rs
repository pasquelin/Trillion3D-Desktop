//! The settings the command refuses: each badly filled setting is given to the command's
//! program in a process of its own (`Command::env`, no variable of this process changed), which
//! must stop on it before anything is locked or built (exit status 2, a usage error) and say
//! why. Every launch also sets a build-changing variable, refused by the last check of the
//! settings: a setting wrongly accepted ends there too, never on a build.

use std::path::Path;
use std::process::Command;

/// Refused by the last check of the settings (the environment of the builds).
const GUARD: (&str, &str) = ("RUSTFLAGS", "-Cguard");

/// The command's program run as a trial with `settings`, every other `T3DD_` variable
/// removed: its exit status and its error output.
fn refusal(settings: &[(&str, &str)]) -> (Option<i32>, String) {
    refusal_of(true, settings)
}

/// The same, as a trial or as a measure: the settings are read and checked first in both,
/// before the lock and any build, so a measure stops there too (on the guard at the latest).
/// A measure is given an output in the test's temporary folder: should a guard ever break,
/// it could not write the published result.
fn refusal_of(trial: bool, settings: &[(&str, &str)]) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_prep-ecs"));
    if trial {
        command.arg("--trial");
    } else {
        command
            .arg(bench_runner::OUTPUT_OPTION)
            .arg(Path::new(env!("CARGO_TARGET_TMPDIR")).join("prep-ecs-refused-measure.json"));
    }
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("T3DD_") {
            command.env_remove(name);
        }
    }
    command.envs(settings.iter().copied()).env(GUARD.0, GUARD.1);
    match command.output() {
        Ok(out) => (
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ),
        Err(e) => (None, format!("cannot run the command: {e}")),
    }
}

/// `settings` are refused for `why`, not for the guard.
fn refused_for(settings: &[(&str, &str)], why: &str) {
    let (code, said) = refusal(settings);
    assert_eq!(code, Some(2), "{settings:?}: {said}");
    assert!(
        said.contains(why),
        "{settings:?}: expected «{why}», got: {said}"
    );
}

#[test]
fn the_guard_alone_is_what_stops_good_settings() {
    let (code, said) = refusal(&[]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains(GUARD.0), "{said}");
}

#[test]
fn a_list_is_refused_for_a_setting_of_one_number() {
    refused_for(
        &[("T3DD_PREP_ECS_CHUNK_FRACTION", "0.25,0.5")],
        "T3DD_PREP_ECS_CHUNK_FRACTION must be a number, not '0.25,0.5'",
    );
    refused_for(
        &[("T3DD_PREP_ECS_E_THREADS", "2,4")],
        "T3DD_PREP_ECS_E_THREADS must be a whole number",
    );
}

#[test]
fn a_page_that_is_not_a_power_of_two_is_refused() {
    refused_for(
        &[("T3DD_PREP_ECS_PAGE_BYTES", "12000")],
        "must be a power of two",
    );
}

#[test]
fn a_segment_that_is_not_a_power_of_two_of_chunks_is_refused() {
    for blocks in ["12", "2048"] {
        refused_for(
            &[("T3DD_PREP_ECS_SEGMENT_BLOCKS", blocks)],
            &format!(
                "T3DD_PREP_ECS_SEGMENT_BLOCKS ({blocks}) must be a power of two, at most 1024"
            ),
        );
    }
}

#[test]
fn a_chunk_ceiling_below_the_page_is_refused() {
    refused_for(
        &[
            ("T3DD_PREP_ECS_PAGE_BYTES", "16384"),
            ("T3DD_PREP_ECS_CHUNK_CEILING_BYTES", "4096"),
        ],
        "T3DD_PREP_ECS_CHUNK_CEILING_BYTES (4096) must not be below the page (16384)",
    );
}

#[test]
fn threads_of_a7_without_one_are_refused() {
    refused_for(
        &[("T3DD_PREP_ECS_A7_THREADS", "2,4")],
        "T3DD_PREP_ECS_A7_THREADS: 1 is required",
    );
}

#[test]
fn a_margin_of_q_ecs1_is_refused_in_a_measure_and_admitted_in_a_trial() {
    for name in [
        "T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN",
        "T3DD_PREP_ECS_Q_ECS1_STRUCTURE_MARGIN",
    ] {
        let (code, said) = refusal_of(false, &[(name, "0.1")]);
        assert_eq!(code, Some(2), "{name}: {said}");
        assert!(
            said.contains("a margin other than 0 is admitted in a trial only"),
            "{name}: {said}"
        );
        // In a trial, the margin passes: only the guard stops the settings.
        let (code, said) = refusal(&[(name, "0.1")]);
        assert_eq!(code, Some(2), "{name}: {said}");
        assert!(said.contains(GUARD.0), "{name}: {said}");
        assert!(!said.contains("trial only"), "{name}: {said}");
    }
    // Without a margin, a measure passes them too.
    let (code, said) = refusal_of(false, &[]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains(GUARD.0), "{said}");
}
