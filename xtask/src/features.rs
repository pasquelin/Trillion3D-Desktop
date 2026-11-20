//! The features and the targets a check builds, read from the manifests of the members.
//!
//! - `features-list` (`dev.features.list`): the features of the workspace permitted on a
//!   system, in the form Cargo takes with `--workspace`. Every feature, but those tied to
//!   other systems (DEC-117) and those that turn such a feature on. The steps of
//!   `tools/check.sh` that built with `--all-features` pass this list instead.
//! - `target-check` (`dev.target.check`, selection `socle` or `web`): the crates of the
//!   foundation compiled for the phone targets, and the crates the web target compiles,
//!   compiled and analysed for it (DEC-142, DEC-211). The targets are not installed by the
//!   tooling; only the continuous integration installs them. A target that is missing
//!   is said, before anything is compiled, and so is a phone target whose C compiler is
//!   not named ([`KIT_COMPILER_TARGETS`]). A failure says the step that failed.
//!
//! Until the command registry reaches the tooling, these are commands of the command line
//! (`cli.rs`), as `crate-graph` and `build-time` are; the lot that writes the commands of
//! the tooling replaces them by the registered commands (`docs/design/workspace.md`,
//! §15.12).

use std::io::{self, Write};
use std::path::Path;
use std::process;

use crate::cli::TARGET_CHECK_COMMAND;
use crate::crate_graph::manifest::{self, KIND_SOCLE, Package};
use crate::crate_graph::platform_features::Features;
use crate::error::{Error, FailureOutput, Result};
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
/// ([`kit_variables`]), or `target-check` refuses before it compiles anything. The Android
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

/// The step of `target-check` at which a selection failed.
#[derive(Clone, Copy, Debug)]
enum TargetStep {
    /// The compilation for the targets.
    Check,
    /// The analysis for the web.
    Analysis,
}

impl TargetStep {
    /// The step, as a message names it: the command of Cargo it runs.
    fn label(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Analysis => "clippy",
        }
    }
}

/// Prints the features permitted on `platform`, for the workspace that contains
/// `directory`.
pub fn list_features(directory: &Path, platform: &str) -> Result<()> {
    let (_, members) = manifest::read_workspace(directory)?;
    let line = format!("{}\n", features_argument(&members, platform));
    io::stdout()
        .write_all(line.as_bytes())
        .map_err(Error::io("write", "standard output"))
}

/// Compiles a selection of the workspace that contains `directory` for its targets: the
/// crates of the web target when `web`, the crates of the foundation otherwise.
pub fn check_targets(directory: &Path, web: bool) -> Result<()> {
    let (workspace, members) = manifest::read_workspace(directory)?;
    target_check(&workspace.root, &members, web)
}

/// Compiles the selection of `target-check` for its targets, then, for the web, analyses
/// it.
fn target_check(root: &Path, members: &[Package], web: bool) -> Result<()> {
    let (selected, targets, nothing): (_, &[&str], _) = if web {
        (
            selection(members, |member| member.web_target),
            &[WEB_TARGET],
            "no crate is marked `web-target = true`: nothing to compile",
        )
    } else {
        (
            selection(members, |member| member.is_kind(KIND_SOCLE)),
            &PHONE_TARGETS,
            "no crate declares `kind = \"socle\"`: nothing to compile",
        )
    };
    if selected.is_empty() {
        return say(nothing);
    }
    require_kit_compilers(targets, &|name| {
        std::env::var_os(name).is_some_and(|value| !value.is_empty())
    })?;
    require_targets(root, targets)?;
    // One compilation for every target: Cargo builds them side by side.
    in_step(
        TargetStep::Check,
        run_to_its_end(cargo_for_targets(root, TargetStep::Check, targets).args(&selected)),
    )?;
    if !web {
        return Ok(());
    }
    let mut analysis = cargo_for_targets(root, TargetStep::Analysis, targets);
    analysis
        .env(
            ANALYSIS_CONFIGURATION_VARIABLE,
            root.join(WEB_ANALYSIS_CONFIGURATION),
        )
        .arg("--no-deps")
        .args(&selected)
        .arg("--");
    for lint in WEB_ANALYSIS_LINTS {
        analysis.args(["--deny", lint]);
    }
    in_step(TargetStep::Analysis, run_to_its_end(&mut analysis))
}

/// The failure of a command of `step` as a failure of that step; any other error as it is.
fn in_step(step: TargetStep, result: Result<()>) -> Result<()> {
    result.map_err(|error| match error {
        failure @ Error::CommandFailed { .. } => Error::TargetStepFailed {
            step: step.label(),
            failure: Box::new(failure),
        },
        other => other,
    })
}

