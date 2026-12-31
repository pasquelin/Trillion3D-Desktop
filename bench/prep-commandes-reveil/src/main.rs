//! The command of the preparatory bench `prep-commandes-reveil`: how the frame thread wakes the
//! thread of the host's entry point, for each form (README.md of the bench; demand: bench 1 of
//! `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`).
//!
//! From the root of the repository, **from a terminal in the foreground** (README.md, « Pièges
//! connus »):
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-commandes-reveil/Cargo.toml --target-dir target/bench/prep-commandes-reveil -- [--trial] [--output <file>]
//! ```
//!
//! The machine side is `bench-runner`'s. This command builds the measured program twice (timed;
//! with the counting allocator), runs the timed build several times (candidates and loads in
//! turn); runs again, receiver in the control class, the series of a candidate whose latency
//! does not hold (idle cores; saturated cores when asked; every series when asked), each in
//! turn with a replay of the same series in the entry point's class, launch by launch; runs the
//! counting build once, then each form at rest; merges, and reads the demand's rules.
//! `T3DD_PREP_REVEIL_SERIES` chooses which of these series run; a choice other than the default
//! names the result after it.
//!
//! Settings, besides those of `bench-runner`:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_PREP_REVEIL_SERIES` | `paced,contention,control,counting,rest` | series run: paced wakes, contention, control on idle cores, control on saturated cores (`control-saturated`), allocations counted, forms at rest |
//! | `T3DD_PREP_REVEIL_CANDIDATES` | `A1,B1,C1,C2,C3,T` | candidates of the demand |
//! | `T3DD_PREP_REVEIL_RATES` | `60,120,1000` | wakes per second |
//! | `T3DD_PREP_REVEIL_WAKES` | 10000 | timed wakes per candidate, rate and load, over all the runs |
//! | `T3DD_PREP_REVEIL_WARMUP` | 100 | wakes before each series of each run, not timed |
//! | `T3DD_PREP_REVEIL_LOADS` | `idle,saturated` | idle cores; every logical core under a load thread |
//! | `T3DD_PREP_REVEIL_LOAD_THREADS` | `auto` | load threads; `auto`: the logical cores |
//! | `T3DD_PREP_REVEIL_WAKER_CLASS` | `critical` | class of the waker (the frame thread, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) |
//! | `T3DD_PREP_REVEIL_ENDPOINT_CLASS` | `economy` | class of the entry point's threads (`link.thread_class`) |
//! | `T3DD_PREP_REVEIL_CONTROL_CLASS` | `standard` | class of the receiver in the control series |
//! | `T3DD_PREP_REVEIL_CONTROL_WHEN` | `missed` | `missed`: a control series where the latency does not hold; `always`: at every rate, for every candidate but T |
//! | `T3DD_PREP_REVEIL_CONTENTION_THREADS` | 8 | wakers at once, in the contention series of the timed build and of the counting build; 0 is refused while `contention` or `counting` is in the series: the counting build counts the allocations under contention too |
//! | `T3DD_PREP_REVEIL_CONTENTION_CALLS` | 100000 | calls of each of them, over all the runs |
//! | `T3DD_PREP_REVEIL_CONTENTION_BLOCK` | 32 | calls timed together in the contention series |
//! | `T3DD_PREP_REVEIL_POLL_INTERVAL_US` | 1000 | the interval of T, in µs |
//! | `T3DD_PREP_REVEIL_CHANNEL_CAPACITY` | 1024 | the bound of C3's channel |
//! | `T3DD_PREP_REVEIL_ACK_TIMEOUT_MS` | 1000 | longest wait of the waker for the receiver to see a wake |
//! | `T3DD_PREP_REVEIL_RUNS` | 3 | runs of the timed build; those of a control series and of its replay, one more when it is odd |
//! | `T3DD_PREP_REVEIL_ALLOC_WAKES` | 10000 | wakes per candidate of the counting build |
//! | `T3DD_PREP_REVEIL_ALLOC_RATE` | 1000 | their rate |
//! | `T3DD_PREP_REVEIL_ALLOC_CONTENTION_CALLS` | 10000 | calls per waker of its contention series |
//! | `T3DD_PREP_REVEIL_REST_FORMS` | `a,b,c,t` | forms at rest |
//! | `T3DD_PREP_REVEIL_REST_CONNECTIONS` | `0,2` | clients connected to a form at rest |
//! | `T3DD_PREP_REVEIL_REST_SECONDS` | 60 | duration of a rest |
//! | `T3DD_PREP_REVEIL_REST_SETTLE_SECONDS` | 5 | pause before it |
//! | `T3DD_PREP_REVEIL_REST_RUNS` | 3 | rests of each form, one process each |
//! | `T3DD_PREP_REVEIL_MAX_CONNECTIONS` | 4 | `link.max_connections` of a form at rest |
//! | `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR` | folder of the sockets, outside the repository |
//! | `T3DD_PREP_COMMANDES_CPU` | the machine's | CPU level of the release builds; unset or empty: the host's, as `rustc --print target-cpus` names it |
//! | `T3DD_PREP_COMMANDES_SIM_RATE_HZ` | 120 | `frame.sim.rate_hz` (DEC-116): one step is the saturated threshold |

#[path = "../timed/src/candidates.rs"]
mod candidates;
// The counters of the allocations, one file for both.
#[path = "../timed/src/counters.rs"]
mod counters;
// The ids of the series, one file for both.
#[path = "../timed/src/series_ids.rs"]
mod series_ids;
// The names both sides write, one file for both.
#[path = "../timed/src/fields.rs"]
mod fields;

use bench_runner::{
    Bench, Context, ONE_STEP_FACTOR, Stop, VariantOutput, chosen_part,
    noise_rule_text_with_the_clock, setting_text, whole_setting,
};
use candidates::CANDIDATES;
use fields::{IDLE, SATURATED};
use prep_commandes_common::{
    self as common, Build, EmptyList, Level, Scratch, choice_setting, list_setting,
    numbers_setting, series_of,
};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::process::ExitCode;

/// The rule of the saturated series, as its verdict writes it: p99 under one step.
const SATURATED_HELD: &str = "saturated_p99_under_one_step";

/// The rule of the latency at rest, as its verdict writes it: p99 at most 100 µs.
const LATENCY_HELD: &str = "latency_p99_at_most_100_us";

const TIMED: Build = prep_commandes_common::timed_build!("timed", "");

const COUNTING: Build = prep_commandes_common::timed_build!("counting", common::COUNT_ALLOCATIONS);

/// The demand's rule of a wake (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §5): its cost on the frame's side.
const WAKER_P99_NS: f64 = 5_000.0;
/// The demand's rule of a wake: its latency.
const LATENCY_P99_NS: f64 = 100_000.0;
/// T is never kept if its cost at rest passes this share of one core.
const POLL_REST_SHARE: f64 = 0.001;
/// The longest name of a socket of a form at rest: `i`, a process number, `.sock`.
const SOCKET_NAME_BYTES: usize = 1 + 10 + 5;
/// The name of this bench in the folder of its temporary files: one place, for the room of its
/// sockets and for the folder itself.
const SCRATCH_NAME: &str = "reveil";

/// The series the bench can run (`T3DD_PREP_REVEIL_SERIES`): the paced wakes, idle and saturated
/// cores as `T3DD_PREP_REVEIL_LOADS` says; the contention series (timed and counting builds);
/// the control series on idle cores; the control series on saturated cores; the allocations
/// counted; the forms at rest.
const PACED: &str = "paced";
const CONTENTION: &str = "contention";
const CONTROL: &str = "control";
const CONTROL_SATURATED: &str = "control-saturated";
const COUNTING_SERIES: &str = "counting";
const REST: &str = "rest";
const SERIES: [&str; 6] = [
    PACED,
    CONTENTION,
    CONTROL,
    CONTROL_SATURATED,
    COUNTING_SERIES,
    REST,
];
/// The series by default: those of the published measure. The control on saturated cores is
/// asked by the remeasure of the third round only (README.md, « Remesures »).
const DEFAULT_SERIES: [&str; 5] = [PACED, CONTENTION, CONTROL, COUNTING_SERIES, REST];

/// When a candidate gets its control series (`T3DD_PREP_REVEIL_CONTROL_WHEN`): at the rates where
/// its latency does not hold, as the demand asks; or at every rate, whatever its latency.
const CONTROL_WHEN_MISSED: &str = "missed";
const CONTROL_WHEN_ALWAYS: &str = "always";

/// The result file: `bench/resultats/P1/prep-commandes-reveil.json` with the default series;
/// otherwise named after the series run ([`variant_parts`]).
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1"));

/// What the result file of a measure adds to the published name: nothing with the default series
/// (in any order), every candidate, load and form at rest; with other series, the series run, in the
/// order of [`SERIES`], alone (the sheet names the remeasures so); with the default ones, the
/// candidates, the loads and the forms at rest, each when some are left out; so that a measure again
/// never takes the name of the published one.
fn variant_parts(
    series: &[String],
    candidates: &[String],
    loads: &[String],
    rest_forms: &[String],
) -> Vec<String> {
    let mut out = series_parts(series);
    if !out.is_empty() {
        return out;
    }
    for (all, chosen) in [
        (&CANDIDATES[..], candidates),
        (&LOADS, loads),
        (&REST_FORMS, rest_forms),
    ] {
        out.extend(chosen_part(all, &|name| chosen.iter().any(|c| c == name)));
    }
    out
}

/// The loads of the paced wakes, and the forms at rest: the defaults of their settings.
const LOADS: [&str; 2] = [IDLE, SATURATED];
const REST_FORMS: [&str; 4] = ["a", "b", "c", fields::T];

/// The series run, when they are not the default ones.
fn series_parts(series: &[String]) -> Vec<String> {
    let run: Vec<&str> = SERIES
        .into_iter()
        .filter(|known| series.iter().any(|s| s == *known))
        .collect();
    if run == DEFAULT_SERIES {
        return Vec::new();
    }
    run.into_iter().map(str::to_owned).collect()
}

