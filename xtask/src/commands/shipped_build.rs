//! `dev.shipped_build.check`: no test and no aid of the tests in a shipped program, the test
//! pattern excepted (`crate::shipped_build`).

use t3dd_command::{command_result, command_set};

use crate::shipped_build::{FileFound, OptionFound, ShippedReport};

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
            options: report
                .options
                .iter()
                .map(
                    |OptionFound {
                         program,
                         package,
                         feature,
                     }| format!("{program}: {package}/{feature}"),
                )
                .collect(),
            files: report
                .files
                .iter()
                .map(
                    |FileFound {
                         program,
                         file,
                         module,
                     }| format!("{program}: {file} ({module})"),
                )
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
    use crate::commands::{command_error, start_root};

    t3dd_base::error_code!(
        /// A shipped program holds an option of the tests or a file of a module of aids: the
        /// result names each.
        pub TESTS_SHIPPED = "dev.shipped_build.tests_shipped"
    );
    t3dd_base::error_code!(
        /// The check could not read the graphs, build the programs or read what they were built
        /// from.
        pub CHECK_FAILED = "dev.shipped_build.check_failed"
    );

    /// Check that no shipped program holds a test or an aid of the tests.
    ///
    /// For each program of the workspace that is not of the tooling (`tools/hors-livre.tsv`):
    /// the graph `cargo tree --locked --package <program> --edges normal,build --target all`
    /// holds no option of the tests the list names, but for its exceptions; then, after `cargo
    /// build --workspace --release --locked` (taken again when the step `release` made it), the
    /// file of dependencies Cargo writes beside the program names no file of a module of aids
    /// the list names. Fails with `dev.shipped_build.tests_shipped` when a program holds one,
    /// each in the result; with `dev.shipped_build.check_failed` when a graph, the build or a
    /// file of dependencies cannot be read.
    #[command(name = "dev.shipped_build.check", effect = control, phase = immediate,
              scope = global, idempotent, errors(TESTS_SHIPPED, CHECK_FAILED),
              example(args = "{}"))]
    pub fn check(
        _args: &NoArgs,
        result: &mut ShippedBuildReport,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let root = start_root()?;
        let report = crate::shipped_build::check(&root)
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
            summary: "reads the graph of each shipped program with `cargo tree`, builds the \
                      workspace in the release profile and reads the files each program was built \
                      from; changes nothing but the build directory"
                .to_owned(),
            ..Plan::default()
        })
    }
}
