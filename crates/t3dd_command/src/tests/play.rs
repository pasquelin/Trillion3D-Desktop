//! The game actions: the stamp of the gate, the order and the checks of node 1, the dates
//! on other bases.

use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_base::{Rate, RationalTime, Timecode, TimecodeFormat};

use super::*;
use crate::codes;
use crate::endpoint::Grants;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket, RecordedStamp};
use crate::ids::{AuthorKind, CallOrigin, SourceId};
use crate::play::{Admission, DateTarget};

#[test]
fn play_stamp_set_by_gate() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track
        .world
        .resource::<PlayerTable>()
        .ok_or("players")?
        .add(true);
    let mut ui = interface();
    let mut agent = linked_agent(7);
    moved(&registry, &mut ui, 0)?;
    track.step(&registry);
    let _ = drain(&registry);
    // The agent binds itself to the player 1, then moves; the interface moves as player 0.
    let bound = called_at_once(&registry, &mut agent, "play.binding.set", "{\"player\":1}")?;
    assert_eq!(bound.status, Status::Done, "{bound:?}");
    moved(&registry, &mut ui, 2)?;
    moved(&registry, &mut agent, 3)?;
    track.step(&registry);
    let delivered = drain(&registry);
    let stamps: Vec<(u32, CallOrigin)> = delivered
        .iter()
        .filter_map(|envelope| {
            envelope
                .stamp
                .map(|stamp| (stamp.player.to_raw(), stamp.origin))
        })
        .collect();
    assert!(
        stamps.contains(&(0, CallOrigin::Local)) && stamps.contains(&(1, CallOrigin::Link)),
        "{stamps:?}"
    );
    assert!(delivered.iter().all(|envelope| {
        envelope
            .to_json(&registry)
            .contains("\"state\":\"authoritative\"")
    }));
    // A binding to a player the world does not know is refused at once.
    let refused = called_at_once(&registry, &mut agent, "play.binding.set", "{\"player\":40}")?;
    assert_eq!(refused.error_code(), Some(codes::UNKNOWN_PLAYER));
    Ok(())
}

#[test]
fn two_sources_one_player_keep_all_actions() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.limits.max_per_tick = 1000;
    let mut ui = interface();
    let mut agent = linked_agent(8);
    for _ in 0..100 {
        moved(&registry, &mut ui, 1)?;
        moved(&registry, &mut agent, 1)?;
    }
    track.step(&registry);
    assert_eq!(track.world.value, 200);
    // A script replayed twice: two derived sources, never duplicates of each other.
    for run in [1, 2] {
        let mut replay = CallSource::replay(run, Grants::interface());
        for seq in 0..10 {
            let stamp = RecordedStamp {
                player: PLAYER_0,
                source: SourceId::replay(run, SourceId::live(3)),
                seq,
                sampled: false,
                late: 0,
            };
            let _ = registry.call(&mut replay, move_stamped(stamp));
        }
    }
    track.step(&registry);
    assert_eq!(track.world.value, 220);
    Ok(())
}

/// A recording made when the replays of `script.run` took the numbers from 2^31 up plays as any
/// other: the number of the replay that plays it stands in place of the one recorded.
#[test]
fn a_source_recorded_under_the_old_numbers_plays_again() -> Outcome {
    for source in ["0r2147483648", "0r4294967295", "2147483647"] {
        let registry = registry()?;
        let mut track = Track::open(&registry, TrackId::MAIN)?;
        let text = format!(
            "{}\n{{\"call\":\"demo.move\",\"args\":{{\"dx\":1}},\"track\":0,\"player\":0,\"source\":\"{source}\",\"seq\":1}}\n",
            r#"{"format":"t3dd.script.v1","seed":"00000000000000a1"}"#
        );
        let script = crate::record::Script::parse(&text)?;
        let number = registry.take_source_number().ok_or("a number")?;
        let mut run = crate::record::ScriptRun::new(script, number, Grants::interface(), true);
        run.submit_due(&registry, TickIndex(0));
        track.step(&registry);
        for envelope in crate::tests::drain(&registry) {
            run.collect(&registry, &envelope);
        }
        assert!(run.stopped().is_none(), "{source}: {:?}", run.stopped());
        assert_eq!((run.is_done(), track.world.value), (true, 1), "{source}");
        run.end(&registry);
    }
    Ok(())
}

