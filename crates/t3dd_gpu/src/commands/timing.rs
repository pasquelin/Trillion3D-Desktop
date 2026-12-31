//! The command `gpu.timing.get` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9, §3.21): the times of the card by range
//! and by image, on the monotonic clock of the engine, and what the calibration of its clock
//! says. It reads the history of the device without lock, off the frame: the service point that
//! writes it never waits for it.

use std::collections::VecDeque;

use t3dd_base::FrameIndex;
use t3dd_collections::{FastMap, NameId};
use t3dd_command::CommandError;

use crate::backend::objects::NativeQueue;
use crate::device::GpuDevice;
use crate::timing::{NumberedImage, TimedRange};

/// Fixed (format): the labels one call names at most: a bound of what a tool sends, not of the
/// engine, whose labels are as many as its passes.
const LABELS_ARG_MAX: u32 = 256;

/// The images `images` asks, checked against `gpu.timing.history_images` as `device` carries
/// it: `None`, every image, when absent.
fn images_asked(device: &GpuDevice, images: Option<u32>) -> Result<Option<usize>, CommandError> {
    let most = device.timing.history_images();
    match images {
        None => Ok(None),
        Some(asked) if asked <= most => Ok(Some(crate::retire::widen(asked))),
        Some(asked) => Err(CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "images {asked} is past the history of the device, {most} images (gpu.timing.history_images)",
                asked = asked,
                most = most;
                hint_command = "setting.get"
            ),
        )),
    }
}

/// The names of `labels`: `None` when every range is asked (`labels` empty). Each label is
/// looked for among the names first; one no name has matches no range, and is refused only when
/// it is longer than `name.max_bytes`, which no name can be.
fn labels_asked(labels: &[String]) -> Result<Option<Vec<NameId>>, CommandError> {
    if labels.is_empty() {
        return Ok(None);
    }
    let most = t3dd_collections::name_max_bytes();
    let mut names = Vec::with_capacity(labels.len());
    for label in labels {
        if let Some(name) = t3dd_collections::find_name(label) {
            names.push(name);
        } else if label.len() > crate::retire::widen(most) {
            return Err(CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "a label is longer than {most} bytes, the longest name (name.max_bytes)",
                    most = most;
                    hint_command = "setting.get"
                ),
            ));
        }
    }
    Ok(Some(names))
}

/// `range`, numbered `sequence` in the history, as `gpu.timing.get` says it.
fn line_of(sequence: u64, range: &TimedRange) -> set::TimingRangeLine {
    set::TimingRangeLine {
        sequence,
        label: range.label.0.text().to_owned(),
        queue: range.queue.0,
        value: range.value,
        depth: range.depth,
        begin_ns: range.begin.0,
        end_ns: range.end.0,
        gpu_ns: range.nanos(),
        timed: range.untimed.is_none(),
        untimed: range.untimed,
    }
}

/// Whether `range` is of an image of the stage `output`; of any when none is asked.
fn of_output(range: &TimedRange, output: Option<u32>) -> bool {
    output.is_none_or(|output| {
        range
            .image
            .is_some_and(|image| u32::from(image.output) == output)
    })
}

/// Whether `range` is among `labels`; every range when `None`.
fn named(range: &TimedRange, labels: Option<&[NameId]>) -> bool {
    labels.is_none_or(|labels| labels.contains(&range.label.0))
}

/// The key of the image of `range`: its output for its whole life and its number.
fn image_key(range: &TimedRange) -> Option<(u64, u64)> {
    range
        .image
        .map(|image| (image.output_key(), image.number.0))
}

