//! The server of the MCP surface, the code both servers share (`rmcp` and the plan B): the
//! versions of the protocol, what a request's `_meta` must carry, the answers of discovery,
//! the pages of `tools/list` and `resources/list`, `tools/call` and `resources/read` through the
//! host, and the subscriptions to the events.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use serde_json::{Value, json};
use t3dd_base::PERMILLE_U32;
use t3dd_command::grammar::TOOL_NAME;
use t3dd_command::{
    CALL_BY_NAME, CONFIRMATION_LIST, ClientSession, EVENT_LIST_TOPICS, EVENT_READ,
    EVENT_UNSUBSCRIBE, JOB_CANCEL, RUN_BATCH, codes,
};

use crate::host::{HostCall, McpHost, TraceContext};
use crate::pages::{Catalogue, Page, UnknownCursor};
use crate::places::Places;
use crate::result::{Bounded, ToolAnswer, mirror, take_image};
use crate::settings::{McpSettings, PagesInSession, TextMirror};
use crate::settings_inbox::{Posted, SettingsInbox};
use crate::subscriptions::{
    EVENTS_MIME_TYPE, Give, OPENED_NOW, Opening, Stream, Subscriptions, WatchPace, WatchRead,
    beyond, number_of, past_bound, read_args, topic_of,
};

/// The revision of MCP this server aims at: sessionless, `server/discover`, metadata in each
/// request.
pub const PROTOCOL_LATEST: &str = "2026-07-28";
/// The older revision still accepted, with its `initialize` handshake.
pub const PROTOCOL_WITH_INITIALIZE: &str = "2025-11-25";
/// Fixed (standard): the revisions of MCP this server implements, the latest first.
pub const PROTOCOL_VERSIONS: [&str; 2] = [PROTOCOL_LATEST, PROTOCOL_WITH_INITIALIZE];

/// The name this server gives of itself.
pub const SERVER_NAME: &str = TOOL_NAME;

/// What the server tells an agent before anything else (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2).
/// Written in the code, never from data.
pub const INSTRUCTIONS: &str = "Start with session.info, then command.search to find the \
command you need, and command.describe to read its schema. Check every effect with a read. \
A command of the class destroy, and by default any command that changes something, waits for \
a person to confirm it: its result says needs_confirmation, with the token a person approves.";

/// The key of the `_meta` of a request that names its revision of the protocol.
pub(crate) const META_PROTOCOL_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// The key of the `_meta` of a request that carries the capabilities of the client.
pub(crate) const META_CLIENT_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
/// The key of the `_meta` of a request that names the program of the client.
const META_CLIENT_INFO: &str = "io.modelcontextprotocol/clientInfo";
/// The key of the `_meta` of a result that names the server.
pub(crate) const META_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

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
/// Fixed (standard): the code MCP `2025-11-25` gives a resource it does not know (its page
/// « Resources », « Error Handling »); `2026-07-28` gives `-32602` instead.
pub(crate) const RESOURCE_NOT_FOUND: i64 = -32002;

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

/// The capabilities of this server: tools, whose list may change; the topics of events as
/// resources, which a client subscribes to, whose list may change, over a transport that
/// `streams` (standard input and output); over one that does not (HTTP), resources it lists
/// and reads only.
pub(crate) fn capabilities(streams: bool) -> Value {
    let resources = if streams {
        json!({"subscribe": true, "listChanged": true})
    } else {
        json!({})
    };
    json!({"tools": {"listChanged": true}, "resources": resources})
}

/// The error of `uri`, a resource this server does not know, at the revision of the request
/// (`latest`): `-32602` at `2026-07-28`, `-32002` at `2025-11-25`; never an empty `contents`.
pub(crate) fn unknown_resource(uri: &str, latest: bool) -> RpcError {
    let code = if latest {
        INVALID_PARAMS
    } else {
        RESOURCE_NOT_FOUND
    };
    let mut error = RpcError::new(code, "Resource not found");
    error.data = Some(json!({"uri": uri}));
    error
}

/// The error of a cursor this server did not give, or of a list before.
fn unknown_cursor(_: UnknownCursor) -> RpcError {
    RpcError::new(
        INVALID_PARAMS,
        "this cursor is not one of the current list; list again from the start",
    )
}

/// What a reading of the catalogue changed for a client that saw the former one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    /// The list of tools: a new generation, or settings that make another list.
    pub(crate) tools: bool,
    /// The list of resources: a new generation of the catalogue (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §5), whose
    /// topics a client lists again, or another size of a page.
    pub(crate) resources: bool,
}

/// What the answer of a call is made of, once the host answered it.
pub(crate) enum Reply {
    /// The result of a tool (`tools/call`).
    Tool,
    /// The contents of the resource of `topic` (`resources/read`), named `uri` as asked.
    Resource { uri: String, topic: Box<str> },
    /// Subscriptions opened (`subscriptions/listen`, `resources/subscribe`), once the first
    /// read of their topics says where they start.
    Opening(Box<Opening>),
    /// The page at `cursor` of `resources/list`, once the host listed the topics of events.
    Topics {
        cursor: Option<String>,
        generation: u64,
    },
}

/// Puts in `result` what a result whole of the revision `2026-07-28` carries: that it is
/// complete, and how long a client may keep it (`ttl_ms`), for itself alone.
fn latest_hints(result: &mut Value, ttl_ms: u64) {
    result["resultType"] = Value::from("complete");
    result["ttlMs"] = Value::from(ttl_ms);
    result["cacheScope"] = Value::from("private");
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
    /// The lists served so far: the number of the last one, which its cursors carry.
    listings: u64,
    /// The lists of resources served so far: the number of the last one.
    resource_listings: u64,
    /// What changed of the lists that the connection has not learned yet: kept, whoever read
    /// the catalogue, until a request tells it.
    unlearned: Changed,
    /// The subscriptions to the events, and their watch.
    subscriptions: Subscriptions,
    /// The calls that launched a job, oldest first.
    followed: VecDeque<Followed>,
    /// The followed jobs forgotten to make room, never cancelled.
    forgotten: u64,
    /// The calls of tools in flight, from their request read to their end, the one table of
    /// the three ways of serving (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2).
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
    /// The name the client gave itself when it opened its session; empty for none.
    client: String,
}

/// A call in flight: its request, its number, and whether its client cancelled it.
/// The entry holds its flag weakly: a call dropped without its end (an exchange of HTTP
/// abandoned, a task that failed) leaves no entry behind.
struct InFlight {
    id: Value,
    /// What tells its client from the others, over HTTP ([`HostCall::session`]).
    session: Option<ClientSession>,
    number: u64,
    cancelled: Weak<AtomicBool>,
    /// Cancelled by the loss of its connection, not by its client: no job is cancelled for it.
    lost: bool,
}

/// The job a call launched, for the cancellation of its request past its end.
struct Followed {
    id: Value,
    /// What tells its client from the others, over HTTP ([`HostCall::session`]).
    session: Option<ClientSession>,
    job: String,
}

/// How a call in flight ended.
pub(crate) enum Completion {
    /// Its outcome, to answer.
    Answer(Result<Outcome, RpcError>),
    /// Its client cancelled it: no answer is built; the job it launched, if any, to cancel.
    Cancelled(Option<String>),
}

/// The name of the argument of a wait, in any command that waits on demand (`job.wait`,
/// `event.read`, and any to come): in the arguments of the command, and in the nested
/// arguments the catalogue knows (`args` of `command.call`, `steps[].args` of
/// `command.run_batch`), never in data (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2).
const WAIT_ARGUMENT: &str = "wait_ms";
/// Fixed (format): where the arguments of `event.unsubscribe` name the subscription to end,
/// called directly, and through `command.call` (its `args`).
const UNSUBSCRIBED_AT: &str = "/subscription";
const UNSUBSCRIBED_UNDER_CALL_AT: &str = "/args/subscription";
/// Fixed (format): a number the engine never gives a subscription (it numbers them from one in
/// each registry): what an agent's end of a subscription this server holds asks instead.
const NO_SUBSCRIPTION: u64 = 0;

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
    /// The name of the program that calls; empty for none.
    client: String,
    /// What tells its client from the others, over HTTP ([`HostCall::session`]).
    pub(crate) session: Option<ClientSession>,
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
    /// What its answer is made of.
    reply: Reply,
    /// The numbering of the events when it began ([`Subscriptions::epoch`]): a read of events
    /// that ends under another one moves no watch.
    epoch: u64,
}

