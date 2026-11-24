//! The server of the MCP surface, the code both servers share (`rmcp` and the plan B): the
//! versions of the protocol, what a request's `_meta` must carry, the answers of discovery,
//! the pages of `tools/list`, and `tools/call` through the host.

use std::sync::Arc;

use serde_json::{Value, json};
use t3dd_command::codes;

use crate::host::{HostCall, McpHost, TraceContext};
use crate::pages::{Catalogue, UnknownCursor};
use crate::result::{ToolAnswer, mirror};
use crate::settings::McpSettings;

/// The revision of MCP this server aims at: sessionless, `server/discover`, metadata in each
/// request.
pub const PROTOCOL_LATEST: &str = "2026-07-28";
/// The older revision still accepted, with its `initialize` handshake.
pub const PROTOCOL_WITH_INITIALIZE: &str = "2025-11-25";
/// The revisions this server implements, the latest first.
pub const PROTOCOL_VERSIONS: [&str; 2] = [PROTOCOL_LATEST, PROTOCOL_WITH_INITIALIZE];

/// The name this server gives of itself.
pub const SERVER_NAME: &str = "t3dd";

/// What the server tells an agent before anything else (docs/design/commandes.md §3.12.2).
/// Written in the code, never from data.
pub const INSTRUCTIONS: &str = "Start with session.info, then command.search to find the \
command you need, and command.describe to read its schema. Check every effect with a read. \
A command of the class destroy, and by default any command that changes something, waits for \
a person to confirm it: its result says needs_confirmation, with the token a person approves.";

/// The key of the `_meta` of a request that names its revision of the protocol.
pub(crate) const META_PROTOCOL_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// The key of the `_meta` of a request that carries the capabilities of the client.
pub(crate) const META_CLIENT_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
/// The key of the `_meta` of a result that names the server.
const META_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

/// The code of JSON-RPC of a malformed message.
pub(crate) const PARSE_ERROR: i64 = -32700;
/// The code of JSON-RPC of a request that is not one.
pub(crate) const INVALID_REQUEST: i64 = -32600;
/// The code of JSON-RPC of a method this server does not serve.
pub(crate) const METHOD_NOT_FOUND: i64 = -32601;
/// The code of JSON-RPC of bad parameters: an unknown tool, a malformed call.
pub(crate) const INVALID_PARAMS: i64 = -32602;
/// The code of JSON-RPC of a failure of the server itself.
pub(crate) const INTERNAL_ERROR: i64 = -32603;
/// The code of MCP of a revision of the protocol this server does not implement.
pub(crate) const UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;
/// The code of MCP of a header of HTTP that says otherwise than the body.
pub(crate) const HEADER_MISMATCH: i64 = -32020;

/// An error of JSON-RPC: its code, its message, and what it carries.
#[derive(Debug)]
pub(crate) struct RpcError {
    pub(crate) code: i64,
    pub(crate) message: String,
    pub(crate) data: Option<Value>,
}

impl RpcError {
    pub(crate) fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    /// The error, as the `error` member of an answer.
    pub(crate) fn to_value(&self) -> Value {
        let mut error = json!({"code": self.code, "message": self.message});
        if let Some(data) = &self.data {
            error["data"] = data.clone();
        }
        error
    }
}

/// Whether a request uses the revision `2026-07-28` (or later): its `_meta` names it. A request
/// of an older session (opened by `initialize`) names none. Refuses a revision this server
/// does not implement, and a request of `2026-07-28` without the capabilities of its client.
pub(crate) fn request_revision(params: &Value) -> Result<bool, RpcError> {
    let meta = &params["_meta"];
    let Some(version) = meta[META_PROTOCOL_VERSION].as_str() else {
        return Ok(false);
    };
    if !PROTOCOL_VERSIONS.contains(&version) {
        let mut error = RpcError::new(UNSUPPORTED_PROTOCOL_VERSION, "Unsupported protocol version");
        error.data = Some(json!({"requested": version, "supported": PROTOCOL_VERSIONS}));
        return Err(error);
    }
    let latest = version >= PROTOCOL_LATEST;
    if latest && !meta[META_CLIENT_CAPABILITIES].is_object() {
        return Err(RpcError::new(
            INVALID_PARAMS,
            format!(
                "request _meta is missing or has malformed required fields: {META_CLIENT_CAPABILITIES}"
            ),
        ));
    }
    Ok(latest)
}

