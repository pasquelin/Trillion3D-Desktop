//! What the control of a track promises of its lots
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md`): a pause
//! and a run leave the same records, the held answer of a group leaves from node 1 in a lot of no
//! step, `frame.paused` says the common step, and a call dated by a time code is applied at the
//! step the code falls in, played or replayed.

use t3dd_base::test_support::name_key;
use t3dd_base::{Rate, RationalTime, TickIndex, Timecode, TimecodeFormat, TrackId};
use t3dd_command::test_support::listen;
use t3dd_command::{
    DateTarget, HostFacts, PlayerTable, Registry, RegistryBuilder, SourceId, Status, TimeBase,
    TimeBaseName,
};
use t3dd_frame::commands::{
    FRAME_SET, FramePauseCommand, FrameResumeCommand, FrameStepCommand, HistoryRecordEntry,
    TRACK_PAUSED,
};
use t3dd_frame::conductor::FrameSettings;

use super::bench::{Bench, DIRECTORY, REPLAY_STEPS, WORKERS, paused_at, result_of, script_of};
use super::tally::{Total, calls, read_boundary};
use crate::l2_common::{service_lots, step_lots, within};

/// Fixed (test): the steps of time played before a call, so that the tracks have played some.
const WARM: u32 = 4;

/// Fixed (test): the steps played before the pause.
const PLAYED: u32 = 100;

/// Fixed (test): the calls of `frame.step` during the pause, one step each.
const STEPPED: u32 = 10;

/// What a record says besides its numbers: two steps recorded alike give the same.
fn shape(record: &HistoryRecordEntry) -> [bool; 7] {
    [
        record.start_ns.is_some(),
        record.end_ns.is_some(),
        record.due_ns.is_some(),
        record.duration_ns > 0,
        record.lot > 0,
        record.settings_applied,
        record.slept > 0,
    ]
}

/// A hundred steps, a pause, ten steps asked one by one, a resume: each step played leaves one
/// record, in order, of the same fields filled, and the pause is a lot of no step, whose only trace
/// is the step it cut.
#[test]
fn pause_and_run_record_alike() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.promised.alike", false);
        bench.steps_of_time(PLAYED);
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let paused = paused_at(&bench.final_answer(pause));
        assert!(paused >= u64::from(PLAYED));
        for _ in 0..STEPPED {
            let step = bench.call(track, FrameStepCommand::NAME, r#"{"steps":1}"#);
            assert_eq!(bench.final_answer(step).status, Status::Done);
        }
        let stepped = paused + u64::from(STEPPED);
        assert_eq!(bench.steps(track), stepped, "one step a call, none between");
        let resume = bench.call(track, FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.final_answer(resume).status, Status::Done);
        bench.steps_of_time(PLAYED);
        let page = bench
            .history(&format!(
                r#"{{"track":"{}","limit":16000}}"#,
                track.to_raw()
            ))
            .unwrap_or_else(|said| panic!("the history: {said}"));
        assert_eq!(page.lost, 0);
        let (cut, played): (Vec<_>, Vec<_>) = page
            .records
            .iter()
            .filter(|record| !record.service)
            .partition(|record| record.cut);
        let ticks: Vec<u64> = played.iter().map(|record| record.tick).collect();
        assert_eq!(ticks, (0..bench.steps(track)).collect::<Vec<_>>());
        let first = played.first().map(|record| shape(record));
        for record in &played {
            assert_eq!(Some(shape(record)), first, "another shape: {record:?}");
        }
        // The lots of the pause played no step: they leave no record of a step played.
        assert!(cut.iter().all(|record| record.end_ns.is_none()));
        let mut lots: Vec<u64> = played.iter().map(|record| record.lot).collect();
        lots.dedup();
        assert!(lots.is_sorted(), "the lots in their order: {lots:?}");
        let without = step_lots(&bench.rig, track) - lots.len() as u64;
        assert!(without > 0, "the pause is a lot of no step");
        // The ten steps, each in a lot of its own, as many as the calls.
        let asked = played
            .iter()
            .filter(|record| (paused..stepped).contains(&record.tick));
        assert!(asked.clone().all(|record| record.rank == 0));
        assert_eq!(asked.count(), STEPPED as usize);
    });
}

/// A pause of a group already paused is held, then answered: no track plays a step nor has a lot of
/// service, and lots of steps of no step carry the call, then its answer.
#[test]
fn held_answer_comes_from_node_1() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track("l6b.promised.first", true);
        let second = bench.track("l6b.promised.second", true);
        bench.group(&[first, second], None);
        bench.steps_of_time(WARM);
        let counts = |bench: &Bench| {
            [first, second].map(|track| (bench.steps(track), service_lots(&bench.rig, track)))
        };
        let before = counts(&bench);
        let lots = step_lots(&bench.rig, first);
        let pause = bench.call(first, FramePauseCommand::NAME, "{}");
        assert_eq!(bench.first_answer(pause).status, Status::Pending);
        let answer = bench.final_answer(pause);
        assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
        assert_eq!(counts(&bench), before, "no step, no lot of service");
        assert!(
            step_lots(&bench.rig, first) >= lots + 2,
            "a lot of no step takes the call, another answers it"
        );
    });
}

/// `frame.paused` says each track of a group paused by one call: the common step, the group, and
/// the invocation of the call.
#[test]
fn paused_topic_carries_the_common_step() {
    within(|| {
        let mut bench = Bench::new();
        let first = bench.track("l6b.promised.said_first", false);
        let second = bench.track("l6b.promised.said_second", false);
        let group = bench.group(&[first, second], None);
        bench.steps_of_time(WARM);
        let (topics, mut sorter) = listen(&bench.status, &[TRACK_PAUSED.name], SourceId::live(7))
            .unwrap_or_else(|said| panic!("{said}"));
        let pause = bench.call(second, FramePauseCommand::NAME, "{}");
        let common = paused_at(&bench.final_answer(pause));
        bench.steps_of_time(WARM);
        bench.status.sort_events(&mut sorter);
        let events = bench.status.read_events(&topics, 0, usize::MAX).events;
        let mut said: Vec<_> = events
            .iter()
            .map(|event| (event.payload[0], event.payload[1], event.payload[2]))
            .collect();
        said.sort_unstable();
        let of = |track: TrackId| (u64::from(track.to_raw()), common, u64::from(group.to_raw()));
        assert_eq!(said, [of(first), of(second)], "{events:?}");
        for event in &events {
            assert_eq!(
                event.invocation,
                (pause.source.to_word(), pause.seq),
                "the call that paused the group: {event:?}"
            );
        }
    });
}

/// Fixed (test): the images a second of the source of time codes.
const CODES: Rate = Rate::whole(25);

/// Fixed (test): the steps a second of the tracks of the bench, as their settings declare it.
const STEPS: Rate = Rate::whole(120);

/// Fixed (test): the image of the time code the call is dated by.
const CODE_IMAGE: u16 = 5;

/// A source of time codes that starts with the track, `CODES` images a second.
struct Desk;

impl TimeBase for Desk {
    fn name(&self) -> TimeBaseName {
        TimeBaseName(name_key("desk"))
    }

    fn timecode_format(&self) -> Option<TimecodeFormat> {
        Some(TimecodeFormat {
            rate: CODES,
            drop_frame: false,
        })
    }

    fn rate(&self) -> Rate {
        CODES
    }

    fn span_of_step(&self, step: TickIndex) -> Option<(RationalTime, RationalTime)> {
        let at = |step: u64| RationalTime::new(i64::try_from(step).unwrap_or(i64::MAX), STEPS);
        Some((at(step.0), at(step.0 + 1)))
    }
}

/// The registry of the bench, `Desk` registered in it as a time base.
fn commands_with_desk() -> Registry {
    let settings = t3dd_command::test_support::test_command_settings();
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings, HostFacts::for_tests());
    for set in [&calls::SET, &FRAME_SET] {
        builder
            .add_set(set)
            .unwrap_or_else(|error| panic!("the commands: {error}"));
    }
    builder
        .add_time_base(Box::new(Desk))
        .unwrap_or_else(|error| panic!("the time base: {error}"));
    builder
        .freeze()
        .unwrap_or_else(|error| panic!("the registry: {error}"))
}

/// The digits of the tally of `track`, once its next boundary read them.
fn digits(bench: &mut Bench, track: TrackId) -> u64 {
    let read = bench.call(track, calls::TotalCommand::NAME, "{}");
    result_of::<Total>(&bench.final_answer(read)).digits
}

/// A call dated by a time code of a source registered as a time base is applied at the step the
/// code falls in, after a call given later without a date; the same calls replayed at the steps
/// they were applied at give the same world.
#[test]
fn timecode_source_is_a_time_base() {
    within(|| {
        let bench_of = || {
            let mut bench =
                Bench::played_by(WORKERS, &FrameSettings::default(), commands_with_desk());
            let track = bench.track("l6b.promised.timecode", false);
            let world = &mut bench.rig.home_lot(track).world;
            let (_, limits) = read_boundary(world, STEPS);
            let mut players =
                PlayerTable::new(&limits).unwrap_or_else(|error| panic!("{}", error.0));
            assert!(players.add(true).is_some());
            world
                .insert_resource(players)
                .unwrap_or_else(|error| panic!("the players: {error}"));
            (bench, track)
        };
        let (mut bench, track) = bench_of();
        let date = DateTarget::Timecode {
            source: Desk.name(),
            at: Timecode {
                hours: 0,
                minutes: 0,
                seconds: 0,
                frames: CODE_IMAGE,
            },
            format: None,
        };
        let digit = |digit| format!(r#"{{"digit":{digit}}}"#);
        let dated = bench.call_at(track, calls::PlayDigitCommand::NAME, &digit(2), date);
        let now = bench.call(track, calls::AddDigitCommand::NAME, &digit(1));
        let applied = |bench: &mut Bench, call| {
            let answer = bench.final_answer(call);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            answer
                .applied_at_tick
                .unwrap_or_else(|| panic!("applied at a step: {answer:?}"))
        };
        let first = applied(&mut bench, now);
        let at = applied(&mut bench, dated);
        let image = RationalTime::new(i64::from(CODE_IMAGE), CODES);
        let holds = Desk
            .span_of_step(at)
            .is_some_and(|(start, end)| start <= image && image < end);
        assert!(
            holds,
            "applied at the step {}, not the one of the code",
            at.0
        );
        assert_eq!(digits(&mut bench, track), 12);
        // Replayed at the steps they were applied at.
        let (mut replayed, again) = bench_of();
        let lines = [
            (
                again.to_raw(),
                calls::AddDigitCommand::NAME,
                &*digit(1),
                first.0,
            ),
            (
                again.to_raw(),
                calls::PlayDigitCommand::NAME,
                &*digit(2),
                at.0,
            ),
        ];
        let run = replayed.replay(&script_of(&lines), REPLAY_STEPS);
        assert!(run.is_done(), "the replay is over");
        assert_eq!(digits(&mut replayed, again), 12);
    });
}
