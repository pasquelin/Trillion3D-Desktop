//! The epochs: the proof that no batch being encoded, or submitted and not yet done on the GPU,
//! can still name an object the boundary gives back (`docs/design/gpu.md` §3.12 point 3;
//! invariant 1 of §10).
//!
//! The state: an epoch number `E` that only grows; two counters of open batches, `C[0]` and
//! `C[1]` (the batches of epoch `e` count in `C[e mod 2]`); a retire counter `R` that only
//! grows; a ring of snapshots, reserved at the opening, which holds, for each closed epoch the
//! GPU has not reached yet, the values submitted on each native queue; and `K`, the highest
//! closed epoch whose values the GPU reached.
//!
//! - A batch opens a guard ([`EpochGuard`]): read `E`, add one to `C[E mod 2]`, read `E` again;
//!   if it moved, take the one back and start again. The guard keeps its epoch and gives the one
//!   back when it dies, after its batch is submitted and the value its queue signals is
//!   recorded, or when the batch is thrown away.
//! - [`Epochs::service`] alone moves `E`, at most once per call, and one caller at a time: it
//!   reads `C[(E + 1) mod 2]`, the counter of epoch `E − 1`; at zero, that epoch is closed, and it
//!   reads then the submitted values of every queue into the ring, for epoch `E − 1`, and moves
//!   `E` to `E + 1`. A full ring stops the advance, which only delays the releases. It then moves
//!   `K` to the highest closed epoch whose values the GPU reached.
//! - A retirement marks the object, adds one to `R`, then reads `E` and notes it (`r`), in that
//!   order ([`crate::table::NativeTable::retire`]); the object is given back only once `K ≥ r`.
//! - A native form kept and executed again is checked in an open guard by
//!   [`KeptObjects::verify`], which reads `R` and, when it moved, the generation and the mark of
//!   every object the form names.
//!
//! **Every atomic operation of the protocol is sequentially consistent** (`SeqCst`), as the
//! design asks: its proof rests on one total order of these operations (a batch that has not
//! seen a mark read it before the mark, so it opened before the retirement read `E`), and a
//! weaker order would need a proof the design does not give. There are a few of them per batch
//! and per retirement, never one per command. The operations outside the proof say their own
//! ordering where they are.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::BridgeError;
use crate::device::DeviceId;
use crate::queue::{NativeQueue, TimelineValues};
use crate::table::{NativeSlot, NativeTable};

/// Fixed (format): the epoch a device opens in. Epoch 0 never holds a batch, so that the value
/// 0 is free to say, in a slot, that no epoch was noted yet.
pub(crate) const FIRST_EPOCH: u64 = 1;

/// Fixed (structure): two epochs at most are open at once (`docs/design/gpu.md` §3.12 point 3),
/// so the batches of epoch `e` count in `C[e mod 2]`.
const OPEN_EPOCHS: usize = 2;

/// Fixed (format): `K` before any epoch was closed and reached. No retirement notes an epoch
/// below [`FIRST_EPOCH`], so this value releases nothing.
const NO_EPOCH_REACHED: u64 = 0;

/// Fixed (format): the instant word that says the epochs are not blocked; any instant is
/// written plus one.
const NOT_BLOCKED: u64 = 0;

/// The counter of the batches of `epoch`.
#[inline]
fn parity(epoch: u64) -> usize {
    // `OPEN_EPOCHS` is 2: the remainder fits any index type.
    (epoch % OPEN_EPOCHS as u64) as usize
}

/// What a batch is, for the report of a blocked epoch: a batch of an image closes within its
/// image; a batch of loading or of background work may stay open long without fault, and has
/// its own delay (`gpu.epoch.stall_ms`, `gpu.epoch.background_stall_ms`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchKind {
    /// A batch encoded in an image.
    Frame,
    /// A batch of loading, of background work, or of a kept form encoded off the image.
    Background,
}

/// The epochs of one device.
#[derive(Debug)]
pub(crate) struct Epochs {
    device: DeviceId,
    /// `E`.
    current: AtomicU64,
    /// `C[0]`, `C[1]`: the batches open in each epoch, of both kinds.
    open: [AtomicU64; OPEN_EPOCHS],
    /// The background batches among `open`, for the report only.
    open_background: [AtomicU64; OPEN_EPOCHS],
    /// `R`.
    retirements: AtomicU64,
    /// `K`.
    reached: AtomicU64,
    /// Whether a caller is in [`Epochs::service`]: one at a time.
    servicing: AtomicBool,
    /// The snapshots of the closed epochs not reached yet.
    snapshots: SnapshotRing,
    /// When the epochs last stopped advancing, as nanoseconds since `origin` plus one, or
    /// [`NOT_BLOCKED`]. Written and read under `servicing`.
    blocked_since: AtomicU64,
    /// The instant the blocked instants are counted from.
    origin: Instant,
}

