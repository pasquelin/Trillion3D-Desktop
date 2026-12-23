//! The programs of the Rust toolchain the tool runs: `cargo`, for the description of a
//! game's packages and the tree of what a build of it links, and `rustc`, for the facts of
//! a target and the version of the compiler. Each runs to its end, outside any frame: this
//! crate is never in a host.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use t3dd_base::{EngineError, MessageTemplate};

use crate::codes;
use crate::error::{fail, io_failed, path, text};
use crate::settings::{CargoSettings, RustcSettings};

/// The version of Cargo's description format this crate reads.
const METADATA_FORMAT_VERSION: &str = "1";

/// What `rustc -vV` prints before the target it runs on.
const HOST_LINE_PREFIX: &str = "host: ";

/// The family of the WebAssembly targets, as `cfg(target_family)` names it.
const WASM_FAMILY: &str = "wasm";

/// The extension of a file of target specification, which Cargo and the compiler take in
/// place of a triple.
const TARGET_SPECIFICATION_EXTENSION: &str = "json";

/// What each line of the tree of a build writes after its depth: the package, then its
/// features, each part closed by `|`.
pub(crate) const TREE_LINE_FORMAT: &str = "{p}|{f}|";

/// The programs of the Rust toolchain the tool runs, from the settings `project.cargo.*` and
/// `project.rustc.*` this crate declares (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md §9, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, point 13).
/// Each is run in the directory of the game, so that the toolchain the game pins is the one
/// asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RustTools {
    /// Cargo: `project.cargo.program`.
    pub cargo: PathBuf,
    /// The compiler: `project.rustc.program`.
    pub rustc: PathBuf,
}

impl RustTools {
    /// The programs the settings name.
    pub fn from_settings(cargo: &CargoSettings, rustc: &RustcSettings) -> Self {
        Self {
            cargo: PathBuf::from(&cargo.program),
            rustc: PathBuf::from(&rustc.program),
        }
    }
}

impl Default for RustTools {
    /// The programs the defaults of the settings name.
    fn default() -> Self {
        Self::from_settings(&CargoSettings::default(), &RustcSettings::default())
    }
}

/// What the compiler says of a target: its system, its architecture and its families, as
/// `cfg(target_os)`, `cfg(target_arch)` and `cfg(target_family)` read them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetFacts {
    /// The target, as Cargo and the compiler take it: a triple (`aarch64-apple-ios`) or the
    /// path of a file of target specification.
    pub triple: String,
    /// Its name ([`target_name`]), which the build mark writes.
    pub name: String,
    /// Its system (`ios`, `macos`, `linux`, `android`, `windows`…).
    pub os: String,
    /// Its architecture (`aarch64`, `x86_64`…).
    pub arch: String,
    /// Its families (`unix`, `windows`, `wasm`).
    pub families: Vec<String>,
}

impl TargetFacts {
    /// Whether the target is in the family `family`.
    pub fn is_in_family(&self, family: &str) -> bool {
        self.families.iter().any(|known| known == family)
    }

    /// Whether the target is in the WebAssembly family.
    pub fn is_wasm(&self) -> bool {
        self.is_in_family(WASM_FAMILY)
    }
}

/// The name of the target `target`: a triple stays as it is; a file of target
/// specification gives its name without its directory and its extension
/// (`./targets/console.json` gives `console`).
pub fn target_name(target: &str) -> String {
    let path = Path::new(target);
    match path.file_stem() {
        Some(stem)
            if path
                .extension()
                .is_some_and(|extension| extension == TARGET_SPECIFICATION_EXTENSION) =>
        {
            stem.to_string_lossy().into_owned()
        }
        _ => target.to_owned(),
    }
}

/// The target `target` as Cargo and the compiler take it from any directory: a file of
/// target specification made whole against the current directory, as the root of a project
/// is; a triple as it is.
pub(crate) fn whole_target(target: &str) -> Result<String, EngineError> {
    let path = Path::new(target);
    if path
        .extension()
        .is_some_and(|extension| extension == TARGET_SPECIFICATION_EXTENSION)
    {
        Ok(absolute(path)?.to_string_lossy().into_owned())
    } else {
        Ok(target.to_owned())
    }
}

/// `path` made whole against the current directory, so that a program run in another
/// directory finds it; an empty path is the current directory.
pub(crate) fn absolute(path: &Path) -> Result<PathBuf, EngineError> {
    let path = if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    };
    std::path::absolute(path).map_err(|error| io_failed("find", path, &error))
}

