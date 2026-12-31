//! The server on `rmcp` (pinned exactly, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2, T-PIL-4,
//! §3.12.2): a thin adapter, `rmcp`'s handler over our server, and none of its
//! types out of this file. The pages of `tools/list` are served as they were serialized: the
//! adapter reads each message first (at most `mcp.max_message_bytes`), answers `tools/list`
//! from the pages itself, and hands every other message to `rmcp`, whose answers it writes
//! back on the same output. Every call of the host is served out of `rmcp`'s thread, at most
//! `mcp.concurrent_calls` at once. The resources and their subscriptions are served alike by
//! the code of the plan B, the adapter handing it their requests (`RESOURCE_METHODS`): the
//! same messages on both servers, the acknowledgment of a stream its first message, and the
//! read that watches the events on a task of its own.

use std::borrow::Cow;
use std::future::{Future, poll_fn};
use std::io;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::task::Poll;

use t3dd_base::sync::MutexThroughPoison;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, CancelledNotificationParam,
    ClientJsonRpcMessage, ClientRequest, ContentBlock, DiscoverResult, ErrorCode, GetMeta,
    Implementation, InitializeResult, InputRequiredResult, JsonRpcMessage, ListToolsResult,
    PaginatedRequestParams, ProgressNotificationParam, ProgressToken, ProtocolVersion, RequestId,
    ServerCapabilities, ServerConfig,
};
use rmcp::service::{NotificationContext, RequestContext};
use rmcp::transport::async_rw::AsyncRwTransport;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{Notify, mpsc};
use tokio::task::{AbortHandle, JoinHandle, JoinSet};

use crate::host::McpHost;
use crate::places::{Place, Places};
use crate::plan_b::{
    Line, Read, Work, changed_lines, ended, of_resources, read_outcome, refusal, resources,
    take_line, too_long, tools_list,
};
use crate::result::ToolAnswer;
use crate::server::{
    Changed, Completion, INSTRUCTIONS, INTERNAL_ERROR, McpServer, Outcome, PROTOCOL_VERSIONS,
    PreparedCall, RpcError, SERVER_NAME, answer_error, call_failed, cancel_job, capabilities,
    fetch, give_back, request_revision, served, watch, zero_waits,
};
use crate::settings::McpSettings;
use crate::subscriptions::{Give, WatchPace};

/// The identifier of the `ping` the adapter sends `rmcp` once the input ended: answered after
/// every message before it was taken by `rmcp`. Its answer goes to no client. A client that
/// used it already makes it take a number after it (`t3dd.end_of_input.1`…).
const END_OF_INPUT: &str = "t3dd.end_of_input";

/// Fixed (standard): the revisions of MCP `rmcp` is told this server implements, `2026-07-28`
/// and `2025-11-25`, those of [`PROTOCOL_VERSIONS`](crate::PROTOCOL_VERSIONS), as `rmcp` names
/// them.
const VERSIONS: [ProtocolVersion; PROTOCOL_VERSIONS.len()] =
    [ProtocolVersion::V_2026_07_28, ProtocolVersion::V_2025_11_25];

/// The handler `rmcp` calls: our server, shared with the router of `tools/list`, with the turn of
/// the reading of its catalogue; the places of the calls served at once
/// (`mcp.concurrent_calls`); the writer of the output, for what it tells before an answer of
/// `rmcp`; the watcher of the events, woken when a list it tells changed; and the capabilities
/// of the server, made once.
#[derive(Clone)]
struct Adapter {
    server: Arc<Mutex<McpServer>>,
    reading: Arc<Reading>,
    places: Arc<Places>,
    serving: Arc<Serving>,
    lines: mpsc::Sender<Line>,
    kick: Arc<Kick>,
    capabilities: Arc<ServerCapabilities>,
}

/// What wakes the task that watches the events (a subscription answered, a resource read, a
/// list changed, the end), and when its read may start (`pace`).
#[derive(Default)]
struct Kick {
    woken: Notify,
    pace: WatchPace,
}

impl Kick {
    /// Wakes the watcher after `server` changed, when there is something for it: the topics
    /// watched changed (a read waiting for its period goes now), or a change of a list waits
    /// to be told. Nothing otherwise: a message that changes nothing wakes nothing.
    fn wake(&self, server: &mut McpServer) {
        let woken = server.take_woken();
        if woken {
            self.pace.wake();
        }
        if woken || server.has_notices() {
            self.woken.notify_one();
        }
    }

    /// The server stops: the watcher is woken, and a read waiting for its period goes without
    /// calling the host.
    fn stop(&self) {
        self.pace.stop();
        self.woken.notify_one();
    }
}

/// The turn of the reading of the catalogue of a server (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): one at a
/// time, whatever number of requests found the catalogue stale together.
type Reading = tokio::sync::Mutex<()>;

/// What `rmcp` handed to the adapter and is still served: the calls of tools, from their
/// handing to the end of their service (the cancellation of their job included), and the
/// cancellations being dealt with (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2). The end of the input waits for them.
#[derive(Default)]
struct Serving {
    count: AtomicUsize,
    idle: Notify,
}

/// One call or one cancellation being served; ends when dropped, however it ends.
struct InService(Arc<Serving>);

impl Serving {
    /// One more served, until the returned guard is dropped.
    fn enter(self: &Arc<Self>) -> InService {
        self.count.fetch_add(1, Ordering::AcqRel);
        InService(Arc::clone(self))
    }

    /// Waits until nothing is served.
    async fn idle(&self) {
        loop {
            let mut idle = pin!(self.idle.notified());
            idle.as_mut().enable();
            if self.count.load(Ordering::Acquire) == 0 {
                return;
            }
            idle.await;
        }
    }
}

impl Drop for InService {
    fn drop(&mut self) {
        if self.0.count.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.idle.notify_one();
        }
    }
}

/// The error of a call whose thread failed.
fn lost() -> ErrorData {
    error_of(call_failed())
}

/// Reads the catalogue again when the host froze a new one, off the threads of `rmcp`, since
/// reading a catalogue may take a while: for a request whose caller found the catalogue stale
/// in its own look under the lock. The lock of the server is held only to look and to store
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2, F9): the catalogue is read and built out of it. One reading at a time, in its
/// turn (`reading`): once a request has the turn, at once or after waiting for a reading going
/// on, it looks under the lock here, on the thread of the server; it finds the catalogue fresh
/// when a reading put it in place meanwhile, and goes on with no thread of blocking and no
/// reading; otherwise its thread of blocking only reads the catalogue and puts it in place. The
/// pages it serves are those of the catalogue of now, as for the request that read it. What
/// changed is kept by the server until a request tells it ([`McpServer::take_unlearned`]); the
/// streams that asked it are told by the watcher, woken (`kick`) by the reading itself: a request
/// gone while its catalogue is read silences nobody else.
async fn refreshed(
    server: &Arc<Mutex<McpServer>>,
    reading: &Arc<Reading>,
    kick: &Arc<Kick>,
) -> Result<(), RpcError> {
    // The turn goes with the reading itself, whatever becomes of the request that waits for it.
    let turn = Arc::clone(reading).lock_owned().await;
    let (host, to_read, settings) = {
        let server = server.locked();
        let Some(to_read) = server.to_read() else {
            return Ok(());
        };
        (server.host(), to_read, server.settings().clone())
    };
    let (server, kick) = (Arc::clone(server), Arc::clone(kick));
    tokio::task::spawn_blocking(move || {
        let fetched = fetch(host.as_ref(), to_read, &settings);
        let installed = {
            let mut server = server.locked();
            let installed = server.install(fetched);
            kick.wake(&mut server);
            installed
        };
        drop(turn);
        installed
    })
    .await
    .unwrap_or_else(|_| Err(call_failed()))
}

