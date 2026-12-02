//! The cases of copies, fills, clears and uploads.

use crate::conformance::cuts::{AFTER_COLOUR, AFTER_COPY, layout};
use crate::conformance::{CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds, whole};
use crate::memory::kinds::{TextureFormat, TextureUsage};
use crate::model::handles::TextureId;
use crate::queue::QueueRole;
use crate::readback::ReadSource;
use crate::tape::cut::Layout;
use crate::tape::format::{
    BufferCopy, BufferRange, BufferTexels, ColorAttachment, LoadAction, RenderPassDesc,
    StoreAction, TextureCopy, TextureRegion,
};
use crate::tape::recorder::PassRecorder;

/// Fixed (format): the bytes of the buffers of the cases of copies and fills.
const BUFFER_BYTES: u64 = 64;
/// Fixed (format): the word a buffer is filled with first.
const FIRST_WORD: u32 = 0x5A5A_C3C3;
/// Fixed (format): the word a range of it is filled with next.
const SECOND_WORD: u32 = 0x0F1E_2D3C;
/// Fixed (format): where the range filled or copied over starts, and its bytes.
const MIDDLE: (u64, u64) = (16, 32);
/// Fixed (format): the texels of the textures of the cases of copies, a width and a
/// height that no API pads to.
const TEXTURE_EXTENT: [u32; 2] = [3, 2];
/// Fixed (format): the texels of the attachment the case of a clear clears.
const CLEARED_EXTENT: [u32; 2] = [4, 4];
/// Fixed (format): the colour of a clear, each channel 0 or 1, which every format writes
/// exactly.
const CLEAR_COLOUR: [f32; 4] = [1.0, 0.0, 1.0, 1.0];
/// Fixed (format): that colour as texels of `rgba8_unorm`.
const CLEARED_TEXEL: [u8; 4] = [255, 0, 255, 255];
/// Fixed (format): the uploads of the case of the slices, each in steps of the alignment
/// of the slices of the ring, so that each slice ends where the next begins: an overlap of a
/// single byte shows.
const SLICE_STEPS: [u64; 6] = [1, 3, 2, 1, 4, 2];

/// The pattern of `bytes` bytes the cases upload: no two neighbouring bytes alike, never 0.
fn pattern(bytes: u64) -> Vec<u8> {
    (0..bytes)
        .map(|at| {
            u8::try_from(at % u64::from(u8::MAX))
                .unwrap_or(0)
                .wrapping_add(1)
        })
        .collect()
}

/// Uploads `bytes` in the pass `pass`: the range of the ring they lie in.
fn upload(pass: &mut PassRecorder<'_>, bytes: &[u8]) -> Result<BufferRange, CaseFailure> {
    pass.upload(bytes.len(), &mut |slice| {
        // The slice holds exactly the bytes asked: the write is never refused.
        let _ = slice.write(0, bytes);
    })
    .map_err(|error| CaseFailure::refused("an upload is taken", error))
}

/// The corner of the first level and layer of `texture`.
const fn corner(texture: TextureId) -> TextureRegion {
    TextureRegion {
        texture,
        mip: 0,
        layer: 0,
        x: 0,
        y: 0,
    }
}

