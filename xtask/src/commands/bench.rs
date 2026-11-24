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

/// The command of the projects of `bench/`.
#[command_set]
pub mod commands {
    use std::io;
    use std::path::PathBuf;

    use t3dd_command::{CommandError, ControlCtx, HandlerResult, ObserveCtx, Plan};

    use super::{BenchCheckArgs, BenchCheckReport};
    use crate::bench_projects::{CHECK_TARGET, check as check_projects, chosen_projects};
    use crate::commands::events::{self, topics};
    use crate::commands::{command_error, repository_root, start_directory};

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
}
