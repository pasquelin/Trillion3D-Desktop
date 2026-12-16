//! The faults the first round of the full review found, each held by a test: the count of a
//! generation, the stream awaited after a stop, the output read within its bound, the names of
//! the files never repeated nor written over, a line at its bound ended by `\r\n`, a thread fallen
//! with a full queue, a reading thread gone.

use core::num::NonZeroU32;
use core::sync::atomic::Ordering;
use std::fs;
use std::time::{Duration, Instant};

use t3dd_command::test_support::Heard;
use t3dd_command::{Status, codes};

use super::roles::CRLF_LINE_BYTES;
use super::{Outcome, STATE_LOOK, TEST_WAIT_LIMIT, Trial};
use crate::transport::read_at_most;

#[test]
fn a_close_with_calls_waiting_leaves_the_next_generation_its_whole_queue() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    // A call in flight, then two waiting behind it.
    let first = trial.call("hang", "first")?;
    trial.dir.ready("first")?;
    trial.dir.ready("grandchild")?;
    let waiting = [
        first,
        trial.call("envelope", "second")?,
        trial.call("envelope", "third")?,
    ];
    // Closed with two calls waiting, read again at once: the generation born counts its own
    // calls, whatever the one closed takes off its own.
    trial.disable()?;
    trial.enabled()?;
    for pending in &waiting {
        let stopped = trial.answer(pending)?;
        assert_eq!(stopped.error_code(), Some(codes::CANCELLED), "{stopped:?}");
    }
    for name in ["next", "after"] {
        let pending = trial.call("envelope", name)?;
        let done = trial.answer(&pending)?;
        assert_eq!(done.status, Status::Done, "{done:?}");
    }
    Ok(())
}

#[test]
fn a_call_right_after_a_stopped_one_is_launched() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    // Stopped at its deadline, then at once another call: launched, never refused for a stream
    // still ending.
    trial.launch().settings.call_wait = Duration::from_secs(1);
    let late = trial.call("hang", "late")?;
    let timed_out = trial.answer(&late)?;
    assert_eq!(timed_out.error_code(), Some(codes::PROVIDER_TIMED_OUT));
    trial.launch().settings.call_wait = super::CALL_WAIT;
    let next = trial.call("envelope", "next")?;
    let done = trial.answer(&next)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    // Cancelled, then at once another call.
    let hung = trial.call("hang", "hung")?;
    trial.dir.ready("grandchild")?;
    trial.cancel(&hung)?;
    trial.answer(&hung)?;
    let after = trial.call("envelope", "after")?;
    let done = trial.answer(&after)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    Ok(())
}

#[test]
fn an_output_that_grows_after_its_length_was_read_is_read_no_further() -> Outcome {
    let most = 64;
    // Its length read at 32, then written on by a holder outside the tree: never read past the
    // bound and one byte.
    let grown = vec![b'x'; 4_096];
    assert_eq!(read_at_most(&grown[..], 32, most)?, Err(most + 1));
    let whole = vec![b'y'; 32];
    assert_eq!(read_at_most(&whole[..], 32, most)?, Ok(whole));
    Ok(())
}

#[test]
fn a_name_already_taken_is_skipped_never_written_over() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let read = trial.probe.outputs();
    let catalogue = read
        .first()
        .and_then(|path| path.to_str())
        .ok_or("no output of the reading")?;
    // The name of the next call taken: the call takes the one after, the file taken kept whole.
    let taken = catalogue
        .strip_suffix("-1.out")
        .map(|stem| format!("{stem}-2.out"))
        .ok_or("the reading was not the first call")?;
    fs::write(&taken, "kept")?;
    let pending = trial.call("envelope", "child")?;
    let done = trial.answer(&pending);
    let kept = fs::read_to_string(&taken);
    fs::remove_file(&taken)?;
    let done = done?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    assert_eq!(kept?, "kept");
    let outputs = trial.probe.outputs();
    assert!(
        outputs
            .last()
            .and_then(|path| path.to_str())
            .is_some_and(|path| path.ends_with("-3.out")),
        "{outputs:?}"
    );
    Ok(())
}

#[test]
fn the_calls_after_a_close_take_new_names() -> Outcome {
    let mut trial = Trial::of("plain")?;
    for name in ["before", "after"] {
        trial.enabled()?;
        let pending = trial.call("envelope", name)?;
        trial.answer(&pending)?;
        trial.disable()?;
    }
    let mut outputs = trial.probe.outputs();
    let count = outputs.len();
    outputs.sort();
    outputs.dedup();
    assert_eq!(outputs.len(), count, "a name came again: {outputs:?}");
    Ok(())
}