/// The first of `first` and `second` to end: `Some` of what `first` gives, `None` when
/// `second` ends first.
async fn first_of<T>(
    first: impl Future<Output = T>,
    second: impl Future<Output = ()>,
) -> Option<T> {
    let mut first = pin!(first);
    let mut second = pin!(second);
    poll_fn(|context| {
        if let Poll::Ready(value) = first.as_mut().poll(context) {
            return Poll::Ready(Some(value));
        }
        second.as_mut().poll(context).map(|()| None)
    })
    .await
}

/// Cancels `job` out of `rmcp`'s thread and of the lock of the server.
async fn cancel_out_of_lock(host: Arc<dyn McpHost>, job: String) {
    let _cancelled =
        tokio::task::spawn_blocking(move || cancel_job(host.as_ref(), &job, None)).await;
}

/// The subscriptions of the engine the server let go and its host
/// ([`McpServer::due_gives`]), taken under its lock, to give back out of it.
type Due = Option<(Vec<Give>, Arc<dyn McpHost>)>;

/// Gives back `due` on the thread that calls it (never one of `rmcp`), out of the lock.
fn give_due(due: Due) {
    if let Some((gives, host)) = due {
        give_back(host.as_ref(), &gives);
    }
}

/// Gives back `due` on a thread of blocking, out of `rmcp`'s thread and of the lock, started at
/// once, before any wait of the caller: no task the end of the connection stops stands between
/// the subscriptions let go and their giving back. The handle to wait for it by; none when there
/// is nothing to give back.
fn give_now(due: Due) -> Option<JoinHandle<()>> {
    due.is_some()
        .then(|| tokio::task::spawn_blocking(move || give_due(due)))
}

/// Waits for the giving back `giving` ([`give_now`]), when there is one.
async fn given(giving: Option<JoinHandle<()>>) {
    if let Some(giving) = giving {
        let _given = giving.await;
    }
}

/// A `notifications/cancelled` of the request `id`, whoever took it (`rmcp`, or the adapter
/// before the session): the call or the stream of that request ends, and, past its end, the job
/// it launched is cancelled, out of the lock; a stream that ends lets go the subscriptions of the
/// engine no other names, given back out of the lock. Counted among what is served until its
/// end.
async fn cancel_request(server: &Mutex<McpServer>, serving: &Arc<Serving>, id: &Value) {
    let _serving = serving.enter();
    let (job, host, due) = {
        let mut server = server.locked();
        (server.cancel(id, None), server.host(), server.due_gives())
    };
    // Given back first, before the cancellation of a job is waited for.
    let giving = give_now(due);
    if let Some(job) = job {
        cancel_out_of_lock(host, job).await;
    }
    given(giving).await;
}

/// Serves `call`, a read of the host the adapter took from a request of the resources (a
/// resource read, the first read of a subscription), as the plan B serves it: in its place among
/// the calls served at once, out of `rmcp`'s thread and of the lock; its messages go to the
/// writer, and a subscription it opened is watched once its acknowledgment is written. Counted
/// among what is served (`_serving`) until its end.
async fn serve_ours(
    server: Arc<Mutex<McpServer>>,
    places: Arc<Places>,
    call: Box<PreparedCall>,
    lines: mpsc::Sender<Line>,
    kick: Arc<Kick>,
    _serving: InService,
) {
    // A read its client cancels while it waits for its place leaves the line.
    let place = places.take_unless(|| call.is_cancelled()).await;
    let host = server.locked().host();
    let ending = Arc::clone(&server);
    // Ended on the thread of blocking that called the host: what an opening took in the engine
    // is kept, or given back, even when the connection is gone and this task with it.
    let Ok((call, out)) = tokio::task::spawn_blocking(move || {
        let answered = served(host.as_ref(), &call, place);
        let mut out = Vec::new();
        // A read of events launches no job: nothing to cancel.
        let due = {
            let mut server = ending.locked();
            let _no_job = ended(&mut server, &call, answered, &mut out);
            server.due_gives()
        };
        give_due(due);
        (call, out)
    })
    .await
    else {
        return;
    };
    for line in out {
        if lines.send(line).await.is_err() {
            return;
        }
    }
    // A subscription opened, or a resource read, changes what is watched.
    let mut server = server.locked();
    if let Some(number) = call.opened() {
        server.answered(number);
    }
    kick.wake(&mut server);
}

/// The end of the service of a connection, whatever it is: once dropped, the task that watches
/// the events is told to stop, every call still in flight is cancelled (a call the host holds
/// gives its thread back), and every task the service started is stopped (`rmcp`, the relay,
/// the watcher, and those that serve a request of the resources), so that none outlives its
/// connection, nor holds the server once its connection is gone. The writer alone is never
/// stopped: once every task that hands it lines is gone, it writes the lines already in its
/// queue, each whole, and ends; after a failure of the output it has ended already, and its
/// queue went with it, since no one can read it. Nothing new enters its queue: the calls in
/// flight are cancelled, and are answered by no line. At the own end of the service, every call
/// and every task has ended already: this changes nothing.
struct ServiceEnd {
    server: Arc<Mutex<McpServer>>,
    stop: Arc<AtomicBool>,
    kick: Arc<Kick>,
    running: Option<AbortHandle>,
    relay: Option<AbortHandle>,
    watcher: Option<AbortHandle>,
    /// The tasks that serve a request of the resources, those that ended taken out as others
    /// start: never more than those in flight, and one.
    requests: JoinSet<()>,
}

impl ServiceEnd {
    /// Tells the task that watches the events to stop: its read in flight ends within a period.
    fn stop_watch(&self) {
        self.stop.store(true, Ordering::Release);
        self.kick.stop();
    }

    /// Serves a request of the resources by `task`, stopped with the connection.
    fn serve(&mut self, task: impl Future<Output = ()> + Send + 'static) {
        while self.requests.try_join_next().is_some() {}
        self.requests.spawn(task);
    }
}

impl Drop for ServiceEnd {
    fn drop(&mut self) {
        self.stop_watch();
        // A service ended on an error never reached its own end: what the server still holds in
        // the engine is given back now, on a thread of blocking (on this one out of a runtime);
        // what a call still out takes is given back by the thread that made it. At the own end
        // of the service, nothing is held any more.
        let due = {
            let mut server = self.server.locked();
            server.cancel_every_call();
            server.close_subscriptions(&mut Vec::new());
            server.due_gives()
        };
        if due.is_some() {
            match tokio::runtime::Handle::try_current() {
                Ok(runtime) => {
                    let _giving = runtime.spawn_blocking(move || give_due(due));
                }
                Err(_) => give_due(due),
            }
        }
        for task in [&self.running, &self.relay, &self.watcher]
            .into_iter()
            .flatten()
        {
            task.abort();
        }
        // `requests`, dropped, stops its tasks.
    }
}

