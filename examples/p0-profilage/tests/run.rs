//! Runs the example the way a user or a tool does: from its command line, reading what
//! it prints and the status it exits with.
//!
//! With the `instrumentation` feature, one more test plays the part of a profiler and
//! checks that the client embedded in the example answers it.

use std::error::Error;
use std::io;
use std::net::TcpListener;
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_profiling::{
    INSTRUMENTED, TRACY_ADDRESS, TRACY_PORT_VARIABLE, TRACY_PROTOCOL_VERSION, TRACY_RELEASE,
};

/// The example, built by Cargo for these tests.
const EXAMPLE: &str = env!("CARGO_BIN_EXE_p0-profilage");

use t3dd_base::exit_status;

/// A frame duration no run of these tests may wait out: far longer than a process takes
/// to start and to end on the slowest machine, so that a run which waited it out cannot
/// pass for a slow one.
const LONG_FRAME: Duration = Duration::from_secs(30);

/// The wait for a profiler an instrumented run is given, and waits out whole when none
/// comes: short, so that the test stays quick.
const SHORT_PROFILER_WAIT: Duration = Duration::from_millis(300);
/// The wait for a profiler a run without instrumentation is given, and must not wait at
/// all: long, so that a run which waited cannot pass for one on a slow machine.
const LONG_PROFILER_WAIT: Duration = Duration::from_secs(30);

type TestResult = Result<(), Box<dyn Error>>;

/// Held by a test for as long as it lasts, so that the tests run the example one at a
/// time: a port found free for one run must not be handed to another run, or probed by
/// another test, before the example has taken it.
static ONE_RUN_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_run_at_a_time() -> MutexGuard<'static, ()> {
    // A test that failed while it held the lock has left nothing behind to protect.
    ONE_RUN_AT_A_TIME.locked()
}

/// A port nothing listens on, at the address of the profiler client. Each run gets its
/// own, away from the ports a profiler session on this machine may be watching.
fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind((TRACY_ADDRESS, 0))?.local_addr()?.port())
}

/// Fixed (structure): the ports a test that talks to the client tries, each after the one before
/// was taken by another process between the moment it was found free and the one the client
/// listens. One such meeting is already rare: three in a row are no chance.
const PORT_TRIES: u32 = 3;

/// What `run` gives on a free port, run again on another one when it fails and another process
/// holds its port once it ended: the port was taken before the client could listen on it, and
/// the failure says nothing of the example. A failure on a port still free is given as it is.
fn on_a_free_port<T>(
    mut run: impl FnMut(u16) -> Result<T, Box<dyn Error>>,
) -> Result<T, Box<dyn Error>> {
    let mut tries = 1;
    loop {
        let port = free_port()?;
        let given = run(port);
        let taken = TcpListener::bind((TRACY_ADDRESS, port)).is_err();
        if given.is_ok() || !taken || tries == PORT_TRIES {
            return given;
        }
        tries += 1;
    }
}

/// The variable that makes the profiler client hold the process at its end until a profiler has
/// read everything. Left set by whoever runs the tests, no run of the example would end where
/// the client honours it.
const TRACY_NO_EXIT_VARIABLE: &str = "TRACY_NO_EXIT";

/// The example, with its profiler client told to listen on `port`, and free to end without a
/// profiler whatever the environment of the tests says.
fn example_command(port: u16) -> Command {
    let mut command = Command::new(EXAMPLE);
    command
        .env(TRACY_PORT_VARIABLE, port.to_string())
        .env_remove(TRACY_NO_EXIT_VARIABLE);
    command
}

fn run_example(arguments: &[&str]) -> io::Result<Output> {
    example_command(free_port()?).args(arguments).output()
}

