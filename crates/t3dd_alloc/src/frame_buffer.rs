//! A buffer whose capacity is kept: the data of a frame in flight, from one stage to the
//! next, or up to the command boundary; and, under the name `RetainedVec`, the durable
//! containers of an owner. One way to empty it, `recycle`, which keeps the capacity; the
//! capacity only drops through `release_capacity`, called by its owner's `trim` step.

use core::ops::{Deref, DerefMut};

use crate::account::MemoryAccount;

/// A vector that never gives its capacity back by itself: it grows only past its
/// high-water mark, and empties only by `recycle`. Its tag moves on a change of capacity
/// only, never on a push under the mark.
pub struct FrameBuffer<T> {
    values: Vec<T>,
    account: MemoryAccount,
}

/// The same contract, for a durable owner.
pub type RetainedVec<T> = FrameBuffer<T>;

impl<T> FrameBuffer<T> {
    /// A buffer with room for `reserved` values, under `account`.
    pub fn new(account: MemoryAccount, reserved: usize) -> Self {
        let values = Vec::with_capacity(reserved);
        account.block_taken(bytes_of::<T>(values.capacity()));
        Self { values, account }
    }

    /// Appends a value; grows only when the buffer is past its high-water mark.
    #[inline]
    pub fn push(&mut self, value: T) {
        if self.values.len() == self.values.capacity() {
            self.grow_for_one();
        }
        self.values.push(value);
    }

    /// Appends `value` only within the room held, never growing: one comparison; the value is
    /// given back when the buffer is full. What a writer whose room was reserved before calls.
    ///
    /// # Errors
    ///
    /// The value itself, when the buffer holds as many values as its capacity.
    #[inline]
    pub fn push_within_capacity(&mut self, value: T) -> Result<(), T> {
        if self.values.len() == self.values.capacity() {
            return Err(value);
        }
        self.values.push(value);
        Ok(())
    }

    /// Appends the values of `values` in one block; grows only when they pass the room held, in
    /// one step, to at least what they need (the vector may take more); the account follows the
    /// capacity taken.
    #[inline]
    pub fn extend_from_slice(&mut self, values: &[T])
    where
        T: Copy,
    {
        let before = self.values.capacity();
        self.values.extend_from_slice(values);
        let after = self.values.capacity();
        if after != before {
            self.account
                .block_resized(bytes_of::<T>(before), bytes_of::<T>(after));
        }
    }

    /// The cold path of `push`: one more value than ever before.
    #[cold]
    #[inline(never)]
    fn grow_for_one(&mut self) {
        let before = self.values.capacity();
        self.values.reserve(1);
        self.account
            .block_resized(bytes_of::<T>(before), bytes_of::<T>(self.values.capacity()));
    }

    /// Empties the buffer and keeps its capacity: the only way to empty it. The destructor
    /// of each value runs.
    #[inline]
    pub fn recycle(&mut self) {
        self.values.clear();
    }

    /// Gives back the capacity above `keep` values (and above the values held), and
    /// returns the bytes given back to the global allocator. Called by the owner's `trim`
    /// step only, off the frame.
    pub fn release_capacity(&mut self, keep: usize) -> usize {
        let before = self.values.capacity();
        self.values.shrink_to(keep.max(self.values.len()));
        let after = self.values.capacity();
        self.account
            .block_resized(bytes_of::<T>(before), bytes_of::<T>(after));
        bytes_of::<T>(before.saturating_sub(after))
    }

    /// The values held.
    #[inline]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether no value is held.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The values the buffer holds without growing.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.values.capacity()
    }

    /// The tag of the buffer.
    pub fn account(&self) -> MemoryAccount {
        self.account
    }
}

impl<T> Drop for FrameBuffer<T> {
    fn drop(&mut self) {
        self.account
            .block_given_back(bytes_of::<T>(self.values.capacity()));
    }
}

impl<T> Deref for FrameBuffer<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        &self.values
    }
}

impl<T> DerefMut for FrameBuffer<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.values
    }
}

