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

/// Fixed (test): the steps past `STEPS` that only an image no longer held shows, more than those
/// extrapolated when the mode changes.
const PAST_HELD: u64 = 6;

/// Fixed (test): how many of the shorter steps last as long as one of the others.
const SHORTER: u64 = 4;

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
        self.take(step_clock(tick), (tick + 1) as f64, real, start);
    }

    /// Takes the step of `clock`, played under `real`, whose member is at `at`, in the image that
    /// starts at `start`.
    fn take(&mut self, clock: SimClock, at: f64, real: Option<RealAnchor>, start: u64) {
        let mut slot = FrameSlot::new(TrackId::MAIN, 1);
        slot.restart(clock.tick);
        slot.publication_mut().set_real_anchor(real);
        (self.newest, self.real) = (clock, real);
        let record = member_record(0, 0, [at, 0.0, 0.0], Quat::IDENTITY);
        close_step(&mut slot, &mut self.case, self.newest, [record]);
        self.cadence.take_slot(&slot, Nanos(start));
        self.interpolation.apply(&slot);
    }

    /// Takes the step after the newest one, `length_ns` long and without a real anchor, whose member
    /// is at `at`, and shows it in the image that starts at `start`.
    fn follow(&mut self, length_ns: u64, at: f64, start: u64) {
        let from = self.newest.end;
        let clock = SimClock {
            tick: TickIndex(self.newest.tick.0 + 1),
            start: from,
            end: SimInstant(from.0 + length_ns),
        };
        self.take(clock, at, None, start);
        self.image(start);
    }

    /// Shows the image that starts at `start`: the instant, and where the member is.
    fn show(&mut self, start: u64) -> (SimInstant, f64) {
        let shown = self
            .cadence
            .instant(Nanos(start), self.real, self.newest, false);
        self.interpolation
            .set_extrapolate_max_ticks(self.cadence.drawn_ahead_ticks());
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

/// The mode changed while a step is missing: the image is held too, whatever the blend, then goes
/// on with the steps.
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
            assert!(
                stage.before.1 > (STEPS + PAST_HELD) as f64,
                "{mode:?}, blend of {blend}: the image stays held at {:?}",
                stage.before
            );
        }
    }
}

/// The steps that come while an image is held are shorter than those before (their rate raised, or
/// steps of a fixed length after longer ones): the image is held where it was all the same, however
/// many of them that takes, then shows the newest one.
#[test]
fn an_extrapolated_image_never_goes_back_when_the_steps_get_shorter() {
    for ticks in 1..=4 {
        let (mut stage, mut start) = Extrapolating::starved(ticks, 5);
        for at in 1..=SHORTER * u64::from(ticks) {
            let member = STEPS as f64 + at as f64 / SHORTER as f64;
            stage.follow(STEP_NS / SHORTER, member, start);
            start += period(IMAGES_HZ);
        }
        // Rounded down, the shorter steps end just before the instant held: one more passes it.
        stage.follow(STEP_NS, STEPS as f64 + f64::from(ticks) + 1.0, start);
        assert_eq!(stage.before.0, stage.newest.end);
    }
}

/// The steps extrapolated lowered while a step is missing: the image stays where it was shown.
#[test]
fn an_extrapolated_image_never_goes_back_when_its_bound_is_lowered() {
    let (mut stage, mut start) = Extrapolating::starved(3, 5);
    stage.cadence.set_extrapolate_max_ticks(0);
    for _ in 0..4 {
        stage.image(start);
        start += period(IMAGES_HZ);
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

/// The mode changed during a long pause, then the track resumed: the blend lasts what is declared,
/// the image moves on at each image from then on, and its instant is the one the new mode places
/// (request 218). Fault to see failing: the blend begun from the instant aimed at, which the real time took
/// far past the steps, so that each image shows the newest step, whole, for as long as the pause.
#[test]
fn a_change_of_mode_during_a_pause_ends_its_blend_in_its_time() {
    /// Fixed (test): the steps the blend lasts.
    const BLEND: u32 = 8;
    /// Fixed (test): the steps the pause would have played: ten seconds.
    const PAUSED: u64 = 1_200;
    let modes = [
        InterpolationMode::Interpolate,
        InterpolationMode::Extrapolate,
    ];
    for (from, to) in [(modes[0], modes[1]), (modes[1], modes[0])] {
        for played_after in [1, 40] {
            let mut cadence = cadence_of(&inputs(IMAGES_HZ, from), rules(16));
            cadence.set_extrapolate_max_ticks(1);
            let mut case = FrameBuffer::new(account(), 1);
            let mut take =
                |cadence: &mut OutputCadence, tick: u64, real: RealAnchor, start: u64| {
                    let mut slot = FrameSlot::new(TrackId::MAIN, 1);
                    slot.restart(TickIndex(tick));
                    slot.publication_mut().set_real_anchor(Some(real));
                    let record = member_record(0, 0, [0.0; 3], Quat::IDENTITY);
                    close_step(&mut slot, &mut case, step_clock(tick), [record]);
                    cadence.take_slot(&slot, Nanos(start));
                };
            for tick in 0..STEPS {
                let start = tick * STEP_NS + TAKEN_NS;
                take(&mut cadence, tick, anchor(), start);
                cadence.instant(Nanos(start), Some(anchor()), step_clock(tick), false);
            }
            // The pause: the stage still shows images, and its mode changes on the way.
            let newest = step_clock(STEPS - 1);
            let resumed = (STEPS + PAUSED) * STEP_NS;
            let changed = resumed - played_after * STEP_NS;
            let mut start = STEPS * STEP_NS;
            let mut chosen = false;
            while start < resumed {
                if start >= changed && !chosen {
                    chosen = true;
                    let choice = cadence.choose(&inputs(IMAGES_HZ, to), BLEND, Nanos(start));
                    assert!(choice.is_ok());
                }
                cadence.instant(Nanos(start), Some(anchor()), newest, false);
                start += period(IMAGES_HZ);
            }
            assert!(chosen, "the mode changed during the pause");
            // Resumed: the steps go on from the newest one, on the real time of now.
            let newest_at_resume = newest.end;
            let real = RealAnchor {
                tick: TickIndex(STEPS),
                sim: newest_at_resume,
                real: Nanos(resumed),
                ..anchor()
            };
            for tick in 0..u64::from(BLEND) * 3 {
                let start = resumed + tick * STEP_NS + TAKEN_NS;
                let newest = step_clock(STEPS + tick);
                take(&mut cadence, STEPS + tick, real, start);
                let shown = cadence.instant(Nanos(start), Some(real), newest, false);
                if tick >= u64::from(BLEND) {
                    // At normal speed, the simulated time goes as the real one.
                    let elapsed = (start - cadence.delay_ns()).saturating_sub(resumed);
                    let wanted = SimInstant(newest_at_resume.0 + elapsed);
                    assert_eq!(
                        (shown.tau, cadence.mode()),
                        (wanted, to),
                        "from {from:?}, changed {played_after} steps before the resume: the step {tick}"
                    );
                }
            }
        }
    }
}
