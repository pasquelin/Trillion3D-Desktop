//! The atomics some protocols of the scheduler are written over: the hardware's in the engine,
//! the model checker's (`loom`) in the tests. A protocol written over them is the one code the
//! engine runs and the model checker explores: a model calls it, it does not copy it.

use core::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};

/// The bits of the phase in the word of a place moved by phases (a job, a timer): the
/// generation above, the phase below.
pub(crate) const PHASE_BITS: u32 = 3;
/// The mask of the phase.
const PHASE_MASK: u64 = (1 << PHASE_BITS) - 1;

/// The word of generation `generation` in `phase`.
#[inline]
pub(crate) const fn word(generation: u64, phase: u64) -> u64 {
    (generation << PHASE_BITS) | phase
}

/// The generation of `word`.
#[inline]
pub(crate) const fn generation_of(word: u64) -> u64 {
    word >> PHASE_BITS
}

/// The phase of `word`.
#[inline]
pub(crate) const fn phase_of(word: u64) -> u64 {
    word & PHASE_MASK
}

/// The turns a wait on another thread spins before it gives the hand back (amendment 24
/// point 11): the waits here last a copy or a few writes of the other thread — tens of
/// nanoseconds —, which 64 turns of `spin_loop` cover on every processor; past them, the other
/// thread was likely preempted, and spinning on would only hold its core (on a machine of one
/// core, or under strict priorities, for a whole slice of time).
const SPINS_BEFORE_YIELD: u32 = 64;

/// A wait on another thread: `SPINS_BEFORE_YIELD` turns of spinning, then the hand given back
/// at each turn.
#[derive(Default)]
pub(crate) struct Backoff(u32);

impl Backoff {
    /// One turn of the wait.
    #[inline]
    pub(crate) fn snooze(&mut self) {
        if self.0 < SPINS_BEFORE_YIELD {
            self.0 += 1;
            core::hint::spin_loop();
        } else {
            std::thread::yield_now();
        }
    }
}

/// The model checker of a protocol: two switches where a thread could have gone on by
/// default, `LOOM_MAX_PREEMPTIONS` up to three.
#[cfg(test)]
pub(crate) fn checker() -> loom::model::Builder {
    let mut model = loom::model::Builder::new();
    model.preemption_bound = Some(model.preemption_bound.map_or(2, |asked| asked.min(3)));
    model
}

/// An atomic word holding a `T`.
pub(crate) trait AtomicWord<T>: Send + Sync {
    /// A word holding `value`.
    fn new(value: T) -> Self;
    /// Loads it.
    fn load(&self, order: Ordering) -> T;
    /// Stores it.
    fn store(&self, value: T, order: Ordering);
    /// Swaps it.
    fn swap(&self, value: T, order: Ordering) -> T;
    /// Compares and exchanges it.
    fn compare_exchange(
        &self,
        current: T,
        new: T,
        success: Ordering,
        failure: Ordering,
    ) -> Result<T, T>;
    /// Compares and exchanges it; may fail while it holds `current`.
    fn compare_exchange_weak(
        &self,
        current: T,
        new: T,
        success: Ordering,
        failure: Ordering,
    ) -> Result<T, T>;
}

/// An atomic word holding a count.
pub(crate) trait CountingWord<T>: AtomicWord<T> {
    /// Adds `value`, wrapping; the count before.
    fn fetch_add(&self, value: T, order: Ordering) -> T;
    /// Takes `value` off, wrapping; the count before.
    fn fetch_sub(&self, value: T, order: Ordering) -> T;
    /// Keeps the larger of the count and `value`; the count before.
    fn fetch_max(&self, value: T, order: Ordering) -> T;
}

/// The atomics a protocol is built on.
pub(crate) trait Atomics: Send + Sync + 'static {
    /// A signed word of 64 bits.
    type I64: AtomicWord<i64>;
    /// A word of 64 bits.
    type U64: CountingWord<u64>;
    /// A word of 32 bits.
    type U32: CountingWord<u32>;
    /// A flag.
    type Bool: AtomicWord<bool>;
    /// A fence.
    fn fence(order: Ordering);
    /// One turn of a loop that waits for another thread (amendment 24 point 12): on the
    /// hardware, `wait` spins its bounded turns, then gives the hand back; under the model
    /// checker, the hand is given back at once.
    fn relax(wait: &mut Backoff);
}

