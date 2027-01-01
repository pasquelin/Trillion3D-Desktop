//! The HTTP server of the tool (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.1, §3.12.2, §3.12.3; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): off by default, on `127.0.0.1` only, on a thread of its own
//! with an executor `current_thread` and `hyper`.
//!
//! - **Who may call**: a bearer token always asked (RFC 6750), drawn when the server starts and
//!   written, with the port, in the announcement of the tool in the private folder (0600), last,
//!   once the server listens, each file by a file beside it renamed over it; the header `Host`
//!   restricted to the local loopback, against the rebinding of DNS; a request that carries an
//!   `Origin` outside `http.allowed_origins` refused `403`, as MCP asks of a server of HTTP; at
//!   most `http.max_requests_per_s` requests a second per connection, past it `429`.
//! - **What it holds**: at most `http.max_connections` connections at once, one more waiting at
//!   the door; a connection silent past `http.idle_timeout_ms` — headers or a body that do not
//!   come, or nothing between two requests — closed (the timer of `hyper` is given, without which
//!   its wait of the headers does not run). The calls of the host run on threads of blocking, at
//!   most `McpSettings::blocking_threads`.
//! - **What is served**: `POST /mcp`, MCP over HTTP ([`t3dd_mcp::answer_http`]); `POST
//!   /v1/commands/<name>` (`?dry_run=true`), the route of the `http` template of the manual of
//!   UTCP, its body the arguments; `GET /utcp`, the manual. A request that panics is answered
//!   `500` with an envelope of error.
//! - **Nothing held while a call waits**: the server of MCP is locked only to read an exchange
//!   and to make its answer; the call of the host runs on a thread of blocking, holding nothing.
//! - **The body is read bounded**: past `mcp.max_message_bytes`, nothing more is read.
//! - **Its stop answers what it accepted**: the files go first, then the mark is raised; who stops
//!   it never waits, so that `http.disable` called through the server itself ends. Its thread
//!   accepts no more, cuts at once each connection whose request did not come whole, and gives
//!   the others `command.stop_wait_max_ms` at most, all together, to write their answer; then it
//!   cuts what is left. The end of the tool waits for that thread (`servers_ended`). An error of
//!   the system on an accept is said in the journal, and the loop accepts again after
//!   `http.accept_retry_ms`.

use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::task::Poll;
use std::time::{Duration, Instant};

use hyper::body::{Body, Incoming};
use hyper::header::{AUTHORIZATION, CACHE_CONTROL, CONTENT_TYPE, HOST, ORIGIN, WWW_AUTHENTICATE};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use t3dd_base::MessageTemplate;
use t3dd_command::{ClientSession, codes};
use t3dd_link::SessionToken;
use t3dd_mcp::{
    HostCall, HttpExchange, HttpStep, McpHost, McpServer, McpSettings, SettingsInbox, answer_http,
    finish_http, lose_http,
};
use t3dd_utcp::refusal_of;
use tokio::sync::Notify;

use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};

use crate::codes::{
    HTTP_BAD_REQUEST, HTTP_BODY_TIMEOUT, HTTP_BODY_TOO_LARGE, HTTP_FORBIDDEN, HTTP_ROUTE_UNKNOWN,
    HTTP_TOO_MANY_REQUESTS, HTTP_UNAUTHORIZED,
};
use crate::commands::tool_commands::{HttpStatusCommand, UtcpGetManualCommand};
use crate::relay::ToolHost;
use crate::remote::write_by_rename;
use crate::settings::HttpSettings;

/// Fixed (format): the route of MCP over HTTP.
const MCP_ROUTE: &str = "/mcp";
/// Fixed (format): the header that tells the client of a request from the others: the secret of its
/// session, 64 digits of base 16, the same at each of its requests. The manual of UTCP gives a new
/// one to each reader, in the templates of its tools.
const SESSION_HEADER: &str = "T3dd-Session";
/// Fixed (format): the start of the route of a command, its name after it.
const COMMANDS_ROUTE: &str = t3dd_command::COMMANDS_ROUTE;
/// Fixed (format): the route of the manual of UTCP.
const MANUAL_ROUTE: &str = "/utcp";
/// Fixed (format): the field of the manual in the result of `utcp.get_manual`.
const MANUAL_FIELD: &str = "manual";
/// Fixed (standard): the scheme of a bearer token (RFC 6750, §2.1).
const BEARER: &str = "Bearer ";
/// Fixed (standard): the type of a body of JSON.
const JSON_TYPE: &str = t3dd_command::JSON_MEDIA_TYPE;
/// Fixed (standard): the names of the local loopback a header `Host` may give.
const LOOPBACK_NAMES: &[&str] = &["127.0.0.1", "localhost"];
/// Fixed (format): the start of the names of the files of the tool in the private folder.
const TOOL_FILE_PREFIX: &str = "t";
/// Fixed (format): what marks a file of the server of the tool, before its extension.
const HTTP_MARK: &str = ".http";
/// Fixed (format): the end of the name of the announcement of the server of the tool.
const ANNOUNCEMENT_SUFFIX: &str = t3dd_base::joined_text!(HTTP_MARK, t3dd_base::JSON_EXTENSION);
/// Fixed (format): the end of the name of the file of its token.
const TOKEN_SUFFIX: &str = t3dd_base::joined_text!(HTTP_MARK, t3dd_link::TOKEN_SUFFIX);

/// The name of the announcement of the server of the tool of process `pid`, in the private
/// folder.
pub fn tool_announcement_file_name(pid: u32) -> String {
    format!("{TOOL_FILE_PREFIX}{pid}{ANNOUNCEMENT_SUFFIX}")
}

/// The name of the file of the token of the server of the tool of process `pid`.
pub fn tool_token_file_name(pid: u32) -> String {
    format!("{TOOL_FILE_PREFIX}{pid}{TOKEN_SUFFIX}")
}
/// Fixed (format): the name of the thread of the server.
const HTTP_THREAD: &str = "t3dd-cli-http";

/// The answer of a request whose handling panicked.
static PANICKED: MessageTemplate = MessageTemplate::checked(
    "the tool failed while it served this request; nothing more is known of its effect",
    &[],
    Some("read the state before calling again"),
    None,
);

/// What the server serves: the gate of the tool for HTTP, its server of MCP, its settings.
pub(crate) struct HttpGate {
    pub(crate) host: Arc<ToolHost>,
    /// Its sources of the tool's registry: closed once the server that stops has no call left, or
    /// at once when the tool stops, so that a call of HTTP still in flight lets the registry go.
    pub(crate) local: Arc<crate::local_gate::LocalGate>,
    pub(crate) mcp: Mutex<McpServer>,
    /// The box of the settings of its server of MCP: each new copy of `mcp.*` is posted there.
    pub(crate) inbox: SettingsInbox,
    /// The longest body read (`mcp.max_message_bytes`), as the last copy of `mcp.*` says it:
    /// read by each request without locking the server of MCP.
    pub(crate) max_message_bytes: AtomicU64,
    /// `http.*`, as the registry published it last.
    pub(crate) settings: Arc<Mutex<HttpSettings>>,
    /// The threads of blocking of its executor: `McpSettings::blocking_threads`.
    pub(crate) blocking_threads: usize,
}

impl HttpGate {
    /// Posts a new copy of `mcp.*` to its server of MCP.
    pub(crate) fn post(&self, settings: &McpSettings) {
        self.max_message_bytes
            .store(settings.max_message_bytes(), Ordering::Release);
        self.inbox.post(settings);
    }

    /// Ends its calls: one that waits for the tool's registry takes its answer when it came, and
    /// is answered cut otherwise; one relayed to a host is cut.
    fn close(&self) {
        self.local.close();
        self.host.close();
    }
}

impl std::fmt::Debug for HttpGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpGate").finish_non_exhaustive()
    }
}

/// What the thread of the server shares with the tool.
#[derive(Default)]
struct Shared {
    /// Raised: the loop ends at its next look.
    stopped: AtomicBool,
    /// Wakes the loop: its stop, or a connection that ended.
    woken: Notify,
    /// Tells each connection the stop of the server.
    stopping: Notify,
    /// The connections served now.
    connections: AtomicU64,
    /// The requests read whole whose answer is not made yet.
    calls: AtomicU64,
    /// Raised: it stops as the tool stops, once the journal may be closed: the process says the
    /// connections it cut (`servers_ended`).
    with_the_tool: AtomicBool,
}

/// The servers of the process whose thread has not ended, and the connections cut by those that
/// ended with the tool.
struct Servers {
    running: Vec<Arc<Shared>>,
    cut: u64,
}

/// The servers of the process, and what tells the end of one.
static SERVERS: (Mutex<Servers>, Condvar) = (
    Mutex::new(Servers {
        running: Vec::new(),
        cut: 0,
    }),
    Condvar::new(),
);

/// Counts the thread of a server until it wrote its last answer and let its gate go.
struct ServerThread(Arc<Shared>);

impl ServerThread {
    fn new(shared: &Arc<Shared>) -> Self {
        SERVERS.0.locked().running.push(Arc::clone(shared));
        Self(Arc::clone(shared))
    }
}

impl Drop for ServerThread {
    fn drop(&mut self) {
        let mut servers = SERVERS.0.locked();
        servers
            .running
            .retain(|shared| !Arc::ptr_eq(shared, &self.0));
        drop(servers);
        SERVERS.1.notify_all();
    }
}

/// Waits, `most` at most, until each server that was stopped wrote its answers, let its gate go
/// and ended: what the process does before it ends, which would cut them. How many connections
/// were cut before their answer was written: those a server that stopped with the tool cut at its
/// limit, and those of each server that has not ended.
pub(crate) fn servers_ended(most: Duration) -> u64 {
    let (servers, _waited) =
        SERVERS
            .1
            .wait_timeout_while_locked(SERVERS.0.locked(), most, |servers| {
                !servers.running.is_empty()
            });
    servers.running.iter().fold(servers.cut, |cut, shared| {
        cut.saturating_add(shared.connections.load(Ordering::Acquire))
    })
}

/// The tool stops: each server not ended, those `http.disable` stopped before included, has the
/// connections it cuts said by the process (`servers_ended`).
pub(crate) fn tool_stops() {
    for shared in &SERVERS.0.locked().running {
        shared.with_the_tool.store(true, Ordering::Release);
    }
}

