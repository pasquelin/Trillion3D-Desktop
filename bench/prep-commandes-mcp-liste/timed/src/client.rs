//! The client of a run: it starts each server (a process of its own: `rmcp` or a witness, over
//! standard input and output or over HTTP), sends the requests one after the other, times each
//! round trip, reads the server's records, and checks that each witness gave the same answers
//! as `rmcp`.
//!
//! The kinds of request:
//! - `page`: `tools/list`, the first page;
//! - `cursor`: the whole catalogue, page after page by the cursor (one sample: the sum over the
//!   pages);
//! - `full`: `tools/list` from a server whose page holds the whole catalogue (one answer);
//! - `call`: `tools/call` of the echo tool, with arguments of about `arguments_bytes`.
//!
//! Version of the protocol `2026-07-28`, without session: each request carries its own
//! metadata (`_meta`), and over HTTP the headers `MCP-Protocol-Version`, `Mcp-Method` and
//! `Mcp-Name`.

use crate::catalog::{self, ECHO, PROTOCOL};
use crate::fields;
use crate::series_ids;
use crate::servers::SERVERS;
use bench_runner::whole_nanos;
use prep_commandes_probe::{Args, Series, Spawned};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{ChildStdin, ChildStdout};
use std::time::Instant;

/// The bytes the client reads at once, over both transports: the buffer of standard output,
/// and the step by which the buffer of an HTTP answer grows (once, to the largest answer).
const READ_CHUNK_BYTES: usize = 64 * 1024;

/// The head of an answer where its `result` (or its error) and the cursor of the next page
/// are: `jsonrpc`, the identifier, then, in a page, `resultType` and `nextCursor` before the
/// tools.
const HEAD_LOOK_BYTES: usize = 256;

/// The values of a server's record (`server::Records::take_json`) and the samples they become,
/// summed over the requests of a sample: every value a record has is read.
pub const RECORD_SAMPLES: [(&str, &str); 5] = [
    (fields::SERVER_NS, fields::SERVER_NS),
    ("bytes_out", "server_bytes_out"),
    ("allocations", fields::SERVER_ALLOCATIONS),
    ("reallocations", fields::SERVER_REALLOCATIONS),
    ("bytes_allocated", fields::SERVER_BYTES_ALLOCATED),
];

/// What a run measures.
pub struct Plan {
    output: String,
    scratch: String,
    servers: Vec<String>,
    meta: String,
    transports: Vec<String>,
    catalogues: Vec<u64>,
    kinds: Vec<String>,
    requests: u64,
    warmup: u64,
    page_size: u64,
    seed: u64,
    ttl_ms: u64,
    arguments_bytes: usize,
    run: usize,
}

impl Plan {
    pub fn read(args: &Args) -> Result<Self, String> {
        let kinds = args.list(fields::KINDS)?;
        if let Some(k) = kinds.iter().find(|k| {
            ![fields::PAGE, fields::CURSOR, fields::FULL, fields::CALL].contains(&k.as_str())
        }) {
            return Err(bench_runner::unknown(fields::KIND, k));
        }
        let servers = args.list(fields::SERVERS)?;
        if let Some(s) = servers.iter().find(|s| !SERVERS.contains(&s.as_str())) {
            return Err(bench_runner::unknown("server", s));
        }
        if !servers.iter().any(|s| s == fields::RMCP) || servers.len() < 2 {
            return Err("--servers: rmcp and at least one witness".into());
        }
        Ok(Self {
            output: args.text(fields::OUTPUT)?.to_owned(),
            scratch: args.text(fields::SCRATCH)?.to_owned(),
            servers,
            meta: format!(
                r#""_meta":{{"io.modelcontextprotocol/protocolVersion":"{PROTOCOL}","io.modelcontextprotocol/clientCapabilities":{{}}}}"#
            ),
            transports: args.list(fields::TRANSPORTS)?,
            catalogues: args.values(fields::TOOLS)?,
            kinds,
            requests: args.value(fields::REQUESTS)?,
            warmup: args.value(fields::WARMUP)?,
            page_size: args.value::<u64>(fields::PAGE_SIZE_OPTION)?.max(1),
            seed: args.value(fields::SEED)?,
            ttl_ms: args.value(fields::TTL_MS)?,
            arguments_bytes: args.value(fields::ARGUMENTS_BYTES)?,
            run: args.value(fields::RUN)?,
        })
    }

