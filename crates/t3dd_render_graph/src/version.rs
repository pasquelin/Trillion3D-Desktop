//! The version of the content of an import, published by its owner (§3.6, §3.13): one atomic
//! word, read once per image by the plan of the image.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Fixed (format): the value that says the producer of the import is gone (§3.6): the graph
/// reads the neutral texture of the layer in its place.
pub(crate) const LOST: u64 = u64::MAX;

/// The content version of an import, shared between its owner, who publishes it, and the graph,
/// which reads it at each image. Equal versions, same content: the passes that read only
/// unchanged content are not recorded again.
#[derive(Clone, Debug, Default)]
pub struct VersionCell(Arc<AtomicU64>);

impl VersionCell {
    /// A cell at version 0.
    pub fn new() -> Self {
        Self::default()
    }

    /// Publishes `version`: the next image reads it. The value of a lost producer is kept for
    /// `mark_lost`: a version equal to it is published as the one before it.
    pub fn publish(&self, version: u64) {
        self.0.store(version.min(LOST - 1), Ordering::Release);
    }

    /// Says the producer of the import gone: the graph reads the neutral texture in its place
    /// until the contribution is withdrawn or the import replaced.
    pub fn mark_lost(&self) {
        self.0.store(LOST, Ordering::Release);
    }

    /// The version published; `LOST` when the producer is gone.
    pub(crate) fn read(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }
}
