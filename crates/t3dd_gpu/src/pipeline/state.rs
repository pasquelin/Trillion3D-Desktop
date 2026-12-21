//! The table of the pipelines of a device (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 3 and
//! 7): per pipeline one word (its generation and its state, `Pending`, `Ready` or `Failed`) that
//! a recording and an encoding read in one acquire load, its native slot once ready, and, off the
//! image, what the commands and the graph of rendering read of it (its reads, its shape of
//! targets, its fallbacks, its error, its times). The counters of C-3; the watchers of the ends
//! of the creations.
//!
//! **A pipeline is kept** until its owner gives it back (no eviction by a timer, SHD-F9;
//! `GpuDevice::release_pipeline`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2). Given back, its slot reads "released" at
//! once, its generation advanced, so that every handle of before is stale; a pipeline made keeps
//! its native object until the queue of the retirements gives it back, after the last submission
//! that may bind it, and only then is its slot taken again. A handle never names another pipeline.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use t3dd_alloc::{MemoryAccount, ZeroedRefused, zeroed_atomics_u64};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, RawHandle};
use t3dd_collections::{BoundedQueue, NameId, RankStock};
use t3dd_frame::conductor::WakeHandle;
use t3dd_journal::journal;
use t3dd_module::ServiceRequester;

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
/// Fixed (format): a pipeline given back whose native object waits for the card: its generation
/// already advanced, its slot not yet free.
const RELEASING: u64 = 4;
/// Fixed (format): a free slot given back, of its next generation: the state of a slot never
/// taken too.
const FREE: u64 = 0;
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
    t3dd_base::low_half(word).wrapping_add(1)
}

/// Whether `word` holds a pipeline: pending, ready or failed; neither free nor given back.
#[inline]
const fn held(word: u64) -> bool {
    matches!(state_of(word), PENDING | READY | FAILED)
}

/// The bytes of a native object, as its account counts them.
fn account_bytes(bytes: u64) -> usize {
    usize::try_from(bytes).unwrap_or(usize::MAX)
}

/// Takes the memory of the native object of `entry` out of its account, when it counted any.
fn give_back_bytes(entry: &PipelineEntry) {
    if let Some(bytes) = entry.bytes {
        entry.account.block_given_back(account_bytes(bytes));
    }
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
    /// The pipelines held that name it as a fallback: given back only once none does.
    pub(crate) fallback_users: u32,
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
    /// Those given back.
    pub(crate) released: AtomicU64,
    /// Those given back whose native object waits for the queue of the retirements.
    pub(crate) retiring: AtomicU64,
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
    /// Those given back (`GpuDevice::release_pipeline`).
    pub released: u64,
    /// Those given back whose native object waits for the card: their slots free once it passed
    /// them.
    pub retiring: u64,
}

