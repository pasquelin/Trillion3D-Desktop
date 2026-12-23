//! The cadence of the images (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9, §12): the case `auto` takes at
//! each display, `follow_sim` where the display allows it, the measure of D (its centile in
//! classes, the raw value past the last class, its slew, the raise of a starved image) without
//! allocation, the instant an image shows; and the rules of a stage, read from its own copies
//! when a version changed them.

#[expect(
    dead_code,
    reason = "the helpers of the conductor's tests, shared whole: this program uses their registry of settings only"
)]
mod l2_common;
mod l4_common;

#[path = "l4_cadence/display_change.rs"]
mod display_change;
#[path = "l4_cadence/never_back.rs"]
mod never_back;

use core::num::NonZeroU32;
use t3dd_base::test_support::allocations_of;

use t3dd_alloc::FrameBuffer;
use t3dd_base::test_support::name_key;
use t3dd_base::{HostKind, HostProfile};
use t3dd_base::{NanoDuration, Nanos, Rate, TickIndex};
use t3dd_frame::cadence::{
    CadenceCase, CadenceInputs, CadenceLock, DelayMeter, DelayRules, OutputCadence, StageRules,
    choose_cadence,
};
use t3dd_frame::clock::{RealAnchor, SimClock, SimInstant, SimSpeed};
use t3dd_frame::interp::{CpuInterpolation, InterpolatedTransform, InterpolationMode, codes};
use t3dd_frame::pacing::DisplayCadence;
use t3dd_frame::publish::TransformRecord;
use t3dd_frame::ring::FrameSlot;
use t3dd_frame::settings::{
    FrameCadenceSettings, FrameInterpolationSettings, FrameOutputRateSettings, IMAGE_RATE_MOST_HZ,
};
use t3dd_frame::step::FRAME_MODULE;
use t3dd_math::Quat;
use t3dd_settings::{
    CommandLineSetting, EntryValue, PublishTarget, PublishedCopies, SettingValue, SettingsBuilder,
    SettingsPublisher, SettingsVersion,
};

use l2_common::facts::named_session_write;
use l2_common::settings::TrialSettings;
use l4_common::{account, close_step, member_record};
use t3dd_base::TrackId;

/// The period of a display at `hz` images per second, in nanoseconds, rounded.
fn period(hz: f64) -> u64 {
    (1.0e9 / hz).round() as u64
}

/// The inputs of the choice for a display of `hz`, steps at 120 per second, the defaults of
/// the settings, `mode`.
fn inputs(hz: f64, mode: InterpolationMode) -> CadenceInputs {
    let rules = StageRules::default();
    CadenceInputs {
        display: DisplayCadence {
            nominal_ns: period(hz),
            variable_range: None,
        },
        steps: Rate::whole(120),
        may_follow_sim: false,
        mode,
        lock: rules.lock,
        tolerance_ppm: rules.tolerance_ppm,
    }
}

/// Two, as a count.
fn two() -> NonZeroU32 {
    NonZeroU32::new(2).unwrap_or(NonZeroU32::MIN)
}

/// The cadence of a stage whose first display is that of `first`, measuring D under `rules`,
/// for steps at 120 per second.
fn cadence_of(first: &CadenceInputs, rules: DelayRules) -> OutputCadence {
    let choice = choose_cadence(first).unwrap_or_else(|error| panic!("{error}"));
    OutputCadence::new(choice, rules, STEP_NS).unwrap_or_else(|error| panic!("{error}"))
}

