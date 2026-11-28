//! The rest of the loop, end to end (`docs/design/frame.md` §3.10, amendment 13 point 92 (h),
//! (i)): a conductor with no lot in flight and no track awake arms the wake of the log before
//! it sleeps; rings that held records are drained by the drain it posts, which arms the wake
//! again at its end; a record written then wakes the loop, which drains it. One program of its
//! own: the waker of the log is the process's.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler and the conductor alone"
)]
mod l2_common;

use core::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use t3dd_frame::conductor::FrameSettings;
use t3dd_journal::{any_ring_pending, journal, set_idle_waker};

use l2_common::{INNER_LIMIT, Rig, within};

/// The watcher wrote its first record, and waits for the rings to be drained.
const FIRST_WRITTEN: u8 = 1;
/// The rings were drained at rest; the watcher wrote into its empty ring.
const SECOND_WRITTEN: u8 = 2;
/// That record was drained too: the loop woke for it.
const SECOND_DRAINED: u8 = 3;

#[test]
fn a_record_wakes_the_loop_at_rest() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        assert!(set_idle_waker(rig.conductor.wake_handle().to_waker()).is_ok());
        // A record before the loop runs: the first arming finds its ring pending.
        journal!(info, "test.rest", "before the rest");
        let phase = Arc::new(AtomicU8::new(0));
        let seen = Arc::clone(&phase);
        rig.run_until(INNER_LIMIT, move || match seen.load(Ordering::Acquire) {
            0 => {
                // The ring of the watcher, made now, holds a record too.
                journal!(info, "test.rest", "the ring of the watcher");
                seen.store(FIRST_WRITTEN, Ordering::Release);
                false
            }
            FIRST_WRITTEN => {
                // Drained by the rest alone: the drain posted, which armed the wake again.
                if !any_ring_pending() {
                    journal!(info, "test.rest", "into an empty ring, at rest");
                    seen.store(SECOND_WRITTEN, Ordering::Release);
                }
                false
            }
            _ => {
                let drained = !any_ring_pending();
                if drained {
                    seen.store(SECOND_DRAINED, Ordering::Release);
                }
                drained
            }
        });
        assert_eq!(
            phase.load(Ordering::Acquire),
            SECOND_DRAINED,
            "a record written at rest did not wake the loop"
        );
        let status = rig.conductor.status();
        assert!(status.wakes_woken >= 1, "{status:?}");
    });
}
