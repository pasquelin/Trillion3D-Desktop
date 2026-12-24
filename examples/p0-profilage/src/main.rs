//! P0 example: a small frame loop instrumented for the Tracy profiler.
//!
//! The main thread runs frames made of nested zones, plots the duration of each frame
//! and marks its end. Named worker threads run zones of their own beside it. Nothing here
//! is engine logic: the work is plain arithmetic, there to give the zones a width.
//!
//! The example runs from a terminal, without interaction, and prints one line of JSON on
//! its standard output when it ends. Every value of a run is an option with a default:
//! `cargo run -p p0-profilage -- --help` lists them.
//!
//! ```text
//! cargo run -p p0-profilage --profile profiling --features instrumentation
//! ```
//!
//! Without `--features instrumentation` the same loop runs and nothing is recorded.
//!
//! A capture holds what the profiler received while the program ran: nothing keeps the
//! program alive once its last frame is done, and the profiler must find the example
//! listening. The example is started first, told to wait for the profiler with
//! `--wait-for-profiler-ms`; shortly after it has printed its first line, the profiler is
//! connected, or the capture started, within that time. A capture tool that gives up is
//! started again: the example waits until that time is over. Where the profiler connects
//! is said by `--help`, and by that first line.

use std::env;
use std::env::consts::EXE_SUFFIX;
use std::ffi::OsStr;
use std::fmt;
use std::hint::black_box;
use std::io::{self, Write};
use std::num::NonZeroU16;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use t3dd_profiling::{
    INSTRUMENTED, TRACY_ADDRESS, TRACY_FIRST_PORT, TRACY_PORT_ATTEMPTS, TRACY_PORT_VARIABLE,
    TRACY_PROTOCOL_VERSION, TRACY_RELEASE, cpu_zone, is_profiler_connected, let_last_events_leave,
    mark_frame, name_current_thread, plot, start_client,
};

/// Name of this program in its messages and in its result.
const PROGRAM: &str = "p0-profilage";

const FRAMES_OPTION: &str = "--frames";
const FRAME_MICROS_OPTION: &str = "--frame-micros";
const WORKERS_OPTION: &str = "--workers";
const WORK_STEPS_OPTION: &str = "--work-steps";
const WAIT_FOR_PROFILER_OPTION: &str = "--wait-for-profiler-ms";
const PROFILER_POLL_OPTION: &str = "--profiler-poll-ms";
const HELP_OPTION: &str = "--help";

/// Name of the command-line capture tool of Tracy, for the command `--help` shows.
const CAPTURE_TOOL: &str = "tracy-capture";

/// The Cargo feature that records, and the Cargo profile that keeps the symbols the
/// profiler needs, for the messages that say how to build an instrumented run.
const INSTRUMENTATION_FEATURE: &str = "instrumentation";
const PROFILING_PROFILE: &str = "profiling";

// The exit statuses of a run that could not start a worker thread (`FAILED`), and of a command
// line this program does not understand (`USAGE`): those of every program of the engine.
use t3dd_base::exit_status;

/// Fixed (format): the width of the column of the options in the list `--help` prints, the
/// longest option of the column and two spaces.
const OPTION_COLUMN: usize = 28;
/// Fixed (format): the width of the column of the meanings in the list `--help` prints, the
/// longest meaning of the column and two spaces.
const MEANING_COLUMN: usize = 48;

/// Fixed (math): the milliseconds of a second, for the plot of frame durations.
const MILLISECONDS_PER_SECOND: f64 = 1_000.0;

/// Setting default (p0_profilage.frames): the frames of a bare run, 300 frames of
/// [`DEFAULT_FRAME_MICROS`]: five seconds at the pace of a 60 Hz display, long enough to watch
/// the capture arrive in the profiler, short enough for an automated run.
pub const DEFAULT_FRAMES: u32 = 300;

/// Setting default (p0_profilage.frame_micros): the duration of a frame of a bare run, in
/// microseconds: the period of a 60 Hz display.
pub const DEFAULT_FRAME_MICROS: u32 = 16_667;

