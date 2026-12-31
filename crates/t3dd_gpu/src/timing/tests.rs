//! The test of time on the reference backend (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md` §14, line `gpu-L7`): its
//! invented clock calibrated, the ranges of a tape timed on the monotonic clock of the engine,
//! nested ranges kept by `gpu.timing.scopes` and never recorded when dropped, each range
//! carrying the image of the conductor its submission noted, a batch not ended never read, the
//! history sized by `gpu.timing.history_images` within its ceiling and resized when it changes,
//! the last image of each output kept apart,
//! a reading of the node of an image that never spins, a sample too wide refused, no
//! calibration while the times are off, and the service of the times allocating nothing.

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
use crate::timing::{GpuTimestamp, NOT_CARRIED, NumberedImage, TimedRange, TimestampMark, Untimed};

/// The image of the conductor the tests note.
const IMAGE: NumberedImage = NumberedImage {
    output: 7,
    generation: 1,
    number: FrameIndex(42),
};

/// The commands of a tape with a range around another, recorded under `scopes`.
fn commands_under(device: &GpuDevice, scopes: TimingScopes) -> u32 {
    let resized = device.timing.carry(&GpuTimingSettings {
        scopes,
        ..GpuTimingSettings::default()
    });
    assert!(!resized, "the size of the history unchanged");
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
    device.read_timed_ranges(0, |_, range| ranges.push(range));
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
        image.map(|image| (image.image, image.value, Some(image.gpu_ns), image.end)),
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
    // Before any image timed, empty: the conductor empties it at each image, nothing to keep.
    assert_eq!(device.image_gpu_ns(IMAGE.output_key()), None);
    let point = submit_nested(&device, outer, outer);
    let main = device.queues().native(QueueRole::Main);
    device.timing.note_image(main, point.value, IMAGE);
    device.serve_timing();
    let timed = device.last_image_gpu_time().map(|image| image.gpu_ns);
    assert!(timed.is_some());
    assert_eq!(device.image_gpu_ns(IMAGE.output_key()), timed);
    // Another output, never timed: empty.
    let another = NumberedImage {
        output: IMAGE.output + 1,
        ..IMAGE
    };
    assert_eq!(device.image_gpu_ns(another.output_key()), None);
    // A stage that took the place of the output again, a generation higher, inherits nothing.
    let again = NumberedImage {
        generation: IMAGE.generation + 1,
        ..IMAGE
    };
    assert_eq!(device.image_gpu_ns(again.output_key()), None);
    // Off: no time of the card.
    let resized = device.timing.carry(&GpuTimingSettings {
        scopes: TimingScopes::Off,
        ..GpuTimingSettings::default()
    });
    assert!(!resized, "the size of the history unchanged");
    assert_eq!(device.image_gpu_ns(IMAGE.output_key()), None);
}

#[test]
fn the_tape_records_only_the_ranges_kept() {
    let device = device(&DeviceOptions::default());
    let off = commands_under(&device, TimingScopes::Off);
    // `passes` records the outer range alone, `labels` both; `off` neither.
    assert_eq!(commands_under(&device, TimingScopes::Passes), off + 2);
    assert_eq!(commands_under(&device, TimingScopes::Labels), off + 4);
}

/// The times of a device of one queue made with `settings`.
fn timing_of(
    settings: &GpuTimingSettings,
) -> Result<crate::timing::DeviceTiming, crate::model::error::GpuError> {
    crate::timing::DeviceTiming::new(
        (1, crate::backend::objects::NativeQueue(0)),
        crate::model::identity::GpuApiLevel::Reference,
        core::num::NonZeroUsize::MIN,
        settings,
    )
}

