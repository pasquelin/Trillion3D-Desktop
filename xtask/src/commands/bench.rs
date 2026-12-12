//! `dev.bench.check` (`crate::bench_projects`) and `dev.bench.run` (`crate::bench_run`).

use std::num::NonZeroUsize;
use std::path::Path;
use std::time::Duration;

use t3dd_command::{command_args, command_result, command_set};

use crate::bench_projects::Report;
use crate::bench_run::{Asked, OUTPUT_ARGUMENT, RUN_COMMAND};
use crate::error::Result;
use crate::settings::{self, MachineGiven, Session};

/// The arguments of `dev.bench.check`.
#[command_args]
#[reflect(name = "dev.bench_check_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BenchCheckArgs {
    /// The projects to check, folders relative to where the tool runs; every project of
    /// `bench/` when empty.
    #[reflect(path)]
    pub projects: Vec<String>,
}

/// A project not verified, or failed, with why.
#[command_result]
#[reflect(name = "dev.bench_project", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectEntry {
    /// The project, relative to the root of the repository.
    #[reflect(untrusted)]
    pub project: String,
    /// Why.
    #[reflect(untrusted)]
    pub reason: String,
}

/// What `dev.bench.check` found.
#[command_result]
#[reflect(name = "dev.bench_check", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BenchCheckReport {
    /// The projects verified.
    #[reflect(untrusted)]
    pub verified: Vec<String>,
    /// The projects not verified: a link the maintainer leaves out is missing.
    pub unverified: Vec<ProjectEntry>,
    /// The projects that failed.
    pub failed: Vec<ProjectEntry>,
}

impl BenchCheckReport {
    /// The report of `report`.
    fn of(report: Report) -> Self {
        let entries = |list: Vec<(String, String)>| {
            list.into_iter()
                .map(|(project, reason)| ProjectEntry { project, reason })
                .collect()
        };
        Self {
            verified: report.verified,
            unverified: entries(report.unverified),
            failed: entries(report.failed),
        }
    }
}

/// The arguments of `dev.bench.run`: the bench, whether it is a trial, the file of its result,
/// and the settings of its machine side, each named by its key (`dev.bench.<key>`) and taking
/// the value of the project, or the default of the setting, when absent.
#[command_args]
#[reflect(name = "dev.bench_run_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BenchRunArgs {
    /// The bench: the name of its folder under `bench/`, whose program runs through the machine
    /// side of the benches; required.
    pub bench: String,
    /// A trial: no pause nor wait, a tree with changes and a compiler accepted; it proves the
    /// bench runs, it is not a measure.
    pub trial: bool,
    /// The file of the result, relative to the folder of the call; the bench's own when absent
    /// (a trial writes under `bench/resultats/brut/`).
    #[reflect(path)]
    pub output: Option<String>,
    /// Variables of the bench's own, `NAME=value` each (the revision a bench measures, the part
    /// it runs: its fiche names them); never a `T3DD_BENCH_*` variable, which is a setting with
    /// its argument, nor a value with a line break.
    pub variables: Vec<String>,
    /// The load the other programs may take, in percent of one core, or `auto`, the rule on
    /// the levels of cores read on the machine (`dev.bench.load_limit_percent`).
    pub load_limit_percent: Option<String>,
    /// The longest wait for a quiet machine (`dev.bench.wait_limit_seconds`).
    #[reflect(unit = "s")]
    pub wait_limit_seconds: Option<u32>,
    /// The pause between two looks at the load (`dev.bench.poll_seconds`).
    #[reflect(unit = "s")]
    pub poll_seconds: Option<u32>,
    /// The pause for the chip to cool after the builds of the bench
    /// (`dev.bench.cooldown_seconds`).
    #[reflect(unit = "s")]
    pub cooldown_seconds: Option<u32>,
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
    /// How close, in percent, a value read for a core must be to the greatest of a level to be
    /// of it (`dev.bench.same_level_percent`).
    #[reflect(unit = "percent")]
    pub same_level_percent: Option<u32>,
    /// The changes of the clock the bench reads for its step (`dev.bench.clock_step_changes`).
    #[reflect(unit = "count(changes)")]
    pub clock_step_changes: Option<u32>,
    /// The factor of the noise rule, in thousandths of the larger interquartile range
    /// (`dev.bench.noise_iqr_permille`).
    #[reflect(unit = "count(thousandths)")]
    pub noise_iqr_permille: Option<u32>,
}

impl BenchRunArgs {
    /// The values these arguments give the settings of the machine side; refused (2) a load
    /// limit that is neither `auto` nor a whole number.
    fn session(&self) -> Result<Session> {
        let mut session = Session::new();
        MachineGiven {
            load_limit_percent: self.load_limit_percent.as_deref(),
            wait_limit_seconds: self.wait_limit_seconds,
            poll_seconds: self.poll_seconds,
            cooldown_seconds: self.cooldown_seconds,
            allow_compilers: self.allow_compilers,
            compilers: self.compilers.as_deref(),
            tools: self.tools.as_deref(),
            listed_processes: self.listed_processes,
            thermal_pressure_limit: self.thermal_pressure_limit,
            same_level_percent: self.same_level_percent,
            clock_step_changes: self.clock_step_changes,
            noise_iqr_permille: self.noise_iqr_permille,
        }
        .give(&mut session)?;
        Ok(session)
    }