#[test]
fn a_run_prints_its_result_as_one_line_of_json() -> TestResult {
    let _exclusive = one_run_at_a_time();
    let output = run_example(&[
        "--frames",
        "3",
        "--frame-micros",
        "0",
        "--workers",
        "1",
        "--work-steps",
        "10",
    ])?;

    let tracy = if INSTRUMENTED {
        format!("\"tracy_release\":\"{TRACY_RELEASE}\",\"tracy_protocol\":{TRACY_PROTOCOL_VERSION}")
    } else {
        "\"tracy_release\":null,\"tracy_protocol\":null".to_owned()
    };
    let expected = format!(
        "{{\"example\":\"p0-profilage\",\"instrumentation\":{INSTRUMENTED},{tracy},\
         \"profiler_connected\":false,\"frames\":3,\"frame_micros\":0,\"workers\":1,\
         \"work_steps\":10,\"wait_for_profiler_ms\":0,\"profiler_poll_ms\":10}}\n"
    );
    assert!(output.status.success(), "{:?}", output.status);
    assert_eq!(String::from_utf8(output.stdout)?, expected);
    Ok(())
}

#[test]
fn a_run_without_frames_ends_at_once() -> TestResult {
    let _exclusive = one_run_at_a_time();
    // The main loop is done as soon as it starts, while a worker rests a whole frame
    // duration after its first job: the run must not wait for that rest. Which path ends
    // it depends on the race between the threads: a worker either finds the main loop
    // already done, or is woken out of its rest. The unit tests of the example hold a
    // worker at rest first, to check the wake-up on its own.
    let start = Instant::now();
    let output = run_example(&[
        "--frames",
        "0",
        "--workers",
        "2",
        "--work-steps",
        "10",
        "--frame-micros",
        &LONG_FRAME.as_micros().to_string(),
    ])?;
    let elapsed = start.elapsed();

    assert!(output.status.success(), "{:?}", output.status);
    assert!(String::from_utf8(output.stdout)?.contains("\"frames\":0"));
    assert!(
        elapsed < LONG_FRAME,
        "the run took {elapsed:?}: it waited out the rest of a worker, {LONG_FRAME:?}",
    );
    Ok(())
}

#[test]
fn a_run_waits_for_a_profiler_only_when_one_can_come() -> TestResult {
    let _exclusive = one_run_at_a_time();
    // With instrumentation and no profiler, the run waits its whole allowance: a short
    // one. Without instrumentation no profiler can come and the run must not wait at
    // all: the allowance is long, so that waiting cannot pass for a slow machine.
    let allowance = if INSTRUMENTED {
        SHORT_PROFILER_WAIT
    } else {
        LONG_PROFILER_WAIT
    };
    let start = Instant::now();
    let output = run_example(&[
        "--frames",
        "1",
        "--frame-micros",
        "0",
        "--workers",
        "0",
        "--wait-for-profiler-ms",
        &allowance.as_millis().to_string(),
    ])?;
    let elapsed = start.elapsed();

    assert!(output.status.success(), "{:?}", output.status);
    assert!(String::from_utf8(output.stdout)?.contains("\"profiler_connected\":false"));
    assert_eq!(
        elapsed >= allowance,
        INSTRUMENTED,
        "the run took {elapsed:?} with an allowance of {allowance:?}",
    );
    Ok(())
}

#[test]
fn help_lists_every_option_with_its_default() -> TestResult {
    let _exclusive = one_run_at_a_time();
    let output = run_example(&["--help"])?;
    let help = String::from_utf8(output.stdout)?;
    assert!(output.status.success(), "{:?}", output.status);
    for expected in [
        "--frames <n>",
        "--frame-micros <n>",
        "--workers <n>",
        "--work-steps <n>",
        "--wait-for-profiler-ms <n>",
        "--profiler-poll-ms <n>",
        "[default: 300]",
        "[default: 16667]",
        "[default: 2]",
        "[default: 200000]",
        "[default: 0]",
        "[default: 10]",
    ] {
        assert!(
            help.contains(expected),
            "`{expected}` is missing from:\n{help}"
        );
    }
    Ok(())
}