/// The setting of the class of the control series.
const CONTROL_CLASS: &str = "T3DD_PREP_REVEIL_CONTROL_CLASS";

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `candidates`.
const CANDIDATES_VAR: &str = "T3DD_PREP_REVEIL_CANDIDATES";
/// The variable of the setting `contention_threads`.
const CONTENTION_THREADS_VAR: &str = "T3DD_PREP_REVEIL_CONTENTION_THREADS";
/// The variable of the setting `max_connections`.
const MAX_CONNECTIONS_VAR: &str = "T3DD_PREP_REVEIL_MAX_CONNECTIONS";
/// The variable of the setting `rest_connections`.
const REST_CONNECTIONS_VAR: &str = "T3DD_PREP_REVEIL_REST_CONNECTIONS";
/// The variable of the setting `runs`.
const RUNS_VAR: &str = "T3DD_PREP_REVEIL_RUNS";
/// The variable of the setting `series`.
const SERIES_VAR: &str = "T3DD_PREP_REVEIL_SERIES";

/// `T3DD_PREP_REVEIL_CONTROL_CLASS=none`, which used to turn the control series off: refused,
/// whatever the series; `T3DD_PREP_REVEIL_SERIES` chooses them.
fn refuse_no_control_class(set_to: Option<&str>) -> Result<(), Stop> {
    if set_to.map(str::trim) == Some("none") {
        return Err(Stop::Usage(format!(
            "{CONTROL_CLASS}: none is no longer read: the control series are chosen by \
             {SERIES_VAR}"
        )));
    }
    Ok(())
}

/// `T3DD_PREP_REVEIL_CONTENTION_THREADS` read as 0 (`0`, `00`…), which used to turn the
/// contention off: refused while a series of `needed_by` (those of `T3DD_PREP_REVEIL_SERIES`
/// that run a contention) runs, all of them named.
fn refuse_no_contention(threads: u64, needed_by: &[&str]) -> Result<(), Stop> {
    if threads == 0 && !needed_by.is_empty() {
        let named: Vec<String> = needed_by.iter().map(|s| format!("'{s}'")).collect();
        return Err(Stop::Usage(format!(
            "{CONTENTION_THREADS_VAR}=0 gives no waker to the contention that {} in \
             {SERIES_VAR} run: take them out of the series, or give one waker at least",
            named.join(" and ")
        )));
    }
    Ok(())
}

/// Whether a candidate takes a lock on the waker's side, as read in the source of the pinned
/// versions (README.md, « Verrou : lecture du source »), and where.
fn lock_read_in_source(candidate: &str) -> (bool, &'static str) {
    match candidate {
        fields::A1 => (
            false,
            "std 1.99.1 (58cf8f9c35), library/std/src/sys/sync/thread_parking/darwin.rs, as read by the architect of 003-commandes-architecture.md (§3.1.1): an atomic swap, then dispatch_semaphore_signal only if the thread sleeps; no lock. Read in 1.99.1 and not read again in 1.100.0, the toolchain of this bench (DEC-118): the source of the standard library is not installed on its machine",
        ),
        fields::B1 => (
            false,
            "mio 1.2.5, src/waker.rs:93 then src/sys/unix/selector/kqueue.rs:253-264: one kevent (EVFILT_USER, NOTE_TRIGGER); no lock in mio",
        ),
        fields::C1 => (
            false,
            "the standard library's write on a non-blocking socket of a pair: one system call, no lock in user space; the readiness reaches tokio through its kqueue",
        ),
        fields::C2 => (
            true,
            "tokio 1.54.1, src/sync/notify.rs:696: notify_one takes the mutex of the waiters when a task waits; then the task is scheduled from outside the runtime, src/runtime/scheduler/current_thread/mod.rs:736 -> src/runtime/scheduler/inject.rs:57, the mutex of the inject queue",
        ),
        fields::C3 => (
            true,
            "tokio 1.54.1, src/sync/mpsc/bounded.rs:925 (try_acquire, atomic), src/sync/mpsc/chan.rs:553 (push into a list of blocks, src/sync/mpsc/block.rs:358 allocates a block when one is full), then the receiving task scheduled from outside the runtime: the mutex of the inject queue (src/runtime/scheduler/inject.rs:57)",
        ),
        _ => (false, "no wake: the waker writes a counter"),
    }
}

/// The median, the 99th and 99.9th percentiles and the largest value of a metric: the rules read
/// the 99th, the others are published without a threshold.
fn spread(metric: &Value) -> Value {
    json!({ "p50": metric["p50"], "p99": metric["p99"], "p999": metric["p999"], "max": metric["max"] })
}

/// The mean cost of one call in blocks of `calls` calls: the median block and the mean block,
/// each divided by `calls`. The percentiles of the tail are those of the blocks: a call held up
/// in a block shows there whole, where a division would spread it over the block.
fn mean_per_call(blocks: &Value, calls: f64) -> Value {
    let per = |key: &str| blocks[key].as_f64().map(|v| v / calls.max(1.0));
    json!({ "median_block": per("p50"), "mean_block": per("mean") })
}

struct Params {
    /// The series run, among [`SERIES`].
    series: Vec<String>,
    candidates: Vec<String>,
    rates: Vec<u64>,
    wakes: u64,
    warmup: u64,
    loads: Vec<String>,
    load_threads: Option<u64>,
    waker_class: String,
    endpoint_class: String,
    contention_threads: u64,
    contention_calls: u64,
    contention_block: u64,
    control_class: String,
    /// `missed` or `always` ([`CONTROL_WHEN_MISSED`], [`CONTROL_WHEN_ALWAYS`]).
    control_when: String,
    poll_interval_us: u64,
    channel_capacity: u64,
    ack_timeout_ms: u64,
    runs: u64,
    alloc_wakes: u64,
    alloc_rate: u64,
    alloc_contention_calls: u64,
    rest_forms: Vec<String>,
    rest_connections: Vec<u64>,
    rest_seconds: u64,
    rest_settle_seconds: u64,
    rest_runs: u64,
    max_connections: u64,
    rate_hz: u64,
    ground: common::Ground,
}

impl Params {
    /// Whether the series `name` (one of [`SERIES`]) runs.
    fn runs(&self, name: &str) -> bool {
        self.series.iter().any(|s| s == name)
    }

    /// Whether the paced series under `load` (`idle`, `saturated`) are measured.
    fn measures(&self, load: &str) -> bool {
        self.runs(PACED) && self.loads.iter().any(|l| l == load)
    }
}

#[derive(Default)]
struct PrepCommandesReveil {
    params: Option<Params>,
    level: Option<Level>,
    builds: Vec<Value>,
    toolchain: Value,
    versions: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepCommandesReveil::default())
}

fn read_params(root: &Path, trial: bool) -> Result<Params, Stop> {
    let least = bench_runner::least_in(trial, bench_runner::LEAST_P99_SAMPLES);
    let load_threads = bench_runner::derived_or_whole("T3DD_PREP_REVEIL_LOAD_THREADS")?;
    let series = list_setting(
        SERIES_VAR,
        &DEFAULT_SERIES.join(bench_runner::LIST_SEPARATOR),
        &SERIES,
        EmptyList::Refused,
    )?;
    let runs_series = |name: &str| series.iter().any(|s| s == name);
    let runs = whole_setting(RUNS_VAR, 3, 1)?;
    let wakes = whole_setting("T3DD_PREP_REVEIL_WAKES", 10_000, least)?;
    let contention_calls = whole_setting("T3DD_PREP_REVEIL_CONTENTION_CALLS", 100_000, least)?;
    // The calls are split over the runs only where a contention series runs.
    let contended = runs_series(CONTENTION) || runs_series(COUNTING_SERIES);
    let launches = launches_of_the_wakes(&series, runs);
    if launches > wakes || (contended && runs > contention_calls) {
        return Err(Stop::Usage(format!(
            "{RUNS_VAR} must not exceed the calls, nor the launches over which the wakes are split \
             (here {launches}, one more than an odd {RUNS_VAR} for a paired series) the wakes"
        )));
    }
    let max_connections = whole_setting(MAX_CONNECTIONS_VAR, 4, 1)?;
    let rest_connections = numbers_setting(REST_CONNECTIONS_VAR, "0,2", 0, EmptyList::Refused)?;
    if rest_connections.iter().any(|c| *c > max_connections) {
        return Err(Stop::Usage(format!(
            "{REST_CONNECTIONS_VAR}: more than {MAX_CONNECTIONS_VAR}"
        )));
    }
    let temporary = common::temporary_folder(root)?;
    common::socket_room(&temporary, SCRATCH_NAME, SOCKET_NAME_BYTES)?;
    refuse_no_control_class(setting_text(CONTROL_CLASS)?.as_deref())?;
    // The contention series, and the counting build, which counts the allocations under
    // contention too.
    let contended_by: Vec<&str> = [CONTENTION, COUNTING_SERIES]
        .into_iter()
        .filter(|series| runs_series(series))
        .collect();
    let contention_threads = whole_setting(CONTENTION_THREADS_VAR, 8, 0)?;
    refuse_no_contention(contention_threads, &contended_by)?;
    Ok(Params {
        candidates: list_setting(
            CANDIDATES_VAR,
            &CANDIDATES.join(bench_runner::LIST_SEPARATOR),
            &CANDIDATES,
            EmptyList::Refused,
        )?,
        rates: numbers_setting(
            "T3DD_PREP_REVEIL_RATES",
            "60,120,1000",
            1,
            EmptyList::Refused,
        )?,
        wakes,
        warmup: whole_setting("T3DD_PREP_REVEIL_WARMUP", 100, 1)?,
        loads: list_setting(
            "T3DD_PREP_REVEIL_LOADS",
            &LOADS.join(bench_runner::LIST_SEPARATOR),
            &LOADS,
            EmptyList::Refused,
        )?,
        load_threads,
        waker_class: choice_setting("T3DD_PREP_REVEIL_WAKER_CLASS", "critical", &common::CLASSES)?,
        endpoint_class: choice_setting(
            "T3DD_PREP_REVEIL_ENDPOINT_CLASS",
            "economy",
            &common::CLASSES,
        )?,
        contention_threads,
        contention_calls,
        contention_block: whole_setting("T3DD_PREP_REVEIL_CONTENTION_BLOCK", 32, 1)?,
        control_class: choice_setting(CONTROL_CLASS, "standard", &common::CLASSES)?,
        control_when: choice_setting(
            "T3DD_PREP_REVEIL_CONTROL_WHEN",
            CONTROL_WHEN_MISSED,
            &[CONTROL_WHEN_MISSED, CONTROL_WHEN_ALWAYS],
        )?,
        poll_interval_us: whole_setting("T3DD_PREP_REVEIL_POLL_INTERVAL_US", 1000, 1)?,
        channel_capacity: whole_setting("T3DD_PREP_REVEIL_CHANNEL_CAPACITY", 1024, 1)?,
        ack_timeout_ms: whole_setting("T3DD_PREP_REVEIL_ACK_TIMEOUT_MS", 1000, 1)?,
        runs,
        alloc_wakes: whole_setting("T3DD_PREP_REVEIL_ALLOC_WAKES", 10_000, 1)?,
        alloc_rate: whole_setting("T3DD_PREP_REVEIL_ALLOC_RATE", 1000, 1)?,
        alloc_contention_calls: whole_setting(
            "T3DD_PREP_REVEIL_ALLOC_CONTENTION_CALLS",
            10_000,
            1,
        )?,
        rest_forms: list_setting(
            "T3DD_PREP_REVEIL_REST_FORMS",
            &REST_FORMS.join(bench_runner::LIST_SEPARATOR),
            &REST_FORMS,
            EmptyList::Refused,
        )?,
        rest_connections,
        rest_seconds: whole_setting("T3DD_PREP_REVEIL_REST_SECONDS", 60, 1)?,
        rest_settle_seconds: whole_setting("T3DD_PREP_REVEIL_REST_SETTLE_SECONDS", 5, 0)?,
        rest_runs: whole_setting("T3DD_PREP_REVEIL_REST_RUNS", 3, 1)?,
        max_connections,
        rate_hz: whole_setting(common::SIM_RATE_SETTING, common::DEFAULT_SIM_RATE_HZ, 1)?,
        ground: common::Ground::with_environment(temporary)?,
        series,
    })
}

