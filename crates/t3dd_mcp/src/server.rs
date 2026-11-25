//! The server of the MCP surface, the code both servers share (`rmcp` and the plan B): the
//! versions of the protocol, what a request's `_meta` must carry, the answers of discovery,
//! the pages of `tools/list`, and `tools/call` through the host.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use t3dd_command::codes;

use crate::host::{HostCall, McpHost, TraceContext};
use crate::pages::{Catalogue, UnknownCursor};
use crate::result::{ToolAnswer, bounded, mirror};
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
    /// The generation of a catalogue the host gave unreadable: not read again until the host
    /// freezes another; the last good catalogue stays.
    unreadable: Option<u64>,
    page_builds: u64,
    /// The calls that launched a job, oldest first: the identifier of the request and the job.
    followed: VecDeque<(Value, String)>,
    /// The followed jobs forgotten to make room, never cancelled.
    forgotten: u64,
    /// The calls of tools that hold a place now, those waiting for a thread included.
    in_flight: Arc<AtomicUsize>,
}

/// The tool that cancels a job, for a `notifications/cancelled`.
const CANCEL_TOOL: &str = "job.cancel";
/// The tool that lists the confirmations waiting for a person: what the host says of a
/// confirmation a client asks about again after an elicitation.
const CONFIRMATIONS_TOOL: &str = "confirmation.list";
/// The code of a call that waits for a person.
const NEEDS_CONFIRMATION: &str = "command.needs_confirmation";
/// The name of the argument of a wait, in any command that waits on demand (`job.wait`,
/// `event.read`, and any to come), at any depth (`command.call` around `job.wait`).
const WAIT_ARGUMENT: &str = "wait_ms";

/// What this server keeps of a `requestState` a client echoes after an elicitation: the token
/// of the confirmation, once its name was checked against the tool called. The host says what
/// became of it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    token: String,
}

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
    /// The confirmation a client asks about again, after an elicitation.
    asked: Option<Asked>,
    /// Whether the request is of the revision `2026-07-28` (its result carries `resultType`).
    pub(crate) latest: bool,
    /// Whether its arguments ask for a wait.
    pub(crate) waits: bool,
}

/// A place among the calls served out of the reading loop: given back when dropped, whatever
/// ends the call.
pub(crate) struct CallSlot(Arc<AtomicUsize>);

impl Drop for CallSlot {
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
        #[cfg(test)]
        tests::ATTACHED.with(|attached| attached.borrow_mut().push(trace.traceparent().to_owned()));
        if let Some(state) = trace.tracestate() {
            zone.attach_text(state);
            #[cfg(test)]
            tests::ATTACHED.with(|attached| attached.borrow_mut().push(state.to_owned()));
        }
    }
    zone
}

/// Calls the host for `call`, inside the zone of the call, out of the reading loop: the
/// command, or, for a confirmation asked about again, the confirmations waiting.
pub(crate) fn perform(host: &dyn McpHost, call: &PreparedCall) -> Vec<u8> {
    let _zone = call_zone(call.trace.as_ref());
    let (name, args) = match &call.asked {
        Some(_) => (CONFIRMATIONS_TOOL, "{}"),
        None => (call.name.as_str(), call.args.as_str()),
    };
    let mut host_call = HostCall::new(name, args);
    host_call.trace = call.trace.as_ref();
    host.call(&host_call)
}

/// Calls the host for `call` out of the reading loop, then gives back `place`, its place among
/// the calls served at once, however the call ends: the one sequence every server follows
/// before [`McpServer::finish`]. `None` when the call of the host panicked: its answer is then
/// an error, never nothing.
pub(crate) fn served<P>(host: &dyn McpHost, call: &PreparedCall, place: P) -> Option<Vec<u8>> {
    let answered = catch_unwind(AssertUnwindSafe(|| perform(host, call))).ok();
    drop(place);
    answered
}

/// The error of a call the host never answered: its call panicked, or its thread failed.
pub(crate) fn call_failed() -> RpcError {
    RpcError::new(INTERNAL_ERROR, "the call of the host failed")
}

/// Cancels `job` through the host (`job.cancel`), out of the reading loop and of any lock of
/// the server; its answer goes nowhere (a notification is not answered), and a panic of the
/// host stops nothing but this cancellation.
pub(crate) fn cancel_job(host: &dyn McpHost, job: &str) {
    let args = json!({"id": job}).to_string();
    let _cancelled = catch_unwind(AssertUnwindSafe(|| {
        host.call(&HostCall::new(CANCEL_TOOL, &args))
    }));
}

/// Whether `args` ask for a wait: a positive `wait_ms`, at any depth.
fn asks_a_wait(args: &Value) -> bool {
    match args {
        Value::Object(fields) => fields.iter().any(|(name, value)| {
            (name == WAIT_ARGUMENT && value.as_u64().is_some_and(|wait| wait > 0))
                || asks_a_wait(value)
        }),
        Value::Array(items) => items.iter().any(asks_a_wait),
        _ => false,
    }
}

