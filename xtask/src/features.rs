//! The features and the targets a check builds, read from the manifests of the members.
//!
//! - `dev.features.list`: the features of the workspace permitted on a system, in the form
//!   Cargo takes with `--workspace`. Every feature, but those tied to other systems (DEC-117)
//!   and those that turn such a feature on. The steps of `tools/check.sh` that built with
//!   `--all-features` pass this list instead.
//! - `dev.target.check`, selection `socle`, `apple_mobile` or `web`: the crates of the
//!   foundation compiled for the phone targets; the crates of the engine that carry code of
//!   Apple's phone and tablet systems compiled, with their tests, and analysed for iOS; and the
//!   crates the web target compiles, compiled and analysed for it (DEC-142, DEC-211). The
//!   targets are not installed by the tooling: the continuous integration installs them; on
//!   another machine, only those whose installation is agreed are installed, by
//!   `rustup target add`. A target that is missing is refused, before
//!   anything is compiled, and so is a phone target whose C compiler is not named
//!   ([`KIT_COMPILER_TARGETS`]). A step that fails says which, with the crates it refused and,
//!   for the analysis, the calls it refused (file and line).

use std::io::{BufRead, Write};
use std::path::Path;
use std::process;

use serde_json::Value;

use crate::build_time::package_name;
use crate::crate_graph::manifest::{self, KIND_SOCLE, Package};
use crate::crate_graph::platform_features::{Features, PLATFORMS};
use crate::error::{Error, Result};
use crate::process as tool_process;
use crate::words::{CARGO_MESSAGES, FEATURES_OPTION, action};

/// What joins the features of the list.
const FEATURE_SEPARATOR: &str = ",";

/// The phone targets the foundation is compiled for: one for iOS, one for Android
/// (DEC-142, DEC-153). Compiled without linking, but a build script of the foundation
/// compiles C: `t3dd_collections` depends on `t3dd_alloc`, whose allocator, mimalloc, is
/// written in C. For iOS, the compiler of Apple's kit serves; for Android, the compiler of
/// the Android kit, named by its variables ([`KIT_COMPILER_TARGETS`]).
pub const PHONE_TARGETS: &[&str] = &[IOS_TARGET, ANDROID_TARGET];

/// The target of iOS and iPadOS (DEC-148): the first of [`PHONE_TARGETS`], and the one of
/// [`APPLE_MOBILE_TARGETS`].
const IOS_TARGET: &str = "aarch64-apple-ios";

/// The target of Android (DEC-148): the second of [`PHONE_TARGETS`], and the one of
/// [`KIT_COMPILER_TARGETS`].
const ANDROID_TARGET: &str = "aarch64-linux-android";

/// The targets the selection `apple_mobile` compiles for: iOS and iPadOS, one target. tvOS and
/// visionOS wait for an interface to try them on (DEC-256).
pub const APPLE_MOBILE_TARGETS: &[&str] = &[IOS_TARGET];

/// The crates of the engine that carry code of Apple's phone and tablet systems: compiled, with
/// their tests, and analysed for [`APPLE_MOBILE_TARGETS`] by the selection `apple_mobile`
/// (DEC-142: a path that does not run on the machine is compiled at each check). The selection
/// `socle` compiles the libraries of the foundation only, so a crate of the foundation with such
/// code is here too. Among them, the Metal layer, whose surface takes a view of UIKit there
/// (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md §12, the criterion that the UIKit path compiles), the model of the GPU
/// layer, whose column of realizations is Metal on every system of Apple, and the external
/// entry point of a host, which reads its system's limits through `sysctl` there. A test of the
/// tool holds the list to exactly the crates of the engine that name one of those systems, and
/// the options of each to those behind which such code sits.
pub const APPLE_MOBILE_CRATES: &[AppleMobileCrate] = &[
    AppleMobileCrate::plain("t3dd_alloc"),
    AppleMobileCrate::plain("t3dd_apple_pressure_signal"),
    AppleMobileCrate::plain("t3dd_base"),
    AppleMobileCrate::plain("t3dd_collections"),
    AppleMobileCrate::plain("t3dd_engine"),
    AppleMobileCrate::plain("t3dd_gpu"),
    AppleMobileCrate::plain("t3dd_gpu_metal"),
    AppleMobileCrate::plain("t3dd_gpu_module"),
    AppleMobileCrate::plain("t3dd_link"),
    AppleMobileCrate::plain("t3dd_metal_bridge"),
    // The conformance suite of the loop names Apple's systems: it sits behind an option.
    AppleMobileCrate {
        name: "t3dd_platform",
        options: &["conformance"],
    },
    AppleMobileCrate::plain("t3dd_present"),
    // The Tracy client and the module that feeds it exist only under this option.
    AppleMobileCrate {
        name: "t3dd_profiling",
        options: &["instrumentation"],
    },
    AppleMobileCrate::plain("t3dd_tasks"),
    AppleMobileCrate::plain("t3dd_topology"),
    AppleMobileCrate::plain("t3dd_user_folders"),
];

/// A crate of the selection `apple_mobile`, and the options of its own behind which code of
/// Apple's phone and tablet systems sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppleMobileCrate {
    /// The crate.
    pub name: &'static str,
    /// Its options (Cargo features) to turn on, all together, in a pass of their own after the
    /// pass with the default options: the code behind them is compiled for the target too
    /// (DEC-142). Empty for a crate without such code.
    pub options: &'static [&'static str],
}

impl AppleMobileCrate {
    /// A crate compiled with its default options only.
    const fn plain(name: &'static str) -> Self {
        Self { name, options: &[] }
    }
}

/// What joins a crate and one of its options in the argument of Cargo that turns it on.
const CRATE_OPTION_SEPARATOR: &str = "/";

/// A crate, and the options of its own a pass turns on.
type CrateOptions<'a> = (&'a str, &'a [&'a str]);

/// The option of Cargo that compiles every target of a package: its library, its tests, its
/// examples and its benchmarks.
const EVERY_TARGET_OPTION: &str = "--all-targets";

/// The option of Cargo that goes on past a crate that fails: every crate that does not depend
/// on it is compiled all the same, and each one that fails is said.
const KEEP_GOING_OPTION: &str = "--keep-going";

/// The targets whose C compiler and archiver are those of the target's own kit, which the
/// build scripts do not find by themselves: each must be named by its variables
/// ([`kit_variables`]), or `dev.target.check` refuses before it compiles anything. The Android
/// kit gives them (`toolchains/llvm/prebuilt/<host>/bin/`: `<target><API level>-clang` and
/// `llvm-ar`); the continuous integration names those of the kit its runner holds.
const KIT_COMPILER_TARGETS: &[&str] = &[ANDROID_TARGET];

/// What the variable that names the C compiler of a target starts with, the target
/// following with `_` for `-`: the convention of the `cc` library the build scripts call.
const C_COMPILER_VARIABLE: &str = "CC_";

/// What the variable that names the archiver of a target starts with, as
/// [`C_COMPILER_VARIABLE`].
const ARCHIVER_VARIABLE: &str = "AR_";

/// The target of the web (DEC-211, DEC-215).
pub const WEB_TARGET: &str = "wasm32-unknown-unknown";

/// The directory, under the workspace root, of the configuration of the analysis for the
/// web target: it refuses what compiles for that target but fails when it runs (the
/// clock, threads, files of the standard library). It takes precedence over any
/// configuration of the analysis the repository has.
const WEB_ANALYSIS_CONFIGURATION: &str = "tools/clippy-web";

/// Where, under the root of a toolchain, the libraries of each target are kept: one
/// directory per target, holding [`TARGET_LIBRARY_DIRECTORY`]. Fixed by the layout of a
/// Rust toolchain.
const TOOLCHAIN_LIBRARIES: &str = "lib/rustlib";

/// The directory of a target, under [`TOOLCHAIN_LIBRARIES`], that holds its standard
/// library once the target is installed.
const TARGET_LIBRARY_DIRECTORY: &str = "lib";

/// The variable that points the analysis at its configuration.
const ANALYSIS_CONFIGURATION_VARIABLE: &str = "CLIPPY_CONF_DIR";

/// The lints of the analysis the web configuration feeds, refused: written once in the check of
/// the rules, which refuses an expectation of one of them, or of a group that holds one, that
/// does not carry a condition false on the web target.
const WEB_ANALYSIS_LINTS: &[&str] = conformity_check::WEB_LIST_LINTS;

/// The option of the compiler that sets a condition of compilation.
const CONDITION_OPTION: &str = "--cfg";

/// The option of the compiler that refuses a lint: its messages are errors.
const DENY_OPTION: &str = "--deny";

/// The condition of compilation the analysis for the web sets, and nothing else sets
/// (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 17). In this analysis a crate of the web
/// target is compiled for the host too, when a crate of macros depends on it; code the web
/// target never compiles states under it that it expects what the lists refuse. Declared once,
/// in the lints of the workspace's manifest.
const WEB_ANALYSIS_CONDITION: &str = "t3dd_web_analysis";

/// The lint of the compiler that says a stated expectation is not met, refused in the
/// analysis for the web: any expectation not met in a crate it analyses stops the step, one
/// stated under [`WEB_ANALYSIS_CONDITION`] whose code no longer calls what the lists refuse
/// as well as one met only when compiling for another target. The refusal names the crate
/// in the refused crates, never a refused call.
const UNMET_EXPECTATION_LINT: &str = "unfulfilled_lint_expectations";

/// What asks Cargo to print what the compiler says as JSON on its standard output, each
/// message with its rendered text, which the tool writes on its error stream for a person:
/// Cargo puts in its JSON only the messages it does not render itself.
const MESSAGE_FORMAT: &str = "--message-format=json";

/// The kind of a message of Cargo that carries a message of the compiler.
const COMPILER_MESSAGE: &str = "compiler-message";

/// The levels of a message of the compiler that refuse a step: an error, and a warning, which the
/// ordinary check refuses too. Refusing warnings in the configuration of Cargo does not do it here:
/// Cargo 1.100 does not fail a build whose messages it gives as JSON for its warnings, so the tool
/// refuses each one it reads.
const REFUSING_LEVELS: &[&str] = &["error", "warning"];

/// The step of `dev.target.check` at which a selection failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetStep {
    /// The compilation for the targets.
    Check,
    /// The analysis: for the web, with its configuration; for Apple's phones and tablets, with
    /// the configuration the workspace's own analysis takes.
    Analysis,
}

impl TargetStep {
    /// The step, as a message names it: the command of Cargo it runs.
    pub fn label(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Analysis => "clippy",
        }
    }
}

