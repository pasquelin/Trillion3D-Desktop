//! The error stream: its event lines passed as the call runs, the others kept only in its end; a
//! line that is not text, a line too long; no allocation per line; under Unix, a stream held
//! outside the tree, a drain bounded by what the pipe held, a pipe ended out of the set
//! (amendment 74, points 6 and 8).

use core::num::NonZeroU32;
use std::fs::File;
use std::time::Instant;

use t3dd_command::test_support::Heard;
use t3dd_command::{Envelope, Status, codes};

use super::probe::Probe;
use super::{Outcome, TEST_WAIT_LIMIT, Trial, wait_until};

/// The stages of the `job.progress` events heard for `pending` since the last reading.
fn stages(trial: &Trial, heard: &mut Heard, pending: &Envelope) -> Outcome<Vec<(u64, u64)>> {
    let job = pending.job.ok_or("no job")?.raw().to_word();
    Ok(heard
        .since(&trial.registry, 64)
        .into_iter()
        .filter(|(_, words)| words[0] == job)
        .map(|(_, words)| (words[1], words[2]))
        .collect())
}

#[test]
fn event_lines_reach_the_reply_while_the_call_runs() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let mut heard = Heard::of(&trial.registry, &["job.progress"])?;
    let pending = trial.call("lines", "child")?;
    // The child waits for a file the test writes only once its line moved the progress.
    let since = Instant::now();
    loop {
        let seen = trial.wakes();
        trial.serve();
        let progress = stages(&trial, &mut heard, &pending)?;
        if !progress.is_empty() {
            assert_eq!(progress, [(500, 1)]);
            break;
        }
        if since.elapsed() > TEST_WAIT_LIMIT || !trial.wait_wake(seen) {
            return Err("no progress came while the call ran".into());
        }
    }
    File::create(trial.dir().join("go"))?;
    let done = trial.answer(&pending)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    Ok(())
}

#[test]
fn only_lines_of_the_provider_s_domains_are_events() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let mut heard = Heard::of(&trial.registry, &["job.progress"])?;
    let pending = trial.call("noise", "child")?;
    let done = trial.answer(&pending)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    trial.serve();
    // Three lines, one of the provider: the stage counts one.
    let progress = stages(&trial, &mut heard, &pending)?;
    assert_eq!(progress.last(), Some(&(500, 1)), "{progress:?}");
    assert_eq!(Probe::count(&trial.probe.lines), 3);
    Ok(())
}

#[test]
fn a_line_that_is_not_text_goes_to_the_tail_only() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let mut heard = Heard::of(&trial.registry, &["job.progress"])?;
    let pending = trial.call("not_text", "child")?;
    let failed = trial.answer(&pending)?;
    assert_eq!(
        failed.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{failed:?}"
    );
    assert!(
        trial
            .detail(&failed, "error_tail")
            .contains("dev.trial.step_done \u{fffd}\u{fffd} step=1"),
        "{failed:?}"
    );
    trial.serve();
    assert!(stages(&trial, &mut heard, &pending)?.is_empty());
    Ok(())
}

#[test]
fn a_line_past_its_bound_is_not_passed_and_the_next_one_is() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial
        .launch()
        .description
        .as_mut()
        .map_err(|reason| reason.clone())?
        .event_line_bytes = NonZeroU32::new(crate::EVENT_LINE_BYTES_LEAST).ok_or("nil")?;
    trial.enabled()?;
    let mut heard = Heard::of(&trial.registry, &["job.progress"])?;
    let pending = trial.call("long_line", "child")?;
    let done = trial.answer(&pending)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    trial.serve();
    // The line too long is not passed; the next one is, whole.
    let progress = stages(&trial, &mut heard, &pending)?;
    assert_eq!(progress.last(), Some(&(500, 1)), "{progress:?}");
    Ok(())
}

/// Fixed (test): the variable that says this run of the test binary measures the allocations of
/// the reading thread, alone in its process.
const MEASURED_RUN: &str = "T3DD_TRANSPORT_MEASURED_RUN";

#[test]
fn reading_a_line_allocates_nothing() -> Outcome {
    if std::env::var_os(MEASURED_RUN).is_none() {
        // The allocator counts the whole process: the test runs alone in a process of its own.
        let run = std::process::Command::new(std::env::current_exe()?)
            .args([
                "tests::lines::reading_a_line_allocates_nothing",
                "--exact",
                "--test-threads=1",
                "--nocapture",
            ])
            .env(MEASURED_RUN, "1")
            .output()?;
        assert!(
            run.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        return Ok(());
    }
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let pending = trial.call("measure", "child")?;
    // Its first line read, the reading thread is warm.
    wait_until("the first line", || Probe::count(&trial.probe.lines) >= 1)?;
    let go = trial.dir().join("go");
    let wanted = 1 + super::roles::MEASURED_LINES;
    let since = Instant::now();
    let window = t3dd_alloc::counting::AllocationWindow::open(&super::COUNTING_ALLOCATOR);
    let started = File::create(&go);
    while Probe::count(&trial.probe.lines) < wanted && since.elapsed() < TEST_WAIT_LIMIT {
        std::thread::yield_now();
    }
    let allocated = window.allocated_bytes();
    started?;
    assert_eq!(Probe::count(&trial.probe.lines), wanted);
    assert_eq!(allocated, 0, "the reading of {wanted} lines allocated");
    File::create(trial.dir().join("end"))?;
    trial.answer(&pending)?;
    Ok(())
}

#[test]
#[cfg(unix)]
fn a_stream_held_by_a_program_outside_the_tree_does_not_hold_the_end_of_a_call() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let pending = trial.call("escape", "child")?;
    let done = trial.answer(&pending);
    // The holder outside the tree, alive, stopped by its number whatever the answer.
    let escaped = trial.number("escaped");
    assert!(trial.lives("escaped"));
    rustix::process::kill_process(
        rustix::process::Pid::from_raw(escaped?).ok_or("no number")?,
        rustix::process::Signal::KILL,
    )?;
    let done = done?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    // Its line was read.
    assert!(Probe::count(&trial.probe.lines) >= 1);
    trial.ended("escaped")?;
    Ok(())
}

