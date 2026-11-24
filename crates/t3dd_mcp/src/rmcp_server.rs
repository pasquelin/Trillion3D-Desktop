//! The server on `rmcp` (pinned exactly, docs/design/commandes.md §3.12.2, T-PIL-4): a thin
//! adapter, `rmcp`'s handler over our server, and none of its types out of this file. The
//! pages of `tools/list` are served as they were serialized: the adapter reads each message
//! first, answers `tools/list` from the pages itself, and hands every other message to
//! `rmcp`, whose answers it writes back on the same output.

use std::borrow::Cow;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorCode,
    Implementation, InitializeResult, ListToolsResult, PaginatedRequestParams,
    ProgressNotificationParam, ProgressToken, ProtocolVersion, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

use crate::plan_b::{Line, tools_list};
use crate::server::{INSTRUCTIONS, INTERNAL_ERROR, McpServer, RpcError, SERVER_NAME};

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
        let params = serde_json::json!({
            "name": request.name,
            "arguments": request.arguments,
            "_meta": context.meta.0,
        });
        let (changed, answered) = {
            let mut server = self.server.lock().unwrap_or_else(PoisonError::into_inner);
            let changed = server.refresh().map_err(error_of)?;
            (changed, server.call_tool(&params).map_err(error_of)?)
        };
        // A client that cannot be told keeps working on its list: a failed notification
        // changes nothing of the answer, and the next list it asks for is the new one.
        if changed {
            let _untold = context.peer.notify_tool_list_changed().await;
        }
        if let Some((token, done, total)) = &answered.progress
            && let Ok(token) = serde_json::from_value::<ProgressToken>(token.clone())
        {
            let mut progress = ProgressNotificationParam::new(token, f64::from(*done));
            progress.total = Some(f64::from(*total));
            // Progress is told when it can be; the answer follows anyway.
            let _untold = context.peer.notify_progress(progress).await;
        }
        let content = answered
            .text
            .iter()
            .cloned()
            .map(ContentBlock::text)
            .collect();
        let mut result = if answered.is_error {
            CallToolResult::error(content)
        } else {
            CallToolResult::success(content)
        };
        result.structured_content = Some(answered.structured);
        Ok(result.into())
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
    // `rmcp` waits for the first request of the client before it serves: it runs beside the
    // router, which hands it that request.
    let adapter = Adapter {
        server: Arc::clone(&server),
    };
    let running = tokio::spawn(async move {
        let service = adapter
            .serve((their_read, their_write))
            .await
            .map_err(io::Error::other)?;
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
    // Whether `rmcp` got a message: one that got none closes without a handshake, which is
    // the end of a session of lists alone, not a failure.
    let mut forwarded = false;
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
                let mut server = server.lock().unwrap_or_else(PoisonError::into_inner);
                tools_list(&mut server, &id, &params, &mut answered);
            }
            for line in answered.drain(..) {
                if lines.send(line).await.is_err() {
                    return Err(io::Error::other("the writer of the output stopped"));
                }
            }
        } else {
            forwarded = true;
            our_write.write_all(&message).await?;
            if !message.ends_with(b"\n") {
                our_write.write_all(b"\n").await?;
            }
            our_write.flush().await?;
        }
    }
    // The input ended: `rmcp` reads its end, answers what it holds, and stops.
    our_write.shutdown().await?;
    let served = running.await.map_err(io::Error::other)?;
    if forwarded {
        served?;
    }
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