/// Sets every `wait_ms` of `args` to 0.
fn without_waits(args: &mut Value) {
    match args {
        Value::Object(fields) => {
            for (name, value) in fields.iter_mut() {
                if name == WAIT_ARGUMENT && value.is_number() {
                    *value = Value::from(0);
                } else {
                    without_waits(value);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(without_waits),
        _ => {}
    }
}

/// Serves `call` without waiting: every wait it asks becomes a wait of 0 (it answers at once,
/// `running` for a job, and the agent calls again).
pub(crate) fn zero_waits(call: &mut PreparedCall) {
    if !call.waits {
        return;
    }
    if let Ok(mut args) = serde_json::from_str::<Value>(&call.args) {
        without_waits(&mut args);
        call.args = args.to_string();
    }
    call.waits = false;
}

impl McpServer {
    /// A server that reaches the commands through `host`, under `settings`.
    pub fn new(host: Box<dyn McpHost>, settings: McpSettings) -> Self {
        Self {
            host: Arc::from(host),
            settings,
            catalogue: None,
            unreadable: None,
            page_builds: 0,
            followed: VecDeque::new(),
            forgotten: 0,
            in_flight: Arc::new(AtomicUsize::new(0)),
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
    /// Whether the list changed for a client that saw the former one. A catalogue the host gives
    /// unreadable is not read again until another one; the last good one stays.
    pub(crate) fn refresh(&mut self) -> Result<bool, RpcError> {
        let generation = self.host.generation();
        let seen = self
            .catalogue
            .as_ref()
            .map(|catalogue| catalogue.generation);
        if seen == Some(generation) || self.unreadable == Some(generation) {
            return Ok(false);
        }
        let _zone = t3dd_profiling::cpu_zone!("mcp.pages_build");
        let full = self.host.catalog();
        match Catalogue::build(generation, &full, &self.settings) {
            Ok(catalogue) => {
                self.catalogue = Some(catalogue);
                self.unreadable = None;
                self.page_builds += 1;
                Ok(seen.is_some())
            }
            Err(error) => {
                self.unreadable = Some(generation);
                Err(RpcError::new(
                    INTERNAL_ERROR,
                    format!("the catalogue of the host is unreadable: {error}"),
                ))
            }
        }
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

    /// Reads the parameters of `tools/call` of the request `id`, once: its revision, `name`,
    /// `arguments` and whether they wait, `_meta`, and the confirmation a client asks about
    /// again after an elicitation (a `requestState` this server did not give is refused).
    pub(crate) fn prepare(&self, id: &Value, params: &Value) -> Result<PreparedCall, RpcError> {
        let latest = request_revision(params)?;
        let name = params["name"]
            .as_str()
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "tools/call needs the name of a tool"))?;
        let (args, waits) = match &params["arguments"] {
            Value::Null => ("{}".to_owned(), false),
            arguments @ Value::Object(_) => (arguments.to_string(), asks_a_wait(arguments)),
            _ => {
                return Err(RpcError::new(
                    INVALID_PARAMS,
                    "the arguments of a tool are a JSON object",
                ));
            }
        };
        let asked = match params["requestState"].as_str() {
            None => None,
            Some(state) => Some(asked_in(state, name)?),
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
            asked,
            latest,
            waits,
        })
    }

    /// A place among the `mcp.concurrent_calls` calls served at once (the plan B's group of
    /// threads, an exchange of HTTP). Past that many, a call that waits gets none: its waits
    /// become waits of 0 and it is served at once; any other call gets a place, and waits for
    /// a thread of the group.
    pub(crate) fn admit(&self, call: &mut PreparedCall) -> Option<CallSlot> {
        let bound = usize::try_from(self.settings.concurrent_calls()).unwrap_or(usize::MAX);
        if self.in_flight.fetch_add(1, Ordering::AcqRel) >= bound && call.waits {
            self.in_flight.fetch_sub(1, Ordering::AcqRel);
            zero_waits(call);
            return None;
        }
        Some(CallSlot(Arc::clone(&self.in_flight)))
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
        let envelope: Value = serde_json::from_slice(answered)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| RpcError::new(INTERNAL_ERROR, "the host answered no envelope"))?;
        if let Some(asked) = &call.asked {
            return asked_again(call, asked, &envelope);
        }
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
            let details = &envelope["error"]["details"];
            return Ok(ToolOutcome::InputRequired(elicitation(
                &call.name,
                details["token"].as_str().unwrap_or_default(),
                details["plan"].as_str().unwrap_or_default(),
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

    /// The job the request `id` launched, no longer followed: the most recent one when a
    /// client reused the identifier. The caller cancels it (`cancel_job`), out of any lock.
    pub(crate) fn take_followed(&mut self, id: &Value) -> Option<String> {
        self.followed
            .iter()
            .rposition(|(followed, _)| followed == id)
            .and_then(|rank| self.followed.remove(rank))
            .map(|(_, job)| job)
    }
}

/// The confirmation named by `state`, a `requestState` this server gave for `name`: its
/// token; anything else is refused.
fn asked_in(state: &str, name: &str) -> Result<Asked, RpcError> {
    let refused = || {
        RpcError::new(
            INVALID_PARAMS,
            "this requestState is not one this server gave",
        )
    };
    let state: Value = serde_json::from_str(state).map_err(|_| refused())?;
    match (state["token"].as_str(), state["name"].as_str()) {
        (Some(token), Some(given)) if given == name && !token.is_empty() => Ok(Asked {
            token: token.to_owned(),
        }),
        _ => Err(refused()),
    }
}

/// What a client that asks again about a confirmation gets, from what the host says of the
/// confirmations waiting (`listed`): the same question while it waits; once it is confirmed,
/// refused, expired, or when it never was, an error that says so. Nothing the client sent is
/// answered as such.
fn asked_again(
    call: &PreparedCall,
    asked: &Asked,
    listed: &Value,
) -> Result<ToolOutcome, RpcError> {
    let waiting = listed["result"]["confirmations"]
        .as_array()
        .and_then(|confirmations| {
            confirmations.iter().find(|confirmation| {
                confirmation["token"] == asked.token.as_str()
                    && confirmation["command"] == call.name.as_str()
            })
        });
    match waiting {
        Some(confirmation) if call.latest => Ok(ToolOutcome::InputRequired(elicitation(
            &call.name,
            &asked.token,
            confirmation["plan"].as_str().unwrap_or_default(),
        ))),
        Some(_) => Err(RpcError::new(
            INVALID_PARAMS,
            format!(
                "{} still waits for a person: `t3dd confirm {}`",
                call.name, asked.token
            ),
        )),
        None => Err(RpcError::new(
            INVALID_PARAMS,
            format!(
                "no confirmation {} of {} waits: it was confirmed, refused or expired, or never \
                 given; read what the command changed",
                asked.token, call.name
            ),
        )),
    }
}

/// The question an elicitation puts to the person in front of the client: the plan of the
/// call, between bounds, and the token of its confirmation, and how to confirm it elsewhere. It
/// confirms nothing (MCP never holds the scope `approve`); the client echoes `requestState`,
/// the token and the name alone, and the host says what became of it.
fn elicitation(name: &str, token: &str, plan: &str) -> Value {
    let message = format!(
        "{name} waits for a person to confirm it. What it would do: {}. A person confirms it \
         with `t3dd confirm {token}` or at the interface; answering here confirms nothing.",
        bounded(plan)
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
        "requestState": json!({"token": token, "name": name}).to_string(),
    })
}

/// The scale of the progress of a job: thousandths (`progress_permille` of `job.status`).
const PROGRESS_SCALE: u32 = 1_000;

/// The progress an envelope tells, at most [`PROGRESS_SCALE`]: a job just started (`pending`
/// with its ticket), or the report of a job (`job.status`, `job.wait`).
fn progress_of(envelope: &Value) -> Option<(u32, u32)> {
    if let Some(permille) = envelope["result"]["progress_permille"].as_u64() {
        let done = u32::try_from(permille).map_or(PROGRESS_SCALE, |done| done.min(PROGRESS_SCALE));
        return Some((done, PROGRESS_SCALE));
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
        let server = McpServer::new(Box::new(One), McpSettings::default());
        let params = json!({"name": "session.info", "arguments": {},
                            "_meta": {"traceparent": PARENT, "tracestate": "t3dd=1"}});
        let call = server
            .prepare(&Value::from(1), &params)
            .map_err(|error| error.message)?;
        perform(server.host().as_ref(), &call);
        assert_eq!(
            ATTACHED.with(|attached| attached.borrow().clone()),
            [PARENT.to_owned(), "t3dd=1".to_owned()]
        );
        Ok(())
    }

    #[test]
    fn progress_is_bounded_and_waits_are_found_at_any_depth() {
        let over = json!({"status": "done", "result": {"progress_permille": 1_200}});
        assert_eq!(progress_of(&over), Some((PROGRESS_SCALE, PROGRESS_SCALE)));
        let nested = json!({"name": "job.wait", "args": {"id": "1v1", "wait_ms": 5}});
        assert!(asks_a_wait(&nested));
        assert!(!asks_a_wait(&json!({"id": "1v1", "wait_ms": 0})));
        let mut zeroed = nested;
        without_waits(&mut zeroed);
        assert_eq!(zeroed["args"]["wait_ms"], 0);
    }
}