impl PrepCommandesReveil {
    fn params(&self) -> Result<&Params, Stop> {
        bench_runner::read_before(&self.params, bench_runner::THE_SETTINGS)
    }
}

/// The words of a mode of the measured program: the mode, then `--name value` for each pair.
fn mode_words<const N: usize>(mode: &str, pairs: [(&str, String); N]) -> Vec<String> {
    let mut words = Vec::with_capacity(1 + 2 * N);
    words.push(mode.to_owned());
    for (name, value) in pairs {
        words.push(format!("--{name}"));
        words.push(value);
    }
    words
}

/// The arguments of the `run`s of one build of the measured program: what the settings give,
/// and what this build, or this control series, measures.
struct RunArgs<'a> {
    p: &'a Params,
    candidates: &'a [String],
    rates: &'a [u64],
    loads: &'a [String],
    /// The class of the receivers.
    endpoint_class: &'a str,
    /// Timed wakes over all the runs.
    wakes: u64,
    /// Contending wakers; 0: no contention series.
    contention_threads: u64,
    /// Calls of each contending waker over all the runs.
    contention_calls: u64,
    /// The runs the wakes and the calls are split over.
    runs: u64,
    load_threads: u64,
}

impl RunArgs<'_> {
    fn words(&self, run: u64, output: &Path) -> Vec<String> {
        let p = self.p;
        mode_words(
            fields::RUN,
            [
                (fields::OUTPUT, output.display().to_string()),
                (
                    fields::CANDIDATES,
                    self.candidates.join(bench_runner::LIST_SEPARATOR),
                ),
                (
                    fields::RATES,
                    bench_runner::joined(self.rates, bench_runner::LIST_SEPARATOR),
                ),
                (
                    fields::WAKES,
                    bench_runner::share_of_run(self.wakes, self.runs, run).to_string(),
                ),
                (fields::WARMUP, p.warmup.to_string()),
                // No load: no paced series (`-`, the empty list of the measured program).
                (
                    fields::LOADS,
                    if self.loads.is_empty() {
                        bench_runner::arguments::EMPTY_LIST.to_owned()
                    } else {
                        self.loads.join(bench_runner::LIST_SEPARATOR)
                    },
                ),
                (fields::LOAD_THREADS_OPTION, self.load_threads.to_string()),
                (fields::WAKER_CLASS_OPTION, p.waker_class.clone()),
                (
                    fields::ENDPOINT_CLASS_OPTION,
                    self.endpoint_class.to_owned(),
                ),
                (
                    fields::CONTENTION_THREADS,
                    self.contention_threads.to_string(),
                ),
                (
                    fields::CONTENTION_CALLS,
                    bench_runner::share_of_run(self.contention_calls, self.runs, run).to_string(),
                ),
                (fields::CONTENTION_BLOCK, p.contention_block.to_string()),
                (fields::POLL_INTERVAL_US, p.poll_interval_us.to_string()),
                (fields::CHANNEL_CAPACITY, p.channel_capacity.to_string()),
                (fields::ACK_TIMEOUT_MS, p.ack_timeout_ms.to_string()),
                (fields::RUN, run.to_string()),
            ],
        )
    }
}

impl Bench for PrepCommandesReveil {
    bench_runner::bench_identity! {
        variant_output: OUTPUT,
        programs: &[TIMED.program],
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(root, trial)?;
        let level = Level::read(root)?;
        OUTPUT.name(&variant_parts(
            &p.series,
            &p.candidates,
            &p.loads,
            &p.rest_forms,
        ));
        let mut written = json!({
            fields::SERIES: p.series,
            fields::CANDIDATES: p.candidates,
            fields::RATES: p.rates,
            fields::WAKES: p.wakes,
            fields::WARMUP: p.warmup,
            fields::LOADS: p.loads,
            fields::LOAD_THREADS: p.load_threads.map_or(json!(bench_runner::DERIVED), |n| json!(n)),
            fields::WAKER_CLASS: p.waker_class,
            fields::ENDPOINT_CLASS: p.endpoint_class,
            "contention_threads": p.contention_threads,
            "contention_calls": p.contention_calls,
            "contention_block": p.contention_block,
            "control_class": p.control_class,
            "control_when": p.control_when,
            "poll_interval_us": p.poll_interval_us,
            "channel_capacity": p.channel_capacity,
            "ack_timeout_ms": p.ack_timeout_ms,
            "runs": p.runs,
            "alloc_wakes": p.alloc_wakes,
            "alloc_rate": p.alloc_rate,
            "alloc_contention_calls": p.alloc_contention_calls,
            "rest_forms": p.rest_forms,
            "rest_connections": p.rest_connections,
            "rest_seconds": p.rest_seconds,
            "rest_settle_seconds": p.rest_settle_seconds,
            "rest_runs": p.rest_runs,
            "max_connections": p.max_connections,
            "sim_rate_hz": p.rate_hz,
        });
        p.ground.write_into(&mut written);
        written["cpu_level"] = level.written();
        self.params = Some(p);
        self.level = Some(level);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let level = bench_runner::read_before(&self.level, bench_runner::THE_CPU_LEVEL)?;
        self.toolchain = level.cpu.toolchain()?;
        self.versions = common::resolved_versions(
            &context.root,
            COUNTING.manifest,
            COUNTING.features,
            &[
                "tokio",
                "mio",
                "nix",
                "gdt-cpus",
                "stats_alloc",
                "serde_json",
            ],
        )?;
        self.builds = vec![TIMED.run(context, level)?];
        if self.params()?.runs(COUNTING_SERIES) {
            self.builds.push(COUNTING.run(context, level)?);
        }
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let load_threads = p
            .load_threads
            .unwrap_or_else(bench_runner::pair::units_or_one);
        let step = common::step_ns(p.rate_hz);
        let program = TIMED.program_path(&context.root);
        // The paced series and the contention share the runs of the timed build; a series left
        // out of T3DD_PREP_REVEIL_SERIES is given no load or no contending waker.
        let paced_loads: &[String] = if p.runs(PACED) { &p.loads } else { &[] };
        let contention_threads = if p.runs(CONTENTION) {
            p.contention_threads
        } else {
            0
        };
        let timed = RunArgs {
            p,
            candidates: &p.candidates,
            rates: &p.rates,
            loads: paced_loads,
            endpoint_class: &p.endpoint_class,
            wakes: p.wakes,
            contention_threads,
            contention_calls: p.contention_calls,
            runs: p.runs,
            load_threads,
        };
        let timed_ran = !paced_loads.is_empty() || contention_threads > 0;
        let (series, describe, under_one_step, timed_runs) = if timed_ran {
            let measured =
                common::run_and_merge(context, "timed", &program, p.runs, &|run, output| {
                    timed.words(run, output)
                })?;
            let series = measured.summarised();
            let resolution = measured.describe["clock_resolution_ns"].as_f64();
            let under_one_step = shares_under_one_step(&measured.merged, resolution);
            (
                series,
                measured.describe,
                under_one_step,
                json!(measured.log),
            )
        } else {
            (Vec::new(), Value::Null, Map::new(), json!("not run"))
        };
        // The control series, right after the timed ones: the same series, the receiver in the
        // control class, each run in turn with a replay of the series in the entry point's class
        // (A-B, B-A... launch by launch), which its reading by DEC-130 compares it with; published
        // beside, the verdict unchanged.
        let (mut control, mut replays, mut control_runs) = (Vec::new(), Vec::new(), Vec::new());
        let class = p.control_class.as_str();
        let paired = paired_runs(p.runs);
        for (load, candidate, rates) in control_needed(&series, p, step) {
            let loads = [load.to_owned()];
            let one = [candidate];
            let args_in = |endpoint_class| RunArgs {
                p,
                candidates: &one,
                rates: &rates,
                loads: &loads,
                endpoint_class,
                wakes: p.wakes,
                contention_threads: 0,
                contention_calls: 0,
                runs: paired,
                load_threads,
            };
            let (replay_args, control_args) = (args_in(&p.endpoint_class), args_in(class));
            let labels = [
                format!("replay-{load}-{}", one[0]),
                format!("control-{load}-{}", one[0]),
            ];
            let [replayed, controlled] = common::run_and_merge_paired(
                context,
                [&labels[0], &labels[1]],
                &program,
                paired,
                [
                    &|run, output| replay_args.words(run, output),
                    &|run, output| control_args.words(run, output),
                ],
            )?;
            replays.extend(renamed(&replayed, &replay_prefix(&p.endpoint_class)));
            control.extend(renamed(&controlled, &control_prefix(class)));
            control_runs.push(json!({
                fields::LOAD: load,
                fields::CANDIDATE: one[0],
                fields::RATES: rates,
                "order": "run r: the replay first when r is even, the control series first when r is odd",
                "thermal_pressure_level_after_each_run": {
                    "replay": thermal_after(&replayed.log),
                    "control": thermal_after(&controlled.log),
                },
                "replay": replayed.log,
                "control": controlled.log,
            }));
        }
        let (counted_series, counting_runs) = if p.runs(COUNTING_SERIES) {
            let idle_only = [IDLE.to_owned()];
            let counting_args = RunArgs {
                p,
                candidates: &p.candidates,
                rates: &[p.alloc_rate],
                loads: &idle_only,
                endpoint_class: &p.endpoint_class,
                wakes: p.alloc_wakes,
                // Counted whether the contention series of the timed build runs or not.
                contention_threads: p.contention_threads,
                contention_calls: p.alloc_contention_calls,
                runs: 1,
                load_threads,
            };
            let counted = common::run_and_merge(
                context,
                "counting",
                &COUNTING.program_path(&context.root),
                1,
                &|run, output| counting_args.words(run, output),
            )?;
            (counted.summarised(), json!(counted.log))
        } else {
            (Vec::new(), json!("not run"))
        };
        let (mut rest, mut rest_runs) = (Vec::new(), Vec::new());
        if p.runs(REST) {
            let scratch = Scratch::create(&p.ground.temporary, SCRATCH_NAME)?;
            for form in &p.rest_forms {
                let connections: &[u64] = if form == fields::T {
                    &[0]
                } else {
                    &p.rest_connections
                };
                for &n in connections {
                    let label = format!("rest-{form}-{n}");
                    let words = |_: u64, output: &Path| {
                        mode_words(
                            IDLE,
                            [
                                (fields::FORM, form.clone()),
                                (fields::CONNECTIONS, n.to_string()),
                                (fields::SECONDS, p.rest_seconds.to_string()),
                                (fields::SETTLE_SECONDS, p.rest_settle_seconds.to_string()),
                                (fields::SCRATCH, scratch.path().display().to_string()),
                                (fields::ENDPOINT_CLASS_OPTION, p.endpoint_class.clone()),
                                (fields::POLL_INTERVAL_US, p.poll_interval_us.to_string()),
                                (fields::MAX_CONNECTIONS, p.max_connections.to_string()),
                                (fields::OUTPUT, output.display().to_string()),
                            ],
                        )
                    };
                    let runs =
                        common::run_and_merge(context, &label, &program, p.rest_runs, &words)?;
                    rest.extend(runs.merged.iter().map(rest_summary));
                    rest_runs.push(runs.log);
                }
            }
        }
        let read = Read {
            series: &series,
            counted: &counted_series,
            control: &control,
            replays: &replays,
            under_one_step: &under_one_step,
            clock_ns: describe["clock_resolution_ns"].as_f64(),
        };
        let verdicts = candidates_rule(&read, p, step);
        let forms = forms_rule(&verdicts, &rest, p);
        let raw_samples =
            timed_ran.then(|| context.raw.join("timed-merged.json").display().to_string());
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "builds": self.builds,
            "series_run": p.series,
            fields::DESCRIBE: describe,
            fields::LOAD_THREADS: load_threads,
            "noise_rule": common::noise_rule(),
            "runs": timed_runs,
            "control_runs": control_runs,
            "control_runs_per_series": if control_runs.is_empty() {
                json!("not run")
            } else {
                json!({
                    "runs": paired,
                    "asked": p.runs,
                    "why": format!("a control series and its replay take turns, each first as often as the other: an odd {RUNS_VAR} gets one launch more; the wakes are split over them"),
                })
            },
            "counting_runs": counting_runs,
            "rest_runs": rest_runs,
            "rules": {
                fields::CANDIDATES: verdicts,
                "forms": forms,
                "control_dec_130": control_dec_130_rule(),
            },
            fields::SERIES: series,
            "control_series": control,
            "replay_series": replays,
            "counting_series": counted_series,
            "rest": rest,
            "raw_samples": raw_samples,
        }))
    }
}

