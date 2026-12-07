//! A value per participant (§3.18): one cell, alone on its line, for each participant that
//! may ever exist (`task.max_participants`, `task.attached_participants_max` and the places
//! kept), made at creation; workers added at run time stay under that count, so it never
//! grows. A task writes its own participant's cell, never contended; a later node, with `&mut`,
//! reduces.
//!
//! **Only exact reductions**: sums, minimums, maximums of integers; and, or, exclusive or of
//! bits; counts; the minimum of a pair (value, block rank). The cell a value lands in
//! depends on who stole what: a float added here, a list whose order counts, gives a result
//! that changes with the number of workers. Those go into an output ranged by block
//! (`BlockOutput`, lot L3).

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::CacheAligned;

use crate::participant::{Scheduler, TaskContext};

/// A value per participant, for exact integer reductions only (see the module).
pub struct WorkerLocal<T> {
    cells: Box<[CacheAligned<AtomicRefCell<T>>]>,
}

impl<T: Send> WorkerLocal<T> {
    /// A cell per possible participant of `scheduler`, each made by `make`. Off the frame:
    /// it allocates.
    pub fn new(scheduler: &Scheduler, mut make: impl FnMut() -> T) -> Self {
        Self {
            cells: (0..scheduler.participant_slots())
                .map(|_| CacheAligned(AtomicRefCell::new(make())))
                .collect(),
        }
    }

    /// Runs `f` on the cell of the participant that runs the task of `ctx`: its own cell,
    /// never contended. `None` when the context belongs to no cell (another scheduler), or
    /// when the cell is borrowed (a reentrant call from within `f`).
    #[inline]
    pub fn with_mut<R>(&self, ctx: &TaskContext<'_>, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let cell = self.cells.get(ctx.participant().0)?;
        let mut value = cell.try_borrow_mut().ok()?;
        Some(f(&mut value))
    }

    /// Every cell, for the reduction, with exclusive access.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.cells.iter_mut().map(|cell| cell.0.get_mut())
    }

    /// The cells: one per possible participant.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether there is no cell (a scheduler without participant slots).
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}