/// A selection of `dev.target.check`: which crates, for which targets, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// The crates of `kind = "socle"`, their libraries, for [`PHONE_TARGETS`].
    Foundation,
    /// The crates of [`APPLE_MOBILE_CRATES`], every target of each (their tests among them),
    /// for [`APPLE_MOBILE_TARGETS`], then analysed; then, the same way, those that have
    /// options, with them on.
    AppleMobile,
    /// The crates marked `web-target = true`, their libraries, for [`WEB_TARGET`], then
    /// analysed for the web.
    Web,
}

impl Selection {
    /// The targets it compiles for, in order.
    fn targets(self) -> &'static [&'static str] {
        match self {
            Self::Foundation => PHONE_TARGETS,
            Self::AppleMobile => APPLE_MOBILE_TARGETS,
            Self::Web => &[WEB_TARGET],
        }
    }

    /// The names of the members it takes.
    fn crates(self, members: &[Package]) -> Vec<String> {
        match self {
            Self::Foundation => selected(members, |member| member.is_kind(KIND_SOCLE)),
            Self::AppleMobile => selected(members, |member| {
                APPLE_MOBILE_CRATES
                    .iter()
                    .any(|listed| listed.name == member.name)
            }),
            Self::Web => selected(members, |member| member.web_target),
        }
    }

    /// The crates of `crates` its second pass compiles, each with the options it turns on; none
    /// for a selection without such a pass.
    fn options(self, crates: &[String]) -> Vec<CrateOptions<'static>> {
        match self {
            Self::AppleMobile => APPLE_MOBILE_CRATES
                .iter()
                .filter(|listed| {
                    !listed.options.is_empty() && crates.iter().any(|name| name == listed.name)
                })
                .map(|listed| (listed.name, listed.options))
                .collect(),
            Self::Foundation | Self::Web => Vec::new(),
        }
    }

    /// Whether it compiles every target of its crates, their tests among them: code written
    /// under `cfg(test)` for a system the machine is not would otherwise never be compiled.
    fn every_target(self) -> bool {
        self == Self::AppleMobile
    }

    /// Whether it compiles and analyses all it can: Cargo goes on past a crate that fails, and
    /// every step of every pass runs, so that a crate the list holds is compiled whatever an
    /// unrelated crate of the list does, and the result names every crate refused.
    fn keeps_going(self) -> bool {
        self == Self::AppleMobile
    }

    /// The Cargo command of its analysis of the crates of `chosen`, run at `root` for `target`,
    /// or none when it is not analysed.
    fn analysis(self, root: &Path, target: &str, chosen: &[&str]) -> Option<process::Command> {
        match self {
            Self::Foundation => None,
            Self::AppleMobile => Some(ordinary_analysis(root, target, chosen)),
            Self::Web => Some(web_analysis(root, target, chosen)),
        }
    }
}

/// A call the analysis for the web refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedCall {
    /// The file, as the compiler names it.
    pub file: String,
    /// The line, from 1.
    pub line: u64,
    /// The lint that refused it.
    pub lint: String,
}

/// What `dev.target.check` did for one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetOutcome {
    /// The target.
    pub target: &'static str,
    /// The step that failed, when one did.
    pub failed_step: Option<TargetStep>,
    /// The options turned on in the pass that failed first, as `<crate>/<option>`; empty when
    /// none failed or when the pass with the default options did.
    pub failed_options: Vec<String>,
    /// The crates a step refused, by name.
    pub refused_crates: Vec<String>,
    /// The calls the analysis refused.
    pub refused_calls: Vec<RefusedCall>,
}

impl TargetOutcome {
    /// Nothing done yet for `target`.
    fn new(target: &'static str) -> Self {
        Self {
            target,
            failed_step: None,
            failed_options: Vec::new(),
            refused_crates: Vec::new(),
            refused_calls: Vec::new(),
        }
    }
}

/// What `dev.target.check` did for a selection.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TargetReport {
    /// The crates selected, by name; empty when none is, and then nothing is compiled.
    pub crates: Vec<String>,
    /// Each target compiled for, in its order, with what it refused.
    pub targets: Vec<TargetOutcome>,
}

impl TargetReport {
    /// Whether a step failed for a target.
    pub fn failed(&self) -> bool {
        self.targets
            .iter()
            .any(|outcome| outcome.failed_step.is_some())
    }
}

/// The system the tool runs on, as the marks of features name it; a system that is none of
/// them is refused, the platforms said: its permitted features are not known.
pub fn current_platform() -> Result<&'static str> {
    PLATFORMS
        .iter()
        .copied()
        .find(|platform| *platform == std::env::consts::OS)
        .ok_or_else(|| {
            Error::Usage(format!(
                "this system is none of the platforms the marks of features name ({}): the \
                 features permitted on it are not known",
                PLATFORMS.join(", ")
            ))
        })
}

/// The features permitted on `platform`, for the workspace that contains `directory`.
pub fn permitted_features(directory: &Path, platform: &str) -> Result<Vec<String>> {
    let (_, members) = manifest::read_workspace(directory)?;
    Ok(Features::of(&members).permitted(platform))
}

/// The argument that turns on the features `permitted`, or nothing when there is none.
pub fn features_argument(permitted: &[String]) -> String {
    if permitted.is_empty() {
        String::new()
    } else {
        format!("{FEATURES_OPTION}={}", permitted.join(FEATURE_SEPARATOR))
    }
}

/// Compiles `selection` of the workspace that contains `directory` for its targets, and
/// analyses it when it is analysed. What the compiler says is written on `echo` as it comes.
pub fn check_targets(
    directory: &Path,
    selection: Selection,
    echo: &mut dyn Write,
) -> Result<TargetReport> {
    let (workspace, members) = manifest::read_workspace(directory)?;
    let crates = selection.crates(&members);
    let options = selection.options(&crates);
    target_check(&workspace.root, selection, crates, &options, echo)
}

/// Compiles `crates`, the crates of `selection`, for each of its targets, then, for the web and
/// for Apple's phones and tablets, analyses them. When `options` (crates, each with options of
/// its own) are given, a second pass compiles, then analyses, those crates with them on; a line
/// on `echo` says where it starts. A selection that goes on past a failure
/// ([`Selection::keeps_going`]) runs every step of every pass; another stops at its first
/// failure, and its analysis and second pass wait for the steps before. A selection that holds
/// no crate passes, with nothing compiled, and a line on `echo` says it: it never passes for a
/// check that compiled something. One compilation per target and pass: what a message refuses belongs to the target it was compiled for.
fn target_check(
    root: &Path,
    selection: Selection,
    crates: Vec<String>,
    options: &[CrateOptions<'_>],
    echo: &mut dyn Write,
) -> Result<TargetReport> {
    let targets = selection.targets();
    let mut report = TargetReport {
        crates,
        targets: Vec::new(),
    };
    if report.crates.is_empty() {
        tool_process::say(
            echo,
            &format!(
                "no crate selected for {}: nothing compiled, nothing checked",
                targets.join(", ")
            ),
        )?;
        return Ok(report);
    }
    require_kit_compilers(targets, &|name| {
        std::env::var_os(name).is_some_and(|value| !value.is_empty())
    })?;
    require_targets(root, targets)?;
    // The pass with the default options, then, when options are given, the pass of the crates
    // they name, with them on.
    // Each option as Cargo and the result write it: `<crate>/<option>`.
    let turned_on: Vec<String> = options
        .iter()
        .flat_map(|(name, own)| {
            own.iter()
                .map(move |option| format!("{name}{CRATE_OPTION_SEPARATOR}{option}"))
        })
        .collect();
    let mut passes: Vec<(Vec<&str>, Option<String>)> =
        vec![(report.crates.iter().map(String::as_str).collect(), None)];
    if !options.is_empty() {
        passes.push((
            options.iter().map(|(name, _)| *name).collect(),
            Some(features_argument(&turned_on)),
        ));
    }
    for target in targets {
        let mut outcome = TargetOutcome::new(target);
        for (pass, (names, features)) in passes.iter().enumerate() {
            if features.is_some() {
                // An error stream that cannot be written loses the line, not the pass.
                let _said = writeln!(
                    echo,
                    "dev.target.check: second pass for {target}, options on: {}",
                    turned_on.join(", ")
                )
                .is_ok();
            }
            let chosen = pass_arguments(selection, names, features.as_deref());
            let (mut check, analysis) = pass_commands(root, selection, target, &chosen);
            let failed_before = outcome.failed_step.is_some();
            run_step(TargetStep::Check, &mut check, &mut outcome, echo)?;
            if (outcome.failed_step.is_none() || selection.keeps_going())
                && let Some(mut analysis) = analysis
            {
                run_step(TargetStep::Analysis, &mut analysis, &mut outcome, echo)?;
            }
            if outcome.failed_step.is_some() {
                if pass > 0 && !failed_before {
                    outcome.failed_options.clone_from(&turned_on);
                }
                if !selection.keeps_going() {
                    break;
                }
            }
        }
        report.targets.push(outcome);
    }
    Ok(report)
}

/// The arguments of one pass of `selection` over the crates `names`: `--package` and a name, in
/// turn, the argument that turns on options (`features`) when the pass has one, then the
/// options of the selection (every target, going on past a failure).
fn pass_arguments<'a>(
    selection: Selection,
    names: &[&'a str],
    features: Option<&'a str>,
) -> Vec<&'a str> {
    let mut chosen: Vec<&str> = names
        .iter()
        .flat_map(|name| ["--package", *name])
        .chain(features)
        .collect();
    if selection.every_target() {
        chosen.push(EVERY_TARGET_OPTION);
    }
    if selection.keeps_going() {
        chosen.push(KEEP_GOING_OPTION);
    }
    chosen
}

/// The Cargo commands of one pass of `selection` for `target`, run at `root` with the arguments
/// `chosen` ([`pass_arguments`]): its compilation, and its analysis when the selection is
/// analysed.
fn pass_commands(
    root: &Path,
    selection: Selection,
    target: &str,
    chosen: &[&str],
) -> (process::Command, Option<process::Command>) {
    let mut check = cargo_for_target(root, TargetStep::Check, target);
    check.args(chosen);
    (check, selection.analysis(root, target, chosen))
}

/// The Cargo command of the analysis of the crates of `chosen` (`--package` and a name, in
/// turn, then the options of the selection), run at `root` for `target`, with the configuration
/// the workspace's own analysis takes: its lints, none of the web's.
fn ordinary_analysis(root: &Path, target: &str, chosen: &[&str]) -> process::Command {
    let mut analysis = cargo_for_target(root, TargetStep::Analysis, target);
    analysis.arg("--no-deps").args(chosen);
    analysis
}