impl PreparedCall {
    /// The call of the host of the resources for `reply`, the command `name` with the arguments
    /// `args` (an opening makes its own reads), of the request `id` of the revision `latest`: it
    /// waits for nothing.
    fn of_resources(id: &Value, name: &str, args: String, latest: bool, reply: Reply) -> Self {
        Self {
            id: id.clone(),
            name: name.to_owned(),
            inner: None,
            args,
            trace: None,
            client: String::new(),
            session: None,
            progress_token: None,
            elicits: false,
            asked: None,
            latest,
            waits: false,
            mirror: TextMirror::None,
            number: 0,
            cancelled: Arc::default(),
            reply,
            epoch: 0,
        }
    }

    /// The call that opened subscriptions, by its number, once it ended: the answer written,
    /// its topics are watched ([`McpServer::answered`]).
    pub(crate) fn opened(&self) -> Option<u64> {
        matches!(self.reply, Reply::Opening(_)).then_some(self.number)
    }

    /// The command really called: the one `command.call` names, or the tool itself.
    fn called(&self) -> &str {
        self.inner.as_deref().unwrap_or(&self.name)
    }

    /// Its number among the calls of the server, from [`McpServer::begin`] on.
    pub(crate) fn number(&self) -> u64 {
        self.number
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

/// What a call answers: the result of a tool, or a question for the person in front of the
/// client (`input_required`, revision `2026-07-28`); for a resource or a subscription, its
/// result, or the first message of a stream.
pub(crate) enum Outcome {
    /// The result of the tool.
    Answer(ToolAnswer),
    /// An elicitation that shows the plan and the token of a confirmation, and confirms
    /// nothing.
    InputRequired(Value),
    /// A result whole: a resource read, a subscription of `resources/subscribe`.
    Result(Value),
    /// The first message of a stream (`notifications/subscriptions/acknowledged`); its answer
    /// comes at its end.
    Notice(Vec<u8>),
    /// A page of `resources/list`, as it was serialized.
    Page(Page),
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
/// command, or, for a confirmation asked about again, the confirmations waiting. What the host
/// answered, as a JSON value (`Null`: no envelope).
pub(crate) fn perform(host: &dyn McpHost, call: &PreparedCall) -> Value {
    let _zone = call_zone(call.trace.as_ref());
    if let Reply::Opening(opening) = &call.reply {
        return opening.read_first(host);
    }
    let (name, args) = match &call.asked {
        Some(_) => (CONFIRMATION_LIST, "{}"),
        None => (call.name.as_str(), call.args.as_str()),
    };
    let mut host_call = HostCall::new(name, args);
    host_call.trace = call.trace.as_ref();
    host_call.client = Some(call.client.as_str()).filter(|client| !client.is_empty());
    host_call.session = call.session.as_ref();
    host_call.cancelled = Some(&call.cancelled);
    host.call_value(&host_call)
}

/// Calls the host for `call` out of the reading loop, then gives back `place`, its place among
/// the calls served at once, however the call ends: the one sequence every server follows
/// before [`McpServer::complete`]. A call its client cancelled before it reached the host
/// never reaches it. `None` when the call of the host panicked, or did not happen.
pub(crate) fn served<P>(host: &dyn McpHost, call: &PreparedCall, place: P) -> Option<Value> {
    let answered = (!call.is_cancelled())
        .then(|| catch_unwind(AssertUnwindSafe(|| perform(host, call))).ok())
        .flatten();
    drop(place);
    answered
}

/// Makes the read that watches the events, `read`, through `host`, out of the reading loop, once
/// `pace` lets it start: what the host answered, or `None` when its call panicked, or was not
/// made (the server stops).
pub(crate) fn watch(host: &dyn McpHost, pace: &WatchPace, read: &mut WatchRead) -> Option<Value> {
    if !pace.start(read) {
        return None;
    }
    let _zone = t3dd_profiling::cpu_zone!("mcp.events_watch");
    // The topics followed whose subscription of the engine a new generation took away, first:
    // the read then finds them kept.
    catch_unwind(AssertUnwindSafe(|| {
        read.take(host);
        read.make(host)
    }))
    .ok()
}

/// Gives back to the engine the subscriptions `gives` (`event.unsubscribe`), through `host`, out
/// of the reading loop and of any lock of the server: each one of the registry of the generation
/// of the host now (one of another generation went with its registry, and its number may be
/// another's in the new one); their answers go nowhere, and a panic of the host stops nothing but
/// these.
pub(crate) fn give_back(host: &dyn McpHost, gives: &[Give]) {
    if gives.is_empty() {
        return;
    }
    let Ok(now) = catch_unwind(AssertUnwindSafe(|| host.generation())) else {
        return;
    };
    for give in gives.iter().filter(|give| give.generation == now) {
        let _given = catch_unwind(AssertUnwindSafe(|| {
            let args = json!({"subscription": give.number}).to_string();
            let _unheard = host.call(&HostCall::new(EVENT_UNSUBSCRIBE, &args));
        }));
    }
}

/// The error of a call the host never answered: its call panicked, or its thread failed.
pub(crate) fn call_failed() -> RpcError {
    RpcError::new(INTERNAL_ERROR, "the call of the host failed")
}

/// Cancels `job` through the host (`job.cancel`), for the client `session` tells, out of the reading loop and of any lock of
/// the server; its answer goes nowhere (a notification is not answered), and a panic of the
/// host stops nothing but this cancellation.
pub(crate) fn cancel_job(host: &dyn McpHost, job: &str, session: Option<&ClientSession>) {
    let args = json!({"id": job}).to_string();
    let _cancelled = catch_unwind(AssertUnwindSafe(|| {
        host.call(&HostCall {
            session,
            ..HostCall::new(JOB_CANCEL, &args)
        })
    }));
}

/// Whether `args`, at one level, ask for a wait: a positive `wait_ms`.
fn positive_wait(args: &Value) -> bool {
    args[WAIT_ARGUMENT].as_u64().is_some_and(|wait| wait > 0)
}

/// Where a command hands arguments to other commands (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): the one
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
            listings: 0,
            resource_listings: 0,
            unlearned: Changed::default(),
            subscriptions: Subscriptions::default(),
            followed: VecDeque::new(),
            forgotten: 0,
            calls: Vec::new(),
            next_call: 0,
            places: Places::new(usize::try_from(settings_calls).unwrap_or(usize::MAX)),
            inbox: Arc::default(),
            seen_posts: 0,
            pages_stale: false,
            client: String::new(),
        }
    }

    /// Says the name the client gave itself when it opened its session.
    pub(crate) fn name_client(&mut self, name: &str) {
        if self.client != name {
            name.clone_into(&mut self.client);
        }
    }

    /// The inbox of the settings of this server, to take before it serves (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): the host posts there the new copy of `mcp.*`, which the server applies at its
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

    /// How many subscriptions to the events are open: each `subscriptions/listen`, and those of
    /// `resources/subscribe` together as one. Nothing is kept of one closed.
    pub fn open_subscriptions(&self) -> usize {
        self.subscriptions.len()
    }

    /// The settings of the server.
    pub fn settings(&self) -> &McpSettings {
        &self.settings
    }

    /// Takes, of `settings` (the copy the registry of settings published), the settings
    /// `mcp.*` that change while a session stays open (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/013-commandes-reglages.md, §9.4 and §3.12.2): those of the pages (`mcp.exposure`,
    /// `mcp.pinned`, `mcp.domains`, `mcp.list_page_size`, `mcp.list_ttl_ms`), whose pages are
    /// only marked stale here, made again by the refresh of the next request (out of the lock of
    /// a server held under one), under the generation of the host then: a list made under
    /// another exposure, pinned list, domains or size of a page is a new list, its cursors of a
    /// new number, told changed by the next request (on the connection at `2025-11-25`, on a
    /// stream that asked it at `2026-07-28`); `mcp.text_mirror`, which the calls
    /// read after this one take; and those of the events, which the next read and the next
    /// subscription take. A call in flight ends with the settings it started with; every other
    /// setting keeps the value the server started with, until the next launch of the host.
    /// Nothing is made again when nothing changes.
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

    /// Reads the catalogue again when the host froze a new one, or the settings of its pages
    /// changed, and serializes its pages ([`McpServer::keep_fresh`]): for a request, which
    /// tells its client what changed since it last learned it ([`McpServer::take_unlearned`]),
    /// whoever read the catalogue that changed it.
    pub(crate) fn refresh(&mut self) -> Result<Changed, RpcError> {
        self.keep_fresh()?;
        Ok(self.take_unlearned())
    }

