//! The end of a tree held under Windows: its job object.

use process_wrap::std::JobObjectHandle;

use crate::job::TREE_STOPPED_EXIT_CODE;

/// Ends the whole job of a [`crate::TreeHeld`].
pub struct TreeEnder {
    job: Option<JobObjectHandle>,
}

impl TreeEnder {
    /// What ends the job `job`; nothing when the tree gave its job back.
    pub(crate) fn of(job: Option<JobObjectHandle>) -> Self {
        Self { job }
    }

    /// Ends every process of the job at once, those whose parent ended included. Whether the
    /// system took the end; a refusal stops nothing more: the job closing ends its processes.
    pub fn end_all(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.terminate(TREE_STOPPED_EXIT_CODE).is_ok())
    }
}
