//! The whole tree of a call stopped: cancelled, past its deadline, ended with a grandchild alive;
//! the last signal before the reaping, never after (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, points 5 and 7).

use std::time::Duration;

use t3dd_command::codes;
use t3dd_command::{Envelope, Status};

use super::probe::{Probe, TreeStep};
use super::{CALL_WAIT_SETTING, Outcome, Trial};

/// The call `pending` cancelled and answered: neither its child nor its grandchild lives after.
fn cancelled_tree(trial: &mut Trial, pending: &Envelope) -> Outcome {
    trial.cancel(pending)?;
    trial.answer(pending)?;
    trial.dir.ended("child")?;
    trial.dir.ended("grandchild")?;
    Ok(())
}

/// A call that ends leaving its grandchild alive: done, and the grandchild ended after.
#[track_caller]
fn grandchild_left(trial: &mut Trial) -> Outcome {
    let pending = trial.call("leave_grandchild", "child")?;
    let done = trial.answer(&pending)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    trial.dir.ended("grandchild")?;
    Ok(())
}

#[test]
fn a_stopped_call_leaves_no_process_of_its_tree() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let pending = trial.call("hang", "child")?;
    trial.dir.ready("child")?;
    trial.dir.ready("grandchild")?;
    // Neither the child nor the grandchild lives.
    cancelled_tree(&mut trial, &pending)
}

#[test]
fn cancelling_a_running_save_stops_its_tree_and_says_written_unknown() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let pending = trial.call("hang", "child")?;
    trial.dir.ready("grandchild")?;
    trial.cancel(&pending)?;
    let cancelled = trial.answer(&pending)?;
    assert_eq!(
        cancelled.error_code(),
        Some(codes::CANCELLED),
        "{cancelled:?}"
    );
    assert_eq!(trial.detail(&cancelled, "written"), "unknown");
    trial.dir.ended("child")?;
    trial.dir.ended("grandchild")?;
    Ok(())
}

#[test]
fn a_call_past_its_wait_answers_provider_timed_out_and_its_tree_is_stopped() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    trial.launch().settings.call_wait = Duration::from_secs(1);
    let pending = trial.call("hang", "child")?;
    let timed_out = trial.answer(&pending)?;
    assert_eq!(
        timed_out.error_code(),
        Some(codes::PROVIDER_TIMED_OUT),
        "{timed_out:?}"
    );
    assert_eq!(trial.detail(&timed_out, "setting"), CALL_WAIT_SETTING);
    trial.dir.ended("child")?;
    trial.dir.ended("grandchild")?;
    Ok(())
}

#[test]
fn a_grandchild_alive_after_its_leader_ends_is_stopped_before_the_reaping() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    grandchild_left(&mut trial)?;
    // The last signal of the call came before its reaping.
    let call = Probe::count(&trial.probe.launches);
    let steps: Vec<TreeStep> = trial
        .probe
        .steps()
        .into_iter()
        .filter_map(|(launch, step)| (launch == call).then_some(step))
        .collect();
    assert_eq!(steps, [TreeStep::Signalled, TreeStep::Reaped]);
    Ok(())
}

#[test]
#[cfg(unix)]
fn a_reaped_call_is_never_signalled() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let done = trial.call("envelope", "child")?;
    trial.answer(&done)?;
    let cancelled = trial.call("hang", "hung")?;
    trial.dir.ready("grandchild")?;
    trial.cancel(&cancelled)?;
    trial.answer(&cancelled)?;
    trial.launch().settings.call_wait = Duration::from_secs(1);
    let timed_out = trial.call("hang", "late")?;
    trial.answer(&timed_out)?;
    let steps = trial.probe.steps();
    for call in 1..=Probe::count(&trial.probe.launches) {
        let of_call: Vec<TreeStep> = steps
            .iter()
            .filter_map(|&(launch, step)| (launch == call).then_some(step))
            .collect();
        let reaped = of_call.iter().position(|&step| step == TreeStep::Reaped);
        assert!(reaped.is_some(), "call {call}: {of_call:?}");
        assert!(
            of_call
                .iter()
                .skip(reaped.map_or(0, |at| at + 1))
                .all(|&step| step != TreeStep::Signalled),
            "call {call} signalled after its reaping: {of_call:?}"
        );
    }
    Ok(())
}

