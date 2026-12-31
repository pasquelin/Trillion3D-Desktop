//! The history of the images of each output stage
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` and
//! `010-reglages.md` `002-architecture-conducteur-et-lots.md` A14.128 (c), A17.157 (a)): one record of eleven
//! words per image, written when the image comes back, in a ring reserved when the stage is added
//! for `frame.history.span_ms` of images at `frame.history.image_rate_ceiling_hz`, never grown when
//! the rate of the images changes.

use core::num::NonZeroUsize;

use t3dd_base::{MS_PER_SECOND, Nanos};
use t3dd_collections::FixedRecord;

use super::{value_of, word_of};
use crate::cadence::CadenceCase;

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

/// One record of the history of the images of a stage (`t3dd.frame.image.v1`, eleven words).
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
    /// Whether it ended a rest, as its stage said it.
    pub(crate) after_rest: bool,
    /// Whether it shows nothing new of what is measured, as its stage said it.
    pub(crate) aside: bool,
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
    /// The part of it the processor worked, until the image was handed to the graphics card, when the
    /// stage said it.
    pub(crate) cpu_work_ns: Option<u64>,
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
/// Fixed (format): the bit of the packed word that says an image ended a rest, past the 32 of the
/// steps skipped.
const AFTER_REST_SHIFT: u32 = 57;
/// Fixed (format): the bit of the packed word that says an image is of no figure.
const ASIDE_SHIFT: u32 = 58;

/// Fixed (format): the rank of the word of the number of the image in a record of
/// `t3dd.frame.image.v1`.
const IMAGE_WORD_NUMBER: usize = 0;
/// Fixed (format): the rank of the word of the instant an image started at, likewise.
const IMAGE_WORD_AT: usize = 1;
/// Fixed (format): the rank of the word of the delay of display, likewise.
const IMAGE_WORD_DELAY: usize = 2;
/// Fixed (format): the rank of the word of the place of the instant in its step, likewise.
const IMAGE_WORD_FRACTION: usize = 3;
/// Fixed (format): the rank of the packed word (case, starved, slots, skipped, rest, aside), likewise.
const IMAGE_WORD_PACKED: usize = 4;
/// Fixed (format): the rank of the word of the first step taken, likewise.
const IMAGE_WORD_FIRST: usize = 5;
/// Fixed (format): the rank of the word of the last step taken, likewise.
const IMAGE_WORD_LAST: usize = 6;
/// Fixed (format): the rank of the word of the time on the processor, likewise.
const IMAGE_WORD_CPU: usize = 7;
/// Fixed (format): the rank of the word of the time on the graphics card, likewise.
const IMAGE_WORD_GPU: usize = 8;
/// Fixed (format): the rank of the word of the period, likewise.
const IMAGE_WORD_PERIOD: usize = 9;
/// Fixed (format): the rank of the word of the work of the processor, likewise.
const IMAGE_WORD_CPU_WORK: usize = 10;

impl FixedRecord for ImageRecord {
    /// Fixed (format): the words of a record of `t3dd.frame.image.v1`.
    const WORDS: usize = 11;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let packed = self.case.map_or(NO_CASE, u64::from)
            | (u64::from(self.starved) << STARVED_SHIFT)
            | (u64::from(self.slots) << SLOTS_SHIFT)
            | (u64::from(self.skipped) << SKIPPED_SHIFT)
            | (u64::from(self.after_rest) << AFTER_REST_SHIFT)
            | (u64::from(self.aside) << ASIDE_SHIFT);
        let mut words = Self::EMPTY_WORDS;
        words[IMAGE_WORD_NUMBER] = self.image;
        words[IMAGE_WORD_AT] = self.at.0;
        words[IMAGE_WORD_DELAY] = word_of(self.delay_ns);
        words[IMAGE_WORD_FRACTION] = word_of(self.fraction.map(f64::to_bits));
        words[IMAGE_WORD_PACKED] = packed;
        words[IMAGE_WORD_FIRST] = word_of(self.first);
        words[IMAGE_WORD_LAST] = word_of(self.last);
        words[IMAGE_WORD_CPU] = self.cpu_ns;
        words[IMAGE_WORD_GPU] = word_of(self.gpu_ns);
        words[IMAGE_WORD_PERIOD] = self.period_ns;
        words[IMAGE_WORD_CPU_WORK] = word_of(self.cpu_work_ns);
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let word = |at: usize| words.get(at).copied().unwrap_or_default();
        let packed = word(IMAGE_WORD_PACKED);
        let case = packed & 0xFF;
        Self {
            image: word(IMAGE_WORD_NUMBER),
            at: Nanos(word(IMAGE_WORD_AT)),
            delay_ns: value_of(word(IMAGE_WORD_DELAY)),
            fraction: value_of(word(IMAGE_WORD_FRACTION)).map(f64::from_bits),
            case: (case != NO_CASE).then_some(case as u8),
            starved: (packed >> STARVED_SHIFT) & 1 == 1,
            after_rest: (packed >> AFTER_REST_SHIFT) & 1 == 1,
            aside: (packed >> ASIDE_SHIFT) & 1 == 1,
            slots: ((packed >> SLOTS_SHIFT) & 0xFFFF) as u16,
            skipped: (packed >> SKIPPED_SHIFT) as u32,
            first: value_of(word(IMAGE_WORD_FIRST)),
            last: value_of(word(IMAGE_WORD_LAST)),
            cpu_ns: word(IMAGE_WORD_CPU),
            cpu_work_ns: value_of(word(IMAGE_WORD_CPU_WORK)),
            gpu_ns: value_of(word(IMAGE_WORD_GPU)),
            period_ns: word(IMAGE_WORD_PERIOD),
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

/// Fixed (format): the rank of `locked` in a record and in `CASE_NAMES`.
const CASE_LOCKED: u8 = 0;
/// Fixed (format): the rank of `images_per_step`, likewise.
const CASE_IMAGES_PER_STEP: u8 = 1;
/// Fixed (format): the rank of `steps_per_image`, likewise.
const CASE_STEPS_PER_IMAGE: u8 = 2;
/// Fixed (format): the rank of `measured`, likewise.
const CASE_MEASURED: u8 = 3;
/// Fixed (format): the rank of `follow_sim`, likewise.
const CASE_FOLLOW_SIM: u8 = 4;

/// The rank of `case` in a record, the place of its name in `CASE_NAMES`.
pub(crate) const fn case_rank(case: CadenceCase) -> u8 {
    match case {
        CadenceCase::Locked => CASE_LOCKED,
        CadenceCase::ImagesPerStep(_) => CASE_IMAGES_PER_STEP,
        CadenceCase::StepsPerImage(_) => CASE_STEPS_PER_IMAGE,
        CadenceCase::Measured => CASE_MEASURED,
        CadenceCase::FollowSim => CASE_FOLLOW_SIM,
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
            after_rest: true,
            aside: true,
            slots: u16::MAX,
            skipped: u32::MAX,
            first: Some(10),
            last: Some(11),
            cpu_ns: 12,
            cpu_work_ns: Some(5),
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
                after_rest: false,
                aside: false,
                first: None,
                last: None,
                cpu_work_ns: None,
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
