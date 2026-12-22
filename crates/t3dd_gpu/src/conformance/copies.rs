//! The cases of copies, fills, clears and uploads.

use t3dd_math::integer::steps_multiple;

use crate::backend::objects::RegionOutcome;
use crate::backend::submit::{EncodeReport, SkipReason};
use crate::conformance::cuts::{AFTER_COLOUR, AFTER_COPY, layout};
use crate::conformance::{
    CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds, tight_rows, whole,
};
use crate::memory::kinds::{TextureFormat, TextureUsage};
use crate::memory::range_buffer::RangeBuffer;
use crate::model::capability::{step_of_limit, widen_limit};
use crate::model::error::GpuError;
use crate::model::handles::{BufferId, TextureId};
use crate::queue::QueueRole;
use crate::readback::{ReadSource, ReadTicket};
use crate::tape::cut::Layout;
use crate::tape::format::{
    BufferCopy, BufferRange, BufferRef, BufferTexels, CHANNELS, ColorAttachment, EXTENT_AXES,
    LoadAction, RenderPassDesc, StoreAction, TextureCopy, TextureRegion,
};
use crate::tape::recorder::{CommandTape, PassRecorder};

/// Fixed (format): the bytes of the buffers of the cases of copies and fills.
const BUFFER_BYTES: u64 = 64;
/// Fixed (format): the word a buffer is filled with first, by the case of fills.
const FIRST_WORD: u32 = 0x5A5A_C3C3;
/// Fixed (format): the word the case of copies fills its buffer with before them, its four
/// bytes alike, which a realization that fills by bytes writes too: only the case of fills
/// waits for a fill of words.
const COPIED_OVER_WORD: u32 = 0x5A5A_5A5A;
/// Fixed (format): the word a range of it is filled with next.
const SECOND_WORD: u32 = 0x0F1E_2D3C;
/// Fixed (format): where the range filled or copied over starts, and its bytes.
const MIDDLE: (u64, u64) = (16, 32);
/// Fixed (format): the texels of the textures of the cases of copies, a width and a
/// height that no API pads to.
const TEXTURE_EXTENT: [u32; 2] = [3, 2];
/// Fixed (format): the format of the textures of the cases of copies of texels, four bytes a
/// texel, which every API copies alike.
const COPIED_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
/// Fixed (format): the texels of the attachment the case of a clear clears.
const CLEARED_EXTENT: [u32; 2] = [4, 4];
/// Fixed (format): the colour of a clear, each channel 0 or 1, which every format writes
/// exactly.
const CLEAR_COLOUR: [f32; CHANNELS] = [1.0, 0.0, 1.0, 1.0];
/// Fixed (format): that colour as texels of `rgba8_unorm`.
const CLEARED_TEXEL: [u8; 4] = [255, 0, 255, 255];
/// Fixed (format): the word of the fill of one byte value, its four bytes alike, which a fill
/// of bytes writes as a fill of words does.
const ONE_BYTE_WORD: u32 = 0xA5A5_A5A5;
/// Fixed (format): the texels of the narrow texture read back whole, a row of three texels of
/// four bytes that no copy step of an API divides.
const NARROW_EXTENT: [u32; 2] = [3, 3];
/// Fixed (format): the bytes of the range of the case of the copy step, and where in it the
/// bytes written off the step lie.
const STEP_RANGE: (u64, u64, u64) = (32, 3, 3);
/// Fixed (format): the buffer of ranges of that case holds this many ranges of its size, each
/// rounded up to the step of the slices of the upload ring: room enough, at any step, that the
/// sub-allocator finds the range in its classes.
const STEP_BUFFER_RANGES: u64 = 8;
/// Fixed (format): the uploads of the case of the slices, each in steps of the alignment
/// of the slices of the ring, so that each slice ends where the next begins: an overlap of a
/// single byte shows.
const SLICE_STEPS: [u64; 6] = [1, 3, 2, 1, 4, 2];
/// Fixed (format): the marks of the slice taken before the refused switch to the ring in use
/// and of the one taken after it.
const SWITCH_MARKS: [u8; 2] = [1, 2];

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
pub(super) fn upload(
    pass: &mut PassRecorder<'_>,
    bytes: &[u8],
) -> Result<BufferRange, CaseFailure> {
    pass.upload(bytes.len(), &mut |slice| {
        // The slice holds exactly the bytes asked: the write is never refused.
        let _ = slice.write(0, bytes);
    })
    .map_err(|error| CaseFailure::refused("an upload is taken", error))
}