    /// Reads the catalogue again when the host froze a new one, or the settings of its pages
    /// changed, and serializes its pages; what changed is kept until a request tells it. A
    /// catalogue the host gives unreadable is not read again until another one; the last good
    /// one stays. A server held under a lock reads the catalogue out of it
    /// ([`McpServer::to_read`], [`fetch`], [`McpServer::install`]).
    pub(crate) fn keep_fresh(&mut self) -> Result<(), RpcError> {
        let Some(to_read) = self.to_read() else {
            return Ok(());
        };
        let fetched = fetch(self.host.as_ref(), to_read, &self.settings);
        self.install(fetched)
    }

    /// What changed of the lists since the connection last learned it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §5
    /// (c)), now told: a request of `2025-11-25` tells it on the connection; at `2026-07-28`, the
    /// streams that asked it are told by their own way.
    pub(crate) fn take_unlearned(&mut self) -> Changed {
        std::mem::take(&mut self.unlearned)
    }

    /// Whether the catalogue of the host is the one served (or one found unreadable): the
    /// check of every request, under the lock, without reading the catalogue (the server on
    /// `rmcp`).
    #[cfg(any(feature = "rmcp", test))]
    pub(crate) fn fresh(&self) -> bool {
        self.to_read().is_none()
    }

    /// The catalogue still to read ([`McpServer::stale`]), in one look at the generation of the
    /// host: that generation, and the number of the list its pages make; `None` when the
    /// catalogue is fresh.
    pub(crate) fn to_read(&self) -> Option<ToRead> {
        let generation = self.host.generation();
        self.stale(generation).then(|| ToRead {
            generation,
            listing: self.listing_of(generation),
        })
    }

    /// The number of the list the pages of `generation` make under the settings of the server:
    /// that of the list served when it is the same, a new one otherwise.
    fn listing_of(&self, generation: u64) -> u64 {
        match &self.catalogue {
            Some(served)
                if served.generation == generation && served.held.listing.is_of(&self.settings) =>
            {
                served.listing
            }
            _ => self.listings + 1,
        }
    }

    /// Whether the catalogue of `generation` is still to read: neither the one served, nor one
    /// found unreadable; or the one served, its pages made under settings that changed since.
    fn stale(&self, generation: u64) -> bool {
        let seen = self
            .catalogue
            .as_ref()
            .map(|catalogue| catalogue.generation);
        let unreadable = self.unreadable.as_ref().map(|(generation, _)| *generation);
        (seen != Some(generation) || self.pages_stale) && unreadable != Some(generation)
    }

    /// Serves the catalogue `fetched`, unless one of its generation is served already, its
    /// pages under the settings of the server. What changed for a client that saw the former
    /// one is kept until a request tells it ([`McpServer::take_unlearned`]): the list of tools
    /// when its number changed (a new generation, or new settings of the list: never pages made
    /// again under a new freshness alone), the list of resources when its own did (a new
    /// generation, or another size of a page); each stream that asked it is told.
    pub(crate) fn install(&mut self, fetched: Fetched) -> Result<(), RpcError> {
        // Read out of the lock, it may be older than the host's now, or made under settings
        // of its pages applied since: never put in place, and read again by the next request
        // (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2, F6).
        if !self.stale(fetched.generation)
            || self.host.generation() != fetched.generation
            || !fetched.pages.are_of(&self.settings)
            || fetched.listing != self.listing_of(fetched.generation)
        {
            return Ok(());
        }
        match fetched.built {
            Ok(mut catalogue) => {
                self.listings = self.listings.max(catalogue.listing);
                let former = self.catalogue.as_mut();
                let generation = former.as_ref().map(|former| former.generation);
                let tools = former
                    .as_ref()
                    .is_some_and(|former| former.listing != catalogue.listing);
                let fresh = self.resource_listings + 1;
                let resources = catalogue.follow(former, fresh) && generation.is_some();
                self.resource_listings = self.resource_listings.max(catalogue.resource_listing());
                if generation.is_some_and(|generation| generation != catalogue.generation) {
                    self.subscriptions.generation_changed();
                }
                self.subscriptions.seen(catalogue.generation);
                self.catalogue = Some(catalogue);
                self.unreadable = None;
                self.pages_stale = false;
                self.page_builds += 1;
                self.unlearned.tools |= tools;
                self.unlearned.resources |= resources;
                self.subscriptions.lists_changed(tools, resources);
                Ok(())
            }
            Err(why) => {
                let error = RpcError::new(INTERNAL_ERROR, why.clone());
                self.unreadable = Some((fetched.generation, why));
                Err(error)
            }
        }
    }

    /// The bytes of the page of `tools/list` at `cursor`: the result itself, never serialized
    /// here. While there is no catalogue, the error says why; a cursor of a list before is
    /// refused, never answered by a page of another list.
    pub(crate) fn tools_page(&self, cursor: Option<&str>) -> Result<Page, RpcError> {
        self.served()?.tools_page(cursor).map_err(unknown_cursor)
    }

    /// The catalogue served; while there is none, the error says why.
    fn served(&self) -> Result<&Catalogue, RpcError> {
        self.catalogue
            .as_ref()
            .ok_or_else(|| match &self.unreadable {
                Some((_, why)) => RpcError::new(INTERNAL_ERROR, why.clone()),
                None => RpcError::new(INTERNAL_ERROR, "no catalogue yet"),
            })
    }

    /// The result of `server/discover`, over a transport that `streams` or not.
    pub(crate) fn discover(&self, streams: bool) -> Value {
        let mut result = json!({
            "supportedVersions": PROTOCOL_VERSIONS,
            "capabilities": capabilities(streams),
            "instructions": INSTRUCTIONS,
            "_meta": {META_SERVER_INFO: server_info()},
        });
        latest_hints(&mut result, self.settings.list_ttl_ms());
        result
    }

    /// The result of `initialize` for a client that asks `requested`, over a transport that
    /// `streams` or not: the revision it asks when this server implements it with a handshake,
    /// the latest such otherwise.
    pub(crate) fn initialize(requested: &str, streams: bool) -> Value {
        let version = if requested == PROTOCOL_WITH_INITIALIZE {
            requested
        } else {
            PROTOCOL_WITH_INITIALIZE
        };
        json!({
            "protocolVersion": version,
            "capabilities": capabilities(streams),
            "serverInfo": server_info(),
            "instructions": INSTRUCTIONS,
        })
    }

    /// The result of `resources/templates/list` to a request of the revision `latest`: none,
    /// every topic is a resource of its own.
    pub(crate) fn resource_templates(&self, latest: bool) -> Value {
        let mut result = json!({"resourceTemplates": []});
        if latest {
            latest_hints(&mut result, self.settings.list_ttl_ms());
        }
        result
    }

