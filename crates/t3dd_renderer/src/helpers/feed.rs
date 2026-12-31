//! The batches of a view between who gives them, off the image, and the head of an image: handed
//! over without either waiting for the other.

use core::sync::atomic::{AtomicU64, Ordering};

use super::batch::{Encoded, HelperBatch, HelperStyle};
use crate::scene::lent::Lent;

/// The last batches of a view, in the form of the card.
#[derive(Debug)]
pub(crate) struct HelperFeed {
    next: Lent<Encoded>,
    /// The version of `next`, written while it is lent.
    version: AtomicU64,
}

impl Default for HelperFeed {
    fn default() -> Self {
        Self {
            next: Lent::new(Encoded::default()),
            version: AtomicU64::new(0),
        }
    }
}

impl HelperFeed {
    /// Hands `batches` over, `rules` being the most records, the width of a line that says none,
    /// and the style of the draws.
    /// `false` when a head reads those before at this instant: nothing changed, to offer again. Off
    /// the image.
    pub(crate) fn offer<'b>(
        &self,
        batches: impl Iterator<Item = &'b HelperBatch>,
        rules: (u32, f32, HelperStyle),
    ) -> bool {
        self.next
            .with(|next| {
                next.write(batches, rules);
                self.version.fetch_add(1, Ordering::Release);
            })
            .is_some()
    }

    /// Gives `take` the batches and their version when they are not those of `version`. Nothing while
    /// others are being handed over: the next image takes them.
    pub(crate) fn newer(&self, version: u64, take: impl FnOnce(&Encoded, u64)) {
        if self.version.load(Ordering::Acquire) != version {
            let _ = self
                .next
                .with(|next| take(next, self.version.load(Ordering::Acquire)));
        }
    }
}