/// `read` cut at `MIDDLE`: the bytes before the range, the range, the bytes after it.
fn around_middle(read: &[u8]) -> (&[u8], &[u8], &[u8]) {
    let (at, bytes) = MIDDLE;
    let (head, rest) = read.split_at(usize::try_from(at).unwrap_or(0).min(read.len()));
    let (middle, tail) = rest.split_at(usize::try_from(bytes).unwrap_or(0).min(rest.len()));
    (head, middle, tail)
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
    let source = ReadSource::Buffer(whole(second, BUFFER_BYTES));
    let (tape, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
        pass.fill_buffer(whole(first, BUFFER_BYTES), COPIED_OVER_WORD);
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
        Ok(())
    })?;
    // A reading of zero bytes: a reading of nothing, written empty (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    // `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3).
    let empty = ReadSource::Buffer(whole(second, 0));
    let (read, empty_read) = run_with_empty_read(stage, &tape, ticket, empty, BUFFER_BYTES)?;
    holds(
        empty_read.is_empty(),
        "a reading of zero bytes reads nothing",
    )?;
    let (head, middle, tail) = around_middle(&read);
    holds(
        every_word_is(head, COPIED_OVER_WORD),
        "the fill stays before the copy",
    )?;
    holds(
        middle == sent.as_slice(),
        "the bytes uploaded arrive at their offset",
    )?;
    holds(
        every_word_is(tail, COPIED_OVER_WORD),
        "the fill stays after the copy",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// Runs `tape` on the main queue of `stage`, then a reading of `empty`, a source of no byte;
/// waits for both and gives the bytes of `ticket` and those of the empty reading, rows of `row`
/// bytes each (all of them for a buffer).
fn run_with_empty_read(
    stage: &Stage<'_>,
    tape: &CommandTape,
    ticket: ReadTicket,
    empty: ReadSource,
    row: u64,
) -> Result<(Vec<u8>, Vec<u8>), CaseFailure> {
    let (empty_tape, empty_ticket) = stage.copies_read(QueueRole::Main, empty, |_| Ok(()))?;
    let value = stage.run(QueueRole::Main, &[tape, &empty_tape])?;
    stage.reach(QueueRole::Main, value)?;
    Ok((stage.read(ticket, row)?, stage.read(empty_ticket, row)?))
}

/// Two textures of the cases of texels, copied from and into, their uploads open (of
/// `COPIED_FORMAT`): their rows, the bytes of a row taken tight and its step in a reading the profile asks.
struct CopiedPair {
    from: TextureId,
    to: TextureId,
    width: u32,
    height: u32,
    row: u64,
    pitch: u64,
}

/// A texture of the cases of copies of texels: `extent` texels of `COPIED_FORMAT`, a source and
/// a destination of copies, destroyed when the case ends.
fn copied_texture(
    stage: &mut Stage<'_>,
    extent: [u32; EXTENT_AXES],
) -> Result<TextureId, CaseFailure> {
    stage.texture(
        extent,
        COPIED_FORMAT,
        TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
    )
}

/// Opens the uploads of `stage` and makes the two textures of a case of texels, of
/// `TEXTURE_EXTENT` in `COPIED_FORMAT`, each a source and a destination of copies.
fn copied_pair(stage: &mut Stage<'_>) -> Result<CopiedPair, CaseFailure> {
    stage.open_uploads()?;
    let from = copied_texture(stage, TEXTURE_EXTENT)?;
    let to = copied_texture(stage, TEXTURE_EXTENT)?;
    let [width, height] = TEXTURE_EXTENT;
    let row = u64::from(width) * COPIED_FORMAT.texel_bytes();
    // The rows uploaded, each on the step of the rows of a reading the profile asks.
    let pitch = read_rows_step(stage, row);
    Ok(CopiedPair {
        from,
        to,
        width,
        height,
        row,
        pitch,
    })
}

/// Texels uploaded into a texture, copied into another, then read back row by row.
pub(super) fn texture_copy(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let CopiedPair {
        from,
        to,
        height,
        row,
        pitch,
        ..
    } = copied_pair(stage)?;
    let texels = pattern(row * u64::from(height));
    let mut sent = vec![0; usize::try_from(pitch * u64::from(height)).unwrap_or(0)];
    for (place, each) in sent
        .chunks_mut(usize::try_from(pitch).unwrap_or(1))
        .zip(texels.chunks(usize::try_from(row).unwrap_or(1)))
    {
        place[..each.len()].copy_from_slice(each);
    }
    let source = ReadSource::Texture {
        from: TextureRegion::corner(to),
        extent: TEXTURE_EXTENT,
        format: COPIED_FORMAT,
    };
    let (tape, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
        pass.cuts(&[
            layout(from, Layout::Undefined, Layout::CopyDestination),
            layout(to, Layout::Undefined, Layout::CopyDestination),
        ]);
        let range = upload(pass, &sent)?;
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels {
                range,
                row_bytes: t3dd_base::saturated_u32_of(pitch),
            },
            to: TextureRegion::corner(from),
            extent: TEXTURE_EXTENT,
        });
        pass.cuts(&[
            AFTER_COPY,
            layout(from, Layout::CopyDestination, Layout::CopySource),
        ]);
        pass.copy_texture(&TextureCopy::TextureToTexture {
            from: TextureRegion::corner(from),
            to: TextureRegion::corner(to),
            extent: TEXTURE_EXTENT,
        });
        pass.cuts(&[
            AFTER_COPY,
            layout(to, Layout::CopyDestination, Layout::CopySource),
        ]);
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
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
    let source = ReadSource::Buffer(whole(filled, BUFFER_BYTES));
    let (tape, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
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
        Ok(())
    })?;
    let (batch, report) = stage.encode(QueueRole::Main, &[&tape])?;
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    stage.reach(QueueRole::Main, value)?;
    let read = stage.read(ticket, BUFFER_BYTES)?;
    // A fill of a word whose bytes differ, skipped by its path where the API fills by bytes
    // until the kernel that writes it: said, and nothing else skipped.
    if let Some(skipped) = report.first_skip {
        let blocked = report.skipped[SkipReason::PathBlocked.rank()];
        return if matches!(skipped, GpuError::PathBlocked { .. })
            && blocked > 0
            && report.skipped.iter().sum::<u32>() == blocked
        {
            Ok(CaseOutcome::SkippedAndCounted {
                reason: SkipReason::PathBlocked,
            })
        } else {
            Err(CaseFailure::refused("every fill is encoded", skipped))
        };
    }
    let (head, middle, tail) = around_middle(&read);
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

