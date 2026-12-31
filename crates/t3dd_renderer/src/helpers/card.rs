//! The aids of a view on the card: their records, sent by differences, and the draws of the image
//! under way. The head of an image writes both together, before any of its passes: no image draws a
//! batch by the records of another.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_alloc::MemoryAccount;
use t3dd_base::Nanos;
use t3dd_collections::{NameError, intern};
use t3dd_gpu::{GpuDevice, GpuError};
use t3dd_render_graph::ImageEnd;

use super::batch::{Encoded, HelperDraw, HelperStyle, RECORD_BYTES};
use super::feed::HelperFeed;
use crate::scene::array::{ArrayTag, CardArray, Cut};
use crate::scene::at;
use crate::scene::card::Left;
use crate::scene::intake::left;
use crate::scene::lent::Lent;
use crate::scene::retry::{Retry, RetryWaits};
use crate::view::passes::names;

/// What the card is told of the aids, as the head of the last image left it.
#[derive(Debug)]
struct Told {
    /// The images its output had begun before that one.
    begun: u64,
    encoded: Encoded,
}

/// The aids of one view on one device.
#[derive(Debug)]
pub(crate) struct HelperCard {
    array: CardArray,
    capacity: u32,
    feed: Arc<HelperFeed>,
    told: Lent<Told>,
    /// The version of what the card is told, which the passes of the image under way draw.
    version: AtomicU64,
}

impl HelperCard {
    /// What names and accounts the records of the aids.
    ///
    /// # Errors
    ///
    /// The table of the names, when it is full.
    pub(crate) fn tag(account: MemoryAccount) -> Result<ArrayTag, NameError> {
        Ok(ArrayTag {
            account,
            name: intern(names::HELPER_ITEMS.as_str())?,
        })
    }

    /// Room for `capacity` records of the batches `feed` hands over. Off the image.
    ///
    /// # Errors
    ///
    /// What the card refuses of the buffer.
    pub(crate) fn new(
        device: &GpuDevice,
        tag: &ArrayTag,
        capacity: u32,
        feed: Arc<HelperFeed>,
    ) -> Result<Self, GpuError> {
        let bytes = u64::from(capacity) * t3dd_base::saturated_u64(RECORD_BYTES);
        Ok(Self {
            array: CardArray::new(device, tag, bytes, Cut::Even { bytes })?,
            capacity,
            feed,
            told: Lent::new(Told {
                begun: 0,
                encoded: Encoded::with_room(capacity),
            }),
            version: AtomicU64::new(0),
        })
    }

    /// The records it has room for.
    pub(crate) fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Its records on the card.
    pub(crate) fn array(&self) -> &CardArray {
        &self.array
    }

    /// The version the image under way draws.
    pub(crate) fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    /// The head of an image, the one before having ended as `last`: what was lost with it is written
    /// again, then the batches handed over since. Nothing allocated.
    pub(crate) fn write(&self, last: ImageEnd) {
        let _ = self.told.with(|told| {
            // An image whose head did not come here is taken for one lost: sent twice, never missed.
            let arrived = left(last) == told.begun.wrapping_add(1);
            told.begun = last.begun;
            let held = told.encoded.bytes();
            self.array.settle(arrived, &mut |lost, writer| {
                let first = at(t3dd_base::saturated_u32_of(lost.first)).min(held.len());
                let end = first
                    .saturating_add(at(t3dd_base::saturated_u32_of(lost.bytes)))
                    .min(held.len());
                writer.write(lost.first, &held[first..end]);
                // Past them the card may miss longer batches that were lost before: the copy leaves
                // them too, or the same ones given again would be taken for sent.
                let past = lost.first.max(t3dd_base::saturated_u64(end));
                for start in (past..lost.first + lost.bytes).step_by(RECORD_BYTES) {
                    writer.write(start, &[0; RECORD_BYTES]);
                }
            });
            self.feed.newer(self.version(), |encoded, version| {
                // Written for a larger room than this one: another card replaces it.
                if encoded.records.len() > at(self.capacity) {
                    return;
                }
                let written = self.array.write(|writer| writer.write(0, encoded.bytes()));
                if written.is_some() {
                    told.encoded.take(encoded);
                    self.version.store(version, Ordering::Relaxed);
                }
            });
        });
    }