/// The series of `runs` summarised, each identifier after `prefix`.
/// The prefix of the ids of the replays of a control series, the waker in `endpoint_class`.
fn replay_prefix(endpoint_class: &str) -> String {
    format!("replay/{endpoint_class}")
}

/// The prefix of the ids of the control series, the waker in `class`.
fn control_prefix(class: &str) -> String {
    format!("control/{class}")
}

fn renamed(runs: &common::Runs, prefix: &str) -> Vec<Value> {
    runs.summarised()
        .into_iter()
        .map(|mut s| {
            s["id"] = json!(format!("{prefix}/{}", s["id"].as_str().unwrap_or("")));
            s
        })
        .collect()
}

/// The launches of a control series and of its replay: `T3DD_PREP_REVEIL_RUNS`, one more when
/// it is odd, so that each goes first as often as the other (`common::run_and_merge_paired`).
/// The wakes of a series are split over them: only the launches are added.
fn paired_runs(runs: u64) -> u64 {
    runs.saturating_add(runs % 2)
}

/// The launches over which the wakes of a series are split, the most among `series`: those of a
/// paired series ([`paired_runs`]) when a control series runs, else `runs`. Each launch times one
/// wake at least.
fn launches_of_the_wakes(series: &[String], runs: u64) -> u64 {
    if series
        .iter()
        .any(|s| s == CONTROL || s == CONTROL_SATURATED)
    {
        paired_runs(runs)
    } else {
        runs
    }
}

/// The thermal pressure level of the machine after each run of `log` (0: nominal).
fn thermal_after(log: &[Value]) -> Vec<Value> {
    log.iter()
        .map(|line| line["conditions_after"]["thermal_pressure_level"].clone())
        .collect()
}

/// The values of `metric` in a merged series (its samples, one per run for a form at rest).
fn samples_of(merged: &Value, metric: &str) -> Vec<f64> {
    bench_runner::written_numbers(&merged["samples"][metric])
}

/// A form at rest over its runs: the share of one core each run took, their median, least and
/// largest; the threads of the process in each run, and whether they were the same in every
/// run; the voluntary switches per second, likewise.
fn rest_summary(merged: &Value) -> Value {
    let (cpu, wall) = (
        samples_of(merged, fields::CPU_NS),
        samples_of(merged, fields::WALL_NS),
    );
    // Each run's value over its own wall time, in ns.
    let per_wall_ns = |values: &[f64], scale: f64| -> Vec<f64> {
        values
            .iter()
            .zip(&wall)
            .map(|(v, w)| if *w > 0.0 { v / w * scale } else { f64::NAN })
            .collect()
    };
    let mut shares = per_wall_ns(&cpu, 1.0);
    let by_run = shares.clone();
    let mut switches = per_wall_ns(&samples_of(merged, fields::VOLUNTARY_SWITCHES), 1e9);
    let threads: Vec<u64> = samples_of(merged, fields::THREADS_OF_PROCESS)
        .iter()
        .map(|t| *t as u64)
        .collect();
    let share = common::summary(&mut shares);
    let switches = common::summary(&mut switches);
    // Each run's value of `metric` over the whole rest, and their median.
    let by_run_and_median = |metric: &str| {
        let mut values = samples_of(merged, metric);
        let by_run = values.clone();
        json!({ "by_run": by_run, "p50": common::summary(&mut values)["p50"] })
    };
    let mut out = json!({
        "id": merged["id"],
        "info": merged["info"],
        "runs": merged["runs"],
        "share_of_one_core_by_run": by_run,
        "share_of_one_core": { "p50": share["p50"], "min": share["min"], "max": share["max"] },
        "cpu_ns_per_second_p50": share["p50"].as_f64().map(|s| s * 1e9),
        fields::USER_NS: by_run_and_median(fields::USER_NS),
        fields::SYSTEM_NS: by_run_and_median(fields::SYSTEM_NS),
        fields::INVOLUNTARY_SWITCHES: by_run_and_median(fields::INVOLUNTARY_SWITCHES),
        "threads_of_process_by_run": threads,
        "same_threads_every_run": threads.windows(2).all(|w| w[0] == w[1]),
        "voluntary_switches_per_second": { "p50": switches["p50"], "min": switches["min"], "max": switches["max"] },
    });
    if let Some(by_run) = merged.get("info_by_run") {
        out["info_by_run"] = by_run.clone();
    }
    out
}

/// For each contention series, the share of its blocks shorter than one step of the clock
/// (`resolution`, from `describe`): how near the step its figures are.
fn shares_under_one_step(merged: &[Value], resolution: Option<f64>) -> Map<String, Value> {
    merged
        .iter()
        .filter_map(|s| {
            let id = s["id"]
                .as_str()
                .filter(|id| id.starts_with("contention/"))?;
            let mut blocks = samples_of(s, fields::BLOCK_NS);
            blocks.extend(samples_of(s, fields::REFUSED_BLOCK_NS));
            let share = resolution.filter(|_| !blocks.is_empty()).map(|step| {
                blocks.iter().filter(|b| **b < step).count() as f64 / blocks.len() as f64
            });
            Some((id.to_owned(), json!(share)))
        })
        .collect()
}

/// What the rules read of one paced series: its cost, its latency, and whether every timed
/// wake was seen with a latency (none unseen, as many latencies as wakes).
struct Paced<'a> {
    series: &'a Value,
}

