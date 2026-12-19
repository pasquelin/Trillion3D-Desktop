//! The reference of a task: 64 bits, so that it fits in one atomic word and the queues are
//! written in safe Rust (§3.5). The two highest bits give its form; the rest is the form's.
//! A task of a graph (§3.5, constant of structure of §9): 2 bits of form, 14 bits of slot of
//! graph, 16 bits of node, 32 bits of range (16 of start, 16 of end).

use crate::graph::{GraphWork, mark_as_range, mark_of_range};

/// Fixed (structure): the bits below the form, in the format of a reference of a task (§9).
const FORM_SHIFT: u32 = 62;

/// Fixed (structure): the form of a task of the reserve: the low 32 bits are its slot in the
/// reserve. Its free bits above them carry a token (amendment 21 point 4): a step of a job, a
/// drain of a lane or the retirement of the bodies replaced, never a slot of the reserve.
const FORM_POOLED: u64 = 0;
/// Fixed (structure): a node of a graph: a range of its blocks, or the whole node
/// (exclusive, bound).
const FORM_NODE: u64 = 1;
/// Fixed (structure): the successors of a node of a graph to release and plan: a range of its
/// list.
const FORM_RELEASE: u64 = 2;
/// Fixed (structure): a child of a node of a graph: the low 32 bits are its slot in the reserve.
const FORM_CHILD: u64 = 3;

/// Fixed (structure): the bits of the slot of a graph.
const SLOT_SHIFT: u32 = 48;
/// Fixed (structure): the width of the slot of a graph, in bits: the most living graphs
/// (`MOST_GRAPHS`) read it.
pub(crate) const SLOT_BITS: u32 = 14;
/// The mask of the slot of a graph.
const SLOT_MASK: u64 = (1 << SLOT_BITS) - 1;
/// Fixed (structure): the bits of half a word of 64 bits: where the high half of a word
/// starts.
pub(crate) const HALF_WORD: u32 = 32;
/// The bits of the node.
const NODE_SHIFT: u32 = HALF_WORD;
/// The width of a node, of a start and of an end: the most nodes of a graph (`MOST_NODES`)
/// read it.
pub(crate) const NODE_BITS: u32 = START_SHIFT;
/// The mask of a node, of a start and of an end.
const HALF_MASK: u64 = (1 << NODE_BITS) - 1;
/// Fixed (structure): the bits of the start of a range.
pub(crate) const START_SHIFT: u32 = 16;

/// Fixed (structure): the bits of the kind of a token, under the form: 0 for a task of the
/// reserve.
const TOKEN_SHIFT: u32 = 60;
/// Fixed (structure): the width of the kind of a token: 2 bits.
const TOKEN_KIND_MASK: u64 = 0b11;
/// Fixed (structure): a token of a step of a job; 0 is a task of the reserve.
const TOKEN_JOB: u64 = 1;
/// Fixed (structure): a token of a drain of a lane.
const TOKEN_LANE: u64 = 2;
/// Fixed (structure): a token of the retirement of the bodies replaced: no field.
const TOKEN_RETIRE: u64 = 3;
/// Fixed (structure): the place that tells the look at the stacks from the retirement, which has
/// none: the two share a kind, the width of a kind full.
const STACKS_LOOK_PLACE: u32 = 1;
/// Fixed (structure): the bits of the place of a token.
const TOKEN_PLACE_SHIFT: u32 = 40;
/// Fixed (structure): the width of the place of a token, in bits: more than the most places of
/// the jobs and of the lanes the settings admit (checked when it compiles, in `job.rs` and
/// `lane.rs`).
const TOKEN_PLACE_BITS: u32 = 20;
/// The mask of the place of a token.
pub(crate) const TOKEN_PLACE_MASK: u64 = (1 << TOKEN_PLACE_BITS) - 1;
/// The width of the generation of a token: its low 40 bits.
pub(crate) const TOKEN_GENERATION_MASK: u64 = (1 << TOKEN_PLACE_SHIFT) - 1;

/// A token of L4 (amendment 21 point 4): not a task of the reserve, it takes no slot of it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Token {
    /// A step of the job of `place`, of the generation `generation` (its low 40 bits).
    Job {
        /// The place of the job.
        place: u32,
        /// Its generation, masked by `TOKEN_GENERATION_MASK`.
        generation: u64,
    },
    /// A drain of the lane of `case`, of the generation `generation` (its low 40 bits).
    Lane {
        /// The case of the lane.
        case: u32,
        /// Its generation, masked by `TOKEN_GENERATION_MASK`.
        generation: u64,
    },
    /// The retirement of the bodies replaced (`task.graph.retire`): at most one waits.
    Retire,
    /// The look at the stacks of panics that wait (`stack_wait`): at most one waits.
    StacksLook,
}

