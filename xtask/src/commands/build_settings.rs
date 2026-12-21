//! `dev.build_settings.check` (`crate::build_settings`).

use t3dd_command::{command_result, command_set};

use crate::build_settings::CrateRuns;

/// What the tests of a crate gave with its build settings at one bound.
#[command_result]
#[reflect(name = "dev.build_settings_run", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoundRunEntry {
    /// The bound, as the word its variables were given: `least` or `most`.
    #[reflect(trusted)]
    pub bound: String,
    /// Whether its tests built and passed.
    pub passed: bool,
    /// The tests that failed, as the test harness names them; none when the build failed or a
    /// test program stopped.
    #[reflect(untrusted)]
    pub failed_tests: Vec<String>,
}

/// A crate that reads numeric build settings, and what its tests gave at each bound.
#[command_result]
#[reflect(name = "dev.build_settings_crate", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CrateEntry {
    /// The package.
    #[reflect(untrusted)]
    pub package: String,
    /// The variables of the build of its settings, each set to the bound.
    #[reflect(untrusted)]
    pub variables: Vec<String>,
    /// One run per bound, `least` then `most`.
    pub runs: Vec<BoundRunEntry>,
}

/// What `dev.build_settings.check` found.
#[command_result]
#[reflect(name = "dev.build_settings_check", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildSettingsReport {
    /// Whether the tests of every crate passed at both bounds.
    pub passed: bool,
    /// The crates that read a numeric build setting, by name.
    pub crates: Vec<CrateEntry>,
}

impl BuildSettingsReport {
    /// The report of `checked`.
    fn of(checked: &[CrateRuns]) -> Self {
        Self {
            passed: checked.iter().all(CrateRuns::passed),
            crates: checked
                .iter()
                .map(|crate_runs| CrateEntry {
                    package: crate_runs.reader.package.clone(),
                    variables: crate_runs.reader.variables.clone(),
                    runs: crate_runs
                        .runs
                        .iter()
                        .map(|run| BoundRunEntry {
                            bound: run.bound.to_owned(),
                            passed: run.passed,
                            failed_tests: run.failed_tests.clone(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }
}

/// The command of the build settings at their bounds.
#[command_set]
pub mod commands {
    use std::io;
    use std::path::Path;

    use t3dd_command::{CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan};

    use super::BuildSettingsReport;
    use crate::build_settings::{self, BOUNDS, BUILD_SETTINGS_TARGET, Reader};
    use crate::commands::{command_error, hardcoded, start_root};
    use crate::crate_graph::manifest::{self, Package};
    use crate::crate_graph::platform_features::Features;
    use crate::settings::{self, PROJECT_FILE_INVALID, Session};

    t3dd_base::error_code!(
        /// The tests of a crate failed with its build settings at a bound: the result and the
        /// message say which crate, at which bound, and which tests.
        pub TESTS_FAILED = "dev.build_settings.tests_failed"
    );
    t3dd_base::error_code!(
        /// The declarations or the workspace could not be read, or a member calls `include!`
        /// with anything but a literal path: no test ran.
        pub CHECK_FAILED = "dev.build_settings.check_failed"
    );

    /// The members of the workspace at `root`, and the crates among them that read numeric
    /// build settings, as their declarations say, with the members that compile the file of a
    /// declaration as one of their own and those that declare a setting fixed by the build of
    /// its key: the paths of `dev.hardcoded.paths` read, on the threads of
    /// `dev.hardcoded.threads`, with the values of the project.
    fn declared(root: &Path) -> Result<(Vec<Package>, Vec<Reader>), CommandError> {
        let resolved = settings::resolve(root, &Session::new())?;
        let read = || -> crate::error::Result<(Vec<Package>, Vec<Reader>)> {
            let options = hardcoded::options(&resolved);
            let found = crate::hardcoded::check(root, &options)?;
            let (_, members) = manifest::read_workspace(root)?;
            let borrowed = build_settings::borrowed_files(
                root,
                &members,
                &found.build_settings,
                options.threads,
            )?;
            let shown =
                build_settings::shown_settings(&members, &found.build_settings, options.threads)?;
            let readers =
                build_settings::readers(root, &members, &found.build_settings, &borrowed, &shown)?;
            Ok((members, readers))
        };
        read().map_err(|error| command_error(&error, CHECK_FAILED))
    }

    /// Check the build settings at their bounds: the tests of each crate that reads one.
    ///
    /// Reads the crates that declare a numeric build setting (`build_setting!`) under the
    /// paths of `dev.hardcoded.paths`, and the variable of the build of each, a crate that
    /// compiles the file of a declaration as one of its own (by a `#[path]` on a module or an
    /// `include!`) reading its variables too, and so does a crate that declares a setting fixed
    /// by the build (`takes_effect = build(…)`) of the key of one; then, crate by crate, runs
    /// its tests (`cargo test --package`, every feature permitted on this system on, in
    /// `target/build-settings`) with every one of its variables set to `least`, then to `most`,
    /// which give the least and the most value each setting admits. What the tests say
    /// goes to standard error as it comes. Fails with `dev.build_settings.tests_failed` when
    /// the tests of a crate fail or do not build at a bound, the crate, the bound and the tests
    /// that failed in the message and in the result; with `dev.build_settings.check_failed`
    /// when the declarations or the workspace cannot be read, or when a member calls `include!`
    /// with anything but a literal path.
    #[command(name = "dev.build_settings.check", effect = control, phase = immediate,
              scope = global, idempotent, errors(TESTS_FAILED, CHECK_FAILED, PROJECT_FILE_INVALID),
              example(args = "{}"))]
    pub fn check(
        _args: &NoArgs,
        result: &mut BuildSettingsReport,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let root = start_root()?;
        let (members, readers) = declared(&root)?;
        let run = || -> crate::error::Result<Vec<build_settings::CrateRuns>> {
            let platform = crate::features::current_platform()?;
            let features = Features::of(&members);
            build_settings::check(
                &root,
                &readers,
                &|package| features.permitted_of(platform, package),
                &mut io::stderr(),
            )
        };
        let checked = run().map_err(|error| command_error(&error, CHECK_FAILED))?;
        *result = BuildSettingsReport::of(&checked);
        build_settings::outcome(&checked)
            .map(|()| t3dd_command::Applied::Done)
            .map_err(|error| command_error(&error, TESTS_FAILED))
    }

    /// What `dev.build_settings.check` would do: the crates and their variables, read as the
    /// call reads them.
    #[plan]
    pub fn check_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let root = start_root()?;
        let (_, readers) = declared(&root)?;
        let shown: Vec<String> = readers
            .iter()
            .map(|reader| format!("{} ({})", reader.package, reader.variables.join(", ")))
            .collect();
        Ok(Plan {
            summary: format!(
                "runs the tests of {} with their build settings at {}, in turn; builds under \
                 {BUILD_SETTINGS_TARGET}",
                if shown.is_empty() {
                    "no crate".to_owned()
                } else {
                    shown.join(", ")
                },
                BOUNDS.join(", then ")
            ),
            ..Plan::default()
        })
    }
}
