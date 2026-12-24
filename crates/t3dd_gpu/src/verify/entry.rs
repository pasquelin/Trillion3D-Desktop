//! The filling of the declared entry of a list from a tape (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 3 and 5): one writing, for the image and the background.

use t3dd_journal::journal;

use crate::backend::DeviceOptions;
use crate::backend::submit::{DeclaredEntry, DeclaredUse, EntryFull, EntryPlaces};
use crate::device::GpuDevice;
use crate::handle_table::Resolved;
use crate::memory::kinds::DeviceObject;
use crate::model::error::{GpuError, codes};
use crate::module::GPU_CHANNEL;
use crate::retire::widen;
use crate::settings::memory::within;
use crate::settings::tape::GpuTapeSettings;
use crate::settings::validate::GpuValidateSettings;
use crate::tape::cut::{
    AccessMask, PassKinds, StageMask, SyncCut, command_kinds, ends_border, read_cuts,
};
use crate::tape::format::{HandleKind, HandleWord, Opcode};
use crate::tape::recorder::CommandTape;
use crate::verify::birth::buffer_or_texture;

/// The places of the declared entry of a list of a device opened with `options`: none when
/// nothing reads it (`gpu.validate.declared_accesses` and `gpu.validate.tracking` off); else a
/// pass per tape an image may hold (`gpu.tape.tapes_per_image` times its growth),
/// `gpu.validate.declared_per_pass` accesses per tape of `gpu.tape.tapes_per_image`, and the cuts
/// `places` says.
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
    let per_pass = options.validate.declared_per_pass()?;
    Ok(places(
        per_image.saturating_mul(growth),
        per_image.saturating_mul(per_pass),
    ))
}

/// The places of the declared entry of a case of ticket of a device opened with `options`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): none when nothing reads it; else
/// `gpu.validate.background_passes` passes, `gpu.validate.declared_per_pass` accesses per pass,
/// and the cuts `places` says.
///
/// # Errors
///
/// `gpu.setting_out_of_range` for one of these values outside its range.
pub(crate) fn background_entry_places(options: &DeviceOptions) -> Result<EntryPlaces, GpuError> {
    let validate = &options.validate;
    if !validate.declares() {
        return Ok(EntryPlaces::default());
    }
    let passes = validate.background_passes()?;
    Ok(places(
        passes,
        passes.saturating_mul(validate.declared_per_pass()?),
    ))
}

/// Fixed (structure): the cuts of an access: one as its pass enters, one as it leaves (a texture
/// given back in the layout its owner reads).
const CUTS_PER_USE: usize = 2;

/// The places of an entry of `passes` passes and `uses` accesses: `CUTS_PER_USE` cuts per access
/// plus one per pass, at its head.
fn places(passes: u32, uses: u32) -> EntryPlaces {
    let (passes, uses) = (widen(passes), widen(uses));
    EntryPlaces {
        passes,
        uses,
        cuts: uses.saturating_mul(CUTS_PER_USE).saturating_add(passes),
    }
}

/// The declared entry of the pass of `tape` alone, sized to it: what a kept form keeps, made
/// once at the service point (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5 (b)). Its accesses,
/// the cuts of its border and its changes of textures, without a cut at its head: a mark of the
/// plan on a kept tape moves on to the next tape encoded, as its encoding does. The changes are
/// kept whether the verifier is on or not: it may be turned on while the form is kept.
pub(crate) fn declared_entry_of(tape: &CommandTape, device: &GpuDevice) -> DeclaredEntry {
    let uses = tape.accesses().count();
    let cuts = border_cuts(tape).count() + widen(tape.changes());
    let mut entry = DeclaredEntry::with_places(EntryPlaces {
        passes: 1,
        uses,
        cuts,
    });
    // Sized to the tape: never full.
    let _ = declare_pass(&mut entry, tape, PassKinds::NONE, device, true);
    entry.with_part(tape.continues_pass())
}

