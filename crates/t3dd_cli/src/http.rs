//! The HTTP server of the tool (docs/design/commandes.md §3.9.1, §3.12.2, §3.12.3; amendment 27
//! point 2, amendment 30 point 12): off by default, on `127.0.0.1` only, on a thread of its own
//! with an executor `current_thread` and `hyper`.
//!
//! - **Who may call**: a bearer token always asked (RFC 6750), drawn when the server starts and
//!   written, with the port, in the announcement of the tool in the private folder (0600); the
//!   header `Host` restricted to the local loopback, against the rebinding of DNS; a request that
//!   carries an `Origin` outside `http.allowed_origins` refused `403`, as MCP asks of a server of
//!   HTTP; at most `http.max_requests_per_s` requests a second per connection, past it `429`.
//! - **What is served**: `POST /mcp`, MCP over HTTP ([`t3dd_mcp::answer_http`]); `POST
//!   /v1/commands/<name>` (`?dry_run=true`), the route of the `http` template of the manual of
//!   UTCP, its body the arguments; `GET /utcp`, the manual.
//! - **Nothing held while a call waits**: the server of MCP is locked only to read an exchange
//!   and to make its answer; the call of the host runs on a thread of blocking, holding nothing.
//! - **The body is read bounded**: past `mcp.max_message_bytes`, nothing more is read.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use hyper::body::{Body, Incoming};
use hyper::header::{AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN, WWW_AUTHENTICATE};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use t3dd_link::SessionToken;
use t3dd_mcp::{HostCall, HttpExchange, HttpStep, McpHost, McpServer, answer_http, finish_http};

use crate::commands::locked;
use crate::relay::ToolHost;
use crate::settings::HttpSettings;

/// Fixed (format): the route of MCP over HTTP.
const MCP_ROUTE: &str = "/mcp";
/// Fixed (format): the start of the route of a command, its name after it.
const COMMANDS_ROUTE: &str = t3dd_command::COMMANDS_ROUTE;
/// Fixed (format): the route of the manual of UTCP.
const MANUAL_ROUTE: &str = "/utcp";
/// Fixed (format): the query that asks a dry run of a command.
const DRY_RUN_QUERY: &str = "dry_run=true";
/// Fixed (format): the command that gives the manual of UTCP.
const GET_MANUAL: &str = "utcp.get_manual";
/// Fixed (standard): the scheme of a bearer token (RFC 6750, §2.1).
const BEARER: &str = "Bearer ";
/// Fixed (standard): the type of a body of JSON.
const JSON_TYPE: &str = "application/json";
/// Fixed (standard): the names of the local loopback a header `Host` may give.
const LOOPBACK_NAMES: &[&str] = &["127.0.0.1", "localhost"];
/// Fixed (format): the start of the names of the files of the tool in the private folder.
const TOOL_FILE_PREFIX: &str = "t";
/// Fixed (format): the end of the name of the announcement of the server of the tool.
const ANNOUNCEMENT_SUFFIX: &str = ".http.json";
/// Fixed (format): the end of the name of the file of its token.
const TOKEN_SUFFIX: &str = ".http.token";
/// Fixed (standard): the rights of the files of the server, the user's alone.
#[cfg(unix)]
const PRIVATE_FILE_MODE: u32 = 0o600;
/// Fixed (format): the name of the thread of the server.
const HTTP_THREAD: &str = "t3dd-cli-http";
/// Fixed (structure): the length of the window in which the requests of a connection are
/// counted against `http.max_requests_per_s`.
const RATE_WINDOW: Duration = Duration::from_secs(1);

/// What the server serves: the gate of the tool for HTTP, its server of MCP, its settings.
pub(crate) struct HttpGate {
    pub(crate) host: Arc<ToolHost>,
    pub(crate) mcp: Mutex<McpServer>,
    pub(crate) settings: HttpSettings,
}

impl std::fmt::Debug for HttpGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpGate")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

/// A server of HTTP that runs.
pub(crate) struct HttpRunning {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    connections: Arc<AtomicU64>,
    /// Its announcement and the file of its token, removed when it stops.
    files: Vec<PathBuf>,
}

impl std::fmt::Debug for HttpRunning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpRunning")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl HttpRunning {
    /// Its address.
    pub(crate) fn address(&self) -> SocketAddr {
        self.address
    }

    /// The connections it serves now.
    pub(crate) fn connections(&self) -> u64 {
        self.connections.load(Ordering::Acquire)
    }

    /// Stops it: its connections are cut, its files removed.
    pub(crate) fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        // The loop waits in `accept`: a connection wakes it to read the mark.
        let _woken = std::net::TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _joined = thread.join();
        }
        for file in &self.files {
            let _removed = std::fs::remove_file(file);
        }
    }
}

/// Writes `bytes` at `path`, readable by the user alone.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, PRIVATE_FILE_MODE);
    io::Write::write_all(&mut options.open(path)?, bytes)
}

