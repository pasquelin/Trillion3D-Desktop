//! The probe itself, built only with the option `allocation-probe`: the measure around the
//! tasks, which the program gave, and the tasks seen allocating. A file of its own, named in
//! `tools/hors-livre.tsv`, so that the check of the shipped builds tells it.

use core::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Mutex, OnceLock};

use t3dd_base::sync::MutexThroughPoison;

use super::ProbedTask;

/// Runs the work it is given, once, and answers the bytes the calling thread, and it alone,
/// asked of the heap meanwhile. A measure may run inside another, whose answer then holds its
/// bytes too.
pub type ThreadMeasure = fn(&mut dyn FnMut()) -> u64;

thread_local! {
    /// The bytes measured apart on this thread, inside the task it runs: those of the tasks run
    /// inside it, their notes with them, and those of the scheduler (`outside`).
    static APART: Cell<u64> = const { Cell::new(0) };
}

/// The measure of the program, given once.
static MEASURE: OnceLock<ThreadMeasure> = OnceLock::new();

/// The tasks seen allocating: written only when a task allocated, on that path of
/// diagnosis; read by the command.
static SEEN: Mutex<Vec<ProbedTask>> = Mutex::new(Vec::new());

/// Gives the probe the measure of the program: `allocation_counter::measure`, whose
/// `bytes_total` it answers. Whether it was the first: a second is refused, the first stays.
///
/// The measure must run the work it is given: a task it does not run panics. That of
/// `allocation-counter` nests less than 64 deep on a thread: a task run inside another adds one.
pub fn install_allocation_probe(measure: ThreadMeasure) -> bool {
    MEASURE.set(measure).is_ok()
}

/// Runs `body`, the task `name`, inside the measure of this thread, when the probe counts: a
/// task that asked for more than what was measured apart inside it is named, with its own
/// bytes. A panic of `body` goes on once the task is counted.
#[inline]
pub(crate) fn probed<T>(name: &'static str, body: impl FnOnce() -> T) -> T {
    let Some(measure) = MEASURE.get().copied() else {
        return body();
    };
    let apart_before = APART.replace(0);
    let (asked, made) = measured(measure, body);
    let own = asked.saturating_sub(APART.get());
    let noted = if own > 0 {
        measured(measure, || record(name, own)).0
    } else {
        0
    };
    // All this task asked for, its note with it, is not the own of a task around it.
    APART.set(apart_before.saturating_add(asked).saturating_add(noted));
    made.unwrap_or_else(|panic| resume_unwind(panic))
}

/// Runs `body`, whose allocations are the scheduler's and no task's (a zone of the
/// profiler): taken off the task this thread runs.
#[inline]
pub(crate) fn outside<T>(body: impl FnOnce() -> T) -> T {
    let Some(measure) = MEASURE.get().copied() else {
        return body();
    };
    let (asked, made) = measured(measure, body);
    APART.set(APART.get().saturating_add(asked));
    made.unwrap_or_else(|panic| resume_unwind(panic))
}

/// The bytes `measure` saw this thread ask for while `body` ran, and what `body` made. Its
/// panic is caught inside the measure, which always ends.
fn measured<T>(measure: ThreadMeasure, body: impl FnOnce() -> T) -> (u64, std::thread::Result<T>) {
    let mut body = Some(body);
    let mut made = None;
    let asked = measure(&mut || {
        if let Some(body) = body.take() {
            made = Some(catch_unwind(AssertUnwindSafe(body)));
        }
    });
    let Some(made) = made else {
        panic!("the measure given to the probe of allocation did not run the task");
    };
    (asked, made)
}

/// Notes that `name` allocated `bytes`.
fn record(name: &'static str, bytes: u64) {
    let mut seen = SEEN.locked();
    match seen.iter_mut().find(|entry| entry.task == name) {
        Some(entry) => {
            entry.runs = entry.runs.saturating_add(1);
            entry.bytes = entry.bytes.saturating_add(bytes);
        }
        None => seen.push(ProbedTask {
            task: name.to_owned(),
            runs: 1,
            bytes,
        }),
    }
}

/// Whether the probe counts, and the tasks seen.
pub(crate) fn seen() -> (bool, Vec<ProbedTask>) {
    (MEASURE.get().is_some(), SEEN.locked().clone())
}

#[cfg(test)]
mod tests {
    use t3dd_base::NanoDuration;

    use super::*;
    use crate::fixed::{TaskKind, TaskPayload};
    use crate::participant::{AttachedRole, SchedulerConfig, TaskContext, TaskError};
    use crate::queue::Band;
    use crate::test_support::threadless_on_one_core;
    use crate::threads::CoreOccupancy;

    thread_local! {
        /// The measures open on this thread.
        static OPEN: Cell<u32> = const { Cell::new(0) };
    }

    /// A measure that must end, as that of `allocation-counter` must: a panic that crossed it
    /// would leave it open on the thread. It answers the bytes of one allocation.
    fn counted(work: &mut dyn FnMut()) -> u64 {
        OPEN.set(OPEN.get() + 1);
        work();
        OPEN.set(OPEN.get() - 1);
        1
    }

    fn panics(_: &TaskContext<'_>, _: TaskPayload) {
        panic!("the task of the test panics")
    }

    static PANICS: TaskKind = TaskKind {
        name: "test.posted_panics",
        run: panics,
    };

    /// A task posted out of a graph lets its panic through to the thread that runs it: the measure
    /// ends all the same, and the task is named with its bytes.
    #[test]
    fn a_panic_never_crosses_the_measure() -> Result<(), TaskError> {
        assert!(install_allocation_probe(counted));
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        let role = AttachedRole::Participant("test");
        let mut me = scheduler.attach_current_thread(role, CoreOccupancy::Sleeping)?;
        scheduler.spawn_fixed(&PANICS, TaskPayload::default(), Band::Frame)?;
        let pumped = catch_unwind(AssertUnwindSafe(|| me.pump(NanoDuration(u64::MAX))));
        assert!(pumped.is_err(), "the panic of the task is lost");
        assert_eq!(OPEN.get(), 0, "the panic left a measure open");
        let named = seen().1.into_iter().find(|task| task.task == PANICS.name);
        assert!(named.is_some_and(|task| (task.runs, task.bytes) == (1, 1)));
        Ok(())
    }
}
