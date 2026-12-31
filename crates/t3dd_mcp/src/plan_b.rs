//! The plan B (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2, §3.12.2): a minimal server of
//! ours, JSON-RPC 2.0 over standard input and output and over HTTP, with only what the
//! revision `2026-07-28` asks of a server of tools and of resources (and the handshake of
//! `2025-11-25`). It shares everything else with the server on `rmcp`: the pages, the tools,
//! the resources and their subscriptions, the results.

use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use t3dd_base::sync::MutexThroughPoison;

use serde_json::{Value, json};
use t3dd_command::ClientSession;

use crate::host::McpHost;
use crate::pages::Page;
use crate::places::{Place, Places};
use crate::server::{
    Changed, Completion, HEADER_MISMATCH, INTERNAL_ERROR, INVALID_REQUEST, METHOD_NOT_FOUND,
    McpServer, Opened, Outcome, PARSE_ERROR, PreparedCall, RpcError, answer, answer_error,
    cancel_job, give_back, list_head, list_tail, progress_notification, request_revision, served,
    watch, zero_waits,
};
use crate::subscriptions::{
    Give, RESOURCES_LIST_CHANGED, TOOLS_LIST_CHANGED, WatchPace, WatchRead, list_changed_line,
};

/// One message the server writes: bytes already made, or the answer of a list whose page is
/// written as it was serialized.
pub(crate) enum Line {
    /// A message whole.
    Bytes(Vec<u8>),
    /// The answer of a list (`tools/list`, `resources/list`): its head, its page, its tail.
    List {
        head: Vec<u8>,
        page: Page,
        latest: bool,
    },
}

/// Fixed (structure): the pieces a message is written in: the head, the page and the tail of the
/// answer of a list; a message whole is the first, the other two empty.
const MESSAGE_PARTS: usize = 3;

impl Line {
    /// The pieces of the message, in order, without its line break: the page as it was
    /// serialized, never copied into another buffer.
    pub(crate) fn parts(&self) -> [&[u8]; MESSAGE_PARTS] {
        match self {
            Self::Bytes(bytes) => [bytes, &[], &[]],
            Self::List { head, page, latest } => [head, page.body(*latest), list_tail(*latest)],
        }
    }

    /// Writes the message to `output`, without its line break: the page goes as it was
    /// serialized, never copied into another buffer first.
    pub(crate) fn write_to(&self, output: &mut dyn Write) -> io::Result<()> {
        self.parts()
            .iter()
            .try_for_each(|part| output.write_all(part))
    }

    /// The message, as one buffer: for an answer of HTTP, which goes whole.
    pub(crate) fn into_bytes(self) -> Vec<u8> {
        match self {
            Self::Bytes(bytes) => bytes,
            Self::List { head, page, latest } => {
                let (body, tail) = (page.body(latest), list_tail(latest));
                let mut bytes = head;
                bytes.reserve(body.len() + tail.len());
                bytes.extend_from_slice(body);
                bytes.extend_from_slice(tail);
                bytes
            }
        }
    }
}

/// What a bounded read of one message gave.
pub(crate) enum Read {
    /// A whole message, in the buffer.
    Message,
    /// A message longer than `mcp.max_message_bytes`: skipped to its end, never kept whole.
    TooLong,
    /// The end of the input.
    End,
}

/// One step of a bounded read of a message, the same for both servers: of `buffer`, what the
/// input holds now, the bytes up to the first line break go into `line`, unless the message
/// is longer than `max` (then `too_long`, and nothing of it is kept). How many bytes were
/// taken, and whether the message ended (an empty `buffer` is the end of the input).
pub(crate) fn take_line(
    buffer: &[u8],
    line: &mut Vec<u8>,
    too_long: &mut bool,
    max: usize,
) -> (usize, bool) {
    if buffer.is_empty() {
        return (0, true);
    }
    let (taken, ended) = match buffer.iter().position(|byte| *byte == b'\n') {
        Some(end) => (end + 1, true),
        None => (buffer.len(), false),
    };
    if !*too_long {
        // The line break is not counted: a message is bounded as a body of HTTP is.
        if line.len() + taken - usize::from(ended) > max {
            *too_long = true;
            line.clear();
        } else {
            line.extend_from_slice(&buffer[..taken]);
        }
    }
    (taken, ended)
}

/// What a bounded read gave once its message, or its input, ended.
pub(crate) fn read_outcome(too_long: bool, line: &[u8]) -> Read {
    match (too_long, line.is_empty()) {
        (true, _) => Read::TooLong,
        (false, true) => Read::End,
        (false, false) => Read::Message,
    }
}

/// Reads one message (a line) of `input` into `line`, at most `max` bytes: a longer one is
/// skipped to its line break without being kept (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2).
pub(crate) fn read_bounded(
    input: &mut dyn BufRead,
    line: &mut Vec<u8>,
    max: usize,
) -> io::Result<Read> {
    line.clear();
    let mut too_long = false;
    loop {
        let (taken, ended) = take_line(input.fill_buf()?, line, &mut too_long, max);
        input.consume(taken);
        if ended {
            return Ok(read_outcome(too_long, line));
        }
    }
}

/// The answer to a message longer than `mcp.max_message_bytes`.
pub(crate) fn too_long() -> Line {
    let error = RpcError::new(
        INVALID_REQUEST,
        t3dd_base::joined_text!(
            "this message is longer than ",
            crate::McpSettings::MAX_MESSAGE_BYTES_NAME
        ),
    );
    Line::Bytes(answer_error(&Value::Null, &error))
}

/// What one message leaves to the loop that read it, beyond the lines it writes now.
pub(crate) enum Work {
    /// A call of the host (a tool, a resource read, the first read of a subscription), to
    /// serve out of the loop.
    Call(Box<PreparedCall>),
    /// A request the client cancelled.
    Cancelled(Value),
}

/// The notifications that a list changed, on the connection, before the answer of a request of
/// the revision `latest` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §5): at `2025-11-25`, that of the tools and that of
/// the resources; at `2026-07-28`, none: a notification goes only on a stream that asked it.
pub(crate) fn changed_lines(changed: Changed, latest: bool, lines: &mut Vec<Line>) {
    if latest {
        return;
    }
    if changed.tools {
        lines.push(Line::Bytes(list_changed_line(TOOLS_LIST_CHANGED)));
    }
    if changed.resources {
        lines.push(Line::Bytes(list_changed_line(RESOURCES_LIST_CHANGED)));
    }
}

