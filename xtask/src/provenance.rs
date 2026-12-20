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

use crate::cargo_configuration::{
    CARGO_CONFIGURATION_DIRECTORY, CARGO_HOME_VARIABLE, CargoConfigurationPlace,
    cargo_configuration_files, cargo_home, default_cargo_home,
};
use crate::document::{self, Shape};
use crate::error::{Error, Result};
use crate::process;
use crate::words::action;
use serde_json::Value;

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
    /// Gathers the provenance of a measure of the workspace rooted at `root`, whose builds are
    /// given the values `given` of `--config`.
    pub fn collect(root: &Path, given: &[&str]) -> Result<Self> {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::ClockBeforeEpoch)?;
        let repository = Repository::of(root)?;
        Ok(Self {
            date: bench_runner::rfc3339_utc(elapsed.as_secs()),
            tree_changes: tree_changes(root)?
                .into_iter()
                .map(|path| TreeChange::of(&repository.top, path))
                .collect(),
            configuration_files: configuration_files(root, cargo_home().as_deref(), &repository)?,
            commit: repository.commit,
            machine: Machine::describe(),
            toolchain: Toolchain::describe(root, given)?,
            environment: recorded_environment(env::home_dir().as_deref()),
        })
    }

    /// The target Cargo builds for when given none, as the compiler names it.
    pub fn host(&self) -> Option<&str> {
        self.toolchain.host.as_deref()
    }

    /// The first line of the version of the system's linker.
    pub fn system_linker(&self) -> Option<&str> {
        self.toolchain.system_linker.as_deref()
    }

    /// The members the provenance adds to the result of a measure, in order, with the
    /// linker the build links with.
    pub fn to_json(&self, linker: &Linker) -> Vec<(&'static str, Value)> {
        let environment = document::object(
            self.environment
                .iter()
                .map(|(name, value)| (name.as_str(), document::string(value.as_str()))),
        );
        let files = self
            .configuration_files
            .iter()
            .map(ConfigurationFile::to_json)
            .collect();
        vec![
            ("date", document::string(self.date.as_str())),
            ("commit", document::string(self.commit.as_str())),
            (
                "tree_changes",
                Value::Array(self.tree_changes.iter().map(TreeChange::to_json).collect()),
            ),
            ("machine", self.machine.to_json()),
            ("toolchain", self.toolchain.to_json(linker)),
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
        document::object([
            ("path", document::string(self.path.as_str())),
            (
                "fingerprint",
                document::optional_string(self.fingerprint.as_deref()),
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
            resolved_top: fs::canonicalize(&top).map_err(Error::io(action::RESOLVE, &top))?,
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
        let spelled = files.iter().map(|file| crate::math_api::joined(file));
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
    /// Fixed (format): the letters of state, then a space, before the path of an entry, as
    /// `git status --porcelain=v1` writes them.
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
        document::object([
            (
                "model",
                document::optional_string(platform.model.as_deref()),
            ),
            ("chip", document::optional_string(platform.chip.as_deref())),
            ("architecture", document::string(env::consts::ARCH)),
            (
                "logical_cpus",
                self.logical_cpus.map_or(Value::Null, document::count),
            ),
            (
                "memory_bytes",
                platform.memory_bytes.map_or(Value::Null, Value::from),
            ),
            ("system", document::string(env::consts::OS)),
            (
                "system_version",
                document::optional_string(platform.system_version.as_deref()),
            ),
            (
                "power_source",
                document::optional_string(platform.power_source.as_deref()),
            ),
            (
                "low_power_mode",
                platform.low_power_mode.map_or(Value::Null, Value::Bool),
            ),
            (
                "energy_mode_setting",
                document::optional_string(platform.energy_mode_setting.as_deref()),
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
    const THERMAL_STATE_QUERY: &[&str] = &["-g", "therm"];

    /// The tool that runs a developer tool of the system, and what it runs: the linker,
    /// asked for its version.
    const DEVELOPER_TOOL_RUNNER: &str = "xcrun";
    const LINKER_VERSION_QUERY: &[&str] = &["ld", "-v"];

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

    /// Fixed (standard): the names asked from the kernel of macOS, as `sysctl` names them: the
    /// model of the machine, its processor, its memory.
    const KERNEL_STATE_NAMES: [&str; 3] = ["hw.model", "machdep.cpu.brand_string", "hw.memsize"];

    /// What separates a name from its value in the answer of the kernel.
    const KERNEL_STATE_SEPARATOR: &str = ": ";

    /// What separates a field from its value in the description of the system version.
    const SYSTEM_VERSION_SEPARATOR: &str = ":";

    /// The power tool, and what it is asked: where the power comes from, then the
    /// settings in use.
    const POWER_TOOL: &str = "pmset";
    const POWER_SOURCE_QUERY: &[&str] = &["-g", "batt"];
    const POWER_SETTINGS_QUERY: &[&str] = &["-g"];

    /// The power sources the power tool names, and how a result names them.
    const POWER_SOURCES: &[(&str, &str)] = &[
        ("AC Power", super::MAINS_POWER_SOURCE),
        ("Battery Power", "battery"),
    ];

    /// The settings that select the energy mode, by the release of the system that prints
    /// them, and the value of each that means the low-power mode.
    const ENERGY_MODE_SETTINGS: &[(&str, &str)] = &[("powermode", "1"), ("lowpowermode", "1")];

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

/// The linker a build links with, as a result writes it: the one Cargo gives the compiler, or
/// the system's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linker {
    /// The first line of its version; `None` when it does not say.
    pub version: Option<String>,
    /// The program, as the compiler receives it (`-C linker=`); `None` for the system's.
    pub program: Option<String>,
    /// Where it comes from: `system`, or the place that names it.
    pub source: String,
}

/// The toolchain that builds the workspace.
#[derive(Debug)]
struct Toolchain {
    cargo: String,
    compiler: Option<String>,
    host: Option<String>,
    code_generator: Option<String>,
    /// The first line of the version of the system's linker.
    system_linker: Option<String>,
    /// The first line of the version of the system's C compiler, which builds the C and
    /// C++ of build scripts.
    c_compiler: Option<String>,
}

impl Toolchain {
    /// Asks Cargo and the compiler, from the workspace root: the toolchain a directory
    /// selects is the one that builds it.
    fn describe(root: &Path, given: &[&str]) -> Result<Self> {
        let cargo = process::capture(process::cargo().arg("--version").current_dir(root))?;
        let compiler = process::capture(process::compiler(root, given)?.arg("-vV"))?;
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
            system_linker: hidden(linker),
            c_compiler: hidden(c_compiler),
        })
    }

    /// The toolchain as a result writes it, with the linker the build links with.
    fn to_json(&self, linker: &Linker) -> Value {
        document::object([
            ("cargo", document::string(self.cargo.as_str())),
            (
                "compiler",
                document::optional_string(self.compiler.as_deref()),
            ),
            ("host", document::optional_string(self.host.as_deref())),
            (
                "llvm",
                document::optional_string(self.code_generator.as_deref()),
            ),
            (
                "linker",
                document::optional_string(linker.version.as_deref()),
            ),
            (
                "linker_program",
                document::optional_string(linker.program.as_deref()),
            ),
            ("linker_source", document::string(linker.source.as_str())),
            (
                "c_compiler",
                document::optional_string(self.c_compiler.as_deref()),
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

/// `text` with its personal paths hidden as a result hides them: the system's temporary folder,
/// the home and the user's name (`bench_runner::hide_personal`), then the home as the system
/// gives it too, where no variable names it (Windows).
pub fn hidden_personal(text: &str) -> String {
    without_home(
        &bench_runner::hide_personal(text),
        env::home_dir().as_deref(),
    )
}

/// What stands for the name of the user where the text of the home does not name the home:
/// in a path that goes through one of the same name elsewhere.
const USER_LABEL: &str = "<user>";

/// The characters of a name, beside letters and digits, in a path.
const NAME_MARKS: &str = "_-.";

/// `text` with every mention of the home directory `home` written as [`HOME_LABEL`]: the
/// home itself, ended by the end of a path (the home of `ann` is not mentioned in the home of
/// `anne`), as the system reads a path: a separator repeated, and under Windows either separator
/// and either case. In the middle of a longer path (a copy of the home, `/mnt/backup/…`), only the
/// name of the user is written as a label. The home is first written plainly: no final separator,
/// no separator doubled after the first character. A home that is the
/// root of the file system, empty, or none, leaves the text as it is.
pub fn without_home(text: &str, home: Option<&Path>) -> String {
    without_home_on(text, home, cfg!(windows))
}

/// [`without_home`], the paths read as Windows reads them when `windows` says so.
fn without_home_on(text: &str, home: Option<&Path>, windows: bool) -> String {
    let separator = |character: char| is_separator(character, windows);
    let Some(home) = home.and_then(Path::to_str).map(plain_path) else {
        return text.to_owned();
    };
    if Path::new(&home).parent().is_none() {
        return text.to_owned();
    }
    let of_a_name = |c: char| c.is_alphanumeric() || NAME_MARKS.contains(c);
    let mut written = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(character) = text[at..].chars().next() {
        let found = home_length(&text[at..], &home, windows)
            .filter(|length| !text[at + length..].starts_with(of_a_name));
        let Some(length) = found else {
            written.push(character);
            at += character.len_utf8();
            continue;
        };
        // What stands before, in the same word: a folder makes the home the middle of a path, an
        // option or a scheme (`-L`, `file://`) does not.
        let before = text[..at]
            .rsplit(|c: char| !(of_a_name(c) || separator(c)))
            .next()
            .unwrap_or_default()
            .trim_end_matches(separator);
        let mention = &text[at..at + length];
        if before.contains(separator) || before.ends_with('.') {
            let name_at = mention.rfind(separator).map_or(0, |last| last + 1);
            written.push_str(&mention[..name_at]);
            written.push_str(USER_LABEL);
        } else {
            written.push_str(HOME_LABEL);
        }
        at += length;
    }
    written
}

/// Whether `character` separates the folders of a path, as Windows reads it when `windows` says
/// so.
fn is_separator(character: char, windows: bool) -> bool {
    character == '/' || (windows && character == '\\')
}

/// The length of the text of the home `home` at the start of `text`, when it stands there: a
/// separator inside it repeated or not, and under Windows either separator and either case.
fn home_length(text: &str, home: &str, windows: bool) -> Option<usize> {
    let mut read = text.char_indices().peekable();
    for (position, wanted) in home.char_indices() {
        let (_, character) = read.next()?;
        if is_separator(wanted, windows) {
            if !is_separator(character, windows) {
                return None;
            }
            while position > 0
                && read
                    .next_if(|&(_, next)| is_separator(next, windows))
                    .is_some()
            {}
        } else if !(character == wanted
            || (windows && character.to_lowercase().eq(wanted.to_lowercase())))
        {
            return None;
        }
    }
    Some(read.peek().map_or(text.len(), |&(end, _)| end))
}

/// Whether the variable `name` is written in a result when it is set: a variable that changes
/// what a build does or how long it takes, or situates it, as the lists shared with the
/// benches name them (`bench_runner::BUILD_VARIABLE_GROUPS` and its families of prefixes).
/// `CI` is among them because Cargo turns incremental compilation off by default when it is
/// set: a build timed with it is not the build a developer types.
fn is_recorded(name: &str) -> bool {
    bench_runner::is_build_variable(name)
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
        document::object([
            ("path", document::string(self.label.as_str())),
            ("in_commit", Value::Bool(self.in_commit)),
            ("fingerprint", document::string(self.fingerprint.as_str())),
        ])
    }
}

/// The fingerprint of a content, named after its algorithm.
pub fn fingerprint(content: &[u8]) -> String {
    let hash = t3dd_base::Fnv::start().bytes(content).value();
    fingerprint_text(hash)
}

/// The text of a fingerprint `hash`, named after its algorithm.
fn fingerprint_text(hash: u64) -> String {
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
    let found: Vec<(String, PathBuf)> = cargo_configuration_files(root, cargo_home)
        .into_iter()
        .map(|file| {
            let label = match file.place {
                CargoConfigurationPlace::CargoHome => format!("{CARGO_HOME_LABEL}/{}", file.name),
                CargoConfigurationPlace::Above(depth) => format!(
                    "{}{CARGO_CONFIGURATION_DIRECTORY}/{}",
                    "../".repeat(depth),
                    file.name
                ),
            };
            (label, file.path)
        })
        .collect();

    // Where each file lies in the working tree, if it does: each file is resolved, and
    // compared with the resolved top of the tree. Then one question to git for all of them.
    let inside: Vec<Option<PathBuf>> = found
        .iter()
        .map(|(_, file)| {
            let resolved = fs::canonicalize(file).map_err(Error::io(action::RESOLVE, file))?;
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
            let content = fs::read(&file).map_err(Error::io(action::READ, &file))?;
            let in_commit = relative.is_some_and(|relative| committed.contains(&relative));
            Ok(ConfigurationFile {
                label,
                in_commit,
                fingerprint: fingerprint(&content),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{self, TemporaryDirectory};

    #[test]
    fn records_only_the_variables_that_weigh_on_a_build() {
        // The variables the tool has recorded since its first measures, every one still.
        for recorded in [
            "AR",
            "CARGO_ENCODED_RUSTFLAGS",
            "CARGO_HOME",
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
            "CARGO_PROFILE_DEV_OPT_LEVEL",
            "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER",
            "CARGO_BUILD_RUSTC",
            "CARGO_BUILD_INCREMENTAL",
            "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
            "CARGO_BUILD_DEP_INFO_BASEDIR",
            "CARGO_UNSTABLE_BUILD_STD",
        ] {
            assert!(is_recorded(recorded), "{recorded}");
        }
        assert!(!is_recorded("CARGO_PKG_NAME"));
        assert!(!is_recorded("HOME"));
    }

    #[test]
    fn writes_no_home_directory() {
        let users = crate::test_support::users_folder();
        let ann = format!("{users}/ann");
        let home = Some(Path::new(&ann));
        assert_eq!(
            without_home(&format!("-L {ann}/lib:{users}/anne/lib {ann}"), home),
            format!("-L <home>/lib:{users}/anne/lib <home>")
        );
        assert_eq!(without_home("/opt/x", home), "/opt/x");
        // A home written with a final separator, or a doubled one, is the same home.
        for written in [
            format!("{ann}/"),
            format!("{users}//ann"),
            format!("{ann}//"),
        ] {
            assert_eq!(
                without_home(&format!("{ann}/lib"), Some(Path::new(&written))),
                "<home>/lib",
                "{written}"
            );
        }
        // In the middle of a longer path, no path starts at the label, and no name shows.
        assert_eq!(
            without_home(&format!("/mnt/backup{ann}/x ..{ann} file://{ann}"), home),
            format!("/mnt/backup{users}/<user>/x ..{users}/<user> file://<home>")
        );
        assert_eq!(
            without_home(&format!("{ann}{ann} {users}//ann/x"), home),
            format!("<home>{users}/<user> <home>/x")
        );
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

    /// Under Windows, either separator and either case name the same home.
    #[test]
    fn writes_no_home_directory_of_windows() {
        let home = format!("C:\\{}\\Ann", "Users");
        let hidden = |text: &str| without_home_on(text, Some(Path::new(&home)), true);
        for written in [
            home.clone(),
            home.replace('\\', "/"),
            home.to_lowercase(),
            home.replace('\\', "\\\\"),
        ] {
            assert_eq!(
                hidden(&format!("--out {written}/r.json")),
                "--out <home>/r.json",
                "{written}"
            );
            assert_eq!(hidden(&format!("{written}a")), format!("{written}a"));
        }
        // Elsewhere, another case is another home.
        let other = home.to_lowercase();
        assert_eq!(
            without_home_on(&other, Some(Path::new(&home)), false),
            other
        );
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
        let directory = TemporaryDirectory::create("tree-change");
        directory.write("changed.rs", "one");
        directory.write("untracked/inside.rs", "");
        let change = |path: &str| TreeChange::of(directory.path(), path.to_owned());
        assert_eq!(change("changed.rs").fingerprint, Some(fingerprint(b"one")));
        // Another content of the same file is told apart.
        directory.write("changed.rs", "two");
        assert_eq!(change("changed.rs").fingerprint, Some(fingerprint(b"two")));
        // A deleted file and a directory have no fingerprint.
        assert_eq!(change("deleted.rs").fingerprint, None);
        assert_eq!(change("untracked/").fingerprint, None);
        Ok(())
    }

    #[test]
    fn warns_of_a_machine_that_does_not_run_at_full_power() -> Result<()> {
        let mut provenance = Provenance::collect(Path::new(env!("CARGO_MANIFEST_DIR")), &[])?;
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
        // The published test vectors of FNV-1a on 64 bits.
        assert_eq!(fingerprint(b""), fingerprint_text(0xcbf2_9ce4_8422_2325));
        assert_eq!(fingerprint(b"a"), fingerprint_text(0xaf63_dc4c_8601_ec8c));
        assert_eq!(
            fingerprint(b"foobar"),
            fingerprint_text(0x8594_4171_f739_67e8)
        );
        // The form of a fingerprint, pinned on a published vector: the algorithm, a colon, sixteen
        // hexadecimal digits.
        assert_eq!(fingerprint(b"a"), "fnv1a-64:af63dc4c8601ec8c");
        // The same fingerprint as the benches write, whose FNV-1a is their own.
        let content = b"[build]\njobs = 4\n";
        assert_eq!(
            fingerprint(content),
            fingerprint_text(bench_runner::fnv1a(bench_runner::FNV_OFFSET_BASIS, content))
        );
        assert_ne!(fingerprint(b"jobs = 1"), fingerprint(b"jobs = 2"));
    }

    #[test]
    fn describes_this_run() -> Result<()> {
        let provenance = Provenance::collect(Path::new(env!("CARGO_MANIFEST_DIR")), &[])?;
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
        let linker = Linker {
            version: None,
            program: None,
            source: "system".to_owned(),
        };
        let json = document::object(provenance.to_json(&linker));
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
        let directory = TemporaryDirectory::create("configuration");
        directory.write(".cargo/config.toml", "a");
        test_support::commit(&directory)?;
        directory.write("nested/root/.cargo/config.toml", "");
        directory.write("elsewhere/home/config", "");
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
        directory.write(".cargo/config.toml", "b");
        let files = configuration_files(&root, None, &repository)?;
        assert_eq!(
            files.get(1),
            Some(&file("../../.cargo/config.toml", true, b"b"))
        );
        Ok(())
    }
}