/// The cut of `gpu.timing.get`, made as the history is read, in one reading over a fixed
/// window: it keeps only what it answers. The images are taken in the order their first range
/// is read, the last `images` kept (every one when `images` is absent): past them, the oldest
/// kept is let go, and a later range of an image let go is never taken for a new one (its
/// output numbers its images upward). Each image kept sums its ranges of the outer depth on
/// `main`, its time of the card; the ranges outside an image keep the last `outside_most`.
struct ImageCut {
    /// The images asked, every one when absent.
    images: Option<usize>,
    /// The ranges outside an image kept at most.
    outside_most: usize,
    /// The native queue of the main queue.
    main: NativeQueue,
    /// The images kept, with their key, oldest first.
    kept: VecDeque<((u64, u64), set::TimingImage)>,
    /// The rank of each image kept among the images taken.
    ranks: FastMap<(u64, u64), usize>,
    /// The images let go: the rank of the oldest kept.
    let_go: usize,
    /// The highest number of an image let go, by the identity of its output.
    let_go_numbers: FastMap<u64, u64>,
    /// The last ranges outside an image.
    outside: VecDeque<set::TimingRangeLine>,
}

impl ImageCut {
    /// A cut of the last `images` and the last `outside_most` ranges outside an image, the
    /// ranges of the outer depth on `main` timing an image; room reserved for what it keeps,
    /// bounded by `places`, the ranges the history holds.
    fn new(images: Option<usize>, outside_most: usize, main: NativeQueue, places: usize) -> Self {
        let kept = images.map_or(0, |images| images.min(places));
        Self {
            images,
            outside_most,
            main,
            kept: VecDeque::with_capacity(kept),
            ranks: FastMap::with_capacity_and_hasher(kept, Default::default()),
            let_go: 0,
            let_go_numbers: FastMap::default(),
            outside: VecDeque::with_capacity(outside_most.min(places)),
        }
    }

    /// Takes `range`, numbered `sequence` in the history, read now.
    fn take(&mut self, sequence: u64, range: &TimedRange) {
        let Some(key) = image_key(range) else {
            if self.outside_most == 0 {
                return;
            }
            if self.outside.len() == self.outside_most {
                self.outside.pop_front();
            }
            self.outside.push_back(line_of(sequence, range));
            return;
        };
        let rank = match self.ranks.get(&key) {
            Some(rank) => *rank,
            None => {
                let (output, number) = key;
                if self
                    .let_go_numbers
                    .get(&output)
                    .is_some_and(|highest| number <= *highest)
                {
                    return;
                }
                if self.images.is_some_and(|most| self.kept.len() >= most) {
                    self.let_go_oldest();
                }
                let rank = self.let_go + self.kept.len();
                let image = NumberedImage::of_key(output, FrameIndex(number));
                self.ranks.insert(key, rank);
                self.kept.push_back((
                    key,
                    set::TimingImage {
                        output: u32::from(image.output),
                        generation: image.generation,
                        image: number,
                        complete: true,
                        ..set::TimingImage::default()
                    },
                ));
                rank
            }
        };
        let Some((_, image)) = rank
            .checked_sub(self.let_go)
            .and_then(|place| self.kept.get_mut(place))
        else {
            return;
        };
        crate::timing::card::add_nanos(&mut image.gpu_ns, range.image_nanos(self.main));
        image.ranges.push(line_of(sequence, range));
    }

    /// Lets the oldest image kept go.
    fn let_go_oldest(&mut self) {
        let Some(((output, number), _)) = self.kept.pop_front() else {
            return;
        };
        self.ranks.remove(&(output, number));
        self.let_go += 1;
        let highest = self.let_go_numbers.entry(output).or_insert(number);
        *highest = (*highest).max(number);
    }

    /// For the tests: the images and the ranges outside an image kept now.
    #[cfg(test)]
    fn held(&self) -> (usize, usize, usize) {
        (self.kept.len(), self.ranks.len(), self.outside.len())
    }