#[test]
fn the_history_holds_its_images_within_its_ceiling() {
    // 400 images of three ranges: 1 200 places, under the ceiling, uncut.
    let settings = GpuTimingSettings {
        history_images: 400,
        ranges_per_image: 3,
        ..GpuTimingSettings::default()
    };
    let timing = timing_of(&settings).unwrap_or_else(|error| panic!("the times: {error:?}"));
    assert_eq!(crate::timing::RANGE_PLACE_BYTES, 56);
    assert_eq!(timing.history_places(), 1_200);
    assert_eq!(timing.images_held(), 400);
    let counts = timing.counts(0);
    assert_eq!((counts.history_capped, counts.history_cuts), (false, 0));
    // The default: 2 000 images of 32 ranges, two seconds at 1 000 Hz, within the default
    // ceiling.
    let timing = timing_of(&GpuTimingSettings::default())
        .unwrap_or_else(|error| panic!("the times: {error:?}"));
    assert_eq!(timing.history_places(), 64_000);
    assert_eq!(timing.images_held(), 2_000);
    // 64 KiB, 56 bytes a place: the ceiling cuts at 1 170 places, 390 images; said and counted.
    let cut = GpuTimingSettings {
        range_history_bytes: 65_536,
        ..settings.clone()
    };
    let timing = timing_of(&cut).unwrap_or_else(|error| panic!("the times: {error:?}"));
    assert_eq!(timing.history_places(), 65_536 / 56);
    assert_eq!(timing.images_held(), 65_536 / 56 / 3);
    let counts = timing.counts(0);
    assert_eq!((counts.history_capped, counts.history_cuts), (true, 1));
    // The largest settings permitted reserve at most the highest bound of the ceiling.
    let largest = GpuTimingSettings {
        range_history_bytes: *GpuTimingSettings::RANGE_HISTORY_BYTES_RANGE.end(),
        ranges_per_image: *GpuTimingSettings::RANGES_PER_IMAGE_RANGE.end(),
        ..settings.clone()
    };
    let timing = timing_of(&largest).unwrap_or_else(|error| panic!("the times: {error:?}"));
    assert!(timing.history_places() * crate::timing::RANGE_PLACE_BYTES <= 67_108_864);
    // Past a bound: refused.
    for beyond in [
        GpuTimingSettings {
            range_history_bytes: GpuTimingSettings::RANGE_HISTORY_BYTES_RANGE.end() + 1,
            ..settings.clone()
        },
        GpuTimingSettings {
            ranges_per_image: GpuTimingSettings::RANGES_PER_IMAGE_RANGE.end() + 1,
            ..settings.clone()
        },
        GpuTimingSettings {
            outputs: GpuTimingSettings::OUTPUTS_RANGE.end() + 1,
            ..settings.clone()
        },
    ] {
        assert!(timing_of(&beyond).is_err(), "{beyond:?}");
    }
}

/// An image the history let some ranges of go is not given: what is left of it is not its time. Fault to
/// see failing: the oldest image given with the ranges that remain, and a time too small.
#[test]
fn an_image_cut_by_the_history_is_not_given() {
    let device = device(&DeviceOptions::default());
    let small = GpuTimingSettings {
        history_images: 10,
        ..GpuTimingSettings::default()
    };
    assert!(device.timing.carry(&small));
    device.serve_timing();
    assert_eq!(device.timing.history_places(), 320);
    // Three ranges an image: 320 places hold the last 106 images whole, and two ranges of one more.
    let names = ["gpu.test.a", "gpu.test.b", "gpu.test.c"].map(|text| label(text).0);
    let image = |number| NumberedImage {
        number: FrameIndex(number),
        ..IMAGE
    };
    let given = |device: &GpuDevice| -> Vec<usize> {
        let times = device.card_times(|_| true);
        times.images.iter().map(|held| held.passes.len()).collect()
    };
    for number in 0..100 {
        crate::test_support::time_image(&device, image(number), &names)
            .unwrap_or_else(|error| panic!("the times: {error}"));
    }
    assert_eq!(
        given(&device),
        [names.len(); 100],
        "nothing left the history yet"
    );
    for number in 100..150 {
        crate::test_support::time_image(&device, image(number), &names)
            .unwrap_or_else(|error| panic!("the times: {error}"));
    }
    assert_eq!(given(&device), [names.len(); 106]);
    // A history made larger numbers its ranges anew: the image cut stays out of it.
    let larger = GpuTimingSettings {
        history_images: 20,
        ..GpuTimingSettings::default()
    };
    assert!(device.timing.carry(&larger));
    device.serve_timing();
    assert_eq!(device.timing.history_places(), 640);
    assert_eq!(given(&device), [names.len(); 106]);
}

