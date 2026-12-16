//! What the lock-free protocols of the crate are written over — the shelf of the works of the
//! background (`background.rs`) and the queue of the switches (`host/switch_queue.rs`): a flag, a
//! word, a gate and a bounded queue, the engine's in the engine, the model checker's (`loom`) in their
//! models, which call the engine's own code rather than copying it. One interface for both
//! protocols, implemented once for the engine, and once for the model checker's atomics.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use t3dd_collections::BoundedQueue;

/// An atomic flag.
pub(crate) trait Flag: Send + Sync {
    /// A flag holding `value`.
    fn new(value: bool) -> Self;
    /// Loads it.
    fn load(&self, order: Ordering) -> bool;
    /// Stores it.
    fn store(&self, value: bool, order: Ordering);
}

/// An atomic word of 64 bits.
pub(crate) trait Word: Send + Sync {
    /// A word holding `value`.
    fn new(value: u64) -> Self;
    /// Loads it.
    fn load(&self, order: Ordering) -> u64;
    /// Stores it.
    fn store(&self, value: u64, order: Ordering);
    /// Adds `value`: the word before.
    fn fetch_add(&self, value: u64, order: Ordering) -> u64;
    /// Exchanges `current` for `new`: the word seen.
    fn compare_exchange(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64>;
}

/// An atomic gate of 8 bits: the gate of a case of the shelf, open, passed by the first step, or
/// closed by a cancel at rest.
pub(crate) trait Gate: Send + Sync {
    /// A gate holding `value`.
    fn new(value: u8) -> Self;
    /// Stores it.
    fn store(&self, value: u8, order: Ordering);
    /// Exchanges `current` for `new`: the value seen.
    fn compare_exchange(
        &self,
        current: u8,
        new: u8,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u8, u8>;
}

/// A bounded queue.
pub(crate) trait Queue<T>: Send + Sync {
    /// A queue of `capacity` places.
    fn with_capacity(capacity: NonZeroUsize) -> Self;
    /// Pushes `value`; gives it back when full.
    fn push(&self, value: T) -> Result<(), T>;
    /// The oldest value.
    fn pop(&self) -> Option<T>;
    /// The values it holds now.
    fn len(&self) -> usize;
}

impl Flag for AtomicBool {
    #[inline]
    fn new(value: bool) -> Self {
        Self::new(value)
    }

    #[inline]
    fn load(&self, order: Ordering) -> bool {
        Self::load(self, order)
    }

    #[inline]
    fn store(&self, value: bool, order: Ordering) {
        Self::store(self, value, order);
    }
}

impl Word for AtomicU64 {
    #[inline]
    fn new(value: u64) -> Self {
        Self::new(value)
    }

    #[inline]
    fn load(&self, order: Ordering) -> u64 {
        Self::load(self, order)
    }

    #[inline]
    fn store(&self, value: u64, order: Ordering) {
        Self::store(self, value, order);
    }

    #[inline]
    fn fetch_add(&self, value: u64, order: Ordering) -> u64 {
        Self::fetch_add(self, value, order)
    }

    #[inline]
    fn compare_exchange(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64> {
        Self::compare_exchange(self, current, new, success, failure)
    }
}

impl Gate for AtomicU8 {
    #[inline]
    fn new(value: u8) -> Self {
        Self::new(value)
    }

    #[inline]
    fn store(&self, value: u8, order: Ordering) {
        Self::store(self, value, order);
    }

    #[inline]
    fn compare_exchange(
        &self,
        current: u8,
        new: u8,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u8, u8> {
        Self::compare_exchange(self, current, new, success, failure)
    }
}

impl<T: Send> Queue<T> for BoundedQueue<T> {
    fn with_capacity(capacity: NonZeroUsize) -> Self {
        Self::new(capacity)
    }

    #[inline]
    fn push(&self, value: T) -> Result<(), T> {
        Self::push(self, value)
    }

    #[inline]
    fn pop(&self) -> Option<T> {
        Self::pop(self)
    }

    #[inline]
    fn len(&self) -> usize {
        Self::len(self)
    }
}

/// The same interface over the atomics of the model checker, for the models of both protocols.
#[cfg(test)]
mod explored {
    use loom::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

    use super::{Flag, Gate, Word};

    impl Flag for AtomicBool {
        fn new(value: bool) -> Self {
            Self::new(value)
        }

        fn load(&self, order: Ordering) -> bool {
            Self::load(self, order)
        }

        fn store(&self, value: bool, order: Ordering) {
            Self::store(self, value, order);
        }
    }

    impl Word for AtomicU64 {
        fn new(value: u64) -> Self {
            Self::new(value)
        }

        fn load(&self, order: Ordering) -> u64 {
            Self::load(self, order)
        }

        fn store(&self, value: u64, order: Ordering) {
            Self::store(self, value, order);
        }

        fn fetch_add(&self, value: u64, order: Ordering) -> u64 {
            Self::fetch_add(self, value, order)
        }

        fn compare_exchange(
            &self,
            current: u64,
            new: u64,
            success: Ordering,
            failure: Ordering,
        ) -> Result<u64, u64> {
            Self::compare_exchange(self, current, new, success, failure)
        }
    }

    impl Gate for AtomicU8 {
        fn new(value: u8) -> Self {
            Self::new(value)
        }

        fn store(&self, value: u8, order: Ordering) {
            Self::store(self, value, order);
        }

        fn compare_exchange(
            &self,
            current: u8,
            new: u8,
            success: Ordering,
            failure: Ordering,
        ) -> Result<u8, u8> {
            Self::compare_exchange(self, current, new, success, failure)
        }
    }
}