    /// The page of the answer: the images kept, oldest first, and the ranges outside an image
    /// kept, oldest first, at most `limit` ranges in all (`command.list_limit`), the newest in
    /// the history. Past it, the older ranges are left to the next page: `next_before` is the
    /// number of the oldest range answered, which a call gives back as `before` to read them;
    /// an image that lost ranges to the cut says it is not complete, its time of the card still
    /// counting every range read; an image left without a range is not answered. 0 when nothing
    /// is cut.
    fn finish(self, limit: usize) -> AnswerPage {
        let mut images: Vec<set::TimingImage> =
            self.kept.into_iter().map(|(_, image)| image).collect();
        let mut outside: Vec<set::TimingRangeLine> = self.outside.into();
        let answered = outside.len() + images.iter().map(|image| image.ranges.len()).sum::<usize>();
        let Some(drop) = answered.checked_sub(limit).filter(|drop| *drop > 0) else {
            return AnswerPage {
                images,
                outside,
                next_before: 0,
            };
        };
        // The number of the oldest range kept: the `limit`-th newest, chosen in linear time.
        let mut numbers: Vec<u64> = outside
            .iter()
            .chain(images.iter().flat_map(|image| image.ranges.iter()))
            .map(|line| line.sequence)
            .collect();
        let (_, oldest_kept, _) = numbers.select_nth_unstable(drop);
        let oldest_kept = *oldest_kept;
        outside.retain(|line| line.sequence >= oldest_kept);
        for image in &mut images {
            let before = image.ranges.len();
            image.ranges.retain(|line| line.sequence >= oldest_kept);
            image.complete = image.ranges.len() == before;
        }
        images.retain(|image| !image.ranges.is_empty());
        AnswerPage {
            images,
            outside,
            next_before: oldest_kept,
        }
    }
}

