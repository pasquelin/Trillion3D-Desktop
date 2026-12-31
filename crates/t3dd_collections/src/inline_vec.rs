//! A vector of a fixed capacity, kept in place: it never allocates. For a bound of the
//! domain (the two tracks of a pair), never merely to avoid an allocation.

use core::fmt;
use core::ops::{Deref, DerefMut};

use arrayvec::ArrayVec;

/// At most `N` values, kept in place. Full, a push fails and gives the value back: it never
/// panics and never allocates.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InlineVec<T, const N: usize> {
    values: ArrayVec<T, N>,
}

impl<T, const N: usize> InlineVec<T, N> {
    /// An empty vector.
    pub const fn new() -> Self {
        Self {
            values: ArrayVec::new_const(),
        }
    }

    /// Appends `value`, or gives it back when the vector is full.
    #[inline]
    pub fn push(&mut self, value: T) -> Result<(), T> {
        self.values
            .try_push(value)
            .map_err(arrayvec::CapacityError::element)
    }

    /// Removes and returns the last value.
    #[inline]
    pub fn pop(&mut self) -> Option<T> {
        self.values.pop()
    }

    /// Removes the value at `index` and puts the last one in its place; `None` past the end.
    pub fn swap_remove(&mut self, index: usize) -> Option<T> {
        self.values.swap_pop(index)
    }

    /// Removes the value at `index` and shifts the rest down; `None` past the end.
    pub fn remove(&mut self, index: usize) -> Option<T> {
        self.values.pop_at(index)
    }

    /// Keeps the first `len` values.
    pub fn truncate(&mut self, len: usize) {
        self.values.truncate(len);
    }

    /// Removes every value.
    pub fn clear(&mut self) {
        self.values.clear();
    }

    /// Whether the vector holds `N` values.
    pub fn is_full(&self) -> bool {
        self.values.is_full()
    }

    /// The fixed capacity, `N`.
    pub const fn capacity(&self) -> usize {
        N
    }

    /// The values, as a slice.
    pub fn as_slice(&self) -> &[T] {
        &self.values
    }

    /// The values, as a mutable slice.
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.values
    }
}

impl<T: Clone, const N: usize> InlineVec<T, N> {
    /// A vector holding a copy of `values`, or `None` when they are more than `N`.
    pub fn from_slice(values: &[T]) -> Option<Self> {
        ArrayVec::try_from(values)
            .ok()
            .map(|values| Self { values })
    }
}

impl<T, const N: usize> Default for InlineVec<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const N: usize> Deref for InlineVec<T, N> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        &self.values
    }
}

impl<T, const N: usize> DerefMut for InlineVec<T, N> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.values
    }
}

impl<'a, T, const N: usize> IntoIterator for &'a InlineVec<T, N> {
    type Item = &'a T;
    type IntoIter = core::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.values.iter()
    }
}

impl<'a, T, const N: usize> IntoIterator for &'a mut InlineVec<T, N> {
    type Item = &'a mut T;
    type IntoIter = core::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.values.iter_mut()
    }
}

impl<T: fmt::Debug, const N: usize> fmt::Debug for InlineVec<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.values.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::InlineVec;

    #[test]
    fn a_full_vector_gives_the_value_back() {
        let mut values: InlineVec<u32, 2> = InlineVec::new();
        assert_eq!(values.capacity(), 2);
        assert_eq!(values.push(1), Ok(()));
        assert_eq!(values.push(2), Ok(()));
        assert!(values.is_full());
        assert_eq!(values.push(3), Err(3));
        assert_eq!(values.as_slice(), [1, 2]);
        assert_eq!(values.pop(), Some(2));
        assert_eq!(values.len(), 1);
    }

    #[test]
    fn removals_past_the_end_give_nothing() {
        let mut values: InlineVec<u32, 4> =
            InlineVec::from_slice(&[1, 2, 3, 4]).unwrap_or_default();
        assert_eq!(values.remove(4), None);
        assert_eq!(values.swap_remove(9), None);
        assert_eq!(values.remove(0), Some(1));
        assert_eq!(values.as_slice(), [2, 3, 4]);
        assert_eq!(values.swap_remove(0), Some(2));
        assert_eq!(values.as_slice(), [4, 3]);
        values.truncate(1);
        assert_eq!(values.as_slice(), [4]);
        for value in &mut values {
            *value += 1;
        }
        assert_eq!(values.iter().sum::<u32>(), 5);
        values.clear();
        assert!(values.is_empty());
        assert_eq!(InlineVec::<u32, 1>::from_slice(&[1, 2]), None);
    }
}