#[test]
fn the_history_is_resized_at_the_service_point_when_its_images_change() {
    let device = device(&DeviceOptions::default());
    let (outer, inner) = (label("gpu.test.outer"), label("gpu.test.inner"));
    let main = device.queues().native(QueueRole::Main);
    device.serve_timing();
    for _ in 0..3 {
        let point = submit_nested(&device, outer, inner);
        device.timing.note_image(main, point.value, IMAGE);
    }
    device.serve_timing();
    let before = ranges(&device);
    assert_eq!(before.len(), 3);
    // The rate of the displays moved: 10 images, from the next service point, the ranges kept
    // carried over. The ranges an image counts stay those of the opening, 32: 320 places.
    let fewer = GpuTimingSettings {
        history_images: 10,
        ranges_per_image: 2,
        ..GpuTimingSettings::default()
    };
    assert!(device.timing.carry(&fewer), "a size asked anew");
    assert_eq!(device.timing.history_images(), 10);
    assert_eq!(device.timing.history_places(), 64_000);
    device.serve_timing();
    assert_eq!(device.timing.history_places(), 320);
    assert_eq!(device.timing.images_held(), 10);
    assert_eq!(ranges(&device), before);
    // Unchanged, the next service point allocates nothing.
    let counted = t3dd_base::test_support::allocations_of!(|| device.serve_timing());
    assert_eq!(counted, 0, "no allocation once resized");
    // A ceiling under the size asked: cut, said and counted once the size is taken, once per
    // size asked.
    let capped = GpuTimingSettings {
        history_images: 4_000,
        range_history_bytes: 65_536,
        ..GpuTimingSettings::default()
    };
    assert!(device.timing.carry(&capped), "a size asked anew");
    assert_eq!(device.timing_counts().history_cuts, 0, "counted when taken");
    device.serve_timing();
    device.serve_timing();
    let counts = device.timing_counts();
    assert_eq!(counts.history_places, 65_536 / 56);
    assert_eq!((counts.history_capped, counts.history_cuts), (true, 1));
    assert_eq!(ranges(&device), before);
    // The size already at the ceiling, more images asked: the same size, cut once more.
    assert!(
        device.timing.carry(&GpuTimingSettings {
            history_images: 5_000,
            ..capped
        }),
        "a size asked anew"
    );
    device.serve_timing();
    let counts = device.timing_counts();
    assert_eq!(counts.history_places, 65_536 / 56);
    assert_eq!((counts.history_capped, counts.history_cuts), (true, 2));
    // A command reading the history at the service point puts the swap off, never waits: the
    // ring made stays ready, takes the ranges that came since, and is swapped at a next service
    // point without being made again.
    assert!(device.timing.carry(&fewer), "a size asked anew");
    {
        let _reading = device.timing.history.try_borrow();
        device.serve_timing();
        assert_eq!(device.timing.history_places(), 65_536 / 56);
        assert!(device.timing_counts().history_capped, "settled at the swap");
    }
    let point = submit_nested(&device, outer, inner);
    device.timing.note_image(main, point.value, IMAGE);
    let counted = t3dd_base::test_support::allocations_of!(|| device.serve_timing());
    assert_eq!(counted, 0, "the ring ready swapped, not made again");
    assert_eq!(device.timing.history_places(), 320);
    let counts = device.timing_counts();
    assert_eq!((counts.history_capped, counts.history_cuts), (false, 2));
    assert_eq!(ranges(&device).len(), before.len() + 1);
}

#[test]
fn each_output_keeps_the_time_of_its_own_last_image() {
    let device = device(&DeviceOptions::default());
    let (outer, inner) = (label("gpu.test.outer"), label("gpu.test.inner"));
    let main = device.queues().native(QueueRole::Main);
    device.serve_timing();
    // Two outputs on the same device, their images submitted in turn, timed at one service
    // point.
    let other = NumberedImage {
        output: IMAGE.output + 1,
        generation: 1,
        number: FrameIndex(5),
    };
    let first = submit_nested(&device, outer, inner);
    device.timing.note_image(main, first.value, IMAGE);
    let second = submit_nested(&device, outer, inner);
    device.timing.note_image(main, second.value, other);
    device.serve_timing();
    let time_of = |image: NumberedImage| {
        ranges(&device)
            .iter()
            .filter(|range| range.image == Some(image) && range.depth == 0)
            .map(TimedRange::nanos)
            .sum::<Option<u64>>()
    };
    assert_eq!(device.image_gpu_ns(IMAGE.output_key()), time_of(IMAGE));
    assert_eq!(device.image_gpu_ns(other.output_key()), time_of(other));
    // A third output, never timed: empty.
    let third = NumberedImage {
        output: other.output + 1,
        ..other
    };
    assert_eq!(device.image_gpu_ns(third.output_key()), None);
}

