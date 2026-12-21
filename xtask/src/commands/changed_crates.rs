//! `dev.changed_crates.list` (`crate::changed_crates`).

use t3dd_command::{command_args, command_result, command_set};

/// The arguments of `dev.changed_crates.list`.
#[command_args]
#[reflect(name = "dev.changed_crates_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangedCratesArgs {
    /// The commit the change is read from, any name git reads; when absent, the last commit
    /// `HEAD` shares with the branch of `dev.changed_crates.base_branch`.
    pub base: Option<String>,
    /// The branch the change is read from when `base` is absent (the setting
    /// `dev.changed_crates.base_branch`): the value of the project, or the default of the
    /// setting, when absent.
    pub base_branch: Option<String>,
}

/// The crates a change reaches.
#[command_result]
#[reflect(name = "dev.changed_crates", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangedCratesReport {
    /// The commit the change is read from.
    #[reflect(untrusted)]
    pub base: String,
    /// The files of the change, relative to the root of the repository.
    #[reflect(untrusted)]
    pub files: Vec<String>,
    /// Whether a file common to every crate changed: the check is the full one.
    pub everything: bool,
    /// Why every crate is reached, the file and its common path; empty when not.
    #[reflect(untrusted)]
    pub reason: String,
    /// The crates a file of the change lies under, or that read one.
    #[reflect(untrusted)]
    pub touched: Vec<String>,
    /// The crates touched and those that depend on one of them, tests included.
    #[reflect(untrusted)]
    pub crates: Vec<String>,
    /// The crates reached that have a library, whose documentation tests run.
    #[reflect(untrusted)]
    pub libraries: Vec<String>,
    /// The crates reached that build a program.
    #[reflect(untrusted)]
    pub programs: Vec<String>,
    /// The crates reached that have a bench target.
    #[reflect(untrusted)]
    pub benches: Vec<String>,
    /// The one argument of Cargo that turns on the features permitted on this system of the
    /// crates reached, `--features=…`; empty when there is none.
    #[reflect(untrusted)]
    pub features_argument: String,
    /// Whether a file of the change lies under a path of `dev.changed_crates.tooling_test_paths`:
    /// the tests of the tooling, which read the whole repository, run (the step `tooling-tests`).
    pub tooling_tests: bool,
    /// The lines of a shell `tools/check.sh` evaluates: one variable for each field, each value
    /// quoted for a shell.
    #[reflect(untrusted)]
    pub shell_exports: String,
}

/// Fixed (format): the scope `tools/check.sh` reads, when a common file changed.
const SCOPE_EVERYTHING: &str = "everything";

/// Fixed (format): the scope `tools/check.sh` reads, when the change reaches some crates.
const SCOPE_CRATES: &str = "crates";

/// Fixed (format): the scope `tools/check.sh` reads, when the change reaches no crate.
const SCOPE_NONE: &str = "none";

impl ChangedCratesReport {
    /// The lines of a shell of this report, which `tools/check.sh` evaluates: `changed_scope`,
    /// `changed_base`, `changed_reason`, then the lists, each name separated by a space, then
    /// `changed_tooling_tests`, `true` or `false`.
    fn shell_lines(&self) -> String {
        let scope = if self.everything {
            SCOPE_EVERYTHING
        } else if self.crates.is_empty() {
            SCOPE_NONE
        } else {
            SCOPE_CRATES
        };
        let words = |names: &[String]| bench_runner::quote(&names.join(" "));
        [
            format!("changed_scope={scope}"),
            format!("changed_base={}", bench_runner::quote(&self.base)),
            format!("changed_reason={}", bench_runner::quote(&self.reason)),
            format!("changed_crates={}", words(&self.crates)),
            format!("changed_libraries={}", words(&self.libraries)),
            format!("changed_programs={}", words(&self.programs)),
            format!("changed_benches={}", words(&self.benches)),
            format!(
                "changed_features={}",
                bench_runner::quote(&self.features_argument)
            ),
            format!("changed_tooling_tests={}", self.tooling_tests),
        ]
        .join("\n")
    }
}

/// The command of the check by change.
#[command_set]
pub mod commands {
    use t3dd_command::{CommandError, ControlCtx, ObserveCtx, Plan};

