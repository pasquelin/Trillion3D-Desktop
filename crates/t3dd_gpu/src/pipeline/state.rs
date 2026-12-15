//! The table of the pipelines of a device (`docs/design/gpu.md` §3.14, amendment 67 lines 3 and
//! 7): per pipeline one word (its generation and its state, `Pending`, `Ready` or `Failed`) that
//! a recording and an encoding read in one acquire load, its native slot once ready, and, off the
//! image, what the commands and the graph of rendering read of it (its reads, its shape of
//! targets, its fallbacks, its error, its times). The counters of C-3; the watchers of the ends
//! of the creations.
//!
//! **A pipeline is kept** until its owner gives it back (no eviction by a timer, SHD-F9); this lot
//! writes no giving back (none in the design of this lot): a slot is taken once, its generation
//! never moves, and a handle never names another pipeline.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use t3dd_alloc::{MemoryAccount, ZeroedRefused, zeroed_atomics_u64};
use t3dd_base::{NanoDuration, RawHandle};
use t3dd_collections::{BoundedQueue, NameId, RankStock};
use t3dd_frame::conductor::WakeHandle;
use t3dd_journal::journal;

use crate::backend::objects::NativeSlot;
use crate::model::error::GpuError;
use crate::model::handles::PipelineId;
use crate::module::GPU_CHANNEL;
use crate::pipeline::desc::{PipelineFallbacks, PipelineReads, PipelineSort, TargetShape};
use crate::retire::widen;

/// What a pipeline is now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PipelineState {
    /// Its creation runs, or waits for a worker.
    Pending,
    /// Its native object is made: it may be recorded.
    Ready,
    /// Its creation failed, never fatal: why.
    Failed {
        /// Why.
        error: GpuError,
    },
}

/// Fixed (format): a creation that runs or waits; 0 is the state of a slot never taken.
const PENDING: u64 = 1;
/// Fixed (format): a native object made.
const READY: u64 = 2;
/// Fixed (format): a creation that failed.
const FAILED: u64 = 3;
/// Fixed (format): where the state lies in the word of a slot, above its generation.
const STATE_SHIFT: u32 = u32::BITS;

/// The word of a slot of `generation` in `state`: the generation less one, so that a word at
/// zero is a free slot of generation 1.
fn word_of(generation: NonZeroU32, state: u64) -> u64 {
    u64::from(generation.get() - 1) | state << STATE_SHIFT
}

/// The state in `word`.
#[inline]
const fn state_of(word: u64) -> u64 {
    word >> STATE_SHIFT
}

/// The state a slot taken in `state` says, its error read of `error` when it failed: a slot whose
/// word is not written yet is pending.
fn state_from(state: u64, error: impl FnOnce() -> Option<GpuError>) -> PipelineState {
    match state {
        READY => PipelineState::Ready,
        FAILED => PipelineState::Failed {
            error: error().unwrap_or(GpuError::StaleHandle { object: "pipeline" }),
        },
        _ => PipelineState::Pending,
    }
}

/// The generation in `word`.
fn generation_of(word: u64) -> u32 {
    u32::try_from(word & u64::from(u32::MAX))
        .unwrap_or(u32::MAX)
        .wrapping_add(1)
}

/// What the commands and the graph of rendering read of a pipeline, written at its request and at
/// its end, never in an image.
#[derive(Clone, Debug)]
pub(crate) struct PipelineEntry {
    /// Its name, for the tools.
    pub(crate) name: NameId,
    /// Its sort.
    pub(crate) sort: PipelineSort,
    /// The targets it writes.
    pub(crate) targets: TargetShape,
    /// What it reads of the indices of resources.
    pub(crate) reads: PipelineReads,
    /// Its fallbacks.
    pub(crate) fallbacks: PipelineFallbacks,
    /// Its account.
    pub(crate) account: MemoryAccount,
    /// Whether it was asked after the end of the loading (C-3).
    pub(crate) after_load: bool,
    /// How long its creation took on its worker, once it ended.
    pub(crate) took: Option<NanoDuration>,
    /// The bytes of memory its native object holds, when the API says it.
    pub(crate) bytes: Option<u64>,
    /// Why it failed, once it did.
    pub(crate) error: Option<GpuError>,
}