/// Starts the server of `gate` on the port `port` of `127.0.0.1` (0: one the system gives), its
/// announcement and its token written in `dir`.
pub(crate) fn start(gate: Arc<HttpGate>, port: u16, dir: &Path) -> io::Result<HttpRunning> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let address = listener.local_addr()?;
    let token = SessionToken::draw().map_err(|_| io::Error::other("no random of the system"))?;
    let name = format!("{TOOL_FILE_PREFIX}{}", std::process::id());
    let token_file = dir.join(format!("{name}{TOKEN_SUFFIX}"));
    let announcement = dir.join(format!("{name}{ANNOUNCEMENT_SUFFIX}"));
    std::fs::create_dir_all(dir)?;
    write_private(&token_file, token.to_text().as_bytes())?;
    let text = serde_json::json!({
        "pid": std::process::id(),
        "address": address.to_string(),
        "token_file": token_file.to_string_lossy(),
    });
    write_private(&announcement, text.to_string().as_bytes())?;
    let stop = Arc::new(AtomicBool::new(false));
    let connections = Arc::new(AtomicU64::new(0));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    listener.set_nonblocking(true)?;
    let (told, counted) = (Arc::clone(&stop), Arc::clone(&connections));
    let token = Arc::new(token);
    let thread = std::thread::Builder::new()
        .name(HTTP_THREAD.to_owned())
        .spawn(move || {
            runtime.block_on(accept(listener, gate, token, told, counted));
        })?;
    Ok(HttpRunning {
        address,
        stop,
        thread: Some(thread),
        connections,
        files: vec![announcement, token_file],
    })
}

/// Accepts connections until the mark `stop` is raised; each is served on a task of its own.
async fn accept(
    listener: TcpListener,
    gate: Arc<HttpGate>,
    token: Arc<SessionToken>,
    stop: Arc<AtomicBool>,
    connections: Arc<AtomicU64>,
) {
    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
        return;
    };
    let port = listener
        .local_addr()
        .map(|address| address.port())
        .unwrap_or_default();
    while let Ok((stream, _peer)) = listener.accept().await {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let (gate, token, connections) = (
            Arc::clone(&gate),
            Arc::clone(&token),
            Arc::clone(&connections),
        );
        tokio::spawn(async move {
            connections.fetch_add(1, Ordering::AcqRel);
            let rate = Arc::new(Mutex::new((Instant::now(), 0_u32)));
            let service = hyper::service::service_fn(move |request| {
                let (gate, token, rate) =
                    (Arc::clone(&gate), Arc::clone(&token), Arc::clone(&rate));
                async move {
                    Ok::<_, std::convert::Infallible>(
                        serve(request, &gate, &token, &rate, port).await,
                    )
                }
            });
            let _served = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service)
                .await;
            connections.fetch_sub(1, Ordering::AcqRel);
        });
    }
}

/// An answer of `status` with the body `body` of JSON.
fn answer(status: StatusCode, body: String) -> Response<String> {
    let mut response = Response::new(body);
    *response.status_mut() = status;
    if !response.body().is_empty() {
        response.headers_mut().insert(
            CONTENT_TYPE,
            hyper::header::HeaderValue::from_static(JSON_TYPE),
        );
    }
    response
}

/// Whether a header `Host` names the local loopback at `port`.
fn local_host(host: &str, port: u16) -> bool {
    let (name, given) = host.rsplit_once(':').unwrap_or((host, ""));
    LOOPBACK_NAMES.contains(&name) && given.parse::<u16>().ok() == Some(port)
}

/// Whether a request of a connection passes its count of the second: counts it.
fn within_rate(rate: &Mutex<(Instant, u32)>, most: u32) -> bool {
    let mut rate = rate.lock().unwrap_or_else(PoisonError::into_inner);
    if rate.0.elapsed() >= RATE_WINDOW {
        *rate = (Instant::now(), 0);
    }
    rate.1 = rate.1.saturating_add(1);
    rate.1 <= most
}

/// The body of a request, read at most `most` bytes and one more: a body longer than `most` is
/// read no further, and is known so by its length.
async fn bounded_body(mut body: Incoming, most: usize) -> Option<Vec<u8>> {
    let mut read = Vec::new();
    while read.len() <= most {
        let frame =
            std::future::poll_fn(|context| std::pin::Pin::new(&mut body).poll_frame(context)).await;
        match frame {
            None => break,
            Some(Ok(frame)) => {
                if let Some(data) = frame.data_ref() {
                    let room = most.saturating_add(1).saturating_sub(read.len());
                    read.extend_from_slice(&data[..data.len().min(room)]);
                }
            }
            Some(Err(_)) => return None,
        }
    }
    Some(read)
}

/// Calls the host for `name` with `args`, on a thread of blocking: nothing of the server is held.
async fn call_off_the_executor(host: Arc<ToolHost>, name: String, args: String) -> Vec<u8> {
    tokio::task::spawn_blocking(move || host.call(&HostCall::new(&name, &args)))
        .await
        .unwrap_or_default()
}

