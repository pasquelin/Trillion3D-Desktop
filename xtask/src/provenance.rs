//! What makes a measure replayable: when and on which commit it ran, on which machine,
//! with which toolchain, and what outside the commit weighs on a build.
//!
//! A figure without its machine, its command and its commit is not a measure. The
//! command is recorded by the measure itself; everything else is gathered here.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};
use crate::json::{Shape, Value};
use crate::process;

/// Environment variables that change what a build does or how long it takes. Those that
/// are set are written in the result, so that a run can be replayed in the same
/// conditions. The list holds what Cargo and the compiler read, what selects the system
/// linker and its libraries, what selects the C compiler of a build script, and what
/// shares the jobs of a build with another build tool. `CI` is there because Cargo turns
/// incremental compilation off by default when it is set (Cargo 1.99): a build timed with
/// it is not the build a developer types. A measure that comes to rely on another
/// variable adds it here.
const RECORDED_VARIABLES: [&str; 21] = [
    "AR",
    "CARGO_ENCODED_RUSTFLAGS",
    CARGO_HOME_VARIABLE,
    "CARGO_INCREMENTAL",
    "CARGO_LOG",
    "CARGO_MAKEFLAGS",
    "CC",
    "CFLAGS",
    "CI",
    "CXX",
    "CXXFLAGS",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "MAKEFLAGS",
    "RUSTC",
    "RUSTC_BOOTSTRAP",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_WRAPPER",
    "RUSTFLAGS",
    "RUSTUP_TOOLCHAIN",
    "SDKROOT",
];

/// Prefixes of the families of variables recorded like the ones above: every setting of
/// the `build` table of Cargo (its compiler, its wrappers, its jobs, its directories), the
/// overrides of a profile, the settings of one target (its linker, its compiler flags),
/// and the features of Cargo that are not stable yet.
const RECORDED_VARIABLE_PREFIXES: [&str; 4] = [
    "CARGO_BUILD_",
    "CARGO_PROFILE_",
    "CARGO_TARGET_",
    "CARGO_UNSTABLE_",
];

/// Directory, in the workspace root and in each directory above it, where Cargo looks
/// for configuration. In the home directory, it is also the default home of Cargo.
const CONFIGURATION_DIRECTORY: &str = ".cargo";

/// The names Cargo accepts for a configuration file.
const CONFIGURATION_FILES: [&str; 2] = ["config.toml", "config"];

/// Variable that names the home of Cargo, where its user-wide configuration lives.
const CARGO_HOME_VARIABLE: &str = "CARGO_HOME";

/// What stands for the home of Cargo in a result, whose place on the machine is not
/// part of it.
const CARGO_HOME_LABEL: &str = "<cargo home>";

/// What stands for the home directory of the user in a result: results are committed, and
/// the name of the user is not part of them.
pub(crate) const HOME_LABEL: &str = "<home>";

/// What a result records for `CARGO_HOME` when it names the default place, the
/// configuration directory of the home directory.
const DEFAULT_CARGO_HOME_VALUE: &str = "<default>";

/// Reads the answer of `git rev-parse`.
const GIT_ANSWER: Shape<'static> = Shape::of("the answer of `git rev-parse`");

/// Name of the fingerprint written for each configuration file: the 64-bit FNV-1a hash
/// of its content. It tells two contents apart; it protects nothing, and needs not to.
const FINGERPRINT_ALGORITHM: &str = "fnv1a-64";

/// Starting value of an FNV-1a 64-bit hash, fixed by its definition.
const FINGERPRINT_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// Multiplier of an FNV-1a 64-bit hash, fixed by its definition.
const FINGERPRINT_PRIME: u64 = 0x0100_0000_01b3;

/// Where and when a measure ran.
#[derive(Debug)]
pub struct Provenance {
    date: String,
    commit: String,
    tree_changes: Vec<TreeChange>,
    machine: Machine,
    toolchain: Toolchain,
    environment: Vec<(String, String)>,
    configuration_files: Vec<ConfigurationFile>,
}

impl Provenance {
    /// Gathers the provenance of a measure of the workspace rooted at `root`.
    pub fn collect(root: &Path) -> Result<Self> {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::ClockBeforeEpoch)?;
        let repository = Repository::of(root)?;
        Ok(Self {
            date: utc_date(elapsed.as_secs()),
            tree_changes: tree_changes(root)?
                .into_iter()
                .map(|path| TreeChange::of(&repository.top, path))
                .collect(),
            configuration_files: configuration_files(root, cargo_home().as_deref(), &repository)?,
            commit: repository.commit,
            machine: Machine::describe(),
            toolchain: Toolchain::describe(root)?,
            environment: recorded_environment(env::home_dir().as_deref()),
        })
    }

    /// The members the provenance adds to the result of a measure, in order.
    pub fn to_json(&self) -> [(&'static str, Value); 7] {
        let environment = Value::object(
            self.environment
                .iter()
                .map(|(name, value)| (name.as_str(), Value::string(value.as_str()))),
        );
        let files = self
            .configuration_files
            .iter()
            .map(ConfigurationFile::to_json)
            .collect();
        [
            ("date", Value::string(self.date.as_str())),
            ("commit", Value::string(self.commit.as_str())),
            (
                "tree_changes",
                Value::Array(self.tree_changes.iter().map(TreeChange::to_json).collect()),
            ),
            ("machine", self.machine.to_json()),
            ("toolchain", self.toolchain.to_json()),
            ("environment", environment),
            ("cargo_configuration_files", Value::Array(files)),
        ]
    }
}