/// The snapshots of the closed epochs whose values the GPU has not reached yet, oldest first.
///
/// Read and written only by the holder of `servicing`, whose `Acquire` and `Release` order
/// them: every access is `Relaxed`.
#[derive(Debug)]
struct SnapshotRing {
    /// The epoch of each entry.
    epochs: Box<[AtomicU64]>,
    /// The submitted value of each queue, for each entry: `queues` values per entry.
    values: Box<[AtomicU64]>,
    /// The number of native queues.
    queues: usize,
    /// The entry of the oldest snapshot.
    head: AtomicUsize,
    /// The number of snapshots held.
    len: AtomicUsize,
}

impl SnapshotRing {
    fn new(capacity: NonZeroUsize, queues: usize) -> Result<Self, BridgeError> {
        let values = capacity
            .get()
            .checked_mul(queues)
            .ok_or(BridgeError::InvalidDescription)?;
        Ok(Self {
            epochs: (0..capacity.get())
                .map(|_| AtomicU64::new(NO_EPOCH_REACHED))
                .collect(),
            values: (0..values).map(|_| AtomicU64::new(0)).collect(),
            queues,
            head: AtomicUsize::new(0),
            len: AtomicUsize::new(0),
        })
    }

    fn capacity(&self) -> usize {
        self.epochs.len()
    }

    fn len(&self) -> usize {
        self.len.load(Ordering::Relaxed)
    }

    /// Writes the snapshot of `epoch`: the submitted value of every queue, read now. The ring
    /// has room (the caller checked).
    fn push(&self, epoch: u64, values: &dyn TimelineValues) {
        let entry = self.entry(self.len());
        self.epochs[entry].store(epoch, Ordering::Relaxed);
        for queue in 0..self.queues {
            let submitted = values.submitted(NativeQueue::from_index(queue));
            self.values[entry * self.queues + queue].store(submitted, Ordering::Relaxed);
        }
        self.len.store(self.len() + 1, Ordering::Relaxed);
    }

    /// The entry of the snapshot `offset` places after the oldest.
    #[inline]
    fn entry(&self, offset: usize) -> usize {
        (self.head.load(Ordering::Relaxed) + offset) % self.capacity()
    }

    /// The submitted value of `queue` in the snapshot `offset` places after the oldest.
    fn submitted_at(&self, offset: usize, queue: usize) -> u64 {
        self.values[self.entry(offset) * self.queues + queue].load(Ordering::Relaxed)
    }

    /// The number of snapshots, oldest first, whose every value the GPU reached: what the GPU
    /// reached on each queue is read at most once, never once per snapshot (it never goes back
    /// on a queue). For each queue, the snapshots it covers from the oldest; the count is the
    /// smallest of these.
    fn reached_count(&self, values: &dyn TimelineValues) -> usize {
        let mut count = self.len();
        for queue in 0..self.queues {
            if count == 0 {
                break;
            }
            let completed = values.completed(NativeQueue::from_index(queue));
            count = (0..count)
                .take_while(|&offset| completed >= self.submitted_at(offset, queue))
                .count();
        }
        count
    }

    /// The epoch of the snapshot `offset` places after the oldest; `offset` is below the length.
    fn epoch_at(&self, offset: usize) -> u64 {
        self.epochs[self.entry(offset)].load(Ordering::Relaxed)
    }

    /// Lets go of the `count` oldest snapshots; `count` is at most the length.
    fn pop(&self, count: usize) {
        self.head.store(self.entry(count), Ordering::Relaxed);
        self.len.store(self.len() - count, Ordering::Relaxed);
    }
}

/// What a service point did to the epochs ([`crate::ServicePoint::service`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceReport {
    /// `E` after the call.
    pub epoch: u64,
    /// `K` after the call: every object retired at this epoch or before may be given back.
    pub reached: u64,
    /// Whether the call closed an epoch and moved `E`.
    pub advanced: bool,
    /// Whether a closed epoch found the ring of snapshots full, and `E` stayed.
    pub snapshots_full: bool,
    /// When the epochs stopped advancing, if they have not advanced since: a guard kept out of
    /// its batch holds them, which is safe and is reported by the caller past its delay.
    pub blocked_since: Option<Instant>,
    /// The batches open in the epoch that holds the advance, both kinds.
    pub open_batches: u64,
    /// The background batches among them.
    pub open_background: u64,
}

/// A second caller of [`Epochs::service`] while one is in it: it returns at once, having done
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ServiceBusy;

/// The holder of the right to service the epochs; given back when it dies.
struct Servicing<'e> {
    flag: &'e AtomicBool,
}

