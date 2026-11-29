//! The cadence of the images (`docs/design/frame.md` §3.9, §12): the case `auto` takes at
//! each display, `follow_sim` where the display allows it, the measure of D (its centile in
//! classes, the raw value past the last class, its slew, the raise of a starved image) without
//! allocation, the instant an image shows, and the default of the threads of the publication
//! read from the facts at start; and the rules of a stage, read from its own copies when a
//! version changed them.

/// The entry of a file of the project, shared with the tests of the graph of a step.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests of the graph of a step, shared whole: this program writes a file of the project only"
)]
#[path = "l3_cases/commands.rs"]
mod commands;
#[expect(
    dead_code,
    reason = "the helpers of the conductor's tests, shared whole: this program uses their registry of settings only"
)]
mod l2_common;

use core::num::NonZeroU32;

use t3dd_alloc::{FrameBuffer, declare_account};
use t3dd_base::{Nanos, Rate, TickIndex, TrackId};
use t3dd_frame::cadence::{
    CadenceCase, CadenceInputs, CadenceLock, DelayMeter, DelayRules, OutputCadence, StageRules,
    choose_cadence,
};
use t3dd_frame::clock::{RealAnchor, SimClock, SimInstant, SimSpeed};
use t3dd_frame::interp::{InterpolationMode, codes};
use t3dd_frame::pacing::DisplayCadence;
use t3dd_frame::publish::{TransformRecord, flags};
use t3dd_frame::ring::FrameSlot;
use t3dd_frame::settings::{
    COPY_SATURATION_FACT, FrameCadenceSettings, FrameInterpolationSettings, FramePublishSettings,
    publish_threads,
};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_settings::{
    CpuLevel, DefaultRule, FactSet, FactValue, FactView, PublishTarget, PublishedCopies,
    SettingValue, SettingsPublisher, SettingsVersion,
};

use l2_common::facts::session_write;
use l2_common::settings::{TrialSettings, key};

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
    let mut cadence = OutputCadence::new(StageRules::default().delay, period(120.0));
    let chosen = cadence.choose(&variable, 8, period(120.0), Nanos(0));
    assert!(chosen.is_ok());
    let newest = SimClock {
        tick: TickIndex(7),
        start: SimInstant(7 * period(120.0)),
        end: SimInstant(8 * period(120.0)),
    };
    let shown = cadence.instant(Nanos(1_000), anchor(), newest, false);
    assert_eq!(shown.tau, newest.end);
    assert_eq!(shown.fraction, 1.0);
    // Forced on a display that does not allow it: refused, with its reason.
    let mut forced = inputs(120.0, InterpolationMode::FollowSim);
    forced.display.variable_range = Some((period(144.0), period(48.0)));
    let Err(error) = choose_cadence(&forced) else {
        panic!("follow_sim forced without the display's leave is refused");
    };
    assert_eq!(error.code, codes::FOLLOW_SIM_UNAVAILABLE);
    let mut cadence = OutputCadence::new(StageRules::default().delay, period(120.0));
    assert!(cadence.choose(&forced, 8, period(120.0), Nanos(0)).is_err());
    assert_eq!(cadence.choice(), None);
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
    let mut meter = DelayMeter::new(rules(256), STEP_NS);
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
    let mut meter = DelayMeter::new(rules(64), STEP_NS);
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
    let mut meter = DelayMeter::new(rules(256), STEP_NS);
    let alloc = allocation_counter::measure(|| {
        for step in 0..100_000_u64 {
            // Delays across the closed classes and the open one.
            meter.record((step * 7_919) % (6 * STEP_NS));
            if step % 2 == 0 {
                let _ = meter.image(step % 97 == 0);
            }
            // New rules, a new window among them: taken without a new ring.
            if step % 1_000 == 0 {
                meter.set_rules(rules(64 + (step % 7) as u32));
            }
        }
    });
    assert_eq!(alloc.count_total, 0);
    assert!(meter.centile().is_some());
    // The window changes at its reload only, which forgets the delays measured.
    assert_eq!(meter.rules().window_ticks, 256);
    meter.reload_window(64);
    assert_eq!((meter.rules().window_ticks, meter.measured()), (64, 0));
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
    let step = period(120.0);
    let mut cadence = OutputCadence::new(rules(16), step);
    // A display without a simple ratio: D measured.
    let chosen = cadence.choose(&inputs(144.0, InterpolationMode::Auto), 8, step, Nanos(0));
    assert_eq!(chosen.map(|choice| choice.case), Ok(CadenceCase::Measured));
    // Slots taken 1.5 ms after their steps were due: D is that delay, rounded up in its
    // class, plus the margin.
    let account = declare_account("test.frame.l4.cadence").unwrap_or_else(|_| panic!("an account"));
    let mut case = FrameBuffer::new(account, 1);
    for first in 0..16_u64 {
        let mut slot = FrameSlot::new(TrackId::from_raw(0), 4);
        slot.restart(TickIndex(first));
        let publication = slot.publication_mut();
        publication.set_real_anchor(anchor());
        case.recycle();
        case.push(TransformRecord::new(
            0,
            flags::CPU_MEMBER,
            WorldPosition::ORIGIN,
            Quat::IDENTITY,
            Vec3::ONE,
        ));
        publication.sets_mut().exchange(&mut case);
        let clock = SimClock {
            tick: TickIndex(first),
            start: SimInstant(first * step),
            end: SimInstant((first + 1) * step),
        };
        assert!(slot.close_tick(clock).is_ok());
        cadence.take_slot(&slot, Nanos(first * step + 1_500_000));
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
    let newest = SimClock {
        tick: TickIndex(15),
        start: SimInstant(15 * step),
        end: SimInstant(16 * step),
    };
    let start = Nanos(16 * step);
    let shown = cadence.instant(start, anchor(), newest, false);
    assert_eq!(shown.tau, SimInstant(start.0 - target));
    assert!(shown.fraction > 0.0 && shown.fraction < 1.0);
    // The display changes to 120 Hz: locked, the image shows the step just published, and
    // the instant passes there over the blend, without a jump.
    let locked = cadence.choose(&inputs(120.0, InterpolationMode::Auto), 8, step, start);
    assert_eq!(locked.map(|choice| choice.case), Ok(CadenceCase::Locked));
    assert_eq!(cadence.changes(), 1);
    let next = Nanos(start.0 + step);
    let newer = SimClock {
        tick: TickIndex(16),
        start: SimInstant(16 * step),
        end: SimInstant(17 * step),
    };
    let blended = cadence.instant(next, anchor(), newer, false);
    assert!(
        blended.tau < newer.end,
        "the blend starts from the former rule"
    );
    assert!(blended.tau.0 > shown.tau.0, "and moves on");
    let after = Nanos(start.0 + 9 * step);
    let newest = SimClock {
        tick: TickIndex(24),
        start: SimInstant(24 * step),
        end: SimInstant(25 * step),
    };
    assert_eq!(
        cadence.instant(after, anchor(), newest, false).tau,
        newest.end
    );
}

