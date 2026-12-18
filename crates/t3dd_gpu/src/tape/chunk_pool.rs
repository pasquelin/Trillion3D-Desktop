//! The reservoir of chunks of a device: the chunks of the opening (`gpu.tape.chunks` chunks of
//! `gpu.tape.chunk_bytes`) make its first segment, the free ones wait in a queue without a
//! lock. A recorder takes a chunk with one pop and writes it alone; a tape thrown away gives
//! its chunks back, one push each. Nothing is made, grown or locked while an image records: an
//! empty reservoir refuses the chunk, and the recorder refuses its whole pass.
//!
//! **Growth by segments set once** (§3.10). At the service point after a refusal, one segment
//! of as many chunks as the first is set in a place reserved at the opening, and its chunks
//! pushed into the queue, which is reserved at its bound of growth: no live chunk moves, the
//! queue never changes. At most `gpu.tape.max_growth_factor` segments; past them, the refusal
//! stays said. A segment set stays until the device closes. The number of a chunk says its
//! segment (the number ÷ the chunks of a segment) and its place in it (the rest).
//!
//! The words of a chunk are atomic words. A chunk is written by the one recorder that took it,
//! then read once its tape is finished: every access is relaxed, a plain load or store on every
//! machine; the queue of the free chunks orders a chunk given back before its next taking, and
//! the handing of a finished tape orders its writes before its reading. A segment is set before
//! its chunks enter the queue, and the queue orders the entry of a chunk before its taking: a
//! taking always finds its segment set.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, OnceLock};

use t3dd_collections::BoundedQueue;

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::retire::widen;
use crate::settings::tape::{TapeOptions, TapeSizes};
use crate::tape::kept::{KeptParts, KeptRetreat};

/// Fixed (format): the link word of a chunk that ends its tape.
pub(crate) const NO_LINK: u32 = 0;

/// The tapes of a device: its reservoir of chunks, which every tape it holds shares so that a
/// tape thrown away gives its chunks back, the sizes its recorders check, and the queue of its
/// kept forms in retreat, which every kept form shares.
#[derive(Debug)]
pub(crate) struct Tapes {
    /// The reservoir.
    pub(crate) pool: Arc<ChunkPool>,
    /// The words of the largest block of pushed data.
    pub(crate) push_words: u32,
    /// The kept forms in retreat.
    pub(crate) retreat: Arc<KeptRetreat>,
    /// `gpu.kept.service_budget_us`: the time a service point takes to make kept forms.
    pub(crate) kept_service_budget: Duration,
    /// `gpu.validate.declared_per_pass` while `gpu.validate.declared_accesses` is on: the most
    /// buffers and textures a pass declares, its recording refused past them. `None`: unbounded
    /// but by the words of a command.
    pub(crate) declared_per_pass: Option<u32>,
}

impl Tapes {
    /// The tapes of a device opened with `options` for `images_in_flight` images in flight:
    /// the reservoir and the queue of the forms in retreat reserved now, once every value is
    /// checked.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value of `options` outside its range: nothing is
    /// reserved.
    pub(crate) fn new(options: &TapeOptions, images_in_flight: u32) -> Result<Self, GpuError> {
        let sizes = options.sizes()?;
        let kept_tapes = options.kept_tapes()?;
        let kept_service_budget =
            Duration::from_micros(u64::from(options.kept_service_budget_us()?));
        Ok(Self {
            pool: Arc::new(ChunkPool::new(&sizes, kept_tapes)),
            push_words: sizes.push_words,
            retreat: Arc::new(KeptRetreat::new(kept_tapes, images_in_flight)),
            kept_service_budget,
            declared_per_pass: None,
        })
    }
}

/// The words of a segment of `chunks` chunks of `chunk_words` words, then the generation of
/// read back of each of its chunks, all zero.
fn segment_words(chunks: u32, chunk_words: u32) -> Box<[AtomicU32]> {
    (0..widen(chunks)
        .saturating_mul(widen(chunk_words))
        .saturating_add(widen(chunks)))
        .map(|_| AtomicU32::new(0))
        .collect()
}

/// The reservoir of chunks of a device.
pub(crate) struct ChunkPool {
    /// The words of the segment of the opening, chunk after chunk.
    first: Box<[AtomicU32]>,
    /// The places of the segments a service point grows, each set once.
    grown: Box<[OnceLock<Box<[AtomicU32]>>]>,
    /// The words of one chunk, its link word last.
    chunk_words: u32,
    /// The chunks of a segment.
    segment_chunks: u32,
    free: BoundedQueue<u32>,
    /// The chunks refused for want of one, since the opening.
    refused: AtomicU64,
    /// The refusals the last growth saw: the service point grows only past them.
    refused_seen: AtomicU64,
    /// The segments set, the one of the opening included.
    segments: AtomicU32,
    /// The table of the parts of the kept tapes, reserved with the reservoir: a kept tape
    /// already holds the reservoir, so it reaches its part without anything more.
    pub(crate) kept: KeptParts,
}