#[test]
fn play_duplicates_of_a_script_apply_once() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut replay = CallSource::replay(1, Grants::interface());
    for _ in 0..2 {
        let stamp = RecordedStamp {
            player: PLAYER_0,
            source: SourceId::replay(1, SourceId::live(3)),
            seq: 5,
            sampled: false,
            late: 0,
        };
        let _ = registry.call(&mut replay, move_stamped(stamp));
    }
    track.step(&registry);
    assert_eq!(track.world.value, 1);
    let delivered = drain(&registry);
    assert!(
        delivered
            .iter()
            .any(|envelope| envelope.status == Status::Unchanged
                && envelope.warnings.codes().contains(&codes::DUPLICATE))
    );
    Ok(())
}

#[test]
fn play_rate_limited_and_too_early() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    for _ in 0..8 {
        moved(&registry, &mut ui, 1)?;
    }
    track.step(&registry);
    assert_eq!(track.world.value, i64::from(track.limits.max_per_tick));
    let refused = drain(&registry)
        .iter()
        .filter(|envelope| envelope.error_code() == Some(codes::RATE_LIMITED))
        .count();
    assert_eq!(refused, 8 - usize::try_from(track.limits.max_per_tick)?);
    let far = TickIndex(track.tick + 1000);
    let _ = moved_at(&registry, &mut ui, DateTarget::Tick(far));
    track.step(&registry);
    assert_eq!(drain(&registry)[0].error_code(), Some(codes::TOO_EARLY));
    Ok(())
}

/// A game action of a declared rate: 240 a second.
static RATED_MOVE: CommandDecl = CommandDecl::new(
    "gi.move",
    "Move the player, at a declared rate.",
    desc!(MoveArgs),
    desc!(crate::commands::NoResult),
    Entry::Play(demo_move),
)
.examples(&[Example {
    args: "{\"dx\":1}",
    result: None,
}])
.plan(plan)
.alloc_free()
.play_input(240);

static RATED_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&RATED_MOVE],
    topics: &[],
};

#[test]
fn play_rate_counts_at_the_rate_of_the_track() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&RATED_SET).map(|_| ())
    })?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // The host steps 120 times a second, this track 60: 240 moves a second are 4 a step.
    track.budget.step_ns = 2 * STEP_NS;
    let mut ui = interface();
    for _ in 0..6 {
        match registry.call(&mut ui, CallRequest::json("gi.move", "{\"dx\":1}")) {
            CallTicket::Queued(_) => {}
            CallTicket::Ready(envelope) => return Err(format!("{envelope:?}").into()),
        }
    }
    track.step(&registry);
    assert_eq!(track.world.value, 4, "the quota of the rate of the track");
    let refused = drain(&registry)
        .iter()
        .filter(|envelope| envelope.error_code() == Some(codes::RATE_LIMITED))
        .count();
    assert_eq!(refused, 2);
    Ok(())
}

#[test]
fn play_late_applied_now() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    for _ in 0..5 {
        track.step(&registry);
    }
    let mut ui = interface();
    let _ = moved_at(&registry, &mut ui, DateTarget::Tick(TickIndex(2)));
    track.step(&registry);
    let delivered = drain(&registry);
    assert_eq!(delivered[0].status, Status::Done);
    assert_eq!(delivered[0].late_by, 3);
    Ok(())
}

