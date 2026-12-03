//! The table of the surfaces of a device: `gpu.surface.max` records reserved at the opening,
//! shared by `Arc` between the device and its surfaces (a surface that outlives its device
//! keeps it). A surface takes a record at its creation and gives it back at its end. Each
//! record is made of atomic words: its generation, and what the surface writes there on its
//! thread, in relaxed writes framed by a sequence word, odd while it writes; a reader reads the
//! sequence, the words, a fence and the sequence again, and reads once more when the two
//! differ, never a mix of two writes. The table also carries the values of the settings a
//! creation and a configuration read, changed while the module runs.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering, fence};

use t3dd_base::{FrameIndex, NanoDuration, RawHandle};
use t3dd_collections::{BoundedQueue, NameId};

use crate::backend::surface::{
    FinalPath, PresentMode, SurfaceColorSpace, SurfaceCounters, SurfaceDesc, TargetSort, WindowKind,
};
use crate::memory::kinds::TextureFormat;
use crate::model::error::GpuError;
use crate::retire::widen;
use crate::settings::metal::PresentedTimes;
use crate::settings::surface::{FinalCopyChoice, SurfaceOptions};
use crate::tape::format::EXTENT_AXES;

/// Fixed (format): the bit of a sequence set while its surface writes: the sequence is odd.
const WRITING: u32 = 1;
/// Fixed (format): the mode in service written while the realization chose it.
const MODE_CHOSEN: u8 = u8::MAX;
/// Fixed (format): the state of the bound of acquisition of a record before any acquisition.
const ACQUIRE_NOT_YET: u8 = 0;
/// Fixed (format): the state of the bound of acquisition of a record that holds a delay given.
const ACQUIRE_GIVEN: u8 = 1;
/// Fixed (format): the state of the bound of acquisition of a record where the layer of the API
/// bounds it.
const ACQUIRE_OF_THE_LAYER: u8 = 2;

/// The bound of the acquisitions of a surface, as its record says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AcquireBound {
    /// No acquisition yet.
    NotYet,
    /// The delay its caller gave the last acquisition, which the realization takes.
    Given(NanoDuration),
    /// The layer of the API bounds the wait; the realization takes no delay.
    OfTheLayer,
}

impl AcquireBound {
    /// Its byte of state and its word of delay, as a record holds them.
    fn words(self) -> (u8, u64) {
        match self {
            Self::NotYet => (ACQUIRE_NOT_YET, 0),
            Self::Given(delay) => (ACQUIRE_GIVEN, delay.0),
            Self::OfTheLayer => (ACQUIRE_OF_THE_LAYER, 0),
        }
    }

    /// The bound a byte of state and a word of delay say.
    fn of_words(state: u8, delay: u64) -> Self {
        match state {
            ACQUIRE_GIVEN => Self::Given(NanoDuration(delay)),
            ACQUIRE_OF_THE_LAYER => Self::OfTheLayer,
            _ => Self::NotYet,
        }
    }

    /// The delay given, in nanoseconds; `None` before any acquisition, or where the layer of
    /// the API bounds it.
    pub(crate) fn given_ns(self) -> Option<u64> {
        match self {
            Self::Given(delay) => Some(delay.0),
            Self::NotYet | Self::OfTheLayer => None,
        }
    }
}

/// The byte of a mode in service in a record; `MODE_CHOSEN` while the realization chose it.
fn mode_byte(mode: Option<PresentMode>) -> u8 {
    mode.map_or(MODE_CHOSEN, |mode| mode as u8)
}

/// The words of one record.
#[derive(Debug, Default)]
struct SurfaceRecord {
    /// Its generation, raised at each taking; 0 before the first.
    generation: AtomicU32,
    /// Whether a surface holds it.
    taken: AtomicU8,
    /// Odd while its surface writes.
    sequence: AtomicU32,
    name: AtomicU32,
    target: AtomicU8,
    window: AtomicU8,
    width: AtomicU32,
    height: AtomicU32,
    format: AtomicU8,
    color_space: AtomicU8,
    extended_range: AtomicU8,
    opaque: AtomicU8,
    path: AtomicU8,
    cases: AtomicU32,
    modes: AtomicU8,
    mode: AtomicU8,
    /// The state of its bound of acquisition: none yet, a delay given, or the layer's.
    acquire_state: AtomicU8,
    /// The delay given, when `acquire_state` says one.
    acquire_delay: AtomicU64,
    /// The handle word of the last output presented: its rank and generation; 0, none yet.
    output: AtomicU64,
    frame: AtomicU64,
    counters: [AtomicU64; COUNTER_WORDS],
}