#[test]
fn a_command_line_that_is_not_understood_is_refused() -> TestResult {
    let _exclusive = one_run_at_a_time();
    let output = run_example(&["--speed", "7"])?;
    let message = String::from_utf8(output.stderr)?;
    assert_eq!(output.status.code(), Some(i32::from(exit_status::USAGE)));
    assert!(
        output.stdout.is_empty(),
        "no result is printed for a refused command line"
    );
    assert!(message.contains("unknown option `--speed`"), "{message}");
    Ok(())
}

/// The variable that holds the client at its end is taken out of the environment of the example.
#[test]
fn the_example_never_inherits_the_variable_that_holds_it_at_its_end() -> TestResult {
    let command = example_command(free_port()?);
    assert!(
        command
            .get_envs()
            .any(|(name, value)| name == TRACY_NO_EXIT_VARIABLE && value.is_none()),
        "{command:?}"
    );
    Ok(())
}

/// A port another process takes is given up for another one; a failure on a port still free is
/// given as it is, at once.
#[test]
fn a_port_taken_by_another_process_is_tried_again_elsewhere() -> TestResult {
    let _exclusive = one_run_at_a_time();
    let mut holders = Vec::new();
    let served = on_a_free_port(|port| {
        if holders.is_empty() {
            holders.push(TcpListener::bind((TRACY_ADDRESS, port))?);
            return Err("another process answers".into());
        }
        Ok(port)
    })?;
    assert_ne!(Some(served), holders[0].local_addr().ok().map(|a| a.port()));

    let mut runs = 0;
    let failed: Result<(), _> = on_a_free_port(|_| {
        runs += 1;
        Err("the example is wrong".into())
    });
    assert!(failed.is_err());
    assert_eq!(runs, 1);
    Ok(())
}

/// A standard output its reader closed ends the run with the status of a failure and a message,
/// never with a panic.
#[test]
fn a_closed_output_ends_the_run_with_the_status_of_a_failure() -> TestResult {
    let _exclusive = one_run_at_a_time();
    for arguments in [&["--frames", "0", "--workers", "0"][..], &["--help"][..]] {
        let (reader, writer) = io::pipe()?;
        // Closed before the example starts: no line can slip through.
        drop(reader);
        let output = example_command(free_port()?)
            .args(arguments)
            .stdout(writer)
            .output()?;
        let message = String::from_utf8(output.stderr)?;
        assert_eq!(
            output.status.code(),
            Some(i32::from(exit_status::FAILED)),
            "{message}"
        );
        assert!(message.contains("standard output"), "{message}");
    }
    Ok(())
}

