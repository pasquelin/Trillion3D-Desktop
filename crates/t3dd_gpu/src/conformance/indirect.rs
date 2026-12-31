//! The case of the indirect batches: the count the card writes, read by the batch at its
//! execution, never past its most.

use crate::backend::submit::SkipReason;
use crate::conformance::copies::upload;
use crate::conformance::cuts::{AFTER_COPY, layout};
use crate::conformance::{
    CaseFailure, CaseOutcome, NO_TEST_SHADERS, Stage, every_word_is, footprint, holds, whole,
};
use crate::memory::kinds::{BufferUsage, TextureFormat, TextureUsage};
use crate::model::handles::PipelineId;
use crate::queue::QueueRole;
use crate::readback::ReadSource;
use crate::reference::ReferenceDevice;
use crate::tape::cut::{AccessMask, Layout, StageMask, SyncCut};
use crate::tape::format::{
    BufferCopy, BufferRange, BufferRef, ColorAttachment, DRAW_ARGS_BYTES, IndirectBatch,
    LoadAction, RenderPassDesc, StoreAction, TextureRegion,
};
use crate::tape::recorder::CommandTape;

/// Fixed (format): the bytes of one record of the arguments of a draw, four words.
const STRIDE: u32 = t3dd_base::saturated_u32_of(DRAW_ARGS_BYTES);
/// Fixed (format): the records the buffer of the arguments holds.
const RECORDS: u32 = 4;
/// Fixed (format): the most draws the batch reads.
const MOST: u32 = 2;
/// Fixed (format): the count the card writes, past the most, its four bytes alike, which a
/// realization that fills by bytes writes too.
const COUNT_WRITTEN: u32 = 0x0303_0303;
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
    stage.reference().map(ReferenceDevice::indirect_draws)
}

/// Plays `body` with the pipeline of the triangle of the sealed test shaders, made for a target
/// of `Rgba8Unorm`, then gives it back: a draw needs a render pipeline posed (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 12). Unplayable, said, without the sealed
/// test shaders.
fn with_triangle(
    stage: &mut Stage<'_>,
    body: impl FnOnce(&mut Stage<'_>, PipelineId) -> Result<CaseOutcome, CaseFailure>,
) -> Result<CaseOutcome, CaseFailure> {
    let Some(pipeline) = stage.drawing_pipeline(TextureFormat::Rgba8Unorm)? else {
        return Ok(CaseOutcome::Unplayable {
            why: NO_TEST_SHADERS,
        });
    };
    let played = body(stage, pipeline);
    let given_back = stage.device.release_pipeline(pipeline);
    let played = played?;
    given_back.map_err(|error| {
        CaseFailure::refused("the pipeline of the triangle is given back", error)
    })?;
    Ok(played)
}

/// The count written by a fill, then an indirect batch of at most `MOST` draws that reads it, on
/// the pipeline of the triangle, in one batch: every command encoded, the count read back as
/// written; on the reference, the draws executed are the count, never past the most. Then a batch
/// whose records do not hold its most: skipped and counted `Faulty` at its encoding, nothing
/// executed. Unplayable, said, without the sealed test shaders.
pub(super) fn indirect_count(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    with_triangle(stage, count_draws)
}

/// The body of `indirect_count`, its pipeline made.
fn count_draws(stage: &mut Stage<'_>, pipeline: PipelineId) -> Result<CaseOutcome, CaseFailure> {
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
        target: TextureRegion::corner(target),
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
        let mut posed = Ok(());
        let tape = stage.render(&pass, |recorder| {
            posed = recorder.set_pipeline(pipeline);
            recorder.draw_indirect(&IndirectBatch {
                args: whole(args, args_bytes),
                count: whole(count, COUNT_WORD_BYTES),
                max_count: most,
                stride: STRIDE,
            });
        })?;
        posed.map_err(|error| CaseFailure::refused("the pipeline is posed", error))?;
        Ok(tape)
    };
    // Records of zeros: each draw, if the card draws it, draws nothing.
    let written = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(args, args_bytes), 0);
        pass.fill_buffer(whole(count, COUNT_BYTES), COUNT_WRITTEN);
        // The target made undefined, brought to a target of colour before the draws.
        pass.cuts(&[
            BEFORE_INDIRECT,
            layout(target, Layout::Undefined, Layout::ColorTarget),
        ]);
        Ok(())
    })?;
    let within = draws(stage, MOST)?;
    let source = ReadSource::Buffer(whole(count, COUNT_BYTES));
    let (read, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
        pass.cuts(&[AFTER_COPY]);
        Ok(())
    })?;
    let before = draws_of(stage);
    let value = stage.run(QueueRole::Main, &[&written, &within, &read])?;
    stage.reach(QueueRole::Main, value)?;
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
        report.skipped[SkipReason::Faulty.rank()] == 1,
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

