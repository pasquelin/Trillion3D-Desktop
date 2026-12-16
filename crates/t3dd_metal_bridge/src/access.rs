//! The check of the declared accesses, kept in the shipped game (`docs/design/gpu.md` §3.9,
//! DEC-241, question 8 (b); amendment 62 lines 3 (f), 4 and 5 (d); amendment 65 lines 3, 5 and
//! 13).
//!
//! A forgotten or wrong cut between two **declared** accesses of the same resource is refused at
//! the submission, before any native call (`gpu.cut_missing`). The check deduces no barrier and
//! knows nothing of the graph of the engine: it judges, on what it is given, that the accesses
//! of a submission are ordered by the cuts and the waits of that submission, as the rule of §3.9
//! says.
//!
//! - **What it is given**: [`crate::BridgeDevice::submit_declared`] takes, for each pass of each
//!   batch, its logical queue, its declared accesses and the cuts at its border, and the waits of
//!   the submission ([`SubmitEntry`]); the native queue that serves each logical queue is given
//!   once, at the reservation ([`AccessCheck::On`]). [`SubmitEntry::NONE`] declares nothing and
//!   costs the read of a length: the form `submit` takes.
//! - **What it keeps, per resource: one record of access**, of 96 bytes (twelve words): the last
//!   writer (its logical queue, the value its submission signals, the stages and the accesses of
//!   its writes, and the stages its own pass read the resource by), the readers since it, queue by
//!   queue (the stages read and the value of the last read), the mask of the queues that read, and
//!   the resource it belongs to. Only the buffers and the textures the caller makes have one,
//!   taken at their making ([`AccessHome::lease`]) and given back with the resource, once the GPU
//!   is done with it (§3.12): the lease dies with the object.
//! - **Where it lives**: in a table reserved once ([`crate::BridgeDevice::reserve_access_check`]),
//!   after the opening and before the first creation of a buffer or a texture, never grown: its
//!   capacity is the budget of the memory of the device times `gpu.validate.access_memory_permille`
//!   over the bytes a record holds in all (itself, its saved copy, the words of the use a pass
//!   makes of it, the index of its copy and its link in the stock), at most the buffers and the
//!   textures the device may hold (`gpu.objects.*`). A table full refuses the creation by its name
//!   (`gpu.access_records_full`).
//! - **One writer at a time**: the token of the table, taken by one atomic exchange for the time of
//!   the judgment and of the writing; a second submitter meanwhile is refused (`gpu.queue_busy`),
//!   nothing touched (under the engine, the task of the submission is the one submitter of an image,
//!   §3.11: that refusal does not come). The records are written by that holder alone: a record
//!   says which resource it belongs to, and a record whose owner is not the resource named is read
//!   as "no access yet" (a resource just made), so that its making never writes it.
//! - **The judgment, before any native call**: the passes are judged in their order. In a pass,
//!   each access once, in its order, against its record as it stands before the pass, the first
//!   refused naming its index; its use of the record gathered beside the record, the record put at
//!   the head of the records the pass touched at its first access in it. Then each record the pass
//!   touched is written once, with the value of the submission not yet known: a later pass of the
//!   same submission is judged against it. A read is ordered after the writer alone; a write after
//!   the reads of the writer's own pass and after each reading queue since, or after the writer
//!   when no read came since. A record is saved once per submission before its first write; a
//!   refusal, or a failure of the submission before its commit, puts back every record saved.
//!   Once the submission is committed, the value it signals takes the place of the one not yet
//!   known.
//! - **The resources that share one memory (aliases) are not held**: each has its record (P168),
//!   the search of the resources of one range being `metal-pont-L2`'s (DEC-253).
//!
//! **Cost per image**: per declared access, one read of its object (by its rank, without touching
//! the shared count), the read of its record (one line of memory or two), at most four comparisons
//! of masks, at most one comparison of value per reading queue against the waits, and three or
//! four words of its use written; per record a pass touches, its record written once; per record
//! touched first in the submission, twelve words saved. Linear in the accesses, never in their
//! square. No allocation, no lock.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_alloc::{zeroed_atomics_u32, zeroed_atomics_u64};
use t3dd_base::{high_half, low_half, word_of_halves};
use t3dd_collections::RankStock;

pub use t3dd_gpu_words::{AccessMask, QueueRole, StageMask};

use crate::BridgeError;
use crate::device::BridgeDevice;
use crate::memory::NativeObject;
use crate::table::NativeSlot;

/// The logical queue of the rank `rank` a record holds in its bits of a queue ([`QUEUE_MASK`]):
/// every such rank names one of the logical queues. The rank is read through the mask, which it
/// already fits: the index is known in bounds, and no check is paid per access judged.
fn queue_of(rank: u8) -> QueueRole {
    QueueRole::ALL[usize::from(rank) & QUEUE_MASK as usize]
}

// Two bits of a queue name every logical queue, and only them.
const _: () = assert!(QUEUE_MASK as usize + 1 == QueueRole::COUNT);

/// A declared access of a pass to a resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessEntry {
    /// The buffer or the texture.
    pub resource: NativeSlot,
    /// The stages that access it.
    pub stages: StageMask,
    /// The accesses.
    pub access: AccessMask,
    /// Whether the pass writes it.
    pub write: bool,
}

/// The last access of a resource a declared access was not ordered after, as its record holds it:
/// what `gpu.cut_missing` names beside the access declared (§3.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastAccess {
    /// The logical queue of its pass.
    pub queue: QueueRole,
    /// The value its submission signaled; `PENDING` (`u64::MAX`) for an access of the very
    /// submission being judged, whose value is not known yet (no wait reaches it).
    pub value: u64,
    /// Its stages: of the writer, or the stages read on that queue since it.
    pub stages: StageMask,
    /// Its accesses (none for reads, which the record keeps by their stages).
    pub access: AccessMask,
    /// Whether it wrote.
    pub write: bool,
}

/// A cut at the border of a pass (`Stages { before, after, before_access, after_access }`, §3.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutEntry {
    /// The stages waited for.
    pub before: StageMask,
    /// The stages that wait.
    pub after: StageMask,
    /// The accesses made visible.
    pub before_access: AccessMask,
    /// The accesses they are made visible to.
    pub after_access: AccessMask,
}

/// A wait of the submission: a logical queue, and the value it is waited at. The values are those
/// the boundary signals for the submissions of that queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitEntry {
    /// The queue waited for.
    pub queue: QueueRole,
    /// The value.
    pub value: u64,
}

/// A pass of a submission: its queue, and how many declared accesses and cuts at its border it
/// takes, in order, after those of the passes before it (`docs/design/gpu.md` amendment 77 line
/// 7 (c)): a flat form a caller keeps in a place reserved once, without a lifetime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassEntry {
    /// Its logical queue.
    pub queue: QueueRole,
    /// Its declared accesses, taken from [`SubmitEntry::accesses`].
    pub accesses: u32,
    /// The cuts at its border, taken from [`SubmitEntry::cuts`], joined into one as the boundary
    /// writes them.
    pub cuts: u32,
}

/// What a submission declares: its passes, in their order, their accesses and their cuts pass
/// after pass, and its waits.
#[derive(Debug, Clone, Copy)]
pub struct SubmitEntry<'a> {
    /// Its passes.
    pub passes: &'a [PassEntry],
    /// The declared accesses of its passes, pass after pass.
    pub accesses: &'a [AccessEntry],
    /// The cuts at the borders of its passes, pass after pass.
    pub cuts: &'a [CutEntry],
    /// Its waits.
    pub waits: &'a [WaitEntry],
}

impl SubmitEntry<'static> {
    /// Nothing declared: nothing judged, no record written.
    pub const NONE: Self = Self {
        passes: &[],
        accesses: &[],
        cuts: &[],
        waits: &[],
    };
}

impl<'a> SubmitEntry<'a> {
    /// Each pass with its accesses and its cuts; `None` once the counts pass beyond the arrays
    /// (a description refused whole).
    fn each_pass(
        &self,
    ) -> impl Iterator<Item = Option<(QueueRole, &'a [AccessEntry], &'a [CutEntry])>> + 'a {
        let (mut accesses, mut cuts) = (self.accesses, self.cuts);
        self.passes.iter().map(move |pass| {
            let (own_accesses, rest) =
                accesses.split_at_checked(usize::try_from(pass.accesses).ok()?)?;
            accesses = rest;
            let (own_cuts, rest) = cuts.split_at_checked(usize::try_from(pass.cuts).ok()?)?;
            cuts = rest;
            Some((pass.queue, own_accesses, own_cuts))
        })
    }
}

/// The check asked at the reservation (`gpu.validate.declared_accesses`,
/// `gpu.validate.access_memory_permille`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessCheck {
    /// Turned off: no table, nothing judged.
    Off,
    /// Turned on, its table of records reserved at this thousandth of the budget of the memory.
    On {
        /// The thousandths of the budget; 1 to 1000.
        memory_permille: u16,
        /// The native queue that serves each logical queue, by the index of the logical queue
        /// (`QueueMap`, §3.9): known at the opening of the realization, given once here.
        queues: [crate::queue::NativeQueue; QueueRole::COUNT],
    },
}

/// What a reservation made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessCheckReport {
    /// The records of the table.
    pub records: u32,
    /// The bytes it holds of the processor's memory, at most, once its pages are touched.
    pub bytes: u64,
}

/// Fixed (structure): the words of a record for each reading queue: the value of its last read,
/// then the stages read.
const WORDS_PER_READER: usize = 2;

