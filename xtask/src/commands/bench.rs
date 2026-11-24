//! `dev.bench.check` (`crate::bench_projects`).

use t3dd_command::{command_args, command_result, command_set};

use crate::bench_projects::Report;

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
    fn of(report: &Report) -> Self {
        let entries = |list: &[(String, String)]| {
            list.iter()
                .map(|(project, reason)| ProjectEntry {
                    project: project.clone(),
                    reason: reason.clone(),
                })
                .collect()
        };
        Self {
            verified: report.verified.clone(),
            unverified: entries(&report.unverified),
            failed: entries(&report.failed),
        }
    }
}

/// The command of the projects of `bench/`.
#[command_set]
pub mod commands {
    use std::io;
    use std::path::PathBuf;

    use t3dd_command::{CommandError, ControlCtx, HandlerResult, ObserveCtx, Plan};

    use super::{BenchCheckArgs, BenchCheckReport};
    use crate::bench_projects::check as check_projects;
    use crate::commands::events::{self, topics};
    use crate::commands::{command_error, start_directory};
    use crate::process;

    t3dd_base::error_code!(
        /// A project of `bench/` failed: the result says which, and what failed.
        pub PROJECTS_FAILED = "dev.bench.projects_failed"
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
        let report = start_directory()
            .and_then(|start| {
                let root = process::repository_root(&start)?;
                check_projects(
                    &root,
                    &start,
                    &named,
                    &mut io::stderr(),
                    &mut |rank, total, verdict| {
                        let count = |number: usize| u64::try_from(number).unwrap_or(u64::MAX);
                        events::announce(
                            registry,
                            invocation,
                            &topics::PROJECT_DONE,
                            [count(rank), count(total), verdict.code()],
                        );
                    },
                )
            })
            .map_err(|error| command_error(&error, PROJECTS_FAILED))?;
        *result = BenchCheckReport::of(&report);
        report
            .outcome()
            .map(|()| t3dd_command::Applied::Done)
            .map_err(|error| command_error(&error, PROJECTS_FAILED))
    }

    /// What `dev.bench.check` would do.
    #[plan]
    pub fn check_plan(args: &BenchCheckArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: if args.projects.is_empty() {
                "checks every project of bench/ (format, lints, tests, licences); builds under \
                 target/bench/check"
                    .to_owned()
            } else {
                format!(
                    "checks {} (format, lints, tests, licences); builds under target/bench/check",
                    args.projects.join(", ")
                )
            },
            ..Plan::default()
        })
    }
}
