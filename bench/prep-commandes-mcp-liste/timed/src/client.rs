//! The client of a run: it starts each server (a process of its own: `rmcp` or the witness, over
//! standard input and output or over HTTP), sends the requests one after the other, times each
//! round trip, reads the server's records, and checks that `rmcp` and the witness gave the same
//! answers.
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

use crate::catalog::{self, ECHO};
use prep_commandes_probe::{Args, Series, Spawned, nanos, write_output};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Instant;

const PROTOCOL: &str = "2026-07-28";
const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;

/// What a run measures.
pub struct Plan {
    output: String,
    scratch: String,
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
        let kinds = args.list("kinds")?;
        if let Some(k) = kinds
            .iter()
            .find(|k| !["page", "cursor", "full", "call"].contains(&k.as_str()))
        {
            return Err(format!("unknown kind '{k}'"));
        }
        Ok(Self {
            output: args.text("output")?.to_owned(),
            scratch: args.text("scratch")?.to_owned(),
            transports: args.list("transports")?,
            catalogues: args.numbers("tools")?,
            kinds,
            requests: args.number("requests")?,
            warmup: args.number("warmup")?,
            page_size: args.number::<u64>("page-size")?.max(1),
            seed: args.number("seed")?,
            ttl_ms: args.number("ttl-ms")?,
            arguments_bytes: args.number("arguments-bytes")?,
            run: args.number("run")?,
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
            let mut modes = vec!["rmcp", "bytes"];
            modes.rotate_left(self.run % 2);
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
        write_output(
            &self.output,
            &json!({
                "describe": prep_commandes_probe::describe(),
                "answers_compared": checks,
                "series": series.iter().map(Series::to_json).collect::<Vec<_>>(),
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
    /// (`full`). Also the first timed answer of each kind, for the comparison of the modes.
    fn group(&self, transport: &str, tools: u64, mode: &str) -> Result<Measured, String> {
        let paged: Vec<String> = self
            .kinds
            .iter()
            .filter(|k| *k != "full")
            .cloned()
            .collect();
        let mut series = Vec::new();
        let mut first = Vec::new();
        let whole = tools + 1;
        let servers: Vec<(u64, Vec<String>)> = [
            (self.page_size, paged),
            (
                whole,
                self.kinds
                    .iter()
                    .filter(|k| *k == "full")
                    .cloned()
                    .collect(),
            ),
        ]
        .into_iter()
        .filter(|(_, kinds)| !kinds.is_empty())
        .collect();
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
                let mut s = Series::new(format!("{transport}/{mode}/{tools}/{kind}"))
                    .info("transport", json!(transport))
                    .info("mode", json!(mode))
                    .info("tools", json!(tools))
                    .info("kind", json!(kind))
                    .info("page_size", json!(page.min(whole)))
                    .info("requests_per_sample", json!(measured.per_sample));
                let count = measured.requests;
                let mine = records.get(at..at + count).ok_or_else(|| {
                    format!(
                        "{transport}/{mode}/{tools}/{kind}: {} records, {} wanted",
                        records.len(),
                        at + count
                    )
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
                    .samples("round_trip_ns", &measured.round_trips)
                    .samples("response_bytes", &measured.response_bytes);
                for (key, name) in [
                    ("server_ns", "server_ns"),
                    ("bytes_out", "server_bytes_out"),
                    ("allocations", "server_allocations"),
                    ("bytes_allocated", "server_bytes_allocated"),
                ] {
                    if let Some(values) = summed(key) {
                        s = s.samples(name, &values);
                    }
                }
                series.push(s.counter("requests", count as u64));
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
    /// through the catalogue for `cursor`.
    fn kind(
        &self,
        link: &mut Link,
        kind: &str,
        page: u64,
        whole: u64,
        first: &mut Answers,
    ) -> Result<Timed, String> {
        let per_sample = if kind == "cursor" {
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
        for n in 0..self.warmup + self.requests {
            let (mut sum_ns, mut sum_bytes) = (0u64, 0u64);
            let mut cursor: Option<String> = None;
            for p in 0..per_sample {
                let id = link.next_id();
                let (method, name, body) = match kind {
                    "call" => (
                        "tools/call",
                        Some(ECHO),
                        format!(
                            r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{ECHO}","arguments":{arguments},{META}}}}}"#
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
                                r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/list","params":{{{at}{META}}}}}"#
                            ),
                        )
                    }
                };
                link.prepare(method, name, body.as_bytes());
                let start = Instant::now();
                let total = link.exchange()?;
                sum_ns += nanos(start.elapsed());
                sum_bytes += total;
                timed.requests += 1;
                let answer = link.answer();
                if find(answer, b"\"error\"") {
                    return Err(format!(
                        "{kind}: the server answered an error: {}",
                        String::from_utf8_lossy(&answer[..answer.len().min(400)])
                    ));
                }
                if n == self.warmup && p == 0 {
                    first.push((kind.to_owned(), answer.to_vec()));
                }
                cursor = next_cursor(answer);
                if kind == "cursor" && (cursor.is_none() != (p + 1 == per_sample)) {
                    return Err(format!(
                        "cursor: the pages did not end after {per_sample} requests"
                    ));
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

/// The first timed answer of each kind of a group, by kind.
type Answers = Vec<(String, Vec<u8>)>;

/// The series of a group, and its first answers.
type Measured = (Vec<Series>, Answers);

struct Timed {
    round_trips: Vec<u64>,
    response_bytes: Vec<u64>,
    requests: usize,
    per_sample: usize,
}

fn find(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// The cursor of the next page an answer gives, if any.
fn next_cursor(answer: &[u8]) -> Option<String> {
    let key = b"\"nextCursor\":\"";
    let at = answer.windows(key.len()).position(|w| w == key)? + key.len();
    let end = answer[at..].iter().position(|b| *b == b'"')?;
    String::from_utf8(answer[at..at + end].to_vec()).ok()
}

/// The answers of `rmcp` and of the witness compared, kind by kind: their `result` must be the
/// same JSON value.
fn compare(transport: &str, tools: u64, answers: &[(&str, Answers)]) -> Result<Vec<Value>, String> {
    let [(_, a), (_, b)] = answers else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (kind, answer) in a {
        let Some((_, other)) = b.iter().find(|(k, _)| k == kind) else {
            continue;
        };
        let parse = |bytes: &[u8]| -> Value {
            serde_json::from_slice::<Value>(bytes).map_or(Value::Null, |v| v["result"].clone())
        };
        let same = parse(answer) == parse(other) && parse(answer) != Value::Null;
        if !same {
            return Err(format!(
                "{transport}/{tools}/{kind}: rmcp and the witness gave different answers"
            ));
        }
        out.push(
            json!({ "transport": transport, "tools": tools, "kind": kind, "same_result": same }),
        );
    }
    Ok(out)
}

/// The connection to a server.
enum Link {
    Stdio {
        child: Child,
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
        received: Vec<u8>,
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
            "stdio" => {
                let stats = format!(
                    "{}/stats-{}-{mode}-{tools}-{page}.json",
                    plan.scratch,
                    std::process::id()
                );
                args[0] = "serve-stdio".into();
                args.extend(["--stats".into(), stats.clone()]);
                let program = std::env::current_exe().map_err(|e| e.to_string())?;
                let mut child = Command::new(program)
                    .args(&args)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .map_err(|e| format!("serve-stdio: {e}"))?;
                let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
                    return Err("serve-stdio: no pipes".into());
                };
                Ok(Self::Stdio {
                    child,
                    input: Some(input),
                    output: BufReader::new(output),
                    stats,
                    request: Vec::new(),
                    answer: Vec::new(),
                    id: 0,
                })
            }
            "http" => {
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
                    received: Vec::new(),
                    body: 0..0,
                    id: 0,
                })
            }
            other => Err(format!("unknown transport '{other}'")),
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
                received,
                body,
                ..
            } => {
                stream.write_all(request).map_err(|e| e.to_string())?;
                *body = read_response(stream, received)?;
                Ok(received.len() as u64)
            }
        }
    }

    /// The body of the last answer.
    fn answer(&self) -> &[u8] {
        match self {
            Self::Stdio { answer, .. } => answer.strip_suffix(b"\n").unwrap_or(answer),
            Self::Http { received, body, .. } => &received[body.clone()],
        }
    }

    /// The server's records, in the order of the requests; the server is ended after.
    fn records(&mut self) -> Result<Value, String> {
        match self {
            Self::Stdio {
                child,
                input,
                stats,
                ..
            } => {
                drop(input.take());
                let status = child.wait().map_err(|e| e.to_string())?;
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
                received,
                body,
                ..
            } => {
                let get = format!("GET /stats HTTP/1.1\r\nHost: {host}\r\n\r\n");
                stream
                    .write_all(get.as_bytes())
                    .map_err(|e| e.to_string())?;
                *body = read_response(stream, received)?;
                serde_json::from_slice(&received[body.clone()]).map_err(|e| e.to_string())
            }
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        if let Self::Stdio { child, input, .. } = self {
            drop(input.take());
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Reads one HTTP/1.1 answer into `received` (its length given, or in chunks); the range of
/// its body, its chunks put end to end.
fn read_response(
    stream: &mut TcpStream,
    received: &mut Vec<u8>,
) -> Result<std::ops::Range<usize>, String> {
    received.clear();
    let mut chunk = [0u8; 64 * 1024];
    let head_end = loop {
        if let Some(at) = received.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        let n = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("the server closed the connection".into());
        }
        received.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&received[..head_end]).to_ascii_lowercase();
    if !head.starts_with("http/1.1 200") {
        return Err(format!("answer: {}", head.lines().next().unwrap_or("")));
    }
    let length = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok());
    match length {
        Some(length) => {
            while received.len() < head_end + length {
                let n = stream.read(&mut chunk).map_err(|e| e.to_string())?;
                if n == 0 {
                    return Err("the answer was cut".into());
                }
                received.extend_from_slice(&chunk[..n]);
            }
            Ok(head_end..head_end + length)
        }
        None if head.contains("transfer-encoding: chunked") => {
            // Chunks: the data of each moved in place, after the head.
            let mut read_at = head_end;
            let mut write_at = head_end;
            loop {
                let line_end = loop {
                    if let Some(p) = received[read_at..].windows(2).position(|w| w == b"\r\n") {
                        break read_at + p;
                    }
                    let n = stream.read(&mut chunk).map_err(|e| e.to_string())?;
                    if n == 0 {
                        return Err("the answer was cut".into());
                    }
                    received.extend_from_slice(&chunk[..n]);
                };
                let size_text = String::from_utf8_lossy(&received[read_at..line_end]).to_string();
                let size =
                    usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
                        .map_err(|_| format!("a chunk size '{size_text}'"))?;
                let data_at = line_end + 2;
                while received.len() < data_at + size + 2 {
                    let n = stream.read(&mut chunk).map_err(|e| e.to_string())?;
                    if n == 0 {
                        return Err("the answer was cut".into());
                    }
                    received.extend_from_slice(&chunk[..n]);
                }
                received.copy_within(data_at..data_at + size, write_at);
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
    fn the_next_cursor_is_found_or_not() {
        assert_eq!(
            next_cursor(br#"{"result":{"nextCursor":"100","tools":[]}}"#),
            Some("100".into())
        );
        assert_eq!(next_cursor(br#"{"result":{"tools":[]}}"#), None);
    }
}
