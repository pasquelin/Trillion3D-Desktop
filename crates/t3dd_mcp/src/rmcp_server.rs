//! The server on `rmcp` (pinned exactly, docs/design/commandes.md §3.12.2, T-PIL-4): a thin
//! adapter, `rmcp`'s handler over our server, and none of its types out of this file. The
//! pages of `tools/list` are served as they were serialized: the adapter reads each message
//! first, answers `tools/list` from the pages itself, and hands every other message to
//! `rmcp`, whose answers it writes back on the same output.

use std::borrow::Cow;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, CancelledNotificationParam,
    ContentBlock, ErrorCode, Implementation, InitializeResult, InputRequiredResult,
    ListToolsResult, PaginatedRequestParams, ProgressNotificationParam, ProgressToken,
    ProtocolVersion, ServerCapabilities, ServerConfig,
};
use rmcp::service::{NotificationContext, RequestContext};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

use crate::plan_b::{Line, tools_list};
use crate::server::{
    INSTRUCTIONS, INTERNAL_ERROR, McpServer, RpcError, SERVER_NAME, ToolOutcome, perform,
};

/// The bytes the pipe between the adapter and `rmcp` holds before a writer waits: the size
/// of a pipe of the system, a buffer that only paces the copy, never the answers.
const PIPE_BYTES: usize = 64 * 1024;

/// The lines waiting for the writer of the output: a bound that only paces the reader of
/// `rmcp`'s answers, never loses one.
const OUTPUT_LINES: usize = 64;

/// The revisions `rmcp` is told this server implements.
const VERSIONS: [ProtocolVersion; 2] =
    [ProtocolVersion::V_2026_07_28, ProtocolVersion::V_2025_11_25];

/// The handler `rmcp` calls: our server, shared with the router of `tools/list`.
#[derive(Clone)]
struct Adapter {
    server: Arc<Mutex<McpServer>>,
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
        // One lock for all that reads the request; a call whose client echoes an elicitation
        // takes no place among the waits (`admit_wait` leaves it).
        let (changed, call, echoed, slot, host) = {
            let mut server = self.lock();
            let changed = server.refresh().map_err(error_of)?;
            let mut call = server.prepare(&id, &params).map_err(error_of)?;
            let echoed = server.echoed(&call);
            let slot = server.admit_wait(&mut call);
            (changed, call, echoed, slot, server.host())
        };
        if let Some(echoed) = echoed {
            return response_of(echoed.map_err(error_of)?, &context).await;
        }
        // A client that cannot be told keeps working on its list: a failed notification
        // changes nothing of the answer, and the next list it asks for is the new one.
        if changed {
            let _untold = context.peer.notify_tool_list_changed().await;
        }
        // The host is called out of the thread of `rmcp`: a `job.wait` that waits holds
        // neither the other calls nor the lists; its place is given back however it ends.
        let (call, answered) = tokio::task::spawn_blocking(move || {
            let answered = perform(host.as_ref(), &call);
            drop(slot);
            (call, answered)
        })
        .await
        .map_err(|error| error_of(RpcError::new(INTERNAL_ERROR, error.to_string())))?;
        let outcome = self.lock().finish(&call, &answered).map_err(error_of)?;
        response_of(outcome, &context).await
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
        let server = Arc::clone(&self.server);
        // `job.cancel` goes to the host out of the thread of `rmcp`; nothing answers a
        // notification.
        let _cancelled = tokio::task::spawn_blocking(move || lock(&server).cancelled(&id)).await;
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

/// Serves MCP on `rmcp` over a stream of lines (`t3dd mcp`: the standard input and output of
/// the tool), one message per line, until `input` ends. `tools/list` is answered from the
/// pages; every other message goes to `rmcp`.
pub async fn serve_rmcp(
    server: McpServer,
    input: Box<dyn AsyncRead + Send + Unpin>,
    output: Box<dyn AsyncWrite + Send + Unpin>,
) -> io::Result<()> {
    let server = Arc::new(Mutex::new(server));
    let (ours, theirs) = tokio::io::duplex(PIPE_BYTES);
    let (their_read, their_write) = tokio::io::split(theirs);
    let (our_read, mut our_write) = tokio::io::split(ours);
    // `rmcp` waits for the first request of the client that opens a session before it serves:
    // it runs beside the router, which hands it that request. A client that opens none (lists
    // and a discovery alone) ends without a session: `rmcp` then never served, which is no
    // failure; a failure of a session it served is one.
    let adapter = Adapter {
        server: Arc::clone(&server),
    };
    let running = tokio::spawn(async move {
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
    // The answers of `rmcp`, line by line, to the writer.
    let relayed = lines.clone();
    let relay = tokio::spawn(async move {
        let mut answers = BufReader::new(our_read).lines();
        while let Some(answer) = answers.next_line().await? {
            if relayed
                .send(Line::Bytes(answer.into_bytes()))
                .await
                .is_err()
            {
                break;
            }
        }
        Ok::<(), io::Error>(())
    });
    let mut requests = BufReader::new(input);
    let mut message = Vec::new();
    let mut answered = Vec::new();
    loop {
        message.clear();
        if requests.read_until(b'\n', &mut message).await? == 0 {
            break;
        }
        if message.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if let Some((id, params)) = list_request(&message) {
            {
                let mut server = lock(&server);
                tools_list(&mut server, &id, &params, &mut answered);
            }
            for line in answered.drain(..) {
                if lines.send(line).await.is_err() {
                    return Err(io::Error::other("the writer of the output stopped"));
                }
            }
        } else {
            our_write.write_all(&message).await?;
            if !message.ends_with(b"\n") {
                our_write.write_all(b"\n").await?;
            }
            our_write.flush().await?;
        }
    }
    // The input ended: `rmcp` reads its end, answers what it holds, and stops.
    our_write.shutdown().await?;
    running.await.map_err(io::Error::other)??;
    relay.await.map_err(io::Error::other)??;
    drop(lines);
    writer.await.map_err(io::Error::other)?
}

/// The identifier and the parameters of `message` when it is a request `tools/list`.
fn list_request(message: &[u8]) -> Option<(Value, Value)> {
    let mut request: Value = serde_json::from_slice(message).ok()?;
    if request["method"] != "tools/list" {
        return None;
    }
    let id = request.get_mut("id").map(Value::take)?;
    (id.is_string() || id.is_number()).then(|| (id, request["params"].take()))
}
