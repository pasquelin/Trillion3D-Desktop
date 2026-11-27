//! `dev.build_time.measure` and `dev.build_time.run_series` (`crate::build_time`).

use std::num::{NonZeroU64, NonZeroUsize};
use std::path::PathBuf;

use t3dd_command::{InvocationId, Registry, command_args, command_result, command_set};

use crate::build_time::series::{NAME_ARGUMENT, SeriesOptions, series_machine_settings};
use crate::build_time::{
    ALLOW_DEPENDENTS_ARGUMENT, CARGO_ARGS_ARGUMENT, CargoColor, DEFAULT_MODIFIED_CRATE,
    DEFAULT_PROFILE, MODE_ARGUMENT, MODIFIED_CRATE_ARGUMENT, Measure, Options, PROFILE_ARGUMENT,
    ProgressEvent, SEED_ARGUMENT, Seed, TRIALS_ARGUMENT, silences_cargo,
};
use crate::commands::events::{self, topics};
use crate::error::{Error, Result};
use crate::provenance::HOME_LABEL;
use crate::settings::{BenchSettings, BuildTimeSettings, Resolved, Session};
use t3dd_settings::SettingList;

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

/// The colors of Cargo, as the argument and the setting `cargo_color` name them.
#[command_args]
#[reflect(name = "dev.build_time_color", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, t3dd_settings::SettingChoice)]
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
    pub fn color(self) -> CargoColor {
        match self {
            Self::Never => CargoColor::Never,
            Self::Always => CargoColor::Always,
            Self::Auto => CargoColor::Auto,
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
    /// The number of timed builds, at least 1 (the setting `dev.build_time.trials`): the value
    /// of the project, or the default of the setting, when absent.
    #[reflect(unit = "count(trials)")]
    pub trials: Option<u32>,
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
    /// The color of the timed builds (the setting `dev.build_time.cargo_color`): the value of
    /// the project, or the default of the setting, when absent.
    pub cargo_color: Option<ColorChoice>,
    /// The longest time of a timed build, 0 for none (the setting
    /// `dev.build_time.trial_timeout_seconds`): the value of the project, or the default of the
    /// setting, when absent.
    #[reflect(unit = "s")]
    pub trial_timeout_seconds: Option<u32>,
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
    /// The values these arguments give the settings of the measure.
    pub fn give(&self, session: &mut Session) {
        session.give(BuildTimeSettings::TRIALS, self.trials);
        session.give(BuildTimeSettings::CARGO_COLOR, self.cargo_color);
        session.give(
            BuildTimeSettings::TRIAL_TIMEOUT_SECONDS,
            self.trial_timeout_seconds,
        );
    }

    /// The options of the measure these arguments ask for, with the settings `settings`
    /// resolved for the call; refused (2) what they ask and cannot be, before anything runs.
    pub fn options(&self, settings: &BuildTimeSettings) -> Result<Options> {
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
        let trials = usize::try_from(settings.trials)
            .ok()
            .and_then(NonZeroUsize::new)
            .ok_or_else(|| {
                Error::Usage(format!(
                    "`{TRIALS_ARGUMENT}` must be a whole number, at least 1: {} is not",
                    settings.trials
                ))
            })?;
        let log_read_chunk_bytes = NonZeroU64::new(u64::from(settings.log_read_chunk_bytes))
            .ok_or_else(|| {
                Error::Usage(
                    "`dev.build_time.log_read_chunk_bytes` must be at least 1 byte".to_owned(),
                )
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
            cargo_color: settings.cargo_color.color(),
            trial_timeout: NonZeroU64::new(u64::from(settings.trial_timeout_seconds)),
            seed,
            cargo_arguments: self.cargo_args.clone(),
            failed_log_lines: usize::try_from(settings.failed_log_lines).unwrap_or(usize::MAX),
            log_read_chunk_bytes,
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
    /// The number of timed builds, at least 1 (the setting `dev.build_time.trials`): the value
    /// of the project, or the default of the setting, when absent.
    #[reflect(unit = "count(trials)")]
    pub trials: Option<u32>,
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
    /// The color of the timed builds (`dev.build_time.cargo_color`).
    pub cargo_color: Option<ColorChoice>,
    /// The longest time of a timed build, 0 for none (`dev.build_time.trial_timeout_seconds`).
    #[reflect(unit = "s")]
    pub trial_timeout_seconds: Option<u32>,
    /// What prepares each tree of `fresh_tree`, untimed (fresh_tree only).
    #[reflect(path)]
    pub seed: Option<String>,
    /// More arguments for the measured `cargo build`.
    pub cargo_args: Vec<String>,
    /// The folder of the files of the series, outside what git sees, `<date>` standing for the
    /// date of the series (the setting `dev.build_time.results_dir`): the value of the project,
    /// or the default of the setting, under the root, when absent.
    #[reflect(path)]
    pub results_dir: Option<String>,
    /// A trial: no wait, a tree with changes and a compiler accepted; it proves the series
    /// runs, it is not a measure.
    pub trial: bool,
    /// The load the other programs may take, in percent of one core, or `auto`, the rule on
    /// the levels of cores read on the machine (`dev.bench.load_limit_percent`: 100 % for each
    /// logical core of every level but the fastest, 100 % on a machine of one level).
    pub load_limit_percent: Option<String>,
    /// The longest wait for a quiet machine (`dev.bench.wait_limit_seconds`).
    #[reflect(unit = "s")]
    pub wait_limit_seconds: Option<u32>,
    /// The pause between two looks at the load (`dev.bench.poll_seconds`).
    #[reflect(unit = "s")]
    pub poll_seconds: Option<u32>,
    /// Whether a compiler may run beside the measure (`dev.bench.allow_compilers`).
    pub allow_compilers: Option<bool>,
    /// The programs that compile (`dev.bench.compilers`).
    pub compilers: Option<Vec<String>>,
    /// The programs that are another bench (`dev.bench.tools`).
    pub tools: Option<Vec<String>>,
    /// The busiest programs written in the conditions (`dev.bench.listed_processes`).
    pub listed_processes: Option<u32>,
    /// The highest thermal pressure of a machine at rest (`dev.bench.thermal_pressure_limit`).
    pub thermal_pressure_limit: Option<u32>,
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
            load_limit_percent: None,
            wait_limit_seconds: None,
            poll_seconds: None,
            allow_compilers: None,
            compilers: None,
            tools: None,
            listed_processes: None,
            thermal_pressure_limit: None,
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

    /// The values these arguments give the settings of the series and of its machine side;
    /// refused (2) a load limit that is neither `auto` nor a whole number.
    pub fn session(&self) -> Result<Session> {
        let mut session = Session::new();
        self.measure().give(&mut session);
        session.give(BuildTimeSettings::RESULTS_DIR, self.results_dir.clone());
        match self.load_limit_percent.as_deref() {
            None => {}
            Some(bench_runner::DERIVED) => session.rule(BenchSettings::LOAD_LIMIT_PERCENT),
            Some(text) => session.give(
                BenchSettings::LOAD_LIMIT_PERCENT,
                Some(text.parse::<u32>().map_err(|_| {
                    Error::Usage(format!(
                        "`{}` is `{}` or a whole number of percent, at least 1: `{text}` is not",
                        bench_runner::LOAD_LIMIT.key,
                        bench_runner::DERIVED
                    ))
                })?),
            ),
        }
        session.give(BenchSettings::WAIT_LIMIT_SECONDS, self.wait_limit_seconds);
        session.give(BenchSettings::POLL_SECONDS, self.poll_seconds);
        session.give(BenchSettings::ALLOW_COMPILERS, self.allow_compilers);
        session.give(
            BenchSettings::COMPILERS,
            self.compilers.as_deref().map(SettingList::of),
        );
        session.give(
            BenchSettings::TOOLS,
            self.tools.as_deref().map(SettingList::of),
        );
        session.give(BenchSettings::LISTED_PROCESSES, self.listed_processes);
        session.give(
            BenchSettings::THERMAL_PRESSURE_LIMIT,
            self.thermal_pressure_limit,
        );
        Ok(session)
    }

    /// The series these arguments ask for, with the settings `resolved` for the call; refused
    /// (2) what they ask and cannot be.
    pub fn series(&self, resolved: &Resolved) -> Result<SeriesOptions> {
        let name = &self.name;
        if name.is_empty() || name.contains(std::path::is_separator) || name == "." || name == ".."
        {
            return Err(Error::Usage(format!(
                "`{NAME_ARGUMENT}` is a file name, without a separator: `{name}` is not"
            )));
        }
        let build_time: BuildTimeSettings = resolved.set();
        // The default folder is the root's, of a new date; a folder given, by the project or
        // the call, is the call's, as a path given always was.
        let results_dir = if resolved.is_default(BuildTimeSettings::RESULTS_DIR) {
            None
        } else {
            Some(path_of(
                crate::build_time::series::RESULTS_DIR_ARGUMENT,
                &build_time.results_dir,
            )?)
        };
        Ok(SeriesOptions {
            name: name.clone(),
            measure: self.measure().options(&build_time)?,
            results_dir,
            default_results: build_time.results_dir.clone(),
            trial: self.trial,
            machine: machine(resolved),
        })
    }
}

/// The settings of the machine side of a series, as their variables would hold them, by the
/// variable of each: every one the series reads, as the settings `resolved` for the call give
/// it; the load limit as the rule `auto` when the rule gives it, so that the machine side
/// derives it on the machine that runs the series and writes how it read the levels.
pub fn machine(resolved: &Resolved) -> Vec<(&'static str, String)> {
    let bench: BenchSettings = resolved.set();
    let list = |names: &SettingList<String>| {
        crate::settings::texts(names).join(bench_runner::LIST_SEPARATOR)
    };
    let value = |setting: &bench_runner::SettingName| -> String {
        if *setting == bench_runner::LOAD_LIMIT {
            if resolved.is_rule(BenchSettings::LOAD_LIMIT_PERCENT) {
                bench_runner::DERIVED.to_owned()
            } else {
                bench.load_limit_percent.to_string()
            }
        } else if *setting == bench_runner::WAIT_LIMIT {
            bench.wait_limit_seconds.to_string()
        } else if *setting == bench_runner::POLL {
            bench.poll_seconds.to_string()
        } else if *setting == bench_runner::COOLDOWN {
            bench.cooldown_seconds.to_string()
        } else if *setting == bench_runner::ALLOW_COMPILERS {
            if bench.allow_compilers {
                bench_runner::ALLOWED
            } else {
                bench_runner::NOT_ALLOWED
            }
            .to_owned()
        } else if *setting == bench_runner::COMPILERS {
            list(&bench.compilers)
        } else if *setting == bench_runner::TOOLS {
            list(&bench.tools)
        } else if *setting == bench_runner::LISTED {
            bench.listed_processes.to_string()
        } else {
            bench.thermal_pressure_limit.to_string()
        }
    };
    series_machine_settings()
        .map(|setting| (setting.variable, value(setting)))
        .collect()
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
    use crate::build_time::series::{self, Seat, SeriesOptions};
    use crate::build_time::{self, Progress};
    use crate::commands::{command_error, repository_root, start_directory, start_root};
    use crate::process;
    use crate::settings::{self, PROJECT_FILE_INVALID, Session};

    t3dd_base::error_code!(
        /// The measure failed: a build failed, or did other work than its measure allows.
        pub MEASURE_FAILED = "dev.build_time.measure_failed"
    );
    t3dd_base::error_code!(
        /// The series failed, or its result was set aside (`<name>.failed.json`).
        pub SERIES_FAILED = "dev.build_time.series_failed"
    );

    /// The series `args` ask for in the repository at `root`, its settings resolved: what the
    /// call and its dry run refuse alike.
    fn series_of(args: &SeriesArgs, root: &std::path::Path) -> Result<SeriesOptions, CommandError> {
        let session = args
            .session()
            .map_err(|error| command_error(&error, SERIES_FAILED))?;
        let resolved = settings::resolve(root, &session)?;
        args.series(&resolved)
            .map_err(|error| command_error(&error, SERIES_FAILED))
    }

    /// Measure how long the workspace takes to build, on a copy of it.
    ///
    /// `cold`: each trial from an empty build directory; `incremental`: after a one-line
    /// change in a leaf crate; `no_change`: when nothing changed; `fresh_tree`: the first
    /// build of a working tree just made, at a path of its own, after an untimed preparation
    /// its seed chooses. The working tree is never written. Answers the result
    /// `t3dd.build-time.v2` (median, extremes, every trial, provenance, the command that
    /// replays it); each trial is the event `dev.build_time.trial_done`.
    #[command(name = "dev.build_time.measure", effect = control, phase = immediate,
              scope = global, errors(MEASURE_FAILED, PROJECT_FILE_INVALID),
              example(args = r#"{"mode": "no_change", "trials": 1}"#))]
    pub fn measure(
        args: &MeasureArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<MeasureResult, CommandError> {
        let start = start_directory()?;
        let mut session = Session::new();
        args.give(&mut session);
        let resolved = settings::resolve(&repository_root(&start)?, &session)?;
        let options = args
            .options(&resolved.set())
            .map_err(|error| command_error(&error, MEASURE_FAILED))?;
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
        let mut session = Session::new();
        args.give(&mut session);
        let resolved = settings::resolve(&start_root()?, &session)?;
        let options = args
            .options(&resolved.set())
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
              scope = global, errors(SERIES_FAILED, PROJECT_FILE_INVALID),
              example(args = r#"{"name": "moteur-cold", "mode": "cold", "trial": true}"#))]
    pub fn run_series(
        args: &SeriesArgs,
        ctx: &mut PersistCtx<'_>,
    ) -> Result<SeriesResult, CommandError> {
        let start = start_directory()?;
        let root = repository_root(&start)?;
        let asked = series_of(args, &root)?;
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
        let asked = series_of(args, &start_root()?)?;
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
