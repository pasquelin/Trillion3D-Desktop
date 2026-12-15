//! The turns of the rest of the loop (`docs/design/core.md` amendment 28 point 5; `frame.md`
//! §3.10): `t3dd_frame::idle::rest_turns()` is even while a track of the loop plays, odd once
//! the loop rests, and even again as soon as a track is awake again. One program of its own,
//! with one test: the count is the process's, and other conductors would turn it.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor and test tracks"
)]
mod l2_common;

#[path = "l2_common/asleep.rs"]
mod asleep;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use t3dd_base::test_support::TEST_WAIT_LIMIT;

use t3dd_base::{Rate, TickIndex};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::idle::{at_rest, rest_turns};

use asleep::put_to_sleep;
use l2_common::{Probe, Rig, idle_service, within};

/// The lots the track plays before it is put to sleep.
const PLAYED_LOTS: usize = 8;

/// Fixed (test): how long the track sleeps, from now: long enough for the rest to be read
/// while the loop runs, on a loaded machine too.
const SLEPT_NS: u64 = 1_000_000_000;

/// Fixed (test): no count read yet.
const UNREAD: u64 = u64::MAX;

#[test]
fn rest_turns_are_odd_at_rest_and_even_in_play() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.turns", Rate::whole(120), false, &probe, service);
        // In play: the count even while the track plays its lots.
        let in_play = Arc::new(AtomicU64::new(UNREAD));
        let (kept, played) = (Arc::clone(&in_play), Arc::clone(&probe));
        rig.run_until(TEST_WAIT_LIMIT, move || {
            let turns = rest_turns();
            let held = !at_rest(turns) && played.count_of(track) >= PLAYED_LOTS;
            if held {
                kept.store(turns, Ordering::Release);
            }
            held
        });
        let in_play = in_play.load(Ordering::Acquire);
        assert_ne!(
            in_play, UNREAD,
            "the track did not play with the count even"
        );
        // Asleep for `SLEPT_NS`, then awake again, in one run of the loop: the count
        // read odd while the track sleeps, then even and past it once the track plays again,
        // both read while the loop runs, never at its stop.
        // The first step whose instant is `SLEPT_NS` past now, on the clock of the track.
        let wake_at = rig.conductor.time().0.saturating_add(SLEPT_NS);
        let until = rig.conductor.tracks().get(track).map_or_else(
            || panic!("no track {track}"),
            |sim| {
                let mut until = sim.clock.next_tick();
                while sim.clock.due_at(until).0 < wake_at {
                    until = TickIndex(until.0 + 1);
                }
                until
            },
        );
        let _ = put_to_sleep(&mut rig, track, Some(until));
        let lots_asleep = probe.count_of(track);
        let at_rest_seen = Arc::new(AtomicU64::new(UNREAD));
        let again = Arc::new(AtomicU64::new(UNREAD));
        let (rested, woke, played) = (
            Arc::clone(&at_rest_seen),
            Arc::clone(&again),
            Arc::clone(&probe),
        );
        rig.run_until(TEST_WAIT_LIMIT, move || {
            let turns = rest_turns();
            let rest = rested.load(Ordering::Acquire);
            if rest == UNREAD {
                if at_rest(turns) {
                    rested.store(turns, Ordering::Release);
                }
                return false;
            }
            let held = !at_rest(turns) && turns > rest && played.count_of(track) > lots_asleep;
            if held {
                woke.store(turns, Ordering::Release);
            }
            held
        });
        let at_rest_seen = at_rest_seen.load(Ordering::Acquire);
        assert_ne!(
            at_rest_seen, UNREAD,
            "the count stayed even while the track slept"
        );
        assert!(at_rest_seen > in_play, "the count did not move at rest");
        assert_ne!(
            again.load(Ordering::Acquire),
            UNREAD,
            "the track woke and played, and the count stayed odd: the wake did not leave the rest"
        );
        // Stopped, the loop leaves no rest behind.
        assert!(
            !at_rest(rest_turns()),
            "the count stayed odd after the loop"
        );
    });
}
