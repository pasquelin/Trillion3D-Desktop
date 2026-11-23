//! The reference of a task: 64 bits, so that it fits in one atomic word and the queues are
//! written in safe Rust (§3.5). The two highest bits give its form; the rest is the form's.

/// The bits below the form.
const FORM_SHIFT: u32 = 62;

/// The form of a task of the reserve: the low 32 bits are its slot in the reserve. The
/// forms of a graph's tasks (lot L3) take the other values of the two bits.
const FORM_POOLED: u64 = 0;

/// A task, as the queues carry it: an index, never a pointer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct TaskRef(u64);

impl TaskRef {
    /// The task in slot `slot` of the reserve (a task of fixed payload, or a boxed task).
    #[inline]
    pub(crate) fn pooled(slot: u32) -> Self {
        Self((FORM_POOLED << FORM_SHIFT) | u64::from(slot))
    }

    /// The slot of the reserve, when the task is one of the reserve.
    #[inline]
    pub(crate) fn pool_slot(self) -> Option<u32> {
        if self.0 >> FORM_SHIFT == FORM_POOLED {
            u32::try_from(self.0 & u64::from(u32::MAX)).ok()
        } else {
            None
        }
    }

    /// The word a queue holds.
    #[inline]
    pub(crate) const fn to_bits(self) -> u64 {
        self.0
    }

    /// The task a queue gave back.
    #[inline]
    pub(crate) const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }
}

#[cfg(test)]
mod tests {
    use super::{FORM_SHIFT, TaskRef};

    #[test]
    fn a_pooled_task_keeps_its_slot() {
        for slot in [0, 1, 4_095, u32::MAX] {
            let task = TaskRef::pooled(slot);
            assert_eq!(task.pool_slot(), Some(slot));
            assert_eq!(TaskRef::from_bits(task.to_bits()), task);
        }
        assert_eq!(TaskRef::from_bits(1 << FORM_SHIFT).pool_slot(), None);
    }
}
