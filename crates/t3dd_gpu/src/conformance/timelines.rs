//! The cases of the values of the queues: what a submission signals, what a queue reaches, and
//! a wait between two queues.

use crate::backend::objects::NativeWait;
use crate::backend::submit::BatchList;
use crate::conformance::cuts::AFTER_COPY;
use crate::conformance::{CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds, whole};
use crate::memory::kinds::DeviceObject;
use crate::queue::QueueRole;
use crate::readback::ReadSource;
use crate::tape::cut::SyncCut;
use crate::tape::format::BufferCopy;

/// Fixed (format): the bytes of the buffers of the cases of the queues.
const BUFFER_BYTES: u64 = 16;
/// Fixed (format): the word the queue of rank 0 writes; each next queue writes one more.
const FIRST_QUEUE_WORD: u32 = 0x0A0B_0C00;

impl Stage<'_> {
    /// Submits a list without batch on `role`: the value it signals after the work before it.
    fn submit_nothing(&self, role: QueueRole) -> Result<u64, CaseFailure> {
        let mut list = BatchList::with_places(1, 0);
        self.device
            .backend_ref()
            .submit(self.native(role), &mut list, &[])
            .map_err(|error| CaseFailure::refused("a list without batch is submitted", error))
    }
}

/// On each logical queue, a fill and its reading, then a list without batch: the value of the
/// list is past the one of the fill, the queue reaches both, and its value never goes back.
pub(super) fn queue_values(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let mut read = Vec::new();
    for (word, role) in (FIRST_QUEUE_WORD..).zip(QueueRole::ALL) {
        let filled = stage.copy_buffer(BUFFER_BYTES)?;
        let mut ticket = None;
        let tape = stage.copies(role, |pass| {
            pass.fill_buffer(whole(filled, BUFFER_BYTES), word);
            pass.cuts(&[AFTER_COPY]);
            ticket = Some(
                pass.read_back(&stage.ring, ReadSource::Buffer(whole(filled, BUFFER_BYTES)))
                    .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
            );
            Ok(())
        })?;
        let before = stage.device.completed(role);
        let filling = stage.run(role, &[&tape])?;
        let after = stage.submit_nothing(role)?;
        holds(after > filling, "a later submission signals a higher value")?;
        holds(
            filling > before,
            "a submission signals past what the queue reached",
        )?;
        stage.reach(role, after)?;
        holds(
            stage.device.completed(role) >= after,
            "the value a queue reached never goes back",
        )?;
        let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
        let bytes = stage.read(ticket, BUFFER_BYTES)?;
        holds(
            every_word_is(&bytes, word),
            "each queue writes its own word",
        )?;
        read.extend_from_slice(&bytes);
    }
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// A fill on the main queue, then, on the copy queue, a copy of what it wrote after a wait for
/// its value, and its reading: the copy sees the fill. The main queue is held on the reference,
/// so that the wait names a value submitted and not reached yet.
pub(super) fn wait_across_queues(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let (written, copied) = (
        stage.copy_buffer(BUFFER_BYTES)?,
        stage.copy_buffer(BUFFER_BYTES)?,
    );
    let handoff = SyncCut::Handoff {
        object: DeviceObject::Buffer(written),
        from: QueueRole::Main,
        to: QueueRole::Copy,
    };
    let write = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(written, BUFFER_BYTES), FIRST_QUEUE_WORD);
        pass.cuts(&[AFTER_COPY, handoff]);
        Ok(())
    })?;
    let mut ticket = None;
    let read = stage.copies(QueueRole::Copy, |pass| {
        pass.cuts(&[handoff, AFTER_COPY]);
        pass.copy_buffer(&BufferCopy {
            from: whole(written, BUFFER_BYTES),
            to: copied,
            to_offset: 0,
        });
        pass.cuts(&[AFTER_COPY]);
        ticket = Some(
            pass.read_back(&stage.ring, ReadSource::Buffer(whole(copied, BUFFER_BYTES)))
                .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let held = stage.hold(QueueRole::Main);
    let written_at = stage.run(QueueRole::Main, &[&write])?;
    let batch = stage.encode_whole(QueueRole::Copy, &[&read])?;
    let wait = NativeWait {
        queue: stage.native(QueueRole::Main),
        value: written_at,
    };
    let copied_at = stage.submit(QueueRole::Copy, batch, &[wait])?;
    drop(held);
    stage.reach(QueueRole::Copy, copied_at)?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let bytes = stage.read(ticket, BUFFER_BYTES)?;
    holds(
        every_word_is(&bytes, FIRST_QUEUE_WORD),
        "the copy after the wait sees the fill",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&bytes),
    })
}

#[cfg(test)]
mod tests {
    use crate::conformance::ConformanceCase;
    use crate::conformance::tests::played_on_the_reference;

    #[test]
    fn queue_values_follow_their_submissions() {
        played_on_the_reference(ConformanceCase::QueueValues);
    }

    #[test]
    fn a_wait_orders_two_queues() {
        played_on_the_reference(ConformanceCase::WaitAcrossQueues);
    }
}