/// Fixed (format): the arguments of the one draw that draws, as the card reads them: three
/// vertices of one instance from the first vertex and the first instance; then, sixteen bytes on,
/// a draw of no vertex.
const ONE_DRAW: [u32; 8] = [3, 1, 0, 0, 0, 1, 0, 0];
/// Fixed (format): the bytes of the arguments of the two draws of [`ONE_DRAW`].
const TWO_DRAWS_BYTES: u64 = DRAW_ARGS_BYTES * 2;
/// Fixed (format): an offset off the word of the arguments.
const OFF_THE_WORD: u64 = 2;
/// Fixed (format): arguments cut short, one word less than a draw reads.
const CUT_SHORT: u64 = DRAW_ARGS_BYTES - size_of::<u32>() as u64;
/// Fixed (format): the draws refused at their encoding: off their word, cut short, in a buffer
/// without the use `INDIRECT`.
const REFUSED_DRAWS: u32 = 3;

/// `one_indirect_draw_reads_its_arguments`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
/// §14, lot `metal-dessin`; spec `331-carte-graphique-metal-dessin-et-calcul` point 13): the
/// arguments of two draws uploaded and copied into a buffer of the use `INDIRECT`, then, after a
/// cut, a render pass that poses the pipeline of the triangle of the sealed test shaders and draws
/// each by `draw_one_indirect`, in one batch: every command encoded, the arguments read back as
/// written; on the reference, one draw executed, the one of no vertex none. Then three draws
/// refused at their encoding, each counted `Faulty`, nothing executed: off their word, cut short,
/// in a buffer without the use `INDIRECT`. Unplayable, said, without the sealed test shaders.
pub(super) fn one_indirect_draw(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    with_triangle(stage, draw_one_indirect)
}