#[test]
#[cfg(unix)]
fn the_drain_reads_what_the_pipe_held_at_the_word_and_no_more() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let pending = trial.call("flood", "child")?;
    let done = trial.answer(&pending);
    if let Ok(escaped) = trial.number("escaped")
        && let Some(escaped) = rustix::process::Pid::from_raw(escaped)
    {
        // Ended by the closed pipe already, or stopped here.
        let _stopped = rustix::process::kill_process(escaped, rustix::process::Signal::KILL);
    }
    let done = done?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    trial.ended("escaped")?;
    Ok(())
}

#[test]
#[cfg(unix)]
fn a_finished_stream_leaves_the_poll_set() -> Outcome {
    use std::io::Write;
    use std::os::fd::OwnedFd;
    use std::process::ChildStderr;
    use std::sync::mpsc;

    use crate::locked;
    use crate::stream::{CallStream, spawn_reader};
    use crate::transport::Stop;

    let stream = CallStream::shared(&["dev"]);
    {
        let mut case = locked(&stream);
        case.line_bytes = 4_096;
        case.tail.reset(4_096);
    }
    let probe = std::sync::Arc::new(Probe::default());
    locked(&stream).probe = Some(std::sync::Arc::clone(&probe));
    let (stops, heard) = mpsc::channel();
    let (reader, handle) = spawn_reader(std::sync::Arc::clone(&stream), stops)?;
    let (pipe, mut writer) = std::io::pipe()?;
    locked(&stream).pipe = Some(ChildStderr::from(OwnedFd::from(pipe)));
    reader.give()?;
    writer.write_all(b"dev.trial.step_done step=1 steps=1\n")?;
    drop(writer);
    let ended = heard.recv_timeout(TEST_WAIT_LIMIT)?;
    assert!(matches!(ended, Stop::StreamEnded));
    // Out of the set: the reading thread does not wake any more.
    let rounds = Probe::count(&probe.reader_rounds);
    std::thread::sleep(super::QUIET_LOOK);
    assert_eq!(
        Probe::count(&probe.reader_rounds),
        rounds,
        "poll returned in a loop"
    );
    assert_eq!(Probe::count(&probe.lines), 1);
    reader.close()?;
    handle.join().map_err(|_| "the reading thread fell")?;
    Ok(())
}

#[test]
#[cfg(windows)]
fn a_left_reader_holds_the_next_calls_and_then_frees_them() -> Outcome {
    use std::io::Write;
    use std::os::windows::io::OwnedHandle;
    use std::process::ChildStderr;
    use std::sync::mpsc;

    use crate::locked;
    use crate::stream::{CallStream, spawn_reader};
    use crate::transport::Stop;

    // Written at the level of the reading thread (docs/design/core.md, amendment 74, draft note
    // on point 16): no safe way puts the stream of a real launch outside its job.
    let stream = CallStream::shared(&["dev"]);
    {
        let mut case = locked(&stream);
        case.line_bytes = 4_096;
        case.tail.reset(4_096);
    }
    let (stops, heard) = mpsc::channel();
    let (reader, handle) = spawn_reader(std::sync::Arc::clone(&stream), stops)?;
    // A pipe whose write end the test holds, outside any job: the reading thread stays on it.
    let (pipe, mut held) = std::io::pipe()?;
    locked(&stream).pipe = Some(ChildStderr::from(OwnedHandle::from(pipe)));
    reader.give()?;
    held.write_all(b"dev.trial.step_done step=1 steps=1\n")?;
    assert!(
        heard.recv_timeout(super::QUIET_LOOK).is_err(),
        "the stream ended while it was held"
    );
    // The pipe of the next call waits for the reading thread left.
    let (next, next_writer) = std::io::pipe()?;
    locked(&stream).pipe = Some(ChildStderr::from(OwnedHandle::from(next)));
    reader.give()?;
    drop(held);
    assert!(matches!(
        heard.recv_timeout(TEST_WAIT_LIMIT)?,
        Stop::StreamEnded
    ));
    // Freed, it takes the next pipe and reads it to its end.
    drop(next_writer);
    assert!(matches!(
        heard.recv_timeout(TEST_WAIT_LIMIT)?,
        Stop::StreamEnded
    ));
    drop(reader);
    handle.join().map_err(|_| "the reading thread fell")?;
    Ok(())
}