    /// Gives `read` the draws of the image under way, in their order, and their style.
    pub(crate) fn draws<R>(
        &self,
        read: impl FnOnce(&[HelperDraw], &HelperStyle) -> R,
    ) -> Option<R> {
        self.told
            .with(|told| read(&told.encoded.draws, &told.encoded.style))
    }

    /// Gives its memory back. Whether it is done; otherwise asked again at the next point of service.
    pub(crate) fn give_back(&self, device: &GpuDevice) -> bool {
        self.array.destroy(device)
    }
}

/// Gives back the memory of the cards of `cards` nothing holds any more, neither a view nor a pass.
/// What is left of them.
pub(crate) fn give_back_unused(cards: &mut Vec<Arc<HelperCard>>, device: &GpuDevice) -> Left {
    let mut left = Left::Nothing;
    cards.retain(|card| {
        // A pass holds the one of a view until another contribution takes its place.
        let here = if Arc::strong_count(card) > 1 {
            Left::Held
        } else if card.give_back(device) {
            Left::Nothing
        } else {
            Left::Refused
        };
        left = left.max(here);
        here != Left::Nothing
    });
    left
}

/// What the cards are made with.
pub(crate) struct CardMaking<'m> {
    pub(crate) device: &'m GpuDevice,
    pub(crate) tag: &'m ArrayTag,
    /// `render.helpers.capacity`.
    pub(crate) capacity: u32,
    pub(crate) now: Nanos,
    pub(crate) waits: &'m RetryWaits,
}

/// What a point of service did of a card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CardServed {
    /// The passes of the view are others.
    pub(crate) changed: bool,
    /// The card is not there yet: to come back.
    pub(crate) again: bool,
    /// When a card refused is asked again.
    pub(crate) due: Option<Nanos>,
}

impl CardServed {
    /// Adds what was done of another card.
    pub(crate) fn add(&mut self, other: Self) {
        self.changed |= other.changed;
        self.again |= other.again;
        self.due = self.due.into_iter().chain(other.due).min();
    }
}

/// The card of a view, from a point of service to the next: made with the first aid, let go with the
/// last one.
#[derive(Debug, Default)]
pub(crate) struct CardSlot {
    card: Option<Arc<HelperCard>>,
    /// Whether its memory is there: a pass may read it.
    is_there: bool,
    retry: Retry,
}

impl CardSlot {
    /// The card the head and the passes of the view take; none while there is no aid.
    pub(crate) fn card(&self) -> Option<&Arc<HelperCard>> {
        self.card.as_ref().filter(|_| self.is_there)
    }

    /// Follows `feed`, the aids of the view, `None` without any. A card made is added to `cards`,
    /// which gives it back later. Off the image.
    pub(crate) fn serve(
        &mut self,
        feed: Option<&Arc<HelperFeed>>,
        cards: &mut Vec<Arc<HelperCard>>,
        making: &CardMaking<'_>,
    ) -> CardServed {
        let mut served = CardServed::default();
        let Some(feed) = feed else {
            served.changed = self.card().is_some();
            *self = Self::default();
            return served;
        };
        let fits = |card: &Arc<HelperCard>| card.capacity() == making.capacity;
        if !self.card.as_ref().is_some_and(fits) {
            served.changed = self.card().is_some();
            self.card = None;
            self.is_there = false;
            if !self.retry.is_due(making.now) {
                served.due = Some(self.retry.due());
                return served;
            }
            let feed = Arc::clone(feed);
            match HelperCard::new(making.device, making.tag, making.capacity, feed) {
                Ok(card) => {
                    let card = Arc::new(card);
                    cards.push(Arc::clone(&card));
                    self.card = Some(card);
                }
                Err(_) => return self.put_off(served, making),
            }
        }
        if let Some(card) = self.card.as_ref().filter(|_| !self.is_there) {
            match card.array().reside(making.device) {
                Ok(true) => {
                    self.is_there = true;
                    self.retry = Retry::default();
                    served.changed = true;
                }
                Ok(false) => served.again = true,
                Err(_) => {
                    self.card = None;
                    return self.put_off(served, making);
                }
            }
        }
        served
    }

    /// The card refused what was asked of it: asked again later, the view drawn without its aids.
    fn put_off(&mut self, mut served: CardServed, making: &CardMaking<'_>) -> CardServed {
        self.retry.put_off(making.now, making.waits);
        served.due = Some(self.retry.due());
        served
    }
}