/// Setting default (p0_profilage.workers): the worker threads of a bare run, 2: the least that
/// shows several named threads side by side.
pub const DEFAULT_WORKERS: u32 = 2;

/// Setting default (p0_profilage.work_steps): the additions of a piece of work of a bare run,
/// 200 000: enough for a zone to have a visible width. The exact number has no importance.
pub const DEFAULT_WORK_STEPS: u32 = 200_000;

/// Setting default (p0_profilage.wait_for_profiler_ms): no wait for a profiler in a bare run: a
/// run that nobody watches ends as soon as one that is watched.
pub const DEFAULT_WAIT_FOR_PROFILER_MILLIS: u32 = 0;

/// Setting default (p0_profilage.profiler_poll_ms): the pause between two looks at the
/// connection of the profiler while the run waits for one, 10 ms: it only bounds how late the
/// run notices that a profiler has arrived, and costs a wake of a core a hundred times a
/// second at most.
pub const DEFAULT_PROFILER_POLL_MILLIS: u32 = 10;

/// Setting bound (p0_profilage.profiler_poll_ms): the least pause between two looks at the
/// connection of the profiler, 1 ms: with none, the wait turns a core without rest.
pub const LEAST_PROFILER_POLL_MILLIS: u32 = 1;

/// The least value the option `option` takes: [`LEAST_PROFILER_POLL_MILLIS`] for the pause
/// between two looks, none above 0 for the others.
fn least_of(option: &str) -> u32 {
    if option == PROFILER_POLL_OPTION {
        LEAST_PROFILER_POLL_MILLIS
    } else {
        u32::MIN
    }
}

/// What a run does. Every value has a default and an option on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Settings {
    /// Frames the main loop runs before the program ends.
    frames: u32,
    /// Duration of one frame, in microseconds: the main loop waits out what its work
    /// leaves of it.
    frame_micros: u32,
    /// Worker threads running beside the main loop.
    workers: u32,
    /// Additions one simulated piece of work performs.
    work_steps: u32,
    /// Longest wait for a profiler before the first frame, in milliseconds.
    wait_for_profiler_millis: u32,
    /// Pause between two looks at the connection of the profiler while the run waits for
    /// one, in milliseconds.
    profiler_poll_millis: u32,
}

impl Settings {
    /// The run of a bare `p0-profilage`: each value the default its constant says.
    const DEFAULT: Self = Self {
        frames: DEFAULT_FRAMES,
        frame_micros: DEFAULT_FRAME_MICROS,
        workers: DEFAULT_WORKERS,
        work_steps: DEFAULT_WORK_STEPS,
        wait_for_profiler_millis: DEFAULT_WAIT_FOR_PROFILER_MILLIS,
        profiler_poll_millis: DEFAULT_PROFILER_POLL_MILLIS,
    };
}

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    Run(Settings),
    Help,
}

/// A command line this program does not understand.
#[derive(Debug, PartialEq, Eq)]
enum UsageError {
    UnknownOption(String),
    MissingValue {
        option: &'static str,
    },
    InvalidValue {
        option: &'static str,
        value: String,
    },
    /// A pause of zero between two looks: the wait would turn a core without rest.
    NoPause {
        option: &'static str,
    },
}

impl fmt::Display for UsageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption(option) => {
                write!(
                    formatter,
                    "unknown option `{option}`: `{HELP_OPTION}` lists the options"
                )
            }
            Self::MissingValue { option } => {
                write!(
                    formatter,
                    "option `{option}` needs a value: write `{option} <number>`"
                )
            }
            Self::InvalidValue { option, value } => write!(
                formatter,
                "`{value}` is not a value for `{option}`: give a whole number from {} to {}",
                least_of(option),
                u32::MAX,
            ),
            Self::NoPause { option } => write!(
                formatter,
                "`{option}` takes at least {}: with none, the wait turns a core without rest",
                least_of(option),
            ),
        }
    }
}

