//! MCP server generated from the command registry.
//!
//! Work package P1, lot `commandes-L4`. Design: `docs/design/commandes.md` (§3.9.2, §3.9.4,
//! §3.12.2, §9.4, §12, §14).
//!
//! An agent of AI reaches the commands of the engine as tools of MCP: one tool per command of
//! the catalogue `t3dd.catalog.v1`, named as the command, with the schema of its arguments
//! and the schema of the whole envelope `t3dd.result.v1` it answers. The tool `t3dd` serves it
//! (`t3dd mcp`); a game never holds an MCP server.
//!
//! - [`McpHost`]: the gate, as the surface sees it: the catalogue and its generation, and the
//!   call of a command. The tool implements it over its connection to a host, whose scopes
//!   are those of [`McpSettings::grants`]: read-only by default, every change confirmed by a
//!   person (DEC-210).
//! - [`McpServer`]: what both servers share: the pages of `tools/list`, serialized once per
//!   generation of the catalogue ([`McpServer::page_builds`]); `tools/call` through the host,
//!   its envelope as `structuredContent`, a text block that bounds every text that comes from
//!   data (`«untrusted:…»`); `server/discover` and `initialize`.
//! - Two servers over the same code: [`serve_rmcp`] on `rmcp`, pinned exactly, and the plan B,
//!   ours, [`serve_lines`] over standard input and output and [`answer_http`] over HTTP.
//!
//! ```
//! use t3dd_mcp::{HostCall, McpHost, McpServer, McpSettings, serve_lines};
//!
//! /// A host of one command, `session.info`, which answers an empty envelope.
//! struct OneCommand;
//!
//! impl McpHost for OneCommand {
//!     fn generation(&mut self) -> u64 {
//!         1
//!     }
//!     fn catalog(&mut self) -> Vec<u8> {
//!         br#"{"commands": [{"name": "session.info", "title": "session.info",
//!              "effect": "observe", "undo": "none", "input_schema": {"type": "object"},
//!              "result_schema": {"type": "object"}}]}"#
//!             .to_vec()
//!     }
//!     fn call(&mut self, _call: &HostCall<'_>) -> Vec<u8> {
//!         br#"{"format": "t3dd.result.v1", "status": "done", "result": {}}"#.to_vec()
//!     }
//! }
//!
//! let mut server = McpServer::new(Box::new(OneCommand), McpSettings::default());
//! let mut input: &[u8] = br#"{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}"#;
//! let mut output = Vec::new();
//! serve_lines(&mut server, &mut input, &mut output)?;
//! let answer: serde_json::Value = serde_json::from_slice(&output)?;
//! assert_eq!(answer["result"]["tools"][0]["name"], "session.info");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! What is not served yet, each waiting for an amendment (the report of the lot says why):
//! the confirmation by an elicitation of the client, the extension of tasks, the
//! cancellation of a job by `notifications/cancelled`, `rmcp` over HTTP.

mod host;
mod pages;
mod plan_b;
mod result;
mod rmcp_server;
mod server;
mod settings;

pub use host::{HostCall, McpHost, TraceContext};
pub use plan_b::{HttpExchange, HttpReply, answer_http, serve_lines};
pub use result::{UNTRUSTED_CLOSE, UNTRUSTED_OPEN};
pub use rmcp_server::serve_rmcp;
pub use server::{
    INSTRUCTIONS, McpServer, PROTOCOL_LATEST, PROTOCOL_VERSIONS, PROTOCOL_WITH_INITIALIZE,
    SERVER_NAME,
};
pub use settings::{
    DEFAULT_CONFIRMED, DEFAULT_GRANTED, DEFAULT_LIST_PAGE_SIZE, DEFAULT_LIST_TTL_MS,
    DEFAULT_PINNED, Exposure, LIST_PAGE_SIZE_MAX, LIST_PAGE_SIZE_MIN, LIST_TTL_MS_MAX, McpSettings,
    OutOfBounds, TextMirror,
};