/// Under macOS only: there, `waitid` with `EXITED` and `NOWAIT` answers for a child frozen by a
/// signal too, which the wait must not take for an end; Linux and FreeBSD answer only for an end
/// (`WSTOPPED` asked apart), and wait without a pause.
#[test]
#[cfg(target_vendor = "apple")]
fn a_frozen_child_is_not_taken_for_ended_and_is_looked_at_again_after_its_pause() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let pending = trial.call("freeze", "frozen")?;
    trial.dir.ready("frozen")?;
    // Frozen, it has not ended: the wait looks again after its pause, and the call runs on.
    super::wait_until("the frozen child looked at again", || {
        Probe::count(&trial.probe.looks_again) >= 2
    })?;
    assert!(trial.dir.lives("frozen"));
    rustix::process::kill_process(
        rustix::process::Pid::from_raw(trial.number("frozen")?).ok_or("no number")?,
        rustix::process::Signal::CONT,
    )?;
    let done = trial.answer(&pending)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    Ok(())
}

#[test]
#[cfg(windows)]
fn the_job_handle_is_given_back_at_the_end_of_a_call() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    // A grandchild alive in the job when the call ends.
    let pending = trial.call("leave_grandchild", "child")?;
    trial.answer(&pending)?;
    let call = Probe::count(&trial.probe.launches);
    assert!(
        trial.probe.steps().contains(&(call, TreeStep::Reaped)),
        "the handle of the job of the call was not given back"
    );
    // No process of the job lives after the answer.
    trial.dir.ended("grandchild")?;
    Ok(())
}

#[test]
#[cfg(windows)]
fn the_launched_child_is_held_in_its_job() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    // A child is in flight only once held in its job, the concrete type of the last wrapper
    // checked: the grandchild it launches is in the job too, and the stop ends both.
    let pending = trial.call("hang", "child")?;
    trial.dir.ready("grandchild")?;
    cancelled_tree(&mut trial, &pending)
}

#[test]
#[cfg(windows)]
fn the_error_stream_ends_with_the_job() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    // The grandchild holds the error stream after its leader ended: the last signal to the job
    // ends it, and the call ends before its deadline.
    grandchild_left(&mut trial)
}

#[test]
fn a_waiting_thread_fallen_fails_its_call_and_is_born_again() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    // The waiting thread falls with the leader of a call in hand (a panic of the code of the host
    // it calls, under macOS): the call fails, its tree stopped and reaped.
    trial
        .probe
        .waiter_falls
        .store(true, core::sync::atomic::Ordering::SeqCst);
    let frozen = trial.call("hang", "frozen")?;
    let failed = trial.answer(&frozen)?;
    assert_eq!(
        failed.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{failed:?}"
    );
    assert!(
        trial.detail(&failed, "exit").contains("waiting thread"),
        "{failed:?}"
    );
    trial.dir.ended("frozen")?;
    trial.dir.ended("grandchild")?;
    // Another waiting thread serves the next call; the transport, let go, gives the hand back.
    let next = trial.call("envelope", "next")?;
    let done = trial.answer(&next)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    drop(trial);
    Ok(())
}

/// The program that stops closes the providers of its registry while another hold of it lives (in
/// the tool `t3dd`, a call of HTTP past `cli.call_timeout_ms` on a thread of blocking): the leader
/// of the call in flight is reaped before `close_providers` returns, its grandchild ends, and a
/// later call is refused by the federation before it reaches the transport, nothing launched
/// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.14.1). Fault posed: a close that does not wait → the leader still
/// alive at the return.
#[test]
fn closing_the_providers_stops_every_tree_while_the_registry_lives() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let pending = trial.call("hang", "child")?;
    trial.dir.ready("child")?;
    trial.dir.ready("grandchild")?;
    trial.registry.close_providers();
    assert!(
        !trial.dir.lives("child"),
        "the leader reaped before the return"
    );
    trial.dir.ended("grandchild")?;
    let cancelled = trial.answer(&pending)?;
    assert_eq!(
        cancelled.error_code(),
        Some(codes::CANCELLED),
        "{cancelled:?}"
    );
    let launches = Probe::count(&trial.probe.launches);
    let later = trial.call("envelope", "later")?;
    let refused = trial.answer(&later)?;
    assert_eq!(refused.error_code(), Some(codes::CANCELLED), "{refused:?}");
    assert_eq!(Probe::count(&trial.probe.launches), launches);
    Ok(())
}
