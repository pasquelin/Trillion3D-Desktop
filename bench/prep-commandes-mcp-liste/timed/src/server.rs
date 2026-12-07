//! The three servers, each over standard input and output and over HTTP in streams:
//!
//! - `rmcp`: a `ServerHandler` whose `list_tools` gives a page of a list already built (cloned
//!   from the catalogue in memory), and whose `call_tool` answers the echo tool; over HTTP, the
//!   service of `rmcp` (`StreamableHttpService`, without session, answers in JSON) served by
//!   `hyper`;
//! - `bytes`: the plan B, the same answers serialized once (pages of `tools/list`, each with its
//!   closing brace), served by `hyper` on the same path (the head of the answer, then the page,
//!   not copied), or written on the same output (head and page in one buffer kept from a
//!   request to the next, written at once);
//! - `serialize`: a witness of ours, without `rmcp`, that builds the page asked for and
//!   serializes it by `serde_json` at each request, from the same types, in a buffer of its
//!   own, on the same paths.
//!
//! Our two servers read the request (method, identifier, cursor or tool and arguments,
//! metadata) and check what `rmcp` checks of it.
//!
//! Every request is timed on the server's side: from its first byte read (standard input) or
//! from the call of the service (HTTP) to the last byte of its answer handed to the output
//! (the line break, on standard output; the end of the body, over HTTP);
//! with the allocations of the process meanwhile in the build that counts them. The records
//! are written in the order of the requests: to the `--stats` file at the end of standard
//! input, or as the answer to `GET /stats`.

use crate::catalog::{self, ECHO};
use bench_runner::whole_nanos;
use bytes::Bytes;
use http::{Request, Response, header};
use http_body::{Body, Frame, SizeHint};
use http_body_util::BodyExt;
use http_body_util::combinators::BoxBody;
use prep_commandes_probe::{Allocations, allocations};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, InitializeResult,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::StreamableHttpService;
use rmcp::transport::common::http_header::{EVENT_STREAM_MIME_TYPE, JSON_MIME_TYPE};
use rmcp::transport::streamable_http_server::StreamableHttpServerConfig;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::io::Write;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, ReadBuf};

/// What one request cost the server.
#[derive(Clone, Copy, Default)]
pub struct Record {
    pub server_ns: u64,
    pub bytes_out: u64,
    pub allocations: Option<Allocations>,
}

/// The requests of a server, in their order; and the one being served.
#[derive(Default)]
pub struct Records {
    done: Mutex<Vec<Record>>,
    open: Mutex<Option<(Instant, Option<Allocations>)>>,
}

impl Records {
    fn begin(&self) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if open.is_none() {
            *open = Some((Instant::now(), allocations()));
        }
    }

    fn end(&self, bytes_out: u64) {
        let begun = self
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some((start, before)) = begun {
            let server_ns = whole_nanos(start.elapsed());
            let after = allocations();
            self.done
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(Record {
                    server_ns,
                    bytes_out,
                    allocations: before.zip(after).map(|(b, a)| a.since(&b)),
                });
        }
    }

    /// The records so far, as JSON, and none kept.
    pub fn take_json(&self) -> Value {
        let done = std::mem::take(&mut *self.done.lock().unwrap_or_else(PoisonError::into_inner));
        Value::Array(
            done.iter()
                .map(|r| {
                    json!({
                        "server_ns": r.server_ns,
                        "bytes_out": r.bytes_out,
                        "allocations": r.allocations.map(|a| a.allocations),
                        "reallocations": r.allocations.map(|a| a.reallocations),
                        "bytes_allocated": r.allocations.map(|a| a.bytes),
                    })
                })
                .collect(),
        )
    }
}

/// The answer of the echo tool: its arguments, as the structured result and as a text.
pub fn echo_result(arguments: Value) -> CallToolResult {
    let mut result = CallToolResult::success(vec![ContentBlock::text(arguments.to_string())]);
    result.structured_content = Some(arguments);
    result
}

/// The server of `rmcp`.
#[derive(Clone)]
pub struct Catalogue {
    tools: Arc<Vec<Tool>>,
    page: usize,
    ttl_ms: u64,
}