/// The clock of step `tick` at 120 steps a second.
fn step_clock(tick: u64) -> SimClock {
    SimClock {
        tick: TickIndex(tick),
        start: SimInstant(tick * STEP_NS),
        end: SimInstant((tick + 1) * STEP_NS),
    }
}

#[test]
fn each_step_keeps_the_anchor_of_its_lot() {
    let mut slot = FrameSlot::new(TrackId::from_raw(0), 4);
    slot.restart(TickIndex(0));
    // A lot of one step under one anchor; a second lot adds its step under another.
    let first = anchor();
    let second = RealAnchor {
        real: Nanos(5_000_000),
        ..anchor()
    };
    slot.publication_mut().set_real_anchor(first);
    assert!(slot.close_tick(step_clock(0)).is_ok());
    slot.publication_mut().set_real_anchor(second);
    assert!(slot.close_tick(step_clock(1)).is_ok());
    let anchors: Vec<_> = slot.steps().map(|step| step.real).collect();
    assert_eq!(anchors, [Some(first), Some(second)]);
    // Taken again for a new lot, a slot has no anchor until the conductor gives one: its
    // steps measure nothing.
    slot.restart(TickIndex(2));
    assert_eq!(slot.publication().real_anchor(), None);
    assert!(slot.close_tick(step_clock(2)).is_ok());
    let mut cadence = OutputCadence::new(rules(16), STEP_NS);
    cadence.take_slot(&slot, Nanos(30_000_000));
    assert_eq!(cadence.meter().measured(), 0);
}