/// The body of `one_indirect_draw`, its pipeline made.
fn draw_one_indirect(
    stage: &mut Stage<'_>,
    pipeline: PipelineId,
) -> Result<CaseOutcome, CaseFailure> {
    stage.open_uploads()?;
    let usage = BufferUsage::COPY_SOURCE
        .with(BufferUsage::COPY_DESTINATION)
        .with(BufferUsage::INDIRECT);
    let args = stage.buffer(TWO_DRAWS_BYTES, usage)?;
    let plain = stage.copy_buffer(DRAW_ARGS_BYTES)?;
    let target = stage.texture(
        TARGET_EXTENT,
        TextureFormat::Rgba8Unorm,
        TextureUsage::RENDER_TARGET,
    )?;
    let colors = [ColorAttachment {
        target: TextureRegion::corner(target),
        load: LoadAction::Clear(CLEAR_COLOUR),
        store: StoreAction::DontCare,
    }];
    let pass = RenderPassDesc {
        colors: &colors,
        depth: None,
        resumes: false,
        suspends: false,
    };
    let at = |buffer, offset, bytes| BufferRange {
        buffer: BufferRef::Buffer(buffer),
        offset,
        bytes,
    };
    let draws = |stage: &Stage<'_>, ranges: &[BufferRange]| -> Result<CommandTape, CaseFailure> {
        let mut posed = Ok(());
        let tape = stage.render(&pass, |recorder| {
            posed = recorder.set_pipeline(pipeline);
            for range in ranges {
                recorder.draw_one_indirect(*range);
            }
        })?;
        posed.map_err(|error| CaseFailure::refused("the pipeline is posed", error))?;
        Ok(tape)
    };
    let mut sent = Vec::with_capacity(ONE_DRAW.len() * size_of::<u32>());
    for word in ONE_DRAW {
        sent.extend_from_slice(&word.to_le_bytes());
    }
    let written = stage.copies(QueueRole::Main, |pass| {
        let from = upload(pass, &sent)?;
        pass.copy_buffer(&BufferCopy {
            from,
            to: args,
            to_offset: 0,
        });
        // The target made undefined, brought to a target of colour before the draws.
        pass.cuts(&[
            BEFORE_INDIRECT,
            layout(target, Layout::Undefined, Layout::ColorTarget),
        ]);
        Ok(())
    })?;
    let one = draws(
        stage,
        &[
            at(args, 0, DRAW_ARGS_BYTES),
            at(args, DRAW_ARGS_BYTES, DRAW_ARGS_BYTES),
        ],
    )?;
    let source = ReadSource::Buffer(whole(args, TWO_DRAWS_BYTES));
    let (read, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
        pass.cuts(&[AFTER_INDIRECT]);
        Ok(())
    })?;
    let before = draws_of(stage);
    let (batch, report) = stage.encode(QueueRole::Main, &[&written, &one, &read])?;
    holds(
        report.skipped.iter().all(|skipped| *skipped == 0),
        "every command is encoded",
    )?;
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    stage.reach(QueueRole::Main, value)?;
    let bytes = stage.read(ticket, TWO_DRAWS_BYTES)?;
    holds(bytes == sent, "the arguments stay as written")?;
    let executed = draws_of(stage);
    if let (Some(before), Some(executed)) = (before, executed) {
        holds(
            executed - before == 1,
            "the draw reads its arguments: one drawn, the one of no vertex none",
        )?;
    }
    let refused = draws(
        stage,
        &[
            at(args, OFF_THE_WORD, DRAW_ARGS_BYTES),
            at(args, 0, CUT_SHORT),
            at(plain, 0, DRAW_ARGS_BYTES),
        ],
    )?;
    let (batch, report) = stage.encode(QueueRole::Main, &[&refused])?;
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    stage.reach(QueueRole::Main, value)?;
    holds(
        report.skipped[SkipReason::Faulty.rank()] == REFUSED_DRAWS,
        "each draw refused at its encoding is skipped and counted",
    )?;
    holds(draws_of(stage) == executed, "a draw skipped draws nothing")?;
    let mut seen = bytes;
    for skipped in report.skipped {
        seen.extend_from_slice(&skipped.to_le_bytes());
    }
    Ok(CaseOutcome::Played {
        footprint: footprint(&seen),
    })
}

/// The arguments written by the card made visible to the reading of the copies that follow.
const AFTER_INDIRECT: SyncCut = SyncCut::Stages {
    before: StageMask::INDIRECT,
    after: StageMask::COPY,
    before_access: AccessMask::INDIRECT_READ,
    after_access: AccessMask::COPY_READ,
};

#[cfg(test)]
mod tests {
    use crate::conformance::ConformanceCase;
    use crate::conformance::tests::played_on_the_reference;

    /// Played on the reference first, with the sealed test shaders; unplayable, said, without
    /// them.
    #[test]
    fn indirect_batch_count_from_gpu() {
        played_on_the_reference(ConformanceCase::IndirectCount);
    }

    /// Played on the reference first, with the sealed test shaders; unplayable, said, without
    /// them.
    #[test]
    fn one_indirect_draw_reads_its_arguments() {
        played_on_the_reference(ConformanceCase::OneIndirectDraw);
    }
}
