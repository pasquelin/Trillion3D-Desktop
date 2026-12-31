//! The content of the cells of the world in the window of the going back (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/010-grands-mondes-interface-effets-et-son.md
//! §3.22.2): a batch of the origin `Cell` never raises the floor, since the steps played again
//! enter it again at its step; so a going back past its entry holds only while the service of
//! the cells can still give the same content. The world asks it before anything changes, and
//! refuses with the cell named (`ecs.rollback_cell_unavailable`).

use t3dd_collections::ContentHash;

use super::Labelled;
use super::grave::OPEN;
use crate::entity::observer::{AppliedFrom, BatchOrigin};
use crate::entity::world::World;
use crate::identity::CellKey;
use crate::registry::error::EcsError;

/// What says whether the content of a cell can be given again: the service of the cells of the
/// world.
pub trait CellContent: Send + Sync {
    /// Whether the service still gives the content of the version `version` of `cell`.
    fn gives(&self, cell: CellKey, version: ContentHash) -> bool;
}

/// The content of a cell that entered the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CellEntry {
    cell: CellKey,
    version: ContentHash,
}

impl World {
    /// Gives the world what says whether the content of a cell can be given again
    /// (`CellContent`): asked by each going back, for each cell whose content entered after the
    /// step asked for. Without it the world supposes that every one can: the host that lets its
    /// cells go gives it.
    pub fn set_cell_content(&mut self, content: Option<Box<dyn CellContent>>) {
        self.rollback.cell_content = content;
    }

    /// Notes the content of a cell an application entered, once per cell and step.
    pub(crate) fn note_cell(&mut self, from: &AppliedFrom) {
        let AppliedFrom::Batch {
            origin: BatchOrigin::Cell { cell, version },
            ..
        } = from
        else {
            return;
        };
        let item = CellEntry {
            cell: *cell,
            version: *version,
        };
        let cells = &mut self.rollback.cells;
        if !cells
            .back()
            .is_some_and(|last| last.label == OPEN && last.item == item)
        {
            cells.push_back(Labelled { label: OPEN, item });
        }
    }

    /// Refuses a going back to `target` past the entry of a cell whose content its service no
    /// longer gives.
    pub(crate) fn check_cell_content(&self, target: u64) -> Result<(), EcsError> {
        let Some(content) = &self.rollback.cell_content else {
            return Ok(());
        };
        let lost = self
            .rollback
            .cells
            .iter()
            .filter(|entry| entry.label > target)
            .find(|entry| !content.gives(entry.item.cell, entry.item.version));
        match lost {
            Some(entry) => Err(EcsError::RollbackCellUnavailable {
                cell: entry.item.cell,
            }),
            None => Ok(()),
        }
    }
}