    pub fn run(&self) -> Result<(), String> {
        let mut groups = Vec::new();
        for transport in &self.transports {
            for &tools in &self.catalogues {
                groups.push((transport.clone(), tools));
            }
        }
        let turns = groups.len().max(1);
        groups.rotate_left(self.run % turns);
        let mut series = Vec::new();
        let mut checks = Vec::new();
        for (transport, tools) in groups {
            let mean = catalog::mean_tool_bytes(&catalog::catalogue(tools, self.seed));
            // Each server opens the order in turn, from one run to the next.
            let mut modes: Vec<&str> = self.servers.iter().map(String::as_str).collect();
            let count = modes.len();
            modes.rotate_left(self.run % count);
            let mut answers: Vec<(&str, Answers)> = Vec::new();
            for mode in modes {
                let (measured, first) = self.group(&transport, tools, mode)?;
                series.extend(
                    measured
                        .into_iter()
                        .map(|s| s.info("mean_tool_bytes", json!(mean))),
                );
                answers.push((mode, first));
            }
            checks.extend(compare(&transport, tools, &answers)?);
        }
        bench_runner::write_json(
            std::path::Path::new(&self.output),
            &json!({
                fields::DESCRIBE: prep_commandes_probe::describe(),
                "answers_compared": checks,
                fields::SERIES: series.iter().map(Series::to_json).collect::<Vec<_>>(),
            }),
        )
    }

    /// The arguments of the echo tool: an object of realistic fields, a note filling it up to
    /// `arguments_bytes` once serialized.
    fn arguments(&self) -> String {
        let base = json!({
            "target": "scene/root/lamp_0001",
            "mode": "exact",
            "count": 12,
            "options": { "dry_run": false, "tags": ["light", "night"],
                         "range": { "from": 0.0, "to": 1.0 } },
            "note": "",
        });
        let short = base.to_string().len();
        let mut filled = base;
        filled["note"] = json!("n".repeat(self.arguments_bytes.saturating_sub(short)));
        filled.to_string()
    }

    /// Every series of one server mode on one transport and catalogue: a server whose pages
    /// hold `page_size` tools (`page`, `cursor`, `call`), then one whose page holds them all
    /// (`full`). Also the first timed answers of each kind (every page of the first timed walk,
    /// for `cursor`), for the comparison of the servers.
    fn group(&self, transport: &str, tools: u64, mode: &str) -> Result<Measured, String> {
        let (full, paged): (Vec<String>, Vec<String>) =
            self.kinds.iter().cloned().partition(|k| k == fields::FULL);
        let mut series = Vec::new();
        let mut first = Vec::new();
        let whole = tools + 1;
        let servers = [(self.page_size, paged), (whole, full)]
            .into_iter()
            .filter(|(_, kinds)| !kinds.is_empty());
        for (page, kinds) in servers {
            let mut link = Link::start(self, transport, mode, tools, page)?;
            let mut timed = Vec::new();
            for kind in &kinds {
                timed.push(self.kind(&mut link, kind, page, whole, &mut first)?);
            }
            let records = link.records()?;
            let records = records.as_array().ok_or("the server gave no records")?;
            let mut at = 0;
            for (kind, measured) in kinds.iter().zip(timed) {
                let id = series_ids::series_id(transport, mode, tools, kind);
                let mut s = Series::new(id.clone())
                    .info(fields::TRANSPORT, json!(transport))
                    .info("mode", json!(mode))
                    .info(fields::TOOLS, json!(tools))
                    .info(fields::KIND, json!(kind))
                    .info(fields::PAGE_SIZE, json!(page.min(whole)))
                    .info(fields::REQUESTS_PER_SAMPLE, json!(measured.per_sample));
                let count = measured.requests;
                let mine = records.get(at..at + count).ok_or_else(|| {
                    format!("{id}: {} records, {} wanted", records.len(), at + count)
                })?;
                at += count;
                let warm = (self.warmup as usize) * measured.per_sample;
                let summed = |key: &str| -> Option<Vec<u64>> {
                    let values: Option<Vec<u64>> =
                        mine[warm..].iter().map(|r| r[key].as_u64()).collect();
                    values.map(|v| {
                        v.chunks(measured.per_sample)
                            .map(|c| c.iter().sum())
                            .collect()
                    })
                };
                s = s
                    .samples(fields::ROUND_TRIP_NS, &measured.round_trips)
                    .samples("response_bytes", &measured.response_bytes);
                for (key, name) in RECORD_SAMPLES {
                    if let Some(values) = summed(key) {
                        s = s.samples(name, &values);
                    }
                }
                series.push(s.counter(fields::REQUESTS, count as u64));
            }
            if at != records.len() {
                return Err(format!(
                    "{transport}/{mode}/{tools}: {} records for {at} requests",
                    records.len()
                ));
            }
        }
        Ok((series, first))
    }

