//! `dev.settings_coverage.check`: the coverage of the settings, C-9 (docs/design/reglages.md
//! §3.15; docs/design/workspace.md §15.4). The step `settings-coverage` of `tools/check.sh` is
//! its call, without an argument.

use t3dd_command::{command_args, command_result, command_set};

use crate::settings::{Session, SettingsCoverageSettings};

/// The arguments of `dev.settings_coverage.check`.
#[command_args]
#[reflect(name = "dev.settings_coverage_args", default)]
#[derive(Clone, Debug, PartialEq)]
pub struct CoverageArgs {
    /// The game whose settings the tool `t3dd` checks, relative to the root of the repository.
    #[reflect(path)]
    pub game: String,
    /// The folder of the dated report, relative to the root of the repository, outside what
    /// git sees, `<date>` standing for the date of the call (the setting
    /// `dev.settings_coverage.report_dir`): the value of the project, or the default of the
    /// setting, when absent.
    #[reflect(path)]
    pub report_dir: Option<String>,
}

impl Default for CoverageArgs {
    fn default() -> Self {
        Self {
            game: crate::settings_coverage::DEFAULT_GAME.to_owned(),
            report_dir: None,
        }
    }
}

impl CoverageArgs {
    /// The values these arguments give the settings.
    fn session(&self) -> Session {
        let mut session = Session::new();
        session.give(
            SettingsCoverageSettings::REPORT_DIR,
            self.report_dir.clone(),
        );
        session
    }
}

/// What `dev.settings_coverage.check` found.
#[command_result]
#[reflect(name = "dev.settings_coverage_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverageReport {
    /// Whether the coverage is whole (C-9, 100 %): the test passed, and no point failed.
    pub passed: bool,
    /// Whether the test `settings_coverage` ran and passed.
    pub test_passed: bool,
    /// What the test printed: the settings checked, those whose default is still to measure,
    /// the `machine = none` whose origin is a measure, to read again (DEC-105).
    #[reflect(untrusted)]
    pub test_printed: Vec<String>,
    /// The game.
    #[reflect(untrusted)]
    pub game: String,
    /// What the point of the game said: `not run`, and why, until the game and the tool `t3dd`
    /// exist in the workspace.
    #[reflect(untrusted)]
    pub game_said: String,
    /// The public constants of a default or a bound of a setting, not joined to the
    /// declarations of the game while it does not exist: `<key> (<kind>) <- <path>
    /// (<file>:<line>)`.
    #[reflect(untrusted)]
    pub unverified_setting_constants: Vec<String>,
    /// The file of the dated report written, relative to the root of the repository.
    #[reflect(untrusted)]
    pub report: String,
}

/// The command of the coverage of the settings.
#[command_set]
pub mod commands {
    use std::io;

    use t3dd_command::{Applied, CommandError, HandlerResult, ObserveCtx, PersistCtx, Plan};

    use super::{CoverageArgs, CoverageReport};
    use crate::commands::events::{self, topics};
    use crate::commands::{command_error, start_root};
    use crate::error::Error;
    use crate::settings::{self, PROJECT_FILE_INVALID, SettingsCoverageSettings};
    use crate::settings_coverage::{
        self as coverage, CONSTANTS_POINT, GAME_POINT, REPORT_POINT, TEST_POINT, game_point,
    };

    t3dd_base::error_code!(
        /// The coverage of the settings is not whole: the test failed, or a point could not be
        /// checked. The result says which.
        pub INCOMPLETE = "dev.settings_coverage.incomplete"
    );

