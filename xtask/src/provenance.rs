//! What makes a measure replayable: when and on which commit it ran, on which machine,
//! with which toolchain, and what outside the commit weighs on a build.
//!
//! A figure without its machine, its command and its commit is not a measure. The
//! command is recorded by the measure itself; everything else is gathered here.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};
use crate::json::Value;
use crate::process;

/// Environment variables that change what a build does or how long it takes. Those that
/// are set are written in the result, so that a run can be replayed in the same
/// conditions. The list holds what Cargo and the compiler read, what selects the system
/// linker and its libraries, and what selects the C compiler of a build script. A measure
/// that comes to rely on another variable adds it here.
const RECORDED_VARIABLES: [&str; 20] = [
    "AR",
    "CARGO_BUILD_BUILD_DIR",
    "CARGO_BUILD_JOBS",
    "CARGO_BUILD_RUSTC_WRAPPER",
    "CARGO_BUILD_RUSTFLAGS",
    "CARGO_BUILD_TARGET",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_INCREMENTAL",
    "CC",
    "CFLAGS",
    "CXX",
    "CXXFLAGS",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "RUSTC",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_WRAPPER",
    "RUSTFLAGS",
    "RUSTUP_TOOLCHAIN",
    "SDKROOT",
];

/// Prefixes of the families of variables recorded like the ones above: the overrides of
/// a profile, the settings of one target (its linker, its compiler flags), and the
/// features of Cargo that are not stable yet.
const RECORDED_VARIABLE_PREFIXES: [&str; 3] =
    ["CARGO_PROFILE_", "CARGO_TARGET_", "CARGO_UNSTABLE_"];

/// Variable that names the compiler Cargo runs, when it is not the one on the path.
const COMPILER_VARIABLE: &str = "RUSTC";

/// Name under which the compiler is looked up otherwise.
const COMPILER_PROGRAM: &str = "rustc";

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

/// Where and when a measure ran.
#[derive(Debug)]
pub struct Provenance {
    date: String,
    commit: String,
    tree_dirty: bool,
    machine: Machine,
    toolchain: Toolchain,
    environment: Vec<(String, String)>,
    configuration_files: Vec<String>,
}

impl Provenance {
    /// Gathers the provenance of a measure of the workspace rooted at `root`.
    pub fn collect(root: &Path) -> Result<Self> {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::ClockBeforeEpoch)?;
        let commit = process::capture(git(root).args(["rev-parse", "HEAD"]))?;
        Ok(Self {
            date: utc_date(elapsed.as_secs()),
            commit: commit.trim().to_owned(),
            tree_dirty: !tree_changes(root)?.is_empty(),
            machine: Machine::describe(),
            toolchain: Toolchain::describe(root)?,
            environment: recorded_environment(),
            configuration_files: configuration_files(root, cargo_home().as_deref()),
        })
    }

    /// The members the provenance adds to the result of a measure, in order.
    pub fn to_json(&self) -> Vec<(String, Value)> {
        let environment = self
            .environment
            .iter()
            .map(|(name, value)| (name.clone(), Value::string(value.as_str())))
            .collect();
        vec![
            ("date".to_owned(), Value::string(self.date.as_str())),
            ("commit".to_owned(), Value::string(self.commit.as_str())),
            ("tree_dirty".to_owned(), Value::Bool(self.tree_dirty)),
            ("machine".to_owned(), self.machine.to_json()),
            ("toolchain".to_owned(), self.toolchain.to_json()),
            ("environment".to_owned(), Value::Object(environment)),
            (
                "cargo_configuration_files".to_owned(),
                Value::strings(self.configuration_files.iter().map(String::as_str)),
            ),
        ]
    }
}

/// A git command that acts on the repository of `root`.
pub fn git(root: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(root);
    command
}