/// What a description of the packages is asked for.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MetadataRequest<'a> {
    /// Only the packages of the workspace, without resolving dependencies. Otherwise every
    /// feature is on, so that every package a set of features can reach is described: what
    /// one build links is read from its tree.
    pub no_deps: bool,
    /// The target whose packages are kept; every target when none.
    pub target: Option<&'a str>,
    /// The directory Cargo runs from, whose configuration it reads; the manifest's when
    /// none.
    pub from: Option<&'a Path>,
}

impl RustTools {
    /// The facts of `triple`, as the compiler that `directory` pins knows them.
    pub fn target_facts(&self, triple: &str, directory: &Path) -> Result<TargetFacts, EngineError> {
        let mut command = Command::new(&self.rustc);
        command
            .args(["--print", "cfg", "--target", triple])
            .current_dir(absolute(directory)?);
        let printed = run(&mut command, &self.rustc)?;
        let mut facts = TargetFacts {
            triple: triple.to_owned(),
            name: target_name(triple),
            os: String::new(),
            arch: String::new(),
            families: Vec::new(),
        };
        for line in printed.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim_matches('"');
            match key {
                "target_os" => facts.os = value.to_owned(),
                "target_arch" => facts.arch = value.to_owned(),
                "target_family" => facts.families.push(value.to_owned()),
                _ => {}
            }
        }
        if facts.os.is_empty() || facts.arch.is_empty() {
            return Err(output_invalid(
                &self.rustc,
                "the system and architecture of the target",
            ));
        }
        Ok(facts)
    }

    /// What the compiler that `directory` pins says of its version, whole: the version, its
    /// commit, its target and the version of its code generator.
    pub fn toolchain(&self, directory: &Path) -> Result<String, EngineError> {
        let mut command = Command::new(&self.rustc);
        command.arg("-vV").current_dir(absolute(directory)?);
        run(&mut command, &self.rustc)
    }

    /// Whether the compiler that `directory` pins knows the target `name` among those it
    /// builds for by their triple. An error of the compiler itself (not found, broken) is
    /// given as such, never taken for an unknown target.
    pub(crate) fn knows_target(&self, name: &str, directory: &Path) -> Result<bool, EngineError> {
        let mut command = Command::new(&self.rustc);
        command
            .args(["--print", "target-list"])
            .current_dir(absolute(directory)?);
        let printed = run(&mut command, &self.rustc)?;
        Ok(printed.lines().any(|known| known.trim() == name))
    }

    /// The target the compiler that `directory` pins runs on.
    pub fn host_triple(&self, directory: &Path) -> Result<String, EngineError> {
        self.toolchain(directory)?
            .lines()
            .find_map(|line| line.strip_prefix(HOST_LINE_PREFIX))
            .map(|host| host.trim().to_owned())
            .ok_or_else(|| output_invalid(&self.rustc, "the line of the host"))
    }

    /// Cargo's description of the package or workspace whose manifest is `manifest`.
    pub(crate) fn metadata(
        &self,
        manifest: &Path,
        request: MetadataRequest<'_>,
    ) -> Result<serde_json::Value, EngineError> {
        let mut command = self.cargo_command("metadata", manifest, request.from)?;
        command.args(["--format-version", METADATA_FORMAT_VERSION]);
        if request.no_deps {
            command.arg("--no-deps");
        } else {
            command.arg("--all-features");
        }
        if let Some(target) = request.target {
            command.args(["--filter-platform", target]);
        }
        let printed = run(&mut command, &self.cargo)?;
        serde_json::from_str(&printed)
            .map_err(|_| output_invalid(&self.cargo, "a description in JSON"))
    }

    /// The tree of what a build of the package at `manifest` links for `target`, with its
    /// default features off and `features` on: one line per package reached, its depth,
    /// then [`TREE_LINE_FORMAT`]. Unlike Cargo's description, which unites them with those
    /// of the tests and the build scripts, the features of each package are those of that
    /// build alone.
    pub(crate) fn tree(
        &self,
        manifest: &Path,
        from: &Path,
        features: &[String],
        target: &str,
    ) -> Result<String, EngineError> {
        let mut command = self.cargo_command("tree", manifest, Some(from))?;
        command.args([
            "--edges",
            "normal",
            "--prefix",
            "depth",
            "--format",
            TREE_LINE_FORMAT,
            "--target",
            target,
            "--no-default-features",
        ]);
        if !features.is_empty() {
            command.arg("--features").arg(features.join(","));
        }
        run(&mut command, &self.cargo)
    }

    /// The manifest of the workspace the package at `manifest` belongs to: its own, or the
    /// one of a workspace around it that lists it. Cargo refuses a package that a workspace
    /// around it does not list.
    pub(crate) fn workspace_manifest(&self, manifest: &Path) -> Result<PathBuf, EngineError> {
        let mut command = self.cargo_command("locate-project", manifest, None)?;
        command.args(["--workspace", "--message-format", "plain"]);
        let printed = run(&mut command, &self.cargo)?;
        Ok(PathBuf::from(printed.trim()))
    }

    /// The command `subcommand` of Cargo on the package at `manifest`, run in its
    /// directory; every path is whole.
    fn cargo_command(
        &self,
        subcommand: &str,
        manifest: &Path,
        from: Option<&Path>,
    ) -> Result<Command, EngineError> {
        let manifest = absolute(manifest)?;
        let mut command = Command::new(&self.cargo);
        match from {
            Some(directory) => {
                command.current_dir(absolute(directory)?);
            }
            None => {
                if let Some(directory) = manifest.parent() {
                    command.current_dir(directory);
                }
            }
        }
        command
            .arg(subcommand)
            .arg("--manifest-path")
            .arg(&manifest);
        Ok(command)
    }
}