/// The answer of `tools/list` to `id`, and the notifications of a changed list before it, even
/// before a refusal of the request (a revision it does not serve, a cursor of a list before):
/// what it took is never lost. `refreshed` is what reading the catalogue again gave.
pub(crate) fn tools_list(
    server: &McpServer,
    id: &Value,
    params: &Value,
    refreshed: Result<Changed, RpcError>,
    lines: &mut Vec<Line>,
) {
    let latest = request_revision(params);
    let page = refreshed.and_then(|changed| {
        changed_lines(changed, matches!(latest, Ok(true)), lines);
        let latest = latest?;
        let cursor = params["cursor"].as_str();
        Ok((server.tools_page(cursor)?, latest))
    });
    lines.push(match page {
        Ok((page, latest)) => listed(id, page, latest),
        Err(error) => Line::Bytes(answer_error(id, &error)),
    });
}

/// The answer to `id` of a page of a list, to a request of the revision `latest`: its head, the
/// page as it was serialized, its tail.
fn listed(id: &Value, page: Page, latest: bool) -> Line {
    Line::List {
        head: list_head(id, latest),
        page,
        latest,
    }
}

/// The messages of the outcome of a call to `id`: the notification of progress, then the
/// answer; or the first message of a stream.
fn outcome_lines(
    id: &Value,
    outcome: Result<Outcome, RpcError>,
    latest: bool,
    lines: &mut Vec<Line>,
) {
    match outcome {
        Ok(Outcome::Answer(tool)) => {
            lines.extend(progress_notification(&tool).map(Line::Bytes));
            let mut result = tool.into_result();
            if latest {
                result["resultType"] = Value::from("complete");
            }
            lines.push(Line::Bytes(answer(id, &result)));
        }
        Ok(Outcome::InputRequired(result) | Outcome::Result(result)) => {
            lines.push(Line::Bytes(answer(id, &result)));
        }
        Ok(Outcome::Notice(notice)) => lines.push(Line::Bytes(notice)),
        Ok(Outcome::Page(page)) => lines.push(listed(id, page, latest)),
        Err(error) => lines.push(Line::Bytes(answer_error(id, &error))),
    }
}

/// The call `call` of the request `id`, when it was prepared: put among the calls in flight, and
/// left for the loop to serve out of it; its refusal written now otherwise.
fn to_serve(
    server: &mut McpServer,
    id: &Value,
    call: Result<PreparedCall, RpcError>,
    lines: &mut Vec<Line>,
) -> Option<Work> {
    match call {
        Ok(mut call) => {
            server.begin(&mut call);
            Some(Work::Call(Box::new(call)))
        }
        Err(error) => {
            lines.push(Line::Bytes(answer_error(id, &error)));
            None
        }
    }
}

/// `tools/call` to `id`: the notification of a changed list now, the call left for the loop
/// to serve out of it. A catalogue the host gives unreadable does not stop a call.
fn tools_call(
    server: &mut McpServer,
    id: &Value,
    params: &Value,
    lines: &mut Vec<Line>,
) -> Option<Work> {
    let changed = server.refresh().unwrap_or_default();
    // The revision read only when there is a change to tell.
    if changed != Changed::default() {
        changed_lines(changed, request_revision(params).unwrap_or_default(), lines);
    }
    let call = server.prepare(id, params);
    to_serve(server, id, call, lines)
}

/// The methods of the resources that read them: served over any transport.
const READ_METHODS: &[&str] = &[
    "resources/list",
    "resources/templates/list",
    "resources/read",
];

/// The methods that open or end a subscription: served over a transport that streams alone.
const STREAM_METHODS: &[&str] = &[
    "subscriptions/listen",
    "resources/subscribe",
    "resources/unsubscribe",
];

/// Whether `method` is one of the resources and of their subscriptions (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §9.4):
/// served by [`resources`] on both servers, the server on `rmcp` handing them there.
pub(crate) fn of_resources(method: &str) -> bool {
    READ_METHODS.contains(&method) || STREAM_METHODS.contains(&method)
}

/// The request `id` of `method`, one of [`of_resources`], over a transport that `streams`
/// or not (HTTP), the catalogue read again as `refreshed` says: what the server writes now, and
/// what it leaves to its loop (a call of the host). The notifications of a changed list come
/// first; a catalogue the host gives unreadable stops a list alone.
pub(crate) fn resources(
    server: &mut McpServer,
    id: &Value,
    method: &str,
    params: &Value,
    refreshed: Result<Changed, RpcError>,
    streams: bool,
    lines: &mut Vec<Line>,
) -> Option<Work> {
    let latest = request_revision(params).unwrap_or_default();
    let changed = match refreshed {
        Ok(changed) => changed,
        Err(error) if method == "resources/list" => {
            lines.push(Line::Bytes(answer_error(id, &error)));
            return None;
        }
        Err(_) => Changed::default(),
    };
    changed_lines(changed, latest, lines);
    if !streams && STREAM_METHODS.contains(&method) {
        let error = RpcError::new(
            METHOD_NOT_FOUND,
            format!(
                "{method} needs a stream, which this server serves over standard input and \
                 output alone"
            ),
        );
        lines.push(Line::Bytes(answer_error(id, &error)));
        return None;
    }
    let opened = match method {
        "resources/list" => server.prepare_resources_list(id, params),
        "resources/read" => server
            .prepare_read(id, params)
            .map(|call| Opened::Read(Box::new(call))),
        "subscriptions/listen" => server.prepare_listen(id, params),
        "resources/subscribe" => server.prepare_subscribe(id, params),
        "resources/unsubscribe" => server
            .unsubscribe(params)
            .map(|result| Opened::Now(Outcome::Result(result))),
        _ => request_revision(params)
            .map(|latest| Opened::Now(Outcome::Result(server.resource_templates(latest)))),
    };
    match opened {
        Ok(Opened::Read(call)) => to_serve(server, id, Ok(*call), lines),
        Ok(Opened::Now(outcome)) => {
            outcome_lines(id, Ok(outcome), latest, lines);
            None
        }
        Err(error) => {
            lines.push(Line::Bytes(answer_error(id, &error)));
            None
        }
    }
}

/// What the server writes now for one message read over standard input and output, and what it
/// leaves to its loop.
pub(crate) fn handle(
    server: &mut McpServer,
    message: &[u8],
    lines: &mut Vec<Line>,
) -> Option<Work> {
    match serde_json::from_slice::<Value>(message) {
        Ok(request) => handle_request(server, &request, true, lines),
        Err(error) => {
            lines.push(not_json(&error));
            None
        }
    }
}