/// Fixed (structure): the words of the counts of a surface, one per field of
/// `SurfaceCounters`.
const COUNTER_WORDS: usize = 14;

/// The counts as words, in the order of the fields.
fn counter_words(counters: &SurfaceCounters) -> [u64; COUNTER_WORDS] {
    [
        counters.missed_acquisitions,
        counters.expired_acquisitions,
        counters.last_acquire_wait.0,
        counters.rejected_presents,
        counters.skipped_presents,
        counters.lost,
        counters.past_target_times,
        counters.link_replaced,
        counters.delegate_off_main,
        counters.replaced_images,
        counters.overwritten_times,
        counters.estimated_times,
        counters.occluded,
        counters.fresh_images,
    ]
}

/// The counts of `words`, in the order of the fields.
fn counters_of(words: [u64; COUNTER_WORDS]) -> SurfaceCounters {
    let [
        missed_acquisitions,
        expired_acquisitions,
        last_acquire_wait,
        rejected_presents,
        skipped_presents,
        lost,
        past_target_times,
        link_replaced,
        delegate_off_main,
        replaced_images,
        overwritten_times,
        estimated_times,
        occluded,
        fresh_images,
    ] = words;
    SurfaceCounters {
        missed_acquisitions,
        expired_acquisitions,
        last_acquire_wait: NanoDuration(last_acquire_wait),
        rejected_presents,
        skipped_presents,
        lost,
        past_target_times,
        link_replaced,
        delegate_off_main,
        replaced_images,
        overwritten_times,
        estimated_times,
        occluded,
        fresh_images,
    }
}

/// What a surface describes of itself in its record, at its creation and at each change.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RecordShape {
    /// Its description.
    pub(crate) desc: SurfaceDesc,
    /// The sort of its target.
    pub(crate) target: TargetSort,
    /// The kind of its window.
    pub(crate) window: WindowKind,
    /// Its size.
    pub(crate) extent: [u32; EXTENT_AXES],
    /// The path taken.
    pub(crate) path: FinalPath,
    /// Its cases.
    pub(crate) cases: u32,
    /// The mask of the modes announced, a bit per rank of `PresentMode::ALL`.
    pub(crate) modes: u8,
}

/// A record as a reader sees it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SurfaceSnapshot {
    /// Its rank.
    pub(crate) rank: u32,
    /// Its generation.
    pub(crate) generation: u32,
    /// The name of the surface.
    pub(crate) name: Option<NameId>,
    /// The sort of its target.
    pub(crate) target: TargetSort,
    /// The kind of its window.
    pub(crate) window: WindowKind,
    /// Its size.
    pub(crate) extent: [u32; EXTENT_AXES],
    /// Its format.
    pub(crate) format: TextureFormat,
    /// Its colour space.
    pub(crate) color_space: SurfaceColorSpace,
    /// Whether its range is extended.
    pub(crate) extended_range: bool,
    /// Whether its images are opaque.
    pub(crate) opaque: bool,
    /// The path taken.
    pub(crate) path: FinalPath,
    /// Its cases.
    pub(crate) cases: u32,
    /// The modes announced.
    pub(crate) modes: u8,
    /// The mode in service; `None` while the realization chose it.
    pub(crate) mode: Option<PresentMode>,
    /// The bound of the last acquisition.
    pub(crate) acquire_bound: AcquireBound,
    /// The handle of the last output presented; `None` before any.
    pub(crate) output: Option<RawHandle>,
    /// The number of the image of the last present.
    pub(crate) frame: FrameIndex,
    /// Its counts, perhaps of two turns side by side.
    pub(crate) counters: SurfaceCounters,
}

