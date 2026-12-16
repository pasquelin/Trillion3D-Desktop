//! The ranks of a table: one taker per rank, no refusal while a rank is free, no allocation after
//! the making, and the orders of the stack proved under the model checker.

use core::sync::atomic::{AtomicBool, Ordering};
use t3dd_base::test_support::allocations_of;

use super::{MemoryModel, RankStock, Stock, Word32, Word64, top_bits_of};

#[test]
fn a_new_stock_hands_out_fresh_ranks_in_order() {
    /// Fixed (test): the highest bound of the tables of names of the engine.
    const CAPACITY: u32 = 16_777_216;
    let stock = RankStock::new(CAPACITY).unwrap_or_else(|refused| panic!("{refused:?}"));
    assert_eq!((stock.fresh_taken(), stock.held()), (0, 0));
    assert_eq!(stock.take(), Some(0));
    assert_eq!(stock.take(), Some(1));
    assert_eq!((stock.fresh_taken(), stock.held()), (2, 2));
    stock.give_back(0);
    assert_eq!(stock.held(), 1);
    assert_eq!(stock.take(), Some(0), "a rank given back is the next taken");
    assert_eq!(stock.take(), Some(2));
    assert_eq!(stock.fresh_taken(), 3);
}

#[test]
fn rank_stock_takes_and_gives_back_without_a_lock() {
    /// Fixed (test): the ranks of the stock.
    const CAPACITY: u32 = 1_024;
    /// Fixed (test): the threads that take and give back together.
    const THREADS: usize = 8;
    /// Fixed (test): the takes and gives back of each thread.
    const ROUNDS: usize = 100_000;
    let stock = RankStock::new(CAPACITY).unwrap_or_else(|refused| panic!("{refused:?}"));
    assert_eq!(stock.0.top_bits, 11, "the top of 1 024 ranks takes 11 bits");
    assert_eq!(u64::BITS - stock.0.top_bits, 53, "the mark the rest");
    let holders: Vec<AtomicBool> = (0..CAPACITY).map(|_| AtomicBool::new(false)).collect();
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                for _ in 0..ROUNDS {
                    let Some(rank) = stock.take() else {
                        panic!("a refusal while ranks are free: at most {THREADS} are held");
                    };
                    let holder = &holders[usize::try_from(rank).unwrap_or(usize::MAX)];
                    assert!(
                        !holder.swap(true, Ordering::Relaxed),
                        "the rank {rank} held by two"
                    );
                    assert!(stock.held() <= CAPACITY);
                    holder.store(false, Ordering::Relaxed);
                    stock.give_back(rank);
                }
            });
        }
    });
    assert_eq!(stock.held(), 0);
    // The whole capacity taken: each rank once, then a refusal, never one too early.
    let mut taken: Vec<u32> = (0..CAPACITY)
        .map(|_| {
            stock
                .take()
                .unwrap_or_else(|| panic!("a refusal while ranks are free"))
        })
        .collect();
    taken.sort_unstable();
    taken.dedup();
    assert_eq!(taken.len(), 1_024, "every rank, each once");
    assert_eq!(stock.take(), None, "every rank held");
    stock.give_back(7);
    assert_eq!(
        stock.take(),
        Some(7),
        "a rank given back is taken again at once"
    );
}

#[test]
fn rank_stock_takes_and_gives_back_without_allocating() {
    /// Fixed (test): the takes and gives back counted.
    const ROUNDS: u32 = 10_000;
    let stock = RankStock::new(ROUNDS).unwrap_or_else(|refused| panic!("{refused:?}"));
    let counted = allocations_of!(|| {
        for _ in 0..ROUNDS {
            let _ = stock.take();
        }
        for rank in 0..ROUNDS {
            stock.give_back(rank);
        }
        for _ in 0..ROUNDS {
            if let Some(rank) = stock.take() {
                stock.give_back(rank);
            }
        }
    });
    assert_eq!(counted, 0, "the allocations of the stock");
}

#[test]
fn the_top_takes_the_bits_of_its_capacity() {
    assert_eq!(top_bits_of(1), 1);
    assert_eq!(top_bits_of(2), 2);
    assert_eq!(top_bits_of(1_048_576), 21);
    assert_eq!(
        top_bits_of(4 << 24),
        27,
        "the tables of the engine at their highest bounds"
    );
}

/// The atomics of the model checker: every interleaving of the threads, and the values a relaxed
/// load may see, are explored.
struct Explored;

impl Word64 for loom::sync::atomic::AtomicU64 {
    fn new(value: u64) -> Self {
        loom::sync::atomic::AtomicU64::new(value)
    }

    fn load(&self, order: Ordering) -> u64 {
        loom::sync::atomic::AtomicU64::load(self, order)
    }

    fn compare_exchange(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64> {
        loom::sync::atomic::AtomicU64::compare_exchange(self, current, new, success, failure)
    }
}

impl Word32 for loom::sync::atomic::AtomicU32 {
    fn new(value: u32) -> Self {
        loom::sync::atomic::AtomicU32::new(value)
    }

    fn load(&self, order: Ordering) -> u32 {
        loom::sync::atomic::AtomicU32::load(self, order)
    }

    fn store(&self, value: u32, order: Ordering) {
        loom::sync::atomic::AtomicU32::store(self, value, order);
    }