impl ChunkPool {
    /// The reservoir of `sizes`: every chunk of the first segment free, the queue and the
    /// places of the growth reserved; and the table of `kept_tapes` parts of kept tapes.
    pub(crate) fn new(sizes: &TapeSizes, kept_tapes: u32) -> Self {
        let bound = widen(sizes.chunks).saturating_mul(widen(sizes.growth_factor.max(1)));
        let free = BoundedQueue::new(NonZeroUsize::new(bound).unwrap_or(NonZeroUsize::MIN));
        for chunk in 0..sizes.chunks {
            // The queue holds every chunk: none is refused.
            let _ = free.push(chunk);
        }
        Self {
            first: segment_words(sizes.chunks, sizes.chunk_words),
            grown: (1..sizes.growth_factor.max(1))
                .map(|_| OnceLock::new())
                .collect(),
            chunk_words: sizes.chunk_words,
            segment_chunks: sizes.chunks.max(1),
            free,
            refused: AtomicU64::new(0),
            refused_seen: AtomicU64::new(0),
            segments: AtomicU32::new(1),
            kept: KeptParts::new(kept_tapes),
        }
    }

    /// The words of one chunk, its link word included.
    pub(crate) fn chunk_words(&self) -> u32 {
        self.chunk_words
    }

    /// Its chunks, those of every segment set.
    pub(crate) fn chunks(&self) -> u32 {
        // Relaxed: a count read alone.
        self.segments
            .load(Ordering::Relaxed)
            .saturating_mul(self.segment_chunks)
    }

    /// The segments grown since the opening.
    pub(crate) fn grown(&self) -> u32 {
        // Relaxed: a count read alone.
        self.segments.load(Ordering::Relaxed).saturating_sub(1)
    }