/// The table of the surfaces of a device.
#[derive(Debug)]
pub(crate) struct SurfaceTable {
    records: Box<[SurfaceRecord]>,
    free: BoundedQueue<u32>,
    final_copy: AtomicU8,
    history_images: AtomicU32,
    presented_times: AtomicU8,
    /// The background reserves of the main family each surface brings: one per image in
    /// flight, `gpu.images_in_flight_capacity`.
    present_reserves: NonZeroU32,
}

/// A record taken by a surface: its rank and generation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RecordId {
    /// Its rank.
    pub(crate) rank: u32,
    /// Its generation.
    pub(crate) generation: u32,
}

impl SurfaceTable {
    /// A table of `options.surface.max` records, reserved now, and the values `options` gives;
    /// each surface brings `in_flight` background reserves, the images in flight.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for `gpu.surface.max` or `gpu.timing.history_images`.
    pub(crate) fn new(options: &SurfaceOptions, in_flight: u32) -> Result<Self, GpuError> {
        let max = options.max_surfaces()?;
        let history = options.history_images()?;
        let records = (0..max.get()).map(|_| SurfaceRecord::default()).collect();
        let free =
            BoundedQueue::new(NonZeroUsize::new(widen(max.get())).unwrap_or(NonZeroUsize::MIN));
        for rank in 0..max.get() {
            // A place per record: never full.
            let _ = free.push(rank);
        }
        Ok(Self {
            records,
            free,
            final_copy: AtomicU8::new(options.surface.final_copy as u8),
            history_images: AtomicU32::new(history.get()),
            presented_times: AtomicU8::new(options.presented_times() as u8),
            present_reserves: NonZeroU32::new(in_flight).unwrap_or(NonZeroU32::MIN),
        })
    }

    /// The background reserves of the main family each surface brings.
    pub(crate) fn present_reserves(&self) -> NonZeroU32 {
        self.present_reserves
    }

    /// Its records, `gpu.surface.max`.
    pub(crate) fn capacity(&self) -> u32 {
        u32::try_from(self.records.len()).unwrap_or(u32::MAX)
    }

    /// The path `gpu.surface.final_copy` asks now.
    pub(crate) fn final_copy(&self) -> FinalCopyChoice {
        match self.final_copy.load(Ordering::Relaxed) {
            1 => FinalCopyChoice::Compose,
            2 => FinalCopyChoice::Copy,
            3 => FinalCopyChoice::Direct,
            _ => FinalCopyChoice::Auto,
        }
    }

    /// The size of the history of the times of a surface made now.
    pub(crate) fn history_images(&self) -> NonZeroU32 {
        NonZeroU32::new(self.history_images.load(Ordering::Relaxed)).unwrap_or(NonZeroU32::MIN)
    }

    /// What a realization under Metal keeps of the presented images.
    pub(crate) fn presented_times(&self) -> PresentedTimes {
        match self.presented_times.load(Ordering::Relaxed) {
            1 => PresentedTimes::Estimate,
            _ => PresentedTimes::Keep,
        }
    }

    /// Carries `gpu.surface.final_copy`.
    pub(crate) fn set_final_copy(&self, choice: FinalCopyChoice) {
        self.final_copy.store(choice as u8, Ordering::Relaxed);
    }

    /// Carries `gpu.timing.history_images`, a value the registry gave within its range.
    pub(crate) fn set_history_images(&self, images: u32) {
        self.history_images.store(images.max(1), Ordering::Relaxed);
    }

    /// Carries `gpu.metal.presented_times`.
    pub(crate) fn set_presented_times(&self, times: PresentedTimes) {
        self.presented_times.store(times as u8, Ordering::Relaxed);
    }

    /// Reserves a record for a surface about to be made: its rank, which `fill` takes, or
    /// `unreserve` gives back when the making is refused.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` naming `gpu.surface.max` when every record is taken.
    pub(crate) fn reserve(&self) -> Result<u32, GpuError> {
        self.free.pop().ok_or(GpuError::TableFull {
            table: "surfaces",
            capacity: self.capacity(),
            setting: "gpu.surface.max",
        })
    }

    /// Gives back the rank `rank`, reserved for a surface whose making was refused.
    pub(crate) fn unreserve(&self, rank: u32) {
        // A place per record: never full.
        let _ = self.free.push(rank);
    }

