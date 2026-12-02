//! What the calling thread is to the schedulers of the process, read where a thread asks to
//! be attached or to wait (§3.10, EX-9): a task never waits nor attaches its thread — it
//! declares a dependency, a child or a milestone instead — and a worker never does either. The
//! refusal comes at once, by its code, never as a wait. The same marks tell any caller what
//! the thread is to the image (`calling_thread`, §3.11), by reads only.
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

use super::{Family, Shared, TaskError};
use crate::queue::Band;

/// What the calling thread is to the image (§3.11), as `calling_thread` reads it: each caller
/// chooses which of these it refuses — a wait for the card, a submission outside the image.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CallingThread {
    /// A worker of the frame family, whatever it runs: a task of the image, a step of a job
    /// between two runs, nothing.
    FrameWorker,
    /// A thread that holds a live attachment of role `Conductor` (`AttachedRole::Conductor`).
    Conductor,
    /// A thread that runs now a task of a band of the image (`Band::Urgent`, `Band::Frame`)
    /// without being a frame worker: a worker of service that helps the frame, an attached
    /// `Main` or `Participant` that runs a task of these bands, bound or stolen. A task run on
    /// the spot inside it reads by its own band: only the innermost task is told.
    FrameTask,
    /// Any other thread: a dedicated thread, a worker of service outside the bands of the image,
    /// an attached thread outside a task of these bands, a thread the scheduler does not know,
    /// a thread whose marks are already destroyed as it ends.
    Other,
}

impl CallingThread {
    /// Whether the thread holds an image: true for every answer but `Other`.
    pub const fn holds_an_image(self) -> bool {
        !matches!(self, Self::Other)
    }

    /// What it is, as a refusal cites it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::FrameWorker => "a frame worker",
            Self::Conductor => "the conductor",
            Self::FrameTask => "a task of the frame bands",
            Self::Other => "another thread",
        }
    }
}

/// What the calling thread is to the image (§3.11), the first that holds in this order: a
/// worker of the frame family; a thread attached as the conductor; a thread that runs a task of
/// a band of the image; anything else. Reads only: at most one borrow of the mark of a worker
/// and one atomic read of the band its place runs, then one borrow of the attachments of the
/// thread and, per attachment, one comparison and at most one atomic read. No write, no lock,
/// no allocation, no call to the system once the thread touched its marks.
pub fn calling_thread() -> CallingThread {
    let worker = WORKER_AT
        .try_with(|at| {
            at.try_borrow().ok().and_then(|at| {
                at.as_ref().map(|at| match at.family {
                    Family::Frame => CallingThread::FrameWorker,
                    Family::Service if runs_band_of_image(&at.shared, at.place) => {
                        CallingThread::FrameTask
                    }
                    Family::Service => CallingThread::Other,
                })
            })
        })
        .ok()
        .flatten();
    // A worker is never attached (`attach` refuses it): its answer is whole.
    if let Some(worker) = worker {
        return worker;
    }
    ATTACHMENTS
        .try_with(|attachments| {
            attachments
                .try_borrow()
                .ok()
                .map_or(CallingThread::Other, |attachments| {
                    let mut reading = CallingThread::Other;
                    for at in attachments.iter() {
                        if at.conductor {
                            return CallingThread::Conductor;
                        }
                        if reading == CallingThread::Other
                            && at
                                .runs_at
                                .as_ref()
                                .is_some_and(|(shared, place)| runs_band_of_image(shared, *place))
                        {
                            reading = CallingThread::FrameTask;
                        }
                    }
                    reading
                })
        })
        .unwrap_or(CallingThread::Other)
}

/// Whether the participant of `place` runs a task of a band of the image: its mark `running`,
/// the band of its task plus one, written by this thread only around each task it runs, so
/// that a relaxed read sees its own write.
fn runs_band_of_image(shared: &Shared, place: usize) -> bool {
    shared.slots.get(place).is_some_and(|slot| {
        usize::from(slot.state.running.load(Ordering::Relaxed))
            .checked_sub(1)
            .and_then(|band| Band::ALL.get(band))
            .is_some_and(|band| band.is_frame())
    })
}

/// The worker a thread is, for `calling_thread`: its family, its scheduler and its place.
struct WorkerAt {
    /// Its family.
    family: Family,
    /// Its scheduler.
    shared: Arc<Shared>,
    /// Its place of participant.
    place: usize,
}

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

/// An attachment of this thread.
struct Attachment {
    /// Its name in its thread (`note_attachment`).
    name: u64,
    /// The turns of spinning the thread had when it attached (`task.spins_before_yield`): what
    /// the thread gets back when it leaves (amendment 26 point 22).
    turns_found: u32,
    /// Its scheduler and its place of participant, once it runs tasks.
    runs_at: Option<(Arc<Shared>, usize)>,
    /// Whether its role is `Conductor`: written at its attach only.
    conductor: bool,
}

thread_local! {
    /// Whether this thread is a worker, and whether it runs a task: written at the birth and
    /// the departure of a worker, and around the sink of the performance hint.
    static WORKER: Cell<WorkerMark> = const { Cell::new(WorkerMark::None) };
    /// The worker this thread is: written at the birth and the departure of a worker only.
    static WORKER_AT: RefCell<Option<WorkerAt>> = const { RefCell::new(None) };
    /// The attachments of this thread, in the order they attached: written at an attach and a
    /// detach only, never in a wait.
    static ATTACHMENTS: RefCell<Vec<Attachment>> = const { RefCell::new(Vec::new()) };
    /// The attachments this thread made so far: the name of its next one. A name needs only be
    /// unique in its thread, whose list alone holds it (an attachment never leaves its thread);
    /// a plain cell, without a destructor.
    static ATTACHMENT_NAMES: Cell<u64> = const { Cell::new(0) };
    /// The tasks an attached thread runs now that no place marks as running: a timer it runs as
    /// the keeper of time, a priming task it plays. Written around each of them only.
    static UNMARKED: Cell<u32> = const { Cell::new(0) };
}

