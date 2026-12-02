//! The submission of an image (§3.11): the exclusive node after the encoding takes the batches
//! of the blocks in their order, one list per native queue, and hands each list to the
//! realization in one submission, its waits first. An image is never submitted by halves on a
//! fault of construction: every list of the node is borrowed before any case is touched, and a
//! refused image discards its batches in the same image, or leaves them in their cases for the
//! plan of the next image to throw.

use std::sync::{Arc, Weak};

use atomic_refcell::AtomicRefMut;
use t3dd_base::HasErrorCode;
use t3dd_journal::journal;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::backend::objects::{NativeQueue, NativeWait};
use crate::backend::submit::{BatchList, EncodeReport};
use crate::device::GpuDevice;
use crate::encode::add;
use crate::model::error::codes;
use crate::module::GPU_CHANNEL;
use crate::queue::QueueRole;
use crate::retire::widen;

/// The node that submits the batches of an image (§3.11), exclusive, after the encoding. It
/// holds its device weakly: the device closed, it does nothing.
#[derive(Debug)]
pub struct SubmitTask {
    device: Weak<GpuDevice>,
}

impl SubmitTask {
    /// The submission node of `device`, off the image.
    pub fn new(device: &Arc<GpuDevice>) -> Self {
        Self {
            device: Arc::downgrade(device),
        }
    }
}

impl ExclusiveTask for SubmitTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        if let Some(device) = self.device.upgrade() {
            device.submit_image();
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

impl GpuDevice {
    /// Submits the batches of the image in progress: no wait, no allocation.
    pub(crate) fn submit_image(&self) {
        let work = &self.image;
        // First every list of the node: one refused, nothing is taken nor submitted, the
        // batches stay in their cases and the plan of the next image throws them.
        let mut lists: [Option<AtomicRefMut<'_, BatchList>>; QueueRole::COUNT] =
            core::array::from_fn(|_| None);
        for (held, cell) in lists.iter_mut().zip(work.lists.iter()) {
            match cell.try_borrow_mut() {
                Ok(list) => *held = Some(list),
                Err(_) => {
                    work.refuse(codes::USAGE_MISMATCH);
                    return work.say_refused();
                }
            }
        }
        // A list found filled: a panic between `push` and `submit`.
        for list in lists.iter_mut().flatten() {
            work.discard_list(self, list);
        }
        // The batches of the blocks, in their order, each into the list of its queue.
        let mut report = EncodeReport::default();
        for block in 0..work.blocks.cases() {
            let taken = work.blocks.write(block, |case| case.take());
            let (batch, encoded) = match taken {
                Ok(taken) => taken,
                Err(error) => {
                    work.refuse(error.code());
                    continue;
                }
            };
            add(&mut report, &encoded);
            if batch.is_empty() {
                continue;
            }
            let Some(list) = lists
                .get_mut(widen(batch.queue().0))
                .and_then(Option::as_mut)
            else {
                work.refuse(codes::USAGE_MISMATCH);
                continue;
            };
            if let Err(batch) = list.push(batch) {
                work.refuse(codes::TABLE_FULL);
                work.discard_list(self, list);
                if let Err(batch) = list.push(batch) {
                    drop(batch);
                }
            }
        }
        if let Some(error) = report.refused {
            work.refuse(error.code());
        }
        say_skipped(&report);
        let Some(tapes) = work.lent_mut() else {
            for list in lists.iter_mut().flatten() {
                work.discard_list(self, list);
            }
            return;
        };
        if work.is_refused() {
            for list in lists.iter_mut().flatten() {
                work.discard_list(self, list);
            }
            return work.say_refused();
        }
        let mut submitted = false;
        for (queue, list) in lists.iter_mut().enumerate() {
            let Some(list) = list else {
                continue;
            };
            if list.as_slice().is_empty() {
                continue;
            }
            let queue = NativeQueue(u32::try_from(queue).unwrap_or(u32::MAX));
            let mut waits = [NativeWait { queue, value: 0 }; QueueRole::COUNT];
            let count = tapes.native_waits(self.queues(), queue, &mut waits);
            let waits = waits.get(..count).unwrap_or(&[]);
            match self.backend_ref().submit(queue, list, waits) {
                Ok(_) => submitted = true,
                Err(error) => {
                    // The token held: the deposit of an image behind it is not written in
                    // this layer yet; the image is refused, its batches discarded.
                    work.discard_list(self, list);
                    work.refuse(error.code());
                }
            }
        }
        if work.is_refused() {
            work.say_refused();
        }
        if submitted {
            self.objects.ask_service();
        }
    }
}

/// Says in the journal, channel `gpu`, the commands the image skipped, one line at most, with
/// the refusal of the first.
fn say_skipped(report: &EncodeReport) {
    let skipped: u64 = report.skipped.iter().copied().map(u64::from).sum();
    if skipped == 0 {
        return;
    }
    let first = report
        .first_skip
        .map_or(codes::USAGE_MISMATCH, |error| error.code());
    // In the order of `SkipReason::ALL`.
    let [stale, destroyed, resident, faulty, blocked] = report.skipped;
    journal!(
        warn,
        GPU_CHANNEL,
        "{} commands of an image skipped at their encoding, the first refused by {} (stale {}, destroyed {}, not resident {}, at fault {}, blocked {})",
        skipped,
        first,
        stale,
        destroyed,
        resident,
        faulty,
        blocked
    );
}