#[test]
fn the_node_of_an_image_never_spins_on_a_publication() {
    let device = device(&DeviceOptions::default());
    let outer = label("gpu.test.outer");
    let main = device.queues().native(QueueRole::Main);
    device.serve_timing();
    let point = submit_nested(&device, outer, outer);
    device.timing.note_image(main, point.value, IMAGE);
    device.serve_timing();
    assert!(device.image_gpu_ns(IMAGE.output_key()).is_some());
    // A publication left half written (odd): the node reads it twice, then gives nothing.
    let place = device
        .timing
        .outputs
        .first()
        .unwrap_or_else(|| panic!("a place of output"));
    let sequence = place.sequence.load(core::sync::atomic::Ordering::Relaxed);
    place
        .sequence
        .store(sequence + 1, core::sync::atomic::Ordering::Relaxed);
    assert_eq!(device.image_gpu_ns(IMAGE.output_key()), None);
    place
        .sequence
        .store(sequence, core::sync::atomic::Ordering::Relaxed);
    let counted = t3dd_base::test_support::allocations_of!(|| {
        let _ = device.image_gpu_ns(IMAGE.output_key());
    });
    assert_eq!(counted, 0, "the reading of the node allocates nothing");
}

#[test]
fn a_range_finds_the_mark_noted_after_its_batch_began() {
    let device = device(&DeviceOptions::default());
    let outer = label("gpu.test.outer");
    let main = device.queues().native(QueueRole::Main);
    device.serve_timing();
    let stamp = |mark, ticks| GpuTimestamp {
        queue: main,
        value: 1_000,
        mark,
        ticks,
    };
    {
        let mut part = device.timing.serve.borrow_mut();
        device.timing.pair(
            &mut part,
            stamp(TimestampMark::Begin(outer), 10),
            TimingScopes::Passes,
        );
        // The node notes its mark once the realization took the submission: after its first
        // timestamp was read.
        device.timing.note_image(main, 1_000, IMAGE);
        device.timing.pair(
            &mut part,
            stamp(TimestampMark::End, 20),
            TimingScopes::Passes,
        );
    }
    assert_eq!(
        ranges(&device).last().map(|range| range.image),
        Some(Some(IMAGE))
    );
}

/// A range the card did not time apart is kept and said so, the ranges beside it timed: its length
/// of zero never reads as the time of an effect that costs nothing, and why it has no time is read back
/// from the history. Fault seen failing: the end of a range written with its beginning, after the render
/// pass, read as any other end; the reason lost, one said for the other.
#[test]
fn a_range_the_card_did_not_time_is_said() {
    let device = device(&DeviceOptions::default());
    let (first, second) = (label("gpu.test.first"), label("gpu.test.second"));
    let (inside, whole) = (Untimed::InsideRenderPass, Untimed::WholeSubmission);
    let main = device.queues().native(QueueRole::Main);
    device.serve_timing();
    {
        let mut part = device.timing.serve.borrow_mut();
        for (mark, ticks) in [
            (TimestampMark::Begin(first), 10),
            (TimestampMark::End, 20),
            (TimestampMark::Begin(second), 20),
            (TimestampMark::EndUntimed(inside), 20),
            (TimestampMark::Begin(second), 20),
            (TimestampMark::EndUntimed(whole), 20),
        ] {
            let stamp = GpuTimestamp {
                queue: main,
                value: 1_000,
                mark,
                ticks,
            };
            device.timing.pair(&mut part, stamp, TimingScopes::Passes);
        }
    }
    let said: Vec<_> = ranges(&device)
        .iter()
        .map(|range| (range.label, range.untimed, range.nanos().is_some()))
        .collect();
    assert_eq!(
        said,
        [
            (first, None, true),
            (second, Some(inside), false),
            (second, Some(whole), false)
        ]
    );
}

