//! `dev.build_time.measure` and `dev.build_time.run_series` (`crate::build_time`).

use std::num::{NonZeroU64, NonZeroUsize};
use std::path::PathBuf;

use t3dd_command::{InvocationId, Registry, command_args, command_result, command_set};

use crate::build_time::series::{NAME_ARGUMENT, SeriesOptions, series_machine_settings};
use crate::build_time::{
    ALLOW_DEPENDENTS_ARGUMENT, CARGO_ARGS_ARGUMENT, CargoColor, DEFAULT_CARGO_COLOR,
    DEFAULT_MODIFIED_CRATE, DEFAULT_PROFILE, DEFAULT_TRIAL_TIMEOUT_SECONDS, DEFAULT_TRIALS,
    MODE_ARGUMENT, MODIFIED_CRATE_ARGUMENT, Measure, Options, PROFILE_ARGUMENT, ProgressEvent,
    SEED_ARGUMENT, Seed, TRIALS_ARGUMENT, silences_cargo,
};
use crate::commands::events::{self, topics};
use crate::error::{Error, Result};
use crate::provenance::HOME_LABEL;

/// The measures, as the argument `mode` names them.
#[command_args]
#[reflect(name = "dev.build_time_mode", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeasureMode {
    /// Each trial starts from an empty build directory.
    #[default]
    Cold,
    /// Each trial follows a one-line change in a leaf crate.
    Incremental,
    /// Each trial follows a build, with nothing changed.
    NoChange,
    /// Each trial builds a working tree just made, at a path of its own.
    FreshTree,
}

impl MeasureMode {
    /// The measure.
    fn measure(self) -> Measure {
        match self {
            Self::Cold => Measure::Cold,
            Self::Incremental => Measure::Incremental,
            Self::NoChange => Measure::NoChange,
            Self::FreshTree => Measure::FreshTree,
        }
    }
}

/// The colors of Cargo, as the argument `cargo_color` names them.
#[command_args]
#[reflect(name = "dev.build_time_color", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorChoice {
    /// Never: what a build without a terminal sees.
    #[default]
    Never,
    /// Always.
    Always,
    /// As the terminal and the environment say.
    Auto,
}

impl ColorChoice {
    /// The color.
    fn color(self) -> CargoColor {
        match self {
            Self::Never => CargoColor::Never,
            Self::Always => CargoColor::Always,
            Self::Auto => CargoColor::Auto,
        }
    }

    /// The choice of `color`.
    fn of(color: CargoColor) -> Self {
        match color {
            CargoColor::Never => Self::Never,
            CargoColor::Always => Self::Always,
            CargoColor::Auto => Self::Auto,
        }
    }
}

/// The arguments of `dev.build_time.measure`.
#[command_args]
#[reflect(name = "dev.build_time_measure_args", default)]
#[derive(Clone, Debug, PartialEq)]
pub struct MeasureArgs {
    /// The measure: `cold`, `incremental`, `no_change` or `fresh_tree`; required.
    pub mode: Option<MeasureMode>,
    /// The number of timed builds, at least 1.
    pub trials: u32,
    /// The Cargo profile of the measured build.
    pub profile: String,
    /// The crate changed before each incremental trial (incremental only); `t3dd_engine` when
    /// absent.
    pub modified_crate: Option<String>,
    /// Accept a modified crate that other crates depend on (incremental only).
    pub allow_dependents: bool,
    /// Where the measure copies and builds the workspace; under the target directory when
    /// absent.
    #[reflect(path)]
    pub build_dir: Option<String>,
    /// Keep the directory of the measure when it ends.
    pub keep_build_dir: bool,
    /// The color of the timed builds (the setting `dev.build_time.cargo_color`).
    pub cargo_color: ColorChoice,
    /// The longest time of a timed build, 0 for none (the setting
    /// `dev.build_time.trial_timeout_seconds`).
    #[reflect(unit = "s")]
    pub trial_timeout_seconds: u32,
    /// What prepares each tree of `fresh_tree`, untimed: `none`, `clone:<dir>` or `wrapper`;
    /// `none` when absent (fresh_tree only).
    #[reflect(path)]
    pub seed: Option<String>,
    /// More arguments for the measured `cargo build`.
    pub cargo_args: Vec<String>,
}

