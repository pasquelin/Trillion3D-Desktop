//! The rest of the loop, end to end (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10): while
//! a track plays, the loop never rests, and a record written into an empty ring
//! wakes nothing; once its track sleeps, the loop rests: it arms the wake of the log before it
//! sleeps, the rings that held records are drained by the drain it posts, which arms the wake
//! again at its end, and a record written into an empty ring then wakes the loop. The wakes
//! counted are those of the log alone, the waker it is given. One program of its own: that
//! waker is the process's.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor and one test track"
)]
mod l2_common;

#[path = "l2_common/asleep.rs"]
mod asleep;
mod l5_common;

use std::sync::Arc;
use std::time::Instant;
use t3dd_base::test_support::TEST_WAIT_LIMIT;

use t3dd_base::Rate;
use t3dd_frame::conductor::FrameSettings;
use t3dd_journal::{any_ring_pending, journal};

use asleep::put_to_sleep;
use l2_common::{Probe, Rig, idle_service, within};
use l5_common::{CountedWakes, drain_everything, give_waker};

/// The lots the track plays while records are written into empty rings.
const PLAYED_LOTS: usize = 24;

#[test]
fn a_record_wakes_the_loop_at_rest() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let wakes = CountedWakes::new(Some(rig.conductor.wake_handle().to_waker()));
        let _waker = give_waker(&wakes);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.rest", Rate::whole(120), false, &probe, service);
        // The track plays: at each look, a record into an empty ring, which wakes nothing.
        let played = Arc::clone(&probe);
        rig.run_until(TEST_WAIT_LIMIT, move || {
            drain_everything(Instant::now(), TEST_WAIT_LIMIT);
            journal!(info, "test.rest", "while the track plays");
            played.count_of(track) >= PLAYED_LOTS
        });
        assert!(
            probe.count_of(track) >= PLAYED_LOTS,
            "the track did not play"
        );
        assert_eq!(
            wakes.count(),
            0,
            "a record woke the loop while its track played"
        );
        // The track asleep, the loop rests: a record into an empty ring, written again until
        // one lands while the wake is armed — a drain at work may take one first —, wakes it.
        let _ = put_to_sleep(&mut rig, track, None);
        let seen = Arc::clone(&wakes);
        rig.run_until(TEST_WAIT_LIMIT, move || {
            if seen.count() > 0 {
                return true;
            }
            if !any_ring_pending() {
                journal!(info, "test.rest", "into an empty ring, at rest");
            }
            false
        });
        assert!(
            wakes.count() > 0,
            "a record written at rest did not wake the loop"
        );
    });
}
