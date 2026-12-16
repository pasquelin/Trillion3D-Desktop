//! The test of time on the reference backend (`docs/design/gpu.md` §14, line `gpu-L7`): its
//! invented clock calibrated, the ranges of a tape timed on the monotonic clock of the engine,
//! nested ranges kept by `gpu.timing.scopes` and never recorded when dropped, each range
//! carrying the image of the conductor its submission noted, a batch not ended never read, the
//! history sized by `gpu.timing.ranges_per_image`, and the service of the times allocating
//! nothing.

use t3dd_base::FrameIndex;

use crate::backend::DeviceOptions;
use crate::device::GpuDevice;
use crate::encode::tests::tape_on;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::retire::tests::{device, reference};
use crate::settings::timing::{GpuTimingSettings, TimingScopes};
use crate::submit::BackgroundSubmit;
use crate::tape::format::TimingLabel;
use crate::tape::recorder::CommandTape;
use crate::timing::{NumberedImage, TimedRange};

/// The image of the conductor the tests note.
const IMAGE: NumberedImage = NumberedImage {
    submitter: 7,
    number: FrameIndex(42),
};

/// The commands of a tape with a range around another, recorded under `scopes`.
fn commands_under(device: &GpuDevice, scopes: TimingScopes) -> u32 {
    device.timing.carry(&GpuTimingSettings {
        scopes,
        ..GpuTimingSettings::default()
    });
    nested_tape(device, label("gpu.test.outer"), label("gpu.test.inner"))
        .shape()
        .commands
}

/// A tape on the main queue with a range of `outer` around one of `inner`.
fn nested_tape(device: &GpuDevice, outer: TimingLabel, inner: TimingLabel) -> CommandTape {
    tape_on(device, QueueRole::Main, 1, |pass| {
        pass.begin_timing(outer);
        pass.begin_timing(inner);
        pass.end_timing();
        pass.end_timing();
    })
}

/// The label of a range of the tests, interned.
fn label(text: &str) -> TimingLabel {
    TimingLabel(t3dd_collections::intern(text).unwrap_or_else(|error| panic!("a label: {error:?}")))
}

/// Submits on the main queue, in the background, a tape with an outer range around an inner
/// one; the point of its submission.
fn submit_nested(device: &GpuDevice, outer: TimingLabel, inner: TimingLabel) -> TimelinePoint {
    let tape = nested_tape(device, outer, inner);
    match device.submit_background(QueueRole::Main, &[&tape], &[], None) {
        Ok(BackgroundSubmit::Submitted(point)) => point,
        other => panic!("a background submission: {other:?}"),
    }
}

/// The ranges the history holds now.
fn ranges(device: &GpuDevice) -> Vec<TimedRange> {
    let mut ranges = Vec::new();
    device.read_timed_ranges(|range| ranges.push(range));
    ranges
}

#[test]
fn ranges_are_timed_on_the_monotonic_clock() {
    let device = device(&DeviceOptions::default());
    let (outer, inner) = (label("gpu.test.outer"), label("gpu.test.inner"));
    // Nothing timed before a service point.
    assert_eq!(device.last_image_gpu_time(), None);
    let before = device.clock.now();
    device.serve_timing();
    let point = submit_nested(&device, outer, inner);
    let after = device.clock.now();
    let main = device.queues().native(QueueRole::Main);
    device.timing.note_image(main, point.value, IMAGE);
    device.serve_timing();
    let counts = device.timing_counts();
    assert!(counts.calibration_carried);
    assert_eq!(counts.calibrations, 1);
    // The invented clock is not the monotonic one: a tick lasts a nanosecond and a half.
    assert_eq!(
        Some(counts.period_fixed),
        crate::timing::TickPeriod::of_nanos(1.5).map(crate::timing::TickPeriod::fixed)
    );
    // `passes` by default: the outer range alone, between the two readings of the clock, give
    // or take the deviation of the calibration and a tick.
    let found = ranges(&device);
    assert_eq!(found.len(), 1, "{found:?}");
    let range = found[0];
    assert_eq!(
        (range.label, range.depth, range.value, range.image),
        (outer, 0, point.value, Some(IMAGE))
    );
    let slack = counts.deviation_ns + 2;
    assert!(range.begin.0 + slack >= before.0, "{range:?} {before:?}");
    assert!(range.end.0 <= after.0 + slack, "{range:?} {after:?}");
    assert!(range.begin <= range.end);
    // The image: the outer ranges of the main queue of one image of the conductor.
    let image = device.last_image_gpu_time();
    assert_eq!(
        image.map(|image| (image.image, image.value, image.gpu_ns, image.end)),
        Some((IMAGE, point.value, range.nanos(), range.end))
    );
    // A submission no image noted: its range has no image, and times no image.
    let outside = submit_nested(&device, outer, inner);
    device.serve_timing();
    let found = ranges(&device);
    assert_eq!(
        found.last().map(|range| (range.value, range.image)),
        Some((outside.value, None))
    );
    assert_eq!(device.last_image_gpu_time(), image);
    assert_eq!(device.timing_counts().dropped, 0);
}

