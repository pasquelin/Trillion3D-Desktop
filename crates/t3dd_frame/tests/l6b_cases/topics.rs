//! The topics of the loop, said by the board of the status at the end of a cycle, and
//! `frame.wait`, which waits on them (`docs/design/frame.md` amendment 14 point 133, amendment
//! 17 points 159 and 161).

use t3dd_command::SourceId;
use t3dd_command::test_support::{listen, result_now};
use t3dd_frame::commands::{
    FramePauseCommand, FrameStepCommand, FrameWaitCommand, STAGE_FAILED, TRACK_PAUSED,
    TRACK_RESUMED, TRACK_STEPPED, TRACK_TICKED, TRACK_TIME_DROPPED, WaitResult,
};

use super::bench::Bench;
use crate::l2_common::within;

/// What `frame.wait` answers at once to `args`.
fn wait_now(bench: &Bench, args: &str) -> Result<WaitResult, String> {
    result_now(&bench.status, FrameWaitCommand::NAME, args)
}

#[test]
fn the_board_says_steps_and_a_pause_with_its_call() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.topics.said", false);
        let (topics, mut sorter) = listen(
            &bench.status,
            &[TRACK_TICKED.name, TRACK_PAUSED.name, TRACK_RESUMED.name],
            SourceId::live(7),
        )
        .unwrap_or_else(|said| panic!("{said}"));
        bench.steps_of_time(6);
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let _ = bench.final_answer(pause);
        bench.steps_of_time(2);
        bench.status.sort_events(&mut sorter);
        let events = bench.status.read_events(&topics, 0, usize::MAX).events;
        let ticked = topics.first().copied();
        let paused = topics.get(1).copied();
        let ticks: Vec<_> = events
            .iter()
            .filter(|event| Some(event.topic) == ticked.map(|topic| topic.0))
            .collect();
        assert!(!ticks.is_empty(), "the steps are said: {events:?}");
        // The runs said follow each other, without a gap nor a double.
        for pair in ticks.windows(2) {
            let [before, after] = pair else { continue };
            assert_eq!(
                after.payload[1],
                before.payload[2] + 1,
                "{before:?} then {after:?}"
            );
        }
        let pauses: Vec<_> = events
            .iter()
            .filter(|event| Some(event.topic) == paused.map(|topic| topic.0))
            .collect();
        assert_eq!(pauses.len(), 1, "one pause said: {events:?}");
        let said = pauses[0];
        assert_eq!(said.payload[0], u64::from(track.to_raw()));
        assert_eq!(said.payload[2], u64::MAX, "a track alone has no group");
        assert_eq!(
            said.invocation,
            (pause.source.to_word(), pause.seq),
            "the pause carries the call that asked it"
        );
        // Nothing is said while it stays paused.
        let last = ticks.last().map_or(0, |event| event.payload[2]);
        assert!(last < said.payload[1], "no step said after the pause");
    });
}

#[test]
fn a_wait_answers_at_once_with_the_state_it_reads() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.topics.wait", false);
        bench.steps_of_time(4);
        let raw = track.to_raw();
        let reached = wait_now(&bench, &format!(r#"{{"track":"{raw}","until_tick":1}}"#))
            .unwrap_or_else(|said| panic!("{said}"));
        assert!(reached.reached, "{reached:?}");
        assert_eq!(reached.state, "awake");
        let not_yet = wait_now(&bench, &format!(r#"{{"track":"{raw}","ticks":1000}}"#))
            .unwrap_or_else(|said| panic!("{said}"));
        assert!(!not_yet.reached, "{not_yet:?}");
        assert_eq!(not_yet.tick, reached.tick, "the state read now");
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let _ = bench.final_answer(pause);
        bench.step();
        let paused = wait_now(
            &bench,
            &format!(r#"{{"track":"{raw}","until_paused":true}}"#),
        )
        .unwrap_or_else(|said| panic!("{said}"));
        assert!(paused.reached && paused.state == "paused", "{paused:?}");
        for args in [
            format!(r#"{{"track":"{raw}"}}"#),
            format!(r#"{{"track":"{raw}","until_tick":3,"until_paused":true}}"#),
        ] {
            let said = wait_now(&bench, &args)
                .err()
                .unwrap_or_else(|| panic!("{args} is refused"));
            assert!(said.contains("invalid_arguments"), "{args}: {said}");
        }
    });
}

/// The end of a `frame.step`, the time a track drops when it falls behind past its backlog,
/// and a lot that fails, each said once by the board, with what they say.
#[test]
fn the_board_says_steps_ended_time_dropped_and_a_lot_failed() {
    within(|| {
        let mut bench = Bench::new();
        let (track, world) = bench.track_breaking("l6b.topics.ends", true);
        let (topics, mut sorter) = listen(
            &bench.status,
            &[
                TRACK_STEPPED.name,
                TRACK_TIME_DROPPED.name,
                STAGE_FAILED.name,
            ],
            SourceId::live(8),
        )
        .unwrap_or_else(|said| panic!("{said}"));
        let topic = |at: usize| topics.get(at).map_or(u16::MAX, |topic| topic.0);
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":3}"#);
        let answer = bench.final_answer(step);
        let played: t3dd_frame::commands::StepResult = super::bench::result_of(&answer);
        let to = played.last_tick.map_or(0, |last| last + 1);
        // Resumed, then far behind: the steps past the backlog are dropped.
        let resume = bench.call(track, t3dd_frame::commands::FrameResumeCommand::NAME, "{}");
        let _ = bench.final_answer(resume);
        bench.leap(100_000);
        bench.steps_of_time(2);
        // Its next step fails: the track pauses at its fault.
        Bench::break_next(world);
        bench.steps_of_time(4);
        bench.status.sort_events(&mut sorter);
        let events = bench.status.read_events(&topics, 0, usize::MAX).events;
        let of = |at: usize| -> Vec<[u64; 4]> {
            events
                .iter()
                .filter(|event| event.topic == topic(at))
                .map(|event| {
                    let [a, b, c, d, ..] = event.payload;
                    [a, b, c, d]
                })
                .collect()
        };
        let raw = u64::from(track.to_raw());
        assert_eq!(
            of(0),
            [[raw, to - 3, to, 0]],
            "the steps said once, from where they began to where they paused: {events:?}"
        );
        let dropped = of(1);
        assert_eq!(dropped.len(), 1, "the time dropped said once: {events:?}");
        assert!(
            dropped[0][0] == raw && dropped[0][1] > 0 && dropped[0][2] > 0,
            "{dropped:?}"
        );
        assert_eq!(
            of(2),
            [[0, raw, 1, 0]],
            "a lot of steps that failed, said once: {events:?}"
        );
    });
}
