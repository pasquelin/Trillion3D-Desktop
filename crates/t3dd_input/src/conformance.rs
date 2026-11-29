//! The suite every producer of input plays (`docs/design/presentation.md` §3.20): the window
//! system's, gilrs, the raw input, GameController, the kit of a console. Behind the option
//! `conformance`, turned on by the tests of a realisation only: never in a shipped game.
//!
//! The realisation gives a fresh producer and a way to make its device act
//! (`ProducerHarness`); the suite runs the producer on a dedicated thread of the scheduler,
//! as the module does, and checks, from the
//! ring and the board only: a device attached is in the table, on this producer; each press
//! and release comes in its order, and the slot holds what the records say; a ring that
//! fills never makes the producer wait, its overflow is counted, and the next boundary
//! leaves no key down; a device detached releases what it held, then frees its slot; the
//! producer returns when the scheduler asks its thread to stop. No check depends on a delay: the suite
//! waits for counts, never for a time, and gives up after the patience of the trial, a
//! number of looks, with a failure that names what it waited for.

use core::num::{NonZeroU16, NonZeroU32, NonZeroUsize};
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_tasks::{CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, Scheduler};

use crate::board::BoardShape;
use crate::devices::DeviceState;
use crate::producer::{InputProducer, ProducerKind};
use crate::record::{InputKind, InputRecord};
use crate::ring::{FocusRules, InputRings, InputShared, RingSizes, StampRules};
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

