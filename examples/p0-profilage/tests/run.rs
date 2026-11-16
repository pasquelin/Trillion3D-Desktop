//! Runs the example the way a user or a tool does: from its command line, reading what
//! it prints and the status it exits with.
//!
//! With the `instrumentation` feature, one more test plays the part of a profiler and
//! checks that the client embedded in the example answers it.

use std::error::Error;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::process::{Command, Output};

use t3dd_profiling::{INSTRUMENTED, TRACY_PROTOCOL_VERSION, TRACY_RELEASE};

/// The example, built by Cargo for these tests.
const EXAMPLE: &str = env!("CARGO_BIN_EXE_p0-profilage");

/// Environment variable that sets the port of the embedded profiler client.
const PROFILER_PORT_VARIABLE: &str = "TRACY_PORT";

/// Exit status of a command line the example does not understand.
const EXIT_USAGE: i32 = 2;

type TestResult = Result<(), Box<dyn Error>>;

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
         \"work_steps\":10}}\n"
    );
    assert!(output.status.success(), "{:?}", output.status);
    assert_eq!(String::from_utf8(output.stdout)?, expected);
    Ok(())
}

#[test]
fn a_run_without_frames_ends_at_once() -> TestResult {
    let output = run_example(&["--frames", "0", "--workers", "0"])?;
    assert!(output.status.success(), "{:?}", output.status);
    assert!(String::from_utf8(output.stdout)?.contains("\"frames\":0"));
    Ok(())
}

#[test]
fn help_lists_every_option_with_its_default() -> TestResult {
    let output = run_example(&["--help"])?;
    let help = String::from_utf8(output.stdout)?;
    assert!(output.status.success(), "{:?}", output.status);
    for expected in [
        "--frames ",
        "--frame-micros ",
        "--workers ",
        "--work-steps ",
        "[default: 300]",
        "[default: 16667]",
        "[default: 2]",
        "[default: 200000]",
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
    use std::time::Duration;

    use t3dd_profiling::TRACY_PROTOCOL_VERSION;

    use super::{EXAMPLE, PROFILER_PORT_VARIABLE, TestResult, free_port};

    /// What a profiler sends first, followed by its protocol version; then the two answers
    /// of the client this test expects. All three are fixed by the Tracy protocol.
    const HANDSHAKE_GREETING: &[u8; 8] = b"TracyPrf";
    const HANDSHAKE_WELCOME: u8 = 1;
    const HANDSHAKE_PROTOCOL_MISMATCH: u8 = 2;

    /// The run the test talks to: 200 frames of 10 milliseconds, two seconds in all, ample
    /// for a process to start and for its client to listen.
    const LIVE_RUN: [&str; 8] = [
        "--frames",
        "200",
        "--frame-micros",
        "10000",
        "--workers",
        "0",
        "--work-steps",
        "10",
    ];

    /// Connection attempts and the pause between two of them: together, the two seconds
    /// the run lasts.
    const CONNECT_ATTEMPTS: u32 = 200;
    const CONNECT_PAUSE: Duration = Duration::from_millis(10);

    /// Longest wait for the answer of the client, which itself gives a profiler two
    /// seconds to speak.
    const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);

    fn connect(port: u16) -> io::Result<TcpStream> {
        let mut attempts_left = CONNECT_ATTEMPTS;
        loop {
            match TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
                Ok(link) => return Ok(link),
                Err(error) if attempts_left == 0 => return Err(error),
                Err(_) => {
                    attempts_left -= 1;
                    thread::sleep(CONNECT_PAUSE);
                }
            }
        }
    }

    /// Greets the client on `port` as a profiler speaking `protocol`, and returns the
    /// status the client answers with.
    fn handshake(port: u16, protocol: u32) -> io::Result<u8> {
        let mut link = connect(port)?;
        link.set_read_timeout(Some(ANSWER_TIMEOUT))?;
        link.write_all(HANDSHAKE_GREETING)?;
        // Tracy exchanges integers in little-endian order.
        link.write_all(&protocol.to_le_bytes())?;
        let mut status = [0_u8; 1];
        link.read_exact(&mut status)?;
        Ok(status[0])
    }

    #[test]
    fn the_embedded_client_welcomes_a_profiler_of_the_documented_protocol() -> TestResult {
        let port = free_port()?;
        let example = Command::new(EXAMPLE)
            .args(LIVE_RUN)
            .env(PROFILER_PORT_VARIABLE, port.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        // The refusal comes first: a client records one capture, for one profiler, and
        // turns every later one away once it has welcomed the first.
        let other_protocol = handshake(port, TRACY_PROTOCOL_VERSION + 1);
        let documented_protocol = handshake(port, TRACY_PROTOCOL_VERSION);
        let output = example.wait_with_output()?;

        assert_eq!(other_protocol?, HANDSHAKE_PROTOCOL_MISMATCH);
        assert_eq!(documented_protocol?, HANDSHAKE_WELCOME);
        // The profiler left in the middle of the capture: the run goes on to its end.
        assert!(output.status.success(), "{:?}", output.status);
        assert!(String::from_utf8(output.stdout)?.contains("\"frames\":200"));
        Ok(())
    }
}
