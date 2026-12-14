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

    /// The identity of the cell: the same for its clones, another for another cell. What the
    /// content of a contribution says of the cell it declares.
    pub(crate) fn identity(&self) -> usize {
        Arc::as_ptr(&self.0).addr()
    }

    /// The version published; `LOST` when the producer is gone.
    pub(crate) fn read(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::{LOST, VersionCell};

    /// A version published is read as it was; the value of a lost producer is never published
    /// as a version, only by `mark_lost`. Fault seen failing: a version equal to the loss read as
    /// a producer gone.
    #[test]
    fn a_version_published_is_never_read_as_lost() {
        let cell = VersionCell::new();
        cell.publish(7);
        assert_eq!(cell.read(), 7);
        cell.publish(LOST);
        assert_ne!(cell.read(), LOST);
        cell.mark_lost();
        assert_eq!(cell.read(), LOST);
    }
}