/// The measure of D under `rules(window)`, for steps at 120 per second.
fn meter_of(window: u32) -> DelayMeter {
    DelayMeter::new(rules(window), STEP_NS).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn interpolation_auto_follows_the_display() {
    let case = |hz| {
        choose_cadence(&inputs(hz, InterpolationMode::Auto))
            .unwrap_or_else(|error| panic!("{error}"))
    };
    // As many images as steps, and within the tolerance: the step just published.
    for hz in [120.0, 119.88] {
        let choice = case(hz);
        assert_eq!(choice.case, CadenceCase::Locked, "{hz} Hz");
        assert_eq!(choice.mode, InterpolationMode::Latest);
    }
    // Two images per step: locked, interpolated.
    let fast = case(240.0);
    assert_eq!(fast.case, CadenceCase::ImagesPerStep(two()));
    assert_eq!(fast.mode, InterpolationMode::Interpolate);
    // Two steps per image, at 60 and at 59.94 Hz: the last step of the image.
    for hz in [60.0, 59.94] {
        let slow = case(hz);
        assert_eq!(slow.case, CadenceCase::StepsPerImage(two()), "{hz} Hz");
        assert_eq!(slow.mode, InterpolationMode::Latest);
    }
    // No simple ratio: D measured.
    let odd = case(144.0);
    assert_eq!(odd.case, CadenceCase::Measured);
    assert_eq!(odd.mode, InterpolationMode::Interpolate);
    // The lock off: D measured even at 120.
    let mut off = inputs(120.0, InterpolationMode::Auto);
    off.lock = CadenceLock::Off;
    assert_eq!(
        choose_cadence(&off).map(|choice| choice.case),
        Ok(CadenceCase::Measured)
    );
    // A forced mode keeps its case and shows its way.
    let forced = choose_cadence(&inputs(120.0, InterpolationMode::Interpolate));
    assert_eq!(
        forced.map(|choice| (choice.case, choice.mode)),
        Ok((CadenceCase::Locked, InterpolationMode::Interpolate))
    );
}

#[test]
fn interpolation_follow_sim_when_allowed() {
    let mut variable = inputs(120.0, InterpolationMode::Auto);
    variable.display.variable_range = Some((period(144.0), period(48.0)));
    // A variable display whose clock does not allow it: D measured.
    assert_eq!(
        choose_cadence(&variable).map(|choice| choice.case),
        Ok(CadenceCase::Measured)
    );
    // Allowed: the image follows the simulation and shows the step just published.
    variable.may_follow_sim = true;
    let choice = choose_cadence(&variable).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(choice.case, CadenceCase::FollowSim);
    assert_eq!(choice.mode, InterpolationMode::FollowSim);
    // Forced on that display, the same case as `auto` gives, as on a fixed display.
    let mut forced_here = variable;
    forced_here.mode = InterpolationMode::FollowSim;
    assert_eq!(choose_cadence(&forced_here), Ok(choice));
    let mut cadence = cadence_of(&variable, StageRules::default().delay);
    let newest = step_clock(7);
    let shown = cadence.instant(Nanos(1_000), Some(anchor()), newest, false);
    assert_eq!(shown.tau, newest.end);
    assert_eq!(shown.fraction, 1.0);
    // Forced on a display that does not allow it: refused, with its reason.
    let mut forced = inputs(120.0, InterpolationMode::FollowSim);
    forced.display.variable_range = Some((period(144.0), period(48.0)));
    let Err(error) = choose_cadence(&forced) else {
        panic!("follow_sim forced without the display's leave is refused");
    };
    assert_eq!(error.code, codes::FOLLOW_SIM_UNAVAILABLE);
    let former = cadence.choice();
    assert!(cadence.choose(&forced, 8, Nanos(0)).is_err());
    assert_eq!(cadence.choice(), former, "the former case stays");
}

/// The rules of D of the tests: a window of `window` steps, the 99th centile, a margin of a
/// sixteenth, a slew of a sixty-fourth, a raise of a sixteenth.
fn rules(window: u32) -> DelayRules {
    DelayRules {
        window_ticks: window,
        quantile_permille: 990,
        margin_fraction: 16,
        slew_fraction: 64,
        starved_raise_fraction: 16,
    }
}

/// The duration of a step at 120 per second, rounded.
const STEP_NS: u64 = 8_333_333;

#[test]
fn interpolation_delay_rounds_up_in_its_class_and_never_cuts_a_long_one() {
    let mut meter = meter_of(256);
    assert_eq!(meter.image(false), None);
    // Two milliseconds of delay, every step: D is the upper edge of their class, at most
    // twelve percent above, plus the margin.
    for _ in 0..256 {
        meter.record(2_000_000);
    }
    let Some(centile) = meter.centile() else {
        panic!("a centile once measured");
    };
    assert!((2_000_000..=2_240_000).contains(&centile), "{centile}");
    assert_eq!(meter.target(), Some(centile + STEP_NS / 16));
    // A few steps very late, past four steps, more than one in a hundred: their raw value,
    // never brought back to four steps.
    let late = 9 * STEP_NS + 17;
    for _ in 0..8 {
        meter.record(late);
    }
    assert_eq!(meter.centile(), Some(late));
    // Once they leave the window, the centile falls back.
    for _ in 0..256 {
        meter.record(2_000_000);
    }
    assert_eq!(meter.centile(), Some(centile));
}

#[test]
fn interpolation_delay_moves_slowly_and_rises_when_starved() {
    let mut meter = meter_of(64);
    for _ in 0..64 {
        meter.record(1_000_000);
    }
    let Some(first) = meter.image(false) else {
        panic!("a delay once measured");
    };
    assert_eq!(Some(first), meter.target());
    // A target much higher: D climbs a sixty-fourth of a step per image, never a jump.
    for _ in 0..64 {
        meter.record(20_000_000);
    }
    let mut before = first;
    for _ in 0..10 {
        let Some(now) = meter.image(false) else {
            panic!("a delay");
        };
        assert_eq!(now - before, STEP_NS / 64);
        before = now;
    }
    // A starved image raises it by a sixteenth of a step at once.
    let Some(raised) = meter.image(true) else {
        panic!("a delay");
    };
    assert_eq!(raised - before, STEP_NS / 64 + STEP_NS / 16);
}

#[test]
fn interpolation_delay_measures_without_allocation() {
    let mut meter = meter_of(256);
    let alloc = allocations_of!(|| {
        for step in 0..100_000_u64 {
            // Delays across the closed classes and the open one.
            meter.record((step * 7_919) % (6 * STEP_NS));
            if step % 2 == 0 {
                let _ = meter.image(step % 97 == 0);
            }
            // New rules, a new window among them: taken without a new ring.
            if step % 1_000 == 0 {
                assert!(meter.set_rules(rules(64 + (step % 7) as u32)).is_ok());
            }
        }
    });
    assert_eq!(alloc, 0);
    assert!(meter.centile().is_some());
    // The window changes at its reload only, which forgets the delays measured, but not D:
    // the image after moves from the D before.
    assert_eq!(meter.rules().window_ticks, 256);
    let before = meter.image(false);
    assert!(meter.reload_window(64).is_ok());
    assert_eq!((meter.rules().window_ticks, meter.measured()), (64, 0));
    assert_eq!(meter.image(false), before);
}

#[test]
fn interpolation_delay_refuses_rules_out_of_their_range() {
    // Each rule out of the range its setting declares: refused with that range, never brought
    // back within it in silence.
    let refused = [
        DelayRules {
            window_ticks: 0,
            ..rules(64)
        },
        DelayRules {
            quantile_permille: 1_001,
            ..rules(64)
        },
        DelayRules {
            margin_fraction: 0,
            ..rules(64)
        },
        DelayRules {
            slew_fraction: 0,
            ..rules(64)
        },
        DelayRules {
            starved_raise_fraction: 0,
            ..rules(64)
        },
    ];
    for wrong in refused {
        let Err(error) = DelayMeter::new(wrong, STEP_NS) else {
            panic!("{wrong:?} refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
        let mut meter = meter_of(64);
        assert!(meter.set_rules(wrong).is_err());
        assert_eq!(meter.rules(), rules(64), "the rules before stay");
    }
    let mut meter = meter_of(64);
    assert!(meter.reload_window(0).is_err());
    assert_eq!(meter.rules(), rules(64));
}

/// How long after it was due a step is taken by an image, in the tests that publish steps.
const TAKEN_NS: u64 = 1_500_000;

/// The slot of the one step `tick`, under the real anchor of the tests, holding the record of
/// one entity of the set the processor interpolates, written in `case`.
fn slot_of_step(tick: u64, case: &mut FrameBuffer<TransformRecord>) -> FrameSlot {
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    slot.restart(TickIndex(tick));
    slot.publication_mut().set_real_anchor(Some(anchor()));
    let record = member_record(0, 0, [0.0; 3], Quat::IDENTITY);
    close_step(&mut slot, case, step_clock(tick), [record]);
    slot
}

/// The real anchor of the tests: step 0 due at the real instant 0, at normal speed.
fn anchor() -> RealAnchor {
    RealAnchor {
        tick: TickIndex(0),
        sim: SimInstant(0),
        real: Nanos(0),
        speed: SimSpeed::NORMAL,
    }
}

#[test]
fn interpolation_instant_is_the_image_start_less_the_delay() {
    let step = STEP_NS;
    // A display without a simple ratio: D measured.
    let mut cadence = cadence_of(&inputs(144.0, InterpolationMode::Auto), rules(16));
    assert_eq!(cadence.choice().case, CadenceCase::Measured);
    // Slots taken 1.5 ms after their steps were due: D is that delay, rounded up in its
    // class, plus the margin.
    let mut case = FrameBuffer::new(account(), 1);
    for first in 0..16_u64 {
        let slot = slot_of_step(first, &mut case);
        cadence.take_slot(&slot, Nanos(first * step + TAKEN_NS));
    }
    let Some(target) = cadence.meter().target() else {
        panic!("a delay measured");
    };
    // The delay of each step from when it was due, rounded up in its class (about twelve percent
    // at most), and the margin.
    let margin = step / 16;
    assert!(
        (1_500_000 + margin..=1_680_000 + margin).contains(&target),
        "{target}"
    );
    let newest = step_clock(15);
    let start = Nanos(16 * step);
    let shown = cadence.instant(start, Some(anchor()), newest, false);
    assert_eq!(shown.tau, SimInstant(start.0 - target));
    assert!(shown.fraction > 0.0 && shown.fraction < 1.0);
    assert_eq!(cadence.mode(), InterpolationMode::Interpolate);
    // The display changes to 120 Hz, said a little before the image placed last: locked, the
    // image shows the step just published, and the instant passes there over the blend,
    // without a jump, interpolated at the instant the blend places.
    let locked = cadence.choose(
        &inputs(120.0, InterpolationMode::Auto),
        8,
        Nanos(start.0 - 1),
    );
    assert_eq!(locked.map(|choice| choice.case), Ok(CadenceCase::Locked));
    assert_eq!(cadence.changes(), 1);
    let next = start.saturating_add(NanoDuration(step));
    let newer = step_clock(16);
    let blended = cadence.instant(next, Some(anchor()), newer, false);
    assert!(
        blended.tau < newer.end,
        "the blend starts from the former rule"
    );
    assert!(blended.tau.0 > shown.tau.0, "and moves on");
    assert_eq!(cadence.mode(), InterpolationMode::Interpolate);
    let after = start.saturating_add(NanoDuration(9 * step));
    let newest = step_clock(24);
    assert_eq!(
        cadence.instant(after, Some(anchor()), newest, false).tau,
        newest.end
    );
    assert_eq!(cadence.mode(), InterpolationMode::Latest);
}

#[test]
fn interpolation_blend_never_plays_backwards() {
    // Locked at 120 Hz: the step just published, which ends at the start of the image.
    let mut cadence = cadence_of(&inputs(120.0, InterpolationMode::Auto), rules(16));
    for _ in 0..16 {
        cadence.meter_mut().record(3 * STEP_NS);
    }
    let start = Nanos(100 * STEP_NS);
    let mut before = cadence
        .instant(start, Some(anchor()), step_clock(99), false)
        .tau;
    assert_eq!(before, step_clock(99).end);
    // To a display without a ratio, over a blend of one step: the former rule is ahead by D,
    // more than the blend takes back; the instant is held, never sent back.
    let measured = inputs(144.0, InterpolationMode::Auto);
    assert!(cadence.choose(&measured, 1, start).is_ok());
    let image = period(144.0);
    let mut ended = None;
    for at in 1..=12_u64 {
        let start = start.saturating_add(NanoDuration(at * image));
        let tau = cadence
            .instant(start, Some(anchor()), step_clock(99), false)
            .tau;
        assert!(tau >= before, "image {at}: {} after {}", tau.0, before.0);
        before = tau;
        if ended.is_none() && tau > step_clock(99).end {
            ended = Some(at);
        }
    }
    assert!(ended.is_some(), "the instant is held no longer");
    // The blend has ended once the rule has caught up: the image after shows the start less
    // D, taken whole at the return to the measure, nothing of the former rule left.
    let target = cadence.meter().target().unwrap_or(0);
    let after = start.saturating_add(NanoDuration(13 * image));
    let tau = cadence
        .instant(after, Some(anchor()), step_clock(99), false)
        .tau;
    assert_eq!(tau, SimInstant(after.0 - target));
}

/// An output stage that shows the images of a track whose steps are taken `TAKEN_NS` after
/// they were due, locked at first on a display at 120 Hz: its cadence, and the processor
/// interpolation that counts the images starved.
struct Stage {
    cadence: OutputCadence,
    interpolation: CpuInterpolation,
    case: FrameBuffer<TransformRecord>,
    out: FrameBuffer<InterpolatedTransform>,
    /// The first step not taken yet.
    next: u64,
    /// The instant of the image placed last, and the newest step it was placed with.
    last: Option<(SimInstant, u64)>,
}

impl Stage {
    /// A stage locked at 120 Hz, D measured from steps taken `TAKEN_NS` after they were due,
    /// that has shown the images of the steps 90 to 100, the last at the start of step 100:
    /// each shows the step just published, which ends at its start.
    fn locked() -> Self {
        let mut cadence = cadence_of(&inputs(120.0, InterpolationMode::Auto), rules(16));
        for _ in 0..16 {
            cadence.meter_mut().record(TAKEN_NS);
        }
        let mut stage = Self {
            cadence,
            interpolation: CpuInterpolation::new(TrackId::MAIN, account(), 1, 4),
            case: FrameBuffer::new(account(), 1),
            out: FrameBuffer::new(account(), 1),
            next: 0,
            last: None,
        };
        for tick in 90..=100_u64 {
            let tau = stage.show(tick * STEP_NS, "locked");
            assert_eq!(tau, step_clock(tick - 1).end);
        }
        stage
    }

    /// The display changes to `hz` at the real instant `now`.
    fn display(&mut self, hz: f64, now: u64) {
        assert!(
            self.cadence
                .choose(&inputs(hz, InterpolationMode::Auto), 8, Nanos(now))
                .is_ok()
        );
    }

    /// The image that starts at `start`: the steps taken by then applied, its instant placed
    /// and sampled in the mode the cadence draws it in. It is never starved, never older than
    /// the image before, and later than it when a step was taken between them.
    fn show(&mut self, start: u64, what: &str) -> SimInstant {
        let newest = (start - TAKEN_NS) / STEP_NS;
        for tick in self.next..=newest {
            self.interpolation
                .apply(&slot_of_step(tick, &mut self.case));
        }
        self.next = newest + 1;
        let at = self
            .cadence
            .instant(Nanos(start), Some(anchor()), step_clock(newest), false);
        self.interpolation
            .sample(at, self.cadence.mode(), &mut self.out);
        assert_eq!(self.interpolation.starved(), 0, "{what}: starved");
        if let Some((before, seen)) = self.last {
            assert!(at.tau >= before, "{what}: {} after {}", at.tau.0, before.0);
            assert!(newest == seen || at.tau > before, "{what}: repeated");
        }
        self.last = Some((at.tau, newest));
        at.tau
    }
}

#[test]
fn interpolation_blend_from_a_locked_display_starves_no_image() {
    let image = period(144.0);
    // The phase of the first image at 144 Hz, from the last image at 120 Hz, swept over a whole
    // step by a tenth of the delay the steps are taken after: before the step is taken, and
    // after it.
    let sweep = TAKEN_NS / 10;
    for phase in (sweep..=STEP_NS).step_by(sweep as usize) {
        let mut stage = Stage::locked();
        // To 144 Hz: no image starved, none going back nor repeated, the blend ended.
        let first = 100 * STEP_NS + phase;
        stage.display(144.0, first);
        let what = format!("phase {phase}");
        let mut shown = SimInstant(0);
        for at in 0..24_u64 {
            shown = stage.show(first + at * image, &what);
        }
        assert_eq!(stage.cadence.mode(), InterpolationMode::Interpolate);
        // The blend ended: the last image shows the rule alone, its start less D, taken whole
        // at the return to the measure.
        let target = stage.cadence.meter().target().unwrap_or(0);
        assert_eq!(shown, SimInstant(first + 23 * image - target), "{what}");
        // Locked again, then left before its blend ended: the image before showed an instant
        // of the blend, not the step just published, so the former rule goes on from it.
        let locked = first + 24 * image;
        stage.display(120.0, locked);
        let before = stage.show(locked, &what);
        stage.display(144.0, locked + image);
        assert_eq!(
            stage.show(locked + image, &what),
            SimInstant(before.0 + image)
        );
        // A second change of display during the blend from a locked one, to 100 Hz: the
        // blend that follows takes over from the image the first one placed.
        let mut stage = Stage::locked();
        stage.display(144.0, first);
        for at in 0..3_u64 {
            let _ = stage.show(first + at * image, &what);
        }
        let other = period(100.0);
        let second = first + 2 * image + other;
        stage.display(100.0, second);
        assert_eq!(stage.cadence.choice().case, CadenceCase::Measured);
        for at in 0..24_u64 {
            let _ = stage.show(second + at * other, &what);
        }
    }
}

#[test]
fn a_case_chosen_before_the_first_image_starts_no_blend() {
    // Born locked, then measured before its first image, D not measured yet: that image is
    // the start itself, even past the newest step, never bounded by a blend.
    let mut cadence = cadence_of(&inputs(120.0, InterpolationMode::Auto), rules(16));
    let start = Nanos(16 * STEP_NS + STEP_NS / 2);
    let measured = inputs(144.0, InterpolationMode::Auto);
    assert!(cadence.choose(&measured, 8, Nanos(16 * STEP_NS)).is_ok());
    assert_eq!(cadence.changes(), 1);
    let shown = cadence.instant(start, Some(anchor()), step_clock(15), false);
    assert_eq!(shown.tau, SimInstant(start.0));
}

#[test]
fn interpolation_fraction_starts_at_zero() {
    // D not measured yet: the instant is the start of the image itself.
    let mut cadence = cadence_of(&inputs(144.0, InterpolationMode::Auto), rules(16));
    let at_start = cadence.instant(Nanos(16 * STEP_NS), Some(anchor()), step_clock(16), false);
    assert_eq!(at_start.tau, step_clock(16).start);
    assert_eq!(at_start.fraction, 0.0);
    let half = cadence.instant(
        Nanos(16 * STEP_NS + STEP_NS / 2),
        Some(anchor()),
        step_clock(16),
        false,
    );
    assert!((half.fraction - 0.5).abs() < 1.0e-6, "{}", half.fraction);
}

#[test]
fn interpolation_delay_is_taken_again_after_the_latest_is_shown() {
    let mut cadence = cadence_of(&inputs(144.0, InterpolationMode::Auto), rules(16));
    for _ in 0..16 {
        cadence.meter_mut().record(1_000_000);
    }
    let _ = cadence.instant(Nanos(10 * STEP_NS), Some(anchor()), step_clock(9), false);
    // Locked a while, the delays grow, though no image measures D.
    let locked = inputs(120.0, InterpolationMode::Auto);
    assert!(cadence.choose(&locked, 1, Nanos(10 * STEP_NS)).is_ok());
    for _ in 0..16 {
        cadence.meter_mut().record(3_000_000);
    }
    for tick in 11..60_u64 {
        let _ = cadence.instant(
            Nanos(tick * STEP_NS),
            Some(anchor()),
            step_clock(tick - 1),
            false,
        );
    }
    // Back to the measure, over a blend of one step: from the image after it, the instant is
    // the start less the D aimed at now, never one that slides from the D of before.
    let measured = inputs(144.0, InterpolationMode::Auto);
    assert!(cadence.choose(&measured, 1, Nanos(60 * STEP_NS)).is_ok());
    let target = cadence.meter().target().unwrap_or(0);
    for tick in 60..62_u64 {
        let _ = cadence.instant(
            Nanos(tick * STEP_NS),
            Some(anchor()),
            step_clock(tick - 1),
            false,
        );
    }
    let shown = cadence.instant(Nanos(62 * STEP_NS), Some(anchor()), step_clock(61), false);
    assert_eq!(shown.tau, SimInstant(62 * STEP_NS - target));
}

/// The clock of step `tick` at 120 steps a second.
fn step_clock(tick: u64) -> SimClock {
    l4_common::step_clock(tick, STEP_NS)
}

#[test]
fn each_step_keeps_the_anchor_of_its_lot() {
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    slot.restart(TickIndex(0));
    // A lot of one step under one anchor; a second lot adds its step under another.
    let first = anchor();
    let second = RealAnchor {
        real: Nanos(5_000_000),
        ..anchor()
    };
    slot.publication_mut().set_real_anchor(Some(first));
    assert!(slot.close_tick(step_clock(0)).is_ok());
    slot.publication_mut().set_real_anchor(Some(second));
    assert!(slot.close_tick(step_clock(1)).is_ok());
    let anchors: Vec<_> = slot.steps().map(|step| step.real).collect();
    assert_eq!(anchors, [Some(first), Some(second)]);
    // Taken again for a new lot, a slot has no anchor until the conductor gives one: its
    // steps measure nothing.
    slot.restart(TickIndex(2));
    assert_eq!(slot.publication().real_anchor(), None);
    assert!(slot.close_tick(step_clock(2)).is_ok());
    let mut cadence = cadence_of(&inputs(144.0, InterpolationMode::Auto), rules(16));
    cadence.take_slot(&slot, Nanos(30_000_000));
    assert_eq!(cadence.meter().measured(), 0);
}

#[test]
fn cadence_allocates_nothing_once_warm() {
    let mut cadence = cadence_of(&inputs(120.0, InterpolationMode::Auto), rules(256));
    // The rules of a stage, read at each image: from copies a version changed, and from copies
    // nothing changed.
    let mut registry = TrialSettings::of(&[
        ("frame", FrameInterpolationSettings::DECL),
        ("frame", FrameCadenceSettings::DECL),
    ]);
    let mut changed = registry.output_born("wall");
    let mut still = registry.output_born("hall");
    still.clear_changed();
    let quantile = (
        FrameInterpolationSettings::DELAY_QUANTILE_PERMILLE_NAME,
        SettingValue::Unsigned(900),
    );
    let mut version = project(&mut registry, &[quantile]);
    assert!(image_start(&mut changed, &mut version, "wall"));
    let stage = StageRules::default();
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    let displays = [
        inputs(120.0, InterpolationMode::Auto),
        inputs(144.0, InterpolationMode::Auto),
    ];
    let mut tick = 0_u64;
    let alloc = allocations_of!(|| {
        for image in 0..1_000_u64 {
            slot.restart(TickIndex(tick));
            slot.publication_mut().set_real_anchor(Some(anchor()));
            for _ in 0..2 {
                assert!(slot.close_tick(step_clock(tick)).is_ok());
                tick += 1;
            }
            let start = Nanos(tick * STEP_NS + 1_000_000);
            cadence.take_slot(&slot, start);
            // The display changes now and then: a new case and its blend.
            let display = &displays[usize::from(image % 100 == 0)];
            assert!(choose_cadence(display).is_ok());
            assert!(cadence.choose(display, 8, start).is_ok());
            let shown =
                cadence.instant(start, Some(anchor()), step_clock(tick - 1), image % 7 == 0);
            assert!(shown.fraction >= 0.0);
            assert!(stage.read_changed(&changed).is_some());
            assert!(stage.read_changed(&still).is_none());
        }
    });
    assert_eq!(alloc, 0);
    assert!(cadence.changes() > 0);
}

/// The copies of the stage `name` at the start of an image, once the buffer `version` holds for
/// it, if any, is applied: whether it held one.
fn image_start(copies: &mut PublishedCopies, version: &mut SettingsVersion, name: &str) -> bool {
    copies.clear_changed();
    let Some(mut delta) = version.take_delta(PublishTarget::Output(name_key(name))) else {
        return false;
    };
    copies.apply_delta(&mut delta);
    true
}

/// The version the file of the project holding `values` makes: a file swapped in whole.
fn project(registry: &mut TrialSettings, values: &[(&str, SettingValue)]) -> SettingsVersion {
    let written = registry
        .apply_with(|index, made| t3dd_settings::test_support::project_swap(index, values, made));
    match written {
        Ok(version) => version,
        Err(replies) => panic!("a version of the project: {replies}"),
    }
}

#[test]
fn stage_rules_read_their_output_copies() {
    let mut registry = TrialSettings::of(&[
        ("frame", FrameInterpolationSettings::DECL),
        ("frame", FrameCadenceSettings::DECL),
    ]);
    let mut wall = registry.output_born("wall");
    let mut hall = registry.output_born("hall");
    let rules = StageRules::default();
    // An image where nothing changed reads nothing.
    wall.clear_changed();
    assert!(rules.read_changed(&wall).is_none());
    // A write without an address of each of the nine settings, in the file of the project: a
    // version for each stage, read at its next image, each setting under its own name.
    let nine = [
        (
            FrameInterpolationSettings::MODE_NAME,
            SettingValue::Choice(InterpolationMode::Extrapolate as u16),
        ),
        (
            FrameInterpolationSettings::DELAY_WINDOW_TICKS_NAME,
            SettingValue::Unsigned(64),
        ),
        (
            FrameInterpolationSettings::DELAY_QUANTILE_PERMILLE_NAME,
            SettingValue::Unsigned(900),
        ),
        (
            FrameInterpolationSettings::DELAY_MARGIN_FRACTION_NAME,
            SettingValue::Unsigned(8),
        ),
        (
            FrameInterpolationSettings::DELAY_SLEW_FRACTION_NAME,
            SettingValue::Unsigned(32),
        ),
        (
            FrameInterpolationSettings::STARVED_RAISE_FRACTION_NAME,
            SettingValue::Unsigned(4),
        ),
        (
            FrameInterpolationSettings::EXTRAPOLATE_MAX_TICKS_NAME,
            SettingValue::Unsigned(3),
        ),
        (
            FrameCadenceSettings::LOCK_NAME,
            SettingValue::Choice(CadenceLock::Off as u16),
        ),
        (
            FrameCadenceSettings::LOCK_TOLERANCE_PPM_NAME,
            SettingValue::Unsigned(500),
        ),
    ];
    let expected = StageRules {
        delay: DelayRules {
            window_ticks: 64,
            quantile_permille: 900,
            margin_fraction: 8,
            slew_fraction: 32,
            starved_raise_fraction: 4,
        },
        mode: InterpolationMode::Extrapolate,
        lock: CadenceLock::Off,
        tolerance_ppm: 500,
        extrapolate_max_ticks: 3,
    };
    assert_ne!(expected, rules, "every value differs from its default");
    // The window waits for the reload of the ring of the delays: the copies keep the one that
    // runs until then.
    let waiting = StageRules {
        delay: DelayRules {
            window_ticks: rules.delay.window_ticks,
            ..expected.delay
        },
        ..expected
    };
    let mut every = project(&mut registry, &nine);
    for (name, copies) in [("wall", &mut wall), ("hall", &mut hall)] {
        assert!(image_start(copies, &mut every, name), "{name}");
        assert_eq!(rules.read_changed(copies), Some(waiting), "{name}");
    }
    let reloaded = registry.apply_with(|_, _| {
        t3dd_settings::SettingsEntry::Reloaded(t3dd_settings::Reloaded {
            target: t3dd_settings::ReloadTarget::Resource("delay_window"),
            module: None,
            track: None,
        })
    });
    let mut reloaded = match reloaded {
        Ok(version) => version,
        Err(replies) => panic!("a version of the reload: {replies}"),
    };
    for (name, copies) in [("wall", &mut wall), ("hall", &mut hall)] {
        assert!(image_start(copies, &mut reloaded, name), "{name}");
        assert_eq!(waiting.read_changed(copies), Some(expected), "{name}");
    }
    // A write to one stage, in the session: only its rules change.
    let latest = SettingValue::Choice(InterpolationMode::Latest as u16);
    let written = registry
        .apply_with(|_, _| named_session_write("frame.interpolation.mode@output:wall", latest));
    let mut one = match written {
        Ok(version) => version,
        Err(replies) => panic!("a version for the wall: {replies}"),
    };
    assert!(image_start(&mut wall, &mut one, "wall"));
    assert!(!image_start(&mut hall, &mut one, "hall"));
    let read = rules.read_changed(&wall).map(|rules| rules.mode);
    assert_eq!(read, Some(InterpolationMode::Latest));
    assert!(rules.read_changed(&hall).is_none());
    // The image after: nothing read again.
    wall.clear_changed();
    assert!(rules.read_changed(&wall).is_none());
}

/// The cadence of a stage (`frame.output.rate_hz`, spec 343 point 1), read by each stage in the
/// copies of its scope: empty by default, a value per stage, read again only at an image whose
/// buffers changed it, refused past its bounds.
#[test]
fn output_rate_is_read_in_the_copies_of_each_stage() {
    let mut registry = TrialSettings::of(&[("frame", FrameOutputRateSettings::DECL)]);
    let mut wall = registry.output_born("wall");
    let mut hall = registry.output_born("hall");
    // Empty by default: no output of its own.
    assert_eq!(FrameOutputRateSettings::rate_in(&wall), None);
    wall.clear_changed();
    assert_eq!(FrameOutputRateSettings::rate_changed(&wall), None);
    // A write without an address, in the file of the project: every stage reads it.
    let sixty = Rate::whole(60);
    let mut every = project(
        &mut registry,
        &[(
            FrameOutputRateSettings::RATE_HZ_NAME,
            SettingValue::Rate(sixty),
        )],
    );
    for (name, copies) in [("wall", &mut wall), ("hall", &mut hall)] {
        assert!(image_start(copies, &mut every, name), "{name}");
        assert_eq!(
            FrameOutputRateSettings::rate_changed(copies),
            Some(Some(sixty)),
            "{name}"
        );
    }
    // A write to one stage: only its cadence changes.
    let film = Rate::new_const(24_000, 1_001);
    let written = registry.apply_with(|_, _| {
        named_session_write("frame.output.rate_hz@output:wall", SettingValue::Rate(film))
    });
    let mut one = match written {
        Ok(version) => version,
        Err(replies) => panic!("a version for the wall: {replies}"),
    };
    assert!(image_start(&mut wall, &mut one, "wall"));
    assert!(!image_start(&mut hall, &mut one, "hall"));
    assert_eq!(
        FrameOutputRateSettings::rate_changed(&wall),
        Some(Some(film))
    );
    assert_eq!(FrameOutputRateSettings::rate_changed(&hall), None);
    assert_eq!(FrameOutputRateSettings::rate_in(&hall), Some(sixty));
    // Both bounds taken, past them refused, the name of the setting said.
    for (rate, taken) in [
        (Rate::whole(1), true),
        (Rate::whole(IMAGE_RATE_MOST_HZ), true),
        (Rate::new_const(1, 2), false),
        (Rate::whole(IMAGE_RATE_MOST_HZ + 1), false),
    ] {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        if let Err(error) = builder.add_set(FRAME_MODULE, FrameOutputRateSettings::DECL) {
            panic!("the set is declared: {error}");
        }
        builder.add_command_line(&[CommandLineSetting {
            target: Box::from(FrameOutputRateSettings::RATE_HZ_NAME),
            value: EntryValue::Value(SettingValue::Rate(rate)),
            argument: 0,
        }]);
        match builder.freeze() {
            Ok(_) => assert!(taken, "{rate} is outside the bounds, and refused"),
            Err(error) => {
                assert!(!taken, "{rate} is within the bounds: {error}");
                let said = error.to_string();
                assert!(
                    said.contains(FrameOutputRateSettings::RATE_HZ_NAME),
                    "{said}"
                );
            }
        }
    }
}
