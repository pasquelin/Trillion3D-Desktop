//! The table of tracks grows while tracks run, an allocation off the steady state at each
//! doubling only; identifiers, limit and groups (`docs/design/frame.md` §3.4, §3.15, §12).

use t3dd_base::{Nanos, Rate, TrackId};
use t3dd_collections::{InlineVec, intern};
use t3dd_ecs::World;
use t3dd_frame::clock::{
    CatchupLimits, ClockMode, ClockSettings, SimSpeed, StepMode, VariableBounds,
    ticks_per_job_for_span,
};
use t3dd_frame::settings::FrameSimSettings;
use t3dd_frame::track::{
    FrameError, GroupCheck, SimTrack, TrackGroup, TrackRole, TrackSpec, TrackTable, codes,
};

/// The lots of lag a track tolerates: the declared default of `frame.sim.backlog_lots`.
const BACKLOG_LOTS: u32 = FrameSimSettings::BACKLOG_LOTS_DEFAULT;

/// The divisor of a variable step the tests take.
const MIN_STEP_FRACTION: core::num::NonZeroU32 = core::num::NonZeroU32::new(64).unwrap();

/// `frame.tracks.initial` and `frame.tracks.limit` at their defaults (§9).
const TRACKS_INITIAL: usize = 4;
const TRACKS_LIMIT: usize = 256;

/// Nanoseconds in a millisecond.
const NS_PER_MS: u64 = 1_000_000;

/// A track named `name`, awake, at 120 per second, born at `now`.
fn track(name: &str, now: Nanos) -> SimTrack {
    let rate = Rate::whole(120);
    let spec = TrackSpec {
        name: intern(name).unwrap_or_else(|error| panic!("{error}")),
        rate,
        step_mode: StepMode::Fixed,
        paused: false,
        role: TrackRole::Authority,
    };
    let settings = ClockSettings {
        mode: ClockMode::Realtime,
        speed: SimSpeed::NORMAL,
        limits: CatchupLimits::derived(ticks_per_job_for_span(rate, 67), BACKLOG_LOTS),
        variable: VariableBounds {
            min_step_fraction: MIN_STEP_FRACTION,
            max_step_ticks: 8,
        },
        lockstep_substeps: 1,
    };
    SimTrack::new(spec, settings, now)
}

/// The world of a track, kept beside the table as the conductor keeps the real ones: a
/// count of the steps it played.
#[derive(Default)]
struct FakeWorld {
    steps: u64,
}

/// One cycle of the conductor at `now`: a lot for each track, ending at once.
fn cycle(table: &mut TrackTable, worlds: &mut [FakeWorld], now: Nanos) {
    for (id, track) in table.iter_mut() {
        let plan = track.plan_lot(now, 0);
        if let Some(world) = worlds.get_mut(usize::from(id.to_raw())) {
            world.steps += u64::from(plan.ticks);
        }
        track.clock.complete_lot(&plan, plan.ticks);
    }
}

#[test]
fn tracks_grow_without_restart() {
    let mut table = TrackTable::new(TRACKS_INITIAL, TRACKS_LIMIT);
    let mut worlds: Vec<FakeWorld> = (0..32).map(|_| FakeWorld::default()).collect();
    let main = table.add(track("l1.main", Nanos(0)));
    assert_eq!(main.map(TrackId::to_raw), Ok(0));
    let mut now = 0;
    // Twenty tracks created while the others run, one every 10 ms.
    for created in 1..=20_u16 {
        now += 10 * NS_PER_MS;
        let alloc = allocation_counter::measure(|| cycle(&mut table, &mut worlds, Nanos(now)));
        assert_eq!(alloc.count_total, 0, "a cycle allocates nothing");
        let new = track(&format!("l1.track_{created}"), Nanos(now));
        let growths = table.growths();
        let mut added = None;
        let alloc = allocation_counter::measure(|| added = Some(table.add(new)));
        let Some(Ok(id)) = added else {
            panic!("track {created} is added: {added:?}");
        };
        assert_eq!(id.to_raw(), created);
        // An allocation off the steady state when the table doubles, none otherwise.
        let grew = table.growths() - growths;
        assert_eq!(alloc.count_total, u64::from(grew), "track {created}");
    }
    assert_eq!(table.len(), 21);
    assert_eq!(table.growths(), 3, "4, 8, 16, then 32 places");
    assert_eq!(table.capacity(), 32);
    // The tracks run on: the first one played every step due.
    now += 10 * NS_PER_MS;
    cycle(&mut table, &mut worlds, Nanos(now));
    assert_eq!(
        worlds.first().map(|world| world.steps),
        Some(now * 120 / 1_000_000_000 + 1)
    );
    assert!(worlds.iter().take(21).all(|world| world.steps > 0));
}