/// Serves one request.
async fn serve(
    request: Request<Incoming>,
    gate: &HttpGate,
    token: &SessionToken,
    rate: &Mutex<(Instant, u32)>,
    port: u16,
) -> Response<String> {
    if !within_rate(rate, gate.settings.max_requests_per_s()) {
        return answer(StatusCode::TOO_MANY_REQUESTS, String::new());
    }
    let headers = request.headers();
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value: &hyper::header::HeaderValue| value.to_str().ok())
    };
    if !header(HOST.as_str()).is_some_and(|host| local_host(host, port)) {
        return answer(StatusCode::FORBIDDEN, String::new());
    }
    if let Some(origin) = header(ORIGIN.as_str())
        && !gate.settings.allowed_origins().contains(&origin)
    {
        return answer(StatusCode::FORBIDDEN, String::new());
    }
    let bearer = header(AUTHORIZATION.as_str()).and_then(|given| given.strip_prefix(BEARER));
    if !bearer.is_some_and(|given| token.matches(given.as_bytes())) {
        let mut refused = answer(StatusCode::UNAUTHORIZED, String::new());
        refused.headers_mut().insert(
            WWW_AUTHENTICATE,
            hyper::header::HeaderValue::from_static("Bearer"),
        );
        return refused;
    }
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let dry_run = request.uri().query() == Some(DRY_RUN_QUERY);
    let mcp_method = header("mcp-method").map(str::to_owned);
    let mcp_name = header("mcp-name").map(str::to_owned);
    let most =
        usize::try_from(locked(&gate.mcp).settings().max_message_bytes()).unwrap_or(usize::MAX);
    let Some(body) = bounded_body(request.into_body(), most).await else {
        return answer(StatusCode::BAD_REQUEST, String::new());
    };
    if path == MCP_ROUTE {
        return serve_mcp(
            gate,
            method.as_str(),
            mcp_method.as_deref(),
            mcp_name.as_deref(),
            &body,
        )
        .await;
    }
    if body.len() > most {
        return answer(StatusCode::PAYLOAD_TOO_LARGE, String::new());
    }
    if method == Method::GET && path == MANUAL_ROUTE {
        let envelope = call_off_the_executor(
            Arc::clone(&gate.host),
            GET_MANUAL.to_owned(),
            "{}".to_owned(),
        )
        .await;
        let manual = t3dd_command::WrittenEnvelope::read(&envelope)
            .and_then(|read| read.result_text("manual").map(str::to_owned));
        return match manual {
            Some(manual) => answer(StatusCode::OK, manual),
            None => answer(
                StatusCode::INTERNAL_SERVER_ERROR,
                String::from_utf8_lossy(&envelope).into_owned(),
            ),
        };
    }
    if method == Method::POST
        && let Some(name) = path
            .strip_prefix(COMMANDS_ROUTE)
            .filter(|name| !name.is_empty())
    {
        let args = if body.is_empty() {
            "{}".to_owned()
        } else {
            String::from_utf8_lossy(&body).into_owned()
        };
        let call = crate::terminal::made_call_text(name, &args, dry_run);
        let envelope = call_off_the_executor(Arc::clone(&gate.host), call.name, call.args).await;
        return answer(
            StatusCode::OK,
            String::from_utf8_lossy(&envelope).into_owned(),
        );
    }
    answer(StatusCode::NOT_FOUND, String::new())
}

/// Serves one exchange of MCP: the server locked to read it and to make its answer, never while
/// the host is called.
async fn serve_mcp(
    gate: &HttpGate,
    method: &str,
    mcp_method: Option<&str>,
    mcp_name: Option<&str>,
    body: &[u8],
) -> Response<String> {
    let exchange = HttpExchange {
        method,
        mcp_method,
        mcp_name,
        body,
    };
    let mut step = answer_http(&mut locked(&gate.mcp), &exchange);
    loop {
        match step {
            HttpStep::Answered(reply) => {
                let status =
                    StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
                return answer(status, String::from_utf8_lossy(&reply.body).into_owned());
            }
            HttpStep::Call(call) => {
                let Ok(called) = tokio::task::spawn_blocking(move || call.call_host()).await else {
                    return answer(StatusCode::INTERNAL_SERVER_ERROR, String::new());
                };
                step = finish_http(&mut locked(&gate.mcp), called);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_local_loopback_at_its_port_is_a_host() {
        assert!(local_host("127.0.0.1:7400", 7400));
        assert!(local_host("localhost:7400", 7400));
        assert!(!local_host("127.0.0.1:7401", 7400));
        assert!(!local_host("evil.example:7400", 7400));
        assert!(!local_host("127.0.0.1", 7400));
    }

    #[test]
    fn a_connection_past_its_rate_is_refused() {
        let rate = Mutex::new((Instant::now(), 0));
        assert!(within_rate(&rate, 2));
        assert!(within_rate(&rate, 2));
        assert!(!within_rate(&rate, 2));
    }
}
