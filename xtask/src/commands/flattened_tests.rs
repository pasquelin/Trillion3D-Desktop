//! The arguments that flatten the arguments they share (`workspace.md` amendment 48) keep the
//! form they had when they wrote every field themselves: the same schema, the same fingerprint,
//! the same JSON for the same value. Each form written before is kept here as it was, its stable
//! name included. Their documentation, written once now, is that of the arguments of the measure
//! and the longest of the load limit: the fields whose text changed are listed, and the tool,
//! built without the level "texts" of the reflection, shows none of them.

use t3dd_command::command_args;
use t3dd_command::test_support::written_as_before;
use t3dd_reflect::{DESCRIPTIONS_BUILT, Reflect};

use super::bench::BenchRunArgs;
use super::build_time::{ColorChoice, MeasureArgs, MeasureMode, SeriesArgs};
use crate::build_time::DEFAULT_PROFILE;
use crate::settings::{MachineArgs, MachineWaitArgs, MachineWatchArgs};

/// The arguments of `dev.bench.run`, as they were written before.
#[command_args]
#[reflect(name = "dev.bench_run_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct BenchRunArgsBefore {
    /// The bench: the name of its folder under `bench/`, whose program runs through the machine
    /// side of the benches; required.
    bench: String,
    /// A trial: no pause nor wait, a tree with changes and a compiler accepted; it proves the
    /// bench runs, it is not a measure.
    trial: bool,
    /// The file of the result, relative to the folder of the call; the bench's own when absent
    /// (a trial writes under `bench/resultats/brut/`).
    #[reflect(path)]
    output: Option<String>,
    /// Variables of the bench's own, `NAME=value` each (the revision a bench measures, the part
    /// it runs: its fiche names them); never a `T3DD_BENCH_*` variable, which is a setting with
    /// its argument, nor a value with a line break.
    variables: Vec<String>,
    /// The load the other programs may take, in percent of one core, or `auto`, the rule on
    /// the levels of cores read on the machine (`dev.bench.load_limit_percent`).
    load_limit_percent: Option<String>,
    /// The longest wait for a quiet machine (`dev.bench.wait_limit_seconds`).
    #[reflect(unit = "s")]
    wait_limit_seconds: Option<u32>,
    /// The pause between two looks at the load (`dev.bench.poll_seconds`).
    #[reflect(unit = "s")]
    poll_seconds: Option<u32>,
    /// The pause for the chip to cool after the builds of the bench
    /// (`dev.bench.cooldown_seconds`).
    #[reflect(unit = "s")]
    cooldown_seconds: Option<u32>,
    /// Whether a compiler may run beside the measure (`dev.bench.allow_compilers`).
    allow_compilers: Option<bool>,
    /// The programs that compile (`dev.bench.compilers`).
    compilers: Option<Vec<String>>,
    /// The programs that are another bench (`dev.bench.tools`).
    tools: Option<Vec<String>>,
    /// The busiest programs written in the conditions (`dev.bench.listed_processes`).
    listed_processes: Option<u32>,
    /// The highest thermal pressure of a machine at rest (`dev.bench.thermal_pressure_limit`).
    thermal_pressure_limit: Option<u32>,
    /// How close, in percent, a value read for a core must be to the greatest of a level to be
    /// of it (`dev.bench.same_level_percent`).
    #[reflect(unit = "percent")]
    same_level_percent: Option<u32>,
    /// The changes of the clock the bench reads for its step (`dev.bench.clock_step_changes`).
    #[reflect(unit = "count(changes)")]
    clock_step_changes: Option<u32>,
    /// The factor of the noise rule, in thousandths of the larger interquartile range
    /// (`dev.bench.noise_iqr_permille`).
    #[reflect(unit = "count(thousandths)")]
    noise_iqr_permille: Option<u32>,
}