/// Fixed (structure): the words of a record of access: the writer (its value, its stages and
/// accesses, its flags and the serial of the submission that saved it), its owner, and per
/// logical queue the value of its last read and the stages read. 96 bytes.
const RECORD_WORDS: usize = READERS + WORDS_PER_READER * QueueRole::COUNT;

/// Fixed (structure): the bytes of a record (§3.9: a number of form, not a setting).
pub const ACCESS_RECORD_BYTES: u64 = (RECORD_WORDS * size_of::<u64>()) as u64;

/// Fixed (format): the word of the value of the writer.
const WRITER_VALUE: usize = 0;
/// Fixed (format): the word of the stages (low half) and the accesses (high half) of the writer.
const WRITER_BITS: usize = 1;
/// Fixed (format): the word of the flags: whether a writer is known (bit 0), its queue (bits 1 and
/// 2), the mask of the reading queues (bits 3 to 6), the serial of the submission that last saved
/// the record (from bit [`SERIAL_SHIFT`]).
const FLAGS: usize = 2;
/// Fixed (format): the word of the resource the record belongs to, its slot packed; zero for none.
const OWNER: usize = 3;
/// Fixed (format): the first word of the readers: per queue, the value of its last read, then its
/// stages read (low half) and, on the line of the queue of the writer, the stages the writer's own
/// pass read (high half).
const READERS: usize = 4;

/// Fixed (format): a writer is known.
const HAS_WRITER: u64 = 1;
/// Fixed (format): where the queue of the writer starts in the flags.
const WRITER_QUEUE_SHIFT: u32 = 1;
/// Fixed (format): where the mask of the reading queues starts in the flags.
const READERS_SHIFT: u32 = 3;
/// Fixed (format): the bits of a queue, and of the mask of the queues.
const QUEUE_MASK: u64 = 0b11;
const READERS_MASK: u64 = (1 << QueueRole::COUNT) - 1;
/// Fixed (format): where the serial starts in the flags.
const SERIAL_SHIFT: u32 = 8;

/// Fixed (format): the value of an access of the submission being judged, not yet known: no wait
/// reaches it, so an access of another queue in the same submission is refused.
pub(crate) const PENDING: u64 = u64::MAX;

/// Fixed (standard): the thousandths of a whole.
const PERMILLE: u64 = 1000;

/// Fixed (structure): the bytes one record holds in all: itself, its saved copy, the index of that
/// copy (the copies of a submission being judged, `AccessTable::save`), its link in the stock of
/// the free records (`RankStock`, one word of 32 bits a rank), and the words of the use the pass
/// being judged makes of it (`AccessTable::gather`).
const BYTES_PER_RECORD: u64 = 2 * ACCESS_RECORD_BYTES
    + (PASS_WORDS * size_of::<u64>()) as u64
    + (SMALL_WORDS_PER_RECORD * size_of::<u32>()) as u64;

/// Fixed (structure): the words of the use the pass being judged makes of a record, gathered access
/// by access while the records stand as before the pass: the stamp of that pass, the resource, the
/// stages and accesses written, the stages read and the next record the pass touched.
const PASS_WORDS: usize = 4;
/// Fixed (format): the word of the stamp of the pass whose use the words hold.
const PASS_STAMP: usize = 0;
/// Fixed (format): the word of the resource, its slot packed.
const PASS_OWNER: usize = 1;
/// Fixed (format): the word of the stages written (low half) and the accesses written (high half).
const PASS_WRITES: usize = 2;
/// Fixed (format): the word of the stages read (low half) and the next record the pass touched
/// (high half, [`NO_RECORD`] for none).
const PASS_READS: usize = 3;
/// Fixed (format): no record: the end of the records a pass touched.
const NO_RECORD: u32 = u32::MAX;

/// Fixed (structure): the words of 32 bits a record holds beside its twelve: the index of its
/// saved copy, and its link in the stock of the free records.
const SMALL_WORDS_PER_RECORD: usize = 2;

/// The records a table of `permille` thousandths of a budget of `budget` bytes holds, its saved
/// copies counted, at most `resources` (the buffers and the textures of the device): the one rule
/// of the capacity, so that the setting is the true ceiling of the memory.
fn record_capacity(budget: u64, permille: u64, resources: u64) -> u32 {
    let share = budget / PERMILLE * permille;
    let records = (share / BYTES_PER_RECORD).min(resources);
    t3dd_base::saturated_u32_of(records)
}

/// The state of a record, read whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Record {
    writer: Option<Writer>,
    readers: u8,
    reads: [(u64, u32); QueueRole::COUNT],
}

/// The last writer of a resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Writer {
    queue: u8,
    value: u64,
    /// The stages of its writes.
    stages: u32,
    access: u32,
    /// The stages its own pass read the resource by: nothing orders them before its writes, so a
    /// later write is ordered after them too; a later read is not.
    reads: u32,
}

/// The cut at the border of a pass, its cuts joined.
#[derive(Debug, Clone, Copy, Default)]
struct JoinedCut {
    before: u32,
    after: u32,
    before_access: u32,
    after_access: u32,
}

impl JoinedCut {
    fn of(cuts: &[CutEntry]) -> Self {
        cuts.iter().fold(Self::default(), |joined, cut| Self {
            before: joined.before | cut.before.0,
            after: joined.after | cut.after.0,
            before_access: joined.before_access | cut.before_access.0,
            after_access: joined.after_access | cut.after_access.0,
        })
    }

    /// Whether it orders `stages` before `waiting` (and, when `accesses` is given, makes those
    /// accesses visible to `waiting_access`).
    fn covers(self, stages: u32, waiting: u32, accesses: Option<(u32, u32)>) -> bool {
        let ordered = stages & !self.before == 0 && waiting & !self.after == 0;
        let visible = accesses.is_none_or(|(made, read)| {
            made & !self.before_access == 0 && read & !self.after_access == 0
        });
        ordered && visible
    }
}

/// The first word of the line of the reading queue `queue` in a record: the value of its last read,
/// then its stages read.
const fn reader_word(queue: usize) -> usize {
    READERS + WORDS_PER_READER * queue
}

/// Whether `waits` waits `queue` at `value` or later.
fn waited(waits: &[WaitEntry], queue: u8, value: u64) -> bool {
    waits
        .iter()
        .any(|wait| wait.queue.byte() == queue && wait.value >= value)
}

/// The table of the records, reserved once.
#[derive(Debug)]
pub(crate) struct AccessTable {
    /// The records, twelve words each, asked of the allocator at zero: a page is given once a
    /// record of it is touched.
    words: Box<[AtomicU64]>,
    /// The free records.
    stock: RankStock,
    capacity: u32,
    /// The token of the one writer.
    token: AtomicBool,
    /// The serial of the last submission judged: a record saved by it is not saved again.
    serial: AtomicU64,
    /// The records saved by the submission being judged, twelve words each, in the order saved.
    saved_words: Box<[AtomicU64]>,
    /// The index of each record saved.
    saved_records: Box<[AtomicU32]>,
    /// How many are saved.
    saved: AtomicU32,
    /// The use the pass being judged makes of each record, [`PASS_WORDS`] words a record, asked of
    /// the allocator at zero (a stamp of zero is no pass).
    pass_words: Box<[AtomicU64]>,
    /// The stamp of the last pass judged: words of another stamp are of an earlier pass.
    stamp: AtomicU64,
    /// The index of the native queue that serves each logical queue (`QueueMap`, §3.9), given at
    /// the reservation.
    queues: [usize; QueueRole::COUNT],
}

impl AccessTable {
    fn new(capacity: u32, queues: [usize; QueueRole::COUNT]) -> Result<Self, BridgeError> {
        let words_count = (capacity as usize)
            .checked_mul(RECORD_WORDS)
            .ok_or(BridgeError::InvalidDescription)?;
        let refused = |_| BridgeError::ProcessorMemoryRefused {
            bytes: u64::from(capacity).saturating_mul(ACCESS_RECORD_BYTES),
        };
        Ok(Self {
            words: zeroed_atomics_u64(words_count).map_err(refused)?,
            stock: RankStock::new(capacity).map_err(refused)?,
            capacity,
            token: AtomicBool::new(false),
            serial: AtomicU64::new(0),
            saved_words: zeroed_atomics_u64(words_count).map_err(refused)?,
            saved_records: zeroed_atomics_u32(capacity as usize).map_err(refused)?,
            saved: AtomicU32::new(0),
            pass_words: zeroed_atomics_u64(
                (capacity as usize)
                    .checked_mul(PASS_WORDS)
                    .ok_or(BridgeError::InvalidDescription)?,
            )
            .map_err(refused)?,
            stamp: AtomicU64::new(0),
            queues,
        })
    }

    /// The index of the native queue that serves the logical queue `queue`: every logical queue
    /// has one, the type naming the four alone.
    fn served(&self, queue: QueueRole) -> usize {
        self.queues[queue.rank()]
    }

    /// The bytes the table holds at most.
    fn bytes(&self) -> u64 {
        let words = (self.words.len() + self.saved_words.len() + self.pass_words.len())
            * size_of::<AtomicU64>();
        // The indexes of the saved copies, and the links of the stock, a word of 32 bits a record.
        let indexes = SMALL_WORDS_PER_RECORD * self.saved_records.len() * size_of::<AtomicU32>();
        let bytes = words + indexes;
        bytes as u64
    }

    fn word(&self, record: u32, word: usize) -> &AtomicU64 {
        &self.words[record as usize * RECORD_WORDS + word]
    }

    fn pass_word(&self, record: u32, word: usize) -> &AtomicU64 {
        &self.pass_words[record as usize * PASS_WORDS + word]
    }