/// A buffer filled whole with a word of one byte value: every word holds it.
pub(super) fn one_byte_fill(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let filled = stage.copy_buffer(BUFFER_BYTES)?;
    let source = ReadSource::Buffer(whole(filled, BUFFER_BYTES));
    let (tape, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
        pass.fill_buffer(whole(filled, BUFFER_BYTES), ONE_BYTE_WORD);
        pass.cuts(&[AFTER_COPY]);
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
    let read = stage.read(ticket, BUFFER_BYTES)?;
    holds(
        every_word_is(&read, ONE_BYTE_WORD),
        "a fill of one byte value writes every word",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// Fixed (format): what a case says when the rows it lays do not fit in the memory of the
/// process, or a row is empty or wider than its step.
const ROWS_UNLAID: &str = "the rows of the case are laid in the memory of the process";

/// The rows of `texels`, `row` bytes each, laid every `pitch` bytes: the bytes between two rows
/// left 0. A row empty or wider than its step, or rows past the memory of the process, fail the
/// case.
fn spaced(texels: &[u8], row: u64, pitch: u64, rows: u64) -> Result<Vec<u8>, CaseFailure> {
    let unlaid = || CaseFailure::because(ROWS_UNLAID);
    let laid_bytes = pitch
        .checked_mul(rows)
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(unlaid)?;
    let row = usize::try_from(row).map_err(|_| unlaid())?;
    let pitch = usize::try_from(pitch).map_err(|_| unlaid())?;
    holds(row > 0 && row <= pitch, ROWS_UNLAID)?;
    let mut laid = vec![0; laid_bytes];
    for (place, each) in laid.chunks_mut(pitch).zip(texels.chunks(row)) {
        place
            .get_mut(..each.len())
            .ok_or_else(unlaid)?
            .copy_from_slice(each);
    }
    Ok(laid)
}

/// Texels of a narrow texture written by a copy of rows, then the texture read back whole: the
/// step of the rows of the ticket is a row rounded up to the copy step of the device, and the
/// row i lies at i × that step, its texels right.
pub(super) fn narrow_texture_read_whole(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    stage.open_uploads()?;
    let texture = copied_texture(stage, NARROW_EXTENT)?;
    let [width, height] = NARROW_EXTENT;
    let row = u64::from(width) * COPIED_FORMAT.texel_bytes();
    let pitch = read_rows_step(stage, row);
    let texels = pattern(row * u64::from(height));
    let sent = spaced(&texels, row, pitch, u64::from(height))?;
    let source = ReadSource::Texture {
        from: TextureRegion::corner(texture),
        extent: NARROW_EXTENT,
        format: COPIED_FORMAT,
    };
    let (tape, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
        pass.cuts(&[layout(texture, Layout::Undefined, Layout::CopyDestination)]);
        let range = upload(pass, &sent)?;
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels {
                range,
                row_bytes: t3dd_base::saturated_u32_of(pitch),
            },
            to: TextureRegion::corner(texture),
            extent: NARROW_EXTENT,
        });
        pass.cuts(&[
            AFTER_COPY,
            layout(texture, Layout::CopyDestination, Layout::CopySource),
        ]);
        Ok(())
    })?;
    holds(
        ticket.row_bytes() == pitch,
        "a row of the ticket lies at the copy step of the device past the texels of a row",
    )?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
    let read = stage.read(ticket, row)?;
    holds(
        read == texels,
        "each row read back lies at its step, its texels right",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// A buffer of exactly (h − 1) × the step of its rows + one row of texels, the step past the
/// row, copied into a texture then read back through a case of h × the step: the texels arrive.
/// A buffer of one byte less: the copy is skipped, `gpu.out_of_bounds`.
pub(super) fn packed_last_row(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    stage.open_uploads()?;
    let texture = copied_texture(stage, TEXTURE_EXTENT)?;
    let [width, height] = TEXTURE_EXTENT;
    let row = u64::from(width) * COPIED_FORMAT.texel_bytes();
    // A step past the row: the last row ends before a whole step.
    let pitch = read_rows_step(stage, row + COPIED_FORMAT.texel_bytes());
    let rows = u64::from(height);
    let packed = (rows - 1) * pitch + row;
    let texels = pattern(row * rows);
    let laid = spaced(&texels, row, pitch, rows)?;
    let sent = usize::try_from(packed)
        .ok()
        .and_then(|packed| laid.get(..packed))
        .ok_or(CaseFailure::because(ROWS_UNLAID))?;
    let exact = stage.copy_buffer(packed)?;
    let short = stage.copy_buffer(packed - 1)?;
    let source = ReadSource::Texture {
        from: TextureRegion::corner(texture),
        extent: TEXTURE_EXTENT,
        format: COPIED_FORMAT,
    };
    let rows_of = |buffer, bytes| BufferTexels {
        range: whole(buffer, bytes),
        row_bytes: t3dd_base::saturated_u32_of(pitch),
    };
    let (tape, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
        pass.cuts(&[layout(texture, Layout::Undefined, Layout::CopyDestination)]);
        let from = upload(pass, sent)?;
        pass.copy_buffer(&BufferCopy {
            from,
            to: exact,
            to_offset: 0,
        });
        pass.cuts(&[AFTER_COPY]);
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: rows_of(exact, packed),
            to: TextureRegion::corner(texture),
            extent: TEXTURE_EXTENT,
        });
        pass.cuts(&[
            AFTER_COPY,
            layout(texture, Layout::CopyDestination, Layout::CopySource),
        ]);
        Ok(())
    })?;
    holds(
        ticket.row_bytes() * rows <= stage.ring.slot_bytes(),
        "the case of the reading holds h × the step",
    )?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
    let read = stage.read(ticket, row)?;
    holds(read == texels, "the packed last row reaches the texture")?;
    // One byte less: the last row passes the buffer.
    let past = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[layout(texture, Layout::CopySource, Layout::CopyDestination)]);
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: rows_of(short, packed - 1),
            to: TextureRegion::corner(texture),
            extent: TEXTURE_EXTENT,
        });
        Ok(())
    })?;
    let (batch, report) = stage.encode(QueueRole::Main, &[&past])?;
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    stage.reach(QueueRole::Main, value)?;
    holds(
        matches!(report.first_skip, Some(GpuError::OutOfBounds { .. })),
        t3dd_base::joined_text!(
            "a last row past its buffer is refused, ",
            crate::model::error::codes::OUT_OF_BOUNDS.as_str()
        ),
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// Copies of texels of each kind over an extent with no texel on one axis or both, between a
/// copy of rows into a texture and its reading back: each passes its checks and writes nothing,
/// nothing is skipped, and the texels read back are the ones of the first copy.
pub(super) fn empty_texel_copies(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let CopiedPair {
        from,
        to,
        width,
        height,
        row,
        pitch,
    } = copied_pair(stage)?;
    // The buffer of the empty copies holds the rows at their step: an empty copy passes the
    // checks of bounds of its extent.
    let rows_bytes = pitch * u64::from(height);
    let rows = stage.copy_buffer(rows_bytes)?;
    let texels = pattern(row * u64::from(height));
    let sent = spaced(&texels, row, pitch, u64::from(height))?;
    let row_bytes = t3dd_base::saturated_u32_of(pitch);
    let empty_rows = BufferTexels {
        range: whole(rows, rows_bytes),
        row_bytes,
    };
    let source = ReadSource::Texture {
        from: TextureRegion::corner(from),
        extent: TEXTURE_EXTENT,
        format: COPIED_FORMAT,
    };
    let (tape, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
        pass.cuts(&[
            layout(from, Layout::Undefined, Layout::CopyDestination),
            layout(to, Layout::Undefined, Layout::CopyDestination),
        ]);
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: empty_rows,
            to: TextureRegion::corner(from),
            extent: [0, height],
        });
        let range = upload(pass, &sent)?;
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels { range, row_bytes },
            to: TextureRegion::corner(from),
            extent: TEXTURE_EXTENT,
        });
        pass.cuts(&[
            AFTER_COPY,
            layout(from, Layout::CopyDestination, Layout::CopySource),
        ]);
        pass.copy_texture(&TextureCopy::TextureToBuffer {
            from: TextureRegion::corner(from),
            to: empty_rows,
            extent: [width, 0],
        });
        pass.copy_texture(&TextureCopy::TextureToTexture {
            from: TextureRegion::corner(from),
            to: TextureRegion::corner(to),
            extent: [0, 0],
        });
        pass.cuts(&[AFTER_COPY]);
        Ok(())
    })?;
    // A reading of a region with no texel: a reading of nothing, written empty
    // (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3).
    let empty = ReadSource::Texture {
        from: TextureRegion::corner(from),
        extent: [width, 0],
        format: COPIED_FORMAT,
    };
    // Every command encoded: an empty copy skipped fails the case here.
    let (read, empty_read) = run_with_empty_read(stage, &tape, ticket, empty, row)?;
    holds(
        read == texels,
        "the empty copies leave the texels of the first",
    )?;
    holds(
        empty_read.is_empty(),
        "a reading of a region with no texel reads nothing",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// The step of the rows of the copies of texels of `stage`, for rows of `row` bytes of texels of
/// `texel` bytes: the least multiple of the texel and of the step of the rows of the device that
/// holds a row, two steps of 32 bits whose multiple always fits 64 bits.
fn texel_rows_step(stage: &Stage<'_>, row: u64, texel: u32) -> u64 {
    let rows = step_of_limit(
        stage
            .device
            .capabilities()
            .profile()
            .limits
            .copy_row_pitch_align_bytes,
    );
    row.next_multiple_of(steps_multiple(texel, rows))
}

/// The step of rows of `row` bytes on the step of the rows of a reading of `stage`
/// (`GpuDevice::read_row_step`): the step of the slices of its upload ring and that of the rows
/// of a copy of texels, as the reading of a texture lays its rows.
fn read_rows_step(stage: &Stage<'_>, row: u64) -> u64 {
    row.next_multiple_of(stage.device.read_row_step())
}

/// Whether the commands skipped by `report` are `faults` faults of bounds and nothing else.
fn faults_alone(report: &EncodeReport, faults: u32) -> bool {
    let faulty = report.skipped[SkipReason::Faulty.rank()];
    let skipped: u32 = report.skipped.iter().sum();
    faulty == faults
        && skipped == faults
        && (faults == 0 || matches!(report.first_skip, Some(GpuError::OutOfBounds { .. })))
}

/// The rows of `bytes` from `offset`, `pitch` apart, taken tight, `row` bytes each, for the rows
/// of `TEXTURE_EXTENT`.
fn rows_at(bytes: &[u8], offset: u64, (row, pitch): (u64, u64)) -> Vec<u8> {
    let rows = u64::from(TEXTURE_EXTENT[1]);
    let end = offset + (rows - 1) * pitch + row;
    let held = usize::try_from(offset)
        .ok()
        .zip(usize::try_from(end).ok())
        .and_then(|(from, to)| bytes.get(from..to))
        .unwrap_or(&[]);
    tight_rows(held, pitch, row)
}

/// The limits of the device read (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): a copy from a
/// texture to a buffer at an offset of one texel, refused `gpu.out_of_bounds` when the step of
/// the device does not divide it, else arrived whole; then at the least common multiple of the
/// step and of the texel, arrived whole everywhere. The same for a copy from a buffer to a
/// texture, and for rows of a copy whose step is a row of texels, off the step of the rows when
/// that step does not divide it. A copy from a texture of depth at an offset of one texel, when
/// the step does not divide it: the fault, before any path blocked. What arrives everywhere is
/// the footprint.
pub(super) fn texture_copy_offset_step(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    stage.open_uploads()?;
    let limits = stage.device.capabilities().profile().limits;
    let texel = COPIED_FORMAT.texel_bytes();
    // The steps below are multiples of two steps of 32 bits.
    let texel_step = COPIED_FORMAT.texel_step();
    let [width, height] = TEXTURE_EXTENT;
    let row = u64::from(width) * texel;
    let pitch = texel_rows_step(stage, row, texel_step);
    let row_bytes = t3dd_base::saturated_u32_of(pitch);
    let from_step = steps_multiple(
        step_of_limit(limits.texture_to_buffer_align_bytes),
        texel_step,
    );
    let to_step = steps_multiple(
        step_of_limit(limits.buffer_to_texture_align_bytes),
        texel_step,
    );
    let rows_bytes = u64::from(height) * pitch;
    // Where the copies from the texture write in the buffer read whole: at one texel, then two
    // places on the step, apart.
    let at_step = (texel + rows_bytes).next_multiple_of(from_step);
    let tight_at = at_step + rows_bytes.next_multiple_of(from_step);
    let out_bytes = (tight_at + rows_bytes).next_multiple_of(texel);
    let texture = copied_texture(stage, TEXTURE_EXTENT)?;
    let (first, second) = (
        copied_texture(stage, TEXTURE_EXTENT)?,
        copied_texture(stage, TEXTURE_EXTENT)?,
    );
    let depth = stage.texture(
        TEXTURE_EXTENT,
        TextureFormat::Depth32Float,
        TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
    )?;
    let laid_bytes = to_step + rows_bytes;
    let (out, laid) = (
        stage.copy_buffer(out_bytes)?,
        stage.copy_buffer(laid_bytes)?,
    );
    let texels = pattern(row * u64::from(height));
    let sent = spaced(&texels, row, pitch, u64::from(height))?;
    // The texels into the texture read from, and laid at one texel and at the step of a copy to
    // a texture in the buffer the copies to a texture read.
    let setup = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[
            layout(texture, Layout::Undefined, Layout::CopyDestination),
            layout(first, Layout::Undefined, Layout::CopyDestination),
            layout(second, Layout::Undefined, Layout::CopyDestination),
        ]);
        let range = upload(pass, &sent)?;
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels { range, row_bytes },
            to: TextureRegion::corner(texture),
            extent: TEXTURE_EXTENT,
        });
        for offset in [texel, to_step] {
            pass.copy_buffer(&BufferCopy {
                from: range,
                to: laid,
                to_offset: offset,
            });
        }
        pass.cuts(&[
            AFTER_COPY,
            layout(texture, Layout::CopyDestination, Layout::CopySource),
        ]);
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&setup])?;
    stage.reach(QueueRole::Main, value)?;
    let from_divides = from_step == texel;
    let to_divides = to_step == texel;
    let tight = t3dd_base::saturated_u32_of(row);
    let rows_divide =
        u64::from(tight).is_multiple_of(widen_limit(limits.copy_row_pitch_align_bytes));
    let rows_in = |buffer: BufferId, offset: u64, row_bytes: u32| BufferTexels {
        range: BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset,
            bytes: rows_bytes,
        },
        row_bytes,
    };
    let from_texture =
        |from: TextureId, offset: u64, row_bytes: u32| TextureCopy::TextureToBuffer {
            from: TextureRegion::corner(from),
            to: rows_in(out, offset, row_bytes),
            extent: TEXTURE_EXTENT,
        };
    let to_texture = |offset: u64, target: TextureId| TextureCopy::BufferToTexture {
        from: rows_in(laid, offset, row_bytes),
        to: TextureRegion::corner(target),
        extent: TEXTURE_EXTENT,
    };
    let copies = stage.copies(QueueRole::Main, |pass| {
        pass.copy_texture(&from_texture(texture, texel, row_bytes));
        pass.copy_texture(&from_texture(texture, at_step, row_bytes));
        pass.copy_texture(&to_texture(texel, first));
        pass.copy_texture(&to_texture(to_step, second));
        pass.copy_texture(&from_texture(texture, tight_at, tight));
        if !from_divides {
            pass.copy_texture(&from_texture(depth, texel, row_bytes));
        }
        pass.cuts(&[
            AFTER_COPY,
            layout(first, Layout::CopyDestination, Layout::CopySource),
            layout(second, Layout::CopyDestination, Layout::CopySource),
        ]);
        Ok(())
    })?;
    let read_of = |from: TextureId| ReadSource::Texture {
        from: TextureRegion::corner(from),
        extent: TEXTURE_EXTENT,
        format: COPIED_FORMAT,
    };
    let ring = &stage.ring;
    let (reads, (whole_out, read_first, read_second)) =
        stage.pass_of_copies(QueueRole::Main, |pass| {
            let refused = |error| CaseFailure::refused("a reading is recorded", error);
            let whole_out = pass
                .read_back(ring, ReadSource::Buffer(whole(out, out_bytes)))
                .map_err(refused)?;
            let read_first = pass.read_back(ring, read_of(first)).map_err(refused)?;
            let read_second = pass.read_back(ring, read_of(second)).map_err(refused)?;
            Ok((whole_out, read_first, read_second))
        })?;
    let (batch, report) = stage.encode(QueueRole::Main, &[&copies, &reads])?;
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    stage.reach(QueueRole::Main, value)?;
    // The faults expected: the copy from the texture at one texel, the one from the texture of
    // depth, the copy to a texture at one texel, the rows a row of texels apart.
    let faults = [!from_divides, !from_divides, !to_divides, !rows_divide]
        .into_iter()
        .map(u32::from)
        .sum();
    holds(
        faults_alone(&report, faults),
        "the copies off the steps of the device are refused by their fault, before any path blocked",
    )?;
    let read = stage.read(whole_out, out_bytes)?;
    let from_read = rows_at(&read, at_step, (row, pitch));
    holds(
        from_read == texels,
        "a copy from a texture at its step arrives whole",
    )?;
    if from_divides {
        holds(
            rows_at(&read, texel, (row, pitch)) == texels,
            "a copy from a texture at one texel arrives whole",
        )?;
    }
    if rows_divide {
        holds(
            rows_at(&read, tight_at, (row, row)) == texels,
            "rows a row of texels apart arrive whole",
        )?;
    }
    // Read even when its copy was refused: its case is given back.
    let first_read = stage.read(read_first, row)?;
    if to_divides {
        holds(
            first_read == texels,
            "a copy to a texture at one texel arrives whole",
        )?;
    }
    let to_read = stage.read(read_second, row)?;
    holds(
        to_read == texels,
        "a copy to a texture at its step arrives whole",
    )?;
    let mut arrived = from_read;
    arrived.extend_from_slice(&to_read);
    Ok(CaseOutcome::Played {
        footprint: footprint(&arrived),
    })
}