#[test]
fn a_sample_too_wide_is_refused_and_the_calibration_before_kept() {
    let device = device(&DeviceOptions::default());
    // No calibration before: nothing is read until a sample narrow enough; the refusal waits
    // `gpu.timing.calibration_ms` before it tries again, never a new try at each service point.
    reference(&device).widen_clock_samples(20_000_000);
    for _ in 0..3 {
        device.serve_timing();
    }
    let counts = device.timing_counts();
    assert_eq!((counts.calibrations, counts.calibrations_refused), (0, 1));
    assert!(!counts.calibration_carried);
    assert!(!counts.gives_no_time, "asked again: its times may come");
    let tries = u64::from(GpuTimingSettings::default().calibration_tries);
    assert_eq!(reference(&device).clock_samples(), tries);
    // `gpu.timing.calibration_tries` at one: one sample only at the next try, forced by
    // turning the times off and on.
    let resized = device.timing.carry(&GpuTimingSettings {
        calibration_tries: 1,
        scopes: TimingScopes::Off,
        ..GpuTimingSettings::default()
    });
    assert!(!resized, "the size of the history unchanged");
    device.serve_timing();
    let resized = device.timing.carry(&GpuTimingSettings {
        calibration_tries: 1,
        ..GpuTimingSettings::default()
    });
    assert!(!resized, "the size of the history unchanged");
    device.serve_timing();
    assert_eq!(reference(&device).clock_samples(), tries + 1);
    assert_eq!(device.timing_counts().calibrations_refused, 2);
    // Narrow again: calibrated at the next try.
    reference(&device).widen_clock_samples(0);
    turn(&device, TimingScopes::Off);
    device.serve_timing();
    turn(&device, TimingScopes::Passes);
    device.serve_timing();
    let counts = device.timing_counts();
    assert_eq!(counts.calibrations, 1);
    let period = counts.period_fixed;
    // Wide again at the next calibration, forced by turning the times off and on: refused,
    // the calibration before kept.
    reference(&device).widen_clock_samples(20_000_000);
    turn(&device, TimingScopes::Off);
    device.serve_timing();
    turn(&device, TimingScopes::Passes);
    device.serve_timing();
    let counts = device.timing_counts();
    assert_eq!((counts.calibrations, counts.calibrations_refused), (1, 3));
    assert_eq!(counts.period_fixed, period);
}

/// A realization that refused to calibrate gives no time, which is told from one not asked yet and from
/// one that calibrated. Fault to see failing: every clock not calibrated said to give no time.
#[test]
fn a_card_that_gives_no_time_is_told_from_one_not_asked() {
    let device = device(&DeviceOptions::default());
    assert!(!device.timing_counts().gives_no_time, "not asked yet");
    device.serve_timing();
    assert!(!device.timing_counts().gives_no_time, "calibrated");
    let refused = &device.timing.calibration_carried;
    refused.store(NOT_CARRIED, core::sync::atomic::Ordering::Relaxed);
    let counts = device.timing_counts();
    assert!(counts.gives_no_time && !counts.calibration_carried);
}

#[test]
fn the_ring_of_the_drainer_is_read_only_when_the_node_has_no_mark() {
    let device = device(&DeviceOptions::default());
    let main = device.queues().native(QueueRole::Main);
    let outer = label("gpu.test.outer");
    device.serve_timing();
    let rings_read = || {
        device
            .timing
            .rings_read
            .load(core::sync::atomic::Ordering::Relaxed)
    };
    let pair_one = |value| {
        let mut part = device.timing.serve.borrow_mut();
        for (mark, ticks) in [(TimestampMark::Begin(outer), 10), (TimestampMark::End, 20)] {
            let stamp = GpuTimestamp {
                queue: main,
                value,
                mark,
                ticks,
            };
            device.timing.pair(&mut part, stamp, TimingScopes::Passes);
        }
    };
    // The node noted the mark: its ring alone is read.
    device.timing.note_image(main, 1_000, IMAGE);
    let before = rings_read();
    pair_one(1_000);
    assert_eq!(rings_read() - before, 1);
    // The drainer noted it: both rings are read.
    device.timing.note_drained_image(main, 2_000, IMAGE);
    let before = rings_read();
    pair_one(2_000);
    assert_eq!(rings_read() - before, 2);
    assert_eq!(
        ranges(&device).last().map(|range| range.image),
        Some(Some(IMAGE))
    );
}

#[test]
fn a_stage_gone_gives_its_place_without_a_count() {
    // One place of output.
    let timing = timing_of(&GpuTimingSettings {
        outputs: 1,
        ..GpuTimingSettings::default()
    })
    .unwrap_or_else(|error| panic!("the times: {error:?}"));
    let mut sums = [crate::timing::OutputSum::default()];
    let taken = |image: NumberedImage, sums: &mut [crate::timing::OutputSum]| {
        if let Some(sum) = timing.sum_of(sums, image) {
            sum.image = Some(crate::timing::GpuImageTime {
                image,
                value: 0,
                gpu_ns: 0,
                end: t3dd_base::Nanos(0),
            });
        }
    };
    taken(IMAGE, &mut sums);
    // The stage that took the place of the output again: no count.
    let again = NumberedImage {
        generation: IMAGE.generation + 1,
        ..IMAGE
    };
    taken(again, &mut sums);
    assert_eq!(timing.counts(0).outputs_replaced, 0);
    // Another living output: counted.
    let other = NumberedImage {
        output: IMAGE.output + 1,
        ..IMAGE
    };
    taken(other, &mut sums);
    assert_eq!(timing.counts(0).outputs_replaced, 1);
}