/// The answer to a message that is not JSON (`-32700`).
fn not_json(error: &serde_json::Error) -> Line {
    let error = RpcError::new(PARSE_ERROR, format!("not JSON: {error}"));
    Line::Bytes(answer_error(&Value::Null, &error))
}

/// The answer to a message of JSON that names no method (`-32600`), to its identifier.
fn no_method(id: &Value) -> Line {
    let error = RpcError::new(
        INVALID_REQUEST,
        "a request of JSON-RPC 2.0 names its method",
    );
    Line::Bytes(answer_error(id, &error))
}

/// The answer of this server to `message` when it is neither a request nor a notification:
/// not JSON, or no method; `None` otherwise. The server on `rmcp` gives the same.
#[cfg(feature = "rmcp")]
pub(crate) fn refusal(message: &[u8]) -> Option<Line> {
    match serde_json::from_slice::<Value>(message) {
        Err(error) => Some(not_json(&error)),
        Ok(request) => request["method"]
            .as_str()
            .is_none()
            .then(|| no_method(&request["id"])),
    }
}

/// What the server writes now for one message already read as JSON, over a transport that
/// `streams` or not (HTTP), and what it leaves to its loop: nothing written for a
/// notification.
fn handle_request(
    server: &mut McpServer,
    request: &Value,
    streams: bool,
    lines: &mut Vec<Line>,
) -> Option<Work> {
    let Some(method) = request["method"].as_str() else {
        lines.push(no_method(&request["id"]));
        return None;
    };
    let params = &request["params"];
    // A notification has no identifier and gets no answer; of those of the client, only a
    // cancellation changes something here.
    let Some(id) = request
        .get("id")
        .filter(|id| id.is_string() || id.is_number())
    else {
        return (method == "notifications/cancelled")
            .then(|| Work::Cancelled(params["requestId"].clone()));
    };
    // A copy of the settings the host posted since the last request, applied before this one.
    server.take_posted();
    match method {
        "initialize" => {
            let requested = params["protocolVersion"].as_str().unwrap_or_default();
            server.name_client(params["clientInfo"]["name"].as_str().unwrap_or_default());
            let result = McpServer::initialize(requested, streams);
            lines.push(Line::Bytes(answer(id, &result)));
        }
        "server/discover" => {
            let discovered = request_revision(params).map(|_| server.discover(streams));
            lines.push(Line::Bytes(match discovered {
                Ok(result) => answer(id, &result),
                Err(error) => answer_error(id, &error),
            }));
        }
        "ping" => lines.push(Line::Bytes(answer(id, &json!({})))),
        "tools/list" => {
            let refreshed = server.refresh();
            tools_list(server, id, params, refreshed, lines);
        }
        "tools/call" => return tools_call(server, id, params, lines),
        method if of_resources(method) => {
            let refreshed = server.refresh();
            return resources(server, id, method, params, refreshed, streams, lines);
        }
        _ => {
            let error = RpcError::new(
                METHOD_NOT_FOUND,
                format!("this server does not serve {method}"),
            );
            lines.push(Line::Bytes(answer_error(id, &error)));
        }
    }
    None
}

/// The messages of how a call ended, for the loop of either server: its answer; for a call its
/// client cancelled, nothing written, and the job it launched given to cancel.
pub(crate) fn ended(
    server: &mut McpServer,
    call: &PreparedCall,
    answered: Option<Value>,
    lines: &mut Vec<Line>,
) -> Option<String> {
    match server.complete(call, answered) {
        Completion::Answer(outcome) => {
            outcome_lines(&call.id, outcome, call.latest, lines);
            None
        }
        Completion::Cancelled(job) => job,
    }
}

/// Ends `call`, which the host `answered`, for the loop of the minimal server or its drain: its
/// lines go to `lines`, and the job it launched, when its client cancelled it, to `cancel`.
fn end_call(
    server: &mut McpServer,
    call: &PreparedCall,
    answered: Option<Value>,
    lines: &mut Vec<Line>,
    cancel: impl FnOnce(String),
) {
    if let Some(job) = ended(server, call, answered, lines) {
        cancel(job);
    }
}

/// What the group of threads of the calls is given.
enum Task {
    /// A call of a tool, with its place; none for a call whose waits were made waits of 0.
    Call(Box<PreparedCall>, Option<Place>),
    /// A job to cancel (`job.cancel`).
    Cancel(String),
}

/// How the server gets the threads it serves on: the tool's own ([`StdThreads`]), or the
/// dedicated threads of a host, declared to its scheduler, counted and listed
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.12.2).
pub trait ServeThreads: Send + Sync {
    /// Runs `body` on a thread of its own named `name`, and returns once it is started. An
    /// error says the thread did not start: `body` is then dropped without having run.
    fn spawn(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> io::Result<()>;
}

/// The threads of the tool: `std::thread::Builder`, each named.
#[derive(Clone, Copy, Debug, Default)]
pub struct StdThreads;

impl ServeThreads for StdThreads {
    fn spawn(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(body)
            .map(drop)
    }
}

/// The name of the thread that reads the input of [`serve_lines_on`].
const READER_THREAD: &str = "t3dd-mcp-input";
/// The name of a thread of the group of calls of [`serve_lines_on`].
const CALL_THREAD: &str = "t3dd-mcp-call";
/// The name of the thread that watches the events of the subscriptions of [`serve_lines_on`].
const WATCH_THREAD: &str = "t3dd-mcp-watch";
/// The name of the thread that gives back the subscriptions of the engine of [`serve_lines_on`].
const GIVE_THREAD: &str = "t3dd-mcp-give";

/// What reaches the loop of [`serve_lines_on`].
enum Event {
    /// A message read.
    Message(Vec<u8>),
    /// A message longer than `mcp.max_message_bytes`, skipped.
    TooLong,
    /// The end of the input.
    End,
    /// The input failed.
    Unreadable(io::Error),
    /// The envelope of a call served out of the loop, or `None` when its call failed or did not
    /// happen.
    Called(Box<PreparedCall>, Option<Value>),
    /// What the host answered to a read that watches the events, or `None` when it failed.
    Watched(Box<WatchRead>, Option<Value>),
    /// A thread the server started has ended: the last thing it sends.
    Gone,
}

/// A thread of the server started at its first item, on the threads the caller gives, that takes
/// the items the loop sends it, in order, until the loop stops sending: what the watcher and the
/// giver share.
struct Lane<'a, T> {
    threads: &'a dyn ServeThreads,
    events: mpsc::Sender<Event>,
    name: &'static str,
    /// Where the items go, once the thread started.
    items: Option<mpsc::Sender<T>>,
    /// The thread did not start: no item goes to it any more.
    failed: bool,
}

