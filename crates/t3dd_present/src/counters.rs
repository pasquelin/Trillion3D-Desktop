//! The counts of an output (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.13, « Les images perdues, comptées par
//! raison »): the images rendered, presented, and those lost, by reason. One
//! writer per field, read by `present.status` without a lock.

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_render_graph::ImageLoss;

/// Why an image was not presented.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LostReason {
    /// No reserve of the card for it.
    NoReserve,
    /// No image of the chain within the bound of an acquisition.
    AcquireTimeout,
    /// Its window was hidden.
    Occluded,
    /// Its surface was being made again; on `copy`, rendered at the size before.
    Recreating,
    /// Refused by the API.
    RejectedByApi,
    /// Replaced before it was shown.
    ReplacedUnseen,
    /// Its notice found no place: a fault, never the ordinary case.
    NoticeRingFull,
    /// A headset image whose retries after `gpu.queue_busy` reached their bound.
    RuntimeQueueBusy,
    /// An image of the device was already lent, a fault of construction; or what a pass reads was
    /// replaced during the image, or was not there yet: the next one takes it.
    ImageOverlap,
    /// The device of the output was closing: the output is rebuilt at the next service point.
    DeviceEnded,
    /// The list of the tapes of the output was lost after a fault of a node: the output is
    /// rebuilt at the next service point.
    ImageAborted,
}

t3dd_base::define_choice_table!(pub(crate) LostReason {
    NoReserve,
    AcquireTimeout,
    Occluded,
    Recreating,
    RejectedByApi,
    ReplacedUnseen,
    NoticeRingFull,
    RuntimeQueueBusy,
    ImageOverlap,
    DeviceEnded,
    ImageAborted
});

impl LostReason {
    /// Its name, as `present.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NoReserve => "no_reserve",
            Self::AcquireTimeout => "acquire_timeout",
            Self::Occluded => "occluded",
            Self::Recreating => "recreating",
            Self::RejectedByApi => "rejected_by_api",
            Self::ReplacedUnseen => "replaced_unseen",
            Self::NoticeRingFull => "notice_ring_full",
            Self::RuntimeQueueBusy => "runtime_queue_busy",
            Self::ImageOverlap => "image_overlap",
            Self::DeviceEnded => "device_ended",
            Self::ImageAborted => "image_aborted",
        }
    }
}

/// Why the card did not run every command of an image that is shown all the same.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum SkippedCause {
    /// A command recorded wrong: skipped again at each image of the form.
    Faulty,
    /// A command that names an object gone, or the image refused by the card.
    ObjectGone,
    /// A command that names a resource not resident yet.
    NotResidentYet,
    /// A command this card does not encode.
    PathBlocked,
}

t3dd_base::define_choice_table!(pub(crate) SkippedCause {
    Faulty,
    ObjectGone,
    NotResidentYet,
    PathBlocked
});

impl SkippedCause {
    /// Its name, as `present.status` says it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Faulty => "faulty",
            Self::ObjectGone => "object_gone",
            Self::NotResidentYet => "not_resident_yet",
            Self::PathBlocked => "path_blocked",
        }
    }

    /// The cause `loss` says; `None` when the image was not run to its end with commands skipped.
    pub(crate) const fn of(loss: ImageLoss) -> Option<Self> {
        match loss {
            ImageLoss::CommandFault => Some(Self::Faulty),
            ImageLoss::Incomplete => Some(Self::ObjectGone),
            ImageLoss::NotResidentYet => Some(Self::NotResidentYet),
            ImageLoss::PathBlocked => Some(Self::PathBlocked),
            ImageLoss::NoReserve
            | ImageLoss::DeviceEnded
            | ImageLoss::TapesLost
            | ImageLoss::LendRefused
            | ImageLoss::Retaken
            | ImageLoss::PassFault
            | ImageLoss::Interrupted => None,
        }
    }
}

/// Fixed (format): the bits of the word of an image with commands skipped its cause takes, past the
/// number of the image, itself past those of its stage.
const CAUSE_BITS: u32 = 8;

/// Fixed (format): the bits the number of the image takes in that word: at a thousand images a
/// second, thirty years.
const IMAGE_BITS: u32 = 40;

/// The word of the image `image` of the stage `stage`, never 0; its cause in the low bits.
const fn skipped_word(stage: u64, image: u64) -> u64 {
    let image = image.wrapping_add(1) & ((1 << IMAGE_BITS) - 1);
    ((stage << IMAGE_BITS) | image) << CAUSE_BITS
}

/// Fixed (structure): the numbers of images, the last ones, of which an output says whether each was
/// presented: well past the images in flight at once.
const PRESENTED_KEPT: usize = 32;

