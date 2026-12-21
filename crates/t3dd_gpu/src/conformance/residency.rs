//! The case of the residency of a resource of its own allocation, named in the batch of its
//! creation (§3.8): executed on the APIs that make it resident at once, skipped and counted
//! as not resident yet on those that commit it at the service point that follows; and the case
//! of the resources their owner places in a heap by their footprints.

use crate::backend::objects::ResourceDesc;
use crate::backend::submit::SkipReason;
use crate::conformance::copies::upload;
use crate::conformance::cuts::{AFTER_COPY, layout};
use crate::conformance::{
    CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds, tight_rows,
};
use crate::memory::kinds::{
    DeviceObject, HeapDesc, Placement, TextureDesc, TextureFormat, TextureUsage,
};
use crate::model::handles::TextureId;
use crate::queue::QueueRole;
use crate::readback::ReadSource;
use crate::tape::cut::Layout;
use crate::tape::format::{
    BufferRange, BufferRef, BufferTexels, EXTENT_AXES, TextureCopy, TextureRegion,
};

/// Fixed (format): the bytes of the buffer the case fills and reads, at its start.
const FILLED_BYTES: u64 = 16;
/// Fixed (format): the word it fills them with, its four bytes alike, which a realization that
/// fills by bytes writes too.
const WRITTEN: u32 = 0x1C1C_1C1C;
/// Fixed (format): the texels of each neighbour, powers of two, so that an API that lays texels
/// out in blocks fills all the bytes of its footprint: an overlap of one alignment shows.
const NEIGHBOUR_EXTENT: [u32; EXTENT_AXES] = [64, 32];
/// Fixed (format): the format of the neighbours, four bytes a texel, which every API copies
/// alike.
const NEIGHBOUR_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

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
    if report.skipped[SkipReason::NotResidentYet.rank()] == 1 && report.commands == 0 {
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

/// Two textures placed side by side in one heap, the second at the first offset its alignment
/// allows after the bytes of the first, each written whole, then each read back: a footprint too
/// small, or an alignment too fine, lets the second write into the first.
pub(super) fn neighbours_in_a_heap(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let device = stage.device;
    let desc = TextureDesc::one_level(
        NEIGHBOUR_EXTENT,
        NEIGHBOUR_FORMAT,
        TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
        stage.account,
        stage.name,
    );
    let taken = device
        .footprint(ResourceDesc::Texture(&desc))
        .map_err(|error| CaseFailure::refused("a footprint is read", error))?;
    holds(
        taken.bytes >= desc.packed_bytes() && taken.align.is_power_of_two(),
        "a footprint holds the texels, on an alignment that is a power of two",
    )?;
    let second_at = taken.bytes.next_multiple_of(taken.align);
    let heap = device
        .create_heap(&HeapDesc {
            bytes: second_at + taken.bytes,
            kind: desc.kind,
            account: stage.account,
            name: stage.name,
        })
        .map_err(|error| CaseFailure::refused("a heap of two neighbours is made", error))?;
    stage.made.push(DeviceObject::Heap(heap));
    stage.unserved.set(true);
    let mut placed = |offset| -> Result<TextureId, CaseFailure> {
        let texture = device
            .create_texture(&desc, Some(Placement { heap, offset }))
            .map_err(|error| CaseFailure::refused("a neighbour is placed", error))?;
        stage.made.push(DeviceObject::Texture(texture));
        Ok(texture)
    };
    let neighbours = [placed(0)?, placed(second_at)?];

    stage.open_uploads()?;
    let [width, height] = NEIGHBOUR_EXTENT;
    let row = u64::from(width) * NEIGHBOUR_FORMAT.texel_bytes();
    let pitch = row.next_multiple_of(device.read_row_step());
    // Every byte of the second is the complement of the byte of the first at the same place:
    // none of one reads as the other's.
    let sent: [Vec<u8>; 2] = [0, u8::MAX].map(|mask| {
        (0..pitch * u64::from(height))
            .map(|at| u8::try_from(at % u64::from(u8::MAX)).unwrap_or(0) ^ mask)
            .collect()
    });
    let write = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&neighbours.map(|each| layout(each, Layout::Undefined, Layout::CopyDestination)));
        for (texture, bytes) in neighbours.into_iter().zip(&sent) {
            let range = upload(pass, bytes)?;
            pass.copy_texture(&TextureCopy::BufferToTexture {
                from: BufferTexels {
                    range,
                    row_bytes: t3dd_base::saturated_u32_of(pitch),
                },
                to: TextureRegion::corner(texture),
                extent: NEIGHBOUR_EXTENT,
            });
        }
        let [first, second] =
            neighbours.map(|each| layout(each, Layout::CopyDestination, Layout::CopySource));
        pass.cuts(&[AFTER_COPY, first, second]);
        Ok(())
    })?;
    let reading = |texture| {
        let source = ReadSource::Texture {
            from: TextureRegion::corner(texture),
            extent: NEIGHBOUR_EXTENT,
            format: NEIGHBOUR_FORMAT,
        };
        stage.copies_read(QueueRole::Main, source, |_| Ok(()))
    };
    let [first, second] = neighbours;
    let ((first_tape, first_ticket), (second_tape, second_ticket)) =
        (reading(first)?, reading(second)?);
    let value = stage.run(QueueRole::Main, &[&write, &first_tape, &second_tape])?;
    stage.reach(QueueRole::Main, value)?;
    let mut read = Vec::new();
    for (ticket, bytes) in [first_ticket, second_ticket].into_iter().zip(&sent) {
        let texels = stage.read(ticket, row)?;
        holds(
            texels == tight_rows(bytes, pitch, row),
            "a neighbour in a heap keeps the texels written into it",
        )?;
        read.extend(texels);
    }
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

    /// Two textures side by side in a heap keep their texels. Fault seen failing on the card, by
    /// the suite of the realization: the second placed one alignment too early. The reference keeps
    /// each resource in bytes of its own and does not show it.
    #[test]
    fn neighbours_placed_by_their_footprint_keep_their_bytes() {
        played_on_the_reference(ConformanceCase::NeighboursInAHeap);
    }
}