impl<'a, T: Send + 'static> Lane<'a, T> {
    fn new(threads: &'a dyn ServeThreads, events: mpsc::Sender<Event>, name: &'static str) -> Self {
        Self {
            threads,
            events,
            name,
            items: None,
            failed: false,
        }
    }

    /// Whether its thread started: one more the server waits for.
    fn started(&self) -> bool {
        self.items.is_some()
    }

    /// Sends `item` to the thread, started at the first item with the body `start` makes (called
    /// then only), which takes the items on it, with the mark of its end ([`Leaving`], sent once
    /// the body and all it holds are dropped). The item comes back when there is no thread: with
    /// the error the first time, when it did not start; alone when it failed before, or is gone.
    fn send<B>(&mut self, item: T, start: impl FnOnce() -> B) -> Result<(), (T, Option<io::Error>)>
    where
        B: FnOnce(mpsc::Receiver<T>, &Leaving) + Send + 'static,
    {
        if self.failed {
            return Err((item, None));
        }
        if self.items.is_none() {
            let (items, queue) = mpsc::channel::<T>();
            let events = self.events.clone();
            let body = start();
            let spawned = self.threads.spawn(
                self.name,
                Box::new(move || {
                    // Made on the thread: a thread that never started says nothing.
                    let leaving = Leaving(events);
                    body(queue, &leaving);
                    drop(leaving);
                }),
            );
            if let Err(error) = spawned {
                self.failed = true;
                return Err((item, Some(error)));
            }
            self.items = Some(items);
        }
        // The thread holds the other end as long as the loop sends; should it be gone, the item
        // comes back, as for a thread that never started.
        match &self.items {
            Some(items) => items
                .send(item)
                .map_err(|mpsc::SendError(item)| (item, None)),
            None => Err((item, None)),
        }
    }
}

/// The thread that makes the reads that watch the events of the subscriptions, one at a time,
/// as the loop gives them, each in its time (`pace`): started at the first; a connection that
/// subscribes to nothing starts none.
struct Watcher<'a> {
    lane: Lane<'a, Box<WatchRead>>,
    host: Arc<dyn McpHost>,
    /// When a read may start, shared with the thread: the loop wakes it, and stops it.
    pace: Arc<WatchPace>,
}

impl Watcher<'_> {
    /// The topics watched changed: a read waiting for its period goes now.
    fn wake(&self) {
        self.pace.wake();
    }

    /// The input ended: a read waiting for its period goes without calling the host.
    fn stop(&self) {
        self.pace.stop();
    }

    /// Gives `read` to the thread, started at the first read. A thread that does not start
    /// gives the read back, with its error the first time.
    fn give(&mut self, read: Box<WatchRead>) -> Result<(), (Box<WatchRead>, Option<io::Error>)> {
        let (host, pace) = (&self.host, &self.pace);
        self.lane.send(read, || {
            let host = Arc::clone(host);
            let pace = Arc::clone(pace);
            move |queue, leaving: &Leaving| {
                for mut read in queue {
                    let answered = watch(host.as_ref(), &pace, &mut read);
                    if leaving.0.send(Event::Watched(read, answered)).is_err() {
                        break;
                    }
                }
            }
        })
    }
}

/// What the giver does in the engine for the clients.
enum Return {
    /// The subscriptions of the engine they let go.
    Gives(Vec<Give>),
    /// A job to cancel (`job.cancel`), whose thread of the group did not start.
    Cancel(String),
}

impl Return {
    /// Does it, on the thread that calls it.
    fn done_on(&self, host: &dyn McpHost) {
        match self {
            Self::Gives(gives) => give_back(host, gives),
            Self::Cancel(job) => cancel_job(host, job, None),
        }
    }
}

/// The thread that gives back the subscriptions of the engine the clients let go, one batch at a
/// time, as the loop gives them: a thread of its own, so that a giving back never waits behind a
/// call that waits (`job.wait`, `event.read`) nor holds one of the threads of the calls; started
/// at the first batch. It cancels the jobs the group has no thread for, for the same reason. A
/// thread that does not start leaves both to the loop, which does them itself.
struct Giver<'a> {
    lane: Lane<'a, Return>,
    host: Arc<dyn McpHost>,
}

impl Giver<'_> {
    /// Gives `gives` to the thread, when there is something to give back.
    fn give(&mut self, gives: Vec<Give>) {
        if !gives.is_empty() {
            self.send(Return::Gives(gives));
        }
    }

    /// Has the thread do `item`, started at the first one; on the thread of the caller when it
    /// cannot start, or is gone.
    fn send(&mut self, item: Return) {
        let host = &self.host;
        let sent = self.lane.send(item, || {
            let host = Arc::clone(host);
            move |queue: mpsc::Receiver<Return>, _: &Leaving| {
                for item in queue {
                    item.done_on(host.as_ref());
                }
            }
        });
        if let Err((item, _)) = sent {
            item.done_on(self.host.as_ref());
        }
    }
}

/// Sends [`Event::Gone`] when dropped: the last act of a thread of the server, whether its body
/// returns or unwinds, once everything else it held is dropped.
struct Leaving(mpsc::Sender<Event>);

impl Drop for Leaving {
    fn drop(&mut self) {
        // The loop waits for this event as long as the server runs: nothing else to tell.
        let _unheard = self.0.send(Event::Gone);
    }
}

/// The thread that reads `input`, a message at a time, at most `max` bytes each, until its end
/// or its failure; `input` is dropped when it returns.
fn read_lines(mut input: Box<dyn BufRead + Send>, max: usize, events: &mpsc::Sender<Event>) {
    let mut line = Vec::new();
    loop {
        let event = match read_bounded(input.as_mut(), &mut line, max) {
            Ok(Read::Message) => Event::Message(std::mem::take(&mut line)),
            Ok(Read::TooLong) => Event::TooLong,
            Ok(Read::End) => Event::End,
            Err(error) => Event::Unreadable(error),
        };
        let last = matches!(event, Event::End | Event::Unreadable(_));
        if events.send(event).is_err() || last {
            return;
        }
    }
}

