//! P0 example: a small frame loop instrumented for the Tracy profiler.
//!
//! The main thread runs frames made of nested zones, plots the duration of each frame
//! and marks its end. Named worker threads run zones of their own beside it. Nothing here
//! is engine logic: the work is plain arithmetic, there to give the zones a width.
//!
//! The example runs from a terminal, without interaction, and prints one line of JSON on
//! its standard output when it ends. Every value of a run is an option with a default:
//! `p0-profilage --help` lists them.
//!
//! ```text
//! cargo run -p p0-profilage --profile profiling --features instrumentation
//! ```
//!
//! Without `--features instrumentation` the same loop runs and nothing is recorded.
//!
//! A capture holds what the profiler received while the program ran: nothing keeps the
//! program alive once its last frame is done. Either the profiler is already waiting for
//! `127.0.0.1` when the example starts, or the example is told to wait for it with
//! `--wait-for-profiler-ms`.

use std::fmt;
use std::hint::black_box;
use std::io;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use t3dd_profiling::{
    INSTRUMENTED, TRACY_PROTOCOL_VERSION, TRACY_RELEASE, cpu_zone, is_profiler_connected,
    mark_frame, name_current_thread, plot,
};

/// Name of this program in its messages and in its result.
const PROGRAM: &str = "p0-profilage";

const FRAMES_OPTION: &str = "--frames";
const FRAME_MICROS_OPTION: &str = "--frame-micros";
const WORKERS_OPTION: &str = "--workers";
const WORK_STEPS_OPTION: &str = "--work-steps";
const WAIT_FOR_PROFILER_OPTION: &str = "--wait-for-profiler-ms";
const HELP_OPTION: &str = "--help";

/// Exit status of a run that could not start a worker thread.
const EXIT_RUN_FAILED: u8 = 1;
/// Exit status of a command line this program does not understand.
const EXIT_USAGE: u8 = 2;

/// Widths of the two text columns of the option list `--help` prints: each is the longest
/// text of its column and two spaces.
const OPTION_COLUMN: usize = 28;
const MEANING_COLUMN: usize = 46;

/// Unit conversion, for the plot of frame durations.
const MILLISECONDS_PER_SECOND: f64 = 1_000.0;

/// Pause between two looks at the profiler connection while the run waits for one. Not an
/// option: it only bounds how late the run notices that a profiler has arrived.
const PROFILER_POLL_PERIOD: Duration = Duration::from_millis(10);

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
}

impl Settings {
    /// The run of a bare `p0-profilage`.
    ///
    /// - 300 frames of 16 667 microseconds: five seconds at the pace of a 60 Hz display,
    ///   long enough to watch the capture arrive in the profiler, short enough for an
    ///   automated run.
    /// - 2 workers: the least that shows several named threads side by side.
    /// - 200 000 additions per piece of work: enough for a zone to have a visible width.
    ///   The exact number has no importance.
    /// - No wait for a profiler: a run that nobody watches ends as soon as one that is
    ///   watched.
    const DEFAULT: Self = Self {
        frames: 300,
        frame_micros: 16_667,
        workers: 2,
        work_steps: 200_000,
        wait_for_profiler_millis: 0,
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
    MissingValue { option: &'static str },
    InvalidValue { option: &'static str, value: String },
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
                "`{value}` is not a value for `{option}`: give a whole number from 0 to {}",
                u32::MAX,
            ),
        }
    }
}

/// A run that could not go through.
#[derive(Debug)]
enum RunError {
    WorkerNotStarted { index: u32, source: io::Error },
}

impl fmt::Display for RunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorkerNotStarted { index, source } => write!(
                formatter,
                "cannot start worker thread {index} ({source}): lower `{WORKERS_OPTION}`",
            ),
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
            unknown => return Err(UsageError::UnknownOption(unknown.to_owned())),
        };
        let Some(value) = remaining.next() else {
            return Err(UsageError::MissingValue { option });
        };
        *target = match value.parse() {
            Ok(number) => number,
            Err(_) => {
                return Err(UsageError::InvalidValue {
                    option,
                    value: value.clone(),
                });
            }
        };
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
    ]
    .concat();
    format!(
        "{PROGRAM}: a frame loop whose zones, plot, thread names and frame marks show in Tracy.

Usage: {PROGRAM} [options]

Options, where <n> is a whole number:
{options}  {HELP_OPTION:<OPTION_COLUMN$}print this text

Result: one line of JSON on the standard output. Exit status {EXIT_USAGE} for a command
line that is not understood, {EXIT_RUN_FAILED} for a run that could not start.

To see the run in Tracy, build with `--features instrumentation` and open the profiler
of Tracy {TRACY_RELEASE} (protocol {TRACY_PROTOCOL_VERSION}).
Connect it to 127.0.0.1: the client listens on port 8086 unless TRACY_PORT is set.
The capture holds what the profiler received while the program ran: have the profiler
waiting before the run starts, or give the run `{WAIT_FOR_PROFILER_OPTION}` and connect
within that time."
    )
}

