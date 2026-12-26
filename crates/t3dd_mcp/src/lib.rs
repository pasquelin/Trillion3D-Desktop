//! MCP server generated from the command registry.
//!
//! Work package P1, lots `commandes-L4`, `commandes-L4d` and `commandes-L4c`. Design:
//! `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` (§3.7.3, §3.9.2, §3.9.4, §3.12.2, §5, §9.4, §12, §14; amendments
//! 26 to 30, 32, 33). The topics of events are resources an agent lists, reads and subscribes
//! to, at both revisions of MCP and on both servers (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §9.4).
//!
//! An agent of AI reaches the commands of the engine as tools of MCP: one tool per command of
//! the catalogue `t3dd.catalog.v1`, named as the command, with the schema of its arguments
//! and the schema of the whole envelope `t3dd.result.v1` it answers. The tool `t3dd` serves it
//! (`t3dd mcp`), and so does a host that is never a game, on its own standard input and output
//! ([`GateHost`], [`serve_lines_on`]); a game never holds an MCP server.
//!
//! - [`McpHost`]: the gate, as the surface sees it: the catalogue and its generation, and the
//!   call of a command. The tool implements it over its connection to a host, whose scopes
//!   are those of [`McpSettings::grants`]: read-only by default, every change confirmed by a
//!   person (DEC-210).
//! - [`McpSettings`]: the settings `mcp.*`, declared here by the derivation of `t3dd_settings`
//!   (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §9.4), each default and each bound written once, in its declaration;
//!   the host that serves MCP inscribes the set.
//! - [`McpServer`]: what both servers share: the pages of `tools/list`, serialized once per
//!   generation of the catalogue ([`McpServer::page_builds`]); `tools/call` through the host,
//!   its envelope as `structuredContent`, a text block that bounds every text that comes from
//!   data (`«untrusted:…»`); `server/discover` and `initialize`.
//! - Two servers over the same code: `serve_rmcp` on `rmcp`, pinned exactly, under the option
//!   `rmcp` (on by default), and the plan B, ours, [`serve_lines`] over standard input and
//!   output, and over HTTP [`answer_http`], [`HttpCall::call_host`] (holding nothing of the
//!   server) and [`finish_http`]. [`serve_lines_on`] serves the plan B on the threads a host
//!   gives ([`ServeThreads`]); [`serve_lines`] is it on the threads of the tool ([`StdThreads`]).
//! - [`GateHost`]: the gate of a registry in the same process, as the surface sees it, for a
//!   host that serves MCP itself: its calls go through the gate with the source of an agent,
//!   and each envelope that comes later goes back to the call that waits for it. Without the
//!   option `rmcp`, the crate links neither `rmcp` nor `tokio`.
//!
//! ```
//! use t3dd_mcp::{HostCall, McpHost, McpServer, McpSettings, serve_lines};
//!
//! /// A host of one command, `session.info`, which answers an empty envelope.
//! struct OneCommand;
//!
//! impl McpHost for OneCommand {
//!     fn generation(&self) -> u64 {
//!         1
//!     }
//!     fn catalog(&self) -> Vec<u8> {
//!         br#"{"commands": [{"name": "session.info", "title": "session.info",
//!              "effect": "observe", "undo": "none", "input_schema": {"type": "object"},
//!              "result_schema": {"type": "object"}}]}"#
//!             .to_vec()
//!     }
//!     fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
//!         br#"{"format": "t3dd.result.v1", "status": "done", "result": {}}"#.to_vec()
//!     }
//! }
//!
//! let mut server = McpServer::new(Box::new(OneCommand), McpSettings::default());
//! let input: &[u8] = br#"{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}"#;
//! let mut output = Vec::new();
//! serve_lines(&mut server, Box::new(input), &mut output)?;
//! let answer: serde_json::Value = serde_json::from_slice(&output)?;
//! assert_eq!(answer["result"]["tools"][0]["name"], "session.info");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! - A change asked by an agent waits for a person: to a client that answers elicitations
//!   (`2026-07-28`), the server shows the plan and the token of the confirmation, and confirms
//!   nothing; a person confirms by `t3dd confirm` or at the interface.
//! - A `notifications/cancelled` of a call in flight ends it without an answer, and cancels
//!   the job it launched (`job.cancel`); a call cancelled before its place never reaches the
//!   host. A connection follows at most `mcp.followed_jobs` jobs. Every `tools/call` is served
//!   out of the reading loop, at most `mcp.concurrent_calls` at once, on all three ways of
//!   serving: a wait (`job.wait`, `event.read`) never holds the other requests; past that
//!   many, a call that waits is served with no wait, any other waits for its place.
//! - The end of the input closes nothing before every request read is answered, or cancelled
//!   by its client; a job is cancelled only on a cancellation the client sent.
//! - A message is read at most `mcp.max_message_bytes` long (its line break not counted): a
//!   longer one is refused (`-32600`) without being read whole. A text that comes from data
//!   never leaves its bound: its own `«` and `»` are written `‹` and `›`. The texts of a result
//!   are marked after the schema of the command really called (the one `command.call` names);
//!   a text no schema describes is marked.
//!
//! `rmcp` serves standard input and output; HTTP (`/mcp`) is served by [`answer_http`]. The
//! extension of tasks of MCP is served by the tool, with the link of the host (`commandes-L6`);
//! until then a client follows a job by its ticket and `job.wait`.

mod client_config;
mod gate_host;
mod host;
mod pages;
mod places;
mod plan_b;
mod result;
#[cfg(feature = "rmcp")]
mod rmcp_server;
mod server;
mod settings;
mod settings_inbox;
mod subscriptions;

pub use client_config::client_config;
pub use gate_host::GateHost;
pub use host::{HostCall, McpHost, TraceContext};
pub use plan_b::{
    HttpCall, HttpCalled, HttpExchange, HttpReply, HttpStep, ServeThreads, StdThreads, answer_http,
    finish_http, lose_http, serve_lines, serve_lines_on,
};
pub use result::{UNTRUSTED_CLOSE, UNTRUSTED_OPEN};
#[cfg(feature = "rmcp")]
pub use rmcp_server::serve_rmcp;
pub use server::{
    INSTRUCTIONS, McpServer, PROTOCOL_LATEST, PROTOCOL_VERSIONS, PROTOCOL_WITH_INITIALIZE,
    SERVER_NAME,
};
pub use settings::{
    CONFIRMED_CLASS_CHOICES, ConfirmedClass, Exposure, GRANTED_SCOPE_CHOICES, GrantedScope,
    McpSettings, OutOfBounds, RefusedName, TextMirror,
};
pub use settings_inbox::SettingsInbox;
