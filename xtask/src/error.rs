//! The error type shared by every command of the tool.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::build_time::{
    ALLOW_DEPENDENTS_ARGUMENT, BUILD_DIR_ARGUMENT, IGNORE_FILE, IGNORE_TEXT,
    MODIFIED_CRATE_ARGUMENT, TRIAL_TIMEOUT_ARGUMENT,
};

/// Result of an operation of the tool.
pub type Result<T> = std::result::Result<T, Error>;

/// Exit status of a command that ran and failed, or that found a violation. The statuses are
/// the one set of the tooling, shared with the benches (`bench_runner`).
pub const EXIT_FAILURE: u8 = bench_runner::EXIT_FAILED;

/// Exit status of a command line the tool does not understand.
pub const EXIT_USAGE: u8 = bench_runner::EXIT_USAGE;

/// Exit status of a command that refuses to run: the machine is held, a compiler runs, the
/// tree has changes, a result exists, a folder of results is one git sees, the load cannot be
/// read. The message ends with the reason (`bench_runner::Reason`).
pub const EXIT_REFUSED: u8 = bench_runner::EXIT_REFUSED;

/// Everything that can make a command of the tool fail.
#[derive(Debug)]
pub enum Error {
    /// The command line is not understood. The message says what to correct.
    Usage(String),
    /// A file-system operation failed.
    Io {
        /// What was being done, as a verb phrase: "read", "create directory".
        action: &'static str,
        /// The file or directory concerned.
        path: PathBuf,
        /// The error reported by the system.
        source: io::Error,
    },
    /// An external program could not be started.
    Spawn {
        /// The program, as it was looked up.
        program: String,
        /// The error reported by the system.
        source: io::Error,
    },
    /// An external program ran and reported a failure.
    CommandFailed {
        /// The command line, quoted for a shell.
        command: String,
        /// Its exit status, absent when a signal ended it.
        code: Option<i32>,
        /// What explains the failure.
        output: FailureOutput,
    },
    /// An external program printed text that is not UTF-8.
    NotUtf8 {
        /// Where the text came from.
        origin: String,
    },
    /// A JSON document could not be read.
    Json {
        /// Where the document came from.
        origin: String,
        /// Where and why reading stopped.
        source: serde_json::Error,
    },
    /// A JSON document was read, but a field is missing or has another type.
    UnexpectedShape {
        /// Where the document came from.
        origin: String,
        /// The field that was expected, and its type.
        expected: String,
    },
    /// A file that declares the layers has a line that cannot be read.
    Declaration {
        /// The declaration file.
        path: PathBuf,
        /// The line, counted from one.
        line: usize,
        /// What is wrong with it.
        reason: String,
    },
    /// The named crate is not a member of the workspace.
    UnknownCrate {
        /// The name that was asked for.
        name: String,
    },
    /// The crate to modify has dependents, and the measure was asked for a leaf crate.
    NotALeaf {
        /// The crate to modify.
        name: String,
        /// The workspace members that depend on it.
        dependents: Vec<String>,
    },
    /// The crate to modify is not built by a plain `cargo build`, and no argument for the
    /// measured build was given that would build it.
    NotADefaultMember {
        /// The crate to modify.
        name: String,
    },
    /// The crate to modify has no library or binary target to hold the modification.
    NoModifiableTarget {
        /// The crate to modify.
        name: String,
    },
    /// A directory stands where a measure wants its own, and no measure created it.
    ForeignDirectory {
        /// The directory the measure refuses to take over.
        path: PathBuf,
    },
    /// Another run holds the build directory.
    BuildDirectoryInUse {
        /// The lock file that run holds.
        lock: PathBuf,
    },
    /// The build directory lies where git tracks or lists files: a measure would delete
    /// or leave out sources.
    BuildDirectoryHoldsSources {
        /// The build directory, as the measure shows it.
        directory: PathBuf,
        /// One of the files git lists under it.
        file: String,
    },
    /// The build directory lies in a git work tree that does not ignore what a measure
    /// writes there.
    BuildDirectoryNotIgnored {
        /// The build directory, as the measure shows it.
        directory: PathBuf,
        /// A file a measure writes there, which git would list.
        file: String,
    },
    /// The working tree holds something a snapshot cannot carry.
    UnsupportedEntry {
        /// The entry, relative to the workspace root.
        path: PathBuf,
    },
    /// A file of a workspace member lies outside the workspace root.
    OutsideWorkspace {
        /// The file.
        path: PathBuf,
    },
    /// A measured build did not do the work its measure is about.
    UnexpectedWork {
        /// The build concerned: "priming build", "trial 2".
        build: String,
        /// What was expected, and what happened instead.
        detail: String,
    },
    /// The system clock is set before 1970: no date can be written in the result.
    ClockBeforeEpoch,
    /// No design holds the section the citations of the dependencies are read from: the
    /// heading looked for no longer matches the designs.
    NoCitationSource {
        /// The directory of the designs.
        directory: PathBuf,
        /// The heading looked for.
        heading: String,
    },
    /// A target a compilation is asked for is not installed for the compiler of the
    /// workspace. The tooling does not install it: the continuous integration does; on another
    /// machine, only a target whose installation is agreed is installed, by `rustup target add`.
    TargetMissing {
        /// The target.
        target: String,
    },
    /// A target that takes the C compiler and the archiver of its kit, without both named by
    /// their variables: a build script that compiles C would fail for want of them.
    KitCompilerMissing {
        /// The target.
        target: String,
        /// The variable that names its C compiler.
        compiler: String,
        /// The variable that names its archiver.
        archiver: String,
    },
    /// No bash to run `tools/check.sh` on the `PATH`, but, when `launcher_seen`, the launcher
    /// of the Linux subsystem of Windows, which is never taken for one.
    ShellMissing {
        /// The file name looked for.
        file_name: String,
        /// Whether the launcher was on the `PATH`.
        launcher_seen: bool,
    },
    /// The bash chosen to run `tools/check.sh`, named or found on the `PATH`, did not start: a
    /// path that leads nowhere, a file the system does not run.
    ShellNotStarted {
        /// The program, as it was given to the system.
        program: String,
        /// The error reported by the system.
        source: io::Error,
    },
    /// The command refuses to run; the message ends with the reason.
    Refused {
        /// What refuses, and why.
        message: String,
    },
    /// The machine side of a series failed, or set its result aside.
    Failed {
        /// What failed.
        message: String,
    },
    /// A timed build ran past the longest time a trial may take, and was stopped: it gives
    /// no figure.
    TrialTimedOut {
        /// The build concerned: "trial 2".
        build: String,
        /// The longest time, in seconds.
        seconds: u64,
    },
    /// A check of the projects of `bench/` found projects that fail.
    BenchProjectsFailed {
        /// The projects that failed, each with what failed.
        failed: Vec<String>,
    },
}

