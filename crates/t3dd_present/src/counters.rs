//! The counts of an output (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.13, « Les images perdues, comptées par
//! raison »; amendment 23 line 5): the images rendered, presented, and those lost, by reason. One
//! writer per field, read by `present.status` without a lock.

use core::sync::atomic::{AtomicU64, Ordering};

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
    /// An image of the device was already lent: a fault of construction, counted, never the
    /// ordinary case.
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

/// The counts of one output.
#[derive(Debug, Default)]
pub struct OutputCounters {
    /// The images the conductor launched.
    pub rendered: AtomicU64,
    /// The images presented.
    pub presented: AtomicU64,
    /// The number of the last image presented, plus one; 0 before the first.
    after_last: AtomicU64,
    /// The images that showed nothing new: no image was given the output to show.
    pub empty: AtomicU64,
    /// The images presented late by a loan of the surface to the main thread.
    pub loan_delayed: AtomicU64,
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
    lost: [AtomicU64; LostReason::ALL.len()],
}

impl OutputCounters {
    /// Notes the image `image` presented, by its number. By the thread of presentation.
    pub fn note_last_presented(&self, image: u64) {
        self.after_last
            .store(image.saturating_add(1), Ordering::Relaxed);
    }

    /// The number of the last image presented; `None` before the first. For who writes a buffer by
    /// its images and must know that one of them left: one load.
    pub fn last_presented(&self) -> Option<u64> {
        self.after_last.load(Ordering::Relaxed).checked_sub(1)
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