impl Provenance {
    /// What makes the conditions of the measure other than those a measure asks for: a
    /// machine that does not run on mains, or runs in its low-power mode. The result
    /// already records both; these are said before the measure, which goes on.
    pub fn condition_warnings(&self) -> Vec<String> {
        let platform = &self.machine.platform;
        let mut warnings = Vec::new();
        if let Some(source) = platform
            .power_source
            .as_deref()
            .filter(|source| *source != MAINS_POWER_SOURCE)
        {
            warnings.push(format!(
                "the machine runs on {source}, not on mains: trials may be slower"
            ));
        }
        if platform.low_power_mode == Some(true) {
            warnings.push("the low-power mode is on: trials may be slower".to_owned());
        }
        warnings
    }
}

/// How a result names the mains as the power source of the machine.
const MAINS_POWER_SOURCE: &str = "mains";

/// A path that differs between the working tree and its commit.
#[derive(Debug, PartialEq)]
struct TreeChange {
    /// The path, as git writes it, relative to the top of the working tree.
    path: String,
    /// The fingerprint of its content as the measure found it: two measures of the same
    /// commit with a file changed two ways are told apart. `None` for a path that is not
    /// a file, deleted or a directory.
    fingerprint: Option<String>,
}

impl TreeChange {
    /// The change of `path`, relative to the top of the working tree `top`.
    fn of(top: &Path, path: String) -> Self {
        let file = top.join(&path);
        let fingerprint = fs::symlink_metadata(&file)
            .is_ok_and(|metadata| metadata.is_file())
            .then(|| fs::read(&file).ok())
            .flatten()
            .map(|content| fingerprint(&content));
        Self { path, fingerprint }
    }

    fn to_json(&self) -> Value {
        Value::object([
            ("path", Value::string(self.path.as_str())),
            (
                "fingerprint",
                Value::optional_string(self.fingerprint.as_deref()),
            ),
        ])
    }
}

/// The repository that holds the workspace, at the commit of its working tree.
struct Repository {
    /// The top directory of the working tree, as git names it: where git runs.
    top: PathBuf,
    /// The same directory resolved, as paths are compared: git and the system may spell
    /// it differently, on Windows in particular.
    resolved_top: PathBuf,
    /// The commit checked out.
    commit: String,
}

impl Repository {
    fn of(root: &Path) -> Result<Self> {
        let answer =
            process::capture(process::git(root).args(["rev-parse", "--show-toplevel", "HEAD"]))?;
        let mut lines = answer.lines().map(str::trim);
        let (Some(top), Some(commit)) = (lines.next(), lines.next()) else {
            return Err(GIT_ANSWER.error("line for the commit, after the top directory"));
        };
        let top = PathBuf::from(top);
        Ok(Self {
            resolved_top: fs::canonicalize(&top).map_err(Error::io("resolve", &top))?,
            top,
            commit: commit.to_owned(),
        })
    }

    /// Which of `files` the commit holds, given relative to the top directory.
    fn committed(&self, files: &[&Path]) -> Result<Vec<PathBuf>> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        // Git spells paths with forward slashes, on every system.
        let spelled = files.iter().map(|file| {
            file.components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        });
        let listing = process::capture(
            process::git(&self.top)
                .args(["ls-tree", "-r", "-z", "--name-only", "HEAD", "--"])
                .args(spelled),
        )?;
        Ok(listing
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .collect())
    }
}

/// The paths that differ between the working tree and its commit, in the stable format of
/// git; empty when nothing does. A file git does not track yet counts, whatever the
/// configuration of git says about showing such files; a directory it does not track at
/// all is one path, ending with a slash.
pub fn tree_changes(root: &Path) -> Result<Vec<String>> {
    let status = process::capture(process::git(root).args([
        "status",
        "--porcelain=v1",
        "-z",
        "--untracked-files=normal",
    ]))?;
    Ok(changed_paths(&status))
}

/// Reads the paths of `git status --porcelain=v1 -z`: each entry is two letters of state,
/// a space and a path; a renamed or copied file is followed by the path it came from,
/// which is not recorded.
fn changed_paths(status: &str) -> Vec<String> {
    /// Letters of state, then a space, before the path of an entry.
    const STATE_WIDTH: usize = 3;
    let mut paths = Vec::new();
    let mut entries = status.split('\0').filter(|entry| !entry.is_empty());
    while let Some(entry) = entries.next() {
        let (state, path) = entry.split_at_checked(STATE_WIDTH).unwrap_or((entry, ""));
        if state.contains(['R', 'C']) {
            entries.next();
        }
        paths.push(path.to_owned());
    }
    paths
}

/// The machine a measure ran on. A fact the system does not give is left unknown rather
/// than guessed.
#[derive(Debug)]
struct Machine {
    platform: PlatformFacts,
    logical_cpus: Option<usize>,
}

impl Machine {
    fn describe() -> Self {
        Self {
            platform: platform::facts(),
            logical_cpus: thread::available_parallelism().ok().map(usize::from),
        }
    }