/// Hands the messages `out` to the writer, `lines`; whether it still takes them.
async fn tell(lines: &mpsc::Sender<Line>, out: &mut Vec<Vec<u8>>) -> bool {
    for notice in out.drain(..) {
        if lines.send(Line::Bytes(notice)).await.is_err() {
            return false;
        }
    }
    true
}

/// The task that watches the events of the subscriptions, as the plan B watches them: one read
/// at a time, each in its time (`kick.pace`), out of `rmcp`'s thread and of the lock; the
/// notifications it makes, and the changes of a list to tell, go to the writer, those even while
/// a read is out. Asleep while nothing is to watch, until `kick`; it ends once `stop` holds.
async fn watch_events(
    server: Arc<Mutex<McpServer>>,
    reading: Arc<Reading>,
    kick: Arc<Kick>,
    lines: mpsc::Sender<Line>,
    stop: Arc<AtomicBool>,
) {
    let mut out = Vec::new();
    loop {
        let read = {
            let mut server = server.locked();
            server.take_notices(&mut out);
            if stop.load(Ordering::Acquire) {
                None
            } else {
                server.next_watch()
            }
        };
        if !tell(&lines, &mut out).await {
            return;
        }
        let Some(read) = read else {
            if stop.load(Ordering::Acquire) {
                return;
            }
            kick.woken.notified().await;
            continue;
        };
        let host = server.locked().host();
        let paced = Arc::clone(&kick);
        let settling = Arc::clone(&server);
        let mut watching = tokio::task::spawn_blocking(move || {
            let mut read = read;
            let answered = watch(host.as_ref(), &paced.pace, &mut read);
            // What it took in the engine is kept on this thread, even when the watcher is gone
            // with its connection; given back at once when nothing follows its topic any more.
            if read.took() {
                let due = {
                    let mut server = settling.locked();
                    server.settle(&mut read);
                    server.due_gives()
                };
                give_due(due);
            }
            (read, answered)
        });
        let mut watched = loop {
            if let Some(watched) = first_of(&mut watching, kick.woken.notified()).await {
                break watched;
            }
            server.locked().take_notices(&mut out);
            if !tell(&lines, &mut out).await {
                return;
            }
        };
        let stale = {
            let mut server = server.locked();
            match &mut watched {
                Ok((read, answered)) => server.watched(read, answered.as_ref(), &mut out),
                Err(_) => server.watch_lost(),
            }
            !server.fresh()
        };
        // A catalogue the host froze again meanwhile tells the streams that asked it.
        if stale {
            let _unreadable = refreshed(&server, &reading, &kick).await;
        }
    }
}

/// The answer of `rmcp` of `outcome`: the result of the tool, after its notification of
/// progress, or the question of an elicitation.
async fn response_of(
    outcome: Outcome,
    context: &RequestContext<RoleServer>,
) -> Result<CallToolResponse, ErrorData> {
    let mut answered = match outcome {
        Outcome::Answer(answered) => answered,
        Outcome::InputRequired(question) => {
            let question: InputRequiredResult = serde_json::from_value(question)
                .map_err(|error| error_of(RpcError::new(INTERNAL_ERROR, error.to_string())))?;
            return Ok(question.into());
        }
        // A call of a tool answers neither: those are of the resources, served by the plan B.
        Outcome::Result(_) | Outcome::Notice(_) | Outcome::Page(_) => return Err(lost()),
    };
    if let Some((token, done, total)) = &answered.progress
        && let Ok(token) = serde_json::from_value::<ProgressToken>(token.clone())
    {
        let mut progress = ProgressNotificationParam::new(token, f64::from(*done));
        progress.total = Some(f64::from(*total));
        // Progress is told when it can be; the answer follows anyway.
        let _untold = context.peer.notify_progress(progress).await;
    }
    let content = blocks_of(&mut answered)?;
    let mut result = if answered.is_error {
        CallToolResult::error(content)
    } else {
        CallToolResult::success(content)
    };
    result.structured_content = Some(answered.structured);
    Ok(result.into())
}

/// The content of `answered` in the blocks of `rmcp`.
fn blocks_of(answered: &mut ToolAnswer) -> Result<Vec<ContentBlock>, ErrorData> {
    serde_json::from_value(Value::Array(answered.take_content()))
        .map_err(|error| error_of(RpcError::new(INTERNAL_ERROR, error.to_string())))
}

/// The error of `rmcp` of our error of JSON-RPC.
fn error_of(error: RpcError) -> ErrorData {
    ErrorData::new(
        ErrorCode(i32::try_from(error.code).unwrap_or(ErrorCode::INTERNAL_ERROR.0)),
        error.message,
        error.data,
    )
}

impl ServerHandler for Adapter {
    fn get_info(&self) -> ServerConfig {
        let mut info = InitializeResult::new((*self.capabilities).clone())
            .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS);
        info.protocol_version = ProtocolVersion::V_2025_11_25;
        info
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Owned(VERSIONS.to_vec())
    }

    async fn discover(
        &self,
        _context: RequestContext<RoleServer>,
    ) -> Result<DiscoverResult, ErrorData> {
        // A copy of the settings the host posted, applied first (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): the
        // freshness the discovery says is `mcp.list_ttl_ms`, as on the plan B.
        let ttl_ms = {
            let mut server = self.server.locked();
            server.take_posted();
            server.settings().list_ttl_ms()
        };
        Ok(DiscoverResult::from_server_info(
            self.supported_protocol_versions().into_owned(),
            self.get_info(),
        )
        .with_ttl_ms(ttl_ms))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // Served from its handing to its end, the cancellation of its job included.
        let _serving = self.serving.enter();
        let id = serde_json::to_value(&context.id).unwrap_or(Value::Null);
        let params = serde_json::json!({
            "name": request.name,
            "arguments": request.arguments,
            "requestState": request.request_state,
            "_meta": context.meta.0,
        });
        // One look under the lock: the freshness of the catalogue, what changed that the
        // connection did not learn yet, and the call prepared.
        let (stale, mut changed, prepared, host) = {
            let mut server = self.server.locked();
            // A copy of the settings the host posted since the last request, applied first.
            server.take_posted();
            if let Some(peer) = context.peer.peer_info() {
                server.name_client(&peer.client_info.name);
            }
            let stale = !server.fresh();
            let changed = server.take_unlearned();
            let prepared = server.prepare(&id, &params).map(|mut call| {
                server.begin(&mut call);
                call
            });
            (stale, changed, prepared, server.host())
        };
        // A catalogue the host gives unreadable does not stop a call.
        if stale {
            let _unreadable = refreshed(&self.server, &self.reading, &self.kick).await;
            let newer = self.server.locked().take_unlearned();
            changed.tools |= newer.tools;
            changed.resources |= newer.resources;
        }
        // Told before any refusal, as the plan B tells it: a client learns its list changed
        // whatever the call gives. The revision is read only when there is a change to tell.
        if changed != Changed::default() {
            let mut told = Vec::new();
            changed_lines(
                changed,
                request_revision(&params).unwrap_or_default(),
                &mut told,
            );
            for line in told {
                let _untold = self.lines.send(line).await;
            }
        }
        let mut call = prepared.map_err(error_of)?;
        // `rmcp` cancels the token of a request its client cancels before it tells
        // `on_cancelled`: a call cancelled before its place never reaches the host. Past
        // `mcp.concurrent_calls` calls, a call that waits goes with no wait; any other awaits
        // its place, or its cancellation.
        let place: Option<Place> = if context.ct.is_cancelled() {
            None
        } else {
            match self.places.try_take() {
                Some(place) => Some(place),
                None if call.waits => {
                    zero_waits(&mut call);
                    None
                }
                None => first_of(
                    self.places.take_unless(|| call.is_cancelled()),
                    context.ct.cancelled(),
                )
                .await
                .flatten(),
            }
        };
        if context.ct.is_cancelled() {
            call.mark_cancelled();
        }
        let called_host = Arc::clone(&host);
        let (call, answered) = tokio::task::spawn_blocking(move || {
            let answered = served(called_host.as_ref(), &call, place);
            (call, answered)
        })
        .await
        .map_err(|_| lost())?;
        let completion = self.server.locked().complete(&call, answered);
        match completion {
            Completion::Answer(outcome) => response_of(outcome.map_err(error_of)?, &context).await,
            // `rmcp` sends nothing for a request its client cancelled.
            Completion::Cancelled(job) => {
                if let Some(job) = job {
                    cancel_out_of_lock(host, job).await;
                }
                Err(error_of(RpcError::new(
                    INTERNAL_ERROR,
                    "cancelled by its client",
                )))
            }
        }
    }

    async fn on_cancelled(
        &self,
        notification: CancelledNotificationParam,
        _context: NotificationContext<RoleServer>,
    ) {
        if let Some(id) = notification
            .request_id
            .and_then(|id| serde_json::to_value(id).ok())
        {
            cancel_request(&self.server, &self.serving, &id).await;
        }
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        // Never reached: the adapter answers `tools/list` from the pages before `rmcp` sees it.
        Err(error_of(RpcError::new(
            INTERNAL_ERROR,
            "tools/list is answered from the pages of the server",
        )))
    }
}