    /// Reads the parameters of `resources/read` of the request `id`: the read of its topic
    /// through the host, its newest events, or those after the number its URI names (`?after=`,
    /// docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §5). A resource that is no topic is refused by the code of the revision
    /// of the request, as is a topic the host does not know, once it said so.
    pub(crate) fn prepare_read(
        &self,
        id: &Value,
        params: &Value,
    ) -> Result<PreparedCall, RpcError> {
        let latest = request_revision(params)?;
        let uri = params["uri"]
            .as_str()
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "resources/read needs a uri"))?;
        let (topic, after) = topic_of(uri).ok_or_else(|| unknown_resource(uri, latest))?;
        let args = read_args(topic, after);
        let reply = Reply::Resource {
            uri: uri.to_owned(),
            topic: Box::from(topic),
        };
        Ok(PreparedCall::of_resources(
            id, EVENT_READ, args, latest, reply,
        ))
    }

    /// `resources/list` of the request `id`: its page now, once the topics of the catalogue
    /// served were listed; otherwise the listing of the topics to make through the host first.
    pub(crate) fn prepare_resources_list(
        &self,
        id: &Value,
        params: &Value,
    ) -> Result<Opened, RpcError> {
        let latest = request_revision(params)?;
        let cursor = params["cursor"].as_str();
        let served = self.served()?;
        if let Some(page) = served.resources_page(cursor).map_err(unknown_cursor)? {
            return Ok(Opened::Now(Outcome::Page(page)));
        }
        let call = PreparedCall::of_resources(
            id,
            EVENT_LIST_TOPICS,
            String::from("{}"),
            latest,
            Reply::Topics {
                cursor: cursor.map(str::to_owned),
                generation: served.generation,
            },
        );
        Ok(Opened::Read(Box::new(call)))
    }

    /// `subscriptions/listen` of the request `id` (revision `2026-07-28`): the subscription it
    /// opens, the first read of its topics to make through the host (their level); or, when it names
    /// no topic, opened now, its acknowledgment given. A resource that is no topic, or a topic
    /// the host does not know, is left out of what is accepted; more than
    /// `mcp.subscription_uris` are refused.
    pub(crate) fn prepare_listen(
        &mut self,
        id: &Value,
        params: &Value,
    ) -> Result<Opened, RpcError> {
        if !request_revision(params)? {
            return Err(RpcError::new(
                METHOD_NOT_FOUND,
                "subscriptions/listen is of the revision 2026-07-28; at 2025-11-25, \
                 resources/subscribe",
            ));
        }
        let listed = || RpcError::new(INVALID_PARAMS, "resourceSubscriptions is a list of URIs");
        let filter = params["notifications"].as_object().ok_or_else(|| {
            RpcError::new(
                INVALID_PARAMS,
                "subscriptions/listen needs its notifications",
            )
        })?;
        let asked = match filter.get("resourceSubscriptions") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(uris)) => uris
                .iter()
                .map(Value::as_str)
                .collect::<Option<Vec<&str>>>()
                .ok_or_else(listed)?,
            Some(_) => return Err(listed()),
        };
        let most = self.settings.subscription_uris();
        if beyond(asked.len(), most) {
            return Err(past_bound(McpSettings::SUBSCRIPTION_URIS, most));
        }
        let mut uris: Vec<(String, Box<str>)> = Vec::new();
        for uri in asked {
            if let Some((topic, None)) = topic_of(uri)
                && !uris.iter().any(|(kept, _)| kept == uri)
            {
                uris.push((uri.to_owned(), Box::from(topic)));
            }
        }
        let asks = |key: &str| filter.get(key) == Some(&Value::Bool(true));
        let opening = Opening {
            stream: Stream::Listen(id.clone()),
            uris,
            resources_list_changed: asks("resourcesListChanged"),
            tools_list_changed: asks("toolsListChanged"),
            key: 0,
            takes: Vec::new(),
        };
        self.opening(id, opening, true)
    }

    /// `resources/subscribe` of the request `id` (revision `2025-11-25`): the subscription it
    /// opens, the first read of its topic to make through the host; answered now when it is
    /// open already (a second subscription changes nothing).
    pub(crate) fn prepare_subscribe(
        &mut self,
        id: &Value,
        params: &Value,
    ) -> Result<Opened, RpcError> {
        let uri = subscribed_uri(params, "resources/subscribe")?;
        let (topic, _) = topic_of(uri)
            .filter(|(_, after)| after.is_none())
            .ok_or_else(|| unknown_resource(uri, false))?;
        if self.subscriptions.has_subscribed(uri) {
            return Ok(Opened::Now(Outcome::Result(json!({}))));
        }
        let opening = Opening {
            stream: Stream::Subscribed,
            uris: vec![(uri.to_owned(), Box::from(topic))],
            resources_list_changed: false,
            tools_list_changed: false,
            key: 0,
            takes: Vec::new(),
        };
        let opened = self.opening(id, opening, false)?;
        if let Opened::Read(_) = opened {
            self.subscriptions.subscribing(uri);
        }
        Ok(opened)
    }

    /// The opening `opening` of the request `id`: the first read of its topics, which takes
    /// first the subscriptions of the engine of those the server holds none for (its topics
    /// held for it until it ends, [`McpServer::complete`]); or, when it names none, opened now,
    /// its acknowledgment among the answers of that request ([`McpServer::handed_now`]).
    fn opening(
        &mut self,
        id: &Value,
        mut opening: Opening,
        latest: bool,
    ) -> Result<Opened, RpcError> {
        if opening.uris.is_empty() {
            let notice = self
                .subscriptions
                .open(&opening, OPENED_NOW, &[], &self.settings)?;
            return Ok(Opened::Now(opened_outcome(notice)));
        }
        (opening.key, opening.takes) = self.subscriptions.opening(&opening.uris);
        Ok(Opened::Read(Box::new(PreparedCall::of_resources(
            id,
            EVENT_READ,
            String::new(),
            latest,
            Reply::Opening(Box::new(opening)),
        ))))
    }

    /// `resources/unsubscribe` (revision `2025-11-25`): the subscription to its resource ends,
    /// nothing kept of it, and one whose first read is out is not opened; a resource not
    /// subscribed to is answered alike.
    pub(crate) fn unsubscribe(&mut self, params: &Value) -> Result<Value, RpcError> {
        let uri = subscribed_uri(params, "resources/unsubscribe")?;
        self.subscriptions.unsubscribe(uri);
        Ok(json!({}))
    }

    /// The answer of the call `number`, which opened subscriptions, is written: their topics
    /// are watched from now on, its stream acknowledged first.
    pub(crate) fn answered(&mut self, number: u64) {
        self.subscriptions.answered(number);
    }

    /// The answers of a request are handed to the writer: a stream it opened at once is
    /// acknowledged, and told the changes of a list after.
    pub(crate) fn handed_now(&mut self) {
        self.subscriptions.answered(OPENED_NOW);
    }

    /// Whether the topics watched changed since this was last asked (a subscription answered, a
    /// topic told read again): the read that watches, waiting for its period, is to be woken.
    pub(crate) fn take_woken(&mut self) -> bool {
        self.subscriptions.take_woken()
    }

    /// Whether a change of a list waits to be told to a stream acknowledged.
    #[cfg(feature = "rmcp")]
    pub(crate) fn has_notices(&self) -> bool {
        self.subscriptions.has_notices()
    }

    /// The server closes: each stream is answered `complete`, nothing kept of any subscription;
    /// every subscription of the engine it held is to give back ([`McpServer::take_gives`]).
    pub(crate) fn close_subscriptions(&mut self, out: &mut Vec<Vec<u8>>) {
        self.subscriptions.close(out);
    }

    /// The subscriptions of the engine to give back now ([`give_back`], out of the loop and of
    /// any lock): those no subscription of a client names any more.
    pub(crate) fn take_gives(&mut self) -> Vec<Give> {
        self.subscriptions.take_gives()
    }

    /// The subscriptions of the engine to give back now ([`McpServer::take_gives`]), with the
    /// host to give them to, out of the lock: `None` when there is none.
    #[cfg(feature = "rmcp")]
    pub(crate) fn due_gives(&mut self) -> Option<(Vec<Give>, Arc<dyn McpHost>)> {
        let gives = self.take_gives();
        (!gives.is_empty()).then(|| (gives, self.host()))
    }

    /// Keeps what the takes of the read that watches, `read`, brought, as soon as its call of
    /// the host ended, on the thread that made it: kept even when the task that waits for the
    /// read is gone with its connection.
    #[cfg(feature = "rmcp")]
    pub(crate) fn settle(&mut self, read: &mut WatchRead) {
        self.subscriptions.settle(read);
    }

    /// The read that watches the events of the open subscriptions, when there is one to make
    /// ([`Subscriptions::next_watch`]): its period is `mcp.event_watch_ms`.
    pub(crate) fn next_watch(&mut self) -> Option<WatchRead> {
        let period = Duration::from_millis(u64::from(self.settings.event_watch_ms()));
        self.subscriptions.next_watch(period)
    }

    /// Whether a read that watches is out of the loop.
    pub(crate) fn watching(&self) -> bool {
        self.subscriptions.watching()
    }

    /// What the host answered to the read that watches, `read`: the notifications it makes, in
    /// `out`.
    pub(crate) fn watched(
        &mut self,
        read: &mut WatchRead,
        answered: Option<&Value>,
        out: &mut Vec<Vec<u8>>,
    ) {
        self.subscriptions.watched(read, answered, out);
    }

    /// The read that watches was lost on its way (its task failed): the next one is paced.
    #[cfg(feature = "rmcp")]
    pub(crate) fn watch_lost(&mut self) {
        self.subscriptions.lost();
    }

    /// The changes of a list still to tell to the streams that asked them, in `out`.
    pub(crate) fn take_notices(&mut self, out: &mut Vec<Vec<u8>>) {
        self.subscriptions.take_notices(out);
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
        let args = self.not_from_under(name, inner.as_deref(), &params["arguments"], args);
        Ok(PreparedCall {
            id: id.clone(),
            name: name.to_owned(),
            inner,
            args,
            trace: meta["traceparent"]
                .as_str()
                .and_then(|parent| TraceContext::parse(parent, meta["tracestate"].as_str())),
            // Said by each request of the latest revision, by the opening of an older session.
            client: meta[META_CLIENT_INFO]["name"]
                .as_str()
                .unwrap_or(&self.client)
                .to_owned(),
            session: None,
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
            reply: Reply::Tool,
            epoch: 0,
        })
    }

    /// The arguments `args` (written of `arguments`) of the tool `name`, which calls `inner`
    /// through `command.call`: the same, unless they end a subscription of the engine this
    /// server holds for its clients (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2). The agent and the server share
    /// one connection to the engine, whose numbers the engine cannot tell apart: such a call
    /// asks the end of [`NO_SUBSCRIPTION`] instead, which the engine answers as it answers any
    /// number unknown to the connection (`command.not_found`), never giving back the
    /// subscription the resources of a client rely on (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2). One look among
    /// the subscriptions held, in the registry of the generation of the host now, for
    /// `event.unsubscribe` alone.
    fn not_from_under(
        &self,
        name: &str,
        inner: Option<&str>,
        arguments: &Value,
        args: String,
    ) -> String {
        let at = match (name, inner) {
            (EVENT_UNSUBSCRIBE, _) => UNSUBSCRIBED_AT,
            (CALL_BY_NAME, Some(EVENT_UNSUBSCRIBE)) => UNSUBSCRIBED_UNDER_CALL_AT,
            _ => return args,
        };
        let held = arguments
            .pointer(at)
            .and_then(Value::as_u64)
            .is_some_and(|number| {
                // The generation of the host now: the one the server knows may lag behind it.
                self.subscriptions
                    .holds_number(number, self.host.generation())
            });
        if !held {
            return args;
        }
        let mut masked = arguments.clone();
        if let Some(number) = masked.pointer_mut(at) {
            *number = Value::from(NO_SUBSCRIPTION);
        }
        masked.to_string()
    }

    /// The places of the calls served at once (`mcp.concurrent_calls`).
    pub(crate) fn places(&self) -> Arc<Places> {
        Arc::clone(&self.places)
    }

    /// Puts `call` in the table of the calls in flight, from its request read to its end.
    pub(crate) fn begin(&mut self, call: &mut PreparedCall) {
        self.next_call += 1;
        call.number = self.next_call;
        call.epoch = self.subscriptions.epoch();
        // The entries of calls dropped without their end go first.
        self.calls
            .retain(|in_flight| in_flight.cancelled.strong_count() > 0);
        self.calls.push(InFlight {
            id: call.id.clone(),
            session: call.session.clone(),
            number: call.number,
            cancelled: Arc::downgrade(&call.cancelled),
            lost: false,
        });
    }

    /// Says that `call`, in flight, is of the client `session` tells: that client alone cancels it.
    pub(crate) fn told_by(&mut self, call: &mut PreparedCall, session: Option<&ClientSession>) {
        call.session = session.cloned();
        if let Some(in_flight) = self
            .calls
            .iter_mut()
            .find(|held| held.number == call.number)
        {
            in_flight.session = session.cloned();
        }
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
    /// without an answer; else the stream of that request ends, nothing kept of it; past its
    /// end, the job a call launched, no longer followed, is given to cancel (`cancel_job`, out
    /// of any lock). The requests of the client `session` tells alone: two clients of HTTP may number
    /// theirs alike.
    pub(crate) fn cancel(&mut self, id: &Value, session: Option<&ClientSession>) -> Option<String> {
        let marked = self
            .calls
            .iter()
            .rev()
            .filter(|call| call.id == *id && call.session.as_ref() == session)
            .find_map(|call| call.cancelled.upgrade());
        if let Some(cancelled) = marked {
            cancelled.store(true, Ordering::Release);
            // A thread or a task that waits for a place for it leaves the line; a host that
            // holds it lets it go.
            self.places.wake_waiters();
            self.host.call_cancelled(&cancelled);
            return None;
        }
        if self.subscriptions.end(id) {
            return None;
        }
        self.take_followed(id, session)
    }

    /// The connection ended without its own end (its input or its output failed): every call
    /// in flight is cancelled, so that none keeps a place or a thread for an answer no one
    /// reads. A call its client had not cancelled already is marked lost, and the host told:
    /// its job, if it launched one, is not cancelled, since only a cancellation the client sent
    /// cancels a job. One already cancelled keeps that cancellation, its job with it, and the
    /// mark it had; the host is not told again (it was told by the cancellation, or the call
    /// never passed the gate).
    pub(crate) fn cancel_every_call(&mut self) {
        self.lose(|_| true);
    }

    /// The connection of the call `number` alone ended, each call having its own (HTTP): lost as by
    /// [`Self::cancel_every_call`].
    pub(crate) fn lose_call(&mut self, number: u64) {
        self.lose(|in_flight| in_flight.number == number);
    }

    /// Marks lost the calls in flight `which` names, unless their client cancelled them, and tells
    /// the host.
    fn lose(&mut self, which: impl Fn(&InFlight) -> bool) {
        let mut any = false;
        for in_flight in self.calls.iter_mut().filter(|call| which(call)) {
            if let Some(cancelled) = in_flight.cancelled.upgrade()
                && !cancelled.swap(true, Ordering::AcqRel)
            {
                in_flight.lost = true;
                self.host.call_cancelled(&cancelled);
                any = true;
            }
        }
        if any {
            self.places.wake_waiters();
        }
    }

    /// Takes `call` out of the table of the calls in flight: whether it was cancelled, and
    /// whether by the loss of its connection rather than by its client.
    fn end(&mut self, call: &PreparedCall) -> (bool, bool) {
        let lost = self
            .calls
            .iter()
            .position(|in_flight| in_flight.number == call.number)
            .is_some_and(|rank| self.calls.swap_remove(rank).lost);
        (call.is_cancelled(), lost)
    }

    /// Ends `call`, which the host `answered` (`None` when its call failed, or did not happen):
    /// its outcome; for a call its client cancelled, no answer built, and the job this call
    /// launched alone, to cancel (none for a call its connection lost:
    /// [`Self::cancel_every_call`]).
    pub(crate) fn complete(&mut self, call: &PreparedCall, answered: Option<Value>) -> Completion {
        let opening = match &call.reply {
            Reply::Opening(opening) => Some(opening),
            _ => None,
        };
        // A `resources/subscribe` withdrawn while its first read was out opens nothing.
        let withdrawn = opening.is_some_and(|opening| {
            opening.stream == Stream::Subscribed
                && opening
                    .uris
                    .first()
                    .is_some_and(|(uri, _)| self.subscriptions.withdrawn(uri))
        });
        // What an opening took in the engine is kept, however it ends: given back once it ended
        // when nothing names its topic; the refusal of the engine at a bound refuses it.
        let refused = opening.and(answered.as_ref()).and_then(|answered| {
            self.subscriptions
                .adopt(answered["taken"].as_array().map_or(&[], Vec::as_slice))
        });
        let (cancelled, lost) = self.end(call);
        let completion = if cancelled {
            Completion::Cancelled(
                answered
                    .as_ref()
                    .filter(|_| !lost)
                    .and_then(pending_job)
                    .map(str::to_owned),
            )
        } else if let Some(refused) = refused {
            Completion::Answer(Err(refused))
        } else {
            Completion::Answer(match answered {
                Some(answered) => self.finish(call, answered, withdrawn),
                None => Err(call_failed()),
            })
        };
        if let Some(opening) = opening {
            self.subscriptions.opened(opening.key);
        }
        completion
    }

    /// The outcome of `call` from what the host `answered`: for a tool, the job it launched
    /// followed, the elicitation of a confirmation, the result (an unknown tool, or the tool of
    /// a module the project does not take, is an error of JSON-RPC that carries the envelope);
    /// for a resource, its contents; for the opening of subscriptions, the subscriptions open;
    /// for the topics listed, the page of `resources/list`.
    /// A `resources/subscribe` `withdrawn` while its first read was out opens nothing, its
    /// refusal answered all the same.
    fn finish(
        &mut self,
        call: &PreparedCall,
        answered: Value,
        withdrawn: bool,
    ) -> Result<Outcome, RpcError> {
        match &call.reply {
            Reply::Opening(opening) => {
                let envelopes = answered["levels"].as_array().ok_or_else(no_envelope)?;
                self.finish_opening(call, opening, envelopes, withdrawn)
            }
            _ if !answered.is_object() => Err(no_envelope()),
            Reply::Tool => self.finish_tool(call, answered),
            Reply::Resource { uri, topic } => self.finish_read(call, uri, topic, &answered),
            Reply::Topics { cursor, generation } => {
                self.finish_topics(cursor.as_deref(), *generation, &answered)
            }
        }
    }

    /// The page at `cursor` of `resources/list`, from the topics of events the host listed
    /// (`listed`, the envelope of `event.list_topics`) for the catalogue of `generation`: its
    /// pages made once, and kept with that catalogue. A catalogue frozen again meanwhile is
    /// listed again by the client.
    fn finish_topics(
        &mut self,
        cursor: Option<&str>,
        generation: u64,
        listed: &Value,
    ) -> Result<Outcome, RpcError> {
        if listed["status"] != "done" {
            return Err(unreadable_events(listed.clone()));
        }
        let catalogue = match self.catalogue.as_mut() {
            Some(catalogue) if catalogue.generation == generation => catalogue,
            _ => {
                return Err(RpcError::new(
                    INVALID_PARAMS,
                    "the catalogue changed while its topics were listed; list again",
                ));
            }
        };
        catalogue.list_topics(listed, &self.settings);
        catalogue
            .resources_page(cursor)
            .map_err(unknown_cursor)?
            .map(Outcome::Page)
            .ok_or_else(|| unknown_cursor(UnknownCursor))
    }

    /// The subscriptions `opening` opens, by `call`, from the envelopes of the first read of
    /// its topics (`envelopes`: one for all, or, when the host refused it, one for each): the
    /// level each says, what its topics hold being no news; a topic the host does not know is
    /// left out of a stream, and refused to `resources/subscribe`, by the code of its revision.
    /// Read before a new generation, under the numbering before, it starts from the start.
    fn finish_opening(
        &mut self,
        call: &PreparedCall,
        opening: &Opening,
        envelopes: &[Value],
        withdrawn: bool,
    ) -> Result<Outcome, RpcError> {
        let renumbered = call.epoch != self.subscriptions.epoch();
        let lasts: Vec<Option<u64>> = envelopes
            .iter()
            .map(|envelope| {
                (envelope["status"] == "done")
                    .then(|| number_of(&envelope["result"]["last"]))
                    .flatten()
                    .map(|last| if renumbered { 0 } else { last })
            })
            .collect();
        if opening.stream == Stream::Subscribed
            && let (Some(envelope), Some((uri, _))) = (envelopes.first(), opening.uris.first())
            && envelope["status"] != "done"
        {
            return Err(refused_read(envelope, uri, false));
        }
        if withdrawn {
            return Ok(opened_outcome(None));
        }
        let notice = self
            .subscriptions
            .open(opening, call.number, &lasts, &self.settings)?;
        Ok(opened_outcome(notice))
    }

    /// The contents of the resource `uri` of `topic`, read by `call`, from `envelope`: the
    /// page of `event.read` as JSON; the subscriptions of the topic watch it again after the
    /// last event the client read: the level of the topic for a read of its newest, the last
    /// event of the page for one after a number (never the number asked, which may pass the
    /// level); none when it was read before a new generation, under the numbering before. A
    /// topic the host no longer knows is a resource unknown.
    fn finish_read(
        &mut self,
        call: &PreparedCall,
        uri: &str,
        topic: &str,
        envelope: &Value,
    ) -> Result<Outcome, RpcError> {
        if envelope["status"] != "done" {
            return Err(refused_read(envelope, uri, call.latest));
        }
        let page = &envelope["result"];
        let read_up_to = match topic_of(uri) {
            Some((_, Some(_))) => page["events"]
                .as_array()
                .and_then(|events| events.last())
                .and_then(|event| number_of(&event["seq"])),
            _ => number_of(&page["last"]),
        };
        if call.epoch == self.subscriptions.epoch() {
            self.subscriptions
                .read(topic, read_up_to.unwrap_or_default());
        }
        let mut result = json!({"contents": [{"uri": uri, "mimeType": EVENTS_MIME_TYPE,
                                              "text": page.to_string()}]});
        if call.latest {
            latest_hints(&mut result, self.settings.event_read_ttl_ms());
        }
        Ok(Outcome::Result(result))
    }

    /// The outcome of the call of a tool `call` from its `envelope`.
    fn finish_tool(&mut self, call: &PreparedCall, envelope: Value) -> Result<Outcome, RpcError> {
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
            self.follow(Followed {
                id: call.id.clone(),
                session: call.session.clone(),
                job: job.to_owned(),
            });
        }
        if call.elicits && code == Some(codes::NEEDS_CONFIRMATION.as_str()) {
            let details = &envelope["error"]["details"];
            return Ok(Outcome::InputRequired(elicitation(
                call,
                details["token"].as_str().unwrap_or_default(),
                details["plan"].as_str().unwrap_or_default(),
            )));
        }
        Ok(Outcome::Answer(self.answer_of(call, envelope)))
    }

    /// The result of `call` from `envelope`.
    fn answer_of(&self, call: &PreparedCall, mut envelope: Value) -> ToolAnswer {
        let image = take_image(&mut envelope).map(Box::new);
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
            image,
            progress,
            structured: envelope,
        }
    }

    /// Follows `launched`, the job of a request; one more than `mcp.followed_jobs` forgets the
    /// oldest, without cancelling it, and counts it.
    fn follow(&mut self, launched: Followed) {
        let bound = usize::try_from(self.settings.followed_jobs()).unwrap_or(usize::MAX);
        while self.followed.len() >= bound {
            self.followed.pop_front();
            self.forgotten += 1;
        }
        self.followed.push_back(launched);
    }

    /// The job the request `id` of the client `session` tells launched, no longer followed: the most recent one when a
    /// client reused the identifier. The caller cancels it (`cancel_job`), out of any lock.
    fn take_followed(&mut self, id: &Value, session: Option<&ClientSession>) -> Option<String> {
        self.followed
            .iter()
            .rposition(|launched| launched.id == *id && launched.session.as_ref() == session)
            .and_then(|rank| self.followed.remove(rank))
            .map(|launched| launched.job)
    }
}