impl ServerHandler for Catalogue {
    fn get_info(&self) -> ServerConfig {
        InitializeResult::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let cursor = request.as_ref().and_then(|r| r.cursor.as_deref());
        catalog::page(&self.tools, cursor, self.page, self.ttl_ms)
            .map_err(|e| ErrorData::invalid_params(e, None))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if request.name != ECHO {
            return Err(ErrorData::invalid_params(
                format!("unknown tool {}", request.name),
                None,
            ));
        }
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        Ok(echo_result(arguments).into())
    }
}

/// The request as our servers read it: borrowed where it can.
#[derive(Deserialize)]
struct Rpc<'a> {
    id: Value,
    #[serde(borrow)]
    method: Cow<'a, str>,
    #[serde(borrow, default)]
    params: Option<Params<'a>>,
}

#[derive(Deserialize)]
struct Params<'a> {
    #[serde(borrow, default)]
    cursor: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    name: Option<Cow<'a, str>>,
    #[serde(default)]
    arguments: Option<Value>,
    #[serde(borrow, default, rename = "_meta")]
    meta: Option<Meta<'a>>,
}

/// The metadata a request of the protocol `2026-07-28` carries, without session.
#[derive(Deserialize)]
struct Meta<'a> {
    #[serde(borrow, default, rename = "io.modelcontextprotocol/protocolVersion")]
    protocol_version: Option<Cow<'a, str>>,
}

/// An answer of JSON-RPC, serialized from borrowed parts.
#[derive(Serialize)]
struct Answered<'a, T: Serialize> {
    jsonrpc: &'static str,
    id: &'a Value,
    result: &'a T,
}

/// The headers of an HTTP request that `rmcp` checks against its body.
pub struct Headers<'a> {
    protocol: Option<&'a [u8]>,
    method: Option<&'a [u8]>,
    name: Option<&'a [u8]>,
}

/// What our servers answer.
pub enum Reply<'a> {
    /// A page serialized once (its closing brace included), after a head written for the
    /// request: the identifier's.
    Page { id: Value, page: &'a Bytes },
    /// A whole answer, serialized for this request in a buffer of its own.
    Whole(Vec<u8>),
}

/// How one of our servers has its lists.
enum Lists {
    /// `bytes`, the plan B: every page serialized once, its closing brace after it; the first
    /// apart, the others by their cursor.
    Bytes {
        first: Bytes,
        by_cursor: HashMap<String, Bytes>,
    },
    /// `serialize`: the page built from the catalogue (cloned, as `rmcp`'s handler does) and
    /// serialized by `serde_json` at each request, in a buffer of its own.
    Serialize {
        tools: Vec<Tool>,
        page: usize,
        ttl_ms: u64,
    },
}

/// Our servers, without `rmcp`: the witnesses `bytes` and `serialize`. Each checks of a request
/// what `rmcp` checks (over HTTP, [`transport_checked`] first): the version of the protocol in
/// its metadata (and, over HTTP, in its header), the method and the tool's name against their
/// headers, the tool's name.
pub struct Plain {
    lists: Lists,
}

impl Plain {
    /// `bytes`, the plan B: every page serialized once, here.
    pub fn bytes(tools: &[Tool], page: usize, ttl_ms: u64) -> Result<Self, String> {
        let mut first = None;
        let mut by_cursor = HashMap::new();
        for (cursor, mut text) in catalog::serialized_pages(tools, page, ttl_ms)? {
            text.push(b'}');
            let text = Bytes::from(text);
            match cursor {
                None => first = Some(text),
                Some(cursor) => {
                    by_cursor.insert(cursor, text);
                }
            }
        }
        Ok(Self {
            lists: Lists::Bytes {
                first: first.ok_or("no first page")?,
                by_cursor,
            },
        })
    }

    /// `serialize`: the page serialized at each request.
    pub fn serialize(tools: Vec<Tool>, page: usize, ttl_ms: u64) -> Self {
        Self {
            lists: Lists::Serialize {
                tools,
                page,
                ttl_ms,
            },
        }
    }