/// A task, as the queues carry it: an index, never a pointer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct TaskRef(u64);

/// The word of a task of a graph of form `form`: slot, node, and the low 32 bits.
#[inline]
fn graph_word(form: u64, slot: u32, node: u32, low: u32) -> TaskRef {
    TaskRef(
        (form << FORM_SHIFT)
            | ((u64::from(slot) & SLOT_MASK) << SLOT_SHIFT)
            | ((u64::from(node) & HALF_MASK) << NODE_SHIFT)
            | u64::from(low),
    )
}

impl TaskRef {
    /// The task in slot `slot` of the reserve (a task of fixed payload, or a boxed task).
    #[inline]
    pub(crate) fn pooled(slot: u32) -> Self {
        Self((FORM_POOLED << FORM_SHIFT) | u64::from(slot))
    }

    /// The slot of the reserve, when the task is one of the reserve (never a token).
    #[inline]
    pub(crate) fn pool_slot(self) -> Option<u32> {
        if t3dd_base::high_half(self.0) == 0 {
            Some(t3dd_base::low_half(self.0))
        } else {
            None
        }
    }

    /// The word of `token`.
    #[inline]
    pub(crate) fn token(token: Token) -> Self {
        let (kind, place, generation) = match token {
            Token::Job { place, generation } => (TOKEN_JOB, place, generation),
            Token::Lane { case, generation } => (TOKEN_LANE, case, generation),
            Token::Retire => (TOKEN_RETIRE, 0, 0),
            Token::StacksLook => (TOKEN_RETIRE, STACKS_LOOK_PLACE, 0),
        };
        Self(
            (FORM_POOLED << FORM_SHIFT)
                | (kind << TOKEN_SHIFT)
                | ((u64::from(place) & TOKEN_PLACE_MASK) << TOKEN_PLACE_SHIFT)
                | (generation & TOKEN_GENERATION_MASK),
        )
    }

    /// The token, when the task is one.
    #[inline]
    pub(crate) fn as_token(self) -> Option<Token> {
        if self.0 >> FORM_SHIFT != FORM_POOLED {
            return None;
        }
        // Masked to its width first: the cast keeps every bit.
        let place = ((self.0 >> TOKEN_PLACE_SHIFT) & TOKEN_PLACE_MASK) as u32;
        let generation = self.0 & TOKEN_GENERATION_MASK;
        match (self.0 >> TOKEN_SHIFT) & TOKEN_KIND_MASK {
            TOKEN_JOB => Some(Token::Job { place, generation }),
            TOKEN_LANE => Some(Token::Lane {
                case: place,
                generation,
            }),
            TOKEN_RETIRE if place == STACKS_LOOK_PLACE => Some(Token::StacksLook),
            TOKEN_RETIRE => Some(Token::Retire),
            _ => None,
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
            } => graph_word(FORM_NODE, slot, node, mark_of_range(start, end)),
            GraphWork::Release {
                slot,
                node,
                start,
                end,
            } => graph_word(FORM_RELEASE, slot, node, mark_of_range(start, end)),
            GraphWork::Child { slot, node, pooled } => graph_word(FORM_CHILD, slot, node, pooled),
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
        let (start, end) = mark_as_range(t3dd_base::low_half(self.0));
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
                pooled: t3dd_base::low_half(self.0),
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
    use super::{FORM_SHIFT, TOKEN_GENERATION_MASK, TaskRef, Token};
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
    fn a_token_is_never_a_slot_of_the_reserve() {
        let tokens = [
            Token::Job {
                place: 0,
                generation: 0,
            },
            Token::Job {
                place: (1 << 20) - 1,
                generation: TOKEN_GENERATION_MASK,
            },
            Token::Lane {
                case: 4_095,
                generation: 7,
            },
            Token::Retire,
            Token::StacksLook,
        ];
        for token in tokens {
            let word = TaskRef::token(token);
            assert_eq!(word.pool_slot(), None);
            assert_eq!(word.graph_work(), None);
            assert_eq!(TaskRef::from_bits(word.to_bits()).as_token(), Some(token));
        }
        assert_eq!(TaskRef::pooled(9).as_token(), None);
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
