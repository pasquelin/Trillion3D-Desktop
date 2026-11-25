//! The server on `rmcp` (pinned exactly, docs/design/commandes.md §3.12.2, T-PIL-4,
//! amendments 26 to 30): a thin adapter, `rmcp`'s handler over our server, and none of its
//! types out of this file. The pages of `tools/list` are served as they were serialized: the
//! adapter reads each message first (at most `mcp.max_message_bytes`), answers `tools/list`
//! from the pages itself, and hands every other message to `rmcp`, whose answers it writes
//! back on the same output. Every call of the host is served out of `rmcp`'s thread, at most
//! `mcp.concurrent_calls` at once.

use std::borrow::Cow;
use std::future::{Future, poll_fn};
use std::io;
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, CancelledNotificationParam,
    ContentBlock, ErrorCode, Implementation, InitializeResult, InputRequiredResult,
    ListToolsResult, PaginatedRequestParams, ProgressNotificationParam, ProgressToken,
    ProtocolVersion, ServerCapabilities, ServerConfig,
};
use rmcp::service::{NotificationContext, RequestContext};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{Notify, mpsc};

use crate::host::McpHost;
use crate::places::{Place, Places};
use crate::plan_b::{Line, Read, read_outcome, take_line, too_long, tools_list};
use crate::server::{
    Completion, INSTRUCTIONS, INTERNAL_ERROR, McpServer, RpcError, SERVER_NAME, ToolOutcome,
    call_failed, cancel_job, fetch, served, zero_waits,
};

/// The bytes the pipe between the adapter and `rmcp` holds before a writer waits. Not a choice
/// of behaviour: messages are whole lines either way, and the pipe only paces the copy of one
/// line from a side to the other; 64 KiB is the size of a pipe of the system.
const PIPE_BYTES: usize = 64 * 1024;

/// The messages waiting for the one writer of the output. Not a choice of behaviour either: a
/// bound that only paces the reader of `rmcp`'s answers, which never loses one (the protocol
/// answers each request once, in any order).
const OUTPUT_LINES: usize = 64;

/// The revisions `rmcp` is told this server implements.
const VERSIONS: [ProtocolVersion; 2] =
    [ProtocolVersion::V_2026_07_28, ProtocolVersion::V_2025_11_25];

/// The handler `rmcp` calls: our server, shared with the router of `tools/list`, and the places
/// of the calls served at once (`mcp.concurrent_calls`).
#[derive(Clone)]
struct Adapter {
    server: Arc<Mutex<McpServer>>,
    places: Arc<Places>,
}

impl Adapter {
    /// Our server.
    fn lock(&self) -> MutexGuard<'_, McpServer> {
        lock(&self.server)
    }
}

/// Our server; a poisoned lock is taken as it is (a panic of another call left it whole).
fn lock(server: &Mutex<McpServer>) -> MutexGuard<'_, McpServer> {
    server.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The error of a call whose thread failed.
fn lost() -> ErrorData {
    error_of(call_failed())
}

/// Reads the catalogue again when the host froze a new one, holding the lock of the server
/// only to look and to store (amendment 30, F9): the catalogue is read and built out of it.
fn refresh_out_of_lock(server: &Mutex<McpServer>) -> Result<bool, RpcError> {
    let host = lock(server).host();
    let generation = host.generation();
    let settings = {
        let server = lock(server);
        if !server.stale(generation) {
            return Ok(false);
        }
        server.settings().clone()
    };
    let fetched = fetch(host.as_ref(), generation, &settings);
    lock(server).install(fetched)
}

/// [`refresh_out_of_lock`], off the threads of `rmcp`: reading a catalogue may take a while.
async fn refreshed(server: &Arc<Mutex<McpServer>>) -> Result<bool, RpcError> {
    let server = Arc::clone(server);
    tokio::task::spawn_blocking(move || refresh_out_of_lock(&server))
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
    let _cancelled = tokio::task::spawn_blocking(move || cancel_job(host.as_ref(), &job)).await;
}

