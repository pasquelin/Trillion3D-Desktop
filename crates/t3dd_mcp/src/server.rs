//! The server of the MCP surface, the code both servers share (`rmcp` and the plan B): the
//! versions of the protocol, what a request's `_meta` must carry, the answers of discovery,
//! the pages of `tools/list`, and `tools/call` through the host.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use t3dd_command::codes;

use crate::host::{HostCall, McpHost, TraceContext};
use crate::pages::{Catalogue, UnknownCursor};
use crate::result::{ToolAnswer, UNTRUSTED_CLOSE, UNTRUSTED_OPEN, mirror};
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

/// The server of the MCP surface: a host, the settings `mcp.*`, the catalogue of the current
/// generation with its pages, and the jobs this connection follows.
pub struct McpServer {
    host: Arc<dyn McpHost>,
    settings: McpSettings,
    catalogue: Option<Catalogue>,
    page_builds: u64,
    /// The calls that launched a job, oldest first: the identifier of the request and the job.
    followed: VecDeque<(Value, String)>,
    /// The followed jobs forgotten to make room, never cancelled.
    forgotten: u64,
    /// The `job.wait` served out of the reading loop now.
    waits: Arc<AtomicUsize>,
}

/// The tool `job.wait`: a call of it that waits is served out of the reading loop.
const WAIT_TOOL: &str = "job.wait";
/// The tool that cancels a job, for a `notifications/cancelled`.
const CANCEL_TOOL: &str = "job.cancel";
/// The code of a call that waits for a person.
const NEEDS_CONFIRMATION: &str = "command.needs_confirmation";

/// One call of a tool, read from its request and owned: what a thread out of the reading loop
/// takes to call the host.
pub(crate) struct PreparedCall {
    /// The identifier of the request.
    pub(crate) id: Value,
    name: String,
    args: String,
    trace: Option<TraceContext>,
    progress_token: Option<Value>,
    /// Whether the client declared that it answers an elicitation (revision `2026-07-28`).
    elicits: bool,
    /// The state a client echoes back after an elicitation: the envelope that asked it.
    request_state: Option<String>,
    /// Whether the request is of the revision `2026-07-28` (its result carries `resultType`).
    pub(crate) latest: bool,
}

/// A place among the `job.wait` served out of the reading loop: given back when dropped,
/// whatever ends the wait.
pub(crate) struct WaitSlot(Arc<AtomicUsize>);

impl Drop for WaitSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What a call of a tool answers: its result, or a question for the person in front of the
/// client (`input_required`, revision `2026-07-28`).
pub(crate) enum ToolOutcome {
    /// The result of the tool.
    Answer(ToolAnswer),
    /// An elicitation that shows the plan and the token of a confirmation, and confirms
    /// nothing.
    InputRequired(Value),
}

/// Opens the zone of profiling of a call, its context of trace attached as text. In the
/// tests, what is attached is recorded too, on the thread of the call.
fn call_zone(trace: Option<&TraceContext>) -> t3dd_profiling::CpuZone {
    let zone = t3dd_profiling::cpu_zone!("mcp.tools_call");
    if let Some(trace) = trace {
        zone.attach_text(trace.traceparent());
        if let Some(state) = trace.tracestate() {
            zone.attach_text(state);
        }
        #[cfg(test)]
        tests::ATTACHED.with(|attached| {
            attached.borrow_mut().push(trace.traceparent().to_owned());
        });
    }
    zone
}

/// Calls the host for `call`, inside the zone of the call: on the reading loop, or on a
/// thread of its own for a `job.wait` that waits.
pub(crate) fn perform(host: &dyn McpHost, call: &PreparedCall) -> Vec<u8> {
    let _zone = call_zone(call.trace.as_ref());
    let mut host_call = HostCall::new(&call.name, &call.args);
    host_call.trace = call.trace.as_ref();
    host.call(&host_call)
}