/// One thread of the group: serves calls and cancellations until the loop stops. A failure
/// of the host on one call becomes the answer of that call, and the thread goes on. `host` and
/// `tasks` are dropped when it returns.
fn serve_tasks(
    host: Arc<dyn McpHost>,
    tasks: Arc<Mutex<mpsc::Receiver<Task>>>,
    events: &mpsc::Sender<Event>,
    busy: &AtomicUsize,
) {
    loop {
        let task = tasks.locked().recv();
        match task {
            Ok(Task::Call(call, place)) => {
                let answered = served(host.as_ref(), &call, place);
                busy.fetch_sub(1, Ordering::AcqRel);
                // The loop is gone only when the server stops: nothing to tell.
                let _unheard = events.send(Event::Called(call, answered));
            }
            Ok(Task::Cancel(job)) => {
                cancel_job(host.as_ref(), &job, None);
                busy.fetch_sub(1, Ordering::AcqRel);
            }
            Err(_) => return,
        }
    }
}

/// The group of threads of the plan B: at most `mcp.concurrent_calls` calls with a place, and
/// one thread more for what holds none (a call whose waits were made waits of 0, a
/// cancellation), so that it never waits behind a long wait (`McpSettings::group_threads`). Its
/// threads start as the tasks come, on the threads the caller gives: a connection that calls
/// nothing starts none.
struct Group<'a> {
    threads: &'a dyn ServeThreads,
    host: Arc<dyn McpHost>,
    tasks: mpsc::Sender<Task>,
    queue: Arc<Mutex<mpsc::Receiver<Task>>>,
    events: mpsc::Sender<Event>,
    /// The tasks given and not yet done.
    busy: Arc<AtomicUsize>,
    started: usize,
    most: usize,
}

impl Group<'_> {
    /// Gives `task` to the group, which grows by one thread when all of its threads are taken.
    /// A thread that does not start is the error of the server: the task comes back with it,
    /// never queued for a thread that is not there.
    fn give(&mut self, task: Task) -> Result<(), Refused> {
        let busy = self.busy.load(Ordering::Acquire) + 1;
        if busy > self.started && self.started < self.most {
            let host = Arc::clone(&self.host);
            let queue = Arc::clone(&self.queue);
            let counted = Arc::clone(&self.busy);
            let events = self.events.clone();
            let spawned = self.threads.spawn(
                CALL_THREAD,
                Box::new(move || {
                    // Made on the thread: a thread that never started says nothing.
                    let leaving = Leaving(events);
                    serve_tasks(host, queue, &leaving.0, &counted);
                    // Everything it held goes before it says it is gone.
                    drop(counted);
                    drop(leaving);
                }),
            );
            if let Err(error) = spawned {
                return Err(Refused { error, task });
            }
            self.started += 1;
        }
        self.busy.fetch_add(1, Ordering::AcqRel);
        // The group holds the other end of its queue as long as it lives: a task is never lost.
        let _queued = self.tasks.send(task);
        Ok(())
    }
}

/// A task the group could not take: the thread it needed did not start.
struct Refused {
    error: io::Error,
    task: Task,
}

/// Fixed (format): what a call hears once a thread of the server did not start: the server takes
/// no call more, and returns at the end of its input.
const STOPPING: &str = "this server could not start a thread to serve its calls and takes no \
call more: close its input";

/// The answer of a call once the server takes no call more, to its identifier `id`.
fn stopping(id: &Value) -> Line {
    Line::Bytes(answer_error(id, &RpcError::new(INTERNAL_ERROR, STOPPING)))
}

/// Gives the calls waiting for a place to the group, as places come (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2):
/// a call its client cancelled meanwhile never reaches the host; a call with a place goes;
/// past the places, a call that waits goes with waits of 0 and no place; any other keeps
/// waiting for its place.
fn dispatch(
    server: &mut McpServer,
    places: &Arc<Places>,
    waiting: &mut VecDeque<Box<PreparedCall>>,
    group: &mut Group<'_>,
) -> Result<(), Refused> {
    waiting.retain(|call| {
        if call.is_cancelled() {
            // Ended without an answer, never called: it launched nothing to cancel.
            let _nothing = server.complete(call, None);
            return false;
        }
        true
    });
    while !waiting.is_empty()
        && let Some(place) = places.try_take()
        && let Some(call) = waiting.pop_front()
    {
        group.give(Task::Call(call, Some(place)))?;
    }
    let mut rank = 0;
    while rank < waiting.len() {
        if waiting[rank].waits
            && let Some(mut call) = waiting.remove(rank)
        {
            zero_waits(&mut call);
            group.give(Task::Call(call, None))?;
        } else {
            rank += 1;
        }
    }
    Ok(())
}

/// Serves MCP over a stream of lines (`t3dd mcp`: the standard input and output of the
/// tool), one message per line, until `input` ends and every request read is answered, or
/// cancelled by its client: [`serve_lines_on`] on the threads of the tool ([`StdThreads`]).
pub fn serve_lines(
    server: &mut McpServer,
    input: Box<dyn BufRead + Send>,
    output: &mut dyn Write,
) -> io::Result<()> {
    serve_lines_on(server, input, output, &StdThreads)
}

