//! `dev.build_time.measure` and `dev.build_time.run_series` (`crate::build_time`).

use std::io;
use std::path::PathBuf;

use t3dd_command::{InvocationId, Registry, command_args, command_result, command_set};

use crate::build_time::series::{NAME_ARGUMENT, SeriesOptions, series_machine_settings};
use crate::build_time::{
    ALLOW_DEPENDENTS_ARGUMENT, CARGO_ARGS_ARGUMENT, CargoColor, DEFAULT_PROFILE, MODE_ARGUMENT,
    MODIFIED_CRATE_ARGUMENT, Measure, Options, PROFILE_ARGUMENT, Progress, ProgressEvent,
    SEED_ARGUMENT, Seed, TARGET_DIRECTORY_OPTION, silences_cargo,
};
use crate::commands::events::{self, topics};
use crate::error::{Error, Result};
use crate::provenance::HOME_LABEL;
use crate::settings::{BuildTimeSettings, MachineWaitArgs, MachineWatchArgs, Resolved, Session};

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
    /// The number of timed builds (the setting `dev.build_time.trials`): the value
    /// of the project, or the default of the setting, when absent.
    #[reflect(unit = "count(trials)")]
    pub trials: Option<u32>,
    /// The Cargo profile of the measured build.
    pub profile: String,
    /// The crate changed before each incremental trial (incremental only); when absent, the
    /// leaf on top of the graph of the workspace, read at each measure (a default member no
    /// member depends on, the one that depends on the most members).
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
pub(crate) fn path_of(argument: &str, value: &str) -> Result<PathBuf> {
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
    /// An incremental measure that names no crate modifies the leaf on top of the graph of the
    /// workspace it measures, which it reads itself ([`crate::build_time::default_modified_crate`]).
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
        refuse_empty_or_home(PROFILE_ARGUMENT, &self.profile)?;
        match &self.modified_crate {
            Some(name) => refuse_empty_or_home(MODIFIED_CRATE_ARGUMENT, name)?,
            // Arguments for the build choose what it builds, which the leaf of a plain build may
            // not be: refused from the arguments alone, by the call and its dry run alike.
            None if measure == Measure::Incremental && !self.cargo_args.is_empty() => {
                return Err(Error::Usage(format!(
                    "the measured build is given arguments ({}): name the crate to modify with \
                     the argument {MODIFIED_CRATE_ARGUMENT}, as the leaf on top of the crate \
                     graph is read for a plain `cargo build` only",
                    self.cargo_args.join(" ")
                )));
            }
            None => {}
        }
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
        if let Some(target) = self.cargo_args.iter().find(|argument| {
            argument
                .strip_prefix(TARGET_DIRECTORY_OPTION)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('='))
        }) {
            return Err(Error::Usage(format!(
                "`{target}` in `{CARGO_ARGS_ARGUMENT}` is set by the measure, which empties the \
                 directory it builds in: name another one with `{}`",
                crate::build_time::BUILD_DIR_ARGUMENT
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
        let build_directory = self
            .build_dir
            .as_deref()
            .map(|directory| path_of(crate::build_time::BUILD_DIR_ARGUMENT, directory))
            .transpose()?;
        let from_settings = settings.measure_options(measure)?;
        Ok(Options {
            profile: self.profile.clone(),
            modified_crate: self.modified_crate.clone(),
            allow_dependents: self.allow_dependents,
            build_directory,
            keep_build_directory: self.keep_build_dir,
            seed,
            cargo_arguments: self.cargo_args.clone(),
            ..from_settings
        })
    }
}

/// Whether `name` names a file of the folder it is written in, and never one elsewhere: under Windows,
/// when `windows` says so, `C:x` is a file of another disk, and `x:y` a hidden part of the file `x`.
fn is_file_name(name: &str, windows: bool) -> bool {
    !(name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(|c| bench_runner::is_separator(c, windows) || (windows && c == ':')))
}

/// The arguments of `dev.build_time.run_series`: its name, those of its measure, its folder of
/// results, whether it is a trial, and the settings of the machine side, each named by its key
/// (`dev.bench.<key>`) and taking the default of the setting when absent.
#[command_args]
#[reflect(name = "dev.build_time_series_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeriesArgs {
    /// The name of the series: the name of its files, without a separator; required.
    pub name: String,
    /// The arguments of its measure, their fields among those of the series.
    #[reflect(flatten)]
    pub measure: MeasureArgs,
    /// The folder of the files of the series, outside what git sees, `<date>` standing for the
    /// date of the series (the setting `dev.build_time.results_dir`), relative to the folder of
    /// the call: the value of the project, or the default of the setting, relative to the root,
    /// when absent.
    #[reflect(path)]
    pub results_dir: Option<String>,
    /// A trial: no wait, a tree with changes and a compiler accepted; it proves the series
    /// runs, it is not a measure.
    pub trial: bool,
    /// The wait for a quiet machine.
    #[reflect(flatten)]
    pub wait: MachineWaitArgs,
    /// What the machine side watches beside the measure.
    #[reflect(flatten)]
    pub watch: MachineWatchArgs,
}

impl SeriesArgs {
    /// The values these arguments give the settings of the series and of its machine side;
    /// refused (2) a load limit that is neither `auto` nor a whole number.
    pub fn session(&self) -> Result<Session> {
        let mut session = Session::new();
        self.measure.give(&mut session);
        session.give(BuildTimeSettings::RESULTS_DIR, self.results_dir.clone());
        self.wait.give(&mut session)?;
        self.watch.give(&mut session);
        Ok(session)
    }

    /// The series these arguments ask for, with the settings `resolved` for the call; refused
    /// (2) what they ask and cannot be.
    pub fn series(&self, resolved: &Resolved) -> Result<SeriesOptions> {
        let name = &self.name;
        if !is_file_name(name, cfg!(windows)) {
            return Err(Error::Usage(format!(
                "`{NAME_ARGUMENT}` is a file name, without a separator{}: `{name}` is not",
                if cfg!(windows) { " nor a `:`" } else { "" }
            )));
        }
        let build_time: BuildTimeSettings = resolved.set();
        // A folder the call gives is the call's, as a path given always was; that of the project
        // or the default is the root's, as the setting says.
        if !resolved.is_default(BuildTimeSettings::RESULTS_DIR) {
            refuse_empty_or_home(
                crate::build_time::series::RESULTS_DIR_ARGUMENT,
                &build_time.results_dir,
            )?;
        }
        Ok(SeriesOptions {
            name: name.clone(),
            measure: self.measure.options(&build_time)?,
            results_dir: build_time.results_dir.clone(),
            results_dir_given: self.results_dir.is_some(),
            trial: self.trial,
            machine: crate::settings::machine_values(resolved, series_machine_settings())?,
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
            options
                .modified_crate
                .as_deref()
                .unwrap_or("the leaf on top of the crate graph, read by the measure"),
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

/// Runs `run` with the progress of a measure: its lines on the standard error, its events
/// announced to the callers of `invocation`.
fn with_progress<R>(
    registry: &Registry,
    invocation: InvocationId,
    run: impl FnOnce(&mut Progress<'_>) -> R,
) -> R {
    let mut lines = io::stderr();
    let mut events = |event| announce(registry, invocation, event);
    run(&mut Progress {
        lines: &mut lines,
        events: &mut events,
    })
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
    use t3dd_command::{CommandError, ControlCtx, ObserveCtx, PersistCtx, Plan};

    use super::{
        MeasureArgs, MeasureResult, SeriesArgs, SeriesResult, measure_summary, with_progress,
    };
    use crate::build_time;
    use crate::build_time::series::{self, SeriesOptions};
    use crate::commands::{
        command_error, repository_root, start_directory, start_root, surroundings,
    };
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
    /// A variable of the machine side the series reads, set in the environment (`is_set` says
    /// whether one is), is refused first.
    pub(crate) fn series_of(
        args: &SeriesArgs,
        root: &std::path::Path,
        is_set: &dyn Fn(&str) -> bool,
    ) -> Result<SeriesOptions, CommandError> {
        settings::refuse_machine_variables(
            series::series_machine_settings(),
            series::SERIES_COMMAND,
            is_set,
        )
        .map_err(|error| command_error(&error, SERIES_FAILED))?;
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
    /// its seed chooses. The working tree is never written. Holds the lock of the machine:
    /// another measure, series or bench refuses it (`unavailable`, `machine_locked`). Answers the result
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
        let result = with_progress(registry, invocation, |progress| {
            build_time::run_alone(&options, &start, &surroundings(), progress)
        })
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
        let around = surroundings();
        let asked = series_of(args, &root, &around.is_set)?;
        let site = ctx.site();
        let invocation = site.invocation();
        let registry = site.registry();
        let written = with_progress(registry, invocation, |progress| {
            series::run(&asked, &start, &root, &around, progress)
        })
        .map_err(|error| command_error(&error, SERIES_FAILED))?;
        Ok(SeriesResult {
            result: series::shown_result(&written, &root),
        })
    }

    /// What `dev.build_time.run_series` would do.
    #[plan]
    pub fn run_series_plan(args: &SeriesArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let asked = series_of(args, &start_root()?, &surroundings().is_set)?;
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

#[cfg(test)]
mod tests {
    /// A series names its files in its folder alone. Fault: `C:x` taken for a name under Windows,
    /// where its files go to another disk.
    #[test]
    fn a_series_names_no_file_of_another_folder() {
        for (name, unix, windows) in [
            ("build-time.cold", true, true),
            ("", false, false),
            ("..", false, false),
            ("../x", false, false),
            ("..\\x", true, false),
            ("C:x", true, false),
            ("x:y", true, false),
            ("\\\\host\\x", true, false),
        ] {
            assert_eq!(super::is_file_name(name, false), unix, "{name}");
            assert_eq!(super::is_file_name(name, true), windows, "{name}");
        }
    }
}
