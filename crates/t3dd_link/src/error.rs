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
        /// The call was applied, and its answer is too long: too long to be sent, past
        /// `link.max_message_bytes`, where it is not written; or too long to be kept under its
        /// key of request, past `link.request_keys_bytes`, where a call again by that key reads
        /// this refusal. Calling again would apply it again; its result is read again in parts
        /// smaller than `link.max_message_bytes`.
        pub ANSWER_TOO_LARGE = "link.answer_too_large"
    );
    t3dd_base::error_code!(
        /// The registry holds the waker of another entry point: the module `link` does not
        /// start, since the answers of the registry would never reach it.
        pub WAKER_TAKEN = "link.waker_taken"
    );

    /// Every code of this module but `link.interrupted`, which `t3dd_command` writes.
    pub static ALL: &[&t3dd_base::ErrorCode] = &[
        &UNSAFE_DIR,
        &NO_PRIVATE_DIR,
        &SOCKET_PATH_TOO_LONG,
        &LOCAL_TRANSPORT_UNAVAILABLE,
        &ANSWER_TOO_LARGE,
        &WAKER_TAKEN,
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
    /// The registry holds the waker of another entry point.
    WakerTaken,
    /// The loop of the doorbell is still lent to a life of the endpoint before.
    LoopLent,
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
    /// The link broke before the answer came: the call may have been applied. Called again with
    /// the same key of request on a connection that took its source back
    /// ([`crate::LinkClient::resumed`]), it gives the result kept; on any other, the state is
    /// read first.
    Interrupted,
    /// A message of the wire could not be read.
    Malformed {
        /// What was wrong.
        why: &'static str,
    },
    /// A message longer than `link.max_message_bytes`, refused before it was sent: nothing was
    /// done.
    TooLarge {
        /// Its length: the length of its arguments alone when they pass the bound by themselves,
        /// the message then never written; the arguments are to be made smaller either way.
        bytes: u64,
        /// The longest admitted.
        most: u64,
    },
    /// The host sent a message longer than the bound it announced, never read: the connection
    /// is closed, and the call it answered may have been applied; it is not called again.
    AnswerTooLarge {
        /// Its length.
        bytes: u64,
        /// The bound the host announced.
        most: u64,
    },
    /// No answer began within the time of a read: the call may have been applied, its answer
    /// still to come; the connection goes on, and the answer is received later, never asked
    /// again.
    TimedOut,
    /// The host closed the connection, or did not answer in the time of the attach, before it
    /// welcomed the client: no call was made.
    NotWelcomed,
    /// The host did not take back the source asked (`ClientIdentity::resume`): the keys of
    /// request of the calls before the cut are lost, and a call that writes may have been
    /// applied; its state is read before it is called again. The connection is open, on a new
    /// source, for a caller that goes on knowingly.
    ResumeRefused {
        /// The source asked back.
        asked: u32,
        /// The connection, on a new source.
        client: Box<crate::LinkClient>,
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
            Self::WakerTaken => codes::WAKER_TAKEN,
            Self::LoopLent => t3dd_module::codes::EARLIER_THREAD_ALIVE,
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
            Self::AnswerTooLarge { .. } => codes::ANSWER_TOO_LARGE,
            Self::TimedOut => command_codes::TIMEOUT,
            Self::NotWelcomed => command_codes::UNAVAILABLE,
            Self::ResumeRefused { .. } => command_codes::NOT_FOUND,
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
            Self::WakerTaken => f.write_str(
                "the registry of the commands holds the waker of another entry point: one host serves its answers through one entry point",
            ),
            Self::LoopLent => f.write_str(
                "the loop of the entry point is still held by the thread of its life before",
            ),
            Self::Io { what, error } => write!(f, "{what}: {error}"),
            Self::Refused { code, message } => write!(f, "the host refused ({code}): {message}"),
            Self::Interrupted => f.write_str(
                "the link to the host broke before the answer came, and the call may have been applied: call it again with the same key of request on a connection that took its source back; on any other, read the state first",
            ),
            Self::Malformed { why } => write!(f, "a message of the wire is malformed: {why}"),
            Self::TooLarge { bytes, most } => write!(
                f,
                "a message of {bytes} bytes is longer than link.max_message_bytes, {most}: it was not sent"
            ),
            Self::AnswerTooLarge { bytes, most } => write!(
                f,
                "the host sent a message of {bytes} bytes, longer than the bound it announced, {most}: the call may have been applied; do not call it again, ask for its result in smaller parts"
            ),
            Self::TimedOut => f.write_str(
                "no answer began within the time of a read: the call may have been applied; receive its answer later, do not call it again",
            ),
            Self::NotWelcomed => f.write_str(
                "the host closed the connection, or did not answer, before it welcomed the client: no call was made",
            ),
            Self::ResumeRefused { asked, .. } => write!(
                f,
                "the host did not take back the source {asked}: the keys of request of the calls before the cut are lost; read the state before calling again a call that writes"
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
