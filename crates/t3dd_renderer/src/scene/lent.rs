//! What one owner at a time holds, handed from one to the next without waiting: the head of an
//! image, then its passes, then the point of service
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.3).
//! No lock on the path of an image: a queue of one place, or of one place per reader.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_collections::BoundedQueue;

/// A thing one owner at a time changes. A queue of one place holds it between two.
#[derive(Debug)]
pub struct Lent<T> {
    place: BoundedQueue<Box<T>>,
    missed: AtomicU64,
}

impl<T> Lent<T> {
    /// Holds `thing`. Off the image.
    pub fn new(thing: T) -> Self {
        let place = BoundedQueue::new(NonZeroUsize::MIN);
        // A queue of one place, just made, has it free.
        let _ = place.push(Box::new(thing));
        Self {
            place,
            missed: AtomicU64::new(0),
        }
    }

    /// Lends the thing to `work`. `None`, counted, when another holds it: a fault of the order of
    /// the nodes, which the caller repairs.
    pub fn with<R>(&self, work: impl FnOnce(&mut T) -> R) -> Option<R> {
        let Some(mut thing) = self.place.pop() else {
            // Relaxed: a count alone.
            self.missed.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        let done = work(&mut thing);
        let _ = self.place.push(thing);
        Some(done)
    }

    /// The times the thing was not there, since the last call.
    pub fn take_missed(&self) -> u64 {
        self.missed.swap(0, Ordering::Relaxed)
    }
}

/// A thing one owner changes and several readers then read together, each taking a copy of its
/// handle off a shelf and putting it back.
#[derive(Debug)]
pub struct Shelf<T> {
    copies: BoundedQueue<Arc<T>>,
    readers: usize,
}

impl<T> Shelf<T> {
    /// Holds `thing` for `readers` readers at once. Off the image.
    pub fn new(thing: T, readers: NonZeroUsize) -> Self {
        let copies = BoundedQueue::new(readers);
        let thing = Arc::new(thing);
        for _ in 0..readers.get() {
            let _ = copies.push(Arc::clone(&thing));
        }
        Self {
            copies,
            readers: readers.get(),
        }
    }

    /// Lends the thing to `work`, which changes it. `None` while a reader holds it: nothing
    /// changed. No allocation: the handles are counted, not made.
    pub fn change<R>(&self, work: impl FnOnce(&mut T) -> R) -> Option<R> {
        let mut thing = self.copies.pop()?;
        let mut taken = 1;
        while taken < self.readers && self.copies.pop().is_some() {
            taken += 1;
        }
        let done = Arc::get_mut(&mut thing).map(work);
        for _ in 1..taken {
            let _ = self.copies.push(Arc::clone(&thing));
        }
        let _ = self.copies.push(thing);
        done
    }

    /// Lends the thing to `work`, which reads it; `None` when as many readers as the shelf serves
    /// hold it.
    pub fn read<R>(&self, work: impl FnOnce(&T) -> R) -> Option<R> {
        let thing = self.copies.pop()?;
        let done = work(&thing);
        // Its place is the one it left. The handle itself goes back, never a copy of it: none is
        // left behind for `change` to find.
        let _ = self.copies.push(thing);
        Some(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thing lent twice is refused and counted, and comes back. Fault to see failing: the thing
    /// not put back.
    #[test]
    fn a_thing_lent_is_not_lent_again() {
        let held = Lent::new(3);
        let nested = held.with(|value| {
            *value += 1;
            held.with(|_| ()).is_none()
        });
        assert_eq!(nested, Some(true));
        assert_eq!(held.take_missed(), 1);
        assert_eq!(held.with(|value| *value), Some(4));
        assert_eq!(held.take_missed(), 0);
    }

    /// Readers read together; nobody changes the thing meanwhile, and it is changed after them.
    /// Fault to see failing: a handle still counted after its reading is put back, or a change that
    /// loses the handles it took.
    #[test]
    fn a_shelf_is_changed_only_when_nobody_reads() {
        let readers = NonZeroUsize::MIN.saturating_add(2);
        let shelf = Shelf::new(7, readers);
        let nested = shelf.read(|first| {
            shelf.read(|second| {
                assert_eq!((*first, *second), (7, 7));
                assert_eq!(shelf.change(|value| *value = 0), None);
                shelf.read(|third| {
                    assert_eq!(*third, 7);
                    shelf.read(|_| ()).is_none()
                })
            })
        });
        assert_eq!(nested, Some(Some(Some(true))));
        for _ in 0..3 {
            assert!(shelf.change(|value| *value += 1).is_some());
        }
        assert_eq!(shelf.read(|value| *value), Some(10));
    }
}
