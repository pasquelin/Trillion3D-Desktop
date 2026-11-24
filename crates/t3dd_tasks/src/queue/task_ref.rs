//! The reference of a task: 64 bits, so that it fits in one atomic word and the queues are
//! written in safe Rust (§3.5). The two highest bits give its form; the rest is the form's.
//! A task of a graph (§3.5, constant of structure of §9): 2 bits of form, 14 bits of slot of
//! graph, 16 bits of node, 32 bits of range (16 of start, 16 of end).

use crate::graph::GraphWork;

/// The bits below the form.
const FORM_SHIFT: u32 = 62;

/// The form of a task of the reserve: the low 32 bits are its slot in the reserve.
const FORM_POOLED: u64 = 0;
/// A node of a graph: a range of its blocks, or the whole node (exclusive, bound).
const FORM_NODE: u64 = 1;
/// The successors of a node of a graph to release and plan: a range of its list.
const FORM_RELEASE: u64 = 2;
/// A child of a node of a graph: the low 32 bits are its slot in the reserve.
const FORM_CHILD: u64 = 3;

/// The bits of the slot of a graph.
const SLOT_SHIFT: u32 = 48;
/// The width of the slot of a graph: 14 bits.
const SLOT_MASK: u64 = (1 << 14) - 1;
/// The bits of half a word of 64 bits: where the high half of a word starts.
pub(crate) const HALF_WORD: u32 = 32;
/// The bits of the node.
const NODE_SHIFT: u32 = HALF_WORD;
/// The width of a node, of a start and of an end: 16 bits.
const HALF_MASK: u64 = (1 << START_SHIFT) - 1;
/// The bits of the start of a range.
pub(crate) const START_SHIFT: u32 = 16;

/// A task, as the queues carry it: an index, never a pointer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct TaskRef(u64);

/// The word of a task of a graph of form `form`: slot, node, and the low 32 bits.
#[inline]
fn graph_word(form: u64, slot: u32, node: u32, low: u64) -> TaskRef {
    TaskRef(
        (form << FORM_SHIFT)
            | ((u64::from(slot) & SLOT_MASK) << SLOT_SHIFT)
            | ((u64::from(node) & HALF_MASK) << NODE_SHIFT)
            | (low & u64::from(u32::MAX)),
    )
}

/// The low 32 bits of a range.
#[inline]
fn range_bits(start: u32, end: u32) -> u64 {
    ((u64::from(start) & HALF_MASK) << START_SHIFT) | (u64::from(end) & HALF_MASK)
}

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

    /// A task of a graph (lot L3): its fields fit their widths, which the compilation and the
    /// table of the graphs guarantee (§9: 16 384 slots, 65 535 nodes, 65 535 blocks).
    #[inline]
    pub(crate) fn graph(task: GraphWork) -> Self {
        match task {
            GraphWork::Node {
                slot,
                node,
                start,
                end,
            } => graph_word(FORM_NODE, slot, node, range_bits(start, end)),
            GraphWork::Release {
                slot,
                node,
                start,
                end,
            } => graph_word(FORM_RELEASE, slot, node, range_bits(start, end)),
            GraphWork::Child { slot, node, pooled } => {
                graph_word(FORM_CHILD, slot, node, u64::from(pooled))
            }
        }
    }

    /// The task of a graph, when the task is one.
    #[inline]
    pub(crate) fn graph_work(self) -> Option<GraphWork> {
        let form = self.0 >> FORM_SHIFT;
        if form == FORM_POOLED {
            return None;
        }
        // Each field is masked to its width first: the casts keep every bit.
        let slot = ((self.0 >> SLOT_SHIFT) & SLOT_MASK) as u32;
        let node = ((self.0 >> NODE_SHIFT) & HALF_MASK) as u32;
        let start = ((self.0 >> START_SHIFT) & HALF_MASK) as u32;
        let end = (self.0 & HALF_MASK) as u32;
        match form {
            FORM_NODE => Some(GraphWork::Node {
                slot,
                node,
                start,
                end,
            }),
            FORM_RELEASE => Some(GraphWork::Release {
                slot,
                node,
                start,
                end,
            }),
            FORM_CHILD => Some(GraphWork::Child {
                slot,
                node,
                // Masked to the low half first: the cast keeps every bit.
                pooled: (self.0 & u64::from(u32::MAX)) as u32,
            }),
            _ => None,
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
    use crate::graph::GraphWork;

    #[test]
    fn a_pooled_task_keeps_its_slot() {
        for slot in [0, 1, 4_095, u32::MAX] {
            let task = TaskRef::pooled(slot);
            assert_eq!(task.pool_slot(), Some(slot));
            assert_eq!(task.graph_work(), None);
            assert_eq!(TaskRef::from_bits(task.to_bits()), task);
        }
        assert_eq!(TaskRef::from_bits(1 << FORM_SHIFT).pool_slot(), None);
    }

    #[test]
    fn a_task_of_a_graph_keeps_its_fields() {
        let tasks = [
            GraphWork::Node {
                slot: 16_383,
                node: 65_535,
                start: 0,
                end: 65_535,
            },
            GraphWork::Node {
                slot: 0,
                node: 3,
                start: 7,
                end: 7,
            },
            GraphWork::Release {
                slot: 12,
                node: 9,
                start: 64,
                end: 300,
            },
            GraphWork::Child {
                slot: 5,
                node: 1,
                pooled: u32::MAX,
            },
        ];
        for task in tasks {
            let word = TaskRef::graph(task);
            assert_eq!(word.pool_slot(), None);
            assert_eq!(TaskRef::from_bits(word.to_bits()).graph_work(), Some(task));
        }
    }
}