/// How a request of the resources goes on (the opening of a subscription, a page of
/// `resources/list`): `Read`, a call of the host first (the first read of its topics, the
/// listing of the topics); `Now`, answered at once.
pub(crate) enum Opened {
    /// The call of the host to make first.
    Read(Box<PreparedCall>),
    /// Answered now (opened now, open already, a page of the topics listed): its outcome.
    Now(Outcome),
}

/// The outcome of a subscription opened: the acknowledgment of its stream, `notice`, or, for
/// `resources/subscribe`, its empty result.
fn opened_outcome(notice: Option<Vec<u8>>) -> Outcome {
    notice.map_or_else(|| Outcome::Result(json!({})), Outcome::Notice)
}

/// The error of a host that answered no envelope.
fn no_envelope() -> RpcError {
    RpcError::new(INTERNAL_ERROR, "the host answered no envelope")
}

/// The resource of `resources/subscribe` or `resources/unsubscribe` (`method`), requests of the
/// revision `2025-11-25` alone: `2026-07-28` subscribes by `subscriptions/listen`.
fn subscribed_uri<'a>(params: &'a Value, method: &str) -> Result<&'a str, RpcError> {
    if request_revision(params)? {
        return Err(RpcError::new(
            METHOD_NOT_FOUND,
            format!("{method} is of the revision 2025-11-25; at 2026-07-28, subscriptions/listen"),
        ));
    }
    params["uri"]
        .as_str()
        .ok_or_else(|| RpcError::new(INVALID_PARAMS, format!("{method} needs a uri")))
}