/// `command.play.late_policy` at `drop`: an action past the step or the instant it aimed at is refused
/// and counted, never the release of a button held. Fault this test is made to see: the policy never
/// read by the boundary.
#[test]
fn play_late_refused_when_the_policy_drops() -> Outcome {
    let registry = registry_with_bases()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.limits.late_policy = crate::LatePolicy::Drop;
    for _ in 0..5 {
        track.step(&registry);
    }
    let mut ui = interface();
    let instant = DateTarget::AudioSample {
        clock: base_name("mixer")?,
        at: RationalTime::new(0, AUDIO_RATE),
    };
    for date in [DateTarget::Tick(TickIndex(2)), instant] {
        let _ = moved_at(&registry, &mut ui, date);
    }
    let _ = moved_at(&registry, &mut ui, DateTarget::Tick(TickIndex(track.tick)));
    track.step(&registry);
    let delivered = drain(&registry);
    let refused = delivered
        .iter()
        .filter(|envelope| envelope.error_code() == Some(codes::TOO_LATE));
    assert_eq!((refused.count(), delivered.len()), (2, 3), "{delivered:?}");
    assert_eq!(track.world.value, 1, "the one in time alone");
    let table = track.world.resource::<PlayerTable>().ok_or("players")?;
    let row = table.rows()[0];
    assert_eq!((row.late, row.late_dropped, row.accepted), (0, 2, 1));
    // The release of a press played comes late: it plays, once.
    let button = |down| {
        Some(crate::play::ButtonChange {
            command: crate::decl::CommandId(1),
            down,
        })
    };
    let stamp = delivered[0].stamp.ok_or("a stamp")?;
    let late = Some(crate::LatePolicy::Drop);
    for (down, late, said) in [
        (true, late, Admission::TooLate),
        (false, late, Admission::TooLate),
        (true, None, Admission::Apply),
        (false, late, Admission::Apply),
        (false, late, Admission::TooLate),
    ] {
        let told = table.admit(&stamp, button(down), TickIndex(9), 9, late);
        assert_eq!(told, said, "{down}");
    }
    Ok(())
}

#[test]
fn play_pending_full_refused() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // The least table a track opens with, one more action than it holds.
    let held = crate::play::PLAY_PENDING_CAPACITY_LEAST;
    track.limits.pending_capacity = held;
    track.commands = registry.open_track(TrackId::MAIN, &track.limits)?;
    let mut ui = interface();
    for _ in 0..=held {
        let _ = moved_at(&registry, &mut ui, DateTarget::Tick(TickIndex(10)));
    }
    track.step(&registry);
    let refused = drain(&registry);
    assert_eq!(refused[0].error_code(), Some(codes::TOO_MANY_PENDING));
    let full = refused[0].error_text().ok_or("a reason")?;
    assert!(!full.contains("pause"), "{full}");
    assert_eq!(track.commands.dated(), usize::try_from(held)?);
    // In a pause, no step opens and frees a place: the refusal says so.
    let _ = moved_at(&registry, &mut ui, DateTarget::Tick(TickIndex(10)));
    track.lot_without_step(&registry);
    let refused = drain(&registry);
    assert_eq!(refused[0].error_code(), Some(codes::TOO_MANY_PENDING));
    let paused = refused[0].error_text().ok_or("a reason")?;
    assert!(paused.contains("pause"), "{paused}");
    Ok(())
}

/// A track opened again for a world of more players knows each of them: the removed one past
/// the places of the table before is refused by the gate.
#[test]
fn a_track_opened_again_with_more_players_knows_them_all() -> Outcome {
    const PLAYERS: u32 = 2 * u64::BITS;
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.limits.max_players = 1;
    track.commands = registry.open_track(TrackId::MAIN, &track.limits)?;
    track.limits.max_players = PLAYERS;
    track.commands = registry.open_track(TrackId::MAIN, &track.limits)?;
    let mut table = PlayerTable::new(&track.limits)?;
    let mut last = None;
    while let Some(player) = table.add(true) {
        last = Some(player);
    }
    let last = last.ok_or("a player")?;
    assert!(table.remove(last));
    let published = &registry.track(TrackId::MAIN).ok_or("the track")?.players;
    published.publish(&table);
    assert_eq!(published.knows(last), crate::play::PlayerKnown::Removed);
    assert_eq!(
        published.knows(t3dd_base::PlayerId::FIRST_LOCAL),
        crate::play::PlayerKnown::Known
    );
    Ok(())
}

