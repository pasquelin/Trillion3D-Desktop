//! The probe itself, built only with the option `allocation-probe`: the windows around the
//! tasks, the counting allocator the program gave, and the tasks seen allocating. A file of its
//! own, named in `tools/hors-livre.tsv`, so that the check of the shipped builds tells it.

use core::cell::Cell;
use std::sync::{Mutex, OnceLock, PoisonError};

use t3dd_alloc::counting::{AllocationWindow, CountingAllocator};

use super::ProbedTask;

thread_local! {
    /// The bytes the windows closed on this thread spanned, from the first: a window
    /// takes off what the windows inside it spanned, their notes with them.
    static SPANNED: Cell<usize> = const { Cell::new(0) };
}

/// The window around one task: the count of the process when it opened, and what the
/// windows of this thread had spanned then.
pub(crate) struct TaskWindow {
    window: AllocationWindow,
    spanned_before: usize,
}

/// The counting allocator of the program, given once.
static ALLOCATOR: OnceLock<&'static CountingAllocator> = OnceLock::new();

/// The tasks seen allocating: written only when a task allocated, on that path of
/// diagnosis; read by the command.
static SEEN: Mutex<Vec<ProbedTask>> = Mutex::new(Vec::new());

/// Gives the probe the counting allocator the program installed
/// (`t3dd_alloc::install_counting_allocator!`). Whether it was the first: a second is
/// refused, the first stays.
pub fn install_allocation_probe(allocator: &'static CountingAllocator) -> bool {
    ALLOCATOR.set(allocator).is_ok()
}

/// The window around a task, when the probe counts.
#[inline]
pub(crate) fn open() -> Option<TaskWindow> {
    let allocator = ALLOCATOR.get().copied()?;
    Some(TaskWindow {
        spanned_before: SPANNED.get(),
        window: AllocationWindow::open(allocator),
    })
}

/// The window of the task `name` closed: when the count moved by more than the windows
/// inside it spanned, the task is named, with its own bytes.
#[inline]
pub(crate) fn close(window: Option<TaskWindow>, name: &'static str) {
    let Some(TaskWindow {
        window,
        spanned_before,
    }) = window
    else {
        return;
    };
    let inside = SPANNED.get().wrapping_sub(spanned_before);
    let own = window.allocated_bytes().saturating_sub(inside);
    if own > 0 {
        record(name, u64::try_from(own).unwrap_or(u64::MAX));
    }
    // All this window spanned, its note with it, is not the own of a window around it.
    SPANNED.set(spanned_before.wrapping_add(window.allocated_bytes()));
}

/// Runs `body`, whose allocations are the scheduler's and no task's (a zone of the
/// profiler): taken off every window open on this thread.
#[inline]
pub(crate) fn outside<T>(body: impl FnOnce() -> T) -> T {
    let Some(allocator) = ALLOCATOR.get().copied() else {
        return body();
    };
    let window = AllocationWindow::open(allocator);
    let made = body();
    SPANNED.set(SPANNED.get().wrapping_add(window.allocated_bytes()));
    made
}

/// Notes that `name` allocated `bytes`.
fn record(name: &'static str, bytes: u64) {
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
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
    (
        ALLOCATOR.get().is_some(),
        SEEN.lock().unwrap_or_else(PoisonError::into_inner).clone(),
    )
}
