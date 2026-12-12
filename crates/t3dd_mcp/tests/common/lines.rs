//! What both programs of tests share (`surface`, through `common`, and `gate_host`): the
//! messages and lines of MCP they write and read (a request, the `_meta` of the revision
//! `2026-07-28`, a cancellation, an output that hands each line written to the test), the
//! catalogue of a host of the tests and its envelope of a command done, the least value a
//! setting of `mcp.*` admits, how long a test waits for a fact and how long a wait it asks
//! lasts, and how it looks for a fact (the router of a gate asleep at rest among them).

use std::sync::mpsc::Sender;
use std::time::Duration;

use serde_json::{Value, json};
use t3dd_mcp::{GateHost, McpSettings};
use t3dd_reflect::{NumericRange, Reflected};
use t3dd_settings::SettingRef;

/// How long a test waits for a fact (a line written, an answer, a thread ended) before it
/// fails: wide, it never decides a success (that is the fact seen); a fault that keeps the fact
/// from coming fails the test instead of holding it, and a core with it. Not the common bound of
/// a wait of the tests (`t3dd_base::test_support::TEST_WAIT_LIMIT`, 60 s): the waits the tests
/// hold ([`LONG_WAIT_MS`]) are cut by the settings to 50 s, and the wait for a fact must end
/// first, so that a test fails on its own fact, never on the end of a wait it holds.
pub const FACT_WAIT: Duration = Duration::from_secs(30);

// The wait for a fact ends before a held wait is cut by the settings.
const _: () = assert!(
    FACT_WAIT.as_millis() < t3dd_command::settings::defaults::JOB_WAIT_MAX_MS as u128
        && FACT_WAIT.as_millis() < t3dd_command::settings::defaults::EVENT_READ_WAIT_MAX_MS as u128
);

/// A wait a test asks (`job.wait`, `event.read`) and never sees end at its deadline: ten
/// minutes, above every default bound of the waits. The settings cut it to their bound
/// (`job.wait_max_ms`, `event.read_wait_max_ms`, 50 s by default), which still outlasts
/// [`FACT_WAIT`]: a test that waits for a fact fails before such a wait ends.
pub const LONG_WAIT_MS: u64 = 600_000;

/// The pause between two looks at a fact no event tells: it leaves the core to the threads the
/// test waits for, and never decides anything (the fact does).
const LOOK_PAUSE: Duration = Duration::from_millis(1);

/// Looks at `fact` until it holds, the thread parked briefly between two looks; fails, saying
/// `what` was waited for, past [`FACT_WAIT`].
pub fn until(what: &str, mut fact: impl FnMut() -> bool) -> Result<(), String> {
    if t3dd_base::test_support::until_within(FACT_WAIT, LOOK_PAUSE, &mut fact) {
        Ok(())
    } else {
        Err(format!("{what}: not seen within {FACT_WAIT:?}"))
    }
}

/// The sleeps of the router of `gate` once it fell asleep at rest, after its first round.
pub fn asleep_at_rest(gate: &GateHost) -> Result<u64, String> {
    until("the router asleep after its first round", || {
        gate.router_sleeps() > 0
    })?;
    Ok(gate.router_sleeps())
}

/// An envelope `done` with `result`, as a host of the tests answers a command.
pub fn done(result: Value) -> Vec<u8> {
    json!({"format": "t3dd.result.v1", "status": "done", "result": result})
        .to_string()
        .into_bytes()
}

/// The catalogue (`t3dd.catalog.v1`) of a host of the tests whose commands are `names`: each an
/// observation without undo, its arguments and its result objects.
pub fn catalogue_of(names: &[&str]) -> Vec<u8> {
    let commands: Vec<Value> = names
        .iter()
        .map(|name| {
            json!({"name": name, "title": name, "effect": "observe", "undo": "none",
                   "input_schema": {"type": "object"}, "result_schema": {"type": "object"}})
        })
        .collect();
    json!({ "commands": commands }).to_string().into_bytes()
}

/// The least value `setting`, a setting of `mcp.*` without a sign, admits, as its declaration
/// gives it.
pub fn least_unsigned(setting: SettingRef) -> Result<u64, String> {
    unsigned_bounds(setting).map(|(least, _)| least)
}

/// The least and the greatest values `setting`, a setting of `mcp.*` without a sign, admits,
/// as its declaration gives them.
pub fn unsigned_bounds(setting: SettingRef) -> Result<(u64, u64), String> {
    let declared = setting.decl();
    let range = declared
        .and_then(|decl| decl.path.first())
        .and_then(|rank| usize::try_from(*rank).ok())
        .and_then(|rank| McpSettings::TYPE_DESC.fields.get(rank))
        .and_then(|field| field.range);
    match range {
        Some(NumericRange::Unsigned { min, max }) => Ok((min, max)),
        other => Err(format!(
            "{} has unsigned bounds: {other:?}",
            declared.map_or("the setting", |decl| decl.name)
        )),
    }
}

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
