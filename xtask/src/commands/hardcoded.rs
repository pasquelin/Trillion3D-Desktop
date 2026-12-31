//! `dev.hardcoded.check`: no value of behaviour written in the code of the engine, of the
//! tooling or of the benches (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.15, docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.4).
//! The step `hardcoded` of `tools/check.sh` is its call, without an argument: it reads the
//! values of the project.

use t3dd_command::{command_args, command_result, command_set};

use crate::hardcoded::{Options, Report};
use crate::settings::{self, HardcodedSettings, Resolved, Session};

/// The arguments of `dev.hardcoded.check`: the session of its settings, for a trial by hand;
/// the step passes none.
#[command_args]
#[reflect(name = "dev.hardcoded_check_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HardcodedArgs {
    /// The literals admitted (the setting `dev.hardcoded.allowed_literals`): the value of the
    /// project, or the default of the setting, when absent. Each one a whole number a JSON
    /// number holds exactly.
    #[reflect(range(crate::settings::JSON_EXACT_LEAST..=crate::settings::JSON_EXACT_MOST), unit = "none")]
    pub allowed_literals: Option<Vec<i64>>,
    /// The paths read, relative to the root of the repository, `*` standing for any text within
    /// one part (the setting `dev.hardcoded.paths`): the value of the project, or the default
    /// of the setting, the code of the engine, of the tooling, of the examples and of the
    /// benches, when absent.
    #[reflect(path)]
    pub paths: Option<Vec<String>>,
    /// The folders or files left out of the paths read, relative to the root of the repository,
    /// each named whole and present, never the root (the setting
    /// `dev.hardcoded.excluded_paths`): the value of the project, or the default of the setting,
    /// the fourteen preparatory benches, when absent.
    #[reflect(path)]
    pub excluded_paths: Option<Vec<String>>,
    /// The root of the repository to read, an absolute path: another working tree, checked by
    /// the check of this one, with the values of its own project; the repository of the current
    /// folder, when absent. The paths read stay relative to it.
    #[reflect(path)]
    pub root: Option<String>,
    /// How many threads read the files, one per core when 0 (the setting
    /// `dev.hardcoded.threads`): the value of the project, or the default of the setting, when
    /// absent.
    #[reflect(unit = "count(threads)")]
    pub threads: Option<u32>,
}

impl HardcodedArgs {
    /// The root of the repository the call reads.
    fn root(&self) -> Result<std::path::PathBuf, t3dd_command::CommandError> {
        match &self.root {
            Some(given) => crate::hardcoded::given_root(std::path::Path::new(given))
                .map_err(|error| crate::commands::command_error(&error, commands::READ_FAILED)),
            None => crate::commands::start_root(),
        }
    }

    /// The values these arguments give the settings.
    pub fn session(&self) -> Session {
        let mut session = Session::new();
        session.give(
            HardcodedSettings::ALLOWED_LITERALS,
            self.allowed_literals
                .as_deref()
                .map(t3dd_settings::SettingList::of),
        );
        session.give(
            HardcodedSettings::PATHS,
            self.paths.as_deref().map(t3dd_settings::SettingList::of),
        );
        session.give(
            HardcodedSettings::EXCLUDED_PATHS,
            self.excluded_paths
                .as_deref()
                .map(t3dd_settings::SettingList::of),
        );
        session.give(HardcodedSettings::THREADS, self.threads);
        session
    }
}

/// The options of the check, from its settings.
pub fn options(resolved: &Resolved) -> Options {
    let held: HardcodedSettings = resolved.set();
    Options {
        paths: settings::texts(&held.paths),
        excluded_paths: settings::texts(&held.excluded_paths),
        allowed_literals: held.allowed_literals.iter().collect(),
        bounds: false,
        threads: held.thread_count(),
    }
}

/// One literal refused.
#[command_result]
#[reflect(name = "dev.hardcoded_literal", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiteralEntry {
    /// The file, relative to the root of the repository.
    #[reflect(untrusted)]
    pub file: String,
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1.
    pub column: u32,
    /// The literal as written, its sign with it; the name of a constant refused whole.
    #[reflect(untrusted)]
    pub literal: String,
    /// Why it is refused: `literal-in-expression`, `literal-array-length`,
    /// `fixed-constant-without-kind`, `setting-constant-not-public` or
    /// `constant-without-phrase` (`docs/help/en/tools/workspace-tools.md`).
    #[reflect(trusted)]
    pub reason: String,
}