/// Reads one message (a line) of `input` into `line`, at most `max` bytes: a longer one is
/// skipped to its line break without being kept.
async fn read_bounded<R: AsyncBufRead + Unpin>(
    input: &mut R,
    line: &mut Vec<u8>,
    max: usize,
) -> io::Result<Read> {
    line.clear();
    let mut too_long = false;
    loop {
        let (taken, ended) = take_line(input.fill_buf().await?, line, &mut too_long, max);
        input.consume(taken);
        if ended {
            return Ok(read_outcome(too_long, line));
        }
    }
}

/// What the adapter reads of a message without building it: its method and its identifier,
/// every other member skipped.
struct Peek<'a> {
    method: Option<Cow<'a, str>>,
    id: Option<Value>,
}

impl<'de> Deserialize<'de> for Peek<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Members;
        impl<'de> Visitor<'de> for Members {
            type Value = Peek<'de>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a message of JSON-RPC")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Peek<'de>, A::Error> {
                let mut peek = Peek {
                    method: None,
                    id: None,
                };
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "method" => peek.method = Some(map.next_value()?),
                        "id" => peek.id = Some(map.next_value()?),
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(peek)
            }
        }
        deserializer.deserialize_map(Members)
    }
}

/// The method and identifier of `message`, when it is an object of JSON.
fn peek(message: &[u8]) -> Option<Peek<'_>> {
    serde_json::from_slice(message).ok()
}

/// The identifier and the parameters of `message`, read whole: a `tools/list`.
fn request_of(message: &[u8]) -> Option<(Value, Value)> {
    let mut request: Value = serde_json::from_slice(message).ok()?;
    Some((request["id"].take(), request["params"].take()))
}

/// What the adapter does with a message before the session of `rmcp` opens (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): `rmcp` stops on a notification or an answer then.
enum BeforeSession {
    /// Answered here, as the plan B answers it: not JSON, or no method.
    Refused(Line),
    /// A notification or an answer, which concerns no call of `rmcp` (a cancellation can only
    /// name a list this adapter served): dropped.
    Dropped,
    /// Handed to `rmcp`: a request (its identifier, as `rmcp` writes it, and whether it opens
    /// the session), or a message `rmcp` refuses itself without stopping.
    Handed { request: Option<Value>, opens: bool },
}

/// What becomes of `message` before the session of `rmcp`, read with the types of `rmcp` and
/// its rule (`serve_server_with_ct_inner` of `rmcp` 3.12.0): `initialize` opens the session;
/// `ping` and `server/discover` do not; any other request does when its `_meta` holds every
/// key the revision `2026-07-28` asks and names a revision this server implements.
fn before_session(message: &[u8]) -> BeforeSession {
    if let Some(refused) = refusal(message) {
        return BeforeSession::Refused(refused);
    }
    match serde_json::from_slice::<ClientJsonRpcMessage>(message) {
        Ok(JsonRpcMessage::Request(request)) => {
            let opens = match &request.request {
                ClientRequest::InitializeRequest(_) => true,
                ClientRequest::PingRequest(_) | ClientRequest::DiscoverRequest(_) => false,
                other => {
                    let meta = other.get_meta();
                    meta.missing_required_keys(&ProtocolVersion::V_2026_07_28)
                        .is_empty()
                        && meta
                            .protocol_version()
                            .is_some_and(|version| VERSIONS.contains(&version))
                }
            };
            BeforeSession::Handed {
                request: serde_json::to_value(&request.id).ok(),
                opens,
            }
        }
        Ok(_) => BeforeSession::Dropped,
        Err(_) => BeforeSession::Handed {
            request: None,
            opens: false,
        },
    }
}

/// The requests handed to `rmcp` up to the one that opens its session, while it has not
/// answered them: should `rmcp` stop all the same, each is answered here. The relay reads the
/// answers of `rmcp` only while one waits.
#[derive(Default)]
struct BeforeOpening {
    ids: Mutex<Vec<Value>>,
    watched: AtomicBool,
}

impl BeforeOpening {
    fn ids(&self) -> MutexGuard<'_, Vec<Value>> {
        self.ids.locked()
    }

    /// One more request handed, not yet answered.
    fn handed(&self, id: Value) {
        self.ids().push(id);
        self.watched.store(true, Ordering::Release);
    }

    /// The request `id` no longer waits; with none left, the relay stops reading the answers.
    fn forget(&self, id: &Value) {
        let mut ids = self.ids();
        if let Some(rank) = ids.iter().position(|waiting| waiting == id) {
            ids.swap_remove(rank);
        }
        if ids.is_empty() {
            self.watched.store(false, Ordering::Release);
        }
    }

    /// An answer of `rmcp`, relayed: its request, when one waits, is answered.
    fn relayed(&self, answer: &[u8]) {
        if !self.watched.load(Ordering::Acquire) {
            return;
        }
        if let Some(Peek {
            method: None,
            id: Some(id),
        }) = peek(answer)
        {
            self.forget(&id);
        }
    }

    /// A cancellation handed to `rmcp` (`message`, a `notifications/cancelled`): the request it
    /// names gets no answer, and is no longer waited for. Read whole only while one waits.
    fn cancelled(&self, message: &[u8]) {
        if !self.watched.load(Ordering::Acquire) {
            return;
        }
        let named = request_of(message)
            .and_then(|(_, params)| {
                serde_json::from_value::<RequestId>(params["requestId"].clone()).ok()
            })
            .and_then(|id| serde_json::to_value(id).ok());
        if let Some(id) = named {
            self.forget(&id);
        }
    }

    /// The answers of the requests `rmcp` left unanswered when it stopped: an error each.
    fn unanswered(&self) -> Vec<Line> {
        self.watched.store(false, Ordering::Release);
        std::mem::take(&mut *self.ids())
            .iter()
            .map(|id| Line::Bytes(answer_error(id, &stopped_session())))
            .collect()
    }
}