#[test]
fn next_dated_step_reads_the_earliest() -> Outcome {
    let registry = registry_with_bases()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    assert_eq!(track.commands.next_dated_step(), None, "no action waits");
    let mut ui = interface();
    for aimed in [9, 5] {
        let _ = moved_at(&registry, &mut ui, DateTarget::Tick(TickIndex(aimed)));
    }
    track.step(&registry);
    assert_eq!(track.commands.next_dated_step(), Some(TickIndex(5)));
    // Once the action of step 5 is played, the one of step 9 is the nearest.
    while track.tick <= 5 {
        track.step(&registry);
    }
    assert_eq!(track.commands.dated(), 1);
    assert_eq!(track.commands.next_dated_step(), Some(TickIndex(9)));
    // An action dated by an instant of a base: its step only its base says.
    let date = DateTarget::AudioSample {
        clock: base_name("mixer")?,
        at: RationalTime::new(1_000_000, AUDIO_RATE),
    };
    let _ = moved_at(&registry, &mut ui, date);
    track.step(&registry);
    assert_eq!(track.commands.dated(), 2);
    assert_eq!(
        track.commands.next_dated_step(),
        None,
        "one dated by an instant"
    );
    Ok(())
}

#[test]
fn play_unknown_player_refused() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    let _ = registry.call(
        &mut ui,
        CallRequest::json("play.player.remove", "{\"player\":0}"),
    );
    track.step(&registry);
    let removed = drain(&registry);
    assert_eq!(removed[0].status, Status::Done, "{:?}", removed[0]);
    moved(&registry, &mut ui, 1)?;
    track.step(&registry);
    assert_eq!(
        drain(&registry)[0].error_code(),
        Some(codes::UNKNOWN_PLAYER)
    );
    let said = called_at_once(&registry, &mut ui, "play.binding.get", "{}")?;
    assert!(said.to_json(&registry).contains("\"removed\":true"));
    Ok(())
}

#[test]
fn play_order_allocates_nothing() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    {
        let players = track.world.resource::<PlayerTable>().ok_or("players")?;
        while players.add(true).is_some() {}
    }
    let mut warm = interface();
    moved(&registry, &mut warm, 0)?;
    track.step(&registry);
    let _ = drain(&registry);
    let mut sources: Vec<CallSource> = (0..5)
        .map(|number| {
            CallSource::new(
                20 + number,
                CallOrigin::Link,
                Grants::NONE.grant_all(),
                (AuthorKind::Agent, number),
                false,
            )
        })
        .collect();
    let mut expected = Vec::new();
    for round in 0..track.limits.max_per_tick {
        for player in (0..64_u32).rev() {
            let source = &mut sources[usize::try_from(player % 5)?];
            source
                .bindings
                .set(TrackId::MAIN, PlayerId::from_raw(player));
            let dx = i32::try_from(player % 7)? - 3;
            moved(&registry, source, dx)?;
            expected.push((player, dx, round));
        }
    }
    track.world.moves.clear();
    let counted = allocations_of!(|| {
        track.step(&registry);
    });
    assert_eq!(counted, 0);
    let players: Vec<u32> = track
        .world
        .moves
        .iter()
        .map(|(player, _)| *player)
        .collect();
    let mut sorted = players.clone();
    sorted.sort_unstable();
    assert_eq!(players, sorted, "applied in the order of the players");
    assert_eq!(players.len(), expected.len());
    Ok(())
}

/// Fault posed: the numbers of a source sorted by value → the actions after its last number go
/// first in the step, the order the person played them in turned round.
#[test]
fn actions_past_the_last_number_apply_after_it() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.limits.max_per_tick = 8;
    let (mut ui, mut agent) = (interface(), linked_agent(8));
    ui.play_seq = u32::MAX - 1;
    // Another source, whose numbers do not start again, between them.
    for dx in 1..=4 {
        moved(&registry, &mut ui, dx)?;
        moved(&registry, &mut agent, dx * 10)?;
    }
    let counted = allocations_of!(|| {
        track.step(&registry);
    });
    assert_eq!(counted, 0);
    let played: Vec<i32> = track.world.moves.iter().map(|(_, dx)| *dx).collect();
    let of = |own: fn(&i32) -> bool| -> Vec<i32> { played.iter().copied().filter(own).collect() };
    assert_eq!(of(|dx| *dx < 10), [1, 2, 3, 4], "{played:?}");
    assert_eq!(of(|dx| *dx >= 10), [10, 20, 30, 40], "{played:?}");
    Ok(())
}

