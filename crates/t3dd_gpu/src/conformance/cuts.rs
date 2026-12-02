//! The case of the cuts, and the cuts every case records between its dependent commands: the
//! tapes of the suite are correct code of the model, so that a realization that keeps only what
//! its API knows of a cut (§3.9) runs them as the reference does.

use crate::conformance::{CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds, whole};
use crate::model::handles::TextureId;
use crate::queue::QueueRole;
use crate::readback::ReadSource;
use crate::tape::cut::{AccessMask, Layout, StageMask, SubresourceRange, SyncCut};
use crate::tape::format::BufferCopy;

/// The writes of copies and fills made visible to the copies that follow.
pub(super) const AFTER_COPY: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COPY,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask(AccessMask::COPY_READ.0 | AccessMask::COPY_WRITE.0),
};

/// The writes of colour attachments made visible to the copies that follow.
pub(super) const AFTER_COLOUR: SyncCut = SyncCut::Stages {
    before: StageMask::COLOR_OUTPUT,
    after: StageMask::COPY,
    before_access: AccessMask::COLOR_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// The first level and layer, the only ones the textures of the suite have.
const FIRST_LEVEL: SubresourceRange = SubresourceRange {
    first_mip: 0,
    mips: 1,
    first_layer: 0,
    layers: 1,
};

/// The change of the layout of `texture` from `from` to `to`.
pub(super) const fn layout(texture: TextureId, from: Layout, to: Layout) -> SyncCut {
    SyncCut::Layout {
        texture,
        range: FIRST_LEVEL,
        from,
        to,
    }
}

/// Fixed (format): the bytes of the buffers of the case.
const BUFFER_BYTES: u64 = 32;
/// Fixed (format): the word the first tape writes.
const WRITTEN: u32 = 0x1234_5678;

/// A fill in one tape; in the next, of the same batch, a cut, then a copy that reads what the
/// fill wrote, and its reading: every command encoded, the cut among them, and the copy sees
/// the write.
pub(super) fn write_cut_read(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let (written, copied) = (
        stage.copy_buffer(BUFFER_BYTES)?,
        stage.copy_buffer(BUFFER_BYTES)?,
    );
    let write = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(written, BUFFER_BYTES), WRITTEN);
        Ok(())
    })?;
    let mut ticket = None;
    let read = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[AFTER_COPY]);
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
    let value = stage.run(QueueRole::Main, &[&write, &read])?;
    stage.reach(QueueRole::Main, value)?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let bytes = stage.read(ticket, BUFFER_BYTES)?;
    holds(
        every_word_is(&bytes, WRITTEN),
        "the copy after the cut reads what was written before it",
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
    fn a_cut_orders_a_write_before_its_read() {
        played_on_the_reference(ConformanceCase::CutBetweenWriteAndRead);
    }
}