/// A run that could not go through.
#[derive(Debug)]
enum RunError {
    WorkerNotStarted {
        index: u32,
        source: io::Error,
    },
    /// The standard output takes no more (its reader closed it, a full disk): the run went
    /// through, its result did not come out.
    NotPrinted(io::Error),
}

impl fmt::Display for RunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorkerNotStarted { index, source } => write!(
                formatter,
                "cannot start worker thread {index} ({source}): lower `{WORKERS_OPTION}`",
            ),
            Self::NotPrinted(source) => {
                write!(formatter, "cannot write to the standard output: {source}")
            }
        }
    }
}

/// Reads the arguments that follow the program name.
fn parse_request(arguments: &[String]) -> Result<Request, UsageError> {
    let mut settings = Settings::DEFAULT;
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        let (option, target) = match argument.as_str() {
            HELP_OPTION => return Ok(Request::Help),
            FRAMES_OPTION => (FRAMES_OPTION, &mut settings.frames),
            FRAME_MICROS_OPTION => (FRAME_MICROS_OPTION, &mut settings.frame_micros),
            WORKERS_OPTION => (WORKERS_OPTION, &mut settings.workers),
            WORK_STEPS_OPTION => (WORK_STEPS_OPTION, &mut settings.work_steps),
            WAIT_FOR_PROFILER_OPTION => (
                WAIT_FOR_PROFILER_OPTION,
                &mut settings.wait_for_profiler_millis,
            ),
            PROFILER_POLL_OPTION => (PROFILER_POLL_OPTION, &mut settings.profiler_poll_millis),
            unknown => return Err(UsageError::UnknownOption(unknown.to_owned())),
        };
        let Some(value) = remaining.next() else {
            return Err(UsageError::MissingValue { option });
        };
        *target = value.parse().map_err(|_| UsageError::InvalidValue {
            option,
            value: value.clone(),
        })?;
    }
    if settings.profiler_poll_millis < LEAST_PROFILER_POLL_MILLIS {
        return Err(UsageError::NoPause {
            option: PROFILER_POLL_OPTION,
        });
    }
    Ok(Request::Run(settings))
}

/// One line of the option list of `--help`: the option, what it sets, its default.
fn option_line(option: &str, meaning: &str, default: u32) -> String {
    let usage = format!("{option} <n>");
    format!("  {usage:<OPTION_COLUMN$}{meaning:<MEANING_COLUMN$}[default: {default}]\n")
}

fn help() -> String {
    let defaults = Settings::DEFAULT;
    let options = [
        option_line(FRAMES_OPTION, "frames to run", defaults.frames),
        option_line(
            FRAME_MICROS_OPTION,
            "duration of a frame, in microseconds",
            defaults.frame_micros,
        ),
        option_line(
            WORKERS_OPTION,
            "worker threads beside the main loop",
            defaults.workers,
        ),
        option_line(
            WORK_STEPS_OPTION,
            "additions per simulated piece of work",
            defaults.work_steps,
        ),
        option_line(
            WAIT_FOR_PROFILER_OPTION,
            "longest wait for a profiler, in milliseconds",
            defaults.wait_for_profiler_millis,
        ),
        option_line(
            PROFILER_POLL_OPTION,
            &format!("pause between looks for a profiler, at least {LEAST_PROFILER_POLL_MILLIS}"),
            defaults.profiler_poll_millis,
        ),
    ]
    .concat();
    let address = profiler_address(None);
    format!(
        "{PROGRAM}: a frame loop whose zones, plot, thread names and frame marks show in Tracy.

Usage: {PROGRAM} [options]

Options, where <n> is a whole number:
{options}  {HELP_OPTION:<OPTION_COLUMN$}print this text

Result: one line of JSON on the standard output. Exit status {usage} for a command
line that is not understood, {failed} for a run that could not start, or whose result could
not be written.

To see the run in Tracy, build with `--features {INSTRUMENTATION_FEATURE}` and use the
profiler of Tracy {TRACY_RELEASE} (protocol {TRACY_PROTOCOL_VERSION}). The run listens on:
  {address}
Set {TRACY_PORT_VARIABLE} to give it a port of its own.

The capture holds what the profiler received while the program ran, and the profiler
must find the run listening. Two steps, in two terminals:

1. Start the run, told to wait for the profiler up to <n> milliseconds, with Cargo:
     {TRACY_PORT_VARIABLE}=<port> cargo run -p {PROGRAM} --profile {PROFILING_PROFILE} \\
       --features {INSTRUMENTATION_FEATURE} -- {WAIT_FOR_PROFILER_OPTION} <n>
   or with the executable Cargo built, target/{PROFILING_PROFILE}/{PROGRAM}{EXE_SUFFIX},
   given the same variable and option.
2. Shortly after the run has printed its first line, connect the profiler or start the
   capture, within those <n> milliseconds:
     {CAPTURE_TOOL} -o <file> -a {TRACY_ADDRESS} -p <port> -f
   If the capture tool gives up, start it again: the run waits until those <n>
   milliseconds are over.",
        usage = exit_status::USAGE,
        failed = exit_status::FAILED,
    )
}