/// A range of a buffer of ranges written off the copy step, sent through the upload ring by
/// copies between buffers, then read back: the range arrives whole.
pub(super) fn range_off_the_copy_step(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    stage.open_uploads()?;
    let range = STEP_RANGE.0.next_multiple_of(stage.device.upload_align());
    let mut ranges = stage.range_buffer(range * STEP_BUFFER_RANGES)?;
    let played = send_off_the_step(stage, &mut ranges);
    let destroyed = ranges
        .destroy(stage.device)
        .map_err(|error| CaseFailure::refused("a buffer of ranges is destroyed", error));
    let read = played?;
    destroyed?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&read),
    })
}

/// The body of `range_off_the_copy_step`: what it read back.
fn send_off_the_step(stage: &Stage<'_>, ranges: &mut RangeBuffer) -> Result<Vec<u8>, CaseFailure> {
    let (bytes, at, written) = STEP_RANGE;
    let range = ranges.take_range(bytes, 1).ok_or(CaseFailure::because(
        "a range of a buffer of ranges is taken",
    ))?;
    let target = ranges.buffer();
    let send = |stage: &Stage<'_>, ranges: &mut RangeBuffer| {
        let tape = stage.copies(QueueRole::Main, |pass| {
            pass.send_ranges(ranges)
                .map_err(|error| CaseFailure::refused("the ranges are sent", error))?;
            pass.cuts(&[AFTER_COPY]);
            Ok(())
        })?;
        let value = stage.run(QueueRole::Main, &[&tape])?;
        stage.reach(QueueRole::Main, value)
    };
    // Sent whole once, then bytes written off the step.
    send(stage, ranges)?;
    let marked = pattern(written);
    ranges
        .write(range, at, &marked)
        .map_err(|error| CaseFailure::refused("a range is written", error))?;
    send(stage, ranges)?;
    let read = stage.read_buffer(BufferRange {
        buffer: BufferRef::Buffer(target),
        offset: range.offset(),
        bytes,
    })?;
    let mut expected = vec![0; usize::try_from(bytes).unwrap_or(0)];
    let start = usize::try_from(at).unwrap_or(0);
    expected[start..start + marked.len()].copy_from_slice(&marked);
    holds(
        read == expected,
        "a range written off the copy step arrives whole",
    )?;
    Ok(read)
}