/// Serves MCP over a stream of lines on the threads `threads` gives (the tool's, or a host's
/// dedicated ones: docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.12.2), one message per line,
/// until `input` ends and every request read is answered, or cancelled by its client.
///
/// The input is read on a thread of its own, at most `mcp.max_message_bytes` a message. Every
/// `tools/call` is served out of the reading loop, by a group of threads started as the calls
/// come (`mcp.concurrent_calls` for the calls with a place, one more for what holds none): the
/// requests that follow are answered meanwhile, in the order their calls end. Past
/// `mcp.concurrent_calls` calls in flight, a call that waits goes with no wait, any other waits
/// for its place. A cancelled call is not answered, and the job it launched is cancelled; a
/// call cancelled before its place never reaches the host. Only answers and notifications are
/// written, never a request of the server (a confirmation is asked by a result).
///
/// The resources and their subscriptions are served alike (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §9.4): a read of
/// the host (a resource, the topics listed, the first read of a subscription) goes to the group,
/// and one thread more, started at the first subscription, makes the read that watches the
/// events of every open subscription; the end of the input answers each open stream, its end
/// (`complete`), once its acknowledgment is written, and waits for that read to end.
///
/// It returns once every thread it started has ended, each counted by the last event it sends:
/// none is left running. A thread that does not start is an error of input and output, returned
/// at the end of the input (the reading thread is not interrupted without `unsafe`). Meanwhile
/// the server takes no call more, and leaves no client without an answer: the call that needed
/// the thread, the calls waiting for a place, and every call read after that would reach the
/// host, hear (`-32603`) that it takes no call more (a call the server refuses itself, of a
/// tool it does not know or with wrong arguments, keeps its usual error); every other message
/// is served as before (a request is answered, a line that is not JSON gets its error, a
/// notification gets nothing), and the calls in flight end as before: answered, or, cancelled
/// by their client, not answered and their job cancelled; a job to cancel whose thread does not
/// start is cancelled by the thread that gives back the subscriptions, or by the loop when that
/// one does not start either: never behind a call that waits. The error returned is that of the first
/// thread that did not start. When the output fails, the server stops at the end of the input,
/// and the lines it had not written are dropped; when the input fails, every answer made is
/// written already (each is written in the turn it is made). Either way the calls in flight are
/// cancelled and answered by no line; a job is cancelled only for a call its client had
/// cancelled.
pub fn serve_lines_on(
    server: &mut McpServer,
    input: Box<dyn BufRead + Send>,
    output: &mut dyn Write,
    threads: &dyn ServeThreads,
) -> io::Result<()> {
    let max = usize::try_from(server.settings().max_message_bytes()).unwrap_or(usize::MAX);
    let most = server.settings().group_threads();
    let places = server.places();
    let (events, received) = mpsc::channel();
    let reading = events.clone();
    threads.spawn(
        READER_THREAD,
        Box::new(move || {
            // Made on the thread: a thread that never started says nothing.
            let leaving = Leaving(reading);
            // The input goes with the reading, before the thread says it is gone.
            read_lines(input, max, &leaving.0);
            drop(leaving);
        }),
    )?;
    let (tasks, queue) = mpsc::channel();
    let mut group = Group {
        threads,
        host: server.host(),
        tasks,
        queue: Arc::new(Mutex::new(queue)),
        events: events.clone(),
        busy: Arc::default(),
        started: 0,
        most,
    };
    let mut watcher = Watcher {
        lane: Lane::new(threads, events.clone(), WATCH_THREAD),
        host: server.host(),
        pace: Arc::default(),
    };
    let mut giver = Giver {
        lane: Lane::new(threads, events, GIVE_THREAD),
        host: server.host(),
    };
    let mut gone = 0;
    let mut running = Threads {
        group: &mut group,
        watcher: &mut watcher,
        giver: &mut giver,
        gone: &mut gone,
    };
    let mut waiting = VecDeque::new();
    let looped = serve_loop(
        server,
        &received,
        output,
        &places,
        &mut running,
        &mut waiting,
    );
    // No line is written any more: what the calls that end now answer goes nowhere.
    let mut unwritten = Vec::new();
    // Stopped by a failure of its input or its output: the calls in flight are cancelled, so
    // that a call the host holds gives its thread back now rather than at the end of its wait;
    // the calls still waiting for a place end as at a stop.
    if looped.is_err() {
        server.cancel_every_call();
        for call in waiting.drain(..) {
            stopped_call(server, &call, &mut unwritten);
        }
    }
    // The group stops when its queue closes, the watcher when its reads do, the giver when its
    // batches do (each batch given it, given back first); then every thread started, the reader,
    // the group, the watcher and the giver, is waited for, each by the last event it sends.
    let started =
        group.started + 1 + usize::from(watcher.lane.started()) + usize::from(giver.lane.started());
    drop(group);
    drop(watcher);
    drop(giver);
    let host = server.host();
    while gone < started {
        match received.recv() {
            Ok(Event::Gone) => gone += 1,
            // A call that ends meanwhile is ended as in a turn of the loop, and leaves the table
            // of the calls in flight; the job of a call its client cancelled is cancelled here,
            // the group being gone.
            Ok(Event::Called(call, answered)) => {
                end_call(server, &call, answered, &mut unwritten, |job| {
                    cancel_job(host.as_ref(), &job, None);
                });
                unwritten.clear();
            }
            // What a read that watches took in the engine is kept, to be given back below.
            Ok(Event::Watched(mut read, answered)) => {
                let mut told = Vec::new();
                server.watched(&mut read, answered.as_ref(), &mut told);
            }
            Ok(_) => {}
            // Each thread holds a sender until it is gone: none is left.
            Err(_) => break,
        }
    }
    // Every thread ended: what the server still holds in the engine is given back here, on the
    // caller's thread, before it returns, whatever the end (the input, its failure, that of the
    // output); at the end of the input, the giver gave back what the last turns let go.
    server.close_subscriptions(&mut Vec::new());
    give_back(host.as_ref(), &server.take_gives());
    looped
}

/// The threads of [`serve_loop`]: the group of the calls, the watcher of the events, and the
/// count of those that ended meanwhile.
struct Threads<'a, 'b> {
    group: &'a mut Group<'b>,
    watcher: &'a mut Watcher<'b>,
    giver: &'a mut Giver<'b>,
    gone: &'a mut usize,
}