    fn to_json(&self) -> Value {
        let platform = &self.platform;
        Value::object([
            ("model", Value::optional_string(platform.model.as_deref())),
            ("chip", Value::optional_string(platform.chip.as_deref())),
            ("architecture", Value::string(env::consts::ARCH)),
            (
                "logical_cpus",
                self.logical_cpus.map_or(Value::Null, Value::count),
            ),
            (
                "memory_bytes",
                platform
                    .memory_bytes
                    .map_or(Value::Null, |bytes| Value::Number(bytes.to_string())),
            ),
            ("system", Value::string(env::consts::OS)),
            (
                "system_version",
                Value::optional_string(platform.system_version.as_deref()),
            ),
            (
                "power_source",
                Value::optional_string(platform.power_source.as_deref()),
            ),
            (
                "low_power_mode",
                platform.low_power_mode.map_or(Value::Null, Value::Bool),
            ),
            (
                "energy_mode_setting",
                Value::optional_string(platform.energy_mode_setting.as_deref()),
            ),
        ])
    }
}

/// What only the system can tell about the machine.
#[derive(Debug, Default, PartialEq)]
struct PlatformFacts {
    model: Option<String>,
    chip: Option<String>,
    memory_bytes: Option<u64>,
    system_version: Option<String>,
    /// What powers the machine: `mains`, `battery`, or the name the system gives.
    power_source: Option<String>,
    /// Whether the system runs in its low-power mode, which slows a build.
    low_power_mode: Option<bool>,
    /// The setting that selects the energy mode, as the system prints it.
    energy_mode_setting: Option<String>,
}

#[cfg(target_os = "macos")]
mod platform {
    //! The reference machine runs macOS: the facts come from the system's own tools. Each
    //! line they print names its fact, so a fact the system does not give stays unknown.

    use std::process::{Command, Stdio};

    use super::PlatformFacts;
    use crate::process;

    /// What the power tool is asked for the thermal state of the machine.
    const THERMAL_STATE_QUERY: [&str; 2] = ["-g", "therm"];

    /// The tool that runs a developer tool of the system, and what it runs: the linker,
    /// asked for its version.
    const DEVELOPER_TOOL_RUNNER: &str = "xcrun";
    const LINKER_VERSION_QUERY: [&str; 2] = ["ld", "-v"];

    /// The C compiler of the system, and what asks it for its version.
    const C_COMPILER: &str = "cc";
    const C_COMPILER_VERSION_QUERY: &str = "--version";

    /// Where a command prints the line that is read.
    #[derive(Clone, Copy)]
    enum Stream {
        /// Its standard output.
        Output,
        /// Its error stream, where some tools print their version.
        Error,
    }

    /// The first line a command prints on `stream`, for a fact that is recorded when it
    /// can be read and left unknown otherwise: `None` when the command is absent, fails or
    /// prints nothing there.
    fn first_line(command: &mut Command, stream: Stream) -> Option<String> {
        let output = command.stdin(Stdio::null()).output().ok()?;
        if !output.status.success() {
            return None;
        }
        let printed = match stream {
            Stream::Output => output.stdout,
            Stream::Error => output.stderr,
        };
        let line = String::from_utf8(printed).ok()?;
        let line = line.lines().next()?.trim();
        (!line.is_empty()).then(|| line.to_owned())
    }

    /// The lines the power tool prints on the thermal state, as it prints them; `None`
    /// when it prints nothing.
    pub(super) fn thermal_state() -> Option<Vec<String>> {
        let answer = process::lenient_output(Command::new(POWER_TOOL).args(THERMAL_STATE_QUERY))?;
        let lines: Vec<String> = answer
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        (!lines.is_empty()).then_some(lines)
    }

    /// The first line of the version of the system's linker and of its C compiler.
    pub(super) fn native_tools() -> (Option<String>, Option<String>) {
        (
            first_line(
                Command::new(DEVELOPER_TOOL_RUNNER).args(LINKER_VERSION_QUERY),
                Stream::Error,
            ),
            first_line(
                Command::new(C_COMPILER).arg(C_COMPILER_VERSION_QUERY),
                Stream::Output,
            ),
        )
    }

    /// Names asked from the kernel: the model of the machine, its processor, its memory.
    const KERNEL_STATE_NAMES: [&str; 3] = ["hw.model", "machdep.cpu.brand_string", "hw.memsize"];

    /// What separates a name from its value in the answer of the kernel.
    const KERNEL_STATE_SEPARATOR: &str = ": ";

    /// What separates a field from its value in the description of the system version.
    const SYSTEM_VERSION_SEPARATOR: &str = ":";

    /// The power tool, and what it is asked: where the power comes from, then the
    /// settings in use.
    const POWER_TOOL: &str = "pmset";
    const POWER_SOURCE_QUERY: [&str; 2] = ["-g", "batt"];
    const POWER_SETTINGS_QUERY: [&str; 1] = ["-g"];

    /// The power sources the power tool names, and how a result names them.
    const POWER_SOURCES: [(&str, &str); 2] = [
        ("AC Power", super::MAINS_POWER_SOURCE),
        ("Battery Power", "battery"),
    ];

    /// The settings that select the energy mode, by the release of the system that prints
    /// them, and the value of each that means the low-power mode.
    const ENERGY_MODE_SETTINGS: [(&str, &str); 2] = [("powermode", "1"), ("lowpowermode", "1")];