    /// The requests of one kind: warm-up, then timed; one sample per request, or per walk
    /// through the catalogue for `cursor`. Between two requests, untimed: the answer's head is
    /// looked at for its `result` (an error fails the run) and, for `cursor`, for the next
    /// cursor.
    fn kind(
        &self,
        link: &mut Link,
        kind: &str,
        page: u64,
        whole: u64,
        first: &mut Answers,
    ) -> Result<Timed, String> {
        let per_sample = if kind == fields::CURSOR {
            whole.div_ceil(page) as usize
        } else {
            1
        };
        let samples = self.requests as usize;
        let mut timed = Timed {
            round_trips: Vec::with_capacity(samples),
            response_bytes: Vec::with_capacity(samples),
            requests: 0,
            per_sample,
        };
        let arguments = self.arguments();
        let meta = &self.meta;
        for n in 0..self.warmup + self.requests {
            let (mut sum_ns, mut sum_bytes) = (0u64, 0u64);
            let mut cursor: Option<String> = None;
            for p in 0..per_sample {
                let id = link.next_id();
                let (method, name, body) = match kind {
                    fields::CALL => (
                        "tools/call",
                        Some(ECHO),
                        format!(
                            r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{ECHO}","arguments":{arguments},{meta}}}}}"#
                        ),
                    ),
                    _ => {
                        let at = cursor
                            .as_deref()
                            .map(|c| format!(r#""cursor":"{c}","#))
                            .unwrap_or_default();
                        (
                            "tools/list",
                            None,
                            format!(
                                r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/list","params":{{{at}{meta}}}}}"#
                            ),
                        )
                    }
                };
                link.prepare(method, name, body.as_bytes());
                let start = Instant::now();
                let total = link.exchange()?;
                sum_ns += whole_nanos(start.elapsed());
                sum_bytes += total;
                timed.requests += 1;
                let answer = link.answer();
                let head = &answer[..answer.len().min(HEAD_LOOK_BYTES)];
                if position(head, b"\"result\"").is_none() {
                    return Err(format!(
                        "{kind}: the server answered no result: {}",
                        String::from_utf8_lossy(head)
                    ));
                }
                if n == self.warmup {
                    first.push((format!("{kind} answer {p}"), answer.to_vec()));
                }
                if kind == fields::CURSOR {
                    cursor = next_cursor(head);
                    if cursor.is_none() != (p + 1 == per_sample) {
                        return Err(format!(
                            "cursor: the pages did not end after {per_sample} requests"
                        ));
                    }
                }
            }
            if n >= self.warmup {
                timed.round_trips.push(sum_ns);
                timed.response_bytes.push(sum_bytes);
            }
        }
        Ok(timed)
    }
}

/// The first timed answers of each kind of a group, by kind and place in the walk.
type Answers = Vec<(String, Vec<u8>)>;

/// The series of a group, and its first answers.
type Measured = (Vec<Series>, Answers);

struct Timed {
    round_trips: Vec<u64>,
    response_bytes: Vec<u64>,
    requests: usize,
    per_sample: usize,
}

/// Where `needle` first starts in `haystack`.
fn position(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// The cursor of the next page an answer gives, if any.
fn next_cursor(answer: &[u8]) -> Option<String> {
    let key = b"\"nextCursor\":\"";
    let at = position(answer, key)? + key.len();
    let end = answer[at..].iter().position(|b| *b == b'"')?;
    String::from_utf8(answer[at..at + end].to_vec()).ok()
}

/// The `result` of an answer, `null` when it has none.
fn result_of(bytes: &[u8]) -> Value {
    serde_json::from_slice::<Value>(bytes)
        .ok()
        .and_then(|mut v| v.get_mut(fields::RESULT).map(Value::take))
        .unwrap_or(Value::Null)
}

/// The answers of each witness compared with those of `rmcp`, answer by answer: their
/// `result` must be the same JSON value, and a witness must have every answer `rmcp` has; the
/// answers compared (a difference fails the run). The results of `rmcp` are read once, for
/// every witness.
fn compare(transport: &str, tools: u64, answers: &[(&str, Answers)]) -> Result<Vec<Value>, String> {
    let Some((_, ours)) = answers.iter().find(|(mode, _)| *mode == fields::RMCP) else {
        return Err(format!("{transport}/{tools}: no answer of rmcp to compare"));
    };
    let ours: Vec<(&str, Value)> = ours
        .iter()
        .map(|(kind, answer)| (kind.as_str(), result_of(answer)))
        .collect();
    let mut out = Vec::new();
    for (witness, theirs) in answers.iter().filter(|(mode, _)| *mode != fields::RMCP) {
        for (kind, result) in &ours {
            let same = theirs
                .iter()
                .find(|(k, _)| k == kind)
                .is_some_and(|(_, other)| *result != Value::Null && *result == result_of(other));
            if !same {
                return Err(format!(
                    "{transport}/{tools}/{kind}: rmcp and {witness} gave different answers"
                ));
            }
            out.push(
                json!({ fields::TRANSPORT: transport, fields::TOOLS: tools, "witness": witness, "answer": kind }),
            );
        }
    }
    Ok(out)
}

/// The connection to a server.
enum Link {
    Stdio {
        server: Spawned,
        input: Option<ChildStdin>,
        output: BufReader<ChildStdout>,
        stats: String,
        request: Vec<u8>,
        answer: Vec<u8>,
        id: u64,
    },
    Http {
        _server: Spawned,
        stream: TcpStream,
        host: String,
        request: Vec<u8>,
        inbox: Inbox,
        body: std::ops::Range<usize>,
        id: u64,
    },
}

impl Link {
    fn start(
        plan: &Plan,
        transport: &str,
        mode: &str,
        tools: u64,
        page: u64,
    ) -> Result<Self, String> {
        let mut args: Vec<String> = vec![
            String::new(),
            "--mode".into(),
            mode.into(),
            "--tools".into(),
            tools.to_string(),
            "--seed".into(),
            plan.seed.to_string(),
            "--page-size".into(),
            page.to_string(),
            "--ttl-ms".into(),
            plan.ttl_ms.to_string(),
        ];
        match transport {
            fields::STDIO => {
                let stats = format!(
                    "{}/stats-{}-{mode}-{tools}-{page}.json",
                    plan.scratch,
                    std::process::id()
                );
                args[0] = "serve-stdio".into();
                args.extend(["--stats".into(), stats.clone()]);
                let (server, input, output) = Spawned::piped(&args)?;
                Ok(Self::Stdio {
                    server,
                    input: Some(input),
                    output: BufReader::with_capacity(READ_CHUNK_BYTES, output),
                    stats,
                    request: Vec::new(),
                    answer: Vec::new(),
                    id: 0,
                })
            }
            fields::HTTP => {
                args[0] = "serve-http".into();
                let server = Spawned::start(&args)?;
                let address = server
                    .ready
                    .strip_prefix("tcp:")
                    .ok_or("serve-http: no address")?
                    .to_owned();
                let stream = TcpStream::connect(&address).map_err(|e| format!("{address}: {e}"))?;
                stream.set_nodelay(true).map_err(|e| e.to_string())?;
                Ok(Self::Http {
                    _server: server,
                    stream,
                    host: address,
                    request: Vec::new(),
                    inbox: Inbox::default(),
                    body: 0..0,
                    id: 0,
                })
            }
            other => Err(bench_runner::unknown(fields::TRANSPORT, other)),
        }
    }

    fn next_id(&mut self) -> u64 {
        let (Self::Stdio { id, .. } | Self::Http { id, .. }) = self;
        *id += 1;
        *id
    }

    /// Builds the bytes of the next request, before the clock starts.
    fn prepare(&mut self, method: &str, name: Option<&str>, body: &[u8]) {
        match self {
            Self::Stdio { request, .. } => {
                request.clear();
                request.extend_from_slice(body);
                request.push(b'\n');
            }
            Self::Http { request, host, .. } => {
                request.clear();
                let name = name
                    .map(|n| format!("Mcp-Name: {n}\r\n"))
                    .unwrap_or_default();
                let _ = write!(
                    request,
                    "POST /mcp HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\n\
                     Accept: application/json, text/event-stream\r\nMCP-Protocol-Version: \
                     {PROTOCOL}\r\nMcp-Method: {method}\r\n{name}Content-Length: {}\r\n\r\n",
                    body.len()
                );
                request.extend_from_slice(body);
            }
        }
    }

    /// Sends the request and reads its whole answer; the bytes received.
    fn exchange(&mut self) -> Result<u64, String> {
        match self {
            Self::Stdio {
                input,
                output,
                request,
                answer,
                ..
            } => {
                let input = input.as_mut().ok_or("the input is closed")?;
                input.write_all(request).map_err(|e| e.to_string())?;
                input.flush().map_err(|e| e.to_string())?;
                answer.clear();
                let n = output
                    .read_until(b'\n', answer)
                    .map_err(|e| e.to_string())?;
                if n == 0 {
                    return Err("the server closed its output".into());
                }
                Ok(n as u64)
            }
            Self::Http {
                stream,
                request,
                inbox,
                body,
                ..
            } => {
                stream.write_all(request).map_err(|e| e.to_string())?;
                *body = read_response(stream, inbox)?;
                Ok(inbox.filled as u64)
            }
        }
    }

    /// The body of the last answer.
    fn answer(&self) -> &[u8] {
        match self {
            Self::Stdio { answer, .. } => answer.strip_suffix(b"\n").unwrap_or(answer),
            Self::Http { inbox, body, .. } => &inbox.data[body.clone()],
        }
    }

    /// The server's records, in the order of the requests; the server is ended after.
    fn records(&mut self) -> Result<Value, String> {
        match self {
            Self::Stdio {
                server,
                input,
                stats,
                ..
            } => {
                drop(input.take());
                let status = server.wait()?;
                if !status.success() {
                    return Err(format!("serve-stdio ended with {status}"));
                }
                let text = std::fs::read_to_string(&*stats).map_err(|e| format!("{stats}: {e}"))?;
                let _ = std::fs::remove_file(&*stats);
                serde_json::from_str(&text).map_err(|e| e.to_string())
            }
            Self::Http {
                stream,
                host,
                inbox,
                body,
                ..
            } => {
                let get = format!("GET /stats HTTP/1.1\r\nHost: {host}\r\n\r\n");
                stream
                    .write_all(get.as_bytes())
                    .map_err(|e| e.to_string())?;
                *body = read_response(stream, inbox)?;
                serde_json::from_slice(&inbox.data[body.clone()]).map_err(|e| e.to_string())
            }
        }
    }
}

/// What the client has read of an HTTP answer: a buffer kept from one answer to the next, grown
/// to the largest, never zeroed again; `filled` bytes of it read.
#[derive(Default)]
struct Inbox {
    data: Vec<u8>,
    filled: usize,
}

impl Inbox {
    /// The bytes read.
    fn read(&self) -> &[u8] {
        &self.data[..self.filled]
    }
}

/// The error of an answer that ends before its body does.
const CUT: &str = "the answer was cut";

/// Reads what `stream` has next onto the end of `inbox`, straight into its buffer; an error
/// (`ended`) when the stream has ended.
fn read_more(stream: &mut TcpStream, inbox: &mut Inbox, ended: &str) -> Result<(), String> {
    if inbox.filled == inbox.data.len() {
        let more = inbox.data.len().max(READ_CHUNK_BYTES);
        inbox.data.resize(inbox.data.len() + more, 0);
    }
    let n = stream
        .read(&mut inbox.data[inbox.filled..])
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(ended.into());
    }
    inbox.filled += n;
    Ok(())
}

/// Where `needle` first starts in `haystack`, the case of ASCII letters ignored.
fn position_ignoring_case(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
}

/// The value of the header `name` (with its colon) in `head`, trimmed.
fn header_value<'a>(head: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let at = position_ignoring_case(head, name)? + name.len();
    let end = position(&head[at..], b"\r\n")?;
    Some(head[at..at + end].trim_ascii())
}

/// Reads one HTTP/1.1 answer into `inbox` (its length given, or in chunks); the range of its
/// body, its chunks put end to end.
fn read_response(
    stream: &mut TcpStream,
    inbox: &mut Inbox,
) -> Result<std::ops::Range<usize>, String> {
    inbox.filled = 0;
    let head_end = loop {
        if let Some(at) = position(inbox.read(), b"\r\n\r\n") {
            break at + 4;
        }
        read_more(stream, inbox, "the server closed the connection")?;
    };
    let head = &inbox.data[..head_end];
    let status = b"HTTP/1.1 200";
    if !head
        .get(..status.len())
        .is_some_and(|h| h.eq_ignore_ascii_case(status))
    {
        let line = head.split(|b| *b == b'\r').next().unwrap_or(head);
        return Err(format!("answer: {}", String::from_utf8_lossy(line)));
    }
    let length = header_value(head, b"\r\ncontent-length:")
        .and_then(|v| std::str::from_utf8(v).ok())
        .and_then(|v| v.parse::<usize>().ok());
    let chunked = header_value(head, b"\r\ntransfer-encoding:")
        .is_some_and(|v| v.eq_ignore_ascii_case(b"chunked"));
    match length {
        Some(length) => {
            while inbox.filled < head_end + length {
                read_more(stream, inbox, CUT)?;
            }
            Ok(head_end..head_end + length)
        }
        None if chunked => {
            // Chunks: the data of each moved in place, after the head.
            let mut read_at = head_end;
            let mut write_at = head_end;
            loop {
                let line_end = loop {
                    if let Some(p) = position(&inbox.read()[read_at..], b"\r\n") {
                        break read_at + p;
                    }
                    read_more(stream, inbox, CUT)?;
                };
                let size_text = &inbox.data[read_at..line_end];
                let size = std::str::from_utf8(size_text)
                    .ok()
                    .and_then(|t| usize::from_str_radix(t.split(';').next()?.trim(), 16).ok())
                    .ok_or_else(|| {
                        format!("a chunk size '{}'", String::from_utf8_lossy(size_text))
                    })?;
                let data_at = line_end + 2;
                while inbox.filled < data_at + size + 2 {
                    read_more(stream, inbox, CUT)?;
                }
                inbox.data.copy_within(data_at..data_at + size, write_at);
                write_at += size;
                read_at = data_at + size + 2;
                if size == 0 {
                    return Ok(head_end..write_at);
                }
            }
        }
        None => Err("an answer with neither length nor chunks".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_are_read_whatever_their_case() {
        let head = b"HTTP/1.1 200 OK\r\nContent-Length: 12 \r\ntransfer-encoding: chunked\r\n\r\n";
        assert_eq!(header_value(head, b"\r\ncontent-length:"), Some(&b"12"[..]));
        assert_eq!(
            header_value(head, b"\r\nTransfer-Encoding:"),
            Some(&b"chunked"[..])
        );
        assert_eq!(header_value(head, b"\r\nhost:"), None);
    }

    #[test]
    fn the_answers_are_compared_with_those_of_rmcp() {
        let answer = |r: &str| vec![("page answer 0".to_owned(), r.as_bytes().to_vec())];
        let same = [
            ("bytes", answer(r#"{"result":{"a":1}}"#)),
            ("rmcp", answer(r#"{"result":{"a":1}}"#)),
            ("serialize", answer(r#"{"id":2,"result":{"a":1}}"#)),
        ];
        assert_eq!(compare("http", 1, &same).map(|c| c.len()), Ok(2));
        let other = [
            ("rmcp", answer(r#"{"result":{"a":1}}"#)),
            ("serialize", answer(r#"{"result":{"a":2}}"#)),
        ];
        assert!(compare("http", 1, &other).is_err());
        assert!(compare("http", 1, &same[..1]).is_err());
    }

    #[test]
    fn the_next_cursor_is_found_or_not() {
        assert_eq!(
            next_cursor(br#"{"result":{"nextCursor":"100","tools":[]}}"#),
            Some("100".into())
        );
        assert_eq!(next_cursor(br#"{"result":{"tools":[]}}"#), None);
    }
}