/// A texture of `extent`, `format` and `usage`, a target of colour too, and the two tapes of the
/// main queue that clear it to `colour`, not run: a pass of copies whose cut brings it from
/// undefined to a target of colour, then the render pass that clears and stores it, which leaves
/// it in that layout. The cleared target of the cases of copies and of surfaces, written once.
pub(super) fn cleared_target(
    stage: &mut Stage<'_>,
    extent: [u32; EXTENT_AXES],
    format: TextureFormat,
    usage: TextureUsage,
    colour: [f32; CHANNELS],
) -> Result<(TextureId, CommandTape, CommandTape), CaseFailure> {
    let target = stage.texture(extent, format, usage.with(TextureUsage::RENDER_TARGET))?;
    let colors = [ColorAttachment {
        target: TextureRegion::corner(target),
        load: LoadAction::Clear(colour),
        store: StoreAction::Store,
    }];
    let pass = RenderPassDesc {
        colors: &colors,
        depth: None,
        resumes: false,
        suspends: false,
    };
    let prepare = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[layout(target, Layout::Undefined, Layout::ColorTarget)]);
        Ok(())
    })?;
    let clear = stage.render(&pass, |_| {})?;
    Ok((target, prepare, clear))
}

/// A colour attachment cleared by its render pass, then read back.
pub(super) fn texture_clear(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let format = TextureFormat::Rgba8Unorm;
    let (target, prepare, clear) = cleared_target(
        stage,
        CLEARED_EXTENT,
        format,
        TextureUsage::COPY_SOURCE,
        CLEAR_COLOUR,
    )?;
    let source = ReadSource::Texture {
        from: TextureRegion::corner(target),
        extent: CLEARED_EXTENT,
        format,
    };
    let (read_tape, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
        pass.cuts(&[
            AFTER_COLOUR,
            layout(target, Layout::ColorTarget, Layout::CopySource),
        ]);
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&prepare, &clear, &read_tape])?;
    stage.reach(QueueRole::Main, value)?;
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
    let align = stage.device.upload_align();
    let sizes = SLICE_STEPS.map(|steps| steps * align);
    let total = sizes.iter().sum();
    let target = stage.copy_buffer(total)?;
    let source = ReadSource::Buffer(whole(target, total));
    let (tape, ticket) = stage.copies_read(QueueRole::Main, source, |pass| {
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
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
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
        seen.push(t3dd_base::saturated_u8_of(steps));
        rest = after;
    }
    Ok(CaseOutcome::Played {
        footprint: footprint(&seen),
    })
}