    /// The stamp of a pass about to be judged, never given before.
    fn next_stamp(&self) -> u64 {
        // Held by the holder of the token alone: `Relaxed`.
        let stamp = self.stamp.load(Ordering::Relaxed).wrapping_add(1);
        self.stamp.store(stamp, Ordering::Relaxed);
        stamp
    }

    /// Adds `access` of the resource `owner` to the use the pass `stamp` makes of `record`; at its
    /// first access in the pass, the record is put at the head of the records the pass touched,
    /// whose head was `touched`. The new head.
    fn gather(
        &self,
        record: u32,
        owner: u64,
        stamp: u64,
        access: &AccessEntry,
        touched: u32,
    ) -> u32 {
        let (stamp_word, writes, reads) = (
            self.pass_word(record, PASS_STAMP),
            self.pass_word(record, PASS_WRITES),
            self.pass_word(record, PASS_READS),
        );
        let head = if stamp_word.load(Ordering::Relaxed) == stamp {
            touched
        } else {
            stamp_word.store(stamp, Ordering::Relaxed);
            self.pass_word(record, PASS_OWNER)
                .store(owner, Ordering::Relaxed);
            writes.store(0, Ordering::Relaxed);
            reads.store(word_of_halves(0, touched), Ordering::Relaxed);
            record
        };
        let (stages, accesses) = (access.stages.0, access.access.0);
        // The holder of the token alone writes them: a read and a write, no exchange.
        let (word, added) = if access.write {
            (writes, word_of_halves(stages, accesses))
        } else {
            (reads, word_of_halves(stages, 0))
        };
        word.store(word.load(Ordering::Relaxed) | added, Ordering::Relaxed);
        head
    }

    /// The resource of `record`, the use the pass gathered of it, and the next record it touched.
    fn gathered(&self, record: u32) -> (u64, PassUse, u32) {
        let writes = self.pass_word(record, PASS_WRITES).load(Ordering::Relaxed);
        let reads = self.pass_word(record, PASS_READS).load(Ordering::Relaxed);
        let used = PassUse {
            write_stages: low_half(writes),
            write_access: high_half(writes),
            read_stages: low_half(reads),
        };
        let owner = self.pass_word(record, PASS_OWNER).load(Ordering::Relaxed);
        (owner, used, high_half(reads))
    }

    /// The state of `record` for the resource `owner`, and the serial of the submission that last
    /// saved it; `None` when the record belongs to another (a resource just made), read as "no
    /// access yet", not saved by this submission. The holder of the token alone writes records:
    /// `Relaxed`.
    fn read(&self, record: u32, owner: u64) -> Option<(Record, u64)> {
        if self.word(record, OWNER).load(Ordering::Relaxed) != owner {
            return None;
        }
        let flags = self.word(record, FLAGS).load(Ordering::Relaxed);
        let writer = (flags & HAS_WRITER != 0).then(|| {
            let bits = self.word(record, WRITER_BITS).load(Ordering::Relaxed);
            let queue = ((flags >> WRITER_QUEUE_SHIFT) & QUEUE_MASK) as u8;
            let line = self
                .word(record, reader_word(usize::from(queue)) + 1)
                .load(Ordering::Relaxed);
            Writer {
                queue,
                value: self.word(record, WRITER_VALUE).load(Ordering::Relaxed),
                stages: low_half(bits),
                access: high_half(bits),
                reads: high_half(line),
            }
        });
        let mut reads = [(0, 0); QueueRole::COUNT];
        for (queue, read) in reads.iter_mut().enumerate() {
            *read = (
                self.word(record, reader_word(queue))
                    .load(Ordering::Relaxed),
                low_half(
                    self.word(record, reader_word(queue) + 1)
                        .load(Ordering::Relaxed),
                ),
            );
        }
        let state = Record {
            writer,
            readers: ((flags >> READERS_SHIFT) & READERS_MASK) as u8,
            reads,
        };
        Some((state, flags >> SERIAL_SHIFT))
    }

    /// Writes `state` in `record`, for `owner`, saved by the submission `serial`: whole when
    /// `only_reader` is `None` (a write, or a record taken by its resource), else the line of that
    /// reading queue and the flags alone, the rest of the record being the resource's already.
    fn write(
        &self,
        record: u32,
        owner: u64,
        state: &Record,
        serial: u64,
        only_reader: Option<usize>,
    ) {
        let mut flags = (u64::from(state.readers) << READERS_SHIFT) | (serial << SERIAL_SHIFT);
        if let Some(writer) = state.writer {
            flags |= HAS_WRITER | (u64::from(writer.queue) << WRITER_QUEUE_SHIFT);
        }
        let mut write_reader = |queue: usize| {
            let (value, stages) = state.reads[queue];
            let writer_reads = state
                .writer
                .filter(|writer| usize::from(writer.queue) == queue)
                .map_or(0, |writer| writer.reads);
            self.word(record, reader_word(queue))
                .store(value, Ordering::Relaxed);
            self.word(record, reader_word(queue) + 1)
                .store(word_of_halves(stages, writer_reads), Ordering::Relaxed);
        };
        match only_reader {
            Some(queue) => write_reader(queue),
            None => {
                if let Some(writer) = state.writer {
                    self.word(record, WRITER_VALUE)
                        .store(writer.value, Ordering::Relaxed);
                    self.word(record, WRITER_BITS).store(
                        word_of_halves(writer.stages, writer.access),
                        Ordering::Relaxed,
                    );
                }
                (0..QueueRole::COUNT).for_each(&mut write_reader);
                self.word(record, OWNER).store(owner, Ordering::Relaxed);
            }
        }
        self.word(record, FLAGS).store(flags, Ordering::Relaxed);
    }

    /// Saves `record`, last saved by the submission `saved_by` (none for a record taken by its
    /// resource, which this submission has not written), before its first write of the submission
    /// `serial`; once only.
    fn save(&self, record: u32, saved_by: Option<u64>, serial: u64) {
        if saved_by == Some(serial) {
            return;
        }
        let index = self.saved.load(Ordering::Relaxed);
        // A record is saved once per submission, and there are `capacity` of them: room holds.
        let Some(slot) = self.saved_records.get(index as usize) else {
            return;
        };
        slot.store(record, Ordering::Relaxed);
        let base = index as usize * RECORD_WORDS;
        for word in 0..RECORD_WORDS {
            let value = self.word(record, word).load(Ordering::Relaxed);
            self.saved_words[base + word].store(value, Ordering::Relaxed);
        }
        self.saved.store(index + 1, Ordering::Relaxed);
    }

    /// Puts back every record the submission saved.
    fn put_back(&self) {
        let count = self.saved.swap(0, Ordering::Relaxed);
        for index in 0..count as usize {
            let record = self.saved_records[index].load(Ordering::Relaxed);
            let base = index * RECORD_WORDS;
            for word in 0..RECORD_WORDS {
                let value = self.saved_words[base + word].load(Ordering::Relaxed);
                self.word(record, word).store(value, Ordering::Relaxed);
            }
        }
    }

    /// Gives `value` to every access of the submission saved, in place of the value not yet known.
    fn fill(&self, value: u64) {
        let count = self.saved.swap(0, Ordering::Relaxed);
        for index in 0..count as usize {
            let record = self.saved_records[index].load(Ordering::Relaxed);
            for word in core::iter::once(WRITER_VALUE).chain((0..QueueRole::COUNT).map(reader_word))
            {
                let slot = self.word(record, word);
                if slot.load(Ordering::Relaxed) == PENDING {
                    slot.store(value, Ordering::Relaxed);
                }
            }
        }
    }
}

/// The record a buffer or a texture holds from its making to its release: given back when the
/// object dies, after the GPU is done with it (§3.12).
#[derive(Debug)]
pub(crate) struct AccessLease {
    table: Arc<AccessTable>,
    record: u32,
    /// The slot of the resource, packed: what its record says it belongs to.
    owner: u64,
}

impl Drop for AccessLease {
    /// The record goes back to the stock; its words are left as they are: its next resource reads
    /// it as "no access yet", its owner being another.
    fn drop(&mut self) {
        self.table.stock.give_back(self.record);
    }
}

/// Fixed (structure): a state of the reservation of a device: none made yet.
const OPEN: u8 = 0;
/// Fixed (structure): a state of the reservation: none is taken any more, a buffer or a texture
/// having been made before any, or the check turned off at its reservation.
const CLOSED: u8 = 1;
/// Fixed (structure): a state of the reservation: the table is reserved, every buffer and texture
/// made takes a record.
const RESERVED: u8 = 2;

/// What a device holds of the check: whether, and its table.
#[derive(Debug, Default)]
pub(crate) struct AccessHome {
    state: AtomicU8,
    table: OnceLock<Arc<AccessTable>>,
}

impl AccessHome {
    /// The table, once reserved.
    fn reserved(&self) -> Option<&Arc<AccessTable>> {
        // `Acquire`: pairs with the `Release` of the reservation, after the table was set.
        if self.state.load(Ordering::Acquire) == RESERVED {
            self.table.get()
        } else {
            None
        }
    }

    /// The record of a buffer or a texture made in `slot`, before its native object is made:
    /// none while no table is reserved (and no reservation is taken after this); refused by its
    /// name when the table is full (`gpu.access_records_full`), so that a full table costs no
    /// native call. One atomic read, then one take of the stock. Off the image.
    pub(crate) fn lease(&self, slot: NativeSlot) -> Result<Option<AccessLease>, BridgeError> {
        // A creation before any reservation: no reservation is taken after it. A reservation
        // that came first is read by the `Acquire` of the exchange, which fails then.
        let _ = self
            .state
            .compare_exchange(OPEN, CLOSED, Ordering::AcqRel, Ordering::Acquire);
        let Some(table) = self.reserved() else {
            return Ok(None);
        };
        let record = table.stock.take().ok_or(BridgeError::AccessRecordsFull {
            capacity: table.capacity,
        })?;
        Ok(Some(AccessLease {
            table: Arc::clone(table),
            record,
            owner: slot.packed(),
        }))
    }

