//! What the MCP surface asks of the commands: the trait [`McpHost`], that the gate implements
//! (in the tool, over its connection to a host; in the tests, over a registry in the
//! process). No type of `rmcp` crosses it: both servers, `rmcp` and the plan B, reach the
//! commands through it alone.

use std::sync::atomic::AtomicBool;

use t3dd_command::ClientSession;

/// The gate, as the MCP surface sees it. Every operation of the surface is one of these, or a
/// command of the catalogue called through [`McpHost::call`]:
///
/// - list the tools of a page: from the catalogue ([`McpHost::catalog`]), serialized once in
///   pages by the server;
/// - describe: the catalogue again, or `command.describe`;
/// - call: [`McpHost::call`];
/// - notify: a new generation of the catalogue ([`McpHost::generation`]) is told to the
///   client as a changed list;
/// - follow a job: `job.wait` and `job.status`, called like any command.
///
/// A connection of the host belongs to the server that holds this host: its scopes are those
/// of the settings `mcp.grants` and `mcp.confirm_classes`, applied by the host, never by the
/// surface. The server may call it from several threads at once: a `job.wait` is served out
/// of the reading loop, beside the other calls.
pub trait McpHost: Send + Sync {
    /// The generation of the catalogue the host serves: a change says the catalogue was frozen
    /// again (a hot reload, a provider added). Cheap: read at each request.
    fn generation(&self) -> u64;

    /// The whole catalogue `t3dd.catalog.v1` of the current generation, as JSON. Read once per
    /// generation.
    fn catalog(&self) -> Vec<u8>;

    /// One call through the gate: the envelope `t3dd.result.v1` it answers, as JSON. Never
    /// fails: a broken link to the host is an envelope too (`link.interrupted`). A call
    /// cancelled ([`HostCall::cancelled`]) may be answered by nothing, an empty answer: before
    /// it passes the gate, or while the host holds it; the server answers no cancelled call.
    fn call(&self, call: &HostCall<'_>) -> Vec<u8>;

    /// [`McpHost::call`], its envelope as a JSON value: the one way the server reads what a host
    /// answers. By default the text of `call`, read once; an empty answer (a call cancelled) or
    /// an unreadable one is `Null`, which the server takes as no envelope. A host in the same
    /// process as the server answers the value itself, without writing a text the server would
    /// read again. A host that wraps another relays this method to it as it relays `call`:
    /// otherwise the default reads the text of the host wrapped, and its own value is never
    /// asked.
    fn call_value(&self, call: &HostCall<'_>) -> serde_json::Value {
        serde_json::from_slice(&self.call(call)).unwrap_or(serde_json::Value::Null)
    }

    /// The call whose flag [`HostCall::cancelled`] is the one given is cancelled: its client
    /// cancelled it, or its connection ended, and its answer goes nowhere. Told at most once per
    /// call: one its client cancelled is not told again when its connection ends. A host that
    /// holds that call until an answer of end lets it go now, without an answer; the flag is set
    /// before this is called. Called under the lock of the server: it never blocks. Nothing by
    /// default: a host that answers every call at once holds none.
    fn call_cancelled(&self, _cancelled: &AtomicBool) {}
}

/// One call of a command, as the surface hands it to the gate.
#[derive(Clone, Copy, Debug)]
pub struct HostCall<'a> {
    /// The name of the command.
    pub name: &'a str,
    /// The arguments: a JSON object, as text.
    pub args: &'a str,
    /// The context of trace the client sent (`traceparent`, `tracestate`).
    pub trace: Option<&'a TraceContext>,
    /// The name of the program that calls, as it gives it, for the person asked to confirm; never
    /// an identity.
    pub client: Option<&'a str>,
    /// What tells the client that calls from the others the surface serves (HTTP): the accord a
    /// person gives for a session is that client's alone. `None`: that of the connection of the
    /// host.
    pub session: Option<&'a ClientSession>,
    /// Set once the call is cancelled (its client cancelled it, or its connection ended), when
    /// the server can cancel it: what a host that holds the call until an answer of end looks
    /// at, told by [`McpHost::call_cancelled`].
    pub cancelled: Option<&'a AtomicBool>,
}

impl<'a> HostCall<'a> {
    /// A call of `name` with the JSON object `args`, nothing else asked.
    pub fn new(name: &'a str, args: &'a str) -> Self {
        Self {
            name,
            args,
            trace: None,
            client: None,
            session: None,
            cancelled: None,
        }
    }
}

