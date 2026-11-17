//! The two servers, each over standard input and output and over HTTP in streams:
//!
//! - `rmcp`: a `ServerHandler` whose `list_tools` gives a page of a list already built (cloned
//!   from the catalogue in memory), and whose `call_tool` answers the echo tool; over HTTP, the
//!   service of `rmcp` (`StreamableHttpService`, without session, answers in JSON) served by
//!   `hyper`;
//! - `bytes`: the witness, the same answers serialized once (pages of `tools/list`), served by
//!   `hyper` on the same path, or written on the same output; it reads the request (method,
//!   identifier, cursor or arguments) and writes the page's bytes, without a copy.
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
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::HashMap;
use std::convert::Infallible;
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

/// The request as the witness reads it: borrowed where it can.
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
    #[serde(default)]
    arguments: Option<Value>,
}

/// The witness: the pages serialized once, by their cursor.
pub struct Witness {
    pages: HashMap<Option<String>, Bytes>,
}

impl Witness {
    pub fn new(tools: &[Tool], page: usize, ttl_ms: u64) -> Result<Self, String> {
        Ok(Self {
            pages: catalog::serialized_pages(tools, page, ttl_ms)?
                .into_iter()
                .collect(),
        })
    }

    /// The answer to `request`, in parts written one after the other (the page itself is
    /// not copied).
    fn answer(&self, request: &[u8]) -> Vec<Bytes> {
        let rpc: Rpc = match serde_json::from_slice(request) {
            Ok(rpc) => rpc,
            Err(e) => return vec![error(&Value::Null, &e.to_string())],
        };
        match rpc.method.as_ref() {
            "tools/list" => {
                let cursor = rpc
                    .params
                    .as_ref()
                    .and_then(|p| p.cursor.as_ref())
                    .map(|c| c.to_string());
                match self.pages.get(&cursor) {
                    Some(page) => vec![
                        Bytes::from(format!(
                            "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":",
                            rpc.id
                        )),
                        page.clone(),
                        Bytes::from_static(b"}"),
                    ],
                    None => vec![error(&rpc.id, "unknown cursor")],
                }
            }
            "tools/call" => {
                let arguments = rpc
                    .params
                    .and_then(|p| p.arguments)
                    .unwrap_or_else(|| json!({}));
                let message =
                    json!({ "jsonrpc": "2.0", "id": rpc.id, "result": echo_result(arguments) });
                vec![Bytes::from(message.to_string())]
            }
            _ => vec![error(&rpc.id, "unknown method")],
        }
    }
}

fn error(id: &Value, message: &str) -> Bytes {
    Bytes::from(
        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": message } })
            .to_string(),
    )
}

/// The server's mode.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Rmcp,
    Bytes,
}

impl Mode {
    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "rmcp" => Ok(Self::Rmcp),
            "bytes" => Ok(Self::Bytes),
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
/// request.)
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
            if buf[..n].contains(&b'\n') {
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
    let witness = Witness::new(&tools, page, ttl_ms)?;
    runtime()?.block_on(async {
        match mode {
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
            }
            Mode::Bytes => {
                let mut reader = tokio::io::BufReader::new(reader);
                let mut line = Vec::new();
                loop {
                    line.clear();
                    let read = reader
                        .read_until(b'\n', &mut line)
                        .await
                        .map_err(|e| format!("read: {e}"))?;
                    if read == 0 {
                        break;
                    }
                    for part in witness.answer(&line) {
                        writer
                            .write_all(&part)
                            .await
                            .map_err(|e| format!("write: {e}"))?;
                    }
                    writer
                        .write_all(b"\n")
                        .await
                        .map_err(|e| format!("write: {e}"))?;
                    writer.flush().await.map_err(|e| format!("write: {e}"))?;
                }
            }
        }
        Ok::<(), String>(())
    })?;
    std::fs::write(stats, records.take_json().to_string()).map_err(|e| format!("{stats}: {e}"))
}

/// A body made of parts handed one after the other, its length known: the witness's answer.
struct Parts(std::collections::VecDeque<Bytes>);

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

struct Http {
    mode: Mode,
    rmcp: rmcp::transport::StreamableHttpService<
        Catalogue,
        rmcp::transport::streamable_http_server::session::never::NeverSessionManager,
    >,
    witness: Witness,
    records: Arc<Records>,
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
    let response = match http.mode {
        Mode::Rmcp => {
            use tower_service::Service;
            let mut service = http.rmcp.clone();
            service.call(request).await?
        }
        Mode::Bytes => {
            let body = request
                .into_body()
                .collect()
                .await
                .map(|c| c.to_bytes())
                .unwrap_or_default();
            let parts = http.witness.answer(&body);
            let mut response = Response::new(Parts(parts.into()).boxed());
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
    use rmcp::transport::streamable_http_server::StreamableHttpServerConfig;
    use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
    let witness = Witness::new(&tools, page, ttl_ms)?;
    let handler = Catalogue {
        tools: Arc::new(tools),
        page,
        ttl_ms,
    };
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None);
    runtime()?.block_on(async move {
        let rmcp = rmcp::transport::StreamableHttpService::new(
            move || Ok(handler.clone()),
            Arc::new(NeverSessionManager::default()),
            config,
        );
        let http = Arc::new(Http {
            mode,
            rmcp,
            witness,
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

    #[test]
    fn the_witness_answers_a_page_and_a_call() {
        let tools = catalog::catalogue(30, 1);
        let witness = Witness::new(&tools, 10, 1);
        assert!(witness.is_ok());
        let Ok(witness) = witness else { return };
        let joined = |parts: Vec<Bytes>| -> Value {
            let all: Vec<u8> = parts.iter().flat_map(|p| p.iter().copied()).collect();
            serde_json::from_slice(&all).unwrap_or(Value::Null)
        };
        let page =
            joined(witness.answer(
                br#"{"jsonrpc":"2.0","id":7,"method":"tools/list","params":{"cursor":"10"}}"#,
            ));
        assert_eq!(page["id"], 7);
        assert_eq!(page["result"]["tools"].as_array().map(Vec::len), Some(10));
        assert_eq!(page["result"]["nextCursor"], "20");
        let call = joined(witness.answer(
            br#"{"jsonrpc":"2.0","id":"x","method":"tools/call","params":{"name":"bench.echo","arguments":{"a":1}}}"#,
        ));
        assert_eq!(call["result"]["structuredContent"]["a"], 1);
        let unknown = joined(witness.answer(br#"{"jsonrpc":"2.0","id":1,"method":"nope"}"#));
        assert!(unknown.get("error").is_some());
    }
}