/// The reading loop of [`serve_lines_on`]: until the input ended, no call is in flight and no
/// read watches the events, or an error of input or output. Once a thread of the group does not
/// start, the loop takes no call more and serves the rest until the end of its input, then
/// returns that error; once the watcher does not start, no subscription is told anything, and
/// that error is returned at the end of the input.
fn serve_loop(
    server: &mut McpServer,
    received: &mpsc::Receiver<Event>,
    output: &mut dyn Write,
    places: &Arc<Places>,
    threads: &mut Threads<'_, '_>,
    waiting: &mut VecDeque<Box<PreparedCall>>,
) -> io::Result<()> {
    let mut lines = Vec::new();
    let mut notices = Vec::new();
    let mut ended_input = false;
    let mut stopped: Option<io::Error> = None;
    let mut unwatched: Option<io::Error> = None;
    while !(ended_input && server.calls_in_flight() == 0 && !server.watching()) {
        let Ok(event) = received.recv() else {
            break;
        };
        let mut refused = None;
        match event {
            Event::Message(message) if message.iter().all(u8::is_ascii_whitespace) => {}
            Event::Message(message) => match handle(server, &message, &mut lines) {
                Some(Work::Call(call)) if stopped.is_some() => {
                    stopped_call(server, &call, &mut lines);
                }
                Some(Work::Call(call)) => waiting.push_back(call),
                Some(Work::Cancelled(id)) => {
                    if let Some(job) = server.cancel(&id, None) {
                        refused = threads.group.give(Task::Cancel(job)).err();
                    }
                }
                None => {}
            },
            Event::Called(call, answered) => {
                end_call(server, &call, answered, &mut lines, |job| {
                    refused = threads.group.give(Task::Cancel(job)).err();
                });
                // Its answer goes before anything its subscriptions are told.
                if let Some(number) = call.opened() {
                    server.answered(number);
                }
            }
            Event::Watched(mut read, answered) => {
                // The read taken first, then a catalogue the host froze again meanwhile, which
                // tells the streams that asked it: the order of the server on `rmcp`.
                server.watched(&mut read, answered.as_ref(), &mut notices);
                let _unreadable = server.keep_fresh();
            }
            Event::TooLong => lines.push(too_long()),
            Event::End => ended_input = true,
            Event::Unreadable(error) => return Err(error),
            Event::Gone => *threads.gone += 1,
        }
        if stopped.is_none() && refused.is_none() {
            refused = dispatch(server, places, waiting, threads.group).err();
        }
        if let Some(Refused { error, task }) = refused {
            // No call more is taken: the call that needed the thread, and those waiting for a
            // place, hear it now. A job to cancel goes to the giver: every thread of the group may
            // be held by a call that waits.
            match task {
                Task::Call(call, _place) => stopped_call(server, &call, &mut lines),
                Task::Cancel(job) => threads.giver.send(Return::Cancel(job)),
            }
            for call in waiting.drain(..) {
                stopped_call(server, &call, &mut lines);
            }
            stopped.get_or_insert(error);
        }
        if ended_input {
            // Each stream is answered, its end, once its acknowledgment is written (a stream
            // opened as the input ended too); nothing of a subscription is kept, and a read
            // waiting for its period goes without calling the host.
            server.close_subscriptions(&mut notices);
            threads.watcher.stop();
        }
        // What the clients let go in the engine this turn (an unsubscription, a stream ended, an
        // opening refused, the end), given back by the giver, out of the loop and never behind a
        // call that waits; on this thread when the giver cannot start.
        threads.giver.give(server.take_gives());
        if server.take_woken() {
            threads.watcher.wake();
        }
        if let Some(read) = server.next_watch()
            && let Err((mut read, error)) = threads.watcher.give(Box::new(read))
        {
            server.watched(&mut read, None, &mut notices);
            unwatched = unwatched.or(error);
        }
        // The acknowledgment of a stream opened at once is among `lines`, written before the
        // notices of this turn.
        server.handed_now();
        server.take_notices(&mut notices);
        lines.extend(notices.drain(..).map(Line::Bytes));
        for line in lines.drain(..) {
            line.write_to(output)?;
            output.write_all(b"\n")?;
        }
        output.flush()?;
    }
    stopped.or(unwatched).map_or(Ok(()), Err)
}

/// Ends `call`, never served, as the server takes no call more: its answer says so, unless its
/// client cancelled it.
fn stopped_call(server: &mut McpServer, call: &PreparedCall, lines: &mut Vec<Line>) {
    if let Completion::Answer(_) = server.complete(call, None) {
        lines.push(stopping(&call.id));
    }
}

/// One exchange of MCP over HTTP (`POST /mcp`), as the server of HTTP of the tool hands it.
#[derive(Clone, Copy, Debug)]
pub struct HttpExchange<'a> {
    /// The method of HTTP.
    pub method: &'a str,
    /// The header `Mcp-Method`, when the client sent it (`2026-07-28`).
    pub mcp_method: Option<&'a str>,
    /// The header `Mcp-Name`, when the client sent it (`2026-07-28`): the tool of a call.
    pub mcp_name: Option<&'a str>,
    /// What tells the client that sent it from the others, when it says it.
    pub session: Option<&'a ClientSession>,
    /// The body: one message of JSON-RPC.
    pub body: &'a [u8],
}

/// What the server of HTTP answers.
#[derive(Debug, PartialEq, Eq)]
pub struct HttpReply {
    /// The status of HTTP.
    pub status: u16,
    /// The type of the body, when there is one.
    pub content_type: Option<&'static str>,
    /// The body.
    pub body: Vec<u8>,
}

/// The first step of an exchange of HTTP ([`answer_http`]), or what follows its last
/// ([`finish_http`]): its answer, or work to do without holding the server.
pub enum HttpStep {
    /// The answer, whole.
    Answered(HttpReply),
    /// A call of a tool, or the cancellation of the job of a cancelled call:
    /// [`HttpCall::call_host`] calls the host, holding nothing of the server; [`finish_http`]
    /// makes the answer.
    Call(HttpCall),
}

/// What an exchange of HTTP leaves to serve without the server: a call of a tool, or the
/// cancellation of a job. Every one goes to [`HttpCall::call_host`], then [`finish_http`]: the
/// call stays among the calls in flight of the server until then.
pub struct HttpCall {
    work: HttpWork,
    host: Arc<dyn McpHost>,
}

/// What an [`HttpCall`] serves.
enum HttpWork {
    /// A call, its place taken, or the places to wait on for one, or neither for a call whose
    /// waits were made waits of 0.
    Call {
        call: Box<PreparedCall>,
        place: Option<Place>,
        wait_on: Option<Arc<Places>>,
    },
    /// A job to cancel, for the client that is told.
    Cancel(String, Option<ClientSession>),
}

/// What the host answered for an [`HttpCall`].
pub struct HttpCalled(Option<(Box<PreparedCall>, Option<Value>)>);

impl HttpCall {
    /// The number of the call in flight, which [`lose_http`] names; none for a job to cancel.
    pub fn number(&self) -> Option<u64> {
        match &self.work {
            HttpWork::Call { call, .. } => Some(call.number()),
            HttpWork::Cancel(..) => None,
        }
    }

    /// Calls the host: the second step, which holds nothing of the server (a `job.wait` keeps
    /// no other exchange waiting). A call without a place waits for one first, the thread
    /// waiting; a call cancelled meanwhile never reaches the host. The place is given back when
    /// the call ends, however it ends.
    pub fn call_host(self) -> HttpCalled {
        match self.work {
            HttpWork::Call {
                call,
                place,
                wait_on,
            } => {
                // A call its client cancels while it waits leaves the line at once.
                let place = place.or_else(|| {
                    wait_on.and_then(|places| places.take_blocking(|| call.is_cancelled()))
                });
                let answered = served(self.host.as_ref(), &call, place);
                HttpCalled(Some((call, answered)))
            }
            HttpWork::Cancel(job, session) => {
                cancel_job(self.host.as_ref(), &job, session.as_ref());
                HttpCalled(None)
            }
        }
    }
}

