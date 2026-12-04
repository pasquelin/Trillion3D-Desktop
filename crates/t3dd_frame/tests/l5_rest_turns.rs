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

use t3dd_base::Rate;
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::idle::rest_turns;

use asleep::put_to_sleep;
use l2_common::{INNER_LIMIT, Probe, Rig, idle_service, within};

/// The lots the track plays before it is put to sleep.
const PLAYED_LOTS: usize = 8;

/// Whether the count says the loop rests.
fn odd(turns: u64) -> bool {
    turns % 2 == 1
}

/// Runs the loop until `done` holds of the count, and gives the count it held of, read while
/// the loop runs: the loop leaves the rest as it stops. Fails, saying `what`, when it never
/// held.
fn run_until_turns(rig: &mut Rig, what: &str, done: impl Fn(u64) -> bool + Send + 'static) -> u64 {
    let seen = Arc::new(AtomicU64::new(u64::MAX));
    let kept = Arc::clone(&seen);
    rig.run_until(INNER_LIMIT, move || {
        let turns = rest_turns();
        let held = done(turns);
        if held {
            kept.store(turns, Ordering::Release);
        }
        held
    });
    match seen.load(Ordering::Acquire) {
        u64::MAX => panic!("{what}"),
        turns => turns,
    }
}

#[test]
fn rest_turns_are_odd_at_rest_and_even_in_play() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.turns", Rate::whole(120), false, &probe, service);
        let played = Arc::clone(&probe);
        let in_play = run_until_turns(
            &mut rig,
            "the track did not play with the count even",
            move |turns| !odd(turns) && played.count_of(track) >= PLAYED_LOTS,
        );
        // The track asleep: the loop goes to rest, the count raised once, odd.
        let _ = put_to_sleep(&mut rig, track, None);
        let at_rest = run_until_turns(&mut rig, "the count stayed even at rest", odd);
        assert!(at_rest > in_play, "the count did not move at rest");
        // A track added is awake: the rest ends, the count raised again, even while it plays.
        let woken = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let second = rig.add_track("l5.turns.again", Rate::whole(120), false, &woken, service);
        let seen = Arc::clone(&woken);
        let again = run_until_turns(
            &mut rig,
            "the second track did not play with the count even",
            move |turns| !odd(turns) && seen.count_of(second) >= 1,
        );
        assert!(again > at_rest, "the count did not move out of the rest");
        // Stopped, the loop leaves no rest behind.
        assert!(!odd(rest_turns()), "the count stayed odd after the loop");
    });
}
