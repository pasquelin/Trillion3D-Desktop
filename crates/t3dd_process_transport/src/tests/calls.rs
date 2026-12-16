//! The calls, the queue, the stops, the files, the settings read again and the threads at rest
//! (amendment 74, points 4, 9, 10 and 11).

use core::num::NonZeroU32;
use std::fs::{self, File};
use std::time::{Duration, SystemTime};

use t3dd_command::Status;
use t3dd_command::codes;

use super::probe::Probe;
use super::{CALL_WAIT_SETTING, Outcome, QUIET_LOOK, Trial, wait_until};
use crate::LONGEST_CALL_WAIT;
use crate::bounds::{NOT_LAUNCHED, OUTPUT_FOLDER};

/// A call `hang` named `first` in flight, then a call `envelope` named `second` waiting behind
/// it: their `pending`.
fn one_in_flight_one_waiting(
    trial: &mut Trial,
) -> Outcome<(Box<t3dd_command::Envelope>, Box<t3dd_command::Envelope>)> {
    let first = trial.call("hang", "first")?;
    trial.dir.ready("first")?;
    trial.dir.ready("grandchild")?;
    let second = trial.call("envelope", "second")?;
    Ok((first, second))
}

#[test]
fn a_full_queue_answers_busy_naming_the_provider() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial
        .launch()
        .description
        .as_mut()
        .map_err(|reason| reason.clone())?
        .queue_capacity = NonZeroU32::MIN;
    trial.enabled()?;
    let (first, second) = one_in_flight_one_waiting(&mut trial)?;
    // One waiting fills a queue of one: one more answers busy at once, naming the provider.
    let third = trial.call("envelope", "third")?;
    let busy = trial.answer(&third)?;
    assert_eq!(busy.error_code(), Some(codes::BUSY), "{busy:?}");
    assert_eq!(trial.detail(&busy, "provider"), "dev");
    assert!(!trial.dir().join("third.ran").exists());
    trial.cancel(&first)?;
    trial.answer(&first)?;
    let done = trial.answer(&second)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    Ok(())
}

#[test]
fn a_stop_never_waits_behind_calls() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let (first, second) = one_in_flight_one_waiting(&mut trial)?;
    // The cancel of the call waiting is answered while the call in flight still runs.
    trial.cancel(&second)?;
    let cancelled = trial.answer(&second)?;
    assert_eq!(cancelled.error_code(), Some(codes::CANCELLED));
    assert!(
        trial.dir.lives("first"),
        "the call in flight was not waited for"
    );
    // The provider disabled: its call in flight stopped and answered, nothing waited for.
    let disabled = trial.ask("command.provider.disable", r#"{"provider":"dev"}"#)?;
    if disabled.status == Status::Pending {
        trial.answer(&disabled)?;
    }
    let stopped = trial.answer(&first)?;
    assert_eq!(stopped.error_code(), Some(codes::CANCELLED), "{stopped:?}");
    trial.dir.ended("first")?;
    trial.dir.ended("grandchild")?;
    Ok(())
}

#[test]
fn cancelling_a_waiting_call_writes_nothing() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let (first, second) = one_in_flight_one_waiting(&mut trial)?;
    trial.cancel(&second)?;
    let cancelled = trial.answer(&second)?;
    assert_eq!(cancelled.error_code(), Some(codes::CANCELLED));
    assert_eq!(trial.detail(&cancelled, "written"), "none");
    trial.cancel(&first)?;
    trial.answer(&first)?;
    // Never launched.
    assert!(!trial.dir().join("second.ran").exists());
    Ok(())
}

#[test]
fn a_tool_that_does_not_build_answers_provider_failed_with_the_tail_of_its_errors() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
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
    assert!(
        trial
            .detail(&failed, "exit")
            .contains(&super::roles::NOT_BUILT.to_string()),
        "{failed:?}"
    );
    Ok(())
}

#[test]
fn a_dead_transport_thread_is_born_again_at_the_next_call() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    trial
        .probe
        .fall
        .store(true, core::sync::atomic::Ordering::SeqCst);
    let fallen = trial.call("hang", "first")?;
    let failed = trial.answer(&fallen)?;
    assert_eq!(
        failed.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{failed:?}"
    );
    // The guard of the tree in flight stopped it whole.
    trial.dir.ended("first")?;
    trial.dir.ended("grandchild")?;
    let next = trial.call("envelope", "second")?;
    let done = trial.answer(&next)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    Ok(())
}