/// A constant of the default or a bound of a setting, seen as far as its kind asks
/// (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md,
/// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// points 7, 10 and 16; `001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`,
/// point 8).
#[command_result]
#[reflect(name = "dev.hardcoded_setting_constant", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingConstantEntry {
    /// The file, relative to the root of the repository.
    #[reflect(untrusted)]
    pub file: String,
    /// The line of its name, from 1.
    pub line: u32,
    /// `default` or `bound`.
    #[reflect(trusted)]
    pub kind: String,
    /// The setting its documentation names.
    #[reflect(untrusted)]
    pub key: String,
    /// Its path in its crate.
    #[reflect(untrusted)]
    pub path: String,
}

/// A numeric build setting declared by `build_setting!`
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 34).
#[command_result]
#[reflect(name = "dev.hardcoded_build_setting", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildSettingEntry {
    /// The file, relative to the root of the repository.
    #[reflect(untrusted)]
    pub file: String,
    /// The line of the call, from 1.
    pub line: u32,
    /// The key of the setting.
    #[reflect(untrusted)]
    pub key: String,
    /// The variable of the build that gives it.
    #[reflect(untrusted)]
    pub variable: String,
}

/// What `dev.hardcoded.check` found.
#[command_result]
#[reflect(name = "dev.hardcoded_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HardcodedReport {
    /// Whether no literal is refused.
    pub passed: bool,
    /// The files read, the code of tests left out.
    pub files: u32,
    /// The files left out as modules of tests.
    pub test_files: u32,
    /// The literals refused, by file, then in their order in the file.
    pub refused: Vec<LiteralEntry>,
    /// The constants of a default or a bound of a setting seen as far as their kind asks, which
    /// the coverage of the settings joins to the declarations.
    pub setting_constants: Vec<SettingConstantEntry>,
    /// The numeric build settings declared, whose variables the coverage of the settings
    /// checks are all different.
    pub build_settings: Vec<BuildSettingEntry>,
}

impl HardcodedReport {
    /// The result of `report`.
    fn of(report: Report) -> Self {
        Self {
            passed: report.findings.is_empty(),
            files: t3dd_base::saturated_u32(report.files),
            test_files: t3dd_base::saturated_u32(report.test_files),
            setting_constants: report
                .setting_constants
                .iter()
                .map(SettingConstantEntry::of)
                .collect(),
            build_settings: report
                .build_settings
                .iter()
                .map(|listed| BuildSettingEntry {
                    file: listed.file.clone(),
                    line: t3dd_base::saturated_u32(listed.setting.line),
                    key: listed.setting.key.clone(),
                    variable: listed.setting.variable.clone(),
                })
                .collect(),
            refused: report
                .findings
                .into_iter()
                .map(|finding| LiteralEntry {
                    file: finding.file,
                    line: t3dd_base::saturated_u32(finding.refused.line),
                    column: t3dd_base::saturated_u32(finding.refused.column),
                    literal: finding.refused.literal,
                    reason: finding.refused.reason.to_owned(),
                })
                .collect(),
        }
    }
}

impl SettingConstantEntry {
    /// The entry of `listed`.
    fn of(listed: &crate::hardcoded::ListedConstant) -> Self {
        Self {
            file: listed.file.clone(),
            line: t3dd_base::saturated_u32(listed.constant.line),
            kind: listed.constant.kind.word().to_owned(),
            key: listed.constant.key.clone(),
            path: listed.path.clone(),
        }
    }
}

/// The command of the check of the hard-coded values.
#[command_set]
pub mod commands {
    use t3dd_command::{Applied, CommandError, HandlerResult, ObserveCtx, Plan};

    use super::{HardcodedArgs, HardcodedReport, options};
    use crate::commands::command_error;
    use crate::settings::{self, PROJECT_FILE_INVALID};

