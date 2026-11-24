//! What the MCP surface asks of the commands: the trait [`McpHost`], that the gate implements
//! (in the tool, over its connection to a host; in the tests, over a registry in the
//! process). No type of `rmcp` crosses it: both servers, `rmcp` and the plan B, reach the
//! commands through it alone.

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
    /// fails: a broken link to the host is an envelope too (`link.interrupted`).
    fn call(&self, call: &HostCall<'_>) -> Vec<u8>;
}

/// One call of a command, as the surface hands it to the gate.
#[derive(Clone, Copy, Debug)]
pub struct HostCall<'a> {
    /// The name of the command.
    pub name: &'a str,
    /// The arguments: a JSON object, as text.
    pub args: &'a str,
    /// An essay without effect: the answer is a plan.
    pub dry_run: bool,
    /// How long the caller waits for its result, at most, in milliseconds.
    pub wait_ms: u32,
    /// The key of request: calling again with it gives the result already obtained.
    pub request_key: Option<&'a str>,
    /// The context of trace the client sent (`traceparent`, `tracestate`).
    pub trace: Option<&'a TraceContext>,
}

impl<'a> HostCall<'a> {
    /// A call of `name` with the JSON object `args`, nothing else asked.
    pub fn new(name: &'a str, args: &'a str) -> Self {
        Self {
            name,
            args,
            dry_run: false,
            wait_ms: 0,
            request_key: None,
            trace: None,
        }
    }
}

/// The length of a `traceparent` of version `00` (W3C Trace Context, level 1, §3.2):
/// `00-<32 hex>-<16 hex>-<2 hex>`.
const TRACEPARENT_LEN: usize = 55;
/// The longest `tracestate` kept: 32 members of at most 256 characters, as the
/// recommendation allows (W3C Trace Context, level 1, §3.3.1.5), bounded at 512 characters a
/// propagator should keep at least.
const TRACESTATE_MAX_LEN: usize = 512;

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
    /// one is ignored, as the recommendation asks; a `tracestate` too long is dropped.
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
        let dashes = bytes[2] == b'-' && bytes[35] == b'-' && bytes[52] == b'-';
        if !dashes || !hex(3..35) || !hex(36..52) || !hex(53..55) || zeros(3..35) || zeros(36..52) {
            return None;
        }
        Some(Self {
            traceparent: traceparent.to_owned(),
            tracestate: tracestate
                .filter(|state| state.len() <= TRACESTATE_MAX_LEN && state.is_ascii())
                .map(str::to_owned),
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
        let long = "a".repeat(TRACESTATE_MAX_LEN + 1);
        assert_eq!(
            TraceContext::parse(GOOD, Some(&long)).and_then(|c| c.tracestate().map(str::len)),
            None
        );
    }
}
