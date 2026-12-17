//! The history of the images of each output stage (`docs/design/frame.md` amendment 14 point
//! 128 (c), amendment 17 point 157 (a)): one record of ten words per image, written when the
//! image comes back, in a ring reserved when the stage is added for `frame.history.span_ms` of
//! images at `frame.history.image_rate_ceiling_hz`, never grown when the rate of the images
//! changes.

use core::num::NonZeroUsize;

use t3dd_base::{MS_PER_SECOND, Nanos};
use t3dd_collections::FixedRecord;

use crate::cadence::CadenceCase;

/// Fixed (format): the word of a value absent from a record.
const ABSENT: u64 = u64::MAX;

/// What the head node of an image says of the instant it shows (`ImageInput::note_shown`): the
/// delay of display D, where the instant falls in its step, the case of the cadences of the
/// stage, and the changes of that case since the stage was made. A stage whose node says
/// nothing leaves these words absent from the record of the image.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ImageShown {
    /// The delay of display D the instant was placed by, in nanoseconds.
    pub delay_ns: u64,
    /// Where the instant falls in the step that holds it, from 0 to 1 (α).
    pub fraction: f64,
    /// The case of the cadences the image was drawn in.
    pub case: CadenceCase,
    /// The changes of case since the stage was made (`OutputCadence::changes`): what
    /// `frame.cadence_changed` follows.
    pub case_changes: u64,
}

/// One record of the history of the images of a stage (`t3dd.frame.image.v1`, ten words).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct ImageRecord {
    /// The number of the image.
    pub(crate) image: u64,
    /// The instant it started at, on the clock of the engine.
    pub(crate) at: Nanos,
    /// The delay of display D, when its node said it.
    pub(crate) delay_ns: Option<u64>,
    /// Where its instant fell in its step (α), when its node said it.
    pub(crate) fraction: Option<f64>,
    /// The case of the cadences, by its rank, when its node said it.
    pub(crate) case: Option<u8>,
    /// Whether it took no step: it showed nothing new.
    pub(crate) starved: bool,
    /// The slots it took.
    pub(crate) slots: u16,
    /// The steps the stage skipped at it, to show newer ones.
    pub(crate) skipped: u32,
    /// The first step it took, if any.
    pub(crate) first: Option<u64>,
    /// The last step it took, if any.
    pub(crate) last: Option<u64>,
    /// The time of the image on the processor, from its launch to its return.
    pub(crate) cpu_ns: u64,
    /// The time of the image on the graphics card, when the stage said it.
    pub(crate) gpu_ns: Option<u64>,
    /// The time between the starts of this image and of the one before.
    pub(crate) period_ns: u64,
}

/// Fixed (format): the case word of a record whose node said no case.
const NO_CASE: u64 = 0xFF;
/// Fixed (format): the bit of the packed word that says an image starved.
const STARVED_SHIFT: u32 = 8;
/// Fixed (format): where the slots taken begin in the packed word.
const SLOTS_SHIFT: u32 = 9;
/// Fixed (format): where the steps skipped begin in the packed word.
const SKIPPED_SHIFT: u32 = 25;

/// An optional word.
const fn word_of(value: Option<u64>) -> u64 {
    match value {
        Some(value) => value,
        None => ABSENT,
    }
}

/// A word as an optional value.
const fn value_of(word: u64) -> Option<u64> {
    if word == ABSENT { None } else { Some(word) }
}

impl FixedRecord for ImageRecord {
    const WORDS: usize = 10;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let packed = self.case.map_or(NO_CASE, u64::from)
            | (u64::from(self.starved) << STARVED_SHIFT)
            | (u64::from(self.slots) << SLOTS_SHIFT)
            | (u64::from(self.skipped) << SKIPPED_SHIFT);
        let words = [
            self.image,
            self.at.0,
            word_of(self.delay_ns),
            word_of(self.fraction.map(f64::to_bits)),
            packed,
            word_of(self.first),
            word_of(self.last),
            self.cpu_ns,
            word_of(self.gpu_ns),
            self.period_ns,
        ];
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let word = |at: usize| words.get(at).copied().unwrap_or_default();
        let packed = word(4);
        let case = packed & 0xFF;
        Self {
            image: word(0),
            at: Nanos(word(1)),
            delay_ns: value_of(word(2)),
            fraction: value_of(word(3)).map(f64::from_bits),
            case: (case != NO_CASE).then_some(case as u8),
            starved: (packed >> STARVED_SHIFT) & 1 == 1,
            slots: ((packed >> SLOTS_SHIFT) & 0xFFFF) as u16,
            skipped: (packed >> SKIPPED_SHIFT) as u32,
            first: value_of(word(5)),
            last: value_of(word(6)),
            cpu_ns: word(7),
            gpu_ns: value_of(word(8)),
            period_ns: word(9),
        }
    }
}

/// Fixed (format): the names of the cases of the cadences, by their rank in a record.
pub(crate) const CASE_NAMES: [&str; 5] = [
    "locked",
    "images_per_step",
    "steps_per_image",
    "measured",
    "follow_sim",
];

/// The rank of `case` in a record, the place of its name in `CASE_NAMES`.
pub(crate) const fn case_rank(case: CadenceCase) -> u8 {
    match case {
        CadenceCase::Locked => 0,
        CadenceCase::ImagesPerStep(_) => 1,
        CadenceCase::StepsPerImage(_) => 2,
        CadenceCase::Measured => 3,
        CadenceCase::FollowSim => 4,
    }
}

/// The records a ring of the images of a stage holds for `span_ms` at `ceiling_hz` images a
/// second: ⌈`span_ms` × `ceiling_hz` ÷ 1 000⌉, at least one.
pub(crate) fn images_for(span_ms: u32, ceiling_hz: u32) -> NonZeroUsize {
    let records = (u64::from(span_ms) * u64::from(ceiling_hz)).div_ceil(MS_PER_SECOND);
    usize::try_from(records)
        .ok()
        .and_then(NonZeroUsize::new)
        .unwrap_or(NonZeroUsize::MIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_record_reads_back_whole() {
        let record = ImageRecord {
            image: 7,
            at: Nanos(8),
            delay_ns: Some(9),
            fraction: Some(0.25),
            case: Some(3),
            starved: true,
            slots: u16::MAX,
            skipped: u32::MAX,
            first: Some(10),
            last: Some(11),
            cpu_ns: 12,
            gpu_ns: Some(13),
            period_ns: 14,
        };
        for record in [
            record,
            ImageRecord {
                delay_ns: None,
                fraction: None,
                case: None,
                starved: false,
                first: None,
                last: None,
                gpu_ns: None,
                ..record
            },
        ] {
            let mut words = ImageRecord::EMPTY_WORDS;
            record.to_words(&mut words);
            assert_eq!(ImageRecord::from_words(&words), record);
        }
    }

    #[test]
    fn a_ring_of_images_holds_its_span_at_the_ceiling() {
        assert_eq!(images_for(16_000, 1_000).get(), 16_000);
        assert_eq!(images_for(1_000, 30).get(), 30);
        assert_eq!(images_for(1_001, 30).get(), 31);
    }
}