impl Paced<'_> {
    fn metric(&self, name: &str) -> &Value {
        &self.series["metrics"][name]
    }

    fn counter(&self, name: &str) -> Option<u64> {
        self.series["counters"][name].as_u64()
    }

    /// Every timed wake seen within the timeout, each with a latency.
    fn complete(&self) -> bool {
        let wakes = self.counter(fields::WAKES);
        self.counter(fields::UNSEEN_WAKES) == Some(0)
            && wakes.is_some_and(|w| w > 0)
            && self.metric(fields::LATENCY_NS)["count"].as_u64() == wakes
    }

    /// The latency's 99th percentile at most `limit`, every timed wake seen.
    fn latency_within(&self, limit: f64) -> bool {
        self.complete()
            && self.metric(fields::LATENCY_NS)["p99"]
                .as_f64()
                .is_some_and(|v| v <= limit)
    }

    fn json(&self) -> Value {
        json!({
            fields::CALL_NS: spread(self.metric(fields::CALL_NS)),
            fields::LATENCY_NS: spread(self.metric(fields::LATENCY_NS)),
            "timed_wakes": self.counter(fields::WAKES),
            "latency_samples": self.metric(fields::LATENCY_NS)["count"],
            fields::UNSEEN_WAKES: self.counter(fields::UNSEEN_WAKES),
            fields::LATE_WAKES: self.counter(fields::LATE_WAKES),
            "every_wake_seen": self.complete(),
        })
    }
}

fn paced<'a>(series: &'a [Value], id: &str) -> Paced<'a> {
    Paced {
        series: series_of(series, id),
    }
}

/// The control series of a load: the series that turns it on, the limit of the latency's 99th
/// percentile that a series must miss to be run again in the control class, and the name of
/// the reading that publishes it. Idle cores: the latency of the demand (100 µs); saturated
/// cores: one step, the limit of the « saturated cores » variant.
fn control_of_load(load: &str, step: f64) -> (&'static str, f64, &'static str) {
    if load == IDLE {
        (CONTROL, LATENCY_P99_NS, LATENCY_HELD)
    } else {
        (CONTROL_SATURATED, step, "latency_p99_under_one_step")
    }
}

/// For each load whose control series runs, the candidates to run again in the control class,
/// with their rates: by default (`missed`) those whose latency does not hold there in the entry
/// point's class, at the rates where it does not; with `always`, every candidate at every rate.
/// None when the control class is the entry point's or the load is not measured. T is a
/// witness: none for it.
fn control_needed(
    series: &[Value],
    p: &Params,
    step: f64,
) -> Vec<(&'static str, String, Vec<u64>)> {
    if p.control_class == p.endpoint_class {
        return Vec::new();
    }
    let always = p.control_when == CONTROL_WHEN_ALWAYS;
    let mut needed = Vec::new();
    for load in [IDLE, SATURATED] {
        let (switch, limit, _) = control_of_load(load, step);
        if !p.runs(switch) || !p.measures(load) {
            continue;
        }
        for candidate in p.candidates.iter().filter(|c| *c != fields::T_WORD) {
            let rates: Vec<u64> = p
                .rates
                .iter()
                .copied()
                .filter(|rate| {
                    always
                        || !paced(series, &series_ids::paced(load, candidate, rate))
                            .latency_within(limit)
                })
                .collect();
            if !rates.is_empty() {
                needed.push((load, candidate.clone(), rates));
            }
        }
    }
    needed
}

/// What the rules read: the merged series of the timed build, of the counting build, the
/// control series and their replays in the entry point's class, the share of each contention
/// series under one step of the clock, and that step (`describe.clock_resolution_ns`).
struct Read<'a> {
    series: &'a [Value],
    counted: &'a [Value],
    control: &'a [Value],
    replays: &'a [Value],
    under_one_step: &'a Map<String, Value>,
    clock_ns: Option<f64>,
}

/// The reading of a control series by DEC-130, published beside the demand's rule, which it does
/// not replace: no threshold between the two classes of the receiver.
fn control_dec_130_rule() -> String {
    format!(
        "DEC-130: no threshold between two measured classes of the receiver; each control series runs in turn with a replay of the same series (same load, candidate and rate) in the entry point's class, launch by launch (the replay first in even runs, the control series first in odd ones); the control class wins when its median latency is lower than the replay's beyond the noise ({}; {ONE_STEP_FACTOR} steps being one step at most in whole nanoseconds), whatever the gap; a gap in the noise keeps the entry point's class (link.thread_class), and is measured again; a series with a wake unseen gives no verdict. Read on the medians; the 99th percentiles, which the demand's rule reads, and the thermal pressure after each run of both (control_runs) are published beside it; no verdict of the demand changes",
        noise_rule_text_with_the_clock()
    )
}

/// A control series against its replay in the entry point's class, by
/// [`control_dec_130_rule`]: no verdict when either has a wake unseen.
fn class_beyond_noise(replay: &Paced, control: &Paced, clock_ns: Option<f64>) -> Value {
    let (ours, theirs) = (
        control.metric(fields::LATENCY_NS),
        replay.metric(fields::LATENCY_NS),
    );
    let unseen =
        [replay, control]
            .into_iter()
            .find(|s| !s.complete())
            .map(|s| match s.series["id"].as_str() {
                Some(id) => format!("not measured: a wake unseen in {id}"),
                None => "not measured: its replay is missing".to_owned(),
            });
    let read = bench_runner::written_p50_iqr;
    let verdict = match (unseen, read(ours), read(theirs)) {
        (Some(why), _, _) => why,
        (None, Some(a), Some(b)) => bench_runner::noise_gap(a, b, clock_ns)
            .words("control class faster", "entry point's class faster")
            .to_owned(),
        _ => bench_runner::NOT_MEASURED.to_owned(),
    };
    json!({
        "control_p50_ns": ours["p50"], "control_iqr_ns": ours["iqr"], "control_p99_ns": ours["p99"],
        "replay_p50_ns": theirs["p50"], "replay_iqr_ns": theirs["iqr"], "replay_p99_ns": theirs["p99"],
        "clock_step_ns": clock_ns,
        "verdict": verdict,
    })
}

/// What a reading of the series `switch` writes when `switch` is not run.
fn not_in_series(switch: &str) -> Value {
    json!(format!("not run: '{switch}' is not in {SERIES_VAR}"))
}

/// The control series of `candidate` on `load`, published beside its verdict with its reading by
/// DEC-130 against its replay; or why there is none.
fn control_on(read: &Read, p: &Params, candidate: &str, load: &str, step: f64) -> Value {
    let (switch, limit, holds_name) = control_of_load(load, step);
    if !p.runs(switch) {
        return not_in_series(switch);
    }
    let class = &p.control_class;
    let rates: Vec<Value> = p
        .rates
        .iter()
        .filter_map(|rate| {
            let id = format!(
                "{}/{}",
                control_prefix(class),
                series_ids::paced(load, candidate, rate)
            );
            let s = paced(read.control, &id);
            (!s.series.is_null()).then(|| {
                let replay_id = format!(
                    "{}/{}",
                    replay_prefix(&p.endpoint_class),
                    series_ids::paced(load, candidate, rate)
                );
                let replay = paced(read.replays, &replay_id);
                let mut entry = json!({
                    fields::RATE_HZ: rate,
                    fields::SERIES: id,
                    "reading": s.json(),
                    "replay": replay_id,
                    "replay_reading": replay.json(),
                    "dec_130": class_beyond_noise(&replay, &s, read.clock_ns),
                });
                entry[holds_name] = json!(s.latency_within(limit));
                entry
            })
        })
        .collect();
    if rates.is_empty() {
        return json!(if *class == p.endpoint_class {
            "not run: the receiver is already in the control class".to_owned()
        } else if !p.measures(load) {
            format!("not run: the {load} cores are not measured")
        } else {
            format!("not run: the latency holds on {load} cores at every rate")
        });
    }
    json!({ fields::RATES: rates })
}

/// The control series of `candidate` on idle then saturated cores.
fn control_of(read: &Read, p: &Params, candidate: &str, step: f64) -> Value {
    json!({
        fields::RECEIVER_CLASS: p.control_class,
        "when": p.control_when,
        IDLE: control_on(read, p, candidate, IDLE, step),
        SATURATED: control_on(read, p, candidate, SATURATED, step),
    })
}

/// What the contention series of `candidate` gives: the blocks where every call was given apart
/// from those with a refusal, each by its blocks (median, 99th and 99.9th percentiles, largest)
/// and by the mean cost of a call; the share of blocks under one step of the clock.
fn contention_of(read: &Read, p: &Params, candidate: &str) -> Value {
    if !p.runs(CONTENTION) {
        return not_in_series(CONTENTION);
    }
    let id = series_ids::contention(candidate, p.contention_threads);
    let s = series_of(read.series, &id);
    if s.is_null() {
        return json!(bench_runner::NOT_MEASURED);
    }
    let calls = s["info"][fields::CALLS_PER_BLOCK].as_f64().unwrap_or(1.0);
    let (given, refused) = (
        &s["metrics"][fields::BLOCK_NS],
        &s["metrics"][fields::REFUSED_BLOCK_NS],
    );
    json!({
        fields::SERIES: id,
        fields::CALLS_PER_BLOCK: s["info"][fields::CALLS_PER_BLOCK],
        "block_ns_all_given": spread(given),
        "block_ns_with_a_refusal": spread(refused),
        "mean_per_call_ns_all_given": mean_per_call(given, calls),
        "mean_per_call_ns_with_a_refusal": mean_per_call(refused, calls),
        "blocks_all_given": s["metrics"][fields::BLOCK_NS]["count"],
        "blocks_with_a_refusal": s["metrics"][fields::REFUSED_BLOCK_NS]["count"],
        "refused_calls": s["counters"][fields::REFUSED_WAKES],
        "share_of_blocks_under_one_clock_step": read.under_one_step.get(&id).cloned().unwrap_or(Value::Null),
    })
}

