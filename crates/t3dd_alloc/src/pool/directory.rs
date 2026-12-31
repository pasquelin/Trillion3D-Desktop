//! The directory of the pools of the process: one card per living pool, read without a lock
//! by `memory.pool.list` while the owners insert and remove.
//!
//! An insertion and a removal write nothing here. A pool writes its card at its creation, at
//! each growth, when its limits change and when it gives blocks back — events that touch the
//! global allocator already —, and when its owner publishes its counts
//! (`Pool::publish_counts`), at its service point. The live count read here is therefore the
//! one of the last of these moments.

use core::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering, fence};
use std::sync::OnceLock;

use crate::account::MemoryAccount;
use crate::cache::CacheAligned;

use super::{PoolLayout, PoolOverflow, PoolStats};

/// Fixed (structure): cards of one page of the directory, made on demand and never given
/// back; a page more is made when every card is taken, so the pools have no limit here.
const CARDS_PER_PAGE: usize = 64;

/// Fixed (structure): the state of a card nobody holds.
const FREE: u64 = 0;

/// Fixed (structure): the state of a card taken whose counts are not written yet.
const TAKEN: u64 = 1;

/// Fixed (structure): the state of the first pool shown; each pool after it takes the next
/// number, so that a card handed to another pool never looks like the same one.
const FIRST_POOL: u64 = 2;

/// The number of the next pool.
static NEXT_POOL: AtomicU64 = AtomicU64::new(FIRST_POOL);

/// The first page of the directory.
static FIRST_PAGE: CardPage = CardPage::new();

/// What the directory shows of one pool. Written by the owner of the pool only; each count is
/// whole by itself, and a reader that meets a publication may see counts of the two sides.
#[derive(Default)]
pub(super) struct PoolCard {
    /// `FREE`, `TAKEN`, or the number of the pool it shows.
    state: AtomicU64,
    account: AtomicU16,
    layout: AtomicU8,
    overflow: AtomicU8,
    capacity_slots: AtomicU64,
    live: AtomicU64,
    blocks_held: AtomicU32,
    blocks_given_back: AtomicU32,
    max_blocks: AtomicU32,
    growths: AtomicU64,
    retired_slots: AtomicU64,
    slot_bytes: AtomicUsize,
}

impl PoolCard {
    /// Writes what the pool counts now.
    pub(super) fn publish(&self, stats: &PoolStats) {
        #[cfg(test)]
        PUBLISHED.with(|published| published.set(published.get() + 1));
        self.account.store(stats.account.raw(), Ordering::Relaxed);
        self.layout.store(stats.layout.byte(), Ordering::Relaxed);
        self.overflow
            .store(stats.overflow.byte(), Ordering::Relaxed);
        self.capacity_slots
            .store(stats.capacity_slots, Ordering::Relaxed);
        self.live.store(stats.live, Ordering::Relaxed);
        self.blocks_held.store(stats.blocks_held, Ordering::Relaxed);
        self.blocks_given_back
            .store(stats.blocks_given_back, Ordering::Relaxed);
        self.max_blocks.store(stats.max_blocks, Ordering::Relaxed);
        self.growths.store(stats.growths, Ordering::Relaxed);
        self.retired_slots
            .store(stats.retired_slots, Ordering::Relaxed);
        self.slot_bytes.store(stats.slot_bytes, Ordering::Relaxed);
    }

    /// Shows a new pool: its first counts, then its number.
    pub(super) fn show(&self, stats: &PoolStats) {
        self.publish(stats);
        self.state
            .store(NEXT_POOL.fetch_add(1, Ordering::Relaxed), Ordering::Release);
    }

    /// Gives the card back: its pool is gone.
    pub(super) fn give_back(&self) {
        self.state.store(FREE, Ordering::Release);
    }

    /// What it shows; `None` when no pool holds it, or when it changed hands meanwhile.
    fn read(&self) -> Option<PoolStats> {
        let pool = self.state.load(Ordering::Acquire);
        if pool < FIRST_POOL {
            return None;
        }
        let stats = PoolStats {
            account: MemoryAccount::from_raw(self.account.load(Ordering::Relaxed)),
            layout: PoolLayout::from_byte(self.layout.load(Ordering::Relaxed))?,
            overflow: PoolOverflow::from_byte(self.overflow.load(Ordering::Relaxed))?,
            capacity_slots: self.capacity_slots.load(Ordering::Relaxed),
            live: self.live.load(Ordering::Relaxed),
            blocks_held: self.blocks_held.load(Ordering::Relaxed),
            blocks_given_back: self.blocks_given_back.load(Ordering::Relaxed),
            max_blocks: self.max_blocks.load(Ordering::Relaxed),
            growths: self.growths.load(Ordering::Relaxed),
            retired_slots: self.retired_slots.load(Ordering::Relaxed),
            slot_bytes: self.slot_bytes.load(Ordering::Relaxed),
        };
        // Against `take_card`: a count of the next holder read above makes its state seen here.
        fence(Ordering::Acquire);
        (self.state.load(Ordering::Relaxed) == pool).then_some(stats)
    }
}

/// One page of cards, and the next one once made.
struct CardPage {
    cards: OnceLock<Box<[CacheAligned<PoolCard>]>>,
    next: OnceLock<Box<CardPage>>,
}

impl CardPage {
    const fn new() -> Self {
        Self {
            cards: OnceLock::new(),
            next: OnceLock::new(),
        }
    }
}

/// Takes a card for a new pool, hidden until `PoolCard::show`. At the creation of a pool only,
/// which allocates its blocks already: a page may be made here.
pub(super) fn take_card() -> &'static PoolCard {
    let mut page = &FIRST_PAGE;
    loop {
        let cards = page.cards.get_or_init(|| {
            (0..CARDS_PER_PAGE)
                .map(|_| CacheAligned::default())
                .collect()
        });
        let free = cards.iter().map(|card| &card.0).find(|card| {
            // Read first: a card already taken is not written, so its owner keeps its line.
            card.state.load(Ordering::Relaxed) == FREE
                && card
                    .state
                    .compare_exchange(FREE, TAKEN, Ordering::Acquire, Ordering::Relaxed)
                    .is_ok()
        });
        if let Some(card) = free {
            // Before the counts: a reader that sees one of them sees the card taken.
            fence(Ordering::Release);
            return card;
        }
        page = page.next.get_or_init(|| Box::new(CardPage::new()));
    }
}

/// Every living pool of the process as its card shows it, without a lock.
pub fn pools() -> impl Iterator<Item = PoolStats> {
    core::iter::successors(Some(&FIRST_PAGE), |page| {
        page.next.get().map(|next| &**next)
    })
    .filter_map(|page| page.cards.get())
    .flat_map(|cards| cards.iter())
    .filter_map(|card| card.0.read())
}

#[cfg(test)]
std::thread_local! {
    /// The cards written on this thread.
    pub(super) static PUBLISHED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}
