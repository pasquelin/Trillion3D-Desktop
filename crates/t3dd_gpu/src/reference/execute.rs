//! The part of the contract of a device of the reference backend that encodes, submits, waits
//! and reads back. The wait of the watcher thread sleeps until a value it armed is reached or
//! its deadline passed: the thread that waits is kept in a box of one place, and a value
//! reached (the progress a test simulates) wakes it. A method whose part is not written yet
//! refuses by its name (`gpu.path_blocked`), never a false answer.

use core::sync::atomic::{Ordering, fence};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use t3dd_base::NanoDuration;
use t3dd_collections::BoundedQueue;

use crate::backend::objects::{NativeQueue, NativeWait};
use crate::backend::submit::{
    BatchList, EncodeReport, KeptBatch, KeptStale, NativeBatch, ReadRingId, SlotRead,
    SubmitBackend, WaitOutcome,
};
use crate::handle_table::HandleTable;
use crate::model::error::GpuError;
use crate::reference::open::ReferenceDevice;
use crate::tape::recorder::CommandTape;

/// Fixed (format): why the reference refuses a method whose part is not written yet.
const NOT_CARRIED_YET: &str = "the reference does not carry it yet";

/// The refusal of `method`, named, while the reference does not carry it.
const fn not_carried_yet(method: &'static str) -> GpuError {
    GpuError::PathBlocked {
        capability: method,
        reason: NOT_CARRIED_YET,
    }
}

/// The part of a device of the reference backend that executes: the thread that waits for a
/// value.
#[derive(Debug)]
pub(super) struct ReferenceExecution {
    /// The thread asleep in `wait_any`, if one is: a box of one place, the watcher thread
    /// being the only one that waits.
    waiter: BoundedQueue<Thread>,
}

impl ReferenceExecution {
    /// No thread waiting. Off the frame, at the opening of the device.
    pub(super) fn new() -> Self {
        Self {
            waiter: BoundedQueue::new(core::num::NonZeroUsize::MIN),
        }
    }

    /// Wakes the thread asleep in `wait_any`, if one is: a value was reached.
    pub(super) fn wake(&self) {
        // SeqCst: the value reached, written before, and the thread put in the box by the
        // waiter, which reads the values after its own fence: one of the two sees the other.
        fence(Ordering::SeqCst);
        if let Some(waiter) = self.waiter.pop() {
            waiter.unpark();
        }
    }

    /// Puts the calling thread in the box, then sleeps at most `left` (forever for `None`)
    /// unless `reached` already says yes; the thread is out of the box when this returns.
    fn sleep(&self, left: Option<Duration>, reached: impl Fn() -> bool) {
        let mut current = thread::current();
        while let Err(back) = self.waiter.push(current) {
            // A thread of a wait before still in the box: woken, it puts itself back.
            if let Some(other) = self.waiter.pop() {
                other.unpark();
            }
            current = back;
        }
        // SeqCst: see `wake`.
        fence(Ordering::SeqCst);
        if !reached() {
            match left {
                Some(left) => thread::park_timeout(left),
                None => thread::park(),
            }
        }
        // Out of the box, whatever woke it; a wake given meanwhile is a wake without cause of
        // a later sleep, which every wait admits.
        drop(self.waiter.pop());
    }
}

impl ReferenceDevice {
    /// Whether a value of `armed` is reached on its queue.
    fn any_reached(&self, armed: &[NativeWait]) -> bool {
        armed
            .iter()
            .any(|wait| self.objects.completed(wait.queue) >= wait.value)
    }
}

impl SubmitBackend for ReferenceDevice {
    fn encode(
        &self,
        _block: &[&CommandTape],
        _handles: &HandleTable<'_>,
        _part: u32,
        _out: &mut NativeBatch,
    ) -> EncodeReport {
        EncodeReport {
            refused: Some(not_carried_yet("encode")),
            ..EncodeReport::default()
        }
    }

    fn encode_kept(
        &self,
        _tape: &CommandTape,
        _handles: &HandleTable<'_>,
        _queue: NativeQueue,
    ) -> Result<KeptBatch, GpuError> {
        Err(not_carried_yet("encode_kept"))
    }

    fn submit(
        &self,
        _queue: NativeQueue,
        _batches: &mut BatchList,
        _waits: &[NativeWait],
    ) -> Result<u64, GpuError> {
        Err(not_carried_yet("submit"))
    }