    /// The answer to `request`; `headers`, over HTTP.
    fn answer(&self, request: &[u8], headers: Option<&Headers>) -> Reply<'_> {
        let rpc: Rpc = match serde_json::from_slice(request) {
            Ok(rpc) => rpc,
            Err(e) => return Reply::Whole(error(&Value::Null, &e.to_string())),
        };
        if let Err(message) = checked(&rpc, headers) {
            return Reply::Whole(error(&rpc.id, message));
        }
        let params = rpc.params.as_ref();
        match rpc.method.as_ref() {
            "tools/list" => {
                let cursor = params.and_then(|p| p.cursor.as_deref());
                match &self.lists {
                    Lists::Bytes { first, by_cursor } => {
                        match cursor.map_or(Some(first), |c| by_cursor.get(c)) {
                            Some(page) => Reply::Page { id: rpc.id, page },
                            None => Reply::Whole(error(&rpc.id, "unknown cursor")),
                        }
                    }
                    Lists::Serialize {
                        tools,
                        page,
                        ttl_ms,
                    } => match catalog::page(tools, cursor, *page, *ttl_ms) {
                        Ok(result) => Reply::Whole(answered(&rpc.id, &result)),
                        Err(e) => Reply::Whole(error(&rpc.id, &e)),
                    },
                }
            }
            "tools/call" => {
                if params.and_then(|p| p.name.as_deref()) != Some(ECHO) {
                    return Reply::Whole(error(&rpc.id, "unknown tool"));
                }
                let arguments = rpc
                    .params
                    .and_then(|p| p.arguments)
                    .unwrap_or_else(|| json!({}));
                Reply::Whole(answered(&rpc.id, &echo_result(arguments)))
            }
            _ => Reply::Whole(error(&rpc.id, "unknown method")),
        }
    }
}

/// What `rmcp` checks of a request without session: the version of the protocol in its
/// metadata; over HTTP, the version in its header, the same as in its metadata, and the method
/// and the tool's name the same in their headers as in the body.
fn checked(rpc: &Rpc, headers: Option<&Headers>) -> Result<(), &'static str> {
    let params = rpc.params.as_ref();
    let version = params
        .and_then(|p| p.meta.as_ref())
        .and_then(|m| m.protocol_version.as_deref());
    if version != Some(catalog::PROTOCOL) {
        return Err("the request lacks the protocol's version in its metadata");
    }
    let Some(headers) = headers else {
        return Ok(());
    };
    if headers.protocol != Some(catalog::PROTOCOL.as_bytes()) {
        return Err("MCP-Protocol-Version does not match the request's metadata");
    }
    if headers.method != Some(rpc.method.as_bytes()) {
        return Err("Mcp-Method does not match the request's method");
    }
    let name = params.and_then(|p| p.name.as_deref()).map(str::as_bytes);
    if headers.name != name {
        return Err("Mcp-Name does not match the request's tool");
    }
    Ok(())
}

/// The head of an answer of JSON-RPC to `id`, up to its `result` (a page of `bytes` follows).
fn write_answer_head(out: &mut impl Write, id: &Value) {
    // Into a buffer in memory: nothing to fail.
    let _ = write!(out, "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":");
}

/// An answer of JSON-RPC to `id`, serialized in a buffer of its own.
fn answered<T: Serialize>(id: &Value, result: &T) -> Vec<u8> {
    serde_json::to_vec(&Answered {
        jsonrpc: "2.0",
        id,
        result,
    })
    .unwrap_or_else(|e| error(id, &e.to_string()))
}

fn error(id: &Value, message: &str) -> Vec<u8> {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": message } })
        .to_string()
        .into_bytes()
}

/// The servers of the bench, by the names of its settings: `rmcp` first, then the witnesses.
pub const SERVERS: [&str; 3] = ["rmcp", "bytes", "serialize"];

/// The server's mode.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Rmcp,
    Bytes,
    Serialize,
}

impl Mode {
    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "rmcp" => Ok(Self::Rmcp),
            "bytes" => Ok(Self::Bytes),
            "serialize" => Ok(Self::Serialize),
            _ => Err(format!("unknown mode '{text}'")),
        }
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("runtime: {e}"))
}

/// Standard input, its first byte of a request noted.
struct TimedRead<R> {
    inner: R,
    records: Arc<Records>,
}

impl<R: AsyncRead + Unpin> AsyncRead for TimedRead<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let polled = Pin::new(&mut self.inner).poll_read(cx, buf);
        if matches!(polled, Poll::Ready(Ok(()))) && buf.filled().len() > before {
            self.records.begin();
        }
        polled
    }
}

/// Standard output, the end of an answer noted when its line break is handed to the output.
/// (Not at the flush that follows: the client may already have the line and have sent the next
/// request.) An answer ends with its line break, and no byte of JSON is one: the last byte
/// written tells.
struct TimedWrite<W> {
    inner: W,
    records: Arc<Records>,
    written: u64,
}