#[test]
fn cadence_allocates_nothing_once_warm() {
    let mut cadence = OutputCadence::new(rules(256), STEP_NS);
    let mut slot = FrameSlot::new(TrackId::from_raw(0), 4);
    let displays = [
        inputs(120.0, InterpolationMode::Auto),
        inputs(144.0, InterpolationMode::Auto),
    ];
    let mut tick = 0_u64;
    let alloc = allocation_counter::measure(|| {
        for image in 0..1_000_u64 {
            slot.restart(TickIndex(tick));
            slot.publication_mut().set_real_anchor(anchor());
            for _ in 0..2 {
                assert!(slot.close_tick(step_clock(tick)).is_ok());
                tick += 1;
            }
            let start = Nanos(tick * STEP_NS + 1_000_000);
            cadence.take_slot(&slot, start);
            // The display changes now and then: a new case and its blend.
            let display = &displays[usize::from(image % 100 == 0)];
            assert!(choose_cadence(display).is_ok());
            assert!(cadence.choose(display, 8, STEP_NS, start).is_ok());
            let shown = cadence.instant(start, anchor(), step_clock(tick - 1), image % 7 == 0);
            assert!(shown.fraction >= 0.0);
        }
    });
    assert_eq!(alloc.count_total, 0);
    assert!(cadence.changes() > 0);
}

/// The levels of a machine whose fastest has `fast` units available.
fn levels(fast: u32) -> FactValue {
    let level = |name: &str, available| CpuLevel {
        name: t3dd_base::NameKey::new(name).unwrap_or_else(|_| panic!("a level name")),
        available,
        max: available,
        l1d_bytes: 65_536,
        l2_bytes: 4_194_304,
        cores_per_l2: 4,
    };
    FactValue::Levels(vec![level("fast", fast), level("slow", 4)].into_boxed_slice())
}

#[test]
fn publish_threads_default_read_at_start() {
    let setting = &FramePublishSettings::DECL.settings[FramePublishSettings::THREADS.field.index()];
    let DefaultRule::Derived { rule, reads } = setting.default else {
        panic!("frame.publish.threads is derived from the facts");
    };
    assert!(reads.contains(&COPY_SATURATION_FACT));
    // The saturation measured: it bounds the threads.
    let measured = FactSet::new()
        .with(COPY_SATURATION_FACT, FactValue::Unsigned(5))
        .with("cpu.levels", levels(8));
    assert_eq!(
        rule(&FactView::of_facts(&measured, reads)),
        SettingValue::Unsigned(5)
    );
    // Absent, until it is measured: the units of the fastest level.
    let unmeasured = FactSet::new().with("cpu.levels", levels(8));
    assert_eq!(
        rule(&FactView::of_facts(&unmeasured, reads)),
        SettingValue::Unsigned(8)
    );
    // Both bounded by the frame workers, never all of them by principle when the bound is
    // lower; at least one on a machine that says nothing.
    assert_eq!(publish_threads(Some(6), Some(9), Some(8)), 6);
    assert_eq!(publish_threads(Some(6), None, Some(4)), 4);
    assert_eq!(publish_threads(Some(12), Some(5), Some(8)), 5);
    assert_eq!(publish_threads(None, None, None), 1);
}

/// The copies of the stage `name` at the start of an image, once the buffer `version` holds for
/// it, if any, is applied: whether it held one.
fn image_start(copies: &mut PublishedCopies, version: &mut SettingsVersion, name: &str) -> bool {
    copies.clear_changed();
    let Some(mut delta) = version.take_delta(PublishTarget::Output(key(name))) else {
        return false;
    };
    copies.apply_delta(&mut delta);
    true
}

/// The version the file of the project holding `values` makes: a file swapped in whole.
fn project(registry: &mut TrialSettings, values: &[(&str, SettingValue)]) -> SettingsVersion {
    let written = registry.apply_with(|index, made| {
        let values = values.iter().map(|(name, value)| (*name, value.clone()));
        commands::project_writes(index, values, made)
    });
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
    // A write without an address, in the file of the project: a version for each stage, read
    // at its next image.
    let quantile = (
        "frame.interpolation.delay_quantile_permille",
        SettingValue::Unsigned(900),
    );
    let mut every = project(&mut registry, &[quantile]);
    for (name, copies) in [("wall", &mut wall), ("hall", &mut hall)] {
        assert!(image_start(copies, &mut every, name), "{name}");
        let read = rules
            .read_changed(copies)
            .map(|rules| rules.delay.quantile_permille);
        assert_eq!(read, Some(900), "{name}");
    }
    // A write to one stage, in the session: only its rules change.
    let latest = SettingValue::Choice(InterpolationMode::Latest as u16);
    let written =
        registry.apply_with(|_, _| session_write("frame.interpolation.mode@output:wall", latest));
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