/// The Cargo command of `step`, run at `root` against the lock file, for every target of
/// `targets`.
fn cargo_for_targets(root: &Path, step: TargetStep, targets: &[&str]) -> process::Command {
    let mut command = tool_process::cargo();
    command.current_dir(root).args([step.label(), "--locked"]);
    for target in targets {
        command.args(["--target", target]);
    }
    command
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

/// Says on standard error why a command had nothing to do.
fn say(message: &str) -> Result<()> {
    writeln!(io::stderr(), "{TARGET_CHECK_COMMAND}: {message}")
        .map_err(Error::io("write", "standard error"))
}

/// The argument that turns on the features permitted on `platform`, or nothing when the
/// workspace has no feature.
fn features_argument(members: &[Package], platform: &str) -> String {
    let permitted = Features::of(members).permitted(platform);
    if permitted.is_empty() {
        String::new()
    } else {
        format!("{FEATURES_OPTION}={}", permitted.join(FEATURE_SEPARATOR))
    }
}

/// The arguments that select the members `chosen` keeps, by name.
fn selection(members: &[Package], chosen: impl Fn(&Package) -> bool) -> Vec<String> {
    members
        .iter()
        .filter(|member| chosen(member))
        .flat_map(|member| ["--package".to_owned(), member.name.clone()])
        .collect()
}

/// Runs a command with the streams of the tool, to its end; fails when it fails.
fn run_to_its_end(command: &mut process::Command) -> Result<()> {
    let status = command
        .status()
        .map_err(tool_process::spawn_error(command))?;
    if status.success() {
        Ok(())
    } else {
        Err(tool_process::failure(
            command,
            status,
            FailureOutput::Captured(String::new()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crate_graph::platform_features::PLATFORMS;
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
        let (_, members) = manifest::read_workspace(directory.path())?;
        assert_eq!(
            features_argument(&members, "macos"),
            "--features=gpu/metal,gpu/plain"
        );
        assert_eq!(features_argument(&members, "linux"), "--features=gpu/plain");
        assert_eq!(features_argument(&[], "linux"), "");
        Ok(())
    }

    /// On the real workspace, while no feature is tied to a platform, the list is every
    /// feature on each system: what `--all-features` turned on. The day a feature is
    /// marked, this test fails on purpose: read again what each system now builds and
    /// tests, then change it.
    #[test]
    fn on_this_workspace_the_list_is_every_feature() -> Result<()> {
        let (_, members) = manifest::read_workspace(Path::new(env!("CARGO_MANIFEST_DIR")))?;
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
                features_argument(&members, platform),
                format!("{FEATURES_OPTION}={}", every.join(FEATURE_SEPARATOR)),
                "{platform}"
            );
        }
        Ok(())
    }

    /// Runs `target-check` on a workspace of one crate, `witness`, whose manifest carries
    /// `metadata` and whose library is `source`: `None` when it passes, the step that
    /// refused it otherwise. Any other error, a missing target among them, is the test's.
    fn target_check_refusal(
        label: &str,
        web: bool,
        metadata: &str,
        source: &str,
    ) -> Result<Option<&'static str>> {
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
        match check_targets(directory.path(), web) {
            Ok(()) => Ok(None),
            Err(Error::TargetStepFailed { step, .. }) => Ok(Some(step)),
            Err(other) => Err(other),
        }
    }

    /// Run by the `web-target` step, where the continuous integration installs the target:
    /// a crate of the web target that reads the clock or a file is refused, a clean one
    /// passes.
    #[test]
    #[ignore = "run by the web-target step: needs the wasm32-unknown-unknown target"]
    fn web_target_refuses_what_fails_on_the_web() -> Result<()> {
        let marked = "web-target = true";
        let clean = "/// Twice.\npub fn twice(value: u32) -> u32 {\n    value * 2\n}\n";
        let clock = "/// Now.\npub fn now() -> std::time::Instant {\n    \
                     std::time::Instant::now()\n}\n";
        let file = "/// Read.\npub fn read() -> Vec<u8> {\n    \
                    std::fs::read(\"a\").unwrap_or_default()\n}\n";
        let analysis = Some(TargetStep::Analysis.label());
        assert_eq!(
            target_check_refusal("web-clean", true, marked, clean)?,
            None
        );
        // Both compile for the web: the analysis refuses them.
        assert_eq!(
            target_check_refusal("web-clock", true, marked, clock)?,
            analysis
        );
        assert_eq!(
            target_check_refusal("web-file", true, marked, file)?,
            analysis
        );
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
            target_check_refusal("phone-clean", false, socle, clean)?,
            None
        );
        assert_eq!(
            target_check_refusal("phone-unguarded", false, socle, unguarded)?,
            Some(TargetStep::Check.label())
        );
        Ok(())
    }

    #[test]
    fn a_failed_command_is_a_failure_of_its_step() {
        let failed = || {
            Err(Error::CommandFailed {
                command: "cargo clippy".to_owned(),
                code: Some(101),
                output: FailureOutput::Captured(String::new()),
            })
        };
        assert!(matches!(
            in_step(TargetStep::Analysis, failed()),
            Err(Error::TargetStepFailed { step: "clippy", .. })
        ));
        let missing = Error::TargetMissing {
            target: WEB_TARGET.to_owned(),
        };
        assert!(matches!(
            in_step(TargetStep::Check, Err(missing)),
            Err(Error::TargetMissing { .. })
        ));
        assert!(in_step(TargetStep::Check, Ok(())).is_ok());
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
            let value = crate::json::Shape::of("a test description").parse(&description)?;
            members.push(manifest::read_package(&value)?);
        }
        assert_eq!(
            selection(&members, |member| member.web_target),
            ["--package", "t3dd_base"]
        );
        Ok(())
    }
}
