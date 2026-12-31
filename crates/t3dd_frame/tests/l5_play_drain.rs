//! The records written while a conductor plays reach the history of the log
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
//! §3.5): each cycle that plays looks at the rings, and posts their drain to the band of service.
//! One program of its own, because the rings and the history are the process's: the drain of
//! another test would hide the fault.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor and one test track"
)]
mod l2_common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::Rate;
use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_frame::conductor::FrameSettings;
use t3dd_journal::journal;
use t3dd_journal::test_support::count_after;

use l2_common::{Probe, Rig, idle_service, within};

/// Fixed (test): the lots the track plays before the first record is written.
const PLAYED_LOTS: usize = 24;
/// Fixed (test): the channel of the records of this program.
const CHANNEL: &str = "test.play";
/// Fixed (test): the text of its first records.
const TEXT: &str = "written while the track plays";
/// Fixed (test): the text of the records written once one of the first is in the history.
const NEXT_TEXT: &str = "written after a drain of the same play";

/// `a_record_written_in_play_is_kept_without_a_rest`: a track that never sleeps, a record at each
/// look; nothing but the conductor drains, and the history holds one while the track still plays.
/// Then a record of another text, written at each look until it comes, reaches it in the same play:
/// a drain in play lets the next one be posted. Faults seen failing: the rings drained at the boot,
/// at rest and at the stop alone, so that a session that never rests reads no line of its log; the
/// mark of the drain in play never cleared, so that a play is drained once.
#[test]
fn a_record_written_in_play_is_kept_without_a_rest() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.play_drain", Rate::whole(120), false, &probe, service);
        let played = Arc::clone(&probe);
        let drained_again = Arc::new(AtomicBool::new(false));
        let again = Arc::clone(&drained_again);
        rig.run_until(TEST_WAIT_LIMIT, move || {
            // In play already: the drain of the boot takes none of these records.
            if played.count_of(track) < PLAYED_LOTS {
                return false;
            }
            // Written until one is in the history: a loaded machine may run the drain long after.
            if count_after(0, Some(CHANNEL), TEXT).0 == 0 {
                journal!(info, CHANNEL, TEXT);
                return false;
            }
            // Said from here, in play: a drain already posted may end after the stop.
            let came = count_after(0, Some(CHANNEL), NEXT_TEXT).0 > 0;
            again.store(came, Ordering::Relaxed);
            if !came {
                // Past the cut of the drain that gave the first ones: only a later drain takes it.
                // At each look: a ring still full of the first ones loses it.
                journal!(info, CHANNEL, NEXT_TEXT);
            }
            came
        });
        assert!(
            probe.count_of(track) >= PLAYED_LOTS,
            "the track did not play"
        );
        // Read, never drained here.
        assert!(
            count_after(0, Some(CHANNEL), TEXT).0 > 0,
            "no record written in play reached the history"
        );
        assert!(
            drained_again.load(Ordering::Relaxed),
            "no second drain in the same play"
        );
    });
}