/// The error of a read of events the host refused (`envelope` says why).
fn unreadable_events(envelope: Value) -> RpcError {
    let mut error = RpcError::new(
        INTERNAL_ERROR,
        "the host did not read the events of this topic for this connection",
    );
    error.data = Some(envelope);
    error
}

/// The error of the read of the resource `uri` the host refused (`envelope` says why), to a
/// request of the revision `latest`: a topic it does not know is a resource unknown.
fn refused_read(envelope: &Value, uri: &str, latest: bool) -> RpcError {
    if envelope["error"]["code"] == codes::NOT_FOUND.as_str() {
        return unknown_resource(uri, latest);
    }
    unreadable_events(envelope.clone())
}

/// The job `envelope` says its call launched (`pending` with its ticket).
fn pending_job(envelope: &Value) -> Option<&str> {
    (envelope["status"] == "pending")
        .then(|| envelope["job"].as_str())
        .flatten()
}

/// The catalogue of one generation, read from the host and built: what a server held under a
/// lock reads out of it.
pub(crate) struct Fetched {
    generation: u64,
    /// The number of the list its pages make.
    listing: u64,
    /// What its pages hold of the settings that change while a session stays open.
    pages: PagesInSession,
    built: Result<Catalogue, String>,
}

/// The catalogue a server has to read, as one look under its lock found it: the generation of
/// the host, and the number of the list its pages make.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ToRead {
    generation: u64,
    listing: u64,
}