    /// A table of `capacity` records, for the tests that fill it.
    #[cfg(test)]
    pub(crate) fn reserve_records(&self, capacity: u32) -> Result<AccessCheckReport, BridgeError> {
        self.reserve_table(capacity, [0; QueueRole::COUNT])
    }

    /// Reserves the table of `capacity` records: refused for none, once a buffer or a texture was
    /// made, or once a reservation was made (`gpu.invalid_description`).
    fn reserve_table(
        &self,
        capacity: u32,
        queues: [usize; QueueRole::COUNT],
    ) -> Result<AccessCheckReport, BridgeError> {
        // A table of no record would refuse every buffer and texture: refused itself.
        if capacity == 0 || self.state.load(Ordering::Acquire) != OPEN {
            return Err(BridgeError::InvalidDescription);
        }
        let table = Arc::new(AccessTable::new(capacity, queues)?);
        let report = AccessCheckReport {
            records: capacity,
            bytes: table.bytes(),
        };
        self.table
            .set(table)
            .map_err(|_| BridgeError::InvalidDescription)?;
        // `Release`: the table is set before the state says it is reserved. A creation that came
        // meanwhile wins: the table stays unused.
        self.state
            .compare_exchange(OPEN, RESERVED, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| BridgeError::InvalidDescription)?;
        Ok(report)
    }
}

/// A submission judged, its records written with the value not yet known: committed with the value
/// its submission signals, or, let go, every record put back. Holds the token of the table.
#[derive(Debug)]
pub(crate) struct Judged<'t> {
    table: &'t AccessTable,
}

impl Judged<'_> {
    /// The submission is committed and signals `value`: its accesses take it, and the token goes.
    pub(crate) fn commit(self, value: u64) {
        self.table.fill(value);
        // `Drop` gives the token back; nothing is left to put back.
    }
}

impl Drop for Judged<'_> {
    /// Puts back what a submission not committed wrote, and gives the token back. `Release`: the
    /// next holder sees the records.
    fn drop(&mut self) {
        self.table.put_back();
        self.table.token.store(false, Ordering::Release);
    }
}

impl BridgeDevice {
    /// Reserves the table of the check of the declared accesses (`reserve_access_check`; §3.9,
    /// F2; amendment 62 line 5 (d), amendment 65 line 13 (a)), once, after the opening and before
    /// the first buffer or texture made. [`AccessCheck::On`] gives the thousandths of the budget of
    /// the memory of the device the table takes, and the native queue that serves each logical
    /// queue (`QueueMap`, §3.9), each a queue of this device (`gpu.unknown_queue`). Refused by
    /// `gpu.invalid_description`: after a buffer or a texture was made, for a second reservation,
    /// for a thousandth outside 1 to 1000, or for a share that holds no record. Its capacity is
    /// the budget times the thousandths over the bytes a record holds in all (`record_capacity`:
    /// itself, its saved copy, the words of the use a pass makes of it, the index of its copy and
    /// its link in the stock), at most the buffers and the textures the device holds
    /// (`gpu.objects.*`): the setting is the true ceiling of the memory, which the report says.
    /// [`AccessCheck::Off`] reserves nothing, and nothing is judged; it is accepted once the
    /// reservation is closed, refused once a table is reserved. Without a reservation nothing is
    /// judged either, as with the check turned off. Off the image: it allocates the table, whose
    /// pages are given once touched.
    pub fn reserve_access_check(
        &self,
        check: AccessCheck,
    ) -> Result<AccessCheckReport, BridgeError> {
        let home = self.access_home();
        match check {
            AccessCheck::Off => {
                // Closed already (a creation came, or the check was turned off) is what turning it
                // off asks; reserved, it is too late.
                match home
                    .state
                    .compare_exchange(OPEN, CLOSED, Ordering::AcqRel, Ordering::Acquire)
                {
                    Ok(_) | Err(CLOSED) => Ok(AccessCheckReport {
                        records: 0,
                        bytes: 0,
                    }),
                    Err(_) => Err(BridgeError::InvalidDescription),
                }
            }
            AccessCheck::On {
                memory_permille,
                queues,
            } => {
                let permille = u64::from(memory_permille);
                if permille == 0 || permille > PERMILLE {
                    return Err(BridgeError::InvalidDescription);
                }
                let queues = queues.map(|queue| queue.index());
                for queue in queues {
                    self.timelines().queue(queue)?;
                }
                let resources = u64::try_from(self.object_counts().resources()).unwrap_or(u64::MAX);
                home.reserve_table(
                    record_capacity(self.memory_budget().budget_bytes, permille, resources),
                    queues,
                )
            }
        }
    }

    /// Judges `declared` (§3.9), before any native call of the submission made on the native queue
    /// `native` with the native waits `native_waits`: nothing for an entry that declares nothing,
    /// or without a table reserved. Refused, every record put back (`gpu.invalid_description`): a
    /// pass of a logical queue served by another native queue than the
    /// batches'; an access of no stage or no access; a cut of no stage on a side; a wait declared
    /// without a native wait of the submission at that value or later, on the native queue of its
    /// logical queue. A resource of another device (`gpu.wrong_device`), a slot not of the live
    /// generation of its rank (`gpu.stale_handle`), what is neither a buffer nor a texture
    /// (`gpu.usage_mismatch`). Each pass in its order; in a pass, each access once, in its order,
    /// against its record as it stands before the pass, so that two accesses of one resource in
    /// one pass are both judged against what came before it; then each record the pass touched
    /// written once. An access not ordered after the last one by the cut at the border of its pass
    /// or by a wait of the submission is refused (`gpu.cut_missing`: the pass, the index of the
    /// first such access in the pass, and the last access). A buffer or a texture without a record
    /// (made by the boundary, the image of a layer) is not judged. Linear in the accesses. The
    /// token of the table is held from here to the commit of the submission, or its failure
    /// (`gpu.queue_busy` while another holds it, nothing touched).
    pub(crate) fn judge<'d>(
        &'d self,
        declared: &SubmitEntry<'_>,
        native: usize,
        native_waits: &[crate::queue::NativeWait],
    ) -> Result<Option<Judged<'d>>, BridgeError> {
        if declared.passes.is_empty() {
            return Ok(None);
        }
        let Some(table) = self.access_home().reserved() else {
            return Ok(None);
        };
        // What the queues ask, before the token: a refusal here touches nothing.
        for pass in declared.each_pass() {
            let Some((queue, accesses, cuts)) = pass else {
                return Err(BridgeError::InvalidDescription);
            };
            if table.served(queue) != native
                || cuts.iter().any(|cut| cut.before.0 == 0 || cut.after.0 == 0)
                || accesses
                    .iter()
                    .any(|access| access.stages.0 == 0 || access.access.0 == 0)
            {
                return Err(BridgeError::InvalidDescription);
            }
        }
        for wait in declared.waits {
            let served = table.served(wait.queue);
            let met = native_waits.iter().any(|native_wait| {
                native_wait.queue.index() == served && native_wait.value >= wait.value
            });
            if !met {
                return Err(BridgeError::InvalidDescription);
            }
        }
        // `Acquire`: pairs with the `Release` of the last holder; the records it wrote are seen.
        if table
            .token
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return Err(BridgeError::QueueBusy);
        }
        let judged = Judged { table };
        let serial =
            table.serial.load(Ordering::Relaxed).wrapping_add(1) & (u64::MAX >> SERIAL_SHIFT);
        table.serial.store(serial, Ordering::Relaxed);
        for (index, pass) in declared.each_pass().flatten().enumerate() {
            let (queue, accesses, cuts) = pass;
            let queue = queue.byte();
            let cut = JoinedCut::of(cuts);
            let stamp = table.next_stamp();
            // Each access once, in its order, judged against its record as it stands before the
            // pass (nothing is written until the pass is judged whole), its use gathered beside
            // the record: the first refused is the first in the pass.
            let mut touched = NO_RECORD;
            for (place, access) in accesses.iter().enumerate() {
                #[cfg(test)]
                tests::count_access_read();
                let Some(record) = self.record_of(access.resource)? else {
                    continue;
                };
                let owner = access.resource.packed();
                let state = table
                    .read(record, owner)
                    .map(|(state, _)| state)
                    .unwrap_or_default();
                if let Err(last) = ordered(&state, access, queue, cut, declared.waits) {
                    return Err(BridgeError::CutMissing {
                        pass: t3dd_base::saturated_u32(index),
                        access: t3dd_base::saturated_u32(place),
                        last,
                    });
                }
                touched = table.gather(record, owner, stamp, access, touched);
            }
            // Then each record the pass touched, once: the use of the pass noted, written whole.
            while touched != NO_RECORD {
                let record = touched;
                let (owner, used, next) = table.gathered(record);
                let held = table.read(record, owner);
                let mut state = held.map(|(state, _)| state).unwrap_or_default();
                note(&mut state, used, queue);
                table.save(record, held.map(|(_, saved_by)| saved_by), serial);
                let only_reader = (held.is_some() && !used.writes()).then_some(usize::from(queue));
                table.write(record, owner, &state, serial, only_reader);
                touched = next;
            }
        }
        Ok(Some(judged))
    }

    /// The record of the buffer or the texture of `slot`: none for one without (made by the
    /// boundary, the image of a layer); refused for a slot of another device
    /// (`gpu.wrong_device`), not of the live generation of its rank, whatever its object
    /// (`gpu.stale_handle`), or naming what is neither a buffer nor a texture
    /// (`gpu.usage_mismatch`).
    fn record_of(&self, slot: NativeSlot) -> Result<Option<u32>, BridgeError> {
        if slot.device() != self.id().tag() {
            return Err(BridgeError::WrongDevice);
        }
        self.table().same_generation(slot)?;
        self.table().with_object(slot.rank(), |object| {
            let lease = match object {
                Some(NativeObject::Buffer(buffer)) => buffer.access.as_ref(),
                Some(NativeObject::Texture(texture)) => texture.access.as_ref(),
                Some(NativeObject::LayerTexture(_)) => None,
                Some(_) => return Err(BridgeError::UsageMismatch),
                None => return Err(BridgeError::StaleHandle),
            };
            match lease {
                Some(lease) if lease.owner == slot.packed() => Ok(Some(lease.record)),
                Some(_) => Err(BridgeError::StaleHandle),
                None => Ok(None),
            }
        })
    }
}

