//! The command `gpu.timing.get` (`docs/design/gpu.md` §9, §3.21): the times of the card by range
//! and by image, on the monotonic clock of the engine, and what the calibration of its clock
//! says. It reads the history of the device without lock, off the frame: the service point that
//! writes it never waits for it.

use t3dd_collections::NameId;
use t3dd_command::CommandError;

use crate::device::GpuDevice;
use crate::timing::TimedRange;

/// Fixed (format): the labels one call names at most: a bound of what a tool sends, not of the
/// engine, whose labels are as many as its passes.
const LABELS_ARG_MAX: u32 = 256;

/// The images `images` asks, checked against the history of `device`: `None`, every image, when
/// absent.
fn images_asked(device: &GpuDevice, images: Option<u32>) -> Result<Option<usize>, CommandError> {
    let held = device.timing.images_held();
    match images {
        None => Ok(None),
        Some(asked) if asked <= held => Ok(Some(crate::retire::widen(asked))),
        Some(asked) => Err(CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "images {asked} is past the history of the device, {held} images (gpu.timing.range_history_bytes ÷ {place} ÷ gpu.timing.ranges_per_image)",
                asked = asked,
                held = held,
                place = crate::timing::RANGE_PLACE_BYTES;
                hint_command = "setting.get"
            ),
        )),
    }
}

/// The names of `labels`, checked against `name.max_bytes`: `None` when every range is asked
/// (`labels` empty); a label no name has matches no range.
fn labels_asked(labels: &[String]) -> Result<Option<Vec<NameId>>, CommandError> {
    let most = t3dd_collections::name_max_bytes();
    if labels
        .iter()
        .any(|label| label.len() > crate::retire::widen(most))
    {
        return Err(CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "a label is longer than {most} bytes, the longest name (name.max_bytes)",
                most = most;
                hint_command = "setting.get"
            ),
        ));
    }
    if labels.is_empty() {
        return Ok(None);
    }
    Ok(Some(
        labels
            .iter()
            .filter_map(|label| t3dd_collections::find_name(label))
            .collect(),
    ))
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

/// Whether `range` is among `labels`; every range when `None`.
fn named(range: &TimedRange, labels: Option<&[NameId]>) -> bool {
    labels.is_none_or(|labels| labels.contains(&range.label.0))
}

