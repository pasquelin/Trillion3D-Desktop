//! The command `gpu.timing.get` (`docs/design/gpu.md` §9, §3.21): the times of the card by range
//! and by image, on the monotonic clock of the engine, and what the calibration of its clock
//! says. It reads the history of the device without lock, off the frame: the service point that
//! writes it never waits for it.

use t3dd_command::CommandError;

use crate::device::GpuDevice;
use crate::timing::TimedRange;

/// Fixed (format): the labels one call names at most: a bound of what a tool sends, not of the
/// engine, whose labels are as many as its passes.
const LABELS_ARG_MAX: u32 = 256;

/// Fixed (format): the bytes of a label a call names, the most an interned name holds.
const LABEL_ARG_MAX_BYTES: u32 = 256;

/// The images `images` asks, checked against the history of `device`: all it holds when absent.
fn images_asked(device: &GpuDevice, images: Option<u32>) -> Result<usize, CommandError> {
    let held = device.timing.history_images();
    match images {
        None => Ok(crate::retire::widen(held)),
        Some(asked) if asked <= held => Ok(crate::retire::widen(asked)),
        Some(asked) => Err(CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "images {asked} is past the history of the device, {held} images (gpu.timing.history_images)",
                asked = asked,
                held = held;
                hint_command = "setting.get"
            ),
        )),
    }
}

/// `range` as `gpu.timing.get` says it.
fn line_of(range: &TimedRange) -> set::TimingRangeLine {
    set::TimingRangeLine {
        label: range.label.0.text().to_owned(),
        queue: range.queue.0,
        value: range.value,
        depth: range.depth,
        begin_ns: range.begin.0,
        end_ns: range.end.0,
        gpu_ns: range.nanos(),
    }
}