/// The counts of one output.
#[derive(Debug, Default)]
pub struct OutputCounters {
    /// The images the conductor launched.
    pub rendered: AtomicU64,
    /// The images presented.
    pub presented: AtomicU64,
    /// The last images presented of the stage `stage`, each by its number plus one at the place its
    /// number gives; 0 in a place that saw none.
    last: [AtomicU64; PRESENTED_KEPT],
    /// The stage whose images `last` holds, by its number (`OutputShared::stage`): each stage numbers
    /// its images from the start again.
    stage: AtomicU64,
    /// The images that showed nothing new: no image was given the output to show.
    pub empty: AtomicU64,
    /// The images presented late by a loan of the surface to the main thread.
    pub loan_delayed: AtomicU64,
    /// The signals of the display missed (`present.signal_timeout_periods`).
    pub signal_missed: AtomicU64,
    /// The lists of tapes lost after a fault of a node (`NoList`).
    pub tapes_lost: AtomicU64,
    /// The images of the layer let go because their size, format or path no longer fit it
    /// (`gpu.surface.image_stale`): one per image let go, a replacement refused too.
    pub stale_images: AtomicU64,
    /// The images whose image shown was given in another format than the output's
    /// (`OutputShared::output_format`): nothing copied, the image not presented (`empty`).
    pub format_mismatch: AtomicU64,
    /// The images lost on the panic of a consumer of the simulation: each counted lost too
    /// (`LostReason::ImageAborted`), never charged to the form of the graph that would have drawn
    /// them.
    pub consumer_faults: AtomicU64,
    /// The painted images sent into the output (`crate::painted`).
    pub painted_sent: AtomicU64,
    /// The bytes they sent through the upload ring.
    pub painted_bytes: AtomicU64,
    /// The painted images the upload ring had no room for, sent again by the next image.
    pub painted_refused: AtomicU64,
    lost: [AtomicU64; LostReason::ALL.len()],
    /// The last images whose commands the card skipped, not known presented yet (`skipped_word`), each
    /// at the place its number gives; 0 in a place that waits for none.
    skipped: [AtomicU64; PRESENTED_KEPT],
    /// The images presented while the card had skipped commands of theirs.
    presented_incomplete: AtomicU64,
    /// Why, for the last of them: the rank of a `SkippedCause` plus one; 0 before the first.
    incomplete_cause: AtomicU64,
}

impl OutputCounters {
    /// Counts an image presented, and notes that it is the image `image` of the stage `stage`. A notice
    /// that comes late, of a stage before the one last noted, is counted alone. By the thread of
    /// presentation, the only writer.
    pub fn note_presented(&self, stage: u64, image: u64) {
        Self::count(&self.presented);
        let noted = self.stage.load(Ordering::Relaxed);
        if stage < noted {
            return;
        }
        if stage > noted {
            for place in &self.last {
                place.store(0, Ordering::Relaxed);
            }
            // Who reads the new stage finds none of the numbers of the one before.
            self.stage.store(stage, Ordering::Release);
        }
        if let Some(place) = self.place_of(image) {
            // Who reads the number finds its stage.
            // `SeqCst`, with the load below: of the two threads that learn one half each, one at
            // least sees both (`note_skipped`).
            place.store(image.saturating_add(1), Ordering::SeqCst);
        }
        self.settle_skipped(stage, image);
    }

    /// The image `image` of the stage `stage` ended with commands the card skipped, for `cause`: counted
    /// once it is presented, before or after this call. By the stage, as its image comes home. A few
    /// words.
    pub(crate) fn note_skipped(&self, stage: u64, image: u64, cause: SkippedCause) {
        if let Some(place) = Self::kept(&self.skipped, image) {
            let word = skipped_word(stage, image) | cause.rank() as u64;
            place.store(word, Ordering::SeqCst);
        }
        if self.was_presented(stage, image) {
            self.settle_skipped(stage, image);
        }
    }

    /// Counts the image `image` of the stage `stage`, presented, when its commands were said skipped:
    /// once, whichever of the two threads comes last. One load otherwise.
    fn settle_skipped(&self, stage: u64, image: u64) {
        let Some(place) = Self::kept(&self.skipped, image) else {
            return;
        };
        let word = place.load(Ordering::SeqCst);
        if word >> CAUSE_BITS != skipped_word(stage, image) >> CAUSE_BITS {
            return;
        }
        let taken = place.compare_exchange(word, 0, Ordering::Relaxed, Ordering::Relaxed);
        if taken.is_ok() {
            let cause = word & ((1 << CAUSE_BITS) - 1);
            self.incomplete_cause.store(cause + 1, Ordering::Relaxed);
            Self::count(&self.presented_incomplete);
        }
    }

    /// The images presented while the card had skipped commands of theirs, and why the last one was.
    pub(crate) fn incomplete(&self) -> (u64, Option<SkippedCause>) {
        let cause = self.incomplete_cause.load(Ordering::Relaxed);
        let cause = usize::try_from(cause)
            .ok()
            .and_then(|cause| SkippedCause::ALL.get(cause.checked_sub(1)?).copied());
        (Self::read(&self.presented_incomplete), cause)
    }