impl<W: AsyncWrite + Unpin> AsyncWrite for TimedWrite<W> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let polled = Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = polled {
            self.written += n as u64;
            if buf[..n].last() == Some(&b'\n') {
                let written = std::mem::take(&mut self.written);
                self.records.end(written);
            }
        }
        polled
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Serves over standard input and output until its end; then writes the records to `stats`.
/// Our servers write each answer in one piece, as `rmcp` does: `bytes` copies its page into
/// one buffer kept from a request to the next (emptied, never given back); `serialize` writes
/// the buffer it serialized the answer in.
pub fn serve_stdio(
    mode: Mode,
    tools: Vec<Tool>,
    (page, ttl_ms): (usize, u64),
    stats: &str,
) -> Result<(), String> {
    let records = Arc::new(Records::default());
    let reader = TimedRead {
        inner: tokio::io::stdin(),
        records: Arc::clone(&records),
    };
    let mut writer = TimedWrite {
        inner: tokio::io::stdout(),
        records: Arc::clone(&records),
        written: 0,
    };
    runtime()?.block_on(async {
        let plain = match mode {
            Mode::Rmcp => {
                let handler = Catalogue {
                    tools: Arc::new(tools),
                    page,
                    ttl_ms,
                };
                let running = handler
                    .serve((reader, writer))
                    .await
                    .map_err(|e| format!("serve: {e}"))?;
                running.waiting().await.map_err(|e| format!("serve: {e}"))?;
                return Ok(());
            }
            Mode::Bytes => Plain::bytes(&tools, page, ttl_ms)?,
            Mode::Serialize => Plain::serialize(tools, page, ttl_ms),
        };
        let mut reader = tokio::io::BufReader::new(reader);
        let (mut line, mut kept) = (Vec::new(), Vec::new());
        loop {
            line.clear();
            let read = reader
                .read_until(b'\n', &mut line)
                .await
                .map_err(|e| format!("read: {e}"))?;
            if read == 0 {
                return Ok::<(), String>(());
            }
            let answer = match plain.answer(&line, None) {
                Reply::Page { id, page } => {
                    kept.clear();
                    write_answer_head(&mut kept, &id);
                    kept.extend_from_slice(page);
                    kept.push(b'\n');
                    writer.write_all(&kept).await
                }
                Reply::Whole(mut whole) => {
                    whole.push(b'\n');
                    writer.write_all(&whole).await
                }
            };
            answer.map_err(|e| format!("write: {e}"))?;
            writer.flush().await.map_err(|e| format!("write: {e}"))?;
        }
    })?;
    std::fs::write(stats, records.take_json().to_string()).map_err(|e| format!("{stats}: {e}"))
}

/// A body made of parts handed one after the other, its length known: the answer of `bytes`,
/// its head then its page (the page, with its closing brace, the last part: nothing is sent
/// after it).
struct Parts(VecDeque<Bytes>);

impl Body for Parts {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        Poll::Ready(self.0.pop_front().map(|part| Ok(Frame::data(part))))
    }

    fn is_end_stream(&self) -> bool {
        self.0.is_empty()
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.0.iter().map(|p| p.len() as u64).sum())
    }
}

/// A body whose end ends the record of its request.
struct TimedBody {
    inner: BoxBody<Bytes, Infallible>,
    records: Arc<Records>,
    sent: u64,
    ended: bool,
}

impl TimedBody {
    fn end(&mut self) {
        if !self.ended {
            self.ended = true;
            self.records.end(self.sent);
        }
    }
}

impl Body for TimedBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        let this = &mut *self;
        let polled = Pin::new(&mut this.inner).poll_frame(cx);
        match &polled {
            Poll::Ready(Some(Ok(frame))) => {
                this.sent += frame.data_ref().map_or(0, |d| d.len() as u64);
                if this.inner.is_end_stream() {
                    this.end();
                }
            }
            Poll::Ready(_) => this.end(),
            Poll::Pending => {}
        }
        polled
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

impl Drop for TimedBody {
    fn drop(&mut self) {
        self.end();
    }
}

type Answer = Response<BoxBody<Bytes, Infallible>>;

/// The server over HTTP: `rmcp`'s service, or one of ours with the hosts it lets in.
enum Served {
    Rmcp(StreamableHttpService<Catalogue, NeverSessionManager>),
    Plain(Plain, Vec<AllowedHost>),
}