#[test]
fn the_outputs_of_a_call_are_removed_at_its_end() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let pending = trial.call("envelope", "child")?;
    trial.answer(&pending)?;
    let failed = trial.call("fail", "failing")?;
    trial.answer(&failed)?;
    let outputs = trial.probe.outputs();
    assert_eq!(outputs.len(), 3, "{outputs:?}");
    for output in outputs {
        assert!(!output.exists(), "{} is left", output.display());
    }
    Ok(())
}

#[test]
fn only_outputs_older_than_the_upper_bound_of_the_wait_are_removed_at_birth() -> Outcome {
    let folder = std::env::temp_dir().join(OUTPUT_FOLDER);
    fs::create_dir_all(&folder)?;
    let trial = Trial::of("plain")?;
    let made = |age: Duration, word: &str| -> Outcome<std::path::PathBuf> {
        let path = folder.join(format!(
            "trial-{word}-{}.out",
            trial
                .dir()
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        ));
        let file = File::create(&path)?;
        file.set_modified(SystemTime::now() - age)?;
        Ok(path)
    };
    let old = made(LONGEST_CALL_WAIT + Duration::from_secs(60), "old")?;
    let young = made(LONGEST_CALL_WAIT - Duration::from_secs(60), "young")?;
    let mut trial = trial;
    trial.enabled()?;
    assert!(
        !old.exists(),
        "an output older than the longest wait is left"
    );
    assert!(
        young.exists(),
        "an output younger than the longest wait is removed"
    );
    fs::remove_file(young)?;
    Ok(())
}

