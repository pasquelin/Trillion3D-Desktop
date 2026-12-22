//! What a stage that extrapolates shows when a step is missing, then the steps leave the real time
//! (`lockstep`) or the mode changes (spec
//! `docs/specs/P1-coeur-du-moteur/343-boucle-d-image-reste-de-la-piste-principale`): never an
//! older instant than the image before. The clock is simulated.

use t3dd_alloc::FrameBuffer;
use t3dd_base::{Nanos, TickIndex, TrackId};
use t3dd_frame::cadence::OutputCadence;
use t3dd_frame::clock::{RealAnchor, SimClock, SimInstant};
use t3dd_frame::interp::{CpuInterpolation, InterpolatedTransform, InterpolationMode};
use t3dd_frame::publish::TransformRecord;
use t3dd_frame::ring::FrameSlot;
use t3dd_math::Quat;

use super::l4_common::{account, close_step, member_record};
use super::{STEP_NS, TAKEN_NS, anchor, cadence_of, inputs, period, rules, step_clock};

/// Fixed (test): the images a second of the stage, no ratio with the steps.
const IMAGES_HZ: f64 = 144.0;

/// Fixed (test): the steps published before one is missing.
const STEPS: u64 = 16;

/// Fixed (test): what the computation of a position rounds, in metres.
const ROUNDING_M: f64 = 1.0e-6;

/// A stage in `extrapolate` which shows one member, one metre further at each step.
struct Extrapolating {
    cadence: OutputCadence,
    interpolation: CpuInterpolation,
    case: FrameBuffer<TransformRecord>,
    out: FrameBuffer<InterpolatedTransform>,
    newest: SimClock,
    real: Option<RealAnchor>,
    /// The instant shown by the image before, and where its member was.
    before: (SimInstant, f64),
}

impl Extrapolating {
    /// The stage after `STEPS` steps on the real time, then images without a step until `waited`
    /// steps are missing; and the start of its next image.
    fn starved(ticks: u32, waited: u64) -> (Self, u64) {
        let extrapolate = inputs(IMAGES_HZ, InterpolationMode::Extrapolate);
        let mut stage = Self {
            cadence: cadence_of(&extrapolate, rules(16)),
            interpolation: CpuInterpolation::new(TrackId::MAIN, account(), 1, 4),
            case: FrameBuffer::new(account(), 1),
            out: FrameBuffer::new(account(), 1),
            newest: step_clock(0),
            real: None,
            before: (SimInstant(0), 0.0),
        };
        stage.cadence.set_extrapolate_max_ticks(ticks);
        stage.interpolation.set_extrapolate_max_ticks(ticks);
        let mut start = 0;
        for tick in 0..STEPS {
            start = tick * STEP_NS + TAKEN_NS;
            stage.step(tick, Some(anchor()), start);
            stage.image(start);
        }
        while start < (STEPS + waited) * STEP_NS {
            start += period(IMAGES_HZ);
            stage.image(start);
        }
        (stage, start + period(IMAGES_HZ))
    }

    /// Takes the step `tick`, played under `real`, in the image that starts at `start`.
    fn step(&mut self, tick: u64, real: Option<RealAnchor>, start: u64) {
        let mut slot = FrameSlot::new(TrackId::MAIN, 1);
        slot.restart(TickIndex(tick));
        slot.publication_mut().set_real_anchor(real);
        (self.newest, self.real) = (step_clock(tick), real);
        let at = [(tick + 1) as f64, 0.0, 0.0];
        let record = member_record(0, 0, at, Quat::IDENTITY);
        close_step(&mut slot, &mut self.case, self.newest, [record]);
        self.cadence.take_slot(&slot, Nanos(start));
        self.interpolation.apply(&slot);
    }

    /// Shows the image that starts at `start`: the instant, and where the member is.
    fn show(&mut self, start: u64) -> (SimInstant, f64) {
        let shown = self
            .cadence
            .instant(Nanos(start), self.real, self.newest, false);
        self.interpolation
            .sample(shown, self.cadence.mode(), &mut self.out);
        let member = self.out.iter().next();
        let member = member.unwrap_or_else(|| panic!("the member is followed"));
        (shown.tau, member.position.to_array()[0])
    }

    /// The same, which is never older than the image before.
    fn image(&mut self, start: u64) {
        let now = self.show(start);
        assert!(
            now.1 >= self.before.1 - ROUNDING_M,
            "the image at {start} shows {now:?} after {:?}",
            self.before
        );
        self.before = now;
    }
}

/// A step missing, then steps without a real anchor: the image is held where it was extrapolated
/// until the steps catch up, within the steps extrapolated however long the wait, then shows the
/// newest one, whole.
#[test]
fn an_extrapolated_image_never_goes_back_in_lockstep() {
    for ticks in 1..=4 {
        for waited in [2, 3, 5, 200] {
            let (mut stage, mut start) = Extrapolating::starved(ticks, waited);
            assert!(
                stage.before.1 > STEPS as f64,
                "{ticks} steps, {waited} waited: the image is ahead of the steps"
            );
            for at in 0..u64::from(ticks) + 2 {
                let held = stage.before.0;
                stage.step(STEPS + at, None, start);
                stage.image(start);
                let shown = stage.before.0;
                if at + 1 >= u64::from(ticks) {
                    let mode = stage.cadence.mode();
                    assert_eq!((shown, mode), (stage.newest.end, InterpolationMode::Latest));
                } else if at > 0 {
                    assert!(shown >= held, "{ticks} steps: {shown:?} after {held:?}");
                }
                start += period(IMAGES_HZ);
            }
        }
    }
}

/// The mode changed while a step is missing: the image is held too, whatever the blend.
#[test]
fn an_extrapolated_image_never_goes_back_at_a_change_of_mode() {
    for mode in [InterpolationMode::Latest, InterpolationMode::Interpolate] {
        for blend in [0, 1, 8] {
            let (mut stage, mut start) = Extrapolating::starved(3, 5);
            let chosen = stage
                .cadence
                .choose(&inputs(IMAGES_HZ, mode), blend, Nanos(start));
            assert!(chosen.is_ok());
            for tick in STEPS..STEPS + 12 {
                stage.step(tick, Some(anchor()), start);
                stage.image(start);
                start += STEP_NS;
            }
        }
    }
}

/// A state of the world restored takes the simulated time back: the image follows at once.
#[test]
fn a_simulated_time_gone_back_is_shown_at_once() {
    let (mut stage, start) = Extrapolating::starved(3, 5);
    stage.step(STEPS / 2, None, start);
    let (shown, _) = stage.show(start);
    assert_eq!(shown, stage.newest.end);
}