impl From<bench_runner::Stop> for Error {
    fn from(stop: bench_runner::Stop) -> Self {
        let message = stop.message().to_owned();
        match stop {
            bench_runner::Stop::Usage(_) => Self::Usage(message),
            bench_runner::Stop::Refused(_) | bench_runner::Stop::Load(_) => {
                Self::Refused { message }
            }
            bench_runner::Stop::Failed(_) => Self::Failed { message },
        }
    }
}

/// What a command that failed left to explain its failure.
#[derive(Debug)]
pub enum FailureOutput {
    /// Its error stream, captured whole.
    Captured(String),
    /// The log its error stream went to, with the last lines of it.
    Log {
        /// The log file.
        path: PathBuf,
        /// Its last lines.
        last_lines: String,
    },
}

/// Writes what follows the status in the message of a failed command: nothing when the
/// command left nothing to read.
impl fmt::Display for FailureOutput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Captured(stderr) => {
                let stderr = stderr.trim();
                if stderr.is_empty() {
                    Ok(())
                } else {
                    write!(formatter, ":\n{stderr}")
                }
            }
            Self::Log { path, last_lines } => {
                write!(formatter, ". Its log is `{}`", path.display())?;
                if last_lines.trim().is_empty() {
                    Ok(())
                } else {
                    write!(formatter, "; it ends with:\n{}", last_lines.trim_end())
                }
            }
        }
    }
}