/// What differs between the working tree and its commit, one line a file, in the stable
/// format of git; empty when nothing does. A file git does not track yet counts, whatever
/// the configuration of git says about showing such files.
pub fn tree_changes(root: &Path) -> Result<String> {
    process::capture(git(root).args(["status", "--porcelain", "--untracked-files=normal"]))
}

/// The machine a measure ran on. A fact the system does not give is left unknown rather
/// than guessed.
#[derive(Debug)]
struct Machine {
    model: Option<String>,
    chip: Option<String>,
    memory_bytes: Option<u64>,
    system_version: Option<String>,
    logical_cpus: Option<usize>,
}

impl Machine {
    fn describe() -> Self {
        let facts = platform::facts();
        Self {
            model: facts.model,
            chip: facts.chip,
            memory_bytes: facts.memory_bytes,
            system_version: facts.system_version,
            logical_cpus: thread::available_parallelism().ok().map(usize::from),
        }
    }

    fn to_json(&self) -> Value {
        Value::object([
            ("model", Value::optional_string(self.model.as_deref())),
            ("chip", Value::optional_string(self.chip.as_deref())),
            ("architecture", Value::string(env::consts::ARCH)),
            (
                "logical_cpus",
                self.logical_cpus.map_or(Value::Null, Value::count),
            ),
            (
                "memory_bytes",
                self.memory_bytes
                    .map_or(Value::Null, |bytes| Value::Number(bytes.to_string())),
            ),
            ("system", Value::string(env::consts::OS)),
            (
                "system_version",
                Value::optional_string(self.system_version.as_deref()),
            ),
        ])
    }
}

/// What only the system can tell about the machine.
#[derive(Debug, Default)]
struct PlatformFacts {
    model: Option<String>,
    chip: Option<String>,
    memory_bytes: Option<u64>,
    system_version: Option<String>,
}

#[cfg(target_os = "macos")]
mod platform {
    //! The reference machine runs macOS: the facts come from the system's own tools.

    use std::process::Command;

    use super::PlatformFacts;
    use crate::process;

    pub(super) fn facts() -> PlatformFacts {
        let version = system_version("-productVersion");
        let build = system_version("-buildVersion");
        PlatformFacts {
            model: kernel_state("hw.model"),
            chip: kernel_state("machdep.cpu.brand_string"),
            memory_bytes: kernel_state("hw.memsize").and_then(|bytes| bytes.parse().ok()),
            system_version: match (version, build) {
                (Some(version), Some(build)) => Some(format!("{version} ({build})")),
                (version, _) => version,
            },
        }
    }

    fn kernel_state(name: &str) -> Option<String> {
        process::first_line(Command::new("sysctl").args(["-n", name]))
    }

    fn system_version(field: &str) -> Option<String> {
        process::first_line(Command::new("sw_vers").arg(field))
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
}

/// The toolchain that builds the workspace.
#[derive(Debug)]
struct Toolchain {
    cargo: String,
    compiler: String,
    host: Option<String>,
    code_generator: Option<String>,
}

impl Toolchain {
    /// Asks Cargo and the compiler, from the workspace root: the toolchain a directory
    /// selects is the one that builds it.
    fn describe(root: &Path) -> Result<Self> {
        let cargo = process::capture(process::cargo().arg("--version").current_dir(root))?;
        let compiler_program =
            env::var_os(COMPILER_VARIABLE).unwrap_or_else(|| COMPILER_PROGRAM.into());
        let compiler =
            process::capture(Command::new(compiler_program).arg("-vV").current_dir(root))?;
        let field = |name: &str| {
            compiler
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .map(|v| v.trim().to_owned())
        };
        Ok(Self {
            cargo: cargo.trim().to_owned(),
            compiler: compiler
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned(),
            host: field("host:"),
            code_generator: field("LLVM version:"),
        })
    }

