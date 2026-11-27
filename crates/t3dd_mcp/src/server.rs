//! The server of the MCP surface, the code both servers share (`rmcp` and the plan B): the
//! versions of the protocol, what a request's `_meta` must carry, the answers of discovery,
//! the pages of `tools/list`, and `tools/call` through the host.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use serde_json::{Value, json};
use t3dd_base::PERMILLE;
use t3dd_command::{CALL_BY_NAME, RUN_BATCH, codes};

use crate::host::{HostCall, McpHost, TraceContext};
use crate::pages::{Catalogue, UnknownCursor};
use crate::places::Places;
use crate::result::{Bounded, ToolAnswer, mirror};
use crate::settings::{McpSettings, PagesInSession, TextMirror};
use crate::settings_inbox::{Posted, SettingsInbox};

/// The revision of MCP this server aims at: sessionless, `server/discover`, metadata in each
/// request.
pub const PROTOCOL_LATEST: &str = "2026-07-28";
/// The older revision still accepted, with its `initialize` handshake.
pub const PROTOCOL_WITH_INITIALIZE: &str = "2025-11-25";
/// Fixed (standard): the revisions of MCP this server implements, the latest first.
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

/// Fixed (standard): the code of JSON-RPC 2.0 of a malformed message (« Parse error », §5.1).
pub(crate) const PARSE_ERROR: i64 = -32700;
/// Fixed (standard): the code of JSON-RPC 2.0 of a request that is not one (« Invalid
/// Request », §5.1).
pub(crate) const INVALID_REQUEST: i64 = -32600;
/// Fixed (standard): the code of JSON-RPC 2.0 of a method this server does not serve
/// (« Method not found », §5.1).
pub(crate) const METHOD_NOT_FOUND: i64 = -32601;
/// Fixed (standard): the code of JSON-RPC 2.0 of bad parameters (« Invalid params », §5.1): an
/// unknown tool, a malformed call.
pub(crate) const INVALID_PARAMS: i64 = -32602;
/// Fixed (standard): the code of JSON-RPC 2.0 of a failure of the server itself (« Internal
/// error », §5.1).
pub(crate) const INTERNAL_ERROR: i64 = -32603;
/// Fixed (standard): the code MCP gives a revision of the protocol this server does not
/// implement, `UnsupportedProtocolVersion`: the revision 2026-07-28 of MCP renumbered it from
/// -32004 into the range -32020 to -32099 it reserves to the specification (its changelog).
pub(crate) const UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;
/// Fixed (standard): the code MCP gives a header of HTTP that says otherwise than the body,
/// `HeaderMismatch`: the revision 2026-07-28 of MCP renumbered it from -32001 into the range
/// -32020 to -32099 it reserves to the specification (its changelog).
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
    /// The generation of a catalogue the host gave unreadable, and why: not read again until
    /// the host freezes another; the last good catalogue stays, and `tools/list` says why
    /// while there is none.
    unreadable: Option<(u64, String)>,
    page_builds: u64,
    /// The calls that launched a job, oldest first: the identifier of the request and the job.
    followed: VecDeque<(Value, String)>,
    /// The followed jobs forgotten to make room, never cancelled.
    forgotten: u64,
    /// The calls of tools in flight, from their request read to their end, the one table of
    /// the three ways of serving (amendment 30, point 4).
    calls: Vec<InFlight>,
    /// The number of the next call in flight.
    next_call: u64,
    /// The places of the calls served at once (`mcp.concurrent_calls`).
    places: Arc<Places>,
    /// The inbox the host posts the new copies of `mcp.*` to.
    inbox: Arc<Posted>,
    /// The copies posted that this server has seen.
    seen_posts: u64,
    /// The pages served were made under settings that changed since (`mcp.list_ttl_ms`): made
    /// again by the next refresh, out of the lock of a server held under one, never here.
    pages_stale: bool,
}

/// A call in flight: its request, its number, and whether its client cancelled it.
/// The entry holds its flag weakly: a call dropped without its end (an exchange of HTTP
/// abandoned, a task that failed) leaves no entry behind.
struct InFlight {
    id: Value,
    number: u64,
    cancelled: Weak<AtomicBool>,
}

