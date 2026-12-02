//! The case of reading back to the processor: a case lent once its writer is done, never
//! before, then once. The outcome of a case never written is not compared: only the reference
//! carries its mark until the boundaries of the realizations do.

use crate::conformance::cuts::AFTER_COPY;
use crate::conformance::{CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds, whole};
use crate::model::error::GpuError;
use crate::queue::QueueRole;
use crate::readback::{ReadOutcome, ReadSource};

/// Fixed (format): the bytes of the buffer read back.
const BUFFER_BYTES: u64 = 16;
/// Fixed (format): the word it is filled with.
const WRITTEN: u32 = 0x7E57_0001;

/// A fill and its reading: before the submission, and after it while its queue has not reached
/// it (on the reference, whose queue is held), the reading says `NotYet` without lending a
/// byte; once the queue reached it, the bytes are lent once, and the case is free after.
pub(super) fn read_once_written(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let filled = stage.copy_buffer(BUFFER_BYTES)?;
    let mut ticket = None;
    let tape = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(filled, BUFFER_BYTES), WRITTEN);
        pass.cuts(&[AFTER_COPY]);
        ticket = Some(
            pass.read_back(&stage.ring, ReadSource::Buffer(whole(filled, BUFFER_BYTES)))
                .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let mut ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let slot = ticket.slot();
    let held = stage.hold(QueueRole::Main);
    let batch = stage.encode_whole(QueueRole::Main, &[&tape])?;
    let mut lent = false;
    let early = stage
        .ring
        .try_take(stage.device, ticket, &mut |_| lent = true);
    ticket = match early {
        Ok(ReadOutcome::NotYet(again)) if !lent => again,
        _ => {
            return Err(stage.discard(
                batch,
                CaseFailure::because("a case is never lent before its batch is submitted"),
            ));
        }
    };
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    if held.is_some() {
        let pending = stage
            .ring
            .try_take(stage.device, ticket, &mut |_| lent = true)
            .map_err(|refused| CaseFailure::refused("a reading is taken", refused.error))?;
        ticket = match pending {
            ReadOutcome::NotYet(again) if !lent => again,
            _ => {
                return Err(CaseFailure::because(
                    "a case is never lent before its queue reached its writer",
                ));
            }
        };
    }
    drop(held);
    stage.reach(QueueRole::Main, value)?;
    let bytes = stage.read(ticket, BUFFER_BYTES)?;
    holds(
        every_word_is(&bytes, WRITTEN),
        "the bytes lent are those written",
    )?;
    let again = stage
        .device
        .backend_ref()
        .read_slot(stage.ring.id(), slot, &mut |_| lent = true);
    holds(
        again == Err(GpuError::ReadbackNotRequested) && !lent,
        "a case read is lent once, then free",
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
    fn a_slot_is_read_once_its_writer_is_done() {
        played_on_the_reference(ConformanceCase::ReadOnceWritten);
    }
}