/// Fixed (standard): the status of HTTP of an answer, `200 OK` (RFC 9110, §15.3.1).
const HTTP_OK: u16 = 200;
/// Fixed (standard): the status of HTTP of a notification taken, or of a call its client
/// cancelled, `202 Accepted` (RFC 9110, §15.3.3).
const HTTP_ACCEPTED: u16 = 202;
/// Fixed (standard): the status of HTTP of a request refused before it is read, `400 Bad
/// Request` (RFC 9110, §15.5.1): headers that say otherwise than the body, a body longer than
/// `mcp.max_message_bytes`.
const HTTP_BAD_REQUEST: u16 = 400;
/// Fixed (standard): the status of HTTP of a method other than `POST`, `405 Method Not
/// Allowed` (RFC 9110, §15.5.6): this server opens no stream of its own.
const HTTP_METHOD_NOT_ALLOWED: u16 = 405;

/// A reply of HTTP carrying a message of JSON-RPC.
fn json_reply(status: u16, body: Vec<u8>) -> HttpReply {
    HttpReply {
        status,
        // The type of the transport HTTP of MCP, not of a route of the commands
        // (`t3dd_command::JSON_MEDIA_TYPE`): the two may part.
        content_type: Some("application/json"),
        body,
    }
}

/// A reply of HTTP without a body.
fn empty_reply(status: u16) -> HttpReply {
    HttpReply {
        status,
        content_type: None,
        body: Vec::new(),
    }
}

/// The first step of one exchange of MCP over HTTP, under `&mut McpServer`: its answer when it
/// needs no host (`202` for a notification, `400` when the body is longer than
/// `mcp.max_message_bytes` or the headers `Mcp-Method` or `Mcp-Name` say otherwise than it,
/// `405` for any method but `POST`), or the work to serve without the server
/// ([`HttpCall::call_host`]), then [`finish_http`]. Over one answer of HTTP, a notification
/// before the answer (progress, a changed list) is not sent, and the new list is taken as seen:
/// a client of HTTP has no session to be told in, and reads the freshness of its list
/// (`ttlMs`). A call takes one of the places of `mcp.concurrent_calls`, or waits for one in
/// [`HttpCall::call_host`]; past them, a call that waits goes with no wait. The resources are
/// listed and read as calls are; a subscription, which needs a stream, is refused (`-32601`),
/// and the capabilities of the server over HTTP say none.
pub fn answer_http(server: &mut McpServer, exchange: &HttpExchange<'_>) -> HttpStep {
    if exchange.method != "POST" {
        return HttpStep::Answered(empty_reply(HTTP_METHOD_NOT_ALLOWED));
    }
    let max = usize::try_from(server.settings().max_message_bytes()).unwrap_or(usize::MAX);
    if exchange.body.len() > max {
        return HttpStep::Answered(json_reply(HTTP_BAD_REQUEST, too_long().into_bytes()));
    }
    let request: Value = match serde_json::from_slice(exchange.body) {
        Ok(request) => request,
        Err(error) => {
            let error = RpcError::new(PARSE_ERROR, format!("not JSON: {error}"));
            return HttpStep::Answered(json_reply(HTTP_OK, answer_error(&Value::Null, &error)));
        }
    };
    let method = request["method"].as_str();
    // `Mcp-Name` names the tool of a call, the resource of a read.
    let name = match method {
        Some("resources/read") => request["params"]["uri"].as_str(),
        _ => request["params"]["name"].as_str(),
    };
    let mismatch = exchange
        .mcp_method
        .is_some_and(|header| Some(header) != method)
        || exchange.mcp_name.is_some_and(|header| Some(header) != name);
    if mismatch {
        let error = RpcError::new(
            HEADER_MISMATCH,
            "the headers Mcp-Method and Mcp-Name must say what the body says",
        );
        return HttpStep::Answered(json_reply(
            HTTP_BAD_REQUEST,
            answer_error(&request["id"], &error),
        ));
    }
    let mut lines = Vec::new();
    match handle_request(server, &request, false, &mut lines) {
        Some(Work::Call(mut call)) => {
            server.told_by(&mut call, exchange.session);
            let places = server.places();
            let (place, wait_on) = match places.try_take() {
                Some(place) => (Some(place), None),
                None if call.waits => {
                    zero_waits(&mut call);
                    (None, None)
                }
                None => (None, Some(places)),
            };
            return HttpStep::Call(HttpCall {
                work: HttpWork::Call {
                    call,
                    place,
                    wait_on,
                },
                host: server.host(),
            });
        }
        Some(Work::Cancelled(id)) => {
            if let Some(job) = server.cancel(&id, exchange.session) {
                return HttpStep::Call(HttpCall {
                    work: HttpWork::Cancel(job, exchange.session.cloned()),
                    host: server.host(),
                });
            }
        }
        None => {}
    }
    HttpStep::Answered(match lines.pop() {
        Some(last) => json_reply(HTTP_OK, last.into_bytes()),
        None => empty_reply(HTTP_ACCEPTED),
    })
}

/// The connection of the call `number` ([`HttpCall::number`]) ended before its answer, under
/// `&mut McpServer`: its host is told, so that it asks no person for it any more; the job it
/// launched, if any, goes on, since only a cancellation the client sent cancels a job. Its
/// [`HttpCall::call_host`] then ends, and [`finish_http`] answers `202`. Nothing for a call that
/// ended.
pub fn lose_http(server: &mut McpServer, number: u64) {
    server.lose_call(number);
}

/// The last step of an exchange of HTTP, under `&mut McpServer`: the answer of the call the
/// host answered; `202` for a cancellation, or a call its client cancelled (no answer), after
/// the cancellation of the job that call launched, given as one more step to serve without the
/// server.
pub fn finish_http(server: &mut McpServer, called: HttpCalled) -> HttpStep {
    let Some((call, answered)) = called.0 else {
        return HttpStep::Answered(empty_reply(HTTP_ACCEPTED));
    };
    let mut lines = Vec::new();
    if let Some(job) = ended(server, &call, answered, &mut lines) {
        return HttpStep::Call(HttpCall {
            work: HttpWork::Cancel(job, call.session.clone()),
            host: server.host(),
        });
    }
    // The answer is the last line; a cancelled call has none.
    HttpStep::Answered(match lines.pop() {
        Some(answer) => json_reply(HTTP_OK, answer.into_bytes()),
        None => empty_reply(HTTP_ACCEPTED),
    })
}