/// Whether `access` of a pass of `queue` is ordered after what `state` holds, by the cut at the
/// border of its pass or by the waits of the submission (§3.9, "La règle exacte"): the last access
/// it is not ordered after, if any. A read is ordered after the writer alone (two reads ask
/// nothing). A write is ordered after the reads of the writer's own pass, which nothing orders
/// before its writes, and after each reading queue since; with no read since, after the writer
/// itself (a read since was ordered after the writer, so the write is too).
fn ordered(
    state: &Record,
    access: &AccessEntry,
    queue: u8,
    cut: JoinedCut,
    waits: &[WaitEntry],
) -> Result<(), LastAccess> {
    let (stages, accesses) = (access.stages.0, access.access.0);
    // Ordered after `last`: by the cut on its queue, by a wait of the submission on another.
    let after = |last: LastAccess| {
        let held = if last.queue.byte() == queue {
            let written = last.write.then_some((last.access.0, accesses));
            cut.covers(last.stages.0, stages, written)
        } else {
            waited(waits, last.queue.byte(), last.value)
        };
        if held { Ok(()) } else { Err(last) }
    };
    if let Some(writer) = state.writer {
        if !access.write || state.readers == 0 {
            after(LastAccess {
                queue: queue_of(writer.queue),
                value: writer.value,
                stages: StageMask(writer.stages),
                access: AccessMask(writer.access),
                write: true,
            })?;
        }
        if access.write && writer.reads != 0 {
            after(LastAccess {
                queue: queue_of(writer.queue),
                value: writer.value,
                stages: StageMask(writer.reads),
                access: AccessMask(0),
                write: false,
            })?;
        }
    }
    if !access.write {
        return Ok(());
    }
    QueueRole::ALL
        .into_iter()
        .filter(|reader| state.readers & (1 << reader.rank()) != 0)
        .try_for_each(|reader| {
            let (value, read_stages) = state.reads[reader.rank()];
            after(LastAccess {
                queue: reader,
                value,
                stages: StageMask(read_stages),
                access: AccessMask(0),
                write: false,
            })
        })
}

/// What a pass does with one resource, its accesses put together: the stages and the accesses it
/// writes by, the stages it reads by.
#[derive(Debug, Clone, Copy, Default)]
struct PassUse {
    write_stages: u32,
    write_access: u32,
    read_stages: u32,
}

impl PassUse {
    /// Whether the pass writes the resource: every declared access has a stage.
    fn writes(self) -> bool {
        self.write_stages != 0
    }
}

/// Notes the use `used` a pass of `queue` makes of a resource in `state`, with the value not yet
/// known: a pass that writes becomes the writer, its stages and accesses those of its writes, the
/// stages of its own reads of the resource kept beside them (a later write is ordered after them
/// too, a later read not), the reads before it cleared; a pass that only reads adds its stages to
/// the line of its queue.
fn note(state: &mut Record, used: PassUse, queue: u8) {
    if used.writes() {
        state.writer = Some(Writer {
            queue,
            value: PENDING,
            stages: used.write_stages,
            access: used.write_access,
            reads: used.read_stages,
        });
        state.readers = 0;
        state.reads = [(0, 0); QueueRole::COUNT];
    } else {
        let read = &mut state.reads[usize::from(queue)];
        read.0 = PENDING;
        read.1 |= used.read_stages;
        state.readers |= 1 << queue;
    }
}

/// For the tests: a submission described pass by pass, laid out into the flat form.
#[cfg(test)]
pub(crate) mod flat {
    use super::{AccessEntry, CutEntry, PassEntry, QueueRole, SubmitEntry, WaitEntry};

