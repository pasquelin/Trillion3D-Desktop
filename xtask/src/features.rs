//! The features and the targets a check builds, read from the manifests of the members.
//!
//! - `dev.features.list`: the features of the workspace permitted on a system, in the form
//!   Cargo takes with `--workspace`. Every feature, but those tied to other systems (DEC-117)
//!   and those that turn such a feature on. The steps of `tools/check.sh` that built with
//!   `--all-features` pass this list instead.
//! - `dev.target.check`, selection `socle` or `web`: the crates of the foundation compiled for
//!   the phone targets, and the crates the web target compiles, compiled and analysed for it
//!   (DEC-142, DEC-211). The targets are not installed by the tooling; only the continuous
//!   integration installs them. A target that is missing is refused, before anything is
//!   compiled, and so is a phone target whose C compiler is not named
//!   ([`KIT_COMPILER_TARGETS`]). A step that fails says which, with the crates it refused and,
//!   for the analysis, the calls it refused (file and line).

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{self, Stdio};

use serde_json::Value;

use crate::crate_graph::manifest::{self, KIND_SOCLE, Package};
use crate::crate_graph::platform_features::{Features, PLATFORMS};
use crate::error::{Error, Result};
use crate::process as tool_process;

/// The option of Cargo the list is written for.
const FEATURES_OPTION: &str = "--features";

/// What joins the features of the list.
const FEATURE_SEPARATOR: &str = ",";

/// The phone targets the foundation is compiled for: one for iOS, one for Android
/// (DEC-142, DEC-153). Compiled without linking, but a build script of the foundation
/// compiles C: `t3dd_collections` depends on `t3dd_alloc`, whose allocator, mimalloc, is
/// written in C. For iOS, the compiler of Apple's kit serves; for Android, the compiler of
/// the Android kit, named by its variables ([`KIT_COMPILER_TARGETS`]).
pub const PHONE_TARGETS: [&str; 2] = ["aarch64-apple-ios", "aarch64-linux-android"];

/// The targets whose C compiler and archiver are those of the target's own kit, which the
/// build scripts do not find by themselves: each must be named by its variables
/// ([`kit_variables`]), or `dev.target.check` refuses before it compiles anything. The Android
/// kit gives them (`toolchains/llvm/prebuilt/<host>/bin/`: `<target><API level>-clang` and
/// `llvm-ar`); the continuous integration names those of the kit its runner holds.
const KIT_COMPILER_TARGETS: [&str; 1] = ["aarch64-linux-android"];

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

/// The lints of the analysis the web configuration feeds, refused.
const WEB_ANALYSIS_LINTS: [&str; 2] = ["clippy::disallowed_methods", "clippy::disallowed_types"];

/// What asks Cargo to print what the compiler says as JSON on its standard output, the
/// messages themselves rendered on its error stream, where a person reads them.
const MESSAGE_FORMAT: &str = "--message-format=json-render-diagnostics";

/// The kind of a message of Cargo that carries a message of the compiler.
const COMPILER_MESSAGE: &str = "compiler-message";

/// The level of a message of the compiler that refuses the build.
const ERROR_LEVEL: &str = "error";

/// The step of `dev.target.check` at which a selection failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetStep {
    /// The compilation for the targets.
    Check,
    /// The analysis for the web.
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

/// What `dev.target.check` did for a selection.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TargetReport {
    /// The targets compiled for.
    pub targets: Vec<&'static str>,
    /// The crates selected, by name; empty when none is.
    pub crates: Vec<String>,
    /// The step that failed, when one did.
    pub failed_step: Option<TargetStep>,
    /// The crates a step refused, by name.
    pub refused_crates: Vec<String>,
    /// The calls the analysis refused.
    pub refused_calls: Vec<RefusedCall>,
}

/// The system the tool runs on, as the marks of features name it; `None` for a system that
/// is none of them.
pub fn current_platform() -> Option<&'static str> {
    PLATFORMS
        .into_iter()
        .find(|platform| *platform == std::env::consts::OS)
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