/// The counters of the pipelines of a device (C-3).
#[derive(Debug, Default)]
pub(crate) struct PipelineCounts {
    /// The pipelines asked since the opening.
    pub(crate) asked: AtomicU64,
    /// Those made.
    pub(crate) ready: AtomicU64,
    /// Those whose creation failed.
    pub(crate) failed: AtomicU64,
    /// Those asked after the end of the loading.
    pub(crate) after_load: AtomicU64,
}

/// What the counters say now, as `gpu.pipeline.status` reads them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PipelineCountsReading {
    /// The pipelines asked since the opening.
    pub asked: u64,
    /// Those made.
    pub ready: u64,
    /// Those whose creation runs or waits now.
    pub pending: u64,
    /// Those whose creation failed.
    pub failed: u64,
    /// Those asked after the end of the loading (C-3: zero in a game that prepared its
    /// pipelines).
    pub after_load: u64,
}

/// The table of the pipelines of a device.
pub(crate) struct PipelineTable {
    /// Per slot: its generation less one and its state. Made at zero by the allocator.
    words: Box<[AtomicU64]>,
    /// Per slot: the rank and the generation of its native slot, written before its word says
    /// it is ready. Made at zero by the allocator.
    natives: Box<[AtomicU64]>,
    /// The device of the native slots.
    device: AtomicU32,
    /// Which slots are free.
    ranks: RankStock,
    /// What the commands read, written at a request and at an end, never in an image.
    entries: Mutex<Vec<Option<PipelineEntry>>>,
    /// The counters of C-3.
    pub(crate) counts: PipelineCounts,
    /// Whether the host said the loading ended (`mark_loading_done`).
    pub(crate) loading_done: AtomicBool,
}

/// Fixed (structure): the slot no creation takes, which every request a full table refuses
/// names: its state reads `Failed` with `gpu.table_full`, so that `create_pipeline` always gives a
/// handle, as its contract says, and never one of another pipeline.
const FULL_TABLE_SLOT: u32 = 0;

impl PipelineTable {
    /// The table of `capacity` pipelines (`gpu.objects.max_pipelines`): its arrays of one slot
    /// more asked of the allocator at zero, the first slot kept for the refusals of a full table,
    /// so that `capacity` pipelines are held.
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses an array.
    pub(crate) fn new(capacity: u32) -> Result<Self, GpuError> {
        let capacity = capacity.saturating_add(1);
        let slots = widen(capacity);
        let refused = |refused: ZeroedRefused| GpuError::ProcessorMemoryRefused {
            what: "the table of the pipelines",
            bytes: refused.bytes,
        };
        let table = Self {
            words: zeroed_atomics_u64(slots).map_err(refused)?,
            natives: zeroed_atomics_u64(slots).map_err(refused)?,
            device: AtomicU32::new(0),
            ranks: RankStock::new(capacity).map_err(refused)?,
            entries: Mutex::new(Vec::new()),
            counts: PipelineCounts::default(),
            loading_done: AtomicBool::new(false),
        };
        // The first rank of a fresh stock is 0: kept, failed for good, never given back.
        if let Some(full) = table.ranks.take() {
            let generation = NonZeroU32::MIN;
            if let Some(word) = table.words.get(widen(full)) {
                word.store(word_of(generation, FAILED), Ordering::Release);
            }
        }
        Ok(table)
    }

    fn entries(&self) -> MutexGuard<'_, Vec<Option<PipelineEntry>>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a free slot for a pipeline asked now, written `Pending` with `entry`: its handle;
    /// `None` when every slot is held.
    pub(crate) fn take(&self, entry: PipelineEntry) -> Option<PipelineId> {
        let index = self.ranks.take()?;
        let slot = widen(index);
        {
            let mut entries = self.entries();
            if entries.len() <= slot {
                entries.resize_with(slot + 1, || None);
            }
            entries[slot] = Some(entry);
        }
        let generation = NonZeroU32::new(generation_of(self.words[slot].load(Ordering::Relaxed)))
            .unwrap_or(NonZeroU32::MIN);
        // Release: who reads it pending reads its entry, written above.
        self.words[slot].store(word_of(generation, PENDING), Ordering::Release);
        Some(PipelineId::from_raw(RawHandle::new(index, generation)))
    }

