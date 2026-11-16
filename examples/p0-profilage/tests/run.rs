//! Runs the example the way a user or a tool does: from its command line, reading what
//! it prints and the status it exits with.
//!
//! With the `instrumentation` feature, one more test plays the part of a profiler and
//! checks that the client embedded in the example answers it.

use std::error::Error;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use t3dd_profiling::{INSTRUMENTED, TRACY_PROTOCOL_VERSION, TRACY_RELEASE};

/// The example, built by Cargo for these tests.
const EXAMPLE: &str = env!("CARGO_BIN_EXE_p0-profilage");

/// Environment variable that sets the port of the embedded profiler client.
const PROFILER_PORT_VARIABLE: &str = "TRACY_PORT";

/// Exit status of a command line the example does not understand.
const EXIT_USAGE: i32 = 2;

type TestResult = Result<(), Box<dyn Error>>;

/// Held by a test for as long as it lasts, so that the tests run the example one at a
/// time: a port found free for one run must not be handed to another run, or probed by
/// another test, before the example has taken it.
static ONE_RUN_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_run_at_a_time() -> MutexGuard<'static, ()> {
    // A test that failed while it held the lock has left nothing behind to protect.
    ONE_RUN_AT_A_TIME
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// A loopback port nothing listens on. Each run gets its own, away from the default port
/// a profiler session on this machine may be watching.
fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port())
}

fn run_example(arguments: &[&str]) -> io::Result<Output> {
    Command::new(EXAMPLE)
        .args(arguments)
        .env(PROFILER_PORT_VARIABLE, free_port()?.to_string())
        .output()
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
         \"work_steps\":10,\"wait_for_profiler_ms\":0}}\n"
    );
    assert!(output.status.success(), "{:?}", output.status);
    assert_eq!(String::from_utf8(output.stdout)?, expected);
    Ok(())
}

#[test]
fn a_run_without_frames_ends_at_once() -> TestResult {
    let _exclusive = one_run_at_a_time();
    let output = run_example(&["--frames", "0", "--workers", "0"])?;
    assert!(output.status.success(), "{:?}", output.status);
    assert!(String::from_utf8(output.stdout)?.contains("\"frames\":0"));
    Ok(())
}

#[test]
fn a_run_waits_for_a_profiler_only_when_one_can_come() -> TestResult {
    let _exclusive = one_run_at_a_time();
    // With instrumentation and no profiler, the run waits its whole allowance: a short
    // one. Without instrumentation no profiler can come and the run must not wait at
    // all: the allowance is long, so that waiting cannot pass for a slow machine.
    let allowance = if INSTRUMENTED {
        Duration::from_millis(300)
    } else {
        Duration::from_secs(30)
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
        "[default: 300]",
        "[default: 16667]",
        "[default: 2]",
        "[default: 200000]",
        "[default: 0]",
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
    assert_eq!(output.status.code(), Some(EXIT_USAGE));
    assert!(
        output.stdout.is_empty(),
        "no result is printed for a refused command line"
    );
    assert!(message.contains("unknown option `--speed`"), "{message}");
    Ok(())
}

/// Plays the part of a profiler in front of an instrumented example.
#[cfg(feature = "instrumentation")]
mod profiler_link {
    use std::io::{self, Read, Write};
    use std::net::{Ipv4Addr, TcpStream};
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    use t3dd_profiling::TRACY_PROTOCOL_VERSION;

    use super::{EXAMPLE, PROFILER_PORT_VARIABLE, TestResult, free_port, one_run_at_a_time};

    /// What a profiler sends first, followed by its protocol version; then the two answers
    /// of the client this test expects. All three are fixed by the Tracy protocol.
    const HANDSHAKE_GREETING: &[u8; 8] = b"TracyPrf";
    const HANDSHAKE_WELCOME: u8 = 1;
    const HANDSHAKE_PROTOCOL_MISMATCH: u8 = 2;

    /// How long the example waits for this test to connect: ample for a process to start
    /// and for its client to listen, and the longest this test can last if it fails.
    const PROFILER_ALLOWANCE: Duration = Duration::from_secs(10);

    /// Pause between two attempts to reach the client while the example starts.
    const CONNECT_PAUSE: Duration = Duration::from_millis(10);

    /// Longest wait for the answer of the client, which itself gives a profiler two
    /// seconds to speak.
    const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);

    fn connect(port: u16) -> io::Result<TcpStream> {
        let start = Instant::now();
        loop {
            match TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
                Ok(link) => return Ok(link),
                Err(error) if start.elapsed() >= PROFILER_ALLOWANCE => return Err(error),
                Err(_) => thread::sleep(CONNECT_PAUSE),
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

    #[test]
    fn the_embedded_client_welcomes_a_profiler_of_the_documented_protocol() -> TestResult {
        let _exclusive = one_run_at_a_time();
        let port = free_port()?;
        let allowance = PROFILER_ALLOWANCE.as_millis().to_string();
        let example = Command::new(EXAMPLE)
            .args(["--frames", "3", "--frame-micros", "0", "--workers", "0"])
            .args(["--wait-for-profiler-ms", &allowance])
            .env(PROFILER_PORT_VARIABLE, port.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        // The refusal comes first: a client records one capture, for one profiler, and
        // turns every later one away once it has welcomed the first.
        let other_protocol = greet(port, TRACY_PROTOCOL_VERSION + 1);
        let documented_protocol = greet(port, TRACY_PROTOCOL_VERSION);
        // Both links stay open until the example has ended: it runs its frames as soon as
        // it sees the profiler, and reports whether one was still there at the end.
        let output = example.wait_with_output()?;

        let (refusal, _refused_link) = other_protocol?;
        let (welcome, _welcomed_link) = documented_protocol?;
        assert_eq!(refusal, HANDSHAKE_PROTOCOL_MISMATCH);
        assert_eq!(welcome, HANDSHAKE_WELCOME);
        assert!(output.status.success(), "{:?}", output.status);
        let result = String::from_utf8(output.stdout)?;
        assert!(result.contains("\"profiler_connected\":true"), "{result}");
        Ok(())
    }
}