/// The handle of `object` when it is a buffer or a texture, the resources a command names
/// directly; `None` for any other.
pub(crate) fn handle_word_of(object: DeviceObject) -> Option<HandleWord> {
    let (texture, raw) = buffer_or_texture(object)?;
    let kind = if texture {
        HandleKind::Texture
    } else {
        HandleKind::Buffer
    };
    Some(HandleWord::of(kind, raw))
}

/// Whether an entry of `places` holds the passes of `tapes`, the tape of rank `rank` marked
/// towards `head(rank)`: their accesses of a buffer or a texture and their cuts counted, an
/// access whose object is gone counted all the same (a bound, never short). Nothing written.
///
/// # Errors
///
/// `EntryFull` for the part that would not hold.
pub(crate) fn fits(
    places: EntryPlaces,
    tapes: &[&CommandTape],
    head: impl Fn(u32) -> PassKinds,
) -> Result<(), EntryFull> {
    if tapes.len() > places.passes {
        return Err(EntryFull::Passes);
    }
    let (mut uses, mut cuts) = (0_usize, 0_usize);
    for (rank, tape) in (0_u32..).zip(tapes) {
        uses += tape
            .accesses()
            .filter(|access| handle_word_of(access.resource).is_some())
            .count();
        cuts += border_cuts(tape).count()
            + usize::from(head_cut(head(rank)).is_some())
            + widen(tape.changes());
    }
    if uses > places.uses {
        return Err(EntryFull::Uses);
    }
    if cuts > places.cuts {
        return Err(EntryFull::Cuts);
    }
    Ok(())
}

/// The cuts of the border of `tape`: those it holds before its first command that serves a
/// sort of pass. The opening of a render pass is passed even when it clears: the cuts recorded
/// between it and the first draw order the whole pass, its clears included ([`RenderCuts`]); one
/// that holds back no render pass is there for the passes after, not for its border. The cuts of
/// the exit of the pass (`PassRecorder::exit_cuts`) are never of its border, even in a pass without
/// a command.
///
/// [`RenderCuts`]: crate::tape::cut::RenderCuts
fn border_cuts(tape: &CommandTape) -> impl Iterator<Item = SyncCut> + '_ {
    tape.read()
        .take(widen(tape.exit_at()))
        .scan(false, |inside, (opcode, words)| {
            *inside |= opcode == Opcode::BeginRender;
            (!ends_border(opcode, command_kinds(opcode, words).0))
                .then_some((*inside, opcode, words))
        })
        .filter(|&(_, opcode, _)| opcode == Opcode::Cuts)
        .flat_map(|(inside, _, words)| {
            read_cuts(words).filter(move |cut| match cut {
                SyncCut::Stages { after, .. } => {
                    !inside || PassKinds::of_stages(*after).contains(PassKinds::RENDER)
                }
                _ => true,
            })
        })
}

/// The cuts of `tape` after its border that change what a texture holds: the layout its pass leaves
/// a texture in is the one its next image finds. Those of stages after the border order nothing of
/// the pass, and are not declared. A tape that `goes_on` with a pass has no border of its own: all
/// its cuts come after the commands of that pass, even those before its first command.
fn changes_of(tape: &CommandTape, goes_on: bool) -> impl Iterator<Item = SyncCut> + '_ {
    let exit_at = widen(tape.exit_at());
    tape.read()
        .enumerate()
        .skip_while(move |&(rank, (opcode, words))| {
            !goes_on && rank < exit_at && !ends_border(opcode, command_kinds(opcode, words).0)
        })
        .filter(|&(_, (opcode, _))| opcode == Opcode::Cuts)
        .flat_map(|(_, (_, words))| read_cuts(words))
        .filter(SyncCut::changes_texture)
}