impl Default for MeasureArgs {
    fn default() -> Self {
        Self {
            mode: None,
            trials: u32::try_from(DEFAULT_TRIALS.get()).unwrap_or(u32::MAX),
            profile: DEFAULT_PROFILE.to_owned(),
            modified_crate: None,
            allow_dependents: false,
            build_dir: None,
            keep_build_dir: false,
            cargo_color: ColorChoice::of(DEFAULT_CARGO_COLOR),
            trial_timeout_seconds: u32::try_from(DEFAULT_TRIAL_TIMEOUT_SECONDS).unwrap_or(u32::MAX),
            seed: None,
            cargo_args: Vec::new(),
        }
    }
}

/// Refuses a value of `argument` that holds the label a result writes for the home directory:
/// it comes from a published command, where the label stands for a directory the user must
/// write back. Every argument the replay of a result may hide it in is read so.
fn refuse_home_label(argument: &str, value: &str) -> Result<()> {
    if value.contains(HOME_LABEL) {
        return Err(Error::Usage(format!(
            "`{argument}` names `{value}`: replace `{HOME_LABEL}` with your home directory"
        )));
    }
    Ok(())
}

/// Refuses an empty value of `argument`, and one that holds the home label
/// ([`refuse_home_label`]).
fn refuse_empty_or_home(argument: &str, value: &str) -> Result<()> {
    if value.is_empty() {
        return Err(Error::Usage(format!(
            "`{argument}` needs a value that is not empty"
        )));
    }
    refuse_home_label(argument, value)
}

/// A path an argument names, not empty, the home label refused.
fn path_of(argument: &str, value: &str) -> Result<PathBuf> {
    refuse_empty_or_home(argument, value)?;
    Ok(PathBuf::from(value))
}

impl MeasureArgs {
    /// The options of the measure these arguments ask for; refused (2) what they ask and cannot
    /// be, before anything runs.
    pub fn options(&self) -> Result<Options> {
        let mode = self.mode.ok_or_else(|| {
            Error::Usage(format!(
                "`{MODE_ARGUMENT}` names the measure, and must be given: cold, incremental, \
                 no_change or fresh_tree"
            ))
        })?;
        let measure = mode.measure();
        let only_for = |given: bool, argument: &str, measure_of_argument: Measure| {
            if given && measure != measure_of_argument {
                return Err(Error::Usage(format!(
                    "`{argument}` only applies to the measure {}",
                    measure_of_argument.mode()
                )));
            }
            Ok(())
        };
        only_for(
            self.modified_crate.is_some(),
            MODIFIED_CRATE_ARGUMENT,
            Measure::Incremental,
        )?;
        only_for(
            self.allow_dependents,
            ALLOW_DEPENDENTS_ARGUMENT,
            Measure::Incremental,
        )?;
        only_for(self.seed.is_some(), SEED_ARGUMENT, Measure::FreshTree)?;
        let trials = usize::try_from(self.trials)
            .ok()
            .and_then(NonZeroUsize::new)
            .ok_or_else(|| {
                Error::Usage(format!(
                    "`{TRIALS_ARGUMENT}` must be a whole number, at least 1: {} is not",
                    self.trials
                ))
            })?;
        refuse_empty_or_home(PROFILE_ARGUMENT, &self.profile)?;
        let modified_crate = match &self.modified_crate {
            Some(name) => {
                refuse_empty_or_home(MODIFIED_CRATE_ARGUMENT, name)?;
                name.clone()
            }
            None => DEFAULT_MODIFIED_CRATE.to_owned(),
        };
        for argument in &self.cargo_args {
            refuse_home_label(CARGO_ARGS_ARGUMENT, argument)?;
        }
        let seed = match &self.seed {
            None => Seed::None,
            Some(text) => {
                refuse_home_label(SEED_ARGUMENT, text)?;
                Seed::parse(text).ok_or_else(|| {
                    Error::Usage(format!(
                        "`{SEED_ARGUMENT}` must be one of {}: `{text}` is not",
                        Seed::names()
                    ))
                })?
            }
        };
        if let Some(color) = self.cargo_args.iter().find(|argument| {
            *argument == crate::build_time::COLOR_OPTION
                || argument.starts_with(&format!("{}=", crate::build_time::COLOR_OPTION))
        }) {
            return Err(Error::Usage(format!(
                "`{color}` in `{CARGO_ARGS_ARGUMENT}` is set by the measure: give the color of \
                 the timed builds with `cargo_color`"
            )));
        }
        if let Some(quiet) = self
            .cargo_args
            .iter()
            .find(|argument| silences_cargo(argument))
        {
            return Err(Error::Usage(format!(
                "`{quiet}` in `{CARGO_ARGS_ARGUMENT}` would silence the log the measure reads \
                 (the packages each build compiles, the linker the compiler receives): leave it \
                 out"
            )));
        }
        Ok(Options {
            measure,
            trials,
            profile: self.profile.clone(),
            modified_crate,
            allow_dependents: self.allow_dependents,
            build_directory: self
                .build_dir
                .as_deref()
                .map(|directory| path_of(crate::build_time::BUILD_DIR_ARGUMENT, directory))
                .transpose()?,
            keep_build_directory: self.keep_build_dir,
            cargo_color: self.cargo_color.color(),
            trial_timeout: NonZeroU64::new(u64::from(self.trial_timeout_seconds)),
            seed,
            cargo_arguments: self.cargo_args.clone(),
        })
    }
}