/// How a call in flight ended.
pub(crate) enum Completion {
    /// Its outcome, to answer.
    Answer(Result<ToolOutcome, RpcError>),
    /// Its client cancelled it: no answer is built; the job it launched, if any, to cancel.
    Cancelled(Option<String>),
}

/// The tool that cancels a job, for a `notifications/cancelled`.
const CANCEL_TOOL: &str = "job.cancel";
/// The tool that lists the confirmations waiting for a person: what the host says of a
/// confirmation a client asks about again after an elicitation.
const CONFIRMATIONS_TOOL: &str = "confirmation.list";
/// The code of a call that waits for a person.
const NEEDS_CONFIRMATION: &str = "command.needs_confirmation";
/// The name of the argument of a wait, in any command that waits on demand (`job.wait`,
/// `event.read`, and any to come): in the arguments of the command, and in the nested
/// arguments the catalogue knows (`args` of `command.call`, `steps[].args` of
/// `command.run_batch`), never in data (amendment 30, point 6).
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
    /// The command `command.call` calls by its name: the one whose result is marked, and whose
    /// confirmation is asked about again.
    inner: Option<String>,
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
    /// What the text block of its result copies (`mcp.text_mirror`), taken when its request
    /// was read: a call in flight ends with the settings it started with.
    mirror: TextMirror,
    /// Its number in the table of the calls in flight, once it is there.
    number: u64,
    /// Whether its client cancelled it, shared with the table.
    cancelled: Arc<AtomicBool>,
}

impl PreparedCall {
    /// The command really called: the one `command.call` names, or the tool itself.
    fn called(&self) -> &str {
        self.inner.as_deref().unwrap_or(&self.name)
    }

