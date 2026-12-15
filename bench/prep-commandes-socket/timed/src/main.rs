//! The measured program of `prep-commandes-socket`. Its modes:
//!
//! - `describe`: what the build is (level, debug assertions), as JSON;
//! - `server --form <a|b|c> --endpoint <e> --max-connections <n> --class <class>`: the
//!   host-side echo server of `prep-commandes-echo`, each of its threads in `class` first;
//! - `relay --listen <e> --to <e> --class <class>`: the relay of the `t3dd` tool, `tokio`
//!   `current_thread`, one connection to the host per client;
//! - `run --output <file> …` (options in [`Plan::read`]): starts the servers and relays, times
//!   the round trips of the blocking client, and writes the series.
//!
//! A round trip is timed from just before the client writes the message to just after it has
//! read the whole answer (its length checked); nothing else runs between two timed round trips.
//! The answers are compared byte for byte outside them, on the same connection: those of the
//! warm-up, and those of the round trips checked after the timed ones.

mod fields;
mod relay;
mod resources;

use bench_runner::whole_nanos;
use prep_commandes_echo::{
    Client, Config, Endpoint, Form, REPORT_POLL_WAKES, REPORT_USAGE_VALUES, REPORT_VALUES,
    announce, serve,
};
use prep_commandes_probe::{Args, Load, Series, Spawned, Usage, set_class};
use serde_json::json;
use std::process::ExitCode;
use std::sync::{Barrier, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

fn main() -> ExitCode {
    bench_runner::program_exit(env!("CARGO_PKG_NAME"), run_mode())
}

fn run_mode() -> Result<(), String> {
    let args = Args::parse(std::env::args().skip(1))?;
    match args.mode() {
        fields::DESCRIBE => prep_commandes_probe::print_description(),
        "server" => server(&args),
        "relay" => relay::main(&args),
        fields::RUN => Plan::read(&args)?.run(),
        other => Err(bench_runner::unknown("mode", other)),
    }
}

/// The class every thread of the server poses first.
static SERVER_CLASS: OnceLock<String> = OnceLock::new();

fn pose_server_class(role: &str) {
    if let Some(class) = SERVER_CLASS.get()
        && let Err(e) = set_class(class)
    {
        eprintln!("server thread {role}: {e}");
    }
}

fn server(args: &Args) -> Result<(), String> {
    let class = args.text("class")?.to_owned();
    if !prep_commandes_probe::is_class(&class) {
        return Err(bench_runner::unknown("class", &class));
    }
    let _ = SERVER_CLASS.set(class);
    let config = Config {
        form: Form::parse(args.text(fields::FORM)?)?,
        endpoint: Endpoint::parse(args.text("endpoint")?)?,
        max_connections: args.value(fields::MAX_CONNECTIONS)?,
        max_frame_bytes: args.value(fields::MAX_FRAME_BYTES)?,
        read_buffer_bytes: args.value(fields::READ_BUFFER_BYTES)?,
        on_thread_start: pose_server_class,
        on_ready: announce,
    };
    serve(&config).map_err(|e| format!("server: {e}"))
}

/// The round trips of a series, and its counters.
type Measured = (Vec<u64>, Vec<(&'static str, u64)>);

/// Where run `run` of `runs` starts a list of `len` items: the starts spread evenly over the
/// list (0, 6, 12 for 18 series and three runs), so that the items open the runs in turn and a
/// drift of the machine falls on every one.
fn start_of_run(len: usize, run: usize, runs: usize) -> usize {
    if len == 0 {
        return 0;
    }
    run * len / runs.max(1) % len
}

/// The items in the order of run `run` of `runs`, from [`start_of_run`] round to the start.
fn in_turn<T>(items: &[T], run: usize, runs: usize) -> impl Iterator<Item = &T> {
    let start = start_of_run(items.len(), run, runs);
    items[start..].iter().chain(&items[..start])
}

/// What a run measures, read from its command line.
struct Plan {
    output: String,
    scratch: String,
    forms: Vec<String>,
    transports: Vec<String>,
    sizes: Vec<usize>,
    round_trips: u64,
    warmup: u64,
    clients: Vec<usize>,
    hops: Vec<u64>,
    saturated_sizes: Vec<usize>,
    saturated_round_trips: u64,
    load_threads: usize,
    server_class: String,
    relay_class: String,
    max_connections: usize,
    max_frame_bytes: usize,
    read_buffer_bytes: usize,
    checked_round_trips: u64,
    seed: u64,
    run: usize,
    runs: usize,
    connect_tries: u64,
    connect_pause: Duration,
}

/// One series: what it is, and how many round trips each client times.
struct Case {
    saturated: bool,
    hops: u64,
    clients: usize,
    size: usize,
    round_trips: u64,
}

impl Case {
    fn id(&self, form: &str, transport: &str) -> String {
        format!(
            "{}/{form}/{transport}/{}hop/{}c/{}",
            if self.saturated {
                fields::SATURATED
            } else {
                fields::IDLE
            },
            self.hops,
            self.clients,
            self.size
        )
    }
}

impl Plan {
    fn read(args: &Args) -> Result<Self, String> {
        Ok(Self {
            output: args.text(fields::OUTPUT)?.to_owned(),
            scratch: args.text(fields::SCRATCH)?.to_owned(),
            forms: args.list(fields::FORMS)?,
            transports: args.list(fields::TRANSPORTS)?,
            sizes: args.values(fields::SIZES)?,
            round_trips: args.value(fields::ROUND_TRIPS_OPTION)?,
            warmup: args.value(fields::WARMUP)?,
            clients: args.values(fields::CLIENTS)?,
            hops: args.values(fields::HOPS)?,
            saturated_sizes: args.values(fields::SATURATED_SIZES)?,
            saturated_round_trips: args.value(fields::SATURATED_ROUND_TRIPS)?,
            load_threads: args.value(fields::LOAD_THREADS_OPTION)?,
            server_class: args.text(fields::SERVER_CLASS)?.to_owned(),
            relay_class: args.text(fields::RELAY_CLASS)?.to_owned(),
            max_connections: args.value(fields::MAX_CONNECTIONS)?,
            max_frame_bytes: args.value(fields::MAX_FRAME_BYTES)?,
            read_buffer_bytes: args.value(fields::READ_BUFFER_BYTES)?,
            checked_round_trips: args.value::<u64>(fields::CHECKED_ROUND_TRIPS)?.max(1),
            seed: args.value(fields::SEED)?,
            run: args.value(fields::RUN)?,
            runs: args.value(fields::RUNS)?,
            connect_tries: args.value(fields::CONNECT_TRIES)?,
            connect_pause: Duration::from_millis(args.value(fields::CONNECT_PAUSE_MS)?),
        })
    }

    fn cases(&self) -> Vec<Case> {
        let mut cases = Vec::new();
        for &size in &self.sizes {
            for &clients in &self.clients {
                for &hops in &self.hops {
                    cases.push(Case {
                        saturated: false,
                        hops,
                        clients,
                        size,
                        round_trips: self.round_trips,
                    });
                }
            }
        }
        for &size in &self.saturated_sizes {
            cases.push(Case {
                saturated: true,
                hops: 1,
                clients: 1,
                size,
                round_trips: self.saturated_round_trips,
            });
        }
        cases
    }

    /// The groups of this run in their order: the forms in turn from one run to the next
    /// (A B C, B C A, C A B for three runs), and the transports in turn within each form.
    fn groups(&self) -> Vec<(&str, &str)> {
        in_turn(&self.forms, self.run, self.runs)
            .flat_map(|form| {
                in_turn(&self.transports, self.run, self.runs)
                    .map(move |transport| (form.as_str(), transport.as_str()))
            })
            .collect()
    }

    fn run(&self) -> Result<(), String> {
        let groups = self.groups();
        let mut series = Vec::new();
        let mut log = Vec::new();
        for (form, transport) in groups {
            let started = Instant::now();
            series.extend(self.group(form, transport)?);
            log.push(json!({ fields::FORM: form, fields::TRANSPORT: transport,
                             "seconds": started.elapsed().as_secs_f64() }));
        }
        bench_runner::write_json(
            std::path::Path::new(&self.output),
            &json!({
                fields::DESCRIBE: prep_commandes_probe::describe(),
                "groups": log,
                fields::SERIES: series.iter().map(Series::to_json).collect::<Vec<_>>(),
            }),
        )
    }

    /// The file of the Unix domain socket `name`, in the folder of the run.
    fn socket_path(&self, name: &str) -> String {
        format!("{}/{name}.sock", self.scratch)
    }

    /// Where a server or a relay listens.
    fn endpoint(&self, transport: &str, name: &str) -> Result<String, String> {
        match transport {
            fields::UNIX => Ok(format!("unix:{}", self.socket_path(name))),
            fields::TCP => Ok("tcp:127.0.0.1:0".to_owned()),
            other => Err(bench_runner::unknown(fields::TRANSPORT, other)),
        }
    }

    /// Every series of one form on one transport: its server started once, its relay too.
    fn group(&self, form: &str, transport: &str) -> Result<Vec<Series>, String> {
        let pid = std::process::id();
        let (host_name, relay_name) = (format!("h{pid}{form}"), format!("r{pid}{form}"));
        let server = Spawned::start(&[
            "server".into(),
            "--form".into(),
            form.into(),
            "--endpoint".into(),
            self.endpoint(transport, &host_name)?,
            "--max-connections".into(),
            self.max_connections.to_string(),
            "--max-frame-bytes".into(),
            self.max_frame_bytes.to_string(),
            "--read-buffer-bytes".into(),
            self.read_buffer_bytes.to_string(),
            "--class".into(),
            self.server_class.clone(),
        ])?;
        let host = Endpoint::parse(&server.ready)?;
        let relay = if self.hops.contains(&2) {
            Some(Spawned::start(&[
                "relay".into(),
                "--listen".into(),
                self.endpoint(transport, &relay_name)?,
                "--to".into(),
                server.ready.clone(),
                "--class".into(),
                self.relay_class.clone(),
            ])?)
        } else {
            None
        };
        let relayed = relay
            .as_ref()
            .map(|r| Endpoint::parse(&r.ready))
            .transpose()?;
        let cases = self.cases();
        let mut out = Vec::new();
        for case in in_turn(&cases, self.run, self.runs) {
            let target = if case.hops == 2 {
                relayed.as_ref().ok_or("no relay")?
            } else {
                &host
            };
            let load = if case.saturated {
                Some(Load::start(self.load_threads)?)
            } else {
                None
            };
            let measured = self.series(case, target);
            if let Some(load) = load {
                load.stop()?;
            }
            let (samples, counters) = measured?;
            let mut series = Series::new(case.id(form, transport))
                .info(fields::FORM, json!(form))
                .info(fields::TRANSPORT, json!(transport))
                .info(fields::HOPS, json!(case.hops))
                .info(fields::CLIENTS, json!(case.clients))
                .info(fields::BYTES, json!(case.size))
                .info(fields::SATURATED, json!(case.saturated))
                .info(
                    fields::LOAD_THREADS,
                    json!(if case.saturated { self.load_threads } else { 0 }),
                )
                .samples(fields::ROUND_TRIP_NS, &samples);
            for (name, value) in counters {
                series = series.counter(name, value);
            }
            out.push(series);
        }
        drop(relay);
        drop(server);
        // The processes are gone; their socket files stay until removed.
        for name in [&host_name, &relay_name] {
            let _ = std::fs::remove_file(self.socket_path(name));
        }
        Ok(out)
    }

    /// Connects to `endpoint`, retrying while the server still counts a connection just
    /// closed: a first round trip of one byte proves the connection is served.
    fn connect(&self, endpoint: &Endpoint, largest: usize) -> Result<Client, String> {
        let mut last = String::new();
        for _ in 0..self.connect_tries.max(1) {
            match Client::connect(endpoint, largest) {
                Ok(mut client) => {
                    client.set_message(1, 1);
                    match client.round_trip() {
                        Ok(()) => return Ok(client),
                        Err(e) => last = e.to_string(),
                    }
                }
                Err(e) => last = e.to_string(),
            }
            thread::sleep(self.connect_pause);
        }
        Err(format!("{endpoint}: {last}"))
    }

    /// The round trips of one series, every client together; and the counters: round trips,
    /// answers that differ, the host's resources over the timed round trips and the wakes of
    /// its wait for events when its form counts them (read by the first client, through its own
    /// connection, between barriers that every client passes).
    fn series(&self, case: &Case, target: &Endpoint) -> Result<Measured, String> {
        let mut clients = Vec::with_capacity(case.clients);
        for k in 0..case.clients {
            let mut client = self.connect(target, case.size)?;
            client.set_message(case.size, self.seed ^ (k as u64 + 1));
            clients.push(client);
        }
        let barrier = Barrier::new(case.clients);
        let (warmup, timed, checked) = (self.warmup, case.round_trips, self.checked_round_trips);
        let outcomes: Vec<_> = thread::scope(|scope| {
            let workers: Vec<_> = clients
                .into_iter()
                .enumerate()
                .map(|(k, mut client)| {
                    let barrier = &barrier;
                    scope.spawn(move || {
                        // Every client passes the four barriers, even after an error: none
                        // waits for a client that left.
                        let mut samples = Vec::with_capacity(timed as usize);
                        let mut checks = Checks::default();
                        let mut failed =
                            compared_round_trips(&mut client, warmup, &mut checks).err();
                        barrier.wait();
                        let mut before = None;
                        if k == 0 && failed.is_none() {
                            match client.report() {
                                Ok(b) => before = Some(b),
                                Err(e) => failed = Some(e.to_string()),
                            }
                        }
                        barrier.wait();
                        // The timed round trips alone: nothing between two of them but the
                        // clock, every answer's length still checked by the round trip.
                        if failed.is_none() {
                            for _ in 0..timed {
                                let start = Instant::now();
                                if let Err(e) = client.round_trip() {
                                    failed = Some(e.to_string());
                                    break;
                                }
                                samples.push(whole_nanos(start.elapsed()));
                            }
                        }
                        barrier.wait();
                        let mut used = None;
                        if let Some(before) = before.filter(|_| failed.is_none()) {
                            match client.report() {
                                Ok(after) => used = Some(host_use(&before, &after)),
                                Err(e) => failed = Some(e.to_string()),
                            }
                        }
                        // The host's resources are read before any client closes its
                        // connection: a closing wakes the server too.
                        barrier.wait();
                        // After the second report, every client at once on the same
                        // connection, under the same load: round trips each compared.
                        if failed.is_none() {
                            failed = compared_round_trips(&mut client, checked, &mut checks).err();
                        }
                        if let Some(e) = failed {
                            return Err(e);
                        }
                        Ok::<_, String>((samples, checks, used))
                    })
                })
                .collect();
            workers.into_iter().map(|w| w.join()).collect()
        });
        let mut samples = Vec::with_capacity(case.clients * timed as usize);
        let mut checks = Checks::default();
        let (mut used, mut poll_wakes) = (Usage::default(), None);
        for outcome in outcomes {
            let (s, c, u) = outcome.map_err(|_| "a client panicked")??;
            samples.extend(s);
            checks.compared += c.compared;
            checks.differing += c.differing;
            if let Some((u, wakes)) = u {
                (used, poll_wakes) = (u, wakes);
            }
        }
        let mut counters = vec![
            (fields::ROUND_TRIPS, case.clients as u64 * timed),
            (fields::ANSWERS_COMPARED, checks.compared),
            (fields::ANSWERS_DIFFERING, checks.differing),
        ];
        counters.extend(host_counters(&used, poll_wakes));
        Ok((samples, counters))
    }
}

/// The answers a client compared with its message, byte for byte, and those that differed.
#[derive(Default)]
struct Checks {
    compared: u64,
    differing: u64,
}

/// `count` round trips, untimed, each answer compared with the message: the warm-up before
/// the timed round trips, and the round trips checked after them. The first error is given.
fn compared_round_trips(
    client: &mut Client,
    count: u64,
    checks: &mut Checks,
) -> Result<(), String> {
    for _ in 0..count {
        client.round_trip().map_err(|e| e.to_string())?;
        checks.compared += 1;
        checks.differing += u64::from(!client.answer_matches());
    }
    Ok(())
}

/// The counters of the host's resources over the timed round trips: the host's process alone,
/// at one hop as at two (a report through the relay reaches the host, the relay's process is
/// not counted), hence their names.
fn host_counters(used: &Usage, poll_wakes: Option<u64>) -> Vec<(&'static str, u64)> {
    let mut counters = vec![
        (resources::USER_NS, used.user_ns),
        (resources::SYSTEM_NS, used.system_ns),
        (resources::VOLUNTARY_SWITCHES, used.voluntary_switches),
        (resources::INVOLUNTARY_SWITCHES, used.involuntary_switches),
    ];
    if let Some(wakes) = poll_wakes {
        counters.push((resources::POLL_WAKES, wakes));
    }
    counters
}

/// What the host used between two reports: its resources, and the wakes of its wait for
/// events when its form counts them (form B).
fn host_use(before: &[u64; REPORT_VALUES], after: &[u64; REPORT_VALUES]) -> (Usage, Option<u64>) {
    let usage = |r: &[u64; REPORT_VALUES]| {
        let values: [u64; REPORT_USAGE_VALUES] = std::array::from_fn(|k| r[k]);
        Usage::from_array(values)
    };
    let (first, second) = (before[REPORT_POLL_WAKES], after[REPORT_POLL_WAKES]);
    let counted = first != u64::MAX && second != u64::MAX;
    // Each report counts the wake that read it: the first one's is before the timed round
    // trips, the second one's after them, and is taken off. When the second report is read in
    // the same wake as the last round trip (the client sent it before the server waited
    // again), that wake was one of the round trips': one is then missed, never more.
    let wakes = counted.then(|| second.saturating_sub(first).saturating_sub(1));
    (usage(after).since(&usage(before)), wakes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_are_named_by_what_they_measure() {
        let case = Case {
            saturated: true,
            hops: 1,
            clients: 4,
            size: 256,
            round_trips: 1,
        };
        assert_eq!(case.id("a", "unix"), "saturated/a/unix/1hop/4c/256");
    }

    /// A plan read from the command line of the tests, each `(option, value)` of `changed` in
    /// place of the value written.
    fn plan_with(changed: &[(&str, &str)]) -> Result<Plan, String> {
        let mut words: Vec<String> = WORDS.iter().map(|w| (*w).to_owned()).collect();
        for (option, value) in changed {
            if let Some(at) = words.iter().position(|w| w == option) {
                words[at + 1] = (*value).to_owned();
            }
        }
        Args::parse(words).and_then(|a| Plan::read(&a))
    }

    #[test]
    fn a_plan_lists_its_cases() {
        let plan = plan_with(&[]);
        assert!(plan.is_ok());
        let Ok(plan) = plan else { return };
        let cases = plan.cases();
        assert_eq!(cases.len(), 2 * 2 * 2 + 1);
        assert!(
            cases
                .last()
                .is_some_and(|c| c.saturated && c.round_trips == 5)
        );
    }

    /// The timed round trips are never compared: the answers compared are those of the
    /// warm-up and of the round trips checked after the timed ones, for every client.
    #[test]
    fn the_answers_are_compared_outside_the_timed_round_trips() {
        let plan = plan_with(&[
            ("--warmup", "3"),
            ("--checked-round-trips", "4"),
            ("--connect-tries", "500"),
        ]);
        assert!(plan.is_ok());
        let Ok(plan) = plan else { return };
        let path =
            std::env::temp_dir().join(format!("t3dd-socket-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let endpoint = Endpoint::Unix(path.clone());
        let config = Config {
            form: Form::A,
            endpoint: endpoint.clone(),
            max_connections: 4,
            max_frame_bytes: 1 << 20,
            read_buffer_bytes: 16,
            on_thread_start: |_| {},
            on_ready: |_| {},
        };
        thread::spawn(move || serve(&config));
        let case = Case {
            saturated: false,
            hops: 1,
            clients: 2,
            size: 256,
            round_trips: 5,
        };
        let measured = plan.series(&case, &endpoint);
        let _ = std::fs::remove_file(&path);
        assert!(measured.is_ok(), "{:?}", measured.err());
        let Ok((samples, counters)) = measured else {
            return;
        };
        let counter = |name: &str| counters.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        assert_eq!(samples.len(), 2 * 5);
        assert_eq!(counter("round_trips"), Some(2 * 5));
        assert_eq!(counter("answers_compared"), Some(2 * (3 + 4)));
        assert_eq!(counter("answers_differing"), Some(0));
    }

    /// The command line of the tests.
    const WORDS: &[&str] = &[
        "run",
        bench_runner::OUTPUT_OPTION,
        "o",
        "--scratch",
        "/tmp",
        "--forms",
        "a",
        "--transports",
        "unix",
        "--sizes",
        "256,4096",
        "--round-trips",
        "10",
        "--warmup",
        "1",
        "--clients",
        "1,4",
        "--hops",
        "1,2",
        "--saturated-sizes",
        "256",
        "--saturated-round-trips",
        "5",
        "--load-threads",
        "2",
        "--server-class",
        "economy",
        "--relay-class",
        "unset",
        "--max-connections",
        "4",
        "--max-frame-bytes",
        "100",
        "--read-buffer-bytes",
        "16",
        "--checked-round-trips",
        "1",
        "--seed",
        "1",
        "--run",
        "0",
        "--runs",
        "3",
        "--connect-tries",
        "3",
        "--connect-pause-ms",
        "2",
    ];

    /// Each form opens one run in three, and the series start at places spread over the list.
    #[test]
    fn the_runs_turn_the_forms_the_transports_and_the_series() {
        let forms = ["a", "b", "c"];
        let firsts: Vec<_> = (0..3)
            .filter_map(|run| in_turn(&forms, run, 3).next().copied())
            .collect();
        assert_eq!(firsts, ["a", "b", "c"]);
        assert_eq!(
            in_turn(&forms, 2, 3).copied().collect::<Vec<_>>(),
            ["c", "a", "b"]
        );
        let starts: Vec<_> = (0..3).map(|run| start_of_run(18, run, 3)).collect();
        assert_eq!(starts, [0, 6, 12]);
        assert_eq!(start_of_run(0, 1, 3), 0);
        assert_eq!(in_turn::<u8>(&[], 1, 3).count(), 0);
    }

    #[test]
    fn the_wakes_are_read_only_where_counted() {
        let before = [1, 1, 1, 1, 10];
        let after = [3, 4, 5, 6, 25];
        let (used, wakes) = host_use(&before, &after);
        assert_eq!(used, Usage::from_array([2, 3, 4, 5]));
        // 15 between the two reports, the wake of the second among them.
        assert_eq!(wakes, Some(14));
        assert_eq!(host_use(&before, &[0, 0, 0, 0, 10]).1, Some(0));
        let (_, none) = host_use(&[0, 0, 0, 0, u64::MAX], &[1, 1, 1, 1, u64::MAX]);
        assert_eq!(none, None);
    }

    /// The resources read are the host's alone, at one hop as at two: their counters say so,
    /// and none is named for a server that would hold the relay.
    #[test]
    fn the_resources_are_named_for_the_host() {
        let counters = host_counters(&Usage::from_array([1, 2, 3, 4]), Some(5));
        let names: Vec<&str> = counters.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            [
                "host_user_ns",
                "host_system_ns",
                "host_voluntary_switches",
                "host_involuntary_switches",
                "host_poll_wakes"
            ]
        );
        assert_eq!(host_counters(&Usage::default(), None).len(), 4);
    }
}
