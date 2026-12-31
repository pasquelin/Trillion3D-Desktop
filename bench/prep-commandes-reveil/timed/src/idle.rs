//! The entry point at rest, one form alone in this process: the server of
//! `prep-commandes-echo` on a socket of the Unix domain, its threads in the entry point's
//! class, `connections` clients connected (one round trip each, then idle); or, for T, one
//! thread that looks at a counter every poll interval. After a settling time, the CPU time of
//! the process over `seconds` (`getrusage`), and its threads (`ps -M`). One value of each per
//! run: the bench's command merges the runs into one sample each.
//!
//! Options: `--form <a|b|c|t> --connections <n> --seconds <s> --settle-seconds <s>
//! --scratch <folder> --endpoint-class <class> --poll-interval-us <µs> --max-connections <n>
//! --output <file>`.

use crate::fields;
use bench_runner::whole_nanos;
use prep_commandes_echo::{Client, Config, Endpoint, Form, serve};
use prep_commandes_probe::{Args, Series, Usage, set_class, thread_count};
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

static CLASS: OnceLock<String> = OnceLock::new();
/// The classes the threads of the form posed, by role, as `gdt-cpus` says it applied them; or
/// the first error. Written when a thread starts, never at rest.
static POSED: Mutex<Vec<Value>> = Mutex::new(Vec::new());
static CLASS_ERROR: OnceLock<String> = OnceLock::new();
static READY: AtomicBool = AtomicBool::new(false);
/// The counter T looks at; nothing writes it at rest.
static QUEUED: AtomicU64 = AtomicU64::new(0);

/// The size of the message of each client's round trip: the smallest a client sends.
const REST_MESSAGE_BYTES: usize = 8;
/// The longest wait for the server to listen: its start takes milliseconds; past this it is
/// taken as never listening.
const LISTEN_TIMEOUT: Duration = Duration::from_secs(5);
/// The pause between two looks at whether the server listens, outside the rest measured.
const LISTEN_LOOK: Duration = Duration::from_millis(1);

fn pose_class(role: &str) {
    let Some(class) = CLASS.get() else { return };
    match set_class(class) {
        Ok(applied) => POSED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(json!({ "role": role, "applied": applied })),
        Err(e) => {
            let _ = CLASS_ERROR.set(format!("endpoint thread {role}: {e}"));
        }
    }
}

/// The classes posed, sorted by role (then by what was applied): the threads start in an order
/// that changes from one run to the next, and the merge of the runs would take that for an
/// `info` that changes (`info_by_run`).
fn by_role(mut posed: Vec<Value>) -> Vec<Value> {
    posed.sort_by(|a, b| {
        a["role"]
            .as_str()
            .cmp(&b["role"].as_str())
            .then_with(|| a["applied"].to_string().cmp(&b["applied"].to_string()))
    });
    posed
}

fn note_ready(_: &Endpoint) {
    READY.store(true, Ordering::Release);
}

/// An error when a thread of the form could not pose its class, as a run fails then.
fn class_posed() -> Result<(), String> {
    CLASS_ERROR.get().map_or(Ok(()), |e| Err(e.clone()))
}

/// An error when the form's thread has ended: its own error, or that it ended.
fn still_serving(endpoint: &mut Option<JoinHandle<Result<(), String>>>) -> Result<(), String> {
    if endpoint.as_ref().is_some_and(JoinHandle::is_finished)
        && let Some(thread) = endpoint.take()
    {
        thread.join().map_err(|_| "the endpoint panicked")??;
        return Err("the endpoint ended".into());
    }
    Ok(())
}

