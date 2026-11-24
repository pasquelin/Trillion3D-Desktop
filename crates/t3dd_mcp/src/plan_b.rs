//! The plan B (docs/design/commandes.md §3.12.2): a minimal server of ours, JSON-RPC 2.0 over
//! standard input and output and over HTTP, with only what the revision `2026-07-28` asks of
//! a server of tools (and the handshake of `2025-11-25`). It shares everything else with the
//! server on `rmcp`: the pages, the tools, the results.

use std::io::{self, BufRead, Write};
use std::sync::Arc;

use serde_json::{Value, json};

use crate::server::{
    HEADER_MISMATCH, INVALID_REQUEST, LIST_CHANGED, LIST_TAIL, METHOD_NOT_FOUND, McpServer,
    PARSE_ERROR, RpcError, answer, answer_error, list_body, list_head, progress_notification,
    request_revision,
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

/// The answer of `tools/call` to `id`, and the notifications before it.
fn tools_call(server: &mut McpServer, id: &Value, params: &Value, lines: &mut Vec<Line>) {
    let answered = request_revision(params).and_then(|latest| {
        if server.refresh()? {
            lines.push(Line::Bytes(LIST_CHANGED.to_vec()));
        }
        Ok((server.call_tool(params)?, latest))
    });
    match answered {
        Ok((tool, latest)) => {
            lines.extend(progress_notification(&tool).map(Line::Bytes));
            let mut result = tool.to_result();
            if latest {
                result["resultType"] = Value::from("complete");
            }
            lines.push(Line::Bytes(answer(id, &result)));
        }
        Err(error) => lines.push(Line::Bytes(answer_error(id, &error))),
    }
}

/// What the server writes for one message it read: nothing for a notification.
pub(crate) fn handle(server: &mut McpServer, message: &[u8], lines: &mut Vec<Line>) {
    let request: Value = match serde_json::from_slice(message) {
        Ok(request) => request,
        Err(error) => {
            let error = RpcError::new(PARSE_ERROR, format!("not JSON: {error}"));
            lines.push(Line::Bytes(answer_error(&Value::Null, &error)));
            return;
        }
    };
    let Some(method) = request["method"].as_str() else {
        let error = RpcError::new(
            INVALID_REQUEST,
            "a request of JSON-RPC 2.0 names its method",
        );
        lines.push(Line::Bytes(answer_error(&request["id"], &error)));
        return;
    };
    // A notification has no identifier and gets no answer: those of the client (initialized,
    // cancelled, progress) change nothing here, every call being answered before the next.
    let Some(id) = request
        .get("id")
        .filter(|id| id.is_string() || id.is_number())
    else {
        return;
    };
    let params = &request["params"];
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
        "tools/call" => tools_call(server, id, params, lines),
        _ => {
            let error = RpcError::new(
                METHOD_NOT_FOUND,
                format!("this server does not serve {method}"),
            );
            lines.push(Line::Bytes(answer_error(id, &error)));
        }
    }
}

/// Serves MCP over a stream of lines (`t3dd mcp`: the standard input and output of the
/// tool), one message per line, until `input` ends.
pub fn serve_lines(
    server: &mut McpServer,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> io::Result<()> {
    let mut message = Vec::new();
    let mut lines = Vec::new();
    loop {
        message.clear();
        if input.read_until(b'\n', &mut message)? == 0 {
            return Ok(());
        }
        if message.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        handle(server, &message, &mut lines);
        for line in lines.drain(..) {
            line.write_to(output)?;
            output.write_all(b"\n")?;
        }
        output.flush()?;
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
pub fn answer_http(server: &mut McpServer, exchange: &HttpExchange<'_>) -> HttpReply {
    if exchange.method != "POST" {
        return HttpReply {
            status: HTTP_METHOD_NOT_ALLOWED,
            content_type: None,
            body: Vec::new(),
        };
    }
    if let Ok(request) = serde_json::from_slice::<Value>(exchange.body) {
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
    }
    let mut lines = Vec::new();
    handle(server, exchange.body, &mut lines);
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
