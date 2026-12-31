//! The topics of the loop, said by the board of the status at the end of a cycle, and
//! `frame.wait`, which waits on them
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` and
//! `010-reglages.md` `005-scene-immobile-et-latence.md` A14.133, A17.159 and 161).

use t3dd_command::test_support::{interface_person, listen, result_now};
use t3dd_command::{CallRequest, CallSource, CallTicket, Envelope, SourceId, Status};
use t3dd_frame::commands::{
    FramePauseCommand, FrameResumeCommand, FrameStepCommand, FrameWaitCommand, STAGE_FAILED,
    STATE_PUBLISHED, StepResult, TRACK_PAUSED, TRACK_RESUMED, TRACK_STEPPED, TRACK_TICKED,
    TRACK_TIME_DROPPED, WaitResult,
};

use super::bench::{Bench, result_of};
use crate::l2_common::within;
use t3dd_base::test_support::allocations_of;

/// What `frame.wait` answers at once to `args`.
fn wait_now(bench: &Bench, args: &str) -> Result<WaitResult, String> {
    result_now(&bench.status, FrameWaitCommand::NAME, args)
}

/// Fixed (test): the steps of time played before a count, so that every reserve is made.
const WARM: u32 = 6;
/// Fixed (test): the steps of time a count of the allocations covers.
const SAID: u32 = 4;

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
        bench.steps_of_time(WARM);
        // The steps said while a listener is subscribed, then the pause said: nothing allocated
        // on the conductor's thread.
        let counted = allocations_of!(|| bench.steps_of_time(SAID));
        assert_eq!(counted, 0, "the conductor allocated to say the steps");
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let counted = allocations_of!(|| bench.steps_of_time(SAID));
        assert_eq!(counted, 0, "the conductor allocated to say the pause");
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

/// What `frame.wait` answers to `args` from `source`, which may wait: a pending answer when the
/// condition is not true at once.
fn wait_from(bench: &Bench, source: &mut CallSource, args: &str) -> Box<Envelope> {
    match bench
        .status
        .call(source, CallRequest::json(FrameWaitCommand::NAME, args))
    {
        CallTicket::Ready(envelope) => envelope,
        CallTicket::Queued(_) => panic!("a wait on topics answers at once"),
    }
}

/// A wait whose condition is not true when it counts itself asks the loop to publish its state:
/// the next cycle says `frame.state_published` after its records, once, and the wait is judged
/// again on it; it answers when its condition holds, at the cycle that makes it hold, never at
/// its deadline, and never a false answer
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A19.176).
#[test]
fn wait_never_answers_false() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.topics.published", false);
        bench.steps_of_time(WARM);
        let (topics, mut sorter) =
            listen(&bench.status, &[STATE_PUBLISHED.name], SourceId::live(8))
                .unwrap_or_else(|said| panic!("{said}"));
        let mut source = interface_person();
        let raw = track.to_raw();
        let waiting = wait_from(
            &bench,
            &mut source,
            &format!(r#"{{"track":"{raw}","ticks":3,"wait_ms":60000}}"#),
        );
        assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
        // The cycle after the wait says the state published, once, with nothing allocated on
        // the conductor's thread.
        let counted = allocations_of!(|| bench.step());
        assert_eq!(counted, 0, "the conductor allocated to publish its state");
        bench.status.sort_events(&mut sorter);
        let published = bench.status.read_events(&topics, 0, usize::MAX).events;
        assert_eq!(
            published.len(),
            1,
            "one publication asked, one said: {published:?}"
        );
        // Until its steps are played, no answer; then the answer, reached.
        let mut answer = None;
        for _ in 0..8 {
            bench.step();
            bench.status.sort_events(&mut sorter);
            if let Some(answered) = bench.status.service_waits(&mut source).pop() {
                answer = Some(answered);
                break;
            }
        }
        let answered = answer.unwrap_or_else(|| panic!("the wait answers before its deadline"));
        assert_eq!(answered.invocation, waiting.invocation);
        let found = answered
            .result_as::<WaitResult>()
            .unwrap_or_else(|| panic!("the answer of the wait: {answered:?}"));
        assert!(found.reached, "never a false answer: {found:?}");
        // The wait asked once: nothing more is said.
        bench.steps_of_time(4);
        bench.status.sort_events(&mut sorter);
        let after = bench.status.read_events(&topics, 0, usize::MAX).events;
        assert_eq!(after.len(), 1, "said only when asked: {after:?}");
    });
}

/// A thousand cycles without a wait: the loop never says `frame.state_published`.
#[test]
fn waits_cost_the_loop_nothing_without_a_waiter() {
    within(|| {
        let mut bench = Bench::new();
        let _ = bench.track("l6b.topics.no_wait", false);
        let (topics, mut sorter) =
            listen(&bench.status, &[STATE_PUBLISHED.name], SourceId::live(9))
                .unwrap_or_else(|said| panic!("{said}"));
        for _ in 0..1_000 {
            bench.step();
        }
        bench.status.sort_events(&mut sorter);
        let said = bench.status.read_events(&topics, 0, usize::MAX).events;
        assert!(said.is_empty(), "no publication without a wait: {said:?}");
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
        let played: StepResult = result_of(&answer);
        let to = played
            .last_tick
            .map(|last| last + 1)
            .unwrap_or_else(|| panic!("the three steps were played: {played:?}"));
        let from = to
            .checked_sub(3)
            .unwrap_or_else(|| panic!("three steps end past the third: {to}"));
        // Resumed, then far behind: the steps past the backlog are dropped.
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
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
            [[raw, from, to, 0]],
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

/// A `frame.resume` that ends the steps of a `frame.step` before their last: `frame.stepped`
/// says they ended where the resume ended them, the next step then, never a step the track
/// played after it, resumed.
#[test]
fn the_steps_a_resume_ends_are_said_where_it_ended_them() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.topics.resumed", true);
        let (topics, mut sorter) = listen(&bench.status, &[TRACK_STEPPED.name], SourceId::live(9))
            .unwrap_or_else(|said| panic!("{said}"));
        let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1000}"#);
        let _ = bench.first_answer(step);
        bench.steps_of_time(4);
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
        // Far behind: the lot that ends the steps is followed at once by others, in the same
        // cycle, the track resumed.
        bench.leap(100);
        let answer = bench.final_answer(step);
        let played: StepResult = result_of(&answer);
        assert!(played.cut_short, "the resume ended the steps: {played:?}");
        let ended = played
            .last_tick
            .map(|last| last + 1)
            .unwrap_or_else(|| panic!("steps were played: {played:?}"));
        let _ = bench.final_answer(resume);
        // The track plays on, resumed.
        bench.steps_of_time(4);
        bench.status.sort_events(&mut sorter);
        let events = bench.status.read_events(&topics, 0, usize::MAX).events;
        let said: Vec<[u64; 4]> = events
            .iter()
            .map(|event| {
                let [a, b, c, d, ..] = event.payload;
                [a, b, c, d]
            })
            .collect();
        assert_eq!(said.len(), 1, "the steps said once: {said:?}");
        assert_eq!(
            said[0][2], ended,
            "said ended where the resume ended them: {said:?}, the answer {played:?}"
        );
        assert_eq!(said[0][3], 1, "cut short");
    });
}