/// A stand-in for real work: `steps` additions the compiler may not fold or skip.
fn busy_work(steps: u32) {
    let mut sum = 0_u64;
    for step in 0..steps {
        sum = black_box(sum.wrapping_add(u64::from(step)));
    }
}

/// A fixed cadence: turn after turn, a deadline one period after the one before.
///
/// Deadlines are counted from one another, not from the moment a turn happens to end: a
/// wait that ends late shortens the turn that follows instead of delaying every turn
/// after it.
struct Cadence {
    period: Duration,
    deadline: Instant,
}

impl Cadence {
    /// A cadence whose first turn begins at `start`.
    fn starting_at(start: Instant, period: Duration) -> Self {
        Self {
            period,
            deadline: start,
        }
    }

    /// Begins a turn at `now` and returns its deadline.
    ///
    /// A loop more than one period late does not catch up, which would run its next turns
    /// back to back: it counts again from `now`.
    fn begin_turn(&mut self, now: Instant) -> Instant {
        if now.saturating_duration_since(self.deadline) > self.period {
            self.deadline = now;
        }
        self.deadline += self.period;
        self.deadline
    }
}

/// The main loop: frames of nested zones, one plot point and one frame mark each.
fn run_frames(settings: Settings, frame_duration: Duration) {
    let mut frame_start = Instant::now();
    let mut cadence = Cadence::starting_at(frame_start, frame_duration);
    for _ in 0..settings.frames {
        let deadline = cadence.begin_turn(frame_start);
        {
            let _frame_zone = cpu_zone!("frame");
            {
                let _simulate_zone = cpu_zone!("simulate");
                busy_work(settings.work_steps);
            }
            {
                let _prepare_zone = cpu_zone!("prepare render");
                busy_work(settings.work_steps);
            }
            {
                // Stands for the wait on the display: the example has none.
                let _wait_zone = cpu_zone!("wait for next frame");
                thread::sleep(deadline.saturating_duration_since(Instant::now()));
            }
        }
        // The clock is read twice per frame: above, to know how long to wait, and here.
        // The end of a frame is the start of the next, so that the plot and the frame
        // mark count in the pace.
        let frame_end = Instant::now();
        plot!(
            "frame time (ms)",
            frame_end.duration_since(frame_start).as_secs_f64() * MILLISECONDS_PER_SECOND
        );
        mark_frame();
        frame_start = frame_end;
    }
}

/// A worker: one zone of work per frame duration, until the main loop is done.
///
/// Its jobs follow deadlines one frame duration apart, as the frames of the main loop do,
/// so that its zones do not drift against the frame marks. Between two jobs it rests
/// parked: the main loop wakes it as soon as it is done, instead of waiting out its rest.
fn run_worker(work_steps: u32, frame_duration: Duration, main_loop_done: &AtomicBool) {
    // The thread was named when it was spawned: no second copy of its name to build.
    name_current_thread(thread::current().name().unwrap_or_default());
    let mut turn_start = Instant::now();
    let mut cadence = Cadence::starting_at(turn_start, frame_duration);
    while !main_loop_done.load(Ordering::Relaxed) {
        let deadline = cadence.begin_turn(turn_start);
        {
            let _job_zone = cpu_zone!("worker job");
            busy_work(work_steps);
        }
        turn_start = rest_until(deadline, main_loop_done);
    }
}