/// Bytes uploaded, copied into a buffer filled before, then from it into another.
pub(super) fn buffer_copy(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    stage.open_uploads()?;
    let (first, second) = (
        stage.copy_buffer(BUFFER_BYTES)?,
        stage.copy_buffer(BUFFER_BYTES)?,
    );
    let (at, bytes) = MIDDLE;
    let sent = pattern(bytes);
    let mut ticket = None;
    let tape = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(first, BUFFER_BYTES), FIRST_WORD);
        pass.cuts(&[AFTER_COPY]);
        let from = upload(pass, &sent)?;
        pass.copy_buffer(&BufferCopy {
            from,
            to: first,
            to_offset: at,
        });
        pass.cuts(&[AFTER_COPY]);
        pass.copy_buffer(&BufferCopy {
            from: whole(first, BUFFER_BYTES),
            to: second,
            to_offset: 0,
        });
        pass.cuts(&[AFTER_COPY]);
        ticket = Some(
            pass.read_back(&stage.ring, ReadSource::Buffer(whole(second, BUFFER_BYTES)))
                .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let read = stage.read(ticket, BUFFER_BYTES)?;
    let (head, rest) = read.split_at(usize::try_from(at).unwrap_or(0).min(read.len()));
    let (middle, tail) = rest.split_at(usize::try_from(bytes).unwrap_or(0).min(rest.len()));
    holds(
        every_word_is(head, FIRST_WORD),
        "the fill stays before the copy",
    )?;
    holds(
        middle == sent.as_slice(),
        "the bytes uploaded arrive at their offset",
    )?;
    holds(
        every_word_is(tail, FIRST_WORD),
        "the fill stays after the copy",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// Texels uploaded into a texture, copied into another, then read back row by row.
pub(super) fn texture_copy(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    stage.open_uploads()?;
    let format = TextureFormat::Rgba8Unorm;
    let usage = TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION);
    let (from, to) = (
        stage.texture(TEXTURE_EXTENT, format, usage)?,
        stage.texture(TEXTURE_EXTENT, format, usage)?,
    );
    let [width, height] = TEXTURE_EXTENT;
    let row = u64::from(width) * format.texel_bytes();
    // The rows uploaded, each on the alignment of the slices the profile asks.
    let align = u64::from(
        stage
            .device
            .capabilities()
            .profile()
            .limits
            .upload_align_bytes,
    )
    .max(1);
    let pitch = row.next_multiple_of(align);
    let texels = pattern(row * u64::from(height));
    let mut sent = vec![0; usize::try_from(pitch * u64::from(height)).unwrap_or(0)];
    for (place, each) in sent
        .chunks_mut(usize::try_from(pitch).unwrap_or(1))
        .zip(texels.chunks(usize::try_from(row).unwrap_or(1)))
    {
        place[..each.len()].copy_from_slice(each);
    }
    let mut ticket = None;
    let tape = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[
            layout(from, Layout::Undefined, Layout::CopyDestination),
            layout(to, Layout::Undefined, Layout::CopyDestination),
        ]);
        let range = upload(pass, &sent)?;
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels {
                range,
                row_bytes: u32::try_from(pitch).unwrap_or(u32::MAX),
            },
            to: corner(from),
            extent: TEXTURE_EXTENT,
        });
        pass.cuts(&[
            AFTER_COPY,
            layout(from, Layout::CopyDestination, Layout::CopySource),
        ]);
        pass.copy_texture(&TextureCopy::TextureToTexture {
            from: corner(from),
            to: corner(to),
            extent: TEXTURE_EXTENT,
        });
        pass.cuts(&[
            AFTER_COPY,
            layout(to, Layout::CopyDestination, Layout::CopySource),
        ]);
        ticket = Some(
            pass.read_back(
                &stage.ring,
                ReadSource::Texture {
                    from: corner(to),
                    extent: TEXTURE_EXTENT,
                    format,
                },
            )
            .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let read = stage.read(ticket, row)?;
    holds(read == texels, "the texels arrive row by row")?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// A buffer filled whole, then a range of it with another word.
pub(super) fn buffer_fill(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let filled = stage.copy_buffer(BUFFER_BYTES)?;
    let (at, bytes) = MIDDLE;
    let mut ticket = None;
    let tape = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(filled, BUFFER_BYTES), FIRST_WORD);
        pass.cuts(&[AFTER_COPY]);
        pass.fill_buffer(
            BufferRange {
                offset: at,
                bytes,
                ..whole(filled, BUFFER_BYTES)
            },
            SECOND_WORD,
        );
        pass.cuts(&[AFTER_COPY]);
        ticket = Some(
            pass.read_back(&stage.ring, ReadSource::Buffer(whole(filled, BUFFER_BYTES)))
                .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let read = stage.read(ticket, BUFFER_BYTES)?;
    let (head, rest) = read.split_at(usize::try_from(at).unwrap_or(0).min(read.len()));
    let (middle, tail) = rest.split_at(usize::try_from(bytes).unwrap_or(0).min(rest.len()));
    holds(
        every_word_is(head, FIRST_WORD),
        "the first fill stays before the range",
    )?;
    holds(
        every_word_is(middle, SECOND_WORD),
        "the range holds its own word",
    )?;
    holds(
        every_word_is(tail, FIRST_WORD),
        "the first fill stays after the range",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// A colour attachment cleared by its render pass, then read back.
pub(super) fn texture_clear(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let format = TextureFormat::Rgba8Unorm;
    let target = stage.texture(
        CLEARED_EXTENT,
        format,
        TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
    )?;
    let colors = [ColorAttachment {
        target: corner(target),
        load: LoadAction::Clear(CLEAR_COLOUR),
        store: StoreAction::Store,
    }];
    let pass = RenderPassDesc {
        colors: &colors,
        depth: None,
        resumes: false,
        suspends: false,
    };
    let clear = stage.render(&pass, |_| {})?;
    let mut ticket = None;
    let read_tape = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[
            AFTER_COLOUR,
            layout(target, Layout::ColorTarget, Layout::CopySource),
        ]);
        ticket = Some(
            pass.read_back(
                &stage.ring,
                ReadSource::Texture {
                    from: corner(target),
                    extent: CLEARED_EXTENT,
                    format,
                },
            )
            .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&clear, &read_tape])?;
    stage.reach(QueueRole::Main, value)?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let row = u64::from(CLEARED_EXTENT[0]) * format.texel_bytes();
    let read = stage.read(ticket, row)?;
    holds(
        every_word_is(&read, u32::from_le_bytes(CLEARED_TEXEL)),
        "every texel holds the colour of the clear",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// Uploads of several sizes, each slice marked with its own byte, each copied into its own
/// place of one buffer, read back: each place holds its own mark, so that no slice overlapped
/// another before the copies ran.
pub(super) fn upload_slices(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    stage.open_uploads()?;
    let align = u64::from(
        stage
            .device
            .capabilities()
            .profile()
            .limits
            .upload_align_bytes,
    )
    .max(1);
    let sizes = SLICE_STEPS.map(|steps| steps * align);
    let total = sizes.iter().sum();
    let target = stage.copy_buffer(total)?;
    let mut ticket = None;
    let tape = stage.copies(QueueRole::Main, |pass| {
        // Every slice is taken and written before any copy runs.
        let mut ranges = Vec::with_capacity(sizes.len());
        for (mark, bytes) in (1..).zip(sizes) {
            let marked = vec![mark; usize::try_from(bytes).unwrap_or(0)];
            ranges.push(upload(pass, &marked)?);
        }
        let mut at = 0;
        for from in ranges {
            pass.copy_buffer(&BufferCopy {
                from,
                to: target,
                to_offset: at,
            });
            at += from.bytes;
        }
        pass.cuts(&[AFTER_COPY]);
        ticket = Some(
            pass.read_back(&stage.ring, ReadSource::Buffer(whole(target, total)))
                .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let read = stage.read(ticket, total)?;
    let mut rest = read.as_slice();
    // What the case saw, the same whatever the alignment: each mark and its steps.
    let mut seen = Vec::with_capacity(sizes.len());
    for ((mark, bytes), steps) in (1_u8..).zip(sizes).zip(SLICE_STEPS) {
        let (place, after) = rest.split_at(usize::try_from(bytes).unwrap_or(0).min(rest.len()));
        holds(
            !place.is_empty() && place.iter().all(|byte| *byte == mark),
            "each slice holds its own mark, never another's",
        )?;
        seen.push(mark);
        seen.push(u8::try_from(steps).unwrap_or(u8::MAX));
        rest = after;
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
    fn a_buffer_copy_arrives_whole() {
        played_on_the_reference(ConformanceCase::BufferCopy);
    }

    #[test]
    fn a_texture_copy_keeps_its_texels() {
        played_on_the_reference(ConformanceCase::TextureCopy);
    }

    #[test]
    fn a_fill_writes_every_word() {
        played_on_the_reference(ConformanceCase::BufferFill);
    }

    #[test]
    fn a_clear_writes_its_colour() {
        played_on_the_reference(ConformanceCase::TextureClear);
    }

    #[test]
    fn upload_slices_never_overlap_on_every_backend() {
        played_on_the_reference(ConformanceCase::UploadSlices);
    }
}
