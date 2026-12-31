//! The version of the content of an import, published by its owner (§3.6, §3.13): one atomic
//! word, read once per image by the plan of the image.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Fixed (format): the value that says the producer of the import is gone (§3.6): the graph
/// reads the neutral texture of the layer in its place.
pub(crate) const LOST: u64 = u64::MAX;

/// The cells made since the start of the process: the number of the next one.
static CELLS_MADE: AtomicU64 = AtomicU64::new(0);

/// The content version of an import, shared between its owner, who publishes it, and the graph,
/// which reads it at each image. Equal versions, same content: a pass that keeps its output
/// and reads only unchanged content does not run again. Another version runs it again, with the
/// commands it kept: they name the import, not its content.
#[derive(Clone, Debug)]
pub struct VersionCell {
    word: Arc<AtomicU64>,
    /// Its number, drawn once from a counter of the process: the same for its clones, another for
    /// another cell, never reused.
    number: u64,
}

impl Default for VersionCell {
    fn default() -> Self {
        Self::new()
    }
}

impl VersionCell {
    /// A cell at version 0, of a number of its own.
    pub fn new() -> Self {
        Self {
            word: Arc::default(),
            number: CELLS_MADE.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Publishes `version`: the next image reads it. The value of a lost producer is kept for
    /// `mark_lost`: a version equal to it is published as the one before it.
    pub fn publish(&self, version: u64) {
        self.word.store(version.min(LOST - 1), Ordering::Release);
    }

    /// Says the producer of the import gone: the graph reads the neutral texture in its place
    /// until the contribution is withdrawn or the import replaced.
    pub fn mark_lost(&self) {
        self.word.store(LOST, Ordering::Release);
    }

    /// The identity of the cell, its number: the same for its clones, another for another cell,
    /// never reused, unlike an address. What the content of a contribution says of the cell it
    /// declares.
    pub(crate) fn identity(&self) -> u64 {
        self.number
    }

    /// The version published; `LOST` when the producer is gone.
    pub(crate) fn read(&self) -> u64 {
        self.word.load(Ordering::Acquire)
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