/// Whether `range` is among `labels`; every range when `labels` is empty.
fn named(range: &TimedRange, labels: &[String]) -> bool {
    labels.is_empty() || labels.iter().any(|label| label == range.label.0.text())
}

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{CommandError, ObserveCtx};

    use super::{LABEL_ARG_MAX_BYTES, LABELS_ARG_MAX, images_asked, line_of, named};
    use crate::commands::memory::observe_device;
    use crate::settings::timing::{HISTORY_IMAGES_HIGHEST, TimingScopes};
    use crate::timing::{TickPeriod, TimedRange};

    /// The arguments of `gpu.timing.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.timing_get_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingGetArgs {
        /// The last images to say, at most `gpu.timing.history_images`; all the history holds
        /// when absent.
        #[reflect(range(1..=HISTORY_IMAGES_HIGHEST))]
        pub(crate) images: Option<u32>,
        /// Only the ranges of these labels; every range when empty.
        #[reflect(length(0..=LABELS_ARG_MAX))]
        pub(crate) labels: Vec<String>,
    }

    /// One range of timing, as `gpu.timing.get` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.timing_range", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingRangeLine {
        /// Its label.
        #[reflect(trusted)]
        pub(crate) label: String,
        /// The rank of the native queue it ran on.
        pub(crate) queue: u32,
        /// The value its submission signals on that queue.
        pub(crate) value: u64,
        /// The ranges it was opened inside of.
        pub(crate) depth: u32,
        /// The instant the card began it, on the monotonic clock of the engine.
        pub(crate) begin_ns: u64,
        /// The instant the card ended it.
        pub(crate) end_ns: u64,
        /// Its length.
        pub(crate) gpu_ns: u64,
    }

    /// The ranges of one image of the conductor, as `gpu.timing.get` says them.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.timing_image", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingImage {
        /// The node that submitted it: each output numbers its own images.
        pub(crate) submitter: u32,
        /// The number the conductor gave it.
        pub(crate) image: u64,
        /// The nanoseconds of its ranges of the outer depth on the main queue: its time of the
        /// card.
        pub(crate) gpu_ns: u64,
        /// Its ranges, in the order the card ended them.
        pub(crate) ranges: Vec<TimingRangeLine>,
    }

    /// What `gpu.timing.get` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.timing", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingResult {
        /// `off`, `passes` or `labels`: the ranges kept now.
        pub(crate) scopes: TimingScopes,
        /// Whether the realization calibrates the clock of the card; until it does, no range is
        /// read.
        pub(crate) calibration_carried: bool,
        /// The calibrations since the opening.
        pub(crate) calibrations: u64,
        /// The drift of the clock of the card from its stated period, in parts per billion.
        pub(crate) drift_ppb: i64,
        /// The deviation of the last calibration, in nanoseconds.
        pub(crate) deviation_ns: u64,
        /// The period of a tick, in nanoseconds.
        pub(crate) tick_ns: f64,
        /// The ranges kept since the opening.
        pub(crate) ranges_kept: u64,
        /// The timestamps dropped since the opening: an end without a begin, a begin without an
        /// end, a begin past the open ranges of a queue, a timestamp before any calibration.
        pub(crate) dropped: u64,
        /// The time of the card of the last image (its outer ranges on the main queue): what
        /// feeds `FrameLoad::gpu_ns`; absent before the first.
        pub(crate) last_image_gpu_ns: Option<u64>,
        /// The images, oldest first.
        pub(crate) images: Vec<TimingImage>,
        /// The ranges of the submissions outside an image (background work), oldest first.
        pub(crate) outside_images: Vec<TimingRangeLine>,
    }

    /// The times of the card by range and by image, on the engine's clock, and its calibration.
    ///
    /// The ranges of timing the history holds (`gpu.timing.history_images` images), grouped by
    /// the image of the conductor that ran them, by its number, oldest first, the last `images` only when given, and only
    /// those of `labels` when given; each with its label, depth, beginning and end on the
    /// monotonic clock of the engine. Then what the calibration of the clock of the card says
    /// (carried or not, count, drift, deviation, period), the ranges kept and dropped, and the
    /// time of the card of the last image; the ranges of submissions outside an image apart.
    /// Read without lock, off the frame.
    #[command(
        name = "gpu.timing.get",
        when_module_off = answers_blocked,
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        example(args = "{}"),
        example(args = "{\"images\":4,\"labels\":[\"render.main\"]}"),
    )]
    pub(crate) fn gpu_timing_get(
        args: &TimingGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<TimingResult, CommandError> {
        if args
            .labels
            .iter()
            .any(|label| label.len() > crate::retire::widen(LABEL_ARG_MAX_BYTES))
        {
            return Err(CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "a label is longer than {most} bytes",
                    most = LABEL_ARG_MAX_BYTES
                ),
            ));
        }
        observe_device(ctx, |device| {
            let images = images_asked(device, args.images)?;
            let main = device.queues().native(crate::queue::QueueRole::Main);
            let mut grouped: Vec<TimingImage> = Vec::new();
            let mut outside: Vec<TimingRangeLine> = Vec::new();
            device.read_timed_ranges(|range: TimedRange| {
                if !named(&range, &args.labels) {
                    return;
                }
                let Some(numbered) = range.image else {
                    outside.push(line_of(&range));
                    return;
                };
                let place = grouped.iter().rposition(|image| {
                    image.submitter == numbered.submitter && image.image == numbered.number.0
                });
                let image = match place {
                    Some(place) => &mut grouped[place],
                    None => {
                        grouped.push(TimingImage {
                            submitter: numbered.submitter,
                            image: numbered.number.0,
                            ..TimingImage::default()
                        });
                        let last = grouped.len() - 1;
                        &mut grouped[last]
                    }
                };
                if range.depth == 0 && range.queue == main {
                    image.gpu_ns = image.gpu_ns.saturating_add(range.nanos());
                }
                image.ranges.push(line_of(&range));
            });
            let skipped = grouped.len().saturating_sub(images);
            grouped.drain(..skipped);
            let counts = device.timing_counts();
            Ok(TimingResult {
                scopes: device.timing.scopes(),
                calibration_carried: counts.calibration_carried,
                calibrations: counts.calibrations,
                drift_ppb: counts.drift_ppb,
                deviation_ns: counts.deviation_ns,
                tick_ns: TickPeriod::of_fixed(counts.period_fixed).nanos(),
                ranges_kept: counts.ranges,
                dropped: counts.dropped,
                last_image_gpu_ns: device.last_image_gpu_time().map(|image| image.gpu_ns),
                images: grouped,
                outside_images: outside,
            })
        })
    }
}

pub(crate) use set::SET;