/// The bytes of `count` values of `T`.
const fn bytes_of<T>(count: usize) -> usize {
    count.saturating_mul(size_of::<T>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{AccountsFull, declare_account};

    #[test]
    fn nothing_frees_but_release_capacity() -> Result<(), AccountsFull> {
        let account = declare_account("test.frame_buffer.keep")?;
        let mut buffer = FrameBuffer::new(account, 4);
        for value in 0..1000_u64 {
            buffer.push(value);
        }
        let grown = buffer.capacity();
        assert!(grown >= 1000);
        buffer.recycle();
        assert!(buffer.is_empty());
        assert_eq!(buffer.capacity(), grown);
        // Under the mark, a push moves no counter.
        let events = account.stats().events;
        for value in 0..1000_u64 {
            buffer.push(value);
        }
        buffer.truncate_for_test(10);
        assert_eq!(account.stats().events, events);
        assert_eq!(buffer.capacity(), grown);
        // Only the owner's trim gives capacity back, never under what is held.
        let given_back = buffer.release_capacity(0);
        assert_eq!(buffer.len(), 10);
        assert!(buffer.capacity() >= 10 && buffer.capacity() < grown);
        assert_eq!(given_back, (grown - buffer.capacity()) * 8);
        assert_eq!(
            account.stats().reserved_bytes,
            (buffer.capacity() * 8) as u64
        );
        drop(buffer);
        assert_eq!(account.stats().reserved_bytes, 0);
        Ok(())
    }

    /// Within its room a value is taken; past it, it comes back and nothing grows.
    #[test]
    fn a_push_within_capacity_never_grows() -> Result<(), AccountsFull> {
        let account = declare_account("test.frame_buffer.within")?;
        let mut buffer = FrameBuffer::new(account, 2);
        let room = buffer.capacity();
        for value in 0..room {
            assert_eq!(buffer.push_within_capacity(value), Ok(()));
        }
        assert_eq!(buffer.push_within_capacity(room), Err(room));
        assert_eq!(buffer.capacity(), room);
        assert_eq!(buffer.len(), room);
        Ok(())
    }

    #[test]
    fn a_block_copy_grows_once_and_counts_it() -> Result<(), AccountsFull> {
        let account = declare_account("test.frame_buffer.block")?;
        let mut buffer = FrameBuffer::new(account, 2);
        let room = buffer.capacity();
        buffer.extend_from_slice(&[1_u64, 2]);
        assert_eq!(buffer.capacity(), room, "within the room held, no growth");
        let values: Vec<u64> = (0..1000).collect();
        buffer.extend_from_slice(&values);
        assert_eq!(buffer.len(), 1002);
        assert_eq!(&buffer[2..], &values[..]);
        assert_eq!(
            account.stats().reserved_bytes,
            (buffer.capacity() * core::mem::size_of::<u64>()) as u64
        );
        Ok(())
    }

    #[test]
    fn a_buffer_counts_once_through_zero_bytes() -> Result<(), AccountsFull> {
        let account = declare_account("test.frame_buffer.zero")?;
        // Born empty, then grown, then dropped.
        let mut buffer = FrameBuffer::new(account, 0);
        assert_eq!(
            (account.stats().reserved_bytes, account.stats().blocks),
            (0, 1)
        );
        buffer.push(1_u32);
        assert_eq!(account.stats().blocks, 1);
        drop(buffer);
        assert_eq!(
            (account.stats().reserved_bytes, account.stats().blocks),
            (0, 0)
        );
        // Grown, emptied, trimmed down to nothing, then dropped.
        let mut buffer = FrameBuffer::new(account, 16);
        buffer.push(1_u32);
        buffer.recycle();
        assert_eq!(buffer.release_capacity(0), 64);
        assert_eq!(
            (account.stats().reserved_bytes, account.stats().blocks),
            (0, 1)
        );
        drop(buffer);
        assert_eq!(
            (account.stats().reserved_bytes, account.stats().blocks),
            (0, 0)
        );
        Ok(())
    }

    impl<T> FrameBuffer<T> {
        /// Drops values past `len`, for the test only: a buffer has no such operation.
        fn truncate_for_test(&mut self, len: usize) {
            self.values.truncate(len);
        }
    }
}