    /// The run these arguments ask for, with the settings `resolved` for the call: every setting
    /// of the machine side as its variable holds it, the variables of the bench's own, the lines
    /// a run keeps of what was said (`dev.build_time.failed_log_lines`, at least one); refused (2)
    /// an empty output, one that holds the label of the home directory, and a variable
    /// [`crate::bench_run::given_variables`] refuses.
    fn asked(&self, resolved: &settings::Resolved) -> Result<Asked> {
        let output = self
            .output
            .as_deref()
            .map(|output| crate::commands::build_time::path_of(OUTPUT_ARGUMENT, output))
            .transpose()?;
        let build_time: settings::BuildTimeSettings = resolved.set();
        let bench: settings::BenchSettings = resolved.set();
        Ok(Asked {
            bench: self.bench.clone(),
            trial: self.trial,
            output,
            machine: settings::machine_values(resolved, bench_runner::SETTINGS)?,
            variables: crate::bench_run::given_variables(&self.variables)?,
            kept_lines: NonZeroUsize::new(build_time.shown_log_lines())
                .unwrap_or(NonZeroUsize::MIN),
            end: crate::process::EndOfReading {
                look_every: Duration::from_millis(u64::from(bench.end_look_ms)),
                after_end: Duration::from_millis(u64::from(bench.read_after_end_ms)),
                mark_wait: Duration::from_millis(u64::from(bench.end_mark_wait_ms)),
            },
        })
    }
}

/// The run `args` ask for in the repository at `root`, its settings resolved: what the call and
/// its dry run refuse alike, a variable of the machine side set in the environment (`is_set`
/// says whether one is) first.
pub(super) fn asked_of(
    args: &BenchRunArgs,
    root: &Path,
    is_set: &dyn Fn(&str) -> bool,
) -> std::result::Result<Asked, t3dd_command::CommandError> {
    let failed = |error| crate::commands::command_error(&error, commands::RUN_FAILED);
    settings::refuse_machine_variables(bench_runner::SETTINGS, RUN_COMMAND, is_set)
        .map_err(failed)?;
    let session = args.session().map_err(failed)?;
    let resolved = settings::resolve(root, &session)?;
    args.asked(&resolved).map_err(failed)
}

/// The result of `dev.bench.run`.
#[command_result]
#[reflect(name = "dev.bench_run", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BenchRunResult {
    /// The line the bench was run with, from the root of the repository, to be replayed: its
    /// variables, then Cargo and its words, the personal paths of the variables hidden, the file
    /// of the result written from `"$HOME"` when it is under the home directory.
    #[reflect(untrusted)]
    pub command: String,
    /// The file of the result the bench wrote, as its last line names it: a shell word, written as
    /// a replayed command writes it (from the root of the repository when it lies under it, from
    /// `"$HOME"` under the home directory, through the variable of the temporary folder under it,
    /// otherwise absolute, its personal paths hidden, quoted); empty when no line names one.
    #[reflect(untrusted)]
    pub result: String,
    /// Whether the end of what the bench wrote was not seen within
    /// `dev.bench.end_mark_wait_ms`: its last lines may be missing, which the progress stream
    /// says too.
    pub mark_missed: bool,
}

/// The command of the projects of `bench/`.
#[command_set]
pub mod commands {
    use std::io;
    use std::path::PathBuf;

    use t3dd_command::{CommandError, ControlCtx, HandlerResult, ObserveCtx, PersistCtx, Plan};

    use super::{BenchCheckArgs, BenchCheckReport, BenchRunArgs, BenchRunResult, asked_of};
    use crate::bench_projects::{CHECK_TARGET, check as check_projects, chosen_projects};
    use crate::bench_run::{self, RunEvent};
    use crate::commands::events::{self, topics};
    use crate::commands::{command_error, repository_root, start_directory, surroundings};
    use crate::settings::PROJECT_FILE_INVALID;

    t3dd_base::error_code!(
        /// A project of `bench/` failed: the result says which, and what failed.
        pub PROJECTS_FAILED = "dev.bench.projects_failed"
    );
    t3dd_base::error_code!(
        /// The bench run failed, or set its result aside: what it said is on the error stream.
        pub RUN_FAILED = "dev.bench.run_failed"
    );

