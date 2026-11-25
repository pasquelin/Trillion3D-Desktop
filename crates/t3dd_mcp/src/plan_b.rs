//! The plan B (docs/design/commandes.md §3.12.2, amendments 26 to 28): a minimal server of
//! ours, JSON-RPC 2.0 over standard input and output and over HTTP, with only what the
//! revision `2026-07-28` asks of a server of tools (and the handshake of `2025-11-25`). It
//! shares everything else with the server on `rmcp`: the pages, the tools, the results.

use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use serde_json::{Value, json};

use crate::host::McpHost;
use crate::server::{
    CallSlot, HEADER_MISMATCH, INVALID_REQUEST, LIST_CHANGED, LIST_TAIL, METHOD_NOT_FOUND,
    McpServer, PARSE_ERROR, PreparedCall, RpcError, ToolOutcome, answer, answer_error, call_failed,
    cancel_job, list_body, list_head, progress_notification, request_revision, served,
};

/// One message the server writes: bytes already made, or the answer of `tools/list` whose
/// page is written as it was serialized.
pub(crate) enum Line {
    /// A message whole.
    Bytes(Vec<u8>),
    /// The answer of `tools/list`: its head, its page, its tail.
    List {
        head: Vec<u8>,
        page: Arc<[u8]>,
        latest: bool,
    },
}

impl Line {
    /// Writes the message to `output`, without its line break: the page goes as it was
    /// serialized, never copied into another buffer first.
    pub(crate) fn write_to(&self, output: &mut dyn Write) -> io::Result<()> {
        match self {
            Self::Bytes(bytes) => output.write_all(bytes),
            Self::List { head, page, latest } => {
                output.write_all(head)?;
                output.write_all(list_body(page, *latest))?;
                output.write_all(LIST_TAIL)
            }
        }
    }