/// For each candidate: its cost on the waker's side (p99 ≤ 5 µs at every rate, idle cores), its
/// allocations (none, reallocations included, counting build), its lock (read in the source;
/// the contention series published beside), its latency (p99 ≤ 100 µs at every rate, idle
/// cores, every timed wake seen); under saturated cores, a 99th percentile past one step, or a
/// wake unseen, sets it aside. A load not measured gives `null` to what reads it: `holds` is then
/// `false` only for a lock, an allocation or T, `null` otherwise. Allocations not counted
/// (`counting` not run) give `null` to `allocates`, and to `holds` unless something else sets the
/// candidate aside or its idle cores miss. The control series published beside.
fn candidates_rule(read: &Read, p: &Params, step: f64) -> Vec<Value> {
    let idle_measured = p.measures(IDLE);
    let saturated_measured = p.measures(SATURATED);
    let counted = p.runs(COUNTING_SERIES);
    let mut out = Vec::new();
    for candidate in &p.candidates {
        let mut rates = Vec::new();
        let (mut cost_ok, mut latency_ok, mut saturated_ok) = (true, true, true);
        for &rate in &p.rates {
            let idle = paced(read.series, &series_ids::paced(IDLE, candidate, rate));
            cost_ok &= idle.metric(fields::CALL_NS)["p99"]
                .as_f64()
                .is_some_and(|v| v <= WAKER_P99_NS);
            latency_ok &= idle.latency_within(LATENCY_P99_NS);
            let saturated = paced(read.series, &series_ids::paced(SATURATED, candidate, rate));
            saturated_ok &= saturated.latency_within(step);
            rates.push(json!({
                fields::RATE_HZ: rate,
                IDLE: if idle_measured { idle.json() } else { json!(bench_runner::NOT_MEASURED) },
                SATURATED: if saturated_measured { saturated.json() } else { json!(bench_runner::NOT_MEASURED) },
            }));
        }
        let allocations: Vec<Value> = read
            .counted
            .iter()
            .filter(|s| s["info"][fields::CANDIDATE] == candidate.as_str())
            .map(|s| {
                let counted = &s["counters"];
                json!({
                    fields::SERIES: s["id"],
                    counters::ALLOCATIONS: counted[counters::ALLOCATIONS],
                    counters::REALLOCATIONS: counted[counters::REALLOCATIONS],
                    counters::BYTES_ALLOCATED: counted[counters::BYTES_ALLOCATED],
                })
            })
            .collect();
        let allocates =
            counted.then(|| allocations.is_empty() || allocations.iter().any(allocates_in));
        let (takes_lock, source) = lock_read_in_source(candidate);
        let on_idle = |held: bool| {
            if idle_measured {
                json!(held)
            } else {
                Value::Null
            }
        };
        let set_aside = candidate == fields::T_WORD || allocates == Some(true) || takes_lock;
        let holds = if set_aside || (idle_measured && !(cost_ok && latency_ok)) {
            json!(false)
        } else if allocates.is_none() {
            Value::Null
        } else {
            on_idle(true)
        };
        out.push(json!({
            fields::CANDIDATE: candidate,
            fields::FORM: form_of(candidate),
            fields::RATES: rates,
            "waker_p99_at_most_5_us": on_idle(cost_ok),
            LATENCY_HELD: on_idle(latency_ok),
            "allocations": if counted { json!(allocations) } else { json!(bench_runner::NOT_MEASURED) },
            "allocates": allocates,
            "lock": { "takes_a_lock": takes_lock, "read": source },
            "contention": contention_of(read, p, candidate),
            "holds": holds,
            SATURATED_HELD: if saturated_measured { json!(saturated_ok) } else { Value::Null },
            "step_ns": step,
            "control": if candidate == fields::T_WORD { Value::Null } else { control_of(read, p, candidate, step) },
        }));
    }
    out
}

/// Whether a counted series allocates: a reallocation (of a block grown, as a `Vec` or a
/// `String` that grows, or shrunk) is a call to the allocator too; a count missing is read as
/// one.
fn allocates_in(counted: &Value) -> bool {
    [counters::ALLOCATIONS, counters::REALLOCATIONS]
        .iter()
        .any(|key| counted[*key].as_u64().is_none_or(|n| n > 0))
}

fn form_of(candidate: &str) -> &'static str {
    match candidate {
        fields::A1 => "A",
        fields::B1 => "B",
        fields::C1 | fields::C2 | fields::C3 => "C",
        _ => "none",
    }
}

