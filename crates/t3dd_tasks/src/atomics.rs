//! The atomics some protocols of the scheduler are written over: the hardware's in the engine,
//! the model checker's (`loom`) in the tests. A protocol written over them is the one code the
//! engine runs and the model checker explores: a model calls it, it does not copy it.

use core::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};

/// Fixed (structure): the bits of the phase in the word of a place moved by phases (a job, a
/// timer): the generation above, the phase below.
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

thread_local! {
    /// The turns a wait of this thread on another spins before it gives the hand back
    /// (`task.spins_before_yield`, amendment 26 point 5): the waits here last a copy or a few
    /// writes of the other thread; past them, the other thread was likely preempted, and
    /// spinning on would only hold its core. A worker takes the value of its scheduler at its
    /// rest, an attached thread when it attaches; any other thread keeps the declared default.
    static SPINS_BEFORE_YIELD: core::cell::Cell<u32> =
        const { core::cell::Cell::new(crate::commands::TaskSettings::SPINS_BEFORE_YIELD_DEFAULT) };
}

/// The turns this thread spins in a wait on another thread, as it took them last.
#[cfg(test)]
pub(crate) fn spins_taken() -> u32 {
    SPINS_BEFORE_YIELD.get()
}

/// This thread spins `spins` turns in a wait on another thread from now on.
pub(crate) fn take_spins_before_yield(spins: u32) {
    SPINS_BEFORE_YIELD.set(spins);
}

thread_local! {
    /// The attachments of this thread that took their turns, in the order they attached,
    /// each with the turns it found: what the thread gets back when they leave
    /// (amendment 26 point 22). Touched at an attach and a detach only, never in a wait.
    static ATTACHED_TURNS: core::cell::RefCell<Vec<(u64, u32)>> =
        const { core::cell::RefCell::new(Vec::new()) };
    /// The attachments this thread made so far: the name of its next one. A name needs only
    /// be unique in its thread, whose list alone holds it (an attachment never leaves its
    /// thread); a plain cell, without a destructor.
    static ATTACHMENTS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// An attachment of this thread takes `spins` turns; the turns the thread had are kept, to
/// be given back by `give_back_spins` with the name this returns. As `give_back_spins`, where
/// the thread already destroyed its list, nothing is kept, and nothing panics.
pub(crate) fn attach_spins(spins: u32) -> u64 {
    let name = ATTACHMENTS.get();
    ATTACHMENTS.set(name.wrapping_add(1));
    let _ = ATTACHED_TURNS
        .try_with(|attached| attached.borrow_mut().push((name, SPINS_BEFORE_YIELD.get())));
    SPINS_BEFORE_YIELD.set(spins);
    name
}

/// The attachment `name` of this thread leaves. The last one gives the thread back the
/// turns it found; one that leaves before a later one passes them to it, so that leaving
/// changes nothing for an attachment that stays. Called from a destructor: where the thread
/// already destroyed its list (an attachment dropped as the thread ends), there is nothing
/// left to give back, and nothing is done.
pub(crate) fn give_back_spins(name: u64) {
    let _ = ATTACHED_TURNS.try_with(|attached| {
        let mut attached = attached.borrow_mut();
        let Some(at) = attached.iter().position(|(owner, _)| *owner == name) else {
            return;
        };
        let (_, found) = attached.remove(at);
        match attached.get_mut(at) {
            Some(later) => later.1 = found,
            None => SPINS_BEFORE_YIELD.set(found),
        }
    });
}

/// A wait on another thread: the turns of spinning of this thread
/// (`task.spins_before_yield`), then the hand given back at each turn.
#[derive(Default)]
pub(crate) struct Backoff {
    /// The turns left to spin: read once, at the first turn of the wait, so that a wait
    /// that never turns reads nothing.
    left: Option<u32>,
}

impl Backoff {
    /// One turn of the wait.
    #[inline]
    pub(crate) fn snooze(&mut self) {
        let left = self.left.get_or_insert_with(|| SPINS_BEFORE_YIELD.get());
        if *left > 0 {
            *left -= 1;
            core::hint::spin_loop();
        } else {
            std::thread::yield_now();
        }
    }
}

#[cfg(test)]
mod backoff_tests {
    use super::{Backoff, take_spins_before_yield};
    use crate::commands::TaskSettings;

    /// `task.spins_before_yield` (amendment 26 point 4): a wait spins the turns its thread
    /// took, then gives the hand back; another thread keeps its own; a wait that never turns
    /// reads nothing.
    #[test]
    fn the_turns_of_a_wait_follow_the_setting() {
        let spun = std::thread::spawn(|| {
            take_spins_before_yield(3);
            let mut wait = Backoff::default();
            let unread = wait.left;
            wait.snooze();
            wait.snooze();
            let one_left = wait.left;
            for _ in 0..6 {
                wait.snooze();
            }
            (unread, one_left, wait.left)
        })
        .join();
        assert_eq!(spun.ok(), Some((None, Some(1), Some(0))));
        let other = std::thread::spawn(|| {
            let mut wait = Backoff::default();
            wait.snooze();
            wait.left
        })
        .join();
        assert_eq!(
            other.ok(),
            Some(Some(TaskSettings::SPINS_BEFORE_YIELD_DEFAULT - 1))
        );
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