/// A stand-in for real work: `steps` additions the compiler may not fold or skip.
fn busy_work(steps: u32) {
    let mut sum = 0_u64;
    for step in 0..steps {
        sum = black_box(sum.wrapping_add(u64::from(step)));
    }
}

/// The main loop: frames of nested zones, one plot point and one frame mark each.
fn run_frames(settings: Settings) {
    let frame_duration = Duration::from_micros(u64::from(settings.frame_micros));
    for _ in 0..settings.frames {
        let frame_start = Instant::now();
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
                thread::sleep(frame_duration.saturating_sub(frame_start.elapsed()));
            }
        }
        plot!(
            "frame time (ms)",
            frame_start.elapsed().as_secs_f64() * MILLISECONDS_PER_SECOND
        );
        mark_frame();
    }
}

/// A worker: one zone of work per frame duration, until the main loop is done.
fn run_worker(index: u32, settings: Settings, main_loop_done: &AtomicBool) {
    name_current_thread(&format!("worker {index}"));
    let frame_duration = Duration::from_micros(u64::from(settings.frame_micros));
    while !main_loop_done.load(Ordering::Relaxed) {
        {
            let _job_zone = cpu_zone!("worker job");
            busy_work(settings.work_steps);
        }
        thread::sleep(frame_duration);
    }
}

/// Waits until a profiler is connected, for `limit` at the longest.
///
/// Without instrumentation no profiler can ever connect: there is nothing to wait for.
fn wait_for_profiler(limit: Duration) {
    if !INSTRUMENTED {
        return;
    }
    let wait_start = Instant::now();
    while !is_profiler_connected() && wait_start.elapsed() < limit {
        thread::sleep(PROFILER_POLL_PERIOD);
    }
}

/// Runs the workers and the main loop, and returns once every thread has ended.
fn run(settings: Settings) -> Result<(), RunError> {
    name_current_thread("main");
    wait_for_profiler(Duration::from_millis(u64::from(
        settings.wait_for_profiler_millis,
    )));
    let main_loop_done = AtomicBool::new(false);
    let main_loop_done = &main_loop_done;
    thread::scope(|scope| {
        let mut started = Ok(());
        for index in 0..settings.workers {
            let worker = thread::Builder::new()
                .name(format!("worker {index}"))
                .spawn_scoped(scope, move || run_worker(index, settings, main_loop_done));
            if let Err(source) = worker {
                started = Err(RunError::WorkerNotStarted { index, source });
                break;
            }
        }
        if started.is_ok() {
            run_frames(settings);
        }
        main_loop_done.store(true, Ordering::Relaxed);
        started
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
         \"work_steps\":{},\"wait_for_profiler_ms\":{}}}",
        is_profiler_connected(),
        settings.frames,
        settings.frame_micros,
        settings.workers,
        settings.work_steps,
        settings.wait_for_profiler_millis,
    )
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let settings = match parse_request(&arguments) {
        Ok(Request::Run(settings)) => settings,
        Ok(Request::Help) => {
            println!("{}", help());
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("{PROGRAM}: {error}");
            return ExitCode::from(EXIT_USAGE);
        }
    };

    if INSTRUMENTED {
        eprintln!(
            "{PROGRAM}: instrumentation on. Open the profiler of Tracy {TRACY_RELEASE} \
             (protocol {TRACY_PROTOCOL_VERSION}) and connect it to 127.0.0.1."
        );
    } else {
        eprintln!(
            "{PROGRAM}: instrumentation off, nothing is recorded. Build with \
             `--features instrumentation` to record."
        );
    }

    match run(settings) {
        Ok(()) => {
            println!("{}", summary(settings));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{PROGRAM}: {error}");
            ExitCode::from(EXIT_RUN_FAILED)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FRAME_MICROS_OPTION, FRAMES_OPTION, HELP_OPTION, Request, Settings, UsageError,
        WAIT_FOR_PROFILER_OPTION, WORK_STEPS_OPTION, WORKERS_OPTION, parse_request,
    };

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
        ]);
        let expected = Settings {
            frames: 7,
            frame_micros: 250,
            workers: 3,
            work_steps: 11,
            wait_for_profiler_millis: 1500,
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
    fn an_error_says_what_to_write_instead() {
        let missing = UsageError::MissingValue {
            option: FRAMES_OPTION,
        }
        .to_string();
        assert!(missing.contains("--frames <number>"), "{missing}");
        let invalid = UsageError::InvalidValue {
            option: FRAMES_OPTION,
            value: "many".to_owned(),
        };
        assert!(
            invalid.to_string().contains("from 0 to 4294967295"),
            "{invalid}"
        );
        let unknown = UsageError::UnknownOption("--speed".to_owned()).to_string();
        assert!(unknown.contains("--help"), "{unknown}");
    }
}
