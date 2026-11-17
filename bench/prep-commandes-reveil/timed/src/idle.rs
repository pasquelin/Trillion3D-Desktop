//! The entry point at rest, one form alone in this process: the server of
//! `prep-commandes-echo` on a socket of the Unix domain, its threads in the entry point's
//! class, `connections` clients connected (one round trip each, then idle); or, for T, one
//! thread that looks at a counter every poll interval. After a settling time, the CPU time of
//! the process over `seconds` (`getrusage`), and its threads (`ps -M`).
//!
//! Options: `--form <a|b|c|t> --connections <n> --seconds <s> --settle-seconds <s>
//! --scratch <folder> --endpoint-class <class> --poll-interval-us <µs> --max-connections <n>
//! --output <file>`.

use prep_commandes_echo::{Client, Config, Endpoint, Form, serve};
use prep_commandes_probe::{Args, Series, Usage, nanos, set_class, thread_count, write_output};
use serde_json::json;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static CLASS: OnceLock<String> = OnceLock::new();
static READY: AtomicBool = AtomicBool::new(false);
/// The counter T looks at; nothing writes it at rest.
static QUEUED: AtomicU64 = AtomicU64::new(0);

fn pose_class(role: &str) {
    if let Some(class) = CLASS.get()
        && let Err(e) = set_class(class)
    {
        eprintln!("endpoint thread {role}: {e}");
    }
}

fn note_ready(_: &Endpoint) {
    READY.store(true, Ordering::Release);
}

pub fn main(args: &Args) -> Result<(), String> {
    let form = args.text("form")?.to_owned();
    let connections: usize = args.number("connections")?;
    let seconds: u64 = args.number("seconds")?;
    let settle: u64 = args.number("settle-seconds")?;
    let class = args.text("endpoint-class")?.to_owned();
    let _ = CLASS.set(class.clone());
    let path = format!("{}/i{}.sock", args.text("scratch")?, std::process::id());
    if form == "t" {
        let interval = Duration::from_micros(args.number("poll-interval-us")?);
        thread::Builder::new()
            .name("endpoint-t".into())
            .spawn(move || {
                pose_class("poll");
                let mut last = 0;
                loop {
                    thread::sleep(interval);
                    let now = QUEUED.load(Ordering::Acquire);
                    if now != last {
                        last = now;
                    }
                }
            })
            .map_err(|e| format!("poll thread: {e}"))?;
    } else {
        let config = Config {
            form: Form::parse(&form)?,
            endpoint: Endpoint::Unix(path.clone().into()),
            max_connections: args.number("max-connections")?,
            max_frame_bytes: prep_commandes_echo::DEFAULT_MAX_FRAME_BYTES,
            read_buffer_bytes: prep_commandes_echo::DEFAULT_READ_BUFFER_BYTES,
            on_thread_start: pose_class,
            on_ready: note_ready,
        };
        thread::Builder::new()
            .name("endpoint".into())
            .spawn(move || serve(&config))
            .map_err(|e| format!("endpoint: {e}"))?;
        let start = Instant::now();
        while !READY.load(Ordering::Acquire) {
            if start.elapsed() > Duration::from_secs(5) {
                return Err("the endpoint never listened".into());
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
    let mut clients = Vec::new();
    if form != "t" {
        for k in 0..connections {
            let mut client = Client::connect(&Endpoint::Unix(path.clone().into()), 16)
                .map_err(|e| format!("client {k}: {e}"))?;
            client.set_message(8, k as u64);
            client
                .round_trip()
                .map_err(|e| format!("client {k}: {e}"))?;
            clients.push(client);
        }
    }
    thread::sleep(Duration::from_secs(settle));
    let before = Usage::now()?;
    let wall = Instant::now();
    thread::sleep(Duration::from_secs(seconds));
    let used = Usage::now()?.since(&before);
    let wall_ns = nanos(wall.elapsed());
    let threads = thread_count(std::process::id())?;
    drop(clients);
    let _ = std::fs::remove_file(&path);
    let cpu_ns = used.user_ns + used.system_ns;
    let series = Series::new(format!("rest/{form}/{connections}conn"))
        .info("form", json!(form))
        .info(
            "connections",
            json!(if form == "t" { 0 } else { connections }),
        )
        .info("endpoint_class", json!(class))
        .counter("cpu_ns", cpu_ns)
        .counter("user_ns", used.user_ns)
        .counter("system_ns", used.system_ns)
        .counter("wall_ns", wall_ns)
        .counter("voluntary_switches", used.voluntary_switches)
        .counter("involuntary_switches", used.involuntary_switches)
        .counter("threads_of_process", threads);
    write_output(
        args.text("output")?,
        &json!({
            "describe": prep_commandes_probe::describe(),
            "series": [series.to_json()],
        }),
    )
}