/// Reads the catalogue `to_read` from `host` and builds its pages, holding nothing of the server:
/// the host is never called (its topics of events are listed by a call, out of the loop).
pub(crate) fn fetch(host: &dyn McpHost, to_read: ToRead, settings: &McpSettings) -> Fetched {
    let _zone = t3dd_profiling::cpu_zone!("mcp.pages_build");
    let full = host.catalog();
    Fetched {
        generation: to_read.generation,
        listing: to_read.listing,
        pages: settings.pages_in_session(),
        built: Catalogue::build(to_read.listing, to_read.generation, &full, settings)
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
fn asked_again(call: &PreparedCall, asked: &Asked, listed: &Value) -> Result<Outcome, RpcError> {
    // Found by its token; the command it names is the tool called, or the one `command.call`
    // calls (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2).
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
        Some(confirmation) if call.latest => Ok(Outcome::InputRequired(elicitation(
            call,
            &asked.token,
            confirmation["plan"].as_str().unwrap_or_default(),
        ))),
        Some(_) => Err(RpcError::new(
            INVALID_PARAMS,
            format!(
                "{} still waits for a person: `{TOOL_NAME} confirm {}`",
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
         with `{TOOL_NAME} confirm {token}` or at the interface; answering here confirms nothing.",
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
/// progress in.
const PROGRESS_SCALE: u32 = PERMILLE_U32;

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

/// The head of the answer of a list to `id`: the page follows ([`Page::body`]), then
/// [`list_tail`]. A request of `2026-07-28` reads `resultType`: the head opens the result and
/// the page goes without its first brace.
pub(crate) fn list_head(id: &Value, latest: bool) -> Vec<u8> {
    let mut head = format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":").into_bytes();
    if latest {
        head.extend_from_slice(b"{\"resultType\":\"complete\",");
    }
    head
}

/// What follows the page in the answer of a list: the end of the answer; at `2025-11-25`, the
/// end of the result first, the page going without its hints of cache.
pub(crate) const fn list_tail(latest: bool) -> &'static [u8] {
    if latest { b"}" } else { b"}}" }
}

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
    use crate::settings::Exposure;
    use crate::subscriptions::tests::events_page;
    use crate::subscriptions::uri_of;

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
    fn a_call_its_client_cancelled_keeps_its_cancellation_when_its_connection_is_lost()
    -> t3dd_base::test_support::Outcome {
        let mut server = McpServer::new(Box::new(One), McpSettings::default());
        let params = json!({"name": "garden.water.run", "arguments": {}});
        let mut begun = |id: u64| -> Result<PreparedCall, String> {
            let mut call = server
                .prepare(&Value::from(id), &params)
                .map_err(|error| error.message)?;
            server.begin(&mut call);
            Ok(call)
        };
        let (cancelled, lost) = (begun(1)?, begun(2)?);
        // The client cancels the first; then the connection is lost, with both in flight.
        assert_eq!(server.cancel(&Value::from(1), None), None);
        server.cancel_every_call();
        // Told twice, the loss leaves each mark as it was.
        server.cancel_every_call();
        // Both launched a job: the one the client cancelled has its job cancelled, the other
        // keeps its own.
        let launched = json!({"status": "pending", "job": "1v1"});
        let ended = |completion: Completion| match completion {
            Completion::Cancelled(job) => Ok(job),
            Completion::Answer(_) => Err("an answer to a cancelled call"),
        };
        assert_eq!(
            ended(server.complete(&cancelled, Some(launched.clone())))?,
            Some("1v1".to_owned())
        );
        assert_eq!(ended(server.complete(&lost, Some(launched)))?, None);
        Ok(())
    }

    #[test]
    fn trace_context_reaches_profiler_zone() -> t3dd_base::test_support::Outcome {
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
        let older = fetch(&host, first_read(&host), &settings);
        generation.store(2, Ordering::Release);
        let newer = fetch(&host, first_read(&host), &settings);
        let mut server = McpServer::new(Box::new(host), settings);
        assert!(server.install(newer).is_ok());
        assert!(server.install(older).is_ok());
        assert_eq!(server.take_unlearned(), Changed::default());
        assert_eq!(server.page_builds(), 1);
        assert!(server.fresh());
    }

    /// The envelope of a command done, as a host of the tests of the crate answers it.
    pub(crate) const DONE: &[u8] =
        br#"{"format": "t3dd.result.v1", "status": "done", "result": {}}"#;

    /// The catalogue of a host of the tests of the crate whose one command is `session.info`:
    /// those of the server on `rmcp`.
    #[cfg(feature = "rmcp")]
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
        let refused = |refused: crate::settings::OutOfBounds| format!("{name}: {refused}");
        let settings = settings.clone();
        if named(McpSettings::EXPOSURE) {
            let other = match settings.exposure() {
                Exposure::Search => Exposure::All,
                _ => Exposure::Search,
            };
            return Ok(settings.with_exposure(other));
        }
        if named(McpSettings::PINNED) {
            return settings.with_pinned(&[]).map_err(refused);
        }
        if named(McpSettings::DOMAINS) {
            return settings.with_domains(&[]).map_err(refused);
        }
        if named(McpSettings::LIST_PAGE_SIZE) {
            return settings.with_list_page_size(1).map_err(refused);
        }
        if named(McpSettings::LIST_TTL_MS) {
            let ttl = settings.list_ttl_ms() / 2;
            return settings.with_list_ttl_ms(ttl).map_err(refused);
        }
        if named(McpSettings::TEXT_MIRROR) {
            let other = match settings.text_mirror() {
                TextMirror::Summary => TextMirror::Json,
                _ => TextMirror::Summary,
            };
            return Ok(settings.with_text_mirror(other));
        }
        if named(McpSettings::EVENT_READ_TTL_MS) {
            let ttl = settings.event_read_ttl_ms() + 1;
            return settings.with_event_read_ttl_ms(ttl).map_err(refused);
        }
        if named(McpSettings::EVENT_WATCH_MS) {
            let wait = settings.event_watch_ms() * 2;
            return settings.with_event_watch_ms(wait).map_err(refused);
        }
        if named(McpSettings::OPEN_SUBSCRIPTIONS) {
            let count = settings.open_subscriptions() - 1;
            return settings.with_open_subscriptions(count).map_err(refused);
        }
        if named(McpSettings::SUBSCRIPTION_URIS) {
            let count = settings.subscription_uris() - 1;
            return settings.with_subscription_uris(count).map_err(refused);
        }
        Err(format!("{name} changes in a session: tell this test how"))
    }

    /// A catalogue of a host of these tests where each setting of the list changes the first
    /// page: two commands of the domain `garden`, and `session.info`.
    const GARDEN_CATALOGUE: &[u8] = br#"{"commands": [
        {"name": "garden.plant.list", "title": "garden.plant.list", "effect": "observe",
         "undo": "none", "input_schema": {"type": "object"}, "result_schema": {"type": "object"}},
        {"name": "garden.water.run", "title": "garden.water.run", "effect": "control",
         "undo": "none", "input_schema": {"type": "object"}, "result_schema": {"type": "object"}},
        {"name": "session.info", "title": "session.info", "effect": "observe", "undo": "none",
         "input_schema": {"type": "object"}, "result_schema": {"type": "object"}}]}"#;

    /// Each setting its declaration says changes in a session (at the next boundary) is taken
    /// by `with_changed_in_session`, and changes what `pages_in_session` gives exactly when it
    /// changes the pages: a setting of the pages made to change in a session without
    /// `pages_in_session` fails here.
    #[test]
    fn what_the_pages_hold_of_a_session_follows_each_setting_of_a_session() -> Result<(), String> {
        // Settings where the exposure, the pinned list, the domains and the size of a page each
        // make the list.
        let settings = McpSettings::default()
            .with_exposure(Exposure::Domains)
            .with_domains(&["garden".to_owned()])
            .map_err(|refused| refused.to_string())?;
        let pages = |settings: &McpSettings| -> Result<crate::pages::Page, String> {
            Catalogue::build(1, 1, GARDEN_CATALOGUE, settings)
                .map_err(|error| error.to_string())?
                .tools_page(None)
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

    /// What the server reads first of the host `host` of one generation, as its first look
    /// finds it.
    fn first_read(host: &dyn McpHost) -> ToRead {
        ToRead {
            generation: host.generation(),
            listing: 1,
        }
    }

    #[test]
    fn a_catalogue_read_while_a_setting_out_of_its_pages_changed_is_put_in_place()
    -> Result<(), crate::settings::OutOfBounds> {
        let settings = McpSettings::default();
        let host = Moving(Arc::new(std::sync::atomic::AtomicU64::new(1)));
        let read = fetch(&host, first_read(&host), &settings);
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
        let read = fetch(
            server.host.as_ref(),
            first_read(server.host.as_ref()),
            &settings,
        );
        server.apply_settings(
            &settings
                .clone()
                .with_list_ttl_ms(settings.list_ttl_ms() / 2)?,
        );
        // The pages served are stale; what was read before the change is not put in place.
        assert!(!server.fresh());
        assert!(server.install(read).is_ok());
        assert_eq!(server.take_unlearned(), Changed::default());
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

    /// A host whose topics of events are all empty: every read of events finds nothing.
    struct EmptyTopics;

    impl McpHost for EmptyTopics {
        fn generation(&self) -> u64 {
            1
        }
        fn catalog(&self) -> Vec<u8> {
            br#"{"commands": []}"#.to_vec()
        }
        fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
            br#"{"status": "done", "result": {"events": [], "last": 0, "gaps": []}}"#.to_vec()
        }
    }

    /// Opens what `opened` asks on `server`, its first read made through `host`, as a server
    /// does out of its loop; its answer written.
    fn opened_through(
        server: &mut McpServer,
        host: &dyn McpHost,
        opened: Result<Opened, RpcError>,
    ) -> Result<(), String> {
        let call = begun_first_read(server, opened)?;
        let answered = served(host, &call, ());
        match server.complete(&call, answered) {
            Completion::Answer(Ok(Outcome::Notice(_) | Outcome::Result(_))) => {}
            _ => return Err("the subscription opened".to_owned()),
        }
        if let Some(number) = call.opened() {
            server.answered(number);
        }
        Ok(())
    }

    /// The first read `opened` asks of `server`, begun.
    fn begun_first_read(
        server: &mut McpServer,
        opened: Result<Opened, RpcError>,
    ) -> Result<Box<PreparedCall>, String> {
        let Opened::Read(mut call) = opened.map_err(|error| error.message)? else {
            return Err("a first read to make".to_owned());
        };
        server.begin(&mut call);
        Ok(call)
    }

    /// Subscribes `server` to `subscribe` under the request `id`, begins its first read, then
    /// unsubscribes while that read is out: the read to end.
    fn first_read_unsubscribed(
        server: &mut McpServer,
        id: u64,
        subscribe: &Value,
    ) -> Result<Box<PreparedCall>, String> {
        let opened = server.prepare_subscribe(&Value::from(id), subscribe);
        let call = begun_first_read(server, opened)?;
        server
            .unsubscribe(subscribe)
            .map_err(|error| error.message)?;
        Ok(call)
    }

    /// The meta of a request of the revision `2026-07-28`.
    pub(crate) fn latest_meta() -> Value {
        json!({META_PROTOCOL_VERSION: PROTOCOL_LATEST, META_CLIENT_CAPABILITIES: {}})
    }

    /// The `subscriptions/listen` of `id` for the topics `topics`, prepared and begun on
    /// `server`: its first read to answer.
    fn listening(
        server: &mut McpServer,
        id: u64,
        topics: &[&str],
    ) -> Result<Box<PreparedCall>, String> {
        let uris: Vec<String> = topics.iter().map(|topic| uri_of(topic)).collect();
        let params = json!({"notifications": {"resourceSubscriptions": uris},
                            "_meta": latest_meta()});
        let opened = server.prepare_listen(&Value::from(id), &params);
        begun_first_read(server, opened)
    }

    /// Ends `call` on `server` with what the host `answered`; its answer written.
    fn ended_with(
        server: &mut McpServer,
        call: &PreparedCall,
        answered: &Value,
    ) -> Result<(), String> {
        match server.complete(call, Some(answered.clone())) {
            Completion::Answer(Ok(_)) => {}
            _ => return Err("the call answered".to_owned()),
        }
        if let Some(number) = call.opened() {
            server.answered(number);
        }
        Ok(())
    }

    #[test]
    fn a_read_prepared_before_a_new_generation_takes_nothing() -> Result<(), String> {
        let generation = Arc::new(std::sync::atomic::AtomicU64::new(1));
        let mut server = McpServer::new(
            Box::new(Moving(Arc::clone(&generation))),
            McpSettings::default(),
        );
        server.refresh().map_err(|error| error.message)?;
        let (finished, progress) = ("job.finished", "job.progress");
        // A stream on two topics, opened at the start of the numbering.
        let first = listening(&mut server, 1, &[finished, progress])?;
        ended_with(
            &mut server,
            &first,
            &json!({"taken": [], "levels": [events_page(&[], 0)]}),
        )?;
        // A refusal read before a reload marks nothing: the next read reads both topics,
        // together, from the start.
        let mut refused = server.next_watch().ok_or("a read that watches")?;
        generation.store(2, Ordering::Release);
        server.refresh().map_err(|error| error.message)?;
        let not_found = json!({"status": "failed", "error": {"code": codes::NOT_FOUND.as_str()}});
        let mut told = Vec::new();
        server.watched(&mut refused, Some(&not_found), &mut told);
        // Out before the next reload: that read, a read of a resource, and the first read of
        // another stream.
        let mut watching = server.next_watch().ok_or("a read that watches")?;
        assert_eq!((watching.after(), watching.is_apart()), (0, false));
        let mut reading = server
            .prepare_read(&Value::from(2), &json!({"uri": uri_of(finished)}))
            .map_err(|error| error.message)?;
        server.begin(&mut reading);
        let second = listening(&mut server, 3, &[finished])?;
        // The host reloads: its events are numbered from the start again.
        generation.store(3, Ordering::Release);
        server.refresh().map_err(|error| error.message)?;
        // What they read under the numbering before comes after: nothing moves.
        let old = 4100;
        server.watched(
            &mut watching,
            Some(&events_page(&[(progress, old)], old)),
            &mut told,
        );
        assert!(told.is_empty(), "{told:?}");
        ended_with(&mut server, &reading, &events_page(&[(finished, old)], old))?;
        ended_with(
            &mut server,
            &second,
            &json!({"taken": [], "levels": [events_page(&[(finished, old)], old)]}),
        )?;
        // The first event of the new numbering is told to every watch.
        let mut next = server.next_watch().ok_or("a read that watches")?;
        assert_eq!(next.after(), 0);
        let page = events_page(&[(finished, 1), (progress, 2)], 2);
        server.watched(&mut next, Some(&page), &mut told);
        assert_eq!(told.len(), 3, "both streams told: {told:?}");
        Ok(())
    }

    #[test]
    fn closed_subscriptions_leave_no_entry() -> Result<(), String> {
        let mut server = McpServer::new(Box::new(EmptyTopics), McpSettings::default());
        let uri = "t3dd://events/job.finished";
        let id = Value::from(1);
        let params =
            json!({"notifications": {"resourceSubscriptions": [uri]}, "_meta": latest_meta()});
        let opened = server.prepare_listen(&id, &params);
        opened_through(&mut server, &EmptyTopics, opened)?;
        assert_eq!(server.open_subscriptions(), 1);
        let mut read = server.next_watch().ok_or("a read that watches")?;
        let mut told = Vec::new();
        server.watched(
            &mut read,
            Some(&EmptyTopics.call_value(&HostCall::new("", ""))),
            &mut told,
        );
        // Cancelled by its client: nothing kept, nothing more to watch, no answer at the end.
        assert_eq!(server.cancel(&id, None), None);
        assert_eq!(server.open_subscriptions(), 0);
        assert!(server.next_watch().is_none());
        server.close_subscriptions(&mut told);
        assert!(told.is_empty(), "{told:?}");
        // At 2025-11-25: unsubscribed from its one resource, nothing kept.
        let subscribe = json!({"uri": uri});
        let opened = server.prepare_subscribe(&Value::from(2), &subscribe);
        opened_through(&mut server, &EmptyTopics, opened)?;
        assert_eq!(server.open_subscriptions(), 1);
        server
            .unsubscribe(&subscribe)
            .map_err(|error| error.message)?;
        assert_eq!(server.open_subscriptions(), 0);
        assert!(server.next_watch().is_none());
        // Unsubscribed while its first read is out: answered, and nothing opened.
        let call = first_read_unsubscribed(&mut server, 3, &subscribe)?;
        let answered = served(&EmptyTopics, &call, ());
        match server.complete(&call, answered) {
            Completion::Answer(Ok(Outcome::Result(result))) => assert_eq!(result, json!({})),
            _ => return Err("the subscription answered".to_owned()),
        }
        assert_eq!(server.open_subscriptions(), 0, "a withdrawn subscription");
        // Withdrawn while its first read was refused: the refusal is its answer.
        let call = first_read_unsubscribed(&mut server, 4, &subscribe)?;
        let refused = json!({"taken": [],
                             "levels": [{"status": "failed",
                                         "error": {"code": codes::NOT_FOUND.as_str()}}]});
        match server.complete(&call, Some(refused)) {
            Completion::Answer(Err(error)) => assert_eq!(error.code, RESOURCE_NOT_FOUND),
            _ => return Err("the refusal answered".to_owned()),
        }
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
