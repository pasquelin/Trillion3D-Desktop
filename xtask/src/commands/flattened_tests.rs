//! The arguments that flatten the arguments they share (`workspace.md` amendment 48) keep the
//! form they had when they wrote every field themselves: the same schema, the same fingerprint,
//! the same JSON for the same values. Each form is kept in `forms/`, as `form_of` wrote it on
//! `develop` at `c1b2614e5`, before the flattening, with the texts, for the values below and the
//! default value. Their documentation, written once now, is that of the arguments of the measure
//! and the longest of the load limit: the fields whose text changed are named, and checked when
//! the build holds the level "texts" of the reflection; the tool, built without it, shows none.

use t3dd_command::test_support::written_as_kept;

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