/// The arguments of `dev.build_time.run_series`: its name, those of its measure, its folder of
/// results, whether it is a trial, and the settings of the machine side, each named by its key
/// (`dev.bench.<key>`) and taking the default of the setting when absent.
#[command_args]
#[reflect(name = "dev.build_time_series_args", default)]
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesArgs {
    /// The name of the series: the name of its files, without a separator; required.
    pub name: String,
    /// The measure: `cold`, `incremental`, `no_change` or `fresh_tree`; required.
    pub mode: Option<MeasureMode>,
    /// The number of timed builds, at least 1.
    pub trials: u32,
    /// The Cargo profile of the measured build.
    pub profile: String,
    /// The crate changed before each incremental trial (incremental only).
    pub modified_crate: Option<String>,
    /// Accept a modified crate that other crates depend on (incremental only).
    pub allow_dependents: bool,
    /// Where the measure copies and builds the workspace.
    #[reflect(path)]
    pub build_dir: Option<String>,
    /// Keep the directory of the measure when it ends.
    pub keep_build_dir: bool,
    /// The color of the timed builds.
    pub cargo_color: ColorChoice,
    /// The longest time of a timed build, 0 for none.
    #[reflect(unit = "s")]
    pub trial_timeout_seconds: u32,
    /// What prepares each tree of `fresh_tree`, untimed (fresh_tree only).
    #[reflect(path)]
    pub seed: Option<String>,
    /// More arguments for the measured `cargo build`.
    pub cargo_args: Vec<String>,
    /// The folder of the files of the series, outside what git sees; by default
    /// `bench/resultats/brut/temps-de-build/<date>/` (the setting
    /// `dev.build_time.results_dir`).
    #[reflect(path)]
    pub results_dir: Option<String>,
    /// A trial: no wait, a tree with changes and a compiler accepted; it proves the series
    /// runs, it is not a measure.
    pub trial: bool,
    /// The load the other programs may take, in percent of one core, or `auto`, the rule on
    /// the levels of cores read on the machine (`dev.bench.load_limit_percent`: 100 % for each
    /// logical core of every level but the fastest, 100 % on a machine of one level).
    pub load_limit_percent: String,
    /// The longest wait for a quiet machine (`dev.bench.wait_limit_seconds`).
    #[reflect(unit = "s")]
    pub wait_limit_seconds: u32,
    /// The pause between two looks at the load (`dev.bench.poll_seconds`).
    #[reflect(unit = "s")]
    pub poll_seconds: u32,
    /// Whether a compiler may run beside the measure (`dev.bench.allow_compilers`).
    pub allow_compilers: bool,
    /// The programs that compile (`dev.bench.compilers`).
    pub compilers: Vec<String>,
    /// The programs that are another bench (`dev.bench.tools`).
    pub tools: Vec<String>,
    /// The busiest programs written in the conditions (`dev.bench.listed_processes`).
    pub listed_processes: u32,
    /// The highest thermal pressure of a machine at rest (`dev.bench.thermal_pressure_limit`).
    pub thermal_pressure_limit: u32,
}

