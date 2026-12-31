//! The suite every producer of input that has a thread of its own plays
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/023-presentation-la-latence-mesuree-marqueurs-er.md` §3.20): gilrs, the raw input, the kit of a console; those of
//! the main thread are tried by the suites of their paths. Behind the option
//! `conformance`, turned on by the tests of a realisation only: never in a shipped game.
//!
//! The realisation gives a fresh producer and a way to make its device act
//! (`ProducerHarness`); the suite runs the producer on a dedicated thread of the scheduler,
//! as the module does, and checks, from the
//! ring and the board only: a device attached is in the table, on this producer; each press
//! and release comes in its order, and the slot holds what the records say; when the focus of
//! the process falls (the suite drops it through the ring of the window, the one writer of
//! its bit), the producer releases what it held and rests its axes, and while it is down, no
//! press, axis nor motion is written and a release is; a ring that fills never
//! makes the producer wait, its overflow is counted, and the next boundary leaves no key
//! down; a device detached releases what it held, then frees its slot; the producer returns
//! when the scheduler asks its thread to stop. No check depends on a delay: the suite waits
//! for counts, never for a time, and gives up after the patience of the trial, a number of
//! looks, with a failure that names what it waited for.

use core::num::{NonZeroU16, NonZeroU32, NonZeroUsize};
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;
use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec, Scheduler};

use crate::board::{AxisSnapshot, BoardShape, MotionSum};
use crate::devices::DeviceState;
use crate::producer::{InputProducer, LentRing, ProducerKind};
use crate::record::{InputKind, InputRecord, RecordFlags};
use crate::ring::{
    FocusRules, InputRings, InputShared, ProducerRing, RingSizes, StampRules, as_count,
};
use crate::settings::Background;

/// What the suite asks the device of a realisation to do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HarnessStep {
    /// The device arrives: the producer attaches it.
    Attach,
    /// A button or a key of the device is pressed.
    Press(u16),
    /// A button or a key of the device is released.
    Release(u16),
    /// An absolute axis of the device takes a value.
    Axis(u16, f32),
    /// The device moves, relatively.
    Motion([f64; PAIR_PARTS]),
    /// The device leaves: the producer detaches it.
    Detach,
}

/// A realisation under trial.
pub trait ProducerHarness {
    /// A fresh producer, for one trial.
    fn producer(&mut self) -> Box<dyn InputProducer>;
    /// Makes the device of the trial do `step`; the running producer sees it on its thread.
    fn play(&mut self, step: HarnessStep);
    /// The steps the running producer has taken in and written, from the first played: the
    /// suite reads it to know the producer is done with them, never a delay.
    fn taken(&self) -> u64;
}

/// How the suite runs a realisation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConformanceSetup {
    /// The producer the realisation is: its ring.
    pub producer: ProducerKind,
    /// The records of its ring: the overflow check presses more keys than it holds.
    pub ring_records: NonZeroUsize,
    /// The places of the fingers of its ring.
    pub touch_points: NonZeroU16,

    /// The board of the trial.
    pub shape: BoardShape,
    /// The looks the suite gives the producer to take the steps played, or to return at its
    /// stop, before it fails: a number, never a time.
    pub patience: NonZeroU32,
}

/// The first check a realisation failed, and what was seen.
#[derive(Clone, PartialEq, Debug)]
pub struct ConformanceFailure {
    /// What the suite checked.
    pub check: &'static str,
    /// What it saw.
    pub seen: String,
}

/// What a realisation passed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ConformanceReport {
    /// The records the suite read.
    pub records: u32,
    /// The records the producer could not push, counted.
    pub overflowed: u64,
    /// The synthetic fronts the boundary wrote after the overflow.
    pub resynchronised: u32,
}

/// A failure of `check`, with what was seen.
fn failed(check: &'static str, seen: impl core::fmt::Debug) -> ConformanceFailure {
    ConformanceFailure {
        check,
        seen: format!("{seen:?}"),
    }
}

/// Plays the suite on the realisation of `harness`: a producer on a thread of its own. The
/// producers that write on the main thread, the window's and GameController's, keep the focus
/// in a variable of that thread and have none: each is tried by the suite of its path.
///
/// # Errors
///
/// The first check the realisation fails.
pub fn check_producer(
    harness: &mut dyn ProducerHarness,
    setup: ConformanceSetup,
    scheduler: &Scheduler,
) -> Result<ConformanceReport, ConformanceFailure> {
    if matches!(
        setup.producer,
        ProducerKind::Window | ProducerKind::GameController
    ) {
        return Err(failed(
            "the producer runs on a thread of its own, not the main thread",
            setup.producer,
        ));
    }
    let sizes = RingSizes {
        records: setup.ring_records,
        touch_points: setup.touch_points,
    };
    // Any time of the system not later than its receipt is taken: the suite checks the order
    // and the content of the records, never how a realisation dates them.
    let shared = Arc::new(InputShared::new(
        setup.shape,
        StampRules::new(true, u32::MAX),
        FocusRules {
            release: true,
            background: Background::Ignore,
        },
        sizes,
        platform_producers(setup.producer),
    ));
    // The codes of the board the trial plays, cut to the format, and the ring it fills.
    let codes = usize::from(shared.board.shape().button_codes.get());
    let records = setup.ring_records.get();
    if records <= KEPT_AT_DETACH || codes < records + KEPT_AT_DETACH {
        return Err(failed(
            "the setup fits the trial: a ring of more records than the keys kept at the detach, and a code for each key pressed past the ring",
            (records, codes),
        ));
    }
    let mut rings = InputRings::new(Arc::clone(&shared), sizes);
    let ring = rings
        .open_producer(setup.producer)
        .ok_or_else(|| failed("the ring of the producer opens", setup.producer))?;
    // The ring of the window, the one writer of the bit of the focus of the process.
    let mut focus = rings
        .open_producer(ProducerKind::Window)
        .ok_or_else(|| failed("the ring of the window opens", ProducerKind::Window))?;
    let spec = DedicatedSpec {
        name: "t3dd-input-trial",
        role: DedicatedRole::Peripheral { clock: false },
        class: None,
        waited: false,
        stack_bytes: None,
        occupancy: CoreOccupancy::Sleeping,
    };
    // The ring lent to the life of the thread, as the module lends it.
    let lent = LentRing::new(ring);
    let thread = scheduler
        .spawn_dedicated(spec, lent.body(harness.producer()))
        .map_err(|error| {
            failed(
                "the producer starts on a dedicated thread of the scheduler",
                error,
            )
        })?;
    let mut report = ConformanceReport::default();
    let outcome = trial(harness, &shared, &mut rings, &mut focus, setup, &mut report);
    thread.request_stop();
    let returned = look(setup.patience, || thread.is_finished());
    outcome?;
    if !returned {
        return Err(failed(
            "the producer returns at its stop",
            "still running past the patience",
        ));
    }
    Ok(report)
}

/// The producers of the kit of a console the trial of `producer` reserves counts for: those up
/// to it, when it is one of them.
fn platform_producers(producer: ProducerKind) -> usize {
    match producer {
        ProducerKind::Platform(n) => usize::from(n) + 1,
        _ => 0,
    }
}

/// Looks at `done` up to `patience` times, giving the processor away between two looks;
/// whether it came.
fn look(patience: NonZeroU32, mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..patience.get() {
        if done() {
            return true;
        }
        std::thread::yield_now();
    }
    done()
}

/// Fixed (structure): the keys pressed past the capacity of the ring, and still held when the
/// device leaves: more than one, so that an overflow loses several records and a detach
/// releases several keys.
const KEPT_AT_DETACH: usize = 2;

/// Fixed (structure): a value of an axis away from its rest, for the trial of the focus.
const AXIS_AWAY: f32 = 0.5;

/// The checks, the producer running.
fn trial(
    harness: &mut dyn ProducerHarness,
    shared: &InputShared,
    rings: &mut InputRings,
    focus: &mut ProducerRing,
    setup: ConformanceSetup,
    report: &mut ConformanceReport,
) -> Result<(), ConformanceFailure> {
    let mut seen: Vec<InputRecord> = Vec::new();
    let mut played = 0;
    // Attach.
    play(harness, &mut played, HarnessStep::Attach);
    let mut written = 1;
    settle(harness, shared, setup, played, written)?;
    drain_into(rings, &mut seen, report);
    let attach = seen
        .first()
        .filter(|record| record.kind == InputKind::Attach)
        .copied()
        .ok_or_else(|| failed("an attach record comes first", &seen))?;
    let slot = crate::devices::AttachedDevice::slot_of_compact(attach.device);
    let view = shared
        .devices
        .view_slot(slot)
        .ok_or_else(|| failed("the device attached is in the table", slot))?;
    if view.state != DeviceState::Attached || view.description.producer != setup.producer {
        return Err(failed("the device is attached, on this producer", view));
    }
    // A press and a release, in their order.
    let codes = button_codes(shared.board.shape());
    press_and_release(harness, shared, setup, &mut played, &mut written, codes[0])?;
    drain_into(rings, &mut seen, report);
    let fronts = fronts_of(&seen);
    if fronts != [(codes[0], Some(true)), (codes[0], Some(false))] {
        return Err(failed("a press then a release, in their order", fronts));
    }
    // The focus of the process falls, with `input.background = ignore`, two keys held and an
    // axis away from rest: at the first step it takes after, the producer releases the keys
    // and rests the axis; while the focus is down, no press, axis nor motion is written, a
    // release always is; then presses are written again.
    let held = [codes[0], codes[1]];
    for code in held {
        play(harness, &mut played, HarnessStep::Press(code));
        written += 1;
    }
    play(harness, &mut played, HarnessStep::Axis(0, AXIS_AWAY));
    written += 1;
    settle(harness, shared, setup, played, written)?;
    drain_into(rings, &mut seen, report);
    if focus.set_process_focus(false) {
        return Err(failed("a loss of focus stops the presses", setup.producer));
    }
    play(harness, &mut played, HarnessStep::Press(codes[2]));
    written += as_count(held.len());
    // What was written is read before it is counted: a press written is named.
    taken(harness, setup, played)?;
    drain_into(rings, &mut seen, report);
    if seen.iter().any(|record| record.pressed() != Some(false)) {
        return Err(failed(
            "a press while the process has not the focus is not written, a release is",
            fronts_of(&seen),
        ));
    }
    let released: Vec<(u16, bool)> = seen
        .iter()
        .map(|record| (record.code, record.flags.contains(RecordFlags::SYNTHETIC)))
        .collect();
    let mut axes = AxisSnapshot::new(shared.board.shape().axes);
    shared.board.read_axes(slot, &mut axes, 0);
    let still_held = codes
        .iter()
        .filter(|code| shared.board.is_held(slot, **code))
        .count();
    if released != held.map(|code| (code, true)) || still_held != 0 || axes.values()[0] != 0.0 {
        return Err(failed(
            "the producer releases what it held and rests its axes when the focus falls",
            (released, still_held, axes.values()[0]),
        ));
    }
    settle(harness, shared, setup, played, written)?;
    let moved = shared.board.motion_sum(slot, MotionSum::RelativeX);
    play(harness, &mut played, HarnessStep::Axis(0, AXIS_AWAY));
    play(harness, &mut played, HarnessStep::Motion([1.0, 0.0]));
    play(harness, &mut played, HarnessStep::Release(codes[0]));
    written += 1;
    taken(harness, setup, played)?;
    drain_into(rings, &mut seen, report);
    shared.board.read_axes(slot, &mut axes, 0);
    let unmoved = shared.board.motion_sum(slot, MotionSum::RelativeX) == moved;
    // The release is written, and dropped by the boundary as changing nothing.
    if !seen.is_empty() || axes.values()[0] != 0.0 || !unmoved {
        return Err(failed(
            "an axis or a motion while the process has not the focus is not written",
            (fronts_of(&seen), axes.values()[0], unmoved),
        ));
    }
    settle(harness, shared, setup, played, written)?;
    focus.set_process_focus(true);
    press_and_release(harness, shared, setup, &mut played, &mut written, codes[1])?;
    drain_into(rings, &mut seen, report);
    let fronts = fronts_of(&seen);
    if fronts != [(codes[1], Some(true)), (codes[1], Some(false))] {
        return Err(failed(
            "presses are written again once the focus comes back",
            fronts,
        ));
    }
    // A ring that fills: the producer never waits, the overflow is counted, the next
    // boundary leaves the keys as the board holds them.
    let capacity = setup.ring_records.get();
    let presses = capacity + KEPT_AT_DETACH;
    for code in codes.iter().copied().take(presses) {
        play(harness, &mut played, HarnessStep::Press(code));
    }
    written += as_count(presses);
    settle(harness, shared, setup, played, written)?;
    let status = shared.producer_status(setup.producer);
    if status.overflowed == 0 {
        return Err(failed("a full ring counts what did not fit", status));
    }
    report.overflowed = status.overflowed;
    drain_into(rings, &mut seen, report);
    for code in codes.iter().copied().take(presses) {
        if !shared.board.is_held(slot, code) {
            return Err(failed("every key pressed is held on the board", code));
        }
        // Read from its ring, or written by the resynchronisation in the place of a lost one.
        if !seen
            .iter()
            .any(|record| record.code == code && record.pressed() == Some(true))
        {
            return Err(failed(
                "the boundary hands over every press, the ones that did not fit included",
                code,
            ));
        }
    }
    // Release all keys but two, a ring's worth at a time; then detach: a release for each
    // key still held, then the detach record; the boundary frees the slot.
    let (to_release, kept) = codes[..presses].split_at(presses - KEPT_AT_DETACH);
    for chunk in to_release.chunks(capacity) {
        for code in chunk {
            play(harness, &mut played, HarnessStep::Release(*code));
        }
        written += as_count(chunk.len());
        settle(harness, shared, setup, played, written)?;
        drain_into(rings, &mut seen, report);
    }
    play(harness, &mut played, HarnessStep::Detach);
    written += as_count(kept.len()) + 1;
    settle(harness, shared, setup, played, written)?;
    drain_into(rings, &mut seen, report);
    let held_after = codes
        .iter()
        .filter(|code| shared.board.is_held(slot, **code))
        .count();
    let released: Vec<u16> = seen
        .iter()
        .filter(|record| record.pressed() == Some(false))
        .map(|record| record.code)
        .collect();
    if held_after != 0
        || released != kept
        || seen.last().map(|record| record.kind) != Some(InputKind::Detach)
    {
        return Err(failed(
            "a detach releases every key held, then ends with its record",
            (held_after, released, seen.last().copied()),
        ));
    }
    if shared.devices.view_slot(slot).is_some() {
        return Err(failed(
            "the boundary frees the slot of a device detached",
            slot,
        ));
    }
    Ok(())
}

/// The code and the front of each record of `seen`.
fn fronts_of(seen: &[InputRecord]) -> Vec<(u16, Option<bool>)> {
    seen.iter()
        .map(|record| (record.code, record.pressed()))
        .collect()
}

/// The codes the trial presses: distinct, within the board.
fn button_codes(shape: BoardShape) -> Vec<u16> {
    (0..shape.button_codes.get()).collect()
}

/// Replaces what `seen` holds with every due record.
fn drain_into(rings: &mut InputRings, seen: &mut Vec<InputRecord>, report: &mut ConformanceReport) {
    seen.clear();
    let drained = rings.drain(Nanos(u64::MAX), &mut |record| seen.push(*record));
    report.records += drained.records;
    report.resynchronised += drained.resynchronised;
}

/// Plays `step` and counts it.
fn play(harness: &mut dyn ProducerHarness, played: &mut u64, step: HarnessStep) {
    harness.play(step);
    *played += 1;
}

/// Plays a press then a release of `code`, each counted in `played` and `written`, then
/// settles on them.
fn press_and_release(
    harness: &mut dyn ProducerHarness,
    shared: &InputShared,
    setup: ConformanceSetup,
    played: &mut u64,
    written: &mut u64,
    code: u16,
) -> Result<(), ConformanceFailure> {
    play(harness, played, HarnessStep::Press(code));
    *written += 1;
    play(harness, played, HarnessStep::Release(code));
    *written += 1;
    settle(harness, shared, setup, *played, *written)
}

/// Waits until the producer has taken the `played` steps in, then checks that it wrote or
/// counted `written` records: a producer that loses a record without counting it, or never
/// takes a step, fails here; it never makes the suite wait without end.
fn settle(
    harness: &dyn ProducerHarness,
    shared: &InputShared,
    setup: ConformanceSetup,
    played: u64,
    written: u64,
) -> Result<(), ConformanceFailure> {
    taken(harness, setup, played)?;
    let status = shared.producer_status(setup.producer);
    if status.pushed + status.overflowed == written {
        Ok(())
    } else {
        Err(failed(
            "every record of a step taken is pushed or counted",
            (written, status),
        ))
    }
}

/// Waits until the producer has taken the `played` steps in, at most the patience of the
/// trial.
fn taken(
    harness: &dyn ProducerHarness,
    setup: ConformanceSetup,
    played: u64,
) -> Result<(), ConformanceFailure> {
    if look(setup.patience, || harness.taken() >= played) {
        Ok(())
    } else {
        Err(failed(
            "the producer takes every step played",
            (played, harness.taken()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use core::num::{NonZeroU16, NonZeroU32, NonZeroUsize};
    use core::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use t3dd_base::test_support::Outcome;

    use t3dd_base::Nanos;
    use t3dd_collections::{BoundedQueue, intern};
    use t3dd_tasks::DedicatedContext;

    use super::{ConformanceSetup, HarnessStep, ProducerHarness, check_producer};
    use crate::board::BoardShape;
    use crate::devices::{AttachedDevice, DeviceKind, InputPath};
    use crate::producer::{InputProducer, ProducerKind};
    use crate::record::{InputKind, NO_WINDOW};
    use crate::ring::{EventTime, ProducerRing};
    use crate::test_support::threads_only_scheduler;

    /// A fault a producer of trial is made with.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Fault {
        /// None: the producer keeps every rule.
        None,
        /// The release is written as a press.
        SwapRelease,
        /// Presses are written while the process has not the focus.
        IgnoreFocus,
        /// Axes and motions, never a press, are written while the process has not the focus.
        MovesWithoutFocus,
        /// Nothing is released when the focus falls.
        KeepHeld,
    }

    /// A producer of trial: it plays the steps of its queue, as a device would.
    struct StepProducer {
        steps: Arc<BoundedQueue<HarnessStep>>,
        taken: Arc<AtomicU64>,
        device: Option<AttachedDevice>,
        clock: u64,
        focused: bool,
        fault: Fault,
    }

    impl InputProducer for StepProducer {
        fn run(&mut self, out: &mut ProducerRing, stop: &DedicatedContext) {
            while !stop.should_stop() {
                let Some(step) = self.steps.pop() else {
                    std::thread::yield_now();
                    continue;
                };
                self.clock += 1;
                let time = EventTime::received(Nanos(self.clock));
                // The word read at each step: when it falls, a loss of focus, once.
                let accepts = out.accepts_presses();
                if self.focused && !accepts && self.fault != Fault::KeepHeld {
                    out.focus_lost(NO_WINDOW, time);
                }
                self.focused = accepts;
                let writes = accepts || self.fault == Fault::IgnoreFocus;
                let moves = writes || self.fault == Fault::MovesWithoutFocus;
                match (step, self.device) {
                    (HarnessStep::Attach, _) => {
                        let Ok(name) = intern("trial pad") else {
                            return;
                        };
                        self.device = out
                            .attach(DeviceKind::Gamepad, InputPath::Gilrs, name, NO_WINDOW, time)
                            .ok();
                    }
                    (HarnessStep::Press(code), Some(device)) if writes => {
                        out.front(device, NO_WINDOW, InputKind::Button, code, true, time);
                    }
                    (HarnessStep::Axis(axis, value), Some(device)) if moves => {
                        out.axis(device, NO_WINDOW, axis, value, time);
                    }
                    (HarnessStep::Motion(delta), Some(device)) if moves => {
                        out.motion(device, NO_WINDOW, InputKind::Relative, delta, time);
                    }
                    (HarnessStep::Release(code), Some(device)) => {
                        let down = self.fault == Fault::SwapRelease;
                        out.front(device, NO_WINDOW, InputKind::Button, code, down, time);
                    }
                    (HarnessStep::Detach, Some(device)) => {
                        out.detach(device, InputKind::Button, time);
                    }
                    _ => {}
                }
                self.taken.fetch_add(1, Ordering::Release);
            }
        }
    }

    struct StepHarness {
        steps: Arc<BoundedQueue<HarnessStep>>,
        taken: Arc<AtomicU64>,
        fault: Fault,
    }

    impl ProducerHarness for StepHarness {
        fn producer(&mut self) -> Box<dyn InputProducer> {
            Box::new(StepProducer {
                steps: Arc::clone(&self.steps),
                taken: Arc::clone(&self.taken),
                device: None,
                clock: 0,
                focused: true,
                fault: self.fault,
            })
        }

        fn play(&mut self, step: HarnessStep) {
            let mut step = step;
            while let Err(back) = self.steps.push(step) {
                step = back;
                std::thread::yield_now();
            }
        }

        fn taken(&self) -> u64 {
            self.taken.load(Ordering::Acquire)
        }
    }

    fn setup() -> Outcome<ConformanceSetup> {
        Ok(ConformanceSetup {
            producer: ProducerKind::Pads,
            ring_records: NonZeroUsize::new(8).ok_or("records")?,
            touch_points: NonZeroU16::new(2).ok_or("places")?,
            shape: BoardShape {
                slots: NonZeroU16::new(2).ok_or("slots")?,
                button_codes: NonZeroU16::new(64).ok_or("codes")?,
                axes: NonZeroU16::new(4).ok_or("axes")?,
            },
            patience: NonZeroU32::new(10_000_000).ok_or("patience")?,
        })
    }

    fn harness(fault: Fault) -> Outcome<StepHarness> {
        Ok(StepHarness {
            steps: Arc::new(BoundedQueue::new(NonZeroUsize::new(64).ok_or("steps")?)),
            taken: Arc::new(AtomicU64::new(0)),
            fault,
        })
    }

    #[test]
    fn input_conformance() -> Outcome {
        let scheduler = threads_only_scheduler()?;
        let report = check_producer(&mut harness(Fault::None)?, setup()?, &scheduler)
            .map_err(|failure| format!("{failure:?}"))?;
        assert!(report.overflowed > 0);
        assert!(report.records > 0);
        // A realisation at fault is told which check it failed.
        let failure = check_producer(&mut harness(Fault::SwapRelease)?, setup()?, &scheduler)
            .err()
            .ok_or("a release written as a press passes")?;
        assert_eq!(failure.check, "a press then a release, in their order");
        // A setup the trial cannot play is refused, by name.
        let mut wide = setup()?;
        wide.ring_records = NonZeroUsize::new(1_000).ok_or("records")?;
        let failure = check_producer(&mut harness(Fault::None)?, wide, &scheduler)
            .err()
            .ok_or("a ring past the codes of the board passes")?;
        assert_eq!(
            failure.check,
            "the setup fits the trial: a ring of more records than the keys kept at the detach, and a code for each key pressed past the ring"
        );
        Ok(())
    }

    #[test]
    fn conformance_refuses_main_thread_producers() -> Outcome {
        let scheduler = threads_only_scheduler()?;
        // The producers of the main thread have no thread of their own: refused, by name.
        for producer in [ProducerKind::Window, ProducerKind::GameController] {
            let main = ConformanceSetup {
                producer,
                ..setup()?
            };
            let failure = check_producer(&mut harness(Fault::None)?, main, &scheduler)
                .err()
                .ok_or("a producer of the main thread passes")?;
            assert_eq!(
                failure.check,
                "the producer runs on a thread of its own, not the main thread"
            );
        }
        Ok(())
    }

    #[test]
    fn platform_producer_plugs_in_without_engine_change() -> Outcome {
        let scheduler = threads_only_scheduler()?;
        // The first producer of the kit of a console plays the same suite, through the same
        // ring and the same boundary: its devices carry its number.
        let platform = ConformanceSetup {
            producer: ProducerKind::platform(0).ok_or("the first producer of a kit")?,
            ..setup()?
        };
        let report = check_producer(&mut harness(Fault::None)?, platform, &scheduler)
            .map_err(|failure| format!("{failure:?}"))?;
        assert!(report.records > 0);
        // The number of a producer holds in a byte: past it, no producer.
        assert_eq!(
            ProducerKind::platform(crate::producer::PLATFORM_PRODUCERS_MOST),
            None
        );
        let last = ProducerKind::platform(crate::producer::PLATFORM_PRODUCERS_MOST - 1)
            .ok_or("the last producer of a kit")?;
        assert_eq!(ProducerKind::from_number(last.number()), last);
        Ok(())
    }

    #[test]
    fn producer_releases_when_focus_falls() -> Outcome {
        let scheduler = threads_only_scheduler()?;
        // The producer that keeps the rule passes `input_conformance`; one that keeps its
        // keys held and its axes away when the focus falls is caught, by name.
        let failure = check_producer(&mut harness(Fault::KeepHeld)?, setup()?, &scheduler)
            .err()
            .ok_or("a producer that releases nothing when the focus falls passes")?;
        assert_eq!(
            failure.check,
            "the producer releases what it held and rests its axes when the focus falls"
        );
        Ok(())
    }

    #[test]
    fn background_presses_dropped_releases_kept() -> Outcome {
        let scheduler = threads_only_scheduler()?;
        // The producer that keeps the rule passes `input_conformance`; one that writes a
        // press while the process has not the focus is caught, by name.
        let failure = check_producer(&mut harness(Fault::IgnoreFocus)?, setup()?, &scheduler)
            .err()
            .ok_or("a press written without the focus passes")?;
        assert_eq!(
            failure.check,
            "a press while the process has not the focus is not written, a release is"
        );
        Ok(())
    }

    #[test]
    fn background_axes_and_motions_dropped() -> Outcome {
        let scheduler = threads_only_scheduler()?;
        // The producer that keeps the rule passes `input_conformance`; one that drops the
        // presses but writes an axis or a motion while the process has not the focus is
        // caught, by name.
        let failure = check_producer(
            &mut harness(Fault::MovesWithoutFocus)?,
            setup()?,
            &scheduler,
        )
        .err()
        .ok_or("an axis or a motion written without the focus passes")?;
        assert_eq!(
            failure.check,
            "an axis or a motion while the process has not the focus is not written"
        );
        Ok(())
    }
}
