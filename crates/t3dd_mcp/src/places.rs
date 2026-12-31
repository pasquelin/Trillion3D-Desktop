//! The places of the calls served at once (`mcp.concurrent_calls`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md,
//! §3.12.2): one count shared by the three ways of serving, taken at once
//! (the loop of the plan B), by a thread that waits (an exchange of HTTP), or by a task that
//! awaits (`rmcp`, under the option of the same name: docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2). Those that wait are
//! served in the order they came: a place given back goes to the first of them, and wakes it
//! alone.

use std::collections::VecDeque;
#[cfg(feature = "rmcp")]
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};

#[cfg(feature = "rmcp")]
use tokio::sync::Notify;

/// One that waits for a place: what tells it the place is its own.
#[derive(Default)]
struct Waiter {
    /// The place was handed to it; set under the lock of the places.
    given: AtomicBool,
    /// Wakes it when it is a thread.
    thread: Condvar,
    /// Wakes it when it is a task.
    #[cfg(feature = "rmcp")]
    task: Notify,
}

/// The places left, and those that wait for one, in the order they came.
#[derive(Default)]
struct State {
    free: usize,
    waiters: VecDeque<Arc<Waiter>>,
}

/// The places of a server.
pub(crate) struct Places {
    state: Mutex<State>,
}

/// A place taken: given back when dropped, however its call ends.
pub(crate) struct Place(Arc<Places>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.give_back(&mut self.0.state());
    }
}

impl Places {
    /// `count` places, all free.
    pub(crate) fn new(count: usize) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                free: count,
                waiters: VecDeque::new(),
            }),
        })
    }

    /// The places and those that wait; a poisoned lock is taken as it is (a count stays whole).
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.locked()
    }

    /// A place given back: to the first that waits, woken alone; free when none waits.
    fn give_back(&self, state: &mut State) {
        match state.waiters.pop_front() {
            Some(waiter) => {
                waiter.given.store(true, Ordering::Release);
                waiter.thread.notify_one();
                #[cfg(feature = "rmcp")]
                waiter.task.notify_one();
            }
            None => state.free += 1,
        }
    }

    /// One that waits and leaves: out of the line, or, when the place was already its own, the
    /// place given back.
    fn leave(&self, waiter: &Arc<Waiter>) {
        let mut state = self.state();
        if waiter.given.load(Ordering::Acquire) {
            self.give_back(&mut state);
        } else if let Some(rank) = state
            .waiters
            .iter()
            .position(|queued| Arc::ptr_eq(queued, waiter))
        {
            state.waiters.remove(rank);
        }
    }

    /// A place now, if one is free and none waits before; `state` is the lock already held.
    fn take_free(self: &Arc<Self>, state: &mut State) -> Option<Place> {
        (state.free > 0 && state.waiters.is_empty()).then(|| {
            state.free -= 1;
            Place(Arc::clone(self))
        })
    }

    /// A place now, as [`Places::take_free`]; else one more in line, last, told when the place
    /// is its own. Under the lock already held (`state`): a place given back after reaches it.
    fn take_or_queue(self: &Arc<Self>, state: &mut State) -> Result<Place, Arc<Waiter>> {
        if let Some(place) = self.take_free(state) {
            return Ok(place);
        }
        let waiter = Arc::new(Waiter::default());
        state.waiters.push_back(Arc::clone(&waiter));
        Err(waiter)
    }

    /// A place now, if one is free and none waits before.
    pub(crate) fn try_take(self: &Arc<Self>) -> Option<Place> {
        self.take_free(&mut self.state())
    }

    /// A place, the thread waiting in line for it; `None` once `cancelled` holds (it is looked
    /// at each time the thread is woken: see [`Places::wake_waiters`]).
    pub(crate) fn take_blocking(self: &Arc<Self>, cancelled: impl Fn() -> bool) -> Option<Place> {
        let mut state = self.state();
        let waiter = match self.take_or_queue(&mut state) {
            Ok(place) => return Some(place),
            Err(waiter) => waiter,
        };
        loop {
            if waiter.given.load(Ordering::Acquire) {
                return Some(Place(Arc::clone(self)));
            }
            if cancelled() {
                drop(state);
                self.leave(&waiter);
                return None;
            }
            state = waiter.thread.wait_locked(state);
        }
    }

    /// Wakes every thread and every task that waits, to look again whether its call was
    /// cancelled.
    pub(crate) fn wake_waiters(&self) {
        for waiter in &self.state().waiters {
            waiter.thread.notify_one();
            #[cfg(feature = "rmcp")]
            waiter.task.notify_one();
        }
    }

    /// A place, the task awaiting in line for it; `None` once `cancelled` holds (it is looked
    /// at each time the task is woken: see [`Places::wake_waiters`]). A task dropped while it
    /// waits leaves the line, and gives back the place it was just handed.
    #[cfg(feature = "rmcp")]
    pub(crate) async fn take_unless(
        self: &Arc<Self>,
        cancelled: impl Fn() -> bool,
    ) -> Option<Place> {
        let queued = self.take_or_queue(&mut self.state());
        let waiter = match queued {
            Ok(place) => return Some(place),
            Err(waiter) => waiter,
        };
        let mut line = InLine {
            places: self,
            waiter,
            served: false,
        };
        loop {
            // Listened to before the flag is read: a place handed in between still wakes it.
            let mut handed = pin!(line.waiter.task.notified());
            handed.as_mut().enable();
            if line.waiter.given.load(Ordering::Acquire) {
                line.served = true;
                return Some(Place(Arc::clone(self)));
            }
            if cancelled() {
                return None;
            }
            handed.await;
        }
    }
}