/// Parks the calling thread until `deadline`, or until `stop` is raised and the thread
/// unparked. Returns the instant the rest ended at.
fn rest_until(deadline: Instant, stop: &AtomicBool) -> Instant {
    loop {
        let now = Instant::now();
        let rest = deadline.saturating_duration_since(now);
        if rest.is_zero() || stop.load(Ordering::Relaxed) {
            return now;
        }
        // Parking may end early, with no one having asked: hence the loop.
        thread::park_timeout(rest);
    }
}

/// Tells the workers that the main loop is done, and wakes them out of their rest.
fn release_workers(main_loop_done: &AtomicBool, workers: &[thread::ScopedJoinHandle<'_, ()>]) {
    // The flag first: a worker woken before it is raised would go back to rest.
    main_loop_done.store(true, Ordering::Relaxed);
    for worker in workers {
        worker.thread().unpark();
    }
}

/// Waits until a profiler is connected, for `limit` at the longest, looking every `poll`.
///
/// Without instrumentation no profiler can ever connect: there is nothing to wait for.
fn wait_for_profiler(limit: Duration, poll: Duration) {
    if !INSTRUMENTED {
        return;
    }
    let wait_start = Instant::now();
    while !is_profiler_connected() && wait_start.elapsed() < limit {
        // Never past the limit: the last look is at its end.
        thread::sleep(poll.min(limit.saturating_sub(wait_start.elapsed())));
    }
}

/// Where a profiler finds this run, as far as the run itself can tell: the client does
/// not say which port it took.
///
/// `port_variable` is the value of the environment variable that gives the client one
/// port to listen on, when that variable is set, text or not.
fn profiler_address(port_variable: Option<&OsStr>) -> String {
    let Some(value) = port_variable.map(OsStr::to_string_lossy) else {
        return format!(
            "{TRACY_ADDRESS}, on the first free port of the {TRACY_PORT_ATTEMPTS} from \
             {TRACY_FIRST_PORT} up"
        );
    };
    match value.parse::<NonZeroU16>() {
        Ok(port) => format!("{TRACY_ADDRESS}, port {port}"),
        // The client reads the variable more loosely than a port number is written: what
        // it makes of such a value is not guessed here.
        Err(_) => format!(
            "{TRACY_ADDRESS}, on the port the client reads in `{TRACY_PORT_VARIABLE}={value}`"
        ),
    }
}

/// Runs the workers and the main loop, and returns once every thread has ended.
fn run(settings: Settings) -> Result<(), RunError> {
    start_client();
    name_current_thread("main");
    wait_for_profiler(
        Duration::from_millis(u64::from(settings.wait_for_profiler_millis)),
        Duration::from_millis(u64::from(settings.profiler_poll_millis)),
    );
    let frame_duration = Duration::from_micros(u64::from(settings.frame_micros));
    let main_loop_done = &AtomicBool::new(false);
    thread::scope(|scope| {
        // The workers are kept one by one: those already started must be woken at the
        // end even when a later one could not start.
        let mut workers = Vec::new();
        let mut failure = None;
        for index in 0..settings.workers {
            let worker = thread::Builder::new()
                .name(format!("worker {index}"))
                .spawn_scoped(scope, move || {
                    run_worker(settings.work_steps, frame_duration, main_loop_done);
                });
            match worker {
                Ok(worker) => workers.push(worker),
                Err(source) => {
                    failure = Some(RunError::WorkerNotStarted { index, source });
                    break;
                }
            }
        }
        if failure.is_none() {
            run_frames(settings, frame_duration);
        }
        // In every case, a worker that could not start included: the workers that did
        // start are released before the failure is reported. The scope ends when they
        // have all returned.
        release_workers(main_loop_done, &workers);
        failure.map_or(Ok(()), Err)
    })
}

/// The result of a run, as one line of JSON.
fn summary(settings: Settings) -> String {
    let (tracy_release, tracy_protocol) = if INSTRUMENTED {
        (
            format!("\"{TRACY_RELEASE}\""),
            TRACY_PROTOCOL_VERSION.to_string(),
        )
    } else {
        ("null".to_owned(), "null".to_owned())
    };
    format!(
        "{{\"example\":\"{PROGRAM}\",\"instrumentation\":{INSTRUMENTED},\
         \"tracy_release\":{tracy_release},\"tracy_protocol\":{tracy_protocol},\
         \"profiler_connected\":{},\"frames\":{},\"frame_micros\":{},\"workers\":{},\
         \"work_steps\":{},\"wait_for_profiler_ms\":{},\"profiler_poll_ms\":{}}}",
        is_profiler_connected(),
        settings.frames,
        settings.frame_micros,
        settings.workers,
        settings.work_steps,
        settings.wait_for_profiler_millis,
        settings.profiler_poll_millis,
    )
}

/// Prints `text` and a line break on the standard output. A `println!` would stop the program
/// on a reader that closed it; here the run ends with its status instead.
fn print(text: &str) -> Result<(), RunError> {
    let mut output = io::stdout().lock();
    writeln!(output, "{text}")
        .and_then(|()| output.flush())
        .map_err(RunError::NotPrinted)
}

/// Says `text` on the error output, after the name of the program. An error output that takes
/// nothing more leaves the run as it is: there is nowhere left to say it, and the status still
/// tells how the run ended.
fn say(text: &str) {
    let _unsaid = writeln!(io::stderr(), "{PROGRAM}: {text}");
}

/// The status of a run that ended as `ended`, its failure said.
fn status_of(ended: Result<(), RunError>) -> ExitCode {
    match ended {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            say(&error.to_string());
            ExitCode::from(exit_status::FAILED)
        }
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let settings = match parse_request(&arguments) {
        Ok(Request::Run(settings)) => settings,
        Ok(Request::Help) => return status_of(print(&help())),
        Err(error) => {
            say(&error.to_string());
            return ExitCode::from(exit_status::USAGE);
        }
    };

    if INSTRUMENTED {
        say(&format!(
            "instrumentation on. Open the profiler of Tracy {TRACY_RELEASE} \
             (protocol {TRACY_PROTOCOL_VERSION}) and connect it to {}.",
            profiler_address(env::var_os(TRACY_PORT_VARIABLE).as_deref()),
        ));
    } else {
        say(&format!(
            "instrumentation off, nothing is recorded. Build with \
             `--features {INSTRUMENTATION_FEATURE}` to record."
        ));
    }

    let status = status_of(run(settings).and_then(|()| print(&summary(settings))));
    // Every event of the run has been emitted, and the result is out without waiting:
    // before the process ends, the profiler client is given the time to send the last
    // events.
    let_last_events_leave();
    status
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::io;
    use std::sync::atomic::AtomicBool;
    use std::thread;
    use std::time::{Duration, Instant};

    use t3dd_profiling::{TRACY_ADDRESS, TRACY_FIRST_PORT, TRACY_PORT_VARIABLE};

    use super::{
        Cadence, FRAME_MICROS_OPTION, FRAMES_OPTION, HELP_OPTION, PROFILER_POLL_OPTION, Request,
        Settings, UsageError, WAIT_FOR_PROFILER_OPTION, WORK_STEPS_OPTION, WORKERS_OPTION,
        parse_request, profiler_address, release_workers, rest_until, run_worker,
    };

    /// A period for the cadence tests. Any length would do: no test waits it out.
    const PERIOD: Duration = Duration::from_millis(10);
    /// A lateness shorter than [`PERIOD`].
    const SLIGHTLY_LATE: Duration = Duration::from_millis(3);

    /// A rest no test may wait out: far longer than a thread takes to start and to end on
    /// the slowest machine, so that a worker left to its rest cannot pass for a slow one.
    const LONG_REST: Duration = Duration::from_secs(30);
    /// Time given to a worker to do its first job and begin its rest. If a worker is
    /// slower than that, the test passes all the same, by the path of a worker that finds
    /// the main loop already done.
    const TIME_TO_BEGIN_A_REST: Duration = Duration::from_millis(50);
    /// A rest short enough to be waited out by a test.
    const SHORT_REST: Duration = Duration::from_millis(20);

    fn arguments(words: &[&str]) -> Vec<String> {
        words.iter().map(|&word| word.to_owned()).collect()
    }

    #[test]
    fn no_argument_runs_the_defaults() {
        assert_eq!(parse_request(&[]), Ok(Request::Run(Settings::DEFAULT)));
    }

    #[test]
    fn every_setting_has_its_option() {
        let command_line = arguments(&[
            FRAMES_OPTION,
            "7",
            FRAME_MICROS_OPTION,
            "250",
            WORKERS_OPTION,
            "3",
            WORK_STEPS_OPTION,
            "11",
            WAIT_FOR_PROFILER_OPTION,
            "1500",
            PROFILER_POLL_OPTION,
            "4",
        ]);
        let expected = Settings {
            frames: 7,
            frame_micros: 250,
            workers: 3,
            work_steps: 11,
            wait_for_profiler_millis: 1500,
            profiler_poll_millis: 4,
        };
        assert_eq!(parse_request(&command_line), Ok(Request::Run(expected)));
    }

    #[test]
    fn an_option_given_twice_keeps_its_last_value() {
        let command_line = arguments(&[FRAMES_OPTION, "7", FRAMES_OPTION, "9"]);
        let expected = Settings {
            frames: 9,
            ..Settings::DEFAULT
        };
        assert_eq!(parse_request(&command_line), Ok(Request::Run(expected)));
    }

    #[test]
    fn help_wins_over_the_options_before_it() {
        let command_line = arguments(&[FRAMES_OPTION, "7", HELP_OPTION]);
        assert_eq!(parse_request(&command_line), Ok(Request::Help));
    }

    #[test]
    fn an_unknown_option_is_refused() {
        let command_line = arguments(&["--speed", "7"]);
        assert_eq!(
            parse_request(&command_line),
            Err(UsageError::UnknownOption("--speed".to_owned())),
        );
    }

    #[test]
    fn an_option_without_a_value_is_refused() {
        let command_line = arguments(&[WORKERS_OPTION]);
        assert_eq!(
            parse_request(&command_line),
            Err(UsageError::MissingValue {
                option: WORKERS_OPTION
            }),
        );
    }

    #[test]
    fn a_value_that_is_not_a_whole_number_is_refused() {
        for value in ["-1", "1.5", "many", "4294967296", ""] {
            let command_line = arguments(&[FRAMES_OPTION, value]);
            assert_eq!(
                parse_request(&command_line),
                Err(UsageError::InvalidValue {
                    option: FRAMES_OPTION,
                    value: value.to_owned()
                }),
            );
        }
    }

    #[test]
    fn a_pause_of_zero_between_two_looks_is_refused() {
        let command_line = arguments(&[PROFILER_POLL_OPTION, "0"]);
        let refused = UsageError::NoPause {
            option: PROFILER_POLL_OPTION,
        };
        let said = refused.to_string();
        assert_eq!(parse_request(&command_line), Err(refused));
        assert!(said.contains("at least 1"), "{said}");
    }

    #[test]
    fn an_error_says_what_to_write_instead() {
        let missing = UsageError::MissingValue {
            option: FRAMES_OPTION,
        }
        .to_string();
        assert!(missing.contains("--frames <number>"), "{missing}");
        let invalid = UsageError::InvalidValue {
            option: FRAMES_OPTION,
            value: "many".to_owned(),
        }
        .to_string();
        assert!(invalid.contains("from 0 to 4294967295"), "{invalid}");
        // The pause between two looks takes at least 1: its error says so.
        let pause = UsageError::InvalidValue {
            option: PROFILER_POLL_OPTION,
            value: "often".to_owned(),
        }
        .to_string();
        assert!(pause.contains("from 1 to 4294967295"), "{pause}");
        let unknown = UsageError::UnknownOption("--speed".to_owned()).to_string();
        assert!(unknown.contains("--help"), "{unknown}");
    }

    #[test]
    fn a_turn_that_begins_late_does_not_delay_the_turns_after_it() {
        let start = Instant::now();
        let mut cadence = Cadence::starting_at(start, PERIOD);
        assert_eq!(cadence.begin_turn(start), start + PERIOD);
        assert_eq!(
            cadence.begin_turn(start + PERIOD + SLIGHTLY_LATE),
            start + 2 * PERIOD,
        );
        // Late by exactly one period: still caught up, the turn has no time left.
        assert_eq!(cadence.begin_turn(start + 3 * PERIOD), start + 3 * PERIOD);
    }

    #[test]
    fn a_cadence_more_than_one_period_late_counts_again_from_now() {
        let start = Instant::now();
        let mut cadence = Cadence::starting_at(start, PERIOD);
        assert_eq!(cadence.begin_turn(start), start + PERIOD);
        let late = start + 2 * PERIOD + SLIGHTLY_LATE;
        assert_eq!(cadence.begin_turn(late), late + PERIOD);
        assert_eq!(cadence.begin_turn(late + PERIOD), late + 2 * PERIOD);
    }

    #[test]
    fn a_cadence_without_a_period_never_waits() {
        let start = Instant::now();
        let mut cadence = Cadence::starting_at(start, Duration::ZERO);
        assert_eq!(cadence.begin_turn(start), start);
        let later = start + SLIGHTLY_LATE;
        assert_eq!(cadence.begin_turn(later), later);
    }

    #[test]
    fn a_rest_lasts_until_its_deadline_when_nothing_ends_it() {
        let never_raised = AtomicBool::new(false);
        let deadline = Instant::now() + SHORT_REST;
        assert!(rest_until(deadline, &never_raised) >= deadline);
    }

    #[test]
    fn a_resting_worker_ends_as_soon_as_it_is_released() -> io::Result<()> {
        let main_loop_done = AtomicBool::new(false);
        let start = Instant::now();
        thread::scope(|scope| {
            let worker = thread::Builder::new()
                .spawn_scoped(scope, || run_worker(1, LONG_REST, &main_loop_done))?;
            thread::sleep(TIME_TO_BEGIN_A_REST);
            release_workers(&main_loop_done, &[worker]);
            Ok::<(), io::Error>(())
        })?;
        let elapsed = start.elapsed();
        assert!(
            elapsed < LONG_REST,
            "the worker ended after {elapsed:?}: it waited out its rest of {LONG_REST:?}"
        );
        Ok(())
    }

    #[test]
    fn the_run_says_where_a_profiler_finds_it() {
        let searched = profiler_address(None);
        assert!(
            searched.starts_with(&format!("{TRACY_ADDRESS}, ")),
            "{searched}"
        );
        assert!(
            searched.contains(&format!("from {TRACY_FIRST_PORT} up")),
            "{searched}"
        );

        assert_eq!(
            profiler_address(Some(OsStr::new("9000"))),
            format!("{TRACY_ADDRESS}, port 9000")
        );

        // Not a port number: the run does not guess what the client makes of it.
        for unclear in ["0", "many", "", "70000"] {
            let said = profiler_address(Some(OsStr::new(unclear)));
            assert!(
                said.ends_with(&format!("`{TRACY_PORT_VARIABLE}={unclear}`")),
                "{said}"
            );
        }
    }

    /// A value that is not text is set all the same: the client reads it, and the message must
    /// not send the profiler to the ports of a client that was given none.
    #[cfg(unix)]
    #[test]
    fn a_port_that_is_not_text_is_not_read_as_absent() {
        use std::os::unix::ffi::OsStrExt;

        let said = profiler_address(Some(OsStr::from_bytes(b"90\xff")));
        assert!(said.contains(TRACY_PORT_VARIABLE), "{said}");
        assert_ne!(said, profiler_address(None));
    }
}