#[test]
fn the_image_takes_the_time_of_the_card_of_its_own_last_image() {
    let device = device(&DeviceOptions::default());
    let outer = label("gpu.test.outer");
    device.serve_timing();
    // Before any image timed, the image keeps what it held.
    assert_eq!(device.image_gpu_ns(IMAGE.submitter, Some(3)), Some(3));
    let point = submit_nested(&device, outer, outer);
    let main = device.queues().native(QueueRole::Main);
    device.timing.note_image(main, point.value, IMAGE);
    device.serve_timing();
    let timed = device.last_image_gpu_time().map(|image| image.gpu_ns);
    assert!(timed.is_some());
    assert_eq!(device.image_gpu_ns(IMAGE.submitter, None), timed);
    // Another output's node keeps its own.
    assert_eq!(device.image_gpu_ns(IMAGE.submitter + 1, Some(3)), Some(3));
    // Off: no time of the card.
    device.timing.carry(&GpuTimingSettings {
        scopes: TimingScopes::Off,
        ..GpuTimingSettings::default()
    });
    assert_eq!(device.image_gpu_ns(IMAGE.submitter, Some(3)), None);
}

#[test]
fn the_tape_records_only_the_ranges_kept() {
    let device = device(&DeviceOptions::default());
    let off = commands_under(&device, TimingScopes::Off);
    // `passes` records the outer range alone, `labels` both; `off` neither.
    assert_eq!(commands_under(&device, TimingScopes::Passes), off + 2);
    assert_eq!(commands_under(&device, TimingScopes::Labels), off + 4);
}

#[test]
fn the_history_holds_its_ranges_per_image() {
    let settings = GpuTimingSettings {
        history_images: 10,
        ranges_per_image: 3,
        ..GpuTimingSettings::default()
    };
    let main = crate::backend::objects::NativeQueue(0);
    let slots = core::num::NonZeroUsize::MIN;
    let timing = crate::timing::DeviceTiming::new(
        (1, main),
        crate::model::identity::GpuApiLevel::Reference,
        slots,
        &settings,
    )
    .unwrap_or_else(|error| panic!("the times: {error:?}"));
    assert_eq!(timing.history.capacity(), 30);
    let beyond = GpuTimingSettings {
        ranges_per_image: GpuTimingSettings::RANGES_PER_IMAGE_RANGE.end() + 1,
        ..settings
    };
    assert!(
        crate::timing::DeviceTiming::new(
            (1, main),
            crate::model::identity::GpuApiLevel::Reference,
            slots,
            &beyond
        )
        .is_err()
    );
}

#[test]
fn labels_keep_the_nested_ranges_and_off_keeps_none() {
    let device = device(&DeviceOptions::default());
    let (outer, inner) = (label("gpu.test.outer"), label("gpu.test.inner"));
    device.timing.carry(&GpuTimingSettings {
        scopes: TimingScopes::Labels,
        ..GpuTimingSettings::default()
    });
    let point = submit_nested(&device, outer, inner);
    device.serve_timing();
    let found = ranges(&device);
    // The inner range ends first: it is kept first.
    let seen: Vec<_> = found
        .iter()
        .map(|range| (range.label, range.depth, range.value))
        .collect();
    assert_eq!(seen, [(inner, 1, point.value), (outer, 0, point.value)]);
    assert!(found[0].begin >= found[1].begin && found[0].end <= found[1].end);
    // Off: nothing recorded, nothing read, nothing dropped; the history keeps what it held.
    device.timing.carry(&GpuTimingSettings {
        scopes: TimingScopes::Off,
        ..GpuTimingSettings::default()
    });
    submit_nested(&device, outer, inner);
    device.serve_timing();
    assert_eq!(ranges(&device).len(), 2);
    assert_eq!(device.timing_counts().dropped, 0);
}

#[test]
fn a_batch_not_ended_is_never_read() {
    let device = device(&DeviceOptions::default());
    let main = device.queues().native(QueueRole::Main);
    let outer = label("gpu.test.outer");
    device.serve_timing();
    reference(&device).hold_queue(main, true);
    let point = submit_nested(&device, outer, outer);
    device.serve_timing();
    assert!(ranges(&device).is_empty(), "the batch did not end");
    reference(&device).hold_queue(main, false);
    reference(&device).simulate_progress(main, point.value);
    device.serve_timing();
    assert_eq!(ranges(&device).len(), 1);
    assert_eq!(device.timing_counts().dropped, 0);
}

#[test]
fn the_service_of_the_times_allocates_nothing() {
    let device = device(&DeviceOptions::default());
    let (outer, inner) = (label("gpu.test.outer"), label("gpu.test.inner"));
    device.serve_timing();
    let main = device.queues().native(QueueRole::Main);
    for _ in 0..4 {
        let point = submit_nested(&device, outer, inner);
        device.timing.note_image(main, point.value, IMAGE);
    }
    let counted = t3dd_base::test_support::allocations_of!(|| device.serve_timing());
    assert_eq!(counted, 0, "no allocation");
    assert_eq!(ranges(&device).len(), 4);
}
