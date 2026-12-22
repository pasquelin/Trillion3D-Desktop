//! The resumes of the systems suspended after a panic (§3.24 point 1), asked from any thread
//! while a step may run, obeyed by whole steps. A system of several passes is several nodes: each
//! step takes the number of the last resume published as it begins, and a node suspended runs again
//! only once its resume is one its step took. So every pass of a system runs again from the same
//! step, the next one, never a later pass in a step whose first pass was skipped.

use core::sync::atomic::Ordering;

use crate::atomics::{AtomicWord, Atomics, Hardware};

/// Fixed (structure): no resume asked for a node since its last panic; the first one is 1.
const NOT_ASKED: u64 = 0;

/// The resumes of the nodes of a body, over the atomics `A`: the hardware's in the engine, the
/// model checker's in its model.
pub(super) struct Resumes<A: Atomics = Hardware> {
    /// The number of the last resume asked whole.
    published: A::U64,
    /// By rank, the number of the resume asked for the node since its last panic.
    asked: Box<[A::U64]>,
}

impl<A: Atomics> Resumes<A> {
    /// No resume asked for any of `nodes` nodes.
    pub(super) fn new(nodes: usize) -> Self {
        Self {
            published: A::U64::new(NOT_ASKED),
            asked: (0..nodes).map(|_| A::U64::new(NOT_ASKED)).collect(),
        }
    }

    /// Asks one resume of all of `nodes`: a step that begins after it obeys it for each of them, a
    /// step begun before for none. One caller at a time. Whether there was a node.
    pub(super) fn ask(&self, nodes: impl Iterator<Item = usize>) -> bool {
        let number = self.published.load(Ordering::Relaxed) + 1;
        let mut any = false;
        for asked in nodes.filter_map(|node| self.asked.get(node)) {
            asked.store(number, Ordering::Relaxed);
            any = true;
        }
        if any {
            // After the number of each node, which a step that reads this one finds.
            self.published.store(number, Ordering::Release);
        }
        any
    }

    /// The last resume a step that begins now obeys.
    #[inline]
    pub(super) fn published(&self) -> u64 {
        self.published.load(Ordering::Acquire)
    }

    /// Whether the resume of `node` is one that a step which obeys up to `obeyed` obeys.
    pub(super) fn reached(&self, node: usize, obeyed: u64) -> bool {
        let asked = self.of(node);
        asked != NOT_ASKED && asked <= obeyed
    }

    /// Whether a resume of `node` was asked since its last panic.
    pub(super) fn is_asked(&self, node: usize) -> bool {
        self.of(node) != NOT_ASKED
    }

    /// `node` panicked: a resume asked before is not one of this suspension.
    pub(super) fn forget(&self, node: usize) {
        if let Some(asked) = self.asked.get(node) {
            asked.store(NOT_ASKED, Ordering::Relaxed);
        }
    }

    fn of(&self, node: usize) -> u64 {
        self.asked
            .get(node)
            .map_or(NOT_ASKED, |asked| asked.load(Ordering::Relaxed))
    }
}