    t3dd_base::error_code!(
        /// The code read holds a literal the rule refuses: the result lists each one.
        pub LITERALS_REFUSED = "dev.hardcoded.literals_refused"
    );
    t3dd_base::error_code!(
        /// A file could not be read, or did not read as Rust: nothing is said of it but that.
        pub READ_FAILED = "dev.hardcoded.read_failed"
    );

    /// Check that the code read holds no value of behaviour written as a literal.
    ///
    /// Reads, with `syn`, every file of Rust under `dev.hardcoded.paths` (by default the code
    /// of the engine, of the tooling, of the examples and of the benches), but the folders of
    /// `dev.hardcoded.excluded_paths` (the fourteen preparatory benches), the code of tests
    /// left out and the bodies of `macro_rules!` read, a call
    /// of a macro whose contents read as no expression (`json!`, `quote!`) read token by token,
    /// and refuses every numeric literal in the position of an expression that the rule does
    /// not admit: outside the attributes, the constants whose documentation starts with
    /// `Fixed (<kind>):` and a reason (`math`, `format`, `standard`, `structure`), the
    /// constants `Setting default (<key>):` (`pub`) and `Setting bound (<key>):` (`pub` or
    /// `pub(crate)`), listed in the result, the list `dev.hardcoded.allowed_literals` (but in a `const` or a `static` of a
    /// type of number initialized by that one literal: it says what it is by its phrase,
    /// `constant-without-phrase`), what is only structure (an index, the shift of an operation
    /// on bits, the base of a conversion), and a literal in binary or hexadecimal that is an
    /// operand of an operation on bits. Fails with
    /// `dev.hardcoded.literals_refused`, each literal in the result with its file, line, column
    /// and reason, one of those its field `reason` names; with `dev.hardcoded.read_failed` when
    /// a file does not read as Rust, and with an error of the arguments when a path names a
    /// link or a folder read holds one, a link being never followed, and when a folder left out
    /// holds `*` or names nothing, the list keeping nothing dead. `root` reads another
    /// working tree, its root given absolute.
    #[command(name = "dev.hardcoded.check", effect = observe, phase = immediate,
              scope = global, idempotent, errors(LITERALS_REFUSED, READ_FAILED, PROJECT_FILE_INVALID),
              example(args = r#"{"paths": ["crates/t3dd_base/src"]}"#))]
    pub fn check(
        args: &HardcodedArgs,
        result: &mut HardcodedReport,
        _ctx: &ObserveCtx<'_>,
    ) -> HandlerResult {
        let root = args.root()?;
        let resolved = settings::resolve(&root, &args.session())?;
        let report = crate::hardcoded::check(&root, &options(&resolved))
            .map_err(|error| command_error(&error, READ_FAILED))?;
        *result = HardcodedReport::of(report);
        if result.passed {
            Ok(Applied::Done)
        } else {
            Err(CommandError::new(
                LITERALS_REFUSED,
                t3dd_base::message!("the code read holds literals the rule of the hard-coded values refuses"; hint = "name each one as a setting, or as a constant documented `Fixed (<kind>): <reason>`; the result lists them"),
            ))
        }
    }

    /// What `dev.hardcoded.check` would do: its settings are resolved, and a path that names
    /// nothing is refused, as the call refuses them.
    #[plan]
    pub fn check_plan(args: &HardcodedArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let root = args.root()?;
        let resolved = settings::resolve(&root, &args.session())?;
        let options = options(&resolved);
        let files = crate::hardcoded::listed_files(&root, &options.paths, &options.excluded_paths)
            .map_err(|error| command_error(&error, READ_FAILED))?;
        // The folders left out are said only when there are some.
        let left_out = if options.excluded_paths.is_empty() {
            String::new()
        } else {
            format!(", but under {}", options.excluded_paths.join(", "))
        };
        Ok(Plan {
            summary: format!(
                "reads the {} files of Rust under {}{left_out}, the modules of tests among them \
                 left out, and refuses the literals outside {:?}; changes nothing",
                files.len(),
                options.paths.join(", "),
                options.allowed_literals
            ),
            ..Plan::default()
        })
    }
}