/// Plays the suite on the realisation of `harness`.
///
/// # Errors
///
/// The first check the realisation fails.
pub fn check_producer(
    harness: &mut dyn ProducerHarness,
    setup: ConformanceSetup,
    scheduler: &Scheduler,
) -> Result<ConformanceReport, ConformanceFailure> {
    let sizes = RingSizes {
        records: setup.ring_records,
        touch_points: setup.touch_points,
    };
    let shared = Arc::new(InputShared::new(
        setup.shape,
        StampRules::new(true, u32::MAX),
        FocusRules {
            release: true,
            background: Background::Ignore,
        },
        sizes,
    ));
    let mut rings = InputRings::new(Arc::clone(&shared), sizes);
    let mut ring = rings
        .open_producer(setup.producer)
        .ok_or_else(|| failed("the ring of the producer opens", setup.producer))?;
    let mut producer = harness.producer();
    let spec = DedicatedSpec {
        name: "t3dd-input-trial",
        role: DedicatedRole::Peripheral { clock: false },
        class: None,
        stack_bytes: None,
        occupancy: CoreOccupancy::Sleeping,
    };
    let thread = scheduler
        .spawn_dedicated(
            spec,
            Box::new(move |context: &DedicatedContext| {
                producer.run(&mut ring, context);
            }),
        )
        .map_err(|error| {
            failed(
                "the producer starts on a dedicated thread of the scheduler",
                error,
            )
        })?;
    let mut report = ConformanceReport::default();
    let outcome = trial(harness, &shared, &mut rings, setup, &mut report);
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

/// A count of records as the counters keep it.
fn count(records: usize) -> u64 {
    u64::try_from(records).unwrap_or(u64::MAX)
}

/// The checks, the producer running.
fn trial(
    harness: &mut dyn ProducerHarness,
    shared: &InputShared,
    rings: &mut InputRings,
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
        .iter()
        .find(|record| record.kind == InputKind::Attach)
        .copied()
        .ok_or_else(|| failed("an attach record comes first", &seen))?;
    let slot = crate::devices::InputDeviceId::slot_of_compact(attach.device);
    let view = shared
        .devices
        .view_slot(slot)
        .ok_or_else(|| failed("the device attached is in the table", slot))?;
    if view.state != DeviceState::Attached || view.description.producer != setup.producer {
        return Err(failed("the device is attached, on this producer", view));
    }
    // A press and a release, in their order.
    let codes = button_codes(setup.shape);
    play(harness, &mut played, HarnessStep::Press(codes[0]));
    written += 1;
    play(harness, &mut played, HarnessStep::Release(codes[0]));
    written += 1;
    settle(harness, shared, setup, played, written)?;
    seen.clear();
    drain_into(rings, &mut seen, report);
    let fronts: Vec<(u16, Option<bool>)> = seen
        .iter()
        .map(|record| (record.code, record.pressed()))
        .collect();
    if fronts != [(codes[0], Some(true)), (codes[0], Some(false))] {
        return Err(failed("a press then a release, in their order", fronts));
    }
    // A ring that fills: the producer never waits, the overflow is counted, the next
    // boundary leaves the keys as the board holds them.
    let capacity = setup.ring_records.get();
    let presses = capacity + KEPT_AT_DETACH;
    for code in codes.iter().copied().cycle().take(presses) {
        play(harness, &mut played, HarnessStep::Press(code));
    }
    written += count(presses);
    settle(harness, shared, setup, played, written)?;
    let status = shared.producer_status(setup.producer);
    if status.overflowed == 0 {
        return Err(failed("a full ring counts what did not fit", status));
    }
    report.overflowed = status.overflowed;
    seen.clear();
    drain_into(rings, &mut seen, report);
    for code in codes.iter().copied().take(presses) {
        if !shared.board.is_held(slot, code) {
            return Err(failed("every key pressed is held on the board", code));
        }
    }
    // Release all keys but two, a ring's worth at a time; then detach: a release for each
    // key still held, then the detach record; the boundary frees the slot.
    let (to_release, kept) = codes[..presses].split_at(presses - KEPT_AT_DETACH);

    for chunk in to_release.chunks(capacity) {
        for code in chunk {
            play(harness, &mut played, HarnessStep::Release(*code));
        }
        written += count(chunk.len());
        settle(harness, shared, setup, played, written)?;
        drain_into(rings, &mut seen, report);
    }
    play(harness, &mut played, HarnessStep::Detach);
    written += count(kept.len()) + 1;
    settle(harness, shared, setup, played, written)?;
    seen.clear();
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

/// The codes the trial presses: distinct, within the board.
fn button_codes(shape: BoardShape) -> Vec<u16> {
    (0..shape.button_codes.get()).collect()
}

/// Hands every due record over into `seen`.
fn drain_into(rings: &mut InputRings, seen: &mut Vec<InputRecord>, report: &mut ConformanceReport) {
    let drained = rings.drain(Nanos(u64::MAX), &mut |record| seen.push(*record));
    report.records += drained.records;
    report.resynchronised += drained.resynchronised;
}

/// Plays `step` and counts it.
fn play(harness: &mut dyn ProducerHarness, played: &mut u64, step: HarnessStep) {
    harness.play(step);
    *played += 1;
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
    if !look(setup.patience, || harness.taken() >= played) {
        return Err(failed(
            "the producer takes every step played",
            (played, harness.taken()),
        ));
    }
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

#[cfg(test)]
mod tests {
    use core::num::{NonZeroU16, NonZeroU32, NonZeroUsize};
    use core::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    use t3dd_base::Nanos;
    use t3dd_collections::{BoundedQueue, intern};
    use t3dd_tasks::{Count, DedicatedContext, Scheduler, SchedulerConfig};
    use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

    use super::{ConformanceSetup, HarnessStep, ProducerHarness, check_producer};
    use crate::board::BoardShape;
    use crate::devices::{DeviceKind, InputDeviceId, InputPath};
    use crate::producer::{InputProducer, ProducerKind};
    use crate::record::{InputKind, NO_WINDOW};
    use crate::ring::{EventTime, ProducerRing};

    /// A producer of trial: it plays the steps of its queue, as a device would.
    struct StepProducer {
        steps: Arc<BoundedQueue<HarnessStep>>,
        taken: Arc<AtomicU64>,
        device: Option<InputDeviceId>,
        clock: u64,
        /// A fault of trial: the release is written as a press.
        swap_release: bool,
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
                match (step, self.device) {
                    (HarnessStep::Attach, _) => {
                        let Ok(name) = intern("trial pad") else {
                            return;
                        };
                        self.device = out
                            .attach(DeviceKind::Gamepad, InputPath::Gilrs, name, NO_WINDOW, time)
                            .ok();
                    }
                    (HarnessStep::Press(code), Some(device)) => {
                        out.front(device, NO_WINDOW, InputKind::Button, code, true, time);
                    }
                    (HarnessStep::Release(code), Some(device)) => {
                        let down = self.swap_release;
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
        swap_release: bool,
    }

    impl ProducerHarness for StepHarness {
        fn producer(&mut self) -> Box<dyn InputProducer> {
            Box::new(StepProducer {
                steps: Arc::clone(&self.steps),
                taken: Arc::clone(&self.taken),
                device: None,
                clock: 0,
                swap_release: self.swap_release,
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

    fn setup() -> Result<ConformanceSetup, Box<dyn std::error::Error>> {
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

    /// A scheduler that starts no worker: the trial needs only its dedicated threads.
    fn scheduler() -> Result<Scheduler, Box<dyn std::error::Error>> {
        let mut config = SchedulerConfig::default();
        config.throttle.probe = false;
        config.frame_workers = Count::Set(0);
        config.service_workers = Count::Set(0);
        config.max_participants =
            Count::Set(*t3dd_tasks::TaskSettings::MAX_PARTICIPANTS_RANGE.start());
        let description = TopologyDescription::of_levels(
            vec![LevelDescription::cores("Performance", 2)],
            128,
            16_384,
        );
        let topology = CpuTopology::from_description(&description)?;
        Ok(Scheduler::start(&config, &topology)?)
    }

    fn harness(swap_release: bool) -> Result<StepHarness, Box<dyn std::error::Error>> {
        Ok(StepHarness {
            steps: Arc::new(BoundedQueue::new(NonZeroUsize::new(64).ok_or("steps")?)),
            taken: Arc::new(AtomicU64::new(0)),
            swap_release,
        })
    }

    #[test]
    fn input_conformance() -> Result<(), Box<dyn std::error::Error>> {
        let scheduler = scheduler()?;
        let report = check_producer(&mut harness(false)?, setup()?, &scheduler)
            .map_err(|failure| format!("{failure:?}"))?;
        assert!(report.overflowed > 0);
        assert!(report.records > 0);
        // A realisation at fault is told which check it failed.
        let failure = check_producer(&mut harness(true)?, setup()?, &scheduler)
            .err()
            .ok_or("a release written as a press passes")?;
        assert_eq!(failure.check, "a press then a release, in their order");
        Ok(())
    }
}