struct Http {
    served: Served,
    records: Arc<Records>,
}

/// The value of a header, as bytes.
fn header_bytes<'a>(head: &'a http::HeaderMap, name: &str) -> Option<&'a [u8]> {
    head.get(name).map(header::HeaderValue::as_bytes)
}

/// A host a request may name in its `Host` header, read once from the list `rmcp`'s service is
/// configured with (`allowed_hosts`): its name in lower case without brackets, and its port if
/// the entry gives one (none: any port).
struct AllowedHost {
    name: String,
    port: Option<u16>,
}

impl AllowedHost {
    /// The hosts of `rmcp`'s list, read as `rmcp` reads them: an authority, or else a name alone.
    fn read(list: &[String]) -> Vec<Self> {
        list.iter()
            .map(|entry| entry.trim())
            .filter(|entry| !entry.is_empty())
            .map(|entry| match http::uri::Authority::try_from(entry) {
                Ok(authority) => Self {
                    name: bare_host(authority.host()).to_ascii_lowercase(),
                    port: authority.port_u16(),
                },
                Err(_) => Self {
                    name: bare_host(entry).to_ascii_lowercase(),
                    port: None,
                },
            })
            .collect()
    }
}

/// A host without the brackets of an address of IPv6.
fn bare_host(host: &str) -> &str {
    host.trim_matches('[').trim_matches(']')
}

/// The host (without brackets) and the port of the authority `text` of a `Host` header, read in
/// place; `None` when it is not one: an empty host, a character an authority does not have, a
/// port that is not a number of 16 bits. Stricter than rmcp or different on a malformed `Host`
/// (port, `@`, `%`); the client of the bench never sends one.
fn host_and_port(text: &str) -> Option<(&str, Option<u16>)> {
    let (host, rest, bracketed) = match text.strip_prefix('[') {
        Some(inner) => {
            let (host, rest) = inner.split_once(']')?;
            (host, rest, true)
        }
        None => match text.rfind(':') {
            Some(at) => (&text[..at], &text[at..], false),
            None => (text, "", false),
        },
    };
    let port = match rest.strip_prefix(':') {
        Some(digits) if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => {
            Some(digits.parse::<u16>().ok()?)
        }
        None if rest.is_empty() => None,
        _ => return None,
    };
    let allowed = |b: u8| {
        b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=%".contains(&b) || (bracketed && b == b':')
    };
    (!host.is_empty() && host.bytes().all(allowed)).then_some((host, port))
}

/// The parts of a header's value between `delimiter`s outside its quoted strings (a quoted pair
/// does not end a string), read in place.
fn unquoted_parts(value: &str, delimiter: u8) -> impl Iterator<Item = &str> {
    let bytes = value.as_bytes();
    let (mut start, mut at, mut quoted, mut done) = (0, 0, false, false);
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        while at < bytes.len() {
            let b = bytes[at];
            at += 1;
            if quoted && b == b'\\' {
                at += 1;
            } else if b == b'"' {
                quoted = !quoted;
            } else if !quoted && b == delimiter {
                let part = value.get(start..at - 1);
                start = at;
                return part;
            }
        }
        done = true;
        value.get(start..)
    })
}

/// Whether the weight `q` of a media range is zero (`0`, `0.`, up to three zeros after the
/// point); a weight out of its grammar is not.
fn weight_is_zero(q: &str) -> bool {
    let (whole, fraction) = q.split_once('.').unwrap_or((q, ""));
    whole == "0" && fraction.len() <= 3 && fraction.bytes().all(|d| d == b'0')
}

/// Whether the `Accept` headers name both JSON and the event stream, by a range whose weight is
/// not zero.
fn accepts_json_and_stream(head: &http::HeaderMap) -> bool {
    let (mut json, mut stream) = (false, false);
    let values = head.get_all(header::ACCEPT).into_iter();
    for value in values.filter_map(|v| v.to_str().ok()) {
        for range in unquoted_parts(value, b',') {
            let mut parts = unquoted_parts(range, b';');
            let essence = parts.next().unwrap_or_default().trim();
            let weighed_out = parts.any(|parameter| {
                parameter.split_once('=').is_some_and(|(name, q)| {
                    name.trim().eq_ignore_ascii_case("q") && weight_is_zero(q.trim())
                })
            });
            if !weighed_out {
                json |= essence.eq_ignore_ascii_case(JSON_MIME_TYPE);
                stream |= essence.eq_ignore_ascii_case(EVENT_STREAM_MIME_TYPE);
            }
        }
    }
    json && stream
}

