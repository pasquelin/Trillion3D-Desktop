//! The error type shared by every command of the tool.

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::json;

/// Result of an operation of the tool.
pub type Result<T> = std::result::Result<T, Error>;

/// Exit status of a command that ran and failed, or that found a violation.
const EXIT_FAILURE: u8 = 1;

/// Exit status of a command line the tool does not understand.
const EXIT_USAGE: u8 = 2;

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
        /// What it wrote on its error stream, when that stream was captured.
        stderr: String,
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
        source: json::ParseError,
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
}

impl Error {
    /// The exit status that reports this error to the calling shell.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Usage(_) => ExitCode::from(EXIT_USAGE),
            _ => ExitCode::from(EXIT_FAILURE),
        }
    }

    /// Wraps a file-system error with what was being done, and on which path.
    pub fn io(action: &'static str, path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io {
            action,
            path,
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
                stderr,
            } => {
                match code {
                    Some(code) => write!(formatter, "`{command}` failed with status {code}")?,
                    None => write!(formatter, "`{command}` was ended by a signal")?,
                }
                let stderr = stderr.trim();
                if stderr.is_empty() {
                    Ok(())
                } else {
                    write!(formatter, ":\n{stderr}")
                }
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
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } | Self::Spawn { source, .. } => Some(source),
            Self::Json { source, .. } => Some(source),
            _ => None,
        }
    }
}
