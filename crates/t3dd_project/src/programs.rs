//! The programs of the Rust toolchain the tool runs: `cargo`, for the description of a
//! game's resolved graph, and `rustc`, for the facts of a target and the version of the
//! compiler. Each runs to its end, outside any frame: this crate is never in a host.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use t3dd_base::{EngineError, MessageTemplate};

use crate::codes;
use crate::error::{fail, path, text};

/// The program of Cargo when none is given: found on the search path.
pub const DEFAULT_CARGO_PROGRAM: &str = "cargo";

/// The program of the compiler when none is given: found on the search path.
pub const DEFAULT_RUSTC_PROGRAM: &str = "rustc";

/// The version of Cargo's description format this crate reads.
const METADATA_FORMAT_VERSION: &str = "1";

/// What `rustc -vV` prints before the target it runs on.
const HOST_LINE_PREFIX: &str = "host: ";

/// The programs of the Rust toolchain the tool runs. Each is run in the directory of the
/// game, so that the toolchain the game pins is the one asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RustTools {
    /// Cargo.
    pub cargo: PathBuf,
    /// The compiler.
    pub rustc: PathBuf,
}

impl Default for RustTools {
    fn default() -> Self {
        Self {
            cargo: PathBuf::from(DEFAULT_CARGO_PROGRAM),
            rustc: PathBuf::from(DEFAULT_RUSTC_PROGRAM),
        }
    }
}

/// What the compiler says of a target: its system, its architecture and its families, as
/// `cfg(target_os)`, `cfg(target_arch)` and `cfg(target_family)` read them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetFacts {
    /// The target, as Cargo and the compiler name it (`aarch64-apple-ios`).
    pub triple: String,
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
}

/// What a description of a graph is asked for.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MetadataRequest<'a> {
    /// Only the packages of the workspace, without resolving dependencies.
    pub no_deps: bool,
    /// When given: the default features off, and these features of the root on.
    pub features: Option<&'a [String]>,
    /// The target whose graph is resolved; every target when none.
    pub target: Option<&'a str>,
}

impl RustTools {
    /// The facts of `triple`, as the compiler that `directory` pins knows them.
    pub fn target_facts(&self, triple: &str, directory: &Path) -> Result<TargetFacts, EngineError> {
        let mut command = Command::new(&self.rustc);
        command
            .args(["--print", "cfg", "--target", triple])
            .current_dir(directory);
        let printed = run(&mut command, &self.rustc)?;
        let mut facts = TargetFacts {
            triple: triple.to_owned(),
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
        command.arg("-vV").current_dir(directory);
        run(&mut command, &self.rustc)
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
        let mut command = Command::new(&self.cargo);
        command
            .args(["metadata", "--format-version", METADATA_FORMAT_VERSION])
            .arg("--manifest-path")
            .arg(manifest);
        if let Some(directory) = manifest.parent() {
            command.current_dir(directory);
        }
        if request.no_deps {
            command.arg("--no-deps");
        }
        if let Some(features) = request.features {
            command.arg("--no-default-features");
            if !features.is_empty() {
                command.arg("--features").arg(features.join(","));
            }
        }
        if let Some(target) = request.target {
            command.args(["--filter-platform", target]);
        }
        let printed = run(&mut command, &self.cargo)?;
        serde_json::from_str(&printed)
            .map_err(|_| output_invalid(&self.cargo, "a description in JSON"))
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
fn program_failed(command: &Command, program: &Path, reason: String) -> EngineError {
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