    /// Takes the record of rank `rank`, reserved, for a surface of `shape`: its generation
    /// raised, its words written in one write, the mode its description asks among them.
    pub(crate) fn fill(&self, rank: u32, shape: &RecordShape) -> RecordId {
        let generation = self.records.get(widen(rank)).map_or(1, |record| {
            record
                .generation
                .load(Ordering::Relaxed)
                .checked_add(1)
                .unwrap_or(1)
        });
        self.write(rank, |record| {
            record.generation.store(generation, Ordering::Relaxed);
            record.taken.store(1, Ordering::Relaxed);
            record.output.store(0, Ordering::Relaxed);
            record.frame.store(0, Ordering::Relaxed);
            // Chosen by the realization, unless the description asks one: written with the shape.
            record.mode.store(MODE_CHOSEN, Ordering::Relaxed);
            write_acquire(record, AcquireBound::NotYet);
            for counter in &record.counters {
                counter.store(0, Ordering::Relaxed);
            }
            write_shape(record, shape);
        });
        RecordId { rank, generation }
    }

    /// Gives the record `id` back, at the end of its surface.
    pub(crate) fn give_back(&self, id: RecordId) {
        let held = self
            .records
            .get(widen(id.rank))
            .is_some_and(|record| record.generation.load(Ordering::Relaxed) == id.generation);
        if !held {
            return;
        }
        self.write(id.rank, |record| record.taken.store(0, Ordering::Relaxed));
        // A place per record: never full.
        let _ = self.free.push(id.rank);
    }

    /// Writes the words of the record of rank `rank` by `write`, framed by its sequence.
    fn write(&self, rank: u32, write: impl FnOnce(&SurfaceRecord)) {
        let Some(record) = self.records.get(widen(rank)) else {
            return;
        };
        // Release after the odd sequence: a reader that sees a word written below sees the
        // sequence odd, or changed, at its second reading.
        record.sequence.fetch_add(1, Ordering::Relaxed);
        fence(Ordering::Release);
        write(record);
        record.sequence.fetch_add(1, Ordering::Release);
    }

    /// Writes the shape of the surface of `id` again: at `configure` and at `recreate`.
    pub(crate) fn write_shape(&self, id: RecordId, shape: &RecordShape) {
        self.write(id.rank, |record| write_shape(record, shape));
    }

    /// Writes the mode in service of the surface of `id`.
    pub(crate) fn write_mode(&self, id: RecordId, mode: Option<PresentMode>) {
        self.write(id.rank, |record| {
            record.mode.store(mode_byte(mode), Ordering::Relaxed);
        });
    }

    /// Writes the bound of an acquisition of the surface of `id`.
    pub(crate) fn write_acquire(&self, id: RecordId, bound: AcquireBound) {
        self.write(id.rank, |record| write_acquire(record, bound));
    }

    /// Writes what a present of the surface of `id` did: the handle word of its output, the
    /// number of its image and the counts.
    pub(crate) fn write_present(
        &self,
        id: RecordId,
        output: RawHandle,
        frame: FrameIndex,
        counters: &SurfaceCounters,
    ) {
        self.write(id.rank, |record| {
            let word =
                (u64::from(output.generation().get()) << u32::BITS) | u64::from(output.index());
            record.output.store(word, Ordering::Relaxed);
            record.frame.store(frame.0, Ordering::Relaxed);
            for (word, value) in record.counters.iter().zip(counter_words(counters)) {
                word.store(value, Ordering::Relaxed);
            }
        });
    }

    /// The record of rank `rank` as it reads now; `None` when no surface holds it.
    pub(crate) fn read(&self, rank: u32) -> Option<SurfaceSnapshot> {
        let record = self.records.get(widen(rank))?;
        loop {
            // Acquire: the words its surface wrote before it made the sequence even.
            let before = record.sequence.load(Ordering::Acquire);
            if before & WRITING != 0 {
                core::hint::spin_loop();
                continue;
            }
            let snapshot = snapshot_of(rank, record);
            // Acquire: a write begun meanwhile is seen by the reading below.
            fence(Ordering::Acquire);
            if record.sequence.load(Ordering::Relaxed) == before {
                return snapshot;
            }
        }
    }

    /// The records a surface holds, in the order of their ranks.
    pub(crate) fn live(&self) -> impl Iterator<Item = SurfaceSnapshot> + '_ {
        (0..self.capacity()).filter_map(|rank| self.read(rank))
    }
}

