//! The reservoir of chunks of a device: every chunk reserved at the opening
//! (`gpu.tape.chunks` chunks of `gpu.tape.chunk_bytes`), the free ones in a queue without a
//! lock. A recorder takes a chunk with one pop and writes it alone; a tape thrown away gives
//! its chunks back, one push each. Nothing is made, grown or locked while an image records:
//! an empty reservoir refuses the chunk, and the recorder refuses its whole pass.
//!
//! The words of the chunks are one array of atomic words. A chunk is written by the one
//! recorder that took it, then read once its tape is finished: every access is relaxed, a
//! plain load or store on every machine; the queue of the free chunks orders a chunk given back
//! before its next taking, and the handing of a finished tape orders its writes before its
//! reading.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_collections::BoundedQueue;

use crate::model::error::GpuError;
use crate::retire::widen;
use crate::settings::tape::{TapeOptions, TapeSizes};

/// Fixed (format): the link word of a chunk that ends its tape.
pub(crate) const NO_LINK: u32 = 0;

/// The tapes of a device: its reservoir of chunks, which every tape it holds shares so that a
/// tape thrown away gives its chunks back, and the sizes its recorders check.
#[derive(Debug)]
pub(crate) struct Tapes {
    /// The reservoir.
    pub(crate) pool: Arc<ChunkPool>,
    /// The words of the largest block of pushed data.
    pub(crate) push_words: u32,
}

impl Tapes {
    /// The tapes of a device opened with `options`: the reservoir reserved now.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value of `options` outside its range.
    pub(crate) fn new(options: &TapeOptions) -> Result<Self, GpuError> {
        let sizes = options.sizes()?;
        Ok(Self {
            pool: Arc::new(ChunkPool::new(&sizes)),
            push_words: sizes.push_words,
        })
    }
}

/// The reservoir of chunks of a device.
pub(crate) struct ChunkPool {
    /// The words of every chunk, chunk after chunk.
    words: Box<[AtomicU32]>,
    /// The words of one chunk, its link word last.
    chunk_words: u32,
    free: BoundedQueue<u32>,
    /// The chunks refused for want of one, since the opening.
    refused: AtomicU64,
}

impl ChunkPool {
    /// The reservoir of `sizes`: every chunk free.
    pub(crate) fn new(sizes: &TapeSizes) -> Self {
        let chunks = widen(sizes.chunks);
        let free = BoundedQueue::new(NonZeroUsize::new(chunks).unwrap_or(NonZeroUsize::MIN));
        for chunk in 0..sizes.chunks {
            // The queue holds every chunk: none is refused.
            let _ = free.push(chunk);
        }
        Self {
            words: (0..chunks.saturating_mul(widen(sizes.chunk_words)))
                .map(|_| AtomicU32::new(0))
                .collect(),
            chunk_words: sizes.chunk_words,
            free,
            refused: AtomicU64::new(0),
        }
    }

    /// The words of one chunk, its link word included.
    pub(crate) fn chunk_words(&self) -> u32 {
        self.chunk_words
    }

    /// Its chunks.
    pub(crate) fn chunks(&self) -> u32 {
        u32::try_from(self.words.len() / widen(self.chunk_words).max(1)).unwrap_or(u32::MAX)
    }

    /// The chunks free now.
    pub(crate) fn free_chunks(&self) -> u32 {
        u32::try_from(self.free.len()).unwrap_or(u32::MAX)
    }

    /// The chunks refused for want of one since the opening.
    pub(crate) fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    /// Takes a free chunk, its link word cleared; `None` when the reservoir is empty, counted.
    pub(crate) fn take(&self) -> Option<u32> {
        let Some(chunk) = self.free.pop() else {
            self.refused.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        self.store(chunk, self.chunk_words - 1, NO_LINK);
        Some(chunk)
    }

    /// Gives `chunk` back.
    pub(crate) fn give(&self, chunk: u32) {
        // The queue holds every chunk: none is refused.
        let _ = self.free.push(chunk);
    }

    /// Gives back the chunks of the tape that starts at `first`, following their links.
    pub(crate) fn give_tape(&self, first: u32) {
        let mut chunk = Some(first);
        while let Some(held) = chunk {
            chunk = self.link(held);
            self.give(held);
        }
    }

    /// The index of the word `at` of `chunk` in the array.
    fn index(&self, chunk: u32, at: u32) -> usize {
        widen(chunk) * widen(self.chunk_words) + widen(at)
    }

    /// Writes `word` at `at` of `chunk`, a chunk the caller took.
    #[inline]
    pub(crate) fn store(&self, chunk: u32, at: u32, word: u32) {
        if let Some(cell) = self.words.get(self.index(chunk, at)) {
            // Relaxed: see the module.
            cell.store(word, Ordering::Relaxed);
        }
    }

    /// Links `chunk` to `next`.
    pub(crate) fn set_link(&self, chunk: u32, next: u32) {
        self.store(chunk, self.chunk_words - 1, next + 1);
    }

    /// The chunk `chunk` links to, if any.
    pub(crate) fn link(&self, chunk: u32) -> Option<u32> {
        self.words
            .get(self.index(chunk, self.chunk_words - 1))
            // Relaxed: see the module.
            .and_then(|cell| cell.load(Ordering::Relaxed).checked_sub(1))
    }

    /// The words of `chunk` from `from` to `to`, excluded.
    #[inline]
    pub(crate) fn words(&self, chunk: u32, from: u32, to: u32) -> &[AtomicU32] {
        self.words
            .get(self.index(chunk, from)..self.index(chunk, to))
            .unwrap_or(&[])
    }

    /// The word `at` of `chunk`.
    #[inline]
    pub(crate) fn load(&self, chunk: u32, at: u32) -> u32 {
        self.words
            .get(self.index(chunk, at))
            // Relaxed: see the module.
            .map_or(0, |cell| cell.load(Ordering::Relaxed))
    }
}

impl core::fmt::Debug for ChunkPool {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ChunkPool")
            .field("chunks", &self.chunks())
            .field("chunk_words", &self.chunk_words)
            .field("free", &self.free.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(chunks: u32) -> ChunkPool {
        ChunkPool::new(&TapeSizes {
            chunk_words: 8,
            chunks,
            push_words: 32,
        })
    }

    #[test]
    fn an_empty_reservoir_refuses_and_counts() {
        let pool = pool(2);
        let first = pool.take();
        let second = pool.take();
        assert!(first.is_some() && second.is_some());
        assert_eq!(pool.take(), None);
        assert_eq!(pool.refused(), 1);
        pool.set_link(first.unwrap_or(0), second.unwrap_or(0));
        pool.give_tape(first.unwrap_or(0));
        // Both chunks of the tape came back by its links.
        assert_eq!(pool.free_chunks(), 2);
        // A chunk taken again has its link cleared.
        let again = pool.take().unwrap_or(0);
        assert_eq!(pool.link(again), None);
    }
}