/// Fault posed: the actions past the places of a step left in the order of their table, not of
/// their play → one plays a step after the later ones of its source.
#[test]
fn a_step_short_of_places_leaves_the_last_actions_to_the_next() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // One player: a step has the places of its quota alone.
    track.limits.max_players = 1;
    track.commands = registry.open_track(TrackId::MAIN, &track.limits)?;
    let places = i32::try_from(track.limits.max_per_tick)?;
    assert_eq!(track.commands.actions_of_a_step(), usize::try_from(places)?);
    let (mut ui, mut agent) = (interface(), linked_agent(8));
    // The numbers of the first source start again at 0 among the actions of the step.
    ui.play_seq = u32::MAX - 1;
    moved(&registry, &mut ui, 1)?;
    moved(&registry, &mut agent, -1)?;
    for dx in 2..2 * places {
        moved(&registry, &mut ui, dx)?;
    }
    let counted = allocations_of!(|| {
        for _ in 0..2 {
            track.step(&registry);
        }
    });
    assert_eq!(counted, 0);
    assert_eq!(track.commands.dated(), 0, "two steps play them all");
    let played: Vec<i32> = track.world.moves.iter().map(|(_, dx)| *dx).collect();
    let of_ui: Vec<i32> = played.iter().copied().filter(|dx| *dx > 0).collect();
    assert_eq!(of_ui, (1..2 * places).collect::<Vec<_>>(), "{played:?}");
    Ok(())
}

#[test]
fn undeclared_time_base_refused() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    let date = DateTarget::AudioSample {
        clock: base_name("mixer")?,
        at: RationalTime::new(10, AUDIO_RATE),
    };
    assert_eq!(
        dated_refusal(&registry, &mut ui, date)?,
        Some(codes::NO_TIME_BASE)
    );
    Ok(())
}

/// A move of 1, dated by `date`.
fn move_dated(date: DateTarget) -> CallRequest<'static> {
    CallRequest::json("demo.move", "{\"dx\":1}").at(date)
}

/// Calls a move of 1 from `source`, dated by `date`.
fn moved_at(registry: &Registry, source: &mut CallSource, date: DateTarget) -> CallTicket {
    registry.call(source, move_dated(date))
}

/// Calls a move of 1 from `source`, dated by `date`, refused at once: the code of its error.
fn dated_refusal(
    registry: &Registry,
    source: &mut CallSource,
    date: DateTarget,
) -> Outcome<Option<t3dd_base::ErrorCode>> {
    let refused = request_at_once(registry, source, move_dated(date))?;
    Ok(refused.error_code())
}

/// A move of 1 that carries the stamp a script recorded.
fn move_stamped(stamp: RecordedStamp) -> CallRequest<'static> {
    let mut request = CallRequest::json("demo.move", "{\"dx\":1}");
    request.recorded = Some(stamp);
    request
}

fn registry_with_bases() -> Outcome<Registry> {
    let mixer = base_name("mixer")?;
    let desk = base_name("desk")?;
    Ok(registry_with(&settings(), host(true), |builder| {
        builder.add_time_base(Box::new(TestAudioClock(mixer)))?;
        builder.add_time_base(Box::new(TestTimecodes(desk)))
    })?)
}

#[test]
fn sample_rate_mismatch_refused() -> Outcome {
    let registry = registry_with_bases()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    let date = DateTarget::AudioSample {
        clock: base_name("mixer")?,
        at: RationalTime::new(10, Rate::whole(44_100)),
    };
    assert_eq!(
        dated_refusal(&registry, &mut ui, date)?,
        Some(codes::SAMPLE_RATE_MISMATCH)
    );
    Ok(())
}

#[test]
fn timecode_format_mismatch_refused() -> Outcome {
    let registry = registry_with_bases()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    let at = Timecode {
        hours: 0,
        minutes: 0,
        seconds: 1,
        frames: 0,
    };
    let wrong = TimecodeFormat {
        rate: Rate::whole(30),
        drop_frame: false,
    };
    let date = DateTarget::Timecode {
        source: base_name("desk")?,
        at,
        format: Some(wrong),
    };
    assert_eq!(
        dated_refusal(&registry, &mut ui, date)?,
        Some(codes::TIMECODE_FORMAT_MISMATCH)
    );
    let date = DateTarget::Timecode {
        source: base_name("desk")?,
        at,
        format: None,
    };
    assert!(matches!(
        moved_at(&registry, &mut ui, date),
        CallTicket::Queued(_)
    ));
    Ok(())
}