/// The arguments of `dev.build_time.run_series`, as they were written before.
#[command_args]
#[reflect(name = "dev.build_time_series_args", default)]
#[derive(Clone, Debug, PartialEq)]
struct SeriesArgsBefore {
    /// The name of the series: the name of its files, without a separator; required.
    name: String,
    /// The measure: `cold`, `incremental`, `no_change` or `fresh_tree`; required.
    mode: Option<MeasureMode>,
    /// The number of timed builds (the setting `dev.build_time.trials`): the value
    /// of the project, or the default of the setting, when absent.
    #[reflect(unit = "count(trials)")]
    trials: Option<u32>,
    /// The Cargo profile of the measured build.
    profile: String,
    /// The crate changed before each incremental trial (incremental only).
    modified_crate: Option<String>,
    /// Accept a modified crate that other crates depend on (incremental only).
    allow_dependents: bool,
    /// Where the measure copies and builds the workspace.
    #[reflect(path)]
    build_dir: Option<String>,
    /// Keep the directory of the measure when it ends.
    keep_build_dir: bool,
    /// The color of the timed builds (`dev.build_time.cargo_color`).
    cargo_color: Option<ColorChoice>,
    /// The longest time of a timed build, 0 for none (`dev.build_time.trial_timeout_seconds`).
    #[reflect(unit = "s")]
    trial_timeout_seconds: Option<u32>,
    /// What prepares each tree of `fresh_tree`, untimed (fresh_tree only).
    #[reflect(path)]
    seed: Option<String>,
    /// More arguments for the measured `cargo build`.
    cargo_args: Vec<String>,
    /// The folder of the files of the series, outside what git sees, `<date>` standing for the
    /// date of the series (the setting `dev.build_time.results_dir`), relative to the folder of
    /// the call: the value of the project, or the default of the setting, relative to the root,
    /// when absent.
    #[reflect(path)]
    results_dir: Option<String>,
    /// A trial: no wait, a tree with changes and a compiler accepted; it proves the series
    /// runs, it is not a measure.
    trial: bool,
    /// The load the other programs may take, in percent of one core, or `auto`, the rule on
    /// the levels of cores read on the machine (`dev.bench.load_limit_percent`: 100 % for each
    /// logical core of every level but the fastest, 100 % on a machine of one level).
    load_limit_percent: Option<String>,
    /// The longest wait for a quiet machine (`dev.bench.wait_limit_seconds`).
    #[reflect(unit = "s")]
    wait_limit_seconds: Option<u32>,
    /// The pause between two looks at the load (`dev.bench.poll_seconds`).
    #[reflect(unit = "s")]
    poll_seconds: Option<u32>,
    /// Whether a compiler may run beside the measure (`dev.bench.allow_compilers`).
    allow_compilers: Option<bool>,
    /// The programs that compile (`dev.bench.compilers`).
    compilers: Option<Vec<String>>,
    /// The programs that are another bench (`dev.bench.tools`).
    tools: Option<Vec<String>>,
    /// The busiest programs written in the conditions (`dev.bench.listed_processes`).
    listed_processes: Option<u32>,
    /// The highest thermal pressure of a machine at rest (`dev.bench.thermal_pressure_limit`).
    thermal_pressure_limit: Option<u32>,
    /// How close, in percent, a value read for a core must be to the greatest of a level to be
    /// of it (`dev.bench.same_level_percent`).
    #[reflect(unit = "percent")]
    same_level_percent: Option<u32>,
}

impl Default for SeriesArgsBefore {
    fn default() -> Self {
        Self {
            name: String::new(),
            mode: None,
            trials: None,
            profile: DEFAULT_PROFILE.to_owned(),
            modified_crate: None,
            allow_dependents: false,
            build_dir: None,
            keep_build_dir: false,
            cargo_color: None,
            trial_timeout_seconds: None,
            seed: None,
            cargo_args: Vec::new(),
            results_dir: None,
            trial: false,
            load_limit_percent: None,
            wait_limit_seconds: None,
            poll_seconds: None,
            allow_compilers: None,
            compilers: None,
            tools: None,
            listed_processes: None,
            thermal_pressure_limit: None,
            same_level_percent: None,
        }
    }
}

/// The fields of `now` whose documentation differs from that of `before`, in their order.
fn texts_changed(now: &dyn Reflect, before: &dyn Reflect) -> Vec<&'static str> {
    now.type_desc()
        .fields
        .iter()
        .zip(before.type_desc().fields)
        .filter(|(field, field_before)| field.texts.doc() != field_before.texts.doc())
        .map(|(field, _)| field.name)
        .collect()
}

/// What `fields` should be: the fields named when the build holds the texts, none otherwise.
fn when_texts(fields: &[&'static str]) -> Vec<&'static str> {
    if DESCRIPTIONS_BUILT {
        fields.to_vec()
    } else {
        Vec::new()
    }
}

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
    let before = BenchRunArgsBefore {
        bench: "prep-ecs".to_owned(),
        trial: true,
        output: Some("out.json".to_owned()),
        variables: vec!["PART=a".to_owned()],
        load_limit_percent: Some("auto".to_owned()),
        wait_limit_seconds: Some(1),
        poll_seconds: Some(2),
        cooldown_seconds: Some(3),
        allow_compilers: Some(true),
        compilers: Some(vec!["rustc".to_owned()]),
        tools: Some(Vec::new()),
        listed_processes: Some(4),
        thermal_pressure_limit: Some(0),
        same_level_percent: Some(5),
        clock_step_changes: Some(6),
        noise_iqr_permille: Some(7),
    };
    written_as_before(&now, &before, false)?;
    written_as_before(
        &BenchRunArgs::default(),
        &BenchRunArgsBefore::default(),
        false,
    )?;
    assert_eq!(
        texts_changed(&now, &before),
        when_texts(&["load_limit_percent"])
    );
    Ok(())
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
    let before = SeriesArgsBefore {
        name: "moteur-cold".to_owned(),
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
        results_dir: Some("bench/x".to_owned()),
        trial: true,
        load_limit_percent: Some("250".to_owned()),
        wait_limit_seconds: Some(1),
        poll_seconds: Some(2),
        allow_compilers: Some(false),
        compilers: None,
        tools: Some(vec!["build-time-tool".to_owned()]),
        listed_processes: Some(4),
        thermal_pressure_limit: Some(1),
        same_level_percent: None,
    };
    written_as_before(&now, &before, false)?;
    written_as_before(&SeriesArgs::default(), &SeriesArgsBefore::default(), false)?;
    assert_eq!(
        texts_changed(&now, &before),
        when_texts(&[
            "modified_crate",
            "build_dir",
            "cargo_color",
            "trial_timeout_seconds",
            "seed",
        ])
    );
    Ok(())
}
