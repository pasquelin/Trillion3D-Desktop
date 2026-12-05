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
/// Fixed (format): the byte of the word the queue of rank 0 writes; each next queue writes one
/// more.
const FIRST_QUEUE_BYTE: u8 = 0x0A;
/// Fixed (math): a byte times this is a word of four bytes alike, which a realization that
/// fills by bytes writes too.
const EACH_BYTE: u32 = 0x0101_0101;

/// The word the queue of rank 0 writes.
fn first_queue_word() -> u32 {
    u32::from(FIRST_QUEUE_BYTE) * EACH_BYTE
}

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
    for (byte, role) in (FIRST_QUEUE_BYTE..).zip(QueueRole::ALL) {
        let word = u32::from(byte) * EACH_BYTE;
        let filled = stage.copy_buffer(BUFFER_BYTES)?;
        let source = ReadSource::Buffer(whole(filled, BUFFER_BYTES));
        let (tape, ticket) = stage.copies_read(role, source, |pass| {
            pass.fill_buffer(whole(filled, BUFFER_BYTES), word);
            pass.cuts(&[AFTER_COPY]);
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
        pass.fill_buffer(whole(written, BUFFER_BYTES), first_queue_word());
        pass.cuts(&[AFTER_COPY, handoff]);
        Ok(())
    })?;
    let source = ReadSource::Buffer(whole(copied, BUFFER_BYTES));
    let (read, ticket) = stage.copies_read(QueueRole::Copy, source, |pass| {
        pass.cuts(&[handoff, AFTER_COPY]);
        pass.copy_buffer(&BufferCopy {
            from: whole(written, BUFFER_BYTES),
            to: copied,
            to_offset: 0,
        });
        pass.cuts(&[AFTER_COPY]);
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
    let bytes = stage.read(ticket, BUFFER_BYTES)?;
    holds(
        every_word_is(&bytes, first_queue_word()),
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
