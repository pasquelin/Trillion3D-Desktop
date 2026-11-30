//! What the calling thread is to the schedulers of the process, read only where a thread asks
//! to be attached or to wait (§3.10, EX-9): a task never waits nor attaches its thread — it
//! declares a dependency, a child or a milestone instead — and a worker never does either. The
//! refusal comes at once, by its code, never as a wait.
//!
//! Nothing is written on the path of a task nor of a rest. A worker marks its thread once, at
//! its birth, and the mark leaves with it: every code of the application a worker runs is a
//! task (of the reserve, of a graph, a step of a job, a drain of a lane, a timer, a priming
//! task), but for the sink of the performance hint, which it serves outside a task, framed by a
//! second mark only when something waits for the sink. The destructors it runs at rest (the
//! bodies of graphs replaced) carry the mark of its tasks. An attached thread that runs tasks
//! notes its place in its thread at its attach and takes it off when it leaves: a task it runs
//! is told by the mark `running` that place carries already — save the two it runs without one,
//! a timer it keeps and a priming task it plays, each framed by a count of its own thread.

use core::cell::{Cell, RefCell};
use core::sync::atomic::Ordering;
use std::sync::Arc;

use super::{Shared, TaskError};

/// What the thread of a worker runs, as far as a wait is concerned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WorkerMark {
    /// Not a worker.
    None,
    /// A worker: the code of the application it runs is a task.
    InTasks,
    /// A worker that serves the sink of the performance hint: outside a task.
    OutsideTask,
}

/// The place of an attachment of this thread that runs tasks.
struct AttachedPlace {
    /// The name of the attachment in its thread (`crate::atomics::attach_spins`).
    name: u64,
    /// Its scheduler.
    shared: Arc<Shared>,
    /// Its place of participant.
    place: usize,
}

thread_local! {
    /// Whether this thread is a worker, and whether it runs a task: written at the birth and
    /// the departure of a worker, and around the sink of the performance hint.
    static WORKER: Cell<WorkerMark> = const { Cell::new(WorkerMark::None) };
    /// The attachments of this thread that run tasks: written at an attach and a detach only.
    static ATTACHED: RefCell<Vec<AttachedPlace>> = const { RefCell::new(Vec::new()) };
    /// The tasks an attached thread runs now that no place marks as running: a timer it runs as
    /// the keeper of time, a priming task it plays. Written around each of them only.
    static UNMARKED: Cell<u32> = const { Cell::new(0) };
}

/// The mark of the thread of a worker, posed for its life and taken off when it leaves,
/// unwinding included.
pub(crate) struct WorkerThread(());

impl WorkerThread {
    /// Marks the calling thread as a worker.
    pub(crate) fn mark() -> Self {
        WORKER.set(WorkerMark::InTasks);
        Self(())
    }
}

impl Drop for WorkerThread {
    fn drop(&mut self) {
        // A thread that ends has no mark left to take off.
        let _ = WORKER.try_with(|mark| mark.set(WorkerMark::None));
    }
}

/// Runs `serve` — a call of a worker to code of the application outside a task — with its
/// thread marked outside a task; on a thread that is no worker, it only runs it. A panic that
/// leaves `serve` leaves the worker too, whose mark goes with it.
pub(crate) fn outside_task<R>(serve: impl FnOnce() -> R) -> R {
    let before = WORKER.get();
    if before == WorkerMark::InTasks {
        WORKER.set(WorkerMark::OutsideTask);
    }
    let served = serve();
    WORKER.set(before);
    served
}

/// A task an attached thread runs without a place to mark it, counted for its life, unwinding
/// included.
struct UnmarkedTask(());

impl UnmarkedTask {
    /// The calling thread begins such a task.
    fn begin() -> Self {
        UNMARKED.set(UNMARKED.get().saturating_add(1));
        Self(())
    }
}

impl Drop for UnmarkedTask {
    fn drop(&mut self) {
        // A thread that ends has no count left.
        let _ = UNMARKED.try_with(|count| count.set(count.get().saturating_sub(1)));
    }
}

/// Runs `run` — a timer an attached thread runs as the keeper of time, or the priming tasks it
/// plays — counted as a task of its thread: a wait it asks is refused as any task's. Two
/// writes local to the thread, around these only: never around a task a place marks, never on
/// a worker.
pub(crate) fn unmarked_task<R>(run: impl FnOnce() -> R) -> R {
    let _task = UnmarkedTask::begin();
    run()
}

/// The attachment `name` of this thread runs tasks at `place` of `shared`.
pub(crate) fn note_attached(name: u64, shared: &Arc<Shared>, place: usize) {
    // A thread that ends has no list left: an attachment made from a destructor at its end
    // runs no task anyone could wait in.
    let _ = ATTACHED.try_with(|attached| {
        if let Ok(mut attached) = attached.try_borrow_mut() {
            attached.push(AttachedPlace {
                name,
                shared: Arc::clone(shared),
                place,
            });
        }
    });
}

/// The attachment `name` of this thread leaves.
pub(crate) fn forget_attached(name: u64) {
    let _ = ATTACHED.try_with(|attached| {
        if let Ok(mut attached) = attached.try_borrow_mut() {
            attached.retain(|at| at.name != name);
        }
    });
}

/// Refuses, at once, a wait or an attach of the calling thread when it runs a task —
/// `task.wait_inside_task` — or when it is a worker outside a task — `task.wait_on_worker`.
/// `asking` is the name of the attachment that waits, left out: a task it ran would hold it
/// borrowed, so its own mark says nothing. One read of the mark of a worker and one of the
/// count of the tasks no place marks, then one atomic read per other attachment of this thread
/// that runs tasks — none for a thread attached once.
pub(crate) fn refuse_wait(asking: Option<u64>) -> Result<(), TaskError> {
    match WORKER.try_with(Cell::get).unwrap_or(WorkerMark::None) {
        WorkerMark::InTasks => return Err(TaskError::WaitInsideTask),
        WorkerMark::OutsideTask => return Err(TaskError::WaitOnWorker),
        WorkerMark::None => {}
    }
    if UNMARKED.try_with(Cell::get).unwrap_or(0) > 0 {
        return Err(TaskError::WaitInsideTask);
    }
    let in_task = ATTACHED
        .try_with(|attached| {
            attached.try_borrow().is_ok_and(|attached| {
                attached.iter().any(|at| {
                    Some(at.name) != asking
                        && at.shared.slots.get(at.place).is_some_and(|slot| {
                            // Written by this thread only, around each task it runs.
                            slot.state.running.load(Ordering::Relaxed) != 0
                        })
                })
            })
        })
        .unwrap_or(false);
    if in_task {
        Err(TaskError::WaitInsideTask)
    } else {
        Ok(())
    }
}
