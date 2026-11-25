//! The places of the calls served at once (`mcp.concurrent_calls`, docs/design/commandes.md,
//! amendment 30, point 5): one count shared by the three ways of serving, taken at once (the
//! loop of the plan B), by a thread that waits (an exchange of HTTP), or by a task that awaits
//! (`rmcp`).

use std::pin::pin;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

/// The places left, and what wakes those that wait for one.
pub(crate) struct Places {
    free: Mutex<usize>,
    /// Wakes a thread that waits for a place.
    freed: Condvar,
    /// Wakes a task that awaits a place.
    notify: Notify,
}

/// A place taken: given back when dropped, however its call ends.
pub(crate) struct Place(Arc<Places>);

impl Drop for Place {
    fn drop(&mut self) {
        *self.0.free() += 1;
        self.0.freed.notify_all();
        self.0.notify.notify_one();
    }
}

impl Places {
    /// `count` places, all free.
    pub(crate) fn new(count: usize) -> Arc<Self> {
        Arc::new(Self {
            free: Mutex::new(count),
            freed: Condvar::new(),
            notify: Notify::new(),
        })
    }

    /// The count of places left; a poisoned lock is taken as it is (a count stays whole).
    fn free(&self) -> MutexGuard<'_, usize> {
        self.free.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A place now, if one is left.
    pub(crate) fn try_take(self: &Arc<Self>) -> Option<Place> {
        let mut free = self.free();
        (*free > 0).then(|| {
            *free -= 1;
            Place(Arc::clone(self))
        })
    }

    /// A place, the thread waiting until one is given back.
    pub(crate) fn take_blocking(self: &Arc<Self>) -> Place {
        let mut free = self.free();
        while *free == 0 {
            free = self
                .freed
                .wait(free)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *free -= 1;
        Place(Arc::clone(self))
    }

    /// A place, the task awaiting until one is given back.
    pub(crate) async fn take(self: &Arc<Self>) -> Place {
        loop {
            // Listened to before the count is read: a place given back in between still wakes it.
            let mut notified = pin!(self.notify.notified());
            notified.as_mut().enable();
            if let Some(place) = self.try_take() {
                return place;
            }
            notified.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_given_back_is_taken_again() {
        let places = Places::new(1);
        let first = places.try_take();
        assert!(first.is_some());
        assert!(places.try_take().is_none());
        let waiting = {
            let places = Arc::clone(&places);
            std::thread::spawn(move || drop(places.take_blocking()))
        };
        drop(first);
        assert!(waiting.join().is_ok());
        assert!(places.try_take().is_some());
    }
}