/// Fixed (standard): the identifier of the trace in a `traceparent` of version `00` (W3C Trace
/// Context, level 1, §3.2), `00-<32 hex>-<16 hex>-<2 hex>`: its 32 hexadecimal digits after the
/// version and its dash.
const TRACE_ID: std::ops::Range<usize> = 3..35;
/// Fixed (standard): the parent of the trace (W3C Trace Context, level 1, §3.2): 16
/// hexadecimal digits after the trace and its dash.
const PARENT_ID: std::ops::Range<usize> = TRACE_ID.end + 1..TRACE_ID.end + 17;
/// Fixed (standard): the flags of the trace (W3C Trace Context, level 1, §3.2): 2 hexadecimal
/// digits after the parent and its dash.
const TRACE_FLAGS: std::ops::Range<usize> = PARENT_ID.end + 1..PARENT_ID.end + 3;
/// The length of a `traceparent` of version `00`.
const TRACEPARENT_LEN: usize = TRACE_FLAGS.end;
/// Fixed (standard): the longest `tracestate` kept, 512 characters, the length the
/// recommendation asks a propagator to keep at least (W3C Trace Context, level 1, §3.3.1.5). A
/// longer one keeps its first whole members that fit, as the recommendation advises, never a
/// member cut.
const TRACESTATE_MAX_LEN: usize = 512;

/// The first whole members of `state` (separated by `,`) that fit in [`TRACESTATE_MAX_LEN`].
fn members_that_fit(state: &str) -> Option<String> {
    if state.len() <= TRACESTATE_MAX_LEN {
        return Some(state.to_owned());
    }
    let mut kept = String::new();
    for member in state
        .split(',')
        .map(str::trim)
        .filter(|member| !member.is_empty())
    {
        let room = if kept.is_empty() { 0 } else { 1 };
        if kept.len() + room + member.len() > TRACESTATE_MAX_LEN {
            break;
        }
        if room == 1 {
            kept.push(',');
        }
        kept.push_str(member);
    }
    (!kept.is_empty()).then_some(kept)
}

/// The context of trace of a call (`_meta.traceparent`, `_meta.tracestate`), as W3C Trace
/// Context writes it: copied into the zone of profiling of the call, and handed to the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceContext {
    traceparent: String,
    tracestate: Option<String>,
}

impl TraceContext {
    /// The context of `traceparent` and `tracestate`, when `traceparent` is well formed (a
    /// version `00`, a trace and a parent not all zeros, lower-case hexadecimal). A malformed
    /// one is ignored, as the recommendation asks; a `tracestate` too long keeps its first whole
    /// members.
    pub fn parse(traceparent: &str, tracestate: Option<&str>) -> Option<Self> {
        let bytes = traceparent.as_bytes();
        if bytes.len() != TRACEPARENT_LEN || !traceparent.starts_with("00-") {
            return None;
        }
        let hex = |range: std::ops::Range<usize>| {
            bytes[range]
                .iter()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
        };
        let zeros = |range: std::ops::Range<usize>| bytes[range].iter().all(|byte| *byte == b'0');
        // The dash before each field, after the version.
        let dashes = [TRACE_ID, PARENT_ID, TRACE_FLAGS]
            .iter()
            .all(|field| bytes[field.start - 1] == b'-');
        if !dashes
            || !hex(TRACE_ID)
            || !hex(PARENT_ID)
            || !hex(TRACE_FLAGS)
            || zeros(TRACE_ID)
            || zeros(PARENT_ID)
        {
            return None;
        }
        Some(Self {
            traceparent: traceparent.to_owned(),
            tracestate: tracestate
                .filter(|state| state.is_ascii())
                .and_then(members_that_fit),
        })
    }

    /// The `traceparent`.
    pub fn traceparent(&self) -> &str {
        &self.traceparent
    }

    /// The `tracestate`, when one came and was kept.
    pub fn tracestate(&self) -> Option<&str> {
        self.tracestate.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

    #[test]
    fn traceparent_read_as_the_recommendation_writes_it() {
        let context = TraceContext::parse(GOOD, Some("congo=t61rcWkgMzE"));
        assert_eq!(context.as_ref().map(TraceContext::traceparent), Some(GOOD));
        assert_eq!(
            context.as_ref().and_then(TraceContext::tracestate),
            Some("congo=t61rcWkgMzE")
        );
        for bad in [
            "",
            "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
            "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736x00f067aa0ba902b7-01",
        ] {
            assert_eq!(TraceContext::parse(bad, None), None, "{bad}");
        }
        // One member longer than the bound: nothing whole fits.
        let long = "a".repeat(TRACESTATE_MAX_LEN + 1);
        assert_eq!(
            TraceContext::parse(GOOD, Some(&long)).and_then(|c| c.tracestate().map(str::len)),
            None
        );
        // Members of 100 characters: the first five whole ones are kept, never a part of one.
        let member = |rank: usize| format!("m{rank}={}", "v".repeat(96));
        let many: Vec<String> = (0..8).map(member).collect();
        let kept = TraceContext::parse(GOOD, Some(&many.join(",")));
        let kept = kept
            .as_ref()
            .and_then(TraceContext::tracestate)
            .unwrap_or_default();
        assert!(kept.len() <= TRACESTATE_MAX_LEN);
        assert_eq!(kept, many[..5].join(","));
    }
}
