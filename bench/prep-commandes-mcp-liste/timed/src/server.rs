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
use bytes::Bytes;
use http::{Request, Response, header};
use http_body::{Body, Frame, SizeHint};
use http_body_util::BodyExt;
use http_body_util::combinators::BoxBody;
use prep_commandes_probe::{Allocations, allocations, nanos};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, InitializeResult,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::StreamableHttpService;
use rmcp::transport::streamable_http_server::StreamableHttpServerConfig;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::io::Write as _;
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
            let server_ns = nanos(start.elapsed());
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

/// Our servers, without `rmcp`: the witnesses `bytes` and `serialize`. Each checks what
/// `rmcp` checks of a request: the version of the protocol in its metadata (and, over HTTP, in
/// its header), the method and the tool's name against their headers, the tool's name.
pub struct Plain {
    lists: Lists,
}

impl Plain {
    pub fn new(mode: Mode, tools: Vec<Tool>, page: usize, ttl_ms: u64) -> Result<Self, String> {
        let lists = match mode {
            Mode::Serialize => Lists::Serialize {
                tools,
                page,
                ttl_ms,
            },
            Mode::Rmcp => return Err("rmcp is not one of our servers".into()),
            Mode::Bytes => {
                let mut first = None;
                let mut by_cursor = HashMap::new();
                for (cursor, mut text) in catalog::serialized_pages(&tools, page, ttl_ms)? {
                    text.push(b'}');
                    let text = Bytes::from(text);
                    match cursor {
                        None => first = Some(text),
                        Some(cursor) => {
                            by_cursor.insert(cursor, text);
                        }
                    }
                }
                Lists::Bytes {
                    first: first.ok_or("no first page")?,
                    by_cursor,
                }
            }
        };
        Ok(Self { lists })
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
        if mode == Mode::Rmcp {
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
        let plain = Plain::new(mode, tools, page, ttl_ms)?;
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
                    let _ = write!(kept, "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":");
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

/// The server over HTTP: `rmcp`'s service, or one of ours.
enum Served {
    Rmcp(StreamableHttpService<Catalogue, NeverSessionManager>),
    Plain(Plain),
}

struct Http {
    served: Served,
    records: Arc<Records>,
}

/// The value of a header, as bytes.
fn header_bytes<'a>(head: &'a http::HeaderMap, name: &str) -> Option<&'a [u8]> {
    head.get(name).map(header::HeaderValue::as_bytes)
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
        Served::Plain(plain) => {
            let (head, body) = request.into_parts();
            let body = body
                .collect()
                .await
                .map(|c| c.to_bytes())
                .unwrap_or_default();
            let headers = Headers {
                protocol: header_bytes(&head.headers, "mcp-protocol-version"),
                method: header_bytes(&head.headers, "mcp-method"),
                name: header_bytes(&head.headers, "mcp-name"),
            };
            let body = match plain.answer(&body, Some(&headers)) {
                Reply::Page { id, page } => {
                    let head = format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":");
                    Parts(VecDeque::from([Bytes::from(head), page.clone()])).boxed()
                }
                Reply::Whole(whole) => http_body_util::Full::new(Bytes::from(whole)).boxed(),
            };
            let mut response = Response::new(body);
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                header::HeaderValue::from_static("application/json"),
            );
            response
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
        let served = if mode == Mode::Rmcp {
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
        } else {
            Served::Plain(Plain::new(mode, tools, page, ttl_ms)?)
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
                let mut all = format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":").into_bytes();
                all.extend_from_slice(page);
                all
            }
            Reply::Whole(whole) => whole,
        };
        serde_json::from_slice(&all).unwrap_or(Value::Null)
    }

    const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}"#;

    #[test]
    fn our_servers_answer_a_page_and_a_call_alike() {
        let tools = catalog::catalogue(30, 1);
        let mut pages = Vec::new();
        for mode in [Mode::Bytes, Mode::Serialize] {
            let plain = Plain::new(mode, tools.clone(), 10, 1);
            assert!(plain.is_ok());
            let Ok(plain) = plain else { return };
            let list = format!(
                r#"{{"jsonrpc":"2.0","id":7,"method":"tools/list","params":{{"cursor":"10",{META}}}}}"#
            );
            let page = joined(plain.answer(list.as_bytes(), None));
            assert_eq!(page["id"], 7);
            assert_eq!(page["result"]["tools"].as_array().map(Vec::len), Some(10));
            assert_eq!(page["result"]["nextCursor"], "20");
            pages.push(page);
            let call = format!(
                r#"{{"jsonrpc":"2.0","id":"x","method":"tools/call","params":{{"name":"bench.echo","arguments":{{"a":1}},{META}}}}}"#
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
                    format!(r#"{{"jsonrpc":"2.0","id":1,"method":"nope","params":{{{META}}}}}"#)
                        .as_bytes(),
                    None,
                ),
            );
            assert!(unknown.get("error").is_some());
        }
        assert_eq!(pages[0], pages[1]);
    }
}