    /// The handle every request refused by a full table names.
    pub(crate) fn full_table_id() -> PipelineId {
        PipelineId::from_raw(RawHandle::new(FULL_TABLE_SLOT, NonZeroU32::MIN))
    }

    /// The word of `id`, when it is of its generation.
    #[inline]
    fn word(&self, id: PipelineId) -> Option<u64> {
        let raw = id.raw();
        // Acquire: a word read ready shows its native slot, written before it (release).
        let word = self.words.get(widen(raw.index()))?.load(Ordering::Acquire);
        (generation_of(word) == raw.generation().get()).then_some(word)
    }

    /// Whether `id` may be recorded: one acquire load, no lock, no allocation.
    /// `gpu.pipeline_not_ready` while it is pending or failed; `gpu.stale_handle` for a handle no
    /// slot holds.
    #[inline]
    pub(crate) fn check_ready(&self, id: PipelineId) -> Result<(), GpuError> {
        match self.word(id).map(state_of) {
            Some(READY) => Ok(()),
            Some(PENDING) => Err(GpuError::PipelineNotReady { pending: true }),
            Some(FAILED) => Err(GpuError::PipelineNotReady { pending: false }),
            _ => Err(GpuError::StaleHandle { object: "pipeline" }),
        }
    }

    /// The native slot of `id` when it is ready: what an encoder resolves. Two acquire loads and
    /// one relaxed, no lock.
    #[inline]
    pub(crate) fn live(&self, raw: RawHandle) -> Option<NativeSlot> {
        let id = PipelineId::from_raw(raw);
        let word = self.word(id)?;
        if state_of(word) != READY {
            return None;
        }
        // Acquire: written before the word said it ready (release), read after it.
        let packed = self.natives[widen(raw.index())].load(Ordering::Acquire);
        Some(NativeSlot::new(
            u32::try_from(packed & u64::from(u32::MAX)).unwrap_or(0),
            u32::try_from(packed >> u32::BITS).unwrap_or(0),
            self.device.load(Ordering::Relaxed),
        ))
    }

    /// What `id` is now: `Failed` with `gpu.stale_handle` for a handle no slot holds, with
    /// `gpu.table_full` for the slot of the refusals of a full table.
    pub(crate) fn state(&self, id: PipelineId) -> PipelineState {
        if id == Self::full_table_id() {
            return PipelineState::Failed {
                error: self.full_error(),
            };
        }
        match self.word(id).map(state_of) {
            Some(state @ (PENDING | READY | FAILED)) => {
                state_from(state, || self.read_entry(id, |entry| entry.error).flatten())
            }
            _ => PipelineState::Failed {
                error: GpuError::StaleHandle { object: "pipeline" },
            },
        }
    }

    /// The refusal a full table gives.
    fn full_error(&self) -> GpuError {
        GpuError::TableFull {
            table: "pipelines",
            // The slot of the refusals holds no pipeline.
            capacity: t3dd_base::noise::saturated_u32(self.words.len().saturating_sub(1)),
            setting: crate::GpuHandleSettings::MAX_PIPELINES_NAME,
        }
    }

    /// Whether `id` names a pipeline of this table that is pending or ready: what a fallback must
    /// be.
    pub(crate) fn is_live(&self, id: PipelineId) -> bool {
        // The slot of the refusals of a full table reads `Failed`: never live.
        matches!(self.word(id).map(state_of), Some(PENDING | READY))
    }

    /// What `read` reads of the entry of `id`, under the lock of the entries, nothing copied but
    /// what it gives; `None` for a handle no slot holds. Off the image.
    pub(crate) fn read_entry<R>(
        &self,
        id: PipelineId,
        read: impl FnOnce(&PipelineEntry) -> R,
    ) -> Option<R> {
        self.word(id)?;
        self.entries()
            .get(widen(id.raw().index()))
            .and_then(Option::as_ref)
            .map(read)
    }