    /// The chunks free now.
    pub(crate) fn free_chunks(&self) -> u32 {
        t3dd_base::saturated_u32(self.free.len())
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

    /// Gives back the chunks of the tape that starts at `first`, following their links: the
    /// routine of the drop of a tape or a recorder, and of whoever ends the last hold on a part
    /// of the kept table.
    pub(crate) fn give_tape(&self, first: u32) {
        let mut chunk = Some(first);
        while let Some(held) = chunk {
            chunk = self.link(held);
            self.give(held);
        }
    }

    /// Sets one segment more when chunks were refused since the last growth, and pushes its
    /// chunks: at the service point only, by one thread. `true` when it grew; `false` with
    /// nothing refused, and at the bound of growth, where the refusal stays said.
    pub(crate) fn grow(&self) -> bool {
        let refused = self.refused.load(Ordering::Relaxed);
        if self.refused_seen.swap(refused, Ordering::Relaxed) == refused {
            return false;
        }
        // Relaxed: one thread grows; the queue orders the chunks after their segment.
        let set = self.segments.load(Ordering::Relaxed);
        let Some(place) = self.grown.get(widen(set).saturating_sub(1)) else {
            return false;
        };
        if place
            .set(segment_words(self.segment_chunks, self.chunk_words))
            .is_err()
        {
            return false;
        }
        self.segments.store(set + 1, Ordering::Relaxed);
        let start = set.saturating_mul(self.segment_chunks);
        for chunk in start..start.saturating_add(self.segment_chunks) {
            // The queue is reserved at the bound of growth: none is refused.
            let _ = self.free.push(chunk);
        }
        true
    }

    /// The words of `chunk`, its link word last: one division, and for a grown segment one
    /// acquire load of its place. Empty for a chunk the reservoir has not.
    #[inline]
    pub(crate) fn chunk(&self, chunk: u32) -> &[AtomicU32] {
        let (words, at) = self.segment_of(chunk);
        let start = widen(at) * widen(self.chunk_words);
        words
            .and_then(|words| words.get(start..start + widen(self.chunk_words)))
            .unwrap_or(&[])
    }

    /// The words of the segment of `chunk`, when it is set, and the place of the chunk in it.
    #[inline]
    fn segment_of(&self, chunk: u32) -> (Option<&[AtomicU32]>, u32) {
        let segment = chunk / self.segment_chunks;
        let at = chunk % self.segment_chunks;
        let words = if segment == 0 {
            Some(&*self.first)
        } else {
            self.grown
                .get(widen(segment) - 1)
                .and_then(OnceLock::get)
                .map(|words| &**words)
        };
        (words, at)
    }

    /// The generation of read back of `chunk`, the first chunk of a tape that reads back: the
    /// end of such a tape raises it before its chunks are given back. Set with its segment,
    /// after the words of its chunks.
    fn generation_cell(&self, chunk: u32) -> Option<&AtomicU32> {
        let (words, at) = self.segment_of(chunk);
        let place = widen(self.segment_chunks) * widen(self.chunk_words) + widen(at);
        words.and_then(|words| words.get(place))
    }

    /// The generation of read back of `chunk` now; 0 for a chunk the reservoir has not.
    pub(crate) fn generation(&self, chunk: u32) -> u32 {
        // Acquire: a generation raised (release) shows every encoding of its tape before it.
        self.generation_cell(chunk)
            .map_or(0, |cell| cell.load(Ordering::Acquire))
    }

    /// Raises the generation of read back of `chunk`, the first chunk of a tape that reads back
    /// and ends: before its chunks are given back. One atomic addition.
    pub(crate) fn raise_generation(&self, chunk: u32) {
        if let Some(cell) = self.generation_cell(chunk) {
            // Release: a reading of the ticket that sees it raised sees the encodings before.
            cell.fetch_add(1, Ordering::Release);
        }
    }

    /// Writes `word` at `at` of `chunk`, a chunk the caller took.
    #[inline]
    pub(crate) fn store(&self, chunk: u32, at: u32, word: u32) {
        if let Some(cell) = self.chunk(chunk).get(widen(at)) {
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
        self.chunk(chunk)
            .get(widen(self.chunk_words - 1))
            // Relaxed: see the module.
            .and_then(|cell| cell.load(Ordering::Relaxed).checked_sub(1))
    }
}

impl GpuDevice {
    /// The work of the service point on the reservoir of chunks of its tapes: one segment more
    /// when a recorder found it empty since the last one, counted (`TapeChunks::grown`), up to
    /// `gpu.tape.max_growth_factor` segments. Off the frame; `true` when it grew.
    pub fn serve_tapes(&self) -> bool {
        self.tapes.pool.grow()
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

    fn pool(chunks: u32, growth_factor: u32) -> ChunkPool {
        ChunkPool::new(
            &TapeSizes {
                chunk_words: 8,
                chunks,
                growth_factor,
                push_words: 32,
            },
            0,
        )
    }

    #[test]
    fn an_empty_reservoir_refuses_and_counts() {
        let pool = pool(2, 1);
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

    #[test]
    fn the_reservoir_grows_no_further_than_its_factor() {
        let pool = pool(2, 2);
        // Nothing refused: nothing grows.
        assert!(!pool.grow());
        let held = [pool.take(), pool.take()];
        assert!(held.iter().all(Option::is_some));
        assert_eq!(pool.take(), None);
        // One growth: a second segment, its chunks free.
        assert!(pool.grow());
        assert_eq!((pool.chunks(), pool.grown(), pool.free_chunks()), (4, 1, 2));
        assert!(pool.take().is_some() && pool.take().is_some());
        assert_eq!(pool.take(), None);
        // At the bound: refused again, no segment more, the refusal still counted.
        assert!(!pool.grow());
        assert_eq!((pool.chunks(), pool.grown()), (4, 1));
        assert_eq!(pool.take(), None);
        assert_eq!(pool.refused(), 3);
    }

    /// Options of a reservoir of `chunks` chunks of the smallest size, growing at most `factor`
    /// times, under a ceiling of `ceiling` bytes set by hand.
    fn ceiled(chunks: u32, factor: u32, ceiling: u64) -> TapeOptions {
        let mut options = TapeOptions::default();
        options.tape.chunk_bytes = crate::settings::tape::CHUNK_BYTES_LOWEST;
        options.tape.chunks = chunks;
        options.tape.max_growth_factor = factor;
        options.tape.reservoir_max_bytes = ceiling;
        options
    }

    #[test]
    fn the_reservoir_grows_no_further_than_its_share() {
        // Segments of 16 chunks of 4 KiB, 64 KiB; a ceiling of two segments, a factor of four.
        let segment = 16 * u64::from(crate::settings::tape::CHUNK_BYTES_LOWEST);
        let tapes = Tapes::new(&ceiled(16, 4, 2 * segment), 1)
            .unwrap_or_else(|error| panic!("the reservoir is made: {error}"));
        let pool = &tapes.pool;
        let empty = || {
            let held: Vec<_> = (0..pool.free_chunks()).map(|_| pool.take()).collect();
            assert_eq!(pool.take(), None);
            held
        };
        let _first = empty();
        assert!(pool.grow(), "a growth under the ceiling");
        let _second = empty();
        // The ceiling reached before the factor: refused again, no segment more.
        assert!(!pool.grow());
        assert_eq!((pool.chunks(), pool.grown()), (32, 1));
    }

    #[test]
    fn a_reservoir_over_its_share_is_refused_before_it_is_made() {
        // The chunks of the defaults under a ceiling of 64 KiB set by hand.
        let options = ceiled(
            TapeOptions::default().tape.chunks,
            1,
            crate::settings::tape::RESERVOIR_BYTES_LOWEST,
        );
        let counted = t3dd_base::test_support::allocations_of!(|| {
            assert!(matches!(
                Tapes::new(&options, 1),
                Err(GpuError::ReservoirPastItsCeiling { .. })
            ));
        });
        assert_eq!(counted, 0, "refused before any chunk is reserved");
    }

    #[test]
    fn a_value_out_of_range_is_refused_before_the_reservoir_is_made() {
        let mut options = TapeOptions::default();
        options.kept.service_budget_us = 0;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            assert!(matches!(
                Tapes::new(&options, 1),
                Err(GpuError::SettingOutOfRange { .. })
            ));
        });
        assert_eq!(counted, 0, "refused before any chunk is reserved");
    }
}