    pub(super) fn facts() -> PlatformFacts {
        let kernel = process::lenient_output(Command::new("sysctl").args(KERNEL_STATE_NAMES))
            .unwrap_or_default();
        let version = process::lenient_output(&mut Command::new("sw_vers")).unwrap_or_default();
        let source = first_line(
            Command::new(POWER_TOOL).args(POWER_SOURCE_QUERY),
            Stream::Output,
        );
        let settings = process::lenient_output(Command::new(POWER_TOOL).args(POWER_SETTINGS_QUERY))
            .unwrap_or_default();
        read_facts(&kernel, &version, source.as_deref(), &settings)
    }

    /// The facts the answers of the system tools give.
    pub(super) fn read_facts(
        kernel: &str,
        version: &str,
        source: Option<&str>,
        settings: &str,
    ) -> PlatformFacts {
        let state = |name: &str| named(kernel, KERNEL_STATE_SEPARATOR, name);
        let field = |name: &str| named(version, SYSTEM_VERSION_SEPARATOR, name);
        let energy_mode = settings.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next()?;
            let value = words.next()?;
            ENERGY_MODE_SETTINGS
                .iter()
                .find(|(setting, _)| *setting == name)
                .map(|(_, low)| (format!("{name} {value}"), value == *low))
        });
        let [model, chip, memory] = KERNEL_STATE_NAMES;
        PlatformFacts {
            model: state(model),
            chip: state(chip),
            memory_bytes: state(memory).and_then(|bytes| bytes.parse().ok()),
            system_version: match (field("ProductVersion"), field("BuildVersion")) {
                (Some(version), Some(build)) => Some(format!("{version} ({build})")),
                (version, _) => version,
            },
            power_source: source.and_then(power_source),
            low_power_mode: energy_mode.as_ref().map(|(_, low)| *low),
            energy_mode_setting: energy_mode.map(|(setting, _)| setting),
        }
    }

    /// The value of the first line of `text` that names `name` before `separator`.
    fn named(text: &str, separator: &str, name: &str) -> Option<String> {
        text.lines().find_map(|line| {
            let (found, value) = line.split_once(separator)?;
            (found.trim() == name).then(|| value.trim().to_owned())
        })
    }

    /// The source named in `Now drawing from 'AC Power'`.
    fn power_source(line: &str) -> Option<String> {
        let (_, rest) = line.split_once('\'')?;
        let (name, _) = rest.split_once('\'')?;
        let known = POWER_SOURCES.iter().find(|(printed, _)| *printed == name);
        Some(known.map_or(name, |(_, recorded)| recorded).to_owned())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn reads_the_first_line_a_command_prints_where_it_prints_it() {
            let line = first_line(Command::new("cargo").arg("--version"), Stream::Output);
            assert!(
                line.as_deref()
                    .is_some_and(|line| line.starts_with("cargo ")),
                "{line:?}"
            );
            // Nothing on the error stream, a command that fails, a command that is absent.
            assert_eq!(
                first_line(Command::new("cargo").arg("--version"), Stream::Error),
                None
            );
            assert_eq!(
                first_line(
                    Command::new("cargo").arg("xtask-test-no-such-subcommand"),
                    Stream::Error
                ),
                None
            );
            assert_eq!(
                first_line(
                    &mut Command::new("xtask-test-no-such-program"),
                    Stream::Output
                ),
                None
            );
        }

        #[test]
        fn reads_the_tools_and_the_thermal_state_of_this_machine() {
            let (linker, c_compiler) = native_tools();
            assert!(linker.is_some(), "no linker version");
            assert!(c_compiler.is_some(), "no C compiler version");
            // The thermal state is read as it is printed, when it is printed.
            if let Some(lines) = thermal_state() {
                assert!(
                    lines
                        .iter()
                        .all(|line| !line.is_empty() && line.trim() == line)
                );
            }
        }

        #[test]
        fn reads_each_fact_by_its_name() {
            let facts = read_facts(
                "hw.model: Mac14,6\nmachdep.cpu.brand_string: Apple M2 Max\n\
                 hw.memsize: 103079215104\n",
                "ProductName:\t\tmacOS\nProductVersion:\t\t27.0\nBuildVersion:\t\t26A428\n",
                Some("Now drawing from 'AC Power'"),
                "System-wide power settings:\nCurrently in use:\n standby              1\n \
                 Sleep On Power Button 1\n hibernatefile        /var/vm/sleepimage\n \
                 sleep                0 (sleep prevented by powerd)\n \
                 powermode            2\n womp                 1\n",
            );
            assert_eq!(
                facts,
                PlatformFacts {
                    model: Some("Mac14,6".to_owned()),
                    chip: Some("Apple M2 Max".to_owned()),
                    memory_bytes: Some(103_079_215_104),
                    system_version: Some("27.0 (26A428)".to_owned()),
                    power_source: Some("mains".to_owned()),
                    low_power_mode: Some(false),
                    energy_mode_setting: Some("powermode 2".to_owned()),
                }
            );
        }

        #[test]
        fn leaves_unknown_what_the_system_does_not_say() {
            // The kernel lacks the processor name; the power tool is absent.
            let facts = read_facts("hw.model: Mac14,6\nhw.memsize: x\n", "", None, "");
            assert_eq!(
                facts,
                PlatformFacts {
                    model: Some("Mac14,6".to_owned()),
                    ..PlatformFacts::default()
                }
            );
            let on_battery = read_facts(
                "",
                "",
                Some("Now drawing from 'Battery Power'"),
                " lowpowermode 1\n",
            );
            assert_eq!(on_battery.power_source.as_deref(), Some("battery"));
            assert_eq!(on_battery.low_power_mode, Some(true));
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    //! No measure is published from another system yet: nothing is read, and the result
    //! says so by leaving these facts unknown.

    use super::PlatformFacts;

    pub(super) fn facts() -> PlatformFacts {
        PlatformFacts::default()
    }

    pub(super) fn thermal_state() -> Option<Vec<String>> {
        None
    }

    pub(super) fn native_tools() -> (Option<String>, Option<String>) {
        (None, None)
    }
}

/// The lines the system prints on the thermal state of the machine, as it prints them;
/// `None` where it is not read: on another system than the reference one, or when the
/// system says nothing. Read before the first trial and after the last, outside the
/// clock.
pub fn thermal_state() -> Option<Vec<String>> {
    platform::thermal_state()
}

/// The toolchain that builds the workspace.
#[derive(Debug)]
struct Toolchain {
    cargo: String,
    compiler: Option<String>,
    host: Option<String>,
    code_generator: Option<String>,
    /// The first line of the version of the system's linker.
    linker: Option<String>,
    /// The first line of the version of the system's C compiler, which builds the C and
    /// C++ of build scripts.
    c_compiler: Option<String>,
}

impl Toolchain {
    /// Asks Cargo and the compiler, from the workspace root: the toolchain a directory
    /// selects is the one that builds it.
    fn describe(root: &Path) -> Result<Self> {
        let cargo = process::capture(process::cargo().arg("--version").current_dir(root))?;
        let compiler = process::capture(process::compiler().arg("-vV").current_dir(root))?;
        let field = |name: &str| {
            compiler
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .map(|v| v.trim().to_owned())
        };
        // Their versions name no path; the home directory is hidden all the same.
        let home = env::home_dir();
        let hidden = |line: Option<String>| line.map(|line| without_home(&line, home.as_deref()));
        let (linker, c_compiler) = platform::native_tools();
        Ok(Self {
            cargo: cargo.trim().to_owned(),
            compiler: first_text_line(&compiler),
            host: field("host:"),
            code_generator: field("LLVM version:"),
            linker: hidden(linker),
            c_compiler: hidden(c_compiler),
        })
    }

    fn to_json(&self) -> Value {
        Value::object([
            ("cargo", Value::string(self.cargo.as_str())),
            ("compiler", Value::optional_string(self.compiler.as_deref())),
            ("host", Value::optional_string(self.host.as_deref())),
            (
                "llvm",
                Value::optional_string(self.code_generator.as_deref()),
            ),
            ("linker", Value::optional_string(self.linker.as_deref())),
            (
                "c_compiler",
                Value::optional_string(self.c_compiler.as_deref()),
            ),
        ])
    }
}

/// The first line of `text`, trimmed; `None` when there is none, or it is empty: a fact
/// left unknown rather than guessed.
fn first_text_line(text: &str) -> Option<String> {
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

/// `path` without a final separator, and with no separator doubled after its first
/// character, which may start a network path.
fn plain_path(path: &str) -> String {
    let mut plain = String::with_capacity(path.len());
    let mut after_separator = false;
    for character in path.chars() {
        let separator = std::path::is_separator(character);
        if !(separator && after_separator && plain.len() > 1) {
            plain.push(character);
        }
        after_separator = separator;
    }
    while plain.len() > 1 && plain.ends_with(std::path::is_separator) {
        plain.pop();
    }
    plain
}

/// The recorded variables that are set, sorted by name, with the home directory `home`
/// written as a label. `CARGO_HOME` at its default place, which the Cargo of rustup always
/// sets, is only said to be the default.
fn recorded_environment(home: Option<&Path>) -> Vec<(String, String)> {
    let cargo_home_default = home.map(default_cargo_home);
    let mut environment: Vec<(String, String)> = env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.to_string_lossy().into_owned();
            if !is_recorded(&name) {
                return None;
            }
            let value = if name == CARGO_HOME_VARIABLE
                && cargo_home_default.as_deref() == Some(Path::new(&value))
            {
                DEFAULT_CARGO_HOME_VALUE.to_owned()
            } else {
                without_home(&value.to_string_lossy(), home)
            };
            Some((name, value))
        })
        .collect();
    environment.sort();
    environment
}