/// The default of a setting of the machine side that is a whole number, read from the one
/// place `bench_runner` writes it. A default that is not one reads as 0, which the test of the
/// defaults of a series would show.
fn number_default(setting: &bench_runner::SettingName) -> u32 {
    setting.default.parse().unwrap_or_default()
}

/// The default of a setting of the machine side that lists names.
fn list_default(setting: &bench_runner::SettingName) -> Vec<String> {
    setting
        .default
        .split(bench_runner::LIST_SEPARATOR)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Default for SeriesArgs {
    fn default() -> Self {
        let measure = MeasureArgs::default();
        Self {
            name: String::new(),
            mode: measure.mode,
            trials: measure.trials,
            profile: measure.profile,
            modified_crate: measure.modified_crate,
            allow_dependents: measure.allow_dependents,
            build_dir: measure.build_dir,
            keep_build_dir: measure.keep_build_dir,
            cargo_color: measure.cargo_color,
            trial_timeout_seconds: measure.trial_timeout_seconds,
            seed: measure.seed,
            cargo_args: measure.cargo_args,
            results_dir: None,
            trial: false,
            load_limit_percent: bench_runner::LOAD_LIMIT.default.to_owned(),
            wait_limit_seconds: number_default(&bench_runner::WAIT_LIMIT),
            poll_seconds: number_default(&bench_runner::POLL),
            allow_compilers: bench_runner::ALLOW_COMPILERS.default == bench_runner::ALLOWED,
            compilers: list_default(&bench_runner::COMPILERS),
            tools: list_default(&bench_runner::TOOLS),
            listed_processes: number_default(&bench_runner::LISTED),
            thermal_pressure_limit: number_default(&bench_runner::THERMAL_LIMIT),
        }
    }
}

impl SeriesArgs {
    /// The arguments of its measure.
    fn measure(&self) -> MeasureArgs {
        MeasureArgs {
            mode: self.mode,
            trials: self.trials,
            profile: self.profile.clone(),
            modified_crate: self.modified_crate.clone(),
            allow_dependents: self.allow_dependents,
            build_dir: self.build_dir.clone(),
            keep_build_dir: self.keep_build_dir,
            cargo_color: self.cargo_color,
            trial_timeout_seconds: self.trial_timeout_seconds,
            seed: self.seed.clone(),
            cargo_args: self.cargo_args.clone(),
        }
    }

    /// The settings of the machine side, as their variables would hold them, by the key of
    /// each: every one, its default when the call gave none.
    fn machine(&self) -> Vec<(&'static str, String)> {
        let list = |names: &[String]| Some(names.join(bench_runner::LIST_SEPARATOR));
        let number = |value: u32| Some(value.to_string());
        let given = |setting: &bench_runner::SettingName| -> Option<String> {
            if *setting == bench_runner::LOAD_LIMIT {
                Some(self.load_limit_percent.clone())
            } else if *setting == bench_runner::WAIT_LIMIT {
                number(self.wait_limit_seconds)
            } else if *setting == bench_runner::POLL {
                number(self.poll_seconds)
            } else if *setting == bench_runner::ALLOW_COMPILERS {
                Some(
                    if self.allow_compilers {
                        bench_runner::ALLOWED
                    } else {
                        bench_runner::NOT_ALLOWED
                    }
                    .to_owned(),
                )
            } else if *setting == bench_runner::COMPILERS {
                list(&self.compilers)
            } else if *setting == bench_runner::TOOLS {
                list(&self.tools)
            } else if *setting == bench_runner::LISTED {
                number(self.listed_processes)
            } else if *setting == bench_runner::THERMAL_LIMIT {
                number(self.thermal_pressure_limit)
            } else {
                None
            }
        };
        series_machine_settings()
            .filter_map(|setting| given(setting).map(|value| (setting.variable, value)))
            .collect()
    }

    /// The series these arguments ask for; refused (2) what they ask and cannot be.
    pub fn series(&self) -> Result<SeriesOptions> {
        let name = &self.name;
        if name.is_empty() || name.contains(std::path::is_separator) || name == "." || name == ".."
        {
            return Err(Error::Usage(format!(
                "`{NAME_ARGUMENT}` is a file name, without a separator: `{name}` is not"
            )));
        }
        Ok(SeriesOptions {
            name: name.clone(),
            measure: self.measure().options()?,
            results_dir: self
                .results_dir
                .as_deref()
                .map(|folder| path_of(crate::build_time::series::RESULTS_DIR_ARGUMENT, folder))
                .transpose()?,
            trial: self.trial,
            machine: self.machine(),
        })
    }
}

/// The result of `dev.build_time.measure`.
#[command_result]
#[reflect(name = "dev.build_time_measure", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeasureResult {
    /// The result of the measure, `t3dd.build-time.v2`, as JSON text.
    #[reflect(untrusted)]
    pub result: String,
}