/// What a page of `gpu.timing.get` answers of the ranges: the images, the ranges outside an
/// image, and the `before` of the next page, 0 when nothing is left.
struct AnswerPage {
    images: Vec<set::TimingImage>,
    outside: Vec<set::TimingRangeLine>,
    next_before: u64,
}

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{CommandError, ObserveCtx};

    use super::{ImageCut, LABELS_ARG_MAX, images_asked, labels_asked, named, of_output};
    use crate::commands::memory::observe_device;
    use crate::settings::timing::{HISTORY_IMAGES_HIGHEST, TimingScopes};
    use crate::timing::{TickPeriod, TimedRange, Untimed};

    /// The arguments of `gpu.timing.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.timing_get_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingGetArgs {
        /// The last images to say, at most `gpu.timing.history_images`; every image the history
        /// holds when absent. Past what the history holds (its ceiling cut it), what it holds.
        #[reflect(range(1..=HISTORY_IMAGES_HIGHEST))]
        pub(crate) images: Option<u32>,
        /// Only the ranges of these labels, each at most `name.max_bytes` long; every range
        /// when empty.
        #[reflect(length(0..=LABELS_ARG_MAX))]
        pub(crate) labels: Vec<String>,
        /// The most ranges answered, in the images and outside them together:
        /// `command.list_limit` when 0 or absent, at most `command.list_limit_max`. Past it,
        /// the newest are answered and `next_before` reads the older ones.
        pub(crate) limit: u32,
        /// Only the ranges numbered before this one in the history: the `next_before` of a page
        /// before; 0 or absent, from the newest. A resize of the history numbers its ranges
        /// anew: a page read across one starts again from the newest.
        pub(crate) before: u64,
        /// Only the images of the stage of this number, as `present.status` and `frame.status` give
        /// it, and no range outside an image; those of every stage when absent.
        pub(crate) output: Option<u32>,
    }

    /// One range of timing, as `gpu.timing.get` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.timing_range", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingRangeLine {
        /// Its number in the history, what `before` names.
        pub(crate) sequence: u64,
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
        /// Its length; none when the card did not time it (`timed`).
        pub(crate) gpu_ns: Option<u64>,
        /// Whether the card timed it apart from its neighbours; false, `untimed` says why.
        pub(crate) timed: bool,
        /// Why the card did not time it: `inside_render_pass`, it lies between two draws of a render
        /// pass that the card dates as a whole, and `gpu.timing.split_passes` has the passes cut
        /// there, for a measure; `whole_submission`, the card gives the time of each submission
        /// alone. Absent when it timed it.
        pub(crate) untimed: Option<Untimed>,
    }

    /// The ranges of one image of the conductor, as `gpu.timing.get` says them.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.timing_image", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingImage {
        /// Its output, the place of its stage: each output numbers its own images.
        pub(crate) output: u32,
        /// The generation of the place of its stage: a stage that took the place again has a
        /// higher one.
        pub(crate) generation: u32,
        /// The number the conductor gave it.
        pub(crate) image: u64,
        /// The nanoseconds of its ranges of the outer depth on the main queue that the card timed:
        /// its time of the card; none without such a range among those asked.
        pub(crate) gpu_ns: Option<u64>,
        /// Its ranges, in the order the card ended them.
        pub(crate) ranges: Vec<TimingRangeLine>,
        /// Whether every range of it read is in this page; false, its older ones are in the
        /// next (`next_before`), and `gpu_ns` still counts them.
        pub(crate) complete: bool,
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
        /// Whether the card gives no time at all: its realization refused to calibrate its clock, and
        /// is asked no more. False while it was not asked, or its samples were too wide.
        pub(crate) gives_no_time: bool,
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
        /// Whether `gpu.timing.range_history_bytes` cut the history the settings ask
        /// (`gpu.timing.history_images` × `gpu.timing.ranges_per_image`): it holds fewer images.
        pub(crate) history_capped: bool,
        /// The sizes of the history that ceiling cut since the opening.
        pub(crate) history_cuts: u64,
        /// The time of the card of the last image of any output (its outer ranges on the main
        /// queue); absent before the first.
        pub(crate) last_image_gpu_ns: Option<u64>,
        /// The images, oldest first.
        pub(crate) images: Vec<TimingImage>,
        /// The ranges of the submissions outside an image (background work), oldest first: the
        /// last `images` × `gpu.timing.ranges_per_image` when `images` is given, all otherwise.
        pub(crate) outside_images: Vec<TimingRangeLine>,
        /// The `before` that reads the ranges older than this page, cut by `limit`; 0 when the
        /// page holds every range asked.
        pub(crate) next_before: u64,
    }

    /// The times of the card by range and by image, on the engine's clock, and its calibration.
    ///
    /// The ranges of timing the history holds (`gpu.timing.history_images` ×
    /// `gpu.timing.ranges_per_image`, at most `gpu.timing.range_history_bytes`), grouped by
    /// the image of the conductor that ran them (its output and its number), oldest first: the
    /// last `images` only when given, every image otherwise; only those of `labels` when
    /// given; each with its label, queue, depth, beginning and end on the monotonic clock of
    /// the engine; only those of the stage `output` when given. The ranges of submissions outside
    /// an image apart, as many as `images` images hold when given. Then what the calibration of
    /// the clock of the card says (carried or not, count, refusals, drift and its fallbacks,
    /// deviation, period), the ranges kept, dropped and lost, and the time of the card of the last
    /// image. At most `limit` ranges (`command.list_limit`), the newest: past it, `next_before` is
    /// given back as `before` to read the older ones. Read without lock, off the frame.
    #[command(
        name = "gpu.timing.get",
        when_module_off = answers_blocked,
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        example(args = "{}"),
        example(args = "{\"images\":4,\"labels\":[\"render.main\"]}"),
        example(args = "{\"limit\":200,\"before\":5000}"),
    )]
    pub(crate) fn gpu_timing_get(
        args: &TimingGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<TimingResult, CommandError> {
        let labels = labels_asked(&args.labels)?;
        let labels = labels.as_deref();
        let limit = crate::retire::widen(ctx.registry().page_limit(args.limit));
        observe_device(ctx, |device| {
            let images = images_asked(device, args.images)?;
            let main = device.queues().native(crate::queue::QueueRole::Main);
            let per_image = crate::retire::widen(device.timing.ranges_per_image());
            let places = device.timing.history_places();
            let outside_most = images.map_or(usize::MAX, |images| images.saturating_mul(per_image));
            // One reading of the history, over a window fixed when it starts, cut as it is
            // read: only the images and the ranges answered are kept.
            let mut cut = ImageCut::new(images, outside_most, main, places);
            device.read_timed_ranges(args.before, |sequence, range: TimedRange| {
                if named(&range, labels) && of_output(&range, args.output) {
                    cut.take(sequence, &range);
                }
            });
            let page = cut.finish(limit);
            let counts = device.timing_counts();
            Ok(TimingResult {
                scopes: device.timing.scopes(),
                calibration_carried: counts.calibration_carried,
                gives_no_time: counts.gives_no_time,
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
                images_held: counts.images_held,
                history_capped: counts.history_capped,
                history_cuts: counts.history_cuts,
                last_image_gpu_ns: device.last_image_gpu_time().map(|image| image.gpu_ns),
                images: page.images,
                outside_images: page.outside,
                next_before: page.next_before,
            })
        })
    }
}