#[test]
fn sample_dated_command_applied_at_its_step() -> Outcome {
    let registry = registry_with_bases()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    // Step 2 covers the samples [3203, 4805) at 30000/1001 steps per second.
    let date = DateTarget::AudioSample {
        clock: base_name("mixer")?,
        at: RationalTime::new(3300, AUDIO_RATE),
    };
    let _ = moved_at(&registry, &mut ui, date);
    for _ in 0..4 {
        track.step(&registry);
    }
    let delivered = drain(&registry);
    assert_eq!(
        delivered[0].applied_at_tick,
        Some(TickIndex(2)),
        "{:?}",
        delivered[0]
    );
    // A time code of the desk: 00:00:01:00 at 25 images is the image 25, applied at the
    // first step whose interval holds it.
    let at = Timecode {
        hours: 0,
        minutes: 0,
        seconds: 1,
        frames: 0,
    };
    let date = DateTarget::Timecode {
        source: base_name("desk")?,
        at,
        format: None,
    };
    let _ = moved_at(&registry, &mut ui, date);
    let desk = TestTimecodes(base_name("desk")?);
    let image = RationalTime::new(25, Rate::whole(25));
    let expected = (0..1000)
        .find(|step| {
            desk.span_of_step(TickIndex(*step))
                .is_some_and(|(start, end)| start <= image && image < end)
        })
        .ok_or("a step holds the image")?;
    while track.tick <= expected + 1 {
        track.step(&registry);
    }
    let delivered = drain(&registry);
    assert_eq!(
        delivered[0].applied_at_tick,
        Some(TickIndex(expected)),
        "{:?}",
        delivered[0]
    );
    Ok(())
}

#[test]
fn audio_span_sequence_at_30000_1001() -> Outcome {
    let clock = TestAudioClock(base_name("mixer")?);
    let lengths: Vec<i64> = (0..5)
        .filter_map(|step| clock.span_of_step(TickIndex(step)))
        .map(|(start, end)| end.value - start.value)
        .collect();
    assert_eq!(lengths, [1602, 1601, 1602, 1601, 1602]);
    let mut total = 0;
    for step in 0..100_000 {
        if let Some((start, end)) = clock.span_of_step(TickIndex(step)) {
            total += end.value - start.value;
        }
    }
    assert_eq!(total, 160_160_000);
    // The duration of a block of 128 samples at the rate of the device, rational.
    assert_eq!(
        RationalTime::new(128, AUDIO_RATE),
        RationalTime::new(8, Rate::whole(3000))
    );
    Ok(())
}

#[test]
fn sequence_dated_command_needs_its_base() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    let date = DateTarget::SequenceTime {
        sequence: t3dd_base::StableId::from_parts(1, 2),
        at: RationalTime::new(3, Rate::whole(24)),
    };
    assert_eq!(
        dated_refusal(&registry, &mut ui, date)?,
        Some(codes::NO_TIME_BASE)
    );
    Ok(())
}

/// The time of a sequence of test, which starts with the track: each step covers its own
/// span of the sequence, counted at the rate of the steps.
struct TestSequence(TimeBaseName, t3dd_base::StableId);

impl TimeBase for TestSequence {
    fn name(&self) -> TimeBaseName {
        self.0
    }
    fn timecode_format(&self) -> Option<t3dd_base::TimecodeFormat> {
        None
    }
    fn rate(&self) -> Rate {
        Rate::whole(STEPS_PER_SECOND)
    }
    fn span_of_step(&self, step: TickIndex) -> Option<(RationalTime, RationalTime)> {
        let steps = Rate::whole(STEPS_PER_SECOND);
        Some(super::step_span(step, steps, steps))
    }
    fn sequence(&self) -> Option<t3dd_base::StableId> {
        Some(self.1)
    }
}