#[test]
fn the_drainer_notes_its_mark_while_the_node_writes_its_own() {
    let device = device(&DeviceOptions::default());
    let main = device.queues().native(QueueRole::Main);
    // The node holds its ring, writing; the drainer of the main queue notes in its own.
    device.timing.with_node_marks_held(|| {
        device.timing.note_drained_image(main, 1_000, IMAGE);
    });
    assert_eq!(device.timing_counts().marks_lost, 0);
    assert_eq!(device.timing.marks(), [(main, IMAGE)]);
    // The range of that submission finds the mark of the drainer.
    let outer = label("gpu.test.outer");
    device.serve_timing();
    {
        let mut part = device.timing.serve.borrow_mut();
        for (mark, ticks) in [(TimestampMark::Begin(outer), 10), (TimestampMark::End, 20)] {
            let stamp = GpuTimestamp {
                queue: main,
                value: 1_000,
                mark,
                ticks,
            };
            device.timing.pair(&mut part, stamp, TimingScopes::Passes);
        }
    }
    assert_eq!(
        ranges(&device).last().map(|range| range.image),
        Some(Some(IMAGE))
    );
}

#[test]
fn a_timeline_given_back_is_kept_and_taken_again_only_for_its_interface_and_period() {
    use t3dd_profiling::{GpuApi, GpuClock, GpuTimeline};
    let clock = GpuClock {
        now_ticks: 0,
        nanoseconds_per_tick: 1.0,
    };
    let made = |api| {
        GpuTimeline::new("test pooled", api, clock)
            .unwrap_or_else(|error| panic!("a timeline: {error:?}"))
    };
    let pool = std::sync::Mutex::new(Vec::new());
    // Two devices open at once give theirs back: both kept, none thrown.
    crate::timing::give_back(&pool, GpuApi::Metal, 10, made(GpuApi::Metal));
    crate::timing::give_back(&pool, GpuApi::Metal, 20, made(GpuApi::Metal));
    assert_eq!(pool.lock().map(|pool| pool.len()).unwrap_or(0), 2);
    // Another interface, or another period: none taken.
    assert!(crate::timing::take_back(&pool, GpuApi::Vulkan, 10).is_none());
    assert!(crate::timing::take_back(&pool, GpuApi::Metal, 30).is_none());
    // The same two: taken, once.
    assert!(crate::timing::take_back(&pool, GpuApi::Metal, 20).is_some());
    assert!(crate::timing::take_back(&pool, GpuApi::Metal, 20).is_none());
    assert_eq!(pool.lock().map(|pool| pool.len()).unwrap_or(0), 1);
}

/// Carries `scopes` to `device`.
fn turn(device: &GpuDevice, scopes: TimingScopes) {
    let resized = device.timing.carry(&GpuTimingSettings {
        scopes,
        ..GpuTimingSettings::default()
    });
    assert!(!resized, "the size of the history unchanged");
}

#[test]
fn no_calibration_is_made_while_the_times_are_off() {
    let device = device(&DeviceOptions::default());
    turn(&device, TimingScopes::Off);
    for _ in 0..3 {
        device.serve_timing();
    }
    assert_eq!(device.timing_counts().calibrations, 0);
    // Back on: calibrated at once.
    turn(&device, TimingScopes::Passes);
    device.serve_timing();
    assert_eq!(device.timing_counts().calibrations, 1);
    // Off and on again: calibrated again at once, before its period ran out.
    turn(&device, TimingScopes::Off);
    device.serve_timing();
    assert_eq!(device.timing_counts().calibrations, 1);
    turn(&device, TimingScopes::Passes);
    device.serve_timing();
    assert_eq!(device.timing_counts().calibrations, 2);
}

#[test]
fn labels_keep_the_nested_ranges_and_off_keeps_none() {
    let device = device(&DeviceOptions::default());
    let (outer, inner) = (label("gpu.test.outer"), label("gpu.test.inner"));
    let resized = device.timing.carry(&GpuTimingSettings {
        scopes: TimingScopes::Labels,
        ..GpuTimingSettings::default()
    });
    assert!(!resized, "the size of the history unchanged");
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
    let resized = device.timing.carry(&GpuTimingSettings {
        scopes: TimingScopes::Off,
        ..GpuTimingSettings::default()
    });
    assert!(!resized, "the size of the history unchanged");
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
