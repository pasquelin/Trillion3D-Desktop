//! The rest of the loop, end to end (`docs/design/frame.md` §3.10, amendment 13 point 92 (h),
//! (i)): while a track plays, the loop never rests, and a record written into an empty ring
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
mod l5_common;

use std::sync::Arc;
use std::time::Instant;

use t3dd_base::Rate;
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::track::TrackState;
use t3dd_journal::{any_ring_pending, journal};

use l2_common::{INNER_LIMIT, Probe, Rig, idle_service, within};
use l5_common::{CountedWakes, drain_everything, give_waker};

/// The lots the track plays while records are written into empty rings.
const PLAYED_LOTS: usize = 24;

#[test]
fn a_record_wakes_the_loop_at_rest() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let wakes = CountedWakes::new(Some(rig.conductor.wake_handle().to_waker()));
        give_waker(&wakes);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.rest", Rate::whole(120), false, &probe, service);
        // The track plays: at each look, a record into an empty ring, which wakes nothing.
        let played = Arc::clone(&probe);
        rig.run_until(INNER_LIMIT, move || {
            drain_everything(Instant::now(), INNER_LIMIT);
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
        if let Some(sim) = rig.conductor.tracks_mut().get_mut(track) {
            sim.state = TrackState::Asleep {
                since: sim.clock.next_tick(),
                until: None,
            };
        }
        let seen = Arc::clone(&wakes);
        rig.run_until(INNER_LIMIT, move || {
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