impl Drop for Servicing<'_> {
    fn drop(&mut self) {
        // `Release`: the next holder sees the ring as this one left it.
        self.flag.store(false, Ordering::Release);
    }
}

impl Epochs {
    /// The epochs of the device `device`, with `queues` native queues and a ring of `snapshots`
    /// snapshots (`gpu.epoch.snapshots`). Allocates once, at the opening of the device.
    pub(crate) fn new(
        device: DeviceId,
        queues: usize,
        snapshots: NonZeroUsize,
    ) -> Result<Arc<Self>, BridgeError> {
        Ok(Arc::new(Self {
            device,
            current: AtomicU64::new(FIRST_EPOCH),
            open: [AtomicU64::new(0), AtomicU64::new(0)],
            open_background: [AtomicU64::new(0), AtomicU64::new(0)],
            retirements: AtomicU64::new(0),
            reached: AtomicU64::new(NO_EPOCH_REACHED),
            servicing: AtomicBool::new(false),
            snapshots: SnapshotRing::new(snapshots, queues)?,
            blocked_since: AtomicU64::new(NOT_BLOCKED),
            origin: Instant::now(),
        }))
    }

    /// The device the epochs belong to.
    #[inline]
    pub(crate) fn device(&self) -> DeviceId {
        self.device
    }

    /// Opens a guard for a batch of `kind`, the guard holding a new count of these epochs: for
    /// the tests, which open guards outside any pool.
    #[cfg(test)]
    pub(crate) fn open(self: &Arc<Self>, kind: BatchKind) -> EpochGuard {
        Self::open_owned(Arc::clone(self), kind)
    }

    /// Opens a guard for a batch of `kind`, the guard taking `this`, the count of these epochs its
    /// pool holds: no count is added or taken by the opening. Three atomic operations, more only
    /// when the epoch moves meanwhile: no allocation, no lock, no wait.
    #[inline]
    pub(crate) fn open_owned(this: Arc<Self>, kind: BatchKind) -> EpochGuard {
        loop {
            let epoch = this.open_read();
            this.open_count(epoch, kind);
            if this.open_confirm(epoch, kind) {
                return Self::guard_owned(this, epoch, kind);
            }
        }
    }

    /// The first step of opening: read `E`.
    #[inline]
    pub(crate) fn open_read(&self) -> u64 {
        self.current.load(Ordering::SeqCst)
    }