    /// Ends the creation of `id`: its native slot `made`, or why it failed, and the time its call
    /// of the driver took (`None` for a refusal made before any call) and the bytes its native
    /// object holds, when the API says it; a slot ended twice keeps
    /// its first end.
    pub(crate) fn end(
        &self,
        id: PipelineId,
        made: Result<NativeSlot, GpuError>,
        took: Option<NanoDuration>,
        bytes: Option<u64>,
    ) {
        let slot = widen(id.raw().index());
        let Some(word) = self.word(id) else {
            return;
        };
        if state_of(word) != PENDING {
            return;
        }
        {
            let mut entries = self.entries();
            if let Some(Some(entry)) = entries.get_mut(slot) {
                entry.took = took;
                entry.bytes = bytes;
                entry.error = made.err();
            }
        }
        let generation = id.raw().generation();
        match made {
            Ok(native) => {
                // Relaxed: published by the release of the word below.
                self.device.store(native.device(), Ordering::Relaxed);
                self.natives[slot].store(
                    u64::from(native.generation()) << u32::BITS | u64::from(native.rank()),
                    Ordering::Release,
                );
                self.words[slot].store(word_of(generation, READY), Ordering::Release);
                self.counts.ready.fetch_add(1, Ordering::Relaxed);
            }
            Err(error) => {
                self.words[slot].store(word_of(generation, FAILED), Ordering::Release);
                self.counts.failed.fetch_add(1, Ordering::Relaxed);
                journal!(
                    warn,
                    GPU_CHANNEL,
                    "a pipeline was not made ({}): its fallbacks are kept, never fatal",
                    t3dd_base::HasErrorCode::code(&error)
                );
            }
        }
    }

    /// What the counters say now.
    pub(crate) fn counts(&self) -> PipelineCountsReading {
        // Relaxed: counts shown, never a proof.
        let asked = self.counts.asked.load(Ordering::Relaxed);
        let ready = self.counts.ready.load(Ordering::Relaxed);
        let failed = self.counts.failed.load(Ordering::Relaxed);
        PipelineCountsReading {
            asked,
            ready,
            pending: asked.saturating_sub(ready).saturating_sub(failed),
            failed,
            after_load: self.counts.after_load.load(Ordering::Relaxed),
        }
    }

    /// The pipelines held whose state `keep` takes, each with its handle, in the order of their
    /// slots, from the slot `from` on: at most `limit`, and the slot the next page starts at, if
    /// any is left; off the image. The slot of the refusals of a full table is never listed.
    pub(crate) fn listed(
        &self,
        from: u32,
        limit: usize,
        keep: impl Fn(PipelineState) -> bool,
    ) -> (Vec<(PipelineId, PipelineState, PipelineEntry)>, Option<u32>) {
        let entries = self.entries();
        let mut listed = Vec::with_capacity(limit.min(entries.len()));
        for (slot, entry) in entries.iter().enumerate().skip(widen(from)) {
            let (Some(entry), Ok(index)) = (entry, u32::try_from(slot)) else {
                continue;
            };
            let word = self.words[slot].load(Ordering::Acquire);
            let Some(generation) = NonZeroU32::new(generation_of(word)) else {
                continue;
            };
            let id = PipelineId::from_raw(RawHandle::new(index, generation));
            let state = state_from(state_of(word), || entry.error);
            if !keep(state) {
                continue;
            }
            if listed.len() == limit {
                return (listed, Some(index));
            }
            listed.push((id, state, entry.clone()));
        }
        (listed, None)
    }
}

/// The ends of the creations a watcher was not given yet, and its wake.
pub(crate) struct EndsInbox {
    /// The pipelines whose creation ended, ready or failed.
    ended: BoundedQueue<PipelineId>,
    /// Set when an end found the queue full: the watcher reads the state of every pipeline it
    /// waits for again. Never an end lost.
    reread: AtomicBool,
    /// Set by the end that wakes the watcher, put down by its `take`: one wake per service point,
    /// not one per end.
    woken: AtomicBool,
    /// What wakes the watcher.
    wake: WakeHandle,
}