/// The capabilities of this server: tools, whose list may change.
pub(crate) fn capabilities() -> Value {
    json!({"tools": {"listChanged": true}})
}

/// The name and version of this server.
pub(crate) fn server_info() -> Value {
    json!({"name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION")})
}

/// The server of the MCP surface: a host, the settings `mcp.*`, and the catalogue of the
/// current generation with its pages.
pub struct McpServer {
    host: Box<dyn McpHost>,
    settings: McpSettings,
    catalogue: Option<Catalogue>,
    page_builds: u64,
}

impl McpServer {
    /// A server that reaches the commands through `host`, under `settings`.
    pub fn new(host: Box<dyn McpHost>, settings: McpSettings) -> Self {
        Self {
            host,
            settings,
            catalogue: None,
            page_builds: 0,
        }
    }

    /// How many times the pages of `tools/list` were serialized: once per generation of the
    /// catalogue, never at a request.
    pub fn page_builds(&self) -> u64 {
        self.page_builds
    }

    /// The settings of the server.
    pub fn settings(&self) -> &McpSettings {
        &self.settings
    }

    /// Reads the catalogue again when the host froze a new one, and serializes its pages.
    /// Whether the list changed for a client that saw the former one.
    pub(crate) fn refresh(&mut self) -> Result<bool, RpcError> {
        let generation = self.host.generation();
        let seen = self
            .catalogue
            .as_ref()
            .map(|catalogue| catalogue.generation);
        if seen == Some(generation) {
            return Ok(false);
        }
        let _zone = t3dd_profiling::cpu_zone!("mcp.pages_build");
        let full = self.host.catalog();
        let catalogue = Catalogue::build(generation, &full, &self.settings).map_err(|error| {
            RpcError::new(
                INTERNAL_ERROR,
                format!("the catalogue of the host is unreadable: {error}"),
            )
        })?;
        self.catalogue = Some(catalogue);
        self.page_builds += 1;
        Ok(seen.is_some())
    }

    /// The bytes of the page of `tools/list` at `cursor`: the result itself, never serialized
    /// here.
    pub(crate) fn tools_page(&self, cursor: Option<&str>) -> Result<Arc<[u8]>, RpcError> {
        self.catalogue
            .as_ref()
            .ok_or_else(|| RpcError::new(INTERNAL_ERROR, "no catalogue yet"))?
            .page(cursor)
            .map_err(|UnknownCursor| {
                RpcError::new(
                    INVALID_PARAMS,
                    "this cursor is not one of the current list; list again from the start",
                )
            })
    }

    /// The result of `server/discover`.
    pub(crate) fn discover(&self) -> Value {
        json!({
            "resultType": "complete",
            "supportedVersions": PROTOCOL_VERSIONS,
            "capabilities": capabilities(),
            "instructions": INSTRUCTIONS,
            "ttlMs": self.settings.list_ttl_ms(),
            "cacheScope": "private",
            "_meta": {META_SERVER_INFO: server_info()},
        })
    }

    /// The result of `initialize` for a client that asks `requested`: the revision it asks
    /// when this server implements it with a handshake, the latest such otherwise.
    pub(crate) fn initialize(requested: &str) -> Value {
        let version = if requested == PROTOCOL_WITH_INITIALIZE {
            requested
        } else {
            PROTOCOL_WITH_INITIALIZE
        };
        json!({
            "protocolVersion": version,
            "capabilities": capabilities(),
            "serverInfo": server_info(),
            "instructions": INSTRUCTIONS,
        })
    }

