//! `dev.crate_graph.check`: the rules the crates of the workspace keep between them
//! (`crate::crate_graph`).

use t3dd_command::{command_result, command_set};

use crate::crate_graph::{Report, Settings, Violation, verify_at};

/// One rule the workspace breaks.
#[command_result]
#[reflect(name = "dev.crate_graph_violation", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViolationEntry {
    /// Its stable identifier (`docs/manual/workspace-tools.md`).
    #[reflect(trusted)]
    pub kind: String,
    /// What is wrong, for a person.
    #[reflect(untrusted)]
    pub message: String,
    /// Its fields, a JSON object whose members its identifier fixes.
    #[reflect(untrusted)]
    pub fields: String,
}

/// What `dev.crate_graph.check` found.
#[command_result]
#[reflect(name = "dev.crate_graph_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CrateGraphReport {
    /// The members of the workspace.
    pub members: u32,
    /// Those that are layered crates of the engine.
    pub engine_crates: u32,
    /// The dependencies members declare on one another.
    pub dependencies: u32,
    /// The games whose graph was read.
    #[reflect(untrusted)]
    pub games_checked: Vec<String>,
    /// The games the settings name that are not in the workspace.
    #[reflect(untrusted)]
    pub games_absent: Vec<String>,
    /// Whether the workspace keeps every rule.
    pub passed: bool,
    /// Every rule it breaks.
    pub violations: Vec<ViolationEntry>,
}

impl CrateGraphReport {
    /// The report of `report`.
    fn of(report: Report) -> Self {
        let count = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
        Self {
            members: count(report.members),
            engine_crates: count(report.engine_crates),
            dependencies: count(report.dependencies),
            games_checked: report.games_checked,
            games_absent: report.games_absent,
            passed: report.violations.is_empty(),
            violations: report.violations.iter().map(entry).collect(),
        }
    }
}

/// The entry of one violation.
fn entry(violation: &Violation) -> ViolationEntry {
    ViolationEntry {
        kind: violation.identifier().to_owned(),
        message: violation.to_string(),
        fields: violation.fields().to_string(),
    }
}

/// The command of the crate graph.
#[command_set]
pub mod commands {
    use t3dd_command::{CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan};

    use super::{CrateGraphReport, Settings, verify_at};
    use crate::commands::{command_error, repository_root, start_directory};
    use crate::settings::{self, CrateGraphSettings, PROJECT_FILE_INVALID, Session};

    t3dd_base::error_code!(
        /// The workspace breaks a rule of the crate graph: the result lists each violation.
        pub VIOLATIONS = "dev.crate_graph.violations"
    );
    t3dd_base::error_code!(
        /// The check could not read the workspace.
        pub CHECK_FAILED = "dev.crate_graph.check_failed"
    );

    /// Check the rules the crates of the workspace keep between them.
    ///
    /// Layers without cycles, nothing taken from a path where no member lives, what the
    /// manifests declare about modules and the foundation (a domain has one owner, a reserved
    /// domain is its module's), features tied to platforms, refused and reserved dependencies,
    /// the citation of each entry of `[workspace.dependencies]` by a design, the graph of each
    /// game, the `paths` key of the configuration of Cargo, one stable compiler. Runs
    /// `cargo metadata`. Fails with `dev.crate_graph.violations` when a rule is broken, the
    /// violations in the result, each with its stable identifier and its fields.
    #[command(name = "dev.crate_graph.check", effect = control, phase = immediate,
              scope = global, idempotent, errors(VIOLATIONS, CHECK_FAILED, PROJECT_FILE_INVALID),
              example(args = "{}"))]
    pub fn check(
        _args: &NoArgs,
        result: &mut CrateGraphReport,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        // The settings of the check: no session source, so that a merge never passes through
        // a value typed for one call (docs/design/workspace.md, §15.2).
        let start = start_directory()?;
        let held: CrateGraphSettings =
            settings::resolve(&repository_root(&start)?, &Session::new())?.set();
        let settings = Settings {
            game_workspaces: settings::texts(&held.game_workspaces)
                .into_iter()
                .map(std::path::PathBuf::from)
                .collect(),
        };
        let report =
            verify_at(&start, &settings).map_err(|error| command_error(&error, CHECK_FAILED))?;
        *result = CrateGraphReport::of(report);
        if result.passed {
            Ok(t3dd_command::Applied::Done)
        } else {
            Err(CommandError::new(
                VIOLATIONS,
                t3dd_base::message!("the workspace breaks a rule of the crate graph"; hint = "the result lists each violation"),
            ))
        }
    }

    /// What `dev.crate_graph.check` would do.
    #[plan]
    pub fn check_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "reads the workspace with `cargo metadata` and checks its rules; changes \
                      nothing"
                .to_owned(),
            ..Plan::default()
        })
    }
}