/// Compiles a selection of the workspace that contains `directory` for its targets: the
/// crates of the web target when `web`, the crates of the foundation otherwise.
pub fn check_targets(directory: &Path, web: bool) -> Result<TargetReport> {
    let (workspace, members) = manifest::read_workspace(directory)?;
    target_check(&workspace.root, &members, web)
}

/// Compiles the selection of `dev.target.check` for its targets, then, for the web, analyses
/// it. A selection that holds no crate passes, with nothing compiled.
fn target_check(root: &Path, members: &[Package], web: bool) -> Result<TargetReport> {
    let (crates, targets): (_, &[&'static str]) = if web {
        (selected(members, |member| member.web_target), &[WEB_TARGET])
    } else {
        (
            selected(members, |member| member.is_kind(KIND_SOCLE)),
            &PHONE_TARGETS,
        )
    };
    let mut report = TargetReport {
        targets: targets.to_vec(),
        crates,
        ..TargetReport::default()
    };
    if report.crates.is_empty() {
        return Ok(report);
    }
    require_kit_compilers(targets, &|name| {
        std::env::var_os(name).is_some_and(|value| !value.is_empty())
    })?;
    require_targets(root, targets)?;
    let crates = report.crates.clone();
    let selection: Vec<&str> = crates
        .iter()
        .flat_map(|name| ["--package", name.as_str()])
        .collect();
    // One compilation for every target: Cargo builds them side by side.
    let mut check = cargo_for_targets(root, TargetStep::Check, targets);
    check.args(&selection);
    run_step(TargetStep::Check, &mut check, &mut report)?;
    if !web || report.failed_step.is_some() {
        return Ok(report);
    }
    let mut analysis = cargo_for_targets(root, TargetStep::Analysis, targets);
    analysis
        .env(
            ANALYSIS_CONFIGURATION_VARIABLE,
            root.join(WEB_ANALYSIS_CONFIGURATION),
        )
        .arg("--no-deps")
        .args(&selection)
        .arg("--");
    for lint in WEB_ANALYSIS_LINTS {
        analysis.args(["--deny", lint]);
    }
    run_step(TargetStep::Analysis, &mut analysis, &mut report)?;
    Ok(report)
}

/// The Cargo command of `step`, run at `root` against the lock file, for every target of
/// `targets`, its messages read as JSON.
fn cargo_for_targets(root: &Path, step: TargetStep, targets: &[&str]) -> process::Command {
    let mut command = tool_process::cargo();
    command
        .current_dir(root)
        .args([step.label(), "--locked", MESSAGE_FORMAT]);
    for target in targets {
        command.args(["--target", target]);
    }
    command
}

/// Runs the command of `step` to its end, the messages of the compiler rendered on the error
/// stream of the tool as they come, and their JSON read for the crates and the calls they
/// refuse. A command that fails marks the step failed in `report`.
fn run_step(
    step: TargetStep,
    command: &mut process::Command,
    report: &mut TargetReport,
) -> Result<()> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(tool_process::spawn_error(command))?;
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines() {
            let line = line.map_err(Error::io("read", "the messages of Cargo"))?;
            // A line that is not a message (none is expected) has nothing to say.
            if let Ok(message) = serde_json::from_str::<Value>(&line) {
                read_refusal(&message, report);
            }
        }
    }
    let status = child
        .wait()
        .map_err(Error::io("wait for", tool_process::describe(command)))?;
    if !status.success() {
        report.failed_step = Some(step);
    }
    Ok(())
}