pub(crate) use set::SET;

#[cfg(test)]
mod tests {
    use t3dd_base::{FrameIndex, Nanos};

    use super::{AnswerPage, ImageCut, images_asked, labels_asked, of_output};
    use crate::backend::DeviceOptions;
    use crate::backend::objects::NativeQueue;
    use crate::settings::timing::GpuTimingSettings;
    use crate::tape::format::TimingLabel;
    use crate::timing::{NumberedImage, TimedRange, Untimed};

    /// The cut of `ranges`, read in that order.
    fn images_of(
        ranges: &[TimedRange],
        images: Option<usize>,
        outside_most: usize,
        main: NativeQueue,
    ) -> (
        Vec<super::set::TimingImage>,
        Vec<super::set::TimingRangeLine>,
    ) {
        let mut cut = ImageCut::new(images, outside_most, main, ranges.len());
        for (sequence, range) in (1..).zip(ranges) {
            cut.take(sequence, range);
        }
        let page = cut.finish(usize::MAX);
        assert_eq!(page.next_before, 0, "nothing cut");
        (page.images, page.outside)
    }

    /// A range of `image` on `queue` at `depth`, from `begin` to `end`.
    fn range(
        image: Option<NumberedImage>,
        queue: u32,
        depth: u32,
        (begin, end): (u64, u64),
    ) -> TimedRange {
        let label = t3dd_collections::intern("gpu.test.command")
            .unwrap_or_else(|error| panic!("a label: {error:?}"));
        TimedRange {
            label: TimingLabel(label),
            queue: NativeQueue(queue),
            value: 1,
            image,
            depth,
            begin: Nanos(begin),
            end: Nanos(end),
            untimed: None,
        }
    }

    #[test]
    fn the_images_are_cut_and_built_from_the_same_reading() {
        let main = NativeQueue(0);
        let first = NumberedImage {
            output: 7,
            generation: 1,
            number: FrameIndex(1),
        };
        // The stage that took the place of the output again: another image, same number.
        let again = NumberedImage {
            generation: 2,
            ..first
        };
        let ranges = [
            range(Some(first), 0, 0, (0, 10)),
            range(None, 1, 0, (0, 1)),
            range(Some(first), 0, 1, (2, 4)),
            range(Some(again), 0, 0, (20, 25)),
            range(Some(again), 1, 0, (20, 40)),
            range(None, 1, 0, (30, 31)),
        ];
        let (images, outside) = images_of(&ranges, None, usize::MAX, main);
        let said: Vec<_> = images
            .iter()
            .map(|image| (image.output, image.generation, image.image, image.gpu_ns))
            .collect();
        assert_eq!(said, [(7, 1, 1, Some(10)), (7, 2, 1, Some(5))]);
        assert_eq!(
            images.iter().map(|image| image.ranges.len()).sum::<usize>(),
            4
        );
        assert_eq!(outside.len(), 2);
        // The last image only, and the last range outside an image.
        let (images, outside) = images_of(&ranges, Some(1), 1, main);
        let said: Vec<_> = images
            .iter()
            .map(|image| (image.generation, image.gpu_ns, image.ranges.len()))
            .collect();
        assert_eq!(said, [(2, Some(5), 2)]);
        assert_eq!(
            outside.iter().map(|line| line.begin_ns).collect::<Vec<_>>(),
            [30]
        );
    }