    /// Whether its client cancelled it.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Marks it cancelled by its client (the server on `rmcp`).
    #[cfg(feature = "rmcp")]
    pub(crate) fn mark_cancelled(&self) {
        self.cancelled.store(true, Ordering::Release);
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

/// Opens the zone of profiling of a call, its context of trace attached as text.
fn call_zone(trace: Option<&TraceContext>) -> t3dd_profiling::CpuZone {
    let zone = t3dd_profiling::cpu_zone!("mcp.tools_call");
    attach_trace(&zone, trace);
    zone
}

/// A zone of profiling that takes a text: the zone of a call, or what a test reads.
trait ZoneText {
    /// Attaches `text` to the zone.
    fn attach_text(&self, text: &str);
}

impl ZoneText for t3dd_profiling::CpuZone {
    fn attach_text(&self, text: &str) {
        t3dd_profiling::CpuZone::attach_text(self, text);
    }
}

/// Attaches the context of trace of a call to its zone: the `traceparent`, then the
/// `tracestate` when one was kept.
fn attach_trace(zone: &impl ZoneText, trace: Option<&TraceContext>) {
    if let Some(trace) = trace {
        zone.attach_text(trace.traceparent());
        if let Some(state) = trace.tracestate() {
            zone.attach_text(state);
        }
    }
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
/// before [`McpServer::complete`]. A call its client cancelled before it reached the host
/// never reaches it. `None` when the call of the host panicked, or did not happen.
pub(crate) fn served<P>(host: &dyn McpHost, call: &PreparedCall, place: P) -> Option<Vec<u8>> {
    let answered = (!call.is_cancelled())
        .then(|| catch_unwind(AssertUnwindSafe(|| perform(host, call))).ok())
        .flatten();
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

/// Whether `args`, at one level, ask for a wait: a positive `wait_ms`.
fn positive_wait(args: &Value) -> bool {
    args[WAIT_ARGUMENT].as_u64().is_some_and(|wait| wait > 0)
}

/// Where a command hands arguments to other commands (amendment 30, point 6): the one
/// description of that shape, read and written by the two functions below, nothing allocated.
enum Nested {
    /// It hands none.
    None,
    /// In `args` (`command.call`).
    Args,
    /// In the `args` of each of its `steps` (`command.run_batch`).
    StepArgs,
}

/// Where the command `name` hands arguments to other commands.
fn nested(name: &str) -> Nested {
    match name {
        CALL_BY_NAME => Nested::Args,
        RUN_BATCH => Nested::StepArgs,
        _ => Nested::None,
    }
}

/// Whether the arguments `args` of the command `name` ask for a wait: in its own arguments, or
/// in the nested arguments it hands to other commands; never in data.
fn asks_a_wait(name: &str, args: &Value) -> bool {
    positive_wait(args)
        || match nested(name) {
            Nested::None => false,
            Nested::Args => positive_wait(&args["args"]),
            Nested::StepArgs => args["steps"]
                .as_array()
                .is_some_and(|steps| steps.iter().any(|step| positive_wait(&step["args"]))),
        }
}

/// Sets the `wait_ms` of `args`, at one level, to 0.
fn zero_wait(args: &mut Value) {
    if let Some(wait) = args.get_mut(WAIT_ARGUMENT)
        && wait.is_number()
    {
        *wait = Value::from(0);
    }
}

/// Sets every wait of the arguments `args` of the command `name` to 0: its own, and those of
/// the nested arguments it hands to other commands; never a key of data.
fn without_waits(name: &str, args: &mut Value) {
    zero_wait(args);
    match nested(name) {
        Nested::None => {}
        Nested::Args => {
            if let Some(inner) = args.get_mut("args") {
                zero_wait(inner);
            }
        }
        Nested::StepArgs => {
            if let Some(steps) = args.get_mut("steps").and_then(Value::as_array_mut) {
                for step in steps {
                    if let Some(inner) = step.get_mut("args") {
                        zero_wait(inner);
                    }
                }
            }
        }
    }
}

/// Serves `call` without waiting: every wait it asks becomes a wait of 0 (it answers at once,
/// `running` for a job, and the agent calls again).
pub(crate) fn zero_waits(call: &mut PreparedCall) {
    if !call.waits {
        return;
    }
    if let Ok(mut args) = serde_json::from_str::<Value>(&call.args) {
        without_waits(&call.name, &mut args);
        call.args = args.to_string();
    }
    call.waits = false;
}

impl McpServer {
    /// A server that reaches the commands through `host`, under `settings`.
    pub fn new(host: Box<dyn McpHost>, settings: McpSettings) -> Self {
        let settings_calls = settings.concurrent_calls();
        Self {
            host: Arc::from(host),
            settings,
            catalogue: None,
            unreadable: None,
            page_builds: 0,
            followed: VecDeque::new(),
            forgotten: 0,
            calls: Vec::new(),
            next_call: 0,
            places: Places::new(usize::try_from(settings_calls).unwrap_or(usize::MAX)),
            inbox: Arc::default(),
            seen_posts: 0,
            pages_stale: false,
        }
    }

    /// The inbox of the settings of this server, to take before it serves (amendment 33 point
    /// 12 (a)): the host posts there the new copy of `mcp.*`, which the server applies at its
    /// next request.
    pub fn settings_inbox(&self) -> SettingsInbox {
        SettingsInbox(Arc::clone(&self.inbox))
    }

    /// At a request: one atomic word read; when a copy was posted since the last request, it
    /// is taken and applied ([`McpServer::apply_settings`]).
    pub(crate) fn take_posted(&mut self) {
        let posts = self.inbox.posts();
        if posts == self.seen_posts {
            return;
        }
        self.seen_posts = posts;
        if let Some(copy) = self.inbox.take() {
            self.apply_settings(&copy);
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

    /// Takes, of `settings` (the copy the registry of settings published), the settings
    /// `mcp.*` that change while a session stays open (docs/design/commandes.md, amendment 32
    /// point 20, amendment 33 point 11 (b)): `mcp.list_ttl_ms`, whose pages are only marked
    /// stale here, made again by the refresh of the next request (out of the lock of a server
    /// held under one), under the generation of the host then; and `mcp.text_mirror`, which the
    /// calls read after this one take. A call in flight ends with the settings it started with;
    /// every other setting keeps the value the server started with, until the next launch of
    /// the host. Nothing is made again when nothing changes.
    pub fn apply_settings(&mut self, settings: &McpSettings) {
        let applied = self.settings.with_changed_in_session(settings);
        if applied == self.settings {
            return;
        }
        let pages_change = applied.pages_in_session() != self.settings.pages_in_session();
        self.settings = applied;
        if pages_change && self.catalogue.is_some() {
            self.pages_stale = true;
        }
    }

    /// The host, for a call served out of the reading loop.
    pub(crate) fn host(&self) -> Arc<dyn McpHost> {
        Arc::clone(&self.host)
    }

    /// Reads the catalogue again when the host froze a new one, and serializes its pages.
    /// Whether the list changed for a client that saw the former one. A catalogue the host gives
    /// unreadable is not read again until another one; the last good one stays. A server held
    /// under a lock reads the catalogue out of it ([`McpServer::stale`], [`fetch`],
    /// [`McpServer::install`]).
    pub(crate) fn refresh(&mut self) -> Result<bool, RpcError> {
        let Some(generation) = self.stale_generation() else {
            return Ok(false);
        };
        let fetched = fetch(self.host.as_ref(), generation, &self.settings);
        self.install(fetched)
    }

    /// Whether the catalogue of the host is the one served (or one found unreadable): the
    /// check of every request, under the lock, without reading the catalogue (the server on
    /// `rmcp`).
    #[cfg(any(feature = "rmcp", test))]
    pub(crate) fn fresh(&self) -> bool {
        self.stale_generation().is_none()
    }

    /// The generation of the host when its catalogue is still to read ([`McpServer::stale`]),
    /// in one look; `None` when the catalogue is fresh.
    pub(crate) fn stale_generation(&self) -> Option<u64> {
        let generation = self.host.generation();
        self.stale(generation).then_some(generation)
    }

    /// Whether the catalogue of `generation` is still to read: neither the one served, nor one
    /// found unreadable; or the one served, its pages made under settings that changed since.
    pub(crate) fn stale(&self, generation: u64) -> bool {
        let seen = self
            .catalogue
            .as_ref()
            .map(|catalogue| catalogue.generation);
        let unreadable = self.unreadable.as_ref().map(|(generation, _)| *generation);
        (seen != Some(generation) || self.pages_stale) && unreadable != Some(generation)
    }

    /// Serves the catalogue `fetched`, unless one of its generation is served already, its
    /// pages under the settings of the server. Whether the list changed for a client that saw
    /// the former one: a new generation, never pages made again under new settings.
    pub(crate) fn install(&mut self, fetched: Fetched) -> Result<bool, RpcError> {
        // Read out of the lock, it may be older than the host's now, or made under settings
        // of its pages applied since: never put in place, and read again by the next request
        // (amendment 30, F6).
        if !self.stale(fetched.generation)
            || self.host.generation() != fetched.generation
            || fetched.pages != self.settings.pages_in_session()
        {
            return Ok(false);
        }
        match fetched.built {
            Ok(catalogue) => {
                let seen = self
                    .catalogue
                    .replace(catalogue)
                    .is_some_and(|former| former.generation != fetched.generation);
                self.unreadable = None;
                self.pages_stale = false;
                self.page_builds += 1;
                Ok(seen)
            }
            Err(why) => {
                let error = RpcError::new(INTERNAL_ERROR, why.clone());
                self.unreadable = Some((fetched.generation, why));
                Err(error)
            }
        }
    }

    /// The bytes of the page of `tools/list` at `cursor`: the result itself, never serialized
    /// here. While there is no catalogue, the error says why.
    pub(crate) fn tools_page(&self, cursor: Option<&str>) -> Result<Arc<[u8]>, RpcError> {
        self.catalogue
            .as_ref()
            .ok_or_else(|| match &self.unreadable {
                Some((_, why)) => RpcError::new(INTERNAL_ERROR, why.clone()),
                None => RpcError::new(INTERNAL_ERROR, "no catalogue yet"),
            })?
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
            arguments @ Value::Object(_) => (arguments.to_string(), asks_a_wait(name, arguments)),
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
        let inner = (name == CALL_BY_NAME)
            .then(|| params["arguments"]["name"].as_str().map(str::to_owned))
            .flatten();
        Ok(PreparedCall {
            id: id.clone(),
            name: name.to_owned(),
            inner,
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
            mirror: self.settings.text_mirror(),
            number: 0,
            cancelled: Arc::default(),
        })
    }

    /// The places of the calls served at once (`mcp.concurrent_calls`).
    pub(crate) fn places(&self) -> Arc<Places> {
        Arc::clone(&self.places)
    }

    /// Puts `call` in the table of the calls in flight, from its request read to its end.
    pub(crate) fn begin(&mut self, call: &mut PreparedCall) {
        self.next_call += 1;
        call.number = self.next_call;
        // The entries of calls dropped without their end go first.
        self.calls
            .retain(|in_flight| in_flight.cancelled.strong_count() > 0);
        self.calls.push(InFlight {
            id: call.id.clone(),
            number: call.number,
            cancelled: Arc::downgrade(&call.cancelled),
        });
    }

    /// How many calls are in flight.
    pub(crate) fn calls_in_flight(&self) -> usize {
        self.calls
            .iter()
            .filter(|in_flight| in_flight.cancelled.strong_count() > 0)
            .count()
    }

    /// A `notifications/cancelled` of the request `id`: the call in flight of that request is
    /// marked cancelled (the most recent, when a client reused the identifier), and ends
    /// without an answer; past its end, the job it launched, no longer followed, is given to
    /// cancel (`cancel_job`, out of any lock).
    pub(crate) fn cancel(&mut self, id: &Value) -> Option<String> {
        let marked = self
            .calls
            .iter()
            .rev()
            .filter(|call| call.id == *id)
            .find_map(|call| call.cancelled.upgrade());
        if let Some(cancelled) = marked {
            cancelled.store(true, Ordering::Release);
            // A thread that waits for a place for it leaves the line.
            self.places.wake_threads();
            return None;
        }
        self.take_followed(id)
    }

    /// Takes `call` out of the table of the calls in flight; whether its client cancelled it.
    fn end(&mut self, call: &PreparedCall) -> bool {
        if let Some(rank) = self
            .calls
            .iter()
            .position(|in_flight| in_flight.number == call.number)
        {
            self.calls.swap_remove(rank);
        }
        call.is_cancelled()
    }

    /// Ends `call`, which the host `answered` (`None` when its call failed, or did not happen):
    /// its outcome; for a call its client cancelled, no answer built, and the job this call
    /// launched alone, to cancel.
    pub(crate) fn complete(
        &mut self,
        call: &PreparedCall,
        answered: Option<Vec<u8>>,
    ) -> Completion {
        if self.end(call) {
            return Completion::Cancelled(answered.as_deref().and_then(launched_job));
        }
        Completion::Answer(match answered {
            Some(answered) => self.finish(call, &answered),
            None => Err(call_failed()),
        })
    }

    /// The outcome of `call` from the envelope the host `answered`: the job it launched
    /// followed, the elicitation of a confirmation, the result. An unknown tool, or the tool
    /// of a module the project does not take, is an error of JSON-RPC that carries the
    /// envelope.
    fn finish(&mut self, call: &PreparedCall, answered: &[u8]) -> Result<ToolOutcome, RpcError> {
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
        if let Some(job) = pending_job(&envelope) {
            self.follow(call.id.clone(), job.to_owned());
        }
        if call.elicits && code == Some(NEEDS_CONFIRMATION) {
            let details = &envelope["error"]["details"];
            return Ok(ToolOutcome::InputRequired(elicitation(
                call,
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
            .and_then(|catalogue| catalogue.command(call.called()))
            .map(|command| &command.result_schema);
        let text = mirror(&envelope, &call.name, result_schema, call.mirror);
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

/// The job `envelope` says its call launched (`pending` with its ticket).
fn pending_job(envelope: &Value) -> Option<&str> {
    (envelope["status"] == "pending")
        .then(|| envelope["job"].as_str())
        .flatten()
}

/// The job the envelope `answered` says its call launched.
fn launched_job(answered: &[u8]) -> Option<String> {
    let envelope: Value = serde_json::from_slice(answered).ok()?;
    pending_job(&envelope).map(str::to_owned)
}

/// The catalogue of one generation, read from the host and built: what a server held under a
/// lock reads out of it.
pub(crate) struct Fetched {
    generation: u64,
    /// What its pages hold of the settings that change while a session stays open.
    pages: PagesInSession,
    built: Result<Catalogue, String>,
}

/// Reads the catalogue of `generation` from `host` and builds its pages, holding nothing of the
/// server.
pub(crate) fn fetch(host: &dyn McpHost, generation: u64, settings: &McpSettings) -> Fetched {
    let _zone = t3dd_profiling::cpu_zone!("mcp.pages_build");
    let full = host.catalog();
    Fetched {
        generation,
        pages: settings.pages_in_session(),
        built: Catalogue::build(generation, &full, settings)
            .map_err(|error| format!("the catalogue of the host is unreadable: {error}")),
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
    // Found by its token; the command it names is the tool called, or the one `command.call`
    // calls (amendment 30, point 3).
    let waiting = listed["result"]["confirmations"]
        .as_array()
        .and_then(|confirmations| {
            confirmations
                .iter()
                .find(|confirmation| confirmation["token"] == asked.token.as_str())
        })
        .filter(|confirmation| {
            confirmation["command"] == call.name.as_str()
                || call
                    .inner
                    .as_deref()
                    .is_some_and(|inner| confirmation["command"] == inner)
        });
    match waiting {
        Some(confirmation) if call.latest => Ok(ToolOutcome::InputRequired(elicitation(
            call,
            &asked.token,
            confirmation["plan"].as_str().unwrap_or_default(),
        ))),
        Some(_) => Err(RpcError::new(
            INVALID_PARAMS,
            format!(
                "{} still waits for a person: `t3dd confirm {}`",
                call.called(),
                asked.token
            ),
        )),
        None => Err(RpcError::new(
            INVALID_PARAMS,
            format!(
                "no confirmation {} of {} waits: it was confirmed, refused or expired, or never \
                 given; read what the command changed",
                asked.token,
                call.called()
            ),
        )),
    }
}

/// The question an elicitation puts to the person in front of the client: the plan of the
/// call, between bounds, and the token of its confirmation, and how to confirm it elsewhere. It
/// confirms nothing (MCP never holds the scope `approve`); the client echoes `requestState`,
/// the token and the name of the tool alone, and the host says what became of it.
fn elicitation(call: &PreparedCall, token: &str, plan: &str) -> Value {
    let name = &call.name;
    let message = format!(
        "{} waits for a person to confirm it. What it would do: {}. A person confirms it \
         with `t3dd confirm {token}` or at the interface; answering here confirms nothing.",
        call.called(),
        Bounded(plan)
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

/// The scale of the progress of a job: thousandths of the whole (`progress_permille` of
/// `job.status`), the unit of the foundation, held in the 32 bits this server carries a
/// progress in. It fits 32 bits: the assertion makes the cast exact, at compile time.
const PROGRESS_SCALE: u32 = {
    assert!(PERMILLE <= u32::MAX as u64);
    PERMILLE as u32
};

/// The progress an envelope tells, at most [`PROGRESS_SCALE`]: a job just started (`pending`
/// with its ticket), or the report of a job (`job.status`, `job.wait`).
fn progress_of(envelope: &Value) -> Option<(u32, u32)> {
    if let Some(permille) = envelope["result"]["progress_permille"].as_u64() {
        let done = u32::try_from(permille).map_or(PROGRESS_SCALE, |done| done.min(PROGRESS_SCALE));
        return Some((done, PROGRESS_SCALE));
    }
    pending_job(envelope).map(|_| (0, PROGRESS_SCALE))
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

    /// A zone that keeps the texts attached to it.
    #[derive(Default)]
    struct Recorded(RefCell<Vec<String>>);

    impl ZoneText for Recorded {
        fn attach_text(&self, text: &str) {
            self.0.borrow_mut().push(text.to_owned());
        }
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
            DONE.to_vec()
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
        // What the zone of the call takes, read in the zone itself.
        let zone = Recorded::default();
        attach_trace(&zone, call.trace.as_ref());
        assert_eq!(
            zone.0.into_inner(),
            [PARENT.to_owned(), "t3dd=1".to_owned()]
        );
        Ok(())
    }

    #[test]
    fn progress_is_bounded_and_waits_are_found_at_any_depth() {
        let over = json!({"status": "done", "result": {"progress_permille": 1_200}});
        assert_eq!(progress_of(&over), Some((PROGRESS_SCALE, PROGRESS_SCALE)));
        let nested = json!({"name": "job.wait", "args": {"id": "1v1", "wait_ms": 5}});
        assert!(asks_a_wait(CALL_BY_NAME, &nested));
        assert!(!asks_a_wait(
            CALL_BY_NAME,
            &json!({"id": "1v1", "wait_ms": 0})
        ));
        let mut zeroed = nested;
        without_waits(CALL_BY_NAME, &mut zeroed);
        assert_eq!(zeroed["args"]["wait_ms"], 0);
        let batch = json!({"steps": [{"name": "job.wait", "args": {"wait_ms": 7}}]});
        assert!(asks_a_wait(RUN_BATCH, &batch));
        let mut zeroed = batch;
        without_waits(RUN_BATCH, &mut zeroed);
        assert_eq!(zeroed["steps"][0]["args"]["wait_ms"], 0);
    }

    /// A host whose catalogue the test freezes again by hand.
    struct Moving(Arc<std::sync::atomic::AtomicU64>);

    impl McpHost for Moving {
        fn generation(&self) -> u64 {
            self.0.load(Ordering::Acquire)
        }
        fn catalog(&self) -> Vec<u8> {
            br#"{"commands": []}"#.to_vec()
        }
        fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
            DONE.to_vec()
        }
    }

    #[test]
    fn an_older_catalogue_never_replaces_a_newer_one() {
        let generation = Arc::new(std::sync::atomic::AtomicU64::new(1));
        let host = Moving(Arc::clone(&generation));
        let settings = McpSettings::default();
        // A slow read of the first generation, while the host froze a second one.
        let older = fetch(&host, 1, &settings);
        generation.store(2, Ordering::Release);
        let newer = fetch(&host, 2, &settings);
        let mut server = McpServer::new(Box::new(host), settings);
        assert!(server.install(newer).is_ok());
        assert!(matches!(server.install(older), Ok(false)));
        assert_eq!(server.page_builds(), 1);
        assert!(server.fresh());
    }

    /// The envelope of a command done, as a host of the tests of the crate answers it.
    pub(crate) const DONE: &[u8] =
        br#"{"format": "t3dd.result.v1", "status": "done", "result": {}}"#;

    /// The catalogue of a host of the tests of the crate whose one command is `session.info`.
    pub(crate) const SESSION_INFO_CATALOGUE: &[u8] = br#"{"commands": [{"name": "session.info",
        "title": "session.info", "effect": "observe", "undo": "none",
        "input_schema": {"type": "object"}, "result_schema": {"type": "object"}}]}"#;

    /// A copy of `settings` that differs in the setting `name` alone, for a setting that
    /// changes in a session; an error for one this test does not know how to change yet, or
    /// a value its bounds refuse.
    fn changed_in_session(settings: &McpSettings, name: &str) -> Result<McpSettings, String> {
        let named = |setting: t3dd_settings::SettingRef| {
            setting.decl().is_some_and(|decl| decl.name == name)
        };
        if named(McpSettings::LIST_TTL_MS) {
            return settings
                .clone()
                .with_list_ttl_ms(settings.list_ttl_ms() / 2)
                .map_err(|refused| format!("{name}: {refused}"));
        }
        if named(McpSettings::TEXT_MIRROR) {
            let other = match settings.text_mirror() {
                TextMirror::Summary => TextMirror::Json,
                _ => TextMirror::Summary,
            };
            return Ok(settings.clone().with_text_mirror(other));
        }
        Err(format!("{name} changes in a session: tell this test how"))
    }

    /// Each setting its declaration says changes in a session (at the next boundary) is taken
    /// by `with_changed_in_session`, and changes what `pages_in_session` gives exactly when it
    /// changes the pages: a setting of the pages made to change in a session without
    /// `pages_in_session` fails here.
    #[test]
    fn what_the_pages_hold_of_a_session_follows_each_setting_of_a_session() -> Result<(), String> {
        let settings = McpSettings::default();
        let pages = |settings: &McpSettings| -> Result<Arc<[u8]>, String> {
            Catalogue::build(1, SESSION_INFO_CATALOGUE, settings)
                .map_err(|error| error.to_string())?
                .page(None)
                .map_err(|UnknownCursor| "the first page".to_owned())
        };
        let before = pages(&settings)?;
        let in_session = McpSettings::DECL.settings.iter().filter(|setting| {
            matches!(
                setting.takes_effect,
                t3dd_settings::TakesEffect::NextBoundary
            )
        });
        let mut seen = 0;
        for setting in in_session {
            let name = setting.name;
            let changed = changed_in_session(&settings, name)?;
            assert_ne!(
                changed, settings,
                "{name} unchanged: the test would see nothing"
            );
            assert_eq!(
                settings.with_changed_in_session(&changed),
                changed,
                "{name}"
            );
            let pages_change = pages(&changed)? != before;
            let held_change = changed.pages_in_session() != settings.pages_in_session();
            assert_eq!(held_change, pages_change, "{name}");
            seen += 1;
        }
        assert!(seen > 0, "no setting changes in a session");
        Ok(())
    }

    #[test]
    fn a_catalogue_read_while_a_setting_out_of_its_pages_changed_is_put_in_place()
    -> Result<(), crate::settings::OutOfBounds> {
        let settings = McpSettings::default();
        let host = Moving(Arc::new(std::sync::atomic::AtomicU64::new(1)));
        let read = fetch(&host, 1, &settings);
        let mut server = McpServer::new(Box::new(host), settings.clone());
        // Applied while the catalogue was read: a text mirror, which its pages do not hold.
        server.apply_settings(
            &settings
                .clone()
                .with_text_mirror(crate::settings::TextMirror::Summary),
        );
        assert!(server.install(read).is_ok());
        assert_eq!(server.page_builds(), 1);
        assert!(server.fresh());
        // Applied while the catalogue was read: a duration of life of the list, which its pages
        // hold. Never put in place.
        let read = fetch(server.host.as_ref(), 1, &settings);
        server.apply_settings(
            &settings
                .clone()
                .with_list_ttl_ms(settings.list_ttl_ms() / 2)?,
        );
        // The pages served are stale; what was read before the change is not put in place.
        assert!(!server.fresh());
        assert!(matches!(server.install(read), Ok(false)));
        assert_eq!(server.page_builds(), 1);
        assert!(!server.fresh());
        Ok(())
    }

    #[test]
    fn a_call_dropped_without_its_end_leaves_no_entry() -> Result<(), String> {
        let mut server = McpServer::new(Box::new(One), McpSettings::default());
        let params = json!({"name": "session.info", "arguments": {}});
        let mut call = server
            .prepare(&Value::from(4), &params)
            .map_err(|error| error.message)?;
        server.begin(&mut call);
        assert_eq!(server.calls_in_flight(), 1);
        // An exchange of HTTP abandoned, a task that failed: the call goes without its end.
        drop(call);
        assert_eq!(server.calls_in_flight(), 0);
        Ok(())
    }

    #[test]
    fn a_wait_ms_in_data_is_never_a_wait() {
        // A command that writes data whose value holds a field `wait_ms`.
        let data = json!({"value": {"wait_ms": 5}, "wait_ms": 3});
        assert!(asks_a_wait("setting.set", &data));
        let mut written = data;
        without_waits("setting.set", &mut written);
        assert_eq!(written["wait_ms"], 0);
        assert_eq!(written["value"]["wait_ms"], 5, "data is never rewritten");
        assert!(!asks_a_wait(
            "setting.set",
            &json!({"value": {"wait_ms": 5}})
        ));
        let wrapped = json!({"name": "setting.set", "args": {"value": {"wait_ms": 5}}});
        assert!(!asks_a_wait(CALL_BY_NAME, &wrapped));
    }
}
