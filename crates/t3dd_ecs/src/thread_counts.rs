//! The counters of one thread that the tests of the crate read: what an extraction or a
//! destruction looked at, counted where it happens and taken back by the test.

use core::cell::Cell;
use std::thread::LocalKey;

/// One more of `counter`.
pub(crate) fn add(counter: &'static LocalKey<Cell<u64>>) {
    counter.with(|count| count.set(count.get().saturating_add(1)));
}

/// The count of `counter`, set back to zero.
pub(crate) fn take(counter: &'static LocalKey<Cell<u64>>) -> u64 {
    counter.with(|count| count.replace(0))
}
