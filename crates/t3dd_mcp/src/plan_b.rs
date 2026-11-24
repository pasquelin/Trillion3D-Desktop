//! The plan B (docs/design/commandes.md §3.12.2): a minimal server of ours, JSON-RPC 2.0 over
//! standard input and output and over HTTP, with only what the revision `2026-07-28` asks of
//! a server of tools (and the handshake of `2025-11-25`). It shares everything else with the
//! server on `rmcp`: the pages, the tools, the results.

use std::io::{self, BufRead, Write};
use std::sync::{Arc, mpsc};

use serde_json::{Value, json};

use crate::server::{
    HEADER_MISMATCH, INVALID_REQUEST, LIST_CHANGED, LIST_TAIL, METHOD_NOT_FOUND, McpServer,
    PARSE_ERROR, PreparedCall, RpcError, ToolOutcome, WaitSlot, answer, answer_error, list_body,
    list_head, perform, progress_notification, request_revision,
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

/// A `job.wait` handed out of the reading loop: its call and its place.
pub(crate) struct Deferred {
    call: PreparedCall,
    slot: WaitSlot,
}

/// What one message left for the loop that read it: the waits to serve out of it, and the
/// requests the client cancelled.
#[derive(Default)]
pub(crate) struct Left {
    handed: Vec<Deferred>,
    cancelled: Vec<Value>,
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

/// The answer of `tools/call` to `id`, and the notifications before it; a `job.wait` that
/// waits is left for a thread of its own.
fn tools_call(
    server: &mut McpServer,
    id: &Value,
    params: &Value,
    lines: &mut Vec<Line>,
    left: &mut Left,
) {
    let prepared = request_revision(params).and_then(|_| {
        if server.refresh()? {
            lines.push(Line::Bytes(LIST_CHANGED.to_vec()));
        }
        server.prepare(id, params)
    });
    let mut call = match prepared {
        Ok(call) => call,
        Err(error) => {
            lines.push(Line::Bytes(answer_error(id, &error)));
            return;
        }
    };
    if let Some(slot) = server.admit_wait(&mut call) {
        left.handed.push(Deferred { call, slot });
        return;
    }
    let outcome = server.run(&call);
    outcome_lines(id, outcome, call.latest, lines);
}

/// What the server writes for one message it read: nothing for a notification.
pub(crate) fn handle(
    server: &mut McpServer,
    message: &[u8],
    lines: &mut Vec<Line>,
    left: &mut Left,
) {
    match serde_json::from_slice(message) {
        Ok(request) => handle_request(server, &request, lines, left),
        Err(error) => lines.push(not_json(&error)),
    }
}

/// The answer to a message that is not JSON.
fn not_json(error: &serde_json::Error) -> Line {
    let error = RpcError::new(PARSE_ERROR, format!("not JSON: {error}"));
    Line::Bytes(answer_error(&Value::Null, &error))
}

/// What the server writes for one message already read as JSON: nothing for a notification.
fn handle_request(
    server: &mut McpServer,
    request: &Value,
    lines: &mut Vec<Line>,
    left: &mut Left,
) {
    let Some(method) = request["method"].as_str() else {
        let error = RpcError::new(
            INVALID_REQUEST,
            "a request of JSON-RPC 2.0 names its method",
        );
        lines.push(Line::Bytes(answer_error(&request["id"], &error)));
        return;
    };
    let params = &request["params"];
    // A notification has no identifier and gets no answer. A cancelled request: the job it
    // launched is cancelled, a wait it holds is not answered; the others change nothing here.
    let Some(id) = request
        .get("id")
        .filter(|id| id.is_string() || id.is_number())
    else {
        if method == "notifications/cancelled" && !server.cancelled(&params["requestId"]) {
            left.cancelled.push(params["requestId"].clone());
        }
        return;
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
        "tools/call" => tools_call(server, id, params, lines, left),
        _ => {
            let error = RpcError::new(
                METHOD_NOT_FOUND,
                format!("this server does not serve {method}"),
            );
            lines.push(Line::Bytes(answer_error(id, &error)));
        }
    }
}

/// What reaches the loop of [`serve_lines`]: a line read, the end or a failure of the input,
/// or the envelope of a wait served out of the loop.
enum Event {
    Line(Vec<u8>),
    End,
    Unreadable(io::Error),
    Waited(Box<Deferred>, Vec<u8>),
}

/// Serves MCP over a stream of lines (`t3dd mcp`: the standard input and output of the
/// tool), one message per line, until `input` ends and every wait is answered.
///
/// The input is read on a thread of its own, and each `job.wait` that waits is served on a
/// thread of its own too (at most `mcp.followed_jobs` at once): the requests that follow are
/// answered meanwhile. When the output fails, the server stops at the end of the input.
pub fn serve_lines(
    server: &mut McpServer,
    input: &mut (dyn BufRead + Send),
    output: &mut dyn Write,
) -> io::Result<()> {
    std::thread::scope(|scope| {
        let (events, received) = mpsc::channel();
        let reading = events.clone();
        scope.spawn(move || {
            loop {
                let mut message = Vec::new();
                let event = match input.read_until(b'\n', &mut message) {
                    Ok(0) => Event::End,
                    Ok(_) => Event::Line(message),
                    Err(error) => Event::Unreadable(error),
                };
                let last = !matches!(event, Event::Line(_));
                if reading.send(event).is_err() || last {
                    return;
                }
            }
        });
        let host = server.host();
        let mut lines = Vec::new();
        let mut left = Left::default();
        // The requests whose wait is served out of the loop, and those the client cancelled.
        let mut waiting: Vec<Value> = Vec::new();
        let mut cancelled: Vec<Value> = Vec::new();
        let mut ended = false;
        while !(ended && waiting.is_empty()) {
            let Ok(event) = received.recv() else {
                break;
            };
            match event {
                Event::Line(message) if message.iter().all(u8::is_ascii_whitespace) => {}
                Event::Line(message) => {
                    handle(server, &message, &mut lines, &mut left);
                    cancelled.extend(left.cancelled.drain(..).filter(|id| waiting.contains(id)));
                    for deferred in left.handed.drain(..) {
                        waiting.push(deferred.call.id.clone());
                        let host = Arc::clone(&host);
                        let events = events.clone();
                        scope.spawn(move || {
                            let answered = perform(host.as_ref(), &deferred.call);
                            // The loop is gone only when the server stops: nothing to tell.
                            let _unheard = events.send(Event::Waited(Box::new(deferred), answered));
                        });
                    }
                }
                Event::Waited(deferred, answered) => {
                    let Deferred { call, slot } = *deferred;
                    drop(slot);
                    waiting.retain(|id| *id != call.id);
                    if let Some(rank) = cancelled.iter().position(|id| *id == call.id) {
                        cancelled.swap_remove(rank);
                    } else {
                        let outcome = server.finish(&call, &answered);
                        outcome_lines(&call.id, outcome, call.latest, &mut lines);
                    }
                }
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

/// The status of HTTP of an answer.
const HTTP_OK: u16 = 200;
/// The status of HTTP of a notification taken.
const HTTP_ACCEPTED: u16 = 202;
/// The status of HTTP of a request whose headers say otherwise than its body.
const HTTP_BAD_REQUEST: u16 = 400;
/// The status of HTTP of a method other than `POST`: this server opens no stream of its own.
const HTTP_METHOD_NOT_ALLOWED: u16 = 405;

/// Answers one exchange of MCP over HTTP: the answer in JSON (a notification of progress is
/// not sent over a single answer), `202` for a notification, `400` when the headers
/// `Mcp-Method` or `Mcp-Name` say otherwise than the body, `405` for any method but `POST`.
/// A `job.wait` is answered within its exchange.
pub fn answer_http(server: &mut McpServer, exchange: &HttpExchange<'_>) -> HttpReply {
    if exchange.method != "POST" {
        return HttpReply {
            status: HTTP_METHOD_NOT_ALLOWED,
            content_type: None,
            body: Vec::new(),
        };
    }
    let mut lines = Vec::new();
    let mut left = Left::default();
    // The body is read once: for the headers, then for the request itself.
    match serde_json::from_slice::<Value>(exchange.body) {
        Ok(request) => {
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
                return HttpReply {
                    status: HTTP_BAD_REQUEST,
                    content_type: Some("application/json"),
                    body: answer_error(&request["id"], &error),
                };
            }
            handle_request(server, &request, &mut lines, &mut left);
        }
        Err(error) => lines.push(not_json(&error)),
    }
    for Deferred { call, slot } in left.handed {
        let answered = perform(server.host().as_ref(), &call);
        drop(slot);
        let outcome = server.finish(&call, &answered);
        outcome_lines(&call.id, outcome, call.latest, &mut lines);
    }
    // Over one answer of HTTP, only the answer itself goes: the last message.
    match lines.pop() {
        Some(last) => HttpReply {
            status: HTTP_OK,
            content_type: Some("application/json"),
            body: last.into_bytes(),
        },
        None => HttpReply {
            status: HTTP_ACCEPTED,
            content_type: None,
            body: Vec::new(),
        },
    }
}