/// What `rmcp`'s service checks of an HTTP request before it reads its body, checked by our
/// servers in the same order, without allocation: the `Host` header, an authority whose host is
/// in `hosts` (400 if it is not an authority, 403 if it is not let in); the method `POST` (405);
/// `Accept` naming JSON and the event stream (406); `Content-Type` of JSON, its parameters aside
/// (415). The status and the reason of the first that fails.
fn transport_checked(
    method: &http::Method,
    head: &http::HeaderMap,
    hosts: &[AllowedHost],
) -> Result<(), (http::StatusCode, &'static str)> {
    let host = head
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .and_then(host_and_port)
        .ok_or((
            http::StatusCode::BAD_REQUEST,
            "Bad Request: invalid Host header",
        ))?;
    let let_in = hosts.is_empty()
        || hosts.iter().any(|allowed| {
            allowed.name.eq_ignore_ascii_case(host.0)
                && allowed.port.is_none_or(|port| host.1 == Some(port))
        });
    if !let_in {
        return Err((
            http::StatusCode::FORBIDDEN,
            "Forbidden: Host header is not allowed",
        ));
    }
    if *method != http::Method::POST {
        return Err((http::StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed"));
    }
    if !accepts_json_and_stream(head) {
        return Err((
            http::StatusCode::NOT_ACCEPTABLE,
            "Not Acceptable: the client must accept JSON and the event stream",
        ));
    }
    let json = head
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            let essence = v.split_once(';').map_or(v, |(essence, _)| essence);
            essence.trim().eq_ignore_ascii_case(JSON_MIME_TYPE)
        });
    if !json {
        return Err((
            http::StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Unsupported Media Type: Content-Type must be JSON",
        ));
    }
    Ok(())
}

/// The answer of one of our servers to a request whose transport is checked.
async fn plain_answer(
    plain: &Plain,
    headers: &http::HeaderMap,
    body: hyper::body::Incoming,
) -> Answer {
    let body = body
        .collect()
        .await
        .map(|c| c.to_bytes())
        .unwrap_or_default();
    let headers = Headers {
        protocol: header_bytes(headers, "mcp-protocol-version"),
        method: header_bytes(headers, "mcp-method"),
        name: header_bytes(headers, "mcp-name"),
    };
    let body = match plain.answer(&body, Some(&headers)) {
        Reply::Page { id, page } => {
            let mut head = Vec::new();
            write_answer_head(&mut head, &id);
            Parts(VecDeque::from([Bytes::from(head), page.clone()])).boxed()
        }
        Reply::Whole(whole) => http_body_util::Full::new(Bytes::from(whole)).boxed(),
    };
    let mut response = Response::new(body);
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static(JSON_MIME_TYPE),
    );
    response
}

async fn handle(
    request: Request<hyper::body::Incoming>,
    http: Arc<Http>,
) -> Result<Answer, Infallible> {
    if request.uri().path() == "/stats" {
        let body = http.records.take_json().to_string();
        return Ok(Response::new(
            http_body_util::Full::new(Bytes::from(body)).boxed(),
        ));
    }
    http.records.begin();
    let response = match &http.served {
        Served::Rmcp(rmcp) => {
            use tower_service::Service;
            let mut service = rmcp.clone();
            service.call(request).await?
        }
        Served::Plain(plain, hosts) => {
            let (head, body) = request.into_parts();
            match transport_checked(&head.method, &head.headers, hosts) {
                Ok(()) => plain_answer(plain, &head.headers, body).await,
                Err((status, reason)) => {
                    let mut refused = Response::new(
                        http_body_util::Full::new(Bytes::from_static(reason.as_bytes())).boxed(),
                    );
                    *refused.status_mut() = status;
                    refused
                }
            }
        }
    };
    let (head, body) = response.into_parts();
    let timed = TimedBody {
        inner: body,
        records: Arc::clone(&http.records),
        sent: 0,
        ended: false,
    };
    Ok(Response::from_parts(head, timed.boxed()))
}

