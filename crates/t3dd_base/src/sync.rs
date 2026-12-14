//! The locks of the standard library taken through poison, written once for every crate
//! (`docs/design/core.md`, amendment 91).
//!
//! A lock of the standard library is poisoned when a thread panics while it holds it; every
//! later taking then answers an error that still carries the guard. The engine reads a
//! poisoned lock as it is: the data under it stays whole at each step its holders write, and
//! the panic that poisoned it is reported where it happened. The rule is the one
//! `PoisonError::into_inner` gives, and each method here is that rule, inlined: the same code
//! as the taking written out, nothing more. The types of the locks do not change.
//!
//! Each trait is sealed: it holds for the type of the standard library it names, and for no
//! other.

use std::sync::{
    Condvar, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard,
    TryLockError, WaitTimeoutResult,
};
use std::time::Duration;

mod sealed {
    /// The types the traits of the module hold for: the locks of the standard library.
    pub trait Sealed {}

    impl<T: ?Sized> Sealed for std::sync::Mutex<T> {}
    impl<T: ?Sized> Sealed for std::sync::RwLock<T> {}
    impl Sealed for std::sync::Condvar {}
}

/// A `Mutex` of the standard library, taken through poison.
pub trait MutexThroughPoison: sealed::Sealed {
    /// What the mutex holds.
    type Held: ?Sized;

    /// The guard of the mutex, waited for; a poisoned mutex is taken as it is.
    fn locked(&self) -> MutexGuard<'_, Self::Held>;

    /// The guard of the mutex when no other holds it, without waiting; a poisoned mutex is taken
    /// as it is. `None` while another holds it.
    fn try_locked(&self) -> Option<MutexGuard<'_, Self::Held>>;
}

impl<T: ?Sized> MutexThroughPoison for Mutex<T> {
    type Held = T;

    #[inline]
    fn locked(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[inline]
    fn try_locked(&self) -> Option<MutexGuard<'_, T>> {
        match self.try_lock() {
            Ok(guard) => Some(guard),
            Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}

/// An `RwLock` of the standard library, taken through poison.
pub trait RwLockThroughPoison: sealed::Sealed {
    /// What the lock holds.
    type Held: ?Sized;

    /// A reading guard, waited for; a poisoned lock is read as it is.
    fn read_locked(&self) -> RwLockReadGuard<'_, Self::Held>;

    /// The writing guard, waited for; a poisoned lock is written as it is.
    fn write_locked(&self) -> RwLockWriteGuard<'_, Self::Held>;
}

impl<T: ?Sized> RwLockThroughPoison for RwLock<T> {
    type Held = T;

    #[inline]
    fn read_locked(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(PoisonError::into_inner)
    }

    #[inline]
    fn write_locked(&self) -> RwLockWriteGuard<'_, T> {
        self.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A `Condvar` of the standard library whose waits give back the guard through poison.
///
/// Its methods take the type the mutex holds as a parameter, as the waits of the standard
/// library do: the guard is the caller's, and each call compiles to the wait written out.
pub trait CondvarThroughPoison: sealed::Sealed {
    /// Waits for a notice, then gives back the guard, its mutex poisoned or not.
    fn wait_locked<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T>;

    /// Waits for a notice at most `timeout`, then gives back the guard, its mutex poisoned or
    /// not, and whether the time ran out.
    fn wait_timeout_locked<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult);

    /// Waits while `condition` holds of what the mutex holds, then gives back the guard, its
    /// mutex poisoned or not.
    fn wait_while_locked<'a, T, F>(
        &self,
        guard: MutexGuard<'a, T>,
        condition: F,
    ) -> MutexGuard<'a, T>
    where
        F: FnMut(&mut T) -> bool;

    /// Waits while `condition` holds of what the mutex holds, at most `timeout`, then gives back
    /// the guard, its mutex poisoned or not, and whether the time ran out.
    fn wait_timeout_while_locked<'a, T, F>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
        condition: F,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult)
    where
        F: FnMut(&mut T) -> bool;
}