    fn to_json(&self) -> Value {
        Value::object([
            ("cargo", Value::string(self.cargo.as_str())),
            ("compiler", Value::string(self.compiler.as_str())),
            ("host", Value::optional_string(self.host.as_deref())),
            (
                "llvm",
                Value::optional_string(self.code_generator.as_deref()),
            ),
        ])
    }
}

/// The recorded variables that are set, sorted by name.
fn recorded_environment() -> Vec<(String, String)> {
    let mut environment: Vec<(String, String)> = env::vars_os()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .filter(|(name, _)| is_recorded(name))
        .collect();
    environment.sort();
    environment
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
        .or_else(|| env::home_dir().map(|home| home.join(CONFIGURATION_DIRECTORY)))
}

/// The configuration files Cargo merges for a build started at `root`: those of `root`
/// and of every directory above it, then the one of the home of Cargo.
///
/// They are written relative to `root`: a configuration file above the root is outside
/// the commit, and a build in a working tree nested in another checkout merges both.
fn configuration_files(root: &Path, cargo_home: Option<&Path>) -> Vec<String> {
    let mut files = Vec::new();
    let mut home_is_above = false;
    for (depth, directory) in root.ancestors().enumerate() {
        let directory = directory.join(CONFIGURATION_DIRECTORY);
        let is_home = cargo_home == Some(directory.as_path());
        home_is_above |= is_home;
        for name in CONFIGURATION_FILES {
            if directory.join(name).is_file() {
                files.push(if is_home {
                    format!("{CARGO_HOME_LABEL}/{name}")
                } else {
                    format!("{}{CONFIGURATION_DIRECTORY}/{name}", "../".repeat(depth))
                });
            }
        }
    }
    if let Some(home) = cargo_home.filter(|_| !home_is_above) {
        for name in CONFIGURATION_FILES {
            if home.join(name).is_file() {
                files.push(format!("{CARGO_HOME_LABEL}/{name}"));
            }
        }
    }
    files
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
        assert!(is_recorded("RUSTFLAGS"));
        assert!(is_recorded("CARGO_PROFILE_DEV_OPT_LEVEL"));
        assert!(is_recorded("CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER"));
        assert!(!is_recorded("CARGO_PKG_NAME"));
        assert!(!is_recorded("HOME"));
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
        assert!(provenance.toolchain.compiler.starts_with("rustc "));
        assert!(provenance.toolchain.cargo.starts_with("cargo "));
        assert!(provenance.toolchain.host.is_some());
        let json = Value::Object(provenance.to_json());
        for member in [
            "date",
            "commit",
            "tree_dirty",
            "machine",
            "toolchain",
            "environment",
        ] {
            assert!(json.get(member).is_some(), "no `{member}`");
        }
        Ok(())
    }

    #[test]
    fn lists_the_configuration_of_the_root_and_of_what_is_above() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("configuration")?;
        directory.write(".cargo/config.toml", "")?;
        directory.write("nested/root/.cargo/config.toml", "")?;
        directory.write("elsewhere/home/config", "")?;
        let root = directory.path().join("nested/root");
        let above = [".cargo/config.toml", "../../.cargo/config.toml"].map(str::to_owned);

        // A home of Cargo that is not above the root comes last.
        let files = configuration_files(&root, Some(&directory.path().join("elsewhere/home")));
        assert_eq!(files.get(..above.len()), Some(&above[..]));
        assert_eq!(
            files.last().map(String::as_str),
            Some("<cargo home>/config")
        );

        // A home of Cargo above the root is listed once, at its place and under its name.
        let files = configuration_files(&root, Some(&directory.path().join(".cargo")));
        let expected = [".cargo/config.toml", "<cargo home>/config.toml"].map(str::to_owned);
        assert_eq!(files.get(..expected.len()), Some(&expected[..]));
        assert!(!files.iter().any(|file| file == "../../.cargo/config.toml"));

        // No home of Cargo: only what is above the root.
        let files = configuration_files(&root, None);
        assert_eq!(files.get(..above.len()), Some(&above[..]));
        Ok(())
    }
}