/// The key of the image of `range`: its output and its number.
fn image_key(range: &TimedRange) -> Option<(u32, u64)> {
    range.image.map(|image| (image.submitter, image.number.0))
}

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_collections::FastMap;
    use t3dd_command::{CommandError, ObserveCtx};

    use super::{LABELS_ARG_MAX, image_key, images_asked, labels_asked, line_of, named};
    use crate::commands::memory::observe_device;
    use crate::settings::timing::{HISTORY_IMAGES_HIGHEST, TimingScopes};
    use crate::timing::{TickPeriod, TimedRange};

    /// The arguments of `gpu.timing.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.timing_get_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingGetArgs {
        /// The last images to say, at most the images the history of the ranges holds; every
        /// image it holds when absent.
        #[reflect(range(1..=HISTORY_IMAGES_HIGHEST))]
        pub(crate) images: Option<u32>,
        /// Only the ranges of these labels, each at most `name.max_bytes` long; every range
        /// when empty.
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
        /// Its output, the number of its stage: each output numbers its own images.
        pub(crate) output: u32,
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
        /// The calibrations left for a sample wider than
        /// `gpu.timing.calibration_max_deviation_ns`, the calibration before kept.
        pub(crate) calibrations_refused: u64,
        /// The calibrations whose drift passed `gpu.timing.drift_tolerance_ppm`: the stated
        /// period taken back.
        pub(crate) drift_fallbacks: u64,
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
        /// The timestamps the realization lost, with the rest of their submission.
        pub(crate) lost_by_realization: u64,
        /// The marks of images not noted: their ranges carry no image.
        pub(crate) marks_lost: u64,
        /// The places of outputs taken again, `gpu.timing.outputs` full.
        pub(crate) outputs_replaced: u64,
        /// The images the history of the ranges holds.
        pub(crate) images_held: u32,
        /// The time of the card of the last image of any output (its outer ranges on the main
        /// queue); absent before the first.
        pub(crate) last_image_gpu_ns: Option<u64>,
        /// The images, oldest first.
        pub(crate) images: Vec<TimingImage>,
        /// The ranges of the submissions outside an image (background work), oldest first: the
        /// last `images` × `gpu.timing.ranges_per_image` when `images` is given, all otherwise.
        pub(crate) outside_images: Vec<TimingRangeLine>,
    }

    /// The times of the card by range and by image, on the engine's clock, and its calibration.
    ///
    /// The ranges of timing the history holds (`gpu.timing.range_history_bytes`), grouped by
    /// the image of the conductor that ran them (its output and its number), oldest first: the
    /// last `images` only when given, every image otherwise; only those of `labels` when
    /// given; each with its label, queue, depth, beginning and end on the monotonic clock of
    /// the engine. The ranges of submissions outside an image apart, as many as `images` images
    /// hold when given. Then what the calibration of the clock of the card says (carried or
    /// not, count, refusals, drift and its fallbacks, deviation, period), the ranges kept,
    /// dropped and lost, and the time of the card of the last image. Read without lock, off
    /// the frame.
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
        let labels = labels_asked(&args.labels)?;
        let labels = labels.as_deref();
        observe_device(ctx, |device| {
            let images = images_asked(device, args.images)?;
            let main = device.queues().native(crate::queue::QueueRole::Main);
            // First the cut: the images the history holds, and the ranges outside an image.
            // Each image key with its place in the order first seen, oldest first.
            let mut keys: Vec<(u32, u64)> = Vec::new();
            let mut order: FastMap<(u32, u64), usize> = FastMap::default();
            let mut outside_count = 0_usize;
            device.read_timed_ranges(|range: TimedRange| {
                if !named(&range, labels) {
                    return;
                }
                match image_key(&range) {
                    Some(key) => {
                        let next = keys.len();
                        if *order.entry(key).or_insert(next) == next {
                            keys.push(key);
                        }
                    }
                    None => outside_count += 1,
                }
            });
            let kept_from = images.map_or(0, |images| keys.len().saturating_sub(images));
            let kept = keys.get(kept_from..).unwrap_or(&[]);
            let outside_most = images.map_or(usize::MAX, |images| {
                images.saturating_mul(crate::retire::widen(device.timing.ranges_per_image()))
            });
            let mut outside_skip = outside_count.saturating_sub(outside_most);
            // Then only the images kept are built.
            let mut grouped: Vec<TimingImage> = kept
                .iter()
                .map(|&(output, image)| TimingImage {
                    output,
                    image,
                    ..TimingImage::default()
                })
                .collect();
            let mut outside: Vec<TimingRangeLine> =
                Vec::with_capacity(outside_count.min(outside_most));
            device.read_timed_ranges(|range: TimedRange| {
                if !named(&range, labels) {
                    return;
                }
                let Some(key) = image_key(&range) else {
                    if outside_skip > 0 {
                        outside_skip -= 1;
                    } else if outside.len() < outside_most {
                        outside.push(line_of(&range));
                    }
                    return;
                };
                let Some(image) = order
                    .get(&key)
                    .and_then(|place| place.checked_sub(kept_from))
                    .and_then(|place| grouped.get_mut(place))
                else {
                    return;
                };
                if range.depth == 0 && range.queue == main {
                    image.gpu_ns = image.gpu_ns.saturating_add(range.nanos());
                }
                image.ranges.push(line_of(&range));
            });
            let counts = device.timing_counts();
            Ok(TimingResult {
                scopes: device.timing.scopes(),
                calibration_carried: counts.calibration_carried,
                calibrations: counts.calibrations,
                calibrations_refused: counts.calibrations_refused,
                drift_fallbacks: counts.drift_fallbacks,
                drift_ppb: counts.drift_ppb,
                deviation_ns: counts.deviation_ns,
                tick_ns: TickPeriod::of_fixed(counts.period_fixed).nanos(),
                ranges_kept: counts.ranges,
                dropped: counts.dropped,
                lost_by_realization: counts.lost_by_realization,
                marks_lost: counts.marks_lost,
                outputs_replaced: counts.outputs_replaced,
                images_held: device.timing.images_held(),
                last_image_gpu_ns: device.last_image_gpu_time().map(|image| image.gpu_ns),
                images: grouped,
                outside_images: outside,
            })
        })
    }
}

pub(crate) use set::SET;