/// How a command answers an error (docs/design/commandes.md §3.12.1, docs/design/workspace.md
/// §15.12): what its arguments ask and cannot be, a refusal with its reason, or a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The arguments are refused (`command.invalid_arguments`, status 2).
    Invalid,
    /// The command refuses to run (`command.unavailable`, status 3), for the reason named.
    Refused {
        /// The reason, as `details.reason` names it.
        reason: &'static str,
    },
    /// The command ran and failed (status 1).
    Failed,
}

/// The reason of a refusal whose message names none of the reasons of the benches.
const REFUSED_WITHOUT_REASON: &str = "refused";

/// The reason of a target not installed for the compiler of the workspace.
pub const TARGET_MISSING: &str = "target_missing";

/// The reason of a phone target whose C compiler or archiver is not named.
pub const C_COMPILER_MISSING: &str = "c_compiler_missing";

/// The reason of a run of the checks with no bash to run them.
pub const SHELL_MISSING: &str = "shell_missing";

impl Error {
    /// How a command answers this error: invalid for what the arguments ask and cannot be
    /// ([`Error::refuses_the_options`]), for a measure alone as for a series; refused, with
    /// its reason, for a refusal (a lock held among them, a target missing); failed otherwise.
    pub fn answer(&self) -> Answer {
        if self.refuses_the_options() {
            return Answer::Invalid;
        }
        match self {
            Self::Refused { message } => Answer::Refused {
                reason: bench_runner::Reason::ALL
                    .iter()
                    .map(|reason| reason.name())
                    .find(|name| message.ends_with(&format!("({name})")))
                    .unwrap_or(REFUSED_WITHOUT_REASON),
            },
            Self::BuildDirectoryInUse { .. } => Answer::Refused {
                reason: bench_runner::Reason::BuildDirectoryInUse.name(),
            },
            Self::TargetMissing { .. } => Answer::Refused {
                reason: TARGET_MISSING,
            },
            Self::KitCompilerMissing { .. } => Answer::Refused {
                reason: C_COMPILER_MISSING,
            },
            Self::ShellMissing { .. } | Self::ShellNotStarted { .. } => Answer::Refused {
                reason: SHELL_MISSING,
            },
            _ => Answer::Failed,
        }
    }

    /// The exit status of [`Error::answer`]: the one set of statuses of the tooling, as the
    /// terminal of the commands gives it.
    #[cfg(test)]
    pub fn exit_status(&self) -> u8 {
        match self.answer() {
            Answer::Invalid => EXIT_USAGE,
            Answer::Refused { .. } => EXIT_REFUSED,
            Answer::Failed => EXIT_FAILURE,
        }
    }

    /// Whether this error refuses what the options of a measure ask, before anything runs: a
    /// crate to modify that cannot be, a build directory that cannot be the measure's, an
    /// option not understood. It exits with status 2, as an option not understood.
    pub fn refuses_the_options(&self) -> bool {
        matches!(
            self,
            Self::Usage(_)
                | Self::UnknownCrate { .. }
                | Self::NotALeaf { .. }
                | Self::NotADefaultMember { .. }
                | Self::NoModifiableTarget { .. }
                | Self::ForeignDirectory { .. }
                | Self::BuildDirectoryHoldsSources { .. }
                | Self::BuildDirectoryNotIgnored { .. }
        )
    }