    fn discard(&self, _batches: &mut BatchList) -> Result<(), GpuError> {
        Err(not_carried_yet("discard"))
    }

    fn resubmit_kept(
        &self,
        _queue: NativeQueue,
        _kept: &KeptBatch,
        _waits: &[NativeWait],
    ) -> Result<u64, KeptStale> {
        Err(KeptStale::Refused(not_carried_yet("resubmit_kept")))
    }

    fn wait_any(&self, armed: &[NativeWait], timeout: NanoDuration) -> WaitOutcome {
        // Computed once, on the monotonic clock; past what the clock holds, no deadline.
        let deadline = Instant::now().checked_add(Duration::from_nanos(timeout.0));
        loop {
            if self.any_reached(armed) {
                return WaitOutcome::Reached;
            }
            let left = match deadline {
                Some(deadline) => match deadline.checked_duration_since(Instant::now()) {
                    Some(left) if !left.is_zero() => Some(left),
                    _ => return WaitOutcome::TimedOut,
                },
                None => None,
            };
            self.execution.sleep(left, || self.any_reached(armed));
        }
    }

    fn create_readback_ring(&self, _slots: u32, _slot_bytes: u64) -> Result<ReadRingId, GpuError> {
        Err(not_carried_yet("create_readback_ring"))
    }

    fn release_readback_ring(&self, _ring: ReadRingId) -> Result<(), GpuError> {
        Err(not_carried_yet("release_readback_ring"))
    }

    fn read_slot(
        &self,
        _ring: ReadRingId,
        _slot: u32,
        _read: &mut dyn FnMut(&[u8]),
    ) -> Result<SlotRead, GpuError> {
        Err(not_carried_yet("read_slot"))
    }

    fn abandon_slot(&self, _ring: ReadRingId, _slot: u32) -> Result<(), GpuError> {
        Err(not_carried_yet("abandon_slot"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::retire::tests::{device, reference};

    /// Fixed (test): the deadline of a wait that times out.
    const DEADLINE: Duration = Duration::from_millis(60);
    /// Fixed (test): the deadline of a wait a value reached ends long before; a lost wake
    /// fails the test instead of holding it.
    const PATIENCE: Duration = Duration::from_secs(5);

    #[test]
    fn the_reference_wait_any_times_out_only_at_its_deadline() {
        let device = device(&DeviceOptions::default());
        let reference = reference(&device);
        let queue = NativeQueue(0);
        let reached = reference.simulate_submission(queue);
        reference.simulate_progress(queue, reached);
        let armed = [NativeWait {
            queue,
            value: reached,
        }];
        assert_eq!(
            reference.wait_any(&armed, NanoDuration(0)),
            WaitOutcome::Reached
        );
        let beyond = reference.simulate_submission(queue);
        let armed = [NativeWait {
            queue,
            value: beyond,
        }];
        // A wake given beforehand: a wake without cause of the sleep that follows.
        thread::current().unpark();
        let timeout = NanoDuration(u64::try_from(DEADLINE.as_nanos()).unwrap_or(u64::MAX));
        let started = Instant::now();
        assert_eq!(reference.wait_any(&armed, timeout), WaitOutcome::TimedOut);
        assert!(
            started.elapsed() >= DEADLINE,
            "timed out after {:?}, before its deadline",
            started.elapsed()
        );
    }

    #[test]
    fn a_value_reached_wakes_the_wait() {
        let device = device(&DeviceOptions::default());
        let reference = reference(&device);
        let queue = NativeQueue(0);
        let value = reference.simulate_submission(queue);
        let armed = [NativeWait { queue, value }];
        let patience = NanoDuration(u64::try_from(PATIENCE.as_nanos()).unwrap_or(u64::MAX));
        let started = Instant::now();
        let outcome = thread::scope(|scope| {
            let waiting = scope.spawn(|| reference.wait_any(&armed, patience));
            // The value is reached once the waiter is in the box, never before: only its wake
            // can end the wait before its deadline.
            while reference.execution.waiter.is_empty() {
                thread::yield_now();
            }
            reference.simulate_progress(queue, value);
            waiting.join()
        });
        assert!(matches!(outcome, Ok(WaitOutcome::Reached)));
        assert!(started.elapsed() < PATIENCE, "woken by the value reached");
    }
}