    /// Whether the image `image` of the stage `stage` was presented, as far as the last numbers kept
    /// say: `false` for one lost, one still out, one too old, or one of a stage before the last noted.
    /// Three loads.
    pub(crate) fn was_presented(&self, stage: u64, image: u64) -> bool {
        let of_stage = || self.stage.load(Ordering::Acquire) == stage;
        let kept = || {
            self.place_of(image)
                .is_some_and(|place| place.load(Ordering::SeqCst) == image.saturating_add(1))
        };
        // The stage on both sides: the number read is neither of the one before nor of the one after.
        of_stage() && kept() && of_stage()
    }

    /// The place of the image `image` among the last presented.
    fn place_of(&self, image: u64) -> Option<&AtomicU64> {
        Self::kept(&self.last, image)
    }

    /// The place of the image `image` in `places`.
    fn kept(places: &[AtomicU64; PRESENTED_KEPT], image: u64) -> Option<&AtomicU64> {
        let at = image % (PRESENTED_KEPT as u64);
        places.get(usize::try_from(at).ok()?)
    }

    /// Counts an image lost for `reason`.
    pub fn lose(&self, reason: LostReason) {
        if let Some(count) = self.lost.get(reason.rank()) {
            count.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The images lost for `reason`.
    pub fn lost(&self, reason: LostReason) -> u64 {
        self.lost
            .get(reason.rank())
            .map_or(0, |count| count.load(Ordering::Relaxed))
    }

    /// Adds one to `count`: a count shown.
    pub fn count(count: &AtomicU64) {
        count.fetch_add(1, Ordering::Relaxed);
    }

    /// Reads `count`.
    pub fn read(count: &AtomicU64) -> u64 {
        count.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stage numbers its images as the one before did: an image the new one lost is not the one the
    /// old one presented under the same number, not even when the notice of the old one comes late.
    /// Fault seen failing: the stage not compared.
    #[test]
    fn an_image_of_another_stage_is_not_presented() {
        const STAGE: u64 = 1;
        const IMAGE: u64 = 3;
        let counters = OutputCounters::default();
        counters.note_presented(STAGE, IMAGE);
        assert!(counters.was_presented(STAGE, IMAGE));
        assert!(!counters.was_presented(STAGE + 1, IMAGE), "nothing of it");
        counters.note_presented(STAGE + 1, IMAGE + 1);
        assert!(counters.was_presented(STAGE + 1, IMAGE + 1));
        assert!(!counters.was_presented(STAGE + 1, IMAGE), "lost");
        assert!(
            !counters.was_presented(STAGE, IMAGE + 1),
            "the stage before"
        );
        counters.note_presented(STAGE, IMAGE);
        assert!(!counters.was_presented(STAGE + 1, IMAGE), "told late");
        assert_eq!(OutputCounters::read(&counters.presented), 3);
    }

    /// An image shown with commands the card skipped is counted once with its cause, whether its stage
    /// or the thread of presentation learns first; one skipped and never presented is not, nor one of
    /// another stage under the same number. Fault to see failing: counted as it comes home, shown
    /// or not.
    #[test]
    fn an_image_shown_with_commands_skipped_is_counted_once() {
        const STAGE: u64 = 1;
        let counters = OutputCounters::default();
        assert_eq!(counters.incomplete(), (0, None));
        counters.note_skipped(STAGE, 0, SkippedCause::Faulty);
        assert_eq!(counters.incomplete(), (0, None), "not shown yet");
        counters.note_presented(STAGE, 0);
        assert_eq!(counters.incomplete(), (1, Some(SkippedCause::Faulty)));
        counters.note_presented(STAGE, 1);
        assert_eq!(counters.incomplete().0, 1, "the image after, whole");
        counters.note_skipped(STAGE, 1, SkippedCause::ObjectGone);
        assert_eq!(counters.incomplete(), (2, Some(SkippedCause::ObjectGone)));
        // Lost, then the same number in the stage after.
        counters.note_skipped(STAGE, 2, SkippedCause::PathBlocked);
        counters.note_presented(STAGE + 1, 2);
        assert_eq!(counters.incomplete(), (2, Some(SkippedCause::ObjectGone)));
    }

    /// Each image lost is counted under its reason and no other. Fault seen failing: every reason
    /// counted at the first place.
    #[test]
    fn lost_image_is_counted_with_reason() {
        let counters = OutputCounters::default();
        counters.lose(LostReason::AcquireTimeout);
        counters.lose(LostReason::AcquireTimeout);
        counters.lose(LostReason::ImageAborted);
        for reason in LostReason::ALL {
            let expected = match reason {
                LostReason::AcquireTimeout => 2,
                LostReason::ImageAborted => 1,
                _ => 0,
            };
            assert_eq!(counters.lost(reason), expected, "{}", reason.name());
        }
    }
}