/// Says that the server of `shared` cut `left` connections at `command.stop_wait_max_ms`: in the
/// journal, or by the process as it ends (`servers_ended`) when the tool stops with it.
fn say_cut(shared: &Shared, left: u64) {
    if shared.with_the_tool.load(Ordering::Acquire) {
        let mut servers = SERVERS.0.locked();
        servers.cut = servers.cut.saturating_add(left);
        return;
    }
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "the server of HTTP cut {} connections as it stopped: their answers were not written within command.stop_wait_max_ms",
        left
    );
}

/// A server of HTTP that runs; stopped when dropped.
pub(crate) struct HttpRunning {
    address: SocketAddr,
    gate: Arc<HttpGate>,
    shared: Arc<Shared>,
    /// Its announcement, written by [`HttpRunning::announce`], removed when it stops.
    announcement: PathBuf,
    /// The file of its token, removed when it stops.
    token_file: PathBuf,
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

    /// Writes its announcement, last: its clients find it from now on.
    ///
    /// # Errors
    ///
    /// The announcement could not be written in the private folder.
    pub(crate) fn announce(&self) -> io::Result<()> {
        let (announcement, token_file) = (&self.announcement, &self.token_file);
        let said = serde_json::json!({
            "pid": std::process::id(),
            "address": self.address.to_string(),
            "token_file": token_file.to_string_lossy(),
        });
        write_by_rename(announcement, said.to_string().as_bytes(), true)
    }

    /// What it serves.
    pub(crate) fn gate(&self) -> &HttpGate {
        &self.gate
    }

    /// The connections it serves now.
    pub(crate) fn connections(&self) -> u64 {
        self.shared.connections.load(Ordering::Acquire)
    }

    /// Stops it as the tool stops: its calls are ended too, since no host answers them any more;
    /// their answers are still written (`servers_ended`). Never waits for a call.
    pub(crate) fn stop_with_the_tool(self) {
        let gate = Arc::clone(&self.gate);
        tool_stops();
        // Its files gone and its loop told first.
        drop(self);
        gate.close();
    }
}

/// Its stop: its files removed first, then its loop and its connections told; its thread writes
/// the answers of the requests accepted, within `command.stop_wait_max_ms`. Never waits itself.
impl Drop for HttpRunning {
    fn drop(&mut self) {
        for file in [&self.announcement, &self.token_file] {
            let _removed = std::fs::remove_file(file);
        }
        self.shared.stopped.store(true, Ordering::Release);
        self.shared.woken.notify_one();
        self.shared.stopping.notify_waiters();
    }
}

/// Makes `dir`, the private folder, its parents first, then the folder itself in 0700 when it is
/// missing; an existing folder that is not the user's alone in 0700 is refused, the message
/// saying which folder and why (the token is never written there).
fn make_private_folder(dir: &Path) -> io::Result<()> {
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent)?;
    }
    t3dd_link::make_private(dir).map_err(|refused| {
        io::Error::other(format!(
            "the private folder {} is not used for the token of the server: {refused}",
            dir.display()
        ))
    })
}

/// Starts the server of `gate` on the port `port` of `127.0.0.1` (0: one the system gives), its
/// token written in `dir` once it listens; its announcement waits for [`HttpRunning::announce`],
/// once the tool holds it as its server, so that no client finds it before `http.status` and
/// `http.disable` do.
pub(crate) fn start(gate: Arc<HttpGate>, port: u16, dir: &Path) -> io::Result<HttpRunning> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let address = listener.local_addr()?;
    listener.set_nonblocking(true)?;
    let token = SessionToken::draw().map_err(|_| io::Error::other("no random of the system"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(gate.blocking_threads)
        .build()?;
    let shared = Arc::new(Shared::default());
    let token_file = dir.join(tool_token_file_name(std::process::id()));
    let announcement = dir.join(tool_announcement_file_name(std::process::id()));
    // The server is a value from here: a failure below stops it, its files removed.
    let running = HttpRunning {
        address,
        gate: Arc::clone(&gate),
        shared: Arc::clone(&shared),
        announcement,
        token_file: token_file.clone(),
    };
    let served_token = Arc::new(token);
    let served = Served {
        gate,
        token: Arc::clone(&served_token),
        shared,
        port: address.port(),
    };
    let counted = ServerThread::new(&running.shared);
    std::thread::Builder::new()
        .name(HTTP_THREAD.to_owned())
        .spawn(move || {
            let gate = Arc::clone(&served.gate);
            runtime.block_on(async {
                accept(listener, served.clone()).await;
                drain(&served).await;
            });
            drop(served);
            // The connections left and the calls they wait for are let go, never waited for.
            runtime.shutdown_background();
            gate.close();
            // Its hold of the registry goes, maybe the last one, which ends the registry here.
            drop(gate);
            // Last: the process may end now, and would cut what is above.
            drop(counted);
        })?;
    make_private_folder(dir)?;
    write_by_rename(&token_file, served_token.to_text().as_bytes(), true)?;
    Ok(running)
}

/// What each connection of the server reads.
#[derive(Clone)]
struct Served {
    gate: Arc<HttpGate>,
    token: Arc<SessionToken>,
    shared: Arc<Shared>,
    port: u16,
}

/// `work` until it ends, `None` when `woken` ends first; `work` is looked at first.
async fn until_woken<T>(
    mut work: Pin<&mut impl Future<Output = T>>,
    mut woken: Pin<&mut impl Future<Output = ()>>,
) -> Option<T> {
    std::future::poll_fn(|context| {
        if let Poll::Ready(done) = work.as_mut().poll(context) {
            return Poll::Ready(Some(done));
        }
        woken.as_mut().poll(context).map(|()| None)
    })
    .await
}

/// `work` until it ends, `None` when the server is woken first (its stop, or a connection that
/// ended) or is stopped already.
async fn work_or_woken<T>(shared: &Shared, work: Pin<&mut impl Future<Output = T>>) -> Option<T> {
    let mut woken = pin!(shared.woken.notified());
    // Enabled before the mark is read: a stop raised after the read wakes this wait.
    woken.as_mut().enable();
    if shared.stopped.load(Ordering::Acquire) {
        return None;
    }
    until_woken(work, woken).await
}

/// `work` until it ends, `None` when the server stops first; a wake of another cause (a
/// connection that ended) lets it go on.
async fn unless_stopped<T>(shared: &Shared, work: impl Future<Output = T>) -> Option<T> {
    let mut work = pin!(work);
    loop {
        if let Some(done) = work_or_woken(shared, work.as_mut()).await {
            return Some(done);
        }
        if shared.stopped.load(Ordering::Acquire) {
            return None;
        }
    }
}

/// Counts a connection while it lives: given back when its task ends, or is dropped by the stop.
struct Counted(Arc<Shared>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::AcqRel);
        self.0.woken.notify_one();
    }
}

/// Counts a request read whole until its answer is made.
struct Called(Arc<Shared>);

impl Called {
    fn new(shared: &Arc<Shared>) -> Self {
        shared.calls.fetch_add(1, Ordering::AcqRel);
        Self(Arc::clone(shared))
    }
}

impl Drop for Called {
    fn drop(&mut self) {
        self.0.calls.fetch_sub(1, Ordering::AcqRel);
        self.0.woken.notify_one();
    }
}

/// The task that serves a request, ended with its connection when the server stops: a request
/// whose body was cut by the stop never becomes a call.
struct EndedByTheStop(Arc<Shared>, tokio::task::AbortHandle);

impl Drop for EndedByTheStop {
    fn drop(&mut self) {
        if self.0.stopped.load(Ordering::Acquire) {
            self.1.abort();
        }
    }
}

/// Lets the connections of a server that stopped accepting write their answers, until none is
/// left or `command.stop_wait_max_ms` has passed: those left then are cut, and said. Its gate is
/// closed as soon as no call is left, so that its places in the registry serve the next server
/// while a slow client still reads.
async fn drain(served: &Served) {
    let shared = &served.shared;
    let mut limit = pin!(tokio::time::sleep(served.gate.local.stop_wait_max()));
    let mut closed = false;
    loop {
        let mut woken = pin!(shared.woken.notified());
        // Enabled before the counts are read: an end told after the read wakes this wait.
        woken.as_mut().enable();
        let left = shared.connections.load(Ordering::Acquire);
        if left == 0 {
            return;
        }
        if !closed && shared.calls.load(Ordering::Acquire) == 0 {
            served.gate.close();
            closed = true;
        }
        if until_woken(limit.as_mut(), woken).await.is_some() {
            say_cut(shared, left);
            return;
        }
    }
}

/// Serves `stream` until its client ends it, or the server stops: then cut at once when no
/// request of it was read whole, else ended once its answer is written.
async fn serve_connection<S>(stream: S, served: Served)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let shared = Arc::clone(&served.shared);
    let idle = served.gate.settings.locked().idle_timeout();
    let rate = Arc::new(Mutex::new((Instant::now(), 0_u32)));
    // Whether the last request of this connection was read whole.
    let accepted = Arc::new(AtomicBool::new(false));
    let accepting = Arc::clone(&accepted);
    let service = hyper::service::service_fn(move |request| {
        accepting.store(false, Ordering::Release);
        let (served, rate, accepted) = (served.clone(), Arc::clone(&rate), Arc::clone(&accepting));
        async move {
            Ok::<_, std::convert::Infallible>(
                answer_or_internal(request, served, rate, accepted).await,
            )
        }
    });
    let mut connection = pin!(
        hyper::server::conn::http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(idle)
            .serve_connection(TokioIo::new(stream), service)
    );
    let mut stopping = pin!(shared.stopping.notified());
    // Enabled before the mark is read: a stop raised after the read wakes this wait.
    stopping.as_mut().enable();
    if !shared.stopped.load(Ordering::Acquire)
        && until_woken(connection.as_mut(), stopping).await.is_some()
    {
        return;
    }
    if accepted.load(Ordering::Acquire) {
        connection.as_mut().graceful_shutdown();
        let _written = connection.await;
    }
}

