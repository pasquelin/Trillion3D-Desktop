//! `dev.settings_coverage.check`: the coverage of the settings, C-9 (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md
//! §3.15; docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.4). The step `settings-coverage` of `tools/check.sh` is
//! its call, writing no report.

use t3dd_command::{command_args, command_result, command_set};

use crate::settings::{CrateGraphSettings, Resolved, Session, SettingsCoverageSettings};

/// The arguments of `dev.settings_coverage.check`.
#[command_args]
#[reflect(name = "dev.settings_coverage_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverageArgs {
    /// The game whose settings the tool `t3dd` checks, relative to the root of the repository:
    /// the games of the workspace (the setting `dev.crate_graph.game_workspaces`), when absent.
    #[reflect(path)]
    pub game: Option<String>,
    /// The folder of the dated report, relative to the root of the repository, outside what
    /// git sees, `<date>` standing for the date of the call (the setting
    /// `dev.settings_coverage.report_dir`): the value of the project, or the default of the
    /// setting, when absent.
    #[reflect(path)]
    pub report_dir: Option<String>,
    /// Whether the dated report is written (the setting `dev.settings_coverage.write_report`):
    /// the value of the project, or the default of the setting, when absent. Written or not,
    /// the result holds what the report holds.
    pub write_report: Option<bool>,
}

impl CoverageArgs {
    /// The games the call checks: the one named, or those of the workspace.
    fn games(&self, resolved: &Resolved) -> Vec<String> {
        match &self.game {
            Some(game) => vec![game.clone()],
            None => {
                let held: CrateGraphSettings = resolved.set();
                crate::settings::texts(&held.game_workspaces)
            }
        }
    }

    /// The values these arguments give the settings.
    fn session(&self) -> Session {
        let mut session = Session::new();
        session.give(
            SettingsCoverageSettings::REPORT_DIR,
            self.report_dir.clone(),
        );
        session.give(SettingsCoverageSettings::WRITE_REPORT, self.write_report);
        session
    }
}

/// What `dev.settings_coverage.check` found.
#[command_result]
#[reflect(name = "dev.settings_coverage_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverageReport {
    /// Whether the coverage is whole (C-9, 100 %): the test ran and passed, and no point failed.
    pub passed: bool,
    /// The date of the call, in UTC, as the report writes it.
    pub date: String,
    /// Whether the test `settings_coverage` was built, found and run.
    pub test_ran: bool,
    /// What the test printed: the settings checked, those whose default is still to measure,
    /// the `machine = none` whose origin is a measure, to read again (DEC-105).
    #[reflect(untrusted)]
    pub test_printed: Vec<String>,
    /// The games.
    #[reflect(untrusted)]
    pub games: Vec<String>,
    /// What the point of the games said: `not run`, and why, until the game and the tool `t3dd`
    /// exist in the workspace; then `read`, and for each game the settings it declares, its
    /// defaults to measure and the constants its declarations name.
    #[reflect(untrusted)]
    pub game_said: String,
    /// The constants of a default or a bound of a setting that no declaration read names, while
    /// the declarations of every set are not given: `<key> (<kind>) <- <path> (<file>:<line>)`.
    #[reflect(untrusted)]
    pub unverified_setting_constants: Vec<String>,
    /// The file of the dated report written, relative to the root of the repository; empty
    /// when the call writes none.
    #[reflect(untrusted)]
    pub report: String,
}