/// The answer of `rmcp` of `outcome`: the result of the tool, after its notification of
/// progress, or the question of an elicitation.
async fn response_of(
    outcome: ToolOutcome,
    context: &RequestContext<RoleServer>,
) -> Result<CallToolResponse, ErrorData> {
    let answered = match outcome {
        ToolOutcome::Answer(answered) => answered,
        ToolOutcome::InputRequired(question) => {
            let question: InputRequiredResult = serde_json::from_value(question)
                .map_err(|error| error_of(RpcError::new(INTERNAL_ERROR, error.to_string())))?;
            return Ok(question.into());
        }
    };
    if let Some((token, done, total)) = &answered.progress
        && let Ok(token) = serde_json::from_value::<ProgressToken>(token.clone())
    {
        let mut progress = ProgressNotificationParam::new(token, f64::from(*done));
        progress.total = Some(f64::from(*total));
        // Progress is told when it can be; the answer follows anyway.
        let _untold = context.peer.notify_progress(progress).await;
    }
    let content = answered.text.into_iter().map(ContentBlock::text).collect();
    let mut result = if answered.is_error {
        CallToolResult::error(content)
    } else {
        CallToolResult::success(content)
    };
    result.structured_content = Some(answered.structured);
    Ok(result.into())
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
        let mut info = InitializeResult::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_tool_list_changed()
                .build(),
        )
        .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
        .with_instructions(INSTRUCTIONS);
        info.protocol_version = ProtocolVersion::V_2025_11_25;
        info
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Owned(VERSIONS.to_vec())
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let id = serde_json::to_value(&context.id).unwrap_or(Value::Null);
        let params = serde_json::json!({
            "name": request.name,
            "arguments": request.arguments,
            "requestState": request.request_state,
            "_meta": context.meta.0,
        });
        // A catalogue the host gives unreadable does not stop a call.
        let changed = refreshed(&self.server).await.unwrap_or(false);
        let (prepared, host) = {
            let mut server = self.lock();
            let prepared = server.prepare(&id, &params).map(|mut call| {
                server.begin(&mut call);
                call
            });
            (prepared, server.host())
        };
        // Told before any refusal: a client learns its list changed whatever the call gives.
        if changed {
            let _untold = context.peer.notify_tool_list_changed().await;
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
                None => first_of(self.places.take(), context.ct.cancelled()).await,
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
        let completion = self.lock().complete(&call, answered);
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
        let Some(id) = notification
            .request_id
            .and_then(|id| serde_json::to_value(id).ok())
        else {
            return;
        };
        let (job, host) = {
            let mut server = self.lock();
            (server.cancel(&id), server.host())
        };
        if let Some(job) = job {
            cancel_out_of_lock(host, job).await;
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

/// The identifier and the parameters of `message`, read whole: a `tools/list`, or a
/// cancellation.
fn request_of(message: &[u8]) -> Option<(Value, Value)> {
    let mut request: Value = serde_json::from_slice(message).ok()?;
    Some((request["id"].take(), request["params"].take()))
}

/// The calls of tools handed to `rmcp` and not yet answered or cancelled: the input of `rmcp`
/// is not closed before none is left (amendment 30, point 2).
#[derive(Default)]
struct Unanswered {
    ids: Mutex<Vec<Value>>,
    emptied: Notify,
}

impl Unanswered {
    fn ids(&self) -> MutexGuard<'_, Vec<Value>> {
        self.ids.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, id: Value) {
        self.ids().push(id);
    }

    /// One call of `id` answered or cancelled.
    fn remove(&self, id: &Value) {
        let mut ids = self.ids();
        if let Some(rank) = ids.iter().position(|unanswered| unanswered == id) {
            ids.swap_remove(rank);
            if ids.is_empty() {
                self.emptied.notify_one();
            }
        }
    }

    /// Waits until every call is answered or cancelled, or `rmcp` stops (`running`, whose end
    /// is given when it came first).
    async fn emptied<T>(
        &self,
        running: &mut tokio::task::JoinHandle<T>,
    ) -> Option<Result<T, tokio::task::JoinError>> {
        loop {
            let mut emptied = pin!(self.emptied.notified());
            emptied.as_mut().enable();
            if self.ids().is_empty() {
                return None;
            }
            let ended = poll_fn(|context| {
                if let Poll::Ready(ended) = Pin::new(&mut *running).poll(context) {
                    return Poll::Ready(Some(ended));
                }
                emptied.as_mut().poll(context).map(|()| None)
            })
            .await;
            if ended.is_some() {
                return ended;
            }
        }
    }
}

/// Serves MCP on `rmcp` over a stream of lines (`t3dd mcp`: the standard input and output of
/// the tool), one message per line, at most `mcp.max_message_bytes`, until `input` ends.
/// `tools/list` is answered from the pages; every other message goes to `rmcp`.
///
/// When the input ends, `rmcp` reads that end only once every call handed to it is answered,
/// or cancelled by its client: a long `job.wait` loses no answer to the drain of `rmcp` (5 s in
/// `rmcp` 3.11.0), and no job is cancelled because the server stops.
pub async fn serve_rmcp(
    server: McpServer,
    input: Box<dyn AsyncRead + Send + Unpin>,
    output: Box<dyn AsyncWrite + Send + Unpin>,
) -> io::Result<()> {
    let max = usize::try_from(server.settings().max_message_bytes()).unwrap_or(usize::MAX);
    let places = server.places();
    let server = Arc::new(Mutex::new(server));
    let unanswered = Arc::new(Unanswered::default());
    let (ours, theirs) = tokio::io::duplex(PIPE_BYTES);
    let (their_read, their_write) = tokio::io::split(theirs);
    let (our_read, mut our_write) = tokio::io::split(ours);
    // `rmcp` waits for the first request of the client that opens a session before it serves:
    // it runs beside the router, which hands it that request. A client that opens none (lists
    // and a discovery alone) ends without a session: `rmcp` then never served, which is no
    // failure; a failure of a session it served is one.
    let adapter = Adapter {
        server: Arc::clone(&server),
        places,
    };
    let mut running = tokio::spawn(async move {
        let Ok(service) = adapter.serve((their_read, their_write)).await else {
            return Ok(());
        };
        service.waiting().await.map_err(io::Error::other)?;
        Ok::<(), io::Error>(())
    });
    let (lines, mut writes) = mpsc::channel::<Line>(OUTPUT_LINES);
    // The one writer of the output: answers of `rmcp` and pages, each message whole.
    let writer = tokio::spawn(async move {
        let mut output = output;
        let mut bytes = Vec::new();
        while let Some(line) = writes.recv().await {
            bytes.clear();
            line.write_to(&mut bytes)?;
            bytes.push(b'\n');
            output.write_all(&bytes).await?;
            output.flush().await?;
        }
        Ok::<(), io::Error>(())
    });
    // The answers of `rmcp`, line by line, to the writer; when the writer is gone, they are
    // still read, and dropped, so that `rmcp` never waits on a full pipe.
    let relayed = lines.clone();
    let answered_calls = Arc::clone(&unanswered);
    let relay = tokio::spawn(async move {
        let mut answers = BufReader::new(our_read).lines();
        let mut writing = true;
        while let Some(answer) = answers.next_line().await? {
            if let Some(Peek {
                method: None,
                id: Some(id),
            }) = peek(answer.as_bytes())
            {
                answered_calls.remove(&id);
            }
            if writing {
                writing = relayed.send(Line::Bytes(answer.into_bytes())).await.is_ok();
            }
        }
        Ok::<(), io::Error>(())
    });
    let mut requests = BufReader::new(input);
    let mut message = Vec::new();
    let mut answered = Vec::new();
    loop {
        match read_bounded(&mut requests, &mut message, max).await? {
            Read::End => break,
            Read::TooLong => answered.push(too_long()),
            Read::Message if message.iter().all(u8::is_ascii_whitespace) => {}
            Read::Message => match peek(&message) {
                Some(Peek {
                    method: Some(method),
                    id: Some(id),
                }) if method == "tools/list" && (id.is_string() || id.is_number()) => {
                    if let Some((id, params)) = request_of(&message) {
                        let refreshed = refreshed(&server).await;
                        tools_list(&lock(&server), &id, &params, refreshed, &mut answered);
                    }
                }
                peeked => {
                    match peeked {
                        Some(Peek {
                            method: Some(method),
                            id: Some(id),
                        }) if method == "tools/call" => unanswered.add(id),
                        Some(Peek {
                            method: Some(method),
                            id: None,
                        }) if method == "notifications/cancelled" => {
                            if let Some((_, params)) = request_of(&message) {
                                unanswered.remove(&params["requestId"]);
                            }
                        }
                        _ => {}
                    }
                    our_write.write_all(&message).await?;
                    if !message.ends_with(b"\n") {
                        our_write.write_all(b"\n").await?;
                    }
                    our_write.flush().await?;
                }
            },
        }
        for line in answered.drain(..) {
            if lines.send(line).await.is_err() {
                return Err(io::Error::other("the writer of the output stopped"));
            }
        }
    }
    // The input ended: every call handed to `rmcp` is answered, or cancelled, first (a long
    // `job.wait` included); then `rmcp` reads its end, and stops.
    let stopped = unanswered.emptied(&mut running).await;
    our_write.shutdown().await?;
    match stopped {
        Some(stopped) => stopped,
        None => running.await,
    }
    .map_err(io::Error::other)??;
    relay.await.map_err(io::Error::other)??;
    drop(lines);
    writer.await.map_err(io::Error::other)?
}