/// A task in line for a place: leaves the line when dropped before it is served.
#[cfg(feature = "rmcp")]
struct InLine<'a> {
    places: &'a Places,
    waiter: Arc<Waiter>,
    served: bool,
}

#[cfg(feature = "rmcp")]
impl Drop for InLine<'_> {
    fn drop(&mut self) {
        if !self.served {
            self.places.leave(&self.waiter);
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "rmcp")]
    use std::future::Future;
    #[cfg(feature = "rmcp")]
    use std::task::{Context, Poll, Waker};

    use super::*;

    #[test]
    fn a_place_given_back_is_taken_again() {
        let places = Places::new(1);
        let first = places.try_take();
        assert!(first.is_some());
        assert!(places.try_take().is_none());
        let waiting = {
            let places = Arc::clone(&places);
            std::thread::spawn(move || drop(places.take_blocking(|| false)))
        };
        drop(first);
        assert!(waiting.join().is_ok());
        assert!(places.try_take().is_some());
    }

    #[cfg(feature = "rmcp")]
    #[test]
    fn places_go_in_the_order_of_arrival() {
        let places = Places::new(1);
        let held = places.try_take();
        let mut context = Context::from_waker(Waker::noop());
        let mut first = pin!(places.take_unless(|| false));
        let mut second = pin!(places.take_unless(|| false));
        assert!(first.as_mut().poll(&mut context).is_pending());
        assert!(second.as_mut().poll(&mut context).is_pending());
        drop(held);
        // The place goes to the first in line; neither the second nor a newcomer takes it.
        assert!(second.as_mut().poll(&mut context).is_pending());
        assert!(places.try_take().is_none());
        let Poll::Ready(place) = first.as_mut().poll(&mut context) else {
            unreachable!("the first in line is served")
        };
        drop(place);
        assert!(second.as_mut().poll(&mut context).is_ready());
    }

    #[cfg(feature = "rmcp")]
    #[test]
    fn a_cancelled_task_leaves_the_line() {
        let places = Places::new(1);
        let held = places.try_take();
        let cancelled = AtomicBool::new(false);
        let mut context = Context::from_waker(Waker::noop());
        let mut waiting = pin!(places.take_unless(|| cancelled.load(Ordering::Acquire)));
        assert!(waiting.as_mut().poll(&mut context).is_pending());
        // Cancelled and woken, it leaves without the place.
        cancelled.store(true, Ordering::Release);
        places.wake_waiters();
        assert!(matches!(
            waiting.as_mut().poll(&mut context),
            Poll::Ready(None)
        ));
        drop(held);
        assert!(
            places.try_take().is_some(),
            "the place is free, nobody in line"
        );
    }

    #[test]
    fn a_cancelled_thread_leaves_the_line() {
        let places = Places::new(1);
        let held = places.try_take();
        let cancelled = Arc::new(AtomicBool::new(false));
        let waiting = {
            let (places, cancelled) = (Arc::clone(&places), Arc::clone(&cancelled));
            std::thread::spawn(move || {
                places
                    .take_blocking(|| cancelled.load(Ordering::Acquire))
                    .is_none()
            })
        };
        // Once in line, cancelled and woken, it leaves without the place.
        let in_line = t3dd_base::test_support::until_within(
            t3dd_base::test_support::TEST_WAIT_LIMIT,
            core::time::Duration::ZERO,
            &mut || !places.state().waiters.is_empty(),
        );
        cancelled.store(true, Ordering::Release);
        places.wake_waiters();
        assert!(waiting.join().is_ok_and(|left| left));
        assert!(in_line, "the thread never stood in line");
        drop(held);
        assert!(places.try_take().is_some());
    }
}