/// Plays the part of a profiler in front of an instrumented example.
#[cfg(feature = "instrumentation")]
mod profiler_link {
    use std::error::Error;
    use std::io::{self, BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::{Child, ExitStatus, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    use t3dd_profiling::{TRACY_ADDRESS, TRACY_PROTOCOL_VERSION};

    use super::{TestResult, example_command, on_a_free_port, one_run_at_a_time};

    /// What a profiler sends first, followed by its protocol version; then the two answers
    /// of the client this test expects. All three are fixed by the Tracy protocol.
    const HANDSHAKE_GREETING: &[u8; 8] = b"TracyPrf";
    const HANDSHAKE_WELCOME: u8 = 1;
    const HANDSHAKE_PROTOCOL_MISMATCH: u8 = 2;

    /// How long the example waits for this test to connect: ample for a process to start
    /// and for its client to listen.
    const PROFILER_ALLOWANCE: Duration = Duration::from_secs(10);

    /// The frames the example runs once it has seen the profiler: twenty of ten
    /// milliseconds, a fifth of a second.
    ///
    /// The client counts a profiler as connected just before it sends its welcome. A run
    /// that ended in that instant would end the process with the welcome unsent: this one
    /// lasts far longer than the client takes to go from one statement to the next, and
    /// stays short for a test.
    const WATCHED_FRAMES: &str = "20";
    const WATCHED_FRAME_MICROS: &str = "10000";

    /// How long the example may take to end once it has printed its result and both links
    /// are closed. On some systems the client holds the process until the profiler has
    /// answered it or gone: it notices a closed link at once, and this bounds the test if
    /// it does not.
    const EXIT_ALLOWANCE: Duration = Duration::from_secs(10);

    /// Pause between two attempts to reach the client while the example starts, and
    /// between two looks at whether the example has ended.
    const POLL_PAUSE: Duration = Duration::from_millis(10);

    /// Longest wait for the answer of the client, which itself gives a profiler two
    /// seconds to speak.
    const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);

    /// What the client and the example said to this test.
    struct Exchange {
        /// Answer of the client to a profiler of another protocol.
        refusal: u8,
        /// Answer of the client to a profiler of the documented protocol.
        welcome: u8,
        /// The line the example printed when its frames were done.
        result: String,
    }

    fn connect(port: u16) -> io::Result<TcpStream> {
        let start = Instant::now();
        loop {
            match TcpStream::connect((TRACY_ADDRESS, port)) {
                Ok(link) => return Ok(link),
                Err(error) if start.elapsed() >= PROFILER_ALLOWANCE => return Err(error),
                Err(_) => thread::sleep(POLL_PAUSE),
            }
        }
    }

    /// Greets the client on `port` as a profiler speaking `protocol`. Returns the status
    /// the client answers with, and the link, which stays open as long as it is kept.
    fn greet(port: u16, protocol: u32) -> io::Result<(u8, TcpStream)> {
        let mut link = connect(port)?;
        link.set_read_timeout(Some(ANSWER_TIMEOUT))?;
        link.write_all(HANDSHAKE_GREETING)?;
        // Tracy exchanges integers in little-endian order.
        link.write_all(&protocol.to_le_bytes())?;
        let mut status = [0_u8; 1];
        link.read_exact(&mut status)?;
        Ok((status[0], link))
    }

    /// Greets the client of `example` as two profilers, then reads the result the example
    /// prints. Both links are closed when this returns, whatever it returns.
    fn play_profiler(port: u16, example: &mut Child) -> Result<Exchange, Box<dyn Error>> {
        // The refusal comes first: a client records one capture, for one profiler, and
        // turns every later one away once it has welcomed the first. The refused link is
        // not bound to a name: it closes at the end of this statement.
        let (refusal, _) = greet(port, TRACY_PROTOCOL_VERSION + 1)?;
        // This link stays open until the example has printed its result: the example runs
        // its frames as soon as it sees the profiler, and reports whether one was still
        // there at the end.
        let (welcome, _welcomed_link) = greet(port, TRACY_PROTOCOL_VERSION)?;

        let printed = example
            .stdout
            .as_mut()
            .ok_or("the example was started without a pipe to read its result from")?;
        let mut result = String::new();
        BufReader::new(printed).read_line(&mut result)?;
        Ok(Exchange {
            refusal,
            welcome,
            result,
        })
    }

    /// Waits for `example` to end, for `allowance` at the longest. Past it the example is
    /// killed and reaped, and that is an error.
    fn end_within(example: &mut Child, allowance: Duration) -> Result<ExitStatus, Box<dyn Error>> {
        let start = Instant::now();
        loop {
            if let Some(status) = example.try_wait()? {
                return Ok(status);
            }
            if start.elapsed() >= allowance {
                example.kill()?;
                example.wait()?;
                return Err(format!(
                    "the example had not ended {allowance:?} after the profiler left: killed"
                )
                .into());
            }
            thread::sleep(POLL_PAUSE);
        }
    }

    #[test]
    fn the_embedded_client_welcomes_a_profiler_of_the_documented_protocol() -> TestResult {
        let _exclusive = one_run_at_a_time();
        let allowance = PROFILER_ALLOWANCE.as_millis().to_string();
        let (exchange, status) = on_a_free_port(|port| {
            let mut example = example_command(port)
                .args(["--frames", WATCHED_FRAMES])
                .args(["--frame-micros", WATCHED_FRAME_MICROS])
                .args(["--workers", "0", "--wait-for-profiler-ms", &allowance])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;

            let exchange = play_profiler(port, &mut example);
            // Whatever was exchanged, the example is waited for until a deadline, then killed:
            // no test leaves a process behind. Reading its result, above, has no deadline of
            // its own: what ends it is the example, whose waits all end by themselves.
            let status = end_within(&mut example, EXIT_ALLOWANCE);
            Ok((exchange?, status?))
        })?;
        assert_eq!(exchange.refusal, HANDSHAKE_PROTOCOL_MISMATCH);
        assert_eq!(exchange.welcome, HANDSHAKE_WELCOME);
        assert!(status.success(), "{status:?}");
        assert!(
            exchange.result.contains("\"profiler_connected\":true"),
            "{}",
            exchange.result
        );
        Ok(())
    }
}

/// A capture by Tracy's own tool, started while the example already runs, in a build that
/// records on demand (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`, §15.9).
#[cfg(feature = "instrumentation")]
mod capture_after_start {
    use std::error::Error;
    use std::fs;
    use std::io::{self, BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    use t3dd_profiling::{INSTRUMENTATION_MODE, InstrumentationMode, TRACY_ADDRESS};

    use super::{TestResult, example_command, on_a_free_port, one_run_at_a_time};

    /// The tools of Tracy this test runs, found on the `PATH`: the capture, and the export
    /// of the zones of a capture as comma-separated values.
    const CAPTURE_TOOL: &str = "tracy-capture";
    const EXPORT_TOOL: &str = "tracy-csvexport";

    /// The frames of the run and their length: three seconds, of which the capture misses
    /// the first [`CAPTURE_DELAY`].
    const FRAMES: u32 = 300;
    const FRAME_MICROS: &str = "10000";

    /// How long after the client is up the capture starts: about fifty frames, which a
    /// recording on demand does not keep.
    const CAPTURE_DELAY: Duration = Duration::from_millis(500);

    /// How long the capture, and then the example, may take to end: the run, and ample
    /// time for the tool to write its file.
    const END_ALLOWANCE: Duration = Duration::from_secs(30);

    /// Pause between two looks at whether a process has ended.
    const POLL_PAUSE: Duration = Duration::from_millis(10);

    /// The zone the example opens once per frame, and the columns of the export that name
    /// a zone and count it.
    const FRAME_ZONE: &str = "frame";
    const NAME_COLUMN: &str = "name";
    const COUNT_COLUMN: &str = "counts";

    /// What separates the cells of a row of the export.
    const CELL_SEPARATOR: char = ',';

    /// The file of the capture, removed when this goes, whatever the outcome.
    struct CaptureFile(PathBuf);

    impl Drop for CaptureFile {
        fn drop(&mut self) {
            // A capture that failed may never have written it: nothing to remove then.
            if self.0.exists() {
                fs::remove_file(&self.0).unwrap_or_else(|error| {
                    eprintln!("cannot remove `{}`: {error}", self.0.display());
                });
            }
        }
    }

    /// The error of a tool of Tracy that could not be started.
    fn not_started(name: &str, error: io::Error) -> Box<dyn Error> {
        format!("cannot run `{name}`, which this test needs on the PATH: {error}").into()
    }

    /// Waits for `child` to end, for `allowance` at the longest; past it, kills it.
    fn end_within(child: &mut Child, what: &str, allowance: Duration) -> TestResult {
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("{what} failed: {status}").into())
                };
            }
            if start.elapsed() >= allowance {
                child.kill()?;
                child.wait()?;
                return Err(format!("{what} had not ended after {allowance:?}: killed").into());
            }
            thread::sleep(POLL_PAUSE);
        }
    }

    /// How many `frame` zones the capture at `file` holds, read in its export.
    fn frame_zones(file: &Path) -> Result<u64, Box<dyn Error>> {
        let export = Command::new(EXPORT_TOOL)
            .arg(file)
            .output()
            .map_err(|error| not_started(EXPORT_TOOL, error))?;
        if !export.status.success() {
            return Err(format!(
                "{EXPORT_TOOL} failed ({}):\n{}",
                export.status,
                String::from_utf8_lossy(&export.stderr)
            )
            .into());
        }
        let text = String::from_utf8(export.stdout)?;
        let mut rows = text
            .lines()
            .map(|row| row.split(CELL_SEPARATOR).collect::<Vec<_>>());
        let header = rows.next().ok_or("the export is empty")?;
        let column = |name: &str| {
            header
                .iter()
                .position(|cell| *cell == name)
                .ok_or_else(|| format!("the export has no column `{name}`: {header:?}"))
        };
        let (name, count) = (column(NAME_COLUMN)?, column(COUNT_COLUMN)?);
        match rows.find(|row| row.get(name) == Some(&FRAME_ZONE)) {
            Some(row) => Ok(row.get(count).ok_or("a row without its count")?.parse()?),
            None => Ok(0),
        }
    }

    /// In a build that records on demand, a capture started after the start of the run
    /// receives zones, and only those that came after it: fewer frames than the run had.
    #[test]
    #[ignore = "run by the profiler-capture step: needs tracy-capture and tracy-csvexport, \
                and the feature t3dd_profiling/instrumentation-on-demand"]
    fn a_capture_started_after_the_start_receives_zones() -> TestResult {
        if INSTRUMENTATION_MODE != InstrumentationMode::OnDemand {
            return Err(format!(
                "this build records `{}`: run the test with the feature \
                 t3dd_profiling/instrumentation-on-demand",
                INSTRUMENTATION_MODE.label()
            )
            .into());
        }
        let _exclusive = one_run_at_a_time();
        let (zones, said) = on_a_free_port(captured_frame_zones)?;
        assert!(
            zones > 0,
            "the capture started after the start received no `{FRAME_ZONE}` zone ({})",
            said.trim_end()
        );
        assert!(
            zones < u64::from(FRAMES),
            "the capture received {zones} `{FRAME_ZONE}` zones of {FRAMES}: it received what \
             came before it, which a recording on demand does not keep"
        );
        Ok(())
    }

    /// The `frame` zones a capture receives from an example whose client listens on `port`,
    /// started while the example already runs; and the first line the example said.
    fn captured_frame_zones(port: u16) -> Result<(u64, String), Box<dyn Error>> {
        let file = CaptureFile(
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("capture-{port}.tracy")),
        );
        let mut example = example_command(port)
            .args(["--frames", &FRAMES.to_string()])
            .args(["--frame-micros", FRAME_MICROS])
            .args(["--workers", "1", "--wait-for-profiler-ms", "0"])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        // The example says it is instrumented once its client, started before it, is up;
        // the capture starts a while later, frames already run.
        let mut said = String::new();
        let read = match example.stderr.take() {
            Some(stderr) => BufReader::new(stderr).read_line(&mut said).map(drop),
            None => Ok(()),
        };
        thread::sleep(CAPTURE_DELAY);
        let captured = read.map_err(Box::<dyn Error>::from).and_then(|()| {
            let mut capture = Command::new(CAPTURE_TOOL)
                .arg("-o")
                .arg(&file.0)
                .args([
                    "-a",
                    &TRACY_ADDRESS.to_string(),
                    "-p",
                    &port.to_string(),
                    "-f",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|error| not_started(CAPTURE_TOOL, error))?;
            end_within(&mut capture, CAPTURE_TOOL, END_ALLOWANCE)
        });
        // Whatever happened to the capture, the example is waited for, then killed: no
        // test leaves a process behind.
        let ended = end_within(&mut example, "the example", END_ALLOWANCE);
        captured?;
        ended?;

        Ok((frame_zones(&file.0)?, said))
    }
}
