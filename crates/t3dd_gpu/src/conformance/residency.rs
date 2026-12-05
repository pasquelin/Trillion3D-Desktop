//! The case of the residency of a resource of its own allocation, named in the batch of its
//! creation (§3.8): executed on the APIs that make it resident at once, skipped and counted
//! as not resident yet on those that commit it at the service point that follows.

use crate::backend::submit::SkipReason;
use crate::conformance::{CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds};
use crate::queue::QueueRole;
use crate::tape::format::{BufferRange, BufferRef};

/// Fixed (format): the bytes of the buffer the case fills and reads, at its start.
const FILLED_BYTES: u64 = 16;
/// Fixed (format): the word it fills them with, its four bytes alike, which a realization that
/// fills by bytes writes too.
const WRITTEN: u32 = 0x1C1C_1C1C;

/// A buffer of the size from which a resource has an allocation of its own, filled in the
/// batch of its creation, no service point between: the fill executed, then read back as
/// written; or skipped and counted `NotResidentYet`, which the case says.
pub(super) fn own_allocation(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let bytes = stage.device.objects.dedicated_min_bytes();
    let own = stage.copy_buffer(bytes)?;
    let start = BufferRange {
        buffer: BufferRef::Buffer(own),
        offset: 0,
        bytes: FILLED_BYTES,
    };
    let fill = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(start, WRITTEN);
        Ok(())
    })?;
    let (batch, report) = stage.encode_unserved(QueueRole::Main, &[&fill])?;
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    stage.reach(QueueRole::Main, value)?;
    if report.skipped[SkipReason::NotResidentYet as usize] == 1 && report.commands == 0 {
        return Ok(CaseOutcome::SkippedAndCounted {
            reason: SkipReason::NotResidentYet,
        });
    }
    if let Some(skipped) = report.first_skip {
        return Err(CaseFailure::refused(
            "a fill is executed, or skipped as not resident yet",
            skipped,
        ));
    }
    let read = stage.read_buffer(start)?;
    holds(
        every_word_is(&read, WRITTEN),
        "a fill in the batch of its creation writes its words",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

#[cfg(test)]
mod tests {
    use crate::conformance::ConformanceCase;
    use crate::conformance::tests::played_on_the_reference;

    #[test]
    fn own_allocation_named_in_its_creation_image() {
        played_on_the_reference(ConformanceCase::OwnAllocationInItsCreationImage);
    }
}
