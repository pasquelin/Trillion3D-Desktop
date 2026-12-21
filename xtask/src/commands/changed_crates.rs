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

/// The crates a change concerns.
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
    /// Why the full check is needed before develop, a file common to every crate and its common
    /// path; empty when no such file changed.
    #[reflect(untrusted)]
    pub full_check_reason: String,
    /// Whether the change holds documents alone: it compiles nothing, and no crate is listed.
    pub documents_alone: bool,
    /// The crates a file of the change lies under, or that compile or read one: they are tested.
    #[reflect(untrusted)]
    pub touched: Vec<String>,
    /// The crates touched that have a library, whose documentation tests run.
    #[reflect(untrusted)]
    pub touched_libraries: Vec<String>,
    /// The one argument of Cargo that turns on the features permitted on this system of the
    /// crates touched, `--features=…`; empty when there is none.
    #[reflect(untrusted)]
    pub touched_features_argument: String,
    /// The crates touched and those that depend on one whose build the change enters, tests
    /// included: they are compiled.
    #[reflect(untrusted)]
    pub reached: Vec<String>,
    /// The same argument for the crates reached.
    #[reflect(untrusted)]
    pub reached_features_argument: String,
    /// The lines of a shell `tools/check.sh` evaluates: one variable for each field, each value
    /// quoted for a shell.
    #[reflect(untrusted)]
    pub shell_exports: String,
}

/// Fixed (format): the scope `tools/check.sh` reads, when the change touches some crates.
const SCOPE_CRATES: &str = "crates";

/// Fixed (format): the scope `tools/check.sh` reads, when the change holds documents alone.
const SCOPE_DOCUMENTS: &str = "documents";

/// Fixed (format): the scope `tools/check.sh` reads, when the change touches no crate.
const SCOPE_NONE: &str = "none";

impl ChangedCratesReport {
    /// The lines of a shell of this report, which `tools/check.sh` evaluates: `lot_scope`,
    /// `lot_base`, `full_check_reason`, then the lists, each name separated by a space, and the
    /// arguments of their features.
    fn shell_lines(&self) -> String {
        let scope = if self.documents_alone {
            SCOPE_DOCUMENTS
        } else if self.touched.is_empty() {
            SCOPE_NONE
        } else {
            SCOPE_CRATES
        };
        let words = |names: &[String]| bench_runner::quote(&names.join(" "));
        [
            format!("lot_scope={scope}"),
            format!("lot_base={}", bench_runner::quote(&self.base)),
            format!(
                "full_check_reason={}",
                bench_runner::quote(&self.full_check_reason)
            ),
            format!("touched_crates={}", words(&self.touched)),
            format!("touched_libraries={}", words(&self.touched_libraries)),
            format!(
                "touched_features={}",
                bench_runner::quote(&self.touched_features_argument)
            ),
            format!("reached_crates={}", words(&self.reached)),
            format!(
                "reached_features={}",
                bench_runner::quote(&self.reached_features_argument)
            ),
        ]
        .join("\n")
    }
}

/// The command of the check of a lot.
#[command_set]
pub mod commands {
    use t3dd_command::{CommandError, ControlCtx, ObserveCtx, Plan};

    use super::{ChangedCratesArgs, ChangedCratesReport};
    use crate::changed_crates::{
        Reach, base_commit, changed_files, common_file, features_of, holds_documents_alone,
        libraries, reach, read_by_entries,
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

    /// List the crates a change concerns, for the check of a lot.
    ///
    /// The change is every file that differs between the base and the working tree, files not
    /// yet added included; the base is `base`, or the last commit `HEAD` shares with
    /// `dev.changed_crates.base_branch`. A file touches the crate whose folder holds it, the crate
    /// an entry of `dev.changed_crates.read_by` names for its path, and the crate whose code names
    /// it by a literal path of `#[path]` or of `include!`, `include_str!` or `include_bytes!`. The
    /// crates reached are those touched and every crate that depends on one whose build the change
    /// enters, tests included: a file read at run time enters none. A change whose every file
    /// lies under `dev.changed_crates.document_paths` lists no crate (`documents_alone`). A file
    /// under a path of `dev.changed_crates.common_paths` needs the full check before develop
    /// (`full_check_reason`). Runs git and `cargo metadata`, and reads the Rust files of the
    /// members; changes nothing. Fails with `dev.changed_crates.read_failed`.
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
        let documents_alone = holds_documents_alone(&files, &settings::texts(&held.document_paths));
        let Reach { touched, reached } = if documents_alone {
            Reach::default()
        } else {
            let read_by = read_by_entries(held, &workspace)?;
            reach(&workspace, &files, &read_by)?
        };
        let permitted = permitted_features(root, current_platform()?)?;
        let full_check_reason = common_file(&files, &settings::texts(&held.common_paths))
            .map(|(file, common)| {
                format!(
                    "`{file}` lies under `{common}`, common to every crate \
                     (dev.changed_crates.common_paths)"
                )
            })
            .unwrap_or_default();
        let mut report = ChangedCratesReport {
            base,
            full_check_reason,
            documents_alone,
            touched_libraries: libraries(&workspace, &touched),
            touched_features_argument: features_argument(&features_of(&permitted, &touched)),
            touched,
            reached_features_argument: features_argument(&features_of(&permitted, &reached)),
            reached,
            ..ChangedCratesReport::default()
        };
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
                 crates they concern; changes nothing"
            ),
            ..Plan::default()
        })
    }
}
