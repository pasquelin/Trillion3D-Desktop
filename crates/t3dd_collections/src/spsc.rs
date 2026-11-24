//! The ring of one producer and one consumer: wait-free on both sides, lock-free, no
//! allocation after its creation. A real-time thread (the sound) may use either end.

use core::fmt;
use core::num::NonZeroUsize;

use rtrb::{Consumer, Producer, PushError, RingBuffer};

/// The producing end of a ring between two threads, of a capacity fixed at creation; its
/// other end is an `SpscConsumer`. Full, a push fails at once and gives the value back: the
/// producer counts the loss or keeps the value, it never waits.
pub struct SpscRing<T> {
    producer: Producer<T>,
}

/// The consuming end of a ring made by `SpscRing::new`. Empty, a pop fails at once.
pub struct SpscConsumer<T> {
    consumer: Consumer<T>,
}

impl<T> SpscRing<T> {
    /// A ring of `capacity` slots, reserved now, and its two ends: each goes to its thread.
    pub fn new(capacity: NonZeroUsize) -> (Self, SpscConsumer<T>) {
        let (producer, consumer) = RingBuffer::new(capacity.get());
        (Self { producer }, SpscConsumer { consumer })
    }

    /// Appends `value`, or gives it back at once when the ring is full.
    #[inline]
    pub fn push(&mut self, value: T) -> Result<(), T> {
        self.producer
            .push(value)
            .map_err(|PushError::Full(value)| value)
    }

    /// The free slots now: at least this many pushes succeed.
    pub fn free_slots(&self) -> usize {
        self.producer.slots()
    }

    /// Whether the ring is full now.
    pub fn is_full(&self) -> bool {
        self.producer.is_full()
    }

    /// Whether the consuming end was dropped: nothing pushed will be read.
    pub fn is_abandoned(&self) -> bool {
        self.producer.is_abandoned()
    }

    /// The slots fixed at creation.
    pub fn capacity(&self) -> usize {
        self.producer.buffer().capacity()
    }
}

impl<T> SpscConsumer<T> {
    /// Takes the oldest value, if any, at once.
    #[inline]
    pub fn pop(&mut self) -> Option<T> {
        self.consumer.pop().ok()
    }

    /// The oldest value, left in the ring.
    pub fn peek(&self) -> Option<&T> {
        self.consumer.peek().ok()
    }

    /// The values held now: at least this many pops succeed.
    pub fn len(&self) -> usize {
        self.consumer.slots()
    }

    /// Whether the ring holds no value now.
    pub fn is_empty(&self) -> bool {
        self.consumer.is_empty()
    }

    /// Whether the producing end was dropped: once empty, the ring stays empty.
    pub fn is_abandoned(&self) -> bool {
        self.consumer.is_abandoned()
    }

    /// The slots fixed at creation.
    pub fn capacity(&self) -> usize {
        self.consumer.buffer().capacity()
    }
}

impl<T> fmt::Debug for SpscRing<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpscRing")
            .field("free_slots", &self.free_slots())
            .field("capacity", &self.capacity())
            .finish()
    }
}

impl<T> fmt::Debug for SpscConsumer<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpscConsumer")
            .field("len", &self.len())
            .field("capacity", &self.capacity())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::SpscRing;

    #[test]
    fn full_and_empty_fail_at_once() {
        let (mut ring, mut consumer) = SpscRing::new(NonZeroUsize::MIN.saturating_add(1));
        assert_eq!(ring.capacity(), 2);
        assert_eq!(consumer.pop(), None);
        assert_eq!(ring.push(1), Ok(()));
        assert_eq!(ring.push(2), Ok(()));
        assert!(ring.is_full());
        assert_eq!(ring.push(3), Err(3));
        assert_eq!(consumer.peek(), Some(&1));
        assert_eq!(consumer.len(), 2);
        assert_eq!(consumer.pop(), Some(1));
        assert_eq!(ring.free_slots(), 1);
        assert_eq!(consumer.pop(), Some(2));
        assert!(consumer.is_empty());
        drop(ring);
        assert!(consumer.is_abandoned());
    }
}