#[test]
fn sequence_dated_command_applied_at_its_step() -> Outcome {
    let sequence = t3dd_base::StableId::from_parts(1, 2);
    let name = base_name("cutscene")?;
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_time_base(Box::new(TestSequence(name, sequence)))
    })?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    // Three images at 24 per second, 0.125 s into the sequence: the step that begins then,
    // at the rate of the track, holds it.
    let at = RationalTime::new(3, Rate::whole(24));
    let date = DateTarget::SequenceTime { sequence, at };
    let ticket = moved_at(&registry, &mut ui, date);
    assert!(
        matches!(ticket, CallTicket::Queued(_)),
        "queued for its step"
    );
    let base = TestSequence(name, sequence);
    let expected = (0..1000)
        .find(|step| {
            base.span_of_step(TickIndex(*step))
                .is_some_and(|(start, end)| start <= at && at < end)
        })
        .ok_or("a step holds the instant")?;
    assert!(expected > 1, "a step after the next one");
    let mut applied = Vec::new();
    while track.tick <= expected + 1 {
        track.step(&registry);
        applied.extend(drain(&registry));
    }
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].status, Status::Done, "{:?}", applied[0]);
    assert_eq!(
        applied[0].applied_at_tick,
        Some(TickIndex(expected)),
        "{:?}",
        applied[0]
    );
    Ok(())
}

#[test]
fn recorded_stamp_only_from_a_replay_and_never_the_world() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let stamp = |player| RecordedStamp {
        player,
        source: SourceId::live(3),
        seq: 1,
        sampled: false,
        late: 0,
    };
    // A live source never names the author of another.
    let mut ui = interface();
    let refused = request_at_once(&registry, &mut ui, move_stamped(stamp(PLAYER_0)))?;
    assert_eq!(refused.error_code(), Some(codes::PERMISSION_DENIED));
    // A replay never plays as the world.
    let mut replay = CallSource::replay(1, Grants::interface());
    let refused = request_at_once(&registry, &mut replay, move_stamped(stamp(PlayerId::WORLD)))?;
    assert_eq!(refused.error_code(), Some(codes::UNKNOWN_PLAYER));
    // A script that carries the world's number is refused at its reading.
    let script = script_text(&[
        r#"{"call":"demo.move","args":{"dx":1},"player":4294967295,"source":"3","seq":1}"#,
    ]);
    let error = crate::record::Script::parse(&script)
        .err()
        .ok_or("refused")?;
    assert_eq!(error.code(), codes::SCRIPT_LINE_INVALID);
    // Nor a number past its range, nor a source it cannot read, nor half a stamp.
    for line in [
        "\"player\":4294967296,\"source\":\"3\",\"seq\":1",
        "\"player\":0,\"source\":\"x\",\"seq\":1",
        "\"player\":0,\"source\":\"3\",\"seq\":4294967296",
        "\"player\":0,\"seq\":1",
    ] {
        let line = format!(r#"{{"call":"demo.move","args":{{}},{line}}}"#);
        let script = script_text(&[&line]);
        assert!(crate::record::Script::parse(&script).is_err(), "{line}");
    }
    Ok(())
}

#[test]
fn refused_by_quota_may_be_sent_again() -> Outcome {
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    let mut table = PlayerTable::new(&limits)?;
    let player = table.add(true).unwrap_or(PlayerId::WORLD);
    let stamp = |seq| crate::play::PlayStamp {
        player,
        source: SourceId::replay(1, SourceId::live(3)),
        seq,
        target: crate::play::StampTarget::tick(TickIndex(0)),
        origin: CallOrigin::Script,
        sub_step: 0,
        sampled: false,
        source_left: false,
    };
    assert_eq!(
        table.admit(&stamp(0), None, TickIndex(0), 1, None),
        Admission::Apply
    );
    assert_eq!(
        table.admit(&stamp(1), None, TickIndex(0), 1, None),
        Admission::RateLimited
    );
    // Refused by the quota, its number was not taken: sent again, it applies once.
    assert_eq!(
        table.admit(&stamp(1), None, TickIndex(1), 1, None),
        Admission::Apply
    );
    assert_eq!(
        table.admit(&stamp(1), None, TickIndex(2), 1, None),
        Admission::Duplicate
    );
    Ok(())
}

