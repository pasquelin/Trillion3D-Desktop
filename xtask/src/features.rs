//! The features and the targets a check builds, read from the manifests of the members.
//!
//! - `features-list` (`dev.features.list`): the features of the workspace permitted on a
//!   system, in the form Cargo takes with `--workspace`. Every feature, but those tied to
//!   other systems (DEC-117) and those that turn such a feature on. The steps of
//!   `tools/check.sh` that built with `--all-features` pass this list instead.
//! - `target-check` (`dev.target.check`, selection `socle` or `web`): the crates of the
//!   foundation compiled for a phone target, and the crates the web target compiles,
//!   compiled and analysed for it (DEC-142, DEC-211). The targets are installed by the
//!   continuous integration, never on the maintainer's machine; a target that is missing
//!   is said, before anything is compiled.
//!
//! Until the command registry reaches the tooling, these are commands of the command line,
//! as `crate-graph` and `build-time` are; the lot that writes the commands of the tooling
//! replaces them by the registered commands (`docs/design/workspace.md`, §15.12).

use std::io::{self, Write};
use std::path::Path;
use std::process;

use crate::crate_graph::manifest::{self, KIND_SOCLE, Package};
use crate::crate_graph::platform_features::{Features, PLATFORMS};
use crate::crate_graph::read::workspace_description;
use crate::error::{Error, FailureOutput, Result};
use crate::process as tool_process;
use crate::workspace::Workspace;

/// Name of the command that lists the features permitted on a system.
pub const FEATURES_LIST_COMMAND: &str = "features-list";

/// Name of the command that compiles crates for a target the machine does not run.
pub const TARGET_CHECK_COMMAND: &str = "target-check";

/// Option of `features-list` that names the system.
const PLATFORM_OPTION: &str = "--platform";

/// The option of Cargo the list is written for.
const FEATURES_OPTION: &str = "--features";

/// What joins the features of the list.
const FEATURE_SEPARATOR: &str = ",";

/// The selection of `target-check` that compiles the crates of the foundation for the
/// phone targets.
const SOCLE_SELECTION: &str = "socle";

/// The selection of `target-check` that compiles and analyses the crates the web target
/// compiles.
const WEB_SELECTION: &str = "web";

/// The phone targets the foundation is compiled for: one for iOS, one for Android
/// (DEC-142, DEC-153). Compiled without linking: no system kit is needed.
const PHONE_TARGETS: [&str; 2] = ["aarch64-apple-ios", "aarch64-linux-android"];

/// The target of the web (DEC-211, DEC-215).
const WEB_TARGET: &str = "wasm32-unknown-unknown";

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

/// Width of the column of command names in the help.
const HELP_NAME_COLUMN: usize = 25;

/// The options that ask for the help after the name of a command.
const HELP_OPTIONS: [&str; 2] = ["--help", "-h"];

/// What a command line of this module asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Invocation {
    /// Print the help of the tool.
    Help,
    /// Run a command.
    Run(Command),
}

/// A command of this module.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Print the features permitted on a system.
    FeaturesList {
        /// The system.
        platform: String,
    },
    /// Compile the crates of a selection for a target.
    TargetCheck {
        /// The selection: the crates of the foundation, or the crates of the web target.
        web: bool,
    },
}

/// Reads the command line of a command of this module, its name first; `None` when the
/// name is not one of them.
pub fn parse(arguments: &[String]) -> Option<Result<Invocation>> {
    let (name, rest) = arguments.split_first()?;
    let read: fn(&[String]) -> Result<Command> = match name.as_str() {
        FEATURES_LIST_COMMAND => parse_features_list,
        TARGET_CHECK_COMMAND => parse_target_check,
        _ => return None,
    };
    if rest
        .iter()
        .any(|argument| HELP_OPTIONS.contains(&argument.as_str()))
    {
        return Some(Ok(Invocation::Help));
    }
    Some(read(rest).map(Invocation::Run))
}

fn parse_target_check(arguments: &[String]) -> Result<Command> {
    match arguments {
        [selection] if selection == SOCLE_SELECTION => Ok(Command::TargetCheck { web: false }),
        [selection] if selection == WEB_SELECTION => Ok(Command::TargetCheck { web: true }),
        _ => Err(Error::Usage(format!(
            "`{TARGET_CHECK_COMMAND}` takes one argument, `{SOCLE_SELECTION}` or \
             `{WEB_SELECTION}`"
        ))),
    }
}

fn parse_features_list(arguments: &[String]) -> Result<Command> {
    let not_understood = || {
        Error::Usage(format!(
            "`{FEATURES_LIST_COMMAND}` takes `{PLATFORM_OPTION} <{}>` at most",
            PLATFORMS.join("|")
        ))
    };
    let platform = match arguments {
        [] => current_platform().map(str::to_owned).ok_or_else(|| {
            Error::Usage(format!(
                "this system is none of {}: name one with `{PLATFORM_OPTION}`",
                PLATFORMS.join(", ")
            ))
        })?,
        [option, value] if option == PLATFORM_OPTION => value.clone(),
        [option] => option
            .strip_prefix(PLATFORM_OPTION)
            .and_then(|rest| rest.strip_prefix('='))
            .map(str::to_owned)
            .ok_or_else(not_understood)?,
        _ => return Err(not_understood()),
    };
    if !PLATFORMS.contains(&platform.as_str()) {
        return Err(Error::Usage(format!(
            "unknown platform `{platform}`: choose among {}",
            PLATFORMS.join(", ")
        )));
    }
    Ok(Command::FeaturesList { platform })
}

/// The system the tool runs on, as the marks of features name it.
fn current_platform() -> Option<&'static str> {
    PLATFORMS
        .into_iter()
        .find(|platform| *platform == std::env::consts::OS)
}