    fn compare_exchange(
        &self,
        current: u32,
        new: u32,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u32, u32> {
        loom::sync::atomic::AtomicU32::compare_exchange(self, current, new, success, failure)
    }

    fn fetch_add(&self, value: u32, order: Ordering) -> u32 {
        loom::sync::atomic::AtomicU32::fetch_add(self, value, order)
    }

    fn fetch_sub(&self, value: u32, order: Ordering) -> u32 {
        loom::sync::atomic::AtomicU32::fetch_sub(self, value, order)
    }
}

impl MemoryModel for Explored {
    type Wide = loom::sync::atomic::AtomicU64;
    type Narrow = loom::sync::atomic::AtomicU32;
}

/// How many times the model checker may switch threads where a thread could have gone on, in one
/// execution, when `LOOM_MAX_PREEMPTIONS` does not say: two keeps the test within seconds.
const PREEMPTION_BOUND: usize = 2;

/// A link no push wrote: the stock at zero is a stack never pushed, whose links no pop reads; the
/// model makes them this value, so that a pop that reads a link before the push that wrote it is
/// seen.
const NEVER_WRITTEN: u32 = u32::MAX;

/// A stock of the model checker of `capacity` ranks, its links never written.
fn explored(capacity: u32) -> loom::sync::Arc<Stock<Explored>> {
    let links = (0..capacity)
        .map(|_| loom::sync::atomic::AtomicU32::new(NEVER_WRITTEN))
        .collect();
    loom::sync::Arc::new(Stock::over(capacity, links))
}

/// Takes a rank on `stock` for the model, marking `holders`: never a rank held by two, the count
/// held never above the capacity nor below zero.
fn take_marked(stock: &Stock<Explored>, holders: &[loom::sync::atomic::AtomicBool]) -> Option<u32> {
    let rank = stock.take()?;
    let holder = &holders[usize::try_from(rank).unwrap_or(usize::MAX)];
    assert!(
        !holder.swap(true, Ordering::Relaxed),
        "the rank {rank} held by two"
    );
    assert!(
        stock.held() <= stock.capacity,
        "the count held, wrapped or beyond"
    );
    Some(rank)
}

/// Gives back `rank` on `stock` for the model, unmarking `holders`.
fn give_back_marked(
    stock: &Stock<Explored>,
    holders: &[loom::sync::atomic::AtomicBool],
    rank: u32,
) {
    holders[usize::try_from(rank).unwrap_or(usize::MAX)].store(false, Ordering::Relaxed);
    stock.give_back(rank);
    assert!(
        stock.held() <= stock.capacity,
        "the count held, wrapped or beyond"
    );
}

/// The holders of `capacity` ranks, for the model.
fn explored_holders(capacity: u32) -> loom::sync::Arc<Vec<loom::sync::atomic::AtomicBool>> {
    loom::sync::Arc::new(
        (0..capacity)
            .map(|_| loom::sync::atomic::AtomicBool::new(false))
            .collect(),
    )
}

/// The model checker with its bound.
fn model() -> loom::model::Builder {
    let mut model = loom::model::Builder::new();
    if model.preemption_bound.is_none() {
        model.preemption_bound = Some(PREEMPTION_BOUND);
    }
    model
}

/// Under the model checker (`docs/design/core.md` amendment 33 point 2). (1) Two ranks, the rank 0
/// held at the setup; three threads: A takes, B gives back 0 then takes, C takes. In every
/// interleaving: never a rank given to two takers, the count held never above the capacity nor
/// below zero, the link a pop reads always the one the push it undoes wrote (a link read before
/// its push is the value no push writes, which the pop refuses), and exactly two takes succeed. (2)
/// The mark: two ranks given back at the setup, the stack 0 over 1; A takes twice, B takes twice
/// and gives back its first: a pop of A that read the top 0 and its link, then let B pop both and
/// push 0 again, finds the top 0 again, and only the mark refuses its exchange, which would set the
/// top to the rank 1 that B holds.
#[test]
fn a_stock_is_proved_under_the_model_checker() {
    model().check(|| {
        let stock = explored(2);
        let holders = explored_holders(2);
        let setup = take_marked(&stock, &holders);
        assert_eq!(setup, Some(0));
        let thread = |work: fn(&Stock<Explored>, &[loom::sync::atomic::AtomicBool]) -> u32| {
            let stock = loom::sync::Arc::clone(&stock);
            let holders = loom::sync::Arc::clone(&holders);
            loom::thread::spawn(move || work(&stock, &holders))
        };
        let a = thread(|stock, holders| u32::from(take_marked(stock, holders).is_some()));
        let b = thread(|stock, holders| {
            give_back_marked(stock, holders, 0);
            u32::from(take_marked(stock, holders).is_some())
        });
        let c = thread(|stock, holders| u32::from(take_marked(stock, holders).is_some()));
        let taken: u32 = [a, b, c]
            .into_iter()
            .map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|_| panic!("a thread of the model"))
            })
            .sum();
        assert_eq!(taken, 2, "exactly the two free ranks taken");
        assert_eq!(stock.held(), 2);
    });
    model().check(|| {
        let stock = explored(2);
        let holders = explored_holders(2);
        assert_eq!(take_marked(&stock, &holders), Some(0));
        assert_eq!(take_marked(&stock, &holders), Some(1));
        give_back_marked(&stock, &holders, 1);
        give_back_marked(&stock, &holders, 0);
        let a = {
            let stock = loom::sync::Arc::clone(&stock);
            let holders = loom::sync::Arc::clone(&holders);
            loom::thread::spawn(move || {
                let _ = take_marked(&stock, &holders);
                let _ = take_marked(&stock, &holders);
            })
        };
        let first = take_marked(&stock, &holders);
        let _ = take_marked(&stock, &holders);
        if let Some(rank) = first {
            give_back_marked(&stock, &holders, rank);
        }
        assert!(a.join().is_ok());
    });
}
