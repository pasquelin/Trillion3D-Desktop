//! The declaration of the pass being encoded (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9, "Ce que l'encodage
//! vérifie en plus"): each resource a command names directly is tested against it.

use crate::backend::submit::{SkipReason, SkippedCommand};
use crate::memory::kinds::DeviceObject;
use crate::model::error::GpuError;
use crate::model::handles::{BufferId, TextureId};
use crate::tape::cut::{DECLARED_READS, raw_of};
use crate::tape::format::{HandleKind, HandleWord};
use crate::tape::recorder::DeclaredAccess;

/// What a command asks of a resource it names directly: to read it, or to write it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Wanted {
    /// A source of a copy or of a reading back, a buffer of indirect arguments.
    Read,
    /// A target of a render pass, a destination of a copy or of a fill.
    Write,
}

impl Wanted {
    /// Its bit in a declaration.
    const fn bit(self) -> u8 {
        match self {
            Self::Read => READ_BIT,
            Self::Write => WRITE_BIT,
        }
    }
}

/// Fixed (format): the bit of a resource declared read.
const READ_BIT: u8 = 1;
/// Fixed (format): the bit of a resource declared written.
const WRITE_BIT: u8 = 2;

/// The resources the pass being encoded declares, by the native rank of each (§3.9, "Ce que
/// l'encodage vérifie en plus"; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 222 (9) (b)): what the encoding of the
/// reference backend tests each resource a command names directly against. A declaration names
/// few resources: they are kept sorted by rank, each with its bits (read, written), and a command
/// finds its resource by a binary search, never touching memory at the size of the table of the
/// native objects. A pass that declares nothing is not tested, as a submission that declares
/// nothing is not judged. Its list keeps its capacity from one pass to the next.
#[derive(Debug, Default)]
pub(crate) struct PassDeclaration {
    /// The ranks declared and their bits, sorted by rank once the pass is declared, one entry
    /// per rank.
    entries: Vec<(u32, u8)>,
    /// Whether the pass declared anything: tested then.
    tested: bool,
}

impl PassDeclaration {
    /// A pass begins: nothing declared, nothing tested.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.tested = false;
    }

    /// Room for `places` entries, reserved now, off the image: a pass that declares at most as
    /// many never grows its list.
    pub(crate) fn reserve(&mut self, places: usize) {
        self.entries.reserve(places);
    }

    /// The entries declared so far in the pass, one per access before the pass is declared.
    pub(crate) fn count(&self) -> usize {
        self.entries.len()
    }

    /// The pass declares `access` of the resource of native rank `rank`: read when it does not
    /// write it or when one of its accesses reads, written when it writes it.
    pub(crate) fn declare(&mut self, rank: u32, access: &DeclaredAccess) {
        let mut bits = 0;
        if !access.writes || access.accesses.intersects(DECLARED_READS) {
            bits |= READ_BIT;
        }
        if access.writes {
            bits |= WRITE_BIT;
        }
        self.entries.push((rank, bits));
    }

    /// The pass declared what it declares (maybe a resource gone already, which no command can
    /// name live): it is tested from now, its entries sorted by rank, the bits of one rank joined.
    pub(crate) fn declared(&mut self) {
        self.entries.sort_unstable_by_key(|(rank, _)| *rank);
        self.entries.dedup_by(|later, kept| {
            let same = later.0 == kept.0;
            if same {
                kept.1 |= later.1;
            }
            same
        });
        self.tested = true;
    }

    /// Whether a command may make `wanted` of the resource of native rank `rank`: always in a
    /// pass that declared nothing.
    fn allows(&self, rank: u32, wanted: Wanted) -> bool {
        !self.tested || self.bits(rank) & wanted.bit() != 0
    }

    /// Whether a target of depth of native rank `rank`, loaded and stored, may be declared read
    /// alone (§3.9, "accès compatible"): the pass then writes nothing of it.
    pub(crate) fn reads_alone(&self, rank: u32) -> bool {
        self.tested && self.bits(rank) == READ_BIT
    }

    /// The bits declared of the rank `rank`; none for a rank not declared.
    fn bits(&self, rank: u32) -> u8 {
        self.entries
            .binary_search_by_key(&rank, |(declared, _)| *declared)
            .ok()
            .and_then(|at| self.entries.get(at))
            .map_or(0, |(_, bits)| *bits)
    }

    /// `Ok` when a command may make `wanted` of the resource its tape names `word`, of native
    /// rank `rank`; the command skipped otherwise, by `gpu.access_undeclared` naming the resource.
    /// The upload ring is read without a declaration: no pass can declare it, no pass writes it,
    /// and its regions order what the processor writes in it.
    pub(crate) fn check(
        &self,
        word: HandleWord,
        rank: u32,
        wanted: Wanted,
    ) -> Result<(), SkippedCommand> {
        let of_the_ring = word.kind == HandleKind::Upload && wanted == Wanted::Read;
        if of_the_ring || self.allows(rank, wanted) {
            return Ok(());
        }
        let resource = raw_of(word.index, word.generation).and_then(|raw| match word.kind {
            HandleKind::Buffer => Some(DeviceObject::Buffer(BufferId::from_raw(raw))),
            HandleKind::Texture => Some(DeviceObject::Texture(TextureId::from_raw(raw))),
            HandleKind::Pipeline | HandleKind::Accel | HandleKind::Upload => None,
        });
        Err((SkipReason::Faulty, GpuError::AccessUndeclared { resource }))
    }
}