/// The help of the commands of this module.
pub fn usage() -> String {
    let row = |name: &str, text: &str| format!("  {name:<HELP_NAME_COLUMN$}{text}\n");
    format!(
        "\nMore commands:\n\
         \x20 cargo xtask {FEATURES_LIST_COMMAND} [{PLATFORM_OPTION} <{platforms}>]\n\
         \x20 cargo xtask {TARGET_CHECK_COMMAND} <{SOCLE_SELECTION}|{WEB_SELECTION}>\n\
         \n\
         {features}{socle}{web}{command}",
        platforms = PLATFORMS.join("|"),
        features = row(
            FEATURES_LIST_COMMAND,
            "prints, as one `--features=` argument, the features permitted on a system \
             [default: this one]"
        ),
        socle = row(
            &format!("{TARGET_CHECK_COMMAND} {SOCLE_SELECTION}"),
            &format!(
                "compiles the crates of `kind = \"socle\"` for {}",
                PHONE_TARGETS.join(", ")
            )
        ),
        web = row(
            &format!("{TARGET_CHECK_COMMAND} {WEB_SELECTION}"),
            &format!(
                "compiles and analyses for {WEB_TARGET} the crates marked `web-target = true`"
            )
        ),
        command = row(
            "",
            "(dev.target.check; a target that is not installed is said, and refused)"
        ),
    )
}

/// Runs a command of this module from `directory`, inside the workspace.
pub fn run(command: &Command, directory: &Path) -> Result<()> {
    let description = workspace_description(directory)?;
    let members = manifest::read_packages(&description)?;
    match command {
        Command::FeaturesList { platform } => {
            let line = format!("{}\n", features_argument(&members, platform));
            io::stdout()
                .write_all(line.as_bytes())
                .map_err(Error::io("write", "standard output"))
        }
        Command::TargetCheck { web } => {
            let root = Workspace::from_metadata(&description)?.root;
            target_check(&root, &members, *web)
        }
    }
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
    require_targets(root, targets)?;
    // One compilation for every target: Cargo builds them side by side.
    run_to_its_end(cargo_for_targets(root, "check", targets).args(&selected))?;
    if !web {
        return Ok(());
    }
    let mut analysis = cargo_for_targets(root, "clippy", targets);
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
    run_to_its_end(&mut analysis)
}

/// A Cargo command `subcommand`, run at `root` against the lock file, for every target of
/// `targets`.
fn cargo_for_targets(root: &Path, subcommand: &str, targets: &[&str]) -> process::Command {
    let mut command = tool_process::cargo();
    command.current_dir(root).args([subcommand, "--locked"]);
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
    use crate::test_support::{TemporaryDirectory, package_manifest};

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn reads_the_command_lines() {
        // The other commands are left to the command line of the tool, help included: after
        // `--`, `--help` belongs to the measured build.
        for other in [
            "crate-graph",
            "crate-graph --help",
            "build-time no-change -- --help",
        ] {
            assert!(parse(&words(other)).is_none(), "{other}");
        }
        let run = |command| Some(Invocation::Run(command));
        assert_eq!(
            parse(&words("features-list --platform linux")).and_then(Result::ok),
            run(Command::FeaturesList {
                platform: "linux".to_owned()
            })
        );
        assert_eq!(
            parse(&words("features-list --platform=windows")).and_then(Result::ok),
            run(Command::FeaturesList {
                platform: "windows".to_owned()
            })
        );
        assert_eq!(
            parse(&words("target-check web")).and_then(Result::ok),
            run(Command::TargetCheck { web: true })
        );
        for help in [
            "features-list --help",
            "target-check -h",
            "target-check web --help",
        ] {
            assert_eq!(
                parse(&words(help)).and_then(Result::ok),
                Some(Invocation::Help),
                "{help}"
            );
        }
        for refused in [
            "features-list --platform beos",
            "features-list --platform",
            "features-list linux",
            "target-check",
            "target-check phone",
            "target-check web socle",
        ] {
            assert!(
                matches!(parse(&words(refused)), Some(Err(Error::Usage(_)))),
                "{refused}"
            );
        }
    }

    #[test]
    fn the_help_names_every_command_and_choice() {
        let usage = usage();
        for name in [
            FEATURES_LIST_COMMAND,
            TARGET_CHECK_COMMAND,
            SOCLE_SELECTION,
            WEB_SELECTION,
            WEB_TARGET,
        ]
        .into_iter()
        .chain(PLATFORMS)
        .chain(PHONE_TARGETS)
        {
            assert!(usage.contains(name), "{name}");
        }
    }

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
        let members = manifest::read_packages(&workspace_description(directory.path())?)?;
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
        let description = workspace_description(Path::new(env!("CARGO_MANIFEST_DIR")))?;
        let members = manifest::read_packages(&description)?;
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
    /// `metadata` and whose library is `source`: whether the check passes. A target that
    /// is not installed is an error, never a refusal.
    fn target_check_passes(label: &str, web: bool, metadata: &str, source: &str) -> Result<bool> {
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
        match run(&Command::TargetCheck { web }, directory.path()) {
            Ok(()) => Ok(true),
            // A missing target proves nothing either way: the test fails and says so.
            Err(missing @ Error::TargetMissing { .. }) => Err(missing),
            Err(_) => Ok(false),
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
        assert!(target_check_passes("web-clean", true, marked, clean)?);
        assert!(!target_check_passes("web-clock", true, marked, clock)?);
        assert!(!target_check_passes("web-file", true, marked, file)?);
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
        assert!(target_check_passes("phone-clean", false, socle, clean)?);
        assert!(!target_check_passes(
            "phone-unguarded",
            false,
            socle,
            unguarded
        )?);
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