    /// A pass described with its own accesses and cuts.
    #[derive(Debug, Clone, Copy)]
    pub(crate) struct Nested<'a> {
        /// Its logical queue.
        pub(crate) queue: QueueRole,
        /// Its declared accesses.
        pub(crate) accesses: &'a [AccessEntry],
        /// The cuts at its border.
        pub(crate) cuts: &'a [CutEntry],
    }

    /// The arrays of a submission laid flat.
    #[derive(Debug, Clone, Default)]
    pub(crate) struct Flat {
        passes: Vec<PassEntry>,
        accesses: Vec<AccessEntry>,
        cuts: Vec<CutEntry>,
        waits: Vec<WaitEntry>,
    }

    impl Flat {
        /// `passes` and `waits`, laid flat.
        pub(crate) fn of(passes: &[Nested<'_>], waits: &[WaitEntry]) -> Self {
            let mut flat = Self::default();
            for pass in passes {
                flat.passes.push(PassEntry {
                    queue: pass.queue,
                    accesses: t3dd_base::saturated_u32(pass.accesses.len()),
                    cuts: t3dd_base::saturated_u32(pass.cuts.len()),
                });
                flat.accesses.extend_from_slice(pass.accesses);
                flat.cuts.extend_from_slice(pass.cuts);
            }
            flat.waits.extend_from_slice(waits);
            flat
        }

        /// It, as the boundary takes it.
        pub(crate) fn entry(&self) -> SubmitEntry<'_> {
            SubmitEntry {
                passes: &self.passes,
                accesses: &self.accesses,
                cuts: &self.cuts,
                waits: &self.waits,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::flat::{Flat, Nested};
    use super::*;
    use crate::common::{allocations, options, paths};
    use crate::device::{OpenedDevice, open};
    use crate::encode::{CommandPool, NativeBatch};
    use crate::epoch::BatchKind;
    use crate::memory::{BufferDesc, BufferUsage, MemoryKind};
    use crate::queue::{ApiPath, NativeWait};
    use crate::test_support::Must;

    /// The thousandths of the budget the check of these tests reserves.
    const TEST_PERMILLE: u16 = 10;

    thread_local! {
        /// The declared accesses the judgments of this thread read, one by one.
        static ACCESSES_READ: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    }

    /// One declared access read by a judgment of this thread.
    pub(super) fn count_access_read() {
        ACCESSES_READ.with(|read| read.set(read.get() + 1));
    }

    /// The service points after which an object retired outside any batch can be given back: its
    /// epoch closed, then reached.
    const SETTLING_SERVICE_POINTS: usize = 4;

    /// The bits of stages and accesses of these tests: any values do, the check compares them.
    const WRITES: StageMask = StageMask(1);
    const READS: StageMask = StageMask(1 << 1);
    const WRITTEN: AccessMask = AccessMask(1);
    const READ: AccessMask = AccessMask(1 << 1);

    /// The cut that makes what `WRITES` wrote visible to `READS`.
    const WRITE_TO_READ: CutEntry = CutEntry {
        before: WRITES,
        after: READS,
        before_access: WRITTEN,
        after_access: READ,
    };

    /// The cut that orders the reads before a write.
    const READ_TO_WRITE: CutEntry = CutEntry {
        before: READS,
        after: WRITES,
        before_access: AccessMask(0),
        after_access: AccessMask(0),
    };

    /// A buffer of these tests.
    const BUFFER: BufferDesc = BufferDesc {
        bytes: 64,
        kind: MemoryKind::Device,
        usage: BufferUsage::COPY_SOURCE,
        upload_ring: false,
    };

    /// The native queues of the logical ones of these tests: the logical queue 1 on the native queue
    /// 1, every other on the native queue 0.
    fn map(device: &crate::device::BridgeDevice) -> [crate::queue::NativeQueue; QueueRole::COUNT] {
        let (first, second) = (device.queue(0).must(), device.queue(1).must());
        [first, second, first, first]
    }

    /// The check of these tests turned on, with the map of their queues.
    fn on(device: &crate::device::BridgeDevice) -> AccessCheck {
        AccessCheck::On {
            memory_permille: TEST_PERMILLE,
            queues: map(device),
        }
    }

    /// A device of one path with the check reserved, and a pool on each of its two queues.
    struct Checked {
        opened: OpenedDevice,
        pools: [CommandPool; 2],
    }

    impl Checked {
        fn new(adapter: u64, api: ApiPath) -> Self {
            let opened = open(adapter, &options(api)).must();
            opened
                .device
                .reserve_access_check(on(&opened.device))
                .must();
            let pools = [0, 1].map(|index| {
                let queue = opened.device.queue(index).must();
                opened.device.create_pool(queue).must()
            });
            Self { opened, pools }
        }

        fn buffer(&self) -> NativeSlot {
            self.opened.device.create_buffer(&BUFFER).must()
        }

        /// A check on `api` of `adapter` with one buffer, its creation serviced: what the
        /// buffer's accesses are checked against.
        fn with_buffer(adapter: u64, api: ApiPath) -> (Self, NativeSlot) {
            let mut checked = Self::new(adapter, api);
            let buffer = checked.buffer();
            checked
                .opened
                .service
                .service(&checked.opened.device)
                .must();
            (checked, buffer)
        }

        /// The value the native queue `index` is at, once submitted: what a wait towards it names.
        fn wait(&self, index: usize, value: u64) -> NativeWait {
            NativeWait {
                queue: self.opened.device.queue(index).must(),
                value,
            }
        }

        fn batch(&mut self, queue: usize) -> NativeBatch {
            self.opened
                .device
                .open_batch(&mut self.pools[queue], BatchKind::Image)
                .must()
        }

        /// Submits an empty batch on the native queue `queue` with `declared` and `waits`: the
        /// value signaled, the GPU awaited and the parts given back; or the refusal, the batch
        /// thrown away.
        fn submit(
            &mut self,
            queue: usize,
            declared: &Flat,
            waits: &[NativeWait],
        ) -> Result<u64, BridgeError> {
            let batch = self.batch(queue);
            let native = batch.queue();
            let mut batches = vec![batch];
            let mut spent = Vec::with_capacity(1);
            let submitted = self.opened.device.submit_declared(
                &mut batches,
                waits,
                &declared.entry(),
                &mut spent,
            );
            for batch in batches.drain(..) {
                self.pools[queue].discard(batch).must();
            }
            if let (Some(spent), Ok(value)) = (spent.pop(), submitted) {
                crate::device::tests::wait_done(&self.opened, native, value);
                self.pools[queue].recycle(spent).must();
            }
            submitted
        }
    }

    /// One pass of the logical queue `queue` declaring `accesses`, with `cuts` at its border.
    fn pass<'a>(queue: u8, accesses: &'a [AccessEntry], cuts: &'a [CutEntry]) -> Nested<'a> {
        Nested {
            queue: QueueRole::from_byte(queue).must(),
            accesses,
            cuts,
        }
    }

    fn write(resource: NativeSlot) -> AccessEntry {
        AccessEntry {
            resource,
            stages: WRITES,
            access: WRITTEN,
            write: true,
        }
    }

    fn read(resource: NativeSlot) -> AccessEntry {
        AccessEntry {
            resource,
            stages: READS,
            access: READ,
            write: false,
        }
    }

    /// The refusal of the first access of the pass `pass`, not ordered after `last`.
    fn missing(pass: u32, last: LastAccess) -> Result<u64, BridgeError> {
        Err(BridgeError::CutMissing {
            pass,
            access: 0,
            last,
        })
    }

    /// The last access a write of `queue` at `value` is.
    fn writer(queue: u8, value: u64) -> LastAccess {
        LastAccess {
            queue: QueueRole::from_byte(queue).must(),
            value,
            stages: WRITES,
            access: WRITTEN,
            write: true,
        }
    }

    /// The last access the reads of `queue` at `value` are.
    fn reader(queue: u8, value: u64) -> LastAccess {
        LastAccess {
            queue: QueueRole::from_byte(queue).must(),
            value,
            stages: READS,
            access: AccessMask(0),
            write: false,
        }
    }

    /// `missing_cut_is_refused_in_production` (§3.9, DEC-241): a pass that reads what the pass
    /// before it wrote on the same queue, without a cut at its border, is refused by
    /// `gpu.cut_missing`, which names the pass and the resource, before any native call, and
    /// nothing of it is kept: the same submission with the cut passes. A cut that orders other
    /// stages, or makes other accesses visible, is refused alike. The check is the same in every
    /// build, the shipped game's included. On each path.
    #[test]
    fn missing_cut_is_refused_in_production() {
        for (adapter, api) in paths() {
            let (mut checked, buffer) = Checked::with_buffer(adapter, api);
            let (writes, reads) = ([write(buffer)], [read(buffer)]);
            let other_stages = CutEntry {
                after: WRITES,
                ..WRITE_TO_READ
            };
            let other_accesses = CutEntry {
                after_access: WRITTEN,
                ..WRITE_TO_READ
            };
            for cuts in [&[][..], &[other_stages], &[other_accesses]] {
                let passes = [pass(0, &writes, &[]), pass(0, &reads, cuts)];
                let declared = Flat::of(&passes, &[]);
                assert_eq!(
                    checked.submit(0, &declared, &[]),
                    missing(1, writer(0, PENDING)),
                    "{api:?}: {cuts:?}"
                );
            }
            let passes = [pass(0, &writes, &[]), pass(0, &reads, &[WRITE_TO_READ])];
            let declared = Flat::of(&passes, &[]);
            checked.submit(0, &declared, &[]).must();
            let refusal = missing(1, writer(0, PENDING)).err().must();
            assert_eq!(refusal.code(), t3dd_gpu_words::codes::CUT_MISSING.as_str());
        }
    }

    /// `cross_queue_access_without_wait_is_refused` (§3.9): a read on a second queue of what the
    /// first wrote is refused without a wait of the submission towards that queue at the value of
    /// the writer, or at a lower value; with it, it passes. On each path.
    #[test]
    fn cross_queue_access_without_wait_is_refused() {
        for (adapter, api) in paths() {
            let (mut checked, buffer) = Checked::with_buffer(adapter, api);
            let (writes, reads) = ([write(buffer)], [read(buffer)]);
            let wrote = [pass(0, &writes, &[])];
            let wrote = Flat::of(&wrote, &[]);
            let written = checked.submit(0, &wrote, &[]).must();
            let read_passes = [pass(1, &reads, &[])];
            let lower = [WaitEntry {
                queue: QueueRole::Main,
                value: written - 1,
            }];
            let native_lower = [checked.wait(0, written - 1)];
            for (waits, native) in [(&[][..], &[][..]), (&lower[..], &native_lower[..])] {
                let declared = Flat::of(&read_passes, waits);
                assert_eq!(
                    checked.submit(1, &declared, native),
                    missing(0, writer(0, written)),
                    "{api:?}: {waits:?}"
                );
            }
            let waits = [WaitEntry {
                queue: QueueRole::Main,
                value: written,
            }];
            let declared = Flat::of(&read_passes, &waits);
            let native = [checked.wait(0, written)];
            checked.submit(1, &declared, &native).must();
        }
    }

    /// `write_after_reads_on_two_queues_waits_both` (§3.9): after a write and reads on two queues,
    /// a write on the first queue needs the cut that orders the reads of its own queue and a wait
    /// towards the other queue at the value of its read: refused without the wait, or without the
    /// cut; with both, it passes. On each path.
    #[test]
    fn write_after_reads_on_two_queues_waits_both() {
        for (adapter, api) in paths() {
            let (mut checked, buffer) = Checked::with_buffer(adapter, api);
            let (writes, reads) = ([write(buffer)], [read(buffer)]);
            let first = [pass(0, &writes, &[]), pass(0, &reads, &[WRITE_TO_READ])];
            let first = Flat::of(&first, &[]);
            let written = checked.submit(0, &first, &[]).must();
            let elsewhere = [pass(1, &reads, &[])];
            let waits = [WaitEntry {
                queue: QueueRole::Main,
                value: written,
            }];
            let elsewhere = Flat::of(&elsewhere, &waits);
            let native = [checked.wait(0, written)];
            let read_there = checked.submit(1, &elsewhere, &native).must();
            let wait_there = [WaitEntry {
                queue: QueueRole::Compute,
                value: read_there,
            }];
            let native_there = [checked.wait(1, read_there)];
            for (cuts, waits, last) in [
                (&[READ_TO_WRITE][..], &[][..], reader(1, read_there)),
                (&[][..], &wait_there[..], reader(0, written)),
            ] {
                let again = [pass(0, &writes, cuts)];
                let declared = Flat::of(&again, waits);
                assert_eq!(
                    checked.submit(0, &declared, &native_there),
                    missing(0, last),
                    "{api:?}: {cuts:?}, {waits:?}"
                );
            }
            let again = [pass(0, &writes, &[READ_TO_WRITE])];
            let declared = Flat::of(&again, &wait_there);
            checked.submit(0, &declared, &native_there).must();
        }
    }

    /// `declared_access_check_allocates_nothing` (§3.9, C-2): the judgment of a submission of fifty
    /// passes of ten declared accesses with its writing, and the judgment of a refused one with its
    /// putting back, allocate nothing, once the thread is primed and the records touched once. The
    /// check alone, without a native call, so under every profile. On each path.
    #[test]
    fn declared_access_check_allocates_nothing() {
        /// The passes, and the accesses of each, of the submission judged.
        const PASSES: usize = 50;
        const ACCESSES: usize = 10;
        for (adapter, api) in paths() {
            let checked = Checked::new(adapter, api);
            let device = &checked.opened.device;
            let buffers: Vec<NativeSlot> = (0..ACCESSES).map(|_| checked.buffer()).collect();
            let reads: Vec<AccessEntry> = buffers.iter().map(|buffer| read(*buffer)).collect();
            let writes: Vec<AccessEntry> = buffers.iter().map(|buffer| write(*buffer)).collect();
            let passes: Vec<Nested<'_>> = (0..PASSES)
                .map(|index| {
                    if index % 2 == 0 {
                        pass(0, &writes, &[READ_TO_WRITE])
                    } else {
                        pass(0, &reads, &[WRITE_TO_READ])
                    }
                })
                .collect();
            let declared = Flat::of(&passes, &[]);
            let refused_passes = [pass(0, &writes, &[]), pass(0, &reads, &[])];
            let refused = Flat::of(&refused_passes, &[]);
            crate::prime_this_thread();
            device
                .judge(&declared.entry(), 0, &[])
                .must()
                .must()
                .commit(1);
            let (counted, ()) = allocations(|| {
                device
                    .judge(&declared.entry(), 0, &[])
                    .must()
                    .must()
                    .commit(2);
                assert!(device.judge(&refused.entry(), 0, &[]).is_err());
            });
            assert_eq!(counted, 0, "{api:?}");
        }
    }

    /// `access_records_full_is_named` (§3.9): with a table of one record, the second buffer is
    /// refused by `gpu.access_records_full`, which says the capacity, before any native call; once
    /// the first is given back, a buffer is made again. On each path.
    #[test]
    fn access_records_full_is_named() {
        for (adapter, api) in paths() {
            let mut opened = open(adapter, &options(api)).must();
            opened.device.access_home().reserve_records(1).must();
            let first = opened.device.create_buffer(&BUFFER).must();
            assert_eq!(
                opened.device.create_buffer(&BUFFER),
                Err(BridgeError::AccessRecordsFull { capacity: 1 }),
                "{api:?}"
            );
            assert_eq!(
                BridgeError::AccessRecordsFull { capacity: 1 }.code(),
                t3dd_gpu_words::codes::ACCESS_RECORDS_FULL.as_str()
            );
            opened.device.retire(first).must();
            for _ in 0..SETTLING_SERVICE_POINTS {
                opened.service.service(&opened.device).must();
            }
            // Of its own allocation: out of the residency set first, then given back.
            assert!(opened.service.release(&opened.device, first).is_err());
            opened.service.service(&opened.device).must();
            opened.service.release(&opened.device, first).must();
            opened.device.create_buffer(&BUFFER).must();
        }
    }

    /// `access_check_reserved_late_is_refused` (amendment 62 line 5 (d)): a reservation after a
    /// buffer was made, a second reservation, and a reservation outside the thousandths, are
    /// refused by `gpu.invalid_description`. On each path.
    #[test]
    fn access_check_reserved_late_is_refused() {
        for (adapter, api) in paths() {
            let late = open(adapter, &options(api)).must();
            late.device.create_buffer(&BUFFER).must();
            assert_eq!(
                late.device.reserve_access_check(on(&late.device)),
                Err(BridgeError::InvalidDescription),
                "{api:?}: after a buffer"
            );
            // Turned off once closed: what turning off asks, accepted.
            assert!(late.device.reserve_access_check(AccessCheck::Off).is_ok());
            let twice = open(adapter, &options(api)).must();
            assert_eq!(
                twice.device.access_home().reserve_records(0),
                Err(BridgeError::InvalidDescription),
                "{api:?}: no record"
            );
            for memory_permille in [0, 1001] {
                assert_eq!(
                    twice.device.reserve_access_check(AccessCheck::On {
                        memory_permille,
                        queues: map(&twice.device),
                    }),
                    Err(BridgeError::InvalidDescription),
                    "{api:?}: {memory_permille} thousandths"
                );
            }
            // The map of this device's own queues, never the other's.
            let on = on(&twice.device);
            let report = twice.device.reserve_access_check(on).must();
            assert!(
                report.records > 0
                    && report.bytes >= u64::from(report.records) * ACCESS_RECORD_BYTES,
                "{api:?}: {report:?}"
            );
            for again in [on, AccessCheck::Off] {
                assert_eq!(
                    twice.device.reserve_access_check(again),
                    Err(BridgeError::InvalidDescription),
                    "{api:?}: {again:?} once reserved"
                );
            }
        }
    }

    /// `declared_waits_and_queues_follow_the_native_submission` (§3.9; amendment 65 line 13, B1): a
    /// wait declared without a native wait of the submission on the native queue of its logical
    /// queue, at its value or later, is refused (`gpu.invalid_description`), as is a pass of a
    /// logical queue already served by another native queue than the batches'. Fault seen failing:
    /// the two checks removed, the read is accepted on the strength of a wait never made. On each
    /// path.
    #[test]
    fn declared_waits_and_queues_follow_the_native_submission() {
        for (adapter, api) in paths() {
            let (mut checked, buffer) = Checked::with_buffer(adapter, api);
            let (writes, reads) = ([write(buffer)], [read(buffer)]);
            let wrote = [pass(0, &writes, &[])];
            let wrote = Flat::of(&wrote, &[]);
            let written = checked.submit(0, &wrote, &[]).must();
            let read_passes = [pass(1, &reads, &[])];
            let waits = [WaitEntry {
                queue: QueueRole::Main,
                value: written,
            }];
            let declared = Flat::of(&read_passes, &waits);
            let too_low = [checked.wait(0, written - 1)];
            let other_queue = [checked.wait(1, 0)];
            for native in [&[][..], &too_low, &other_queue] {
                assert_eq!(
                    checked.submit(1, &declared, native),
                    Err(BridgeError::InvalidDescription),
                    "{api:?}: {native:?}"
                );
            }
            // The logical queue 0, served by the native queue 0, declared on the native queue 1.
            let elsewhere = [pass(0, &reads, &[WRITE_TO_READ])];
            let elsewhere = Flat::of(&elsewhere, &[]);
            assert_eq!(
                checked.submit(1, &elsewhere, &[]),
                Err(BridgeError::InvalidDescription),
                "{api:?}: a pass of another queue"
            );
            let native = [checked.wait(0, written)];
            checked.submit(1, &declared, &native).must();
        }
    }

    /// `access_table_holds_its_copies_within_the_setting` (§3.9, B3): the bytes a table of the
    /// capacity the rule gives holds, its saved copies counted, stay within the share of the
    /// budget the setting gives. Fault seen failing: the capacity divided by the bytes of a record
    /// alone, the table holds twice its share.
    #[test]
    fn access_table_holds_its_copies_within_the_setting() {
        /// A budget and the thousandths of it, and a bound of resources above what they hold.
        const BUDGET: u64 = 1 << 20;
        const SHARE: u64 = 3;
        const RESOURCES: u64 = 1 << 20;
        let capacity = record_capacity(BUDGET, SHARE, RESOURCES);
        assert!(capacity > 0);
        let bytes = AccessTable::new(capacity, [0; QueueRole::COUNT])
            .must()
            .bytes();
        assert!(
            bytes <= BUDGET / PERMILLE * SHARE,
            "{bytes} bytes for {capacity} records"
        );
        // Every word it holds is counted, the links of its stock among them.
        assert_eq!(bytes, u64::from(capacity) * BYTES_PER_RECORD);
        assert_eq!(
            record_capacity(BUDGET, SHARE, 1),
            1,
            "the resources bound it"
        );
    }

    /// `stale_or_other_declared_resource_is_refused` (§3.9, B4): a declared access that names a
    /// slot whose rank was given back and taken again, by a view of a buffer, is refused by
    /// `gpu.stale_handle`, never judged against what holds the rank now; an access that names a view
    /// (neither a buffer nor a texture) by `gpu.usage_mismatch`. Fault seen failing: the generation
    /// compared only for an object that holds a record, the stale slot is let through. On each path.
    #[test]
    fn stale_or_other_declared_resource_is_refused() {
        for (adapter, api) in paths() {
            let mut checked = Checked::new(adapter, api);
            let gone = checked.buffer();
            let viewed = checked
                .opened
                .device
                .create_buffer(&BufferDesc {
                    usage: BufferUsage::SHADER_READ,
                    ..BUFFER
                })
                .must();
            checked.opened.device.retire(gone).must();
            for _ in 0..SETTLING_SERVICE_POINTS {
                checked
                    .opened
                    .service
                    .service(&checked.opened.device)
                    .must();
            }
            assert!(
                checked
                    .opened
                    .service
                    .release(&checked.opened.device, gone)
                    .is_err()
            );
            checked
                .opened
                .service
                .service(&checked.opened.device)
                .must();
            checked
                .opened
                .service
                .release(&checked.opened.device, gone)
                .must();
            // The rank given back last is taken first: the view takes the rank of `gone`.
            let view = checked
                .opened
                .device
                .create_view(&crate::memory::ViewDesc {
                    resource: viewed,
                    case: 0,
                    writable: false,
                })
                .must();
            assert_eq!(view.rank(), gone.rank(), "{api:?}: the rank taken again");
            for (named, refusal) in [
                (gone, BridgeError::StaleHandle),
                (view, BridgeError::UsageMismatch),
            ] {
                let accesses = [read(named)];
                let passes = [pass(0, &accesses, &[])];
                let declared = Flat::of(&passes, &[]);
                assert_eq!(checked.submit(0, &declared, &[]), Err(refusal), "{api:?}");
            }
        }
    }

    /// `two_accesses_of_one_resource_in_a_pass_are_judged_before_it` (§3.9, B5): a pass that reads
    /// then writes what the pass before wrote, with the cut that orders that write before both, is
    /// accepted: each access is judged against the state before the pass, never against the other
    /// access of the same pass. Fault seen failing: the records written access by access, the write
    /// is judged after the read of its own pass and refused. On each path.
    #[test]
    fn two_accesses_of_one_resource_in_a_pass_are_judged_before_it() {
        for (adapter, api) in paths() {
            let (mut checked, buffer) = Checked::with_buffer(adapter, api);
            let both = CutEntry {
                before: WRITES,
                after: StageMask(WRITES.0 | READS.0),
                before_access: WRITTEN,
                after_access: AccessMask(WRITTEN.0 | READ.0),
            };
            let (writes, read_then_write) = ([write(buffer)], [read(buffer), write(buffer)]);
            let cuts = [both];
            let passes = [pass(0, &writes, &[]), pass(0, &read_then_write, &cuts)];
            let declared = Flat::of(&passes, &[]);
            checked.submit(0, &declared, &[]).must();
        }
    }

    /// `empty_masks_are_refused` (§3.9, B6): a declared access of no stage or of no access, and a
    /// cut of no stage on a side, are refused by `gpu.invalid_description`, nothing judged. On each
    /// path.
    #[test]
    fn empty_masks_are_refused() {
        for (adapter, api) in paths() {
            let (mut checked, buffer) = Checked::with_buffer(adapter, api);
            let no_stage = AccessEntry {
                stages: StageMask(0),
                ..read(buffer)
            };
            let no_access = AccessEntry {
                access: AccessMask(0),
                ..read(buffer)
            };
            let no_before = CutEntry {
                before: StageMask(0),
                ..WRITE_TO_READ
            };
            let no_after = CutEntry {
                after: StageMask(0),
                ..WRITE_TO_READ
            };
            let reads = [read(buffer)];
            for (accesses, cuts) in [
                ([no_stage], &[][..]),
                ([no_access], &[][..]),
                (reads, &[no_before][..]),
                (reads, &[no_after][..]),
            ] {
                let passes = [pass(0, &accesses, cuts)];
                let declared = Flat::of(&passes, &[]);
                assert_eq!(
                    checked.submit(0, &declared, &[]),
                    Err(BridgeError::InvalidDescription),
                    "{api:?}: {accesses:?}, {cuts:?}"
                );
            }
        }
    }

    /// `one_pass_keeps_all_its_stages_of_a_resource` (§3.9; 1 of the second round): a pass that
    /// writes a resource by two accesses of two stages leaves a writer of both, so a later read
    /// whose cut waits for one of them alone is refused; a pass that reads and writes a resource
    /// leaves its reads beside the writer, so a later write must be ordered after them too.
    /// Fault seen failing: the writer of the second access replacing the first, the read after
    /// the one stage accepted. On each path.
    #[test]
    fn one_pass_keeps_all_its_stages_of_a_resource() {
        /// Two stages a pass writes by.
        const FIRST: StageMask = StageMask(1 << 2);
        const SECOND: StageMask = StageMask(1 << 3);
        for (adapter, api) in paths() {
            let (mut checked, buffer) = Checked::with_buffer(adapter, api);
            let by = |stages| AccessEntry {
                stages,
                ..write(buffer)
            };
            let twice = [by(FIRST), by(SECOND)];
            let reads = [read(buffer)];
            let after_second = CutEntry {
                before: SECOND,
                ..WRITE_TO_READ
            };
            let cuts = [after_second];
            let passes = [pass(0, &twice, &[]), pass(0, &reads, &cuts)];
            let declared = Flat::of(&passes, &[]);
            let refused = checked.submit(0, &declared, &[]);
            assert!(
                matches!(refused, Err(BridgeError::CutMissing { pass: 1, .. })),
                "{api:?}: {refused:?}"
            );
            // A pass that reads then writes, and a write after it whose cut waits for the write
            // alone: the reads of that pass are not waited for.
            let read_write = [read(buffer), write(buffer)];
            let write_only = CutEntry {
                before: WRITES,
                after: WRITES,
                before_access: WRITTEN,
                after_access: WRITTEN,
            };
            let both = CutEntry {
                before: StageMask(WRITES.0 | READS.0),
                ..write_only
            };
            let writes = [write(buffer)];
            let first = [both];
            for (cut, accepted) in [(write_only, false), (both, true)] {
                let cuts = [cut];
                // The first pass after the writes before it: a cut that orders them.
                let passes = [pass(0, &read_write, &first), pass(0, &writes, &cuts)];
                let declared = Flat::of(&passes, &[]);
                let judged = checked.submit(0, &declared, &[]);
                assert_eq!(judged.is_ok(), accepted, "{api:?}: {cut:?}: {judged:?}");
            }
        }
    }

    /// `wait_on_a_queue_not_yet_submitted_is_accepted` (§3.9; 6 of the second round): the map of
    /// the queues is given at the reservation, so a wait declared towards a logical queue that no
    /// submission judged yet is met by the native wait on its native queue. Under the rule of the
    /// first round, the map learned at the first submission judged, this wait was refused: no
    /// submission had shown the logical queue 1. On each path.
    #[test]
    fn wait_on_a_queue_not_yet_submitted_is_accepted() {
        for (adapter, api) in paths() {
            let (mut checked, buffer) = Checked::with_buffer(adapter, api);
            let writes = [write(buffer)];
            let passes = [pass(0, &writes, &[])];
            let waits = [WaitEntry {
                queue: QueueRole::Compute,
                value: 0,
            }];
            let declared = Flat::of(&passes, &waits);
            let native = [checked.wait(1, 0)];
            checked.submit(0, &declared, &native).must();
        }
    }

    /// `judging_a_pass_reads_each_access_once` (§3.9; 1 of the third round): the judgment of a pass
    /// of a thousand accesses of a thousand resources, then of a pass of a thousand accesses of one
    /// resource, reads each declared access once: its cost grows with the accesses, never with
    /// their square. Fault seen failing: the judgment by resource of the second round, which looked
    /// for an earlier access of the same resource in the pass and then for its later ones, read
    /// a million accesses for the first pass.
    #[test]
    fn judging_a_pass_reads_each_access_once() {
        /// The accesses of the pass judged.
        const ACCESSES: usize = 1000;
        for (adapter, api) in paths() {
            let opened = open(
                adapter,
                &crate::device::OpenOptions {
                    max_buffers: ACCESSES,
                    ..options(api)
                },
            )
            .must();
            let device = &opened.device;
            device.reserve_access_check(on(device)).must();
            let buffers: Vec<NativeSlot> = (0..ACCESSES)
                .map(|_| device.create_buffer(&BUFFER).must())
                .collect();
            let distinct: Vec<AccessEntry> = buffers.iter().map(|buffer| read(*buffer)).collect();
            let same = vec![read(buffers[0]); ACCESSES];
            for accesses in [&distinct, &same] {
                let passes = [pass(0, accesses, &[])];
                let declared = Flat::of(&passes, &[]);
                ACCESSES_READ.with(|read| read.set(0));
                device
                    .judge(&declared.entry(), 0, &[])
                    .must()
                    .must()
                    .commit(1);
                assert_eq!(
                    ACCESSES_READ.with(core::cell::Cell::get),
                    ACCESSES,
                    "{api:?}"
                );
            }
        }
    }

    /// `a_read_after_a_pass_that_read_and_wrote_waits_for_its_write_alone` (§3.9; 2 of the third
    /// round): after a pass that reads a resource by one stage and writes it by another, a read
    /// whose cut orders the write alone before it is accepted (two reads ask nothing), and a write
    /// whose cut orders the write alone is refused, naming the reads of that pass. Fault seen
    /// failing: the reads of the writer's pass kept in its stages, the read was refused.
    #[test]
    fn a_read_after_a_pass_that_read_and_wrote_waits_for_its_write_alone() {
        /// The stage the second pass reads by.
        const LATER: StageMask = StageMask(1 << 4);
        for (adapter, api) in paths() {
            let (mut checked, buffer) = Checked::with_buffer(adapter, api);
            let read_write = [read(buffer), write(buffer)];
            let later_read = [AccessEntry {
                stages: LATER,
                ..read(buffer)
            }];
            let write_to_later = CutEntry {
                before: WRITES,
                after: LATER,
                before_access: WRITTEN,
                after_access: READ,
            };
            let cuts = [write_to_later];
            let passes = [pass(0, &read_write, &[]), pass(0, &later_read, &cuts)];
            let declared = Flat::of(&passes, &[]);
            checked.submit(0, &declared, &[]).must();
            let writes = [write(buffer)];
            let write_to_write = [CutEntry {
                before: WRITES,
                after: WRITES,
                before_access: WRITTEN,
                after_access: WRITTEN,
            }];
            // The first pass after the reads and the write of the submission before: a cut that
            // orders them.
            let first = [CutEntry {
                before: StageMask(WRITES.0 | READS.0 | LATER.0),
                after: StageMask(WRITES.0 | READS.0),
                before_access: WRITTEN,
                after_access: AccessMask(WRITTEN.0 | READ.0),
            }];
            let passes = [
                pass(0, &read_write, &first),
                pass(0, &writes, &write_to_write),
            ];
            let declared = Flat::of(&passes, &[]);
            assert_eq!(
                checked.submit(0, &declared, &[]),
                missing(1, reader(0, PENDING)),
                "{api:?}"
            );
        }
    }

    /// `first_refused_access_of_a_pass_is_named` (§3.9; 10 of the third round): in a pass whose
    /// accesses 1 and 2 are both refused, the access of the first resource at 0 being accepted and
    /// its access at 2 refused, `gpu.cut_missing` names the access 1, the first refused in the
    /// pass. Fault seen failing: the judgment by resource of the second round named the access 2.
    #[test]
    fn first_refused_access_of_a_pass_is_named() {
        /// A stage the cut does not order.
        const UNORDERED: StageMask = StageMask(1 << 5);
        for (adapter, api) in paths() {
            let mut checked = Checked::new(adapter, api);
            let (first, second) = (checked.buffer(), checked.buffer());
            checked
                .opened
                .service
                .service(&checked.opened.device)
                .must();
            let writes = [write(first), write(second)];
            let unordered = |resource| AccessEntry {
                stages: UNORDERED,
                ..read(resource)
            };
            let reads = [read(first), unordered(second), unordered(first)];
            let cuts = [WRITE_TO_READ];
            let passes = [pass(0, &writes, &[]), pass(0, &reads, &cuts)];
            let declared = Flat::of(&passes, &[]);
            assert_eq!(
                checked.submit(0, &declared, &[]),
                Err(BridgeError::CutMissing {
                    pass: 1,
                    access: 1,
                    last: writer(0, PENDING),
                }),
                "{api:?}"
            );
        }
    }
}
