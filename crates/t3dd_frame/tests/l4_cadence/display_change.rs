//! What a stage shows on a display whose images lock with the steps, and when that display
//! changes (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! A21.42): the step just published, whole, then a passage without a jump.

use t3dd_alloc::FrameBuffer;
use t3dd_base::Nanos;
use t3dd_frame::cadence::CadenceCase;
use t3dd_frame::clock::SimInstant;
use t3dd_frame::interp::InterpolationMode;

use super::l4_common::account;
use super::{
    STEP_NS, Stage, TAKEN_NS, anchor, cadence_of, inputs, period, rules, slot_of_step, step_clock,
};

/// Fixed (test): the images shown on each display, long past the end of a blend.
const IMAGES: u64 = 48;

/// Fixed (test): the steps a blend lasts in the tests of a stage (`Stage::display`).
const BLEND_STEPS: u64 = 8;

/// On a display that shows as many images as steps, or one image every two steps, each image shows
/// the end of the step just published, whole, no delay behind it, however late the steps are taken.
#[test]
fn locked_phase_shows_the_step_just_published() {
    for (hz, steps) in [(120.0, 1), (60.0, 2)] {
        let mut cadence = cadence_of(&inputs(hz, InterpolationMode::Auto), rules(16));
        assert_ne!(cadence.choice().case, CadenceCase::Measured, "{hz} Hz");
        let mut case = FrameBuffer::new(account(), 1);
        for image in 1..=IMAGES {
            let start = Nanos(image * steps * STEP_NS);
            // The steps of the image, just played: the last one ends as the image starts.
            for tick in (image - 1) * steps..image * steps {
                cadence.take_slot(&slot_of_step(tick, &mut case), start);
            }
            let newest = step_clock(image * steps - 1);
            let shown = cadence.instant(start, anchor(), newest, false);
            assert_eq!(
                (shown.tau, shown.fraction, cadence.delay_ns()),
                (newest.end, 1.0, 0),
                "{hz} Hz: image {image}"
            );
            assert_eq!(cadence.mode(), InterpolationMode::Latest, "{hz} Hz");
        }
        assert!(
            cadence.meter().target().is_some(),
            "{hz} Hz: a delay was measured, and none is taken"
        );
    }
}

/// A stage that goes from one display to another, locked or not, at every phase of the steps: no
/// image goes back, and none shows a time further from the one before than its own period, the
/// share of the blend it takes back and the time a step is waited for.
#[test]
fn a_display_change_blends_without_a_jump() {
    let sweep = TAKEN_NS / 4;
    for phase in (sweep..=STEP_NS).step_by(sweep as usize) {
        let mut stage = Stage::locked();
        let mut start = 100 * STEP_NS + phase;
        // The time shown by the image before, and how long ago it started.
        let mut before: Option<(SimInstant, u64)> = None;
        for hz in [144.0, 120.0, 100.0, 60.0, 144.0] {
            let image = period(hz);
            stage.display(hz, start);
            for at in 0..IMAGES {
                let what = format!("phase {phase}, {hz} Hz, image {at}");
                let tau = stage.show(start, &what);
                if let Some((before, since)) = before.replace((tau, image)) {
                    // The two rules are a step and the delay of display apart, less than two
                    // steps.
                    let share = 2 * STEP_NS * since / (BLEND_STEPS * STEP_NS);
                    let moved = tau.0 - before.0;
                    assert!(
                        moved <= since + share + TAKEN_NS,
                        "{what}: moved by {moved}"
                    );
                }
                start += image;
            }
        }
    }
}