#[test]
fn a_line_at_its_bound_ended_by_cr_lf_is_passed() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial
        .launch()
        .description
        .as_mut()
        .map_err(|reason| reason.clone())?
        .event_line_bytes = NonZeroU32::new(u32::try_from(CRLF_LINE_BYTES)?).ok_or("nil")?;
    trial.enabled()?;
    let mut heard = Heard::of(&trial.registry, &["job.progress"])?;
    let pending = trial.call("crlf_line", "child")?;
    let done = trial.answer(&pending)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    trial.serve();
    // Both lines passed: the first, as long as the bound once its `\r\n` taken off, is not cut.
    let job = pending.job.ok_or("no job")?.raw().to_word();
    let stage = heard
        .since(&trial.registry, 64)
        .into_iter()
        .filter(|(_, words)| words[0] == job)
        .map(|(_, words)| words[2])
        .max();
    assert_eq!(stage, Some(2));
    Ok(())
}

#[test]
fn a_transport_fallen_with_a_full_queue_is_born_again() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial
        .launch()
        .description
        .as_mut()
        .map_err(|reason| reason.clone())?
        .queue_capacity = NonZeroU32::MIN;
    trial.enabled()?;
    let first = trial.call("hang", "first")?;
    trial.dir.ready("grandchild")?;
    let second = trial.call("envelope", "second")?;
    // The queue full, the thread of the transport falls at the cancel of the call in flight: that
    // one ends cancelled, the one waiting answers by itself, the tree is stopped.
    trial.probe.fall_at_cancel.store(true, Ordering::SeqCst);
    trial.cancel(&first)?;
    let cancelled = trial.answer(&first)?;
    assert_eq!(
        cancelled.error_code(),
        Some(codes::CANCELLED),
        "{cancelled:?}"
    );
    let failed = trial.answer(&second)?;
    assert_eq!(
        failed.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{failed:?}"
    );
    trial.dir.ended("first")?;
    trial.dir.ended("grandchild")?;
    // The next call bears a new generation: busy only while the fallen thread ends.
    let since = Instant::now();
    loop {
        let pending = trial.call("envelope", "next")?;
        let answer = trial.answer(&pending)?;
        if answer.error_code() == Some(codes::BUSY) && since.elapsed() < TEST_WAIT_LIMIT {
            std::thread::sleep(STATE_LOOK);
            continue;
        }
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        return Ok(());
    }
}

#[test]
fn a_reading_thread_gone_ends_the_call_and_the_next_is_served() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    // The reading thread ends as a fault of the system would end it: the call ends all the same.
    trial.probe.reader_falls.store(true, Ordering::SeqCst);
    let pending = trial.call("envelope", "child")?;
    let done = trial.answer(&pending)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    // A reading thread is born again for the next call.
    let next = trial.call("envelope", "next")?;
    let done = trial.answer(&next)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    Ok(())
}

#[test]
fn a_reading_thread_dead_between_two_calls_is_replaced_and_the_queue_served() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    trial.launch().settings.call_wait = Duration::from_secs(20);
    // The reading thread ends once the stream of the first call is done, its end held unheard
    // until the next call is given to it: replaced, it reads the two calls waiting, which write
    // more than a pipe holds.
    trial
        .probe
        .reader_falls_after_call
        .store(true, Ordering::SeqCst);
    trial.probe.hold_gone.store(true, Ordering::SeqCst);
    let first = trial.call("lines", "first")?;
    super::wait_until("the line of the first call", || {
        super::probe::Probe::count(&trial.probe.lines) >= 1
    })?;
    let waiting = [
        trial.call("flood_err", "second")?,
        trial.call("flood_err", "third")?,
    ];
    fs::File::create(trial.dir().join("go"))?;
    for pending in std::iter::once(&first).chain(&waiting) {
        let done = trial.answer(pending)?;
        assert_eq!(done.status, Status::Done, "{done:?}");
    }
    Ok(())
}

#[test]
fn a_pipe_never_taken_is_handed_to_a_reading_thread_born_again() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    trial.launch().settings.call_wait = Duration::from_secs(20);
    // The reading thread ends before it takes the pipe of a call that writes more than a pipe
    // holds: another is born and given it, and the call ends, never blocked.
    trial.probe.reader_falls.store(true, Ordering::SeqCst);
    let pending = trial.call("flood_err", "child")?;
    let done = trial.answer(&pending)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    Ok(())
}

#[test]
#[cfg(unix)]
fn a_drain_refused_by_a_dead_reading_thread_still_reads_the_stream_of_the_call() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    // The reading thread ends before it takes the pipe of the call, its end held unheard until
    // the leader ended and its drain was refused: the pipe goes to a reading thread born again,
    // drained, and the end of the errors of the call is read.
    trial.probe.reader_falls.store(true, Ordering::SeqCst);
    trial.probe.hold_gone.store(true, Ordering::SeqCst);
    let pending = trial.call("fail", "child")?;
    let failed = trial.answer(&pending)?;
    assert_eq!(
        failed.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{failed:?}"
    );
    assert!(
        trial
            .detail(&failed, "error_tail")
            .contains("error[E0425]: cannot find value"),
        "{failed:?}"
    );
    Ok(())
}
