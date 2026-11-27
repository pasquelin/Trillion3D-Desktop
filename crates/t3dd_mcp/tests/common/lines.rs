//! The messages and lines of MCP both programs of tests write and read (`surface`, through
//! `common`, and `gate_host`): a request, the `_meta` of the revision `2026-07-28`, a
//! cancellation, and an output that hands each line written to the test.

use std::sync::mpsc::Sender;

use serde_json::{Value, json};

/// A request of JSON-RPC.
pub fn request(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

/// The `_meta` of a request of the revision `2026-07-28`.
pub fn meta_latest() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "1"},
    })
}

/// The cancellation of the request `id`.
pub fn cancel(id: u64) -> Value {
    json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id}})
}

/// An output of the tests that hands each line written to the test.
pub struct ChannelOutput {
    /// Where each line goes, without its line break.
    pub lines: Sender<Vec<u8>>,
    /// The line being written.
    pub line: Vec<u8>,
}

impl std::io::Write for ChannelOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        for byte in bytes {
            if *byte == b'\n' {
                let _gone = self.lines.send(std::mem::take(&mut self.line));
            } else {
                self.line.push(*byte);
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