impl CondvarThroughPoison for Condvar {
    #[inline]
    fn wait_locked<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
        self.wait(guard).unwrap_or_else(PoisonError::into_inner)
    }

    #[inline]
    fn wait_timeout_locked<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult) {
        self.wait_timeout(guard, timeout)
            .unwrap_or_else(PoisonError::into_inner)
    }

    #[inline]
    fn wait_while_locked<'a, T, F>(
        &self,
        guard: MutexGuard<'a, T>,
        condition: F,
    ) -> MutexGuard<'a, T>
    where
        F: FnMut(&mut T) -> bool,
    {
        self.wait_while(guard, condition)
            .unwrap_or_else(PoisonError::into_inner)
    }

    #[inline]
    fn wait_timeout_while_locked<'a, T, F>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
        condition: F,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult)
    where
        F: FnMut(&mut T) -> bool,
    {
        self.wait_timeout_while(guard, timeout, condition)
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::{CondvarThroughPoison, MutexThroughPoison, RwLockThroughPoison};
    use std::sync::{Condvar, Mutex, RwLock};
    use std::time::Duration;

    /// Poisons `lock`: a thread panics while `hold` keeps it taken.
    fn poisoned_by<L: Sync>(lock: &L, hold: fn(&L)) {
        std::thread::scope(|scope| {
            let panicked = scope
                .spawn(move || {
                    hold(lock);
                })
                .join()
                .is_err();
            assert!(panicked, "the holder panics");
        });
    }

    #[test]
    fn a_poisoned_mutex_is_taken_as_it_is() {
        let mutex = Mutex::new(7_u32);
        poisoned_by(&mutex, |mutex| {
            let mut held = mutex.locked();
            *held = 8;
            panic!("poisons the mutex");
        });
        assert!(mutex.is_poisoned());
        assert_eq!(*mutex.locked(), 8);
        assert_eq!(mutex.try_locked().as_deref(), Some(&8));
    }

    #[test]
    fn a_held_mutex_is_not_taken_without_waiting() {
        let mutex = Mutex::new(());
        let held = mutex.locked();
        assert!(mutex.try_locked().is_none());
        drop(held);
        assert!(mutex.try_locked().is_some());
    }

    #[test]
    fn a_poisoned_lock_is_read_and_written_as_it_is() {
        let lock = RwLock::new(1_u32);
        poisoned_by(&lock, |lock| {
            let mut held = lock.write_locked();
            *held = 2;
            panic!("poisons the lock");
        });
        assert!(lock.is_poisoned());
        assert_eq!(*lock.read_locked(), 2);
        *lock.write_locked() = 3;
        assert_eq!(*lock.read_locked(), 3);
    }

    #[test]
    fn the_waits_give_back_the_guard_of_a_poisoned_mutex() {
        let mutex = Mutex::new(5_u32);
        let notice = Condvar::new();
        poisoned_by(&mutex, |mutex| {
            let _guard = mutex.locked();
            panic!("poisons the mutex");
        });
        // A condition that already fails, and a wait of no time: no wait needs a notice.
        let guard = notice.wait_while_locked(mutex.locked(), |value| *value != 5);
        let (guard, ran_out) = notice.wait_timeout_locked(guard, Duration::ZERO);
        assert!(ran_out.timed_out());
        let (guard, ran_out) =
            notice.wait_timeout_while_locked(guard, Duration::ZERO, |value| *value == 5);
        assert!(ran_out.timed_out());
        assert_eq!(*guard, 5);
    }

    #[test]
    fn a_wait_gives_back_the_guard_once_notified() {
        let mutex = Mutex::new(false);
        let notice = Condvar::new();
        std::thread::scope(|scope| {
            let mut ready = mutex.locked();
            scope.spawn(|| {
                *mutex.locked() = true;
                notice.notify_all();
            });
            while !*ready {
                ready = notice.wait_locked(ready);
            }
            assert!(*ready);
        });
    }
}