pub fn main(args: &Args) -> Result<(), String> {
    let form = args.text(fields::FORM)?.to_owned();
    let connections: usize = args.value(fields::CONNECTIONS)?;
    let seconds: u64 = args.value(fields::SECONDS)?;
    let settle: u64 = args.value(fields::SETTLE_SECONDS)?;
    let class = args.text(fields::ENDPOINT_CLASS_OPTION)?.to_owned();
    let _ = CLASS.set(class.clone());
    let path = format!(
        "{}/i{}.sock",
        args.text(fields::SCRATCH)?,
        std::process::id()
    );
    let mut clients = Vec::new();
    let mut endpoint;
    if form == fields::T {
        let interval = Duration::from_micros(args.value(fields::POLL_INTERVAL_US)?);
        let thread = thread::Builder::new()
            .name("endpoint-t".into())
            .spawn(move || -> Result<(), String> {
                pose_class("poll");
                loop {
                    thread::sleep(interval);
                    black_box(QUEUED.load(Ordering::Acquire));
                }
            })
            .map_err(|e| format!("poll thread: {e}"))?;
        endpoint = Some(thread);
    } else {
        let config = Config {
            form: Form::parse(&form)?,
            endpoint: Endpoint::Unix(path.clone().into()),
            max_connections: args.value(fields::MAX_CONNECTIONS)?,
            max_frame_bytes: prep_commandes_echo::DEFAULT_MAX_FRAME_BYTES,
            read_buffer_bytes: prep_commandes_echo::DEFAULT_READ_BUFFER_BYTES,
            on_thread_start: pose_class,
            on_ready: note_ready,
        };
        let thread = thread::Builder::new()
            .name("endpoint".into())
            .spawn(move || serve(&config).map_err(|e| format!("serve: {e}")))
            .map_err(|e| format!("endpoint: {e}"))?;
        endpoint = Some(thread);
        let start = Instant::now();
        while !READY.load(Ordering::Acquire) {
            still_serving(&mut endpoint)?;
            if start.elapsed() > LISTEN_TIMEOUT {
                return Err("the endpoint never listened".into());
            }
            thread::sleep(LISTEN_LOOK);
        }
        for k in 0..connections {
            let mut client =
                Client::connect(&Endpoint::Unix(path.clone().into()), REST_MESSAGE_BYTES)
                    .map_err(|e| format!("client {k}: {e}"))?;
            client.set_message(REST_MESSAGE_BYTES, k as u64);
            client
                .round_trip()
                .map_err(|e| format!("client {k}: {e}"))?;
            clients.push(client);
        }
    }
    thread::sleep(Duration::from_secs(settle));
    class_posed()?;
    still_serving(&mut endpoint)?;
    let before = Usage::now()?;
    let wall = Instant::now();
    thread::sleep(Duration::from_secs(seconds));
    let used = Usage::now()?.since(&before);
    let wall_ns = whole_nanos(wall.elapsed());
    let threads = thread_count(std::process::id())?;
    still_serving(&mut endpoint)?;
    class_posed()?;
    drop(clients);
    let _ = std::fs::remove_file(&path);
    let cpu_ns = used.user_ns + used.system_ns;
    let posed = by_role(std::mem::take(
        &mut *POSED.lock().unwrap_or_else(PoisonError::into_inner),
    ));
    let series = Series::new(format!("rest/{form}/{connections}conn"))
        .info(fields::FORM, json!(form))
        .info(
            fields::CONNECTIONS,
            json!(if form == fields::T { 0 } else { connections }),
        )
        .info(fields::ENDPOINT_CLASS, json!(class))
        .info("classes_posed", Value::Array(posed))
        .samples(fields::CPU_NS, &[cpu_ns])
        .samples(fields::USER_NS, &[used.user_ns])
        .samples(fields::SYSTEM_NS, &[used.system_ns])
        .samples(fields::WALL_NS, &[wall_ns])
        .samples(fields::VOLUNTARY_SWITCHES, &[used.voluntary_switches])
        .samples(fields::INVOLUNTARY_SWITCHES, &[used.involuntary_switches])
        .samples(fields::THREADS_OF_PROCESS, &[threads]);
    bench_runner::write_json(
        std::path::Path::new(args.text(fields::OUTPUT)?),
        &json!({
            fields::DESCRIBE: prep_commandes_probe::describe(),
            fields::SERIES: [series.to_json()],
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two runs whose threads started in another order write the same classes.
    #[test]
    fn the_classes_posed_do_not_depend_on_the_order_of_the_threads() {
        let posed = |role: &str| json!({ "role": role, "applied": "economy" });
        let one = by_role(vec![
            posed("writer"),
            posed("reader"),
            posed("accept"),
            posed("reader"),
        ]);
        let other = by_role(vec![
            posed("reader"),
            posed("accept"),
            posed("reader"),
            posed("writer"),
        ]);
        assert_eq!(one, other);
        assert_eq!(one[0]["role"], "accept");
        assert_eq!(one[3]["role"], "writer");
    }
}