/// The error of a request `rmcp`, stopped, can no longer serve.
fn stopped_session() -> RpcError {
    RpcError::new(
        INTERNAL_ERROR,
        "the session of this server stopped; open a new connection",
    )
}

/// The ranks of `id` among the identifiers like that of the `ping` of the end:
/// `t3dd.end_of_input` is none, `t3dd.end_of_input.<n>.<m>…` is `[n, m, …]`.
fn end_of_input_ranks(id: &str) -> Option<Vec<u64>> {
    let rest = id.strip_prefix(END_OF_INPUT)?;
    if rest.is_empty() {
        return Some(Vec::new());
    }
    rest.strip_prefix('.')?
        .split('.')
        .map(|rank| rank.parse().ok())
        .collect()
}

/// The identifier of the `ping` of the end, past `highest`, the greatest ranks a client used
/// (in the order of their sequences): its last rank plus one, or, at the greatest rank, one
/// rank more after it. Never one a client used.
fn ping_id(highest: Option<&[u64]>) -> String {
    let Some(highest) = highest else {
        return END_OF_INPUT.to_owned();
    };
    let mut ranks = highest.to_vec();
    match ranks.last().and_then(|last| last.checked_add(1)) {
        Some(next) => {
            if let Some(last) = ranks.last_mut() {
                *last = next;
            }
        }
        None => ranks.push(0),
    }
    let mut id = END_OF_INPUT.to_owned();
    for rank in ranks {
        id.push('.');
        id.push_str(&rank.to_string());
    }
    id
}

/// The answer to a request of `message` that `rmcp`, stopped, can no longer serve: an error,
/// never silence; `None` for a notification or an answer.
fn without_session(message: &[u8]) -> Option<Line> {
    let peeked = peek(message)?;
    let id = peeked.id.filter(|id| id.is_string() || id.is_number())?;
    peeked.method.as_ref()?;
    Some(Line::Bytes(answer_error(&id, &stopped_session())))
}

/// The end of the input, as the relay sees it: once the `ping` [`END_OF_INPUT`] is sent, the
/// relay looks for its answer (and only then reads the answers it relays).
#[derive(Default)]
struct EndOfInput {
    /// The identifier of the `ping`, once sent.
    id: OnceLock<String>,
    answered: AtomicBool,
    told: Notify,
}

impl EndOfInput {
    /// Whether `answer` is the first answer of the `ping` of the end of the input: one answer
    /// is taken, never more.
    fn is_its_answer(&self, answer: &[u8]) -> bool {
        let Some(id) = self.id.get() else {
            return false;
        };
        !self.answered.load(Ordering::Acquire)
            && peek(answer).is_some_and(|peeked| {
                peeked.method.is_none()
                    && peeked.id.as_ref().and_then(Value::as_str) == Some(id.as_str())
            })
    }

    /// Waits until the `ping` is answered: `rmcp` took every message before it.
    async fn answered(&self) {
        loop {
            let mut told = pin!(self.told.notified());
            told.as_mut().enable();
            if self.answered.load(Ordering::Acquire) {
                return;
            }
            told.await;
        }
    }
}

/// The pipe between the adapter and `rmcp`: `mcp.pipe_bytes` held each way before a writer
/// waits. It only paces the copy of a line from one side to the other; messages are whole lines
/// either way.
fn pipe(settings: &McpSettings) -> (tokio::io::DuplexStream, tokio::io::DuplexStream) {
    tokio::io::duplex(usize::try_from(settings.pipe_bytes()).unwrap_or(usize::MAX))
}

/// The messages waiting for the one writer of the output: `mcp.pending_lines` of them before
/// the reader of `rmcp`'s answers waits, which never loses one (the protocol answers each
/// request once, in any order).
fn output_queue(settings: &McpSettings) -> (mpsc::Sender<Line>, mpsc::Receiver<Line>) {
    mpsc::channel::<Line>(usize::try_from(settings.pending_lines()).unwrap_or(usize::MAX))
}