/// The Cargo command of the analysis for the web of the crates of `selection` (`--package`
/// and a name, in turn), run at `root` for `target`: the web configuration, the lints it
/// feeds refused, any expectation not met in the crates analysed refused, and the condition
/// of compilation of this analysis set.
fn web_analysis(root: &Path, target: &str, selection: &[&str]) -> process::Command {
    let mut analysis = ordinary_analysis(root, target, selection);
    analysis
        .env(
            ANALYSIS_CONFIGURATION_VARIABLE,
            root.join(WEB_ANALYSIS_CONFIGURATION),
        )
        .arg("--");
    for lint in WEB_ANALYSIS_LINTS.iter().chain([&UNMET_EXPECTATION_LINT]) {
        analysis.args([DENY_OPTION, lint]);
    }
    analysis.args([CONDITION_OPTION, WEB_ANALYSIS_CONDITION]);
    analysis
}

/// The Cargo command of `step`, run at `root` against the lock file, for `target`, its
/// messages read as JSON.
fn cargo_for_target(root: &Path, step: TargetStep, target: &str) -> process::Command {
    let mut command = tool_process::cargo();
    command
        .current_dir(root)
        .args([step.label(), "--locked", MESSAGE_FORMAT, "--target", target]);
    command
}

/// Runs the command of `step` to its end, the rendered messages of the compiler written on
/// `echo` as they come, and their JSON read for the crates and the calls they refuse. A
/// command that fails, or a message that refuses (a warning among them), marks the step failed
/// in `outcome`, unless a step before it failed already: the first that failed is the one said.
/// When the messages cannot be read, Cargo is stopped and waited for before the error
/// ([`tool_process::run_reading`]).
fn run_step(
    step: TargetStep,
    command: &mut process::Command,
    outcome: &mut TargetOutcome,
    echo: &mut dyn Write,
) -> Result<()> {
    let (refused, status) =
        tool_process::run_reading(command, |messages| read_messages(messages, outcome, echo))?;
    if (!status.success() || refused) && outcome.failed_step.is_none() {
        outcome.failed_step = Some(step);
    }
    Ok(())
}

/// Reads the messages of Cargo, one JSON object a line: what the compiler says is rendered on
/// `echo`, and what it refuses is recorded in `outcome`. Whether one of them refused.
fn read_messages(
    lines: impl BufRead,
    outcome: &mut TargetOutcome,
    echo: &mut dyn Write,
) -> Result<bool> {
    let mut refused = false;
    for line in tool_process::output_lines(lines) {
        let line = line.map_err(Error::io(action::READ, CARGO_MESSAGES))?;
        // A line that is not a message (none is expected) has nothing to say.
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if !is_compiler_message(&message) {
            continue;
        }
        if let Some(rendered) = message
            .get("message")
            .and_then(|compiler| compiler.get("rendered"))
            .and_then(Value::as_str)
        {
            // An error stream that cannot be written loses the text, not the record.
            let _echoed = echo.write_all(rendered.as_bytes()).is_ok();
        }
        refused |= read_refusal(&message, outcome);
    }
    Ok(refused)
}

/// Whether a message of Cargo carries a message of the compiler.
fn is_compiler_message(message: &Value) -> bool {
    message.get("reason").and_then(Value::as_str) == Some(COMPILER_MESSAGE)
}