/// The result of `dev.build_time.run_series`.
#[command_result]
#[reflect(name = "dev.build_time_series", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeriesResult {
    /// The file of the result written, from the root of the repository or with the personal
    /// paths hidden; the log of the series lies beside it.
    #[reflect(untrusted)]
    pub result: String,
}

/// What a measure of `options` does, every option it reads said: the plan of
/// `dev.build_time.measure`, which a dry run answers.
pub fn measure_summary(options: &Options) -> String {
    let directory = options.build_directory.as_ref().map_or_else(
        || "its build directory under the target directory".to_owned(),
        |directory| directory.display().to_string(),
    );
    let mut text = format!(
        "copies the workspace into {directory} and times {} builds of the measure {}, profile \
         {}, color {}",
        options.trials,
        options.measure.mode(),
        options.profile,
        options.cargo_color.name()
    );
    if options.measure == Measure::Incremental {
        text.push_str(&format!(
            ", modified crate {} {} its dependents",
            options.modified_crate,
            if options.allow_dependents {
                "with"
            } else {
                "without"
            }
        ));
    }
    if options.measure == Measure::FreshTree {
        text.push_str(&format!(", seed {}", options.seed.written(None)));
    }
    match options.trial_timeout {
        Some(limit) => text.push_str(&format!(", each build stopped past {limit} s")),
        None => text.push_str(", no time limit"),
    }
    if options.keep_build_directory {
        text.push_str(", its directory kept");
    }
    if !options.cargo_arguments.is_empty() {
        text.push_str(&format!(
            ", cargo arguments {}",
            options.cargo_arguments.join(" ")
        ));
    }
    text.push_str("; the working tree is not written");
    text
}

/// Says an event of a measure: emitted to `registry` for the call `invocation`.
fn announce(registry: &Registry, invocation: InvocationId, event: ProgressEvent) {
    match event {
        ProgressEvent::TrialDone {
            trial,
            trials,
            duration,
        } => events::announce(
            registry,
            invocation,
            &topics::TRIAL_DONE,
            [
                events::word(trial),
                events::word(trials.get()),
                u64::try_from(duration.as_micros()).unwrap_or(u64::MAX),
            ],
        ),
        ProgressEvent::Waiting(look) => events::announce(
            registry,
            invocation,
            &topics::BENCH_WAITING,
            [look.waited_seconds, look.load_percent, look.limit_percent],
        ),
    }
}

/// The commands of the build-time measure.
#[command_set]
pub mod commands {
    use std::io;

    use t3dd_command::{CommandError, ControlCtx, ObserveCtx, PersistCtx, Plan};

    use super::{MeasureArgs, MeasureResult, SeriesArgs, SeriesResult, announce, measure_summary};
    use crate::build_time::series::{self, Seat};
    use crate::build_time::{self, Progress};
    use crate::commands::{command_error, repository_root, start_directory};
    use crate::process;

    t3dd_base::error_code!(
        /// The measure failed: a build failed, or did other work than its measure allows.
        pub MEASURE_FAILED = "dev.build_time.measure_failed"
    );
    t3dd_base::error_code!(
        /// The series failed, or its result was set aside (`<name>.failed.json`).
        pub SERIES_FAILED = "dev.build_time.series_failed"
    );

