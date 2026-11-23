//! What a task receives (§3.16, §4): the arena of its participant lent for the time it runs,
//! its participant, its band, its rank and version when it is a node of a graph, whether it
//! was cancelled, whether it should give the hand back; and the way to post more work as a
//! participant.

use core::sync::atomic::Ordering;

use t3dd_alloc::TaskScratch;
use t3dd_base::{NanoDuration, Nanos};

use super::post::{Placed, Poster, post};
use super::worker::run_pooled;
use super::{ParticipantIndex, Shared, TaskError};
use crate::fixed::{PooledTask, TaskKind, TaskPayload, TaskTraits};
use crate::queue::Band;

/// The rank of a node in the order of its graph, stable while its spec does not change
/// (§3.7); 0 for a task that is not a node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, Default)]
pub struct NodeRank(pub u32);

/// What a task receives while it runs.
pub struct TaskContext<'t> {
    pub(crate) shared: &'t Shared,
    pub(crate) participant: usize,
    pub(crate) band: Band,
    pub(crate) scratch: &'t TaskScratch<'t>,
    /// The slot of the reserve, for a task of the reserve.
    pub(crate) pooled: Option<u32>,
    /// When it started, for a task of a band of service (its step budget).
    pub(crate) started: Option<Nanos>,
    pub(crate) node_rank: NodeRank,
    pub(crate) version: u64,
}

impl<'t> TaskContext<'t> {
    /// The arena of the participant, lent for the time the task runs (`core.md` §6.1,
    /// level (a)): what is allocated there cannot outlive the task.
    #[inline]
    pub fn scratch(&self) -> &TaskScratch<'t> {
        self.scratch
    }

    /// The participant that runs the task.
    #[inline]
    pub fn participant(&self) -> ParticipantIndex {
        ParticipantIndex(self.participant)
    }

    /// The band the task runs in.
    #[inline]
    pub fn band(&self) -> Band {
        self.band
    }

    /// The rank of the node, for a node of a graph.
    #[inline]
    pub fn node_rank(&self) -> NodeRank {
        self.node_rank
    }

    /// The version of the step: its base plus the rank of the node (§3.7).
    #[inline]
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Whether the task was cancelled by its handle: one relaxed read; a task reads it
    /// between two steps of its work.
    #[inline]
    pub fn is_cancelled(&self) -> bool {
        self.pooled
            .is_some_and(|slot| self.shared.pool.is_cancelled(slot))
    }

    /// Whether the task should give the hand back: the budget of its step spent (a task of
    /// a band of service; the budget is `task.background_step_budget_fraction` of the
    /// period of the image), or a higher band has work. One read of the clock and one of
    /// the masks.
    #[inline]
    pub fn should_yield(&self) -> bool {
        if !self.band.is_frame() && self.shared.frame_queued() {
            return true;
        }
        self.started.is_some_and(|started| {
            let budget = NanoDuration(self.shared.tunables.step_budget_ns.load(Ordering::Relaxed));
            self.shared.clock.now().saturating_since(started) > budget
        })
    }

    /// Posts a task of fixed payload as this participant (§3.6): a task of a frame band goes
    /// to its own queue, then to the global one, and runs here at once when both are full;
    /// a task of a band of service goes to the global shelf of its band.
    ///
    /// # Errors
    ///
    /// `task.pool_full`; `task.queue_full` for a task of a band of service whose global
    /// shelf is full.
    pub fn spawn_fixed(
        &self,
        kind: &'static TaskKind,
        payload: TaskPayload,
        band: Band,
    ) -> Result<(), TaskError> {
        let placed = post(
            self.shared,
            PooledTask::Fixed { kind, payload },
            band,
            TaskTraits::default(),
            Poster::Participant(self.participant),
        )?;
        if let Placed::RunNow(posted) = placed {
            run_pooled(
                self.shared,
                self.participant,
                band,
                self.scratch,
                posted.slot,
            );
        }
        Ok(())
    }
}