    /// Check the coverage of the settings (C-9) and write its dated report.
    ///
    /// Runs the test `settings_coverage` of `t3dd_settings` alone with `--ignored` (every
    /// declaration complete, every default within its bounds on every profile of host and every
    /// synthetic machine); then `setting.coverage.check` on `game`, without a window, through
    /// the tool `t3dd`, said not run until the game and the tool exist; then writes the report
    /// in `dev.settings_coverage.report_dir` (a folder ignored by git), never over one that
    /// exists (`unavailable`, reason `result_exists`). Each point is the event
    /// `dev.settings_coverage.step_done`. Fails with `dev.settings_coverage.incomplete` when the
    /// coverage is not whole.
    #[command(name = "dev.settings_coverage.check", effect = persist, phase = immediate,
              scope = global, errors(INCOMPLETE, PROJECT_FILE_INVALID),
              example(args = r#"{"report_dir": "/tmp/coverage/<date>/"}"#))]
    pub fn check(
        args: &CoverageArgs,
        result: &mut CoverageReport,
        ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let root = start_root()?;
        let resolved = settings::resolve(&root, &args.session())?;
        let held: SettingsCoverageSettings = resolved.set();
        let site = ctx.site();
        let invocation = site.invocation();
        let registry = site.registry();
        let done = |point: u64, passed: bool| {
            events::announce(
                registry,
                invocation,
                &topics::COVERAGE_STEP_DONE,
                [point, u64::from(passed)],
            );
        };
        let incomplete = |error: &Error| command_error(error, INCOMPLETE);
        let stamp = bench_runner::utc_stamp()
            .map_err(Error::from)
            .map_err(|error| incomplete(&error))?;
        let (test_passed, test_printed) =
            coverage::run_test(&root, &mut io::stderr()).map_err(|error| incomplete(&error))?;
        done(TEST_POINT, test_passed);
        let point = game_point(&root, &args.game).map_err(|error| incomplete(&error));
        done(GAME_POINT, point.is_ok());
        let point = point?;
        let constants = coverage::declared_names(test_passed, &test_printed)
            .and_then(|named| {
                // The coverage alone reads the bounds the checks of the sets name.
                let options = crate::hardcoded::Options {
                    bounds: true,
                    ..crate::commands::hardcoded::options(&resolved)
                };
                let found = crate::hardcoded::check(&root, &options)?;
                coverage::variables_point(&found.build_settings)?;
                let named: Vec<coverage::NamedConstant> = named
                    .into_iter()
                    .chain(
                        found
                            .checked_bounds
                            .iter()
                            .map(coverage::NamedConstant::bound),
                    )
                    .collect();
                coverage::constants_point(
                    &found.setting_constants,
                    &named,
                    point.declarations_named(),
                )
            })
            .map_err(|error| incomplete(&error));
        done(CONSTANTS_POINT, constants.is_ok());
        let unverified = constants?;
        let report = coverage::report_of(
            &stamp,
            &args.game,
            test_passed,
            &test_printed,
            &point,
            &unverified,
        );
        let folder = root.join(settings::dated(&held.report_dir, &stamp));
        let written =
            coverage::write_report(&root, &folder, &report).map_err(|error| incomplete(&error));
        done(REPORT_POINT, written.is_ok());
        let written = written?;
        *result = CoverageReport {
            passed: test_passed,
            test_passed,
            test_printed,
            game: args.game.clone(),
            game_said: point.said(),
            unverified_setting_constants: unverified,
            report: crate::build_time::series::shown_result(&written, &root),
        };
        if result.passed {
            Ok(Applied::Done)
        } else {
            Err(CommandError::new(
                INCOMPLETE,
                t3dd_base::message!("the coverage of the settings is not whole: the test settings_coverage failed"; hint = "its output, above, names each setting incomplete"),
            ))
        }
    }

    /// What `dev.settings_coverage.check` would do: its settings are resolved as the call
    /// resolves them.
    #[plan]
    pub fn check_plan(args: &CoverageArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let root = start_root()?;
        let resolved = settings::resolve(&root, &args.session())?;
        let held: SettingsCoverageSettings = resolved.set();
        Ok(Plan {
            summary: format!(
                "runs the test {} of {} alone, checks the game {}, and writes {} in {}",
                coverage::TEST_NAME,
                coverage::TEST_PACKAGE,
                args.game,
                coverage::REPORT_FILE,
                held.report_dir
            ),
            changes: vec![format!("{}: a new file", coverage::REPORT_FILE)],
            ..Plan::default()
        })
    }
}
