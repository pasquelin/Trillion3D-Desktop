//! The case of the indirect batches: the count the card writes, read by the batch at its
//! execution, never past its most.

use crate::backend::submit::SkipReason;
use crate::conformance::cuts::AFTER_COPY;
use crate::conformance::{CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds, whole};
use crate::memory::kinds::{BufferUsage, TextureFormat, TextureUsage};
use crate::queue::QueueRole;
use crate::readback::ReadSource;
use crate::reference::ReferenceDevice;
use crate::tape::cut::{AccessMask, StageMask, SyncCut};
use crate::tape::format::{
    ColorAttachment, IndirectBatch, LoadAction, RenderPassDesc, StoreAction, TextureRegion,
};
use crate::tape::recorder::CommandTape;

/// Fixed (format): the bytes of one record of the arguments of a draw, four words.
const STRIDE: u32 = 16;
/// Fixed (format): the records the buffer of the arguments holds.
const RECORDS: u32 = 4;
/// Fixed (format): the most draws the batch reads.
const MOST: u32 = 2;
/// Fixed (format): the count the card writes, past the most.
const COUNT_WRITTEN: u32 = 3;
/// Fixed (format): the bytes of the buffer of the count.
const COUNT_BYTES: u64 = 16;
/// Fixed (format): the bytes of the count itself, one word.
const COUNT_WORD_BYTES: u64 = 4;
/// Fixed (format): the texels of the attachment of the pass of draws.
const TARGET_EXTENT: [u32; 2] = [4, 4];
/// Fixed (format): the colour the attachment is cleared to.
const CLEAR_COLOUR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The writes of copies and fills made visible to the reading of indirect arguments.
const BEFORE_INDIRECT: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::INDIRECT,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::INDIRECT_READ,
};

/// The draws the reference executed since its opening, on the reference backend only.
fn draws_of(stage: &Stage<'_>) -> Option<u64> {
    let reference: &ReferenceDevice = stage.device.realization().downcast_ref()?;
    Some(reference.indirect_draws())
}

/// The count written by a fill, then an indirect batch of at most `MOST` draws that reads it,
/// in one batch: every command encoded, the count read back as written; on the reference, the
/// draws executed are the count, never past the most. Then a batch whose records do not hold
/// its most: skipped and counted `Faulty` at its encoding, nothing executed.
pub(super) fn indirect_count(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let args_bytes = u64::from(STRIDE * RECORDS);
    // Filled and read back by copies, read by the batch as its arguments and its count.
    let usage = BufferUsage::COPY_SOURCE
        .with(BufferUsage::COPY_DESTINATION)
        .with(BufferUsage::INDIRECT);
    let (args, count) = (
        stage.buffer(args_bytes, usage)?,
        stage.buffer(COUNT_BYTES, usage)?,
    );
    let target = stage.texture(
        TARGET_EXTENT,
        TextureFormat::Rgba8Unorm,
        TextureUsage::RENDER_TARGET,
    )?;
    let colors = [ColorAttachment {
        target: TextureRegion {
            texture: target,
            mip: 0,
            layer: 0,
            x: 0,
            y: 0,
        },
        load: LoadAction::Clear(CLEAR_COLOUR),
        store: StoreAction::DontCare,
    }];
    let pass = RenderPassDesc {
        colors: &colors,
        depth: None,
        resumes: false,
        suspends: false,
    };
    let draws = |stage: &Stage<'_>, most| -> Result<CommandTape, CaseFailure> {
        stage.render(&pass, |recorder| {
            recorder.draw_indirect(&IndirectBatch {
                args: whole(args, args_bytes),
                count: whole(count, COUNT_WORD_BYTES),
                max_count: most,
                stride: STRIDE,
            });
        })
    };
    // Records of zeros: each draw, if the card draws it, draws nothing.
    let written = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(args, args_bytes), 0);
        pass.fill_buffer(whole(count, COUNT_BYTES), COUNT_WRITTEN);
        pass.cuts(&[BEFORE_INDIRECT]);
        Ok(())
    })?;
    let within = draws(stage, MOST)?;
    let mut ticket = None;
    let read = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[AFTER_COPY]);
        ticket = Some(
            pass.read_back(&stage.ring, ReadSource::Buffer(whole(count, COUNT_BYTES)))
                .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let before = draws_of(stage);
    let value = stage.run(QueueRole::Main, &[&written, &within, &read])?;
    stage.reach(QueueRole::Main, value)?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let bytes = stage.read(ticket, COUNT_BYTES)?;
    holds(
        every_word_is(&bytes, COUNT_WRITTEN),
        "the count the card wrote stays as written",
    )?;
    let executed = draws_of(stage);
    if let (Some(before), Some(executed)) = (before, executed) {
        holds(
            executed - before == u64::from(COUNT_WRITTEN.min(MOST)),
            "the batch draws its count, never past its most",
        )?;
    }
    // Past what its records hold: skipped at the encoding.
    let past = draws(stage, RECORDS + 1)?;
    let (batch, report) = stage.encode(QueueRole::Main, &[&past])?;
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    stage.reach(QueueRole::Main, value)?;
    holds(
        report.skipped[SkipReason::Faulty as usize] == 1,
        "a batch past its records is skipped and counted",
    )?;
    holds(draws_of(stage) == executed, "a batch skipped draws nothing")?;
    let mut seen = bytes;
    for skipped in report.skipped {
        seen.extend_from_slice(&skipped.to_le_bytes());
    }
    Ok(CaseOutcome::Played {
        footprint: footprint(&seen),
    })
}

#[cfg(test)]
mod tests {
    use crate::conformance::ConformanceCase;
    use crate::conformance::tests::played_on_the_reference;

    #[test]
    fn indirect_batch_count_from_gpu() {
        played_on_the_reference(ConformanceCase::IndirectCount);
    }
}
