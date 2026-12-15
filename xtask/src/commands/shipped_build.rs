//! `dev.shipped_build.check`: no test and no aid of the tests in a shipped program, the test
//! pattern excepted (`crate::shipped_build`).

use t3dd_command::{command_result, command_set};

use crate::shipped_build::ShippedReport;

/// What `dev.shipped_build.check` found.
#[command_result]
#[reflect(name = "dev.shipped_build_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShippedBuildReport {
    /// Whether no shipped program holds anything of the tests.
    pub passed: bool,
    /// The shipped programs read, by crate.
    #[reflect(untrusted)]
    pub programs: Vec<String>,
    /// Each executable of a program its build by default does not make, as it asks features,
    /// and so not read: `<program>: <executable> (needs <feature>, …)`.
    #[reflect(untrusted)]
    pub skipped: Vec<String>,
    /// Each option of the tests on in the graph of a program: `<program>: <crate>/<option>`.
    #[reflect(untrusted)]
    pub options: Vec<String>,
    /// Each file of a module of aids compiled into a program: `<program>: <file> (<module>)`.
    #[reflect(untrusted)]
    pub files: Vec<String>,
}

impl ShippedBuildReport {
    /// The result of `report`.
    fn of(report: ShippedReport) -> Self {
        Self {
            passed: report.passed(),
            programs: report.programs,
            skipped: report
                .skipped
                .iter()
                .map(|skipped| {
                    format!(
                        "{}: {} (needs {})",
                        skipped.program,
                        skipped.target,
                        skipped.required_features.join(", ")
                    )
                })
                .collect(),
            options: report
                .options
                .iter()
                .map(|found| format!("{}: {}/{}", found.program, found.package, found.feature))
                .collect(),
            files: report
                .files
                .iter()
                .map(|found| format!("{}: {} ({})", found.program, found.file, found.module))
                .collect(),
        }
    }
}

/// The command of the shipped build.
#[command_set]
pub mod commands {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::ShippedBuildReport;
    use crate::commands::{command_error, start_root, surroundings};
    use crate::settings::{self, PROJECT_FILE_INVALID, Session, ShippedBuildSettings};

    t3dd_base::error_code!(
        /// A shipped program holds an option of the tests or a file of a module of aids: the
        /// result names each.
        pub TESTS_SHIPPED = "dev.shipped_build.tests_shipped"
    );
    t3dd_base::error_code!(
        /// The variable of the build key of the shaders is the key of development of this
        /// machine: a shipped build would trust every package it signs.
        pub DEVELOPMENT_KEY = "dev.shipped_build.development_key"
    );
    t3dd_base::error_code!(
        /// The check could not read the graphs, build the programs or read what they were built
        /// from, or read no shipped program.
        pub CHECK_FAILED = "dev.shipped_build.check_failed"
    );

    /// Check that no shipped program holds a test or an aid of the tests.
    ///
    /// For each program of the workspace that is not of the tooling (`tools/hors-livre.tsv`),
    /// read alone, as it is shipped: the graph `cargo tree --locked --package <program> --edges
    /// normal,build --target all` holds no option of the tests the list names, but for its
    /// exceptions; then, after its own analysis `cargo check --locked --release --package
    /// <program>`, in the build directory of `dev.shipped_build.target_dir` under the target
    /// directory (`target/shipped-check` by default), the files of dependencies
    /// beside the metadata of each of its units name no file of a module of aids the list names:
    /// the files of its shipped build, without making code nor linking. An executable that asks
    /// features its build by default does not turn on is not read: it is named in `skipped`.
    /// Before anything, refuses with `dev.shipped_build.development_key` a variable
    /// `T3DD_GPU_SHADER_TRUST_KEY`, which its builds inherit, that holds the key of development of
    /// this machine (`dev.test_shaders.generate`).
    /// Fails with `dev.shipped_build.tests_shipped` when a program holds one, each in the result;
    /// with `dev.shipped_build.check_failed` when a graph, an analysis or a file of dependencies
    /// cannot be read, or reads empty, when no shipped program was read, or when
    /// `dev.shipped_build.target_dir` names no folder under the target directory; with
    /// `dev.settings.project_file_invalid` when the project file does not read.
    #[command(name = "dev.shipped_build.check", effect = control, phase = immediate,
              scope = global, idempotent,
              errors(TESTS_SHIPPED, DEVELOPMENT_KEY, CHECK_FAILED, PROJECT_FILE_INVALID),
              example(args = "{}"))]
    pub fn check(
        _args: &NoArgs,
        result: &mut ShippedBuildReport,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let variable = std::env::var(crate::test_shaders::TRUST_KEY_VARIABLE).ok();
        crate::shipped_build::development_key_in_build(
            variable.as_deref(),
            surroundings().data_folder.as_deref(),
        )
        .map_err(|_| {
            CommandError::new(
                DEVELOPMENT_KEY,
                t3dd_base::message!(
                    "a shipped build would trust the development key of this machine";
                    hint = t3dd_base::joined_text!(
                        "unset ",
                        crate::test_shaders::TRUST_KEY_VARIABLE,
                        ", or set it to the key of the project"
                    )
                ),
            )
        })?;
        let root = start_root()?;
        let held: ShippedBuildSettings = settings::resolve(&root, &Session::new())?.set();
        let report = crate::shipped_build::check(&root, &held.target_dir)
            .map_err(|error| command_error(&error, CHECK_FAILED))?;
        *result = ShippedBuildReport::of(report);
        if result.passed {
            Ok(Applied::Done)
        } else {
            Err(CommandError::new(
                TESTS_SHIPPED,
                t3dd_base::message!("a shipped program holds a test or an aid of the tests"; hint = "the result names each; ask the option from `[dev-dependencies]` only, or write a wanted exception in `tools/hors-livre.tsv`"),
            ))
        }
    }

    /// What `dev.shipped_build.check` would do.
    #[plan]
    pub fn check_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "reads the graph of each shipped program with `cargo tree`, analyses each \
                      alone in the release profile with `cargo check` and reads the files it was \
                      read from; changes nothing but the build directory of \
                      `dev.shipped_build.target_dir` under the target directory"
                .to_owned(),
            ..Plan::default()
        })
    }
}
