//! The external entry point of a host: how another process of the machine — a terminal, an
//! agent through the tool `t3dd`, the editor — sends commands to the engine running.
//!
//! Design: `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` (§3.1, §3.1.1, §3.2, §3.9, §4, §5, §9.4, §12).
//!
//! - **The module** `link` ([`MODULE`]): its preparation opens the endpoint and starts its one
//!   thread, its stop ends it; switched off, it costs nothing.
//! - **The endpoint** ([`Endpoint`]), in the form B: one thread and its loop of `mio` serve
//!   every connection; a socket of the Unix domain in the private folder of the user, the
//!   loopback of TCP in fallback (`link.local_transport`); the peer checked before any
//!   exchange, the token of the session always asked; the announcement that tells a tool how
//!   to reach the host. At rest the thread sleeps in the wait of the system: a host nobody
//!   talks to pays nothing per image. The frame rings its doorbell ([`LinkDoorbell`]) by one
//!   call to the system when envelopes wait.
//! - **The wire** `t3dd.link.v1` ([`wire`]): a prefix of length, a header of JSON, a body.
//! - **The client** ([`LinkClient`]): blocking, for the tool and the tests; [`LinkCutter`]
//!   cuts its connection from another thread, [`answers`] says whether a host announced takes a
//!   connection.
//! - **The private folder**: [`make_private`] makes it the user's alone, [`write_private_file`]
//!   writes a file of it readable by the user alone; the tool `t3dd` writes its own files there.
//! - **The settings** `link.*` ([`LinkSettings`]).
//!
//! The endpoint makes no thread: the module runs [`Endpoint::serve`] on the dedicated thread it
//! asks of the scheduler, and nothing is open while the module is off. No `unsafe` here: the
//! system is reached through `mio` and `nix`, safe interfaces.

// First: the lists of systems the modules after it are written under.
#[macro_use]
mod systems;

mod announce;
mod awake;
mod client;
mod doorbell;
mod endpoint;
mod error;
mod module;
mod private;
mod settings;
mod system;
mod token;
pub mod wire;

#[cfg(all(test, unix))]
mod tests;

pub use announce::{AnnouncedTransport, HostAnnouncement};
pub use client::{
    ClientAnswer, ClientCall, ClientEnvelope, ClientIdentity, LinkClient, LinkCutter, answers,
};
pub use doorbell::LinkDoorbell;
pub use endpoint::{Endpoint, EndpointHandle, EndpointStatus, HostDescription};
pub use error::{LinkError, codes};
pub use module::{LinkModule, MODULE, THREAD_NAME};
pub use private::{
    TOKEN_SUFFIX, announcement_file_name, make_private, token_file_name, write_private_file,
};
pub use settings::{
    CONNECTIONS_MOST, KeepAwake, LinkClass, LinkScope, LinkSettings, LocalTransport,
    MESSAGE_BYTES_LEAST, MESSAGE_BYTES_MOST, PATH_BYTES_MOST, SOCKET_BUFFER_LEAST,
    SOCKET_BUFFER_MOST, TerminalScope,
};
pub use token::{SessionToken, TOKEN_BYTES, TOKEN_TEXT_BYTES};

/// Fixed (format): the name a project takes the module under, as its manifest writes it
/// (`[package.metadata.t3dd.module]` of `t3dd_link`); its channel of the journal, `CHANNEL`,
/// is another name that happens to be the same word. It is the owner `t3dd_command` gives the
/// codes of a link broken, which it writes without seeing this crate: the name is written once,
/// there.
pub const MODULE_NAME: t3dd_base::ModuleName = t3dd_command::codes::LINK_CODES_OWNER;

/// Fixed (format): the channel of the journal of the module `link`.
pub const CHANNEL: &str = "link";