/// Accepts connections until the stop of the server, at most `http.max_connections` at once;
/// each is served on a task of its own. An error of the system is said, and the loop accepts
/// again after `http.accept_retry_ms`.
async fn accept(listener: TcpListener, served: Served) {
    let listener = match tokio::net::TcpListener::from_std(listener) {
        Ok(listener) => listener,
        Err(error) => {
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "the server of HTTP does not listen: {}",
                error.to_string().as_str()
            );
            return;
        }
    };
    let shared = Arc::clone(&served.shared);
    loop {
        // Room first: past the bound, the next connection waits at the door.
        loop {
            let most = served.gate.settings.locked().max_connections();
            if shared.connections.load(Ordering::Acquire) < most {
                break;
            }
            let _woken = work_or_woken(&shared, pin!(std::future::pending::<()>())).await;
            if shared.stopped.load(Ordering::Acquire) {
                return;
            }
        }
        let Some(accepted) = unless_stopped(&shared, listener.accept()).await else {
            return;
        };
        let stream = match accepted {
            Ok((stream, _peer)) => stream,
            Err(error) => {
                let retry = served.gate.settings.locked().accept_retry();
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the server of HTTP could not accept a connection: {}; it accepts again in {} ms",
                    error.to_string().as_str(),
                    u64::try_from(retry.as_millis()).unwrap_or(u64::MAX)
                );
                if unless_stopped(&shared, tokio::time::sleep(retry))
                    .await
                    .is_none()
                {
                    return;
                }
                continue;
            }
        };
        shared.connections.fetch_add(1, Ordering::AcqRel);
        let counted = Counted(Arc::clone(&shared));
        let served = served.clone();
        tokio::spawn(async move {
            let _counted = counted;
            serve_connection(stream, served).await;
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

/// `bytes` as a text, moved without a copy when they are UTF-8.
fn text_of(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

/// Whether a header `Host` names the local loopback at `port`.
fn local_host(host: &str, port: u16) -> bool {
    let (name, given) = host.rsplit_once(':').unwrap_or((host, ""));
    LOOPBACK_NAMES.contains(&name) && given.parse::<u16>().ok() == Some(port)
}

/// Whether a request of a connection passes its count, `most` in `window` (`http.rate_window_s`):
/// counts it.
fn within_rate(rate: &Mutex<(Instant, u32)>, most: u32, window: Duration) -> bool {
    let mut rate = rate.locked();
    if rate.0.elapsed() >= window {
        *rate = (Instant::now(), 0);
    }
    rate.1 = rate.1.saturating_add(1);
    rate.1 <= most
}

/// Whether the query of a route of a command asks a dry run: each pair split on `&`; `None` for
/// any parameter but `dry_run`, or a value of it but `true` and `false` (C8).
fn dry_run_of(query: Option<&str>) -> Option<bool> {
    let mut dry_run = false;
    for pair in query
        .unwrap_or_default()
        .split('&')
        .filter(|pair| !pair.is_empty())
    {
        let (name, value) = pair.split_once('=')?;
        if name != t3dd_command::DRY_RUN_PARAMETER {
            return None;
        }
        // `true` or `false`, nothing else.
        dry_run = value.parse().ok()?;
    }
    Some(dry_run)
}

/// What tells the client of a request, by its header [`SESSION_HEADER`]: none when it does not say
/// it. The reason of the refusal of one that is no secret drawn: a text another client could guess
/// would share its accords.
fn session_of(headers: &hyper::HeaderMap) -> Result<Option<ClientSession>, &'static str> {
    let Some(given) = headers.get(SESSION_HEADER) else {
        return Ok(None);
    };
    given
        .to_str()
        .ok()
        .and_then(SessionToken::from_text)
        .map(|secret| {
            Some(ClientSession {
                key: secret.to_text().into(),
            })
        })
        .ok_or("its header T3dd-Session is not 64 digits of base 16 in small letters")
}

/// The manual of UTCP `manual`, for the client that reads it now: the secret of its session, drawn
/// here, in the headers of each template of HTTP, so that its calls are told from those of another.
/// The manual as it is where the system gives no random bytes: its calls then have no session.
fn manual_of_a_client(manual: &str) -> String {
    let (Ok(secret), Ok(mut read)) = (
        SessionToken::draw(),
        serde_json::from_str::<serde_json::Value>(manual),
    ) else {
        return manual.to_owned();
    };
    let secret = secret.to_text();
    let tools = read["tools"].as_array_mut();
    for tool in tools.into_iter().flatten() {
        let template = &mut tool["tool_call_template"];
        // Only the templates of HTTP have an address.
        if template.get("url").is_some() {
            template["headers"][SESSION_HEADER] = secret.as_str().into();
        }
    }
    read.to_string()
}

/// How a body was read.
enum Read {
    /// Whole, or cut one byte past the bound.
    Body(Vec<u8>),
    /// The connection failed within it.
    Broken,
    /// It did not come within `http.idle_timeout_ms`.
    Silent,
}

/// The body of a request, read at most `most` bytes and one more: a body longer than `most` is
/// read no further, and is known so by its length; each part waited for `idle` at most.
async fn bounded_body(mut body: Incoming, most: usize, idle: Duration) -> Read {
    let lower = usize::try_from(body.size_hint().lower()).unwrap_or(usize::MAX);
    let mut read = Vec::with_capacity(lower.min(most.saturating_add(1)));
    while read.len() <= most {
        let next =
            std::future::poll_fn(|context| std::pin::Pin::new(&mut body).poll_frame(context));
        let Ok(frame) = tokio::time::timeout(idle, next).await else {
            return Read::Silent;
        };
        match frame {
            None => break,
            Some(Ok(frame)) => {
                if let Some(data) = frame.data_ref() {
                    let room = most.saturating_add(1).saturating_sub(read.len());
                    read.extend_from_slice(&data[..data.len().min(room)]);
                }
            }
            Some(Err(_)) => return Read::Broken,
        }
    }
    Read::Body(read)
}

/// Calls the host for `name` with `args`, for the client `session` tells, on a thread of blocking: nothing of the server is held.
/// `None` when the call panicked.
/// Given up when `client` leaves before its answer.
async fn call_off_the_executor(
    host: Arc<ToolHost>,
    client: &mut Client,
    (name, args): (String, String),
    session: Option<ClientSession>,
) -> Option<Vec<u8>> {
    let given_up = Arc::new(AtomicBool::new(false));
    let (told, flag) = (Arc::clone(&host), Arc::clone(&given_up));
    let called = tokio::task::spawn_blocking(move || {
        host.call(&HostCall {
            session: session.as_ref(),
            cancelled: Some(&given_up),
            ..HostCall::new(&name, &args)
        })
    });
    let give_up = move || {
        flag.store(true, Ordering::Release);
        told.call_cancelled(&flag);
    };
    answered_or_given_up(client, called, give_up).await
}

/// Changes when the client of a request left before its answer: its connection let go of it.
type Client = tokio::sync::watch::Receiver<()>;

/// A call given up unless its answer came: told once, as its client leaves, or as the stop of the
/// server lets go of its request.
struct GivenUp<F: FnOnce()>(Option<F>);

impl<F: FnOnce()> Drop for GivenUp<F> {
    fn drop(&mut self) {
        if let Some(give_up) = self.0.take() {
            give_up();
        }
    }
}

/// What `called` answers, `None` when it panicked. `give_up` is told when `client` leaves first:
/// what the call still asks a person goes with it, so that nothing is done for nobody. A call sent
/// to the host that asks nothing goes on to its end; one not sent yet is never sent.
async fn answered_or_given_up<T>(
    client: &mut Client,
    called: tokio::task::JoinHandle<T>,
    give_up: impl FnOnce(),
) -> Option<T> {
    let mut unless_answered = GivenUp(Some(give_up));
    let mut called = pin!(called);
    let left = pin!(async {
        let _left = client.changed().await;
    });
    if let Some(answered) = until_woken(called.as_mut(), left).await {
        unless_answered.0 = None;
        return answered.ok();
    }
    drop(unless_answered);
    called.await.ok()
}

/// The refusal of a request past the rate of its connection.
static TOO_MANY: MessageTemplate = MessageTemplate::checked(
    "more than {most} requests in {seconds} s on this connection",
    &["most", "seconds"],
    Some("wait, or raise http.max_requests_per_s"),
    Some(HttpStatusCommand::NAME),
);

/// The refusal of a request that does not come from the local loopback, or from an origin
/// admitted.
static FORBIDDEN: MessageTemplate = MessageTemplate::checked(
    "the request does not come from the local loopback at the port of the server, or from an origin of http.allowed_origins: {why}",
    &["why"],
    Some(
        "call 127.0.0.1 at the port of the server; admit the origin of a page by http.allowed_origins",
    ),
    Some(HttpStatusCommand::NAME),
);

/// The refusal of a request without the token of the server.
static UNAUTHORIZED: MessageTemplate = MessageTemplate::checked(
    "the request does not carry the bearer token of the server",
    &[],
    Some(
        "send `Authorization: Bearer <token>`, the token read from the file t<pid>.http.token of the private folder",
    ),
    None,
);

/// The refusal of a request the server does not read.
static BAD_REQUEST: MessageTemplate = MessageTemplate::checked(
    "the request is not read: {why}",
    &["why"],
    Some("give the arguments as the body, and no parameter but dry_run=true or dry_run=false"),
    None,
);

/// The refusal of a body that does not come in time.
static BODY_TIMEOUT: MessageTemplate = MessageTemplate::checked(
    "the body of the request did not come within {wait_ms} ms",
    &["wait_ms"],
    Some("send the body at once, or raise http.idle_timeout_ms"),
    None,
);

/// The refusal of a body longer than the server reads.
static BODY_TOO_LARGE: MessageTemplate = MessageTemplate::checked(
    "the body of the request is longer than {most} bytes: it is not read further",
    &["most"],
    Some("make the arguments smaller, or raise mcp.max_message_bytes"),
    None,
);

/// The refusal of a route the server does not serve.
static ROUTE_UNKNOWN: MessageTemplate = MessageTemplate::checked(
    "{method} {path} is no route of the server: POST /mcp, POST /v1/commands/<name>, GET /utcp",
    &["method", "path"],
    None,
    None,
);

/// A kind of refusal of the server: its status of HTTP, the code of its envelope, its message.
struct Refusal {
    status: StatusCode,
    code: t3dd_base::ErrorCode,
    template: &'static MessageTemplate,
}

/// A request past the rate of its connection.
static REFUSED_RATE: Refusal = Refusal {
    status: StatusCode::TOO_MANY_REQUESTS,
    code: HTTP_TOO_MANY_REQUESTS,
    template: &TOO_MANY,
};
/// A request of another `Host` or `Origin`.
static REFUSED_FORBIDDEN: Refusal = Refusal {
    status: StatusCode::FORBIDDEN,
    code: HTTP_FORBIDDEN,
    template: &FORBIDDEN,
};
/// A request without the token.
static REFUSED_UNAUTHORIZED: Refusal = Refusal {
    status: StatusCode::UNAUTHORIZED,
    code: HTTP_UNAUTHORIZED,
    template: &UNAUTHORIZED,
};
/// A request not read.
static REFUSED_BAD_REQUEST: Refusal = Refusal {
    status: StatusCode::BAD_REQUEST,
    code: HTTP_BAD_REQUEST,
    template: &BAD_REQUEST,
};
/// A body that did not come in time.
static REFUSED_BODY_TIMEOUT: Refusal = Refusal {
    status: StatusCode::REQUEST_TIMEOUT,
    code: HTTP_BODY_TIMEOUT,
    template: &BODY_TIMEOUT,
};
/// A body too long.
static REFUSED_BODY_TOO_LARGE: Refusal = Refusal {
    status: StatusCode::PAYLOAD_TOO_LARGE,
    code: HTTP_BODY_TOO_LARGE,
    template: &BODY_TOO_LARGE,
};
/// A route not served.
static REFUSED_ROUTE: Refusal = Refusal {
    status: StatusCode::NOT_FOUND,
    code: HTTP_ROUTE_UNKNOWN,
    template: &ROUTE_UNKNOWN,
};

/// A refusal of the server of the kind `kind`, with an envelope of error (C9): every answer of the
/// server says why, in the format of every answer.
fn refused(
    host: &ToolHost,
    kind: &Refusal,
    values: Vec<(&'static str, String)>,
) -> Response<String> {
    answer(
        kind.status,
        text_of(host.refused(refusal_of(kind.code, kind.template, values))),
    )
}

/// The answer of a request that panicked: `500`, with an envelope of error (C9).
fn internal(host: &ToolHost) -> Response<String> {
    answer(
        StatusCode::INTERNAL_SERVER_ERROR,
        text_of(host.refused(refusal_of(codes::INTERNAL, &PANICKED, Vec::new()))),
    )
}

/// Serves one request on a task of its own: one that panics is answered `500`, with an envelope
/// of error.
async fn answer_or_internal(
    request: Request<Incoming>,
    served: Served,
    rate: Arc<Mutex<(Instant, u32)>>,
    accepted: Arc<AtomicBool>,
) -> Response<String> {
    let host = Arc::clone(&served.gate.host);
    let shared = Arc::clone(&served.shared);
    // Let go of with this answer, when the client leaves before it: `serve` sees it.
    let (_reads, client) = tokio::sync::watch::channel(());
    let serving = tokio::spawn(serve(request, served, rate, accepted, client));
    let _ended_by_the_stop = EndedByTheStop(shared, serving.abort_handle());
    serving.await.unwrap_or_else(|_| internal(&host))
}

/// Serves one request of `client`; `accepted` is raised once it is read whole.
async fn serve(
    request: Request<Incoming>,
    served: Served,
    rate: Arc<Mutex<(Instant, u32)>>,
    accepted: Arc<AtomicBool>,
    mut client: Client,
) -> Response<String> {
    let gate = &served.gate;
    let (parts, body) = request.into_parts();
    let headers = &parts.headers;
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value: &hyper::header::HeaderValue| value.to_str().ok())
    };
    let origin = header(ORIGIN.as_str());
    let (most, window, idle, origin_admitted) = {
        let settings = gate.settings.locked();
        (
            settings.requests_per_window(),
            settings.rate_window(),
            settings.idle_timeout(),
            origin.is_none_or(|origin| settings.admits_origin(origin)),
        )
    };
    let host = &gate.host;
    if !within_rate(&rate, most, window) {
        let said = vec![
            ("most", most.to_string()),
            ("seconds", window.as_secs().to_string()),
        ];
        return refused(host, &REFUSED_RATE, said);
    }
    let not_admitted = if !header(HOST.as_str()).is_some_and(|host| local_host(host, served.port)) {
        Some("its Host")
    } else if !origin_admitted {
        Some("its Origin")
    } else {
        None
    };
    if let Some(why) = not_admitted {
        return refused(host, &REFUSED_FORBIDDEN, vec![("why", why.to_owned())]);
    }
    let bearer = header(AUTHORIZATION.as_str()).and_then(|given| given.strip_prefix(BEARER));
    if !bearer.is_some_and(|given| served.token.matches(given.as_bytes())) {
        let mut refused = refused(host, &REFUSED_UNAUTHORIZED, Vec::new());
        refused.headers_mut().insert(
            WWW_AUTHENTICATE,
            hyper::header::HeaderValue::from_static("Bearer"),
        );
        return refused;
    }
    let session = match session_of(headers) {
        Ok(session) => session,
        Err(why) => {
            return refused(host, &REFUSED_BAD_REQUEST, vec![("why", why.to_owned())]);
        }
    };
    let method = &parts.method;
    let path = parts.uri.path();
    let most =
        usize::try_from(gate.max_message_bytes.load(Ordering::Acquire)).unwrap_or(usize::MAX);
    let body = match bounded_body(body, most, idle).await {
        Read::Body(body) => body,
        Read::Broken => {
            return refused(
                host,
                &REFUSED_BAD_REQUEST,
                vec![("why", "its body broke".to_owned())],
            );
        }
        Read::Silent => {
            return refused(
                host,
                &REFUSED_BODY_TIMEOUT,
                vec![("wait_ms", idle.as_millis().to_string())],
            );
        }
    };
    // Read whole: its answer is written even when the server stops now.
    let _called = Called::new(&served.shared);
    accepted.store(true, Ordering::Release);
    if path == MCP_ROUTE {
        let exchange = HttpExchange {
            method: method.as_str(),
            mcp_method: header("mcp-method"),
            mcp_name: header("mcp-name"),
            session: session.as_ref(),
            body: &body,
        };
        return serve_mcp(gate, &mut client, &exchange).await;
    }
    if body.len() > most {
        return refused(
            host,
            &REFUSED_BODY_TOO_LARGE,
            vec![("most", most.to_string())],
        );
    }
    if method == Method::GET && path == MANUAL_ROUTE {
        let Some(envelope) = call_off_the_executor(
            Arc::clone(&gate.host),
            &mut client,
            (UtcpGetManualCommand::NAME.to_owned(), "{}".to_owned()),
            session,
        )
        .await
        else {
            return internal(&gate.host);
        };
        let manual = t3dd_command::WrittenEnvelope::read(&envelope)
            .and_then(|read| read.result_text(MANUAL_FIELD).map(manual_of_a_client));
        return match manual {
            Some(manual) => {
                let mut told = answer(StatusCode::OK, manual);
                // It holds a secret: its reader writes it in no cache.
                told.headers_mut().insert(
                    CACHE_CONTROL,
                    hyper::header::HeaderValue::from_static("no-store"),
                );
                told
            }
            None => answer(StatusCode::INTERNAL_SERVER_ERROR, text_of(envelope)),
        };
    }
    if method == Method::POST
        && let Some(name) = path
            .strip_prefix(COMMANDS_ROUTE)
            .filter(|name| !name.is_empty())
    {
        let Some(dry_run) = dry_run_of(parts.uri.query()) else {
            return refused(
                host,
                &REFUSED_BAD_REQUEST,
                vec![(
                    "why",
                    "a parameter other than dry_run=true or dry_run=false".to_owned(),
                )],
            );
        };
        let args = if body.is_empty() {
            "{}".to_owned()
        } else {
            text_of(body)
        };
        let call = crate::terminal::made_call_text(name, args, dry_run);
        let host = Arc::clone(&gate.host);
        let Some(envelope) =
            call_off_the_executor(host, &mut client, (call.name, call.args), session).await
        else {
            return internal(&gate.host);
        };
        return answer(StatusCode::OK, text_of(envelope));
    }
    refused(
        host,
        &REFUSED_ROUTE,
        vec![
            ("method", method.as_str().to_owned()),
            ("path", path.to_owned()),
        ],
    )
}

/// Serves one exchange of MCP of `client`: the server locked to read it and to make its answer,
/// never while the host is called.
async fn serve_mcp(
    gate: &Arc<HttpGate>,
    client: &mut Client,
    exchange: &HttpExchange<'_>,
) -> Response<String> {
    let mut step = answer_http(&mut gate.mcp.locked(), exchange);
    loop {
        match step {
            HttpStep::Answered(reply) => {
                let status =
                    StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
                return answer(status, text_of(reply.body));
            }
            HttpStep::Call(call) => {
                let (told, number) = (Arc::clone(gate), call.number());
                let give_up = move || {
                    if let Some(number) = number {
                        lose_http(&mut told.mcp.locked(), number);
                    }
                };
                let called = tokio::task::spawn_blocking(move || call.call_host());
                let Some(called) = answered_or_given_up(client, called, give_up).await else {
                    return internal(&gate.host);
                };
                step = finish_http(&mut gate.mcp.locked(), called);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A private folder whose parents are missing is made; one open to others is refused, the
    /// message naming it.
    #[cfg(unix)]
    #[test]
    fn the_private_folder_is_made_or_refused_by_name() -> t3dd_base::test_support::Outcome {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = t3dd_base::test_support::TestFolder::new("cli-http-private");
        let deep = folder
            .path()
            .join("a")
            .join("b")
            .join(t3dd_user_folders::ENGINE_USER_FOLDER);
        make_private_folder(&deep)?;
        assert!(deep.is_dir());
        let open = folder.path().join("open");
        std::fs::create_dir(&open)?;
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755))?;
        let refused = make_private_folder(&open)
            .err()
            .map(|error| error.to_string());
        assert!(
            refused.as_deref().is_some_and(
                |said| said.contains(&open.display().to_string()) && said.contains("0700")
            ),
            "{refused:?}"
        );
        Ok(())
    }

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
        let long = Duration::from_secs(60);
        assert!(within_rate(&rate, 2, long));
        assert!(within_rate(&rate, 2, long));
        assert!(!within_rate(&rate, 2, long));
        // The time asked is over: counted anew.
        assert!(within_rate(&rate, 2, Duration::ZERO));
    }

    /// A parameter beside `dry_run` is refused, never read as no dry run (C8).
    #[test]
    fn a_query_with_another_parameter_is_refused() {
        assert_eq!(dry_run_of(None), Some(false));
        assert_eq!(dry_run_of(Some("dry_run=true")), Some(true));
        assert_eq!(dry_run_of(Some("dry_run=false")), Some(false));
        assert_eq!(dry_run_of(Some("dry_run=true&x=1")), None);
        assert_eq!(dry_run_of(Some("x=1&dry_run=true")), None);
        assert_eq!(dry_run_of(Some("dry_run=yes")), None);
        assert_eq!(dry_run_of(Some("dry_run")), None);
    }

    /// A server started is not announced before the tool holds it: no client finds it before
    /// `http.status` says it on, or before `http.disable` can stop it; announced, its
    /// announcement says its address, and it goes with the server.
    #[test]
    fn a_server_is_announced_only_once_held() -> t3dd_base::test_support::Outcome {
        let folder = t3dd_base::test_support::TestFolder::new("cli-http-announced");
        let gate = test_gate(&[&t3dd_command::CORE_SET])?;
        let dir = folder.path().join(t3dd_user_folders::ENGINE_USER_FOLDER);
        let running = start(gate, 0, &dir)?;
        let announcement = dir.join(tool_announcement_file_name(std::process::id()));
        assert!(!announcement.exists(), "announced before it is held");
        running.announce()?;
        let said: serde_json::Value = serde_json::from_slice(&std::fs::read(&announcement)?)?;
        assert_eq!(said["address"], running.address().to_string(), "{said}");
        drop(running);
        assert!(!announcement.exists(), "its announcement outlives it");
        Ok(())
    }

    /// A gate of HTTP over a registry of the tests of `sets`, its source of the class `observe`.
    fn test_gate(
        sets: &[&'static t3dd_command::CommandSet],
    ) -> Result<Arc<HttpGate>, Box<dyn std::error::Error>> {
        test_gate_within(sets, None)
    }

    /// `test_gate`, `command.stop_wait_max_ms` at `stop_wait_ms` when it is given.
    fn test_gate_within(
        sets: &[&'static t3dd_command::CommandSet],
        stop_wait_ms: Option<u32>,
    ) -> Result<Arc<HttpGate>, Box<dyn std::error::Error>> {
        use t3dd_command::{Effect, Grants};
        let grants = Arc::new(|| Grants::NONE.grant(Effect::Observe));
        test_gate_granted(sets, stop_wait_ms, grants, None)
    }

    /// `test_gate_within`, the scopes of its source given by `grants`, which goes with the gate,
    /// attached to `remote`.
    fn test_gate_granted(
        sets: &[&'static t3dd_command::CommandSet],
        stop_wait_ms: Option<u32>,
        grants: crate::local_gate::LiveGrants,
        remote: Option<crate::remote::RemoteHost>,
    ) -> Result<Arc<HttpGate>, Box<dyn std::error::Error>> {
        use t3dd_command::{AuthorKind, CallOrigin, CommandSettingsChanged, CommandSettingsValues};
        let registry = Arc::new(t3dd_command::test_support::test_registry(sets, Vec::new())?);
        if let Some(stop_wait_max_ms) = stop_wait_ms {
            let before = t3dd_command::test_support::test_command_settings();
            let after = CommandSettingsValues {
                stop_wait_max_ms,
                ..before.clone()
            };
            registry.apply_settings(&after, &CommandSettingsChanged::between(&before, &after));
        }
        let local = Arc::new(crate::local_gate::LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Link,
            Arc::clone(&grants),
            (AuthorKind::Agent, 1),
            1,
        )?);
        let host = Arc::new(ToolHost::new(
            Box::new(crate::local_gate::SharedGate(Arc::clone(&local))),
            registry,
            remote,
            Some(grants),
            &crate::settings::CliSettings::default(),
            None,
        ));
        let mcp = McpServer::new(
            Box::new(crate::local_gate::SharedGate(Arc::clone(&host))),
            McpSettings::default(),
        );
        let inbox = mcp.settings_inbox();
        Ok(Arc::new(HttpGate {
            host,
            local,
            mcp: Mutex::new(mcp),
            inbox,
            max_message_bytes: AtomicU64::new(McpSettings::default().max_message_bytes()),
            settings: Arc::new(Mutex::new(HttpSettings::default())),
            blocking_threads: 1,
        }))
    }

    /// The context of the tool the test of the stop reads, as `http.status` reads the tool's.
    static CONTEXT_OF_TEST: std::sync::OnceLock<crate::commands::ToolContext> =
        std::sync::OnceLock::new();

    /// A command of the tests that reads the server of the tool, as `http.status` does, once the
    /// test lets it.
    #[t3dd_command::command_set]
    mod look_commands {
        use t3dd_base::sync::MutexThroughPoison;
        use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};

        /// Read the server of the tool of the test once let go on.
        #[command(name = "session.server.get", effect = observe, phase = immediate,
                  scope = global, example(args = "{}"))]
        fn server_look(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
            super::hold_at(4, 1);
            let _reached = super::hold_reached(4, 2);
            if let Some(context) = super::CONTEXT_OF_TEST.get() {
                drop(context.http.locked());
            }
            Ok(NoResult::default())
        }
    }

    /// The stop of the tool while a call of its server of HTTP reads the server (`http.status`):
    /// the server is taken, then let go once the lock is given back, so that the call ends and
    /// the stop with it — never the two waiting for each other.
    #[test]
    fn the_stop_and_a_call_reading_the_server_never_wait_for_each_other()
    -> t3dd_base::test_support::Outcome {
        use t3dd_base::test_support::{TEST_WAIT_LIMIT, TestFolder, until_within};
        let folder = TestFolder::new("cli-http-stop");
        let gate = test_gate(&[&t3dd_command::CORE_SET, &look_commands::SET])?;
        let running = start(
            Arc::clone(&gate),
            0,
            &folder.path().join(t3dd_user_folders::ENGINE_USER_FOLDER),
        )?;
        let context = CONTEXT_OF_TEST.get_or_init(|| crate::commands::ToolContext {
            private_dir: None,
            private_folder_words: Vec::new(),
            registry: std::sync::Weak::new(),
            cli: Mutex::default(),
            utcp: Mutex::default(),
            http_settings: Arc::default(),
            http_grants: Mutex::new(t3dd_command::Grants::NONE),
            provider: Arc::default(),
            vcs: Mutex::default(),
            mcp: Mutex::default(),
            mcp_inbox: std::sync::OnceLock::new(),
            host: Mutex::default(),
            http_maker: std::sync::OnceLock::new(),
            http: Mutex::new(None),
            stops: Mutex::default(),
        });
        *context.http.locked() = Some(running);
        let (ended, heard) = std::sync::mpsc::channel();
        let calling = Arc::clone(&gate);
        let call_ended = ended.clone();
        let _call = std::thread::spawn(move || {
            let _answer = calling
                .local
                .call(&t3dd_mcp::HostCall::new("session.server.get", "{}"));
            let _told = call_ended.send("call");
        });
        assert!(hold_reached(4, 1), "the call never held its source");
        let _stop = std::thread::spawn(move || {
            context.stop();
            let _told = ended.send("stop");
        });
        // The server taken by the stop, the lock given back: the call may read it.
        let taken = until_within(TEST_WAIT_LIMIT, Duration::from_millis(1), &mut || {
            context.http.try_lock().is_ok_and(|server| server.is_none())
        });
        hold_at(4, 2);
        assert!(
            taken,
            "the stop holds the lock of the server while it stops the server"
        );
        let mut done = Vec::new();
        for _ in 0..2 {
            done.push(heard.recv_timeout(TEST_WAIT_LIMIT)?);
        }
        done.sort_unstable();
        assert_eq!(done, ["call", "stop"]);
        Ok(())
    }

    /// Where the command of a test of the stop is: 0 not called, 1 holding its caller, 2 let go,
    /// 3 ended (`session.left.get` alone).
    static HOLDS: [(Mutex<u8>, Condvar); 5] = [const { (Mutex::new(0), Condvar::new()) }; 5];

    /// Moves the hold `at` to `step`.
    fn hold_at(at: usize, step: u8) {
        *HOLDS[at].0.locked() = step;
        HOLDS[at].1.notify_all();
    }

    /// Waits until the hold `at` is at `step`, the bound of a wait of the tests at most.
    fn hold_reached(at: usize, step: u8) -> bool {
        let (_reached, waited) = HOLDS[at].1.wait_timeout_while_locked(
            HOLDS[at].0.locked(),
            t3dd_base::test_support::TEST_WAIT_LIMIT,
            |now| *now < step,
        );
        !waited.timed_out()
    }

    /// A client of `running` that sent `body` to `path`, and reads nothing yet.
    fn sent(
        running: &HttpRunning,
        method: &str,
        path: &str,
        body: &str,
    ) -> io::Result<std::net::TcpStream> {
        sent_by(running, (method, path, body), None)
    }

    /// [`sent`], by the client whose secret is `session`.
    fn sent_by(
        running: &HttpRunning,
        (method, path, body): (&str, &str, &str),
        session: Option<&str>,
    ) -> io::Result<std::net::TcpStream> {
        let session = session.map_or_else(String::new, |secret| {
            format!("{SESSION_HEADER}: {secret}\r\n")
        });
        let token = std::fs::read_to_string(&running.token_file)?;
        let (address, length) = (running.address(), body.len());
        let said = format!(
            "{method} {path} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\n{session}Connection: close\r\nContent-Length: {length}\r\n\r\n{body}"
        );
        client(running, &said)
    }

    /// What `running` answers to `body` sent to `path`, read to the end.
    fn answered(running: &HttpRunning, method: &str, path: &str, body: &str) -> io::Result<String> {
        let mut answer = String::new();
        let _read = io::Read::read_to_string(&mut sent(running, method, path, body)?, &mut answer)?;
        Ok(answer)
    }

    /// The command of the tests that opens a scene, and its arguments that forget the one shown.
    const OPEN: (&str, &str) = ("session.scene.open", r#"{"discard":true}"#);

    /// The ways of HTTP to [`OPEN`], each its route and its body: the route the manual of UTCP gives
    /// each command, and MCP.
    fn ways_to_open() -> [(String, String); 2] {
        let args: serde_json::Value = serde_json::from_str(OPEN.1).unwrap_or_default();
        let mcp = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": OPEN.0, "arguments": args}});
        [
            (format!("{COMMANDS_ROUTE}{}", OPEN.0), OPEN.1.to_owned()),
            (MCP_ROUTE.to_owned(), mcp.to_string()),
        ]
    }

    /// A server of HTTP of the scopes `given`, attached to a host in `folder` that holds work not
    /// saved, which shows its requests to a person when `shown`.
    fn attached_to_unsaved(
        folder: &Path,
        shown: bool,
        given: &Arc<Mutex<t3dd_command::Grants>>,
    ) -> Result<(crate::remote::tests::Served, HttpRunning), Box<dyn std::error::Error>> {
        use t3dd_command::test_support::unsaved_work::scenes;
        let served = crate::remote::tests::Served::open(folder, &[&scenes::SET])?;
        served.registry.say_unsaved_work(Some(1));
        if shown {
            served.registry.show_confirmations(Box::new(|| {}));
        }
        let identity = t3dd_link::ClientIdentity {
            scopes: Some(*given.locked()),
            ..t3dd_link::ClientIdentity::default()
        };
        let remote = crate::remote::RemoteHost::attach(
            served.announcement.clone(),
            identity,
            t3dd_base::test_support::TEST_WAIT_LIMIT,
        )?;
        let live = Arc::clone(given);
        let live = Arc::new(move || *live.locked());
        let gate = test_gate_granted(&[&t3dd_command::CORE_SET], None, live, Some(remote))?;
        let running = start(gate, 0, &folder.join(t3dd_user_folders::ENGINE_USER_FOLDER))?;
        Ok((served, running))
    }

    /// A client that leaves while its call waits for a person takes its request away, by the route of
    /// a command and by MCP: she is not left to accept what nobody waits for. The server reached the
    /// editor before its window. Faults posed: the call not given up as its client leaves → the
    /// request stays, and the work is lost once accepted; the window not looked for again → the same,
    /// the call answered at once.
    #[test]
    fn a_client_gone_takes_its_request_from_the_person() -> t3dd_base::test_support::Outcome {
        use crate::remote::tests::token_shown;
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, TestFolder, until_within};
        let folder = TestFolder::new("cli-http-gone");
        let given = Arc::new(Mutex::new(HttpSettings::default().grants()));
        let (served, running) = attached_to_unsaved(folder.path(), false, &given)?;
        served.registry.show_confirmations(Box::new(|| {}));
        let mut person = served.person()?;
        let mut shown = |wanted: bool| {
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                token_shown(&mut person).is_some() == wanted
            })
        };
        for (path, body) in &ways_to_open() {
            let waiting = sent(&running, "POST", path, body)?;
            assert!(shown(true), "{path}: no request came");
            drop(waiting);
            assert!(shown(false), "{path}: her request stays");
        }
        drop(running);
        served.stop();
        Ok(())
    }

    /// By HTTP — the route the manual of UTCP gives each command — and by MCP over HTTP, a call that
    /// forgets work not saved in the host never loses it without a person: nobody in front, it is
    /// refused and says what asks; shown to a person who refuses, its caller reads her refusal; a
    /// class that `http.*` withholds is refused, whatever the link grants. Faults posed: the loss not
    /// judged by the gate → each call taken; the scopes of HTTP not said to the host → the last one asked by
    /// those of the link; a change of `http.*` not told → the same; the connection of a request let
    /// go of while nobody is in front → its token dead.
    #[test]
    fn no_way_of_http_loses_work_without_a_person() -> t3dd_base::test_support::Outcome {
        use t3dd_base::test_support::TestFolder;
        use t3dd_command::{Effect, Grants};
        let given = Arc::new(Mutex::new(HttpSettings::default().grants()));
        let ways = ways_to_open();
        let needs = t3dd_command::codes::NEEDS_CONFIRMATION.as_str();
        let folder = TestFolder::new("cli-http-nobody");
        let (served, running) = attached_to_unsaved(folder.path(), false, &given)?;
        let mut unasked = Vec::new();
        for (path, body) in &ways {
            if !answered(&running, "POST", path, body)?.contains(needs) {
                unasked.push(path);
            }
        }
        assert!(unasked.is_empty(), "nobody asked: {unasked:?}");
        // The request still waits for the token its answers gave: one, the same call by each way.
        let waiting = |person: &mut t3dd_link::LinkClient| {
            let call = t3dd_link::ClientCall::new(t3dd_command::CONFIRMATION_LIST, "{}");
            let list = person.call(&call).map(|list| list.bytes().to_vec());
            let list = serde_json::from_slice::<serde_json::Value>(&list.unwrap_or_default());
            list.ok()
                .and_then(|list| list["result"]["confirmations"].as_array().map(Vec::len))
        };
        assert_eq!(waiting(&mut served.person()?), Some(1));
        drop(running);
        served.stop();
        // Shown to a person, who refuses.
        let folder = TestFolder::new("cli-http-person");
        let (served, running) = attached_to_unsaved(folder.path(), true, &given)?;
        let mut person = served.person()?;
        for (path, body) in &ways {
            let answer = std::thread::scope(|scope| {
                let asking = scope.spawn(|| answered(&running, "POST", path, body));
                let reject = t3dd_command::CONFIRMATION_REJECT;
                let refused = crate::remote::tests::answered_by_person(&mut person, reject);
                assert!(refused, "{path}: no request came");
                asking.join().unwrap_or_else(|_| Ok("a panic".to_owned()))
            })?;
            let cancelled = t3dd_command::codes::CANCELLED.as_str();
            assert!(answer.contains(cancelled), "{path}: {answer}");
        }
        // `http.*` no longer gives what destroys: refused at the next call.
        let changes = [Effect::Control, Effect::Edit, Effect::Persist];
        *given.locked() = changes
            .into_iter()
            .fold(Grants::NONE.grant(Effect::Observe), Grants::grant);
        for (path, body) in &ways {
            let answer = answered(&running, "POST", path, body)?;
            let denied = t3dd_command::codes::PERMISSION_DENIED.as_str();
            assert!(answer.contains(denied), "{path}: {answer}");
        }
        drop(running);
        served.stop();
        Ok(())
    }

    /// An ordinary command under confirmation asks the person in front of the editor, by the route the
    /// manual of UTCP gives it and by MCP over HTTP, as by MCP: the call waits for her answer. Her
    /// accord for the session holds for the client that asked, on each way, never for another client
    /// of the same server, nor for one that does not say who it is (request 302). Faults posed: the
    /// secret of the client not carried to the editor → no accord for a session; that of the last
    /// client kept for the next one → the second client asks nobody.
    #[test]
    fn a_command_asked_over_http_asks_the_person_as_mcp_does() -> t3dd_base::test_support::Outcome {
        use crate::remote::tests::token_shown;
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, TestFolder, until_within};
        use t3dd_command::{Effect, Grants, JOB_CANCEL};
        let folder = TestFolder::new("cli-http-asks");
        let given = Grants::NONE
            .grant(Effect::Observe)
            .under_confirmation(Effect::Control);
        let given = Arc::new(Mutex::new(given));
        let (served, running) = attached_to_unsaved(folder.path(), true, &given)?;
        let mut person = served.person()?;
        // The work of nobody: once taken, the command says that it knows no such job.
        let args = serde_json::json!({"id": "1"});
        let route = format!("{COMMANDS_ROUTE}{JOB_CANCEL}");
        let by_mcp = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": JOB_CANCEL, "arguments": args}});
        let ways = [
            (route.as_str(), args.to_string()),
            (MCP_ROUTE, by_mcp.to_string()),
        ];
        let taken = t3dd_command::codes::NOT_FOUND.as_str();
        // The answer of the call, and whether the person was asked: she takes it, for the session
        // when she can and `session` says so.
        let mut ask = |way: &(&str, String), secret: Option<&str>, session: bool| {
            std::thread::scope(|scope| {
                let asking = scope.spawn(|| {
                    let mut answer = String::new();
                    let mut stream = sent_by(&running, ("POST", way.0, &way.1), secret)?;
                    io::Read::read_to_string(&mut stream, &mut answer).map(|_| answer)
                });
                let mut asked = false;
                let _ended = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                    if let Some(token) = token_shown(&mut person).filter(|_| !asked) {
                        let args = serde_json::json!({"token": token, "session": session});
                        let name = t3dd_command::CONFIRMATION_APPROVE;
                        let args = args.to_string();
                        let told = person.call(&t3dd_link::ClientCall::new(name, &args));
                        asked = told.is_ok_and(|told| {
                            String::from_utf8_lossy(told.bytes()).contains(r#""error":null"#)
                        });
                    }
                    asking.is_finished()
                });
                let answer = asking.join().unwrap_or_else(|_| Ok("a panic".to_owned()));
                answer.map(|answer| (answer.contains(taken), asked))
            })
        };
        // The manual tells each client that reads it apart, in its templates of HTTP alone.
        let secret_read = || {
            let manual = r#"{"tools":[{"tool_call_template":{"commands":[]}},
                {"tool_call_template":{"url":"http://127.0.0.1/","headers":{"a":"b"}}}]}"#;
            let read = serde_json::from_str::<serde_json::Value>(&manual_of_a_client(manual));
            let read = read.unwrap_or_default();
            let templates = [0, 1].map(|at| &read["tools"][at]["tool_call_template"]);
            assert!(templates[0].get("headers").is_none(), "{read}");
            assert_eq!(templates[1]["headers"]["a"], "b");
            let secret = templates[1]["headers"][SESSION_HEADER].as_str();
            secret.unwrap_or_default().to_owned()
        };
        let (first, second) = (secret_read(), secret_read());
        assert!(SessionToken::from_text(&first).is_some() && first != second);
        for way in &ways {
            assert_eq!(ask(way, None, false)?, (true, true), "{}: not asked", way.0);
        }
        assert_eq!(ask(&ways[0], Some(&first), true)?, (true, true));
        for way in &ways {
            let said = ask(way, Some(&first), false)?;
            assert_eq!(said, (true, false), "{}: asked again", way.0);
            let said = ask(way, Some(&second), false)?;
            assert_eq!(said, (true, true), "{}: the accord of another", way.0);
            let said = ask(way, None, false)?;
            assert_eq!(said, (true, true), "{}: the accord of another", way.0);
        }
        // A secret that could be guessed is no session.
        let mut refused = String::new();
        let asks = ("POST", ways[0].0, ways[0].1.as_str());
        let mut stream = sent_by(&running, asks, Some("me"))?;
        io::Read::read_to_string(&mut stream, &mut refused)?;
        assert!(refused.contains(HTTP_BAD_REQUEST.as_str()), "{refused}");
        drop(running);
        served.stop();
        Ok(())
    }

    /// Commands of the tests of the stop, each holding its caller until its test lets it go.
    #[t3dd_command::command_set]
    mod held_commands {
        use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};

        /// Hold the caller until the test of an answer lets it go.
        #[command(name = "session.held.get", effect = observe, phase = immediate, scope = global,
                  example(args = "{}"))]
        fn held_get(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
            super::hold_at(0, 1);
            let _let_go = super::hold_reached(0, 2);
            Ok(NoResult::default())
        }

        /// Hold the caller until the test of the bound lets it go.
        #[command(name = "session.stuck.get", effect = observe, phase = immediate, scope = global,
                  example(args = "{}"))]
        fn stuck_get(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
            super::hold_at(1, 1);
            let _let_go = super::hold_reached(1, 2);
            Ok(NoResult::default())
        }

        /// Hold the caller until the test of a client that left lets it go, then say it ended.
        #[command(name = "session.left.get", effect = observe, phase = immediate, scope = global,
                  example(args = "{}"))]
        fn left_get(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
            super::hold_at(2, 1);
            let _let_go = super::hold_reached(2, 2);
            super::hold_at(2, 3);
            Ok(NoResult::default())
        }

        /// Hold the caller until the test of the stop of the tool lets it go.
        #[command(name = "session.slow.get", effect = observe, phase = immediate, scope = global,
                  example(args = "{}"))]
        fn slow_get(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
            super::hold_at(3, 1);
            let _let_go = super::hold_reached(3, 2);
            Ok(NoResult::default())
        }
    }

    /// Fixed (test): the longest stop the setting allows, in milliseconds, far above a wait of a
    /// test: a stop that waits for it fails its test.
    const LONGEST_STOP_MS: u32 = t3dd_command::settings::bounds::STOP_WAIT_MAX_MS_MOST;

    /// A server over `held_commands` whose stop waits `stop_wait_ms` at most, and its token; the
    /// silence of a client never ends its connection within a test.
    fn held_server(
        folder: &t3dd_base::test_support::TestFolder,
        stop_wait_ms: u32,
    ) -> Result<(HttpRunning, String), Box<dyn std::error::Error>> {
        let sets = &[&t3dd_command::CORE_SET, &held_commands::SET];
        let gate = test_gate_within(sets, Some(stop_wait_ms))?;
        *gate.settings.locked() = HttpSettings::idle_the_longest();
        let dir = folder.path().join(t3dd_user_folders::ENGINE_USER_FOLDER);
        let running = start(gate, 0, &dir)?;
        let token = std::fs::read_to_string(&running.token_file)?;
        Ok((running, token))
    }

    /// A client of `running` that wrote `said`, its reads bounded.
    fn client(running: &HttpRunning, said: &str) -> io::Result<std::net::TcpStream> {
        let mut stream = std::net::TcpStream::connect(running.address())?;
        stream.set_read_timeout(Some(t3dd_base::test_support::TEST_WAIT_LIMIT))?;
        io::Write::write_all(&mut stream, said.as_bytes())?;
        Ok(stream)
    }

    /// The request of the command `name` on `running`, its body `{}` announced `length` long.
    fn asked(running: &HttpRunning, token: &str, name: &str, length: usize) -> String {
        asked_at(running.address(), token, name, length)
    }

    /// `asked`, of the server at `address`.
    fn asked_at(address: SocketAddr, token: &str, name: &str, length: usize) -> String {
        format!(
            "POST {COMMANDS_ROUTE}{name} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n{{}}"
        )
    }

    /// Whether the thread of the server that shares `shared` let everything go, awaited the bound
    /// of a wait of the tests at most.
    fn ended(shared: &std::sync::Weak<Shared>) -> bool {
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            shared.strong_count() == 0
        })
    }

    /// A call the server accepted before its stop is answered whole after it (`http.disable`
    /// called through the server itself, `engine.stop`): the stop comes while the call runs, the
    /// call ends after. Fault posed: the thread of the server ends without `drain` → the client
    /// reads an empty answer.
    #[test]
    fn a_call_accepted_is_answered_though_its_server_stops() -> t3dd_base::test_support::Outcome {
        let folder = t3dd_base::test_support::TestFolder::new("cli-http-accepted");
        let (running, token) = held_server(&folder, LONGEST_STOP_MS)?;
        let mut waiting = client(&running, &asked(&running, &token, "session.held.get", 2))?;
        assert!(hold_reached(0, 1), "the call never came");
        let (address, shared) = (running.address(), Arc::downgrade(&running.shared));
        drop(running);
        // The server accepts no more: its stop is under way before the call ends.
        let refused = t3dd_base::test_support::until_within(
            t3dd_base::test_support::TEST_WAIT_LIMIT,
            t3dd_base::test_support::TEST_PAUSE,
            &mut || std::net::TcpStream::connect(address).is_err(),
        );
        hold_at(0, 2);
        assert!(refused, "the server still accepts");
        let mut answer = String::new();
        let _read = io::Read::read_to_string(&mut waiting, &mut answer);
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer:?}");
        assert!(answer.contains(r#""status":"done""#), "{answer:?}");
        assert!(ended(&shared), "the server never ended");
        Ok(())
    }

    /// Clients whose request never came whole — nothing said, half of the headers, half of the
    /// body — hold the stop of the server at no time, whatever `command.stop_wait_max_ms`. Fault
    /// posed: every connection awaited → the server does not end.
    #[test]
    fn a_mute_client_never_holds_the_stop() -> t3dd_base::test_support::Outcome {
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
        let folder = t3dd_base::test_support::TestFolder::new("cli-http-mute");
        let (running, token) = held_server(&folder, LONGEST_STOP_MS)?;
        let half = asked(&running, &token, "session.held.get", 3);
        let clients = [
            client(&running, "")?,
            client(&running, "POST /v1/commands/")?,
            client(&running, &half)?,
        ];
        let accepted = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            running.connections() == 3
        });
        assert!(accepted, "{} connections", running.connections());
        let shared = Arc::downgrade(&running.shared);
        drop(running);
        assert!(ended(&shared), "a mute client holds the server");
        drop(clients);
        Ok(())
    }

    /// A call that does not end holds the stop of the server `command.stop_wait_max_ms` and no
    /// more: at 0, its connection is cut while the call still runs. Fault posed: the limit never
    /// looked at → the client waits for its answer to the end of its own bound.
    #[test]
    fn a_call_that_does_not_end_holds_the_stop_to_its_bound() -> t3dd_base::test_support::Outcome {
        let folder = t3dd_base::test_support::TestFolder::new("cli-http-bound");
        let (running, token) = held_server(&folder, 0)?;
        let mut waiting = client(&running, &asked(&running, &token, "session.stuck.get", 2))?;
        assert!(hold_reached(1, 1), "the call never came");
        drop(running);
        let mut answer = String::new();
        let read = io::Read::read_to_string(&mut waiting, &mut answer);
        hold_at(1, 2);
        let waited = read.as_ref().err().is_some_and(|error| {
            matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            )
        });
        assert!(!waited, "the connection was never cut: {read:?}");
        assert_eq!(answer, "", "the call had not ended");
        Ok(())
    }

    /// What plays the server of a test, on the thread that drives it.
    fn test_runtime() -> io::Result<tokio::runtime::Runtime> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
    }

    /// A server over `gate` with a client that still reads its answer, no call left.
    fn served_to_a_reader(gate: Arc<HttpGate>) -> io::Result<Served> {
        let served = Served {
            gate,
            token: Arc::new(
                SessionToken::draw().map_err(|_| io::Error::other("no random of the system"))?,
            ),
            shared: Arc::new(Shared::default()),
            port: 0,
        };
        served.shared.connections.store(1, Ordering::Release);
        Ok(served)
    }

    /// While a client still reads its answer, no call left, the gate of a server that stops is
    /// closed, its places given back, and the stop goes on waiting for the client. Fault posed: the
    /// gate closed once the client ended → a call still passes meanwhile.
    #[test]
    fn the_gate_closes_while_a_slow_client_reads() -> t3dd_base::test_support::Outcome {
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
        let gate = test_gate_within(&[&t3dd_command::CORE_SET], Some(LONGEST_STOP_MS))?;
        let served = served_to_a_reader(Arc::clone(&gate))?;
        let shared = Arc::clone(&served.shared);
        let runtime = test_runtime()?;
        let draining = std::thread::spawn(move || runtime.block_on(drain(&served)));
        let closed = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            let answer = gate
                .host
                .call(&HostCall::new(t3dd_command::COMMAND_LIST, "{}"));
            String::from_utf8_lossy(&answer).contains("link.interrupted")
        });
        let waits = !draining.is_finished();
        // The client ends.
        shared.connections.store(0, Ordering::Release);
        shared.woken.notify_one();
        assert!(draining.join().is_ok(), "the stop ends");
        assert!(closed, "the gate stays open while the client reads");
        assert!(waits, "the client is not awaited");
        Ok(())
    }

    /// The stop of the tool while a call runs: the announcement, the token and the port are gone
    /// and the stop is over before the call ends, which is answered whole. Faults posed: the gate
    /// closed first, waiting for the call → the announcement is still there; the gate closed last,
    /// waiting for the call → the stop is not over.
    #[test]
    fn the_stop_of_the_tool_never_waits_for_a_call() -> t3dd_base::test_support::Outcome {
        use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
        let folder = t3dd_base::test_support::TestFolder::new("cli-http-tool-stop");
        let (running, token) = held_server(&folder, LONGEST_STOP_MS)?;
        running.announce()?;
        let files = [running.announcement.clone(), running.token_file.clone()];
        assert!(files.iter().all(|file| file.exists()), "announced");
        let address = running.address();
        let mut waiting = client(&running, &asked(&running, &token, "session.slow.get", 2))?;
        assert!(hold_reached(3, 1), "the call never came");
        let (told, over) = std::sync::mpsc::channel();
        let stopping = std::thread::spawn(move || {
            running.stop_with_the_tool();
            let _told = told.send(());
        });
        let gone = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            files.iter().all(|file| !file.exists())
                && std::net::TcpStream::connect(address).is_err()
        });
        let over = over.recv_timeout(TEST_WAIT_LIMIT);
        hold_at(3, 2);
        let mut answer = String::new();
        let _read = io::Read::read_to_string(&mut waiting, &mut answer);
        assert!(stopping.join().is_ok(), "the stop ends");
        assert!(gone, "a file or the port waits for the call");
        assert!(over.is_ok(), "the stop waits for the call");
        assert!(answer.contains(r#""status":"done""#), "{answer:?}");
        Ok(())
    }

    /// The time a stop waits is the declared setting `command.stop_wait_max_ms`: its default when
    /// nobody writes it, else the value written. Fault posed: a fixed time → the value written is
    /// not taken.
    #[test]
    fn the_wait_of_the_stop_is_its_declared_setting() -> t3dd_base::test_support::Outcome {
        /// Fixed (test): a value that is not the default.
        const WRITTEN_MS: u32 = t3dd_command::settings::defaults::STOP_WAIT_MAX_MS + 1;
        let sets = &[&t3dd_command::CORE_SET];
        let of_nobody = test_gate(sets)?.local.stop_wait_max();
        let written = test_gate_within(sets, Some(WRITTEN_MS))?
            .local
            .stop_wait_max();
        let default_ms = u64::from(t3dd_command::settings::defaults::STOP_WAIT_MAX_MS);
        assert!(default_ms > 0, "the stop waits by default");
        assert_eq!(of_nobody, Duration::from_millis(default_ms));
        assert_eq!(written, Duration::from_millis(u64::from(WRITTEN_MS)));
        Ok(())
    }

    /// The request of `command.list` on `served`, its body `{}` announced `length` long.
    fn listed_at(served: &Served, length: usize) -> String {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, served.port));
        let token = served.token.to_text();
        asked_at(address, &token, t3dd_command::COMMAND_LIST, length)
    }

    /// A client of `served`, on a connection that holds `held` bytes, that wrote `said` and read the
    /// first byte of its answer; the server told its stop then, the rest of the answer not written.
    async fn stopped_as_it_answers(
        served: &Served,
        held: usize,
        said: &str,
    ) -> io::Result<tokio::io::DuplexStream> {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let (mut client, stream) = tokio::io::duplex(held);
        let counted = Counted(Arc::clone(&served.shared));
        let connection = served.clone();
        tokio::spawn(async move {
            let _counted = counted;
            serve_connection(stream, connection).await;
        });
        client.write_all(said.as_bytes()).await?;
        let mut first = [0_u8; 1];
        client.read_exact(&mut first).await?;
        served.shared.stopped.store(true, Ordering::Release);
        served.shared.stopping.notify_waiters();
        Ok(client)
    }

    /// A client that sent a second request, its body cut short, before it read its first answer
    /// reads that answer whole though the server stops: the second is not begun while the first
    /// answer is not written. Fault posed: `serve_connection` cuts a connection whose answer is
    /// not written yet → the answer is cut.
    #[test]
    fn a_second_request_cut_short_never_cuts_the_first_answer() -> t3dd_base::test_support::Outcome
    {
        use tokio::io::AsyncReadExt as _;
        /// Fixed (test): what the connection holds, both requests but not the answer, in bytes.
        const HELD_BYTES: usize = 1024;
        let gate = test_gate_within(&[&t3dd_command::CORE_SET], Some(LONGEST_STOP_MS))?;
        *gate.settings.locked() = HttpSettings::idle_the_longest();
        let served = served_to_a_reader(gate)?;
        let said = listed_at(&served, 2) + &listed_at(&served, 3);
        let runtime = test_runtime()?;
        let answer = runtime.block_on(async {
            let mut client = stopped_as_it_answers(&served, HELD_BYTES, &said).await?;
            let reading = tokio::spawn(async move {
                let mut answer = String::new();
                client.read_to_string(&mut answer).await.map(|_| answer)
            });
            tokio::time::timeout(t3dd_base::test_support::TEST_WAIT_LIMIT, drain(&served)).await?;
            reading.await?
        })?;
        assert!(answer.len() > HELD_BYTES, "the connection held the answer");
        let (_head, body) = answer.split_once("\r\n\r\n").ok_or("a head")?;
        let listed: serde_json::Value = serde_json::from_str(body)?;
        assert_eq!(listed["status"], "done", "{listed}");
        Ok(())
    }

    /// A client that never reads its answer, made and larger than what the connection holds, keeps
    /// the stop for `command.stop_wait_max_ms`, then is cut: the server ends in every case. Faults
    /// posed: the limit never looked at → the stop does not end; a connection whose answer is made
    /// cut at once → the stop does not wait.
    #[test]
    fn a_client_that_never_reads_never_holds_the_end() -> t3dd_base::test_support::Outcome {
        /// Fixed (test): what the connection holds, far less than an answer, in bytes.
        const HELD_BYTES: usize = 64;
        /// Fixed (test): the wait of the stop, in milliseconds.
        const WAIT_MS: u32 = 50;
        let gate = test_gate_within(&[&t3dd_command::CORE_SET], Some(WAIT_MS))?;
        *gate.settings.locked() = HttpSettings::idle_the_longest();
        let served = served_to_a_reader(gate)?;
        let shared = Arc::clone(&served.shared);
        let said = listed_at(&served, 2);
        let runtime = test_runtime()?;
        let (waited, left) = runtime.block_on(async {
            // The client reads no more than the first byte.
            let client = stopped_as_it_answers(&served, HELD_BYTES, &said).await?;
            let began = Instant::now();
            let ended =
                tokio::time::timeout(t3dd_base::test_support::TEST_WAIT_LIMIT, drain(&served))
                    .await;
            let left = shared.connections.load(Ordering::Acquire);
            drop(client);
            io::Result::Ok((ended.is_ok().then(|| began.elapsed()), left))
        })?;
        let waited = waited.ok_or("the client holds the end of the server")?;
        assert!(
            waited >= Duration::from_millis(u64::from(WAIT_MS)),
            "the client was not awaited: {waited:?}"
        );
        assert_eq!(left, 1, "the client still had its answer to read");
        Ok(())
    }

    /// The connections a server cuts at its limit are counted for the process when the tool stops
    /// with it, and said in the journal otherwise. Fault posed: `drain` ends without a word → none
    /// is counted, nothing is said.
    #[test]
    fn the_connections_cut_are_said() -> t3dd_base::test_support::Outcome {
        use t3dd_journal::test_support::{messages_after, settle};
        let runtime = test_runtime()?;
        settle();
        let before = messages_after(0, None).1.last;
        let gate = test_gate_within(&[&t3dd_command::CORE_SET], Some(0))?;
        runtime.block_on(drain(&served_to_a_reader(gate)?));
        settle();
        let told = messages_after(before, Some(crate::CHANNEL)).0;
        assert!(
            told.iter().any(|told| told.contains("cut 1 connections")),
            "{told:?}"
        );
        let cut = servers_ended(Duration::ZERO);
        let gate = test_gate_within(&[&t3dd_command::CORE_SET], Some(0))?;
        let served = served_to_a_reader(gate)?;
        served.shared.with_the_tool.store(true, Ordering::Release);
        runtime.block_on(drain(&served));
        assert!(servers_ended(Duration::ZERO) > cut, "no connection counted");
        Ok(())
    }

    /// What a gate holds, slow to go: says when it is gone.
    struct SlowToGo(Arc<AtomicBool>);

    impl Drop for SlowToGo {
        fn drop(&mut self) {
            /// Fixed (test): far longer than a wake of the thread that waits for the servers.
            const GOING: Duration = Duration::from_millis(100);
            std::thread::sleep(GOING);
            self.0.store(true, Ordering::Release);
        }
    }

    /// The process waits until the thread of the server let its gate go, whose hold of the registry
    /// may be the last: the registry ends, its folder of checkpoints with it. Fault posed: the
    /// thread told ended before it lets the gate go → the process ends first.
    #[test]
    fn the_end_waits_for_the_server_to_let_its_registry_go() -> t3dd_base::test_support::Outcome {
        use t3dd_base::test_support::{TEST_WAIT_LIMIT, TestFolder};
        use t3dd_command::{Effect, Grants};
        let folder = TestFolder::new("cli-http-registry");
        let gone = Arc::new(AtomicBool::new(false));
        let held = SlowToGo(Arc::clone(&gone));
        let grants = Arc::new(move || {
            let _with_the_gate = &held;
            Grants::NONE.grant(Effect::Observe)
        });
        let gate = test_gate_granted(&[&t3dd_command::CORE_SET], None, grants, None)?;
        let dir = folder.path().join(t3dd_user_folders::ENGINE_USER_FOLDER);
        start(gate, 0, &dir)?.stop_with_the_tool();
        let _cut = servers_ended(TEST_WAIT_LIMIT);
        assert!(gone.load(Ordering::Acquire), "the gate outlives the wait");
        Ok(())
    }

    /// A call whose client left still holds its source, and is counted no more: the stop closes
    /// its gate without waiting for it. Fault posed: a closing that waits for the call → the stop
    /// ends once the call did, whatever its bound.
    #[test]
    fn a_call_whose_client_left_never_holds_the_stop() -> t3dd_base::test_support::Outcome {
        let sets = &[&t3dd_command::CORE_SET, &held_commands::SET];
        let gate = test_gate_within(sets, Some(0))?;
        let host = Arc::clone(&gate.host);
        let calling =
            std::thread::spawn(move || host.call(&HostCall::new("session.left.get", "{}")));
        assert!(hold_reached(2, 1), "the call never came");
        let served = served_to_a_reader(gate)?;
        let runtime = test_runtime()?;
        runtime.block_on(drain(&served));
        let held = *HOLDS[2].0.locked() == 1;
        hold_at(2, 2);
        runtime.shutdown_background();
        assert!(calling.join().is_ok(), "the call ends");
        assert!(held, "the stop waited for the call");
        Ok(())
    }
}