    /// `tools/call`: its parameters (`name`, `arguments`, `_meta`) read, the command called
    /// through the host, its envelope made the result. An unknown tool, or the tool of a
    /// module the project does not take, is an error of JSON-RPC that carries the envelope.
    pub(crate) fn call_tool(&mut self, params: &Value) -> Result<ToolAnswer, RpcError> {
        let _zone = t3dd_profiling::cpu_zone!("mcp.tools_call");
        let name = params["name"]
            .as_str()
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "tools/call needs the name of a tool"))?;
        let args = match &params["arguments"] {
            Value::Null => "{}".to_owned(),
            arguments @ Value::Object(_) => arguments.to_string(),
            _ => {
                return Err(RpcError::new(
                    INVALID_PARAMS,
                    "the arguments of a tool are a JSON object",
                ));
            }
        };
        let meta = &params["_meta"];
        let trace = meta["traceparent"]
            .as_str()
            .and_then(|parent| TraceContext::parse(parent, meta["tracestate"].as_str()));
        let mut call = HostCall::new(name, &args);
        call.trace = trace.as_ref();
        let answered = self.host.call(&call);
        let envelope: Value = serde_json::from_slice(&answered).map_err(|error| {
            RpcError::new(
                INTERNAL_ERROR,
                format!("the host answered no envelope: {error}"),
            )
        })?;
        let code = envelope["error"]["code"].as_str();
        if code == Some(codes::UNKNOWN_COMMAND.as_str())
            || code == Some(codes::MODULE_ABSENT.as_str())
        {
            let mut error = RpcError::new(
                INVALID_PARAMS,
                envelope["error"]["message"]
                    .as_str()
                    .unwrap_or("unknown tool")
                    .to_owned(),
            );
            error.data = Some(envelope);
            return Err(error);
        }
        let result_schema = self
            .catalogue
            .as_ref()
            .and_then(|catalogue| catalogue.command(name))
            .map(|command| &command.result_schema);
        let text = mirror(&envelope, name, result_schema, self.settings.text_mirror());
        let progress = meta
            .get("progressToken")
            .filter(|token| token.is_string() || token.is_number())
            .and_then(|token| {
                progress_of(&envelope).map(|(done, total)| (token.clone(), done, total))
            });
        Ok(ToolAnswer {
            is_error: envelope["status"] == "failed",
            text,
            progress,
            structured: envelope,
        })
    }
}

/// The scale of the progress of a job: thousandths (`progress_permille` of `job.status`).
const PROGRESS_SCALE: u32 = 1_000;

/// The progress an envelope tells: a job just started (`pending` with its ticket), or the
/// report of a job (`job.status`, `job.wait`).
fn progress_of(envelope: &Value) -> Option<(u32, u32)> {
    if let Some(permille) = envelope["result"]["progress_permille"].as_u64() {
        return Some((
            u32::try_from(permille).unwrap_or(PROGRESS_SCALE),
            PROGRESS_SCALE,
        ));
    }
    (envelope["status"] == "pending" && envelope["job"].is_string()).then_some((0, PROGRESS_SCALE))
}

/// The bytes of an answer of JSON-RPC carrying `result`.
pub(crate) fn answer(id: &Value, result: &Value) -> Vec<u8> {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
        .to_string()
        .into_bytes()
}

/// The bytes of an answer of JSON-RPC carrying `error`.
pub(crate) fn answer_error(id: &Value, error: &RpcError) -> Vec<u8> {
    json!({"jsonrpc": "2.0", "id": id, "error": error.to_value()})
        .to_string()
        .into_bytes()
}

/// The head of the answer of `tools/list` to `id`: the page follows, then [`LIST_TAIL`]. A
/// request of `2026-07-28` reads `resultType`: the head opens the result and the page goes
/// without its first brace.
pub(crate) fn list_head(id: &Value, latest: bool) -> Vec<u8> {
    let mut head = format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":").into_bytes();
    if latest {
        head.extend_from_slice(b"{\"resultType\":\"complete\",");
    }
    head
}

/// What follows the page in the answer of `tools/list`.
pub(crate) const LIST_TAIL: &[u8] = b"}";

/// The part of `page` written after the head: the page without its first brace for a request
/// of `2026-07-28` (the head opened the result).
pub(crate) fn list_body(page: &[u8], latest: bool) -> &[u8] {
    if latest {
        page.get(1..).unwrap_or_default()
    } else {
        page
    }
}

/// The bytes of the notification that the list of tools changed.
pub(crate) const LIST_CHANGED: &[u8] =
    b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/tools/list_changed\"}";

/// The bytes of the notification of progress of `answer`, when it has one to tell.
pub(crate) fn progress_notification(answer: &ToolAnswer) -> Option<Vec<u8>> {
    let (token, done, total) = answer.progress.as_ref()?;
    Some(
        json!({"jsonrpc": "2.0", "method": "notifications/progress",
               "params": {"progressToken": token, "progress": done, "total": total}})
        .to_string()
        .into_bytes(),
    )
}
