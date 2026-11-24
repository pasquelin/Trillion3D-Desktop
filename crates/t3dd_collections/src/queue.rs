//! The bounded queue: several producers, one or several consumers, a capacity fixed at
//! creation, no node per message.

use core::fmt;
use core::num::NonZeroUsize;

use crossbeam_queue::ArrayQueue;

/// A queue between threads, lock-free, of a capacity fixed at creation: every slot is
/// reserved then, and nothing allocates afterwards. Full, a push fails and gives the value
/// back: the caller decides (the commands answer `busy`). First in, first out.
pub struct BoundedQueue<T> {
    slots: ArrayQueue<T>,
}

impl<T> BoundedQueue<T> {
    /// A queue of `capacity` slots, all reserved now.
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self {
            slots: ArrayQueue::new(capacity.get()),
        }
    }

    /// Appends `value`, or gives it back when the queue is full. Never waits for room.
    #[inline]
    pub fn push(&self, value: T) -> Result<(), T> {
        self.slots.push(value)
    }

    /// Takes the oldest value, if any. Never waits for one.
    #[inline]
    pub fn pop(&self) -> Option<T> {
        self.slots.pop()
    }

    /// The values held now: a reading that other threads may already have changed.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether the queue holds no value now.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Whether the queue is full now.
    pub fn is_full(&self) -> bool {
        self.slots.is_full()
    }

    /// The slots fixed at creation.
    pub fn capacity(&self) -> usize {
        self.slots.capacity()
    }
}

impl<T> fmt::Debug for BoundedQueue<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BoundedQueue")
            .field("len", &self.len())
            .field("capacity", &self.capacity())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::BoundedQueue;

    #[test]
    fn a_full_queue_gives_the_value_back() {
        let queue = BoundedQueue::new(NonZeroUsize::MIN.saturating_add(1));
        assert_eq!(queue.capacity(), 2);
        assert!(queue.is_empty());
        assert_eq!(queue.push(1), Ok(()));
        assert_eq!(queue.push(2), Ok(()));
        assert!(queue.is_full());
        assert_eq!(queue.push(3), Err(3));
        assert_eq!(queue.pop(), Some(1));
        assert_eq!(queue.pop(), Some(2));
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn producers_on_several_threads_lose_nothing() {
        const PRODUCERS: u64 = 4;
        const PER_PRODUCER: u64 = 10_000;
        let queue = BoundedQueue::new(NonZeroUsize::MIN.saturating_add(63));
        let (sum, count) = std::thread::scope(|scope| {
            for producer in 0..PRODUCERS {
                let queue = &queue;
                scope.spawn(move || {
                    for at in 0..PER_PRODUCER {
                        let mut value = producer * PER_PRODUCER + at;
                        while let Err(back) = queue.push(value) {
                            value = back;
                            std::hint::spin_loop();
                        }
                    }
                });
            }
            let mut sum = 0;
            let mut count = 0;
            while count < PRODUCERS * PER_PRODUCER {
                match queue.pop() {
                    Some(value) => {
                        sum += value;
                        count += 1;
                    }
                    None => std::hint::spin_loop(),
                }
            }
            (sum, count)
        });
        let total = PRODUCERS * PER_PRODUCER;
        assert_eq!(count, total);
        assert_eq!(sum, total * (total - 1) / 2);
    }
}