/// Serves MCP on `rmcp` over a stream of lines (`t3dd mcp`: the standard input and output of
/// the tool), one message per line, at most `mcp.max_message_bytes`, until `input` ends.
/// `tools/list` is answered from the pages; every other message goes to `rmcp`.
///
/// When the input ends, `rmcp` reads that end only once it took every message before it, and
/// every call it handed over has ended, the cancellation of its job included, as has every
/// cancellation being dealt with (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): a long `job.wait` loses no answer to
/// the drain of `rmcp` (5 s in `rmcp` 3.12.0), a job its client cancelled is cancelled, and no
/// job is cancelled because the server stops. A message `rmcp` refuses or drops is never
/// waited for. `rmcp` reads lines of at most `mcp.max_message_bytes` too: the bound of a
/// message is the same on both servers.
///
/// The executor is `current_thread` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §10), with
/// [`McpSettings::blocking_threads`](crate::McpSettings::blocking_threads) threads of blocking:
/// the guarantee of the end of the input relies on it, since there the tasks `rmcp` creates run
/// in the order it creates them, those of the calls and cancellations before that of the
/// `ping`. Before the session of `rmcp` opens, no notification nor answer is handed to it (it
/// would stop on one): those are dealt with here or dropped. Should `rmcp` stop all the same,
/// every request after is answered by an error, and lists are still served.
///
/// On an error of its input, the lines already queued for the output are still written, each
/// whole, then the writer ends, past the return; on an error of the output, they are dropped,
/// no one being there to read them. Either way the calls in flight are cancelled, answered by
/// no line, and no job is cancelled for them.
pub async fn serve_rmcp(
    server: McpServer,
    input: Box<dyn AsyncRead + Send + Unpin>,
    output: Box<dyn AsyncWrite + Send + Unpin>,
) -> io::Result<()> {
    let max = usize::try_from(server.settings().max_message_bytes()).unwrap_or(usize::MAX);
    let places = server.places();
    let (ours, theirs) = pipe(server.settings());
    let (lines, mut writes) = output_queue(server.settings());
    let server = Arc::new(Mutex::new(server));
    let reading = Arc::new(Reading::default());
    let serving = Arc::new(Serving::default());
    let end_of_input = Arc::new(EndOfInput::default());
    let (their_read, their_write) = tokio::io::split(theirs);
    let (our_read, mut our_write) = tokio::io::split(ours);
    // `rmcp` waits for the first request of the client that opens a session before it serves:
    // it runs beside the router, which hands it that request. A client that opens none (lists
    // and a discovery alone) ends without a session: `rmcp` then never served, which is no
    // failure; a failure of a session it served is one.
    let kick = Arc::new(Kick::default());
    // The capabilities of the plan B over standard input and output, as `rmcp` names them.
    let advertised = serde_json::from_value::<ServerCapabilities>(capabilities(true))
        .map_err(io::Error::other)?;
    let adapter = Adapter {
        server: Arc::clone(&server),
        reading: Arc::clone(&reading),
        places: Arc::clone(&places),
        serving: Arc::clone(&serving),
        lines: lines.clone(),
        kick: Arc::clone(&kick),
        capabilities: Arc::new(advertised),
    };
    // The task that watches the events, at the first subscription; told to stop at the end,
    // whatever the end (`service_end`).
    let mut watcher: Option<JoinHandle<()>> = None;
    let stop = Arc::new(AtomicBool::new(false));
    let mut service_end = ServiceEnd {
        server: Arc::clone(&server),
        stop: Arc::clone(&stop),
        kick: Arc::clone(&kick),
        running: None,
        relay: None,
        watcher: None,
        requests: JoinSet::new(),
    };
    // Lines as long as ours, its line break counted: `rmcp` drops none that we pass it.
    let transport = AsyncRwTransport::new_server(their_read, their_write)
        .with_max_line_length(max.saturating_add(1));
    let mut running = tokio::spawn(async move {
        let Ok(service) = adapter.serve(transport).await else {
            return Ok(());
        };
        service.waiting().await.map_err(io::Error::other)?;
        Ok::<(), io::Error>(())
    });
    service_end.running = Some(running.abort_handle());
    // The one writer of the output: answers of `rmcp` and pages, each message whole.
    let writer = tokio::spawn(async move {
        // Small pieces gathered, a large page or envelope written as it is, never copied.
        let mut output = tokio::io::BufWriter::new(output);
        while let Some(line) = writes.recv().await {
            for part in line.parts() {
                output.write_all(part).await?;
            }
            output.write_all(b"\n").await?;
            output.flush().await?;
        }
        Ok::<(), io::Error>(())
    });
    // The answers of `rmcp`, line by line, to the writer; when the writer is gone, they are
    // still read, and dropped, so that `rmcp` never waits on a full pipe.
    let relayed = lines.clone();
    let end_seen = Arc::clone(&end_of_input);
    let before_opening = Arc::new(BeforeOpening::default());
    let opening_seen = Arc::clone(&before_opening);
    let relaying = tokio::spawn(async move {
        let mut answers = BufReader::new(our_read).lines();
        let mut writing = true;
        while let Some(answer) = answers.next_line().await? {
            if end_seen.is_its_answer(answer.as_bytes()) {
                // Its answer, taken once: no client sees it.
                end_seen.answered.store(true, Ordering::Release);
                end_seen.told.notify_one();
                continue;
            }
            opening_seen.relayed(answer.as_bytes());
            if writing {
                writing = relayed.send(Line::Bytes(answer.into_bytes())).await.is_ok();
            }
        }
        Ok::<(), io::Error>(())
    });
    service_end.relay = Some(relaying.abort_handle());
    let mut relay = Some(relaying);
    // What the relay gave, once `rmcp` stopped and the relay read all it wrote.
    let mut relay_ended = None;
    let mut requests = BufReader::new(input);
    let mut message = Vec::new();
    let mut answered = Vec::new();
    // Whether `rmcp` took a request that opens its session; whether it stopped; the
    // identifiers of requests that look like that of the `ping` of the end.
    let mut session = false;
    let mut stopped_rmcp = false;
    let mut highest_taken: Option<Vec<u64>> = None;
    loop {
        // A message served here (a list, a request of the resources) may open a stream or put
        // a catalogue in place; one handed to `rmcp` wakes the watcher itself, when it must.
        let mut served_here = false;
        match read_bounded(&mut requests, &mut message, max).await? {
            Read::End => break,
            Read::TooLong => answered.push(too_long()),
            Read::Message if message.iter().all(u8::is_ascii_whitespace) => {}
            Read::Message => match peek(&message) {
                Some(Peek {
                    method: Some(method),
                    id: Some(id),
                }) if method == "tools/list" && (id.is_string() || id.is_number()) => {
                    served_here = true;
                    if let Some((id, params)) = request_of(&message) {
                        // One look under the lock when the catalogue is fresh.
                        let served_now = {
                            let mut server = server.locked();
                            // A copy of the settings the host posted, applied first.
                            server.take_posted();
                            let fresh = server.fresh();
                            if fresh {
                                let changed = Ok(server.take_unlearned());
                                tools_list(&server, &id, &params, changed, &mut answered);
                            }
                            fresh
                        };
                        if !served_now {
                            let refreshed = refreshed(&server, &reading, &kick).await;
                            let mut server = server.locked();
                            let changed = refreshed.map(|()| server.take_unlearned());
                            tools_list(&server, &id, &params, changed, &mut answered);
                        }
                    }
                }
                Some(Peek {
                    method: Some(method),
                    id: Some(id),
                }) if of_resources(&method) && (id.is_string() || id.is_number()) => {
                    // Served as the plan B serves them: the same messages on both servers.
                    served_here = true;
                    if let Ok(request) = serde_json::from_slice::<Value>(&message) {
                        let stale = {
                            let mut server = server.locked();
                            // A copy of the settings the host posted, applied first.
                            server.take_posted();
                            !server.fresh()
                        };
                        let refreshed = if stale {
                            refreshed(&server, &reading, &kick).await
                        } else {
                            Ok(())
                        };
                        let (work, opens, giving) = {
                            let mut server = server.locked();
                            let changed = refreshed.map(|()| server.take_unlearned());
                            let work = resources(
                                &mut server,
                                &request["id"],
                                &method,
                                &request["params"],
                                changed,
                                true,
                                &mut answered,
                            );
                            // The watcher starts once a subscription opens, or its first read
                            // is out: a request refused, or one that opens nothing, starts none.
                            let opens = server.open_subscriptions() > 0
                                || matches!(&work, Some(Work::Call(call)) if call.opened().is_some());
                            // An unsubscription lets go what it held in the engine.
                            (work, opens, server.due_gives())
                        };
                        // Given back out of the loop and of the lock, on a thread started now,
                        // which no end of the connection stops; waited for among what is served.
                        if let Some(giving) = give_now(giving) {
                            let in_service = serving.enter();
                            service_end.serve(async move {
                                let _in_service = in_service;
                                let _given = giving.await;
                            });
                        }
                        if watcher.is_none() && opens {
                            let watching = tokio::spawn(watch_events(
                                Arc::clone(&server),
                                Arc::clone(&reading),
                                Arc::clone(&kick),
                                lines.clone(),
                                Arc::clone(&stop),
                            ));
                            service_end.watcher = Some(watching.abort_handle());
                            watcher = Some(watching);
                        }
                        if let Some(Work::Call(call)) = work {
                            service_end.serve(serve_ours(
                                Arc::clone(&server),
                                Arc::clone(&places),
                                call,
                                lines.clone(),
                                Arc::clone(&kick),
                                serving.enter(),
                            ));
                        }
                    }
                }
                peeked => {
                    if let Some(ranks) = peeked
                        .as_ref()
                        .and_then(|peeked| peeked.id.as_ref())
                        .and_then(Value::as_str)
                        .and_then(end_of_input_ranks)
                    {
                        highest_taken = highest_taken.max(Some(ranks));
                    }
                    // Before its session, `rmcp` takes only what does not stop it.
                    let (hand, tracked) = if stopped_rmcp {
                        answered.extend(without_session(&message));
                        (false, false)
                    } else if session {
                        if peeked.as_ref().is_some_and(|peeked| {
                            peeked.method.as_deref() == Some("notifications/cancelled")
                        }) {
                            before_opening.cancelled(&message);
                        }
                        (true, false)
                    } else {
                        match before_session(&message) {
                            BeforeSession::Refused(refused) => {
                                answered.push(refused);
                                (false, false)
                            }
                            BeforeSession::Dropped => {
                                // A cancellation before the session names a request of ours:
                                // a read of the resources, or a stream.
                                if peeked.as_ref().is_some_and(|peeked| {
                                    peeked.method.as_deref() == Some("notifications/cancelled")
                                }) && let Some((_, params)) = request_of(&message)
                                {
                                    cancel_request(&server, &serving, &params["requestId"]).await;
                                }
                                (false, false)
                            }
                            BeforeSession::Handed { request, opens } => {
                                session = opens;
                                let tracked = request.is_some();
                                if let Some(id) = request {
                                    before_opening.handed(id);
                                }
                                (true, tracked)
                            }
                        }
                    };
                    let handed = !hand
                        || (our_write.write_all(&message).await.is_ok()
                            && (message.ends_with(b"\n")
                                || our_write.write_all(b"\n").await.is_ok())
                            && our_write.flush().await.is_ok());
                    if !handed {
                        // `rmcp` stopped all the same: once the relay passed all it wrote,
                        // every request it left unanswered is answered here.
                        stopped_rmcp = true;
                        if let Some(relaying) = relay.take() {
                            relay_ended = Some(relaying.await);
                        }
                        answered.extend(before_opening.unanswered());
                        if !tracked {
                            answered.extend(without_session(&message));
                        }
                    }
                }
            },
        }
        for line in answered.drain(..) {
            if lines.send(line).await.is_err() {
                return Err(io::Error::other("the writer of the output stopped"));
            }
        }
        // Its answers handed: a stream it opened at once is acknowledged, then told. No stream
        // is open before the watcher starts, and only a message served here opens one or puts
        // a catalogue in place: any other message never takes the lock here.
        if served_here && watcher.is_some() {
            let mut server = server.locked();
            server.handed_now();
            kick.wake(&mut server);
        }
    }
    // The input ended. `rmcp` answers the `ping` once it took every message before it; then
    // every call it handed over, and every cancellation, ends; only then does `rmcp` read the
    // end of its input, and stop. When `rmcp` stopped first, nothing is waited for.
    // An identifier no request of the client took: past the highest rank it used.
    let ping_id = ping_id(highest_taken.as_deref());
    let ping = format!("{{\"jsonrpc\":\"2.0\",\"id\":\"{ping_id}\",\"method\":\"ping\"}}\n");
    let _first = end_of_input.id.set(ping_id);
    let pinged = !stopped_rmcp
        && our_write.write_all(ping.as_bytes()).await.is_ok()
        && our_write.flush().await.is_ok();
    let stopped = if pinged {
        first_of(&mut running, async {
            end_of_input.answered().await;
            serving.idle().await;
        })
        .await
    } else {
        None
    };
    let stopped_early = stopped.is_some();
    // A pipe `rmcp` already left cannot be shut: nothing to tell it.
    let _closed = our_write.shutdown().await;
    match stopped {
        Some(stopped) => stopped,
        None => running.await,
    }
    .map_err(io::Error::other)??;
    let relayed = match (relay_ended, relay) {
        (Some(ended), _) => ended,
        (None, Some(relaying)) => relaying.await,
        (None, None) => Ok(Ok(())),
    };
    relayed.map_err(io::Error::other)??;
    // Every read of the resources has ended, the acknowledgment of each stream written; the
    // watcher stops, its read in flight answered; then each stream is answered, its end, and
    // nothing of a subscription is kept: what the server held in the engine is given back
    // before it returns.
    serving.idle().await;
    service_end.stop_watch();
    if let Some(watching) = watcher {
        watching.await.map_err(io::Error::other)?;
    }
    let mut ends = Vec::new();
    let due = {
        let mut server = server.locked();
        server.close_subscriptions(&mut ends);
        server.due_gives()
    };
    given(give_now(due)).await;
    let _told = tell(&lines, &mut ends).await;
    // Should `rmcp` have stopped of itself (a write it refused, the `ping` it never took, or
    // its end before the answer to the `ping`), the requests it left unanswered are answered
    // now; otherwise none is: a request its client cancelled gets no answer.
    let stopped_itself = stopped_rmcp || !pinged || stopped_early;
    if stopped_itself {
        for line in before_opening.unanswered() {
            if lines.send(line).await.is_err() {
                break;
            }
        }
    }
    drop(lines);
    writer.await.map_err(io::Error::other)?
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn rmcp_stopped_leaves_no_request_unanswered() {
        // Three requests handed before the session; `rmcp` answered the first, then stopped.
        let before = BeforeOpening::default();
        for id in [1, 2, 3] {
            before.handed(json!(id));
        }
        before.relayed(br#"{"jsonrpc":"2.0","id":1,"result":{}}"#);
        let answers: Vec<Value> = before
            .unanswered()
            .into_iter()
            .filter_map(|line| serde_json::from_slice(&line.into_bytes()).ok())
            .collect();
        let mut ids: Vec<i64> = answers
            .iter()
            .filter_map(|answer| answer["id"].as_i64())
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, [2, 3]);
        assert!(
            answers
                .iter()
                .all(|answer| answer["error"]["code"] == INTERNAL_ERROR)
        );
        // Taken once: none is answered twice.
        assert!(before.unanswered().is_empty());
    }

    #[test]
    fn a_request_cancelled_is_no_longer_waited_for() {
        let before = BeforeOpening::default();
        before.handed(json!(1));
        before.cancelled(
            br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#,
        );
        assert!(before.unanswered().is_empty());
    }

    /// A value of a setting the declaration admits.
    fn admitted(settings: Result<McpSettings, crate::OutOfBounds>) -> McpSettings {
        settings.unwrap_or_else(|error| panic!("{error}"))
    }

    #[test]
    fn the_pipe_holds_mcp_pipe_bytes() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap_or_else(|error| panic!("an executor: {error}"));
        let default = McpSettings::default().pipe_bytes();
        for bytes in [default / 4, default, default * 4] {
            let settings = admitted(McpSettings::default().with_pipe_bytes(bytes));
            let (mut ours, _theirs) = pipe(&settings);
            let size = usize::try_from(bytes).unwrap_or(usize::MAX);
            // A write into a pipe nobody reads takes what the pipe holds, no more.
            let written = runtime.block_on(ours.write(&vec![0_u8; size * 2]));
            assert_eq!(written.ok(), Some(size), "{bytes}");
        }
    }

    #[test]
    fn the_output_queue_holds_mcp_pending_lines() {
        let default = McpSettings::default().pending_lines();
        for lines in [1, default, default * 4] {
            let settings = admitted(McpSettings::default().with_pending_lines(lines));
            let (queue, _writes) = output_queue(&settings);
            for line in 0..lines {
                assert!(
                    queue.try_send(Line::Bytes(Vec::new())).is_ok(),
                    "{line} of {lines}"
                );
            }
            assert!(queue.try_send(Line::Bytes(Vec::new())).is_err(), "{lines}");
        }
    }

    #[test]
    fn the_ping_of_the_end_never_takes_an_identifier_a_client_used() {
        assert_eq!(ping_id(None), END_OF_INPUT);
        assert_eq!(ping_id(Some(&[])), format!("{END_OF_INPUT}.0"));
        assert_eq!(ping_id(Some(&[4])), format!("{END_OF_INPUT}.5"));
        // At the greatest rank, one rank more after it.
        let highest = [u64::MAX];
        let id = ping_id(Some(&highest));
        assert_eq!(id, format!("{END_OF_INPUT}.{}.0", u64::MAX));
        assert!(end_of_input_ranks(&id).is_some_and(|ranks| ranks.as_slice() > highest.as_slice()));
    }

    /// What a host of the test saw: the readings of its catalogue, and the looks at its
    /// generation made on another thread than the one of the server.
    struct Seen {
        serving: std::thread::ThreadId,
        readings: AtomicUsize,
        looks_elsewhere: AtomicUsize,
    }

    /// A host whose catalogue (`session.info` alone) is read and counted, and which counts the
    /// looks at its generation off the thread of the server.
    struct Looked(Arc<Seen>);

    impl McpHost for Looked {
        fn generation(&self) -> u64 {
            if std::thread::current().id() != self.0.serving {
                self.0.looks_elsewhere.fetch_add(1, Ordering::AcqRel);
            }
            1
        }

        fn catalog(&self) -> Vec<u8> {
            self.0.readings.fetch_add(1, Ordering::AcqRel);
            crate::server::tests::SESSION_INFO_CATALOGUE.to_vec()
        }

        fn call(&self, _call: &crate::host::HostCall<'_>) -> Vec<u8> {
            crate::server::tests::DONE.to_vec()
        }
    }

    /// A request whose caller found the catalogue stale, and which takes the turn of the
    /// reading at once, a reading having ended just before: the window the turn closes, played
    /// in that order on the thread of the server (`current_thread`), as `rmcp` runs it.
    #[test]
    fn the_turn_taken_once_a_reading_ended_reads_nothing_and_takes_no_thread() -> Result<(), String>
    {
        let seen = Arc::new(Seen {
            serving: std::thread::current().id(),
            readings: AtomicUsize::new(0),
            looks_elsewhere: AtomicUsize::new(0),
        });
        let settings = McpSettings::default();
        let blocking = settings.blocking_threads();
        let server = Arc::new(Mutex::new(McpServer::new(
            Box::new(Looked(Arc::clone(&seen))),
            settings,
        )));
        let reading = Arc::new(Reading::default());
        let kick = Arc::new(Kick::default());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(blocking)
            .build()
            .map_err(|error| error.to_string())?;
        runtime.block_on(async {
            // A reading: the catalogue read and put in place, the turn given back.
            assert!(refreshed(&server, &reading, &kick).await.is_ok());
            assert_eq!(seen.readings.load(Ordering::Acquire), 1);
            let elsewhere = seen.looks_elsewhere.load(Ordering::Acquire);
            // The next request has the turn at once: it finds the catalogue fresh here, reads
            // nothing, and looks at nothing on a thread of blocking.
            assert_eq!(refreshed(&server, &reading, &kick).await.ok(), Some(()));
            assert_eq!(seen.readings.load(Ordering::Acquire), 1);
            assert_eq!(seen.looks_elsewhere.load(Ordering::Acquire), elsewhere);
        });
        Ok(())
    }

    /// Fixed: how long a fact is waited for, past which the test failed.
    const FACT_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

    /// A host whose catalogue, once its generation changed, is read when the test says so.
    struct Awaited {
        generation: Arc<std::sync::atomic::AtomicU64>,
        word: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl McpHost for Awaited {
        fn generation(&self) -> u64 {
            self.generation.load(Ordering::Acquire)
        }

        fn catalog(&self) -> Vec<u8> {
            let _heard = self.word.locked().recv_timeout(FACT_WAIT);
            crate::server::tests::SESSION_INFO_CATALOGUE.to_vec()
        }

        fn call(&self, _call: &crate::host::HostCall<'_>) -> Vec<u8> {
            crate::server::tests::DONE.to_vec()
        }
    }

    #[test]
    fn a_request_gone_while_it_reads_the_catalogue_still_has_the_streams_told() -> Result<(), String>
    {
        let generation = Arc::new(std::sync::atomic::AtomicU64::new(1));
        let (say, word) = std::sync::mpsc::channel();
        let settings = McpSettings::default();
        let blocking = settings.blocking_threads();
        let mut served = McpServer::new(
            Box::new(Awaited {
                generation: Arc::clone(&generation),
                word: Mutex::new(word),
            }),
            settings,
        );
        // The first catalogue, then a stream told when the list of tools changes.
        say.send(()).map_err(|error| error.to_string())?;
        assert!(served.keep_fresh().is_ok());
        let listened = served.prepare_listen(
            &Value::from(1),
            &serde_json::json!({
                "notifications": {"toolsListChanged": true},
                "_meta": crate::server::tests::latest_meta(),
            }),
        );
        assert!(listened.is_ok());
        served.handed_now();
        let _nothing_yet = (served.take_woken(), served.has_notices());
        let server = Arc::new(Mutex::new(served));
        let reading = Arc::new(Reading::default());
        let kick = Arc::new(Kick::default());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(blocking)
            .build()
            .map_err(|error| error.to_string())?;
        generation.store(2, Ordering::Release);
        runtime.block_on(async {
            // The request starts the reading, and goes at once.
            let gone = first_of(refreshed(&server, &reading, &kick), std::future::ready(()));
            assert!(gone.await.is_none());
            say.send(()).map_err(|error| error.to_string())?;
            // The reading ended: the turn is given back.
            drop(reading.lock().await);
            assert!(server.locked().has_notices());
            let woken = first_of(kick.woken.notified(), std::future::ready(())).await;
            assert!(woken.is_some(), "the watcher is never woken");
            Ok(())
        })
    }

    /// The image a command answers reaches a client of this server, after the text, as on the plan
    /// B. Fault this test is made to see: the text alone given to `rmcp`.
    #[test]
    fn an_image_is_a_block_of_the_answer_of_rmcp() {
        let image = serde_json::json!({"type": "image", "data": "QUJD", "mimeType": "image/png"});
        let mut answered = ToolAnswer {
            structured: Value::Null,
            text: Some("seen".to_owned()),
            image: Some(Box::new(image.clone())),
            is_error: false,
            progress: None,
        };
        let blocks = blocks_of(&mut answered).map(|blocks| serde_json::json!(blocks));
        let text = serde_json::json!({"type": "text", "text": "seen"});
        assert_eq!(blocks.ok(), Some(serde_json::json!([text, image])));
    }
}