/// `text` with every mention of the home directory `home` written as [`HOME_LABEL`]: the
/// home itself, ended by the end of a path (`/Users/ann` is not mentioned in
/// `/Users/anne`). The home is first written plainly: no final separator, no separator
/// doubled after the first character, its separators kept as written. A home that is the
/// root of the file system, empty, or none, leaves the text as it is.
pub fn without_home(text: &str, home: Option<&Path>) -> String {
    let Some(home) = home.and_then(Path::to_str).map(plain_path) else {
        return text.to_owned();
    };
    if Path::new(&home).parent().is_none() {
        return text.to_owned();
    }
    let home = home.as_str();
    let mut written = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find(home) {
        let after = &rest[position + home.len()..];
        let ends_a_path = after
            .chars()
            .next()
            .is_none_or(|next| !(next.is_alphanumeric() || "_-.".contains(next)));
        written.push_str(&rest[..position]);
        written.push_str(if ends_a_path { HOME_LABEL } else { home });
        rest = after;
    }
    written.push_str(rest);
    written
}

fn is_recorded(name: &str) -> bool {
    RECORDED_VARIABLES.contains(&name)
        || RECORDED_VARIABLE_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// The home of Cargo: the directory its variable names, or the configuration directory
/// of the home directory.
fn cargo_home() -> Option<PathBuf> {
    env::var_os(CARGO_HOME_VARIABLE)
        .map(PathBuf::from)
        .or_else(|| env::home_dir().as_deref().map(default_cargo_home))
}

/// Where Cargo makes its home when its variable is not set: the configuration directory
/// of the home directory `home`.
fn default_cargo_home(home: &Path) -> PathBuf {
    home.join(CONFIGURATION_DIRECTORY)
}

/// A configuration file Cargo reads for a build of the workspace.
#[derive(Debug, PartialEq)]
struct ConfigurationFile {
    /// Where it is, relative to the workspace root, or under the home of Cargo.
    label: String,
    /// Whether the commit holds it: a file outside the commit can change without the
    /// commit changing.
    in_commit: bool,
    /// The fingerprint of its content, so that a replay can tell whether it changed. The
    /// content itself is never recorded.
    fingerprint: String,
}

impl ConfigurationFile {
    fn to_json(&self) -> Value {
        Value::object([
            ("path", Value::string(self.label.as_str())),
            ("in_commit", Value::Bool(self.in_commit)),
            ("fingerprint", Value::string(self.fingerprint.as_str())),
        ])
    }
}

/// The fingerprint of a content, named after its algorithm.
pub fn fingerprint(content: &[u8]) -> String {
    let hash = content.iter().fold(FINGERPRINT_OFFSET_BASIS, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FINGERPRINT_PRIME)
    });
    format!("{FINGERPRINT_ALGORITHM}:{hash:016x}")
}