/// The result of a coverage made on `stamp` for the games `games`, `report` the file of its
/// report, empty when none is written: what the report holds, written or not.
fn result_of(
    stamp: String,
    games: Vec<String>,
    test: crate::settings_coverage::TestRun,
    point: &crate::settings_coverage::GamePoint,
    unverified: Vec<String>,
    report: String,
) -> CoverageReport {
    CoverageReport {
        passed: test.passed,
        date: stamp,
        test_ran: test.ran,
        test_printed: test.printed,
        games,
        game_said: point.said(),
        unverified_setting_constants: unverified,
        report,
    }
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
        self as coverage, CONSTANTS_POINT, GAME_POINT, TEST_POINT, games_point, outcome,
    };

    t3dd_base::error_code!(
        /// The coverage of the settings is not whole: the test failed, or a point could not be
        /// checked. The result says which.
        pub INCOMPLETE = "dev.settings_coverage.incomplete"
    );

    /// Check the coverage of the settings (C-9), and write its dated report when asked.
    ///
    /// Runs the test `settings_coverage` of `t3dd_settings` alone with `--ignored` (every
    /// declaration complete, every default within its bounds on every profile of host and every
    /// synthetic machine); then `setting.coverage.check` on each game checked (`game`, or the
    /// games of `dev.crate_graph.game_workspaces`), through the tool `t3dd`: the game, built for
    /// development, launched without a window in folders of its own, called until it answers
    /// within `dev.settings_coverage.game_wait_ms`, then stopped and its folders removed; said
    /// not run until a game and the tool exist; then joins the constants of a default or a
    /// bound of a setting that `dev.hardcoded.check` lists to the constants the declarations
    /// name, those of the games once read, and checks that no two keys of numeric build
    /// settings give the same variable;
    /// then, when `write_report` (the setting `dev.settings_coverage.write_report`) asks for
    /// it, writes the report in `dev.settings_coverage.report_dir` (a folder ignored by git),
    /// never over one that exists (`unavailable`, reason `result_exists`); the result holds
    /// what the report holds. Each point is the event `dev.settings_coverage.step_done`. Fails
    /// with `dev.settings_coverage.incomplete` when the coverage is not whole: the test failed
    /// or did not run, a game was not read or declares a setting incomplete, a path names two
    /// constants listed, or two keys give one variable.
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
        let done = |point: u64, outcome: u64| {
            events::announce(
                registry,
                invocation,
                &topics::COVERAGE_STEP_DONE,
                [point, coverage::POINTS, outcome],
            );
        };
        let incomplete = |error: &Error| command_error(error, INCOMPLETE);
        // What stops before the test (the date, the features read) fails its point too.
        let tested = bench_runner::utc_stamp()
            .map_err(Error::from)
            .and_then(|stamp| Ok((stamp, coverage::run_test(&root, &mut io::stderr())?)));
        let (stamp, test) =
            coverage::announced(TEST_POINT, tested, |(_, test)| outcome(test.passed), &done)
                .map_err(|error| incomplete(&error))?;
        let games = args.games(&resolved);
        // A point not run says so: never passed.
        let point = coverage::announced(
            GAME_POINT,
            games_point(&root, &games, &held, &mut io::stderr()),
            coverage::GamePoint::outcome,
            &done,
        )
        .map_err(|error| incomplete(&error))?;
        let constants = coverage::declared_names(test.passed, &test.printed).and_then(|named| {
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
                .chain(
                    point
                        .declarations_named()
                        .unwrap_or_default()
                        .iter()
                        .cloned(),
                )
                .collect();
            // The games read give the sets their hosts register, not every set of every host:
            // the join stays unverified, without a failure, until the declarations of every set
            // are given (`core-LT6`; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.12.1).
            coverage::constants_point(&found.setting_constants, &named, None)
        });
        let unverified = coverage::announced(CONSTANTS_POINT, constants, |_| outcome(true), &done)
            .map_err(|error| incomplete(&error))?;
        let report = coverage::report_of(&stamp, &games, &test, &point, &unverified);
        let folder = root.join(settings::dated(&held.report_dir, &stamp));
        let written = coverage::report_kept(&root, &folder, &report, held.write_report, &done)
            .map_err(|error| incomplete(&error))?
            .map(|file| crate::build_time::series::shown_result(&file, &root))
            .unwrap_or_default();
        *result = super::result_of(stamp, games, test, &point, unverified, written);
        if result.passed {
            Ok(Applied::Done)
        } else {
            Err(not_whole(result.test_ran))
        }
    }

    /// What the dry run says of the games `games` it would check: none has its own phrase.
    pub(super) fn games_checked(games: &[String]) -> String {
        if games.is_empty() {
            format!("checks no game ({})", coverage::NO_GAME)
        } else {
            format!("checks the games {}", games.join(", "))
        }
    }

    /// Why the coverage is not whole, its test having run (`ran`) or not: a test that failed
    /// names the settings it found incomplete; one that did not run was not built, or not
    /// found.
    pub(super) fn not_whole(ran: bool) -> CommandError {
        let message = if ran {
            t3dd_base::message!("the coverage of the settings is not whole: the test {test} failed", test = coverage::TEST_NAME; hint = "its output, above, names each setting incomplete")
        } else {
            t3dd_base::message!("the coverage of the settings is not whole: the test {test} did not run", test = coverage::TEST_NAME; hint = "it was not built, or not found by its whole path: the output of Cargo, above, says which")
        };
        CommandError::new(INCOMPLETE, message)
    }

    /// What `dev.settings_coverage.check` would do: its settings are resolved as the call
    /// resolves them.
    #[plan]
    pub fn check_plan(args: &CoverageArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let root = start_root()?;
        let resolved = settings::resolve(&root, &args.session())?;
        let held: SettingsCoverageSettings = resolved.set();
        let games = games_checked(&args.games(&resolved));
        Ok(Plan {
            summary: format!(
                "runs the test {} of {} alone, {games}, and writes {} in {}",
                coverage::TEST_NAME,
                coverage::TEST_PACKAGE,
                coverage::REPORT_FILE,
                held.report_dir
            ),
            changes: vec![format!("{}: a new file", coverage::REPORT_FILE)],
            ..Plan::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::CoverageArgs;
    use super::commands::{games_checked, not_whole};
    use crate::settings::{Session, resolve};
    use crate::settings_coverage::TEST_NAME;
    use crate::test_support::TemporaryDirectory;
    use t3dd_settings::PROJECT_FILE;

    /// The result holds what the report holds, so that a call that writes none loses nothing.
    #[test]
    fn the_result_holds_what_the_report_holds() {
        use crate::settings_coverage::{GamePoint, TestRun, report_of};
        let test = TestRun {
            ran: true,
            passed: true,
            printed: vec!["settings checked: 1".to_owned()],
        };
        let point = GamePoint::NotRun("no game yet".to_owned());
        let games = vec!["examples/g".to_owned()];
        let unverified = vec!["a.b (bound) <- c::D (f.rs:1)".to_owned()];
        let report = report_of("2026-11-28", &games, &test, &point, &unverified);
        let result = super::result_of(
            "2026-11-28".to_owned(),
            games,
            test,
            &point,
            unverified,
            String::new(),
        );
        assert_eq!(report["date"], result.date.as_str());
        assert_eq!(report["test"]["ran"], result.test_ran);
        assert_eq!(report["test"]["passed"], result.passed);
        assert_eq!(
            report["test"]["printed"],
            bench_runner::serde_json::json!(result.test_printed)
        );
        assert_eq!(
            report["games"]["paths"],
            bench_runner::serde_json::json!(result.games)
        );
        assert_eq!(report["games"]["said"], result.game_said.as_str());
        assert_eq!(
            report["unverified_setting_constants"],
            bench_runner::serde_json::json!(result.unverified_setting_constants)
        );
    }

    /// The dry run names the games it would check, and says when there is none, never an
    /// empty list.
    #[test]
    fn the_dry_run_says_the_games_or_that_there_is_none() {
        assert_eq!(
            games_checked(&["a".to_owned(), "b".to_owned()]),
            "checks the games a, b"
        );
        assert!(games_checked(&[]).contains(crate::settings_coverage::NO_GAME));
    }

    /// The games checked are the one named, or those of the workspace, which the project file
    /// may change.
    #[test]
    fn the_games_checked_follow_the_games_of_the_workspace() -> crate::error::Result<()> {
        let root = TemporaryDirectory::create("coverage-games");
        root.write(
            PROJECT_FILE,
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"dev.crate_graph.game_workspaces\" = [\"examples/other\"]\n",
        );
        let resolved =
            resolve(root.path(), &Session::new()).map_err(|error| crate::error::Error::Failed {
                message: error.to_string(),
            })?;
        assert_eq!(CoverageArgs::default().games(&resolved), ["examples/other"]);
        let named = CoverageArgs {
            game: Some("examples/named".to_owned()),
            ..CoverageArgs::default()
        };
        assert_eq!(named.games(&resolved), ["examples/named"]);
        Ok(())
    }

    /// A test that failed and a test that did not run are told apart, the test named by its
    /// constant.
    #[test]
    fn the_coverage_not_whole_says_whether_its_test_ran() {
        let failed = not_whole(true).to_string();
        let not_run = not_whole(false).to_string();
        assert!(
            failed.contains(TEST_NAME) && failed.contains("failed"),
            "{failed}"
        );
        assert!(
            not_run.contains(TEST_NAME) && not_run.contains("did not run"),
            "{not_run}"
        );
    }
}