    /// The images asked of one stage are its own, however many another drew since: of two stages, the
    /// last image of the slower one is answered. Fault to see failing: its images pushed out by those
    /// of the other.
    #[test]
    fn the_images_asked_of_a_stage_are_its_own() {
        let main = NativeQueue(0);
        let of = |output, number| {
            let image = NumberedImage {
                output,
                generation: 1,
                number: FrameIndex(number),
            };
            range(Some(image), 0, 0, (0, number))
        };
        let mut ranges = vec![of(7, 3)];
        ranges.extend((1..5).map(|number| of(2, number)));
        ranges.push(range(None, 1, 0, (0, 1)));
        let read = |output| {
            let mut asked = ranges.clone();
            asked.retain(|range| of_output(range, output));
            let (images, outside) = images_of(&asked, Some(1), 1, main);
            let said: Vec<_> = images
                .iter()
                .map(|image| (image.output, image.image))
                .collect();
            (said, outside.len())
        };
        assert_eq!(read(Some(7)), (vec![(7, 3)], 0));
        assert_eq!(read(Some(2)), (vec![(2, 4)], 0));
        assert_eq!(read(Some(9)), (Vec::new(), 0));
        assert_eq!(read(None), (vec![(2, 4)], 1));
    }

    /// A range the card did not time has no length, and an image of such ranges alone no time of the
    /// card; beside a range it timed, it adds nothing. It says why, and the range timed says nothing.
    /// Fault to see failing: a zero said for both; the reason left out.
    #[test]
    fn a_range_not_timed_gives_no_time() {
        let image = |number| NumberedImage {
            output: 1,
            generation: 1,
            number: FrameIndex(number),
        };
        let untimed = |number| TimedRange {
            untimed: Some(Untimed::InsideRenderPass),
            ..range(Some(image(number)), 0, 0, (10, 10))
        };
        let ranges = [untimed(1), range(Some(image(2)), 0, 0, (0, 10)), untimed(2)];
        let (images, _) = images_of(&ranges, None, usize::MAX, NativeQueue(0));
        let said: Vec<_> = images
            .iter()
            .map(|image| {
                let lengths: Vec<_> = image.ranges.iter().map(|line| line.gpu_ns).collect();
                (image.gpu_ns, lengths)
            })
            .collect();
        assert_eq!(said, [(None, vec![None]), (Some(10), vec![Some(10), None])]);
        let whys: Vec<_> = images
            .iter()
            .flat_map(|image| &image.ranges)
            .map(|line| (line.timed, line.untimed))
            .collect();
        let why = Some(Untimed::InsideRenderPass);
        assert_eq!(whys, [(false, why), (true, None), (false, why)]);
    }

    #[test]
    fn the_cut_keeps_only_what_it_answers_while_it_reads() {
        let main = NativeQueue(0);
        let image = |number| NumberedImage {
            output: 3,
            generation: 1,
            number: FrameIndex(number),
        };
        let mut cut = ImageCut::new(Some(2), 3, main, 1_000);
        for number in 0..100 {
            for (rank, (depth, begin)) in (0..).zip([(0, 0), (1, 1), (0, 5)]) {
                cut.take(
                    number * 4 + rank,
                    &range(Some(image(number)), 0, depth, (begin, begin + 2)),
                );
            }
            cut.take(number * 4 + 3, &range(None, 1, 0, (number, number + 1)));
            let (images, keys, outside) = cut.held();
            assert!(
                images <= 2 && keys <= 2 && outside <= 3,
                "{images} {keys} {outside}"
            );
        }
        // A late range of an image let go: never taken for a new image.
        cut.take(400, &range(Some(image(10)), 1, 0, (0, 9)));
        let page = cut.finish(usize::MAX);
        let (images, outside) = (page.images, page.outside);
        let said: Vec<_> = images
            .iter()
            .map(|image| (image.image, image.gpu_ns, image.ranges.len()))
            .collect();
        assert_eq!(said, [(98, Some(4), 3), (99, Some(4), 3)]);
        assert_eq!(
            outside.iter().map(|line| line.begin_ns).collect::<Vec<_>>(),
            [97, 98, 99]
        );
    }