/// Serves HTTP in streams on `127.0.0.1`, a port the system chooses (written on the output
/// as `ready tcp:<address>`), path `/mcp`, until the process is stopped.
pub fn serve_http(
    mode: Mode,
    tools: Vec<Tool>,
    (page, ttl_ms): (usize, u64),
) -> Result<(), String> {
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None);
    runtime()?.block_on(async move {
        let hosts = AllowedHost::read(&config.allowed_hosts);
        let served = match mode {
            Mode::Rmcp => {
                let handler = Catalogue {
                    tools: Arc::new(tools),
                    page,
                    ttl_ms,
                };
                Served::Rmcp(StreamableHttpService::new(
                    move || Ok(handler.clone()),
                    Arc::new(NeverSessionManager::default()),
                    config,
                ))
            }
            Mode::Bytes => Served::Plain(Plain::bytes(&tools, page, ttl_ms)?, hosts),
            Mode::Serialize => Served::Plain(Plain::serialize(tools, page, ttl_ms), hosts),
        };
        let http = Arc::new(Http {
            served,
            records: Arc::new(Records::default()),
        });
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| format!("bind: {e}"))?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        println!("ready tcp:{address}");
        loop {
            let (stream, _) = listener
                .accept()
                .await
                .map_err(|e| format!("accept: {e}"))?;
            stream.set_nodelay(true).map_err(|e| e.to_string())?;
            let http = Arc::clone(&http);
            tokio::spawn(async move {
                let service =
                    hyper::service::service_fn(move |request| handle(request, Arc::clone(&http)));
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                    .await;
            });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer as a client reads it.
    fn joined(reply: Reply) -> Value {
        let all = match reply {
            Reply::Page { id, page } => {
                let mut all = Vec::new();
                write_answer_head(&mut all, &id);
                all.extend_from_slice(page);
                all
            }
            Reply::Whole(whole) => whole,
        };
        serde_json::from_slice(&all).unwrap_or(Value::Null)
    }

    /// The metadata of a request, at the version of the protocol of the bench.
    fn meta() -> String {
        format!(
            r#""_meta":{{"io.modelcontextprotocol/protocolVersion":"{}"}}"#,
            catalog::PROTOCOL
        )
    }

    /// A record exports its reallocations beside its allocations (a reallocation, growing or
    /// shrinking a block, is never an allocation for the counting allocator), and the client
    /// reads every value it exports.
    #[test]
    fn a_record_exports_its_reallocations_and_the_client_reads_them() {
        let records = Records::default();
        records
            .done
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Record {
                server_ns: 1,
                bytes_out: 2,
                allocations: Some(Allocations {
                    allocations: 0,
                    reallocations: 3,
                    bytes: 4,
                }),
            });
        let json = records.take_json();
        assert_eq!(json[0]["allocations"], 0);
        assert_eq!(json[0]["reallocations"], 3);
        let keys: Vec<&str> = json[0]
            .as_object()
            .map(|o| o.keys().map(String::as_str).collect())
            .unwrap_or_default();
        assert_eq!(keys.len(), crate::client::RECORD_SAMPLES.len());
        for key in keys {
            assert!(
                crate::client::RECORD_SAMPLES.iter().any(|(k, _)| *k == key),
                "{key} is not read"
            );
        }
    }

    #[test]
    fn our_servers_answer_a_page_and_a_call_alike() {
        let tools = catalog::catalogue(30, 1);
        let mut pages = Vec::new();
        let bytes = Plain::bytes(&tools, 10, 1);
        assert!(bytes.is_ok());
        let Ok(bytes) = bytes else { return };
        let meta = meta();
        for plain in [bytes, Plain::serialize(tools, 10, 1)] {
            let list = format!(
                r#"{{"jsonrpc":"2.0","id":7,"method":"tools/list","params":{{"cursor":"10",{meta}}}}}"#
            );
            let page = joined(plain.answer(list.as_bytes(), None));
            assert_eq!(page["id"], 7);
            assert_eq!(page["result"]["tools"].as_array().map(Vec::len), Some(10));
            assert_eq!(page["result"]["nextCursor"], "20");
            pages.push(page);
            let call = format!(
                r#"{{"jsonrpc":"2.0","id":"x","method":"tools/call","params":{{"name":"bench.echo","arguments":{{"a":1}},{meta}}}}}"#
            );
            let answer = joined(plain.answer(call.as_bytes(), None));
            assert_eq!(answer["result"]["structuredContent"]["a"], 1);
            let headers = Headers {
                protocol: Some(catalog::PROTOCOL.as_bytes()),
                method: Some(b"tools/call"),
                name: None,
            };
            let unnamed = joined(plain.answer(call.as_bytes(), Some(&headers)));
            assert!(unnamed.get("error").is_some(), "Mcp-Name is checked");
            let no_meta =
                joined(plain.answer(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, None));
            assert!(no_meta.get("error").is_some(), "the metadata is checked");
            let unknown = joined(
                plain.answer(
                    format!(r#"{{"jsonrpc":"2.0","id":1,"method":"nope","params":{{{meta}}}}}"#)
                        .as_bytes(),
                    None,
                ),
            );
            assert!(unknown.get("error").is_some());
        }
        assert_eq!(pages[0], pages[1]);
    }

    /// The witnesses check what rmcp checks of the transport; on a malformed `Host` (port, `@`,
    /// `%`), they are stricter or different.
    #[test]
    fn our_servers_check_the_transport_as_rmcp_does() {
        let hosts = AllowedHost::read(&StreamableHttpServerConfig::default().allowed_hosts);
        let request = |pairs: &[(header::HeaderName, &str)]| {
            let mut head = http::HeaderMap::new();
            for (name, value) in pairs {
                if let Ok(value) = header::HeaderValue::from_str(value) {
                    head.append(name.clone(), value);
                }
            }
            head
        };
        let status = |method: http::Method, head: &http::HeaderMap| {
            transport_checked(&method, head, &hosts).map_err(|(status, _)| status.as_u16())
        };
        let with = |host: &str, accept: &str, content: &str| {
            request(&[
                (header::HOST, host),
                (header::ACCEPT, accept),
                (header::CONTENT_TYPE, content),
            ])
        };
        let (accept, json) = ("application/json, text/event-stream", "application/json");
        // What the client of the bench sends.
        assert_eq!(
            status(http::Method::POST, &with("127.0.0.1:54321", accept, json)),
            Ok(())
        );
        assert_eq!(
            status(http::Method::POST, &with("[::1]:80", accept, json)),
            Ok(())
        );
        assert_eq!(
            status(http::Method::POST, &with("LocalHost", accept, json)),
            Ok(())
        );
        let charset = "application/json; charset=utf-8";
        assert_eq!(
            status(http::Method::POST, &with("localhost", accept, charset)),
            Ok(())
        );
        // The host.
        assert_eq!(
            status(http::Method::POST, &with("example.com", accept, json)),
            Err(403)
        );
        // A malformed authority (a port that is no number): rmcp, which does not check the
        // port, would accept it; the witnesses refuse it (stricter or different on a malformed
        // `Host`: port, `@`, `%`). The client never sends one.
        assert_eq!(
            status(http::Method::POST, &with("127.0.0.1:x", accept, json)),
            Err(400)
        );
        assert_eq!(
            status(http::Method::POST, &with("a b", accept, json)),
            Err(400)
        );
        let no_host = request(&[(header::ACCEPT, accept), (header::CONTENT_TYPE, json)]);
        assert_eq!(status(http::Method::POST, &no_host), Err(400));
        // The method.
        assert_eq!(
            status(http::Method::GET, &with("localhost", accept, json)),
            Err(405)
        );
        // Accept: both, by ranges whose weight is not zero, in one header or two.
        let only_json = with("localhost", "application/json", json);
        assert_eq!(status(http::Method::POST, &only_json), Err(406));
        let zero = with(
            "localhost",
            "application/json, text/event-stream;q=0.000",
            json,
        );
        assert_eq!(status(http::Method::POST, &zero), Err(406));
        let weighed = with(
            "localhost",
            r#"application/json;q=0.5, text/event-stream;p="a,b""#,
            json,
        );
        assert_eq!(status(http::Method::POST, &weighed), Ok(()));
        let two = request(&[
            (header::HOST, "localhost"),
            (header::ACCEPT, "application/json"),
            (header::ACCEPT, "text/event-stream"),
            (header::CONTENT_TYPE, json),
        ]);
        assert_eq!(status(http::Method::POST, &two), Ok(()));
        // Content-Type.
        let text = with("localhost", accept, "text/plain");
        assert_eq!(status(http::Method::POST, &text), Err(415));
        let none = request(&[(header::HOST, "localhost"), (header::ACCEPT, accept)]);
        assert_eq!(status(http::Method::POST, &none), Err(415));
    }
}