#[test]
fn table_refuses_past_its_limit_and_reuses_places() {
    let mut table = TrackTable::new(1, 2);
    let first = table.add(track("l1.limit_a", Nanos(0)));
    let second = table.add(track("l1.limit_b", Nanos(0)));
    assert!(first.is_ok() && second.is_ok());
    let refused = table.add(track("l1.limit_c", Nanos(0)));
    assert_eq!(refused.map_err(|error| error.code), Err(codes::TRACK_LIMIT));
    // The limit changes while the table runs, never past the identifiers of a track.
    table.set_limit(usize::MAX);
    assert_eq!(table.limit(), usize::from(u16::MAX));
    assert_eq!(
        TrackTable::new(1, usize::MAX).limit(),
        usize::from(u16::MAX)
    );
    table.set_limit(3);
    let third = table.add(track("l1.limit_c", Nanos(0)));
    assert_eq!(third.map(TrackId::to_raw), Ok(2));
    // A removed track's place is given to the next one.
    assert!(table.remove(TrackId::from_raw(1)).is_some());
    assert_eq!(
        table
            .find(TrackId::from_raw(1))
            .map(|track| track.name)
            .map_err(|error| error.code),
        Err(codes::UNKNOWN_TRACK)
    );
    let again = table.add(track("l1.limit_d", Nanos(0)));
    assert_eq!(again.map(TrackId::to_raw), Ok(1));
}

/// A check that lets a group resume when it has as many worlds as it expects.
struct CountWorlds(usize);

impl GroupCheck for CountWorlds {
    fn may_resume(&self, worlds: &[&World]) -> Result<(), FrameError> {
        if worlds.len() == self.0 {
            Ok(())
        } else {
            Err(t3dd_base::EngineError::new(
                codes::GROUP_INVALID,
                t3dd_base::message!("not the worlds of the group"),
            ))
        }
    }
}

#[test]
fn groups_hold_their_tracks() {
    let mut table = TrackTable::new(TRACKS_INITIAL, TRACKS_LIMIT);
    let ids: Vec<TrackId> = ["l1.group_a", "l1.group_b", "l1.group_c"]
        .iter()
        .filter_map(|name| table.add(track(name, Nanos(0))).ok())
        .collect();
    let [a, b, c] = ids.as_slice() else {
        panic!("three tracks: {ids:?}");
    };
    // Alone by default: one empty field.
    assert!(table.iter().all(|(_, track)| track.group().is_none()));

    let pair = |first: TrackId, second: TrackId| {
        let mut tracks = InlineVec::new();
        assert!(tracks.push(first).is_ok() && tracks.push(second).is_ok());
        TrackGroup {
            tracks,
            check: Some(Box::new(CountWorlds(2))),
        }
    };
    let group = table.form_group(pair(*a, *b));
    let Ok(group) = group else {
        panic!("the group is formed: {group:?}");
    };
    let Some((held, members)) = table.group_of(*b) else {
        panic!("b is in the group");
    };
    assert_eq!(held, group);
    assert_eq!(members.tracks.as_slice(), [*a, *b]);
    assert_eq!(
        members
            .check
            .as_ref()
            .map(|check| check.may_resume(&[]).is_ok()),
        Some(false)
    );

    // A track in a group, named twice, or unknown: refused, and nothing changes.
    let grouped = table
        .form_group(pair(*b, *c))
        .map_err(|error| error.to_string());
    let twice = table
        .form_group(pair(*c, *c))
        .map_err(|error| error.to_string());
    let (Err(grouped), Err(twice)) = (grouped, twice) else {
        panic!("both refused");
    };
    // One code, a message for each cause.
    assert!(grouped.starts_with("frame.group_invalid: ") && grouped.contains("already in a group"));
    assert!(twice.starts_with("frame.group_invalid: ") && twice.contains("named twice"));
    let unknown = TrackId::from_raw(9);
    let refused = table
        .form_group(pair(*c, unknown))
        .map_err(|error| error.code);
    assert_eq!(refused, Err(codes::UNKNOWN_TRACK));
    assert!(table.get(*c).is_some_and(|track| track.group().is_none()));

    // Removing a member dissolves its group: the other one is alone again.
    assert!(
        table
            .remove(*a)
            .is_some_and(|track| track.group().is_none())
    );
    assert!(table.group(group).is_none());
    assert!(table.get(*b).is_some_and(|track| track.group().is_none()));
    assert!(table.group_of(*b).is_none());

    // A group dissolved leaves its tracks alone.
    let d = table.add(track("l1.group_d", Nanos(0)));
    let Ok(d) = d else {
        panic!("d is added: {d:?}");
    };
    let group = table.form_group(pair(*c, d));
    let Ok(group) = group else {
        panic!("the group is formed: {group:?}");
    };
    assert!(table.dissolve_group(group).is_some());
    assert!(table.iter().all(|(_, track)| track.group().is_none()));
}
