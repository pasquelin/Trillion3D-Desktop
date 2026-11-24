//! What a cooperative wait waits for (§3.10, amendment 12 point 1): a boxed task of the
//! reserve, or a run of a graph. One wait serves both — the loop of the attached thread runs
//! work, spins, then parks — and asks only two things of what it waits for: whether it ended,
//! and to be told when it does, one waiter at a time.

use crate::fixed::{Posted, WaitFor};
use crate::graph::{RunTicket, run_done, wait_for_run};
use crate::participant::Shared;

/// What a wait waits for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Awaited {
    /// A task of the reserve.
    Task(Posted),
    /// A run of a graph.
    Run(RunTicket),
}

impl Awaited {
    /// Whether it ended.
    #[inline]
    pub(crate) fn finished(self, shared: &Shared) -> bool {
        match self {
            Self::Task(posted) => shared.pool.is_finished(posted),
            Self::Run(ticket) => run_done(shared, ticket).is_some(),
        }
    }

    /// Registers participant `place` as the one its end wakes.
    pub(crate) fn register(self, shared: &Shared, place: usize) -> WaitFor {
        match self {
            Self::Task(posted) => shared.pool.wait_for(posted, place),
            Self::Run(ticket) => wait_for_run(shared, ticket, place),
        }
    }
}