    /// Check the projects of `bench/`, outside the workspace.
    ///
    /// For each: its format, the lints its manifest declares, its lints, its tests, its
    /// licences. A project that lacks its link to the maths library of Trillion3D is not
    /// verified, and does not fail the check. Each project checked is the event
    /// `dev.bench.project_done`. Fails with `dev.bench.projects_failed` when a project fails.
    /// Run on the machine of the maintainer, never by the CI.
    #[command(name = "dev.bench.check", effect = control, phase = immediate, scope = global,
              idempotent, errors(PROJECTS_FAILED),
              example(args = r#"{"projects": ["bench/prep-maths"]}"#))]
    pub fn check(
        args: &BenchCheckArgs,
        result: &mut BenchCheckReport,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let invocation = ctx.site().invocation();
        let registry = ctx.registry();
        let named: Vec<PathBuf> = args.projects.iter().map(PathBuf::from).collect();
        let start = start_directory()?;
        let root = repository_root(&start)?;
        let report = check_projects(
            &root,
            &start,
            &named,
            &mut io::stderr(),
            &mut |rank, total, verdict| {
                events::announce(
                    registry,
                    invocation,
                    &topics::PROJECT_DONE,
                    [events::word(rank), events::word(total), verdict.code()],
                );
            },
        )
        .map_err(|error| command_error(&error, PROJECTS_FAILED))?;
        let outcome = report.outcome();
        *result = BenchCheckReport::of(report);
        outcome
            .map(|()| t3dd_command::Applied::Done)
            .map_err(|error| command_error(&error, PROJECTS_FAILED))
    }

    /// What `dev.bench.check` would do.
    #[plan]
    pub fn check_plan(args: &BenchCheckArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        // The projects as the call chooses them: a folder that is not a project refused.
        let named: Vec<PathBuf> = args.projects.iter().map(PathBuf::from).collect();
        let start = start_directory()?;
        let root = repository_root(&start)?;
        let projects = chosen_projects(&root, &start, &named)
            .map_err(|error| command_error(&error, PROJECTS_FAILED))?;
        let shown: Vec<String> = projects
            .iter()
            .map(|project| project.display().to_string())
            .collect();
        Ok(Plan {
            summary: format!(
                "checks {} (format, lints, tests, licences); builds under {CHECK_TARGET}",
                shown.join(", ")
            ),
            ..Plan::default()
        })
    }

    /// Run a bench of `bench/` with the settings of its machine side resolved.
    ///
    /// Gives the bench every setting `dev.bench.*` by its variable (`T3DD_BENCH_*`), as the
    /// default, the project file and the call resolve it, and refuses one set in the environment.
    /// Refuses (`machine_locked`) when another bench holds the machine, before anything is
    /// built. Builds and runs the bench from the root (`cargo run --locked`, under
    /// `target/bench/<name>`), which takes the machine, waits for it to be quiet and writes its
    /// result, never over a file; answers with its exit status. A refusal of the bench answers
    /// `unavailable` with its reason (`machine_locked`, `compiler_running`, `tree_changed`,
    /// `result_exists`, `trial_in_results`, `load_unreadable`).
    #[command(name = "dev.bench.run", effect = persist, phase = immediate, scope = global,
              errors(RUN_FAILED, PROJECT_FILE_INVALID),
              example(args = r#"{"bench": "prep-pistes", "trial": true}"#))]
    pub fn run(
        args: &BenchRunArgs,
        ctx: &mut PersistCtx<'_>,
    ) -> Result<BenchRunResult, CommandError> {
        let start = start_directory()?;
        let root = repository_root(&start)?;
        let around = surroundings();
        let asked = asked_of(args, &root, &around.is_set)?;
        let invocation = ctx.site().invocation();
        let registry = ctx.site().registry();
        let mut announce = |event| match event {
            RunEvent::Started { trial } => events::announce(
                registry,
                invocation,
                &topics::BENCH_STARTED,
                [u64::from(trial)],
            ),
            RunEvent::Ended(ending) => {
                events::announce(registry, invocation, &topics::BENCH_ENDED, [ending.word()])
            }
        };
        let ran = bench_run::run(
            &asked,
            &start,
            &root,
            &around,
            &mut io::stderr(),
            &mut announce,
        )
        .map_err(|error| command_error(&error, RUN_FAILED))?;
        Ok(BenchRunResult {
            command: ran.line,
            result: ran.result.unwrap_or_default(),
            mark_missed: ran.mark_missed,
        })
    }

    /// What `dev.bench.run` would do.
    #[plan]
    pub fn run_plan(args: &BenchRunArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let start = start_directory()?;
        let root = repository_root(&start)?;
        let asked = asked_of(args, &root, &surroundings().is_set)?;
        let launch = bench_run::launch(&asked, &start, &root)
            .map_err(|error| command_error(&error, RUN_FAILED))?;
        let place = bench_run::result_place(&asked, &launch);
        let what = if asked.trial {
            "as a trial, which is not a measure: it holds the machine, neither pauses nor waits, \
             and writes"
        } else {
            "which holds the machine, pauses, waits for it to be quiet, measures and writes"
        };
        Ok(Plan {
            summary: format!(
                "builds and runs the bench {} {what} {place}: {}",
                asked.bench,
                launch.line()
            ),
            changes: vec![format!("{place}: a new file, never one written over")],
            ..Plan::default()
        })
    }
}