    /// Wraps a file-system error with what was being done, and on which path.
    ///
    /// The path is copied only when an error occurs: the operations that succeed, such as
    /// each file of a snapshot, pay nothing for it.
    pub fn io(action: &'static str, path: impl AsRef<Path>) -> impl FnOnce(io::Error) -> Self {
        move |source| Self::Io {
            action,
            path: path.as_ref().to_path_buf(),
            source,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => write!(formatter, "{message}"),
            Self::Io {
                action,
                path,
                source,
            } => {
                write!(formatter, "cannot {action} `{}`: {source}", path.display())
            }
            Self::Spawn { program, source } => {
                write!(formatter, "cannot start `{program}`: {source}")
            }
            Self::CommandFailed {
                command,
                code,
                output,
            } => {
                match code {
                    Some(code) => write!(formatter, "`{command}` failed with status {code}")?,
                    None => write!(formatter, "`{command}` was ended by a signal")?,
                }
                write!(formatter, "{output}")
            }
            Self::NotUtf8 { origin } => write!(formatter, "{origin} is not UTF-8 text"),
            Self::Json { origin, source } => write!(formatter, "cannot read {origin}: {source}"),
            Self::UnexpectedShape { origin, expected } => {
                write!(
                    formatter,
                    "{origin} does not have the expected shape: no {expected}"
                )
            }
            Self::Declaration { path, line, reason } => {
                write!(formatter, "{}:{line}: {reason}", path.display())
            }
            Self::UnknownCrate { name } => {
                write!(formatter, "`{name}` is not a member of the workspace")
            }
            Self::NotALeaf { name, dependents } => write!(
                formatter,
                "`{name}` is not a leaf crate: {} depend(s) on it. Name a leaf crate with \
                 the argument {MODIFIED_CRATE_ARGUMENT}, or set {ALLOW_DEPENDENTS_ARGUMENT} to measure the \
                 rebuild of its dependents too",
                dependents.join(", ")
            ),
            Self::NotADefaultMember { name } => write!(
                formatter,
                "`{name}` is not built by a plain `cargo build`: it is not a default member of \
                 the workspace. Name a crate the measured build covers with \
                 the argument {MODIFIED_CRATE_ARGUMENT}"
            ),
            Self::NoModifiableTarget { name } => write!(
                formatter,
                "`{name}` has no library or binary target to modify: name another crate with \
                 the argument {MODIFIED_CRATE_ARGUMENT}"
            ),
            Self::ForeignDirectory { path } => write!(
                formatter,
                "refusing to take over `{}`: it holds files and no measure created it. Remove \
                 it, or give another {BUILD_DIR_ARGUMENT}",
                path.display()
            ),
            Self::BuildDirectoryInUse { lock } => write!(
                formatter,
                "another measure is running in the same build directory: it holds `{}`. Wait \
                 for it to end, or give another {BUILD_DIR_ARGUMENT} ({})",
                lock.display(),
                bench_runner::Reason::BuildDirectoryInUse.name()
            ),
            Self::BuildDirectoryNotIgnored { directory, file } => write!(
                formatter,
                "git does not ignore `{file}` in the build directory `{}`, where a measure \
                 writes it: add there a `{IGNORE_FILE}` that holds `{}`, or empty the \
                 directory and let the measure create its own, or choose another \
                 {BUILD_DIR_ARGUMENT}",
                directory.display(),
                IGNORE_TEXT.trim_end()
            ),
            Self::BuildDirectoryHoldsSources { directory, file } => write!(
                formatter,
                "refusing `{}` as the build directory: git tracks or lists files under it, \
                 such as `{file}`, and a measure deletes what it creates there. Choose another \
                 {BUILD_DIR_ARGUMENT}",
                directory.display()
            ),
            Self::UnsupportedEntry { path } => write!(
                formatter,
                "`{}` is neither a regular file nor absent: a snapshot of the working tree \
                 carries regular files only",
                path.display()
            ),
            Self::OutsideWorkspace { path } => write!(
                formatter,
                "`{}` lies outside the workspace root: a measure copies and builds what lies \
                 under the root",
                path.display()
            ),
            Self::UnexpectedWork { build, detail } => {
                write!(
                    formatter,
                    "the {build} did not do the expected work: {detail}"
                )
            }
            Self::ClockBeforeEpoch => write!(formatter, "the system clock is set before 1970"),
            Self::NoCitationSource { directory, heading } => write!(
                formatter,
                "no design of `{}` has the section `{heading}`, where the dependencies a \
                 design cites are read: if the designs were translated, the heading the check \
                 looks for changes with them",
                directory.display()
            ),
            Self::TargetMissing { target } => write!(
                formatter,
                "the target `{target}` is not installed for the compiler of the workspace \
                 ({TARGET_MISSING}): the tooling does not install it; the CI does, and on \
                 another machine, where installing it is agreed, `rustup target add {target}` does"
            ),
            Self::KitCompilerMissing {
                target,
                compiler,
                archiver,
            } => write!(
                formatter,
                "the C compiler or the archiver of the target `{target}` is not named \
                 ({C_COMPILER_MISSING}): a build script of the foundation compiles C for it, with \
                 the compiler and the archiver of the target's kit. Set {compiler} and \
                 {archiver} to the clang and the llvm-ar of the Android kit \
                 (toolchains/llvm/prebuilt/<host>/bin/, the clang named \
                 {target}<API level>-clang); the CI sets them from the kit of its runner"
            ),
            Self::ShellMissing {
                file_name,
                launcher_seen,
            } => write!(
                formatter,
                "no `{file_name}` on the PATH runs `tools/check.sh`{} ({SHELL_MISSING}): install \
                 Git Bash, or name its bash with the setting `dev.check.shell` (the argument \
                 `shell`)",
                if *launcher_seen {
                    " but the launcher of the Linux subsystem of Windows, which is never taken \
                     for one"
                } else {
                    ""
                }
            ),
            Self::ShellNotStarted { program, source } => write!(
                formatter,
                "the bash `{program}` chosen to run `tools/check.sh` does not start \
                 ({SHELL_MISSING}): {source}. Install Git Bash, or name a bash that runs with \
                 the setting `dev.check.shell` (the argument `shell`)"
            ),
            Self::Refused { message } => write!(formatter, "refused: {message}"),
            Self::Failed { message } => write!(formatter, "{message}"),
            Self::TrialTimedOut { build, seconds } => write!(
                formatter,
                "the {build} ran past {seconds} s and was stopped: a build stopped gives no \
                 figure. Give more time with the argument {TRIAL_TIMEOUT_ARGUMENT}, or 0 for none"
            ),
            Self::BenchProjectsFailed { failed } => write!(
                formatter,
                "the checks of bench/ failed for: {}",
                failed.join(", ")
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. }
            | Self::Spawn { source, .. }
            | Self::ShellNotStarted { source, .. } => Some(source),
            Self::Json { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(output: FailureOutput) -> String {
        Error::CommandFailed {
            command: "cargo build".to_owned(),
            code: Some(2),
            output,
        }
        .to_string()
    }

    #[test]
    fn says_what_a_failed_command_left_to_read() {
        assert_eq!(
            failed(FailureOutput::Captured("  error: no\n".to_owned())),
            "`cargo build` failed with status 2:\nerror: no"
        );
        assert_eq!(
            failed(FailureOutput::Captured(" \n".to_owned())),
            "`cargo build` failed with status 2"
        );
        assert_eq!(
            failed(FailureOutput::Log {
                path: PathBuf::from("logs/trial-1.log"),
                last_lines: "error: no\n".to_owned(),
            }),
            "`cargo build` failed with status 2. Its log is `logs/trial-1.log`; it ends \
             with:\nerror: no"
        );
        assert_eq!(
            failed(FailureOutput::Log {
                path: PathBuf::from("logs/trial-1.log"),
                last_lines: String::new(),
            }),
            "`cargo build` failed with status 2. Its log is `logs/trial-1.log`"
        );
    }
}
