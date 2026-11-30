//! What can go wrong on either side of the link, each case with its stable code. A message of
//! error never carries the token of the session.

use std::fmt;
use std::io;
use std::path::PathBuf;

use t3dd_base::ErrorCode;
use t3dd_command::{Envelope, InvocationId, codes as command_codes};

/// The codes of the module `link` (docs/design/commandes.md §9.1); `link.interrupted` is
/// written by `t3dd_command` with the envelope that carries it (`Envelope::link_interrupted`).
pub mod codes {
    t3dd_base::error_code!(
        /// The private folder is not the user's alone: another owner, or rights wider than
        /// 0700, or not a folder.
        pub UNSAFE_DIR = "link.unsafe_dir"
    );
    t3dd_base::error_code!(
        /// The system gives no private folder of the user, and none has a fallback.
        pub NO_PRIVATE_DIR = "link.no_private_dir"
    );
    t3dd_base::error_code!(
        /// The path of the socket does not fit the address of a socket of the Unix domain,
        /// in the folder set nor in its fallback.
        pub SOCKET_PATH_TOO_LONG = "link.socket_path_too_long"
    );
    t3dd_base::error_code!(
        /// `link.local_transport` asks a socket of the Unix domain this system cannot open.
        pub LOCAL_TRANSPORT_UNAVAILABLE = "link.local_transport_unavailable"
    );
    t3dd_base::error_code!(
        /// The call was applied, and its answer is longer than `link.max_message_bytes`: it is
        /// not written. Calling again would apply it again; its result is asked in smaller
        /// parts.
        pub ANSWER_TOO_LARGE = "link.answer_too_large"
    );

    /// Every code of this module but `link.interrupted`, which `t3dd_command` writes.
    pub static ALL: &[&t3dd_base::ErrorCode] = &[
        &UNSAFE_DIR,
        &NO_PRIVATE_DIR,
        &SOCKET_PATH_TOO_LONG,
        &LOCAL_TRANSPORT_UNAVAILABLE,
        &ANSWER_TOO_LARGE,
    ];
}

/// A failure of the link.
#[derive(Debug)]
pub enum LinkError {
    /// The private folder is not the user's alone.
    UnsafeDir {
        /// The folder.
        path: PathBuf,
        /// What is wrong with it.
        why: &'static str,
    },
    /// No private folder: the system gives none, and none has a fallback.
    NoPrivateDir,
    /// The path of the socket is too long, in the folder set and in its fallback.
    SocketPathTooLong {
        /// The longest path tried.
        path: PathBuf,
    },
    /// The socket of the Unix domain asked is not available.
    LocalTransportUnavailable {
        /// Why.
        why: String,
    },
    /// The system gave no random bytes for the token.
    NoRandom,
    /// An error of input or output, and what was being done.
    Io {
        /// What was being done.
        what: &'static str,
        /// The error of the system.
        error: io::Error,
    },
    /// The host refused, with its code and its message.
    Refused {
        /// The code.
        code: String,
        /// The message.
        message: String,
    },
    /// The link broke before the answer came: call again with the same key of request.
    Interrupted,
    /// A message of the wire could not be read.
    Malformed {
        /// What was wrong.
        why: &'static str,
    },
    /// A message longer than `link.max_message_bytes`.
    TooLarge {
        /// Its length.
        bytes: u64,
        /// The longest admitted.
        most: u64,
    },
}

impl LinkError {
    /// An error of input or output while doing `what`.
    pub(crate) fn io(what: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |error| Self::Io { what, error }
    }

    /// The stable code of the error.
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::UnsafeDir { .. } => codes::UNSAFE_DIR,
            Self::NoPrivateDir => codes::NO_PRIVATE_DIR,
            Self::SocketPathTooLong { .. } => codes::SOCKET_PATH_TOO_LONG,
            Self::LocalTransportUnavailable { .. } => codes::LOCAL_TRANSPORT_UNAVAILABLE,
            Self::NoRandom | Self::Io { .. } => command_codes::IO_FAILED,
            Self::Refused { code, .. } => command_codes::ALL
                .iter()
                .chain(codes::ALL)
                .find(|known| known.as_str() == code)
                .map_or(command_codes::UNAVAILABLE, |known| **known),
            Self::Interrupted => Envelope::link_interrupted(InvocationId::NONE)
                .error_code()
                .unwrap_or(command_codes::IO_FAILED),
            Self::Malformed { .. } => command_codes::INVALID_ARGUMENTS,
            Self::TooLarge { .. } => command_codes::LIMIT_EXCEEDED,
        }
    }
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsafeDir { path, why } => write!(
                f,
                "the private folder {} is refused: {why}; set link.socket_dir to a folder of yours alone, in 0700",
                path.display()
            ),
            Self::NoPrivateDir => f.write_str(
                "no private folder of the user: set link.socket_dir to a folder of yours alone",
            ),
            Self::SocketPathTooLong { path } => write!(
                f,
                "the path of the socket {} is too long for the system, and so is its fallback; set link.socket_dir to a shorter folder",
                path.display()
            ),
            Self::LocalTransportUnavailable { why } => write!(
                f,
                "the socket of the Unix domain asked by link.local_transport is not available: {why}; set it to unix_then_tcp or tcp"
            ),
            Self::NoRandom => f.write_str("the system gave no random bytes for the token"),
            Self::Io { what, error } => write!(f, "{what}: {error}"),
            Self::Refused { code, message } => write!(f, "the host refused ({code}): {message}"),
            Self::Interrupted => f.write_str(
                "the link to the host broke before the answer came: call again with the same key of request",
            ),
            Self::Malformed { why } => write!(f, "a message of the wire is malformed: {why}"),
            Self::TooLarge { bytes, most } => write!(
                f,
                "a message of {bytes} bytes is longer than link.max_message_bytes, {most}"
            ),
        }
    }
}

impl std::error::Error for LinkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { error, .. } => Some(error),
            _ => None,
        }
    }
}