/// Records what a message of Cargo refuses: the crate of an error or of a warning, named by its
/// package (a build script that fails is its package's), and, for a lint of the analysis for
/// the web, the call it names. Whether the message refuses.
fn read_refusal(message: &Value, outcome: &mut TargetOutcome) -> bool {
    if !is_compiler_message(message) {
        return false;
    }
    let Some(compiler) = message.get("message") else {
        return false;
    };
    if !compiler
        .get("level")
        .and_then(Value::as_str)
        .is_some_and(|level| REFUSING_LEVELS.contains(&level))
    {
        return false;
    }
    if let Some(name) = message
        .get("package_id")
        .and_then(Value::as_str)
        .and_then(package_name)
        && !outcome.refused_crates.iter().any(|known| known == name)
    {
        outcome.refused_crates.push(name.to_owned());
    }
    let Some(lint) = compiler
        .get("code")
        .and_then(|code| code.get("code"))
        .and_then(Value::as_str)
        .filter(|code| WEB_ANALYSIS_LINTS.contains(code))
    else {
        return true;
    };
    let primary = compiler
        .get("spans")
        .and_then(Value::as_array)
        .and_then(|spans| {
            spans
                .iter()
                .find(|span| span.get("is_primary").and_then(Value::as_bool) == Some(true))
        });
    if let Some(span) = primary {
        outcome.refused_calls.push(RefusedCall {
            file: span
                .get("file_name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            line: span.get("line_start").and_then(Value::as_u64).unwrap_or(0),
            lint: lint.to_owned(),
        });
    }
    true
}

/// Refuses the first of `targets` whose standard library is not installed for the
/// compiler of the workspace at `root`: the command says so before it compiles anything.
fn require_targets(root: &Path, targets: &[&str]) -> Result<()> {
    let sysroot =
        tool_process::capture(tool_process::compiler(root, &[])?.args(["--print", "sysroot"]))?;
    let sysroot = Path::new(sysroot.trim());
    match targets
        .iter()
        .find(|target| !target_installed(sysroot, target))
    {
        Some(missing) => Err(Error::TargetMissing {
            target: (*missing).to_owned(),
        }),
        None => Ok(()),
    }
}

/// The variables that name the C compiler and the archiver of `target`: the target with `_`
/// for `-`, after [`C_COMPILER_VARIABLE`] and [`ARCHIVER_VARIABLE`].
fn kit_variables(target: &str) -> (String, String) {
    let suffix = target.replace('-', "_");
    (
        format!("{C_COMPILER_VARIABLE}{suffix}"),
        format!("{ARCHIVER_VARIABLE}{suffix}"),
    )
}

/// Refuses the first of `targets` that takes the C compiler of its kit
/// ([`KIT_COMPILER_TARGETS`]) when one of its two variables is not set, as `is_set` reads
/// them: the command says so, and names both, before it compiles anything, instead of a
/// build script failing for want of a compiler in the middle of the compilation.
fn require_kit_compilers(targets: &[&str], is_set: &dyn Fn(&str) -> bool) -> Result<()> {
    for target in targets {
        if !KIT_COMPILER_TARGETS.contains(target) {
            continue;
        }
        let (compiler, archiver) = kit_variables(target);
        if !(is_set(&compiler) && is_set(&archiver)) {
            return Err(Error::KitCompilerMissing {
                target: (*target).to_owned(),
                compiler,
                archiver,
            });
        }
    }
    Ok(())
}

/// Whether the toolchain whose root is `sysroot` holds the standard library of `target`.
fn target_installed(sysroot: &Path, target: &str) -> bool {
    sysroot
        .join(TOOLCHAIN_LIBRARIES)
        .join(target)
        .join(TARGET_LIBRARY_DIRECTORY)
        .is_dir()
}

/// The names of the members `chosen` keeps.
fn selected(members: &[Package], chosen: impl Fn(&Package) -> bool) -> Vec<String> {
    members
        .iter()
        .filter(|member| chosen(member))
        .map(|member| member.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crate_graph::read::ENGINE_DIRECTORY;
    use crate::crate_graph::test_support::TEST_SUPPORT;
    use crate::rust_text::{INNER_ATTRIBUTE, LINE_COMMENT, Strings};
    use crate::test_support::{TemporaryDirectory, package_manifest};
    use crate::workspace::MANIFEST;

    /// The list on a workspace written for the test: a feature tied to macOS is in the
    /// list of macOS only, and a workspace without features gives no argument.
    #[test]
    fn lists_the_features_permitted_on_each_system() -> Result<()> {
        let directory = TemporaryDirectory::create("features");
        directory.write(
            MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"gpu\"]\n",
        );
        directory.write(
            "gpu/Cargo.toml",
            &package_manifest(
                "gpu",
                "[features]\nmetal = []\nplain = []\n\
                 [package.metadata.t3dd.platform-features]\n\
                 metal = { platforms = [\"macos\"], design = \"docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md#4\" }\n",
            ),
        );
        directory.write("gpu/src/lib.rs", "");
        assert_eq!(
            features_argument(&permitted_features(directory.path(), "macos")?),
            "--features=gpu/metal,gpu/plain"
        );
        assert_eq!(
            features_argument(&permitted_features(directory.path(), "linux")?),
            "--features=gpu/plain"
        );
        assert_eq!(features_argument(&[]), "");
        Ok(())
    }

    /// On the real workspace, while no feature is tied to a platform, the list is every
    /// feature on each system: what `--all-features` turned on. The day a feature is
    /// marked, this test fails on purpose: read again what each system now builds and
    /// tests, then change it.
    #[test]
    fn on_this_workspace_the_list_is_every_feature() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (_, members) = manifest::read_workspace(root)?;
        let every: Vec<String> = members
            .iter()
            .flat_map(|member| {
                member
                    .features
                    .iter()
                    .map(|(feature, _)| format!("{}/{feature}", member.name))
            })
            .collect();
        assert!(!every.is_empty(), "the workspace has no feature");
        for platform in PLATFORMS {
            assert_eq!(
                features_argument(&permitted_features(root, platform)?),
                format!("{FEATURES_OPTION}={}", every.join(FEATURE_SEPARATOR)),
                "{platform}"
            );
        }
        Ok(())
    }

    /// The name of the one crate of the workspace [`target_check_of`] writes.
    const WITNESS: &str = "witness";

    /// Runs `dev.target.check` with `selection` on a workspace of one crate, [`WITNESS`],
    /// whose manifest carries `metadata` and whose library is `source`: what it reports. The
    /// selection `apple_mobile` names the witness. Any error, a missing target among them, is
    /// the test's.
    fn target_check_of(
        label: &str,
        selection: Selection,
        metadata: &str,
        source: &str,
    ) -> Result<TargetReport> {
        target_check_with_options_of(label, selection, metadata, source, &[])
    }

    /// As [`target_check_of`], the selection `apple_mobile` turning on `options` of the witness
    /// (`witness/<option>`) in its second pass.
    fn target_check_with_options_of(
        label: &str,
        selection: Selection,
        metadata: &str,
        source: &str,
        options: &[&str],
    ) -> Result<TargetReport> {
        let directory = TemporaryDirectory::create(label);
        directory.write(
            MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"witness\"]\n",
        );
        directory.write(
            "witness/Cargo.toml",
            &package_manifest(WITNESS, &format!("[package.metadata.t3dd]\n{metadata}\n")),
        );
        directory.write("witness/src/lib.rs", &format!("//! A witness.\n{source}"));
        // The configuration of the analysis for the web, as the repository writes it.
        let configuration = bench_runner::test_support::repository_root()
            .join(WEB_ANALYSIS_CONFIGURATION)
            .join("clippy.toml");
        let text = std::fs::read_to_string(&configuration)
            .map_err(Error::io(action::READ, &configuration))?;
        directory.write(&format!("{WEB_ANALYSIS_CONFIGURATION}/clippy.toml"), &text);
        directory.generate_lock_file()?;
        let (workspace, members) = manifest::read_workspace(directory.path())?;
        // The list of `apple_mobile` names crates of the engine: the witness stands for them,
        // with `options` for theirs.
        let (crates, options): (_, Vec<CrateOptions<'_>>) = if selection == Selection::AppleMobile {
            let own = if options.is_empty() {
                Vec::new()
            } else {
                vec![(WITNESS, options)]
            };
            (vec![WITNESS.to_owned()], own)
        } else {
            (selection.crates(&members), Vec::new())
        };
        target_check(
            &workspace.root,
            selection,
            crates,
            &options,
            &mut std::io::stderr(),
        )
    }

    /// The option that goes on past a crate that fails is among the arguments of the compilation
    /// and of the analysis of both passes of `apple_mobile`, before the options of the compiler,
    /// and absent from every command of `socle` and `web`: read on the commands themselves,
    /// whatever order Cargo compiles in.
    #[test]
    fn only_apple_mobile_goes_on_past_a_failure_in_every_command() {
        let root = Path::new("root");
        for selection in [
            Selection::Foundation,
            Selection::AppleMobile,
            Selection::Web,
        ] {
            let target = selection.targets()[0];
            for features in [None, Some("--features=witness/phone")] {
                let chosen = pass_arguments(selection, &[WITNESS], features);
                let (check, analysis) = pass_commands(root, selection, target, &chosen);
                if selection == Selection::AppleMobile {
                    assert!(analysis.is_some(), "{selection:?} is analysed");
                }
                for command in std::iter::once(&check).chain(analysis.as_ref()) {
                    let arguments: Vec<&std::ffi::OsStr> = command.get_args().collect();
                    let cargo_arguments = arguments
                        .iter()
                        .position(|argument| *argument == "--")
                        .map_or(arguments.as_slice(), |end| &arguments[..end]);
                    assert_eq!(
                        cargo_arguments.contains(&std::ffi::OsStr::new(KEEP_GOING_OPTION)),
                        selection == Selection::AppleMobile,
                        "{selection:?}, {features:?}: {arguments:?}"
                    );
                }
            }
        }
    }

    /// The analysis for the web sets its condition of compilation among the options it gives
    /// the compiler, and refuses an expectation not met.
    #[test]
    fn the_web_analysis_sets_its_condition() {
        let analysis = web_analysis(Path::new("root"), WEB_TARGET, &["--package", "witness"]);
        let arguments: Vec<&std::ffi::OsStr> = analysis.get_args().collect();
        let Some(compiler) = arguments
            .iter()
            .position(|argument| *argument == "--")
            .and_then(|separator| arguments.get(separator + 1..))
        else {
            panic!("no options for the compiler: {arguments:?}");
        };
        for options in [
            [CONDITION_OPTION, WEB_ANALYSIS_CONDITION],
            [DENY_OPTION, UNMET_EXPECTATION_LINT],
        ] {
            assert!(
                compiler
                    .windows(options.len())
                    .any(|given| given == options),
                "{options:?} in {compiler:?}"
            );
        }
    }

    /// Nothing else sets the condition of the analysis for the web: the compilation of the
    /// `check` step does not; the name of the condition is written once in the sources of the
    /// tool (`xtask/src`), in [`WEB_ANALYSIS_CONDITION`], which only this module can name, the
    /// analysis being the one other command it builds; and neither the configuration of Cargo
    /// (`.cargo/config.toml`, when there is one), nor `tools/check.sh`, nor the workflow of the
    /// continuous integration writes it. Read from the root of the workspace, wherever the test
    /// runs from.
    #[test]
    fn nothing_else_sets_the_web_analysis_condition() -> Result<()> {
        let check = cargo_for_target(Path::new("root"), TargetStep::Check, WEB_TARGET);
        let arguments: Vec<&std::ffi::OsStr> = check.get_args().collect();
        assert!(
            !arguments.iter().any(
                |argument| *argument == CONDITION_OPTION || *argument == WEB_ANALYSIS_CONDITION
            ),
            "{arguments:?}"
        );
        let tool = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = bench_runner::test_support::repository_root();
        let mut read = vec![
            root.join("tools/check.sh"),
            root.join(".github/workflows/ci.yml"),
        ];
        let cargo_configuration = root.join(".cargo/config.toml");
        if cargo_configuration.is_file() {
            read.push(cargo_configuration);
        }
        read.extend(crate::math_api::rust_files(&tool.join("src"))?);
        let mut found = Vec::new();
        for path in read {
            let text = std::fs::read_to_string(&path).map_err(Error::io(action::READ, &path))?;
            found.extend(text.matches(WEB_ANALYSIS_CONDITION).map(|_| path.clone()));
        }
        assert!(
            matches!(found.as_slice(), [only] if only.ends_with("xtask/src/features.rs")),
            "{WEB_ANALYSIS_CONDITION} written in {found:?}"
        );
        Ok(())
    }

    /// Run by the `web-target` step, where the continuous integration installs the target:
    /// a crate of the web target that reads the clock or a file is refused, with the call and
    /// its line; a clean one passes, and so does one that expects the refusal under the
    /// condition of the analysis, which reaches the compiler; one that states the expectation
    /// where it calls nothing is refused. Every witness declares the condition, as every crate of
    /// the workspace does in its lints: the witnesses are judged as those crates are, a warning
    /// refusing the step.
    #[test]
    #[ignore = "run by the web-target step: needs the wasm32-unknown-unknown target"]
    fn web_target_refuses_what_fails_on_the_web() -> Result<()> {
        let marked = "web-target = true";
        let clean = "/// Twice.\npub fn twice(value: u32) -> u32 {\n    value * 2\n}\n";
        // The condition declared as the workspace declares it, so that the compilation without
        // it does not warn of an unknown condition.
        let declared = format!(
            "{marked}\n[lints.rust]\n\
             unexpected_cfgs = {{ level = \"warn\", check-cfg = [\"cfg({WEB_ANALYSIS_CONDITION})\"] }}"
        );
        // The witness is compiled for the web only, so its expectation takes the condition of
        // the analysis alone; code of the engine always takes the condition of the host too.
        let expectation = format!(
            "#[cfg_attr({WEB_ANALYSIS_CONDITION}, \
             expect(clippy::disallowed_methods, reason = \"a witness\"))]"
        );
        let expected = format!(
            "/// Now.\n{expectation}\n\
             pub fn now() -> std::time::Instant {{\n    std::time::Instant::now()\n}}\n"
        );
        let stated = target_check_of("web-expected", Selection::Web, &declared, &expected)?;
        assert!(!stated.failed(), "{stated:?}");
        // The same expectation, on a function that calls nothing the lists refuse.
        let unmet = format!(
            "/// Twice.\n{expectation}\npub fn twice(value: u32) -> u32 {{\n    value * 2\n}}\n"
        );
        let report = target_check_of("web-unmet", Selection::Web, &declared, &unmet)?;
        let [refused] = report.targets.as_slice() else {
            panic!("one target, not {report:?}");
        };
        assert_eq!(
            refused.failed_step,
            Some(TargetStep::Analysis),
            "{refused:?}"
        );
        assert_eq!(refused.refused_crates, ["witness"], "{refused:?}");
        // Refused for its expectation, which is no call: a refusal of the lists would name one.
        assert!(refused.refused_calls.is_empty(), "{refused:?}");
        let clock = "/// Now.\npub fn now() -> std::time::Instant {\n    \
                     std::time::Instant::now()\n}\n";
        let file = "/// Read.\npub fn read() -> Vec<u8> {\n    \
                    std::fs::read(\"a\").unwrap_or_default()\n}\n";
        let passed = target_check_of("web-clean", Selection::Web, &declared, clean)?;
        assert!(!passed.failed(), "{passed:?}");
        assert_eq!(passed.crates, ["witness"]);
        assert_eq!(passed.targets.len(), 1);
        // Both compile for the web: the analysis refuses them, at the line of the call.
        for (label, source) in [("web-clock", clock), ("web-file", file)] {
            let report = target_check_of(label, Selection::Web, &declared, source)?;
            let [refused] = report.targets.as_slice() else {
                panic!("{label}: one target, not {report:?}");
            };
            assert_eq!(refused.target, WEB_TARGET, "{label}");
            assert_eq!(refused.failed_step, Some(TargetStep::Analysis), "{label}");
            assert_eq!(refused.refused_crates, ["witness"], "{label}");
            assert!(
                refused
                    .refused_calls
                    .iter()
                    .any(|call| call.file.ends_with("lib.rs") && call.line == 4),
                "{label}: {refused:?}"
            );
        }
        Ok(())
    }

    /// Run by the `mobile-targets` step, where the continuous integration installs the
    /// targets: a crate of the foundation that calls what one system only has, unguarded,
    /// is refused; a clean one passes.
    #[test]
    #[ignore = "run by the mobile-targets step: needs the phone targets"]
    fn phone_targets_refuse_an_unguarded_system_call() -> Result<()> {
        let socle = "kind = \"socle\"";
        let clean = "/// Twice.\npub fn twice(value: u32) -> u32 {\n    value * 2\n}\n";
        let unguarded = "/// What macOS adds to a file's metadata.\n\
                         pub use std::os::macos::fs::MetadataExt;\n";
        let passed = target_check_of("phone-clean", Selection::Foundation, socle, clean)?;
        assert!(!passed.failed(), "{passed:?}");
        let report = target_check_of("phone-unguarded", Selection::Foundation, socle, unguarded)?;
        let targets: Vec<&str> = report
            .targets
            .iter()
            .map(|outcome| outcome.target)
            .collect();
        assert_eq!(targets, PHONE_TARGETS);
        // Neither phone system has what macOS adds: each target refuses the crate.
        for refused in &report.targets {
            assert_eq!(refused.failed_step, Some(TargetStep::Check), "{refused:?}");
            assert_eq!(refused.refused_crates, ["witness"], "{refused:?}");
        }
        Ok(())
    }

    /// Run by the `mobile-targets` step, where the continuous integration installs the
    /// targets: a crate of the selection `apple_mobile` that calls what macOS only has,
    /// unguarded, is refused at the compilation, in its library as in its tests; one that the
    /// analysis warns of is refused at the analysis; a clean one passes both; and the selection
    /// goes on past a crate that fails ([`apple_mobile_goes_on_past_a_crate_that_fails`]).
    #[test]
    #[ignore = "run by the mobile-targets step: needs the aarch64-apple-ios target"]
    fn apple_mobile_target_refuses_an_unguarded_system_call() -> Result<()> {
        let clean = "/// Twice.\npub fn twice(value: u32) -> u32 {\n    value * 2\n}\n";
        let passed = target_check_of("apple-clean", Selection::AppleMobile, "", clean)?;
        assert!(!passed.failed(), "{passed:?}");
        assert_eq!(passed.crates, [WITNESS]);
        let targets: Vec<&str> = passed
            .targets
            .iter()
            .map(|outcome| outcome.target)
            .collect();
        assert_eq!(targets, APPLE_MOBILE_TARGETS);
        let unguarded = "/// What macOS adds to a file's metadata.\n\
                         pub use std::os::macos::fs::MetadataExt;\n";
        // The same call in the tests only: refused because the selection compiles them too.
        let in_tests = format!(
            "{clean}#[cfg(test)]\nmod tests {{\n    use std::os::macos::fs::MetadataExt as _;\n}}\n"
        );
        // A `return` the analysis finds needless: the compilation passes, the analysis warns.
        let needless = "/// Twice.\npub fn twice(value: u32) -> u32 {\n    return value * 2;\n}\n";
        for (label, source, step) in [
            ("apple-unguarded", unguarded, TargetStep::Check),
            ("apple-in-tests", in_tests.as_str(), TargetStep::Check),
            ("apple-analysis", needless, TargetStep::Analysis),
        ] {
            let report = target_check_of(label, Selection::AppleMobile, "", source)?;
            let [refused] = report.targets.as_slice() else {
                panic!("{label}: one target, not {report:?}");
            };
            assert_eq!(refused.failed_step, Some(step), "{label}: {refused:?}");
            assert!(refused.failed_options.is_empty(), "{label}: {refused:?}");
            assert_eq!(refused.refused_crates, [WITNESS], "{label}: {refused:?}");
        }
        // The same call behind an option of the witness: the pass with the default options does
        // not compile it, the pass with the option on refuses it, and says so.
        let optioned = "[features]\nphone = []";
        let behind = format!(
            "{clean}#[cfg(feature = \"phone\")]\npub use std::os::macos::fs::MetadataExt;\n"
        );
        let report = target_check_with_options_of(
            "apple-option",
            Selection::AppleMobile,
            optioned,
            &behind,
            &["phone"],
        )?;
        let [refused] = report.targets.as_slice() else {
            panic!("one target, not {report:?}");
        };
        assert_eq!(refused.failed_step, Some(TargetStep::Check), "{refused:?}");
        assert_eq!(refused.failed_options, ["witness/phone"], "{refused:?}");
        assert_eq!(refused.refused_crates, [WITNESS], "{refused:?}");
        let passed = target_check_with_options_of(
            "apple-option-clean",
            Selection::AppleMobile,
            optioned,
            clean,
            &["phone"],
        )?;
        assert!(!passed.failed(), "{passed:?}");
        apple_mobile_goes_on_past_a_crate_that_fails(clean, unguarded)
    }

    /// Two crates of the selection `apple_mobile` without a link between them: the witness, whose
    /// library is `faulty`, and `sound`, whose library is `clean`, reached by Cargo only after a
    /// chain of two crates it depends on. The selection goes on past the witness: `sound` is
    /// compiled for the target all the same (its metadata written in this run), and the witness
    /// alone is named.
    fn apple_mobile_goes_on_past_a_crate_that_fails(clean: &str, faulty: &str) -> Result<()> {
        let started = std::time::SystemTime::now();
        let directory = TemporaryDirectory::create("apple-keep-going");
        directory.write(
            MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"witness\", \"sound\", \"first\", \"second\"]\n",
        );
        // Each crate of the chain calls the next, so that none of them warns of a dependency
        // left unused.
        let calls = |next: &str| {
            format!(
                "/// Four times.\npub fn four(value: u32) -> u32 {{\n    {next}::twice(value) * 2\n}}\n"
            )
        };
        let sound = calls("first");
        let first = format!("{clean}{}", calls("second"));
        for (name, tables, source) in [
            (WITNESS, "", faulty),
            (
                "sound",
                "[dependencies]\nfirst = { path = \"../first\" }\n",
                sound.as_str(),
            ),
            (
                "first",
                "[dependencies]\nsecond = { path = \"../second\" }\n",
                first.as_str(),
            ),
            ("second", "", clean),
        ] {
            directory.write(
                &format!("{name}/Cargo.toml"),
                &package_manifest(name, tables),
            );
            directory.write(
                &format!("{name}/src/lib.rs"),
                &format!("//! A crate.\n{source}"),
            );
        }
        directory.generate_lock_file()?;
        let (workspace, _) = manifest::read_workspace(directory.path())?;
        let report = target_check(
            &workspace.root,
            Selection::AppleMobile,
            vec![WITNESS.to_owned(), "sound".to_owned()],
            &[],
            &mut std::io::stderr(),
        )?;
        let [refused] = report.targets.as_slice() else {
            panic!("one target, not {report:?}");
        };
        assert_eq!(refused.failed_step, Some(TargetStep::Check), "{refused:?}");
        assert_eq!(refused.refused_crates, [WITNESS], "{refused:?}");
        // The metadata Cargo writes for `sound` when it compiles it for the target, in this run,
        // wherever its build directory puts it under the target directory.
        let mut folders = vec![workspace.target_directory.clone()];
        let mut compiled = false;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).map_err(Error::io(action::READ, &folder))? {
                let entry = entry.map_err(Error::io(action::READ, &folder))?;
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if path.is_dir() {
                    folders.push(path);
                } else if name.starts_with("libsound-")
                    && name.ends_with(".rmeta")
                    && path.to_string_lossy().contains(IOS_TARGET)
                    && entry
                        .metadata()
                        .and_then(|metadata| metadata.modified())
                        .is_ok_and(|modified| modified >= started)
                {
                    compiled = true;
                }
            }
        }
        assert!(compiled, "sound was not compiled for {IOS_TARGET}");
        Ok(())
    }

    /// On the real workspace, the selection `apple_mobile` holds every crate of its list, the
    /// Metal layer among them, compiled with their tests for the target of iOS and iPadOS: a
    /// crate of the list renamed or removed would otherwise leave the step passing with less
    /// compiled.
    #[test]
    fn apple_mobile_selection_holds_the_metal_layer() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (_, members) = manifest::read_workspace(root)?;
        let mut crates = Selection::AppleMobile.crates(&members);
        crates.sort_unstable();
        let mut listed: Vec<&str> = APPLE_MOBILE_CRATES
            .iter()
            .map(|listed| listed.name)
            .collect();
        listed.sort_unstable();
        assert_eq!(crates, listed);
        assert!(
            crates.iter().any(|name| name == "t3dd_metal_bridge"),
            "{crates:?}"
        );
        let conformance: &[&str] = &["conformance"];
        let instrumentation: &[&str] = &["instrumentation"];
        assert_eq!(
            Selection::AppleMobile.options(&crates),
            [
                ("t3dd_platform", conformance),
                ("t3dd_profiling", instrumentation)
            ]
        );
        assert!(Selection::Foundation.options(&crates).is_empty());
        assert_eq!(Selection::AppleMobile.targets(), ["aarch64-apple-ios"]);
        assert!(Selection::AppleMobile.every_target());
        Ok(())
    }

    /// The marks of code compiled for iOS and iPadOS, in a Rust source or a manifest, whitespace
    /// left out: a condition on the system, or on the vendor (true on macOS as well). Read in the
    /// whole text, comments and strings included.
    const APPLE_MOBILE_MARKS: &[&str] = &["target_os=\"ios\"", "target_vendor=\"apple\""];

    /// The mark of a manifest only: the name of an iOS target, in a table
    /// `[target.<target>.…]`. Not sought in a Rust source, where a comment or a string that
    /// names the target is no code of it.
    const APPLE_MOBILE_TARGET_MARK: &str = "-apple-ios";

    /// The text that names an option of the crate in a condition, whitespace left out.
    const OPTION_CONDITION: &str = "feature=\"";

    /// The word that, before an opening parenthesis, makes all it holds a condition that must be
    /// false: an option named inside is one that must be off.
    const NEGATION: &str = "not";

    /// The word that, before an opening parenthesis, makes all it holds a condition of which
    /// one operand is enough.
    const ALTERNATIVE: &str = "any";

    /// The condition that holds when a crate is compiled for its tests: the first pass of the
    /// selection compiles every target (`--all-targets`), so it holds there.
    const TEST_CONDITION: &str = "test";

    /// The keyword that declares a module.
    const MODULE_KEYWORD: &str = "mod";

    /// What opens a block comment, and what closes it.
    const BLOCK_COMMENT: (&str, &str) = ("/*", "*/");

    /// The files whose module is the folder that holds them, or the root of their crate: no
    /// declaration `mod <name>` names them.
    const MODULE_ROOT_FILES: &[&str] = &["lib", "main", "mod"];

    /// What the guard of the selection `apple_mobile` found in a workspace.
    #[derive(Debug, Default)]
    struct AppleMobileGuard {
        /// The files of a crate of the engine, not a tool and not in the list, that carry a mark:
        /// code of iOS and iPadOS that no selection compiles with its tests. Relative to the root
        /// of the workspace, with `/` between its parts.
        unlisted: Vec<String>,
        /// The marked Rust files of a crate of the list whose module sits behind an option of the
        /// crate the list does not turn on, as `<file>: <option>`: code the selection never
        /// compiles.
        behind_options: Vec<String>,
        /// The crates of the list that carry no mark, or are not crates of the engine: the list
        /// is out of date.
        unmarked: Vec<String>,
        /// The options of the list that are none of their crate's, as `<crate>/<option>`.
        unknown_options: Vec<String>,
        /// How many files were read.
        files_read: usize,
    }

    /// The options a condition text asks for: each name after [`OPTION_CONDITION`], but those
    /// inside a parenthesis opened by [`NEGATION`], at any depth (`not(any(feature = …))`
    /// among them), which must be off, and [`TEST_SUPPORT`] inside an [`ALTERNATIVE`] one of
    /// whose own operands is [`TEST_CONDITION`], at any depth (`any(test, all(feature = …))`
    /// among them): the aids of the tests, which the first pass compiles with the tests and no
    /// shipped build holds. Any other option there is asked for: the first pass never compiles
    /// that code in a library with the option on and without the tests. Whitespace is left out
    /// first.
    fn options_named(condition: &str) -> Vec<String> {
        let condition = without_whitespace(condition);
        let mut options = Vec::new();
        for (at, _) in condition.match_indices(OPTION_CONDITION) {
            // The parentheses open before the option, each with the place it opens at.
            let mut open: Vec<usize> = Vec::new();
            for (index, character) in condition[..at].char_indices() {
                match character {
                    '(' => open.push(index),
                    ')' => {
                        open.pop();
                    }
                    _ => {}
                }
            }
            let name = &condition[at + OPTION_CONDITION.len()..];
            let Some(name) = name.find('"').map(|end| &name[..end]) else {
                continue;
            };
            let met_without_it = open.iter().any(|&index| {
                let before = &condition[..index];
                before.ends_with(NEGATION)
                    || (name == TEST_SUPPORT
                        && before.ends_with(ALTERNATIVE)
                        && holds_operand(&condition[index + 1..], TEST_CONDITION))
            });
            if !met_without_it {
                options.push(name.to_owned());
            }
        }
        options
    }

    /// Whether `operand` is one of the operands of the parenthesis whose content starts
    /// `content`: those between its commas at its own depth, up to the parenthesis that closes
    /// it. Whitespace is already left out.
    fn holds_operand(content: &str, operand: &str) -> bool {
        let mut depth = 0_usize;
        let mut start = 0;
        for (index, character) in content.char_indices() {
            match character {
                '(' => depth += 1,
                ')' if depth == 0 => return &content[start..index] == operand,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    if &content[start..index] == operand {
                        return true;
                    }
                    start = index + 1;
                }
                _ => {}
            }
        }
        false
    }

    /// `text`, a source of Rust, without its comments, each a space: what a comment holds (a
    /// parenthesis left open, a `;`) is no part of a condition. A string, raw or not, and a
    /// character between apostrophes are kept whole, whatever they hold.
    fn without_comments(text: &str) -> String {
        let mut kept = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let after_word = kept
                .chars()
                .next_back()
                .is_some_and(|before| before.is_alphanumeric() || before == '_');
            let length = if rest.starts_with(LINE_COMMENT) {
                rest = rest.find('\n').map_or("", |end| &rest[end..]);
                continue;
            } else if rest.starts_with(BLOCK_COMMENT.0) {
                rest = &rest[block_comment_length(rest)..];
                kept.push(' ');
                continue;
            } else if let Some(length) = raw_string_length(rest).filter(|_| !after_word) {
                length
            } else if first == '"' {
                let mut strings = Strings::default();
                rest.char_indices()
                    .find(|&(_, character)| !strings.holds(character))
                    .map_or(rest.len(), |(end, _)| end)
            } else if first == '\'' {
                character_length(rest)
            } else {
                first.len_utf8()
            };
            kept.push_str(&rest[..length]);
            rest = &rest[length..];
        }
        kept
    }

    /// The length of the block comment `text` starts with, those it holds included; the whole
    /// text when it is not closed.
    fn block_comment_length(text: &str) -> usize {
        let (opening, closing) = BLOCK_COMMENT;
        let mut depth = 0_usize;
        let mut at = 0;
        while let Some(rest) = text.get(at..).filter(|rest| !rest.is_empty()) {
            if rest.starts_with(opening) {
                depth += 1;
                at += opening.len();
            } else if rest.starts_with(closing) {
                depth -= 1;
                at += closing.len();
                if depth == 0 {
                    return at;
                }
            } else {
                at += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        text.len()
    }

    /// The length of the raw string `text` starts with (`r"…"`, `r#"…"#`), if it starts with
    /// one.
    fn raw_string_length(text: &str) -> Option<usize> {
        let after = text.strip_prefix('r')?;
        let content = after.trim_start_matches('#');
        let marks = &after[..after.len() - content.len()];
        let content = content.strip_prefix('"')?;
        let closing = format!("\"{marks}");
        let end = content
            .find(&closing)
            .map_or(content.len(), |end| end + closing.len());
        Some(text.len() - content.len() + end)
    }

    /// The length of the character between apostrophes `text` starts with, or of the lone
    /// apostrophe of a lifetime.
    fn character_length(text: &str) -> usize {
        let mut characters = text.char_indices().skip(1);
        match (characters.next(), characters.next()) {
            // An escape: to the apostrophe after the character escaped.
            (Some((_, '\\')), Some(_)) => characters
                .find(|&(_, character)| character == '\'')
                .map_or(text.len(), |(end, _)| end + 1),
            (Some(_), Some((end, '\''))) => end + 1,
            _ => 1,
        }
    }

    /// The inner attributes at the head of `text`, a source without its comments: those that
    /// apply to the whole file. An inner attribute further down belongs to a module written
    /// inside.
    fn head_attributes(text: &str) -> Vec<&str> {
        let mut attributes = Vec::new();
        let mut rest = text.trim_start();
        loop {
            if !rest.starts_with(INNER_ATTRIBUTE) {
                break;
            }
            let end = attribute_end(rest);
            attributes.push(&rest[..end]);
            rest = rest[end..].trim_start();
        }
        attributes
    }

    /// The length of the attribute `text` starts with, to its closing `]`: brackets are counted,
    /// and a string between quotes (an escaped quote in it included) is skipped. The whole text
    /// when the attribute is not closed.
    fn attribute_end(text: &str) -> usize {
        let mut depth = 0_usize;
        let mut strings = Strings::default();
        for (index, character) in text.char_indices() {
            if strings.holds(character) {
                continue;
            }
            match character {
                '[' => depth += 1,
                ']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return index + character.len_utf8();
                    }
                }
                _ => {}
            }
        }
        text.len()
    }

    /// Where `text` declares the module `module`: the start of each `mod <module>` that is a
    /// whole word, followed by `;` or `{`.
    fn module_declarations(text: &str, module: &str) -> Vec<usize> {
        let is_word = |character: char| character.is_alphanumeric() || character == '_';
        text.match_indices(MODULE_KEYWORD)
            .map(|(at, _)| at)
            .filter(|&at| {
                if text[..at].chars().next_back().is_some_and(is_word) {
                    return false;
                }
                let after = &text[at + MODULE_KEYWORD.len()..];
                let name = after.trim_start();
                if name.len() == after.len() {
                    return false;
                }
                let end = name
                    .find(|character| !is_word(character))
                    .unwrap_or(name.len());
                name[..end] == *module && name[end..].trim_start().starts_with([';', '{'])
            })
            .collect()
    }

    /// The options that gate the module of the Rust file `relative` (to its crate's folder),
    /// whose text is `text`, among `texts`, the files of its crate, all without their comments
    /// ([`without_comments`]): the conditions of the inner
    /// attributes at the head of the file, and those written before each declaration
    /// `mod <name>` of its module or of a module that holds it, back to the end of the item
    /// before. A condition elsewhere in a file is not read.
    fn gating_options(relative: &Path, text: &str, texts: &[String]) -> Vec<String> {
        let mut options = Vec::new();
        for attribute in head_attributes(text) {
            options.extend(options_named(attribute));
        }
        // The first folder (`src`, `tests`…) holds the roots of the crate's targets.
        let modules = relative
            .components()
            .skip(1)
            .filter_map(|part| Path::new(part.as_os_str()).file_stem())
            .filter_map(|stem| stem.to_str())
            .filter(|stem| !MODULE_ROOT_FILES.contains(stem));
        for module in modules {
            for text in texts {
                for at in module_declarations(text, module) {
                    let before = &text[..at];
                    let start = before.rfind([';', '}', '{']).map_or(0, |end| end + 1);
                    options.extend(options_named(&before[start..]));
                }
            }
        }
        options.sort_unstable();
        options.dedup();
        options
    }

    /// Reads the manifest and every Rust file of each crate of the engine (under
    /// [`ENGINE_DIRECTORY`]) of the workspace that contains `directory`, the crates of the tools
    /// left out (never in a program a host runs), for [`APPLE_MOBILE_MARKS`], and the manifest
    /// for [`APPLE_MOBILE_TARGET_MARK`] too, whitespace left out on both sides: a condition
    /// written `target_os="ios"` in a manifest, which `rustfmt` never formats, is a mark too, and
    /// so is one between escaped quotes in a key of a manifest. `listed` stands for
    /// [`APPLE_MOBILE_CRATES`]. No crate is left out for being of the foundation, or reached by
    /// it: the selection `socle` compiles the libraries of the foundation, never their tests.
    fn apple_mobile_guard(
        directory: &Path,
        listed: &[AppleMobileCrate],
    ) -> Result<AppleMobileGuard> {
        let (workspace, members) = manifest::read_workspace(directory)?;
        let engine = workspace.root.join(ENGINE_DIRECTORY);
        let mut guard = AppleMobileGuard::default();
        let mut marked = Vec::new();
        for member in &members {
            if !member.manifest.starts_with(&engine) || member.is_kind(manifest::KIND_TOOL) {
                continue;
            }
            let Some(folder) = member.manifest.parent() else {
                continue;
            };
            let listing = listed.iter().find(|listing| listing.name == member.name);
            if let Some(listing) = listing {
                for option in listing.options {
                    if !member.features.iter().any(|(name, _)| name == option) {
                        guard
                            .unknown_options
                            .push(format!("{}{CRATE_OPTION_SEPARATOR}{option}", member.name));
                    }
                }
            }
            let manifest_text = std::fs::read_to_string(&member.manifest)
                .map_err(Error::io(action::READ, &member.manifest))?;
            guard.files_read += 1;
            let manifest_bare = without_whitespace(&manifest_text).replace("\\\"", "\"");
            let relative_of = |path: &Path| {
                path.strip_prefix(&workspace.root)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .replace('\\', "/")
            };
            let mut files = Vec::new();
            if APPLE_MOBILE_MARKS
                .iter()
                .chain([&APPLE_MOBILE_TARGET_MARK])
                .any(|mark| manifest_bare.contains(mark))
            {
                files.push(relative_of(&member.manifest));
            }
            let sources = crate::math_api::rust_files(folder)?;
            let mut texts = Vec::new();
            for path in &sources {
                let text = std::fs::read_to_string(path).map_err(Error::io(action::READ, path))?;
                guard.files_read += 1;
                texts.push(text);
            }
            // The marks are sought in the comments too; the conditions are not.
            let code: Vec<String> = texts.iter().map(|text| without_comments(text)).collect();
            for ((path, text), own_code) in sources.iter().zip(&texts).zip(&code) {
                let bare = without_whitespace(text);
                if !APPLE_MOBILE_MARKS.iter().any(|mark| bare.contains(mark)) {
                    continue;
                }
                files.push(relative_of(path));
                let Some(listing) = listing else {
                    continue;
                };
                let relative = path.strip_prefix(folder).unwrap_or(path);
                for option in gating_options(relative, own_code, &code) {
                    if !listing.options.contains(&option.as_str()) {
                        guard
                            .behind_options
                            .push(format!("{}: {option}", relative_of(path)));
                    }
                }
            }
            if files.is_empty() {
                continue;
            }
            marked.push(member.name.as_str());
            if listing.is_none() {
                guard.unlisted.extend(files);
            }
        }
        guard.unmarked = listed
            .iter()
            .filter(|listing| !marked.contains(&listing.name))
            .map(|listing| listing.name.to_owned())
            .collect();
        Ok(guard)
    }

    /// `text` without its whitespace.
    fn without_whitespace(text: &str) -> String {
        text.split_whitespace().collect()
    }

    /// On the real workspace, [`APPLE_MOBILE_CRATES`] is exactly the crates of the engine that
    /// carry code of iOS and iPadOS, with the options behind which such code sits: each of them
    /// is compiled with its tests by the step `mobile-targets`, and each crate of the list
    /// carries such code. A crate that gains code for those systems fails here: add it to the
    /// list; code put behind an option fails here: add the option to its crate; a crate of the
    /// list that loses it, or is renamed, and an option that is none of its crate's, fail here
    /// too.
    #[test]
    fn every_engine_crate_with_code_of_apple_mobile_systems_is_compiled_for_them() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let guard = apple_mobile_guard(root, APPLE_MOBILE_CRATES)?;
        assert!(guard.files_read > 0, "no file read: {guard:?}");
        assert!(
            guard.unlisted.is_empty(),
            "code of iOS and iPadOS that mobile-targets never compiles with its tests: {:?}",
            guard.unlisted
        );
        assert!(
            guard.behind_options.is_empty(),
            "code of iOS and iPadOS behind an option APPLE_MOBILE_CRATES does not turn on: {:?}",
            guard.behind_options
        );
        assert!(
            guard.unmarked.is_empty(),
            "crates of APPLE_MOBILE_CRATES without code of iOS and iPadOS, or not crates of the \
             engine (renamed, removed, or a tool): {:?}",
            guard.unmarked
        );
        assert!(
            guard.unknown_options.is_empty(),
            "options of APPLE_MOBILE_CRATES that are none of their crate's: {:?}",
            guard.unknown_options
        );
        Ok(())
    }

    /// The guard on a workspace written for the test: a crate of the foundation is not left
    /// out, nor one it reaches through an optional dependency; a condition written without
    /// spaces, in a source or in a manifest, is a mark, and so is one between escaped quotes in
    /// a manifest, and the name of the target in a manifest, but not in a comment of a Rust
    /// file; code behind an option the list does not turn on is said, and not when it does, nor
    /// behind an option that must be off; a crate of the list without a mark, and an option
    /// that is none of its crate's, are said; a tool is left out.
    #[test]
    fn the_apple_mobile_guard_sees_each_fault() -> Result<()> {
        let directory = TemporaryDirectory::create("apple-mobile-guard");
        directory.write(
            MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
        );
        let phone = "#[cfg(target_os = \"ios\")]\npub fn phone() {}\n";
        let optioned_manifest = "[features]\nphone = []\n";
        let optioned_root = "#[cfg(feature = \"phone\")]\nmod phone;\n\
                             #[cfg(not(feature = \"phone\"))]\nmod desk;\n";
        let crates = [
            (
                "base",
                "[package.metadata.t3dd]\nkind = \"socle\"\n\
                 [dependencies]\nhidden = { path = \"../hidden\", optional = true }\n",
                phone,
            ),
            (
                "hidden",
                "",
                "#[cfg(target_os=\"ios\")]\npub fn phone() {}\n",
            ),
            (
                "manifested",
                "[target.'cfg(target_os=\"ios\")'.dependencies]\n\
                 hidden = { path = \"../hidden\" }\n",
                "",
            ),
            (
                "escaped",
                "[target.\"cfg(target_os = \\\"ios\\\")\".dependencies]\n\
                 hidden = { path = \"../hidden\" }\n",
                "",
            ),
            (
                "tripled",
                "[target.aarch64-apple-ios.dependencies]\nhidden = { path = \"../hidden\" }\n",
                "",
            ),
            (
                "commented",
                "",
                "// Built for aarch64-apple-ios as well.\npub fn plain() {}\n",
            ),
            ("bare", "", "pub fn plain() {}\n"),
            ("optioned", optioned_manifest, optioned_root),
            ("optioned_on", optioned_manifest, optioned_root),
            ("tool", "[package.metadata.t3dd]\nkind = \"tool\"\n", phone),
        ];
        for (name, tables, source) in crates {
            directory.write(
                &format!("{ENGINE_DIRECTORY}/{name}/Cargo.toml"),
                &package_manifest(name, tables),
            );
            directory.write(&format!("{ENGINE_DIRECTORY}/{name}/src/lib.rs"), source);
        }
        for name in ["optioned", "optioned_on"] {
            for module in ["phone", "desk"] {
                directory.write(&format!("{ENGINE_DIRECTORY}/{name}/src/{module}.rs"), phone);
            }
        }
        let listed = [
            AppleMobileCrate {
                name: "bare",
                options: &["gone_option"],
            },
            AppleMobileCrate::plain("gone"),
            AppleMobileCrate::plain("optioned"),
            AppleMobileCrate {
                name: "optioned_on",
                options: &["phone"],
            },
        ];
        let guard = apple_mobile_guard(directory.path(), &listed)?;
        let mut unlisted = guard.unlisted.clone();
        unlisted.sort_unstable();
        assert_eq!(
            unlisted,
            [
                "crates/base/src/lib.rs",
                "crates/escaped/Cargo.toml",
                "crates/hidden/src/lib.rs",
                "crates/manifested/Cargo.toml",
                "crates/tripled/Cargo.toml"
            ]
        );
        assert_eq!(
            guard.behind_options,
            ["crates/optioned/src/phone.rs: phone"]
        );
        assert_eq!(guard.unmarked, ["bare", "gone"]);
        assert_eq!(guard.unknown_options, ["bare/gone_option"]);
        // Two files for each of the nine crates of the engine, two more for each crate with
        // options: the tool is not read.
        assert_eq!(guard.files_read, 22);
        Ok(())
    }

    /// How the guard reads the options that gate a module, on a workspace written for the test,
    /// every crate listed without options: an inner condition at the head of a file gates it,
    /// after an attribute whose string holds `]`, and so does the condition of a module that
    /// holds it; an option under `not(…)`, at any depth, must be off and gates nothing; nor does
    /// an option under an `any(…)` that holds `test` among its own operands, at any depth, in a
    /// module's condition or a file's, when it is the option of the aids of the tests: no shipped
    /// build holds that code; any other option gates there too, and under `all(test, …)`, or an
    /// `any(…)` whose operand only starts with `test`; a comment holds no condition, whatever
    /// it leaves open, between a condition and its module or before it; an
    /// inner condition of a module written inside a file gates that module, not the file; the
    /// condition of `mod big_sink` says nothing of `mod sink`.
    #[test]
    fn the_apple_mobile_guard_reads_the_options_of_a_module() -> Result<()> {
        let directory = TemporaryDirectory::create("apple-mobile-options");
        directory.write(
            MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
        );
        let phone = "#[cfg(target_os = \"ios\")]\npub fn phone() {}\n";
        let headed = format!("//! Phone.\n#![cfg(feature = \"phone\")]\n{phone}");
        // A `]` in a string of an attribute before the condition, alone or after an escaped
        // quote, does not end the head: either would end it if strings, or their escapes, were
        // not skipped.
        let documented = format!(
            "#![doc = \"See the phone] and \\\"the tablet]\\\".\"]\n\
             #![cfg(feature = \"phone\")]\n{phone}"
        );
        let inline = format!(
            "mod inner {{\n    #![cfg(feature = \"phone\")]\n    pub fn inner() {{}}\n}}\n{phone}"
        );
        let either = format!("#![cfg(any(feature = \"desk\", test))]\n{phone}");
        let aided = format!("#![cfg(any(feature = \"test-support\", test))]\n{phone}");
        let crates: [(&str, &[(&str, &str)]); 12] = [
            (
                "documented",
                &[("lib.rs", "mod phone;\n"), ("phone.rs", &documented)],
            ),
            (
                "headed",
                &[("lib.rs", "mod phone;\n"), ("phone.rs", &headed)],
            ),
            (
                "nested",
                &[
                    ("lib.rs", "#[cfg(feature = \"phone\")]\nmod outer;\n"),
                    ("outer.rs", "mod inner;\n"),
                    ("outer/inner.rs", phone),
                ],
            ),
            (
                "negated",
                &[
                    (
                        "lib.rs",
                        "#[cfg(not(any(feature = \"phone\", all(test, feature = \"desk\"))))]\n\
                         mod phone;\n",
                    ),
                    ("phone.rs", phone),
                ],
            ),
            ("inline", &[("lib.rs", &inline)]),
            (
                "tested",
                &[
                    (
                        "lib.rs",
                        "#[cfg(any(test, all(feature = \"phone\", debug_assertions)))]\n\
                         mod phone;\n",
                    ),
                    ("phone.rs", phone),
                ],
            ),
            (
                "either",
                &[("lib.rs", "mod phone;\n"), ("phone.rs", &either)],
            ),
            ("aided", &[("lib.rs", "mod phone;\n"), ("phone.rs", &aided)]),
            (
                "aided_module",
                &[
                    (
                        "lib.rs",
                        "#[cfg(any(test, all(feature = \"test-support\", debug_assertions)))]\n\
                         mod phone;\n",
                    ),
                    ("phone.rs", phone),
                ],
            ),
            (
                "commented",
                &[
                    (
                        "lib.rs",
                        "// As any(test, or not( leaves it open.\n\
                         #[cfg(feature = \"phone\")] // Here; and there.\n\
                         /* not(/* nested */ */\nmod phone;\n",
                    ),
                    ("phone.rs", phone),
                ],
            ),
            (
                "joined",
                &[
                    (
                        "lib.rs",
                        "#[cfg(all(test, any(feature = \"phone\", tested)))]\nmod phone;\n",
                    ),
                    ("phone.rs", phone),
                ],
            ),
            (
                "bounded",
                &[
                    (
                        "lib.rs",
                        "#[cfg(feature = \"phone\")]\nmod big_sink;\nmod sink;\n",
                    ),
                    ("big_sink.rs", ""),
                    ("sink.rs", phone),
                ],
            ),
        ];
        for (name, files) in crates {
            directory.write(
                &format!("{ENGINE_DIRECTORY}/{name}/Cargo.toml"),
                &package_manifest(
                    name,
                    "[features]\nphone = []\ndesk = []\ntest-support = []\n",
                ),
            );
            for (file, text) in files {
                directory.write(&format!("{ENGINE_DIRECTORY}/{name}/src/{file}"), text);
            }
        }
        let listed = crates.map(|(name, _)| AppleMobileCrate::plain(name));
        let guard = apple_mobile_guard(directory.path(), &listed)?;
        let mut behind = guard.behind_options.clone();
        behind.sort_unstable();
        assert_eq!(
            behind,
            [
                "crates/commented/src/phone.rs: phone",
                "crates/documented/src/phone.rs: phone",
                "crates/either/src/phone.rs: desk",
                "crates/headed/src/phone.rs: phone",
                "crates/joined/src/phone.rs: phone",
                "crates/nested/src/outer/inner.rs: phone",
                "crates/tested/src/phone.rs: phone",
            ]
        );
        assert!(guard.unlisted.is_empty(), "{guard:?}");
        assert!(guard.unmarked.is_empty(), "{guard:?}");
        Ok(())
    }

    #[test]
    fn a_source_loses_its_comments_and_nothing_else() {
        for (text, kept) in [
            ("a // b\nc", "a \nc"),
            ("a /* b /* c */ d */ e", "a   e"),
            ("\"// not\" // one", "\"// not\" "),
            ("r#\"a\" // \"# // b", "r#\"a\" // \"# "),
            ("'\"' // a", "'\"' "),
            ("'\\'' // a", "'\\'' "),
            ("&'a str // b", "&'a str "),
            ("for\"/*\" /* a", "for\"/*\"  "),
            ("é // à\né", "é \né"),
        ] {
            assert_eq!(without_comments(text), kept, "{text}");
        }
    }

    /// A selection that holds no crate compiles nothing, and says it.
    #[test]
    fn a_selection_without_a_crate_is_said() -> Result<()> {
        let mut said = Vec::new();
        let report = target_check(
            Path::new("root"),
            Selection::Web,
            Vec::new(),
            &[],
            &mut said,
        )?;
        assert!(report.crates.is_empty() && report.targets.is_empty());
        let said = String::from_utf8_lossy(&said);
        assert!(said.contains("no crate selected for wasm32"), "{said}");
        Ok(())
    }

    /// A text of a test, read as JSON.
    fn json(text: &str) -> Result<Value> {
        crate::document::Shape::of("a message of a test").parse(text)
    }

    /// A message of Cargo, as `--message-format=json` writes it: of the level `level`, the
    /// lint `lint`, from the target `target` of the package `witness`.
    fn compiler_message(level: &str, lint: &str, target: &str) -> String {
        format!(
            r#"{{"reason": "compiler-message", "package_id": "path+file:///w/witness#0.1.0",
                "target": {{"name": "{target}"}},
                "message": {{"level": "{level}", "code": {{"code": "{lint}"}},
                "rendered": "{level}: refused\n",
                "spans": [{{"file_name": "witness/src/lib.rs", "line_start": 7,
                            "is_primary": true}}]}}}}"#
        )
    }

    /// A message of Cargo that refuses a call of the analysis names the crate, the file and
    /// the line; a message of another kind, or of a level that refuses nothing, names nothing;
    /// an error or a warning of another lint names the crate alone.
    #[test]
    fn reads_what_a_message_refuses() -> Result<()> {
        let message = |level: &str, lint: &str| compiler_message(level, lint, "witness");
        let mut report = TargetOutcome::new(WEB_TARGET);
        assert!(!read_refusal(
            &json(&message("note", "clippy::disallowed_methods"))?,
            &mut report,
        ));
        assert!(!read_refusal(
            &json(r#"{"reason": "compiler-artifact"}"#)?,
            &mut report
        ));
        assert_eq!(report, TargetOutcome::new(WEB_TARGET));
        assert!(read_refusal(
            &json(&message("warning", "unused_variables"))?,
            &mut report
        ));
        assert_eq!(report.refused_crates, ["witness"]);
        assert!(report.refused_calls.is_empty());
        let mut report = TargetOutcome::new(WEB_TARGET);
        assert!(read_refusal(
            &json(&message("error", "E0425"))?,
            &mut report
        ));
        assert_eq!(report.refused_crates, ["witness"]);
        assert!(report.refused_calls.is_empty());
        assert!(read_refusal(
            &json(&message("error", "clippy::disallowed_methods"))?,
            &mut report,
        ));
        assert_eq!(report.refused_crates, ["witness"]);
        assert_eq!(
            report.refused_calls,
            [RefusedCall {
                file: "witness/src/lib.rs".to_owned(),
                line: 7,
                lint: "clippy::disallowed_methods".to_owned(),
            }]
        );
        Ok(())
    }

    /// The messages of Cargo read as they come: the text of each message of the compiler is
    /// written for a person, and a build script that fails is named by its package, never
    /// `build-script-build`. The format asked of Cargo is the one that puts the messages of the
    /// compiler in its JSON.
    #[test]
    fn renders_the_messages_and_names_the_package() -> Result<()> {
        assert_eq!(MESSAGE_FORMAT, "--message-format=json");
        let lines = format!(
            "{}\n{}\nnot a message\n",
            compiler_message("error", "E0425", "build-script-build").replace('\n', " "),
            r#"{"reason": "build-finished", "success": false}"#
        );
        let mut outcome = TargetOutcome::new(PHONE_TARGETS[0]);
        let mut echoed = Vec::new();
        // A line that is no text (a path of another encoding) does not end the reading.
        let written = [b"\xff\n", lines.as_bytes()].concat();
        assert!(read_messages(
            written.as_slice(),
            &mut outcome,
            &mut echoed
        )?);
        assert_eq!(outcome.refused_crates, ["witness"]);
        assert_eq!(String::from_utf8_lossy(&echoed), "error: refused\n");
        Ok(())
    }

    /// A step whose compiler only warns fails all the same, its crate named, though the
    /// command passes, as the ordinary check refuses a warning; a step that passes quietly
    /// passes. A stand-in for Cargo writes the messages and passes.
    #[test]
    #[cfg(unix)]
    fn a_warning_fails_the_step() -> Result<()> {
        let warning = compiler_message("warning", "unused_variables", "witness").replace('\n', " ");
        let finished = r#"{"reason": "build-finished", "success": true}"#;
        for (lines, refused) in [
            (vec![warning.as_str(), finished], true),
            (vec![finished], false),
        ] {
            let mut stand_in = process::Command::new("sh");
            stand_in
                .args(["-c", "printf '%s\\n' \"$@\"", "stand-in"])
                .args(&lines);
            let mut outcome = TargetOutcome::new(WEB_TARGET);
            run_step(
                TargetStep::Check,
                &mut stand_in,
                &mut outcome,
                &mut Vec::new(),
            )?;
            assert_eq!(
                outcome.failed_step,
                refused.then_some(TargetStep::Check),
                "{lines:?}"
            );
            assert_eq!(outcome.refused_crates.is_empty(), !refused);
        }
        Ok(())
    }

    #[test]
    fn knows_a_target_by_its_libraries() -> Result<()> {
        let sysroot = TemporaryDirectory::create("sysroot");
        sysroot.write("lib/rustlib/wasm32-unknown-unknown/lib/libcore.rlib", "");
        sysroot.write("lib/rustlib/aarch64-apple-ios/bin/tool", "");
        assert!(target_installed(sysroot.path(), WEB_TARGET));
        // A directory of the target without its libraries is not an installed target.
        assert!(!target_installed(sysroot.path(), "aarch64-apple-ios"));
        assert!(!target_installed(sysroot.path(), "aarch64-linux-android"));
        let missing = Error::TargetMissing {
            target: WEB_TARGET.to_owned(),
        };
        assert!(
            missing.to_string().contains("rustup target add"),
            "{missing}"
        );
        Ok(())
    }

    /// A phone target whose C compiler is that of its kit is refused while its two variables
    /// are not both set, and the refusal names both; iOS and the web need none.
    #[test]
    fn a_target_of_a_kit_compiler_needs_both_its_variables() {
        let android = "aarch64-linux-android";
        assert!(PHONE_TARGETS.contains(&android));
        assert_eq!(
            kit_variables(android),
            (
                "CC_aarch64_linux_android".to_owned(),
                "AR_aarch64_linux_android".to_owned()
            )
        );
        let none = |_: &str| false;
        let only_the_compiler = |name: &str| name.starts_with(C_COMPILER_VARIABLE);
        let both = |_: &str| true;
        for is_set in [&none as &dyn Fn(&str) -> bool, &only_the_compiler] {
            match require_kit_compilers(PHONE_TARGETS, is_set) {
                Err(refusal @ Error::KitCompilerMissing { .. }) => {
                    let message = refusal.to_string();
                    let (compiler, archiver) = kit_variables(android);
                    for variable in [compiler, archiver] {
                        assert!(message.contains(&variable), "{message}");
                    }
                    assert!(message.contains("(c_compiler_missing)"), "{message}");
                }
                other => panic!("refused for its kit compiler, not {other:?}"),
            }
        }
        assert!(require_kit_compilers(PHONE_TARGETS, &both).is_ok());
        assert!(require_kit_compilers(&["aarch64-apple-ios"], &none).is_ok());
        assert!(require_kit_compilers(&[WEB_TARGET], &none).is_ok());
    }

    #[test]
    fn selects_members_by_name() -> Result<()> {
        let mut members = Vec::new();
        for (name, web) in [("t3dd_base", true), ("t3dd_profiling", false)] {
            let description = format!(
                r#"{{"name": "{name}", "id": "{name}", "manifest_path": "/w/{name}/Cargo.toml",
                    "dependencies": [], "targets": [], "features": {{}},
                    "metadata": {{"t3dd": {{"web-target": {web}}}}}}}"#
            );
            members.push(manifest::read_package(&json(&description)?)?);
        }
        assert_eq!(
            selected(&members, |member| member.web_target),
            ["t3dd_base"]
        );
        Ok(())
    }
}