/// The configuration files Cargo merges for a build started at `root`: those of `root`
/// and of every directory above it, then the one of the home of Cargo.
///
/// They are written relative to `root`: a configuration file above the root is outside
/// the workspace, and a build in a working tree nested in another checkout merges both.
fn configuration_files(
    root: &Path,
    cargo_home: Option<&Path>,
    repository: &Repository,
) -> Result<Vec<ConfigurationFile>> {
    // Each file found, with its label.
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut list = |directory: &Path, prefix: &str| {
        for name in CONFIGURATION_FILES {
            let file = directory.join(name);
            if file.is_file() {
                found.push((format!("{prefix}/{name}"), file));
            }
        }
    };
    let mut home_is_above = false;
    for (depth, directory) in root.ancestors().enumerate() {
        let directory = directory.join(CONFIGURATION_DIRECTORY);
        if cargo_home == Some(directory.as_path()) {
            home_is_above = true;
            list(&directory, CARGO_HOME_LABEL);
        } else {
            list(
                &directory,
                &format!("{}{CONFIGURATION_DIRECTORY}", "../".repeat(depth)),
            );
        }
    }
    if let Some(home) = cargo_home.filter(|_| !home_is_above) {
        list(home, CARGO_HOME_LABEL);
    }

    // Where each file lies in the working tree, if it does: each file is resolved, and
    // compared with the resolved top of the tree. Then one question to git for all of them.
    let inside: Vec<Option<PathBuf>> = found
        .iter()
        .map(|(_, file)| {
            let resolved = fs::canonicalize(file).map_err(Error::io("resolve", file))?;
            Ok(resolved
                .strip_prefix(&repository.resolved_top)
                .ok()
                .map(Path::to_path_buf))
        })
        .collect::<Result<_>>()?;
    let asked: Vec<&Path> = inside.iter().flatten().map(PathBuf::as_path).collect();
    let committed = repository.committed(&asked)?;
    found
        .into_iter()
        .zip(inside)
        .map(|((label, file), relative)| {
            let content = fs::read(&file).map_err(Error::io("read", &file))?;
            let in_commit = relative.is_some_and(|relative| committed.contains(&relative));
            Ok(ConfigurationFile {
                label,
                in_commit,
                fingerprint: fingerprint(&content),
            })
        })
        .collect()
}

/// Seconds in a day.
const SECONDS_PER_DAY: u64 = 86_400;

/// Seconds in an hour.
const SECONDS_PER_HOUR: u64 = 3_600;

/// Seconds in a minute.
const SECONDS_PER_MINUTE: u64 = 60;

/// The UTC date and time, in ISO 8601, of a number of seconds counted from 1970.
fn utc_date(seconds: u64) -> String {
    let (year, month, day) = calendar_date(seconds / SECONDS_PER_DAY);
    let second_of_day = seconds % SECONDS_PER_DAY;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        second_of_day / SECONDS_PER_HOUR,
        second_of_day % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
        second_of_day % SECONDS_PER_MINUTE
    )
}

