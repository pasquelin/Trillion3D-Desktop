//! The arguments that flatten the arguments they share (`008-modules-et-compilation/amendements/047-les-arguments-de-la-machine-et-de-la-mesure-ecrits-une-fois.md`) keep the
//! form they had when they wrote every field themselves: the same schema, the same fingerprint,
//! the same JSON for the same values. Each form is kept in `forms/`: the form of the structures
//! as `develop` held them at `c1b2614e5`, before the flattening, passed through the `form_of` of
//! this branch, with the texts, for the values below and the default value. Their documentation,
//! written once now, is that of the arguments of the measure and the longest of the load limit:
//! the fields whose text changed are named, and checked, the tests taking the level "texts" of
//! the reflection (the tool itself is built without it). Each
//! value of arguments, a different value for each argument, the fields flattened on two levels
//! included, also comes back as it went from the JSON it is written as (`read_back`): no argument
//! is lost nor read into another. No value sent is the one the argument starts from, so a lost
//! argument fails; the yes-or-no arguments, too few values for each to differ from all the
//! others in one value, are told apart over two: each pair differs in one of them at least.

use t3dd_command::test_support::{read_back, written_as_kept};

use super::bench::BenchRunArgs;
use super::build_time::{ColorChoice, MeasureArgs, MeasureMode, SeriesArgs};
use crate::settings::{MachineArgs, MachineWaitArgs, MachineWatchArgs};

#[test]
fn the_arguments_of_a_bench_run_read_as_before() -> Result<(), String> {
    let now = BenchRunArgs {
        bench: "prep-ecs".to_owned(),
        trial: true,
        output: Some("out.json".to_owned()),
        variables: vec!["PART=a".to_owned()],
        machine: MachineArgs {
            wait: MachineWaitArgs {
                load_limit_percent: Some("auto".to_owned()),
                wait_limit_seconds: Some(1),
                poll_seconds: Some(2),
            },
            cooldown_seconds: Some(3),
            watch: MachineWatchArgs {
                allow_compilers: Some(true),
                compilers: Some(vec!["rustc".to_owned()]),
                tools: Some(Vec::new()),
                listed_processes: Some(4),
                thermal_pressure_limit: Some(0),
                same_level_percent: Some(5),
            },
            clock_step_changes: Some(6),
            noise_iqr_permille: Some(7),
        },
    };
    written_as_kept(
        &[&now, &BenchRunArgs::default()],
        include_str!("forms/dev.bench_run_args.json"),
        &["load_limit_percent"],
    )
}

#[test]
fn the_arguments_of_a_series_read_as_before() -> Result<(), String> {
    let now = SeriesArgs {
        name: "moteur-cold".to_owned(),
        measure: MeasureArgs {
            mode: Some(MeasureMode::Incremental),
            trials: Some(3),
            profile: "release".to_owned(),
            modified_crate: Some("t3dd_base".to_owned()),
            allow_dependents: true,
            build_dir: Some("target/m".to_owned()),
            keep_build_dir: true,
            cargo_color: Some(ColorChoice::Always),
            trial_timeout_seconds: Some(60),
            seed: Some("wrapper".to_owned()),
            cargo_args: vec!["--locked".to_owned()],
        },
        results_dir: Some("bench/x".to_owned()),
        trial: true,
        wait: MachineWaitArgs {
            load_limit_percent: Some("250".to_owned()),
            wait_limit_seconds: Some(1),
            poll_seconds: Some(2),
        },
        watch: MachineWatchArgs {
            allow_compilers: Some(false),
            compilers: None,
            tools: Some(vec!["build-time-tool".to_owned()]),
            listed_processes: Some(4),
            thermal_pressure_limit: Some(1),
            same_level_percent: None,
        },
    };
    written_as_kept(
        &[&now, &SeriesArgs::default()],
        include_str!("forms/dev.build_time_series_args.json"),
        &[
            "modified_crate",
            "build_dir",
            "cargo_color",
            "trial_timeout_seconds",
            "seed",
        ],
    )
}

/// The wait for a quiet machine, each argument given a value of its own from `first` on.
fn wait_from(first: u32) -> MachineWaitArgs {
    MachineWaitArgs {
        load_limit_percent: Some(first.to_string()),
        wait_limit_seconds: Some(first + 1),
        poll_seconds: Some(first + 2),
    }
}

/// What the machine side watches, each argument given a value of its own from `first` on, and
/// `allow_compilers` given `Some(false)`, never its start (`None`), in each value sent.
fn watch_from(first: u32) -> MachineWatchArgs {
    MachineWatchArgs {
        allow_compilers: Some(false),
        compilers: Some(vec![format!("compiler-{first}")]),
        tools: Some(vec![format!("tool-{}", first + 1)]),
        listed_processes: Some(first + 2),
        thermal_pressure_limit: Some(first + 3),
        same_level_percent: Some(first + 4),
    }
}

#[test]
fn the_arguments_of_a_bench_run_come_back_from_their_json() -> Result<(), String> {
    let sent = BenchRunArgs {
        bench: "prep-ecs".to_owned(),
        trial: true,
        output: Some("out.json".to_owned()),
        variables: vec!["PART=a".to_owned(), "REV=b".to_owned()],
        machine: MachineArgs {
            wait: wait_from(11),
            cooldown_seconds: Some(21),
            watch: watch_from(31),
            clock_step_changes: Some(41),
            noise_iqr_permille: Some(51),
        },
    };
    assert_eq!(read_back(&sent)?, sent);
    Ok(())
}

/// The arguments of a series, each given a value of its own, the yes-or-no ones as asked: all
/// start from `false`, and `allow_compilers`, in `watch_from`, from `None`.
fn series_sent(trial: bool, allow_dependents: bool, keep_build_dir: bool) -> SeriesArgs {
    SeriesArgs {
        name: "moteur-cold".to_owned(),
        measure: MeasureArgs {
            mode: Some(MeasureMode::FreshTree),
            trials: Some(61),
            profile: "measured".to_owned(),
            modified_crate: Some("t3dd_base".to_owned()),
            allow_dependents,
            build_dir: Some("target/m".to_owned()),
            keep_build_dir,
            cargo_color: Some(ColorChoice::Never),
            trial_timeout_seconds: Some(71),
            seed: Some("wrapper".to_owned()),
            cargo_args: vec!["--locked".to_owned()],
        },
        results_dir: Some("bench/x".to_owned()),
        trial,
        wait: wait_from(81),
        watch: watch_from(91),
    }
}

#[test]
fn the_arguments_of_a_series_come_back_from_their_json() -> Result<(), String> {
    // Over the two values, `trial` is true then false, `allow_dependents` true in both,
    // `keep_build_dir` false then true and `allow_compilers` `Some(false)` in both: each is off
    // its start in one value at least, and each pair differs in one value at least.
    for sent in [
        series_sent(true, true, false),
        series_sent(false, true, true),
    ] {
        assert_eq!(read_back(&sent)?, sent);
    }
    Ok(())
}