static PROGRAM_FAILED_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "`{program} {arguments}` failed: {reason}",
    &["program", "arguments", "reason"],
    None,
    None,
);

static OUTPUT_INVALID_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "{program} printed no {expected}",
    &["program", "expected"],
    None,
    None,
);

/// Runs `command` to its end and gives what it printed; `program` names it in an error,
/// with what it wrote on its error output.
pub(crate) fn run(command: &mut Command, program: &Path) -> Result<String, EngineError> {
    let output = match command.output() {
        Ok(output) => output,
        Err(error) => return Err(program_failed(command, program, error.to_string())),
    };
    finished(command, program, output)
}

/// What `command`, which ran `program` to its end, printed; an error when it failed, with
/// what it wrote on its error output.
pub(crate) fn finished(
    command: &Command,
    program: &Path,
    output: std::process::Output,
) -> Result<String, EngineError> {
    if !output.status.success() {
        let written = String::from_utf8_lossy(&output.stderr);
        let reason = match written.trim() {
            "" => output.status.to_string(),
            said => said.to_owned(),
        };
        return Err(program_failed(command, program, reason));
    }
    String::from_utf8(output.stdout).map_err(|_| output_invalid(program, "text in UTF-8"))
}

/// `command`, which runs `program`, failed for `reason`; its arguments are written out only
/// then.
pub(crate) fn program_failed(command: &Command, program: &Path, reason: String) -> EngineError {
    let arguments: Vec<_> = command.get_args().map(OsStr::to_string_lossy).collect();
    fail(
        codes::PROGRAM_FAILED,
        &PROGRAM_FAILED_TEMPLATE,
        vec![
            ("program", path(program)),
            ("arguments", text(arguments.join(" "))),
            ("reason", text(reason)),
        ],
    )
}

/// `program` printed something else than `expected`.
pub(crate) fn output_invalid(program: &Path, expected: &str) -> EngineError {
    fail(
        codes::PROGRAM_OUTPUT_INVALID,
        &OUTPUT_INVALID_TEMPLATE,
        vec![("program", path(program)), ("expected", text(expected))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_names_drop_the_path_of_a_specification() {
        assert_eq!(target_name("aarch64-apple-ios"), "aarch64-apple-ios");
        assert_eq!(target_name("./targets/console.json"), "console");
        assert_eq!(
            target_name("thumbv7em-none-eabihf"),
            "thumbv7em-none-eabihf"
        );
    }

    #[test]
    fn a_relative_target_file_is_read_from_where_the_root_is() -> Result<(), EngineError> {
        let here =
            std::env::current_dir().map_err(|error| io_failed("find", Path::new("."), &error))?;
        let whole = whole_target("targets/console.json")?;
        assert_eq!(Path::new(&whole), here.join("targets/console.json"));
        assert_eq!(target_name(&whole), "console");
        assert_eq!(whole_target("aarch64-apple-ios")?, "aarch64-apple-ios");
        Ok(())
    }

    #[test]
    fn the_programs_are_those_the_settings_name() {
        let cargo = CargoSettings {
            program: String::from("/opt/rust/bin/cargo"),
        };
        let rustc = RustcSettings {
            program: String::from("rustc-nightly"),
        };
        let tools = RustTools::from_settings(&cargo, &rustc);
        assert_eq!(tools.cargo, Path::new("/opt/rust/bin/cargo"));
        assert_eq!(tools.rustc, Path::new("rustc-nightly"));
        // The defaults are those of the declarations: the programs found on the search path.
        let default = RustTools::default();
        assert_eq!(default.cargo, Path::new(&CargoSettings::default().program));
        assert_eq!(default.rustc, Path::new(&RustcSettings::default().program));
    }
}
