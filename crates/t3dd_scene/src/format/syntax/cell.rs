//! The delta of a cell of a world (`t3dd.cell_delta.v1`, docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.22.1): the
//! key of the cell, the fingerprint of the cooked content it changes (its base), then, like
//! overrides, the changes of fields by (target, component, field), the objects it removes
//! (`[[removed]]`) and the objects it adds, each with its own identity. It is read, kept,
//! written again, compared and merged like a scene. A delta whose base is no longer the
//! fingerprint of its cell is kept, never applied, and said.

use t3dd_collections::ContentHash;

use crate::format::codes;
use crate::format::error::SourceSpot;
use crate::format::syntax::class::DocumentClass;
use crate::format::syntax::tree::SourceTree;

/// The fingerprint of the cooked authority content of a cell and of the version of its
/// generation: the base a delta is written against.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CellFingerprint(pub ContentHash);

/// Whether a delta applies to its cell as it is now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CellBase {
    /// The base of the delta is the fingerprint of the cell: the delta applies.
    Matches,
    /// The cell changed since the delta was written: kept, never applied.
    Changed,
    /// The tree is not a delta, or its `base` is not a fingerprint.
    Unreadable,
}

impl SourceTree {
    /// The key of the cell a delta changes (`cell`), in its text form.
    pub fn cell_key(&self) -> Option<&str> {
        self.head_text("cell")
    }

    /// The base a delta is written against.
    pub fn cell_base(&self) -> Option<CellFingerprint> {
        self.head_text("base")
            .and_then(|text| ContentHash::parse(text).ok())
            .map(CellFingerprint)
    }

    /// Whether the delta applies to its cell, whose fingerprint is now `current`.
    pub fn compare_cell_base(&self, current: CellFingerprint) -> CellBase {
        let is_delta = self
            .format()
            .is_some_and(|format| format.class == DocumentClass::CellDelta);
        match self.cell_base().filter(|_| is_delta) {
            None => CellBase::Unreadable,
            Some(base) if base == current => CellBase::Matches,
            Some(_) => CellBase::Changed,
        }
    }

    /// Checks the base of a delta against `current`, the fingerprint of its cell now; a
    /// changed base is said among the remarks of the tree (`scene.cell_delta_base_changed`,
    /// the base read as its subject).
    pub fn check_cell_base(&mut self, current: CellFingerprint) -> CellBase {
        let compared = self.compare_cell_base(current);
        let (CellBase::Changed, Some(base)) = (compared, self.cell_base()) else {
            return compared;
        };
        // Said once, however many times the base is checked.
        if self
            .remarks
            .of(codes::CELL_DELTA_BASE_CHANGED)
            .next()
            .is_none()
        {
            let mut read = [0_u8; t3dd_collections::CONTENT_HASH_TEXT_BYTES];
            base.0.write_text(&mut read);
            let read = core::str::from_utf8(&read).unwrap_or_default();
            // The tree keeps no place: the delta is said at its first line.
            let spot = SourceSpot {
                line: 1,
                column: 1,
                object: None,
                shard: None,
            };
            self.remarks.add(codes::CELL_DELTA_BASE_CHANGED, spot, read);
        }
        CellBase::Changed
    }
}