/// What watches the ends of the creations of a device (`GpuDevice::watch_pipeline_ends`): the
/// ends since the last `take`, given at its service point.
pub struct PipelineEnds {
    inbox: Arc<EndsInbox>,
}

impl core::fmt::Debug for PipelineEnds {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PipelineEnds").finish_non_exhaustive()
    }
}

impl PipelineEnds {
    /// Moves the pipelines whose creation ended since the last call into `into`, in the order they
    /// ended; whether some ended while the queue was full, in which case the caller reads the
    /// state of every pipeline it waits for again. No allocation past what `into` holds.
    pub fn take(&self, into: &mut Vec<PipelineId>) -> bool {
        // The order holds every end (constat G1 of the review of `gpu-L6`). First the wake is put
        // down, by a read-modify-write: an end that set it before (its `swap` with `SeqCst`, a
        // release) is read here (acquire), so its push and its `reread` are seen below; an end
        // whose `swap` comes after reads it down and wakes the watcher again. Then `reread`: an
        // end that found the queue full before this swap is said now; one after it wakes the
        // watcher, the wake being down. Last the drain.
        self.inbox.woken.swap(false, Ordering::SeqCst);
        #[cfg(test)]
        between_steps_of_take();
        let reread = self.inbox.reread.swap(false, Ordering::AcqRel);
        while let Some(id) = self.inbox.ended.pop() {
            into.push(id);
        }
        reread
    }
}

#[cfg(test)]
thread_local! {
    /// For the tests: what `take` runs between putting the wake down and reading `reread`.
    pub(crate) static BETWEEN_STEPS_OF_TAKE: core::cell::Cell<Option<Box<dyn FnOnce()>>> =
        const { core::cell::Cell::new(None) };
}

/// For the tests: runs the step a test set between two steps of `take`, once.
#[cfg(test)]
fn between_steps_of_take() {
    if let Some(step) = BETWEEN_STEPS_OF_TAKE.with(core::cell::Cell::take) {
        step();
    }
}

#[cfg(test)]
impl PipelineEnds {
    /// For the tests: whether a wake is up, not yet put down by a `take`.
    pub(crate) fn woken(&self) -> bool {
        self.inbox.woken.load(Ordering::SeqCst)
    }
}

/// The watchers of the ends of the creations of a device.
#[derive(Default)]
pub(crate) struct EndWatchers {
    /// Weakly: a watcher dropped is no longer told, and leaves at the next watch.
    watchers: Mutex<Vec<Weak<EndsInbox>>>,
}

impl EndWatchers {
    fn watchers(&self) -> MutexGuard<'_, Vec<Weak<EndsInbox>>> {
        self.watchers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new watcher of `places` ends at once, woken by `wake`; the watchers dropped leave.
    pub(crate) fn watch(&self, places: NonZeroUsize, wake: WakeHandle) -> PipelineEnds {
        let inbox = Arc::new(EndsInbox {
            ended: BoundedQueue::new(places),
            reread: AtomicBool::new(false),
            woken: AtomicBool::new(false),
            wake,
        });
        let mut watchers = self.watchers();
        watchers.retain(|watcher| watcher.strong_count() > 0);
        watchers.push(Arc::downgrade(&inbox));
        PipelineEnds { inbox }
    }

    /// Tells every watcher that the creation of `id` ended, and wakes it when its last `take` was
    /// not followed by a wake yet. On the worker that
    /// ended it, off the image.
    pub(crate) fn tell(&self, id: PipelineId) {
        let watchers = self.watchers();
        for inbox in watchers.iter().filter_map(Weak::upgrade) {
            if inbox.ended.push(id).is_err() {
                // Release: the watcher that reads it (acquire) rereads the states after.
                inbox.reread.store(true, Ordering::Release);
            }
            // Pushed before: a watcher already woken and not yet drained reads this end too.
            if !inbox.woken.swap(true, Ordering::SeqCst) {
                inbox.wake.wake();
            }
        }
    }
}