#[cfg(test)]
impl SurfaceTable {
    /// The sequence of the record of rank `rank`: it moves at each write.
    pub(crate) fn sequence(&self, rank: u32) -> Option<u32> {
        self.records
            .get(widen(rank))
            .map(|record| record.sequence.load(Ordering::Acquire))
    }
}

/// Writes `shape` into `record`.
fn write_shape(record: &SurfaceRecord, shape: &RecordShape) {
    let desc = &shape.desc;
    record.name.store(desc.name.raw(), Ordering::Relaxed);
    record.target.store(shape.target as u8, Ordering::Relaxed);
    record.window.store(shape.window as u8, Ordering::Relaxed);
    record.width.store(shape.extent[0], Ordering::Relaxed);
    record.height.store(shape.extent[1], Ordering::Relaxed);
    record.format.store(desc.format as u8, Ordering::Relaxed);
    record
        .color_space
        .store(desc.color_space as u8, Ordering::Relaxed);
    record
        .extended_range
        .store(u8::from(desc.extended_range), Ordering::Relaxed);
    record
        .opaque
        .store(u8::from(desc.opaque), Ordering::Relaxed);
    record.path.store(shape.path as u8, Ordering::Relaxed);
    record.cases.store(shape.cases, Ordering::Relaxed);
    record.modes.store(shape.modes, Ordering::Relaxed);
    // A mode asked is in service; none asked leaves the mode as it was.
    if desc.present_mode.is_some() {
        record
            .mode
            .store(mode_byte(desc.present_mode), Ordering::Relaxed);
    }
}

/// Writes `bound` into `record`.
fn write_acquire(record: &SurfaceRecord, bound: AcquireBound) {
    let (state, delay) = bound.words();
    record.acquire_state.store(state, Ordering::Relaxed);
    record.acquire_delay.store(delay, Ordering::Relaxed);
}

/// The words of `record`, read relaxed; `None` when no surface holds it.
fn snapshot_of(rank: u32, record: &SurfaceRecord) -> Option<SurfaceSnapshot> {
    if record.taken.load(Ordering::Relaxed) == 0 {
        return None;
    }
    let byte = |word: &AtomicU8| usize::from(word.load(Ordering::Relaxed));
    let output = record.output.load(Ordering::Relaxed);
    let acquire_bound = AcquireBound::of_words(
        record.acquire_state.load(Ordering::Relaxed),
        record.acquire_delay.load(Ordering::Relaxed),
    );
    let mut words = [0; COUNTER_WORDS];
    for (word, counter) in words.iter_mut().zip(&record.counters) {
        *word = counter.load(Ordering::Relaxed);
    }
    Some(SurfaceSnapshot {
        rank,
        generation: record.generation.load(Ordering::Relaxed),
        name: NameId::from_raw(record.name.load(Ordering::Relaxed)),
        target: TargetSort::ALL.get(byte(&record.target)).copied()?,
        window: WindowKind::ALL.get(byte(&record.window)).copied()?,
        extent: [
            record.width.load(Ordering::Relaxed),
            record.height.load(Ordering::Relaxed),
        ],
        format: TextureFormat::ALL.get(byte(&record.format)).copied()?,
        color_space: SurfaceColorSpace::ALL
            .get(byte(&record.color_space))
            .copied()?,
        extended_range: record.extended_range.load(Ordering::Relaxed) != 0,
        opaque: record.opaque.load(Ordering::Relaxed) != 0,
        path: FinalPath::ALL.get(byte(&record.path)).copied()?,
        cases: record.cases.load(Ordering::Relaxed),
        modes: record.modes.load(Ordering::Relaxed),
        mode: PresentMode::ALL.get(byte(&record.mode)).copied(),
        acquire_bound,
        // A generation is never zero: a word of zero, none yet.
        output: u32::try_from(output >> u32::BITS)
            .ok()
            .and_then(NonZeroU32::new)
            .map(|generation| {
                RawHandle::new(
                    u32::try_from(output & u64::from(u32::MAX)).unwrap_or(0),
                    generation,
                )
            }),
        frame: FrameIndex(record.frame.load(Ordering::Relaxed)),
        counters: counters_of(words),
    })
}
