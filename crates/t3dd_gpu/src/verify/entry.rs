//! The filling of the declared entry of a list from a tape (`docs/design/gpu.md` §3.9,
//! amendment 77 lines 3 and 5): one writing, for the image and the background.

use crate::backend::DeviceOptions;
use crate::backend::submit::{DeclaredEntry, DeclaredUse, EntryFull, EntryPlaces};
use crate::handle_table::{HandleTable, Resolved};
use crate::memory::kinds::DeviceObject;
use crate::model::error::GpuError;
use crate::settings::memory::within;
use crate::settings::tape::GpuTapeSettings;
use crate::tape::cut::{AccessMask, PassKinds, StageMask, SyncCut, command_kinds, read_cuts};
use crate::tape::format::{HandleKind, HandleWord, Opcode};
use crate::tape::recorder::CommandTape;

/// The places of the declared entry of a list of a device opened with `options`: none when
/// nothing reads it (`gpu.validate.declared_accesses` and `gpu.validate.tracking` off); else a
/// pass per tape an image may hold (`gpu.tapes.tapes_per_image` times its growth),
/// `gpu.validate.declared_per_pass` accesses per tape of `gpu.tapes.tapes_per_image`, and a cut
/// per access plus one at the head of each pass.
///
/// # Errors
///
/// `gpu.setting_out_of_range` for one of these values outside its range.
pub fn declared_entry_places(options: &DeviceOptions) -> Result<EntryPlaces, GpuError> {
    if !options.validate.declares() {
        return Ok(EntryPlaces::default());
    }
    let tapes = &options.tapes;
    let per_image = within(
        GpuTapeSettings::TAPES_PER_IMAGE,
        GpuTapeSettings::TAPES_PER_IMAGE_RANGE,
        tapes.tape.tapes_per_image,
    )?;
    let growth = tapes.sizes()?.growth_factor;
    let per_pass = options.validate.declared_per_pass()?.get();
    let passes = to_places(per_image.saturating_mul(growth));
    let uses = to_places(per_image.saturating_mul(per_pass));
    Ok(EntryPlaces {
        passes,
        uses,
        cuts: uses.saturating_add(passes),
    })
}

/// The places of the declared entry of a case of ticket of a device opened with `options`
/// (`docs/design/gpu.md` amendment 79 line 2): none when nothing reads it; else
/// `gpu.validate.background_passes` passes, `gpu.validate.declared_per_pass` accesses per pass,
/// and a cut per access plus one per pass.
///
/// # Errors
///
/// `gpu.setting_out_of_range` for one of these values outside its range.
pub(crate) fn background_entry_places(options: &DeviceOptions) -> Result<EntryPlaces, GpuError> {
    let validate = &options.validate;
    if !validate.declares() {
        return Ok(EntryPlaces::default());
    }
    let passes = validate.background_passes()?.get();
    let uses = to_places(passes.saturating_mul(validate.declared_per_pass()?.get()));
    let passes = to_places(passes);
    Ok(EntryPlaces {
        passes,
        uses,
        cuts: uses.saturating_add(passes),
    })
}

/// A count of places, as an index.
fn to_places(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

/// The declared entry of the pass of `tape` alone, sized to it: what a kept form keeps, made
/// once at the service point (`docs/design/gpu.md` amendment 77 line 5 (b)). Its accesses and
/// the cuts of its border, without a cut at its head: a mark of the plan on a kept tape moves on
/// to the next tape encoded, as its encoding does.
pub(crate) fn declared_entry_of(
    tape: &CommandTape,
    handles: &HandleTable<'_>,
    retired: &mut dyn FnMut(u32, DeviceObject),
) -> DeclaredEntry {
    let uses = tape.accesses().count();
    let mut cuts = 0;
    for (opcode, words) in tape.read() {
        if opcode == Opcode::Cuts {
            cuts += read_cuts(words).count();
            continue;
        }
        if command_kinds(opcode, words).0 != PassKinds::NONE {
            break;
        }
    }
    let mut entry = DeclaredEntry::with_places(EntryPlaces {
        passes: 1,
        uses,
        cuts,
    });
    // Sized to the tape: never full.
    let _ = declare_tape(&mut entry, tape, handles, PassKinds::NONE, retired);
    entry
}

/// The cut at the head of a tape the plan marked towards `after` (`HeadCuts::after_of`), as the
/// boundary writes it: every stage and every access before, the stages of the sorts of the mark
/// after. `None` for a mark of no sort.
pub(crate) fn head_cut(after: PassKinds) -> Option<SyncCut> {
    if after == PassKinds::NONE {
        return None;
    }
    // The stages whose sorts the mark holds back.
    let stages = (0..u32::BITS)
        .map(|bit| StageMask(1 << bit))
        .filter(|stage| StageMask::ALL.intersects(*stage))
        .filter(|stage| PassKinds::of_stages(*stage).intersects(after))
        .fold(StageMask::NONE, StageMask::with);
    Some(SyncCut::Stages {
        before: StageMask::ALL,
        after: stages,
        before_access: AccessMask::ALL,
        after_access: AccessMask::ALL,
    })
}

/// Adds the pass of `tape` to `entry`: its name and its logical queue, its accesses resolved by
/// `handles` (an object gone or retiring does not enter: no command can name it live; `retired`
/// is called with the pass and it, for the verifier to say), the cuts of its tape before its first command that serves a sort, then
/// the cut at its head when the plan marked it towards `head`. Nothing allocated.
///
/// # Errors
///
/// `EntryFull` when a pass, an access or a cut finds no place: the entry is then left with a
/// pass judged in part, which its caller refuses whole.
pub(crate) fn declare_tape(
    entry: &mut DeclaredEntry,
    tape: &CommandTape,
    handles: &HandleTable<'_>,
    head: PassKinds,
    retired: &mut dyn FnMut(u32, DeviceObject),
) -> Result<(), EntryFull> {
    let header = tape.header();
    entry.open_pass(header.pass, header.queue)?;
    for access in tape.accesses() {
        let word = match access.resource {
            DeviceObject::Buffer(id) => HandleWord::of(HandleKind::Buffer, id.raw()),
            DeviceObject::Texture(id) => HandleWord::of(HandleKind::Texture, id.raw()),
            // Neither a buffer nor a texture: it has no record.
            DeviceObject::Heap(_) | DeviceObject::View(_) | DeviceObject::Sampler(_) => continue,
        };
        match handles.resolve(word) {
            Resolved::Live(slot) => entry.add_use(DeclaredUse {
                object: access.resource,
                slot,
                stages: access.stages,
                accesses: access.accesses,
                writes: access.writes,
            })?,
            Resolved::Stale | Resolved::Retiring => retired(header.pass, access.resource),
        }
    }
    for (opcode, words) in tape.read() {
        if opcode == Opcode::Cuts {
            for cut in read_cuts(words) {
                entry.add_cut(cut)?;
            }
            continue;
        }
        if command_kinds(opcode, words).0 != PassKinds::NONE {
            break;
        }
    }
    if let Some(cut) = head_cut(head) {
        entry.add_cut(cut)?;
    }
    Ok(())
}