impl McpServer {
    /// A server that reaches the commands through `host`, under `settings`.
    pub fn new(host: Box<dyn McpHost>, settings: McpSettings) -> Self {
        Self {
            host: Arc::from(host),
            settings,
            catalogue: None,
            page_builds: 0,
            followed: VecDeque::new(),
            forgotten: 0,
            waits: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// How many times the pages of `tools/list` were serialized: once per generation of the
    /// catalogue, never at a request.
    pub fn page_builds(&self) -> u64 {
        self.page_builds
    }

    /// How many followed jobs were forgotten to make room for newer ones (`mcp.followed_jobs`),
    /// without being cancelled.
    pub fn forgotten_jobs(&self) -> u64 {
        self.forgotten
    }

    /// The settings of the server.
    pub fn settings(&self) -> &McpSettings {
        &self.settings
    }

    /// The host, for a call served out of the reading loop.
    pub(crate) fn host(&self) -> Arc<dyn McpHost> {
        Arc::clone(&self.host)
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

    /// Reads the parameters of `tools/call` of the request `id`: `name`, `arguments`,
    /// `_meta`, and the state a client echoes after an elicitation.
    pub(crate) fn prepare(&self, id: &Value, params: &Value) -> Result<PreparedCall, RpcError> {
        let latest = request_revision(params)?;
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
        Ok(PreparedCall {
            id: id.clone(),
            name: name.to_owned(),
            args,
            trace: meta["traceparent"]
                .as_str()
                .and_then(|parent| TraceContext::parse(parent, meta["tracestate"].as_str())),
            progress_token: meta
                .get("progressToken")
                .filter(|token| token.is_string() || token.is_number())
                .cloned(),
            elicits: latest && meta[META_CLIENT_CAPABILITIES]["elicitation"].is_object(),
            request_state: params["requestState"].as_str().map(str::to_owned),
            latest,
        })
    }

    /// A place out of the reading loop for `call`, when it is a `job.wait` that waits: at most
    /// `mcp.followed_jobs` at once. Past that, the wait is served at once, without waiting (it
    /// answers `running`, and the agent calls again): the reading loop never waits.
    pub(crate) fn admit_wait(&self, call: &mut PreparedCall) -> Option<WaitSlot> {
        if call.name != WAIT_TOOL || call.request_state.is_some() {
            return None;
        }
        let mut args: Value = serde_json::from_str(&call.args).ok()?;
        if args["wait_ms"].as_u64().is_none_or(|wait| wait == 0) {
            return None;
        }
        let bound = usize::try_from(self.settings.followed_jobs()).unwrap_or(usize::MAX);
        let taken = self
            .waits
            .try_update(Ordering::AcqRel, Ordering::Acquire, |waits| {
                (waits < bound).then_some(waits + 1)
            });
        if taken.is_ok() {
            return Some(WaitSlot(Arc::clone(&self.waits)));
        }
        args["wait_ms"] = Value::from(0);
        call.args = args.to_string();
        None
    }

    /// The answer of a call whose client already saw its elicitation: the envelope it echoes,
    /// when it is the refusal that asked for a person. The host is not called again, and
    /// nothing is confirmed.
    pub(crate) fn echoed(&self, call: &PreparedCall) -> Option<Result<ToolOutcome, RpcError>> {
        let state = call.request_state.as_deref()?;
        Some(match serde_json::from_str::<Value>(state) {
            Ok(envelope) if envelope["error"]["code"] == NEEDS_CONFIRMATION => {
                Ok(ToolOutcome::Answer(self.answer_of(call, envelope)))
            }
            _ => Err(RpcError::new(
                INVALID_PARAMS,
                "this requestState is not one this server gave",
            )),
        })
    }

    /// `call` on the thread of the reading loop: the envelope the client echoes after an
    /// elicitation, or the command called through the host.
    pub(crate) fn run(&mut self, call: &PreparedCall) -> Result<ToolOutcome, RpcError> {
        if let Some(echoed) = self.echoed(call) {
            return echoed;
        }
        let answered = perform(self.host.as_ref(), call);
        self.finish(call, &answered)
    }

    /// The outcome of `call` from the envelope the host `answered`: the job it launched
    /// followed, the elicitation of a confirmation, the result. An unknown tool, or the tool
    /// of a module the project does not take, is an error of JSON-RPC that carries the
    /// envelope.
    pub(crate) fn finish(
        &mut self,
        call: &PreparedCall,
        answered: &[u8],
    ) -> Result<ToolOutcome, RpcError> {
        let envelope: Value = serde_json::from_slice(answered).map_err(|error| {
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
        if let Some(job) = envelope["job"].as_str()
            && envelope["status"] == "pending"
        {
            self.follow(call.id.clone(), job.to_owned());
        }
        if call.elicits && code == Some(NEEDS_CONFIRMATION) {
            return Ok(ToolOutcome::InputRequired(elicitation(
                &call.name, &envelope,
            )));
        }
        Ok(ToolOutcome::Answer(self.answer_of(call, envelope)))
    }

    /// The result of `call` from `envelope`.
    fn answer_of(&self, call: &PreparedCall, envelope: Value) -> ToolAnswer {
        let result_schema = self
            .catalogue
            .as_ref()
            .and_then(|catalogue| catalogue.command(&call.name))
            .map(|command| &command.result_schema);
        let text = mirror(
            &envelope,
            &call.name,
            result_schema,
            self.settings.text_mirror(),
        );
        let progress = call.progress_token.as_ref().and_then(|token| {
            progress_of(&envelope).map(|(done, total)| (token.clone(), done, total))
        });
        ToolAnswer {
            is_error: envelope["status"] == "failed",
            text,
            progress,
            structured: envelope,
        }
    }

    /// Follows the job of the request `id`; one more than `mcp.followed_jobs` forgets the
    /// oldest, without cancelling it, and counts it.
    fn follow(&mut self, id: Value, job: String) {
        let bound = usize::try_from(self.settings.followed_jobs()).unwrap_or(usize::MAX);
        while self.followed.len() >= bound {
            self.followed.pop_front();
            self.forgotten += 1;
        }
        self.followed.push_back((id, job));
    }

    /// A `notifications/cancelled` for the request `id`: the job it launched is cancelled
    /// (`job.cancel`) and no longer followed. Whether one was.
    pub(crate) fn cancelled(&mut self, id: &Value) -> bool {
        let Some((_, job)) = self
            .followed
            .iter()
            .position(|(followed, _)| followed == id)
            .and_then(|rank| self.followed.remove(rank))
        else {
            return false;
        };
        let args = json!({"id": job}).to_string();
        // The answer of the cancel goes nowhere: a notification is not answered.
        let _cancelled = self.host.call(&HostCall::new(CANCEL_TOOL, &args));
        true
    }
}

/// The question an elicitation puts to the person in front of the client: the plan of the
/// call and the token of its confirmation, and how to confirm it elsewhere. It confirms
/// nothing (MCP never holds the scope `approve`); the client echoes `requestState`, the
/// envelope of the refusal, and gets it back as the result.
fn elicitation(name: &str, envelope: &Value) -> Value {
    let details = &envelope["error"]["details"];
    let token = details["token"].as_str().unwrap_or_default();
    let plan = details["plan"].as_str().unwrap_or_default();
    let message = format!(
        "{name} waits for a person to confirm it. What it would do: \
         {UNTRUSTED_OPEN}{plan}{UNTRUSTED_CLOSE}. A person confirms it with `t3dd confirm \
         {token}` or at the interface; answering here confirms nothing."
    );
    json!({
        "resultType": "input_required",
        "inputRequests": {"confirmation": {
            "method": "elicitation/create",
            "params": {
                "mode": "form",
                "message": message,
                "requestedSchema": {"type": "object", "properties": {}},
            },
        }},
        "requestState": envelope.to_string(),
    })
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

/// The bytes of an answer of JSON-RPC carrying `result`, written straight from it: the
/// result, an envelope that may be large, is never copied into another value first.
pub(crate) fn answer(id: &Value, result: &Value) -> Vec<u8> {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}").into_bytes()
}

/// The bytes of an answer of JSON-RPC carrying `error`.
pub(crate) fn answer_error(id: &Value, error: &RpcError) -> Vec<u8> {
    let error = error.to_value();
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{error}}}").into_bytes()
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

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use super::*;

    thread_local! {
        /// The texts attached to the zones of the calls of this thread.
        pub(crate) static ATTACHED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// A host that answers every call with an empty envelope.
    struct One;

    impl McpHost for One {
        fn generation(&self) -> u64 {
            1
        }
        fn catalog(&self) -> Vec<u8> {
            br#"{"commands": []}"#.to_vec()
        }
        fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
            br#"{"format": "t3dd.result.v1", "status": "done", "result": {}}"#.to_vec()
        }
    }

    #[test]
    fn trace_context_reaches_profiler_zone() -> Result<(), Box<dyn std::error::Error>> {
        const PARENT: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let mut server = McpServer::new(Box::new(One), McpSettings::default());
        let params = json!({"name": "session.info", "arguments": {},
                            "_meta": {"traceparent": PARENT, "tracestate": "t3dd=1"}});
        let call = server
            .prepare(&Value::from(1), &params)
            .map_err(|error| error.message)?;
        server.run(&call).map_err(|error| error.message)?;
        assert_eq!(
            ATTACHED.with(|attached| attached.borrow().clone()),
            [PARENT.to_owned()]
        );
        Ok(())
    }
}