#[test]
fn two_transports_in_one_process_share_no_file() -> Outcome {
    let mut one = Trial::of("plain")?;
    let mut other = Trial::of("plain")?;
    for trial in [&mut one, &mut other] {
        trial.enabled()?;
        let pending = trial.call("envelope", "child")?;
        trial.answer(&pending)?;
    }
    let names = |probe: &Probe| -> Vec<String> {
        probe
            .outputs()
            .iter()
            .filter_map(|output| {
                output
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .collect()
    };
    let (one_names, other_names) = (names(&one.probe), names(&other.probe));
    // The same numbers of calls, two names: the instance is in each.
    assert_eq!(one_names.len(), other_names.len());
    for (one_name, other_name) in one_names.iter().zip(&other_names) {
        assert_ne!(one_name, other_name);
        assert_eq!(one_name.rsplit('-').next(), other_name.rsplit('-').next());
    }
    Ok(())
}

#[test]
fn the_launch_description_is_read_again_at_each_catalogue_read() -> Outcome {
    let mut trial = Trial::of("plain")?;
    let described = trial.launch().description.clone();
    let missing = trial.dir().join("no-such-program");
    trial
        .launch()
        .description
        .as_mut()
        .map_err(|reason| reason.clone())?
        .program = missing;
    let refused = trial.enable()?;
    assert_eq!(
        refused.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{refused:?}"
    );
    // "Retry": the program and the capacity changed meanwhile are taken.
    let mut retried = described?;
    retried.queue_capacity = NonZeroU32::MIN;
    trial.launch().description = Ok(retried);
    let before = trial.launch().describes;
    trial.enabled()?;
    assert_eq!(trial.launch().describes, before + 1);
    let (first, _second) = one_in_flight_one_waiting(&mut trial)?;
    let third = trial.call("envelope", "third")?;
    let busy = trial.answer(&third)?;
    assert_eq!(busy.error_code(), Some(codes::BUSY), "{busy:?}");
    trial.cancel(&first)?;
    trial.answer(&first)?;
    Ok(())
}

#[test]
fn the_call_settings_are_read_at_each_call_and_at_each_pause() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let first = trial.call("hang", "first")?;
    trial.dir.ready("grandchild")?;
    // A deadline changed during a call is for the next one.
    trial.launch().settings.call_wait = Duration::from_secs(1);
    trial.cancel(&first)?;
    let cancelled = trial.answer(&first)?;
    assert_eq!(
        cancelled.error_code(),
        Some(codes::CANCELLED),
        "{cancelled:?}"
    );
    let second = trial.call("hang", "second")?;
    let timed_out = trial.answer(&second)?;
    assert_eq!(
        timed_out.error_code(),
        Some(codes::PROVIDER_TIMED_OUT),
        "{timed_out:?}"
    );
    // Under macOS only, the one system that answers the wait for a frozen child, which then
    // pauses.
    #[cfg(target_vendor = "apple")]
    {
        // A pause changed while a child is frozen is for the next pause.
        trial.launch().settings.call_wait = super::CALL_WAIT;
        trial.launch().settings.stopped_look = Duration::from_secs(2);
        let frozen = trial.call("freeze", "frozen")?;
        trial.dir.ready("frozen")?;
        wait_until("a first pause", || {
            Probe::count(&trial.probe.looks_again) >= 1
        })?;
        trial.launch().settings.stopped_look = super::STOPPED_LOOK;
        let looked = Probe::count(&trial.probe.looks_again);
        wait_until("the pauses read again", || {
            Probe::count(&trial.probe.looks_again) >= looked + 5
        })?;
        rustix::process::kill_process(
            rustix::process::Pid::from_raw(trial.number("frozen")?).ok_or("no number")?,
            rustix::process::Signal::CONT,
        )?;
        let done = trial.answer(&frozen)?;
        assert_eq!(done.status, Status::Done, "{done:?}");
    }
    Ok(())
}

#[test]
fn a_refused_description_launches_nothing_and_answers_provider_failed() -> Outcome {
    let mut trial = Trial::of("plain")?;
    let described = trial.launch().description.clone();
    trial.launch().description = Err("no repository of the engine found".to_owned());
    let refused = trial.enable()?;
    assert_eq!(
        refused.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{refused:?}"
    );
    assert_eq!(Probe::count(&trial.probe.launches), 0);
    trial.launch().description = described;
    trial.enabled()?;
    // A deadline past the longest wait of any call: nothing launched, the setting named.
    trial.launch().settings.call_wait = LONGEST_CALL_WAIT + Duration::from_secs(1);
    let launches = Probe::count(&trial.probe.launches);
    let pending = trial.call("envelope", "child")?;
    let failed = trial.answer(&pending)?;
    assert_eq!(
        failed.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{failed:?}"
    );
    assert!(
        trial
            .detail(&failed, "error_tail")
            .contains(CALL_WAIT_SETTING)
    );
    assert_eq!(trial.detail(&failed, "exit"), NOT_LAUNCHED);
    assert_eq!(Probe::count(&trial.probe.launches), launches);
    assert!(!trial.dir().join("child.ran").exists());
    Ok(())
}

#[test]
fn a_catalogue_past_its_bound_answers_too_large_and_reads_nothing_more() -> Outcome {
    let mut values = t3dd_command::test_support::test_command_settings();
    values.provider_read_bytes_max = 2 << 20;
    let mut trial = Trial::with("big", values)?;
    let refused = trial.enable()?;
    assert_eq!(
        refused.error_code(),
        Some(codes::LIMIT_EXCEEDED),
        "{refused:?}"
    );
    assert_eq!(
        trial
            .probe
            .output_bytes
            .load(core::sync::atomic::Ordering::SeqCst),
        0
    );
    Ok(())
}

#[test]
fn a_transport_at_rest_wakes_nothing() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.launch().description = Err("nothing to launch".to_owned());
    // The first request bears the three threads; nothing is launched.
    trial.enable()?;
    assert_eq!(
        trial
            .probe
            .threads
            .load(core::sync::atomic::Ordering::SeqCst),
        3
    );
    let rounds = |probe: &Probe| {
        (
            Probe::count(&probe.transport_rounds),
            Probe::count(&probe.waiter_rounds),
            Probe::count(&probe.reader_rounds),
        )
    };
    let at_rest = rounds(&trial.probe);
    std::thread::sleep(QUIET_LOOK);
    assert_eq!(rounds(&trial.probe), at_rest, "a thread at rest woke");
    assert_eq!(at_rest.1, 0, "the waiting thread woke before a call");
    assert_eq!(at_rest.2, 0, "the reading thread woke before a call");
    Ok(())
}

#[test]
fn the_end_of_a_call_is_seen_without_polling() -> Outcome {
    let mut trial = Trial::of("plain")?;
    trial.enabled()?;
    let pending = trial.call("lines", "child")?;
    wait_until("the event line", || Probe::count(&trial.probe.lines) >= 1)?;
    File::create(trial.dir().join("go"))?;
    trial.answer(&pending)?;
    // One wait per call: no look again, no pause.
    assert_eq!(Probe::count(&trial.probe.looks_again), 0);
    assert_eq!(
        Probe::count(&trial.probe.waiter_rounds),
        Probe::count(&trial.probe.launches)
    );
    Ok(())
}