    /// The message, as one buffer: for an answer of HTTP, which goes whole.
    pub(crate) fn into_bytes(self) -> Vec<u8> {
        match self {
            Self::Bytes(bytes) => bytes,
            Self::List { head, page, latest } => {
                let body = list_body(&page, latest);
                let mut bytes = head;
                bytes.reserve(body.len() + LIST_TAIL.len());
                bytes.extend_from_slice(body);
                bytes.extend_from_slice(LIST_TAIL);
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
        if line.len() + taken > max {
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
/// skipped to its line break without being kept (amendment 28, point 2).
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
        "this message is longer than mcp.max_message_bytes",
    );
    Line::Bytes(answer_error(&Value::Null, &error))
}

/// What one message leaves to the loop that read it, beyond the lines it writes now.
pub(crate) enum Work {
    /// A call of a tool, to serve out of the loop.
    Call(PreparedCall),
    /// A request the client cancelled.
    Cancelled(Value),
}

/// The answer of `tools/list` to `id`, and the notification of a changed list before it.
pub(crate) fn tools_list(
    server: &mut McpServer,
    id: &Value,
    params: &Value,
    lines: &mut Vec<Line>,
) {
    let page = request_revision(params).and_then(|latest| {
        if server.refresh()? {
            lines.push(Line::Bytes(LIST_CHANGED.to_vec()));
        }
        let cursor = params["cursor"].as_str();
        Ok((server.tools_page(cursor)?, latest))
    });
    lines.push(match page {
        Ok((page, latest)) => Line::List {
            head: list_head(id, latest),
            page,
            latest,
        },
        Err(error) => Line::Bytes(answer_error(id, &error)),
    });
}

/// The messages of the outcome of a call to `id`: the notification of progress, then the
/// answer.
fn outcome_lines(
    id: &Value,
    outcome: Result<ToolOutcome, RpcError>,
    latest: bool,
    lines: &mut Vec<Line>,
) {
    match outcome {
        Ok(ToolOutcome::Answer(tool)) => {
            lines.extend(progress_notification(&tool).map(Line::Bytes));
            let mut result = tool.into_result();
            if latest {
                result["resultType"] = Value::from("complete");
            }
            lines.push(Line::Bytes(answer(id, &result)));
        }
        Ok(ToolOutcome::InputRequired(result)) => lines.push(Line::Bytes(answer(id, &result))),
        Err(error) => lines.push(Line::Bytes(answer_error(id, &error))),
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
    if server.refresh().unwrap_or(false) {
        lines.push(Line::Bytes(LIST_CHANGED.to_vec()));
    }
    match server.prepare(id, params) {
        Ok(call) => Some(Work::Call(call)),
        Err(error) => {
            lines.push(Line::Bytes(answer_error(id, &error)));
            None
        }
    }
}

/// What the server writes now for one message, and what it leaves to its loop.
pub(crate) fn handle(
    server: &mut McpServer,
    message: &[u8],
    lines: &mut Vec<Line>,
) -> Option<Work> {
    match serde_json::from_slice::<Value>(message) {
        Ok(request) => handle_request(server, &request, lines),
        Err(error) => {
            let error = RpcError::new(PARSE_ERROR, format!("not JSON: {error}"));
            lines.push(Line::Bytes(answer_error(&Value::Null, &error)));
            None
        }
    }
}

/// What the server writes now for one message already read as JSON, and what it leaves to
/// its loop: nothing written for a notification.
fn handle_request(server: &mut McpServer, request: &Value, lines: &mut Vec<Line>) -> Option<Work> {
    let Some(method) = request["method"].as_str() else {
        let error = RpcError::new(
            INVALID_REQUEST,
            "a request of JSON-RPC 2.0 names its method",
        );
        lines.push(Line::Bytes(answer_error(&request["id"], &error)));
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
    match method {
        "initialize" => {
            let requested = params["protocolVersion"].as_str().unwrap_or_default();
            lines.push(Line::Bytes(answer(id, &McpServer::initialize(requested))));
        }
        "server/discover" => {
            let discovered = request_revision(params).map(|_| server.discover());
            lines.push(Line::Bytes(match discovered {
                Ok(result) => answer(id, &result),
                Err(error) => answer_error(id, &error),
            }));
        }
        "ping" => lines.push(Line::Bytes(answer(id, &json!({})))),
        "tools/list" => tools_list(server, id, params, lines),
        "tools/call" => return tools_call(server, id, params, lines),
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

/// The answer of a call the host never gave: its thread failed.
fn lost(id: &Value) -> Line {
    Line::Bytes(answer_error(id, &call_failed()))
}

/// What the loop does with a call the host `answered` (`None` when its call failed): its
/// answer; when the client cancelled it meanwhile, no answer, and the job it launched, to
/// cancel.
fn conclude(
    server: &mut McpServer,
    call: &PreparedCall,
    answered: Option<Vec<u8>>,
    cancelled: bool,
    lines: &mut Vec<Line>,
) -> Option<String> {
    let outcome = answered.map(|answered| server.finish(call, &answered));
    if cancelled {
        return server.take_followed(&call.id);
    }
    match outcome {
        Some(outcome) => outcome_lines(&call.id, outcome, call.latest, lines),
        None => lines.push(lost(&call.id)),
    }
    None
}

/// What the group of threads of the calls is given.
enum Task {
    /// A call of a tool, with its place.
    Call(Box<PreparedCall>, CallSlot),
    /// A job to cancel (`job.cancel`).
    Cancel(String),
}

/// What reaches the loop of [`serve_lines`].
enum Event {
    /// A message read.
    Message(Vec<u8>),
    /// A message longer than `mcp.max_message_bytes`, skipped.
    TooLong,
    /// The end of the input.
    End,
    /// The input failed.
    Unreadable(io::Error),
    /// The envelope of a call served out of the loop, or `None` when its thread failed.
    Called(Box<PreparedCall>, Option<Vec<u8>>),
}

/// One thread of the group: serves calls and cancellations until the loop stops. A failure
/// of the host on one call becomes the answer of that call, and the thread goes on.
fn serve_tasks(
    host: &dyn McpHost,
    tasks: &Mutex<mpsc::Receiver<Task>>,
    events: &mpsc::Sender<Event>,
) {
    loop {
        let task = tasks.lock().unwrap_or_else(PoisonError::into_inner).recv();
        match task {
            Ok(Task::Call(call, slot)) => {
                let answered = served(host, &call, slot);
                // The loop is gone only when the server stops: nothing to tell.
                let _unheard = events.send(Event::Called(call, answered));
            }
            Ok(Task::Cancel(job)) => cancel_job(host, &job),
            Err(_) => return,
        }
    }
}

/// Serves MCP over a stream of lines (`t3dd mcp`: the standard input and output of the
/// tool), one message per line, until `input` ends and every call is answered.
///
/// The input is read on a thread of its own, at most `mcp.max_message_bytes` a message. Every
/// `tools/call` is served out of the reading loop, by a group of at most
/// `mcp.concurrent_calls` threads, started as the calls come: the requests that follow are
/// answered meanwhile. Past that many calls in flight, a call that waits is served with no
/// wait, any other waits for its place. A cancelled call
/// is not answered, and the job it launched is cancelled. When the output fails, the server
/// stops at the end of the input (the reading thread is not interrupted without `unsafe`).
pub fn serve_lines(
    server: &mut McpServer,
    input: &mut (dyn BufRead + Send),
    output: &mut dyn Write,
) -> io::Result<()> {
    let max = usize::try_from(server.settings().max_message_bytes()).unwrap_or(usize::MAX);
    let threads = usize::try_from(server.settings().concurrent_calls()).unwrap_or(1);
    let host = server.host();
    std::thread::scope(|scope| {
        let (events, received) = mpsc::channel();
        let reading = events.clone();
        scope.spawn(move || {
            let mut line = Vec::new();
            loop {
                let event = match read_bounded(input, &mut line, max) {
                    Ok(Read::Message) => Event::Message(std::mem::take(&mut line)),
                    Ok(Read::TooLong) => Event::TooLong,
                    Ok(Read::End) => Event::End,
                    Err(error) => Event::Unreadable(error),
                };
                let last = matches!(event, Event::End | Event::Unreadable(_));
                if reading.send(event).is_err() || last {
                    return;
                }
            }
        });
        let (tasks, queue) = mpsc::sync_channel::<Task>(threads);
        let queue = Arc::new(Mutex::new(queue));
        // The group grows when its threads are all taken, up to `mcp.concurrent_calls`: a
        // connection that calls nothing starts none. `busy` counts the task about to be sent: a
        // cancellation never waits behind a long wait while the group may still grow.
        let mut started = 0;
        let mut grow = |busy: usize| {
            if started < busy && started < threads {
                started += 1;
                let (host, queue, events) = (Arc::clone(&host), Arc::clone(&queue), events.clone());
                scope.spawn(move || serve_tasks(host.as_ref(), &queue, &events));
            }
        };
        let mut lines = Vec::new();
        // The requests served out of the loop, and those of them the client cancelled.
        let mut in_flight: Vec<Value> = Vec::new();
        let mut cancelled: Vec<Value> = Vec::new();
        let mut ended = false;
        let looped = (|| {
            while !(ended && in_flight.is_empty()) {
                let Ok(event) = received.recv() else {
                    break;
                };
                match event {
                    Event::Message(message) if message.iter().all(u8::is_ascii_whitespace) => {}
                    Event::Message(message) => match handle(server, &message, &mut lines) {
                        Some(Work::Call(mut call)) => match server.admit(&mut call) {
                            Some(slot) => {
                                in_flight.push(call.id.clone());
                                grow(in_flight.len());
                                // Past the threads and the queue, the loop waits for a thread.
                                if tasks.send(Task::Call(Box::new(call), slot)).is_err() {
                                    break;
                                }
                            }
                            // Past `mcp.concurrent_calls`, a wait made a wait of 0, served now.
                            None => {
                                let answered = served(host.as_ref(), &call, ());
                                conclude(server, &call, answered, false, &mut lines);
                            }
                        },
                        Some(Work::Cancelled(id)) => {
                            if in_flight.contains(&id) {
                                if !cancelled.contains(&id) {
                                    cancelled.push(id);
                                }
                            } else if let Some(job) = server.take_followed(&id) {
                                grow(in_flight.len() + 1);
                                if tasks.send(Task::Cancel(job)).is_err() {
                                    break;
                                }
                            }
                        }
                        None => {}
                    },
                    Event::Called(call, answered) => {
                        if let Some(rank) = in_flight.iter().position(|id| *id == call.id) {
                            in_flight.swap_remove(rank);
                        }
                        let was_cancelled = cancelled.contains(&call.id);
                        cancelled.retain(|id| *id != call.id);
                        if let Some(job) =
                            conclude(server, &call, answered, was_cancelled, &mut lines)
                        {
                            grow(in_flight.len() + 1);
                            if tasks.send(Task::Cancel(job)).is_err() {
                                break;
                            }
                        }
                    }
                    Event::TooLong => lines.push(too_long()),
                    Event::End => ended = true,
                    Event::Unreadable(error) => return Err(error),
                }
                for line in lines.drain(..) {
                    line.write_to(output)?;
                    output.write_all(b"\n")?;
                }
                output.flush()?;
            }
            Ok(())
        })();
        // The group stops when its queue closes.
        drop(tasks);
        looped
    })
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

/// The first step of an exchange of HTTP ([`answer_http`]): its answer, or a call of a tool to
/// serve without holding the server.
pub enum HttpStep {
    /// The answer, whole.
    Answered(HttpReply),
    /// A call of a tool: [`HttpCall::call_host`] calls the host, holding nothing of the
    /// server; [`finish_http`] makes the answer.
    Call(HttpCall),
}

/// What an exchange of HTTP leaves to serve without the server: a call of a tool with its
/// place among the calls served, or the cancellation of a job.
pub struct HttpCall {
    work: HttpWork,
    host: Arc<dyn McpHost>,
}

/// What an [`HttpCall`] serves.
enum HttpWork {
    Call(Box<PreparedCall>, Option<CallSlot>),
    Cancel(String),
}

/// What the host answered for an [`HttpCall`].
pub struct HttpCalled(Option<(Box<PreparedCall>, Option<Vec<u8>>)>);

impl HttpCall {
    /// Calls the host: the second step, which holds nothing of the server (a `job.wait` keeps
    /// no other exchange waiting). The place of a call is given back when it ends, however it
    /// ends.
    pub fn call_host(self) -> HttpCalled {
        match self.work {
            HttpWork::Call(call, slot) => {
                let answered = served(self.host.as_ref(), &call, slot);
                HttpCalled(Some((call, answered)))
            }
            HttpWork::Cancel(job) => {
                cancel_job(self.host.as_ref(), &job);
                HttpCalled(None)
            }
        }
    }
}

/// The status of HTTP of an answer.
const HTTP_OK: u16 = 200;
/// The status of HTTP of a notification taken.
const HTTP_ACCEPTED: u16 = 202;
/// The status of HTTP of a request refused before it is read: headers that say otherwise than
/// the body, a body longer than `mcp.max_message_bytes`.
const HTTP_BAD_REQUEST: u16 = 400;
/// The status of HTTP of a method other than `POST`: this server opens no stream of its own.
const HTTP_METHOD_NOT_ALLOWED: u16 = 405;

/// A reply of HTTP carrying a message of JSON-RPC.
fn json_reply(status: u16, body: Vec<u8>) -> HttpReply {
    HttpReply {
        status,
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
/// `405` for any method but `POST`), or the call of a tool to serve without the server
/// ([`HttpCall::call_host`]), then [`finish_http`]. Over one answer of HTTP, a notification
/// before the answer (progress, a changed list) is not sent, and the new list is taken as seen:
/// a client of HTTP has no session to be told in, and reads the freshness of its list
/// (`ttlMs`). Past `mcp.concurrent_calls` calls in flight, a call that waits is served with no
/// wait.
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
    let name = request["params"]["name"].as_str();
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
    match handle_request(server, &request, &mut lines) {
        Some(Work::Call(mut call)) => {
            let slot = server.admit(&mut call);
            return HttpStep::Call(HttpCall {
                work: HttpWork::Call(Box::new(call), slot),
                host: server.host(),
            });
        }
        Some(Work::Cancelled(id)) => {
            if let Some(job) = server.take_followed(&id) {
                return HttpStep::Call(HttpCall {
                    work: HttpWork::Cancel(job),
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

/// The last step of an exchange of HTTP, under `&mut McpServer`: the answer of the call the
/// host answered (`202` for a cancellation, which is not answered).
pub fn finish_http(server: &mut McpServer, called: HttpCalled) -> HttpReply {
    let Some((call, answered)) = called.0 else {
        return empty_reply(HTTP_ACCEPTED);
    };
    let mut lines = Vec::new();
    conclude(server, &call, answered, false, &mut lines);
    json_reply(
        HTTP_OK,
        lines.pop().map(Line::into_bytes).unwrap_or_default(),
    )
}