/// For each form: whether one of its candidates holds (idle cores, then saturated cores, `not
/// measured` when a load they read is not, or when no candidate holds and one is undecided, and
/// says why when no candidate of the form is in `T3DD_PREP_REVEIL_CANDIDATES`);
/// and its cost at rest. T: not kept if its cost at rest (the median of its runs) passes 0.1 %
/// of one core; `not measured` when the forms at rest did not run.
fn forms_rule(candidates: &[Value], rest: &[Value], p: &Params) -> Value {
    let idle_measured = p.measures(IDLE);
    let saturated_measured = p.measures(SATURATED);
    let mut forms = Vec::new();
    for (form, name) in [("A", "a"), ("B", "b"), ("C", "c")] {
        let holds: Vec<&Value> = candidates
            .iter()
            .filter(|c| c[fields::FORM] == form && c["holds"] == true)
            .collect();
        let saturated: Vec<&Value> = holds
            .iter()
            .filter(|c| c[SATURATED_HELD] == true)
            .map(|c| &c[fields::CANDIDATE])
            .collect();
        let holding: Vec<&Value> = holds.iter().map(|c| &c[fields::CANDIDATE]).collect();
        let undecided = candidates
            .iter()
            .any(|c| c[fields::FORM] == form && c["holds"].is_null());
        let asked = candidates.iter().any(|c| c[fields::FORM] == form);
        let at_rest: Vec<&Value> = rest
            .iter()
            .filter(|r| r["info"][fields::FORM] == name)
            .collect();
        // No candidate of the form asked, or none holds and one is undecided (its allocations
        // not counted): no list either.
        let decided = idle_measured && asked && !(holding.is_empty() && undecided);
        let why_not = if asked {
            json!(bench_runner::NOT_MEASURED)
        } else {
            json!(format!(
                "not measured: no candidate of the form in {CANDIDATES_VAR}"
            ))
        };
        let (that_hold, has_one) = if decided {
            (json!(holding), json!(!holding.is_empty()))
        } else {
            (why_not.clone(), why_not.clone())
        };
        forms.push(json!({
            fields::FORM: form,
            "candidates_that_hold": that_hold,
            "has_a_candidate_that_holds": has_one,
            "candidates_that_hold_under_saturated_cores": if decided && saturated_measured { json!(saturated) } else { why_not },
            "at_rest": at_rest,
        }));
    }
    let poll = rest.iter().find(|r| r["info"][fields::FORM] == fields::T);
    let share = poll.and_then(|r| r["share_of_one_core"]["p50"].as_f64());
    json!({
        "rule": "a candidate holds if its call costs at most 5 µs at the 99th percentile, without allocation (a reallocation is one) nor lock, and wakes in at most 100 µs at the 99th percentile, every timed wake seen (every rate, idle cores); one that takes a lock is set aside whatever its time; under saturated cores, a 99th percentile of the latency past one step (1 / frame.sim.rate_hz), or a wake unseen, sets it aside; T is never kept if its cost at rest (median of its runs) passes 0.1 % of one core. The 99.9th percentile and the largest value are published without a threshold; the control series too, without changing a verdict",
        "forms": forms,
        "poll_witness": {
            "share_of_one_core_at_rest": share,
            "limit": POLL_REST_SHARE,
            "never_kept": if p.runs(REST) { json!(share.is_none_or(|s| s > POLL_REST_SHARE)) } else { json!(bench_runner::NOT_MEASURED) },
            "interval_us": p.poll_interval_us,
        },
    })
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use super::*;

    #[test]
    fn the_locks_read_are_those_the_demand_expects() {
        assert!(!lock_read_in_source("A1").0);
        assert!(!lock_read_in_source("B1").0);
        assert!(!lock_read_in_source("C1").0);
        assert!(lock_read_in_source("C2").0);
        assert!(lock_read_in_source("C3").0);
    }

    fn params(loads: &[&str]) -> Params {
        Params {
            series: DEFAULT_SERIES.map(str::to_owned).to_vec(),
            candidates: vec!["A1".into(), "C2".into()],
            rates: vec![60],
            wakes: 1,
            warmup: 1,
            loads: loads.iter().map(|l| (*l).to_owned()).collect(),
            load_threads: None,
            waker_class: "unset".into(),
            endpoint_class: "economy".into(),
            contention_threads: 8,
            contention_calls: 1,
            contention_block: 1,
            control_class: "standard".into(),
            control_when: CONTROL_WHEN_MISSED.into(),
            poll_interval_us: 1000,
            channel_capacity: 1,
            ack_timeout_ms: 1,
            runs: 1,
            alloc_wakes: 1,
            alloc_rate: 1,
            alloc_contention_calls: 1,
            rest_forms: vec![],
            rest_connections: vec![],
            rest_seconds: 1,
            rest_settle_seconds: 0,
            rest_runs: 1,
            max_connections: 4,
            rate_hz: 120,
            ground: common::Ground::for_tests(),
        }
    }

    /// A paced series: `unseen` wakes unseen out of 100, each seen one with a latency.
    fn s(id: &str, call: f64, latency: f64, unseen: u64) -> Value {
        json!({ "id": id,
            "metrics": {
                "call_ns": { "p50": 1.0, "p99": call, "max": call },
                "latency_ns": { "count": 100 - unseen, "p50": 1.0, "p99": latency, "max": latency } },
            "counters": { "wakes": 100, "unseen_wakes": unseen } })
    }

    fn counted() -> Vec<Value> {
        vec![
            json!({ "id": "idle/A1/1000hz", "info": { "candidate": "A1" },
                    "counters": { "allocations_all_threads": 0, "reallocations_all_threads": 0 } }),
            json!({ "id": "idle/C2/1000hz", "info": { "candidate": "C2" },
                    "counters": { "allocations_all_threads": 0, "reallocations_all_threads": 0 } }),
        ]
    }

    /// The shares of blocks under one clock step of a read that measured none.
    static NONE_UNDER_ONE_STEP: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);

    /// The read of `series` alone: nothing counted, no control series, no replay, no share of
    /// blocks under one clock step, no clock.
    fn read_alone(series: &[Value]) -> Read<'_> {
        Read {
            series,
            counted: &[],
            control: &[],
            replays: &[],
            under_one_step: &NONE_UNDER_ONE_STEP,
            clock_ns: None,
        }
    }

    fn rule(series: &[Value], control: &[Value], p: &Params) -> Vec<Value> {
        rule_with_replays(series, control, &[], p)
    }

    fn rule_with_replays(
        series: &[Value],
        control: &[Value],
        replays: &[Value],
        p: &Params,
    ) -> Vec<Value> {
        let read = Read {
            counted: &counted(),
            control,
            replays,
            ..read_alone(series)
        };
        candidates_rule(&read, p, common::step_ns(120))
    }

    #[test]
    fn a_candidate_holds_on_its_cost_its_latency_its_allocations_and_its_lock() {
        let p = params(&["idle", "saturated"]);
        let series = vec![
            s("idle/A1/60hz", 5000.0, 100_000.0, 0),
            s("saturated/A1/60hz", 1.0, 9_000_000.0, 0),
            s("idle/C2/60hz", 1.0, 1.0, 0),
            s("saturated/C2/60hz", 1.0, 1.0, 0),
        ];
        let v = rule(&series, &[], &p);
        assert_eq!(v[0]["holds"], true);
        assert_eq!(v[0]["saturated_p99_under_one_step"], false);
        assert_eq!(v[1]["holds"], false, "C2 takes a lock");
        let forms = forms_rule(&v, &[], &p);
        assert_eq!(forms["forms"][0]["candidates_that_hold"], json!(["A1"]));
        assert_eq!(
            forms["forms"][0]["candidates_that_hold_under_saturated_cores"],
            json!([])
        );
        assert_eq!(forms["poll_witness"]["never_kept"], true);
    }

    /// A wake unseen is no latency: the series does not hold, whatever its percentiles.
    #[test]
    fn a_wake_unseen_does_not_hold() {
        let p = params(&["idle", "saturated"]);
        let series = vec![
            s("idle/A1/60hz", 1.0, 1.0, 1),
            s("saturated/A1/60hz", 1.0, 1.0, 1),
            s("idle/C2/60hz", 1.0, 1.0, 0),
        ];
        let v = rule(&series, &[], &p);
        assert_eq!(v[0]["holds"], false);
        assert_eq!(v[0]["saturated_p99_under_one_step"], false);
        assert_eq!(v[0]["rates"][0]["idle"]["unseen_wakes"], 1);
        assert_eq!(
            control_needed(&series, &p, common::step_ns(120)),
            vec![(IDLE, "A1".to_owned(), vec![60])]
        );
    }

    /// Saturated cores not measured: no verdict on them, never « held ».
    #[test]
    fn saturated_cores_not_measured_give_no_verdict() {
        let p = params(&["idle"]);
        let v = rule(&[s("idle/A1/60hz", 1.0, 1.0, 0)], &[], &p);
        assert_eq!(v[0]["holds"], true);
        assert_eq!(v[0]["saturated_p99_under_one_step"], Value::Null);
        let forms = forms_rule(&v, &[], &p);
        assert_eq!(
            forms["forms"][0]["candidates_that_hold_under_saturated_cores"],
            bench_runner::NOT_MEASURED
        );
    }

    /// The control series is asked for a latency that does not hold, published beside, and
    /// changes no verdict.
    #[test]
    fn the_control_series_is_published_without_changing_the_verdict() {
        let p = params(&["idle"]);
        let series = vec![
            s("idle/A1/60hz", 1.0, 200_000.0, 0),
            s("idle/C2/60hz", 1.0, 1.0, 0),
        ];
        let step = common::step_ns(120);
        assert_eq!(
            control_needed(&series, &p, step),
            vec![(IDLE, "A1".to_owned(), vec![60])]
        );
        let control = vec![s("control/standard/idle/A1/60hz", 1.0, 1.0, 0)];
        let v = rule(&series, &control, &p);
        assert_eq!(v[0]["holds"], false);
        assert_eq!(
            v[0]["control"]["idle"]["rates"][0]["latency_p99_at_most_100_us"],
            true
        );
        assert_eq!(
            v[1]["control"]["idle"],
            "not run: the latency holds on idle cores at every rate"
        );
        assert_eq!(
            v[0]["control"]["saturated"],
            "not run: 'control-saturated' is not in T3DD_PREP_REVEIL_SERIES"
        );
        let off = Params {
            series: vec![PACED.into()],
            ..params(&["idle"])
        };
        assert!(control_needed(&series, &off, step).is_empty());
        let same = Params {
            control_class: "economy".into(),
            ..params(&["idle"])
        };
        assert!(control_needed(&series, &same, step).is_empty());
    }

    /// A paced series whose latency has a median and an interquartile range.
    fn spread_series(id: &str, latency_p50: f64, latency_iqr: f64, latency_p99: f64) -> Value {
        let mut series = s(id, 1.0, latency_p99, 0);
        series["metrics"]["latency_ns"]["p50"] = json!(latency_p50);
        series["metrics"]["latency_ns"]["iqr"] = json!(latency_iqr);
        series
    }

    /// The remeasure: under saturated cores, a candidate past one step in the entry point's class
    /// is run again in the control class, and the two classes are read by DEC-130.
    #[test]
    fn saturated_cores_have_their_control_series_when_asked() {
        let p = Params {
            series: [PACED, CONTROL, CONTROL_SATURATED]
                .map(str::to_owned)
                .to_vec(),
            ..params(&["idle", "saturated"])
        };
        let step = common::step_ns(120);
        let series = vec![
            spread_series("idle/A1/60hz", 10_000.0, 1_000.0, 20_000.0),
            spread_series("saturated/A1/60hz", 40_000_000.0, 5_000_000.0, 60_000_000.0),
            spread_series("idle/C2/60hz", 10_000.0, 1_000.0, 20_000.0),
            spread_series("saturated/C2/60hz", 10_000.0, 1_000.0, 20_000.0),
        ];
        assert_eq!(
            control_needed(&series, &p, step),
            vec![(SATURATED, "A1".to_owned(), vec![60])]
        );
        let control = vec![spread_series(
            "control/standard/saturated/A1/60hz",
            30_000.0,
            5_000.0,
            90_000.0,
        )];
        // The verdict reads the replay of the same launches, not the paced series.
        let replays = vec![spread_series(
            "replay/economy/saturated/A1/60hz",
            35_000_000.0,
            4_000_000.0,
            50_000_000.0,
        )];
        let v = rule_with_replays(&series, &control, &replays, &p);
        let saturated = &v[0]["control"]["saturated"]["rates"][0];
        assert_eq!(saturated["latency_p99_under_one_step"], true);
        assert_eq!(saturated["dec_130"]["verdict"], "control class faster");
        assert_eq!(saturated["dec_130"]["replay_p50_ns"], 35_000_000.0);
        assert_eq!(
            v[1]["control"]["saturated"],
            "not run: the latency holds on saturated cores at every rate"
        );
        // Without its replay, no verdict.
        let alone = rule(&series, &control, &p);
        assert_eq!(
            alone[0]["control"]["saturated"]["rates"][0]["dec_130"]["verdict"],
            "not measured: its replay is missing"
        );
        assert_eq!(
            class_beyond_noise(
                &paced(&series, "idle/A1/60hz"),
                &paced(&series, "idle/C2/60hz"),
                None
            )["verdict"],
            "in the noise"
        );
    }

    /// A wake unseen in the replay or in the control series: no verdict, the series named.
    #[test]
    fn a_wake_unseen_gives_no_class_verdict() {
        let seen = spread_series("replay/economy/idle/A1/60hz", 10_000.0, 1_000.0, 20_000.0);
        let unseen = s("control/standard/idle/A1/60hz", 1.0, 1.0, 1);
        assert_eq!(
            class_beyond_noise(&Paced { series: &seen }, &Paced { series: &unseen }, None)["verdict"],
            "not measured: a wake unseen in control/standard/idle/A1/60hz"
        );
        assert_eq!(
            class_beyond_noise(&Paced { series: &unseen }, &Paced { series: &seen }, None)["verdict"],
            "not measured: a wake unseen in control/standard/idle/A1/60hz"
        );
        // Neither median moves, one step of the clock apart: below its resolution.
        let mut flat = spread_series("replay/economy/idle/A1/60hz", 41.0, 0.0, 41.0);
        let other = spread_series("control/standard/idle/A1/60hz", 82.0, 0.0, 82.0);
        assert_eq!(
            class_beyond_noise(
                &Paced { series: &flat },
                &Paced { series: &other },
                Some(41.0)
            )["verdict"],
            "below the clock's resolution"
        );
        flat["metrics"]["latency_ns"]["p50"] = json!(0.0);
        assert_eq!(
            class_beyond_noise(
                &Paced { series: &flat },
                &Paced { series: &other },
                Some(41.0)
            )["verdict"],
            "entry point's class faster"
        );
    }

    /// `always`: every candidate but T at every rate, whatever its latency (remeasure 2).
    #[test]
    fn a_control_series_can_be_asked_at_every_rate() {
        let p = Params {
            control_when: CONTROL_WHEN_ALWAYS.into(),
            rates: vec![120, 1000],
            ..params(&["idle"])
        };
        let series = vec![s("idle/A1/120hz", 1.0, 1.0, 0)];
        assert_eq!(
            control_needed(&series, &p, common::step_ns(120)),
            vec![
                (IDLE, "A1".to_owned(), vec![120, 1000]),
                (IDLE, "C2".to_owned(), vec![120, 1000])
            ]
        );
    }

    /// Contention out of the series: said so, as the other series.
    #[test]
    fn a_contention_not_run_says_so() {
        let p = Params {
            series: vec![PACED.into()],
            ..params(&["idle"])
        };
        let v = rule(&[s("idle/A1/60hz", 1.0, 1.0, 0)], &[], &p);
        assert_eq!(
            v[0]["contention"],
            "not run: 'contention' is not in T3DD_PREP_REVEIL_SERIES"
        );
    }

    /// Allocations not counted: no candidate is said to hold for want of them, nor to fail.
    #[test]
    fn allocations_not_counted_decide_nothing() {
        let p = Params {
            series: [PACED, CONTROL].map(str::to_owned).to_vec(),
            ..params(&["idle"])
        };
        let series = vec![
            s("idle/A1/60hz", 1.0, 1.0, 0),
            s("idle/C2/60hz", 1.0, 1.0, 0),
        ];
        let read = read_alone(&series);
        let v = candidates_rule(&read, &p, common::step_ns(120));
        assert_eq!(v[0]["allocates"], Value::Null);
        assert_eq!(v[0]["allocations"], bench_runner::NOT_MEASURED);
        assert_eq!(v[0]["holds"], Value::Null);
        assert_eq!(v[1]["holds"], false, "C2 takes a lock");
        let forms = forms_rule(&v, &[], &p);
        assert_eq!(
            forms["forms"][0]["has_a_candidate_that_holds"],
            bench_runner::NOT_MEASURED
        );
        assert_eq!(
            forms["forms"][0]["candidates_that_hold"],
            bench_runner::NOT_MEASURED
        );
        assert_eq!(
            forms["forms"][0]["candidates_that_hold_under_saturated_cores"],
            bench_runner::NOT_MEASURED
        );
        // Form C: C2 is set aside by its lock, decided: an empty list.
        assert_eq!(forms["forms"][2]["candidates_that_hold"], json!([]));
        assert_eq!(
            forms["poll_witness"]["never_kept"],
            bench_runner::NOT_MEASURED
        );
    }

    /// A form none of whose candidates was asked says so in its three fields (B1 not asked here).
    #[test]
    fn a_form_without_a_candidate_asked_says_so() {
        let p = params(&["idle", "saturated"]);
        let v = rule(&[s("idle/A1/60hz", 1.0, 1.0, 0)], &[], &p);
        let forms = forms_rule(&v, &[], &p);
        let b = &forms["forms"][1];
        assert_eq!(b["form"], "B");
        let said = "not measured: no candidate of the form in T3DD_PREP_REVEIL_CANDIDATES";
        assert_eq!(b["candidates_that_hold"], said);
        assert_eq!(b["has_a_candidate_that_holds"], said);
        assert_eq!(b["candidates_that_hold_under_saturated_cores"], said);
    }

    /// A control series and its replay each go first as often as the other.
    #[test]
    fn the_paired_launches_are_even() {
        assert_eq!(paired_runs(1), 2);
        assert_eq!(paired_runs(u64::MAX), u64::MAX);
        let launches = |series: &[&str]| {
            launches_of_the_wakes(
                &series.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
                3,
            )
        };
        assert_eq!(launches(&[PACED]), 3);
        assert_eq!(launches(&[PACED, CONTROL]), 4);
        assert_eq!(launches(&[CONTROL_SATURATED]), 4);
        assert_eq!(paired_runs(2), 2);
        assert_eq!(paired_runs(3), 4);
    }

    #[test]
    fn a_choice_of_series_never_takes_the_published_name() {
        let owned = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let whole = (owned(&CANDIDATES), owned(&LOADS), owned(&REST_FORMS));
        let parts = |list: &[&str]| variant_parts(&owned(list), &whole.0, &whole.1, &whole.2);
        let series = owned(&DEFAULT_SERIES);
        let one = |all: &[&str]| owned(&all[..1]);
        // Other series already have a name of their own: the one the sheet gives the remeasure.
        assert_eq!(
            variant_parts(
                &owned(&[PACED, CONTROL]),
                &one(&CANDIDATES),
                &one(&LOADS),
                &whole.2
            ),
            [PACED, CONTROL]
        );
        assert_eq!(
            variant_parts(&series, &one(&CANDIDATES), &whole.1, &whole.2),
            one(&CANDIDATES)
        );
        assert_eq!(
            variant_parts(&series, &whole.0, &one(&LOADS), &whole.2),
            one(&LOADS)
        );
        assert_eq!(
            variant_parts(&series, &whole.0, &whole.1, &one(&REST_FORMS)),
            one(&REST_FORMS)
        );
        assert!(parts(&DEFAULT_SERIES).is_empty());
        assert!(parts(&[REST, COUNTING_SERIES, CONTROL, CONTENTION, PACED]).is_empty());
        assert_eq!(
            bench_runner::variant_name(OUTPUT.get(), &parts(&[CONTROL_SATURATED, PACED, CONTROL])),
            "bench/resultats/P1/prep-commandes-reveil-paced-control-control-saturated.json"
        );
    }

    #[test]
    fn the_former_switches_say_where_the_series_went() {
        assert!(matches!(
            refuse_no_control_class(Some("none")),
            Err(Stop::Usage(m)) if m.contains("chosen by T3DD_PREP_REVEIL_SERIES")
        ));
        assert!(refuse_no_control_class(Some("standard")).is_ok());
        assert!(refuse_no_control_class(None).is_ok());
        // Both series that run a contention are named.
        assert!(matches!(
            refuse_no_contention(0, &[CONTENTION, COUNTING_SERIES]),
            Err(Stop::Usage(m)) if m.contains("'contention' and 'counting'")
        ));
        assert!(matches!(
            refuse_no_contention(0, &[COUNTING_SERIES]),
            Err(Stop::Usage(m)) if m.contains("'counting'")
        ));
        assert!(refuse_no_contention(8, &[CONTENTION]).is_ok());
        // Neither runs: nothing reads the setting.
        assert!(refuse_no_contention(0, &[]).is_ok());
    }

    #[test]
    fn a_form_at_rest_is_read_run_by_run() {
        let merged = json!({ "id": "rest/t/0conn", "info": { "form": "t" }, "runs": 3,
            "samples": { "cpu_ns": [1.0, 3.0, 100.0], "wall_ns": [1000.0, 1000.0, 1000.0],
                         "voluntary_switches": [1.0, 1.0, 1.0], "threads_of_process": [2.0, 2.0, 3.0],
                         "user_ns": [4.0, 1.0, 9.0] } });
        let r = rest_summary(&merged);
        assert_eq!(r["share_of_one_core"]["p50"], 0.003);
        assert_eq!(r["share_of_one_core"]["max"], 0.1);
        assert_eq!(r["threads_of_process_by_run"], json!([2, 2, 3]));
        assert_eq!(r["same_threads_every_run"], false);
        assert!(r.get("info_by_run").is_none());
        assert_eq!(r["user_ns"]["by_run"], json!([4.0, 1.0, 9.0]));
        assert_eq!(r["user_ns"]["p50"], 4.0);
        let forms = forms_rule(&[], &[r], &params(&["idle"]));
        assert_eq!(forms["poll_witness"]["never_kept"], true);
    }

    /// The tail of the contention is that of the blocks, never divided; the median and the
    /// mean block give the mean cost of a call.
    #[test]
    fn contention_blocks_keep_their_tail() {
        let merged = vec![json!({ "id": "contention/A1/8threads",
            "samples": { "block_ns": [10.0, 100.0], "refused_block_ns": [] } })];
        let shares = shares_under_one_step(&merged, Some(41.0));
        assert_eq!(shares["contention/A1/8threads"], 0.5);
        let per = mean_per_call(&json!({ "p50": 64.0, "mean": 96.0, "p99": 320.0 }), 32.0);
        assert_eq!(per["median_block"], 2.0);
        assert_eq!(per["mean_block"], 3.0);
        assert!(per.get("p99").is_none());
        let p = params(&["idle"]);
        let blocks = json!({ "p50": 64.0, "mean": 96.0, "p99": 320.0, "p999": 400.0,
                             "max": 10_000.0 });
        let series = vec![json!({ "id": "contention/A1/8threads",
            "info": { "calls_per_block": 32 },
            "metrics": { "block_ns": blocks, "refused_block_ns": { "count": 0 } } })];
        let read = read_alone(&series);
        let c = contention_of(&read, &p, "A1");
        assert_eq!(c["block_ns_all_given"]["p99"], 320.0);
        assert_eq!(c["block_ns_all_given"]["max"], 10_000.0);
        assert_eq!(c["mean_per_call_ns_all_given"]["median_block"], 2.0);
    }

    /// A reallocation, with no new allocation, allocates: the candidate does
    /// not hold, and its reallocations are published; a count missing allocates too.
    #[test]
    fn a_reallocation_is_an_allocation() {
        let p = params(&["idle"]);
        let series = vec![s("idle/A1/60hz", 1.0, 1.0, 0)];
        let grown = vec![
            json!({ "id": "idle/A1/1000hz", "info": { "candidate": "A1" },
            "counters": { "allocations_all_threads": 0, "reallocations_all_threads": 1 } }),
        ];
        let read = Read {
            counted: &grown,
            ..read_alone(&series)
        };
        let v = candidates_rule(&read, &p, common::step_ns(120));
        assert_eq!(v[0]["allocates"], true);
        assert_eq!(v[0]["holds"], false);
        assert_eq!(v[0]["allocations"][0]["reallocations_all_threads"], 1);
        assert!(!allocates_in(&json!({
            "allocations_all_threads": 0, "reallocations_all_threads": 0 })));
        assert!(allocates_in(&json!({ "allocations_all_threads": 0 })));
        assert!(allocates_in(&json!({
            "allocations_all_threads": 2, "reallocations_all_threads": 0 })));
    }

    /// Idle cores not measured: no verdict on them, never « does not hold » for want of them.
    #[test]
    fn idle_cores_not_measured_give_no_verdict() {
        let p = params(&["saturated"]);
        let v = rule(&[s("saturated/A1/60hz", 1.0, 1.0, 0)], &[], &p);
        assert_eq!(v[0]["holds"], Value::Null);
        assert_eq!(v[0]["waker_p99_at_most_5_us"], Value::Null);
        assert_eq!(v[0]["latency_p99_at_most_100_us"], Value::Null);
        assert_eq!(v[0]["rates"][0]["idle"], bench_runner::NOT_MEASURED);
        assert_eq!(v[1]["holds"], false, "C2 takes a lock");
        assert_eq!(
            v[0]["control"]["idle"],
            "not run: the idle cores are not measured"
        );
        let forms = forms_rule(&v, &[], &p);
        assert_eq!(
            forms["forms"][0]["candidates_that_hold"],
            bench_runner::NOT_MEASURED
        );
        assert_eq!(
            forms["forms"][0]["has_a_candidate_that_holds"],
            bench_runner::NOT_MEASURED
        );
        assert_eq!(
            forms["forms"][0]["candidates_that_hold_under_saturated_cores"],
            bench_runner::NOT_MEASURED
        );
    }
}
