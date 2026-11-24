//! A model of the end of a node (§3.7, point 4; amendment 12 point 1), explored by the model
//! checker (`loom`), as the protocol of sleep is in `wake_model`. It runs the engine's own
//! moves, over the checker's atomics (`crate::atomics`): a node counted out of its step before
//! it releases its successors (`end_then_release`), a predecessor released (`release_one`), and
//! the count of the step set again by an exchange that acquires every count out before it
//! (`rearm_count`). The units of a batch and the queue of the tasks are the model's.
//!
//! The graph is the smallest that shows the rule: a parallel node `A` of two batches, then the
//! final exclusive node `F`, which arms one more step. Two workers take the batches from a
//! shared queue (the queues are checked by their own model); whichever ends the last batch of
//! `A` ends the node; `F` is posted, never kept, so that the other worker may run it at once.
//! The rule: a node counts itself out of the run **before** it releases its successors.
//! `F` then always finds itself the last node counted in its step. Released first, the other
//! worker may run `F` and arm the next step before `A` is counted: `A`'s late count is taken
//! from the next step, which ends one node too early — the test that breaks the rule on
//! purpose shows the checker finds it.

use std::collections::VecDeque;

use loom::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use loom::sync::{Arc, Mutex};
use loom::thread;

use super::body::{end_then_release, rearm_count, release_one};
use crate::atomics::Explored;

/// A task of the model.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Task {
    /// One batch of `A`.
    Batch,
    /// The final node.
    Final,
}

/// The batches of `A`, the nodes of the graph and the steps the run plays.
const BATCHES: u32 = 2;
const NODES: u32 = 2;
const STEPS: u32 = 2;

/// What the workers share.
struct World {
    queue: Mutex<VecDeque<Task>>,
    /// The units of `A` left in this step.
    units: AtomicU32,
    /// The predecessors of `F` left in this step.
    preds: AtomicU32,
    /// The nodes of the run left in this step.
    remaining: AtomicU32,
    /// The steps played, and the batches of `A` run in all.
    steps: AtomicU32,
    batches: AtomicU32,
    /// The run ended.
    done: AtomicBool,
    /// Whether a node counts itself out before it releases its successors.
    count_first: bool,
}

impl World {
    fn post(&self, task: Task) {
        if let Ok(mut queue) = self.queue.lock() {
            queue.push_back(task);
        }
    }

    fn take(&self) -> Option<Task> {
        self.queue
            .lock()
            .ok()
            .and_then(|mut queue| queue.pop_front())
    }

    /// Counts a node out of the run; the last one ends it.
    fn count_out(&self) {
        let before = self.remaining.fetch_sub(1, Ordering::AcqRel);
        assert!(
            before >= 1,
            "a node counted out of a run that had none left"
        );
        if before == 1 {
            self.done.store(true, Ordering::Release);
        }
    }

    /// Releases `F`, as `drain` does: its last predecessor posts it.
    fn release_final(&self) {
        if release_one::<Explored>(&self.preds) {
            self.post(Task::Final);
        }
    }

    /// `A` ends: its counter set back, then counted out and its successor released by the
    /// engine's own rule (`end_then_release`) — or, a reconstruction of the order of before,
    /// released first, to show the checker finds the fault.
    fn end_a(&self) {
        self.units.store(BATCHES, Ordering::Relaxed);
        if self.count_first {
            if end_then_release::<Explored>(&self.remaining, || self.release_final()) {
                self.done.store(true, Ordering::Release);
            }
        } else {
            self.release_final();
            self.count_out();
        }
    }

    /// The final node: the last node of its step; it arms the next step, or finishes.
    fn run_final(&self) {
        self.preds.store(1, Ordering::Relaxed);
        assert_eq!(
            self.remaining.load(Ordering::Acquire),
            1,
            "the final node ran while a node of its step was not counted out"
        );
        if self.steps.fetch_add(1, Ordering::AcqRel) + 1 < STEPS {
            // Arms the next step: the count set again, then the root planned and posted.
            rearm_count::<Explored>(&self.remaining, NODES);
            for _ in 0..BATCHES {
                self.post(Task::Batch);
            }
        } else {
            self.count_out();
        }
    }

    fn run(&self, task: Task) {
        match task {
            Task::Batch => {
                self.batches.fetch_add(1, Ordering::AcqRel);
                if self.units.fetch_sub(1, Ordering::AcqRel) == 1 {
                    self.end_a();
                }
            }
            Task::Final => self.run_final(),
        }
    }
}

/// A worker: takes and runs tasks until the run ends.
fn worker(world: &World) {
    loop {
        if let Some(task) = world.take() {
            world.run(task);
        } else if world.done.load(Ordering::Acquire) {
            return;
        } else {
            thread::yield_now();
        }
    }
}

/// Plays the run with two workers.
fn play(count_first: bool) {
    let world = Arc::new(World {
        queue: Mutex::new(VecDeque::from([Task::Batch, Task::Batch])),
        units: AtomicU32::new(BATCHES),
        preds: AtomicU32::new(1),
        remaining: AtomicU32::new(NODES),
        steps: AtomicU32::new(0),
        batches: AtomicU32::new(0),
        done: AtomicBool::new(false),
        count_first,
    });
    let other = {
        let world = Arc::clone(&world);
        thread::spawn(move || worker(&world))
    };
    worker(&world);
    assert!(other.join().is_ok());
    assert_eq!(world.steps.load(Ordering::Acquire), STEPS);
    assert_eq!(world.batches.load(Ordering::Acquire), BATCHES * STEPS);
    assert_eq!(world.remaining.load(Ordering::Acquire), 0);
}

/// The checker: the switches where a thread could have gone on, two by default,
/// `LOOM_MAX_PREEMPTIONS` up to three.
pub(super) fn checker() -> loom::model::Builder {
    let mut model = loom::model::Builder::new();
    model.preemption_bound = Some(model.preemption_bound.map_or(2, |asked| asked.min(3)));
    model
}

/// The end of a node counts it out before it releases its successors: every step ends when
/// all its nodes ended, never earlier, across a step armed again.
#[test]
fn graph_node_end_counts_out_before_release() {
    checker().check(|| play(true));
}

/// The rule broken on purpose: released first, the final node can run before the node is
/// counted out, and the checker finds it.
#[test]
#[should_panic(expected = "the final node ran while a node of its step was not counted out")]
fn graph_node_end_released_first_is_found() {
    checker().check(|| play(false));
}