/// Changes the buffer of the upload ring of the device of `stage` to a new one of the same size, by
/// the steps of a growth (`GpuDevice::renew_upload_buffer`), a service point between two steps: a
/// realization makes a buffer resident there. Whether the ring changed: not when the realization
/// refused a step, or past the deadline of the case.
fn take_new_ring(stage: &Stage<'_>) -> Result<bool, CaseFailure> {
    let device = stage.device;
    let ring = device.upload_ring();
    let (switched, refused) = (ring.switched(), ring.switch_refused());
    loop {
        // A service point may have made the last step itself.
        if ring.switched() != switched || device.renew_upload_buffer() {
            return Ok(true);
        }
        if ring.switch_refused() != refused || stage.late() {
            return Ok(false);
        }
        super::service_point(device).map_err(|error| {
            CaseFailure::refused("a service point outside the module is played", error)
        })?;
        std::thread::yield_now();
    }
}

/// A ring of the case's own, switched to (`Opened`), the first slice of it at its start; then
/// the ring in use switched to while a slice of it is taken: refused by its name
/// (`gpu.usage_mismatch`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3), the region left open at its
/// position, so that the slice after the refusal lies past the one before it, both counted and
/// both arriving. The layer makes the ring of the case as a growth makes one
/// (`take_new_ring`), so that it names the buffer the realization serves; a
/// switch the realization did not refuse is undone by another new ring, so that no case after it
/// plays on regions the layer does not hold; that new ring refused, the case says so by name.
/// Faults seen failing: the ring switched to never kept as the one in use, the switch
/// accepted (the refusal taken out).
pub(super) fn switch_to_the_ring_in_use(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let device = stage.device;
    // A service point first: the background regions of the ring open, which a change of its
    // buffer waits for.
    stage.serve_made()?;
    let before_ring = device.upload_ring().native();
    holds(
        take_new_ring(stage)? && device.upload_ring().native() != before_ring,
        "a switch to a new ring opens it",
    )?;
    stage.open_uploads()?;
    let bytes = device.upload_align();
    let [before_mark, after_mark] = SWITCH_MARKS;
    let both = bytes.saturating_mul(u64::try_from(SWITCH_MARKS.len()).unwrap_or(u64::MAX));
    let target = stage.copy_buffer(both)?;
    let source = ReadSource::Buffer(whole(target, both));
    let slice_len = usize::try_from(bytes).unwrap_or(0);
    let mut answer = Ok(RegionOutcome::NotYet);
    let recorded = stage.copies_read(QueueRole::Main, source, |pass| {
        let before = upload(pass, &vec![before_mark; slice_len])?;
        holds(
            before.offset == 0,
            "the first slice of a ring switched to lies at its start",
        )?;
        answer = device
            .backend_ref()
            .switch_upload_ring(device.upload_ring().native());
        holds(
            answer
                == Err(GpuError::UsageMismatch {
                    what: "a switch to the upload ring in use",
                }),
            "a switch to the ring in use is refused by its name",
        )?;
        let after = upload(pass, &vec![after_mark; slice_len])?;
        holds(
            after.offset > before.offset,
            "the region keeps its position after the refusal",
        )?;
        let taken = device
            .backend_ref()
            .upload_taken(super::UPLOAD_REGION)
            .map_err(|error| CaseFailure::refused("the bytes taken are read", error))?;
        holds(
            taken >= before.bytes + after.bytes,
            "the region counts both slices",
        )?;
        for (from, at) in [(before, 0), (after, bytes)] {
            pass.copy_buffer(&BufferCopy {
                from,
                to: target,
                to_offset: at,
            });
        }
        pass.cuts(&[AFTER_COPY]);
        Ok(())
    });
    // The realization answered `Opened` to a switch to the ring the layer names already: the
    // states of its regions there no longer are those the layer holds. A new ring of the layer
    // brings them together again, so that the cases after this one play on a ring whose regions
    // both see alike; the failure of the switch is the case's (`recorded`). When the layer cannot
    // take that new ring, the case says so: the cases after it would play on regions apart. The
    // buffer of the case was made since the first service point: one more first, as before the
    // first new ring, so that a refusal of the new ring says its own cause.
    if answer == Ok(RegionOutcome::Opened) {
        stage.serve_made()?;
        if !take_new_ring(stage)? {
            return Err(CaseFailure::because(
                "a switch to the ring in use is refused by its name; accepted, it is not undone by a new ring of the layer",
            ));
        }
    }
    let (tape, ticket) = recorded?;
    let value = stage.run(QueueRole::Main, &[&tape])?;
    stage.reach(QueueRole::Main, value)?;
    let read = stage.read(ticket, both)?;
    let (first, second) = read.split_at(slice_len.min(read.len()));
    holds(
        !first.is_empty()
            && first.iter().all(|byte| *byte == before_mark)
            && second.len() == first.len()
            && second.iter().all(|byte| *byte == after_mark),
        "each slice arrives in its place",
    )?;
    // What the case saw, the same whatever the alignment: the two marks.
    Ok(CaseOutcome::Played {
        footprint: footprint(&SWITCH_MARKS),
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

    #[test]
    fn a_switch_to_the_ring_in_use_is_refused() {
        played_on_the_reference(ConformanceCase::SwitchToTheRingInUse);
    }

    /// Plays the switch to the ring in use on a device whose realization answers `Opened` to it,
    /// at the step `step` of its ring changes (`RING_IN_USE_OPENED*`): the outcome, the new
    /// rings the layer took during the case, and the device.
    fn switch_accepted(
        step: &'static core::sync::atomic::AtomicU8,
    ) -> (
        crate::device::GpuDevice,
        crate::conformance::CaseOutcome,
        u64,
    ) {
        use crate::test_support::TEST_DEVICE_WAIT_LIMIT;

        let device = crate::retire::tests::device_with_ring_changes_refused_by(step);
        let before = device.upload_ring().switched();
        let outcome = crate::conformance::play(
            &device,
            ConformanceCase::SwitchToTheRingInUse,
            TEST_DEVICE_WAIT_LIMIT,
        );
        let switched = device.upload_ring().switched() - before;
        (device, outcome, switched)
    }

    #[test]
    fn a_switch_accepted_fails_the_case_and_is_undone_for_the_cases_after() {
        use core::sync::atomic::AtomicU8;

        use crate::conformance::{CaseFailure, CaseOutcome, play};
        use crate::test_support::TEST_DEVICE_WAIT_LIMIT;

        static STEP: AtomicU8 = AtomicU8::new(crate::retire::tests::RING_IN_USE_OPENED);
        let (device, outcome, switched) = switch_accepted(&STEP);
        assert_eq!(
            outcome,
            CaseOutcome::Failed(CaseFailure {
                what: "a switch to the ring in use is refused by its name",
                refusal: None,
            })
        );
        // The ring of the case, then the one that undoes the switch accepted.
        assert_eq!(switched, 2, "the switch accepted is undone by a new ring");
        // The ring the case left is the one the layer names: the cases after it play.
        STEP.store(
            crate::retire::tests::RING_CHANGES,
            core::sync::atomic::Ordering::SeqCst,
        );
        for case in [ConformanceCase::UploadSlices, ConformanceCase::BufferCopy] {
            let outcome = play(&device, case, TEST_DEVICE_WAIT_LIMIT);
            assert!(
                matches!(outcome, CaseOutcome::Played { .. }),
                "{}: {outcome:?}",
                case.name()
            );
        }
    }

    #[test]
    fn a_switch_accepted_and_not_undone_is_said() {
        use core::sync::atomic::AtomicU8;

        use crate::conformance::{CaseFailure, CaseOutcome};

        static STEP: AtomicU8 =
            AtomicU8::new(crate::retire::tests::RING_IN_USE_OPENED_THEN_NOT_SWITCHED);
        let (_device, outcome, switched) = switch_accepted(&STEP);
        assert_eq!(
            switched, 1,
            "the ring of the case alone: the new one is refused"
        );
        assert_eq!(
            outcome,
            CaseOutcome::Failed(CaseFailure {
                what: "a switch to the ring in use is refused by its name; accepted, it is not undone by a new ring of the layer",
                refusal: None,
            })
        );
    }

    #[test]
    fn the_cases_after_a_switch_play_on_the_ring_the_layer_names() {
        use crate::conformance::{CaseOutcome, open_reference, play};
        use crate::test_support::TEST_DEVICE_WAIT_LIMIT;

        let device = open_reference().unwrap_or_else(|error| panic!("a device: {error}"));
        // Played twice in a row, then cases that upload: each new ring of the case is the one
        // the layer names, the one it left given back before the next.
        for case in [
            ConformanceCase::SwitchToTheRingInUse,
            ConformanceCase::SwitchToTheRingInUse,
            ConformanceCase::UploadSlices,
            ConformanceCase::BufferCopy,
        ] {
            let outcome = play(&device, case, TEST_DEVICE_WAIT_LIMIT);
            assert!(
                matches!(outcome, CaseOutcome::Played { .. }),
                "{}: {outcome:?}",
                case.name()
            );
        }
    }

    #[test]
    fn a_fill_of_one_byte_value_writes_every_word() {
        played_on_the_reference(ConformanceCase::OneByteFill);
    }

    #[test]
    fn a_narrow_texture_is_read_back_whole() {
        played_on_the_reference(ConformanceCase::NarrowTextureReadWhole);
    }

    #[test]
    fn a_packed_last_row_reaches_the_texture() {
        played_on_the_reference(ConformanceCase::PackedLastRow);
    }

    #[test]
    fn a_range_off_the_copy_step_arrives_whole() {
        played_on_the_reference(ConformanceCase::RangeOffCopyStep);
    }

    /// The case of a range off the copy step under a profile whose slices of the upload ring step
    /// at 512 bytes (Direct3D 12 without unrestricted pitches): its buffer of ranges holds the
    /// range at that step. Fault seen failing: the buffer of ranges at a fixed 256 bytes, its
    /// range refused.
    #[test]
    fn a_range_off_the_copy_step_arrives_whole_at_a_wide_step() {
        use crate::backend::DeviceOptions;
        use crate::conformance::{CaseOutcome, play};
        use crate::retire::tests::{STRICT_TEXEL_STEPS, device_with_uploads_on_texel_steps};
        use crate::test_support::TEST_DEVICE_WAIT_LIMIT;

        let device =
            device_with_uploads_on_texel_steps(STRICT_TEXEL_STEPS, &DeviceOptions::default());
        assert!(device.upload_align() >= 512, "slices at 512 bytes or more");
        let outcome = play(
            &device,
            ConformanceCase::RangeOffCopyStep,
            TEST_DEVICE_WAIT_LIMIT,
        );
        assert!(matches!(outcome, CaseOutcome::Played { .. }), "{outcome:?}");
    }

    #[test]
    fn an_empty_copy_of_texels_does_nothing() {
        played_on_the_reference(ConformanceCase::EmptyTexelCopies);
    }

    #[test]
    fn a_narrow_texture_is_read_back_whole_at_a_packed_step() {
        use crate::backend::DeviceOptions;
        use crate::conformance::{CaseOutcome, play};
        use crate::retire::tests::device_at_step;
        use crate::test_support::TEST_DEVICE_WAIT_LIMIT;

        // The reference opened at a copy step of one byte: its rows packed, 12 bytes apart,
        // where its own step of 16 spaces them as a realization that pads its rows does.
        let device = device_at_step(1, &DeviceOptions::default());
        let outcome = play(
            &device,
            ConformanceCase::NarrowTextureReadWhole,
            TEST_DEVICE_WAIT_LIMIT,
        );
        assert!(matches!(outcome, CaseOutcome::Played { .. }), "{outcome:?}");
    }
}