/// The mark of the thread of a worker, posed for its life and taken off when it leaves,
/// unwinding included.
pub(crate) struct WorkerThread(());

impl WorkerThread {
    /// Marks the calling thread as the worker of `family` at `place` of `shared`. The clone of
    /// `shared` is one atomic increment, at the birth of the worker, which holds its own for
    /// its life anyway.
    pub(crate) fn mark(family: Family, shared: &Arc<Shared>, place: usize) -> Self {
        WORKER.set(WorkerMark::InTasks);
        let worker = WorkerAt {
            family,
            shared: Arc::clone(shared),
            place,
        };
        let _ = WORKER_AT.try_with(|at| {
            if let Ok(mut at) = at.try_borrow_mut() {
                *at = Some(worker);
            }
        });
        Self(())
    }
}

impl Drop for WorkerThread {
    fn drop(&mut self) {
        // A thread that ends has no mark left to take off.
        let _ = WORKER.try_with(|mark| mark.set(WorkerMark::None));
        let gone = WORKER_AT
            .try_with(|at| at.try_borrow_mut().ok().and_then(|mut at| at.take()))
            .ok()
            .flatten();
        // Its hold of the scheduler goes once the mark is free again.
        drop(gone);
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

/// An attachment of this thread begins, and takes `spins` turns of spinning; the turns the
/// thread had are kept, to be given back when it leaves (`forget_attached`). `conductor`: its
/// role is `Conductor`, which `calling_thread` tells while it lives. Its name in the thread.
/// Where the thread already destroyed its list, nothing is kept, and nothing panics.
pub(crate) fn note_attachment(spins: u32, conductor: bool) -> u64 {
    let name = ATTACHMENT_NAMES.get();
    ATTACHMENT_NAMES.set(name.wrapping_add(1));
    let _ = ATTACHMENTS.try_with(|attachments| {
        if let Ok(mut attachments) = attachments.try_borrow_mut() {
            attachments.push(Attachment {
                name,
                turns_found: crate::atomics::spins_taken(),
                runs_at: None,
                conductor,
            });
        }
    });
    crate::atomics::take_spins_before_yield(spins);
    name
}

/// The attachment `name` of this thread runs tasks at `place` of `shared`.
pub(crate) fn note_attached(name: u64, shared: &Arc<Shared>, place: usize) {
    // A thread that ends has no list left: an attachment made from a destructor at its end
    // runs no task anyone could wait in.
    let _ = ATTACHMENTS.try_with(|attachments| {
        if let Ok(mut attachments) = attachments.try_borrow_mut()
            && let Some(attachment) = attachments.iter_mut().find(|at| at.name == name)
        {
            attachment.runs_at = Some((Arc::clone(shared), place));
        }
    });
}

/// The attachment `name` of this thread leaves. The last one gives the thread back the turns
/// it found; one that leaves before a later one passes them to it, so that leaving changes
/// nothing for an attachment that stays. Called from a destructor: where the thread already
/// destroyed its list (an attachment dropped as the thread ends), there is nothing left to give
/// back, and nothing is done.
pub(crate) fn forget_attached(name: u64) {
    let gone = ATTACHMENTS
        .try_with(|attachments| {
            let mut attachments = attachments.try_borrow_mut().ok()?;
            let at = attachments.iter().position(|at| at.name == name)?;
            let gone = attachments.remove(at);
            match attachments.get_mut(at) {
                Some(later) => later.turns_found = gone.turns_found,
                None => crate::atomics::take_spins_before_yield(gone.turns_found),
            }
            Some(gone)
        })
        .ok()
        .flatten();
    // Its hold of the scheduler goes once the list is free again.
    drop(gone);
}

/// Refuses, at once, a wait or an attach of the calling thread when it runs a task —
/// `task.wait_inside_task` — or when it is a worker outside a task — `task.wait_on_worker`.
/// `asking` is the name of the attachment that waits, whose mark is not read: it is never
/// posed as it waits — a task it ran would hold it borrowed, and the mark is put back when a
/// task panics — so leaving it out spares one atomic read per wait, and changes no answer. One
/// read of the mark of a worker and one of the count of the tasks no place marks, then one
/// atomic read per other attachment of this thread that runs tasks — none for a thread
/// attached once.
pub(crate) fn refuse_wait(asking: Option<u64>) -> Result<(), TaskError> {
    match WORKER.try_with(Cell::get).unwrap_or(WorkerMark::None) {
        WorkerMark::InTasks => return Err(TaskError::WaitInsideTask),
        WorkerMark::OutsideTask => return Err(TaskError::WaitOnWorker),
        WorkerMark::None => {}
    }
    if UNMARKED.try_with(Cell::get).unwrap_or(0) > 0 {
        return Err(TaskError::WaitInsideTask);
    }
    let in_task = ATTACHMENTS
        .try_with(|attachments| {
            attachments.try_borrow().is_ok_and(|attachments| {
                attachments.iter().any(|at| {
                    Some(at.name) != asking
                        && at.runs_at.as_ref().is_some_and(|(shared, place)| {
                            shared.slots.get(*place).is_some_and(|slot| {
                                // Written by this thread only, around each task it runs.
                                slot.state.running.load(Ordering::Relaxed) != 0
                            })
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