/// Records what a message of Cargo refuses: the crate of an error, and, for a lint of the
/// analysis for the web, the call it names.
fn read_refusal(message: &Value, report: &mut TargetReport) {
    if message.get("reason").and_then(Value::as_str) != Some(COMPILER_MESSAGE) {
        return;
    }
    let Some(compiler) = message.get("message") else {
        return;
    };
    if compiler.get("level").and_then(Value::as_str) != Some(ERROR_LEVEL) {
        return;
    }
    if let Some(name) = message
        .get("target")
        .and_then(|target| target.get("name"))
        .and_then(Value::as_str)
        && !report.refused_crates.iter().any(|known| known == name)
    {
        report.refused_crates.push(name.to_owned());
    }
    let Some(lint) = compiler
        .get("code")
        .and_then(|code| code.get("code"))
        .and_then(Value::as_str)
        .filter(|code| WEB_ANALYSIS_LINTS.contains(code))
    else {
        return;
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
        report.refused_calls.push(RefusedCall {
            file: span
                .get("file_name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            line: span.get("line_start").and_then(Value::as_u64).unwrap_or(0),
            lint: lint.to_owned(),
        });
    }
}

/// Refuses the first of `targets` whose standard library is not installed for the
/// compiler of the workspace at `root`: the command says so before it compiles anything.
fn require_targets(root: &Path, targets: &[&str]) -> Result<()> {
    let sysroot = tool_process::capture(
        tool_process::compiler()
            .args(["--print", "sysroot"])
            .current_dir(root),
    )?;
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
fn kit_variables(target: &str) -> [String; 2] {
    let suffix = target.replace('-', "_");
    [C_COMPILER_VARIABLE, ARCHIVER_VARIABLE].map(|prefix| format!("{prefix}{suffix}"))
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
        let variables = kit_variables(target);
        if !variables.iter().all(|variable| is_set(variable)) {
            return Err(Error::KitCompilerMissing {
                target: (*target).to_owned(),
                variables,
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
    use crate::test_support::{TemporaryDirectory, package_manifest};

    /// The list on a workspace written for the test: a feature tied to macOS is in the
    /// list of macOS only, and a workspace without features gives no argument.
    #[test]
    fn lists_the_features_permitted_on_each_system() -> Result<()> {
        let directory = TemporaryDirectory::create("features")?;
        directory.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"gpu\"]\n",
        )?;
        directory.write(
            "gpu/Cargo.toml",
            &package_manifest(
                "gpu",
                "[features]\nmetal = []\nplain = []\n\
                 [package.metadata.t3dd.platform-features]\n\
                 metal = { platforms = [\"macos\"], design = \"docs/design/gpu.md#4\" }\n",
            ),
        )?;
        directory.write("gpu/src/lib.rs", "")?;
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

    /// Runs `dev.target.check` on a workspace of one crate, `witness`, whose manifest carries
    /// `metadata` and whose library is `source`: what it reports. Any error, a missing target
    /// among them, is the test's.
    fn target_check_of(
        label: &str,
        web: bool,
        metadata: &str,
        source: &str,
    ) -> Result<TargetReport> {
        let directory = TemporaryDirectory::create(label)?;
        directory.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"witness\"]\n",
        )?;
        directory.write(
            "witness/Cargo.toml",
            &package_manifest("witness", &format!("[package.metadata.t3dd]\n{metadata}\n")),
        )?;
        directory.write("witness/src/lib.rs", &format!("//! A witness.\n{source}"))?;
        // The configuration of the analysis for the web, as the repository writes it.
        let configuration = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(WEB_ANALYSIS_CONFIGURATION)
            .join("clippy.toml");
        let text =
            std::fs::read_to_string(&configuration).map_err(Error::io("read", &configuration))?;
        directory.write(&format!("{WEB_ANALYSIS_CONFIGURATION}/clippy.toml"), &text)?;
        tool_process::capture(
            tool_process::cargo()
                .args(["generate-lockfile", "--offline"])
                .current_dir(directory.path()),
        )?;
        check_targets(directory.path(), web)
    }

    /// Run by the `web-target` step, where the continuous integration installs the target:
    /// a crate of the web target that reads the clock or a file is refused, with the call and
    /// its line; a clean one passes.
    #[test]
    #[ignore = "run by the web-target step: needs the wasm32-unknown-unknown target"]
    fn web_target_refuses_what_fails_on_the_web() -> Result<()> {
        let marked = "web-target = true";
        let clean = "/// Twice.\npub fn twice(value: u32) -> u32 {\n    value * 2\n}\n";
        let clock = "/// Now.\npub fn now() -> std::time::Instant {\n    \
                     std::time::Instant::now()\n}\n";
        let file = "/// Read.\npub fn read() -> Vec<u8> {\n    \
                    std::fs::read(\"a\").unwrap_or_default()\n}\n";
        let passed = target_check_of("web-clean", true, marked, clean)?;
        assert_eq!(passed.failed_step, None, "{passed:?}");
        assert_eq!(passed.crates, ["witness"]);
        // Both compile for the web: the analysis refuses them, at the line of the call.
        for (label, source) in [("web-clock", clock), ("web-file", file)] {
            let refused = target_check_of(label, true, marked, source)?;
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
        assert_eq!(
            target_check_of("phone-clean", false, socle, clean)?.failed_step,
            None
        );
        let refused = target_check_of("phone-unguarded", false, socle, unguarded)?;
        assert_eq!(refused.failed_step, Some(TargetStep::Check));
        assert_eq!(refused.refused_crates, ["witness"]);
        Ok(())
    }

    /// A text of a test, read as JSON.
    fn json(text: &str) -> Result<Value> {
        crate::document::Shape::of("a message of a test").parse(text)
    }

    /// A message of Cargo that refuses a call of the analysis names the crate, the file and
    /// the line; a warning and a message of another kind name nothing, and an error of
    /// another lint names the crate alone.
    #[test]
    fn reads_what_a_message_refuses() -> Result<()> {
        let message = |level: &str, lint: &str| {
            format!(
                r#"{{"reason": "compiler-message", "target": {{"name": "witness"}},
                    "message": {{"level": "{level}", "code": {{"code": "{lint}"}},
                    "spans": [{{"file_name": "witness/src/lib.rs", "line_start": 7,
                                "is_primary": true}}]}}}}"#
            )
        };
        let mut report = TargetReport::default();
        read_refusal(
            &json(&message("warning", "clippy::disallowed_methods"))?,
            &mut report,
        );
        read_refusal(&json(r#"{"reason": "compiler-artifact"}"#)?, &mut report);
        assert_eq!(report, TargetReport::default());
        read_refusal(&json(&message("error", "E0425"))?, &mut report);
        assert_eq!(report.refused_crates, ["witness"]);
        assert!(report.refused_calls.is_empty());
        read_refusal(
            &json(&message("error", "clippy::disallowed_methods"))?,
            &mut report,
        );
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

    #[test]
    fn knows_a_target_by_its_libraries() -> Result<()> {
        let sysroot = TemporaryDirectory::create("sysroot")?;
        sysroot.write("lib/rustlib/wasm32-unknown-unknown/lib/libcore.rlib", "")?;
        sysroot.write("lib/rustlib/aarch64-apple-ios/bin/tool", "")?;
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
            ["CC_aarch64_linux_android", "AR_aarch64_linux_android"]
        );
        let none = |_: &str| false;
        let only_the_compiler = |name: &str| name.starts_with(C_COMPILER_VARIABLE);
        let both = |_: &str| true;
        for is_set in [&none as &dyn Fn(&str) -> bool, &only_the_compiler] {
            match require_kit_compilers(&PHONE_TARGETS, is_set) {
                Err(refusal @ Error::KitCompilerMissing { .. }) => {
                    let message = refusal.to_string();
                    for variable in kit_variables(android) {
                        assert!(message.contains(&variable), "{message}");
                    }
                    assert!(message.contains("(c_compiler_missing)"), "{message}");
                }
                other => panic!("refused for its kit compiler, not {other:?}"),
            }
        }
        assert!(require_kit_compilers(&PHONE_TARGETS, &both).is_ok());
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