/// The year, month and day, in the Gregorian calendar, of a day counted from 1970-01-01.
///
/// The calendar repeats every 400 years. Days are counted from a 1 March, so that the
/// leap day ends a year instead of cutting it: within such a year the months follow a
/// regular pattern of 153 days every five months.
fn calendar_date(days: u64) -> (u64, u64, u64) {
    /// Days from 0000-03-01 to 1970-01-01.
    const DAYS_BEFORE_1970: u64 = 719_468;
    const DAYS_PER_400_YEARS: u64 = 146_097;
    const DAYS_PER_100_YEARS: u64 = 36_524;
    const DAYS_PER_4_YEARS: u64 = 1_461;
    const DAYS_PER_YEAR: u64 = 365;
    const DAYS_PER_5_MONTHS: u64 = 153;
    const MONTHS_PER_YEAR: u64 = 12;
    /// Months from March, where the count starts, to the end of the calendar year.
    const MONTHS_FROM_MARCH_TO_DECEMBER: u64 = 10;

    let day = days + DAYS_BEFORE_1970;
    let cycle = day / DAYS_PER_400_YEARS;
    let day_of_cycle = day % DAYS_PER_400_YEARS;
    let year_of_cycle = (day_of_cycle - day_of_cycle / (DAYS_PER_4_YEARS - 1)
        + day_of_cycle / DAYS_PER_100_YEARS
        - day_of_cycle / (DAYS_PER_400_YEARS - 1))
        / DAYS_PER_YEAR;
    let day_of_year =
        day_of_cycle - (DAYS_PER_YEAR * year_of_cycle + year_of_cycle / 4 - year_of_cycle / 100);
    // Counted from March: 0 is March, 11 is February.
    let month_from_march = (5 * day_of_year + 2) / DAYS_PER_5_MONTHS;
    let day_of_month = day_of_year - (DAYS_PER_5_MONTHS * month_from_march + 2) / 5 + 1;
    let (month, year_started) = if month_from_march < MONTHS_FROM_MARCH_TO_DECEMBER {
        (month_from_march + 3, 0)
    } else {
        (month_from_march + 3 - MONTHS_PER_YEAR, 1)
    };
    (
        year_of_cycle + cycle * 400 + year_started,
        month,
        day_of_month,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{self, TemporaryDirectory};

    #[test]
    fn writes_dates_across_leap_years_and_centuries() {
        assert_eq!(utc_date(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_date(86_399), "1970-01-01T23:59:59Z");
        assert_eq!(utc_date(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_date(1_709_251_199), "2024-02-29T23:59:59Z");
        assert_eq!(utc_date(1_735_689_600), "2025-01-01T00:00:00Z");
        assert_eq!(utc_date(1_794_873_599), "2026-11-16T23:59:59Z");
        assert_eq!(utc_date(4_102_444_800), "2100-01-01T00:00:00Z");
        // 2100 is not a leap year: 1 March follows 28 February.
        assert_eq!(utc_date(4_107_542_400), "2100-03-01T00:00:00Z");
    }

    #[test]
    fn records_only_the_variables_that_weigh_on_a_build() {
        for recorded in [
            "RUSTFLAGS",
            "CARGO_PROFILE_DEV_OPT_LEVEL",
            "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER",
            "CARGO_BUILD_RUSTC",
            "CARGO_BUILD_INCREMENTAL",
            "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
            "CARGO_BUILD_DEP_INFO_BASEDIR",
            "CARGO_HOME",
            "RUSTC_BOOTSTRAP",
            "CARGO_LOG",
            "CARGO_MAKEFLAGS",
            "MAKEFLAGS",
            "CI",
        ] {
            assert!(is_recorded(recorded), "{recorded}");
        }
        assert!(!is_recorded("CARGO_PKG_NAME"));
        assert!(!is_recorded("HOME"));
    }

    #[test]
    fn writes_no_home_directory() {
        let home = Some(Path::new("/Users/ann"));
        assert_eq!(
            without_home("-L /Users/ann/lib:/Users/anne/lib /Users/ann", home),
            "-L <home>/lib:/Users/anne/lib <home>"
        );
        assert_eq!(without_home("/opt/x", home), "/opt/x");
        // A home written with a final separator, or a doubled one, is the same home.
        for written in ["/Users/ann/", "/Users//ann", "/Users/ann//"] {
            assert_eq!(
                without_home("/Users/ann/lib", Some(Path::new(written))),
                "<home>/lib",
                "{written}"
            );
        }
        // The root, an empty home, or none, hide nothing.
        for root in ["/", "//", ""] {
            assert_eq!(
                without_home("/a/b", Some(Path::new(root))),
                "/a/b",
                "{root:?}"
            );
        }
        assert_eq!(without_home("/a/b", None), "/a/b");
    }

    #[test]
    fn reads_the_paths_that_differ_from_the_commit() {
        let status = " M crates/a/src/lib.rs\0R  new.rs\0old.rs\0?? results/\0A  added.rs\0\
                      C  copy.rs\0origin.rs\0?? with space.txt\0";
        assert_eq!(
            changed_paths(status),
            [
                "crates/a/src/lib.rs",
                "new.rs",
                "results/",
                "added.rs",
                "copy.rs",
                "with space.txt"
            ]
        );
        assert!(changed_paths("").is_empty());
    }

    #[test]
    fn leaves_unknown_a_version_that_says_nothing() {
        assert_eq!(first_text_line(""), None);
        assert_eq!(first_text_line("  \nrustc 1.0"), None);
        assert_eq!(
            first_text_line(" rustc 1.0 \nhost: x"),
            Some("rustc 1.0".to_owned())
        );
    }

    #[test]
    fn fingerprints_each_changed_file_as_it_is() -> Result<()> {
        let directory = TemporaryDirectory::create("tree-change")?;
        directory.write("changed.rs", "one")?;
        directory.write("untracked/inside.rs", "")?;
        let change = |path: &str| TreeChange::of(directory.path(), path.to_owned());
        assert_eq!(change("changed.rs").fingerprint, Some(fingerprint(b"one")));
        // Another content of the same file is told apart.
        directory.write("changed.rs", "two")?;
        assert_eq!(change("changed.rs").fingerprint, Some(fingerprint(b"two")));
        // A deleted file and a directory have no fingerprint.
        assert_eq!(change("deleted.rs").fingerprint, None);
        assert_eq!(change("untracked/").fingerprint, None);
        Ok(())
    }

    #[test]
    fn warns_of_a_machine_that_does_not_run_at_full_power() -> Result<()> {
        let mut provenance = Provenance::collect(Path::new(env!("CARGO_MANIFEST_DIR")))?;
        let platform = &mut provenance.machine.platform;
        platform.power_source = Some(MAINS_POWER_SOURCE.to_owned());
        platform.low_power_mode = Some(false);
        assert!(provenance.condition_warnings().is_empty());
        let platform = &mut provenance.machine.platform;
        platform.power_source = Some("battery".to_owned());
        platform.low_power_mode = Some(true);
        let warnings = provenance.condition_warnings();
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().any(|warning| warning.contains("battery")));
        // What is not known is not warned of.
        let platform = &mut provenance.machine.platform;
        platform.power_source = None;
        platform.low_power_mode = None;
        assert!(provenance.condition_warnings().is_empty());
        Ok(())
    }

    #[test]
    fn fingerprints_a_content_with_its_algorithm() {
        assert_eq!(fingerprint(b""), "fnv1a-64:cbf29ce484222325");
        assert_eq!(fingerprint(b"a"), "fnv1a-64:af63dc4c8601ec8c");
        assert_ne!(fingerprint(b"jobs = 1"), fingerprint(b"jobs = 2"));
    }

    #[test]
    fn describes_this_run() -> Result<()> {
        let provenance = Provenance::collect(Path::new(env!("CARGO_MANIFEST_DIR")))?;
        // A commit is forty hexadecimal digits, or sixty-four in a SHA-256 repository.
        assert!(
            provenance
                .commit
                .chars()
                .all(|digit| digit.is_ascii_hexdigit())
        );
        assert!(provenance.commit.len() >= 40, "{}", provenance.commit);
        assert!(
            provenance
                .toolchain
                .compiler
                .as_deref()
                .is_some_and(|compiler| compiler.starts_with("rustc "))
        );
        assert!(provenance.toolchain.cargo.starts_with("cargo "));
        assert!(provenance.toolchain.host.is_some());
        let json = Value::object(provenance.to_json());
        for member in [
            "date",
            "commit",
            "tree_changes",
            "machine",
            "toolchain",
            "environment",
            "cargo_configuration_files",
        ] {
            assert!(json.get(member).is_some(), "no `{member}`");
        }
        Ok(())
    }

    #[test]
    fn lists_the_configuration_of_the_root_and_of_what_is_above() -> Result<()> {
        let directory = TemporaryDirectory::create("configuration")?;
        directory.write(".cargo/config.toml", "a")?;
        test_support::commit(&directory)?;
        directory.write("nested/root/.cargo/config.toml", "")?;
        directory.write("elsewhere/home/config", "")?;
        let root = directory.path().join("nested/root");
        let repository = Repository::of(&root)?;
        let file = |label: &str, in_commit: bool, content: &[u8]| ConfigurationFile {
            label: label.to_owned(),
            in_commit,
            fingerprint: fingerprint(content),
        };
        let above = [
            file(".cargo/config.toml", false, b""),
            file("../../.cargo/config.toml", true, b"a"),
        ];

        // A home of Cargo that is not above the root comes last.
        let home = directory.path().join("elsewhere/home");
        let files = configuration_files(&root, Some(&home), &repository)?;
        assert_eq!(files.get(..above.len()), Some(&above[..]));
        assert_eq!(files.last(), Some(&file("<cargo home>/config", false, b"")));

        // A home of Cargo above the root is listed once, at its place and under its name.
        let home = directory.path().join(".cargo");
        let files = configuration_files(&root, Some(&home), &repository)?;
        let expected = [
            file(".cargo/config.toml", false, b""),
            file("<cargo home>/config.toml", true, b"a"),
        ];
        assert_eq!(files.get(..expected.len()), Some(&expected[..]));
        assert!(
            !files
                .iter()
                .any(|file| file.label == "../../.cargo/config.toml")
        );

        // No home of Cargo: only what is above the root.
        let files = configuration_files(&root, None, &repository)?;
        assert_eq!(files.get(..above.len()), Some(&above[..]));

        // A file the commit holds, changed in the tree: still in the commit, with the
        // fingerprint of what the build reads.
        directory.write(".cargo/config.toml", "b")?;
        let files = configuration_files(&root, None, &repository)?;
        assert_eq!(
            files.get(1),
            Some(&file("../../.cargo/config.toml", true, b"b"))
        );
        Ok(())
    }
}