    use super::{ChangedCratesArgs, ChangedCratesReport};
    use crate::changed_crates::{
        Reach, base_commit, benches, changed_files, features_of, libraries, programs, reach,
        read_by_entries, runs_tooling_tests,
    };
    use crate::commands::{command_error, start_root};
    use crate::error::Result as ToolResult;
    use crate::features::{current_platform, features_argument, permitted_features};
    use crate::settings::{self, ChangedCratesSettings, PROJECT_FILE_INVALID, Session};
    use crate::workspace::Workspace;

    t3dd_base::error_code!(
        /// The change, or the crates it reaches, could not be read: the message says why.
        pub READ_FAILED = "dev.changed_crates.read_failed"
    );

    /// List the crates a change reaches, for the check by change.
    ///
    /// The change is every file that differs between the base and the working tree, files not
    /// yet added included; the base is `base`, or the last commit `HEAD` shares with
    /// `dev.changed_crates.base_branch`. A file under a path of `dev.changed_crates.common_paths`
    /// reaches every crate (`everything`). Otherwise a file touches the crate whose folder holds
    /// it, the crate an entry of `dev.changed_crates.read_by` names for its path, and the crate
    /// whose code names it by a literal path of `#[path]` or of `include!`, `include_str!` or
    /// `include_bytes!`; the crates reached are those touched and every crate that depends on
    /// one, tests included. A file under a path of `dev.changed_crates.tooling_test_paths` sets
    /// `tooling_tests`: the tests of the tooling run. Runs git and `cargo metadata`, and reads the
    /// Rust files of the members; changes nothing. Fails with `dev.changed_crates.read_failed`.
    #[command(name = "dev.changed_crates.list", effect = control, phase = immediate,
              scope = global, idempotent, errors(READ_FAILED, PROJECT_FILE_INVALID),
              example(args = r#"{"base": "develop"}"#))]
    pub fn list(
        args: &ChangedCratesArgs,
        _ctx: &mut ControlCtx<'_>,
    ) -> Result<ChangedCratesReport, CommandError> {
        let root = start_root()?;
        let held = held(&root, args)?;
        report(&root, args, &held).map_err(|error| command_error(&error, READ_FAILED))
    }

    /// The settings of a call.
    fn held(
        root: &std::path::Path,
        args: &ChangedCratesArgs,
    ) -> Result<ChangedCratesSettings, CommandError> {
        let mut session = Session::new();
        session.give(ChangedCratesSettings::BASE_BRANCH, args.base_branch.clone());
        Ok(settings::resolve(root, &session)?.set())
    }

    /// The report of the change of the repository at `root`.
    fn report(
        root: &std::path::Path,
        args: &ChangedCratesArgs,
        held: &ChangedCratesSettings,
    ) -> ToolResult<ChangedCratesReport> {
        let base = base_commit(root, args.base.as_deref(), &held.base_branch)?;
        let files = changed_files(root, &base)?;
        let workspace = Workspace::load(root)?;
        let read_by = read_by_entries(held, &workspace)?;
        let common = settings::texts(&held.common_paths);
        let mut report = ChangedCratesReport {
            base,
            ..ChangedCratesReport::default()
        };
        match reach(&workspace, &files, &common, &read_by)? {
            Reach::Everything { file, common } => {
                report.everything = true;
                report.reason = format!(
                    "`{file}` lies under `{common}`, common to every crate \
                     (dev.changed_crates.common_paths)"
                );
            }
            Reach::Crates { touched, reached } => {
                let permitted = permitted_features(root, current_platform()?)?;
                report.features_argument = features_argument(&features_of(&permitted, &reached));
                report.libraries = libraries(&workspace, &reached);
                report.programs = programs(&workspace, &reached);
                report.benches = benches(&workspace, &reached);
                report.touched = touched;
                report.crates = reached;
            }
        }
        report.tooling_tests =
            runs_tooling_tests(&files, &settings::texts(&held.tooling_test_paths));
        report.files = files;
        report.shell_exports = report.shell_lines();
        Ok(report)
    }

    /// What `dev.changed_crates.list` would do.
    #[plan]
    pub fn list_plan(
        args: &ChangedCratesArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let root = start_root()?;
        let held = held(&root, args)?;
        let base = args
            .base
            .clone()
            .unwrap_or_else(|| format!("the last commit HEAD shares with {}", held.base_branch));
        Ok(Plan {
            summary: format!(
                "reads with git the files that differ from {base}, and with `cargo metadata` the \
                 crates they reach; changes nothing"
            ),
            ..Plan::default()
        })
    }
}