/// What giving a pipeline back did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReleaseStep {
    /// It had no native object (its creation failed): its slot is free already.
    Freed,
    /// Its native object waits for the queue of the retirements, under this handle of its slot.
    Retiring(RawHandle),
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
    /// Whether the module `gpu`, at the first closing of the window of loading, said the
    /// loading ended (`mark_loading_done`).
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
        self.entries.locked()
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
            // Under the lock of the entries, as a giving back reads them: a fallback held now is
            // never given back while this pipeline is held.
            self.count_fallback_users(&mut entries, entry.fallbacks, true);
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

    /// The word of `id`, when it is of its generation and held: pending, ready or failed. A slot
    /// given back reads none, its native object waiting or not.
    #[inline]
    fn word(&self, id: PipelineId) -> Option<u64> {
        let raw = id.raw();
        // Acquire: a word read ready shows its native slot, written before it (release).
        let word = self.words.get(widen(raw.index()))?.load(Ordering::Acquire);
        (generation_of(word) == raw.generation().get() && held(word)).then_some(word)
    }

    /// The native slot packed for the slot `slot`.
    #[inline]
    fn native_of(&self, slot: usize) -> NativeSlot {
        // Acquire: written before the word said it ready (release), read after it.
        let packed = self.natives[slot].load(Ordering::Acquire);
        NativeSlot::new(
            t3dd_base::low_half(packed),
            t3dd_base::high_half(packed),
            self.device.load(Ordering::Relaxed),
        )
    }

    /// Adds (`add`) or takes away one user of each fallback of `fallbacks` the table holds now,
    /// under the lock of the entries.
    fn count_fallback_users(
        &self,
        entries: &mut [Option<PipelineEntry>],
        fallbacks: PipelineFallbacks,
        add: bool,
    ) {
        for fallback in [fallbacks.branching, fallbacks.neutral]
            .into_iter()
            .flatten()
        {
            if self.word(fallback).is_none() {
                continue;
            }
            if let Some(Some(entry)) = entries.get_mut(widen(fallback.raw().index())) {
                entry.fallback_users = if add {
                    entry.fallback_users.saturating_add(1)
                } else {
                    entry.fallback_users.saturating_sub(1)
                };
            }
        }
    }

    /// Gives `id` back (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): refused while its creation runs or while a pipeline
    /// held names it as a fallback (`gpu.pipeline_in_use`). One that failed is freed at once; one
    /// made reads "released" (its generation advanced: every handle of before is stale) and its
    /// native object, which `retire` marks, is given back later by the queue of the retirements.
    /// Off the image, under the lock of the entries.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle` for a handle no slot holds (the slot of the refusals of a full table
    /// included); `gpu.pipeline_in_use`; what `retire` refused, the pipeline then held as before.
    pub(crate) fn release(
        &self,
        id: PipelineId,
        retire: impl FnOnce(NativeSlot) -> Result<(), GpuError>,
    ) -> Result<ReleaseStep, GpuError> {
        let stale = GpuError::StaleHandle { object: "pipeline" };
        if id == Self::full_table_id() {
            return Err(stale);
        }
        let mut entries = self.entries();
        let word = self.word(id).ok_or(stale)?;
        let raw = id.raw();
        let slot = widen(raw.index());
        if state_of(word) == PENDING {
            return Err(GpuError::PipelineInUse { pending: true });
        }
        let fallbacks = match entries.get(slot).and_then(Option::as_ref) {
            Some(entry) if entry.fallback_users > 0 => {
                return Err(GpuError::PipelineInUse { pending: false });
            }
            Some(entry) => entry.fallbacks,
            None => return Err(stale),
        };
        // Its next generation; at the last one, the slot keeps it and is never taken again.
        let next = raw.generation().checked_add(1).unwrap_or(raw.generation());
        let step = if state_of(word) == READY {
            // Marked first, so that no recording takes it from now on, then retired by the
            // realization; refused there, the mark is undone (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.12 point 1).
            self.words[slot].store(word_of(next, RELEASING), Ordering::Release);
            if let Err(refused) = retire(self.native_of(slot)) {
                self.words[slot].store(word, Ordering::Release);
                return Err(refused);
            }
            self.counts.retiring.fetch_add(1, Ordering::Relaxed);
            ReleaseStep::Retiring(RawHandle::new(raw.index(), next))
        } else {
            if let Some(entry) = entries.get_mut(slot) {
                *entry = None;
            }
            self.free_slot(raw.index(), next);
            ReleaseStep::Freed
        };
        self.count_fallback_users(&mut entries, fallbacks, false);
        self.counts.released.fetch_add(1, Ordering::Relaxed);
        Ok(step)
    }

    /// Writes the slot `index` free under `generation`, and gives its rank back unless it reached
    /// its last generation, never taken again.
    fn free_slot(&self, index: u32, generation: NonZeroU32) {
        self.words[widen(index)].store(word_of(generation, FREE), Ordering::Release);
        if generation.get() != u32::MAX {
            self.ranks.give_back(index);
        }
    }

    /// The native object of the pipeline given back under `handle`, while it waits for the queue
    /// of the retirements; `None` once it is given back.
    pub(crate) fn releasing(&self, handle: RawHandle) -> Option<NativeSlot> {
        self.is_releasing(handle)
            .then(|| self.native_of(widen(handle.index())))
    }

    /// Whether the slot of `handle` is being given back under this very handle.
    fn is_releasing(&self, handle: RawHandle) -> bool {
        self.words.get(widen(handle.index())).is_some_and(|word| {
            word.load(Ordering::Acquire) == word_of(handle.generation(), RELEASING)
        })
    }

    /// The native object of the pipeline given back under `handle` is gone: its memory leaves its
    /// account, its slot is free. At the service point.
    pub(crate) fn released(&self, handle: RawHandle) {
        let mut entries = self.entries();
        if !self.is_releasing(handle) {
            return;
        }
        if let Some(entry) = entries
            .get_mut(widen(handle.index()))
            .and_then(Option::take)
        {
            give_back_bytes(&entry);
        }
        self.free_slot(handle.index(), handle.generation());
        self.counts.retiring.fetch_sub(1, Ordering::Relaxed);
    }

    /// Takes the memory of every native object the table still holds out of its account: as the
    /// device closes, its realization giving every native object back.
    pub(crate) fn give_back_accounts(&self) {
        let entries = self.entries();
        for (slot, entry) in entries.iter().enumerate() {
            let made = self.words.get(slot).is_some_and(|word| {
                matches!(state_of(word.load(Ordering::Acquire)), READY | RELEASING)
            });
            if let (true, Some(entry)) = (made, entry) {
                give_back_bytes(entry);
            }
        }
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
        (state_of(word) == READY).then(|| self.native_of(widen(raw.index())))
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
                // Its memory counts in its account from now until its native object is given
                // back (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2).
                if made.is_ok()
                    && let Some(bytes) = bytes
                {
                    entry.account.block_taken(account_bytes(bytes));
                }
            }
        }
        let generation = id.raw().generation();
        match made {
            Ok(native) => {
                // Relaxed: published by the release of the word below.
                self.device.store(native.device(), Ordering::Relaxed);
                self.natives[slot].store(
                    t3dd_base::word_of_halves(native.rank(), native.generation()),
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
            released: self.counts.released.load(Ordering::Relaxed),
            retiring: self.counts.retiring.load(Ordering::Relaxed),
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
            // A pipeline given back, its native object waiting, is no longer listed.
            let Some(generation) = NonZeroU32::new(generation_of(word)).filter(|_| held(word))
            else {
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
    /// Set by a wake that pipelines were given back (their fallbacks lost a user, their slots
    /// freed), put down by `take_given_back`.
    given_back: AtomicBool,
    /// What wakes the watcher.
    wake: EndWake,
}

/// What an end wakes: a thread, or the service point of a module, which has no thread of its own
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1).
pub(crate) enum EndWake {
    /// A thread, woken.
    Thread(WakeHandle),
    /// The service of a module, asked: one atomic load, one store and one or, no lock, no
    /// allocation.
    Service(ServiceRequester),
}

impl EndWake {
    fn wake(&self) {
        match self {
            Self::Thread(wake) => wake.wake(),
            Self::Service(requester) => requester.request(),
        }
    }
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

    /// Whether pipelines were given back since the last call (`GpuDevice::release_pipeline`, and
    /// their native objects given back by the queue of the retirements): what a module waited
    /// for to give back a fallback it forgot, or to ask a creation a full table refused. One
    /// atomic exchange.
    pub fn take_given_back(&self) -> bool {
        self.inbox.given_back.swap(false, Ordering::AcqRel)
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
        self.watchers.locked()
    }

    /// A new watcher of `places` ends at once, woken by `wake`; the watchers dropped leave.
    pub(crate) fn watch(&self, places: NonZeroUsize, wake: EndWake) -> PipelineEnds {
        let inbox = Arc::new(EndsInbox {
            ended: BoundedQueue::new(places),
            reread: AtomicBool::new(false),
            woken: AtomicBool::new(false),
            given_back: AtomicBool::new(false),
            wake,
        });
        let mut watchers = self.watchers();
        watchers.retain(|watcher| watcher.strong_count() > 0);
        watchers.push(Arc::downgrade(&inbox));
        PipelineEnds { inbox }
    }

    /// Wakes every watcher whose last `take` was not followed by a wake yet, no end told: what the
    /// end of the loading does, so that a module reads it at once (`GpuDevice::loading_done`), and
    /// pipelines `given_back`, said to each (`PipelineEnds::take_given_back`), so that it retries
    /// what waited for a fallback or a free slot.
    pub(crate) fn wake_all(&self, given_back: bool) {
        for inbox in self.watchers().iter().filter_map(Weak::upgrade) {
            if given_back {
                // Release: read by `take_given_back` (acquire), before or after the wake.
                inbox.given_back.store(true, Ordering::Release);
            }
            if !inbox.woken.swap(true, Ordering::SeqCst) {
                inbox.wake.wake();
            }
        }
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