    /// The answer bound by `command.list_limit`: the newest ranges kept, the image cut at the
    /// edge said not complete with the time of all its ranges, an image left empty not
    /// answered, and the number of the oldest range answered given to read the next page; the
    /// next page, read before it, holds the rest, and nothing is lost between the two. Fault
    /// seen failing: the whole history answered whatever its size.
    #[test]
    fn the_answer_is_bound_by_the_list_limit_and_reads_on_before() {
        let main = NativeQueue(0);
        let image = |number| NumberedImage {
            output: 1,
            generation: 1,
            number: FrameIndex(number),
        };
        // Three images of three ranges, and a range outside an image after each: 12 ranges,
        // numbered 1 to 12.
        let mut ranges = Vec::new();
        for number in 0..3 {
            for begin in 0..3 {
                ranges.push(range(Some(image(number)), 0, 0, (begin, begin + 1)));
            }
            ranges.push(range(None, 1, 0, (number, number + 1)));
        }
        let page_of = |before: u64, limit: usize| {
            let mut cut = ImageCut::new(None, usize::MAX, main, ranges.len());
            for (sequence, range) in (1..).zip(&ranges) {
                if before == 0 || sequence < before {
                    cut.take(sequence, range);
                }
            }
            cut.finish(limit)
        };
        let numbers = |page: &AnswerPage| {
            let mut numbers: Vec<u64> = page
                .outside
                .iter()
                .chain(page.images.iter().flat_map(|image| image.ranges.iter()))
                .map(|line| line.sequence)
                .collect();
            numbers.sort_unstable();
            numbers
        };
        let images = |page: &AnswerPage| -> Vec<_> {
            page.images
                .iter()
                .map(|image| {
                    (
                        image.image,
                        image.complete,
                        image.gpu_ns,
                        image.ranges.len(),
                    )
                })
                .collect()
        };
        // Image 0 is 1 to 3, then 4 outside; image 1, 5 to 7, then 8; image 2, 9 to 11, then 12.
        let first = page_of(0, 6);
        assert_eq!(numbers(&first), [7, 8, 9, 10, 11, 12]);
        assert_eq!(first.next_before, 7);
        // Image 1 lost two of its ranges to the cut, its time still counting the three read.
        assert_eq!(
            images(&first),
            [(1, false, Some(3), 1), (2, true, Some(3), 3)]
        );
        // The next page, before 7: the rest, nothing lost, nothing cut.
        let second = page_of(first.next_before, 6);
        assert_eq!(numbers(&second), [1, 2, 3, 4, 5, 6]);
        assert_eq!(second.next_before, 0, "the last page");
        assert_eq!(
            images(&second),
            [(0, true, Some(3), 3), (1, true, Some(2), 2)]
        );
        // A limit that leaves an image without a range: that image is not answered.
        let narrow = page_of(0, 2);
        assert_eq!(numbers(&narrow), [11, 12]);
        assert_eq!(images(&narrow), [(2, false, Some(3), 1)]);
    }

    #[test]
    fn the_images_asked_are_bound_by_the_images_of_the_history_setting() {
        let device = crate::retire::tests::device(&DeviceOptions::default());
        // The default: 2 000 images, whatever the ceiling holds.
        assert_eq!(images_asked(&device, Some(2_000)).ok(), Some(Some(2_000)));
        assert!(images_asked(&device, Some(2_001)).is_err());
        assert_eq!(images_asked(&device, None).ok(), Some(None));
        // Carried: the bound follows it, even while the ceiling cuts the history.
        let resized = device.timing.carry(&GpuTimingSettings {
            history_images: 120,
            range_history_bytes: 65_536,
            ..GpuTimingSettings::default()
        });
        assert!(resized, "a size asked anew");
        assert_eq!(images_asked(&device, Some(120)).ok(), Some(Some(120)));
        assert!(images_asked(&device, Some(121)).is_err());
    }

    #[test]
    fn a_label_is_looked_for_before_its_length_is_refused() {
        let known = "gpu.test.command.label";
        let name =
            t3dd_collections::intern(known).unwrap_or_else(|error| panic!("a label: {error:?}"));
        let most = crate::retire::widen(t3dd_collections::name_max_bytes());
        assert_eq!(
            labels_asked(&[known.to_owned(), "gpu.test.no.such.label".to_owned()]).ok(),
            Some(Some(vec![name]))
        );
        assert!(labels_asked(&["a".repeat(most + 1)]).is_err());
        assert_eq!(labels_asked(&[]).ok(), Some(None));
    }
}