/// Implements `AtomicWord<$value>` for `$atomic`, by its own methods.
macro_rules! atomic_word {
    ($atomic:ty, $value:ty) => {
        impl AtomicWord<$value> for $atomic {
            #[inline]
            fn new(value: $value) -> Self {
                <$atomic>::new(value)
            }

            #[inline]
            fn load(&self, order: Ordering) -> $value {
                <$atomic>::load(self, order)
            }

            #[inline]
            fn store(&self, value: $value, order: Ordering) {
                <$atomic>::store(self, value, order);
            }

            #[inline]
            fn swap(&self, value: $value, order: Ordering) -> $value {
                <$atomic>::swap(self, value, order)
            }

            #[inline]
            fn compare_exchange(
                &self,
                current: $value,
                new: $value,
                success: Ordering,
                failure: Ordering,
            ) -> Result<$value, $value> {
                <$atomic>::compare_exchange(self, current, new, success, failure)
            }

            #[inline]
            fn compare_exchange_weak(
                &self,
                current: $value,
                new: $value,
                success: Ordering,
                failure: Ordering,
            ) -> Result<$value, $value> {
                <$atomic>::compare_exchange_weak(self, current, new, success, failure)
            }
        }
    };
}

/// Implements `CountingWord<$value>` for `$atomic`, by its own methods.
macro_rules! counting_word {
    ($atomic:ty, $value:ty) => {
        atomic_word!($atomic, $value);

        impl CountingWord<$value> for $atomic {
            #[inline]
            fn fetch_add(&self, value: $value, order: Ordering) -> $value {
                <$atomic>::fetch_add(self, value, order)
            }

            #[inline]
            fn fetch_sub(&self, value: $value, order: Ordering) -> $value {
                <$atomic>::fetch_sub(self, value, order)
            }

            #[inline]
            fn fetch_max(&self, value: $value, order: Ordering) -> $value {
                <$atomic>::fetch_max(self, value, order)
            }
        }
    };
}

atomic_word!(AtomicBool, bool);
atomic_word!(AtomicI64, i64);
counting_word!(AtomicU32, u32);
counting_word!(AtomicU64, u64);

/// The atomics of the hardware.
pub(crate) struct Hardware;

impl Atomics for Hardware {
    type I64 = AtomicI64;
    type U64 = AtomicU64;
    type U32 = AtomicU32;
    type Bool = AtomicBool;

    #[inline]
    fn fence(order: Ordering) {
        core::sync::atomic::fence(order);
    }

    /// The other thread holds the case for a few writes: a bounded spin, then the hand given
    /// back, so that a holder preempted runs again.
    #[inline]
    fn relax(wait: &mut Backoff) {
        wait.snooze();
    }
}

/// The atomics of the model checker: every interleaving, and the values a relaxed load may
/// see, are explored.
#[cfg(test)]
pub(crate) struct Explored;

#[cfg(test)]
atomic_word!(loom::sync::atomic::AtomicBool, bool);
#[cfg(test)]
atomic_word!(loom::sync::atomic::AtomicI64, i64);
#[cfg(test)]
counting_word!(loom::sync::atomic::AtomicU32, u32);
#[cfg(test)]
counting_word!(loom::sync::atomic::AtomicU64, u64);

#[cfg(test)]
impl Atomics for Explored {
    type I64 = loom::sync::atomic::AtomicI64;
    type U64 = loom::sync::atomic::AtomicU64;
    type U32 = loom::sync::atomic::AtomicU32;
    type Bool = loom::sync::atomic::AtomicBool;

    fn fence(order: Ordering) {
        loom::sync::atomic::fence(order);
    }

    fn relax(_wait: &mut Backoff) {
        loom::thread::yield_now();
    }
}