    /// Measure how long the workspace takes to build, on a copy of it.
    ///
    /// `cold`: each trial from an empty build directory; `incremental`: after a one-line
    /// change in a leaf crate; `no_change`: when nothing changed; `fresh_tree`: the first
    /// build of a working tree just made, at a path of its own, after an untimed preparation
    /// its seed chooses. The working tree is never written. Answers the result
    /// `t3dd.build-time.v2` (median, extremes, every trial, provenance, the command that
    /// replays it); each trial is the event `dev.build_time.trial_done`.
    #[command(name = "dev.build_time.measure", effect = control, phase = immediate,
              scope = global, errors(MEASURE_FAILED),
              example(args = r#"{"mode": "no_change", "trials": 1}"#))]
    pub fn measure(
        args: &MeasureArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<MeasureResult, CommandError> {
        let options = args
            .options()
            .map_err(|error| command_error(&error, MEASURE_FAILED))?;
        let start = start_directory()?;
        let invocation = ctx.site().invocation();
        let registry = ctx.registry();
        let mut lines = io::stderr();
        let mut events = |event| announce(registry, invocation, event);
        let mut progress = Progress {
            lines: &mut lines,
            events: &mut events,
        };
        let result = build_time::run(&options, &start, &mut progress)
            .map_err(|error| command_error(&error, MEASURE_FAILED))?;
        Ok(MeasureResult {
            result: crate::document::pretty(&result),
        })
    }

    /// What `dev.build_time.measure` would do.
    #[plan]
    pub fn measure_plan(args: &MeasureArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let options = args
            .options()
            .map_err(|error| command_error(&error, MEASURE_FAILED))?;
        Ok(Plan {
            summary: measure_summary(&options),
            ..Plan::default()
        })
    }

    /// Run one build-time measure alone on a quiet machine and write its result.
    ///
    /// Takes the lock of the machine, refuses when another bench or a compiler runs, or the
    /// tree has changes (out of a trial), waits for a quiet machine (the event
    /// `dev.bench.waiting`), runs the measure, and writes `<name>.json` (`t3dd.bench-run.v1`,
    /// the conditions before and after, the result of the measure in it) and `<name>.log`,
    /// never over a file that exists. A refusal answers `unavailable` with its reason
    /// (`machine_locked`, `compiler_running`, `tree_changed`, `result_exists`,
    /// `results_dir_seen_by_git`, `load_unreadable`, `build_directory_in_use`).
    #[command(name = "dev.build_time.run_series", effect = persist, phase = immediate,
              scope = global, errors(SERIES_FAILED),
              example(args = r#"{"name": "moteur-cold", "mode": "cold", "trial": true}"#))]
    pub fn run_series(
        args: &SeriesArgs,
        ctx: &mut PersistCtx<'_>,
    ) -> Result<SeriesResult, CommandError> {
        let asked = args
            .series()
            .map_err(|error| command_error(&error, SERIES_FAILED))?;
        let start = start_directory()?;
        let root = repository_root(&start)?;
        let site = ctx.site();
        let invocation = site.invocation();
        let registry = site.registry();
        let lock = bench_runner::machine_lock();
        let cargo = process::cargo_program();
        let seat = Seat {
            lock: &lock,
            cargo: &cargo,
            is_set: &|name| std::env::var_os(name).is_some(),
        };
        let mut lines = io::stderr();
        let mut events = |event| announce(registry, invocation, event);
        let mut progress = Progress {
            lines: &mut lines,
            events: &mut events,
        };
        let written = series::run(&asked, &start, &root, &seat, &mut progress)
            .map_err(|error| command_error(&error, SERIES_FAILED))?;
        Ok(SeriesResult {
            result: series::shown_result(&written, &root),
        })
    }

    /// What `dev.build_time.run_series` would do.
    #[plan]
    pub fn run_series_plan(args: &SeriesArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let asked = args
            .series()
            .map_err(|error| command_error(&error, SERIES_FAILED))?;
        Ok(Plan {
            summary: format!(
                "holds the machine, waits for it to be quiet, runs the measure {} and writes \
                 {name}.json and {name}.log",
                asked.measure.measure.mode(),
                name = asked.name
            ),
            changes: vec![format!(
                "{}.json, {}.log: new files",
                asked.name, asked.name
            )],
            ..Plan::default()
        })
    }
}
