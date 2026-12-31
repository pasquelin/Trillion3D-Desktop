//! The times of the card by image and by pass, for the modules that answer with them
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md`
//! §3.21): a copy of what the history holds, made when a command asks, off the image. It waits for
//! nothing of the card: an image it has not ended has no time yet.

use t3dd_collections::{FastMap, FastSet, NameId};

use crate::backend::objects::NativeQueue;
use crate::device::GpuDevice;
use crate::queue::QueueRole;
use crate::settings::timing::TimingScopes;
use crate::timing::{NumberedImage, TimedRange, Untimed};

/// The time of the card of one pass of an image.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CardPass {
    /// The label of its ranges: its name in the graph of rendering.
    pub name: NameId,
    /// Its nanoseconds, every range of it together; `None` when the card timed none apart.
    pub gpu_ns: Option<u64>,
    /// Why the card timed none apart, by its first range; `None` when it has a time.
    pub untimed: Option<Untimed>,
}

/// The times of the card of one image of the conductor.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CardImage {
    /// The image.
    pub image: NumberedImage,
    /// Its nanoseconds: its ranges of the outer depth on the main queue; `None` when the card timed
    /// none of them.
    pub gpu_ns: Option<u64>,
    /// Its passes, in the order the card ended them.
    pub passes: Vec<CardPass>,
}

/// The times of the card a reading found, and what says why some are not there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CardTimes {
    /// `gpu.timing.scopes`.
    pub scopes: TimingScopes,
    /// Whether the card gives no time at all, and is asked no more.
    pub gives_no_time: bool,
    /// Whether the clock of the card was calibrated once: before, no time is read.
    pub calibrated: bool,
    /// The images, in the order the card ended their first range.
    pub images: Vec<CardImage>,
}

impl CardTimes {
    /// The times of `image`.
    pub fn image(&self, image: NumberedImage) -> Option<&CardImage> {
        self.images.iter().find(|held| held.image == image)
    }

    /// Why no image can have a time, whatever the one asked; `None` when the card times and its clock
    /// was read.
    pub fn why_none(&self) -> Option<&'static str> {
        if self.scopes == TimingScopes::Off {
            Some("`gpu.timing.scopes` is off: the graphics card times nothing")
        } else if self.gives_no_time {
            Some("this graphics card gives no time")
        } else if !self.calibrated {
            Some("the clock of the graphics card is not read yet: ask again after some images")
        } else {
            None
        }
    }
}

/// The images being gathered from the ranges of the outer depth.
#[derive(Default)]
struct CardImages {
    images: Vec<CardImage>,
    ranks: FastMap<NumberedImage, usize>,
}

impl CardImages {
    /// Counts `range` in its image, the main queue of the device being `main`; nothing for one inside
    /// another, or outside an image.
    fn take(&mut self, range: &TimedRange, main: NativeQueue) {
        let Some(image) = range.image.filter(|_| range.depth == 0) else {
            return;
        };
        let rank = *self.ranks.entry(image).or_insert_with(|| {
            self.images.push(CardImage {
                image,
                gpu_ns: None,
                passes: Vec::new(),
            });
            self.images.len() - 1
        });
        let held = &mut self.images[rank];
        add_nanos(&mut held.gpu_ns, range.image_nanos(main));
        let name = range.label.0;
        let nanos = range.nanos();
        // A pass recorded in several units has several ranges.
        match held.passes.iter_mut().find(|pass| pass.name == name) {
            Some(pass) => {
                add_nanos(&mut pass.gpu_ns, nanos);
                pass.untimed = pass.untimed.filter(|_| pass.gpu_ns.is_none());
            }
            None => held.passes.push(CardPass {
                name,
                gpu_ns: nanos,
                untimed: range.untimed,
            }),
        }
    }
}

/// The images of one stage of output on one native queue: their ranges follow one another there.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ImageLane {
    output: u16,
    generation: u32,
    queue: NativeQueue,
}

/// A reading of the history, range after range, and the images it cannot time whole.
#[derive(Default)]
struct CardReading {
    found: CardImages,
    /// The number of the last range read.
    previous: Option<u64>,
    /// Whether the history had let ranges go before the first one read.
    lost_first: bool,
    /// The image of the first range read that has one.
    oldest: Option<NumberedImage>,
    /// Whether ranges were written over while they were read.
    has_gap: bool,
    /// The image read last on each lane since the last gap.
    last: FastMap<ImageLane, NumberedImage>,
    /// The images a range may be missing of.
    cut: FastSet<NumberedImage>,
}

impl CardReading {
    /// Reads `range`, numbered `sequence` in the history, and counts it when `wanted` keeps its image.
    /// A number skipped is a range written over while it was read: it was one of the image read last on
    /// its lane, or of the next one there, and neither can be told whole.
    fn read(
        &mut self,
        (sequence, range): (u64, &TimedRange),
        main: NativeQueue,
        wanted: impl Fn(NumberedImage) -> bool,
    ) {
        match self.previous.replace(sequence) {
            // The first range of all is numbered 1.
            None => self.lost_first = sequence > 1,
            Some(previous) if sequence != previous + 1 => {
                self.has_gap = true;
                self.cut.extend(self.last.drain().map(|(_, image)| image));
            }
            Some(_) => {}
        }
        let Some(image) = range.image else {
            return;
        };
        let lane = ImageLane {
            output: image.output,
            generation: image.generation,
            queue: range.queue,
        };
        let is_first = self.last.insert(lane, image).is_none();
        let is_oldest = *self.oldest.get_or_insert(image) == image;
        if (is_first && self.has_gap) || (is_oldest && self.lost_first) {
            self.cut.insert(image);
        }
        if wanted(image) {
            self.found.take(range, main);
        }
    }

    /// The images read whole.
    fn whole(self) -> Vec<CardImage> {
        let mut images = self.found.images;
        images.retain(|held| !self.cut.contains(&held.image));
        images
    }
}

/// Adds `nanos` to `sum`: absent until one is there.
pub(crate) fn add_nanos(sum: &mut Option<u64>, nanos: Option<u64>) {
    if let Some(nanos) = nanos {
        *sum = Some(sum.unwrap_or(0).saturating_add(nanos));
    }
}

impl GpuDevice {
    /// The times of the card of the images `wanted` keeps, among those the history holds
    /// (`gpu.timing.history_images`); the oldest one is left out once the history let ranges go, for
    /// some may have been its own: a time is that of the whole image. So are those on each side of a
    /// range written over during the reading. Off the image: it reads the history without lock, and
    /// never waits for the card.
    pub fn card_times(&self, wanted: impl Fn(NumberedImage) -> bool) -> CardTimes {
        let main = self.queues().native(QueueRole::Main);
        let mut reading = CardReading::default();
        self.read_timed_ranges(0, |sequence, range| {
            reading.read((sequence, &range), main, &wanted);
        });
        let counts = self.timing_counts();
        CardTimes {
            scopes: self.timing.scopes(),
            gives_no_time: counts.gives_no_time,
            calibrated: counts.calibrations > 0,
            images: reading.whole(),
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{FrameIndex, Nanos};

    use super::*;
    use crate::tape::format::TimingLabel;

    /// The units of a pass are one pass; a range the card did not time leaves its pass without a
    /// time, says why, and adds none to the image; one inside another, one on another queue and one outside an
    /// image add nothing to the image. Faults to see failing: a pass given once per unit; a zero for a
    /// pass not timed; the nested range counted twice.
    #[test]
    fn the_passes_of_an_image_are_gathered() {
        let name = |text| {
            t3dd_collections::intern(text).unwrap_or_else(|error| panic!("a label: {error:?}"))
        };
        let (cut, whole, late) = (
            name("gpu.test.cut"),
            name("gpu.test.whole"),
            name("gpu.test.late"),
        );
        let image = |number| NumberedImage {
            output: 3,
            generation: 1,
            number: FrameIndex(number),
        };
        let range = |label, number: Option<u64>, (queue, depth), nanos: Option<u64>| TimedRange {
            label: TimingLabel(label),
            queue: NativeQueue(queue),
            value: 1,
            image: number.map(image),
            depth,
            begin: Nanos(100),
            end: Nanos(100 + nanos.unwrap_or(0)),
            untimed: nanos.is_none().then_some(Untimed::WholeSubmission),
        };
        let mut found = CardImages::default();
        for range in [
            range(cut, Some(5), (0, 0), None),
            range(cut, Some(5), (0, 0), Some(10)),
            range(late, Some(5), (0, 1), Some(4)),
            range(cut, Some(5), (0, 0), Some(20)),
            range(whole, Some(5), (0, 0), None),
            range(late, Some(5), (1, 0), Some(7)),
            range(cut, None, (0, 0), Some(9)),
            range(cut, Some(6), (0, 0), Some(1)),
        ] {
            found.take(&range, NativeQueue(0));
        }
        let pass = |name, gpu_ns: Option<u64>| CardPass {
            name,
            gpu_ns,
            untimed: gpu_ns.is_none().then_some(Untimed::WholeSubmission),
        };
        let expected = [
            CardImage {
                image: image(5),
                gpu_ns: Some(30),
                passes: vec![pass(cut, Some(30)), pass(whole, None), pass(late, Some(7))],
            },
            CardImage {
                image: image(6),
                gpu_ns: Some(1),
                passes: vec![pass(cut, Some(1))],
            },
        ];
        assert_eq!(found.images, expected);
    }

    /// A range written over while it was read leaves out the image it cut and the one after it, on each
    /// queue and for each stage; the others stay, a stage that takes the place again among them. Faults
    /// to see failing: the gap not seen, and an image with a part of its time; the image after the gap
    /// given; the queues taken for one, and the image cut on the other one given.
    #[test]
    fn a_range_written_over_leaves_out_the_images_around_it() {
        let name = t3dd_collections::intern("gpu.test.gap")
            .unwrap_or_else(|error| panic!("a label: {error:?}"));
        let image = |generation, number| NumberedImage {
            output: 3,
            generation,
            number: FrameIndex(number),
        };
        // The ranges in their order: the image of each, and its queue.
        let whole = |ranges: &[(NumberedImage, u32)], lost: &[u64]| -> Vec<(u32, u64)> {
            let mut reading = CardReading::default();
            for (sequence, &(image, queue)) in (1_u64..).zip(ranges) {
                let range = TimedRange {
                    label: TimingLabel(name),
                    queue: NativeQueue(queue),
                    value: 1,
                    image: Some(image),
                    depth: 0,
                    begin: Nanos(100),
                    end: Nanos(110),
                    untimed: None,
                };
                if !lost.contains(&sequence) {
                    reading.read((sequence, &range), NativeQueue(0), |_| true);
                }
            }
            let images = reading.whole().into_iter().map(|held| held.image);
            images
                .map(|held| (held.generation, held.number.0))
                .collect()
        };
        let one = [5, 5, 6, 6, 7, 7, 8, 8].map(|number| (image(1, number), 0));
        assert_eq!(whole(&one, &[]), [(1, 5), (1, 6), (1, 7), (1, 8)]);
        assert_eq!(whole(&one, &[4]), [(1, 5), (1, 8)], "6 is cut, 7 may be");
        assert_eq!(whole(&one, &[3]), [(1, 7), (1, 8)], "6 is cut, 5 may be");
        // The numbers begin again with the next stage of the place.
        let again = [(1, 5), (1, 5), (1, 6), (2, 5), (2, 5), (2, 6)]
            .map(|(generation, number)| (image(generation, number), 0));
        assert_eq!(whole(&again, &[2]), [(2, 6)]);
        // The second queue still runs the image 5 while the first one runs the image 6.
        let two = [
            (5, 0),
            (5, 1),
            (6, 0),
            (5, 1),
            (6, 0),
            (6, 1),
            (7, 0),
            (7, 1),
            (8, 0),
        ]
        .map(|(number, queue)| (image(1, number), queue));
        assert_eq!(whole(&two, &[4]), [(1, 7), (1, 8)]);
    }
}