/// The stages a cut at the head of a tape holds back, by the bits of the sorts of its mark: the
/// stages whose sorts the mark holds, computed once, at compilation, from the table of the stages
/// (`PassKinds::of_stages`).
const HEAD_STAGES: [StageMask; 1 << PassKinds::BITS] = {
    let mut table = [StageMask::NONE; 1 << PassKinds::BITS];
    // Widened only: a set of sorts holds in a byte.
    let mut kinds: u8 = 0;
    while (kinds as usize) < table.len() {
        let mark = PassKinds::of_bits(kinds);
        let mut stages = StageMask::NONE;
        let mut bit = 0;
        while bit < u32::BITS {
            let stage = StageMask(1 << bit);
            if StageMask::ALL.intersects(stage) && PassKinds::of_stages(stage).intersects(mark) {
                stages = stages.with(stage);
            }
            bit += 1;
        }
        table[kinds as usize] = stages;
        kinds += 1;
    }
    table
};

/// What a declared entry is, for its refusal once full: the table it names, and the settings
/// that size its passes, the first the one the refusal names (its accesses and its cuts follow
/// `gpu.validate.declared_per_pass`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct EntryKind {
    table: &'static str,
    passes_setting: &'static str,
    /// The settings that size its passes besides.
    passes_also: [Option<&'static str>; ALSO],
    /// The settings that size its accesses and its cuts besides `gpu.validate.declared_per_pass`.
    uses_also: [Option<&'static str>; ALSO],
}

/// Fixed (format): the most settings a refusal names besides the first.
const ALSO: usize = 2;

/// The entry of a list of an image, its kept forms included.
pub(crate) const LIST_ENTRY: EntryKind = EntryKind {
    table: "declared entry of a list",
    passes_setting: GpuTapeSettings::TAPES_PER_IMAGE_NAME,
    // Its passes are the tapes of an image times their growth (`declared_entry_places`), the
    // growth bounded by the bytes of the reservoir (`GpuTapeSettings::sizes`); its accesses,
    // `gpu.validate.declared_per_pass` per tape of an image.
    passes_also: [
        Some(GpuTapeSettings::MAX_GROWTH_FACTOR_NAME),
        Some(GpuTapeSettings::RESERVOIR_MAX_BYTES_NAME),
    ],
    uses_also: [Some(GpuTapeSettings::TAPES_PER_IMAGE_NAME), None],
};

/// The entry of a background submission, in its case of ticket.
pub(crate) const BACKGROUND_ENTRY: EntryKind = EntryKind {
    table: "declared entry of a background submission",
    passes_setting: GpuValidateSettings::BACKGROUND_PASSES_NAME,
    passes_also: [None; ALSO],
    // Its accesses, `gpu.validate.declared_per_pass` per pass of `background_passes`.
    uses_also: [Some(GpuValidateSettings::BACKGROUND_PASSES_NAME), None],
};

/// The refusal of `entry`, of the kind `kind`, found `full`: said once in the journal, with the
/// setting that sizes the part full (`gpu.table_full`); the one writing of it.
pub(crate) fn entry_full(full: EntryFull, entry: &DeclaredEntry, kind: EntryKind) -> GpuError {
    let places = entry.places();
    let capacity = t3dd_base::saturated_u32(match full {
        EntryFull::Passes => places.passes,
        EntryFull::Uses => places.uses,
        EntryFull::Cuts => places.cuts,
    });
    let (part, setting, [first, second]) = kind.sizing(full);
    let or = |also: Option<&str>| if also.is_some() { " or " } else { "" };
    journal!(
        warn,
        GPU_CHANNEL,
        "{}: the {} is full at {} {}; raise {}{}{}{}{}",
        codes::TABLE_FULL,
        kind.table,
        capacity,
        part,
        setting,
        or(first),
        first.unwrap_or(""),
        or(second),
        second.unwrap_or("")
    );
    GpuError::TableFull {
        table: kind.table,
        capacity,
        setting,
    }
}

impl EntryKind {
    /// What a refusal of its part `full` names: the part, the setting that sizes it, and the
    /// other settings that size it too.
    pub(crate) fn sizing(
        self,
        full: EntryFull,
    ) -> (&'static str, &'static str, [Option<&'static str>; ALSO]) {
        let per_pass = GpuValidateSettings::DECLARED_PER_PASS_NAME;
        match full {
            EntryFull::Passes => ("passes", self.passes_setting, self.passes_also),
            EntryFull::Uses => ("accesses", per_pass, self.uses_also),
            // `CUTS_PER_USE` per access, and one per pass.
            EntryFull::Cuts => ("cuts", per_pass, self.uses_also),
        }
    }
}

/// The cut at the head of a tape the plan marked towards `after` (`HeadCuts::after_of`), as the
/// boundary writes it: every stage and every access before, the stages of the sorts of the mark
/// after. `None` for a mark of no sort.
pub(crate) fn head_cut(after: PassKinds) -> Option<SyncCut> {
    if after == PassKinds::NONE {
        return None;
    }
    Some(SyncCut::Stages {
        before: StageMask::ALL,
        after: HEAD_STAGES
            .get(usize::from(after.bits()))
            .copied()
            .unwrap_or(StageMask::ALL),
        before_access: AccessMask::ALL,
        after_access: AccessMask::ALL,
    })
}

/// Adds the pass of `tape` to `entry`: its name and its logical queue, its accesses resolved by
/// `handles` (an object gone or retiring does not enter: no command can name it live; `verifier`
/// says it with the pass), the cuts of its tape before its first command that serves a sort, the
/// cut at its head when the plan marked it towards `head`, then, for the verifier alone, its
/// changes of textures after its commands: the tape is walked past its border only when it holds
/// some and the verifier is on. A tape that goes on with the pass opened last adds only the
/// accesses that pass does not declare yet and its changes of textures: the pass is judged once,
/// against the cuts of its first tape, and leaves its textures as its last tape does. Nothing
/// allocated.
///
/// # Errors
///
/// `EntryFull` when a pass, an access or a cut finds no place: the entry is then left with a
/// pass judged in part, which its caller refuses whole.
pub(crate) fn declare_tape(
    entry: &mut DeclaredEntry,
    tape: &CommandTape,
    head: PassKinds,
    device: &GpuDevice,
) -> Result<(), EntryFull> {
    declare_pass(entry, tape, head, device, device.verify.tracks())
}

/// As `declare_tape`, the changes of textures of the pass added when `changes`.
fn declare_pass(
    entry: &mut DeclaredEntry,
    tape: &CommandTape,
    head: PassKinds,
    device: &GpuDevice,
    changes: bool,
) -> Result<(), EntryFull> {
    let (handles, verifier, boundary) = (device.handles(), &device.verify, device.backend_ref());
    let header = tape.header();
    let goes_on = tape.continues_pass() && entry.goes_on(header.pass, header.queue);
    if !goes_on {
        entry.open_pass(header.pass, header.queue)?;
    }
    for (rank, access) in tape.accesses().enumerate() {
        // Neither a buffer nor a texture: it has no record.
        let Some(word) = handle_word_of(access.resource) else {
            continue;
        };
        match handles.resolve(word) {
            Resolved::Live(slot) => {
                let used = DeclaredUse {
                    object: access.resource,
                    boundary: boundary.boundary_word(slot),
                    stages: access.stages,
                    accesses: access.accesses,
                    writes: access.writes,
                };
                if !goes_on || !entry.declares(rank, &used) {
                    entry.add_use(used)?;
                }
            }
            Resolved::Stale | Resolved::Retiring => verifier.retired(header.pass, access.resource),
        }
    }
    if !goes_on {
        for cut in border_cuts(tape) {
            entry.add_cut(cut)?;
        }
        if let Some(cut) = head_cut(head) {
            entry.add_cut(cut)?;
        }
    }
    if changes && tape.changes() > 0 {
        for cut in changes_of(tape, goes_on) {
            entry.add_change(cut)?;
        }
    }
    Ok(())
}