    /// The second step of opening: count the batch in the counter of `epoch`.
    #[inline]
    pub(crate) fn open_count(&self, epoch: u64, kind: BatchKind) {
        self.open[parity(epoch)].fetch_add(1, Ordering::SeqCst);
        if kind == BatchKind::Background {
            // A count for the report only, never read by the proof.
            self.open_background[parity(epoch)].fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The third step of opening: read `E` again; if it moved, take the count back and say so.
    #[inline]
    pub(crate) fn open_confirm(&self, epoch: u64, kind: BatchKind) -> bool {
        if self.current.load(Ordering::SeqCst) == epoch {
            return true;
        }
        self.uncount(epoch, kind);
        false
    }

    /// The guard of a batch counted and confirmed in `epoch`, for the tests that open a guard
    /// step by step.
    #[cfg(test)]
    pub(crate) fn guard(self: &Arc<Self>, epoch: u64, kind: BatchKind) -> EpochGuard {
        Self::guard_owned(Arc::clone(self), epoch, kind)
    }

    #[inline]
    fn guard_owned(this: Arc<Self>, epoch: u64, kind: BatchKind) -> EpochGuard {
        EpochGuard {
            device: this.device,
            epochs: Some(this),
            epoch,
            kind,
        }
    }

    #[inline]
    fn uncount(&self, epoch: u64, kind: BatchKind) {
        self.open[parity(epoch)].fetch_sub(1, Ordering::SeqCst);
        if kind == BatchKind::Background {
            self.open_background[parity(epoch)].fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// `E`, as the second step of a retirement reads it.
    #[inline]
    pub(crate) fn current(&self) -> u64 {
        self.current.load(Ordering::SeqCst)
    }

    /// Adds one to `R`: the second step of a retirement.
    #[inline]
    pub(crate) fn count_retirement(&self) {
        self.retirements.fetch_add(1, Ordering::SeqCst);
    }

    /// `R`.
    #[inline]
    pub(crate) fn retirements(&self) -> u64 {
        self.retirements.load(Ordering::SeqCst)
    }

    /// `K`: every object retired at this epoch or before is named by no batch still open, nor by
    /// any work the GPU has not finished.
    #[inline]
    pub(crate) fn reached(&self) -> u64 {
        self.reached.load(Ordering::SeqCst)
    }

    /// Advances the epochs, once per service point: closes epoch `E − 1` if its counter is at
    /// zero and the ring has room, moves `E`, then moves `K` as far as the GPU reached. One
    /// caller at a time: a second, meanwhile, returns [`ServiceBusy`] at once.
    ///
    /// `values` gives the values submitted and reached on each native queue of the device.
    pub(crate) fn service(
        &self,
        values: &dyn TimelineValues,
    ) -> Result<ServiceReport, ServiceBusy> {
        let _servicing = self.begin_service()?;
        let epoch = self.current.load(Ordering::SeqCst);
        let mut advanced = false;
        let mut full = false;
        if self.close_check(epoch) {
            if self.snapshots.len() == self.snapshots.capacity() {
                // Room may come back from what the GPU reached since the last call: step (4)
                // first, then the closure in the same call, rather than one call later.
                self.advance_reached(values);
            }
            if self.snapshots.len() == self.snapshots.capacity() {
                full = true;
            } else {
                self.close_snapshot(epoch, values);
                self.close_advance(epoch);
                advanced = true;
            }
        }
        self.advance_reached(values);
        let blocked_since = self.note_blocked(advanced);
        // Only the holder of the right to service writes `E`: one reading is the value now.
        let now = self.current.load(Ordering::SeqCst);
        let holding = parity(now + 1);
        Ok(ServiceReport {
            epoch: now,
            reached: self.reached(),
            advanced,
            snapshots_full: full,
            blocked_since,
            open_batches: self.open[holding].load(Ordering::SeqCst),
            open_background: self.open_background[holding].load(Ordering::Relaxed),
        })
    }

    /// Takes the right to service. `Acquire` on success: this holder sees the ring as the last
    /// left it.
    fn begin_service(&self) -> Result<Servicing<'_>, ServiceBusy> {
        self.servicing
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map(|_| Servicing {
                flag: &self.servicing,
            })
            .map_err(|_| ServiceBusy)
    }

    /// The first step of a closure, at `E = epoch`: whether the counter of epoch `epoch − 1` is
    /// at zero.
    #[inline]
    pub(crate) fn close_check(&self, epoch: u64) -> bool {
        self.open[parity(epoch + 1)].load(Ordering::SeqCst) == 0
    }

    /// The second step: the submitted values of every queue, read after the counter was seen at
    /// zero, written as the snapshot of epoch `epoch − 1`. A guard closes after the value of its
    /// batch is recorded, so the snapshot holds every submission of that epoch.
    pub(crate) fn close_snapshot(&self, epoch: u64, values: &dyn TimelineValues) {
        self.snapshots.push(epoch - 1, values);
    }

    /// The third step: `E` moves to `epoch + 1`. Only the holder of the right to service
    /// writes `E`.
    #[inline]
    pub(crate) fn close_advance(&self, epoch: u64) {
        self.current.store(epoch + 1, Ordering::SeqCst);
    }

    /// Moves `K` to the highest closed epoch whose snapshot the GPU reached, and lets go of the
    /// snapshots up to it. The GPU moves in order on each queue: a snapshot reached stands for
    /// those before it. What the GPU reached is read at most once per queue and per call.
    pub(crate) fn advance_reached(&self, values: &dyn TimelineValues) {
        let count = self.snapshots.reached_count(values);
        if count == 0 {
            return;
        }
        self.reached
            .store(self.snapshots.epoch_at(count - 1), Ordering::SeqCst);
        self.snapshots.pop(count);
    }

    /// Notes whether the epochs are blocked, and since when. Under the right to service.
    fn note_blocked(&self, advanced: bool) -> Option<Instant> {
        if advanced {
            self.blocked_since.store(NOT_BLOCKED, Ordering::Relaxed);
            return None;
        }
        let since = self.blocked_since.load(Ordering::Relaxed);
        if since != NOT_BLOCKED {
            return Some(self.origin + std::time::Duration::from_nanos(since - 1));
        }
        let now = Instant::now();
        let nanos = u64::try_from(now.duration_since(self.origin).as_nanos()).unwrap_or(u64::MAX);
        self.blocked_since
            .store(nanos.saturating_add(1), Ordering::Relaxed);
        Some(now)
    }
}

/// The guard of a batch: while it lives, the epoch it was opened in cannot close, so nothing the
/// batch named can be given back. It cannot be copied; it gives its count back when it dies,
/// once its batch is submitted and the value its queue signals recorded, or once the batch is
/// thrown away.
///
/// A guard kept out of its batch (`mem::forget` is allowed in safe Rust) holds the releases,
/// which is safe, and [`ServiceReport::blocked_since`] says it.
#[derive(Debug)]
#[must_use = "a guard dropped at once protects nothing"]
pub(crate) struct EpochGuard {
    /// The epochs it counts in; taken out only when the guard closes.
    epochs: Option<Arc<Epochs>>,
    device: DeviceId,
    epoch: u64,
    kind: BatchKind,
}

impl EpochGuard {
    /// The device the guard belongs to.
    #[inline]
    pub(crate) fn device(&self) -> DeviceId {
        self.device
    }

    /// The epoch the guard was opened in.
    #[cfg(test)]
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Closes the guard, once its batch is submitted and the value recorded, and gives back the
    /// count of the epochs it held, for its pool: one atomic operation, no count added or taken.
    #[inline]
    pub(crate) fn close(mut self) -> Option<Arc<Epochs>> {
        let epochs = self.epochs.take();
        if let Some(epochs) = &epochs {
            epochs.uncount(self.epoch, self.kind);
        }
        epochs
    }
}

impl Drop for EpochGuard {
    /// A guard that dies unclosed (its batch thrown away) gives its count back.
    fn drop(&mut self) {
        if let Some(epochs) = self.epochs.take() {
            epochs.uncount(self.epoch, self.kind);
        }
    }
}

/// The objects a kept native form names directly, and the value of `R` its last check read
/// (`docs/design/gpu.md` §3.12 point 3, P71 and P78 of the audit).
#[derive(Debug)]
pub struct KeptObjects {
    device: DeviceId,
    objects: Box<[NativeSlot]>,
    /// The value of `R` the last check read. Only the holder of the form checks it; the value is
    /// its own, ordered by the guard's operations: `Relaxed`.
    checked_at: AtomicU64,
}

/// A kept form that names an object retired or given back: it is thrown away and its tape
/// encoded again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeptStale;

impl KeptObjects {
    /// The objects of a kept form born in the open guard `guard`: reads `R` first, then checks
    /// each object live, so that a retirement after this reading is seen by the next check.
    /// Allocates once, when the form is made, off the image.
    pub(crate) fn new<T>(
        guard: &EpochGuard,
        table: &NativeTable<T>,
        objects: &[NativeSlot],
    ) -> Result<Self, BridgeError> {
        if guard.device() != table.device() {
            return Err(BridgeError::WrongDevice);
        }
        let checked_at = table.retirements();
        for &object in objects {
            table.resolve(guard, object)?;
        }
        Ok(Self {
            device: table.device(),
            objects: objects.into(),
            checked_at: AtomicU64::new(checked_at),
        })
    }

    /// Checks the form before it is executed again, in the open guard `guard` of the batch that
    /// executes it (the type holds it: P71). Reads `R`; if it did not move since the last check,
    /// no object was retired since, nothing more to read. Otherwise reads the generation and
    /// the mark of every object: one retired or given back, and the form is stale.
    ///
    /// Cost: one atomic read, plus one per object when `R` moved.
    #[inline]
    pub(crate) fn verify<T>(
        &self,
        guard: &EpochGuard,
        table: &NativeTable<T>,
    ) -> Result<(), KeptVerifyError> {
        if guard.device() != self.device || table.device() != self.device {
            return Err(KeptVerifyError::WrongDevice);
        }
        let retirements = table.retirements();
        if retirements == self.checked_at.load(Ordering::Relaxed) {
            return Ok(());
        }
        if self
            .objects
            .iter()
            .any(|&object| table.resolve(guard, object).is_err())
        {
            return Err(KeptVerifyError::Stale(KeptStale));
        }
        self.checked_at.store(retirements, Ordering::Relaxed);
        Ok(())
    }
}

/// Why a kept form was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptVerifyError {
    /// The form, the guard or the table is of another device (`gpu.wrong_device`).
    WrongDevice,
    /// The form names an object retired or given back.
    Stale(KeptStale),
}

/// The interleavings of a few logical actors, each a sequence of steps, run on one thread.
///
/// The operations of the protocol are sequentially consistent: every execution of them is an
/// interleaving of their steps in one total order, and running every interleaving of the real
/// functions, step by step, on one thread, runs every execution the protocol can have. This is
/// a model of the orders, on the code itself; the operations with weaker orderings (the free
/// stack of the table, the readback slots' published values) are tried on real threads instead.
#[cfg(test)]
pub(crate) mod interleavings {
    /// Calls `run` with every interleaving of actors whose step counts are `steps`: a schedule
    /// lists, step by step, the actor that moves.
    pub(crate) fn each(steps: &[usize], run: &mut dyn FnMut(&[usize])) {
        let mut left = steps.to_vec();
        let mut schedule = Vec::with_capacity(steps.iter().sum());
        walk(&mut left, &mut schedule, run);
    }

    fn walk(left: &mut [usize], schedule: &mut Vec<usize>, run: &mut dyn FnMut(&[usize])) {
        if left.iter().all(|&steps| steps == 0) {
            run(schedule);
            return;
        }
        for actor in 0..left.len() {
            if left[actor] == 0 {
                continue;
            }
            left[actor] -= 1;
            schedule.push(actor);
            walk(left, schedule, run);
            schedule.pop();
            left[actor] += 1;
        }
    }

    #[test]
    fn every_interleaving_is_given_once() {
        let mut seen = std::collections::BTreeSet::new();
        each(&[2, 1, 2], &mut |schedule| {
            assert!(seen.insert(schedule.to_vec()));
        });
        // 5! / (2! 1! 2!)
        assert_eq!(seen.len(), 30);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::queue::{NativeQueue, QueueTimelines};
    use crate::test_support::Must;
    use std::cell::Cell;

    /// Timelines of test: what was submitted comes from the real timelines; what the GPU
    /// reached is set by the test.
    pub(crate) struct TestValues<'t> {
        pub(crate) timelines: &'t QueueTimelines,
        pub(crate) completed: Vec<Cell<u64>>,
    }

    impl<'t> TestValues<'t> {
        pub(crate) fn new(timelines: &'t QueueTimelines) -> Self {
            Self {
                timelines,
                completed: (0..timelines.count()).map(|_| Cell::new(0)).collect(),
            }
        }

        /// The GPU finishes everything submitted on every queue.
        pub(crate) fn finish_all(&self) {
            for (index, completed) in self.completed.iter().enumerate() {
                let queue = self.timelines.queue(index).must();
                completed.set(self.timelines.submitted(queue));
            }
        }

        pub(crate) fn set_completed(&self, queue: NativeQueue, value: u64) {
            self.completed[queue.index()].set(value);
        }
    }

    impl TimelineValues for TestValues<'_> {
        fn submitted(&self, queue: NativeQueue) -> u64 {
            self.timelines.submitted(queue)
        }
        fn completed(&self, queue: NativeQueue) -> u64 {
            self.completed[queue.index()].get()
        }
    }

    pub(crate) fn epochs(queues: usize, snapshots: usize) -> Arc<Epochs> {
        Epochs::new(
            DeviceId::new().must(),
            queues,
            NonZeroUsize::new(snapshots).must(),
        )
        .must()
    }

    /// Submits one batch on `queue` and gives the value it signals.
    pub(crate) fn submit(timelines: &QueueTimelines, queue: usize) -> u64 {
        let mut token = timelines.take_token(timelines.queue(queue).must()).must();
        let value = token.next_value();
        let signaled = value.value();
        token.record(value);
        signaled
    }

    #[test]
    fn an_epoch_closes_only_once_its_batches_are_closed() {
        let epochs = epochs(1, 4);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        let guard = epochs.open(BatchKind::Frame);
        assert_eq!(guard.epoch(), FIRST_EPOCH);
        // Epoch 0 had no batch: it closes, E moves to 2.
        let report = epochs.service(&values).must();
        assert!(report.advanced);
        assert_eq!(report.epoch, FIRST_EPOCH + 1);
        // Epoch 1 holds the guard: E stays.
        let report = epochs.service(&values).must();
        assert!(!report.advanced);
        assert_eq!(report.open_batches, 1);
        assert!(report.blocked_since.is_some());
        drop(guard);
        let report = epochs.service(&values).must();
        assert!(report.advanced);
        assert_eq!(report.epoch, FIRST_EPOCH + 2);
        assert_eq!(report.blocked_since, None);
    }

    /// `k_follows_the_gpu_not_the_closure`: an epoch closed before any submission is reached by
    /// its snapshot alone; an epoch closed after a submission is reached only once the GPU reached
    /// its value, however many epochs closed since.
    #[test]
    fn k_follows_the_gpu_not_the_closure() {
        let epochs = epochs(2, 4);
        let timelines = QueueTimelines::new(2, 0);
        let values = TestValues::new(&timelines);
        let queue = timelines.queue(1).must();
        epochs.service(&values).must(); // closes 0, E = 2
        epochs.service(&values).must(); // closes 1, nothing submitted, E = 3
        assert_eq!(
            epochs.reached(),
            FIRST_EPOCH,
            "an epoch closed before any submission is reached"
        );
        // E = 3: a batch of epoch 3 submits on queue 1.
        let guard = epochs.open(BatchKind::Frame);
        let signaled = submit(&timelines, 1);
        drop(guard);
        epochs.service(&values).must(); // closes 2, E = 4
        epochs.service(&values).must(); // closes 3, E = 5
        assert_eq!(epochs.reached(), FIRST_EPOCH, "closed, not reached");
        values.set_completed(queue, signaled - 1);
        epochs.service(&values).must();
        assert_eq!(epochs.reached(), FIRST_EPOCH, "the GPU one value behind");
        values.set_completed(queue, signaled);
        epochs.service(&values).must();
        assert!(
            epochs.reached() >= FIRST_EPOCH + 2,
            "the batch's epoch reached"
        );
    }

    /// `snapshot_ring_full_delays_but_never_frees_early`: the GPU far behind fills the ring;
    /// the epochs stop advancing, K stays below every epoch whose work is not done, and the
    /// advance comes back once the GPU catches up.
    #[test]
    fn snapshot_ring_full_delays_but_never_frees_early() {
        let epochs = epochs(1, 2);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        for _ in 0..6 {
            let guard = epochs.open(BatchKind::Frame);
            submit(&timelines, 0);
            drop(guard);
            epochs.service(&values).must();
        }
        // Nothing reached on the GPU: K stays below the first epoch that submitted.
        assert!(epochs.reached() < FIRST_EPOCH);
        let stuck = epochs.service(&values).must();
        assert!(stuck.snapshots_full && !stuck.advanced);
        values.finish_all();
        let report = epochs.service(&values).must();
        assert!(report.advanced);
        assert!(report.reached >= FIRST_EPOCH);
    }

    /// Values of test set by the test on both sides, which count the readings of what the GPU
    /// reached.
    struct ScriptedValues {
        submitted: Vec<Cell<u64>>,
        completed: Vec<Cell<u64>>,
        completed_reads: Cell<usize>,
    }

    impl ScriptedValues {
        fn new(queues: usize) -> Self {
            Self {
                submitted: (0..queues).map(|_| Cell::new(0)).collect(),
                completed: (0..queues).map(|_| Cell::new(0)).collect(),
                completed_reads: Cell::new(0),
            }
        }
    }

    impl TimelineValues for ScriptedValues {
        fn submitted(&self, queue: NativeQueue) -> u64 {
            self.submitted[queue.index()].get()
        }
        fn completed(&self, queue: NativeQueue) -> u64 {
            self.completed_reads.set(self.completed_reads.get() + 1);
            self.completed[queue.index()].get()
        }
    }

    /// The former form of the advance of `K`: what the GPU reached read again for each
    /// snapshot, the oldest first, one at a time. Kept to compare its result.
    fn advance_reached_one_snapshot_at_a_time(epochs: &Epochs, values: &dyn TimelineValues) {
        let ring = &epochs.snapshots;
        while ring.len() > 0 {
            let reached = (0..ring.queues).all(|queue| {
                values.completed(NativeQueue::from_index(queue)) >= ring.submitted_at(0, queue)
            });
            if !reached {
                break;
            }
            epochs.reached.store(ring.epoch_at(0), Ordering::SeqCst);
            ring.pop(1);
        }
    }

    /// Writes, for each epoch, the snapshot of the submitted values `submitted[epoch][queue]`,
    /// the epochs numbered from `first`.
    fn fill(epochs: &Epochs, values: &ScriptedValues, first: u64, submitted: &[[u64; 3]]) {
        for (offset, row) in (0u64..).zip(submitted) {
            for (cell, &value) in values.submitted.iter().zip(row) {
                cell.set(value);
            }
            epochs.close_snapshot(first + offset + 1, values);
        }
    }

    /// The state the advance leaves: `K`, and the epochs of the snapshots still held.
    fn left(epochs: &Epochs) -> (u64, Vec<u64>) {
        let ring = &epochs.snapshots;
        (
            epochs.reached(),
            (0..ring.len())
                .map(|offset| ring.epoch_at(offset))
                .collect(),
        )
    }

    /// A ring full of snapshots all reached is let go with one reading of what the GPU reached
    /// per queue, not one per snapshot and per queue.
    #[test]
    fn what_the_gpu_reached_is_read_once_per_queue() {
        let queues = 3;
        let snapshots = 5;
        let epochs = epochs(queues, snapshots);
        let values = ScriptedValues::new(queues);
        let submitted: Vec<[u64; 3]> = (1..=5).map(|value| [value; 3]).collect();
        fill(&epochs, &values, FIRST_EPOCH, &submitted);
        for completed in &values.completed {
            completed.set(5);
        }
        epochs.advance_reached(&values);
        assert_eq!(values.completed_reads.get(), queues);
        assert_eq!(left(&epochs), (FIRST_EPOCH + 4, Vec::new()));
        // An empty ring reads nothing.
        epochs.advance_reached(&values);
        assert_eq!(values.completed_reads.get(), queues);
    }

    /// The submitted values of five epochs on three queues: queue 0 submits in every epoch,
    /// queue 1 in some, queue 2 early and late.
    const SUBMITTED: [[u64; 3]; 5] = [[1, 0, 1], [2, 0, 1], [3, 2, 1], [4, 2, 3], [5, 4, 3]];

    /// The advance lets go of the same snapshots and leaves the same `K` as the former form, for
    /// every advance of the GPU on three queues: none reached, a part, all, one queue behind;
    /// with the ring turned past its end.
    #[test]
    fn the_advance_of_k_matches_the_former_form() {
        for turned in [false, true] {
            for done in 0..6u64 * 6 * 6 {
                let completed = [done % 6, done / 6 % 6, done / 36];
                let sides = [epochs(3, 6), epochs(3, 6)];
                let values = ScriptedValues::new(3);
                let mut first = FIRST_EPOCH;
                if turned {
                    // Three snapshots written and let go: the next ones turn past the end.
                    for side in &sides {
                        fill(side, &values, first, &[[0; 3]; 3]);
                        side.advance_reached(&values);
                        assert_eq!(side.snapshots.len(), 0);
                    }
                    first += 3;
                }
                for side in &sides {
                    fill(side, &values, first, &SUBMITTED);
                }
                for (cell, &value) in values.completed.iter().zip(&completed) {
                    cell.set(value);
                }
                sides[0].advance_reached(&values);
                advance_reached_one_snapshot_at_a_time(&sides[1], &values);
                assert_eq!(
                    left(&sides[0]),
                    left(&sides[1]),
                    "GPU at {completed:?}, ring turned: {turned}"
                );
            }
        }
    }

    /// The advance on a ring turned past its end, against results written by hand: the ring
    /// helpers are not judged by themselves.
    #[test]
    fn the_advance_of_k_on_a_turned_ring_gives_the_results_by_hand() {
        // Three snapshots written and let go first: the snapshots of the epochs `first` to
        // `first + 4` sit in the entries 3, 4, 5, 0 and 1 of a ring of 6.
        let first = FIRST_EPOCH + 3;
        let cases = [
            // Every value reached.
            ([5, 4, 3], (first + 4, Vec::new())),
            // Queue 1 behind the last snapshot only.
            ([5, 2, 3], (first + 3, vec![first + 4])),
            // Queue 2 behind from the fourth snapshot.
            ([5, 4, 1], (first + 2, vec![first + 3, first + 4])),
            // Queue 0 behind the first snapshot: nothing let go, `K` from the first three.
            ([0, 4, 3], (first - 1, (first..first + 5).collect())),
        ];
        for (completed, expected) in cases {
            let epochs = epochs(3, 6);
            let values = ScriptedValues::new(3);
            fill(&epochs, &values, FIRST_EPOCH, &[[0; 3]; 3]);
            epochs.advance_reached(&values);
            fill(&epochs, &values, first, &SUBMITTED);
            for (cell, &value) in values.completed.iter().zip(&completed) {
                cell.set(value);
            }
            epochs.advance_reached(&values);
            assert_eq!(left(&epochs), expected, "GPU at {completed:?}");
        }
    }

    #[test]
    fn one_caller_services_at_a_time() {
        let epochs = epochs(1, 2);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        let held = epochs.begin_service().must();
        assert_eq!(epochs.service(&values), Err(ServiceBusy));
        drop(held);
        assert!(epochs.service(&values).is_ok());
    }

    #[test]
    fn background_batches_are_told_apart() {
        let epochs = epochs(1, 2);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        epochs.service(&values).must();
        let guard = epochs.open(BatchKind::Background);
        let report = epochs.service(&values).must();
        assert_eq!((report.open_batches, report.open_background), (1, 1));
        drop(guard);
    }

    /// The opening against the advance, in every interleaving of the three steps of an opening
    /// with two closures: a guard confirmed in epoch `e` always holds the closure of `e`, so the
    /// epoch reached never passes a confirmed guard's epoch while it lives.
    #[test]
    fn opening_against_advance_never_lets_an_epoch_close_under_a_guard() {
        // Actor 0: an opening, at most two tries of three steps (the second only if the first
        // saw E move). Actor 1: four service points, each one step (the whole closure).
        interleavings::each(&[6, 4], &mut |schedule| {
            let epochs = epochs(1, 8);
            let timelines = QueueTimelines::new(1, 0);
            let values = TestValues::new(&timelines);
            values.finish_all();
            let mut step = 0;
            let mut read = 0;
            let mut guard = None;
            for &actor in schedule {
                if actor == 1 {
                    epochs.service(&values).must();
                } else if guard.is_none() {
                    match step % 3 {
                        0 => read = epochs.open_read(),
                        1 => epochs.open_count(read, BatchKind::Frame),
                        _ => {
                            if epochs.open_confirm(read, BatchKind::Frame) {
                                guard = Some(epochs.guard(read, BatchKind::Frame));
                            }
                        }
                    }
                    step += 1;
                }
                if let Some(guard) = &guard {
                    assert!(epochs.reached() < guard.epoch());
                }
            }
        });
    }
}