#[test]
fn player_table_out_of_its_range_refused() {
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    // Under or past its range, refused with it, never brought back into it.
    for (limits, said) in [
        (
            PlayLimits {
                seq_sources_per_player: 0,
                ..limits
            },
            format!(
                "`command.play.seq_sources_per_player` is 0, out of its range: {} to {}",
                crate::play::PLAY_SEQ_SOURCES_PER_PLAYER_LEAST,
                crate::play::PLAY_SEQ_SOURCES_PER_PLAYER_MOST
            ),
        ),
        (
            PlayLimits {
                seq_sources_per_player: crate::play::PLAY_SEQ_SOURCES_PER_PLAYER_MOST + 1,
                ..limits
            },
            format!(
                "`command.play.seq_sources_per_player` is {}, out of its range: {} to {}",
                crate::play::PLAY_SEQ_SOURCES_PER_PLAYER_MOST + 1,
                crate::play::PLAY_SEQ_SOURCES_PER_PLAYER_LEAST,
                crate::play::PLAY_SEQ_SOURCES_PER_PLAYER_MOST
            ),
        ),
        (
            PlayLimits {
                max_players: 0,
                ..limits
            },
            format!(
                "`command.play.max_players` is 0, out of its range: {} to {}",
                crate::play::PLAY_MAX_PLAYERS_LEAST,
                crate::play::PLAY_MAX_PLAYERS_MOST
            ),
        ),
        (
            PlayLimits {
                max_players: crate::play::PLAY_MAX_PLAYERS_MOST + 1,
                ..limits
            },
            format!(
                "`command.play.max_players` is {}, out of its range: {} to {}",
                crate::play::PLAY_MAX_PLAYERS_MOST + 1,
                crate::play::PLAY_MAX_PLAYERS_LEAST,
                crate::play::PLAY_MAX_PLAYERS_MOST
            ),
        ),
    ] {
        let refused = PlayerTable::new(&limits).err();
        assert_eq!(
            refused.as_ref().map(|error| error.code()),
            Some(codes::INVALID_ARGUMENTS)
        );
        assert!(
            refused.is_some_and(|error| error.to_string().contains(&said)),
            "{said}"
        );
    }
    assert!(PlayerTable::new(&limits).is_ok());
}

#[test]
fn track_with_limits_out_of_range_never_opens() -> Outcome {
    let registry = registry()?;
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    // At zero, its actions due would wait for ever: refused when the track opens, with the
    // setting and its range, by the check of the table of players.
    for (limits, said) in [
        (
            PlayLimits {
                max_per_tick: 0,
                ..limits
            },
            format!(
                "`command.play.max_per_tick` is 0, out of its range: {} to {}",
                crate::play::PLAY_MAX_PER_TICK_LEAST,
                crate::play::PLAY_MAX_PER_TICK_MOST
            ),
        ),
        (
            PlayLimits {
                pending_capacity: 0,
                ..limits
            },
            format!(
                "`command.play.pending_capacity` is 0, out of its range: {} to {}",
                crate::play::PLAY_PENDING_CAPACITY_LEAST,
                crate::play::PLAY_PENDING_CAPACITY_MOST
            ),
        ),
    ] {
        let refused = registry.open_track(TrackId::MAIN, &limits).err();
        assert_eq!(
            refused.as_ref().map(|error| error.code()),
            Some(codes::INVALID_ARGUMENTS)
        );
        assert!(
            refused.is_some_and(|error| error.to_string().contains(&said)),
            "{said}"
        );
        assert!(
            PlayerTable::new(&limits)
                .err()
                .is_some_and(|error| error.to_string().contains(&said))
        );
    }
    assert!(registry.open_track(TrackId::MAIN, &limits).is_ok());
    Ok(())
}

#[test]
fn players_published_only_when_they_change() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    moved(&registry, &mut ui, 1)?;
    track.step(&registry);
    let revision = track
        .world
        .resource::<PlayerTable>()
        .map(|table| table.revision())
        .ok_or("players")?;
    // Steps without a change of player leave the revision: nothing is written again.
    for _ in 0..3 {
        moved(&registry, &mut ui, 1)?;
        track.step(&registry);
    }
    assert_eq!(
        track
            .world
            .resource::<PlayerTable>()
            .map(|table| table.revision()),
        Some(revision)
    );
    let _ = registry.call(
        &mut ui,
        CallRequest::json("play.player.add", "{\"player\":0}"),
    );
    track.step(&registry);
    // The new player is known to the bindings at once.
    let bound = called_at_once(&registry, &mut ui, "play.binding.set", "{\"player\":1}")?;
    assert_eq!(bound.status, Status::Done, "{bound:?}");
    Ok(())
}
